//! A lossless model of a DS4Windows profile (`<DS4Windows>` XML).
//!
//! The document is kept as a DOM (`xmltree`), so elements the editor never
//! touches (and their order, comments and whitespace) are written back as
//! they were read. Typed readers and writers sit on top for the fields the
//! editor exposes. Element names and units are the ones `ProfileDTO` /
//! `ScpUtil.cs` read and write.
//!
//! Typed section structs follow one rule: `write(doc, before)` only changes
//! the elements whose value differs from `before`, so an untouched field is
//! never created, reformatted or moved.
#![allow(dead_code)]
use xmltree::{Element, EmitterConfig, ParserConfig, XMLNode};

pub const ROOT: &str = "DS4Windows";

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileDoc {
    /// Everything before the root element (BOM, declaration, comments).
    prelude: String,
    /// Whitespace after the root element.
    suffix: String,
    crlf: bool,
    root: Element,
}

/// Byte offset of the root element's `<`, skipping the prolog.
fn root_start(xml: &str) -> Option<usize> {
    let b = xml.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            0xEF if xml[i..].starts_with('\u{feff}') => i += 3,
            b'<' => {
                let rest = &xml[i..];
                if rest.starts_with("<?") {
                    i += rest.find("?>")? + 2;
                } else if rest.starts_with("<!--") {
                    i += rest.find("-->")? + 3;
                } else if rest.starts_with("<!") {
                    i += rest.find('>')? + 1;
                } else {
                    return Some(i);
                }
            }
            _ => return None,
        }
    }
    None
}

fn is_ws(n: &XMLNode) -> bool {
    matches!(n, XMLNode::Text(t) if t.trim().is_empty())
}

fn text_of(e: &Element) -> String {
    let mut s = String::new();
    for n in &e.children {
        match n {
            XMLNode::Text(t) | XMLNode::CData(t) => s.push_str(t),
            _ => {}
        }
    }
    s
}

fn child_index(e: &Element, name: &str) -> Option<usize> {
    e.children.iter().position(|n| matches!(n, XMLNode::Element(c) if c.name == name))
}

fn child<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    e.get_child(name)
}

/// The indentation unit of `parent`'s children, if it is pretty-printed.
fn indent_of(parent: &Element) -> Option<String> {
    let first = parent.children.iter().find(|n| is_ws(n))?;
    if let XMLNode::Text(t) = first {
        let nl = t.rfind('\n')?;
        return Some(t[nl..].to_owned());
    }
    None
}

/// Appends a new child element, keeping the parent's pretty-printing.
fn push_child(parent: &mut Element, name: &str, depth: usize) -> usize {
    let el = Element::new(name);
    let pretty = parent.children.iter().any(|n| matches!(n, XMLNode::Text(t) if t.contains('\n') && t.trim().is_empty()));
    if pretty && matches!(parent.children.last(), Some(n) if is_ws(n)) {
        let unit = indent_of(parent).unwrap_or_else(|| format!("\n{}", "  ".repeat(depth)));
        let at = parent.children.len() - 1;
        parent.children.insert(at, XMLNode::Text(unit));
        parent.children.insert(at + 1, XMLNode::Element(el));
        at + 1
    } else {
        parent.children.push(XMLNode::Element(el));
        parent.children.len() - 1
    }
}

fn ensure<'a>(parent: &'a mut Element, name: &str, depth: usize) -> &'a mut Element {
    let i = match child_index(parent, name) {
        Some(i) => i,
        None => push_child(parent, name, depth),
    };
    match &mut parent.children[i] {
        XMLNode::Element(e) => e,
        _ => unreachable!("index points at an element"),
    }
}

/// Removes `name` and the whitespace that introduced it.
fn remove_child(parent: &mut Element, name: &str) -> bool {
    let Some(i) = child_index(parent, name) else { return false };
    parent.children.remove(i);
    if i > 0 && is_ws(&parent.children[i - 1]) {
        // keep the final closing whitespace; drop the indentation that led to it
        let last = parent.children.len() == i;
        if !last || i - 1 > 0 {
            parent.children.remove(i - 1);
        }
    }
    true
}

pub fn fmt_f64(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let r = (v * 1e6).round() / 1e6;
    format!("{r}")
}

impl ProfileDoc {
    pub fn parse(xml: &str) -> Result<ProfileDoc, String> {
        let at = root_start(xml).ok_or("The profile has no root element")?;
        let (prelude, body) = xml.split_at(at);
        let cfg = ParserConfig::new().whitespace_to_characters(true).cdata_to_characters(false).ignore_comments(false);
        let root = Element::parse_with_config(body.as_bytes(), cfg).map_err(|e| format!("Invalid profile XML: {e}"))?;
        if root.name != ROOT {
            return Err(format!("Expected <{ROOT}>, found <{}>", root.name));
        }
        let suffix = body[body.trim_end().len()..].to_owned();
        Ok(ProfileDoc { prelude: prelude.to_owned(), suffix, crlf: xml.contains("\r\n"), root })
    }

