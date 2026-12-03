//! Persisted user settings (`<data>/settings.json`).
//!
//! Environment variables (`SPLATCRAFT_MARBLE_CAP`, `SPLATCRAFT_TOOLS`) always
//! override stored values. API keys are never stored here (they live in the OS
//! credential store via `craft-secrets`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use splat_worlds::ledger::DEFAULT_CAP;

use crate::error::{Error, Result};
use crate::paths::str_arg;
use crate::worlds::data_dir;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marble_cap: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_dir: Option<String>,
}

pub fn settings_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("settings.json"))
}

pub fn load() -> Settings {
    let Ok(path) = settings_path() else {
        return Settings::default();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save(s: &Settings) -> Result<PathBuf> {
    let path = settings_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(s)
        .map_err(|e| Error::Invalid(format!("cannot serialize settings: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{body}\n"))?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Effective Marble spend cap and where it came from (`env`, `settings`, `default`).
pub fn effective_marble_cap() -> (u64, &'static str) {
    if let Ok(raw) = std::env::var("SPLATCRAFT_MARBLE_CAP") {
        if let Ok(v) = raw.trim().parse::<u64>() {
            return (v, "env");
        }
    }
    if let Some(v) = load().marble_cap {
        return (v, "settings");
    }
    (DEFAULT_CAP, "default")
}

/// Effective external tools directory and where it came from (`env`, `settings`, `default`, `none`).
pub fn effective_tools_dir() -> (Option<PathBuf>, &'static str) {
    if let Ok(raw) = std::env::var("SPLATCRAFT_TOOLS") {
        let t = raw.trim();
        if !t.is_empty() {
            return (Some(PathBuf::from(t)), "env");
        }
    }
    if let Some(t) = load().tools_dir.filter(|s| !s.trim().is_empty()) {
        return (Some(PathBuf::from(t.trim())), "settings");
    }
    let local = PathBuf::from("tools");
    if local.is_dir() {
        return (Some(local), "default");
    }
    (None, "none")
}

pub fn settings_op(args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("get");
    match action {
        "get" => {
            let stored = load();
            let (cap, cap_source) = effective_marble_cap();
            let (tools, tools_source) = effective_tools_dir();
            Ok(json!({
                "success": true,
                "path": settings_path()?.to_string_lossy(),
                "stored": stored,
                "effective": {
                    "marble_cap": cap,
                    "marble_cap_source": cap_source,
                    "tools_dir": tools.map(|p| p.to_string_lossy().into_owned()),
                    "tools_dir_source": tools_source,
                }
            }))
        }
        "set" => {
            let mut s = load();
            if let Some(v) = args.get("marble_cap") {
                if v.is_null() {
                    s.marble_cap = None;
                } else if let Some(n) = v.as_u64() {
                    if n > 1_000_000 {
                        return Err(Error::Invalid("marble_cap exceeds 1,000,000".into()));
                    }
                    s.marble_cap = Some(n);
                } else {
                    return Err(Error::Invalid(
                        "marble_cap must be a non-negative integer or null".into(),
                    ));
                }
            }
            if let Some(v) = args.get("tools_dir") {
                if v.is_null() {
                    s.tools_dir = None;
                } else {
                    let raw = str_arg(args, "tools_dir")?;
                    let trimmed = raw.trim();
                    s.tools_dir = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                }
            }
            let path = save(&s)?;
            let (cap, cap_source) = effective_marble_cap();
            let (tools, tools_source) = effective_tools_dir();
            Ok(json!({
                "success": true,
                "path": path.to_string_lossy(),
                "stored": s,
                "effective": {
                    "marble_cap": cap,
                    "marble_cap_source": cap_source,
                    "tools_dir": tools.map(|p| p.to_string_lossy().into_owned()),
                    "tools_dir_source": tools_source,
                }
            }))
        }
        other => Err(Error::Invalid(format!(
            "unknown settings action '{other}' (known: get, set)"
        ))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn round_trip_and_env_precedence() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::remove_var("SPLATCRAFT_ROOT");
        std::env::remove_var("SPLATCRAFT_MARBLE_CAP");
        std::env::remove_var("SPLATCRAFT_TOOLS");

        let g0 = settings_op(&json!({"action": "get"})).unwrap();
        assert_eq!(g0["effective"]["marble_cap"], DEFAULT_CAP);
        assert_eq!(g0["effective"]["marble_cap_source"], "default");

        let s1 = settings_op(&json!({
            "action": "set",
            "marble_cap": 6000,
            "tools_dir": "D:/Dev/tools/splatcraft"
        }))
        .unwrap();
        assert_eq!(s1["effective"]["marble_cap"], 6000);
        assert_eq!(s1["effective"]["marble_cap_source"], "settings");
        assert_eq!(s1["effective"]["tools_dir_source"], "settings");

        // Env overrides settings.
        std::env::set_var("SPLATCRAFT_MARBLE_CAP", "3000");
        let (cap, src) = effective_marble_cap();
        assert_eq!((cap, src), (3000, "env"));
        std::env::remove_var("SPLATCRAFT_MARBLE_CAP");
    }
}
