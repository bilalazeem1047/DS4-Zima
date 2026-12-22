//! The profile editor: a section rail on the left, the section on the right,
//! Save and Revert on top. It edits a [`ProfileDoc`] (the profile XML) and
//! sends the whole file back with `profile.put`.
mod advanced;
mod curve;
mod diagram;
mod mapping;
mod sections;
pub(crate) mod widgets;

use crate::app::{App, Page, Pending};
use crate::profile_xml::{OutputKind, ProfileDoc};
use crate::protocol::{Controller, Input, Kind, Req};
use eframe::egui::{self, vec2, Align, Layout, RichText, ScrollArea, Sense, Ui};
use mapping::MapState;
use widgets::rail_item;
use zima_ui::{theme::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Mapping,
    Sticks,
    Triggers,
    Gyro,
    Touchpad,
    Lightbar,
    Rumble,
    Output,
    Advanced,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Mapping,
        Section::Sticks,
        Section::Triggers,
        Section::Gyro,
        Section::Touchpad,
        Section::Lightbar,
        Section::Rumble,
        Section::Output,
        Section::Advanced,
    ];

    pub fn from_name(s: &str) -> Option<Section> {
        Section::ALL.iter().copied().find(|x| x.label().eq_ignore_ascii_case(s))
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::Mapping => "Mapping",
            Section::Sticks => "Sticks",
            Section::Triggers => "Triggers",
            Section::Gyro => "Gyro",
            Section::Touchpad => "Touchpad",
            Section::Lightbar => "Lightbar",
            Section::Rumble => "Rumble",
            Section::Output => "Output",
            Section::Advanced => "Advanced",
        }
    }
}

pub enum Load {
    Loading,
    Ready,
    Failed(String),
}

/// What the editor needs from the app each frame, and what it asks of it.
pub struct Cx {
    pub controller: Option<Controller>,
    pub input: Option<Input>,
    pub reqs: Vec<Req>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Back,
    Save,
    Revert,
    Retry,
    SaveAndLeave,
    Discard,
    StayHere,
}

pub struct Editor {
    pub name: String,
    pub load: Load,
    /// The profile as last loaded or saved.
    pub original: ProfileDoc,
    pub doc: ProfileDoc,
    pub section: Section,
    pub(crate) map: MapState,
    pub(crate) pending_trigger: Option<i32>,
    pub saving: Option<u32>,
    /// The page the user asked for while there were unsaved changes.
    pub leave: Option<Page>,
}

impl Editor {
    pub fn new(name: &str) -> Editor {
        Editor {
            name: name.to_owned(),
            load: Load::Loading,
            original: ProfileDoc::empty(),
            doc: ProfileDoc::empty(),
            section: Section::Mapping,
            map: MapState::default(),
            pending_trigger: None,
            saving: None,
            leave: None,
        }
    }

    pub fn loaded(&mut self, doc: ProfileDoc) {
        self.original = doc.clone();
        self.doc = doc;
        self.load = Load::Ready;
    }

    /// Live stick and trigger input is worth subscribing to on these sections.
    pub fn wants_live_input(&self) -> bool {
        matches!(self.load, Load::Ready) && matches!(self.section, Section::Sticks | Section::Triggers)
    }

    pub fn is_dirty(&self) -> bool {
        matches!(self.load, Load::Ready) && self.doc != self.original
    }

    pub fn revert(&mut self) {
        self.doc = self.original.clone();
    }

    fn lightbar_capable(&self, c: Option<&Controller>) -> bool {
        let out = self.doc.output_kind();
        out.is_some_and(OutputKind::has_lightbar) || c.is_none_or(|c| matches!(c.kind, Kind::DS4 | Kind::DualSense))
    }

    fn sections(&self, c: Option<&Controller>) -> Vec<Section> {
        let light = self.lightbar_capable(c);
        Section::ALL.iter().copied().filter(|s| *s != Section::Lightbar || light).collect()
    }

