//! The window: sidebar, page host, modals, and the glue to the core.
use crate::core::{ConnState, Core, CoreEvent};
use crate::model::Model;
use crate::protocol::{Event, Req};
use eframe::egui::{self, vec2, Color32, Frame, Margin, RichText, Ui};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use zima_ui::{accent, theme::*, window, *};

#[derive(Clone, Debug, PartialEq, Hash)]
pub enum Page {
    Controllers,
    Profiles,
    ProfileEdit(String),
    Slots,
    Auto,
    Log,
    Settings,
}

impl Page {
    const NAV: [(Page, Icon, &'static str); 6] = [
        (Page::Controllers, Icon::Controller, "Controllers"),
        (Page::Profiles, Icon::Profile, "Profiles"),
        (Page::Slots, Icon::Plug, "Output slots"),
        (Page::Auto, Icon::Auto, "Auto profiles"),
        (Page::Log, Icon::Log, "Log"),
        (Page::Settings, Icon::Sliders, "Settings"),
    ];

    fn nav_home(&self) -> Page {
        match self {
            Page::ProfileEdit(_) => Page::Profiles,
            p => p.clone(),
        }
    }
}

/// What a pending request id is waiting for.
pub enum Pending {
    /// `profile.get` for an export: write the xml here.
    ExportTo(PathBuf),
    /// `profile.get` for the editor.
    EditorGet(String),
    /// `profile.put` from the editor; the document is what was sent.
    EditorPut(String, crate::profile_xml::ProfileDoc),
}

/// Messages from file dialogs (they run on their own threads).
pub enum UiMsg {
    ImportPicked(PathBuf),
    ExportPicked(String, PathBuf),
    LogExportPicked(PathBuf),
}

pub enum Modal {
    Create(String),
    Duplicate { from: String, name: String },
    Rename { from: String, name: String },
    Delete(String),
}

pub struct App {
    pub core: Core,
    pub model: Model,
    pub page: Page,
    pub data_dir: PathBuf,
    pub accent_pick: Option<Color32>,
    pub keeper: window::Keeper,
    pub expanded: HashSet<u32>,
    pub subscribed: HashSet<u32>,
    pub pending: HashMap<u32, Pending>,
    pub editor: Option<crate::pages::editor::Editor>,
    pub start_section: Option<crate::pages::editor::Section>,
    pub ui_tx: Sender<UiMsg>,
    ui_rx: Receiver<UiMsg>,
    pub modal: Option<Modal>,
    pub modal_focused: bool,
    toast: Option<(String, bool, f64)>,
    pub log_filter: String,
    pub log_cache: (u64, String, Vec<usize>),
    status_h: f32,
}

pub fn current_accent(pick: Option<Color32>) -> Color32 {
    pick.or_else(accent::windows).unwrap_or(accent::FALLBACK)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, data_dir: PathBuf, mock: bool, place: Option<window::Place>, start_page: Option<&str>, expand: bool) -> App {
        App::with_ctx(&cc.egui_ctx, data_dir, mock, place, start_page, expand)
    }

    pub fn with_ctx(ctx: &egui::Context, data_dir: PathBuf, mock: bool, place: Option<window::Place>, start_page: Option<&str>, expand: bool) -> App {
        let pick = accent::load(&data_dir);
        apply(ctx, current_accent(pick));
        let core = crate::core::spawn(ctx, mock);
        let (ui_tx, ui_rx) = channel();
        let mut start_section = None;
        let page = match start_page {
            // `--page=edit:Platformer:sticks` opens the editor on a section
            Some(p) if p.starts_with("edit:") => {
                let mut it = p["edit:".len()..].splitn(2, ':');
                let name = it.next().unwrap_or("Default").to_owned();
                start_section = it.next().and_then(crate::pages::editor::Section::from_name);
                Page::ProfileEdit(name)
            }
            Some("profiles") => Page::Profiles,
            Some("slots") => Page::Slots,
            Some("auto") => Page::Auto,
            Some("log") => Page::Log,
            Some("settings") => Page::Settings,
            _ => Page::Controllers,
        };
        App {
            core,
            model: Model::default(),
            page,
            data_dir,
            accent_pick: pick,
            keeper: window::Keeper::new(place),
            expanded: if expand { (0..8).collect() } else { HashSet::new() },
            subscribed: HashSet::new(),
            pending: HashMap::new(),
            editor: None,
            start_section,
            ui_tx,
            ui_rx,
            modal: None,
            modal_focused: false,
            toast: None,
            log_filter: String::new(),
            log_cache: (u64::MAX, String::new(), vec![]),
            status_h: 88.0,
        }
    }

