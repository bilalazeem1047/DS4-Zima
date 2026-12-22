//! The controller drawing shared by the profile editor and the live view:
//! the geometry of every control and how to paint it, as a list of shapes.
use eframe::egui::{epaint::CornerRadius, pos2, vec2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Ui};
use zima_ui::{theme::*, *};

#[derive(Clone, Copy)]
pub enum Glyph {
    None,
    Up,
    Down,
    Left,
    Right,
    Triangle,
    Circle,
    Cross,
    Square,
}

#[derive(Clone, Copy)]
pub enum Shp {
    Circle(Pos2, f32),
    Rect(Rect, f32),
}

impl Shp {
    pub fn bounds(self) -> Rect {
        match self {
            Shp::Circle(c, r) => Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)),
            Shp::Rect(r, _) => r,
        }
    }
    pub fn contains(self, p: Pos2) -> bool {
        match self {
            Shp::Circle(c, r) => c.distance(p) <= r,
            Shp::Rect(r, _) => r.contains(p),
        }
    }
}

pub struct Hot {
    pub control: &'static str,
    pub shape: Shp,
    pub glyph: Glyph,
}

/// The stick-ish and touchpad-ish controls a hotspot stands for.
pub fn hotspot_of(control: &str) -> &str {
    match control {
        "LXNeg" | "LXPos" | "LYNeg" | "LYPos" | "LSOuter" => "L3",
        "RXNeg" | "RXPos" | "RYNeg" | "RYPos" | "RSOuter" => "R3",
        other => other,
    }
}

