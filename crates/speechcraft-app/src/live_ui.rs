//! Gemini 4 Live desktop studio tab for SpeechCraft.
//!
//! Drives `speechcraft_core::live::session::manager()` directly from the
//! desktop GUI: model (`gemini-4-live` / `gemini-4-live-translate`),
//! reasoning `ThinkingLevel`, 30 Gemini voices, Speaker/Headphones mode,
//! hold-to-talk barge-in, mid-session text notes, and live streaming
//! transcript.

use craft_biz_ui::skins::SkinPalette;
use eframe::egui;
use speechcraft_core::live::audio::CpalAudio;
use speechcraft_core::live::mic;
use speechcraft_core::live::proto::{AudioMode, LiveProvider, ThinkingLevel, TranslationConfig};
use speechcraft_core::live::session::{
    manager, LiveContextUpdate, LiveStart, LiveUpdate, OpenedAudio, DEFAULT_MODEL, DEFAULT_VOICE,
    TRANSLATE_MODEL,
};
use speechcraft_core::speak::{key_source, VOICES};
use speechcraft_dsp::InputDeviceInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MODELS: [(&str, &str); 2] = [
    (
        DEFAULT_MODEL,
        "Gemini 4 Live (Unified Dialogue + Reasoning)",
    ),
    (
        TRANSLATE_MODEL,
        "Gemini 4 Live Translate (70+ Languages Speech-to-Speech)",
    ),
];

const THINKING_CHOICES: [(Option<ThinkingLevel>, &str); 5] = [
    (None, "Default (Ultra-low latency)"),
    (Some(ThinkingLevel::Minimal), "Minimal"),
    (Some(ThinkingLevel::Low), "Low"),
    (Some(ThinkingLevel::Medium), "Medium"),
    (Some(ThinkingLevel::High), "High"),
];

const TRANSLATE_LANGS: [(&str, &str); 8] = [
    ("en", "English (en)"),
    ("de", "German (de)"),
    ("es", "Spanish (es)"),
    ("fr", "French (fr)"),
    ("it", "Italian (it)"),
    ("ja", "Japanese (ja)"),
    ("ko", "Korean (ko)"),
    ("zh", "Chinese (zh)"),
];

#[derive(Clone, Debug)]
pub struct TranscriptLine {
    pub role: String,
    pub text: String,
}

pub struct GeminiLivePanel {
    /// Gemini Live or Fish Realtime.
    pub provider: LiveProvider,
    /// Optional Fish voice id (32 hex characters); empty uses Fish's default voice.
    pub fish_voice_id: String,
    pub model_idx: usize,
    pub voice_idx: usize,
    pub thinking_idx: usize,
    pub audio_mode: AudioMode,
    pub translate_target: String,
    pub echo_target_language: bool,
    pub system_instruction: String,
    pub selected_mic: Option<String>,
    pub text_input: String,
    /// When true, sends `clientContent` (`turn_complete = false`) instead of `realtimeInput.text`.
    pub silent_context_mode: bool,
    pub video_frame_path: String,
    pub auto_screen_share: bool,
    last_screen_capture: Option<Instant>,
    capture_in_flight: Arc<AtomicBool>,

    pub event_cursor: u64,
    pub live_state: String,
    pub interaction_status: Option<String>,
    pub active_mic_name: Option<String>,
    pub last_error: Option<String>,
    pub transcript: Vec<TranscriptLine>,
    pub partial_user: String,
    pub partial_model: String,
    pub talk_held: bool,
    /// Where the Gemini key comes from; read once (Credential Manager lookups
    /// are too slow for every repaint).
    pub key_source: &'static str,
}

impl Default for GeminiLivePanel {
    fn default() -> Self {
        let voice_idx = VOICES
            .iter()
            .position(|v| v.name == DEFAULT_VOICE)
            .unwrap_or(0);
        Self {
            provider: LiveProvider::Gemini,
            fish_voice_id: String::new(),
            model_idx: 0,
            voice_idx,
            thinking_idx: 0,
            audio_mode: AudioMode::Speaker,
            translate_target: "de".to_string(),
            echo_target_language: true,
            system_instruction:
                "You are SpeechCraft, a concise, responsive voice collaborator in Vienna."
                    .to_string(),
            selected_mic: None,
            text_input: String::new(),
            silent_context_mode: false,
            video_frame_path: String::new(),
            auto_screen_share: false,
            last_screen_capture: None,
            capture_in_flight: Arc::new(AtomicBool::new(false)),
            event_cursor: 0,
            live_state: "idle".to_string(),
            interaction_status: None,
            active_mic_name: None,
            last_error: None,
            transcript: Vec::new(),
            partial_user: String::new(),
            partial_model: String::new(),
            talk_held: false,
            key_source: key_source(),
        }
    }
}

