//! Mandatory pure-Rust DSP verification suite.

use std::f32::consts::PI;

use super::biquad::{DelayLine, LinkwitzRiley4Crossover};
use super::dynamics::AsymmetricSaturator;
use super::math::{Complex, FftPlan, INTERNAL_SAMPLE_RATE};
use super::ringbuf::{spsc_channel, CubicResampler};
use super::vocoder::{CepstralVocoder, VOCODER_FFT_SIZE};
use super::{DspParams, VoiceProcessor};

struct Lcg(u64);
impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = ((self.0 >> 32) as u32) as f32 / (u32::MAX as f32);
        bits * 2.0 - 1.0
    }
}

#[test]
fn test_fft_ifft_round_trip() {
    let n = 2048;
    let plan = FftPlan::new(n);
    let mut rng = Lcg(0xDEADBEEF);
    let mut orig = Vec::with_capacity(n);
    for _ in 0..n {
        orig.push(Complex::new(rng.next_f32(), rng.next_f32()));
    }
    let mut buf = orig.clone();
    plan.forward(&mut buf);
    plan.inverse(&mut buf);

    let mut max_err = 0.0_f32;
    for (a, b) in orig.iter().zip(buf.iter()) {
        let err = (a.re - b.re).hypot(a.im - b.im);
        if err > max_err {
            max_err = err;
        }
    }
    assert!(
        max_err < 1e-5,
        "FFT/IFFT round-trip max error too high: {}",
        max_err
    );
}

#[test]
fn test_vocoder_cola_unity_440hz() {
    let fs = INTERNAL_SAMPLE_RATE;
    let hop = 256;
    let mut voc = CepstralVocoder::new(hop, 84);
    let latency = voc.latency_samples(); // N - H = 768

    let total_samples = 48_000; // 1 second
    let freq = 440.0_f32;
    let mut input = vec![0.0_f32; total_samples];
    for (n, s) in input.iter_mut().enumerate() {
        *s = 0.5 * (2.0 * PI * freq * (n as f32) / fs).sin();
    }

    let mut output = vec![0.0_f32; total_samples];
    for chunk_start in (0..total_samples).step_by(hop) {
        let end = (chunk_start + hop).min(total_samples);
        if end - chunk_start < hop {
            break;
        }
        // Force vocoder path active with pitch = 0.0, formant = 0.0
        voc.process_hop(
            &input[chunk_start..end],
            &mut output[chunk_start..end],
            0.0,
            0.0,
            true,
        );
    }

    // Measure steady-state (after 0.25 s warm-up) amplitude ripple and SNR against delayed input
    let start = 12_000;
    let end = 44_000;
    let mut sig_pow = 0.0_f64;
    let mut err_pow = 0.0_f64;
    let mut min_env = f32::MAX;
    let mut max_env = 0.0_f32;

    // Peak envelope per cycle (~109 samples) to verify amplitude ripple < 0.5%
    let window_len = 220;
    for blk in (start..end).step_by(window_len) {
        let mut blk_peak = 0.0_f32;
        for i in blk..(blk + window_len).min(end) {
            let ref_s = input[i - latency] as f64;
            let out_s = output[i] as f64;
            sig_pow += ref_s * ref_s;
            let diff = out_s - ref_s;
            err_pow += diff * diff;
            blk_peak = blk_peak.max(output[i].abs());
        }
        min_env = min_env.min(blk_peak);
        max_env = max_env.max(blk_peak);
    }

    let snr_db = 10.0 * (sig_pow / err_pow.max(1e-20)).log10();
    let ripple_pct = ((max_env - min_env) / 0.5) * 100.0;

    assert!(
        ripple_pct < 0.5,
        "COLA steady-state amplitude ripple too high: {:.4}% (min={}, max={})",
        ripple_pct,
        min_env,
        max_env
    );
    assert!(
        snr_db > 60.0,
        "COLA reconstruction SNR too low: {:.2} dB",
        snr_db
    );
}

