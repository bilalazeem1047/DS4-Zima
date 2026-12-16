//! Names the DS4Windows profile XML uses for physical controls (`DS4Controls`
//! members, written as element names under `<Control>`), for output actions
//! (`X360Controls` as written by `getX360ControlString`) and for keyboard keys
//! (Windows virtual-key codes, written as decimal numbers).
//!
//! Source: DS4Windows/DS4Control/ScpUtil.cs (enums, `getX360ControlString`,
//! `Mapping.shiftTriggerMapping`).
use eframe::egui::Key;

/// One mappable physical control: XML element name, label, group.
pub struct ControlDef {
    pub xml: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

const fn c(xml: &'static str, label: &'static str, group: &'static str) -> ControlDef {
    ControlDef { xml, label, group }
}

/// Every control the editor lets the user remap (all are `DS4Controls` members).
pub const CONTROLS: &[ControlDef] = &[
    c("Cross", "Cross", "Face buttons"),
    c("Circle", "Circle", "Face buttons"),
    c("Square", "Square", "Face buttons"),
    c("Triangle", "Triangle", "Face buttons"),
    c("DpadUp", "D-pad up", "D-pad"),
    c("DpadRight", "D-pad right", "D-pad"),
    c("DpadDown", "D-pad down", "D-pad"),
    c("DpadLeft", "D-pad left", "D-pad"),
    c("L1", "L1", "Shoulders"),
    c("R1", "R1", "Shoulders"),
    c("L2", "L2", "Shoulders"),
    c("R2", "R2", "Shoulders"),
    c("L3", "Left stick click", "Sticks"),
    c("R3", "Right stick click", "Sticks"),
    c("LYNeg", "Left stick up", "Sticks"),
    c("LYPos", "Left stick down", "Sticks"),
    c("LXNeg", "Left stick left", "Sticks"),
    c("LXPos", "Left stick right", "Sticks"),
    c("RYNeg", "Right stick up", "Sticks"),
    c("RYPos", "Right stick down", "Sticks"),
    c("RXNeg", "Right stick left", "Sticks"),
    c("RXPos", "Right stick right", "Sticks"),
    c("LSOuter", "Left stick outer ring", "Sticks"),
    c("RSOuter", "Right stick outer ring", "Sticks"),
    c("PS", "PS", "System"),
    c("Share", "Share", "System"),
    c("Options", "Options", "System"),
    c("Mute", "Mute", "System"),
    c("TouchLeft", "Touchpad left", "Touchpad"),
    c("TouchRight", "Touchpad right", "Touchpad"),
    c("TouchUpper", "Touchpad upper", "Touchpad"),
    c("TouchMulti", "Touchpad two fingers", "Touchpad"),
    c("SwipeUp", "Touchpad swipe up", "Touchpad"),
    c("SwipeDown", "Touchpad swipe down", "Touchpad"),
    c("SwipeLeft", "Touchpad swipe left", "Touchpad"),
    c("SwipeRight", "Touchpad swipe right", "Touchpad"),
    c("GyroXPos", "Gyro tilt +X", "Gyro"),
    c("GyroXNeg", "Gyro tilt -X", "Gyro"),
    c("GyroZPos", "Gyro tilt +Z", "Gyro"),
    c("GyroZNeg", "Gyro tilt -Z", "Gyro"),
];

pub fn control_label(xml: &str) -> &str {
    CONTROLS.iter().find(|d| d.xml == xml).map_or(xml, |d| d.label)
}

/// Shift-layer trigger indices that `Mapping.shiftTriggerMapping` resolves to
/// a plain controller control (index -> label). 0 means "no trigger".
pub const SHIFT_TRIGGERS: &[(i32, &str)] = &[
    (1, "Cross"),
    (2, "Circle"),
    (3, "Square"),
    (4, "Triangle"),
    (5, "Options"),
    (6, "Share"),
    (7, "D-pad up"),
    (8, "D-pad down"),
    (9, "D-pad left"),
    (10, "D-pad right"),
    (11, "PS"),
    (12, "L1"),
    (13, "R1"),
    (14, "L2"),
    (15, "R2"),
    (16, "L3"),
    (17, "R3"),
];

pub fn shift_trigger_label(i: i32) -> String {
    SHIFT_TRIGGERS.iter().find(|(n, _)| *n == i).map_or_else(|| format!("Trigger {i}"), |(_, l)| (*l).to_owned())
}

/// What a physical control can be assigned to, as `getX360ControlString`
/// writes it. Grouped for the picker.
pub struct OutputGroup {
    pub title: &'static str,
    pub items: &'static [&'static str],
}

pub const BUTTON_TARGETS: &[OutputGroup] = &[
    OutputGroup {
        title: "Buttons",
        items: &[
            "A Button",
            "B Button",
            "X Button",
            "Y Button",
            "Left Bumper",
            "Right Bumper",
            "Left Trigger",
            "Right Trigger",
            "Left Stick",
            "Right Stick",
            "Start",
            "Back",
            "Guide",
            "Touchpad Click",
        ],
    },
    OutputGroup { title: "D-pad", items: &["Up Button", "Right Button", "Down Button", "Left Button"] },
    OutputGroup {
        title: "Axes",
        items: &[
            "Left X-Axis-",
            "Left X-Axis+",
            "Left Y-Axis-",
            "Left Y-Axis+",
            "Right X-Axis-",
            "Right X-Axis+",
            "Right Y-Axis-",
            "Right Y-Axis+",
        ],
    },
];

