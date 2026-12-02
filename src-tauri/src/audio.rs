//! WASAPI / `cpal` audio device enumeration, lock-free multi-stream SPSC routing,
//! high-priority DSP worker thread, and Safe Speaker Audition recorder/player.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};
use serde::Serialize;

use crate::dsp::math::INTERNAL_SAMPLE_RATE;
use crate::dsp::ringbuf::{spsc_channel, CubicResampler, SpscConsumer, SpscProducer};
use crate::dsp::{AtomicDspParams, AtomicMeters, DspParams, MeterSnapshot, VoiceProcessor};

const TARGET_RATE: u32 = 48_000;
const RING_CAPACITY: usize = 16_384; // ~341 ms at 48 kHz
const MAX_AUDITION_SECONDS: usize = 10;
const MAX_AUDITION_SAMPLES: usize = (TARGET_RATE as usize) * MAX_AUDITION_SECONDS;

#[derive(Clone, Debug, Serialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub default_sample_rate: u32,
    pub supports_48k: bool,
    pub channels: u16,
    pub is_vb_cable: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AudioDeviceList {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiagnosticsSnapshot {
    pub engine_running: bool,
    pub input_device: Option<String>,
    pub input_rate: u32,
    pub input_resampling: bool,
    pub input_channels: u16,
    pub primary_device: Option<String>,
    pub primary_rate: u32,
    pub primary_resampling: bool,
    pub primary_channels: u16,
    pub monitor_device: Option<String>,
    pub monitor_rate: u32,
    pub monitor_resampling: bool,
    pub monitor_channels: u16,
    pub monitor_enabled: bool,
    pub internal_rate: u32,
    pub latency_ms: f32,
    pub in_overruns: u64,
    pub in_underruns: u64,
    pub primary_overruns: u64,
    pub primary_underruns: u64,
    pub monitor_overruns: u64,
    pub monitor_underruns: u64,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditionStatus {
    pub mode: String, // "idle" | "recording" | "playing"
    pub wet: bool,
    pub recorded_seconds: f32,
    pub max_seconds: f32,
    pub playback_progress: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum AuditionMode {
    Idle = 0,
    Recording = 1,
    Playing = 2,
}

struct SharedState {
    params: AtomicDspParams,
    meters: AtomicMeters,
    monitor_enabled: AtomicBool,
    primary_active: AtomicBool,
    monitor_active: AtomicBool,

    // Audition controls (lock-free)
    audition_mode: AtomicU8,
    audition_wet: AtomicBool,
    audition_target_samples: AtomicU32,
    audition_recorded_samples: AtomicU32,
    audition_play_pos: AtomicU32,
    audition_record_seq: AtomicU64,

    // Pause handshake for stream rebuild (zero mutexes in DSP hot loop)
    dsp_pause_req: AtomicBool,
    dsp_parked: AtomicBool,
    dsp_shutdown: AtomicBool,

    // Diagnostics atomics
    engine_running: AtomicBool,
    input_rate: AtomicU32,
    input_channels: AtomicU32,
    primary_rate: AtomicU32,
    primary_channels: AtomicU32,
    monitor_rate: AtomicU32,
    monitor_channels: AtomicU32,
    latency_samples: AtomicU32,

    in_overruns: AtomicU64,
    in_underruns: AtomicU64,
    primary_overruns: AtomicU64,
    primary_underruns: AtomicU64,
    monitor_overruns: AtomicU64,
    monitor_underruns: AtomicU64,

    // Non-realtime diagnostic strings (only read/written on control/UI thread)
    routing_names: Mutex<RoutingNames>,
}

#[derive(Clone, Default)]
struct RoutingNames {
    input_id: Option<String>,
    primary_id: Option<String>,
    monitor_id: Option<String>,
    last_error: Option<String>,
}

enum ControlCmd {
    ApplyRouting {
        input_id: Option<String>,
        primary_id: Option<String>,
        monitor_id: Option<String>,
    },
    Shutdown,
}

struct DspEndpoints {
    in_rx: SpscConsumer,
    primary_tx: SpscProducer,
    monitor_tx: SpscProducer,
}

pub struct AudioEngine {
    shared: Arc<SharedState>,
    ctrl_tx: mpsc::Sender<ControlCmd>,
    _ctrl_thread: Option<JoinHandle<()>>,
    _dsp_thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    pub fn new(initial_params: DspParams) -> Self {
        let shared = Arc::new(SharedState {
            params: AtomicDspParams::new(initial_params),
            meters: AtomicMeters::default(),
            monitor_enabled: AtomicBool::new(false), // MUST default to OFF on startup
            primary_active: AtomicBool::new(false),
            monitor_active: AtomicBool::new(false),
            audition_mode: AtomicU8::new(AuditionMode::Idle as u8),
            audition_wet: AtomicBool::new(true),
            audition_target_samples: AtomicU32::new(TARGET_RATE * 5),
            audition_recorded_samples: AtomicU32::new(0),
            audition_play_pos: AtomicU32::new(0),
            audition_record_seq: AtomicU64::new(0),
            dsp_pause_req: AtomicBool::new(false),
            dsp_parked: AtomicBool::new(false),
            dsp_shutdown: AtomicBool::new(false),
            engine_running: AtomicBool::new(false),
            input_rate: AtomicU32::new(TARGET_RATE),
            input_channels: AtomicU32::new(1),
            primary_rate: AtomicU32::new(TARGET_RATE),
            primary_channels: AtomicU32::new(2),
            monitor_rate: AtomicU32::new(TARGET_RATE),
            monitor_channels: AtomicU32::new(2),
            latency_samples: AtomicU32::new(1536),
            in_overruns: AtomicU64::new(0),
            in_underruns: AtomicU64::new(0),
            primary_overruns: AtomicU64::new(0),
            primary_underruns: AtomicU64::new(0),
            monitor_overruns: AtomicU64::new(0),
            monitor_underruns: AtomicU64::new(0),
            routing_names: Mutex::new(RoutingNames::default()),
        });

        let (ep_tx, ep_rx) = mpsc::channel::<DspEndpoints>();
        let dsp_shared = Arc::clone(&shared);
        let dsp_thread = thread::Builder::new()
            .name("voicemaster-dsp".to_string())
            .spawn(move || run_dsp_worker(dsp_shared, ep_rx))
            .expect("Failed to spawn DSP worker thread");

        let (ctrl_tx, ctrl_rx) = mpsc::channel::<ControlCmd>();
        let ctrl_shared = Arc::clone(&shared);
        let ctrl_thread = thread::Builder::new()
            .name("voicemaster-audio-ctrl".to_string())
            .spawn(move || run_audio_control_loop(ctrl_shared, ctrl_rx, ep_tx))
            .expect("Failed to spawn audio control thread");

        let engine = Self {
            shared,
            ctrl_tx,
            _ctrl_thread: Some(ctrl_thread),
            _dsp_thread: Some(dsp_thread),
        };

        // Auto-select sensible default devices (Input + VB-Cable if present; Monitor remains OFF)
        if let Ok(devices) = list_audio_devices() {
            let input_id = devices
                .inputs
                .iter()
                .find(|d| {
                    let n = d.name.to_lowercase();
                    n.contains("fifine") || n.contains("hifi")
                })
                .or_else(|| devices.inputs.iter().find(|d| d.is_default))
                .or_else(|| devices.inputs.first())
                .map(|d| d.id.clone());

            let primary_id = devices
                .outputs
                .iter()
                .find(|d| d.is_vb_cable)
                .map(|d| d.id.clone());

            let monitor_id = devices
                .outputs
                .iter()
                .find(|d| {
                    let n = d.name.to_lowercase();
                    !d.is_vb_cable
                        && (n.contains("dp2")
                            || n.contains("dp 2")
                            || n.contains("headphone")
                            || n.contains("науш"))
                })
                .or_else(|| devices.outputs.iter().find(|d| d.is_default && !d.is_vb_cable))
                .or_else(|| devices.outputs.iter().find(|d| !d.is_vb_cable))
                .map(|d| d.id.clone());

            engine.set_routing(input_id, primary_id, monitor_id);
        }

        engine
    }

    pub fn update_params(&self, params: DspParams) {
        self.shared.params.store(&params);
    }

    pub fn get_params(&self) -> DspParams {
        self.shared.params.load()
    }

    pub fn set_routing(
        &self,
        input_id: Option<String>,
        primary_id: Option<String>,
        monitor_id: Option<String>,
    ) {
        let _ = self.ctrl_tx.send(ControlCmd::ApplyRouting {
            input_id,
            primary_id,
            monitor_id,
        });
    }

    pub fn set_monitor_enabled(&self, enabled: bool) {
        self.shared.monitor_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_monitor_enabled(&self) -> bool {
        self.shared.monitor_enabled.load(Ordering::Relaxed)
    }

    pub fn get_meters(&self) -> MeterSnapshot {
        self.shared.meters.load()
    }

    pub fn get_diagnostics(&self) -> DiagnosticsSnapshot {
        let names = self
            .shared
            .routing_names
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let in_rate = self.shared.input_rate.load(Ordering::Relaxed);
        let pri_rate = self.shared.primary_rate.load(Ordering::Relaxed);
        let mon_rate = self.shared.monitor_rate.load(Ordering::Relaxed);
        let lat_samples = self.shared.latency_samples.load(Ordering::Relaxed);

        DiagnosticsSnapshot {
            engine_running: self.shared.engine_running.load(Ordering::Relaxed),
            input_device: names.input_id,
            input_rate: in_rate,
            input_resampling: in_rate != TARGET_RATE,
            input_channels: self.shared.input_channels.load(Ordering::Relaxed) as u16,
            primary_device: names.primary_id,
            primary_rate: pri_rate,
            primary_resampling: pri_rate != TARGET_RATE,
            primary_channels: self.shared.primary_channels.load(Ordering::Relaxed) as u16,
            monitor_device: names.monitor_id,
            monitor_rate: mon_rate,
            monitor_resampling: mon_rate != TARGET_RATE,
            monitor_channels: self.shared.monitor_channels.load(Ordering::Relaxed) as u16,
            monitor_enabled: self.shared.monitor_enabled.load(Ordering::Relaxed),
            internal_rate: TARGET_RATE,
            latency_ms: (lat_samples as f32) * 1000.0 / INTERNAL_SAMPLE_RATE,
            in_overruns: self.shared.in_overruns.load(Ordering::Relaxed),
            in_underruns: self.shared.in_underruns.load(Ordering::Relaxed),
            primary_overruns: self.shared.primary_overruns.load(Ordering::Relaxed),
            primary_underruns: self.shared.primary_underruns.load(Ordering::Relaxed),
            monitor_overruns: self.shared.monitor_overruns.load(Ordering::Relaxed),
            monitor_underruns: self.shared.monitor_underruns.load(Ordering::Relaxed),
            last_error: names.last_error,
        }
    }

    pub fn start_audition_recording(&self, duration_secs: u32) {
        let clamped_s = duration_secs.clamp(3, MAX_AUDITION_SECONDS as u32);
        self.shared
            .audition_target_samples
            .store(clamped_s * TARGET_RATE, Ordering::Release);
        // Set mode to Recording first and bump sequence counter so only DSP worker
        // resets `audition_recorded_samples`, preventing any Playing->Idle race.
        self.shared
            .audition_mode
            .store(AuditionMode::Recording as u8, Ordering::Release);
        self.shared
            .audition_record_seq
            .fetch_add(1, Ordering::AcqRel);
    }

    pub fn stop_audition(&self) {
        self.shared
            .audition_mode
            .store(AuditionMode::Idle as u8, Ordering::Release);
        self.shared.audition_play_pos.store(0, Ordering::Release);
    }

    pub fn play_audition(&self, wet: bool) {
        let recorded = self.shared.audition_recorded_samples.load(Ordering::Acquire);
        if recorded < 512 {
            return;
        }
        self.shared.audition_wet.store(wet, Ordering::Release);
        self.shared.audition_play_pos.store(0, Ordering::Release);
        self.shared
            .audition_mode
            .store(AuditionMode::Playing as u8, Ordering::Release);
    }

    pub fn set_audition_wet(&self, wet: bool) {
        self.shared.audition_wet.store(wet, Ordering::Release);
    }

    pub fn get_audition_status(&self) -> AuditionStatus {
        let mode_raw = self.shared.audition_mode.load(Ordering::Acquire);
        let mode = match mode_raw {
            1 => "recording",
            2 => "playing",
            _ => "idle",
        };
        let recorded = self.shared.audition_recorded_samples.load(Ordering::Acquire);
        let target = self.shared.audition_target_samples.load(Ordering::Acquire);
        let play_pos = self.shared.audition_play_pos.load(Ordering::Acquire);
        let progress = if recorded > 0 {
            (play_pos as f32 / recorded as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        AuditionStatus {
            mode: mode.to_string(),
            wet: self.shared.audition_wet.load(Ordering::Acquire),
            recorded_seconds: recorded as f32 / INTERNAL_SAMPLE_RATE,
            max_seconds: target as f32 / INTERNAL_SAMPLE_RATE,
            playback_progress: progress,
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.dsp_shutdown.store(true, Ordering::Release);
        let _ = self.ctrl_tx.send(ControlCmd::Shutdown);
    }
}

#[cfg(windows)]
fn raise_thread_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

#[cfg(not(windows))]
fn raise_thread_priority() {}

pub fn list_audio_devices() -> Result<AudioDeviceList, String> {
    let host = cpal::default_host();
    let default_in = host.default_input_device().and_then(|d| d.name().ok());
    let default_out = host.default_output_device().and_then(|d| d.name().ok());

    let mut inputs = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let lower = name.to_lowercase();
                // Hide virtual cable loopback input so user never routes cable into itself
                if lower.contains("cable output") {
                    continue;
                }
                let def_cfg = dev.default_input_config().ok();
                let supports_48k = dev
                    .supported_input_configs()
                    .map(|cfgs| {
                        cfgs.into_iter()
                            .any(|c| c.min_sample_rate().0 <= 48_000 && c.max_sample_rate().0 >= 48_000)
                    })
                    .unwrap_or(false);
                inputs.push(AudioDeviceInfo {
                    id: name.clone(),
                    is_default: default_in.as_deref() == Some(name.as_str()),
                    default_sample_rate: def_cfg.as_ref().map(|c| c.sample_rate().0).unwrap_or(48_000),
                    supports_48k,
                    channels: def_cfg.as_ref().map(|c| c.channels()).unwrap_or(1),
                    is_vb_cable: false,
                    name,
                });
            }
        }
    }

    let mut outputs = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let lower = name.to_lowercase();
                // Hide VB-Cable 16ch auxiliary endpoint; keep only standard stereo CABLE Input
                if lower.contains("cable in 16ch") {
                    continue;
                }
                let def_cfg = dev.default_output_config().ok();
                let supports_48k = dev
                    .supported_output_configs()
                    .map(|cfgs| {
                        cfgs.into_iter()
                            .any(|c| c.min_sample_rate().0 <= 48_000 && c.max_sample_rate().0 >= 48_000)
                    })
                    .unwrap_or(false);
                let is_vb = lower.contains("cable input") || lower.contains("vb-audio");
                outputs.push(AudioDeviceInfo {
                    id: name.clone(),
                    is_default: default_out.as_deref() == Some(name.as_str()),
                    default_sample_rate: def_cfg.as_ref().map(|c| c.sample_rate().0).unwrap_or(48_000),
                    supports_48k,
                    channels: def_cfg.as_ref().map(|c| c.channels()).unwrap_or(2),
                    is_vb_cable: is_vb,
                    name,
                });
            }
        }
    }

    Ok(AudioDeviceList { inputs, outputs })
}

fn run_dsp_worker(shared: Arc<SharedState>, ep_rx: mpsc::Receiver<DspEndpoints>) {
    raise_thread_priority();

    let mut processor = VoiceProcessor::new(shared.params.load());
    let mut audition_processor = VoiceProcessor::new(shared.params.load());

    // Pre-allocated 10-second mono 48 kHz buffer for safe speaker audition
    let mut audition_buf = vec![0.0_f32; MAX_AUDITION_SAMPLES].into_boxed_slice();
    let mut in_hop = [0.0_f32; 512];
    let mut out_hop = [0.0_f32; 512];
    let mut aud_in_hop = [0.0_f32; 512];
    let mut aud_out_hop = [0.0_f32; 512];
    let silence_hop = [0.0_f32; 512];

    let mut endpoints: Option<DspEndpoints> = None;
    let mut prev_mode = AuditionMode::Idle;
    let mut seen_record_seq = shared.audition_record_seq.load(Ordering::Acquire);

    while !shared.dsp_shutdown.load(Ordering::Relaxed) {
        if shared.dsp_pause_req.load(Ordering::Acquire) {
            shared.dsp_parked.store(true, Ordering::Release);
            while shared.dsp_pause_req.load(Ordering::Acquire)
                && !shared.dsp_shutdown.load(Ordering::Relaxed)
            {
                if let Ok(new_ep) = ep_rx.try_recv() {
                    endpoints = Some(new_ep);
                    processor.reset();
                }
                thread::sleep(Duration::from_millis(1));
            }
            if let Ok(new_ep) = ep_rx.try_recv() {
                endpoints = Some(new_ep);
                processor.reset();
            }
            shared.dsp_parked.store(false, Ordering::Release);
            continue;
        }

        if let Ok(new_ep) = ep_rx.try_recv() {
            endpoints = Some(new_ep);
            processor.reset();
        }

        let Some(ep) = endpoints.as_mut() else {
            thread::sleep(Duration::from_millis(2));
            continue;
        };

        let params = shared.params.load();
        let hop = if params.low_latency_hop { 128 } else { 256 };
        shared
            .latency_samples
            .store(processor.latency_samples() as u32, Ordering::Relaxed);

        let req_seq = shared.audition_record_seq.load(Ordering::Acquire);
        if req_seq != seen_record_seq {
            seen_record_seq = req_seq;
            shared.audition_recorded_samples.store(0, Ordering::Release);
            shared.audition_play_pos.store(0, Ordering::Release);
            shared
                .audition_mode
                .store(AuditionMode::Recording as u8, Ordering::Release);
            // Discard stale mic audio buffered during playback so recording starts fresh
            let avail = ep.in_rx.available();
            if avail > hop {
                ep.in_rx.discard(avail - hop);
            }
        }

        let mode_raw = shared.audition_mode.load(Ordering::Acquire);
        let mode = match mode_raw {
            1 => AuditionMode::Recording,
            2 => AuditionMode::Playing,
            _ => AuditionMode::Idle,
        };

        if mode != prev_mode {
            if mode == AuditionMode::Playing {
                audition_processor.reset();
            }
            prev_mode = mode;
        }

        // Branch 1: Audition Loopback Playback (Safe Speaker Verification)
        if mode == AuditionMode::Playing {
            // Always drain live mic ring during playback so SPSC_In stays healthy
            let avail_in = ep.in_rx.available();
            if avail_in > 1024 {
                ep.in_rx.discard(avail_in - 512);
            }

            let recorded_len = shared.audition_recorded_samples.load(Ordering::Acquire) as usize;
            if recorded_len < hop {
                let _ = shared.audition_mode.compare_exchange(
                    AuditionMode::Playing as u8,
                    AuditionMode::Idle as u8,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                continue;
            }

            // Pace playback to keep SPSC_Monitor_Out around ~1536..2560 samples
            if shared.monitor_active.load(Ordering::Relaxed)
                && ep.monitor_tx.available_read() > 2560
            {
                thread::sleep(Duration::from_millis(2));
                continue;
            }

            let mut play_pos = shared.audition_play_pos.load(Ordering::Relaxed) as usize;
            for i in 0..hop {
                if play_pos >= recorded_len {
                    play_pos = 0;
                }
                aud_in_hop[i] = audition_buf[play_pos];
                play_pos += 1;
            }
            shared
                .audition_play_pos
                .store(play_pos as u32, Ordering::Release);

            let wet = shared.audition_wet.load(Ordering::Acquire);
            let mut aud_params = params;
            aud_params.bypass = !wet;
            audition_processor.process_hop(&aud_in_hop[..hop], &mut aud_out_hop[..hop], &aud_params);
            shared.meters.store(&audition_processor.meters());

            if shared.primary_active.load(Ordering::Relaxed) {
                ep.primary_tx.push_slice(&silence_hop[..hop]);
            }
            if shared.monitor_active.load(Ordering::Relaxed) {
                ep.monitor_tx.push_slice(&aud_out_hop[..hop]);
            }

            // Keep diagnostics counters updated
            shared
                .primary_overruns
                .store(ep.primary_tx.overruns(), Ordering::Relaxed);
            shared
                .primary_underruns
                .store(ep.primary_tx.underruns(), Ordering::Relaxed);
            shared
                .monitor_overruns
                .store(ep.monitor_tx.overruns(), Ordering::Relaxed);
            shared
                .monitor_underruns
                .store(ep.monitor_tx.underruns(), Ordering::Relaxed);
            continue;
        }

        // Branch 2: Live Microphone Processing (Idle or Recording)
        let avail_in = ep.in_rx.available();
        if avail_in < hop {
            thread::sleep(Duration::from_micros(600));
            continue;
        }

        // Keep input ring latency tightly bounded (< ~85 ms)
        if avail_in > 4096 {
            ep.in_rx.discard(avail_in - 1024);
        }

        let read = ep.in_rx.pop_slice(&mut in_hop[..hop]);
        if read < hop {
            continue;
        }

        if mode == AuditionMode::Recording {
            let target = (shared.audition_target_samples.load(Ordering::Relaxed) as usize)
                .min(MAX_AUDITION_SAMPLES);
            let mut rec_pos = shared.audition_recorded_samples.load(Ordering::Relaxed) as usize;
            for &s in &in_hop[..hop] {
                if rec_pos < target {
                    audition_buf[rec_pos] = s;
                    rec_pos += 1;
                }
            }
            shared
                .audition_recorded_samples
                .store(rec_pos as u32, Ordering::Release);
            if rec_pos >= target {
                // Recording complete -> automatically switch to Playing Wet for immediate inspection
                shared.audition_wet.store(true, Ordering::Release);
                shared.audition_play_pos.store(0, Ordering::Release);
                shared
                    .audition_mode
                    .store(AuditionMode::Playing as u8, Ordering::Release);
            }
        }

        processor.process_hop(&in_hop[..hop], &mut out_hop[..hop], &params);
        shared.meters.store(&processor.meters());

        if shared.primary_active.load(Ordering::Relaxed) {
            ep.primary_tx.push_slice(&out_hop[..hop]);
        }

        // CRITICAL SAFETY: Monitor output is strictly muted during Audition Recording or when Monitor OFF
        let mon_on = shared.monitor_enabled.load(Ordering::Relaxed) && mode != AuditionMode::Recording;
        if shared.monitor_active.load(Ordering::Relaxed) {
            if mon_on {
                ep.monitor_tx.push_slice(&out_hop[..hop]);
            } else {
                ep.monitor_tx.push_slice(&silence_hop[..hop]);
            }
        }

        shared
            .in_overruns
            .store(ep.in_rx.overruns(), Ordering::Relaxed);
        shared
            .in_underruns
            .store(ep.in_rx.underruns(), Ordering::Relaxed);
        shared
            .primary_overruns
            .store(ep.primary_tx.overruns(), Ordering::Relaxed);
        shared
            .primary_underruns
            .store(ep.primary_tx.underruns(), Ordering::Relaxed);
        shared
            .monitor_overruns
            .store(ep.monitor_tx.overruns(), Ordering::Relaxed);
        shared
            .monitor_underruns
            .store(ep.monitor_tx.underruns(), Ordering::Relaxed);
    }
}

fn run_audio_control_loop(
    shared: Arc<SharedState>,
    ctrl_rx: mpsc::Receiver<ControlCmd>,
    ep_tx: mpsc::Sender<DspEndpoints>,
) {
    let host = cpal::default_host();
    let mut input_stream: Option<Stream> = None;
    let mut primary_stream: Option<Stream> = None;
    let mut monitor_stream: Option<Stream> = None;

    while let Ok(cmd) = ctrl_rx.recv() {
        match cmd {
            ControlCmd::Shutdown => {
                drop(input_stream.take());
                drop(primary_stream.take());
                drop(monitor_stream.take());
                shared.engine_running.store(false, Ordering::Relaxed);
                break;
            }
            ControlCmd::ApplyRouting {
                input_id,
                primary_id,
                monitor_id,
            } => {
                // 1. Stop all active streams first so no callbacks touch old ring buffers
                drop(input_stream.take());
                drop(primary_stream.take());
                drop(monitor_stream.take());
                shared.primary_active.store(false, Ordering::Relaxed);
                shared.monitor_active.store(false, Ordering::Relaxed);
                shared.engine_running.store(false, Ordering::Relaxed);

                // 2. Park DSP worker thread cleanly (zero mutexes in hot loop)
                shared.dsp_pause_req.store(true, Ordering::Release);
                while !shared.dsp_parked.load(Ordering::Acquire)
                    && !shared.dsp_shutdown.load(Ordering::Relaxed)
                {
                    thread::sleep(Duration::from_micros(300));
                }

                // 3. Create fresh independent SPSC ring buffers
                let (in_tx, in_rx) = spsc_channel(RING_CAPACITY);
                let (pri_tx, pri_rx) = spsc_channel(RING_CAPACITY);
                let (mon_tx, mon_rx) = spsc_channel(RING_CAPACITY);

                let _ = ep_tx.send(DspEndpoints {
                    in_rx,
                    primary_tx: pri_tx,
                    monitor_tx: mon_tx,
                });

                shared.dsp_pause_req.store(false, Ordering::Release);

                // 4. Build requested streams
                let mut errors: Vec<String> = Vec::new();
                let mut actual_in_name = None;
                let mut actual_pri_name = None;
                let mut actual_mon_name = None;

                if let Some(ref id) = input_id {
                    match find_input_device(&host, id) {
                        Some(dev) => match build_input_stream(&dev, in_tx, &shared) {
                            Ok((stream, rate, ch)) => {
                                if let Err(e) = stream.play() {
                                    errors.push(format!("Вход: {}", e));
                                } else {
                                    shared.input_rate.store(rate, Ordering::Relaxed);
                                    shared.input_channels.store(ch as u32, Ordering::Relaxed);
                                    actual_in_name = Some(id.clone());
                                    input_stream = Some(stream);
                                }
                            }
                            Err(e) => errors.push(format!("Вход: {}", e)),
                        },
                        None => errors.push(format!("Вход не найден: {}", id)),
                    }
                }

                if let Some(ref id) = primary_id {
                    match find_output_device(&host, id) {
                        Some(dev) => match build_output_stream(&dev, pri_rx, false, &shared) {
                            Ok((stream, rate, ch)) => {
                                if let Err(e) = stream.play() {
                                    errors.push(format!("Виртуальный выход: {}", e));
                                } else {
                                    shared.primary_rate.store(rate, Ordering::Relaxed);
                                    shared.primary_channels.store(ch as u32, Ordering::Relaxed);
                                    shared.primary_active.store(true, Ordering::Relaxed);
                                    actual_pri_name = Some(id.clone());
                                    primary_stream = Some(stream);
                                }
                            }
                            Err(e) => errors.push(format!("Виртуальный выход: {}", e)),
                        },
                        None => errors.push(format!("Выход не найден: {}", id)),
                    }
                }

                if let Some(ref id) = monitor_id {
                    match find_output_device(&host, id) {
                        Some(dev) => match build_output_stream(&dev, mon_rx, true, &shared) {
                            Ok((stream, rate, ch)) => {
                                if let Err(e) = stream.play() {
                                    errors.push(format!("Мониторинг: {}", e));
                                } else {
                                    shared.monitor_rate.store(rate, Ordering::Relaxed);
                                    shared.monitor_channels.store(ch as u32, Ordering::Relaxed);
                                    shared.monitor_active.store(true, Ordering::Relaxed);
                                    actual_mon_name = Some(id.clone());
                                    monitor_stream = Some(stream);
                                }
                            }
                            Err(e) => errors.push(format!("Мониторинг: {}", e)),
                        },
                        None => errors.push(format!("Монитор не найден: {}", id)),
                    }
                }

                let running = input_stream.is_some()
                    && (primary_stream.is_some() || monitor_stream.is_some());
                shared.engine_running.store(running, Ordering::Relaxed);

                if let Ok(mut guard) = shared.routing_names.lock() {
                    guard.input_id = actual_in_name;
                    guard.primary_id = actual_pri_name;
                    guard.monitor_id = actual_mon_name;
                    guard.last_error = if errors.is_empty() {
                        None
                    } else {
                        Some(errors.join(" | "))
                    };
                }
            }
        }
    }
}

fn find_input_device(host: &cpal::Host, id: &str) -> Option<Device> {
    host.input_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(id))
}

fn find_output_device(host: &cpal::Host, id: &str) -> Option<Device> {
    host.output_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(id))
}