impl GeminiLivePanel {
    fn is_translate_model(&self) -> bool {
        MODELS
            .get(self.model_idx)
            .map(|(id, _)| *id == TRANSLATE_MODEL)
            .unwrap_or(false)
    }

    /// Drain any new session events from `manager()` into the UI state.
    pub fn poll_events(&mut self) {
        let (events, next) = manager().events(self.event_cursor);
        self.event_cursor = next;
        for ev in events {
            match ev.kind {
                "session" => match ev.data["event"].as_str() {
                    Some("started") => {
                        self.live_state = "listening".to_string();
                        self.active_mic_name = ev.data["input_device"].as_str().map(str::to_owned);
                        self.last_error = None;
                    }
                    Some("resumed") => {
                        self.live_state = "listening".to_string();
                    }
                    Some("ended") => {
                        let reason = ev.data["reason"].as_str().unwrap_or("ended");
                        self.live_state = format!("idle ({reason})");
                        self.interaction_status = None;
                        self.active_mic_name = None;
                        self.talk_held = false;
                        self.partial_user.clear();
                        self.partial_model.clear();
                    }
                    _ => {}
                },
                "state" => {
                    if let Some(st) = ev.data["state"].as_str() {
                        self.live_state = match ev.data["reason"].as_str() {
                            Some(r) => format!("{st} ({r})"),
                            None => st.to_string(),
                        };
                    }
                }
                "interaction_status" => {
                    self.interaction_status = ev.data["status"].as_str().map(str::to_owned);
                }
                "transcript" => {
                    let role = ev.data["role"].as_str().unwrap_or("model");
                    let text = ev.data["text"].as_str().unwrap_or("");
                    let is_final = ev.data["final"].as_bool().unwrap_or(false);
                    if is_final {
                        if role == "user" {
                            self.partial_user.clear();
                        } else {
                            self.partial_model.clear();
                        }
                        if !text.trim().is_empty() {
                            self.transcript.push(TranscriptLine {
                                role: role.to_string(),
                                text: text.to_string(),
                            });
                            if self.transcript.len() > 200 {
                                self.transcript.remove(0);
                            }
                        }
                    } else if role == "user" {
                        self.partial_user.push_str(text);
                    } else {
                        self.partial_model.push_str(text);
                    }
                }
                "tool" => {
                    let name = ev.data["name"].as_str().unwrap_or("tool");
                    let outcome = ev.data["outcome"].as_str().unwrap_or("?");
                    self.transcript.push(TranscriptLine {
                        role: "tool".to_string(),
                        text: format!("{name} -> {outcome}"),
                    });
                }
                "error" => {
                    if let Some(msg) = ev.data["message"].as_str() {
                        self.last_error = Some(msg.to_string());
                    }
                }
                _ => {}
            }
        }
    }

