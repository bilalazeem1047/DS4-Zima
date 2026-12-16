//! Sticks, Triggers, Gyro, Touchpad, Lightbar, Rumble and Output.
use super::curve;
use super::widgets::*;
use super::{Cx, Editor, Section};
use crate::profile_xml::*;
use eframe::egui::{vec2, RichText, Sense, Stroke, Ui};
use zima_ui::{theme::*, *};

fn labels<T: Copy>(all: &[T], f: impl Fn(T) -> &'static str) -> Vec<String> {
    all.iter().map(|v| f(*v).to_owned()).collect()
}

fn pct_of(v: i32, max: i32) -> String {
    format!("{}%", (v as f64 * 100.0 / max as f64).round() as i32)
}

/// The dead, anti-dead and max zones as circles, with the live stick on top.
fn zone_preview(ui: &mut Ui, size: f32, cfg: &StickCfg, live: Option<(f32, f32)>) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size / 2.0 - 8.0;
    let accent = accent_of(ui);
    let p = ui.painter();
    p.rect_filled(rect, radius(R_MENU), RAISED);
    p.circle_filled(c, r, ROW);
    p.circle_stroke(c, r, Stroke::new(1.0, OFF));
    let max_r = r * (cfg.max_zone.clamp(0, 100) as f32 / 100.0);
    p.circle_stroke(c, max_r, Stroke::new(2.0, accent.gamma_multiply(0.6)));
    let dead_r = r * (cfg.dead_zone.clamp(0, STICK_DEAD_MAX) as f32 / STICK_DEAD_MAX as f32);
    p.circle_filled(c, dead_r, OFF);
    p.circle_stroke(c, dead_r, Stroke::new(1.0, text_faint()));
    let anti_r = r * (cfg.anti_dead_zone.clamp(0, 100) as f32 / 100.0);
    if anti_r > dead_r + 1.0 {
        p.circle_stroke(c, anti_r, Stroke::new(1.0, white(EDGE_ALPHA as u8 + 20)));
    }
    p.line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], Stroke::new(1.0, white(EDGE_ALPHA as u8)));
    p.line_segment([c - vec2(0.0, r), c + vec2(0.0, r)], Stroke::new(1.0, white(EDGE_ALPHA as u8)));
    if let Some((x, y)) = live {
        let v = vec2(x, y);
        let v = if v.length() > 1.0 { v / v.length() } else { v };
        let outside = v.length() * 127.0 > cfg.dead_zone as f32;
        p.circle_filled(c + v * r, 6.0, if outside { accent } else { grey(GREY_FAINT) });
    }
}

fn stick_axes(i: &crate::protocol::Input, side: Side) -> (f32, f32) {
    let (x, y) = match side {
        Side::Left => (i.lx, i.ly),
        Side::Right => (i.rx, i.ry),
    };
    ((x as f32 - 127.5) / 127.5, (y as f32 - 127.5) / 127.5)
}

fn curve_picker(ui: &mut Ui, id: &str, curve: &mut Curve, custom_text: &mut String, graph_size: f32, live: Option<f64>) {
    let mut bez = curve::parse_bezier(custom_text);
    ui.vertical(|ui| {
        let c = curve::graph(ui, *curve, &mut bez, graph_size, live);
        if c {
            *custom_text = curve::format_bezier(bez);
        }
    });
    ui.vertical(|ui| {
        ui.label(caption("Curve"));
        let opts = labels(Curve::ALL, Curve::label);
        let cur = Curve::ALL.iter().position(|c| c == curve).unwrap_or(0);
        if let Some(i) = dropdown(ui, id, &opts[cur], &opts, 190.0) {
            *curve = Curve::ALL[i];
            if *curve == Curve::Custom && custom_text.trim().is_empty() {
                *custom_text = curve::format_bezier(curve::LINEAR_BEZIER);
            }
        }
        if *curve == Curve::Custom {
            ui.add_space(6.0);
            ui.label(caption("Drag the two handles to shape the curve."));
            ui.label(caption(custom_text.as_str()));
        }
    });
}

/// The Test button: a short rumble and lightbar flash on the controller using this profile.
pub(super) fn request_identify(cx: &mut Cx) {
    if let Some(c) = &cx.controller {
        cx.reqs.push(crate::protocol::Req::ControllerIdentify { index: c.index });
    }
}

