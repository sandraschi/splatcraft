//! `worlds` op: World Labs Marble generation with a spend guard.
//!
//! Actions: `ledger`, `credits`, `generate`, `status`, `get`, `fetch`, `list`, `delete`.
//! `generate` is a dry run unless `confirm_spend` is true. `delete` is a dry run
//! unless `confirm_delete` is true. Every confirmed submit is appended to
//! `marble-ledger.jsonl` and counts against a cumulative cap
//! (`SPLATCRAFT_MARBLE_CAP`, default 4500 credits).

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use splat_worlds::assets::{self, Which};
use splat_worlds::client::{HttpTransport, Marble, Transport};
use splat_worlds::ledger::{check_cap, Ledger};
use splat_worlds::request::{
    estimate_credits, GenerateRequest, Kind, MultiImageItem, Source, DEFAULT_MODEL,
};
use splat_worlds::WorldsError;

use crate::error::{Error, Result};
use crate::paths::{resolve, str_arg};

const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
const MAX_WAIT_SECS: u64 = 3600;

impl From<WorldsError> for Error {
    fn from(e: WorldsError) -> Self {
        match e {
            WorldsError::Auth(m) => Error::Auth(m),
            WorldsError::Network(m) => Error::Network(m),
            WorldsError::Api { .. } => Error::Api(e.to_string()),
            WorldsError::Invalid(m) => Error::Invalid(m),
            WorldsError::CapExceeded(m) => Error::CapExceeded(m),
            WorldsError::Io(m) => Error::Io(m),
        }
    }
}

pub(crate) fn data_dir() -> Result<PathBuf> {
    let raw = std::env::var("SPLATCRAFT_DATA")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "data".to_string());
    resolve(&raw)
}

fn cap() -> u64 {
    crate::settings::effective_marble_cap().0
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    if args.get(key).is_none_or(Value::is_null) {
        Ok(None)
    } else {
        str_arg(args, key).map(Some)
    }
}

fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Entry point used by the dispatch bus (real network).
pub fn worlds(args: &Value) -> Result<Value> {
    run(args, || {
        Ok(HttpTransport::with_key(crate::secrets::worlds_key()?)?)
    })
}

/// Testable core: `make` builds the transport only when a call needs one.
pub fn run<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let action = str_arg(args, "action")?;
    match action {
        "ledger" => ledger_view(),
        "account" => account_view(make),
        "generate" => generate(args, make),
        "credits" => Ok(json!({"success": true, "credits": Marble { t: make()? }.credits()?})),
        "status" => status(args, make),
        "get" => get_world(args, make),
        "fetch" => fetch(args, make),
        "list" => list(args, make),
        "delete" => delete_world(args, make),
        "gallery" => gallery_browse(args),
        "gallery_fetch" => gallery_fetch(args),
        other => Err(Error::Invalid(format!(
            "unknown worlds action '{other}' (known: ledger, account, credits, generate, status, get, fetch, list, delete, gallery, gallery_fetch)"
        ))),
    }
}

/// Hint shown when no World Labs key is set anywhere.
const NO_KEY_HINT: &str = "no World Labs API key set: use Settings > World Labs in the app, \
                           or run `splatcraft-cli secret set worlds`";

fn account_view<T: Transport>(make: impl FnOnce() -> Result<T>) -> Result<Value> {
    account_view_with(crate::secrets::status(), make)
}

