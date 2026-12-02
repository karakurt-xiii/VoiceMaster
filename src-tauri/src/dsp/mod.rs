//! Pure-Rust 9-stage Mono 48 kHz Studio Announcer DSP Pipeline (`std`-only, zero external crates).

pub mod biquad;
pub mod dynamics;
pub mod math;
pub mod ringbuf;
pub mod vocoder;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use biquad::{Biquad, DcBlocker, DelayLine, LinkwitzRiley4Crossover, LinkwitzRiley4Hpf};
use dynamics::{
    AsymmetricSaturator, CeilingLimiter, SoftGate, SoftKneeCompressor, SplitBandDeEsser,
};
use math::{db_to_lin, flush_denormal, lin_to_db, Smoother, INTERNAL_SAMPLE_RATE};
use vocoder::{CepstralVocoder, VOCODER_FFT_SIZE};

/// Plain data snapshot of all DSP parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DspParams {
    pub bypass: bool,
    pub input_gain_db: f32,
    pub hpf_freq: f32,
    pub gate_threshold_db: f32,
    pub gate_ratio: f32,
    pub gate_range_db: f32,
    pub pitch_semitones: f32,
    pub formant_semitones: f32,
    pub crossover_freq: f32,
    pub cepstral_lifter: u32,
    pub low_latency_hop: bool,
    pub eq_body_freq: f32,
    pub eq_body_gain_db: f32,
    pub eq_body_q: f32,
    pub eq_mud_freq: f32,
    pub eq_mud_gain_db: f32,
    pub eq_mud_q: f32,
    pub eq_presence_freq: f32,
    pub eq_presence_gain_db: f32,
    pub eq_presence_q: f32,
    pub eq_air_freq: f32,
    pub eq_air_gain_db: f32,
    pub eq_air_q: f32,
    pub warmth: f32,
    pub deesser_threshold_db: f32,
    pub deesser_max_reduction_db: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub comp_makeup_db: f32,
    pub output_gain_db: f32,
    pub limiter_ceiling_db: f32,
}

impl Default for DspParams {
    /// Default "Clean Voice" preset parameters.
    fn default() -> Self {
        Self {
            bypass: false,
            input_gain_db: 0.0,
            hpf_freq: 85.0,
            gate_threshold_db: -48.0,
            gate_ratio: 3.0,
            gate_range_db: 12.0,
            pitch_semitones: -0.8,
            formant_semitones: -0.5,
            crossover_freq: 4500.0,
            cepstral_lifter: 84,
            low_latency_hop: true,
            eq_body_freq: 120.0,
            eq_body_gain_db: 2.5,
            eq_body_q: 0.85,
            eq_mud_freq: 350.0,
            eq_mud_gain_db: -3.0,
            eq_mud_q: 1.4,
            eq_presence_freq: 3200.0,
            eq_presence_gain_db: 1.5,
            eq_presence_q: 1.2,
            eq_air_freq: 8500.0,
            eq_air_gain_db: 2.5,
            eq_air_q: 0.7,
            warmth: 0.0,
            deesser_threshold_db: -22.0,
            deesser_max_reduction_db: 5.0,
            comp_threshold_db: -22.0,
            comp_ratio: 3.0,
            comp_attack_ms: 15.0,
            comp_release_ms: 110.0,
            comp_makeup_db: 3.0,
            output_gain_db: 0.0,
            limiter_ceiling_db: -1.0,
        }
    }
}

/// Lock-free atomic parameter bridge between UI/control thread and DSP worker thread.
pub struct AtomicDspParams {
    bypass: AtomicBool,
    input_gain_db: AtomicU32,
    hpf_freq: AtomicU32,
    gate_threshold_db: AtomicU32,
    gate_ratio: AtomicU32,
    gate_range_db: AtomicU32,
    pitch_semitones: AtomicU32,
    formant_semitones: AtomicU32,
    crossover_freq: AtomicU32,
    cepstral_lifter: AtomicU32,
    low_latency_hop: AtomicBool,
    eq_body_freq: AtomicU32,
    eq_body_gain_db: AtomicU32,
    eq_body_q: AtomicU32,
    eq_mud_freq: AtomicU32,
    eq_mud_gain_db: AtomicU32,
    eq_mud_q: AtomicU32,
    eq_presence_freq: AtomicU32,
    eq_presence_gain_db: AtomicU32,
    eq_presence_q: AtomicU32,
    eq_air_freq: AtomicU32,
    eq_air_gain_db: AtomicU32,
    eq_air_q: AtomicU32,
    warmth: AtomicU32,
    deesser_threshold_db: AtomicU32,
    deesser_max_reduction_db: AtomicU32,
    comp_threshold_db: AtomicU32,
    comp_ratio: AtomicU32,
    comp_attack_ms: AtomicU32,
    comp_release_ms: AtomicU32,
    comp_makeup_db: AtomicU32,
    output_gain_db: AtomicU32,
    limiter_ceiling_db: AtomicU32,
}

