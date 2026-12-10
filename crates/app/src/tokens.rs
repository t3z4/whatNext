//! Design tokens, app side: the single import surface code
//! uses for UI structure values (wave 0.5.0, T1 / ).
//!
//! Everything from [`ui_kit::tokens`] is re-exported here (palette,
//! radii, spacing, type ladder, motion, icon sizes), plus the
//! per-surface groups below. Each group pins the exact shipped
//! values of one settled surface; a value's comment states its
//! provenance (WDS step / measured native / shipped, parity
//! UNVERIFIED where the P7 audit says so). Migration is
//! literal-for-literal: no numeric value changes in this lane.
//!
//! Values that already had a named home stay there and are NOT
//! duplicated here: the layout widths (`state::layout`,
//! `RAIL_WIDTH` 64 / `LIST_PANEL_WIDTH` 440), the bubble metrics
//! (`bubble::BUBBLE_RADIUS` 12, pinned `== RADIUS_SMALL` by
//! test), the status card radius (`panels::status`,
//! `STATUS_CARD_RADIUS` 16.0), and the connect shell palette and
//! card geometry (`connect_shell::CARD`, `CARD_RADIUS` 24,
//! `CARD_PAD_*`, `FORM_W`). Those homes are the token; this module
//! only gathers the still-scattered tail.

pub use ui_kit::tokens::*;

/// Media viewer (`shell/viewer.rs`, `shell/viewer_helpers.rs`):
/// the fixed dark stage (WhatsApp viewer convention). Its greys
/// do not come from the theme tokens; they are named once here.
/// `viewer_helpers.rs` re-exports the palette so existing
/// import paths keep working.
pub mod viewer {
    use egui::Color32;

    /// The stage backdrop: near-black at 242 alpha.
    pub(crate) fn viewer_backdrop() -> Color32 {
        Color32::from_rgba_unmultiplied_const(8, 10, 12, 242)
    }

    /// Primary text on the viewer stage.
    pub const VIEWER_TEXT: Color32 = Color32::from_rgb(234, 238, 241);

    /// Secondary text on the viewer stage.
    pub const VIEWER_TEXT_SECONDARY: Color32 = Color32::from_rgb(200, 208, 214);

    /// Starred-state glyph (amber).
    pub const STAR_GLYPH: Color32 = Color32::from_rgb(255, 199, 64);

    /// Sender name and caption text (15 pt, shipped; off the
    /// WDS ladder, parity UNVERIFIED).
    pub const CAPTION_SIZE: f32 = 15.0;
    /// Overflow menu row labels (13 pt, shipped; off-ladder).
    pub const ROW_LABEL_SIZE: f32 = 13.0;
    /// Viewer icon buttons (22 pt; off the icon grid, which
    /// steps 20 then 32, so the stage buttons are drawn, not
    /// snapped).
    pub const ICON_SIZE: f32 = 22.0;
    /// Icon-button hover wash disc radius (20 pt; the wash is
    /// a 40 pt disc behind a 22 pt glyph).
    pub const WASH_RADIUS: f32 = 20.0;
    /// Icon-button hover wash (white at 22 alpha).
    pub const WASH: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 22);
    /// Caption text on the dark stage.
    pub const CAPTION_TEXT: Color32 = Color32::from_rgb(230, 235, 240);
    /// Caption code-block background on the dark stage.
    pub const CAPTION_CODE_BG: Color32 = Color32::from_rgb(38, 42, 46);
    /// Overflow menu fill (same triple as the code background,
    /// a different surface: the menu sheet).
    pub const OVERFLOW_MENU_FILL: Color32 = Color32::from_rgb(38, 42, 46);
    /// Overflow menu row hover wash (white at 14 alpha).
    pub const OVERFLOW_ROW_HOVER: Color32 =
        Color32::from_rgba_unmultiplied_const(255, 255, 255, 14);
    /// Seek-bar track (white at 60 alpha).
    pub const SEEK_TRACK: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 60);
    /// The video control bar backdrop inside the frame.
    pub const CONTROL_BAR: Color32 = Color32::from_black_alpha(140);
    /// The hairline under the viewer's top bar band.
    pub const BAR_HAIRLINE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 18);
}

