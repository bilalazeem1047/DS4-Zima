//! Output curves: the math the core applies (`StickOutCurve.cs`) and the
//! preview graph, with draggable handles for the custom bezier.
use crate::profile_xml::Curve;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke, Ui};
use zima_ui::{theme::*, *};

/// The custom definition is "x1, y1, x2, y2": the two control points of a cubic
/// bezier running from (0,0) to (1,1).
pub const LINEAR_BEZIER: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

pub fn parse_bezier(s: &str) -> [f64; 4] {
    let v: Vec<f64> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    if v.len() == 4 && v.iter().all(|x| x.is_finite()) {
        [v[0], v[1], v[2], v[3]]
    } else {
        LINEAR_BEZIER
    }
}

pub fn format_bezier(b: [f64; 4]) -> String {
    format!("{:.2}, {:.2}, {:.2}, {:.2}", b[0], b[1], b[2], b[3])
}

fn bez(t: f64, a: f64, b: f64) -> f64 {
    let u = 1.0 - t;
    3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
}

/// y for x on the bezier with control points (x1,y1) (x2,y2).
pub fn bezier_y(x: f64, b: [f64; 4]) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, b[0], b[2]) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, b[1], b[3])
}

/// Output (0..1) for input (0..1).
pub fn eval(curve: Curve, x: f64, custom: [f64; 4]) -> f64 {
    let x = x.clamp(0.0, 1.0);
    match curve {
        Curve::Linear => x,
        Curve::Enhanced => {
            if x <= 0.4 {
                0.8 * x
            } else if x <= 0.75 {
                x - 0.08
            } else {
                x * 1.32 - 0.32
            }
        }
        Curve::Quadratic => x * x,
        Curve::Cubic => x * x * x,
        Curve::EaseoutQuad => -(x * (x - 2.0)),
        Curve::EaseoutCubic => (x - 1.0).powi(3) + 1.0,
        Curve::Custom => bezier_y(x, custom),
    }
}

/// Draws the curve in a square plate. When `custom` is given and the curve is
/// `Custom`, its two control points can be dragged; returns true if they moved.
pub fn graph(ui: &mut Ui, curve: Curve, custom: &mut [f64; 4], size: f32, live: Option<f64>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let inner = rect.shrink(10.0);
    let to = |x: f64, y: f64| pos2(inner.left() + inner.width() * x as f32, inner.bottom() - inner.height() * y as f32);
    let accent = accent_of(ui);
    let p = ui.painter();
    p.rect_filled(rect, radius(R_MENU), RAISED);
    let grid = Stroke::new(1.0, white(EDGE_ALPHA as u8));
    for i in 0..=4 {
        let f = i as f32 / 4.0;
        p.line_segment([pos2(inner.left() + inner.width() * f, inner.top()), pos2(inner.left() + inner.width() * f, inner.bottom())], grid);
        p.line_segment([pos2(inner.left(), inner.top() + inner.height() * f), pos2(inner.right(), inner.top() + inner.height() * f)], grid);
    }
    p.line_segment([to(0.0, 0.0), to(1.0, 1.0)], Stroke::new(1.0, OFF));
    let pts: Vec<_> = (0..=64).map(|i| {
        let x = i as f64 / 64.0;
        to(x, eval(curve, x, *custom))
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0, accent)));
    if let Some(x) = live {
        let y = eval(curve, x, *custom);
        p.circle_filled(to(x, y), 4.0, Color32::WHITE);
    }
    let mut moved = false;
    if curve == Curve::Custom {
        let handles = [(0usize, to(custom[0], custom[1]), to(0.0, 0.0)), (2usize, to(custom[2], custom[3]), to(1.0, 1.0))];
        for (_, hp, anchor) in handles {
            ui.painter().line_segment([anchor, hp], Stroke::new(1.0, text_faint()));
        }
        // pick the nearest handle on press and keep dragging it
        let key = resp.id.with("handle");
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let d0 = pos.distance(handles[0].1);
                let d1 = pos.distance(handles[1].1);
                let pick = if d0 <= d1 { 0usize } else { 2usize };
                ui.data_mut(|d| d.insert_temp(key, pick));
            }
        }
        if resp.dragged() {
            let pick: Option<usize> = ui.data(|d| d.get_temp(key));
            if let (Some(i), Some(pos)) = (pick, resp.interact_pointer_pos()) {
                let x = ((pos.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
                let y = ((inner.bottom() - pos.y) / inner.height()).clamp(0.0, 1.0) as f64;
                let (nx, ny) = ((x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0);
                if custom[i] != nx || custom[i + 1] != ny {
                    custom[i] = nx;
                    custom[i + 1] = ny;
                    moved = true;
                }
            }
        }
        for (_, hp, _) in handles {
            ui.painter().circle_filled(hp, 6.0, grey(GREY_BODY));
            ui.painter().circle_stroke(hp, 6.0, Stroke::new(2.0, accent));
        }
    }
    let _ = Rect::NOTHING;
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_pass_through_the_corners() {
        for c in Curve::ALL {
            assert!((eval(*c, 0.0, LINEAR_BEZIER)).abs() < 1e-6, "{c:?} at 0");
            assert!((eval(*c, 1.0, LINEAR_BEZIER) - 1.0).abs() < 1e-6, "{c:?} at 1");
        }
    }

    #[test]
    fn curves_match_the_core() {
        assert!((eval(Curve::Enhanced, 0.2, LINEAR_BEZIER) - 0.16).abs() < 1e-9);
        assert!((eval(Curve::Enhanced, 0.5, LINEAR_BEZIER) - 0.42).abs() < 1e-9);
        assert!((eval(Curve::Quadratic, 0.5, LINEAR_BEZIER) - 0.25).abs() < 1e-9);
        assert!((eval(Curve::Cubic, 0.5, LINEAR_BEZIER) - 0.125).abs() < 1e-9);
        assert!((eval(Curve::EaseoutQuad, 0.5, LINEAR_BEZIER) - 0.75).abs() < 1e-9);
        assert!((eval(Curve::EaseoutCubic, 0.5, LINEAR_BEZIER) - 0.875).abs() < 1e-9);
    }

    #[test]
    fn linear_bezier_is_the_identity() {
        for i in 0..=10 {
            let x = i as f64 / 10.0;
            assert!((bezier_y(x, LINEAR_BEZIER) - x).abs() < 1e-6);
        }
    }

    #[test]
    fn bezier_strings() {
        assert_eq!(parse_bezier("0.25, 0.1, 0.75, 0.9"), [0.25, 0.1, 0.75, 0.9]);
        assert_eq!(parse_bezier(""), LINEAR_BEZIER);
        assert_eq!(parse_bezier("nonsense"), LINEAR_BEZIER);
        assert_eq!(format_bezier([0.25, 0.1, 0.75, 0.9]), "0.25, 0.10, 0.75, 0.90");
    }
}
