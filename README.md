# splatcraft

![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)
![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-purple)
![ArtCraft harness](https://img.shields.io/badge/ArtCraft-harness-green)

> **Owner's Manual (Read on iPhone / Tablet / Desktop)**: Download the [**EPUB 3 e-book**](https://github.com/sandraschi/splatcraft/releases/download/v0.2.0/splatcraft-manual-v0.2.0.epub) (Apple Books, Kindle, Kobo, Calibre) or the [**Print-Ready A5 PDF**](https://github.com/sandraschi/splatcraft/releases/download/v0.2.0/splatcraft-manual-v0.2.0.pdf) ([source files](docs/booklet/)).

Pure-Rust toolkit for Gaussian splats, built on the ArtCraft 3-tier pattern.

## Install

Tell Claude, Cursor, Antigravity, or OpenCode: **Install splatcraft from github sandraschi.**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

Installs the Windows app and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP exe with the IDEs that are installed. `-Clients cursor,claude-desktop` limits that list. `-Mcpb` installs the Claude Desktop extension bundle.

More paths: [INSTALL.md](INSTALL.md).

Other ways, all detailed in [INSTALL.md](INSTALL.md): prebuilt zip, MCPB bundle for Claude
Desktop, build from source, manual MCP config. mcpb is not Python-only; its manifest supports
`binary` servers and splatcraft's bundle wraps the Rust `splatcraft-cli.exe` (validated and
packed, not yet install-tested in Claude Desktop). Training additionally needs ffmpeg, COLMAP
and Brush, which are not bundled.

**Status: Tier 5 code complete. A published 113,648-splat capture has been rendered to PNG. A first local training run is still pending.** What works today, and
nothing else is claimed:

- Read and write binary PLY (3DGS layout, SH degree 0 to 3).
- Read SPZ v2, v3 and v4, write SPZ v3 (default) or v4 (zstd, via spz_version 4). SH degree 4 returns a clear unsupported error.
- `inspect`: count, bounding box, SH degree, opacity and scale stats, non-finite count.
- `convert`: PLY <-> SPZ, atomic write, no overwrite unless asked.
- `engine_status`: honest up/down for brush, ns-train, colmap, ffmpeg, splat-transform, bunx.
  Looks at env overrides, PATH and the tools dir; nothing is executed or version-checked.
- `edit`: ordered step pipeline: `crop` (box, optional invert), `prune` (min opacity, max scale,
  non-finite), `transform` (translate, uniform scale, axis-angle rotation), `reduce_sh`.
  Edits run in RDF. Rotating splats that carry SH degree > 0 is refused, because SH rotation
  is not built; run `reduce_sh` to degree 0 first.
- `merge`: 2 to 64 files, mixed PLY/SPZ, frames unified, SH reduced to the lowest degree.
- `render`: headless GPU PNG still (wgpu-3dgs-viewer, auto-framed orbit camera, opaque black
  background). Reports `unsupported` when no GPU adapter exists. On 2026-11-14 this drew
  Marcel Padilla's houseplant capture (CC-BY-4.0, 113,648 splats) to
  `docs/screenshots/plant-front.png`. That file is a published capture rendered here, not a
  scan trained on this machine.

  The live window with the same capture, dark and light skin (taken with
  `splatcraft --open plant.ply --screenshot out.png --skin dark|light --view 18,-8`):
  [`docs/images/app-dark.png`](docs/images/app-dark.png),
  [`docs/images/app-light.png`](docs/images/app-light.png).
- `worlds`: World Labs Marble client (absorbs worldlabs-mcp): `ledger`, `credits`, `generate`,
  `status` (optional wait), `fetch` (SPZ splats, collider mesh, pano, thumbnail), `list`.
  Request shapes follow the working Python bridge. Tested against a scripted fake transport
  only: no live call has been made yet, and the file upload path (prepare_upload then PUT) is
  untested against the real service.
- `train`: video, image folder or COLMAP dataset to splat (absorbs splatmaker-mcp). Actions
  `plan` (dry run, shows every stage), `start`, `status`, `log`, `cancel`, `list`. Details below.
- `mesh`: GLB box collider from the finite positions in the file. Marble's downloaded
  collider is a separate fetch asset.
- `recolor`: tints near-grey splats with `pastoral`, `cyberpunk`, or `ova` and writes a
  texturecraft bridge JSON beside the output. Saturated splats are unchanged.
- `recipe`: offline democraft runs `info`, `convert`, `collider`, and `recolor`.
- `trellis`: one object photo to a TRELLIS.2 textured GLB (`plan` is dry, `start` is a detached job). Resolution 512, 1024, or 1536. This is a mesh, not a splat, so the viewport does not open it. The official model install is Linux with a 24GB NVIDIA GPU. `SPLATCRAFT_TRELLIS2` can point at another runner with the same arguments. fal.ai is not used.
- Live viewport in the egui app: type a path, press Load, drag to orbit, wheel to zoom,
  double-click to reset. It draws through an egui-wgpu paint callback using the same
  `LiveScene` code as the headless `render`. Verified so far: it compiles, the app starts on
  the wgpu backend, and the shared scene path passes the GPU render test. Mouse feel (drag
  direction, zoom speed) and colour on the window surface have not been judged by eye yet.
- MCP stdio server and CLI over one dispatch bus; egui host with `--smoke`.

