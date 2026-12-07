# Feature names audit (Craft naming rule, RFC-0029)

User-visible names in SplatCraft (labels, menus, presets, skins, help, README, release
text) use our own descriptive words, not another company's product or feature names, and
not the names of studios or franchises. The rule is storytold/craft-contrib
`standards/naming.md`.

The rule is enforced by a test: `crates/splatcraft-core/tests/it/naming.rs` (runs in
`cargo test` and `cargo xtask ci`). It fails if a name already scrubbed comes back outside
a line marked `legacy-alias` or one of the history files listed below.

## Audit of 2026-12-07

| Before | After | Where |
|---|---|---|
| recolor recipe `ghibli` (a studio name) | `pastoral` | engine, CLI, MCP, app, README, PRD |
| skin "Star Trek LCARS" | "Starship Console" | Settings > Appearance (shared `craft-biz-ui`, commit 3e5b6a3) |
| card frame "LCARS Starfleet Bracket" | "Pill Bracket" | same |
| backdrop "Starfield Warp (LCARS)" | "Starfield Warp" | same |

The skin fix was made once in `craft-biz-ui`, so devcraft and every other craft app that
uses those skins gets it at the next rev bump. Only labels changed: enum variants and saved
settings are the same.

## Old names that still load

- `recolor recipe=ghibli` (CLI, MCP, scripts, saved `*.texturecraft.json` bridges) resolves
  to `pastoral`. It is one `legacy-alias` line in `crates/splat-ops/src/recolor.rs`, covered
  by a test. The recipe list, the app and the MCP schema show only `pastoral`.

## History that is not rewritten

`CHANGELOG_LATEST.md` and `docs/TIERED_PLAN.md` record what shipped under the old name and
keep it. `docs/STORYTOLD_BETA_TODO.md` and this file describe the scrub.

## Names that stay, and why

These are allowed by rule 3 (formats, APIs and integrations that work, factual
compatibility statements):

- **File formats:** PLY, SPZ (Niantic's open format, named in help as its origin), glTF/GLB,
  `.blend` (written by Blender itself), COLMAP sparse models, `transforms.json`.
- **Services and APIs we call:** World Labs Marble (the user's own account and key), Plex
  (the user's own server), Ollama and LM Studio (local model servers).
- **Programs we hand work to, and that work today:** Blender, Unity (through the editor in
  batch mode), Godot (the hub project), Resonite and Overte (through XRCraft), Brush,
  COLMAP, FFmpeg, TRELLIS.2, SHARP. Export menu entries name the target program because the
  export drives that program or writes into its project, not only a file. Entries whose
  path is not live-tested say so in their result (see `docs/gaps.md`).
- **Engine rows** in the DIY Engines tab list executables by their own names, because the
  user installs them by those names.

## Not changed, judged descriptive

- Recolor recipes `cyberpunk` (a genre word) and `ova` (original video animation, a format
  word).
- Skin names "Synthwave Outrun" and "Shocking Pink Club" (genre and colour terms). Same call
  as CelCraft's audit of 2026-12-01. "Outrun" is also a game title; if a reviewer asks, the
  label becomes "Synthwave Sunset" in `craft-biz-ui` (label only).
- World Labs gallery worlds keep their own display names ("Cyberpunk Alley" and so on):
  they are the user's or the service's data, not our feature names.

## Not audited here

- The app name "SplatCraft" against other products. Checked only against the Craft family
  and the fleet so far.
- A trademark register search (USPTO, EUIPO, WIPO) for "Pastoral" and "Starship Console".
  Both are ordinary descriptive words used by many unrelated products; CelCraft uses the
  same two names.
