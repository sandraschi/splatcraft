//! First-run wizard (shown at start until finished; Help > Welcome Wizard
//! re-runs it) and the Diagnostics window (Help > Diagnostics). Both read the
//! core `diagnostics` op; the wizard's "done" flag is the `onboarding_done`
//! setting. Skipping hides the wizard for this session only.

use eframe::egui;
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::settings::Tab as SettingsTab;

pub enum WizardAction {
    OpenSettings(SettingsTab),
    OpenSplat(String),
}

const STEPS: &[&str] = &[
    "Welcome",
    "DIY engines",
    "World Labs",
    "Local LLM",
    "First splat",
];

fn run_diag(online: bool) -> Receiver<Value> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let v =
            dispatch("diagnostics", &json!({"online": online})).unwrap_or_else(|e| error_json(&e));
        let _ = tx.send(v);
    });
    rx
}

fn poll(job: &mut Option<Receiver<Value>>, slot: &mut Option<Value>, ctx: &egui::Context) {
    if let Some(rx) = job {
        match rx.try_recv() {
            Ok(v) => {
                *slot = Some(v);
                *job = None;
            }
            Err(TryRecvError::Disconnected) => *job = None,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150))
            }
        }
    }
}

/// True when the wizard should open at start: not finished and not skipped.
pub fn wizard_due() -> bool {
    dispatch("settings", &json!({"action": "get"}))
        .map(|v| v["stored"]["onboarding_done"] != true)
        .unwrap_or(true)
}

#[derive(Default)]
pub struct Wizard {
    pub open: bool,
    step: usize,
    diag: Option<Value>,
    job: Option<Receiver<Value>>,
    message: String,
}

impl Wizard {
    pub fn start(&mut self) {
        self.open = true;
        self.step = 0;
        self.message.clear();
        self.job = Some(run_diag(true));
    }

    fn finish(&mut self) {
        match dispatch(
            "settings",
            &json!({"action": "set", "onboarding_done": true}),
        ) {
            Ok(_) => self.open = false,
            Err(e) => self.message = format!("Could not save: {e}"),
        }
    }

    /// `gpu`: adapter name and backend, when the viewport has one.
    pub fn show(&mut self, ctx: &egui::Context, gpu: Option<&str>) -> Option<WizardAction> {
        if !self.open {
            return None;
        }
        poll(&mut self.job, &mut self.diag, ctx);
        let mut action = None;
        let mut open = true;
        egui::Window::new("Welcome to splatcraft")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, s) in STEPS.iter().enumerate() {
                        let _ = ui.selectable_label(self.step == i, format!("{}. {s}", i + 1));
                    }
                });
                ui.separator();
                let d = self.diag.clone().unwrap_or(Value::Null);
                match self.step {
                    0 => {
                        ui.heading("Welcome");
                        ui.label("splatcraft makes, edits, views and hands over Gaussian splats. This wizard checks your computer and points you at the optional parts. Every step can be skipped and changed later in Settings.");
                        ui.add_space(6.0);
                        match gpu {
                            Some(g) => ui.label(format!("Graphics: {g}")),
                            None => ui.label("Graphics: no GPU adapter yet (the viewport starts with the first splat)."),
                        };
                    }
                    1 => {
                        ui.heading("DIY engines (free, local)");
                        ui.label("Video or photos become a splat with ffmpeg, COLMAP and Brush on your GPU. None is required to view or edit splats.");
                        if let Some(e) = d.get("engines") {
                            ui.label(format!(
                                "Found {} of {} engines.",
                                e["up"].as_u64().unwrap_or(0),
                                e["total"].as_u64().unwrap_or(0)
                            ));
                            if let Some(m) = e["missing"].as_array().filter(|m| !m.is_empty()) {
                                let names: Vec<&str> = m.iter().filter_map(Value::as_str).collect();
                                ui.label(format!("Missing (all optional): {}", names.join(", ")));
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Checking...");
                            });
                        }
                        if ui.button("Open Settings > DIY Engines").clicked() {
                            action = Some(WizardAction::OpenSettings(SettingsTab::Engines));
                        }
                    }
                    2 => {
                        ui.heading("World Labs (optional, paid)");
                        ui.label("World Labs Marble makes whole worlds from text, images or video. It needs a World Labs account with API credits. Every generation is a dry run until you confirm the spend.");
                        let set = d["worldlabs"]["key_set"] == true;
                        ui.label(if set { "A World Labs key is set." } else { "No World Labs key set (fine if you only use DIY)." });
                        if let Some(c) = d["worldlabs"]["credits"]["remaining_credits"].as_f64() {
                            ui.label(format!("Remaining API credits: {c:.0}"));
                        }
                        if ui.button("Open Settings > World Labs").clicked() {
                            action = Some(WizardAction::OpenSettings(SettingsTab::WorldLabs));
                        }
                    }
                    3 => {
                        ui.heading("Local LLM (optional)");
                        ui.label("The chat (Ctrl+J) answers questions about your splats and runs splatcraft for you. It uses a local model (Ollama or LM Studio) or a cloud key, picked in Settings > LLM. Agents can also drive splatcraft through its MCP server.");
                        match d["llm"].as_array() {
                            Some(rts) => {
                                for r in rts {
                                    let name = r["runtime"].as_str().unwrap_or("?");
                                    if r["reachable"] == true {
                                        let n = r["models"].as_array().map_or(0, Vec::len);
                                        ui.label(format!("{name}: running, {n} models installed"));
                                    } else {
                                        ui.label(format!("{name}: not running"));
                                    }
                                }
                            }
                            None => {
                                ui.label("Checking...");
                            }
                        }
                    }
                    _ => {
                        ui.heading("Your first splat");
                        ui.label("Open one of your own (File > Open), or make a small synthetic sample to try the viewport and the edit tools. The sample is generated, not a real capture, and is named so.");
                        if ui.button("Make and open a synthetic sample").clicked() {
                            match sample() {
                                Ok(p) => action = Some(WizardAction::OpenSplat(p)),
                                Err(e) => self.message = format!("Could not make the sample: {e}"),
                            }
                        }
                    }
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.step > 0, egui::Button::new("Back")).clicked() {
                        self.step -= 1;
                    }
                    if self.step + 1 < STEPS.len() {
                        if ui.button("Next").clicked() {
                            self.step += 1;
                        }
                    } else if ui.button("Finish").clicked() {
                        self.finish();
                    }
                    if ui.button("Skip for now").on_hover_text("The wizard comes back next start until you finish it").clicked() {
                        self.open = false;
                    }
                });
            });
        if !open {
            self.open = false;
        }
        action
    }
}

