//! Hand-rolled MCP (2026-07-28) stdio loop. One JSON-RPC message per line.

use std::io::{BufRead, Write};

use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};

/// Newest MCP revision this server speaks.
const PROTOCOL: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported").
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: &Value) -> &'static str {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL)
}

/// tool name -> (core op, description, input schema)
pub fn tools_list() -> Value {
    let mut list = json!([
        {
            "name": "splat_inspect",
            "description": "Summarise a Gaussian splat file (.ply or .spz): count, bounding box, SH degree, opacity and scale stats, non-finite count.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string", "description": "Path to a .ply or .spz file"}},
                "required": ["path"]
            }
        },
        {
            "name": "splat_convert",
            "description": "Convert between .ply and .spz (SPZ v3 output by default, v4 with spz_version 4; v2/v3/v4 input). SPZ is lossy. Refuses to overwrite unless overwrite=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": false},
                    "spz_version": {"type": "integer", "enum": [3, 4], "default": 3}
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "splat_edit",
            "description": "Edit a splat file with an ordered pipeline of steps, written to a new file. Edits run in RDF (x right, y down, z front). Steps: {op:'crop',min:[x,y,z],max:[x,y,z],invert?}, {op:'prune',min_opacity?(0..1),max_scale?,drop_non_finite?}, {op:'transform',translate?:[x,y,z],scale?,rotate?:{axis:[x,y,z],degrees}}, {op:'reduce_sh',degree:0..3}. Rotation of splats with SH degree > 0 is refused (SH rotation not built); reduce_sh to 0 first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": false},
                    "steps": {"type": "array", "minItems": 1, "maxItems": 32, "items": {"type": "object", "properties": {"op": {"type": "string", "enum": ["crop", "prune", "transform", "reduce_sh"]}}, "required": ["op"]}}
                },
                "required": ["input", "output", "steps"]
            }
        },
        {
            "name": "splat_merge",
            "description": "Merge 2 to 64 splat files (.ply or .spz, mixed allowed) into one. If SH degrees differ, all are reduced to the lowest. Output is in the format of the output extension.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": {"type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 64},
                    "output": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "splat_render",
            "description": "Render a still PNG of a splat file on the GPU (auto-framed orbit camera). Background is opaque black. Returns the output path and covered_fraction, not the image. Fails with 'unsupported' when no GPU adapter exists.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string", "description": "Must end in .png"},
                    "width": {"type": "integer", "minimum": 16, "maximum": 4096, "default": 960},
                    "height": {"type": "integer", "minimum": 16, "maximum": 4096, "default": 540},
                    "yaw_deg": {"type": "number", "default": 0},
                    "pitch_deg": {"type": "number", "default": 0},
                    "fov_deg": {"type": "number", "default": 60},
                    "distance_scale": {"type": "number", "default": 1},
                    "gaussian_scale": {"type": "number", "default": 1},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "splat_train",
            "description": "Video, image folder or COLMAP dataset to a splat, as a detached job (ffmpeg frames, COLMAP poses, Brush training, then validated .ply or .spz output). action: plan (dry: resolves tools, checks their --help, shows the exact commands), start (writes a job and launches a supervisor that outlives this call), status (job_id; state running/succeeded/failed/cancelled/lost, per-stage status, log tail), log, cancel, list. Needs brush, and for video or images also colmap (and ffmpeg for video); see splat_engine_status. A real run takes minutes to hours on the GPU. Exactly one of video, images_dir, dataset.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["plan", "start", "status", "log", "cancel", "list"]},
                    "video": {"type": "string", "description": "Path to a video file (mp4, mov, ...)"},
                    "images_dir": {"type": "string", "description": "Folder of photos (at least 8 jpg or png)"},
                    "dataset": {"type": "string", "description": "Existing COLMAP or Nerfstudio dataset folder (skips ffmpeg and COLMAP)"},
                    "output": {"type": "string", "description": "Result path ending in .ply or .spz"},
                    "name": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": false},
                    "target_frames": {"type": "integer", "minimum": 20, "maximum": 1500, "default": 150, "description": "Frames sampled from a video"},
                    "max_resolution": {"type": "integer", "minimum": 320, "maximum": 4096, "default": 1600},
                    "iters": {"type": "integer", "minimum": 100, "maximum": 200000, "default": 10000, "description": "Brush training steps; Brush's own default is 30000"},
                    "max_splats": {"type": "integer", "minimum": 10000, "maximum": 20000000, "default": 2000000},
                    "sh_degree": {"type": "integer", "minimum": 0, "maximum": 3, "default": 3},
                    "quality": {"type": "string", "enum": ["low", "medium", "high", "extreme"], "default": "medium", "description": "COLMAP reconstruction quality"},
                    "sfm": {"type": "string", "enum": ["colmap", "glomap"], "default": "colmap", "description": "SfM solver: colmap (default) or glomap (fast global mapper)"},
                    "job_id": {"type": "string"},
                    "lines": {"type": "integer", "default": 15, "description": "Log lines to return"},
                    "limit": {"type": "integer", "default": 10}
                },
                "required": ["action"]
            }
        },
        {
            "name": "splat_engine_status",
            "description": "Report which external engines (brush, ns-train, colmap, glomap, ffmpeg, splat-transform, bunx, sharp, trellis2, blender) are present: override variable, PATH, then the tools folder. Honest up/down; by default nothing is executed. versions=true also runs each found tool once with a fixed version flag (brush --version, colmap help, blender --version, ffmpeg -version, bunx --version); other engines report that no version flag is checked.",
            "inputSchema": {"type": "object", "properties": {"versions": {"type": "boolean", "default": false}}}
        },
        {
            "name": "splat_synth",
            "description": "Write synthetic random splats to a .ply or .spz file for tests and smoke runs. Not a real scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "count": {"type": "integer", "default": 1000},
                    "sh_degree": {"type": "integer", "minimum": 0, "maximum": 3, "default": 0},
                    "seed": {"type": "integer", "default": 1},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "required": ["path"]
            }
        }
    ]);
    if let Some(tools) = list.as_array_mut() {
        tools.push(json!({
            "name": "splat_worlds",
            "description": "World Labs Marble world generation with a spend guard. Needs a World Labs API key (env WORLDLABS_API_KEY, or stored with `splatcraft-cli secret set worlds`) for everything except action=ledger, dry-run generate, and dry-run delete. action: ledger (spend so far vs cap), credits (live balance, free), generate (DRY RUN unless confirm_spend=true; supports text, image, multi-image, video; a marble-1.1 world costs about 1500 API credits; cumulative cap default 4500 via SPLATCRAFT_MARBLE_CAP), status (operation_id, optional wait), get (world_id metadata and asset availability), fetch (download splats/mesh/pano by operation_id or world_id; dest defaults to <data>/worlds), list, delete (DRY RUN unless confirm_delete=true). API credits are separate from marble.worldlabs.ai web credits.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["ledger", "account", "credits", "generate", "status", "get", "fetch", "list", "delete", "gallery", "gallery_fetch"]},
                    "tag": {"type": "string", "enum": ["curated", "stylized", "realism", "interior", "hq", "fantasy", "sci-fi"], "default": "curated", "description": "Public gallery tag for action=gallery"},
                    "query": {"type": "string", "description": "Optional search filter for action=gallery"},
                    "kind": {"type": "string", "enum": ["text", "image", "multi-image", "video"], "default": "text"},
                    "prompt": {"type": "string"},
                    "url": {"type": "string", "description": "Public https URL of the image or video"},
                    "file": {"type": "string", "description": "Local image or video to upload (100 MB max)"},
                    "media_asset_id": {"type": "string", "description": "Reuse an existing uploaded Marble media_asset_id"},
                    "multi_images": {
                        "type": "array",
                        "description": "For kind=multi-image: 2-16 items with {azimuth: 0..360, url|file}",
                        "items": {
                            "type": "object",
                            "properties": {
                                "azimuth": {"type": "number", "minimum": 0, "maximum": 360},
                                "url": {"type": "string"},
                                "file": {"type": "string"}
                            },
                            "required": ["azimuth"]
                        }
                    },
                    "name": {"type": "string"},
                    "model": {"type": "string", "enum": ["marble-1.1", "marble-1.1-plus"], "default": "marble-1.1"},
                    "is_pano": {"type": "boolean"},
                    "disable_recaption": {"type": "boolean"},
                    "seed": {"type": "integer"},
                    "tags": {"type": "array", "items": {"type": "string"}},
                    "confirm_spend": {"type": "boolean", "default": false},
                    "confirm_delete": {"type": "boolean", "default": false},
                    "max_credits": {"type": "integer", "description": "Lowers the cap for this call; cannot raise it"},
                    "operation_id": {"type": "string"},
                    "world_id": {"type": "string"},
                    "wait": {"type": "boolean", "default": false},
                    "timeout_secs": {"type": "integer", "default": 600, "maximum": 3600},
                    "interval_secs": {"type": "integer", "default": 15},
                    "dest": {"type": "string", "description": "Directory for fetched assets (defaults to <data>/worlds)"},
                    "assets": {"type": "array", "items": {"type": "string", "enum": ["100k", "500k", "full", "mesh", "pano", "thumbnail"]}, "default": ["500k", "mesh"]},
                    "overwrite": {"type": "boolean", "default": false},
                    "page_size": {"type": "integer", "default": 10},
                    "page_token": {"type": "string"}
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "splat_library",
            "description": "List local DIY splats (trained jobs and <SPLATCRAFT_TOOLS>/scans) and fetched World Labs Marble splats (<data>/worlds) in one unified catalog.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["list"], "default": "list"},
                    "source": {"type": "string", "enum": ["all", "diy", "marble", "local"], "default": "all"},
                    "query": {"type": "string", "description": "Case-insensitive substring filter on name or path"},
                    "dirs": {"type": "array", "items": {"type": "string"}, "description": "Optional extra directories to scan"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 100}
                }
            }
        }));
        tools.push(json!({
            "name": "splat_prompts",
            "description": "Manage saved World Labs / splat prompt library (<data>/prompts.json). action: list (optional query/tag), save (name, prompt, optional kind/model/tags/credit_author), delete (id).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["list", "save", "delete"], "default": "list"},
                    "id": {"type": "string"},
                    "name": {"type": "string"},
                    "prompt": {"type": "string"},
                    "kind": {"type": "string", "default": "text"},
                    "model": {"type": "string", "default": "marble-1.1"},
                    "tags": {"type": "array", "items": {"type": "string"}},
                    "credit_author": {"type": "string"},
                    "query": {"type": "string"},
                    "tag": {"type": "string"}
                }
            }
        }));
        tools.push(json!({
            "name": "splat_settings",
            "description": "Read or update persisted splatcraft settings (<data>/settings.json): marble_cap and tools_dir. Environment variables still override stored values. API keys are never stored here.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["get", "set"], "default": "get"},
                    "marble_cap": {"type": ["integer", "null"]},
                    "tools_dir": {"type": ["string", "null"]}
                }
            }
        }));
        tools.push(json!({
            "name": "splat_sharp",
            "description": "One photo to a native 3DGS .ply splat in <1s via Apple ml-sharp (SHARP). action: plan, start, status, log, cancel, list. Free and local (no API credits).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["plan", "start", "status", "log", "cancel", "list"]},
                    "image": {"type": "string", "description": "Input photo (.png, .jpg, .jpeg, .webp, .heic)"},
                    "output": {"type": "string", "description": "Output .ply or .spz (defaults beside image as <stem>.sharp.ply)"},
                    "device": {"type": "string", "enum": ["cuda", "mps", "cpu", "default"], "default": "cuda"},
                    "overwrite": {"type": "boolean", "default": false},
                    "job_id": {"type": "string"},
                    "lines": {"type": "integer"},
                    "limit": {"type": "integer"}
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "splat_mesh",
            "description": "Write a GLB box collider from the finite positions in a .ply or .spz file. This is generated here. It is not Marble's downloaded collider.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string", "description": "Must end in .glb"},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "required": ["input", "output"]
            }
        }));
        tools.push(json!({
            "name": "splat_recolor",
            "description": "Tint near-grey splats (SH DC channel spread at or below grey_delta, default 0.08) with a named recipe and write a texturecraft bridge JSON beside the output. action=list returns the recipes and needs no paths. Recipes: pastoral, cyberpunk, ova. Saturated splats are left unchanged. Higher SH bands on tinted splats are cleared.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["list"]},
                    "input": {"type": "string"},
                    "output": {"type": "string"},
                    "recipe": {"type": "string", "enum": ["pastoral", "cyberpunk", "ova"]},
                    "grey_delta": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.08},
                    "overwrite": {"type": "boolean", "default": false}
                }
            }
        }));
        tools.push(json!({
            "name": "splat_recipe",
            "description": "Run an offline democraft recipe into a directory. name: info (inspect a synthetic scene), convert (ply to spz), collider (GLB box), recolor (pastoral tint of a grey scene plus texturecraft bridge).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string", "enum": ["info", "convert", "collider", "recolor"]},
                    "out": {"type": "string", "description": "Directory to write into"}
                },
                "required": ["name", "out"]
            }
        }));
        tools.push(json!({
            "name": "splat_trellis",
            "description": "One photo of an object to a TRELLIS.2 textured GLB (microsoft/TRELLIS.2-4B). action: plan (dry, prints the command), start (detached job), status, log, cancel, list. resolution is 512, 1024, or 1536. Output is a mesh, not a Gaussian splat. Official install is Linux with a 24GB NVIDIA GPU. The probe finds Python or SPLATCRAFT_TRELLIS2; the model import happens when the job runs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["plan", "start", "status", "log", "cancel", "list"]},
                    "image": {"type": "string", "description": "One .png, .jpg, .jpeg, or .webp of the object"},
                    "output": {"type": "string", "description": "Must end in .glb. Defaults beside the image."},
                    "resolution": {"type": "integer", "enum": [512, 1024, 1536], "default": 512},
                    "seed": {"type": "integer", "default": 42},
                    "overwrite": {"type": "boolean", "default": false},
                    "job_id": {"type": "string"},
                    "lines": {"type": "integer"},
                    "limit": {"type": "integer"}
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "splat_export",
            "description": "Hand a splat and its collider mesh to another app. A .glb next to the splat (Marble's collider) is used automatically unless mesh_auto=false; plan=true shows what would happen without doing it. target=blender: background Blender imports the collider and the splat (as a PLY point cloud, rotated into Blender's Z-up frame) and saves a .blend (output); no add-on or running Blender needed; open=true opens it in Blender. target=unity3d: copies the splat (as 3DGS PLY) and the .glb collider into <project>/Assets/SplatCraft/<name>/ with a splatcraft.json; add_gltfast=true adds Unity glTFast to the project's manifest so the collider imports as a model; verify=true runs Unity headless on the project and checks the import log (refused while the project is open in an editor); open=true opens the project in Unity. Unity has no built-in splat renderer. target=resonite (through XRCraft): starts splatcraft's 127.0.0.1 asset server and returns splat_url to paste into the Resonite world (Resonite imports PLY/SPZ splats itself; ResoniteLink cannot import files), and places the .glb collider via ResoniteLink mesh-JSON (port: ResoniteLink port, default discovered). target=overte (through XRCraft): Overte has no splat renderer; places the .glb as a Model entity loaded from the asset server and, with pano, a Zone skybox; needs a running domain-server and assignment-client. Both: position [x,y,z], name; URLs are 127.0.0.1 so only clients on this computer can load them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {"type": "string", "enum": ["blender", "unity3d", "resonite", "overte"]},
                    "input": {"type": "string", "description": ".ply or .spz splat"},
                    "mesh": {"type": "string", "description": ".glb (or .gltf for blender) collider mesh"},
                    "mesh_auto": {"type": "boolean", "default": true},
                    "output": {"type": "string", "description": "blender: must end in .blend. Defaults beside the splat."},
                    "project": {"type": "string", "description": "unity3d: Unity project folder (or SPLATCRAFT_UNITY_PROJECT)"},
                    "name": {"type": "string", "description": "unity3d: folder under Assets/SplatCraft; resonite/overte: object name"},
                    "add_gltfast": {"type": "boolean", "default": false},
                    "verify": {"type": "boolean", "default": false},
                    "pano": {"type": "string", "description": "overte: panorama image for a Zone skybox"},
                    "position": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "port": {"type": "integer", "description": "resonite: ResoniteLink port; default discovered"},
                    "autostart": {"type": "boolean", "default": false, "description": "overte: start a local domain-server and assignment-client if none answers; resonite: start Resonite through Steam and stop (host a world, enable ResoniteLink, run again)"},
                    "overwrite": {"type": "boolean", "default": false},
                    "open": {"type": "boolean", "default": false},
                    "plan": {"type": "boolean", "default": false}
                },
                "required": ["target"]
            }
        }));
        tools.push(json!({
            "name": "splat_paintings",
            "description": "Local paintings collection (root/<artist>/<title>.jpg, root from root or SPLATCRAFT_PAINTINGS_DIR). action=list (optional artist filter); action=generate path=<artist/file> builds the prompt 'Painting: {title} by {artist}. {prompt}' and calls worlds generate kind=image: a dry run (no credits) unless confirm_spend=true, which only the owner may approve.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "generate"], "default": "list"},
                "root": {"type": "string"}, "artist": {"type": "string"}, "path": {"type": "string"},
                "prompt": {"type": "string"}, "name": {"type": "string"}, "model": {"type": "string"},
                "confirm_spend": {"type": "boolean", "default": false}
            }}
        }));
        tools.push(json!({
            "name": "splat_plex",
            "description": "Plex as a media source (url or PLEX_URL, default http://127.0.0.1:32400; token from PLEX_TOKEN or the credential store, never returned). action=status|libraries|browse (section, page, page_size)|episodes (rating_key)|item (rating_key)|clip (rating_key, start_secs, seconds 1-60: ffmpeg cuts a 720p clip into <data>/plex)|generate (clip, then worlds generate kind=video: a dry run unless confirm_spend=true, which only the owner may approve).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["status", "libraries", "browse", "episodes", "item", "clip", "generate"], "default": "status"},
                "url": {"type": "string"}, "section": {"type": "string"}, "rating_key": {"type": "string"},
                "page": {"type": "integer"}, "page_size": {"type": "integer"},
                "start_secs": {"type": "integer"}, "seconds": {"type": "integer", "default": 20},
                "overwrite": {"type": "boolean"}, "prompt": {"type": "string"}, "model": {"type": "string"},
                "confirm_spend": {"type": "boolean", "default": false}
            }}
        }));
        tools.push(json!({
            "name": "splat_diagnostics",
            "description": "One health report: version, OS, data folder, engines found and missing, which secrets are set (never their values), asset server, recent serve and job log lines. online=true also checks the World Labs account (free) and probes local LLM runtimes (Ollama 11434, LM Studio 1234) for installed models.",
            "inputSchema": {"type": "object", "properties": {"online": {"type": "boolean", "default": false}}}
        }));
        tools.push(json!({
            "name": "splat_board",
            "description": "Splat work board built from local state: DIY train jobs, World Labs submissions (spend ledger) and the library. Columns capture, queued, working, ready, edited, exported. action=get lists cards; action=move card=<id> column=<capture|ready|edited|exported> moves a finished card (queued and working follow the real state); action=refresh asks World Labs for pending operations (free status calls).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["get", "move", "refresh"], "default": "get"},
                "card": {"type": "string"},
                "column": {"type": "string", "enum": ["capture", "ready", "edited", "exported"]}
            }}
        }));
        tools.push(json!({
            "name": "splat_hub",
            "description": "Marble Adventure Godot hub (worldlabs-mcp competition/marble-adventure). action=status: is the hub splatcraft started still running. action=launch: start it in Godot unless it already runs. project: the marble-adventure folder (or SPLATCRAFT_HUB_PROJECT). Only MARBLE_ACCESS_MODE, SPARK_BASE_URL and WORLDLABS_API_URL are passed from the project's ../.env.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["status", "launch"], "default": "status"},
                    "project": {"type": "string"}
                }
            }
        }));
        tools.push(json!({
            "name": "splat_serve",
            "description": "Local asset server for apps that load from URLs (Resonite, Overte). Bound to 127.0.0.1 only (nothing off this machine can reach it), GET/HEAD only, serves files under splatcraft's data folder read-only, no directory listing, no CORS. Off until action=start; action=stop ends it. action=status reports it. action=url gives the http://127.0.0.1:<port>/files/... URL for a file in the data folder; share=true first copies a file from elsewhere into <data>/share.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["status", "start", "stop", "url"], "default": "status"},
                    "port": {"type": "integer", "minimum": 1024, "maximum": 65535, "default": 11093},
                    "path": {"type": "string", "description": "file to get a URL for (action=url)"},
                    "share": {"type": "boolean", "default": false}
                }
            }
        }));
    }
    list
}

