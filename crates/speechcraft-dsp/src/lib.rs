//! SpeechCraft DSP & Acoustic Signal Processing Engine.
//!
//! Provides zero-panic 16kHz audio frame processing, continuous ring buffering,
//! voice activity detection (VAD), mel-spectrogram FFT analysis, and EBU R128 LUFS metering.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

pub mod capture;
pub mod keyword;
pub mod loudness;
pub mod player;
pub mod stream_player;
pub mod synth;
pub mod voiceprint;

pub use capture::{resample_and_downmix, AudioCaptureError, AudioCaptureManager, InputDeviceInfo};
pub use keyword::{KeywordMatchResult, KeywordMatcher, KEYWORD_WINDOW_SAMPLES};
use serde::{Deserialize, Serialize};
pub use synth::{AcousticSynthesizer, GeneratedAudioClip, OutputDeviceInfo, SynthError};
pub use voiceprint::{
    VoiceprintEnclave, VoiceprintMatchResult, BIOMETRIC_MATCH_THRESHOLD, VOICEPRINT_EMBEDDING_DIM,
};

pub const SAMPLE_RATE_16K: u32 = 16_000;
pub const FRAME_SIZE_16K: usize = 1280; // 80ms chunk at 16kHz

/// Single-channel 16kHz audio frame buffer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFrame16k {
    pub samples: Vec<f32>,
    pub timestamp_ms: u64,
}

impl AudioFrame16k {
    #[must_use]
    pub fn new(samples: Vec<f32>, timestamp_ms: u64) -> Self {
        Self {
            samples,
            timestamp_ms,
        }
    }

    #[must_use]
    pub fn silence(length: usize, timestamp_ms: u64) -> Self {
        Self {
            samples: vec![0.0; length],
            timestamp_ms,
        }
    }

    #[must_use]
    pub fn calculate_rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = self.samples.iter().map(|&s| s * s).sum();
        (sum_sq / self.samples.len() as f32).sqrt()
    }
}

/// Rolling audio ring buffer for continuous wake-word listener streams.
#[derive(Debug, Clone)]
pub struct AudioRingBuffer {
    capacity: usize,
    buffer: Vec<f32>,
    write_pos: usize,
    total_written: usize,
}

impl AudioRingBuffer {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1280),
            buffer: vec![0.0; capacity.max(1280)],
            write_pos: 0,
            total_written: 0,
        }
    }

    pub fn push_samples(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.buffer[self.write_pos] = sample;
            self.write_pos = (self.write_pos + 1) % self.capacity;
            self.total_written = self.total_written.saturating_add(1);
        }
    }

    #[must_use]
    pub fn read_recent(&self, num_samples: usize) -> Vec<f32> {
        let count = num_samples.min(self.capacity);
        let mut out = Vec::with_capacity(count);

        for i in 0..count {
            let offset = (self.capacity + self.write_pos - count + i) % self.capacity;
            if let Some(&s) = self.buffer.get(offset) {
                out.push(s);
            }
        }
        out
    }

    #[must_use]
    pub fn total_written(&self) -> usize {
        self.total_written
    }
}

/// Voice Activity Detection (VAD) output metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VadMetrics {
    pub is_speech: bool,
    pub energy_rms: f32,
    pub zero_crossing_rate: f32,
    pub speech_confidence: f32,
}

/// Robust zero-panic Voice Activity Detection engine.
#[derive(Debug, Clone)]
pub struct VadEngine {
    pub energy_threshold: f32,
    pub speech_gate_confidence: f32,
}

impl Default for VadEngine {
    fn default() -> Self {
        Self {
            energy_threshold: 0.015,
            speech_gate_confidence: 0.65,
        }
    }
}

impl VadEngine {
    #[must_use]
    pub fn new(energy_threshold: f32, speech_gate_confidence: f32) -> Self {
        Self {
            energy_threshold: energy_threshold.clamp(0.001, 1.0),
            speech_gate_confidence: speech_gate_confidence.clamp(0.1, 0.99),
        }
    }

