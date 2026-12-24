//! Hand-rolled MCP (2026-07-28) stdio loop. One JSON-RPC message per line.

use std::io::{BufRead, Write};

use serde_json::{json, Value};
use splatcraft_core::tools::{self, tools_list};

/// Newest MCP revision this server speaks.
const PROTOCOL: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported").
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: &Value) -> &'static str {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL)
}

pub fn call_tool(name: &str, args: &Value) -> Value {
    let result = tools::call(name, args);
    let is_error = result.get("success") == Some(&Value::Bool(false));
    json!({
        "content": [{"type": "text", "text": serde_json::to_string(&result).unwrap_or_default()}],
        "isError": is_error
    })
}

/// Handle one parsed request. `None` means no response (notification).
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let reply = |result: Value| {
        id.clone()
            .map(|i| json!({"jsonrpc": "2.0", "id": i, "result": result}))
    };
    let fail = |code: i64, text: &str| {
        id.clone()
            .map(|i| json!({"jsonrpc": "2.0", "id": i, "error": {"code": code, "message": text}}))
    };
    match method {
        "initialize" => reply(json!({
            "protocolVersion": negotiate_protocol(&params),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "splatcraft", "version": splatcraft_core::VERSION}
        })),
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({"tools": tools_list()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            reply(call_tool(name, &args))
        }
        m if m.starts_with("notifications/") => None,
        "" => fail(-32600, "invalid request"),
        _ => fail(-32601, "method not found"),
    }
}

pub fn run_stdio() {
    eprintln!("splatcraft mcp {} ready on stdio", splatcraft_core::VERSION);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(_) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}),
            ),
        };
        if let Some(r) = resp {
            if writeln!(out, "{r}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(&p("2024-11-05")), "2024-11-05");
        assert_eq!(negotiate_protocol(&p("2025-06-18")), "2025-06-18");
        assert_eq!(negotiate_protocol(&p("1999-01-01")), PROTOCOL);
        assert_eq!(negotiate_protocol(&Value::Null), PROTOCOL);
    }

    #[test]
    fn initialize_and_list() {
        let r = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL);
        let r = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "splat_inspect",
                "splat_convert",
                "splat_edit",
                "splat_merge",
                "splat_render",
                "splat_train",
                "splat_engine_status",
                "splat_synth",
                "splat_worlds",
                "splat_library",
                "splat_prompts",
                "splat_settings",
                "splat_sharp",
                "splat_mesh",
                "splat_recolor",
                "splat_recipe",
                "splat_trellis",
                "splat_export",
                "splat_paintings",
                "splat_plex",
                "splat_llm_status",
                "splat_llm_list_models",
                "splat_llm_select",
                "splat_llm_evict",
                "splat_llm_test",
                "splat_diagnostics",
                "splat_board",
                "splat_hub",
                "splat_serve"
            ]
        );
    }

    #[test]
    fn notification_gets_no_reply() {
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    }

    #[test]
    fn unknown_method_and_tool() {
        let r = handle(&json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        let r =
            handle(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"zzz"}}))
                .unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn tool_call_end_to_end() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.spz").to_string_lossy().into_owned();
        let r = call_tool("splat_synth", &json!({"path": p, "count": 50}));
        assert_eq!(r["isError"], false);
        let r = call_tool("splat_inspect", &json!({"path": p}));
        assert_eq!(r["isError"], false);
        let text = r["content"][0]["text"].as_str().unwrap();
        let v: Value = serde_json::from_str(text).unwrap();
        assert_eq!(v["splats"]["count"], 50);
        let r = call_tool("splat_inspect", &json!({"path": "does/not/exist.ply"}));
        assert_eq!(r["isError"], true);
        let out = d.path().join("e.ply").to_string_lossy().into_owned();
        let r = call_tool(
            "splat_edit",
            &json!({"input": p, "output": out, "steps": [{"op": "prune", "min_opacity": 0.5}]}),
        );
        assert_eq!(r["isError"], false);
    }
}