fn op_for(tool: &str) -> Option<&'static str> {
    match tool {
        "splat_inspect" => Some("inspect"),
        "splat_convert" => Some("convert"),
        "splat_edit" => Some("edit"),
        "splat_merge" => Some("merge"),
        "splat_render" => Some("render"),
        "splat_worlds" => Some("worlds"),
        "splat_library" => Some("library"),
        "splat_prompts" => Some("prompts"),
        "splat_settings" => Some("settings"),
        "splat_train" => Some("train"),
        "splat_sharp" => Some("sharp"),
        "splat_engine_status" => Some("engine_status"),
        "splat_synth" => Some("synth"),
        "splat_mesh" => Some("mesh"),
        "splat_recolor" => Some("recolor"),
        "splat_recipe" => Some("recipe"),
        "splat_trellis" => Some("trellis"),
        "splat_export" => Some("export"),
        "splat_serve" => Some("serve"),
        "splat_hub" => Some("hub"),
        "splat_board" => Some("board"),
        "splat_diagnostics" => Some("diagnostics"),
        "splat_paintings" => Some("paintings"),
        "splat_plex" => Some("plex"),
        _ => None,
    }
}

pub fn call_tool(name: &str, args: &Value) -> Value {
    let result = match op_for(name) {
        Some(op) => dispatch(op, args).unwrap_or_else(|e| error_json(&e)),
        None => {
            json!({"success": false, "error": format!("unknown tool '{name}'"), "error_type": "invalid"})
        }
    };
    let is_error = result.get("success") == Some(&Value::Bool(false));
    json!({
        "content": [{"type": "text", "text": serde_json::to_string(&result).unwrap_or_default()}],
        "isError": is_error
    })
}

