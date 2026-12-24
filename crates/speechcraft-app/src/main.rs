//! SpeechCraft Sovereign Desktop Studio GUI.
//!
//! Visual acoustic cockpit, wake word monitor, prosody sculptor,
//! and narration export. The window opens no port; the voice service is `speechcraft-mcp --serve`.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

mod chat_dock;
mod cockpit_ui;
mod dashboard_ui;
mod help_center;
mod layout;
mod live_ui;
mod llm_ui;
mod local_ui;
mod palette_ui;
mod prosody_ui;
mod settings_ui;
mod timeline_ui;
mod vault_ui;

use clap::Parser;
use craft_biz_ui::help::{Dialog as HelpDialog, HelpState};
use craft_biz_ui::skins::{self, SkinId, SkinState};
use databasecraft_store::DatabaseStore;
use eframe::egui::{self, Vec2};
use speechcraft_core::i18n::{self, AppLocale, I18nKey};
use speechcraft_core::{
    Command, SpeechCraftEngine, SpeechCraftSettings, SttProvider, TtsProvider, APP_VERSION,
    CONTROL_PORT,
};
use speechcraft_dsp::{AudioRingBuffer, OutputDeviceInfo, SpectrogramAnalyzer, VadEngine};
use std::sync::{Arc, Mutex};

#[derive(Parser, Debug)]
#[command(name = "speechcraft", about = "SpeechCraft Local-First Acoustic Studio", version = APP_VERSION)]
struct Args {
    #[arg(long, default_value_t = CONTROL_PORT)]
    control: u16,

    #[arg(long)]
    smoke: bool,

    /// Open on this screen: dashboard, live, listener, cockpit, prosody, timeline,
    /// vault, llm, settings or help.
    #[arg(long)]
    screen: Option<String>,
}

/// The screen a `--screen` name stands for.
fn screen_from_name(name: &str) -> Option<StudioScreen> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "dashboard" => StudioScreen::Dashboard,
        "live" => StudioScreen::GeminiLive,
        "listener" => StudioScreen::LocalListener,
        "cockpit" => StudioScreen::Cockpit,
        "prosody" => StudioScreen::ProsodySculptor,
        "timeline" => StudioScreen::SpokenTimeline,
        "vault" => StudioScreen::VoiceBusVault,
        "llm" => StudioScreen::LlmAi,
        "settings" => StudioScreen::Settings,
        "help" => StudioScreen::Help,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioScreen {
    Dashboard,
    GeminiLive,
    LocalListener,
    Cockpit,
    ProsodySculptor,
    SpokenTimeline,
    VoiceBusVault,
    LlmAi,
    Settings,
    Help,
}

pub struct SpeechCraftApp {
    pub store: DatabaseStore,
    pub engine: SpeechCraftEngine,
    pub current_screen: StudioScreen,
    pub locale: AppLocale,
    pub is_dark_theme: bool,
    pub is_authenticated: bool,
    pub auth_username: String,
    pub show_about_dialog: bool,
    pub status_msg: String,

    // Hardware Audio Input & Continuous Listener (LIVE path)
    pub input_devices: Vec<speechcraft_dsp::InputDeviceInfo>,
    pub selected_device_idx: usize,
    pub is_capturing_mic: bool,
    pub live_rms: f32,
    pub live_confidence: f32,
    pub sensitivity_slider: f32,
    /// Shared live ring buffer fed by the CPAL input stream callback.
    /// `None` when the mic is stopped. The same Arc is handed to
    /// `AudioCaptureManager::start_capture`, so polled data IS the mic.
    pub mic_ring: Option<Arc<Mutex<AudioRingBuffer>>>,
    pub last_polled_total: usize,
    pub vad_engine: VadEngine,
    pub vad_threshold_slider: f32,
    pub audio_source_note: String,

    // Hardware Audio Output (speakers)
    pub output_devices: Vec<OutputDeviceInfo>,
    pub selected_output_idx: usize,

    // Voice-bus router + AI provider state (honest live/fallback)
    pub router_url: String,
    pub speak_reply: bool,
    pub router_reachable: Option<bool>,
    pub router_detail: String,
    pub stt_provider: SttProvider,
    pub tts_provider: TtsProvider,

    // Zoom & Scaling
    pub ui_zoom: f32,
    pub visualizer_zoom: f32,

    // Audio Visualization: live spectrum driven by mic when capturing,
    // idle animation only when the mic is stopped (labelled as such).
    pub spec_analyzer: SpectrogramAnalyzer,
    pub live_spectrum: Vec<f32>,
    /// The newest 1024 microphone samples (64 ms), for the waveform display.
    pub live_wave: Vec<f32>,

