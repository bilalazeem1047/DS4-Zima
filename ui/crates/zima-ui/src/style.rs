//! Applies the theme to an egui context and offers the small widgets the
//! pages are built from.
use crate::theme::*;
use eframe::egui::{
    self, epaint::Shadow, vec2, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Frame, Id, Margin,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2,
};
use std::{fmt::Debug, hash::Hash};

/// A radius from the theme as egui's integer corner radius.
pub fn radius(r: f32) -> CornerRadius {
    CornerRadius::same(r.round() as u8)
}

/// White at the given alpha (the theme's overlay colour for edges and buttons).
pub fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

pub fn edge() -> Stroke {
    Stroke::new(1.0, white(EDGE_ALPHA as u8))
}

pub fn grey(level: u8) -> Color32 {
    Color32::from_gray(level)
}

pub fn text_body() -> Color32 {
    grey(GREY_BODY)
}
pub fn text_second() -> Color32 {
    grey(GREY_SECOND)
}
pub fn text_faint() -> Color32 {
    grey(GREY_FAINT)
}

/// The accent the style was last applied with.
pub fn accent_of(ui: &Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}

pub fn scrim_color() -> Color32 {
    Color32::from_black_alpha(SCRIM_ALPHA as u8)
}

/// Sets dark visuals, spacing and text styles from the theme.
pub fn apply(ctx: &Context, accent: Color32) {
    let mut style = (*ctx.global_style()).clone();
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = CHROME;
    v.window_fill = CARD;
    v.window_stroke = edge();
    v.window_corner_radius = radius(R_CARD);
    v.menu_corner_radius = radius(R_MENU);
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(90) };
    v.popup_shadow = v.window_shadow;
    v.extreme_bg_color = RAISED;
    v.faint_bg_color = ROW;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER_TEXT;
    v.hyperlink_color = accent;
    v.selection.bg_fill = accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, accent);
    v.slider_trailing_fill = true;
    for (w, fill, fg) in [
        (&mut v.widgets.noninteractive, CARD, GREY_BODY),
        (&mut v.widgets.inactive, RAISED, GREY_BODY),
        (&mut v.widgets.hovered, RAISED_HOT, 255),
        (&mut v.widgets.active, RAISED_HOT, 255),
        (&mut v.widgets.open, RAISED_HOT, 255),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.0, grey(fg));
        w.corner_radius = radius(R_CONTROL);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::NONE;

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 4.0);
    style.spacing.interact_size = vec2(40.0, 32.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.floating_width = 4.0;
    style.spacing.scroll.floating_allocated_width = 6.0;
    style.spacing.combo_height = 320.0;

    let prop = |s: f32| FontId::new(s, FontFamily::Proportional);
    style.text_styles = [
        (TextStyle::Small, prop(TEXT_CAPTION)),
        (TextStyle::Body, prop(TEXT_BODY)),
        (TextStyle::Button, prop(TEXT_BODY)),
        (TextStyle::Heading, prop(TEXT_TITLE)),
        (TextStyle::Monospace, FontId::new(TEXT_NOTE, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_global_style(style);
}

/// A page title (32 px, like ZimaView's People page).
pub fn page_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(32.0).color(grey(255)));
}

pub fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(TEXT_SUBTITLE).color(text_second()));
    ui.add_space(4.0);
}

pub fn caption(text: &str) -> RichText {
    RichText::new(text).size(TEXT_NOTE).color(text_faint())
}

pub fn secondary(text: &str) -> RichText {
    RichText::new(text).size(TEXT_BODY).color(text_second())
}

/// A card: CARD fill, R_CARD corners, a 1 px white edge.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(CARD)
        .corner_radius(radius(R_CARD))
        .stroke(edge())
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
}

fn pill(ui: &mut Ui, text: &str, fill: Color32, hot: Color32, fg: Color32) -> Response {
    let font = FontId::new(TEXT_BODY, FontFamily::Proportional);
    let enabled = ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let size = vec2(galley.size().x + 24.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.is_pointer_button_down_on() || resp.hovered() { hot } else { fill };
    ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
    let fg = if enabled { fg } else { text_faint() };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A plain pill button (white at BUTTON_ALPHA, more when hot).
pub fn pill_button(ui: &mut Ui, text: &str) -> Response {
    pill(ui, text, white(BUTTON_ALPHA), white(BUTTON_HOT_ALPHA), text_body())
}

/// A pill button filled with the accent colour (the one main action).
pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
    let a = accent_of(ui);
    pill(ui, text, a.gamma_multiply(0.85), a, CHROME)
}

/// A button that deletes or can't be undone.
pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    pill(ui, text, DANGER, DANGER_HOT, grey(255))
}

