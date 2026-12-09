//! Buttons and button-like controls: the app button, rail buttons,
//! icon buttons and chips.

use crate::theme::rgb;
use core::theme::{Rgb, Tokens};
use egui::{self, Color32, CornerRadius, FontId, Pos2, Sense, Stroke, Vec2};

/// The one panel-header title: the destination name at
/// semibold 22, the native panels' title treatment. Every
/// list panel (Chats, Calls, Status, Channels, Communities,
/// Starred, Labels) leads with this so the headers can never
/// drift apart.
pub fn panel_title(ui: &mut egui::Ui, t: Tokens, text: &str) {
    ui.label(
        egui::RichText::new(text).font(crate::theme::semibold(22.0)).color(rgb(t.text_primary)),
    );
}

/// The WDS press dip as a scale factor for the shared
/// round and pill controls, on the same press-scale spring
/// the app button uses: 1 at rest, PRESS_SCALE fully
/// pressed, velocity-continuous on a flip, and exactly 1
/// with animation off.
fn press_dip(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, pressed: bool) -> f32 {
    let f = crate::anim::press_scale_factor(ui, key, pressed);
    1.0 - (1.0 - crate::motion::PRESS_SCALE) * f
}

/// The panel header's full green circle action (Chats' new
/// chat, Calls' new call): a 40 pt accent disc, flat on the
/// panel, its fill crossfading through the shared hover and
/// press factors. Returns true on click.
pub fn green_circle_button(
    ui: &mut egui::Ui,
    t: Tokens,
    _key: &'static str,
    icon: crate::icons::Icon,
    tooltip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("green_circle", resp.id), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("green_circle", resp.id), resp.is_pointer_button_down_on());
    let hovered = core::theme::mix(t.accent, core::theme::hover_step(t.accent), hov);
    let fill = rgb(core::theme::mix(hovered, core::theme::pressed_step(t.accent), press));
    let dip = press_dip(ui, ("green_circle", resp.id), resp.is_pointer_button_down_on());
    ui.painter().circle_filled(rect.center(), 20.0 * dip, fill);
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            19.25 * dip,
            Stroke::new(1.5_f32, rgb(t.on_accent())),
        );
    }
    crate::icons::draw(ui.painter(), icon, rect.center(), 22.0 * dip, rgb(t.on_accent()), fill);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tooltip).clicked()
}

/// The panel header's outline plus circle (Status, Channels,
/// Communities, Labels): a 40 pt disc on the ladder's top rung with a
/// hairline ring and the plus glyph in the primary tone.
/// Returns true on click.
pub fn outline_plus_circle(
    ui: &mut egui::Ui,
    t: Tokens,
    _key: &'static str,
    tooltip: &str,
) -> bool {
    outline_plus_circle_response(ui, t, _key, tooltip).clicked()
}

/// The outline plus circle with its response exposed, for
/// headers whose plus carries a popup menu (the Status
/// header's create menu).
pub fn outline_plus_circle_response(
    ui: &mut egui::Ui,
    t: Tokens,
    _key: &'static str,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("outline_plus", resp.id), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("outline_plus", resp.id), resp.is_pointer_button_down_on());
    let hovered = core::theme::mix(t.bg_search, core::theme::hover_step(t.bg_search), hov);
    let base = core::theme::mix(hovered, core::theme::pressed_step(t.bg_search), press);
    let dip = press_dip(ui, ("outline_plus", resp.id), resp.is_pointer_button_down_on());
    ui.painter().circle_filled(rect.center(), 20.0 * dip, rgb(base));
    ui.painter().circle_stroke(
        rect.center(),
        20.0 * dip,
        Stroke::new(1.0, crate::theme::hairline(t)),
    );
    if resp.has_focus() {
        ui.painter().circle_stroke(rect.center(), 19.25 * dip, Stroke::new(1.5_f32, rgb(t.accent)));
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Plus,
        rect.center(),
        20.0 * dip,
        rgb(t.text_primary),
        rgb(base),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tooltip)
}

/// The panel header's kebab: the shared icon button at header
/// size, returned so the caller can hang its popup menu on it
/// in the chat list header's construction.
pub fn panel_kebab(ui: &mut egui::Ui, t: Tokens, tooltip: &str) -> egui::Response {
    icon_button(ui, t, crate::icons::Icon::MoreVert, 32.0, tooltip, None)
}

/// Button variants for the one app button component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    /// Accent fill, used for the primary action of a surface.
    Primary,
    /// Quiet filled surface, for secondary actions. Never an
    /// outline or ghost style (design standard, button language).
    Secondary,
    /// Danger fill, for destructive actions.
    Danger,
    /// Quiet outline, for a dialog's safe action (the
    /// confirmation modal's Cancel): no fill of its own, a
    /// hairline ring and primary text, the native WA Web
    /// dialog treatment instead of a filled grey pill.
    Quiet,
}