/// Synthesizes a voiced-like harmonic buzz at `f0` shaped by two formant resonances (`f1`, `f2`).
fn synth_formant_buzz(fs: f32, len: usize, f0: f32, f1: f32, f2: f32) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    let mut h = 1;
    while (h as f32) * f0 < 4000.0 {
        let freq = (h as f32) * f0;
        // Two smooth Gaussian-like formant peaks in frequency
        let g1 = (-0.5 * ((freq - f1) / 140.0).powi(2)).exp();
        let g2 = (-0.5 * ((freq - f2) / 220.0).powi(2)).exp();
        let amp = 0.06 + 0.55 * g1 + 0.40 * g2;
        for (n, s) in out.iter_mut().enumerate() {
            *s += amp * (2.0 * PI * freq * (n as f32) / fs).sin();
        }
        h += 1;
    }
    // Normalize peak
    let peak = out.iter().fold(0.0_f32, |m, &v| m.max(v.abs())).max(1e-6);
    for s in out.iter_mut() {
        *s *= 0.5 / peak;
    }
    out
}

fn measure_spectrum_mag(signal: &[f32]) -> Vec<f32> {
    let n = 8192;
    let plan = FftPlan::new(n);
    let mut buf = vec![Complex::zero(); n];
    let start = signal.len() - n;
    for i in 0..n {
        let hann = 0.5 * (1.0 - (2.0 * PI * (i as f32) / (n as f32)).cos());
        buf[i] = Complex::new(signal[start + i] * hann, 0.0);
    }
    plan.forward(&mut buf);
    (0..=n / 2).map(|k| buf[k].abs()).collect()
}

fn peak_freq_in_range(mag: &[f32], fs: f32, n_fft: usize, f_lo: f32, f_hi: f32) -> f32 {
    let k_lo = ((f_lo * n_fft as f32) / fs).floor() as usize;
    let k_hi = ((f_hi * n_fft as f32) / fs).ceil() as usize;
    let mut best_k = k_lo;
    let mut best_v = -1.0_f32;
    for k in k_lo..=k_hi.min(mag.len() - 1) {
        if mag[k] > best_v {
            best_v = mag[k];
            best_k = k;
        }
    }
    // Parabolic interpolation for sub-bin accuracy
    if best_k > 0 && best_k + 1 < mag.len() {
        let y0 = mag[best_k - 1];
        let y1 = mag[best_k];
        let y2 = mag[best_k + 1];
        let denom = y0 - 2.0 * y1 + y2;
        if denom.abs() > 1e-9 {
            let delta = 0.5 * (y0 - y2) / denom;
            return ((best_k as f32) + delta.clamp(-0.5, 0.5)) * fs / (n_fft as f32);
        }
    }
    (best_k as f32) * fs / (n_fft as f32)
}

