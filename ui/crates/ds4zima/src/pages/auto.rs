//! Auto profiles: rules that switch profiles while a program is in front. The
//! core keeps the rules (its `Auto Profiles.xml`) and does the watching.
use crate::app::{App, Pending, UiMsg};
use crate::protocol::{AutoRule, Req, AUTO_SLOTS};
use eframe::egui::{self, vec2, Align, Color32, Frame, Layout, Margin, RichText, ScrollArea, Sense, Ui};
use zima_ui::{theme::*, *};

const REVERT: &str = "autoProfileRevertDefaultProfile";
const KEEP: &str = "Keep current";
const DEVICES: [(&str, &str); 6] = [
    ("Any", "Any controller"),
    ("DualSense", "DualSense"),
    ("DS4", "DualShock 4"),
    ("DS3", "DualShock 3"),
    ("SwitchPro", "Switch Pro"),
    ("JoyCons", "Joy-Cons"),
];

#[derive(Default)]
pub struct AutoState {
    /// `None` until the core has answered.
    pub rules: Option<Vec<AutoRule>>,
    /// Asked for on this visit to the page.
    pub requested: bool,
    /// Why the list could not be read.
    pub error: Option<String>,
    /// The rule being added (`None` place) or changed.
    pub edit: Option<(Option<usize>, AutoRule)>,
    /// A rule whose Remove was pressed once.
    removing: Option<usize>,
}

/// The program's file name, for the row's heading.
fn title_of(r: &AutoRule) -> String {
    let p = r.path.trim_start_matches(['^', '*']).trim_end_matches('$');
    let name = p.rsplit(['\\', '/']).find(|s| !s.is_empty()).unwrap_or("");
    if name.is_empty() {
        format!("Window \u{201c}{}\u{201d}", r.title)
    } else {
        name.to_owned()
    }
}

/// What a rule does, in words.
fn summary(r: &AutoRule) -> String {
    let mut parts: Vec<String> = if r.apply_to_all {
        r.profiles.first().filter(|p| !p.is_empty()).map(|p| format!("All controllers: {p}")).into_iter().collect()
    } else {
        r.profiles.iter().enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, p)| format!("Controller {}: {p}", i + 1)).collect()
    };
    if r.turn_off {
        parts.push("Controller support off".to_owned());
    }
    if r.device != "Any" {
        let device = DEVICES.iter().find(|d| d.0 == r.device).map_or(r.device.as_str(), |d| d.1);
        parts.push(format!("{device} only"));
    }
    parts.join("  \u{00b7}  ")
}

/// Why a rule can't be saved yet.
fn problem(r: &AutoRule) -> Option<&'static str> {
    if r.path.trim().is_empty() && r.title.trim().is_empty() {
        Some("Choose a program, or type a window title.")
    } else if !r.turn_off && r.profiles.iter().all(String::is_empty) {
        Some("Pick a profile for at least one controller.")
    } else {
        None
    }
}

impl App {
    /// Asks for the rules once per visit to the page.
    pub(crate) fn sync_auto(&mut self) {
        if self.page != crate::app::Page::Auto || !self.model.is_connected() {
            self.auto.requested = false;
            self.auto.edit = None;
            self.auto.removing = None;
        } else if !self.auto.requested {
            self.auto.requested = true;
            self.auto.error = None;
            let id = self.send(Req::AutoProfileGet);
            self.pending.insert(id, Pending::Auto);
        }
    }

    /// Shows the new list at once and stores it in the core.
    fn set_rules(&mut self, rules: Vec<AutoRule>) {
        self.auto.rules = Some(rules.clone());
        self.auto.removing = None;
        let id = self.send(Req::AutoProfileSet { rules });
        self.pending.insert(id, Pending::Auto);
    }

