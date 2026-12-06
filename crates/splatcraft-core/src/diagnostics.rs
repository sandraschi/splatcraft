//! `diagnostics`: one report for the Diagnostics page, the first-run wizard
//! and bug reports. Local checks only, except `online=true`, which also asks
//! World Labs for the account (free) and probes the local LLM runtimes.
//! Never includes a secret value: keys are reported as set / not set.

use std::time::Duration;

use serde_json::{json, Value};

use crate::error::Result;
use crate::train::abs;
use crate::worlds::data_dir;

const LLM_PROBES: &[(&str, &str, &str)] = &[
    ("ollama", "http://127.0.0.1:11434", "/api/tags"),
    ("lmstudio", "http://127.0.0.1:1234", "/v1/models"),
];

/// Model names from an Ollama `/api/tags` or OpenAI-style `/v1/models` reply.
pub(crate) fn model_names(v: &Value) -> Vec<String> {
    let from = |arr: &Value, key: &str| -> Vec<String> {
        arr.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m[key].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut names = from(&v["models"], "name");
    names.extend(from(&v["data"], "id"));
    names
}

fn probe_llms() -> Vec<Value> {
    let Ok(http) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    else {
        return Vec::new();
    };
    LLM_PROBES
        .iter()
        .map(
            |(name, base, path)| match http.get(format!("{base}{path}")).send() {
                Ok(r) if r.status().is_success() => {
                    let models = r
                        .json::<Value>()
                        .map(|v| model_names(&v))
                        .unwrap_or_default();
                    json!({"runtime": name, "url": base, "reachable": true, "models": models})
                }
                Ok(r) => json!({"runtime": name, "url": base, "reachable": false,
                            "error": format!("HTTP {}", r.status())}),
                Err(_) => json!({"runtime": name, "url": base, "reachable": false,
                             "error": "not running"}),
            },
        )
        .collect()
}

fn tail(path: &std::path::Path, n: usize) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|t| {
            let lines: Vec<&str> = t.lines().collect();
            lines[lines.len().saturating_sub(n)..]
                .iter()
                .map(|s| s.chars().take(300).collect())
                .collect()
        })
        .unwrap_or_default()
}

pub fn diagnostics(args: &Value) -> Result<Value> {
    let online = args.get("online").and_then(Value::as_bool).unwrap_or(false);
    let data = abs(data_dir()?)?;
    let engines = crate::engines::engine_status();
    let missing: Vec<Value> = engines["engines"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|e| e["status"] != "up")
                .map(|e| e["engine"].clone())
                .collect()
        })
        .unwrap_or_default();
    let secrets = crate::secrets::status().unwrap_or_else(|e| json!({"error": e.to_string()}));
    let jobs = splat_train::job::list(&data, 1).unwrap_or_default();
    let last_job_log = jobs
        .first()
        .and_then(|j| j["id"].as_str())
        .map(|id| tail(&data.join("jobs").join(id).join("log.txt"), 15))
        .unwrap_or_default();
    let mut out = json!({
        "success": true,
        "version": crate::VERSION,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "data_dir": data.to_string_lossy(),
        "data_dir_exists": data.is_dir(),
        "engines": {"up": engines["up"], "total": engines["total"], "missing": missing,
                    "tools_dir": engines["tools_dir"]},
        "secrets": secrets,
        "asset_server": crate::serve::serve(&json!({"action": "status"})).unwrap_or(Value::Null),
        "logs": {"serve": tail(&data.join("serve.log"), 15), "last_job": last_job_log},
    });
    if online {
        out["worldlabs"] = crate::worlds::worlds(&json!({"action": "account"}))
            .unwrap_or_else(|e| json!({"success": false, "error": e.to_string()}));
        out["llm"] = json!(probe_llms());
    } else {
        out["note"] =
            json!("local checks only; online=true also checks World Labs and local LLM runtimes");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn model_names_from_both_shapes() {
        let ollama = json!({"models": [{"name": "qwen3:8b"}, {"name": "nomic-embed-text"}]});
        let lms = json!({"data": [{"id": "gemma-4-12b"}]});
        assert_eq!(model_names(&ollama), vec!["qwen3:8b", "nomic-embed-text"]);
        assert_eq!(model_names(&lms), vec!["gemma-4-12b"]);
        assert!(model_names(&json!({})).is_empty());
    }

    #[test]
    fn offline_report_has_no_secret_values() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::set_var("WORLDLABS_API_KEY", "sk-test-not-a-real-key-123");
        let r = diagnostics(&json!({})).unwrap();
        std::env::remove_var("WORLDLABS_API_KEY");
        assert_eq!(r["success"], true);
        assert!(r.get("worldlabs").is_none(), "offline by default");
        assert!(!r.to_string().contains("sk-test-not-a-real-key-123"));
    }
}
