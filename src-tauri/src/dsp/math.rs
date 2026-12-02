//! Pure-Rust DSP mathematical primitives, complex FFT/IFFT, and parameter smoothing.
//! Zero external crate dependencies (`std`-only), zero heap allocations on hot paths.

use std::f32::consts::PI;
use std::f64::consts::PI as PI_64;

pub const INTERNAL_SAMPLE_RATE: f32 = 48_000.0;

#[inline(always)]
pub fn flush_denormal(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
pub fn db_to_lin(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

#[inline(always)]
pub fn lin_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-9).log10()
}

/// One-pole exponential parameter smoother (~15 ms time constant by default)
/// to eliminate zipper noise when UI parameters change.
#[derive(Clone, Copy, Debug)]
pub struct Smoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl Smoother {
    pub fn new(initial: f32, time_ms: f32, sample_rate: f32) -> Self {
        let tau = (time_ms * 0.001).max(1e-4);
        let coeff = (-1.0 / (tau * sample_rate)).exp();
        Self {
            current: initial,
            target: initial,
            coeff,
        }
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        if value.is_finite() {
            self.current = value;
            self.target = value;
        }
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        self.current = flush_denormal(self.coeff * self.current + (1.0 - self.coeff) * self.target);
        self.current
    }

    #[inline(always)]
    pub fn current(&self) -> f32 {
        self.current
    }

    #[inline(always)]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline(always)]
    pub fn is_settled(&self) -> bool {
        (self.current - self.target).abs() < 1e-6
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl Complex {
    #[inline(always)]
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    #[inline(always)]
    pub const fn zero() -> Self {
        Self { re: 0.0, im: 0.0 }
    }

    #[inline(always)]
    pub fn norm_sq(self) -> f32 {
        self.re * self.re + self.im * self.im
    }

    #[inline(always)]
    pub fn abs(self) -> f32 {
        self.re.hypot(self.im)
    }

    #[inline(always)]
    pub fn arg(self) -> f32 {
        self.im.atan2(self.re)
    }

    #[inline(always)]
    pub fn from_polar(mag: f32, phase: f32) -> Self {
        let (sin_p, cos_p) = phase.sin_cos();
        Self {
            re: mag * cos_p,
            im: mag * sin_p,
        }
    }

    #[inline(always)]
    pub fn mul(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }

    #[inline(always)]
    pub fn conj(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }
}

/// Pre-allocated Cooley-Tukey Radix-2 DIT Complex FFT/IFFT plan.
/// Performs zero heap allocations during `forward` and `inverse`.
pub struct FftPlan {
    size: usize,
    bit_rev: Box<[usize]>,
    twiddles_fwd: Box<[Complex]>,
    inv_n: f32,
}

impl FftPlan {
    pub fn new(size: usize) -> Self {
        assert!(
            size >= 2 && size.is_power_of_two(),
            "FFT size must be a power of two >= 2"
        );
        let log2_n = size.trailing_zeros() as usize;
        let mut bit_rev = vec![0usize; size];
        for (i, item) in bit_rev.iter_mut().enumerate() {
            *item = i.reverse_bits() >> (usize::BITS as usize - log2_n);
        }

        // Precompute half-size twiddle table W_N^k = exp(-i * 2*pi*k / N)
        let half = size / 2;
        let mut twiddles_fwd = vec![Complex::zero(); half];
        for (k, tw) in twiddles_fwd.iter_mut().enumerate() {
            let angle = -2.0 * PI_64 * (k as f64) / (size as f64);
            let (s, c) = angle.sin_cos();
            *tw = Complex::new(c as f32, s as f32);
        }

        Self {
            size,
            bit_rev: bit_rev.into_boxed_slice(),
            twiddles_fwd: twiddles_fwd.into_boxed_slice(),
            inv_n: 1.0 / (size as f32),
        }
    }

    #[inline]
    pub fn size(&self) -> usize {
        self.size
    }

    #[inline]
    pub fn forward(&self, buf: &mut [Complex]) {
        self.transform(buf, false);
    }

    #[inline]
    pub fn inverse(&self, buf: &mut [Complex]) {
        self.transform(buf, true);
    }

    fn transform(&self, buf: &mut [Complex], inverse: bool) {
        let n = self.size;
        debug_assert_eq!(buf.len(), n);

        for i in 0..n {
            let j = self.bit_rev[i];
            if i < j {
                buf.swap(i, j);
            }
        }

        let mut half_len = 1;
        while half_len < n {
            let len = half_len << 1;
            let stride = n / len;
            for block_start in (0..n).step_by(len) {
                for k in 0..half_len {
                    let tw_raw = self.twiddles_fwd[k * stride];
                    let tw = if inverse { tw_raw.conj() } else { tw_raw };
                    let idx_even = block_start + k;
                    let idx_odd = idx_even + half_len;
                    let even = buf[idx_even];
                    let odd = buf[idx_odd].mul(tw);
                    buf[idx_even] = Complex::new(even.re + odd.re, even.im + odd.im);
                    buf[idx_odd] = Complex::new(even.re - odd.re, even.im - odd.im);
                }
            }
            half_len = len;
        }

        if inverse {
            let scale = self.inv_n;
            for c in buf.iter_mut() {
                c.re = flush_denormal(c.re * scale);
                c.im = flush_denormal(c.im * scale);
            }
        }
    }
}

/// Wraps phase into (-PI, PI].
#[inline(always)]
pub fn wrap_phase(mut phase: f32) -> f32 {
    const TWO_PI: f32 = 2.0 * PI;
    phase = (phase + PI).rem_euclid(TWO_PI) - PI;
    phase
}