/// Button height: the native dialog button's 40 pt pill.
pub const BUTTON_HEIGHT: f32 = 40.0;
/// Button label size: 14 pt medium, the native button label.
/// (The old 12 pt read smaller than the 14 pt filter chips,
/// inverting the control hierarchy on every dialog.)
pub const BUTTON_FONT: f32 = 14.0;
/// Button horizontal padding, per side.
pub const BUTTON_PAD_X: f32 = 16.0;

/// The app's button: token-driven fill/stroke, full pill shape
/// (Material 3 button geometry), Inter Medium, consistent height.
/// All screens use this instead of raw `egui::Button` so buttons
/// never render as unstyled defaults.
pub fn button(ui: &mut egui::Ui, t: Tokens, label: &str, kind: Btn) -> egui::Response {
    button_impl(ui, t, label, kind, true, None, false)
}

/// The width `button` allocates for a label: its text at the
/// button font plus the horizontal padding. Rows that must
/// decide whether a button control fits beside their label
/// measure with this instead of guessing.
pub fn button_width(ui: &egui::Ui, label: &str) -> f32 {
    let font = crate::theme::medium(BUTTON_FONT);
    ui.ctx().fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, Color32::WHITE).size().x)
        + 2.0 * BUTTON_PAD_X
}

/// A button that can be disabled (with the reason as hover text
/// where the caller adds it).
/// The shared button with an enabled flag (disabled renders
/// desaturated but legible). Used by states that must show why an
/// action is unavailable.
pub fn button_enabled(
    ui: &mut egui::Ui,
    t: Tokens,
    label: &str,
    kind: Btn,
    enabled: bool,
) -> egui::Response {
    button_impl(ui, t, label, kind, enabled, None, false)
}

/// The shared button at a caller-chosen width: a form's
/// primary action spans its form (the new-contact form's
/// Save), where the label-width pill would read as a stray
/// chip. Same paint, states and height as [`button`]; only
/// the allocated width differs.
pub fn button_wide(
    ui: &mut egui::Ui,
    t: Tokens,
    label: &str,
    kind: Btn,
    enabled: bool,
    width: f32,
) -> egui::Response {
    button_impl(ui, t, label, kind, enabled, Some(width), false)
}

/// The shared button in its loading state: the native
/// wait treatment, a spinner centred with the label as
/// one group, inert and without a pointer cursor. The
/// width reserves the spinner so the pill does not jump
/// when the wait starts or ends.
pub fn button_loading(ui: &mut egui::Ui, t: Tokens, label: &str, kind: Btn) -> egui::Response {
    button_impl(ui, t, label, kind, false, None, true)
}

/// One quiet text action: a plain coloured label with a
/// real hit area, the pointing hand, a hover wash and the
/// shared focus ring. The snackbar's Retry, the error
/// surfaces' Copy details / Report pair and the bug
/// center's entry actions all speak in this voice; each
/// hand-rolled a bare clickable label before, with a
/// text-height hit target and no keyboard focus state.
pub fn text_action(ui: &mut egui::Ui, t: Tokens, label: &str, color: Rgb, size: f32) -> bool {
    let font = crate::theme::medium(size);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), rgb(color)).size().x);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w + 16.0, 28.0), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("text_action", resp.id), resp.hovered());
    if hov > 0.001 {
        let fill = core::theme::mix(t.bg_panel, t.bg_search, hov);
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.micro), rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(t.radius.micro),
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, rgb(color));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The resting, hover and pressed fills, the stroke, the
/// label ink and the focus ring for one button kind.
///
/// The quiet outline rests on the dialog surface itself
/// (the popup rung: the app tone in the dark scheme, white
/// in the light), so the pill reads as unfilled against
/// the card it sits on and its hairline carries the shape;
/// resting on the panel rung painted a dark inset pill on
/// dark dialogs. The secondary rests on the search rung,
/// the one grey step that separates from both the white
/// light surfaces and the dark panel and popup rungs;
/// the panel-alt rung is white in the light scheme, where
/// a secondary pill vanished into its card.
fn button_palette(t: Tokens, kind: Btn) -> (Rgb, Rgb, Rgb, Stroke, Rgb, Rgb) {
    match kind {
        Btn::Primary => (
            t.accent,
            core::theme::hover_step(t.accent),
            core::theme::pressed_step(t.accent),
            Stroke::NONE,
            t.on_accent(),
            t.on_accent(),
        ),
        Btn::Secondary => (
            t.bg_search,
            core::theme::hover_step(t.bg_search),
            core::theme::pressed_step(t.bg_search),
            Stroke::NONE,
            t.text_primary,
            t.accent,
        ),
        Btn::Danger => (
            t.danger,
            core::theme::hover_step(t.danger),
            core::theme::pressed_step(t.danger),
            Stroke::NONE,
            t.on_danger(),
            t.on_danger(),
        ),
        Btn::Quiet => {
            let surface = if t.is_light() { t.bg_panel } else { t.bg_app };
            (
                surface,
                core::theme::hover_step(t.bg_search),
                core::theme::pressed_step(t.bg_search),
                Stroke::new(1.0_f32, rgb(crate::theme::hairline_rgb(t))),
                t.text_primary,
                t.accent,
            )
        }
    }
}

