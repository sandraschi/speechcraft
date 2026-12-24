//! Enhanced right-sidebar Chat Dock (`Ctrl+J`) per `CRAFT_SKILLS_AND_CHAT_STANDARD`.
//!
//! Talks to the real LLM selected in `~/.craft/ai_config.json` (Ollama, LM Studio,
//! OpenAI, Anthropic, DeepSeek, Meta, OpenRouter, Custom) on a background worker
//! thread. Honest errors only (never fake fallback text), context meter, View
//! Prompt inspector, cloud privacy gate, and direct Gemini 3.8 TTS Speak button.

use crate::llm_ui::LlmSettingsPanel;
use craft_ai_core::{
    default_endpoint, provider_label, resolve_provider, CraftAiConfig, ProviderKind,
};
use craft_biz_ui::skins::{skin_card, SkinPalette};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use speechcraft_core::speak::{speaker, SpeakRequest};
use std::io::Write;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const QUICK_PROMPTS: [&str; 4] = [
    "Summarize SpeechCraft status & readiness",
    "Suggest prosody settings for a calm audiobook narrator",
    "Compare Gemini 4 Live vs Local sherpa-onnx listener",
    "Draft a 2-sentence studio voiceover intro",
];

#[derive(Clone, Debug)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

impl ChatMsg {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: text.into(),
        }
    }
    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: text.into(),
        }
    }
}

pub struct ChatDock {
    pub messages: Vec<ChatMsg>,
    pub input: String,
    pub show_prompt: bool,
    pub last_prompt: String,
    pub auto_speak: bool,
    pub tools_enabled: bool,
    pub pending_speak: Option<String>,
    pub save_transcripts: bool,
    pub cloud_confirmed: bool,
    pub error: Option<String>,
    pub last_user_msg: Option<String>,
    rx: Option<Receiver<Result<String, String>>>,
    pub open_llm_settings: bool,
}

impl Default for ChatDock {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            input: String::new(),
            show_prompt: false,
            last_prompt: String::new(),
            auto_speak: false,
            tools_enabled: true,
            pending_speak: None,
            save_transcripts: true,
            cloud_confirmed: false,
            error: None,
            last_user_msg: None,
            rx: None,
            open_llm_settings: false,
        }
    }
}

