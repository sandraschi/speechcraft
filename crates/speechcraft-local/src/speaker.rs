//! Speaker embeddings from a trained model (WeSpeaker CAM++ trained on VoxCeleb, through
//! sherpa-onnx): a recording of a voice becomes a vector, and two recordings of the same
//! person give vectors that point the same way.
//!
//! This tells voices apart. It is not proof of identity: a recording of a person scores as
//! that person. Nothing in SpeechCraft may use it to grant access.

use crate::models::file;
use crate::vad::Endpointer;
use crate::{Error, Result};
use sherpa_onnx::{SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig};
use std::path::Path;

/// File name of the speaker model under the model root.
pub const SPEAKER_MODEL: &str = "wespeaker_en_voxceleb_CAM++.onnx";

/// Short name stored with a profile, so a profile made by another method is never
/// compared with this model's vectors.
pub const METHOD: &str = "wespeaker-campplus-voxceleb";

/// Cosine score from which two recordings count as the same speaker.
///
/// Measured on 2026-12-24 with `speaker_scores_on_the_test_clips` (13 different voices
/// from the installed models' own test clips, each split in two halves, so the pieces are
/// only a few seconds long): the lowest of 13 same-speaker scores was 0.579 and the
/// highest of 312 different-speaker scores was 0.474. 0.52 sits between them, with no
/// false accept and no false reject on that set. The gap is narrow and the set is small
/// and clean: expect both kinds of error on noisy audio and on very short recordings.
pub const SAME_SPEAKER_THRESHOLD: f32 = 0.52;

/// The shortest recording worth embedding. Shorter clips give unstable vectors.
pub const MIN_SECONDS: f32 = 1.0;

/// A loaded speaker model.
pub struct SpeakerModel {
    extractor: SpeakerEmbeddingExtractor,
}

impl SpeakerModel {
    /// Loads the model from `root`. [`Error::MissingModel`] when the file is not there.
    pub fn open(root: &Path, threads: i32) -> Result<Self> {
        let config = SpeakerEmbeddingExtractorConfig {
            model: Some(file(root, SPEAKER_MODEL)?),
            num_threads: threads.max(1),
            ..Default::default()
        };
        let extractor =
            SpeakerEmbeddingExtractor::create(&config).ok_or(Error::Create("speaker model"))?;
        Ok(Self { extractor })
    }

    /// The voice in `samples` (mono, any rate) as a unit-length vector. `None` when the
    /// recording is shorter than [`MIN_SECONDS`] or the model cannot use it.
    #[must_use]
    pub fn embed(&self, sample_rate: i32, samples: &[f32]) -> Option<Vec<f32>> {
        if sample_rate <= 0 || (samples.len() as f32) < MIN_SECONDS * sample_rate as f32 {
            return None;
        }
        let stream = self.extractor.create_stream()?;
        stream.accept_waveform(sample_rate, samples);
        stream.input_finished();
        if !self.extractor.is_ready(&stream) {
            return None;
        }
        let mut v = self.extractor.compute(&stream)?;
        normalize(&mut v).then_some(v)
    }
}

/// Scales `v` to length 1. False when it is all zeros or holds a value that is not a number.
fn normalize(v: &mut [f32]) -> bool {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= f32::EPSILON {
        return false;
    }
    for x in v.iter_mut() {
        *x /= norm;
    }
    true
}

/// Cosine of the angle between two vectors: 1 the same direction, 0 unrelated, below 0
/// opposed. 0 when the lengths differ or one is empty, so vectors from different models
/// never match.
#[must_use]
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na <= f32::EPSILON || nb <= f32::EPSILON {
        return 0.0;
    }
    (dot / (na * nb)).clamp(-1.0, 1.0)
}

/// The parts of a 16 kHz recording that hold speech, joined, found by the Silero detector.
/// Room noise gives a vector too, so a raw recording must go through here first.
pub fn speech_only(root: &Path, samples: &[f32]) -> Result<Vec<f32>> {
    let mut vad = Endpointer::open(root, 0.3, 30.0)?;
    let mut parts = vad.feed(samples);
    parts.extend(vad.finish());
    Ok(parts.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_is_one_for_the_same_direction_and_zero_for_a_length_mismatch() {
        assert!((cosine(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert!((cosine(&[1.0, 0.0], &[-1.0, 0.0]) + 1.0).abs() < 1e-6);
        assert_eq!(cosine(&[1.0, 0.0], &[1.0, 0.0, 0.0]), 0.0);
        assert_eq!(cosine(&[], &[]), 0.0);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    }

    #[test]
    fn normalize_refuses_silence() {
        let mut v = vec![3.0, 4.0];
        assert!(normalize(&mut v));
        assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6);
        assert!(!normalize(&mut [0.0, 0.0]));
        assert!(!normalize(&mut [f32::NAN, 1.0]));
    }
}
