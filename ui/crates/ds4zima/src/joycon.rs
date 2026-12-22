//! Joy-Con linking: what a click on Link does, which drops are allowed,
//! when a pair appeared or split (so the page can animate it), the
//! rate limit for identify, and the dismissed tip. No drawing here.
use crate::model::Model;
use crate::protocol::Hold;
use eframe::egui::{Id, Pos2};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// What pressing Link on a standalone Joy-Con should do.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkPlan {
    /// Not possible (not a standalone Joy-Con, or no opposite half around).
    Nothing,
    /// Exactly one candidate: link at once.
    Direct { index: u32, partner: u32 },
    /// Several candidates: let the user pick.
    Pick(Vec<u32>),
}

pub fn plan_link(model: &Model, index: u32) -> LinkPlan {
    let standalone = model.controller(index).and_then(|c| c.joy_con.as_ref()).is_some_and(|j| !j.linked);
    if !standalone {
        return LinkPlan::Nothing;
    }
    let cands: Vec<u32> = model.link_candidates(index).iter().map(|c| c.index).collect();
    match cands.as_slice() {
        [] => LinkPlan::Nothing,
        [one] => LinkPlan::Direct { index, partner: *one },
        _ => LinkPlan::Pick(cands),
    }
}

/// May `dragged` be dropped on `target` to link them? (both standalone, opposite sides)
pub fn can_drop(model: &Model, dragged: u32, target: u32) -> bool {
    dragged != target && model.link_candidates(dragged).iter().any(|c| c.index == target)
}

/// What the Undo button of a toast does.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    Link { index: u32, partner: u32 },
    Unlink { index: u32 },
}

/// The small card listing the candidates, anchored under the Link button.
#[derive(Clone, Debug)]
pub struct Picker {
    pub index: u32,
    pub candidates: Vec<u32>,
    pub anchor: Pos2,
    /// Just opened: the click that opened it must not close it.
    pub fresh: bool,
}

/// A pair that just joined or split, being animated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fx {
    pub a: u32,
    pub b: u32,
    pub split: bool,
}

impl Fx {
    /// The egui animation this change runs on.
    pub fn id(&self) -> Id {
        Id::unique(("joy-fx", self.a, self.b))
    }
}

/// Lets an action through at most once per `every` seconds per controller.
#[derive(Default)]
pub struct Throttle(HashMap<u32, f64>);

impl Throttle {
    pub fn allow(&mut self, index: u32, now: f64, every: f64) -> bool {
        match self.0.get(&index) {
            Some(&t) if now - t < every => false,
            _ => {
                self.0.insert(index, now);
                true
            }
        }
    }
}

pub struct JoyUi {
    pub picker: Option<Picker>,
    pub identify: Throttle,
    pub fx: Vec<Fx>,
    pub prev_pairs: Option<BTreeSet<(u32, u32)>>,
    pub hint_dismissed: bool,
    /// Where the Link button of the last clicked card was (for an `ambiguous` reply).
    pub last_anchor: Pos2,
    dir: PathBuf,
}

const HINT_FILE: &str = "joycon-tip-dismissed";

impl JoyUi {
    pub fn new(dir: &Path) -> JoyUi {
        JoyUi {
            picker: None,
            identify: Throttle::default(),
            fx: vec![],
            prev_pairs: None,
            hint_dismissed: dir.join(HINT_FILE).exists(),
            last_anchor: Pos2::ZERO,
            dir: dir.to_owned(),
        }
    }

    pub fn dismiss_hint(&mut self) {
        self.hint_dismissed = true;
        let _ = std::fs::write(self.dir.join(HINT_FILE), "1");
    }

    /// Notes which pairs exist now and returns the ones that appeared or split
    /// since the last call (none on the first call).
    pub fn track_pairs(&mut self, model: &Model) -> Vec<Fx> {
        let now = pairs_of(model);
        let mut out = vec![];
        if let Some(prev) = &self.prev_pairs {
            for &(a, b) in now.difference(prev) {
                out.push(Fx { a, b, split: false });
            }
            for &(a, b) in prev.difference(&now) {
                if model.controller(a).is_some() && model.controller(b).is_some() {
                    out.push(Fx { a, b, split: true });
                }
            }
        }
        self.prev_pairs = Some(now);
        out
    }
}

