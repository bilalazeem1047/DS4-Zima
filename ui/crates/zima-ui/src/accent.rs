//! The accent colour: Windows' own accent unless the user picked another
//! in Settings (kept in `<data dir>/accent`).
use eframe::egui::{ecolor::Hsva, Color32};
use std::path::Path;

/// The old fixed blue, used if Windows has no accent to read.
pub const FALLBACK: Color32 = Color32::from_rgb(120, 170, 255);

/// Picks offered beside "match Windows".
pub const PRESETS: [Color32; 8] = [
    Color32::from_rgb(120, 170, 255),
    Color32::from_rgb(80, 200, 220),
    Color32::from_rgb(90, 205, 130),
    Color32::from_rgb(240, 200, 80),
    Color32::from_rgb(255, 150, 80),
    Color32::from_rgb(255, 110, 110),
    Color32::from_rgb(245, 120, 190),
    Color32::from_rgb(175, 140, 255),
];

/// Windows' accent, the light variant that reads well on a dark UI.
#[cfg(windows)]
pub fn windows() -> Option<Color32> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    // AccentPalette: 8 RGBA entries, light to dark; entry 1 is "Light 2"
    if let Ok(k) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent") {
        if let Ok(v) = k.get_raw_value("AccentPalette") {
            if v.bytes.len() >= 8 {
                return Some(Color32::from_rgb(v.bytes[4], v.bytes[5], v.bytes[6]));
            }
        }
    }
    let k = hkcu.open_subkey(r"Software\Microsoft\Windows\DWM").ok()?;
    let abgr: u32 = k.get_value("AccentColor").ok()?;
    Some(Color32::from_rgb(abgr as u8, (abgr >> 8) as u8, (abgr >> 16) as u8))
}

#[cfg(not(windows))]
pub fn windows() -> Option<Color32> {
    None
}

/// The saved pick, or None to follow Windows.
pub fn load(dir: &Path) -> Option<Color32> {
    let s = std::fs::read_to_string(dir.join("accent")).ok()?;
    let h = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    (h.len() == 6).then(|| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

pub fn save(dir: &Path, pick: Option<Color32>) {
    let s = match pick {
        Some(c) => format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()),
        None => "windows".into(),
    };
    let _ = std::fs::write(dir.join("accent"), s);
}

/// A colour on the custom hue strip (bright enough for the dark UI).
pub fn from_hue(h: f32) -> Color32 {
    Hsva::new(h.rem_euclid(1.0), 0.55, 1.0, 1.0).into()
}

pub fn hue(c: Color32) -> f32 {
    Hsva::from(c).h
}