impl Default for AtomicDspParams {
    fn default() -> Self {
        Self::new(DspParams::default())
    }
}

impl AtomicDspParams {
    pub fn new(p: DspParams) -> Self {
        Self {
            bypass: AtomicBool::new(p.bypass),
            input_gain_db: AtomicU32::new(p.input_gain_db.to_bits()),
            hpf_freq: AtomicU32::new(p.hpf_freq.to_bits()),
            gate_threshold_db: AtomicU32::new(p.gate_threshold_db.to_bits()),
            gate_ratio: AtomicU32::new(p.gate_ratio.to_bits()),
            gate_range_db: AtomicU32::new(p.gate_range_db.to_bits()),
            pitch_semitones: AtomicU32::new(p.pitch_semitones.to_bits()),
            formant_semitones: AtomicU32::new(p.formant_semitones.to_bits()),
            crossover_freq: AtomicU32::new(p.crossover_freq.to_bits()),
            cepstral_lifter: AtomicU32::new(p.cepstral_lifter),
            low_latency_hop: AtomicBool::new(p.low_latency_hop),
            eq_body_freq: AtomicU32::new(p.eq_body_freq.to_bits()),
            eq_body_gain_db: AtomicU32::new(p.eq_body_gain_db.to_bits()),
            eq_body_q: AtomicU32::new(p.eq_body_q.to_bits()),
            eq_mud_freq: AtomicU32::new(p.eq_mud_freq.to_bits()),
            eq_mud_gain_db: AtomicU32::new(p.eq_mud_gain_db.to_bits()),
            eq_mud_q: AtomicU32::new(p.eq_mud_q.to_bits()),
            eq_presence_freq: AtomicU32::new(p.eq_presence_freq.to_bits()),
            eq_presence_gain_db: AtomicU32::new(p.eq_presence_gain_db.to_bits()),
            eq_presence_q: AtomicU32::new(p.eq_presence_q.to_bits()),
            eq_air_freq: AtomicU32::new(p.eq_air_freq.to_bits()),
            eq_air_gain_db: AtomicU32::new(p.eq_air_gain_db.to_bits()),
            eq_air_q: AtomicU32::new(p.eq_air_q.to_bits()),
            warmth: AtomicU32::new(p.warmth.to_bits()),
            deesser_threshold_db: AtomicU32::new(p.deesser_threshold_db.to_bits()),
            deesser_max_reduction_db: AtomicU32::new(p.deesser_max_reduction_db.to_bits()),
            comp_threshold_db: AtomicU32::new(p.comp_threshold_db.to_bits()),
            comp_ratio: AtomicU32::new(p.comp_ratio.to_bits()),
            comp_attack_ms: AtomicU32::new(p.comp_attack_ms.to_bits()),
            comp_release_ms: AtomicU32::new(p.comp_release_ms.to_bits()),
            comp_makeup_db: AtomicU32::new(p.comp_makeup_db.to_bits()),
            output_gain_db: AtomicU32::new(p.output_gain_db.to_bits()),
            limiter_ceiling_db: AtomicU32::new(p.limiter_ceiling_db.to_bits()),
        }
    }

