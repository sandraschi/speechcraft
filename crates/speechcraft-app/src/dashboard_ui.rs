//! Clean, human-friendly SpeechCraft Dashboard landing screen.
//!
//! Replaces the dense DSP cockpit as the default entry view so first-time
//! users get luminous KPIs, a 1-click Quick Speak bar (Gemini 3.8 Flash TTS),
//! and plain-English launch cards into every workflow.

use crate::StudioScreen;
use craft_biz_ui::skins::{luminous_kpi_grid, skin_card, status_led, HeroKpi, SkinPalette};
use eframe::egui::{self, RichText};
use speechcraft_core::listen::ModelInventory;
use speechcraft_core::speak::{set_key, speaker, SpeakRequest, DEFAULT_VOICE, VOICES};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

pub struct DashboardPanel {
    pub quick_text: String,
    pub voice_idx: usize,
    pub style_text: String,
    pub speak_status: Option<String>,
    pub gemini_key_input: String,
    pub gemini_key_msg: Option<String>,
    speak_rx: Option<Receiver<Result<String, String>>>,
}

impl Default for DashboardPanel {
    fn default() -> Self {
        let voice_idx = VOICES
            .iter()
            .position(|v| v.name == DEFAULT_VOICE)
            .unwrap_or(0);
        Self {
            quick_text: "Welcome to SpeechCraft. Your sovereign voice studio is ready.".to_string(),
            voice_idx,
            style_text: "warm, clear, calm".to_string(),
            speak_status: None,
            gemini_key_input: String::new(),
            gemini_key_msg: None,
            speak_rx: None,
        }
    }
}

pub enum DashboardAction {
    Navigate(StudioScreen),
    InstallLocalModels { include_sense_voice: bool },
    RefreshGeminiKey,
}

pub struct DashboardSnapshot<'a> {
    pub gemini_key_source: &'a str,
    pub gemini_live_state: &'a str,
    pub local_models: &'a ModelInventory,
    pub models_downloading: bool,
    pub mic_count: usize,
    pub default_mic: &'a str,
    pub llm_provider: &'a str,
    pub llm_model: &'a str,
    pub timeline_count: usize,
}

impl DashboardPanel {
    fn poll(&mut self) {
        let Some(rx) = &self.speak_rx else { return };
        if let Ok(res) = rx.try_recv() {
            self.speak_rx = None;
            self.speak_status = Some(match res {
                Ok(msg) => msg,
                Err(e) => format!("Speak failed: {e}"),
            });
        }
    }

    fn speak_now(&mut self) {
        let text = self.quick_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let voice = VOICES
            .get(self.voice_idx)
            .map(|v| v.name.to_string())
            .unwrap_or_else(|| DEFAULT_VOICE.to_string());
        let style = self.style_text.trim().to_string();
        let req = SpeakRequest {
            text,
            voice: Some(voice.clone()),
            style: if style.is_empty() { None } else { Some(style) },
            model: None,
        };
        let (tx, rx) = mpsc::channel();
        self.speak_rx = Some(rx);
        self.speak_status = Some(format!("Speaking with {voice}..."));
        let _ = std::thread::Builder::new()
            .name("speechcraft-dash-speak".to_string())
            .spawn(move || {
                let res = speaker().say(&req).map(|v| {
                    let secs = v["seconds"].as_f64().unwrap_or(0.0);
                    format!("Spoke with {voice} ({secs:.1}s).")
                });
                let _ = tx.send(res);
            });
    }

