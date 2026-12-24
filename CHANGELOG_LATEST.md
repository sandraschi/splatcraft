# SplatCraft v0.4.0

Changes since v0.3.0:

- feat(llm): five LLM tools over MCP and CLI, keys in the credential store
- feat(app): chat dock and LLM settings (Tier 9)
- feat(core): one tool table for MCP and the chat, plus a bundled skill
- fix(deny): allow the aicraft git source that craft-biz-ui now needs
- fix(scripts): make Get-FileHash resolve under Windows PowerShell 5.1
- fix(mcp): negotiate protocolVersion on initialize instead of hardcoding 2026-07-28
- deps: craft-biz-ui v0.3.6 (shared chat dock)
- deps: craft-biz-ui v0.3.5 (skins in the suite shell)
- deps: craft-biz-ui v0.3.4 (Help Center Markdown renderer)
- docs(help): HELP.md gets the seven Help Center sections

## Install

Download the per-user `splatcraft-0.4.0-setup.exe` (no admin rights, adds a
Start Menu entry and an uninstaller) or the plain `.exe` files below.
`SHA256SUMS.txt` lists the checksums. The owner's manual is attached as PDF
(print, A5) and EPUB (phone, tablet, e-reader). The exes are unsigned:
Windows SmartScreen may ask, choose "More info" then "Run anyway".

---

_Previous release notes, kept for reference (full history in CHANGELOG.md):_

# SplatCraft v0.3.0

Changes since v0.2.0:

- fix(deny): ignore RUSTSEC-2026-0344 for the splats dev-dep tree
- docs(spz): v4 read/write instead of v4-rejected
- feat(spz): wire v4 through convert, CLI, MCP and worlds
- feat(spz): native v4 (zstd) codec in splat-formats

## Install

Download the per-user `splatcraft-0.3.0-setup.exe` (no admin rights, adds a
Start Menu entry and an uninstaller) or the plain `.exe` files below.
`SHA256SUMS.txt` lists the checksums. The owner's manual is attached as PDF
(print, A5) and EPUB (phone, tablet, e-reader). The exes are unsigned:
Windows SmartScreen may ask, choose "More info" then "Run anyway".

---

_Previous release notes, kept for reference (full history in CHANGELOG.md):_

# SplatCraft v0.2.0

Changes since v0.1.0:

- fix(deps): serde_json 1.0.154 -> 1.0.157 for three new advisories
- docs(gaps): list what is missing for meshes of real objects
- feat(app): add Media Sources panel for Plex and Paintings (Tier 8c)
- docs: viewport eye-check done, screenshots attributed, Tier 11 and beta TODO ticked
- docs: real app window, dark and light, with the houseplant capture
- app: --screenshot mode for real-window evidence, keyboard hint in the viewport
- ci: install the wasm32 target that xtask's wasm step needs
- docs: shared Craft agent rules, feature names, gaps and parity
- Craft rules: MCP automation roots, no script host, own feature names
- fix(launch): Windows-only helpers compiled only on Windows and in tests
- storytold: NOTICE, ATTRIBUTION, xtask ci, cargo-deny, CI workflow, packaging
- release: per-user NSIS setup.exe beside the plain exes
- test(onboarding): golden for the welcome wizard (engines step, light skin)
- onboarding: welcome wizard, diagnostics, ONBOARDING.md
- test(help): golden for the help browser (Exports topic, light skin)
- help: lists instead of wide tables (table cells do not wrap)
- help: give topic tables the full width (forced wrap squeezed them)
- test(help): let the markdown table settle before the snapshot
- help: topic browser (F1 opens the topic for what is in front)
- test(app): re-render Settings goldens after the craft-biz-ui bump
- board: splat work board (core op, CLI, MCP, app kanban window)
- media: paintings and plex sources for World Labs generation
- export: resonite and overte via XRCraft, Marble Adventure hub, autostart
- export: unity3d target (files into a Unity project, glTFast, headless verify)
- engines: opt-in version check per tool
- train: fail at the Brush step when Brush trains nothing
- docs: tick the Settings > Data golden
- test(app): Settings > Data snapshot golden with the asset server card
- docs: correct the launcher verification note
- launch: start job-run and serve-run without inheriting the caller's pipes
- serve: local asset server for Resonite/Overte hand-offs (Tier 8a)
- docs: Blender export in plan, parity, INSTALL and AGENTS; Settings key entry in INSTALL; ops list current
- feat(app): Blender button on each Unified Library row
- feat(export): export a splat and its collider to Blender (.blend via background Blender)
- fix(mesh): build the GLB box in glTF's Y-up frame for .ply input too
- test(app): Settings snapshot goldens for the cap editor and the DIY Engines tab
- feat(app): Settings edits the spend cap and tools folder; account check uses worlds account
- fix(core): no silent fallbacks in settings and account check; library uses the shared tools lookup; tests for prompts, sharp, gallery
- feat(worlds,app): add public Marble gallery, credit chip, and live operation polling
- feat(app,docs): add dual-track New Splat wizard, glomap/account UI, and update Tier 7 docs
- ... and 28 more commits (see git log v0.1.0..HEAD)

## Install

Download the per-user `splatcraft-0.2.0-setup.exe` (no admin rights, adds a
Start Menu entry and an uninstaller) or the plain `.exe` files below.
`SHA256SUMS.txt` lists the checksums. The owner's manual is attached as PDF
(print, A5) and EPUB (phone, tablet, e-reader). The exes are unsigned:
Windows SmartScreen may ask, choose "More info" then "Run anyway".

---

