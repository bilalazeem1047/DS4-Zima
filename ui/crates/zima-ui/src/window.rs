//! Where the window was and how big, kept between launches in
//! data\window as "x y width height maximized" (points).

use eframe::egui::{self, Pos2, Vec2};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    /// The window's normal (not maximized) top left and inner size.
    pub pos: Pos2,
    pub size: Vec2,
    pub maximized: bool,
}

fn file(data: &Path) -> PathBuf {
    data.join("window")
}

pub fn load(data: &Path) -> Option<Place> {
    parse(&std::fs::read_to_string(file(data)).ok()?)
}

fn parse(s: &str) -> Option<Place> {
    let v: Vec<f32> = s.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [x, y, w, h, m] = v[..] else { return None };
    let ok = [x, y, w, h].iter().all(|n| n.is_finite() && n.abs() < 100_000.0) && w >= 480.0 && h >= 320.0;
    ok.then_some(Place { pos: Pos2::new(x, y), size: Vec2::new(w, h), maximized: m != 0.0 })
}

fn format(p: &Place) -> String {
    format!("{} {} {} {} {}", p.pos.x.round(), p.pos.y.round(), p.size.x.round(), p.size.y.round(), p.maximized as u8)
}

/// Follows the window and writes its place once it has stayed put a moment
/// (and on exit).
pub struct Keeper {
    cur: Option<Place>,
    saved: Option<Place>,
    changed_at: f64,
}

impl Keeper {
    pub fn new(start: Option<Place>) -> Self {
        Keeper { cur: start, saved: start, changed_at: 0.0 }
    }

    /// Each frame: notes a move, a resize, or maximizing.
    pub fn track(&mut self, ctx: &egui::Context) {
        let (vp, now) = ctx.input(|i| (i.viewport().clone(), i.time));
        if vp.fullscreen.unwrap_or(false) || vp.minimized.unwrap_or(false) {
            return;
        }
        let max = vp.maximized.unwrap_or(false);
        let next = if max {
            // (keeps the size it goes back to)
            match self.cur {
                Some(p) => Place { maximized: true, ..p },
                None => return,
            }
        } else {
            let (Some(outer), Some(inner)) = (vp.outer_rect, vp.inner_rect) else { return };
            // a frame mid-maximize can show the whole screen without the flag
            if vp.monitor_size.is_some_and(|m| inner.width() >= m.x - 1.0 && inner.height() >= m.y - 1.0) {
                return;
            }
            Place { pos: outer.min, size: inner.size(), maximized: false }
        };
        if self.cur != Some(next) {
            self.cur = Some(next);
            self.changed_at = now;
        }
    }

    /// Writes it if it changed and has stayed put for a second (`now`
    /// false), or at once (on exit).
    pub fn flush(&mut self, data: &Path, now: Option<f64>) {
        if self.cur == self.saved || now.is_some_and(|t| t - self.changed_at < 1.0) {
            return;
        }
        if let Some(p) = self.cur {
            let _ = std::fs::write(file(data), format(&p));
        }
        self.saved = self.cur;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let p = Place { pos: Pos2::new(-12.0, 40.0), size: Vec2::new(1280.0, 820.0), maximized: true };
        assert_eq!(parse(&format(&p)), Some(p));
        assert_eq!(parse("1 2 100 100 0"), None);
        assert_eq!(parse("garbage"), None);
    }
}
