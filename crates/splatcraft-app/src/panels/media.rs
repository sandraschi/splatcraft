//! Media Sources panel: Paintings collection and Plex server for World Labs generation.
//!
//! Calls `dispatch("paintings", ...)` and `dispatch("plex", ...)`. Both default
//! to dry-run for generation; spend toggles automatically disarm after each call.

use eframe::egui;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaTab {
    Paintings,
    Plex,
}

#[derive(Clone, Debug)]
pub struct PlexLibEntry {
    pub section: String,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct PlexItemEntry {
    pub rating_key: String,
    pub title: String,
}

pub struct MediaPanelState {
    pub tab: MediaTab,
    // Paintings
    pub paintings_root: String,
    pub paintings_artist: String,
    pub painting_rel: String,
    pub painting_prompt: String,
    pub painting_model: String,
    pub painting_confirm_spend: bool,
    pub cached_paintings: Vec<String>,
    // Plex
    pub plex_url: String,
    pub plex_section: String,
    pub plex_rating_key: String,
    pub plex_start_secs: String,
    pub plex_seconds: String,
    pub plex_confirm_spend: bool,
    pub cached_libs: Vec<PlexLibEntry>,
    pub cached_items: Vec<PlexItemEntry>,
}

impl Default for MediaPanelState {
    fn default() -> Self {
        Self {
            tab: MediaTab::Paintings,
            paintings_root: String::new(),
            paintings_artist: String::new(),
            painting_rel: String::new(),
            painting_prompt: String::new(),
            painting_model: "marble-1.1".to_string(),
            painting_confirm_spend: false,
            cached_paintings: Vec::new(),
            plex_url: String::new(),
            plex_section: String::new(),
            plex_rating_key: String::new(),
            plex_start_secs: "0".to_string(),
            plex_seconds: "20".to_string(),
            plex_confirm_spend: false,
            cached_libs: Vec::new(),
            cached_items: Vec::new(),
        }
    }
}

pub enum MediaUiEvent {
    None,
    Dispatch { op: &'static str, args: Value },
}

impl MediaPanelState {
    pub fn ingest_result(&mut self, op: &str, value: &Value) {
        if op == "paintings" {
            if let Some(artists) = value.get("artists").and_then(Value::as_array) {
                let mut files = Vec::new();
                for a in artists {
                    if let Some(arr) = a.get("files").and_then(Value::as_array) {
                        for f in arr {
                            if let Some(s) = f.as_str() {
                                files.push(s.to_string());
                            }
                        }
                    }
                }
                self.cached_paintings = files;
            }
            self.painting_confirm_spend = false;
        } else if op == "plex" {
            if let Some(libs) = value.get("libraries").and_then(Value::as_array) {
                self.cached_libs = libs
                    .iter()
                    .filter_map(|l| {
                        Some(PlexLibEntry {
                            section: l["section"].as_str()?.to_string(),
                            title: l["title"].as_str().unwrap_or("").to_string(),
                        })
                    })
                    .collect();
            }
            if let Some(items) = value.get("items").and_then(Value::as_array) {
                self.cached_items = items
                    .iter()
                    .filter_map(|i| {
                        Some(PlexItemEntry {
                            rating_key: i["rating_key"].as_str()?.to_string(),
                            title: i["title"].as_str().unwrap_or("").to_string(),
                        })
                    })
                    .collect();
            }
            self.plex_confirm_spend = false;
        }
    }

    pub fn disarm(&mut self) {
        self.painting_confirm_spend = false;
        self.plex_confirm_spend = false;
    }

    fn paintings_base(&self, action: &str) -> Value {
        let mut v = json!({"action": action});
        if !self.paintings_root.trim().is_empty() {
            v["root"] = Value::String(self.paintings_root.trim().to_string());
        }
        v
    }

    fn plex_base(&self, action: &str) -> Value {
        let mut v = json!({"action": action});
        if !self.plex_url.trim().is_empty() {
            v["url"] = Value::String(self.plex_url.trim().to_string());
        }
        v
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut MediaPanelState) -> MediaUiEvent {
    let mut ev = MediaUiEvent::None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Media Sources").strong());
        ui.selectable_value(&mut state.tab, MediaTab::Paintings, "Paintings");
        ui.selectable_value(&mut state.tab, MediaTab::Plex, "Plex");
    });

