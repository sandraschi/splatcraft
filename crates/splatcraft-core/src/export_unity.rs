//! `export target=unity3d`: put a splat and its collider into a Unity project.
//!
//! Files land in `<project>/Assets/SplatCraft/<name>/`: the splat as standard
//! 3DGS PLY (`.spz` is converted), the collider `.glb`, and `splatcraft.json`
//! describing both. Unity imports them the next time the editor (or a
//! batchmode run) sees the project.
//!
//! - The `.glb` imports as a model only with Unity glTFast; `add_gltfast=true`
//!   adds `com.unity.cloud.gltfast` to `Packages/manifest.json` (off by
//!   default: it edits the user's project).
//! - Unity has no built-in splat renderer. The `.ply` imports as a plain asset;
//!   to render it, install a Gaussian-splat package (for example
//!   aras-p/UnityGaussianSplatting) and create its splat asset from the file.
//! - `verify=true` runs Unity headless on the project (`-batchmode -quit`) and
//!   reads the import log for our files. Refused while the project is open in
//!   an editor (Unity locks it).
//!
//! No unity3d-mcp: worldlabs-mcp posted to `/api/worldlabs/import` on port
//! 10730, which unity3d-mcp does not serve, so that export never worked.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::export::{inputs, run_with_timeout};
use crate::ops::{self, Format};
use crate::paths::resolve;
use crate::train::{abs, opt_str};
use crate::worlds::data_dir;

/// glTFast version added by `add_gltfast` (newest on packages.unity.com,
/// checked 2026-12-06).
pub const GLTFAST: (&str, &str) = ("com.unity.cloud.gltfast", "6.18.0");
const VERIFY_TIMEOUT_SECS: u64 = 900;
const DEST: &str = "SplatCraft";

/// Editor version from `ProjectSettings/ProjectVersion.txt`.
pub(crate) fn project_version(project: &Path) -> Option<String> {
    let text =
        std::fs::read_to_string(project.join("ProjectSettings").join("ProjectVersion.txt")).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("m_EditorVersion:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Unity editor for `version`: `SPLATCRAFT_UNITY` (a wrong override means not
/// found), else the Unity Hub install of exactly that version.
pub(crate) fn find_unity(version: Option<&str>) -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("SPLATCRAFT_UNITY").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        return p.is_file().then_some(p);
    }
    let base = PathBuf::from(std::env::var_os("ProgramFiles")?)
        .join("Unity")
        .join("Hub")
        .join("Editor");
    let exe = |v: &str| base.join(v).join("Editor").join("Unity.exe");
    match version {
        Some(v) => Some(exe(v)).filter(|p| p.is_file()),
        None => {
            let mut all: Vec<String> = std::fs::read_dir(&base)
                .ok()?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|v| exe(v).is_file())
                .collect();
            all.sort();
            all.pop().map(|v| exe(&v))
        }
    }
}

fn project_arg(args: &Value) -> Result<PathBuf> {
    let raw = match opt_str(args, "project")? {
        Some(r) => r.to_string(),
        None => std::env::var("SPLATCRAFT_UNITY_PROJECT")
            .ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                Error::Invalid(
                    "give project (the Unity project folder) or set SPLATCRAFT_UNITY_PROJECT"
                        .into(),
                )
            })?,
    };
    let p = crate::paths::writable(abs(resolve(&raw)?)?)?;
    if !p.join("Assets").is_dir() || !p.join("Packages").join("manifest.json").is_file() {
        return Err(Error::Invalid(format!(
            "{} is not a Unity project (needs Assets/ and Packages/manifest.json)",
            p.display()
        )));
    }
    Ok(p)
}

/// Folder name: letters, digits, `-` and `_` only.
fn safe_name(raw: &str) -> String {
    let s: String = raw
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
    if s.trim_matches('_').is_empty() {
        "splat".into()
    } else {
        s
    }
}

/// Adds glTFast to `Packages/manifest.json` if missing. Returns whether it changed.
pub(crate) fn ensure_gltfast(manifest: &Path) -> Result<bool> {
    let text = std::fs::read_to_string(manifest)?;
    let mut v: Value = serde_json::from_str(&text)
        .map_err(|e| Error::Invalid(format!("{} is not valid JSON: {e}", manifest.display())))?;
    let deps = v
        .get_mut("dependencies")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::Invalid("Packages/manifest.json has no dependencies".into()))?;
    if deps.contains_key(GLTFAST.0) {
        return Ok(false);
    }
    deps.insert(GLTFAST.0.into(), json!(GLTFAST.1));
    let out = serde_json::to_string_pretty(&v)
        .map_err(|e| Error::Invalid(format!("cannot write manifest: {e}")))?;
    std::fs::write(manifest, out + "\n")?;
    Ok(true)
}

