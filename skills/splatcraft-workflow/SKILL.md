---
name: splatcraft-workflow
description: Use when working with 3D Gaussian splats in SplatCraft - inspect, convert, edit, merge, render, make splats (local or World Labs) and export them.
---

# SplatCraft workflow

A splat is a 3D scene stored as many small coloured blobs (Gaussians) in a `.ply` or `.spz`
file. SplatCraft inspects, edits, renders and makes them. Every function is one tool; every
result is JSON with `success`. When `success` is false, tell the user the `error` text as it is.

## Rules

- Use the file the user has open (see "Open in the window") when they say "this splat".
- Look before you change: `splat_inspect` first, then edit.
- Edits never change the input. They write a new file and refuse to overwrite one unless
  `overwrite` is true. Pick a clear new name beside the input.
- Give full paths. Never invent a path; ask, or find the file with `splat_library`.
- Long work (training, photo to splat) runs as a job. Start it, report the `job_id`, and check
  later with action `status`. Do not wait in a loop.

## Everyday jobs

| The user wants | Call |
|---|---|
| Facts about a file: count, size, SH degree | `splat_inspect` |
| Their files | `splat_library` |
| PLY to SPZ (smaller, lossy) or back | `splat_convert` |
| Crop, remove faint or huge splats, move, scale | `splat_edit` with `steps` |
| Combine files | `splat_merge` |
| A picture | `splat_render` |
| Tint a grey scene | `splat_recolor` |
| A box collider | `splat_mesh` |
| Blender, Unity, Resonite, Overte | `splat_export`; try `plan` true first |

`splat_edit` steps run in order. Coordinates are x right, y down, z front. Usual cleaning:
`[{"op":"prune","min_opacity":0.05,"drop_non_finite":true}]`. Rotating a splat with SH degree
above 0 is refused; add `{"op":"reduce_sh","degree":0}` first and say that this removes
view-dependent colour.

## Two ways to make a splat

1. **On this computer, free:** `splat_train` turns a video, a photo folder (8 or more) or a
   COLMAP dataset into a splat. Run action `plan` first: it checks the engines and shows the
   commands. `splat_sharp` makes a splat from one photo. `splat_trellis` makes a mesh, not a
   splat, from one photo. Missing engines: `splat_engine_status`.
2. **World Labs Marble, costs real money:** `splat_worlds` makes a whole world from text, an
   image or a video.

## World Labs costs money

- `splat_worlds` with action `generate` is a dry run: it shows the request and the credits and
  sends nothing. Always do this first and tell the user the estimate.
- Set `confirm_spend` only after the user has seen the estimate and clearly said to spend it.
  The same holds for `splat_paintings` and `splat_plex` with action `generate`.
- Balance and spend so far: action `account`. Never raise the spending cap on your own.
- `confirm_delete` removes a world for good. Only when the user names that world.

## What this app cannot do

- Select splats by hand, lasso, or remove floaters by itself.
- Fly a camera along a path; `splat_render` makes one still per call.
- Read or set API keys. Send the user to Settings > World Labs or Settings > LLM.