#[test]
fn test_pitch_and_formant_shift_independence() {
    let fs = INTERNAL_SAMPLE_RATE;
    let hop = 256;
    let total = 48_000;
    let input = synth_formant_buzz(fs, total, 150.0, 500.0, 1500.0);

    // Case A: Pitch = -2.0 st, Formant = 0.0 st
    let mut voc_a = CepstralVocoder::new(hop, 84);
    let mut out_a = vec![0.0_f32; total];
    for start in (0..total - hop).step_by(hop) {
        voc_a.process_hop(&input[start..start + hop], &mut out_a[start..start + hop], -2.0, 0.0, true);
    }
    let mag_a = measure_spectrum_mag(&out_a[..total - hop]);
    let f0_a = peak_freq_in_range(&mag_a, fs, 8192, 100.0, 180.0);
    let expected_f0 = 150.0 * 2.0_f32.powf(-2.0 / 12.0); // ~133.63 Hz
    assert!(
        (f0_a - expected_f0).abs() < 6.0,
        "Shifted F0 expected ~{:.1} Hz, got {:.1} Hz",
        expected_f0,
        f0_a
    );

    // Spectral centroid of F1 (300..750 Hz) and F2 (1100..1850 Hz) should stay near 500 Hz & 1500 Hz
    let band_centroid = |mag: &[f32], f_lo: f32, f_hi: f32| -> f64 {
        let k0 = ((f_lo * 8192.0 / fs) as usize).max(1);
        let k1 = ((f_hi * 8192.0 / fs) as usize).min(mag.len() - 1);
        let (mut num, mut den) = (0.0_f64, 0.0_f64);
        for k in k0..=k1 {
            let freq = (k as f64) * (fs as f64) / 8192.0;
            let w = (mag[k] as f64).powi(2);
            num += freq * w;
            den += w;
        }
        num / den.max(1e-20)
    };

    let mag_orig = measure_spectrum_mag(&input[..total - hop]);
    let c1_orig = band_centroid(&mag_orig, 300.0, 750.0);
    let c2_orig = band_centroid(&mag_orig, 1100.0, 1850.0);
    let c1_a = band_centroid(&mag_a, 300.0, 750.0);
    let c2_a = band_centroid(&mag_a, 1100.0, 1850.0);
    assert!(
        (c1_a - c1_orig).abs() < 60.0 && (c2_a - c2_orig).abs() < 80.0,
        "Formant centroids drifted too far under pitch-only shift: F1 {:.1}->{:.1}, F2 {:.1}->{:.1}",
        c1_orig,
        c1_a,
        c2_orig,
        c2_a
    );

    // Case B: Pitch = 0.0 st, Formant = -2.0 st
    let mut voc_b = CepstralVocoder::new(hop, 84);
    let mut out_b = vec![0.0_f32; total];
    for start in (0..total - hop).step_by(hop) {
        voc_b.process_hop(&input[start..start + hop], &mut out_b[start..start + hop], 0.0, -2.0, true);
    }
    let mag_b = measure_spectrum_mag(&out_b[..total - hop]);
    let f0_b = peak_freq_in_range(&mag_b, fs, 8192, 120.0, 180.0);
    assert!(
        (f0_b - 150.0).abs() < 5.0,
        "F0 should remain ~150 Hz under formant-only shift, got {:.1} Hz",
        f0_b
    );

    let c2_b = band_centroid(&mag_b, 1100.0, 1850.0);
    assert!(
        c2_b < c2_orig - 80.0,
        "Formant shift -2 st should lower F2 centroid significantly (orig={:.1} Hz, shifted={:.1} Hz)",
        c2_orig,
        c2_b
    );
}

