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
- [x] Recolor recipes for grey splats: `pastoral` (was `ghibli`, renamed 2026-12-07), `cyberpunk`, `ova`.
- [x] Democraft recipes: `recipe info`, `recipe convert`, `recipe collider`, `recipe recolor`.

## Shown after the tiers

On 2026-11-14 the release CLI rendered Marcel Padilla's houseplant capture (CC-BY-4.0, 113,648 splats, SH degree 0) to `docs/screenshots/plant-front.png`. The ply and a second angle are outside the repo at `D:\Dev\tools\splatcraft\scans\plant\`. Brush and COLMAP are present when `SPLATCRAFT_TOOLS` points at `D:\Dev\tools\splatcraft`. A local training run from an orbit photo set has not been started. Viewport eye-check against that still: done 2026-12-07 (`docs/images/app-dark.png`, same camera, yaw 18 pitch -8): same orientation (no mirrored or flipped axis), same leaf and pot colours; the viewport frames tighter because its aspect is taller.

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
- [x] Add `craft-biz-ui` as a git dependency on `sandraschi/craft-biz` (pinned rev). It pulls
      in the `craft-biz` domain crate; its `egui_gantt` sibling path dependency is now an
      optional default feature (`gantt`), which splatcraft turns off, so a fresh clone builds.
- [x] Move devcraft's skin engine (9 skins, card decor styles, backdrops, Daylight Studio) into
      `craft-biz-ui::skins`; devcraft switched in the same change (one copy). New test: every
      skin and decor keeps primary text >= 7:1 and secondary >= 4.5:1 on canvas and cards.
- [x] Clean up the 81 untracked `.bak` files. First dropped (fileops sidecars are expected),
      then removed on 2026-12-04 at the owner's request; none were tracked.

Phase 6b - Settings window (replaces the Preferences dialog, `Ctrl+,`)
- [x] Tabs: General, Appearance, World Labs, LLM (placeholder until Tier 9), DIY Engines, Data.
      `Ctrl+,` now actually opens it (the old shortcut was listed but not handled).
- [x] **World Labs tab:** masked key field with Save / Check account / Remove stored key, stored
      via `craft-secrets`; shows key source (credential store / env var / none); account check
      runs on a worker thread and shows remaining API credits plus spent vs cap; links to
      platform.worldlabs.ai and billing; says web-app credits are separate.
      Partial: the spend cap is shown, not editable (still `SPLATCRAFT_MARBLE_CAP`); editing
      it needs a settings file read by core, moved to Tier 7.
- [x] **DIY Engines tab:** background scan of all engines (found path or missing) with download
      links for ffmpeg, COLMAP and Brush. Partial: no `SPLATCRAFT_TOOLS` folder picker and no
      version numbers yet (same settings-file dependency), moved to Tier 7.
- [x] **Appearance tab:** shared skin card (9 skins, decor, backdrop, intensity, animation),
      View > Skin menu, top-bar light/dark toggle. UI zoom lives in General.
- [x] Worlds panel stops telling the user to open a terminal; it has a Settings > World Labs button.
- [x] Menu-bar tagline used a hardcoded light green that vanished on light skins; it now uses
      the skin's contrast-tested secondary text colour.

### Tier 7 - World Labs core parity: account, generation, history, prompts, gallery (est. 1 day)

Phase 7 carry-over from Tier 6
- [x] Settings file read by core (`settings` op, `<data>/settings.json`): editable `marble_cap` and `tools_dir` (env vars still override).
- [x] Settings window edits both (World Labs > Spend cap; DIY Engines > Tools folder with a
      native folder picker); Data tab shows `settings.json` and its stored values (2026-12-04).
- [x] Engine version numbers (2026-12-06), opt-in: `engine_status versions=true` (CLI
      `engines --versions`, MCP `versions`, DIY Engines > Check versions) runs one hand-checked
      flag per tool in parallel: brush `--version`, colmap `help`, blender `--version`,
      ffmpeg `-version`, bunx `--version`. Others say no flag is checked. The default scan still
      runs nothing. On Goliath: brush-cli 0.3.0, COLMAP 4.2.1, Blender 4.4.0, ffmpeg 8.1.1.

