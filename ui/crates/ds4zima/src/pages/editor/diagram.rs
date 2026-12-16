//! The controller drawing: a DS4 from painter primitives, with a hotspot per
//! control. It only reports clicks; the caller decides what they mean.
use crate::profile_xml::{Binding, Layer, ProfileDoc};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use zima_ui::{theme::*, *};

#[derive(Clone, Copy)]
enum Glyph {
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
enum Shp {
    Circle(Pos2, f32),
    Rect(Rect, f32),
}

impl Shp {
    fn bounds(self) -> Rect {
        match self {
            Shp::Circle(c, r) => Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)),
            Shp::Rect(r, _) => r,
        }
    }
    fn contains(self, p: Pos2) -> bool {
        match self {
            Shp::Circle(c, r) => c.distance(p) <= r,
            Shp::Rect(r, _) => r.contains(p),
        }
    }
}

struct Hot {
    control: &'static str,
    shape: Shp,
    glyph: Glyph,
}

/// The stick-ish and touchpad-ish controls a hotspot stands for.
fn hotspot_of(control: &str) -> &str {
    match control {
        "LXNeg" | "LXPos" | "LYNeg" | "LYPos" | "LSOuter" => "L3",
        "RXNeg" | "RXPos" | "RYNeg" | "RYPos" | "RSOuter" => "R3",
        other => other,
    }
}

fn hotspots(r: Rect) -> Vec<Hot> {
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

fn body(ui: &Ui, r: Rect) {
    let w = r.width();
    let at = |x: f32, y: f32| pos2(r.left() + w * x, r.top() + w * y);
    let p = ui.painter();
    let fill = RAISED;
    let line = Stroke::new(1.0, white(EDGE_ALPHA as u8 + 12));
    // centre slab and the two grips
    let slab = Rect::from_min_max(at(0.08, 0.10), at(0.92, 0.56));
    p.rect_filled(slab, radius(R_CARD), fill);
    p.circle_filled(at(0.15, 0.50), w * 0.105, fill);
    p.circle_filled(at(0.85, 0.50), w * 0.105, fill);
    p.add(Shape::convex_polygon(
        vec![at(0.075, 0.50), at(0.225, 0.50), at(0.19, 0.64), at(0.11, 0.64)],
        fill,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![at(0.775, 0.50), at(0.925, 0.50), at(0.89, 0.64), at(0.81, 0.64)],
        fill,
        Stroke::NONE,
    ));
    p.rect_stroke(slab, radius(R_CARD), line, StrokeKind::Inside);
    // touchpad plate and light bar
    let pad = Rect::from_min_max(at(0.33, 0.155), at(0.67, 0.35));
    p.rect_filled(pad, 10.0, CARD);
    p.rect_stroke(pad, 10.0, line, StrokeKind::Inside);
    p.rect_filled(Rect::from_min_max(at(0.40, 0.125), at(0.60, 0.137)), 3.0, OFF);
}

fn draw_glyph(ui: &Ui, c: Pos2, g: Glyph, size: f32, col: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.5, col);
    let k = size;
    match g {
        Glyph::None => {}
        Glyph::Up => {
            p.add(Shape::line(vec![c + vec2(-k, k * 0.5), c + vec2(0.0, -k * 0.5), c + vec2(k, k * 0.5)], s));
        }
        Glyph::Down => {
            p.add(Shape::line(vec![c + vec2(-k, -k * 0.5), c + vec2(0.0, k * 0.5), c + vec2(k, -k * 0.5)], s));
        }
        Glyph::Left => {
            p.add(Shape::line(vec![c + vec2(k * 0.5, -k), c + vec2(-k * 0.5, 0.0), c + vec2(k * 0.5, k)], s));
        }
        Glyph::Right => {
            p.add(Shape::line(vec![c + vec2(-k * 0.5, -k), c + vec2(k * 0.5, 0.0), c + vec2(-k * 0.5, k)], s));
        }
        Glyph::Triangle => {
            p.add(Shape::closed_line(vec![c + vec2(0.0, -k), c + vec2(k * 0.95, k * 0.7), c + vec2(-k * 0.95, k * 0.7)], s));
        }
        Glyph::Circle => {
            p.circle_stroke(c, k * 0.9, s);
        }
        Glyph::Cross => {
            p.line_segment([c + vec2(-k * 0.8, -k * 0.8), c + vec2(k * 0.8, k * 0.8)], s);
            p.line_segment([c + vec2(-k * 0.8, k * 0.8), c + vec2(k * 0.8, -k * 0.8)], s);
        }
        Glyph::Square => {
            p.rect_stroke(Rect::from_center_size(c, vec2(k * 1.7, k * 1.7)), 1.0, s, StrokeKind::Middle);
        }
    }
}

