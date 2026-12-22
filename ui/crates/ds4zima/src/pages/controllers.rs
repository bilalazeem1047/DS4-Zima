use super::input_strip::input_strip;
use super::joycon_art::{face_diagram, joycon_art, paint_chain, paint_hold_glyph, paint_side_chip, shell_colour, side_letter, Art};
use crate::app::App;
use crate::joycon::{can_drop, hold_label, show_tip, Fx};
use crate::model::CardGroup;
use crate::protocol::{family_label, Conn, Controller, Hold, Req};
use eframe::egui::{self, vec2, Align, Align2, Color32, FontId, Id, Layout, Order, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui};
use zima_ui::{theme::*, *};

/// How long a pair takes to join or split on screen.
const FX_SECS: f32 = 0.3;
const CARD_GAP: f32 = 16.0;

/// One entry of the page: a card, or two cards joining or splitting.
enum Item {
    Card(CardGroup),
    Fx { top: Controller, bottom: Controller, fx: Fx },
}

impl App {
    pub(crate) fn page_controllers(&mut self, ui: &mut Ui) {
        page_title(ui, "Controllers");
        ui.add_space(24.0);
        let cards = self.model.cards();
        if cards.is_empty() && !self.model.blocked.is_empty() {
            self.blocked_cards(ui);
            return;
        }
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
        if show_tip(&self.model, self.joy.hint_dismissed) {
            self.joycon_tip(ui);
            ui.add_space(CARD_GAP);
        }
        let items = self.items(&cards);
        let ctx = ui.ctx().clone();
        let dragging = egui::DragAndDrop::payload::<u32>(&ctx).map(|i| *i);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.blocked_cards(ui);
            for item in &items {
                match item {
                    Item::Card(g) => {
                        self.controller_card(ui, g, dragging, false);
                    }
                    Item::Fx { top, bottom, fx } => self.fx_cards(ui, top, bottom, *fx),
                }
                ui.add_space(CARD_GAP);
            }
            ui.add_space(8.0);
        });
        if let Some(d) = dragging {
            self.drag_ghost(&ctx, d);
        }
        self.picker_layer(&ctx);
    }

    /// One card per switched-off family that has a controller connected.
    fn blocked_cards(&mut self, ui: &mut Ui) {
        let mut shown: Vec<String> = vec![];
        let mut turn_on = None;
        for b in &self.model.blocked {
            if shown.contains(&b.family) {
                continue;
            }
            shown.push(b.family.clone());
            let label = family_label(&b.family);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                let title = format!("{} found, but {label} support is off", b.name);
                ui.add(egui::Label::new(RichText::new(title).size(TEXT_TITLE).color(Color32::WHITE)).wrap());
                ui.add_space(4.0);
                let how = match b.conn {
                    Conn::BT => "over Bluetooth",
                    Conn::USB => "over USB",
                    Conn::SONYWA => "through the Sony adapter",
                    Conn::Other => "to this PC",
                };
                ui.add(egui::Label::new(secondary(&format!("It is connected {how}. Turn support on to use it."))).wrap());
                ui.add_space(12.0);
                if accent_button(ui, "Turn on").clicked() {
                    turn_on = Some(b.family.clone());
                }
            });
            ui.add_space(CARD_GAP);
        }
        if let Some(family) = turn_on {
            self.send(Req::DeviceSupportSet { family, enabled: true });
        }
    }

    /// The cards to show, with a pair that is joining or splitting turned into an animation.
    fn items(&mut self, cards: &[CardGroup]) -> Vec<Item> {
        let mut out = vec![];
        let mut skip: Vec<u32> = vec![];
        for g in cards {
            if skip.contains(&g.main.index) {
                continue;
            }
            let fx = self.joy.fx.iter().copied().find(|f| match (&g.other, f.split) {
                (Some(o), false) => (f.a, f.b) == (g.main.index.min(o.index), g.main.index.max(o.index)),
                (None, true) => g.main.index == f.a || g.main.index == f.b,
                _ => false,
            });
            match (fx, &g.other) {
                (Some(fx), Some(o)) => out.push(Item::Fx { top: g.main.clone(), bottom: o.clone(), fx }),
                (Some(fx), None) => {
                    let mate = if g.main.index == fx.a { fx.b } else { fx.a };
                    match cards.iter().find(|c| c.main.index == mate && c.other.is_none()) {
                        Some(m) => {
                            skip.push(mate);
                            let (top, bottom) = if g.main.index == fx.a { (g.main.clone(), m.main.clone()) } else { (m.main.clone(), g.main.clone()) };
                            out.push(Item::Fx { top, bottom, fx });
                        }
                        None => out.push(Item::Card(g.clone())),
                    }
                }
                _ => out.push(Item::Card(g.clone())),
            }
        }
        out
    }

    /// Two cards sliding apart (split) or together (join), with the accent link between them.
    fn fx_cards(&mut self, ui: &mut Ui, top: &Controller, bottom: &Controller, fx: Fx) {
        let t = ui.ctx().animate_value_with_time(fx.id(), 1.0, FX_SECS);
        // still drawn this frame; the settled cards take over on the next
        ui.ctx().request_repaint();
        if t >= 1.0 {
            self.joy.fx.retain(|f| *f != fx);
        }
        let s = if fx.split { t } else { 1.0 - t };
        let a = self.controller_card(ui, &CardGroup { main: top.clone(), other: None }, None, true);
        ui.add_space(CARD_GAP * s);
        let y0 = a.bottom();
        let b = ui
            .scope(|ui| {
                if fx.split {
                    ui.multiply_opacity(0.3 + 0.7 * t);
                }
                self.controller_card(ui, &CardGroup { main: bottom.clone(), other: None }, None, true)
            })
            .inner;
        let gap = Rect::from_min_max(egui::pos2(a.left() + 16.0 + 30.0, y0), egui::pos2(a.left() + 16.0 + 34.0, b.top()));
        if gap.height() > 0.5 {
            ui.painter().rect_filled(gap, 2.0, accent_of(ui).gamma_multiply(1.0 - s));
        }
    }

    fn joycon_tip(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(ROW).corner_radius(radius(R_MENU)).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let text = secondary("Tip: press L on one Joy-Con and R on the other to link them, or hold SL+SR for 2 s to split a pair.");
                let w = (ui.available_width() - 96.0).max(120.0);
                ui.allocate_ui(vec2(w, 0.0), |ui| ui.add(egui::Label::new(text).wrap()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill_button(ui, "Got it").clicked() {
                        self.joy.dismiss_hint();
                    }
                });
            });
        });
    }

    /// A faded Joy-Con under the pointer while one is being dragged.
    fn drag_ghost(&self, ctx: &egui::Context, index: u32) {
        let Some(c) = self.model.controller(index) else { return };
        let Some(side) = c.joy_con.as_ref().map(|j| j.side) else { return };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(pos) = ctx.pointer_latest_pos() {
            let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::unique("joy-ghost")));
            paint_side_chip(&p, pos + vec2(14.0, 14.0), side, shell_colour(c, side).gamma_multiply(0.85));
        }
    }

    /// Draws one card; returns its rectangle. `frozen` cards (mid-animation) have no buttons.
    fn controller_card(&mut self, ui: &mut Ui, g: &CardGroup, dragging: Option<u32>, frozen: bool) -> Rect {
        let c = g.main.clone();
        let o = g.owner().clone();
        let expanded = self.expanded.contains(&o.index);
        let profiles = self.model.profiles.clone();
        let joy = c.joy_con.clone();
        let standalone = !frozen && g.is_standalone_joycon();
        let ctx = ui.ctx().clone();
        // The whole card is the drag grip. It is registered before the content, with
        // last frame's rectangle, so the buttons on top of it keep their clicks.
        let grip_id = Id::unique(("joy-grip", c.index));
        let grip = standalone && joy.as_ref().is_some_and(|j| j.can_link);
        if grip {
            if let Some(last) = ctx.data(|d| d.get_temp::<Rect>(grip_id)) {
                let r = ui.interact(last, grip_id, Sense::drag());
                r.dnd_set_drag_payload(c.index);
                if r.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }
            }
        }
        let resp = card(ui, |ui| {
            if grip {
                // selectable text would swallow the drag
                ui.style_mut().interaction.selectable_labels = false;
            }
            let narrow = ui.available_width() < 640.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                if let Some(j) = &joy {
                    let art = match &g.other {
                        Some(r) => Art::Pair { l: &c, r },
                        None => Art::Single { c: &c, side: j.side, sideways: j.hold == Hold::Horizontal },
                    };
                    joycon_art(ui, art, if dragging == Some(c.index) { 0.45 } else { 1.0 });
                }
                ui.vertical(|ui| {
                    let title = if g.is_pair() && g.other.is_some() { "Joy-Con pair".to_owned() } else { c.name.clone() };
                    ui.label(RichText::new(title).size(TEXT_TITLE).color(Color32::WHITE));
                    let sub = match (&g.other, &joy) {
                        (Some(r), _) => format!("{} + {}", c.name, r.name),
                        (None, Some(j)) => format!("{} Joy-Con on its own", cap(j.side.word())),
                        _ => c.kind.label().to_owned(),
                    };
                    ui.label(caption(&sub));
                });
                if !frozen && !narrow {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.card_actions(ui, g));
                }
            });
            if !frozen && narrow {
                ui.add_space(8.0);
                ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.card_actions(ui, g)));
            }
            ui.add_space(16.0);
            ui.with_layout(Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
                fact(ui, 104.0, "Connection", |ui| {
                    ui.label(RichText::new(conn_short(c.conn)).size(TEXT_LABEL).color(text_body()));
                });
                fact(ui, 176.0, "Battery", |ui| battery_fact(ui, &c, g.other.as_ref()));
                fact(ui, 184.0, "Profile", |ui| {
                    if frozen {
                        ui.label(RichText::new(&o.profile).size(TEXT_LABEL).color(text_body()));
                    } else if let Some(i) = dropdown(ui, ("profile", o.index), &o.profile, &profiles, 184.0) {
                        let name = profiles[i].clone();
                        self.send(Req::SetProfile { index: o.index, profile: name.clone() });
                        if let Some(m) = self.model.controllers.iter_mut().find(|m| m.index == o.index) {
                            m.profile = name;
                        }
                    }
                });
                fact(ui, 152.0, "Output", |ui| {
                    let text = match o.output_slot {
                        Some(s) => format!("{} (slot {s})", o.output_type.label()),
                        None => "No output".to_owned(),
                    };
                    ui.label(RichText::new(text).size(TEXT_LABEL).color(text_body()));
                });
                fact(ui, 128.0, "Signal", |ui| match self.model.links.get(&o.index) {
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
            if let Some(j) = joy.as_ref().filter(|j| !j.linked) {
                ui.add_space(16.0);
                self.hold_row(ui, c.index, j.hold, frozen);
            }
            if expanded && !frozen {
                ui.add_space(16.0);
                input_strip(ui, self.model.inputs.get(&o.index), g.is_pair());
            }
        });
        let rect = resp.response.rect;
        ctx.data_mut(|d| d.insert_temp(grip_id, rect));
        if standalone {
            self.drop_target(ui, rect, c.index, dragging);
        }
        rect
    }

    /// How a Joy-Con on its own is held, with what that does to its buttons.
    fn hold_row(&mut self, ui: &mut Ui, index: u32, hold: Hold, frozen: bool) {
        let sideways = hold == Hold::Horizontal;
        ui.horizontal(|ui| {
            ui.label(caption("Hold"));
            let glyph = |p: &egui::Painter, at: egui::Pos2, col: Color32, i: usize| paint_hold_glyph(p, at, col, i == 1);
            ui.add_enabled_ui(!frozen, |ui| {
                let labels = [hold_label(Hold::Vertical), hold_label(Hold::Horizontal)];
                if let Some(i) = segmented(ui, &labels, usize::from(sideways), Some(&glyph)) {
                    self.joycon_set_hold(index, if i == 1 { Hold::Horizontal } else { Hold::Vertical });
                }
            });
            if sideways {
                ui.add_space(16.0);
                ui.label(caption("Buttons"));
                face_diagram(ui);
            }
        });
    }

    /// The pills at the top right of a card (laid out right to left).
    fn card_actions(&mut self, ui: &mut Ui, g: &CardGroup) {
        let c = &g.main;
        let owner = g.owner().index;
        let ctx = ui.ctx().clone();
        if pill_button(ui, "Disconnect").clicked() {
            self.send(Req::ControllerDisconnect { index: c.index });
            if let Some(r) = &g.other {
                self.send(Req::ControllerDisconnect { index: r.index });
            }
        }
        if pill_button(ui, "Identify").clicked() {
            self.send(Req::ControllerIdentify { index: c.index });
            if let Some(r) = &g.other {
                self.send(Req::ControllerIdentify { index: r.index });
            }
        }
        let expanded = self.expanded.contains(&owner);
        if pill_choice(ui, if expanded { "Hide input" } else { "Live input" }, expanded).clicked() {
            if expanded {
                self.expanded.remove(&owner);
            } else {
                self.expanded.insert(owner);
            }
        }
        let Some(j) = &c.joy_con else { return };
        if j.linked {
            let r = pill_icon(ui, "Unlink", false, |p, at, col| paint_chain(p, at, true, col));
            if r.on_hover_text("Split into two controllers").clicked() {
                self.joycon_unlink(&ctx, c.index, true);
            }
        } else if j.can_link {
            let r = pill_icon(ui, "Link", true, |p, at, col| paint_chain(p, at, false, col));
            if let Some(p) = self.joy.picker.as_mut().filter(|p| p.index == c.index) {
                // follow the button when the page scrolls
                p.anchor = r.rect.right_bottom();
                self.joy.last_anchor = p.anchor;
            }
            if r.clone().on_hover_text("Join with the other half to make one controller").clicked() {
                self.joycon_start_link(&ctx, c.index, r.rect.right_bottom());
            }
        } else {
            ui.label(caption(&format!("Turn on a {} Joy-Con to link", j.side.other().word())));
        }
    }

    /// Outlines a card a Joy-Con can be dropped on, and links on drop.
    fn drop_target(&mut self, ui: &mut Ui, rect: Rect, target: u32, dragging: Option<u32>) {
        let Some(d) = dragging else { return };
        if !can_drop(&self.model, d, target) {
            return;
        }
        let ctx = ui.ctx().clone();
        let over = ui.rect_contains_pointer(rect);
        let a = accent_of(ui);
        let stroke = if over { Stroke::new(2.0, a) } else { Stroke::new(1.0, a.gamma_multiply(0.45)) };
        ui.painter().rect_stroke(rect, radius(R_CARD), stroke, StrokeKind::Inside);
        if over && ctx.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(&ctx);
            // the card that was dropped on keeps its profile and pad
            self.joycon_link(&ctx, target, d, true);
        }
    }

    /// The small card under the Link button when several Joy-Cons could be the partner.
    fn picker_layer(&mut self, ctx: &egui::Context) {
        let Some(pk) = self.joy.picker.clone() else { return };
        let rows: Vec<Controller> = pk.candidates.iter().filter_map(|i| self.model.controller(*i)).filter(|c| c.joy_con.as_ref().is_some_and(|j| !j.linked)).cloned().collect();
        let still_free = self.model.controller(pk.index).and_then(|c| c.joy_con.as_ref()).is_some_and(|j| !j.linked);
        if rows.is_empty() || !still_free {
            self.joy.picker = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let mut choose = None;
        let area = egui::Area::new(Id::unique("joy-picker")).order(Order::Foreground).pivot(Align2::RIGHT_TOP).fixed_pos(pk.anchor + vec2(0.0, 6.0)).show(ctx, |ui| {
            egui::Frame::new().fill(MENU).corner_radius(radius(R_MENU)).stroke(edge()).shadow(ui.visuals().popup_shadow).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(caption("Link with which one? Hover to find it."));
                ui.add_space(4.0);
                for c in &rows {
                    let Some(j) = &c.joy_con else { continue };
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, radius(R_CONTROL), white(BUTTON_HOT_ALPHA));
                        if self.joy.identify.allow(c.index, now, 1.0) {
                            self.core.send(Req::ControllerIdentify { index: c.index });
                        }
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1000));
                    }
                    let mid = rect.left_center();
                    paint_side_chip(ui.painter(), mid + vec2(20.0, 0.0), j.side, shell_colour(c, j.side));
                    ui.painter().text(mid + vec2(40.0, -9.0), Align2::LEFT_CENTER, format!("{} ({})", c.name, side_letter(j.side)), FontId::proportional(TEXT_LABEL), text_body());
                    let slot = c.output_slot.map_or("No player slot".to_owned(), |s| format!("Player {s}"));
                    ui.painter().text(mid + vec2(40.0, 10.0), Align2::LEFT_CENTER, slot, FontId::proportional(TEXT_NOTE), text_faint());
                    let b = Rect::from_center_size(egui::pos2(rect.right() - 64.0, rect.center().y), vec2(28.0, 16.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| {
                        battery(ui, c.battery, c.charging);
                    });
                    ui.painter().text(egui::pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, format!("{}%", c.battery), FontId::proportional(TEXT_NOTE), text_body());
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        choose = Some(c.index);
                    }
                }
            });
        });
        if let Some(partner) = choose {
            self.joycon_link(ctx, pk.index, partner, true);
            return;
        }
        let clicked_away = ctx.input(|i| i.pointer.any_click()) && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p));
        let fresh = self.joy.picker.as_mut().map(|p| std::mem::replace(&mut p.fresh, false)).unwrap_or(false);
        if !fresh && (clicked_away || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.joy.picker = None;
        }
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn fact(ui: &mut Ui, width: f32, label: &str, add: impl FnOnce(&mut Ui)) {
    // a size known up front, so a narrow window wraps the row instead of widening the card
    ui.allocate_ui_with_layout(vec2(width, 52.0), Layout::top_down(Align::Min), |ui| {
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
