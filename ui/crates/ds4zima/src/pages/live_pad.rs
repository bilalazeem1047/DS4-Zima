//! Live input on a controller card: the editor's controller drawing driven by
//! the core's `input` events, tilted by the motion sensors. Also the one
//! button that turns it on for every controller.
use crate::pages::joycon_art::shell_colour;
use crate::pages::pad::{self, Body, Glyph, Hot, Light, Look, Shp};
use crate::protocol::{Controller, Hold, Input, Kind, Side, Touch};
use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};
use std::collections::VecDeque;
use std::path::Path;
use zima_ui::{theme::*, *};

/// Share of the width the level drawing takes, and how much taller than it the
/// slot it tilts inside is.
const FILL_W: f32 = 0.96;
const HEADROOM: f32 = 1.1;
/// The width the drawing's label size was chosen for.
const TEXT_BASE_W: f32 = 320.0;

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
    // the pad has one physical click: its zones are a mapping matter (editor)
    v.retain(|h| !h.control.starts_with("Touch"));
    let [x0, y0, x1, y1] = pad::TOUCHPAD;
    v.push(Hot { control: "Touchpad", shape: Shp::Rect(rect(x0, y0, x1, y1), 10.0), glyph: Glyph::None });
    // Capture sits where the DualSense has Mute; SL and SR are on the rail side
    v.push(Hot { control: "Capture", shape: Shp::Rect(rect(0.475, 0.305, 0.525, 0.330), 5.0), glyph: Glyph::None });
    let x = if s == Layout::Right { 0.47 } else { 0.455 };
    v.push(Hot { control: "SL", shape: Shp::Rect(rect(x, 0.165, x + 0.075, 0.210), 5.0), glyph: Glyph::None });
    v.push(Hot { control: "SR", shape: Shp::Rect(rect(x, 0.380, x + 0.075, 0.425), 5.0), glyph: Glyph::None });
    v.retain(|h| has(s, h.control));
    // a sideways Joy-Con has no triggers, so SL and SR take the top of the band
    if matches!(s, Layout::Sideways(_)) {
        let top = r.top() + w * pad::TOUCHPAD[1];
        for h in &mut v {
            if let ("L1" | "R1", Shp::Rect(b, rd)) = (h.control, h.shape) {
                h.shape = Shp::Rect(b.translate(vec2(0.0, top - b.top())), rd);
            }
        }
    }
    // with no touchpad to flank, minus and plus move in towards the middle
    if matches!(s, Layout::Switch | Layout::Plain) {
        for h in &mut v {
            let x = match h.control {
                "Share" => 0.355,
                "Options" => 0.595,
                _ => continue,
            };
            h.shape = Shp::Rect(rect(x, 0.150, x + 0.050, 0.185), 6.0);
        }
    }
    v
}

fn body_of(s: Layout, c: &Controller) -> Body {
    match s {
        Layout::Left => Body::JoyConLeft(shell_colour(c, Side::L)),
        Layout::Right => Body::JoyConRight(shell_colour(c, Side::R)),
        Layout::Sideways(side) => Body::Sideways(shell_colour(c, side)),
        _ => {
            let colour = c.color.as_deref().and_then(hex_colour);
            let light = match s {
                Layout::Ds4 => colour.map(Light::Bar),
                Layout::DualSense => colour.map(Light::Strips),
                _ => None,
            };
            Body::Pad { touch: matches!(s, Layout::Ds4 | Layout::DualSense), light }
        }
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
        "Touchpad" => 11,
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

/// `#RRGGBB`, as the core sends a light's colour.
pub fn hex_colour(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?))
}

// ---- touchpad trail ----

/// How long a swipe stays visible, in seconds.
pub const TRAIL_SECS: f64 = 0.3;

#[derive(Clone, Copy, Debug)]
struct TrailPoint {
    id: u8,
    at: Vec2,
    time: f64,
}

/// Where the fingers have been on one touchpad, newest last (normalised).
#[derive(Clone, Default, Debug)]
pub struct Trail {
    points: VecDeque<TrailPoint>,
    /// The fingers that are down now.
    down: Vec<u8>,
}

impl Trail {
    /// Records the fingers at `now` and forgets what has faded out.
    pub fn step(&mut self, touches: &[Touch], now: f64) {
        self.points.retain(|p| now - p.time < TRAIL_SECS);
        self.down.clear();
        for t in touches.iter().take(2) {
            let at = vec2(t.x.clamp(0.0, 1.0), t.y.clamp(0.0, 1.0));
            self.down.push(t.id);
            match self.points.iter_mut().rev().find(|p| p.id == t.id) {
                // a resting finger does not pile points up
                Some(p) if p.at == at => p.time = now,
                _ => self.points.push_back(TrailPoint { id: t.id, at, time: now }),
            }
        }
    }

