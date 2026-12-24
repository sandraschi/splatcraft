# Changelog

## 0.4.0 - 2026-12-24

Changes since v0.3.0 (commit subjects, newest first):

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

## 0.3.0 - 2026-12-12

Changes since v0.2.0 (commit subjects, newest first):

- fix(deny): ignore RUSTSEC-2026-0344 for the splats dev-dep tree
- docs(spz): v4 read/write instead of v4-rejected
- feat(spz): wire v4 through convert, CLI, MCP and worlds
- feat(spz): native v4 (zstd) codec in splat-formats

## Unreleased

- feat(spz): read and write SPZ v4 (zstd container) with the pure-Rust ruzstd
  crate; v3 stays the default write version (`convert` takes spz_version 3|4,
  CLI `--spz-version`). SH degree 4 and exotic coordinate systems return a
  clear unsupported error instead of misreading. Verified against the
  nianticlabs/spz C++ reference and its sample scenes, plus the `splats`
  0.1.1 crate in both directions.

## 0.2.0 - 2026-12-08

Changes since v0.1.0 (commit subjects, newest first):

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