/// Status viewer (`panels/status.rs`): the feed, the stage, the
/// privacy sheet. The card radius (`STATUS_CARD_RADIUS` 16.0)
/// stays in `panels::status`.
pub mod status {
    use egui::Color32;

    /// Add-status badge disc: near-white, measured native
    /// (#FAFAFA).
    pub const ADD_BADGE_DISC: Color32 = Color32::from_rgb(250, 250, 250);
    /// Add-status badge glyph: near-black, measured native.
    pub const ADD_BADGE_GLYPH: Color32 = Color32::from_rgb(18, 18, 18);
    /// Close-friends heart glyph: the WDS purple (#C15ADD).
    pub const CLOSE_FRIENDS_PURPLE: Color32 = Color32::from_rgb(0xC1, 0x5A, 0xDD);
    /// Privacy pill radius (14 pt; the pill is 28 pt tall).
    #[allow(dead_code)]
    pub const PRIVACY_PILL_RADIUS: u8 = 14;
    /// Card scrim alpha (black at 110 over a photo cover).
    pub const SCRIM_ALPHA: u8 = 110;
    /// Meta text (13 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.0;
    /// Feed row titles (17 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 17.0;
    /// Section headings (19 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 19.0;
    /// Stage text-post size (23 pt, shipped; off-ladder).
    pub const STAGE_TEXT_SIZE: f32 = 23.0;
    /// Status text-preview size (15 pt, shipped; off-ladder).
    pub const PREVIEW_SIZE: f32 = 15.0;
    /// Share-circle label size (12.5 pt, shipped; off-ladder).
    pub const SHARE_OVAL_LABEL_SIZE: f32 = 12.5;
    /// Composer sheet title (15 pt, shipped; off-ladder).
    #[allow(dead_code)]
    pub const COMPOSER_TITLE_SIZE: f32 = 15.0;
    /// Viewers sheet fill (26,26,26).
    pub const VIEWERS_SHEET_FILL: Color32 = Color32::from_rgb(26, 26, 26);
    /// Stage fill behind failed / unloaded media (32,32,32).
    pub const STAGE_FILL: Color32 = Color32::from_rgb(32, 32, 32);
    /// Viewer header glyph tone (white).
    pub const VIEWER_GLYPH: core::theme::Rgb = core::theme::Rgb(255, 255, 255);
    /// Viewer header menu fill (26,26,26).
    pub const VIEWER_MENU_FILL: core::theme::Rgb = core::theme::Rgb(26, 26, 26);
    /// Viewer header menu hover fill (45,45,45).
    pub const VIEWER_MENU_HOVER: core::theme::Rgb = core::theme::Rgb(45, 45, 45);
    /// Progress segment track (white at 60 alpha).
    pub const SEGMENT_TRACK: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 60);
    /// Composer tool hover wash (white at 36 alpha).
    pub const TOOL_HOVER_WASH: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 36);
    /// Composer stage notice pill fill (black at 170).
    pub const NOTICE_FILL: Color32 = Color32::from_black_alpha(170);
    /// Composer stage notice pill radius (17 pt; the pill is
    /// 34 pt tall).
    pub const NOTICE_RADIUS: u8 = 17;
    /// Video play disc over the staged media (black at 140).
    pub const PLAY_DISC: Color32 = Color32::from_black_alpha(140);
    /// Text-composer hint ink (white at 200 alpha).
    pub const COMPOSER_HINT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 200);
    /// Caption pill radius (23 pt; the pill is 46 pt tall).
    pub const CAPTION_PILL_RADIUS: u8 = 23;
    /// Caption pill and staged-file chip fill (black at 150).
    pub const CAPTION_FILL: Color32 = Color32::from_black_alpha(150);
    /// Caption hint ink (white at 170 alpha).
    pub const CAPTION_HINT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 170);
    /// Audience pill radius (20 pt; the pill is 40 pt tall).
    pub const AUDIENCE_PILL_RADIUS: u8 = 20;
    /// Privacy sheet dim (black at 120).
    pub const SHEET_DIM: Color32 = Color32::from_black_alpha(120);
    /// Emoji tab glyphs in the audience picker (19 pt,
    /// shipped; off-ladder).
    pub const EMOJI_TAB_SIZE: f32 = 19.0;
    /// Audience picker name chips: radius (17 pt; the chip is
    /// 34 pt tall).
    pub const NAME_CHIP_RADIUS: u8 = 17;

    /// The stage scrim: near-black (10,10,10) at 235 times the
    /// stage phase `p`, the dim behind the viewer chrome.
    pub(crate) fn stage_scrim(p: f32) -> Color32 {
        Color32::from_rgba_unmultiplied_const(10, 10, 10, (235.0 * p) as u8)
    }
}

