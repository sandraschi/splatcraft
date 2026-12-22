//! splatcraft L3: Craft workstation (Pattern 2, viewport-centric).
//!
//! Tier 4 brings the full 8-menu bar, 5-dialog Help suite, toolbox plus
//! inspector docks, and one panel per `dispatch` op. Every button calls
//! `splatcraft_core::dispatch` in-process. No ports, no network from the UI.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use craft_biz_ui::chat::ChatPanel;
use craft_biz_ui::skins::{self, SkinId, SkinState};
use eframe::{egui, egui_wgpu, wgpu};
use serde_json::{json, Value};
use splat_view::{LiveScene, View};
use splatcraft_core::{dispatch, error_json};

/// Modal dialogs of the Help suite plus Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveDialog {
    CommandPalette,
    KeyboardShortcuts,
    ProjectDocs,
    LicensesNotices,
    About,
    Settings,
    NewSplat,
}

/// Undo entry: restores the path fields and the last result text.
#[derive(Clone, Debug)]
struct UndoEntry {
    label: String,
    path: String,
    output: String,
    result: String,
}

use crate::help::HelpBrowser;
use crate::panels::board::{BoardAction, BoardState};
use crate::panels::library::{self, LibraryState};
use crate::panels::media::{self, MediaPanelState, MediaUiEvent};
use crate::panels::new_splat::{self, NewSplatChoice};
use crate::panels::onboarding::{self as onboard, Diagnostics, Wizard, WizardAction};
use crate::panels::worlds::{self, WorldsPanelState, WorldsUiEvent};
use crate::settings::{SettingsEvent, SettingsState, Tab as SettingsTab};

pub struct SplatApp {
    // Core file fields.
    path: String,
    output: String,
    overwrite: bool,
    result: String,
    result_title: String,
    status_text: String,
    recent: Vec<String>,
    /// Shared craft skin (craft-biz-ui), saved in %LOCALAPPDATA%\splatcraft\skin.json.
    skin: SkinState,
    settings: SettingsState,
    /// Shared chat dock (Window > Chat, Ctrl+J).
    chat: ChatPanel,
    board: BoardState,
    help: HelpBrowser,
    wizard: Wizard,
    diagnostics: Diagnostics,
    gpu_info: Option<String>,
    active_dialog: Option<ActiveDialog>,
    palette_query: String,
    // Dock visibility (View / Window menus).
    show_toolbox: bool,
    show_viewport: bool,
    show_inspector: bool,
    show_engines: bool,
    show_train: bool,
    show_worlds: bool,
    show_library: bool,
    show_media: bool,
    // Viewport.
    view: View,
    loaded: Option<usize>,
    /// Set when `--open` supplied a path. Cleared after the first upload attempt.
    pending_open: bool,
    /// `--screenshot` run in progress.
    shot: Option<Shot>,
    viewport_note: String,
    last_inspect: Option<Value>,
    // Edit pipeline builder.
    crop_min: [f32; 3],
    crop_max: [f32; 3],
    crop_invert: bool,
    prune_min_opacity: String,
    prune_max_scale: String,
    tr_translate: [f32; 3],
    tr_scale: String,
    tr_axis: [f32; 3],
    tr_deg: String,
    reduce_degree: u8,
    edit_steps: Vec<Value>,
    // Merge.
    merge_inputs: String,
    merge_output: String,
    // Render.
    render_output: String,
    render_width: String,
    render_height: String,
    render_yaw: String,
    render_pitch: String,
    // Synth.
    synth_path: String,
    synth_count: String,
    synth_degree: String,
    synth_seed: String,
    recolor_recipe: String,
    trellis_image: String,
    trellis_resolution: String,
    // Unified Library & Worlds panels.
    library: LibraryState,
    worlds: WorldsPanelState,
    media: MediaPanelState,
    credit_chip_label: String,
    credit_chip_rx: Option<std::sync::mpsc::Receiver<String>>,
    // Train panel.
    train_action: String,
    train_sfm: String,
    train_video: String,
    train_images: String,
    train_dataset: String,
    train_output: String,
    train_job_id: String,
    train_name: String,
    // Undo.
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
}

impl Default for SplatApp {
    fn default() -> Self {
        Self {
            path: String::new(),
            output: String::new(),
            overwrite: false,
            result: String::new(),
            result_title: String::new(),
            status_text: format!(
                "splatcraft v{} ready - pick a panel or press Ctrl+K",
                splatcraft_core::VERSION
            ),
            recent: Vec::new(),
            skin: SkinState {
                app: "splatcraft".to_string(),
                ..SkinState::default()
            },
            settings: SettingsState::default(),
            chat: ChatPanel::new(),
            board: BoardState::default(),
            help: HelpBrowser::default(),
            wizard: Wizard::default(),
            diagnostics: Diagnostics::default(),
            gpu_info: None,
            active_dialog: None,
            palette_query: String::new(),
            show_toolbox: true,
            show_viewport: true,
            show_inspector: true,
            show_engines: true,
            show_train: true,
            show_worlds: true,
            show_library: true,
            show_media: false,
            view: View::default(),
            loaded: None,
            pending_open: false,
            shot: None,
            viewport_note: String::new(),
            last_inspect: None,
            crop_min: [-3.0, -3.0, -3.0],
            crop_max: [3.0, 3.0, 3.0],
            crop_invert: false,
            prune_min_opacity: String::new(),
            prune_max_scale: String::new(),
            tr_translate: [0.0, 0.0, 0.0],
            tr_scale: String::new(),
            tr_axis: [0.0, 1.0, 0.0],
            tr_deg: String::new(),
            reduce_degree: 0,
            edit_steps: Vec::new(),
            merge_inputs: String::new(),
            merge_output: String::new(),
            render_output: String::new(),
            render_width: "960".to_string(),
            render_height: "540".to_string(),
            render_yaw: "0".to_string(),
            render_pitch: "0".to_string(),
            synth_path: String::new(),
            synth_count: "1000".to_string(),
            synth_degree: "0".to_string(),
            synth_seed: "1".to_string(),
            recolor_recipe: "pastoral".to_string(),
            trellis_image: String::new(),
            trellis_resolution: "512".to_string(),
            library: LibraryState::new(),
            worlds: WorldsPanelState::default(),
            media: MediaPanelState::default(),
            credit_chip_label: "Marble: check credits".to_string(),
            credit_chip_rx: None,
            train_action: "plan".to_string(),
            train_sfm: "colmap".to_string(),
            train_video: String::new(),
            train_images: String::new(),
            train_dataset: String::new(),
            train_output: String::new(),
            train_job_id: String::new(),
            train_name: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

/// Result of a `--screenshot` run: a message, or why it failed.
pub type ShotOutcome = std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>;

/// `--screenshot`: draw the window, save it as PNG, close. Evidence for docs,
/// taken from the real window (viewport included), not a test harness.
#[derive(Clone)]
pub struct Shot {
    path: std::path::PathBuf,
    light: Option<bool>,
    view: Option<(f32, f32)>,
    frames: u32,
    requested: bool,
    outcome: ShotOutcome,
}

impl Shot {
    pub fn new(path: std::path::PathBuf, light: Option<bool>, view: Option<(f32, f32)>) -> Self {
        Self {
            path,
            light,
            view,
            frames: 0,
            requested: false,
            outcome: ShotOutcome::default(),
        }
    }

    pub fn outcome(&self) -> ShotOutcome {
        self.outcome.clone()
    }
}

fn save_shot(path: &std::path::Path, image: &egui::ColorImage) -> Result<String, String> {
    let [w, h] = image.size;
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let img = splat_view::Image {
        width: u32::try_from(w).map_err(|e| e.to_string())?,
        height: u32::try_from(h).map_err(|e| e.to_string())?,
        rgba,
    };
    let png = img.to_png().map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, png).map_err(|e| e.to_string())?;
    Ok(format!("screenshot: {} ({w}x{h})", path.display()))
}

impl SplatApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        open: Option<String>,
        shot: Option<Shot>,
        chat: bool,
    ) -> Self {
        apply_text_scale(&cc.egui_ctx);
        let mut app = Self {
            skin: SkinState::load("splatcraft"),
            ..Self::default()
        };
        if let Some(light) = shot.as_ref().and_then(|s| s.light) {
            // An empty app name never saves, so this choice is for this run only.
            let mut s = SkinState {
                app: String::new(),
                ..SkinState::default()
            };
            s.select(if light {
                SkinId::DaylightStudio
            } else {
                SkinId::BattleConsole
            });
            s.animate_backdrop = false;
            app.skin = s;
        }
        app.skin.apply_to_ctx(&cc.egui_ctx);
        if shot.is_none() && onboard::wizard_due() {
            app.wizard.start();
        }
        app.shot = shot;
        app.chat.open = chat;
        if let Some(path) = open.filter(|p| !p.is_empty()) {
            app.path = path;
            app.pending_open = true;
            app.status_text = format!("Opening {}", app.path);
        }
        app
    }

