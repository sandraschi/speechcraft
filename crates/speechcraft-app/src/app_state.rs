//! Building the app state, saving settings, and the background polling that feeds the
//! Cockpit from the microphone. Split out of `main.rs`.

use super::*;

impl SpeechCraftApp {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let store = DatabaseStore::open_in_memory()?;
        // Settings, timeline and voiceprints come from the data folder; tests get an
        // engine that reads and writes nothing.
        let engine = if cfg!(test) {
            SpeechCraftEngine::new()
        } else {
            SpeechCraftEngine::load()
        };
        let spec_analyzer = SpectrogramAnalyzer::new(48);
        let input_devices = engine.capture_manager.list_input_devices();
        let output_devices = engine.synth.list_output_devices();

        // Flat until the microphone is on: nothing is drawn that was not measured.
        let live = vec![0.0f32; 48];
        // The Cockpit's speech threshold is an RMS level. Files saved before 2026-12-24 hold
        // the removed detector's 0..1 confidence here, so anything outside the RMS range is reset.
        let saved_threshold = engine.settings.vad_threshold;
        let vad_threshold_slider = if (0.005..0.2).contains(&saved_threshold) {
            saved_threshold
        } else {
            0.02
        };
        let router_url = engine.voice_bus.config.router_url.clone();
        let speak_reply = engine.voice_bus.config.speak_reply;
        let locale = match engine.settings.locale_code.as_str() {
            "de" => AppLocale::De,
            "fr" => AppLocale::Fr,
            "es" => AppLocale::Es,
            "ja" => AppLocale::Ja,
            "ko" => AppLocale::Ko,
            "zh" => AppLocale::Zh,
            _ => AppLocale::En,
        };
        let is_dark_theme = engine.settings.dark_theme;
        // Prefer saved device names when they still exist.
        // The saved microphone if it is still there, else the Windows default one.
        let mut selected_device_idx = input_devices.iter().position(|d| d.is_default).unwrap_or(0);
        if let Some(want) = engine.settings.input_device_name.as_deref() {
            for (i, d) in input_devices.iter().enumerate() {
                if d.name == want {
                    selected_device_idx = i;
                    break;
                }
            }
        }
        // A saved speaker that is gone falls back to the Windows default, and says so.
        let selected_output = engine
            .settings
            .output_device_name
            .clone()
            .filter(|want| output_devices.iter().any(|d| &d.name == want));
        speechcraft_dsp::set_preferred_output(selected_output.clone());
        let speech_engine = engine.settings.speech_engine;
        let local_voice = engine.settings.local_voice.clone();
        let offline_voices: Vec<String> = speechcraft_core::speak::local_voices()
            .into_iter()
            .map(|v| v.id)
            .collect();

        let layout = layout::LayoutState::load();
        let default_voice_idx = speechcraft_core::speak::VOICES
            .iter()
            .position(|v| v.name == speechcraft_core::speak::DEFAULT_VOICE)
            .unwrap_or(0);
        let gemini_ready = speechcraft_core::speak::can_speak();

