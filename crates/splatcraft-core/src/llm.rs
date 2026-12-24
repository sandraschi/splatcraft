//! `llm` op: the shared LLM choice (`~/.craft/ai_config.json`, used by every
//! craft app) for agents and the CLI. Provider table, listing, VRAM switching
//! and the test call come from the shared `craft-ai-core`.
//!
//! No action takes or returns an API key: only the owner enters one, in
//! Settings > LLM. `status` says where a key comes from, never what it is.

use craft_ai_core::chat::{chat, Cancel, ChatMessage, ChatReply, ChatRequest};
use craft_ai_core::{
    default_endpoint, gpu_vram, keys, list_models, ollama_residents, probe, provider_id,
    resolve_provider, switch_ollama_model, AiError, CraftAiConfig, KeySource, ProviderKind,
};
use serde_json::{json, Map, Value};

use crate::error::{Error, Result};
use crate::paths::str_arg;

const MAX_PROMPT: usize = 500;
const MAX_REPLY: usize = 500;

pub fn llm(args: &Value) -> Result<Value> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    match action {
        "status" => Ok(status(&CraftAiConfig::load())),
        "list_models" => list(args),
        "select" => select(args),
        "evict" => evict(args),
        "test" => test(args),
        "set_key" => Err(Error::Unsupported(
            "API keys are entered by the owner in Settings > LLM, never through a tool or the \
             command line. An environment variable such as OPENAI_API_KEY works too."
                .into(),
        )),
        other => Err(Error::Invalid(format!(
            "unknown action '{other}' (status, list_models, select, evict, test)"
        ))),
    }
}

fn ai(e: AiError) -> Error {
    match e {
        AiError::Config(m) => Error::Invalid(m),
        other => Error::Network(other.to_string()),
    }
}

fn provider(raw: &str) -> Result<ProviderKind> {
    resolve_provider(raw).ok_or_else(|| {
        Error::Invalid(format!(
            "unknown provider '{raw}' ({})",
            craft_ai_core::PROVIDER_IDS.join(", ")
        ))
    })
}

/// The endpoint for display. A URL can carry a password (`user:pass@host`).
fn shown(url: &str) -> &str {
    if url.contains('@') {
        "(set; contains credentials, not shown)"
    } else {
        url
    }
}

fn status(cfg: &CraftAiConfig) -> Value {
    let kind = resolve_provider(&cfg.provider);
    let sources: Map<String, Value> = keys::KEYED
        .into_iter()
        .map(|k| {
            let from = cfg.key_source(k).map(|s| match s {
                KeySource::Store => "credential_store",
                KeySource::Env => "env",
                KeySource::Config => "config_file_plain_text",
            });
            (provider_id(k).to_string(), json!(from))
        })
        .collect();
    let probed = kind.map(|k| {
        let p = probe(cfg, k);
        json!({"reachable": p.reachable, "models": p.models.len(), "note": p.note,
               "selected_is_available": p.models.contains(&cfg.model)})
    });
    let loaded: Vec<Value> = ollama_residents(cfg)
        .iter()
        .map(|r| json!({"model": r.name, "vram_mb": r.size_vram_mb}))
        .collect();
    json!({
        "success": true,
        "provider": kind.map_or(cfg.provider.clone(), |k| provider_id(k).to_string()),
        "provider_known": kind.is_some(),
        "model": cfg.model,
        "endpoint": kind.map(|k| shown(&default_endpoint(cfg, k)).to_string()),
        "key_sources": sources,
        "probe": probed,
        "ollama_loaded": loaded,
        "gpu_vram_mb": gpu_vram().map(|(used, total)| json!({"used": used, "total": total})),
    })
}

fn list(args: &Value) -> Result<Value> {
    let cfg = CraftAiConfig::load();
    let kind = match args.get("provider").and_then(Value::as_str) {
        Some(p) => provider(p)?,
        None => provider(&cfg.provider)?,
    };
    let models = list_models(&cfg, kind).map_err(ai)?;
    Ok(json!({"success": true, "provider": provider_id(kind), "models": models}))
}

fn select(args: &Value) -> Result<Value> {
    let kind = provider(str_arg(args, "provider")?)?;
    let model = str_arg(args, "model")?.trim();
    let mut cfg = CraftAiConfig::load();
    // Refuse a model the provider does not have, before anything is changed.
    let models = list_models(&cfg, kind).map_err(ai)?;
    if !models.iter().any(|m| m == model) {
        return Err(Error::NotFound(format!(
            "{} has no model '{model}'; see action=list_models",
            provider_id(kind)
        )));
    }
    cfg.provider = provider_id(kind).to_string();
    cfg.model = model.to_string();
    cfg.save().map_err(ai)?;
    let vram = (kind == ProviderKind::Ollama).then(|| {
        let r = switch_ollama_model(&cfg, model);
        json!({"unloaded": r.evicted, "loaded": r.warmed})
    });
    Ok(
        json!({"success": true, "provider": cfg.provider, "model": cfg.model, "ollama": vram,
              "note": "shared by all craft apps"}),
    )
}

fn evict(args: &Value) -> Result<Value> {
    let keep = args.get("keep").and_then(Value::as_str).unwrap_or("");
    let r = switch_ollama_model(&CraftAiConfig::load(), keep);
    if !r.engine {
        return Err(Error::Network("Ollama does not answer".into()));
    }
    Ok(json!({"success": true, "unloaded": r.evicted, "kept_loaded": r.warmed}))
}

fn test(args: &Value) -> Result<Value> {
    let prompt = match args.get("prompt").and_then(Value::as_str) {
        Some(p) if p.len() > MAX_PROMPT => {
            return Err(Error::Invalid(format!(
                "prompt is longer than {MAX_PROMPT} bytes"
            )))
        }
        Some(p) if !p.trim().is_empty() => p,
        _ => "Reply with exactly: OK",
    };
    let cfg = CraftAiConfig::load();
    let req = ChatRequest {
        messages: vec![ChatMessage::user(prompt)],
        tools: Vec::new(),
        max_tokens: 200,
        num_ctx: Some(4096),
    };
    let start = std::time::Instant::now();
    let out = chat(&cfg, &req, &Cancel::default()).map_err(ai)?;
    let ChatReply::Text(text) = out.reply else {
        return Err(Error::Api(
            "the model answered with a tool call, not text".into(),
        ));
    };
    Ok(json!({
        "success": true,
        "provider": cfg.provider,
        "model": cfg.model,
        "ms": u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        "reply": text.chars().take(MAX_REPLY).collect::<String>(),
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn status_never_carries_a_key_or_a_password_in_the_endpoint() {
        let cfg = CraftAiConfig {
            provider: "custom".into(),
            custom_endpoint: "http://me:hunter2@127.0.0.1:1".into(),
            custom_api_key: "sk-SECRET".into(),
            ..Default::default()
        };
        let v = status(&cfg);
        let text = v.to_string();
        assert!(
            !text.contains("SECRET") && !text.contains("hunter2"),
            "{text}"
        );
        assert_eq!(v["key_sources"]["custom"], "config_file_plain_text");
    }

    #[test]
    fn no_action_takes_a_key() {
        let e = llm(&json!({"action": "set_key", "provider": "openai", "api_key": "sk-SECRET"}))
            .unwrap_err();
        assert_eq!(e.error_type(), "unsupported");
        assert!(!e.to_string().contains("SECRET"));
        for t in crate::tools::tools_list().as_array().unwrap() {
            assert!(
                !t["inputSchema"].to_string().contains("api_key"),
                "{}",
                t["name"]
            );
        }
    }
}
