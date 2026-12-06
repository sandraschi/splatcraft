//! `export target=resonite` and `export target=overte`, through XRCraft.
//!
//! Both start splatcraft's asset server (127.0.0.1 only) so the world app can
//! fetch files by URL, then drive the app through XRCraft (see `xr.rs`).
//!
//! Resonite imports Gaussian splats itself (PLY and SPZ), but ResoniteLink has
//! no file or model import. So the splat is handed over as a URL to paste into
//! the world (Ctrl+V), and the collider goes in as geometry through
//! ResoniteLink mesh-JSON (`resonite.mesh_import`). Coordinates follow
//! resonite-mcp's live-verified fix: Z negated, triangle winding reversed.
//!
//! Overte has no Gaussian-splat renderer. The collider `.glb` becomes a Model
//! entity loaded from the asset server, and an optional panorama becomes a
//! Zone skybox. Because the URLs point at 127.0.0.1, only clients on this
//! computer can load them.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::export::inputs;
use crate::paths::resolve;
use crate::train::{abs, opt_str};
use crate::worlds::data_dir;
use crate::xr::{find_xrcraft, XrSession};

/// Mesh-JSON size guard: ResoniteLink sends it as one message.
pub const MAX_TRIANGLES: usize = 300_000;

/// Reads every triangle primitive of a `.glb`, with node transforms applied,
/// into ResoniteLink mesh-JSON (Z negated, winding reversed).
pub(crate) fn glb_to_mesh_json(path: &Path) -> Result<(Value, usize, usize)> {
    let bytes = std::fs::read(path)?;
    let gltf = gltf::Gltf::from_slice(&bytes)
        .map_err(|e| Error::Invalid(format!("{}: not a readable glTF: {e}", path.display())))?;
    let blob = gltf.blob.clone();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let scene = gltf
        .default_scene()
        .or_else(|| gltf.scenes().next())
        .ok_or_else(|| Error::Invalid("the glTF has no scene".into()))?;
    let mut stack: Vec<(gltf::Node, [[f32; 4]; 4])> =
        scene.nodes().map(|n| (n, identity())).collect();
    while let Some((node, parent)) = stack.pop() {
        let world = mul(&parent, &node.transform().matrix());
        if let Some(mesh) = node.mesh() {
            for prim in mesh.primitives() {
                if prim.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = prim.reader(|b| match b.source() {
                    gltf::buffer::Source::Bin => blob.as_deref(),
                    gltf::buffer::Source::Uri(_) => None,
                });
                let Some(pos) = reader.read_positions() else {
                    continue;
                };
                let base = u32::try_from(positions.len())
                    .map_err(|_| Error::Invalid("mesh too large".into()))?;
                let local: Vec<[f32; 3]> = pos.collect();
                let n = u32::try_from(local.len())
                    .map_err(|_| Error::Invalid("mesh too large".into()))?;
                positions.extend(local.iter().map(|p| apply(&world, p)));
                let idx: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..n).collect(),
                };
                for t in idx.as_chunks::<3>().0 {
                    tris.push([base + t[0], base + t[1], base + t[2]]);
                }
                if tris.len() > MAX_TRIANGLES {
                    return Err(Error::Invalid(format!(
                        "collider has more than {MAX_TRIANGLES} triangles; decimate it first \
                         (for example in Blender) before sending it to Resonite"
                    )));
                }
            }
        }
        for child in node.children() {
            stack.push((child, world));
        }
    }
    if tris.is_empty() {
        return Err(Error::Invalid(format!(
            "{} has no triangle mesh with embedded data",
            path.display()
        )));
    }
    let vertices: Vec<Value> = positions
        .iter()
        .map(|p| json!({"position": {"x": p[0], "y": p[1], "z": -p[2]}}))
        .collect();
    let triangles: Vec<Value> = tris
        .iter()
        .map(|t| json!({"vertex0Index": t[0], "vertex1Index": t[2], "vertex2Index": t[1]}))
        .collect();
    let (nv, nt) = (vertices.len(), triangles.len());
    Ok((
        json!({"vertices": vertices,
               "submeshes": [{"$type": "triangles", "triangles": triangles}]}),
        nv,
        nt,
    ))
}

fn identity() -> [[f32; 4]; 4] {
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

/// glTF matrices are column-major: `m[col][row]`.
fn mul(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for (c, col) in out.iter_mut().enumerate() {
        for (r, cell) in col.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    out
}

fn apply(m: &[[f32; 4]; 4], p: &[f32; 3]) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (r, o) in out.iter_mut().enumerate() {
        *o = m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r];
    }
    out
}

