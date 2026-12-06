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

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// Quotes one argument the way `CommandLineToArgvW` and the MSVC runtime read
/// it back: wrapped in quotes, backslashes doubled before a quote or the end.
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
pub(crate) fn arg_line(args: &[&str]) -> String {
    args.iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

const PS_SCRIPT: &str = "Start-Process -FilePath $env:SPLATCRAFT_LAUNCH_EXE \
     -ArgumentList $env:SPLATCRAFT_LAUNCH_ARGS -WindowStyle Hidden -PassThru | Out-Null";

/// Starts `exe args...` detached. Returns once the helper has been created.
#[cfg(windows)]
pub(crate) fn detached(exe: &Path, args: &[&str]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let build = |flags: u32| {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", PS_SCRIPT])
            .env("SPLATCRAFT_LAUNCH_EXE", exe)
            .env("SPLATCRAFT_LAUNCH_ARGS", arg_line(args))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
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
    Ok(())
}

/// Unix: the child gets only the descriptors we hand it (std sets
/// close-on-exec on everything else).
#[cfg(not(windows))]
pub(crate) fn detached(exe: &Path, args: &[&str]) -> Result<()> {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| Error::Io(format!("cannot start {}: {e}", exe.display())))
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
