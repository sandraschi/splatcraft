# SplatCraft - Tiered Execution Plan

**Parent Standard:** [`RUST_ARTCRAFT_STANDARD.md`](../../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)  
**Menu Bar Standard:** [`CRAFT_MENU_BAR_STANDARD.md`](../../mcp-central-docs/standards/rust-artcraft/CRAFT_MENU_BAR_STANDARD.md)  
**Architecture Model:** Fleet scorecard is 4 tiers. This repo adds Tier 5.  
**Status:** Active. Tiers 1 to 5 are closed. Tiers 6 to 11 added 2026-12-02 after a reassessment (not started). A local training run is still open. Tiers 1 to 5 were about an hour of agent work each; tiers 6 to 11 carry their own estimates.  
**World Labs parity matrix:** [`WORLDLABS_PARITY.md`](WORLDLABS_PARITY.md)  

---

## Architecture Flow

```
Tier 1: Core Engine ──> Tier 2: MCP / CLI ──> Tier 3: Desktop UI ──> Tier 4: Menu Bar, Help & Packaging ──> Tier 5: Mesh, Recolor, Recipes
(splatcraft-core)      (splatcraft-mcp)      (splatcraft-app)      (plain exes + portable zip)             (collider, texturecraft, democraft)
```

---

## Tier Specifications

### Tier 1 - Core Splat Codecs & Ops (`splat-formats`, `splat-ops`, `splatcraft-core`)
- [x] L1 `dispatch(op, args)` universal 3DGS execution bus.
- [x] Binary PLY reader/writer (3DGS layout, SH degree 0-3).
- [x] SPZ v2/v3 compressed format support.
- [x] Geometric operations: crop bounding box, prune opacity, affine transforms, merge.
- [x] Headless GPU PNG rendering via `LiveScene` (`wgpu-3dgs-viewer`).
- [x] Training job supervisor (ffmpeg, COLMAP, Brush flag discovery).
- [x] `#![forbid(unsafe_code)]` and zero-panic clippy lints.

### Tier 2 - Headless Driver & FastMCP (`splatcraft-mcp`)
- [x] Unified CLI `splatcraft-cli` with `--json` output.
- [x] FastMCP stdio server communicating over JSON-RPC 2.0.
- [x] Marble client integration with fake-transport test harnesses and spend guards.
- [x] Headless `--smoke` verification without window initialization.

### Tier 3 - Desktop Workstation UI (`splatcraft-app`)
- [x] Immediate-mode `egui` 0.37 / `wgpu` workstation.
- [x] Interactive 3D Gaussian Splatting orbit viewport.
- [x] Splat density and spherical harmonics telemetry inspectors.

### Tier 4 - Craft Menu Bar Standard, Help Suite & Hardened Verification
- [x] Universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `switch_on_hover`.
- [x] Mandatory 5-dialog Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Project Files & Docs...`, `Licenses & Notices...`, `About SplatCraft`).
- [x] Fleet UI/UX Pattern 2 adherence: viewport-centric navigation, top button row mapped to View toggles, panel visibility managed via `View` / `Window`.
- [x] Tofu Guard verification (100% font glyph coverage, zero tofu placeholder boxes).
- [x] Headless `--smoke` parity validation (menu parity, tofu guard, synth/convert/inspect/edit/merge/worlds ledger).
- [x] Standalone release packaging: plain exes, launcher portable zip, `.mcpb`, `SHA256SUMS` (`scripts/release.ps1`).
- [x] No NSIS setup.exe. The release is the two exes plus the portable zip. The app does not need an installer.
  - **Superseded 2026-12-02:** craft releases ship a small per-user NSIS setup.exe by default (fleet decision 2026-12-01, good for first-time users). Added beside the plain exes and launcher zip in Tier 11.

### Tier 5 - Local collision mesh, texturecraft recolor, and democraft recipes
- [x] Collision mesh generated from the splat in this repo (`mesh`, GLB box). Marble's downloaded collider stays a fetch asset.
- [x] Texturecraft bridge so grey splats can be recolored (`recolor` writes `*.texturecraft.json`).
- [x] Recolor recipes for grey splats: `ghibli`, `cyberpunk`, `ova`.
- [x] Democraft recipes: `recipe info`, `recipe convert`, `recipe collider`, `recipe recolor`.

## Shown after the tiers

On 2026-11-14 the release CLI rendered Marcel Padilla's houseplant capture (CC-BY-4.0, 113,648 splats, SH degree 0) to `docs/screenshots/plant-front.png`. The ply and a second angle are outside the repo at `D:\Dev\tools\splatcraft\scans\plant\`. Brush and COLMAP are present when `SPLATCRAFT_TOOLS` points at `D:\Dev\tools\splatcraft`. A local training run from an orbit photo set has not been started. Viewport eye-check against that still is still open.

---

## Tiers 6 to 11 (planned 2026-12-02, not started)

Reassessment after the repo sat idle from 2026-11-27. Goal: splatcraft becomes a full craft
workstation with **two ways to make splats**, DIY (local capture -> ffmpeg/COLMAP -> Brush,
free) and **World Labs Marble** (cloud, paid API credits), with the whole of worldlabs-mcp
reconstituted inside it (see [`WORLDLABS_PARITY.md`](WORLDLABS_PARITY.md)), plus devcraft-style
skins, settings with key entry, first-run onboarding, a kanban, an in-app help browser and an
LLM section with chat.

```
Tier 6: Foundations, Settings, Skins ──> Tier 7: World Labs core parity ──> Tier 8: World Labs exports & VR
                    │                                                           
                    └──> Tier 9: LLM settings & chat ──> Tier 10: Onboarding, Kanban, Help ──> Tier 11: Installer & beta