    pub(crate) fn page_auto(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            page_title(ui, "Auto profiles");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.auto.rules.is_some() && accent_button(ui, "Add program").clicked() {
                    self.auto.edit = Some((None, AutoRule::new()));
                }
            });
        });
        ui.add_space(8.0);
        ui.label(secondary("Switch profiles by themselves while a game or app is in front."));
        ui.add_space(24.0);
        if let Some(e) = self.auto.error.clone() {
            card(ui, |ui| {
                ui.label(RichText::new("Auto profiles could not be read").size(TEXT_TITLE).color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(secondary(&e));
            });
            return;
        }
        let Some(rules) = self.auto.rules.clone() else {
            ui.add(egui::Spinner::new().color(accent_of(ui)));
            return;
        };
        ScrollArea::vertical().id_salt("auto").auto_shrink([false, false]).show(ui, |ui| {
            self.revert_row(ui);
            if rules.is_empty() {
                card(ui, |ui| {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                        paint_icon(ui.painter(), r.center(), Icon::Auto, text_second());
                        ui.add_space(8.0);
                        ui.label(RichText::new("No programs yet").size(TEXT_TITLE).color(Color32::WHITE));
                        ui.add_space(4.0);
                        ui.label(secondary("Add a game and choose the profile each controller uses while you play it."));
                    });
                    ui.add_space(24.0);
                });
                return;
            }
            let mut next: Option<Vec<AutoRule>> = None;
            for (i, r) in rules.iter().enumerate() {
                Frame::new().fill(ROW).corner_radius(radius(R_MENU)).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let mut on = r.enabled;
                        if switch(ui, &mut on).on_hover_text(if r.enabled { "On" } else { "Off" }).changed() {
                            let mut all = rules.clone();
                            all[i].enabled = on;
                            next = Some(all);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let sure = self.auto.removing == Some(i);
                            if pill_button_tinted(ui, if sure { "Confirm remove" } else { "Remove" }, DANGER_TEXT).clicked() {
                                if sure {
                                    let mut all = rules.clone();
                                    all.remove(i);
                                    next = Some(all);
                                } else {
                                    self.auto.removing = Some(i);
                                }
                            }
                            if pill_button(ui, "Edit").clicked() {
                                self.auto.edit = Some((Some(i), r.clone()));
                            }
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let colour = if r.enabled { Color32::WHITE } else { text_faint() };
                                ui.add(egui::Label::new(RichText::new(title_of(r)).size(TEXT_LABEL).color(colour)).truncate());
                                if !r.path.is_empty() {
                                    let extra = if r.title.is_empty() { String::new() } else { format!("  (window \u{201c}{}\u{201d})", r.title) };
                                    ui.add(egui::Label::new(caption(&format!("{}{extra}", r.path))).truncate());
                                }
                                ui.add(egui::Label::new(secondary(&summary(r))).truncate());
                            });
                        });
                    });
                });
            }
            if let Some(all) = next {
                self.set_rules(all);
            }
        });
    }

    fn revert_row(&mut self, ui: &mut Ui) {
        let Some(mut on) = self.model.settings.get(REVERT).and_then(serde_json::Value::as_bool) else { return };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Go back to the usual profile after leaving the program").size(TEXT_LABEL).color(text_body()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if switch(ui, &mut on).changed() {
                        self.model.settings.insert(REVERT.to_owned(), on.into());
                        self.send(Req::SettingsSet { key: REVERT.to_owned(), value: on.into() });
                    }
                });
            });
        });
        ui.add_space(16.0);
    }

    /// The card for adding or changing one rule.
    pub(crate) fn auto_modal(&mut self, ctx: &egui::Context) {
        let Some((place, mut rule)) = self.auto.edit.take() else { return };
        let mut options = vec![KEEP.to_owned()];
        options.extend(self.model.profiles.iter().cloned());
        // four controllers, more when the rule or the desk has more
        let used = rule.profiles.iter().rposition(|p| !p.is_empty()).map_or(0, |i| i + 1);
        let shown = used.max(self.model.controllers.len()).clamp(4, AUTO_SLOTS);
        rule.profiles.resize(AUTO_SLOTS, String::new());
        let (mut save, mut cancel) = (false, false);
        let dismissed = modal(ctx, "auto-rule", 520.0, |ui| {
            ui.label(RichText::new(if place.is_some() { "Change program" } else { "Add program" }).size(TEXT_TITLE).color(Color32::WHITE));
            ui.add_space(12.0);
            ui.label(caption("Program"));
            ui.horizontal(|ui| {
                text_field(ui, &mut rule.path, "C:\\Games\\Game\\game.exe", 420.0)
                    .on_hover_text("The full path. Start with * to match any part of it, ^ for the beginning, or end with $ for the ending.");
                if pill_button(ui, "Browse").clicked() {
                    self.pick_program(ui.ctx());
                }
            });
            ui.add_space(8.0);
            ui.label(caption("Window title (optional)"));
            text_field(ui, &mut rule.title, "Any title", 520.0);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                switch(ui, &mut rule.apply_to_all);
                ui.label(RichText::new("Same profile for every controller").color(text_body()));
            });
            ui.add_space(8.0);
            let count = if rule.apply_to_all { 1 } else { shown };
            egui::Grid::new("auto-slots").num_columns(4).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
                for i in 0..count {
                    let label = if rule.apply_to_all { "Everyone".to_owned() } else { format!("Controller {}", i + 1) };
                    ui.label(caption(&label));
                    let current = if rule.profiles[i].is_empty() { KEEP } else { &rule.profiles[i] };
                    if let Some(k) = dropdown(ui, ("auto-slot", i), current, &options, 160.0) {
                        rule.profiles[i] = if k == 0 { String::new() } else { options[k].clone() };
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(caption("Only for"));
                let names: Vec<String> = DEVICES.iter().map(|d| d.1.to_owned()).collect();
                let current = DEVICES.iter().find(|d| d.0 == rule.device).map_or(rule.device.as_str(), |d| d.1).to_owned();
                if let Some(k) = dropdown(ui, "auto-device", &current, &names, 160.0) {
                    rule.device = DEVICES[k].0.to_owned();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                switch(ui, &mut rule.turn_off);
                ui.label(RichText::new("Turn controller support off for this program").color(text_body()))
                    .on_hover_text("For games that handle the controller themselves.");
            });
            ui.add_space(16.0);
            let why = problem(&rule);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(why.is_none(), |ui| save = accent_button(ui, "Save").clicked());
                cancel = pill_button(ui, "Cancel").clicked();
                if let Some(why) = why {
                    ui.label(caption(why));
                }
            });
        });
        // a click on an open drop-down is not a click beside the card
        if cancel || (dismissed && !egui::Popup::is_any_open(ctx)) {
            return;
        }
        if save {
            rule.path = rule.path.trim().to_owned();
            rule.title = rule.title.trim().to_owned();
            let mut rules = self.auto.rules.clone().unwrap_or_default();
            match place.filter(|&i| i < rules.len()) {
                Some(i) => rules[i] = rule,
                None => rules.push(rule),
            }
            self.set_rules(rules);
            return;
        }
        self.auto.edit = Some((place, rule));
    }

    fn pick_program(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.ui_tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(p) = rfd::FileDialog::new().add_filter("Program", &["exe"]).pick_file() {
                let _ = tx.send(UiMsg::ProgramPicked(p.to_string_lossy().into_owned()));
                ctx.request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_named_summed_up_and_checked() {
        let mut r = AutoRule::new();
        assert!(problem(&r).is_some());
        r.path = r"C:\Games\Forza\forza.exe".into();
        assert_eq!(title_of(&r), "forza.exe");
        assert_eq!(problem(&r), Some("Pick a profile for at least one controller."));
        r.profiles[1] = "Racing".into();
        assert_eq!(summary(&r), "Controller 2: Racing");
        assert_eq!(problem(&r), None);
        r.apply_to_all = true;
        r.profiles[0] = "Xbox".into();
        r.device = "DS4".into();
        assert_eq!(summary(&r), "All controllers: Xbox  \u{00b7}  DualShock 4 only");
        r.path.clear();
        r.title = "Emulator".into();
        assert!(title_of(&r).contains("Emulator"));
    }
}
