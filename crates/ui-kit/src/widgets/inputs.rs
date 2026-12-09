//! Text inputs and form controls: text fields, selects, number fields,
//! form rows, radio rows, switches and the search pill.

use crate::theme::{rgb, SP_HALF};
use core::theme::Tokens;
use egui::{self, Color32, CornerRadius, FontId, Pos2, Sense, Stroke, Vec2};

/// The field fill shared by every text input: the alt panel stepped
/// toward the app background (same derivation as the global style).
pub fn field_fill(t: Tokens) -> Color32 {
    rgb(field_fill_rgb(t))
}

/// [`field_fill`] before the colour conversion, for wash
/// mixes that work in token space.
fn field_fill_rgb(t: Tokens) -> core::theme::Rgb {
    core::theme::mix(t.bg_panel_alt, t.bg_app, 0.35)
}

/// The field family's hover answer: a quiet hairline ring in
/// the border tone, fading in on the hover spring while the
/// pointer is over the field and the field does not hold
/// focus (the accent focus ring owns that state, and the two
/// rings never stack). Fields rested inert under the pointer
/// before, so a form gave no sign which field a click would
/// land in until the click itself.
fn paint_field_hover_ring(
    ui: &egui::Ui,
    t: Tokens,
    rect: egui::Rect,
    radius: CornerRadius,
    key: egui::Id,
    hovered: bool,
    focused: bool,
) {
    let hov = crate::anim::hover_factor(ui, ("field_hover", key), hovered && !focused);
    if hov > 0.001 {
        let c = t.border;
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (255.0 * hov) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }
}

/// The one text field: rounded recessed frame, frameless inner
/// editor, and an accent ring while it has keyboard focus, so focus
/// is as visible as hover. Replaces bare `TextEdit`s, which rendered
/// with a bright stock outline and no focus state at all.
pub fn text_field(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    text_field_impl(ui, t, value, hint, width, false, 1)
}

/// Password variant of [`text_field`] (credential values).
pub fn text_field_password(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    text_field_impl(ui, t, value, hint, width, true, 1)
}

/// Multiline variant of [`text_field`] (descriptions and
/// other free text): the same recessed frame and focus ring,
/// with `rows` visible lines.
pub fn text_field_multiline(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    hint: &str,
    width: f32,
    rows: usize,
) -> egui::Response {
    text_field_impl(ui, t, value, hint, width, false, rows)
}

