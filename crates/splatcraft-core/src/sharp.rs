//! `sharp`: one photo to a metric 3D Gaussian Splat (`.ply`) via Apple `ml-sharp` (`SHARP`).
//!
//! Unlike TRELLIS.2 (which outputs `.glb` meshes), Apple SHARP predicts a native
//! 3DGS `.ply` in under a second on a GPU, directly loadable by `splat-view`.
//! Actions: `plan`, `start`, `status`, `log`, `cancel`, `list`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use splat_train::job;
use splat_train::locate::locate;
use splat_train::plan::{Kind, Stage};

use crate::error::{Error, Result};
use crate::paths::resolve;
use crate::train::{abs, clean, opt_str, spawn_supervisor, supervisor_exe, tools_dir};
use crate::worlds::data_dir;

const TIMEOUT_SHARP: u64 = 1800;

fn image_ok(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "heic")
    )
}

fn find_sharp() -> Result<PathBuf> {
    if let Some(raw) = std::env::var_os("SPLATCRAFT_SHARP").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(&raw);
        if p.is_file() {
            return Ok(p);
        }
        return Err(Error::Unsupported(format!(
            "SPLATCRAFT_SHARP is set to '{}' and that file is missing",
            p.display()
        )));
    }
    locate(
        "SPLATCRAFT_SHARP",
        &["sharp", "ml-sharp"],
        tools_dir().as_deref(),
    )
    .ok_or_else(|| {
        Error::Unsupported(
            "no Apple SHARP (`sharp`) executable found. Install from \
             https://github.com/apple/ml-sharp (or set SPLATCRAFT_SHARP)."
                .into(),
        )
    })
}

pub(crate) fn sharp_engine() -> Value {
    match find_sharp() {
        Ok(p) => json!({
            "engine": "sharp",
            "status": "up",
            "path": p.to_string_lossy(),
            "purpose": "one photo to a native 3DGS .ply splat in <1s (Apple ml-sharp)",
            "output": "ply",
        }),
        Err(e) => json!({
            "engine": "sharp",
            "status": "down",
            "override": "SPLATCRAFT_SHARP",
            "searched": ["sharp", "ml-sharp"],
            "purpose": "one photo to a native 3DGS .ply splat in <1s (Apple ml-sharp)",
            "output": "ply",
            "reason": e.to_string(),
        }),
    }
}

pub(crate) fn sharp(args: &Value) -> Result<Value> {
    let action = crate::paths::str_arg(args, "action")?;
    match action {
        "plan" => plan_or_start(args, false),
        "start" => plan_or_start(args, true),
        "status" | "log" | "cancel" | "list" => crate::train::train(args),
        other => Err(Error::Invalid(format!(
            "unknown sharp action '{other}' (known: plan, start, status, log, cancel, list)"
        ))),
    }
}