/// Draws the controller and returns the control clicked this frame.
pub fn show(ui: &mut Ui, width: f32, doc: &ProfileDoc, layer: Layer, selected: Option<&str>) -> Option<&'static str> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height_for(width)), Sense::hover());
    let accent = accent_of(ui);
    body(ui, rect);
    let sel_hot = selected.map(hotspot_of);
    let mut clicked = None;
    let spots = hotspots(rect);
    for h in &spots {
        let resp = ui.interact(h.shape.bounds(), ui.make_persistent_id(("diagram", h.control)), Sense::click());
        let inside = resp.hover_pos().is_some_and(|p| h.shape.contains(p));
        if resp.clicked() && inside {
            clicked = Some(h.control);
        }
        let is_sel = sel_hot == Some(h.control);
        let bound = bound_in_group(doc, layer, h.control);
        let fill = if is_sel {
            accent.gamma_multiply(0.35)
        } else if inside {
            RAISED_HOT
        } else {
            OFF
        };
        let stroke = if is_sel { Stroke::new(2.0, accent) } else { Stroke::new(1.0, white(EDGE_ALPHA as u8 + 12)) };
        match h.shape {
            Shp::Circle(c, r) => {
                ui.painter().circle_filled(c, r, fill);
                ui.painter().circle_stroke(c, r, stroke);
                if matches!(h.control, "L3" | "R3") {
                    ui.painter().circle_stroke(c, r * 0.55, Stroke::new(1.0, white(EDGE_ALPHA as u8)));
                }
            }
            Shp::Rect(r, rd) => {
                ui.painter().rect_filled(r, rd, fill);
                ui.painter().rect_stroke(r, rd, stroke, StrokeKind::Inside);
            }
        }
        let gcol = if is_sel { grey(255) } else { text_second() };
        draw_glyph(ui, h.shape.bounds().center(), h.glyph, h.shape.bounds().width().min(h.shape.bounds().height()) * 0.22, gcol);
        if h.glyph_label_needed() {
            ui.painter().text(h.shape.bounds().center(), egui::Align2::CENTER_CENTER, short(h.control), egui::FontId::proportional(TEXT_CAPTION), gcol);
        }
        if bound {
            let b = h.shape.bounds();
            ui.painter().circle_filled(b.right_top() + vec2(-3.0, 3.0), 3.0, accent);
        }
        if inside {
            let b = doc.binding(layer, h.control);
            let tip = format!("{}: {}", crate::controls::control_label(h.control), b.label());
            resp.on_hover_text(tip);
        }
    }
    clicked
}

impl Hot {
    /// Shoulders, touchpad and system buttons get a small text label.
    fn glyph_label_needed(&self) -> bool {
        matches!(self.glyph, Glyph::None) && !matches!(self.control, "L3" | "R3" | "PS" | "TouchUpper" | "TouchLeft" | "TouchRight" | "Mute" | "Share" | "Options")
    }
}

fn short(control: &str) -> &str {
    control
}

/// A hotspot counts as bound when any control it stands for has a mapping.
fn bound_in_group(doc: &ProfileDoc, layer: Layer, hot: &str) -> bool {
    let group: &[&str] = match hot {
        "L3" => &["L3", "LXNeg", "LXPos", "LYNeg", "LYPos", "LSOuter"],
        "R3" => &["R3", "RXNeg", "RXPos", "RYNeg", "RYPos", "RSOuter"],
        "TouchUpper" => &["TouchUpper", "SwipeUp", "SwipeDown", "SwipeLeft", "SwipeRight", "TouchMulti"],
        _ => &[],
    };
    if group.is_empty() {
        doc.binding(layer, hot) != Binding::Default
    } else {
        group.iter().any(|c| doc.binding(layer, c) != Binding::Default)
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