/// Password field with a show/hide toggle: the eye at the
/// field's right edge flips the masking, so a typed code can
/// be checked before it is submitted (the secret-code
/// creation pattern). `revealed` is the caller's state; the
/// toggle flips it and never touches the value. Returns the
/// editor's response, like [`text_field_password`].
pub fn text_field_password_reveal(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    hint: &str,
    width: f32,
    revealed: &mut bool,
    toggle_hint: &str,
) -> egui::Response {
    let width = width.min(ui.available_width()).max(0.0);
    // The hairline keeps the field's edge deliberate on
    // a same-tone dialog surface, where the recessed fill
    // alone all but vanishes in the light scheme.
    let frame = egui::Frame::new()
        .fill(field_fill(t))
        .corner_radius(t.radius.micro)
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::hairline(t)))
        .inner_margin(egui::Margin::symmetric(10, 8));
    let shown = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            // The toggle slot rides inside the frame's total
            // width, the same convention as the plain field:
            // side margins (10 + 10), the toggle (24, the
            // WCAG 2.5.8 AA floor) and the gap
            // before it (6) come off the editor's share.
            let edit = egui::TextEdit::singleline(value)
                .password(!*revealed)
                .hint_text(hint)
                .desired_width((width - 50.0).max(0.0));
            let resp = ui.add(edit.frame(egui::Frame::NONE));
            let (irect, iresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            // The eye answers the pointer like the search
            // pill's clear disc: a wash disc on the hover
            // spring, a pressed step and dip while held, and
            // the glyph stepping to the primary tone with it.
            // It rested as a bare static glyph before, the one
            // icon control in the kit with no state at all.
            let hov = crate::anim::hover_factor(ui, ("field_reveal", toggle_hint), iresp.hovered());
            let press = crate::anim::press_factor(
                ui,
                ("field_reveal", toggle_hint),
                iresp.is_pointer_button_down_on(),
            );
            let dip = crate::anim::press_scale_factor(
                ui,
                ("field_reveal", toggle_hint),
                iresp.is_pointer_button_down_on(),
            );
            if hov > 0.001 || press > 0.001 {
                let fill = super::wash_fill(
                    field_fill_rgb(t),
                    t.bg_panel_alt,
                    core::theme::pressed_step(t.bg_panel_alt),
                    hov,
                    press,
                );
                ui.painter().circle_filled(irect.center(), 12.0 * (1.0 - 0.08 * dip), rgb(fill));
            }
            if iresp.has_focus() {
                ui.painter().circle_stroke(
                    irect.center(),
                    11.25,
                    Stroke::new(1.5_f32, rgb(t.accent)),
                );
            }
            crate::icons::draw(
                ui.painter(),
                if *revealed { crate::icons::Icon::EyeOff } else { crate::icons::Icon::Eye },
                irect.center(),
                18.0 * (1.0 - 0.08 * dip),
                rgb(core::theme::mix(t.text_secondary, t.text_primary, hov)),
                field_fill(t),
            );
            iresp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, toggle_hint.to_owned())
            });
            if iresp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(toggle_hint)
                .clicked()
            {
                *revealed = !*revealed;
            }
            resp
        })
        .inner
    });
    let resp = shown.inner;
    paint_field_hover_ring(
        ui,
        t,
        shown.response.rect,
        CornerRadius::same(t.radius.micro),
        resp.id,
        ui.is_enabled() && ui.rect_contains_pointer(shown.response.rect),
        resp.has_focus(),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            shown.response.rect,
            t.radius.micro,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

fn text_field_impl(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    hint: &str,
    width: f32,
    password: bool,
    rows: usize,
) -> egui::Response {
    // A caller-chosen width wider than the row (the form
    // kit width inside a narrow panel) clamps to the row
    // instead of painting past its right edge.
    let width = width.min(ui.available_width()).max(0.0);
    // The hairline keeps the field's edge deliberate on
    // a same-tone dialog surface, where the recessed fill
    // alone all but vanishes in the light scheme.
    let frame = egui::Frame::new()
        .fill(field_fill(t))
        .corner_radius(t.radius.micro)
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::hairline(t)))
        .inner_margin(egui::Margin::symmetric(10, 8));
    let shown = frame.show(ui, |ui| {
        let edit = if rows > 1 {
            egui::TextEdit::multiline(value).desired_rows(rows)
        } else {
            let mut e = egui::TextEdit::singleline(value);
            if password {
                e = e.password(true);
            }
            e
        };
        // The width is the frame's total, the kit-wide
        // convention the budget helpers compute in: the
        // frame's side margins (10 + 10) ride inside it, so
        // the editor gets what remains.
        ui.add(edit.frame(egui::Frame::NONE).hint_text(hint).desired_width((width - 20.0).max(0.0)))
    });
    let resp = shown.inner;
    paint_field_hover_ring(
        ui,
        t,
        shown.response.rect,
        CornerRadius::same(t.radius.micro),
        resp.id,
        ui.is_enabled() && ui.rect_contains_pointer(shown.response.rect),
        resp.has_focus(),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            shown.response.rect,
            t.radius.micro,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Default control width for form rows: selects and text fields in
/// a settings form share it, so a form reads as one kit.
pub const FORM_CONTROL_W: f32 = 300.0;

/// The width a form control may actually take in this row: the
/// kit width, or what the row offers when that is less, so a
/// fixed-width control never runs past the row's right edge.
#[cfg(test)]
fn form_control_w_for(avail: f32) -> f32 {
    FORM_CONTROL_W.min(avail)
}

/// A selectable radio row with an optional theme preview
/// swatch: a tiny rounded window (the theme's app surface with
/// its panel strip), drawn as a rectangle so it can never be
/// misread as a second radio control. Returns true when
/// clicked. Moved here from settings.rs so every screen picks
/// options the same way.
///
/// Fill language: a resting row paints NO fill. Hover paints
/// the panel-alt wash, a press paints the pressed step, and
/// selection is carried by the radio ring and its filled
/// center, never by a row fill, so a filled row always means
/// the pointer is on it.
pub fn radio_row(
    ui: &mut egui::Ui,
    t: Tokens,
    selected: bool,
    swatch: Option<(Color32, Color32)>,
    label: &str,
    hint: &str,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    // The row wash runs through the shared hover and press
    // factors, crossfading on HOVER and PRESS (instant under
    // Motion Off) instead of snapping between hard fills.
    let hov = crate::anim::hover_factor(ui, ("radio_row", response.id), response.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("radio_row", response.id),
        response.is_pointer_button_down_on(),
    );
    if hov > 0.001 || press > 0.001 {
        let fill = super::wash_fill(
            t.bg_panel,
            t.bg_panel_alt,
            core::theme::pressed_step(t.bg_panel_alt),
            hov,
            press,
        );
        ui.painter().rect_filled(rect, t.radius.micro, rgb(fill));
    }
    let cy = rect.center().y;
    // The native radio: a 20 pt ring with a 10 pt filled
    // centre. The old 16 pt ring and 9 pt centre read as a
    // shrunken copy beside every other 20 pt control glyph.
    let ring_c = Pos2::new(rect.left() + 16.0, cy);
    ui.painter().circle_stroke(
        ring_c,
        9.0,
        Stroke::new(2.0_f32, if selected { rgb(t.accent) } else { rgb(t.text_faint) }),
    );
    if selected {
        ui.painter().circle_filled(ring_c, 5.0, rgb(t.accent));
    }
    let mut x = rect.left() + 38.0;
    if let Some((surface, panel)) = swatch {
        let sw = egui::Rect::from_min_size(Pos2::new(x, cy - 8.0), Vec2::new(24.0, 16.0));
        ui.painter().rect_filled(sw, CornerRadius::same(crate::theme::RADIUS_TINY), surface);
        let strip = egui::Rect::from_min_max(
            Pos2::new(sw.left() + 1.0, sw.top() + 1.0),
            Pos2::new(sw.left() + 7.0, sw.bottom() - 1.0),
        );
        ui.painter().rect_filled(strip, CornerRadius::same(crate::theme::RADIUS_HAIRLINE), panel);
        ui.painter().rect_stroke(
            sw,
            CornerRadius::same(crate::theme::RADIUS_TINY),
            Stroke::new(1.0_f32, rgb(t.border)),
            egui::StrokeKind::Inside,
        );
        x += 32.0;
    }
    // The label truncates inside the row (the checkbox row's
    // pattern): the old unbounded painter text painted past
    // the row's right edge for ordinary-length names, and
    // the hint after it further still. The hint paints only
    // when the whole label fits with room to spare.
    let hint_w = if hint.is_empty() {
        0.0
    } else {
        ui.ctx()
            .fonts_mut(|f| {
                f.layout_no_wrap(hint.to_owned(), FontId::proportional(12.0), rgb(t.text_faint))
            })
            .size()
            .x
            + 10.0
    };
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(15.0),
            color: rgb(t.text_primary),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (rect.right() - x - hint_w).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    let label_w = galley.size().x;
    let origin = Pos2::new(x, cy - galley.size().y / 2.0);
    ui.painter().galley(origin, galley, rgb(t.text_primary));
    if !hint.is_empty() && x + label_w + hint_w <= rect.right() {
        ui.painter().text(
            Pos2::new(x + label_w + 10.0, cy),
            egui::Align2::LEFT_CENTER,
            hint,
            FontId::proportional(12.0),
            rgb(t.text_faint),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            t.radius.micro,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label.to_owned())
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The switch's track geometry: a 46 x 26 capsule, wide enough
/// to read as a switch at a glance, with a constant 20 px thumb
/// inset 3 px on every side. The slide is pure travel (20 px);
/// the thumb never changes size, so the motion reads as travel
/// and nothing else.
pub const SWITCH_W: f32 = 46.0;
pub const SWITCH_H: f32 = 26.0;

/// Paints the switch inside `rect`. `k` is the slide factor
/// (0 off, 1 on), `hov` and `press` the shared interaction
/// factors, `focused` whether the owning interaction holds
/// keyboard focus. One painter for both owners of the control:
/// the standalone widget below and the settings toggle row,
/// which hosts the switch on its own full-row interaction.
#[allow(clippy::too_many_arguments)]
pub fn switch_paint(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    t: Tokens,
    on: bool,
    k: f32,
    hov: f32,
    press: f32,
    focused: bool,
) {
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    // Off is a tone step, never an outline: the track mixes the
    // card's alt panel toward the faint text tone, so it reads
    // as a grey track on any card in either scheme. On is the
    // accent, like every primary state in the app.
    let off_track = core::theme::mix(t.bg_panel_alt, t.text_faint, 0.30);
    let base = if on { t.accent } else { off_track };
    // The track's hover and pressed steps run through the shared
    // factors, so the wash crossfades (and snaps under Motion
    // Off) instead of jumping between steps.
    let track = core::theme::mix(
        core::theme::mix(base, core::theme::hover_step(base), hov),
        core::theme::pressed_step(base),
        press,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, radius, rgb(track));
    let cy = rect.center().y;
    let cx = rect.left() + 13.0 + (rect.width() - 26.0) * k;
    // A subtle press response on the thumb itself: it gives by
    // 5% while held, on top of the track's pressed step.
    let r = 10.0 * (1.0 - 0.05 * press);
    // The thumb carries a soft shadow (two low-alpha discs), so
    // the light off-state thumb stays readable on its grey track
    // in the light scheme, where tone alone cannot separate a
    // white thumb from a light track.
    painter.circle_filled(Pos2::new(cx, cy + 1.5), r + 0.5, Color32::from_black_alpha(26));
    painter.circle_filled(Pos2::new(cx, cy + 1.0), r, Color32::from_black_alpha(36));
    // The off thumb is the scheme's light pole: near-white on a
    // dark scheme, the white shell surface on a light one. On,
    // it takes the accent's own on-colour.
    let dark_scheme = t.bg_app.0 < 128 && t.bg_app.1 < 128 && t.bg_app.2 < 128;
    let thumb = if on {
        t.on_accent()
    } else if dark_scheme {
        core::theme::mix(t.text_primary, t.bg_panel, 0.12)
    } else {
        t.bg_panel
    };
    painter.circle_filled(Pos2::new(cx, cy), r, rgb(thumb));
    if focused {
        // The keyboard focus ring, in the text fields' idiom
        // (1.5 px accent, inside the control), so the switch
        // answers tabbing like every other control.
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
}

/// The switch hosted by another interaction (the settings
/// toggle row): the host owns the click, this runs the slide
/// and interaction factors under the host's id and paints.
#[allow(clippy::too_many_arguments)]
pub fn switch_hosted(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    t: Tokens,
    on: bool,
    host: egui::Id,
    hovered: bool,
    down: bool,
    focused: bool,
) {
    // The thumb's slide runs through the shared factor, so it
    // takes the SWITCH duration as scaled by the Motion setting
    // (and snaps under Motion Off) instead of running on a raw
    // fixed-length animation the setting could not reach.
    let k = crate::anim::switch_factor(ui, ("switch_thumb", host), on);
    let hov = crate::anim::hover_factor(ui, ("switch", host), hovered);
    let press = crate::anim::press_factor(ui, ("switch", host), down);
    switch_paint(ui, rect, t, on, k, hov, press, focused);
}

/// The one switch: a crafted toggle in the canonical system.
/// When off, a grey tone-step track with a light thumb; when
/// on, an accent track with the accent's on-colour thumb. The
/// thumb slides the full inner length of the track on the
/// motion system's SWITCH duration, the track steps on hover
/// and press, and the control paints the shared focus ring.
/// Toggles `on` in place.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, t: Tokens) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(SWITCH_W, SWITCH_H), Sense::click());
    switch_hosted(
        ui,
        rect,
        t,
        *on,
        response.id,
        response.hovered(),
        response.is_pointer_button_down_on(),
        response.has_focus(),
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, ""));
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
}

/// A selectable checkbox row in the radio row's language: a
/// 20 px square at radius 4, accent-filled with a check when
/// on, an outline in the faint token when off, the label at
/// body size beside it, and the whole row as the click target.
/// Replaces the stock egui checkbox, the last stock widget in
/// the settings forms. Returns true when clicked.
pub fn checkbox_row(ui: &mut egui::Ui, t: Tokens, checked: bool, label: &str) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("checkbox_row", response.id), response.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("checkbox_row", response.id),
        response.is_pointer_button_down_on(),
    );
    if hov > 0.001 || press > 0.001 {
        let fill = super::wash_fill(
            t.bg_panel,
            t.bg_panel_alt,
            core::theme::pressed_step(t.bg_panel_alt),
            hov,
            press,
        );
        ui.painter().rect_filled(rect, t.radius.micro, rgb(fill));
    }
    let cy = rect.center().y;
    let bx = egui::Rect::from_min_size(Pos2::new(rect.left() + 10.0, cy - 10.0), Vec2::splat(20.0));
    if checked {
        ui.painter().rect_filled(bx, CornerRadius::same(crate::theme::RADIUS_TINY), rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            bx.center(),
            14.0,
            rgb(t.on_accent()),
            rgb(t.accent),
        );
    } else {
        ui.painter().rect_stroke(
            bx,
            CornerRadius::same(crate::theme::RADIUS_TINY),
            Stroke::new(1.5_f32, rgb(t.text_faint)),
            egui::StrokeKind::Inside,
        );
    }
    // The label is laid out as a truncating galley bounded
    // by the row's right edge, the country-name pattern in
    // connect.rs: an unbounded text would paint past the row
    // for ordinary-length names.
    let label_x = bx.right() + 12.0;
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(15.0),
            color: rgb(t.text_primary),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (rect.right() - label_x).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    let origin = Pos2::new(label_x, cy - galley.size().y / 2.0);
    ui.painter().galley(origin, galley, rgb(t.text_primary));
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            t.radius.micro,
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, true, checked, label.to_owned())
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The search field's fixed height: the native field stands
/// 40 pt tall with a fully round (20 pt) corner, empty or
/// carrying a query. The clear disc rides inside that height;
/// it never grows the field.
pub const SEARCH_FIELD_H: f32 = 40.0;
/// The search field's corner radius, half its height.
pub const SEARCH_FIELD_RADIUS: u8 = 20;