fn button_impl(
    ui: &mut egui::Ui,
    t: Tokens,
    label: &str,
    kind: Btn,
    enabled: bool,
    width: Option<f32>,
    loading: bool,
) -> egui::Response {
    // State fills come from the theme derivations in core
    // (hover_step / pressed_step): hover is one value step from
    // the resting fill, pressed one step the other way, on every
    // theme. Text on filled variants is the computed on-color
    // (WCAG-checked in core's theme tests).
    let (fill, hovered, active, stroke, text, focus_ring) = button_palette(t, kind);
    let (fill, text) = if enabled {
        (fill, text)
    } else {
        // Disabled: fill mixed toward the panel so the control
        // recedes; the label stays legible in the secondary role.
        (core::theme::mix(fill, t.bg_panel, 0.55), t.text_secondary)
    };
    // Hand-painted like the chips and menu rows, so hover and
    // press crossfade through the animation helpers instead of
    // snapping, and a press dips the pill to 0.97 scale around
    // its center, the tactile dip native buttons have. Geometry
    // on the spacing scale: BUTTON_HEIGHT tall with
    // BUTTON_PAD_X of horizontal padding per side.
    let font = crate::theme::medium(BUTTON_FONT);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE).size().x);
    // The pill never allocates past the row it stands in:
    // a long localized label (or a caller width from a
    // wider form) clamps to the available width and the
    // label truncates inside the padding instead of
    // painting over the neighbouring control.
    let desired_w = width.unwrap_or(text_w + 2.0 * BUTTON_PAD_X + if loading { 22.0 } else { 0.0 });
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(desired_w.min(ui.available_width()).max(0.0), BUTTON_HEIGHT),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hov = if enabled {
        crate::anim::hover_factor(ui, ("button", response.id), response.hovered())
    } else {
        0.0
    };
    let press = if enabled {
        crate::anim::press_factor(ui, ("button", response.id), response.is_pointer_button_down_on())
    } else {
        0.0
    };
    let cur = core::theme::mix(core::theme::mix(fill, hovered, hov), active, press);
    // The scale runs on WDS's press motion (its own curve and
    // the medium press scale), not the wash's factor: WDS
    // animates a pressed control's transform separately from
    // its color.
    let press_scale = if enabled {
        crate::anim::press_scale_factor(
            ui,
            ("button", response.id),
            response.is_pointer_button_down_on(),
        )
    } else {
        0.0
    };
    let scale = 1.0 - (1.0 - crate::motion::PRESS_SCALE) * press_scale;
    let prect = egui::Rect::from_center_size(rect.center(), rect.size() * scale);
    let radius = CornerRadius::same((prect.height() / 2.0).round() as u8);
    let painter = ui.painter();
    painter.rect_filled(prect, radius, rgb(cur));
    if stroke != Stroke::NONE {
        painter.rect_stroke(prect, radius, stroke, egui::StrokeKind::Inside);
    }
    if enabled && response.has_focus() {
        // The keyboard focus ring, in the same idiom as the text
        // fields (1.5 px, inside the rect): the accent on the
        // surface-toned kind, the on-fill text colour on the
        // filled kinds, where an accent ring would vanish into
        // the fill it outlines.
        painter.rect_stroke(
            prect,
            radius,
            Stroke::new(1.5_f32, rgb(focus_ring)),
            egui::StrokeKind::Inside,
        );
    }
    // Loading: spinner and label centre as one group, the
    // label shifted right by half the spinner slot.
    let label_center = if loading { prect.center() + Vec2::new(11.0, 0.0) } else { prect.center() };
    let label_budget =
        (prect.width() - 2.0 * BUTTON_PAD_X - if loading { 22.0 } else { 0.0 }).max(0.0) / scale;
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: crate::theme::medium(BUTTON_FONT * scale),
            color: rgb(text),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        label_budget,
    );
    let galley = painter.layout_job(job);
    let shown_w = galley.size().x;
    painter.galley(label_center - galley.size() / 2.0, galley, rgb(text));
    if loading {
        let spinner_rect = egui::Rect::from_center_size(
            Pos2::new(label_center.x - shown_w / 2.0 - 11.0, prect.center().y),
            Vec2::splat(14.0),
        );
        let mut slot = ui.new_child(egui::UiBuilder::new().max_rect(spinner_rect));
        super::spinner(&mut slot, 14.0);
    }
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else if loading {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::NotAllowed)
    }
}

