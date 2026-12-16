//! Small controls the editor sections are built from. Colours and sizes come
//! from `zima_ui::theme`; nothing here invents a number of its own beyond
//! sizes of widget parts.
use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui};
use zima_ui::{theme::*, *};

pub const LABEL_W: f32 = 190.0;

/// A settings row: label (and an optional help line) on the left, the control on the right.
pub fn field_row(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.allocate_ui_with_layout(vec2(LABEL_W, 32.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(LABEL_W, 32.0));
            let r = ui.label(RichText::new(label).size(TEXT_BODY).color(text_body()));
            if !help.is_empty() {
                r.on_hover_text(help);
            }
        });
        add(ui);
    });
}

/// A track with an accent fill and a round knob. Returns true when the value changed.
pub fn slider(ui: &mut Ui, v: &mut f64, min: f64, max: f64, step: f64, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let pad = 9.0;
    let track = Rect::from_min_max(egui::pos2(rect.left() + pad, rect.center().y - 2.0), egui::pos2(rect.right() - pad, rect.center().y + 2.0));
    let mut changed = false;
    if resp.is_pointer_button_down_on() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
            let mut nv = min + t * (max - min);
            if step > 0.0 {
                nv = (nv / step).round() * step;
            }
            nv = nv.clamp(min, max);
            if (nv - *v).abs() > f64::EPSILON {
                *v = nv;
                changed = true;
            }
        }
    }
    let t = if max > min { ((*v - min) / (max - min)).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let x = track.left() + track.width() * t;
    let accent = accent_of(ui);
    let p = ui.painter();
    p.rect_filled(track, 2.0, OFF);
    p.rect_filled(Rect::from_min_max(track.min, egui::pos2(x, track.max.y)), 2.0, accent);
    let hot = resp.hovered() || resp.dragged();
    p.circle_filled(egui::pos2(x, rect.center().y), if hot { 8.0 } else { 7.0 }, if hot { Color32::WHITE } else { grey(GREY_BODY) });
    if resp.has_focus() {
        p.circle_stroke(egui::pos2(x, rect.center().y), 11.0, Stroke::new(1.0, accent));
    }
    changed
}

/// Label + slider + value text. `fmt` shows the value.
#[allow(clippy::too_many_arguments)]
pub fn slider_row(ui: &mut Ui, label: &str, help: &str, v: &mut f64, min: f64, max: f64, step: f64, fmt: impl Fn(f64) -> String) -> bool {
    let mut changed = false;
    field_row(ui, label, help, |ui| {
        let w = (ui.available_width() - 76.0 - 12.0).clamp(120.0, 360.0);
        changed = slider(ui, v, min, max, step, w);
        ui.allocate_ui_with_layout(vec2(64.0, 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(64.0, 32.0));
            ui.label(RichText::new(fmt(*v)).size(TEXT_BODY).color(text_second()));
        });
    });
    changed
}

/// An integer slider row.
#[allow(clippy::too_many_arguments)]
pub fn int_row(ui: &mut Ui, label: &str, help: &str, v: &mut i32, min: i32, max: i32, step: i32, fmt: impl Fn(i32) -> String) -> bool {
    let mut f = *v as f64;
    let c = slider_row(ui, label, help, &mut f, min as f64, max as f64, step.max(1) as f64, |x| fmt(x.round() as i32));
    if c {
        *v = f.round() as i32;
    }
    c
}

/// A switch row.
pub fn switch_row(ui: &mut Ui, label: &str, help: &str, on: &mut bool) -> bool {
    let mut changed = false;
    field_row(ui, label, help, |ui| {
        changed = switch(ui, on).changed();
    });
    changed
}

/// A drop-down row over `options`; `current` is an index into them.
pub fn choice_row(ui: &mut Ui, id: &str, label: &str, help: &str, current: usize, options: &[String], width: f32) -> Option<usize> {
    let mut picked = None;
    field_row(ui, label, help, |ui| {
        picked = dropdown(ui, id, options.get(current).map_or("", String::as_str), options, width);
    });
    picked
}

/// A section card with a title; `add` fills it.
pub fn section_card(ui: &mut Ui, title: &str, note: &str, add: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        ui.label(RichText::new(title).size(TEXT_SUBTITLE).color(grey(255)));
        if !note.is_empty() {
            ui.add_space(2.0);
            ui.label(caption(note));
        }
        ui.add_space(8.0);
        add(ui);
    });
    ui.add_space(12.0);
}

/// A rail row: label, accent bar and lift when selected.
pub fn rail_item(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let fill = match (selected, resp.hovered()) {
        (true, true) => RAISED_HOT,
        (true, false) => RAISED,
        (false, true) => RAISED,
        (false, false) => Color32::TRANSPARENT,
    };
    let p = ui.painter();
    p.rect_filled(rect, radius(R_CONTROL), fill);
    if selected {
        p.rect_filled(Rect::from_center_size(egui::pos2(rect.left() + 2.0, rect.center().y), vec2(4.0, 16.0)), 2.0, accent_of(ui));
    }
    let fg = if selected { grey(255) } else { text_body() };
    p.text(egui::pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(TEXT_LABEL), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A wrapped row of choice pills; returns the index clicked.
pub fn pill_choices(ui: &mut Ui, items: &[String], selected: Option<usize>) -> Option<usize> {
    let mut hit = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (i, t) in items.iter().enumerate() {
            if pill_choice(ui, t, selected == Some(i)).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

pub fn to_color(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// A colour editor: preview, hex, three channel sliders and the accent presets.
pub fn color_editor(ui: &mut Ui, c: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
        ui.painter().rect_filled(r, radius(R_MENU), to_color(*c));
        ui.painter().rect_stroke(r, radius(R_MENU), edge(), egui::StrokeKind::Inside);
        ui.vertical(|ui| {
            ui.label(RichText::new(hex(*c)).size(TEXT_LABEL).color(text_body()).monospace());
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for p in zima_ui::accent::PRESETS {
                    let pc = [p.r(), p.g(), p.b()];
                    if swatch(ui, p, pc == *c).clicked() {
                        *c = pc;
                        changed = true;
                    }
                }
            });
        });
    });
    for (i, name) in ["Red", "Green", "Blue"].iter().enumerate() {
        let mut v = c[i] as f64;
        if slider_row(ui, name, "", &mut v, 0.0, 255.0, 1.0, |x| format!("{}", x as i32)) {
            c[i] = v as u8;
            changed = true;
        }
    }
    changed
}

pub fn percent(v: f64) -> String {
    format!("{}%", v.round() as i32)
}