    pub fn to_xml(&self) -> String {
        let cfg = EmitterConfig::new()
            .perform_indent(false)
            .write_document_declaration(false)
            .normalize_empty_elements(true)
            .cdata_to_characters(false);
        let mut buf = Vec::new();
        // writing a tree to a Vec cannot fail
        let _ = self.root.write_with_config(&mut buf, cfg);
        let mut out = format!("{}{}{}", self.prelude, String::from_utf8_lossy(&buf), self.suffix);
        if self.crlf {
            out = out.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        out
    }

    /// A tiny valid profile (used when the core sends an empty one).
    pub fn empty() -> ProfileDoc {
        ProfileDoc::parse("<DS4Windows>\n</DS4Windows>\n").expect("static xml")
    }

    // ---- generic element access, paths are "A/B/C" -------------------------------

    fn el(&self, path: &str) -> Option<&Element> {
        let mut cur = &self.root;
        for seg in path.split('/') {
            cur = child(cur, seg)?;
        }
        Some(cur)
    }

    fn el_mut(&mut self, path: &str) -> Option<&mut Element> {
        let mut cur = &mut self.root;
        for seg in path.split('/') {
            let i = child_index(cur, seg)?;
            cur = match &mut cur.children[i] {
                XMLNode::Element(e) => e,
                _ => return None,
            };
        }
        Some(cur)
    }

    fn el_create(&mut self, path: &str) -> &mut Element {
        let mut cur = &mut self.root;
        for (d, seg) in path.split('/').enumerate() {
            cur = ensure(cur, seg, d + 1);
        }
        cur
    }

    pub fn has(&self, path: &str) -> bool {
        self.el(path).is_some()
    }

    pub fn get(&self, path: &str) -> Option<String> {
        self.el(path).map(|e| text_of(e).trim().to_owned())
    }

    pub fn get_i(&self, path: &str) -> Option<i64> {
        let s = self.get(path)?;
        s.parse::<i64>().ok().or_else(|| s.parse::<f64>().ok().map(|f| f as i64))
    }

    pub fn get_f(&self, path: &str) -> Option<f64> {
        self.get(path)?.parse::<f64>().ok().filter(|f| f.is_finite())
    }

    pub fn get_b(&self, path: &str) -> Option<bool> {
        let s = self.get(path)?;
        if s.eq_ignore_ascii_case("true") {
            Some(true)
        } else if s.eq_ignore_ascii_case("false") {
            Some(false)
        } else {
            None
        }
    }

    pub fn i(&self, path: &str, default: i64) -> i64 {
        self.get_i(path).unwrap_or(default)
    }
    pub fn f(&self, path: &str, default: f64) -> f64 {
        self.get_f(path).unwrap_or(default)
    }
    pub fn b(&self, path: &str, default: bool) -> bool {
        self.get_b(path).unwrap_or(default)
    }
    pub fn s(&self, path: &str, default: &str) -> String {
        self.get(path).unwrap_or_else(|| default.to_owned())
    }

    pub fn set(&mut self, path: &str, value: &str) {
        let e = self.el_create(path);
        e.children = if value.is_empty() { vec![] } else { vec![XMLNode::Text(value.to_owned())] };
    }
    pub fn set_i(&mut self, path: &str, v: i64) {
        self.set(path, &v.to_string());
    }
    pub fn set_f(&mut self, path: &str, v: f64) {
        self.set(path, &fmt_f64(v));
    }
    /// Booleans are written the way .NET does (`True` / `False`).
    pub fn set_b(&mut self, path: &str, v: bool) {
        self.set(path, if v { "True" } else { "False" });
    }

    /// Removes an element; empty parents left behind are removed as well.
    pub fn remove(&mut self, path: &str) -> bool {
        let segs: Vec<&str> = path.split('/').collect();
        let removed = {
            let parent_path = segs[..segs.len() - 1].join("/");
            let parent = if parent_path.is_empty() { Some(&mut self.root) } else { self.el_mut(&parent_path) };
            match parent {
                Some(p) => remove_child(p, segs[segs.len() - 1]),
                None => false,
            }
        };
        if removed && segs.len() > 1 {
            let parent_path = segs[..segs.len() - 1].join("/");
            let empty = self.el(&parent_path).is_some_and(|p| !p.children.iter().any(|n| matches!(n, XMLNode::Element(_))));
            if empty && !parent_path.is_empty() {
                self.remove(&parent_path);
            }
        }
        removed
    }

    pub fn attr(&self, path: &str, name: &str) -> Option<String> {
        self.el(path)?.attributes.get(name).cloned()
    }

    pub fn set_attr(&mut self, path: &str, name: &str, value: Option<&str>) {
        if let Some(e) = self.el_mut(path) {
            match value {
                Some(v) => {
                    e.attributes.insert(name.to_owned(), v.to_owned());
                }
                None => {
                    e.attributes.shift_remove(name);
                }
            }
        }
    }

    /// Names of the element children of `path` ("" is the root), in order.
    pub fn children(&self, path: &str) -> Vec<String> {
        let e = if path.is_empty() { Some(&self.root) } else { self.el(path) };
        e.map(|e| e.children.iter().filter_map(|n| if let XMLNode::Element(c) = n { Some(c.name.clone()) } else { None }).collect())
            .unwrap_or_default()
    }

    pub fn profile_name(&self) -> Option<String> {
        self.get("ProfileName")
    }

    // ---- composite values --------------------------------------------------------

    /// `Sensitivity` is `LS|RS|L2|R2|SX|SZ`.
    pub fn sens(&self, slot: usize) -> f64 {
        self.get("Sensitivity")
            .and_then(|s| s.split('|').nth(slot).and_then(|p| p.trim().parse::<f64>().ok()))
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
    }

    pub fn set_sens(&mut self, slot: usize, v: f64) {
        let cur = self.get("Sensitivity").unwrap_or_default();
        let mut parts: Vec<String> = cur.split('|').map(str::to_owned).collect();
        while parts.len() < 6 {
            parts.push("1".into());
        }
        parts[slot] = fmt_f64(v);
        self.set("Sensitivity", &parts.join("|"));
    }

    /// A `r,g,b` colour element.
    pub fn color(&self, path: &str) -> Option<[u8; 3]> {
        let s = self.get(path)?;
        let v: Vec<u8> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }

    pub fn set_color(&mut self, path: &str, c: [u8; 3]) {
        self.set(path, &format!("{},{},{}", c[0], c[1], c[2]));
    }
}

// ---- enums -------------------------------------------------------------------------

macro_rules! xml_enum {
    ($(#[$m:meta])* $name:ident { $($var:ident => ($xml:expr, $label:expr)),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn xml(self) -> &'static str { match self { $($name::$var => $xml),+ } }
            pub fn label(self) -> &'static str { match self { $($name::$var => $label),+ } }
            pub fn from_xml(s: &str) -> Option<$name> {
                let s = s.trim();
                Self::ALL.iter().copied().find(|v| v.xml().eq_ignore_ascii_case(s))
            }
        }
    };
}

xml_enum!(
    /// `LSOutputCurveMode` and friends (`stickOutputCurveString`).
    Curve {
        Linear => ("linear", "Linear"),
        Enhanced => ("enhanced-precision", "Enhanced precision"),
        Quadratic => ("quadratic", "Quadratic"),
        Cubic => ("cubic", "Cubic"),
        EaseoutQuad => ("easeout-quad", "Ease-out quad"),
        EaseoutCubic => ("easeout-cubic", "Ease-out cubic"),
        Custom => ("custom", "Custom bezier"),
    }
);

xml_enum!(GyroMode {
    None => ("None", "Off"),
    Controls => ("Controls", "Controls"),
    Mouse => ("Mouse", "Mouse"),
    MouseJoystick => ("MouseJoystick", "Mouse joystick"),
    DirectionalSwipe => ("DirectionalSwipe", "Swipe"),
    Passthru => ("Passthru", "Passthrough"),
});

xml_enum!(TouchMode {
    None => ("None", "Off"),
    Mouse => ("Mouse", "Mouse"),
    Controls => ("Controls", "Controls"),
    MouseJoystick => ("MouseJoystick", "Mouse joystick"),
    AbsoluteMouse => ("AbsoluteMouse", "Absolute mouse"),
    Passthru => ("Passthru", "Passthrough"),
});

xml_enum!(LightMode {
    None => ("None", "Off"),
    Profile => ("DS4Win", "Profile colours"),
    Passthru => ("Passthru", "Passthrough"),
});

xml_enum!(TwoStage {
    Disabled => ("Disabled", "Off"),
    Normal => ("Normal", "Normal"),
    ExclusiveButtons => ("ExclusiveButtons", "Exclusive buttons"),
    HairTrigger => ("HairTrigger", "Hair trigger"),
    HipFire => ("HipFire", "Hip fire"),
    HipFireExclusiveButtons => ("HipFireExclusiveButtons", "Hip fire, exclusive"),
});

xml_enum!(
    /// `OutputContDevice` as `OutputSlotPersistDTO.FormatOutputDeviceType` writes it.
    OutputKind {
        X360 => ("ViiperX360", "Xbox 360"),
        DS4 => ("ViiperDS4", "DualShock 4"),
        DualSense => ("ViiperDualSense", "DualSense"),
        XboxOne => ("ViiperXboxOne", "Xbox One"),
        Generic => ("ViiperGenericJoystick", "Generic joystick"),
        None => ("None", "None"),
    }
);

impl OutputKind {
    /// Reads the element, including the older spellings `ParseOutputDeviceType` accepts.
    pub fn parse(s: &str) -> Option<OutputKind> {
        match s.trim() {
            "Xbox 360" | "Xbox360" | "X360" | "Xbox 360 (VIIPER)" | "ViiperXbox360" | "ViiperX360" => Some(OutputKind::X360),
            "DualShock 4" | "DualShock4" | "DS4" | "DualShock 4 (VIIPER)" | "ViiperDualShock4" | "ViiperDS4" => Some(OutputKind::DS4),
            "DualSense" | "DualSense (VIIPER)" | "ViiperDualSense" => Some(OutputKind::DualSense),
            "Xbox One" | "ViiperXboxOne" => Some(OutputKind::XboxOne),
            "Generic Joystick" | "ViiperGenericJoystick" => Some(OutputKind::Generic),
            "None" => Some(OutputKind::None),
            _ => None,
        }
    }

