//! Marble Worlds panel: text/image/multi-image/video generation, list, get,
//! fetch, delete, live operation polling, and public community gallery browser.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use serde_json::{json, Map, Value};
use splatcraft_core::dispatch;

#[derive(Clone, Debug)]
pub struct CachedWorld {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct GalleryEntry {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub likes: u64,
    pub prompt: String,
    pub spz_url: Option<String>,
}

pub struct PollUpdate {
    pub done: bool,
    pub status_line: String,
    pub world_id: Option<String>,
}

pub struct WorldsPanelState {
    pub action: String,
    pub prompt: String,
    pub kind: String,
    pub model: String,
    pub url: String,
    pub file: String,
    pub media_asset_id: String,
    pub multi_images_raw: String,
    pub operation_id: String,
    pub world_id: String,
    pub dest: String,
    pub gallery_tag: String,
    pub gallery_query: String,
    pub confirm_spend: bool,
    pub confirm_delete: bool,
    pub cached_worlds: Vec<CachedWorld>,
    pub gallery_entries: Vec<GalleryEntry>,
    poll_rx: Option<Receiver<PollUpdate>>,
    poll_cancel: Option<Arc<AtomicBool>>,
    pub poll_status: Option<String>,
}

impl Default for WorldsPanelState {
    fn default() -> Self {
        Self {
            action: "ledger".to_string(),
            prompt: String::new(),
            kind: "text".to_string(),
            model: "marble-1.1".to_string(),
            url: String::new(),
            file: String::new(),
            media_asset_id: String::new(),
            multi_images_raw: String::new(),
            operation_id: String::new(),
            world_id: String::new(),
            dest: String::new(),
            gallery_tag: "curated".to_string(),
            gallery_query: String::new(),
            confirm_spend: false,
            confirm_delete: false,
            cached_worlds: Vec::new(),
            gallery_entries: Vec::new(),
            poll_rx: None,
            poll_cancel: None,
            poll_status: None,
        }
    }
}

pub enum WorldsUiEvent {
    None,
    /// Open Settings on the World Labs tab (API key, account check).
    OpenSettings,
    RunAction,
    QuickGet(String),
    QuickFetch(String),
    GalleryFetch {
        url: String,
        name: String,
    },
}

impl WorldsPanelState {
    /// Build the `dispatch("worlds", ...)` JSON args for the current form state.
    pub fn build_args(&self) -> Result<Value, String> {
        let action = self.action.trim();
        let mut args = Map::new();
        args.insert("action".to_string(), Value::String(action.to_string()));
        match action {
            "generate" => {
                if !self.prompt.trim().is_empty() {
                    args.insert(
                        "prompt".to_string(),
                        Value::String(self.prompt.trim().to_string()),
                    );
                }
                if !self.kind.trim().is_empty() {
                    args.insert(
                        "kind".to_string(),
                        Value::String(self.kind.trim().to_string()),
                    );
                }
                if !self.model.trim().is_empty() {
                    args.insert(
                        "model".to_string(),
                        Value::String(self.model.trim().to_string()),
                    );
                }
                if !self.url.trim().is_empty() {
                    args.insert(
                        "url".to_string(),
                        Value::String(self.url.trim().to_string()),
                    );
                }
                if !self.file.trim().is_empty() {
                    args.insert(
                        "file".to_string(),
                        Value::String(self.file.trim().to_string()),
                    );
                }
                if !self.media_asset_id.trim().is_empty() {
                    args.insert(
                        "media_asset_id".to_string(),
                        Value::String(self.media_asset_id.trim().to_string()),
                    );
                }
                if self.kind.trim() == "multi-image" && !self.multi_images_raw.trim().is_empty() {
                    let parsed: Value = serde_json::from_str(self.multi_images_raw.trim())
                        .map_err(|e| format!("multi_images must be valid JSON array: {e}"))?;
                    args.insert("multi_images".to_string(), parsed);
                }
                if self.confirm_spend {
                    args.insert("confirm_spend".to_string(), Value::Bool(true));
                }
            }
            "status" => {
                if !self.operation_id.trim().is_empty() {
                    args.insert(
                        "operation_id".to_string(),
                        Value::String(self.operation_id.trim().to_string()),
                    );
                }
            }
            "get" => {
                if !self.world_id.trim().is_empty() {
                    args.insert(
                        "world_id".to_string(),
                        Value::String(self.world_id.trim().to_string()),
                    );
                }
            }
            "delete" => {
                if !self.world_id.trim().is_empty() {
                    args.insert(
                        "world_id".to_string(),
                        Value::String(self.world_id.trim().to_string()),
                    );
                }
                if self.confirm_delete {
                    args.insert("confirm_delete".to_string(), Value::Bool(true));
                }
            }
            "fetch" => {
                if !self.dest.trim().is_empty() {
                    args.insert(
                        "dest".to_string(),
                        Value::String(self.dest.trim().to_string()),
                    );
                }
                if !self.operation_id.trim().is_empty() {
                    args.insert(
                        "operation_id".to_string(),
                        Value::String(self.operation_id.trim().to_string()),
                    );
                }
                if !self.world_id.trim().is_empty() {
                    args.insert(
                        "world_id".to_string(),
                        Value::String(self.world_id.trim().to_string()),
                    );
                }
            }
            "list" => {}
            "gallery" => {
                args.insert(
                    "tag".to_string(),
                    Value::String(self.gallery_tag.trim().to_string()),
                );
                if !self.gallery_query.trim().is_empty() {
                    args.insert(
                        "query".to_string(),
                        Value::String(self.gallery_query.trim().to_string()),
                    );
                }
            }
            _ => {}
        }
        Ok(Value::Object(args))
    }

