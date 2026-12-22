//! Joy-Con drawings: the L+R illustration, the chain icons, the hold
//! glyphs. Everything is painted with shapes, no images or icon fonts.
use crate::protocol::{Controller, Side};
use eframe::egui::{epaint::CornerRadius, pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use zima_ui::{theme::*, *};

/// The shell colour of a Joy-Con: its own colour when the core knows it, else the side's neon.
pub fn shell_colour(c: &Controller, side: Side) -> Color32 {
    c.color.as_deref().and_then(parse_hex).unwrap_or(match side {
        Side::L => NEON_BLUE,
        Side::R => NEON_RED,
    })
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// One Joy-Con in `rect`: upright (tall) or sideways (wide). `fade` 0..1 dims it.
pub fn paint_joycon(p: &Painter, rect: Rect, side: Side, shell: Color32, sideways: bool, fade: f32) {
    let shell = shell.gamma_multiply(fade);
    let ink = |a: u8| Color32::from_black_alpha(a).gamma_multiply(fade);
    let small = 3u8;
    let r = (rect.width().min(rect.height()) / 2.0).round() as u8;
    let round = if sideways {
        CornerRadius::same(r)
    } else if side == Side::L {
        CornerRadius { nw: r, sw: r, ne: small, se: small }
    } else {
        CornerRadius { nw: small, sw: small, ne: r, se: r }
    };
    p.rect_filled(rect, round, shell);
    // u runs along the long side, v across it
    let at = |u: f32, v: f32| if sideways { pos2(rect.left() + u * rect.width(), rect.top() + v * rect.height()) } else { pos2(rect.left() + v * rect.width(), rect.top() + u * rect.height()) };
    let short = rect.width().min(rect.height());
    let (stick_u, pad_u) = if side == Side::L { (0.3, 0.68) } else { (0.7, 0.32) };
    // stick
    p.circle_filled(at(stick_u, 0.5), short * 0.2, ink(150));
    p.circle_stroke(at(stick_u, 0.5), short * 0.2, Stroke::new(1.0, white((60.0 * fade) as u8)));
    // four face buttons (or the d-pad)
    let d = short * 0.17;
    let dot = white((170.0 * fade) as u8);
    for (du, dv) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        let c = at(pad_u, 0.5) + if sideways { vec2(du, dv) * d } else { vec2(dv, du) * d };
        p.circle_filled(c, 1.4, dot);
    }
}

/// A linked pair: left and right halves joined by an accent bar.
pub fn paint_pair(p: &Painter, rect: Rect, l: Color32, r: Color32, accent: Color32, fade: f32) {
    let gap = 8.0;
    let w = (rect.width() - gap) / 2.0;
    let lr = Rect::from_min_size(rect.min, vec2(w, rect.height()));
    let rr = Rect::from_min_size(pos2(rect.right() - w, rect.top()), vec2(w, rect.height()));
    paint_joycon(p, lr, Side::L, l, false, fade);
    paint_joycon(p, rr, Side::R, r, false, fade);
    let bar = Rect::from_center_size(rect.center(), vec2(gap + 6.0, 4.0));
    p.rect_filled(bar, 2.0, accent.gamma_multiply(fade));
}

/// What a card's picture shows.
pub enum Art<'a> {
    Single { c: &'a Controller, side: Side, sideways: bool },
    Pair { l: &'a Controller, r: &'a Controller },
}

/// Draws the picture in a fixed slot, so cards line up whatever is in it.
pub fn joycon_art(ui: &mut Ui, art: Art<'_>, fade: f32) {
    let a = accent_of(ui);
    let size = match &art {
        Art::Single { sideways: true, .. } => vec2(44.0, 28.0),
        Art::Single { .. } => vec2(26.0, 44.0),
        Art::Pair { .. } => vec2(64.0, 44.0),
    };
    let (slot, _) = ui.allocate_exact_size(vec2(64.0, 44.0), Sense::hover());
    let rect = Rect::from_center_size(slot.center(), size);
    match art {
        Art::Single { c, side, sideways } => paint_joycon(ui.painter(), rect, side, shell_colour(c, side), sideways, fade),
        Art::Pair { l, r } => paint_pair(ui.painter(), rect, shell_colour(l, Side::L), shell_colour(r, Side::R), a, fade),
    }
}

/// The face buttons of a sideways Joy-Con as games see them: triangle on top,
/// circle right, cross bottom, square left.
pub fn face_diagram(ui: &mut Ui) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let s = Stroke::new(1.5, text_body());
    let r = 3.5;
    p.circle_filled(c, 2.0, text_faint());
    let top = c + vec2(0.0, -15.0);
    p.add(Shape::closed_line(vec![top + vec2(0.0, -r - 0.5), top + vec2(r + 0.5, r - 0.5), top + vec2(-r - 0.5, r - 0.5)], s));
    p.circle_stroke(c + vec2(15.0, 0.0), r, s);
    let bottom = c + vec2(0.0, 15.0);
    p.line_segment([bottom + vec2(-r, -r), bottom + vec2(r, r)], s);
    p.line_segment([bottom + vec2(-r, r), bottom + vec2(r, -r)], s);
    p.rect_stroke(Rect::from_center_size(c + vec2(-15.0, 0.0), vec2(2.0 * r, 2.0 * r)), 0.0, s, StrokeKind::Middle);
    resp.on_hover_text("Triangle on top, circle right, cross bottom, square left. The stick turns with it.")
}

