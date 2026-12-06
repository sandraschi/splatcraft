//! `hub`: launch the Marble Adventure Godot hub (worldlabs-mcp's
//! `competition/marble-adventure`), the game that walks between Marble worlds.
//!
//! Actions: `status` (is the hub we started still running), `launch`
//! (ensure-before-open: a running hub is reported, not started twice).
//!
//! The project comes from `project` or `SPLATCRAFT_HUB_PROJECT`. Godot comes
//! from `SPLATCRAFT_GODOT`, PATH, the tools folder, or `~/.local/bin/godot`.
//! The hub reads MARBLE_ACCESS_MODE, SPARK_BASE_URL and WORLDLABS_API_URL;
//! only those three names are passed on from the project's `../.env`. Nothing
//! else in that file is read into the hub (it also holds unrelated keys).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use splat_train::locate::locate;

use crate::error::{Error, Result};
use crate::launch::{alive, spawn, Window};
use crate::paths::resolve;
use crate::train::{abs, opt_str, tools_dir};
use crate::worlds::data_dir;

/// The only `.env` names handed to the hub.
pub const HUB_ENV: &[&str] = &["MARBLE_ACCESS_MODE", "SPARK_BASE_URL", "WORLDLABS_API_URL"];
const STATE: &str = "hub.json";

pub fn find_godot() -> Option<PathBuf> {
    if let Some(p) = locate(
        "SPLATCRAFT_GODOT",
        &["godot", "godot4", "Godot"],
        tools_dir().as_deref(),
    ) {
        return Some(p);
    }
    if std::env::var_os("SPLATCRAFT_GODOT").is_some_and(|v| !v.is_empty()) {
        return None;
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let exe = if cfg!(windows) { "godot.exe" } else { "godot" };
    let p = PathBuf::from(home).join(".local").join("bin").join(exe);
    p.is_file().then_some(p)
}

fn project(args: &Value) -> Result<PathBuf> {
    let raw = match opt_str(args, "project")? {
        Some(r) => r.to_string(),
        None => std::env::var("SPLATCRAFT_HUB_PROJECT")
            .ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                Error::Invalid(
                    "give project (the marble-adventure Godot folder) or set SPLATCRAFT_HUB_PROJECT"
                        .into(),
                )
            })?,
    };
    let p = abs(resolve(&raw)?)?;
    if !p.join("project.godot").is_file() {
        return Err(Error::Invalid(format!(
            "{} is not a Godot project (no project.godot)",
            p.display()
        )));
    }
    Ok(p)
}

/// `KEY=value` lines of `text` whose key is in `allow`; quotes stripped.
pub(crate) fn allowed_env(text: &str, allow: &[&str]) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            let k = k.trim().trim_start_matches("export ").trim();
            allow.contains(&k).then(|| {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                (k.to_string(), v.to_string())
            })
        })
        .collect()
}

fn state_path() -> Result<PathBuf> {
    Ok(abs(data_dir()?)?.join(STATE))
}

fn running(project: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(state_path().ok()?).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let pid = u32::try_from(v["pid"].as_u64()?).ok()?;
    let same = v["project"].as_str() == Some(project.to_string_lossy().as_ref());
    (same && alive(pid, "godot")).then_some(pid)
}

pub fn hub(args: &Value) -> Result<Value> {
    let action = opt_str(args, "action")?.unwrap_or("status");
    let project = project(args)?;
    match action {
        "status" => {
            let pid = running(&project);
            Ok(
                json!({"success": true, "running": pid.is_some(), "pid": pid,
                      "project": project.to_string_lossy(),
                      "godot": find_godot().map(|p| p.to_string_lossy().into_owned()),
                      "note": "only a hub started by splatcraft is tracked"}),
            )
        }
        "launch" => {
            if let Some(pid) = running(&project) {
                return Ok(
                    json!({"success": true, "running": true, "already_running": true,
                                 "pid": pid, "project": project.to_string_lossy()}),
                );
            }
            let godot = find_godot().ok_or_else(|| {
                Error::Unsupported(
                    "Godot not found: install Godot 4 (godotengine.org), put it on PATH, in the \
                     tools folder or ~/.local/bin, or set SPLATCRAFT_GODOT"
                        .into(),
                )
            })?;
            let env_file = project.parent().map(|p| p.join(".env"));
            let env: Vec<(String, String)> = env_file
                .as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .map(|t| allowed_env(&t, HUB_ENV))
                .unwrap_or_default();
            let env_ref: Vec<(&str, &str)> =
                env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let p = project.to_string_lossy().into_owned();
            let pid = spawn(&godot, &["--path", p.as_str()], &env_ref, Window::Normal)?;
            if let Some(pid) = pid {
                let sp = state_path()?;
                if let Some(dir) = sp.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(
                    sp,
                    json!({"pid": pid, "project": p, "started": splat_train::job::now()})
                        .to_string(),
                )?;
            }
            Ok(
                json!({"success": true, "running": pid.is_some(), "already_running": false,
                      "pid": pid, "project": p, "godot": godot.to_string_lossy(),
                      "env_passed": env.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()}),
            )
        }
        other => Err(Error::Invalid(format!(
            "unknown hub action '{other}' (known: status, launch)"
        ))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn only_allowlisted_env_names_pass() {
        let text = "# comment\nMARBLE_ACCESS_MODE=api\nBUTLER_API_KEY=secret123\n\
                    export SPARK_BASE_URL=\"http://x\"\nWORLDLABS_API_URL='https://api'\nJUNK\n";
        let got = allowed_env(text, HUB_ENV);
        assert_eq!(
            got,
            vec![
                ("MARBLE_ACCESS_MODE".to_string(), "api".to_string()),
                ("SPARK_BASE_URL".to_string(), "http://x".to_string()),
                ("WORLDLABS_API_URL".to_string(), "https://api".to_string()),
            ]
        );
        assert!(!got.iter().any(|(_, v)| v.contains("secret")));
    }

    #[test]
    fn project_must_be_a_godot_project() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::env::remove_var("SPLATCRAFT_ROOT");
        let d = tempfile::tempdir().unwrap();
        assert!(hub(&json!({"project": d.path().to_string_lossy()})).is_err());
        std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path().join("data"));
        let st = hub(&json!({"project": d.path().to_string_lossy()})).unwrap();
        assert_eq!(st["running"], false);
        assert!(hub(&json!({"action": "nope", "project": d.path().to_string_lossy()})).is_err());
    }
}
