//! Craft LLM & AI Settings page (`CRAFT_LLM_PROVIDER_STANDARD`).
//!
//! Reads and persists `~/.craft/ai_config.json` via `craft-ai-core`, lists
//! live models, switches Ollama VRAM on save, shows GPU VRAM & resident
//! models, and runs a real live connection test (never fakes success).

use crate::chat_dock::{send_llm_turn, ChatMsg};
use crate::skins::Skin;
use craft_ai_core::{
    default_endpoint, gpu_vram, list_models, ollama_residents, provider_label, provider_needs_key,
    resolve_provider, switch_ollama_model, CraftAiConfig, ProviderKind, ResidentInfo, PROVIDER_IDS,
};
use eframe::egui::{self, RichText};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

enum LlmJobResult {
    Models(Result<Vec<String>, String>),
    Vram {
        gpu: Option<(u64, u64)>,
        residents: Vec<ResidentInfo>,
    },
    Switch(String),
    Test(Result<(String, f64), String>),
}

pub struct LlmSettingsPanel {
    pub config: CraftAiConfig,
    pub models: Vec<String>,
    pub models_error: Option<String>,
    pub key_input: String,
    pub status_note: Option<String>,
    pub test_result: Option<Result<(String, f64), String>>,
    pub gpu_vram: Option<(u64, u64)>,
    pub residents: Vec<ResidentInfo>,
    pub extra_prompt: String,
    pub temperature: f32,
    rx: Option<Receiver<LlmJobResult>>,
    busy_label: Option<String>,
}

impl Default for LlmSettingsPanel {
    fn default() -> Self {
        Self {
            config: CraftAiConfig::load(),
            models: Vec::new(),
            models_error: None,
            key_input: String::new(),
            status_note: None,
            test_result: None,
            gpu_vram: None,
            residents: Vec::new(),
            extra_prompt: String::new(),
            temperature: 0.3,
            rx: None,
            busy_label: None,
        }
    }
}

impl LlmSettingsPanel {
    pub fn provider_kind(&self) -> ProviderKind {
        resolve_provider(&self.config.provider).unwrap_or(ProviderKind::Ollama)
    }

    pub fn is_cloud(&self) -> bool {
        matches!(
            self.provider_kind(),
            ProviderKind::OpenAi
                | ProviderKind::Anthropic
                | ProviderKind::DeepSeek
                | ProviderKind::Meta
                | ProviderKind::OpenRouter
        )
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        if let Ok(res) = rx.try_recv() {
            self.rx = None;
            self.busy_label = None;
            match res {
                LlmJobResult::Models(Ok(list)) => {
                    self.models = list;
                    self.models_error = None;
                    self.status_note = Some(format!("Loaded {} model(s).", self.models.len()));
                }
                LlmJobResult::Models(Err(e)) => {
                    self.models.clear();
                    self.models_error = Some(e);
                }
                LlmJobResult::Vram { gpu, residents } => {
                    self.gpu_vram = gpu;
                    self.residents = residents;
                }
                LlmJobResult::Switch(msg) => {
                    self.status_note = Some(msg);
                }
                LlmJobResult::Test(r) => {
                    self.test_result = Some(r);
                }
            }
        }
    }

    fn spawn_job(&mut self, label: &str, f: impl FnOnce() -> LlmJobResult + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy_label = Some(label.to_string());
        let _ = std::thread::Builder::new()
            .name("speechcraft-llm-job".to_string())
            .spawn(move || {
                let _ = tx.send(f());
            });
    }

