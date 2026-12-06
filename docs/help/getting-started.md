# Getting started

splatcraft makes, edits, views and hands over Gaussian splats: 3D scenes made of
millions of small coloured blobs instead of triangles. It reads and writes `.ply` and
`.spz` files.

## First steps

1. **Open a splat.** File > Open (Ctrl+O), or drop a `.ply` / `.spz` path into the path
   field and press Load. Drag to orbit, scroll to zoom, double-click to reset the camera.
   Ctrl + mouse wheel zooms the whole window.
2. **Check your engines.** Settings (Ctrl+,) > DIY Engines shows which free tools splatcraft
   found (ffmpeg, COLMAP, Brush ...). Check versions runs each found tool once.
3. **Pick a way to make splats.** See *Two ways to make splats*.
4. **Keep track.** View > Work Board shows training jobs, World Labs generations and your
   library in one board.

## Where things are kept

Everything splatcraft writes goes into its data folder (`SPLATCRAFT_DATA`, shown in
Settings > Data): fetched worlds, training jobs, the spend ledger, the board, clips.

## Command line and agents

Every function in the window also exists as `splatcraft-cli <command>` and as an MCP tool
(`splatcraft-cli mcp`), so an agent can drive splatcraft the same way you do.
