//! `export`: hand a splat and its collider mesh to another application.
//!
//! Target `blender` (built): background Blender (`blender -b`) imports the
//! collider mesh with the glTF importer and the splat as a PLY point cloud,
//! then saves a `.blend`. No Blender add-on and no running Blender are needed.
//! Without a Gaussian-splat add-on Blender shows the splat as points.
//!
//! Orientation: splatcraft writes PLY in RDF (the 3DGS convention); Marble's
//! collider GLB is glTF (Y up), which Blender's importer turns to Z up. The
//! splat object is rotated -90 degrees about X so both land in the same frame.
//!
//! Target `unity3d`: see `export_unity.rs`. Targets `resonite` and `overte` go
//! through XRCraft: see `export_xr.rs`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use splat_train::locate::locate;

use crate::error::{Error, Result};
use crate::ops::{self, Format};
use crate::paths::{resolve, str_arg};
use crate::train::{abs, opt_str, tools_dir};
use crate::worlds::data_dir;

/// Export targets this op knows about; all four are built.
pub const TARGETS: &[&str] = &["blender", "unity3d", "resonite", "overte"];

/// Background Blender gets this long before it is killed.
const TIMEOUT_SECS: u64 = 600;

/// Marker line the script prints with its JSON result.
const RESULT_MARK: &str = "SPLATCRAFT_RESULT ";

/// Runs inside Blender. Reads its parameters from the JSON file after `--`.
const BLENDER_SCRIPT: &str = r#"import bpy, json, math, mathutils, sys
p = json.load(open(sys.argv[sys.argv.index("--") + 1], encoding="utf-8"))
bpy.ops.wm.read_factory_settings(use_empty=True)
made = []
if p.get("mesh"):
    bpy.ops.import_scene.gltf(filepath=p["mesh"])
    for o in bpy.context.selected_objects:
        o.name = "collider_" + o.name
        made.append({"name": o.name, "kind": "collider"})
if p.get("ply"):
    bpy.ops.wm.ply_import(filepath=p["ply"])
    for o in bpy.context.selected_objects:
        o.name = "splat_points"
        o.rotation_euler = (-math.pi / 2, 0.0, 0.0)
        made.append({"name": o.name, "kind": "splat", "points": len(o.data.vertices)})
bpy.context.view_layer.update()
for m in made:
    o = bpy.data.objects[m["name"]]
    cs = [o.matrix_world @ mathutils.Vector(c) for c in o.bound_box]
    m["min"] = [round(min(c[i] for c in cs), 4) for i in range(3)]
    m["max"] = [round(max(c[i] for c in cs), 4) for i in range(3)]
bpy.ops.wm.save_as_mainfile(filepath=p["out"])
print("SPLATCRAFT_RESULT " + json.dumps({"objects": made}))
"#;

/// Finds Blender: `SPLATCRAFT_BLENDER` (a wrong override means not found),
/// PATH, the tools folder, then the newest `Blender Foundation` install.
pub fn find_blender() -> Option<PathBuf> {
    if let Some(p) = locate("SPLATCRAFT_BLENDER", &["blender"], tools_dir().as_deref()) {
        return Some(p);
    }
    if std::env::var_os("SPLATCRAFT_BLENDER").is_some_and(|v| !v.is_empty()) {
        return None;
    }
    let base = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Blender Foundation");
    newest_install(&base)
}

/// Newest `Blender X.Y/blender.exe` under `base`, by version number.
fn newest_install(base: &Path) -> Option<PathBuf> {
    let mut best: Option<((u32, u32), PathBuf)> = None;
    for entry in std::fs::read_dir(base).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(ver) = name.strip_prefix("Blender ") else {
            continue;
        };
        let mut parts = ver.split('.').map(|s| s.trim().parse::<u32>().unwrap_or(0));
        let key = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        let exe = entry.path().join("blender.exe");
        if exe.is_file() && best.as_ref().is_none_or(|(k, _)| key > *k) {
            best = Some((key, exe));
        }
    }
    best.map(|(_, p)| p)
}

/// Engine probe row for Blender (used by `engine_status`).
pub(crate) fn blender_engine() -> Value {
    match find_blender() {
        Some(p) => json!({
            "engine": "blender", "status": "up", "path": p.to_string_lossy(),
            "purpose": "export target: splat + collider mesh to a .blend",
        }),
        None => json!({
            "engine": "blender", "status": "down", "override": "SPLATCRAFT_BLENDER",
            "searched": ["blender", "Program Files/Blender Foundation"],
            "purpose": "export target: splat + collider mesh to a .blend",
        }),
    }
}