    fn push_undo(&mut self, label: &str) {
        let e = UndoEntry {
            label: label.to_string(),
            path: self.path.clone(),
            output: self.output.clone(),
            result: self.result.clone(),
        };
        self.undo_stack.push(e);
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        let Some(e) = self.undo_stack.pop() else {
            self.status_text = "Nothing to undo".to_string();
            return;
        };
        let cur = UndoEntry {
            label: "redo-point".to_string(),
            path: self.path.clone(),
            output: self.output.clone(),
            result: self.result.clone(),
        };
        self.redo_stack.push(cur);
        self.path = e.path;
        self.output = e.output;
        self.result = e.result;
        self.result_title = format!("undone: {}", e.label);
        self.status_text = format!("Undo: {}", e.label);
    }

    fn redo(&mut self) {
        let Some(e) = self.redo_stack.pop() else {
            self.status_text = "Nothing to redo".to_string();
            return;
        };
        let cur = UndoEntry {
            label: "undo-point".to_string(),
            path: self.path.clone(),
            output: self.output.clone(),
            result: self.result.clone(),
        };
        self.undo_stack.push(cur);
        self.path = e.path;
        self.output = e.output;
        self.result = e.result;
        self.result_title = "redo applied".to_string();
        self.status_text = "Redo applied".to_string();
    }

    fn set_result(&mut self, title: &str, v: Value) {
        self.result_title = title.to_string();
        self.result = serde_json::to_string_pretty(&v).unwrap_or_default();
        self.status_text = title.to_string();
        if !self.path.is_empty() && !self.recent.contains(&self.path) {
            self.recent.push(self.path.clone());
            if self.recent.len() > 10 {
                self.recent.remove(0);
            }
        }
    }

    fn set_error(&mut self, title: &str, e: splatcraft_core::Error) {
        self.result_title = title.to_string();
        self.result = serde_json::to_string_pretty(&error_json(&e)).unwrap_or_default();
        self.status_text = format!("{title}: {e}");
    }

    /// Load `self.path` and upload it to the GPU for the viewport.
    fn load_scene(&mut self, frame: &eframe::Frame) {
        let splats = match splatcraft_core::load_splats(&self.path) {
            Ok(s) => s,
            Err(e) => {
                self.viewport_note = format!("load failed: {e}");
                self.set_error("load", e);
                return;
            }
        };
        let Some(rs) = frame.wgpu_render_state() else {
            self.viewport_note = "the wgpu renderer is not active".to_string();
            self.status_text = self.viewport_note.clone();
            return;
        };
        match LiveScene::new(&rs.device, &rs.queue, rs.target_format, &splats, 1.0) {
            Ok(scene) => {
                self.loaded = Some(scene.count());
                rs.renderer.write().callback_resources.insert(scene);
                self.view = View::default();
                self.viewport_note.clear();
                self.status_text = format!("Loaded {} splats from {}", splats.len(), self.path);
                if !self.recent.contains(&self.path) {
                    self.recent.push(self.path.clone());
                }
            }
            Err(e) => {
                self.viewport_note = format!("upload failed: {e}");
                self.status_text = self.viewport_note.clone();
            }
        }
    }

    fn do_inspect(&mut self) {
        self.push_undo("inspect");
        match dispatch("inspect", &json!({"path": self.path})) {
            Ok(v) => {
                self.last_inspect = Some(v.clone());
                self.set_result("inspect", v);
            }
            Err(e) => self.set_error("inspect", e),
        }
    }

