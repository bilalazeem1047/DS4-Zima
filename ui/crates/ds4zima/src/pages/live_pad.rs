//! Live input on a controller card: the editor's controller drawing driven by
//! the core's `input` events, tilted by the motion sensors. Also the one
//! button that turns it on for every controller.
use crate::pages::joycon_art::shell_colour;
use crate::pages::pad::{self, Body, Glyph, Hot, Look, Shp};
use crate::protocol::{Controller, Hold, Input, Kind, Side};
use eframe::egui::{self, pos2, vec2, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};
use std::path::Path;
use zima_ui::{theme::*, *};

/// Width of the drawing, and the height of the slot it tilts inside.
const WIDTH: f32 = 320.0;
const SLOT_H: f32 = 300.0;

// ---- the on/off setting ----

/// Whether live input was left on (kept in the data folder, like the accent).
pub fn load_on(data: &Path) -> bool {
    std::fs::read_to_string(data.join("live_input")).is_ok_and(|s| s.trim() == "on")
}

pub fn save_on(data: &Path, on: bool) {
    let _ = std::fs::write(data.join("live_input"), if on { "on" } else { "off" });
}

/// A round button with a "broadcasting" icon: a dot with two arcs on each side.
pub fn live_button(ui: &mut Ui, on: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(c, 16.0, white(if hot { BUTTON_HOT_ALPHA } else { BUTTON_ALPHA }));
    let col = if on { accent_of(ui) } else { text_second() };
    p.circle_filled(c, 2.5, col);
    for r in [6.0, 10.0] {
        for mid in [0.0, std::f32::consts::PI] {
            let arc = (0..=10).map(|i| c + Vec2::angled(mid - 0.75 + 0.15 * i as f32) * r).collect();
            p.add(Shape::line(arc, Stroke::new(1.5, col)));
        }
    }
    resp.on_hover_text("Live input").on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---- which controls a controller has ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    DualSense,
    Ds4,
    /// Switch Pro or a joined pair: no touchpad, Capture instead of Mute.
    Switch,
    /// Everything else: a plain two-stick pad.
    Plain,
    Left,
    Right,
    Sideways(Side),
}

/// The layout for a card. `pair` is a card showing both halves.
pub fn layout_of(c: &Controller, pair: bool) -> Layout {
    if pair || c.kind == Kind::JoyConPair {
        return Layout::Switch;
    }
    let side = c.joy_con.as_ref().map(|j| j.side).or(match c.kind {
        Kind::JoyConL => Some(Side::L),
        Kind::JoyConR => Some(Side::R),
        _ => None,
    });
    if let Some(side) = side {
        return match c.joy_con.as_ref().map(|j| j.hold) {
            Some(Hold::Horizontal) => Layout::Sideways(side),
            _ if side == Side::L => Layout::Left,
            _ => Layout::Right,
        };
    }
    match c.kind {
        Kind::DS4 => Layout::Ds4,
        Kind::DualSense => Layout::DualSense,
        Kind::SwitchPro | Kind::Switch2Pro => Layout::Switch,
        _ => Layout::Plain,
    }
}

const FACE: [&str; 4] = ["Triangle", "Circle", "Cross", "Square"];
const DPAD: [&str; 4] = ["DpadUp", "DpadDown", "DpadLeft", "DpadRight"];

fn has(s: Layout, control: &str) -> bool {
    let touch = control.starts_with("Touch");
    let face = FACE.contains(&control);
    let dpad = DPAD.contains(&control);
    match s {
        Layout::DualSense => !matches!(control, "Capture" | "SL" | "SR"),
        Layout::Ds4 => !matches!(control, "Mute" | "Capture" | "SL" | "SR"),
        Layout::Switch => !touch && !matches!(control, "Mute" | "SL" | "SR"),
        Layout::Plain => !touch && !matches!(control, "Mute" | "Capture" | "SL" | "SR"),
        Layout::Left => dpad || matches!(control, "L1" | "L2" | "L3" | "Share" | "Capture" | "SL" | "SR"),
        Layout::Right => face || matches!(control, "R1" | "R2" | "R3" | "Options" | "PS" | "SL" | "SR"),
        // as the core maps a sideways Joy-Con: SL and SR are L1 and R1
        Layout::Sideways(_) => face || matches!(control, "L1" | "R1" | "L3" | "Options" | "PS"),
    }
}