fn negotiate_input_config(dev: &Device) -> Result<(StreamConfig, SampleFormat), String> {
    let default_cfg = dev
        .default_input_config()
        .map_err(|e| format!("Не удалось получить конфигурацию входа: {}", e))?;

    if let Ok(ranges) = dev.supported_input_configs() {
        let mut best: Option<(cpal::SupportedStreamConfigRange, SampleFormat)> = None;
        for r in ranges {
            if r.min_sample_rate().0 <= TARGET_RATE && r.max_sample_rate().0 >= TARGET_RATE {
                let fmt = r.sample_format();
                let is_better = match &best {
                    None => true,
                    Some((prev_r, prev_fmt)) => {
                        (*prev_fmt != SampleFormat::F32 && fmt == SampleFormat::F32)
                            || (fmt == *prev_fmt && r.channels() < prev_r.channels())
                    }
                };
                if is_better {
                    best = Some((r, fmt));
                }
            }
        }
        if let Some((range, fmt)) = best {
            let supported = range.with_sample_rate(cpal::SampleRate(TARGET_RATE));
            return Ok((supported.into(), fmt));
        }
    }

    let fmt = default_cfg.sample_format();
    Ok((default_cfg.into(), fmt))
}

fn negotiate_output_config(dev: &Device) -> Result<(StreamConfig, SampleFormat), String> {
    let default_cfg = dev
        .default_output_config()
        .map_err(|e| format!("Не удалось получить конфигурацию выхода: {}", e))?;

    if let Ok(ranges) = dev.supported_output_configs() {
        let mut best: Option<(cpal::SupportedStreamConfigRange, SampleFormat)> = None;
        for r in ranges {
            if r.min_sample_rate().0 <= TARGET_RATE && r.max_sample_rate().0 >= TARGET_RATE {
                let fmt = r.sample_format();
                let is_better = match &best {
                    None => true,
                    Some((prev_r, prev_fmt)) => {
                        (*prev_fmt != SampleFormat::F32 && fmt == SampleFormat::F32)
                            || (fmt == *prev_fmt && r.channels() == 2 && prev_r.channels() != 2)
                    }
                };
                if is_better {
                    best = Some((r, fmt));
                }
            }
        }
        if let Some((range, fmt)) = best {
            let supported = range.with_sample_rate(cpal::SampleRate(TARGET_RATE));
            return Ok((supported.into(), fmt));
        }
    }

    let fmt = default_cfg.sample_format();
    Ok((default_cfg.into(), fmt))
}

