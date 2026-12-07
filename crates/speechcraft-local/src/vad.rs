//! Voice activity detection with Silero: cuts the spoken command after the wake word at the
//! speaker's pause instead of recording a fixed number of seconds.

use crate::models::{file, SILERO_VAD};
use crate::{Error, Result, SAMPLE_RATE};
use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};
use std::path::Path;

/// Silero works on 512-sample windows at 16 kHz.
pub const WINDOW: usize = 512;

pub struct Endpointer {
    vad: VoiceActivityDetector,
    pending: Vec<f32>,
}

impl Endpointer {
    /// `silence_s`: pause that ends an utterance. `max_s`: hard cap on one utterance.
    pub fn open(root: &Path, silence_s: f32, max_s: f32) -> Result<Self> {
        let cfg = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(file(root, SILERO_VAD)?),
                threshold: 0.5,
                min_silence_duration: silence_s,
                min_speech_duration: 0.25,
                window_size: WINDOW as i32,
                max_speech_duration: max_s,
            },
            sample_rate: SAMPLE_RATE,
            num_threads: 1,
            provider: Some("cpu".into()),
            ..Default::default()
        };
        let vad = VoiceActivityDetector::create(&cfg, max_s + 5.0)
            .ok_or(Error::Create("voice activity detector"))?;
        Ok(Self {
            vad,
            pending: Vec::new(),
        })
    }

    /// Feeds samples; returns each finished utterance.
    pub fn feed(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() / WINDOW * WINDOW;
        for chunk in self.pending[..whole].chunks(WINDOW) {
            self.vad.accept_waveform(chunk);
        }
        self.pending.drain(..whole);
        self.drain()
    }

    /// Ends the input and returns what is left (files and tests).
    pub fn finish(&mut self) -> Vec<Vec<f32>> {
        self.vad.flush();
        self.drain()
    }

    /// True while someone is speaking.
    #[must_use]
    pub fn speaking(&self) -> bool {
        self.vad.detected()
    }

    pub fn reset(&mut self) {
        self.vad.reset();
        self.pending.clear();
    }

    fn drain(&mut self) -> Vec<Vec<f32>> {
        let mut out = Vec::new();
        while !self.vad.is_empty() {
            if let Some(seg) = self.vad.front() {
                out.push(seg.samples().to_vec());
            }
            self.vad.pop();
        }
        out
    }
}