/// `status` is the result of `secrets::status()`, passed in so tests do not
/// read the real credential store.
fn account_view_with<T: Transport>(
    status: Result<Value>,
    make: impl FnOnce() -> Result<T>,
) -> Result<Value> {
    // A failed status read is reported, never mistaken for "no key".
    let (key_set, key_source, key_error) = match &status {
        Ok(st) => {
            let row = st["secrets"]
                .as_array()
                .and_then(|a| a.iter().find(|r| r["name"] == "worlds"));
            (
                row.and_then(|r| r["set"].as_bool()).unwrap_or(false),
                row.and_then(|r| r["source"].as_str()).map(str::to_string),
                None,
            )
        }
        Err(e) => (false, None, Some(e.to_string())),
    };

    let l = Ledger::in_dir(&data_dir()?);
    let spent = l.spent()?;
    let (cap_val, cap_source) = crate::settings::effective_marble_cap();

    // api_reachable: true when World Labs answered (even with 401/402),
    // false on a network failure, null when no call was made.
    let (api_reachable, credits_val, credits_error) = if !key_set && key_error.is_none() {
        (Value::Null, None, Some(NO_KEY_HINT.to_string()))
    } else {
        match make() {
            Err(e) => (Value::Null, None, Some(e.to_string())),
            Ok(t) => match (Marble { t }).credits() {
                Ok(c) => (json!(true), Some(c), None),
                Err(e) => {
                    let e = Error::from(e);
                    let reached = e.error_type() != "network";
                    (json!(reached), None, Some(e.to_string()))
                }
            },
        }
    };

    Ok(json!({
        "success": true,
        "key_set": key_set,
        "key_source": key_source,
        "key_error": key_error,
        "api_reachable": api_reachable,
        "credits": credits_val,
        "credits_error": credits_error,
        "ledger": {
            "path": l.path().to_string_lossy(),
            "spent_credits": spent,
            "cap_credits": cap_val,
            "cap_source": cap_source,
            "headroom_credits": cap_val.saturating_sub(spent),
        },
        "models": [
            {"id": "marble-1.1", "est_credits": 1500},
            {"id": "marble-1.1-plus", "est_credits": 1500, "note": "+300 per dynamic cube"}
        ],
        "note": "World Labs API credits (platform.worldlabs.ai) are separate from marble.worldlabs.ai web-app credits.",
    }))
}

fn ledger_view() -> Result<Value> {
    let l = Ledger::in_dir(&data_dir()?);
    let (entries, bad) = l.entries()?;
    let spent = l.spent()?;
    let cap = cap();
    Ok(json!({
        "success": true,
        "ledger": l.path().to_string_lossy(),
        "spent_credits": spent,
        "cap_credits": cap,
        "headroom_credits": cap.saturating_sub(spent),
        "entries": entries.len(),
        "unreadable_lines": bad,
        "recent": entries.iter().rev().take(5).collect::<Vec<_>>(),
    }))
}

fn op_id(resp: &Value) -> Option<String> {
    ["operation_id", "id", "name"]
        .iter()
        .find_map(|k| resp.get(*k).and_then(Value::as_str))
        .map(|s| s.rsplit('/').next().unwrap_or(s).to_string())
}

struct PendingUploads {
    single: Option<PathBuf>,
    multi: Vec<(usize, PathBuf)>,
}

fn validate_upload_file(raw: &str) -> Result<PathBuf> {
    let p = resolve(raw)?;
    let meta = std::fs::metadata(&p)?;
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err(Error::Invalid(
            "file exceeds the 100 MB upload limit".into(),
        ));
    }
    Ok(p)
}

type ParsedMultiImages = (Vec<MultiImageItem>, Vec<(usize, PathBuf)>);

fn parse_multi_images(args: &Value) -> Result<ParsedMultiImages> {
    let Some(arr) = args.get("multi_images").and_then(Value::as_array) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut items = Vec::with_capacity(arr.len());
    let mut uploads = Vec::new();
    for (idx, entry) in arr.iter().enumerate() {
        let az = entry
            .get("azimuth")
            .and_then(Value::as_f64)
            .ok_or_else(|| {
                Error::Invalid(format!("multi_images[{idx}] needs numeric 'azimuth'"))
            })?;
        let url = opt_str(entry, "url")?;
        let file = opt_str(entry, "file")?;
        if url.is_some() && file.is_some() {
            return Err(Error::Invalid(format!(
                "multi_images[{idx}]: give either url or file, not both"
            )));
        }
        let source = match (url, file) {
            (Some(u), None) => Source::Uri(u.to_string()),
            (None, Some(f)) => {
                uploads.push((idx, validate_upload_file(f)?));
                Source::MediaAsset(format!("pending-upload-{idx}"))
            }
            _ => Source::None,
        };
        items.push(MultiImageItem {
            azimuth_deg: az,
            source,
        });
    }
    Ok((items, uploads))
}

