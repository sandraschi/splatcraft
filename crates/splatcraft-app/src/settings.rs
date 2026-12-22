//! Settings window (Ctrl+,): General, Appearance, World Labs, LLM, DIY Engines, Data.
//!
//! API keys are written through `splatcraft_core::secrets` into the OS
//! credential store. This window never shows a stored value, only whether one
//! is set and where it comes from. Network checks run on a worker thread so
//! the window never freezes while World Labs answers.

use craft_biz_ui::chat::LlmSettingsPanel;
use craft_biz_ui::skins::{self, SkinState};
use eframe::egui;
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// World Labs account page: API keys and API credits.
pub const WORLDLABS_PLATFORM_URL: &str = "https://platform.worldlabs.ai/";
/// World Labs billing page for API credits.
pub const WORLDLABS_BILLING_URL: &str = "https://platform.worldlabs.ai/billing";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    General,
    Appearance,
    WorldLabs,
    Llm,
    Engines,
    Data,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::General,
        Tab::Appearance,
        Tab::WorldLabs,
        Tab::Llm,
        Tab::Engines,
        Tab::Data,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Appearance => "Appearance",
            Tab::WorldLabs => "World Labs",
            Tab::Llm => "LLM",
            Tab::Engines => "DIY Engines",
            Tab::Data => "Data",
        }
    }
}

/// What the World Labs account check found. Built off the UI thread.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountReport {
    /// Remaining API credits from `GET /credits`, when the call worked.
    pub remaining: Option<f64>,
    /// Error text from the credits call (bad key, no key, offline, ...).
    pub credits_error: Option<String>,
    pub spent: Option<u64>,
    pub cap: Option<u64>,
    pub headroom: Option<u64>,
    /// Where the cap comes from: `env`, `settings` or `default`.
    pub cap_source: Option<String>,
    pub ledger_path: Option<String>,
}

impl AccountReport {
    /// Reads the core `worlds account` report (one call: key, balance, ledger).
    pub fn from_account(v: &Value) -> AccountReport {
        let mut r = AccountReport::default();
        if v["success"] != true {
            r.credits_error = Some(error_text(v));
            return r;
        }
        let body = &v["credits"];
        if !body.is_null() {
            r.remaining = body
                .get("remaining_credits")
                .or_else(|| body.get("credits"))
                .or_else(|| body.get("balance"))
                .and_then(Value::as_f64);
            if r.remaining.is_none() {
                r.credits_error = Some(format!("unexpected credits reply: {body}"));
            }
        }
        if let Some(e) = v["credits_error"].as_str() {
            r.credits_error = Some(e.to_string());
        }
        if let Some(e) = v["key_error"].as_str() {
            r.credits_error = Some(format!("key status unreadable: {e}"));
        }
        let l = &v["ledger"];
        r.spent = l["spent_credits"].as_u64();
        r.cap = l["cap_credits"].as_u64();
        r.headroom = l["headroom_credits"].as_u64();
        r.cap_source = l["cap_source"].as_str().map(str::to_string);
        r.ledger_path = l["path"].as_str().map(str::to_string);
        r
    }
}

/// Human text for an `error_json` value.
pub fn error_text(v: &Value) -> String {
    let msg = v
        .get("error")
        .and_then(Value::as_str)
        .or_else(|| v.get("message").and_then(Value::as_str))
        .unwrap_or("unknown error");
    match v.get("error_type").and_then(Value::as_str) {
        Some(t) if !t.is_empty() => format!("{t}: {msg}"),
        _ => msg.to_string(),
    }
}

/// Where the World Labs key comes from, from `secrets::status()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyState {
    Unknown(String),
    NotSet,
    Set { source: String, env: String },
}

impl KeyState {
    pub fn from_status(status: &Value) -> KeyState {
        let rows = match status["secrets"].as_array() {
            Some(r) => r,
            None => return KeyState::Unknown(error_text(status)),
        };
        let Some(row) = rows.iter().find(|r| r["name"] == "worlds") else {
            return KeyState::Unknown("no worlds entry in secret status".to_string());
        };
        if row["set"] == true {
            KeyState::Set {
                source: row["source"].as_str().unwrap_or("unknown").to_string(),
                env: row["env"]
                    .as_str()
                    .unwrap_or("WORLDLABS_API_KEY")
                    .to_string(),
            }
        } else {
            KeyState::NotSet
        }
    }