#[test]
fn test_hf_crossover_alignment_and_no_comb_notches() {
    let fs = INTERNAL_SAMPLE_RATE;
    let f_cross = 4800.0_f32;
    let hop = 256;
    let total = 48_000;

    let mut rng = Lcg(0x12345678);
    let mut input = vec![0.0_f32; total];
    for (n, s) in input.iter_mut().enumerate() {
        let noise = 0.35 * rng.next_f32();
        let hi_sine = 0.35 * (2.0 * PI * 8000.0 * (n as f32) / fs).sin();
        *s = noise + hi_sine;
    }

    let mut crossover = LinkwitzRiley4Crossover::new(fs, f_cross);
    let mut vocoder = CepstralVocoder::new(hop, 84);
    let mut high_delay = DelayLine::new(VOCODER_FFT_SIZE, vocoder.latency_samples());

    let mut low_buf = vec![0.0_f32; hop];
    let mut low_voc = vec![0.0_f32; hop];
    let mut high_buf = vec![0.0_f32; hop];
    let mut output = vec![0.0_f32; total];

    // 1. White noise + 8000 Hz sine through LR4 + exact N-H delay alignment
    for start in (0..total - hop).step_by(hop) {
        for i in 0..hop {
            let (l, h) = crossover.process(input[start + i]);
            low_buf[i] = l;
            high_buf[i] = high_delay.process(h);
        }
        vocoder.process_hop(&low_buf, &mut low_voc, 0.0, 0.0, false);
        for i in 0..hop {
            output[start + i] = low_voc[i] + high_buf[i];
        }
    }

    // Compare spectral magnitude of output vs input around crossover (3500..6500 Hz) and at 8000 Hz
    let n_fft = 4096;
    let plan = FftPlan::new(n_fft);
    let mut in_pow = vec![0.0_f64; n_fft / 2 + 1];
    let mut out_pow = vec![0.0_f64; n_fft / 2 + 1];
    let delay = vocoder.latency_samples();

    for frame_start in (8192..(total - hop - n_fft)).step_by(2048) {
        let mut bi = vec![Complex::zero(); n_fft];
        let mut bo = vec![Complex::zero(); n_fft];
        for i in 0..n_fft {
            let w = 0.5 * (1.0 - (2.0 * PI * (i as f32) / (n_fft as f32)).cos());
            bi[i] = Complex::new(input[frame_start + i - delay] * w, 0.0);
            bo[i] = Complex::new(output[frame_start + i] * w, 0.0);
        }
        plan.forward(&mut bi);
        plan.forward(&mut bo);
        for k in 0..=n_fft / 2 {
            in_pow[k] += bi[k].norm_sq() as f64;
            out_pow[k] += bo[k].norm_sq() as f64;
        }
    }

    let k_lo = ((3500.0 * n_fft as f32) / fs) as usize;
    let k_hi = ((6500.0 * n_fft as f32) / fs) as usize;
    let mut max_dev_db = 0.0_f64;
    for k in k_lo..=k_hi {
        let db_diff = (10.0 * (out_pow[k] / in_pow[k].max(1e-18)).log10()).abs();
        if db_diff > max_dev_db {
            max_dev_db = db_diff;
        }
    }
    assert!(
        max_dev_db < 0.1,
        "Crossover region 3.5-6.5 kHz shows comb notch/deviation of {:.3} dB",
        max_dev_db
    );

    let k_8k = ((8000.0 * n_fft as f32) / fs).round() as usize;
    let diff_8k = (10.0 * (out_pow[k_8k] / in_pow[k_8k].max(1e-18)).log10()).abs();
    assert!(diff_8k < 0.1, "8000 Hz high-band gain error: {:.3} dB", diff_8k);

    // 2. Also verify phase alignment at f_cross (4800 Hz sine + 8000 Hz sine) with vocoder forced active
    crossover.reset();
    vocoder.reset();
    high_delay.reset();
    let mut tone_in = vec![0.0_f32; total];
    let mut tone_out = vec![0.0_f32; total];
    for (n, s) in tone_in.iter_mut().enumerate() {
        *s = 0.35 * (2.0 * PI * 4800.0 * (n as f32) / fs).sin()
            + 0.35 * (2.0 * PI * 8000.0 * (n as f32) / fs).sin();
    }
    for start in (0..total - hop).step_by(hop) {
        for i in 0..hop {
            let (l, h) = crossover.process(tone_in[start + i]);
            low_buf[i] = l;
            high_buf[i] = high_delay.process(h);
        }
        vocoder.process_hop(&low_buf, &mut low_voc, 0.0, 0.0, true);
        for i in 0..hop {
            tone_out[start + i] = low_voc[i] + high_buf[i];
        }
    }
    let mag_tone_in = measure_spectrum_mag(&tone_in[..total - hop]);
    let mag_tone_out = measure_spectrum_mag(&tone_out[..total - hop]);
    let k_4k8 = ((4800.0 * 8192.0) / fs).round() as usize;
    let err_4k8_db = (20.0 * (mag_tone_out[k_4k8] / mag_tone_in[k_4k8].max(1e-9)).log10()).abs();
    assert!(
        err_4k8_db < 0.25,
        "4800 Hz crossover tone amplitude error with vocoder active: {:.3} dB",
        err_4k8_db
    );
}

#[test]
fn test_full_chain_stability_and_ceiling_limiter() {
    let params = DspParams::default();
    let mut proc = VoiceProcessor::new(params);
    let ceiling_lin = 10.0_f32.powf(params.limiter_ceiling_db / 20.0) + 1e-4; // ~0.8913

    let hop = proc.hop_size();
    let mut in_buf = vec![0.0_f32; hop];
    let mut out_buf = vec![0.0_f32; hop];

    let check_out = |buf: &[f32], stage_name: &str| {
        for &s in buf {
            assert!(s.is_finite(), "Non-finite sample in {}", stage_name);
            assert!(
                s.abs() <= ceiling_lin,
                "Output exceeded ceiling {} ({:.5}) in {}",
                s,
                ceiling_lin,
                stage_name
            );
        }
    };

    // 1. Silence
    for _ in 0..20 {
        in_buf.fill(0.0);
        proc.process_hop(&in_buf, &mut out_buf, &params);
        check_out(&out_buf, "silence");
    }

    // 2. Dirac impulse (+10.0)
    in_buf.fill(0.0);
    in_buf[0] = 10.0;
    proc.process_hop(&in_buf, &mut out_buf, &params);
    check_out(&out_buf, "dirac-0");
    in_buf.fill(0.0);
    for _ in 0..15 {
        proc.process_hop(&in_buf, &mut out_buf, &params);
        check_out(&out_buf, "dirac-tail");
    }

    // 3. Extreme clipping (+-10.0) + NaN/Inf/subnormals
    for i in 0..hop {
        in_buf[i] = match i % 5 {
            0 => 10.0,
            1 => -10.0,
            2 => f32::NAN,
            3 => f32::INFINITY,
            _ => 1e-30,
        };
    }
    for _ in 0..10 {
        proc.process_hop(&in_buf, &mut out_buf, &params);
        check_out(&out_buf, "extreme-nan-inf");
    }

    // 4. 3 seconds of white noise (144,000 samples)
    proc.reset();
    let mut rng = Lcg(0xCAFEBABE);
    let total_hops = 144_000 / hop;
    for _ in 0..total_hops {
        for s in in_buf.iter_mut() {
            *s = rng.next_f32() * 1.5;
        }
        proc.process_hop(&in_buf, &mut out_buf, &params);
        check_out(&out_buf, "white-noise-3s");
    }
}

