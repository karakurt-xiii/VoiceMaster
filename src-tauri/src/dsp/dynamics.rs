//! Dynamics, saturation, de-essing, and limiting stages for the 48 kHz mono DSP pipeline.
//! All stages are allocation-free and protected against NaN/Inf/denormals.

use super::biquad::{Biquad, DcBlocker, DelayLine, LinkwitzRiley4Crossover};
use super::math::{db_to_lin, flush_denormal, lin_to_db};

/// Stage 2: Soft Noise Gate / Downward Expander with Peak/RMS hybrid detector
/// and 3 dB hysteresis.
pub struct SoftGate {
    fs: f32,
    attack_coeff: f32,
    release_coeff: f32,
    rms_coeff: f32,
    gain_attack_coeff: f32,
    gain_release_coeff: f32,
    peak_env: f32,
    rms_sq_env: f32,
    gain_smooth: f32,
    is_open: bool,
}

impl SoftGate {
    pub fn new(fs: f32) -> Self {
        let mut s = Self {
            fs,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            rms_coeff: 0.0,
            gain_attack_coeff: 0.0,
            gain_release_coeff: 0.0,
            peak_env: 0.0,
            rms_sq_env: 0.0,
            gain_smooth: 1.0,
            is_open: true,
        };
        s.set_times(2.0, 110.0);
        s
    }

    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32) {
        let atk = (attack_ms * 0.001).max(1e-4);
        let rel = (release_ms * 0.001).max(1e-3);
        self.attack_coeff = (-1.0 / (atk * self.fs)).exp();
        self.release_coeff = (-1.0 / (rel * self.fs)).exp();
        self.rms_coeff = (-1.0 / (0.015 * self.fs)).exp();
        self.gain_attack_coeff = (-1.0 / (atk * self.fs)).exp();
        self.gain_release_coeff = (-1.0 / (rel * self.fs)).exp();
    }

    pub fn reset(&mut self) {
        self.peak_env = 0.0;
        self.rms_sq_env = 0.0;
        self.gain_smooth = 1.0;
        self.is_open = true;
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    #[inline]
    pub fn process(
        &mut self,
        x: f32,
        threshold_db: f32,
        ratio: f32,
        max_atten_db: f32,
    ) -> f32 {
        let abs_x = x.abs();
        if abs_x > self.peak_env {
            self.peak_env = self.attack_coeff * self.peak_env + (1.0 - self.attack_coeff) * abs_x;
        } else {
            self.peak_env = self.release_coeff * self.peak_env + (1.0 - self.release_coeff) * abs_x;
        }
        self.peak_env = flush_denormal(self.peak_env);

        self.rms_sq_env =
            flush_denormal(self.rms_coeff * self.rms_sq_env + (1.0 - self.rms_coeff) * (x * x));
        let rms_env = self.rms_sq_env.sqrt();
        let hybrid_env = 0.5 * self.peak_env + 0.5 * rms_env;
        let level_db = lin_to_db(hybrid_env);

        // 3 dB hysteresis
        if self.is_open {
            if level_db < threshold_db - 3.0 {
                self.is_open = false;
            }
        } else if level_db >= threshold_db {
            self.is_open = true;
        }

        let target_gain = if self.is_open {
            1.0
        } else {
            let ratio = ratio.max(1.0);
            let slope = 1.0 - (1.0 / ratio);
            let over = level_db - threshold_db; // negative
            let atten_db = (over * slope).max(-max_atten_db.abs());
            db_to_lin(atten_db)
        };

        let coeff = if target_gain > self.gain_smooth {
            self.gain_attack_coeff
        } else {
            self.gain_release_coeff
        };
        self.gain_smooth = flush_denormal(coeff * self.gain_smooth + (1.0 - coeff) * target_gain);
        flush_denormal(x * self.gain_smooth)
    }
}

/// Stage 5: Asymmetric Harmonic Saturator (2nd-order even-harmonic warmth)
/// applied selectively below 6 kHz via LR4 crossover so high-frequency air stays clean.
pub struct AsymmetricSaturator {
    crossover: LinkwitzRiley4Crossover,
    dc_blocker: DcBlocker,
}

impl AsymmetricSaturator {
    pub fn new(fs: f32) -> Self {
        Self {
            crossover: LinkwitzRiley4Crossover::new(fs, 6000.0),
            dc_blocker: DcBlocker::new(0.995),
        }
    }

    pub fn reset(&mut self) {
        self.crossover.reset();
        self.dc_blocker.reset();
    }