impl Editor {
    pub(super) fn section_sticks(&mut self, ui: &mut Ui, cx: &mut Cx) {
        for (side, title) in [(Side::Left, "Left stick"), (Side::Right, "Right stick")] {
            let before = StickCfg::read(&self.doc, side);
            let mut s = before.clone();
            let live = cx.input.as_ref().map(|i| stick_axes(i, side));
            let note = if cx.controller.is_some() { "Live input shows over the zones." } else { "Connect a controller using this profile to see live input." };
            let outer = if side == Side::Left { "LSOuter" } else { "RSOuter" };
            let outer_binding = self.doc.binding(Layer::Normal, outer);
            let mut goto_outer = false;
            section_card(ui, title, note, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    zone_preview(ui, 176.0, &s, live);
                    let live_curve = live.map(|(x, y)| (x * x + y * y).sqrt().min(1.0) as f64);
                    let id = format!("curve-{title}");
                    let mut curve = s.curve;
                    let mut custom = s.custom_curve.clone();
                    curve_picker(ui, &id, &mut curve, &mut custom, 176.0, live_curve);
                    s.curve = curve;
                    s.custom_curve = custom;
                });
                ui.add_space(8.0);
                int_row(ui, "Dead zone", "Movement inside this circle is ignored.", &mut s.dead_zone, 0, STICK_DEAD_MAX, 1, |v| pct_of(v, STICK_DEAD_MAX));
                int_row(ui, "Anti-dead zone", "Jumps the output past a game's own dead zone.", &mut s.anti_dead_zone, 0, 100, 1, |v| format!("{v}%"));
                int_row(ui, "Max zone", "The stick reaches full output at this distance.", &mut s.max_zone, 0, 100, 1, |v| format!("{v}%"));
                slider_row(ui, "Max output", "", &mut s.max_output, 0.0, 100.0, 1.0, percent);
                slider_row(ui, "Sensitivity", "", &mut s.sensitivity, 0.1, 5.0, 0.05, |v| format!("x{v:.2}"));
                slider_row(ui, "Rotation", "Turns the stick's axes.", &mut s.rotation, -180.0, 180.0, 1.0, |v| format!("{}\u{b0}", v.round() as i32));
                slider_row(ui, "Vertical scale", "", &mut s.vertical_scale, 0.0, 400.0, 5.0, percent);
                ui.add_space(4.0);
                field_row(ui, "Outer binding", "A button that fires when the stick is pushed to its outer ring.", |ui| {
                    ui.label(RichText::new(outer_binding.label()).color(if outer_binding == Binding::Default { text_faint() } else { accent_of(ui) }));
                    if pill_button(ui, "Change").clicked() {
                        goto_outer = true;
                    }
                });
                slider_row(ui, "Outer ring starts at", "", &mut s.outer_bind_dead, 0.0, 100.0, 1.0, percent);
                switch_row(ui, "Invert outer binding", "Fire inside the ring instead.", &mut s.outer_bind_invert);
            });
            if s != before {
                s.write(&mut self.doc, side, &before);
            }
            if goto_outer {
                self.section = Section::Mapping;
                self.map.layer = Layer::Normal;
                self.map.view = super::mapping::View::Diagram;
                self.map.select(&self.doc, if side == Side::Left { "LSOuter" } else { "RSOuter" });
            }
        }
    }

    pub(super) fn section_triggers(&mut self, ui: &mut Ui, cx: &mut Cx) {
        for (side, title) in [(TrigSide::L2, "Left trigger (L2)"), (TrigSide::R2, "Right trigger (R2)")] {
            let before = TriggerCfg::read(&self.doc, side);
            let mut t = before.clone();
            let live = cx.input.as_ref().map(|i| if side == TrigSide::L2 { i.l2 } else { i.r2 });
            section_card(ui, title, "", |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let id = format!("curve-{title}");
                    let mut curve = t.curve;
                    let mut custom = t.custom_curve.clone();
                    curve_picker(ui, &id, &mut curve, &mut custom, 176.0, live.map(|v| v as f64 / 255.0));
                    t.curve = curve;
                    t.custom_curve = custom;
                    ui.vertical(|ui| {
                        ui.label(caption("Live"));
                        let (bar, _) = ui.allocate_exact_size(vec2(160.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(bar, 5.0, OFF);
                        if let Some(v) = live {
                            let mut f = bar;
                            f.set_width(bar.width() * v as f32 / 255.0);
                            ui.painter().rect_filled(f, 5.0, accent_of(ui));
                        }
                        // dead and max zone markers on the bar
                        let dz = bar.left() + bar.width() * t.dead_zone.clamp(0, 255) as f32 / 255.0;
                        let mz = bar.left() + bar.width() * t.max_zone.clamp(0, 100) as f32 / 100.0;
                        ui.painter().vline(dz, bar.y_range(), Stroke::new(2.0, text_second()));
                        ui.painter().vline(mz, bar.y_range(), Stroke::new(2.0, text_faint()));
                        ui.add_space(4.0);
                        ui.label(caption("Markers: dead zone, max zone"));
                    });
                });
                ui.add_space(8.0);
                int_row(ui, "Dead zone", "Pull inside this range is ignored.", &mut t.dead_zone, 0, 255, 1, |v| pct_of(v, 255));
                int_row(ui, "Anti-dead zone", "", &mut t.anti_dead_zone, 0, 100, 1, |v| format!("{v}%"));
                int_row(ui, "Max zone", "The trigger reaches full output at this pull.", &mut t.max_zone, 0, 100, 1, |v| format!("{v}%"));
                slider_row(ui, "Max output", "", &mut t.max_output, 0.0, 100.0, 1.0, percent);
                slider_row(ui, "Sensitivity", "", &mut t.sensitivity, 0.1, 10.0, 0.05, |v| format!("x{v:.2}"));
                let opts = labels(TwoStage::ALL, TwoStage::label);
                let cur = TwoStage::ALL.iter().position(|m| *m == t.two_stage).unwrap_or(0);
                if let Some(i) = choice_row(ui, &format!("two-stage-{title}"), "Two-stage mode", "Splits the pull into a light and a full press.", cur, &opts, 220.0) {
                    t.two_stage = TwoStage::ALL[i];
                }
            });
            if t != before {
                t.write(&mut self.doc, side, &before);
            }
        }
    }

    pub(super) fn section_gyro(&mut self, ui: &mut Ui) {
        let before = GyroCfg::read(&self.doc);
        let mut g = before.clone();
        section_card(ui, "Gyro", "What tilting and turning the controller does.", |ui| {
            let opts = labels(GyroMode::ALL, GyroMode::label);
            let cur = GyroMode::ALL.iter().position(|m| *m == g.mode).unwrap_or(0);
            if let Some(i) = choice_row(ui, "gyro-mode", "Output", "", cur, &opts, 220.0) {
                g.mode = GyroMode::ALL[i];
            }
            if matches!(g.mode, GyroMode::None | GyroMode::Passthru) {
                ui.add_space(4.0);
                ui.label(caption(if g.mode == GyroMode::None { "The gyro is not used." } else { "Motion data is passed to the game as it is." }));
                return;
            }
            ui.add_space(4.0);
            int_row(ui, "Sensitivity", "", &mut g.sensitivity, 0, 500, 5, |v| format!("{v}%"));
            int_row(ui, "Vertical scale", "Sensitivity of the up and down movement, relative to the sideways one.", &mut g.vertical_scale, 0, 400, 5, |v| format!("{v}%"));
            if matches!(g.mode, GyroMode::Mouse | GyroMode::MouseJoystick) {
                switch_row(ui, "Invert X", "", &mut g.invert_x);
                switch_row(ui, "Invert Y", "", &mut g.invert_y);
                switch_row(ui, "Smoothing", "", &mut g.smoothing);
            }
            if g.mode == GyroMode::Mouse {
                int_row(ui, "Dead zone", "", &mut g.mouse_dead_zone, 0, 1000, 1, |v| v.to_string());
                slider_row(ui, "Min threshold", "", &mut g.mouse_min_threshold, 1.0, 40.0, 0.5, |v| format!("{v:.1}"));
                switch_row(ui, "Jitter compensation", "", &mut g.mouse_jitter_comp);
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Active while").size(TEXT_LABEL).color(text_body()));
            ui.add_space(4.0);
            let mut items: Vec<String> = vec!["Always on".into()];
            items.extend(GYRO_TRIGGER_NAMES.iter().map(|s| (*s).to_owned()));
            let always = g.triggers.contains(&-1);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, name) in items.iter().enumerate() {
                    let token = i as i32 - 1;
                    let on = if token == -1 { always } else { !always && g.triggers.contains(&token) };
                    if pill_choice(ui, name, on).clicked() {
                        if token == -1 {
                            g.triggers = vec![-1];
                        } else {
                            g.triggers.retain(|t| *t != -1);
                            if on {
                                g.triggers.retain(|t| *t != token);
                            } else {
                                g.triggers.push(token);
                                g.triggers.sort_unstable();
                            }
                            if g.triggers.is_empty() {
                                g.triggers = vec![-1];
                            }
                        }
                    }
                }
            });
            if !always && g.triggers.len() > 1 {
                ui.add_space(8.0);
                let mut and = g.cond_and;
                let opts = vec!["All of them".to_owned(), "Any of them".to_owned()];
                if let Some(i) = choice_row(ui, "gyro-cond", "Needs", "", if and { 0 } else { 1 }, &opts, 180.0) {
                    and = i == 0;
                }
                g.cond_and = and;
            }
            if g.mode != GyroMode::DirectionalSwipe && !always {
                switch_row(ui, "Toggle", "Press once to turn the gyro on, again to turn it off.", &mut g.toggle);
            }
        });
        if g != before {
            g.write(&mut self.doc, &before);
        }
    }

    pub(super) fn section_touchpad(&mut self, ui: &mut Ui) {
        let before = TouchCfg::read(&self.doc);
        let mut t = before.clone();
        section_card(ui, "Touchpad", "", |ui| {
            let opts = labels(TouchMode::ALL, TouchMode::label);
            let cur = TouchMode::ALL.iter().position(|m| *m == t.mode).unwrap_or(0);
            if let Some(i) = choice_row(ui, "touch-mode", "Output", "", cur, &opts, 220.0) {
                t.mode = TouchMode::ALL[i];
            }
        });
        section_card(ui, "Options", "", |ui| {
            if t.mode == TouchMode::Mouse {
                int_row(ui, "Sensitivity", "", &mut t.sensitivity, 0, 500, 5, |v| format!("{v}%"));
                slider_row(ui, "Rotation", "", &mut t.rotation, -180.0, 180.0, 1.0, |v| format!("{}\u{b0}", v.round() as i32));
                slider_row(ui, "Min threshold", "", &mut t.min_threshold, 1.0, 40.0, 0.5, |v| format!("{v:.1}"));
                switch_row(ui, "Jitter compensation", "", &mut t.jitter_comp);
                switch_row(ui, "Trackball", "Keep moving after the finger lifts.", &mut t.trackball);
                if t.trackball {
                    slider_row(ui, "Trackball friction", "", &mut t.trackball_friction, 0.1, 20.0, 0.1, |v| format!("{v:.1}"));
                }
                let inv = vec!["None".to_owned(), "X".to_owned(), "Y".to_owned(), "X+Y".to_owned()];
                if let Some(i) = choice_row(ui, "touch-invert", "Invert", "", t.invert.clamp(0, 3) as usize, &inv, 160.0) {
                    t.invert = i as i32;
                }
                switch_row(ui, "Double tap", "", &mut t.double_tap);
                switch_row(ui, "Lower right as right click", "", &mut t.lower_right_click);
            }
            if t.mode == TouchMode::Controls {
                int_row(ui, "Swipe distance", "", &mut t.swipe_distance, 50, 600, 10, |v| v.to_string());
            }
            switch_row(ui, "Passthrough click action", "", &mut t.click_passthru);
            switch_row(ui, "Start with slide and scroll off", "", &mut t.start_off);
            switch_row(ui, "Touchpad toggle", "Lets a mapped control turn the touchpad on and off.", &mut t.toggle_enabled);
        });
        if t != before {
            t.write(&mut self.doc, &before);
        }
    }

    pub(super) fn section_lightbar(&mut self, ui: &mut Ui) {
        let before = LightCfg::read(&self.doc);
        let mut l = before.clone();
        section_card(ui, "Lightbar", "", |ui| {
            let opts = labels(LightMode::ALL, LightMode::label);
            let cur = LightMode::ALL.iter().position(|m| *m == l.mode).unwrap_or(0);
            if let Some(i) = choice_row(ui, "light-mode", "Mode", "Profile colours are set here; passthrough follows the game.", cur, &opts, 220.0) {
                l.mode = LightMode::ALL[i];
            }
            if l.mode == LightMode::Profile {
                ui.add_space(8.0);
                color_editor(ui, &mut l.color);
                ui.add_space(4.0);
                slider_row(ui, "Rainbow", "Seconds for one trip around the colours. 0 is off.", &mut l.rainbow, 0.0, 60.0, 1.0, |v| if v < 0.5 { "Off".into() } else { format!("{}s", v.round() as i32) });
            }
        });
        if l.mode == LightMode::Profile {
            section_card(ui, "Battery", "", |ui| {
                switch_row(ui, "Show battery level", "The lightbar changes with the charge.", &mut l.battery_indicator);
                ui.add_space(4.0);
                ui.label(caption("Low battery colour"));
                color_editor(ui, &mut l.low_color);
                ui.add_space(8.0);
                ui.label(caption("Charging colour"));
                color_editor(ui, &mut l.charging_color);
            });
            section_card(ui, "Flash", "", |ui| {
                let mut f = l.flash_at as f64;
                if slider_row(ui, "Flash below", "Battery level that starts the flashing. Below zero is off.", &mut f, -10.0, 100.0, 10.0, |v| if v < 0.0 { "Off".into() } else { format!("{}%", v as i32) }) {
                    l.flash_at = f as i32;
                }
                ui.add_space(4.0);
                ui.label(caption("Flash colour"));
                color_editor(ui, &mut l.flash_color);
            });
        }
        if l != before {
            l.write(&mut self.doc, &before);
        }
    }

    pub(super) fn section_rumble(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let before = RumbleCfg::read(&self.doc);
        let mut r = before.clone();
        let idx = cx.controller.as_ref().map(|c| c.index);
        let mut test = false;
        section_card(ui, "Rumble", "", |ui| {
            int_row(ui, "Boost", "Scales the game's rumble.", &mut r.boost, 0, 200, 5, |v| format!("{v}%"));
            int_row(ui, "Stop after", "Stops a stuck rumble after this many seconds. 0 is never.", &mut r.autostop, 0, 3600, 1, |v| if v == 0 { "Never".into() } else { format!("{v}s") });
            switch_row(ui, "Swap motors", "Heavy and light motors trade places.", &mut r.inverse_motors);
            switch_row(ui, "Send game feedback to the controller", "Rumble and lightbar commands from the game reach the physical controller.", &mut r.game_feedback);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(idx.is_some(), |ui| {
                    test = pill_button(ui, "Test").clicked();
                });
                let note = if idx.is_some() { "Makes the controller buzz briefly." } else { "Connect a controller using this profile to test." };
                ui.label(caption(note));
            });
        });
        if test {
            request_identify(cx);
        }
        if r != before {
            r.write(&mut self.doc, &before);
        }
    }

    pub(super) fn section_output(&mut self, ui: &mut Ui) {
        let cur = self.doc.output_kind();
        let raw = self.doc.s("OutputContDevice", "");
        section_card(ui, "Output controller", "What games see when this profile is in use.", |ui| {
            let names = labels(OutputKind::ALL, OutputKind::label);
            let sel = cur.and_then(|k| OutputKind::ALL.iter().position(|x| *x == k));
            if let Some(i) = pill_choices(ui, &names, sel) {
                self.doc.set_output_kind(OutputKind::ALL[i]);
            }
            ui.add_space(8.0);
            match cur {
                Some(k) => {
                    let text = match k {
                        OutputKind::X360 => "Works with nearly every PC game.",
                        OutputKind::XboxOne => "Xbox One and Series layout.",
                        OutputKind::DS4 => "Games with PlayStation prompts, lightbar and touchpad.",
                        OutputKind::DualSense => "Adaptive triggers and DualSense prompts in games that support them.",
                        OutputKind::Generic => "A plain joystick for older and flight games.",
                        OutputKind::None => "No controller is shown to games. Mouse and keyboard mappings still work.",
                    };
                    ui.label(secondary(text));
                }
                None => {
                    ui.label(secondary(&format!("This profile uses another output type ({raw}). It is kept unless you pick one above.")));
                }
            }
        });
    }
}
