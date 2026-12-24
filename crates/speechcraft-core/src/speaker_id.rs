//! Who is speaking: enrolled voices compared with a trained speaker model
//! (`speechcraft_local::speaker`). The model is loaded once and kept.
//!
//! This names a voice among the enrolled ones. It is not proof of identity (a recording
//! of a person scores as that person) and must never grant access to anything.
//! All samples here are 16 kHz mono.

use crate::models::VoiceprintProfile;
use speechcraft_local::models::model_root;
use speechcraft_local::speaker::{self, SpeakerModel, METHOD, SAME_SPEAKER_THRESHOLD};
use speechcraft_local::SAMPLE_RATE;
use std::sync::{Mutex, PoisonError};

static MODEL: Mutex<Option<SpeakerModel>> = Mutex::new(None);

/// Whether the speaker model file is on this computer.
#[must_use]
pub fn installed() -> bool {
    model_root().join(speaker::SPEAKER_MODEL).is_file()
}

/// The voice in `samples`, which must already be speech (a cut-out command).
fn embed(samples: &[f32]) -> Result<Vec<f32>, String> {
    let mut slot = MODEL.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_none() {
        *slot = Some(SpeakerModel::open(&model_root(), 2).map_err(|e| e.to_string())?);
    }
    slot.as_ref()
        .and_then(|model| model.embed(SAMPLE_RATE, samples))
        .ok_or_else(|| {
            format!(
                "not enough speech: at least {:.1} s is needed, {:.1} s was found",
                speaker::MIN_SECONDS,
                samples.len() as f32 / SAMPLE_RATE as f32
            )
        })
}

/// The voice in a raw recording. Only the parts with speech count: room noise gives a
/// vector too, and enrolling one would make a "person" out of the noise.
pub fn embed_recording(samples: &[f32]) -> Result<Vec<f32>, String> {
    let speech = speaker::speech_only(&model_root(), samples).map_err(|e| e.to_string())?;
    embed(&speech)
}

/// The enrolled voice that `probe` matches best, with its score, or `None` when nobody
/// enrolled with this model reaches the threshold.
#[must_use]
pub fn best_profile<'a>(
    probe: &[f32],
    profiles: &'a [VoiceprintProfile],
) -> Option<(&'a VoiceprintProfile, f32)> {
    profiles
        .iter()
        .filter(|p| p.method == METHOD)
        .map(|p| (p, speaker::cosine(probe, &p.embedding)))
        .filter(|(_, score)| *score >= SAME_SPEAKER_THRESHOLD)
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Names the speaker of a cut-out command among `profiles`. `None` when nobody is
/// enrolled, the model is missing, the command is too short, or nobody matches.
#[must_use]
pub fn identify(samples: &[f32], profiles: &[VoiceprintProfile]) -> Option<(String, f32)> {
    if !profiles.iter().any(|p| p.method == METHOD) {
        return None;
    }
    let probe = embed(samples).ok()?;
    best_profile(&probe, profiles).map(|(p, score)| (p.name.clone(), score))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, method: &str, embedding: Vec<f32>) -> VoiceprintProfile {
        VoiceprintProfile {
            profile_id: name.to_lowercase(),
            name: name.to_string(),
            gender: String::new(),
            accent: String::new(),
            sample_count: 48_000,
            similarity_confidence: 0.0,
            method: method.to_string(),
            embedding,
        }
    }

    #[test]
    fn only_profiles_from_the_trained_model_can_match() {
        let profiles = [
            profile("Legacy", "", vec![1.0, 0.0]),
            profile("Anna", METHOD, vec![0.0, 1.0]),
        ];
        // The probe points exactly at the legacy profile; it must not match it.
        assert!(best_profile(&[1.0, 0.0], &profiles).is_none());
        let hit = best_profile(&[0.1, 0.99], &profiles).map(|(p, _)| p.name.as_str());
        assert_eq!(hit, Some("Anna"));
    }

    #[test]
    fn the_closest_voice_wins_and_a_low_score_names_nobody() {
        let profiles = [
            profile("Anna", METHOD, vec![1.0, 0.0]),
            profile("Ben", METHOD, vec![0.8, 0.6]),
        ];
        let hit = best_profile(&[0.6, 0.8], &profiles).map(|(p, _)| p.name.as_str());
        assert_eq!(hit, Some("Ben"));
        assert!(best_profile(&[-1.0, 0.1], &profiles).is_none());
    }

    #[test]
    fn without_a_trained_profile_nobody_is_named() {
        let profiles = [profile("Legacy", "", vec![1.0; 32])];
        assert!(identify(&[0.1; 32_000], &profiles).is_none());
        assert!(identify(&[0.1; 32_000], &[]).is_none());
    }
}
