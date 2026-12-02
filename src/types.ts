export interface DspParams {
  bypass: boolean;
  input_gain_db: number;
  hpf_freq: number;
  gate_threshold_db: number;
  gate_ratio: number;
  gate_range_db: number;
  pitch_semitones: number;
  formant_semitones: number;
  crossover_freq: number;
  cepstral_lifter: number;
  low_latency_hop: boolean;
  eq_body_freq: number;
  eq_body_gain_db: number;
  eq_body_q: number;
  eq_mud_freq: number;
  eq_mud_gain_db: number;
  eq_mud_q: number;
  eq_presence_freq: number;
  eq_presence_gain_db: number;
  eq_presence_q: number;
  eq_air_freq: number;
  eq_air_gain_db: number;
  eq_air_q: number;
  warmth: number;
  deesser_threshold_db: number;
  deesser_max_reduction_db: number;
  comp_threshold_db: number;
  comp_ratio: number;
  comp_attack_ms: number;
  comp_release_ms: number;
  comp_makeup_db: number;
  output_gain_db: number;
  limiter_ceiling_db: number;
}

export interface Preset {
  id: string;
  name: string;
  params: DspParams;
}

export interface SavedWorkspace {
  active_preset_id: string | null;
  language: 'ru' | 'en' | null;
  params: DspParams;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  default_sample_rate: number;
  supports_48k: boolean;
  channels: number;
  is_vb_cable: boolean;
}

export interface AudioDeviceList {
  inputs: AudioDeviceInfo[];
  outputs: AudioDeviceInfo[];
}

export interface MetersDto {
  input_rms_db: number;
  input_peak_db: number;
  output_rms_db: number;
  output_peak_db: number;
  comp_gr_db: number;
  gate_open: boolean;
}

export interface DiagnosticsSnapshot {
  engine_running: boolean;
  input_device: string | null;
  input_rate: number;
  input_resampling: boolean;
  input_channels: number;
  primary_device: string | null;
  primary_rate: number;
  primary_resampling: boolean;
  primary_channels: number;
  monitor_device: string | null;
  monitor_rate: number;
  monitor_resampling: boolean;
  monitor_channels: number;
  monitor_enabled: boolean;
  internal_rate: number;
  latency_ms: number;
  in_overruns: number;
  in_underruns: number;
  primary_overruns: number;
  primary_underruns: number;
  monitor_overruns: number;
  monitor_underruns: number;
  last_error: string | null;
}

export interface AuditionStatus {
  mode: 'idle' | 'recording' | 'playing';
  wet: boolean;
  recorded_seconds: number;
  max_seconds: number;
  playback_progress: number;
}

export interface TelemetrySnapshot {
  meters: MetersDto;
  diagnostics: DiagnosticsSnapshot;
  audition: AuditionStatus;
}

export const DEFAULT_PARAMS: DspParams = {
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
};