/// Starts the asset server if needed and returns the URL for `file`
/// (copied into `<data>/share` when it lies outside the data folder).
fn served_url(file: &Path) -> Result<String> {
    let st = crate::serve::serve(&json!({"action": "status"}))?;
    if st["running"] != true {
        crate::serve::serve(&json!({"action": "start"}))?;
    }
    let u = crate::serve::serve(
        &json!({"action": "url", "path": file.to_string_lossy(), "share": true}),
    )?;
    u["url"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Error::Io("the asset server gave no URL".into()))
}

fn session() -> Result<XrSession> {
    let exe = find_xrcraft().ok_or_else(|| {
        Error::Unsupported(
            "XRCraft not found: build or install sandraschi/xrcraft and put xrcraft-mcp on PATH, \
             in the tools folder, or set SPLATCRAFT_XRCRAFT"
                .into(),
        )
    })?;
    let root = abs(data_dir()?)?.join("xrcraft");
    XrSession::start(&exe, &root)
}

fn name_of(args: &Value, anchor: &Path) -> Result<String> {
    Ok(match opt_str(args, "name")? {
        Some(n) => n.to_string(),
        None => anchor
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("splat")
            .to_string(),
    })
}

fn position(args: &Value) -> Result<Value> {
    match args.get("position").filter(|v| !v.is_null()) {
        None => Ok(json!([0.0, 0.0, 0.0])),
        Some(v) => {
            let ok = v.as_array().is_some_and(|a| {
                a.len() == 3 && a.iter().all(|x| x.as_f64().is_some_and(f64::is_finite))
            });
            if ok {
                Ok(v.clone())
            } else {
                Err(Error::Invalid("position must be [x, y, z]".into()))
            }
        }
    }
}

/// Resonite's Steam app id.
const RESONITE_STEAM_ID: u32 = 2_519_830;
const OVERTE_ADMIN_PORT: u16 = 40100;

fn flag(args: &Value, k: &str) -> bool {
    args.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn port_open(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(500),
    )
    .is_ok()
}

/// Overte install folder: `SPLATCRAFT_OVERTE_DIR`, else `Program Files\Overte`.
fn overte_dir() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("SPLATCRAFT_OVERTE_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join("Overte")))?;
    dir.join("domain-server.exe").is_file().then_some(dir)
}

