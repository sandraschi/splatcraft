//! `board`: the splat work board (kanban). Built from local state only:
//! DIY train jobs, World Labs submissions in the spend ledger, and the
//! library. Columns: capture, queued, working, ready, edited, exported.
//!
//! Queued and working follow the real state of a job or operation and cannot
//! be set by hand. Finished items can be moved between capture, ready, edited
//! and exported; those moves are kept in `<data>/board.json`.
//! `action=refresh` asks World Labs for the state of pending operations
//! (status calls cost nothing) and caches it in `<data>/board-ops.json`.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::error::{Error, Result};
use crate::paths::str_arg;
use crate::train::{abs, opt_str};
use crate::worlds::data_dir;

pub const COLUMNS: &[(&str, &str)] = &[
    ("capture", "Capture"),
    ("queued", "Queued"),
    ("working", "Training / Generating"),
    ("ready", "Ready"),
    ("edited", "Edited"),
    ("exported", "Exported"),
];
/// Columns a person may move a finished card into.
pub const MANUAL: &[&str] = &["capture", "ready", "edited", "exported"];

fn file(name: &str) -> Result<PathBuf> {
    Ok(abs(data_dir()?)?.join(name))
}

fn read_map(name: &str) -> Result<Map<String, Value>> {
    let p = file(name)?;
    match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str::<Value>(&t)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .ok_or_else(|| Error::Invalid(format!("{} is not a JSON object", p.display()))),
        Err(_) => Ok(Map::new()),
    }
}

fn write_map(name: &str, m: &Map<String, Value>) -> Result<()> {
    let p = file(name)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let text = serde_json::to_string_pretty(m)
        .map_err(|e| Error::Invalid(format!("cannot write {name}: {e}")))?;
    std::fs::write(p, text)?;
    Ok(())
}

/// Automatic column of a train job state, and a blocked reason if any.
pub(crate) fn job_column(state: &str) -> (&'static str, Option<String>) {
    match state {
        "queued" => ("queued", None),
        "running" => ("working", None),
        "succeeded" => ("ready", None),
        other => ("working", Some(format!("job {other}"))),
    }
}

/// Automatic column of a cached World Labs operation state.
pub(crate) fn op_column(cached: Option<&Value>) -> (&'static str, Option<String>) {
    match cached {
        Some(c) if c["done"] == true && c["error"].is_null() => ("ready", None),
        Some(c) if c["done"] == true => (
            "working",
            Some(format!(
                "World Labs: {}",
                c["error"].as_str().unwrap_or("failed")
            )),
        ),
        _ => ("working", None),
    }
}

