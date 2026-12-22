//! Message types of the core <-> UI pipe protocol v1.5 (docs/zima/api.md).
#![allow(dead_code)]
//! One JSON object per line, `t` is the type, requests carry `id`.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const PROTO: u32 = 1;
pub const CLIENT: &str = "ds4zima-ui/0.1";
#[cfg(windows)]
pub const PIPE_NAME: &str = r"\\.\pipe\ds4zima-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    DS4,
    DualSense,
    JoyConL,
    JoyConR,
    JoyConPair,
    SwitchPro,
    Switch2Pro,
    GameCube,
    DS3,
    GenericHid,
    #[serde(other)]
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::DS4 => "DualShock 4",
            Kind::DualSense => "DualSense",
            Kind::JoyConL => "Joy-Con (L)",
            Kind::JoyConR => "Joy-Con (R)",
            Kind::JoyConPair => "Joy-Con pair",
            Kind::SwitchPro => "Switch Pro",
            Kind::Switch2Pro => "Switch 2 Pro",
            Kind::GameCube => "GameCube",
            Kind::DS3 => "DualShock 3",
            Kind::GenericHid => "Generic HID",
            Kind::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Conn {
    BT,
    USB,
    SONYWA,
    #[serde(other)]
    Other,
}

impl Conn {
    pub fn label(self) -> &'static str {
        match self {
            Conn::BT => "Bluetooth",
            Conn::USB => "USB",
            Conn::SONYWA => "Sony wireless adapter",
            Conn::Other => "Unknown",
        }
    }
}

/// Output device type of a controller or a slot (`Empty` only appears on slots).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputType {
    X360,
    DS4,
    DualSense,
    XboxOne,
    GenericJoystick,
    None,
    Empty,
}

impl OutputType {
    pub const CHOICES: [OutputType; 6] = [
        OutputType::X360,
        OutputType::DS4,
        OutputType::DualSense,
        OutputType::XboxOne,
        OutputType::GenericJoystick,
        OutputType::Empty,
    ];
    pub fn label(self) -> &'static str {
        match self {
            OutputType::X360 => "Xbox 360",
            OutputType::DS4 => "DualShock 4",
            OutputType::DualSense => "DualSense",
            OutputType::XboxOne => "Xbox One",
            OutputType::GenericJoystick => "Generic joystick",
            OutputType::None => "None",
            OutputType::Empty => "Empty",
        }
    }
}

/// Which half of a Joy-Con pair a controller is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    L,
    R,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::L => Side::R,
            Side::R => Side::L,
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Side::L => "left",
            Side::R => "right",
        }
    }
}

/// How a standalone Joy-Con is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Generation {
    Original,
    JoyCon2,
    #[serde(other)]
    Other,
}

/// The v1.1 `joyCon` object (present for original Joy-Cons and Joy-Con 2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoyCon {
    pub side: Side,
    pub linked: bool,
    pub partner: Option<u32>,
    pub owner: bool,
    pub can_link: bool,
    pub hold: Hold,
    pub generation: Generation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Controller {
    pub index: u32,
    pub mac: String,
    pub name: String,
    pub kind: Kind,
    pub conn: Conn,
    pub battery: u8,
    pub charging: bool,
    pub profile: String,
    pub output_slot: Option<u32>,
    pub output_type: OutputType,
    pub exclusive: bool,
    pub color: Option<String>,
    pub paired_with: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joy_con: Option<JoyCon>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub slot: u32,
    #[serde(rename = "type")]
    pub ty: OutputType,
    pub permanent: bool,
    pub input_index: Option<u32>,
}

/// A connected controller the core ignores because its family is off (v1.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blocked {
    pub family: String,
    pub name: String,
    pub conn: Conn,
}

/// Family name -> enabled (v1.2).
pub type Support = BTreeMap<String, bool>;

/// The controller families in the order the UI lists them: key, label, hint.
pub const FAMILIES: [(&str, &str, &str); 7] = [
    ("DS4", "DualShock 4", "PlayStation 4 controllers and most that copy them."),
    ("DualSense", "DualSense", "PlayStation 5 controllers, including the Edge."),
    ("SwitchPro", "Switch Pro", "The original Nintendo Switch Pro Controller."),
    ("JoyCon", "Joy-Con", "Original Nintendo Switch Joy-Cons."),
    ("GenericHid", "Generic gamepad", "Other supported gamepads, such as the Nyx Joy-Con."),
    ("DS3", "DualShock 3", "Needs a separate driver such as DsHidMini."),
    ("GameCube", "GameCube", "The Nintendo Switch 2 GameCube controller."),
];