Phase 7a - Account checks (CLI, MCP and app)
- [x] `splatcraft-cli worlds --args '{"action":"account"}'` and MCP `splat_worlds action=account`: one report with key source, key set, live `GET /credits`, local ledger spent vs cap, API reachable, models and per-world cost.
- [x] Status-bar credit chip in the app (refresh on demand and after each confirmed generation).
- [x] 401 / 402 messages checked: bad key vs out of API credits vs web-app credits (`map_status` in `splat-worlds/src/client.rs`).

Phase 7b - Two ways to make a splat
- [x] `File > New Splat...` dialog with two paths: **DIY** (video/photos -> COLMAP or GLOMAP -> Brush, or single photo -> Apple SHARP `.ply`) and **World Labs** (text, image, multi-image, video). Cost and "free, runs locally" shown up front.
- [x] Generate from an already uploaded media asset id (`media_asset_id` in `worlds generate`).
- [x] Live operation progress in the app (background `Poll live (5s)` worker with progress bar and Cancel polling).
- [x] Account-wide world history (`list`) with quick Get/Fetch into `<data>/worlds`, auto-refreshing the Unified Splat Library.

Phase 7c - Prompt library and gallery
- [x] Saved prompt library (`prompts` op: list, save, delete, tag/query filter, creator attribution) in core, CLI and MCP.
- [x] Public gallery browser by tag (curated, stylized, realism, interior, hq, fantasy,
      sci-fi) plus search (`worlds action=gallery` and `gallery_fetch`); Fetch SPZ opens
      directly in the viewport and lands in the Unified Library.

Tier 7 review (2026-12-04). The phases above were built on 2026-12-03 in four local commits
(not pushed until this review). Gates were green, but tests were thin (one per new module)
and three behaviours broke the repo's no-silent-fallback rule. Fixed in `8c55295` and
`9fea81b`:
- `settings.json` that cannot be parsed is now an error from `settings get/set` and is never
  overwritten (it used to fall back to defaults and could be overwritten on the next save).
- `worlds account` reports a failed key-status read (`key_error`) instead of treating it as
  "no key"; with no key it makes no call and says how to set one; `api_reachable` is true when
  World Labs answered (even 401/402), false on a network failure, null when nothing was called.
- The library's DIY scan used only `SPLATCRAFT_TOOLS`; it now uses the same lookup as
  training and the engine probe (env, then `settings.json`, then `./tools`).
- Finalize errors said "Brush" for SHARP jobs too; now "the engine".
- Added tests: settings corruption and limits, prompts update/validation/corruption, SHARP input
  validation and override handling, gallery entries and download guards (no network), library
  with a stored tools folder, account report paths. Snapshot goldens for the new Settings rows.
- Noted, not changed: the gallery calls the unofficial `worlds:by-tag` endpoint with a
  `Referer: marble.worldlabs.ai` header (same as worldlabs-mcp); SHARP weights are under
  Apple's research licence (`apple-amlr`), splatcraft only runs a tool the user installs.

### Tier 8 - World Labs exports, hand-offs, VR and media sources (est. 2 to 3 days)

Every item here talks to another app or server that must be running; each one gets a
"host not running" state with a clear message, and is marked tested only after a real run.

Phase 8a - Exports and hand-offs
- [x] Localhost asset server (2026-12-04): `serve` op (core, CLI `serve`, MCP `splat_serve`,
      Settings > Data card, status-bar tagline). tiny_http on 127.0.0.1:11093, GET/HEAD only,
      data folder only (`url share=true` copies other files into `<data>/share`), no listing,
      no CORS, off until started; detached `serve-run` process with `serve.json` state and a
      `serve.stop` file. Tested: path rules (`..`, encoded slashes, drive letters, NUL, links),
      a live server on an ephemeral port, and a real start/fetch/stop on Goliath. Found on the
      way: a plain detached spawn inherits the caller's stdout pipe, so whoever captured the
      output (an MCP client, a script) never saw end-of-file; the server is now launched via
      `Start-Process`. Replaces worldlabs-mcp's `/handoff` route for local apps.