/// The controls of a layout, placed in the editor's drawing.
pub fn controls(s: Layout, r: Rect) -> Vec<Hot> {
    let w = r.width();
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(r.left() + w * x0, r.top() + w * y0), pos2(r.left() + w * x1, r.top() + w * y1));
    let mut v = pad::hotspots(r);
    // Capture sits where the DualSense has Mute; SL and SR are on the rail side
    v.push(Hot { control: "Capture", shape: Shp::Rect(rect(0.475, 0.505, 0.525, 0.53), 5.0), glyph: Glyph::None });
    let x = if s == Layout::Right { 0.47 } else { 0.455 };
    v.push(Hot { control: "SL", shape: Shp::Rect(rect(x, 0.19, x + 0.075, 0.235), 5.0), glyph: Glyph::None });
    v.push(Hot { control: "SR", shape: Shp::Rect(rect(x, 0.29, x + 0.075, 0.335), 5.0), glyph: Glyph::None });
    v.retain(|h| has(s, h.control));
    v
}

fn body_of(s: Layout, c: &Controller) -> Body {
    match s {
        Layout::Left => Body::JoyConLeft(shell_colour(c, Side::L)),
        Layout::Right => Body::JoyConRight(shell_colour(c, Side::R)),
        Layout::Sideways(side) => Body::Sideways(shell_colour(c, side)),
        _ => Body::Pad { touch: matches!(s, Layout::Ds4 | Layout::DualSense) },
    }
}

/// Whether a control is held down. Triggers are analog and drawn separately.
pub fn is_down(i: &Input, control: &str) -> bool {
    let bit = match control {
        "Cross" => 0,
        "Circle" => 1,
        "Square" => 2,
        "Triangle" => 3,
        "L1" => 4,
        "R1" => 5,
        "L3" => 6,
        "R3" => 7,
        "Share" => 8,
        "Options" => 9,
        "PS" => 10,
        "TouchUpper" | "TouchLeft" | "TouchRight" => 11,
        "DpadUp" => 12,
        "DpadDown" => 13,
        "DpadLeft" => 14,
        "DpadRight" => 15,
        "Mute" => 16,
        "Capture" => 17,
        "SL" => 18,
        "SR" => 19,
        _ => return false,
    };
    i.pressed(bit)
}

/// The filled part of a trigger: from the bottom up, in proportion to `v`.
pub fn trigger_fill(r: Rect, v: u8) -> Rect {
    let h = r.height() * f32::from(v) / 255.0;
    Rect::from_min_max(pos2(r.left(), r.bottom() - h), r.max)
}

/// A stick's deflection, -1..1 per axis, kept inside the unit circle.
pub fn stick_offset(x: u8, y: u8) -> Vec2 {
    let v = vec2((f32::from(x) - 127.5) / 127.5, (f32::from(y) - 127.5) / 127.5);
    if v.length() > 1.0 {
        v.normalized()
    } else {
        v
    }
}