/// QR login (`connect.rs`, `connect_shell.rs`): the WA Web link
/// page shell. The shell palette and card geometry stay in
/// `connect_shell.rs` (`CARD`, `CARD_RADIUS` 24, `CARD_PAD_*`,
/// `FORM_W`); these are the remaining scattered values.
pub mod connect {
    use egui::{Color32, Shadow};

    /// Field pill radius (26 pt; the fields are 52 pt tall).
    pub const FIELD_RADIUS: u8 = 26;
    /// Field height (52 pt; pairs with `FIELD_W` in
    /// `connect.rs`).
    pub const FIELD_H: f32 = 52.0;
    /// Page title (30 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 30.0;
    /// Phone form heading (27 pt, shipped; off-ladder).
    pub const PHONE_TITLE_SIZE: f32 = 27.0;
    /// Country flag glyph in the selector (20 pt).
    pub const FLAG_SIZE: f32 = 20.0;
    /// Country flag glyph in the picker rows (19 pt, shipped;
    /// off-ladder).
    pub const PICKER_FLAG_SIZE: f32 = 19.0;
    /// Dial-code prefix and number field text (15.5 pt, shipped;
    /// off-ladder).
    pub const PREFIX_SIZE: f32 = 15.5;
    /// Account picker row label (15 pt, shipped; off-ladder).
    pub const ROW_LABEL_SIZE: f32 = 15.0;
    /// Notice titles: demo / logged-out / error / code-on-phone
    /// sheets (15 pt, shipped; off-ladder).
    pub const NOTICE_TITLE_SIZE: f32 = 15.0;
    /// Pair-code tiles (23 pt, shipped; off-ladder).
    pub const TILE_SIZE: f32 = 23.0;
    /// Phone form subtitle (14.5 pt, shipped; off-ladder).
    pub const SUBTITLE_SIZE: f32 = 14.5;
    /// Truncated country name in the picker (15 pt, shipped;
    /// off-ladder).
    pub const PICKER_NAME_SIZE: f32 = 15.0;
    /// Primary button label (15 pt, the native page's label
    /// size, not the app button's 12 pt).
    pub const BUTTON_LABEL_SIZE: f32 = 15.0;
    /// "whatNext" wordmark (19 pt semibold, shipped;
    /// off-ladder).
    pub const WORDMARK_SIZE: f32 = 19.0;
    /// Step list text (16.5 pt, shipped; off-ladder).
    pub const STEP_SIZE: f32 = 16.5;
    /// Step disc numbers (14.5 pt, shipped; off-ladder).
    pub const STEP_NUM_SIZE: f32 = 14.5;
    /// Footer line under the card (15 pt, shipped; off-ladder).
    pub const FOOTER_LINE_SIZE: f32 = 15.0;
    /// Terms line (12.5 pt, shipped; off-ladder).
    pub const TERMS_SIZE: f32 = 12.5;
    /// Footnote line (11.5 pt, shipped; off-ladder).
    pub const FOOTNOTE_SIZE: f32 = 11.5;
    /// Waiting-for-code notice under the pair-code loading
    /// (14 pt, shipped; off-ladder).
    pub const WAITING_CODE_SIZE: f32 = 14.0;
    /// Passkey notice meta (11 pt, shipped; off-ladder).
    pub const PASSKEY_META_SIZE: f32 = 11.0;
    /// Demo entry text action in the card footer (13 pt,
    /// shipped; off-ladder).
    pub const DEMO_ENTRY_SIZE: f32 = 13.0;
    /// Card shadow: offset [0, 2], blur 16, the link page's own
    /// tinted shadow color (17,27,33 at 20 alpha), deeper than
    /// the shared overlay shadow.
    pub const CARD_SHADOW: Shadow = Shadow {
        offset: [0, 2],
        blur: 16,
        spread: 0,
        color: Color32::from_rgba_unmultiplied_const(17, 27, 33, 20),
    };
}

