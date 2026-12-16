//! Advanced: plain scalar options, generated from a table. To expose another
//! element add a row to `SCALARS` with its exact name from `ProfileDTO`.
use super::widgets::*;
use super::Editor;
use crate::profile_xml::{Kind, ProfileDoc, Scalar};
use eframe::egui::Ui;
use zima_ui::*;

const fn row(group: &'static str, element: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Scalar {
    Scalar { group, element, label, help, kind }
}

pub const SCALARS: &[Scalar] = &[
    row("Connection", "idleDisconnectTimeout", "Disconnect when idle", "Disconnects a wireless controller after this many minutes without input. 0 turns it off.", Kind::Minutes { max: 60 }),
    row("Connection", "AutomaticBTPollRate", "Automatic Bluetooth input rate", "Recommended. Lets the core pick the Bluetooth reporting rate.", Kind::Bool),
    row("Program", "LaunchProgram", "Launch program", "A program that starts when this profile is loaded.", Kind::Text),
    row("Buttons", "DebouncingMs", "Button debounce", "Ignores presses closer together than this. Leave at 0 unless a button chatters.", Kind::Int { min: 0, max: 1000 }),
    row("Stick drift", "LeftStickDriftXAxis", "Left stick drift, X", "Offsets a stick that rests off centre.", Kind::Int { min: -127, max: 127 }),
    row("Stick drift", "LeftStickDriftYAxis", "Left stick drift, Y", "", Kind::Int { min: -127, max: 127 }),
    row("Stick drift", "RightStickDriftXAxis", "Right stick drift, X", "", Kind::Int { min: -127, max: 127 }),
    row("Stick drift", "RightStickDriftYAxis", "Right stick drift, Y", "", Kind::Int { min: -127, max: 127 }),
];

/// The current value of a table row as the editor shows it.
pub fn read(doc: &ProfileDoc, s: &Scalar) -> Value {
    match s.kind {
        Kind::Bool => Value::Bool(doc.b(s.element, false)),
        Kind::Int { .. } => Value::Int(doc.i(s.element, 0)),
        Kind::Minutes { .. } => Value::Int(doc.i(s.element, 0) / 60),
        Kind::Float { .. } => Value::Float(doc.f(s.element, 0.0)),
        Kind::Text => Value::Text(doc.s(s.element, "")),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

/// Writes a value (clamped to the row's range). Does nothing if it is unchanged.
pub fn write(doc: &mut ProfileDoc, s: &Scalar, v: &Value) {
    if read(doc, s) == *v {
        return;
    }
    match (s.kind, v) {
        (Kind::Bool, Value::Bool(b)) => doc.set_b(s.element, *b),
        (Kind::Int { min, max }, Value::Int(i)) => doc.set_i(s.element, (*i).clamp(min, max)),
        (Kind::Minutes { max }, Value::Int(i)) => doc.set_i(s.element, (*i).clamp(0, max) * 60),
        (Kind::Float { min, max }, Value::Float(f)) => doc.set_f(s.element, f.clamp(min, max)),
        (Kind::Text, Value::Text(t)) => doc.set(s.element, t),
        _ => {}
    }
}

impl Editor {
    pub(super) fn section_advanced(&mut self, ui: &mut Ui) {
        let mut group = "";
        let mut i = 0;
        while i < SCALARS.len() {
            group = SCALARS[i].group;
            let end = SCALARS[i..].iter().position(|s| s.group != group).map_or(SCALARS.len(), |n| i + n);
            let rows = &SCALARS[i..end];
            section_card(ui, group, "", |ui| {
                for s in rows {
                    let mut v = read(&self.doc, s);
                    let changed = match (&mut v, s.kind) {
                        (Value::Bool(b), _) => switch_row(ui, s.label, s.help, b),
                        (Value::Int(n), Kind::Int { min, max }) => {
                            let mut x = *n as i32;
                            let c = int_row(ui, s.label, s.help, &mut x, min as i32, max as i32, 1, |v| v.to_string());
                            *n = x as i64;
                            c
                        }
                        (Value::Int(n), Kind::Minutes { max }) => {
                            let mut x = *n as i32;
                            let c = int_row(ui, s.label, s.help, &mut x, 0, max as i32, 1, |v| if v == 0 { "Off".into() } else { format!("{v} min") });
                            *n = x as i64;
                            c
                        }
                        (Value::Float(f), Kind::Float { min, max }) => slider_row(ui, s.label, s.help, f, min, max, 0.1, |v| format!("{v:.1}")),
                        (Value::Text(t), _) => {
                            let mut c = false;
                            field_row(ui, s.label, s.help, |ui| {
                                c = text_field(ui, t, "None", ui.available_width().min(360.0)).changed();
                            });
                            c
                        }
                        _ => false,
                    };
                    if changed {
                        write(&mut self.doc, s, &v);
                    }
                }
            });
            i = end;
        }
        let _ = group;
        ui.label(caption("Anything this editor does not show is kept in the profile as it is."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_round_trips_and_stays_in_range() {
        let mut doc = ProfileDoc::empty();
        for s in SCALARS {
            let v = match s.kind {
                Kind::Bool => Value::Bool(true),
                Kind::Int { max, .. } => Value::Int(max),
                Kind::Minutes { max } => Value::Int(max),
                Kind::Float { max, .. } => Value::Float(max),
                Kind::Text => Value::Text("C:\\Games\\a & b.exe".into()),
            };
            write(&mut doc, s, &v);
            assert_eq!(read(&doc, s), v, "{}", s.element);
        }
        // out of range values are clamped
        let idle = &SCALARS[0];
        write(&mut doc, idle, &Value::Int(9999));
        assert_eq!(doc.i("idleDisconnectTimeout", 0), 3600);
        let again = ProfileDoc::parse(&doc.to_xml()).unwrap();
        assert_eq!(again, doc);
    }

    #[test]
    fn element_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for s in SCALARS {
            assert!(seen.insert(s.element), "{}", s.element);
        }
    }

    #[test]
    fn idle_disconnect_is_stored_in_seconds() {
        let mut doc = ProfileDoc::empty();
        write(&mut doc, &SCALARS[0], &Value::Int(15));
        assert_eq!(doc.get("idleDisconnectTimeout").unwrap(), "900");
    }
}