pub fn hotspots(r: Rect) -> Vec<Hot> {
    let w = r.width();
    let at = |x: f32, y: f32| pos2(r.left() + w * x, r.top() + w * y);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let mut v = vec![];
    // the top band is as tall as the touchpad: trigger over bumper on each side
    let [_, top, _, bottom] = TOUCHPAD;
    let half = (bottom - top - SHOULDER_GAP) / 2.0;
    for (control, x, y) in [("L2", SHOULDER_X, top), ("R2", 1.0 - SHOULDER_X - SHOULDER_W, top), ("L1", SHOULDER_X, bottom - half), ("R1", 1.0 - SHOULDER_X - SHOULDER_W, bottom - half)] {
        v.push(Hot { control, shape: Shp::Rect(rect(x, y, x + SHOULDER_W, y + half), 6.0), glyph: Glyph::None });
    }
    // touchpad: an upper strip and two halves
    v.push(Hot { control: "TouchUpper", shape: Shp::Rect(rect(0.345, 0.053, 0.655, 0.088), 4.0), glyph: Glyph::None });
    v.push(Hot { control: "TouchLeft", shape: Shp::Rect(rect(0.345, 0.097, 0.495, 0.207), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "TouchRight", shape: Shp::Rect(rect(0.505, 0.097, 0.655, 0.207), 6.0), glyph: Glyph::None });
    // system buttons: beside the top of the touchpad, and centred under it
    v.push(Hot { control: "Share", shape: Shp::Rect(rect(0.268, 0.047, 0.303, 0.097), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "Options", shape: Shp::Rect(rect(0.697, 0.047, 0.732, 0.097), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "PS", shape: Shp::Circle(at(0.5, 0.264), w * 0.026), glyph: Glyph::None });
    v.push(Hot { control: "Mute", shape: Shp::Rect(rect(0.475, 0.305, 0.525, 0.330), 5.0), glyph: Glyph::None });
    // sticks (the click; directions are picked in the side card)
    v.push(Hot { control: "L3", shape: Shp::Circle(at(0.362, 0.430), w * 0.074), glyph: Glyph::None });
    v.push(Hot { control: "R3", shape: Shp::Circle(at(0.638, 0.430), w * 0.074), glyph: Glyph::None });
    // d-pad
    let (dx, dy, a) = (0.188, 0.351, 0.058);
    v.push(Hot { control: "DpadUp", shape: Shp::Rect(rect(dx - a / 2.0, dy - a * 1.55, dx + a / 2.0, dy - a * 0.55), 4.0), glyph: Glyph::Up });
    v.push(Hot { control: "DpadDown", shape: Shp::Rect(rect(dx - a / 2.0, dy + a * 0.55, dx + a / 2.0, dy + a * 1.55), 4.0), glyph: Glyph::Down });
    v.push(Hot { control: "DpadLeft", shape: Shp::Rect(rect(dx - a * 1.55, dy - a / 2.0, dx - a * 0.55, dy + a / 2.0), 4.0), glyph: Glyph::Left });
    v.push(Hot { control: "DpadRight", shape: Shp::Rect(rect(dx + a * 0.55, dy - a / 2.0, dx + a * 1.55, dy + a / 2.0), 4.0), glyph: Glyph::Right });
    // face buttons
    let (fx, fy, d) = (0.814, 0.351, 0.077);
    let rr = w * 0.0345;
    v.push(Hot { control: "Triangle", shape: Shp::Circle(at(fx, fy - d), rr), glyph: Glyph::Triangle });
    v.push(Hot { control: "Cross", shape: Shp::Circle(at(fx, fy + d), rr), glyph: Glyph::Cross });
    v.push(Hot { control: "Square", shape: Shp::Circle(at(fx - d, fy), rr), glyph: Glyph::Square });
    v.push(Hot { control: "Circle", shape: Shp::Circle(at(fx + d, fy), rr), glyph: Glyph::Circle });
    v
}

/// Height of the drawing for a given width.
pub fn height_for(w: f32) -> f32 {
    w * 0.56
}

/// Which silhouette is under the controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// A two-stick pad; `touch` adds the touchpad plate and the light.
    Pad { touch: bool, light: Option<Light> },
    /// One upright Joy-Con, outlined in its shell colour.
    JoyConLeft(Color32),
    JoyConRight(Color32),
    /// One Joy-Con held sideways.
    Sideways(Color32),
}

/// The controller's own light, in the colour it is showing now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    /// DS4: one bar above the touchpad.
    Bar(Color32),
    /// DualSense: a strip down each side of the touchpad.
    Strips(Color32),
}

/// The touchpad plate, as fractions of the drawing's width (x0, y0, x1, y1).
pub const TOUCHPAD: [f32; 4] = [0.335, 0.045, 0.665, 0.215];

/// Triggers and bumpers: one width, this far in from each side.
const SHOULDER_X: f32 = 0.085;
const SHOULDER_W: f32 = 0.17;
const SHOULDER_GAP: f32 = 0.01;

/// The slab under the controls, and its corner radii.
pub fn body_slab(r: Rect, kind: Body) -> (Rect, CornerRadius) {
    let w = r.width();
    // u8 is the largest radius egui holds
    let px = |f: f32| (w * f).min(255.0) as u8;
    let (small, big) = (px(0.10), px(0.14));
    let slab = |x0: f32, x1: f32| Rect::from_min_max(r.left_top() + vec2(x0, 0.005) * w, r.left_top() + vec2(x1, 0.545) * w);
    match kind {
        Body::Pad { .. } => (slab(0.04, 0.96), CornerRadius { nw: small, ne: small, sw: px(0.17), se: px(0.17) }),
        Body::JoyConLeft(_) => (slab(0.06, 0.55), CornerRadius { nw: small, sw: big, ne: 8, se: 8 }),
        Body::JoyConRight(_) => (slab(0.45, 0.94), CornerRadius { nw: 8, sw: 8, ne: small, se: big }),
        Body::Sideways(_) => (slab(0.06, 0.94), CornerRadius { nw: small, ne: small, sw: big, se: big }),
    }
}

/// Where the light is when it shines at full brightness.
pub fn light_rects(r: Rect, light: Light) -> Vec<Rect> {
    let w = r.width();
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(r.left_top() + vec2(x0, y0) * w, r.left_top() + vec2(x1, y1) * w);
    match light {
        Light::Bar(_) => vec![rect(0.40, 0.022, 0.60, 0.035)],
        Light::Strips(_) => vec![rect(0.314, 0.057, 0.327, 0.203), rect(0.673, 0.057, 0.686, 0.203)],
    }
}

/// The hue at full brightness, and the brightness (0..1) it had. `None` for black.
pub fn light_level(c: Color32) -> Option<(Color32, f32)> {
    let max = c.r().max(c.g()).max(c.b());
    if max == 0 {
        return None;
    }
    let up = |v: u8| (u32::from(v) * 255 / u32::from(max)) as u8;
    Some((Color32::from_rgb(up(c.r()), up(c.g()), up(c.b())), f32::from(max) / 255.0))
}

/// The shortest a light that is on gets drawn, as a share of full.
const MIN_LIT: f32 = 0.08;

/// The part of a light that shines: shorter from both ends as it dims.
pub fn lit_part(full: Rect, level: f32) -> Rect {
    let k = level.clamp(MIN_LIT, 1.0);
    let size = if full.width() >= full.height() { vec2(full.width() * k, full.height()) } else { vec2(full.width(), full.height() * k) };
    Rect::from_center_size(full.center(), size)
}

fn light_shapes(out: &mut Vec<Shape>, r: Rect, light: Light) {
    let w = r.width();
    let (Light::Bar(colour) | Light::Strips(colour)) = light;
    for full in light_rects(r, light) {
        match light_level(colour) {
            // the unlit plastic behind a dimmed light stays visible
            Some((hue, level)) => {
                out.push(Shape::rect_filled(full, 3.0, OFF));
                let lit = lit_part(full, level);
                out.push(Shape::rect_filled(lit.expand(w * 0.006), 6.0, hue.gamma_multiply(0.25)));
                out.push(Shape::rect_filled(lit, 3.0, hue));
            }
            None => out.push(Shape::rect_stroke(full, 3.0, outline(), StrokeKind::Inside)),
        }
    }
}

fn outline() -> Stroke {
    Stroke::new(1.0, white(EDGE_ALPHA as u8 + 12))
}

pub fn body(out: &mut Vec<Shape>, r: Rect, kind: Body) {
    let w = r.width();
    let (slab, corners) = body_slab(r, kind);
    out.push(Shape::rect_filled(slab, corners, RAISED));
    let (touch, light) = match kind {
        Body::JoyConLeft(shell) | Body::JoyConRight(shell) | Body::Sideways(shell) => {
            out.push(Shape::rect_stroke(slab, corners, Stroke::new(2.0, shell), StrokeKind::Inside));
            return;
        }
        Body::Pad { touch, light } => (touch, light),
    };
    out.push(Shape::rect_stroke(slab, corners, outline(), StrokeKind::Inside));
    if touch {
        let [x0, y0, x1, y1] = TOUCHPAD;
        let pad = Rect::from_min_max(r.left_top() + vec2(x0, y0) * w, r.left_top() + vec2(x1, y1) * w);
        out.push(Shape::rect_filled(pad, 10.0, CARD));
        out.push(Shape::rect_stroke(pad, 10.0, outline(), StrokeKind::Inside));
        match light {
            Some(light) => light_shapes(out, r, light),
            None => out.extend(light_rects(r, Light::Bar(OFF)).into_iter().map(|bar| Shape::rect_filled(bar, 3.0, OFF))),
        }
    }
}

fn draw_glyph(out: &mut Vec<Shape>, c: Pos2, g: Glyph, size: f32, col: Color32) {
    let s = Stroke::new(1.5, col);
    let k = size;
    match g {
        Glyph::None => {}
        Glyph::Up => out.push(Shape::line(vec![c + vec2(-k, k * 0.5), c + vec2(0.0, -k * 0.5), c + vec2(k, k * 0.5)], s)),
        Glyph::Down => out.push(Shape::line(vec![c + vec2(-k, -k * 0.5), c + vec2(0.0, k * 0.5), c + vec2(k, -k * 0.5)], s)),
        Glyph::Left => out.push(Shape::line(vec![c + vec2(k * 0.5, -k), c + vec2(-k * 0.5, 0.0), c + vec2(k * 0.5, k)], s)),
        Glyph::Right => out.push(Shape::line(vec![c + vec2(-k * 0.5, -k), c + vec2(k * 0.5, 0.0), c + vec2(-k * 0.5, k)], s)),
        Glyph::Triangle => out.push(Shape::closed_line(vec![c + vec2(0.0, -k), c + vec2(k * 0.95, k * 0.7), c + vec2(-k * 0.95, k * 0.7)], s)),
        Glyph::Circle => out.push(Shape::circle_stroke(c, k * 0.9, s)),
        Glyph::Cross => {
            out.push(Shape::line_segment([c + vec2(-k * 0.8, -k * 0.8), c + vec2(k * 0.8, k * 0.8)], s));
            out.push(Shape::line_segment([c + vec2(-k * 0.8, k * 0.8), c + vec2(k * 0.8, -k * 0.8)], s));
        }
        Glyph::Square => out.push(Shape::rect_stroke(Rect::from_center_size(c, vec2(k * 1.7, k * 1.7)), 1.0, s, StrokeKind::Middle)),
    }
}

/// How one control is coloured.
#[derive(Clone, Copy)]
pub struct Look {
    pub fill: Color32,
    pub stroke: Stroke,
    pub ink: Color32,
}

impl Look {
    /// A control with nothing going on.
    pub fn idle() -> Look {
        Look { fill: OFF, stroke: outline(), ink: text_second() }
    }
}

/// The control's background (with the inner ring of a stick).
pub fn paint_base(out: &mut Vec<Shape>, h: &Hot, look: Look) {
    match h.shape {
        Shp::Circle(c, r) => {
            out.push(Shape::circle_filled(c, r, look.fill));
            out.push(Shape::circle_stroke(c, r, look.stroke));
        }
        Shp::Rect(r, rd) => {
            out.push(Shape::rect_filled(r, rd, look.fill));
            out.push(Shape::rect_stroke(r, rd, look.stroke, StrokeKind::Inside));
        }
    }
}

/// The glyph or text on a control, the text at `size`.
pub fn paint_face(ui: &Ui, out: &mut Vec<Shape>, h: &Hot, label: &str, ink: Color32, size: f32) {
    let b = h.shape.bounds();
    draw_glyph(out, b.center(), h.glyph, b.width().min(b.height()) * 0.22, ink);
    if h.glyph_label_needed() {
        let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(size), ink);
        out.push(Shape::galley(b.center() - galley.size() / 2.0, galley, ink));
    }
}