/// A toggle: accent when on, OFF when off, animated.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let accent = accent_of(ui);
    let mut track = OFF.lerp_to_gamma(accent, t);
    if resp.hovered() {
        track = track.gamma_multiply(1.15);
    }
    ui.painter().rect_filled(rect, rect.height() / 2.0, track);
    let r = rect.height() / 2.0 - 4.0;
    let x = egui::lerp((rect.left() + 4.0 + r)..=(rect.right() - 4.0 - r), t);
    let knob = if *on { CHROME } else { grey(GREY_BODY) };
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), r, knob);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A switch with a label on its right.
pub fn labeled_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        let r = switch(ui, on);
        ui.label(RichText::new(label).color(text_body()));
        r
    })
    .inner
}

/// A square in the sidebar: the icon alone (its name is the hover text), with
/// an accent bar when selected.
pub fn sidebar_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let fill = match (selected, resp.hovered()) {
        (true, true) => RAISED_HOT,
        (true, false) => RAISED,
        (false, true) => RAISED,
        (false, false) => Color32::TRANSPARENT,
    };
    let p = ui.painter();
    p.rect_filled(rect, radius(R_CONTROL), fill);
    let accent = accent_of(ui);
    if selected {
        let bar = Rect::from_center_size(egui::pos2(rect.left() + 2.0, rect.center().y), vec2(4.0, 16.0));
        p.rect_filled(bar, 2.0, accent);
    }
    let ic = if selected { accent } else { text_second() };
    paint_icon(p, rect.center(), icon, ic);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    resp.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A round button that is only an icon; `label` is its hover text.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    ui.painter().circle_filled(rect.center(), 16.0, white(if hot { BUTTON_HOT_ALPHA } else { BUTTON_ALPHA }));
    paint_icon(ui.painter(), rect.center(), icon, if hot { grey(255) } else { text_body() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small ring that fills clockwise from the top as `done` goes 0..1.
pub fn progress_ring(ui: &mut Ui, done: f32, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 24.0), Sense::hover());
    let top = -std::f32::consts::FRAC_PI_2;
    ui.painter().circle_stroke(rect.center(), 8.0, Stroke::new(2.0, white(BUTTON_HOT_ALPHA)));
    if done > 0.0 {
        let end = top + std::f32::consts::TAU * done.min(1.0);
        ui.painter().add(egui::Shape::line(arc(rect.center(), 8.0, top, end), Stroke::new(2.0, accent_of(ui))));
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label));
    resp.on_hover_text(label)
}

/// An icon that only tells something; `label` is its hover text.
pub fn icon_mark(ui: &mut Ui, icon: Icon, label: &str, colour: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 24.0), Sense::hover());
    paint_icon(ui.painter(), rect.center(), icon, colour);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label));
    resp.on_hover_text(label)
}

/// A small battery: outline, fill by level, accent when charging.
pub fn battery(ui: &mut Ui, percent: u8, charging: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 16.0), Sense::hover());
    let p = ui.painter();
    let body = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(24.0, 12.0));
    p.rect_stroke(body, 3.0, Stroke::new(1.0, text_faint()), StrokeKind::Inside);
    p.rect_filled(Rect::from_center_size(egui::pos2(rect.right() - 1.0, rect.center().y), vec2(2.0, 6.0)), 1.0, text_faint());
    let colour = if charging {
        accent_of(ui)
    } else if percent <= 10 {
        DANGER_TEXT
    } else if percent <= 20 {
        WARN
    } else {
        text_body()
    };
    let w = (body.width() - 4.0) * (percent.min(100) as f32 / 100.0);
    if w > 0.5 {
        let fill = Rect::from_min_size(body.min + vec2(2.0, 2.0), vec2(w, body.height() - 4.0));
        p.rect_filled(fill, 1.5, colour);
    }
    resp
}

/// The page cross-fade: returns the opacity (0..1) to give `ui.set_opacity`.
/// Restarts from 0 whenever `page` changes.
pub fn page_fade(ctx: &Context, page: impl Hash + Debug) -> f32 {
    let key = Id::unique("zima-page-fade");
    let h = Id::unique(&page);
    let last: Option<Id> = ctx.data_mut(|d| d.get_temp(key));
    let anim = key.with("v");
    if last != Some(h) {
        ctx.data_mut(|d| d.insert_temp(key, h));
        ctx.animate_value_with_time(anim, 0.0, 0.0);
    }
    ctx.animate_value_with_time(anim, 1.0, 0.16)
}

