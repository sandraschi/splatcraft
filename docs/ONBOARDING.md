# Onboarding - splatcraft

The app walks you through the same steps on first start (Help > Welcome Wizard re-runs it).

## What this is for

splatcraft makes, edits, views and hands over Gaussian splats. Viewing, editing, converting
and exporting work out of the box. Making new splats needs either the free DIY engines or a
World Labs account; both are optional.

## Cost and accounts (money / CC)

- **DIY engines**: free (ffmpeg, COLMAP, Brush; optional GLOMAP and Apple SHARP).
- **World Labs Marble**: paid. Needs a World Labs account with **API credits** bought on
  platform.worldlabs.ai (a credit card is needed there). Web-app credits do not work for the
  API. A world costs about 1500 credits. splatcraft never spends without your confirmation
  and stops at its spend cap (default 4500 credits).
- **Plex** (optional media source): your own Plex server and its token; no cost.
- **LLM chat**: not built yet. Local models (Ollama, LM Studio) will be free; cloud providers
  bill you directly.

## Prerequisites outside this repo

- A GPU with Vulkan, DirectX 12 or Metal and a current driver.
- For DIY: ffmpeg, COLMAP and Brush downloaded into one tools folder, or on PATH.
- For exports: Blender 4.x, Unity (with your project), Godot 4 for the Marble Adventure hub,
  XRCraft for Resonite and Overte.

## First-timer setup steps

1. Start splatcraft. The welcome wizard opens.
2. **DIY engines**: Settings > DIY Engines > Tools folder > Browse, pick the folder with the
   tools, Save folder, Scan again. Check versions confirms each tool runs.
3. **World Labs** (optional): on platform.worldlabs.ai create an API key and buy API credits.
   In splatcraft: Settings > World Labs, paste the key into the masked field, Save, then
   Check account. The key goes to the operating system's credential store and is never shown
   again.
4. **Plex** (optional): run `splatcraft-cli secret set plex` and paste your Plex token.
5. Open a splat (File > Open) or make the synthetic sample in the wizard's last step.

## Pitfalls (read before you click Publish)

- Generation in World Labs is a dry run until you confirm the spend; read the shown cost.
- Web-app credits on marble.worldlabs.ai are not API credits.
- The local asset server (for Resonite and Overte) serves only this computer; friends in
  your VR world cannot load files from it.
- Generated or animated video makes poor DIY input; film a real object slowly.

## Sanity check

- Help > Diagnostics: engines found, keys set (never shown), asset server state.
  Online checks adds the World Labs account and local LLM runtimes.
- `splatcraft-cli diagnostics --online` prints the same report.

## Declared doubles (if any)

- worldlabs-mcp and splatmaker-mcp cover overlapping ground; splatcraft absorbs their
  functions and they stay untouched.
