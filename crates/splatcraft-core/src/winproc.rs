//! The only `unsafe` in splatcraft-core: three Win32 calls that stable Rust has
//! no safe wrapper for. Named in AGENTS.md (`## This repository`), as Craft
//! rule 13 asks.
#![allow(unsafe_code)]

use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{
    SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Stops this process's stdin, stdout and stderr from being inherited by
/// children started later. A child that should share them still can: std
/// duplicates the handle as inheritable for `Stdio::inherit()`.
///
/// Without this, `CreateProcess` (which std calls with handle inheritance on)
/// hands a long-lived helper the caller's pipe, and whoever reads our output
/// (an MCP client, a script) never sees end-of-file.
pub(crate) fn std_handles_not_inherited() {
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle takes a constant and returns a handle value or
        // null / INVALID_HANDLE_VALUE; it dereferences nothing of ours.
        let h = unsafe { GetStdHandle(which) };
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: `h` is this process's own standard handle, valid for the
        // whole process lifetime. Clearing the inherit flag changes only
        // whether children receive it; a failure (for a pseudo console
        // handle, say) leaves things as they were and is harmless.
        unsafe {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
        }
    }
}

/// Opens `target` (a URL such as `steam://...`) with its registered handler,
/// the way the shell does, without starting a script host or a console.
pub(crate) fn shell_open(target: &str) -> Result<(), String> {
    let wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let op = wide("open");
    let file = wide(target);
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that live until
    // the call returns; null hwnd, parameters and directory are allowed.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW reports success with a value greater than 32.
    if (r as isize) > 32 {
        Ok(())
    } else {
        Err(format!(
            "the shell could not open '{target}' (code {})",
            r as isize
        ))
    }
}
