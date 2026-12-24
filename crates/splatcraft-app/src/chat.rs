//! Chat dock (Window > Chat, Ctrl+J).
//!
//! The dock, the tool loop, the confirm cards and the model call come from the
//! shared `craft_biz_ui::chat`. This file only says what splatcraft offers:
//! its tool table, its skill and what is open in the window. Every tool goes
//! through `splatcraft_core::tools::call`, the same path the MCP server uses.

use craft_biz_ui::chat::{ChatHost, ToolJob, ToolSpec};
use serde_json::{json, Value};
use splatcraft_core::{dispatch, error_json, skills, tools};

/// Lives for one frame.
pub struct SplatHost {
    /// What the user has open; part of the prompt.
    pub selection: Value,
}

impl ChatHost for SplatHost {
    fn app_name(&self) -> String {
        "SplatCraft".to_string()
    }

    fn app_id(&self) -> String {
        "splatcraft".to_string()
    }

    fn skills(&self) -> Vec<(String, String)> {
        skills::SKILLS
            .iter()
            .map(|s| (s.name.to_string(), s.text.to_string()))
            .collect()
    }

    fn tools(&self) -> Vec<ToolSpec> {
        tools::tools_list()
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(ToolSpec::from_mcp)
                    // The model does not switch or unload itself.
                    .filter(|t| !t.name.starts_with("splat_llm_"))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn status(&mut self) -> Value {
        dispatch("status", &json!({})).unwrap_or_else(|e| error_json(&e))
    }

    fn selection(&mut self) -> Option<Value> {
        Some(self.selection.clone())
    }

    fn call_tool(&mut self, name: &str, args: &Value, _actor: &str) -> Result<Value, String> {
        run(name, args)
    }

    fn call_is_read_only(&self, spec: &ToolSpec, args: &Value) -> bool {
        tools::reads_only(&spec.name, args)
    }

    fn confirm_note(&self, name: &str, args: &Value) -> Option<String> {
        tools::confirm_note(name, args)
    }

    /// Renders, conversions and World Labs calls take seconds or more.
    fn tool_job(&mut self, name: &str, args: &Value, _actor: &str) -> Option<ToolJob> {
        let (name, args) = (name.to_string(), args.clone());
        Some(Box::new(move || run(&name, &args)))
    }
}

/// `success: false` is a failed call, so the dock and the model see an error.
fn run(name: &str, args: &Value) -> Result<Value, String> {
    let v = tools::call(name, args);
    if v["success"] == false {
        Err(crate::settings::error_text(&v))
    } else {
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn a_paid_call_needs_a_confirm_and_a_failed_call_is_an_error() {
        let mut host = SplatHost {
            selection: json!({}),
        };
        let specs = host.tools();
        let worlds = specs.iter().find(|s| s.name == "splat_worlds").unwrap();
        assert!(host.call_is_read_only(worlds, &json!({"action": "ledger"})));
        let paid = json!({"action": "generate", "prompt": "x", "confirm_spend": true});
        assert!(!host.call_is_read_only(worlds, &paid));
        assert!(host.confirm_note("splat_worlds", &paid).is_some());
        let job = host
            .tool_job(
                "splat_inspect",
                &json!({"path": "no/such/file.ply"}),
                "chat:test",
            )
            .unwrap();
        assert!(job().is_err());
    }

    /// Polls like the window does, until the model answers or asks to confirm.
    fn settle(chat: &mut craft_biz_ui::chat::ChatPanel, host: &mut SplatHost) {
        let start = std::time::Instant::now();
        while chat.busy() {
            assert!(start.elapsed().as_secs() < 240, "no answer in 240 s");
            std::thread::sleep(std::time::Duration::from_millis(50));
            chat.poll(host);
        }
    }

    /// Real model, real tools. Uses the provider in ~/.craft/ai_config.json and
    /// sends nothing when that is a cloud one. Never allows a confirm card.
    /// Run: `cargo test -p splatcraft live_local_model -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a local model (Ollama or LM Studio)"]
    fn live_local_model_reads_by_itself_and_waits_before_it_writes() {
        use craft_biz_ui::chat::{ChatEntry, ChatPanel};
        let dir = std::env::temp_dir().join(format!("splatcraft-chat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ply = dir.join("sample.ply").to_string_lossy().into_owned();
        dispatch("synth", &json!({"path": ply, "count": 1234})).unwrap();
        let mut host = SplatHost {
            selection: json!({"input_path": ply}),
        };
        let mut chat = ChatPanel::new();
        chat.save_transcripts = false;

        chat.send(&mut host, "How many splats are in the open file? Check it.");
        assert!(!chat.awaiting_cloud_confirm(), "a cloud provider is set");
        settle(&mut chat, &mut host);
        println!("{:#?}", chat.entries());
        assert!(chat.entries().iter().any(|e| matches!(
            e, ChatEntry::Tool { name, ok: true, how: "auto", .. } if name == "splat_inspect")));
        assert!(
            matches!(chat.entries().last(), Some(ChatEntry::Assistant(t))
            if t.replace([',', '.', ' '], "").contains("1234"))
        );

        let out = dir.join("small.spz");
        let ask = format!("Convert the open file to {}", out.display());
        chat.send(&mut host, &ask);
        settle(&mut chat, &mut host);
        println!("asks to run: {:?}", chat.awaiting_confirm());
        assert!(chat
            .awaiting_confirm()
            .is_some_and(|c| c.name == "splat_convert"));
        chat.deny(&mut host);
        settle(&mut chat, &mut host);
        assert!(!out.exists(), "Deny must not write");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_chat_dock_light() {
        let mut skin = craft_biz_ui::skins::SkinState {
            app: String::new(),
            ..Default::default()
        };
        skin.select(craft_biz_ui::skins::SkinId::DaylightStudio);
        let mut chat = craft_biz_ui::chat::ChatPanel::new();
        // Fixed config, so the render never depends on ~/.craft.
        chat.set_config(craft_biz_ui::chat::CraftAiConfig {
            provider: "openai".to_string(),
            model: "example-model".to_string(),
            ..Default::default()
        });
        chat.open = true;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(eframe::egui::vec2(700.0, 520.0))
            .build_ui(move |ui| {
                skin.apply_to_ctx(ui.ctx());
                let mut host = SplatHost {
                    selection: json!({}),
                };
                chat.dock(ui, &mut host);
            });
        harness.run();
        harness.snapshot("chat_dock_light");
    }
}
