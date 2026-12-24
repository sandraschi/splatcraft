//! splatcraft CLI and MCP stdio server. stdout carries only JSON; logs go to stderr.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

mod mcp;

use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};

#[derive(Parser)]
#[command(
    name = "splatcraft-cli",
    version,
    about = "Gaussian splat toolkit (PLY, SPZ)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the MCP server over stdio. Both roots are required (Craft rule 18):
    /// user paths are read only inside either root and written only inside
    /// the write root.
    Mcp {
        /// Folder the agent may read from.
        #[arg(long, value_name = "DIR")]
        automation_read_root: std::path::PathBuf,
        /// Folder the agent may write to (also readable).
        #[arg(long, value_name = "DIR")]
        automation_write_root: std::path::PathBuf,
    },
    /// Version, ops and supported formats.
    Status,
    /// Probe external engines. Nothing runs unless --versions is given.
    Engines {
        /// Also run each found tool once with a fixed version flag.
        #[arg(long)]
        versions: bool,
    },
    /// Summarise a .ply or .spz file.
    Inspect {
        #[arg(long)]
        path: String,
    },
    /// Convert between .ply and .spz.
    Convert {
        #[arg(long)]
        input: String,
        #[arg(long)]
        output: String,
        #[arg(long)]
        overwrite: bool,
        /// SPZ output version (3 default, 4 for the zstd container).
        #[arg(long, default_value_t = 3)]
        spz_version: u8,
    },
    /// Edit with a JSON step list, e.g. '[{"op":"crop","min":[-1,-1,-1],"max":[1,1,1]}]'.
    Edit {
        #[arg(long)]
        input: String,
        #[arg(long)]
        output: String,
        /// JSON array of steps (see the splat_edit tool description).
        #[arg(long)]
        steps: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Render a PNG still on the GPU.
    Render {
        #[arg(long)]
        input: String,
        #[arg(long)]
        output: String,
        #[arg(long, default_value_t = 960)]
        width: u32,
        #[arg(long, default_value_t = 540)]
        height: u32,
        #[arg(long, default_value_t = 0.0)]
        yaw_deg: f64,
        #[arg(long, default_value_t = 0.0)]
        pitch_deg: f64,
        #[arg(long)]
        overwrite: bool,
    },
    /// Merge several splat files into one.
    Merge {
        #[arg(long, num_args = 2.., required = true)]
        inputs: Vec<String>,
        #[arg(long)]
        output: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Marble world generation. Takes the splat_worlds arguments as JSON
    /// (inline or @file.json), e.g. '{"action":"ledger"}'. Generation is a
    /// dry run unless it contains "confirm_spend":true.
    Worlds {
        #[arg(long)]
        args: String,
    },
    /// Unified local library of DIY splats and fetched Marble worlds.
    /// Takes optional JSON args (inline or @file.json), e.g. '{"source":"all"}'.
    Library {
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Saved prompt library (`list`, `save`, `delete`).
    Prompts {
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Persisted settings (`get`, `set` for marble_cap and tools_dir).
    Settings {
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// One photo to a native 3DGS .ply splat via Apple ml-sharp (SHARP).
    Sharp {
        #[arg(long)]
        args: String,
    },
    /// Video, images or dataset to splat as a detached job. Takes the
    /// splat_train arguments as JSON (inline or @file.json), e.g.
    /// '{"action":"plan","video":"clip.mp4","output":"out.spz"}'.
    Train {
        #[arg(long)]
        args: String,
    },
    /// One photo to a TRELLIS.2 textured GLB. Takes JSON args (inline or
    /// @file.json), e.g. '{"action":"plan","image":"object.png"}'.
    /// The result is a mesh, not a splat.
    Trellis {
        #[arg(long)]
        args: String,
    },
    /// Export a splat and its collider mesh to another app. Built target: blender
    /// (writes a .blend via background Blender). unity3d, resonite, overte: not built yet.
    Export {
        #[arg(long, default_value = "blender")]
        target: String,
        /// .ply or .spz splat.
        #[arg(long)]
        input: Option<String>,
        /// .glb or .gltf collider. Default: a .glb next to the splat.
        #[arg(long)]
        mesh: Option<String>,
        /// Do not pick up a .glb next to the splat.
        #[arg(long)]
        no_mesh_auto: bool,
        /// Must end in .blend. Default: beside the splat.
        #[arg(long)]
        output: Option<String>,
        #[arg(long)]
        overwrite: bool,
        /// Open the result in Blender afterwards.
        #[arg(long)]
        open: bool,
        /// Show what would run, run nothing.
        #[arg(long)]
        plan: bool,
        /// unity3d: the Unity project folder (or SPLATCRAFT_UNITY_PROJECT).
        #[arg(long)]
        project: Option<String>,
        /// unity3d: folder name under Assets/SplatCraft (default: the splat's name).
        #[arg(long)]
        name: Option<String>,
        /// unity3d: add Unity glTFast to Packages/manifest.json if missing.
        #[arg(long)]
        add_gltfast: bool,
        /// unity3d: run Unity headless on the project and check the import log.
        #[arg(long)]
        verify: bool,
        /// overte: panorama image for a Zone skybox.
        #[arg(long)]
        pano: Option<String>,
        /// resonite / overte: where to place it, as x,y,z (default 0,0,0).
        #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
        position: Option<Vec<f64>>,
        /// resonite: ResoniteLink port (default: discover the session).
        #[arg(long)]
        link_port: Option<u16>,
        /// overte: start a local domain if none answers; resonite: start Resonite via Steam.
        #[arg(long)]
        autostart: bool,
    },
    /// Manage stored secrets (API keys). Typed by the owner; never exposed over MCP.
    Secret {
        #[command(subcommand)]
        action: SecretCmd,
    },
    /// Local asset server: 127.0.0.1 only, read-only, serves the data folder.
    /// Actions: status, start, stop, url (with --path, optional --share).
    Serve {
        #[arg(default_value = "status")]
        action: String,
        #[arg(long)]
        port: Option<u16>,
        /// File to get a URL for (action url).
        #[arg(long)]
        path: Option<String>,
        /// Copy a file from outside the data folder into <data>/share first.
        #[arg(long)]
        share: bool,
    },
    /// Paintings collection: list, or generate a world from one (dry run unless confirm_spend).
    /// JSON (inline or @file.json), e.g. '{"action":"list","root":"E:/Paintings"}'
    Paintings {
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Plex media source: status, libraries, browse, episodes, item, clip, generate.
    /// JSON (inline or @file.json), e.g. '{"action":"browse","section":"1"}'
    Plex {
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// One report: version, data folder, engines, keys set (never values), asset server,
    /// recent logs. --online also checks World Labs and local LLM runtimes.
    Diagnostics {
        #[arg(long)]
        online: bool,
    },
    /// The LLM shared by all craft apps. Keys are entered in the app: Settings > LLM.
    Llm {
        #[command(subcommand)]
        action: LlmCmd,
    },
    /// The splat work board: get, move (card, column) or refresh (World Labs status).
    Board {
        #[arg(default_value = "get")]
        action: String,
        #[arg(long)]
        card: Option<String>,
        #[arg(long)]
        column: Option<String>,
    },
    /// Marble Adventure Godot hub: status or launch (ensure-before-open).
    Hub {
        #[arg(default_value = "status")]
        action: String,
        /// The marble-adventure Godot folder (or SPLATCRAFT_HUB_PROJECT).
        #[arg(long)]
        project: Option<String>,
    },
    /// Internal: run one queued job to the end (spawned by `train start`).
    #[command(name = "job-run", hide = true)]
    JobRun {
        #[arg(long)]
        dir: String,
    },
    /// Internal: the asset server process (spawned by `serve start`).
    #[command(name = "serve-run", hide = true)]
    ServeRun {
        #[arg(long, default_value_t = splatcraft_core::serve::DEFAULT_PORT)]
        port: u16,
    },
    /// Write a GLB box collider from the finite positions in a splat file.
    Mesh {
        #[arg(long)]
        input: String,
        /// Must end in .glb.
        #[arg(long)]
        output: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Tint near-grey splats with a named recipe and write a texturecraft bridge file.
    Recolor {
        #[arg(long)]
        input: String,
        #[arg(long)]
        output: String,
        /// pastoral, cyberpunk, or ova.
        #[arg(long)]
        recipe: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Offline democraft recipe: info, convert, collider, or recolor.
    Recipe {
        /// info, convert, collider, or recolor.
        name: String,
        /// Directory the recipe writes into.
        #[arg(long)]
        out: String,
    },
    /// Write synthetic random splats (for tests and smoke runs).
    Synth {
        #[arg(long)]
        path: String,
        #[arg(long, default_value_t = 1000)]
        count: u64,
        #[arg(long, default_value_t = 0)]
        sh_degree: u64,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long)]
        overwrite: bool,
    },
}

#[derive(Subcommand)]
enum LlmCmd {
    /// Provider, model, reachability, loaded models, where each key comes from.
    Status,
    /// Models a provider offers right now (default: the selected provider).
    List { provider: Option<String> },
    /// Choose provider and model for all craft apps. Ollama: unloads other models.
    Use { provider: String, model: String },
    /// Unload Ollama models from the GPU.
    Evict {
        /// A model to leave loaded.
        #[arg(long)]
        keep: Option<String>,
    },
    /// Send one short prompt to the selected model.
    Test {
        #[arg(long)]
        prompt: Option<String>,
    },
}

#[derive(Subcommand)]
enum SecretCmd {
    /// Show which secrets are set and where they come from. Never prints a value.
    Status,
    /// Store a secret in the OS credential store (Windows Credential Manager).
    /// Prompts with hidden input unless --stdin is given.
    Set {
        /// Secret name, e.g. worlds.
        name: String,
        /// Read the value from one line of stdin instead of prompting.
        #[arg(long)]
        stdin: bool,
    },
    /// Remove a stored secret.
    Delete { name: String },
}

fn read_secret_value(from_stdin: bool) -> Result<String, String> {
    if from_stdin {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| format!("cannot read stdin: {e}"))?;
        Ok(line)
    } else {
        rpassword::prompt_password("Value (hidden, press Enter when done): ")
            .map_err(|e| format!("cannot read the value: {e}"))
    }
}

fn print_result(r: splatcraft_core::error::Result<Value>) -> i32 {
    match r {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            0
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&error_json(&e)).unwrap_or_default()
            );
            1
        }
    }
}

fn run_secret(action: SecretCmd) -> i32 {
    use splatcraft_core::secrets;
    match action {
        SecretCmd::Status => print_result(secrets::status()),
        SecretCmd::Delete { name } => print_result(secrets::delete(&name)),
        SecretCmd::Set { name, stdin } => match read_secret_value(stdin) {
            Ok(value) => print_result(secrets::set(&name, &value)),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": e, "error_type": "io"})
                );
                1
            }
        },
    }
}