    /// Renders the Dashboard and returns an optional navigation or onboarding action.
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        palette: &SkinPalette,
        snap: &DashboardSnapshot<'_>,
    ) -> Option<DashboardAction> {
        self.poll();
        if self.speak_rx.is_some() || snap.models_downloading {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        let mut action: Option<DashboardAction> = None;

        egui::ScrollArea::vertical()
            .id_salt("speechcraft_dashboard_scroll")
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("SpeechCraft Studio").color(palette.accent_a));
                    ui.label(
                        RichText::new("Voice, Gemini 4 Live, Local STT & Mastering")
                            .color(palette.text_secondary),
                    );
                });
                ui.add_space(8.0);

                // First-Run Onboarding Banner: 1-click install of wake-word + local STT (no terminal!)
                let core_models_missing = !(snap.local_models.wake
                    && snap.local_models.vad
                    && snap.local_models.parakeet);
                if core_models_missing || snap.models_downloading {
                    skin_card(ui, palette, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            status_led(
                                ui,
                                if snap.models_downloading {
                                    palette.accent_a
                                } else {
                                    palette.accent_b
                                },
                            );
                            if snap.models_downloading {
                                ui.spinner();
                                ui.strong(
                                    RichText::new(
                                        "Installing offline wake-word & speech models in background...",
                                    )
                                    .color(palette.accent_a),
                                );
                                if ui.small_button("View Progress").clicked() {
                                    action = Some(DashboardAction::Navigate(
                                        StudioScreen::LocalListener,
                                    ));
                                }
                            } else {
                                ui.strong(
                                    RichText::new("First-Run Setup: Offline Wake Word & Local STT")
                                        .color(palette.accent_b),
                                );
                                ui.label(
                                    RichText::new(
                                        "Install Silero VAD, KWS wake-word, and Parakeet/SenseVoice directly from here (no terminal needed):",
                                    )
                                    .color(palette.text_secondary),
                                );
                                if ui.button("Install DE/EN Pack (~680 MB)").clicked() {
                                    action = Some(DashboardAction::InstallLocalModels {
                                        include_sense_voice: false,
                                    });
                                }
                                if ui.button("Install All Languages (~900 MB)").clicked() {
                                    action = Some(DashboardAction::InstallLocalModels {
                                        include_sense_voice: true,
                                    });
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                // First-Run Onboarding Banner: Gemini API Key (Credential Manager, zero terminal)
                if snap.gemini_key_source == "missing" || self.gemini_key_msg.is_some() {
                    skin_card(ui, palette, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            status_led(
                                ui,
                                if snap.gemini_key_source == "missing" {
                                    palette.accent_warn
                                } else {
                                    palette.accent_ok
                                },
                            );
                            ui.strong(
                                RichText::new("Gemini API Key (Windows Credential Manager)")
                                    .color(palette.accent_a),
                            );
                            ui.label(
                                RichText::new(format!("Source: {}", snap.gemini_key_source))
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        });
                        if snap.gemini_key_source == "missing" {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.gemini_key_input)
                                        .password(true)
                                        .desired_width(300.0)
                                        .hint_text("Paste Gemini API key (stored in OS keyring)"),
                                );
                                if ui
                                    .add_enabled(
                                        !self.gemini_key_input.trim().is_empty(),
                                        egui::Button::new("Save Key"),
                                    )
                                    .clicked()
                                {
                                    let trimmed = self.gemini_key_input.trim().to_string();
                                    match set_key(&trimmed) {
                                        Ok(()) => {
                                            self.gemini_key_input.clear();
                                            self.gemini_key_msg = Some(
                                                "Gemini key stored in Windows Credential Manager."
                                                    .to_string(),
                                            );
                                            action = Some(DashboardAction::RefreshGeminiKey);
                                        }
                                        Err(e) => {
                                            self.gemini_key_msg =
                                                Some(format!("Failed to store key: {e}"));
                                        }
                                    }
                                }
                            });
                        }
                        if let Some(msg) = &self.gemini_key_msg {
                            ui.label(
                                RichText::new(msg)
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        }
                    });
                    ui.add_space(8.0);
                }

                // 1. Hero KPI Row (clickable -> jumps straight to that screen)
                let model_ready_count = [
                    snap.local_models.wake,
                    snap.local_models.vad,
                    snap.local_models.parakeet,
                    snap.local_models.sense_voice,
                ]
                .into_iter()
                .filter(|&b| b)
                .count();

                let kpis = [
                    HeroKpi {
                        label: "GEMINI 4 LIVE",
                        value: if snap.gemini_key_source == "missing" {
                            "No Key".to_string()
                        } else {
                            snap.gemini_live_state.to_uppercase()
                        },
                        sub: format!("Key: {}", snap.gemini_key_source),
                        accent: if snap.gemini_key_source == "missing" {
                            palette.accent_warn
                        } else {
                            palette.accent_ok
                        },
                        target_view: Some(1),
                        hint: "Open Gemini 4 Live Studio",
                    },
                    HeroKpi {
                        label: "LOCAL SPEECH",
                        value: format!("{model_ready_count} / 4"),
                        sub: if model_ready_count >= 3 {
                            "sherpa-onnx ready".to_string()
                        } else {
                            "Run fetch-models.ps1".to_string()
                        },
                        accent: if model_ready_count >= 3 {
                            palette.accent_ok
                        } else {
                            palette.accent_b
                        },
                        target_view: Some(2),
                        hint: "Open Local Listener",
                    },
                    HeroKpi {
                        label: "AUDIO INPUTS",
                        value: format!("{} mic(s)", snap.mic_count),
                        sub: snap.default_mic.to_string(),
                        accent: palette.accent_a,
                        target_view: Some(3),
                        hint: "Open Audio Cockpit",
                    },
                    HeroKpi {
                        label: "STUDIO LLM",
                        value: if snap.llm_model.trim().is_empty() {
                            "Unset".to_string()
                        } else {
                            snap.llm_model.to_string()
                        },
                        sub: format!("Provider: {}", snap.llm_provider),
                        accent: if snap.llm_model.trim().is_empty() {
                            palette.accent_b
                        } else {
                            palette.accent_ok
                        },
                        target_view: Some(4),
                        hint: "Open LLM & AI Settings",
                    },
                ];

                if let Some(target) = luminous_kpi_grid(ui, palette, &kpis) {
                    let screen = match target {
                        1 => Some(StudioScreen::GeminiLive),
                        2 => Some(StudioScreen::LocalListener),
                        3 => Some(StudioScreen::Cockpit),
                        4 => Some(StudioScreen::LlmAi),
                        _ => None,
                    };
                    if let Some(s) = screen {
                        action = Some(DashboardAction::Navigate(s));
                    }
                }

                ui.add_space(10.0);

                // 2. Quick Speak Card (instant 1-click Gemini 3.8 Flash TTS)
                skin_card(ui, palette, |ui| {
                    ui.horizontal(|ui| {
                        status_led(ui, palette.accent_a);
                        ui.strong(
                            RichText::new("Quick Speak (Gemini 3.8 Flash TTS)")
                                .color(palette.accent_a)
                                .size(15.5),
                        );
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.quick_text)
                            .desired_width(f32::INFINITY)
                            .hint_text("Type anything and press Speak Now..."),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Voice:");
                        let v_lbl = VOICES
                            .get(self.voice_idx)
                            .map(|v| format!("{} ({})", v.name, v.character))
                            .unwrap_or_else(|| DEFAULT_VOICE.to_string());
                        egui::ComboBox::from_id_salt("dash_quick_voice")
                            .selected_text(v_lbl)
                            .show_ui(ui, |ui| {
                                for (i, v) in VOICES.iter().enumerate() {
                                    let lbl = format!("{} ({}, {})", v.name, v.gender, v.character);
                                    ui.selectable_value(&mut self.voice_idx, i, lbl);
                                }
                            });

                        ui.label("Style:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.style_text)
                                .desired_width(170.0)
                                .hint_text("e.g. calm, dramatic"),
                        );

                        let busy = self.speak_rx.is_some();
                        if ui
                            .add_enabled(
                                !busy && !self.quick_text.trim().is_empty(),
                                egui::Button::new("Speak Now"),
                            )
                            .clicked()
                        {
                            self.speak_now();
                        }
                        if ui.button("Stop").clicked() {
                            speaker().stop();
                            self.speak_status = Some("Stopped playback.".to_string());
                        }
                        if busy {
                            ui.spinner();
                        }
                        if let Some(st) = &self.speak_status {
                            ui.label(RichText::new(st).color(palette.text_secondary).size(12.5));
                        }
                    });
                });

                ui.add_space(10.0);

                // 3. 2x2 Plain-English Workflow Launch Cards
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        skin_card(ui, palette, |ui| {
                            ui.strong(
                                RichText::new("Talk Live (Gemini 4 Live)")
                                    .color(palette.accent_a)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(
                                    "Real-time voice and screen conversation with Gemini 4 Live or 70-language Live Translate. Includes thinking levels, silent context injection, and 1-click screen snapshots.",
                                )
                                .color(palette.text_secondary),
                            );
                            ui.add_space(6.0);
                            if ui.button("Open Gemini 4 Live").clicked() {
                                action = Some(DashboardAction::Navigate(StudioScreen::GeminiLive));
                            }
                        });
                        ui.add_space(8.0);
                        skin_card(ui, palette, |ui| {
                            ui.strong(
                                RichText::new("Voiceover & Mastering Studio")
                                    .color(palette.accent_b)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Sculpt vocal prosody with presets, edit spoken timelines ({} paragraph(s)), and export -16.0 LUFS broadcast WAVs.",
                                    snap.timeline_count
                                ))
                                .color(palette.text_secondary),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("Prosody Sculptor").clicked() {
                                    action = Some(DashboardAction::Navigate(
                                        StudioScreen::ProsodySculptor,
                                    ));
                                }
                                if ui.button("Spoken Timeline").clicked() {
                                    action = Some(DashboardAction::Navigate(
                                        StudioScreen::SpokenTimeline,
                                    ));
                                }
                            });
                        });
                    });

                    cols[1].vertical(|ui| {
                        skin_card(ui, palette, |ui| {
                            ui.strong(
                                RichText::new("Always-On Local Listener")
                                    .color(palette.accent_ok)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(
                                    "100% offline sherpa-onnx wake word, Silero VAD, and Parakeet/SenseVoice speech-to-text routing commands straight to the fleet voice bus.",
                                )
                                .color(palette.text_secondary),
                            );
                            ui.add_space(6.0);
                            if ui.button("Open Local Listener").clicked() {
                                action =
                                    Some(DashboardAction::Navigate(StudioScreen::LocalListener));
                            }
                        });
                        ui.add_space(8.0);
                        skin_card(ui, palette, |ui| {
                            ui.strong(
                                RichText::new("Audio Cockpit, Skins & AI")
                                    .color(palette.accent_a)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(
                                    "Live spectrum/oscilloscope meters, 11 Craft skins (Baroque Velvet & Gold), shared LLM & Ollama VRAM settings, and the full Help Center.",
                                )
                                .color(palette.text_secondary),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Audio Cockpit").clicked() {
                                    action =
                                        Some(DashboardAction::Navigate(StudioScreen::Cockpit));
                                }
                                if ui.button("LLM & AI").clicked() {
                                    action = Some(DashboardAction::Navigate(StudioScreen::LlmAi));
                                }
                                if ui.button("Settings & Skins").clicked() {
                                    action =
                                        Some(DashboardAction::Navigate(StudioScreen::Settings));
                                }
                                if ui.button("Help Center").clicked() {
                                    action = Some(DashboardAction::Navigate(StudioScreen::Help));
                                }
                            });
                        });
                    });
                });
            });

        action
    }
}