/// A `.glb`/`.gltf` next to the splat, preferring names with mesh or collider.
fn sibling_mesh(splat: &Path) -> Option<PathBuf> {
    let dir = splat.parent()?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf")
                })
        })
        .collect();
    found.sort();
    let named = found.iter().find(|p| {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        n.contains("mesh") || n.contains("collider")
    });
    named
        .cloned()
        .or_else(|| (found.len() == 1).then(|| found[0].clone()))
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub fn export(args: &Value) -> Result<Value> {
    let target = str_arg(args, "target")?;
    if !TARGETS.contains(&target) {
        return Err(Error::Invalid(format!(
            "unknown export target '{target}' (known: {})",
            TARGETS.join(", ")
        )));
    }
    match target {
        "blender" => blender(args),
        "unity3d" => crate::export_unity::unity(args),
        "resonite" => crate::export_xr::resonite(args),
        "overte" => crate::export_xr::overte(args),
        other => Err(Error::Unsupported(format!(
            "export to {other} is not built"
        ))),
    }
}

/// Splat and collider for an export: `input` (.ply/.spz), `mesh` (.glb/.gltf,
/// or found next to the splat unless `mesh_auto=false`). At least one is set.
pub(crate) struct Inputs {
    pub input: Option<PathBuf>,
    pub mesh: Option<PathBuf>,
    pub mesh_source: &'static str,
}

impl Inputs {
    /// The file that names the export (the splat, else the mesh).
    pub fn anchor(&self) -> &Path {
        self.input
            .as_deref()
            .or(self.mesh.as_deref())
            .unwrap_or_else(|| Path::new("export"))
    }
}

pub(crate) fn inputs(args: &Value) -> Result<Inputs> {
    let input = match opt_str(args, "input")? {
        Some(raw) => {
            let p = abs(resolve(raw)?)?;
            if !p.is_file() {
                return Err(Error::NotFound(format!("splat not found: {}", p.display())));
            }
            if !matches!(ext_of(&p).as_str(), "ply" | "spz") {
                return Err(Error::Invalid("input must be a .ply or .spz splat".into()));
            }
            Some(p)
        }
        None => None,
    };
    let mesh_auto = args
        .get("mesh_auto")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let given = opt_str(args, "mesh")?;
    let mesh = match given {
        Some(raw) => {
            let p = abs(resolve(raw)?)?;
            if !p.is_file() {
                return Err(Error::NotFound(format!("mesh not found: {}", p.display())));
            }
            if !matches!(ext_of(&p).as_str(), "glb" | "gltf") {
                return Err(Error::Invalid("mesh must be a .glb or .gltf file".into()));
            }
            Some(p)
        }
        None if mesh_auto => input.as_deref().and_then(sibling_mesh),
        None => None,
    };
    if input.is_none() && mesh.is_none() {
        return Err(Error::Invalid(
            "give an input splat, a mesh, or both".into(),
        ));
    }
    let mesh_source = if given.is_some() {
        "given"
    } else if mesh.is_some() {
        "found next to the splat"
    } else {
        "none"
    };
    Ok(Inputs {
        input,
        mesh,
        mesh_source,
    })
}

