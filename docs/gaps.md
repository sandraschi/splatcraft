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
| SPZ | partial | Versions 2, 3 and 4 read; version 3 written by default, version 4 (zstd) via spz_version 4. SH degree 4 returns `unsupported`. v1 goes through splat-transform. |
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
| LLM chat | partial | Dock (Ctrl+J) and Settings > LLM since 2026-12-22, from the shared craft-biz-ui. Replies are not streamed and show as plain text. No World Labs prompt helper, no LLM tools or skills over MCP, transcripts only on Windows. Cloud keys sit in `~/.craft/ai_config.json` as plain text (fleet standard). |

## Meshes for making real objects (added 2026-12-08)

Found while planning object reversing in ReverseCraft ("reverse this figurine", "reverse this
broken table leg": photos to a mesh to a 3D printer or a CNC machine). Background:
mcp-central-docs `projects/REVERSECRAFT_BUILD_PLAN_2026-12-08.md`, sections 9 and 11.6. Checked
by reading the README and searching the source on the date above, not by running each command.
To be filled later; no particular model is needed for this work.

| Area | Status | Detail |
|---|---|---|
| Surface mesh from a trained splat | missing | `mesh` writes a box collider from the splat's positions: a bounding box, not a surface. A splat trained from turntable photos has seen every side, but nothing turns it into a surface. This is the main gap. |
| Printable output (STL, 3MF) | missing | Mesh output is GLB only. No STL or 3MF export, and no GLB to STL conversion. |
| Watertight check and repair | missing | Nothing checks that a mesh is closed and manifold (no holes, no flipped faces) before it goes to a slicer. |
| Real-world scale | missing | Nothing sets or records absolute size. A mesh from photos has no millimetres unless a ruler or marker in the shot is used to scale it, or the person types one known dimension. |
| Measured versus generated meshes | missing | `trellis` makes a textured GLB from one photo, so the sides the photo did not show are invented by the model. Good for a look-alike, wrong for a part that has to fit. Nothing in the output or its metadata says which kind a mesh is. |
| World Labs collider mesh | partial | `fetch` downloads Marble's collider. It is coarse, made for collision, and comes from a generated scene, not an object scan. Not a route to a printable part. |
| Profile of a turned part | missing | No way to get the outline curve of a rotational object (a table leg, a knob) from a silhouette photo as DXF or SVG. Possibly out of scope for SplatCraft; listed so the decision is made on purpose. |