/// The one search pill for list panels (chat list, starred,
/// calls) and the pickers: a glass pill with the search glyph,
/// a frameless 15 pt editor, a clear disc while the query is
/// non-empty (the native field's own way out, so a query never
/// has to be selected and deleted by hand), and the shared
/// accent focus ring, which fades in on the switch spring
/// while the glyph takes the accent with it. Each panel passes
/// its own stable [`egui::Id`] so the panels keep separate
/// editor state, and the localized clear label for the disc's
/// tooltip. Returns the editor's response; a clear marks it
/// changed, like typing does.
/// The editor's share of the search pill at a row width:
/// the pill's fixed parts (frame margins, glyph, gaps, the
/// clear disc while a query stands) come off the row, and
/// the editor takes what remains, down to nothing in a
/// row too narrow for the fixed parts alone. A floor here
/// only pushed the pill past the panel edge.
fn search_editor_width(available_width: f32, has_query: bool) -> f32 {
    // Exact slot arithmetic, in points from the frame's left
    // edge: margin 12, hairline gap 2, item spacing 8, glyph
    // slot 20, item spacing 8, the editor, then while a query
    // stands item spacing 8 and the 24 pt clear slot, and the
    // closing margin 12.
    let clear_w = if has_query { 32.0 } else { 0.0 };
    (available_width - 62.0 - clear_w).max(0.0)
}