    // Prosody Sliders
    pub pitch_val: f32,
    pub rate_val: f32,
    pub warmth_val: f32,
    pub breathiness_val: f32,
    pub gravity_val: f32,
    pub preview_text: String,

    // Voice Command Input
    pub manual_voice_command: String,
    pub dispatch_history: Vec<(String, String, String)>, // (receiver, transcript, reply)
    /// A voice-bus call in flight (it runs on its own thread) and what was sent.
    bus_rx: Option<std::sync::mpsc::Receiver<speechcraft_core::voice_bus::VoiceBusRouteResult>>,
    bus_pending: Option<String>,

    // Visualizer animation
    pub viz_mode: VisualizerMode,
    pub anim_phase: f32,

    // Timeline editor
    pub new_paragraph_text: String,
    pub timeline_use_gemini_tts: bool,
    pub timeline_voice_idx: usize,
    pub timeline_style: String,
    timeline_rx: Option<std::sync::mpsc::Receiver<timeline_ui::TimelineMsg>>,
    /// Paragraph being edited: (position, text).
    timeline_edit: Option<(usize, String)>,
    pub last_export: Option<std::path::PathBuf>,
    prosody_rx: Option<std::sync::mpsc::Receiver<String>>,

    // Voiceprint vault
    pub vp_name: String,
    pub vp_result: Option<String>,

    // Settings Gemini key input (never persisted to JSON; stored in Windows Credential Manager)
    pub settings_gemini_key: String,
    pub settings_fish_key: String,

    // Gemini 4 Live desktop tab
    pub gemini_live: live_ui::GeminiLivePanel,

    // Local sherpa-onnx listener tab
    pub local_listener: local_ui::LocalListenerPanel,

    // Craft App Shell: standard craft-biz-ui skinning (Baroque Gold + 11 skins),
    // switchable bars, LLM settings, right chat dock, and Craft Help Center
    pub skin: SkinState,
    pub help_state: HelpState,
    pub show_buttonbar: bool,
    pub show_left_sidebar: bool,
    pub show_chat_dock: bool,
    pub show_status_bar: bool,
    pub llm: llm_ui::LlmSettingsPanel,
    pub chat: chat_dock::ChatDock,
    pub dashboard: dashboard_ui::DashboardPanel,
    pub palette: palette_ui::CommandPalette,
    last_layout: layout::LayoutState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualizerMode {
    Spectrum,
    Oscilloscope,
    VuMeter,
}

/// Built-in prosody presets: (name, pitch, rate, warmth, breathiness, gravity).
pub const PROSODY_PRESETS: [(&str, f32, f32, f32, f32, f32); 5] = [
    ("Sovereign Mistress", 1.0, 1.0, 0.75, 0.30, 0.65),
    ("Fritz Core", -2.0, 1.1, 0.45, 0.15, 0.85),
    ("Audiobook Narrator", 0.0, 0.95, 0.80, 0.20, 0.50),
    ("Intimate Whisper", 0.5, 0.90, 0.30, 0.85, 0.20),
    ("Tactical Alarm", 3.0, 1.30, 0.20, 0.10, 0.90),
];

/// Quick fleet commands for the palette.
pub const QUICK_COMMANDS: [&str; 5] = [
    "fritz gpu status",
    "robotcraft patrol 360",
    "codercraft inspect cargo",
    "calibre search Sovereign AI",
    "plexy play ambient",
];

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
        let sensitivity_slider = engine.wake_coordinator.config.sensitivity;
        // The Cockpit's speech threshold is an RMS level. The saved value used to be the
        // legacy detector's 0..1 confidence, so anything outside the RMS range is reset.
        let saved_threshold = engine.wake_coordinator.config.vad_threshold;
        let vad_threshold_slider = if (0.005..0.2).contains(&saved_threshold) {
            saved_threshold
        } else {
            0.02
        };
        let router_url = engine.voice_bus.config.router_url.clone();
        let speak_reply = engine.voice_bus.config.speak_reply;
        let stt_provider = engine.stt_provider;
        let tts_provider = engine.tts_provider;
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
        let mut selected_output_idx = 0;
        if let Some(want) = engine.settings.output_device_name.as_deref() {
            for (i, d) in output_devices.iter().enumerate() {
                if d.name == want {
                    selected_output_idx = i;
                    break;
                }
            }
        }

        let layout = layout::LayoutState::load();
        let default_voice_idx = speechcraft_core::speak::VOICES
            .iter()
            .position(|v| v.name == speechcraft_core::speak::DEFAULT_VOICE)
            .unwrap_or(0);
        let gemini_ready = speechcraft_core::speak::key_source() != "missing";