    #[inline]
    pub fn process(&mut self, x: f32, warmth: f32) -> f32 {
        let w = warmth.clamp(0.0, 1.0);
        let (low, high) = self.crossover.process(x);
        if w < 1e-4 {
            let _ = self.dc_blocker.process(0.0);
            return flush_denormal(low + high);
        }

        let drive = 1.0 + w * 3.5;
        let bias = 0.18 * w;
        let bias_tanh = bias.tanh();
        // Gain-compensated asymmetric waveshaper
        let shaped = ((drive * low + bias).tanh() - bias_tanh) / drive;
        let low_clean_dc = self.dc_blocker.process(shaped);
        flush_denormal(low_clean_dc + high)
    }
}

/// Stage 6: Split-Band De-Esser with 7 kHz bandpass sidechain detector
/// and dynamic 5.5 kHz High-Shelf attenuation.
pub struct SplitBandDeEsser {
    fs: f32,
    detector_bp: Biquad,
    dyn_shelf: Biquad,
    attack_coeff: f32,
    release_coeff: f32,
    env: f32,
    current_atten_db: f32,
    last_shelf_atten_db: f32,
    update_counter: u8,
}

impl SplitBandDeEsser {
    pub fn new(fs: f32) -> Self {
        let mut detector_bp = Biquad::identity();
        detector_bp.set_bandpass(fs, 7000.0, 1.2);
        let dyn_shelf = Biquad::identity();
        let atk = 0.0015_f32;
        let rel = 0.045_f32;
        Self {
            fs,
            detector_bp,
            dyn_shelf,
            attack_coeff: (-1.0 / (atk * fs)).exp(),
            release_coeff: (-1.0 / (rel * fs)).exp(),
            env: 0.0,
            current_atten_db: 0.0,
            last_shelf_atten_db: 0.0,
            update_counter: 0,
        }
    }

    pub fn reset(&mut self) {
        self.detector_bp.reset();
        self.dyn_shelf.reset();
        self.env = 0.0;
        self.current_atten_db = 0.0;
        self.last_shelf_atten_db = 0.0;
        self.update_counter = 0;
    }

    #[inline]
    pub fn process(&mut self, x: f32, threshold_db: f32, max_reduction_db: f32) -> f32 {
        let sc = self.detector_bp.process(x).abs();
        if sc > self.env {
            self.env = self.attack_coeff * self.env + (1.0 - self.attack_coeff) * sc;
        } else {
            self.env = self.release_coeff * self.env + (1.0 - self.release_coeff) * sc;
        }
        self.env = flush_denormal(self.env);

        let sc_db = lin_to_db(self.env);
        let target_atten_db = if sc_db > threshold_db {
            let over = sc_db - threshold_db;
            // Smooth 4:1 ratio above threshold, clamped to max_reduction_db
            -(over * 0.75).min(max_reduction_db.abs())
        } else {
            0.0
        };

        let coeff = if target_atten_db < self.current_atten_db {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.current_atten_db =
            flush_denormal(coeff * self.current_atten_db + (1.0 - coeff) * target_atten_db);

        self.update_counter = self.update_counter.wrapping_add(1) & 3;
        if self.update_counter == 0
            && (self.current_atten_db - self.last_shelf_atten_db).abs() > 0.02
        {
            self.last_shelf_atten_db = self.current_atten_db;
            self.dyn_shelf
                .set_high_shelf(self.fs, 5500.0, 0.707, self.current_atten_db);
        }

        self.dyn_shelf.process(x)
    }
}

/// Stage 7: Broadcast Feed-Forward Soft-Knee Compressor (6 dB knee width).
pub struct SoftKneeCompressor {
    fs: f32,
    rms_coeff: f32,
    peak_attack_coeff: f32,
    peak_release_coeff: f32,
    comp_attack_coeff: f32,
    comp_release_coeff: f32,
    attack_ms: f32,
    release_ms: f32,
    peak_env: f32,
    rms_sq_env: f32,
    gr_db_smooth: f32, // <= 0.0
}

impl SoftKneeCompressor {
    pub fn new(fs: f32) -> Self {
        let mut s = Self {
            fs,
            rms_coeff: (-1.0 / (0.012 * fs)).exp(),
            peak_attack_coeff: (-1.0 / (0.001 * fs)).exp(),
            peak_release_coeff: (-1.0 / (0.050 * fs)).exp(),
            comp_attack_coeff: 0.0,
            comp_release_coeff: 0.0,
            attack_ms: -1.0,
            release_ms: -1.0,
            peak_env: 0.0,
            rms_sq_env: 0.0,
            gr_db_smooth: 0.0,
        };
        s.set_times(10.0, 90.0);
        s
    }

    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32) {
        let atk = attack_ms.clamp(0.5, 100.0);
        let rel = release_ms.clamp(10.0, 1000.0);
        if (self.attack_ms - atk).abs() > 0.01 {
            self.attack_ms = atk;
            self.comp_attack_coeff = (-1.0 / (atk * 0.001 * self.fs)).exp();
        }
        if (self.release_ms - rel).abs() > 0.01 {
            self.release_ms = rel;
            self.comp_release_coeff = (-1.0 / (rel * 0.001 * self.fs)).exp();
        }
    }