    pub fn describe(&self) -> String {
        match self {
            KeyState::Unknown(e) => format!("Key status unknown: {e}"),
            KeyState::NotSet => "No API key set.".to_string(),
            KeyState::Set { source, env } if source == "env" => {
                format!("Key set from the environment variable {env} (it overrides a stored key).")
            }
            KeyState::Set { .. } => "Key set in the OS credential store.".to_string(),
        }
    }
}

pub struct SettingsState {
    pub tab: Tab,
    key_input: String,
    key_state: Option<KeyState>,
    message: String,
    account: Option<AccountReport>,
    account_job: Option<Receiver<AccountReport>>,
    engines: Option<Value>,
    engines_job: Option<Receiver<Value>>,
    /// Last `settings get` result, or the error when settings.json is unreadable.
    stored: Option<Result<Value, String>>,
    cap_input: u64,
    tools_input: String,
    /// Last asset-server status (core `serve status`), refreshed every 10 s.
    server: Option<Value>,
    server_job: Option<Receiver<(String, Value)>>,
    server_checked: Option<Instant>,
    server_error: Option<String>,
    /// Shared provider / model / key panel, made when the LLM tab first shows.
    llm: Option<LlmSettingsPanel>,
    chat_transcripts: bool,
    chat_instructions: String,
    chat_message: String,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            tab: Tab::General,
            key_input: String::new(),
            key_state: None,
            message: String::new(),
            account: None,
            account_job: None,
            engines: None,
            engines_job: None,
            stored: None,
            cap_input: 4500,
            tools_input: String::new(),
            server: None,
            server_job: None,
            server_checked: None,
            server_error: None,
            llm: None,
            chat_transcripts: true,
            chat_instructions: String::new(),
            chat_message: String::new(),
        }
    }
}

/// What the app should do after drawing the window.
#[derive(Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    None,
    Close,
}

impl SettingsState {
    /// Called when the window opens: show `tab` and refresh the key status.
    pub fn open_at(&mut self, tab: Tab) {
        self.tab = tab;
        self.refresh_key_state();
        self.refresh_settings();
    }

