//! Voiceprint Vault: enroll a voice from the microphone and compare later takes
//! with it.
//!
//! The comparison uses a trained speaker model (`speechcraft_core::speaker_id`). It
//! tells voices apart, but a recording of a person matches too, so it must never be
//! used to authenticate anyone. The panel says so.

use crate::{SpeechCraftApp, StudioScreen};
use eframe::egui;
use speechcraft_core::i18n::{self, I18nKey};
use speechcraft_core::Command;

/// Seconds of microphone audio an enrollment or comparison uses.
const TAKE_SECONDS: usize = 3;
const TAKE_SAMPLES: usize = 16_000 * TAKE_SECONDS;

/// A profile id from a display name: lowercase letters, digits and dashes.
pub fn profile_id_from(name: &str) -> String {
    let mut id = String::new();
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_string()
}

impl SpeechCraftApp {
    /// The newest microphone audio, if the microphone is on and has enough of it.
    fn recent_take(&self) -> Result<Vec<f32>, String> {
        let Some(ring) = self.mic_ring.clone() else {
            return Err("The microphone is off: start it in the Audio Cockpit first.".to_string());
        };
        let samples = match ring.lock() {
            Ok(g) => g.read_recent(TAKE_SAMPLES),
            Err(_) => Vec::new(),
        };
        if samples.len() < TAKE_SAMPLES {
            return Err(format!(
                "Only {:.1} s recorded so far: speak for {TAKE_SECONDS} seconds, then try again.",
                samples.len() as f32 / 16_000.0
            ));
        }
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        if rms < 0.003 {
            return Err(
                "The last seconds were silent: speak into the microphone, then try again."
                    .to_string(),
            );
        }
        Ok(samples)
    }

