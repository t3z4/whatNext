//! Google Material icons, drawn as text from the bundled subset
//! icon fonts (families `whatNext-material` and
//! `whatNext-material-filled`, registered in theme.rs).
//! The fonts are built by `packaging/material-icons.py` from
//! Material Symbols Rounded, pinned to two instances that differ
//! only on the FILL axis (0 for [`draw`], 1 for [`draw_filled`];
//! GRAD 0, opsz 24, wght 500 both) and subset to the glyphs
//! below. One consistent, friendly icon set everywhere instead
//! of hand drawn strokes. Stateful surfaces (the rail, the
//! portrait tab bar) draw the resting glyph with [`draw`] and
//! the selected glyph with [`draw_filled`], the reference
//! client's two-style language: filled only when selected,
//! never on hover alone.
//!
//! Ten glyphs are not Material at all: Status, Channel,
//! Communities, ChatPlus, ChatLines, MetaAi, Verified,
//! CalendarSearch, SwitchAccount and LockPerson are
//! WhatsApp's own WDS icons, compiled into the `whatNext-wds` and
//! `whatNext-wds-filled` fonts (registered in theme.rs) from
//! the verbatim WDS SVG files in `packaging/wds/` by
//! `packaging/wds-icons.py`. Their codepoints are private use
//! values local to those two fonts; [`wds_glyph`] reads the
//! generated table in `icons/generated.rs`, which the WDS
//! generator emits from its SLOTS table (the single source;
//! `scripts/check-icons.py` fails on drift). No icon in the app
//! is hand drawn: every glyph comes
//! from the Material subset above or from the WDS fonts.
//!
//! The codepoints are private use area values taken from the source
//! font's own codepoints file; only this font can render them, and
//! the build script verifies every one survives subsetting.

use egui::{self, Align2, Color32, FontId, Pos2};

mod generated;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Chat,
    ChatLines,
    ChatPlus,
    Megaphone,
    Channel,
    Communities,
    Blocks,
    Settings,
    Attach,
    Search,
    Plus,
    Minus,
    Videocam,
    Link,
    Smile,
    Mic,
    MicOff,
    Phone,
    Video,
    X,
    Bell,
    Shield,
    Key,
    AccountCircle,
    Help,
    Info,
    Check,
    Block,
    CheckCircle,
    ChevronLeft,
    ChevronRight,
    Sparkles,
    Group,
    Play,
    Pause,
    ChevronDown,
    ChevronUp,
    CalendarMonth,
    CalendarSearch,
    Reply,
    OpenInNew,
    ListBulleted,
    Copy,
    Edit,
    Delete,
    Forward,
    Star,
    Pin,
    Bookmark,
    Download,
    Poll,
    React,
    Person,
    Archive,
    MoreVert,
    Image,
    PhotoCamera,
    Document,
    LocationOn,
    Stop,
    LooksOne,
    BellOff,
    Status,
    AddCall,
    CallMade,
    CallReceived,
    CallMissed,
    CallEnd,
    VolumeUp,
    VolumeOff,
    Fullscreen,
    FullscreenExit,
    LogOut,
    Schedule,
    Send,
    ArrowUp,
    Lock,
    Keyboard,
    Done,
    DoneAll,
    Label,
    Storefront,
    Bolt,
    Receipt,
    VideocamOff,
    BackHand,
    ScreenShare,
    GroupAdd,
    Eye,
    EyeOff,
    GridView,
    FilterList,
    Dialpad,
    VideoCall,
    Mail,
    PersonAdd,
    PersonRemove,
    Heart,
    Share,
    Cancel,
    RemoveCircleOutline,
    Timer,
    ArrowBack,
    ArrowForward,
    Backspace,
    AtSign,
    AddPhoto,
    MetaAi,
    Verified,
    Update,
    Sticker,
    Headphones,
    SwapHoriz,
    BugReport,
    SwitchAccount,
    LockPerson,
}