        Ok(Self {
            store,
            engine,
            current_screen: StudioScreen::Dashboard,
            locale,
            is_dark_theme,
            is_authenticated: false,
            auth_username: "mistress".to_string(),
            show_about_dialog: false,
            welcome: welcome::WelcomeState::load(),
            status_msg: format!("SpeechCraft v{APP_VERSION} ready"),
            input_devices,
            selected_device_idx,
            is_capturing_mic: false,
            live_rms: 0.0,
            mic_ring: None,
            last_polled_total: 0,
            vad_engine: VadEngine::new(0.015, vad_threshold_slider),
            vad_threshold_slider,
            audio_source_note: "Microphone off".to_string(),
            output_devices,
            selected_output,
            speech_engine,
            local_voice,
            offline_voices,
            offline_voices_checked: Some(std::time::Instant::now()),
            listener_label: listener_label(&speechcraft_core::health::listener_state()),
            speaker_model_installed: speechcraft_core::speaker_id::installed(),
            router_url,
            speak_reply,
            router_reachable: None,
            router_detail: "Not checked yet - press Probe.".to_string(),
            ui_zoom: layout.ui_zoom,
            zoom_pending: true,
            visualizer_zoom: 1.0,
            spec_analyzer,
            live_spectrum: live,
            live_wave: Vec::new(),
            pitch_val: 0.0,
            rate_val: 1.0,
            warmth_val: 0.65,
            breathiness_val: 0.25,
            gravity_val: 0.55,
            preview_text: "The quick brown fox jumps over the lazy dog.".to_string(),
            manual_voice_command: "fritz gpu status".to_string(),
            dispatch_history: Vec::new(),
            bus_rx: None,
            bus_pending: None,
            viz_mode: VisualizerMode::Spectrum,
            anim_phase: 0.0,
            new_paragraph_text: String::new(),
            timeline_use_gemini_tts: gemini_ready,
            timeline_voice_idx: default_voice_idx,
            timeline_style: "clear, natural studio narration".to_string(),
            timeline_rx: None,
            timeline_edit: None,
            last_export: None,
            prosody_rx: None,
            vp_name: String::new(),
            vp_result: None,
            clone: crate::clone_ui::ClonePanel::default(),
            settings_gemini_key: String::new(),
            settings_fish_key: String::new(),
            gemini_live: live_ui::GeminiLivePanel::default(),
            local_listener: local_ui::LocalListenerPanel::default(),
            skin: SkinState::load("speechcraft"),
            help_state: HelpState::default(),
            show_buttonbar: layout.show_buttonbar,
            show_left_sidebar: layout.show_left_sidebar,
            show_chat_dock: layout.show_chat_dock,
            show_status_bar: layout.show_status_bar,
            llm: llm_ui::LlmSettingsPanel::default(),
            chat: chat_dock::ChatDock::default(),
            dashboard: dashboard_ui::DashboardPanel::default(),
            palette: palette_ui::CommandPalette::default(),
            last_layout: layout,
        })
    }

    /// Saves the current choices to `settings.json` in the data folder.
    pub fn save_settings(&mut self) {
        let s = SpeechCraftSettings {
            input_device_name: self
                .input_devices
                .get(self.selected_device_idx)
                .map(|d| d.name.clone()),
            output_device_name: self.selected_output.clone(),
            vad_threshold: self.vad_threshold_slider,
            router_url: self.router_url.clone(),
            speak_reply: self.speak_reply,
            speech_engine: self.speech_engine,
            local_voice: self.local_voice.clone(),
            locale_code: self.locale.code().to_string(),
            dark_theme: self.is_dark_theme,
        };
        self.engine.apply_settings(s.clone());
        self.status_msg = match speechcraft_core::storage::save_settings(&s) {
            Ok(path) => format!("Settings saved to {}", path.display()),
            Err(e) => format!("Settings not saved: {e}"),
        };
    }

    /// Re-reads the installed offline voices now and then (a download may have finished).
    pub fn poll_offline_voices(&mut self) {
        let due = self
            .offline_voices_checked
            .is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(3));
        if due {
            self.offline_voices = speechcraft_core::speak::local_voices()
                .into_iter()
                .map(|v| v.id)
                .collect();
            self.listener_label = listener_label(&speechcraft_core::health::listener_state());
            self.speaker_model_installed = speechcraft_core::speaker_id::installed();
            self.offline_voices_checked = Some(std::time::Instant::now());
        }
    }

    /// The engine a "Speak" button uses right now.
    #[must_use]
    pub fn effective_engine(&self) -> SpeechEngine {
        speechcraft_core::speak::choose_engine(
            None,
            self.speech_engine,
            self.gemini_live.key_source != "missing",
            !self.offline_voices.is_empty(),
        )
        .unwrap_or(self.speech_engine)
    }

    /// Whether a "Speak" button can work: a Gemini key or an installed offline voice.
    #[must_use]
    pub fn can_speak(&self) -> bool {
        match self.effective_engine() {
            SpeechEngine::Gemini => self.gemini_live.key_source != "missing",
            SpeechEngine::Local => !self.offline_voices.is_empty(),
        }
    }

    /// What speaks, for labels: "Gemini 3.8 Flash TTS" or "offline voice <id>".
    #[must_use]
    pub fn speech_engine_label(&self) -> String {
        match self.effective_engine() {
            SpeechEngine::Gemini => "Gemini 3.8 Flash TTS".to_string(),
            SpeechEngine::Local => {
                let id = self
                    .local_voice
                    .clone()
                    .filter(|v| self.offline_voices.contains(v))
                    .or_else(|| self.offline_voices.first().cloned())
                    .unwrap_or_else(|| "none installed".to_string());
                format!("offline voice {}", id.trim_start_matches("vits-piper-"))
            }
        }
    }

    /// Best-effort TCP probe of the fleet voice-bus router URL.
    pub fn probe_router(&mut self) {
        self.engine.voice_bus.config.router_url = self.router_url.clone();
        let res = self.engine.dispatch(Command::ProbeRouter, &self.store);
        self.router_reachable = res.get("reachable").and_then(|v| v.as_bool());
        self.router_detail = res
            .get("detail")
            .and_then(|v| v.as_str())
            .unwrap_or("no detail")
            .to_string();
        self.status_msg = format!("Router probe: {}", self.router_detail);
    }

    /// Polls the shared live ring buffer (fed by the CPAL stream thread),
    /// updates RMS / confidence / spectrum from REAL mic samples, and feeds
    /// the wake coordinator so VAD + wake-energy actually react to voice.
    pub fn poll_live_audio(&mut self) {
        if !self.is_capturing_mic {
            return;
        }
        let ring_opt = self.mic_ring.clone();
        let Some(ring) = ring_opt else {
            self.audio_source_note = "Microphone lost - stop and start it again".to_string();
            return;
        };
        // Snapshot under lock, then release before DSP work.
        let (snapshot, total) = match ring.lock() {
            Ok(guard) => {
                let total = guard.total_written();
                let recent = guard.read_recent(4096);
                (recent, total)
            }
            Err(_) => return,
        };
        if snapshot.is_empty() {
            self.audio_source_note = "LIVE - waiting for first callback…".to_string();
            return;
        }
        // VAD over the newest 80ms frame for stable metering.
        let frame_len = snapshot.len().min(1280);
        let start = snapshot.len().saturating_sub(frame_len);
        let frame = &snapshot[start..];
        let metrics = self.vad_engine.analyze_frame(frame);
        self.live_rms = metrics.energy_rms;
        let wave_start = snapshot.len().saturating_sub(1024);
        self.live_wave.clear();
        self.live_wave.extend_from_slice(&snapshot[wave_start..]);
        // Spectrum over a wider window for a stable 48-bin display.
        let spectrum = self.spec_analyzer.compute_spectrum(&snapshot);
        if spectrum.len() == self.live_spectrum.len() {
            self.live_spectrum.copy_from_slice(&spectrum);
        } else {
            self.live_spectrum = spectrum;
        }
        self.last_polled_total = total;
        let dev = self
            .input_devices
            .get(self.selected_device_idx)
            .map(|d| d.name.as_str())
            .unwrap_or("mic");
        self.audio_source_note = format!("LIVE MIC - {dev} ({} samples buffered)", total);
    }
}

