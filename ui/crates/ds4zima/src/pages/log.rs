use crate::app::{App, UiMsg};
use crate::model::short_time;
use crate::protocol::Level;
use eframe::egui::{self, vec2, Align, Align2, Color32, FontId, Frame, Margin, ScrollArea, Sense, Stroke, Ui};
use zima_ui::{theme::*, *};

const ROW_H: f32 = 20.0;

const BOX_H: f32 = 360.0;

impl App {
    /// The log, folded away at the bottom of Settings.
    pub(crate) fn log_section(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        if resp.clicked() {
            self.log_open = !self.log_open;
        }
        let colour = if resp.hovered() { Color32::WHITE } else { text_second() };
        let p = ui.painter();
        let galley = p.layout_no_wrap("Log".to_owned(), FontId::proportional(TEXT_SUBTITLE), colour);
        let x = rect.left() + galley.size().x + 16.0;
        p.galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, colour);
        let c = egui::pos2(x, rect.center().y);
        let chevron = if self.log_open { vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)] } else { vec![c + vec2(-2.0, -4.0), c + vec2(2.0, 0.0), c + vec2(-2.0, 4.0)] };
        p.add(egui::Shape::line(chevron, Stroke::new(1.5, colour)));
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, self.log_open, "Log"));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if !self.log_open {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            text_field(ui, &mut self.log_filter, "Filter", 240.0);
            if pill_button(ui, "Copy all").clicked() {
                self.refresh_log_cache();
                let text: String = self.log_cache.2.iter().map(|&i| {
                    let l = &self.model.log[i];
                    format!("{} {:?} {}\n", l.time, l.level, l.msg)
                }).collect();
                ui.ctx().copy_text(text);
                self.say(ui.ctx(), "Log copied", false);
            }
            if pill_button(ui, "Export").clicked() {
                let (tx, ctx) = (self.ui_tx.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Log", &["log", "txt"]).set_file_name("ds4zima.log").save_file() {
                        let _ = tx.send(UiMsg::LogExportPicked(p));
                        ctx.request_repaint();
                    }
                });
            }
        });
        ui.add_space(8.0);
        self.refresh_log_cache();
        let rows = self.log_cache.2.len();
        let frame = Frame::new().fill(CARD).corner_radius(radius(R_CARD)).stroke(edge()).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(BOX_H);
            if rows == 0 {
                ui.label(caption(if self.model.log.is_empty() { "Nothing logged yet." } else { "No lines match the filter." }));
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt("log").auto_shrink([false, false]).max_height(BOX_H).stick_to_bottom(true).show_rows(ui, ROW_H, rows, |ui, range| {
                for r in range {
                    let l = &self.model.log[self.log_cache.2[r]];
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                    let (col, tag) = match l.level {
                        Level::Warn => (WARN, "WARN"),
                        Level::Error => (DANGER_TEXT, "ERROR"),
                        _ => (text_body(), "INFO"),
                    };
                    let p = ui.painter();
                    let y = rect.center().y;
                    p.text(egui::pos2(rect.left(), y), Align2::LEFT_CENTER, short_time(&l.time), FontId::monospace(TEXT_NOTE), text_faint());
                    p.text(egui::pos2(rect.left() + 72.0, y), Align2::LEFT_CENTER, tag, FontId::monospace(TEXT_NOTE), col);
                    p.with_clip_rect(rect).text(egui::pos2(rect.left() + 128.0, y), Align2::LEFT_CENTER, &l.msg, FontId::proportional(TEXT_BODY), col);
                }
            });
        });
        if self.log_reveal > 0 {
            self.log_reveal -= 1;
            frame.response.scroll_to_me(Some(Align::BOTTOM));
            ui.ctx().request_repaint();
        }
    }

    /// Recomputes which log lines match the filter, only when it changed.
    pub(crate) fn refresh_log_cache(&mut self) {
        let key = (self.model.log_rev, self.log_filter.clone());
        if self.log_cache.0 == key.0 && self.log_cache.1 == key.1 {
            return;
        }
        let f = self.log_filter.trim().to_lowercase();
        let idx = self.model.log.iter().enumerate().filter(|(_, l)| f.is_empty() || l.msg.to_lowercase().contains(&f)).map(|(i, _)| i).collect();
        self.log_cache = (key.0, key.1, idx);
    }
}