    pub fn store(&self, p: &DspParams) {
        self.bypass.store(p.bypass, Ordering::Relaxed);
        self.input_gain_db.store(p.input_gain_db.to_bits(), Ordering::Relaxed);
        self.hpf_freq.store(p.hpf_freq.to_bits(), Ordering::Relaxed);
        self.gate_threshold_db.store(p.gate_threshold_db.to_bits(), Ordering::Relaxed);
        self.gate_ratio.store(p.gate_ratio.to_bits(), Ordering::Relaxed);
        self.gate_range_db.emit_or_store(p.gate_range_db);
        self.pitch_semitones.store(p.pitch_semitones.to_bits(), Ordering::Relaxed);
        self.formant_semitones.store(p.formant_semitones.to_bits(), Ordering::Relaxed);
        self.crossover_freq.store(p.crossover_freq.to_bits(), Ordering::Relaxed);
        self.cepstral_lifter.store(p.cepstral_lifter, Ordering::Relaxed);
        self.low_latency_hop.store(p.low_latency_hop, Ordering::Relaxed);
        self.eq_body_freq.store(p.eq_body_freq.to_bits(), Ordering::Relaxed);
        self.eq_body_gain_db.store(p.eq_body_gain_db.to_bits(), Ordering::Relaxed);
        self.eq_body_q.store(p.eq_body_q.to_bits(), Ordering::Relaxed);
        self.eq_mud_freq.store(p.eq_mud_freq.to_bits(), Ordering::Relaxed);
        self.eq_mud_gain_db.store(p.eq_mud_gain_db.to_bits(), Ordering::Relaxed);
        self.eq_mud_q.store(p.eq_mud_q.to_bits(), Ordering::Relaxed);
        self.eq_presence_freq.store(p.eq_presence_freq.to_bits(), Ordering::Relaxed);
        self.eq_presence_gain_db.store(p.eq_presence_gain_db.to_bits(), Ordering::Relaxed);
        self.eq_presence_q.store(p.eq_presence_q.to_bits(), Ordering::Relaxed);
        self.eq_air_freq.store(p.eq_air_freq.to_bits(), Ordering::Relaxed);
        self.eq_air_gain_db.store(p.eq_air_gain_db.to_bits(), Ordering::Relaxed);
        self.eq_air_q.store(p.eq_air_q.to_bits(), Ordering::Relaxed);
        self.warmth.store(p.warmth.to_bits(), Ordering::Relaxed);
        self.deesser_threshold_db.store(p.deesser_threshold_db.to_bits(), Ordering::Relaxed);
        self.deesser_max_reduction_db.store(p.deesser_max_reduction_db.to_bits(), Ordering::Relaxed);
        self.comp_threshold_db.store(p.comp_threshold_db.to_bits(), Ordering::Relaxed);
        self.comp_ratio.store(p.comp_ratio.to_bits(), Ordering::Relaxed);
        self.comp_attack_ms.store(p.comp_attack_ms.to_bits(), Ordering::Relaxed);
        self.comp_release_ms.store(p.comp_release_ms.to_bits(), Ordering::Relaxed);
        self.comp_makeup_db.store(p.comp_makeup_db.to_bits(), Ordering::Relaxed);
        self.output_gain_db.store(p.output_gain_db.to_bits(), Ordering::Relaxed);
        self.limiter_ceiling_db.store(p.limiter_ceiling_db.to_bits(), Ordering::Relaxed);
    }

