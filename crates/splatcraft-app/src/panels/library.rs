//! Unified Library panel: browse and load both DIY splats and World Labs Marble splats.

use eframe::egui;
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Debug)]
pub struct LibraryItem {
    pub name: String,
    pub path: String,
    pub format: String,
    pub source: String,
    pub size_bytes: u64,
    pub has_collider: bool,
}

#[derive(Default)]
pub struct LibraryState {
    pub source_filter: String,
    pub query: String,
    pub items: Vec<LibraryItem>,
    pub count_diy: usize,
    pub count_marble: usize,
    pub count_local: usize,
    pub loaded_once: bool,
    pub last_error: Option<String>,
    /// Running Blender export (worker thread) and its last outcome.
    export_job: Option<Receiver<Value>>,
    pub export_status: Option<String>,
}

/// One line for the panel from a core `export` result.
pub fn export_summary(v: &Value) -> String {
    if v["success"] == true {
        let pts = v["objects"]
            .as_array()
            .and_then(|a| a.iter().find(|o| o["kind"] == "splat"))
            .and_then(|o| o["points"].as_u64());
        let coll = v["objects"]
            .as_array()
            .is_some_and(|a| a.iter().any(|o| o["kind"] == "collider"));
        format!(
            "Blender: wrote {}{}{} in {} s{}",
            v["output"].as_str().unwrap_or("?"),
            pts.map(|n| format!(", {n} splat points"))
                .unwrap_or_default(),
            if coll {
                ", with collider"
            } else {
                ", no collider"
            },
            v["seconds"],
            if v["opened"] == true {
                ", opening Blender"
            } else {
                ""
            },
        )
    } else if v["error_type"] == "exists" {
        format!(
            "Blender: {} Open that file in Blender, or delete it to export again.",
            v["error"].as_str().unwrap_or("the .blend already exists.")
        )
    } else {
        format!(
            "Blender export failed: {}",
            v["error"].as_str().unwrap_or("unknown error")
        )
    }
}

impl LibraryState {
    /// Exports `path` (and a .glb next to it) to a .blend on a worker thread,
    /// then opens it in Blender. Never overwrites an existing .blend.
    pub fn start_blender_export(&mut self, path: &str) {
        let (tx, rx) = mpsc::channel();
        let args = json!({"target": "blender", "input": path, "open": true});
        std::thread::spawn(move || {
            let v = dispatch("export", &args).unwrap_or_else(|e| error_json(&e));
            let _ = tx.send(v);
        });
        self.export_status = Some(format!("Blender: exporting {path} ..."));
        self.export_job = Some(rx);
    }