/// A single-line text field on a RAISED surface; the edge turns accent on focus.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let accent = accent_of(ui);
    let inner = Frame::new()
        .fill(RAISED)
        .corner_radius(radius(R_CONTROL))
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(text)
                    .align(Align2::LEFT_CENTER)
                    .hint_text(RichText::new(hint).color(text_faint()))
                    .frame(Frame::NONE)
                    .desired_width(width - 24.0)
                    .margin(Margin::ZERO),
            )
        });
    let r = inner.inner;
    if r.has_focus() {
        ui.painter().rect_stroke(inner.response.rect, radius(R_CONTROL), Stroke::new(1.0, accent), StrokeKind::Inside);
    }
    r
}

/// A drop-down: a RAISED button showing `selected`, a MENU popup of options.
/// Returns the index the user picked this frame.
pub fn dropdown(ui: &mut Ui, id: impl Hash + Debug, selected: &str, options: &[String], width: f32) -> Option<usize> {
    let id = ui.make_persistent_id(id);
    let font = FontId::proportional(TEXT_BODY);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), id.with("pop"));
    let fill = if resp.hovered() || open { RAISED_HOT } else { RAISED };
    let p = ui.painter();
    p.rect_filled(rect, radius(R_CONTROL), fill);
    let mid = rect.center().y;
    let clip = Rect::from_min_max(rect.min, egui::pos2(rect.right() - 28.0, rect.max.y));
    p.with_clip_rect(clip).text(egui::pos2(rect.left() + 12.0, mid), Align2::LEFT_CENTER, selected, font, text_body());
    let c = egui::pos2(rect.right() - 16.0, mid);
    p.add(egui::Shape::line(vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], Stroke::new(1.5, text_second())));
    let mut picked = None;
    let frame = Frame::new()
        .fill(MENU)
        .corner_radius(radius(R_MENU))
        .stroke(edge())
        .inner_margin(Margin::same(4))
        .shadow(ui.visuals().popup_shadow);
    egui::Popup::menu(&resp)
        .id(id.with("pop"))
        .width(width)
        .frame(frame)
        .show(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for (i, o) in options.iter().enumerate() {
                    let (r, rr) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                    if rr.hovered() {
                        ui.painter().rect_filled(r, radius(R_CONTROL), RAISED_HOT);
                    } else if o == selected {
                        ui.painter().rect_filled(r, radius(R_CONTROL), RAISED);
                    }
                    let c = if o == selected { accent_of(ui) } else { text_body() };
                    ui.painter().text(egui::pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, o, FontId::proportional(TEXT_BODY), c);
                    if rr.clicked() {
                        picked = Some(i);
                    }
                }
            });
        });
    picked
}

/// A dimmed backdrop behind a modal card; returns true if the scrim was clicked.
pub fn scrim(ctx: &Context, id: &str) -> bool {
    let area = egui::Area::new(Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.painter().rect_filled(screen, 0.0, scrim_color());
            ui.allocate_rect(screen, Sense::click())
        });
    area.inner.clicked()
}

/// Space helper so pages can speak in multiples of 4.
pub fn gap(ui: &mut Ui, px: f32) {
    ui.add_space(px);
}

pub fn v2(x: f32, y: f32) -> Vec2 {
    vec2(x, y)
}

/// A pill whose label has its own colour (e.g. DANGER_TEXT for "Delete").
pub fn pill_button_tinted(ui: &mut Ui, text: &str, tint: Color32) -> Response {
    pill(ui, text, white(BUTTON_ALPHA), white(BUTTON_HOT_ALPHA), tint)
}

/// A pill that shows a choice: lifted (RAISED_HOT) when selected.
pub fn pill_choice(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (fill, fg) = if selected { (RAISED_HOT, grey(255)) } else { (white(BUTTON_ALPHA), text_body()) };
    pill(ui, text, fill, if selected { RAISED_HOT } else { white(BUTTON_HOT_ALPHA) }, fg)
}