/// The drawing at `r` in its current state (before tilting).
fn shapes(ui: &Ui, r: Rect, s: Layout, body: Body, input: Option<&Input>) -> Vec<Shape> {
    let accent = accent_of(ui);
    let mut out = vec![];
    pad::body(&mut out, r, body);
    let neutral = Input { index: 0, lx: 128, ly: 128, rx: 128, ry: 128, l2: 0, r2: 0, buttons: 0, gyro: [0.0; 3], accel: [0.0; 3] };
    let i = input.unwrap_or(&neutral);
    let nintendo = matches!(s, Layout::Switch | Layout::Left | Layout::Right | Layout::Sideways(_));
    for h in &controls(s, r) {
        let down = is_down(i, h.control);
        let mut look = Look::idle();
        if down {
            look = Look { fill: accent, stroke: Stroke::new(1.0, accent), ink: CHROME };
        }
        let label = match h.control {
            "L2" if nintendo => "ZL",
            "R2" if nintendo => "ZR",
            "L1" if matches!(s, Layout::Sideways(_)) => "SL",
            "R1" if matches!(s, Layout::Sideways(_)) => "SR",
            other => other,
        };
        if matches!(h.control, "L3" | "R3") {
            // the ring stays put; the thumb moves with the stick
            pad::paint_base(&mut out, h, Look { stroke: look.stroke, ..Look::idle() });
            let Shp::Circle(c, radius) = h.shape else { continue };
            // a sideways Joy-Con's one stick is reported as the left one
            let (x, y) = if h.control == "L3" { (i.lx, i.ly) } else { (i.rx, i.ry) };
            let at = c + stick_offset(x, y) * radius * 0.45;
            out.push(Shape::circle_filled(at, radius * 0.6, if down { accent } else { RAISED_HOT }));
            out.push(Shape::circle_stroke(at, radius * 0.6, Stroke::new(1.5, if down { accent } else { text_second() })));
            continue;
        }
        pad::paint_base(&mut out, h, look);
        if let ("L2" | "R2", Shp::Rect(rect, rd)) = (h.control, h.shape) {
            let v = if h.control == "L2" { i.l2 } else { i.r2 };
            if v > 0 {
                let fill = trigger_fill(rect, v);
                out.push(Shape::rect_filled(fill, rd.min(fill.height() / 2.0), accent));
            }
            if v > 127 {
                look.ink = CHROME;
            }
        }
        pad::paint_face(ui, &mut out, h, label, look.ink);
    }
    out
}

// ---- tilt ----

/// The most the drawing turns, and the most it skews.
pub const MAX_TURN: f32 = 25.0 * std::f32::consts::PI / 180.0;
pub const MAX_SKEW: f32 = 10.0 * std::f32::consts::PI / 180.0;
/// Low-pass time constant, and how fast a turn (yaw) settles back, in seconds.
const SMOOTH_SECS: f32 = 0.08;
const YAW_SECS: f32 = 0.5;

/// Smoothed orientation of one drawing, in radians.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tilt {
    /// Clockwise on screen.
    pub turn: f32,
    /// Positive with the far edge raised.
    pub pitch: f32,
    yaw: f32,
}

impl Tilt {
    /// Advances by `dt` seconds. Gravity (`accel`, in g, as DS4Windows reports
    /// it: flat is y = -1) gives roll and pitch; the gyro's yaw rate (deg/s) has
    /// no absolute reference, so it turns the drawing and then settles back.
    /// Without motion data everything returns to level.
    pub fn step(&mut self, input: Option<&Input>, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let (mut roll, mut pitch, mut rate) = (0.0, 0.0, 0.0);
        if let Some(i) = input {
            let [ax, ay, az] = i.accel;
            let g = (ax * ax + ay * ay + az * az).sqrt();
            if g > 0.5 && g < 1.5 {
                roll = ax.atan2(-ay);
                pitch = (-az).atan2((ax * ax + ay * ay).sqrt());
            } else if g >= 1.5 {
                // being shaken: gravity cannot be told apart, so hold still
                (roll, pitch) = (self.turn - self.yaw, self.pitch);
            }
            rate = i.gyro[1].to_radians();
        }
        self.yaw = ((self.yaw + rate * dt) * (-dt / YAW_SECS).exp()).clamp(-MAX_TURN, MAX_TURN);
        let a = 1.0 - (-dt / SMOOTH_SECS).exp();
        self.turn += ((roll + self.yaw).clamp(-MAX_TURN, MAX_TURN) - self.turn) * a;
        self.pitch += (pitch.clamp(-MAX_TURN, MAX_TURN) - self.pitch) * a;
    }

    fn moving(&self) -> bool {
        self.turn.abs() > 0.002 || self.pitch.abs() > 0.002 || self.yaw.abs() > 0.002
    }
}

/// A 2D affine about a centre: skew (and slightly shorten) by pitch, then turn.
#[derive(Clone, Copy, Debug)]
pub struct Affine {
    m: [f32; 4],
    from: Pos2,
    to: Pos2,
}

impl Affine {
    pub fn new(centre: Pos2, turn: f32, pitch: f32) -> Affine {
        let amount = (pitch / MAX_TURN).clamp(-1.0, 1.0);
        let k = (amount * MAX_SKEW).tan();
        let sy = 1.0 - 0.1 * amount.abs();
        let (s, c) = turn.sin_cos();
        // rotate * [[1, 0], [k, sy]]
        Affine { m: [c - s * k, -s * sy, s + c * k, c * sy], from: centre, to: centre }
    }