fn plan_or_start(args: &Value, start: bool) -> Result<Value> {
    let image_raw = crate::paths::str_arg(args, "image")?;
    let image = abs(resolve(image_raw)?)?;
    if !image.is_file() {
        return Err(Error::NotFound(format!(
            "image not found: {}",
            image.display()
        )));
    }
    if !image_ok(&image) {
        return Err(Error::Invalid(
            "image must be .png, .jpg, .jpeg, .webp or .heic".into(),
        ));
    }
    let stem = image
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let output = match opt_str(args, "output")? {
        Some(raw) => abs(resolve(raw)?)?,
        None => image.with_file_name(format!("{stem}.sharp.ply")),
    };
    let output = crate::paths::writable(output)?;
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("ply" | "spz")) {
        return Err(Error::Invalid(
            "sharp output must end in .ply or .spz".into(),
        ));
    }
    let overwrite = args
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if output.exists() && !overwrite {
        return Err(Error::Invalid(format!(
            "output already exists (pass overwrite=true): {}",
            output.display()
        )));
    }
    let device = opt_str(args, "device")?.unwrap_or("cuda");
    if !matches!(device, "cuda" | "mps" | "cpu" | "default") {
        return Err(Error::Invalid(
            "device must be cuda, mps, cpu or default".into(),
        ));
    }
    let exe = find_sharp()?;
    let data = abs(data_dir()?)?;
    let name = format!("sharp-{}", clean(stem));
    let work_dir = abs(data.join("work").join(format!("{name}-{}", job::now())))?;
    let out_dir = work_dir.join("out");

    let mut cmd_args = vec![
        "predict".to_string(),
        "-i".to_string(),
        image.to_string_lossy().into_owned(),
        "-o".to_string(),
        out_dir.to_string_lossy().into_owned(),
    ];
    if device != "default" {
        cmd_args.push("--device".to_string());
        cmd_args.push(device.to_string());
    }

    let stages = vec![
        Stage {
            name: "mkdir_out".into(),
            kind: Kind::Mkdir(out_dir.clone()),
            timeout_secs: 60,
        },
        Stage {
            name: "sharp_predict".into(),
            kind: Kind::Exec {
                program: exe.clone(),
                args: cmd_args.clone(),
            },
            timeout_secs: TIMEOUT_SHARP,
        },
        Stage {
            name: "finalize".into(),
            kind: Kind::Finalize {
                from_dir: out_dir,
                output: output.clone(),
                overwrite,
            },
            timeout_secs: 300,
        },
    ];

    if !start {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "engine": "sharp",
            "program": exe.to_string_lossy(),
            "args": cmd_args,
            "image": image.to_string_lossy(),
            "output": output.to_string_lossy(),
            "work_dir": work_dir.to_string_lossy(),
            "stages": stages.iter().map(Stage::to_json).collect::<Vec<_>>(),
            "note": "nothing was started; use action=start to run Apple SHARP and produce a native splat",
        }));
    }

    let supervisor = supervisor_exe()?;
    let (job_id, job_dir) = job::create(
        &data,
        &name,
        "photo_to_sharp",
        &stages,
        &work_dir,
        &output,
        &[],
    )?;
    spawn_supervisor(&supervisor, &job_dir)?;
    Ok(json!({
        "success": true,
        "dry_run": false,
        "engine": "sharp",
        "job_id": job_id,
        "output": output.to_string_lossy(),
        "next": "poll with action=status or action=log using this job_id",
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn sharp_plan_resolves_override_and_builds_stages() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let fake_exe = d.path().join("sharp.exe");
        let photo = d.path().join("cup.jpg");
        std::fs::write(&fake_exe, b"bin").unwrap();
        std::fs::write(&photo, b"jpg").unwrap();
        std::env::set_var("SPLATCRAFT_SHARP", &fake_exe);
        std::env::set_var("SPLATCRAFT_DATA", d.path().join("data"));
        std::env::remove_var("SPLATCRAFT_ROOT");

        let planned = sharp(&json!({
            "action": "plan",
            "image": photo.to_string_lossy(),
        }))
        .unwrap();
        assert_eq!(planned["dry_run"], true);
        assert_eq!(planned["engine"], "sharp");
        assert!(planned["output"]
            .as_str()
            .unwrap()
            .ends_with("cup.sharp.ply"));
        assert_eq!(planned["stages"].as_array().unwrap().len(), 3);
        assert_eq!(planned["args"][0], "predict");
        assert_eq!(planned["args"][5], "--device");
        assert_eq!(planned["args"][6], "cuda");

        std::env::remove_var("SPLATCRAFT_SHARP");
    }

    #[test]
    fn sharp_refuses_bad_input_before_running_anything() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let fake_exe = d.path().join("sharp.exe");
        std::fs::write(&fake_exe, b"bin").unwrap();
        let photo = d.path().join("cup.jpg");
        std::fs::write(&photo, b"jpg").unwrap();
        let doc = d.path().join("notes.txt");
        std::fs::write(&doc, b"txt").unwrap();
        std::env::set_var("SPLATCRAFT_SHARP", &fake_exe);
        std::env::set_var("SPLATCRAFT_DATA", d.path().join("data"));
        std::env::remove_var("SPLATCRAFT_ROOT");
        let p = photo.to_string_lossy();

        let missing =
            sharp(&json!({"action": "plan", "image": d.path().join("x.jpg").to_string_lossy()}));
        assert_eq!(missing.unwrap_err().error_type(), "not_found");
        let not_image = sharp(&json!({"action": "plan", "image": doc.to_string_lossy()}));
        assert_eq!(not_image.unwrap_err().error_type(), "invalid");
        let bad_out = sharp(
            &json!({"action": "plan", "image": p, "output": d.path().join("o.glb").to_string_lossy()}),
        );
        assert_eq!(bad_out.unwrap_err().error_type(), "invalid");
        let bad_dev = sharp(&json!({"action": "plan", "image": p, "device": "tpu"}));
        assert_eq!(bad_dev.unwrap_err().error_type(), "invalid");
        let exists = d.path().join("cup.sharp.ply");
        std::fs::write(&exists, b"ply").unwrap();
        assert!(sharp(&json!({"action": "plan", "image": p})).is_err());
        assert!(sharp(&json!({"action": "plan", "image": p, "overwrite": true})).is_ok());
        let cpu =
            sharp(&json!({"action": "plan", "image": p, "overwrite": true, "device": "default"}))
                .unwrap();
        assert!(!cpu["args"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "--device"));

        // A wrong override is "not found", not a silent fallback to PATH.
        std::env::set_var("SPLATCRAFT_SHARP", d.path().join("gone.exe"));
        let gone = sharp(&json!({"action": "plan", "image": p, "overwrite": true}));
        assert_eq!(gone.unwrap_err().error_type(), "unsupported");
        std::env::remove_var("SPLATCRAFT_SHARP");
    }
}
