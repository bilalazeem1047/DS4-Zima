//! An in-process fake core: three controllers, animated input, profiles,
//! slots, a log and settings, so the UI works without Windows.
use crate::core::{Cmd, ConnState, CoreEvent};
use crate::model::{link_joycons, unlink_joycons};
use crate::profile_xml::ProfileDoc;
use crate::protocol::*;
use eframe::egui::Context;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub struct MockCore {
    pub controllers: Vec<Controller>,
    /// Starts with a DualSense connected while its family is off.
    pub blocked: Vec<Blocked>,
    pub support: Support,
    pub slots: Vec<Slot>,
    pub profiles: Vec<(String, String)>,
    pub settings: Settings,
    pub log: Vec<LogLine>,
    pub running: bool,
    pub auto_rules: Vec<AutoRule>,
    pub subscribed: BTreeSet<u32>,
    /// Gyro calibrations under way, with the seconds each has run.
    calibrating: Vec<(u32, f32)>,
    /// Every gyro calibration fails as moved (`DS4ZIMA_MOCK_MOVED=1`).
    moved: bool,
    /// Pads lie flat (`DS4ZIMA_MOCK_STILL=1`), for screenshots and clicking.
    still: bool,
    t: f32,
    since_link: f32,
    since_log: f32,
    since_drain: f32,
    log_n: u32,
    /// Seconds until the next fake button gesture (`DS4ZIMA_MOCK_GESTURE=secs`), if asked for.
    gesture_in: Option<f32>,
}

fn xml_for(name: &str) -> String {
    crate::mock_profiles::xml_for(name)
}

fn controller(index: u32, name: &str, kind: Kind, conn: Conn, battery: u8, charging: bool, slot: Option<u32>, ty: OutputType) -> Controller {
    Controller {
        index,
        mac: format!("60:6B:BD:00:00:{index:02X}"),
        name: name.into(),
        kind,
        conn,
        battery,
        charging,
        profile: "Default".into(),
        output_slot: slot,
        output_type: ty,
        exclusive: true,
        color: None,
        paired_with: None,
        joy_con: None,
    }
}

fn joycon(c: &mut Controller, side: Side, partner: Option<u32>, owner: bool, hold: Hold) {
    c.paired_with = partner;
    c.joy_con = Some(JoyCon { side, linked: partner.is_some(), partner, owner, can_link: false, hold, generation: Generation::Original });
}

impl MockCore {
    pub fn new() -> MockCore {
        let mut l = controller(1, "Joy-Con (L)", Kind::JoyConL, Conn::BT, 74, false, Some(2), OutputType::X360);
        let mut r = controller(2, "Joy-Con (R)", Kind::JoyConR, Conn::BT, 58, false, None, OutputType::None);
        joycon(&mut l, Side::L, Some(2), true, Hold::Vertical);
        joycon(&mut r, Side::R, Some(1), false, Hold::Vertical);
        l.color = Some("#0AB9E6".into());
        r.color = Some("#FF3C28".into());
        let mut nyx = controller(3, "Nyx Joy-Con", Kind::GenericHid, Conn::BT, 91, false, Some(3), OutputType::DS4);
        nyx.profile = "Platformer".into();
        let mut ds4 = controller(0, "DualShock 4 v2", Kind::DS4, Conn::USB, 100, true, Some(1), OutputType::X360);
        ds4.color = Some("#1E3CFF".into());
        // two standalone Joy-Cons, to try linking with
        let mut sl = controller(4, "Joy-Con (L)", Kind::JoyConL, Conn::BT, 66, false, Some(4), OutputType::X360);
        let mut sr = controller(5, "Joy-Con (R)", Kind::JoyConR, Conn::BT, 43, false, Some(5), OutputType::X360);
        joycon(&mut sl, Side::L, None, false, Hold::Vertical);
        joycon(&mut sr, Side::R, None, false, Hold::Horizontal);
        let mut controllers = vec![ds4, l, r, nyx, sl, sr];
        crate::model::refresh_can_link(&mut controllers);
        let mut slots: Vec<Slot> = (1..=8).map(|s| Slot { slot: s, ty: OutputType::Empty, permanent: false, input_index: None }).collect();
        slots[0] = Slot { slot: 1, ty: OutputType::X360, permanent: false, input_index: Some(0) };
        slots[1] = Slot { slot: 2, ty: OutputType::X360, permanent: true, input_index: Some(1) };
        slots[2] = Slot { slot: 3, ty: OutputType::DS4, permanent: false, input_index: Some(3) };
        slots[3] = Slot { slot: 4, ty: OutputType::X360, permanent: false, input_index: Some(4) };
        slots[4] = Slot { slot: 5, ty: OutputType::X360, permanent: false, input_index: Some(5) };
        let profiles = ["Default", "Xbox", "Platformer", "Racing"].iter().map(|n| (n.to_string(), xml_for(n))).collect();
        let mut settings = Settings::new();
        settings.insert("startMinimized".into(), json!(false));
        settings.insert("checkForUpdates".into(), json!(true));
        settings.insert("closeMinimizes".into(), json!(true));
        settings.insert("autoProfileRevertDefaultProfile".into(), json!(true));
        settings.insert("hideDs4Controller".into(), json!(true));
        settings.insert("flashWhenLate".into(), json!(true));
        settings.insert("flashWhenLateAt".into(), json!(500));
        settings.insert("lightbarBrightness".into(), json!(80));
        settings.insert("profilesPath".into(), json!("%APPDATA%\\DS4Windows\\Profiles"));
        settings.insert("language".into(), json!("en"));
        settings.insert("joyConPairing".into(), json!("auto"));
        let log = vec![
            line("info", "Core started (mock)"),
            line("info", "DualShock 4 v2 connected over USB"),
            line("info", "Joy-Con (L) and Joy-Con (R) paired"),
            line("warn", "Nyx Joy-Con: report rate lower than expected"),
            line("error", "Could not read profile 'Broken.xml'"),
        ];
        let support = FAMILIES.iter().map(|f| (f.0.to_string(), !matches!(f.0, "DualSense" | "DS3" | "GameCube"))).collect();
        let blocked = vec![Blocked { family: "DualSense".into(), name: "DualSense".into(), conn: Conn::BT }];
        MockCore {
            controllers,
            blocked,
            support,
            slots,
            profiles,
            settings,
            log,
            running: true,
            auto_rules: sample_rules(),
            subscribed: BTreeSet::new(),
            calibrating: vec![],
            moved: std::env::var_os("DS4ZIMA_MOCK_MOVED").is_some(),
            still: std::env::var_os("DS4ZIMA_MOCK_STILL").is_some(),
            t: 0.0,
            since_link: 0.0,
            since_log: 0.0,
            since_drain: 0.0,
            log_n: 0,
            gesture_in: std::env::var("DS4ZIMA_MOCK_GESTURE").ok().and_then(|s| s.parse().ok()),
        }
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.iter().map(|(n, _)| n.clone()).collect()
    }

