#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod pdf_engine;
mod theme;

use std::path::PathBuf;

use app::LumaPdfApp;
use eframe::egui;

fn load_app_icon() -> egui::IconData {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/icon.rgba");
    egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() -> eframe::Result<()> {
    let initial_path: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LumaPDF")
            .with_icon(load_app_icon())
            .with_inner_size([1160.0, 760.0])
            .with_min_inner_size([640.0, 440.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "LumaPDF",
        options,
        Box::new(move |cc| Ok(Box::new(LumaPdfApp::new(cc, initial_path)))),
    )
}