    fn set_provider_key(&mut self, kind: ProviderKind, val: String) {
        match kind {
            ProviderKind::OpenAi => self.config.openai_api_key = val,
            ProviderKind::Anthropic => self.config.anthropic_api_key = val,
            ProviderKind::DeepSeek => self.config.deepseek_api_key = val,
            ProviderKind::Meta => self.config.meta_api_key = val,
            ProviderKind::OpenRouter => self.config.openrouter_api_key = val,
            ProviderKind::Custom => self.config.custom_api_key = val,
            ProviderKind::Ollama | ProviderKind::LMStudio => {}
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui, skin: &Skin, status_msg: &mut String) {
        self.poll();
        if self.busy_label.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        ui.horizontal(|ui| {
            ui.heading(RichText::new("LLM & AI Settings").color(skin.accent));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Reload ~/.craft/ai_config.json").clicked() {
                    self.config = CraftAiConfig::load();
                    self.key_input.clear();
                    self.status_note = Some("Reloaded ~/.craft/ai_config.json".to_string());
                }
            });
        });
        ui.label(
            RichText::new(
                "Shared Craft fleet LLM config (~/.craft/ai_config.json). Drives the right-sidebar Chat Dock (Ctrl+J).",
            )
            .color(skin.muted),
        );
        ui.add_space(8.0);

        let kind = self.provider_kind();
        let busy = self.busy_label.is_some();

        egui::ScrollArea::vertical()
            .id_salt("llm_settings_scroll")
            .show(ui, |ui| {
                // Provider Card
                egui::Frame::group(ui.style())
                    .fill(skin.card)
                    .stroke(egui::Stroke::new(1.0, skin.card_stroke))
                    .show(ui, |ui| {
                        ui.strong(RichText::new("Provider & Endpoint").color(skin.accent));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for id in PROVIDER_IDS {
                                let pk = resolve_provider(id).unwrap_or(ProviderKind::Ollama);
                                let selected = kind == pk;
                                if ui.selectable_label(selected, provider_label(pk)).clicked()
                                    && !selected
                                {
                                    self.config.provider = (*id).to_string();
                                    // Never auto-pick models[0] on provider switch (standard rule 2)
                                    self.config.model.clear();
                                    self.models.clear();
                                    self.models_error = None;
                                    self.test_result = None;
                                    self.key_input.clear();
                                }
                            }
                        });

                        ui.add_space(6.0);
                        egui::Grid::new("llm_endpoint_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Endpoint:");
                                match kind {
                                    ProviderKind::Ollama => {
                                        ui.text_edit_singleline(&mut self.config.ollama_endpoint);
                                    }
                                    ProviderKind::LMStudio => {
                                        ui.text_edit_singleline(&mut self.config.lmstudio_endpoint);
                                    }
                                    ProviderKind::Custom => {
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.config.custom_endpoint,
                                            )
                                            .hint_text("http://127.0.0.1:8080/v1"),
                                        );
                                    }
                                    _ => {
                                        let hint = default_endpoint(&self.config, kind);
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.config.endpoint_override,
                                            )
                                            .hint_text(hint),
                                        );
                                    }
                                }
                                ui.end_row();

                                if provider_needs_key(kind) || kind == ProviderKind::Custom {
                                    let has_key = self.config.get_api_key(kind).is_some();
                                    ui.horizontal(|ui| {
                                        ui.label("API Key:");
                                        let (lbl, col) = if has_key {
                                            ("SET", skin.ok)
                                        } else {
                                            ("MISSING", skin.error)
                                        };
                                        ui.strong(RichText::new(lbl).color(col).size(12.0));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.key_input)
                                                .password(true)
                                                .hint_text("Leave empty to keep stored key"),
                                        );
                                        if ui.button("Store Key").clicked()
                                            && !self.key_input.trim().is_empty()
                                        {
                                            let v = self.key_input.trim().to_string();
                                            self.set_provider_key(kind, v);
                                            self.key_input.clear();
                                            match self.config.save() {
                                                Ok(()) => {
                                                    self.status_note = Some(
                                                        "Key saved to ~/.craft/ai_config.json"
                                                            .into(),
                                                    );
                                                }
                                                Err(e) => {
                                                    self.status_note =
                                                        Some(format!("Save failed: {e}"));
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }

                                ui.label("Model:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.model)
                                            .hint_text("Pick from List Models or type model id"),
                                    );
                                    if ui
                                        .add_enabled(!busy, egui::Button::new("List Models"))
                                        .clicked()
                                    {
                                        let cfg = self.config.clone();
                                        self.spawn_job("Listing models...", move || {
                                            LlmJobResult::Models(
                                                list_models(&cfg, kind).map_err(|e| e.to_string()),
                                            )
                                        });
                                    }
                                });
                                ui.end_row();
                            });

                        if !self.models.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Available:").color(skin.muted));
                                for m in self.models.iter().take(24) {
                                    let sel = self.config.model == *m;
                                    if ui.selectable_label(sel, m).clicked() {
                                        self.config.model = m.clone();
                                    }
                                }
                            });
                        }
                        if let Some(err) = &self.models_error {
                            ui.label(
                                RichText::new(format!("Model list error: {err}")).color(skin.error),
                            );
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let save_lbl = if kind == ProviderKind::Ollama {
                                "Save & Switch Ollama VRAM"
                            } else {
                                "Save Selection"
                            };
                            if ui.add_enabled(!busy, egui::Button::new(save_lbl)).clicked() {
                                if !self.key_input.trim().is_empty() {
                                    let v = self.key_input.trim().to_string();
                                    self.set_provider_key(kind, v);
                                    self.key_input.clear();
                                }
                                match self.config.save() {
                                    Ok(()) => {
                                        *status_msg = format!(
                                            "Saved LLM config ({} / {})",
                                            self.config.provider, self.config.model
                                        );
                                        if kind == ProviderKind::Ollama
                                            && !self.config.model.trim().is_empty()
                                        {
                                            let cfg = self.config.clone();
                                            let keep = self.config.model.clone();
                                            self.spawn_job("Switching Ollama VRAM...", move || {
                                                let rep = switch_ollama_model(&cfg, &keep);
                                                LlmJobResult::Switch(format!(
                                                    "Saved ({}). Evicted: {:?}, Warmed: {}",
                                                    rep.engine, rep.evicted, rep.warmed
                                                ))
                                            });
                                        } else {
                                            self.status_note =
                                                Some("Saved ~/.craft/ai_config.json".into());
                                        }
                                    }
                                    Err(e) => {
                                        self.status_note = Some(format!("Save failed: {e}"));
                                    }
                                }
                            }

                            if ui
                                .add_enabled(!busy, egui::Button::new("Live Connection Test"))
                                .clicked()
                            {
                                let cfg = self.config.clone();
                                self.spawn_job("Running live completion test...", move || {
                                    let t0 = Instant::now();
                                    let res = send_llm_turn(
                                        &cfg,
                                        "Reply with only OK.",
                                        &[ChatMsg::user("ping")],
                                        0.1,
                                    )
                                    .map(|reply| (reply, t0.elapsed().as_secs_f64()));
                                    LlmJobResult::Test(res)
                                });
                            }

                            if let Some(lbl) = &self.busy_label {
                                ui.spinner();
                                ui.label(RichText::new(lbl).color(skin.secondary));
                            }
                        });

                        if let Some(note) = &self.status_note {
                            ui.add_space(4.0);
                            ui.label(RichText::new(note).color(skin.ok));
                        }
                        if let Some(res) = &self.test_result {
                            ui.add_space(4.0);
                            match res {
                                Ok((reply, secs)) => {
                                    ui.label(
                                        RichText::new(format!("Test OK ({secs:.2}s): \"{reply}\""))
                                            .color(skin.ok)
                                            .strong(),
                                    );
                                }
                                Err(e) => {
                                    ui.label(
                                        RichText::new(format!("Test FAILED: {e}"))
                                            .color(skin.error)
                                            .strong(),
                                    );
                                }
                            }
                        }
                    });

                ui.add_space(8.0);

                // Ollama VRAM & Residents Card
                if kind == ProviderKind::Ollama {
                    egui::Frame::group(ui.style())
                        .fill(skin.card)
                        .stroke(egui::Stroke::new(1.0, skin.card_stroke))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(
                                    RichText::new("GPU VRAM & Ollama Residents").color(skin.accent),
                                );
                                if ui
                                    .add_enabled(!busy, egui::Button::new("Refresh"))
                                    .clicked()
                                {
                                    let cfg = self.config.clone();
                                    self.spawn_job("Checking VRAM & Ollama...", move || {
                                        LlmJobResult::Vram {
                                            gpu: gpu_vram(),
                                            residents: ollama_residents(&cfg),
                                        }
                                    });
                                }
                                if ui
                                    .add_enabled(!busy, egui::Button::new("Evict All Models"))
                                    .clicked()
                                {
                                    let cfg = self.config.clone();
                                    self.spawn_job("Evicting resident models...", move || {
                                        let rep = switch_ollama_model(&cfg, "");
                                        LlmJobResult::Switch(format!(
                                            "Evicted ({}): {:?}",
                                            rep.engine, rep.evicted
                                        ))
                                    });
                                }
                            });
                            if let Some((used, total)) = self.gpu_vram {
                                ui.label(format!("GPU VRAM: {used} MB / {total} MB"));
                            }
                            if self.residents.is_empty() {
                                ui.label(
                                    RichText::new("Click Refresh to inspect loaded Ollama models.")
                                        .color(skin.muted),
                                );
                            } else {
                                for r in &self.residents {
                                    ui.label(
                                        RichText::new(format!(
                                            "  {} ({} MB VRAM)",
                                            r.name, r.size_vram_mb
                                        ))
                                        .monospace(),
                                    );
                                }
                            }
                        });
                    ui.add_space(8.0);
                }

                // Chat Behavior Card
                egui::Frame::group(ui.style())
                    .fill(skin.card)
                    .stroke(egui::Stroke::new(1.0, skin.card_stroke))
                    .show(ui, |ui| {
                        ui.strong(
                            RichText::new("Right-Sidebar Chat Preferences").color(skin.accent),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Temperature:");
                            ui.add(egui::Slider::new(&mut self.temperature, 0.0..=1.5));
                        });
                        ui.label("Extra System Instructions (appended to SpeechCraft preprompt):");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.extra_prompt)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    });
            });
    }
}