/// The pill family's two sanctioned sizes:
/// Badge for counts and Chip for interactive or label chips.
/// Every pill in the app is one of these two; radius is
/// height/2 everywhere in the family.
pub const BADGE_HEIGHT: f32 = 20.0;
/// Badge text size.
pub const BADGE_FONT: f32 = 12.0;
/// Badge horizontal padding, per side.
pub const BADGE_PAD_X: f32 = 6.0;
/// Chip height: the compact pass (owner, 1 Dec 2026) takes
/// the filter chip from a 32 px pill to 28 px, the height the
/// chat list's chip strip already reserves, carrying 14 px
/// text.
pub const CHIP_HEIGHT: f32 = 28.0;
/// Chip text size.
pub const CHIP_FONT: f32 = 14.0;
/// Chip horizontal padding, per side.
pub const CHIP_PAD_X: f32 = 12.0;

/// The measured size of one count badge at `scale` (the chat
/// row's pop animation scales the badge; every other caller
/// passes 1.0): the text at the badge font, the badge padding
/// per side, and at least as wide as it is tall, so a one-digit
/// count paints as a circle.
pub fn badge_size(ui: &egui::Ui, label: &str, scale: f32) -> Vec2 {
    let font = FontId::proportional(BADGE_FONT * scale);
    let text_w =
        ui.ctx().fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, Color32::WHITE).size().x);
    badge_size_for_text_w(text_w, scale)
}

/// The badge size for an already-measured label width: the
/// padding and the height floor scale once, with the text.
/// (The text arrives measured at the scaled font, so scaling
/// the summed width again would charge the padding twice and
/// widen a scaled badge past the label it paints.)
pub fn badge_size_for_text_w(text_w: f32, scale: f32) -> Vec2 {
    Vec2::new((text_w + 2.0 * BADGE_PAD_X * scale).max(BADGE_HEIGHT * scale), BADGE_HEIGHT * scale)
}

/// Paints one count badge centred at `center`, in the badge
/// token pair (the muted variant for muted chats). This is
/// the one badge component: the chat row's unread badge, the
/// rail count pill and the portrait tab pill all paint
/// through here, so the family's geometry cannot drift
/// between surfaces again.
pub fn paint_badge(
    painter: &egui::Painter,
    center: Pos2,
    label: &str,
    size: Vec2,
    t: Tokens,
    muted: bool,
    scale: f32,
) {
    let (fill, text) =
        if muted { crate::theme::muted_badge(t) } else { (rgb(t.badge_bg), rgb(t.badge_text)) };
    let brect = egui::Rect::from_center_size(center, size);
    painter.rect_filled(brect, CornerRadius::same((size.y / 2.0).round() as u8), fill);
    painter.text(
        brect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(BADGE_FONT * scale),
        text,
    );
}

/// Paints the mention badge: the badge family's circle form,
/// one badge diameter across with the "@" at the badge font,
/// in the same token pair as [`paint_badge`].
pub fn paint_mention_badge(painter: &egui::Painter, center: Pos2, t: Tokens) {
    painter.circle_filled(center, BADGE_HEIGHT / 2.0, rgb(t.badge_bg));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        "@",
        FontId::proportional(BADGE_FONT),
        rgb(t.badge_text),
    );
}

/// The center of a rail button's count badge. The pill is
/// anchored 7 px in from the button's top-right corner, then
/// pulled left by however much its width overflows the rail,
/// so its right edge stops 2 px short of the rail's right edge
/// instead of painting past it. A one-digit pill (20 px wide)
/// never moves; a "2K+" pill is about 33 px wide and ends
/// about half a px inside the limit in the 64 px rail; a
/// wider pill still crosses it and is pulled in. Before the
/// pull existed the overflow painted past the edge, where
/// the list panel painted over it and the count read as
/// cropped.
pub fn rail_badge_center(button: egui::Rect, size: Vec2, rail_right: f32) -> Pos2 {
    let anchored = button.right_top() + Vec2::new(-7.0, 7.0);
    let max_x = rail_right - 2.0 - size.x / 2.0;
    Pos2::new(anchored.x.min(max_x), anchored.y)
}

