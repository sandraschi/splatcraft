//! Media sources for World Labs generation: a local paintings collection and
//! a Plex server. Neither op spends anything by itself: generation goes
//! through `worlds generate`, which stays a dry run unless `confirm_spend`.
//!
//! `paintings`: `<root>/<artist>/<title>.<jpg|png|...>`. The prompt always
//! names the painting and its artist ("Painting: {title} by {artist}."), as
//! worldlabs-mcp did. Root: `root` or `SPLATCRAFT_PAINTINGS_DIR`.
//!
//! `plex`: browse libraries, then cut a short clip with ffmpeg into
//! `<data>/plex/` for `worlds generate kind=video`. worldlabs-mcp cut the raw
//! download at 95 MB, which leaves a broken container, and generated without
//! asking; here the clip is re-encoded and generation is a separate, gated
//! step. Server: `url` or `PLEX_URL` (default http://127.0.0.1:32400). Token:
//! `PLEX_TOKEN` or the credential store (`splatcraft-cli secret set plex`),
//! never returned or logged.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::paths::resolve;
use crate::train::{abs, opt_str};
use crate::worlds::data_dir;

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];
const MAX_CLIP_SECS: u64 = 60;
const DEFAULT_PLEX: &str = "http://127.0.0.1:32400";

fn flag(args: &Value, k: &str) -> bool {
    args.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn uint(args: &Value, k: &str, default: u64) -> Result<u64> {
    match args.get(k).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .ok_or_else(|| Error::Invalid(format!("'{k}' must be a whole number"))),
    }
}

// ---------------- paintings ----------------

fn paintings_root(args: &Value) -> Result<PathBuf> {
    let raw = match opt_str(args, "root")? {
        Some(r) => r.to_string(),
        None => std::env::var("SPLATCRAFT_PAINTINGS_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                Error::Invalid(
                    "give root (the paintings folder, one subfolder per artist) or set \
                     SPLATCRAFT_PAINTINGS_DIR"
                        .into(),
                )
            })?,
    };
    let p = abs(resolve(&raw)?)?;
    if !p.is_dir() {
        return Err(Error::NotFound(format!(
            "paintings folder not found: {}",
            p.display()
        )));
    }
    Ok(p)
}

fn is_image(p: &Path) -> bool {
    p.is_file()
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// `rel` (as listed, `artist/file.jpg`) inside `root`, refusing escapes.
fn painting_path(root: &Path, rel: &str) -> Result<PathBuf> {
    if rel.contains("..") || Path::new(rel).is_absolute() || rel.contains(':') {
        return Err(Error::Outside(
            "painting path must be relative to the root".into(),
        ));
    }
    let p = root.join(rel);
    let canon = p
        .canonicalize()
        .map_err(|_| Error::NotFound(format!("painting not found: {rel}")))?;
    if !canon.starts_with(root.canonicalize()?) || !is_image(&canon) {
        return Err(Error::NotFound(format!("painting not found: {rel}")));
    }
    Ok(canon)
}

/// "Painting: {title} by {artist}. {extra}"
pub(crate) fn painting_prompt(artist: &str, title: &str, extra: Option<&str>) -> String {
    let mut s = format!("Painting: {title} by {artist}.");
    if let Some(e) = extra.map(str::trim).filter(|e| !e.is_empty()) {
        s.push(' ');
        s.push_str(e);
    }
    s
}

pub fn paintings(args: &Value) -> Result<Value> {
    let action = opt_str(args, "action")?.unwrap_or("list");
    let root = paintings_root(args)?;
    match action {
        "list" => {
            let filter = opt_str(args, "artist")?.map(str::to_ascii_lowercase);
            let mut artists = Vec::new();
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for d in dirs {
                let artist = d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if filter
                    .as_ref()
                    .is_some_and(|f| !artist.to_ascii_lowercase().contains(f))
                {
                    continue;
                }
                let mut files: Vec<String> = std::fs::read_dir(&d)?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| is_image(p))
                    .filter_map(|p| {
                        p.file_name()
                            .map(|n| format!("{artist}/{}", n.to_string_lossy()))
                    })
                    .collect();
                files.sort();
                if !files.is_empty() {
                    artists.push(json!({"artist": artist, "count": files.len(), "files": files}));
                }
            }
            Ok(json!({"success": true, "root": root.to_string_lossy(),
                      "artist_count": artists.len(), "artists": artists}))
        }
        "generate" => {
            let rel = crate::paths::str_arg(args, "path")?;
            let file = painting_path(&root, rel)?;
            let artist = file
                .parent()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let title = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let prompt = painting_prompt(&artist, &title, opt_str(args, "prompt")?);
            let mut g = json!({
                "action": "generate", "kind": "image",
                "file": file.to_string_lossy(), "prompt": prompt,
                "name": opt_str(args, "name")?.unwrap_or(&title),
                "confirm_spend": flag(args, "confirm_spend"),
            });
            for k in ["model", "seed"] {
                if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
                    g[k] = v.clone();
                }
            }
            let mut r = crate::worlds::worlds(&g)?;
            r["painting"] =
                json!({"artist": artist, "title": title, "file": file.to_string_lossy()});
            Ok(r)
        }
        other => Err(Error::Invalid(format!(
            "unknown paintings action '{other}' (known: list, generate)"
        ))),
    }
}

