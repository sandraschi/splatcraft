//! Starting long-lived helper processes (`job-run`, `serve-run`) and the apps
//! the user looks at (Blender, Unity, Godot) so that they outlive the caller
//! and hold none of its handles.
//!
//! On Windows `Command::spawn` passes every inheritable handle of the caller
//! to the child, including the stdout pipe of whoever ran us (an MCP client,
//! a script capturing output). A long-lived child would keep that pipe open
//! and the reader would never see end-of-file. So before starting one, our
//! own standard handles are made non-inheritable (`winproc`), and the child
//! gets null stdio. The program is started directly with its arguments as a
//! list: no PowerShell or other script host (Craft rule 20,
//! storytold standards/processes.md). The child is created outside the
//! caller's job object when the host allows it, so it survives the host.
//!
//! Helpers started this way have no stdout/stderr: they write their own logs.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// How the started program shows itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Window {
    /// Background helpers (job-run, serve-run).
    Hidden,
    /// Apps the user looks at (Blender, Unity, Godot).
    Normal,
}

/// Starts `exe args...` detached, hidden. Returns once it has been created.
pub(crate) fn detached(exe: &Path, args: &[&str]) -> Result<()> {
    spawn(exe, args, &[], Window::Hidden).map(|_| ())
}

/// Starts `exe args...` detached with extra environment variables and returns
/// its process id.
pub(crate) fn spawn(
    exe: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    window: Window,
) -> Result<Option<u32>> {
    let build = |flags: u32| {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        set_flags(&mut cmd, flags);
        cmd
    };
    #[cfg(windows)]
    crate::winproc::std_handles_not_inherited();
    let base = base_flags(window);
    // Some hosts forbid leaving their job object; creation then fails and we
    // fall back to staying in it.
    let child = match build(base | BREAKAWAY).spawn() {
        Ok(c) => c,
        Err(_) => build(base)
            .spawn()
            .map_err(|e| Error::Io(format!("cannot start {}: {e}", exe.display())))?,
    };
    Ok(Some(child.id()))
}

#[cfg(windows)]
const BREAKAWAY: u32 = 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB
#[cfg(not(windows))]
const BREAKAWAY: u32 = 0;

/// Windows creation flags: a hidden helper gets its own invisible console
/// (CREATE_NO_WINDOW); an app the user sees is detached from ours
/// (DETACHED_PROCESS) and opens its own windows. Both start a new process
/// group so a Ctrl+C in the caller's console does not reach them.
fn base_flags(window: Window) -> u32 {
    if !cfg!(windows) {
        return 0;
    }
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    CREATE_NEW_PROCESS_GROUP
        | match window {
            Window::Hidden => CREATE_NO_WINDOW,
            Window::Normal => DETACHED_PROCESS,
        }
}

#[cfg(windows)]
fn set_flags(cmd: &mut Command, flags: u32) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(flags);
}

/// Unix: std sets close-on-exec on every descriptor except the stdio we hand
/// the child, so nothing of the caller leaks. A new session keeps a terminal
/// hang-up from reaching the helper.
#[cfg(unix)]
fn set_flags(cmd: &mut Command, _flags: u32) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(any(windows, unix)))]
fn set_flags(_cmd: &mut Command, _flags: u32) {}

/// Opens a URL such as `steam://rungameid/...` with its registered handler.
#[cfg(windows)]
pub(crate) fn open_url(url: &str) -> Result<()> {
    crate::winproc::shell_open(url).map_err(Error::Io)
}

#[cfg(not(windows))]
pub(crate) fn open_url(url: &str) -> Result<()> {
    Err(Error::Unsupported(format!(
        "opening '{url}' is only wired up on Windows"
    )))
}

/// A process table for one pid or for all; `None` when the platform's
/// process list cannot be read (then nothing counts as running).
fn processes(pid: Option<u32>) -> Option<sysinfo::System> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new().ok()?;
    let kind = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet);
    match pid {
        Some(p) => {
            let one = [Pid::from_u32(p)];
            sys.refresh_processes_specifics(ProcessesToUpdate::Some(&one), true, kind);
        }
        None => {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        }
    }
    Some(sys)
}

fn mentions(p: &sysinfo::Process, hint: &str) -> bool {
    let hint = hint.to_ascii_lowercase();
    let has = |s: &std::ffi::OsStr| s.to_string_lossy().to_ascii_lowercase().contains(&hint);
    has(p.name()) || p.exe().is_some_and(|e| has(e.as_os_str())) || p.cmd().iter().any(|a| has(a))
}

/// True while process `pid` exists and its name, path or command line
/// contains `name_hint` (guards against a reused process id). No helper
/// program is started to find out.
pub(crate) fn alive(pid: u32, name_hint: &str) -> bool {
    processes(Some(pid)).is_some_and(|sys| {
        sys.process(sysinfo::Pid::from_u32(pid))
            .is_some_and(|p| mentions(p, name_hint))
    })
}

/// True when a process with this image name (e.g. `Resonite.exe`) runs.
pub(crate) fn image_running(image: &str) -> bool {
    let want = image.to_ascii_lowercase();
    let Some(sys) = processes(None) else {
        return false;
    };
    sys.processes().values().any(|p| {
        p.name().to_string_lossy().to_ascii_lowercase() == want
            || p.exe()
                .and_then(|e| e.file_name())
                .is_some_and(|f| f.to_string_lossy().to_ascii_lowercase() == want)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn alive_checks_the_name_as_well_as_the_pid() {
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let stem = exe.file_stem().unwrap().to_string_lossy().into_owned();
        assert!(alive(me, &stem));
        assert!(!alive(me, "no-such-program-name"));
    }

    #[test]
    fn a_spawned_helper_runs_and_is_found() {
        let exe = std::env::current_exe().unwrap();
        // The test binary itself, asked to list tests, exits quickly.
        let pid = spawn(&exe, &["--list"], &[], Window::Hidden).unwrap();
        assert!(pid.is_some_and(|p| p != std::process::id()));
        let image = exe.file_name().unwrap().to_string_lossy().into_owned();
        assert!(image_running(&image));
    }
}