pub fn family_label(key: &str) -> &str {
    FAMILIES.iter().find(|f| f.0 == key).map_or(key, |f| f.1)
}

/// Flat key -> bool | number | string. Sorted so the Settings page is stable.
pub type Settings = BTreeMap<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub time: String,
    pub level: Level,
    pub msg: String,
}

/// Controllers an auto-profile rule can name (v1.4).
pub const AUTO_SLOTS: usize = 8;

/// One auto-profile rule (v1.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoRule {
    /// Full program path, or a part of it with `^`, `*` or `$`. Empty for any.
    pub path: String,
    /// Window title, the same way. Empty for any.
    pub title: String,
    /// `Any`, `DualSense`, `DS4`, `DS3`, `SwitchPro` or `JoyCons`.
    pub device: String,
    pub enabled: bool,
    pub apply_to_all: bool,
    /// Profile per controller 1..8; empty leaves it as it is.
    pub profiles: Vec<String>,
    pub turn_off: bool,
}

impl Default for AutoRule {
    fn default() -> Self {
        AutoRule {
            path: String::new(),
            title: String::new(),
            device: "Any".into(),
            enabled: true,
            apply_to_all: false,
            profiles: vec![String::new(); AUTO_SLOTS],
            turn_off: false,
        }
    }
}

impl AutoRule {
    pub fn new() -> AutoRule {
        AutoRule::default()
    }
}

/// Bit positions of `buttons`, bit 0 upward.
pub const BUTTON_NAMES: [&str; 20] = [
    "Cross", "Circle", "Square", "Triangle", "L1", "R1", "L3", "R3", "Share", "Options", "PS", "Touch", "DUp",
    "DDown", "DLeft", "DRight", "Mute", "Capture", "SL", "SR",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub index: u32,
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    pub l2: u8,
    pub r2: u8,
    pub buttons: u32,
    #[serde(default)]
    pub gyro: [f32; 3],
    #[serde(default)]
    pub accel: [f32; 3],
    /// Fingers on a DS4 or DualSense touchpad (v1.3), up to two.
    #[serde(default)]
    pub touch: Vec<Touch>,
}

/// One finger on the touchpad: 0..1 from the left and from the top. `id`
/// changes with every new contact.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    pub id: u8,
    pub x: f32,
    pub y: f32,
}

impl Input {
    pub fn pressed(&self, bit: usize) -> bool {
        self.buttons & (1 << bit) != 0
    }
}

