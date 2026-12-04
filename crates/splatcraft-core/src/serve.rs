//! `serve`: a small read-only file server that hands assets to apps which
//! load from URLs (Resonite, Overte). Owner's decision 2026-12-04: allowed on
//! these terms, and they are the design:
//!
//! - off by default; started and stopped explicitly (`action=start|stop`)
//! - bound to 127.0.0.1 only, never another interface
//! - serves files under the data folder only (`<data>/...`); other files are
//!   copied into `<data>/share/` first, and only on request (`url share=true`)
//! - GET and HEAD only, no directory listing, no CORS header (a web page in a
//!   browser cannot read files through it)
//!
//! Lifecycle: `start` spawns `splatcraft-cli serve-run --port P` detached; it
//! writes `<data>/serve.json` and exits when `<data>/serve.stop` appears.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::paths::{resolve, str_arg};
use crate::train::{abs, opt_str, supervisor_exe};
use crate::worlds::data_dir;

/// Registered in mcp-central-docs operations/WEBAPP_PORTS.md.
pub const DEFAULT_PORT: u16 = 11093;
const STATE_FILE: &str = "serve.json";
const STOP_FILE: &str = "serve.stop";
const LOG_FILE: &str = "serve.log";
const SERVICE: &str = "splatcraft-assets";

pub fn serve(args: &Value) -> Result<Value> {
    let action = opt_str(args, "action")?.unwrap_or("status");
    let data = abs(data_dir()?)?;
    match action {
        "status" => Ok(status_view(&data)),
        "start" => start(&data, port_arg(args)?),
        "stop" => stop(&data),
        "url" => url_for(&data, args),
        other => Err(Error::Invalid(format!(
            "unknown serve action '{other}' (known: status, start, stop, url)"
        ))),
    }
}

fn port_arg(args: &Value) -> Result<u16> {
    match args.get("port").filter(|v| !v.is_null()) {
        None => Ok(DEFAULT_PORT),
        Some(v) => v
            .as_u64()
            .filter(|p| (1024..=65535).contains(p))
            .and_then(|p| u16::try_from(p).ok())
            .ok_or_else(|| Error::Invalid("port must be an integer from 1024 to 65535".into())),
    }
}

fn read_state(data: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(data.join(STATE_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// True when a splatcraft asset server answers `/health` on `port`.
pub fn probe(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1000)));
    if s.write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buf = Vec::new();
    let _ = s.take(8192).read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    text.starts_with("HTTP/1.") && text.contains(" 200 ") && text.contains(SERVICE)
}

fn status_view(data: &Path) -> Value {
    let state = read_state(data);
    let port = state
        .as_ref()
        .and_then(|s| s["port"].as_u64())
        .and_then(|p| u16::try_from(p).ok());
    let running = port.is_some_and(probe);
    json!({
        "success": true,
        "running": running,
        "port": port.unwrap_or(DEFAULT_PORT),
        "base_url": format!("http://127.0.0.1:{}/files/", port.unwrap_or(DEFAULT_PORT)),
        "pid": state.as_ref().map(|s| s["pid"].clone()),
        "started": state.as_ref().map(|s| s["started"].clone()),
        "root": shown(data),
        "stale_state": state.is_some() && !running,
        "note": "bound to 127.0.0.1 only; serves the data folder read-only; off until started",
    })
}

