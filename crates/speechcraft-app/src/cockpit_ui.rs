//! Audio Cockpit: the microphone as it is (level, spectrum, waveform), a speaker
//! test, and typed commands to the fleet voice bus.
//!
//! Nothing here is animated without a signal: with the microphone off the
//! displays are flat and say so.

use crate::{SpeechCraftApp, StudioScreen, VisualizerMode, QUICK_COMMANDS};
use eframe::egui::{self, Color32, Vec2};
use speechcraft_core::i18n::{self, I18nKey};
use speechcraft_core::voice_bus::{parse_timer_seconds, VoiceBusManager, VoiceBusRouteResult};
use speechcraft_dsp::{AudioRingBuffer, VadEngine};
use std::sync::{Arc, Mutex};

/// RMS (0..1) as dBFS, floored at -90.
pub fn rms_to_dbfs(rms: f32) -> f32 {
    if rms <= 0.000_03 {
        -90.0
    } else {
        20.0 * rms.log10()
    }
}

/// Meter position 0..1 for a level in dBFS, over a -60..0 dB scale.
pub fn meter_position(dbfs: f32) -> f32 {
    ((dbfs + 60.0) / 60.0).clamp(0.0, 1.0)
}

impl SpeechCraftApp {
    /// Collects a finished voice-bus call, if one is waiting. Called every frame.
    pub(crate) fn poll_bus(&mut self) {
        let Some(rx) = &self.bus_rx else { return };
        let Ok(res) = rx.try_recv() else { return };
        self.bus_rx = None;
        let transcript = self.bus_pending.take().unwrap_or_default();
        self.record_bus_result(&transcript, &res);
        self.engine.voice_bus.last_reply = Some(res.reply_spoken_text.clone());
        self.router_reachable = Some(res.handled_by != "unreachable");
    }

    fn record_bus_result(&mut self, transcript: &str, res: &VoiceBusRouteResult) {
        let reply = if res.success {
            res.reply_spoken_text.clone()
        } else {
            match &res.error_msg {
                Some(e) => format!("FAILED: {e}"),
                None => format!("FAILED: {}", res.reply_spoken_text),
            }
        };
        self.status_msg = if res.success {
            format!("Voice bus ({}) answered: {reply}", res.handled_by)
        } else {
            format!("Voice bus: {reply}")
        };
        self.dispatch_history
            .push((res.receiver.clone(), transcript.to_string(), reply));
        if self.dispatch_history.len() > 50 {
            self.dispatch_history.remove(0);
        }
    }