    pub fn apply(&self, p: Pos2) -> Pos2 {
        let v = p - self.from;
        let [a, b, c, d] = self.m;
        self.to + vec2(a * v.x + b * v.y, c * v.x + d * v.y)
    }

    /// Shrinks the result, if needed, so that `r` stays inside `slot`.
    pub fn fit(mut self, r: Rect, slot: Rect) -> Affine {
        let mut half = Vec2::ZERO;
        for p in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
            half = half.max((self.apply(p) - self.to).abs());
        }
        let s = (slot.width() / 2.0 / half.x).min(slot.height() / 2.0 / half.y).min(1.0);
        self.m = self.m.map(|x| x * s);
        self.to = slot.center();
        self
    }
}

/// Tessellates the shapes and moves every vertex through the affine.
fn paint_transformed(ui: &Ui, shapes: Vec<Shape>, t: Affine) {
    let ctx = ui.ctx();
    let clipped = shapes.into_iter().map(|shape| egui::epaint::ClippedShape { clip_rect: Rect::EVERYTHING, shape, transform_after_tessellation: egui::emath::TSTransform::IDENTITY }).collect();
    for p in ctx.tessellate(clipped, ctx.pixels_per_point()) {
        if let egui::epaint::Primitive::Mesh(mut mesh) = p.primitive {
            for v in &mut mesh.vertices {
                v.pos = t.apply(v.pos);
            }
            ui.painter().add(Shape::mesh(mesh));
        }
    }
}