/// Channel dock (`panels/channels.rs`).
pub mod channels {
    /// Outline button radius (21 pt; the button is 42 pt tall).
    pub const OUTLINE_BUTTON_RADIUS: u8 = 21;
    /// Outline button label (14.5 pt, shipped; off-ladder).
    pub const OUTLINE_BUTTON_LABEL_SIZE: f32 = 14.5;
    /// Section headings (19 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 19.0;
    /// Emoji picker button glyphs (19 pt).
    pub const EMOJI_SIZE: f32 = 19.0;
}

/// Community home (`panels/communities.rs`, `community_query.rs`).
pub mod community {
    /// Body and link text (14.5 pt, shipped; off-ladder).
    pub const BODY_SIZE: f32 = 14.5;
    /// Meta text (13.5 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.5;
    /// Caption text (12.5 pt, shipped; off-ladder).
    pub const CAPTION_SIZE: f32 = 12.5;
    /// Row titles (17 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 17.0;
    /// Section headings (19 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 19.0;
    /// Empty-state title (20 pt, shipped; off-ladder).
    pub const EMPTY_TITLE_SIZE: f32 = 20.0;
    /// Community row names (15 pt, shipped; off-ladder).
    pub const ROW_NAME_SIZE: f32 = 15.0;
}

/// Chat list (`chatlist/*`).
pub mod chatlist {
    use egui::Color32;

    /// Row titles (17 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 17.0;
    /// Header kebab menu width (220 pt): the shared panel
    /// menu width every panel kebab in the app uses, named
    /// here rather than claimed as a measured native value
    /// .
    pub const KEBAB_MENU_WIDTH: f32 = 220.0;
    /// Lock-gate heading (19 pt, shipped; off-ladder).
    #[allow(dead_code)]
    pub const HEADING_SIZE: f32 = 19.0;
    /// List row titles in pickers (15 pt, shipped; off-ladder).
    pub const ROW_SIZE: f32 = 15.0;
    /// Filtered-list title (15 pt, shipped; off-ladder).
    pub const FILTERED_TITLE_SIZE: f32 = 15.0;
    /// Lists intro title (20 pt, shipped; off-ladder).
    pub const INTRO_TITLE_SIZE: f32 = 20.0;
    /// Meta text (13 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.0;
    /// Emoji picker button glyphs (19 pt).
    pub const EMOJI_SIZE: f32 = 19.0;
    /// Glyph on a community composite avatar disc (white at
    /// 235 alpha).
    pub const AVATAR_GLYPH: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 235);
}

