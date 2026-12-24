# Asset attribution

Every non-code asset in this repository is listed here with its author, source and licence.
`cargo xtask assets` (part of `cargo xtask ci`) fails if an asset file is missing from this
table.

**Policy:** splatcraft contains no proprietary vendor iconography, images, templates, themes,
sounds, fonts or other assets. Rust crate licences are checked by `cargo xtask deny` against
`deny.toml` (the Storytold SPDX allowlist).

| Asset | Author | Source | Licence | Notes |
|---|---|---|---|---|
| `docs/screenshots/plant-front.png` | Marcel Padilla (capture); render by splatcraft | headless render by splatcraft, 2026-11-14, of Marcel Padilla's houseplant capture (`github.com/marcelpadilla/splats`, `plant.splat`) | CC-BY-4.0 (the capture) | evidence image, not shipped in installers. Corrected 2026-12-07: an earlier row said the capture was the owner's own |
| `docs/images/app-dark.png` | Marcel Padilla (capture); window by splatcraft | splatcraft `--screenshot` of its own window with Marcel Padilla's houseplant capture (`github.com/marcelpadilla/splats`, `plant.splat`) loaded, 2026-12-07 | CC-BY-4.0 (the capture) | evidence image, not shipped in installers |
| `docs/images/app-light.png` | Marcel Padilla (capture); window by splatcraft | as above, light skin | CC-BY-4.0 (the capture) | evidence image, not shipped in installers |
| `docs/brochure/splatcraft-brochure.pdf` | splatcraft contributors | compiled with BookCraft from the brochure HTML in the same folder, 2026-11-09 | MIT OR Apache-2.0 | not shipped in installers |
| `crates/splatcraft-app/tests/snapshots/chat_dock_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/help_exports_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test (egui_kittest, Mesa lavapipe) | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_appearance_dark.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_appearance_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_data_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_engines_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_worldlabs_dark.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/settings_worldlabs_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |
| `crates/splatcraft-app/tests/snapshots/wizard_engines_light.png` | splatcraft contributors | rendered by splatcraft's own snapshot test | MIT OR Apache-2.0 | test golden |

## Third-party programs splatcraft can call (not bundled)

splatcraft starts these only when the user has installed them; none is shipped:
ffmpeg, COLMAP, GLOMAP, Brush, Apple ml-sharp, TRELLIS.2, Blender, Unity, Godot, Overte,
Resonite (through XRCraft). Their licences apply to those programs, not to splatcraft.

## Release documentation assets

- `docs/booklet/cover_preview.png` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.2.0.designcraft` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.2.0.epub` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.2.0.pdf` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.3.0.designcraft` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.3.0.epub` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.3.0.pdf` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.4.0.designcraft` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.4.0.epub` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
- `docs/booklet/splatcraft-manual-v0.4.0.pdf` -- Owner's manual generated from this repository's own Markdown docs and screenshots with Storytold DesignCraft (`designcraft-cli`) by Sandra Schipal (`MIT OR Apache-2.0`).