impl ChatDock {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
        self.error = None;
        self.last_user_msg = None;
        self.rx = None;
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        if let Ok(res) = rx.try_recv() {
            self.rx = None;
            match res {
                Ok(reply) => {
                    self.error = None;
                    if self.save_transcripts {
                        append_transcript("assistant", &reply);
                    }
                    if self.tools_enabled {
                        if let Some(to_say) = extract_speak_request(&reply) {
                            self.pending_speak = Some(to_say);
                        }
                    }
                    if self.auto_speak {
                        speak_async(reply.clone());
                    }
                    self.messages.push(ChatMsg::assistant(reply));
                }
                Err(e) => {
                    self.error = Some(e);
                }
            }
        }
    }

    fn build_preprompt(&self, live_summary: &str, extra: &str) -> String {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let tool_clause = if self.tools_enabled {
            "- If the user asks you to speak something aloud, include a line `[TOOL:speak] <text>` and the app will show a confirm card before speaking.\n"
        } else {
            "- Tools are currently OFF: answer in text only.\n"
        };
        let mut p = format!(
            "You are the built-in studio assistant inside SpeechCraft v{} (date: {today}).\n\
             Rules:\n\
             - Answer concisely from the bundled skill and live SpeechCraft status below.\n\
             - Say clearly when you do not know; never invent model metrics or device names.\n\
             {tool_clause}\n\
             Bundled Skill (speechcraft-workflow):\n{}\n\n\
             Live Studio State:\n{live_summary}\n",
            speechcraft_core::APP_VERSION,
            crate::help_center::WORKFLOW_SKILL_MD
        );
        if !extra.trim().is_empty() {
            p.push_str("\nUser Instructions:\n");
            p.push_str(extra.trim());
            p.push('\n');
        }
        p
    }

    fn trigger_send(&mut self, text: String, llm: &LlmSettingsPanel, live_summary: &str) {
        if llm.config.model.trim().is_empty() {
            self.error = Some("No model selected. Pick a model in LLM & AI settings first.".into());
            return;
        }
        if llm.is_cloud() && !self.cloud_confirmed {
            self.error = Some("Confirm cloud data notice above before first send.".into());
            return;
        }
        let preprompt = self.build_preprompt(live_summary, &llm.extra_prompt);
        self.last_prompt = preprompt.clone();
        self.error = None;
        self.last_user_msg = Some(text.clone());
        if self.save_transcripts {
            append_transcript("user", &text);
        }
        self.messages.push(ChatMsg::user(text));

        let cfg = llm.config.clone();
        let history = self.messages.clone();
        let temp = llm.temperature;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("speechcraft-chat-worker".to_string())
            .spawn(move || {
                let res = send_llm_turn(&cfg, &preprompt, &history, temp);
                let _ = tx.send(res);
            });
    }

    pub fn render_panel(
        &mut self,
        ui: &mut egui::Ui,
        skin: &SkinPalette,
        llm: &LlmSettingsPanel,
        live_summary: &str,
    ) {
        self.poll();
        if self.busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        egui::Panel::right("speechcraft_chat_dock")
            .default_size(360.0)
            .min_size(280.0)
            .max_size(540.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.add_space(4.0);

                // Header
                ui.horizontal_wrapped(|ui| {
                    ui.strong(RichText::new("Studio Chat").color(skin.accent_a).size(16.0));
                    let model_pill = if llm.config.model.trim().is_empty() {
                        format!("{}: <no model>", llm.config.provider)
                    } else {
                        format!("{}: {}", llm.config.provider, llm.config.model)
                    };
                    if ui
                        .small_button(RichText::new(model_pill).color(skin.accent_b).monospace())
                        .on_hover_text("Open LLM & AI Settings")
                        .clicked()
                    {
                        self.open_llm_settings = true;
                    }
                });

                // Context meter + toggles
                let est_chars: usize = self.last_prompt.len()
                    + self.messages.iter().map(|m| m.content.len()).sum::<usize>();
                let est_tokens = est_chars / 4;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("~{est_tokens} / 16384 tok"))
                            .color(skin.text_secondary)
                            .size(11.5)
                            .monospace(),
                    );
                    if ui.small_button("Prompt").clicked() {
                        self.show_prompt = !self.show_prompt;
                        if self.last_prompt.is_empty() {
                            self.last_prompt =
                                self.build_preprompt(live_summary, &llm.extra_prompt);
                        }
                    }
                    ui.checkbox(&mut self.tools_enabled, "Tools");
                    ui.checkbox(&mut self.auto_speak, "Auto-Speak");
                    if ui.small_button("Clear").clicked() {
                        self.clear();
                    }
                });

                // Cloud privacy banner
                if llm.is_cloud() {
                    let pname = provider_label(llm.provider_kind());
                    egui::Frame::group(ui.style())
                        .fill(skin.accent_b.gamma_multiply(0.14))
                        .stroke(egui::Stroke::new(1.0, skin.accent_b))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Sends studio context to {pname}."))
                                        .size(12.0),
                                );
                                if !self.cloud_confirmed && ui.small_button("Allow").clicked() {
                                    self.cloud_confirmed = true;
                                }
                            });
                        });
                }

                if self.show_prompt {
                    skin_card(ui, skin, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("chat_prompt_preview")
                            .max_height(130.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&self.last_prompt)
                                        .monospace()
                                        .size(11.0)
                                        .color(skin.text_secondary),
                                );
                            });
                    });
                }

                ui.separator();

                // Messages ScrollArea
                let input_reserve = 115.0;
                let list_h = (ui.available_height() - input_reserve).max(140.0);
                egui::ScrollArea::vertical()
                    .id_salt("speechcraft_chat_messages")
                    .max_height(list_h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.messages.is_empty() {
                            ui.label(
                                RichText::new("Ask about your studio, prosody, or Gemini 4 Live:")
                                    .color(skin.text_secondary)
                                    .size(13.0),
                            );
                            ui.add_space(4.0);
                            let mut picked: Option<String> = None;
                            for qp in QUICK_PROMPTS {
                                if ui.button(qp).clicked() {
                                    picked = Some(qp.to_string());
                                }
                            }
                            if let Some(p) = picked {
                                self.trigger_send(p, llm, live_summary);
                            }
                        }

                        for msg in &self.messages {
                            let mine = msg.role == "user";
                            let fill = if mine {
                                skin.accent_a.gamma_multiply(0.14)
                            } else {
                                skin.card_fill
                            };
                            egui::Frame::group(ui.style())
                                .fill(fill)
                                .stroke(egui::Stroke::new(1.0, skin.card_border))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let who = if mine { "YOU" } else { "ASSISTANT" };
                                        let col = if mine { skin.accent_b } else { skin.accent_a };
                                        ui.strong(RichText::new(who).color(col).size(11.5));
                                        if !mine {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.small_button("Speak").clicked() {
                                                        speak_async(msg.content.clone());
                                                    }
                                                    if ui.small_button("Copy").clicked() {
                                                        ui.ctx().copy_text(msg.content.clone());
                                                    }
                                                },
                                            );
                                        }
                                    });
                                    ui.label(RichText::new(&msg.content).color(skin.text_primary));
                                });
                            ui.add_space(4.0);
                        }

                        if self.busy() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Thinking...").color(skin.text_secondary));
                                if ui.small_button("Cancel").clicked() {
                                    self.rx = None;
                                }
                            });
                        }

                        if let Some(to_say) = self.pending_speak.clone() {
                            egui::Frame::group(ui.style())
                                .fill(skin.accent_b.gamma_multiply(0.14))
                                .stroke(egui::Stroke::new(1.0, skin.accent_b))
                                .show(ui, |ui| {
                                    ui.strong(
                                        RichText::new("Confirm Tool: speechcraft_speak")
                                            .color(skin.accent_b)
                                            .size(12.5),
                                    );
                                    ui.label(
                                        RichText::new(format!("Speak aloud: \"{to_say}\""))
                                            .size(12.0),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Allow once").clicked() {
                                            speak_async(to_say);
                                            self.pending_speak = None;
                                        }
                                        if ui.small_button("Deny").clicked() {
                                            self.pending_speak = None;
                                        }
                                    });
                                });
                        }

                        if let Some(err) = self.error.clone() {
                            egui::Frame::group(ui.style())
                                .fill(skin.accent_warn.gamma_multiply(0.12))
                                .stroke(egui::Stroke::new(1.0, skin.accent_warn))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(err).color(skin.accent_warn).size(12.5));
                                    ui.horizontal(|ui| {
                                        if let Some(last) = self.last_user_msg.clone() {
                                            if ui.small_button("Retry").clicked() {
                                                self.trigger_send(last, llm, live_summary);
                                            }
                                        }
                                        if ui.small_button("LLM Settings").clicked() {
                                            self.open_llm_settings = true;
                                        }
                                    });
                                });
                        }
                    });

                ui.separator();

                // Input bar
                let busy = self.busy();
                let resp = ui.add_enabled(
                    !busy,
                    egui::TextEdit::multiline(&mut self.input)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Message studio assistant (Ctrl+Enter to send)..."),
                );
                let ctrl_enter = resp.has_focus()
                    && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    let send_clicked = ui
                        .add_enabled(
                            !busy && !self.input.trim().is_empty(),
                            egui::Button::new("Send"),
                        )
                        .clicked();
                    if (send_clicked || ctrl_enter) && !self.input.trim().is_empty() {
                        let txt = self.input.trim().to_string();
                        self.input.clear();
                        self.trigger_send(txt, llm, live_summary);
                    }
                    if ui.small_button("Stop Voice").clicked() {
                        speaker().stop();
                    }
                });
            });
    }
}