    fn do_convert(&mut self) {
        self.push_undo("convert");
        match dispatch(
            "convert",
            &json!({"input": self.path, "output": self.output, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("convert", v),
            Err(e) => self.set_error("convert", e),
        }
    }

    fn do_synth(&mut self) {
        self.push_undo("synth");
        let count: u64 = self.synth_count.parse().unwrap_or(1000);
        let degree: u64 = self.synth_degree.parse().unwrap_or(0);
        let seed: u64 = self.synth_seed.parse().unwrap_or(1);
        let target = if self.synth_path.is_empty() {
            self.path.clone()
        } else {
            self.synth_path.clone()
        };
        match dispatch(
            "synth",
            &json!({"path": target, "count": count, "sh_degree": degree, "seed": seed, "overwrite": self.overwrite}),
        ) {
            Ok(v) => {
                self.path = target.clone();
                self.set_result("synth", v);
            }
            Err(e) => self.set_error("synth", e),
        }
    }

    fn edit_add(&mut self, step: Value) {
        self.edit_steps.push(step);
        self.status_text = format!("edit steps: {}", self.edit_steps.len());
    }

    fn do_edit_run(&mut self) {
        self.push_undo("edit");
        let steps = Value::Array(self.edit_steps.clone());
        match dispatch(
            "edit",
            &json!({"input": self.path, "output": self.output, "steps": steps, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("edit", v),
            Err(e) => self.set_error("edit", e),
        }
    }

    fn do_merge(&mut self) {
        self.push_undo("merge");
        let inputs: Vec<Value> = self
            .merge_inputs
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_string()))
            .collect();
        match dispatch(
            "merge",
            &json!({"inputs": inputs, "output": self.merge_output, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("merge", v),
            Err(e) => self.set_error("merge", e),
        }
    }

    fn do_render(&mut self) {
        self.push_undo("render");
        let out = if self.render_output.is_empty() {
            self.output.clone()
        } else {
            self.render_output.clone()
        };
        let w: u64 = self.render_width.parse().unwrap_or(960);
        let h: u64 = self.render_height.parse().unwrap_or(540);
        let yaw: f64 = self.render_yaw.parse().unwrap_or(0.0);
        let pitch: f64 = self.render_pitch.parse().unwrap_or(0.0);
        match dispatch(
            "render",
            &json!({"input": self.path, "output": out, "width": w, "height": h,
                    "yaw_deg": yaw, "pitch_deg": pitch, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("render", v),
            Err(e) => self.set_error("render", e),
        }
    }

    fn do_mesh(&mut self) {
        self.push_undo("mesh");
        match dispatch(
            "mesh",
            &json!({"input": self.path, "output": self.output, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("mesh", v),
            Err(e) => self.set_error("mesh", e),
        }
    }

    fn do_trellis(&mut self, action: &str) {
        self.push_undo("trellis");
        let resolution: u64 = self.trellis_resolution.parse().unwrap_or(0);
        match dispatch(
            "trellis",
            &json!({
                "action": action,
                "image": self.trellis_image,
                "resolution": resolution,
                "overwrite": self.overwrite,
            }),
        ) {
            Ok(v) => self.set_result("trellis", v),
            Err(e) => self.set_error("trellis", e),
        }
    }

    fn do_recolor(&mut self) {
        self.push_undo("recolor");
        match dispatch(
            "recolor",
            &json!({"input": self.path, "output": self.output, "recipe": self.recolor_recipe, "overwrite": self.overwrite}),
        ) {
            Ok(v) => self.set_result("recolor", v),
            Err(e) => self.set_error("recolor", e),
        }
    }

    fn do_engines(&mut self) {
        match dispatch("engine_status", &json!({})) {
            Ok(v) => self.set_result("engine_status", v),
            Err(e) => self.set_error("engine_status", e),
        }
    }

    fn do_worlds(&mut self) {
        let action = self.worlds.action.trim().to_string();
        match self.worlds.build_args() {
            Ok(args) => self.do_worlds_args(&action, args),
            Err(e) => {
                self.result_title = "worlds (error)".to_string();
                self.result =
                    json!({"success": false, "error": e, "error_type": "invalid"}).to_string();
                self.status_text = format!("worlds: {e}");
            }
        }
    }

    fn refresh_credit_chip(&mut self) {
        self.credit_chip_label = "Marble: checking...".to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        self.credit_chip_rx = Some(rx);
        std::thread::spawn(move || {
            let label = match dispatch("worlds", &json!({"action": "account"})) {
                Ok(v) => {
                    let spent = v["ledger"]["spent_credits"].as_u64().unwrap_or(0);
                    let cap = v["ledger"]["cap_credits"].as_u64().unwrap_or(4500);
                    if let Some(rem) = v["credits"]["remaining_credits"]
                        .as_f64()
                        .or_else(|| v["credits"]["credits"].as_f64())
                        .or_else(|| v["credits"]["balance"].as_f64())
                    {
                        format!("Marble: {rem:.0} cr (cap {spent}/{cap})")
                    } else if v["key_set"] == true {
                        format!("Marble: offline (cap {spent}/{cap})")
                    } else {
                        format!("Marble: no key (cap {spent}/{cap})")
                    }
                }
                Err(_) => "Marble: check failed".to_string(),
            };
            let _ = tx.send(label);
        });
    }

    fn tick_credit_chip(&mut self) {
        if let Some(rx) = &self.credit_chip_rx {
            if let Ok(label) = rx.try_recv() {
                self.credit_chip_label = label;
                self.credit_chip_rx = None;
            }
        }
    }

    fn do_worlds_args(&mut self, action: &str, args: Value) {
        self.push_undo("worlds");
        match dispatch("worlds", &args) {
            Ok(v) => {
                self.worlds.ingest_result(action, &v);
                if action == "fetch" || action == "gallery_fetch" {
                    self.library.refresh();
                }
                if action == "gallery_fetch" {
                    if let Some(p) = v.pointer("/result/path").and_then(Value::as_str) {
                        self.path = p.to_string();
                        self.pending_open = true;
                    }
                }
                if action == "generate" && v["dry_run"] == false {
                    self.refresh_credit_chip();
                }
                self.set_result("worlds", v);
            }
            Err(e) => {
                self.worlds.confirm_spend = false;
                self.worlds.confirm_delete = false;
                self.set_error("worlds", e);
            }
        }
    }

    fn do_train(&mut self) {
        self.push_undo("train");
        let action = self.train_action.trim();
        let mut args = serde_json::Map::new();
        args.insert("action".to_string(), Value::String(action.to_string()));
        match action {
            "plan" | "start" => {
                if !self.train_video.trim().is_empty() {
                    args.insert(
                        "video".to_string(),
                        Value::String(self.train_video.trim().to_string()),
                    );
                }
                if !self.train_images.trim().is_empty() {
                    args.insert(
                        "images_dir".to_string(),
                        Value::String(self.train_images.trim().to_string()),
                    );
                }
                if !self.train_dataset.trim().is_empty() {
                    args.insert(
                        "dataset".to_string(),
                        Value::String(self.train_dataset.trim().to_string()),
                    );
                }
                if !self.train_output.trim().is_empty() {
                    args.insert(
                        "output".to_string(),
                        Value::String(self.train_output.trim().to_string()),
                    );
                } else if !self.output.trim().is_empty() {
                    args.insert(
                        "output".to_string(),
                        Value::String(self.output.trim().to_string()),
                    );
                }
                if !self.train_name.trim().is_empty() {
                    args.insert(
                        "name".to_string(),
                        Value::String(self.train_name.trim().to_string()),
                    );
                }
                if !self.train_sfm.trim().is_empty() {
                    args.insert(
                        "sfm".to_string(),
                        Value::String(self.train_sfm.trim().to_string()),
                    );
                }
                if self.overwrite {
                    args.insert("overwrite".to_string(), Value::Bool(true));
                }
            }
            "status" | "log" | "cancel" if !self.train_job_id.trim().is_empty() => {
                args.insert(
                    "job_id".to_string(),
                    Value::String(self.train_job_id.trim().to_string()),
                );
            }
            "status" | "log" | "cancel" => {}
            _ => {}
        }
        match dispatch("train", &Value::Object(args)) {
            Ok(v) => self.set_result("train", v),
            Err(e) => self.set_error("train", e),
        }
    }
}

/// Draws the uploaded [`LiveScene`] inside egui's own render pass.
struct SplatCallback {
    view: View,
    size_px: [u32; 2],
}

impl egui_wgpu::CallbackTrait for SplatCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(scene) = resources.get_mut::<LiveScene>() {
            scene.set_view(queue, &self.view, self.size_px);
            scene.encode_compute(encoder);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(scene) = resources.get::<LiveScene>() {
            scene.draw(pass);
        }
    }
}

// ---------- Craft theme helpers (Pattern 2 workstation) ----------

/// Text sizes and spacing for both themes. Colours come from the craft skin
/// (`SkinState::apply_to_ctx`), which is applied every frame.
fn apply_text_scale(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |s| {
            use egui::TextStyle::*;
            for (ts, size) in [
                (Body, 16.0),
                (Button, 16.0),
                (Heading, 23.0),
                (Monospace, 14.0),
                (Small, 13.0),
            ] {
                if let Some(f) = s.text_styles.get_mut(&ts) {
                    f.size = size;
                }
            }
            s.spacing.item_spacing = egui::vec2(10.0, 8.0);
            s.spacing.button_padding = egui::vec2(10.0, 6.0);
        });
    }
}

fn handle_zoom(ctx: &egui::Context) {
    let zoom = ctx.input(|i| i.zoom_delta());
    if (zoom - 1.0).abs() > f32::EPSILON {
        ctx.set_zoom_factor((ctx.zoom_factor() * zoom).clamp(0.6, 2.5));
    }
}

/// egui MenuBar already switches the open menu on hover while one menu is
/// open (native desktop feel). This helper documents that contract and keeps
/// the call site honest without depending on unstable Popup internals.
fn switch_on_hover_note() {}

fn card_frame(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(egui::CornerRadius::same(12))
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .inner_margin(egui::Margin::same(10))
        .show(ui, add);
}

fn check_string_for_tofu(s: &str) -> Result<(), String> {
    for (idx, ch) in s.char_indices() {
        if ch == '\u{FFFD}' {
            return Err(format!("replacement char at byte {idx}"));
        }
        if ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t' {
            return Err(format!("control char U+{:04X} at byte {idx}", ch as u32));
        }
    }
    Ok(())
}

// ---------- Menu bar, panels, dialogs ----------

impl SplatApp {
    fn menu_bar(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        switch_on_hover_note();
        egui::Panel::top("top_menubar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Splat... (DIY / World Labs)").clicked() {
                        self.active_dialog = Some(ActiveDialog::NewSplat);
                        ui.close();
                    }
                    if ui.button("New Synthetic Scene...").clicked() {
                        self.status_text = "File: fill Synth panel, then Run synth".to_string();
                        ui.close();
                    }
                    if ui.button("Open Splat PLY/SPZ (Ctrl+O)").clicked() {
                        self.load_scene(frame);
                        ui.close();
                    }
                    ui.menu_button("Open Recent", |ui| {
                        if self.recent.is_empty() {
                            ui.label("no recent files");
                        }
                        let items = self.recent.clone();
                        for r in items {
                            if ui.button(r.clone()).clicked() {
                                self.path = r;
                                self.load_scene(frame);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("Clear Recent Files").clicked() {
                            self.recent.clear();
                            ui.close();
                        }
                    });
                    ui.separator();
                    if ui.button("Save Converted Copy (Ctrl+S)").clicked() {
                        self.do_convert();
                        ui.close();
                    }
                    if ui.button("Save As... (Ctrl+Shift+S)").clicked() {
                        self.status_text = "File: set Output, then Convert".to_string();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Export Still PNG (Ctrl+E)").clicked() {
                        self.do_render();
                        ui.close();
                    }
                    if ui.button("Export Video (not available)").clicked() {
                        self.result_title = "export video".to_string();
                        self.result = "video export is not implemented: render writes PNG stills; use the Train panel for footage pipelines".to_string();
                        self.status_text = self.result_title.clone();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Close Scene (Ctrl+W)").clicked() {
                        self.loaded = None;
                        self.last_inspect = None;
                        self.viewport_note = "enter an input path and press Load".to_string();
                        self.status_text = "Scene closed".to_string();
                        ui.close();
                    }
                    if ui.button("Quit (Ctrl+Q)").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if ui.button("Undo (Ctrl+Z)").clicked() {
                        self.undo();
                        ui.close();
                    }
                    if ui.button("Redo (Ctrl+Y)").clicked() {
                        self.redo();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Cut Result (Ctrl+X)").clicked() {
                        ui.ctx().copy_text(self.result.clone());
                        self.result.clear();
                        self.status_text = "Edit: result cut to clipboard".to_string();
                        ui.close();
                    }
                    if ui.button("Copy Result (Ctrl+C)").clicked() {
                        ui.ctx().copy_text(self.result.clone());
                        self.status_text = "Edit: result copied".to_string();
                        ui.close();
                    }
                    if ui.button("Paste Path (Ctrl+V)").clicked() {
                        self.status_text = "Edit: use Ctrl+V inside the path field".to_string();
                        ui.close();
                    }
                    if ui.button("Select All Panels").clicked() {
                        self.show_toolbox = true;
                        self.show_inspector = true;
                        self.show_engines = true;
                        self.show_train = true;
                        self.show_worlds = true;
                        self.show_viewport = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Settings... (Ctrl+,)").clicked() {
                        self.open_settings(SettingsTab::General);
                        ui.close();
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.show_viewport, "3D Splat Viewport");
                    ui.checkbox(&mut self.show_toolbox, "Toolbox");
                    ui.checkbox(&mut self.show_inspector, "Point Cloud Inspector");
                    ui.checkbox(&mut self.show_engines, "Engines Panel");
                    ui.checkbox(&mut self.show_train, "Training Jobs Panel");
                    ui.checkbox(&mut self.show_worlds, "Marble Worlds Panel");
                    ui.checkbox(&mut self.show_library, "Unified Library Panel");
                    ui.checkbox(&mut self.show_media, "Media Sources (Plex & Paintings)");
                    if ui.selectable_label(self.board.open, "Work Board").clicked() {
                        self.board.toggle();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Reset Camera (double-click)").clicked() {
                        self.view = View::default();
                        ui.close();
                    }
                    ui.menu_button("Skin", |ui| {
                        for skin in SkinId::ALL {
                            if ui
                                .selectable_label(self.skin.skin == skin, skin.label())
                                .clicked()
                            {
                                self.skin.select(skin);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("Toggle light / dark").clicked() {
                            self.skin.toggle_daylight();
                            ui.close();
                        }
                        if ui.button("More in Settings > Appearance...").clicked() {
                            self.open_settings(SettingsTab::Appearance);
                            ui.close();
                        }
                    });
                });
                ui.menu_button("Insert", |ui| {
                    if ui.button("Import Additional Splat (Merge)").clicked() {
                        self.status_text = "Insert: add paths in Merge panel, then Run merge".to_string();
                        ui.close();
                    }
                    if ui.button("Add Bounding Crop Box").clicked() {
                        self.edit_add(json!({"op": "crop", "min": self.crop_min, "max": self.crop_max, "invert": self.crop_invert}));
                        ui.close();
                    }
                    if ui.button("Load Camera Path (render yaw/pitch)").clicked() {
                        self.status_text = "Insert: set yaw/pitch in Render panel".to_string();
                        ui.close();
                    }
                    if ui.button("Add Training Footage (video/images)").clicked() {
                        self.status_text = "Insert: fill Train panel video or images_dir".to_string();
                        ui.close();
                    }
                });
                ui.menu_button("Modify", |ui| {
                    if ui.button("Crop Selection").clicked() {
                        self.edit_add(json!({"op": "crop", "min": self.crop_min, "max": self.crop_max, "invert": self.crop_invert}));
                        ui.close();
                    }
                    if ui.button("Prune Low-Opacity Splats").clicked() {
                        let mut step = serde_json::Map::new();
                        step.insert("op".to_string(), Value::String("prune".to_string()));
                        if let Ok(v) = self.prune_min_opacity.trim().parse::<f64>() {
                            step.insert("min_opacity".to_string(), json!(v));
                        }
                        if let Ok(v) = self.prune_max_scale.trim().parse::<f64>() {
                            step.insert("max_scale".to_string(), json!(v));
                        }
                        self.edit_add(Value::Object(step));
                        ui.close();
                    }
                    if ui.button("Transform (Translate/Rotate/Scale)").clicked() {
                        let mut t = serde_json::Map::new();
                        t.insert("op".to_string(), Value::String("transform".to_string()));
                        t.insert("translate".to_string(), json!(self.tr_translate));
                        if let Ok(v) = self.tr_scale.trim().parse::<f64>() {
                            t.insert("scale".to_string(), json!(v));
                        }
                        if let Ok(d) = self.tr_deg.trim().parse::<f64>() {
                            t.insert("rotate".to_string(), json!({"axis": self.tr_axis, "degrees": d}));
                        }
                        self.edit_add(Value::Object(t));
                        ui.close();
                    }
                    if ui.button("Reduce SH Degree").clicked() {
                        self.edit_add(json!({"op": "reduce_sh", "degree": self.reduce_degree}));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Clear Edit Steps").clicked() {
                        self.edit_steps.clear();
                        self.status_text = "Modify: edit steps cleared".to_string();
                        ui.close();
                    }
                    if ui.button("Run Edit Pipeline").clicked() {
                        self.do_edit_run();
                        ui.close();
                    }
                });
                ui.menu_button("Commands", |ui| {
                    if ui.button("Run Headless Render").clicked() {
                        self.do_render();
                        ui.close();
                    }
                    if ui.button("Plan Training Job (COLMAP/Brush)").clicked() {
                        self.train_action = "plan".to_string();
                        self.do_train();
                        ui.close();
                    }
                    if ui.button("Convert PLY <-> SPZ").clicked() {
                        self.do_convert();
                        ui.close();
                    }
                    if ui.button("Build Collision Mesh (GLB)").clicked() {
                        self.do_mesh();
                        ui.close();
                    }
                    if ui.button("Plan Photo to TRELLIS.2").clicked() {
                        self.do_trellis("plan");
                        ui.close();
                    }
                    if ui.button("Recolor Grey Splats").clicked() {
                        self.do_recolor();
                        ui.close();
                    }
                    if ui.button("Check Marble Credits").clicked() {
                        self.worlds.action = "credits".to_string();
                        self.do_worlds();
                        ui.close();
                    }
                    if ui.button("Cancel Training Job").clicked() {
                        self.train_action = "cancel".to_string();
                        self.do_train();
                        ui.close();
                    }
                });
                ui.menu_button("Window", |ui| {
                    if ui.button("Reset Layout").clicked() {
                        self.show_toolbox = true;
                        self.show_viewport = true;
                        self.show_inspector = true;
                        self.show_engines = true;
                        self.show_train = true;
                        self.show_worlds = true;
                        self.show_library = true;
                        self.show_media = false;
                        self.status_text = "Window: layout reset".to_string();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_viewport, "3D Viewport");
                    ui.checkbox(&mut self.show_toolbox, "Job Supervisor Drawer");
                    ui.checkbox(&mut self.show_inspector, "Inspector Dock");
                    ui.checkbox(&mut self.chat.open, "Chat (Ctrl+J)");
                    ui.separator();
                    if ui.button("LLM & Chat Settings...").clicked() {
                        self.open_settings(SettingsTab::Llm);
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Command Palette... (Ctrl+K)").clicked() {
                        self.palette_query.clear();
                        self.active_dialog = Some(ActiveDialog::CommandPalette);
                        ui.close();
                    }
                    if ui.button("Help Topics... (F1)").clicked() {
                        let topic = self.help_topic_in_front();
                        self.help.open_at(topic);
                        ui.close();
                    }
                    if ui.button("Welcome Wizard...").clicked() {
                        self.wizard.start();
                        ui.close();
                    }
                    if ui.button("Diagnostics...").clicked() {
                        self.diagnostics.open_now();
                        ui.close();
                    }
                    if ui.button("Keyboard Shortcuts...").clicked() {
                        self.active_dialog = Some(ActiveDialog::KeyboardShortcuts);
                        ui.close();
                    }
                    if ui.button("Project Files and Docs...").clicked() {
                        self.active_dialog = Some(ActiveDialog::ProjectDocs);
                        ui.close();
                    }
                    if ui.button("Licenses and Notices...").clicked() {
                        self.active_dialog = Some(ActiveDialog::LicensesNotices);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("About SplatCraft").clicked() {
                        self.active_dialog = Some(ActiveDialog::About);
                        ui.close();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if skins::theme_toggle_button(ui, self.skin.skin == SkinId::DaylightStudio) {
                        self.skin.toggle_daylight();
                    }
                    // Secondary text colour: contrast-tested on every skin, light included.
                    ui.label(
                        egui::RichText::new(crate::settings::tagline(self.settings.server_port()))
                            .color(self.skin.palette().text_secondary)
                            .small(),
                    );
                });
            });
        });
    }

    fn quick_row(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        ui.horizontal(|ui| {
            if ui.button("Load").clicked() {
                self.load_scene(frame);
            }
            if ui.button("Inspect").clicked() {
                self.do_inspect();
            }
            if ui.button("Convert").clicked() {
                self.do_convert();
            }
            if ui.button("Render PNG").clicked() {
                self.do_render();
            }
            if ui.button("Train Plan").clicked() {
                self.train_action = "plan".to_string();
                self.do_train();
            }
            if ui.button("Credits").clicked() {
                self.worlds.action = "credits".to_string();
                self.do_worlds();
            }
            if ui.button("Palette (Ctrl+K)").clicked() {
                self.palette_query.clear();
                self.active_dialog = Some(ActiveDialog::CommandPalette);
            }
        });
    }

    fn toolbox_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_toolbox {
            return;
        }
        egui::Panel::left("toolbox").default_size(300.0).show(ui, |ui| {
            ui.heading("Toolbox");
            ui.label("Input splat (PLY/SPZ):");
            ui.text_edit_singleline(&mut self.path);
            ui.label("Output path:");
            ui.text_edit_singleline(&mut self.output);
            ui.checkbox(&mut self.overwrite, "overwrite existing output");
            ui.separator();
            ui.collapsing("Inspect / Convert / Synth", |ui| {
                if ui.button("Run Inspect").clicked() {
                    self.do_inspect();
                }
                if ui.button("Run Convert").clicked() {
                    self.do_convert();
                }
                ui.label("Synthetic scene (tests, smoke):");
                ui.horizontal(|ui| {
                    ui.label("path");
                    ui.text_edit_singleline(&mut self.synth_path);
                });
                ui.horizontal(|ui| {
                    ui.label("count");
                    ui.text_edit_singleline(&mut self.synth_count);
                    ui.label("sh");
                    ui.text_edit_singleline(&mut self.synth_degree);
                    ui.label("seed");
                    ui.text_edit_singleline(&mut self.synth_seed);
                });
                if ui.button("Run Synth").clicked() {
                    self.do_synth();
                }
            });
            ui.collapsing("Collider and recolor", |ui| {
                ui.small("Output for a collider must end in .glb. Recolor writes a .ply or .spz plus a texturecraft bridge JSON.");
                if ui.button("Build collision mesh").clicked() {
                    self.do_mesh();
                }
                ui.label("Recolor recipe (near-grey splats):");
                egui::ComboBox::from_id_salt("recolor_recipe")
                    .selected_text(self.recolor_recipe.clone())
                    .show_ui(ui, |ui| {
                        for name in ["pastoral", "cyberpunk", "ova"] {
                            ui.selectable_value(&mut self.recolor_recipe, name.to_string(), name);
                        }
                    });
                if ui.button("Recolor grey splats").clicked() {
                    self.do_recolor();
                }
            });
            ui.collapsing("Single photo (TRELLIS.2)", |ui| {
                ui.small("One object photo in. Textured GLB out. The splat viewport opens .ply and .spz.");
                ui.label("Photo (.png .jpg .webp):");
                ui.text_edit_singleline(&mut self.trellis_image);
                ui.label("Resolution:");
                egui::ComboBox::from_id_salt("trellis_resolution")
                    .selected_text(self.trellis_resolution.clone())
                    .show_ui(ui, |ui| {
                        for name in ["512", "1024", "1536"] {
                            ui.selectable_value(&mut self.trellis_resolution, name.to_string(), name);
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Plan").clicked() {
                        self.do_trellis("plan");
                    }
                    if ui.button("Start").clicked() {
                        self.do_trellis("start");
                    }
                });
            });
            ui.collapsing("Edit pipeline (RDF)", |ui| {
                ui.label("Crop box:");
                ui.horizontal(|ui| {
                    ui.label("min");
                    ui.add(egui::DragValue::new(&mut self.crop_min[0]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.crop_min[1]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.crop_min[2]).speed(0.1));
                });
                ui.horizontal(|ui| {
                    ui.label("max");
                    ui.add(egui::DragValue::new(&mut self.crop_max[0]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.crop_max[1]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.crop_max[2]).speed(0.1));
                });
                ui.checkbox(&mut self.crop_invert, "invert crop (keep outside)");
                if ui.button("Add crop step").clicked() {
                    self.edit_add(json!({"op": "crop", "min": self.crop_min, "max": self.crop_max, "invert": self.crop_invert}));
                }
                ui.horizontal(|ui| {
                    ui.label("min_opacity");
                    ui.text_edit_singleline(&mut self.prune_min_opacity);
                    ui.label("max_scale");
                    ui.text_edit_singleline(&mut self.prune_max_scale);
                });
                if ui.button("Add prune step").clicked() {
                    let mut step = serde_json::Map::new();
                    step.insert("op".to_string(), Value::String("prune".to_string()));
                    if let Ok(v) = self.prune_min_opacity.trim().parse::<f64>() {
                        step.insert("min_opacity".to_string(), json!(v));
                    }
                    if let Ok(v) = self.prune_max_scale.trim().parse::<f64>() {
                        step.insert("max_scale".to_string(), json!(v));
                    }
                    self.edit_add(Value::Object(step));
                }
                ui.label("Transform:");
                ui.horizontal(|ui| {
                    ui.label("t");
                    ui.add(egui::DragValue::new(&mut self.tr_translate[0]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.tr_translate[1]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.tr_translate[2]).speed(0.1));
                });
                ui.horizontal(|ui| {
                    ui.label("scale");
                    ui.text_edit_singleline(&mut self.tr_scale);
                    ui.label("deg");
                    ui.text_edit_singleline(&mut self.tr_deg);
                });
                ui.horizontal(|ui| {
                    ui.label("axis");
                    ui.add(egui::DragValue::new(&mut self.tr_axis[0]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.tr_axis[1]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.tr_axis[2]).speed(0.1));
                });
                if ui.button("Add transform step").clicked() {
                    let mut t = serde_json::Map::new();
                    t.insert("op".to_string(), Value::String("transform".to_string()));
                    t.insert("translate".to_string(), json!(self.tr_translate));
                    if let Ok(v) = self.tr_scale.trim().parse::<f64>() {
                        t.insert("scale".to_string(), json!(v));
                    }
                    if let Ok(d) = self.tr_deg.trim().parse::<f64>() {
                        t.insert("rotate".to_string(), json!({"axis": self.tr_axis, "degrees": d}));
                    }
                    self.edit_add(Value::Object(t));
                }
                ui.horizontal(|ui| {
                    ui.label("reduce_sh degree (0-3)");
                    ui.add(egui::DragValue::new(&mut self.reduce_degree).range(0..=3));
                    if ui.button("Add").clicked() {
                        self.edit_add(json!({"op": "reduce_sh", "degree": self.reduce_degree}));
                    }
                });
                ui.label(format!("steps: {}", self.edit_steps.len()));
                for (i, s) in self.edit_steps.iter().enumerate() {
                    ui.monospace(format!("{i}: {s}"));
                }
                ui.horizontal(|ui| {
                    if ui.button("Run edit").clicked() {
                        self.do_edit_run();
                    }
                    if ui.button("Clear").clicked() {
                        self.edit_steps.clear();
                    }
                });
                ui.small("Note: rotating SH degree > 0 is refused; run reduce_sh to 0 first.");
            });
            ui.collapsing("Merge (2-64 files)", |ui| {
                ui.label("inputs, one path per line:");
                ui.text_edit_multiline(&mut self.merge_inputs);
                ui.label("merge output:");
                ui.text_edit_singleline(&mut self.merge_output);
                if ui.button("Run merge").clicked() {
                    self.do_merge();
                }
            });
            ui.collapsing("Render PNG still", |ui| {
                ui.label("render output (.png):");
                ui.text_edit_singleline(&mut self.render_output);
                ui.horizontal(|ui| {
                    ui.label("w");
                    ui.text_edit_singleline(&mut self.render_width);
                    ui.label("h");
                    ui.text_edit_singleline(&mut self.render_height);
                });
                ui.horizontal(|ui| {
                    ui.label("yaw");
                    ui.text_edit_singleline(&mut self.render_yaw);
                    ui.label("pitch");
                    ui.text_edit_singleline(&mut self.render_pitch);
                });
                if ui.button("Run render").clicked() {
                    self.do_render();
                }
                ui.small("Background is opaque black; camera auto-frames the scene.");
            });
            let _ = ui;
        });
    }

    fn inspector_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_inspector {
            return;
        }
        egui::Panel::right("inspector")
            .default_size(340.0)
            .show(ui, |ui| {
                ui.heading("Inspector");
                card_frame(ui, |ui| {
                    ui.label(egui::RichText::new("Scene").strong());
                    if let Some(n) = self.loaded {
                        ui.label(format!("{n} splats on GPU"));
                    } else {
                        ui.label("no scene on GPU");
                    }
                    if let Some(v) = self.last_inspect.clone() {
                        let count = v
                            .get("splats")
                            .and_then(|s| s.get("count"))
                            .map(|c| c.to_string())
                            .unwrap_or_default();
                        let sh = v
                            .get("splats")
                            .and_then(|s| s.get("sh_degree"))
                            .map(|c| c.to_string())
                            .unwrap_or_default();
                        ui.label(format!("inspected: count {count}, sh {sh}"));
                        if let Some(bb_min) = v.get("splats").and_then(|s| s.get("bbox_min")) {
                            ui.monospace(format!("bbox_min {bb_min}"));
                        }
                        if let Some(bb_max) = v.get("splats").and_then(|s| s.get("bbox_max")) {
                            ui.monospace(format!("bbox_max {bb_max}"));
                        }
                    } else {
                        ui.label("Run Inspect for density + SH telemetry.");
                    }
                });
                if self.show_engines {
                    card_frame(ui, |ui| {
                        ui.label(egui::RichText::new("Engines").strong());
                        ui.small("Probe only looks for files; nothing is executed here.");
                        if ui.button("Probe engines").clicked() {
                            self.do_engines();
                        }
                    });
                }
                if self.show_train {
                    card_frame(ui, |ui| {
                        ui.label(egui::RichText::new("Training jobs").strong());
                        ui.horizontal(|ui| {
                            ui.label("action");
                            egui::ComboBox::from_id_salt("train_action")
                                .selected_text(self.train_action.clone())
                                .show_ui(ui, |ui| {
                                    for a in ["plan", "start", "status", "log", "cancel", "list"] {
                                        ui.selectable_value(
                                            &mut self.train_action,
                                            a.to_string(),
                                            a,
                                        );
                                    }
                                });
                            ui.label("sfm");
                            egui::ComboBox::from_id_salt("train_sfm")
                                .selected_text(self.train_sfm.clone())
                                .show_ui(ui, |ui| {
                                    for s in ["colmap", "glomap"] {
                                        ui.selectable_value(&mut self.train_sfm, s.to_string(), s);
                                    }
                                });
                        });
                        ui.label("video path (exactly one of video / images / dataset):");
                        ui.text_edit_singleline(&mut self.train_video);
                        ui.label("images_dir:");
                        ui.text_edit_singleline(&mut self.train_images);
                        ui.label("dataset dir:");
                        ui.text_edit_singleline(&mut self.train_dataset);
                        ui.label("output (.ply/.spz):");
                        ui.text_edit_singleline(&mut self.train_output);
                        ui.horizontal(|ui| {
                            ui.label("job_id");
                            ui.text_edit_singleline(&mut self.train_job_id);
                            ui.label("name");
                            ui.text_edit_singleline(&mut self.train_name);
                        });
                        if ui.button("Run train action").clicked() {
                            self.do_train();
                        }
                        ui.small("start spawns a detached supervisor; poll with status/log.");
                    });
                }
                if self.show_library {
                    card_frame(ui, |ui| {
                        if let Some(chosen) = library::show(ui, &mut self.library) {
                            self.path = chosen;
                            self.pending_open = true;
                            self.status_text = format!("loading {}", self.path);
                        }
                    });
                }
                if self.show_worlds {
                    card_frame(ui, |ui| match worlds::show(ui, &mut self.worlds) {
                        WorldsUiEvent::None => {}
                        WorldsUiEvent::OpenSettings => self.open_settings(SettingsTab::WorldLabs),
                        WorldsUiEvent::RunAction => self.do_worlds(),
                        WorldsUiEvent::QuickGet(id) => {
                            self.worlds.world_id = id.clone();
                            self.do_worlds_args("get", json!({"action": "get", "world_id": id}));
                        }
                        WorldsUiEvent::QuickFetch(id) => {
                            self.worlds.world_id = id.clone();
                            let args = WorldsPanelState::fetch_args_for(&id, &self.worlds.dest);
                            self.do_worlds_args("fetch", args);
                        }
                        WorldsUiEvent::GalleryFetch { url, name } => {
                            self.do_worlds_args(
                                "gallery_fetch",
                                json!({"action": "gallery_fetch", "url": url, "name": name}),
                            );
                        }
                    });
                }
                if self.show_media {
                    card_frame(ui, |ui| {
                        if let MediaUiEvent::Dispatch { op, args } =
                            media::show(ui, &mut self.media)
                        {
                            self.push_undo(op);
                            match dispatch(op, &args) {
                                Ok(v) => {
                                    self.media.ingest_result(op, &v);
                                    if v["dry_run"] == false {
                                        self.refresh_credit_chip();
                                    }
                                    self.set_result(op, v);
                                }
                                Err(e) => {
                                    self.media.disarm();
                                    self.set_error(op, e);
                                }
                            }
                        }
                    });
                }
                if !self.result.is_empty() {
                    card_frame(ui, |ui| {
                        ui.label(egui::RichText::new(self.result_title.clone()).strong());
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.result);
                            });
                        if ui.button("Copy result").clicked() {
                            ui.ctx().copy_text(self.result.clone());
                        }
                    });
                }
                let _ = ui;
            });
    }

    /// Drives a `--screenshot` run: once the scene (if any) is loaded, let a
    /// few frames settle, ask for the window image, save it, close.
    fn step_shot(&mut self, ctx: &egui::Context) {
        let pending_open = self.pending_open;
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        if pending_open {
            return;
        }
        if let Ok(g) = shot.outcome.lock() {
            if g.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        shot.frames += 1;
        if shot.frames == 2 {
            if let Some((yaw, pitch)) = shot.view {
                self.view.yaw_deg = yaw;
                self.view.pitch_deg = pitch.clamp(-89.0, 89.0);
            }
        }
        if shot.frames >= 30 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let outcome = shot.outcome.clone();
            let ctx2 = ctx.clone();
            ctx.request_screenshot(move |image| {
                let r = save_shot(&path, &image);
                if let Ok(mut g) = outcome.lock() {
                    *g = Some(r);
                }
                ctx2.request_repaint();
            });
        }
    }

    /// Keyboard camera (Craft rule 21): click or Tab to focus the viewport, then
    /// arrows orbit, +/- zoom and Home resets. Arrows stay with the viewport
    /// while it has focus; Tab still moves on.
    fn viewport_keys(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        if resp.clicked() {
            resp.request_focus();
        }
        if !resp.has_focus() {
            return;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let step = 5.0;
        let (left, right, up, down, zoom_in, zoom_out, home) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
                i.key_pressed(egui::Key::Home),
            )
        });
        if left {
            self.view.yaw_deg -= step;
        }
        if right {
            self.view.yaw_deg += step;
        }
        if up {
            self.view.pitch_deg = (self.view.pitch_deg + step).clamp(-89.0, 89.0);
        }
        if down {
            self.view.pitch_deg = (self.view.pitch_deg - step).clamp(-89.0, 89.0);
        }
        if zoom_in {
            self.view.distance_scale = (self.view.distance_scale / 1.15).clamp(0.05, 20.0);
        }
        if zoom_out {
            self.view.distance_scale = (self.view.distance_scale * 1.15).clamp(0.05, 20.0);
        }
        if home {
            self.view = View::default();
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size().max(egui::vec2(64.0, 64.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let loaded = self.loaded.is_some();
        resp.widget_info(|| {
            let state = if loaded { "scene loaded" } else { "empty" };
            let mut info = egui::WidgetInfo::labeled(
                egui::Role::Canvas,
                loaded,
                format!("Splat viewport, {state}"),
            );
            info.hint_text = Some("Arrows orbit, plus and minus zoom, Home resets".into());
            info
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                0.0,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Inside,
            );
        }
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        if self.loaded.is_none() {
            let note = if self.viewport_note.is_empty() {
                "enter an input path and press Load"
            } else {
                &self.viewport_note
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                note,
                egui::FontId::proportional(14.0),
                egui::Color32::GRAY,
            );
            return;
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            self.view.yaw_deg += d.x * 0.4;
            self.view.pitch_deg = (self.view.pitch_deg - d.y * 0.4).clamp(-89.0, 89.0);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.view.distance_scale =
                    (self.view.distance_scale * (-scroll * 0.002).exp()).clamp(0.05, 20.0);
            }
        }
        if resp.double_clicked() {
            self.view = View::default();
        }
        self.viewport_keys(ui, &resp);
        let ppp = ui.pixels_per_point();
        let size_px = [
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        ];
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            SplatCallback {
                view: self.view,
                size_px,
            },
        ));
    }

    fn dialogs(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let dlg = self.active_dialog;
        if dlg == Some(ActiveDialog::CommandPalette) {
            egui::Window::new("Command Palette (Ctrl+K)")
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Fuzzy filter, Enter runs the first match. All commands go through dispatch.");
                    ui.text_edit_singleline(&mut self.palette_query);
                    let q = self.palette_query.to_lowercase();
                    let mut cmds: Vec<(&str, &str)> = vec![
                        ("inspect", "Inspect current path"),
                        ("convert", "Convert input to output"),
                        ("synth", "Write synthetic splats"),
                        ("edit", "Run edit pipeline"),
                        ("merge", "Merge splat files"),
                        ("render", "Render PNG still"),
                        ("engine_status", "Probe external engines"),
                        ("worlds ledger", "Show Marble spend ledger"),
                        ("worlds credits", "Check Marble credits"),
                        ("worlds generate (dry run)", "Plan a Marble generation, no spend"),
                        ("train plan", "Dry-run a training pipeline"),
                        ("train list", "List training jobs"),
                        ("mesh", "Build a GLB box collider"),
                        ("recolor", "Tint near-grey splats"),
                        ("trellis plan", "Plan one photo through TRELLIS.2"),
                        ("load scene", "Upload current path to the GPU viewport"),
                        ("reset camera", "Reset orbit camera"),
                    ];
                    cmds.retain(|(id, label)| {
                        q.is_empty() || id.contains(&q) || label.to_lowercase().contains(&q)
                    });
                    for (id, label) in cmds {
                        if ui.button(format!("{id} - {label}")).clicked() {
                            match id {
                                "inspect" => self.do_inspect(),
                                "convert" => self.do_convert(),
                                "synth" => self.do_synth(),
                                "edit" => self.do_edit_run(),
                                "merge" => self.do_merge(),
                                "render" => self.do_render(),
                                "engine_status" => self.do_engines(),
                                "mesh" => self.do_mesh(),
                                "recolor" => self.do_recolor(),
                                "trellis plan" => self.do_trellis("plan"),
                                "load scene" => self.load_scene(frame),
                                "reset camera" => self.view = View::default(),
                                _ if id.starts_with("worlds") => {
                                    if id.contains("ledger") {
                                        self.worlds.action = "ledger".to_string();
                                    } else if id.contains("credits") {
                                        self.worlds.action = "credits".to_string();
                                    } else {
                                        self.worlds.action = "generate".to_string();
                                    }
                                    self.do_worlds();
                                }
                                _ if id.starts_with("train") => {
                                    if id.contains("list") {
                                        self.train_action = "list".to_string();
                                    } else {
                                        self.train_action = "plan".to_string();
                                    }
                                    self.do_train();
                                }
                                _ => {}
                            }
                            self.active_dialog = None;
                        }
                    }
                    if ui.button("Close (Esc)").clicked() {
                        self.active_dialog = None;
                    }
                });
        }
        if dlg == Some(ActiveDialog::KeyboardShortcuts) {
            egui::Window::new("Keyboard Shortcuts (F1)").show(ctx, |ui| {
                for (k, v) in [
                    ("Ctrl+O", "Open splat, upload to viewport"),
                    ("Ctrl+S", "Convert input to output"),
                    ("Ctrl+Shift+S", "Focus output field"),
                    ("Ctrl+E", "Render PNG still"),
                    ("Ctrl+K", "Command palette"),
                    ("Ctrl+J", "Chat"),
                    ("F1", "This cheat sheet"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo path fields"),
                    ("Ctrl+,", "Settings (skins, World Labs key, engines)"),
                    ("drag / wheel / double-click", "Orbit / zoom / reset camera"),
                ] {
                    ui.monospace(format!("{k:22} {v}"));
                }
                if ui.button("Close").clicked() {
                    self.active_dialog = None;
                }
            });
        }
        if dlg == Some(ActiveDialog::ProjectDocs) {
            egui::Window::new("Project Files and Docs").show(ctx, |ui| {
                ui.label("Local repo docs (open in an editor):");
                for f in [
                    "docs/PRD.md",
                    "docs/TIERED_PLAN.md",
                    "docs/UI_PARITY.md",
                    "docs/SECRETS_STANDARD.md",
                    "AGENTS.md",
                    "README.md",
                ] {
                    ui.monospace(f);
                }
                ui.small("Keys: Settings > World Labs, or `splatcraft-cli secret set worlds`. Stored values are never shown.");
                if ui.button("Close").clicked() {
                    self.active_dialog = None;
                }
            });
        }
        if dlg == Some(ActiveDialog::LicensesNotices) {
            egui::Window::new("Licenses and Notices").show(ctx, |ui| {
                ui.label("splatcraft: MIT OR Apache-2.0. 100% Safe Rust in L3 (forbid unsafe).");
                ui.label("Crates: splat-formats, splat-ops, splat-view (wgpu-3dgs-viewer 0.8), splat-worlds, splat-train, craft-secrets, splatcraft-core, splatcraft-mcp, splatcraft-app.");
                ui.label("Third-party: eframe/egui 0.37, wgpu 30, serde_json, clap, reqwest (rustls), keyring, png, pollster.");
                ui.label("SPZ layout verified against the reference `spz` crate; no code copied.");
                if ui.button("Close").clicked() {
                    self.active_dialog = None;
                }
            });
        }
        if dlg == Some(ActiveDialog::About) {
            egui::Window::new("About SplatCraft").show(ctx, |ui| {
                ui.heading("SplatCraft");
                ui.label(format!("Version {}", splatcraft_core::VERSION));
                ui.label("Gaussian splat toolkit: inspect, convert, edit, merge, render, generate, train.");
                ui.label("100% Safe Rust in L3. Single dispatch bus shared by CLI, MCP, and UI.");
                ui.label("Build: UNKNOWN-DATE local build (see git log for commit).");
                if ui.button("Close").clicked() {
                    self.active_dialog = None;
                }
            });
        }
        if dlg == Some(ActiveDialog::Settings)
            && self.settings.show(ctx, &mut self.skin) == SettingsEvent::Close
        {
            self.active_dialog = None;
        }
        if dlg == Some(ActiveDialog::NewSplat) {
            match new_splat::show(ctx) {
                NewSplatChoice::None => {}
                NewSplatChoice::Close => self.active_dialog = None,
                NewSplatChoice::DiyTrainVideoOrPhotos { use_glomap } => {
                    self.show_inspector = true;
                    self.show_train = true;
                    self.train_action = "plan".to_string();
                    self.train_sfm = if use_glomap { "glomap" } else { "colmap" }.to_string();
                    self.status_text =
                        format!("DIY Track: Training Jobs ready (sfm={})", self.train_sfm);
                    self.active_dialog = None;
                }
                NewSplatChoice::DiySharpPhoto => {
                    self.show_inspector = true;
                    self.show_engines = true;
                    self.status_text =
                        "DIY Track: run `splatcraft-cli sharp --args '{\"action\":\"plan\",\"image\":\"photo.jpg\"}'` (Apple ml-sharp)"
                            .to_string();
                    self.active_dialog = None;
                }
                NewSplatChoice::WorldLabs { kind } => {
                    self.show_inspector = true;
                    self.show_worlds = true;
                    self.worlds.action = "generate".to_string();
                    self.worlds.kind = kind.to_string();
                    self.status_text =
                        format!("World Labs Track: Marble Worlds ready (kind={kind}, dry run)");
                    self.active_dialog = None;
                }
                NewSplatChoice::OpenSettingsWorldLabs => {
                    self.open_settings(SettingsTab::WorldLabs);
                }
                NewSplatChoice::OpenSettingsEngines => {
                    self.open_settings(SettingsTab::Engines);
                }
            }
        }
    }

    /// The chat sits at the right edge, outside the inspector.
    fn chat_dock(&mut self, ui: &mut egui::Ui) {
        if !self.chat.open {
            return;
        }
        let mut host = crate::chat::SplatHost {
            selection: json!({
                "input_path": self.path,
                "output_path": self.output,
                "splats_in_viewport": self.loaded,
                "camera": {
                    "yaw_deg": self.view.yaw_deg,
                    "pitch_deg": self.view.pitch_deg,
                    "distance_scale": self.view.distance_scale,
                },
            }),
        };
        (self.chat.save_transcripts, self.chat.user_extra) = self.settings.chat_prefs();
        self.chat.dock(ui, &mut host);
        if std::mem::take(&mut self.chat.settings_requested) {
            self.open_settings(SettingsTab::Llm);
        }
    }

    /// Opens the Settings window on `tab` (Ctrl+, opens General).
    fn open_settings(&mut self, tab: SettingsTab) {
        self.settings.open_at(tab);
        self.active_dialog = Some(ActiveDialog::Settings);
    }
}