    pub(crate) fn render_voice_bus_vault(&mut self, ui: &mut egui::Ui) {
        // Keep the capture buffer moving while this panel is open.
        self.poll_live_audio();
        if self.is_capturing_mic {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        let palette = self.skin.palette();
        let loc = self.locale;
        let dim = palette.text_secondary;
        ui.heading(i18n::t(I18nKey::VoiceprintVault, loc));
        ui.label("Enroll a voice from the microphone and compare later takes with it.");
        ui.add_space(6.0);

        ui.label(
            egui::RichText::new(
                "The Local Listener puts the name of an enrolled voice on the commands it sends. \
                 A recording of a person matches too, so this is no lock.",
            )
            .color(dim),
        );
        if !self.speaker_model_installed {
            egui::Frame::group(ui.style())
                .fill(palette.card_fill)
                .stroke(egui::Stroke::new(1.5, palette.accent_warn))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("The speaker model is not installed (29 MB)")
                            .strong()
                            .color(palette.accent_warn),
                    );
                    self.local_listener.install_button(
                        ui,
                        "Install the speaker model",
                        &["vad", "speaker"],
                        &mut self.status_msg,
                    );
                });
        }
        ui.add_space(10.0);

        // Enroll
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Enroll a voice").color(palette.accent_a));
                if !self.is_capturing_mic {
                    ui.horizontal(|ui| {
                        ui.label("The microphone is off.");
                        if ui.button("Open Audio Cockpit").clicked() {
                            self.current_screen = StudioScreen::Cockpit;
                        }
                    });
                } else {
                    ui.label(
                        egui::RichText::new(format!(
                            "Microphone on. Speak for {TAKE_SECONDS} seconds, then press Enroll."
                        ))
                        .color(palette.accent_ok),
                    );
                }
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.vp_name)
                            .desired_width(220.0)
                            .hint_text("e.g. Sandra, desk mic"),
                    );
                    let id = profile_id_from(&self.vp_name);
                    let can =
                        self.is_capturing_mic && self.speaker_model_installed && !id.is_empty();
                    if ui
                        .add_enabled(can, egui::Button::new("Enroll last 3 seconds"))
                        .clicked()
                    {
                        match self.recent_take() {
                            Ok(samples) => {
                                let res = self.engine.dispatch(
                                    Command::EnrollVoiceprint {
                                        profile_id: id.clone(),
                                        name: self.vp_name.trim().to_string(),
                                        gender: String::new(),
                                        accent: String::new(),
                                        samples,
                                    },
                                    &self.store,
                                );
                                self.vp_result = Some(if res["success"] == true {
                                    self.vp_name.clear();
                                    format!("Enrolled '{id}'.")
                                } else {
                                    format!(
                                        "Not enrolled: {}",
                                        res["error"].as_str().unwrap_or("unknown error")
                                    )
                                });
                            }
                            Err(e) => self.vp_result = Some(e),
                        }
                    }
                });
                ui.label(
                    egui::RichText::new("Enrolling under an existing name replaces that profile.")
                        .size(11.0)
                        .color(dim),
                );
            });
        ui.add_space(10.0);

        self.render_clone_card(ui);
        ui.add_space(10.0);

        ui.heading(egui::RichText::new("Enrolled voices").color(palette.accent_a));
        if self.engine.voiceprints.is_empty() {
            ui.label(egui::RichText::new("None yet.").color(dim));
        }
        let mut compare: Option<usize> = None;
        let mut delete: Option<String> = None;
        for (i, vp) in self.engine.voiceprints.iter().enumerate() {
            egui::Frame::group(ui.style())
                .fill(palette.card_fill)
                .stroke(egui::Stroke::new(1.0, palette.card_border))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(egui::RichText::new(&vp.name).color(palette.accent_b));
                        ui.label(egui::RichText::new(&vp.profile_id).monospace().color(dim));
                        ui.separator();
                        ui.label(format!(
                            "{:.1} s of audio",
                            vp.sample_count as f32 / 16_000.0
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Delete").clicked() {
                                delete = Some(vp.profile_id.clone());
                            }
                            if ui
                                .add_enabled(
                                    self.is_capturing_mic,
                                    egui::Button::new("Compare with last 3 seconds").small(),
                                )
                                .on_disabled_hover_text("Start the microphone in the Audio Cockpit")
                                .clicked()
                            {
                                compare = Some(i);
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
        if let Some(i) = compare {
            match self.recent_take() {
                Ok(samples) => {
                    if let Some(vp) = self.engine.voiceprints.get(i) {
                        let name = vp.name.clone();
                        let res = self.engine.dispatch(
                            Command::VerifyVoiceprint {
                                profile_id: vp.profile_id.clone(),
                                samples,
                            },
                            &self.store,
                        );
                        self.vp_result = Some(if res["success"] == true {
                            format!(
                                "{} '{name}' (score {:.2}, same voice from {:.2}).",
                                if res["is_match"] == true {
                                    "Sounds like"
                                } else {
                                    "Does not sound like"
                                },
                                res["similarity"].as_f64().unwrap_or(0.0),
                                res["threshold"].as_f64().unwrap_or(0.0)
                            )
                        } else {
                            format!(
                                "Not compared: {}",
                                res["error"].as_str().unwrap_or("unknown error")
                            )
                        });
                    }
                }
                Err(e) => self.vp_result = Some(e),
            }
        }
        if let Some(id) = delete {
            let res = self.engine.dispatch(
                Command::RemoveVoiceprint {
                    profile_id: id.clone(),
                },
                &self.store,
            );
            self.vp_result = Some(if res["success"] == true {
                format!("Deleted '{id}'.")
            } else {
                format!(
                    "Not deleted: {}",
                    res["error"].as_str().unwrap_or("unknown error")
                )
            });
        }
        if let Some(msg) = &self.vp_result {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(msg)
                    .strong()
                    .color(palette.text_primary),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::profile_id_from;

    #[test]
    fn names_become_ids() {
        assert_eq!(profile_id_from("  Sandra, desk mic "), "sandra-desk-mic");
        assert_eq!(profile_id_from("!!!"), "");
        assert_eq!(profile_id_from("A  B"), "a-b");
    }
}
