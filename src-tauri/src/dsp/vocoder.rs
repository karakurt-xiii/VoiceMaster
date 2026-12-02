//! Hybrid Zero-Robotic Voice Pitch & Formant Engine:
//! 1. Time-Domain NCC-Synchronized Dual-Head Pitch Shifter (TD-WSOLA) — preserves
//!    natural glottal waveform & transients without STFT phase-vocoder metal.
//! 2. Zero-Phase Peak-Envelope Cepstral Formant Filter — shifts vocal-tract
//!    resonances (`beta_f = alpha_f / alpha_p`) purely in magnitude, keeping phase 100% intact.

use std::f32::consts::PI;

use super::math::{flush_denormal, Complex, FftPlan};

pub const VOCODER_FFT_SIZE: usize = 1024;
pub const VOCODER_HALF_SIZE: usize = VOCODER_FFT_SIZE / 2;

const TD_RING_SIZE: usize = 4096;
const TD_RING_MASK: usize = TD_RING_SIZE - 1;
const XFADE_LEN: usize = 384; // 8 ms raised-cosine splice at 48 kHz
const CORR_WIN: usize = 256; // ~5.3 ms correlation window

/// Time-Domain NCC-Synchronized Dual-Head Pitch Shifter.
/// Shifts both pitch and formants naturally in time-domain by `alpha_p`,
/// locking grain splices onto exact glottal pitch periods via Normalized Cross-Correlation.
pub struct TimeDomainPitchShifter {
    ring: Box<[f32]>,
    write_idx: usize,
    delay: [f64; 2],
    head_active: usize,
    xfading: bool,
    xfade_pos: usize,
    was_bypassed: bool,
    bypass_xfade: f32,
}