/// Importer named in `<file>.meta` (e.g. `ScriptedImporter`), once Unity has
/// imported the file.
pub(crate) fn meta_importer(file: &Path) -> Option<String> {
    let mut meta = file.as_os_str().to_owned();
    meta.push(".meta");
    let text = std::fs::read_to_string(PathBuf::from(meta)).ok()?;
    text.lines()
        .find(|l| !l.starts_with(' ') && l.trim_end().ends_with("Importer:"))
        .map(|l| l.trim_end().trim_end_matches(':').to_string())
}

fn has_gltfast(manifest: &Path) -> bool {
    std::fs::read_to_string(manifest)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["dependencies"].get(GLTFAST.0).is_some())
}

/// What the batchmode log says about files under `rel_dir` (e.g.
/// `Assets/SplatCraft/room`): the importer per file, and error lines.
pub(crate) fn read_import_log(log: &str, rel_dir: &str) -> Value {
    let mut imported = serde_json::Map::new();
    let mut errors = Vec::new();
    for line in log.lines() {
        if let Some(rest) = line.trim().strip_prefix("Start importing ") {
            if let Some(path) = rest.strip_prefix(rel_dir) {
                let file = path.trim_start_matches('/');
                let name = file.split(" using ").next().unwrap_or(file).trim();
                let importer = rest
                    .split(" -> ")
                    .next()
                    .unwrap_or(rest)
                    .rsplit_once('(')
                    .and_then(|(_, r)| r.split(')').next())
                    .unwrap_or("?");
                if !name.is_empty() {
                    imported.insert(name.to_string(), json!(importer));
                }
            }
        }
        let l = line.to_ascii_lowercase();
        if line.contains(rel_dir) && (l.contains("error") || l.contains("exception")) {
            errors.push(line.trim().chars().take(300).collect::<String>());
        }
    }
    // glTFast's importer is a ScriptedImporter; the package line proves it loaded.
    let gltfast_loaded = log.contains("com.unity.cloud.gltfast@");
    json!({"imported": imported, "errors": errors, "gltfast_loaded": gltfast_loaded})
}

