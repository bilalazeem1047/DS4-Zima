//! The notification-area icon: Open DS4Zima and Quit.
use crate::shell::Signals;
use eframe::egui::Context;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const OPEN: &str = "open";
const QUIT: &str = "quit";

fn raise(ctx: &Context, flag: &AtomicBool) {
    flag.store(true, Ordering::SeqCst);
    ctx.request_repaint();
}

/// Must run on the thread that pumps the window's messages. The icon lives as
/// long as the returned value.
pub fn create(ctx: &Context, signals: Arc<Signals>) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    menu.append(&MenuItem::with_id(OPEN, "Open DS4Zima", true, None))?;
    menu.append(&MenuItem::with_id(QUIT, "Quit", true, None))?;
    let image = crate::icon::app_icon(32).ok_or("the app icon has no 32 px entry")?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("DS4 Zima")
        .with_icon(Icon::from_rgba(image.data, image.width, image.height)?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;

    let (c, s) = (ctx.clone(), signals.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if e.id == OPEN {
            raise(&c, &s.show);
        } else if e.id == QUIT {
            raise(&c, &s.quit);
        }
    })));
    let c = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
            raise(&c, &signals.show);
        }
    }));
    Ok(tray)
}