/// Writes `<data>/samples/sample-synthetic.ply` (once) and returns its path.
fn sample() -> Result<String, String> {
    let st = dispatch("settings", &json!({"action": "get"})).map_err(|e| e.to_string())?;
    let data = std::path::Path::new(st["path"].as_str().unwrap_or("settings.json"))
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let dir = data.join("samples");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("sample-synthetic.ply");
    if !p.is_file() {
        dispatch(
            "synth",
            &json!({"path": p.to_string_lossy(), "count": 60000, "sh_degree": 1, "seed": 7}),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(p.to_string_lossy().into_owned())
}

#[derive(Default)]
pub struct Diagnostics {
    pub open: bool,
    report: Option<Value>,
    job: Option<Receiver<Value>>,
}

impl Diagnostics {
    pub fn open_now(&mut self) {
        self.open = true;
        self.job = Some(run_diag(false));
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        poll(&mut self.job, &mut self.report, ctx);
        let mut open = self.open;
        egui::Window::new("Diagnostics")
            .open(&mut open)
            .default_size([640.0, 520.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let busy = self.job.is_some();
                    if ui.add_enabled(!busy, egui::Button::new("Run again")).clicked() {
                        self.job = Some(run_diag(false));
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Online checks"))
                        .on_hover_text("Also asks World Labs for the account (free) and looks for Ollama and LM Studio")
                        .clicked()
                    {
                        self.job = Some(run_diag(true));
                    }
                    if busy {
                        ui.spinner();
                    }
                    if let Some(r) = &self.report {
                        if ui.button("Copy report").on_hover_text("No key values are in the report").clicked() {
                            ctx.copy_text(serde_json::to_string_pretty(r).unwrap_or_default());
                        }
                    }
                });
                ui.separator();
                let Some(r) = self.report.clone() else {
                    ui.label("Running...");
                    return;
                };
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(format!(
                        "splatcraft {} on {} {}",
                        r["version"].as_str().unwrap_or("?"),
                        r["os"].as_str().unwrap_or("?"),
                        r["arch"].as_str().unwrap_or("?")
                    ));
                    ui.label(format!("Data folder: {}", r["data_dir"].as_str().unwrap_or("?")));
                    ui.label(format!(
                        "Engines: {} of {} found",
                        r["engines"]["up"].as_u64().unwrap_or(0),
                        r["engines"]["total"].as_u64().unwrap_or(0)
                    ));
                    for s in r["secrets"]["secrets"].as_array().cloned().unwrap_or_default() {
                        ui.label(format!(
                            "Key {}: {}",
                            s["name"].as_str().unwrap_or("?"),
                            if s["set"] == true { "set" } else { "not set" }
                        ));
                    }
                    ui.label(format!(
                        "Asset server: {}",
                        if r["asset_server"]["running"] == true { "on" } else { "off" }
                    ));
                    if let Some(w) = r.get("worldlabs") {
                        let reach = match w["api_reachable"].as_bool() {
                            Some(true) => "reachable",
                            Some(false) => "not reachable",
                            None => "not checked (no key)",
                        };
                        ui.label(format!("World Labs: {reach}"));
                    }
                    for l in r["llm"].as_array().cloned().unwrap_or_default() {
                        ui.label(format!(
                            "{}: {}",
                            l["runtime"].as_str().unwrap_or("?"),
                            if l["reachable"] == true { "running" } else { "not running" }
                        ));
                    }
                    for (title, key) in [("Asset server log", "serve"), ("Last job log", "last_job")] {
                        let lines = r["logs"][key].as_array().cloned().unwrap_or_default();
                        if !lines.is_empty() {
                            ui.add_space(6.0);
                            ui.strong(title);
                            for l in lines {
                                ui.monospace(l.as_str().unwrap_or(""));
                            }
                        }
                    }
                });
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pixel test (Linux goldens): the engines step with pinned data, light skin.
    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_wizard_engines_light() {
        use craft_biz_ui::skins::{self, SkinState};
        let mut skin = SkinState {
            app: "splatcraft-test".to_string(),
            ..SkinState::default()
        };
        skin.skin = skins::SkinId::DaylightStudio;
        skin.decor = skin.skin.recommended_decor();
        skin.backdrop = skins::BackdropStyle::Solid;
        skin.animate_backdrop = false;
        let mut w = Wizard {
            open: true,
            step: 1,
            diag: Some(json!({"engines": {"up": 7, "total": 12,
                "missing": ["nerfstudio", "glomap", "splat-transform", "sharp", "xrcraft"]}})),
            ..Wizard::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(760.0, 520.0))
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                skin.apply_to_ctx(&ctx);
                let _ = w.show(&ctx, Some("NVIDIA GeForce RTX 4090 (Vulkan)"));
            });
        harness.run_steps(10);
        harness.snapshot("wizard_engines_light");
    }
}
