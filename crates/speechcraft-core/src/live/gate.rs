//! Speaker-mode microphone gate: keeps the mic closed while the model's own
//! voice or external sound (the organ) could be picked up and fed back.

use crate::live::proto::AudioMode;

/// Milliseconds the mic stays closed after the model's audio finishes playing.
pub const TAIL_MS: u64 = 300;

#[derive(Clone, Debug)]
pub struct Gate {
    pub mode: AudioMode,
    /// External sound (organ) is currently playing.
    pub external_sound: bool,
    /// Talk key is held: always send.
    pub talk_down: bool,
    playing_until_ms: u64,
}

impl Gate {
    pub fn new(mode: AudioMode) -> Self {
        Self {
            mode,
            external_sound: false,
            talk_down: false,
            playing_until_ms: 0,
        }
    }

    /// Records that the model's audio ends playing at `ms`. Keeps the later of
    /// the stored and the given value.
    pub fn model_audio_ends_at(&mut self, ms: u64) {
        self.playing_until_ms = self.playing_until_ms.max(ms);
    }

    pub fn should_send(&self, now_ms: u64) -> bool {
        self.reason(now_ms).is_none()
    }

    /// Why the mic is closed: `"speaking"`, `"external"`, or `None` when open.
    pub fn reason(&self, now_ms: u64) -> Option<&'static str> {
        if self.talk_down || self.mode == AudioMode::Headphones {
            return None;
        }
        // A stored end of 0 means no model audio has been recorded yet.
        if self.playing_until_ms > 0
            && now_ms < self.playing_until_ms.saturating_add(TAIL_MS)
        {
            return Some("speaking");
        }
        if self.external_sound {
            return Some("external");
        }
        None
    }
}
