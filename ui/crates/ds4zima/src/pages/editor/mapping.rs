//! Mapping: the controller drawing (or a searchable list) and the card that
//! assigns the selected control.
use super::diagram;
use super::widgets::*;
use super::Editor;
use crate::controls::*;
use crate::profile_xml::{Binding, Layer};
use eframe::egui::{self, vec2, Event, RichText, ScrollArea, Sense, Ui};
use zima_ui::{theme::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Diagram,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Controller,
    Keyboard,
    Mouse,
    Macro,
    Unbound,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Controller, Tab::Keyboard, Tab::Mouse, Tab::Macro, Tab::Unbound];
    #[cfg(test)]
    pub const ALL_FOR_TEST: [Tab; 5] = Self::ALL;
    fn label(self) -> &'static str {
        match self {
            Tab::Controller => "Controller",
            Tab::Keyboard => "Keyboard",
            Tab::Mouse => "Mouse",
            Tab::Macro => "Macro",
            Tab::Unbound => "Unbound",
        }
    }
    pub fn of(b: &Binding) -> Tab {
        match b {
            Binding::Default => Tab::Controller,
            Binding::Button(s) if is_mouse_target(s) => Tab::Mouse,
            Binding::Button(_) => Tab::Controller,
            Binding::Key { .. } => Tab::Keyboard,
            Binding::Macro(_) => Tab::Macro,
            Binding::Unbound => Tab::Unbound,
        }
    }
}

pub struct MapState {
    pub layer: Layer,
    pub view: View,
    pub selected: Option<&'static str>,
    pub tab: Tab,
    pub search: String,
    /// Waiting for the next key press.
    pub capturing: bool,
}

impl Default for MapState {
    fn default() -> Self {
        MapState { layer: Layer::Normal, view: View::Diagram, selected: None, tab: Tab::Controller, search: String::new(), capturing: false }
    }
}

impl MapState {
    pub fn select(&mut self, doc: &crate::profile_xml::ProfileDoc, control: &'static str) {
        self.selected = Some(control);
        self.capturing = false;
        self.tab = Tab::of(&doc.binding(self.layer, control));
    }
}

/// The key pressed this frame, as a Windows virtual-key code.
pub fn pressed_vk(ctx: &egui::Context) -> Option<u16> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Key { key, pressed: true, repeat: false, .. } => vk_from_egui(*key),
            _ => None,
        })
    })
}

