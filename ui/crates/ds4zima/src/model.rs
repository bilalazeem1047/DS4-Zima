//! What the UI knows about the core, built up from its events.
use crate::core::ConnState;
use crate::protocol::*;
use std::collections::HashMap;

pub const LOG_CAP: usize = 5000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Link {
    pub latency_ms: f32,
    pub drops_last_hour: u32,
}

pub struct Model {
    pub conn: ConnState,
    pub have_snapshot: bool,
    pub running: bool,
    pub controllers: Vec<Controller>,
    /// Connected controllers ignored because their family is off.
    pub blocked: Vec<Blocked>,
    /// Empty when the core is older than v1.2.
    pub support: Support,
    pub slots: Vec<Slot>,
    pub profiles: Vec<String>,
    pub settings: Settings,
    pub log: Vec<LogLine>,
    /// Bumped whenever `log` changes (lets the Log page cache its filter).
    pub log_rev: u64,
    pub links: HashMap<u32, Link>,
    pub inputs: HashMap<u32, Input>,
    /// Requested gyro calibrations: state and progress (0..1) by controller.
    pub gyro: HashMap<u32, (GyroState, f32)>,
}

/// What one card on the Controllers page shows: a controller, plus the
/// other half when two Joy-Cons are joined.
#[derive(Clone, Debug, PartialEq)]
pub struct CardGroup {
    pub main: Controller,
    pub other: Option<Controller>,
}

impl CardGroup {
    pub fn is_pair(&self) -> bool {
        self.other.is_some() || self.main.kind == Kind::JoyConPair
    }

    /// The half that owns the profile and the virtual pad (the card shows its data).
    pub fn owner(&self) -> &Controller {
        match &self.other {
            Some(o) if o.joy_con.as_ref().is_some_and(|j| j.owner) => o,
            _ => &self.main,
        }
    }

    /// A Joy-Con that is not joined to another.
    pub fn is_standalone_joycon(&self) -> bool {
        self.other.is_none() && self.main.joy_con.as_ref().is_some_and(|j| !j.linked)
    }
}

impl Default for Model {
    fn default() -> Self {
        Model {
            conn: ConnState::Connecting,
            have_snapshot: false,
            running: false,
            controllers: vec![],
            blocked: vec![],
            support: Support::new(),
            slots: vec![],
            profiles: vec![],
            settings: Settings::new(),
            log: vec![],
            log_rev: 0,
            links: HashMap::new(),
            inputs: HashMap::new(),
            gyro: HashMap::new(),
        }
    }
}