    pub fn reset(&mut self) {
        self.peak_env = 0.0;
        self.rms_sq_env = 0.0;
        self.gr_db_smooth = 0.0;
    }

    /// Returns positive gain reduction in dB (0.0 .. ~30.0) for metering.
    #[inline]
    pub fn gain_reduction_db(&self) -> f32 {
        (-self.gr_db_smooth).max(0.0)
    }

    #[inline]
    pub fn process(
        &mut self,
        x: f32,
        threshold_db: f32,
        ratio: f32,
        makeup_db: f32,
    ) -> f32 {
        let abs_x = x.abs();
        if abs_x > self.peak_env {
            self.peak_env =
                self.peak_attack_coeff * self.peak_env + (1.0 - self.peak_attack_coeff) * abs_x;
        } else {
            self.peak_env =
                self.peak_release_coeff * self.peak_env + (1.0 - self.peak_release_coeff) * abs_x;
        }
        self.peak_env = flush_denormal(self.peak_env);

        self.rms_sq_env =
            flush_denormal(self.rms_coeff * self.rms_sq_env + (1.0 - self.rms_coeff) * (x * x));
        let hybrid = 0.4 * self.peak_env + 0.6 * self.rms_sq_env.sqrt();
        let x_db = lin_to_db(hybrid);

        let ratio = ratio.clamp(1.0, 12.0);
        let knee = 6.0_f32;
        let half_knee = 3.0_f32;

        let target_gr_db = if ratio <= 1.001 {
            0.0
        } else {
            let diff = x_db - threshold_db;
            if 2.0 * diff < -knee {
                0.0
            } else if 2.0 * diff.abs() <= knee {
                let slope = (1.0 / ratio) - 1.0;
                let term = diff + half_knee;
                slope * (term * term) / (2.0 * knee)
            } else {
                let slope = (1.0 / ratio) - 1.0;
                slope * diff
            }
        };

        let coeff = if target_gr_db < self.gr_db_smooth {
            self.comp_attack_coeff
        } else {
            self.comp_release_coeff
        };
        self.gr_db_smooth =
            flush_denormal(coeff * self.gr_db_smooth + (1.0 - coeff) * target_gr_db);

        let total_gain = db_to_lin(self.gr_db_smooth + makeup_db);
        flush_denormal(x * total_gain)
    }
}

/// Stage 8: Lookahead Peak Ceiling Limiter ensuring output strictly <= ceiling (-1.0 dBFS default).
pub struct CeilingLimiter {
    delay: DelayLine,
    env: f32,
    release_coeff: f32,
}

impl CeilingLimiter {
    pub fn new(fs: f32) -> Self {
        let lookahead_samples = ((fs * 0.0015).round() as usize).clamp(16, 128);
        let rel = 0.035_f32;
        Self {
            delay: DelayLine::new(128, lookahead_samples),
            env: 1.0,
            release_coeff: (-1.0 / (rel * fs)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.delay.reset();
        self.env = 1.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32, ceiling_db: f32) -> f32 {
        let x = flush_denormal(x);
        let ceiling_lin = db_to_lin(ceiling_db.clamp(-12.0, -0.1));
        let delayed = self.delay.process(x);

        let abs_x = x.abs();
        let target_gain = if abs_x > ceiling_lin {
            ceiling_lin / abs_x
        } else {
            1.0
        };

        // Instant attack, smooth release
        if target_gain < self.env {
            self.env = target_gain;
        } else {
            self.env = self.release_coeff * self.env + (1.0 - self.release_coeff) * target_gain;
        }

        // Apply smoothed gain + final protective soft/hard safety ceiling
        let out = flush_denormal(delayed * self.env);
        out.clamp(-ceiling_lin, ceiling_lin)
    }
}
