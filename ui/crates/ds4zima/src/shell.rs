//! The window's life: closing to the tray, showing it again, quitting.
use eframe::egui::{Context, ViewportCommand};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const SETTING: &str = "close_to_tray";
const ICON_SETTING: &str = "tray_icon";

/// What the tray and a second launch ask of the window. They set a flag and
/// request a repaint; eframe runs `App::logic` even while the window is hidden.
#[derive(Default)]
pub struct Signals {
    pub show: AtomicBool,
    pub quit: AtomicBool,
}

pub struct Shell {
    pub signals: Arc<Signals>,
    /// Without a tray icon there is no way back, so closing quits.
    pub has_tray: bool,
    pub close_to_tray: bool,
    /// The tray shows the app's coloured icon instead of the white one.
    pub colour_tray_icon: bool,
    pub hidden: bool,
    /// `--tray`: hide as soon as the first frame is up.
    pub start_hidden: bool,
    quitting: bool,
}

impl Shell {
    pub fn new(data_dir: &Path) -> Shell {
        Shell {
            signals: Arc::default(),
            has_tray: false,
            close_to_tray: std::fs::read_to_string(data_dir.join(SETTING)).map_or(true, |s| s.trim() != "0"),
            colour_tray_icon: std::fs::read_to_string(data_dir.join(ICON_SETTING)).is_ok_and(|s| s.trim() == "colour"),
            hidden: false,
            start_hidden: false,
            quitting: false,
        }
    }

    pub fn set_colour_tray_icon(&mut self, data_dir: &Path, on: bool) {
        self.colour_tray_icon = on;
        let _ = std::fs::write(data_dir.join(ICON_SETTING), if on { "colour" } else { "white" });
    }

    pub fn set_close_to_tray(&mut self, data_dir: &Path, on: bool) {
        self.close_to_tray = on;
        let _ = std::fs::write(data_dir.join(SETTING), if on { "1" } else { "0" });
    }

    /// Run once per tick, shown or not. True when the window was just hidden.
    pub fn tick(&mut self, ctx: &Context) -> bool {
        if self.signals.show.swap(false, Ordering::SeqCst) {
            self.hidden = false;
            self.start_hidden = false;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if self.signals.quit.swap(false, Ordering::SeqCst) {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.quitting {
            ctx.request_repaint();
        }
        if self.start_hidden && self.has_tray {
            // eframe shows the window after its first frame, so wait for that
            if ctx.cumulative_pass_nr() == 0 {
                ctx.request_repaint();
            } else {
                self.start_hidden = false;
                return self.hide(ctx);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.quitting && self.close_to_tray && self.has_tray {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return self.hide(ctx);
            }
            // leaving: go at once, the core takes a moment to stop
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        false
    }

    fn hide(&mut self, ctx: &Context) -> bool {
        self.hidden = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{RawInput, ViewportEvent, ViewportId};

    fn tick(ctx: &Context, shell: &mut Shell, close: bool) -> Vec<ViewportCommand> {
        let mut input = RawInput::default();
        if close {
            input.viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
        }
        let mut out = ctx.run_ui(input, |ui| {
            shell.tick(ui.ctx());
        });
        out.textures_delta.clear();
        out.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
    }

    fn shell(name: &str) -> (Shell, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("ds4zima-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Shell::new(&dir), dir)
    }

    #[test]
    fn close_hides_to_the_tray_and_open_shows_again() {
        let ctx = Context::default();
        let (mut s, _) = shell("hide");
        s.has_tray = true;
        let cmds = tick(&ctx, &mut s, true);
        assert!(cmds.contains(&ViewportCommand::CancelClose) && cmds.contains(&ViewportCommand::Visible(false)));
        assert!(s.hidden);
        s.signals.show.store(true, Ordering::SeqCst);
        let cmds = tick(&ctx, &mut s, false);
        assert!(cmds.contains(&ViewportCommand::Visible(true)) && !s.hidden);
    }

    #[test]
    fn quit_closes_for_real() {
        let ctx = Context::default();
        let (mut s, _) = shell("quit");
        s.has_tray = true;
        s.signals.quit.store(true, Ordering::SeqCst);
        assert!(tick(&ctx, &mut s, false).contains(&ViewportCommand::Close));
        assert!(!tick(&ctx, &mut s, true).contains(&ViewportCommand::CancelClose));
    }

    #[test]
    fn close_quits_when_the_setting_is_off_or_there_is_no_tray() {
        let ctx = Context::default();
        let (mut s, dir) = shell("off");
        assert!(s.close_to_tray, "on by default");
        assert!(!tick(&ctx, &mut s, true).contains(&ViewportCommand::CancelClose), "no tray");
        s.has_tray = true;
        s.set_close_to_tray(&dir, false);
        assert!(!Shell::new(&dir).close_to_tray, "remembered");
        assert!(!s.colour_tray_icon, "white by default");
        s.set_colour_tray_icon(&dir, true);
        assert!(Shell::new(&dir).colour_tray_icon, "remembered");
        assert!(!tick(&ctx, &mut s, true).contains(&ViewportCommand::CancelClose));
    }
}
