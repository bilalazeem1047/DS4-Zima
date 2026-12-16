//! Profile XML for the mock core, shaped like what `SerializeProfile`
//! (`ProfileDTO`) writes: the same element names, the same value spellings,
//! CRLF line ends, the two header comments, nested groups for the sub-objects.
//! Each mock profile starts from the same defaults and overrides a few.

enum Item {
    Leaf(&'static str, String),
    Group(&'static str, Vec<(&'static str, String)>),
    Raw(String),
}

fn leaf(n: &'static str, v: &str) -> Item {
    Item::Leaf(n, v.to_owned())
}

fn group(n: &'static str, v: &[(&'static str, &str)]) -> Item {
    Item::Group(n, v.iter().map(|(k, v)| (*k, (*v).to_owned())).collect())
}

fn defaults() -> Vec<Item> {
    let smoothing = [("UseSmoothing", "False"), ("SmoothingMethod", "one-euro"), ("SmoothingWeight", "0.5"), ("SmoothingMinCutoff", "1"), ("SmoothingBeta", "0.7")];
    let axial = [("DeadZoneX", "0.25"), ("DeadZoneY", "0.25"), ("MaxZoneX", "1"), ("MaxZoneY", "1"), ("AntiDeadZoneX", "0"), ("AntiDeadZoneY", "0"), ("MaxOutputX", "1"), ("MaxOutputY", "1")];
    let delta = [("Enabled", "False"), ("Multiplier", "4"), ("MaxTravel", "0.2"), ("MinTravel", "0.01"), ("EasingDuration", "0.2"), ("MinFactor", "1")];
    vec![
        leaf("touchToggle", "True"),
        leaf("idleDisconnectTimeout", "0"),
        leaf("outputDataToDS4", "True"),
        leaf("LightbarMode", "DS4Win"),
        leaf("Color", "0,0,255"),
        leaf("LeftStickDriftXAxis", "0"),
        leaf("LeftStickDriftYAxis", "0"),
        leaf("RightStickDriftXAxis", "0"),
        leaf("RightStickDriftYAxis", "0"),
        leaf("DebouncingMs", "0"),
        leaf("InverseRumbleMotors", "False"),
        leaf("RumbleBoost", "100"),
        leaf("RumbleAutostopTime", "0"),
        leaf("ledAsBatteryIndicator", "False"),
        leaf("FlashType", "0"),
        leaf("flashBatteryAt", "0"),
        leaf("touchSensitivity", "100"),
        leaf("LowColor", "0,0,0"),
        leaf("ChargingColor", "0,0,0"),
        leaf("FlashColor", "0,0,0"),
        leaf("touchpadJitterCompensation", "True"),
        leaf("lowerRCOn", "False"),
        leaf("tapSensitivity", "0"),
        leaf("doubleTap", "False"),
        leaf("scrollSensitivity", "0"),
        leaf("LeftTriggerMiddle", "0"),
        leaf("RightTriggerMiddle", "0"),
        leaf("TouchpadInvert", "0"),
        leaf("TouchpadClickPassthru", "False"),
        leaf("L2AntiDeadZone", "0"),
        leaf("R2AntiDeadZone", "0"),
        leaf("L2MaxZone", "100"),
        leaf("R2MaxZone", "100"),
        leaf("L2MaxOutput", "100"),
        leaf("R2MaxOutput", "100"),
        leaf("ButtonMouseSensitivity", "25"),
        leaf("Rainbow", "0"),
        leaf("MaxSatRainbow", "1"),
        leaf("LSDeadZone", "10"),
        leaf("RSDeadZone", "10"),
        leaf("LSAntiDeadZone", "20"),
        leaf("RSAntiDeadZone", "20"),
        leaf("LSMaxZone", "100"),
        leaf("RSMaxZone", "100"),
        leaf("LSVerticalScale", "100"),
        leaf("RSVerticalScale", "100"),
        leaf("LSMaxOutput", "100"),
        leaf("RSMaxOutput", "100"),
        leaf("LSMaxOutputForce", "False"),
        leaf("RSMaxOutputForce", "False"),
        leaf("LSDeadZoneType", "Radial"),
        leaf("RSDeadZoneType", "Radial"),
        group("LSAxialDeadOptions", &axial),
        group("RSAxialDeadOptions", &axial),
        leaf("LSRotation", "0"),
        leaf("RSRotation", "0"),
        leaf("LSFuzz", "0"),
        leaf("RSFuzz", "0"),
        leaf("LSOuterBindDead", "75"),
        leaf("RSOuterBindDead", "75"),
        leaf("LSOuterBindInvert", "False"),
        leaf("RSOuterBindInvert", "False"),
        group("LSDeltaAccelSettings", &delta),
        group("RSDeltaAccelSettings", &delta),
        leaf("SXDeadZone", "0.25"),
        leaf("SZDeadZone", "0.25"),
        leaf("SXMaxZone", "1"),
        leaf("SZMaxZone", "1"),
        leaf("SXAntiDeadZone", "0"),
        leaf("SZAntiDeadZone", "0"),
        leaf("Sensitivity", "1|1|1|1|1|1"),
        leaf("ChargingType", "0"),
        leaf("MouseAcceleration", "True"),
        leaf("ButtonMouseVerticalScale", "100"),
        leaf("LaunchProgram", ""),
        leaf("DinputOnly", "False"),
        leaf("StartTouchpadOff", "False"),
        leaf("TouchpadOutputMode", "Mouse"),
        leaf("SATriggers", "-1"),
        leaf("SATriggerCond", "and"),
        leaf("SASteeringWheelEmulationAxis", "None"),
        leaf("SASteeringWheelEmulationRange", "360"),
        leaf("SASteeringWheelFuzz", "0"),
        leaf("TouchDisInvTriggers", "-1"),
        leaf("GyroSensitivity", "100"),
        leaf("GyroSensVerticalScale", "100"),
        leaf("GyroInvert", "0"),
        leaf("GyroTriggerTurns", "True"),
        group("GyroControlsSettings", &[("Triggers", "-1"), ("TriggerCond", "and"), ("TriggerTurns", "True"), ("Toggle", "False")]),
        group("GyroMouseSmoothingSettings", &smoothing),
        leaf("GyroMouseHAxis", "0"),
        leaf("GyroMouseDeadZone", "10"),
        leaf("GyroMouseMinThreshold", "1"),
        leaf("GyroMouseToggle", "False"),
        leaf("GyroMouseJitterCompensation", "True"),
        leaf("GyroOutputMode", "Controls"),
        leaf("GyroMouseStickTriggers", "-1"),
        leaf("GyroMouseStickTriggerCond", "and"),
        leaf("GyroMouseStickTriggerTurns", "True"),
        leaf("GyroMouseStickHAxis", "0"),
        leaf("GyroMouseStickDeadZone", "30"),
        leaf("GyroMouseStickMaxZone", "830"),
        leaf("GyroMouseStickInvert", "0"),
        leaf("GyroMouseStickToggle", "False"),
        group("GyroMouseStickSmoothingSettings", &smoothing),
        group("GyroSwipeSettings", &[("DeadZoneX", "80"), ("DeadZoneY", "80"), ("Triggers", "-1"), ("TriggerCond", "and"), ("TriggerTurns", "True"), ("XAxis", "Yaw"), ("DelayTime", "0")]),
        leaf("AutomaticBTPollRate", "True"),
        leaf("BTPollRate", "4"),
        leaf("LSOutputCurveMode", "linear"),
        leaf("RSOutputCurveMode", "linear"),
        leaf("LSSquareStick", "False"),
        leaf("RSSquareStick", "False"),
        leaf("LSOutputMode", "Controls"),
        leaf("RSOutputMode", "Controls"),
        leaf("L2OutputCurveMode", "linear"),
        leaf("L2TwoStageMode", "Disabled"),
        leaf("R2TwoStageMode", "Disabled"),
        leaf("R2OutputCurveMode", "linear"),
        leaf("SXOutputCurveMode", "linear"),
        leaf("SZOutputCurveMode", "linear"),
        leaf("TrackballMode", "False"),
        leaf("TrackballFriction", "10"),
        leaf("TouchRelMouseRotation", "0"),
        leaf("TouchRelMouseMinThreshold", "1"),
        leaf("TouchpadButtonMode", "Click"),
        leaf("OutputContDevice", "ViiperX360"),
        leaf("DS4OutputTriggerMode", "Default"),
        leaf("ProfileActions", "Disconnect Controller"),
        Item::Raw("<ProfileActionNames>\n    <Action>Disconnect Controller</Action>\n  </ProfileActionNames>".into()),
    ]
}

