# SplatCraft gaps (2026-12-07)

What a user coming from a browser-based splat editor or a commercial capture app would miss,
and what in SplatCraft is thinner than its menu suggests. Each line was checked against the
code on the date above. Status words: **missing** (not there), **partial** (works in a narrow
way), **untested** (code path exists, never run end to end on real data), **external** (works
only with a separately installed program).

## Loading and formats

| Area | Status | Detail |
|---|---|---|
| PLY | done | Binary little-endian 3DGS PLY, SH degree 0 to 3, read and write. ASCII and big-endian PLY return `unsupported`. |
| SPZ | partial | Versions 2 and 3 read, version 3 written. v1 and v4 (zstd) return `unsupported` unless splat-transform is installed. |
| `.splat`, `.ksplat`, `.sog`, splat GLB | external | Converted through PlayCanvas `splat-transform` (or `bunx`), not by our own codec. |
| Compressed PLY (quantised chunks) | missing | Not recognised; falls through to the PLY reader's property check. |
| Very large scenes | partial | The viewport uses the adapter's real limits. No level of detail or streaming: a scene that does not fit in GPU memory fails to load. |

## Viewing

| Area | Status | Detail |
|---|---|---|
| Orbit camera | partial | Orbit, zoom, reset. No pan, no fly mode, no focus-on-point. |
| Keyboard camera | partial | See `docs/target-app-parity.md` section 4; arrow keys, +/- and Home since 2026-12-07. |
| Camera paths | missing | No keyframed camera, no flythrough video. `render` makes one still per call (yaw, pitch, distance). |
| Viewport vs headless render | done | Eye-checked 2026-12-07 with the same camera: same orientation and colours (`docs/images/app-dark.png` vs `docs/screenshots/plant-front.png`). Not a pixel comparison. |
| Measurement, grid, axes overlay | missing | |

## Editing

| Area | Status | Detail |
|---|---|---|
| Crop | partial | Axis-aligned box by numbers (`edit` step `crop`). No interactive box gizmo, no sphere or plane crop. |
| Selection | missing | No click, brush, lasso or box selection in the viewport. Every edit applies to the whole scene or a numeric box. |
| Delete selected / floaters | partial | `prune` by minimum opacity and by box only. No floater detection. |
| Transform | partial | Translate, uniform scale, rotate about an axis. Rotating a scene with SH degree > 0 returns `unsupported` (SH rotation not implemented). |
| Colour | partial | `recolor` tints near-grey splats with a recipe. No hue, saturation, brightness or exposure controls on arbitrary splats. |
| Opacity | partial | Prune by threshold only. No opacity scale. |
| SH bands | done | `reduce_sh` to a lower degree. |
| Merge | done | 2 to 64 files, mixed formats and SH degrees. |
| Undo | partial | Undo and redo restore the window's path fields and last result. They do not undo a file that an op already wrote; outputs refuse to overwrite unless asked. |

## Making splats

| Area | Status | Detail |
|---|---|---|
| DIY training (video, images, COLMAP dataset to splat) | untested | Planner, supervisor, dataset and output checks are tested with fake tools. No real capture has been trained on Goliath yet (Tier 11). Needs FFmpeg, COLMAP and Brush. |
| World Labs Marble generate | done, costs money | Dry run unless `confirm_spend`; cumulative cap; ledger. Needs the owner's key. |
| Single photo to object (TRELLIS.2) or splat (SHARP) | external | Needs the separately installed model runners. |

## Export

| Area | Status | Detail |
|---|---|---|
| Blender | done | Verified against a real Marble collider (0.16 m median alignment). |
| Unity | partial | Copy, glTFast install and batch import verified with Unity 6000.2. Splat rendering inside Unity needs a splat renderer package the user chooses; not verified. |
| Resonite | untested | Needs a hosted world with ResoniteLink enabled. |
| Overte | partial | Collider model spawned and read back on a headless domain. Overte has no splat renderer; the splat itself is not shown there. Rendering in Interface not eye-checked. |
| Plex clip to world | untested | Needs a Plex token. |

## Interface and polish

| Area | Status | Detail |
|---|---|---|
| Translations | missing | English only; no translation system yet (Craft rule 16). |
| Screen reader names on the viewport | partial | The viewport reports a role and label since 2026-12-07; panels use egui's built-in widget names. Not checked with a screen reader. |
| Real app screenshots | done | `docs/images/app-dark.png`, `app-light.png` (`splatcraft --screenshot`). |
| LLM chat | missing | Settings has the LLM tab; the chat layer waits on the owner's choice (Tier 9). |
