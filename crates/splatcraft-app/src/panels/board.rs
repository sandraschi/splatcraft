//! Work board window (View > Work Board): the core `board` op drawn with
//! craft-biz-ui's kanban. Cards come from train jobs, World Labs submissions
//! and the library; drags call `board move`, which refuses automatic columns.

use craft_biz_ui::kanban::{self, Card, Column, Event};
use craft_biz_ui::theme::Tone;
use eframe::egui;
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub struct BoardState {
    pub open: bool,
    data: Option<Value>,
    job: Option<Receiver<Value>>,
    selected: Option<String>,
    message: String,
}

fn tone(column: &str) -> Tone {
    match column {
        "capture" => Tone::Neutral,
        "queued" => Tone::Info,
        "working" => Tone::Warn,
        "ready" => Tone::Ok,
        "edited" => Tone::Violet,
        "exported" => Tone::Teal,
        _ => Tone::Neutral,
    }
}

/// Columns and cards for the kanban widget from a `board get` reply.
pub(crate) fn to_widget(v: &Value) -> (Vec<Column>, Vec<Card>) {
    let columns = v["columns"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| {
                    let id = c["id"].as_str().unwrap_or_default();
                    Column::new(id, c["title"].as_str().unwrap_or(id), tone(id))
                })
                .collect()
        })
        .unwrap_or_default();
    let cards = v["cards"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| {
                    let kind = c["kind"].as_str().unwrap_or("");
                    let (key, accent) = match kind {
                        "train" => ("DIY", Tone::Accent),
                        "world" => ("World Labs", Tone::Info),
                        _ => ("Library", Tone::Neutral),
                    };
                    let mut meta = Vec::new();
                    if let Some(s) = c["source"].as_str() {
                        meta.push(s.to_string());
                    }
                    if c["has_collider"] == true {
                        meta.push("collider".to_string());
                    }
                    if let Some(s) = c["state"].as_str() {
                        meta.push(s.to_string());
                    }
                    Card {
                        id: c["id"].as_str().unwrap_or_default().to_string(),
                        column: c["column"].as_str().unwrap_or("ready").to_string(),
                        key: key.to_string(),
                        title: c["title"].as_str().unwrap_or("?").to_string(),
                        accent,
                        meta,
                        blocked: c["blocked"].as_str().map(str::to_string),
                        ..Card::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    (columns, cards)
}

/// What the app should do after the board was drawn.
pub enum BoardAction {
    OpenSplat(String),
}

impl BoardState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.reload("get");
        }
    }

    fn reload(&mut self, action: &str) {
        let action = action.to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if action == "refresh" {
                let _ = dispatch("board", &json!({"action": "refresh"}));
            }
            let v = dispatch("board", &json!({"action": "get"})).unwrap_or_else(|e| error_json(&e));
            let _ = tx.send(v);
        });
        self.job = Some(rx);
    }

    fn card(&self, id: &str) -> Option<Value> {
        self.data
            .as_ref()?
            .get("cards")?
            .as_array()?
            .iter()
            .find(|c| c["id"] == id)
            .cloned()
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<BoardAction> {
        if !self.open {
            return None;
        }
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(v) => {
                    self.job = None;
                    if v["success"] == false {
                        self.message =
                            format!("Board unavailable: {}", v["error"].as_str().unwrap_or("?"));
                    }
                    self.data = Some(v);
                }
                Err(TryRecvError::Disconnected) => self.job = None,
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(150))
                }
            }
        }
        let mut action = None;
        let mut open = self.open;
        egui::Window::new("Work Board")
            .open(&mut open)
            .default_size([1100.0, 560.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let busy = self.job.is_some();
                    if ui.add_enabled(!busy, egui::Button::new("Reload")).clicked() {
                        self.reload("get");
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Check World Labs"))
                        .on_hover_text("Asks World Labs for pending generations (status calls are free)")
                        .clicked()
                    {
                        self.reload("refresh");
                    }
                    if busy {
                        ui.spinner();
                    }
                    ui.label(
                        "Queued and Training / Generating follow the real state; drag finished cards between Capture, Ready, Edited and Exported.",
                    );
                });
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                if let Some(sel) = self.selected.clone().and_then(|id| self.card(&id)) {
                    ui.horizontal(|ui| {
                        ui.strong(sel["title"].as_str().unwrap_or("?"));
                        if let Some(b) = sel["blocked"].as_str() {
                            ui.label(format!("Blocked: {b}"));
                        }
                        let path = sel["path"].as_str().or_else(|| sel["output"].as_str());
                        if let Some(p) = path {
                            if ui.button("Open in viewport").clicked() {
                                action = Some(BoardAction::OpenSplat(p.to_string()));
                            }
                        }
                    });
                }
                ui.separator();
                let Some(v) = self.data.clone() else {
                    ui.label("Loading...");
                    return;
                };
                let (columns, cards) = to_widget(&v);
                let manual = |c: &Card, to: &str| -> Result<(), String> {
                    if !["capture", "ready", "edited", "exported"].contains(&to) {
                        return Err("this column follows the real state".into());
                    }
                    if c.blocked.is_some() {
                        return Err("blocked cards cannot move".into());
                    }
                    Ok(())
                };
                let events = egui::ScrollArea::horizontal()
                    .show(ui, |ui| {
                        kanban::Board::new("splat_work_board", &columns, &cards)
                            .add_buttons(false)
                            .rule(&manual)
                            .selected(self.selected.as_deref())
                            .show(ui)
                    })
                    .inner;
                for ev in events {
                    match ev {
                        Event::Moved { card, to, .. } => {
                            match dispatch("board", &json!({"action": "move", "card": card, "column": to})) {
                                Ok(_) => self.message.clear(),
                                Err(e) => self.message = format!("Not moved: {e}"),
                            }
                            self.reload("get");
                        }
                        Event::Refused { reason, .. } => self.message = format!("Not moved: {reason}"),
                        Event::Select(id) => self.selected = Some(id),
                        Event::Open(id) => {
                            self.selected = Some(id.clone());
                            if let Some(p) = self.card(&id).and_then(|c| {
                                c["path"].as_str().or_else(|| c["output"].as_str()).map(str::to_string)
                            }) {
                                action = Some(BoardAction::OpenSplat(p));
                            }
                        }
                        _ => {}
                    }
                }
            });
        self.open = open;
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_reply_maps_to_widget_cards() {
        let v = json!({
            "columns": [{"id": "working", "title": "Training / Generating"}, {"id": "ready", "title": "Ready"}],
            "cards": [
                {"id": "job:1", "kind": "train", "title": "plant", "column": "working", "state": "failed", "blocked": "job failed"},
                {"id": "lib:diy:x", "kind": "splat", "title": "x", "column": "ready", "source": "diy", "has_collider": true}
            ]
        });
        let (cols, cards) = to_widget(&v);
        assert_eq!(cols.len(), 2);
        assert_eq!(cards[0].key, "DIY");
        assert_eq!(cards[0].blocked.as_deref(), Some("job failed"));
        assert_eq!(
            cards[1].meta,
            vec!["diy".to_string(), "collider".to_string()]
        );
    }
}
