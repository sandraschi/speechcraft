//! Persisted window layout: which bars are visible and the UI zoom.
//! Stored in `%LOCALAPPDATA%\speechcraft\layout.json`, written only when it changes.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutState {
    pub show_buttonbar: bool,
    pub show_left_sidebar: bool,
    pub show_chat_dock: bool,
    pub show_status_bar: bool,
    pub ui_zoom: f32,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            show_buttonbar: true,
            show_left_sidebar: true,
            show_chat_dock: true,
            show_status_bar: true,
            ui_zoom: 1.0,
        }
    }
}

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(base.join("speechcraft").join("layout.json"))
}

impl LayoutState {
    pub fn load() -> Self {
        let Some(p) = path() else {
            return Self::default();
        };
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .map(|mut l| {
                l.ui_zoom = l.ui_zoom.clamp(0.75, 2.25);
                l
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_falls_back_to_defaults() {
        let l: LayoutState =
            serde_json::from_str(r#"{"show_chat_dock":false}"#).unwrap_or_default();
        assert!(!l.show_chat_dock);
        assert!(l.show_buttonbar && l.show_left_sidebar && l.show_status_bar);
        assert!((l.ui_zoom - 1.0).abs() < f32::EPSILON);
    }
}
