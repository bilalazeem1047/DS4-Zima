//! The window: sidebar, page host, modals, and the glue to the core.
use crate::core::{ConnState, Core, CoreEvent};
use crate::model::Model;
use crate::joycon::{JoyUi, LinkPlan, Undo};
use crate::protocol::{Controller, Event, GestureKind, Hold, Req};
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
    Settings,
}

impl Page {
    const NAV: [(Page, Icon, &'static str); 5] = [
        (Page::Controllers, Icon::Controller, "Controllers"),
        (Page::Profiles, Icon::Profile, "Profiles"),
        (Page::Slots, Icon::Plug, "Output slots"),
        (Page::Auto, Icon::Auto, "Auto profiles"),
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
    /// A Joy-Con change made on screen at once; the controllers as they were, to restore on an error.
    Joycon { backup: Vec<Controller>, index: u32 },
    /// `profile.get` for the lightbar picker.
    LightGet(String),
    /// The auto-profile rules.
    Auto,
}

/// A passing message, with an optional Undo.
pub struct Toast {
    pub text: String,
    pub is_error: bool,
    pub until: f64,
    pub undo: Option<Undo>,
}

/// How long a toast with Undo stays.
const UNDO_SECS: f64 = 8.0;

/// Messages from file dialogs (they run on their own threads).
pub enum UiMsg {
    ImportPicked(PathBuf),
    ExportPicked(String, PathBuf),
    LogExportPicked(PathBuf),
    ProgramPicked(String),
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
    /// Live input drawings on the controller cards, all at once.
    pub live: bool,
    pub subscribed: HashSet<u32>,
    pub pending: HashMap<u32, Pending>,
    pub editor: Option<crate::pages::editor::Editor>,
    pub start_section: Option<crate::pages::editor::Section>,
    pub ui_tx: Sender<UiMsg>,
    ui_rx: Receiver<UiMsg>,
    pub modal: Option<Modal>,
    pub modal_focused: bool,
    pub(crate) toast: Option<Toast>,
    pub joy: JoyUi,
    pub log_filter: String,
    pub log_cache: (u64, String, Vec<usize>),
    /// The Log section at the bottom of Settings.
    pub log_open: bool,
    /// Scroll Settings to the log on the next frames (`--page=log`).
    pub log_reveal: u8,
    pub auto: crate::pages::auto::AutoState,
    pub light: Option<crate::pages::light::LightPick>,
    pub(crate) shell: crate::shell::Shell,
    /// The notification-area icon; removed when dropped.
    #[cfg(windows)]
    tray: Option<tray_icon::TrayIcon>,
}

const SIDEBAR_W: f32 = 64.0;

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
        let shell = crate::shell::Shell::new(&data_dir);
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
            Some("log" | "settings") => Page::Settings,
            _ => Page::Controllers,
        };
        let joy = JoyUi::new(&data_dir);
        let live = expand || crate::pages::live_pad::load_on(&data_dir);
        App {
            core,
            model: Model::default(),
            page,
            data_dir,
            accent_pick: pick,
            keeper: window::Keeper::new(place),
            live,
            subscribed: HashSet::new(),
            pending: HashMap::new(),
            editor: None,
            start_section,
            ui_tx,
            ui_rx,
            modal: None,
            modal_focused: false,
            toast: None,
            joy,
            log_filter: String::new(),
            log_cache: (u64::MAX, String::new(), vec![]),
            log_open: start_page == Some("log"),
            log_reveal: if start_page == Some("log") { 3 } else { 0 },
            auto: Default::default(),
            light: None,
            shell,
            #[cfg(windows)]
            tray: None,
        }
    }

    /// Remembers the tray icon choice and shows it at once.
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub(crate) fn set_tray_icon(&mut self, ctx: &egui::Context, colour: bool) {
        self.shell.set_colour_tray_icon(&self.data_dir, colour);
        #[cfg(windows)]
        if let Some(tray) = &self.tray {
            if let Err(e) = crate::tray::set_icon(tray, colour) {
                self.say(ctx, format!("Could not change the tray icon: {e}"), true);
            }
        }
    }

    #[cfg(windows)]
    pub fn attach_tray(&mut self, ctx: &egui::Context) {
        match crate::tray::create(ctx, self.shell.signals.clone(), self.shell.colour_tray_icon) {
            Ok(tray) => {
                self.tray = Some(tray);
                self.shell.has_tray = true;
            }
            Err(e) => self.say(ctx, format!("Could not add the tray icon: {e}"), true),
        }
    }

    pub fn say(&mut self, ctx: &egui::Context, text: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast { text: text.into(), is_error, until: ctx.input(|i| i.time) + 4.0, undo: None });
    }

    /// A toast with an Undo button that stays for a few seconds.
    pub fn say_undo(&mut self, ctx: &egui::Context, text: impl Into<String>, undo: Undo) {
        self.toast = Some(Toast { text: text.into(), is_error: false, until: ctx.input(|i| i.time) + UNDO_SECS, undo: Some(undo) });
    }

    /// Link two Joy-Cons: shows the result at once, then asks the core.
    pub fn joycon_link(&mut self, ctx: &egui::Context, index: u32, partner: u32, toast: bool) {
        let backup = self.model.controllers.clone();
        if let Err(m) = crate::model::link_joycons(&mut self.model.controllers, index, partner) {
            self.say(ctx, m, true);
            return;
        }
        self.joy.picker = None;
        ctx.request_repaint();
        let id = self.send(Req::JoyconLink { index, partner: Some(partner) });
        self.pending.insert(id, Pending::Joycon { backup, index });
        if toast {
            self.say_undo(ctx, "Joy-Cons linked.", Undo::Unlink { index });
        } else {
            self.say(ctx, "Joy-Cons linked again", false);
        }
    }

    /// Split a pair: shows the result at once, then asks the core.
    pub fn joycon_unlink(&mut self, ctx: &egui::Context, index: u32, toast: bool) {
        let backup = self.model.controllers.clone();
        let (owner, freed) = match crate::model::unlink_joycons(&mut self.model.controllers, index) {
            Ok(x) => x,
            Err(m) => {
                self.say(ctx, m, true);
                return;
            }
        };
        ctx.request_repaint();
        let id = self.send(Req::JoyconUnlink { index });
        self.pending.insert(id, Pending::Joycon { backup, index });
        if toast {
            self.say_undo(ctx, "Joy-Cons unlinked.", Undo::Link { index: owner, partner: freed });
        } else {
            self.say(ctx, "Joy-Cons unlinked again", false);
        }
    }

    /// The Link button: link at once with the one candidate, or open the picker.
    pub fn joycon_start_link(&mut self, ctx: &egui::Context, index: u32, anchor: egui::Pos2) {
        self.joy.last_anchor = anchor;
        match crate::joycon::plan_link(&self.model, index) {
            LinkPlan::Direct { index, partner } => self.joycon_link(ctx, index, partner, true),
            LinkPlan::Pick(candidates) => self.joy.picker = Some(crate::joycon::Picker { index, candidates, anchor, fresh: true }),
            LinkPlan::Nothing => self.say(ctx, "There is no other Joy-Con to link to.", true),
        }
    }

    pub fn joycon_set_hold(&mut self, index: u32, hold: Hold) {
        if let Some(j) = self.model.controllers.iter_mut().find(|c| c.index == index).and_then(|c| c.joy_con.as_mut()) {
            j.hold = hold;
        }
        self.send(Req::JoyconSetHold { index, hold });
    }

    fn run_undo(&mut self, ctx: &egui::Context, undo: Undo) {
        match undo {
            Undo::Link { index, partner } => self.joycon_link(ctx, index, partner, false),
            Undo::Unlink { index } => self.joycon_unlink(ctx, index, false),
        }
    }

    /// Starts the join/split animation for pairs that changed since the last frame.
    fn sync_pairs(&mut self, ctx: &egui::Context) {
        if !self.model.have_snapshot {
            return;
        }
        let new = self.joy.track_pairs(&self.model);
        if self.page != Page::Controllers {
            // nothing to animate (or to pick) on a page that shows no cards
            self.joy.fx.clear();
            self.joy.picker = None;
            return;
        }
        for f in new {
            self.joy.fx.retain(|g| ![g.a, g.b].iter().any(|i| *i == f.a || *i == f.b));
            ctx.animate_value_with_time(f.id(), 0.0, 0.0);
            self.joy.fx.push(f);
        }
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
                    if let Some(families) = rest.get("families").and_then(|f| serde_json::from_value(f.clone()).ok()) {
                        self.model.support = families;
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
                        Some(Pending::LightGet(name)) => {
                            if let (Some(pick), Some(xml)) = (self.light.as_mut().filter(|p| p.profile == name), rest.get("xml").and_then(|x| x.as_str())) {
                                pick.loaded(xml);
                            }
                        }
                        Some(Pending::Auto) => match rest.get("rules").cloned().and_then(|r| serde_json::from_value(r).ok()) {
                            Some(rules) => self.auto.rules = Some(rules),
                            None => self.auto.error = Some("The core sent no rules.".into()),
                        },
                        Some(Pending::Joycon { .. }) | None => {}
                    }
                }
                CoreEvent::Msg(Event::Err { id, code, msg, candidates }) => {
                    match self.pending.remove(&id) {
                        // put back what was shown too early; an ambiguous answer opens the picker instead of a toast
                        Some(Pending::Joycon { backup, index }) => {
                            self.model.controllers = backup;
                            self.toast = None;
                            if code == "ambiguous" && candidates.len() > 1 {
                                let anchor = self.joy.last_anchor;
                                self.joy.picker = Some(crate::joycon::Picker { index, candidates, anchor, fresh: true });
                                continue;
                            }
                        }
                        Some(Pending::EditorGet(name)) => self.editor_failed(&name, &msg, false),
                        Some(Pending::EditorPut(name, _)) => self.editor_failed(&name, &msg, true),
                        // a failed save: show what the core really has
                        Some(Pending::Auto) if self.auto.rules.is_some() => self.auto.requested = false,
                        Some(Pending::Auto) => self.auto.error = Some(msg.clone()),
                        _ => {}
                    }
                    self.say(ctx, msg, true);
                }
                CoreEvent::Msg(Event::JoyconGesture { kind, indices }) => {
                    if let [a, b, ..] = indices[..] {
                        match kind {
                            GestureKind::Linked => self.say_undo(ctx, "Joy-Cons linked.", Undo::Unlink { index: a }),
                            GestureKind::Unlinked => self.say_undo(ctx, "Joy-Cons unlinked.", Undo::Link { index: a, partner: b }),
                        }
                    }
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
            UiMsg::ProgramPicked(path) => {
                if let Some((_, rule)) = self.auto.edit.as_mut() {
                    rule.path = path;
                }
            }
            UiMsg::LogExportPicked(path) => {
                self.send(Req::LogExport { path: path.to_string_lossy().into_owned() });
                self.say(ctx, "Log exported", false);
            }
        }
    }

    /// Live input for every card while it is on and the Controllers page shows.
    fn sync_subscriptions(&mut self) {
        let want: HashSet<u32> = if self.shell.hidden {
            HashSet::new()
        } else if self.page == Page::Controllers && self.model.is_connected() && self.live {
            self.model.cards().iter().map(|g| g.owner().index).collect()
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
            .exact_size(SIDEBAR_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(CHROME).inner_margin(Margin::symmetric(12, 16)))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for (page, icon, label) in Page::NAV {
                        let selected = self.page.nav_home() == page;
                        if sidebar_item(ui, icon, label, selected).clicked() && !selected {
                            self.request_page(page);
                        }
                    }
                });
                // the core's state is a dot at the bottom
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| self.status_dot(ui));
            });
        let r = panel.response.rect;
        ui.painter().vline(r.right(), r.y_range(), edge());
    }

    fn status_dot(&mut self, ui: &mut Ui) {
        let (colour, text) = match (&self.model.conn, self.model.running) {
            (ConnState::Connected { .. }, true) => (accent_of(ui), "Core running"),
            (ConnState::Connected { .. }, false) => (WARN, "Core stopped"),
            (ConnState::Connecting | ConnState::Launching, _) => (text_faint(), "Connecting"),
            (ConnState::NeedsRuntime, _) => (WARN, "Runtime needed"),
            (ConnState::Restarting(_), _) => (WARN, "Restarting core"),
            _ => (DANGER_TEXT, "Core not connected"),
        };
        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, colour);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, text));
        resp.on_hover_text(text);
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
            ConnState::Restarting(why) => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(accent_of(ui)));
                    ui.label(RichText::new("Restarting the core").size(TEXT_SUBTITLE).color(text_body()));
                });
                if !why.is_empty() {
                    ui.add_space(8.0);
                    ui.label(secondary(&why));
                }
            }
            ConnState::NeedsRuntime => {
                ui.label(RichText::new("Needs .NET 10 Desktop Runtime").size(TEXT_TITLE).color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(secondary("The core runs on Microsoft's free .NET 10 Desktop Runtime (x64). Install downloads it from Microsoft; run it, then press Retry."));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, "Install").clicked() {
                        if let Err(e) = crate::runtime::open_installer_download() {
                            self.say(ui.ctx(), format!("Could not open {}: {e}", crate::runtime::INSTALLER_URL), true);
                        }
                    }
                    if pill_button(ui, "Retry").clicked() {
                        self.core.retry();
                    }
                });
            }
            other => {
                let why = match other {
                    ConnState::Failed(m) => m,
                    _ => "The core is not connected.".into(),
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
        let frame = Frame::new().fill(CHROME).inner_margin(Margin { left: 32, right: 32, top: 8, bottom: 0 });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            self.top_bar(ui);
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
                Page::Settings => self.page_settings(ui),
            }
        });
    }

    /// The window's top-right buttons, laid out from the right.
    fn top_bar(&mut self, ui: &mut Ui) {
        let size = vec2(ui.available_width(), 32.0);
        if self.page != Page::Controllers {
            // the row stays, so page titles do not jump
            ui.allocate_exact_size(size, egui::Sense::hover());
            return;
        }
        ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if refresh_button(ui).clicked() {
                self.core.restart();
            }
            if crate::pages::live_pad::live_button(ui, self.live).clicked() {
                self.live = !self.live;
                crate::pages::live_pad::save_on(&self.data_dir, self.live);
            }
        });
    }

    fn toast_layer(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(t) = &self.toast else { return };
        if now >= t.until {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if t.undo.is_some() {
            if toast_action(ctx, "app", &t.text, "Undo") {
                if let Some(undo) = self.toast.take().and_then(|t| t.undo) {
                    self.run_undo(ctx, undo);
                }
            }
        } else {
            toast(ctx, "app", &t.text, t.is_error);
        }
    }
}

