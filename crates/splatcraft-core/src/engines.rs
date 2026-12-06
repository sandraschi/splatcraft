//! Engine probe. Looks for external tools without executing them and
//! reports honestly: `up` only when the binary was actually found.
//!
//! Lookup order per tool: `SPLATCRAFT_<TOOL>` override, PATH, then the
//! tools directory (`SPLATCRAFT_TOOLS`, default `./tools`).

use serde_json::{json, Value};
use splat_train::locate::locate;

/// (engine name, override variable, binary names to look for, what it is used for)
const ENGINES: &[(&str, &str, &[&str], &str)] = &[
    (
        "brush",
        "SPLATCRAFT_BRUSH",
        &["brush", "brush_app", "brush-app", "brush-cli"],
        "default trainer (COLMAP or Nerfstudio dataset to splat)",
    ),
    (
        "nerfstudio",
        "SPLATCRAFT_NS_TRAIN",
        &["ns-train"],
        "second trainer (gsplat, splatfacto); not driven yet",
    ),
    (
        "colmap",
        "SPLATCRAFT_COLMAP",
        &["colmap"],
        "structure from motion for video or image input",
    ),
    (
        "glomap",
        "SPLATCRAFT_GLOMAP",
        &["glomap"],
        "fast global SfM (10-100x faster than incremental COLMAP mapper)",
    ),
    (
        "ffmpeg",
        "SPLATCRAFT_FFMPEG",
        &["ffmpeg"],
        "video frame extraction",
    ),
    (
        "splat-transform",
        "SPLATCRAFT_SPLAT_TRANSFORM",
        &["splat-transform"],
        "optional oracle and exporter (PlayCanvas)",
    ),
    (
        "bunx",
        "SPLATCRAFT_BUNX",
        &["bunx"],
        "runs splat-transform without a global install",
    ),
];

/// Fixed, known-safe flag per engine that prints a version and exits without
/// touching any data. Verified by hand on Goliath 2026-12-06: `brush_app
/// --version` (brush-cli 0.3.0), `colmap help` (COLMAP 4.2.1), `blender
/// --version` (Blender 4.4.0), `ffmpeg -version`. Engines missing here have no
/// flag we have checked (nerfstudio's `ns-train` imports torch for seconds,
/// sharp and trellis are Python environments), so they report no version
/// rather than a guess.
const VERSION_FLAGS: &[(&str, &[&str])] = &[
    ("godot", &["--version"]),
    ("brush", &["--version"]),
    ("colmap", &["help"]),
    ("ffmpeg", &["-version"]),
    ("bunx", &["--version"]),
    ("blender", &["--version"]),
];

const VERSION_TIMEOUT_SECS: u64 = 15;

/// First line of `output` that looks like a version (contains a digit),
/// skipping known start-up noise (Blender's TBBmalloc notice).
pub(crate) fn version_line(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("TBBmalloc"))
        .find(|l| l.chars().any(|c| c.is_ascii_digit()))
        .map(|l| l.chars().take(120).collect())
}

/// Adds `version` (or `version_error` / `version_note`) to each engine that is
/// up. Runs the tools, so only on request; all probes run in parallel.
fn add_versions(engines: &mut [Value]) {
    use splat_train::probe::{Probe, SystemProbe};
    std::thread::scope(|s| {
        let jobs: Vec<_> = engines
            .iter()
            .enumerate()
            .filter(|(_, e)| e["status"] == "up")
            .map(|(i, e)| {
                let name = e["engine"].as_str().unwrap_or_default().to_string();
                let path = e["path"].as_str().map(std::path::PathBuf::from);
                let flags = VERSION_FLAGS
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, f)| *f);
                let handle = s.spawn(move || match (path, flags) {
                    (Some(p), Some(f)) => Some(
                        SystemProbe
                            .run_capture(&p, f, VERSION_TIMEOUT_SECS)
                            .map_err(|e| e.to_string()),
                    ),
                    _ => None,
                });
                (i, handle)
            })
            .collect();
        for (i, h) in jobs {
            let e = &mut engines[i];
            match h.join() {
                Ok(Some(Ok(out))) => match version_line(&out) {
                    Some(v) => e["version"] = json!(v),
                    None => e["version_error"] = json!("ran, but printed no version line"),
                },
                Ok(Some(Err(err))) => e["version_error"] = json!(err),
                Ok(None) => e["version_note"] = json!("no checked version flag for this engine"),
                Err(_) => e["version_error"] = json!("version probe panicked"),
            }
        }
    });
}

