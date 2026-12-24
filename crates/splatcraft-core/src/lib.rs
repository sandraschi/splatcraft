//! splatcraft L1. One entry point, [`dispatch`], used by the CLI, the MCP
//! server and the desktop app. Errors surface as `{success:false,error,error_type}`
//! via [`error_json`].
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]
#![deny(unsafe_code)]

pub mod board;
pub mod diagnostics;
pub mod edit;
pub mod engines;
pub mod error;
pub mod export;
pub mod export_unity;
pub mod export_xr;
pub mod hub;
pub(crate) mod launch;
pub mod library;
pub mod llm;
pub mod media;
pub mod ops;
pub mod paths;
pub mod prompts;
pub mod render;
pub mod secrets;
pub mod serve;
pub mod settings;
pub mod sharp;
pub mod skills;
pub mod studio;
pub mod tools;
pub mod train;
pub mod trellis;
#[cfg(windows)]
mod winproc;
pub mod worlds;
pub mod xr;

/// Tests that change process environment variables take this lock.
#[cfg(test)]
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub use error::{error_json, Error, Result};
pub use splat_formats::Splats;

/// Load a splat file for in-process viewers (honours `SPLATCRAFT_ROOT`).
pub fn load_splats(path: &str) -> Result<Splats> {
    if path.is_empty() || path.chars().count() > paths::MAX_ARG_CHARS || path.contains('\0') {
        return Err(Error::Invalid("invalid path".into()));
    }
    let p = paths::resolve(path)?;
    Ok(ops::load(&p)?.0)
}

use serde_json::Value;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// All operations the bus understands.
pub const OPS: &[&str] = &[
    "status",
    "engine_status",
    "inspect",
    "convert",
    "synth",
    "edit",
    "merge",
    "render",
    "worlds",
    "library",
    "prompts",
    "settings",
    "train",
    "sharp",
    "mesh",
    "recolor",
    "recipe",
    "trellis",
    "export",
    "serve",
    "hub",
    "paintings",
    "plex",
    "board",
    "diagnostics",
    "llm",
];

/// Run `op` with JSON `args`. The only function front ends need.
pub fn dispatch(op: &str, args: &Value) -> Result<Value> {
    match op {
        "status" => Ok(ops::status()),
        "engine_status" => Ok(engines::engine_status_op(args)),
        "inspect" => ops::inspect(args),
        "convert" => ops::convert(args),
        "synth" => ops::synth(args),
        "edit" => edit::edit(args),
        "merge" => edit::merge(args),
        "render" => render::render(args),
        "worlds" => worlds::worlds(args),
        "library" => library::library(args),
        "prompts" => prompts::prompts(args),
        "settings" => settings::settings_op(args),
        "train" => train::train(args),
        "sharp" => sharp::sharp(args),
        "mesh" => studio::mesh_op(args),
        "recolor" => studio::recolor_op(args),
        "recipe" => studio::recipe_op(args),
        "trellis" => trellis::trellis(args),
        "export" => export::export(args),
        "serve" => serve::serve(args),
        "hub" => hub::hub(args),
        "paintings" => media::paintings(args),
        "plex" => media::plex(args),
        "board" => board::board(args),
        "diagnostics" => diagnostics::diagnostics(args),
        "llm" => llm::llm(args),
        other => Err(Error::Invalid(format!(
            "unknown op '{other}' (known: {})",
            OPS.join(", ")
        ))),
    }
}