    /// Collects a finished export. Returns true while one is running.
    pub fn poll_export(&mut self) -> bool {
        if let Some(rx) = &self.export_job {
            match rx.try_recv() {
                Ok(v) => {
                    self.export_status = Some(export_summary(&v));
                    self.export_job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.export_status = Some("Blender export stopped unexpectedly.".into());
                    self.export_job = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.export_job.is_some()
    }

    pub fn new() -> Self {
        Self {
            source_filter: "all".to_string(),
            ..Self::default()
        }
    }

    pub fn refresh(&mut self) {
        self.loaded_once = true;
        let mut args = json!({
            "action": "list",
            "source": if self.source_filter.is_empty() { "all" } else { &self.source_filter },
        });
        if !self.query.trim().is_empty() {
            args["query"] = Value::String(self.query.trim().to_string());
        }
        match dispatch("library", &args) {
            Ok(v) => {
                self.last_error = None;
                self.count_diy = v["counts"]["diy"].as_u64().unwrap_or(0) as usize;
                self.count_marble = v["counts"]["marble"].as_u64().unwrap_or(0) as usize;
                self.count_local = v["counts"]["local"].as_u64().unwrap_or(0) as usize;
                self.items = v["items"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                Some(LibraryItem {
                                    name: item["name"].as_str()?.to_string(),
                                    path: item["path"].as_str()?.to_string(),
                                    format: item["format"].as_str().unwrap_or("ply").to_string(),
                                    source: item["source"].as_str().unwrap_or("local").to_string(),
                                    size_bytes: item["size_bytes"].as_u64().unwrap_or(0),
                                    has_collider: item["has_collider"].as_bool().unwrap_or(false),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            Err(e) => {
                self.last_error = Some(e.to_string());
            }
        }
    }
}

fn human_bytes(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

/// Renders the Unified Library card. Returns `Some(path)` when the user clicks Load.
pub fn show(ui: &mut egui::Ui, state: &mut LibraryState) -> Option<String> {
    if !state.loaded_once {
        state.refresh();
    }
    if state.poll_export() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
    }
    let mut load_path = None;
    let mut export_path: Option<String> = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Unified Splat Library").strong());
        if ui.small_button("Refresh").clicked() {
            state.refresh();
        }
    });
    ui.small(format!(
        "DIY: {} | Marble: {} | Local: {}",
        state.count_diy, state.count_marble, state.count_local
    ));
    ui.horizontal(|ui| {
        let mut changed = false;
        for (val, label) in [
            ("all", "All"),
            ("diy", "DIY"),
            ("marble", "Marble"),
            ("local", "Local"),
        ] {
            if ui
                .selectable_label(state.source_filter == val, label)
                .clicked()
            {
                state.source_filter = val.to_string();
                changed = true;
            }
        }
        if changed {
            state.refresh();
        }
    });
    ui.horizontal(|ui| {
        ui.label("filter");
        let resp = ui.text_edit_singleline(&mut state.query);
        if resp.changed() {
            state.refresh();
        }
    });
    if let Some(err) = &state.last_error {
        ui.small(format!("error: {err}"));
    }
    if state.items.is_empty() {
        ui.small("No splats found yet. Train a DIY scan or fetch a Marble world.");
    } else {
        egui::ScrollArea::vertical()
            .id_salt("library_scroll")
            .max_height(180.0)
            .show(ui, |ui| {
                for item in &state.items {
                    ui.horizontal(|ui| {
                        let tag = match item.source.as_str() {
                            "diy" => "[DIY]",
                            "marble" => "[MARBLE]",
                            _ => "[LOCAL]",
                        };
                        let col = if item.has_collider { " +glb" } else { "" };
                        ui.small(format!(
                            "{tag} {} ({}, {}{col})",
                            item.name,
                            item.format.to_ascii_uppercase(),
                            human_bytes(item.size_bytes),
                        ));
                        if ui.small_button("Load").clicked() {
                            load_path = Some(item.path.clone());
                        }
                        let busy = state.export_job.is_some();
                        if ui
                            .add_enabled(!busy, egui::Button::new("Blender").small())
                            .on_hover_text(
                                "Export to a .blend next to the splat (with the .glb collider \
                                 if there is one) and open it in Blender",
                            )
                            .clicked()
                        {
                            export_path = Some(item.path.clone());
                        }
                    });
                }
            });
    }
    if let Some(p) = export_path {
        state.start_blender_export(&p);
    }
    if let Some(s) = &state.export_status {
        ui.horizontal_wrapped(|ui| {
            if state.export_job.is_some() {
                ui.spinner();
            }
            ui.small(s);
        });
    }
    load_path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_summary_covers_success_exists_and_failure() {
        let ok = json!({"success": true, "output": "D:/w/room.blend", "seconds": 2.8,
            "opened": true, "objects": [{"kind": "collider"}, {"kind": "splat", "points": 4320000}]});
        let s = export_summary(&ok);
        assert!(
            s.contains("room.blend") && s.contains("4320000 splat points"),
            "{s}"
        );
        assert!(
            s.contains("with collider") && s.contains("opening Blender"),
            "{s}"
        );

        let exists = json!({"success": false, "error_type": "exists",
            "error": "D:/w/room.blend already exists (pass overwrite=true to replace it)"});
        assert!(export_summary(&exists).contains("delete it to export again"));

        let missing =
            json!({"success": false, "error_type": "unsupported", "error": "Blender not found"});
        assert_eq!(
            export_summary(&missing),
            "Blender export failed: Blender not found"
        );
    }
}