/// Attach menu (`rich_ui/menus.rs`): the native
/// attach rows carry one coloured disc each, a white glyph
/// on the option's own colour. The colours were sampled from
/// a real WhatsApp attach sheet (annulus sampling around
/// each disc centre; JPEG, so +/- a few units): Document
/// #7F66FF, Photos & videos #B758E6, Camera #E82B6D, Audio
/// #E45D30, Contact #0290D0, Poll #02988C, Event #E82B6D,
/// Location #1D9950. The hue family is corroborated by
/// three further independent screenshots; the exact disc
/// diameter (24 pt, fitting the 32 pt menu row) is a fit
/// choice, parity UNVERIFIED.
pub mod attach {
    use core::theme::Rgb;

    /// Document row disc (violet).
    pub const DOCUMENT_DISC: Rgb = Rgb(0x7F, 0x66, 0xFF);
    /// Photos & videos row disc (purple).
    pub const PHOTOS_DISC: Rgb = Rgb(0xB7, 0x58, 0xE6);
    /// Camera row disc (pink).
    pub const CAMERA_DISC: Rgb = Rgb(0xE8, 0x2B, 0x6D);
    /// Audio row disc (orange).
    pub const AUDIO_DISC: Rgb = Rgb(0xE4, 0x5D, 0x30);
    /// Contact row disc (blue).
    pub const CONTACT_DISC: Rgb = Rgb(0x02, 0x90, 0xD0);
    /// Poll row disc (teal).
    pub const POLL_DISC: Rgb = Rgb(0x02, 0x98, 0x8C);
    /// Event row disc (pink, same as Camera).
    pub const EVENT_DISC: Rgb = Rgb(0xE8, 0x2B, 0x6D);
    /// Location row disc (green).
    pub const LOCATION_DISC: Rgb = Rgb(0x1D, 0x99, 0x50);
    /// The gap between the menu's bottom edge and the
    /// measured composer stack's top (12 pt): the menu is
    /// bottom-pivoted on that edge, so an expanded composer
    /// pushes it up instead of sliding under it.
    pub const MENU_COMPOSER_GAP: f32 = 12.0;
}

/// Emoji/sticker picker (`rich_ui/pickers.rs`):
/// the icon tab row along the panel bottom.
pub mod pickers {
    /// Tab icon hit square (36 pt; the glyph reads at the
    /// SIZE_TAB grid value).
    pub const TAB_BUTTON_SIZE: f32 = 36.0;
}

/// Media bubbles and attach overlay: the scrims painted
/// over photos so glyphs and timestamps stay legible.
/// Fixed dark scrims by design (they sit on arbitrary
/// photo content, not on a theme surface).
pub mod media {
    use egui::Color32;

    /// Play / affordance disc over media (black at 150).
    pub const DISC_SCRIM: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 150);
    /// Stronger disc scrim (black at 160).
    pub const DISC_SCRIM_STRONG: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 160);
    /// Timestamp pill over media: near-black at 150.
    pub const TIME_SCRIM: Color32 = Color32::from_rgba_unmultiplied_const(10, 12, 14, 150);
    /// Attach overlay dim (black at 110).
    pub const OVERLAY_DIM: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 110);
    /// Call overlay chip fill (black at 140).
    pub const CALL_CHIP: Color32 = Color32::from_black_alpha(140);

    /// The send plane glyph over the accent disc: white at
    /// the morph's alpha.
    pub(crate) fn send_glyph(alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied_const(255, 255, 255, alpha)
    }
}

/// Message bubble cards (`conversation/bubble/measure.rs`,
/// `paint_cards.rs`, `media.rs`): the shipped off-ladder
/// steps the card measure and paint passes share, so both
/// passes always lay text out at the same size. The inner
/// card body step (`INNER_BODY_SIZE` 12) stays in
/// `conversation/bubble/mod.rs`.
pub mod bubble {
    /// Card names, questions, captions and button labels
    /// (15 pt, shipped; off-ladder).
    pub const BODY_SIZE: f32 = 15.0;
    /// Card action rows: view votes, contact actions
    /// (13 pt, shipped; off-ladder).
    pub const ACTION_SIZE: f32 = 13.0;
    /// Poll voter pick labels (11 pt, shipped; off-ladder).
    pub const VOTER_PICK_SIZE: f32 = 11.0;
    /// Event date tile day number (17 pt, shipped;
    /// off-ladder).
    pub const EVENT_DAY_SIZE: f32 = 17.0;
    /// Album overflow count over the last tile (19 pt,
    /// shipped; off-ladder).
    pub const ALBUM_OVERFLOW_SIZE: f32 = 19.0;
}

