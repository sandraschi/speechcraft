//! Local sherpa-onnx Wake + Silero VAD + STT + Fleet Voice Bus tab.
//!
//! Drives the real in-process `speechcraft_core::listen` engine (Parakeet TDT v3
//! / SenseVoice + Silero VAD + KWS) and real `POST /api/voice/intent` dispatch
//! to `fleet-agent` on port 10996.

use craft_biz_ui::skins::SkinPalette;
use eframe::egui;
use speechcraft_core::listen::{
    model_inventory, model_root, post_intent, run_with_callback, BusIntent, ListenConfig,
    ModelInventory, SttEngine, Transcriber, DEFAULT_ROUTER_URL,
};
use speechcraft_core::live::mic;
use speechcraft_dsp::InputDeviceInfo;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct SharedEvents {
    lines: Vec<String>,
    running: bool,
    downloading: bool,
    download_done: bool,
    last_error: Option<String>,
    /// The command as understood so far; the final text once it is over.
    hearing: String,
}

pub struct LocalListenerPanel {
    pub inventory: ModelInventory,
    pub engine: SttEngine,
    /// Language of the text shown while speaking; empty for none.
    pub partial: String,
    pub wake_phrase: String,
    pub emergency_phrase: String,
    pub router_url: String,
    pub greeting: String,
    pub speak_replies: bool,
    pub selected_mic: Option<String>,
    pub test_transcript: String,
    pub transcribe_path: String,
    pub transcribe_output: String,
    pub transcribe_meta: String,
    transcribe_rx: Option<Receiver<Result<(String, String), String>>>,

    stop_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedEvents>>,
}

impl Default for LocalListenerPanel {
    fn default() -> Self {
        let root = model_root();
        let inventory = model_inventory(&root);
        let partial = inventory.partial.first().cloned().unwrap_or_default();
        Self {
            inventory,
            engine: SttEngine::Parakeet,
            partial,
            wake_phrase: "hey jarvis".to_string(),
            emergency_phrase: "stop all robots".to_string(),
            router_url: DEFAULT_ROUTER_URL.to_string(),
            greeting: "Yes?".to_string(),
            speak_replies: true,
            selected_mic: None,
            test_transcript: "fritz gpu status".to_string(),
            transcribe_path: String::new(),
            transcribe_output: String::new(),
            transcribe_meta: String::new(),
            transcribe_rx: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            shared: Arc::new(Mutex::new(SharedEvents::default())),
        }
    }
}

impl LocalListenerPanel {
    fn push_event(shared: &Arc<Mutex<SharedEvents>>, line: String) {
        let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
        s.lines.push(line);
        if s.lines.len() > 200 {
            s.lines.remove(0);
        }
    }

    pub fn models_missing(&self) -> bool {
        !(self.inventory.wake && self.inventory.vad && self.inventory.parakeet)
    }

    pub fn is_downloading(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .downloading
    }

    /// Downloads and unpacks the sherpa-onnx models into `model_root()` on a
    /// background thread (zero terminal required, works from installed exe).
    pub fn start_model_download(&mut self, include_sense_voice: bool, status_msg: &mut String) {
        let mut ids = vec!["vad", "kws", "parakeet"];
        if include_sense_voice {
            ids.push("sensevoice");
        }
        self.start_download(ids, status_msg);
    }

    /// Downloads the offline voice `voice-en` (about 65 MB) and its lexicon (6 MB).
    pub fn start_voice_download(&mut self, id: &'static str, status_msg: &mut String) {
        self.start_download(vec![id, "lexicon-en"], status_msg);
    }