fn start(data: &Path, port: u16) -> Result<Value> {
    let current = status_view(data);
    if current["running"] == true {
        let mut v = current;
        v["already_running"] = json!(true);
        return Ok(v);
    }
    std::fs::create_dir_all(data)?;
    let _ = std::fs::remove_file(data.join(STOP_FILE));
    let _ = std::fs::remove_file(data.join(STATE_FILE));
    let exe = supervisor_exe()?;
    launch(&exe, port)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if probe(port) {
            let mut v = status_view(data);
            v["already_running"] = json!(false);
            return Ok(v);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(Error::Io(format!(
        "the asset server did not answer on 127.0.0.1:{port} within 5 s (port taken?); see {}",
        data.join(LOG_FILE).display()
    )))
}

/// Starts `exe serve-run --port P` so that it outlives the caller and holds
/// none of the caller's handles.
///
/// On Windows a plain `Command::spawn` passes every inheritable handle of the
/// caller to the child, including the stdout pipe of whoever ran us (an MCP
/// client, a script capturing output). The long-lived server would then keep
/// that pipe open and the reader would never see end-of-file. Stable Rust has
/// no safe switch for this (`inherit_handles` is unstable), so the server is
/// started through `Start-Process`, which uses ShellExecute and does not pass
/// handles on. The short-lived PowerShell holds the pipe only until it exits.
#[cfg(windows)]
fn launch(exe: &Path, port: u16) -> Result<()> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Start-Process -FilePath $env:SPLATCRAFT_SERVE_EXE \
         -ArgumentList @('serve-run','--port',$env:SPLATCRAFT_SERVE_PORT) \
         -WindowStyle Hidden -PassThru | Out-Null",
    ])
    .env("SPLATCRAFT_SERVE_EXE", exe)
    .env("SPLATCRAFT_SERVE_PORT", port.to_string())
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| {
        Error::Io(format!(
            "cannot run powershell to start the asset server: {e}"
        ))
    })?;
    if !out.status.success() {
        return Err(Error::Io(format!(
            "Start-Process failed for the asset server: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
fn launch(exe: &Path, port: u16) -> Result<()> {
    // Unix: the child gets only the descriptors we hand it (std sets
    // close-on-exec on everything else).
    Command::new(exe)
        .arg("serve-run")
        .arg("--port")
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Io(format!("cannot start the asset server: {e}")))?;
    Ok(())
}

/// Drops the Windows `\\?\` prefix that `canonicalize` adds, for display.
fn shown(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

/// Appends one line to `<data>/serve.log` (the server has no console).
fn log_line(root: &Path, msg: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(LOG_FILE))
    {
        let _ = writeln!(f, "{} {msg}", splat_train::job::now());
    }
}

fn stop(data: &Path) -> Result<Value> {
    let before = status_view(data);
    if before["running"] != true {
        let _ = std::fs::remove_file(data.join(STATE_FILE));
        return Ok(json!({"success": true, "running": false, "note": "was not running"}));
    }
    let port = before["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(DEFAULT_PORT);
    std::fs::write(data.join(STOP_FILE), b"stop")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if !probe(port) {
            return Ok(json!({"success": true, "running": false, "stopped_port": port}));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(Error::Io(format!(
        "the asset server on 127.0.0.1:{port} did not stop within 5 s"
    )))
}

/// Percent-encodes one path segment (RFC 3986 unreserved characters stay).
fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn url_for(data: &Path, args: &Value) -> Result<Value> {
    let raw = str_arg(args, "path")?;
    let path = abs(resolve(raw)?)?;
    if !path.is_file() {
        return Err(Error::NotFound(format!(
            "file not found: {}",
            path.display()
        )));
    }
    std::fs::create_dir_all(data)?;
    let root = data.canonicalize()?;
    let canon = path.canonicalize()?;
    let share = args.get("share").and_then(Value::as_bool).unwrap_or(false);
    let (served, shared) = if canon.starts_with(&root) {
        (canon, false)
    } else if share {
        let dir = root.join("share");
        std::fs::create_dir_all(&dir)?;
        let name = canon
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "asset".into());
        let mut dst = dir.join(&name);
        let same = dst
            .metadata()
            .ok()
            .zip(canon.metadata().ok())
            .is_some_and(|(a, b)| a.len() == b.len());
        if dst.exists() && !same {
            dst = dir.join(format!("{}-{name}", splat_train::job::now()));
        }
        if !dst.exists() {
            std::fs::copy(&canon, &dst)?;
        }
        (dst, true)
    } else {
        return Err(Error::Outside(format!(
            "{} is outside the data folder {}; pass share=true to copy it into {}",
            shown(&canon),
            shown(&root),
            shown(&root.join("share"))
        )));
    };
    let rel = served
        .strip_prefix(&root)
        .map_err(|_| Error::Outside("served file left the data folder".into()))?;
    let encoded: Vec<String> = rel
        .components()
        .map(|c| encode_segment(&c.as_os_str().to_string_lossy()))
        .collect();
    let st = status_view(data);
    let port = st["port"].as_u64().unwrap_or(u64::from(DEFAULT_PORT));
    Ok(json!({
        "success": true,
        "url": format!("http://127.0.0.1:{port}/files/{}", encoded.join("/")),
        "path": shown(&served),
        "shared": shared,
        "running": st["running"],
        "note": if st["running"] == true { "server is running" } else { "start the server (serve action=start) before handing this URL to an app" },
    }))
}

// ---------- server side (runs in `splatcraft-cli serve-run`) ----------

/// What a request maps to. Pure, so the path rules are tested directly.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Health,
    File(PathBuf, &'static str),
    NotFound,
    Bad(&'static str),
}

fn percent_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

fn content_type(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// Maps a request URL to a response. `root` must be canonical.
pub(crate) fn route(root: &Path, url: &str) -> Route {
    let path = url.split(['?', '#']).next().unwrap_or("");
    if path == "/health" {
        return Route::Health;
    }
    let Some(rest) = path.strip_prefix("/files/") else {
        return Route::NotFound;
    };
    let Some(bytes) = percent_decode(rest) else {
        return Route::Bad("bad percent-encoding");
    };
    let Ok(rel) = String::from_utf8(bytes) else {
        return Route::Bad("path is not UTF-8");
    };
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains(['\\', ':', '\0'])
        || rel
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Route::Bad("path not allowed");
    }
    let full = root.join(rel.split('/').collect::<PathBuf>());
    match full.canonicalize() {
        // canonicalize resolves links, so this also refuses a link that
        // points outside the data folder.
        Ok(c) if c.starts_with(root) && c.is_file() => {
            let ct = content_type(&c);
            Route::File(c, ct)
        }
        _ => Route::NotFound,
    }
}

fn header(name: &str, value: &str) -> Option<tiny_http::Header> {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn with_common<R: Read>(mut r: tiny_http::Response<R>) -> tiny_http::Response<R> {
    for h in [
        header("X-Content-Type-Options", "nosniff"),
        header("Cache-Control", "no-store"),
    ]
    .into_iter()
    .flatten()
    {
        r.add_header(h);
    }
    r
}

fn respond(req: tiny_http::Request, root: &Path) {
    use tiny_http::{Method, Response};
    if !matches!(req.method(), Method::Get | Method::Head) {
        let _ = req.respond(Response::from_string("method not allowed").with_status_code(405));
        return;
    }
    let url = req.url().to_string();
    match route(root, &url) {
        Route::Health => {
            let body = json!({"service": SERVICE, "version": crate::VERSION}).to_string();
            let mut r = with_common(Response::from_string(body));
            if let Some(h) = header("Content-Type", "application/json") {
                r.add_header(h);
            }
            let _ = req.respond(r);
        }
        Route::File(p, ct) => match std::fs::File::open(&p) {
            Ok(f) => {
                let mut r = with_common(Response::from_file(f));
                if let Some(h) = header("Content-Type", ct) {
                    r.add_header(h);
                }
                let _ = req.respond(r);
            }
            Err(_) => {
                let _ = req.respond(with_common(
                    Response::from_string("not found").with_status_code(404),
                ));
            }
        },
        Route::NotFound => {
            let _ = req.respond(with_common(
                Response::from_string("not found").with_status_code(404),
            ));
        }
        Route::Bad(why) => {
            let _ = req.respond(with_common(
                Response::from_string(why).with_status_code(400),
            ));
        }
    }
}

/// Serves until `should_stop` returns true (checked about 3 times a second).
pub(crate) fn serve_loop(server: &tiny_http::Server, root: &Path, should_stop: impl Fn() -> bool) {
    loop {
        if should_stop() {
            break;
        }
        match server.recv_timeout(Duration::from_millis(300)) {
            Ok(Some(req)) => respond(req, root),
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

/// Entry point of `splatcraft-cli serve-run`.
pub fn run_server(port: u16) -> Result<()> {
    let data = abs(data_dir()?)?;
    std::fs::create_dir_all(&data)?;
    let root = data.canonicalize()?;
    let server = tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| {
        let msg = format!("cannot listen on 127.0.0.1:{port}: {e}");
        log_line(&root, &msg);
        Error::Io(msg)
    })?;
    let stop_file = root.join(STOP_FILE);
    let _ = std::fs::remove_file(&stop_file);
    std::fs::write(
        root.join(STATE_FILE),
        json!({"port": port, "pid": std::process::id(),
               "started": splat_train::job::now(), "root": shown(&root)})
        .to_string(),
    )?;
    log_line(
        &root,
        &format!(
            "asset server on http://127.0.0.1:{port}/files/ (root {})",
            shown(&root)
        ),
    );
    serve_loop(&server, &root, || stop_file.exists());
    let _ = std::fs::remove_file(&stop_file);
    let _ = std::fs::remove_file(root.join(STATE_FILE));
    log_line(&root, "asset server stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    fn root_with_files() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("data");
        std::fs::create_dir_all(root.join("worlds").join("w 1")).unwrap();
        std::fs::write(root.join("worlds").join("w 1").join("room.spz"), b"SPZDATA").unwrap();
        std::fs::write(root.join("worlds").join("w 1").join("room.glb"), b"glTF").unwrap();
        std::fs::write(d.path().join("secret.txt"), b"outside").unwrap();
        let root = root.canonicalize().unwrap();
        (d, root)
    }

    #[test]
    fn routes_allow_only_files_inside_the_root() {
        let (_d, root) = root_with_files();
        assert_eq!(route(&root, "/health"), Route::Health);
        assert_eq!(route(&root, "/health?x=1"), Route::Health);
        match route(&root, "/files/worlds/w%201/room.glb?cache=0") {
            Route::File(p, ct) => {
                assert!(p.ends_with("room.glb"));
                assert_eq!(ct, "model/gltf-binary");
            }
            other => panic!("{other:?}"),
        }
        for bad in [
            "/files/../secret.txt",
            "/files/worlds/../../secret.txt",
            "/files/worlds%2F..%2F..%2Fsecret.txt",
            "/files/C:/Windows/win.ini",
            "/files/worlds\\w 1\\room.glb",
            "/files//etc/passwd",
            "/files/worlds/./w%201/room.glb",
            "/files/a%00b",
            "/files/%zz",
            "/files/",
        ] {
            assert!(
                matches!(route(&root, bad), Route::Bad(_)),
                "{bad} must be refused"
            );
        }
        assert_eq!(
            route(&root, "/files/worlds"),
            Route::NotFound,
            "no directory listing"
        );
        assert_eq!(route(&root, "/files/worlds/nope.spz"), Route::NotFound);
        assert_eq!(route(&root, "/"), Route::NotFound);
        assert_eq!(route(&root, "/secret.txt"), Route::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_root_is_refused() {
        let (d, root) = root_with_files();
        std::os::unix::fs::symlink(d.path().join("secret.txt"), root.join("link.txt")).unwrap();
        assert_eq!(route(&root, "/files/link.txt"), Route::NotFound);
    }

    fn raw(port: u16, request: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn live_server_serves_files_refuses_the_rest_and_sends_no_cors() {
        let (_d, root) = root_with_files();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let r2 = root.clone();
        let t =
            std::thread::spawn(move || serve_loop(&server, &r2, || flag.load(Ordering::SeqCst)));

        let ok = raw(port, "GET /files/worlds/w%201/room.spz HTTP/1.0\r\n\r\n");
        assert!(ok.starts_with("HTTP/1.") && ok.contains(" 200 "), "{ok}");
        assert!(ok.ends_with("SPZDATA"), "{ok}");
        assert!(!ok
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"));
        assert!(ok
            .to_ascii_lowercase()
            .contains("x-content-type-options: nosniff"));

        let up = raw(port, "GET /files/worlds/../../secret.txt HTTP/1.0\r\n\r\n");
        assert!(up.contains(" 400 ") && !up.contains("outside"), "{up}");
        let post = raw(
            port,
            "POST /files/worlds/w%201/room.spz HTTP/1.0\r\nContent-Length: 0\r\n\r\n",
        );
        assert!(post.contains(" 405 "), "{post}");
        let health = raw(port, "GET /health HTTP/1.0\r\n\r\n");
        assert!(health.contains(SERVICE), "{health}");
        assert!(probe(port), "probe recognises our server");

        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
    }

    #[test]
    fn url_encodes_and_shares_only_on_request() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (d, root) = root_with_files();
        std::env::set_var("SPLATCRAFT_DATA", &root);
        std::env::remove_var("SPLATCRAFT_ROOT");

        let inside = serve(&json!({"action": "url",
            "path": root.join("worlds").join("w 1").join("room.glb").to_string_lossy()}))
        .unwrap();
        assert_eq!(inside["shared"], false);
        assert!(
            inside["url"]
                .as_str()
                .unwrap()
                .ends_with("/files/worlds/w%201/room.glb"),
            "{inside}"
        );

        let outside = d.path().join("secret.txt").to_string_lossy().into_owned();
        let refused = serve(&json!({"action": "url", "path": outside})).unwrap_err();
        assert_eq!(refused.error_type(), "outside");
        let shared = serve(&json!({"action": "url", "path": outside, "share": true})).unwrap();
        assert_eq!(shared["shared"], true);
        assert!(root.join("share").join("secret.txt").is_file());
        assert!(shared["url"]
            .as_str()
            .unwrap()
            .ends_with("/files/share/secret.txt"));

        assert!(
            serve(&json!({"action": "start", "port": 80})).is_err(),
            "privileged port refused"
        );
        assert!(serve(&json!({"action": "bogus"})).is_err());
        let st = serve(&json!({"action": "status"})).unwrap();
        assert_eq!(st["running"], false);
    }
}
