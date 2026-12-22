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
    /// The first-run wizard was finished (`None`/false: show it at start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboarding_done: Option<bool>,
    /// Chat dock: keep transcripts on disk (`None`: yes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_transcripts: Option<bool>,
    /// Chat dock: the user's own instructions, added to every prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_instructions: Option<String>,
}

/// The chat prompt keeps 2 KB for the user's instructions.
const MAX_CHAT_INSTRUCTIONS: usize = 2_000;

pub fn settings_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("settings.json"))
}

/// Stored settings, or an error when `settings.json` exists but cannot be read
/// or parsed. A missing or empty file is not an error (nothing stored yet).
pub fn load_checked() -> Result<Settings> {
    let path = settings_path()?;
    if !path.exists() {
        return Ok(Settings::default());
    }
    let text = std::fs::read_to_string(&path)?;
    if text.trim().is_empty() {
        return Ok(Settings::default());
    }
    serde_json::from_str(&text).map_err(|e| {
        Error::Invalid(format!(
            "{} is unreadable ({e}); fix or delete it, splatcraft will not overwrite it",
            path.display()
        ))
    })
}

/// Lenient read for the effective values: an unreadable file counts as
/// nothing stored. `settings_op` reports the problem (see `load_checked`).
pub fn load() -> Settings {
    load_checked().unwrap_or_default()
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
            let stored = load_checked()?;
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
            // Never overwrite a file we could not read: that would lose its contents.
            let mut s = load_checked()?;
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
            if let Some(v) = args.get("onboarding_done") {
                s.onboarding_done = if v.is_null() {
                    None
                } else {
                    Some(v.as_bool().ok_or_else(|| {
                        Error::Invalid("onboarding_done must be true, false or null".into())
                    })?)
                };
            }
            if let Some(v) = args.get("chat_transcripts") {
                s.chat_transcripts = if v.is_null() {
                    None
                } else {
                    Some(v.as_bool().ok_or_else(|| {
                        Error::Invalid("chat_transcripts must be true, false or null".into())
                    })?)
                };
            }
            if let Some(v) = args.get("chat_instructions") {
                let text = match v {
                    Value::Null => "",
                    Value::String(t) => t.trim(),
                    _ => {
                        return Err(Error::Invalid(
                            "chat_instructions must be text or null".into(),
                        ))
                    }
                };
                if text.len() > MAX_CHAT_INSTRUCTIONS {
                    return Err(Error::Invalid(format!(
                        "chat_instructions is longer than {MAX_CHAT_INSTRUCTIONS} bytes"
                    )));
                }
                s.chat_instructions = (!text.is_empty()).then(|| text.to_string());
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

        // Clearing a value with null.
        let c = settings_op(&json!({"action": "set", "marble_cap": null})).unwrap();
        assert_eq!(c["effective"]["marble_cap_source"], "default");
        assert!(settings_op(&json!({"action": "set", "marble_cap": -5})).is_err());
        let o = settings_op(&json!({"action": "set", "onboarding_done": true})).unwrap();
        assert_eq!(o["stored"]["onboarding_done"], true);
        assert!(settings_op(&json!({"action": "set", "onboarding_done": "yes"})).is_err());
        let o = settings_op(&json!({"action": "set", "onboarding_done": null})).unwrap();
        assert!(o["stored"].get("onboarding_done").is_none());
        assert!(settings_op(&json!({"action": "set", "marble_cap": 2_000_000})).is_err());
        let c = settings_op(&json!({"action": "set", "chat_transcripts": false,
            "chat_instructions": " Answer in German. "}))
        .unwrap();
        assert_eq!(c["stored"]["chat_transcripts"], false);
        assert_eq!(c["stored"]["chat_instructions"], "Answer in German.");
        let long = "x".repeat(MAX_CHAT_INSTRUCTIONS + 1);
        assert!(settings_op(&json!({"action": "set", "chat_instructions": long})).is_err());
        assert!(settings_op(&json!({"action": "bogus"})).is_err());
    }

    #[test]
    fn corrupt_settings_are_reported_and_never_overwritten() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::remove_var("SPLATCRAFT_ROOT");
        std::env::remove_var("SPLATCRAFT_MARBLE_CAP");
        let path = d.path().join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();

        let g = settings_op(&json!({"action": "get"})).unwrap_err();
        assert_eq!(g.error_type(), "invalid");
        assert!(g.to_string().contains("unreadable"));
        assert!(settings_op(&json!({"action": "set", "marble_cap": 100})).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        // Effective values fall back to defaults, never to garbage.
        assert_eq!(effective_marble_cap(), (DEFAULT_CAP, "default"));
    }
}