- [x] Same pipe-inheritance flaw in `train start`'s `job-run` supervisor (pre-existing),
      fixed 2026-12-06: both helpers now start through `launch.rs` (Start-Process, PowerShell
      created with CREATE_BREAKAWAY_FROM_JOB when the host allows, MSVC-correct argument
      quoting). job-run failures now land in the job log. Verified on Goliath with a job folder
      containing a space: `train start` returned in under a second, the supervisor ran its
      stages and recorded the result; then the real Brush (`D:\Dev\tools\splatcraft`) on an empty
      dataset, which failed honestly at the output check. No full training run: Goliath has no
      capture to train on (`scans\plant` holds a finished splat only).
- [x] Brush exits 0 on an empty dataset and writes nothing (it reports load errors only in its
      own window). Fixed 2026-12-06: `check_dataset` before Brush (COLMAP model or Nerfstudio
      transforms.json) and `check_brush_output` right after it (new `require_ply` stage kind).
      Re-run with the real Brush: the job now stops at `check_dataset` with the reason.
- [x] Snapshot golden for Settings > Data with the server card (2026-12-06, Linux render).
- [x] Export to Blender (2026-12-04): `export target=blender` (core, CLI `export`, MCP
      `splat_export`, Library row button). Background Blender imports the .glb collider and
      the splat as PLY points and saves a .blend; no add-on or running Blender needed.
      Not via blender-mcp: worldlabs-mcp posted to `/api/import/splat` and `/api/import/file`
      on port 10700, and blender-mcp has no such routes (10700 is another process), so that
      export never worked. Verified with Blender 4.4 on Goliath: the plant capture and a real
      Marble room (4.32M points, 2.8 s); against Marble's own collider the splat lands with a
      0.16 m median distance (other orientations 0.45 to 0.75 m). Limit: without a
      Gaussian-splat add-on Blender shows the splat as points.
- [x] Found and fixed on the way: `mesh` built its box in the input's frame, so a collider
      from a .ply was upside down in glTF; now always glTF Y-up.
- [x] Export to Unity3D (2026-12-06): `export target=unity3d project=...` copies the splat
      (3DGS PLY) and the .glb collider into `Assets/SplatCraft/<name>/` with `splatcraft.json`;
      `add_gltfast` adds Unity glTFast 6.18.0 to the manifest; `verify` runs Unity headless and
      reads the `.meta` importers plus the log; `open` opens the project. Not via unity3d-mcp:
      worldlabs-mcp posted to `/api/worldlabs/import`, which unity3d-mcp never served. Tested on
      Goliath with Unity 6000.2.14f1 and a fresh project: plant splat (113,648) plus a `mesh`
      collider, glTFast fetched and compiled, collider imported by glTFast's ScriptedImporter, no
      errors, 34 s; repeat run 8 s. Open: Unity has no built-in splat renderer (needs a package such
      as aras-p/UnityGaussianSplatting), and splat/collider alignment in Unity is unverified.
- [x] Found on the way: Blender `open=true` kept the caller's pipe (Blender stays open); it now
      starts through `launch::detached`.
- [x] Export to Overte (2026-12-06), through XRCraft (`xr.rs` MCP stdio client; XRCraft owns the
      Overte and Resonite drivers, splatcraft carries no copy): asset server URL for the .glb,
      bridge install and wait, Model entity, optional panorama Zone. Overte has no splat renderer,
      so the splat itself is not placed. Live on Goliath (Overte 2026.10.1, headless): entity read
      back with our modelURL at the given position, warm (5 s) and cold with autostart (25 s); the
      test removed its entity and bridge registration. Not verified: the model rendering in a
      desktop Interface client.
- [x] Export to Resonite (2026-12-06), through XRCraft: splat as an asset-server URL to paste
      (Resonite imports PLY/SPZ splats itself; ResoniteLink has no file import), collider as
      ResoniteLink mesh-JSON (`gltf` crate, node transforms applied, Z negated and winding
      reversed as resonite-mcp verified live). Unit-tested; **not run live**: needs Resonite
      hosting a world with ResoniteLink enabled (Sandra), same as XRCraft's own pending live test.
- [x] Marble Adventure Godot hub (2026-12-06): `hub action=status|launch` (CLI `hub`, MCP
      `splat_hub`), ensure-before-open with a tracked pid; only MARBLE_ACCESS_MODE,
      SPARK_BASE_URL and WORLDLABS_API_URL pass from `competition/.env`. Live: launched, window
      `Marble Adventure (DEBUG)`, second launch reported it running, close detected.
