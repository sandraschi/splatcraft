# Formats

- **PLY**: the standard training output, full precision, large. splatcraft writes it in the
  3DGS convention (right, down, front).
- **SPZ**: Niantic's compressed format, about 10 times smaller. Lossy by design (8-bit
  colour, fixed-point positions). Versions 2, 3 and 4 are read; version 3 is
  written by default and version 4 (zstd) with spz_version 4. SH degree 4
  is not supported and says so.
- **GLB**: the collider mesh that comes with Marble worlds, or that `mesh` builds. Y up.

`convert` turns one splat format into the other. It writes atomically and does not
overwrite an existing file unless you allow it.