impl Model {
    pub fn set_state(&mut self, s: ConnState) {
        if !matches!(s, ConnState::Connected { .. }) {
            self.inputs.clear();
            self.gyro.clear();
        }
        self.conn = s;
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.conn, ConnState::Connected { .. })
    }

    /// Folds one core event into the model. Replies (`ok`/`err`) are not
    /// state; the app handles them.
    pub fn apply(&mut self, ev: &Event) {
        match ev {
            Event::Snapshot { controllers, blocked, support, slots, profiles, settings, running } => {
                self.blocked = blocked.clone();
                self.support = support.clone();
                self.controllers = controllers.clone();
                self.slots = slots.clone();
                self.profiles = profiles.clone();
                self.settings = settings.clone();
                self.running = *running;
                self.have_snapshot = true;
                // the core sends the calibrations again after a snapshot
                self.gyro.clear();
            }
            Event::Controllers { controllers, blocked } => {
                self.blocked = blocked.clone();
                self.controllers = controllers.clone();
                let alive: Vec<u32> = controllers.iter().map(|c| c.index).collect();
                self.links.retain(|i, _| alive.contains(i));
                self.inputs.retain(|i, _| alive.contains(i));
                self.gyro.retain(|i, _| alive.contains(i));
            }
            Event::DeviceSupport { families } => self.support = families.clone(),
            Event::Slots { slots } => self.slots = slots.clone(),
            Event::Profiles { profiles } => self.profiles = profiles.clone(),
            Event::Input(i) => {
                self.inputs.insert(i.index, i.clone());
            }
            Event::Log(l) => self.push_log(l.clone()),
            Event::Logbatch { lines } => {
                self.log = lines.clone();
                self.trim_log();
            }
            Event::GyroCalibration { slot, state, progress } => {
                self.gyro.insert(*slot, (*state, *progress));
            }
            Event::Link { index, latency_ms, drops_last_hour } => {
                self.links.insert(*index, Link { latency_ms: *latency_ms, drops_last_hour: *drops_last_hour });
            }
            // a gesture only announces; the `controllers` event carries the change
            Event::Ok { .. } | Event::Err { .. } | Event::JoyconGesture { .. } | Event::Busy | Event::Unknown => {}
        }
    }

    fn push_log(&mut self, l: LogLine) {
        self.log.push(l);
        self.trim_log();
    }

    fn trim_log(&mut self) {
        self.log_rev += 1;
        if self.log.len() > LOG_CAP {
            let extra = self.log.len() - LOG_CAP;
            self.log.drain(..extra);
        }
    }

    /// Controllers as cards: joined Joy-Cons (a `JoyConPair`, or an L and an R
    /// that point at each other) become one card.
    pub fn cards(&self) -> Vec<CardGroup> {
        let mut used = vec![];
        let mut out = vec![];
        for c in &self.controllers {
            if used.contains(&c.index) {
                continue;
            }
            let mate_index = match &c.joy_con {
                Some(j) if j.linked => j.partner,
                Some(_) => None,
                None => c.paired_with,
            };
            let mate = mate_index.and_then(|p| self.controllers.iter().find(|o| o.index == p && o.index != c.index));
            let joinable = |k: Kind| matches!(k, Kind::JoyConL | Kind::JoyConR | Kind::JoyConPair);
            match mate {
                Some(m) if joinable(c.kind) && joinable(m.kind) && !used.contains(&m.index) => {
                    used.push(c.index);
                    used.push(m.index);
                    // the left half (or the pair itself) leads
                    let (main, other) = if c.kind == Kind::JoyConR && m.kind == Kind::JoyConL { (m, c) } else { (c, m) };
                    out.push(CardGroup { main: main.clone(), other: Some(other.clone()) });
                }
                _ => {
                    used.push(c.index);
                    out.push(CardGroup { main: c.clone(), other: None });
                }
            }
        }
        out
    }

    pub fn controller(&self, index: u32) -> Option<&Controller> {
        self.controllers.iter().find(|c| c.index == index)
    }

    /// Standalone Joy-Cons of the opposite side of `index` (the ones it could link to).
    pub fn link_candidates(&self, index: u32) -> Vec<&Controller> {
        let Some(side) = self.controller(index).and_then(|c| c.joy_con.as_ref()).map(|j| j.side) else {
            return vec![];
        };
        self.controllers
            .iter()
            .filter(|c| c.index != index && c.joy_con.as_ref().is_some_and(|j| !j.linked && j.side == side.other()))
            .collect()
    }

    /// How many standalone Joy-Cons there are, and whether any pair is joined.
    pub fn joycon_counts(&self) -> (usize, usize) {
        let standalone = self.controllers.iter().filter(|c| c.joy_con.as_ref().is_some_and(|j| !j.linked)).count();
        let linked = self.controllers.iter().filter(|c| c.joy_con.as_ref().is_some_and(|j| j.linked)).count() / 2;
        (standalone, linked)
    }

    /// Which controller a slot is fed by, by name.
    pub fn slot_source(&self, s: &Slot) -> Option<&str> {
        let i = s.input_index?;
        self.controllers.iter().find(|c| c.index == i).map(|c| c.name.as_str())
    }
}

/// Joins two standalone Joy-Cons of opposite sides in `cs`; `index` becomes the
/// owner and keeps its profile and pad. Used for the instant on-screen change
/// (the core's own `controllers` event replaces it) and by the mock core.
pub fn link_joycons(cs: &mut [Controller], index: u32, partner: u32) -> Result<(), String> {
    let side_of = |i: u32| cs.iter().find(|c| c.index == i).and_then(|c| c.joy_con.as_ref());
    let (a, b) = (side_of(index), side_of(partner));
    let (Some(a), Some(b)) = (a, b) else { return Err("That is not a Joy-Con.".into()) };
    if a.linked || b.linked {
        return Err("One of those Joy-Cons is already linked.".into());
    }
    if a.side == b.side {
        return Err("A pair needs one left and one right Joy-Con.".into());
    }
    for c in cs.iter_mut() {
        let own = c.index == index;
        if !own && c.index != partner {
            continue;
        }
        let other = if own { partner } else { index };
        c.paired_with = Some(other);
        if let Some(j) = c.joy_con.as_mut() {
            j.linked = true;
            j.partner = Some(other);
            j.owner = own;
        }
        if !own {
            c.output_slot = None;
            c.output_type = OutputType::None;
        }
    }
    refresh_can_link(cs);
    Ok(())
}