    pub fn say(&mut self, ctx: &egui::Context, text: impl Into<String>, is_error: bool) {
        self.toast = Some((text.into(), is_error, ctx.input(|i| i.time) + 4.0));
    }

    pub fn set_accent(&mut self, ctx: &egui::Context, pick: Option<Color32>) {
        self.accent_pick = pick;
        accent::save(&self.data_dir, pick);
        apply(ctx, current_accent(pick));
    }

    pub fn send(&mut self, req: Req) -> u32 {
        self.core.send(req)
    }

    /// Refreshes the profile list after a change (the core's own `profiles`
    /// event may or may not follow; asking is cheap).
    pub fn send_profile_change(&mut self, req: Req) {
        self.send(req);
        self.send(Req::ProfileList);
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.core.rx.try_recv() {
            match ev {
                CoreEvent::State(s) => {
                    if !matches!(s, ConnState::Connected { .. }) {
                        self.subscribed.clear();
                    }
                    self.model.set_state(s);
                }
                CoreEvent::Msg(Event::Ok { id, rest }) => {
                    if let Some(list) = rest.get("profiles").and_then(|p| p.as_array()) {
                        self.model.profiles = list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                    }
                    match self.pending.remove(&id) {
                        Some(Pending::ExportTo(path)) => match rest.get("xml").and_then(|x| x.as_str()) {
                            Some(xml) => match std::fs::write(&path, xml) {
                                Ok(()) => self.say(ctx, "Profile exported", false),
                                Err(e) => self.say(ctx, format!("Could not write the file: {e}"), true),
                            },
                            None => self.say(ctx, "The core sent no profile data", true),
                        },
                        Some(Pending::EditorGet(name)) => match rest.get("xml").and_then(|x| x.as_str()) {
                            Some(xml) => self.editor_loaded(&name, xml),
                            None => self.editor_failed(&name, "The core sent no profile data", false),
                        },
                        Some(Pending::EditorPut(name, doc)) => self.editor_saved(ctx, &name, doc),
                        None => {}
                    }
                }
                CoreEvent::Msg(Event::Err { id, msg, .. }) => {
                    match self.pending.remove(&id) {
                        Some(Pending::EditorGet(name)) => self.editor_failed(&name, &msg, false),
                        Some(Pending::EditorPut(name, _)) => self.editor_failed(&name, &msg, true),
                        _ => {}
                    }
                    self.say(ctx, msg, true);
                }
                CoreEvent::Msg(ev) => self.model.apply(&ev),
            }
        }
        while let Ok(m) = self.ui_rx.try_recv() {
            self.on_ui_msg(ctx, m);
        }
    }

    fn on_ui_msg(&mut self, ctx: &egui::Context, m: UiMsg) {
        match m {
            UiMsg::ImportPicked(path) => match std::fs::read_to_string(&path) {
                Ok(xml) => {
                    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported".into());
                    let name = crate::profile_name::unique(&stem, &self.model.profiles);
                    self.send_profile_change(Req::ProfilePut { name: name.clone(), xml });
                    self.say(ctx, format!("Imported as {name}"), false);
                }
                Err(e) => self.say(ctx, format!("Could not read the file: {e}"), true),
            },
            UiMsg::ExportPicked(name, path) => {
                let id = self.send(Req::ProfileGet { name });
                self.pending.insert(id, Pending::ExportTo(path));
            }
            UiMsg::LogExportPicked(path) => {
                self.send(Req::LogExport { path: path.to_string_lossy().into_owned() });
                self.say(ctx, "Log exported", false);
            }
        }
    }

