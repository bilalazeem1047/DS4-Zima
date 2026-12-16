use crate::app::{App, UiMsg};
use crate::model::short_time;
use crate::protocol::Level;
use eframe::egui::{self, vec2, Align2, FontId, Frame, Margin, Sense, Ui};
use eframe::egui::{Align, Layout, ScrollArea};
use zima_ui::{theme::*, *};

const ROW_H: f32 = 20.0;

impl App {
    pub(crate) fn page_log(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            page_title(ui, "Log");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_button(ui, "Export").clicked() {
                    let (tx, ctx) = (self.ui_tx.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Log", &["log", "txt"]).set_file_name("ds4zima.log").save_file() {
                            let _ = tx.send(UiMsg::LogExportPicked(p));
                            ctx.request_repaint();
                        }
                    });
                }
                if pill_button(ui, "Copy all").clicked() {
                    self.refresh_log_cache();
                    let text: String = self.log_cache.2.iter().map(|&i| {
                        let l = &self.model.log[i];
                        format!("{} {:?} {}\n", l.time, l.level, l.msg)
                    }).collect();
                    ui.ctx().copy_text(text);
                    self.say(ui.ctx(), "Log copied", false);
                }
                text_field(ui, &mut self.log_filter, "Filter", 240.0);
            });
        });
        ui.add_space(16.0);
        self.refresh_log_cache();
        let rows = self.log_cache.2.len();
        let bottom = 24.0;
        Frame::new().fill(CARD).corner_radius(radius(R_CARD)).stroke(edge()).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height((ui.available_height() - bottom).max(120.0));
            if rows == 0 {
                ui.label(caption(if self.model.log.is_empty() { "Nothing logged yet." } else { "No lines match the filter." }));
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show_rows(ui, ROW_H, rows, |ui, range| {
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