/// The icon size grid (design standard, icon discipline):
/// every glyph drawn in the app takes one of these sizes, so
/// the family reads at one scale language everywhere. Values
/// are pre-optical; [`draw`] applies the per-glyph correction.
/// Sizes derived from a control's hit box (icon buttons) or an
/// avatar's radius are documented derived scales, not grid
/// values, and say so at their call sites.
pub const SIZE_BADGE: f32 = 12.0;
/// Row and menu-item glyphs.
pub const SIZE_ROW: f32 = 16.0;
/// Menu and list-control glyphs.
pub const SIZE_MENU: f32 = 20.0;
/// Composer and bubble controls.
pub const SIZE_CONTROL: f32 = 20.0;
/// Rail, tab bar and floating action buttons.
pub const SIZE_TAB: f32 = 20.0;
/// Large placeholders on media.
pub const SIZE_LARGE: f32 = 32.0;
/// Empty-state and placeholder display glyphs.
pub const SIZE_DISPLAY: f32 = 40.0;

/// Snaps an arbitrary size to the nearest grid value. Icon
/// buttons derive their glyph size from the hit box; snapping
/// the result keeps those glyphs on the same grid as every
/// directly drawn one.
pub fn snap_size(v: f32) -> f32 {
    if v.is_nan() {
        // A size read before layout rests at the row size,
        // never at whichever grid end NaN distances pick.
        return SIZE_ROW;
    }
    const GRID: [f32; 7] =
        [SIZE_BADGE, SIZE_ROW, SIZE_MENU, SIZE_CONTROL, SIZE_TAB, SIZE_LARGE, SIZE_DISPLAY];
    let v = v.clamp(SIZE_BADGE, SIZE_DISPLAY);
    // Ties take the smaller size: the fold only replaces
    // the best value on a strictly smaller distance.
    GRID.iter().copied().fold(SIZE_BADGE, |best, size| {
        if (size - v).abs() < (best - v).abs() {
            size
        } else {
            best
        }
    })
}