/// Draws one controller's live view, centred in the available width.
pub fn live_pad(ui: &mut Ui, c: &Controller, pair: bool, input: Option<&Input>) {
    let width = ui.available_width().min(WIDTH);
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), SLOT_H * width / WIDTH), Sense::hover());
    if !ui.is_rect_visible(slot) {
        return;
    }
    let id = Id::unique(("live-tilt", c.index));
    let mut tilt: Tilt = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    tilt.step(input, ui.input(|i| i.stable_dt));
    ui.ctx().data_mut(|d| d.insert_temp(id, tilt));
    if tilt.moving() {
        ui.ctx().request_repaint();
    }
    let layout = layout_of(c, pair);
    let r = Rect::from_center_size(slot.center(), vec2(width, pad::height_for(width)));
    let drawn = shapes(ui, r, layout, body_of(layout, c), input);
    // the drawing's own bounds, which are narrower than `r` for one Joy-Con
    let used = drawn.iter().fold(Rect::NOTHING, |a, s| a.union(s.visual_bounding_rect()));
    let t = Affine::new(used.center(), tilt.turn, tilt.pitch).fit(used, slot);
    paint_transformed(ui, drawn, t);
    if input.is_none() {
        ui.vertical_centered(|ui| ui.label(caption("Waiting for input. Move a stick or press a button.")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(accel: [f32; 3], yaw_rate: f32) -> Input {
        Input { index: 0, lx: 128, ly: 128, rx: 128, ry: 128, l2: 0, r2: 0, buttons: 0, gyro: [0.0, yaw_rate, 0.0], accel }
    }

    fn close(a: Pos2, b: Pos2) -> bool {
        a.distance(b) < 0.01
    }

    fn settle(t: &mut Tilt, i: Option<&Input>) {
        for _ in 0..200 {
            t.step(i, 1.0 / 60.0);
        }
    }

    #[test]
    fn triggers_fill_from_the_bottom() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(40.0, 30.0));
        assert_eq!(trigger_fill(r, 0).height(), 0.0);
        assert_eq!(trigger_fill(r, 255), r);
        let half = trigger_fill(r, 128);
        assert_eq!((half.bottom(), half.left(), half.right()), (r.bottom(), r.left(), r.right()));
        assert!((half.height() - 30.0 * 128.0 / 255.0).abs() < 1e-4);
    }

    #[test]
    fn affine_is_identity_when_level_and_turns_clockwise() {
        let c = pos2(100.0, 100.0);
        assert!(close(Affine::new(c, 0.0, 0.0).apply(pos2(130.0, 80.0)), pos2(130.0, 80.0)));
        // a point to the right goes down when turned clockwise on screen
        let t = Affine::new(c, std::f32::consts::FRAC_PI_2, 0.0);
        assert!(close(t.apply(pos2(110.0, 100.0)), pos2(100.0, 110.0)));
    }

    #[test]
    fn pitch_skews_vertically_and_the_centre_stays() {
        let c = pos2(100.0, 100.0);
        let t = Affine::new(c, 0.0, MAX_TURN);
        assert!(close(t.apply(c), c));
        let right = t.apply(pos2(200.0, 100.0));
        assert!((right.x - 200.0).abs() < 0.01 && (right.y - (100.0 + 100.0 * MAX_SKEW.tan())).abs() < 0.01);
    }

    #[test]
    fn fit_keeps_the_tilted_drawing_in_its_slot() {
        let r = Rect::from_center_size(pos2(200.0, 200.0), vec2(320.0, 218.0));
        let slot = Rect::from_center_size(pos2(200.0, 200.0), vec2(320.0, 300.0));
        let t = Affine::new(r.center(), MAX_TURN, MAX_TURN).fit(r, slot);
        for p in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
            assert!(slot.expand(0.01).contains(t.apply(p)));
        }
    }

    #[test]
    fn tilt_follows_gravity_within_limits_and_levels_without_data() {
        let mut t = Tilt::default();
        settle(&mut t, Some(&input([0.0, -1.0, 0.0], 0.0)));
        assert!(t.turn.abs() < 1e-3 && t.pitch.abs() < 1e-3, "flat is level");
        // right side down
        settle(&mut t, Some(&input([0.17, -0.985, 0.0], 0.0)));
        assert!((t.turn - 0.17f32.asin()).abs() < 0.01, "{t:?}");
        // far edge up, past the limit
        settle(&mut t, Some(&input([0.0, -0.5, -0.866], 0.0)));
        assert!((t.pitch - MAX_TURN).abs() < 1e-3, "{t:?}");
        settle(&mut t, Some(&input([0.0; 3], 0.0)));
        assert!(t.turn.abs() < 1e-3 && t.pitch.abs() < 1e-3);
        settle(&mut t, None);
        assert!(!t.moving());
    }

    #[test]
    fn tilt_is_smoothed_and_a_turn_settles_back() {
        let mut t = Tilt::default();
        t.step(Some(&input([1.0, 0.0, 0.0], 0.0)), 1.0 / 60.0);
        assert!(t.turn > 0.0 && t.turn < MAX_TURN * 0.5, "one frame only goes part of the way");
        let mut t = Tilt::default();
        for _ in 0..30 {
            t.step(Some(&input([0.0, -1.0, 0.0], 90.0)), 1.0 / 60.0);
        }
        assert!(t.turn > 0.2 && t.turn <= MAX_TURN);
        settle(&mut t, Some(&input([0.0, -1.0, 0.0], 0.0)));
        assert!(t.turn.abs() < 0.01);
    }

    #[test]
    fn each_controller_gets_its_own_controls() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(320.0, pad::height_for(320.0)));
        let names = |s| controls(s, r).iter().map(|h| h.control).collect::<Vec<_>>();
        assert!(names(Layout::DualSense).contains(&"Mute"));
        assert!(!names(Layout::Ds4).contains(&"Mute"));
        assert!(!names(Layout::Plain).iter().any(|n| n.starts_with("Touch")));
        assert!(!names(Layout::Left).contains(&"Cross") && names(Layout::Left).contains(&"DpadUp"));
        assert!(!names(Layout::Right).contains(&"DpadUp") && names(Layout::Right).contains(&"R3"));
        assert!(!names(Layout::Sideways(Side::R)).contains(&"R3"));
        // the added buttons do not cover any other control
        for s in [Layout::Switch, Layout::Left, Layout::Right] {
            let v = controls(s, r);
            for a in v.iter().filter(|h| matches!(h.control, "Capture" | "SL" | "SR")) {
                for b in v.iter().filter(|b| b.control != a.control) {
                    assert!(!a.shape.bounds().intersects(b.shape.bounds()), "{s:?}: {} over {}", a.control, b.control);
                }
            }
        }
    }
}