    pub fn load(&self) -> DspParams {
        DspParams {
            bypass: self.bypass.load(Ordering::Relaxed),
            input_gain_db: f32::from_bits(self.input_gain_db.load(Ordering::Relaxed)),
            hpf_freq: f32::from_bits(self.hpf_freq.load(Ordering::Relaxed)),
            gate_threshold_db: f32::from_bits(self.gate_threshold_db.load(Ordering::Relaxed)),
            gate_ratio: f32::from_bits(self.gate_ratio.load(Ordering::Relaxed)),
            gate_range_db: f32::from_bits(self.gate_range_db.load(Ordering::Relaxed)),
            pitch_semitones: f32::from_bits(self.pitch_semitones.load(Ordering::Relaxed)),
            formant_semitones: f32::from_bits(self.formant_semitones.load(Ordering::Relaxed)),
            crossover_freq: f32::from_bits(self.crossover_freq.load(Ordering::Relaxed)),
            cepstral_lifter: self.cepstral_lifter.load(Ordering::Relaxed),
            low_latency_hop: self.low_latency_hop.load(Ordering::Relaxed),
            eq_body_freq: f32::from_bits(self.eq_body_freq.load(Ordering::Relaxed)),
            eq_body_gain_db: f32::from_bits(self.eq_body_gain_db.load(Ordering::Relaxed)),
            eq_body_q: f32::from_bits(self.eq_body_q.load(Ordering::Relaxed)),
            eq_mud_freq: f32::from_bits(self.eq_mud_freq.load(Ordering::Relaxed)),
            eq_mud_gain_db: f32::from_bits(self.eq_mud_gain_db.load(Ordering::Relaxed)),
            eq_mud_q: f32::from_bits(self.eq_mud_q.load(Ordering::Relaxed)),
            eq_presence_freq: f32::from_bits(self.eq_presence_freq.load(Ordering::Relaxed)),
            eq_presence_gain_db: f32::from_bits(self.eq_presence_gain_db.load(Ordering::Relaxed)),
            eq_presence_q: f32::from_bits(self.eq_presence_q.load(Ordering::Relaxed)),
            eq_air_freq: f32::from_bits(self.eq_air_freq.load(Ordering::Relaxed)),
            eq_air_gain_db: f32::from_bits(self.eq_air_gain_db.load(Ordering::Relaxed)),
            eq_air_q: f32::from_bits(self.eq_air_q.load(Ordering::Relaxed)),
            warmth: f32::from_bits(self.warmth.load(Ordering::Relaxed)),
            deesser_threshold_db: f32::from_bits(self.deesser_threshold_db.load(Ordering::Relaxed)),
            deesser_max_reduction_db: f32::from_bits(self.deesser_max_reduction_db.load(Ordering::Relaxed)),
            comp_threshold_db: f32::from_bits(self.comp_threshold_db.load(Ordering::Relaxed)),
            comp_ratio: f32::from_bits(self.comp_ratio.load(Ordering::Relaxed)),
            comp_attack_ms: f32::from_bits(self.comp_attack_ms.load(Ordering::Relaxed)),
            comp_release_ms: f32::from_bits(self.comp_release_ms.load(Ordering::Relaxed)),
            comp_makeup_db: f32::from_bits(self.comp_makeup_db.load(Ordering::Relaxed)),
            output_gain_db: f32::from_bits(self.output_gain_db.load(Ordering::Relaxed)),
            limiter_ceiling_db: f32::from_bits(self.limiter_ceiling_db.load(Ordering::Relaxed)),
        }
    }
}

trait AtomicF32StoreExt {
    fn emit_or_store(&self, val: f32);
}

impl AtomicF32StoreExt for AtomicU32 {
    #[inline]
    fn emit_or_store(&self, val: f32) {
        self.store(val.to_bits(), Ordering::Relaxed);
    }
}

/// Real-time metering snapshot for UI display.
#[derive(Clone, Copy, Debug, Default)]
pub struct MeterSnapshot {
    pub input_rms_db: f32,
    pub input_peak_db: f32,
    pub output_rms_db: f32,
    pub output_peak_db: f32,
    pub comp_gr_db: f32,
    pub gate_open: bool,
}

/// Lock-free metering bridge updated by the DSP worker thread.
pub struct AtomicMeters {
    input_rms_db: AtomicU32,
    input_peak_db: AtomicU32,
    output_rms_db: AtomicU32,
    output_peak_db: AtomicU32,
    comp_gr_db: AtomicU32,
    gate_open: AtomicBool,
}

impl Default for AtomicMeters {
    fn default() -> Self {
        Self {
            input_rms_db: AtomicU32::new((-90.0_f32).to_bits()),
            input_peak_db: AtomicU32::new((-90.0_f32).to_bits()),
            output_rms_db: AtomicU32::new((-90.0_f32).to_bits()),
            output_peak_db: AtomicU32::new((-90.0_f32).to_bits()),
            comp_gr_db: AtomicU32::new((0.0_f32).to_bits()),
            gate_open: AtomicBool::new(false),
        }
    }
}

impl AtomicMeters {
    pub fn store(&self, m: &MeterSnapshot) {
        self.input_rms_db.store(m.input_rms_db.to_bits(), Ordering::Relaxed);
        self.input_peak_db.store(m.input_peak_db.to_bits(), Ordering::Relaxed);
        self.output_rms_db.store(m.output_rms_db.to_bits(), Ordering::Relaxed);
        self.output_peak_db.store(m.output_peak_db.to_bits(), Ordering::Relaxed);
        self.comp_gr_db.store(m.comp_gr_db.to_bits(), Ordering::Relaxed);
        self.gate_open.store(m.gate_open, Ordering::Relaxed);
    }