/// The joined pairs, as (low index, high index).
pub fn pairs_of(model: &Model) -> BTreeSet<(u32, u32)> {
    model.cards().iter().filter(|g| g.other.is_some()).map(|g| {
        let (a, b) = (g.main.index, g.other.as_ref().map_or(g.main.index, |o| o.index));
        (a.min(b), a.max(b))
    }).collect()
}

/// The tip shows with two or more standalone Joy-Cons and no pair, until dismissed.
pub fn show_tip(model: &Model, dismissed: bool) -> bool {
    let (standalone, linked) = model.joycon_counts();
    !dismissed && standalone >= 2 && linked == 0
}

pub fn hold_label(h: Hold) -> &'static str {
    match h {
        Hold::Vertical => "Upright",
        Hold::Horizontal => "Sideways",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCore;

    fn model() -> (MockCore, Model) {
        let mock = MockCore::new();
        let mut m = Model::default();
        m.apply(&mock.snapshot());
        (mock, m)
    }

    #[test]
    fn a_single_candidate_links_directly() {
        let (_, m) = model();
        // standalone L is 4, standalone R is 5
        assert_eq!(plan_link(&m, 4), LinkPlan::Direct { index: 4, partner: 5 });
        assert_eq!(plan_link(&m, 5), LinkPlan::Direct { index: 5, partner: 4 });
    }

    #[test]
    fn several_candidates_open_the_picker() {
        let (_, mut m) = model();
        let mut extra = m.controller(5).unwrap().clone();
        extra.index = 6;
        m.controllers.push(extra);
        crate::model::refresh_can_link(&mut m.controllers);
        assert_eq!(plan_link(&m, 4), LinkPlan::Pick(vec![5, 6]));
    }

    #[test]
    fn nothing_to_do_for_linked_halves_or_other_controllers() {
        let (_, m) = model();
        assert_eq!(plan_link(&m, 1), LinkPlan::Nothing); // linked pair half
        assert_eq!(plan_link(&m, 0), LinkPlan::Nothing); // DS4
        assert_eq!(plan_link(&m, 99), LinkPlan::Nothing);
    }

    #[test]
    fn drops_need_opposite_standalone_halves() {
        let (_, m) = model();
        assert!(can_drop(&m, 4, 5) && can_drop(&m, 5, 4));
        assert!(!can_drop(&m, 4, 4));
        assert!(!can_drop(&m, 4, 2)); // R but already linked
        assert!(!can_drop(&m, 4, 0));
    }

    #[test]
    fn identify_is_limited_to_once_a_second() {
        let mut t = Throttle::default();
        assert!(t.allow(4, 10.0, 1.0));
        assert!(!t.allow(4, 10.5, 1.0));
        assert!(t.allow(5, 10.5, 1.0)); // another controller is separate
        assert!(t.allow(4, 11.01, 1.0));
    }

    #[test]
    fn pair_changes_become_animations() {
        let (_, mut m) = model();
        let dir = std::env::temp_dir().join("ds4zima-joy-fx");
        let _ = std::fs::create_dir_all(&dir);
        let mut j = JoyUi::new(&dir);
        assert!(j.track_pairs(&m).is_empty()); // first look: nothing to animate
        assert!(j.track_pairs(&m).is_empty());
        crate::model::unlink_joycons(&mut m.controllers, 1).unwrap();
        assert_eq!(j.track_pairs(&m), vec![Fx { a: 1, b: 2, split: true }]);
        crate::model::link_joycons(&mut m.controllers, 4, 5).unwrap();
        assert_eq!(j.track_pairs(&m), vec![Fx { a: 4, b: 5, split: false }]);
        // a pair that disappears because a half was unplugged is not a split
        m.controllers.retain(|c| c.index != 5);
        assert!(j.track_pairs(&m).is_empty());
    }

    #[test]
    fn tip_rules_and_remembering_dismissal() {
        let (_, mut m) = model();
        assert!(!show_tip(&m, false)); // a pair exists
        crate::model::unlink_joycons(&mut m.controllers, 1).unwrap();
        assert!(show_tip(&m, false));
        assert!(!show_tip(&m, true));
        let dir = std::env::temp_dir().join("ds4zima-joy-tip");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut j = JoyUi::new(&dir);
        assert!(!j.hint_dismissed);
        j.dismiss_hint();
        assert!(JoyUi::new(&dir).hint_dismissed);
    }
}