pub(crate) fn unity(args: &Value) -> Result<Value> {
    let ins = inputs(args)?;
    if let Some(m) = &ins.mesh {
        if !m
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            return Err(Error::Invalid(
                "Unity export takes a .glb collider (a .gltf has separate buffer files)".into(),
            ));
        }
    }
    let project = project_arg(args)?;
    let stem = ins
        .anchor()
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("splat");
    let name = safe_name(opt_str(args, "name")?.unwrap_or(stem));
    let rel_dir = format!("Assets/{DEST}/{name}");
    let dest = project.join("Assets").join(DEST).join(&name);
    let flag = |k: &str| args.get(k).and_then(Value::as_bool).unwrap_or(false);
    let (overwrite, add_gltfast, verify, open, plan_only) = (
        flag("overwrite"),
        flag("add_gltfast"),
        flag("verify"),
        flag("open"),
        flag("plan"),
    );
    let version = project_version(&project);
    let editor = find_unity(version.as_deref());
    let manifest = project.join("Packages").join("manifest.json");
    let splat_file = ins.input.as_ref().map(|_| dest.join(format!("{name}.ply")));
    let mesh_file = ins
        .mesh
        .as_ref()
        .map(|_| dest.join(format!("{name}_collider.glb")));
    let plan = json!({
        "target": "unity3d",
        "project": project.to_string_lossy(),
        "editor_version": version,
        "editor": editor.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "dest": dest.to_string_lossy(),
        "splat": splat_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "mesh": mesh_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "mesh_source": ins.mesh_source,
        "gltfast_present": has_gltfast(&manifest),
        "add_gltfast": add_gltfast,
        "verify": verify,
        "open": open,
    });
    if plan_only {
        return Ok(json!({"success": true, "dry_run": true, "plan": plan,
            "note": "nothing was written; drop plan=true to export"}));
    }
    if dest.exists() && !overwrite {
        return Err(Error::Exists(format!(
            "{} already exists (pass overwrite=true to replace it)",
            dest.display()
        )));
    }
    let locked = project.join("Temp").join("UnityLockfile").exists();
    if verify && locked {
        return Err(Error::Invalid(
            "the project is open in a Unity editor, which locks it; close it to verify, \
             or export without verify and let the open editor import the files"
                .into(),
        ));
    }
    if (verify || open) && editor.is_none() {
        return Err(Error::Unsupported(format!(
            "Unity editor {} not found in Unity Hub; install it or set SPLATCRAFT_UNITY",
            version.as_deref().unwrap_or("(any)")
        )));
    }

    std::fs::create_dir_all(&dest)?;
    let mut splats = None;
    if let (Some(src), Some(dst)) = (&ins.input, &splat_file) {
        let (s, _, _) = ops::load(src)?;
        splats = Some(s.len());
        ops::save(dst, &s, Format::Ply)?;
    }
    if let (Some(src), Some(dst)) = (&ins.mesh, &mesh_file) {
        std::fs::copy(src, dst)?;
    }
    std::fs::write(
        dest.join("splatcraft.json"),
        serde_json::to_vec_pretty(&json!({
            "made_by": "splatcraft export target=unity3d",
            "splat": splat_file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()),
            "splat_source": ins.input.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "splat_format": "3DGS PLY (RDF, as trained); a Gaussian-splat package is needed to render it",
            "collider": mesh_file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()),
            "collider_source": ins.mesh.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "collider_format": "glTF binary (Y up); imports with com.unity.cloud.gltfast",
        }))
        .map_err(|e| Error::Invalid(format!("cannot write splatcraft.json: {e}")))?,
    )?;
    let gltfast_added = if add_gltfast {
        ensure_gltfast(&manifest)?
    } else {
        false
    };

    let mut verified = Value::Null;
    if verify {
        if let Some(exe) = &editor {
            let work = abs(data_dir()?)?
                .join("work")
                .join(format!("export-unity-{}", splat_train::job::now()));
            std::fs::create_dir_all(&work)?;
            let log_path = work.join("unity.log");
            let uargs: Vec<String> = vec![
                "-batchmode".into(),
                "-nographics".into(),
                "-quit".into(),
                "-projectPath".into(),
                project.to_string_lossy().into_owned(),
                "-logFile".into(),
                log_path.to_string_lossy().into_owned(),
            ];
            let started = Instant::now();
            let (code, _) =
                run_with_timeout(exe, &uargs, Duration::from_secs(VERIFY_TIMEOUT_SECS))?;
            let log = std::fs::read_to_string(&log_path).unwrap_or_default();
            let report = read_import_log(&log, &rel_dir);
            // Unity writes `<file>.meta` naming the importer it used; that holds
            // even when an unchanged file is not re-imported (and not logged).
            let importers: serde_json::Map<String, Value> = [&splat_file, &mesh_file]
                .into_iter()
                .flatten()
                .map(|f| {
                    let name = f
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    (name, json!(meta_importer(f)))
                })
                .collect();
            let glb_ok = mesh_file.as_ref().is_none_or(|f| {
                has_gltfast(&manifest)
                    && matches!(meta_importer(f).as_deref(), Some("ScriptedImporter"))
            });
            verified = json!({
                "exit_code": code,
                "seconds": started.elapsed().as_secs(),
                "log": log_path.to_string_lossy(),
                "imported_this_run": report["imported"],
                "importers": importers,
                "errors": report["errors"],
                "collider_imported_as_model": mesh_file.is_some().then_some(glb_ok),
            });
            if code != Some(0) || !report["errors"].as_array().is_none_or(Vec::is_empty) {
                return Err(Error::Api(format!(
                    "files were written to {}, but the Unity import reported problems: {verified}",
                    dest.display()
                )));
            }
        }
    }
    if open {
        if let Some(exe) = &editor {
            let p = project.to_string_lossy().into_owned();
            crate::launch::spawn(
                exe,
                &["-projectPath", p.as_str()],
                &[],
                crate::launch::Window::Normal,
            )
            .map_err(|e| Error::Io(format!("export worked, but Unity did not open: {e}")))?;
        }
    }
    let gltfast_now = has_gltfast(&manifest);
    Ok(json!({
        "success": true,
        "target": "unity3d",
        "dest": dest.to_string_lossy(),
        "splat": splat_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "splats": splats,
        "collider": mesh_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "mesh_source": ins.mesh_source,
        "gltfast_added": gltfast_added,
        "gltfast_present": gltfast_now,
        "verified": verified,
        "opened": open,
        "notes": [
            if gltfast_now { "the collider imports as a model (glTFast is in the project)" }
            else { "the collider stays a plain file until glTFast is added (add_gltfast=true)" },
            "Unity has no built-in splat renderer: install a Gaussian-splat package and create its asset from the .ply",
            "alignment of splat and collider inside Unity is not verified yet",
        ],
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn fake_project(root: &Path) -> PathBuf {
        let p = root.join("proj");
        std::fs::create_dir_all(p.join("Assets")).unwrap();
        std::fs::create_dir_all(p.join("Packages")).unwrap();
        std::fs::create_dir_all(p.join("ProjectSettings")).unwrap();
        std::fs::write(
            p.join("Packages").join("manifest.json"),
            r#"{"dependencies": {"com.unity.ugui": "2.0.0"}}"#,
        )
        .unwrap();
        std::fs::write(
            p.join("ProjectSettings").join("ProjectVersion.txt"),
            "m_EditorVersion: 6000.2.14f1\nm_EditorVersionWithRevision: x\n",
        )
        .unwrap();
        p
    }

    #[test]
    fn version_manifest_and_names() {
        let d = tempfile::tempdir().unwrap();
        let p = fake_project(d.path());
        assert_eq!(project_version(&p).as_deref(), Some("6000.2.14f1"));
        let m = p.join("Packages").join("manifest.json");
        assert!(!has_gltfast(&m));
        assert!(ensure_gltfast(&m).unwrap());
        assert!(has_gltfast(&m));
        assert!(!ensure_gltfast(&m).unwrap(), "second call changes nothing");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&m).unwrap()).unwrap();
        assert_eq!(
            v["dependencies"]["com.unity.ugui"], "2.0.0",
            "kept the rest"
        );
        assert_eq!(safe_name("my room (2)"), "my_room__2_");
        assert_eq!(safe_name("..."), "splat");
        let f = p.join("Assets").join("a.glb");
        assert_eq!(meta_importer(&f), None);
        std::fs::write(
            p.join("Assets").join("a.glb.meta"),
            "fileFormatVersion: 2\nguid: 1\nScriptedImporter:\n  internalIDToNameTable: []\n",
        )
        .unwrap();
        assert_eq!(meta_importer(&f).as_deref(), Some("ScriptedImporter"));
    }

    #[test]
    fn import_log_is_read_per_file() {
        let log = "Start importing Assets/SplatCraft/room/room_collider.glb using Guid(1) (GltfImporter) -> (artifact id: 'a')\n\
                   Start importing Assets/SplatCraft/room using Guid(0) (DefaultImporter) -> (artifact id: 'z')\n\
                   Start importing Assets/SplatCraft/room/room.ply using Guid(2) (DefaultImporter) -> (artifact id: 'b')\n\
                   Start importing Assets/Other/x.png using Guid(3) (TextureImporter) -> (artifact id: 'c')\n\
                   Error: something about Assets/SplatCraft/room/room_collider.glb\n";
        let r = read_import_log(log, "Assets/SplatCraft/room");
        assert_eq!(r["gltfast_loaded"], false);
        assert_eq!(r["imported"]["room_collider.glb"], "GltfImporter");
        assert_eq!(r["imported"]["room.ply"], "DefaultImporter");
        assert!(r["imported"].get("x.png").is_none());
        assert!(
            r["imported"].get("").is_none(),
            "the folder itself is not a file"
        );
        assert_eq!(r["errors"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn export_writes_the_files_and_refuses_to_clobber() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("SPLATCRAFT_DATA", d.path().join("data"));
        std::env::remove_var("SPLATCRAFT_ROOT");
        let p = fake_project(d.path());
        let splat = d.path().join("room.spz");
        crate::dispatch(
            "synth",
            &json!({"path": splat.to_string_lossy(), "count": 50, "sh_degree": 0, "seed": 1}),
        )
        .unwrap();
        std::fs::write(d.path().join("room_collider.glb"), b"glTF-fake").unwrap();
        let args = json!({"target": "unity3d", "input": splat.to_string_lossy(),
                          "project": p.to_string_lossy()});
        let planned = crate::dispatch(
            "export",
            &json!({"target": "unity3d",
            "input": splat.to_string_lossy(), "project": p.to_string_lossy(), "plan": true}),
        )
        .unwrap();
        assert_eq!(planned["dry_run"], true);
        assert!(
            !p.join("Assets").join("SplatCraft").exists(),
            "plan writes nothing"
        );
        let r = crate::dispatch("export", &args).unwrap();
        let dest = p.join("Assets").join("SplatCraft").join("room");
        assert_eq!(r["splats"], 50);
        assert_eq!(r["mesh_source"], "found next to the splat");
        assert!(dest.join("room.ply").is_file());
        assert_eq!(
            std::fs::read(dest.join("room_collider.glb")).unwrap(),
            b"glTF-fake"
        );
        assert!(dest.join("splatcraft.json").is_file());
        assert_eq!(r["gltfast_added"], false, "manifest untouched by default");
        assert!(crate::dispatch("export", &args).is_err(), "no overwrite");
        let again = crate::dispatch(
            "export",
            &json!({"target": "unity3d", "input": splat.to_string_lossy(),
                    "project": p.to_string_lossy(), "overwrite": true, "add_gltfast": true}),
        )
        .unwrap();
        assert_eq!(again["gltfast_added"], true);
        let bad = crate::dispatch(
            "export",
            &json!({"target": "unity3d", "input": splat.to_string_lossy(),
                    "project": d.path().to_string_lossy()}),
        );
        assert!(bad.is_err(), "not a Unity project");
    }
}