/// A navigation rail button: icon in a 40 px square with the
/// reference client's selected treatment (a filled circle
/// behind the icon: the native client's selected disc,
/// measured at 40 points in its 64 point rail), plus the one
/// badge language every surface shares: a numeric count pill
/// at the top-right anchor when `badge_count > 0`, a plain
/// accent dot at the same anchor when `dot` is set, and no
/// marker at all otherwise.
pub fn rail_button(
    ui: &mut egui::Ui,
    icon: crate::icons::Icon,
    label: &str,
    selected: bool,
    badge_count: u32,
    dot: bool,
    t: Tokens,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::click());
    let accent = rgb(t.accent);
    // The background actually behind the glyph, handed to the
    // icon painter so knocked-out details (the chats bubble's
    // lines) open onto the surface the user sees: the selected
    // circle's fill when selected, the rail's own fill at rest,
    // the hover or pressed wash while those run.
    let mut glyph_bg = rgb(t.bg_app);
    // The selection disc morphs: the seat springs in with a
    // small overshoot on the button gaining selection and
    // shrinks out on the one losing it, so the disc reads as
    // travelling between icons instead of teleporting. Hover
    // and press washes paint under it and crossfade on their
    // own springs.
    let seat = crate::anim::selection_factor(ui, ("rail_button", response.id), selected);
    let hov = crate::anim::hover_factor(ui, ("rail_button", response.id), response.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("rail_button", response.id),
        response.is_pointer_button_down_on(),
    );
    if !selected && (hov > 0.001 || press > 0.001) {
        let fill = super::wash_fill(
            t.bg_app,
            t.bg_panel_alt,
            core::theme::pressed_step(t.bg_panel_alt),
            hov,
            press,
        );
        glyph_bg = rgb(fill);
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.small), rgb(fill));
    }
    if seat > 0.001 {
        // The selected circle rests on the ladder's top rung
        // (the `bg_search` token) stepped a touch toward the
        // ink: on the dark scheme that lands at #343535, within
        // a step of the native circle sampled from the owner's
        // screenshots (#343636). Hover and press step the disc
        // itself, so the selected destination answers the
        // pointer instead of sitting inert under it.
        let rest = core::theme::mix(t.bg_search, t.text_primary, 0.03);
        let fill = if selected {
            super::wash_fill(
                rest,
                core::theme::hover_step(rest),
                core::theme::pressed_step(rest),
                hov,
                press,
            )
        } else {
            rest
        };
        if seat > 0.5 {
            glyph_bg = rgb(fill);
        }
        let base = rgb(fill);
        let disc = Color32::from_rgba_unmultiplied(
            base.r(),
            base.g(),
            base.b(),
            (seat.clamp(0.0, 1.0) * 255.0) as u8,
        );
        ui.painter().circle_filled(rect.center(), 20.0 * (0.55 + 0.45 * seat), disc);
    }
    let color = rgb(core::theme::mix(t.text_secondary, t.text_primary, seat.clamp(0.0, 1.0)));
    // The two-style language: the resting glyph is the outline
    // construction, the selected glyph is filled. Hover alone
    // never fills the glyph (the native rule, REPORT section
    // 2.1): an unselected item under the pointer keeps the
    // outline construction, with only the hover wash behind it.
    if seat > 0.5 {
        crate::icons::draw_filled(
            ui.painter(),
            icon,
            rect.center(),
            crate::icons::SIZE_TAB,
            color,
            glyph_bg,
        );
    } else {
        crate::icons::draw(
            ui.painter(),
            icon,
            rect.center(),
            crate::icons::SIZE_TAB,
            color,
            glyph_bg,
        );
    }
    if badge_count > 0 {
        // A count badge at the button's top-right, painted by
        // the shared badge component, anchored to sit on the
        // 40 px rail button.
        let label = core::filter::format_count(u64::from(badge_count));
        let size = badge_size(ui, &label, 1.0);
        let center = rail_badge_center(rect, size, ui.max_rect().right());
        paint_badge(ui.painter(), center, &label, size, t, false, 1.0);
    } else if dot {
        // The plain presence dot (Status with an unviewed
        // update): the accent disc at the same top-right
        // anchor the count pill uses.
        let size = Vec2::splat(10.0);
        let center = rail_badge_center(rect, size, ui.max_rect().right());
        ui.painter().circle_filled(center, 5.0, accent);
    }
    if response.has_focus() {
        ui.painter().circle_stroke(rect.center(), 19.25, Stroke::new(1.5_f32, rgb(t.accent)));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked()
}

pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool, t: Tokens) -> egui::Response {
    chip_impl(ui, label, selected, t, false)
}

/// [`chip`] bounded to the row it stands in: for a
/// non-scrolling surface where a long label must truncate
/// inside the panel instead of painting past its edge.
/// The plain [`chip`] keeps its measured width, which
/// scroll strips and flowing rows rely on: clamping there
/// shrinks later chips in the strip instead of letting
/// them scroll or wrap into view.
pub fn chip_bounded(ui: &mut egui::Ui, label: &str, selected: bool, t: Tokens) -> egui::Response {
    chip_impl(ui, label, selected, t, true)
}

