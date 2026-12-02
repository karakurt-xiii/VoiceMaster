//! Lock-free Single-Producer Single-Consumer (SPSC) ring buffer and
//! 4-point Cubic Hermite resampler for sample-rate mismatch protection.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

#[repr(align(64))]
struct CacheAlignedUsize(AtomicUsize);

struct SpscInner {
    buffer: Box<[UnsafeCell<f32>]>,
    mask: usize,
    capacity: usize,
    head: CacheAlignedUsize, // Written by consumer
    tail: CacheAlignedUsize, // Written by producer
    underruns: AtomicU64,
    overruns: AtomicU64,
}

unsafe impl Send for SpscInner {}
unsafe impl Sync for SpscInner {}

pub struct SpscProducer {
    inner: Arc<SpscInner>,
}

pub struct SpscConsumer {
    inner: Arc<SpscInner>,
}

/// Creates a pre-allocated lock-free SPSC ring buffer.
/// `min_capacity` is rounded up to the next power of two (minimum 64).
pub fn spsc_channel(min_capacity: usize) -> (SpscProducer, SpscConsumer) {
    let cap = min_capacity.max(64).next_power_of_two();
    let mut vec = Vec::with_capacity(cap);
    for _ in 0..cap {
        vec.push(UnsafeCell::new(0.0));
    }
    let inner = Arc::new(SpscInner {
        buffer: vec.into_boxed_slice(),
        mask: cap - 1,
        capacity: cap,
        head: CacheAlignedUsize(AtomicUsize::new(0)),
        tail: CacheAlignedUsize(AtomicUsize::new(0)),
        underruns: AtomicU64::new(0),
        overruns: AtomicU64::new(0),
    });
    (
        SpscProducer {
            inner: Arc::clone(&inner),
        },
        SpscConsumer { inner },
    )
}