impl TimeDomainPitchShifter {
    pub fn new() -> Self {
        Self {
            ring: vec![0.0; TD_RING_SIZE].into_boxed_slice(),
            write_idx: 0,
            delay: [256.0, 256.0],
            head_active: 0,
            xfading: false,
            xfade_pos: 0,
            was_bypassed: true,
            bypass_xfade: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_idx = 0;
        self.delay = [256.0, 256.0];
        self.head_active = 0;
        self.xfading = false;
        self.xfade_pos = 0;
        self.was_bypassed = true;
        self.bypass_xfade = 0.0;
    }

    #[inline]
    fn read_cubic(&self, delay_samples: f64) -> f32 {
        let d = delay_samples.clamp(2.0, (TD_RING_SIZE - 8) as f64);
        let d_int = d.floor() as usize;
        let frac = (d - d_int as f64) as f32;
        // Position back from write_idx (write_idx points to next free slot; latest sample is write_idx - 1)
        let base = self.write_idx.wrapping_sub(1 + d_int);
        // Increasing delay means older samples; interpolate between base (t=0) and base-1 (t=1)
        let s0 = self.ring[base.wrapping_add(1) & TD_RING_MASK];
        let s1 = self.ring[base & TD_RING_MASK];
        let s2 = self.ring[base.wrapping_sub(1) & TD_RING_MASK];
        let s3 = self.ring[base.wrapping_sub(2) & TD_RING_MASK];

        let c0 = s1;
        let c1 = 0.5 * (s2 - s0);
        let c2 = s0 - 2.5 * s1 + 2.0 * s2 - 0.5 * s3;
        let c3 = 0.5 * (s3 - s0) + 1.5 * (s1 - s2);
        flush_denormal(((c3 * frac + c2) * frac + c1) * frac + c0)
    }

    /// Searches `[lag_min ..= lag_max]` for the delay that maximizes Normalized Cross-Correlation
    /// with the active head's local waveform window, locking splice onto the exact pitch period.
    fn find_best_ncc_delay(&self, cur_delay: usize, lag_min: usize, lag_max: usize) -> f64 {
        let ref_end = self.write_idx.wrapping_sub(1 + cur_delay);
        let mut ref_energy = 0.0_f32;
        for i in 0..CORR_WIN {
            let v = self.ring[ref_end.wrapping_sub(i) & TD_RING_MASK];
            ref_energy += v * v;
        }
        if ref_energy < 1e-8 {
            return ((lag_min + lag_max) / 2) as f64;
        }

        let mut best_lag = lag_min;
        let mut best_score = -2.0_f32;

        // Coarse step = 2 samples
        let mut lag = lag_min;
        while lag <= lag_max {
            let cand_end = self.write_idx.wrapping_sub(1 + lag);
            let mut dot = 0.0_f32;
            let mut cand_energy = 0.0_f32;
            for i in 0..CORR_WIN {
                let a = self.ring[ref_end.wrapping_sub(i) & TD_RING_MASK];
                let b = self.ring[cand_end.wrapping_sub(i) & TD_RING_MASK];
                dot += a * b;
                cand_energy += b * b;
            }
            let denom = (ref_energy * cand_energy).sqrt().max(1e-9);
            let ncc = dot / denom;
            if ncc > best_score {
                best_score = ncc;
                best_lag = lag;
            }
            lag += 2;
        }

        // Fine 1-sample refinement around best_lag
        let refine_lo = best_lag.saturating_sub(2).max(lag_min);
        let refine_hi = (best_lag + 2).min(lag_max);
        let mut scores = [0.0_f32; 5];
        let mut fine_best = best_lag;
        let mut fine_best_score = -2.0_f32;
        for (idx, l) in (refine_lo..=refine_hi).enumerate() {
            let cand_end = self.write_idx.wrapping_sub(1 + l);
            let mut dot = 0.0_f32;
            let mut cand_energy = 0.0_f32;
            for i in 0..CORR_WIN {
                let a = self.ring[ref_end.wrapping_sub(i) & TD_RING_MASK];
                let b = self.ring[cand_end.wrapping_sub(i) & TD_RING_MASK];
                dot += a * b;
                cand_energy += b * b;
            }
            let ncc = dot / (ref_energy * cand_energy).sqrt().max(1e-9);
            if idx < scores.len() {
                scores[idx] = ncc;
            }
            if ncc > fine_best_score {
                fine_best_score = ncc;
                fine_best = l;
            }
        }

        if fine_best_score < 0.25 {
            // Unvoiced / noise: pick clean middle of target range
            return ((lag_min + lag_max) / 2) as f64;
        }

        // Sub-sample parabolic interpolation
        let rel_idx = fine_best - refine_lo;
        if rel_idx > 0 && rel_idx + 1 <= (refine_hi - refine_lo) {
            let y0 = scores[rel_idx - 1];
            let y1 = scores[rel_idx];
            let y2 = scores[rel_idx + 1];
            let denom = y0 - 2.0 * y1 + y2;
            if denom.abs() > 1e-6 {
                let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5) as f64;
                return (fine_best as f64) + delta;
            }
        }
        fine_best as f64
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32, pitch_semitones: f32) -> f32 {
        let x = flush_denormal(x);
        self.ring[self.write_idx] = x;
        self.write_idx = (self.write_idx + 1) & TD_RING_MASK;

        let active_pitch = pitch_semitones.abs() >= 0.02;
        if active_pitch {
            self.bypass_xfade = (self.bypass_xfade + (1.0 / 384.0)).min(1.0);
            if self.was_bypassed {
                self.delay = [
                    if pitch_semitones < 0.0 { 180.0 } else { 960.0 },
                    if pitch_semitones < 0.0 { 180.0 } else { 960.0 },
                ];
                self.head_active = 0;
                self.xfading = false;
                self.was_bypassed = false;
            }
        } else {
            self.bypass_xfade = (self.bypass_xfade - (1.0 / 384.0)).max(0.0);
            if self.bypass_xfade <= 0.0 {
                self.was_bypassed = true;
                return x;
            }
        }

        let alpha_p = 2.0_f64.powf((pitch_semitones as f64) / 12.0);
        let sweep = 1.0 - alpha_p;

        if !self.xfading {
            let d = self.delay[self.head_active];
            if sweep > 0.0 && d >= 1180.0 {
                let target_d = self.find_best_ncc_delay(d.round() as usize, 140, 820);
                let other = 1 - self.head_active;
                self.delay[other] = target_d;
                self.xfading = true;
                self.xfade_pos = 0;
            } else if sweep < 0.0 && d <= 160.0 {
                let target_d = self.find_best_ncc_delay(d.round() as usize, 480, 1180);
                let other = 1 - self.head_active;
                self.delay[other] = target_d;
                self.xfading = true;
                self.xfade_pos = 0;
            }
        }

        let wet = if self.xfading {
            let old_h = self.head_active;
            let new_h = 1 - old_h;
            let v_old = self.read_cubic(self.delay[old_h]);
            let v_new = self.read_cubic(self.delay[new_h]);
            let t = (self.xfade_pos as f32) / (XFADE_LEN as f32);
            let w_new = 0.5 * (1.0 - (PI * t).cos());
            let w_old = 1.0 - w_new;

            self.delay[old_h] += sweep;
            self.delay[new_h] += sweep;
            self.xfade_pos += 1;
            if self.xfade_pos >= XFADE_LEN {
                self.head_active = new_h;
                self.xfading = false;
            }
            v_old * w_old + v_new * w_new
        } else {
            let v = self.read_cubic(self.delay[self.head_active]);
            self.delay[self.head_active] += sweep;
            v
        };

        if self.bypass_xfade >= 1.0 {
            wet
        } else {
            flush_denormal(x * (1.0 - self.bypass_xfade) + wet * self.bypass_xfade)
        }
    }
}