fn card(
    id: String,
    kind: &str,
    title: String,
    column: &str,
    blocked: Option<String>,
    extra: Value,
) -> Value {
    let mut c = json!({"id": id, "kind": kind, "title": title, "column": column,
                       "auto_column": column, "blocked": blocked});
    if let (Some(o), Some(e)) = (c.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    c
}

fn build() -> Result<Vec<Value>> {
    let data = abs(data_dir()?)?;
    let mut cards = Vec::new();
    for j in splat_train::job::list(&data, 200)? {
        let id = j["id"].as_str().unwrap_or_default().to_string();
        let (col, blocked) = job_column(j["state"].as_str().unwrap_or(""));
        let title = j["name"].as_str().unwrap_or(&id).to_string();
        cards.push(card(
            format!("job:{id}"),
            "train",
            title,
            col,
            blocked,
            json!({"job_id": id, "state": j["state"], "output": j["output"]}),
        ));
    }
    let ops = read_map("board-ops.json")?;
    let ledger = data.join("marble-ledger.jsonl");
    if let Ok(text) = std::fs::read_to_string(&ledger) {
        for line in text.lines() {
            let Ok(e) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(op) = e["operation_id"]
                .as_str()
                .filter(|_| e["event"] == "submit")
            else {
                continue;
            };
            let (col, blocked) = op_column(ops.get(op));
            let title = e["name"].as_str().unwrap_or(op).to_string();
            cards.push(card(
                format!("op:{op}"),
                "world",
                title,
                col,
                blocked,
                json!({"operation_id": op, "model": e["model"], "world_kind": e["kind"],
                       "world_id": ops.get(op).map(|c| c["world_id"].clone())}),
            ));
        }
    }
    let lib = crate::library::library(&json!({}))?;
    for it in lib["items"].as_array().cloned().unwrap_or_default() {
        let src = it["source"].as_str().unwrap_or("local");
        let name = it["name"].as_str().unwrap_or("?").to_string();
        cards.push(card(
            format!("lib:{src}:{}", it["path"].as_str().unwrap_or(&name)),
            "splat",
            name,
            "ready",
            None,
            json!({"path": it["path"], "source": src, "has_collider": it["has_collider"]}),
        ));
    }
    let moves = read_map("board.json")?;
    for c in &mut cards {
        let id = c["id"].as_str().unwrap_or_default().to_string();
        if let Some(to) = moves.get(&id).and_then(Value::as_str) {
            if c["auto_column"] == "ready" && MANUAL.contains(&to) {
                c["column"] = json!(to);
            }
        }
    }
    Ok(cards)
}

pub fn board(args: &Value) -> Result<Value> {
    match opt_str(args, "action")?.unwrap_or("get") {
        "get" => {
            let cards = build()?;
            let counts: Map<String, Value> = COLUMNS
                .iter()
                .map(|(id, _)| {
                    let n = cards.iter().filter(|c| c["column"] == *id).count();
                    ((*id).to_string(), json!(n))
                })
                .collect();
            Ok(json!({"success": true,
                      "columns": COLUMNS.iter().map(|(id, t)| json!({"id": id, "title": t})).collect::<Vec<_>>(),
                      "counts": counts, "cards": cards}))
        }
        "move" => {
            let id = str_arg(args, "card")?;
            let to = str_arg(args, "column")?;
            if !MANUAL.contains(&to) {
                return Err(Error::Invalid(format!(
                    "'{to}' follows the real job or World Labs state; move cards only to {}",
                    MANUAL.join(", ")
                )));
            }
            let cards = build()?;
            let c = cards
                .iter()
                .find(|c| c["id"] == id)
                .ok_or_else(|| Error::NotFound(format!("no card '{id}'")))?;
            if c["auto_column"] != "ready" {
                return Err(Error::Invalid(format!(
                    "'{}' is not finished yet ({}); it moves by itself",
                    c["title"].as_str().unwrap_or(id),
                    c["auto_column"].as_str().unwrap_or("?")
                )));
            }
            let mut moves = read_map("board.json")?;
            if to == "ready" {
                moves.remove(id);
            } else {
                moves.insert(id.to_string(), json!(to));
            }
            write_map("board.json", &moves)?;
            Ok(json!({"success": true, "card": id, "column": to}))
        }
        "refresh" => {
            let mut ops = read_map("board-ops.json")?;
            let pending: Vec<String> = build()?
                .iter()
                .filter(|c| {
                    c["kind"] == "world" && c["auto_column"] == "working" && c["blocked"].is_null()
                })
                .filter_map(|c| c["operation_id"].as_str().map(str::to_string))
                .collect();
            let mut checked = Vec::new();
            for op in &pending {
                match crate::worlds::worlds(&json!({"action": "status", "operation_id": op})) {
                    Ok(s) => {
                        let done = s["done"] == true || s["operation"]["done"] == true;
                        let err = s["error"].clone().as_str().map(str::to_string).or_else(|| {
                            s["operation"]["error"]["message"]
                                .as_str()
                                .map(str::to_string)
                        });
                        let world_id = s["world_id"].clone();
                        ops.insert(
                            op.clone(),
                            json!({"done": done, "error": err, "world_id": world_id,
                                                      "checked": splat_train::job::now()}),
                        );
                        checked.push(json!({"operation_id": op, "done": done}));
                    }
                    Err(e) => checked.push(json!({"operation_id": op, "error": e.to_string()})),
                }
            }
            write_map("board-ops.json", &ops)?;
            Ok(json!({"success": true, "checked": checked}))
        }
        other => Err(Error::Invalid(format!(
            "unknown board action '{other}' (known: get, move, refresh)"
        ))),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn automatic_columns() {
        assert_eq!(job_column("queued").0, "queued");
        assert_eq!(job_column("running").0, "working");
        assert_eq!(job_column("succeeded"), ("ready", None));
        assert!(job_column("failed").1.unwrap().contains("failed"));
        assert_eq!(op_column(None).0, "working");
        assert_eq!(
            op_column(Some(&json!({"done": true, "error": null}))).0,
            "ready"
        );
        assert!(op_column(Some(&json!({"done": true, "error": "nsfw"})))
            .1
            .unwrap()
            .contains("nsfw"));
    }

    #[test]
    fn cards_from_ledger_and_library_and_manual_moves() {
        let _g = crate::ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::env::remove_var("SPLATCRAFT_ROOT");
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::env::set_var("SPLATCRAFT_DATA", &data);
        std::fs::write(
            data.join("marble-ledger.jsonl"),
            "{\"event\":\"submit\",\"operation_id\":\"op1\",\"name\":\"Castle\",\"kind\":\"text\",\"model\":\"m\"}\n\
             {\"event\":\"note\"}\n",
        )
        .unwrap();
        let b = board(&json!({})).unwrap();
        let op = b["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "op:op1")
            .unwrap()
            .clone();
        assert_eq!(op["column"], "working");
        assert!(
            board(&json!({"action": "move", "card": "op:op1", "column": "edited"})).is_err(),
            "an unfinished operation cannot be moved"
        );
        let mut ops = Map::new();
        ops.insert("op1".into(), json!({"done": true, "error": null}));
        write_map("board-ops.json", &ops).unwrap();
        assert!(
            board(&json!({"action": "move", "card": "op:op1", "column": "working"})).is_err(),
            "automatic columns refuse"
        );
        board(&json!({"action": "move", "card": "op:op1", "column": "exported"})).unwrap();
        let b = board(&json!({})).unwrap();
        let op = b["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "op:op1")
            .unwrap()
            .clone();
        assert_eq!(op["column"], "exported");
        assert_eq!(b["counts"]["exported"], 1);
        board(&json!({"action": "move", "card": "op:op1", "column": "ready"})).unwrap();
        assert!(
            read_map("board.json").unwrap().is_empty(),
            "back to ready clears the override"
        );
        assert!(board(&json!({"action": "move", "card": "nope", "column": "ready"})).is_err());
    }
}