    fn start_session(&mut self, status_msg: &mut String) {
        let model_id = MODELS
            .get(self.model_idx)
            .map(|(id, _)| (*id).to_string())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let voice_name = VOICES
            .get(self.voice_idx)
            .map(|v| v.name.to_string())
            .unwrap_or_else(|| DEFAULT_VOICE.to_string());
        let thinking_level = THINKING_CHOICES
            .get(self.thinking_idx)
            .and_then(|(lvl, _)| *lvl);
        let translation = if self.is_translate_model() {
            Some(TranslationConfig {
                target_language_code: self.translate_target.clone(),
                echo_target_language: self.echo_target_language,
            })
        } else {
            None
        };
        let wanted_mic = self.selected_mic.clone();
        // Fish has one model, no thinking levels and no translation; its voice is an id.
        let fish = self.provider == LiveProvider::Fish;
        let fish_voice = self.fish_voice_id.trim().to_string();
        let (voice, model, thinking_level, translation) = if fish {
            (
                (!fish_voice.is_empty()).then_some(fish_voice),
                None,
                None,
                None,
            )
        } else {
            (
                Some(voice_name),
                Some(model_id.clone()),
                thinking_level,
                translation,
            )
        };
        let model_id = if fish {
            LiveProvider::Fish.label().to_string()
        } else {
            model_id
        };

        let req = LiveStart {
            app: "speechcraft-studio".to_string(),
            system_instruction: self.system_instruction.clone(),
            voice,
            model,
            tools: Vec::new(),
            tool_port: 0,
            allowed_tools: Vec::new(),
            audio_mode: self.audio_mode,
            provider: self.provider,
            input_device: wanted_mic.clone(),
            thinking_level,
            translation,
            endpoint: None,
            lease: None,
        };

        match manager().reserve(req) {
            Ok(reserved) => {
                self.event_cursor = reserved.since;
                self.live_state = "connecting".to_string();
                self.last_error = None;
                self.partial_user.clear();
                self.partial_model.clear();
                *status_msg = format!("Connecting to {model_id}...");

                let _ = std::thread::Builder::new()
                    .name("speechcraft-live-ui-connect".to_string())
                    .spawn(move || {
                        let env_mic = std::env::var(mic::MIC_ENV).ok();
                        let choice = mic::wanted(wanted_mic.as_deref(), env_mic.as_deref(), None);
                        let audio = CpalAudio::open_with(choice.as_deref()).map(|a| {
                            let name = a.input_device().to_string();
                            OpenedAudio {
                                io: Box::new(a),
                                input_device: Some(name),
                            }
                        });
                        let _ = manager().launch(reserved, audio);
                    });
            }
            Err(e) => {
                let msg = e.to_string();
                self.last_error = Some(msg.clone());
                *status_msg = format!("Gemini Live error: {msg}");
            }
        }
    }

