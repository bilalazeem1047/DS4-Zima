use crate::app::App;
use crate::protocol::{OutputType, Req};
use eframe::egui::{Align, Layout, RichText, ScrollArea, Ui};
use zima_ui::{theme::*, *};

impl App {
    pub(crate) fn page_slots(&mut self, ui: &mut Ui) {
        page_title(ui, "Output slots");
        ui.add_space(8.0);
        ui.label(secondary("Virtual controllers that games see. A permanent slot stays plugged in even with no controller."));
        ui.add_space(24.0);
        let labels: Vec<String> = OutputType::CHOICES.iter().map(|t| t.label().to_owned()).collect();
        let slots = self.model.slots.clone();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| {
                for (n, s) in slots.iter().enumerate() {
                    if n > 0 {
                        ui.add_space(8.0);
                    }
                    ui.horizontal(|ui| {
                        ui.set_min_height(40.0);
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            ui.label(RichText::new(format!("Slot {}", s.slot)).size(TEXT_LABEL).color(text_body()));
                            let src = self.model.slot_source(s).unwrap_or("Not in use");
                            ui.label(caption(src));
                        });
                        let cur = s.ty.label();
                        if let Some(i) = dropdown(ui, ("slot", s.slot), cur, &labels, 200.0) {
                            self.set_slot(s.slot, OutputType::CHOICES[i], s.permanent);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut perm = s.permanent;
                            if switch(ui, &mut perm).changed() {
                                self.set_slot(s.slot, s.ty, perm);
                            }
                            ui.label(RichText::new("Permanent").size(TEXT_BODY).color(text_second()));
                        });
                    });
                }
            });
            ui.add_space(8.0);
        });
    }

    fn set_slot(&mut self, slot: u32, ty: OutputType, permanent: bool) {
        self.send(Req::SlotSet { slot, ty, permanent });
        if let Some(s) = self.model.slots.iter_mut().find(|s| s.slot == slot) {
            s.ty = ty;
            s.permanent = permanent;
        }
    }
}
