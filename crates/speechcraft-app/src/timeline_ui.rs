//! Spoken Timeline: a list of paragraphs, each with a voice, that is spoken
//! with Gemini TTS and exported as one loudness-normalised WAV.
//!
//! The list is saved after every change. Durations are reading-time estimates
//! until an export has measured them.

use crate::SpeechCraftApp;
use eframe::egui;
use speechcraft_core::i18n::{self, I18nKey};
use speechcraft_core::speak::{self, SpeakRequest};
use speechcraft_core::Command;
use speechcraft_dsp::loudness;
use std::path::PathBuf;

/// Programme loudness the export is normalised to (podcast and audiobook practice).
pub const EXPORT_TARGET_LUFS: f32 = -16.0;
/// Sample-peak ceiling of the export, in dBFS.
pub const EXPORT_CEILING_DB: f32 = -1.0;
/// Silence between two paragraphs, in milliseconds.
const PARAGRAPH_PAUSE_MS: u32 = 350;

/// What a timeline worker thread reports back.
pub enum TimelineMsg {
    Status(String),
    Exported {
        path: PathBuf,
        summary: String,
        /// Measured length of each paragraph, in milliseconds.
        durations_ms: Vec<u64>,
    },
}

/// One paragraph handed to the export thread.
struct ExportPart {
    text: String,
    voice: String,
}

/// Normalises and writes the mix. Returns the path and a one-line summary.
fn write_master(
    mut samples: Vec<f32>,
    sample_rate: u32,
    what: &str,
) -> Result<(PathBuf, String), String> {
    if samples.is_empty() {
        return Err("nothing to export".to_string());
    }
    let n = loudness::normalize(
        &mut samples,
        sample_rate,
        EXPORT_TARGET_LUFS,
        EXPORT_CEILING_DB,
    );
    let dir = speechcraft_core::storage::exports_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let path = dir.join(format!("timeline_{stamp}.wav"));
    let wav = speechcraft_dsp::AcousticSynthesizer::export_wav_bytes(&samples, sample_rate);
    std::fs::write(&path, &wav).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let secs = samples.len() as f32 / sample_rate.max(1) as f32;
    let limited = if n.peak_limited {
        " (gain held back by the peak ceiling)"
    } else {
        ""
    };
    Ok((
        path.clone(),
        format!(
            "Exported {what}: {} - {secs:.1} s, {:.1} LUFS (was {:.1}), true peak {:.1} dBTP (4x oversampled), sample peak {:.1} dBFS{limited}",
            path.display(),
            n.after_lufs,
            n.before_lufs,
            n.true_peak_db,
            n.peak_db
        ),
    ))
}

impl SpeechCraftApp {
    fn timeline_voice(&self) -> String {
        speak::VOICES
            .get(self.timeline_voice_idx)
            .map(|v| v.name.to_string())
            .unwrap_or_else(|| speak::DEFAULT_VOICE.to_string())
    }

    /// The voice a paragraph is spoken with: its own when that is a Gemini voice,
    /// else the one selected at the top.
    fn voice_for(&self, speaker_id: &str) -> String {
        if speak::voice(speaker_id).is_some() {
            speaker_id.to_string()
        } else {
            self.timeline_voice()
        }
    }

    fn timeline_style_opt(&self) -> Option<String> {
        let s = self.timeline_style.trim();
        (!s.is_empty()).then(|| s.to_string())
    }

    fn poll_timeline(&mut self) {
        let Some(rx) = &self.timeline_rx else { return };
        let Ok(msg) = rx.try_recv() else { return };
        self.timeline_rx = None;
        match msg {
            TimelineMsg::Status(s) => self.status_msg = s,
            TimelineMsg::Exported {
                path,
                summary,
                durations_ms,
            } => {
                if durations_ms.len() == self.engine.timeline.len() {
                    for (item, ms) in self.engine.timeline.iter_mut().zip(durations_ms) {
                        item.audio_duration_ms = ms;
                        item.is_rendered = true;
                    }
                    if let Some(e) = self.engine.save_timeline() {
                        self.status_msg = format!("{summary} (timeline not saved: {e})");
                        self.last_export = Some(path);
                        return;
                    }
                }
                self.status_msg = summary;
                self.last_export = Some(path);
            }
        }
    }