Spend guard for `worlds`: `generate` is a dry run unless `confirm_spend` is true. Each
confirmed submit (about 1500 API credits for `marble-1.1`) is appended to
`marble-ledger.jsonl` in `SPLATCRAFT_DATA` (default `./data`, gitignored) only after the POST
succeeds. A cumulative cap (`SPLATCRAFT_MARBLE_CAP`, default 4500) refuses further submits;
a per-call `max_credits` can lower it but never raise it. The key comes from
`WORLDLABS_API_KEY` or, if that is unset, from the Windows Credential Manager (store it with
`splatcraft-cli secret set worlds`, which prompts with hidden input). `secret status` shows
whether a key is set and where from, never the value. There is no MCP tool or bus op that can
read or write secrets, and the key is never returned or logged. See docs/SECRETS_STANDARD.md. API credits are separate from the
marble.worldlabs.ai web credits (check platform.worldlabs.ai).

## Training (`train`)

The Rust code plans, launches and supervises; the heavy work is done by external programs:
ffmpeg (frame extraction), COLMAP (structure from motion) and Brush (the trainer, Rust).
Nerfstudio (Python) and splat-transform (via bunx) are only detected, never required.

- Inputs: exactly one of `video`, `images_dir`, `dataset`. Plus `output` (.ply or .spz),
  `name`, `overwrite`, `target_frames` (150), `max_resolution` (1600), `iters` (10000),
  `max_splats` (2000000), `sh_degree` (3), `quality` ("medium").
- Flags are discovered from each tool's `--help` and only seen flags are emitted, so Brush
  builds with `--total-steps` (v0.3.x) and newer ones with `--total-train-iters` both plan.
- `start` spawns a detached supervisor (`splatcraft-cli job-run`) that runs the stages with no
  shell, per-stage timeouts, a heartbeat every 5 s and a cancel marker. Jobs survive the
  caller exiting. A job whose heartbeat is stale for 45 s reports `lost`; one still queued
  after 60 s reports `not_started`.
- Layout: `<data>/jobs/<id>/{job.json,log.txt,cancel}`, event log `<data>/jobs.jsonl`, work
  dirs `<data>/work/<name>-<unix>`.
- Status: planning, process control, timeout kill and cancel are tested with real processes.
  No real video-to-splat run has completed yet. Plan against real Brush v0.3.0 and COLMAP
  4.2.1 resolves correctly. Orbit footage of a real object is needed; generated or animated
  clips will most likely fail at the COLMAP sparse-model check. Brush wants VRAM headroom.

Where the tools are found (first hit wins): env override `SPLATCRAFT_BRUSH`, `_NS_TRAIN`,
`_COLMAP`, `_FFMPEG`, `_FFPROBE`, `_SPLAT_TRANSFORM`, `_BUNX` (a set but wrong override means
"not found", no fallback), then PATH, then the tools dir `SPLATCRAFT_TOOLS` (default
`./tools`; `<tool>/bin` then `<tool>`). On this machine the tools dir is
`D:\Dev\tools\splatcraft` (brush, colmap). Without `SPLATCRAFT_TOOLS` those two report down
even though the files are there. ffmpeg is on PATH. `SPLATCRAFT_CLI` overrides the supervisor binary.

`mesh` writes a GLB box collider from the finite positions in a splat file. `recolor`
tints near-grey splats with `pastoral`, `cyberpunk`, or `ova` and writes a texturecraft
bridge JSON beside the output. `recipe info|convert|collider|recolor` are the offline
democraft runs. SH rotation is still not built. See the plan below.

## Use

```
just ci                                   # fmt, clippy, tests
cargo run -p splatcraft-mcp -- inspect --path scene.ply
cargo run -p splatcraft-mcp -- convert --input scene.ply --output scene.spz
cargo run -p splatcraft-mcp -- engines
cargo run -p splatcraft-mcp -- edit --input a.ply --output b.spz --steps "@steps.json"
cargo run -p splatcraft-mcp -- merge --inputs a.ply b.spz --output m.ply
cargo run -p splatcraft-mcp -- render --input a.ply --output a.png --yaw-deg 30
cargo run -p splatcraft-mcp -- worlds --args "@dry.json"   # {"action":"generate","prompt":"...","...":"..."} is a dry run
cargo run -p splatcraft-mcp -- mesh --input a.ply --output a.glb
cargo run -p splatcraft-mcp -- recolor --input a.ply --output tinted.ply --recipe pastoral
cargo run -p splatcraft-mcp -- recipe collider --out ./out
cargo run -p splatcraft-mcp -- train --args "@plan.json"   # {"action":"plan","video":"clip.mp4","output":"out.ply"}
cargo run -p splatcraft-mcp -- trellis --args "@photo.json" # {"action":"plan","image":"object.png","resolution":512}
cargo run -p splatcraft-mcp -- mcp        # MCP stdio server
cargo run -p splatcraft --bin splatcraft  # desktop host
```

`--steps` and `--args` take inline JSON or `@file.json` (use the file form in PowerShell,
which strips inner double quotes).

MCP tools: `splat_inspect`, `splat_convert`, `splat_edit`, `splat_merge`, `splat_render`,
`splat_worlds`, `splat_train`, `splat_engine_status`, `splat_mesh`, `splat_recolor`,
`splat_recipe`, `splat_trellis`, `splat_synth`.
Set `SPLATCRAFT_ROOT` to confine all paths to a directory.

## Plan (one row is about an hour of agent work)

| Day | Scope |
|---|---|
| 1 | Workspace, PLY and SPZ codecs, inspect, convert, engine probe, gates (done) |
| 2 | Edit ops (crop, transform, merge, prune), headless render (done); live egui viewport (done, needs a look by eye) |
| 3 | Marble client (absorbs worldlabs-mcp), spend ledger (done, offline-tested; first live read-only check pending) |
| 4 | Brush trainer adapter, ffmpeg and COLMAP prep, job ledger (done, tested with real processes); first real video-to-splat run pending a proper orbit clip |
| 5 | Collision mesh, texturecraft bridge, recolor recipes, democraft recipes (done) |

## License

MIT OR Apache-2.0.