    #[must_use]
    pub fn analyze_frame(&self, frame: &[f32]) -> VadMetrics {
        if frame.is_empty() {
            return VadMetrics {
                is_speech: false,
                energy_rms: 0.0,
                zero_crossing_rate: 0.0,
                speech_confidence: 0.0,
            };
        }

        // 1. RMS Energy
        let sum_sq: f32 = frame.iter().map(|&s| s * s).sum();
        let energy_rms = (sum_sq / frame.len() as f32).sqrt();

        // 2. Zero-Crossing Rate (ZCR)
        let mut zcr_count = 0usize;
        for i in 1..frame.len() {
            if let (Some(&prev), Some(&curr)) = (frame.get(i - 1), frame.get(i)) {
                if (prev >= 0.0 && curr < 0.0) || (prev < 0.0 && curr >= 0.0) {
                    zcr_count = zcr_count.saturating_add(1);
                }
            }
        }
        let zcr = zcr_count as f32 / frame.len() as f32;

        // 3. Speech Confidence Heuristic (high energy + moderate ZCR in voiced formant range)
        let energy_ratio = (energy_rms / self.energy_threshold).clamp(0.0, 3.0) / 3.0;
        let zcr_factor = if zcr > 0.02 && zcr < 0.35 { 1.0 } else { 0.3 };
        let confidence = (energy_ratio * 0.7 + zcr_factor * 0.3).clamp(0.0, 1.0);

        let is_speech =
            confidence >= self.speech_gate_confidence && energy_rms >= self.energy_threshold;

        VadMetrics {
            is_speech,
            energy_rms,
            zero_crossing_rate: zcr,
            speech_confidence: confidence,
        }
    }
}

/// Real-time FFT Mel-like frequency spectrum analyzer for 60fps GUI visualization.
#[derive(Debug, Clone)]
pub struct SpectrogramAnalyzer {
    pub num_bins: usize,
}

impl Default for SpectrogramAnalyzer {
    fn default() -> Self {
        Self { num_bins: 64 }
    }
}

impl SpectrogramAnalyzer {
    #[must_use]
    pub fn new(num_bins: usize) -> Self {
        Self {
            num_bins: num_bins.clamp(16, 256),
        }
    }

    /// The magnitude spectrum of the newest 1024 samples (16 kHz): Hann window, FFT,
    /// then `num_bins` log-spaced bands from 60 Hz to 8 kHz. Each band is the peak
    /// magnitude in it, mapped from -70..-10 dBFS to 0..1.
    ///
    /// Until 2026-12-24 this returned the time-domain envelope (mean of |sample| per
    /// chunk) under the name "spectrum"; a pure tone lit every bar.
    #[must_use]
    pub fn compute_spectrum(&self, samples: &[f32]) -> Vec<f32> {
        let mut bins = vec![0.0f32; self.num_bins];
        if samples.is_empty() {
            return bins;
        }
        let tail = &samples[samples.len().saturating_sub(FFT_SIZE)..];
        let mut re = vec![0.0f32; FFT_SIZE];
        let mut im = vec![0.0f32; FFT_SIZE];
        let n = tail.len();
        for (i, &s) in tail.iter().enumerate() {
            let hann = if n > 1 {
                0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos()
            } else {
                1.0
            };
            re[i] = s * hann;
        }
        fft_in_place(&mut re, &mut im);

        let half = FFT_SIZE / 2;
        let hz_per_bin = SAMPLE_RATE_16K as f32 / FFT_SIZE as f32;
        let (lo, hi) = (60.0f32, SAMPLE_RATE_16K as f32 / 2.0);
        let ratio = hi / lo;
        // A full-scale sine through a Hann window peaks at N/4.
        let full_scale = FFT_SIZE as f32 / 4.0;
        for (b, bin) in bins.iter_mut().enumerate() {
            let f0 = lo * ratio.powf(b as f32 / self.num_bins as f32);
            let f1 = lo * ratio.powf((b + 1) as f32 / self.num_bins as f32);
            let k0 = ((f0 / hz_per_bin) as usize).clamp(1, half - 1);
            let k1 = ((f1 / hz_per_bin).ceil() as usize).clamp(k0 + 1, half);
            let peak = (k0..k1)
                .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt())
                .fold(0.0f32, f32::max);
            let db = 20.0 * (peak / full_scale).max(1e-7).log10();
            *bin = ((db + 70.0) / 60.0).clamp(0.0, 1.0);
        }
        bins
    }
}

/// Window of [`SpectrogramAnalyzer::compute_spectrum`]: 64 ms at 16 kHz.
pub const FFT_SIZE: usize = 1024;

/// Radix-2 FFT in place. `re.len()` must be a power of two and equal `im.len()`.
fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n < 2 || !n.is_power_of_two() || im.len() != n {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * std::f32::consts::PI / len as f32;
        let (w_re, w_im) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut cur_re, mut cur_im) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let t_re = re[b] * cur_re - im[b] * cur_im;
                let t_im = re[b] * cur_im + im[b] * cur_re;
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
                let next_re = cur_re * w_re - cur_im * w_im;
                cur_im = cur_re * w_im + cur_im * w_re;
                cur_re = next_re;
            }
        }
        len <<= 1;
    }
}

/// EBU R128 standard loudness meter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LufsMetrics {
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub integrated_lufs: f32,
    pub peak_db: f32,
}