/// Splits the pair that `index` belongs to into two standalone Joy-Cons.
/// Returns the two indices (owner first).
pub fn unlink_joycons(cs: &mut [Controller], index: u32) -> Result<(u32, u32), String> {
    let partner = cs.iter().find(|c| c.index == index).and_then(|c| c.joy_con.as_ref()).filter(|j| j.linked).and_then(|j| j.partner);
    let Some(partner) = partner else { return Err("That Joy-Con is not linked.".into()) };
    let owner_is_index = cs.iter().find(|c| c.index == index).and_then(|c| c.joy_con.as_ref()).is_some_and(|j| j.owner);
    let (owner, freed) = if owner_is_index { (index, partner) } else { (partner, index) };
    let owner_type = cs.iter().find(|c| c.index == owner).map(|c| c.output_type).unwrap_or(OutputType::X360);
    for c in cs.iter_mut().filter(|c| c.index == owner || c.index == freed) {
        c.paired_with = None;
        if let Some(j) = c.joy_con.as_mut() {
            j.linked = false;
            j.partner = None;
            j.owner = false;
        }
        if c.index == freed {
            c.profile = "Default".into();
            c.output_type = owner_type;
            c.output_slot = None;
        }
    }
    refresh_can_link(cs);
    Ok((owner, freed))
}

/// Recomputes `canLink` the way the core defines it.
pub fn refresh_can_link(cs: &mut [Controller]) {
    let free: Vec<(u32, Side)> = cs.iter().filter_map(|c| c.joy_con.as_ref().filter(|j| !j.linked).map(|j| (c.index, j.side))).collect();
    for c in cs.iter_mut() {
        if let Some(j) = c.joy_con.as_mut() {
            j.can_link = !j.linked && free.iter().any(|(_, s)| *s == j.side.other());
        }
    }
}

/// "flashWhenLateAt" -> "Flash when late at".
pub fn humanize(key: &str) -> String {
    let mut out = String::new();
    for (i, ch) in key.chars().enumerate() {
        if ch == '_' || ch == '.' {
            out.push(' ');
        } else if ch.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(ch.to_lowercase());
        } else if i == 0 {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// "2026-12-16T10:11:12Z" -> "10:11:12".
pub fn short_time(iso: &str) -> &str {
    iso.get(11..19).unwrap_or(iso)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCore;

    fn loaded() -> Model {
        let mut m = Model::default();
        m.apply(&MockCore::new().snapshot());
        m
    }

    #[test]
    fn snapshot_fills_model() {
        let m = loaded();
        assert!(m.have_snapshot && m.running);
        assert_eq!(m.controllers.len(), 6);
        assert_eq!(m.slots.len(), 8);
    }

    #[test]
    fn joy_con_halves_become_one_card() {
        let m = loaded();
        let cards = m.cards();
        assert_eq!(cards.len(), 5);
        let pair = cards.iter().find(|c| c.is_pair()).unwrap();
        assert_eq!(pair.main.kind, Kind::JoyConL);
        assert_eq!(pair.other.as_ref().unwrap().kind, Kind::JoyConR);
    }

    #[test]
    fn a_pair_entry_without_its_mate_is_still_a_pair_card() {
        let mut m = loaded();
        m.controllers.retain(|c| c.index != 2);
        m.controllers[1].kind = Kind::JoyConPair;
        let cards = m.cards();
        assert_eq!(cards.len(), 5);
        assert!(cards.iter().any(|c| c.main.kind == Kind::JoyConPair && c.is_pair()));
    }

    #[test]
    fn controllers_event_drops_stale_links_and_inputs() {
        let mut m = loaded();
        m.apply(&Event::Link { index: 3, latency_ms: 5.0, drops_last_hour: 1 });
        m.apply(&Event::Input(crate::mock::fake_input(3, 0.0)));
        let keep: Vec<Controller> = m.controllers.iter().filter(|c| c.index != 3).cloned().collect();
        m.apply(&Event::Controllers { controllers: keep, blocked: vec![] });
        assert!(m.links.is_empty() && m.inputs.is_empty());
    }

    #[test]
    fn log_is_capped() {
        let mut m = Model::default();
        for i in 0..LOG_CAP + 10 {
            m.apply(&Event::Log(LogLine { time: "t".into(), level: Level::Info, msg: i.to_string() }));
        }
        assert_eq!(m.log.len(), LOG_CAP);
        assert_eq!(m.log[0].msg, "10");
    }

    #[test]
    fn losing_the_core_clears_live_input() {
        let mut m = loaded();
        m.apply(&Event::Input(crate::mock::fake_input(0, 0.0)));
        m.set_state(ConnState::Restarting(String::new()));
        assert!(m.inputs.is_empty() && !m.is_connected());
    }

    #[test]
    fn labels() {
        assert_eq!(humanize("flashWhenLateAt"), "Flash when late at");
        assert_eq!(humanize("profiles_path"), "Profiles path");
        assert_eq!(short_time("2026-12-16T10:11:12Z"), "10:11:12");
        assert_eq!(short_time("x"), "x");
    }
}
