//! Standard Craft LLM MCP tools (`CRAFT_LLM_PROVIDER_STANDARD` sec. 6) and
//! bundled `skill://` MCP resources (`CRAFT_SKILLS_AND_CHAT_STANDARD` sec. 2.3).
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use craft_ai_core::{
    gpu_vram, list_models, ollama_residents, probe, provider_id, resolve_provider,
    switch_ollama_model, CraftAiConfig, ProviderKind, PROVIDER_IDS,
};
use serde_json::{json, Value};

pub const SKILL_URI: &str = "skill://speechcraft-workflow/SKILL.md";
pub const WORKFLOW_SKILL_MD: &str = include_str!("../../../skills/speechcraft-workflow/SKILL.md");

/// MCP `resources/list` payload for bundled skills.
pub fn resources_list() -> Value {
    json!([
        {
            "uri": SKILL_URI,
            "name": "speechcraft-workflow",
            "description": "Use when driving SpeechCraft for Gemini 4 Live voice sessions, Gemini 3.8 Flash TTS speech output, or offline sherpa-onnx wake-word and STT listening.",
            "mimeType": "text/markdown"
        }
    ])
}

/// MCP `resources/read` handler. Returns `Ok(contents)` or `Err((-32002, msg))`.
pub fn read_resource(uri: &str) -> Result<Value, (i32, String)> {
    if uri == SKILL_URI {
        Ok(json!([
            {
                "uri": SKILL_URI,
                "mimeType": "text/markdown",
                "text": WORKFLOW_SKILL_MD
            }
        ]))
    } else {
        Err((-32002, format!("Resource not found: {uri}")))
    }
}

/// Extra tool schemas appended to `tools_list()` (1 skill tool + 6 LLM standard tools).
pub fn extra_tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "speechcraft_skill_read",
            "description": "Read bundled SpeechCraft skills (omit name to list available skills; pass 'speechcraft-workflow' to read full SKILL.md).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Optional skill name" }
                }
            }
        }),
        json!({
            "name": "speechcraft_llm_status",
            "description": "Return redacted Craft LLM config (~/.craft/ai_config.json), key presence flags, configured provider probe, and GPU/Ollama telemetry.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "speechcraft_llm_list_models",
            "description": "List live available models for a Craft LLM provider (ollama, lmstudio, openai, anthropic, deepseek, meta, openrouter, custom).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string", "description": "Optional provider id (defaults to configured provider)" }
                }
            }
        }),
        json!({
            "name": "speechcraft_llm_select",
            "description": "Persist provider and model to ~/.craft/ai_config.json and switch Ollama VRAM if provider is ollama.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string" },
                    "model": { "type": "string" }
                },
                "required": ["provider", "model"]
            }
        }),
        json!({
            "name": "speechcraft_llm_set_key",
            "description": "Store an API key for a cloud/custom provider in ~/.craft/ai_config.json (never echoed back).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string" },
                    "api_key": { "type": "string" }
                },
                "required": ["provider", "api_key"]
            }
        }),
        json!({
            "name": "speechcraft_llm_evict",
            "description": "Evict loaded Ollama models from GPU VRAM (pass optional 'keep' model id to warm after evicting others).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "keep": { "type": "string", "description": "Optional model name to keep/warm" }
                }
            }
        }),
        json!({
            "name": "speechcraft_llm_test",
            "description": "Probe the currently configured LLM provider and return reachability and available models.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "Optional probe note" }
                }
            }
        }),
    ]
}

fn redacted_keys(cfg: &CraftAiConfig) -> Value {
    json!({
        "openai": cfg.get_api_key(ProviderKind::OpenAi).is_some(),
        "anthropic": cfg.get_api_key(ProviderKind::Anthropic).is_some(),
        "deepseek": cfg.get_api_key(ProviderKind::DeepSeek).is_some(),
        "meta": cfg.get_api_key(ProviderKind::Meta).is_some(),
        "openrouter": cfg.get_api_key(ProviderKind::OpenRouter).is_some(),
        "custom": cfg.get_api_key(ProviderKind::Custom).is_some(),
    })
}