    /// Whether there is still something to animate.
    pub fn moving(&self) -> bool {
        !self.points.is_empty()
    }

    /// 1 when fresh, 0 when gone.
    pub fn strength(age: f64) -> f32 {
        (1.0 - age / TRAIL_SECS).clamp(0.0, 1.0) as f32
    }

    /// The swipe lines, and a dot under each finger that is down.
    fn paint(&self, out: &mut Vec<Shape>, pad: Rect, now: f64, colour: Color32) {
        let radius = pad.height() * 0.07;
        let inner = pad.shrink(radius);
        for id in self.finger_ids() {
            let line: Vec<(Pos2, f32)> = self.points.iter().filter(|p| p.id == id).map(|p| (touch_point(inner, p.at), Self::strength(now - p.time))).collect();
            for w in line.windows(2) {
                let k = w[0].1;
                out.push(Shape::line_segment([w[0].0, w[1].0], Stroke::new(radius * (0.4 + k), colour.gamma_multiply(k))));
            }
            if let Some(&(head, k)) = line.last() {
                let r = if self.down.contains(&id) { radius } else { radius * k };
                out.push(Shape::circle_filled(head, r, colour.gamma_multiply(k)));
            }
        }
    }

    /// Every finger with something left to draw.
    fn finger_ids(&self) -> Vec<u8> {
        let mut ids: Vec<u8> = self.points.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// A normalised touch position inside `pad`.
pub fn touch_point(pad: Rect, at: Vec2) -> Pos2 {
    pad.min + vec2(at.x.clamp(0.0, 1.0) * pad.width(), at.y.clamp(0.0, 1.0) * pad.height())
}

/// The drawing at `r` in its current state (before tilting).
fn shapes(ui: &Ui, r: Rect, s: Layout, body: Body, input: Option<&Input>, trail: &Trail, now: f64) -> Vec<Shape> {
    let accent = accent_of(ui);
    let mut out = vec![];
    pad::body(&mut out, r, body);
    let neutral = Input { index: 0, lx: 128, ly: 128, rx: 128, ry: 128, l2: 0, r2: 0, buttons: 0, gyro: [0.0; 3], accel: [0.0; 3], touch: vec![] };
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
            if v > 170 {
                look.ink = CHROME;
            }
        }
        pad::paint_face(ui, &mut out, h, label, look.ink, TEXT_CAPTION * (r.width() / TEXT_BASE_W).max(1.0));
        if let ("Touchpad", Shp::Rect(rect, _)) = (h.control, h.shape) {
            trail.paint(&mut out, rect, now, if down { CHROME } else { accent });
        }
    }
    out
}

// ---- tilt ----

/// The most the drawing turns.
pub const MAX_TURN: f32 = 25.0 * std::f32::consts::PI / 180.0;
/// At full pitch: how much wider or narrower the top and bottom edges get
/// (the sides then lean about 4 degrees), and how much shorter the drawing is.
pub const MAX_KEYSTONE: f32 = 0.045;
pub const MAX_SHORTEN: f32 = 0.04;
/// Low-pass time constant, and how fast a turn (yaw) settles back, in seconds.
const SMOOTH_SECS: f32 = 0.08;
const YAW_SECS: f32 = 0.5;

/// Smoothed orientation of one drawing, in radians.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tilt {
    /// Clockwise on screen.
    pub turn: f32,
    /// Positive with the far (top) edge raised, towards the player.
    pub pitch: f32,
    yaw: f32,
}

impl Tilt {
    /// Advances by `dt` seconds. Gravity (`accel`, in g, as DS4Windows reports
    /// it: flat is y = -1) gives roll and pitch. The raw axes are x to the
    /// player's right, y out of the face, z towards the player; DS4Windows
    /// negates x and y but not z (`SixAxis.populate`), so z < 0 means the far
    /// edge is raised, and z > 0 that it is pitched away. A positive
    /// `gyroPitch` is the far edge rising (gyro mouse moves the cursor up for
    /// it). The gyro's yaw rate (deg/s) has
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

/// How the flat drawing is moved: pitch as a mild perspective (the edge that
/// recedes gets narrower: the top when pitched away, the bottom when pitched
/// towards the player), then the turn about the centre. Straight horizontal
/// and vertical edges stay straight.
#[derive(Clone, Copy, Debug)]
pub struct Warp {
    sin: f32,
    cos: f32,
    /// Positive widens the top.
    keystone: f32,
    height: f32,
    half_h: f32,
    scale: f32,
    from: Pos2,
    to: Pos2,
}

impl Warp {
    pub fn new(of: Rect, turn: f32, pitch: f32) -> Warp {
        let amount = (pitch / MAX_TURN).clamp(-1.0, 1.0);
        let (sin, cos) = turn.sin_cos();
        let half_h = (of.height() / 2.0).max(1.0);
        Warp { sin, cos, keystone: amount * MAX_KEYSTONE, height: 1.0 - MAX_SHORTEN * amount.abs(), half_h, scale: 1.0, from: of.center(), to: of.center() }
    }