```

Estimates assume AI-assisted work on Goliath. Every tier ends with fmt, clippy `-D warnings`,
tests and `--smoke` green, and the parity matrix updated.

### Ground rules for these tiers

- **No sibling path dependencies.** Shared crates come in as git dependencies on the
  sandraschi repo (pinned `rev`), so a fresh clone still builds (Storytold beta requirement).
- **No third copy.** Code that already exists in another craft repo is moved into a shared
  crate and used from there, not copied again. Before writing anything generic (LLM client,
  kanban, skins), search crates.io first and prefer an existing crate.
- **High contrast.** No light grey on white in light mode; every skin is checked for text
  contrast. Ctrl+mouse-wheel zoom stays.
- **Keys never shown.** Key fields write to the OS credential store through `craft-secrets`
  (env vars still override). The UI shows only "set / not set / from env" and the source.
- **Spending stays guarded.** Anything that costs World Labs credits keeps the dry-run default,
  the cumulative cap and an explicit confirm, in app, CLI, MCP and chat tool calls alike.

### Tier 6 - Foundations, Settings window, Skins (est. 1 day)

Phase 6a - Shared code
- [ ] Add `craft-biz-ui` as a git dependency on `sandraschi/craft-biz` (pinned rev). Check
      what it pulls in transitively (`craft-biz` domain crate) and that layering stays clean.
- [ ] Move devcraft's skin engine (`devcraft-app/src/skins.rs`: 9 skins, card decor styles,
      backdrops, Daylight Studio light mode at >= 7:1 contrast) into `craft-biz-ui` as a
      `skins` module; switch devcraft to it in the same change so there is one copy.
- [ ] Clean up the 81 untracked `.bak` files in the working tree (none are tracked).

Phase 6b - Settings window (replaces the Preferences dialog, `Ctrl+,`)
- [ ] Tabs: General, Appearance, World Labs, LLM (filled in Tier 9), DIY Engines, Data.
- [ ] **World Labs tab:** API key field (masked input, Save, Test, Clear) stored via
      `craft-secrets`; shows key source (credential store / env var / none), live balance and
      spent-vs-cap after Test; spend cap setting; link to platform.worldlabs.ai/billing; note
      that web-app credits are separate.
- [ ] **DIY Engines tab:** `SPLATCRAFT_TOOLS` folder picker; detected ffmpeg / COLMAP / Brush /
      ns-train with versions; download links for missing ones.
- [ ] **Appearance tab:** skin picker with live preview, decor, backdrop, light/dark, UI zoom.
- [ ] Worlds panel stops telling the user to open a terminal; it links to Settings > World Labs.

### Tier 7 - World Labs core parity: account, generation, history, prompts, gallery (est. 1 day)

Phase 7a - Account checks (CLI, MCP and app)
- [ ] `splatcraft-cli worlds account`: one report with key source, key valid (live call),
      remaining API credits (`GET /credits`), local ledger spent vs cap, API reachable,
      models and per-world cost. `--json` for scripts.
- [ ] MCP: `splat_worlds action=account` returning the same report.
- [ ] Status-bar credit chip in the app (refresh on demand and after each generation).
- [ ] 401 / 402 messages checked: bad key vs out of API credits vs web-app credits.

Phase 7b - Two ways to make a splat
- [ ] `File > New Splat...` dialog with two paths: **DIY** (video, photo folder or COLMAP
      dataset -> train) and **World Labs** (text, image, multi-image, video). Cost and
      "free, runs locally" shown up front.
- [ ] Generate from an already uploaded media asset id (`generate_world_from_media_asset`).
- [ ] Live operation progress in the app (poll with progress bar, cancel waiting).
- [ ] Account-wide world history with pagination (`list`), merged with the local library.

Phase 7c - Prompt library and gallery
- [ ] Saved prompt library (list, save, delete, reuse) in app, CLI and MCP.
- [ ] Public gallery browser by tag (curated, stylized, realism, interior, hq, fantasy,
      sci-fi) plus search; open a gallery world in the viewport. Credit the original creator
      when a prompt is reused.

### Tier 8 - World Labs exports, hand-offs, VR and media sources (est. 2 to 3 days)

Every item here talks to another app or server that must be running; each one gets a
"host not running" state with a clear message, and is marked tested only after a real run.

Phase 8a - Exports and hand-offs
- [ ] Localhost asset server (serves fetched spz / glb / pano to Resonite and Overte; bound to
      127.0.0.1). Replaces worldlabs-mcp's `/handoff` and `/local-assets` routes.
- [ ] Export to Blender (spz + glb, then blender-mcp), Unity3D, Resonite, Overte.
- [ ] Launch the Marble Adventure Godot hub.
- [ ] DCC autostart: start the target app or its MCP bridge if it is not running.

Phase 8b - VR / spatial
- [ ] Place an avatar (avatar-mcp) into a world; spawn an agent avatar.
- [ ] Place a world TV; broadcast spatial audio and spatial notifications.

Phase 8c - Media sources
- [ ] Plex: browse libraries, pick a video, upload it and generate a world.
- [ ] Paintings collection: pick a painting and generate a world.
- [ ] Narration / TTS events and ADB device listing (low priority).
- [ ] Read `/scenes`, `/scenes/bake` and `/default-agent` in worldlabs-mcp and plan or drop them.

### Tier 9 - LLM settings and chat dock (est. 1 to 2 days)

Normative: mcd `standards/rust-artcraft/CRAFT_LLM_PROVIDER_STANDARD.md` and
`CRAFT_SKILLS_AND_CHAT_STANDARD.md`.

Phase 9a - One LLM layer
- [ ] Search crates.io first (multi-provider clients such as `genai`, `async-openai`,
      `ollama-rs`) and compare with the ~25 per-repo `llm.rs` copies in the fleet. Pick one
      approach and put it in a shared crate; do not add another copy to splatcraft.

Phase 9b - Settings > LLM tab
- [ ] **Local, with model elicitation:** probe Ollama (`/api/tags`, `/api/ps`) and LM Studio
      (`/v1/models`, timeout <= 2 s). List installed models with size, VRAM-loaded, tools and
      embed badges; embedding-only models excluded from chat. Default model starts empty and
      is picked from what is installed. If nothing suitable is installed, say so and suggest
      a model to pull that fits the GPU.
- [ ] **Cloud, with API key:** OpenAI, Anthropic, DeepSeek, OpenRouter and a custom
      OpenAI-compatible endpoint; key fields stored via `craft-secrets`, Test button, key
      never shown.
- [ ] Save switches VRAM (evict other Ollama residents, warm the chosen model) and reports it.

Phase 9c - Chat dock
- [ ] Right-hand dock per the chat standard (bounded width, wrapping, Send on the right).
- [ ] Preprompt with splatcraft skills; tools are splatcraft's own ops (inspect, edit, render,
      convert, merge, library, worlds read-only actions). Spending actions need an explicit
      confirm dialog; at most 6 tool rounds; errors are shown as errors.
- [ ] Privacy banner when a cloud provider is selected.
- [ ] World Labs prompt helpers: expand an idea into a Marble prompt, refine with the local LLM
      (`generate_world_prompt`, `refine_with_local_llm` parity).
- [ ] MCP: the standard's six LLM tools.

### Tier 10 - First-run onboarding, kanban, extensive help (est. 1 to 2 days)

Phase 10a - First-run onboarding
- [ ] Welcome screen and wizard on first launch (re-runnable from Help): GPU check; DIY
      engines detection with download links and tools-folder picker; optional World Labs key
      with live credit check; LLM provider choice (local or cloud); open the sample
      houseplant splat. Skipping is allowed; it returns until finished.
- [ ] `docs/ONBOARDING.md` per mcd `ONBOARDING_STANDARD.md` (World Labs account and API
      credits, DIY engines, optional LLM).

Phase 10b - Kanban
- [ ] Board of splat work using `craft-biz-ui`'s kanban: columns Capture -> Queued ->
      Training / Generating -> Ready -> Edited -> Exported. Cards come from DIY train jobs and
      World Labs operations; card actions open, retry, fetch, export. Persisted per data dir.

Phase 10c - Extensive help
- [ ] In-app help browser (`craft-biz-ui` help) with topics: getting started, the two ways to
      make splats, DIY pipeline, World Labs credits and costs, editing ops, formats, exports
      and VR hand-offs, LLM and chat, troubleshooting, keyboard shortcuts.
- [ ] F1 opens the topic for the focused panel; HELP.md kept in sync with the topics.
- [ ] Diagnostics page (engine status, World Labs reachability, LLM reachability, log view).

### Tier 11 - Installer, Storytold beta, evidence (est. 1 day)

- [ ] Per-user NSIS setup.exe in `scripts/release.ps1`, beside the plain exes, launcher
      portable zip, `.mcpb` and `SHA256SUMS.txt`.
- [ ] Storytold beta P0 to P2 from [`STORYTOLD_BETA_TODO.md`](STORYTOLD_BETA_TODO.md): NOTICE,
      ATTRIBUTION, licence allowlist, `cargo xtask ci`, CI and release workflows,
      `packaging/env.sh`, feature names, parity / gaps docs, accessibility.
- [ ] Real app screenshots in dark and light, viewport eye-check against `plant-front.png`
      (open since Tier 3), and the first real local training run (open since Tier 5).
