//! The lightbar colour picker: a hue and saturation wheel with hue and
//! brightness sliders, opened by clicking a light in the live view. It changes the
//! controller's profile, so every controller on that profile follows.
use super::editor::widgets::{hex, slider};
use crate::app::{App, Pending};
use crate::profile_xml::{LightCfg, LightMode, ProfileDoc};
use crate::protocol::{Controller, Kind, Req};
use eframe::egui::{self, epaint::Mesh, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui};
use zima_ui::{theme::*, *};

const WHEEL: f32 = 220.0;
const SLIDER: f32 = 180.0;
/// The least time between two colours sent while dragging, in seconds.
const SEND_EVERY: f64 = 0.12;

/// Hue, saturation and value, each 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub fn from_rgb([r, g, b]: [u8; 3]) -> Hsv {
        let [r, g, b] = [r, g, b].map(|x| f32::from(x) / 255.0);
        let max = r.max(g).max(b);
        let d = max - r.min(g).min(b);
        let h = if d <= 0.0 {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        Hsv { h: h / 6.0, s: if max > 0.0 { d / max } else { 0.0 }, v: max }
    }

    pub fn rgb(self) -> [u8; 3] {
        let f = |n: f32| {
            let k = (n + self.h * 6.0).rem_euclid(6.0);
            let x = self.v - self.v * self.s * k.min(4.0 - k).clamp(0.0, 1.0);
            (x * 255.0).round() as u8
        };
        [f(5.0), f(3.0), f(1.0)]
    }

    pub fn colour(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }
}

pub struct LightPick {
    pub profile: String,
    pub hsv: Hsv,
    /// The profile as it was opened, to put back on Cancel.
    original: Option<String>,
    /// Why the chosen colour changes more than the colour, if it does.
    note: Option<&'static str>,
    sent: Option<[u8; 3]>,
    sent_at: f64,
    /// Set once the user has picked something.
    touched: bool,
}

impl LightPick {
    pub fn new(profile: String, shown: [u8; 3]) -> LightPick {
        LightPick { profile, hsv: Hsv::from_rgb(shown), original: None, note: None, sent: None, sent_at: 0.0, touched: false }
    }

    /// The profile's XML arrived: start from its own colour.
    pub fn loaded(&mut self, xml: &str) {
        let Ok(doc) = ProfileDoc::parse(xml) else { return };
        let cfg = LightCfg::read(&doc);
        if !self.touched {
            self.hsv = Hsv::from_rgb(cfg.color);
        }
        self.note = if cfg.mode != LightMode::Profile {
            Some("This profile's lightbar is not set to a fixed colour. Picking one switches it to that.")
        } else if cfg.rainbow > 0.0 {
            Some("This profile cycles through colours. Picking one turns the cycle off.")
        } else if cfg.battery_indicator {
            Some("This profile shows the battery level, so this is the colour at full charge.")
        } else {
            None
        };
        self.original = Some(xml.to_owned());
    }
}

impl App {
    pub(crate) fn open_light_picker(&mut self, c: &Controller, shown: Option<&str>) {
        let shown = shown.and_then(crate::pages::live_pad::hex_colour).map_or([0, 0, 255], |c| [c.r(), c.g(), c.b()]);
        self.light = Some(LightPick::new(c.profile.clone(), shown));
        let id = self.send(Req::ProfileGet { name: c.profile.clone() });
        self.pending.insert(id, Pending::LightGet(c.profile.clone()));
    }