    pub fn apply(&self, p: Pos2) -> Pos2 {
        let v = p - self.from;
        let x = v.x * (1.0 - self.keystone * v.y / self.half_h);
        let y = v.y * self.height;
        self.to + vec2(self.cos * x - self.sin * y, self.sin * x + self.cos * y) * self.scale
    }

    /// Shrinks the result, if needed, so that `r` stays inside `slot`.
    pub fn fit(mut self, r: Rect, slot: Rect) -> Warp {
        let mut half = Vec2::ZERO;
        for p in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
            half = half.max((self.apply(p) - self.to).abs());
        }
        self.scale *= (slot.width() / 2.0 / half.x).min(slot.height() / 2.0 / half.y).min(1.0);
        self.to = slot.center();
        self
    }
}

/// Tessellates the shapes and moves every vertex through the warp.
fn paint_transformed(ui: &Ui, shapes: Vec<Shape>, t: Warp) {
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

/// The drawing's width (as `pad` measures it) and the height of its slot: as
/// large as `avail_w` and a slot no taller than `max_h` allow.
pub fn fit_size(avail_w: f32, max_h: f32, body: Body) -> (f32, f32) {
    let unit = 1000.0;
    let (slab, _) = pad::body_slab(Rect::from_min_size(Pos2::ZERO, vec2(unit, pad::height_for(unit))), body);
    let (fx, fy) = (slab.width() / unit, slab.height() / unit);
    let width = (avail_w * FILL_W / fx).min(max_h / (fy * HEADROOM));
    (width, width * fy * HEADROOM)
}

/// Draws one controller's live view, filling the available width up to `max_h`
/// tall. Returns true when its light was clicked (to change the colour).
pub fn live_pad(ui: &mut Ui, c: &Controller, pair: bool, input: Option<&Input>, max_h: f32) -> bool {
    let layout = layout_of(c, pair);
    let body = body_of(layout, c);
    let avail = ui.available_width();
    let (width, height) = fit_size(avail, max_h, body);
    let (slot, _) = ui.allocate_exact_size(vec2(avail, height), Sense::hover());
    if !ui.is_rect_visible(slot) {
        return false;
    }
    let id = Id::unique(("live-tilt", c.index));
    let mut tilt: Tilt = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    tilt.step(input, ui.input(|i| i.stable_dt));
    ui.ctx().data_mut(|d| d.insert_temp(id, tilt));
    if tilt.moving() {
        ui.ctx().request_repaint();
    }
    let trail_id = Id::unique(("live-trail", c.index));
    let mut trail: Trail = ui.ctx().data(|d| d.get_temp(trail_id)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    trail.step(input.map_or(&[], |i| &i.touch), now);
    ui.ctx().data_mut(|d| d.insert_temp(trail_id, trail.clone()));
    if trail.moving() {
        ui.ctx().request_repaint();
    }
    let r = Rect::from_center_size(slot.center(), vec2(width, pad::height_for(width)));
    let drawn = shapes(ui, r, layout, body, input, &trail, now);
    // the drawing's own bounds, which are narrower than `r` for one Joy-Con
    let used = drawn.iter().fold(Rect::NOTHING, |a, s| a.union(s.visual_bounding_rect()));
    let t = Warp::new(used, tilt.turn, tilt.pitch).fit(used, slot);
    paint_transformed(ui, drawn, t);
    let mut clicked = false;
    if let Body::Pad { light: Some(light), .. } = body {
        for (n, full) in pad::light_rects(r, light).into_iter().enumerate() {
            // the light's place on screen after tilting, with room to hit it
            let hit = [full.left_top(), full.right_top(), full.left_bottom(), full.right_bottom()]
                .into_iter()
                .fold(Rect::NOTHING, |mut a, p| {
                    a.extend_with(t.apply(p));
                    a
                });
            let hit = Rect::from_center_size(hit.center(), hit.size().max(Vec2::splat(20.0)));
            let resp = ui.interact(hit, Id::unique(("lightbar", c.index, n)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Lightbar colour"));
            clicked |= resp.on_hover_text("Change the lightbar colour").on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        }
    }
    if input.is_none() {
        // in the slot's bottom margin, so the card does not change height
        let line = Rect::from_min_max(pos2(slot.left(), slot.bottom() - 18.0), slot.max);
        ui.put(line, egui::Label::new(caption("Waiting for input. Move a stick or press a button.")).truncate());
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(accel: [f32; 3], yaw_rate: f32) -> Input {
        Input { index: 0, lx: 128, ly: 128, rx: 128, ry: 128, l2: 0, r2: 0, buttons: 0, gyro: [0.0, yaw_rate, 0.0], accel, touch: vec![] }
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

    fn frame() -> Rect {
        Rect::from_center_size(pos2(100.0, 100.0), vec2(200.0, 100.0))
    }

    #[test]
    fn warp_is_identity_when_level_and_turns_clockwise() {
        assert!(close(Warp::new(frame(), 0.0, 0.0).apply(pos2(130.0, 80.0)), pos2(130.0, 80.0)));
        // a point to the right goes down when turned clockwise on screen
        let t = Warp::new(frame(), std::f32::consts::FRAC_PI_2, 0.0);
        assert!(close(t.apply(pos2(110.0, 100.0)), pos2(100.0, 110.0)));
    }

    #[test]
    fn the_edge_pitched_away_gets_narrower() {
        let r = frame();
        let widths = |pitch: f32| {
            let t = Warp::new(r, 0.0, pitch);
            assert!(close(t.apply(r.center()), r.center()));
            (t.apply(r.right_top()).x - t.apply(r.left_top()).x, t.apply(r.right_bottom()).x - t.apply(r.left_bottom()).x)
        };
        // top away from the player (z > 0, negative pitch): the top recedes
        let (top, bottom) = widths(-MAX_TURN);
        assert!(top < r.width() && bottom > r.width(), "{top} {bottom}");
        let (top, bottom) = widths(MAX_TURN);
        assert!(top > r.width() && bottom < r.width(), "{top} {bottom}");
        // no sideways lean of the horizontal edges, and only slightly shorter
        let t = Warp::new(r, 0.0, -MAX_TURN);
        assert_eq!(t.apply(r.left_top()).y, t.apply(r.right_top()).y);
        assert!((t.apply(r.center_bottom()).y - t.apply(r.center_top()).y - r.height() * (1.0 - MAX_SHORTEN)).abs() < 0.01);
    }

    #[test]
    fn pitching_the_top_away_reads_as_negative_pitch() {
        let mut t = Tilt::default();
        settle(&mut t, Some(&input([0.0, -0.94, 0.34], 0.0)));
        assert!(t.pitch < -0.3, "{t:?}");
    }

    #[test]
    fn the_drawing_fills_its_width_until_the_height_runs_out() {
        let body = Body::Pad { touch: true, light: None };
        let (w, h) = fit_size(663.0, 616.0, body);
        assert!((w * 0.92 - 663.0 * FILL_W).abs() < 0.5 && h < 616.0, "{w} {h}");
        let (w, h) = fit_size(663.0, 300.0, body);
        assert!((h - 300.0).abs() < 0.01 && w * 0.92 < 663.0, "{w} {h}");
    }

    #[test]
    fn fit_keeps_the_tilted_drawing_in_its_slot() {
        let r = Rect::from_center_size(pos2(200.0, 200.0), vec2(320.0, 218.0));
        let slot = Rect::from_center_size(pos2(200.0, 200.0), vec2(320.0, 300.0));
        for pitch in [MAX_TURN, -MAX_TURN] {
            let t = Warp::new(r, MAX_TURN, pitch).fit(r, slot);
            for p in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                assert!(slot.expand(0.01).contains(t.apply(p)));
            }
        }
    }

    fn touch(id: u8, x: f32, y: f32) -> Touch {
        Touch { id, x, y }
    }

    #[test]
    fn a_swipe_leaves_a_trail_that_fades_out() {
        let mut t = Trail::default();
        for n in 0..5 {
            t.step(&[touch(1, 0.1 * n as f32, 0.5)], 0.05 * f64::from(n));
        }
        assert_eq!(t.points.len(), 5);
        // lifted: the old points go first
        t.step(&[], 0.36);
        assert_eq!(t.points.len(), 3);
        assert!(t.moving());
        t.step(&[], 0.6);
        assert!(!t.moving());
        assert_eq!(Trail::strength(0.0), 1.0);
        assert!((Trail::strength(TRAIL_SECS / 2.0) - 0.5).abs() < 1e-6);
        assert_eq!(Trail::strength(1.0), 0.0);
    }

    #[test]
    fn a_resting_finger_stays_without_piling_up_and_two_fingers_are_kept_apart() {
        let mut t = Trail::default();
        for n in 0..100 {
            t.step(&[touch(1, 0.2, 0.2), touch(2, 0.8, 0.8), touch(3, 0.5, 0.5)], f64::from(n) * 0.05);
        }
        assert_eq!(t.finger_ids(), vec![1, 2]);
        assert_eq!(t.points.len(), 2);
    }

    #[test]
    fn touch_positions_map_onto_the_pad_and_are_clamped() {
        let pad = Rect::from_min_max(pos2(10.0, 20.0), pos2(110.0, 70.0));
        assert_eq!(touch_point(pad, vec2(0.0, 0.0)), pad.left_top());
        assert_eq!(touch_point(pad, vec2(1.0, 1.0)), pad.right_bottom());
        assert_eq!(touch_point(pad, vec2(0.5, 0.5)), pad.center());
        assert_eq!(touch_point(pad, vec2(-1.0, 3.0)), pad.left_bottom());
        let mut t = Trail::default();
        t.step(&[touch(1, 2.0, -1.0)], 0.0);
        assert_eq!(t.points[0].at, vec2(1.0, 0.0));
    }

    #[test]
    fn the_light_takes_the_controllers_colour() {
        assert_eq!(hex_colour("#1E3CFF"), Some(Color32::from_rgb(0x1E, 0x3C, 0xFF)));
        assert_eq!(hex_colour("1E3CFF"), None);
        assert_eq!(hex_colour("#12"), None);
    }

    #[test]
    fn every_control_of_every_layout_sits_inside_the_body() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(320.0, pad::height_for(320.0)));
        let layouts = [Layout::DualSense, Layout::Ds4, Layout::Switch, Layout::Plain, Layout::Left, Layout::Right, Layout::Sideways(Side::L), Layout::Sideways(Side::R)];
        for s in layouts {
            let kind = match s {
                Layout::Left => Body::JoyConLeft(Color32::WHITE),
                Layout::Right => Body::JoyConRight(Color32::WHITE),
                Layout::Sideways(_) => Body::Sideways(Color32::WHITE),
                _ => Body::Pad { touch: true, light: None },
            };
            let (slab, radii) = pad::body_slab(r, kind);
            let inside = |p: Pos2, margin: f32| {
                let slab = slab.shrink(margin);
                let corner = |c: u8, x: f32, y: f32, sx: f32, sy: f32| {
                    let k = (f32::from(c) - margin).max(0.0);
                    let centre = pos2(x + sx * k, y + sy * k);
                    (p.x - centre.x) * sx < 0.0 && (p.y - centre.y) * sy < 0.0 && p.distance(centre) > k
                };
                slab.contains(p)
                    && !corner(radii.nw, slab.left(), slab.top(), 1.0, 1.0)
                    && !corner(radii.ne, slab.right(), slab.top(), -1.0, 1.0)
                    && !corner(radii.sw, slab.left(), slab.bottom(), 1.0, -1.0)
                    && !corner(radii.se, slab.right(), slab.bottom(), -1.0, -1.0)
            };
            for h in controls(s, r) {
                let b = h.shape.bounds();
                let points = match h.shape {
                    Shp::Circle(c, rad) => (0..24).map(|i| c + Vec2::angled(i as f32 * std::f32::consts::TAU / 24.0) * rad).collect::<Vec<_>>(),
                    Shp::Rect(_, rd) => {
                        let k = rd * 0.3;
                        vec![b.left_top() + vec2(k, k), b.right_top() + vec2(-k, k), b.left_bottom() + vec2(k, -k), b.right_bottom() + vec2(-k, -k)]
                    }
                };
                for p in points {
                    assert!(inside(p, 3.0), "{s:?}: {} is not inside the body", h.control);
                }
            }
        }
    }

    #[test]
    fn the_touchpad_is_one_button_in_the_live_view() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(320.0, pad::height_for(320.0)));
        for s in [Layout::Ds4, Layout::DualSense] {
            let touch: Vec<_> = controls(s, r).iter().filter(|h| h.control.starts_with("Touch")).map(|h| h.control).collect();
            assert_eq!(touch, ["Touchpad"]);
        }
        assert!(is_down(&Input { buttons: 1 << 11, ..input([0.0; 3], 0.0) }, "Touchpad"));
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
