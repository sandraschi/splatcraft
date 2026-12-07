//! Starting long-lived helper processes (`job-run`, `serve-run`) that outlive
//! the caller and hold none of its handles.
//!
//! On Windows a plain `Command::spawn` passes every inheritable handle of the
//! caller to the child, including the stdout pipe of whoever ran us (an MCP
//! client, a script capturing output). A long-lived child would keep that
//! pipe open and the reader would never see end-of-file. Stable Rust has no
//! safe switch for this (`CommandExt::inherit_handles` is unstable), so the
//! child is started through `Start-Process`, which uses ShellExecute and does
//! not pass handles on. Only the short-lived PowerShell holds the pipe, until
//! it exits. PowerShell itself is created with CREATE_BREAKAWAY_FROM_JOB when
//! the host allows it, so the helper also survives the host's job object.
//!
//! Helpers started this way have no stdout/stderr: they write their own logs.
//! `spawn` also starts visible apps (Blender, Unity, Godot) the same way.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// Quotes one argument the way `CommandLineToArgvW` and the MSVC runtime read
/// it back: wrapped in quotes, backslashes doubled before a quote or the end.
#[cfg(any(windows, test))]
pub(crate) fn quote_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            other => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(other);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// One Windows command line from `args`.
#[cfg(any(windows, test))]
pub(crate) fn arg_line(args: &[&str]) -> String {
    args.iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
const PS_SCRIPT: &str = "$a = @{ FilePath = $env:SPLATCRAFT_LAUNCH_EXE; \
     WindowStyle = $env:SPLATCRAFT_LAUNCH_WINDOW; PassThru = $true }; \
     if ($env:SPLATCRAFT_LAUNCH_ARGS) { $a.ArgumentList = $env:SPLATCRAFT_LAUNCH_ARGS }; \
     (Start-Process @a).Id";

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

/// Starts `exe args...` detached with extra environment variables; returns its
/// process id when the platform reports one.
#[cfg(windows)]
pub(crate) fn spawn(
    exe: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    window: Window,
) -> Result<Option<u32>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let build = |flags: u32| {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", PS_SCRIPT])
            .env("SPLATCRAFT_LAUNCH_EXE", exe)
            .env("SPLATCRAFT_LAUNCH_ARGS", arg_line(args))
            .env(
                "SPLATCRAFT_LAUNCH_WINDOW",
                if window == Window::Hidden {
                    "Hidden"
                } else {
                    "Normal"
                },
            )
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(flags);
        cmd
    };
    // Some hosts forbid leaving their job object; creation then fails and we
    // fall back to staying in it.
    let out = match build(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB).output() {
        Ok(o) => o,
        Err(_) => build(CREATE_NO_WINDOW).output().map_err(|e| {
            Error::Io(format!(
                "cannot run powershell to start {}: {e}",
                exe.display()
            ))
        })?,
    };
    if !out.status.success() {
        return Err(Error::Io(format!(
            "Start-Process failed for {}: {}",
            exe.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u32>()
        .ok())
}

/// Unix: the child gets only the descriptors we hand it (std sets
/// close-on-exec on everything else).
#[cfg(not(windows))]
pub(crate) fn spawn(
    exe: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    _window: Window,
) -> Result<Option<u32>> {
    Command::new(exe)
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|c| Some(c.id()))
        .map_err(|e| Error::Io(format!("cannot start {}: {e}", exe.display())))
}

/// True while process `pid` exists and its image name contains `name_hint`
/// (guards against a reused process id).
#[cfg(windows)]
pub(crate) fn alive(pid: u32, name_hint: &str) -> bool {
    use std::os::windows::process::CommandExt;
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
            s.contains(&format!("\"{pid}\"")) && s.contains(&name_hint.to_ascii_lowercase())
        })
}

/// True when a process with this image name (e.g. `Resonite.exe`) runs.
#[cfg(windows)]
pub(crate) fn image_running(image: &str) -> bool {
    use std::os::windows::process::CommandExt;
    Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/FO", "CSV", "/NH"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .contains(&format!("\"{}\"", image.to_ascii_lowercase()))
        })
}

#[cfg(not(windows))]
pub(crate) fn image_running(_image: &str) -> bool {
    false
}

#[cfg(not(windows))]
pub(crate) fn alive(pid: u32, name_hint: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/cmdline")).is_ok_and(|c| {
        c.to_ascii_lowercase()
            .contains(&name_hint.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_round_trips_the_awkward_cases() {
        assert_eq!(quote_arg("job-run"), r#""job-run""#);
        assert_eq!(quote_arg(r"D:\a b\jobs\x"), r#""D:\a b\jobs\x""#);
        // A trailing backslash would otherwise escape the closing quote.
        assert_eq!(quote_arg(r"D:\data\"), r#""D:\data\\""#);
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(quote_arg(""), r#""""#);
        assert_eq!(
            arg_line(&["job-run", "--dir", r"C:\x y\"]),
            r#""job-run" "--dir" "C:\x y\\""#
        );
    }
}