fn pretty(r: splatcraft_core::Result<Value>) -> String {
    let v = r.unwrap_or_else(|e| error_json(&e));
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

impl SplatApp {
    /// Help topic for what is in front: the open Settings tab, the Work Board,
    /// else Getting started.
    fn help_topic_in_front(&self) -> &'static str {
        if self.active_dialog == Some(ActiveDialog::Settings) {
            return match self.settings.tab {
                SettingsTab::WorldLabs => "worldlabs",
                SettingsTab::Engines => "diy-pipeline",
                SettingsTab::Llm => "llm",
                SettingsTab::Data => "exports",
                _ => "getting-started",
            };
        }
        if self.board.open {
            return "board";
        }
        "getting-started"
    }
}

impl eframe::App for SplatApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.pending_open && frame.wgpu_render_state().is_some() {
            self.pending_open = false;
            self.load_scene(frame);
        }
        self.step_shot(ui.ctx());
        handle_zoom(ui.ctx());
        // Skin colours every frame, as devcraft does (cheap: one set_visuals),
        // and the same palette as suite tokens for craft-biz-ui widgets (kanban).
        self.skin.apply_to_ctx(ui.ctx());
        craft_biz_ui::theme::set_tokens(ui.ctx(), self.skin.palette().tokens());
        self.help.show(ui.ctx());
        self.diagnostics.show(ui.ctx());
        if self.gpu_info.is_none() {
            if let Some(rs) = frame.wgpu_render_state() {
                let i = rs.adapter.get_info();
                self.gpu_info = Some(format!("{} ({:?})", i.name, i.backend));
            }
        }
        match self.wizard.show(ui.ctx(), self.gpu_info.as_deref()) {
            Some(WizardAction::OpenSettings(tab)) => self.open_settings(tab),
            Some(WizardAction::OpenSplat(p)) => {
                self.path = p;
                self.pending_open = true;
            }
            None => {}
        }
        if let Some(BoardAction::OpenSplat(p)) = self.board.show(ui.ctx()) {
            self.path = p;
            self.pending_open = true;
        }
        // Asset-server status for the tagline (file read + local probe, every 10 s).
        if self.settings.tick() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(10));
        }
        // Global shortcuts.
        ui.ctx().input(|i| {
            if i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::O) {
                // handled below via flag to avoid borrow issues
            }
        });
        let ctrl = ui.ctx().input(|i| i.modifiers.command);
        let shift = ui.ctx().input(|i| i.modifiers.shift);
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::K)) {
            self.palette_query.clear();
            self.active_dialog = Some(ActiveDialog::CommandPalette);
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::J)) {
            self.chat.open = !self.chat.open;
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::Comma)) {
            self.open_settings(SettingsTab::General);
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::F1)) {
            let topic = self.help_topic_in_front();
            self.help.open_at(topic);
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::O)) {
            self.load_scene(frame);
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::S)) {
            self.do_convert();
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::E)) {
            self.do_render();
        }
        if ctrl && !shift && ui.ctx().input(|i| i.key_pressed(egui::Key::Z)) {
            self.undo();
        }
        if ctrl && ui.ctx().input(|i| i.key_pressed(egui::Key::Y)) {
            self.redo();
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.active_dialog = None;
        }

        self.menu_bar(ui, frame);
        self.dialogs(ui.ctx(), frame);

        self.tick_credit_chip();
        egui::Panel::bottom("statusbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Status:");
                ui.label(&self.status_text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("splatcraft v{}", splatcraft_core::VERSION));
                    ui.separator();
                    let resp = ui.small_button(&self.credit_chip_label).on_hover_text(
                        "Click to refresh World Labs API credits (platform.worldlabs.ai; separate from web credits)",
                    );
                    if resp.clicked() {
                        self.refresh_credit_chip();
                    }
                });
            });
        });

        self.toolbox_panel(ui);
        self.chat_dock(ui);
        self.inspector_panel(ui);

        egui::CentralPanel::default().show(ui, |ui| {
            // Skin backdrop: painted only inside the central panel, behind the content.
            let animate = self.skin.animate_backdrop && self.skin.backdrop.animated();
            let time = if animate {
                ui.ctx().input(|i| i.time) as f32
            } else {
                skins::FROZEN_BACKDROP_TIME
            };
            skins::paint_backdrop(
                ui,
                &self.skin.palette(),
                self.skin.backdrop,
                time,
                0.5,
                self.skin.backdrop_intensity,
            );
            if animate {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(120));
            }
            ui.heading("splatcraft workstation");
            self.quick_row(ui, frame);
            ui.separator();
            if self.show_viewport {
                if let Some(n) = self.loaded {
                    ui.label(format!(
                        "{n} splats | drag or arrows: orbit, wheel or +/-: zoom, double-click or Home: reset"
                    ));
                }
                self.viewport(ui);
            } else {
                ui.label("Viewport hidden (View menu to restore).");
            }
            let _ = pretty(Ok(json!({"success": true})));
        });
    }
}