    pub fn load(&self) -> MeterSnapshot {
        MeterSnapshot {
            input_rms_db: f32::from_bits(self.input_rms_db.load(Ordering::Relaxed)),
            input_peak_db: f32::from_bits(self.input_peak_db.load(Ordering::Relaxed)),
            output_rms_db: f32::from_bits(self.output_rms_db.load(Ordering::Relaxed)),
            output_peak_db: f32::from_bits(self.output_peak_db.load(Ordering::Relaxed)),
            comp_gr_db: f32::from_bits(self.comp_gr_db.load(Ordering::Relaxed)),
            gate_open: self.gate_open.load(Ordering::Relaxed),
        }
    }
}

/// Complete 9-stage Mono 48 kHz Studio Announcer Voice Processor.
/// Pre-allocates all scratch buffers at construction; zero allocations in `process_hop` / `process_block`.
pub struct VoiceProcessor {
    fs: f32,

    // Stage 1: Input trim, DC blocker, LR4 HPF
    dc_blocker: DcBlocker,
    hpf: LinkwitzRiley4Hpf,

    // Stage 2: Soft gate / downward expander
    gate: SoftGate,

    // Stage 3: LR4 crossover + Phase-locked cepstral vocoder + exact N-H HighBand delay
    crossover: LinkwitzRiley4Crossover,
    vocoder: CepstralVocoder,
    high_delay: DelayLine,

    // Stage 4: 4-band Parametric EQ
    eq_body: Biquad,
    eq_mud: Biquad,
    eq_presence: Biquad,
    eq_air: Biquad,
    last_eq_state: [f32; 12],

    // Stage 5: Asymmetric saturator
    saturator: AsymmetricSaturator,

    // Stage 6: Split-band de-esser
    deesser: SplitBandDeEsser,

    // Stage 7: Broadcast soft-knee compressor
    compressor: SoftKneeCompressor,

    // Stage 8: Output ceiling limiter
    limiter: CeilingLimiter,

    // Stage 9: Time-aligned bypass delay & smoothers
    dry_delay: DelayLine,
    sm_input_gain: Smoother,
    sm_hpf_freq: Smoother,
    sm_pitch: Smoother,
    sm_formant: Smoother,
    sm_crossover: Smoother,
    sm_warmth: Smoother,
    sm_comp_ratio: Smoother,
    sm_comp_makeup: Smoother,
    sm_output_gain: Smoother,
    sm_wet: Smoother,

    // Pre-allocated hop buffers (max hop = 512)
    low_hop: [f32; 512],
    low_voc_hop: [f32; 512],
    high_hop: [f32; 512],
    dry_hop: [f32; 512],
    staging_in: [f32; 512],
    staging_out: [f32; 512],
    staging_pos: usize,

    // Smoothed meter ballistics
    in_rms_sq: f32,
    in_peak_env: f32,
    out_rms_sq: f32,
    out_peak_env: f32,
    meter_release: f32,
    last_meters: MeterSnapshot,
}

