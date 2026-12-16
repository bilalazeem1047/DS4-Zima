use crate::app::{App, Modal, Page, UiMsg};
use crate::profile_name;
use crate::protocol::Req;
use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, RichText, ScrollArea, Ui};
use zima_ui::{theme::*, *};

impl App {
    pub(crate) fn page_profiles(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            page_title(ui, "Profiles");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "Create").clicked() {
                    self.modal = Some(Modal::Create(String::new()));
                    self.modal_focused = false;
                }
                if pill_button(ui, "Import").clicked() {
                    self.pick_import(ui.ctx());
                }
            });
        });
        ui.add_space(24.0);
        let profiles = self.model.profiles.clone();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for name in &profiles {
                let users = self.model.controllers.iter().filter(|c| &c.profile == name).count();
                let is_default = name == "Default";
                Frame::new().fill(ROW).corner_radius(radius(R_MENU)).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).size(TEXT_LABEL).color(Color32::WHITE));
                            let used = match users {
                                0 => "Not in use".to_owned(),
                                1 => "Used by 1 controller".to_owned(),
                                n => format!("Used by {n} controllers"),
                            };
                            ui.label(caption(&used));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!is_default, |ui| {
                                if pill_button_tinted(ui, "Delete", DANGER_TEXT).clicked() {
                                    self.modal = Some(Modal::Delete(name.clone()));
                                }
                                if pill_button(ui, "Rename").clicked() {
                                    self.modal = Some(Modal::Rename { from: name.clone(), name: name.clone() });
                                    self.modal_focused = false;
                                }
                            });
                            if pill_button(ui, "Export").clicked() {
                                self.pick_export(ui.ctx(), name);
                            }
                            if pill_button(ui, "Duplicate").clicked() {
                                let copy = profile_name::unique(&format!("{name} copy"), &self.model.profiles);
                                self.modal = Some(Modal::Duplicate { from: name.clone(), name: copy });
                                self.modal_focused = false;
                            }
                            if pill_button(ui, "Edit").clicked() {
                                self.page = Page::ProfileEdit(name.clone());
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
            if profiles.is_empty() {
                card(ui, |ui| {
                    ui.label(secondary("No profiles yet. Create one, or import an XML file."));
                });
            }
            ui.add_space(8.0);
        });
    }

    fn pick_import(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.ui_tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(p) = rfd::FileDialog::new().add_filter("Profile", &["xml"]).pick_file() {
                let _ = tx.send(UiMsg::ImportPicked(p));
                ctx.request_repaint();
            }
        });
    }

    fn pick_export(&self, ctx: &egui::Context, name: &str) {
        let (tx, ctx, name) = (self.ui_tx.clone(), ctx.clone(), name.to_owned());
        std::thread::spawn(move || {
            let dlg = rfd::FileDialog::new().add_filter("Profile", &["xml"]).set_file_name(format!("{name}.xml"));
            if let Some(p) = dlg.save_file() {
                let _ = tx.send(UiMsg::ExportPicked(name, p));
                ctx.request_repaint();
            }
        });
    }

    /// The create / duplicate / rename / delete cards over the scrim.
    pub(crate) fn modal_layer(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.modal.take() else { return };
        let existing = self.model.profiles.clone();
        let mut close = false;
        let mut done: Option<Req> = None;
        let focused = self.modal_focused;
        let mut now_focused = focused;
        let dismissed = modal_card(ctx, &mut modal, &existing, &mut close, &mut done, focused, &mut now_focused);
        self.modal_focused = now_focused;
        if let Some(req) = done {
            self.send_profile_change(req);
        }
        if !(close || dismissed) {
            self.modal = Some(modal);
        }
    }
}

fn modal_card(
    ctx: &egui::Context,
    modal: &mut Modal,
    existing: &[String],
    close: &mut bool,
    done: &mut Option<Req>,
    focused: bool,
    now_focused: &mut bool,
) -> bool {
    modal_ui(ctx, "profile-modal", 400.0, |ui| match &mut *modal {
        Modal::Delete(name) => {
            ui.label(RichText::new(format!("Delete {name}?")).size(TEXT_TITLE).color(Color32::WHITE));
            ui.add_space(8.0);
            ui.label(RichText::new("This can't be undone. Controllers using it switch to Default.").size(TEXT_BODY).color(WARN));
            ui.add_space(24.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Delete").clicked() {
                    *done = Some(Req::ProfileDelete { name: name.clone() });
                    *close = true;
                }
                if pill_button(ui, "Cancel").clicked() {
                    *close = true;
                }
            });
        }
        _ => {
            let (title, action) = match modal_kind(modal) {
                0 => ("New profile", "Create"),
                1 => ("Duplicate profile", "Duplicate"),
                _ => ("Rename profile", "Rename"),
            };
            ui.label(RichText::new(title).size(TEXT_TITLE).color(Color32::WHITE));
            ui.add_space(16.0);
            let r = match name_mut(modal) {
                Some(n) => text_field(ui, n, "Profile name", ui.available_width()),
                None => return,
            };
            if !focused {
                r.request_focus();
                *now_focused = true;
            }
            let same_as_old = matches!(&*modal, Modal::Rename { from, name } if from == name);
            let (name_now, verdict) = current_name(modal, existing, same_as_old);
            ui.add_space(8.0);
            match &verdict {
                Err(m) if !name_now.is_empty() => {
                    ui.label(RichText::new(*m).size(TEXT_NOTE).color(DANGER_TEXT));
                }
                _ => {
                    ui.label(caption(" "));
                }
            }
            ui.add_space(16.0);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = verdict.is_ok();
                let go = ui.add_enabled_ui(ok, |ui| accent_button(ui, action).clicked()).inner;
                if pill_button(ui, "Cancel").clicked() {
                    *close = true;
                }
                if (go || enter) && ok {
                    *done = Some(match &*modal {
                        Modal::Create(n) => Req::ProfileCreate { name: n.trim().to_owned() },
                        Modal::Duplicate { from, name } => Req::ProfileDuplicate { name: from.clone(), new_name: name.trim().to_owned() },
                        Modal::Rename { from, name } => Req::ProfileRename { name: from.clone(), new_name: name.trim().to_owned() },
                        Modal::Delete(_) => unreachable!(),
                    });
                    *close = true;
                }
            });
        }
    })
}

fn name_mut(m: &mut Modal) -> Option<&mut String> {
    match m {
        Modal::Create(n) => Some(n),
        Modal::Duplicate { name, .. } | Modal::Rename { name, .. } => Some(name),
        Modal::Delete(_) => None,
    }
}

fn modal_kind(m: &Modal) -> u8 {
    match m {
        Modal::Create(_) => 0,
        Modal::Duplicate { .. } => 1,
        _ => 2,
    }
}

fn current_name(m: &Modal, existing: &[String], same_as_old: bool) -> (String, Result<(), &'static str>) {
    let n = match m {
        Modal::Create(n) => n,
        Modal::Duplicate { name, .. } | Modal::Rename { name, .. } => name,
        Modal::Delete(_) => return (String::new(), Ok(())),
    };
    let v = if same_as_old { Err("Enter a different name.") } else { profile_name::check(n, existing) };
    (n.trim().to_owned(), v)
}

fn modal_ui(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    modal(ctx, id, width, add)
}