/// A pill with a small drawn icon before its label. `primary` fills it with the accent.
pub fn pill_icon(ui: &mut Ui, text: &str, primary: bool, icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32)) -> Response {
    let a = accent_of(ui);
    let (fill, hot, fg) = if primary {
        (a.gamma_multiply(0.85), a, CHROME)
    } else {
        (white(BUTTON_ALPHA), white(BUTTON_HOT_ALPHA), text_body())
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::new(TEXT_BODY, FontFamily::Proportional), fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0 + 24.0, 32.0), Sense::click());
    let fill = if resp.is_pointer_button_down_on() || resp.hovered() { hot } else { fill };
    ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
    icon(ui.painter(), egui::pos2(rect.left() + 22.0, rect.center().y), fg);
    ui.painter().galley(egui::pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row of exclusive choices drawn as pills, each with an optional small glyph
/// (called with the painter, its centre, the colour and the choice number).
/// Returns the choice that was clicked, if any.
pub fn segmented(ui: &mut Ui, labels: &[&str], selected: usize, glyph: Option<&dyn Fn(&egui::Painter, egui::Pos2, Color32, usize)>) -> Option<usize> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, label) in labels.iter().enumerate() {
            let on = i == selected;
            let (fill, hot, fg) = if on { (RAISED_HOT, RAISED_HOT, grey(255)) } else { (white(BUTTON_ALPHA), white(BUTTON_HOT_ALPHA), text_body()) };
            let galley = ui.painter().layout_no_wrap((*label).to_owned(), FontId::new(TEXT_BODY, FontFamily::Proportional), fg);
            let lead = if glyph.is_some() { 20.0 } else { 0.0 };
            let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0 + lead, 32.0), Sense::click());
            let fill = if resp.is_pointer_button_down_on() || resp.hovered() { hot } else { fill };
            ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
            if let Some(g) = glyph {
                g(ui.painter(), egui::pos2(rect.left() + 18.0, rect.center().y), fg, i);
            }
            ui.painter().galley(egui::pos2(rect.left() + 12.0 + lead, rect.center().y - galley.size().y / 2.0), galley, fg);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                picked = Some(i);
            }
        }
    });
    picked
}

/// A round colour swatch; a ring marks the selected one.
pub fn swatch(ui: &mut Ui, colour: Color32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let r = if resp.hovered() { 12.0 } else { 11.0 };
    if selected {
        ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0, grey(GREY_BODY)));
    }
    ui.painter().circle_filled(rect.center(), r, colour);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A modal card centred over a scrim. Returns true if the scrim was clicked
/// or Escape pressed (the caller closes the modal).
pub fn modal(ctx: &Context, id: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let mut dismissed = scrim(ctx, &format!("{id}-scrim"));
    egui::Area::new(Id::unique((id, "card")))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(CARD)
                .corner_radius(radius(R_CARD))
                .stroke(edge())
                .shadow(ui.visuals().window_shadow)
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.set_width(width);
                    add(ui);
                });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        dismissed = true;
    }
    dismissed
}

/// A passing message at the bottom right, on MENU.
pub fn toast(ctx: &Context, id: &str, text: &str, is_error: bool) {
    egui::Area::new(Id::unique((id, "toast")))
        .order(egui::Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(MENU)
                .corner_radius(radius(R_MENU))
                .stroke(edge())
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let c = if is_error { DANGER_TEXT } else { text_body() };
                    ui.label(RichText::new(text).size(TEXT_BODY).color(c));
                });
        });
}

/// A toast with one action (such as Undo). Returns true when the action is clicked.
pub fn toast_action(ctx: &Context, id: &str, text: &str, action: &str) -> bool {
    let mut clicked = false;
    egui::Area::new(Id::unique((id, "toast-action")))
        .order(egui::Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(MENU)
                .corner_radius(radius(R_MENU))
                .stroke(edge())
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::symmetric(16, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.label(RichText::new(text).size(TEXT_BODY).color(text_body()));
                        let a = accent_of(ui);
                        let font = FontId::new(TEXT_BODY, egui::FontFamily::Proportional);
                        let galley = ui.painter().layout_no_wrap(action.to_owned(), font, a);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 28.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, rect.height() / 2.0, white(BUTTON_HOT_ALPHA));
                        }
                        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, a);
                        clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                    });
                });
        });
    clicked
}

/// Sidebar icons, drawn with lines so no icon font is needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Controller,
    Profile,
    Plug,
    Auto,
    Sliders,
    Bluetooth,
    Usb,
    Vibrate,
    Power,
    Bolt,
    Target,
}