impl VoiceProcessor {
    pub fn new(initial: DspParams) -> Self {
        let fs = INTERNAL_SAMPLE_RATE;
        let hop = if initial.low_latency_hop { 128 } else { 256 };
        let vocoder = CepstralVocoder::new(hop, initial.cepstral_lifter as usize);
        let voc_delay = vocoder.latency_samples();
        let limiter_lookahead = ((fs * 0.0015).round() as usize).clamp(16, 128);

        let mut eq_body = Biquad::identity();
        let mut eq_mud = Biquad::identity();
        let mut eq_presence = Biquad::identity();
        let mut eq_air = Biquad::identity();
        eq_body.set_low_shelf(fs, initial.eq_body_freq, initial.eq_body_q, initial.eq_body_gain_db);
        eq_mud.set_peaking(fs, initial.eq_mud_freq, initial.eq_mud_q, initial.eq_mud_gain_db);
        eq_presence.set_peaking(fs, initial.eq_presence_freq, initial.eq_presence_q, initial.eq_presence_gain_db);
        eq_air.set_high_shelf(fs, initial.eq_air_freq, initial.eq_air_q, initial.eq_air_gain_db);

        let last_eq_state = [
            initial.eq_body_freq,
            initial.eq_body_gain_db,
            initial.eq_body_q,
            initial.eq_mud_freq,
            initial.eq_mud_gain_db,
            initial.eq_mud_q,
            initial.eq_presence_freq,
            initial.eq_presence_gain_db,
            initial.eq_presence_q,
            initial.eq_air_freq,
            initial.eq_air_gain_db,
            initial.eq_air_q,
        ];

        Self {
            fs,
            dc_blocker: DcBlocker::new(0.995),
            hpf: LinkwitzRiley4Hpf::new(fs, initial.hpf_freq),
            gate: SoftGate::new(fs),
            crossover: LinkwitzRiley4Crossover::new(fs, initial.crossover_freq),
            vocoder,
            high_delay: DelayLine::new(VOCODER_FFT_SIZE, voc_delay),
            eq_body,
            eq_mud,
            eq_presence,
            eq_air,
            last_eq_state,
            saturator: AsymmetricSaturator::new(fs),
            deesser: SplitBandDeEsser::new(fs),
            compressor: SoftKneeCompressor::new(fs),
            limiter: CeilingLimiter::new(fs),
            dry_delay: DelayLine::new(VOCODER_FFT_SIZE + 256, voc_delay + limiter_lookahead),
            sm_input_gain: Smoother::new(db_to_lin(initial.input_gain_db), 15.0, fs),
            sm_hpf_freq: Smoother::new(initial.hpf_freq, 15.0, fs),
            sm_pitch: Smoother::new(initial.pitch_semitones, 15.0, fs),
            sm_formant: Smoother::new(initial.formant_semitones, 15.0, fs),
            sm_crossover: Smoother::new(initial.crossover_freq, 15.0, fs),
            sm_warmth: Smoother::new(initial.warmth, 15.0, fs),
            sm_comp_ratio: Smoother::new(initial.comp_ratio, 15.0, fs),
            sm_comp_makeup: Smoother::new(initial.comp_makeup_db, 15.0, fs),
            sm_output_gain: Smoother::new(db_to_lin(initial.output_gain_db), 15.0, fs),
            sm_wet: Smoother::new(if initial.bypass { 0.0 } else { 1.0 }, 15.0, fs),
            low_hop: [0.0; 512],
            low_voc_hop: [0.0; 512],
            high_hop: [0.0; 512],
            dry_hop: [0.0; 512],
            staging_in: [0.0; 512],
            staging_out: [0.0; 512],
            staging_pos: 0,
            in_rms_sq: 0.0,
            in_peak_env: 0.0,
            out_rms_sq: 0.0,
            out_peak_env: 0.0,
            meter_release: (-1.0 / (0.18 * fs)).exp(),
            last_meters: MeterSnapshot::default(),
        }
    }

    pub fn hop_size(&self) -> usize {
        self.vocoder.hop_size()
    }

    pub fn latency_samples(&self) -> usize {
        self.dry_delay.delay()
    }

    pub fn meters(&self) -> MeterSnapshot {
        self.last_meters
    }

    pub fn reset(&mut self) {
        self.dc_blocker.reset();
        self.hpf.reset();
        self.gate.reset();
        self.crossover.reset();
        self.vocoder.reset();
        self.high_delay.reset();
        self.eq_body.reset();
        self.eq_mud.reset();
        self.eq_presence.reset();
        self.eq_air.reset();
        self.saturator.reset();
        self.deesser.reset();
        self.compressor.reset();
        self.limiter.reset();
        self.dry_delay.reset();
        self.staging_in.fill(0.0);
        self.staging_out.fill(0.0);
        self.staging_pos = 0;
        self.in_rms_sq = 0.0;
        self.in_peak_env = 0.0;
        self.out_rms_sq = 0.0;
        self.out_peak_env = 0.0;
    }

