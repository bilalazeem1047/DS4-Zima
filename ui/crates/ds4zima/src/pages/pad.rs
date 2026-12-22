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
    // triggers and bumpers
    v.push(Hot { control: "L2", shape: Shp::Rect(rect(0.10, 0.00, 0.30, 0.07), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "R2", shape: Shp::Rect(rect(0.70, 0.00, 0.90, 0.07), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "L1", shape: Shp::Rect(rect(0.09, 0.085, 0.31, 0.135), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "R1", shape: Shp::Rect(rect(0.69, 0.085, 0.91, 0.135), 6.0), glyph: Glyph::None });
    // touchpad: an upper strip and two halves
    v.push(Hot { control: "TouchUpper", shape: Shp::Rect(rect(0.34, 0.165, 0.66, 0.205), 4.0), glyph: Glyph::None });
    v.push(Hot { control: "TouchLeft", shape: Shp::Rect(rect(0.34, 0.215, 0.495, 0.34), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "TouchRight", shape: Shp::Rect(rect(0.505, 0.215, 0.66, 0.34), 6.0), glyph: Glyph::None });
    // system buttons
    v.push(Hot { control: "Share", shape: Shp::Rect(rect(0.265, 0.19, 0.315, 0.225), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "Options", shape: Shp::Rect(rect(0.685, 0.19, 0.735, 0.225), 6.0), glyph: Glyph::None });
    v.push(Hot { control: "PS", shape: Shp::Circle(at(0.5, 0.455), w * 0.026), glyph: Glyph::None });
    v.push(Hot { control: "Mute", shape: Shp::Rect(rect(0.475, 0.505, 0.525, 0.53), 5.0), glyph: Glyph::None });
    // sticks (the click; directions are picked in the side card)
    v.push(Hot { control: "L3", shape: Shp::Circle(at(0.355, 0.47), w * 0.085), glyph: Glyph::None });
    v.push(Hot { control: "R3", shape: Shp::Circle(at(0.645, 0.47), w * 0.085), glyph: Glyph::None });
    // d-pad
    let (dx, dy, a) = (0.17, 0.27, 0.05);
    v.push(Hot { control: "DpadUp", shape: Shp::Rect(rect(dx - a / 2.0, dy - a * 1.55, dx + a / 2.0, dy - a * 0.55), 4.0), glyph: Glyph::Up });
    v.push(Hot { control: "DpadDown", shape: Shp::Rect(rect(dx - a / 2.0, dy + a * 0.55, dx + a / 2.0, dy + a * 1.55), 4.0), glyph: Glyph::Down });
    v.push(Hot { control: "DpadLeft", shape: Shp::Rect(rect(dx - a * 1.55, dy - a / 2.0, dx - a * 0.55, dy + a / 2.0), 4.0), glyph: Glyph::Left });
    v.push(Hot { control: "DpadRight", shape: Shp::Rect(rect(dx + a * 0.55, dy - a / 2.0, dx + a * 1.55, dy + a / 2.0), 4.0), glyph: Glyph::Right });
    // face buttons
    let (fx, fy, d) = (0.83, 0.27, 0.075);
    let rr = w * 0.032;
    v.push(Hot { control: "Triangle", shape: Shp::Circle(at(fx, fy - d), rr), glyph: Glyph::Triangle });
    v.push(Hot { control: "Cross", shape: Shp::Circle(at(fx, fy + d), rr), glyph: Glyph::Cross });
    v.push(Hot { control: "Square", shape: Shp::Circle(at(fx - d, fy), rr), glyph: Glyph::Square });
    v.push(Hot { control: "Circle", shape: Shp::Circle(at(fx + d, fy), rr), glyph: Glyph::Circle });
    v
}

/// Height of the drawing for a given width.
pub fn height_for(w: f32) -> f32 {
    w * 0.68
}

/// Which silhouette is under the controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// A two-grip pad; `touch` adds the touchpad plate and light bar.
    Pad { touch: bool },
    /// One upright Joy-Con, outlined in its shell colour.
    JoyConLeft(Color32),
    JoyConRight(Color32),
    /// One Joy-Con held sideways.
    Sideways(Color32),
}

fn outline() -> Stroke {
    Stroke::new(1.0, white(EDGE_ALPHA as u8 + 12))
}

pub fn body(out: &mut Vec<Shape>, r: Rect, kind: Body) {
    let w = r.width();
    let at = |x: f32, y: f32| pos2(r.left() + w * x, r.top() + w * y);
    let fill = RAISED;
    let line = outline();
    let joycon = |out: &mut Vec<Shape>, x0: f32, x1: f32, corners: CornerRadius, shell: Color32| {
        let slab = Rect::from_min_max(at(x0, 0.10), at(x1, 0.58));
        out.push(Shape::rect_filled(slab, corners, fill));
        out.push(Shape::rect_stroke(slab, corners, Stroke::new(2.0, shell), StrokeKind::Inside));
    };
    let big = (w * 0.14).min(255.0) as u8;
    let touch = match kind {
        Body::JoyConLeft(c) => return joycon(out, 0.07, 0.55, CornerRadius { nw: big, sw: big, ne: 8, se: 8 }, c),
        Body::JoyConRight(c) => return joycon(out, 0.45, 0.93, CornerRadius { nw: 8, sw: 8, ne: big, se: big }, c),
        Body::Sideways(c) => return joycon(out, 0.07, 0.93, CornerRadius::same(big), c),
        Body::Pad { touch } => touch,
    };
    // centre slab and the two grips
    let slab = Rect::from_min_max(at(0.08, 0.10), at(0.92, 0.56));
    out.push(Shape::rect_filled(slab, radius(R_CARD), fill));
    out.push(Shape::circle_filled(at(0.15, 0.50), w * 0.105, fill));
    out.push(Shape::circle_filled(at(0.85, 0.50), w * 0.105, fill));
    out.push(Shape::convex_polygon(vec![at(0.075, 0.50), at(0.225, 0.50), at(0.19, 0.64), at(0.11, 0.64)], fill, Stroke::NONE));
    out.push(Shape::convex_polygon(vec![at(0.775, 0.50), at(0.925, 0.50), at(0.89, 0.64), at(0.81, 0.64)], fill, Stroke::NONE));
    out.push(Shape::rect_stroke(slab, radius(R_CARD), line, StrokeKind::Inside));
    if touch {
        // touchpad plate and light bar
        let pad = Rect::from_min_max(at(0.33, 0.155), at(0.67, 0.35));
        out.push(Shape::rect_filled(pad, 10.0, CARD));
        out.push(Shape::rect_stroke(pad, 10.0, line, StrokeKind::Inside));
        out.push(Shape::rect_filled(Rect::from_min_max(at(0.40, 0.125), at(0.60, 0.137)), 3.0, OFF));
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

/// The glyph or text on a control.
pub fn paint_face(ui: &Ui, out: &mut Vec<Shape>, h: &Hot, label: &str, ink: Color32) {
    let b = h.shape.bounds();
    draw_glyph(out, b.center(), h.glyph, b.width().min(b.height()) * 0.22, ink);
    if h.glyph_label_needed() {
        let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(TEXT_CAPTION), ink);
        out.push(Shape::galley(b.center() - galley.size() / 2.0, galley, ink));
    }
}

impl Hot {
    /// Shoulders and rail buttons get a small text label.
    pub fn glyph_label_needed(&self) -> bool {
        matches!(self.glyph, Glyph::None) && !matches!(self.control, "L3" | "R3" | "PS" | "TouchUpper" | "TouchLeft" | "TouchRight" | "Mute" | "Share" | "Options" | "Capture")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::CONTROLS;

    #[test]
    fn every_hotspot_is_a_known_control() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, height_for(400.0)));
        for h in hotspots(r) {
            assert!(CONTROLS.iter().any(|c| c.xml == h.control), "{}", h.control);
            assert!(r.contains_rect(h.shape.bounds().shrink(0.5)), "{} inside the drawing", h.control);
        }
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