fn blender(args: &Value) -> Result<Value> {
    let Inputs {
        input,
        mesh,
        mesh_source,
    } = inputs(args)?;
    let Some(anchor) = input.as_ref().or(mesh.as_ref()) else {
        return Err(Error::Invalid(
            "give an input splat, a mesh, or both".into(),
        ));
    };
    let output = match opt_str(args, "output")? {
        Some(raw) => abs(resolve(raw)?)?,
        None => {
            let stem = anchor
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("export");
            anchor.with_file_name(format!("{stem}.blend"))
        }
    };
    let output = crate::paths::writable(output)?;
    if ext_of(&output) != "blend" {
        return Err(Error::Invalid("output must end in .blend".into()));
    }
    let overwrite = args
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if output.exists() && !overwrite {
        return Err(Error::Exists(format!(
            "{} already exists (pass overwrite=true to replace it)",
            output.display()
        )));
    }
    let open = args.get("open").and_then(Value::as_bool).unwrap_or(false);
    let plan_only = args.get("plan").and_then(Value::as_bool).unwrap_or(false);

    let exe = find_blender().ok_or_else(|| {
        Error::Unsupported(
            "Blender not found. Install it from https://www.blender.org/download/ \
             or set SPLATCRAFT_BLENDER to blender.exe"
                .into(),
        )
    })?;

    let work = abs(data_dir()?)?
        .join("work")
        .join(format!("export-blender-{}", splat_train::job::now()));
    let ply = match &input {
        Some(p) if ext_of(p) == "spz" => Some(work.join("splat.ply")),
        other => other.clone(),
    };
    let script = work.join("export_blender.py");
    let params = work.join("params.json");
    let blender_args: Vec<String> = vec![
        "-b".into(),
        "--factory-startup".into(),
        "--python".into(),
        script.to_string_lossy().into_owned(),
        "--".into(),
        params.to_string_lossy().into_owned(),
    ];
    let plan = json!({
        "target": "blender",
        "program": exe.to_string_lossy(),
        "args": blender_args,
        "input": input.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "mesh": mesh.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "mesh_source": mesh_source,
        "output": output.to_string_lossy(),
        "work_dir": work.to_string_lossy(),
        "open": open,
    });
    if plan_only {
        return Ok(json!({"success": true, "dry_run": true, "plan": plan,
            "note": "nothing was run; drop plan=true to export"}));
    }

    std::fs::create_dir_all(&work)?;
    if let (Some(src), Some(dst)) = (&input, &ply) {
        if src != dst {
            let (s, _, _) = ops::load(src)?;
            ops::save(dst, &s, Format::Ply)?;
        }
    }
    std::fs::write(&script, BLENDER_SCRIPT)?;
    std::fs::write(
        &params,
        serde_json::to_vec(&json!({
            "ply": ply.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "mesh": mesh.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "out": output.to_string_lossy(),
        }))
        .map_err(|e| Error::Invalid(format!("cannot write export params: {e}")))?,
    )?;

    let started = Instant::now();
    let (code, log) = run_with_timeout(&exe, &blender_args, Duration::from_secs(TIMEOUT_SECS))?;
    let secs = started.elapsed().as_secs_f64();
    std::fs::write(work.join("blender.log"), &log)?;
    let result = log
        .lines()
        .find_map(|l| l.strip_prefix(RESULT_MARK))
        .and_then(|j| serde_json::from_str::<Value>(j).ok());
    if code != Some(0) || result.is_none() || !output.is_file() {
        let tail: Vec<&str> = log.lines().rev().take(12).collect();
        return Err(Error::Api(format!(
            "Blender export failed (exit {code:?}); log: {}; last lines: {}",
            work.join("blender.log").display(),
            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
        )));
    }
    if open {
        // Blender stays open: start it without our handles (see launch.rs).
        let out_s = output.to_string_lossy().into_owned();
        crate::launch::spawn(&exe, &[out_s.as_str()], &[], crate::launch::Window::Normal)
            .map_err(|e| Error::Io(format!("export worked, but Blender did not open: {e}")))?;
    }
    Ok(json!({
        "success": true,
        "target": "blender",
        "output": output.to_string_lossy(),
        "objects": result.map(|r| r["objects"].clone()).unwrap_or(Value::Null),
        "mesh_source": plan["mesh_source"],
        "seconds": (secs * 10.0).round() / 10.0,
        "opened": open,
        "log": work.join("blender.log").to_string_lossy(),
        "note": "the splat is a point cloud in Blender unless a Gaussian-splat add-on is installed",
    }))
}