/// Debug overlay accents: deliberately outside the theme
/// so debug surfaces never read as product UI.
pub mod debug {
    use egui::Color32;

    /// Debug warning accent.
    pub const ACCENT: Color32 = Color32::from_rgb(0xE0, 0x6C, 0x50);
    /// Debug healthy accent.
    pub const HEALTHY: Color32 = Color32::from_rgb(0x2E, 0xA6, 0x6E);
    /// Performance overlay stat lines (11 pt, shipped;
    /// off-ladder).
    pub const STAT_SIZE: f32 = 11.0;
}

/// Settings pages (`settings/*`): the shipped off-ladder
/// steps the settings rows and headings wear. Ladder steps
/// (12/14/16) stay on the shared TEXT_* tokens.
pub mod settings {
    /// Page and sub-page headings (19 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 19.0;
    /// About identity wordmark (20 pt, shipped; off-ladder).
    pub const WORDMARK_SIZE: f32 = 20.0;
    /// Row titles (15 pt, shipped; off-ladder).
    pub const ROW_SIZE: f32 = 15.0;
    /// Meta and value text (13 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.0;
    /// Segmented option labels (13.5 pt, shipped; off-ladder).
    pub const OPTION_SIZE: f32 = 13.5;
}

/// Empty states (`empty_states.rs`).
pub mod empty {
    use egui::Color32;
    /// Destination pictogram grey, measured native (#454545,
    /// both schemes).
    pub const PICTOGRAM_GREY: Color32 = Color32::from_rgb(0x45, 0x45, 0x45);
    /// Encryption line and shortcut tile labels (12.5 pt,
    /// shipped; off-ladder).
    pub const CAPTION_SIZE: f32 = 12.5;
    /// Shortcut tile radius (14 pt, shipped; off-ladder).
    pub const TILE_RADIUS: u8 = 14;
}

/// Labels and business rows (`labels.rs`, `business.rs`):
/// row titles at the shipped 15 pt step.
pub mod rows {
    /// Row title size (15 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 15.0;
}

/// Profile dock (`profile/*`): shipped off-ladder steps.
pub mod profile {
    /// Dock name heading (19 pt, shipped; off-ladder).
    pub const NAME_SIZE: f32 = 19.0;
    /// Gallery empty title (20 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 20.0;
    /// Body and row text (13 pt, shipped; off-ladder).
    pub const BODY_SIZE: f32 = 13.0;
    /// Row titles (15 pt, shipped; off-ladder).
    pub const ROW_SIZE: f32 = 15.0;
    /// Contact meta text (11 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 11.0;
    /// Member chip radius (9 pt, shipped; off-ladder).
    pub const CHIP_RADIUS: u8 = 9;
    /// Catalog product name in the business dock (17 pt,
    /// shipped; off-ladder).
    pub const PRODUCT_TITLE_SIZE: f32 = 17.0;
}