_Previous release notes, kept for reference (full history in CHANGELOG.md):_

# splatcraft v0.1.0

First release. Pure-Rust Gaussian splat toolkit on the ArtCraft 3-tier pattern (core, MCP, app).
Windows x64 only for now.

## Single photo through TRELLIS.2 (2026-11-14)

- `trellis` takes one object photo and plans or starts a detached job that runs Microsoft TRELLIS.2-4B. Resolution 512, 1024, or 1536. The output is a textured `.glb`, not a Gaussian splat.
- CLI `trellis` and MCP `splat_trellis`. The toolbox section "Single photo (TRELLIS.2)" has Plan and Start.
- The runner is Python, or `SPLATCRAFT_TRELLIS2` when that file exists. Official install remains Linux with a 24GB NVIDIA GPU. fal.ai stays out.

## Real capture still (2026-11-14)

- Headless `render` drew Marcel Padilla's houseplant capture (CC-BY-4.0, 113,648 splats, SH degree 0) to a 1280x960 PNG. Front view yaw 18, pitch -8, covered_fraction 0.291. The still is `docs/screenshots/plant-front.png`.
- The ply and a second angle stay outside the repo at `D:\Dev\tools\splatcraft\scans\plant\` (`plant.ply`, `plant-quarter.png`). The source `.splat` is the antimatter15 32-byte layout, converted to a degree-0 3DGS PLY. Positions were left in the capture frame.
- This is a published capture rendered locally. No new COLMAP or Brush training run was started.
- With `SPLATCRAFT_TOOLS=D:\Dev\tools\splatcraft`, brush and colmap report up. ffmpeg and bunx are up. ns-train and splat-transform are down.

## Tier 5 mesh, recolor, recipes (2026-11-13)

- `mesh` writes a GLB box collider from the finite positions in a `.ply` or `.spz` file. Marble's downloaded collider is unchanged.
- `recolor` tints near-grey SH DC with `ghibli`, `cyberpunk`, or `ova`, clears higher SH bands on those splats, and writes a `*.texturecraft.json` bridge beside the output.
- `recipe info|convert|collider|recolor` runs the offline democraft demos into a directory.
- CLI: `mesh`, `recolor`, `recipe`. MCP: `splat_mesh`, `splat_recolor`, `splat_recipe`.
- Toolbox section and Commands menu entries call the same bus.

## Tier 4 desktop workstation (2026-11-13)

- Universal 8-menu bar per `CRAFT_MENU_BAR_STANDARD.md`: `File`, `Edit`, `View`,
  `Insert`, `Modify`, `Commands`, `Window`, `Help`. Every menu item calls
  `splatcraft_core::dispatch`; there is no separate UI code path.
- Mandatory 5-dialog Help suite: Command Palette (`Ctrl+K`, fuzzy command filter
  that runs on Enter), Keyboard Shortcuts (`F1`), Project Files and Docs,
  Licenses and Notices, About SplatCraft. Plus a Preferences dialog (`Ctrl+,`).
- Pattern 2 docks: left Toolbox (inspect, convert, synth, edit-pipeline builder
  for crop/prune/transform/reduce_sh with a visible step list, merge, render) and
  right Inspector (density + SH telemetry, engines probe, training jobs incl.
  plan/start/status/log/cancel/list, Marble Worlds ledger/credits/generate/
  status/fetch/list). Panel visibility is managed from `View` and `Window`.
- Quick-button row maps to the same commands; status bar shows the last action.
- `harsh_visuals` / `crisp_light_visuals` with a vector sun/moon theme toggle,
  `Ctrl+wheel` zoom, `Ctrl+O/S/E/K/Z/Y` shortcuts.
- `--smoke` now asserts menu-dispatch parity, the tofu guard, and an end-to-end
  synth -> convert -> inspect -> edit -> merge -> worlds-ledger run.
- New tests: `glyph_allowlist` (fails the build on any non-ASCII glyph outside
  the verified safe set) and `check_string_for_tofu`.

## What is in it

- PLY read/write (SH 0 to 3), SPZ v2/v3 read, SPZ v3 write. SPZ v4 is rejected with a clear error.
- `inspect`, `convert`, `edit` (crop, prune, transform, reduce_sh), `merge`, headless GPU `render`.
- `worlds`: World Labs Marble client with a dry-run-by-default spend guard, JSONL ledger and a
  cumulative credit cap.
- `train`: video, image folder or COLMAP dataset to splat through ffmpeg, COLMAP and Brush, run
  by a detached supervisor with a job ledger, cancel and timeouts.
- MCP stdio server, CLI and an egui desktop app with a live orbit viewport.
- API keys (World Labs) read from an env var or the Windows Credential Manager via the
  `craft-secrets` crate. `splatcraft-cli secret set worlds` stores a key with hidden input,
  `secret status` reports where it comes from. The key is never returned or logged.

## Known limits (read before relying on it)

- No live Marble call has been made; the client is tested against a fake transport only.
- A published real capture has been rendered to PNG (see above). No local video-to-splat
  training run has completed; the pipeline is tested with real processes and planned against
  real Brush 0.3.0 and COLMAP 4.2.1, but not run end to end.
- SH rotation is not implemented; rotating splats with SH degree > 0 is refused.
- Viewport mouse feel and surface colour have not been judged by eye.
- External engines (ffmpeg, COLMAP, Brush) are not bundled. Point `SPLATCRAFT_TOOLS` at them.
- The release is `splatcraft.exe`, `splatcraft-cli.exe`, the portable zip, and the
  `.mcpb` bundle. There is no NSIS setup.exe. The app does not need an installer.
