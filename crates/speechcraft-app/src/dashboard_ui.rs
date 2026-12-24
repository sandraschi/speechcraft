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
    /// Keeps the setup checklist open after everything is done.
    pub show_setup: bool,
    speak_rx: Option<Receiver<Result<String, String>>>,
}

impl Default for DashboardPanel {
    fn default() -> Self {
        let voice_idx = VOICES
            .iter()
            .position(|v| v.name == DEFAULT_VOICE)
            .unwrap_or(0);
        Self {
            quick_text: "Welcome to SpeechCraft. This is what I sound like.".to_string(),
            voice_idx,
            style_text: "warm, clear, calm".to_string(),
            speak_status: None,
            gemini_key_input: String::new(),
            gemini_key_msg: None,
            show_setup: false,
            speak_rx: None,
        }
    }
}

pub enum DashboardAction {
    Navigate(StudioScreen),
    InstallLocalModels {
        include_sense_voice: bool,
    },
    RefreshGeminiKey,
    /// Check whether the fleet voice bus answers.
    ProbeRouter,
    /// Open one document of the stack (by repository path) on the Help page.
    OpenDoc(&'static str),
}

pub struct DashboardSnapshot<'a> {
    pub gemini_key_source: &'a str,
    /// What a Speak button uses now, e.g. "Gemini 3.8 Flash TTS" or "offline voice ...".
    pub speech_label: String,
    /// A Gemini key or an offline voice is there.
    pub can_speak: bool,
    pub gemini_live_state: &'a str,
    pub local_models: &'a ModelInventory,
    pub models_downloading: bool,
    pub mic_count: usize,
    pub default_mic: &'a str,
    pub llm_provider: &'a str,
    pub llm_model: &'a str,
    pub timeline_count: usize,
    /// None until the voice bus has been probed in this session.
    pub router_reachable: Option<bool>,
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
            ..Default::default()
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
                        RichText::new("Speak text, talk live with Gemini, listen offline, export narration")
                            .color(palette.text_secondary),
                    );
                });
                ui.add_space(8.0);

                let _ = self.render_checklist(ui, palette, snap, &mut action);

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
                                        "Downloading the local speech models...",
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
                                    RichText::new("Install the local speech models")
                                        .color(palette.accent_b),
                                );
                                ui.label(
                                    RichText::new(
                                        "Wake word, voice detection and offline transcription. Downloaded once, then used without a network:",
                                    )
                                    .color(palette.text_secondary),
                                );
                                if ui.button("German, English and European languages (about 680 MB)").clicked() {
                                    action = Some(DashboardAction::InstallLocalModels {
                                        include_sense_voice: false,
                                    });
                                }
                                if ui.button("Also Japanese, Chinese, Korean (about 900 MB)").clicked() {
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
                            "Not installed yet".to_string()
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
                            RichText::new(if snap.can_speak {
                                format!("Quick Speak ({})", snap.speech_label)
                            } else {
                                "Quick Speak (needs a Gemini key or an offline voice)".to_string()
                            })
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
                                    "Speak with Gemini 4 Live and hear it answer, or use it as a live interpreter between languages. It can also look at a screenshot you send.",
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
                                RichText::new("Narration and export")
                                    .color(palette.accent_b)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Write narration paragraph by paragraph ({} so far), shape the delivery, and export one WAV at -16 LUFS.",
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
                                    "Say \"hey jarvis\" and a command. The wake word and the transcription run on this computer; the command goes to the fleet voice bus.",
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
                                RichText::new("Devices, look and assistant")
                                    .color(palette.accent_a)
                                    .size(16.0),
                            );
                            ui.label(
                                RichText::new(
                                    "Check the microphone and speakers, pick one of 11 skins, choose the LLM behind the chat dock, and read the help.",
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

                ui.add_space(10.0);

                // 4. Documents: everything written about the app, one click away.
                skin_card(ui, palette, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(
                            RichText::new("Documents and help")
                                .color(palette.accent_a)
                                .size(16.0),
                        );
                        ui.label(
                            RichText::new("compiled into the app, readable offline")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    });
                    ui.add_space(4.0);
                    let stack = crate::help_center::doc_stack();
                    ui.columns(3, |cols| {
                        for (col, group) in
                            ["Start here", "Reference", "Project"].into_iter().enumerate()
                        {
                            let ui = &mut cols[col];
                            ui.label(RichText::new(group).strong().color(palette.accent_b));
                            for d in stack.iter().filter(|d| d.group == group) {
                                if ui
                                    .link(d.title)
                                    .on_hover_text(format!("{}\n{}", d.blurb, d.path))
                                    .clicked()
                                {
                                    action = Some(DashboardAction::OpenDoc(d.path));
                                }
                                ui.label(
                                    RichText::new(d.blurb)
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.add_space(3.0);
                            }
                        }
                    });
                });
            });

        action
    }

    /// The setup checklist. Returns true when every required step is done.
    fn render_checklist(
        &mut self,
        ui: &mut egui::Ui,
        palette: &SkinPalette,
        snap: &DashboardSnapshot<'_>,
        action: &mut Option<DashboardAction>,
    ) -> bool {
        let mic_ok = snap.mic_count > 0;
        let has_key = snap.gemini_key_source != "missing";
        // Either a key or an offline voice lets the app speak.
        let key_ok = snap.can_speak;
        let models_ok =
            snap.local_models.wake && snap.local_models.vad && snap.local_models.parakeet;
        let done = [mic_ok, key_ok, models_ok]
            .into_iter()
            .filter(|b| *b)
            .count();
        let all = done == 3;
        if all && !self.show_setup {
            ui.horizontal(|ui| {
                status_led(ui, palette.accent_ok);
                ui.label(
                    RichText::new(
                        "Setup complete: a microphone, a voice and the local models are in place.",
                    )
                    .color(palette.text_secondary),
                );
                if ui.small_button("Show setup").clicked() {
                    self.show_setup = true;
                }
            });
            ui.add_space(6.0);
            return true;
        }
        skin_card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.strong(
                    RichText::new(format!("Get started - {done} of 3 done"))
                        .color(palette.accent_a)
                        .size(16.0),
                );
                if all && ui.small_button("Hide").clicked() {
                    self.show_setup = false;
                }
            });
            let step = |ui: &mut egui::Ui, ok: bool, title: &str, detail: String| {
                ui.horizontal_wrapped(|ui| {
                    status_led(
                        ui,
                        if ok {
                            palette.accent_ok
                        } else {
                            palette.accent_warn
                        },
                    );
                    ui.label(
                        RichText::new(if ok { "Done" } else { "To do" })
                            .strong()
                            .color(if ok {
                                palette.accent_ok
                            } else {
                                palette.accent_warn
                            }),
                    );
                    ui.label(RichText::new(title).strong().color(palette.text_primary));
                    ui.label(RichText::new(detail).color(palette.text_secondary));
                });
            };
            step(
                ui,
                mic_ok,
                "1. A microphone",
                if mic_ok {
                    format!("{} found, default: {}", snap.mic_count, snap.default_mic)
                } else {
                    "None found. Connect one, allow microphone access in Windows Settings > Privacy, then reopen the app.".to_string()
                },
            );
            step(
                ui,
                key_ok,
                "2. A voice: a Gemini API key or an offline voice",
                if has_key {
                    format!("Gemini key from {}", snap.gemini_key_source)
                } else if key_ok {
                    format!(
                        "{} (no Gemini key: Gemini Live is not available)",
                        snap.speech_label
                    )
                } else {
                    "A Gemini key (free at aistudio.google.com/apikey, paste it below) speaks and runs Gemini Live. Without one, install an offline voice in Settings.".to_string()
                },
            );
            step(
                ui,
                models_ok,
                "3. Local speech models",
                if models_ok {
                    "wake word, voice detection and Parakeet are installed".to_string()
                } else if snap.models_downloading {
                    "downloading now...".to_string()
                } else {
                    "Needed for the wake word and offline transcription. One download, below."
                        .to_string()
                },
            );
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Optional:")
                        .strong()
                        .color(palette.text_secondary),
                );
                let (txt, col) = match snap.router_reachable {
                    Some(true) => ("fleet voice bus reachable", palette.accent_ok),
                    Some(false) => (
                        "fleet voice bus not reachable (voice commands will fail)",
                        palette.accent_warn,
                    ),
                    None => ("fleet voice bus not checked", palette.text_secondary),
                };
                ui.label(RichText::new(txt).color(col));
                if ui.small_button("Check").clicked() {
                    *action = Some(DashboardAction::ProbeRouter);
                }
                ui.separator();
                if ui.link("Read the first-steps guide").clicked() {
                    *action = Some(DashboardAction::OpenDoc("docs/ONBOARDING.md"));
                }
            });
        });
        ui.add_space(8.0);
        all
    }
}