/// Rich menus and pickers (`rich_ui/*`): shipped
/// off-ladder steps.
pub mod rich {
    /// Meta text (11 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 11.0;
    /// Body text (13 pt, shipped; off-ladder).
    pub const BODY_SIZE: f32 = 13.0;
    /// Row titles (15 pt, shipped; off-ladder).
    pub const ROW_SIZE: f32 = 15.0;
    /// Menu titles (17 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 17.0;
    /// Section headings (19 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 19.0;
    /// Display titles (20 pt, shipped; off-ladder).
    pub const DISPLAY_SIZE: f32 = 20.0;
    /// Selected-chip frame radius (14 pt, shipped).
    pub const CHIP_RADIUS: u8 = 14;
    /// Sticker highlight radius (10 pt, shipped).
    pub const STICKER_RADIUS: u8 = 10;
    /// Location footer caption (11.5 pt, shipped).
    pub const LOCATION_CAPTION_SIZE: f32 = 11.5;
    /// Location footer label (12.5 pt, shipped).
    pub const LOCATION_LABEL_SIZE: f32 = 12.5;
    /// Location footer body (14.5 pt, shipped).
    pub const LOCATION_BODY_SIZE: f32 = 14.5;
}

/// Update dialog (`update/dialog.rs`) and document
/// preview (`doc_preview.rs`): shipped off-ladder steps.
pub mod update {
    /// Dialog title (20 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 20.0;
    /// Dialog body (15 pt, shipped; off-ladder).
    pub const BODY_SIZE: f32 = 15.0;
    /// Dialog meta (13.5 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.5;
}
pub mod doc {
    /// Action pill radius (24 pt; the pill is 48 pt tall)
    /// and send disc radius.
    pub const PILL_RADIUS: u8 = 24;
}