fn capsule(c: Pos2, axis: Vec2, half: f32, r: f32) -> Vec<Pos2> {
    let base = axis.angle();
    let mut pts = vec![];
    for (end, from) in [(1.0, -std::f32::consts::FRAC_PI_2), (-1.0, std::f32::consts::FRAC_PI_2)] {
        let centre = c + axis * half * end;
        for i in 0..=8 {
            let a = base + from + std::f32::consts::PI * i as f32 / 8.0;
            pts.push(centre + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// Two chain links; pulled apart with two sparks when `broken`.
pub fn paint_chain(p: &Painter, c: Pos2, broken: bool, colour: Color32) {
    let s = Stroke::new(1.5, colour);
    let axis = vec2(1.0, -1.0).normalized();
    let off = if broken { 5.6 } else { 3.4 };
    for sign in [-1.0, 1.0] {
        p.add(Shape::closed_line(capsule(c + axis * off * sign, axis, 2.2, 2.8), s));
    }
    if broken {
        let perp = vec2(1.0, 1.0).normalized();
        for sign in [-1.0, 1.0] {
            p.line_segment([c + perp * 3.5 * sign, c + perp * 6.0 * sign], s);
        }
    } else {
        p.line_segment([c - axis * 2.0, c + axis * 2.0], s);
    }
}

/// Tiny glyph for the hold toggle: an upright or a sideways Joy-Con.
pub fn paint_hold_glyph(p: &Painter, c: Pos2, colour: Color32, sideways: bool) {
    let s = Stroke::new(1.5, colour);
    let size = if sideways { vec2(14.0, 8.0) } else { vec2(8.0, 14.0) };
    p.rect_stroke(Rect::from_center_size(c, size), 3.0, s, StrokeKind::Middle);
    let dot = if sideways { c + vec2(-3.0, 0.0) } else { c + vec2(0.0, -3.0) };
    p.circle_filled(dot, 1.3, colour);
}

/// A small side glyph for lists: a mini Joy-Con in its shell colour.
pub fn paint_side_chip(p: &Painter, c: Pos2, side: Side, shell: Color32) {
    paint_joycon(p, Rect::from_center_size(c, vec2(12.0, 20.0)), side, shell, false, 1.0);
}

/// Letter for a side, for text.
pub fn side_letter(side: Side) -> &'static str {
    match side {
        Side::L => "L",
        Side::R => "R",
    }
}
