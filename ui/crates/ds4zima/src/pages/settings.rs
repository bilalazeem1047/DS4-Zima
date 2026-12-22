use crate::app::App;
use crate::model::humanize;
use crate::protocol::{Req, FAMILIES};
use eframe::egui::{Align, Color32, DragValue, Layout, RichText, ScrollArea, Ui};
use serde_json::{json, Value};
use zima_ui::{accent, theme::*, *};

const PAIRING: &str = "joyConPairing";

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(RichText::new(label).size(TEXT_LABEL).color(text_body()));
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

impl App {
    pub(crate) fn page_settings(&mut self, ui: &mut Ui) {
        page_title(ui, "Settings");
        ui.add_space(16.0);
        ScrollArea::vertical().id_salt("settings").auto_shrink([false, false]).show(ui, |ui| {
            self.appearance(ui);
            self.window_behaviour(ui);
            if !self.model.support.is_empty() {
                self.controller_types(ui);
            }
            if !self.model.settings.is_empty() {
                self.joycons(ui);
                section_title(ui, "Controller service");
                let keys: Vec<String> = self.model.settings.keys().filter(|k| *k != PAIRING).cloned().collect();
                card(ui, |ui| {
                    for (n, key) in keys.iter().enumerate() {
                        if n > 0 {
                            ui.add_space(8.0);
                        }
                        self.setting_row(ui, key);
                    }
                });
            }
            self.log_section(ui);
            ui.add_space(24.0);
        });
    }

    fn setting_row(&mut self, ui: &mut Ui, key: &str) {
        let Some(value) = self.model.settings.get(key).cloned() else { return };
        let label = humanize(key);
        let mut new: Option<Value> = None;
        let mut commit = false;
        match &value {
            Value::Bool(b) => row(ui, &label, |ui| {
                let mut on = *b;
                if switch(ui, &mut on).changed() {
                    new = Some(json!(on));
                    commit = true;
                }
            }),
            Value::Number(n) => row(ui, &label, |ui| {
                if let Some(i) = n.as_i64() {
                    let mut v = i;
                    let r = ui.add(DragValue::new(&mut v).speed(1.0));
                    if r.changed() {
                        new = Some(json!(v));
                    }
                    commit = r.drag_stopped() || r.lost_focus();
                } else {
                    let mut v = n.as_f64().unwrap_or(0.0);
                    let r = ui.add(DragValue::new(&mut v).speed(0.1));
                    if r.changed() {
                        new = Some(json!(v));
                    }
                    commit = r.drag_stopped() || r.lost_focus();
                }
            }),
            Value::String(s) => row(ui, &label, |ui| {
                let mut t = s.clone();
                let r = text_field(ui, &mut t, "", 280.0);
                if r.changed() {
                    new = Some(json!(t));
                }
                commit = r.lost_focus();
            }),
            _ => row(ui, &label, |ui| {
                ui.label(caption(&value.to_string()));
            }),
        }
        if let Some(v) = new {
            self.model.settings.insert(key.to_owned(), v);
        }
        if commit {
            if let Some(v) = self.model.settings.get(key).cloned() {
                self.send(Req::SettingsSet { key: key.to_owned(), value: v });
            }
        }
    }

    fn controller_types(&mut self, ui: &mut Ui) {
        section_title(ui, "Controller types");
        let mut change = None;
        card(ui, |ui| {
            ui.label(caption("Only types that are on are picked up. Turning one off applies the next time it connects."));
            for (key, label, hint) in FAMILIES {
                let Some(&enabled) = self.model.support.get(key) else { continue };
                ui.add_space(8.0);
                row(ui, label, |ui| {
                    let mut on = enabled;
                    if switch(ui, &mut on).on_hover_text(hint).changed() {
                        change = Some((key, on));
                    }
                });
                ui.add(eframe::egui::Label::new(caption(hint)).wrap());
            }
        });
        if let Some((family, enabled)) = change {
            self.send(Req::DeviceSupportSet { family: family.to_owned(), enabled });
        }
    }

    fn joycons(&mut self, ui: &mut Ui) {
        section_title(ui, "Joy-Cons");
        card(ui, |ui| {
            ui.label(RichText::new("Pairing").size(TEXT_LABEL).color(text_body()));
            ui.add_space(4.0);
            let manual = self.model.settings.get(PAIRING).and_then(Value::as_str) == Some("manual");
            ui.label(caption(if manual {
                "Each Joy-Con stays on its own until you press Link."
            } else {
                "A left and a right Joy-Con join into one controller by themselves."
            }));
            ui.add_space(12.0);
            if let Some(i) = segmented(ui, &["Pair automatically", "Only when I link them"], usize::from(manual), None) {
                self.set_joycon_pairing(if i == 1 { "manual" } else { "auto" });
            }
        });
    }

    pub(crate) fn set_joycon_pairing(&mut self, mode: &str) {
        self.model.settings.insert(PAIRING.to_owned(), json!(mode));
        self.send(Req::SettingsSet { key: PAIRING.to_owned(), value: json!(mode) });
    }

    fn window_behaviour(&mut self, ui: &mut Ui) {
        section_title(ui, "Window");
        card(ui, |ui| {
            row(ui, "Close button minimises to tray", |ui| {
                let mut on = self.shell.close_to_tray;
                if switch(ui, &mut on).changed() {
                    self.shell.set_close_to_tray(&self.data_dir, on);
                }
            });
            ui.add_space(8.0);
            row(ui, "Tray icon", |ui| {
                let colour = usize::from(self.shell.colour_tray_icon);
                if let Some(i) = segmented(ui, &["White", "Colour"], colour, None) {
                    self.set_tray_icon(ui.ctx(), i == 1);
                }
            });
        });
    }

    fn appearance(&mut self, ui: &mut Ui) {
        section_title(ui, "Appearance");
        card(ui, |ui| {
            ui.label(RichText::new("Accent colour").size(TEXT_LABEL).color(text_body()));
            ui.add_space(4.0);
            ui.label(caption("Used for switches, selections and the live input."));
            ui.add_space(12.0);
            let mut pick: Option<Option<Color32>> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if pill_choice(ui, "Match Windows", self.accent_pick.is_none()).clicked() {
                    pick = Some(None);
                }
                for c in accent::PRESETS {
                    if swatch(ui, c, self.accent_pick == Some(c)).clicked() {
                        pick = Some(Some(c));
                    }
                }
            });
            if let Some(p) = pick {
                self.set_accent(ui.ctx(), p);
            }
        });
    }
}
