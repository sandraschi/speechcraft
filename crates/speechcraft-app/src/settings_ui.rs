//! Settings: devices, the voice bus address, API keys, language and skin.
//!
//! Only things that change behaviour are shown. API keys go to the Windows
//! Credential Manager, everything else to `settings.json` in the data folder.

use crate::SpeechCraftApp;
use craft_biz_ui::skins::{self, SkinPalette};
use eframe::egui;
use speechcraft_core::i18n::AppLocale;
use speechcraft_core::{speak, storage};

/// One key row: where the key comes from now, a field to paste one, Store and Clear.
fn key_row(
    ui: &mut egui::Ui,
    palette: &SkinPalette,
    label: &str,
    source: &str,
    input: &mut String,
    store: impl Fn(&str) -> Result<(), String>,
) -> Option<String> {
    let mut status = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).strong());
        let (text, color) = if source == "missing" {
            ("no key".to_string(), palette.accent_warn)
        } else {
            (format!("key from {source}"), palette.accent_ok)
        };
        ui.label(egui::RichText::new(text).color(color));
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(input)
                .password(true)
                .desired_width(320.0)
                .hint_text("Paste the key"),
        );
        if ui
            .add_enabled(!input.trim().is_empty(), egui::Button::new("Store"))
            .clicked()
        {
            status = Some(match store(input.trim()) {
                Ok(()) => {
                    input.clear();
                    format!("{label} key stored in the Windows Credential Manager.")
                }
                Err(e) => format!("Could not store the {label} key: {e}"),
            });
        }
        if ui
            .button("Clear")
            .on_hover_text("Removes the stored key. A key in an environment variable stays.")
            .clicked()
        {
            status = Some(match store("") {
                Ok(()) => format!("Stored {label} key removed."),
                Err(e) => format!("Could not remove the {label} key: {e}"),
            });
        }
    });
    status
}

impl SpeechCraftApp {
    pub(crate) fn render_settings(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let cyan = palette.accent_a;
        let dim = palette.text_secondary;
        ui.heading("Settings");
        ui.label(
            egui::RichText::new(format!(
                "Saved to {}. API keys are kept in the Windows Credential Manager, never in that file.",
                storage::settings_path().display()
            ))
            .size(12.0)
            .color(dim),
        );
        ui.add_space(8.0);

        // Audio
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Audio devices").color(cyan));
                ui.horizontal(|ui| {
                    ui.label("Microphone:");
                    let cur = self
                        .input_devices
                        .get(self.selected_device_idx)
                        .map(|d| d.name.as_str())
                        .unwrap_or("none found");
                    egui::ComboBox::from_id_salt("settings_input")
                        .selected_text(cur)
                        .show_ui(ui, |ui| {
                            for (i, d) in self.input_devices.iter().enumerate() {
                                ui.selectable_value(&mut self.selected_device_idx, i, d.name.clone());
                            }
                        });
                    if ui.small_button("Refresh").clicked() {
                        self.input_devices = self.engine.capture_manager.list_input_devices();
                        self.output_devices = self.engine.synth.list_output_devices();
                        self.status_msg = format!(
                            "Found {} input and {} output device(s)",
                            self.input_devices.len(),
                            self.output_devices.len()
                        );
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Speakers:");
                    let cur = self
                        .output_devices
                        .get(self.selected_output_idx)
                        .map(|d| d.name.as_str())
                        .unwrap_or("none found");
                    egui::ComboBox::from_id_salt("settings_output")
                        .selected_text(cur)
                        .show_ui(ui, |ui| {
                            for (i, d) in self.output_devices.iter().enumerate() {
                                ui.selectable_value(&mut self.selected_output_idx, i, d.name.clone());
                            }
                        });
                });
                ui.label(
                    egui::RichText::new(
                        "The microphone picked here is the Audio Cockpit's. Gemini Live and the Local \
                         Listener have their own microphone pickers. Playback uses the Windows default \
                         output; the speaker choice is saved but not applied yet.",
                    )
                    .size(11.0)
                    .color(dim),
                );
            });
        ui.add_space(8.0);

