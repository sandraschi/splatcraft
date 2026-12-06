# Editing

Edits are steps applied in order and written to a new file; the original stays untouched.

| Step | What it does |
|---|---|
| crop | keep (or with invert, drop) the splats inside a box |
| prune | drop faint or tiny splats (opacity and scale thresholds) |
| transform | move, rotate and scale the whole splat |
| reduce_sh | lower the spherical-harmonics degree (smaller files, flatter colour) |
| merge | combine several splats into one |

Rotating a splat that still has spherical harmonics above degree 0 is refused: the colour
would come out wrong. Run reduce_sh to degree 0 first.

**Collider and recolor**: `mesh` builds a simple box collider from a splat (for games and VR);
`recolor` applies a colour recipe.

Undo (Ctrl+Z) restores the previous paths and result in the window.