/// Everything the core sends. Replies carry `id`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Event {
    Ok {
        id: u32,
        #[serde(flatten)]
        rest: Map<String, Value>,
    },
    Err {
        id: u32,
        code: String,
        msg: String,
        /// Only for `ambiguous`: the Joy-Cons that could be the partner.
        #[serde(default)]
        candidates: Vec<u32>,
    },
    Busy,
    Snapshot {
        controllers: Vec<Controller>,
        #[serde(default, rename = "blockedDevices")]
        blocked: Vec<Blocked>,
        #[serde(default, rename = "deviceSupport")]
        support: Support,
        slots: Vec<Slot>,
        profiles: Vec<String>,
        settings: Settings,
        running: bool,
    },
    Controllers {
        controllers: Vec<Controller>,
        #[serde(default, rename = "blockedDevices")]
        blocked: Vec<Blocked>,
    },
    #[serde(rename = "deviceSupport")]
    DeviceSupport {
        families: Support,
    },
    Slots {
        slots: Vec<Slot>,
    },
    Profiles {
        profiles: Vec<String>,
    },
    Input(Input),
    Log(LogLine),
    Logbatch {
        lines: Vec<LogLine>,
    },
    #[serde(rename_all = "camelCase")]
    Link {
        index: u32,
        latency_ms: f32,
        drops_last_hour: u32,
    },
    /// A pair changed because of a button gesture on the controllers.
    #[serde(rename = "joyconGesture")]
    JoyconGesture {
        kind: GestureKind,
        indices: Vec<u32>,
    },
    /// A requested gyro calibration (v1.5); `slot` is the controller's index.
    #[serde(rename = "gyroCalibration")]
    GyroCalibration {
        slot: u32,
        state: GyroState,
        #[serde(default)]
        progress: f32,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GyroState {
    Calibrating,
    Done,
    Failed,
    #[serde(other)]
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GestureKind {
    Linked,
    Unlinked,
}

impl Event {
    pub fn parse(line: &str) -> Result<Event, serde_json::Error> {
        serde_json::from_str(line)
    }
}

/// A request body (the `id` is added by [`Request`]).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all_fields = "camelCase")]
pub enum Req {
    #[serde(rename = "hello")]
    Hello { proto: u32, client: String },
    #[serde(rename = "start")]
    #[allow(dead_code)] // no button any more; the core starts its service itself
    Start,
    #[serde(rename = "stop")]
    #[allow(dead_code)]
    Stop,
    #[serde(rename = "restart")]
    Restart,
    #[serde(rename = "subscribeInput")]
    SubscribeInput { index: u32 },
    #[serde(rename = "unsubscribeInput")]
    UnsubscribeInput { index: u32 },
    #[serde(rename = "setProfile")]
    SetProfile { index: u32, profile: String },
    #[serde(rename = "profile.list")]
    ProfileList,
    #[serde(rename = "profile.get")]
    ProfileGet { name: String },
    #[serde(rename = "profile.put")]
    ProfilePut { name: String, xml: String },
    #[serde(rename = "profile.create")]
    ProfileCreate { name: String },
    #[serde(rename = "profile.duplicate")]
    ProfileDuplicate { name: String, new_name: String },
    #[serde(rename = "profile.rename")]
    ProfileRename { name: String, new_name: String },
    #[serde(rename = "profile.delete")]
    ProfileDelete { name: String },
    #[serde(rename = "slot.set")]
    SlotSet {
        slot: u32,
        #[serde(rename = "type")]
        ty: OutputType,
        permanent: bool,
    },
    #[serde(rename = "settings.set")]
    SettingsSet { key: String, value: Value },
    #[serde(rename = "controller.disconnect")]
    ControllerDisconnect { index: u32 },
    #[serde(rename = "controller.identify")]
    ControllerIdentify { index: u32 },
    #[serde(rename = "gyro.calibrate")]
    GyroCalibrate { slot: u32 },
    #[serde(rename = "joycon.link")]
    JoyconLink {
        index: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        partner: Option<u32>,
    },
    #[serde(rename = "joycon.unlink")]
    JoyconUnlink { index: u32 },
    #[serde(rename = "joycon.setHold")]
    JoyconSetHold { index: u32, hold: Hold },
    #[serde(rename = "deviceSupport.get")]
    DeviceSupportGet,
    #[serde(rename = "deviceSupport.set")]
    DeviceSupportSet { family: String, enabled: bool },
    #[serde(rename = "lightbar.set")]
    LightbarSet { profile: String, color: String },
    #[serde(rename = "autoProfile.get")]
    AutoProfileGet,
    #[serde(rename = "autoProfile.set")]
    AutoProfileSet { rules: Vec<AutoRule> },
    #[serde(rename = "log.export")]
    LogExport { path: String },
    #[serde(rename = "ping")]
    Ping,
    /// Asks the core process to exit (quit and refresh).
    #[serde(rename = "shutdown")]
    Shutdown,
}

/// A request on the wire: `{"t":..., "id":N, ...}`.
pub struct Request<'a> {
    pub id: u32,
    pub req: &'a Req,
}

impl Request<'_> {
    pub fn to_line(&self) -> String {
        let mut fields = match serde_json::to_value(self.req) {
            Ok(Value::Object(m)) => m,
            _ => Map::new(),
        };
        let mut out = Map::new();
        if let Some(t) = fields.remove("t") {
            out.insert("t".into(), t);
        }
        out.insert("id".into(), self.id.into());
        out.extend(fields);
        // a map of plain values always serializes
        serde_json::to_string(&Value::Object(out)).unwrap_or_else(|_| "{}".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn req_json(id: u32, r: Req) -> Value {
        serde_json::from_str(&Request { id, req: &r }.to_line()).unwrap()
    }

    #[test]
    fn hello_matches_api_example() {
        let v = req_json(1, Req::Hello { proto: 1, client: "ds4zima-ui/0.1".into() });
        assert_eq!(v, json!({"t":"hello","id":1,"proto":1,"client":"ds4zima-ui/0.1"}));
    }

    #[test]
    fn requests_use_documented_names_and_fields() {
        assert_eq!(req_json(2, Req::Start), json!({"t":"start","id":2}));
        assert_eq!(
            req_json(3, Req::SubscribeInput { index: 0 }),
            json!({"t":"subscribeInput","id":3,"index":0})
        );
        assert_eq!(
            req_json(4, Req::SetProfile { index: 0, profile: "Xbox".into() }),
            json!({"t":"setProfile","id":4,"index":0,"profile":"Xbox"})
        );
        assert_eq!(
            req_json(5, Req::ProfileDuplicate { name: "A".into(), new_name: "B".into() }),
            json!({"t":"profile.duplicate","id":5,"name":"A","newName":"B"})
        );
        assert_eq!(
            req_json(6, Req::SlotSet { slot: 1, ty: OutputType::X360, permanent: true }),
            json!({"t":"slot.set","id":6,"slot":1,"type":"X360","permanent":true})
        );
        assert_eq!(
            req_json(7, Req::SettingsSet { key: "k".into(), value: json!(3) }),
            json!({"t":"settings.set","id":7,"key":"k","value":3})
        );
        assert_eq!(
            req_json(8, Req::LogExport { path: "x.log".into() }),
            json!({"t":"log.export","id":8,"path":"x.log"})
        );
        assert_eq!(req_json(9, Req::ControllerIdentify { index: 2 }), json!({"t":"controller.identify","id":9,"index":2}));
        assert_eq!(req_json(10, Req::Ping), json!({"t":"ping","id":10}));
    }

    #[test]
    fn request_line_has_no_newline() {
        assert!(!Request { id: 1, req: &Req::Ping }.to_line().contains('\n'));
    }

    #[test]
    fn parses_ok_with_extra_fields() {
        let e = Event::parse(r#"{"t":"ok","id":1,"proto":1,"core":"5.0.102-zima.1"}"#).unwrap();
        match e {
            Event::Ok { id, rest } => {
                assert_eq!(id, 1);
                assert_eq!(rest["core"], json!("5.0.102-zima.1"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_err_and_busy() {
        let e = Event::parse(r#"{"t":"err","id":4,"code":"unknown","msg":"nope"}"#).unwrap();
        assert_eq!(e, Event::Err { id: 4, code: "unknown".into(), msg: "nope".into(), candidates: vec![] });
        assert_eq!(Event::parse(r#"{"t":"busy"}"#).unwrap(), Event::Busy);
        assert_eq!(Event::parse(r#"{"t":"somethingnew","x":1}"#).unwrap(), Event::Unknown);
    }

    const CONTROLLER: &str = r##"{"index":0,"mac":"60:6B:AA:BB:CC:DD","name":"JoyCon (L)","kind":"JoyConL","conn":"BT","battery":80,"charging":false,"profile":"Default","outputSlot":1,"outputType":"X360","exclusive":true,"color":"#FF8800","pairedWith":1}"##;

    #[test]
    fn parses_controller() {
        let c: Controller = serde_json::from_str(CONTROLLER).unwrap();
        assert_eq!(c.kind, Kind::JoyConL);
        assert_eq!(c.conn, Conn::BT);
        assert_eq!(c.output_slot, Some(1));
        assert_eq!(c.output_type, OutputType::X360);
        assert_eq!(c.color.as_deref(), Some("#FF8800"));
        assert_eq!(c.paired_with, Some(1));
        // and back, with camelCase names
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["outputSlot"], json!(1));
        assert_eq!(v["pairedWith"], json!(1));
    }

    #[test]
    fn controller_nulls_and_unknown_kind() {
        let s = r#"{"index":2,"mac":"x","name":"n","kind":"Wiimote","conn":"BT","battery":5,"charging":true,"profile":"p","outputSlot":null,"outputType":"None","exclusive":false,"color":null,"pairedWith":null}"#;
        let c: Controller = serde_json::from_str(s).unwrap();
        assert_eq!(c.kind, Kind::Other);
        assert_eq!(c.output_slot, None);
        assert_eq!(c.output_type, OutputType::None);
        assert!(c.color.is_none() && c.paired_with.is_none());
    }

    #[test]
    fn parses_snapshot() {
        let line = format!(
            r#"{{"t":"snapshot","controllers":[{CONTROLLER}],"slots":[{{"slot":1,"type":"X360","permanent":false,"inputIndex":0}},{{"slot":2,"type":"Empty","permanent":true,"inputIndex":null}}],"profiles":["Default","Xbox"],"settings":{{"a":true,"b":3,"c":"x"}},"running":true}}"#
        );
        match Event::parse(&line).unwrap() {
            Event::Snapshot { controllers, slots, profiles, settings, running, blocked, support } => {
                assert!(blocked.is_empty() && support.is_empty(), "a v1.1 core sends neither");
                assert_eq!(controllers.len(), 1);
                assert_eq!(slots[1].ty, OutputType::Empty);
                assert_eq!(slots[0].input_index, Some(0));
                assert_eq!(profiles, vec!["Default", "Xbox"]);
                assert_eq!(settings["a"], json!(true));
                assert!(running);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_input() {
        let line = r#"{"t":"input","index":0,"lx":128,"ly":127,"rx":0,"ry":255,"l2":10,"r2":200,"buttons":5,"gyro":[0.1,0.2,0.3],"accel":[1,2,3]}"#;
        match Event::parse(line).unwrap() {
            Event::Input(i) => {
                assert_eq!((i.lx, i.ry, i.r2), (128, 255, 200));
                assert!(i.pressed(0) && !i.pressed(1) && i.pressed(2));
                assert_eq!(BUTTON_NAMES[0], "Cross");
                assert_eq!(i.gyro[2], 0.3);
                assert!(i.touch.is_empty(), "a v1.2 core sends none");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_input_touches() {
        let line = r#"{"t":"input","index":0,"lx":128,"ly":128,"rx":128,"ry":128,"l2":0,"r2":0,"buttons":0,"touch":[{"id":7,"x":0.25,"y":1}]}"#;
        match Event::parse(line).unwrap() {
            Event::Input(i) => assert_eq!(i.touch, vec![Touch { id: 7, x: 0.25, y: 1.0 }]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_log_batch_and_link() {
        let l = r#"{"t":"log","time":"2026-12-16T10:00:00Z","level":"warn","msg":"hi"}"#;
        assert!(matches!(Event::parse(l).unwrap(), Event::Log(LogLine { level: Level::Warn, .. })));
        let b = r#"{"t":"logbatch","lines":[{"time":"t","level":"info","msg":"a"},{"time":"t","level":"error","msg":"b"}]}"#;
        match Event::parse(b).unwrap() {
            Event::Logbatch { lines } => assert_eq!(lines[1].level, Level::Error),
            other => panic!("{other:?}"),
        }
        let k = r#"{"t":"link","index":0,"latencyMs":7.5,"dropsLastHour":3}"#;
        assert_eq!(Event::parse(k).unwrap(), Event::Link { index: 0, latency_ms: 7.5, drops_last_hour: 3 });
    }

    const JOYCON: &str = r##"{"index":4,"mac":"x","name":"Joy-Con (L)","kind":"JoyConL","conn":"BT","battery":70,"charging":false,"profile":"Default","outputSlot":4,"outputType":"X360","exclusive":true,"color":null,"pairedWith":null,"joyCon":{"side":"L","linked":false,"partner":null,"owner":false,"canLink":true,"hold":"Horizontal","generation":"JoyCon2"}}"##;

    #[test]
    fn parses_joycon_object_and_old_controllers_without_it() {
        let c: Controller = serde_json::from_str(JOYCON).unwrap();
        let j = c.joy_con.clone().unwrap();
        assert_eq!((j.side, j.linked, j.partner, j.can_link), (Side::L, false, None, true));
        assert_eq!((j.hold, j.generation), (Hold::Horizontal, Generation::JoyCon2));
        assert_eq!(serde_json::to_value(&c).unwrap()["joyCon"]["canLink"], json!(true));
        let old: Controller = serde_json::from_str(CONTROLLER).unwrap();
        assert!(old.joy_con.is_none());
        assert!(serde_json::to_value(&old).unwrap().get("joyCon").is_none());
    }

    #[test]
    fn joycon_requests_use_documented_names() {
        assert_eq!(
            req_json(1, Req::JoyconLink { index: 2, partner: Some(3) }),
            json!({"t":"joycon.link","id":1,"index":2,"partner":3})
        );
        assert_eq!(req_json(2, Req::JoyconLink { index: 2, partner: None }), json!({"t":"joycon.link","id":2,"index":2}));
        assert_eq!(req_json(3, Req::JoyconUnlink { index: 2 }), json!({"t":"joycon.unlink","id":3,"index":2}));
        assert_eq!(
            req_json(4, Req::JoyconSetHold { index: 2, hold: Hold::Horizontal }),
            json!({"t":"joycon.setHold","id":4,"index":2,"hold":"Horizontal"})
        );
    }

    #[test]
    fn parses_gesture_and_ambiguous_error() {
        let g = Event::parse(r#"{"t":"joyconGesture","kind":"unlinked","indices":[2,3]}"#).unwrap();
        assert_eq!(g, Event::JoyconGesture { kind: GestureKind::Unlinked, indices: vec![2, 3] });
        let g = Event::parse(r#"{"t":"joyconGesture","kind":"linked","indices":[4,5]}"#).unwrap();
        assert!(matches!(g, Event::JoyconGesture { kind: GestureKind::Linked, .. }));
        let e = Event::parse(r#"{"t":"err","id":9,"code":"ambiguous","msg":"two candidates","candidates":[3,5]}"#).unwrap();
        assert_eq!(e, Event::Err { id: 9, code: "ambiguous".into(), msg: "two candidates".into(), candidates: vec![3, 5] });
    }

    #[test]
    fn device_support_messages_match_api() {
        let line = r#"{"t":"controllers","controllers":[],"blockedDevices":[{"family":"DualSense","name":"DualSense","conn":"BT"}]}"#;
        match Event::parse(line).unwrap() {
            Event::Controllers { blocked, .. } => {
                assert_eq!(blocked, vec![Blocked { family: "DualSense".into(), name: "DualSense".into(), conn: Conn::BT }]);
            }
            other => panic!("{other:?}"),
        }
        let line = r#"{"t":"deviceSupport","families":{"DS4":true,"DualSense":false}}"#;
        match Event::parse(line).unwrap() {
            Event::DeviceSupport { families } => assert!(families["DS4"] && !families["DualSense"]),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            req_json(1, Req::DeviceSupportSet { family: "DualSense".into(), enabled: true }),
            json!({"t":"deviceSupport.set","id":1,"family":"DualSense","enabled":true})
        );
        assert_eq!(req_json(2, Req::DeviceSupportGet), json!({"t":"deviceSupport.get","id":2}));
    }

    #[test]
    fn gyro_calibration_messages_match_api() {
        assert_eq!(req_json(1, Req::GyroCalibrate { slot: 2 }), json!({"t":"gyro.calibrate","id":1,"slot":2}));
        let e = Event::parse(r#"{"t":"gyroCalibration","slot":2,"state":"calibrating","progress":0.4}"#).unwrap();
        assert_eq!(e, Event::GyroCalibration { slot: 2, state: GyroState::Calibrating, progress: 0.4 });
        let e = Event::parse(r#"{"t":"gyroCalibration","slot":0,"state":"failed","progress":0}"#).unwrap();
        assert!(matches!(e, Event::GyroCalibration { state: GyroState::Failed, .. }));
    }

    #[test]
    fn parses_small_events() {
        assert!(matches!(Event::parse(r#"{"t":"profiles","profiles":["a"]}"#).unwrap(), Event::Profiles { .. }));
        assert!(matches!(Event::parse(r#"{"t":"slots","slots":[]}"#).unwrap(), Event::Slots { .. }));
        assert!(matches!(Event::parse(r#"{"t":"controllers","controllers":[]}"#).unwrap(), Event::Controllers { .. }));
    }
}