fn set(items: &mut [Item], name: &str, value: &str) {
    for it in items.iter_mut() {
        if let Item::Leaf(n, v) = it {
            if *n == name {
                *v = value.to_owned();
                return;
            }
        }
    }
    panic!("mock profile overrides unknown element {name}");
}

fn set_in(items: &mut [Item], group: &str, name: &str, value: &str) {
    for it in items.iter_mut() {
        if let Item::Group(g, kids) = it {
            if *g == group {
                for (k, v) in kids.iter_mut() {
                    if *k == name {
                        *v = value.to_owned();
                        return;
                    }
                }
            }
        }
    }
    panic!("mock profile overrides unknown element {group}/{name}");
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn render(items: &[Item], control: &[(&str, Vec<(&str, String, Option<i32>)>)], shift: &[(&str, Vec<(&str, String, Option<i32>)>)]) -> String {
    let mut o = String::new();
    o.push_str("<!-- DS4Windows Configuration Data. 12/16/2026 10:11:12 AM -->\r\n<!-- Made with DS4Windows version 5.0.102 -->\r\n\r\n");
    o.push_str("<DS4Windows app_version=\"5.0.102\" config_version=\"5\">\r\n");
    for it in items {
        match it {
            Item::Leaf(n, v) if v.is_empty() => o.push_str(&format!("  <{n} />\r\n")),
            Item::Leaf(n, v) => o.push_str(&format!("  <{n}>{}</{n}>\r\n", esc(v))),
            Item::Group(n, kids) => {
                o.push_str(&format!("  <{n}>\r\n"));
                for (k, v) in kids {
                    o.push_str(&format!("    <{k}>{}</{k}>\r\n", esc(v)));
                }
                o.push_str(&format!("  </{n}>\r\n"));
            }
            Item::Raw(r) => {
                o.push_str("  ");
                o.push_str(&r.replace('\n', "\r\n"));
                o.push_str("\r\n");
            }
        }
    }
    for (tag, sections) in [("Control", control), ("ShiftControl", shift)] {
        if sections.is_empty() {
            o.push_str(&format!("  <{tag} />\r\n"));
            continue;
        }
        o.push_str(&format!("  <{tag}>\r\n"));
        for (kind, entries) in sections {
            o.push_str(&format!("    <{kind}>\r\n"));
            for (c, v, trig) in entries {
                match trig {
                    Some(t) => o.push_str(&format!("      <{c} Trigger=\"{t}\">{}</{c}>\r\n", esc(v))),
                    None => o.push_str(&format!("      <{c}>{}</{c}>\r\n", esc(v))),
                }
            }
            o.push_str(&format!("    </{kind}>\r\n"));
        }
        o.push_str(&format!("  </{tag}>\r\n"));
    }
    o.push_str("</DS4Windows>\r\n");
    o
}

/// A profile with nothing changed from the defaults.
#[cfg(test)]
pub fn default_xml() -> String {
    render(&defaults(), &[], &[])
}

/// The mock profiles. Unknown names get the defaults.
pub fn xml_for(name: &str) -> String {
    let mut d = defaults();
    let mut control: Vec<(&str, Vec<(&str, String, Option<i32>)>)> = vec![];
    let mut shift: Vec<(&str, Vec<(&str, String, Option<i32>)>)> = vec![];
    match name {
        "Xbox" => {
            set(&mut d, "RumbleBoost", "120");
            set(&mut d, "LSDeadZone", "8");
            set(&mut d, "RSDeadZone", "12");
            set(&mut d, "L2OutputCurveMode", "quadratic");
            control.push(("Button", vec![("Share", "Guide".into(), None), ("TouchLeft", "Left Mouse Button".into(), None), ("TouchRight", "Right Mouse Button".into(), None)]));
        }
        "Platformer" => {
            set(&mut d, "OutputContDevice", "ViiperDS4");
            set(&mut d, "LSOutputCurveMode", "enhanced-precision");
            set(&mut d, "LSDeadZone", "14");
            set(&mut d, "Color", "255,140,0");
            set(&mut d, "ledAsBatteryIndicator", "True");
            set(&mut d, "LowColor", "255,0,0");
            set(&mut d, "flashBatteryAt", "20");
            set(&mut d, "TouchpadOutputMode", "Controls");
            set(&mut d, "GyroOutputMode", "Mouse");
            set(&mut d, "GyroSensitivity", "180");
            set(&mut d, "GyroInvert", "1");
            set(&mut d, "SATriggers", "5,7");
            set(&mut d, "SATriggerCond", "or");
            set_in(&mut d, "GyroMouseSmoothingSettings", "UseSmoothing", "True");
            set(&mut d, "idleDisconnectTimeout", "900");
            set(&mut d, "LaunchProgram", "C:\\Games\\Platformer\\game.exe");
            control.push(("Button", vec![("Triangle", "Y Button".into(), None), ("Mute", "Unbound".into(), None), ("LSOuter", "Left Stick".into(), None)]));
            control.push(("Key", vec![("Square", "32".into(), None), ("Share", "27".into(), None)]));
            control.push(("KeyType", vec![("Square", "Toggle".into(), None), ("Mute", "Unbound".into(), None)]));
            shift.push(("Button", vec![("Cross", "B Button".into(), Some(12)), ("Circle", "A Button".into(), Some(12))]));
            shift.push(("Key", vec![("DpadUp", "38".into(), Some(12))]));
        }
        "Racing" => {
            set(&mut d, "OutputContDevice", "ViiperDualSense");
            set(&mut d, "R2OutputCurveMode", "custom");
            let at = d.iter().position(|i| matches!(i, Item::Leaf("R2OutputCurveMode", _))).expect("element exists");
            d.insert(at + 1, leaf("R2OutputCurveCustom", "0.25, 0.10, 0.80, 0.70"));
            set(&mut d, "R2TwoStageMode", "HairTrigger");
            set(&mut d, "RightTriggerMiddle", "12");
            set(&mut d, "RumbleBoost", "150");
            set(&mut d, "RumbleAutostopTime", "30");
            set(&mut d, "LSOutputCurveMode", "cubic");
            set(&mut d, "LSRotation", "-4");
            set(&mut d, "Sensitivity", "1.2|1|1|1.5|1|1");
            set(&mut d, "GyroOutputMode", "MouseJoystick");
            set(&mut d, "GyroMouseStickTriggers", "-1");
            set(&mut d, "Rainbow", "10");
            control.push(("Button", vec![("L1", "Left Trigger".into(), None), ("R1", "Right Trigger".into(), None), ("Options", "Start".into(), None)]));
            control.push(("Macro", vec![("Triangle", "65/66/67".into(), None)]));
            control.push(("KeyType", vec![("Triangle", "Macro".into(), None)]));
        }
        _ => {}
    }
    render(&d, &control, &shift)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_xml::*;

    #[test]
    fn every_mock_profile_parses_and_round_trips_exactly() {
        for n in ["Default", "Xbox", "Platformer", "Racing", "Other"] {
            let xml = xml_for(n);
            let doc = ProfileDoc::parse(&xml).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert_eq!(doc.to_xml(), xml, "{n} survives a round trip byte for byte");
        }
    }

    #[test]
    fn profiles_differ_in_the_ways_the_editor_shows() {
        let x = ProfileDoc::parse(&xml_for("Xbox")).unwrap();
        let p = ProfileDoc::parse(&xml_for("Platformer")).unwrap();
        let r = ProfileDoc::parse(&xml_for("Racing")).unwrap();
        assert_eq!(x.output_kind(), Some(OutputKind::X360));
        assert_eq!(p.output_kind(), Some(OutputKind::DS4));
        assert_eq!(r.output_kind(), Some(OutputKind::DualSense));
        assert_eq!(StickCfg::read(&p, Side::Left).curve, Curve::Enhanced);
        assert_eq!(StickCfg::read(&r, Side::Left).curve, Curve::Cubic);
        assert_eq!(TriggerCfg::read(&r, TrigSide::R2).curve, Curve::Custom);
        assert_eq!(TriggerCfg::read(&r, TrigSide::R2).two_stage, TwoStage::HairTrigger);
        assert_eq!(GyroCfg::read(&p).mode, GyroMode::Mouse);
        assert_eq!(GyroCfg::read(&p).triggers, vec![5, 7]);
        assert_eq!(GyroCfg::read(&r).mode, GyroMode::MouseJoystick);
        assert_eq!(TouchCfg::read(&p).mode, TouchMode::Controls);
        assert_eq!(LightCfg::read(&p).color, [255, 140, 0]);
        assert_eq!(RumbleCfg::read(&r).boost, 150);
        assert_eq!(x.binding(Layer::Normal, "Share"), Binding::Button("Guide".into()));
        assert_eq!(p.binding(Layer::Normal, "Square"), Binding::Key { vk: 32, scan_code: false, toggle: true });
        assert_eq!(p.binding(Layer::Normal, "Mute"), Binding::Unbound);
        assert_eq!(p.binding(Layer::Shift, "Cross"), Binding::Button("B Button".into()));
        assert_eq!(p.shift_trigger("Cross"), Some(12));
        assert_eq!(r.binding(Layer::Normal, "Triangle"), Binding::Macro("65/66/67".into()));
        assert_eq!(r.sens(3), 1.5);
    }

    #[test]
    fn default_profile_is_all_defaults() {
        let d = ProfileDoc::parse(&default_xml()).unwrap();
        assert_eq!(StickCfg::read(&d, Side::Left).dead_zone, 10);
        assert_eq!(GyroCfg::read(&d).mode, GyroMode::Controls);
        assert!(d.bound_controls(Layer::Normal).is_empty());
    }
}