fn build_request(args: &Value) -> Result<(GenerateRequest, PendingUploads)> {
    let kind = match opt_str(args, "kind")? {
        Some(k) => Kind::parse(k).ok_or_else(|| {
            Error::Invalid("kind must be text, image, multi-image or video".into())
        })?,
        None => Kind::Text,
    };
    let url = opt_str(args, "url")?;
    let file = opt_str(args, "file")?;
    let media_asset_id = opt_str(args, "media_asset_id")?;
    let src_count = usize::from(url.is_some())
        + usize::from(file.is_some())
        + usize::from(media_asset_id.is_some());
    if src_count > 1 {
        return Err(Error::Invalid(
            "give at most one of url, file, or media_asset_id".into(),
        ));
    }
    let (source, single) = match (url, file, media_asset_id) {
        (Some(u), None, None) => (Source::Uri(u.to_string()), None),
        (None, Some(f), None) => (
            Source::MediaAsset("pending-upload".into()),
            Some(validate_upload_file(f)?),
        ),
        (None, None, Some(id)) => (Source::MediaAsset(id.to_string()), None),
        _ => (Source::None, None),
    };
    let (multi_images, multi) = parse_multi_images(args)?;
    let req = GenerateRequest {
        kind,
        prompt: opt_str(args, "prompt")?.map(str::to_string),
        source,
        multi_images,
        name: opt_str(args, "name")?
            .unwrap_or("splatcraft world")
            .to_string(),
        model: opt_str(args, "model")?.unwrap_or(DEFAULT_MODEL).to_string(),
        is_pano: flag(args, "is_pano"),
        disable_recaption: flag(args, "disable_recaption"),
        seed: args.get("seed").and_then(Value::as_u64),
        tags: args
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    };
    req.validate()?;
    Ok((req, PendingUploads { single, multi }))
}

fn upload_path<T: Transport>(m: &Marble<T>, p: &std::path::Path, kind: &str) -> Result<String> {
    let bytes = std::fs::read(p)?;
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload")
        .to_string();
    Ok(m.upload(&name, kind, &ext, &bytes)?)
}

fn generate<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let (mut req, uploads) = build_request(args)?;
    let cost = estimate_credits(&req.model)?;
    let ledger = Ledger::in_dir(&data_dir()?);
    let spent = ledger.spent()?;
    // A per-call limit may only lower the cap, never raise it.
    let cap = args
        .get("max_credits")
        .and_then(Value::as_u64)
        .map_or(cap(), |m| m.min(cap()));
    check_cap(spent, cost, cap)?;
    if !flag(args, "confirm_spend") {
        let mut upload_list: Vec<String> = Vec::new();
        if let Some(p) = &uploads.single {
            upload_list.push(p.to_string_lossy().to_string());
        }
        for (_, p) in &uploads.multi {
            upload_list.push(p.to_string_lossy().to_string());
        }
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "note": "nothing was sent and no credits were spent; pass confirm_spend=true to submit",
            "est_credits": cost,
            "model": req.model,
            "spent_credits": spent,
            "cap_credits": cap,
            "headroom_after": cap - spent - cost,
            "uploads_file": uploads.single.as_ref().map(|p| p.to_string_lossy().to_string()),
            "uploads_files": upload_list,
            "body": req.body()?,
        }));
    }
    let m = Marble { t: make()? };
    if let Some(p) = uploads.single {
        let id = upload_path(&m, &p, req.kind.as_str())?;
        req.source = Source::MediaAsset(id);
    }
    for (idx, p) in uploads.multi {
        let id = upload_path(&m, &p, "image")?;
        if let Some(item) = req.multi_images.get_mut(idx) {
            item.source = Source::MediaAsset(id);
        }
    }
    let resp = m.generate(&req)?;
    // Written only after the POST succeeded, so a failed submit costs nothing.
    ledger.append(&json!({
        "event": "submit",
        "est_credits": cost,
        "model": req.model,
        "kind": req.kind.as_str(),
        "name": req.name,
        "operation_id": op_id(&resp),
    }))?;
    Ok(json!({
        "success": true,
        "dry_run": false,
        "est_credits": cost,
        "spent_credits": spent + cost,
        "cap_credits": cap,
        "operation_id": op_id(&resp),
        "response": resp,
        "next": "poll with action=status (wait=true), then action=fetch",
    }))
}

fn status<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let id = str_arg(args, "operation_id")?;
    let m = Marble { t: make()? };
    let op = if flag(args, "wait") {
        let secs = args
            .get("timeout_secs")
            .and_then(Value::as_u64)
            .unwrap_or(600)
            .min(MAX_WAIT_SECS);
        let every = args
            .get("interval_secs")
            .and_then(Value::as_u64)
            .unwrap_or(15)
            .clamp(1, 120);
        m.wait(id, Duration::from_secs(secs), Duration::from_secs(every))?
    } else {
        m.operation(id)?
    };
    let v = splat_worlds::client::view_operation(&op);
    let mut out = json!({
        "success": true,
        "operation_id": id,
        "done": v.done,
        "error": v.error,
        "progress": v.progress,
    });
    if v.done && v.error.is_none() {
        if let Some(world) = op.get("response") {
            let a = assets::extract(world);
            out["world_id"] = world.get("id").cloned().unwrap_or(Value::Null);
            out["caption"] = json!(a.caption);
            out["assets"] = json!({
                "100k": a.splat_100k.is_some(), "500k": a.splat_500k.is_some(),
                "full": a.splat_full.is_some(), "mesh": a.mesh.is_some(),
                "pano": a.pano.is_some(), "thumbnail": a.thumbnail.is_some(),
            });
        }
    }
    Ok(out)
}