    /// Draws the whole page; returns what the user asked for.
    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx) -> Option<Action> {
        let mut act = None;
        let dirty = self.is_dirty();
        ui.horizontal(|ui| {
            if pill_button(ui, "Profiles").clicked() {
                act = Some(Action::Back);
            }
            ui.add_space(8.0);
            page_title(ui, &self.name);
            if dirty {
                let (r, resp) = ui.allocate_exact_size(vec2(16.0, 32.0), Sense::hover());
                ui.painter().circle_filled(r.center() + vec2(0.0, 4.0), 5.0, accent_of(ui));
                resp.on_hover_text("Unsaved changes");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(dirty && self.saving.is_none(), |ui| {
                    if accent_button(ui, "Save").clicked() {
                        act = Some(Action::Save);
                    }
                });
                ui.add_enabled_ui(dirty, |ui| {
                    if pill_button(ui, "Revert").clicked() {
                        act = Some(Action::Revert);
                    }
                });
            });
        });
        ui.add_space(16.0);
        match &self.load {
            Load::Loading => {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().color(accent_of(ui)));
                        ui.label(RichText::new("Loading the profile").size(TEXT_SUBTITLE).color(text_body()));
                    });
                });
            }
            Load::Failed(msg) => {
                card(ui, |ui| {
                    ui.label(RichText::new("The profile could not be opened").size(TEXT_TITLE).color(egui::Color32::WHITE));
                    ui.add_space(4.0);
                    ui.label(secondary(msg));
                    ui.add_space(12.0);
                    if accent_button(ui, "Try again").clicked() {
                        act = Some(Action::Retry);
                    }
                });
            }
            Load::Ready => self.body(ui, cx),
        }
        if let Some(a) = self.leave_modal(ui.ctx()) {
            act = Some(a);
        }
        act
    }

    fn body(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let sections = self.sections(cx.controller.as_ref());
        if !sections.contains(&self.section) {
            self.section = Section::Mapping;
        }
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(168.0, ui.available_height()), Layout::top_down(Align::Min), |ui| {
                ui.set_width(168.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                for s in &sections {
                    if rail_item(ui, s.label(), self.section == *s).clicked() {
                        self.section = *s;
                    }
                }
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ScrollArea::vertical().id_salt(("editor-section", self.section)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.section_ui(ui, cx);
                    ui.add_space(24.0);
                });
            });
        });
    }

    pub fn section_ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        match self.section {
            Section::Mapping => self.section_mapping(ui),
            Section::Sticks => self.section_sticks(ui, cx),
            Section::Triggers => self.section_triggers(ui, cx),
            Section::Gyro => self.section_gyro(ui),
            Section::Touchpad => self.section_touchpad(ui),
            Section::Lightbar => self.section_lightbar(ui),
            Section::Rumble => self.section_rumble(ui, cx),
            Section::Output => self.section_output(ui),
            Section::Advanced => self.section_advanced(ui),
        }
    }

    fn leave_modal(&mut self, ctx: &egui::Context) -> Option<Action> {
        self.leave.as_ref()?;
        let mut out = None;
        let name = self.name.clone();
        let dismissed = modal(ctx, "leave-editor", 420.0, |ui| {
            ui.label(RichText::new(format!("Save changes to {name}?")).size(TEXT_TITLE).color(egui::Color32::WHITE));
            ui.add_space(8.0);
            ui.label(secondary("The changes are not saved yet."));
            ui.add_space(24.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "Save").clicked() {
                    out = Some(Action::SaveAndLeave);
                }
                if danger_button(ui, "Discard").clicked() {
                    out = Some(Action::Discard);
                }
                if pill_button(ui, "Keep editing").clicked() {
                    out = Some(Action::StayHere);
                }
            });
        });
        if dismissed && out.is_none() {
            out = Some(Action::StayHere);
        }
        out
    }

    /// The controller that uses this profile, if one is connected.
    pub fn controller_of<'a>(name: &str, controllers: &'a [Controller]) -> Option<&'a Controller> {
        controllers.iter().find(|c| c.profile == name)
    }
}

impl App {
    /// The controller whose live input the editor shows.
    pub(crate) fn editing_controller(&self) -> Option<u32> {
        let Page::ProfileEdit(name) = &self.page else { return None };
        Editor::controller_of(name, &self.model.controllers).map(|c| c.index)
    }

