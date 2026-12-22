#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod controls;
mod core;
mod icon;
#[cfg(windows)]
mod instance;
mod joycon;
mod mock;
mod mock_profiles;
mod model;
mod pages;
mod profile_name;
mod profile_xml;
mod protocol;
mod runtime;
mod shell;
#[cfg(windows)]
mod tray;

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
    // `--tray` (start with Windows): begin hidden in the notification area
    let start_hidden = args.iter().any(|a| a == "--tray");
    #[cfg(windows)]
    let instance = if mock {
        None
    } else {
        match instance::acquire() {
            Some(i) => Some(i),
            None => return Ok(()), // the running instance shows its window
        }
    };
    let data = data_dir();
    let place = window::load(&data);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DS4 Zima")
        .with_app_id("DS4Zima")
        .with_inner_size(place.map_or(egui::Vec2::new(1180.0, 760.0), |p| p.size))
        .with_min_inner_size([720.0, 520.0]);
    if let Some(i) = icon::app_icon(64) {
        viewport = viewport.with_icon(egui::IconData { rgba: i.data, width: i.width, height: i.height });
    }
    if let Some(p) = place {
        viewport = viewport.with_position(p.pos).with_maximized(p.maximized);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "DS4 Zima",
        options,
        Box::new(move |cc| {
            #[allow(unused_mut)]
            let mut app = app::App::new(cc, data, mock, place, start_page.as_deref(), expand);
            app.shell.start_hidden = start_hidden;
            #[cfg(windows)]
            {
                app.attach_tray(&cc.egui_ctx);
                if let Some(instance) = instance {
                    let (ctx, signals) = (cc.egui_ctx.clone(), app.shell.signals.clone());
                    instance.listen(move || {
                        signals.show.store(true, std::sync::atomic::Ordering::SeqCst);
                        ctx.request_repaint();
                    });
                }
            }
            Ok(Box::new(app))
        }),
    )
}