impl Editor {
    pub(super) fn section_mapping(&mut self, ui: &mut Ui) {
        // layer and view switches
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (l, t) in [(Layer::Normal, "Normal"), (Layer::Shift, "Shift layer")] {
                if pill_choice(ui, t, self.map.layer == l).clicked() && self.map.layer != l {
                    self.map.layer = l;
                    if let Some(c) = self.map.selected {
                        self.map.select(&self.doc, c);
                    }
                }
            }
            ui.add_space(12.0);
            for (v, t) in [(View::Diagram, "Controller"), (View::List, "List")] {
                if pill_choice(ui, t, self.map.view == v).clicked() {
                    self.map.view = v;
                }
            }
        });
        if self.map.layer == Layer::Shift {
            ui.add_space(4.0);
            ui.label(caption("Shift mappings replace the normal ones while the shift trigger is held."));
        }
        ui.add_space(12.0);
        let avail = ui.available_width();
        let left_w = (avail * 0.56).clamp(300.0, 520.0);
        let right_w = (avail - left_w - 12.0).max(220.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(left_w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_w);
                match self.map.view {
                    View::Diagram => {
                        card(ui, |ui| {
                            let w = (ui.available_width()).min(520.0);
                            if let Some(c) = diagram::show(ui, w, &self.doc, self.map.layer, self.map.selected) {
                                self.map.select(&self.doc, c);
                            }
                            ui.add_space(4.0);
                            ui.label(caption("Click a control to assign it. A dot marks controls that are mapped."));
                        });
                    }
                    View::List => self.list_view(ui),
                }
            });
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(vec2(right_w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(right_w);
                self.picker(ui);
            });
        });
    }

    fn list_view(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            text_field(ui, &mut self.map.search, "Search controls and mappings", ui.available_width());
            ui.add_space(8.0);
            let q = self.map.search.trim().to_lowercase();
            ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                let mut group = "";
                for d in CONTROLS {
                    let b = self.doc.binding(self.map.layer, d.xml);
                    let text = b.label();
                    if !q.is_empty() && !d.label.to_lowercase().contains(&q) && !text.to_lowercase().contains(&q) && !d.xml.to_lowercase().contains(&q) {
                        continue;
                    }
                    if d.group != group {
                        group = d.group;
                        ui.add_space(6.0);
                        ui.label(caption(group));
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                    let sel = self.map.selected == Some(d.xml);
                    let fill = if sel { RAISED_HOT } else if resp.hovered() { RAISED } else { egui::Color32::TRANSPARENT };
                    ui.painter().rect_filled(rect, radius(R_CONTROL), fill);
                    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, d.label, egui::FontId::proportional(TEXT_BODY), text_body());
                    let col = if b == Binding::Default { text_faint() } else { accent_of(ui) };
                    ui.painter().text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, &text, egui::FontId::proportional(TEXT_BODY), col);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.map.select(&self.doc, d.xml);
                    }
                }
            });
        });
    }

    fn picker(&mut self, ui: &mut Ui) {
        let Some(control) = self.map.selected else {
            card(ui, |ui| {
                ui.label(RichText::new("Assign a control").size(TEXT_SUBTITLE).color(grey(255)));
                ui.add_space(4.0);
                ui.label(secondary("Pick a control on the controller, or in the list, to change what it does."));
            });
            return;
        };
        let layer = self.map.layer;
        let current = self.doc.binding(layer, control);
        let mut new: Option<Binding> = None;
        card(ui, |ui| {
            ui.label(RichText::new(control_label(control)).size(TEXT_SUBTITLE).color(grey(255)));
            ui.add_space(2.0);
            ui.label(caption(&format!("Now: {}", current.label())));
            // stick directions share one hotspot: offer the siblings here
            if let Some(sibs) = siblings(control) {
                ui.add_space(8.0);
                let names: Vec<String> = sibs.iter().map(|(_, l)| (*l).to_owned()).collect();
                let sel = sibs.iter().position(|(c, _)| *c == control);
                if let Some(i) = pill_choices(ui, &names, sel) {
                    self.map.select(&self.doc, sibs[i].0);
                }
            }
            ui.add_space(12.0);
            let tabs: Vec<String> = Tab::ALL.iter().map(|t| t.label().to_owned()).collect();
            let sel = Tab::ALL.iter().position(|t| *t == self.map.tab);
            if let Some(i) = pill_choices(ui, &tabs, sel) {
                self.map.tab = Tab::ALL[i];
                self.map.capturing = false;
            }
            ui.add_space(12.0);
            match self.map.tab {
                Tab::Controller => {
                    if let Some(b) = target_groups(ui, BUTTON_TARGETS, &current) {
                        new = Some(b);
                    }
                }
                Tab::Mouse => {
                    if let Some(b) = target_groups(ui, MOUSE_TARGETS, &current) {
                        new = Some(b);
                    }
                }
                Tab::Keyboard => {
                    if let Some(b) = self.keyboard_tab(ui, &current) {
                        new = Some(b);
                    }
                }
                Tab::Macro => {
                    match &current {
                        Binding::Macro(m) => {
                            ui.label(secondary(&format!("This control runs a macro of {} steps.", m.split('/').filter(|s| !s.trim().is_empty()).count())));
                            ui.add_space(4.0);
                            ui.label(caption("Macros are recorded in the DS4Windows editor for now. The steps are kept as they are."));
                        }
                        _ => {
                            ui.label(secondary("Macros are recorded in the DS4Windows editor for now."));
                            ui.add_space(4.0);
                            ui.label(caption("A macro recorded there shows up here and is kept when you save."));
                        }
                    }
                }
                Tab::Unbound => {
                    ui.label(secondary("The control does nothing."));
                    ui.add_space(8.0);
                    if current == Binding::Unbound {
                        ui.label(caption("Already unbound."));
                    } else if accent_button(ui, "Unbind").clicked() {
                        new = Some(Binding::Unbound);
                    }
                }
            }
            if layer == Layer::Shift && current != Binding::Default {
                ui.add_space(12.0);
                let cur = self.doc.shift_trigger(control).unwrap_or_else(|| self.doc.shift_trigger_in_use().unwrap_or(0));
                let opts: Vec<String> = SHIFT_TRIGGERS.iter().map(|(_, l)| (*l).to_owned()).collect();
                let idx = SHIFT_TRIGGERS.iter().position(|(n, _)| *n == cur);
                ui.label(caption("Shift trigger"));
                let shown = idx.map_or_else(|| shift_trigger_label(cur), |i| opts[i].clone());
                if let Some(i) = dropdown(ui, "shift-trigger", &shown, &opts, ui.available_width().min(220.0)) {
                    let t = SHIFT_TRIGGERS[i].0;
                    new = Some(current.clone());
                    self.pending_trigger = Some(t);
                }
            }
            if current != Binding::Default {
                ui.add_space(12.0);
                if pill_button(ui, "Reset to default").clicked() {
                    new = Some(Binding::Default);
                }
            }
        });
        if let Some(b) = new {
            let trigger = self.pending_trigger.take().or_else(|| self.doc.shift_trigger(control));
            self.doc.set_binding(layer, control, &b, trigger);
            self.map.capturing = false;
        }
    }

    fn keyboard_tab(&mut self, ui: &mut Ui, current: &Binding) -> Option<Binding> {
        let (mut scan, mut toggle) = match current {
            Binding::Key { scan_code, toggle, .. } => (*scan_code, *toggle),
            _ => (false, false),
        };
        let mut out = None;
        if self.map.capturing {
            ui.label(RichText::new("Press a key").size(TEXT_LABEL).color(accent_of(ui)));
            ui.add_space(4.0);
            ui.label(caption("The next key you press is assigned."));
            ui.add_space(8.0);
            if let Some(vk) = pressed_vk(ui.ctx()) {
                out = Some(Binding::Key { vk, scan_code: scan, toggle });
                self.map.capturing = false;
            } else {
                ui.ctx().request_repaint();
            }
            if pill_button(ui, "Cancel").clicked() {
                self.map.capturing = false;
            }
        } else {
            if let Binding::Key { vk, .. } = current {
                ui.label(RichText::new(crate::controls::vk_name(*vk)).size(TEXT_LABEL).color(text_body()));
                ui.add_space(8.0);
            }
            if accent_button(ui, if matches!(current, Binding::Key { .. }) { "Change key" } else { "Capture a key" }).clicked() {
                self.map.capturing = true;
            }
            ui.add_space(12.0);
            ui.label(caption("Modifier keys"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (vk, name) in MODIFIER_KEYS {
                    let on = matches!(current, Binding::Key { vk: v, .. } if v == vk);
                    if pill_choice(ui, name, on).clicked() {
                        out = Some(Binding::Key { vk: *vk, scan_code: scan, toggle });
                    }
                }
            });
        }
        if let Binding::Key { vk, .. } = current {
            ui.add_space(12.0);
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= switch(ui, &mut scan).changed();
                ui.label(RichText::new("Send as scan code").color(text_body())).on_hover_text("Games that read the keyboard directly need this.");
            });
            ui.horizontal(|ui| {
                changed |= switch(ui, &mut toggle).changed();
                ui.label(RichText::new("Toggle").color(text_body())).on_hover_text("Each press switches the key on or off.");
            });
            if changed {
                out = Some(Binding::Key { vk: *vk, scan_code: scan, toggle });
            }
        }
        out
    }
}

