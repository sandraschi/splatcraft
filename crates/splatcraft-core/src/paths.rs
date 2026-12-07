//! Path handling: input caps and root confinement.
//!
//! Two confinements exist:
//! - Automation roots (Craft rule 18): `splatcraft-cli mcp` must be started with
//!   `--automation-read-root` and `--automation-write-root`. User paths are then
//!   read only inside either root and written only inside the write root.
//!   Relative paths resolve against the write root.
//! - `SPLATCRAFT_ROOT` (older, single root for reads and writes), used when no
//!   automation roots are set.
//!
//! The checks are lexical (`..` components are resolved without touching the
//! disk), so they also work for output files that do not exist yet. Files the
//! app keeps for itself under its data folder are not user paths and are not
//! checked here.

use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;

use serde_json::Value;

use crate::error::{Error, Result};

pub const MAX_ARG_CHARS: usize = 4096;

/// Fetch a required string argument, capped in length.
pub fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    let s = args
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid(format!("missing string argument '{key}'")))?;
    if s.is_empty() {
        return Err(Error::Invalid(format!("'{key}' must not be empty")));
    }
    if s.chars().count() > MAX_ARG_CHARS {
        return Err(Error::Invalid(format!(
            "'{key}' exceeds {MAX_ARG_CHARS} characters"
        )));
    }
    if s.contains('\0') {
        return Err(Error::Invalid(format!("'{key}' contains a NUL byte")));
    }
    Ok(s)
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Case-folded on Windows, where `D:\\Dev` and `d:\\dev` are one folder.
fn fold(p: PathBuf) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(p.to_string_lossy().to_lowercase())
    } else {
        p
    }
}

/// True when `path` is inside `root` after lexical normalisation.
pub fn within(root: &Path, path: &Path) -> bool {
    fold(normalize(path)).starts_with(fold(normalize(root)))
}

#[derive(Clone)]
struct Roots {
    read: PathBuf,
    write: PathBuf,
}

static ROOTS: RwLock<Option<Roots>> = RwLock::new(None);

fn roots() -> Option<Roots> {
    ROOTS.read().ok().and_then(|g| g.clone())
}

fn absolute_dir(p: &Path, what: &str) -> Result<PathBuf> {
    let full = std::path::absolute(p)
        .map_err(|e| Error::Invalid(format!("{what} '{}': {e}", p.display())))?;
    if !full.is_dir() {
        return Err(Error::Invalid(format!(
            "{what} '{}' is not an existing folder",
            p.display()
        )));
    }
    Ok(normalize(&full))
}

/// Confine user paths to the automation roots for the rest of the process.
pub fn set_automation_roots(read: &Path, write: &Path) -> Result<()> {
    let r = Roots {
        read: absolute_dir(read, "--automation-read-root")?,
        write: absolute_dir(write, "--automation-write-root")?,
    };
    let mut g = ROOTS
        .write()
        .map_err(|_| Error::Io("automation roots lock poisoned".into()))?;
    *g = Some(r);
    Ok(())
}

/// The automation roots as strings, for status output.
pub fn automation_roots() -> Option<(String, String)> {
    roots().map(|r| {
        (
            r.read.to_string_lossy().into_owned(),
            r.write.to_string_lossy().into_owned(),
        )
    })
}

#[cfg(test)]
pub(crate) fn clear_automation_roots() {
    if let Ok(mut g) = ROOTS.write() {
        *g = None;
    }
}

/// Check a path the op is about to write (also one derived from an input,
/// such as `<input stem>.blend`). Without automation roots it is returned as is.
pub fn writable(p: PathBuf) -> Result<PathBuf> {
    let Some(r) = roots() else {
        return Ok(p);
    };
    let full = if p.is_absolute() { p } else { r.write.join(p) };
    if !within(&r.write, &full) {
        return Err(Error::Outside(format!(
            "'{}' is outside the automation write root",
            full.display()
        )));
    }
    Ok(normalize(&full))
}

/// Resolve a user path the op will write.
pub fn resolve_out(raw: &str) -> Result<PathBuf> {
    writable(resolve(raw)?)
}

/// Resolve a user path the op will read (or list).
pub fn resolve(raw: &str) -> Result<PathBuf> {
    let p = PathBuf::from(raw);
    if let Some(r) = roots() {
        let full = if p.is_absolute() { p } else { r.write.join(p) };
        if !within(&r.read, &full) && !within(&r.write, &full) {
            return Err(Error::Outside(format!(
                "path '{raw}' is outside the automation read and write roots"
            )));
        }
        return Ok(normalize(&full));
    }
    if let Ok(root) = std::env::var("SPLATCRAFT_ROOT") {
        if !root.is_empty() {
            let root = PathBuf::from(root);
            let full = if p.is_absolute() { p } else { root.join(p) };
            if !within(&root, &full) {
                return Err(Error::Outside(format!(
                    "path '{raw}' is outside SPLATCRAFT_ROOT"
                )));
            }
            return Ok(normalize(&full));
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn within_accepts_children_rejects_escape() {
        let root = Path::new("/data/splats");
        assert!(within(root, Path::new("/data/splats/a/b.ply")));
        assert!(!within(root, Path::new("/data/splats/../secret.ply")));
        assert!(!within(root, Path::new("/etc/passwd")));
    }

    #[test]
    fn automation_roots_confine_reads_and_writes() {
        let _g = crate::ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("sc-roots-{}", std::process::id()));
        let read = base.join("in");
        let write = base.join("out");
        std::fs::create_dir_all(&read).unwrap();
        std::fs::create_dir_all(&write).unwrap();
        assert!(set_automation_roots(&base.join("missing"), &write).is_err());
        set_automation_roots(&read, &write).unwrap();
        let in_read = read.join("a.ply");
        let in_write = write.join("b.ply");
        let outside = base.join("c.ply");
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert!(resolve(&s(&in_read)).is_ok());
        assert!(resolve(&s(&in_write)).is_ok());
        assert!(resolve(&s(&outside)).is_err());
        assert!(resolve_out(&s(&in_read)).is_err());
        assert!(resolve_out(&s(&in_write)).is_ok());
        assert!(writable(in_read.with_extension("blend")).is_err());
        assert!(resolve_out("../escape.ply").is_err());
        assert!(within(&write, &resolve_out("rel.ply").unwrap()));
        clear_automation_roots();
        assert!(resolve(&s(&outside)).is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn str_arg_validates() {
        assert!(str_arg(&json!({}), "p").is_err());
        assert!(str_arg(&json!({"p": ""}), "p").is_err());
        assert!(str_arg(&json!({"p": "a\u{0}b"}), "p").is_err());
        let long = "x".repeat(MAX_ARG_CHARS + 1);
        assert!(str_arg(&json!({"p": long}), "p").is_err());
        assert_eq!(str_arg(&json!({"p": "ok"}), "p").unwrap(), "ok");
    }
}