    /// Switches page, asking first if the editor has unsaved changes.
    pub(crate) fn request_page(&mut self, page: Page) {
        if let Some(ed) = &mut self.editor {
            if matches!(self.page, Page::ProfileEdit(_)) && page != self.page && ed.is_dirty() {
                ed.leave = Some(page);
                return;
            }
        }
        self.page = page;
    }

    /// Starts loading a profile into a fresh editor.
    pub(crate) fn open_editor(&mut self, name: &str) {
        let mut ed = Editor::new(name);
        if let Some(s) = self.start_section.take() {
            ed.section = s;
        }
        let id = self.send(Req::ProfileGet { name: name.to_owned() });
        self.pending.insert(id, Pending::EditorGet(name.to_owned()));
        ed.load = Load::Loading;
        self.editor = Some(ed);
    }

    /// Keeps the editor in step with the page.
    pub(crate) fn sync_editor(&mut self) {
        match self.page.clone() {
            Page::ProfileEdit(name) => {
                if self.model.is_connected() && self.editor.as_ref().is_none_or(|e| e.name != name) {
                    self.open_editor(&name);
                }
            }
            _ => self.editor = None,
        }
    }

    pub(crate) fn editor_loaded(&mut self, name: &str, xml: &str) {
        let Some(ed) = self.editor.as_mut().filter(|e| e.name == name) else { return };
        match ProfileDoc::parse(xml) {
            Ok(doc) => ed.loaded(doc),
            Err(e) => ed.load = Load::Failed(e),
        }
    }

    pub(crate) fn editor_saved(&mut self, ctx: &egui::Context, name: &str, saved: ProfileDoc) {
        let Some(ed) = self.editor.as_mut().filter(|e| e.name == name) else { return };
        ed.original = saved;
        ed.saving = None;
        let leave = ed.leave.take();
        self.say(ctx, "Profile saved", false);
        if let Some(p) = leave {
            self.page = p;
        }
    }

    pub(crate) fn editor_failed(&mut self, name: &str, msg: &str, was_save: bool) {
        let Some(ed) = self.editor.as_mut().filter(|e| e.name == name) else { return };
        if was_save {
            ed.saving = None;
        } else {
            ed.load = Load::Failed(msg.to_owned());
        }
    }

    fn save_editor(&mut self) {
        let Some(ed) = self.editor.as_mut() else { return };
        if ed.saving.is_some() || !ed.is_dirty() {
            return;
        }
        let snapshot = ed.doc.clone();
        let name = ed.name.clone();
        let id = self.core.send(Req::ProfilePut { name: name.clone(), xml: snapshot.to_xml() });
        self.pending.insert(id, Pending::EditorPut(name, snapshot));
        if let Some(ed) = self.editor.as_mut() {
            ed.saving = Some(id);
        }
    }

    pub(crate) fn page_profile_edit(&mut self, ui: &mut Ui, name: &str) {
        self.sync_editor();
        let controller = Editor::controller_of(name, &self.model.controllers).cloned();
        let input = controller.as_ref().and_then(|c| self.model.inputs.get(&c.index).cloned());
        let mut cx = Cx { controller, input, reqs: vec![] };
        let Some(ed) = self.editor.as_mut() else { return };
        let act = ed.show(ui, &mut cx);
        for r in cx.reqs {
            self.send(r);
        }
        if let Some(act) = act {
            self.apply_editor_action(act, name);
        }
    }

    pub(crate) fn apply_editor_action(&mut self, act: Action, name: &str) {
        match act {
            Action::Back => self.request_page(Page::Profiles),
            Action::Save | Action::SaveAndLeave => self.save_editor(),
            Action::Revert => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.revert();
                }
            }
            Action::Retry => {
                let n = name.to_owned();
                self.open_editor(&n);
            }
            Action::Discard => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.revert();
                    if let Some(p) = ed.leave.take() {
                        self.page = p;
                    }
                }
            }
            Action::StayHere => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.leave = None;
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