fn chip_impl(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    t: Tokens,
    bounded: bool,
) -> egui::Response {
    // Hand-painted (like the shared menu rows) so hover and press
    // run through the animation helpers and crossfade smoothly
    // instead of snapping between widget states. Geometry is the
    // pill family's Chip size: the label plus the chip padding,
    // at the fixed chip height. The global button padding made
    // the filter row wide enough to wrap a label mid-word.
    // State fills are solid: a selected chip rests on the
    // pinned `chip_active` token (measured on the native dark
    // scheme at #103529; the light value is the family pale
    // green), hover is one step from the resting fill and
    // pressed one step the other way; unselected chips step
    // their panel-alt fill the same way.
    let font = FontId::proportional(CHIP_FONT);
    let text_size = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE).size());
    let natural_w = text_size.x + 2.0 * CHIP_PAD_X;
    let chip_w = if bounded { natural_w.min(ui.available_width()).max(0.0) } else { natural_w };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(chip_w, CHIP_HEIGHT), Sense::click());
    // The factor keys name the chip instance, not its label
    // or selection state: keying on `selected` seeded a fresh
    // resting factor on every toggle, and keying on the label
    // made same-labelled chips animate in lockstep.
    let hov = crate::anim::hover_factor(ui, ("chip", response.id), response.hovered());
    let press =
        crate::anim::press_factor(ui, ("chip", response.id), response.is_pointer_button_down_on());
    let fill = if selected {
        let rest = t.chip_active;
        let base = core::theme::mix(rest, core::theme::hover_step(rest), hov);
        rgb(core::theme::mix(base, core::theme::pressed_step(rest), press))
    } else {
        // The search rung, not panel-alt: panel-alt is
        // white in the light scheme, where an unselected
        // chip vanished into the white panel.
        let base = core::theme::mix(t.bg_search, core::theme::hover_step(t.bg_search), hov);
        rgb(core::theme::mix(base, core::theme::pressed_step(t.bg_search), press))
    };
    // True pill geometry: the radius derives from the chip
    // height, like every pill in the family. The pill dips
    // on the shared press scale around its center.
    let dip = press_dip(ui, ("chip", response.id), response.is_pointer_button_down_on());
    let prect = egui::Rect::from_center_size(rect.center(), rect.size() * dip);
    let radius = CornerRadius::same((prect.height() / 2.0).round() as u8);
    ui.painter().rect_filled(prect, radius, fill);
    if response.has_focus() {
        // The keyboard focus ring, the text fields' idiom
        // (1.5 px, inside the rect): the accent in both states,
        // since the selected chip's tinted fill leaves an
        // accent ring visible against it.
        let ring = t.accent;
        ui.painter().rect_stroke(
            prect,
            radius,
            Stroke::new(1.5_f32, rgb(ring)),
            egui::StrokeKind::Inside,
        );
    }
    // Selected chip text is the accent itself, the native
    // filter chip's green label on its tinted fill; mixing it
    // toward the primary tone washed it to a pale gray-green
    // no native surface uses.
    let text = if selected { t.accent } else { t.text_secondary };
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(CHIP_FONT * dip),
            color: rgb(text),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (rect.width() - 2.0 * CHIP_PAD_X).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, rgb(text));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, label.to_owned())
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The one chip row: chips laid out left to right at their
/// measured sizes, flowing onto a second row when the row is
/// full, so every chip is fully visible at any panel width.
/// A chip is never squeezed (each allocates its own measured
/// size), so a label cannot break mid-word: that was the
/// failure of the first wrapped row, whose chips were built
/// from the global button padding and shrank with the layout.
/// A scrolling strip instead kept the last chip clipped in
/// its resting state, with a fade and a chevron disc
/// advertising the continuation; flowing removes the clip
/// by construction, and the selected
/// chip needs no scrolling into view because it is never out
/// of view.
pub fn chip_flow_row(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        // The wrapped rows take the same gap as the chips in
        // a row, so the flow reads as one grid.
        ui.spacing_mut().item_spacing.y = ui.spacing().item_spacing.x;
        ui.horizontal_wrapped(add_contents);
    });
}

/// The one icon button: a square hit area with a circular hover
/// wash, a pressed step, the pointing hand and a tooltip. Chat list
/// headers, the composer, conversation headers and the connect
/// screen each hand-rolled this before; they all call this now.
pub fn icon_button(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    size: f32,
    tooltip: &str,
    fg: Option<Rgb>,
) -> egui::Response {
    // The search rung: panel-alt is white in the light
    // scheme, where the hover wash painted white on white
    // and the button gave no pointer feedback at all.
    icon_button_on(
        ui,
        t,
        icon,
        size,
        tooltip,
        fg,
        t.bg_search,
        core::theme::pressed_step(t.bg_search),
    )
}