impl SpscProducer {
    #[inline]
    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    #[inline]
    pub fn available_read(&self) -> usize {
        let tail = self.inner.tail.0.load(Ordering::Relaxed);
        let head = self.inner.head.0.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    #[inline]
    pub fn free_space(&self) -> usize {
        self.inner.capacity - self.available_read()
    }

    #[inline]
    pub fn push(&mut self, sample: f32) -> bool {
        let tail = self.inner.tail.0.load(Ordering::Relaxed);
        let head = self.inner.head.0.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= self.inner.capacity {
            self.inner.overruns.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let idx = tail & self.inner.mask;
        unsafe {
            *self.inner.buffer[idx].get() = sample;
        }
        self.inner
            .tail
            .0
            .store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pushes as many samples from `data` as fit. Returns count pushed.
    /// Increments overrun counter once if any samples had to be dropped.
    pub fn push_slice(&mut self, data: &[f32]) -> usize {
        let tail = self.inner.tail.0.load(Ordering::Relaxed);
        let head = self.inner.head.0.load(Ordering::Acquire);
        let free = self.inner.capacity - tail.wrapping_sub(head);
        let to_write = data.len().min(free);
        if to_write < data.len() {
            self.inner.overruns.fetch_add(1, Ordering::Relaxed);
        }
        let mask = self.inner.mask;
        for (i, &s) in data.iter().take(to_write).enumerate() {
            let idx = (tail.wrapping_add(i)) & mask;
            unsafe {
                *self.inner.buffer[idx].get() = s;
            }
        }
        if to_write > 0 {
            self.inner
                .tail
                .0
                .store(tail.wrapping_add(to_write), Ordering::Release);
        }
        to_write
    }

    #[inline]
    pub fn overruns(&self) -> u64 {
        self.inner.overruns.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn underruns(&self) -> u64 {
        self.inner.underruns.load(Ordering::Relaxed)
    }
}

impl SpscConsumer {
    #[inline]
    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    #[inline]
    pub fn available(&self) -> usize {
        let head = self.inner.head.0.load(Ordering::Relaxed);
        let tail = self.inner.tail.0.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    #[inline]
    pub fn pop(&mut self) -> Option<f32> {
        let head = self.inner.head.0.load(Ordering::Relaxed);
        let tail = self.inner.tail.0.load(Ordering::Acquire);
        if head == tail {
            self.inner.underruns.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let idx = head & self.inner.mask;
        let val = unsafe { *self.inner.buffer[idx].get() };
        self.inner
            .head
            .0
            .store(head.wrapping_add(1), Ordering::Release);
        Some(val)
    }

    /// Pops up to `out.len()` samples into `out`. Does NOT zero-pad tail if short;
    /// returns exact count popped and increments underruns if fewer than `out.len()` were ready.
    pub fn pop_slice(&mut self, out: &mut [f32]) -> usize {
        let head = self.inner.head.0.load(Ordering::Relaxed);
        let tail = self.inner.tail.0.load(Ordering::Acquire);
        let avail = tail.wrapping_sub(head);
        let to_read = out.len().min(avail);
        if to_read < out.len() {
            self.inner.underruns.fetch_add(1, Ordering::Relaxed);
        }
        let mask = self.inner.mask;
        for (i, dst) in out.iter_mut().take(to_read).enumerate() {
            let idx = (head.wrapping_add(i)) & mask;
            *dst = unsafe { *self.inner.buffer[idx].get() };
        }
        if to_read > 0 {
            self.inner
                .head
                .0
                .store(head.wrapping_add(to_read), Ordering::Release);
        }
        to_read
    }

    /// Drops `count` oldest samples (for clock-drift overrun control on monitor branch).
    pub fn discard(&mut self, count: usize) -> usize {
        let head = self.inner.head.0.load(Ordering::Relaxed);
        let tail = self.inner.tail.0.load(Ordering::Acquire);
        let avail = tail.wrapping_sub(head);
        let drop_n = count.min(avail);
        if drop_n > 0 {
            self.inner
                .head
                .0
                .store(head.wrapping_add(drop_n), Ordering::Release);
        }
        drop_n
    }

    pub fn flush(&mut self) {
        let tail = self.inner.tail.0.load(Ordering::Acquire);
        self.inner.head.0.store(tail, Ordering::Release);
    }

    #[inline]
    pub fn underruns(&self) -> u64 {
        self.inner.underruns.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn overruns(&self) -> u64 {
        self.inner.overruns.load(Ordering::Relaxed)
    }
}

/// Zero-allocation 4-point Cubic Hermite (Catmull-Rom) streaming resampler.
/// Converts arbitrary hardware endpoint sample rates (e.g., 44100 Hz, 96000 Hz)
/// to/from the internal 48000 Hz DSP rate.
pub struct CubicResampler {
    in_rate: u32,
    out_rate: u32,
    ratio: f64, // in_rate / out_rate
    phase: f64, // fractional offset in [0, 1) between hist[1] and hist[2]
    hist: [f32; 4],
    last_sample: f32,
}

impl CubicResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let in_r = in_rate.max(8000);
        let out_r = out_rate.max(8000);
        Self {
            in_rate: in_r,
            out_rate: out_r,
            ratio: (in_r as f64) / (out_r as f64),
            phase: 1.0,
            hist: [0.0; 4],
            last_sample: 0.0,
        }
    }

    #[inline]
    pub fn is_bypass(&self) -> bool {
        self.in_rate == self.out_rate
    }

    pub fn reset(&mut self) {
        self.phase = 1.0;
        self.hist = [0.0; 4];
        self.last_sample = 0.0;
    }

    #[inline]
    fn eval_hermite(hist: &[f32; 4], t: f32) -> f32 {
        let s0 = hist[0];
        let s1 = hist[1];
        let s2 = hist[2];
        let s3 = hist[3];
        let c0 = s1;
        let c1 = 0.5 * (s2 - s0);
        let c2 = s0 - 2.5 * s1 + 2.0 * s2 - 0.5 * s3;
        let c3 = 0.5 * (s3 - s0) + 1.5 * (s1 - s2);
        ((c3 * t + c2) * t + c1) * t + c0
    }

    /// Processes `input` slice and writes resampled frames into `output`.
    /// Returns the number of output samples written. Stops if `output` fills.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> usize {
        if self.is_bypass() {
            let n = input.len().min(output.len());
            output[..n].copy_from_slice(&input[..n]);
            return n;
        }

        let mut out_idx = 0;
        let mut in_idx = 0;

        while out_idx < output.len() {
            while self.phase >= 1.0 {
                if in_idx >= input.len() {
                    return out_idx;
                }
                self.hist[0] = self.hist[1];
                self.hist[1] = self.hist[2];
                self.hist[2] = self.hist[3];
                self.hist[3] = input[in_idx];
                in_idx += 1;
                self.phase -= 1.0;
            }

            output[out_idx] = Self::eval_hermite(&self.hist, self.phase as f32);
            out_idx += 1;
            self.phase += self.ratio;
        }

        // Consume any remaining input samples? No, wait: if output filled before input finished,
        // the caller should size `output` >= ceil(input.len() * out_rate / in_rate) + 4.
        // Push remaining input samples only if needed? Better: loop driven by input!
        out_idx
    }

    /// Input-driven resampling: consumes ALL samples in `input` and writes
    /// generated samples to `output`, returning the exact count written.
    /// `output` MUST have length >= (input.len() as f64 * out_rate / in_rate).ceil() as usize + 4.
    pub fn process_all(&mut self, input: &[f32], output: &mut [f32]) -> usize {
        if self.is_bypass() {
            let n = input.len().min(output.len());
            output[..n].copy_from_slice(&input[..n]);
            return n;
        }

        let mut out_idx = 0;
        for &sample in input {
            self.hist[0] = self.hist[1];
            self.hist[1] = self.hist[2];
            self.hist[2] = self.hist[3];
            self.hist[3] = sample;
            self.phase -= 1.0;

            while self.phase < 1.0 && out_idx < output.len() {
                let t = self.phase as f32;
                output[out_idx] = Self::eval_hermite(&self.hist, t);
                out_idx += 1;
                self.phase += self.ratio;
            }
        }
        out_idx
    }

    /// Output-driven pull from an SPSC consumer: fills `output` completely at `out_rate`.
    /// Returns the number of underrun samples encountered (if any).
    pub fn pull_from_consumer(
        &mut self,
        consumer: &mut SpscConsumer,
        output: &mut [f32],
    ) -> usize {
        if self.is_bypass() {
            let read = consumer.pop_slice(output);
            let mut underruns = 0;
            for dst in output[read..].iter_mut() {
                self.last_sample *= 0.99;
                *dst = self.last_sample;
                underruns += 1;
            }
            if read > 0 {
                self.last_sample = output[read - 1];
            }
            return underruns;
        }

        let mut underruns = 0usize;
        for dst in output.iter_mut() {
            while self.phase >= 1.0 {
                let s = match consumer.pop() {
                    Some(v) => {
                        self.last_sample = v;
                        v
                    }
                    None => {
                        self.last_sample *= 0.99;
                        underruns += 1;
                        self.last_sample
                    }
                };
                self.hist[0] = self.hist[1];
                self.hist[1] = self.hist[2];
                self.hist[2] = self.hist[3];
                self.hist[3] = s;
                self.phase -= 1.0;
            }
            *dst = Self::eval_hermite(&self.hist, self.phase as f32);
            self.phase += self.ratio;
        }
        underruns
    }
}