    fn blocked_now(&self) -> Vec<Blocked> {
        self.blocked.iter().filter(|b| !self.support.get(&b.family).copied().unwrap_or(false)).cloned().collect()
    }

    fn controllers_event(&self) -> Event {
        Event::Controllers { controllers: self.controllers.clone(), blocked: self.blocked_now() }
    }

    /// Turns a family on or off; a waiting DualSense appears when it is turned on.
    fn set_support(&mut self, family: &str, enabled: bool) -> Vec<Event> {
        self.support.insert(family.to_owned(), enabled);
        if family == "DualSense" && enabled && self.blocked.iter().any(|b| b.family == family) {
            self.blocked.retain(|b| b.family != family);
            let mut ds = controller(6, "DualSense", Kind::DualSense, Conn::BT, 82, false, Some(6), OutputType::X360);
            // at half brightness, so the shorter strips show
            ds.color = Some("#581380".into());
            self.controllers.push(ds);
            if let Some(s) = self.slots.iter_mut().find(|s| s.slot == 6) {
                s.ty = OutputType::X360;
                s.input_index = Some(6);
            }
        }
        let mut out = vec![Event::DeviceSupport { families: self.support.clone() }];
        out.extend(self.changed());
        out
    }

    pub fn snapshot(&self) -> Event {
        Event::Snapshot {
            controllers: self.controllers.clone(),
            blocked: self.blocked_now(),
            support: self.support.clone(),
            slots: self.slots.clone(),
            profiles: self.profile_names(),
            settings: self.settings.clone(),
            running: self.running,
        }
    }