    fn update_eq_if_needed(&mut self, p: &DspParams) {
        let next = [
            p.eq_body_freq,
            p.eq_body_gain_db,
            p.eq_body_q,
            p.eq_mud_freq,
            p.eq_mud_gain_db,
            p.eq_mud_q,
            p.eq_presence_freq,
            p.eq_presence_gain_db,
            p.eq_presence_q,
            p.eq_air_freq,
            p.eq_air_gain_db,
            p.eq_air_q,
        ];
        if (next[0] - self.last_eq_state[0]).abs() > 0.01
            || (next[1] - self.last_eq_state[1]).abs() > 0.005
            || (next[2] - self.last_eq_state[2]).abs() > 0.005
        {
            self.eq_body.set_low_shelf(self.fs, next[0], next[2], next[1]);
        }
        if (next[3] - self.last_eq_state[3]).abs() > 0.01
            || (next[4] - self.last_eq_state[4]).abs() > 0.005
            || (next[5] - self.last_eq_state[5]).abs() > 0.005
        {
            self.eq_mud.set_peaking(self.fs, next[3], next[5], next[4]);
        }
        if (next[6] - self.last_eq_state[6]).abs() > 0.01
            || (next[7] - self.last_eq_state[7]).abs() > 0.005
            || (next[8] - self.last_eq_state[8]).abs() > 0.005
        {
            self.eq_presence.set_peaking(self.fs, next[6], next[8], next[7]);
        }
        if (next[9] - self.last_eq_state[9]).abs() > 0.01
            || (next[10] - self.last_eq_state[10]).abs() > 0.005
            || (next[11] - self.last_eq_state[11]).abs() > 0.005
        {
            self.eq_air.set_high_shelf(self.fs, next[9], next[11], next[10]);
        }
        self.last_eq_state = next;
    }