    /// Sends a typed command to the voice bus. The network call runs on its own
    /// thread (it can take up to ten seconds); timers are set at once, locally.
    pub(crate) fn dispatch_utterance(&mut self, utterance: &str) {
        let utterance = utterance.trim().to_string();
        if utterance.is_empty() {
            self.status_msg = "Type a command first.".to_string();
            return;
        }
        if self.bus_rx.is_some() {
            self.status_msg = "Still waiting for the previous voice-bus answer.".to_string();
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.engine.voice_bus.config.router_url = self.router_url.trim().to_string();
        let intent = self.engine.wake_coordinator.extract_intent(&utterance, now);
        let is_timer = intent.action_command.starts_with("set timer")
            || intent.action_command.starts_with("timer");
        if is_timer {
            let res = self.engine.voice_bus.route_intent(intent);
            let secs = parse_timer_seconds(&utterance).unwrap_or(0);
            self.record_bus_result(&utterance, &res);
            if secs > 0 {
                self.status_msg = format!("{} It rings in this window.", res.reply_spoken_text);
            }
            return;
        }
        let config = self.engine.voice_bus.config.clone();
        let speak = self.speak_reply && speechcraft_core::speak::key_source() != "missing";
        let (tx, rx) = std::sync::mpsc::channel();
        self.bus_rx = Some(rx);
        self.bus_pending = Some(utterance.clone());
        self.status_msg = format!("Sending to the voice bus at {}...", config.router_url);
        let _ = std::thread::Builder::new()
            .name("speechcraft-bus-dispatch".to_string())
            .spawn(move || {
                let mut bus = VoiceBusManager::new(config);
                let res = bus.route_intent(intent);
                let say = (speak && res.success && !res.reply_spoken_text.trim().is_empty())
                    .then(|| res.reply_spoken_text.clone());
                let _ = tx.send(res);
                if let Some(text) = say {
                    let req = speechcraft_core::speak::SpeakRequest {
                        text,
                        voice: None,
                        style: None,
                        model: None,
                    };
                    let _ = speechcraft_core::speak::speaker().say(&req);
                }
            });
    }

    /// Rings timers that ran out (set with "set timer 5 minutes"). Called every frame.
    pub(crate) fn poll_timers(&mut self, ctx: &egui::Context) {
        if self
            .engine
            .voice_bus
            .active_timers
            .iter()
            .all(|t| t.is_triggered)
        {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let done = self.engine.voice_bus.check_timers(now);
        if let Some(first) = done.first() {
            self.status_msg = first.clone();
            // An audible ring: three short test tones on the default output.
            let clip = self.engine.synth.synthesize(
                "ring ring ring",
                "high",
                7.0,
                1.6,
                0.2,
                0.0,
                0.2,
                -16.0,
            );
            let _ = self.engine.synth.play_samples(&clip.pcm_samples);
        }
    }

    fn stop_mic(&mut self) {
        self.engine.capture_manager.stop_capture();
        self.mic_ring = None;
        self.is_capturing_mic = false;
        self.live_rms = 0.0;
        self.live_confidence = 0.0;
        self.live_wave.clear();
        self.live_spectrum.iter_mut().for_each(|v| *v = 0.0);
        self.audio_source_note = "Microphone off".to_string();
        self.status_msg = "Microphone stopped".to_string();
    }

    fn start_mic(&mut self) {
        let dev_name = self
            .input_devices
            .get(self.selected_device_idx)
            .map(|d| d.name.as_str());
        // The capture callback writes into this buffer and the window reads the same one.
        let ring = Arc::new(Mutex::new(AudioRingBuffer::new(16_000 * 10)));
        match self
            .engine
            .capture_manager
            .start_capture(dev_name, Arc::clone(&ring))
        {
            Ok(name) => {
                self.mic_ring = Some(ring);
                self.last_polled_total = 0;
                self.is_capturing_mic = true;
                self.audio_source_note = format!("LIVE MIC - {name} (starting…)");
                self.status_msg = format!("Microphone on: '{name}'");
            }
            Err(e) => {
                self.mic_ring = None;
                self.status_msg = format!(
                    "Could not open the microphone: {e}. Check Windows Settings > Privacy > Microphone and the selected device."
                );
            }
        }
    }

    pub(crate) fn render_cockpit(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let loc = self.locale;
        let cyan = palette.accent_a;
        let gold = palette.accent_b;
        let dim = palette.text_secondary;

        // Read the capture buffer first so every widget below shows this frame's audio.
        self.poll_live_audio();

        ui.heading(i18n::t(I18nKey::Cockpit, loc));
        ui.label(
            "Check a microphone and the speakers, and send typed commands to the fleet voice bus.",
        );
        ui.add_space(4.0);
        let (badge_text, badge_color) = if self.is_capturing_mic {
            (self.audio_source_note.clone(), palette.accent_ok)
        } else {
            (
                "Microphone off - the displays stay flat until you press Start Mic.".to_string(),
                dim,
            )
        };
        ui.label(
            egui::RichText::new(badge_text)
                .monospace()
                .size(11.5)
                .color(badge_color),
        );
        ui.add_space(4.0);
        if self.is_capturing_mic || self.bus_rx.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }

        ui.horizontal(|ui| {
            for (mode, label) in [
                (VisualizerMode::Spectrum, "Spectrum"),
                (VisualizerMode::Oscilloscope, "Waveform"),
                (VisualizerMode::VuMeter, "Level"),
            ] {
                if ui.selectable_label(self.viz_mode == mode, label).clicked() {
                    self.viz_mode = mode;
                }
            }
            if self.viz_mode != VisualizerMode::VuMeter {
                ui.separator();
                ui.label("Scale:");
                ui.add(
                    egui::Slider::new(&mut self.visualizer_zoom, 0.5..=3.0)
                        .step_by(0.1)
                        .suffix("x"),
                );
            }
        });
        let dbfs = rms_to_dbfs(self.live_rms);

        egui::Frame::canvas(ui.style())
            .fill(palette.canvas)
            .stroke(egui::Stroke::new(1.5, cyan))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(ui.available_width(), 130.0));
                let painter = ui.painter();
                let rect = ui.max_rect();
                for row in 1..4 {
                    let y = rect.min.y + (rect.height() / 4.0) * row as f32;
                    painter.line_segment(
                        [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                        egui::Stroke::new(1.0, cyan.gamma_multiply(0.12)),
                    );
                }
                let zoom = self.visualizer_zoom;
                match self.viz_mode {
                    VisualizerMode::Spectrum => {
                        let n = self.live_spectrum.len().max(1);
                        let bar_width = rect.width() / n as f32;
                        for (i, &raw_mag) in self.live_spectrum.iter().enumerate() {
                            let mag = (raw_mag * zoom).clamp(0.0, 1.0);
                            let h = (mag * (rect.height() - 26.0)).max(1.0);
                            let bar_rect = egui::Rect::from_min_size(
                                egui::pos2(rect.min.x + i as f32 * bar_width, rect.max.y - h - 8.0),
                                Vec2::new((bar_width - 2.0).max(1.0), h),
                            );
                            let color = if mag > 0.82 {
                                palette.accent_warn
                            } else if mag > 0.55 {
                                gold
                            } else {
                                cyan
                            };
                            painter.rect_filled(bar_rect, 2.0, color);
                        }
                    }
                    VisualizerMode::Oscilloscope => {
                        let mid = rect.center().y;
                        let half = rect.height() * 0.45;
                        let wave = &self.live_wave;
                        let pts: Vec<egui::Pos2> = if wave.len() < 2 {
                            vec![egui::pos2(rect.min.x, mid), egui::pos2(rect.max.x, mid)]
                        } else {
                            wave.iter()
                                .enumerate()
                                .map(|(k, s)| {
                                    let t = k as f32 / (wave.len() - 1) as f32;
                                    egui::pos2(
                                        rect.min.x + t * rect.width(),
                                        mid - (s * zoom * 4.0).clamp(-1.0, 1.0) * half,
                                    )
                                })
                                .collect()
                        };
                        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.6, cyan)));
                    }
                    VisualizerMode::VuMeter => {
                        let segs = 40;
                        let lit = (meter_position(dbfs) * segs as f32).round() as usize;
                        let seg_w = rect.width() / segs as f32;
                        for s in 0..segs {
                            // The top 6 dB are red, the 12 dB below them amber.
                            let base = if s >= 36 {
                                palette.accent_warn
                            } else if s >= 28 {
                                gold
                            } else {
                                cyan
                            };
                            let c = if s < lit.min(segs) {
                                base
                            } else {
                                Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 34)
                            };
                            let r = egui::Rect::from_min_size(
                                egui::pos2(rect.min.x + s as f32 * seg_w, rect.center().y - 18.0),
                                Vec2::new((seg_w - 3.0).max(1.0), 36.0),
                            );
                            painter.rect_filled(r, 3.0, c);
                        }
                    }
                }
                let caption = match self.viz_mode {
                    VisualizerMode::Spectrum => format!(
                        "60 Hz to 8 kHz, log bands  |  scale {:.1}x",
                        self.visualizer_zoom
                    ),
                    VisualizerMode::Oscilloscope => format!(
                        "last 64 ms of the microphone  |  scale {:.1}x",
                        self.visualizer_zoom
                    ),
                    VisualizerMode::VuMeter => "-60 dBFS to 0 dBFS (RMS)".to_string(),
                };
                painter.text(
                    egui::pos2(rect.min.x + 8.0, rect.min.y + 6.0),
                    egui::Align2::LEFT_TOP,
                    caption,
                    egui::FontId::monospace(10.5),
                    dim,
                );
            });

        ui.add_space(12.0);

        // Microphone
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new(i18n::t(I18nKey::HardwareIngress, loc)).color(cyan));
                ui.horizontal(|ui| {
                    ui.label(format!("{}:", i18n::t(I18nKey::InputDevice, loc)));
                    let current = self
                        .input_devices
                        .get(self.selected_device_idx)
                        .map(|d| d.name.as_str())
                        .unwrap_or("No microphone found");
                    egui::ComboBox::from_id_salt("mic_device_selector")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for (idx, dev) in self.input_devices.iter().enumerate() {
                                let label = if dev.is_default {
                                    format!("{} (Default)", dev.name)
                                } else {
                                    dev.name.clone()
                                };
                                ui.selectable_value(&mut self.selected_device_idx, idx, label);
                            }
                        });
                    if ui.button(i18n::t(I18nKey::Refresh, loc)).clicked() {
                        self.input_devices = self.engine.capture_manager.list_input_devices();
                        self.status_msg =
                            format!("Found {} audio input device(s)", self.input_devices.len());
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let btn_text = if self.is_capturing_mic {
                        i18n::t(I18nKey::StopMic, loc)
                    } else {
                        i18n::t(I18nKey::StartMic, loc)
                    };
                    if ui.button(btn_text).clicked() {
                        if self.is_capturing_mic {
                            self.stop_mic();
                        } else {
                            self.start_mic();
                        }
                    }
                    ui.separator();
                    let voice = if !self.is_capturing_mic {
                        "mic off"
                    } else if self.live_rms >= self.vad_threshold_slider {
                        "SPEECH"
                    } else {
                        "quiet"
                    };
                    ui.label(format!("Voice activity: {voice}"));
                    ui.separator();
                    if self.is_capturing_mic {
                        ui.label(format!("Level: {dbfs:.1} dBFS"));
                    } else {
                        ui.label("Level: -");
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Speech threshold (RMS):");
                    if ui
                        .add(egui::Slider::new(
                            &mut self.vad_threshold_slider,
                            0.005..=0.2,
                        ))
                        .changed()
                    {
                        self.vad_engine = VadEngine::new(0.015, self.vad_threshold_slider);
                        self.engine.wake_coordinator.config.vad_threshold =
                            self.vad_threshold_slider.clamp(0.01, 0.99);
                    }
                    ui.label(
                        egui::RichText::new(
                            "Only this display uses it; the Local Listener has its own Silero VAD.",
                        )
                        .size(11.0)
                        .color(dim),
                    );
                });
            });

        ui.add_space(12.0);

        // Speakers
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Speakers").color(cyan));
                ui.horizontal(|ui| {
                    ui.label("Output devices:");
                    let cur_out = self
                        .output_devices
                        .get(self.selected_output_idx)
                        .map(|d| d.name.as_str())
                        .unwrap_or("None reported");
                    egui::ComboBox::from_id_salt("speaker_device_selector")
                        .selected_text(cur_out)
                        .show_ui(ui, |ui| {
                            for (idx, dev) in self.output_devices.iter().enumerate() {
                                let label = if dev.is_default {
                                    format!("{} (Default)", dev.name)
                                } else {
                                    dev.name.clone()
                                };
                                ui.selectable_value(&mut self.selected_output_idx, idx, label);
                            }
                        });
                    if ui.small_button("Refresh").clicked() {
                        self.output_devices = self.engine.synth.list_output_devices();
                        self.status_msg =
                            format!("Found {} output device(s)", self.output_devices.len());
                    }
                    if ui
                        .button("Play test tone")
                        .on_hover_text("A one-second tone on the Windows default output")
                        .clicked()
                    {
                        let clip = self
                            .engine
                            .synth
                            .synthesize("speaker test", "high", 0.0, 1.0, 0.6, 0.0, 0.5, -16.0);
                        self.status_msg = match self.engine.synth.play_samples(&clip.pcm_samples) {
                            Ok(()) => "Test tone playing on the default output.".to_string(),
                            Err(e) => format!("No sound: {e}. Check Windows Sound settings."),
                        };
                    }
                });
                ui.label(
                    egui::RichText::new(
                        "Sound always plays on the Windows default output. The device picked here is \
                         saved with the settings but not used for playback yet.",
                    )
                    .size(11.0)
                    .color(dim),
                );
            });

        ui.add_space(12.0);

        // Wake word pointer
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(egui::RichText::new("Wake word and hands-free commands").color(cyan));
                ui.label(
                    "Listening for \"hey jarvis\", transcribing the command and sending it to the \
                     voice bus happens in the Local Listener (offline sherpa-onnx models).",
                );
                if ui.button("Open Local Listener").clicked() {
                    self.current_screen = StudioScreen::LocalListener;
                }
            });

        ui.add_space(12.0);

        // Voice bus
        egui::Frame::group(ui.style())
            .fill(palette.card_fill)
            .stroke(egui::Stroke::new(1.0, palette.card_border))
            .show(ui, |ui| {
                ui.heading(
                    egui::RichText::new(i18n::t(I18nKey::VoiceCommandBusTitle, loc)).color(cyan),
                );
                ui.horizontal(|ui| {
                    ui.label("Router URL:");
                    ui.text_edit_singleline(&mut self.router_url);
                    if ui
                        .small_button("Probe")
                        .on_hover_text("Check that something listens at this address")
                        .clicked()
                    {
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
                    egui::RichText::new(format!(
                        "{} Commands typed here are posted to the fleet agent, which answers; \
                         when it is not running the call fails and says so.",
                        self.router_detail
                    ))
                    .size(11.0)
                    .color(dim),
                );
                ui.add_space(4.0);
                let busy = self.bus_rx.is_some();
                ui.horizontal(|ui| {
                    ui.label("Command:");
                    let edit = ui.text_edit_singleline(&mut self.manual_voice_command);
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let send = ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(i18n::t(I18nKey::DispatchToFleet, loc)),
                        )
                        .clicked();
                    if send || (enter && !busy) {
                        let cmd = self.manual_voice_command.clone();
                        self.dispatch_utterance(&cmd);
                    }
                    if busy {
                        ui.spinner();
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Examples:").color(gold));
                    for q in QUICK_COMMANDS {
                        if ui
                            .add_enabled(!busy, egui::Button::new(q).small())
                            .clicked()
                        {
                            self.manual_voice_command = q.to_string();
                            self.dispatch_utterance(q);
                        }
                    }
                });

                if self.dispatch_history.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Nothing sent yet in this session.")
                            .size(11.5)
                            .color(dim),
                    );
                } else {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Sent in this session")
                            .strong()
                            .color(gold),
                    );
                    egui::Grid::new("dispatch_history_grid")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            for (receiver, transcript, reply) in
                                self.dispatch_history.iter().rev().take(8)
                            {
                                ui.label(egui::RichText::new(receiver).color(cyan).monospace());
                                ui.label(transcript);
                                let failed = reply.starts_with("FAILED");
                                ui.label(egui::RichText::new(reply).color(if failed {
                                    palette.accent_warn
                                } else {
                                    palette.text_primary
                                }));
                                ui.end_row();
                            }
                        });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_map_onto_the_meter() {
        assert_eq!(rms_to_dbfs(0.0), -90.0);
        assert!((rms_to_dbfs(1.0)).abs() < 0.001);
        assert!((rms_to_dbfs(0.1) + 20.0).abs() < 0.001);
        assert_eq!(meter_position(-90.0), 0.0);
        assert_eq!(meter_position(0.0), 1.0);
        assert!((meter_position(-30.0) - 0.5).abs() < 0.001);
    }
}