    fn ok(id: u32, extra: Value) -> Event {
        let rest: Map<String, Value> = match extra {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        Event::Ok { id, rest }
    }

    fn err(id: u32, code: &str, msg: &str) -> Event {
        Event::Err { id, code: code.into(), msg: msg.into(), candidates: vec![] }
    }

    /// The events after the controller list or the slots changed.
    fn changed(&self) -> Vec<Event> {
        vec![self.controllers_event(), Event::Slots { slots: self.slots.clone() }]
    }

    fn name_of(&self, i: u32) -> String {
        self.controllers.iter().find(|c| c.index == i).map(|c| c.name.clone()).unwrap_or_default()
    }

    /// Joins two Joy-Cons (the pair's virtual pad stays with `index`).
    fn do_link(&mut self, index: u32, partner: u32) -> Result<(), String> {
        link_joycons(&mut self.controllers, index, partner)?;
        for s in self.slots.iter_mut().filter(|s| s.input_index == Some(partner)) {
            s.input_index = None;
            if !s.permanent {
                s.ty = OutputType::Empty;
            }
        }
        Ok(())
    }

    /// Splits a pair; the freed half gets the first free slot.
    fn do_unlink(&mut self, index: u32) -> Result<(u32, u32), String> {
        let (owner, freed) = unlink_joycons(&mut self.controllers, index)?;
        let ty = self.controllers.iter().find(|c| c.index == owner).map(|c| c.output_type).unwrap_or(OutputType::X360);
        let slot = self.slots.iter_mut().find(|s| s.ty == OutputType::Empty && s.input_index.is_none());
        let n = slot.map(|s| {
            s.ty = ty;
            s.input_index = Some(freed);
            s.slot
        });
        if let Some(c) = self.controllers.iter_mut().find(|c| c.index == freed) {
            c.output_slot = n;
        }
        Ok((owner, freed))
    }

    /// A button gesture on the controllers (`kind` is "linked" or "unlinked"): links the
    /// first two standalone halves, or splits the first pair.
    pub fn gesture(&mut self) -> Vec<Event> {
        let pair = self.controllers.iter().find(|c| c.joy_con.as_ref().is_some_and(|j| j.linked && j.owner)).map(|c| c.index);
        let (kind, idx) = match pair {
            Some(i) => match self.do_unlink(i) {
                Ok((a, b)) => (GestureKind::Unlinked, vec![a, b]),
                Err(_) => return vec![],
            },
            None => {
                let l = self.controllers.iter().find(|c| c.joy_con.as_ref().is_some_and(|j| !j.linked && j.side == Side::L)).map(|c| c.index);
                let r = self.controllers.iter().find(|c| c.joy_con.as_ref().is_some_and(|j| !j.linked && j.side == Side::R)).map(|c| c.index);
                match (l, r) {
                    (Some(l), Some(r)) if self.do_link(l, r).is_ok() => (GestureKind::Linked, vec![l, r]),
                    _ => return vec![],
                }
            }
        };
        let mut out = self.changed();
        out.push(Event::JoyconGesture { kind, indices: idx });
        out
    }

    /// A fixed colour in the profile, shown at once by every light using it.
    fn set_lightbar(&mut self, profile: &str, color: &str) -> Result<(), (&'static str, &'static str)> {
        let rgb = color.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or(("badvalue", "'color' must be #RRGGBB."))?;
        let xml = &mut self.profiles.iter_mut().find(|p| p.0 == profile).ok_or(("notfound", "no such profile"))?.1;
        let mut doc = ProfileDoc::parse(xml).map_err(|_| ("badxml", "the profile could not be read"))?;
        doc.set_color("Color", [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]);
        doc.set("LightbarMode", "DS4Win");
        doc.set("Rainbow", "0");
        *xml = doc.to_xml();
        for c in self.controllers.iter_mut().filter(|c| c.profile == profile && matches!(c.kind, Kind::DS4 | Kind::DualSense)) {
            c.color = Some(color.to_owned());
        }
        Ok(())
    }

    fn push_log(&mut self, level: &str, msg: &str) -> Event {
        let l = line(level, msg);
        self.log.push(l.clone());
        if self.log.len() > 500 {
            self.log.remove(0);
        }
        Event::Log(l)
    }

    fn has_profile(&self, n: &str) -> bool {
        self.profiles.iter().any(|(p, _)| p == n)
    }

    /// Answers one request: the reply first, then the events it causes.
    pub fn handle(&mut self, id: u32, req: &Req) -> Vec<Event> {
        let mut out = vec![];
        match req {
            Req::Hello { .. } => {
                out.push(Self::ok(id, json!({"proto": 1, "core": "mock-0.1"})));
                out.push(self.snapshot());
                out.push(Event::Logbatch { lines: self.log.clone() });
            }
            Req::Ping | Req::Shutdown => out.push(Self::ok(id, json!({}))),
            Req::Start | Req::Stop | Req::Restart => {
                self.running = !matches!(req, Req::Stop);
                let m = if self.running { "Service started" } else { "Service stopped" };
                out.push(Self::ok(id, json!({})));
                out.push(self.push_log("info", m));
                out.push(self.snapshot());
            }
            Req::SubscribeInput { index } => {
                if self.controllers.iter().any(|c| c.index == *index) {
                    self.subscribed.insert(*index);
                    out.push(Self::ok(id, json!({})));
                } else {
                    out.push(Self::err(id, "nocontroller", "no such controller"));
                }
            }
            Req::UnsubscribeInput { index } => {
                self.subscribed.remove(index);
                out.push(Self::ok(id, json!({})));
            }
            Req::SetProfile { index, profile } => {
                if !self.has_profile(profile) {
                    out.push(Self::err(id, "noprofile", "no such profile"));
                } else if let Some(c) = self.controllers.iter_mut().find(|c| c.index == *index) {
                    c.profile = profile.clone();
                    out.push(Self::ok(id, json!({})));
                    out.push(self.controllers_event());
                } else {
                    out.push(Self::err(id, "nocontroller", "no such controller"));
                }
            }
            Req::ProfileList => out.push(Self::ok(id, json!({"profiles": self.profile_names()}))),
            Req::ProfileGet { name } => match self.profiles.iter().find(|(n, _)| n == name) {
                Some((_, xml)) => out.push(Self::ok(id, json!({"xml": xml}))),
                None => out.push(Self::err(id, "noprofile", "no such profile")),
            },
            Req::ProfilePut { name, xml } => {
                match self.profiles.iter_mut().find(|(n, _)| n == name) {
                    Some(p) => p.1 = xml.clone(),
                    None => self.profiles.push((name.clone(), xml.clone())),
                }
                out.push(Self::ok(id, json!({})));
                out.push(Event::Profiles { profiles: self.profile_names() });
            }
            Req::ProfileCreate { name } => {
                if name.trim().is_empty() || self.has_profile(name) {
                    out.push(Self::err(id, "exists", "a profile with that name exists or the name is empty"));
                } else {
                    self.profiles.push((name.clone(), xml_for(name)));
                    out.push(Self::ok(id, json!({})));
                    out.push(Event::Profiles { profiles: self.profile_names() });
                }
            }
            Req::ProfileDuplicate { name, new_name } => {
                let src = self.profiles.iter().find(|(n, _)| n == name).map(|p| p.1.clone());
                match src {
                    None => out.push(Self::err(id, "noprofile", "no such profile")),
                    Some(_) if new_name.trim().is_empty() || self.has_profile(new_name) => {
                        out.push(Self::err(id, "exists", "a profile with that name exists or the name is empty"))
                    }
                    Some(xml) => {
                        self.profiles.push((new_name.clone(), xml));
                        out.push(Self::ok(id, json!({})));
                        out.push(Event::Profiles { profiles: self.profile_names() });
                    }
                }
            }
            Req::ProfileRename { name, new_name } => {
                if !self.has_profile(name) {
                    out.push(Self::err(id, "noprofile", "no such profile"));
                } else if new_name.trim().is_empty() || self.has_profile(new_name) {
                    out.push(Self::err(id, "exists", "a profile with that name exists or the name is empty"));
                } else {
                    if let Some(p) = self.profiles.iter_mut().find(|(n, _)| n == name) {
                        p.0 = new_name.clone();
                    }
                    for c in self.controllers.iter_mut().filter(|c| c.profile == *name) {
                        c.profile = new_name.clone();
                    }
                    out.push(Self::ok(id, json!({})));
                    out.push(Event::Profiles { profiles: self.profile_names() });
                    out.push(self.controllers_event());
                }
            }
            Req::ProfileDelete { name } => {
                if name == "Default" || !self.has_profile(name) {
                    out.push(Self::err(id, "denied", "cannot delete that profile"));
                } else {
                    self.profiles.retain(|(n, _)| n != name);
                    for c in self.controllers.iter_mut().filter(|c| c.profile == *name) {
                        c.profile = "Default".into();
                    }
                    out.push(Self::ok(id, json!({})));
                    out.push(Event::Profiles { profiles: self.profile_names() });
                    out.push(self.controllers_event());
                }
            }
            Req::SlotSet { slot, ty, permanent } => match self.slots.iter_mut().find(|s| s.slot == *slot) {
                Some(s) => {
                    s.ty = *ty;
                    s.permanent = *permanent;
                    if *ty == OutputType::Empty {
                        s.input_index = None;
                    }
                    out.push(Self::ok(id, json!({})));
                    out.push(Event::Slots { slots: self.slots.clone() });
                }
                None => out.push(Self::err(id, "noslot", "no such slot")),
            },
            Req::SettingsSet { key, value } => {
                if self.settings.contains_key(key) {
                    self.settings.insert(key.clone(), value.clone());
                    out.push(Self::ok(id, json!({})));
                } else {
                    out.push(Self::err(id, "nokey", "unknown setting"));
                }
            }
            Req::ControllerDisconnect { index } => {
                if let Some(pos) = self.controllers.iter().position(|c| c.index == *index) {
                    let gone = self.controllers.remove(pos);
                    self.subscribed.remove(index);
                    for s in self.slots.iter_mut().filter(|s| s.input_index == Some(*index) && !s.permanent) {
                        s.input_index = None;
                    }
                    out.push(Self::ok(id, json!({})));
                    out.push(self.push_log("info", &format!("{} disconnected", gone.name)));
                    out.push(self.controllers_event());
                    out.push(Event::Slots { slots: self.slots.clone() });
                } else {
                    out.push(Self::err(id, "nocontroller", "no such controller"));
                }
            }
            Req::ControllerIdentify { index } => {
                if self.controllers.iter().any(|c| c.index == *index) {
                    out.push(Self::ok(id, json!({})));
                    out.push(self.push_log("info", &format!("Identify controller {index}")));
                } else {
                    out.push(Self::err(id, "nocontroller", "no such controller"));
                }
            }
            Req::GyroCalibrate { slot } => {
                if self.controllers.iter().any(|c| c.index == *slot) {
                    self.calibrating.retain(|(i, _)| i != slot);
                    self.calibrating.push((*slot, 0.0));
                    out.push(Self::ok(id, json!({})));
                    out.push(Event::GyroCalibration { slot: *slot, state: GyroState::Calibrating, progress: 0.0 });
                } else {
                    out.push(Self::err(id, "notfound", "no such controller"));
                }
            }
            Req::JoyconLink { index, partner } => {
                let mine = self.controllers.iter().find(|c| c.index == *index).and_then(|c| c.joy_con.as_ref()).cloned();
                let Some(mine) = mine else {
                    out.push(Self::err(id, "nocontroller", "That is not a Joy-Con."));
                    return out;
                };
                let partner = match partner {
                    Some(p) => *p,
                    None => {
                        let cands: Vec<u32> = if mine.linked {
                            vec![]
                        } else {
                            self.controllers
                                .iter()
                                .filter(|c| c.joy_con.as_ref().is_some_and(|j| !j.linked && j.side == mine.side.other()))
                                .map(|c| c.index)
                                .collect()
                        };
                        match cands.as_slice() {
                            [one] => *one,
                            [] => {
                                out.push(Self::err(id, "nopartner", "There is no other Joy-Con to link to."));
                                return out;
                            }
                            _ => {
                                out.push(Event::Err { id, code: "ambiguous".into(), msg: "More than one Joy-Con could be the partner.".into(), candidates: cands });
                                return out;
                            }
                        }
                    }
                };
                match self.do_link(*index, partner) {
                    Ok(()) => {
                        out.push(Self::ok(id, json!({})));
                        let msg = format!("{} and {} linked", self.name_of(*index), self.name_of(partner));
                        out.push(self.push_log("info", &msg));
                        out.extend(self.changed());
                    }
                    Err(m) => out.push(Self::err(id, "invalid", &m)),
                }
            }
            Req::JoyconUnlink { index } => match self.do_unlink(*index) {
                Ok(_) => {
                    out.push(Self::ok(id, json!({})));
                    out.push(self.push_log("info", "Joy-Cons unlinked"));
                    out.extend(self.changed());
                }
                Err(m) => out.push(Self::err(id, "invalid", &m)),
            },
            Req::JoyconSetHold { index, hold } => {
                match self.controllers.iter_mut().find(|c| c.index == *index).and_then(|c| c.joy_con.as_mut()) {
                    Some(j) => {
                        j.hold = *hold;
                        out.push(Self::ok(id, json!({})));
                        out.push(self.controllers_event());
                    }
                    None => out.push(Self::err(id, "nocontroller", "That is not a Joy-Con.")),
                }
            }
            Req::DeviceSupportGet => out.push(Self::ok(id, json!({"families": self.support}))),
            Req::DeviceSupportSet { family, enabled } => {
                if FAMILIES.iter().any(|f| f.0 == family) {
                    let events = self.set_support(family, *enabled);
                    out.push(Self::ok(id, json!({"families": self.support})));
                    out.extend(events);
                } else {
                    out.push(Self::err(id, "badvalue", "Unknown controller family."));
                }
            }
            Req::LightbarSet { profile, color } => match self.set_lightbar(profile, color) {
                Ok(()) => {
                    out.push(Self::ok(id, json!({})));
                    out.push(self.controllers_event());
                }
                Err((code, msg)) => out.push(Self::err(id, code, msg)),
            },
            Req::AutoProfileGet => out.push(Self::ok(id, json!({"rules": self.auto_rules}))),
            Req::AutoProfileSet { rules } => {
                self.auto_rules = rules.clone();
                out.push(Self::ok(id, json!({"rules": self.auto_rules})));
            }
            Req::LogExport { path } => {
                let text: String = self.log.iter().map(|l| format!("{} {:?} {}\n", l.time, l.level, l.msg)).collect();
                match std::fs::write(path, text) {
                    Ok(()) => out.push(Self::ok(id, json!({}))),
                    Err(e) => out.push(Self::err(id, "io", &e.to_string())),
                }
            }
        }
        out
    }

    /// Advances the fake world by `dt` seconds and returns what it emits.
    pub fn tick(&mut self, dt: f32) -> Vec<Event> {
        self.t += dt;
        self.since_link += dt;
        self.since_log += dt;
        self.since_drain += dt;
        let mut out = vec![];
        if !self.running {
            return out;
        }
        // 1 s to let go and 5 s of samples, as in the core
        let moved = self.moved;
        self.calibrating.retain_mut(|(slot, run)| {
            let before = (*run * 4.0) as u32;
            *run += dt;
            let (state, progress) = match *run {
                r if moved && r >= 2.0 => (GyroState::Failed, 0.0),
                r if r >= 6.0 => (GyroState::Done, 1.0),
                r => (GyroState::Calibrating, r / 6.0),
            };
            let running = state == GyroState::Calibrating;
            if !running || (*run * 4.0) as u32 != before {
                out.push(Event::GyroCalibration { slot: *slot, state, progress });
            }
            running
        });
        for &i in &self.subscribed {
            let mut input = fake_input(i, self.t);
            if self.still {
                (input.gyro, input.accel) = ([0.0; 3], [0.0, -1.0, 0.0]);
            }
            out.push(Event::Input(input));
        }
        if self.since_link >= 2.0 {
            self.since_link = 0.0;
            for c in &self.controllers {
                let wobble = (self.t * 0.7 + c.index as f32).sin();
                let latency = if c.conn == Conn::USB { 1.5 } else { 8.0 + 3.0 * wobble };
                let drops = if c.kind == Kind::GenericHid { 14 } else if c.conn == Conn::USB { 0 } else { 2 };
                out.push(Event::Link { index: c.index, latency_ms: (latency * 10.0).round() / 10.0, drops_last_hour: drops });
            }
        }
        if self.since_drain >= 30.0 {
            self.since_drain = 0.0;
            for c in self.controllers.iter_mut().filter(|c| !c.charging && c.battery > 1) {
                c.battery -= 1;
            }
            out.push(self.controllers_event());
        }
        if let Some(left) = self.gesture_in.as_mut() {
            *left -= dt;
            if *left <= 0.0 {
                self.gesture_in = Some(12.0);
                out.extend(self.gesture());
            }
        }
        if self.since_log >= 6.0 {
            self.since_log = 0.0;
            self.log_n += 1;
            let n = self.log_n;
            let (lvl, m) = match n % 4 {
                0 => ("warn", format!("Nyx Joy-Con: late report #{n}")),
                _ => ("info", format!("Heartbeat {n}")),
            };
            out.push(self.push_log(lvl, &m));
        }
        out
    }
}

impl Default for MockCore {
    fn default() -> Self {
        Self::new()
    }
}

fn sample_rules() -> Vec<AutoRule> {
    let mut racing = AutoRule::new();
    racing.path = r"C:\Games\Forza Horizon 5\ForzaHorizon5.exe".into();
    racing.apply_to_all = true;
    racing.profiles[0] = "Racing".into();
    let mut platformer = AutoRule::new();
    platformer.path = r"*hollow_knight.exe".into();
    platformer.profiles[0] = "Platformer".into();
    platformer.profiles[1] = "Xbox".into();
    platformer.enabled = false;
    vec![racing, platformer]
}

fn line(level: &str, msg: &str) -> LogLine {
    LogLine {
        time: now_iso(),
        level: match level {
            "warn" => Level::Warn,
            "error" => Level::Error,
            _ => Level::Info,
        },
        msg: msg.into(),
    }
}

/// UTC time as ISO-8601 (no chrono needed).
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // civil-from-days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Sticks circle, triggers pulse, buttons cycle.
pub fn fake_input(index: u32, t: f32) -> Input {
    let ph = index as f32 * 0.9;
    let stick = |a: f32| (127.5 + 100.0 * a) as u8;
    let step = ((t * 1.5) as usize + index as usize) % 20;
    let trig = |a: f32| (a.sin().abs().powi(3) * 255.0) as u8;
    // a swipe across the touchpad for 0.9 s of every 1.6, with a second
    // finger every other time
    let (cycle, phase) = (((t + ph) / 1.6) as u32, (t + ph) % 1.6);
    let mut touch = vec![];
    if phase < 0.9 {
        let p = phase / 0.9;
        let id = (cycle % 60 * 2) as u8;
        touch.push(Touch { id, x: 0.1 + 0.8 * p, y: 0.7 - 0.4 * (p * std::f32::consts::PI).sin() });
        if cycle % 2 == 1 {
            touch.push(Touch { id: id + 1, x: 0.9 - 0.6 * p, y: 0.8 - 0.1 * p });
        }
    }
    Input {
        touch,
        index,
        lx: stick((t * 1.3 + ph).cos()),
        ly: stick((t * 1.3 + ph).sin()),
        rx: stick((t * 0.8 + ph).sin() * 0.7),
        ry: stick((t * 0.8 + ph).cos() * 0.7),
        l2: trig(t * 0.9 + ph),
        r2: trig(t * 0.6 + ph),
        buttons: (1u32 << step) | if ((t * 3.0) as u32) % 5 == 0 { 1 } else { 0 },
        gyro: [20.0 * (t * 0.7 + ph).cos(), 45.0 * (t * 1.1 + ph).sin(), 25.0 * (t * 0.9 + ph).cos()],
        // gravity for a pad rocking side to side and nodding
        accel: {
            let (roll, pitch) = (0.35 * (t * 0.9 + ph).sin(), 0.35 * (t * 0.7 + ph).sin());
            [roll.sin() * pitch.cos(), -roll.cos() * pitch.cos(), -pitch.sin()]
        },
    }
}

/// The mock's thread: same channels as the real client.
pub fn run(cmds: Receiver<Cmd>, tx: Sender<CoreEvent>, ctx: Context) {
    let send = |ev: CoreEvent| {
        let ok = tx.send(ev).is_ok();
        ctx.request_repaint();
        ok
    };
    let mut core = MockCore::new();
    if !send(CoreEvent::State(ConnState::Connecting)) {
        return;
    }
    // pretend the handshake happened
    for ev in core.handle(1, &Req::Hello { proto: PROTO, client: CLIENT.into() }) {
        let ev = match ev {
            Event::Ok { .. } => CoreEvent::State(ConnState::Connected { core: "mock-0.1".into() }),
            e => CoreEvent::Msg(e),
        };
        if !send(ev) {
            return;
        }
    }
    let mut last = Instant::now();
    loop {
        match cmds.recv_timeout(Duration::from_millis(16)) {
            Ok(Cmd::Send(id, req)) => {
                for ev in core.handle(id, &req) {
                    if !send(CoreEvent::Msg(ev)) {
                        return;
                    }
                }
            }
            Ok(Cmd::Retry) => {}
            Ok(Cmd::Restart) => {
                for ev in core.handle(1, &Req::Restart) {
                    if !matches!(ev, Event::Ok { .. }) && !send(CoreEvent::Msg(ev)) {
                        return;
                    }
                }
            }
            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        if dt >= 0.016 {
            last = now;
            for ev in core.tick(dt) {
                if !send(CoreEvent::Msg(ev)) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_ok(e: &Event, id: u32) -> bool {
        matches!(e, Event::Ok { id: i, .. } if *i == id)
    }
    fn is_err(e: &Event, id: u32) -> bool {
        matches!(e, Event::Err { id: i, .. } if *i == id)
    }

    #[test]
    fn hello_gives_ok_snapshot_and_log() {
        let mut m = MockCore::new();
        let ev = m.handle(1, &Req::Hello { proto: 1, client: "t".into() });
        assert!(is_ok(&ev[0], 1));
        match &ev[1] {
            Event::Snapshot { controllers, slots, profiles, settings, running, blocked, support } => {
                assert_eq!(blocked[0].family, "DualSense");
                assert!(!support["DualSense"] && support["DS4"]);
                assert_eq!(controllers.len(), 6); // DS4, a linked pair, Nyx, two standalone Joy-Cons
                assert_eq!(slots.len(), 8);
                assert!(profiles.contains(&"Default".to_string()));
                assert!(!settings.is_empty());
                assert!(running);
            }
            e => panic!("{e:?}"),
        }
        assert!(matches!(ev[2], Event::Logbatch { .. }));
    }

    #[test]
    fn turning_dualsense_on_brings_the_waiting_controller_in() {
        let mut m = MockCore::new();
        let ev = m.handle(1, &Req::DeviceSupportSet { family: "DualSense".into(), enabled: true });
        assert!(is_ok(&ev[0], 1));
        assert!(ev.iter().any(|e| matches!(e, Event::Controllers { controllers, blocked }
            if blocked.is_empty() && controllers.iter().any(|c| c.kind == Kind::DualSense))));
        // off again keeps the connected one, as the core does
        m.handle(2, &Req::DeviceSupportSet { family: "DualSense".into(), enabled: false });
        assert!(m.controllers.iter().any(|c| c.kind == Kind::DualSense));
        assert!(is_err(&m.handle(3, &Req::DeviceSupportSet { family: "Wiimote".into(), enabled: true })[0], 3));
    }

    #[test]
    fn has_the_three_kinds_of_controller() {
        let m = MockCore::new();
        assert!(m.controllers.iter().any(|c| c.kind == Kind::DS4 && c.conn == Conn::USB));
        assert!(m.controllers.iter().any(|c| c.kind == Kind::JoyConL && c.paired_with == Some(2)));
        assert!(m.controllers.iter().any(|c| c.kind == Kind::JoyConR && c.paired_with == Some(1)));
        assert!(m.controllers.iter().any(|c| c.kind == Kind::GenericHid && c.name.contains("Nyx")));
    }

    #[test]
    fn set_profile_updates_controller() {
        let mut m = MockCore::new();
        let ev = m.handle(5, &Req::SetProfile { index: 0, profile: "Xbox".into() });
        assert!(is_ok(&ev[0], 5));
        assert_eq!(m.controllers[0].profile, "Xbox");
        assert!(matches!(ev[1], Event::Controllers { .. }));
        assert!(is_err(&m.handle(6, &Req::SetProfile { index: 0, profile: "Nope".into() })[0], 6));
    }

    #[test]
    fn profile_lifecycle() {
        let mut m = MockCore::new();
        assert!(is_ok(&m.handle(1, &Req::ProfileCreate { name: "New".into() })[0], 1));
        assert!(is_err(&m.handle(2, &Req::ProfileCreate { name: "New".into() })[0], 2));
        assert!(is_ok(&m.handle(3, &Req::ProfileDuplicate { name: "New".into(), new_name: "Copy".into() })[0], 3));
        assert!(is_ok(&m.handle(4, &Req::ProfileRename { name: "Copy".into(), new_name: "Renamed".into() })[0], 4));
        assert!(m.has_profile("Renamed") && !m.has_profile("Copy"));
        let got = m.handle(5, &Req::ProfileGet { name: "Renamed".into() });
        assert!(matches!(&got[0], Event::Ok { rest, .. } if rest["xml"].as_str().is_some_and(|x| x.contains("<DS4Windows "))));
        m.handle(6, &Req::SetProfile { index: 0, profile: "Renamed".into() });
        assert!(is_ok(&m.handle(7, &Req::ProfileDelete { name: "Renamed".into() })[0], 7));
        assert_eq!(m.controllers[0].profile, "Default");
        assert!(is_err(&m.handle(8, &Req::ProfileDelete { name: "Default".into() })[0], 8));
        let put = m.handle(9, &Req::ProfilePut { name: "Imported".into(), xml: "<x/>".into() });
        assert!(is_ok(&put[0], 9) && m.has_profile("Imported"));
    }

    #[test]
    fn gyro_calibration_runs_to_done_or_moved() {
        for (moved, end) in [(false, GyroState::Done), (true, GyroState::Failed)] {
            let mut m = MockCore::new();
            m.moved = moved;
            let ev = m.handle(1, &Req::GyroCalibrate { slot: 0 });
            assert!(is_ok(&ev[0], 1));
            assert!(matches!(ev[1], Event::GyroCalibration { slot: 0, state: GyroState::Calibrating, .. }));
            let states: Vec<GyroState> = (0..70)
                .flat_map(|_| m.tick(0.1))
                .filter_map(|e| match e {
                    Event::GyroCalibration { state, .. } => Some(state),
                    _ => None,
                })
                .collect();
            assert_eq!(states.last(), Some(&end));
        }
        assert!(is_err(&MockCore::new().handle(2, &Req::GyroCalibrate { slot: 99 })[0], 2));
    }

    #[test]
    fn slot_and_settings() {
        let mut m = MockCore::new();
        let ev = m.handle(1, &Req::SlotSet { slot: 4, ty: OutputType::DS4, permanent: true });
        assert!(is_ok(&ev[0], 1) && matches!(ev[1], Event::Slots { .. }));
        assert_eq!(m.slots[3].ty, OutputType::DS4);
        assert!(m.slots[3].permanent);
        assert!(is_err(&m.handle(2, &Req::SlotSet { slot: 99, ty: OutputType::X360, permanent: false })[0], 2));
        assert!(is_ok(&m.handle(3, &Req::SettingsSet { key: "flashWhenLateAt".into(), value: json!(750) })[0], 3));
        assert_eq!(m.settings["flashWhenLateAt"], json!(750));
        assert!(is_err(&m.handle(4, &Req::SettingsSet { key: "bogus".into(), value: json!(1) })[0], 4));
    }

    #[test]
    fn input_only_while_subscribed() {
        let mut m = MockCore::new();
        assert!(!m.tick(0.02).iter().any(|e| matches!(e, Event::Input(_))));
        m.handle(1, &Req::SubscribeInput { index: 0 });
        let ev = m.tick(0.02);
        assert!(ev.iter().any(|e| matches!(e, Event::Input(i) if i.index == 0)));
        m.handle(2, &Req::UnsubscribeInput { index: 0 });
        assert!(!m.tick(0.02).iter().any(|e| matches!(e, Event::Input(_))));
    }

    #[test]
    fn link_events_every_two_seconds() {
        let mut m = MockCore::new();
        assert!(!m.tick(1.0).iter().any(|e| matches!(e, Event::Link { .. })));
        let links = m.tick(1.1).into_iter().filter(|e| matches!(e, Event::Link { .. })).count();
        assert_eq!(links, 6);
    }

    #[test]
    fn disconnect_removes_controller() {
        let mut m = MockCore::new();
        let ev = m.handle(1, &Req::ControllerDisconnect { index: 3 });
        assert!(is_ok(&ev[0], 1));
        assert_eq!(m.controllers.len(), 5);
        assert!(is_err(&m.handle(2, &Req::ControllerDisconnect { index: 3 })[0], 2));
    }

    #[test]
    fn stop_and_start() {
        let mut m = MockCore::new();
        m.handle(1, &Req::Stop);
        assert!(!m.running);
        assert!(m.tick(5.0).is_empty());
        m.handle(2, &Req::Start);
        assert!(m.running);
    }

    #[test]
    fn iso_time_shape() {
        let t = now_iso();
        assert_eq!(t.len(), 20);
        assert!(t.ends_with('Z') && &t[10..11] == "T");
    }

    #[test]
    fn fake_input_in_range_and_moves() {
        assert!((0..40).any(|n| fake_input(0, n as f32 * 0.1).touch.len() == 2), "the mock swipes");
        assert!((0..40).flat_map(|n| fake_input(0, n as f32 * 0.1).touch).all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y)));
        let a = fake_input(0, 0.0);
        let b = fake_input(0, 1.0);
        assert_ne!((a.lx, a.ly), (b.lx, b.ly));
        assert!(a.buttons != 0);
    }

    fn joy(m: &MockCore, i: u32) -> JoyCon {
        m.controllers.iter().find(|c| c.index == i).and_then(|c| c.joy_con.clone()).unwrap()
    }

    #[test]
    fn unlink_then_undo_restores_the_pair_and_its_owner() {
        let mut m = MockCore::new();
        let ev = m.handle(1, &Req::JoyconUnlink { index: 2 });
        assert!(is_ok(&ev[0], 1));
        assert!(ev.iter().any(|e| matches!(e, Event::Controllers { .. })));
        assert!(!joy(&m, 1).linked && !joy(&m, 2).linked && joy(&m, 1).can_link);
        // the freed half gets a pad of its own
        assert!(m.slots.iter().any(|s| s.input_index == Some(2)));
        assert!(is_err(&m.handle(2, &Req::JoyconUnlink { index: 2 })[0], 2));
        assert!(is_ok(&m.handle(3, &Req::JoyconLink { index: 1, partner: Some(2) })[0], 3));
        assert!(joy(&m, 1).owner && !joy(&m, 2).owner);
        assert_eq!(joy(&m, 2).partner, Some(1));
        assert!(m.slots.iter().all(|s| s.input_index != Some(2)));
    }

    #[test]
    fn link_without_a_partner_is_direct_or_ambiguous() {
        let mut m = MockCore::new();
        assert!(is_ok(&m.handle(1, &Req::JoyconLink { index: 4, partner: None })[0], 1));
        assert_eq!(joy(&m, 4).partner, Some(5));
        let mut m = MockCore::new();
        m.handle(1, &Req::JoyconUnlink { index: 1 });
        match &m.handle(2, &Req::JoyconLink { index: 4, partner: None })[0] {
            Event::Err { code, candidates, .. } => {
                assert_eq!(code, "ambiguous");
                assert_eq!(candidates, &vec![2, 5]);
            }
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn hold_identify_and_gesture() {
        let mut m = MockCore::new();
        assert!(is_ok(&m.handle(1, &Req::JoyconSetHold { index: 4, hold: Hold::Horizontal })[0], 1));
        assert_eq!(joy(&m, 4).hold, Hold::Horizontal);
        assert!(is_err(&m.handle(2, &Req::JoyconSetHold { index: 0, hold: Hold::Vertical })[0], 2));
        assert!(is_ok(&m.handle(3, &Req::ControllerIdentify { index: 4 })[0], 3));
        let ev = m.gesture();
        assert_eq!(ev.last(), Some(&Event::JoyconGesture { kind: GestureKind::Unlinked, indices: vec![1, 2] }));
        let ev = m.gesture();
        assert!(matches!(ev.last(), Some(Event::JoyconGesture { kind: GestureKind::Linked, .. })));
        assert!(is_ok(&m.handle(4, &Req::SettingsSet { key: "joyConPairing".into(), value: json!("manual") })[0], 4));
    }
}