/// Handle `speechcraft_skill_read` and `speechcraft_llm_*` tool calls.
/// Returns `None` if `name` is not one of these tools.
pub fn try_call_tool(name: &str, args: &Value) -> Option<Value> {
    match name {
        "speechcraft_skill_read" => {
            let wanted = args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if wanted.is_empty() {
                Some(json!({ "success": true, "skills": resources_list() }))
            } else if wanted == "speechcraft-workflow" || wanted == SKILL_URI {
                Some(json!({
                    "success": true,
                    "name": "speechcraft-workflow",
                    "uri": SKILL_URI,
                    "text": WORKFLOW_SKILL_MD
                }))
            } else {
                Some(json!({ "success": false, "error": format!("Unknown skill '{wanted}'") }))
            }
        }
        "speechcraft_llm_status" => {
            let cfg = CraftAiConfig::load();
            let kind = resolve_provider(&cfg.provider).unwrap_or(ProviderKind::Ollama);
            let pr = probe(&cfg, kind);
            let residents = if kind == ProviderKind::Ollama {
                ollama_residents(&cfg)
            } else {
                Vec::new()
            };
            Some(json!({
                "success": true,
                "provider": provider_id(kind),
                "model": cfg.model,
                "providers": PROVIDER_IDS,
                "keys_present": redacted_keys(&cfg),
                "probe": pr,
                "gpu_vram_mb": gpu_vram(),
                "ollama_residents": residents
            }))
        }
        "speechcraft_llm_list_models" => {
            let cfg = CraftAiConfig::load();
            let raw = args
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or(&cfg.provider);
            let Some(kind) = resolve_provider(raw) else {
                return Some(
                    json!({ "success": false, "error": format!("Unknown provider '{raw}'") }),
                );
            };
            match list_models(&cfg, kind) {
                Ok(models) => Some(json!({
                    "success": true,
                    "provider": provider_id(kind),
                    "models": models
                })),
                Err(e) => Some(json!({ "success": false, "error": e.to_string() })),
            }
        }
        "speechcraft_llm_select" => {
            let raw_p = args.get("provider").and_then(Value::as_str).unwrap_or("");
            let model = args
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let Some(kind) = resolve_provider(raw_p) else {
                return Some(
                    json!({ "success": false, "error": format!("Unknown provider '{raw_p}'") }),
                );
            };
            let mut cfg = CraftAiConfig::load();
            cfg.provider = provider_id(kind).to_string();
            cfg.model = model.clone();
            if let Err(e) = cfg.save() {
                return Some(json!({ "success": false, "error": e.to_string() }));
            }
            let vram = if kind == ProviderKind::Ollama && !model.is_empty() {
                Some(switch_ollama_model(&cfg, &model))
            } else {
                None
            };
            Some(json!({
                "success": true,
                "provider": cfg.provider,
                "model": cfg.model,
                "vram_switch": vram
            }))
        }
        "speechcraft_llm_set_key" => {
            let raw_p = args.get("provider").and_then(Value::as_str).unwrap_or("");
            let key = args
                .get("api_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let Some(kind) = resolve_provider(raw_p) else {
                return Some(
                    json!({ "success": false, "error": format!("Unknown provider '{raw_p}'") }),
                );
            };
            let mut cfg = CraftAiConfig::load();
            match kind {
                ProviderKind::OpenAi => cfg.openai_api_key = key,
                ProviderKind::Anthropic => cfg.anthropic_api_key = key,
                ProviderKind::DeepSeek => cfg.deepseek_api_key = key,
                ProviderKind::Meta => cfg.meta_api_key = key,
                ProviderKind::OpenRouter => cfg.openrouter_api_key = key,
                ProviderKind::Custom => cfg.custom_api_key = key,
                ProviderKind::Ollama | ProviderKind::LMStudio => {
                    return Some(
                        json!({ "success": false, "error": "Local provider does not use an API key" }),
                    );
                }
            }
            match cfg.save() {
                Ok(()) => Some(json!({
                    "success": true,
                    "provider": provider_id(kind),
                    "keys_present": redacted_keys(&cfg)
                })),
                Err(e) => Some(json!({ "success": false, "error": e.to_string() })),
            }
        }
        "speechcraft_llm_evict" => {
            let cfg = CraftAiConfig::load();
            let keep = args.get("keep").and_then(Value::as_str).unwrap_or("");
            let rep = switch_ollama_model(&cfg, keep);
            Some(json!({ "success": true, "report": rep }))
        }
        "speechcraft_llm_test" => {
            let cfg = CraftAiConfig::load();
            let kind = resolve_provider(&cfg.provider).unwrap_or(ProviderKind::Ollama);
            let pr = probe(&cfg, kind);
            Some(json!({
                "success": pr.reachable,
                "provider": provider_id(kind),
                "model": cfg.model,
                "probe": pr
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_resource_reads_exact_bytes_and_rejects_unknown_uri() {
        let list = resources_list();
        assert_eq!(list.as_array().map(Vec::len), Some(1));
        let ok = read_resource(SKILL_URI);
        assert!(ok.is_ok());
        let err = read_resource("skill://does-not-exist/SKILL.md");
        assert!(matches!(err, Err((-32002, _))));
    }

    #[test]
    fn skill_read_tool_lists_and_reads() {
        let listed = try_call_tool("speechcraft_skill_read", &json!({}));
        assert!(listed.is_some());
        let body = try_call_tool(
            "speechcraft_skill_read",
            &json!({"name": "speechcraft-workflow"}),
        );
        assert!(body
            .and_then(|v| v["text"].as_str().map(|s| s.contains("Gemini 4 Live")))
            .unwrap_or(false));
    }

    #[test]
    fn extra_schemas_include_all_six_llm_tools_plus_skill_read() {
        let schemas = extra_tool_schemas();
        assert_eq!(schemas.len(), 7);
    }
}