// ---------------- plex ----------------

fn plex_base(args: &Value) -> Result<String> {
    let raw = match opt_str(args, "url")? {
        Some(u) => u.to_string(),
        None => std::env::var("PLEX_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_PLEX.to_string()),
    };
    if !(raw.starts_with("http://") || raw.starts_with("https://")) {
        return Err(Error::Invalid(
            "Plex url must start with http:// or https://".into(),
        ));
    }
    Ok(raw.trim_end_matches('/').to_string())
}

/// Rating keys and section ids are numeric in Plex; refuse anything else so
/// nothing can be smuggled into a URL path.
fn plex_id<'a>(args: &'a Value, k: &str) -> Result<&'a str> {
    let v = crate::paths::str_arg(args, k)?;
    if v.is_empty() || v.len() > 20 || !v.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Invalid(format!("'{k}' must be a Plex numeric id")));
    }
    Ok(v)
}

struct Plex {
    base: String,
    token: String,
    http: reqwest::blocking::Client,
}

impl Plex {
    fn new(args: &Value) -> Result<Self> {
        let base = plex_base(args)?;
        let token = crate::secrets::plex_token()?;
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| Error::Network(format!("http client: {e}")))?;
        Ok(Self { base, token, http })
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let resp = self
            .http
            .get(format!("{}{path}", self.base))
            .header("X-Plex-Token", &self.token)
            .header("Accept", "application/json")
            .query(query)
            .send()
            .map_err(|e| {
                Error::Network(format!(
                    "Plex at {} did not answer: {}",
                    self.base,
                    e.without_url()
                ))
            })?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(Error::Auth(
                "Plex refused the token (401); store a valid one with `splatcraft-cli secret set plex`"
                    .into(),
            ));
        }
        if !status.is_success() {
            return Err(Error::Api(format!("Plex answered {status} for {path}")));
        }
        resp.json::<Value>()
            .map_err(|e| Error::Api(format!("Plex sent non-JSON for {path}: {e}")))
    }
}

/// Flat view of a Plex `Metadata` entry. Never includes the token.
pub(crate) fn plex_item(m: &Value) -> Value {
    let part = &m["Media"][0]["Part"][0];
    json!({
        "rating_key": m["ratingKey"],
        "type": m["type"],
        "title": m["title"],
        "show": m["grandparentTitle"],
        "season": m["parentIndex"],
        "episode": m["index"],
        "year": m["year"],
        "duration_secs": m["duration"].as_u64().map(|ms| ms / 1000),
        "summary": m["summary"].as_str().map(|s| s.chars().take(300).collect::<String>()),
        "video": m["Media"][0]["videoResolution"],
        "has_file": part["key"].is_string(),
    })
}