    pub fn is_polling(&self) -> bool {
        self.poll_rx.is_some()
    }

    pub fn start_polling(&mut self) {
        let op_id = self.operation_id.trim().to_string();
        if op_id.is_empty() {
            self.poll_status = Some("enter an operation_id first".to_string());
            return;
        }
        self.cancel_polling();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        self.poll_rx = Some(rx);
        self.poll_cancel = Some(cancel);
        self.poll_status = Some(format!("Polling {op_id}..."));
        std::thread::spawn(move || {
            for attempt in 1..=120u32 {
                if cancel_bg.load(Ordering::Relaxed) {
                    let _ = tx.send(PollUpdate {
                        done: true,
                        status_line: "Polling cancelled.".to_string(),
                        world_id: None,
                    });
                    return;
                }
                match dispatch(
                    "worlds",
                    &json!({"action": "status", "operation_id": op_id}),
                ) {
                    Ok(v) => {
                        let done = v["done"].as_bool().unwrap_or(false);
                        let err = v["error"].as_str().map(str::to_string);
                        let prog = v["progress"].as_str().unwrap_or("working");
                        let wid = v["world_id"].as_str().map(str::to_string);
                        if let Some(e) = err {
                            let _ = tx.send(PollUpdate {
                                done: true,
                                status_line: format!("Operation error: {e}"),
                                world_id: wid,
                            });
                            return;
                        }
                        if done {
                            let _ = tx.send(PollUpdate {
                                done: true,
                                status_line: match &wid {
                                    Some(id) => format!("Done! world_id={id}"),
                                    None => "Operation finished.".to_string(),
                                },
                                world_id: wid,
                            });
                            return;
                        }
                        let _ = tx.send(PollUpdate {
                            done: false,
                            status_line: format!("Poll #{attempt}: {prog}"),
                            world_id: None,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(PollUpdate {
                            done: true,
                            status_line: format!("Poll failed: {e}"),
                            world_id: None,
                        });
                        return;
                    }
                }
                for _ in 0..50 {
                    if cancel_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            let _ = tx.send(PollUpdate {
                done: true,
                status_line: "Polling timed out after 10 minutes.".to_string(),
                world_id: None,
            });
        });
    }

    pub fn cancel_polling(&mut self) {
        if let Some(c) = self.poll_cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.poll_rx = None;
    }

    /// Drain any background poll messages without blocking the UI thread.
    pub fn tick_poll(&mut self) {
        let mut finish = false;
        if let Some(rx) = &self.poll_rx {
            loop {
                match rx.try_recv() {
                    Ok(u) => {
                        self.poll_status = Some(u.status_line);
                        if let Some(wid) = u.world_id {
                            self.world_id = wid;
                        }
                        if u.done {
                            finish = true;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finish = true;
                        break;
                    }
                }
            }
        }
        if finish {
            self.poll_rx = None;
            self.poll_cancel = None;
        }
    }

    /// Update cached world/gallery rows when a `list`, `gallery`, or `generate` call succeeds.
    pub fn ingest_result(&mut self, action: &str, value: &Value) {
        if action == "generate" {
            if let Some(op_id) = value.get("operation_id").and_then(Value::as_str) {
                self.operation_id = op_id.to_string();
            }
        }
        if action == "list" {
            let list = value
                .pointer("/worlds/worlds")
                .or_else(|| value.get("worlds"))
                .and_then(Value::as_array);
            if let Some(arr) = list {
                self.cached_worlds = arr
                    .iter()
                    .filter_map(|w| {
                        let id = w
                            .get("id")
                            .or_else(|| w.get("world_id"))
                            .and_then(Value::as_str)?
                            .to_string();
                        let name = w
                            .get("display_name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&id)
                            .to_string();
                        Some(CachedWorld { id, name })
                    })
                    .collect();
            }
        }
        if action == "gallery" {
            if let Some(arr) = value.get("entries").and_then(Value::as_array) {
                self.gallery_entries = arr
                    .iter()
                    .filter_map(|e| {
                        let id = e.get("id").and_then(Value::as_str)?.to_string();
                        let name = e
                            .get("display_name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&id)
                            .to_string();
                        let owner = e
                            .get("owner")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let likes = e.get("like_count").and_then(Value::as_u64).unwrap_or(0);
                        let prompt = e
                            .get("prompt")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let spz_url = e
                            .get("spz_urls")
                            .and_then(Value::as_array)
                            .and_then(|u| u.first())
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        Some(GalleryEntry {
                            id,
                            name,
                            owner,
                            likes,
                            prompt,
                            spz_url,
                        })
                    })
                    .collect();
            }
        }
        // Always disarm destructive/spend toggles after any dispatch.
        self.confirm_spend = false;
        self.confirm_delete = false;
    }

    pub fn fetch_args_for(world_id: &str, dest: &str) -> Value {
        let mut v = json!({"action": "fetch", "world_id": world_id});
        if !dest.trim().is_empty() {
            v["dest"] = Value::String(dest.trim().to_string());
        }
        v
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut WorldsPanelState) -> WorldsUiEvent {
    state.tick_poll();
    let mut event = WorldsUiEvent::None;
    ui.label(egui::RichText::new("Marble Worlds").strong());
    ui.small("Dry run by default. Spend and delete require explicit confirmation.");
    ui.horizontal(|ui| {
        ui.label("action");
        egui::ComboBox::from_id_salt("worlds_action")
            .selected_text(state.action.clone())
            .show_ui(ui, |ui| {
                for a in [
                    "ledger", "account", "credits", "list", "gallery", "get", "generate", "status",
                    "fetch", "delete",
                ] {
                    ui.selectable_value(&mut state.action, a.to_string(), a);
                }
            });
    });

    match state.action.as_str() {
        "generate" => {
            ui.horizontal(|ui| {
                ui.label("kind");
                egui::ComboBox::from_id_salt("worlds_kind")
                    .selected_text(state.kind.clone())
                    .show_ui(ui, |ui| {
                        for k in ["text", "image", "multi-image", "video"] {
                            ui.selectable_value(&mut state.kind, k.to_string(), k);
                        }
                    });
                ui.label("model");
                egui::ComboBox::from_id_salt("worlds_model")
                    .selected_text(state.model.clone())
                    .show_ui(ui, |ui| {
                        for m in ["marble-1.1", "marble-1.1-plus"] {
                            ui.selectable_value(&mut state.model, m.to_string(), m);
                        }
                    });
            });
            ui.label("prompt:");
            ui.text_edit_singleline(&mut state.prompt);
            if matches!(state.kind.as_str(), "image" | "video") {
                ui.label("https url (or local file / media_asset_id below):");
                ui.text_edit_singleline(&mut state.url);
                ui.label("local file:");
                ui.text_edit_singleline(&mut state.file);
                ui.label("or existing media_asset_id:");
                ui.text_edit_singleline(&mut state.media_asset_id);
            } else if state.kind == "multi-image" {
                ui.label("multi_images JSON ([{\"azimuth\":0,\"url\":\"https://...\"}, ...]):");
                ui.text_edit_multiline(&mut state.multi_images_raw);
            }
            ui.checkbox(
                &mut state.confirm_spend,
                "Confirm real API credit spend (~1500 cr)",
            );
        }
        "status" => {
            ui.horizontal(|ui| {
                ui.label("operation_id");
                ui.text_edit_singleline(&mut state.operation_id);
            });
            ui.horizontal(|ui| {
                if state.is_polling() {
                    if ui.small_button("Cancel polling").clicked() {
                        state.cancel_polling();
                    }
                } else if ui.small_button("Poll live (5s)").clicked() {
                    state.start_polling();
                }
            });
        }
        "gallery" => {
            ui.horizontal(|ui| {
                ui.label("tag");
                egui::ComboBox::from_id_salt("worlds_gallery_tag")
                    .selected_text(state.gallery_tag.clone())
                    .show_ui(ui, |ui| {
                        for t in [
                            "curated", "stylized", "realism", "interior", "hq", "fantasy", "sci-fi",
                        ] {
                            ui.selectable_value(&mut state.gallery_tag, t.to_string(), t);
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("search");
                ui.text_edit_singleline(&mut state.gallery_query);
            });
            ui.small("Public Marble community gallery (no API key or credits required).");
        }
        "get" => {
            ui.horizontal(|ui| {
                ui.label("world_id");
                ui.text_edit_singleline(&mut state.world_id);
            });
        }
        "delete" => {
            ui.horizontal(|ui| {
                ui.label("world_id");
                ui.text_edit_singleline(&mut state.world_id);
            });
            ui.checkbox(&mut state.confirm_delete, "Confirm permanent cloud delete");
        }
        "fetch" => {
            ui.horizontal(|ui| {
                ui.label("world_id");
                ui.text_edit_singleline(&mut state.world_id);
            });
            ui.horizontal(|ui| {
                ui.label("operation_id");
                ui.text_edit_singleline(&mut state.operation_id);
            });
            ui.horizontal(|ui| {
                ui.label("dest (blank = <data>/worlds)");
                ui.text_edit_singleline(&mut state.dest);
            });
        }
        _ => {}
    }

    if ui.button("Run worlds action").clicked() {
        event = WorldsUiEvent::RunAction;
    }

    if state.is_polling() {
        ui.add(
            egui::ProgressBar::new(0.5)
                .animate(true)
                .text(state.poll_status.as_deref().unwrap_or("Polling...")),
        );
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    } else if let Some(msg) = &state.poll_status {
        ui.small(msg);
    }

    if !state.gallery_entries.is_empty() {
        ui.separator();
        ui.small(format!(
            "Public Gallery ({} shown):",
            state.gallery_entries.len()
        ));
        let mut reuse_prompt: Option<String> = None;
        egui::ScrollArea::vertical()
            .id_salt("worlds_gallery_scroll")
            .max_height(150.0)
            .show(ui, |ui| {
                for g in &state.gallery_entries {
                    ui.horizontal(|ui| {
                        let by = if g.owner.is_empty() {
                            String::new()
                        } else {
                            format!(" by @{}", g.owner)
                        };
                        ui.small(format!("{}{by} ({} likes)", g.name, g.likes));
                        if !g.prompt.is_empty() && ui.small_button("Prompt").clicked() {
                            reuse_prompt = Some(g.prompt.clone());
                        }
                        if let Some(url) = &g.spz_url {
                            if ui.small_button("Fetch SPZ").clicked() {
                                event = WorldsUiEvent::GalleryFetch {
                                    url: url.clone(),
                                    name: g.id.clone(),
                                };
                            }
                        }
                    });
                }
            });
        if let Some(p) = reuse_prompt {
            state.prompt = p;
            state.action = "generate".to_string();
            state.kind = "text".to_string();
        }
    }

    if !state.cached_worlds.is_empty() {
        ui.separator();
        ui.small(format!("Listed worlds ({}):", state.cached_worlds.len()));
        egui::ScrollArea::vertical()
            .id_salt("worlds_cached_scroll")
            .max_height(120.0)
            .show(ui, |ui| {
                for w in &state.cached_worlds {
                    ui.horizontal(|ui| {
                        ui.small(&w.name);
                        if ui.small_button("Get").clicked() {
                            event = WorldsUiEvent::QuickGet(w.id.clone());
                        }
                        if ui.small_button("Fetch").clicked() {
                            event = WorldsUiEvent::QuickFetch(w.id.clone());
                        }
                    });
                }
            });
    }

    ui.horizontal(|ui| {
        ui.small("API key and credit balance:");
        if ui.small_button("Settings > World Labs...").clicked() {
            event = WorldsUiEvent::OpenSettings;
        }
    });
    event
}
