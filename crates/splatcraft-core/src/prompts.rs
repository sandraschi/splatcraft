//! Saved prompt library (`<data>/prompts.json`).
//!
//! Stores reusable prompts for World Labs Marble generation (and optional
//! attribution when reusing community/gallery prompts).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::paths::str_arg;
use crate::worlds::data_dir;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedPrompt {
    pub id: String,
    pub name: String,
    pub prompt: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_author: Option<String>,
    pub updated_secs: u64,
}

fn default_kind() -> String {
    "text".to_string()
}

fn default_model() -> String {
    "marble-1.1".to_string()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn prompts_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("prompts.json"))
}

fn load_all() -> Result<Vec<SavedPrompt>> {
    let p = prompts_path()?;
    if !p.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&p)?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&text).map_err(|e| Error::Invalid(format!("corrupt prompts.json: {e}")))
}

fn save_all(items: &[SavedPrompt]) -> Result<PathBuf> {
    let p = prompts_path()?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(items)
        .map_err(|e| Error::Invalid(format!("cannot serialize prompts: {e}")))?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{body}\n"))?;
    std::fs::rename(&tmp, &p)?;
    Ok(p)
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        format!("prompt-{}", now_secs())
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    if args.get(key).is_none_or(Value::is_null) {
        Ok(None)
    } else {
        str_arg(args, key).map(Some)
    }
}

pub fn prompts(args: &Value) -> Result<Value> {
    let action = opt_str(args, "action")?.unwrap_or("list");
    match action {
        "list" => {
            let query = opt_str(args, "query")?.map(str::to_ascii_lowercase);
            let tag = opt_str(args, "tag")?.map(str::to_ascii_lowercase);
            let mut items = load_all()?;
            items.sort_by_key(|a| std::cmp::Reverse(a.updated_secs));
            let filtered: Vec<SavedPrompt> = items
                .into_iter()
                .filter(|item| {
                    query.as_deref().is_none_or(|q| {
                        item.name.to_ascii_lowercase().contains(q)
                            || item.prompt.to_ascii_lowercase().contains(q)
                    })
                })
                .filter(|item| {
                    tag.as_deref()
                        .is_none_or(|t| item.tags.iter().any(|x| x.to_ascii_lowercase() == t))
                })
                .collect();
            Ok(json!({
                "success": true,
                "count": filtered.len(),
                "path": prompts_path()?.to_string_lossy(),
                "items": filtered,
            }))
        }
        "save" => {
            let name = str_arg(args, "name")?.trim().to_string();
            let prompt = str_arg(args, "prompt")?.trim().to_string();
            if name.is_empty() || prompt.is_empty() {
                return Err(Error::Invalid("name and prompt must not be empty".into()));
            }
            let id = opt_str(args, "id")?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| slug(&name));
            let kind = opt_str(args, "kind")?.unwrap_or("text").to_string();
            let model = opt_str(args, "model")?.unwrap_or("marble-1.1").to_string();
            let tags: Vec<String> = args
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let credit_author = opt_str(args, "credit_author")?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let entry = SavedPrompt {
                id: id.clone(),
                name,
                prompt,
                kind,
                model,
                tags,
                credit_author,
                updated_secs: now_secs(),
            };
            let mut items = load_all()?;
            if let Some(existing) = items.iter_mut().find(|x| x.id == id) {
                *existing = entry.clone();
            } else {
                items.push(entry.clone());
            }
            let path = save_all(&items)?;
            Ok(json!({
                "success": true,
                "path": path.to_string_lossy(),
                "item": entry,
                "count": items.len(),
            }))
        }
        "delete" => {
            let id = str_arg(args, "id")?.trim();
            if id.is_empty() {
                return Err(Error::Invalid("id must not be empty".into()));
            }
            let mut items = load_all()?;
            let before = items.len();
            items.retain(|x| x.id != id);
            if items.len() == before {
                return Err(Error::NotFound(format!("no saved prompt with id '{id}'")));
            }
            let path = save_all(&items)?;
            Ok(json!({
                "success": true,
                "deleted": id,
                "path": path.to_string_lossy(),
                "count": items.len(),
            }))
        }
        other => Err(Error::Invalid(format!(
            "unknown prompts action '{other}' (known: list, save, delete)"
        ))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn save_list_filter_and_delete_prompts() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::remove_var("SPLATCRAFT_ROOT");

        let s = prompts(&json!({
            "action": "save",
            "name": "Misty Courtyard",
            "prompt": "a quiet Japanese courtyard after rain",
            "tags": ["realism", "exterior"],
            "credit_author": "sandra"
        }))
        .unwrap();
        assert_eq!(s["item"]["id"], "misty-courtyard");
        assert_eq!(s["count"], 1);

        let l = prompts(&json!({"action": "list", "tag": "realism"})).unwrap();
        assert_eq!(l["count"], 1);

        let q = prompts(&json!({"action": "list", "query": "courtyard"})).unwrap();
        assert_eq!(q["count"], 1);

        let del = prompts(&json!({"action": "delete", "id": "misty-courtyard"})).unwrap();
        assert_eq!(del["deleted"], "misty-courtyard");
        assert_eq!(del["count"], 0);
    }

    #[test]
    fn save_updates_in_place_and_bad_input_is_refused() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::remove_var("SPLATCRAFT_ROOT");

        prompts(&json!({"action": "save", "name": "Cave", "prompt": "a dark cave"})).unwrap();
        let again =
            prompts(&json!({"action": "save", "name": "Cave", "prompt": "a lit cave"})).unwrap();
        assert_eq!(
            again["count"], 1,
            "same name, same id: updated, not duplicated"
        );
        let l = prompts(&json!({"action": "list"})).unwrap();
        assert_eq!(l["items"][0]["prompt"], "a lit cave");
        assert_eq!(l["items"][0]["model"], "marble-1.1");

        let empty = prompts(&json!({"action": "save", "name": " ", "prompt": "x"})).unwrap_err();
        assert_eq!(empty.error_type(), "invalid");
        let missing = prompts(&json!({"action": "delete", "id": "nope"})).unwrap_err();
        assert_eq!(missing.error_type(), "not_found");
        assert!(prompts(&json!({"action": "bogus"})).is_err());

        // A corrupt file is an error, and saving does not overwrite it.
        std::fs::write(d.path().join("prompts.json"), "[{ broken").unwrap();
        assert!(prompts(&json!({"action": "list"})).is_err());
        assert!(prompts(&json!({"action": "save", "name": "x", "prompt": "y"})).is_err());
        assert_eq!(
            std::fs::read_to_string(d.path().join("prompts.json")).unwrap(),
            "[{ broken"
        );
    }
}
