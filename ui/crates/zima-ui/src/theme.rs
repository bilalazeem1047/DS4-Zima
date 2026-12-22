//! The app's shared look: surfaces, reds, corner radii, text sizes and
//! the dimming behind a modal card. Use these, not new numbers.

use eframe::egui::Color32;

/// The window's own colour (sidebar, title bar, around the content).
pub const CHROME: Color32 = Color32::from_rgb(26, 26, 30);
/// Cards, sheets and flyouts.
pub const CARD: Color32 = Color32::from_rgb(30, 30, 35);
/// Rows and fields on the chrome (search box, list rows).
pub const ROW: Color32 = Color32::from_rgb(32, 32, 38);
/// Menus, toasts and drop-downs above a card.
pub const MENU: Color32 = Color32::from_rgb(38, 38, 44);
/// Round buttons and pills floating over photos; lists inside a menu.
pub const RAISED: Color32 = Color32::from_rgb(40, 40, 46);
/// The same, under the pointer or a finger.
pub const RAISED_HOT: Color32 = Color32::from_rgb(62, 62, 70);
/// A switch or button that is off.
pub const OFF: Color32 = Color32::from_rgb(52, 52, 58);

/// The thin edge around a card (white, this much alpha).
pub const EDGE_ALPHA: f32 = 20.0;
/// A plain button's fill (white, this much alpha; more when hot).
pub const BUTTON_ALPHA: u8 = 14;
pub const BUTTON_HOT_ALPHA: u8 = 26;

/// A button that deletes or can't be undone; brighter when hot.
pub const DANGER: Color32 = Color32::from_rgb(186, 44, 36);
pub const DANGER_HOT: Color32 = Color32::from_rgb(210, 56, 46);
/// Red text and icons (delete, remove).
pub const DANGER_TEXT: Color32 = Color32::from_rgb(255, 92, 82);
/// A warning (can't be undone, drive missing).
pub const WARN: Color32 = Color32::from_rgb(252, 200, 64);

/// Corner radii: buttons and small controls, menus and rows, cards and
/// sheets. Pills use half their height.
pub const R_CONTROL: f32 = 8.0;
pub const R_MENU: f32 = 10.0;
pub const R_CARD: f32 = 14.0;

/// Text sizes, smallest to largest.
pub const TEXT_CAPTION: f32 = 11.0;
pub const TEXT_NOTE: f32 = 12.0;
pub const TEXT_BODY: f32 = 13.0;
pub const TEXT_LABEL: f32 = 14.0;
pub const TEXT_SUBTITLE: f32 = 15.0;
pub const TEXT_TITLE: f32 = 17.0;
// (page titles such as People use 32, set in tv-people)

/// Grey levels for text: body, secondary, faint.
pub const GREY_BODY: u8 = 220;
pub const GREY_SECOND: u8 = 175;
pub const GREY_FAINT: u8 = 130;

/// Joy-Con shells that report no colour of their own.
pub const NEON_BLUE: Color32 = Color32::from_rgb(10, 185, 230);
pub const NEON_RED: Color32 = Color32::from_rgb(255, 60, 40);

/// How dark the dimming behind a modal card gets (black, this much alpha).
pub const SCRIM_ALPHA: f32 = 150.0;
