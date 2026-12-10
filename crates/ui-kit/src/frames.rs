//! The floating-surface frames and shadows: the one geometry
//! every popup, menu, dialog, bottom sheet and drawer wears,
//! split from `theme` so the frame family has a single home
//! and cannot drift into per-surface dialects. Re-exported
//! through `theme`, so call sites keep one import path.

use core::theme::Tokens;
use egui::{self, Color32, Stroke};

use crate::theme::{
    glass_fill, glass_panel_fill, hairline, rgb, DRAWER_INSET_X, DRAWER_INSET_Y, MENU_PAD_Y,
    POPOVER_PADDING,
};

/// The floating-surface shadow: menus, popovers, modals,
/// banners, the call card, the portrait bar. Resting surfaces
/// carry no shadow at all (see [`card_shadow`]); floating
/// surfaces keep this soft shadow because they sit over live
/// content, which is also WA's split.
pub fn overlay_shadow(_t: Tokens) -> egui::Shadow {
    // The native dropdown shadow is two layers over the
    // shadow tint (11, 20, 26): 0 2px 5px at 26 percent and
    // 0 2px 10px at 16 percent. egui paints one shadow, so
    // the frame carries the deeper layer's offset and blur
    // at the first layer's alpha (0.26 * 255 = 66), the same
    // in both schemes, as the native shadow does not follow
    // the scheme.
    egui::Shadow {
        offset: [0, 2],
        blur: 10,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(11, 20, 26, 66),
    }
}

/// The card shadow: none. WA Web is flat: resting
/// cards separate by the color ladder alone, with no
/// under-shadow and no top-edge hairline.
pub fn card_shadow(_t: Tokens) -> egui::Shadow {
    egui::Shadow::default()
}

/// The depth under a message bubble: the native thin
/// bottom edge, a one-point drop and blur (WA Web's
/// 0 1px 0.5px at 13 percent in light; the same geometry
/// at a black alpha that reads on the dark ground).
pub fn bubble_shadow(t: Tokens) -> egui::Shadow {
    if t.is_light() {
        egui::Shadow {
            offset: [0, 1],
            blur: 1,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(11, 20, 26, 33),
        }
    } else {
        egui::Shadow {
            offset: [0, 1],
            blur: 1,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(11, 20, 26, 72),
        }
    }
}

/// The modal shadow tier: the deepest of the three shadow tiers
/// (bubble, float, modal). A modal sits over a dimmed app, so its
/// drop is long and soft in both schemes and never degrades to
/// the card shadow; the dim does the separating and the shadow
/// grounds the sheet.
pub fn modal_shadow(_t: Tokens) -> egui::Shadow {
    // The native modal elevation: 0 12px 28px at the
    // shadow-2 alpha (20 percent, 51 of 255), over the
    // tinted backdrop that does the separating. One shadow
    // in egui, so the shallower 0 2px 4px companion layer
    // and the inset hairline fold into this layer and the
    // frame's border stroke.
    egui::Shadow {
        offset: [0, 12],
        blur: 28,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(11, 20, 26, 51),
    }
}

/// A ready-made stacked-panel frame: the solid elevated fill
/// with the native hairline edge and the overlay shadow. The
/// edge is what separates a popup from a same-tone ground in
/// the light scheme; a truly flat fill reads as unreadable
/// (owner report). Used by every
/// surface that floats over the message stream; centered modals
/// keep [`glass_frame`] (a dim sits behind them).
pub fn glass_panel_frame(t: Tokens, radius: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(glass_panel_fill(t))
        .corner_radius(egui::CornerRadius::same(radius))
        .stroke(Stroke::new(1.0, hairline(t)))
        .shadow(glass_shadow(t))
}

/// The one padded popup frame: the stacked-panel fill at
/// the panel radius with the shared overlay shadow and the
/// native popover padding (16 pt on both axes). Padded
/// popups (pickers, filter popovers, mention lists) frame
/// through here; row menus keep [`menu_frame`], whose rows
/// carry their own insets, and centered dialogs keep
/// [`dialog_frame`].
pub fn popup_frame(t: Tokens) -> egui::Frame {
    glass_panel_frame(t, t.radius.panel)
        .inner_margin(egui::Margin::symmetric(POPOVER_PADDING, POPOVER_PADDING))
}

/// The one menu frame: the stacked-panel fill at the panel
/// radius with the shared overlay shadow and the native
/// menu padding, 8 pt above the first row and below the
/// last and none at the sides, so rows span the full menu
/// width. Every anchored and
/// stock row menu frames through here; the chat-row context
/// menu keeps its measured 9 pt vertical padding over this
/// same frame.
pub fn menu_frame(t: Tokens) -> egui::Frame {
    glass_panel_frame(t, t.radius.panel).inner_margin(egui::Margin::symmetric(0, MENU_PAD_Y))
}

/// The bottom-sheet frame: the stacked-panel fill at the
/// bottom-sheet radius (the panel/dialog midpoint, 24 pt
/// native) with the modal shadow and the popover padding.
/// Sheets anchored to the bottom edge frame through here,
/// never through the dialog frame's 32 pt radius.
pub fn bottom_sheet_frame(t: Tokens) -> egui::Frame {
    let radius = ((u16::from(t.radius.panel) + u16::from(t.radius.dialog)) / 2) as u8;
    glass_panel_frame(t, radius)
        .shadow(modal_shadow(t))
        .inner_margin(egui::Margin::symmetric(POPOVER_PADDING, POPOVER_PADDING))
}

/// The drawer frame: the info dock as a real column (or its
/// narrow-window overlay) is square, shadowless and
/// borderless on the panel fill, separated from the
/// conversation by its left seam alone. The content inset
/// is the shared drawer inset both placements paint.
pub fn drawer_frame(t: Tokens) -> egui::Frame {
    egui::Frame::new()
        .fill(rgb(t.bg_panel))
        .corner_radius(egui::CornerRadius::ZERO)
        .inner_margin(egui::Margin::symmetric(DRAWER_INSET_X, DRAWER_INSET_Y))
}

/// The centered-dialog frame (the confirmation modal is the
/// exemplar): the stacked-panel fill at the WDS dialog radius
/// (32) with the modal shadow and 24 pt inner
/// padding on both axes, the native dialog's content inset.
/// Menus and popovers keep [`popup_frame`]; only centered
/// dialogs frame through here.
pub fn dialog_frame(t: Tokens) -> egui::Frame {
    glass_panel_frame(t, t.radius.dialog)
        .shadow(modal_shadow(t))
        .inner_margin(egui::Margin::symmetric(24, 24))
}

/// The floating-surface shadow: deeper than a card's (menus
/// float over live content and must separate at a glance) and
/// stretched a little longer and softer, so floating surfaces
/// feel suspended rather than pasted.
pub fn glass_shadow(t: Tokens) -> egui::Shadow {
    overlay_shadow(t)
}

/// A ready-made floating frame: solid fill, the native
/// hairline edge, the one overlay shadow, the given corner
/// radius.
pub fn glass_frame(t: Tokens, radius: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(glass_fill(t))
        .corner_radius(egui::CornerRadius::same(radius))
        .stroke(Stroke::new(1.0, hairline(t)))
        .shadow(modal_shadow(t))
}