/// Runs `exe args`, returns (exit code, combined stdout+stderr). Kills the
/// process after `limit` and reports a timeout.
pub(crate) fn run_with_timeout(
    exe: &Path,
    args: &[String],
    limit: Duration,
) -> Result<(Option<i32>, String)> {
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Io(format!("cannot start {}: {e}", exe.display())))?;
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Some(st);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let log = format!(
        "{}{}",
        t_out.join().unwrap_or_default(),
        t_err.join().unwrap_or_default()
    );
    match status {
        Some(st) => Ok((st.code(), log)),
        None => Err(Error::Api(format!(
            "Blender did not finish within {} seconds and was stopped",
            limit.as_secs()
        ))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn env_setup(d: &Path) {
        std::env::set_var("SPLATCRAFT_DATA", d.join("data"));
        std::env::remove_var("SPLATCRAFT_ROOT");
    }

    #[test]
    fn plan_finds_the_sibling_collider_and_names_the_blend() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        env_setup(d.path());
        let fake = d.path().join("blender.exe");
        std::fs::write(&fake, b"bin").unwrap();
        std::env::set_var("SPLATCRAFT_BLENDER", &fake);
        let w = d.path().join("w-1");
        std::fs::create_dir_all(&w).unwrap();
        std::fs::write(w.join("w-1_500k.spz"), b"spz").unwrap();
        std::fs::write(w.join("w-1_mesh.glb"), b"glb").unwrap();

        let r = export(&json!({"target": "blender", "plan": true,
            "input": w.join("w-1_500k.spz").to_string_lossy()}))
        .unwrap();
        assert_eq!(r["dry_run"], true);
        let p = &r["plan"];
        assert!(p["mesh"].as_str().unwrap().ends_with("w-1_mesh.glb"));
        assert_eq!(p["mesh_source"], "found next to the splat");
        assert!(p["output"].as_str().unwrap().ends_with("w-1_500k.blend"));
        assert_eq!(p["args"][0], "-b");
        assert_eq!(p["args"][4], "--");

        let no_auto = export(
            &json!({"target": "blender", "plan": true, "mesh_auto": false,
            "input": w.join("w-1_500k.spz").to_string_lossy()}),
        )
        .unwrap();
        assert!(no_auto["plan"]["mesh"].is_null());
        std::env::remove_var("SPLATCRAFT_BLENDER");
    }

    #[test]
    fn bad_requests_are_refused_before_blender_runs() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        env_setup(d.path());
        let fake = d.path().join("blender.exe");
        std::fs::write(&fake, b"bin").unwrap();
        std::env::set_var("SPLATCRAFT_BLENDER", &fake);
        let ply = d.path().join("a.ply");
        std::fs::write(&ply, b"ply").unwrap();
        let txt = d.path().join("a.txt");
        std::fs::write(&txt, b"x").unwrap();
        let p = ply.to_string_lossy();

        let t = |v: Value| export(&v).unwrap_err().error_type();
        assert_eq!(t(json!({"target": "maya"})), "invalid");
        assert_eq!(t(json!({"target": "resonite", "input": p})), "unsupported");
        assert_eq!(t(json!({"target": "blender"})), "invalid");
        assert_eq!(
            t(json!({"target": "blender", "input": txt.to_string_lossy()})),
            "invalid"
        );
        assert_eq!(
            t(json!({"target": "blender", "input": d.path().join("no.ply").to_string_lossy()})),
            "not_found"
        );
        assert_eq!(
            t(json!({"target": "blender", "input": p, "mesh": p})),
            "invalid"
        );
        assert_eq!(
            t(
                json!({"target": "blender", "input": p, "output": d.path().join("x.fbx").to_string_lossy()})
            ),
            "invalid"
        );
        std::fs::write(d.path().join("a.blend"), b"old").unwrap();
        assert_eq!(t(json!({"target": "blender", "input": p})), "exists");
        assert!(
            export(&json!({"target": "blender", "input": p, "overwrite": true, "plan": true}))
                .is_ok()
        );

        // A wrong override is not found; it never falls back to another Blender.
        std::env::set_var("SPLATCRAFT_BLENDER", d.path().join("gone.exe"));
        assert_eq!(
            t(json!({"target": "blender", "input": p, "overwrite": true})),
            "unsupported"
        );
        std::env::remove_var("SPLATCRAFT_BLENDER");
    }

    #[test]
    fn newest_install_wins() {
        let d = tempfile::tempdir().unwrap();
        for v in [
            "Blender 4.3",
            "Blender 4.10",
            "Blender 3.6",
            "NotBlender 9.9",
        ] {
            let dir = d.path().join(v);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("blender.exe"), b"bin").unwrap();
        }
        let got = newest_install(d.path()).unwrap();
        assert!(
            got.to_string_lossy().contains("Blender 4.10"),
            "{}",
            got.display()
        );
    }

    /// Real background Blender. Opt in with SPLATCRAFT_TEST_BLENDER=1.
    #[test]
    fn real_blender_export_when_enabled() {
        if std::env::var("SPLATCRAFT_TEST_BLENDER").as_deref() != Ok("1") {
            eprintln!("skipped: set SPLATCRAFT_TEST_BLENDER=1 to run Blender");
            return;
        }
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        env_setup(d.path());
        // Off-centre on purpose: a symmetric splat hides a flipped axis.
        let raw = d.path().join("raw.ply").to_string_lossy().into_owned();
        crate::dispatch("synth", &json!({"path": raw, "count": 500})).unwrap();
        let ply = d.path().join("s.ply").to_string_lossy().into_owned();
        crate::dispatch(
            "edit",
            &json!({"input": raw, "output": ply,
                    "steps": [{"op": "transform", "translate": [2.0, 3.0, 4.0]}]}),
        )
        .unwrap();
        let glb = d.path().join("s_mesh.glb").to_string_lossy().into_owned();
        crate::dispatch("mesh", &json!({"input": ply, "output": glb})).unwrap();
        let r = export(&json!({"target": "blender", "input": ply})).unwrap();
        assert!(Path::new(r["output"].as_str().unwrap()).is_file());
        let objs = r["objects"].as_array().unwrap();
        let splat = objs.iter().find(|o| o["kind"] == "splat").unwrap();
        let coll = objs.iter().find(|o| o["kind"] == "collider").unwrap();
        assert_eq!(splat["points"], 500);
        // The generated box is the splat's own bounds, so in Blender the
        // collider must enclose the points on every axis.
        for i in 0..3 {
            let s_lo = splat["min"][i].as_f64().unwrap();
            let s_hi = splat["max"][i].as_f64().unwrap();
            let c_lo = coll["min"][i].as_f64().unwrap();
            let c_hi = coll["max"][i].as_f64().unwrap();
            assert!(
                c_lo <= s_lo + 1e-2 && s_hi <= c_hi + 1e-2,
                "axis {i}: splat {splat} collider {coll}"
            );
        }
    }
}