        Ok(Self {
            store,
            engine,
            current_screen: StudioScreen::Dashboard,
            locale,
            is_dark_theme,
            is_authenticated: false,
            auth_username: "mistress".to_string(),
            show_about_dialog: false,
            status_msg: format!("SpeechCraft v{APP_VERSION} ready"),
            input_devices,
            selected_device_idx,
            is_capturing_mic: false,
            live_rms: 0.0,
            live_confidence: 0.0,
            sensitivity_slider,
            mic_ring: None,
            last_polled_total: 0,
            vad_engine: VadEngine::new(0.015, vad_threshold_slider),
            vad_threshold_slider,
            audio_source_note: "Microphone off".to_string(),
            output_devices,
            selected_output_idx,
            router_url,
            speak_reply,
            router_reachable: None,
            router_detail: "Not checked yet - press Probe.".to_string(),
            stt_provider,
            tts_provider,
            ui_zoom: layout.ui_zoom,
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
            output_device_name: self
                .output_devices
                .get(self.selected_output_idx)
                .map(|d| d.name.clone()),
            keyword: self
                .engine
                .wake_coordinator
                .config
                .keyword
                .as_str()
                .to_string(),
            sensitivity: self.sensitivity_slider,
            vad_threshold: self.vad_threshold_slider,
            wake_greeting: self.engine.wake_coordinator.config.wake_greeting.clone(),
            sleep_keyword: self.engine.wake_coordinator.config.sleep_keyword.clone(),
            listen_command_seconds: self.engine.wake_coordinator.config.listen_command_seconds,
            router_url: self.router_url.clone(),
            speak_reply: self.speak_reply,
            stt_provider: self.stt_provider,
            tts_provider: self.tts_provider,
            locale_code: self.locale.code().to_string(),
            dark_theme: self.is_dark_theme,
        };
        self.engine.apply_settings(s.clone());
        self.status_msg = match speechcraft_core::storage::save_settings(&s) {
            Ok(path) => format!("Settings saved to {}", path.display()),
            Err(e) => format!("Settings not saved: {e}"),
        };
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
        // Feed the delta since last poll into the wake coordinator so
        // keyword-energy + command-window state follow the real mic.
        if total > self.last_polled_total {
            let new_count = (total - self.last_polled_total).min(snapshot.len());
            let delta_start = snapshot.len().saturating_sub(new_count);
            let delta = &snapshot[delta_start..];
            if !delta.is_empty() {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                if let Some(event) = self.engine.wake_coordinator.ingest_samples(delta, now_ms) {
                    self.status_msg = format!("Live mic event: {event}");
                }
            }
            self.last_polled_total = total;
        }
        self.live_confidence = self.engine.wake_coordinator.last_keyword_confidence;
        // Keep engine VAD energy floor in sync with the slider.
        self.engine.wake_coordinator.vad.energy_threshold =
            self.vad_threshold_slider.clamp(0.001, 1.0);
        self.engine.wake_coordinator.config.sensitivity = self.sensitivity_slider;
        let dev = self
            .input_devices
            .get(self.selected_device_idx)
            .map(|d| d.name.as_str())
            .unwrap_or("mic");
        self.audio_source_note = format!("LIVE MIC - {dev} ({} samples buffered)", total);
    }
}

