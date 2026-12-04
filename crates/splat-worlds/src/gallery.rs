//! Public World Labs Marble community gallery (`worlds:by-tag`).
//!
//! No API key or credits required. Returns public community worlds and their
//! `.spz` URLs so users can browse, reuse prompts (with creator attribution),
//! and download public `.spz` splats directly into the local library.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::assets::MAX_ASSET_BYTES;
use crate::client::map_status;
use crate::error::{Result, WorldsError};

pub const GALLERY_API: &str = "https://api.worldlabs.ai/api/v1/worlds:by-tag";
pub const GALLERY_TAGS: &[&str] = &[
    "curated", "stylized", "realism", "interior", "hq", "fantasy", "sci-fi",
];

pub fn validate_tag(tag: &str) -> Result<()> {
    if GALLERY_TAGS.contains(&tag) {
        Ok(())
    } else {
        Err(WorldsError::Invalid(format!(
            "unknown gallery tag '{tag}' (known: {})",
            GALLERY_TAGS.join(", ")
        )))
    }
}

/// Flatten a raw `worlds:by-tag` world JSON into a compact gallery entry.
pub fn format_entry(w: &Value) -> Value {
    let id = w.get("id").and_then(Value::as_str).unwrap_or("");
    let display_name = w
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(id);
    let owner = w
        .pointer("/application_data/owner_username")
        .and_then(Value::as_str)
        .unwrap_or("");
    let likes = w
        .pointer("/stats/like_count")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let prompt = w
        .pointer("/generation_input/prompt/text_prompt")
        .or_else(|| w.pointer("/generation_input/original_text_prompt"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let model = w
        .pointer("/generation_input/model")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tags: Vec<String> = w
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let spz_urls: Vec<String> = w
        .pointer("/generation_output/spz_urls")
        .and_then(Value::as_object)
        .map(|m| {
            m.values()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    json!({
        "id": id,
        "display_name": display_name,
        "owner": owner,
        "like_count": likes,
        "tags": tags,
        "model": model,
        "prompt": prompt,
        "spz_urls": spz_urls,
        "marble_url": format!("https://marble.worldlabs.ai/world/{id}"),
    })
}

pub fn matches_query(entry: &Value, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let fields = [
        entry["display_name"].as_str().unwrap_or(""),
        entry["prompt"].as_str().unwrap_or(""),
        entry["owner"].as_str().unwrap_or(""),
    ];
    let hay = fields.join(" ").to_ascii_lowercase();
    q.split_whitespace().all(|tok| hay.contains(tok))
}

/// Fetch one page of public Marble gallery worlds by tag (no API key required).
pub fn browse(
    tag: &str,
    page_size: u64,
    page_token: Option<&str>,
    query: Option<&str>,
) -> Result<Value> {
    validate_tag(tag)?;
    let size = page_size.clamp(1, 50);
    let body = json!({
        "page_size": size,
        "page_token": page_token.unwrap_or(""),
        "tag": tag,
    });
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    let resp = http
        .post(GALLERY_API)
        .header("Referer", "https://marble.worldlabs.ai/")
        .json(&body)
        .send()
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(map_status(status, &text));
    }
    let data: Value = serde_json::from_str(&text).map_err(|e| WorldsError::Api {
        status,
        message: format!("gallery response was not JSON: {e}"),
    })?;
    let raw_worlds = data
        .get("worlds")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut entries: Vec<Value> = raw_worlds.iter().map(format_entry).collect();
    if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
        entries.retain(|e| matches_query(e, q));
    }
    Ok(json!({
        "tag": tag,
        "next_page_token": data.get("next_page_token").and_then(Value::as_str).unwrap_or(""),
        "count": entries.len(),
        "entries": entries,
    }))
}

fn clean_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if s.is_empty() {
        "gallery_world".to_string()
    } else {
        s
    }
}

/// Download a public gallery `.spz` URL directly to `<dest_dir>/<name>.spz`.
pub fn download_public_spz(
    url: &str,
    dest_dir: &Path,
    name: &str,
    overwrite: bool,
) -> Result<Value> {
    if !url.starts_with("https://") {
        return Err(WorldsError::Invalid(
            "gallery spz url must start with https://".into(),
        ));
    }
    std::fs::create_dir_all(dest_dir)?;
    let path = dest_dir.join(format!("{}.spz", clean_stem(name)));
    if path.exists() && !overwrite {
        return Ok(json!({
            "status": "exists",
            "path": path.to_string_lossy(),
        }));
    }
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    let resp = http
        .get(url)
        .send()
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(map_status(status, ""));
    }
    let mut out = Vec::new();
    resp.take(MAX_ASSET_BYTES.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| WorldsError::Network(e.to_string()))?;
    if out.len() as u64 > MAX_ASSET_BYTES {
        return Err(WorldsError::Invalid(format!(
            "download exceeds {MAX_ASSET_BYTES} bytes"
        )));
    }
    let tmp = path.with_extension("spz.tmp");
    std::fs::write(&tmp, &out)?;
    std::fs::rename(&tmp, &path)?;
    Ok(json!({
        "status": "downloaded",
        "path": path.to_string_lossy(),
        "bytes": out.len(),
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn format_and_filter_gallery_entries() {
        let raw = json!({
            "id": "w-abc",
            "display_name": "Cyberpunk Alley",
            "application_data": {"owner_username": "alice"},
            "stats": {"like_count": 42},
            "tags": ["curated", "sci-fi"],
            "generation_input": {
                "model": "marble-1.1",
                "prompt": {"text_prompt": "rainy neon street in Tokyo"}
            },
            "generation_output": {
                "spz_urls": {"500k": "https://cdn.worldlabs.ai/w-abc.spz"}
            }
        });
        let e = format_entry(&raw);
        assert_eq!(e["id"], "w-abc");
        assert_eq!(e["owner"], "alice");
        assert_eq!(e["like_count"], 42);
        assert_eq!(e["spz_urls"][0], "https://cdn.worldlabs.ai/w-abc.spz");
        assert!(matches_query(&e, "neon tokyo"));
        assert!(!matches_query(&e, "medieval castle"));
        assert!(validate_tag("curated").is_ok());
        assert!(validate_tag("invalid-tag").is_err());
    }

    #[test]
    fn sparse_entries_and_queries_do_not_panic() {
        let e = format_entry(&json!({"id": "w-1"}));
        assert_eq!(e["display_name"], "w-1", "falls back to the id");
        assert_eq!(e["owner"], "");
        assert_eq!(e["spz_urls"].as_array().map(Vec::len), Some(0));
        assert_eq!(e["marble_url"], "https://marble.worldlabs.ai/world/w-1");
        assert!(matches_query(&e, "   "), "blank query matches everything");
        // Original text prompt is used when the structured one is absent.
        let o = format_entry(
            &json!({"id": "w-2", "generation_input": {"original_text_prompt": "red barn"}}),
        );
        assert!(matches_query(&o, "barn"));
    }

    #[test]
    fn download_refuses_non_https_and_cleans_names_without_network() {
        let d = tempfile::tempdir().unwrap();
        let r = download_public_spz("http://example.com/a.spz", d.path(), "a", false);
        assert!(matches!(r, Err(WorldsError::Invalid(_))));
        let r = download_public_spz("file:///etc/passwd", d.path(), "a", false);
        assert!(matches!(r, Err(WorldsError::Invalid(_))));
        assert_eq!(clean_stem("../../evil name"), "______evil_name");
        assert_eq!(clean_stem(""), "gallery_world");
        // An existing file is reported, not re-downloaded or overwritten.
        std::fs::write(d.path().join("keep.spz"), b"x").unwrap();
        let kept =
            download_public_spz("https://example.invalid/k.spz", d.path(), "keep", false).unwrap();
        assert_eq!(kept["status"], "exists");
        assert_eq!(std::fs::read(d.path().join("keep.spz")).unwrap(), b"x");
    }
}