/// A round arrow: restarts the core.
fn refresh_button(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::click());
    let response = response.on_hover_text("Restart the core");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Restart the core"));
    if response.hovered() {
        ui.painter().circle_filled(rect.center(), 16.0, ROW);
    }
    let (c, r) = (rect.center(), 7.0);
    let colour = if response.hovered() { Color32::WHITE } else { text_body() };
    let stroke = egui::Stroke::new(1.5, colour);
    // three quarters of a circle, clockwise from the right, then the head
    let arc: Vec<egui::Pos2> = (0..=24)
        .map(|i| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU * 0.78;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    let end = arc[arc.len() - 1];
    let a = std::f32::consts::TAU * 0.78;
    let along = vec2(-a.sin(), a.cos());
    let out = vec2(a.cos(), a.sin());
    ui.painter().add(egui::Shape::line(arc, stroke));
    ui.painter().add(egui::Shape::convex_polygon(
        vec![end + along * 4.0, end + out * 3.0, end - out * 3.0],
        colour,
        egui::Stroke::NONE,
    ));
    response
}

impl App {
    /// Runs shown or hidden: tray and close requests, and while hidden the
    /// core's events (the ui pass does not run then).
    pub fn background(&mut self, ctx: &egui::Context) {
        if self.shell.tick(ctx) {
            self.keeper.flush(&self.data_dir, None);
        }
        if self.shell.hidden {
            self.pump(ctx);
            self.sync_subscriptions();
        }
    }

