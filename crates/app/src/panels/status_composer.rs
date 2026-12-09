//! The full-screen status composer's free helpers and
//! palette/font tables; the stage and sheet methods live
//! on `App` in `panels/status.rs` (the frozen impl-App
//! file for this domain). In the WA Web shape:
//! a coloured stage for a text status (close at top left;
//! emoji, Aa font and palette at top right; the centred
//! "Type a status" field; the audience pill bottom left;
//! the green send FAB bottom right), the same stage in
//! black for a staged photo or video with its caption pill,
//! the emoji picker sheet (search plus category tabs), the
//! Status privacy sheet the audience pill opens (radio
//! audiences plus the Instagram story toggle), and that
//! sheet's contact picker (selected chips, checkbox rows,
//! footer with the green confirm FAB). Every control is
//! wired: palette and Aa ride the post command, emoji
//! insert into the draft, the audience writes the account
//! status-privacy record through the same setters the
//! panel page uses, and send posts through
//! `App::post_my_status`.

use eframe::egui::{self, FontId, Pos2, Sense, Vec2};

/// The text stage palette, in cycle order: the house green
/// first (the colour a text status wore before the palette
/// existed), then the WA Web family.
pub(crate) const COMPOSER_BG_ARGB: [u32; 8] = [
    0xFF00_A884,
    0xFF02_7EB5,
    0xFF8E_24AA,
    0xFFE6_5100,
    0xFFC2_185B,
    0xFFB7_1C1C,
    0xFF00_695C,
    0xFF37_474F,
];

/// The Aa cycle's protocol font values (extended-text
/// FontType numbering): system, system bold, script,
/// courier bold.
pub(crate) const COMPOSER_FONTS: [u8; 4] = [0, 3, 2, 7];

/// The ARGB word one palette index posts with.
pub(crate) fn composer_bg_argb(index: usize) -> u32 {
    COMPOSER_BG_ARGB[index % COMPOSER_BG_ARGB.len()]
}

/// The protocol font value one Aa index posts with.
pub(crate) fn composer_font_value(index: usize) -> u8 {
    COMPOSER_FONTS[index % COMPOSER_FONTS.len()]
}

/// The stage font one Aa index previews with: the bundled
/// families nearest the protocol fonts (bold, oblique for
/// the script, monospace for the courier).
pub(crate) fn composer_font_id(index: usize, size: f32) -> FontId {
    match composer_font_value(index) {
        3 => crate::theme::semibold(size),
        2 => FontId::new(size, egui::FontFamily::Name("oblique".into())),
        7 => FontId::monospace(size),
        _ => FontId::proportional(size),
    }
}

pub(crate) fn argb_color(argb: u32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
    )
}

/// One white stage icon button: a 44 pt hit disc, a soft
/// white hover wash, the glyph centred. Returns the click.
pub(crate) fn stage_icon_button(
    ui: &mut egui::Ui,
    id: &str,
    center: Pos2,
    icon: crate::icons::Icon,
    label: &str,
) -> bool {
    let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
    let resp = ui.interact(rect, egui::Id::unique(("status_composer_btn", id)), Sense::click());
    if resp.hovered() {
        ui.painter().circle_filled(
            center,
            20.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36),
        );
    }
    crate::icons::draw(
        ui.painter(),
        icon,
        center,
        crate::icons::SIZE_CONTROL,
        egui::Color32::WHITE,
        egui::Color32::TRANSPARENT,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned())
    });
    if resp.has_focus() {
        ui.painter().circle_stroke(
            center,
            20.0,
            egui::Stroke::new(1.5, egui::Color32::WHITE),
        );
    }
    let resp = resp.on_hover_text(label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The audience pill's label: the mode's own name, with the
/// list size for a list audience.
pub(crate) fn audience_pill_label(mode: &str, count: usize) -> String {
    match mode {
        "except" => format!("{} ({count})", crate::i18n::t("privacy.status_except")),
        "share_with" => format!("{} ({count})", crate::i18n::t("privacy.status_share_with")),
        "close_friends" => crate::i18n::t("privacy.status_close_friends"),
        _ => crate::i18n::t("privacy.status_contacts"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_and_font_cycles_wrap() {
        assert_eq!(composer_bg_argb(0), 0xFF00_A884);
        assert_eq!(composer_bg_argb(COMPOSER_BG_ARGB.len()), composer_bg_argb(0));
        assert_eq!(composer_font_value(0), 0);
        assert_eq!(composer_font_value(COMPOSER_FONTS.len()), 0);
        let fonts: Vec<u8> = (0..COMPOSER_FONTS.len()).map(composer_font_value).collect();
        assert_eq!(fonts, vec![0, 3, 2, 7]);
    }
}