fn arc(c: egui::Pos2, r: f32, from: f32, to: f32) -> Vec<egui::Pos2> {
    (0..=16)
        .map(|i| {
            let a = from + (to - from) * i as f32 / 16.0;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

pub fn paint_icon(p: &egui::Painter, c: egui::Pos2, icon: Icon, colour: Color32) {
    let s = Stroke::new(1.5, colour);
    let line = |a: Vec2, b: Vec2| p.line_segment([c + a, c + b], s);
    match icon {
        Icon::Controller => {
            p.rect_stroke(Rect::from_center_size(c, vec2(18.0, 11.0)), 5.0, s, StrokeKind::Middle);
            line(vec2(-5.0, -1.5), vec2(-5.0, 1.5));
            line(vec2(-6.5, 0.0), vec2(-3.5, 0.0));
            p.circle_filled(c + vec2(4.0, -1.5), 1.2, colour);
            p.circle_filled(c + vec2(6.0, 1.5), 1.2, colour);
        }
        Icon::Profile => {
            p.circle_stroke(c + vec2(0.0, -3.5), 3.5, s);
            p.add(egui::Shape::line(arc(c + vec2(0.0, 8.0), 7.0, std::f32::consts::PI, std::f32::consts::TAU), s));
        }
        Icon::Plug => {
            p.rect_stroke(Rect::from_center_size(c + vec2(0.0, -1.0), vec2(10.0, 8.0)), 2.0, s, StrokeKind::Middle);
            line(vec2(-2.5, -5.0), vec2(-2.5, -8.0));
            line(vec2(2.5, -5.0), vec2(2.5, -8.0));
            line(vec2(0.0, 3.0), vec2(0.0, 8.0));
        }
        Icon::Auto => {
            // a program window, with swap arrows over its open corner
            let path = |pts: &[(f32, f32)]| p.add(egui::Shape::line(pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(), s));
            path(&[(-3.0, 4.0), (-9.0, 4.0), (-9.0, -8.0), (7.0, -8.0), (7.0, -2.0)]);
            line(vec2(-9.0, -4.0), vec2(7.0, -4.0));
            line(vec2(0.0, 2.0), vec2(9.0, 2.0));
            path(&[(6.0, -0.5), (9.0, 2.0), (6.0, 4.5)]);
            line(vec2(0.0, 7.5), vec2(9.0, 7.5));
            path(&[(3.0, 5.0), (0.0, 7.5), (3.0, 10.0)]);
        }
        Icon::Bluetooth => {
            let pts = [(-4.0, -4.0), (4.0, 4.0), (0.0, 7.5), (0.0, -7.5), (4.0, -4.0), (-4.0, 4.0)];
            p.add(egui::Shape::line(pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(), s));
        }
        Icon::Usb => {
            // the USB trident: stem with an arrow head, two side branches
            line(vec2(0.0, -6.0), vec2(0.0, 5.0));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -8.5), c + vec2(2.5, -4.5), c + vec2(-2.5, -4.5)], colour, Stroke::NONE));
            p.circle_filled(c + vec2(0.0, 6.0), 2.0, colour);
            p.add(egui::Shape::line(vec![c + vec2(0.0, 3.0), c + vec2(-4.5, 0.0), c + vec2(-4.5, -2.0)], s));
            p.circle_filled(c + vec2(-4.5, -2.5), 1.6, colour);
            p.add(egui::Shape::line(vec![c + vec2(0.0, 1.0), c + vec2(4.5, -2.0), c + vec2(4.5, -3.5)], s));
            p.rect_filled(Rect::from_center_size(c + vec2(4.5, -4.0), vec2(3.0, 3.0)), 0.0, colour);
        }
        Icon::Vibrate => {
            p.rect_stroke(Rect::from_center_size(c, vec2(8.0, 14.0)), 2.0, s, StrokeKind::Middle);
            for x in [-7.5, 7.5] {
                line(vec2(x, -4.0), vec2(x, 4.0));
            }
            for x in [-10.5, 10.5] {
                line(vec2(x, -2.0), vec2(x, 2.0));
            }
        }
        Icon::Power => {
            let gap = 0.6;
            let top = -std::f32::consts::FRAC_PI_2;
            p.add(egui::Shape::line(arc(c + vec2(0.0, 0.5), 6.5, top + gap, top + std::f32::consts::TAU - gap), s));
            line(vec2(0.0, -8.0), vec2(0.0, -1.0));
        }
        Icon::Bolt => {
            let pts = [(1.5, -7.0), (-3.5, 1.0), (0.0, 1.0), (-1.5, 7.0), (3.5, -1.0), (0.0, -1.0)];
            p.add(egui::Shape::closed_line(pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(), s));
        }
        Icon::Target => {
            p.circle_stroke(c, 5.5, s);
            p.circle_filled(c, 1.8, colour);
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                line(d * 5.5, d * 8.5);
            }
        }
        Icon::Sliders => {
            for (y, x) in [(-5.0, -2.0), (0.0, 3.0), (5.0, -3.0)] {
                line(vec2(-7.0, y), vec2(7.0, y));
                p.circle_filled(c + vec2(x, y), 2.5, colour);
            }
        }
    }
}
