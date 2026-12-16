use super::input_strip::input_strip;
use crate::app::App;
use crate::model::CardGroup;
use crate::protocol::{Conn, Controller, Req};
use eframe::egui::{Align, Color32, Layout, RichText, ScrollArea, Ui};
use zima_ui::{theme::*, *};

impl App {
    pub(crate) fn page_controllers(&mut self, ui: &mut Ui) {
        page_title(ui, "Controllers");
        ui.add_space(24.0);
        let cards = self.model.cards();
        if cards.is_empty() {
            card(ui, |ui| {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No controllers yet").size(TEXT_TITLE).color(Color32::WHITE));
                    ui.add_space(4.0);
                    ui.label(secondary("Plug one in with a cable, or pair it over Bluetooth in Windows Settings."));
                    ui.label(secondary("It shows up here as soon as Windows sees it."));
                });
                ui.add_space(16.0);
            });
            return;
        }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for group in &cards {
                self.controller_card(ui, group);
                ui.add_space(16.0);
            }
            ui.add_space(8.0);
        });
    }

    fn controller_card(&mut self, ui: &mut Ui, g: &CardGroup) {
        let c = &g.main;
        let expanded = self.expanded.contains(&c.index);
        let profiles = self.model.profiles.clone();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let title = if g.is_pair() && g.other.is_some() { "Joy-Con pair".to_owned() } else { c.name.clone() };
                    ui.label(RichText::new(title).size(TEXT_TITLE).color(Color32::WHITE));
                    let sub = match &g.other {
                        Some(o) => format!("{} + {}", c.name, o.name),
                        None => c.kind.label().to_owned(),
                    };
                    ui.label(caption(&sub));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill_button(ui, "Disconnect").clicked() {
                        self.send(Req::ControllerDisconnect { index: c.index });
                        if let Some(o) = &g.other {
                            self.send(Req::ControllerDisconnect { index: o.index });
                        }
                    }
                    if pill_button(ui, "Identify").clicked() {
                        self.send(Req::ControllerIdentify { index: c.index });
                    }
                    if pill_choice(ui, if expanded { "Hide input" } else { "Live input" }, expanded).clicked() {
                        if expanded {
                            self.expanded.remove(&c.index);
                        } else {
                            self.expanded.insert(c.index);
                        }
                    }
                });
            });
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = eframe::egui::vec2(16.0, 16.0);
                fact(ui, 104.0, "Connection", |ui| {
                    ui.label(RichText::new(conn_short(c.conn)).size(TEXT_LABEL).color(text_body()));
                });
                fact(ui, 176.0, "Battery", |ui| battery_fact(ui, c, g.other.as_ref()));
                fact(ui, 184.0, "Profile", |ui| {
                    if let Some(i) = dropdown(ui, ("profile", c.index), &c.profile, &profiles, 184.0) {
                        let name = profiles[i].clone();
                        self.send(Req::SetProfile { index: c.index, profile: name.clone() });
                        if let Some(m) = self.model.controllers.iter_mut().find(|m| m.index == c.index) {
                            m.profile = name;
                        }
                    }
                });
                fact(ui, 152.0, "Output", |ui| {
                    let text = match c.output_slot {
                        Some(s) => format!("{} (slot {s})", c.output_type.label()),
                        None => "No output".to_owned(),
                    };
                    ui.label(RichText::new(text).size(TEXT_LABEL).color(text_body()));
                });
                fact(ui, 128.0, "Link", |ui| match self.model.links.get(&c.index) {
                    Some(l) => {
                        let bad = l.drops_last_hour > 10 || l.latency_ms > 20.0;
                        let col = if bad { WARN } else { text_body() };
                        ui.label(RichText::new(format!("{:.1} ms", l.latency_ms)).size(TEXT_LABEL).color(col));
                        ui.label(caption(&format!("{} drops/hour", l.drops_last_hour)));
                    }
                    None => {
                        ui.label(RichText::new("-").size(TEXT_LABEL).color(text_faint()));
                    }
                });
            });
            if expanded {
                ui.add_space(16.0);
                input_strip(ui, self.model.inputs.get(&c.index), g.is_pair());
            }
        });
    }
}

fn fact(ui: &mut Ui, width: f32, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(caption(label));
        add(ui);
    });
}

fn conn_short(c: Conn) -> &'static str {
    match c {
        Conn::BT => "Bluetooth",
        Conn::USB => "USB",
        Conn::SONYWA => "Sony adapter",
        Conn::Other => "Unknown",
    }
}

fn battery_fact(ui: &mut Ui, c: &Controller, other: Option<&Controller>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let one = |ui: &mut Ui, tag: Option<&str>, c: &Controller| {
            if let Some(t) = tag {
                ui.label(caption(t));
            }
            battery(ui, c.battery, c.charging);
            ui.label(RichText::new(format!("{}%", c.battery)).size(TEXT_LABEL).color(text_body()));
        };
        match other {
            Some(o) => {
                one(ui, Some("L"), c);
                ui.add_space(4.0);
                one(ui, Some("R"), o);
            }
            None => one(ui, None, c),
        }
    });
    if c.charging || other.is_some_and(|o| o.charging) {
        ui.label(RichText::new("Charging").size(TEXT_NOTE).color(accent_of(ui)));
    }
}