- [x] DCC autostart (2026-12-06): Overte `autostart` starts a local domain-server and
      assignment-client (live-tested cold start); Resonite `autostart` starts it through Steam
      and stops with what to do next (not run live); Unity `open`, hub `launch`; Blender runs in
      the background and needs none. Found live: `Start-Process` rejects an empty argument list
      (fixed), and visible apps were started hidden (Blender and Unity `open` fixed).

Phase 8b - VR / spatial
- [ ] Place an avatar (avatar-mcp) into a world; spawn an agent avatar.
- [ ] Place a world TV; broadcast spatial audio and spatial notifications.

Phase 8c - Media sources
- [x] Plex (2026-12-06): `plex` op (CLI `plex`, MCP `splat_plex`): status, libraries, browse,
      episodes, item, `clip` (ffmpeg cuts a re-encoded 720p clip of at most 60 s into
      `<data>/plex`; the token goes as an HTTP header, never in output) and `generate` (clip,
      then `worlds generate kind=video`, dry run unless confirm_spend). worldlabs-mcp truncated the
      raw file at 95 MB (broken container) and spent without asking. Token: `secret set plex`.
      Live: Plex on Goliath answers; no token stored yet, so browse/clip are unit-tested only.
- [x] Paintings (2026-12-06): `paintings` op (list by artist, generate with
      'Painting: {title} by {artist}.'), delegating to `worlds generate kind=image`. Live on the
      real collection (92 artists): list and a dry-run generate, nothing spent.
- [x] App panels for Plex and Paintings (2026-12-08): `panels/media.rs` (`View > Media Sources (Plex & Paintings)`), browsing paintings by artist and Plex libraries/items, cutting clips, and dry-run-by-default generation with auto-disarming spend toggles.
- [x] Reviewed worldlabs-mcp `/scenes`, `/scenes/bake`, `/default-agent`, `/narration`,
      `/tts`: all feed its Spark web viewer (placed objects, a default agent GLB, spoken
      notifications). They depend on the viewport question in 8b. `/adb/devices`: dropped (lists
      Android devices, nothing in splatcraft uses one).

### Tier 9 - LLM settings and chat dock (est. 1 to 2 days)

Normative: mcd `standards/rust-artcraft/CRAFT_LLM_PROVIDER_STANDARD.md` and
`CRAFT_SKILLS_AND_CHAT_STANDARD.md`.

Phase 9a - One LLM layer
- [x] Search crates.io first (multi-provider clients such as `genai`, `async-openai`,
      `ollama-rs`) and compare with the ~25 per-repo `llm.rs` copies in the fleet. Pick one
      approach and put it in a shared crate; do not add another copy to splatcraft.
      Settled 2026-12-22: the fleet's shared layer (aicraft `craft-ai-core` and `craft-ai-ui`,
      through `craft-biz-ui`) gained a chat with tool calls on 2026-12-16. splatcraft uses it
      and has no LLM code of its own.

Phase 9b - Settings > LLM tab
- [ ] **Local, with model elicitation** (partial 2026-12-22: the shared panel lists installed
      Ollama and LM Studio models and VRAM; no tools / embed badges, embedding models are not
      filtered out, no pull suggestion): probe Ollama (`/api/tags`, `/api/ps`) and LM Studio
      (`/v1/models`, timeout <= 2 s). List installed models with size, VRAM-loaded, tools and
      embed badges; embedding-only models excluded from chat. Default model starts empty and
      is picked from what is installed. If nothing suitable is installed, say so and suggest
      a model to pull that fits the GPU.
- [x] (2026-12-22; since 2026-12-24 the keys are in the system's credential store, service
      `craft-ai`, through the shared `craft-ai-core`) **Cloud, with API key:** OpenAI, Anthropic, DeepSeek, OpenRouter and a custom
      OpenAI-compatible endpoint; key fields stored via `craft-secrets`, Test button, key
      never shown.
- [x] (2026-12-22, shared panel) Save switches VRAM (evict other Ollama residents, warm the chosen model) and reports it.