    fn trigger_screen_snapshot(&mut self, status_msg: &mut String) {
        if self.capture_in_flight.swap(true, Ordering::SeqCst) {
            return;
        }
        self.last_screen_capture = Some(Instant::now());
        let flag = Arc::clone(&self.capture_in_flight);
        *status_msg = "Capturing primary screen snapshot for Gemini 4 Live...".to_string();
        let _ = std::thread::Builder::new()
            .name("speechcraft-screen-capture".to_string())
            .spawn(move || {
                if let Ok(jpeg) = capture_primary_screen_jpeg() {
                    let _ = manager().send_video_frame(jpeg);
                }
                flag.store(false, Ordering::SeqCst);
            });
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        palette: &SkinPalette,
        input_devices: &[InputDeviceInfo],
        status_msg: &mut String,
    ) {
        self.poll_events();

        let st = manager().status();
        let active = st["active"].as_bool().unwrap_or(false);
        let connecting = st["connecting"].as_bool().unwrap_or(false);
        let seconds = st["seconds"].as_u64().unwrap_or(0);
        if active || connecting {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }
        if active && !connecting && self.auto_screen_share {
            let due = self
                .last_screen_capture
                .map(|t| t.elapsed() >= Duration::from_secs(3))
                .unwrap_or(true);
            if due {
                self.trigger_screen_snapshot(status_msg);
            }
        }

        let accent = palette.accent_a;
        let gold = palette.accent_b;
        let card_fill = palette.card_fill;
        let card_stroke = palette.card_border;

        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Gemini 4 Live Studio").color(accent));
            ui.separator();
            let state_color = if active && !connecting {
                palette.accent_ok
            } else if connecting {
                gold
            } else {
                palette.text_secondary
            };
            ui.strong(
                egui::RichText::new(format!("STATE: {}", self.live_state.to_uppercase()))
                    .color(state_color),
            );
            if let Some(ist) = &self.interaction_status {
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Interaction: {ist}"))
                        .color(gold)
                        .monospace(),
                );
            }
            if active {
                ui.separator();
                ui.label(egui::RichText::new(format!("{seconds}s")).monospace());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let fish = self.provider == LiveProvider::Fish;
                let ks = if fish {
                    speechcraft_core::speak::fish_key_source()
                } else {
                    self.key_source
                };
                let who = if fish { "Fish Audio" } else { "Gemini" };
                let key_label = if ks == "missing" {
                    format!("No {who} key - add one in Settings")
                } else {
                    format!("{who} key: {ks}")
                };
                let key_col = if ks == "missing" {
                    palette.accent_warn
                } else {
                    palette.accent_ok
                };
                ui.label(egui::RichText::new(key_label).color(key_col).size(11.0));
            });
        });

        ui.add_space(6.0);

        // Live Speaking / Listening Energy Ribbon
        let (ribbon_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
        if ui.is_rect_visible(ribbon_rect) {
            let p = ui.painter();
            p.rect_filled(ribbon_rect, 4.0, palette.canvas);
            p.rect_stroke(
                ribbon_rect,
                4.0,
                egui::Stroke::new(1.0, palette.card_border),
                egui::StrokeKind::Inside,
            );
            let t = ui.input(|i| i.time) as f32;
            let (col, amp) = if !active {
                (palette.text_secondary.gamma_multiply(0.35), 0.12)
            } else if self.live_state.starts_with("speaking") {
                (palette.accent_a, 0.85)
            } else if self.live_state.starts_with("gated") {
                (palette.accent_b, 0.35)
            } else if connecting {
                (palette.accent_b, 0.45)
            } else {
                (palette.accent_ok, 0.55)
            };
            let bars = 48usize;
            let bw = ribbon_rect.width() / bars as f32;
            for i in 0..bars {
                let phase = (i as f32 * 0.28 + t * if active { 6.0 } else { 1.2 })
                    .sin()
                    .abs();
                let h = (ribbon_rect.height() - 4.0) * (0.15 + 0.85 * amp * phase);
                let x = ribbon_rect.min.x + i as f32 * bw + 1.0;
                let y = ribbon_rect.center().y - h * 0.5;
                p.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2((bw - 2.0).max(1.0), h)),
                    1.5,
                    col,
                );
            }
        }
        ui.add_space(6.0);

        // Session Configuration Card
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                ui.add_enabled_ui(!active && !connecting, |ui| {
                    egui::Grid::new("gemini_live_cfg_grid")
                        .num_columns(4)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Provider:");
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.provider,
                                    LiveProvider::Gemini,
                                    LiveProvider::Gemini.label(),
                                );
                                ui.selectable_value(
                                    &mut self.provider,
                                    LiveProvider::Fish,
                                    LiveProvider::Fish.label(),
                                )
                                .on_hover_text(
                                    "Fish Audio Realtime1-Mini. Voice only: no screenshots, translation or thinking levels.",
                                );
                            });
                            ui.label("Fish voice id:");
                            ui.add_enabled(
                                self.provider == LiveProvider::Fish,
                                egui::TextEdit::singleline(&mut self.fish_voice_id)
                                    .desired_width(230.0)
                                    .hint_text("optional, 32 hex characters"),
                            );
                            ui.end_row();

                            ui.label("Model:");
                            let model_label = MODELS
                                .get(self.model_idx)
                                .map(|(_, lbl)| *lbl)
                                .unwrap_or(DEFAULT_MODEL);
                            egui::ComboBox::from_id_salt("live_model_combo")
                                .selected_text(model_label)
                                .show_ui(ui, |ui| {
                                    for (idx, (_, lbl)) in MODELS.iter().enumerate() {
                                        ui.selectable_value(&mut self.model_idx, idx, *lbl);
                                    }
                                });

                            ui.label("Thinking Level:");
                            let think_label = THINKING_CHOICES
                                .get(self.thinking_idx)
                                .map(|(_, lbl)| *lbl)
                                .unwrap_or("Default");
                            egui::ComboBox::from_id_salt("live_thinking_combo")
                                .selected_text(think_label)
                                .show_ui(ui, |ui| {
                                    for (idx, (_, lbl)) in THINKING_CHOICES.iter().enumerate() {
                                        ui.selectable_value(&mut self.thinking_idx, idx, *lbl);
                                    }
                                });
                            ui.end_row();

                            ui.label("Voice:");
                            let voice_label = VOICES
                                .get(self.voice_idx)
                                .map(|v| format!("{} ({}, {})", v.name, v.gender, v.character))
                                .unwrap_or_else(|| DEFAULT_VOICE.to_string());
                            egui::ComboBox::from_id_salt("live_voice_combo")
                                .selected_text(voice_label)
                                .show_ui(ui, |ui| {
                                    for (idx, v) in VOICES.iter().enumerate() {
                                        let lbl =
                                            format!("{} ({}, {})", v.name, v.gender, v.character);
                                        ui.selectable_value(&mut self.voice_idx, idx, lbl);
                                    }
                                });

                            ui.label("Microphone:");
                            let mic_label = self
                                .selected_mic
                                .as_deref()
                                .unwrap_or("Auto (skip loopback)");
                            egui::ComboBox::from_id_salt("live_mic_combo")
                                .selected_text(mic_label)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.selected_mic,
                                        None,
                                        "Auto (skip loopback)",
                                    );
                                    for dev in input_devices {
                                        let tag = if mic::is_loopback(&dev.name) {
                                            format!("{} [loopback]", dev.name)
                                        } else {
                                            dev.name.clone()
                                        };
                                        ui.selectable_value(
                                            &mut self.selected_mic,
                                            Some(dev.name.clone()),
                                            tag,
                                        );
                                    }
                                });
                            ui.end_row();
                        });

                    if self.is_translate_model() {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Target Language:");
                            egui::ComboBox::from_id_salt("live_translate_lang")
                                .selected_text(&self.translate_target)
                                .show_ui(ui, |ui| {
                                    for (code, label) in TRANSLATE_LANGS {
                                        ui.selectable_value(
                                            &mut self.translate_target,
                                            code.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.checkbox(&mut self.echo_target_language, "Echo target language");
                        });
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("System Instruction:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.system_instruction)
                                .desired_width(f32::INFINITY),
                        );
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if !active && !connecting {
                        if ui.button("Start Gemini 4 Live").clicked() {
                            self.start_session(status_msg);
                        }
                    } else if ui.button("Stop Live Session").clicked() {
                        manager().request_stop();
                        *status_msg = "Stopping Gemini Live session...".to_string();
                    }

                    ui.separator();
                    ui.label("Audio Mode:");
                    let prev_mode = self.audio_mode;
                    ui.selectable_value(
                        &mut self.audio_mode,
                        AudioMode::Speaker,
                        "Speaker (gated)",
                    );
                    ui.selectable_value(
                        &mut self.audio_mode,
                        AudioMode::Headphones,
                        "Headphones (full duplex)",
                    );
                    if active && self.audio_mode != prev_mode {
                        let _ = manager().update(LiveUpdate {
                            audio_mode: Some(self.audio_mode),
                            ..Default::default()
                        });
                    }

                    if active && self.audio_mode == AudioMode::Speaker {
                        ui.separator();
                        let btn = ui.button("Hold to Talk (Barge-In)");
                        let down = btn.is_pointer_button_down_on();
                        if down != self.talk_held {
                            self.talk_held = down;
                            manager().talk(down);
                        }
                    }

                    if let Some(mic_name) = &self.active_mic_name {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("Mic: {mic_name}"))
                                .size(11.0)
                                .monospace(),
                        );
                    }
                });
            });

        if let Some(err) = &self.last_error {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!("Error: {err}"))
                    .color(palette.accent_warn)
                    .strong(),
            );
        }

        ui.add_space(8.0);

        // Mid-session Text / Context Input
        ui.horizontal(|ui| {
            ui.label("Send:");
            ui.selectable_value(&mut self.silent_context_mode, false, "Realtime");
            ui.selectable_value(&mut self.silent_context_mode, true, "Context (silent)");
            let resp = ui.add_enabled(
                active && !connecting,
                egui::TextEdit::singleline(&mut self.text_input)
                    .hint_text(if self.silent_context_mode {
                        "Inject silent clientContent context without interrupting..."
                    } else {
                        "Type a live message and press Enter..."
                    })
                    .desired_width(ui.available_width() - 90.0),
            );
            let send_clicked = ui
                .add_enabled(active && !connecting, egui::Button::new("Send"))
                .clicked();
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (send_clicked || enter) && !self.text_input.trim().is_empty() {
                let text = self.text_input.trim().to_string();
                let res = if self.silent_context_mode {
                    manager().send_context_update(LiveContextUpdate {
                        text: text.clone(),
                        role: "user".to_string(),
                        turn_complete: false,
                    })
                } else {
                    manager().update(LiveUpdate {
                        note: Some(text.clone()),
                        ..Default::default()
                    })
                };
                if let Err(e) = res {
                    self.last_error = Some(e);
                } else {
                    let role = if self.silent_context_mode {
                        "context"
                    } else {
                        "user"
                    };
                    self.transcript.push(TranscriptLine {
                        role: role.to_string(),
                        text,
                    });
                    self.text_input.clear();
                }
            }
        });

        // Proactive Video Frame (JPEG / 1-Click Screen Capture)
        ui.horizontal(|ui| {
            ui.label("Proactive Video:");
            if ui
                .add_enabled(
                    active && !connecting && !self.capture_in_flight.load(Ordering::SeqCst),
                    egui::Button::new("Send Screen Snapshot"),
                )
                .clicked()
            {
                self.trigger_screen_snapshot(status_msg);
                self.transcript.push(TranscriptLine {
                    role: "context".to_string(),
                    text: "[Primary screen JPEG snapshot sent]".to_string(),
                });
            }
            ui.add_enabled(
                active && !connecting,
                egui::Checkbox::new(&mut self.auto_screen_share, "Auto Screen (3s)"),
            );
            ui.separator();
            ui.add_enabled(
                active && !connecting,
                egui::TextEdit::singleline(&mut self.video_frame_path)
                    .hint_text("or .jpg file path...")
                    .desired_width((ui.available_width() - 105.0).max(120.0)),
            );
            if ui
                .add_enabled(
                    active && !connecting && !self.video_frame_path.trim().is_empty(),
                    egui::Button::new("Send File"),
                )
                .clicked()
            {
                let path = self.video_frame_path.trim();
                match std::fs::read(path) {
                    Ok(bytes) => match manager().send_video_frame(bytes) {
                        Ok(()) => {
                            *status_msg = format!("Sent video frame: {path}");
                            self.transcript.push(TranscriptLine {
                                role: "context".to_string(),
                                text: format!("[JPEG frame sent: {path}]"),
                            });
                        }
                        Err(e) => self.last_error = Some(e),
                    },
                    Err(e) => self.last_error = Some(format!("Cannot read {path}: {e}")),
                }
            }
        });

        ui.add_space(8.0);

        // Live Transcript Feed
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(egui::RichText::new("Live Transcript").color(accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.transcript.clear();
                            self.partial_user.clear();
                            self.partial_model.clear();
                        }
                    });
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .min_scrolled_height(260.0)
                    .show(ui, |ui| {
                        if self.transcript.is_empty()
                            && self.partial_user.is_empty()
                            && self.partial_model.is_empty()
                        {
                            ui.label(
                                egui::RichText::new(
                                    "Start a Gemini 4 Live session to stream audio and live transcripts.",
                                )
                                .italics(),
                            );
                        }
                        for line in &self.transcript {
                            let (tag, col) = match line.role.as_str() {
                                "user" => ("YOU", gold),
                                "context" => ("CTX", palette.accent_ok),
                                "tool" => ("TOOL", palette.accent_b),
                                _ => ("GEMINI", accent),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(egui::RichText::new(format!("[{tag}]")).color(col));
                                ui.label(&line.text);
                            });
                        }
                        if !self.partial_user.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(egui::RichText::new("[YOU ...]").color(gold));
                                ui.label(egui::RichText::new(&self.partial_user).italics());
                            });
                        }
                        if !self.partial_model.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(egui::RichText::new("[GEMINI ...]").color(accent));
                                ui.label(egui::RichText::new(&self.partial_model).italics());
                            });
                        }
                    });
            });
    }
}