    /// Reads `<data>/settings.json` through the core `settings` op (local, fast).
    fn refresh_settings(&mut self) {
        match dispatch("settings", &json!({"action": "get"})) {
            Ok(v) => {
                self.cap_input = v["stored"]["marble_cap"]
                    .as_u64()
                    .or_else(|| v["effective"]["marble_cap"].as_u64())
                    .unwrap_or(self.cap_input);
                self.tools_input = v["stored"]["tools_dir"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                self.chat_transcripts = v["stored"]["chat_transcripts"].as_bool().unwrap_or(true);
                self.chat_instructions = v["stored"]["chat_instructions"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                self.stored = Some(Ok(v));
            }
            Err(e) => self.stored = Some(Err(e.to_string())),
        }
    }

    /// Saves one settings field (`marble_cap` or `tools_dir`); null clears it.
    fn save_setting(&mut self, field: &str, value: Value, done: &str) {
        let args = json!({"action": "set", field: value});
        match dispatch("settings", &args) {
            Ok(_) => self.message = done.to_string(),
            Err(e) => self.message = format!("Not saved: {e}"),
        }
        self.refresh_settings();
    }

    /// Effective value and its source from the last `settings get`.
    fn effective(&self, key: &str) -> Option<(String, String)> {
        let v = self.stored.as_ref()?.as_ref().ok()?;
        let val = &v["effective"][key];
        let shown = val
            .as_str()
            .map(str::to_string)
            .or_else(|| (!val.is_null()).then(|| val.to_string()))?;
        let src = v["effective"][format!("{key}_source")]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        Some((shown, src))
    }

    fn refresh_key_state(&mut self) {
        let status = splatcraft_core::secrets::status().unwrap_or_else(|e| error_json(&e));
        self.key_state = Some(KeyState::from_status(&status));
    }

    pub fn checking_account(&self) -> bool {
        self.account_job.is_some()
    }

    /// Starts the account check (core `worlds account`) on a worker thread.
    pub fn start_account_check(&mut self) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let v = dispatch("worlds", &json!({"action": "account"}))
                .unwrap_or_else(|e| error_json(&e));
            let _ = tx.send(AccountReport::from_account(&v));
        });
        self.account_job = Some(rx);
    }

    fn start_engine_scan(&mut self) {
        self.start_engine_scan_with(false);
    }

    /// `versions`: also run each found tool's fixed version flag (a few seconds).
    fn start_engine_scan_with(&mut self, versions: bool) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let v = dispatch("engine_status", &json!({"versions": versions}))
                .unwrap_or_else(|e| error_json(&e));
            let _ = tx.send(v);
        });
        self.engines_job = Some(rx);
    }

    /// Collects finished worker results. Returns true while work is pending.
    fn poll(&mut self) -> bool {
        if let Some(rx) = &self.account_job {
            match rx.try_recv() {
                Ok(r) => {
                    self.account = Some(r);
                    self.account_job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.account_job = None;
                    self.message = "Account check stopped unexpectedly.".to_string();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.engines_job {
            match rx.try_recv() {
                Ok(v) => {
                    self.engines = Some(v);
                    self.engines_job = None;
                }
                Err(TryRecvError::Disconnected) => self.engines_job = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.server_job {
            match rx.try_recv() {
                Ok((action, v)) => {
                    self.server_job = None;
                    self.server_checked = Some(Instant::now());
                    if v["success"] == false {
                        if action != "status" {
                            self.server_error =
                                Some(v["error"].as_str().unwrap_or("unknown error").to_string());
                        }
                        self.server = None;
                    } else if action == "stop" {
                        self.server = Some(json!({"running": false}));
                    } else {
                        self.server = Some(v);
                    }
                }
                Err(TryRecvError::Disconnected) => self.server_job = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        self.account_job.is_some() || self.engines_job.is_some() || self.server_job.is_some()
    }

    /// Port of the running asset server, if the last check saw one.
    pub fn server_port(&self) -> Option<u64> {
        let v = self.server.as_ref()?;
        if v["running"] == true {
            v["port"].as_u64()
        } else {
            None
        }
    }

    /// Called every frame by the app: collects finished work and re-checks the
    /// asset server every 10 s (it can also be started from the CLI or MCP).
    /// Returns true while work is pending.
    pub fn tick(&mut self) -> bool {
        let due = self
            .server_checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10));
        if due && self.server_job.is_none() {
            self.start_server_job("status");
        }
        self.poll()
    }

    fn start_server_job(&mut self, action: &str) {
        if action != "status" {
            self.server_error = None;
        }
        let action = action.to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let v =
                dispatch("serve", &json!({"action": action})).unwrap_or_else(|e| error_json(&e));
            let _ = tx.send((action, v));
        });
        self.server_job = Some(rx);
        self.server_checked = Some(Instant::now());
    }

    fn server_card(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.heading("Asset server");
        ui.label(
            "Hands splats and meshes to apps that load from a URL (Resonite, Overte). \
             It listens on 127.0.0.1 only, so nothing outside this computer can reach it, \
             serves this data folder read-only, and stays off until you start it.",
        );
        let busy = self.server_job.is_some();
        ui.horizontal(|ui| match self.server_port() {
            Some(port) => {
                ui.label(format!("Running: http://127.0.0.1:{port}/files/"));
                if ui
                    .add_enabled(!busy, egui::Button::new("Stop server"))
                    .clicked()
                {
                    self.start_server_job("stop");
                }
            }
            None => {
                ui.label("Off.");
                if ui
                    .add_enabled(!busy, egui::Button::new("Start server"))
                    .clicked()
                {
                    self.start_server_job("start");
                }
            }
        });
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Working...");
            });
        }
        if let Some(e) = &self.server_error {
            ui.label(format!("Last start/stop failed: {e}"));
        }
        ui.small("Command line: splatcraft-cli serve start | stop | status | url --path FILE");
    }

    fn save_key(&mut self) {
        match splatcraft_core::secrets::set("worlds", &self.key_input) {
            Ok(_) => {
                self.message =
                    "Saved to the OS credential store. Checking the account...".to_string();
                self.key_input.clear();
                self.refresh_key_state();
                self.start_account_check();
            }
            Err(e) => self.message = format!("Not saved: {e}"),
        }
    }

    fn clear_key(&mut self) {
        match splatcraft_core::secrets::delete("worlds") {
            Ok(v) if v["removed"] == true => {
                self.message = "Stored key removed.".to_string();
                self.account = None;
            }
            Ok(_) => self.message = "No stored key to remove.".to_string(),
            Err(e) => self.message = format!("Could not remove the key: {e}"),
        }
        self.refresh_key_state();
    }

    /// Draws the window. `open` is cleared when the user closes it.
    pub fn show(&mut self, ctx: &egui::Context, skin: &mut SkinState) -> SettingsEvent {
        if self.poll() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        let mut event = SettingsEvent::None;
        let mut open = true;
        egui::Window::new("Settings (Ctrl+,)")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in Tab::ALL {
                        if ui.selectable_label(self.tab == tab, tab.label()).clicked() {
                            self.tab = tab;
                            if tab == Tab::WorldLabs {
                                self.refresh_key_state();
                            }
                            if tab == Tab::Engines
                                && self.engines.is_none()
                                && self.engines_job.is_none()
                            {
                                self.start_engine_scan();
                            }
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .max_height(520.0)
                    .show(ui, |ui| match self.tab {
                        Tab::General => general_tab(ui),
                        Tab::Appearance => skins::skin_settings_card(ui, skin),
                        Tab::WorldLabs => self.worlds_tab(ui),
                        Tab::Llm => self.llm_tab(ui),
                        Tab::Engines => self.engines_tab(ui),
                        Tab::Data => {
                            data_tab(ui, self.stored.as_ref());
                            self.server_card(ui);
                        }
                    });
                ui.separator();
                if ui.button("Close (Esc)").clicked() {
                    event = SettingsEvent::Close;
                }
            });
        if !open {
            event = SettingsEvent::Close;
        }
        event
    }

    /// Saved chat choices: keep transcripts, and the user's own instructions.
    /// Reads settings.json once if the Settings window has not done so yet.
    pub fn chat_prefs(&mut self) -> (bool, String) {
        if self.stored.is_none() {
            self.refresh_settings();
        }
        let saved = self.stored.as_ref().and_then(|r| r.as_ref().ok());
        let s = saved.map(|v| &v["stored"]);
        (
            s.and_then(|s| s["chat_transcripts"].as_bool())
                .unwrap_or(true),
            s.and_then(|s| s["chat_instructions"].as_str())
                .unwrap_or_default()
                .to_string(),
        )
    }

    fn llm_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Cloud keys entered here are saved as plain text in ~/.craft/ai_config.json, \
             which all craft apps share. To keep a key out of that file, leave the field \
             empty and set the provider's environment variable instead, e.g. ANTHROPIC_API_KEY.",
        );
        ui.separator();
        self.llm
            .get_or_insert_with(|| LlmSettingsPanel::new("splatcraft"))
            .show(ui);
        ui.separator();
        ui.heading("Chat (Ctrl+J)");
        ui.checkbox(
            &mut self.chat_transcripts,
            "Keep chat transcripts (Windows: AppData\\Local\\splatcraft\\chat)",
        );
        let caption = ui.label("Your own instructions, sent with every chat message:");
        ui.add(
            egui::TextEdit::multiline(&mut self.chat_instructions)
                .desired_rows(3)
                .desired_width(560.0)
                .hint_text("e.g. Answer in German. Write new files to my exports folder."),
        )
        .labelled_by(caption.id);
        if ui.button("Save chat settings").clicked() {
            let args = json!({
                "action": "set",
                "chat_transcripts": self.chat_transcripts,
                "chat_instructions": self.chat_instructions,
            });
            self.chat_message = match dispatch("settings", &args) {
                Ok(_) => {
                    self.refresh_settings();
                    "Chat settings saved.".to_string()
                }
                Err(e) => format!("Not saved: {e}"),
            };
        }
        if !self.chat_message.is_empty() {
            ui.label(&self.chat_message);
        }
    }

    fn worlds_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("World Labs Marble");
        ui.label(
            "Cloud splat generation from text, images or video at worldlabs.ai. \
             Each world costs API credits (about 1500 for marble-1.1). The DIY path \
             (your own photos or video, trained locally) is free.",
        );
        ui.label(
            "API credits are bought at platform.worldlabs.ai and are separate from \
             credits in the marble.worldlabs.ai web app.",
        );
        ui.horizontal(|ui| {
            ui.hyperlink_to("Get an API key", WORLDLABS_PLATFORM_URL);
            ui.label("|");
            ui.hyperlink_to("Buy API credits", WORLDLABS_BILLING_URL);
        });
        ui.add_space(6.0);

        let state_text = self
            .key_state
            .as_ref()
            .map(KeyState::describe)
            .unwrap_or_else(|| "Key status not read yet.".to_string());
        ui.label(egui::RichText::new(state_text).strong());

        ui.horizontal(|ui| {
            ui.label("API key");
            ui.add(
                egui::TextEdit::singleline(&mut self.key_input)
                    .password(true)
                    .hint_text("paste the key here")
                    .desired_width(320.0),
            );
        });
        ui.horizontal(|ui| {
            let can_save = !self.key_input.trim().is_empty();
            if ui
                .add_enabled(can_save, egui::Button::new("Save key"))
                .on_hover_text("Stores the key in the Windows Credential Manager")
                .clicked()
            {
                self.save_key();
            }
            if ui
                .add_enabled(!self.checking_account(), egui::Button::new("Check account"))
                .on_hover_text("Live credit balance and splatcraft's own spend, no credits used")
                .clicked()
            {
                self.message.clear();
                self.start_account_check();
            }
            if ui
                .button("Remove stored key")
                .on_hover_text("Deletes the key from the credential store")
                .clicked()
            {
                self.clear_key();
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }

        ui.add_space(6.0);
        ui.label(egui::RichText::new("Account").strong());
        if self.checking_account() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Asking World Labs...");
            });
        }
        match &self.account {
            None if !self.checking_account() => {
                ui.label("Not checked yet. Press Check account.");
            }
            None => {}
            Some(r) => account_lines(ui, r),
        }

        ui.add_space(6.0);
        ui.label(egui::RichText::new("Spend cap").strong());
        ui.label(
            "splatcraft refuses any World Labs generation that would take its total \
             spend past this cap. Saved in settings.json.",
        );
        ui.horizontal(|ui| {
            let label = ui.label("Cap (credits)");
            ui.add(
                egui::DragValue::new(&mut self.cap_input)
                    .range(0..=1_000_000)
                    .speed(100.0),
            )
            .labelled_by(label.id);
            if ui.button("Save cap").clicked() {
                let cap = self.cap_input;
                self.save_setting("marble_cap", json!(cap), "Spend cap saved.");
            }
            if ui
                .button("Use default")
                .on_hover_text("Removes the saved cap (default 4500)")
                .clicked()
            {
                self.save_setting("marble_cap", Value::Null, "Saved cap removed.");
            }
        });
        if let Some((cap, src)) = self.effective("marble_cap") {
            let why = match src.as_str() {
                "env" => " (SPLATCRAFT_MARBLE_CAP overrides the saved value)",
                "settings" => " (saved here)",
                _ => " (default)",
            };
            ui.label(format!("In force: {cap} credits{why}."));
        }
    }

    fn engines_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("DIY splat engines");
        ui.label(
            "The free, local path: ffmpeg pulls frames from video, COLMAP or GLOMAP solve \
             the cameras, Brush trains the splat; Apple SHARP makes a splat from one photo. \
             Lookup order: SPLATCRAFT_<TOOL> variable, PATH, then the tools folder.",
        );
        ui.horizontal(|ui| {
            let label = ui.label("Tools folder");
            ui.add(
                egui::TextEdit::singleline(&mut self.tools_input)
                    .hint_text("folder with ffmpeg, COLMAP, Brush ...")
                    .desired_width(300.0),
            )
            .labelled_by(label.id);
            if ui.button("Browse...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.tools_input = dir.display().to_string();
                }
            }
        });
        ui.horizontal(|ui| {
            let can_save = !self.tools_input.trim().is_empty();
            if ui
                .add_enabled(can_save, egui::Button::new("Save folder"))
                .clicked()
            {
                let dir = self.tools_input.trim().to_string();
                self.save_setting("tools_dir", json!(dir), "Tools folder saved. Rescanning...");
                self.start_engine_scan();
            }
            if ui.button("Clear").clicked() {
                self.save_setting("tools_dir", Value::Null, "Saved tools folder removed.");
                self.start_engine_scan();
            }
        });
        if let Some((dir, src)) = self.effective("tools_dir") {
            let why = match src.as_str() {
                "env" => " (SPLATCRAFT_TOOLS overrides the saved folder)",
                "settings" => " (saved here)",
                _ => " (./tools next to splatcraft)",
            };
            ui.label(format!("In use: {dir}{why}"));
        } else {
            ui.label("No tools folder in use; engines are looked up on PATH only.");
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.engines_job.is_none(), egui::Button::new("Scan again"))
                .clicked()
            {
                self.start_engine_scan();
            }
            if ui
                .add_enabled(
                    self.engines_job.is_none(),
                    egui::Button::new("Check versions"),
                )
                .on_hover_text("Runs each found tool once with a fixed version flag")
                .clicked()
            {
                self.start_engine_scan_with(true);
            }
            if self.engines_job.is_some() {
                ui.spinner();
                ui.label("Scanning...");
            }
        });
        if let Some(v) = &self.engines {
            if let Some(rows) = v["engines"].as_array() {
                ui.label(format!(
                    "{} of {} engines found.",
                    v["up"].as_u64().unwrap_or(0),
                    v["total"].as_u64().unwrap_or(rows.len() as u64)
                ));
                egui::Grid::new("engines_grid")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        for r in rows {
                            ui.label(r["engine"].as_str().unwrap_or("?"));
                            let up = r["status"] == "up";
                            ui.label(if up { "found" } else { "missing" });
                            ui.label(version_text(r));
                            let detail = if up {
                                r["path"].as_str().unwrap_or("").to_string()
                            } else {
                                r["purpose"].as_str().unwrap_or("").to_string()
                            };
                            ui.label(detail);
                            ui.end_row();
                        }
                    });
            } else {
                ui.label(format!("Engine scan failed: {}", error_text(v)));
            }
        }
        ui.add_space(6.0);
        ui.label("Downloads:");
        ui.hyperlink_to("ffmpeg", "https://ffmpeg.org/download.html");
        ui.hyperlink_to("COLMAP", "https://github.com/colmap/colmap/releases");
        ui.hyperlink_to("Brush", "https://github.com/ArthurBrussee/brush/releases");
    }
}

