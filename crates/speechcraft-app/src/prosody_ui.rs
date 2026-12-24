//! Prosody Sculptor: five sliders that become a style instruction for Gemini TTS.
//!
//! Gemini takes its delivery from a plain-language style line, so the sliders are
//! translated into words (shown on screen, nothing hidden). The same values also
//! shape the offline test tone, which is a tone and not a voice.

use crate::{SpeechCraftApp, PROSODY_PRESETS};
use eframe::egui;
use speechcraft_core::i18n::{self, I18nKey};
use speechcraft_core::speak::{self, SpeakRequest};

/// The style line sent to Gemini for these slider values.
pub fn prosody_style(pitch: f32, rate: f32, warmth: f32, breathiness: f32, gravity: f32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    parts.push(if pitch <= -6.0 {
        "very low-pitched"
    } else if pitch <= -2.0 {
        "low-pitched"
    } else if pitch >= 6.0 {
        "very high-pitched"
    } else if pitch >= 2.0 {
        "slightly high-pitched"
    } else {
        "natural pitch"
    });
    parts.push(if rate <= 0.7 {
        "very slow"
    } else if rate <= 0.9 {
        "slow, unhurried"
    } else if rate >= 1.5 {
        "very fast"
    } else if rate >= 1.15 {
        "brisk"
    } else {
        "moderate pace"
    });
    if warmth >= 0.65 {
        parts.push("warm and friendly");
    } else if warmth <= 0.3 {
        parts.push("cool and neutral");
    }
    if breathiness >= 0.7 {
        parts.push("breathy, close to a whisper");
    } else if breathiness >= 0.4 {
        parts.push("soft and slightly breathy");
    }
    if gravity >= 0.75 {
        parts.push("grave and authoritative");
    } else if gravity >= 0.5 {
        parts.push("calm and assured");
    } else if gravity <= 0.25 {
        parts.push("light and casual");
    }
    parts.join(", ")
}

impl SpeechCraftApp {
    pub(crate) fn render_prosody_sculptor(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.prosody_rx {
            if let Ok(msg) = rx.try_recv() {
                self.prosody_rx = None;
                self.status_msg = msg;
            }
        }
        let busy = self.prosody_rx.is_some();
        if busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        let palette = self.skin.palette();
        let dim = palette.text_secondary;
        let loc = self.locale;
        ui.heading(i18n::t(I18nKey::ProsodySculptor, loc));
        ui.label(
            "Shape how a sentence is delivered. The sliders become a style line for Gemini TTS; \
             you can read and copy it below.",
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Presets:").color(palette.accent_b));
            for (name, p, r, w, b, g) in PROSODY_PRESETS {
                if ui.button(name).clicked() {
                    self.pitch_val = p;
                    self.rate_val = r;
                    self.warmth_val = w;
                    self.breathiness_val = b;
                    self.gravity_val = g;
                    self.status_msg = format!("Preset loaded: {name}");
                }
            }
        });
        ui.add_space(8.0);

