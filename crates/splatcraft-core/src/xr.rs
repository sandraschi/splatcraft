//! Talks to XRCraft (sandraschi/xrcraft), which owns the Overte and Resonite
//! drivers. splatcraft does not carry its own copies: it starts
//! `xrcraft-mcp mcp` and calls its tools over MCP stdio, so several calls
//! (connect, then import) share one XRCraft session.
//!
//! XRCraft is found via `SPLATCRAFT_XRCRAFT` (a wrong override means not
//! found), PATH, then the tools folder.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{json, Value};
use splat_train::locate::locate;

use crate::error::{Error, Result};
use crate::train::tools_dir;

const PROTOCOL: &str = "2025-06-18";

pub fn find_xrcraft() -> Option<PathBuf> {
    locate(
        "SPLATCRAFT_XRCRAFT",
        &["xrcraft-mcp", "xrcraft-cli"],
        tools_dir().as_deref(),
    )
}

pub(crate) fn xrcraft_engine() -> Value {
    let purpose = "Overte and Resonite hand-off (export targets overte, resonite)";
    match find_xrcraft() {
        Some(p) => {
            json!({"engine": "xrcraft", "status": "up", "path": p.to_string_lossy(), "purpose": purpose})
        }
        None => json!({"engine": "xrcraft", "status": "down", "override": "SPLATCRAFT_XRCRAFT",
                       "searched": ["xrcraft-mcp", "xrcraft-cli"], "purpose": purpose}),
    }
}

/// One `xrcraft-mcp mcp` process. Killed when dropped.
pub struct XrSession {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next_id: u64,
}

impl XrSession {
    /// Starts XRCraft with `root` as its automation read and write root.
    pub fn start(exe: &Path, root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let mut child = Command::new(exe)
            .arg("mcp")
            .arg("--automation-read-root")
            .arg(root)
            .arg("--automation-write-root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Error::Io(format!("cannot start {}: {e}", exe.display())))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Io("xrcraft stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Io("xrcraft stdout unavailable".into()))?;
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout)
                .lines()
                .map_while(std::io::Result::ok)
            {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut s = Self {
            child,
            stdin,
            lines,
            next_id: 1,
        };
        s.request(
            "initialize",
            json!({"protocolVersion": PROTOCOL, "capabilities": {},
                   "clientInfo": {"name": "splatcraft", "version": crate::VERSION}}),
            Duration::from_secs(20),
        )?;
        s.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(s)
    }

    fn send(&mut self, msg: &Value) -> Result<()> {
        writeln!(self.stdin, "{msg}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| Error::Io(format!("xrcraft closed its input: {e}")))
    }

    fn request(&mut self, method: &str, params: Value, wait: Duration) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = std::time::Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let line = self.lines.recv_timeout(left).map_err(|_| {
                Error::Io(format!(
                    "xrcraft gave no answer to {method} within {}s",
                    wait.as_secs()
                ))
            })?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if v["id"] != json!(id) {
                continue;
            }
            if let Some(err) = v.get("error") {
                return Err(Error::Api(format!("xrcraft {method}: {err}")));
            }
            return Ok(v["result"].clone());
        }
    }

    /// Calls an XRCraft tool (`overte_entity_spawn` ...) and returns its JSON
    /// result. A tool error becomes `Err` with XRCraft's message.
    pub fn call(&mut self, tool: &str, args: Value, wait: Duration) -> Result<Value> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}), wait)?;
        let text = r["content"]
            .as_array()
            .and_then(|c| c.iter().find_map(|i| i["text"].as_str()))
            .unwrap_or("");
        let parsed = r
            .get("structuredContent")
            .cloned()
            .or_else(|| serde_json::from_str::<Value>(text).ok())
            .unwrap_or_else(|| json!({"text": text}));
        if r["isError"] == true {
            let why = parsed["error"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| parsed.to_string());
            return Err(Error::Api(format!("xrcraft {tool}: {why}")));
        }
        Ok(parsed)
    }
}

impl Drop for XrSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