    /// A button that installs models, for a card whose model is missing. Shows the running
    /// download or the last error instead of failing silently.
    pub fn install_button(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        ids: &[&'static str],
        status_msg: &mut String,
    ) {
        let (busy, error) = {
            let s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            (s.downloading, s.last_error.clone())
        };
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                self.start_download(ids.to_vec(), status_msg);
            }
            if busy {
                ui.spinner();
                ui.label("Downloading...");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            } else if let Some(e) = error {
                ui.label(e);
            }
        });
    }

    fn start_download(&mut self, ids: Vec<&'static str>, status_msg: &mut String) {
        {
            let mut s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            if s.downloading {
                return;
            }
            s.downloading = true;
            s.download_done = false;
            s.last_error = None;
        }
        let root = model_root();
        let shared = Arc::clone(&self.shared);
        *status_msg = format!("Downloading {} to {}...", ids.join(", "), root.display());
        Self::push_event(
            &shared,
            format!("[download] Starting model install into {}", root.display()),
        );

        let _ = std::thread::Builder::new()
            .name("speechcraft-model-downloader".to_string())
            .spawn(move || {
                let res = download_models_blocking(&root, &ids, |msg| {
                    Self::push_event(&shared, format!("[download] {msg}"));
                });
                let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
                s.downloading = false;
                s.download_done = true;
                match res {
                    Ok(()) => {
                        s.lines
                            .push("[download] Everything requested is installed and ready.".into());
                    }
                    Err(e) => {
                        s.last_error = Some(e.clone());
                        s.lines.push(format!("[download-error] {e}"));
                    }
                }
            });
    }

    /// True while the wake-word listener thread runs.
    pub fn is_listening(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .running
    }

    fn models_ready(&self) -> bool {
        self.inventory.wake
            && self.inventory.vad
            && match self.engine {
                SttEngine::Parakeet => self.inventory.parakeet,
                SttEngine::SenseVoice => self.inventory.sense_voice,
                SttEngine::CohereTranscribe => self.inventory.cohere_transcribe,
            }
    }

    /// Voice Bus > Start Listening: starts the listener with the panel's settings,
    /// or says what is missing.
    pub fn start_from_menu(&mut self, input_devices: &[InputDeviceInfo], status_msg: &mut String) {
        if input_devices.is_empty() {
            *status_msg = "No microphone found: connect one and try again.".to_string();
        } else if !self.models_ready() {
            *status_msg =
                "The local speech models are not installed yet: use Install on this page."
                    .to_string();
        } else {
            self.start_listener(status_msg);
        }
    }

    /// Voice Bus > Stop Listening.
    pub fn stop_from_menu(&mut self, status_msg: &mut String) {
        self.stop_flag.store(true, Ordering::SeqCst);
        *status_msg = "Stopping the local listener...".to_string();
    }

    fn start_listener(&mut self, status_msg: &mut String) {
        {
            let mut s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            if s.running {
                return;
            }
            s.running = true;
            s.last_error = None;
            s.hearing.clear();
        }
        self.stop_flag.store(false, Ordering::SeqCst);

        let cfg = ListenConfig {
            wake: vec![self.wake_phrase.trim().to_string()],
            emergency: vec![self.emergency_phrase.trim().to_string()],
            router_url: self.router_url.trim().to_string(),
            greeting: self.greeting.clone(),
            speak_replies: self.speak_replies,
            engine: self.engine,
            partial: self.partial.clone(),
            mic: self.selected_mic.clone(),
            ..ListenConfig::default()
        };
        let stop = Arc::clone(&self.stop_flag);
        let shared = Arc::clone(&self.shared);
        *status_msg = "Starting local sherpa-onnx listener...".to_string();

        let _ = std::thread::Builder::new()
            .name("speechcraft-local-listener".to_string())
            .spawn(move || {
                let shared_cb = Arc::clone(&shared);
                let res = run_with_callback(cfg, &stop, move |v| {
                    let ev = v["event"].as_str().unwrap_or("event");
                    if let Some(text) = v["text"]
                        .as_str()
                        .filter(|_| matches!(ev, "partial" | "heard"))
                    {
                        let mut s = shared_cb.lock().unwrap_or_else(|p| p.into_inner());
                        s.hearing = text.to_string();
                    }
                    // Partial text has its own line; the log keeps what was final.
                    if ev == "partial" {
                        return;
                    }
                    Self::push_event(&shared_cb, format!("[{ev}] {v}"));
                });
                let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
                s.running = false;
                if let Err(e) = res {
                    s.last_error = Some(e.clone());
                    s.lines.push(format!("[error] {e}"));
                }
            });
    }

    fn send_test_intent(&self, status_msg: &mut String) {
        let url = self.router_url.trim().to_string();
        let intent = BusIntent {
            wake: self.wake_phrase.trim().replace(' ', "_"),
            transcript: self.test_transcript.trim().to_string(),
            speaker: "studio".to_string(),
            timestamp: chrono::Utc::now().to_rfc3339(),
            source: "speechcraft-app".to_string(),
        };
        let shared = Arc::clone(&self.shared);
        *status_msg = format!("POSTing intent to {url}...");
        let _ = std::thread::Builder::new()
            .name("speechcraft-intent-test".to_string())
            .spawn(move || {
                let reply = post_intent(&url, &intent, Duration::from_secs(10));
                Self::push_event(
                    &shared,
                    format!("[bus-test] {} -> {reply}", intent.transcript),
                );
            });
    }

    fn start_file_transcription(&mut self, status_msg: &mut String) {
        if self.transcribe_rx.is_some() {
            return;
        }
        let raw = self.transcribe_path.trim().trim_matches('"').to_string();
        if raw.is_empty() {
            *status_msg = "Enter or drop a .wav file path first.".to_string();
            return;
        }
        let path = PathBuf::from(&raw);
        let engine = self.engine;
        let root = model_root();
        let (tx, rx) = mpsc::channel();
        self.transcribe_rx = Some(rx);
        self.transcribe_meta = format!("Transcribing with {}...", engine.name());
        *status_msg = format!("Transcribing {}...", path.display());

        let _ = std::thread::Builder::new()
            .name("speechcraft-file-stt".to_string())
            .spawn(move || {
                let res = Transcriber::open(&root, engine, 2)
                    .map_err(|e| format!("model open failed: {e}"))
                    .and_then(|t| {
                        t.transcribe_file(&path)
                            .map_err(|e| format!("transcription failed: {e}"))
                    })
                    .map(|tr| {
                        let lang = if tr.lang.is_empty() {
                            "auto".to_string()
                        } else {
                            tr.lang
                        };
                        let meta = format!(
                            "Engine: {} | Lang: {} | Audio: {:.1}s",
                            tr.engine, lang, tr.seconds
                        );
                        (tr.text, meta)
                    });
                let _ = tx.send(res);
            });
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        palette: &SkinPalette,
        input_devices: &[InputDeviceInfo],
        status_msg: &mut String,
    ) {
        let (running, downloading, download_done, last_error, lines, hearing) = {
            let mut s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            let done = std::mem::take(&mut s.download_done);
            (
                s.running,
                s.downloading,
                done,
                s.last_error.clone(),
                s.lines.clone(),
                s.hearing.clone(),
            )
        };
        if download_done {
            let root = model_root();
            self.inventory = model_inventory(&root);
            *status_msg = "Local speech models updated.".to_string();
        }
        if let Some(rx) = &self.transcribe_rx {
            if let Ok(res) = rx.try_recv() {
                self.transcribe_rx = None;
                match res {
                    Ok((text, meta)) => {
                        self.transcribe_output = text;
                        self.transcribe_meta = meta;
                        *status_msg = "Offline file transcription complete.".to_string();
                    }
                    Err(e) => {
                        self.transcribe_meta = format!("Error: {e}");
                        *status_msg = format!("File transcription failed: {e}");
                    }
                }
            }
        }
        // Accept drag-and-drop .wav files onto the window while this tab is open.
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(first) = dropped.first() {
            self.transcribe_path = first.display().to_string();
            *status_msg = format!("Loaded audio file: {}", first.display());
        }
        if running || downloading || self.transcribe_rx.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }

        let accent = palette.accent_a;
        let ok_col = palette.accent_ok;
        let warn_col = palette.accent_warn;
        let card_fill = palette.card_fill;
        let card_stroke = palette.card_border;

        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Local Listener (sherpa-onnx)").color(accent));
            ui.separator();
            let badge = if running { "RUNNING" } else { "STOPPED" };
            ui.strong(egui::RichText::new(badge).color(if running {
                ok_col
            } else {
                palette.text_secondary
            }));
        });
        ui.label("Say the wake phrase, then a command. Everything is recognised on this computer; the command text goes to the fleet voice bus.");
        ui.add_space(6.0);

        // Model Inventory Card
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(egui::RichText::new("Models:").color(accent));
                    for (name, present) in [
                        ("KWS Wake", self.inventory.wake),
                        ("Silero VAD", self.inventory.vad),
                        ("Parakeet v3", self.inventory.parakeet),
                        ("SenseVoice", self.inventory.sense_voice),
                        ("Cohere 14-Lang", self.inventory.cohere_transcribe),
                    ] {
                        let (sym, col) = if present {
                            ("OK", ok_col)
                        } else {
                            ("MISSING", warn_col)
                        };
                        ui.label(
                            egui::RichText::new(format!("{name}: {sym}"))
                                .color(col)
                                .strong(),
                        );
                        ui.separator();
                    }
                    if ui.small_button("Refresh").clicked() {
                        let root = model_root();
                        self.inventory = model_inventory(&root);
                        *status_msg =
                            format!("Checked local models in {}", self.inventory.root.display());
                    }
                    if self.models_missing() && !downloading {
                        if ui.button("Install DE/EN Models (~680 MB)").clicked() {
                            self.start_model_download(false, status_msg);
                        }
                        if ui.button("Install All Models (~900 MB)").clicked() {
                            self.start_model_download(true, status_msg);
                        }
                    } else if downloading {
                        ui.spinner();
                        ui.label("Downloading & extracting models...");
                    }
                });
                ui.label(
                    egui::RichText::new(format!("Model folder: {}", self.inventory.root.display()))
                        .monospace()
                        .size(11.0),
                );
            });

        ui.add_space(8.0);

        // Configuration & Controls Card
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    egui::Grid::new("local_listen_cfg_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("STT Engine:");
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.engine,
                                    SttEngine::Parakeet,
                                    "Parakeet (DE/EN/EU)",
                                );
                                ui.selectable_value(
                                    &mut self.engine,
                                    SttEngine::SenseVoice,
                                    "SenseVoice (JA/ZH/KO/EN)",
                                );
                                ui.selectable_value(
                                    &mut self.engine,
                                    SttEngine::CohereTranscribe,
                                    "Cohere (14-Lang)",
                                );
                            });

                            ui.end_row();
                            ui.label("Microphone:");
                            let mic_lbl = self
                                .selected_mic
                                .as_deref()
                                .unwrap_or("Auto (skip loopback)");
                            egui::ComboBox::from_id_salt("local_listen_mic")
                                .selected_text(mic_lbl)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.selected_mic,
                                        None,
                                        "Auto (skip loopback)",
                                    );
                                    for d in input_devices {
                                        let lbl = if mic::is_loopback(&d.name) {
                                            format!("{} [loopback]", d.name)
                                        } else {
                                            d.name.clone()
                                        };
                                        ui.selectable_value(
                                            &mut self.selected_mic,
                                            Some(d.name.clone()),
                                            lbl,
                                        );
                                    }
                                });
                            ui.end_row();

                            ui.label("Live text:");
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut self.partial, String::new(), "Off");
                                for (lang, label) in [("en", "English"), ("de", "German")] {
                                    let there = self.inventory.partial.iter().any(|l| l == lang);
                                    if ui
                                        .add_enabled(
                                            there,
                                            egui::Button::selectable(self.partial == lang, label),
                                        )
                                        .on_disabled_hover_text("Not installed")
                                        .clicked()
                                    {
                                        self.partial = lang.to_string();
                                    }
                                }
                                if self.inventory.partial.len() < 2 {
                                    self.install_button(
                                        ui,
                                        "Install (115 MB)",
                                        &["stream-en", "stream-de"],
                                        status_msg,
                                    );
                                }
                            });
                            ui.end_row();

                            ui.label("Wake Phrase:");
                            ui.text_edit_singleline(&mut self.wake_phrase);
                            ui.end_row();
                            ui.label("Emergency:");
                            ui.text_edit_singleline(&mut self.emergency_phrase);
                            ui.end_row();

                            ui.label("Fleet Bus URL:");
                            ui.text_edit_singleline(&mut self.router_url);
                            ui.end_row();
                            ui.label("Greeting:");
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut self.greeting);
                                ui.checkbox(&mut self.speak_replies, "Speak replies");
                            });
                            ui.end_row();
                        });
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let models_ready = self.models_ready();
                    if !running {
                        if ui
                            .add_enabled(models_ready, egui::Button::new("Start Local Listener"))
                            .on_disabled_hover_text(
                                "The models for this engine are missing: use Install above",
                            )
                            .clicked()
                        {
                            self.start_listener(status_msg);
                        }
                    } else if ui.button("Stop Listener").clicked() {
                        self.stop_flag.store(true, Ordering::SeqCst);
                        *status_msg = "Stopping local listener...".to_string();
                    }

                    ui.separator();
                    ui.label("Direct Fleet Intent Test:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.test_transcript).desired_width(180.0),
                    );
                    if ui.button("POST /api/voice/intent").clicked()
                        && !self.test_transcript.trim().is_empty()
                    {
                        self.send_test_intent(status_msg);
                    }
                });
            });

        if running && !hearing.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!("Hearing: {hearing}"))
                    .size(16.0)
                    .color(palette.text_primary),
            );
        }

        if let Some(err) = last_error {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!("Error: {err}"))
                    .color(warn_col)
                    .strong(),
            );
        }

        // Offline Audio File Transcription Card
        ui.add_space(8.0);
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                let engine_ready = match self.engine {
                    SttEngine::Parakeet => self.inventory.parakeet,
                    SttEngine::SenseVoice => self.inventory.sense_voice,
                    SttEngine::CohereTranscribe => self.inventory.cohere_transcribe,
                };
                let busy = self.transcribe_rx.is_some();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(
                        egui::RichText::new("Offline Audio File Transcription (.wav)")
                            .color(accent),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Using {} (drag & drop a .wav file or paste path)",
                            self.engine.name()
                        ))
                        .size(11.5)
                        .color(palette.text_secondary),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("WAV Path:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.transcribe_path)
                            .desired_width(360.0)
                            .hint_text("C:\\path\\to\\recording.wav"),
                    );
                    if busy {
                        ui.spinner();
                        ui.label("Transcribing...");
                    } else if ui
                        .add_enabled(
                            engine_ready && !self.transcribe_path.trim().is_empty(),
                            egui::Button::new("Transcribe File"),
                        )
                        .on_disabled_hover_text(
                            "Select an installed STT engine and enter a .wav path",
                        )
                        .clicked()
                    {
                        self.start_file_transcription(status_msg);
                    }
                    if !self.transcribe_output.is_empty() {
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(self.transcribe_output.clone());
                            *status_msg = "Transcript copied to clipboard.".to_string();
                        }
                        if ui.small_button("Export .txt").clicked() {
                            let src = PathBuf::from(self.transcribe_path.trim().trim_matches('"'));
                            let out_path = src.with_extension("txt");
                            *status_msg = match std::fs::write(&out_path, &self.transcribe_output) {
                                Ok(()) => format!("Transcript saved to {}", out_path.display()),
                                Err(e) => format!("Export failed: {e}"),
                            };
                        }
                    }
                });
                if !self.transcribe_meta.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.transcribe_meta)
                            .size(11.0)
                            .color(palette.text_secondary),
                    );
                }
                if !self.transcribe_output.is_empty() {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("local_file_transcript_scroll")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.transcribe_output)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(3),
                            );
                        });
                }
            });

        ui.add_space(8.0);
        egui::Frame::group(ui.style())
            .fill(card_fill)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(egui::RichText::new("Listener & Bus Events").color(accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.shared
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .lines
                                .clear();
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .min_scrolled_height(220.0)
                    .show(ui, |ui| {
                        if lines.is_empty() {
                            ui.label(
                                egui::RichText::new("No local listener events yet.").italics(),
                            );
                        }
                        for line in &lines {
                            ui.label(egui::RichText::new(line).monospace().size(11.5));
                        }
                    });
            });
    }
}