fn fetch<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let dest = match opt_str(args, "dest")? {
        Some(d) if !d.trim().is_empty() => crate::paths::resolve_out(d)?,
        _ => data_dir()?.join("worlds"),
    };
    let which: Vec<Which> = match args.get("assets").and_then(Value::as_array) {
        Some(a) => a
            .iter()
            .map(|x| {
                x.as_str().and_then(Which::parse).ok_or_else(|| {
                    Error::Invalid("assets entries: 100k, 500k, full, mesh, pano, thumbnail".into())
                })
            })
            .collect::<Result<_>>()?,
        None => vec![Which::Splat500k, Which::Mesh],
    };
    let m = Marble { t: make()? };
    let (world, tag) = match (opt_str(args, "operation_id")?, opt_str(args, "world_id")?) {
        (Some(op_id), None) => {
            let op = m.operation(op_id)?;
            if !splat_worlds::client::view_operation(&op).done {
                return Err(Error::Invalid("operation is not finished yet".into()));
            }
            let w = op
                .get("response")
                .cloned()
                .ok_or_else(|| Error::Invalid("finished operation has no world".into()))?;
            (w, op_id.to_string())
        }
        (None, Some(w)) => (m.world(w)?, w.to_string()),
        _ => {
            return Err(Error::Invalid(
                "give exactly one of operation_id or world_id".into(),
            ))
        }
    };
    let urls = assets::extract(&world);
    let results = assets::fetch(&m.t, &urls, &which, &dest, &tag, flag(args, "overwrite"))?;
    Ok(json!({"success": true, "dest": dest.to_string_lossy(), "assets": results}))
}

fn get_world<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let id = str_arg(args, "world_id")?;
    let m = Marble { t: make()? };
    let world = m.world(id)?;
    let a = assets::extract(&world);
    Ok(json!({
        "success": true,
        "world_id": id,
        "caption": a.caption,
        "assets": {
            "100k": a.splat_100k.is_some(),
            "500k": a.splat_500k.is_some(),
            "full": a.splat_full.is_some(),
            "mesh": a.mesh.is_some(),
            "pano": a.pano.is_some(),
            "thumbnail": a.thumbnail.is_some(),
        },
        "world": world,
    }))
}

fn delete_world<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let id = str_arg(args, "world_id")?;
    if !flag(args, "confirm_delete") {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "world_id": id,
            "note": "nothing was deleted; pass confirm_delete=true to permanently delete this Marble world",
        }));
    }
    let m = Marble { t: make()? };
    let resp = m.delete_world(id)?;
    Ok(json!({
        "success": true,
        "dry_run": false,
        "world_id": id,
        "deleted": true,
        "response": resp,
    }))
}

fn gallery_browse(args: &Value) -> Result<Value> {
    let tag = opt_str(args, "tag")?.unwrap_or("curated");
    let page_size = args.get("page_size").and_then(Value::as_u64).unwrap_or(12);
    let page_token = opt_str(args, "page_token")?;
    let query = opt_str(args, "query")?;
    let g = splat_worlds::gallery::browse(tag, page_size, page_token, query)?;
    Ok(json!({
        "success": true,
        "tag": g["tag"],
        "count": g["count"],
        "next_page_token": g["next_page_token"],
        "entries": g["entries"],
    }))
}

fn gallery_fetch(args: &Value) -> Result<Value> {
    let url = str_arg(args, "url")?;
    let name = opt_str(args, "name")?
        .or(opt_str(args, "world_id")?)
        .unwrap_or("gallery_world");
    let dest = match opt_str(args, "dest")? {
        Some(d) if !d.trim().is_empty() => crate::paths::resolve_out(d)?,
        _ => data_dir()?.join("worlds").join("gallery"),
    };
    let r = splat_worlds::gallery::download_public_spz(url, &dest, name, flag(args, "overwrite"))?;
    Ok(json!({
        "success": true,
        "dest": dest.to_string_lossy(),
        "result": r,
    }))
}