#[test]
fn test_asymmetric_saturator_generates_even_harmonics() {
    let fs = INTERNAL_SAMPLE_RATE;
    let mut sat = AsymmetricSaturator::new(fs);
    let n = 4096;
    let f0 = 200.0_f32;
    let mut out = vec![0.0_f32; n * 2];
    for (i, s) in out.iter_mut().enumerate() {
        let x = 0.1 * (2.0 * PI * f0 * (i as f32) / fs).sin();
        *s = sat.process(x, 0.25);
    }

    let plan = FftPlan::new(n);
    let mut buf = vec![Complex::zero(); n];
    for i in 0..n {
        let w = 0.5 * (1.0 - (2.0 * PI * (i as f32) / (n as f32)).cos());
        buf[i] = Complex::new(out[n + i] * w, 0.0);
    }
    plan.forward(&mut buf);

    let k1 = (200.0 * n as f32 / fs).round() as usize;
    let k2 = (400.0 * n as f32 / fs).round() as usize; // 2nd harmonic (even)
    let k3 = (600.0 * n as f32 / fs).round() as usize; // 3rd harmonic (odd)

    let mag1 = buf[k1].abs();
    let mag2 = buf[k2].abs();
    let mag3 = buf[k3].abs();

    assert!(
        mag2 > mag1 * 0.002 && mag2 > mag3,
        "Asymmetric saturator must produce dominant 2nd-order even harmonic at speech levels (f1={}, f2={}, f3={})",
        mag1,
        mag2,
        mag3
    );
}

#[test]
fn test_spsc_and_cubic_resampler() {
    // SPSC wrap-around integrity
    let (mut tx, mut rx) = spsc_channel(128);
    let mut chunk = [0.0_f32; 73];
    let mut out = [0.0_f32; 73];
    let mut seq = 0usize;
    for _ in 0..25 {
        for s in chunk.iter_mut() {
            *s = seq as f32;
            seq += 1;
        }
        assert_eq!(tx.push_slice(&chunk), 73);
        assert_eq!(rx.pop_slice(&mut out), 73);
        assert_eq!(chunk, out);
    }

    // CubicResampler 44100 -> 48000 sine fidelity
    let mut resampler = CubicResampler::new(44100, 48000);
    let n_in = 4410; // 100 ms
    let input: Vec<f32> = (0..n_in)
        .map(|i| (2.0 * PI * 440.0 * (i as f32) / 44100.0).sin())
        .collect();
    let mut resampled = vec![0.0_f32; 5000];
    let n_out = resampler.process_all(&input, &mut resampled);
    assert!(
        (n_out as isize - 4800).abs() <= 2,
        "Expected ~4800 samples, got {}",
        n_out
    );

    // Check error in steady state accounting for the 2-sample Catmull-Rom history delay
    let ratio = 44100.0_f32 / 48000.0_f32;
    let mut max_err = 0.0_f32;
    for i in 10..n_out - 10 {
        let src_pos = (i as f32) * ratio - 2.0;
        let expected = (2.0 * PI * 440.0 * src_pos / 44100.0).sin();
        max_err = max_err.max((resampled[i] - expected).abs());
    }
    assert!(
        max_err < 1e-3,
        "Cubic resampler 44.1->48k error too high: {}",
        max_err
    );
}