/// What the app can install: id, file that proves it is there, path under the sherpa-onnx
/// releases, archive or plain file. `scripts/fetch-models.ps1` lists the same files.
const DOWNLOADS: [(&str, &str, &str, bool); 10] = [
    (
        "vad",
        "silero_vad.onnx",
        "asr-models/silero_vad.onnx",
        false,
    ),
    (
        "kws",
        "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01/tokens.txt",
        "kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2",
        true,
    ),
    (
        "parakeet",
        "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/tokens.txt",
        "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        true,
    ),
    (
        "sensevoice",
        "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17/tokens.txt",
        "asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2",
        true,
    ),
    // Offline voices (Piper through sherpa-onnx), see speechcraft_local::tts.
    (
        "voice-en",
        "vits-piper-en_US-lessac-medium/tokens.txt",
        "tts-models/vits-piper-en_US-lessac-medium.tar.bz2",
        true,
    ),
    // The pronunciation lexicon the voice needs (sherpa-onnx 2.x has no phonemizer).
    (
        "lexicon-en",
        "lexicon-en-us.txt",
        "tts-models/lexicon-en-us.txt",
        false,
    ),
    (
        "speaker",
        "wespeaker_en_voxceleb_CAM++.onnx",
        "speaker-recongition-models/wespeaker_en_voxceleb_CAM++.onnx",
        false,
    ),
    (
        "stream-en",
        "sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06/tokens.txt",
        "asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2",
        true,
    ),
    (
        "stream-de",
        "sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06/tokens.txt",
        "asr-models/sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06.tar.bz2",
        true,
    ),
    (
        "voice-clone",
        "sherpa-onnx-pocket-tts-int8-2026-01-26/vocab.json",
        "tts-models/sherpa-onnx-pocket-tts-int8-2026-01-26.tar.bz2",
        true,
    ),
];