/// Handle one parsed request. `None` means no response (notification).
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let reply = |result: Value| {
        id.clone()
            .map(|i| json!({"jsonrpc": "2.0", "id": i, "result": result}))
    };
    let fail = |code: i64, text: &str| {
        id.clone()
            .map(|i| json!({"jsonrpc": "2.0", "id": i, "error": {"code": code, "message": text}}))
    };
    match method {
        "initialize" => reply(json!({
            "protocolVersion": negotiate_protocol(&params),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "splatcraft", "version": splatcraft_core::VERSION}
        })),
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({"tools": tools_list()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            reply(call_tool(name, &args))
        }
        m if m.starts_with("notifications/") => None,
        "" => fail(-32600, "invalid request"),
        _ => fail(-32601, "method not found"),
    }
}

pub fn run_stdio() {
    eprintln!("splatcraft mcp {} ready on stdio", splatcraft_core::VERSION);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(_) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}),
            ),
        };
        if let Some(r) = resp {
            if writeln!(out, "{r}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(&p("2024-11-05")), "2024-11-05");
        assert_eq!(negotiate_protocol(&p("2025-06-18")), "2025-06-18");
        assert_eq!(negotiate_protocol(&p("1999-01-01")), PROTOCOL);
        assert_eq!(negotiate_protocol(&Value::Null), PROTOCOL);
    }

    #[test]
    fn initialize_and_list() {
        let r = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL);
        let r = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "splat_inspect",
                "splat_convert",
                "splat_edit",
                "splat_merge",
                "splat_render",
                "splat_train",
                "splat_engine_status",
                "splat_synth",
                "splat_worlds",
                "splat_library",
                "splat_prompts",
                "splat_settings",
                "splat_sharp",
                "splat_mesh",
                "splat_recolor",
                "splat_recipe",
                "splat_trellis",
                "splat_export",
                "splat_paintings",
                "splat_plex",
                "splat_diagnostics",
                "splat_board",
                "splat_hub",
                "splat_serve"
            ]
        );
    }

    #[test]
    fn notification_gets_no_reply() {
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    }

    #[test]
    fn unknown_method_and_tool() {
        let r = handle(&json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        let r =
            handle(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"zzz"}}))
                .unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn tool_call_end_to_end() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.spz").to_string_lossy().into_owned();
        let r = call_tool("splat_synth", &json!({"path": p, "count": 50}));
        assert_eq!(r["isError"], false);
        let r = call_tool("splat_inspect", &json!({"path": p}));
        assert_eq!(r["isError"], false);
        let text = r["content"][0]["text"].as_str().unwrap();
        let v: Value = serde_json::from_str(text).unwrap();
        assert_eq!(v["splats"]["count"], 50);
        let r = call_tool("splat_inspect", &json!({"path": "does/not/exist.ply"}));
        assert_eq!(r["isError"], true);
        let out = d.path().join("e.ply").to_string_lossy().into_owned();
        let r = call_tool(
            "splat_edit",
            &json!({"input": p, "output": out, "steps": [{"op": "prune", "min_opacity": 0.5}]}),
        );
        assert_eq!(r["isError"], false);
    }
}
