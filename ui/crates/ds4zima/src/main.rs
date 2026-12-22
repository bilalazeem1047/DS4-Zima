#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod controls;
mod core;
mod joycon;
mod mock;
mod mock_profiles;
mod model;
mod pages;
mod profile_name;
mod profile_xml;
mod protocol;
mod runtime;

use eframe::egui;
use std::path::PathBuf;
use zima_ui::window;

/// `%APPDATA%\DS4Zima` (the platform's data dir), else `data` beside the exe / cwd.
pub fn data_dir() -> PathBuf {
    let dir = dirs::data_dir().map(|d| d.join("DS4Zima")).unwrap_or_else(|| PathBuf::from("data"));
    if std::fs::create_dir_all(&dir).is_ok() {
        return dir;
    }
    let local = PathBuf::from("data");
    let _ = std::fs::create_dir_all(&local);
    local
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let mock = args.iter().any(|a| a == "--mock");
    // `--page=log` and `--expand` open straight to a page (handy for screenshots)
    let start_page = args.iter().find_map(|a| a.strip_prefix("--page=")).map(str::to_owned);
    let expand = args.iter().any(|a| a == "--expand");
    let data = data_dir();
    let place = window::load(&data);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DS4 Zima")
        .with_app_id("DS4Zima")
        .with_inner_size(place.map_or(egui::Vec2::new(1180.0, 760.0), |p| p.size))
        .with_min_inner_size([720.0, 520.0]);
    if let Some(p) = place {
        viewport = viewport.with_position(p.pos).with_maximized(p.maximized);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "DS4 Zima",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, data, mock, place, start_page.as_deref(), expand)))),
    )
}