    /// One frame of the whole window.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        self.keeper.track(&ctx);
        let now = ctx.input(|i| i.time);
        self.keeper.flush(&self.data_dir, Some(now));
        self.sync_pairs(&ctx);
        self.sync_editor();
        self.sync_subscriptions();
        self.sync_auto();
        if self.page != Page::Controllers {
            self.light = None;
        }
        ui.painter().rect_filled(ui.max_rect(), 0.0, CHROME);
        self.sidebar(ui);
        self.content(ui);
        self.modal_layer(&ctx);
        self.auto_modal(&ctx);
        self.light_layer(&ctx);
        self.toast_layer(&ctx);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.background(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.keeper.flush(&self.data_dir, None);
        self.core.shutdown();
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
        app.live = true;
        let pages = [
            Page::Controllers,
            Page::Profiles,
            Page::ProfileEdit("Xbox".into()),
            Page::Slots,
            Page::Auto,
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
    fn input_is_subscribed_only_while_live_on_the_controllers_page() {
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
        app.live = true;
        frame(&ctx, &mut app, t + 0.1);
        // one per card: the pair's other half is not subscribed
        assert_eq!(app.subscribed, HashSet::from([0, 1, 3, 4, 5]));
        app.page = Page::Settings;
        frame(&ctx, &mut app, t + 0.2);
        assert!(app.subscribed.is_empty());
        app.page = Page::Controllers;
        frame(&ctx, &mut app, t + 0.3);
        assert!(app.subscribed.contains(&0));
        app.live = false;
        frame(&ctx, &mut app, t + 0.4);
        assert!(app.subscribed.is_empty());
    }

    /// The one button at the top right turns live input on and off, and it is remembered.
    #[test]
    fn the_live_button_toggles_all_and_persists() {
        let mut w = Win::new("ds4zima-live-button");
        assert!(!w.app.live);
        // just left of the refresh button
        let button = egui::pos2(w.size.x - 32.0 - 32.0 - w.ctx.global_style().spacing.item_spacing.x - 16.0, 8.0 + 16.0);
        w.click_at(button);
        w.settle();
        assert!(w.app.live && crate::pages::live_pad::load_on(&w.app.data_dir));
        assert!(w.app.subscribed.len() > 1);
        w.click_at(button);
        assert!(!w.app.live && !crate::pages::live_pad::load_on(&w.app.data_dir));
    }

    // ---- Joy-Con link / unlink ----

    /// A window driven frame by frame, with the text it drew, so tests can click it.
    struct Win {
        ctx: egui::Context,
        app: App,
        t: f64,
        size: egui::Vec2,
        texts: Vec<(String, egui::Pos2)>,
    }

    fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }

    impl Win {
        fn new(dir: &str) -> Win {
            let d = std::env::temp_dir().join(dir);
            let _ = std::fs::remove_dir_all(&d);
            let (ctx, app) = app(dir);
            let mut w = Win { ctx, app, t: 0.0, size: vec2(1180.0, 1800.0), texts: vec![] };
            for _ in 0..200 {
                std::thread::sleep(Duration::from_millis(5));
                w.frame(vec![]);
                if w.app.model.have_snapshot {
                    break;
                }
            }
            w.settle();
            w
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.t += 0.05;
            let input = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
            self.texts.clear();
            for s in &out.shapes {
                texts(&s.shape, &mut self.texts);
            }
        }

        /// Lets the mock answer and the animations finish.
        fn settle(&mut self) {
            for _ in 0..12 {
                std::thread::sleep(Duration::from_millis(8));
                self.frame(vec![]);
            }
        }

        fn count(&self, text: &str) -> usize {
            self.texts.iter().filter(|(t, _)| t == text).count()
        }

        /// Nothing drawn runs past the right edge of the window.
        fn fits(&self) {
            for (t, p) in &self.texts {
                assert!(p.x < self.size.x, "{t:?} is off screen at {p:?}");
            }
        }

        fn find(&self, text: &str) -> egui::Pos2 {
            self.texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text:?} on screen")).1
        }

        fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
        }