/// Version cell of the engines grid: the version, why there is none, or blank
/// when versions were not checked.
pub(crate) fn version_text(r: &Value) -> String {
    if let Some(v) = r["version"].as_str() {
        v.chars().take(48).collect()
    } else if let Some(e) = r["version_error"].as_str() {
        format!("version check failed: {e}")
            .chars()
            .take(60)
            .collect()
    } else if r.get("version_note").is_some() {
        "no version flag".to_string()
    } else {
        String::new()
    }
}

fn account_lines(ui: &mut egui::Ui, r: &AccountReport) {
    match (r.remaining, &r.credits_error) {
        (Some(n), _) => {
            ui.label(format!("Remaining API credits: {n:.0}"));
        }
        (None, Some(e)) => {
            ui.label(format!("Credit balance unavailable: {e}"));
        }
        (None, None) => {
            ui.label("Credit balance unavailable.");
        }
    }
    if let (Some(spent), Some(cap)) = (r.spent, r.cap) {
        ui.label(format!(
            "Spent by splatcraft: {spent} of a {cap} credit cap ({} left).",
            r.headroom.unwrap_or(cap.saturating_sub(spent))
        ));
    }
    if let Some(p) = &r.ledger_path {
        ui.small(format!("Spend ledger: {p}"));
    }
}