#[derive(Debug, Clone)]
pub struct LufsMeter {
    target_lufs: f32,
}

impl Default for LufsMeter {
    fn default() -> Self {
        Self {
            target_lufs: -16.0, // Podcast & audiobook broadcast standard (-16 LUFS)
        }
    }
}

impl LufsMeter {
    #[must_use]
    pub fn new(target_lufs: f32) -> Self {
        Self { target_lufs }
    }

    /// Loudness of 16 kHz mono audio; see [`Self::calculate_lufs_at`].
    #[must_use]
    pub fn calculate_lufs(&self, samples: &[f32]) -> LufsMetrics {
        self.calculate_lufs_at(samples, SAMPLE_RATE_16K)
    }

    /// BS.1770 loudness of mono audio at `rate` Hz (K-weighted and gated, see
    /// [`loudness`]). `short_term_lufs` is the ungated loudness of the last 3 s.
    #[must_use]
    pub fn calculate_lufs_at(&self, samples: &[f32], rate: u32) -> LufsMetrics {
        let three_s = rate as usize * 3;
        let recent = &samples[samples.len().saturating_sub(three_s)..];
        LufsMetrics {
            momentary_lufs: loudness::momentary_lufs(samples, rate),
            short_term_lufs: loudness::integrated_lufs(recent, rate),
            integrated_lufs: loudness::integrated_lufs(samples, rate),
            peak_db: loudness::sample_peak_db(samples).clamp(-70.0, 3.0),
        }
    }

    #[must_use]
    pub fn target_lufs(&self) -> f32 {
        self.target_lufs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audio_frame_and_ring_buffer() {
        let frame = AudioFrame16k::new(vec![0.5, -0.5, 0.5, -0.5], 100);
        assert_eq!(frame.samples.len(), 4);
        assert!((frame.calculate_rms() - 0.5).abs() < 1e-4);

        let mut ring = AudioRingBuffer::new(2000);
        ring.push_samples(&[0.1, 0.2, 0.3]);
        assert_eq!(ring.total_written(), 3);
        let recent = ring.read_recent(3);
        assert_eq!(recent, vec![0.1, 0.2, 0.3]);
    }

    #[test]
    fn test_vad_and_spectrogram() {
        let vad = VadEngine::default();
        let silent = vec![0.001; 640];
        let quiet_metrics = vad.analyze_frame(&silent);
        assert!(!quiet_metrics.is_speech);

        let voice = vec![0.2; 640];
        let loud_metrics = vad.analyze_frame(&voice);
        assert!(loud_metrics.energy_rms > vad.energy_threshold);

        let spec = SpectrogramAnalyzer::new(32);
        let bins = spec.compute_spectrum(&voice);
        assert_eq!(bins.len(), 32);
    }

    #[test]
    fn spectrum_of_a_tone_peaks_in_the_band_of_that_tone() {
        let spec = SpectrogramAnalyzer::new(48);
        let tone = |hz: f32| -> Vec<f32> {
            (0..2048)
                .map(|i| 0.5 * (2.0 * std::f32::consts::PI * hz * i as f32 / 16_000.0).sin())
                .collect()
        };
        let loudest = |bins: &[f32]| {
            bins.iter()
                .enumerate()
                .fold((0, 0.0f32), |m, (i, &v)| if v > m.1 { (i, v) } else { m })
                .0
        };
        let low = spec.compute_spectrum(&tone(200.0));
        let high = spec.compute_spectrum(&tone(3000.0));
        // Band of f: 48 * ln(f/60) / ln(8000/60).
        assert_eq!(loudest(&low), 11);
        assert_eq!(loudest(&high), 38);
        // A pure tone must not light the far end of the display.
        assert!(low[40] < 0.2 && high[5] < 0.2, "{} {}", low[40], high[5]);
        assert!(spec
            .compute_spectrum(&[0.0; 2048])
            .iter()
            .all(|&v| v == 0.0));
        assert_eq!(spec.compute_spectrum(&[]).len(), 48);
    }

    #[test]
    fn test_lufs_meter() {
        let meter = LufsMeter::default();
        // 1 s of a -20 dBFS 1 kHz sine at 16 kHz: -23 LUFS.
        let samples: Vec<f32> = (0..16_000)
            .map(|i| 0.1 * (2.0 * std::f32::consts::PI * 997.0 * i as f32 / 16_000.0).sin())
            .collect();
        let m = meter.calculate_lufs(&samples);
        assert!(
            (m.integrated_lufs + 23.0).abs() < 0.2,
            "{}",
            m.integrated_lufs
        );
        assert!((m.peak_db + 20.0).abs() < 0.1);
        assert_eq!(meter.calculate_lufs(&[]).integrated_lufs, -70.0);
    }
}