/// `engine_status` op. `versions=true` also runs each found tool's version
/// flag (see `VERSION_FLAGS`); the default only looks for the files.
pub fn engine_status_op(args: &Value) -> Value {
    let mut v = engine_status();
    if args
        .get("versions")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        if let Some(list) = v["engines"].as_array_mut() {
            add_versions(list);
        }
        v["note"] = json!(
            "Found tools were run once with a fixed version flag (brush --version, colmap help, \
             blender --version, ffmpeg -version, bunx --version); nothing else was executed."
        );
    }
    v
}

pub fn engine_status() -> Value {
    let tools = crate::train::tools_dir();
    let mut engines: Vec<Value> = ENGINES
        .iter()
        .map(|(name, var, bins, purpose)| match locate(var, bins, tools.as_deref()) {
            Some(p) => json!({"engine": name, "status": "up", "path": p.to_string_lossy(), "purpose": purpose}),
            None => json!({"engine": name, "status": "down", "searched": bins, "override": var, "purpose": purpose}),
        })
        .collect();
    engines.push(crate::sharp::sharp_engine());
    engines.push(crate::trellis::trellis_engine());
    engines.push(crate::export::blender_engine());
    engines.push(crate::xr::xrcraft_engine());
    engines.push(match crate::hub::find_godot() {
        Some(p) => json!({"engine": "godot", "status": "up", "path": p.to_string_lossy(),
                          "purpose": "runs the Marble Adventure hub (hub op)"}),
        None => json!({"engine": "godot", "status": "down", "override": "SPLATCRAFT_GODOT",
                       "searched": ["godot", "~/.local/bin/godot"], "purpose": "runs the Marble Adventure hub (hub op)"}),
    });
    let up = engines.iter().filter(|e| e["status"] == "up").count();
    json!({
        "success": true,
        "engines": engines,
        "up": up,
        "total": engines.len(),
        "tools_dir": tools.map(|t| t.to_string_lossy().into_owned()),
        "note": "Probe only looks for the files. Nothing is executed or version-checked here; \
                 `train action=plan` checks each tool's --help before a run."
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn version_line_skips_noise_and_needs_a_digit() {
        let blender =
            "TBBmalloc: skip allocation functions replacement in ucrtbase.dll\nBlender 4.4.0\n";
        assert_eq!(version_line(blender).as_deref(), Some("Blender 4.4.0"));
        assert_eq!(
            version_line("COLMAP 4.2.1 (Commit bd1fcf6)\nUsage:").as_deref(),
            Some("COLMAP 4.2.1 (Commit bd1fcf6)")
        );
        assert_eq!(version_line("\n  \nusage only"), None);
    }

    #[test]
    fn versions_are_opt_in() {
        let plain = engine_status_op(&json!({}));
        assert!(plain["engines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("version").is_none() && e.get("version_note").is_none()));
    }

    #[test]
    fn status_shape() {
        let v = engine_status();
        assert_eq!(v["success"], true);
        assert_eq!(v["total"], ENGINES.len() + 5); // + sharp, trellis, blender, xrcraft, godot
        assert!(v["engines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["engine"] == "sharp"));
        assert!(v["engines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["engine"] == "trellis2"));
        assert!(v["engines"].is_array());
    }
}
