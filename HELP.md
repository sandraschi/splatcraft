# SplatCraft Help & Operator Guide

Pure-Rust Gaussian splat toolkit (`PLY`, `SPZ v2/v3/v4`), edit pipeline, headless & live `wgpu` 3DGS renderer, World Labs Marble client with hard spend cap, detached video-to-splat training supervisor (`ffmpeg` -> `COLMAP` -> `Brush`), and TRELLIS.2 sidecar planner.

## Help topics

The same topics open inside the app with F1 or Help > Help Topics.

- [Getting started](docs/help/getting-started.md)
- [Two ways to make splats](docs/help/two-ways.md)
- [DIY pipeline](docs/help/diy-pipeline.md)
- [World Labs credits and costs](docs/help/worldlabs.md)
- [Editing](docs/help/editing.md)
- [Formats](docs/help/formats.md)
- [Exports and VR hand-offs](docs/help/exports.md)
- [Work Board](docs/help/board.md)
- [LLM and chat](docs/help/llm.md)
- [Troubleshooting](docs/help/troubleshooting.md)
- [Keyboard shortcuts](docs/help/shortcuts.md)

## 1. Get Started

1. **Check External Tools**: Run `splatcraft-cli engines` (or `cargo run -p splatcraft-mcp -- engines`) to check presence of `brush`, `colmap`, `ffmpeg`, `ns-train`, `splat-transform`, and `bunx` (set `SPLATCRAFT_TOOLS` if tools live outside `PATH`, e.g. `D:\Dev\tools\splatcraft`).
2. **Inspect & Convert a Splat**:
   ```powershell
   splatcraft-cli inspect --path scene.ply
   splatcraft-cli convert --input scene.ply --output scene.spz
   ```
3. **Edit & Render**:
   ```powershell
   splatcraft-cli edit --input a.ply --output b.spz --steps "@steps.json"
   splatcraft-cli render --input a.ply --output a.png --yaw-deg 30
   ```
4. **Open the Live 3D Viewport**: Run `splatcraft` (`cargo run -p splatcraft --bin splatcraft`), enter a `.ply`/`.spz` path, click **Load**, drag to orbit, scroll to zoom, double-click to reset.
5. **Plan a Training Run (Dry Run First)**:
   ```powershell
   splatcraft-cli train --args "@plan.json"   # {"action":"plan","video":"clip.mp4","output":"out.ply"}
   ```

## 2. Safety & Spend Guards

- **World Labs Marble Spend Cap**: `worlds` `generate` is a dry run unless `confirm_spend: true`. Confirmed submits are logged to `marble-ledger.jsonl` and capped by `SPLATCRAFT_MARBLE_CAP` (default `4500` credits).
- **Secret Isolation (`craft-secrets`)**: API keys come from `WORLDLABS_API_KEY` or Windows Credential Manager (`splatcraft-cli secret set worlds`). No MCP tool can read or write secrets.
- **SH Rotation Guard**: Rotating splats with SH degree > 0 is explicitly refused until you run `reduce_sh` to degree 0 first.
- **Path Confinement**: Set `SPLATCRAFT_ROOT` to restrict all file reads/writes beneath one directory.
- **No Overwrite by Default**: `convert` writes atomically and refuses to overwrite unless explicitly requested.

## 3. Crate Documentation

- Core & Codecs: [splatcraft-core](crates/splatcraft-core/README.md) | [splat-formats](crates/splat-formats/README.md) | [splat-ops](crates/splat-ops/README.md) | [craft-secrets](crates/craft-secrets/README.md)
- Rendering, Training & Worlds: [splat-view](crates/splat-view/README.md) | [splat-train](crates/splat-train/README.md) | [splat-worlds](crates/splat-worlds/README.md)
- CLI, MCP & Desktop: [splatcraft-mcp](crates/splatcraft-mcp/README.md) | [splatcraft-app](crates/splatcraft-app/README.md)

## 4. Functions

- **Formats**: read and write binary PLY (SH degree 0-3); read SPZ v2, v3 and v4, write v3 (v4 on
  request).
- **Inspect and convert** splats, atomically and without overwriting.
- **Edit**: crop, prune, transform, reduce SH degree; **merge** 2-64 files.
- **Render** stills headless, and a live 3D viewport in the window.
- **Train** from video: a planned and supervised ffmpeg, COLMAP and Brush run.
- **World Labs Marble**: generate worlds behind a spend cap and a ledger.
- **Studio**: collision mesh, recolor of grey splats, exports and VR hand-offs.
- **Work Board** and **library** of your splats.

## 5. Usage (GUI, CLI & MCP)

### In the window

Run `splatcraft`, open a `.ply` or `.spz` (Ctrl+O), drag to orbit, scroll to zoom, double-click
to reset. F1 opens the help topics listed above.

### CLI

```powershell
splatcraft-cli inspect --path scene.ply
splatcraft-cli convert --input scene.ply --output scene.spz
splatcraft-cli engines
```

### MCP

`splatcraft-cli mcp` serves tools such as `splat_inspect`, `splat_convert`, `splat_edit`,
`splat_render`, `splat_train` and `splat_worlds`. No MCP tool can read or write secrets.

## 6. Tips & Tricks

- Run `engines` first; it shows which external tools were found without running any.
- Plan a training run before you start it; the plan shows each step.
- Reduce SH to degree 0 before you rotate a splat.
- Set `SPLATCRAFT_TOOLS` when brush, colmap and ffmpeg live outside `PATH`.
- SPZ is much smaller than PLY for sharing.

## 7. Planned Extensions

Open items in `docs/TIERED_PLAN.md` (as of 2026-12-13):

- The first real local training run (needs an orbit capture).
- An LLM chat dock with local (Ollama, LM Studio) and cloud providers, a privacy banner for
  cloud, and the six standard LLM tools over MCP.
- World Labs prompt helpers with the local model.
- Placing an avatar and a world TV into a world.

## 8. Other Crafts

- **TextureCraft**: recolor writes a bridge file beside the output for TextureCraft to apply.
- **democraft-mcp** calls the offline `recipe` command for demos.
- No other craft exchanges data with SplatCraft (as of 2026-12-13).
