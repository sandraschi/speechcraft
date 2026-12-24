//! Where SpeechCraft keeps what it remembers.
//!
//! Everything lives under `%LOCALAPPDATA%\speechcraft` (the same folder as
//! `layout.json` and the models), so an installed app does not depend on the
//! directory it happened to be started from. Exports go to the user's
//! Documents folder. `SPEECHCRAFT_DATA_DIR` overrides the data folder (tests).
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::models::{SpeechCraftSettings, SpokenTimelineItem, VoiceprintProfile};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const DATA_DIR_ENV: &str = "SPEECHCRAFT_DATA_DIR";
const SETTINGS_FILE: &str = "settings.json";
const TIMELINE_FILE: &str = "timeline.json";
const VOICEPRINTS_FILE: &str = "voiceprints.json";
/// Where older builds wrote settings: the directory the app was started from.
const LEGACY_SETTINGS_FILE: &str = "speechcraft-settings.json";

/// The data folder. Not created here.
#[must_use]
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("speechcraft")
}

#[must_use]
pub fn settings_path() -> PathBuf {
    data_dir().join(SETTINGS_FILE)
}

/// `Documents\SpeechCraft`, the folder exports are written to. Not created here.
#[must_use]
pub fn exports_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join("Documents"))
        .unwrap_or_else(data_dir)
        .join("SpeechCraft")
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| format!("cannot encode: {e}"))?;
    // Write beside the target and rename, so a crash never leaves half a file.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Saved settings, or `None` when nothing was saved yet. Falls back once to the
/// legacy `speechcraft-settings.json` in the current directory.
#[must_use]
pub fn load_settings() -> Option<SpeechCraftSettings> {
    read_json(&settings_path()).or_else(|| {
        let legacy = std::env::current_dir().ok()?.join(LEGACY_SETTINGS_FILE);
        read_json(&legacy)
    })
}

/// Saves the settings; the path on success.
pub fn save_settings(s: &SpeechCraftSettings) -> Result<PathBuf, String> {
    let path = settings_path();
    write_json(&path, s)?;
    Ok(path)
}

#[must_use]
pub fn load_timeline() -> Vec<SpokenTimelineItem> {
    read_json(&data_dir().join(TIMELINE_FILE)).unwrap_or_default()
}

pub fn save_timeline(items: &[SpokenTimelineItem]) -> Result<(), String> {
    write_json(&data_dir().join(TIMELINE_FILE), &items)
}

#[must_use]
pub fn load_voiceprints() -> Vec<VoiceprintProfile> {
    read_json(&data_dir().join(VOICEPRINTS_FILE)).unwrap_or_default()
}

pub fn save_voiceprints(items: &[VoiceprintProfile]) -> Result<(), String> {
    write_json(&data_dir().join(VOICEPRINTS_FILE), &items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_creates_the_folder_and_leaves_no_temp_file() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("speechcraft-storage-{}", std::process::id()));
        let path = dir.join("nested").join("settings.json");
        let s = SpeechCraftSettings {
            locale_code: "de".into(),
            ..SpeechCraftSettings::default()
        };
        write_json(&path, &s)?;
        let back: SpeechCraftSettings = read_json(&path).ok_or("not readable")?;
        assert_eq!(back.locale_code, "de");
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn old_settings_files_without_new_fields_still_load() {
        let s: Option<SpeechCraftSettings> = serde_json::from_str(r#"{"locale_code":"ja"}"#).ok();
        assert_eq!(s.map(|s| s.locale_code).as_deref(), Some("ja"));
    }

    #[test]
    fn a_settings_file_from_before_the_provider_and_wake_fields_were_dropped_loads(
    ) -> Result<(), String> {
        // As written by 0.3.0: legacy wake fields, stt_provider and tts_provider included.
        let old = r#"{
            "input_device_name": "Microphone (C922)",
            "output_device_name": "Speakers",
            "keyword": "wakeywakey",
            "sensitivity": 0.5,
            "vad_threshold": 0.5,
            "wake_greeting": "Hello.",
            "sleep_keyword": "sleepsleep",
            "listen_command_seconds": 6,
            "router_url": "http://127.0.0.1:10996/api/voice/intent",
            "speak_reply": false,
            "stt_provider": "WhisperLocal",
            "tts_provider": "KokoroLocal",
            "locale_code": "de",
            "dark_theme": false
        }"#;
        let s: SpeechCraftSettings =
            serde_json::from_str(old).map_err(|e| format!("old settings no longer load: {e}"))?;
        assert_eq!(s.output_device_name.as_deref(), Some("Speakers"));
        assert_eq!(s.locale_code, "de");
        assert!(!s.speak_reply && !s.dark_theme);
        assert_eq!(s.speech_engine, crate::models::SpeechEngine::Gemini);
        // Saved again, the dropped fields are gone.
        let saved = serde_json::to_string(&s).unwrap_or_default();
        for gone in ["keyword", "stt_provider", "tts_provider", "sensitivity"] {
            assert!(!saved.contains(gone), "{gone} still written");
        }
        Ok(())
    }
}