    pub(crate) fn light_layer(&mut self, ctx: &egui::Context) {
        let Some(mut pick) = self.light.take() else { return };
        // how many controllers with a light are on this profile
        let users = self
            .model
            .controllers
            .iter()
            .filter(|c| c.profile == pick.profile && matches!(c.kind, Kind::DS4 | Kind::DualSense))
            .count();
        let now = ctx.input(|i| i.time);
        let (mut done, mut cancel) = (false, false);
        let dismissed = modal(ctx, "lightbar", 320.0, |ui| {
            ui.label(RichText::new("Lightbar colour").size(TEXT_TITLE).color(Color32::WHITE));
            ui.add_space(4.0);
            let who = match users {
                0 | 1 => "No other controller uses it right now.".to_owned(),
                2 => "1 other controller uses it and changes too.".to_owned(),
                n => format!("{} other controllers use it and change too.", n - 1),
            };
            ui.add(egui::Label::new(secondary(&format!("This changes the profile \u{201c}{}\u{201d}. {who}", pick.profile))).wrap());
            if let Some(note) = pick.note {
                ui.add_space(4.0);
                ui.add(egui::Label::new(caption(note)).wrap());
            }
            ui.add_space(12.0);
            ui.vertical_centered(|ui| pick.touched |= wheel(ui, &mut pick.hsv));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                slider_label(ui, "Hue");
                pick.touched |= hue_slider(ui, &mut pick.hsv, SLIDER);
                ui.label(caption(&format!("{}\u{b0}", (pick.hsv.h * 360.0).round() as i32)));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                slider_label(ui, "Brightness");
                let mut v = f64::from(pick.hsv.v) * 100.0;
                if slider(ui, &mut v, 0.0, 100.0, 1.0, SLIDER) {
                    pick.hsv.v = (v / 100.0) as f32;
                    pick.touched = true;
                }
                ui.label(caption(&format!("{}%", v.round() as i32)));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                ui.painter().rect_filled(r, radius(R_CONTROL), pick.hsv.colour());
                ui.painter().rect_stroke(r, radius(R_CONTROL), edge(), egui::StrokeKind::Inside);
                ui.label(RichText::new(hex(pick.hsv.rgb())).monospace().color(text_body()));
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "Done").clicked() {
                    done = true;
                }
                if pill_button(ui, "Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        done |= dismissed && !cancel;
        let rgb = pick.hsv.rgb();
        let dragging = ctx.input(|i| i.pointer.primary_down());
        if cancel {
            if pick.sent.is_some() {
                if let Some(xml) = pick.original.clone() {
                    self.send(Req::ProfilePut { name: pick.profile.clone(), xml });
                }
            }
            return;
        }
        if pick.touched && pick.sent != Some(rgb) {
            if done || !dragging || now - pick.sent_at >= SEND_EVERY {
                self.send(Req::LightbarSet { profile: pick.profile.clone(), color: hex(rgb) });
                pick.sent = Some(rgb);
                pick.sent_at = now;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SEND_EVERY));
            }
        }
        if !done {
            self.light = Some(pick);
        }
    }
}

/// The name in front of a slider, in a column so the sliders line up.
fn slider_label(ui: &mut Ui, text: &str) {
    ui.allocate_ui_with_layout(vec2(68.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(vec2(68.0, 24.0));
        ui.label(caption(text));
    });
}

/// A rainbow track that sets the hue. On white or black it also turns the
/// saturation or brightness up, so the pick shows. Returns true when used.
fn hue_slider(ui: &mut Ui, hsv: &mut Hsv, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let resp = ui.interact(rect, egui::Id::unique("light-hue"), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 9.0, rect.center().y - 4.0), pos2(rect.right() - 9.0, rect.center().y + 4.0));
    let mut changed = false;
    if resp.is_pointer_button_down_on() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            hsv.h = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
            if hsv.s < 0.05 {
                hsv.s = 1.0;
            }
            if hsv.v < 0.05 {
                hsv.v = 1.0;
            }
            changed = true;
        }
    }
    // six straight runs are exactly the hue circle
    const STOPS: u32 = 6;
    let mut mesh = Mesh::default();
    for i in 0..=STOPS {
        let h = i as f32 / STOPS as f32;
        let x = track.left() + track.width() * h;
        let colour = Hsv { h, s: 1.0, v: 1.0 }.colour();
        mesh.colored_vertex(pos2(x, track.top()), colour);
        mesh.colored_vertex(pos2(x, track.bottom()), colour);
    }
    for i in 0..STOPS {
        let a = i * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 2, a + 1, a + 3);
    }
    let p = ui.painter();
    // round ends
    p.circle_filled(track.left_center(), 4.0, Color32::RED);
    p.circle_filled(track.right_center(), 4.0, Color32::RED);
    p.add(Shape::mesh(mesh));
    let at = pos2(track.left() + track.width() * hsv.h, rect.center().y);
    let r = if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 };
    p.circle_filled(at, r, Hsv { h: hsv.h, s: 1.0, v: 1.0 }.colour());
    p.circle_stroke(at, r, Stroke::new(2.0, Color32::WHITE));
    p.circle_stroke(at, r + 2.0, Stroke::new(1.0, Color32::BLACK));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Hue"));
    changed
}