/// Footer text for the always-on listener from `health::listener_state`, and whether
/// it is a fault. Off is a state, not a fault; a heartbeat that went silent is one.
pub fn listener_label(state: &serde_json::Value) -> (String, bool) {
    match state["state"].as_str().unwrap_or("stopped") {
        "listening" => {
            let wake: Vec<&str> = state["wake"]
                .as_array()
                .map(|a| a.iter().filter_map(|w| w.as_str()).collect())
                .unwrap_or_default();
            let text = if wake.is_empty() {
                "Listener: on".to_string()
            } else {
                format!("Listener: on ({})", wake.join(", "))
            };
            (text, false)
        }
        "stale" => ("Listener: stopped answering".to_string(), true),
        _ => ("Listener: off".to_string(), false),
    }
}

#[cfg(test)]
mod listener_label_tests {
    use super::listener_label;
    use serde_json::json;

    #[test]
    fn the_three_states_read_differently() {
        assert_eq!(
            listener_label(&json!({"state": "listening", "wake": ["hey jarvis"]})),
            ("Listener: on (hey jarvis)".to_string(), false)
        );
        assert_eq!(
            listener_label(&json!({"state": "stale"})),
            ("Listener: stopped answering".to_string(), true)
        );
        assert_eq!(
            listener_label(&json!({"state": "stopped"})),
            ("Listener: off".to_string(), false)
        );
        assert_eq!(listener_label(&json!({})).0, "Listener: off");
    }
}