    /// Live input only for expanded cards on the Controllers page.
    fn sync_subscriptions(&mut self) {
        let want: HashSet<u32> = if self.page == Page::Controllers && self.model.is_connected() {
            let alive: HashSet<u32> = self.model.controllers.iter().map(|c| c.index).collect();
            self.expanded.iter().copied().filter(|i| alive.contains(i)).collect()
        } else if self.model.is_connected() && self.editor.as_ref().is_some_and(|e| e.wants_live_input()) {
            self.editing_controller().into_iter().collect()
        } else {
            HashSet::new()
        };
        for &i in want.difference(&self.subscribed.clone()).collect::<Vec<_>>() {
            self.core.send(Req::SubscribeInput { index: i });
        }
        for &i in self.subscribed.clone().difference(&want).collect::<Vec<_>>() {
            if self.model.is_connected() {
                self.core.send(Req::UnsubscribeInput { index: i });
            }
            self.model.inputs.remove(&i);
        }
        self.subscribed = want;
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let panel = egui::Panel::left("nav")
            .exact_size(220.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(CHROME).inner_margin(Margin::symmetric(12, 16)))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(RichText::new("DS4 Zima").size(TEXT_LABEL).color(text_second()));
                    });
                    ui.add_space(16.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (page, icon, label) in Page::NAV {
                        let selected = self.page.nav_home() == page;
                        if sidebar_item(ui, icon, label, selected).clicked() && !selected {
                            self.request_page(page);
                        }
                    }
                });
                // the status block sits at the bottom (its height is last frame's)
                ui.add_space((ui.available_height() - self.status_h).max(0.0));
                self.status_h = self.status_block(ui);
            });
        let r = panel.response.rect;
        ui.painter().vline(r.right(), r.y_range(), edge());
    }

    fn status_block(&mut self, ui: &mut Ui) -> f32 {
        let (colour, text) = match (&self.model.conn, self.model.running) {
            (ConnState::Connected { .. }, true) => (accent_of(ui), "Core running"),
            (ConnState::Connected { .. }, false) => (WARN, "Core stopped"),
            (ConnState::Connecting | ConnState::Launching, _) => (text_faint(), "Connecting"),
            _ => (DANGER_TEXT, "Core not connected"),
        };
        let out = Frame::new().fill(ROW).corner_radius(radius(R_MENU)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, colour);
                ui.label(RichText::new(text).size(TEXT_BODY).color(text_body()));
            });
            if self.model.is_connected() {
                ui.add_space(4.0);
                if self.model.running {
                    if pill_button(ui, "Stop").clicked() {
                        self.send(Req::Stop);
                    }
                } else if accent_button(ui, "Start").clicked() {
                    self.send(Req::Start);
                }
            }
        });
        out.response.rect.height()
    }

    fn core_card(&mut self, ui: &mut Ui) {
        card(ui, |ui| match self.model.conn.clone() {
            ConnState::Connecting | ConnState::Launching => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(accent_of(ui)));
                    let t = if self.model.conn == ConnState::Launching { "Starting the core" } else { "Connecting to the core" };
                    ui.label(RichText::new(t).size(TEXT_SUBTITLE).color(text_body()));
                });
            }
            other => {
                let why = match other {
                    ConnState::Failed(m) => m,
                    _ => "The connection to the core was lost.".into(),
                };
                ui.label(RichText::new("Core not running").size(TEXT_TITLE).color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(secondary(&why));
                ui.add_space(12.0);
                if accent_button(ui, "Retry").clicked() {
                    self.core.retry();
                }
            }
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        let fade = page_fade(ui.ctx(), &self.page);
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let frame = Frame::new().fill(CHROME).inner_margin(Margin { left: 32, right: 32, top: 24, bottom: 0 });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.set_opacity(fade);
            ui.set_max_width(ui.available_width().min(1080.0));
            if !self.model.is_connected() && self.page != Page::Settings {
                page_title(ui, "DS4 Zima");
                ui.add_space(24.0);
                self.core_card(ui);
                return;
            }
            match self.page.clone() {
                Page::Controllers => self.page_controllers(ui),
                Page::Profiles => self.page_profiles(ui),
                Page::ProfileEdit(name) => self.page_profile_edit(ui, &name),
                Page::Slots => self.page_slots(ui),
                Page::Auto => self.page_auto(ui),
                Page::Log => self.page_log(ui),
                Page::Settings => self.page_settings(ui),
            }
        });
    }

    fn page_auto(&mut self, ui: &mut Ui) {
        page_title(ui, "Auto profiles");
        ui.add_space(24.0);
        card(ui, |ui| {
            ui.label(RichText::new("Switch profiles by running program").size(TEXT_TITLE).color(Color32::WHITE));
            ui.add_space(4.0);
            ui.label(secondary("Pick a profile that turns on when a game or app starts. This arrives in a later phase."));
        });
    }

    fn toast_layer(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if let Some((text, err, until)) = &self.toast {
            if now >= *until {
                self.toast = None;
            } else {
                toast(ctx, "app", text, *err);
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }
}

impl App {
    /// One frame of the whole window.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        self.keeper.track(&ctx);
        let now = ctx.input(|i| i.time);
        self.keeper.flush(&self.data_dir, Some(now));
        self.sync_editor();
        self.sync_subscriptions();
        ui.painter().rect_filled(ui.max_rect(), 0.0, CHROME);
        self.sidebar(ui);
        self.content(ui);
        self.modal_layer(&ctx);
        self.toast_layer(&ctx);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.keeper.flush(&self.data_dir, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn frame(ctx: &egui::Context, app: &mut App, t: f64) {
        let mut input = egui::RawInput::default();
        input.time = Some(t);
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1180.0, 760.0)));
        let mut out = ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
    }

    fn app(dir: &str) -> (egui::Context, App) {
        let ctx = egui::Context::default();
        let d = std::env::temp_dir().join(dir);
        let _ = std::fs::create_dir_all(&d);
        let app = App::with_ctx(&ctx, d, true, None, None, false);
        (ctx, app)
    }

    /// Every page and modal draws without panicking, with the mock core feeding it.
    #[test]
    fn every_page_draws_with_the_mock_core() {
        let (ctx, mut app) = app("ds4zima-smoke-1");
        let mut t = 0.0;
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(10));
            t += 0.016;
            frame(&ctx, &mut app, t);
            if app.model.have_snapshot {
                break;
            }
        }
        assert!(app.model.have_snapshot, "mock snapshot arrived");
        app.expanded.extend([0, 1, 3]);
        let pages = [
            Page::Controllers,
            Page::Profiles,
            Page::ProfileEdit("Xbox".into()),
            Page::Slots,
            Page::Auto,
            Page::Log,
            Page::Settings,
        ];
        for p in pages {
            app.page = p;
            for _ in 0..4 {
                t += 0.05;
                frame(&ctx, &mut app, t);
            }
        }
        for m in [Modal::Create("".into()), Modal::Duplicate { from: "Xbox".into(), name: "Xbox copy".into() }, Modal::Rename { from: "Xbox".into(), name: "X".into() }, Modal::Delete("Xbox".into())] {
            app.modal = Some(m);
            app.modal_focused = false;
            for _ in 0..3 {
                t += 0.05;
                frame(&ctx, &mut app, t);
            }
            app.modal = None;
        }
    }

    #[test]
    fn input_is_subscribed_only_while_expanded_on_the_controllers_page() {
        let (ctx, mut app) = app("ds4zima-smoke-2");
        let mut t = 0.0;
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(10));
            t += 0.016;
            frame(&ctx, &mut app, t);
            if app.model.have_snapshot {
                break;
            }
        }
        app.expanded.insert(0);
        frame(&ctx, &mut app, t + 0.1);
        assert!(app.subscribed.contains(&0));
        app.page = Page::Log;
        frame(&ctx, &mut app, t + 0.2);
        assert!(app.subscribed.is_empty());
        app.page = Page::Controllers;
        frame(&ctx, &mut app, t + 0.3);
        assert!(app.subscribed.contains(&0));
        app.expanded.clear();
        frame(&ctx, &mut app, t + 0.4);
        assert!(app.subscribed.is_empty());
    }
}