impl Hot {
    /// Shoulders and rail buttons get a small text label.
    pub fn glyph_label_needed(&self) -> bool {
        matches!(self.glyph, Glyph::None) && !matches!(self.control, "L3" | "R3" | "PS" | "Touchpad" | "TouchUpper" | "TouchLeft" | "TouchRight" | "Mute" | "Share" | "Options" | "Capture")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::CONTROLS;

    #[test]
    fn a_dim_light_keeps_its_hue_and_gets_shorter() {
        assert_eq!(light_level(Color32::BLACK), None);
        let (hue, level) = light_level(Color32::from_rgb(0, 20, 51)).unwrap();
        assert_eq!(hue, Color32::from_rgb(0, 100, 255));
        assert!((level - 0.2).abs() < 1e-6);
        assert_eq!(light_level(Color32::from_rgb(255, 128, 0)).unwrap(), (Color32::from_rgb(255, 128, 0), 1.0));
        let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 8.0));
        assert_eq!(lit_part(bar, 0.5), Rect::from_min_size(pos2(25.0, 0.0), vec2(50.0, 8.0)));
        let strip = Rect::from_min_size(pos2(0.0, 0.0), vec2(8.0, 100.0));
        assert_eq!(lit_part(strip, 0.5), Rect::from_min_size(pos2(0.0, 25.0), vec2(8.0, 50.0)));
        assert!(lit_part(strip, 0.001).height() > 0.0);
    }

    #[test]
    fn every_hotspot_is_a_known_control() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, height_for(400.0)));
        for h in hotspots(r) {
            assert!(CONTROLS.iter().any(|c| c.xml == h.control), "{}", h.control);
            assert!(r.contains_rect(h.shape.bounds().shrink(0.5)), "{} inside the drawing", h.control);
        }
    }

    #[test]
    fn shoulders_match_and_fill_the_touchpad_band() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, height_for(400.0)));
        let spots = hotspots(r);
        let of = |c: &str| spots.iter().find(|h| h.control == c).unwrap().shape.bounds();
        for c in ["L1", "R1", "R2"] {
            assert!((of(c).width() - of("L2").width()).abs() < 0.01 && (of(c).height() - of("L2").height()).abs() < 0.01, "{c}");
        }
        let [_, top, _, bottom] = TOUCHPAD;
        assert!((of("L2").top() - 400.0 * top).abs() < 0.01 && (of("L1").bottom() - 400.0 * bottom).abs() < 0.01);
    }

    #[test]
    fn hotspots_do_not_overlap() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, height_for(400.0)));
        let spots = hotspots(r);
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[i + 1..] {
                assert!(!a.shape.bounds().intersects(b.shape.bounds()) || matches!((a.shape, b.shape), (Shp::Circle(..), _) | (_, Shp::Circle(..))) && !circles_collide(a, b), "{} overlaps {}", a.control, b.control);
            }
        }
    }

    fn circles_collide(a: &Hot, b: &Hot) -> bool {
        // approximate: circle vs anything collides if the centre of one lies in the other
        a.shape.contains(b.shape.bounds().center()) || b.shape.contains(a.shape.bounds().center())
    }
}