/// The directions that share one drawn hotspot.
pub fn siblings(control: &str) -> Option<&'static [(&'static str, &'static str)]> {
    const L: &[(&str, &str)] = &[("L3", "Click"), ("LYNeg", "Up"), ("LYPos", "Down"), ("LXNeg", "Left"), ("LXPos", "Right"), ("LSOuter", "Outer ring")];
    const R: &[(&str, &str)] = &[("R3", "Click"), ("RYNeg", "Up"), ("RYPos", "Down"), ("RXNeg", "Left"), ("RXPos", "Right"), ("RSOuter", "Outer ring")];
    const T: &[(&str, &str)] = &[("TouchUpper", "Upper"), ("TouchLeft", "Left"), ("TouchRight", "Right"), ("TouchMulti", "Two fingers"), ("SwipeUp", "Swipe up"), ("SwipeDown", "Swipe down"), ("SwipeLeft", "Swipe left"), ("SwipeRight", "Swipe right")];
    if L.iter().any(|(c, _)| *c == control) {
        Some(L)
    } else if R.iter().any(|(c, _)| *c == control) {
        Some(R)
    } else if T.iter().any(|(c, _)| *c == control) {
        Some(T)
    } else {
        None
    }
}

fn target_groups(ui: &mut Ui, groups: &[OutputGroup], current: &Binding) -> Option<Binding> {
    let mut out = None;
    for g in groups {
        ui.label(caption(g.title));
        ui.add_space(2.0);
        let items: Vec<String> = g.items.iter().map(|s| (*s).to_owned()).collect();
        let sel = match current {
            Binding::Button(b) => g.items.iter().position(|i| i == b),
            _ => None,
        };
        if let Some(i) = pill_choices(ui, &items, sel) {
            out = Some(Binding::Button(g.items[i].to_owned()));
        }
        ui.add_space(8.0);
    }
    out
}