/// [`icon_button`] with the hover and pressed fills named by
/// the caller: for buttons resting on a surface other than the
/// panel (an elevated card, a glass layer), where the panel
/// steps would be invisible against the resting fill.
#[allow(clippy::too_many_arguments)]
pub fn icon_button_on(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: crate::icons::Icon,
    size: f32,
    tooltip: &str,
    fg: Option<Rgb>,
    hover: Rgb,
    pressed: Rgb,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    // The wash crossfades through the shared hover and press
    // factors (HOVER and PRESS durations, Motion Off snaps), so
    // icon buttons ease like the rows instead of snapping
    // between hard fills. The resting surface under the button
    // is the caller's hover fill stepped back toward the panel;
    // mixing from the panel keeps the wash's endpoints exact.
    let hov = crate::anim::hover_factor(ui, ("icon_button", resp.id), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("icon_button", resp.id), resp.is_pointer_button_down_on());
    // The wash disc dips on the press scale; the glyph keeps
    // its snapped grid size, which a continuous scale would
    // step between grid stops. The surface actually behind
    // the glyph is handed to the icon painter so knocked-out
    // details open onto it: the panel at rest, the exact wash
    // fill while hover or press runs.
    let dip = press_dip(ui, ("icon_button", resp.id), resp.is_pointer_button_down_on());
    let mut glyph_bg = t.bg_panel;
    if press > 0.001 {
        let base = core::theme::mix(t.bg_panel, hover, hov);
        glyph_bg = core::theme::mix(base, pressed, press);
        ui.painter().circle_filled(rect.center(), size / 2.0 * dip, rgb(glyph_bg));
    } else if hov > 0.001 {
        glyph_bg = core::theme::mix(t.bg_panel, hover, hov);
        ui.painter().circle_filled(rect.center(), size / 2.0 * dip, rgb(glyph_bg));
    }
    // The glyph tone crossfades on the same hover factor as
    // the wash; snapping it on the hover edge while the wash
    // eased read as two different controls.
    let color = match fg {
        Some(c) => rgb(c),
        None => rgb(core::theme::mix(t.text_secondary, t.text_primary, hov)),
    };
    if resp.has_focus() {
        // The keyboard focus ring: the text fields' 1.5 px accent
        // ring, drawn as a circle just inside the wash disc so it
        // follows this button's own shape.
        ui.painter().circle_stroke(
            rect.center(),
            size / 2.0 - 0.75,
            Stroke::new(1.5_f32, rgb(t.accent)),
        );
    }
    crate::icons::draw(
        ui.painter(),
        icon,
        rect.center(),
        crate::icons::snap_size(size * 0.58),
        color,
        rgb(glyph_bg),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mirror of the app shell's rail width (`state::RAIL_WIDTH` in
    /// the app crate): the badge geometry takes the width as a
    /// parameter, and this test pins the fit against the production
    /// rail. Kept as a literal so ui-kit never reaches into app state.
    const RAIL_WIDTH: f32 = 64.0;
    use std::cell::RefCell;

    #[test]
    fn badge_size_scales_padding_and_floor_once() {
        // One digit at rest: the height floor, a circle.
        assert_eq!(badge_size_for_text_w(7.0, 1.0), Vec2::new(20.0, 20.0));
        // A wide label at rest: text plus both pads.
        assert_eq!(badge_size_for_text_w(22.0, 1.0), Vec2::new(34.0, 20.0));
        // Scaled: the text arrives already measured at the
        // scaled font (44 for the same label at 2x), so the
        // pads scale once beside it, never a second time
        // through the summed width.
        assert_eq!(badge_size_for_text_w(44.0, 2.0), Vec2::new(68.0, 40.0));
        assert_eq!(badge_size_for_text_w(14.0, 2.0), Vec2::new(40.0, 40.0));
    }

    /// The rail geometry the badge math is stated against: a
    /// 40 px button centred in the 64 px rail, so its rect
    /// starts 12 px in from the rail's left edge.
    fn rail_button_rect() -> egui::Rect {
        egui::Rect::from_min_size(Pos2::new(12.0, 14.0), Vec2::splat(40.0))
    }

    /// A long button or chip label in a narrow row clamps
    /// its pill to the row and truncates inside it.
    #[test]
    fn button_and_chip_labels_stay_inside_a_narrow_row() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let t = Tokens::dark();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(160.0, 120.0));
            let mut row_ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("button-chip-narrow"),
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            button(&mut row_ui, t, "A very long localized action label", Btn::Primary);
            chip_bounded(&mut row_ui, "A very long localized filter name", true, t);
        });
        out.textures_delta.clear();
        for clipped in &out.shapes {
            let bounds = clipped.shape.visual_bounding_rect();
            assert!(
                bounds.right() <= 160.5,
                "shape ends at {:.1}, past the row edge (160)",
                bounds.right()
            );
        }
    }

    #[test]
    fn rail_badge_center_keeps_a_one_digit_pill_on_the_anchor() {
        // The historical anchor: 7 px in from the button's
        // top-right corner. A 20 px pill ends at 55, inside the
        // rail, so the clamp must not move it at all.
        let center = rail_badge_center(rail_button_rect(), Vec2::new(20.0, 20.0), 64.0);
        assert_eq!(center, Pos2::new(45.0, 21.0));
    }

    #[test]
    fn rail_badge_center_pulls_a_wide_pill_inside_the_rail() {
        for width in [25.0, 33.0, 40.0, 52.0] {
            let size = Vec2::new(width, BADGE_HEIGHT);
            let center = rail_badge_center(rail_button_rect(), size, 64.0);
            assert!(
                center.x + size.x / 2.0 <= 62.0 + f32::EPSILON,
                "a {width} px pill ends at {}",
                center.x + size.x / 2.0
            );
        }
        // The "2K+" case at its measured width, against a
        // narrower 60 px rail: pulled left from the 45 px
        // anchor so the pill ends exactly at the 2 px inset.
        let center = rail_badge_center(rail_button_rect(), Vec2::new(33.0, BADGE_HEIGHT), 60.0);
        assert!((center.x - 41.5).abs() < f32::EPSILON);
    }

    /// With the production fonts installed, the widest
    /// realistic badge labels must end inside the rail, and
    /// the one-digit control must sit exactly on the
    /// historical anchor (the clamp is a no-op for it).
    #[test]
    fn rail_badge_fits_the_rail_at_real_font_metrics() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let measured: RefCell<Vec<(String, Vec2, Pos2)>> = RefCell::new(Vec::new());
        let mut frame_out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = rail_button_rect();
                for label in ["9", "19", "99+", "999", "2K+", "12K+"] {
                    let size = badge_size(ui, label, 1.0);
                    let center = rail_badge_center(rect, size, RAIL_WIDTH);
                    measured.borrow_mut().push((label.to_owned(), size, center));
                }
            });
        });
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        frame_out.textures_delta.clear();
        let measured = measured.borrow();
        assert_eq!(measured.len(), 6);
        for (label, size, center) in measured.iter() {
            println!("rail badge {label}: size {size:?}, center {center:?}");
            assert!(
                center.x + size.x / 2.0 <= RAIL_WIDTH - 2.0 + 0.01,
                "badge {label} ends at {} with the rail edge at {}",
                center.x + size.x / 2.0,
                RAIL_WIDTH
            );
        }
        // The one-digit control never moved.
        let (_, _, center) = &measured[0];
        assert_eq!(*center, rail_button_rect().right_top() + Vec2::new(-7.0, 7.0));
    }

    /// The quiet outline rests on the dialog surface and
    /// the secondary on a rung that separates from it, in
    /// both schemes: before, the quiet pill painted the
    /// dark panel rung as an inset on dark dialogs and the
    /// secondary painted white on white in the light
    /// scheme, an orphan label with no pill around it.
    #[test]
    fn quiet_and_secondary_pills_read_in_both_schemes() {
        for t in [Tokens::dark(), Tokens::light()] {
            let popup = if t.is_light() { t.bg_panel } else { t.bg_app };
            let (quiet_fill, _, _, quiet_stroke, _, _) = button_palette(t, Btn::Quiet);
            assert_eq!(quiet_fill, popup, "quiet rests on the dialog surface");
            assert_ne!(quiet_stroke, Stroke::NONE, "the hairline carries the quiet shape");
            let (secondary_fill, hover, pressed, _, _, _) = button_palette(t, Btn::Secondary);
            assert_ne!(secondary_fill, popup, "secondary separates from the dialog");
            assert_ne!(secondary_fill, t.bg_panel, "secondary separates from the panel");
            assert_ne!(hover, secondary_fill);
            assert_ne!(pressed, secondary_fill);
        }
    }

    /// Two chips with the same label are separate controls:
    /// hovering the first must not wash the second. The atom
    /// keyed its hover and press springs by label, so every
    /// same-labelled control on a surface (two Cancel
    /// buttons, two identical filter chips) animated in
    /// lockstep; the springs now key by response id, the
    /// per-instance identity anim.rs requires.
    #[test]
    fn same_label_chips_hover_independently() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::motion::set_enabled(&ctx, false);
        let t = core::theme::Tokens::dark();
        // Pointer parked over where the first chip lands
        // (top-left of the panel, inside its 28 pt height).
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            events: vec![egui::Event::PointerMoved(Pos2::new(30.0, 22.0))],
            ..Default::default()
        };
        let mut fills = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    chip(ui, "All", false, t);
                    chip(ui, "All", false, t);
                });
            });
            out.textures_delta.clear();
            fills = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect) if (rect.rect.height() - CHIP_HEIGHT).abs() < 0.5 => {
                        Some(rect.fill)
                    }
                    _ => None,
                })
                .collect();
        }
        assert_eq!(fills.len(), 2, "both chips paint a pill: {fills:?}");
        assert_ne!(fills[0], fills[1], "hovering one same-label chip washed both");
        assert_eq!(fills[1], rgb(t.bg_search), "the unhovered chip rests on its fill");
    }

    /// The button label sits at the native 14 pt with 16 pt
    /// of padding per side, and `button_width` measures the
    /// same geometry the button allocates, so rows that
    /// budget with it never under-measure.
    #[test]
    fn button_width_matches_the_allocated_geometry() {
        assert_eq!(BUTTON_HEIGHT, 40.0);
        assert_eq!(BUTTON_FONT, 14.0);
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let measured: RefCell<(f32, f32)> = RefCell::new((0.0, 0.0));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let w = button_width(ui, "Log out");
                let resp = button(ui, core::theme::Tokens::dark(), "Log out", Btn::Primary);
                *measured.borrow_mut() = (w, resp.rect.width());
                assert_eq!(resp.rect.height(), BUTTON_HEIGHT);
            });
        });
        out.textures_delta.clear();
        let (w, allocated) = *measured.borrow();
        assert!((w - allocated).abs() < 0.5, "button_width {w} vs allocated {allocated}");
    }
}
