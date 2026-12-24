//! "Speak in a recorded voice": makes an offline voice from a WAV recording. The new voice
//! is one more offline voice, so Settings, Speak and the timeline use it like the others.

use crate::SpeechCraftApp;
use eframe::egui;
use speechcraft_core::speak;
use std::sync::mpsc::{channel, Receiver};

#[derive(Default)]
pub struct ClonePanel {
    name: String,
    path: String,
    /// A voice being made; it takes some seconds because it is also tried out.
    making: Option<Receiver<Result<speak::ClonedVoice, String>>>,
    message: String,
}

/// What the measured likeness means, in words. The limits come from the measurements in
/// `speechcraft_local::tts::likeness`.
pub fn likeness_text(likeness: Option<f32>) -> String {
    match likeness {
        Some(s) if s >= 0.45 => format!("It sounds like the recording (likeness {s:.2})."),
        Some(s) if s >= 0.3 => format!("It sounds a little like the recording (likeness {s:.2})."),
        Some(s) => format!(
            "It does not sound like the recording (likeness {s:.2}). Try a clearer English one."
        ),
        None => "Likeness not measured: the speaker model is not installed.".to_string(),
    }
}

impl SpeechCraftApp {
    pub(crate) fn render_clone_card(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        if let Some(done) = self.clone.making.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.clone.making = None;
            self.clone.message = match done {
                Ok(v) => {
                    self.clone.name.clear();
                    self.offline_voices_checked = None;
                    format!("Made '{}'. {}", v.id, likeness_text(v.likeness))
                }
                Err(e) => format!("No voice made: {e}"),
            };
        }
        let dropped = ui
            .ctx()
            .input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.clone.path = path.display().to_string();
        }

        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(
                    egui::RichText::new("Speak in a recorded voice").color(palette.accent_a),
                );
                ui.label(
                    "Makes an English offline voice from a WAV file with 3 to 30 seconds of clear \
                     speech. Drop the file here or paste its path.",
                );
                if !speak::can_clone() {
                    ui.label(
                        egui::RichText::new("The voice cloning model is not installed (98 MB)")
                            .color(palette.accent_warn),
                    );
                    self.local_listener.install_button(
                        ui,
                        "Install the cloning model",
                        &["vad", "speaker", "voice-clone"],
                        &mut self.status_msg,
                    );
                    return;
                }
                let busy = self.clone.making.is_some();
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.add(egui::TextEdit::singleline(&mut self.clone.name).desired_width(140.0));
                    ui.label("WAV file:");
                    ui.add(egui::TextEdit::singleline(&mut self.clone.path).desired_width(300.0));
                    let ready = !busy
                        && !self.clone.name.trim().is_empty()
                        && !self.clone.path.trim().is_empty();
                    if ui
                        .add_enabled(ready, egui::Button::new("Make voice"))
                        .clicked()
                    {
                        let (tx, rx) = channel();
                        let name = self.clone.name.clone();
                        let path = self.clone.path.trim().trim_matches('"').to_string();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(speak::clone_voice(&name, std::path::Path::new(&path)));
                            ctx.request_repaint();
                        });
                        self.clone.making = Some(rx);
                        self.clone.message.clear();
                    }
                    if busy {
                        ui.spinner();
                        ui.label("Making and trying the voice...");
                    }
                });
                let mut delete = None;
                for id in self.offline_voices.iter().filter(|v| speak::is_clone(v)) {
                    ui.horizontal(|ui| {
                        ui.strong(egui::RichText::new(id).color(palette.accent_b));
                        if ui.small_button("Delete").clicked() {
                            delete = Some(id.clone());
                        }
                    });
                }
                if let Some(id) = delete {
                    self.clone.message = if speak::remove_cloned_voice(&id) {
                        format!("Deleted '{id}' and its recording.")
                    } else {
                        format!("Could not delete '{id}'.")
                    };
                    self.offline_voices_checked = None;
                }
                if !self.clone.message.is_empty() {
                    ui.strong(&self.clone.message);
                }
                ui.label(
                    egui::RichText::new("Choose the voice under Settings > Speaking text.")
                        .size(11.0)
                        .color(palette.text_secondary),
                );
            });
    }
}

#[cfg(test)]
mod tests {
    use super::likeness_text;

    #[test]
    fn a_poor_clone_is_called_one() {
        assert!(likeness_text(Some(0.55)).starts_with("It sounds like"));
        assert!(likeness_text(Some(0.35)).contains("a little"));
        assert!(likeness_text(Some(0.2)).starts_with("It does not"));
        assert!(likeness_text(None).contains("not measured"));
    }
}