fn speak_async(text: String) {
    let _ = std::thread::Builder::new()
        .name("speechcraft-chat-tts".to_string())
        .spawn(move || {
            let req = SpeakRequest {
                text,
                voice: None,
                style: None,
                model: None,
                ..Default::default()
            };
            let _ = speaker().say(&req);
        });
}

fn append_transcript(role: &str, content: &str) {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base)
        .join("speechcraft")
        .join("chat");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let file = dir.join(format!("{}.jsonl", chrono::Local::now().format("%Y-%m-%d")));
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let line = json!({
            "ts": chrono::Utc::now().to_rfc3339(),
            "role": role,
            "content": content,
        });
        let _ = writeln!(f, "{line}");
    }
}

/// Real multi-turn HTTP chat completion via `ureq` (zero fake fallbacks).
pub fn send_llm_turn(
    cfg: &CraftAiConfig,
    system_prompt: &str,
    history: &[ChatMsg],
    temperature: f32,
) -> Result<String, String> {
    let kind = resolve_provider(&cfg.provider).unwrap_or(ProviderKind::Ollama);
    let model = cfg.model.trim();
    if model.is_empty() {
        return Err("No model configured. Pick one in LLM & AI settings.".into());
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .http_status_as_error(false)
        .build()
        .into();

    let base = if !cfg.endpoint_override.trim().is_empty() {
        cfg.endpoint_override
            .trim()
            .trim_end_matches('/')
            .to_string()
    } else {
        match kind {
            ProviderKind::Ollama => cfg.ollama_endpoint.trim().trim_end_matches('/').to_string(),
            ProviderKind::LMStudio => cfg
                .lmstudio_endpoint
                .trim()
                .trim_end_matches('/')
                .to_string(),
            ProviderKind::Custom => cfg.custom_endpoint.trim().trim_end_matches('/').to_string(),
            _ => default_endpoint(cfg, kind)
                .trim_end_matches('/')
                .to_string(),
        }
    };
    if base.is_empty() {
        return Err("Provider endpoint URL is empty.".into());
    }

    match kind {
        ProviderKind::Ollama => {
            let mut msgs = vec![json!({"role": "system", "content": system_prompt})];
            for m in history {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            let body = json!({
                "model": model,
                "messages": msgs,
                "stream": false,
                "think": false,
                "options": { "num_ctx": 16384, "temperature": temperature }
            });
            let url = format!("{base}/api/chat");
            let mut resp = agent
                .post(&url)
                .send_json(body)
                .map_err(|e| format!("Ollama unreachable ({url}): {e}"))?;
            let status = resp.status().as_u16();
            let v: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("HTTP {status}, unreadable JSON: {e}"))?;
            if status >= 400 {
                let err = v["error"].as_str().unwrap_or("request failed");
                return Err(format!("Ollama HTTP {status}: {err}"));
            }
            v["message"]["content"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| "Ollama returned an empty reply.".into())
        }
        ProviderKind::Anthropic => {
            let key = cfg.get_api_key(kind).ok_or_else(|| {
                "Anthropic API key missing (set in LLM & AI settings).".to_string()
            })?;
            let msgs: Vec<Value> = history
                .iter()
                .map(|m| json!({"role": m.role, "content": m.content}))
                .collect();
            let body = json!({
                "model": model,
                "max_tokens": 2048,
                "system": system_prompt,
                "messages": msgs,
                "temperature": temperature,
            });
            let url = format!("{base}/v1/messages");
            let mut resp = agent
                .post(&url)
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .send_json(body)
                .map_err(|e| format!("Anthropic unreachable: {e}"))?;
            let status = resp.status().as_u16();
            let v: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("HTTP {status}, unreadable JSON: {e}"))?;
            if status >= 400 {
                let err = v["error"]["message"].as_str().unwrap_or("request failed");
                return Err(format!("Anthropic HTTP {status}: {err}"));
            }
            v["content"][0]["text"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| "Anthropic returned an empty reply.".into())
        }
        _ => {
            // OpenAI-compatible (LM Studio, OpenAI, DeepSeek, Meta, OpenRouter, Custom)
            let mut msgs = vec![json!({"role": "system", "content": system_prompt})];
            for m in history {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            let body = json!({
                "model": model,
                "messages": msgs,
                "temperature": temperature,
                "stream": false,
            });
            let url = if base.ends_with("/v1") {
                format!("{base}/chat/completions")
            } else {
                format!("{base}/v1/chat/completions")
            };
            let mut req = agent.post(&url);
            if let Some(key) = cfg.get_api_key(kind) {
                req = req.header("Authorization", &format!("Bearer {key}"));
            } else if kind != ProviderKind::LMStudio && kind != ProviderKind::Custom {
                return Err(format!("{} API key missing.", provider_label(kind)));
            }
            let mut resp = req
                .send_json(body)
                .map_err(|e| format!("{} unreachable ({url}): {e}", provider_label(kind)))?;
            let status = resp.status().as_u16();
            let v: Value = resp
                .body_mut()
                .read_json()
                .map_err(|e| format!("HTTP {status}, unreadable JSON: {e}"))?;
            if status >= 400 {
                let err = v["error"]["message"]
                    .as_str()
                    .or_else(|| v["error"].as_str())
                    .unwrap_or("request failed");
                return Err(format!("HTTP {status}: {err}"));
            }
            v["choices"][0]["message"]["content"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| "Model returned an empty reply.".into())
        }
    }
}

fn extract_speak_request(reply: &str) -> Option<String> {
    for line in reply.lines() {
        if let Some(rest) = line.trim().strip_prefix("[TOOL:speak]") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}