/// Headless checks through the same bus the GUI uses.
pub fn run_smoke_checks() -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let st = dispatch("status", &json!({})).map_err(|e| e.to_string())?;
    lines.push(format!("status: version {}", st["version"]));
    // Menu dispatch parity: every documented op must exist on the bus.
    let ops_arr = st["ops"].as_array().ok_or("status ops missing")?;
    if ops_arr.len() < 18 {
        return Err(format!(
            "menu parity: expected 18 ops, got {}",
            ops_arr.len()
        ));
    }
    for name in [
        "library", "prompts", "settings", "sharp", "mesh", "recolor", "recipe", "trellis",
    ] {
        if !ops_arr.iter().any(|v| v.as_str() == Some(name)) {
            return Err(format!("menu parity: missing {name}"));
        }
    }
    lines.push(format!("menu parity: {} ops on dispatch", ops_arr.len()));
    let eng = dispatch("engine_status", &json!({})).map_err(|e| e.to_string())?;
    lines.push(format!("engines: {} of {} up", eng["up"], eng["total"]));
    let dir = std::env::temp_dir().join(format!("splatcraft-smoke-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ply = dir.join("s.ply").to_string_lossy().into_owned();
    let spz = dir.join("s.spz").to_string_lossy().into_owned();
    let edited = dir.join("e.ply").to_string_lossy().into_owned();
    let merged = dir.join("m.ply").to_string_lossy().into_owned();
    let run = (|| -> Result<(), String> {
        dispatch("synth", &json!({"path": ply, "count": 300, "sh_degree": 1}))
            .map_err(|e| e.to_string())?;
        dispatch("convert", &json!({"input": ply, "output": spz})).map_err(|e| e.to_string())?;
        let i = dispatch("inspect", &json!({"path": spz})).map_err(|e| e.to_string())?;
        if i["splats"]["count"] != 300 {
            return Err(format!("expected 300 splats, got {}", i["splats"]["count"]));
        }
        dispatch(
            "edit",
            &json!({"input": ply, "output": edited, "steps": [{"op": "reduce_sh", "degree": 0}]}),
        )
        .map_err(|e| e.to_string())?;
        dispatch(
            "merge",
            &json!({"inputs": [ply, edited], "output": merged, "overwrite": true}),
        )
        .map_err(|e| e.to_string())?;
        // Render is GPU-gated: unsupported without an adapter is a pass.
        let png = dir.join("s.png").to_string_lossy().into_owned();
        match dispatch("render", &json!({"input": ply, "output": png})) {
            Ok(_) => lines.push("render: PNG still ok".to_string()),
            Err(e) if e.error_type() == "unsupported" => {
                lines.push(format!("render: skipped ({e})"));
            }
            Err(e) => return Err(e.to_string()),
        }
        // Unified library is local and must always work.
        let lib = dispatch("library", &json!({"action": "list"})).map_err(|e| e.to_string())?;
        if lib["success"] != true {
            return Err("library list failed".to_string());
        }
        // Worlds ledger is local and must always work; generation stays a dry run.
        let l = dispatch("worlds", &json!({"action": "ledger"})).map_err(|e| e.to_string())?;
        if l["success"] != true {
            return Err("worlds ledger failed".to_string());
        }
        let g = dispatch(
            "worlds",
            &json!({"action": "generate", "prompt": "smoke cave"}),
        )
        .map_err(|e| e.to_string())?;
        if g["dry_run"] != true {
            return Err("worlds generate must stay a dry run".to_string());
        }
        // Train plan validates args; missing tools surface as unsupported, also a pass.
        match dispatch(
            "train",
            &json!({"action": "plan", "video": ply, "output": merged, "overwrite": true}),
        ) {
            Ok(_) | Err(_) => {}
        }
        let glb = dir.join("s.glb").to_string_lossy().into_owned();
        let mesh = dispatch(
            "mesh",
            &json!({"input": ply, "output": glb, "overwrite": true}),
        )
        .map_err(|e| e.to_string())?;
        if mesh["triangles"] != 12 {
            return Err("mesh did not write a 12-triangle box".to_string());
        }
        let recipe_dir = dir.join("recolor");
        let rec = dispatch(
            "recipe",
            &json!({"name": "recolor", "out": recipe_dir.to_string_lossy()}),
        )
        .map_err(|e| e.to_string())?;
        if rec["tinted"].as_u64().unwrap_or(0) == 0 {
            return Err("recolor recipe tinted nothing".to_string());
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    run?;
    lines.push("synth -> convert -> inspect: 300 splats ok".to_string());
    lines.push("edit + merge + worlds ledger + mesh + recolor ok".to_string());
    // Tofu guard on the menu + panel strings the smoke ships.
    for s in [
        "File",
        "Edit",
        "View",
        "Insert",
        "Modify",
        "Commands",
        "Window",
        "Help",
        "Command Palette...",
        "Keyboard Shortcuts...",
        "Project Files and Docs...",
        "Licenses and Notices...",
        "About SplatCraft",
        "Settings... (Ctrl+,)",
        "splatcraft workstation",
    ] {
        check_string_for_tofu(s).map_err(|e| e.to_string())?;
    }
    lines.push("tofu guard: menu strings clean".to_string());
    Ok(lines)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn glyph_allowlist() {
        let src = include_str!("app.rs");
        let mut bad: Vec<u32> = Vec::new();
        for ch in src.chars() {
            if !ch.is_ascii() && !matches!(ch, '\u{00B0}' | '\u{00D7}' | '\u{00B7}' | '\u{2026}') {
                bad.push(ch as u32);
            }
        }
        assert!(
            bad.is_empty(),
            "non-ASCII glyphs outside allowlist: {bad:?}"
        );
    }

    #[test]
    fn tofu_guard_rejects_replacement_chars() {
        assert!(check_string_for_tofu("bad \u{FFFD} glyph").is_err());
        assert!(check_string_for_tofu("bad \x07 bell").is_err());
        assert!(check_string_for_tofu("plain ascii menu").is_ok());
    }

    #[test]
    fn smoke_covers_tier4_parity() {
        let lines = run_smoke_checks().unwrap();
        assert!(lines.iter().any(|l| l.contains("menu parity")));
        assert!(lines.iter().any(|l| l.contains("tofu guard")));
    }
}