    /// Processes exactly one vocoder hop (`H` = 256 or 128 samples) with zero allocations.
    pub fn process_hop(&mut self, input: &[f32], output: &mut [f32], p: &DspParams) {
        let target_hop = if p.low_latency_hop { 128 } else { 256 };
        if target_hop != self.vocoder.hop_size() && input.len() == target_hop {
            self.vocoder.set_hop_size(target_hop);
            let voc_delay = self.vocoder.latency_samples();
            self.high_delay.set_delay(voc_delay);
            let limiter_lookahead = ((self.fs * 0.0015).round() as usize).clamp(16, 128);
            self.dry_delay.set_delay(voc_delay + limiter_lookahead);
            self.high_delay.reset();
            self.dry_delay.reset();
        }

        let h = self.vocoder.hop_size();
        debug_assert_eq!(input.len(), h);
        debug_assert_eq!(output.len(), h);

        self.vocoder.set_lifter_cutoff(p.cepstral_lifter as usize);
        self.update_eq_if_needed(p);
        self.compressor.set_times(p.comp_attack_ms, p.comp_release_ms);

        self.sm_input_gain.set_target(db_to_lin(p.input_gain_db.clamp(-24.0, 30.0)));
        self.sm_hpf_freq.set_target(p.hpf_freq.clamp(20.0, 300.0));
        self.sm_pitch.set_target(p.pitch_semitones.clamp(-12.0, 12.0));
        self.sm_formant.set_target(p.formant_semitones.clamp(-12.0, 12.0));
        self.sm_crossover.set_target(p.crossover_freq.clamp(1500.0, 12000.0));
        self.sm_warmth.set_target(p.warmth.clamp(0.0, 1.0));
        self.sm_comp_ratio.set_target(p.comp_ratio.clamp(1.0, 12.0));
        self.sm_comp_makeup.set_target(p.comp_makeup_db.clamp(-12.0, 24.0));
        self.sm_output_gain.set_target(db_to_lin(p.output_gain_db.clamp(-24.0, 24.0)));
        self.sm_wet.set_target(if p.bypass { 0.0 } else { 1.0 });

        let rel = self.meter_release;
        let rms_a = 1.0 - rel;

        // Stages 1, 2, and 3a (LR4 Split + HighBand Delay)
        for i in 0..h {
            let raw = flush_denormal(input[i]);
            self.dry_hop[i] = self.dry_delay.process(raw);

            let abs_in = raw.abs();
            self.in_rms_sq = flush_denormal(rel * self.in_rms_sq + rms_a * (raw * raw));
            self.in_peak_env = if abs_in > self.in_peak_env {
                abs_in
            } else {
                flush_denormal(rel * self.in_peak_env)
            };

            let gain = self.sm_input_gain.next();
            let hpf_f = self.sm_hpf_freq.next();
            if (i & 7) == 0 {
                self.hpf.set_frequency(hpf_f);
                self.crossover.set_frequency(self.sm_crossover.next());
            } else {
                let _ = self.sm_crossover.next();
            }

            // Stage 1: Input trim -> DC Blocker -> LR4 HPF
            let s1 = self.hpf.process(self.dc_blocker.process(raw * gain));

            // Stage 2: Soft Gate / Downward Expander
            let s2 = self.gate.process(s1, p.gate_threshold_db, p.gate_ratio, p.gate_range_db);

            // Stage 3a: LR4 Crossover split + exact sample delay on HighBand
            let (low, high) = self.crossover.process(s2);
            self.low_hop[i] = low;
            self.high_hop[i] = self.high_delay.process(high);
        }

        // Advance per-sample smoothers for pitch/formant across the hop
        let mut pitch_val = self.sm_pitch.current();
        let mut formant_val = self.sm_formant.current();
        for _ in 0..h {
            pitch_val = self.sm_pitch.next();
            formant_val = self.sm_formant.next();
        }

        // Stage 3b: Cepstral Phase-Locked Vocoder on LowBand
        self.vocoder.process_hop(
            &self.low_hop[..h],
            &mut self.low_voc_hop[..h],
            pitch_val,
            formant_val,
            false,
        );

        // Stages 3c (recombine), 4 (EQ), 5 (Saturation), 6 (De-Esser), 7 (Comp), 8 (Limiter), 9 (Bypass)
        for i in 0..h {
            let recombined = flush_denormal(self.low_voc_hop[i] + self.high_hop[i]);

            // Stage 4: 4-Band Studio Announcer Parametric EQ
            let eq1 = self.eq_body.process(recombined);
            let eq2 = self.eq_mud.process(eq1);
            let eq3 = self.eq_presence.process(eq2);
            let eq4 = self.eq_air.process(eq3);

            // Stage 5: Asymmetric Harmonic Saturation (even-harmonic warmth)
            let warmth = self.sm_warmth.next();
            let sat = self.saturator.process(eq4, warmth);

            // Stage 6: Split-Band De-Esser
            let deessed = self.deesser.process(sat, p.deesser_threshold_db, p.deesser_max_reduction_db);

            // Stage 7: Broadcast Soft-Knee Compressor + Output Trim
            let ratio = self.sm_comp_ratio.next();
            let makeup = self.sm_comp_makeup.next();
            let comp = self.compressor.process(deessed, p.comp_threshold_db, ratio, makeup);
            let trimmed = comp * self.sm_output_gain.next();

            // Stage 8: Output Ceiling Limiter
            let limited = self.limiter.process(trimmed, p.limiter_ceiling_db);

            // Stage 9: Smooth Master Bypass Crossfade & Output Metering
            let wet = self.sm_wet.next();
            let out = flush_denormal(limited * wet + self.dry_hop[i] * (1.0 - wet));
            output[i] = out;

            let abs_out = out.abs();
            self.out_rms_sq = flush_denormal(rel * self.out_rms_sq + rms_a * (out * out));
            self.out_peak_env = if abs_out > self.out_peak_env {
                abs_out
            } else {
                flush_denormal(rel * self.out_peak_env)
            };
        }

        self.last_meters = MeterSnapshot {
            input_rms_db: lin_to_db(self.in_rms_sq.sqrt()).clamp(-90.0, 6.0),
            input_peak_db: lin_to_db(self.in_peak_env).clamp(-90.0, 6.0),
            output_rms_db: lin_to_db(self.out_rms_sq.sqrt()).clamp(-90.0, 6.0),
            output_peak_db: lin_to_db(self.out_peak_env).clamp(-90.0, 6.0),
            comp_gr_db: self.compressor.gain_reduction_db(),
            gate_open: self.gate.is_open(),
        };
    }

    /// Processes an arbitrary-length slice of mono 48 kHz samples by staging into `H`-sample hops.
    pub fn process_block(&mut self, input: &[f32], output: &mut [f32], p: &DspParams) {
        let len = input.len().min(output.len());
        let h = if p.low_latency_hop { 128 } else { 256 };
        if self.staging_pos >= h {
            self.staging_pos = 0;
        }

        for i in 0..len {
            let pos = self.staging_pos;
            let out_sample = self.staging_out[pos];
            self.staging_in[pos] = input[i];
            output[i] = out_sample;
            self.staging_pos = pos + 1;

            if self.staging_pos == h {
                let mut tmp_in = [0.0_f32; 512];
                let mut tmp_out = [0.0_f32; 512];
                tmp_in[..h].copy_from_slice(&self.staging_in[..h]);
                self.process_hop(&tmp_in[..h], &mut tmp_out[..h], p);
                self.staging_out[..h].copy_from_slice(&tmp_out[..h]);
                self.staging_pos = 0;
            }
        }
    }
}
