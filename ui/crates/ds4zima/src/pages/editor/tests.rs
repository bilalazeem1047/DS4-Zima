//! Headless checks: every section draws against the mock core, edits mark the
//! page dirty, Save writes through the core, leaving asks first.
use super::*;
use crate::app::App;
use crate::controls::vk_name;
use crate::profile_xml::{Binding, Layer};
use eframe::egui::{self, Event, Key, Modifiers, Pos2, RawInput, Rect};
use std::time::Duration;

struct Rig {
    ctx: egui::Context,
    app: App,
    t: f64,
}

impl Rig {
    fn new(dir: &str) -> Rig {
        let ctx = egui::Context::default();
        let d = std::env::temp_dir().join(dir);
        let _ = std::fs::create_dir_all(&d);
        let app = App::with_ctx(&ctx, d, true, None, None, false);
        let mut r = Rig { ctx, app, t: 0.0 };
        r.until(|a| a.model.have_snapshot);
        r
    }

    fn frame_with(&mut self, events: Vec<Event>) {
        self.t += 0.02;
        let mut input = RawInput::default();
        input.time = Some(self.t);
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1180.0, 760.0)));
        input.events = events;
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
    }

    fn frame(&mut self) {
        self.frame_with(vec![]);
    }

    fn until(&mut self, done: impl Fn(&App) -> bool) {
        for _ in 0..300 {
            if done(&self.app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
            self.frame();
        }
        panic!("timed out waiting for the mock core");
    }

    fn open(&mut self, name: &str) {
        self.app.page = Page::ProfileEdit(name.into());
        self.until(|a| a.editor.as_ref().is_some_and(|e| matches!(e.load, Load::Ready)));
    }

    fn ed(&mut self) -> &mut Editor {
        self.app.editor.as_mut().expect("editor is open")
    }

    fn draw(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }
}

#[test]
fn every_section_renders_against_the_mock() {
    let mut r = Rig::new("ds4zima-editor-smoke-1");
    for name in ["Default", "Xbox", "Platformer", "Racing"] {
        r.open(name);
        for s in Section::ALL {
            r.ed().section = s;
            r.draw(3);
        }
        // the section stays put (the lightbar is allowed here: no controller blocks it)
        assert_eq!(r.ed().section, Section::Advanced, "{name}");
    }
}

#[test]
fn mapping_draws_in_every_mode() {
    let mut r = Rig::new("ds4zima-editor-smoke-2");
    r.open("Platformer");
    r.ed().section = Section::Mapping;
    for layer in [Layer::Normal, Layer::Shift] {
        for view in [mapping::View::Diagram, mapping::View::List] {
            r.ed().map.layer = layer;
            r.ed().map.view = view;
            for c in crate::controls::CONTROLS {
                let doc = r.ed().doc.clone();
                r.ed().map.select(&doc, c.xml);
                r.ed().map.tab = mapping::Tab::ALL_FOR_TEST[(c.xml.len()) % 5];
                r.draw(1);
            }
        }
    }
    r.ed().map.view = mapping::View::List;
    r.ed().map.search = "mouse".into();
    r.draw(2);
}

#[test]
fn editing_marks_dirty_and_revert_clears_it() {
    let mut r = Rig::new("ds4zima-editor-dirty");
    r.open("Xbox");
    assert!(!r.ed().is_dirty());
    r.ed().doc.set_i("RumbleBoost", 77);
    assert!(r.ed().is_dirty());
    r.draw(2);
    r.app.apply_editor_action(Action::Revert, "Xbox");
    assert!(!r.ed().is_dirty());
    assert_eq!(r.ed().doc.i("RumbleBoost", 0), 120);
}

#[test]
fn save_writes_through_the_core_and_reloads() {
    let mut r = Rig::new("ds4zima-editor-save");
    r.open("Xbox");
    r.ed().doc.set_binding(Layer::Normal, "Cross", &Binding::Button("Right Mouse Button".into()), None);
    r.ed().doc.set_i("LSDeadZone", 33);
    r.app.apply_editor_action(Action::Save, "Xbox");
    assert!(r.ed().saving.is_some());
    r.until(|a| a.editor.as_ref().is_some_and(|e| e.saving.is_none()));
    assert!(!r.ed().is_dirty(), "saved document becomes the baseline");
    // drop the editor and open it again: the core has the new file
    r.app.page = Page::Profiles;
    r.draw(2);
    assert!(r.app.editor.is_none());
    r.open("Xbox");
    assert_eq!(r.ed().doc.i("LSDeadZone", 0), 33);
    assert_eq!(r.ed().doc.binding(Layer::Normal, "Cross"), Binding::Button("Right Mouse Button".into()));
    // everything else in the file survived
    assert_eq!(r.ed().doc.i("RumbleBoost", 0), 120);
    assert_eq!(r.ed().doc.binding(Layer::Normal, "Share"), Binding::Button("Guide".into()));
}