/// Starts a local Overte domain (domain-server + `assignment-client -n 9`,
/// hidden) when nothing answers on the admin port. Returns what it did.
fn ensure_overte_domain() -> Result<Value> {
    if port_open(OVERTE_ADMIN_PORT) {
        return Ok(json!({"started": false, "note": "a domain-server already answers on 40100"}));
    }
    let dir = overte_dir().ok_or_else(|| {
        Error::Unsupported(
            "Overte not found: install it (overte.org) or set SPLATCRAFT_OVERTE_DIR".into(),
        )
    })?;
    use crate::launch::{spawn, Window};
    spawn(&dir.join("domain-server.exe"), &[], &[], Window::Hidden)?;
    let started = Instant::now();
    while !port_open(OVERTE_ADMIN_PORT) {
        if started.elapsed() > Duration::from_secs(60) {
            return Err(Error::Api(
                "started domain-server, but nothing answers on 127.0.0.1:40100 after 60 s".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    spawn(
        &dir.join("assignment-client.exe"),
        &["-n", "9"],
        &[],
        Window::Hidden,
    )?;
    Ok(json!({"started": true, "dir": dir.to_string_lossy(),
              "note": "local domain-server and assignment-client (-n 9) started hidden; they keep running"}))
}

fn plan_only(args: &Value) -> bool {
    args.get("plan").and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn resonite(args: &Value) -> Result<Value> {
    let ins = inputs(args)?;
    let name = name_of(args, ins.anchor())?;
    let at = position(args)?;
    let port = args.get("port").and_then(Value::as_u64);
    let mesh = match &ins.mesh {
        Some(m) => Some(glb_to_mesh_json(m)?),
        None => None,
    };
    if plan_only(args) {
        return Ok(json!({"success": true, "dry_run": true, "plan": {
            "target": "resonite",
            "splat": ins.input.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "splat_handoff": "asset-server URL to paste into the world (Ctrl+V)",
            "collider": ins.mesh.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "collider_vertices": mesh.as_ref().map(|m| m.1),
            "collider_triangles": mesh.as_ref().map(|m| m.2),
            "xrcraft": find_xrcraft().map(|p| p.to_string_lossy().into_owned()),
            "steps": ["serve start", "resonite_connect", "resonite_mesh_import"],
        }, "note": "nothing was run; drop plan=true to export"}));
    }
    if flag(args, "autostart") && !crate::launch::image_running("Resonite.exe") {
        let url = format!("steam://rungameid/{RESONITE_STEAM_ID}");
        let explorer =
            Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("explorer.exe");
        crate::launch::spawn(
            &explorer,
            &[url.as_str()],
            &[],
            crate::launch::Window::Normal,
        )?;
        return Ok(json!({
            "success": true, "target": "resonite", "started_resonite": true,
            "next": "Resonite is starting through Steam. Host or join a world, enable ResoniteLink in the session settings, then run this export again (without autostart).",
        }));
    }
    let splat_url = match &ins.input {
        Some(p) => Some(served_url(p)?),
        None => None,
    };
    let mut collider = Value::Null;
    if let Some((mj, nv, nt)) = mesh {
        let mut xr = session()?;
        let connect = match port {
            Some(p) => json!({"port": p}),
            None => json!({}),
        };
        let link = xr.call("resonite_connect", connect, Duration::from_secs(30))?;
        let spawned = xr.call(
            "resonite_mesh_import",
            json!({"vertices": mj["vertices"], "submeshes": mj["submeshes"],
                   "name": format!("SplatCraft {name} collider"), "position": at}),
            Duration::from_secs(120),
        )?;
        collider = json!({"vertices": nv, "triangles": nt, "link": link, "spawned": spawned});
    }
    Ok(json!({
        "success": true,
        "target": "resonite",
        "splat_url": splat_url,
        "collider": collider,
        "next": if splat_url.is_some() {
            "In Resonite, copy splat_url and paste it into the world (Ctrl+V): Resonite imports the splat itself. The asset server must stay running until the import finishes."
        } else { "collider placed; no splat was given" },
        "notes": [
            "ResoniteLink cannot import files, so the splat goes in by URL; the collider goes in as mesh-JSON (no UVs or colors)",
            "the URL is 127.0.0.1: only a Resonite client on this computer can fetch it",
        ],
    }))
}

pub(crate) fn overte(args: &Value) -> Result<Value> {
    let ins = inputs(args)?;
    let name = name_of(args, ins.anchor())?;
    let at = position(args)?;
    let pano = match opt_str(args, "pano")? {
        Some(raw) => {
            let p = abs(resolve(raw)?)?;
            if !p.is_file() {
                return Err(Error::NotFound(format!(
                    "panorama not found: {}",
                    p.display()
                )));
            }
            Some(p)
        }
        None => None,
    };
    let Some(mesh) = ins.mesh.clone() else {
        return Err(Error::Invalid(
            "Overte cannot show Gaussian splats; give the collider .glb (mesh) to place, \
             optionally with a panorama (pano)"
                .into(),
        ));
    };
    let bridge_wait = args
        .get("bridge_wait_secs")
        .and_then(Value::as_u64)
        // XRCraft's own live test allows 180 s after the domain restarts.
        .unwrap_or(200)
        .min(600);
    if plan_only(args) {
        return Ok(json!({"success": true, "dry_run": true, "plan": {
            "target": "overte",
            "model": mesh.to_string_lossy(),
            "pano": pano.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "position": at,
            "xrcraft": find_xrcraft().map(|p| p.to_string_lossy().into_owned()),
            "steps": ["serve start", "overte_domain_status", "overte_bridge_install",
                      "wait for the bridge", "overte_entity_spawn Model",
                      if pano.is_some() { "overte_zone_spawn" } else { "no zone" }],
        }, "note": "nothing was run; drop plan=true to export"}));
    }
    let domain_start = if flag(args, "autostart") {
        ensure_overte_domain()?
    } else {
        Value::Null
    };
    let model_url = served_url(&mesh)?;
    let pano_url = match &pano {
        Some(p) => Some(served_url(p)?),
        None => None,
    };
    let mut xr = session()?;
    let domain = xr.call("overte_domain_status", json!({}), Duration::from_secs(20))?;
    xr.call("overte_bridge_install", json!({}), Duration::from_secs(60))?;
    let started = Instant::now();
    let bridge = loop {
        let st = xr.call("overte_bridge_status", json!({}), Duration::from_secs(10))?;
        if st["connected"] == true {
            break st;
        }
        if started.elapsed() > Duration::from_secs(bridge_wait) {
            return Err(Error::Api(format!(
                "the XRCraft bridge did not connect within {bridge_wait}s; is an \
                 assignment-client running for this domain? Last status: {st}"
            )));
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    let model = xr.call(
        "overte_entity_spawn",
        json!({"type": "Model", "name": format!("SplatCraft {name}"),
               "model_url": model_url, "position": at}),
        Duration::from_secs(60),
    )?;
    let zone = match &pano_url {
        Some(u) => Some(xr.call(
            "overte_zone_spawn",
            json!({"position": at, "name": format!("SplatCraft {name} sky"), "skybox_url": u}),
            Duration::from_secs(60),
        )?),
        None => None,
    };
    Ok(json!({
        "success": true,
        "target": "overte",
        "model_url": model_url,
        "pano_url": pano_url,
        "model": model,
        "zone": zone,
        "bridge": bridge,
        "domain_start": domain_start,
        // Only the shape of the domain: its node list carries host IPs.
        "domain": json!({"node_count": domain["node_count"], "node_types": domain["node_types"]}),
        "notes": [
            "Overte has no Gaussian-splat renderer: the collider mesh (and the panorama, if given) are placed, the splat is not",
            "the URLs are 127.0.0.1: only Overte clients on this computer can load them; keep the asset server running",
            "XRCraft's bridge stays registered in the domain as a persistent script (xrcraft overte.bridge_uninstall removes it)",
        ],
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn box_glb(dir: &Path) -> std::path::PathBuf {
        let splat = dir.join("b.ply");
        crate::dispatch(
            "synth",
            &json!({"path": splat.to_string_lossy(), "count": 40, "sh_degree": 0, "seed": 3}),
        )
        .unwrap();
        let glb = dir.join("b_collider.glb");
        crate::dispatch(
            "mesh",
            &json!({"input": splat.to_string_lossy(), "output": glb.to_string_lossy()}),
        )
        .unwrap();
        glb
    }

    #[test]
    fn our_box_collider_becomes_mesh_json_with_resonite_conventions() {
        let d = tempfile::tempdir().unwrap();
        let glb = box_glb(d.path());
        let (mj, nv, nt) = glb_to_mesh_json(&glb).unwrap();
        assert!(nv >= 8 && nt == 12, "a box: {nv} vertices, {nt} triangles");
        let raw = gltf::Gltf::from_slice(&std::fs::read(&glb).unwrap()).unwrap();
        let blob = raw.blob.clone();
        let prim = raw.meshes().next().unwrap().primitives().next().unwrap();
        let reader = prim.reader(|_| blob.as_deref());
        let first = reader.read_positions().unwrap().next().unwrap();
        let v0 = &mj["vertices"][0]["position"];
        assert_eq!(v0["x"].as_f64().unwrap() as f32, first[0]);
        assert_eq!(v0["z"].as_f64().unwrap() as f32, -first[2], "Z negated");
        let idx: Vec<u32> = reader.read_indices().unwrap().into_u32().take(3).collect();
        let t0 = &mj["submeshes"][0]["triangles"][0];
        assert_eq!(t0["vertex0Index"], idx[0]);
        assert_eq!(t0["vertex1Index"], idx[2], "winding reversed");
        assert_eq!(t0["vertex2Index"], idx[1]);
    }

    #[test]
    fn matrices_compose_column_major() {
        let mut t = identity();
        t[3] = [1.0, 2.0, 3.0, 1.0]; // translate
        let mut s = identity();
        s[0][0] = 2.0; // scale x
        let m = mul(&t, &s);
        assert_eq!(apply(&m, &[1.0, 0.0, 0.0]), [3.0, 2.0, 3.0]);
    }

    #[test]
    fn plans_need_no_app_and_overte_needs_a_mesh() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::env::remove_var("SPLATCRAFT_ROOT");
        let d = tempfile::tempdir().unwrap();
        let glb = box_glb(d.path());
        let r = crate::dispatch(
            "export",
            &json!({"target": "resonite", "mesh": glb.to_string_lossy(), "plan": true}),
        )
        .unwrap();
        assert_eq!(r["plan"]["collider_triangles"], 12);
        let o = crate::dispatch(
            "export",
            &json!({"target": "overte", "mesh": glb.to_string_lossy(), "plan": true}),
        )
        .unwrap();
        assert_eq!(o["plan"]["target"], "overte");
        let no_mesh = crate::dispatch(
            "export",
            &json!({"target": "overte", "input": d.path().join("b.ply").to_string_lossy(),
                    "mesh_auto": false}),
        );
        assert!(no_mesh.is_err());
        assert!(crate::dispatch(
            "export",
            &json!({"target": "overte", "mesh": glb.to_string_lossy(), "position": [1, 2]})
        )
        .is_err());
    }
}