        // Voice bus
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Fleet voice bus").color(cyan));
                ui.horizontal(|ui| {
                    ui.label("Router URL:");
                    ui.add(egui::TextEdit::singleline(&mut self.router_url).desired_width(340.0));
                    if ui.small_button("Probe").clicked() {
                        self.probe_router();
                    }
                    let (txt, col) = match self.router_reachable {
                        Some(true) => ("REACHABLE", palette.accent_ok),
                        Some(false) => ("NOT REACHABLE", palette.accent_warn),
                        None => ("NOT CHECKED", dim),
                    };
                    ui.label(egui::RichText::new(txt).color(col).strong());
                });
                ui.label(
                    egui::RichText::new(&self.router_detail)
                        .size(11.0)
                        .color(dim),
                );
                ui.checkbox(
                    &mut self.speak_reply,
                    "Speak the bus's answers aloud (Gemini TTS, needs a key)",
                );
            });
        ui.add_space(8.0);

        // Engines in use: a statement of fact, not a picker.
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Speech engines in use").color(cyan));
                egui::Grid::new("settings_engines")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Speaking text:");
                        ui.label("Google Gemini 3.8 Flash TTS (cloud, needs a Gemini key)");
                        ui.end_row();
                        ui.label("Live conversation:");
                        ui.label("Gemini 4 Live or Fish Realtime (cloud, picked in the Live tab)");
                        ui.end_row();
                        ui.label("Wake word and transcription:");
                        ui.label(
                            "sherpa-onnx on this computer (no cloud, models from the Dashboard)",
                        );
                        ui.end_row();
                        ui.label("Chat dock:");
                        ui.label("The LLM picked under LLM & AI");
                        ui.end_row();
                    });
            });
        ui.add_space(8.0);

        // Keys
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("API keys").color(cyan));
                if let Some(msg) = key_row(
                    ui,
                    &palette,
                    "Gemini",
                    self.gemini_live.key_source,
                    &mut self.settings_gemini_key,
                    speak::set_key,
                ) {
                    self.gemini_live.key_source = speak::key_source();
                    self.status_msg = msg;
                }
                ui.label(
                    egui::RichText::new(
                        "For speaking text and Gemini Live. Get one at aistudio.google.com/apikey.",
                    )
                    .size(11.0)
                    .color(dim),
                );
                ui.add_space(6.0);
                if let Some(msg) = key_row(
                    ui,
                    &palette,
                    "Fish Audio",
                    speak::fish_key_source(),
                    &mut self.settings_fish_key,
                    speak::set_fish_key,
                ) {
                    self.status_msg = msg;
                }
                ui.label(
                    egui::RichText::new(
                        "Only for the Fish Realtime provider in the Live tab. Optional.",
                    )
                    .size(11.0)
                    .color(dim),
                );
            });
        ui.add_space(8.0);

        // Interface
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Interface").color(cyan));
                ui.horizontal(|ui| {
                    ui.label("Language:");
                    egui::ComboBox::from_id_salt("settings_locale")
                        .selected_text(self.locale.display_name())
                        .show_ui(ui, |ui| {
                            for l in AppLocale::all() {
                                ui.selectable_value(&mut self.locale, *l, l.display_name());
                            }
                        });
                    ui.label("Zoom:");
                    if ui
                        .add(egui::Slider::new(&mut self.ui_zoom, 0.75..=2.25).step_by(0.05))
                        .changed()
                    {
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                    }
                    ui.label(egui::RichText::new("or Ctrl + mouse wheel").size(11.0).color(dim));
                });
                ui.label(
                    egui::RichText::new(
                        "Menus and the main headings are translated; most panel text is English only.",
                    )
                    .size(11.0)
                    .color(dim),
                );
                ui.horizontal(|ui| {
                    if ui.button("Save settings").clicked() {
                        self.save_settings();
                    }
                    if ui.button("Open data folder").clicked() {
                        let dir = storage::data_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        if let Err(e) = std::process::Command::new("explorer").arg(&dir).spawn() {
                            self.status_msg = format!("Could not open {}: {e}", dir.display());
                        }
                    }
                });
            });
        ui.add_space(8.0);
        // Skin, decoration and backdrop (light and dark) from the shared craft UI kit.
        skins::skin_settings_card(ui, &mut self.skin);
    }
}