/// The Material Symbols codepoint for `icon` in the bundled font.
pub fn glyph(icon: Icon) -> char {
    match icon {
        Icon::Chat => '\u{e0cb}',                       // chat_bubble
        Icon::ChatLines | Icon::ChatPlus => '\u{e0c9}', // chat
        // ChatLines, ChatPlus, Channel and Communities never
        // reach this font: draw() routes them to the WDS fonts
        // (see wds_glyph below); these arms keep the table total.
        Icon::Megaphone | Icon::Channel => '\u{ef49}', // campaign
        Icon::Communities | Icon::Group => '\u{f233}', // groups (Communities is WDS in draw)
        Icon::Blocks => '\u{e87b}',                    // extension
        Icon::Settings => '\u{e8b8}',                  // settings
        Icon::Attach => '\u{e226}',                    // attach_file
        Icon::Search => '\u{ef7a}',                    // search
        Icon::Plus => '\u{e145}',                      // add
        Icon::Minus => '\u{e15b}',                     // remove
        Icon::Videocam | Icon::Video => '\u{e04b}',    // videocam
        Icon::Link => '\u{e250}',                      // link
        Icon::Smile => '\u{e813}',                     // sentiment_satisfied
        Icon::Mic => '\u{e31d}',                       // mic
        Icon::MicOff => '\u{e02b}',                    // mic_off
        Icon::Phone => '\u{f0d4}',                     // call
        Icon::X => '\u{e5cd}',                         // close
        Icon::Bell => '\u{e7f5}',                      // notifications
        Icon::Shield => '\u{e9e0}',                    // shield
        Icon::Key => '\u{e73c}',                       // key
        Icon::AccountCircle => '\u{f20b}',             // account_circle
        Icon::Help => '\u{e8fd}',                      // help
        Icon::Info => '\u{e88e}',                      // info
        Icon::Check => '\u{e668}',                     // check
        Icon::Block => '\u{f08c}',                     // block
        Icon::CheckCircle => '\u{f0be}',               // check_circle
        Icon::ChevronLeft => '\u{e5cb}',               // chevron_left
        Icon::ChevronRight => '\u{e5cc}',              // chevron_right
        Icon::Sparkles | Icon::MetaAi => '\u{e65f}',   // auto_awesome (MetaAi is WDS in draw)
        Icon::Play => '\u{e037}',                      // play_arrow
        Icon::Pause => '\u{e034}',                     // pause
        Icon::ChevronDown => '\u{e5cf}',               // expand_more
        Icon::ChevronUp => '\u{e5ce}',                 // expand_less
        Icon::CalendarMonth | Icon::CalendarSearch => '\u{ebcc}', // calendar_month (CalendarSearch is WDS in draw)
        Icon::Reply => '\u{e15e}',                                // reply
        Icon::OpenInNew => '\u{e89e}',                            // open_in_new
        Icon::ListBulleted => '\u{e241}',                         // format_list_bulleted
        Icon::Copy => '\u{e14d}',                                 // content_copy
        Icon::Edit => '\u{f097}',                                 // edit
        Icon::Delete => '\u{e92e}',                               // delete
        Icon::Forward => '\u{f57a}',                              // forward
        Icon::Star => '\u{f09a}',                                 // star
        Icon::Pin => '\u{f10d}',                                  // push_pin
        Icon::Bookmark => '\u{e8e7}',                             // bookmark
        Icon::Download => '\u{f090}',                             // download
        Icon::Poll => '\u{f0cc}',                                 // poll
        Icon::React => '\u{e1d3}',                                // add_reaction
        Icon::Person => '\u{f0d3}',                               // person
        Icon::Archive => '\u{e149}',                              // archive
        Icon::MoreVert => '\u{e5d4}',                             // more_vert
        Icon::Image => '\u{e3f4}',                                // image
        Icon::PhotoCamera => '\u{e412}',                          // photo_camera
        Icon::Document => '\u{e873}',                             // description
        Icon::LocationOn => '\u{f1db}',                           // location_on
        Icon::Stop => '\u{e047}',                                 // stop
        Icon::LooksOne => '\u{e400}',                             // looks_one
        Icon::BellOff => '\u{e7f6}',                              // notifications_off
        Icon::Status => '\u{e917}',                               // donut_large
        Icon::AddCall => '\u{f0b7}',                              // add_call
        Icon::CallMade => '\u{e0b2}',                             // call_made
        Icon::CallReceived => '\u{e0b5}',                         // call_received
        Icon::CallMissed => '\u{e0b4}',                           // call_missed
        Icon::CallEnd => '\u{f0bc}',                              // call_end
        Icon::VolumeUp => '\u{e050}',                             // volume_up
        Icon::VolumeOff => '\u{e04f}',                            // volume_off
        Icon::Fullscreen => '\u{e5d0}',                           // fullscreen
        Icon::FullscreenExit => '\u{e5d1}',                       // fullscreen_exit
        Icon::LogOut => '\u{e9ba}',                               // logout
        Icon::Schedule => '\u{efd6}',                             // schedule
        Icon::Send => '\u{e163}',                                 // send
        Icon::ArrowUp => '\u{e5d8}',                              // arrow_upward
        Icon::Lock => '\u{e899}',                                 // lock
        Icon::Keyboard => '\u{e312}',                             // keyboard
        Icon::Done => '\u{e876}',                                 // done
        Icon::DoneAll => '\u{e877}',                              // done_all
        Icon::Label => '\u{e893}',                                // label
        Icon::Storefront => '\u{ea12}',                           // storefront
        Icon::Bolt => '\u{ea0b}',                                 // bolt
        Icon::Receipt => '\u{ef6e}',                              // receipt_long
        Icon::VideocamOff => '\u{e04c}',                          // videocam_off
        Icon::BackHand => '\u{e764}',                             // back_hand
        Icon::ScreenShare => '\u{e0e2}',                          // screen_share
        Icon::GroupAdd => '\u{e7f0}',                             // group_add
        Icon::Eye => '\u{e8f4}',                                  // visibility
        Icon::EyeOff => '\u{e8f5}',                               // visibility_off
        Icon::GridView => '\u{e9b0}',                             // grid_view
        Icon::FilterList => '\u{e152}',                           // filter_list
        Icon::Dialpad => '\u{e0bc}',                              // dialpad
        Icon::VideoCall => '\u{e070}',                            // video_call
        Icon::Mail => '\u{e159}',                                 // mail
        Icon::PersonAdd => '\u{ea4d}',                            // person_add
        Icon::PersonRemove => '\u{ef66}',                         // person_remove
        Icon::Heart => '\u{e87e}',                                // favorite_border
        Icon::Share => '\u{e80d}',                                // share
        Icon::Cancel => '\u{e888}',                               // cancel
        Icon::RemoveCircleOutline => '\u{f08f}',                  // remove_circle_outline
        Icon::Timer => '\u{e425}',                                // timer
        Icon::ArrowBack => '\u{e5c4}',                            // arrow_back
        Icon::ArrowForward => '\u{e5c8}',                         // arrow_forward
        Icon::Backspace => '\u{e14a}',                            // backspace
        Icon::AtSign => '\u{e0e6}',                               // alternate_email
        Icon::AddPhoto => '\u{e439}',                             // add_a_photo
        // Verified never reaches this font either:
        // draw() routes them to the WDS fonts (see wds_glyph).
        Icon::Verified | Icon::SwitchAccount | Icon::LockPerson => '\u{ef76}', // verified (WDS in draw)
        Icon::Update => '\u{e923}',                                            // update
        Icon::Sticker => '\u{e707}',                                           // sticker
        Icon::Headphones => '\u{f01f}',                                        // headphones
        Icon::SwapHoriz => '\u{e8d4}',                                         // swap_horiz
        Icon::BugReport => '\u{e868}',                                         // bug_report
    }
}

