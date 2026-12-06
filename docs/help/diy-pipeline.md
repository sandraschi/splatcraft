# DIY pipeline

Video or photos go through three free tools:

1. **ffmpeg** pulls frames out of a video.
2. **COLMAP** (or the faster **GLOMAP**) works out where each camera stood.
3. **Brush** trains the splat on your GPU.

A COLMAP or Nerfstudio dataset you already have skips the first two steps. **SHARP** (Apple
ml-sharp, optional) makes a rough splat from a single photo in about a second.

## Installing the tools

Put the tools in one folder and choose it in Settings > DIY Engines > Tools folder, or put
them on PATH. Each tool can also be pointed at directly with `SPLATCRAFT_<TOOL>` (for
example `SPLATCRAFT_BRUSH`).

## Running a job

Training jobs run in their own process, so you can close splatcraft while one runs. Plan
first: the plan shows the exact commands without running anything. A job appears on the
Work Board under Queued, then Training, then Ready.

## Good footage

- Walk slowly around a real, still object; keep it in frame and in focus.
- Overlap a lot between frames; avoid reflective, transparent or plain white surfaces.
- Generated or animated clips make poor input: COLMAP finds no consistent cameras.

If a job fails, the board card shows why; the full log is in the job's folder.