#[test]
fn leaving_with_unsaved_changes_asks_first() {
    let mut r = Rig::new("ds4zima-editor-leave");
    r.open("Racing");
    // the clean case
    let mut clean = Rig::new("ds4zima-editor-leave-clean");
    clean.open("Racing");
    clean.app.request_page(Page::Slots);
    assert_eq!(clean.app.page, Page::Slots);

    // the dirty case: the first request is held, the modal draws, discard goes through
    r.ed().doc.set_i("RumbleBoost", 10);
    r.app.request_page(Page::Settings);
    assert_eq!(r.app.page, Page::ProfileEdit("Racing".into()));
    assert_eq!(r.ed().leave, Some(Page::Settings));
    r.draw(3);
    r.app.apply_editor_action(Action::StayHere, "Racing");
    assert_eq!(r.ed().leave, None);
    assert!(r.ed().is_dirty());
    r.app.request_page(Page::Settings);
    r.app.apply_editor_action(Action::Discard, "Racing");
    assert_eq!(r.app.page, Page::Settings);
    r.draw(2);
    assert!(r.app.editor.is_none());
}

#[test]
fn save_and_leave_goes_after_the_core_answers() {
    let mut r = Rig::new("ds4zima-editor-saveleave");
    r.open("Default");
    r.ed().doc.set_i("RumbleBoost", 90);
    r.app.request_page(Page::Slots);
    r.app.apply_editor_action(Action::SaveAndLeave, "Default");
    assert_eq!(r.app.page, Page::ProfileEdit("Default".into()), "not yet");
    r.until(|a| a.page == Page::Slots);
}

#[test]
fn a_key_press_is_captured_into_the_mapping() {
    let mut r = Rig::new("ds4zima-editor-capture");
    r.open("Default");
    r.ed().section = Section::Mapping;
    let doc = r.ed().doc.clone();
    r.ed().map.select(&doc, "Cross");
    r.ed().map.tab = mapping::Tab::Keyboard;
    r.ed().map.capturing = true;
    r.draw(1);
    r.frame_with(vec![Event::Key { key: Key::Q, physical_key: Some(Key::Q), pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert!(!r.ed().map.capturing, "capture ends after one key");
    let b = r.ed().doc.binding(Layer::Normal, "Cross");
    assert!(matches!(&b, Binding::Key { vk: 0x51, .. }), "{b:?}");
    assert_eq!(b.label(), format!("Key: {}", vk_name(0x51)));
    assert!(r.ed().is_dirty());
}

#[test]
fn live_input_is_subscribed_on_the_stick_section_for_the_profiles_controller() {
    let mut r = Rig::new("ds4zima-editor-live");
    // the mock's Nyx Joy-Con (index 3) uses Platformer
    r.open("Platformer");
    assert_eq!(r.app.editing_controller(), Some(3));
    r.ed().section = Section::Mapping;
    r.draw(2);
    assert!(r.app.subscribed.is_empty(), "no input needed on the mapping section");
    r.ed().section = Section::Sticks;
    r.until(|a| a.subscribed.contains(&3) && a.model.inputs.contains_key(&3));
    r.draw(3);
    r.ed().section = Section::Triggers;
    r.draw(3);
    assert!(r.app.subscribed.contains(&3));
    // leaving the editor lets go
    r.app.page = Page::Slots;
    r.draw(2);
    assert!(r.app.subscribed.is_empty());
}

#[test]
fn lightbar_is_offered_only_where_it_can_work() {
    let r = Rig::new("ds4zima-editor-light");
    let ctl = |kind: Kind| {
        let mut c = r.app.model.controllers[0].clone();
        c.kind = kind;
        c
    };
    let mut ed = Editor::new("p");
    ed.loaded(ProfileDoc::parse(&crate::mock_profiles::xml_for("Xbox")).unwrap());
    let has = |ed: &Editor, c: Option<&Controller>| ed.sections(c).contains(&Section::Lightbar);
    assert!(has(&ed, None), "unknown controller: do not hide it");
    assert!(has(&ed, Some(&ctl(Kind::DS4))));
    assert!(has(&ed, Some(&ctl(Kind::DualSense))));
    assert!(!has(&ed, Some(&ctl(Kind::JoyConL))), "a Joy-Con on an Xbox output has no lightbar");
    ed.doc.set_output_kind(OutputKind::DS4);
    assert!(has(&ed, Some(&ctl(Kind::JoyConL))), "a DS4 output can still carry one");
}

#[test]
fn rumble_test_asks_the_core_to_identify() {
    let r = Rig::new("ds4zima-editor-rumble");
    let mut cx = Cx { controller: r.app.model.controllers.iter().find(|c| c.profile == "Platformer").cloned(), input: None, reqs: vec![] };
    sections::request_identify(&mut cx);
    assert_eq!(cx.reqs, vec![Req::ControllerIdentify { index: 3 }]);
    let mut none = Cx { controller: None, input: None, reqs: vec![] };
    sections::request_identify(&mut none);
    assert!(none.reqs.is_empty());
}