    /// Speaks every paragraph with Gemini and writes one normalised WAV to
    /// `Documents\SpeechCraft`. Also reached from File > Export.
    pub(crate) fn start_timeline_export(&mut self) {
        if self.timeline_rx.is_some() {
            self.status_msg = "An export or playback is already running.".to_string();
            return;
        }
        if self.engine.timeline.is_empty() {
            self.status_msg = "The timeline is empty: add a paragraph first.".to_string();
            return;
        }
        if !self.timeline_use_gemini_tts {
            // Test tones: quick enough to render here.
            let mut total = Vec::new();
            for item in &self.engine.timeline {
                let clip = self.engine.synth.synthesize(
                    &item.raw_text,
                    "high",
                    item.prosody.pitch_semitones,
                    item.prosody.rate_multiplier,
                    item.prosody.warmth,
                    item.prosody.breathiness,
                    item.prosody.gravity,
                    EXPORT_TARGET_LUFS,
                );
                total.extend_from_slice(&clip.pcm_samples);
            }
            match write_master(
                total,
                speechcraft_dsp::SAMPLE_RATE_16K,
                "test tones (not speech)",
            ) {
                Ok((path, summary)) => {
                    self.status_msg = summary;
                    self.last_export = Some(path);
                }
                Err(e) => self.status_msg = format!("Export failed: {e}"),
            }
            return;
        }
        if !self.can_speak() {
            self.status_msg =
                "Nothing can speak yet: add a Gemini key or install an offline voice in Settings, or switch to Test tone."
                    .to_string();
            return;
        }
        let parts: Vec<ExportPart> = self
            .engine
            .timeline
            .iter()
            .map(|item| ExportPart {
                text: item.raw_text.clone(),
                voice: self.voice_for(&item.speaker_voice_id),
            })
            .collect();
        let style = self.timeline_style_opt();
        let (tx, rx) = std::sync::mpsc::channel();
        self.timeline_rx = Some(rx);
        self.status_msg = format!(
            "Speaking {} paragraph(s) with {}...",
            parts.len(),
            self.speech_engine_label()
        );
        let _ = std::thread::Builder::new()
            .name("speechcraft-timeline-export".to_string())
            .spawn(move || {
                let mut total: Vec<f32> = Vec::new();
                let mut rate = 0u32;
                let mut durations = Vec::with_capacity(parts.len());
                for (idx, part) in parts.iter().enumerate() {
                    let req = SpeakRequest {
                        text: part.text.clone(),
                        voice: Some(part.voice.clone()),
                        style: style.clone(),
                        model: None,
                        ..Default::default()
                    };
                    match speak::synthesize(&req) {
                        Ok(speech) => {
                            if rate == 0 {
                                rate = speech.sample_rate.max(1);
                            } else if speech.sample_rate != rate {
                                let _ = tx.send(TimelineMsg::Status(format!(
                                    "Export stopped: paragraph #{} came back at {} Hz, the others at {rate} Hz.",
                                    idx + 1,
                                    speech.sample_rate
                                )));
                                return;
                            }
                            durations.push(speech.samples.len() as u64 * 1000 / rate as u64);
                            total.extend_from_slice(&speech.samples);
                            if idx + 1 < parts.len() {
                                let pause = (rate as u64 * PARAGRAPH_PAUSE_MS as u64 / 1000) as usize;
                                total.resize(total.len() + pause, 0.0);
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(TimelineMsg::Status(format!(
                                "Export stopped at paragraph #{}: {e}. Nothing was written.",
                                idx + 1
                            )));
                            return;
                        }
                    }
                }
                let msg = match write_master(total, rate, &format!("{} paragraph(s)", parts.len())) {
                    Ok((path, summary)) => TimelineMsg::Exported {
                        path,
                        summary,
                        durations_ms: durations,
                    },
                    Err(e) => TimelineMsg::Status(format!("Export failed: {e}")),
                };
                let _ = tx.send(msg);
            });
    }

    fn play_timeline_item(&mut self, i: usize) {
        let Some(item) = self.engine.timeline.get(i) else {
            return;
        };
        if !self.timeline_use_gemini_tts {
            let clip = self.engine.synth.synthesize(
                &item.raw_text,
                "high",
                item.prosody.pitch_semitones,
                item.prosody.rate_multiplier,
                item.prosody.warmth,
                item.prosody.breathiness,
                item.prosody.gravity,
                EXPORT_TARGET_LUFS,
            );
            self.status_msg = match self.engine.synth.play_samples(&clip.pcm_samples) {
                Ok(()) => format!("Paragraph #{}: test tone playing (not speech).", i + 1),
                Err(e) => format!("No sound: {e}"),
            };
            return;
        }
        if !self.can_speak() {
            self.status_msg =
                "Nothing can speak yet: add a Gemini key or install an offline voice in Settings."
                    .to_string();
            return;
        }
        let voice = self.voice_for(&item.speaker_voice_id);
        let req = SpeakRequest {
            text: item.raw_text.clone(),
            voice: Some(voice.clone()),
            style: self.timeline_style_opt(),
            model: None,
            ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.timeline_rx = Some(rx);
        self.status_msg = format!("Paragraph #{}: asking Gemini TTS ({voice})...", i + 1);
        let _ = std::thread::Builder::new()
            .name("speechcraft-timeline-play".to_string())
            .spawn(move || {
                let msg = match speak::speaker().say(&req) {
                    Ok(v) => format!(
                        "Paragraph #{} spoken ({voice}, {:.1} s)",
                        i + 1,
                        v["seconds"].as_f64().unwrap_or(0.0)
                    ),
                    Err(e) => format!("Paragraph #{} failed: {e}", i + 1),
                };
                let _ = tx.send(TimelineMsg::Status(msg));
            });
    }

    pub(crate) fn render_spoken_timeline(&mut self, ui: &mut egui::Ui) {
        self.poll_timeline();
        let busy = self.timeline_rx.is_some();
        if busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        let palette = self.skin.palette();
        let loc = self.locale;
        let dim = palette.text_secondary;
        let key_missing = !self.can_speak();
        let speech_label = self.speech_engine_label();

        ui.heading(i18n::t(I18nKey::SpokenTimeline, loc));
        ui.label(
            "Write narration paragraph by paragraph, give each a voice, listen, and export one WAV \
             at -16 LUFS. The list is saved as you go.",
        );
        ui.add_space(8.0);

        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(egui::RichText::new("Engine:").color(palette.accent_a));
                    ui.selectable_value(&mut self.timeline_use_gemini_tts, true, speech_label)
                        .on_hover_text("The speech engine chosen in Settings");
                    ui.selectable_value(&mut self.timeline_use_gemini_tts, false, "Test tone")
                        .on_hover_text("A tone as long as the text. Not speech: for checking levels offline.");
                    if self.timeline_use_gemini_tts {
                        ui.separator();
                        ui.label("Voice for new paragraphs:");
                        let cur = speak::VOICES
                            .get(self.timeline_voice_idx)
                            .map(|v| format!("{} ({})", v.name, v.character))
                            .unwrap_or_else(|| speak::DEFAULT_VOICE.to_string());
                        egui::ComboBox::from_id_salt("timeline_gemini_voice")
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
                        ui.label("Style:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.timeline_style)
                                .desired_width(230.0)
                                .hint_text("e.g. warm, slow, dramatic"),
                        );
                    }
                    if busy {
                        ui.spinner();
                        ui.label("Working...");
                    }
                });
                if self.timeline_use_gemini_tts && key_missing {
                    ui.colored_label(
                        palette.accent_warn,
                        "Nothing can speak yet: Play and Export need a Gemini key or an offline voice (Settings), or use Test tone.",
                    );
                }
            });
        ui.add_space(8.0);

        // New paragraph
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.new_paragraph_text)
                    .desired_rows(2)
                    .desired_width((ui.available_width() - 150.0).max(200.0))
                    .hint_text("Type or paste a paragraph of narration"),
            );
            let can_add = !self.new_paragraph_text.trim().is_empty();
            if ui
                .add_enabled(can_add, egui::Button::new("Add paragraph"))
                .clicked()
            {
                let res = self.engine.dispatch(
                    Command::AddTimelineItem {
                        text: self.new_paragraph_text.clone(),
                        speaker_id: self.timeline_voice(),
                    },
                    &self.store,
                );
                if res["success"] == true {
                    self.new_paragraph_text.clear();
                    self.status_msg = format!("Paragraph #{} added", self.engine.timeline.len());
                } else {
                    self.status_msg = format!(
                        "Not added: {}",
                        res["error"].as_str().unwrap_or("unknown error")
                    );
                }
            }
        });
        ui.add_space(8.0);

        if self.engine.timeline.is_empty() {
            egui::Frame::group(ui.style())
                .fill(palette.card_fill)
                .stroke(egui::Stroke::new(1.0, palette.card_border))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("No paragraphs yet.")
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Add the first one above. Each paragraph keeps the voice that was selected when it was added.",
                        )
                        .color(dim),
                    );
                });
        }

        enum Act {
            Play(usize),
            Up(usize),
            Down(usize),
            Delete(usize),
            Edit(usize),
            SaveEdit,
            CancelEdit,
        }
        let mut act: Option<Act> = None;
        let count = self.engine.timeline.len();
        let total_ms: u64 = self
            .engine
            .timeline
            .iter()
            .map(|i| i.audio_duration_ms)
            .sum();
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - 70.0).max(160.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, item) in self.engine.timeline.iter().enumerate() {
                    egui::Frame::group(ui.style())
                        .fill(palette.card_fill)
                        .stroke(egui::Stroke::new(1.0, palette.card_border))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(
                                    egui::RichText::new(format!("#{:02}", i + 1))
                                        .color(palette.accent_a),
                                );
                                ui.label(format!("Voice: {}", item.speaker_voice_id));
                                ui.separator();
                                let secs = item.audio_duration_ms as f32 / 1000.0;
                                if item.is_rendered {
                                    ui.label(format!("{secs:.1} s"));
                                } else {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "about {secs:.0} s (estimate)"
                                        ))
                                        .color(dim),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Delete").clicked() {
                                            act = Some(Act::Delete(i));
                                        }
                                        if ui
                                            .add_enabled(
                                                i + 1 < count,
                                                egui::Button::new("Down").small(),
                                            )
                                            .clicked()
                                        {
                                            act = Some(Act::Down(i));
                                        }
                                        if ui
                                            .add_enabled(i > 0, egui::Button::new("Up").small())
                                            .clicked()
                                        {
                                            act = Some(Act::Up(i));
                                        }
                                        if ui.small_button("Edit").clicked() {
                                            act = Some(Act::Edit(i));
                                        }
                                        if ui
                                            .add_enabled(!busy, egui::Button::new("Play").small())
                                            .clicked()
                                        {
                                            act = Some(Act::Play(i));
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            match &mut self.timeline_edit {
                                Some((idx, text)) if *idx == i => {
                                    ui.add(
                                        egui::TextEdit::multiline(text)
                                            .desired_rows(3)
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("Save").clicked() {
                                            act = Some(Act::SaveEdit);
                                        }
                                        if ui.button("Cancel").clicked() {
                                            act = Some(Act::CancelEdit);
                                        }
                                    });
                                }
                                _ => {
                                    ui.label(
                                        egui::RichText::new(&item.raw_text)
                                            .color(palette.text_primary),
                                    );
                                }
                            }
                        });
                    ui.add_space(6.0);
                }
            });

        match act {
            Some(Act::Play(i)) => self.play_timeline_item(i),
            Some(Act::Up(i)) => {
                let _ = self.engine.dispatch(
                    Command::MoveTimelineItem { index: i, up: true },
                    &self.store,
                );
                self.timeline_edit = None;
            }
            Some(Act::Down(i)) => {
                let _ = self.engine.dispatch(
                    Command::MoveTimelineItem {
                        index: i,
                        up: false,
                    },
                    &self.store,
                );
                self.timeline_edit = None;
            }
            Some(Act::Delete(i)) => {
                let _ = self
                    .engine
                    .dispatch(Command::RemoveTimelineItem { index: i }, &self.store);
                self.timeline_edit = None;
                self.status_msg = format!("Paragraph #{} deleted", i + 1);
            }
            Some(Act::Edit(i)) => {
                if let Some(item) = self.engine.timeline.get(i) {
                    self.timeline_edit = Some((i, item.raw_text.clone()));
                }
            }
            Some(Act::SaveEdit) => {
                if let Some((i, text)) = self.timeline_edit.take() {
                    let text = text.trim().to_string();
                    if text.is_empty() {
                        self.status_msg =
                            "An empty paragraph was not saved: use Delete to remove it."
                                .to_string();
                    } else if let Some(item) = self.engine.timeline.get_mut(i) {
                        item.audio_duration_ms =
                            speechcraft_core::dispatch::estimate_duration_ms(&text);
                        item.is_rendered = false;
                        item.raw_text = text;
                        self.status_msg = match self.engine.save_timeline() {
                            Some(e) => format!("Changed, but not saved: {e}"),
                            None => format!("Paragraph #{} changed", i + 1),
                        };
                    }
                }
            }
            Some(Act::CancelEdit) => self.timeline_edit = None,
            None => {}
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && count > 0,
                    egui::Button::new(i18n::t(I18nKey::ExportBroadcastMaster, loc)),
                )
                .on_hover_text("One WAV, normalised to -16 LUFS with a -1 dBFS peak ceiling")
                .clicked()
            {
                self.start_timeline_export();
            }
            if ui.button("Open export folder").clicked() {
                let dir = speechcraft_core::storage::exports_dir();
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = std::process::Command::new("explorer").arg(&dir).spawn() {
                    self.status_msg = format!("Could not open {}: {e}", dir.display());
                }
            }
            if count > 0 {
                ui.label(
                    egui::RichText::new(format!(
                        "{count} paragraph(s), about {:.0} s",
                        total_ms as f32 / 1000.0
                    ))
                    .color(dim),
                );
            }
        });
        if let Some(path) = &self.last_export {
            ui.label(
                egui::RichText::new(format!("Last export: {}", path.display()))
                    .size(11.5)
                    .color(dim),
            );
        }
    }
}