/// Zero-Phase Peak-Envelope Cepstral Formant Filter (`N = 1024, H = 256` or `128`).
/// Shifts vocal-tract formant envelope without modifying FFT phase bins,
/// completely eliminating metallic phase-vocoder artifacts.
pub struct CepstralVocoder {
    pitch_shifter: TimeDomainPitchShifter,
    fft: FftPlan,
    hop_size: usize,
    cola_inv: f32,

    window: Box<[f32]>,
    lifter: Box<[f32]>,
    lifter_cutoff: usize,

    in_ring: Box<[f32]>,
    out_ring: Box<[f32]>,
    ring_mask: usize,
    in_write: usize,
    out_read: usize,

    fft_buf: Box<[Complex]>,
    cep_buf: Box<[Complex]>,
    mag: Box<[f32]>,
    peak_env: Box<[f32]>,
    peak_bins: Box<[usize]>,
    env_ana: Box<[f32]>,
    gain_smooth: Box<[f32]>,
    td_buf: [f32; 512],
}

impl CepstralVocoder {
    pub fn new(hop_size: usize, lifter_cutoff: usize) -> Self {
        let n = VOCODER_FFT_SIZE;
        let half = VOCODER_HALF_SIZE;
        let h = if hop_size == 128 || hop_size == 256 {
            hop_size
        } else {
            256
        };

        let fft = FftPlan::new(n);

        // Periodic sqrt-Hann window for exact COLA unity gain
        let mut window = vec![0.0_f32; n];
        for (i, w) in window.iter_mut().enumerate() {
            let hann = 0.5 * (1.0 - (2.0 * PI * (i as f32) / (n as f32)).cos());
            *w = hann.sqrt();
        }

        let ring_cap = (n * 2).next_power_of_two();
        let mut s = Self {
            pitch_shifter: TimeDomainPitchShifter::new(),
            fft,
            hop_size: h,
            cola_inv: 1.0 / ((n as f32 / h as f32) * 0.5),
            window: window.into_boxed_slice(),
            lifter: vec![0.0; n].into_boxed_slice(),
            lifter_cutoff: 0,
            in_ring: vec![0.0; ring_cap].into_boxed_slice(),
            out_ring: vec![0.0; ring_cap].into_boxed_slice(),
            ring_mask: ring_cap - 1,
            in_write: 0,
            out_read: 0,
            fft_buf: vec![Complex::zero(); n].into_boxed_slice(),
            cep_buf: vec![Complex::zero(); n].into_boxed_slice(),
            mag: vec![0.0; half + 1].into_boxed_slice(),
            peak_env: vec![0.0; half + 1].into_boxed_slice(),
            peak_bins: vec![0; half + 1].into_boxed_slice(),
            env_ana: vec![0.0; half + 1].into_boxed_slice(),
            gain_smooth: vec![1.0; half + 1].into_boxed_slice(),
            td_buf: [0.0; 512],
        };

        s.set_lifter_cutoff(lifter_cutoff);
        s
    }

    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    /// Algorithmic STFT latency in samples (`N - H`).
    pub fn latency_samples(&self) -> usize {
        VOCODER_FFT_SIZE - self.hop_size
    }

