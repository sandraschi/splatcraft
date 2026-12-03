//! Dual-track `File > New Splat...` wizard dialog.
//!
//! Presents both ways to create a Gaussian splat side-by-side:
//! 1. DIY Local (free, runs on local GPU): Video/Photos -> COLMAP/GLOMAP -> Brush,
//!    or Single Photo -> Apple SHARP (`.ply`).
//! 2. World Labs Marble (cloud API credits): Text / Image / Multi-Image / Video.

use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewSplatChoice {
    None,
    Close,
    DiyTrainVideoOrPhotos { use_glomap: bool },
    DiySharpPhoto,
    WorldLabs { kind: &'static str },
    OpenSettingsWorldLabs,
    OpenSettingsEngines,
}

pub fn show(ctx: &egui::Context) -> NewSplatChoice {
    let mut open = true;
    let mut choice = NewSplatChoice::None;
    egui::Window::new("New Splat - Choose Your Track")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.label("SplatCraft supports two creation tracks that converge into the same 3DGS viewport and edit bus:");
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                // Track 1: Pure DIY (Free, Local)
                cols[0].group(|ui| {
                    ui.label(egui::RichText::new("Track 1: Pure DIY (Free, Local GPU)").strong());
                    ui.small("Zero API credits. Everything runs locally on your machine.");
                    ui.add_space(6.0);
                    if ui.button("Video / Photos -> COLMAP + Brush").clicked() {
                        choice = NewSplatChoice::DiyTrainVideoOrPhotos { use_glomap: false };
                    }
                    ui.small("Classic orbit capture pipeline -> .ply or .spz.");
                    ui.add_space(4.0);
                    if ui.button("Video / Photos -> GLOMAP + Brush (Fast SfM)").clicked() {
                        choice = NewSplatChoice::DiyTrainVideoOrPhotos { use_glomap: true };
                    }
                    ui.small("Global SfM (10-100x faster than incremental COLMAP).");
                    ui.add_space(4.0);
                    if ui.button("Single Photo -> Apple SHARP (.ply < 1s)").clicked() {
                        choice = NewSplatChoice::DiySharpPhoto;
                    }
                    ui.small("Feed-forward monocular 3DGS via apple/ml-sharp.");
                    ui.add_space(6.0);
                    if ui.small_button("Check DIY Engines...").clicked() {
                        choice = NewSplatChoice::OpenSettingsEngines;
                    }
                });

                // Track 2: World Labs Marble (Cloud)
                cols[1].group(|ui| {
                    ui.label(egui::RichText::new("Track 2: World Labs Marble (Cloud)").strong());
                    ui.small("Uses World Labs API credits (~1500 cr/world). Dry run by default.");
                    ui.add_space(6.0);
                    if ui.button("Text -> 3D World (Marble 1.1)").clicked() {
                        choice = NewSplatChoice::WorldLabs { kind: "text" };
                    }
                    if ui.button("Single Image / Pano -> 3D World").clicked() {
                        choice = NewSplatChoice::WorldLabs { kind: "image" };
                    }
                    if ui.button("Multi-Image (Azimuths) -> 3D World").clicked() {
                        choice = NewSplatChoice::WorldLabs {
                            kind: "multi-image",
                        };
                    }
                    if ui.button("Video -> 3D World").clicked() {
                        choice = NewSplatChoice::WorldLabs { kind: "video" };
                    }
                    ui.add_space(6.0);
                    if ui.small_button("World Labs Key & Credits...").clicked() {
                        choice = NewSplatChoice::OpenSettingsWorldLabs;
                    }
                });
            });
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                choice = NewSplatChoice::Close;
            }
        });
    if !open && choice == NewSplatChoice::None {
        choice = NewSplatChoice::Close;
    }
    choice
}