        egui::Grid::new("prosody_grid")
            .num_columns(2)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.label("Pitch (semitones):");
                ui.add(egui::Slider::new(&mut self.pitch_val, -12.0..=12.0).suffix(" st"));
                ui.end_row();
                ui.label("Pace:");
                ui.add(egui::Slider::new(&mut self.rate_val, 0.5..=2.0).suffix("x"));
                ui.end_row();
                ui.label("Warmth:");
                ui.add(egui::Slider::new(&mut self.warmth_val, 0.0..=1.0));
                ui.end_row();
                ui.label("Breathiness:");
                ui.add(egui::Slider::new(&mut self.breathiness_val, 0.0..=1.0));
                ui.end_row();
                ui.label("Gravity (authority):");
                ui.add(egui::Slider::new(&mut self.gravity_val, 0.0..=1.0));
                ui.end_row();
            });

        let style = prosody_style(
            self.pitch_val,
            self.rate_val,
            self.warmth_val,
            self.breathiness_val,
            self.gravity_val,
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Style line:").color(palette.accent_a));
            ui.label(egui::RichText::new(&style).italics());
            if ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(style.clone());
                self.status_msg = "Style line copied".to_string();
            }
            if ui
                .small_button("Use in Timeline")
                .on_hover_text("Sets the Spoken Timeline's style to this line")
                .clicked()
            {
                self.timeline_style = style.clone();
                self.status_msg = "Timeline style set from the sliders".to_string();
            }
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label("Voice:");
            let cur = speak::VOICES
                .get(self.timeline_voice_idx)
                .map(|v| format!("{} ({})", v.name, v.character))
                .unwrap_or_else(|| speak::DEFAULT_VOICE.to_string());
            egui::ComboBox::from_id_salt("prosody_gemini_voice")
                .selected_text(cur)
                .show_ui(ui, |ui| {
                    for (i, v) in speak::VOICES.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.timeline_voice_idx,
                            i,
                            format!("{} - {} ({})", v.name, v.gender, v.character),
                        );
                    }
                });
        });
        ui.label("Sentence to try:");
        ui.add(
            egui::TextEdit::multiline(&mut self.preview_text)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);

        let key_missing = !self.can_speak();
        let offline = self.effective_engine() == speechcraft_core::SpeechEngine::Local;
        ui.horizontal(|ui| {
            let can_speak = !busy && !key_missing && !self.preview_text.trim().is_empty();
            if ui
                .add_enabled(
                    can_speak,
                    egui::Button::new(i18n::t(I18nKey::SpeakText, loc)),
                )
                .on_disabled_hover_text(if key_missing {
                    "Needs a Gemini API key (Settings)"
                } else {
                    "Type a sentence first"
                })
                .clicked()
            {
                let voice = speak::VOICES
                    .get(self.timeline_voice_idx)
                    .map(|v| v.name.to_string())
                    .unwrap_or_else(|| speak::DEFAULT_VOICE.to_string());
                let req = SpeakRequest {
                    text: self.preview_text.trim().to_string(),
                    voice: Some(voice.clone()),
                    style: Some(style.clone()),
                    model: None,
                    // The offline voice has no style line; it follows the rate slider.
                    speed: Some(self.rate_val),
                    engine: None,
                };
                let (tx, rx) = std::sync::mpsc::channel();
                self.prosody_rx = Some(rx);
                self.status_msg = format!("Asking Gemini TTS ({voice})...");
                let _ = std::thread::Builder::new()
                    .name("speechcraft-prosody-speak".to_string())
                    .spawn(move || {
                        let msg = match speak::speaker().say(&req) {
                            Ok(v) => format!(
                                "Spoken with {voice} ({:.1} s)",
                                v["seconds"].as_f64().unwrap_or(0.0)
                            ),
                            Err(e) => format!("Gemini TTS failed: {e}"),
                        };
                        let _ = tx.send(msg);
                    });
            }
            if ui.button("Stop").clicked() {
                speak::speaker().stop();
            }
            if busy {
                ui.spinner();
            }
            ui.separator();
            if ui
                .button("Play test tone")
                .on_hover_text("An offline tone shaped by the sliders. It is a tone, not a voice.")
                .clicked()
            {
                let clip = self.engine.synth.synthesize(
                    &self.preview_text,
                    "high",
                    self.pitch_val,
                    self.rate_val,
                    self.warmth_val,
                    self.breathiness_val,
                    self.gravity_val,
                    -16.0,
                );
                self.status_msg = match self.engine.synth.play_samples(&clip.pcm_samples) {
                    Ok(()) => format!(
                        "Test tone: {:.1} s at {:.1} LUFS (a tone, not speech)",
                        clip.duration_ms as f32 / 1000.0,
                        clip.integrated_lufs
                    ),
                    Err(e) => format!("No sound: {e}"),
                };
            }
        });
        if key_missing {
            ui.colored_label(
                palette.accent_warn,
                "Nothing can speak yet: add a Gemini key or install an offline voice in Settings.",
            );
        } else if offline {
            ui.label(
                egui::RichText::new(
                    "The offline voice is in use. It follows the rate slider only; pitch, warmth, \
                     breathiness and gravity need Gemini.",
                )
                .color(palette.text_secondary),
            );
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                "Gemini follows the style line loosely: it is an instruction to a voice actor, not a \
                 pitch shifter. Exact semitones and rates are not guaranteed.",
            )
            .size(11.0)
            .color(dim),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::prosody_style;

    #[test]
    fn sliders_become_words() {
        assert_eq!(
            prosody_style(0.0, 1.0, 0.5, 0.1, 0.4),
            "natural pitch, moderate pace"
        );
        let s = prosody_style(-8.0, 0.6, 0.9, 0.8, 0.9);
        assert!(s.contains("very low-pitched"));
        assert!(s.contains("very slow"));
        assert!(s.contains("warm"));
        assert!(s.contains("whisper"));
        assert!(s.contains("authoritative"));
    }
}