/// Lock surfaces (`lock_ui.rs`, `lock_pin.rs`) and the
/// shell frame (`shell/mod.rs`): shipped off-ladder steps.
pub mod lock {
    /// Lock heading (20 pt, shipped; off-ladder).
    pub const HEADING_SIZE: f32 = 20.0;
    /// Lock meta (13 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.0;
    /// Lock caption (12.5 pt, shipped; off-ladder).
    pub const CAPTION_SIZE: f32 = 12.5;
    /// PIN option label (13.5 pt, shipped; off-ladder).
    pub const OPTION_SIZE: f32 = 13.5;
    /// PIN key radius (15 pt, shipped).
    pub const KEY_RADIUS: u8 = 15;
    /// PIN action radius (20 pt, shipped).
    pub const ACTION_RADIUS: u8 = 20;
    /// PIN submit radius (22 pt, shipped).
    pub const SUBMIT_RADIUS: u8 = 22;
}
pub mod shell {
    /// Frame failure title (20 pt, shipped; off-ladder).
    pub const TITLE_SIZE: f32 = 20.0;
    /// Shell meta text (13 pt, shipped; off-ladder).
    pub const META_SIZE: f32 = 13.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_tokens_pin_their_shipped_values() {
        assert_eq!(viewer::CAPTION_SIZE, 15.0);
        assert_eq!(viewer::ICON_SIZE, 22.0);
        assert_eq!(viewer::VIEWER_TEXT, egui::Color32::from_rgb(234, 238, 241));
        assert_eq!(viewer::STAR_GLYPH, egui::Color32::from_rgb(255, 199, 64));
        assert_eq!(
            status::stage_scrim(1.0),
            egui::Color32::from_rgba_unmultiplied_const(10, 10, 10, 235)
        );
        assert_eq!(status::stage_scrim(0.0).a(), 0);
        assert_eq!(status::CLOSE_FRIENDS_PURPLE, egui::Color32::from_rgb(0xC1, 0x5A, 0xDD));
        assert_eq!(status::PRIVACY_PILL_RADIUS, 14);
        assert_eq!(status::META_SIZE, 13.0);
        assert_eq!(status::NOTICE_RADIUS, 17);
        assert_eq!(status::CAPTION_PILL_RADIUS, 23);
        assert_eq!(status::AUDIENCE_PILL_RADIUS, 20);
        assert_eq!(status::NAME_CHIP_RADIUS, 17);
        assert_eq!(status::EMOJI_TAB_SIZE, 19.0);
        assert_eq!(status::TOOL_HOVER_WASH.a(), 36);
        assert_eq!(status::SHEET_DIM.a(), 120);
        assert_eq!(status::TITLE_SIZE, 17.0);
        assert_eq!(connect::FIELD_RADIUS, 26);
        assert_eq!(connect::FIELD_H, 52.0);
        assert_eq!(connect::TITLE_SIZE, 30.0);
        assert_eq!(channels::OUTLINE_BUTTON_RADIUS, 21);
        assert_eq!(community::BODY_SIZE, 14.5);
        assert_eq!(chatlist::TITLE_SIZE, 17.0);
        assert_eq!(chatlist::KEBAB_MENU_WIDTH, 220.0);
        assert_eq!(attach::DOCUMENT_DISC, Rgb(0x7F, 0x66, 0xFF));
        assert_eq!(attach::PHOTOS_DISC, Rgb(0xB7, 0x58, 0xE6));
        assert_eq!(attach::CAMERA_DISC, Rgb(0xE8, 0x2B, 0x6D));
        assert_eq!(attach::AUDIO_DISC, Rgb(0xE4, 0x5D, 0x30));
        assert_eq!(attach::CONTACT_DISC, Rgb(0x02, 0x90, 0xD0));
        assert_eq!(attach::POLL_DISC, Rgb(0x02, 0x98, 0x8C));
        assert_eq!(attach::EVENT_DISC, Rgb(0xE8, 0x2B, 0x6D));
        assert_eq!(attach::LOCATION_DISC, Rgb(0x1D, 0x99, 0x50));
        assert_eq!(attach::MENU_COMPOSER_GAP, 12.0);
        assert_eq!(pickers::TAB_BUTTON_SIZE, 36.0);
        assert_eq!(settings::HEADING_SIZE, 19.0);
        assert_eq!(settings::ROW_SIZE, 15.0);
        assert_eq!(settings::META_SIZE, 13.0);
        assert_eq!(settings::OPTION_SIZE, 13.5);
        assert_eq!(status::VIEWER_MENU_FILL, Rgb(26, 26, 26));
        assert_eq!(status::VIEWER_MENU_HOVER, Rgb(45, 45, 45));
        assert_eq!(empty::CAPTION_SIZE, 12.5);
        assert_eq!(empty::TILE_RADIUS, 14);
        assert_eq!(rows::TITLE_SIZE, 15.0);
        assert_eq!(profile::NAME_SIZE, 19.0);
        assert_eq!(profile::BODY_SIZE, 13.0);
        assert_eq!(profile::CHIP_RADIUS, 9);
        assert_eq!(profile::PRODUCT_TITLE_SIZE, 17.0);
        assert_eq!(bubble::BODY_SIZE, 15.0);
        assert_eq!(bubble::ACTION_SIZE, 13.0);
        assert_eq!(bubble::VOTER_PICK_SIZE, 11.0);
        assert_eq!(bubble::EVENT_DAY_SIZE, 17.0);
        assert_eq!(bubble::ALBUM_OVERFLOW_SIZE, 19.0);
        assert_eq!(debug::STAT_SIZE, 11.0);
        assert_eq!(rich::ROW_SIZE, 15.0);
        assert_eq!(rich::TITLE_SIZE, 17.0);
        assert_eq!(rich::CHIP_RADIUS, 14);
        assert_eq!(rich::LOCATION_BODY_SIZE, 14.5);
        assert_eq!(update::BODY_SIZE, 15.0);
        assert_eq!(doc::PILL_RADIUS, 24);
        assert_eq!(lock::KEY_RADIUS, 15);
        assert_eq!(lock::SUBMIT_RADIUS, 22);
        assert_eq!(shell::TITLE_SIZE, 20.0);
        assert_eq!(RADIUS_PANEL, 16);
        assert_eq!(TEXT_BODY2, 14.0);
        assert_eq!(TEXT_MICRO, 10.0);
        assert_eq!(SIZE_TAB, 20.0);
    }
}
