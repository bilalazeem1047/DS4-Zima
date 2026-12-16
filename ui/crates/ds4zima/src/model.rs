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
    pub slots: Vec<Slot>,
    pub profiles: Vec<String>,
    pub settings: Settings,
    pub log: Vec<LogLine>,
    /// Bumped whenever `log` changes (lets the Log page cache its filter).
    pub log_rev: u64,
    pub links: HashMap<u32, Link>,
    pub inputs: HashMap<u32, Input>,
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
}

impl Default for Model {
    fn default() -> Self {
        Model {
            conn: ConnState::Connecting,
            have_snapshot: false,
            running: false,
            controllers: vec![],
            slots: vec![],
            profiles: vec![],
            settings: Settings::new(),
            log: vec![],
            log_rev: 0,
            links: HashMap::new(),
            inputs: HashMap::new(),
        }
    }
}

impl Model {
    pub fn set_state(&mut self, s: ConnState) {
        if !matches!(s, ConnState::Connected { .. }) {
            self.inputs.clear();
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
            Event::Snapshot { controllers, slots, profiles, settings, running } => {
                self.controllers = controllers.clone();
                self.slots = slots.clone();
                self.profiles = profiles.clone();
                self.settings = settings.clone();
                self.running = *running;
                self.have_snapshot = true;
            }
            Event::Controllers { controllers } => {
                self.controllers = controllers.clone();
                let alive: Vec<u32> = controllers.iter().map(|c| c.index).collect();
                self.links.retain(|i, _| alive.contains(i));
                self.inputs.retain(|i, _| alive.contains(i));
            }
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
            Event::Link { index, latency_ms, drops_last_hour } => {
                self.links.insert(*index, Link { latency_ms: *latency_ms, drops_last_hour: *drops_last_hour });
            }
            Event::Ok { .. } | Event::Err { .. } | Event::Busy | Event::Unknown => {}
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
            let mate = c.paired_with.and_then(|p| self.controllers.iter().find(|o| o.index == p && o.index != c.index));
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

    /// Which controller a slot is fed by, by name.
    pub fn slot_source(&self, s: &Slot) -> Option<&str> {
        let i = s.input_index?;
        self.controllers.iter().find(|c| c.index == i).map(|c| c.name.as_str())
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
        assert_eq!(m.controllers.len(), 4);
        assert_eq!(m.slots.len(), 8);
    }

    #[test]
    fn joy_con_halves_become_one_card() {
        let m = loaded();
        let cards = m.cards();
        assert_eq!(cards.len(), 3);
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
        assert_eq!(cards.len(), 3);
        assert!(cards.iter().any(|c| c.main.kind == Kind::JoyConPair && c.is_pair()));
    }

    #[test]
    fn controllers_event_drops_stale_links_and_inputs() {
        let mut m = loaded();
        m.apply(&Event::Link { index: 3, latency_ms: 5.0, drops_last_hour: 1 });
        m.apply(&Event::Input(crate::mock::fake_input(3, 0.0)));
        let keep: Vec<Controller> = m.controllers.iter().filter(|c| c.index != 3).cloned().collect();
        m.apply(&Event::Controllers { controllers: keep });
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
        m.set_state(ConnState::Lost);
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