impl eframe::App for SpeechCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Standard Craft Skinning via craft-biz-ui (Baroque Velvet & Gold + 11 skins)
        self.skin.apply_to_ctx(ui.ctx());
        let palette = self.skin.palette();
        self.is_dark_theme = !palette.is_light;

        // Persist layout (bars + zoom) whenever it changes.
        let now_layout = layout::LayoutState {
            show_buttonbar: self.show_buttonbar,
            show_left_sidebar: self.show_left_sidebar,
            show_chat_dock: self.show_chat_dock,
            show_status_bar: self.show_status_bar,
            ui_zoom: self.ui_zoom,
        };
        if now_layout != self.last_layout {
            now_layout.save();
            self.last_layout = now_layout;
        }

        // Craft keyboard shortcuts (Ctrl+K/Ctrl+Shift+P palette, Ctrl+, prefs, Ctrl+B buttonbar, Ctrl+Shift+B sidebar, Ctrl+J chat dock, F1 shortcuts)
        let (toggle_bar, toggle_side, toggle_chat, open_shortcuts, open_palette, open_prefs) = ui
            .input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                (
                    ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::B),
                    ctrl && i.modifiers.shift && i.key_pressed(egui::Key::B),
                    ctrl && i.key_pressed(egui::Key::J),
                    i.key_pressed(egui::Key::F1),
                    (ctrl && i.key_pressed(egui::Key::K))
                        || (ctrl && i.modifiers.shift && i.key_pressed(egui::Key::P)),
                    ctrl && i.key_pressed(egui::Key::Comma),
                )
            });
        if toggle_bar {
            self.show_buttonbar = !self.show_buttonbar;
        }
        if toggle_side {
            self.show_left_sidebar = !self.show_left_sidebar;
        }
        if toggle_chat {
            self.show_chat_dock = !self.show_chat_dock;
        }
        if open_shortcuts {
            self.help_state.open(HelpDialog::Shortcuts);
        }
        if open_palette {
            self.palette.show_open();
        }
        if open_prefs {
            self.current_screen = StudioScreen::Settings;
        }

        // Ctrl + mouse wheel zooms the whole interface. With Ctrl held egui reports the
        // wheel as `zoom_delta` (the scroll delta is zero then), so that is what is read.
        let zoom_delta = ui.input(|i| i.zoom_delta());
        if (zoom_delta - 1.0).abs() > 0.001 {
            self.ui_zoom = (self.ui_zoom * zoom_delta).clamp(0.75, 2.25);
            ui.ctx().set_zoom_factor(self.ui_zoom);
        }

        // Background work that must not wait for its panel to be open.
        self.poll_bus();
        self.poll_timers(ui.ctx());

        let cyan = palette.accent_a;
        let gold = palette.accent_b;
        let loc = self.locale;

        let nav_items = [
            (StudioScreen::Dashboard, "Dashboard"),
            (StudioScreen::GeminiLive, "Gemini 4 Live"),
            (StudioScreen::LocalListener, "Local Listener"),
            (StudioScreen::Cockpit, "Audio Cockpit"),
            (
                StudioScreen::ProsodySculptor,
                i18n::t(I18nKey::ProsodySculptor, loc),
            ),
            (
                StudioScreen::SpokenTimeline,
                i18n::t(I18nKey::SpokenTimeline, loc),
            ),
            (
                StudioScreen::VoiceBusVault,
                i18n::t(I18nKey::VoiceprintVault, loc),
            ),
            (StudioScreen::LlmAi, "LLM & AI"),
            (StudioScreen::Settings, "Settings"),
            (StudioScreen::Help, "Help"),
        ];

        // 1. TOP MENU BAR (Craft Menu Bar Standard with switch_on_hover)
        egui::Panel::top("desktop_menu_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut menu_titles: Vec<egui::Response> = Vec::with_capacity(7);
                let r = ui.menu_button(i18n::t(I18nKey::File, loc), |ui| {
                    if ui
                        .button(i18n::t(I18nKey::ExportBroadcastMaster, loc))
                        .clicked()
                    {
                        self.current_screen = StudioScreen::SpokenTimeline;
                        self.start_timeline_export();
                        ui.close();
                    }
                    if ui.button("Save Settings").clicked() {
                        self.save_settings();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("Edit", |ui| {
                    if ui.button("Command Palette... (Ctrl+K)").clicked() {
                        self.palette.show_open();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Preferences & Skins... (Ctrl+,)").clicked() {
                        self.current_screen = StudioScreen::Settings;
                        ui.close();
                    }
                    if ui.button("LLM & AI Settings...").clicked() {
                        self.current_screen = StudioScreen::LlmAi;
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("View", |ui| {
                    if ui
                        .checkbox(&mut self.show_buttonbar, "Show Buttonbar (Ctrl+B)")
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(
                            &mut self.show_left_sidebar,
                            "Show Left Sidebar (Ctrl+Shift+B)",
                        )
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut self.show_chat_dock, "Show Right Chat Dock (Ctrl+J)")
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut self.show_status_bar, "Show Status Bar")
                        .clicked()
                    {
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button("Interface Skin", |ui| {
                        for id in SkinId::ALL {
                            if ui
                                .selectable_label(self.skin.skin == id, id.label())
                                .clicked()
                            {
                                self.skin.select(id);
                                self.status_msg = format!("Skin switched to {}", id.label());
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Zoom In").clicked() {
                        self.ui_zoom = (self.ui_zoom + 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                        ui.close();
                    }
                    if ui.button("Zoom Out").clicked() {
                        self.ui_zoom = (self.ui_zoom - 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                        ui.close();
                    }
                    if ui.button("Reset Zoom (100%)").clicked() {
                        self.ui_zoom = 1.0;
                        ui.ctx().set_zoom_factor(1.0);
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::Studio, loc), |ui| {
                    for (screen, label) in nav_items {
                        if ui
                            .selectable_label(self.current_screen == screen, label)
                            .clicked()
                        {
                            self.current_screen = screen;
                            ui.close();
                        }
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::VoiceBus, loc), |ui| {
                    let listening = self.local_listener.is_listening();
                    if ui
                        .add_enabled(
                            !listening,
                            egui::Button::new(i18n::t(I18nKey::StartListening, loc)),
                        )
                        .clicked()
                    {
                        self.current_screen = StudioScreen::LocalListener;
                        self.local_listener
                            .start_from_menu(&self.input_devices, &mut self.status_msg);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            listening,
                            egui::Button::new(i18n::t(I18nKey::StopListening, loc)),
                        )
                        .clicked()
                    {
                        self.local_listener.stop_from_menu(&mut self.status_msg);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Send a typed command...").clicked() {
                        self.current_screen = StudioScreen::Cockpit;
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("Window", |ui| {
                    if ui.button("Reset Panel Layout").clicked() {
                        self.show_buttonbar = true;
                        self.show_left_sidebar = true;
                        self.show_chat_dock = true;
                        self.show_status_bar = true;
                        ui.close();
                    }
                    ui.separator();
                    let _ = ui.checkbox(&mut self.show_buttonbar, "Buttonbar");
                    let _ = ui.checkbox(&mut self.show_left_sidebar, "Left Sidebar");
                    let _ = ui.checkbox(&mut self.show_chat_dock, "Right Chat Dock");
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::Help, loc), |ui| {
                    let mut open_inline = false;
                    let mut open_pal = false;
                    help_center::render_help_menu(
                        ui,
                        &mut self.help_state,
                        &mut open_inline,
                        &mut open_pal,
                    );
                    if open_inline {
                        self.current_screen = StudioScreen::Help;
                    }
                    if open_pal {
                        self.palette.show_open();
                    }
                });
                menu_titles.push(r.response);

                // Craft Menu Bar Standard sec.3.1: switch_on_hover across top menus
                let ctx = ui.ctx();
                let is_open = |t: &egui::Response| {
                    egui::Popup::is_id_open(ctx, egui::Popup::default_response_id(t))
                };
                if menu_titles.iter().any(is_open) {
                    if let Some(hovered) = menu_titles
                        .iter()
                        .find(|t| t.hovered() && !t.clicked() && !is_open(t))
                    {
                        egui::Popup::open_id(ctx, egui::Popup::default_response_id(hovered));
                    }
                }

                // Right quick toggles: Locale, Standard Craft Skin Controls (with Baroque Gold + Sun/Moon), Bars, Port
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur_loc = self.locale;
                    let loc_label = format!("{} {}", cur_loc.flag(), cur_loc.code().to_uppercase());
                    egui::ComboBox::from_id_salt("topbar_locale_selector")
                        .selected_text(loc_label)
                        .show_ui(ui, |ui| {
                            for loc_item in AppLocale::all() {
                                let text =
                                    format!("{} {}", loc_item.flag(), loc_item.display_name());
                                let _ = ui.selectable_value(&mut self.locale, *loc_item, text);
                            }
                        });

                    skins::skin_toolbar_controls(ui, &mut self.skin);

                    if ui
                        .selectable_label(self.show_chat_dock, "Chat")
                        .on_hover_text("Toggle Right Chat Dock (Ctrl+J)")
                        .clicked()
                    {
                        self.show_chat_dock = !self.show_chat_dock;
                    }
                    if ui
                        .selectable_label(self.show_left_sidebar, "Sidebar")
                        .on_hover_text("Toggle Left Sidebar (Ctrl+Shift+B)")
                        .clicked()
                    {
                        self.show_left_sidebar = !self.show_left_sidebar;
                    }
                    if ui
                        .selectable_label(self.show_buttonbar, "Bar")
                        .on_hover_text("Toggle Buttonbar (Ctrl+B)")
                        .clicked()
                    {
                        self.show_buttonbar = !self.show_buttonbar;
                    }
                });
            });
        });

        // 2. SWITCHABLE BUTTONBAR (Ctrl+B)
        if self.show_buttonbar {
            egui::Panel::top("sub_bar").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(egui::RichText::new("SPEECHCRAFT").color(cyan).size(15.5));
                    ui.separator();

                    for (screen, label) in nav_items {
                        if ui
                            .selectable_label(self.current_screen == screen, label)
                            .clicked()
                        {
                            self.current_screen = screen;
                        }
                    }

                    ui.separator();
                    let zoom_pct = (self.ui_zoom * 100.0).round() as i32;
                    if ui.small_button("-").on_hover_text("Zoom Out").clicked() {
                        self.ui_zoom = (self.ui_zoom - 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                    }
                    if ui
                        .small_button(format!("{zoom_pct}%"))
                        .on_hover_text("Reset Zoom to 100%")
                        .clicked()
                    {
                        self.ui_zoom = 1.0;
                        ui.ctx().set_zoom_factor(1.0);
                    }
                    if ui.small_button("+").on_hover_text("Zoom In").clicked() {
                        self.ui_zoom = (self.ui_zoom + 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (wake_lbl, wake_col) = if self.local_listener.is_listening() {
                            ("LISTENING", palette.accent_ok)
                        } else if self.is_capturing_mic {
                            ("MIC ON", palette.accent_b)
                        } else {
                            ("MIC OFF", palette.text_secondary)
                        };
                        ui.strong(egui::RichText::new(wake_lbl).color(wake_col).size(12.0));
                        skins::status_led(ui, wake_col);
                    });
                });
            });
        }

        // 3. STATUS FOOTER
        if self.show_status_bar {
            egui::Panel::bottom("status_footer").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status_msg)
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "v{APP_VERSION}  |  Skin: {}",
                                self.skin.skin.label()
                            ))
                            .monospace()
                            .size(11.0)
                            .color(palette.text_secondary),
                        );
                    });
                });
            });
        }

        // 4. SWITCHABLE LEFT SIDEBAR (Ctrl+Shift+B)
        if self.show_left_sidebar {
            egui::Panel::left("left_sidebar")
                .default_size(196.0)
                .min_size(150.0)
                .max_size(280.0)
                .resizable(true)
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.strong(egui::RichText::new("NAVIGATION").color(cyan).size(12.0));
                    ui.separator();
                    for (screen, label) in nav_items {
                        let active = self.current_screen == screen;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .color(if active {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                })
                                .strong(),
                        )
                        .min_size(Vec2::new(ui.available_width(), 28.0))
                        .selected(active);
                        if ui.add(btn).clicked() {
                            self.current_screen = screen;
                        }
                    }

                    ui.add_space(12.0);
                    ui.separator();
                    ui.strong(
                        egui::RichText::new("STUDIO TELEMETRY")
                            .color(gold)
                            .size(11.5),
                    );
                    ui.label(
                        egui::RichText::new(format!("Mic inputs: {}", self.input_devices.len()))
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.label(
                        egui::RichText::new(format!("Gemini Key: {}", self.gemini_live.key_source))
                            .size(12.0)
                            .color(if self.gemini_live.key_source == "missing" {
                                palette.accent_warn
                            } else {
                                palette.accent_ok
                            }),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "LLM: {} / {}",
                            self.llm.config.provider,
                            if self.llm.config.model.is_empty() {
                                "<unset>"
                            } else {
                                &self.llm.config.model
                            }
                        ))
                        .size(11.5)
                        .color(palette.text_secondary),
                    );
                });
        }

        // 5. SWITCHABLE RIGHT ENHANCED CHAT DOCK (Ctrl+J)
        if self.show_chat_dock {
            let live_summary = format!(
                "Screen: {:?}\nMic capturing: {}\nInput devices: {}\nGemini key source: {}\nGemini Live state: {}\nLLM: {} / {}\nTimeline items: {}\nStatus: {}",
                self.current_screen,
                self.is_capturing_mic,
                self.input_devices.len(),
                self.gemini_live.key_source,
                self.gemini_live.live_state,
                self.llm.config.provider,
                self.llm.config.model,
                self.engine.timeline.len(),
                self.status_msg
            );
            self.chat
                .render_panel(ui, &palette, &self.llm, &live_summary);
            if self.chat.open_llm_settings {
                self.chat.open_llm_settings = false;
                self.current_screen = StudioScreen::LlmAi;
            }
        }

        // 6. CENTRAL STUDIO CANVAS (with standard craft-biz-ui backdrop: Baroque Damask, Sparkle, Starfield, etc.)
        egui::CentralPanel::default().show(ui, |ui| {
            let time_sec = ui.input(|i| i.time) as f32;
            skins::paint_backdrop(
                ui,
                &palette,
                self.skin.backdrop,
                time_sec,
                self.live_rms,
                self.skin.backdrop_intensity,
            );
            if self.skin.animate_backdrop && self.skin.backdrop.animated() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            match self.current_screen {
                StudioScreen::Dashboard => {
                    let default_mic = self
                        .input_devices
                        .iter()
                        .find(|d| d.is_default)
                        .or_else(|| self.input_devices.first())
                        .map(|d| d.name.as_str())
                        .unwrap_or("No microphone");
                    let snap = dashboard_ui::DashboardSnapshot {
                        gemini_key_source: self.gemini_live.key_source,
                        gemini_live_state: &self.gemini_live.live_state,
                        local_models: &self.local_listener.inventory,
                        models_downloading: self.local_listener.is_downloading(),
                        mic_count: self.input_devices.len(),
                        default_mic,
                        llm_provider: &self.llm.config.provider,
                        llm_model: &self.llm.config.model,
                        timeline_count: self.engine.timeline.len(),
                        router_reachable: self.router_reachable,
                    };
                    match self.dashboard.render(ui, &palette, &snap) {
                        Some(dashboard_ui::DashboardAction::Navigate(target)) => {
                            self.current_screen = target;
                        }
                        Some(dashboard_ui::DashboardAction::InstallLocalModels {
                            include_sense_voice,
                        }) => {
                            self.local_listener
                                .start_model_download(include_sense_voice, &mut self.status_msg);
                        }
                        Some(dashboard_ui::DashboardAction::RefreshGeminiKey) => {
                            self.gemini_live.key_source = speechcraft_core::speak::key_source();
                            self.status_msg =
                                format!("Gemini API key source: {}", self.gemini_live.key_source);
                        }
                        Some(dashboard_ui::DashboardAction::ProbeRouter) => self.probe_router(),
                        Some(dashboard_ui::DashboardAction::OpenDoc(path)) => {
                            help_center::show_inline_doc(path);
                            self.current_screen = StudioScreen::Help;
                        }
                        None => {}
                    }
                }
                StudioScreen::Cockpit => {
                    egui::ScrollArea::vertical()
                        .id_salt("cockpit_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_cockpit(ui));
                }
                StudioScreen::GeminiLive => {
                    self.gemini_live
                        .render(ui, &palette, &self.input_devices, &mut self.status_msg)
                }
                StudioScreen::LocalListener => self.local_listener.render(
                    ui,
                    &palette,
                    &self.input_devices,
                    &mut self.status_msg,
                ),
                StudioScreen::ProsodySculptor => {
                    egui::ScrollArea::vertical()
                        .id_salt("prosody_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_prosody_sculptor(ui));
                }
                StudioScreen::SpokenTimeline => self.render_spoken_timeline(ui),
                StudioScreen::VoiceBusVault => {
                    egui::ScrollArea::vertical()
                        .id_salt("vault_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_voice_bus_vault(ui));
                }
                StudioScreen::LlmAi => self.llm.render(ui, &palette, &mut self.status_msg),
                StudioScreen::Settings => {
                    egui::ScrollArea::vertical()
                        .id_salt("settings_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_settings(ui));
                }
                StudioScreen::Help => {
                    help_center::render_inline_page(ui, &mut self.help_state, &palette);
                }
            }
        });

        // 7. COMMAND PALETTE (Ctrl+K) + MODAL CRAFT HELP DIALOGS
        if let Some(cmd) = self.palette.render(ui.ctx(), &palette) {
            match cmd {
                palette_ui::PaletteCommand::Goto(s) => self.current_screen = s,
                palette_ui::PaletteCommand::ToggleButtonbar => {
                    self.show_buttonbar = !self.show_buttonbar;
                }
                palette_ui::PaletteCommand::ToggleSidebar => {
                    self.show_left_sidebar = !self.show_left_sidebar;
                }
                palette_ui::PaletteCommand::ToggleChatDock => {
                    self.show_chat_dock = !self.show_chat_dock;
                }
                palette_ui::PaletteCommand::ToggleStatusBar => {
                    self.show_status_bar = !self.show_status_bar;
                }
                palette_ui::PaletteCommand::ResetLayout => {
                    self.show_buttonbar = true;
                    self.show_left_sidebar = true;
                    self.show_chat_dock = true;
                    self.show_status_bar = true;
                }
                palette_ui::PaletteCommand::ResetZoom => {
                    self.ui_zoom = 1.0;
                    ui.ctx().set_zoom_factor(1.0);
                }
                palette_ui::PaletteCommand::SelectSkin(id) => {
                    self.skin.select(id);
                    self.status_msg = format!("Skin switched to {}", id.label());
                }
                palette_ui::PaletteCommand::ToggleDaylight => {
                    self.skin.toggle_daylight();
                    self.status_msg = format!("Skin switched to {}", self.skin.skin.label());
                }
                palette_ui::PaletteCommand::OpenHelpDialog(d) => self.help_state.open(d),
                palette_ui::PaletteCommand::OpenHelpTab(t) => self.help_state.open_tab(t),
                palette_ui::PaletteCommand::SaveSettings => self.save_settings(),
            }
        }

        help_center::show_dialogs(
            ui.ctx(),
            &mut self.help_state,
            self.locale == AppLocale::De,
            self.is_dark_theme,
            self.ui_zoom,
        );
    }
}

fn main() -> eframe::Result<()> {
    let args = Args::parse();
    if args.smoke {
        let store = match DatabaseStore::open_in_memory() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("smoke: cannot open store: {e}");
                std::process::exit(1);
            }
        };
        let mut engine = SpeechCraftEngine::new();
        let status = engine.dispatch(Command::Status, &store);
        let mut ok = status
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        // A Help Center with an empty tab is a broken build, so the smoke test says so.
        let missing = help_center::missing_help_sections();
        if !missing.is_empty() {
            eprintln!("speechcraft smoke: HELP.md lacks the sections {missing:?}");
            ok = false;
        }
        if help_center::doc_stack()
            .iter()
            .any(|d| d.body.trim().is_empty())
        {
            eprintln!("speechcraft smoke: an embedded document is empty");
            ok = false;
        }
        if ok {
            println!("speechcraft smoke: OK (control port {})", args.control);
            std::process::exit(0);
        } else {
            eprintln!("speechcraft smoke: failed");
            std::process::exit(1);
        }
    }

    let start_screen = match args.screen.as_deref() {
        None => None,
        Some(name) => match screen_from_name(name) {
            Some(s) => Some(s),
            None => {
                eprintln!("speechcraft: unknown screen '{name}' (see --help)");
                std::process::exit(2);
            }
        },
    };

    let mut app = match SpeechCraftApp::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("speechcraft: cannot initialize app: {e}");
            std::process::exit(1);
        }
    };

    if let Some(s) = start_screen {
        app.current_screen = s;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("SpeechCraft v{APP_VERSION} Sovereign Studio"))
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([1024.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SpeechCraft",
        options,
        Box::new(|cc| {
            craft_biz_ui::theme::install_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_zoom_factor(app.ui_zoom);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn test_speechcraft_app_init() {
        let mut app = SpeechCraftApp::new().unwrap();
        assert_eq!(app.current_screen, StudioScreen::Dashboard);
        assert_eq!(app.locale, AppLocale::En);
        assert_eq!(app.ui_zoom, 1.0);
        assert_eq!(app.visualizer_zoom, 1.0);
        assert!(!app.live_spectrum.is_empty());
        assert!(!app.is_capturing_mic);
        assert!(app.mic_ring.is_none());

        // Test i18n switching
        app.locale = AppLocale::De;
        assert_eq!(app.locale.code(), "de");
        app.locale = AppLocale::Ja;
        assert_eq!(app.locale.code(), "ja");

        // Test zoom adjustment
        app.ui_zoom = 1.25;
        assert_eq!(app.ui_zoom, 1.25);

        // Test switchable bars + standard craft-biz-ui skinning (including Baroque Gold)
        assert!(app.show_buttonbar && app.show_left_sidebar && app.show_chat_dock);
        app.show_buttonbar = false;
        app.show_left_sidebar = false;
        app.show_chat_dock = false;
        assert!(!app.show_buttonbar && !app.show_left_sidebar && !app.show_chat_dock);
        app.skin.app.clear();
        app.skin.select(SkinId::BaroqueGold);
        assert_eq!(app.skin.skin, SkinId::BaroqueGold);
        assert_eq!(SkinId::ALL.len(), 11);
        assert!(!help_center::HELP_MD.is_empty());
        assert!(!help_center::WORKFLOW_SKILL_MD.is_empty());
        assert!(palette_ui::all_entries().len() >= 25);
    }

    #[test]
    fn tofu_glyph_guard_on_craft_ui_modules() {
        let sources: [(&str, &str); 14] = [
            ("cockpit_ui.rs", include_str!("cockpit_ui.rs")),
            ("timeline_ui.rs", include_str!("timeline_ui.rs")),
            ("prosody_ui.rs", include_str!("prosody_ui.rs")),
            ("vault_ui.rs", include_str!("vault_ui.rs")),
            ("settings_ui.rs", include_str!("settings_ui.rs")),
            ("main.rs", include_str!("main.rs")),
            ("layout.rs", include_str!("layout.rs")),
            ("dashboard_ui.rs", include_str!("dashboard_ui.rs")),
            ("live_ui.rs", include_str!("live_ui.rs")),
            ("local_ui.rs", include_str!("local_ui.rs")),
            ("llm_ui.rs", include_str!("llm_ui.rs")),
            ("chat_dock.rs", include_str!("chat_dock.rs")),
            ("help_center.rs", include_str!("help_center.rs")),
            ("palette_ui.rs", include_str!("palette_ui.rs")),
        ];
        for (name, src) in sources {
            for (line_no, line) in src.lines().enumerate() {
                for ch in line.chars() {
                    let ok = ch.is_ascii()
                        || matches!(ch, '\u{00B0}' | '\u{00D7}' | '\u{00B7}' | '\u{2026}');
                    assert!(
                        ok,
                        "Tofu glyph U+{:04X} ('{}') found in {}:{}",
                        ch as u32,
                        ch,
                        name,
                        line_no + 1
                    );
                }
            }
        }
    }
}