/// Capture the primary display as a JPEG (scaled to max 1024px wide) for
/// Gemini 4 Live proactive video. Uses Windows `.NET System.Drawing` via
/// `powershell.exe` so no extra native dependencies are required.
#[cfg(windows)]
fn capture_primary_screen_jpeg() -> Result<Vec<u8>, String> {
    use std::process::Command;

    let tmp = std::env::temp_dir().join(format!("speechcraft_frame_{}.jpg", std::process::id()));
    let out_path = tmp.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
         $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
         $bmp=New-Object System.Drawing.Bitmap($b.Width,$b.Height); \
         $g=[System.Drawing.Graphics]::FromImage($bmp); \
         $g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size); \
         $g.Dispose(); \
         $w=[Math]::Min($b.Width,1024); \
         $h=[int]([Math]::Round($b.Height*($w/[double]$b.Width))); \
         $scaled=New-Object System.Drawing.Bitmap($bmp,$w,$h); \
         $bmp.Dispose(); \
         $scaled.Save('{out_path}',[System.Drawing.Imaging.ImageFormat]::Jpeg); \
         $scaled.Dispose()"
    );
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .status()
        .map_err(|e| format!("powershell capture failed: {e}"))?;
    if !status.success() {
        return Err(format!("screen capture exited with {status}"));
    }
    let bytes = std::fs::read(&tmp).map_err(|e| format!("read capture failed: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(bytes)
}

#[cfg(not(windows))]
fn capture_primary_screen_jpeg() -> Result<Vec<u8>, String> {
    Err("1-click screen capture is only implemented on Windows".to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn screen_snapshot_returns_valid_jpeg() {
        let bytes = capture_primary_screen_jpeg();
        assert!(bytes.is_ok(), "capture failed: {bytes:?}");
        if let Ok(b) = bytes {
            assert!(b.len() > 1000, "jpeg unexpectedly small: {}", b.len());
            assert_eq!(&b[..2], &[0xFF, 0xD8], "missing JPEG SOI marker");
        }
    }
}