Phase 9c - Chat dock
- [x] (2026-12-22) Right-hand dock per the chat standard (bounded width, wrapping, Send on the right).
- [x] (2026-12-22, `skills/splatcraft-workflow`, `splatcraft_core::tools`: the arguments decide
      whether a call reads or changes something; paid calls say so on the card) Preprompt with splatcraft skills; tools are splatcraft's own ops (inspect, edit, render,
      convert, merge, library, worlds read-only actions). Spending actions need an explicit
      confirm dialog; at most 6 tool rounds; errors are shown as errors.
- [x] (2026-12-22) Privacy banner when a cloud provider is selected.
- [ ] World Labs prompt helpers: expand an idea into a Marble prompt, refine with the local LLM
      (`generate_world_prompt`, `refine_with_local_llm` parity).
- [x] MCP: five of the standard's six LLM tools (2026-12-24, owner's decision):
      `splat_llm_status`, `_list_models`, `_select`, `_evict`, `_test`, and
      `splatcraft-cli llm`. `llm_set_key` stays out: no tool here takes a key.
- [ ] Skills over MCP (`resources/list`, `resources/read`, `splat_skill_read`) and
      `splatcraft-cli skills list|show|export` (chat standard section 2.3 and 2.4).

### Tier 10 - First-run onboarding, kanban, extensive help (est. 1 to 2 days)

Phase 10a - First-run onboarding
- [x] Welcome wizard (2026-12-07): opens at start until finished (`onboarding_done` setting),
      Help > Welcome Wizard re-runs it, Skip hides it for the session. Steps: GPU (real wgpu
      adapter), DIY engines (found/missing, opens Settings), World Labs (key set, live credits),
      local LLM runtimes (Ollama / LM Studio with model counts; chat itself waits for Tier 9),
      first splat. Open: the sample is a labelled synthetic splat; shipping the real houseplant
      capture as a release asset needs the owner's yes (no binaries in the repo).
- [x] `docs/ONBOARDING.md` in the standard's section order.

Phase 10b - Kanban
- [x] Work board (2026-12-06): core `board` op (CLI `board`, MCP `splat_board`) builds cards from
      train jobs, World Labs submissions (spend ledger) and the library; Queued and Working follow
      the real state (failures shown blocked with the reason), finished cards move between Capture,
      Ready, Edited and Exported (`<data>/board.json`); `refresh` checks pending World Labs
      operations. App: View > Work Board (craft-biz-ui kanban, colours from the active skin via
      `theme::set_tokens`), open a card in the viewport. Live: plant card listed, moved, and a
      move into Working refused. Open: retry and export buttons on a card (use the Library and
      Export panels for now).

Phase 10c - Extensive help
- [x] Help browser (2026-12-07): eleven topics in `docs/help/`, rendered with egui_commonmark
      0.26 (craft-biz-ui's help has fixed sections, not topics). Snapshot golden checked by eye.
- [x] F1 opens the topic for the open Settings tab or the Work Board; HELP.md indexes the topics
      and a test keeps titles, links and ASCII in step.
- [x] Diagnostics (`diagnostics` op, CLI, MCP, Help > Diagnostics): version, data folder,
      engines, keys set (never values), asset server, log tails; online adds World Labs and
      Ollama / LM Studio. Live: 37 Ollama and 12 LM Studio models found, no key values in output.

### Tier 11 - Installer, Storytold beta, evidence (est. 1 day)

- [x] Per-user NSIS setup.exe in `scripts/release.ps1`, beside the plain exes, launcher
      portable zip, `.mcpb` and `SHA256SUMS.txt`. Installer tested with makensis plus a
      silent install, CLI run and silent uninstall (2026-12-06, a7de516).
- [x] Storytold beta P0 to P2 from [`STORYTOLD_BETA_TODO.md`](STORYTOLD_BETA_TODO.md): NOTICE,
      ATTRIBUTION, licence allowlist, `cargo xtask ci`, CI workflow, `packaging/env.sh`
      (93f8ea1); feature names, parity / gaps docs, shared agent rules, MCP automation
      roots, no script host, keyboard viewport (2026-12-07). Partial: no release workflow
      (releases stay local, see the beta TODO); accessibility not checked with a screen
      reader.
- [x] Real app screenshots in dark and light (`docs/images/`, taken with the new
      `splatcraft --screenshot` mode on Goliath) and the viewport eye-check against
      `plant-front.png` (2026-12-07).
- [ ] The first real local training run (open since Tier 5): needs an orbit capture of a
      real object; none is on Goliath.
