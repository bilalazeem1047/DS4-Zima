//! The live-input strip on an expanded controller card: sticks as circles
//! with a dot, triggers as bars, pressed buttons lit.
use crate::protocol::Input;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Sense, Stroke, Ui};
use zima_ui::{theme::*, *};

const LEFT_BUTTONS: [usize; 9] = [4, 6, 12, 13, 14, 15, 8, 17, 18];
const RIGHT_BUTTONS: [usize; 11] = [0, 1, 2, 3, 5, 7, 9, 10, 11, 16, 19];

pub fn input_strip(ui: &mut Ui, input: Option<&Input>, pair: bool) {
    egui::Frame::new().fill(ROW).corner_radius(radius(R_MENU)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(i) = input else {
            ui.label(caption("Waiting for input. Move a stick or press a button."));
            return;
        };
        let (lt, rt) = if pair { ("Joy-Con L", "Joy-Con R") } else { ("Left", "Right") };
        let (l2, r2) = if pair { ("ZL", "ZR") } else { ("L2", "R2") };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(32.0, 16.0);
            half(ui, i, lt, (i.lx, i.ly), l2, i.l2, &LEFT_BUTTONS, 4, 6);
            half(ui, i, rt, (i.rx, i.ry), r2, i.r2, &RIGHT_BUTTONS, 5, 7);
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn half(ui: &mut Ui, i: &Input, title: &str, stick: (u8, u8), trig_label: &str, trig: u8, buttons: &[usize], _bumper: usize, click: usize) {
    ui.vertical(|ui| {
        ui.set_width(300.0);
        ui.label(caption(title));
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            stick_circle(ui, stick.0, stick.1, i.pressed(click));
            ui.vertical(|ui| {
                trigger_bar(ui, trig_label, trig);
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for &b in buttons {
                        chip(ui, crate::protocol::BUTTON_NAMES[b], i.pressed(b));
                    }
                });
            });
        });
    });
}

fn stick_circle(ui: &mut Ui, x: u8, y: u8, pressed: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
    let c = rect.center();
    let p = ui.painter();
    p.circle_filled(c, 34.0, RAISED);
    p.circle_stroke(c, 34.0, Stroke::new(1.0, if pressed { accent_of(ui) } else { OFF }));
    let dx = (x as f32 - 127.5) / 127.5;
    let dy = (y as f32 - 127.5) / 127.5;
    let r = 34.0 - 10.0;
    let off = vec2(dx, dy);
    let off = if off.length() > 1.0 { off / off.length() } else { off } * r;
    let dot = if pressed { Color32::WHITE } else { accent_of(ui) };
    p.circle_filled(c + off, 8.0, dot);
}

fn trigger_bar(ui: &mut Ui, label: &str, v: u8) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 12.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, FontId::proportional(TEXT_NOTE), text_second());
        let (bar, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(bar, 4.0, OFF);
        let mut fill = bar;
        fill.set_width(bar.width() * v as f32 / 255.0);
        p.rect_filled(fill, 4.0, accent_of(ui));
    });
}

fn chip(ui: &mut Ui, text: &str, on: bool) {
    let font = FontId::proportional(TEXT_NOTE);
    let (bg, fg) = if on { (accent_of(ui), CHROME) } else { (RAISED, text_faint()) };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 12.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
}