fn metadata(v: &Value) -> Vec<Value> {
    v["MediaContainer"]["Metadata"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

pub fn plex(args: &Value) -> Result<Value> {
    let action = opt_str(args, "action")?.unwrap_or("status");
    match action {
        "status" => {
            let base = plex_base(args)?;
            let token_set = crate::secrets::plex_token().is_ok();
            let reachable = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .ok()
                .and_then(|c| c.get(format!("{base}/identity")).send().ok())
                .map(|r| r.status().as_u16());
            let mut out = json!({"success": true, "url": base, "token_set": token_set,
                                 "reachable": reachable.is_some(), "identity_status": reachable});
            if token_set && reachable.is_some() {
                match Plex::new(args).and_then(|p| p.get("/", &[])) {
                    Ok(v) => {
                        out["server"] = v["MediaContainer"]["friendlyName"].clone();
                        out["version"] = v["MediaContainer"]["version"].clone();
                        out["authorized"] = json!(true);
                    }
                    Err(e) => {
                        out["authorized"] = json!(false);
                        out["auth_error"] = json!(e.to_string());
                    }
                }
            } else if !token_set {
                out["next"] = json!("store your Plex token: splatcraft-cli secret set plex (or set PLEX_TOKEN)");
            }
            Ok(out)
        }
        "libraries" => {
            let p = Plex::new(args)?;
            let v = p.get("/library/sections", &[])?;
            let libs: Vec<Value> = v["MediaContainer"]["Directory"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|d| json!({"section": d["key"], "title": d["title"], "type": d["type"]}))
                .collect();
            Ok(json!({"success": true, "libraries": libs}))
        }
        "browse" => {
            let p = Plex::new(args)?;
            let section = plex_id(args, "section")?;
            let size = uint(args, "page_size", 30)?.clamp(1, 100);
            let start = uint(args, "page", 0)?.saturating_mul(size);
            let v = p.get(
                &format!("/library/sections/{section}/all"),
                &[
                    ("X-Plex-Container-Start", start.to_string()),
                    ("X-Plex-Container-Size", size.to_string()),
                    ("sort", "titleSort".to_string()),
                ],
            )?;
            Ok(json!({"success": true, "total": v["MediaContainer"]["totalSize"],
                      "items": metadata(&v).iter().map(plex_item).collect::<Vec<_>>()}))
        }
        "episodes" => {
            let p = Plex::new(args)?;
            let key = plex_id(args, "rating_key")?;
            let v = p.get(&format!("/library/metadata/{key}/allLeaves"), &[])?;
            let items: Vec<Value> = metadata(&v).iter().take(200).map(plex_item).collect();
            Ok(json!({"success": true, "episodes": items}))
        }
        "item" => {
            let p = Plex::new(args)?;
            let key = plex_id(args, "rating_key")?;
            let v = p.get(&format!("/library/metadata/{key}"), &[])?;
            let m = metadata(&v)
                .into_iter()
                .next()
                .ok_or_else(|| Error::NotFound(format!("no Plex item {key}")))?;
            Ok(json!({"success": true, "item": plex_item(&m)}))
        }
        "clip" | "generate" => plex_clip(args, action == "generate"),
        other => Err(Error::Invalid(format!(
            "unknown plex action '{other}' (known: status, libraries, browse, episodes, item, clip, generate)"
        ))),
    }
}

fn plex_clip(args: &Value, then_generate: bool) -> Result<Value> {
    let p = Plex::new(args)?;
    let key = plex_id(args, "rating_key")?;
    let start = uint(args, "start_secs", 0)?;
    let secs = uint(args, "seconds", 20)?;
    if secs == 0 || secs > MAX_CLIP_SECS {
        return Err(Error::Invalid(format!(
            "seconds must be 1 to {MAX_CLIP_SECS}"
        )));
    }
    let v = p.get(&format!("/library/metadata/{key}"), &[])?;
    let m = metadata(&v)
        .into_iter()
        .next()
        .ok_or_else(|| Error::NotFound(format!("no Plex item {key}")))?;
    let part = m["Media"][0]["Part"][0]["key"]
        .as_str()
        .ok_or_else(|| Error::NotFound("this Plex item has no media file".into()))?
        .to_string();
    if !part.starts_with("/library/parts/") {
        return Err(Error::Api("unexpected Plex part key".into()));
    }
    if let Some(d) = m["duration"].as_u64().map(|ms| ms / 1000) {
        if start >= d {
            return Err(Error::Invalid(format!(
                "start_secs is past the end ({d} s)"
            )));
        }
    }
    let ffmpeg = splat_train::locate::locate(
        "SPLATCRAFT_FFMPEG",
        &["ffmpeg"],
        crate::train::tools_dir().as_deref(),
    )
    .ok_or_else(|| Error::Unsupported("ffmpeg not found (needed to cut the clip)".into()))?;
    let dir = abs(data_dir()?)?.join("plex");
    std::fs::create_dir_all(&dir)?;
    let out = dir.join(format!("plex-{key}-{start}s-{secs}s.mp4"));
    let title = m["title"].as_str().unwrap_or("Plex clip").to_string();
    let name = match m["grandparentTitle"].as_str() {
        Some(show) => format!("{show} - {title}"),
        None => title.clone(),
    };
    if !out.is_file() || flag(args, "overwrite") {
        // The token travels as an HTTP header, not in the URL. The ffmpeg
        // command line is never logged or returned.
        let header = format!("X-Plex-Token: {}\r\n", p.token);
        let url = format!("{}{part}", p.base);
        let cmd_args: Vec<String> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-y".into(),
            "-headers".into(),
            header,
            "-ss".into(),
            start.to_string(),
            "-t".into(),
            secs.to_string(),
            "-i".into(),
            url,
            "-map".into(),
            "0:v:0".into(),
            "-an".into(),
            "-vf".into(),
            "scale=-2:'min(720,ih)'".into(),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            "23".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            out.to_string_lossy().into_owned(),
        ];
        let (code, log) =
            crate::export::run_with_timeout(&ffmpeg, &cmd_args, Duration::from_secs(300))?;
        if code != Some(0) || !out.is_file() {
            let _ = std::fs::remove_file(&out);
            let tail: String = log.lines().rev().take(4).collect::<Vec<_>>().join(" | ");
            return Err(Error::Api(format!(
                "ffmpeg could not cut the clip (exit {code:?}): {}",
                tail.replace(&p.token, "<token>")
            )));
        }
    }
    let bytes = std::fs::metadata(&out)?.len();
    let mut result = json!({"success": true, "clip": out.to_string_lossy(), "bytes": bytes,
                            "seconds": secs, "start_secs": start, "name": name,
                            "item": plex_item(&m)});
    if then_generate {
        let mut g = json!({"action": "generate", "kind": "video",
                           "file": out.to_string_lossy(), "name": name,
                           "confirm_spend": flag(args, "confirm_spend")});
        for k in ["model", "seed", "prompt"] {
            if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
                g[k] = v.clone();
            }
        }
        result["generate"] = crate::worlds::worlds(&g)?;
    } else {
        result["next"] = json!("generate a world from it: worlds generate kind=video file=<clip> (dry run unless confirm_spend)");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn painting_prompt_names_title_and_artist() {
        assert_eq!(
            painting_prompt("Bellini", "Madonna", None),
            "Painting: Madonna by Bellini."
        );
        assert_eq!(
            painting_prompt("Balthus", "The Room", Some("  dusk light ")),
            "Painting: The Room by Balthus. dusk light"
        );
    }

    #[test]
    fn paintings_list_and_guarded_paths() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::env::remove_var("SPLATCRAFT_ROOT");
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Paintings");
        std::fs::create_dir_all(root.join("Bellini")).unwrap();
        std::fs::create_dir_all(root.join("Empty")).unwrap();
        std::fs::write(root.join("Bellini").join("Madonna.jpg"), b"x").unwrap();
        std::fs::write(root.join("Bellini").join("notes.txt"), b"x").unwrap();
        std::fs::write(d.path().join("outside.jpg"), b"x").unwrap();
        let l = paintings(&json!({"root": root.to_string_lossy()})).unwrap();
        assert_eq!(
            l["artist_count"], 1,
            "empty and non-image folders are skipped"
        );
        assert_eq!(l["artists"][0]["files"][0], "Bellini/Madonna.jpg");
        let r = root.canonicalize().unwrap();
        assert!(painting_path(&r, "Bellini/Madonna.jpg").is_ok());
        assert!(painting_path(&r, "../outside.jpg").is_err());
        assert!(painting_path(&r, "Bellini/notes.txt").is_err());
        assert!(painting_path(&r, "C:/x.jpg").is_err());
    }

    #[test]
    fn plex_ids_and_items_are_strict_and_tokenless() {
        assert!(plex_id(&json!({"k": "1234"}), "k").is_ok());
        for bad in ["12/../x", "abc", "", "1?x=1"] {
            assert!(plex_id(&json!({"k": bad}), "k").is_err(), "{bad}");
        }
        let m = json!({"ratingKey": "42", "type": "episode", "title": "Pilot",
                       "grandparentTitle": "Show", "duration": 1_500_000,
                       "Media": [{"videoResolution": "1080",
                                  "Part": [{"key": "/library/parts/9/file.mkv?X-Plex-Token=abc"}]}]});
        let it = plex_item(&m);
        assert_eq!(it["duration_secs"], 1500);
        assert_eq!(it["has_file"], true);
        assert!(
            !it.to_string().contains("abc"),
            "no token or part URL in the view"
        );
        assert!(plex_base(&json!({"url": "ftp://x"})).is_err());
        assert_eq!(
            plex_base(&json!({"url": "http://h:32400/"})).unwrap(),
            "http://h:32400"
        );
    }
}
