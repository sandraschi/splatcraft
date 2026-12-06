# Exports and VR hand-offs

| Target | What happens | Needs |
|---|---|---|
| Blender | a `.blend` with the splat (as points) and its collider | Blender 4.x |
| Unity | splat and collider copied into `Assets/SplatCraft/<name>/` of your project | a Unity project; glTFast for the collider |
| Resonite | the collider placed in your world; a URL for the splat to paste in | Resonite hosting a world with ResoniteLink on; XRCraft |
| Overte | the collider placed as a model, optional panorama skybox | a local Overte domain; XRCraft |

A `.glb` next to the splat is used as the collider automatically. Every export has a plan
mode that shows what would happen first.

## The local asset server

Resonite and Overte load files from a URL. splatcraft can serve its data folder on
`http://127.0.0.1:11093/files/` (Settings > Data > Start server). It answers only this
computer, is read-only, and is off until you start it. The status bar says when it is on.

## Limits worth knowing

- Overte cannot show Gaussian splats; only the collider and panorama go in.
- Unity has no built-in splat renderer; install a splat package to see the splat.
- Blender shows the splat as points unless a splat add-on is installed.

## Marble Adventure hub

`splatcraft-cli hub launch` starts the Marble Adventure Godot game that walks between your
Marble worlds.
