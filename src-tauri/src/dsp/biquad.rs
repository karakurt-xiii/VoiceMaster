//! Pure-Rust IIR filters (RBJ Audio EQ Cookbook), Linkwitz-Riley 4th-order crossover,
//! DC blocker, and fixed-capacity delay line.

use std::f32::consts::{FRAC_1_SQRT_2, PI};

use super::math::flush_denormal;

/// 1st-order DC Blocker: `y[n] = x[n] - x[n-1] + 0.995 * y[n-1]`
#[derive(Clone, Copy, Debug, Default)]
pub struct DcBlocker {
    x1: f32,
    y1: f32,
    pole: f32,
}

impl DcBlocker {
    pub const fn new(pole: f32) -> Self {
        Self {
            x1: 0.0,
            y1: 0.0,
            pole,
        }
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = flush_denormal(x);
        let y = flush_denormal(x - self.x1 + self.pole * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// Normalized RBJ Biquad IIR filter in Direct Form II Transposed.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::identity()
    }
}

impl Biquad {
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = flush_denormal(x);
        let y = self.b0 * x + self.z1;
        self.z1 = flush_denormal(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush_denormal(self.b2 * x - self.a2 * y);
        flush_denormal(y)
    }

    #[inline]
    fn set_normalized(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv_a0 = 1.0 / a0;
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    pub fn set_lowpass(&mut self, fs: f32, f0: f32, q: f32) {
        let f0 = f0.clamp(10.0, fs * 0.48);
        let q = q.max(0.05);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let b1 = 1.0 - cos_w0;
        let b0 = 0.5 * b1;
        let b2 = b0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_highpass(&mut self, fs: f32, f0: f32, q: f32) {
        let f0 = f0.clamp(10.0, fs * 0.48);
        let q = q.max(0.05);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let b0 = 0.5 * (1.0 + cos_w0);
        let b1 = -(1.0 + cos_w0);
        let b2 = b0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    /// Constant 0 dB peak gain bandpass filter (ideal for sidechain detectors).
    pub fn set_bandpass(&mut self, fs: f32, f0: f32, q: f32) {
        let f0 = f0.clamp(20.0, fs * 0.48);
        let q = q.max(0.05);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let b0 = alpha;
        let b1 = 0.0;
        let b2 = -alpha;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_peaking(&mut self, fs: f32, f0: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 1e-4 {
            self.set_normalized(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let f0 = f0.clamp(20.0, fs * 0.48);
        let q = q.max(0.1);
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_low_shelf(&mut self, fs: f32, f0: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 1e-4 {
            self.set_normalized(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let f0 = f0.clamp(20.0, fs * 0.48);
        let q = q.max(0.1);
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }

    pub fn set_high_shelf(&mut self, fs: f32, f0: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 1e-4 {
            self.set_normalized(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let f0 = f0.clamp(20.0, fs * 0.48);
        let q = q.max(0.1);
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        self.set_normalized(b0, b1, b2, a0, a1, a2);
    }
}

/// 4th-order Linkwitz-Riley High-Pass Filter (two cascaded Butterworth 2nd-order HPFs).
#[derive(Clone, Copy, Debug)]
pub struct LinkwitzRiley4Hpf {
    stage1: Biquad,
    stage2: Biquad,
    freq: f32,
    fs: f32,
}

impl LinkwitzRiley4Hpf {
    pub fn new(fs: f32, freq: f32) -> Self {
        let mut s = Self {
            stage1: Biquad::identity(),
            stage2: Biquad::identity(),
            freq: 0.0,
            fs,
        };
        s.set_frequency(freq);
        s
    }

    pub fn set_frequency(&mut self, freq: f32) {
        if (self.freq - freq).abs() > 0.01 {
            self.freq = freq;
            self.stage1.set_highpass(self.fs, freq, FRAC_1_SQRT_2);
            self.stage2.set_highpass(self.fs, freq, FRAC_1_SQRT_2);
        }
    }

    pub fn reset(&mut self) {
        self.stage1.reset();
        self.stage2.reset();
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y1 = self.stage1.process(x);
        self.stage2.process(y1)
    }
}

/// 4th-order Linkwitz-Riley Crossover splitting a signal into LowBand and HighBand.
/// LowBand + HighBand sums to an exact all-pass response (flat magnitude).
#[derive(Clone, Copy, Debug)]
pub struct LinkwitzRiley4Crossover {
    lp1: Biquad,
    lp2: Biquad,
    hp1: Biquad,
    hp2: Biquad,
    freq: f32,
    fs: f32,
}

impl LinkwitzRiley4Crossover {
    pub fn new(fs: f32, freq: f32) -> Self {
        let mut s = Self {
            lp1: Biquad::identity(),
            lp2: Biquad::identity(),
            hp1: Biquad::identity(),
            hp2: Biquad::identity(),
            freq: 0.0,
            fs,
        };
        s.set_frequency(freq);
        s
    }

    pub fn set_frequency(&mut self, freq: f32) {
        if (self.freq - freq).abs() > 0.01 {
            self.freq = freq;
            self.lp1.set_lowpass(self.fs, freq, FRAC_1_SQRT_2);
            self.lp2.set_lowpass(self.fs, freq, FRAC_1_SQRT_2);
            self.hp1.set_highpass(self.fs, freq, FRAC_1_SQRT_2);
            self.hp2.set_highpass(self.fs, freq, FRAC_1_SQRT_2);
        }
    }

    pub fn reset(&mut self) {
        self.lp1.reset();
        self.lp2.reset();
        self.hp1.reset();
        self.hp2.reset();
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let low = self.lp2.process(self.lp1.process(x));
        let high = self.hp2.process(self.hp1.process(x));
        (low, high)
    }
}

/// Pre-allocated circular integer-sample delay line.
pub struct DelayLine {
    buf: Box<[f32]>,
    mask: usize,
    write_idx: usize,
    delay: usize,
}

impl DelayLine {
    pub fn new(max_delay: usize, initial_delay: usize) -> Self {
        let cap = (max_delay + 1).max(16).next_power_of_two();
        Self {
            buf: vec![0.0; cap].into_boxed_slice(),
            mask: cap - 1,
            write_idx: 0,
            delay: initial_delay.min(cap - 1),
        }
    }

    pub fn set_delay(&mut self, delay: usize) {
        self.delay = delay.min(self.buf.len() - 1);
    }

    pub fn delay(&self) -> usize {
        self.delay
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.write_idx = 0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        self.buf[self.write_idx] = x;
        let read_idx = self.write_idx.wrapping_sub(self.delay) & self.mask;
        let y = self.buf[read_idx];
        self.write_idx = (self.write_idx + 1) & self.mask;
        y
    }
}
