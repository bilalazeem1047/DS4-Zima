//! The controller drawing in the profile editor: a hotspot per control. It
//! only reports clicks; the caller decides what they mean.
use crate::pages::pad::{self, Body, Look};
use crate::profile_xml::{Binding, Layer, ProfileDoc};
use eframe::egui::{vec2, Sense, Shape, Stroke, Ui};
use zima_ui::{theme::*, *};

/// Draws the controller and returns the control clicked this frame.
pub fn show(ui: &mut Ui, width: f32, doc: &ProfileDoc, layer: Layer, selected: Option<&str>) -> Option<&'static str> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, pad::height_for(width)), Sense::hover());
    let accent = accent_of(ui);
    let mut shapes = vec![];
    pad::body(&mut shapes, rect, Body::Pad { touch: true, light: None });
    ui.painter().extend(shapes);
    let sel_hot = selected.map(pad::hotspot_of);
    let mut clicked = None;
    for h in &pad::hotspots(rect) {
        let resp = ui.interact(h.shape.bounds(), ui.make_persistent_id(("diagram", h.control)), Sense::click());
        let inside = resp.hover_pos().is_some_and(|p| h.shape.contains(p));
        if resp.clicked() && inside {
            clicked = Some(h.control);
        }
        let mut look = Look::idle();
        if sel_hot == Some(h.control) {
            look = Look { fill: accent.gamma_multiply(0.35), stroke: Stroke::new(2.0, accent), ink: grey(255) };
        } else if inside {
            look.fill = RAISED_HOT;
        }
        let mut shapes = vec![];
        pad::paint_base(&mut shapes, h, look);
        if let (pad::Shp::Circle(c, r), "L3" | "R3") = (h.shape, h.control) {
            shapes.push(Shape::circle_stroke(c, r * 0.55, Stroke::new(1.0, white(EDGE_ALPHA as u8))));
        }
        pad::paint_face(ui, &mut shapes, h, h.control, look.ink, TEXT_CAPTION);
        if bound_in_group(doc, layer, h.control) {
            shapes.push(Shape::circle_filled(h.shape.bounds().right_top() + vec2(-3.0, 3.0), 3.0, accent));
        }
        ui.painter().extend(shapes);
        if inside {
            let b = doc.binding(layer, h.control);
            resp.on_hover_text(format!("{}: {}", crate::controls::control_label(h.control), b.label()));
        }
    }
    clicked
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