fn general_tab(ui: &mut egui::Ui) {
    ui.heading("General");
    let ctx = ui.ctx().clone();
    let mut zoom = ctx.zoom_factor();
    ui.horizontal(|ui| {
        ui.label("UI zoom");
        if ui
            .add(egui::Slider::new(&mut zoom, 0.6..=2.5).step_by(0.05))
            .changed()
        {
            ctx.set_zoom_factor(zoom);
        }
        if ui.button("Reset").clicked() {
            ctx.set_zoom_factor(1.0);
        }
    });
    ui.small("Ctrl + mouse wheel zooms the whole window too.");
}

/// Status-bar tagline. Says plainly when the asset server is listening.
pub fn tagline(server_port: Option<u64>) -> String {
    match server_port {
        Some(port) => {
            format!("100% Safe Rust - asset server ON at 127.0.0.1:{port} (this computer only)")
        }
        None => "100% Safe Rust - dispatch only - asset server off".to_string(),
    }
}

fn data_tab(ui: &mut egui::Ui, stored: Option<&Result<Value, String>>) {
    ui.heading("Data");
    match stored {
        Some(Ok(v)) => {
            ui.label(format!(
                "Saved settings: {}",
                v["path"].as_str().unwrap_or("settings.json")
            ));
            let cap = v["stored"]["marble_cap"]
                .as_u64()
                .map_or_else(|| "not saved".to_string(), |c| c.to_string());
            let tools = v["stored"]["tools_dir"].as_str().unwrap_or("not saved");
            ui.small(format!("marble_cap: {cap}   tools_dir: {tools}"));
        }
        Some(Err(e)) => {
            ui.label(format!("Saved settings cannot be read: {e}"));
        }
        None => {
            ui.label("Saved settings not read yet.");
        }
    }
    ui.add_space(6.0);
    ui.label("Environment variables (they override saved settings):");
    for (var, meaning, default) in [
        (
            "SPLATCRAFT_DATA",
            "data folder (worlds, jobs, ledger)",
            "./data",
        ),
        (
            "SPLATCRAFT_ROOT",
            "folder that file paths must stay inside",
            "not limited",
        ),
        ("SPLATCRAFT_TOOLS", "folder with DIY engines", "not set"),
        (
            "SPLATCRAFT_MARBLE_CAP",
            "World Labs spend cap in credits",
            "4500",
        ),
    ] {
        let value = std::env::var(var).unwrap_or_else(|_| format!("{default} (default)"));
        ui.label(format!("{var}: {value}"));
        ui.small(meaning);
    }
    ui.small("Restart splatcraft after changing environment variables.");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger() -> Value {
        json!({"path": "data/marble-ledger.jsonl", "spent_credits": 1500,
               "cap_credits": 4500, "cap_source": "settings", "headroom_credits": 3000})
    }

    #[test]
    fn account_report_reads_balance_and_ledger() {
        let v = json!({"success": true, "key_set": true, "api_reachable": true,
                       "credits": {"remaining_credits": 7400.0}, "credits_error": null,
                       "key_error": null, "ledger": ledger()});
        let r = AccountReport::from_account(&v);
        assert_eq!(r.remaining, Some(7400.0));
        assert_eq!(r.spent, Some(1500));
        assert_eq!(r.headroom, Some(3000));
        assert_eq!(r.cap_source.as_deref(), Some("settings"));
        assert_eq!(r.ledger_path.as_deref(), Some("data/marble-ledger.jsonl"));
        assert!(r.credits_error.is_none());
    }

    #[test]
    fn account_report_keeps_the_credits_and_key_errors() {
        let no_key = json!({"success": true, "key_set": false, "api_reachable": null,
                            "credits": null, "credits_error": "no World Labs API key set",
                            "key_error": null, "ledger": ledger()});
        let r = AccountReport::from_account(&no_key);
        assert_eq!(r.remaining, None);
        assert_eq!(
            r.credits_error.as_deref(),
            Some("no World Labs API key set")
        );
        assert_eq!(r.cap, Some(4500));

        let locked = json!({"success": true, "credits": null, "credits_error": null,
                            "key_error": "store locked", "ledger": ledger()});
        let r = AccountReport::from_account(&locked);
        assert_eq!(
            r.credits_error.as_deref(),
            Some("key status unreadable: store locked")
        );

        let failed = json!({"success": false, "error_type": "io", "error": "disk full"});
        let r = AccountReport::from_account(&failed);
        assert_eq!(r.credits_error.as_deref(), Some("io: disk full"));
    }

    #[test]
    fn key_state_never_carries_the_value() {
        let status = json!({"success": true, "secrets": [
            {"name": "worlds", "env": "WORLDLABS_API_KEY", "set": true, "source": "credential_store"}
        ]});
        let s = KeyState::from_status(&status);
        assert_eq!(s.describe(), "Key set in the OS credential store.");
        let env = json!({"success": true, "secrets": [
            {"name": "worlds", "env": "WORLDLABS_API_KEY", "set": true, "source": "env"}
        ]});
        assert!(KeyState::from_status(&env)
            .describe()
            .contains("WORLDLABS_API_KEY"));
        let none = json!({"success": true, "secrets": [{"name": "worlds", "set": false}]});
        assert_eq!(KeyState::from_status(&none), KeyState::NotSet);
    }

    /// Renders the Settings window on one tab under one skin. No network and no
    /// credential-store read: the key state and account are pinned.
    fn snap(skin_id: skins::SkinId, tab: Tab, name: &str) {
        let mut skin = SkinState {
            app: "splatcraft-test".to_string(),
            ..SkinState::default()
        };
        skin.skin = skin_id;
        skin.decor = skin_id.recommended_decor();
        skin.backdrop = skins::BackdropStyle::Solid;
        skin.animate_backdrop = false;
        let mut state = SettingsState {
            tab,
            key_state: Some(KeyState::Set {
                source: "credential_store".to_string(),
                env: "WORLDLABS_API_KEY".to_string(),
            }),
            account: Some(AccountReport {
                remaining: Some(7400.0),
                credits_error: None,
                spent: Some(1500),
                cap: Some(4500),
                headroom: Some(3000),
                cap_source: Some("default".to_string()),
                ledger_path: Some("data/marble-ledger.jsonl".to_string()),
            }),
            tools_input: "D:\\Dev\\tools\\splatcraft".to_string(),
            // Pinned so the render never depends on a real asset server.
            server: Some(json!({"running": true, "port": 11093})),
            ..SettingsState::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                skin.apply_to_ctx(&ctx);
                let _ = state.show(&ctx, &mut skin);
            });
        harness.run();
        harness.snapshot(name);
    }

    /// Pixel test through wgpu. The PNGs are Mesa lavapipe renders on Linux;
    /// the winops service session on Goliath cannot create a wgpu device, so
    /// the test is skipped on Windows (same rule as devcraft).
    // One harness per test: egui_kittest panics when several snapshot
    // results are dropped in one test. Regenerate with UPDATE_SNAPSHOTS=1 on Linux.

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_worldlabs_dark() {
        snap(
            skins::SkinId::BattleConsole,
            Tab::WorldLabs,
            "settings_worldlabs_dark",
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_worldlabs_light() {
        snap(
            skins::SkinId::DaylightStudio,
            Tab::WorldLabs,
            "settings_worldlabs_light",
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_engines_light() {
        snap(
            skins::SkinId::DaylightStudio,
            Tab::Engines,
            "settings_engines_light",
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_appearance_dark() {
        snap(
            skins::SkinId::BattleConsole,
            Tab::Appearance,
            "settings_appearance_dark",
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_appearance_light() {
        snap(
            skins::SkinId::DaylightStudio,
            Tab::Appearance,
            "settings_appearance_light",
        );
    }

    /// The harness fails when a control has no accessible name, and when the
    /// window never settles. No golden: the panel shows the machine's own config.
    #[test]
    fn llm_tab_settles_and_every_field_has_a_name() {
        let mut skin = SkinState {
            app: String::new(),
            ..SkinState::default()
        };
        let mut state = SettingsState {
            tab: Tab::Llm,
            ..SettingsState::default()
        };
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(760.0, 720.0))
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                skin.apply_to_ctx(&ctx);
                let _ = state.show(&ctx, &mut skin);
            })
            .run();
    }

    #[test]
    fn version_cell_says_what_it_knows() {
        assert_eq!(
            version_text(&json!({"version": "Blender 4.4.0"})),
            "Blender 4.4.0"
        );
        assert_eq!(
            version_text(&json!({"version_note": "no checked version flag"})),
            "no version flag"
        );
        assert!(version_text(&json!({"version_error": "timed out"})).contains("timed out"));
        assert_eq!(version_text(&json!({"engine": "x"})), "");
    }

    #[test]
    fn tagline_says_when_the_server_listens() {
        assert!(tagline(None).contains("asset server off"));
        let on = tagline(Some(11093));
        assert!(on.contains("ON") && on.contains("127.0.0.1:11093"), "{on}");
        let mut s = SettingsState::default();
        assert_eq!(s.server_port(), None);
        s.server = Some(json!({"running": true, "port": 11093}));
        assert_eq!(s.server_port(), Some(11093));
        s.server = Some(json!({"running": false, "port": 11093}));
        assert_eq!(s.server_port(), None);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_settings_data_light() {
        snap(
            skins::SkinId::DaylightStudio,
            Tab::Data,
            "settings_data_light",
        );
    }

    #[test]
    fn settings_text_is_ascii() {
        let src = include_str!("settings.rs");
        assert!(src.is_ascii(), "settings.rs must stay ASCII (tofu guard)");
    }
}