pub fn search_pill(
    ui: &mut egui::Ui,
    t: Tokens,
    id: egui::Id,
    hint: &str,
    clear_label: &str,
    value: &mut String,
) -> egui::Response {
    let width = ui.available_width();
    search_pill_sized(ui, t, id, hint, clear_label, value, width)
}

/// [`search_pill`] at an exact total width, for strips that
/// share their row with other controls (the in-chat search
/// strip keeps its count pill, step arrows and close button
/// beside the field). The geometry is exact: the frame is
/// `width` wide and [`SEARCH_FIELD_H`] tall in both the empty
/// and the query state, the glyph centres 32 pt from the
/// field's left edge and the editor's text starts at 50 pt,
/// the shipped list-panel axis.
pub fn search_pill_sized(
    ui: &mut egui::Ui,
    t: Tokens,
    id: egui::Id,
    hint: &str,
    clear_label: &str,
    value: &mut String,
    width: f32,
) -> egui::Response {
    let has_query = !value.is_empty();
    let search_width = search_editor_width(width, has_query);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let focus_p = crate::anim::switch_factor(ui, ("search_pill_focus", id), focused);
    let search_frame = egui::Frame::new()
        .fill(crate::theme::glass_tint(t, t.bg_search))
        .corner_radius(CornerRadius::same(SEARCH_FIELD_RADIUS))
        .inner_margin(egui::Margin::symmetric(crate::theme::SP_3 as i8, crate::theme::SP_2 as i8))
        .show(ui, |ui| {
            ui.set_width((width - 24.0).max(0.0));
            ui.horizontal(|ui| {
                ui.add_space(SP_HALF);
                {
                    let (irect, _) = ui.allocate_exact_size(Vec2::new(20.0, 24.0), Sense::hover());
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::Search,
                        irect.center(),
                        crate::icons::SIZE_MENU,
                        rgb(core::theme::mix(t.text_faint, t.accent, focus_p)),
                        crate::theme::glass_tint(t, t.bg_search),
                    );
                }
                let search = egui::TextEdit::singleline(value)
                    .id(id)
                    .hint_text(hint)
                    .font(FontId::proportional(15.0))
                    .desired_width(search_width)
                    .frame(egui::Frame::NONE);
                let resp = ui.add_sized([search_width, 24.0], search);
                let mut cleared = false;
                if has_query {
                    let (x_rect, x_resp) =
                        ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
                    let hov =
                        crate::anim::hover_factor(ui, ("search_pill_clear", id), x_resp.hovered());
                    let press = crate::anim::press_scale_factor(
                        ui,
                        ("search_pill_clear", id),
                        x_resp.is_pointer_button_down_on(),
                    );
                    let wash_press = crate::anim::press_factor(
                        ui,
                        ("search_pill_clear", id),
                        x_resp.is_pointer_button_down_on(),
                    );
                    if hov > 0.001 || wash_press > 0.001 {
                        // The disc steps on press as well as
                        // dipping, chained through the hover
                        // fill so a release never snaps.
                        let fill = super::wash_fill(
                            t.bg_search,
                            t.bg_panel_alt,
                            core::theme::pressed_step(t.bg_panel_alt),
                            hov,
                            wash_press,
                        );
                        ui.painter().circle_filled(
                            x_rect.center(),
                            11.0 * (1.0 - 0.08 * press),
                            rgb(fill),
                        );
                    }
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::X,
                        x_rect.center(),
                        15.0 * (1.0 - 0.08 * press),
                        rgb(core::theme::mix(t.text_secondary, t.text_primary, hov)),
                        crate::theme::glass_tint(t, t.bg_search),
                    );
                    if x_resp.has_focus() {
                        ui.painter().circle_stroke(
                            x_rect.center(),
                            11.25,
                            Stroke::new(1.5_f32, rgb(t.accent)),
                        );
                    }
                    x_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, clear_label.to_owned())
                    });
                    let x_resp = x_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(clear_label);
                    if x_resp.clicked() {
                        value.clear();
                        cleared = true;
                    }
                }
                (resp, cleared)
            })
            .inner
        });
    paint_field_hover_ring(
        ui,
        t,
        search_frame.response.rect,
        CornerRadius::same(20),
        id,
        ui.is_enabled() && ui.rect_contains_pointer(search_frame.response.rect),
        focused,
    );
    if focus_p > 0.001 {
        let ring = t.accent;
        ui.painter().rect_stroke(
            search_frame.response.rect,
            CornerRadius::same(SEARCH_FIELD_RADIUS),
            Stroke::new(
                1.5_f32,
                Color32::from_rgba_unmultiplied(ring.0, ring.1, ring.2, (255.0 * focus_p) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }
    let (mut resp, cleared) = search_frame.inner;
    if cleared {
        resp.mark_changed();
        resp.request_focus();
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::{
        checkbox_row, form_control_w_for, radio_row, search_editor_width, search_pill_sized,
        FORM_CONTROL_W, SEARCH_FIELD_H,
    };

    #[test]
    fn search_editor_width_never_overflows_a_narrow_row() {
        assert_eq!(search_editor_width(440.0, false), 378.0);
        assert_eq!(search_editor_width(440.0, true), 346.0);
        assert_eq!(search_editor_width(80.0, true), 0.0);
        assert_eq!(search_editor_width(40.0, false), 0.0);
    }

    /// A long radio label and hint stay inside a narrow
    /// row instead of painting past its right edge.
    #[test]
    fn radio_row_label_and_hint_stay_inside_a_narrow_row() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let t = core::theme::Tokens::dark();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(220.0, 52.0));
            let mut row_ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("radio-row-narrow"),
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            radio_row(
                &mut row_ui,
                t,
                true,
                None,
                "A very long option label that cannot fit",
                "a long hint beside it",
            );
        });
        out.textures_delta.clear();
        for clipped in &out.shapes {
            if let egui::Shape::Text(_) = &clipped.shape {
                assert!(
                    clipped.shape.visual_bounding_rect().right() <= 220.5,
                    "radio text ends at {:.1}, past the row edge (220)",
                    clipped.shape.visual_bounding_rect().right()
                );
            }
        }
    }
    #[test]
    fn form_control_width_clamps_to_what_the_row_offers() {
        assert_eq!(form_control_w_for(512.0), FORM_CONTROL_W);
        assert_eq!(form_control_w_for(96.0), 96.0);
    }

    /// checkbox_row paints its
    /// label with an unbounded painter text, so an
    /// ordinary-length name overflows the 232 px settings
    /// row at the minimum window. Harness style: fonts
    /// installed, an 800x600 screen, a Ui built
    /// over the row rect with a top-down layout.
    #[test]
    fn checkbox_row_label_stays_inside_its_row_at_the_minimum_width() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let t = core::theme::Tokens::dark();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let rect = egui::Rect::from_min_max(egui::pos2(44.0, 0.0), egui::pos2(276.0, 40.0));
            let mut row_ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("adj18-checkbox-row"),
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            checkbox_row(&mut row_ui, t, true, "Alexander Maximilian Christopher");
        });
        out.textures_delta.clear();
        let label = out
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text)
                    if text.galley.job.text.contains("Alexander Maximilian Christopher") =>
                {
                    Some(clipped.shape.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("the label paints");
        assert!(
            label.right() <= 276.5,
            "the label ends at {:.1}, past the row's right edge (276)",
            label.right()
        );
    }

    /// The field stands exactly SEARCH_FIELD_H tall and the
    /// exact width it was given, empty and with a query: the
    /// clear disc must not grow the field (it once stretched
    /// the row from 40 to 44 pt on the first typed character,
    /// shifting every row under the search).
    #[test]
    fn search_field_geometry_is_exact_in_both_states() {
        for query in ["", "hello"] {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            crate::theme::apply_visuals(&ctx, core::theme::Tokens::dark());
            let t = core::theme::Tokens::dark();
            let mut value = query.to_owned();
            let mut out = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    let rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(408.0, 100.0));
                    let mut ui = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique("a4-search-field"),
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    search_pill_sized(
                        &mut ui,
                        t,
                        egui::Id::unique("a4-search-editor"),
                        "Search",
                        "Clear",
                        &mut value,
                        408.0,
                    );
                },
            );
            out.textures_delta.clear();
            // The field's own painted frame: the widest rect
            // shape in the pass, filled with the search tone.
            let frame_rect = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect) if rect.fill == crate::theme::rgb(t.bg_search) => {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .max_by(|a, b| a.width().total_cmp(&b.width()))
                .expect("the field frame paints");
            assert_eq!(frame_rect.width(), 408.0, "query {query:?}: exact width");
            assert_eq!(
                frame_rect.height(),
                SEARCH_FIELD_H,
                "query {query:?}: exact height, clear disc included"
            );
        }
    }

    /// The radio row's label truncates inside its row, the
    /// checkbox row's guarantee: the unbounded painter text
    /// painted past the right edge for ordinary-length
    /// names at the minimum window.
    #[test]
    fn radio_row_label_stays_inside_its_row_at_the_minimum_width() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let t = core::theme::Tokens::dark();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let rect = egui::Rect::from_min_max(egui::pos2(44.0, 0.0), egui::pos2(276.0, 52.0));
            let mut row_ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("a2-radio-row"),
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            radio_row(&mut row_ui, t, true, None, "Alexander Maximilian Christopher", "hint");
        });
        out.textures_delta.clear();
        for clipped in &out.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let bounds = clipped.shape.visual_bounding_rect();
                assert!(
                    bounds.right() <= 276.5,
                    "text {:?} ends at {:.1}, past the row's right edge (276)",
                    text.galley.job.text,
                    bounds.right()
                );
            }
        }
    }
}