/// The WDS codepoint for `icon` in the bundled WDS fonts, or
/// None when the icon is a Material glyph. The WDS fonts carry
/// only the eight WhatsApp-native glyphs; their codepoints are
/// private use values local to those fonts. The table is
/// generated from the SLOTS table in packaging/wds-icons.py
/// (see icons/generated.rs); do not hand edit it.
pub fn wds_glyph(icon: Icon) -> Option<char> {
    generated::WDS_GLYPHS.iter().find(|(slot, _, _, _)| *slot == icon).map(|(_, ch, _, _)| *ch)
}

/// Paints one font glyph from the named bundled family.
fn text_glyph(
    painter: &egui::Painter,
    icon: Icon,
    center: Pos2,
    size: f32,
    color: Color32,
    family: &'static str,
) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph(icon),
        FontId::new(size * optical(icon), crate::theme::named_family(family)),
        color,
    );
}

/// Paints one WDS glyph from the named bundled WDS family.
fn text_glyph_wds(
    painter: &egui::Painter,
    ch: char,
    center: Pos2,
    size: f32,
    color: Color32,
    family: &'static str,
) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        ch,
        FontId::new(size, crate::theme::named_family(family)),
        color,
    );
}

/// Draws `icon` centered in a `size` by `size` box at `center` by
/// painting its glyph from the bundled icon font. `_bg` is kept so
/// call sites written for the old stroke renderer (which knocked
/// hollow details out against the background) compile unchanged;
/// font glyphs are solid shapes and need no knockout.
pub fn draw(
    painter: &egui::Painter,
    icon: Icon,
    center: Pos2,
    size: f32,
    color: Color32,
    _bg: Color32,
) {
    if icon == Icon::MetaAi {
        return draw_meta_ai(painter, center, size, "whatNext-wds");
    }
    // The WDS glyphs (see the module note) come from the
    // resting WDS font; everything else from the Material
    // subset's FILL 0 instance.
    if let Some(ch) = wds_glyph(icon) {
        return text_glyph_wds(painter, ch, center, size, color, "whatNext-wds");
    }
    text_glyph(painter, icon, center, size, color, "whatNext-material");
}

/// Draws `icon` with its ink centered exactly on `center`:
/// font metrics center the em box, and glyphs whose ink
/// sits off that box read off-center inside a disc. The
/// communities trio is the measured case: its ink center
/// sits 20 font units above the em-box center, two thirds
/// of a point high at disc scale. Avatar painters use
/// this so the mark is pixel-symmetric in its disc;
/// layout icons keep [`draw`], where the design grid's
/// em-box placement is the reference client's own.
pub fn draw_centered_ink(
    painter: &egui::Painter,
    icon: Icon,
    center: Pos2,
    size: f32,
    color: Color32,
    bg: Color32,
) {
    let (ch, family, font_size) = if let Some(ch) = wds_glyph(icon) {
        (ch, "whatNext-wds", size)
    } else {
        (glyph(icon), "whatNext-material", size * optical(icon))
    };
    if icon == Icon::MetaAi {
        // The flower's ink already centers on its em box
        // (measured bounds symmetric on both axes), and
        // the gradient bands are laid out around `center`.
        let _ = bg;
        return draw_meta_ai(painter, center, size, "whatNext-wds");
    }
    let font = FontId::new(font_size, crate::theme::named_family(family));
    let galley = painter.ctx().fonts_mut(|f| f.layout_no_wrap(ch.to_string(), font, color));
    painter.galley(center - ink_center(&galley).to_vec2(), galley, color);
}