    match state.tab {
        MediaTab::Paintings => {
            ui.small(
                "Folder layout: <root>/<artist>/<title>.<jpg|png|webp> (or SPLATCRAFT_PAINTINGS_DIR).",
            );
            ui.horizontal(|ui| {
                ui.label("root");
                ui.text_edit_singleline(&mut state.paintings_root);
            });
            ui.horizontal(|ui| {
                ui.label("artist filter");
                ui.text_edit_singleline(&mut state.paintings_artist);
                if ui.small_button("List").clicked() {
                    let mut a = state.paintings_base("list");
                    if !state.paintings_artist.trim().is_empty() {
                        a["artist"] = Value::String(state.paintings_artist.trim().to_string());
                    }
                    ev = MediaUiEvent::Dispatch {
                        op: "paintings",
                        args: a,
                    };
                }
            });
            if !state.cached_paintings.is_empty() {
                egui::ScrollArea::vertical()
                    .id_salt("paintings_scroll")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for rel in &state.cached_paintings {
                            if ui
                                .selectable_label(state.painting_rel == *rel, rel)
                                .clicked()
                            {
                                state.painting_rel = rel.clone();
                            }
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.label("painting");
                ui.text_edit_singleline(&mut state.painting_rel);
            });
            ui.horizontal(|ui| {
                ui.label("extra prompt");
                ui.text_edit_singleline(&mut state.painting_prompt);
            });
            ui.horizontal(|ui| {
                ui.label("model");
                egui::ComboBox::from_id_salt("painting_model")
                    .selected_text(state.painting_model.clone())
                    .show_ui(ui, |ui| {
                        for m in ["marble-1.1", "marble-1.1-plus"] {
                            ui.selectable_value(&mut state.painting_model, m.to_string(), m);
                        }
                    });
            });
            ui.checkbox(
                &mut state.painting_confirm_spend,
                "Confirm real API credit spend (~1500 cr)",
            );
            if ui.button("Generate from painting").clicked() {
                let mut a = state.paintings_base("generate");
                a["path"] = Value::String(state.painting_rel.trim().to_string());
                a["model"] = Value::String(state.painting_model.clone());
                a["confirm_spend"] = Value::Bool(state.painting_confirm_spend);
                if !state.painting_prompt.trim().is_empty() {
                    a["prompt"] = Value::String(state.painting_prompt.trim().to_string());
                }
                ev = MediaUiEvent::Dispatch {
                    op: "paintings",
                    args: a,
                };
            }
        }
        MediaTab::Plex => {
            ui.small("Token: `splatcraft-cli secret set plex` or PLEX_TOKEN env var.");
            ui.horizontal(|ui| {
                ui.label("url");
                ui.text_edit_singleline(&mut state.plex_url);
            });
            ui.horizontal(|ui| {
                if ui.small_button("Status").clicked() {
                    ev = MediaUiEvent::Dispatch {
                        op: "plex",
                        args: state.plex_base("status"),
                    };
                }
                if ui.small_button("Libraries").clicked() {
                    ev = MediaUiEvent::Dispatch {
                        op: "plex",
                        args: state.plex_base("libraries"),
                    };
                }
            });
            if !state.cached_libs.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for lib in &state.cached_libs {
                        if ui
                            .small_button(format!("{} ({})", lib.title, lib.section))
                            .clicked()
                        {
                            state.plex_section = lib.section.clone();
                            let mut a = state.plex_base("browse");
                            a["section"] = Value::String(lib.section.clone());
                            ev = MediaUiEvent::Dispatch {
                                op: "plex",
                                args: a,
                            };
                        }
                    }
                });
            }
            if !state.cached_items.is_empty() {
                egui::ScrollArea::vertical()
                    .id_salt("plex_items_scroll")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for item in &state.cached_items {
                            let label = format!("[{}] {}", item.rating_key, item.title);
                            if ui
                                .selectable_label(state.plex_rating_key == item.rating_key, label)
                                .clicked()
                            {
                                state.plex_rating_key = item.rating_key.clone();
                            }
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.label("rating_key");
                ui.text_edit_singleline(&mut state.plex_rating_key);
            });
            ui.horizontal(|ui| {
                ui.label("start (s)");
                ui.add(egui::TextEdit::singleline(&mut state.plex_start_secs).desired_width(50.0));
                ui.label("length (1-60s)");
                ui.add(egui::TextEdit::singleline(&mut state.plex_seconds).desired_width(50.0));
            });
            ui.checkbox(
                &mut state.plex_confirm_spend,
                "Confirm real API credit spend (~1500 cr)",
            );
            ui.horizontal(|ui| {
                let start: u64 = state.plex_start_secs.trim().parse().unwrap_or(0);
                let secs: u64 = state.plex_seconds.trim().parse().unwrap_or(20);
                if ui.button("Cut clip (free)").clicked() {
                    let mut a = state.plex_base("clip");
                    a["rating_key"] = Value::String(state.plex_rating_key.trim().to_string());
                    a["start_secs"] = json!(start);
                    a["seconds"] = json!(secs);
                    ev = MediaUiEvent::Dispatch {
                        op: "plex",
                        args: a,
                    };
                }
                if ui.button("Clip + Generate").clicked() {
                    let mut a = state.plex_base("generate");
                    a["rating_key"] = Value::String(state.plex_rating_key.trim().to_string());
                    a["start_secs"] = json!(start);
                    a["seconds"] = json!(secs);
                    a["confirm_spend"] = Value::Bool(state.plex_confirm_spend);
                    ev = MediaUiEvent::Dispatch {
                        op: "plex",
                        args: a,
                    };
                }
            });
        }
    }

    ev
}
