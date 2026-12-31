//! SpeechCraft Sovereign Desktop Studio GUI.
//!
//! Visual acoustic cockpit, wake word monitor, prosody sculptor,
//! and narration export. The window opens no port; the voice service is `speechcraft-mcp --serve`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

mod app_state;
mod chat_dock;
mod clone_ui;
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
mod shell_ui;
mod timeline_ui;
mod vault_ui;
mod welcome;

use clap::Parser;
use craft_biz_ui::help::{Dialog as HelpDialog, HelpState};
use craft_biz_ui::skins::{self, SkinId, SkinState};
use databasecraft_store::DatabaseStore;
use eframe::egui::{self, Vec2};
use speechcraft_core::i18n::{self, AppLocale, I18nKey};
use speechcraft_core::{
    Command, SpeechCraftEngine, SpeechCraftSettings, SpeechEngine, APP_VERSION, CONTROL_PORT,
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
    /// vault, llm, settings or help; or `welcome` for the welcome screen. Any other
    /// screen name skips the welcome screen.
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
    /// The welcome screen (open on start unless turned off; Help menu reopens it).
    pub welcome: welcome::WelcomeState,
    pub status_msg: String,

    // Hardware Audio Input & Continuous Listener (LIVE path)
    pub input_devices: Vec<speechcraft_dsp::InputDeviceInfo>,
    pub selected_device_idx: usize,
    pub is_capturing_mic: bool,
    pub live_rms: f32,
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
    /// The speaker sound is played on; `None` is the Windows default output.
    pub selected_output: Option<String>,
    /// The engine that speaks when a screen does not choose one.
    pub speech_engine: SpeechEngine,
    /// The offline voice used by default; `None` is the first English one installed.
    pub local_voice: Option<String>,
    /// Ids of the installed offline voices, re-read every few seconds.
    pub offline_voices: Vec<String>,
    pub offline_voices_checked: Option<std::time::Instant>,
    /// The always-on listener as its heartbeat file reports it (text, is a fault),
    /// re-read with the offline voices. It may run in another process.
    pub listener_label: (String, bool),
    /// Whether voices can be enrolled and compared; refreshed with the offline voices.
    pub speaker_model_installed: bool,

    // Voice-bus router + AI provider state (honest live/fallback)
    pub router_url: String,
    pub speak_reply: bool,
    pub router_reachable: Option<bool>,
    pub router_detail: String,

    // Zoom & Scaling
    pub ui_zoom: f32,
    /// The saved zoom is applied once the window has a size. Set earlier, egui scales its
    /// 10000 point placeholder and the first frame is laid out far too big (BUG-149).
    pub zoom_pending: bool,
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
    /// The "Speak in a recorded voice" card of the vault screen.
    pub clone: clone_ui::ClonePanel,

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

        if self.zoom_pending {
            self.zoom_pending = false;
            ui.ctx().set_zoom_factor(self.ui_zoom);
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
        self.poll_offline_voices();
        self.poll_timers(ui.ctx());

        self.menu_bar(ui);
        self.bars(ui);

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

        self.central(ui);

        // The welcome screen, over everything else.
        if self.welcome.open {
            let ready = welcome::Readiness {
                mic_count: self.input_devices.len(),
                voice: self.can_speak().then(|| self.speech_engine_label()),
                local_models: {
                    let inv = &self.local_listener.inventory;
                    inv.wake && inv.vad && inv.parakeet
                },
            };
            match self.welcome.draw(ui.ctx(), &palette, APP_VERSION, &ready) {
                welcome::WelcomeAction::SpeakSentence => {
                    self.current_screen = StudioScreen::Dashboard;
                }
                welcome::WelcomeAction::TalkLive => self.current_screen = StudioScreen::GeminiLive,
                welcome::WelcomeAction::ListenOffline => {
                    self.current_screen = StudioScreen::LocalListener;
                }
                welcome::WelcomeAction::OpenHelp => self.current_screen = StudioScreen::Help,
                welcome::WelcomeAction::EnterWorkspace | welcome::WelcomeAction::None => {}
            }
        }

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

/// A helper program that opens no console window of its own; the app would
/// flash one at every start otherwise.
fn quiet_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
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

    let show_welcome = args
        .screen
        .as_deref()
        .map(|s| s.trim().eq_ignore_ascii_case("welcome"));
    let start_screen = match args.screen.as_deref() {
        None => None,
        Some(_) if show_welcome == Some(true) => None,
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
    match show_welcome {
        Some(true) => app.welcome.open = true,
        Some(false) => app.welcome.open = false,
        None => {}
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
        let sources: [(&str, &str); 17] = [
            ("app_state.rs", include_str!("app_state.rs")),
            ("welcome.rs", include_str!("welcome.rs")),
            ("shell_ui.rs", include_str!("shell_ui.rs")),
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