/// `--steps` is inline JSON, or `@path` to read JSON from a file (avoids shell
/// quoting problems, notably PowerShell stripping inner double quotes).
fn read_steps(arg: &str) -> Result<Value, String> {
    let text = match arg.strip_prefix('@') {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?
        }
        None => arg.to_string(),
    };
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

fn run(op: &str, args: Value) -> i32 {
    match dispatch(op, &args) {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            0
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&error_json(&e)).unwrap_or_default()
            );
            1
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.cmd {
        Cmd::Mcp {
            automation_read_root,
            automation_write_root,
        } => {
            if let Err(e) = splatcraft_core::paths::set_automation_roots(
                &automation_read_root,
                &automation_write_root,
            ) {
                eprintln!("splatcraft-cli mcp: {e}");
                2
            } else {
                mcp::run_stdio();
                0
            }
        }
        Cmd::Status => run("status", json!({})),
        Cmd::Engines { versions } => run("engine_status", json!({"versions": versions})),
        Cmd::Inspect { path } => run("inspect", json!({"path": path})),
        Cmd::Convert {
            input,
            output,
            overwrite,
            spz_version,
        } => run(
            "convert",
            json!({"input": input, "output": output, "overwrite": overwrite, "spz_version": spz_version}),
        ),
        Cmd::Edit {
            input,
            output,
            steps,
            overwrite,
        } => match read_steps(&steps) {
            Ok(steps) => run(
                "edit",
                json!({"input": input, "output": output, "steps": steps, "overwrite": overwrite}),
            ),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--steps is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Render {
            input,
            output,
            width,
            height,
            yaw_deg,
            pitch_deg,
            overwrite,
        } => run(
            "render",
            json!({"input": input, "output": output, "width": width, "height": height,
                   "yaw_deg": yaw_deg, "pitch_deg": pitch_deg, "overwrite": overwrite}),
        ),
        Cmd::Merge {
            inputs,
            output,
            overwrite,
        } => run(
            "merge",
            json!({"inputs": inputs, "output": output, "overwrite": overwrite}),
        ),
        Cmd::Worlds { args } => match read_steps(&args) {
            Ok(v) => run("worlds", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Library { args } => match read_steps(&args) {
            Ok(v) => run("library", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Prompts { args } => match read_steps(&args) {
            Ok(v) => run("prompts", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Settings { args } => match read_steps(&args) {
            Ok(v) => run("settings", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Sharp { args } => match read_steps(&args) {
            Ok(v) => run("sharp", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Export {
            target,
            input,
            mesh,
            no_mesh_auto,
            output,
            overwrite,
            open,
            plan,
            project,
            name,
            add_gltfast,
            verify,
            pano,
            position,
            link_port,
            autostart,
        } => run(
            "export",
            json!({"target": target, "input": input, "mesh": mesh,
                   "mesh_auto": !no_mesh_auto, "output": output,
                   "overwrite": overwrite, "open": open, "plan": plan,
                   "project": project, "name": name,
                   "add_gltfast": add_gltfast, "verify": verify,
                   "pano": pano, "position": position, "port": link_port,
                   "autostart": autostart}),
        ),
        Cmd::Trellis { args } => match read_steps(&args) {
            Ok(v) => run("trellis", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Train { args } => match read_steps(&args) {
            Ok(v) => run("train", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Mesh {
            input,
            output,
            overwrite,
        } => run(
            "mesh",
            json!({"input": input, "output": output, "overwrite": overwrite}),
        ),
        Cmd::Recolor {
            input,
            output,
            recipe,
            overwrite,
        } => run(
            "recolor",
            json!({"input": input, "output": output, "recipe": recipe, "overwrite": overwrite}),
        ),
        Cmd::Recipe { name, out } => run("recipe", json!({"name": name, "out": out})),
        Cmd::Secret { action } => run_secret(action),
        Cmd::JobRun { dir } => match splatcraft_core::train::run_supervisor(&dir) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("[splatcraft] job-run failed: {e}");
                1
            }
        },
        Cmd::Serve {
            action,
            port,
            path,
            share,
        } => run(
            "serve",
            json!({"action": action, "port": port, "path": path, "share": share}),
        ),
        Cmd::Paintings { args } => match read_steps(&args) {
            Ok(v) => run("paintings", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Plex { args } => match read_steps(&args) {
            Ok(v) => run("plex", v),
            Err(e) => {
                println!(
                    "{}",
                    json!({"success": false, "error": format!("--args is not valid JSON ({e}); use @file.json to avoid shell quoting"), "error_type": "invalid"})
                );
                1
            }
        },
        Cmd::Diagnostics { online } => run("diagnostics", json!({"online": online})),
        Cmd::Llm { action } => run(
            "llm",
            match action {
                LlmCmd::Status => json!({"action": "status"}),
                LlmCmd::List { provider } => json!({"action": "list_models", "provider": provider}),
                LlmCmd::Use { provider, model } => {
                    json!({"action": "select", "provider": provider, "model": model})
                }
                LlmCmd::Evict { keep } => json!({"action": "evict", "keep": keep}),
                LlmCmd::Test { prompt } => json!({"action": "test", "prompt": prompt}),
            },
        ),
        Cmd::Board {
            action,
            card,
            column,
        } => run(
            "board",
            json!({"action": action, "card": card, "column": column}),
        ),
        Cmd::Hub { action, project } => run("hub", json!({"action": action, "project": project})),
        Cmd::ServeRun { port } => match splatcraft_core::serve::run_server(port) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("[splatcraft] serve-run failed: {e}");
                1
            }
        },
        Cmd::Synth {
            path,
            count,
            sh_degree,
            seed,
            overwrite,
        } => run(
            "synth",
            json!({"path": path, "count": count, "sh_degree": sh_degree, "seed": seed, "overwrite": overwrite}),
        ),
    };
    std::process::exit(code);
}