/// The wheel: hue around, saturation outwards, drawn at the current value
/// (never too dark to see). Returns true when the user picked a point.
fn wheel(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(WHEEL, WHEEL), Sense::hover());
    let resp = ui.interact(rect, egui::Id::unique("light-wheel"), Sense::click_and_drag());
    let (c, radius) = (rect.center(), WHEEL / 2.0 - 8.0);
    let mut changed = false;
    if resp.is_pointer_button_down_on() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            (hsv.h, hsv.s) = wheel_pick(c, radius, p);
            // a colour picked at zero brightness would not show
            if hsv.v < 0.05 {
                hsv.v = 1.0;
            }
            changed = true;
        }
    }
    const SPOKES: u32 = 72;
    const RINGS: u32 = 6;
    let shade = hsv.v.max(0.35);
    let mut mesh = Mesh::default();
    for ring in 0..=RINGS {
        let s = ring as f32 / RINGS as f32;
        for i in 0..SPOKES {
            let h = i as f32 / SPOKES as f32;
            mesh.colored_vertex(wheel_point(c, radius, h, s), Hsv { h, s, v: shade }.colour());
        }
    }
    for ring in 0..RINGS {
        for i in 0..SPOKES {
            let (a, b) = (ring * SPOKES + i, ring * SPOKES + (i + 1) % SPOKES);
            mesh.add_triangle(a, b, a + SPOKES);
            mesh.add_triangle(b, b + SPOKES, a + SPOKES);
        }
    }
    let p = ui.painter();
    p.add(Shape::mesh(mesh));
    p.circle_stroke(c, radius, Stroke::new(1.0, white(EDGE_ALPHA as u8)));
    let at = wheel_point(c, radius, hsv.h, hsv.s);
    p.circle_filled(at, 7.0, hsv.colour());
    p.circle_stroke(at, 7.0, Stroke::new(2.0, Color32::WHITE));
    p.circle_stroke(at, 9.0, Stroke::new(1.0, Color32::BLACK));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Colour wheel"));
    changed
}

/// Where hue `h` and saturation `s` sit; hue runs clockwise from the right.
fn wheel_point(centre: Pos2, radius: f32, h: f32, s: f32) -> Pos2 {
    let a = h * std::f32::consts::TAU;
    pos2(centre.x + a.cos() * radius * s, centre.y + a.sin() * radius * s)
}

fn wheel_pick(centre: Pos2, radius: f32, p: Pos2) -> (f32, f32) {
    let d = p - centre;
    ((d.y.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0), (d.length() / radius).min(1.0))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_and_rgb_agree() {
        for c in [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255], [176, 38, 255], [12, 200, 100], [90, 19, 128]] {
            assert_eq!(Hsv::from_rgb(c).rgb(), c);
        }
        assert_eq!(Hsv { h: 0.5, s: 1.0, v: 0.5 }.rgb(), [0, 128, 128]);
    }

    #[test]
    fn the_wheel_maps_points_both_ways() {
        let c = pos2(100.0, 100.0);
        for (h, s) in [(0.0, 1.0), (0.25, 0.5), (0.75, 0.8)] {
            let (h2, s2) = wheel_pick(c, 80.0, wheel_point(c, 80.0, h, s));
            assert!((h - h2).abs() < 1e-4 && (s - s2).abs() < 1e-4, "{h} {s}");
        }
        assert_eq!(wheel_pick(c, 80.0, pos2(400.0, 100.0)).1, 1.0);
    }
}
