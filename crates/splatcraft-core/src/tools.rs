//! The tool table: one description of every splatcraft function for agents.
//!
//! The MCP server (`splatcraft-cli mcp`) and the app's chat dock both read it,
//! so a tool means the same thing in both. [`call`] goes through [`dispatch`].
//!
//! [`reads_only`] and [`confirm_note`] serve the chat: a call that only reads
//! runs without asking, every other call waits for "Allow once", and the card
//! says when a call spends World Labs credits or cannot be undone.

use serde_json::{json, Value};

use crate::{dispatch, error_json};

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
            "name": "splat_llm_status",
            "description": "The LLM that splatcraft's chat and the other craft apps use: provider, model, whether it answers, models loaded in Ollama, GPU memory, and where each cloud key comes from (never the key). Keys are entered by the owner in Settings > LLM; no tool takes one.",
            "inputSchema": {"type": "object", "properties": {}}
        }));
        tools.push(json!({
            "name": "splat_llm_list_models",
            "description": "Models a provider offers right now. Default: the selected provider.",
            "inputSchema": {"type": "object", "properties": {
                "provider": {"type": "string", "enum": craft_ai_core::PROVIDER_IDS}
            }}
        }));
        tools.push(json!({
            "name": "splat_llm_select",
            "description": "Choose provider and model for all craft apps on this computer. The model must be one splat_llm_list_models shows. For Ollama this unloads every other model from the GPU, also one another program is using, and loads the chosen one.",
            "inputSchema": {"type": "object", "properties": {
                "provider": {"type": "string", "enum": craft_ai_core::PROVIDER_IDS},
                "model": {"type": "string"}
            }, "required": ["provider", "model"]}
        }));
        tools.push(json!({
            "name": "splat_llm_evict",
            "description": "Unload Ollama models from the GPU, also ones another program is using. keep: a model to leave loaded (it is loaded if it was not).",
            "inputSchema": {"type": "object", "properties": {"keep": {"type": "string"}}}
        }));
        tools.push(json!({
            "name": "splat_llm_test",
            "description": "Send one short prompt to the selected model and return its reply and the time taken. A cloud provider may charge a small amount for it.",
            "inputSchema": {"type": "object", "properties": {
                "prompt": {"type": "string", "description": "at most 500 bytes; default asks for OK"}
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
    if let Some(tools) = list.as_array_mut() {
        for t in tools {
            if t["name"].as_str().is_some_and(always_reads) {
                t["annotations"] = json!({"readOnlyHint": true});
            }
        }
    }
    list
}

/// The LLM tools are one op; the tool name carries the action.
fn llm_action(tool: &str) -> Option<&'static str> {
    match tool {
        "splat_llm_status" => Some("status"),
        "splat_llm_list_models" => Some("list_models"),
        "splat_llm_select" => Some("select"),
        "splat_llm_evict" => Some("evict"),
        "splat_llm_test" => Some("test"),
        _ => None,
    }
}

/// Tool name to core op.
fn op_for(tool: &str) -> Option<&'static str> {
    if llm_action(tool).is_some() {
        return Some("llm");
    }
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

/// Runs one tool. The reply is the op's JSON, or `{success:false, error, ...}`.
pub fn call(name: &str, args: &Value) -> Value {
    if let Some(action) = llm_action(name) {
        let mut args = args.as_object().cloned().unwrap_or_default();
        args.insert("action".to_string(), json!(action));
        return dispatch("llm", &Value::Object(args)).unwrap_or_else(|e| error_json(&e));
    }
    match op_for(name) {
        Some(op) => dispatch(op, args).unwrap_or_else(|e| error_json(&e)),
        None => {
            json!({"success": false, "error": format!("unknown tool '{name}'"), "error_type": "invalid"})
        }
    }
}

/// Tools that only read, whatever the arguments.
fn always_reads(name: &str) -> bool {
    matches!(
        name,
        "splat_inspect"
            | "splat_library"
            | "splat_engine_status"
            | "splat_diagnostics"
            | "splat_llm_status"
            | "splat_llm_list_models"
    )
}

/// True unless the flag is absent, null or false: a malformed value such as
/// `"yes"` counts as set, so it is never treated as harmless.
fn set(args: &Value, key: &str) -> bool {
    !matches!(args.get(key), None | Some(Value::Null | Value::Bool(false)))
}

/// Does this call only read (or only plan)? Unknown tools and actions: no.
/// An omitted action counts as the op's own default.
pub fn reads_only(name: &str, args: &Value) -> bool {
    if always_reads(name) {
        return true;
    }
    let action = match args.get("action") {
        None | Some(Value::Null) => "",
        Some(v) => v.as_str().unwrap_or("?"),
    };
    match name {
        "splat_worlds" => match action {
            "ledger" | "account" | "credits" | "status" | "get" | "list" | "gallery" => true,
            "generate" => !set(args, "confirm_spend"),
            "delete" => !set(args, "confirm_delete"),
            _ => false,
        },
        "splat_paintings" => match action {
            "" | "list" => true,
            "generate" => !set(args, "confirm_spend"),
            _ => false,
        },
        // `generate` cuts a clip to disk even as a dry run.
        "splat_plex" => matches!(
            action,
            "" | "status" | "libraries" | "browse" | "episodes" | "item"
        ),
        "splat_train" | "splat_sharp" | "splat_trellis" => {
            matches!(action, "plan" | "status" | "log" | "list")
        }
        "splat_prompts" => matches!(action, "" | "list"),
        "splat_settings" | "splat_board" => matches!(action, "" | "get"),
        "splat_hub" => matches!(action, "" | "status"),
        "splat_serve" => match action {
            "" | "status" => true,
            "url" => !set(args, "share"),
            _ => false,
        },
        "splat_recolor" => action == "list",
        "splat_export" => args.get("plan") == Some(&Value::Bool(true)),
        _ => false,
    }
}

/// Warning for the chat's confirm card. `None`: nothing beyond "changes data".
pub fn confirm_note(name: &str, args: &Value) -> Option<String> {
    let makes_worlds = matches!(name, "splat_worlds" | "splat_paintings" | "splat_plex");
    if makes_worlds && set(args, "confirm_spend") {
        return Some(
            "SPENDS REAL MONEY: starts a paid World Labs generation \
             (a marble-1.1 world is about 1500 API credits)."
                .to_string(),
        );
    }
    if name == "splat_worlds" && set(args, "confirm_delete") {
        return Some("Deletes this World Labs world for good. It cannot be undone.".to_string());
    }
    if name == "splat_settings" && args.get("marble_cap").is_some() {
        return Some("Changes the World Labs spending cap.".to_string());
    }
    if set(args, "overwrite") {
        return Some("Replaces an existing file.".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn spending_deleting_and_writing_calls_are_never_read_only() {
        for (tool, args) in [
            (
                "splat_worlds",
                json!({"action": "generate", "confirm_spend": true}),
            ),
            (
                "splat_worlds",
                json!({"action": "generate", "confirm_spend": "yes"}),
            ),
            (
                "splat_worlds",
                json!({"action": "delete", "confirm_delete": true}),
            ),
            ("splat_worlds", json!({"action": "fetch"})),
            ("splat_worlds", json!({})),
            ("splat_worlds", json!({"action": 7})),
            (
                "splat_paintings",
                json!({"action": "generate", "confirm_spend": true}),
            ),
            ("splat_plex", json!({"action": "generate"})),
            ("splat_train", json!({"action": "start"})),
            (
                "splat_settings",
                json!({"action": "set", "marble_cap": 99999}),
            ),
            ("splat_serve", json!({"action": "url", "share": true})),
            ("splat_export", json!({"target": "blender"})),
            ("splat_export", json!({"target": "blender", "plan": "true"})),
            ("splat_edit", json!({})),
            ("splat_llm_select", json!({"action": "status"})),
            ("splat_llm_test", json!({})),
            ("splat_unknown", json!({"action": "list"})),
        ] {
            assert!(!reads_only(tool, &args), "{tool} {args}");
        }
    }

    #[test]
    fn reading_and_planning_calls_run_without_asking() {
        for (tool, args) in [
            ("splat_inspect", json!({"path": "a.ply"})),
            ("splat_worlds", json!({"action": "account"})),
            (
                "splat_worlds",
                json!({"action": "generate", "prompt": "a cave"}),
            ),
            (
                "splat_worlds",
                json!({"action": "delete", "confirm_delete": false}),
            ),
            ("splat_train", json!({"action": "plan"})),
            ("splat_board", json!({})),
            ("splat_export", json!({"target": "blender", "plan": true})),
        ] {
            assert!(reads_only(tool, &args), "{tool} {args}");
        }
    }

    #[test]
    fn the_card_says_when_a_call_costs_money() {
        for tool in ["splat_worlds", "splat_paintings", "splat_plex"] {
            let note = confirm_note(tool, &json!({"action": "generate", "confirm_spend": true}));
            assert!(note.unwrap().contains("REAL MONEY"), "{tool}");
        }
        assert!(confirm_note("splat_render", &json!({"output": "a.png"})).is_none());
    }

    #[test]
    fn every_listed_tool_has_an_op_and_hints_match() {
        for t in tools_list().as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            assert!(op_for(name).is_some(), "{name}");
            assert_eq!(
                t["annotations"]["readOnlyHint"] == true,
                reads_only(name, &json!({"action": "?"})),
                "{name}"
            );
        }
    }
}