fn push_resampled_mono(
    tx: &mut SpscProducer,
    resampler: &mut CubicResampler,
    mono: &[f32],
    scratch: &mut [f32],
) {
    if resampler.is_bypass() {
        tx.push_slice(mono);
    } else {
        let n_out = resampler.process_all(mono, scratch);
        tx.push_slice(&scratch[..n_out]);
    }
}

fn build_input_stream(
    dev: &Device,
    mut tx: SpscProducer,
    shared: &Arc<SharedState>,
) -> Result<(Stream, u32, u16), String> {
    let (config, format) = negotiate_input_config(dev)?;
    let rate = config.sample_rate.0;
    let channels = config.channels.max(1);
    let mut resampler = CubicResampler::new(rate, TARGET_RATE);
    // Pre-allocated scratch buffers inside callback closure (zero heap allocation at runtime)
    let mut mono_scratch = vec![0.0_f32; 8192].into_boxed_slice();
    let mut resampled_scratch = vec![0.0_f32; 16384].into_boxed_slice();

    let err_shared = Arc::clone(shared);
    let err_fn = move |err| {
        if let Ok(mut g) = err_shared.routing_names.lock() {
            g.last_error = Some(format!("Ошибка аудиовхода: {}", err));
        }
    };

    let ch = channels as usize;
    let stream = match format {
        SampleFormat::F32 => dev.build_input_stream(
            &config,
            move |data: &[f32], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                for i in 0..frames {
                    let base = i * ch;
                    mono_scratch[i] = if ch == 1 {
                        data[base]
                    } else {
                        0.5 * (data[base] + data[base + 1])
                    };
                }
                push_resampled_mono(
                    &mut tx,
                    &mut resampler,
                    &mono_scratch[..frames],
                    &mut resampled_scratch,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => dev.build_input_stream(
            &config,
            move |data: &[i16], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                const SCALE: f32 = 1.0 / 32768.0;
                for i in 0..frames {
                    let base = i * ch;
                    mono_scratch[i] = if ch == 1 {
                        (data[base] as f32) * SCALE
                    } else {
                        0.5 * ((data[base] as f32) + (data[base + 1] as f32)) * SCALE
                    };
                }
                push_resampled_mono(
                    &mut tx,
                    &mut resampler,
                    &mono_scratch[..frames],
                    &mut resampled_scratch,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => dev.build_input_stream(
            &config,
            move |data: &[u16], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                const SCALE: f32 = 1.0 / 32768.0;
                for i in 0..frames {
                    let base = i * ch;
                    mono_scratch[i] = if ch == 1 {
                        ((data[base] as f32) - 32768.0) * SCALE
                    } else {
                        0.5 * (((data[base] as f32) - 32768.0) + ((data[base + 1] as f32) - 32768.0))
                            * SCALE
                    };
                }
                push_resampled_mono(
                    &mut tx,
                    &mut resampler,
                    &mono_scratch[..frames],
                    &mut resampled_scratch,
                );
            },
            err_fn,
            None,
        ),
        _ => return Err(format!("Неподдерживаемый формат входа: {:?}", format)),
    }
    .map_err(|e| format!("Не удалось открыть поток входа: {}", e))?;

    Ok((stream, rate, channels))
}

fn build_output_stream(
    dev: &Device,
    mut rx: SpscConsumer,
    is_monitor: bool,
    shared: &Arc<SharedState>,
) -> Result<(Stream, u32, u16), String> {
    let (config, format) = negotiate_output_config(dev)?;
    let rate = config.sample_rate.0;
    let channels = config.channels.max(1);
    let mut resampler = CubicResampler::new(TARGET_RATE, rate);
    let mut mono_scratch = vec![0.0_f32; 8192].into_boxed_slice();

    let err_shared = Arc::clone(shared);
    let err_fn = move |err| {
        if let Ok(mut g) = err_shared.routing_names.lock() {
            let label = if is_monitor {
                "Ошибка мониторинга"
            } else {
                "Ошибка виртуального выхода"
            };
            g.last_error = Some(format!("{}: {}", label, err));
        }
    };

    let ch = channels as usize;
    let pull_mono = move |rx: &mut SpscConsumer,
                          resampler: &mut CubicResampler,
                          mono_buf: &mut [f32],
                          frames: usize| {
        // Gentle clock-drift compensation: keep ring buffer fill bounded without clicks
        let avail = rx.available();
        if avail > 6144 {
            rx.discard(avail - 1536);
        } else if avail > 2816 {
            // Drop 1 sample per callback to smoothly catch up without audible glitches
            rx.discard(1);
        }
        resampler.pull_from_consumer(rx, &mut mono_buf[..frames]);
    };

    let stream = match format {
        SampleFormat::F32 => dev.build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                pull_mono(&mut rx, &mut resampler, &mut mono_scratch, frames);
                for (i, frame) in data.chunks_exact_mut(ch).take(frames).enumerate() {
                    let s = mono_scratch[i];
                    for sample in frame.iter_mut() {
                        *sample = s;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => dev.build_output_stream(
            &config,
            move |data: &mut [i16], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                pull_mono(&mut rx, &mut resampler, &mut mono_scratch, frames);
                for (i, frame) in data.chunks_exact_mut(ch).take(frames).enumerate() {
                    let v = (mono_scratch[i].clamp(-1.0, 1.0) * 32767.0) as i16;
                    for sample in frame.iter_mut() {
                        *sample = v;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => dev.build_output_stream(
            &config,
            move |data: &mut [u16], _| {
                let frames = (data.len() / ch).min(mono_scratch.len());
                pull_mono(&mut rx, &mut resampler, &mut mono_scratch, frames);
                for (i, frame) in data.chunks_exact_mut(ch).take(frames).enumerate() {
                    let v = ((mono_scratch[i].clamp(-1.0, 1.0) * 32767.0) + 32768.0) as u16;
                    for sample in frame.iter_mut() {
                        *sample = v;
                    }
                }
            },
            err_fn,
            None,
        ),
        _ => return Err(format!("Неподдерживаемый формат выхода: {:?}", format)),
    }
    .map_err(|e| format!("Не удалось открыть поток выхода: {}", e))?;

    Ok((stream, rate, channels))
}

#[cfg(test)]
mod tests {
    use super::{list_audio_devices, AudioEngine};
    use crate::dsp::DspParams;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn test_windows_audio_device_enumeration() {
        let list = list_audio_devices().expect("Device enumeration should not fail");
        println!(
            "Found {} input(s) and {} output(s)",
            list.inputs.len(),
            list.outputs.len()
        );
        for d in &list.inputs {
            println!("  IN:  {} ({} Hz, {} ch, 48k={})", d.name, d.default_sample_rate, d.channels, d.supports_48k);
        }
        for d in &list.outputs {
            println!("  OUT: {} ({} Hz, {} ch, 48k={}, vb={})", d.name, d.default_sample_rate, d.channels, d.supports_48k, d.is_vb_cable);
        }
    }

    #[test]
    fn test_audition_record_twice_cycle() {
        let engine = AudioEngine::new(DspParams::default());
        thread::sleep(Duration::from_millis(800));
        let diag = engine.get_diagnostics();
        println!("Diag: running={}, in={:?}, pri={:?}, mon={:?}, err={:?}",
            diag.engine_running, diag.input_device, diag.primary_device, diag.monitor_device, diag.last_error);

        // First recording (3s)
        engine.start_audition_recording(3);
        for _ in 0..45 {
            thread::sleep(Duration::from_millis(100));
            let st = engine.get_audition_status();
            if st.mode == "playing" {
                break;
            }
        }
        let st1 = engine.get_audition_status();
        println!("After rec 1: mode={}, rec_sec={:.2}", st1.mode, st1.recorded_seconds);
        assert!(st1.recorded_seconds >= 2.8, "Rec 1 failed: {:?}", st1);

        // Play for 2 seconds, then stop, then start second recording
        thread::sleep(Duration::from_secs(2));
        engine.stop_audition();
        thread::sleep(Duration::from_millis(200));
        engine.start_audition_recording(3);
        thread::sleep(Duration::from_millis(900));
        let st2 = engine.get_audition_status();
        let diag2 = engine.get_diagnostics();
        println!(
            "During rec 2: mode={}, rec_sec={:.2}, in_over={}, in_under={}, pri_over={}, mon_over={}",
            st2.mode, st2.recorded_seconds, diag2.in_overruns, diag2.in_underruns, diag2.primary_overruns, diag2.monitor_overruns
        );
        assert_eq!(st2.mode, "recording");
        assert!(st2.recorded_seconds > 0.3, "Rec 2 stuck at 0: {:?}", st2);
    }
}