/// Downloads missing sherpa-onnx models into `root` using system `curl` and `tar`.
fn download_models_blocking(
    root: &std::path::Path,
    wanted: &[&str],
    mut on_progress: impl FnMut(&str),
) -> Result<(), String> {
    use std::process::Command;

    std::fs::create_dir_all(root).map_err(|e| format!("cannot create {}: {e}", root.display()))?;

    let base = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    for (id, check, rel_url, is_archive) in DOWNLOADS {
        if !wanted.contains(&id) {
            continue;
        }
        if root.join(check).is_file() {
            on_progress(&format!("{id}: already present"));
            continue;
        }
        let filename = rel_url.rsplit('/').next().unwrap_or(id);
        let dest = root.join(filename);
        let url = format!("{base}/{rel_url}");
        on_progress(&format!("Downloading {id}..."));
        let status = Command::new(curl_bin)
            .args(["-fSL", "--retry", "2", "-o"])
            .arg(&dest)
            .arg(&url)
            .status()
            .map_err(|e| format!("curl failed for {id}: {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&dest);
            return Err(format!("download of {id} failed ({status})"));
        }
        if is_archive {
            on_progress(&format!("Extracting {id}..."));
            // Windows' own tar: a GNU tar earlier on PATH reads "C:" as a host name.
            let system_tar = std::env::var_os("SystemRoot")
                .map(|r| std::path::PathBuf::from(r).join("System32").join("tar.exe"))
                .filter(|p| p.is_file());
            let tar_status = Command::new(system_tar.unwrap_or_else(|| "tar".into()))
                .args(["-xjf"])
                .arg(&dest)
                .arg("-C")
                .arg(root)
                .status()
                .map_err(|e| format!("tar failed for {id}: {e}"))?;
            let _ = std::fs::remove_file(&dest);
            if !tar_status.success() {
                return Err(format!("extract of {id} failed ({tar_status})"));
            }
        }
        if !root.join(check).is_file() {
            return Err(format!("{id}: expected {check} missing after extract"));
        }
        on_progress(&format!("{id}: installed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::DOWNLOADS;

    /// The app and the script install the same files, so a card can offer a button.
    #[test]
    fn the_app_downloads_what_the_script_downloads() {
        let script = include_str!("../../../scripts/fetch-models.ps1");
        for (id, check, url, _) in DOWNLOADS {
            assert!(script.contains(&format!("$base/{url}")), "{id}: {url}");
            assert!(script.contains(&check.replace('/', "\\")), "{id}: {check}");
        }
        let entries = script.lines().filter(|l| l.contains("@{ id =")).count();
        assert_eq!(entries, DOWNLOADS.len());
    }
}