        fn click_at(&mut self, p: egui::Pos2) {
            self.frame(vec![egui::Event::PointerMoved(p)]);
            self.frame(vec![Win::button(p, true)]);
            self.frame(vec![Win::button(p, false)]);
            self.frame(vec![]);
        }

        fn click(&mut self, text: &str) {
            let p = self.find(text);
            self.click_at(p);
        }

        fn linked(&self, i: u32) -> Option<u32> {
            self.app.model.controller(i).and_then(|c| c.joy_con.as_ref()).and_then(|j| j.partner)
        }
    }

    #[test]
    fn no_start_or_stop_buttons_and_refresh_restarts() {
        let mut w = Win::new("ds4zima-refresh");
        assert_eq!((w.count("Start"), w.count("Stop")), (0, 0));
        let (cmd_tx, cmd_rx) = channel();
        let (_ev_tx, ev_rx) = channel();
        w.app.core = Core::from_parts(cmd_tx, ev_rx);
        // top right: window margin, then half the button
        w.click_at(egui::pos2(w.size.x - 32.0 - 16.0, 8.0 + 16.0));
        assert!(cmd_rx.try_iter().any(|c| matches!(c, crate::core::Cmd::Restart)));
    }

    #[test]
    fn top_buttons_belong_to_the_controllers_page() {
        let mut w = Win::new("ds4zima-topbar");
        let button = egui::pos2(w.size.x - 32.0 - 32.0 - w.ctx.global_style().spacing.item_spacing.x - 16.0, 8.0 + 16.0);
        w.app.page = Page::Settings;
        w.settle();
        w.click_at(button);
        assert!(!w.app.live);
    }

    /// The live view's lightbar opens the picker, which changes the profile.
    #[test]
    fn clicking_the_lightbar_picks_a_colour_for_the_profile() {
        let mut w = Win::new("ds4zima-light");
        w.app.live = true;
        w.settle();
        let bar = w.ctx.read_response(egui::Id::unique(("lightbar", 0u32, 0usize))).expect("light bar").rect;
        w.click_at(bar.center());
        w.settle();
        assert_eq!(w.count("Lightbar colour"), 1);
        assert_eq!(w.app.light.as_ref().unwrap().profile, "Default");
        // the wheel: the middle is white
        let wheel = w.ctx.read_response(egui::Id::unique("light-wheel")).expect("wheel").rect.center();
        w.click_at(wheel);
        w.settle();
        let white = w.app.model.controller(0).unwrap().color.clone().unwrap();
        assert!(white.starts_with("#F") && white.ends_with("FF") || white == "#FFFFFF", "{white}");
        w.click("Done");
        w.settle();
        assert!(w.app.light.is_none());
        // open again: it starts from the profile's colour, and Cancel puts it back
        w.click_at(w.ctx.read_response(egui::Id::unique(("lightbar", 0u32, 0usize))).unwrap().rect.center());
        w.settle();
        assert_eq!(crate::pages::editor::widgets::hex(w.app.light.as_ref().unwrap().hsv.rgb()), white);
        w.click_at(wheel + vec2(100.0, 0.0));
        w.settle();
        assert_ne!(w.app.model.controller(0).unwrap().color.as_deref(), Some(white.as_str()));
        w.click("Cancel");
        w.settle();
        assert!(w.app.light.is_none());
        w.click_at(w.ctx.read_response(egui::Id::unique(("lightbar", 0u32, 0usize))).unwrap().rect.center());
        w.settle();
        assert_eq!(crate::pages::editor::widgets::hex(w.app.light.as_ref().unwrap().hsv.rgb()), white);
    }

    /// Clicks inside the picker stay in it, also after it was once closed by
    /// clicking beside it.
    #[test]
    fn only_a_click_beside_the_picker_closes_it() {
        let mut w = Win::new("ds4zima-light-outside");
        w.size = vec2(1180.0, 760.0);
        w.app.live = true;
        w.settle();
        let beside = egui::pos2(40.0, 700.0);
        for round in 0..3 {
            // the pad tilts with the mock's motion, so find the bar each time
            let bar = w.ctx.read_response(egui::Id::unique(("lightbar", 0u32, 0usize))).expect("light bar").rect.center();
            w.click_at(bar);
            w.settle();
            assert!(w.app.light.is_some(), "round {round}: opened and stayed open");
            let at = |w: &Win, id: &str| w.ctx.read_response(egui::Id::unique(id)).expect("in the picker").rect;
            let wheel = at(&w, "light-wheel").center();
            let hue = at(&w, "light-hue");
            // on top: nothing is over the card's own widgets
            for p in [wheel, hue.center()] {
                let top = w.ctx.layer_id_at(p).expect("a layer");
                assert_eq!(top.id, egui::Id::unique(("lightbar", "card")), "round {round}");
            }
            w.click_at(wheel + vec2(60.0, 0.0));
            // drag the hue from one third to the right end
            let from = egui::pos2(hue.left() + hue.width() / 3.0, hue.center().y);
            let to = egui::pos2(hue.right() + 40.0, hue.center().y);
            w.frame(vec![egui::Event::PointerMoved(from)]);
            w.frame(vec![Win::button(from, true)]);
            w.frame(vec![egui::Event::PointerMoved(to)]);
            w.frame(vec![Win::button(to, false)]);
            assert_eq!(w.app.light.as_ref().expect("still open").hsv.h, 1.0);
            w.click("Lightbar colour");
            w.click("Brightness");
            w.settle();
            assert!(w.app.light.is_some(), "round {round}: inside clicks keep it");
            if round < 2 {
                w.click_at(beside);
            } else {
                w.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            }
            w.settle();
            assert!(w.app.light.is_none(), "round {round}: closed");
        }
    }

    /// The same for the other cards over a backdrop.
    #[test]
    fn a_dialog_stays_on_top_after_closing_it_from_outside() {
        let mut w = Win::new("ds4zima-modal-outside");
        w.size = vec2(1180.0, 760.0);
        w.app.page = Page::Auto;
        w.settle();
        for round in 0..2 {
            w.click("Add program");
            w.settle();
            assert!(w.app.auto.edit.is_some(), "round {round}");
            // open a drop-down, then click beside: only the drop-down closes
            w.click("Keep current");
            w.settle();
            w.click_at(egui::pos2(20.0, 740.0));
            w.settle();
            assert!(w.app.auto.edit.is_some(), "round {round}: the card stays");
            w.click("Cancel");
            w.settle();
            assert!(w.app.auto.edit.is_none(), "round {round}: its button works");
            w.click("Add program");
            w.settle();
            w.click_at(egui::pos2(20.0, 740.0));
            w.settle();
            assert!(w.app.auto.edit.is_none(), "round {round}: closed from outside");
        }
    }

    #[test]
    fn auto_profile_rules_are_added_and_removed() {
        let mut w = Win::new("ds4zima-auto");
        w.app.page = Page::Auto;
        w.settle();
        assert_eq!(w.count("ForzaHorizon5.exe"), 1);
        assert_eq!(w.count("All controllers: Racing"), 1);
        for _ in 0..2 {
            w.click("Remove");
            w.click("Confirm remove");
            w.settle();
        }
        assert_eq!(w.count("No programs yet"), 1);
        w.click("Add program");
        w.settle();
        w.app.auto.edit.as_mut().unwrap().1.path = r"C:\x\game.exe".into();
        w.settle();
        // a profile for controller 1, picked from the drop-down
        w.click("Keep current");
        w.settle();
        w.click("Xbox");
        w.settle();
        w.click("Save");
        w.settle();
        assert_eq!(w.count("Controller 1: Xbox"), 1);
        // it came from the core: a fresh visit shows it again
        w.app.page = Page::Controllers;
        w.settle();
        w.app.page = Page::Auto;
        w.settle();
        assert_eq!(w.count("game.exe"), 1);
    }

    #[test]
    fn the_log_folds_open_at_the_bottom_of_settings() {
        let mut w = Win::new("ds4zima-log-section");
        w.app.page = Page::Settings;
        w.settle();
        assert_eq!(w.count("Copy all"), 0);
        w.click("Log");
        w.settle();
        assert_eq!(w.count("Copy all"), 1);
    }

    #[test]
    fn hidden_in_the_tray_takes_no_live_input() {
        let mut w = Win::new("ds4zima-hidden");
        w.app.live = true;
        w.settle();
        assert!(w.app.subscribed.contains(&0));
        w.app.shell.hidden = true;
        w.app.background(&w.ctx.clone());
        assert!(w.app.subscribed.is_empty());
    }

    #[test]
    fn missing_runtime_offers_install_and_retry() {
        let mut w = Win::new("ds4zima-needs-runtime");
        w.app.model.set_state(ConnState::NeedsRuntime);
        w.frame(vec![]);
        w.frame(vec![]);
        for text in ["Needs .NET 10 Desktop Runtime", "Install", "Retry"] {
            assert_eq!(w.count(text), 1, "{text}");
        }
        w.fits();
    }

    #[test]
    fn unlink_click_splits_at_once_and_undo_relinks() {
        let mut w = Win::new("ds4zima-joy-1");
        assert_eq!(w.count("Joy-Con pair"), 1);
        w.click("Unlink");
        assert_eq!(w.linked(1), None);
        assert!(!w.app.joy.fx.is_empty(), "the split is animating");
        w.settle();
        assert!(w.app.joy.fx.is_empty());
        assert_eq!(w.count("Joy-Con pair"), 0);
        assert_eq!(w.count("Joy-Cons unlinked."), 1);
        w.click("Undo");
        w.settle();
        assert_eq!((w.linked(1), w.linked(2)), (Some(2), Some(1)));
        assert!(w.app.model.controller(1).unwrap().joy_con.as_ref().unwrap().owner);
        assert_eq!(w.count("Joy-Con pair"), 1);
    }

    #[test]
    fn link_with_one_candidate_is_one_click() {
        let mut w = Win::new("ds4zima-joy-2");
        w.click("Link");
        assert!(w.app.joy.picker.is_none());
        assert_eq!(w.linked(4), Some(5));
        w.settle();
        assert_eq!(w.count("Joy-Con pair"), 2);
        w.click("Undo");
        w.settle();
        assert_eq!(w.linked(4), None);
    }

    #[test]
    fn a_gyro_calibration_shows_keep_still_and_a_failed_one_says_moved() {
        use crate::protocol::GyroState;
        let mut w = Win::new("ds4zima-gyro");
        let (cmd_tx, _cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        w.app.core = Core::from_parts(cmd_tx, ev_rx);
        for (state, keep, again) in [(GyroState::Calibrating, 1, 0), (GyroState::Failed, 0, 1), (GyroState::Done, 0, 0)] {
            ev_tx.send(CoreEvent::Msg(Event::GyroCalibration { slot: 0, state, progress: 0.5 })).unwrap();
            w.frame(vec![]);
            w.frame(vec![]);
            assert_eq!((w.count("Keep still"), w.count("Moved: try again")), (keep, again), "{state:?}");
            w.fits();
        }
    }

    #[test]
    fn link_with_several_candidates_opens_the_picker() {
        let mut w = Win::new("ds4zima-joy-3");
        w.click("Unlink"); // now two left and two right Joy-Cons are free
        w.settle();
        w.click("Link"); // the first left one (index 1)
        let p = w.app.joy.picker.clone().expect("picker");
        assert_eq!(p.candidates, vec![2, 5]);
        assert_eq!(w.linked(1), None);
        w.frame(vec![]);
        let row = w.find("Joy-Con (R) (R)");
        w.frame(vec![egui::Event::PointerMoved(row)]);
        w.frame(vec![]);
        assert!(!w.app.joy.identify.allow(2, w.t, 1.0), "hovering identified it");
        w.click_at(row);
        assert!(w.app.joy.picker.is_none());
        assert_eq!(w.linked(1), Some(2));
    }

    #[test]
    fn dragging_one_card_onto_the_other_links_them() {
        let mut w = Win::new("ds4zima-joy-4");
        let grip = |w: &Win, i: u32| w.ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("joy-grip", i)))).expect("card");
        let (from, to) = (grip(&w, 4).center_bottom() - vec2(0.0, 6.0), grip(&w, 5).center());
        w.frame(vec![egui::Event::PointerMoved(from)]);
        w.frame(vec![Win::button(from, true)]);
        w.frame(vec![egui::Event::PointerMoved(from + vec2(0.0, 30.0))]);
        w.frame(vec![egui::Event::PointerMoved(to)]);
        assert_eq!(egui::DragAndDrop::payload::<u32>(&w.ctx).map(|i| *i), Some(4));
        w.frame(vec![Win::button(to, false)]);
        w.frame(vec![]);
        assert_eq!(w.linked(5), Some(4), "the card dropped on owns the pair");
        assert!(w.app.model.controller(5).unwrap().joy_con.as_ref().unwrap().owner);
    }

    #[test]
    fn gestures_and_core_errors_become_toasts() {
        let mut w = Win::new("ds4zima-joy-5");
        let (cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        w.app.core = Core::from_parts(cmd_tx, ev_rx);
        ev_tx.send(CoreEvent::Msg(Event::JoyconGesture { kind: GestureKind::Unlinked, indices: vec![1, 2] })).unwrap();
        w.frame(vec![]);
        assert_eq!(w.app.toast.as_ref().unwrap().undo, Some(Undo::Link { index: 1, partner: 2 }));
        // a refused link is put back and explained in a toast
        w.app.joycon_link(&w.ctx.clone(), 4, 5, true);
        let Ok(crate::core::Cmd::Send(id, _)) = cmd_rx.try_recv() else { panic!("nothing sent") };
        assert_eq!(w.linked(4), Some(5));
        ev_tx.send(CoreEvent::Msg(Event::Err { id, code: "invalid".into(), msg: "No luck.".into(), candidates: vec![] })).unwrap();
        w.frame(vec![]);
        assert_eq!(w.linked(4), None);
        let t = w.app.toast.as_ref().unwrap();
        assert!(t.is_error && t.undo.is_none() && t.text == "No luck.");
        assert!(w.app.modal.is_none());
    }

    #[test]
    fn hold_toggle_and_the_sideways_diagram() {
        let mut w = Win::new("ds4zima-joy-6");
        w.fits();
        assert_eq!(w.count("Buttons"), 1); // the right one starts sideways
        w.click("Sideways"); // the left one
        w.settle();
        assert_eq!(w.app.model.controller(4).unwrap().joy_con.as_ref().unwrap().hold, Hold::Horizontal);
        assert_eq!(w.count("Buttons"), 2);
    }

    #[test]
    fn controllers_page_draws_in_each_joycon_state() {
        let mut w = Win::new("ds4zima-joy-7");
        assert_eq!(w.count("Got it"), 0); // a pair exists
        w.click("Unlink");
        w.settle();
        w.click("Got it");
        assert_eq!(w.count("Got it"), 0);
        assert!(crate::joycon::JoyUi::new(&w.app.data_dir).hint_dismissed);
        // narrow window, live input open, mid-animation
        w.size = vec2(720.0, 1800.0);
        w.settle();
        w.fits();
        w.app.live = true;
        w.settle();
        w.click("Link");
        w.settle();
        // only left Joy-Cons left: no Link button, a plain instruction instead
        w.app.model.controllers.retain(|c| c.joy_con.as_ref().is_none_or(|j| j.side == crate::protocol::Side::L && !j.linked));
        crate::model::refresh_can_link(&mut w.app.model.controllers);
        w.app.live = false;
        w.settle();
        w.fits();
        assert_eq!(w.count("Link"), 0);
        assert!(w.count("Turn on a right Joy-Con to link") > 0);
    }

    #[test]
    fn a_switched_off_controller_can_be_turned_on_from_its_card() {
        let mut w = Win::new("ds4zima-blocked-1");
        assert_eq!(w.count("DualSense found, but DualSense support is off"), 1);
        w.fits();
        w.click("Turn on");
        w.settle();
        assert_eq!(w.count("DualSense found, but DualSense support is off"), 0);
        assert!(w.app.model.support["DualSense"]);
        assert!(w.app.model.controller(6).is_some());
    }

    #[test]
    fn the_blocked_card_replaces_the_empty_list_message() {
        let mut w = Win::new("ds4zima-blocked-2");
        w.app.model.controllers.clear();
        w.frame(vec![]);
        w.frame(vec![]);
        assert_eq!(w.count("Turn on"), 1);
        assert_eq!(w.count("No controllers yet"), 0);
        w.app.model.blocked.clear();
        w.frame(vec![]);
        w.frame(vec![]);
        assert_eq!(w.count("Turn on"), 0);
        assert_eq!(w.count("No controllers yet"), 1);
    }

    #[test]
    fn controller_types_are_listed_and_switchable() {
        let mut w = Win::new("ds4zima-types");
        w.app.page = Page::Settings;
        w.settle();
        assert_eq!(w.count("Controller types"), 1);
        for (_, label, _) in crate::protocol::FAMILIES {
            assert!(w.count(label) >= 1, "{label}");
        }
        w.fits();
        // the switch sits at the right end of its row: window margin, card
        // padding, then half a switch
        let y = w.find("DualShock 3").y;
        let x = w.size.x - 32.0 - 16.0 - 20.0;
        w.click_at(egui::pos2(x, y));
        w.settle();
        assert!(w.app.model.support["DS3"]);
    }

    #[test]
    fn pairing_setting_is_sent() {
        let mut w = Win::new("ds4zima-joy-8");
        w.app.page = Page::Settings;
        w.settle();
        w.click("Only when I link them");
        w.settle();
        assert_eq!(w.app.model.settings["joyConPairing"], serde_json::json!("manual"));
        assert_eq!(w.count("Joy con pairing"), 0);
    }
}