/// The center of a laid-out glyph's ink, relative to the
/// galley origin. The mesh bounds are the tight box
/// around the rendered glyph; the galley rect is the
/// advance-by-line-height em box, which is the fallback
/// for a glyph with no ink to bound.
pub(crate) fn ink_center(galley: &egui::Galley) -> Pos2 {
    let ink = galley.mesh_bounds;
    if ink.is_finite() && ink.width() > 0.0 && ink.height() > 0.0 {
        ink.center()
    } else {
        galley.rect.center()
    }
}

/// The selected state of [`draw`]: Material glyphs
/// come from the FILL 1 instance of the same font, WDS glyphs
/// from the filled WDS font.
pub fn draw_filled(
    painter: &egui::Painter,
    icon: Icon,
    center: Pos2,
    size: f32,
    color: Color32,
    _bg: Color32,
) {
    if icon == Icon::MetaAi {
        return draw_meta_ai(painter, center, size, "whatNext-wds-filled");
    }
    if let Some(ch) = wds_glyph(icon) {
        return text_glyph_wds(painter, ch, center, size, color, "whatNext-wds-filled");
    }
    text_glyph(painter, icon, center, size, color, "whatNext-material-filled");
}

/// The Meta AI flower's native gradient, sampled from the
/// owner's native rail screenshot (9 Dec 2026): pink-purple
/// at the top petal through violet to blue-purple at the
/// bottom. The native rail paints the flower colored in
/// both states, resting and selected alike; only the
/// selected disc behind it changes. The glyph itself is
/// WhatsApp's own WDS path (see the module note); the
/// gradient is painted by clipping the glyph to thin
/// horizontal bands, one solid step of the ramp per band.
fn meta_ai_ramp(t: f32) -> Color32 {
    const STOPS: [(f32, [u8; 3]); 3] =
        [(0.0, [0xE4, 0x7F, 0xFA]), (0.5, [0xB4, 0x78, 0xFA]), (1.0, [0x75, 0x58, 0xFD])];
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    let (a, b) = if t <= 0.5 { (STOPS[0], STOPS[1]) } else { (STOPS[1], STOPS[2]) };
    let f = (t - a.0) / (b.0 - a.0);
    let mix = |i: usize| (a.1[i] as f32 + (b.1[i] as f32 - a.1[i] as f32) * f).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

fn draw_meta_ai(painter: &egui::Painter, center: Pos2, size: f32, family: &'static str) {
    let Some(ch) = wds_glyph(Icon::MetaAi) else { return };
    let top = center.y - size / 2.0;
    let bands = (size.ceil() as i32).max(1);
    let band_h = size / bands as f32;
    for i in 0..bands {
        let y0 = top + i as f32 * band_h;
        let clip = egui::Rect::from_min_max(
            Pos2::new(center.x - size, y0),
            Pos2::new(center.x + size, y0 + band_h + 0.5),
        );
        let color = meta_ai_ramp((i as f32 + 0.5) / bands as f32);
        text_glyph_wds(&painter.with_clip_rect(clip), ch, center, size, color, family);
    }
}

/// Optical size corrections, applied in [`draw`] rather than at
/// every call site: Material glyphs differ in apparent weight at
/// one pixel size (an outlined speech bubble reads smaller than
/// the smiley next to it, three dots read smaller than a filled
/// disc), so the glyphs that run light get a small bump here.
/// Measured against side-by-side pills in the composer and the
/// menus; values stay within 10 percent so stroke weights match.
fn optical(icon: Icon) -> f32 {
    match icon {
        Icon::Chat | Icon::MoreVert => 1.10,
        Icon::Search
        | Icon::Mic
        | Icon::Download
        | Icon::BellOff
        | Icon::Done
        | Icon::DoneAll
        | Icon::Schedule => 1.06,
        Icon::Phone | Icon::Document | Icon::Edit => 1.04,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_ai_ramp_runs_pink_purple_to_blue_purple() {
        assert_eq!(meta_ai_ramp(0.0), Color32::from_rgb(0xE4, 0x7F, 0xFA));
        assert_eq!(meta_ai_ramp(0.5), Color32::from_rgb(0xB4, 0x78, 0xFA));
        assert_eq!(meta_ai_ramp(1.0), Color32::from_rgb(0x75, 0x58, 0xFD));
        // Out-of-range band positions clamp to the end stops.
        assert_eq!(meta_ai_ramp(-1.0), meta_ai_ramp(0.0));
        assert_eq!(meta_ai_ramp(2.0), meta_ai_ramp(1.0));
    }
    /// Every glyph an avatar disc can carry paints its ink
    /// centered on the requested center at every scale the
    /// discs use, from a badge check to a header avatar.
    /// The painted shape's origin plus the galley's tight
    /// ink bounds is the ink box on screen; the layout
    /// rect alone would only prove the em box centered,
    /// which is how the communities trio sat two thirds
    /// of a point high at disc scale unnoticed.
    #[test]
    fn centered_ink_glyphs_paint_on_center() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let center = Pos2::new(100.0, 100.0);
        for icon in
            [Icon::Person, Icon::Group, Icon::Channel, Icon::Communities, Icon::Check, Icon::MetaAi]
        {
            for size in [12.0, 20.0, 32.0, 40.0, 53.6] {
                let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
                    let painter = ctx.layer_painter(egui::LayerId::background());
                    draw_centered_ink(&painter, icon, center, size, Color32::WHITE, Color32::BLACK);
                });
                out.textures_delta.clear();
                let ink = out
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text) => {
                            Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))
                        }
                        _ => None,
                    })
                    .reduce(|a, b| a.union(b))
                    .expect("the glyph paints");
                // The Meta AI flower paints in clipped
                // gradient bands, so its mesh bounds carry
                // band padding the single-glyph marks do
                // not; its font ink is symmetric and the
                // bound stays at the half-point the disc
                // can show.
                let tolerance = if icon == Icon::MetaAi { 0.51 } else { 0.01 };
                assert!(
                    (ink.center().x - center.x).abs() <= tolerance,
                    "{icon:?} at {size} ink center x {} vs {center:?}",
                    ink.center().x
                );
                assert!(
                    (ink.center().y - center.y).abs() <= tolerance,
                    "{icon:?} at {size} ink center y {} vs {center:?}",
                    ink.center().y
                );
            }
        }
    }
    #[test]
    fn snap_size_lands_on_the_grid_and_rests_on_nan() {
        for grid in [SIZE_BADGE, SIZE_ROW, SIZE_MENU, SIZE_LARGE, SIZE_DISPLAY] {
            assert_eq!(snap_size(grid), grid, "grid values snap to themselves");
        }
        assert_eq!(snap_size(0.0), SIZE_BADGE);
        assert_eq!(snap_size(-10.0), SIZE_BADGE);
        assert_eq!(snap_size(14.0), SIZE_BADGE, "ties take the smaller size");
        assert_eq!(snap_size(18.0), SIZE_ROW);
        assert_eq!(snap_size(26.0), SIZE_CONTROL);
        assert_eq!(snap_size(100.0), SIZE_DISPLAY);
        assert_eq!(snap_size(f32::INFINITY), SIZE_DISPLAY);
        assert_eq!(snap_size(f32::NEG_INFINITY), SIZE_BADGE);
        assert_eq!(snap_size(f32::NAN), SIZE_ROW);
        // Snapping is monotonic and idempotent across the
        // whole range a hit box can produce.
        let mut prev = snap_size(0.0);
        for step in 0..=100 {
            let snapped = snap_size(step as f32);
            assert!(snapped >= prev, "monotonic at {step}");
            assert_eq!(snap_size(snapped), snapped, "idempotent at {step}");
            prev = snapped;
        }
        assert_eq!(meta_ai_ramp(f32::NAN), meta_ai_ramp(0.0));
    }

    #[test]
    fn wds_glyphs_are_exactly_the_native_set() {
        // The ten WhatsApp-native glyphs route to the WDS
        // fonts; Material icons never do.
        for icon in [
            Icon::Status,
            Icon::Channel,
            Icon::Communities,
            Icon::ChatPlus,
            Icon::ChatLines,
            Icon::MetaAi,
            Icon::Verified,
            Icon::CalendarSearch,
            Icon::SwitchAccount,
            Icon::LockPerson,
        ] {
            assert!(wds_glyph(icon).is_some(), "{icon:?} is a WDS glyph");
        }
        for icon in [Icon::Chat, Icon::Settings, Icon::Search, Icon::Send, Icon::BugReport] {
            assert!(wds_glyph(icon).is_none(), "{icon:?} is a Material glyph");
            let ch = glyph(icon);
            assert!(
                ('\u{E000}'..='\u{F8FF}').contains(&ch),
                "{icon:?} glyph {ch:?} is private use"
            );
        }
    }
}