pub const MOUSE_TARGETS: &[OutputGroup] = &[
    OutputGroup {
        title: "Mouse buttons",
        items: &[
            "Left Mouse Button",
            "Right Mouse Button",
            "Middle Mouse Button",
            "4th Mouse Button",
            "5th Mouse Button",
        ],
    },
    OutputGroup { title: "Mouse wheel", items: &["Mouse Wheel Up", "Mouse Wheel Down", "Mouse Wheel Left", "Mouse Wheel Right"] },
    OutputGroup { title: "Mouse movement", items: &["Mouse Up", "Mouse Down", "Mouse Left", "Mouse Right"] },
];

pub const UNBOUND: &str = "Unbound";

/// True for button strings that move or click the mouse.
pub fn is_mouse_target(s: &str) -> bool {
    MOUSE_TARGETS.iter().any(|g| g.items.contains(&s))
}

/// Modifier keys egui cannot report on their own: (Windows VK, label).
pub const MODIFIER_KEYS: &[(u16, &str)] = &[(0xA0, "Left Shift"), (0xA1, "Right Shift"), (0xA2, "Left Ctrl"), (0xA3, "Right Ctrl"), (0xA4, "Left Alt"), (0xA5, "Right Alt"), (0x5B, "Left Win")];

/// The Windows virtual-key code for an egui key.
pub fn vk_from_egui(key: Key) -> Option<u16> {
    use Key::*;
    Some(match key {
        A => 0x41,
        B => 0x42,
        C => 0x43,
        D => 0x44,
        E => 0x45,
        F => 0x46,
        G => 0x47,
        H => 0x48,
        I => 0x49,
        J => 0x4A,
        K => 0x4B,
        L => 0x4C,
        M => 0x4D,
        N => 0x4E,
        O => 0x4F,
        P => 0x50,
        Q => 0x51,
        R => 0x52,
        S => 0x53,
        T => 0x54,
        U => 0x55,
        V => 0x56,
        W => 0x57,
        X => 0x58,
        Y => 0x59,
        Z => 0x5A,
        Num0 => 0x30,
        Num1 => 0x31,
        Num2 => 0x32,
        Num3 => 0x33,
        Num4 => 0x34,
        Num5 => 0x35,
        Num6 => 0x36,
        Num7 => 0x37,
        Num8 => 0x38,
        Num9 => 0x39,
        F1 => 0x70,
        F2 => 0x71,
        F3 => 0x72,
        F4 => 0x73,
        F5 => 0x74,
        F6 => 0x75,
        F7 => 0x76,
        F8 => 0x77,
        F9 => 0x78,
        F10 => 0x79,
        F11 => 0x7A,
        F12 => 0x7B,
        ArrowLeft => 0x25,
        ArrowUp => 0x26,
        ArrowRight => 0x27,
        ArrowDown => 0x28,
        Enter => 0x0D,
        Escape => 0x1B,
        Space => 0x20,
        Tab => 0x09,
        Backspace => 0x08,
        Insert => 0x2D,
        Delete => 0x2E,
        Home => 0x24,
        End => 0x23,
        PageUp => 0x21,
        PageDown => 0x22,
        Semicolon => 0xBA,
        Equals => 0xBB,
        Comma => 0xBC,
        Minus => 0xBD,
        Period => 0xBE,
        Slash => 0xBF,
        Backtick => 0xC0,
        OpenBracket => 0xDB,
        Backslash => 0xDC,
        CloseBracket => 0xDD,
        Quote => 0xDE,
        _ => return None,
    })
}

/// A readable name for a Windows virtual-key code.
pub fn vk_name(vk: u16) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x10 => "Shift".into(),
        0x11 => "Ctrl".into(),
        0x12 => "Alt".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left arrow".into(),
        0x26 => "Up arrow".into(),
        0x27 => "Right arrow".into(),
        0x28 => "Down arrow".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x5B => "Left Win".into(),
        0xA0 => "Left Shift".into(),
        0xA1 => "Right Shift".into(),
        0xA2 => "Left Ctrl".into(),
        0xA3 => "Right Ctrl".into(),
        0xA4 => "Left Alt".into(),
        0xA5 => "Right Alt".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        n => format!("Key {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_to_names() {
        assert_eq!(vk_name(vk_from_egui(Key::A).unwrap()), "A");
        assert_eq!(vk_name(vk_from_egui(Key::F5).unwrap()), "F5");
        assert_eq!(vk_name(vk_from_egui(Key::Space).unwrap()), "Space");
        assert_eq!(vk_name(999), "Key 999");
    }

    #[test]
    fn control_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for d in CONTROLS {
            assert!(seen.insert(d.xml), "{}", d.xml);
        }
    }
}