fn list<T: Transport>(args: &Value, make: impl FnOnce() -> Result<T>) -> Result<Value> {
    let size = args
        .get("page_size")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 100);
    let mut body = json!({"page_size": size, "sort_by": "created_at", "status": "SUCCEEDED"});
    if let Some(t) = opt_str(args, "page_token")? {
        body["page_token"] = json!(t);
    }
    let m = Marble { t: make()? };
    Ok(json!({"success": true, "worlds": m.t.post_json("/worlds:list", &body)?}))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use splat_worlds::client::fake::Fake;
    // These tests mutate process environment; they share one lock with the
    // other core tests that do so.

    fn with_data<R>(cap: Option<&str>, f: impl FnOnce(&std::path::Path) -> R) -> R {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path());
        std::env::remove_var("SPLATCRAFT_ROOT");
        match cap {
            Some(c) => std::env::set_var("SPLATCRAFT_MARBLE_CAP", c),
            None => std::env::remove_var("SPLATCRAFT_MARBLE_CAP"),
        }
        f(d.path())
    }

    fn no_net() -> Result<Fake> {
        Err(Error::Invalid("network must not be touched".into()))
    }

    fn key_status(set: bool, source: &str) -> Result<Value> {
        Ok(json!({"success": true, "secrets": [
            {"name": "worlds", "env": "WORLDLABS_API_KEY", "set": set,
             "source": if set { json!(source) } else { Value::Null }}
        ]}))
    }

    #[test]
    fn account_without_key_makes_no_call_and_says_how_to_fix() {
        with_data(None, |_| {
            let r = account_view_with(key_status(false, ""), no_net).unwrap();
            assert_eq!(r["key_set"], false);
            assert!(r["api_reachable"].is_null());
            let msg = r["credits_error"].as_str().unwrap();
            assert!(msg.contains("Settings > World Labs"), "{msg}");
            assert!(!msg.contains("network must not be touched"));
            assert_eq!(r["ledger"]["cap_credits"], 4500);
        });
    }

    #[test]
    fn account_with_key_reads_the_live_balance() {
        with_data(Some("6000"), |_| {
            let mk = || {
                let f = Fake::default();
                f.queue_get("/credits", json!({"remaining_credits": 7400}));
                Ok(f)
            };
            let r = account_view_with(key_status(true, "credential_store"), mk).unwrap();
            assert_eq!(r["api_reachable"], true);
            assert_eq!(r["credits"]["remaining_credits"], 7400);
            assert_eq!(r["key_source"], "credential_store");
            assert_eq!(r["ledger"]["cap_source"], "env");
            assert_eq!(r["ledger"]["headroom_credits"], 6000);
        });
    }

    #[test]
    fn account_api_error_still_counts_as_reached() {
        with_data(None, |_| {
            // Unscripted GET: the fake answers like the API with a 404.
            let r = account_view_with(key_status(true, "env"), || Ok(Fake::default())).unwrap();
            assert_eq!(r["api_reachable"], true);
            assert!(r["credits"].is_null());
            assert!(r["credits_error"].is_string());
        });
    }

    #[test]
    fn account_reports_a_failed_key_status_instead_of_hiding_it() {
        with_data(None, |_| {
            let st = Err(Error::Io("credential store locked".into()));
            let r = account_view_with(st, no_net).unwrap();
            assert_eq!(r["key_error"], "credential store locked");
            assert_eq!(r["key_set"], false);
        });
    }

    #[test]
    fn dry_run_never_touches_network_or_ledger() {
        with_data(None, |d| {
            let r = run(&json!({"action": "generate", "prompt": "a cave"}), no_net).unwrap();
            assert_eq!(r["dry_run"], true);
            assert_eq!(r["est_credits"], 1500);
            assert_eq!(r["headroom_after"], 3000);
            assert!(!d.join("marble-ledger.jsonl").exists());
        });
    }

    #[test]
    fn confirmed_submit_is_ledgered_and_cap_enforced() {
        with_data(Some("3000"), |_| {
            let mk = || {
                let f = Fake::default();
                *f.post_reply.borrow_mut() = Some(json!({"operation_id": "op9"}));
                Ok(f)
            };
            let a = json!({"action": "generate", "prompt": "a cave", "confirm_spend": true});
            let r = run(&a, mk).unwrap();
            assert_eq!(r["operation_id"], "op9");
            assert_eq!(r["spent_credits"], 1500);
            run(&a, mk).unwrap();
            // Third would reach 4500 > cap 3000.
            let e = run(&a, mk).unwrap_err();
            assert_eq!(e.error_type(), "cap_exceeded");
            let l = run(&json!({"action": "ledger"}), no_net).unwrap();
            assert_eq!(l["spent_credits"], 3000);
            assert_eq!(l["entries"], 2);
        });
    }

    #[test]
    fn max_credits_can_only_lower_the_cap() {
        with_data(Some("3000"), |_| {
            let low = json!({"action": "generate", "prompt": "x", "max_credits": 1000});
            assert_eq!(run(&low, no_net).unwrap_err().error_type(), "cap_exceeded");
            // Raising above the env cap has no effect.
            let high = json!({"action": "generate", "prompt": "x", "max_credits": 99999});
            assert_eq!(run(&high, no_net).unwrap()["cap_credits"], 3000);
        });
    }

    #[test]
    fn failed_submit_costs_nothing() {
        with_data(None, |_| {
            let mk = || Ok(Fake::default()); // post has no script, so it errors
            let a = json!({"action": "generate", "prompt": "x", "confirm_spend": true});
            assert!(run(&a, mk).is_err());
            let l = run(&json!({"action": "ledger"}), no_net).unwrap();
            assert_eq!(l["spent_credits"], 0);
        });
    }

    #[test]
    fn status_reports_assets_when_done() {
        with_data(None, |_| {
            let mk = || {
                let f = Fake::default();
                f.queue_get(
                    "/operations/op1",
                    json!({"done": true, "response": {"id": "w1", "assets": {
                        "splats": {"spz_urls": {"500k": "https://cdn.test/a.spz"}}}}}),
                );
                Ok(f)
            };
            let r = run(&json!({"action": "status", "operation_id": "op1"}), mk).unwrap();
            assert_eq!(r["done"], true);
            assert_eq!(r["world_id"], "w1");
            assert_eq!(r["assets"]["500k"], true);
            assert_eq!(r["assets"]["mesh"], false);
        });
    }

    #[test]
    fn get_and_delete_world_flows() {
        with_data(None, |_| {
            let mk_get = || {
                let f = Fake::default();
                f.queue_get(
                    "/worlds/w-42",
                    json!({"id": "w-42", "assets": {"caption": "hall", "splats": {"spz_urls": {"500k": "https://cdn.test/w.spz"}}}}),
                );
                Ok(f)
            };
            let g = run(&json!({"action": "get", "world_id": "w-42"}), mk_get).unwrap();
            assert_eq!(g["world_id"], "w-42");
            assert_eq!(g["caption"], "hall");
            assert_eq!(g["assets"]["500k"], true);

            // Delete dry-run never touches network.
            let d_dry = run(&json!({"action": "delete", "world_id": "w-42"}), no_net).unwrap();
            assert_eq!(d_dry["dry_run"], true);

            // Confirmed delete sends DELETE.
            let d_ok = run(
                &json!({"action": "delete", "world_id": "w-42", "confirm_delete": true}),
                || Ok(Fake::default()),
            )
            .unwrap();
            assert_eq!(d_ok["dry_run"], false);
            assert_eq!(d_ok["deleted"], true);
        });
    }

    #[test]
    fn multi_image_dry_run_validates_and_builds_body() {
        with_data(None, |_| {
            let r = run(
                &json!({
                    "action": "generate",
                    "kind": "multi-image",
                    "prompt": "garden",
                    "multi_images": [
                        {"azimuth": 0, "url": "https://x.test/0.jpg"},
                        {"azimuth": 180, "url": "https://x.test/180.jpg"}
                    ]
                }),
                no_net,
            )
            .unwrap();
            assert_eq!(r["dry_run"], true);
            assert_eq!(r["body"]["world_prompt"]["type"], "multi-image");
            assert_eq!(
                r["body"]["world_prompt"]["multi_image_prompt"][1]["azimuth"],
                180.0
            );
        });
    }

    #[test]
    fn bad_input_is_rejected_before_the_network() {
        with_data(None, |_| {
            for a in [
                json!({}),
                json!({"action": "nope"}),
                json!({"action": "generate"}),
                json!({"action": "generate", "prompt": "x", "model": "m"}),
                json!({"action": "generate", "kind": "image", "url": "http://x.test/a.jpg"}),
                json!({"action": "generate", "kind": "image", "url": "https://a.test/a.jpg", "file": "b.jpg"}),
                json!({"action": "fetch", "dest": "d"}),
            ] {
                assert!(run(&a, no_net).is_err(), "{a}");
            }
        });
    }
}