    pub fn set_hop_size(&mut self, hop_size: usize) {
        let h = if hop_size == 128 || hop_size == 256 {
            hop_size
        } else {
            256
        };
        if h != self.hop_size {
            self.hop_size = h;
            self.cola_inv = 1.0 / ((VOCODER_FFT_SIZE as f32 / h as f32) * 0.5);
            self.reset();
        }
    }

    /// Configures low-quefrency cepstral lifter in samples at 48 kHz (`24..160`),
    /// with a smooth raised-cosine taper.
    pub fn set_lifter_cutoff(&mut self, cutoff: usize) {
        let scaled = cutoff.clamp(24, 160);
        if scaled == self.lifter_cutoff {
            return;
        }
        self.lifter_cutoff = scaled;
        let n = VOCODER_FFT_SIZE;
        let taper = 16usize.min(scaled / 2);
        let flat_end = scaled - taper;

        self.lifter.fill(0.0);
        self.lifter[0] = 1.0;
        for q in 1..=scaled {
            let weight = if q <= flat_end {
                1.0
            } else {
                let t = (q - flat_end) as f32 / (taper as f32);
                0.5 * (1.0 + (PI * t).cos())
            };
            self.lifter[q] = weight;
            self.lifter[n - q] = weight;
        }
    }

    pub fn reset(&mut self) {
        self.pitch_shifter.reset();
        self.in_ring.fill(0.0);
        self.out_ring.fill(0.0);
        self.in_write = 0;
        self.out_read = 0;
        self.gain_smooth.fill(1.0);
    }

    #[inline]
    fn sample_catmull_rom(arr: &[f32], pos: f32) -> f32 {
        let max_idx = (arr.len() - 1) as isize;
        if pos < 0.0 || pos > max_idx as f32 {
            return 0.0;
        }
        let i1 = (pos.floor() as isize).clamp(0, max_idx);
        let t = pos - (i1 as f32);
        let i0 = (i1 - 1).clamp(0, max_idx) as usize;
        let i2 = (i1 + 1).clamp(0, max_idx) as usize;
        let i3 = (i1 + 2).clamp(0, max_idx) as usize;
        let s0 = arr[i0];
        let s1 = arr[i1 as usize];
        let s2 = arr[i2];
        let s3 = arr[i3];

        let c0 = s1;
        let c1 = 0.5 * (s2 - s0);
        let c2 = s0 - 2.5 * s1 + 2.0 * s2 - 0.5 * s3;
        let c3 = 0.5 * (s3 - s0) + 1.5 * (s1 - s2);
        (((c3 * t + c2) * t + c1) * t + c0).max(0.0)
    }

    /// Computes piecewise-linear upper spectral envelope across local peaks,
    /// eliminating inter-harmonic `-40 dB` valleys before cepstral smoothing.
    fn extract_peak_envelope(&mut self) {
        let half = VOCODER_HALF_SIZE;
        let mut count = 0usize;
        self.peak_bins[count] = 0;
        count += 1;

        for k in 1..half {
            if self.mag[k] >= self.mag[k - 1] && self.mag[k] >= self.mag[k + 1] {
                self.peak_bins[count] = k;
                count += 1;
            }
        }
        self.peak_bins[count] = half;
        count += 1;

        for p in 0..(count - 1) {
            let k0 = self.peak_bins[p];
            let k1 = self.peak_bins[p + 1];
            let v0 = self.mag[k0];
            let v1 = self.mag[k1];
            let span = (k1 - k0).max(1) as f32;
            for k in k0..=k1 {
                let t = (k - k0) as f32 / span;
                self.peak_env[k] = v0 + (v1 - v0) * t;
            }
        }
    }