    /// The output has a lightbar to drive (DS4 and DualSense families).
    pub fn has_lightbar(self) -> bool {
        matches!(self, OutputKind::DS4 | OutputKind::DualSense)
    }
}

// ---- sections ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn prefix(self) -> &'static str {
        match self {
            Side::Left => "LS",
            Side::Right => "RS",
        }
    }
    pub fn sens_slot(self) -> usize {
        match self {
            Side::Left => 0,
            Side::Right => 1,
        }
    }
}

/// One analog stick. Units are the file's: dead zone 0..127 raw stick units,
/// the other zones and `max_output` percent, rotation degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct StickCfg {
    pub dead_zone: i32,
    pub anti_dead_zone: i32,
    pub max_zone: i32,
    pub max_output: f64,
    pub outer_bind_dead: f64,
    pub outer_bind_invert: bool,
    pub rotation: f64,
    pub vertical_scale: f64,
    pub sensitivity: f64,
    pub fuzz: i32,
    pub curve: Curve,
    pub custom_curve: String,
}

pub const STICK_DEAD_MAX: i32 = 127;

impl StickCfg {
    pub fn read(doc: &ProfileDoc, side: Side) -> StickCfg {
        let p = side.prefix();
        StickCfg {
            dead_zone: doc.i(&format!("{p}DeadZone"), 10) as i32,
            anti_dead_zone: doc.i(&format!("{p}AntiDeadZone"), 20) as i32,
            max_zone: doc.i(&format!("{p}MaxZone"), 100) as i32,
            max_output: doc.f(&format!("{p}MaxOutput"), 100.0),
            outer_bind_dead: doc.f(&format!("{p}OuterBindDead"), 75.0),
            outer_bind_invert: doc.b(&format!("{p}OuterBindInvert"), false),
            rotation: doc.f(&format!("{p}Rotation"), 0.0),
            vertical_scale: doc.f(&format!("{p}VerticalScale"), 100.0),
            sensitivity: doc.sens(side.sens_slot()),
            fuzz: doc.i(&format!("{p}Fuzz"), 0) as i32,
            curve: Curve::from_xml(&doc.s(&format!("{p}OutputCurveMode"), "linear")).unwrap_or(Curve::Linear),
            custom_curve: doc.s(&format!("{p}OutputCurveCustom"), ""),
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, side: Side, before: &StickCfg) {
        let p = side.prefix();
        let k = |n: &str| format!("{p}{n}");
        if self.dead_zone != before.dead_zone {
            doc.set_i(&k("DeadZone"), self.dead_zone.clamp(0, STICK_DEAD_MAX) as i64);
        }
        if self.anti_dead_zone != before.anti_dead_zone {
            doc.set_i(&k("AntiDeadZone"), self.anti_dead_zone.clamp(0, 100) as i64);
        }
        if self.max_zone != before.max_zone {
            doc.set_i(&k("MaxZone"), self.max_zone.clamp(0, 100) as i64);
        }
        if self.max_output != before.max_output {
            doc.set_f(&k("MaxOutput"), self.max_output.clamp(0.0, 100.0));
        }
        if self.outer_bind_dead != before.outer_bind_dead {
            doc.set_f(&k("OuterBindDead"), self.outer_bind_dead.clamp(0.0, 100.0));
        }
        if self.outer_bind_invert != before.outer_bind_invert {
            doc.set_b(&k("OuterBindInvert"), self.outer_bind_invert);
        }
        if self.rotation != before.rotation {
            doc.set_f(&k("Rotation"), self.rotation.clamp(-180.0, 180.0));
        }
        if self.vertical_scale != before.vertical_scale {
            doc.set_f(&k("VerticalScale"), self.vertical_scale.clamp(0.0, 400.0));
        }
        if self.sensitivity != before.sensitivity {
            doc.set_sens(side.sens_slot(), self.sensitivity.clamp(0.1, 5.0));
        }
        if self.fuzz != before.fuzz {
            doc.set_i(&k("Fuzz"), self.fuzz.clamp(0, 100) as i64);
        }
        if self.curve != before.curve {
            doc.set(&k("OutputCurveMode"), self.curve.xml());
        }
        if self.custom_curve != before.custom_curve {
            doc.set(&k("OutputCurveCustom"), &self.custom_curve);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrigSide {
    L2,
    R2,
}

impl TrigSide {
    pub fn prefix(self) -> &'static str {
        match self {
            TrigSide::L2 => "L2",
            TrigSide::R2 => "R2",
        }
    }
    fn dead_zone_name(self) -> &'static str {
        match self {
            TrigSide::L2 => "LeftTriggerMiddle",
            TrigSide::R2 => "RightTriggerMiddle",
        }
    }
    pub fn sens_slot(self) -> usize {
        match self {
            TrigSide::L2 => 2,
            TrigSide::R2 => 3,
        }
    }
}

/// One analog trigger. Dead zone is 0..255 raw, the zones and output percent.
#[derive(Clone, Debug, PartialEq)]
pub struct TriggerCfg {
    pub dead_zone: i32,
    pub anti_dead_zone: i32,
    pub max_zone: i32,
    pub max_output: f64,
    pub sensitivity: f64,
    pub curve: Curve,
    pub custom_curve: String,
    pub two_stage: TwoStage,
}

impl TriggerCfg {
    pub fn read(doc: &ProfileDoc, side: TrigSide) -> TriggerCfg {
        let p = side.prefix();
        TriggerCfg {
            dead_zone: doc.i(side.dead_zone_name(), 0) as i32,
            anti_dead_zone: doc.i(&format!("{p}AntiDeadZone"), 0) as i32,
            max_zone: doc.i(&format!("{p}MaxZone"), 100) as i32,
            max_output: doc.f(&format!("{p}MaxOutput"), 100.0),
            sensitivity: doc.sens(side.sens_slot()),
            curve: Curve::from_xml(&doc.s(&format!("{p}OutputCurveMode"), "linear")).unwrap_or(Curve::Linear),
            custom_curve: doc.s(&format!("{p}OutputCurveCustom"), ""),
            two_stage: TwoStage::from_xml(&doc.s(&format!("{p}TwoStageMode"), "Disabled")).unwrap_or(TwoStage::Disabled),
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, side: TrigSide, before: &TriggerCfg) {
        let p = side.prefix();
        let k = |n: &str| format!("{p}{n}");
        if self.dead_zone != before.dead_zone {
            doc.set_i(side.dead_zone_name(), self.dead_zone.clamp(0, 255) as i64);
        }
        if self.anti_dead_zone != before.anti_dead_zone {
            doc.set_i(&k("AntiDeadZone"), self.anti_dead_zone.clamp(0, 100) as i64);
        }
        if self.max_zone != before.max_zone {
            doc.set_i(&k("MaxZone"), self.max_zone.clamp(0, 100) as i64);
        }
        if self.max_output != before.max_output {
            doc.set_f(&k("MaxOutput"), self.max_output.clamp(0.0, 100.0));
        }
        if self.sensitivity != before.sensitivity {
            doc.set_sens(side.sens_slot(), self.sensitivity.clamp(0.1, 10.0));
        }
        if self.curve != before.curve {
            doc.set(&k("OutputCurveMode"), self.curve.xml());
        }
        if self.custom_curve != before.custom_curve {
            doc.set(&k("OutputCurveCustom"), &self.custom_curve);
        }
        if self.two_stage != before.two_stage {
            doc.set(&k("TwoStageMode"), self.two_stage.xml());
        }
    }
}

/// Where a gyro mode keeps its trigger list and options.
struct GyroKeys {
    triggers: &'static str,
    cond: &'static str,
    turns: &'static str,
    toggle: Option<&'static str>,
}

fn gyro_keys(mode: GyroMode) -> Option<GyroKeys> {
    Some(match mode {
        GyroMode::Controls => GyroKeys {
            triggers: "GyroControlsSettings/Triggers",
            cond: "GyroControlsSettings/TriggerCond",
            turns: "GyroControlsSettings/TriggerTurns",
            toggle: Some("GyroControlsSettings/Toggle"),
        },
        GyroMode::Mouse => GyroKeys { triggers: "SATriggers", cond: "SATriggerCond", turns: "GyroTriggerTurns", toggle: Some("GyroMouseToggle") },
        GyroMode::MouseJoystick => GyroKeys {
            triggers: "GyroMouseStickTriggers",
            cond: "GyroMouseStickTriggerCond",
            turns: "GyroMouseStickTriggerTurns",
            toggle: Some("GyroMouseStickToggle"),
        },
        GyroMode::DirectionalSwipe => GyroKeys {
            triggers: "GyroSwipeSettings/Triggers",
            cond: "GyroSwipeSettings/TriggerCond",
            turns: "GyroSwipeSettings/TriggerTurns",
            toggle: None,
        },
        _ => return None,
    })
}

/// The labels of gyro trigger tokens, by index (`gyroTriggerItems`); -1 is "Always on".
pub const GYRO_TRIGGER_NAMES: &[&str] = &[
    "Cross", "Circle", "Square", "Triangle", "L1", "L2", "R1", "R2", "Up", "Down", "Left", "Right", "L3", "R3", "Finger on touchpad",
    "2 fingers on touchpad", "Options", "Share", "PS", "Touchpad click", "Mute", "Side L", "Side R",
];

pub fn parse_triggers(s: &str) -> Vec<i32> {
    let mut v: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    if v.is_empty() {
        v.push(-1);
    }
    v
}

pub fn join_triggers(v: &[i32]) -> String {
    if v.is_empty() || v.contains(&-1) {
        return "-1".into();
    }
    v.iter().map(i32::to_string).collect::<Vec<_>>().join(",")
}

#[derive(Clone, Debug, PartialEq)]
pub struct GyroCfg {
    pub mode: GyroMode,
    pub sensitivity: i32,
    pub vertical_scale: i32,
    pub invert_x: bool,
    pub invert_y: bool,
    pub smoothing: bool,
    pub triggers: Vec<i32>,
    /// Triggers combine with "and" (true) or "or".
    pub cond_and: bool,
    pub toggle: bool,
    pub mouse_dead_zone: i32,
    pub mouse_min_threshold: f64,
    pub mouse_jitter_comp: bool,
    pub stick_dead_zone: i32,
    pub stick_max_zone: i32,
}

impl GyroCfg {
    pub fn read(doc: &ProfileDoc) -> GyroCfg {
        let mode = GyroMode::from_xml(&doc.s("GyroOutputMode", "Controls")).unwrap_or(GyroMode::Controls);
        let (triggers, cond_and, toggle) = match gyro_keys(mode) {
            Some(k) => (
                parse_triggers(&doc.s(k.triggers, "-1")),
                !doc.s(k.cond, "and").eq_ignore_ascii_case("or"),
                k.toggle.is_some_and(|t| doc.b(t, false)),
            ),
            None => (vec![-1], true, false),
        };
        let inv = doc.i("GyroInvert", 0);
        let sinv = doc.i("GyroMouseStickInvert", 0);
        // the mouse uses bit 2 for X and bit 1 for Y; the mouse joystick the other way round
        let (invert_x, invert_y) = if mode == GyroMode::MouseJoystick { (sinv & 1 != 0, sinv & 2 != 0) } else { (inv & 2 != 0, inv & 1 != 0) };
        let smoothing = match mode {
            GyroMode::MouseJoystick => doc.b("GyroMouseStickSmoothingSettings/UseSmoothing", false),
            _ => doc.b("GyroMouseSmoothingSettings/UseSmoothing", false),
        };
        GyroCfg {
            mode,
            sensitivity: doc.i("GyroSensitivity", 100) as i32,
            vertical_scale: doc.i("GyroSensVerticalScale", 100) as i32,
            invert_x,
            invert_y,
            smoothing,
            triggers,
            cond_and,
            toggle,
            mouse_dead_zone: doc.i("GyroMouseDeadZone", 10) as i32,
            mouse_min_threshold: doc.f("GyroMouseMinThreshold", 1.0),
            mouse_jitter_comp: doc.b("GyroMouseJitterCompensation", true),
            stick_dead_zone: doc.i("GyroMouseStickDeadZone", 30) as i32,
            stick_max_zone: doc.i("GyroMouseStickMaxZone", 830) as i32,
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, before: &GyroCfg) {
        if self.mode != before.mode {
            doc.set("GyroOutputMode", self.mode.xml());
        }
        let mode = self.mode;
        if self.sensitivity != before.sensitivity {
            doc.set_i("GyroSensitivity", self.sensitivity.clamp(0, 500) as i64);
        }
        if self.vertical_scale != before.vertical_scale {
            doc.set_i("GyroSensVerticalScale", self.vertical_scale.clamp(0, 400) as i64);
        }
        if self.invert_x != before.invert_x || self.invert_y != before.invert_y {
            let (path, xb, yb) = if mode == GyroMode::MouseJoystick { ("GyroMouseStickInvert", 1, 2) } else { ("GyroInvert", 2, 1) };
            let mut v = doc.i(path, 0);
            v = if self.invert_x { v | xb } else { v & !xb };
            v = if self.invert_y { v | yb } else { v & !yb };
            doc.set_i(path, v);
        }
        if self.smoothing != before.smoothing {
            let path = if mode == GyroMode::MouseJoystick { "GyroMouseStickSmoothingSettings/UseSmoothing" } else { "GyroMouseSmoothingSettings/UseSmoothing" };
            doc.set_b(path, self.smoothing);
        }
        if let Some(k) = gyro_keys(mode) {
            if self.triggers != before.triggers {
                doc.set(k.triggers, &join_triggers(&self.triggers));
            }
            if self.cond_and != before.cond_and {
                doc.set(k.cond, if self.cond_and { "and" } else { "or" });
            }
            if self.toggle != before.toggle {
                if let Some(t) = k.toggle {
                    doc.set_b(t, self.toggle);
                }
            }
        }
        if self.mouse_dead_zone != before.mouse_dead_zone {
            doc.set_i("GyroMouseDeadZone", self.mouse_dead_zone.clamp(0, 1000) as i64);
        }
        if self.mouse_min_threshold != before.mouse_min_threshold {
            doc.set_f("GyroMouseMinThreshold", self.mouse_min_threshold.clamp(1.0, 40.0));
        }
        if self.mouse_jitter_comp != before.mouse_jitter_comp {
            doc.set_b("GyroMouseJitterCompensation", self.mouse_jitter_comp);
        }
        if self.stick_dead_zone != before.stick_dead_zone {
            doc.set_i("GyroMouseStickDeadZone", self.stick_dead_zone.max(0) as i64);
        }
        if self.stick_max_zone != before.stick_max_zone {
            doc.set_i("GyroMouseStickMaxZone", self.stick_max_zone.max(0) as i64);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchCfg {
    pub mode: TouchMode,
    pub sensitivity: i32,
    pub jitter_comp: bool,
    pub lower_right_click: bool,
    pub double_tap: bool,
    pub click_passthru: bool,
    pub start_off: bool,
    pub toggle_enabled: bool,
    /// 0 none, 1 X, 2 Y, 3 both.
    pub invert: i32,
    pub rotation: f64,
    pub min_threshold: f64,
    pub trackball: bool,
    pub trackball_friction: f64,
    pub swipe_distance: i32,
}

impl TouchCfg {
    pub fn read(doc: &ProfileDoc) -> TouchCfg {
        TouchCfg {
            mode: TouchMode::from_xml(&doc.s("TouchpadOutputMode", "Mouse")).unwrap_or(TouchMode::Mouse),
            sensitivity: doc.i("touchSensitivity", 100) as i32,
            jitter_comp: doc.b("touchpadJitterCompensation", true),
            lower_right_click: doc.b("lowerRCOn", false),
            double_tap: doc.b("doubleTap", false),
            click_passthru: doc.b("TouchpadClickPassthru", false),
            start_off: doc.b("StartTouchpadOff", false),
            toggle_enabled: doc.b("touchToggle", true),
            invert: doc.i("TouchpadInvert", 0).clamp(0, 3) as i32,
            rotation: doc.f("TouchRelMouseRotation", 0.0),
            min_threshold: doc.f("TouchRelMouseMinThreshold", 1.0),
            trackball: doc.b("TrackballMode", false),
            trackball_friction: doc.f("TrackballFriction", 10.0),
            swipe_distance: doc.i("TouchpadSwipeDistance", 200) as i32,
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, before: &TouchCfg) {
        if self.mode != before.mode {
            doc.set("TouchpadOutputMode", self.mode.xml());
        }
        if self.sensitivity != before.sensitivity {
            doc.set_i("touchSensitivity", self.sensitivity.clamp(0, 500) as i64);
        }
        if self.jitter_comp != before.jitter_comp {
            doc.set_b("touchpadJitterCompensation", self.jitter_comp);
        }
        if self.lower_right_click != before.lower_right_click {
            doc.set_b("lowerRCOn", self.lower_right_click);
        }
        if self.double_tap != before.double_tap {
            doc.set_b("doubleTap", self.double_tap);
        }
        if self.click_passthru != before.click_passthru {
            doc.set_b("TouchpadClickPassthru", self.click_passthru);
        }
        if self.start_off != before.start_off {
            doc.set_b("StartTouchpadOff", self.start_off);
        }
        if self.toggle_enabled != before.toggle_enabled {
            doc.set_b("touchToggle", self.toggle_enabled);
        }
        if self.invert != before.invert {
            doc.set_i("TouchpadInvert", self.invert.clamp(0, 3) as i64);
        }
        if self.rotation != before.rotation {
            doc.set_f("TouchRelMouseRotation", self.rotation.clamp(-180.0, 180.0));
        }
        if self.min_threshold != before.min_threshold {
            doc.set_f("TouchRelMouseMinThreshold", self.min_threshold.clamp(1.0, 40.0));
        }
        if self.trackball != before.trackball {
            doc.set_b("TrackballMode", self.trackball);
        }
        if self.trackball_friction != before.trackball_friction {
            doc.set_f("TrackballFriction", self.trackball_friction.clamp(0.1, 20.0));
        }
        if self.swipe_distance != before.swipe_distance {
            doc.set_i("TouchpadSwipeDistance", self.swipe_distance.clamp(50, 600) as i64);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightCfg {
    pub mode: LightMode,
    pub color: [u8; 3],
    pub battery_indicator: bool,
    pub low_color: [u8; 3],
    pub charging_color: [u8; 3],
    pub flash_color: [u8; 3],
    /// Battery % that starts flashing; below zero is off.
    pub flash_at: i32,
    /// Seconds per rainbow cycle; 0 is off.
    pub rainbow: f64,
}

impl LightCfg {
    pub fn read(doc: &ProfileDoc) -> LightCfg {
        let col = |n: &str, d: [u8; 3]| doc.color(n).unwrap_or(d);
        LightCfg {
            mode: LightMode::from_xml(&doc.s("LightbarMode", "DS4Win")).unwrap_or(LightMode::Profile),
            color: col("Color", [0, 0, 255]),
            battery_indicator: doc.b("ledAsBatteryIndicator", false),
            low_color: col("LowColor", [0, 0, 0]),
            charging_color: col("ChargingColor", [0, 0, 0]),
            flash_color: col("FlashColor", [0, 0, 0]),
            flash_at: doc.i("flashBatteryAt", 0) as i32,
            rainbow: doc.f("Rainbow", 0.0),
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, before: &LightCfg) {
        if self.mode != before.mode {
            doc.set("LightbarMode", self.mode.xml());
        }
        for (n, new, old) in [
            ("Color", self.color, before.color),
            ("LowColor", self.low_color, before.low_color),
            ("ChargingColor", self.charging_color, before.charging_color),
            ("FlashColor", self.flash_color, before.flash_color),
        ] {
            if new != old {
                doc.set_color(n, new);
            }
        }
        if self.battery_indicator != before.battery_indicator {
            doc.set_b("ledAsBatteryIndicator", self.battery_indicator);
        }
        if self.flash_at != before.flash_at {
            doc.set_i("flashBatteryAt", self.flash_at.clamp(-10, 100) as i64);
        }
        if self.rainbow != before.rainbow {
            doc.set_f("Rainbow", self.rainbow.clamp(0.0, 60.0));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RumbleCfg {
    /// Percent, 0..200.
    pub boost: i32,
    /// Seconds before a stuck rumble stops; 0 is never.
    pub autostop: i32,
    pub inverse_motors: bool,
    /// `outputDataToDS4`: send the game's rumble and lightbar to the physical controller.
    pub game_feedback: bool,
}

impl RumbleCfg {
    pub fn read(doc: &ProfileDoc) -> RumbleCfg {
        RumbleCfg {
            boost: doc.i("RumbleBoost", 100) as i32,
            autostop: doc.i("RumbleAutostopTime", 0) as i32,
            inverse_motors: doc.b("InverseRumbleMotors", false),
            game_feedback: doc.b("outputDataToDS4", false),
        }
    }

    pub fn write(&self, doc: &mut ProfileDoc, before: &RumbleCfg) {
        if self.boost != before.boost {
            doc.set_i("RumbleBoost", self.boost.clamp(0, 200) as i64);
        }
        if self.autostop != before.autostop {
            doc.set_i("RumbleAutostopTime", self.autostop.clamp(0, 3600) as i64);
        }
        if self.inverse_motors != before.inverse_motors {
            doc.set_b("InverseRumbleMotors", self.inverse_motors);
        }
        if self.game_feedback != before.game_feedback {
            doc.set_b("outputDataToDS4", self.game_feedback);
        }
    }
}

impl ProfileDoc {
    /// The emulated controller; `None` when the element holds something unknown.
    pub fn output_kind(&self) -> Option<OutputKind> {
        match self.get("OutputContDevice") {
            Some(s) => OutputKind::parse(&s),
            None => Some(OutputKind::X360),
        }
    }

    pub fn set_output_kind(&mut self, k: OutputKind) {
        self.set("OutputContDevice", k.xml());
    }
}

// ---- mappings ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Normal,
    Shift,
}

impl Layer {
    pub fn element(self) -> &'static str {
        match self {
            Layer::Normal => "Control",
            Layer::Shift => "ShiftControl",
        }
    }
}

/// What a physical control does in one layer.
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    /// Not in the profile: the control does what it normally does.
    Default,
    /// An output button or axis, as `getX360ControlString` spells it (mouse
    /// buttons and mouse movement are in this family too).
    Button(String),
    Key { vk: u16, scan_code: bool, toggle: bool },
    /// A macro, kept verbatim (`/`-separated step numbers).
    Macro(String),
    Unbound,
}

impl Binding {
    pub fn label(&self) -> String {
        match self {
            Binding::Default => "Default".into(),
            Binding::Button(b) => b.clone(),
            Binding::Key { vk, .. } => format!("Key: {}", crate::controls::vk_name(*vk)),
            Binding::Macro(m) => {
                let n = m.split('/').filter(|s| !s.trim().is_empty()).count();
                format!("Macro ({n} steps)")
            }
            Binding::Unbound => "Unbound".into(),
        }
    }
}

const FLAG_NAMES: [&str; 6] = ["ScanCode", "Toggle", "Unbound", "Macro", "HoldMacro", "RepeatMacro"];

fn key_flags(doc: &ProfileDoc, layer: Layer, control: &str) -> Vec<&'static str> {
    let t = doc.s(&format!("{}/KeyType/{control}", layer.element()), "");
    FLAG_NAMES.iter().copied().filter(|f| t.contains(f)).collect()
}

impl ProfileDoc {
    pub fn binding(&self, layer: Layer, control: &str) -> Binding {
        let l = layer.element();
        if let Some(m) = self.get(&format!("{l}/Macro/{control}")) {
            return Binding::Macro(m);
        }
        let flags = key_flags(self, layer, control);
        if let Some(vk) = self.get_i(&format!("{l}/Key/{control}")) {
            return Binding::Key { vk: vk.clamp(0, u16::MAX as i64) as u16, scan_code: flags.contains(&"ScanCode"), toggle: flags.contains(&"Toggle") };
        }
        if let Some(b) = self.get(&format!("{l}/Button/{control}")) {
            if b == crate::controls::UNBOUND || b.is_empty() {
                return Binding::Unbound;
            }
            return Binding::Button(b);
        }
        Binding::Default
    }

    /// The shift trigger index stored on a control's mapping, if any.
    pub fn shift_trigger(&self, control: &str) -> Option<i32> {
        ["Button", "Key", "Macro"].iter().find_map(|k| self.attr(&format!("ShiftControl/{k}/{control}"), "Trigger")).and_then(|t| t.trim().parse().ok())
    }

    /// The trigger used by most of the shift layer (new shift mappings reuse it).
    pub fn shift_trigger_in_use(&self) -> Option<i32> {
        let mut counts: Vec<(i32, usize)> = vec![];
        for k in ["Button", "Key", "Macro"] {
            for c in self.children(&format!("ShiftControl/{k}")) {
                if let Some(t) = self.attr(&format!("ShiftControl/{k}/{c}"), "Trigger").and_then(|t| t.trim().parse::<i32>().ok()) {
                    match counts.iter_mut().find(|(n, _)| *n == t) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((t, 1)),
                    }
                }
            }
        }
        counts.into_iter().max_by_key(|(_, n)| *n).map(|(t, _)| t)
    }

    /// Controls that have a mapping in the layer.
    pub fn bound_controls(&self, layer: Layer) -> Vec<String> {
        let l = layer.element();
        let mut out: Vec<String> = vec![];
        for k in ["Button", "Key", "Macro"] {
            for c in self.children(&format!("{l}/{k}")) {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        out
    }

    /// Assigns a control. `trigger` is the shift trigger (shift layer only).
    pub fn set_binding(&mut self, layer: Layer, control: &str, b: &Binding, trigger: Option<i32>) {
        let l = layer.element();
        let old_flags = key_flags(self, layer, control);
        let keep = match b {
            Binding::Button(_) | Binding::Unbound => "Button",
            Binding::Key { .. } => "Key",
            Binding::Macro(_) => "Macro",
            Binding::Default => "",
        };
        // the control may be mapped in one family only; the family being written is edited in place
        for k in ["Button", "Key", "Macro", "KeyType"] {
            if k != keep {
                self.remove(&format!("{l}/{k}/{control}"));
            }
        }
        let mut flags: Vec<&str> = old_flags.iter().copied().filter(|f| matches!(*f, "HoldMacro" | "RepeatMacro")).collect();
        let target = format!("{l}/{keep}/{control}");
        match b {
            Binding::Default => return,
            Binding::Unbound => flags.push("Unbound"),
            Binding::Key { scan_code, toggle, .. } => {
                if *scan_code {
                    flags.push("ScanCode");
                }
                if *toggle {
                    flags.push("Toggle");
                }
            }
            Binding::Macro(_) => flags.push("Macro"),
            Binding::Button(_) => {}
        }
        let text = match b {
            Binding::Button(name) => name.clone(),
            Binding::Unbound => crate::controls::UNBOUND.to_owned(),
            Binding::Key { vk, .. } => vk.to_string(),
            Binding::Macro(m) => m.clone(),
            Binding::Default => unreachable!(),
        };
        self.set(&target, &text);
        if layer == Layer::Shift {
            let t = trigger.filter(|t| *t > 0).or_else(|| self.shift_trigger_in_use()).unwrap_or(1);
            self.set_attr(&target, "Trigger", Some(&t.to_string()));
        }
        self.remove(&format!("{l}/KeyType/{control}"));
        if !flags.is_empty() {
            let order = ["HoldMacro", "Macro", "Toggle", "ScanCode", "RepeatMacro", "Unbound"];
            let mut sorted: Vec<&str> = order.iter().copied().filter(|o| flags.contains(o)).collect();
            sorted.dedup();
            self.set(&format!("{l}/KeyType/{control}"), &sorted.concat());
        }
    }
}

// ---- scalar table -------------------------------------------------------------------

/// Kinds of plain value the Advanced page edits from a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    /// The file holds seconds; the editor shows minutes.
    Minutes { max: i64 },
    Float { min: f64, max: f64 },
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct Scalar {
    pub group: &'static str,
    pub element: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = "<!-- DS4Windows Configuration Data. 12/16/2026 10:11:12 AM -->\r\n<!-- Made with DS4Windows version 5.0.102 -->\r\n\r\n<DS4Windows app_version=\"5.0.102\" config_version=\"5\">\r\n  <touchToggle>True</touchToggle>\r\n  <idleDisconnectTimeout>900</idleDisconnectTimeout>\r\n  <Color>0,0,255</Color>\r\n  <RumbleBoost>100</RumbleBoost>\r\n  <LSDeadZone>10</LSDeadZone>\r\n  <Sensitivity>1|1|1|1|1|1</Sensitivity>\r\n  <LaunchProgram />\r\n  <SomethingNew Attr=\"1\">\r\n    <Nested>x &amp; y</Nested>\r\n  </SomethingNew>\r\n  <GyroOutputMode>Controls</GyroOutputMode>\r\n  <Control>\r\n    <Button>\r\n      <Cross>Left Mouse Button</Cross>\r\n    </Button>\r\n  </Control>\r\n  <ShiftControl />\r\n</DS4Windows>\r\n";

    fn doc() -> ProfileDoc {
        ProfileDoc::parse(SAMPLE).unwrap()
    }

    #[test]
    fn untouched_document_is_written_back_byte_for_byte() {
        assert_eq!(doc().to_xml(), SAMPLE);
    }

    #[test]
    fn parse_write_parse_is_equal() {
        let a = doc();
        let b = ProfileDoc::parse(&a.to_xml()).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.to_xml(), b.to_xml());
    }

    #[test]
    fn lf_files_stay_lf() {
        let lf = SAMPLE.replace("\r\n", "\n");
        assert_eq!(ProfileDoc::parse(&lf).unwrap().to_xml(), lf);
    }

    #[test]
    fn rejects_other_roots_and_garbage() {
        assert!(ProfileDoc::parse("<Other/>").is_err());
        assert!(ProfileDoc::parse("not xml").is_err());
        assert!(ProfileDoc::parse("<DS4Windows><a></DS4Windows>").is_err());
    }

    #[test]
    fn editing_one_field_leaves_every_other_line_alone() {
        let mut d = doc();
        d.set_i("LSDeadZone", 25);
        let out = d.to_xml();
        let expected = SAMPLE.replace("<LSDeadZone>10</LSDeadZone>", "<LSDeadZone>25</LSDeadZone>");
        assert_eq!(out, expected);
    }

    #[test]
    fn unknown_elements_and_attributes_survive_edits() {
        let mut d = doc();
        d.set_b("touchToggle", false);
        d.set_f("RumbleBoost", 150.0);
        let out = d.to_xml();
        assert!(out.contains("<SomethingNew Attr=\"1\">"));
        assert!(out.contains("<Nested>x &amp; y</Nested>"));
        assert!(out.contains("<touchToggle>False</touchToggle>"));
        assert!(out.contains("<RumbleBoost>150</RumbleBoost>"));
        assert!(out.starts_with("<!-- DS4Windows Configuration Data."));
    }

    #[test]
    fn new_elements_keep_the_pretty_printing() {
        let mut d = doc();
        d.set_f("LSRotation", 12.5);
        let out = d.to_xml();
        assert!(out.contains("<ShiftControl />\r\n  <LSRotation>12.5</LSRotation>\r\n</DS4Windows>"), "{out}");
        assert_eq!(d, ProfileDoc::parse(&out).unwrap());
    }

    #[test]
    fn composite_sensitivity_changes_one_slot() {
        let mut d = doc();
        assert_eq!(d.sens(1), 1.0);
        d.set_sens(1, 1.5);
        assert_eq!(d.get("Sensitivity").unwrap(), "1|1.5|1|1|1|1");
        assert_eq!(d.sens(1), 1.5);
        assert_eq!(d.sens(0), 1.0);
    }

    #[test]
    fn stick_round_trip_and_diff_writes() {
        let mut d = doc();
        let before = StickCfg::read(&d, Side::Left);
        assert_eq!(before.dead_zone, 10);
        assert_eq!(before.curve, Curve::Linear);
        let mut s = before.clone();
        s.dead_zone = 30;
        s.curve = Curve::Cubic;
        s.sensitivity = 2.0;
        s.rotation = -45.0;
        s.outer_bind_invert = true;
        s.write(&mut d, Side::Left, &before);
        let after = StickCfg::read(&d, Side::Left);
        assert_eq!(after, s);
        assert_eq!(d.get("LSOutputCurveMode").unwrap(), "cubic");
        assert!(!d.has("RSDeadZone"), "right stick untouched");
        assert!(!d.has("LSMaxZone"), "unchanged fields are not created");
    }

    #[test]
    fn right_stick_uses_rs_names_and_slot_one() {
        let mut d = doc();
        let b = StickCfg::read(&d, Side::Right);
        let mut s = b.clone();
        s.max_zone = 90;
        s.sensitivity = 0.5;
        s.write(&mut d, Side::Right, &b);
        assert_eq!(d.i("RSMaxZone", 0), 90);
        assert_eq!(d.sens(1), 0.5);
        assert_eq!(d.sens(0), 1.0);
    }

    #[test]
    fn trigger_round_trip() {
        let mut d = doc();
        let b = TriggerCfg::read(&d, TrigSide::R2);
        let mut t = b.clone();
        t.dead_zone = 20;
        t.max_zone = 80;
        t.curve = Curve::Quadratic;
        t.two_stage = TwoStage::HairTrigger;
        t.sensitivity = 3.0;
        t.write(&mut d, TrigSide::R2, &b);
        assert_eq!(TriggerCfg::read(&d, TrigSide::R2), t);
        assert_eq!(d.i("RightTriggerMiddle", 0), 20);
        assert_eq!(d.get("R2TwoStageMode").unwrap(), "HairTrigger");
        assert_eq!(d.sens(3), 3.0);
        assert!(!d.has("LeftTriggerMiddle"));
    }

    #[test]
    fn gyro_round_trip_per_mode() {
        let mut d = doc();
        let b = GyroCfg::read(&d);
        assert_eq!(b.mode, GyroMode::Controls);
        let mut g = b.clone();
        g.mode = GyroMode::Mouse;
        g.sensitivity = 250;
        g.invert_y = true;
        g.smoothing = true;
        g.write(&mut d, &b);
        let r = GyroCfg::read(&d);
        assert_eq!(r.mode, GyroMode::Mouse);
        assert_eq!(r.sensitivity, 250);
        assert!(r.invert_y && !r.invert_x);
        assert!(r.smoothing);
        assert_eq!(d.i("GyroInvert", 0), 1);
        // triggers for the mouse mode live in SATriggers
        let b2 = r.clone();
        let mut g2 = r;
        g2.triggers = vec![5, 7];
        g2.cond_and = false;
        g2.write(&mut d, &b2);
        assert_eq!(d.get("SATriggers").unwrap(), "5,7");
        assert_eq!(d.get("SATriggerCond").unwrap(), "or");
        assert_eq!(GyroCfg::read(&d).triggers, vec![5, 7]);
        // mouse joystick inverts the other way round
        let b3 = GyroCfg::read(&d);
        let mut g3 = b3.clone();
        g3.mode = GyroMode::MouseJoystick;
        g3.write(&mut d, &b3);
        let mut b4 = GyroCfg::read(&d);
        b4.invert_x = false;
        let mut g4 = b4.clone();
        g4.invert_x = true;
        g4.write(&mut d, &b4);
        assert_eq!(d.i("GyroMouseStickInvert", 0), 1);
    }

    #[test]
    fn trigger_tokens() {
        assert_eq!(parse_triggers("-1"), vec![-1]);
        assert_eq!(parse_triggers("4,5"), vec![4, 5]);
        assert_eq!(parse_triggers(""), vec![-1]);
        assert_eq!(join_triggers(&[4, -1]), "-1");
        assert_eq!(join_triggers(&[]), "-1");
    }

    #[test]
    fn touchpad_round_trip() {
        let mut d = doc();
        let b = TouchCfg::read(&d);
        assert_eq!(b.mode, TouchMode::Mouse);
        let mut t = b.clone();
        t.mode = TouchMode::Controls;
        t.sensitivity = 300;
        t.double_tap = true;
        t.invert = 3;
        t.trackball = true;
        t.write(&mut d, &b);
        assert_eq!(TouchCfg::read(&d), t);
        assert_eq!(d.get("TouchpadOutputMode").unwrap(), "Controls");
        assert_eq!(d.get("doubleTap").unwrap(), "True");
    }

    #[test]
    fn lightbar_round_trip() {
        let mut d = doc();
        let b = LightCfg::read(&d);
        assert_eq!(b.color, [0, 0, 255]);
        let mut l = b.clone();
        l.color = [255, 128, 0];
        l.mode = LightMode::Passthru;
        l.battery_indicator = true;
        l.low_color = [255, 0, 0];
        l.flash_at = 20;
        l.rainbow = 5.0;
        l.write(&mut d, &b);
        assert_eq!(LightCfg::read(&d), l);
        assert_eq!(d.get("Color").unwrap(), "255,128,0");
        assert_eq!(d.get("LightbarMode").unwrap(), "Passthru");
    }

    #[test]
    fn rumble_round_trip() {
        let mut d = doc();
        let b = RumbleCfg::read(&d);
        let mut r = b.clone();
        r.boost = 175;
        r.autostop = 30;
        r.inverse_motors = true;
        r.game_feedback = true;
        r.write(&mut d, &b);
        assert_eq!(RumbleCfg::read(&d), r);
        assert_eq!(d.get("outputDataToDS4").unwrap(), "True");
    }

    #[test]
    fn output_kind_reads_old_and_new_spellings() {
        let mut d = doc();
        assert_eq!(d.output_kind(), Some(OutputKind::X360), "absent means the default");
        d.set("OutputContDevice", "DS4");
        assert_eq!(d.output_kind(), Some(OutputKind::DS4));
        d.set_output_kind(OutputKind::DualSense);
        assert_eq!(d.get("OutputContDevice").unwrap(), "ViiperDualSense");
        d.set("OutputContDevice", "ViiperGameCube");
        assert_eq!(d.output_kind(), None, "unknown types are left to the caller");
        for k in OutputKind::ALL {
            assert_eq!(OutputKind::parse(k.xml()), Some(*k));
        }
    }

    #[test]
    fn bindings_read_all_kinds() {
        let mut d = doc();
        assert_eq!(d.binding(Layer::Normal, "Cross"), Binding::Button("Left Mouse Button".into()));
        assert_eq!(d.binding(Layer::Normal, "Circle"), Binding::Default);
        d.set_binding(Layer::Normal, "Circle", &Binding::Key { vk: 0x41, scan_code: true, toggle: false }, None);
        assert_eq!(d.binding(Layer::Normal, "Circle"), Binding::Key { vk: 0x41, scan_code: true, toggle: false });
        assert_eq!(d.get("Control/KeyType/Circle").unwrap(), "ScanCode");
        d.set_binding(Layer::Normal, "Square", &Binding::Unbound, None);
        assert_eq!(d.binding(Layer::Normal, "Square"), Binding::Unbound);
        assert_eq!(d.get("Control/Button/Square").unwrap(), "Unbound");
        assert_eq!(d.get("Control/KeyType/Square").unwrap(), "Unbound");
        d.set_binding(Layer::Normal, "L1", &Binding::Macro("65/66".into()), None);
        assert_eq!(d.binding(Layer::Normal, "L1"), Binding::Macro("65/66".into()));
        assert_eq!(d.get("Control/KeyType/L1").unwrap(), "Macro");
    }

    #[test]
    fn reassigning_replaces_the_old_kind() {
        let mut d = doc();
        d.set_binding(Layer::Normal, "Cross", &Binding::Key { vk: 0x20, scan_code: false, toggle: true }, None);
        assert!(!d.has("Control/Button/Cross"));
        assert_eq!(d.get("Control/Key/Cross").unwrap(), "32");
        assert_eq!(d.get("Control/KeyType/Cross").unwrap(), "Toggle");
        d.set_binding(Layer::Normal, "Cross", &Binding::Button("A Button".into()), None);
        assert!(!d.has("Control/Key"), "empty sections are removed");
        assert!(!d.has("Control/KeyType"));
        assert_eq!(d.binding(Layer::Normal, "Cross"), Binding::Button("A Button".into()));
        d.set_binding(Layer::Normal, "Cross", &Binding::Default, None);
        assert_eq!(d.binding(Layer::Normal, "Cross"), Binding::Default);
        assert!(!d.has("Control/Button"));
    }

    #[test]
    fn shift_layer_carries_a_trigger() {
        let mut d = doc();
        d.set_binding(Layer::Shift, "Cross", &Binding::Button("B Button".into()), Some(12));
        assert_eq!(d.attr("ShiftControl/Button/Cross", "Trigger").unwrap(), "12");
        assert_eq!(d.shift_trigger("Cross"), Some(12));
        // a second one reuses the trigger in use
        d.set_binding(Layer::Shift, "Circle", &Binding::Button("A Button".into()), None);
        assert_eq!(d.shift_trigger("Circle"), Some(12));
        assert_eq!(d.bound_controls(Layer::Shift), vec!["Cross", "Circle"]);
        // the normal layer is untouched
        assert_eq!(d.binding(Layer::Normal, "Cross"), Binding::Button("Left Mouse Button".into()));
        let again = ProfileDoc::parse(&d.to_xml()).unwrap();
        assert_eq!(again, d);
    }

    #[test]
    fn editing_a_mapping_is_a_small_textual_diff() {
        let mut d = doc();
        d.set_binding(Layer::Normal, "Cross", &Binding::Button("Right Mouse Button".into()), None);
        assert_eq!(d.to_xml(), SAMPLE.replace("Left Mouse Button", "Right Mouse Button"));
    }

    #[test]
    fn remove_keeps_neighbours() {
        let mut d = doc();
        assert!(d.remove("LSDeadZone"));
        assert!(!d.has("LSDeadZone"));
        assert!(d.has("Sensitivity"));
        assert_eq!(d, ProfileDoc::parse(&d.to_xml()).unwrap());
        assert!(!d.remove("Nope"));
    }

    #[test]
    fn fmt_f64_is_dotnet_like() {
        assert_eq!(fmt_f64(100.0), "100");
        assert_eq!(fmt_f64(0.5), "0.5");
        assert_eq!(fmt_f64(0.1 + 0.2), "0.3");
        assert_eq!(fmt_f64(-45.0), "-45");
    }

    #[test]
    fn colours_parse() {
        let d = doc();
        assert_eq!(d.color("Color"), Some([0, 0, 255]));
        assert_eq!(d.color("LowColor"), None);
    }
}
