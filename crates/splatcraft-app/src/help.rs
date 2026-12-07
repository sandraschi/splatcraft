//! Help browser (F1, Help > Help Topics): topics from `docs/help/*.md`,
//! compiled in, rendered with egui_commonmark. F1 opens the topic for what is
//! in front (a Settings tab, the Work Board). `HELP.md` indexes the topics; a
//! test keeps the two in step.

use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

/// (id, title, markdown)
pub const TOPICS: &[(&str, &str, &str)] = &[
    (
        "getting-started",
        "Getting started",
        include_str!("../../../docs/help/getting-started.md"),
    ),
    (
        "two-ways",
        "Two ways to make splats",
        include_str!("../../../docs/help/two-ways.md"),
    ),
    (
        "diy-pipeline",
        "DIY pipeline",
        include_str!("../../../docs/help/diy-pipeline.md"),
    ),
    (
        "worldlabs",
        "World Labs credits and costs",
        include_str!("../../../docs/help/worldlabs.md"),
    ),
    (
        "editing",
        "Editing",
        include_str!("../../../docs/help/editing.md"),
    ),
    (
        "formats",
        "Formats",
        include_str!("../../../docs/help/formats.md"),
    ),
    (
        "exports",
        "Exports and VR hand-offs",
        include_str!("../../../docs/help/exports.md"),
    ),
    (
        "board",
        "Work Board",
        include_str!("../../../docs/help/board.md"),
    ),
    (
        "llm",
        "LLM and chat",
        include_str!("../../../docs/help/llm.md"),
    ),
    (
        "troubleshooting",
        "Troubleshooting",
        include_str!("../../../docs/help/troubleshooting.md"),
    ),
    (
        "shortcuts",
        "Keyboard shortcuts",
        include_str!("../../../docs/help/shortcuts.md"),
    ),
];

#[derive(Default)]
pub struct HelpBrowser {
    pub open: bool,
    topic: usize,
    cache: CommonMarkCache,
}

/// Index of topic `id`, or the first topic.
pub fn topic_index(id: &str) -> usize {
    TOPICS.iter().position(|(t, _, _)| *t == id).unwrap_or(0)
}

impl HelpBrowser {
    pub fn open_at(&mut self, id: &str) {
        self.topic = topic_index(id);
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Help")
            .open(&mut open)
            .default_size([820.0, 560.0])
            .resizable(true)
            .show(ctx, |ui| {
                egui::Panel::left("help_topics")
                    .resizable(false)
                    .default_size(210.0)
                    .show(ui, |ui| {
                        for (i, (_, title, _)) in TOPICS.iter().enumerate() {
                            if ui.selectable_label(self.topic == i, *title).clicked() {
                                self.topic = i;
                            }
                        }
                    });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(("help_body", self.topic))
                    .show(ui, |ui| {
                        let md = TOPICS.get(self.topic).map_or("", |t| t.2);
                        CommonMarkViewer::new().show(ui, &mut self.cache, md);
                    });
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_are_unique_titled_and_listed_in_help_md() {
        let help_md = include_str!("../../../HELP.md");
        for (i, (id, title, md)) in TOPICS.iter().enumerate() {
            assert!(
                TOPICS.iter().skip(i + 1).all(|(o, _, _)| o != id),
                "duplicate topic {id}"
            );
            let first = md.lines().next().unwrap_or("");
            assert_eq!(
                first,
                format!("# {title}"),
                "{id}: title must match its heading"
            );
            assert!(
                help_md.contains(&format!("docs/help/{id}.md")),
                "HELP.md must link docs/help/{id}.md"
            );
            assert!(md.is_ascii(), "{id}: keep help ASCII (no tofu)");
            assert!(!md.contains("D:\\"), "{id}: no machine-specific paths");
        }
        assert_eq!(topic_index("board"), 7);
        assert_eq!(topic_index("nope"), 0);
    }

    /// Pixel test (Linux goldens, like the Settings ones): the Exports topic
    /// has headings, a table and code spans, in the light skin.
    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "the goldens are Linux (Mesa lavapipe) renders"
    )]
    fn snapshot_help_exports_light() {
        use craft_biz_ui::skins::{self, SkinState};
        let mut skin = SkinState {
            app: "splatcraft-test".to_string(),
            ..SkinState::default()
        };
        skin.skin = skins::SkinId::DaylightStudio;
        skin.decor = skin.skin.recommended_decor();
        skin.backdrop = skins::BackdropStyle::Solid;
        skin.animate_backdrop = false;
        let mut help = HelpBrowser::default();
        help.open_at("exports");
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 640.0))
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                skin.apply_to_ctx(&ctx);
                help.show(&ctx);
            });
        // Markdown tables lay out over several frames.
        harness.run_steps(40);
        harness.snapshot("help_exports_light");
    }
}