    /// Processes exactly `self.hop_size` samples of LowBand input into `output`.
    pub fn process_hop(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        pitch_semitones: f32,
        formant_semitones: f32,
        force_formant_stft: bool,
    ) {
        let h = self.hop_size;
        let n = VOCODER_FFT_SIZE;
        let half = VOCODER_HALF_SIZE;
        debug_assert_eq!(input.len(), h);
        debug_assert_eq!(output.len(), h);

        // 1. Time-Domain Pitch Shifting (shifts pitch & formants naturally by alpha_p)
        for i in 0..h {
            self.td_buf[i] = self.pitch_shifter.process_sample(input[i], pitch_semitones);
        }

        // 2. Push into STFT circular ring
        let mask = self.ring_mask;
        for i in 0..h {
            self.in_ring[self.in_write] = self.td_buf[i];
            self.in_write = (self.in_write + 1) & mask;
        }

        // Net formant correction needed after time-domain pitch shift
        let net_formant_st = formant_semitones - pitch_semitones;
        let need_formant_filter = force_formant_stft || net_formant_st.abs() >= 0.05;

        if !need_formant_filter {
            // Exact N - H delay pass-through
            let delay_start = self.in_write.wrapping_sub(n) & mask;
            for i in 0..h {
                output[i] = self.in_ring[(delay_start + i) & mask];
            }
            for i in 0..h {
                self.out_ring[(self.out_read + i) & mask] = 0.0;
            }
            self.out_read = (self.out_read + h) & mask;
            for g in self.gain_smooth.iter_mut() {
                *g = 0.7 * *g + 0.3 * 1.0;
            }
            return;
        }

        // 3. Analysis window + Forward FFT
        let frame_start = self.in_write.wrapping_sub(n) & mask;
        for i in 0..n {
            let s = self.in_ring[(frame_start + i) & mask];
            self.fft_buf[i] = Complex::new(s * self.window[i], 0.0);
        }
        self.fft.forward(&mut self.fft_buf);

        // 4. Peak-interpolated spectral envelope -> smooth cepstrum
        for k in 0..=half {
            self.mag[k] = self.fft_buf[k].abs();
        }
        self.extract_peak_envelope();

        for k in 0..=half {
            let log_env = (self.peak_env[k] + 1e-6).ln();
            self.cep_buf[k] = Complex::new(log_env, 0.0);
            if k > 0 && k < half {
                self.cep_buf[n - k] = Complex::new(log_env, 0.0);
            }
        }
        self.fft.inverse(&mut self.cep_buf);
        for i in 0..n {
            self.cep_buf[i].re *= self.lifter[i];
            self.cep_buf[i].im = 0.0;
        }
        self.fft.forward(&mut self.cep_buf);

        for k in 0..=half {
            self.env_ana[k] = self.cep_buf[k].re.clamp(-20.0, 20.0).exp();
        }

        // 5. Compute Zero-Phase Formant EQ Transfer Curve H[k] = E(k / beta_f) / E(k)
        let beta_f = 2.0_f32.powf(net_formant_st / 12.0);
        if (beta_f - 1.0).abs() < 1e-4 {
            for k in 0..=half {
                self.gain_smooth[k] = 0.55 * self.gain_smooth[k] + 0.45 * 1.0;
            }
        } else {
            for k in 0..=half {
                let src = (k as f32) / beta_f;
                let env_t = if src <= half as f32 {
                    Self::sample_catmull_rom(&self.env_ana, src)
                } else {
                    self.env_ana[half] * 0.5
                };
                let g_raw = (env_t / (self.env_ana[k] + 1e-6)).clamp(0.18, 5.5);
                self.gain_smooth[k] = flush_denormal(0.55 * self.gain_smooth[k] + 0.45 * g_raw);
            }
        }

        // 6. Apply real scalar gain (ZERO phase modification -> zero metallic ringing!)
        self.fft_buf[0].re *= self.gain_smooth[0];
        self.fft_buf[0].im = 0.0;
        self.fft_buf[half].re *= self.gain_smooth[half];
        self.fft_buf[half].im = 0.0;
        for k in 1..half {
            let g = self.gain_smooth[k];
            self.fft_buf[k].re *= g;
            self.fft_buf[k].im *= g;
            self.fft_buf[n - k] = self.fft_buf[k].conj();
        }

        // 7. Inverse FFT + sqrt-Hann COLA Overlap-Add
        self.fft.inverse(&mut self.fft_buf);
        let norm = self.cola_inv;
        for i in 0..n {
            let idx = (self.out_read + i) & mask;
            self.out_ring[idx] += self.fft_buf[i].re * self.window[i] * norm;
        }

        // 8. Output `H` completed samples
        for out in output.iter_mut().take(h) {
            *out = flush_denormal(self.out_ring[self.out_read]);
            self.out_ring[self.out_read] = 0.0;
            self.out_read = (self.out_read + 1) & mask;
        }
    }
}
