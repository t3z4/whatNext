//! Stateless GPUI slicing of the WhatsApp native conversation pane.
//!
//! The caller entity owns everything long-lived: the model, the
//! [`ListState`], typing presence, and whether the scroll-to-bottom
//! pill shows. This module only turns that state into a fresh element
//! tree per frame and reports intent back through one generic
//! callback, the same contract as `primitives`.
//!
//! Rows are an owned snapshot ([`build_rows`]) because GPUI's `list`
//! callback is `'static`: it cannot borrow the model. The caller
//! rebuilds the snapshot when messages change and keeps `ListState`
//! in sync with the row count, per the GPUI lists guide
//! (`docs.rs/gpui-ce`, `lists_and_scrolling`): `reset` for a whole
//! new conversation, `splice` for inserted/removed rows,
//! `remeasure_items` when an existing row changes height (a reaction
//! landing, media resolving). [`new_list_state`] anchors the list to
//! the bottom with `FollowMode::Tail`, the chat-log configuration:
//! newest stays in view until the user scrolls up, and following
//! resumes when they scroll back to the end.
//!
//! Metrics port the settled egui stream, not new inventions: header
//! 64 with a 40 avatar, bubble radius 12 capped at 0.72 of the
//! stream and 620 wide at most (a channel post takes its column
//! up to 760), 8 pt bubble padding, run spacing 12 between sender
//! runs and 2 inside one, system chips at 8 pt corners, scroll
//! pill a 46 pt circle. Consecutive photos and videos from one
//! sender collapse into the album grid card, a carried link
//! preview paints its embed card above the body, and official
//! notices paint their own rows, all the egui stream's shapes.
//! Colors come only from [`Theme`], so light and dark are the same
//! tree painted with the other table.
//!
//! Body and caption text paints through `rich_text`: the
//! WhatsApp markers, mentions and links of the egui bubble,
//! with a link tap reported as [`ConversationAction::OpenLink`]
//! for the owner to allowlist and open. A text body in a
//! Meta AI chat carrying formulas paints through `latex`
//! instead, the egui gate whole.
//!
//! Icons paint through the `icons` facade, core strings resolve
//! through `i18n` for the pane's locale, and interactive nodes
//! carry `a11y` roles and labels. Known approximations, stated
//! plainly: a photo
//! bubble paints the bytes the message itself carries
//! ([`Message::media_bytes`]: the wire thumbnail, upgraded
//! to full pixels when the fetch lands) cover-cropped into
//! the tile, and stands as a labelled tile until then,
//! never a fake photo; a location bubble paints its map
//! snapshot the same way; a document body is the egui
//! card whole, its embedded preview banner over the
//! file row with the honest size and page sub-line and
//! the received file's download chip; the link embed card
//! stands on the fixed 360 pt measure the other rich cards use
//! instead of the egui natural text width. All of it is
//! UNVERIFIED against a native screenshot pair.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    canvas, div, img, list, point, prelude::*, px, AnyElement, Bounds, Context, Div, FollowMode,
    FontWeight, HighlightStyle, ImageSource, ListAlignment, ListState, MouseButton, ObjectFit,
    PathBuilder, Pixels, Stateful, StyledImage, StyledText,
};

use crate::a11y;
use crate::business::label_tag_pill;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::latex;
use crate::model::{
    civil_from_wall_minutes, format_clock, format_day_label, voice_duration_label, Chat, ChatKind,
    EventMessage, EventRsvp, Message, MessageId, MessageKind, MessageStatus, NoticeKind,
    PhotoBytes, PollMessage, Sender,
};
use crate::msginfo::MessageSelection;
use crate::rich_text;
use crate::theme::Theme;
use crate::voice::VoiceSpeed;

/// Stream side margin at desktop widths: the egui stream clamps
/// 5.5 percent of the pane into 14..=72, which lands near here on a
/// full conversation pane. The shell feeds the real pane width
/// through [`Conversation::with_pane_size`]; this constant is
/// only the unknown-width fallback.
const STREAM_MARGIN: f32 = 63.0;

/// The stream side margin for a pane of `pane_width` points:
/// 5.5 percent clamped into 14..=72, the egui stream rule. A
/// fixed desktop margin would crush bubbles in a single-pane
/// phone window or beside a push drawer.
#[must_use]
pub fn stream_margin_for_width(pane_width: f32) -> f32 {
    if !pane_width.is_finite() || pane_width <= 0.0 {
        return STREAM_MARGIN;
    }
    (pane_width * 0.055).clamp(14.0, 72.0)
}
/// Widest a bubble may grow, however wide the stream gets.
const MAX_BUBBLE_W: f32 = 620.0;
/// The bubble's share of the message-stream width, the
/// egui `BUBBLE_SHARE`: the cap is this share of the
/// stream beside the row furniture, never past
/// [`MAX_BUBBLE_W`].
const BUBBLE_SHARE: f32 = 0.72;
/// A channel post is not a chat bubble: it takes its
/// column's full width up to this cap, the egui
/// `CHANNEL_POST_MAX_W`.
const CHANNEL_POST_MAX_W: f32 = 760.0;
/// Album grid geometry, the egui album card whole:
/// 166 by 124 tiles, a 2 pt gap, at most four tiles
/// shown with the rest under a `+N` overlay, the
/// caption and meta inset 8 pt from the card edges.
const ALBUM_TILE_W: f32 = 166.0;
const ALBUM_TILE_H: f32 = 124.0;
const ALBUM_GAP: f32 = 2.0;
const ALBUM_MAX_TILES: usize = 4;
const ALBUM_CAPTION_INSET: f32 = 8.0;
/// The link embed card's fixed measure, capped at the
/// stream room like the poll and event cards.
const EMBED_W: f32 = 360.0;
/// Width of the embed's big-left thumbnail square
/// column; its height follows the text block beside
/// it, the egui thumb form.
const EMBED_THUMB_W: f32 = 76.0;
/// Tail triangle geometry, the egui `tail_points`
/// whole: the base point sits on the top edge this
/// far inside the sender corner, the tip reaches this
/// far past the side edge and sits this far below the
/// top, and the third point stands this far down the
/// side edge.
const TAIL_BASE_INSET: f32 = 10.0;
const TAIL_REACH: f32 = 7.0;
const TAIL_TIP_DROP: f32 = 1.0;
const TAIL_SIDE_DROP: f32 = 9.0;
/// Bubble inner padding, horizontal and vertical.
const BUBBLE_PAD_X: f32 = 8.0;
const BUBBLE_PAD_Y: f32 = 6.0;
/// Gap before the first bubble of a sender run / inside a run.
const RUN_GAP: f32 = 12.0;
const RUN_TIGHT: f32 = 2.0;
/// Extra room under a reacted bubble for the hanging pill.
const REACTION_CLEARANCE: f32 = 14.0;
/// The failed-send disc beside an outgoing bubble.
const FAILED_DISC: f32 = 20.0;
/// Scroll-to-bottom pill diameter.
const SCROLL_PILL: f32 = 46.0;
/// Header presence size, one step under the name.
const PRESENCE_SIZE: f32 = 13.0;
/// Media tile geometry inside a bubble: the settled egui
/// photo tile caps at 300 wide and, while the aspect is still
/// unknown, stands 300 by 200. The model carries no photo
/// dimensions yet, so resolved pixels cover-crop into that
/// honest fallback proportion instead of a larger invented
/// card, and the tile never shifts when they land.
const MEDIA_W: f32 = 300.0;
const MEDIA_H: f32 = 200.0;
const LOCATION_H: f32 = 180.0;
const VOICE_W: f32 = 280.0;
/// Poll and event card widths: the egui measure floors
/// (250 and 280) grown to the fixed card measure the
/// other rich bodies stand on (voice 280, media 300);
/// egui grows further with long labels to the bubble
/// cap, this surface wraps inside the card instead.
/// The fixed measure never outruns the pane: in a
/// narrow single-pane window the card caps at what
/// the stream leaves it, the egui bubble cap rule.
const POLL_W: f32 = 320.0;
/// Contact card width and action row height, the
/// egui card measure floor grown to the voice card
/// measure and its `CONTACT_ACTION_H` whole.
const CONTACT_W: f32 = 280.0;
const CONTACT_ACTION_H: f32 = 36.0;
const EVENT_W: f32 = 340.0;

/// The stream room one row paints in: the side
/// margin, the pane width behind it, the width row
/// furniture beside the bubble (avatar seat, failed
/// disc) takes from a capped card, and the standing
/// Select messages picks the bubble checkbox reads.
#[derive(Debug, Clone, Copy)]
struct StreamRoom<'a> {
    margin: f32,
    pane_width: f32,
    extra: f32,
    selected: Option<&'a HashSet<MessageId>>,
    /// The bubble whose Select messages pick holds the
    /// keyboard ring, when the shell's focus stop names
    /// one.
    focused_pick: Option<MessageId>,
    /// The locate highlight standing on one message:
    /// its id and the wash alpha this frame paints,
    /// the egui jump landing (search, starred,
    /// gallery and pinned reveals).
    locate: Option<(MessageId, u8)>,
}

/// The card measure for a pane of `pane_width` points:
/// the fixed measure, capped at the stream room the
/// pane leaves beside its margins and the bubble
/// padding, less `extra` for the avatar seat or the
/// failed disc standing beside the bubble. An unknown
/// pane keeps the fixed measure.
#[must_use]
pub fn card_width_for_pane(fixed: f32, pane_width: f32, extra: f32) -> f32 {
    if !pane_width.is_finite() || pane_width <= 0.0 {
        return fixed;
    }
    let room = pane_width - 2.0 * stream_margin_for_width(pane_width) - 2.0 * BUBBLE_PAD_X - extra;
    fixed.min(room.max(0.0))
}

/// The widest a bubble may grow in a pane of
/// `pane_width` points beside `extra` points of row
/// furniture (the avatar seat or the failed disc):
/// 0.72 of the stream the pane leaves beside its
/// margins and the furniture, capped at 620, the
/// egui bubble cap. A channel post takes the whole
/// stream up to 760 instead. An unknown pane keeps
/// the ceiling alone.
#[must_use]
pub fn bubble_max_width(pane_width: f32, extra: f32, channel_post: bool) -> f32 {
    if !pane_width.is_finite() || pane_width <= 0.0 {
        return if channel_post { CHANNEL_POST_MAX_W } else { MAX_BUBBLE_W };
    }
    let stream = (pane_width - 2.0 * stream_margin_for_width(pane_width) - extra).max(0.0);
    if channel_post {
        stream.clamp(0.0, CHANNEL_POST_MAX_W)
    } else {
        (stream * BUBBLE_SHARE).clamp(0.0, MAX_BUBBLE_W)
    }
}

/// The album grid's geometry in a stream of `avail_w`
/// points under a width `cap`: the tile size and the
/// grid's total width, the egui `album_grid_capped`
/// whole. At desktop widths the grid keeps its full
/// 334 pt; as the stream narrows the tiles scale
/// down keeping their aspect, so the album shrinks
/// with the window like a text bubble.
#[must_use]
pub fn album_grid(avail_w: f32, cap: f32) -> (f32, f32, f32) {
    let full_w = ALBUM_TILE_W * 2.0 + ALBUM_GAP;
    let grid_w = if cap > MAX_BUBBLE_W { cap.min(avail_w) } else { full_w.min(cap) }.max(0.0);
    let tile_w = ((grid_w - ALBUM_GAP) / 2.0).max(0.0);
    let tile_h = tile_w * ALBUM_TILE_H / ALBUM_TILE_W;
    (tile_w, tile_h, grid_w)
}

/// The three points of the bubble tail in its own
/// 17 by 9 box, ordered base (on the top edge), tip
/// (past the side edge), side (on the side edge below
/// the top), the egui `tail_points` whole. The box
/// hangs past the sender corner by [`TAIL_REACH`], so
/// the side point stands on the bubble's edge and
/// nothing rises above the top edge.
#[must_use]
pub fn tail_points(outgoing: bool) -> [(f32, f32); 3] {
    if outgoing {
        [
            (0.0, 0.0),
            (TAIL_BASE_INSET + TAIL_REACH, TAIL_TIP_DROP),
            (TAIL_BASE_INSET, TAIL_SIDE_DROP),
        ]
    } else {
        [(TAIL_BASE_INSET + TAIL_REACH, 0.0), (0.0, TAIL_TIP_DROP), (TAIL_REACH, TAIL_SIDE_DROP)]
    }
}

/// The site name shown on a link embed: the URL's
/// host with any "www." prefix dropped, the egui
/// `preview_site` whole. Falls back to the raw
/// string when it has no host shape.
#[must_use]
pub fn preview_site(url: &str) -> String {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = after_scheme.split('/').next().unwrap_or(after_scheme);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// The learn-more span a notice body ends with, as a
/// byte range, when it carries one: the trailing
/// phrase the native card paints bold and makes the
/// card's tap target, the egui `notice_job` set. The
/// last occurrence wins, so a body quoting the phrase
/// earlier still ends on its own span.
#[must_use]
pub fn notice_learn_more_span(body: &str) -> Option<std::ops::Range<usize>> {
    [
        "Click to learn",
        "Tap to learn",
        "Click for more info",
        "Pelajari selengkapnya",
        "mempelajari selengkapnya",
    ]
    .iter()
    .filter_map(|needle| body.rfind(needle).map(|at| at..body.len()))
    .max_by_key(|range| range.start)
}

/// What the pane asks its owner to do. One enum, one callback: the
/// owner maps these onto menus, calls, the info drawer and scroll
/// requests, and this module never learns how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConversationAction {
    /// Header back chevron tapped: return to the panel
    /// page the conversation was opened from. Painted
    /// only in the single-pane modes, where the list is
    /// not beside the conversation (the egui header rule).
    Back,
    /// Avatar or name tapped: open contact/group info.
    OpenInfo,
    /// Header video-call button.
    VideoCall,
    /// Header voice-call button.
    VoiceCall,
    /// Header search-in-chat button.
    Search,
    /// Header overflow button.
    More,
    /// A bubble (or its failed disc) tapped: context menu / resend.
    Message(MessageId),
    /// A bubble pressed at this window point: the menu
    /// anchor the tap that follows opens from.
    MessageAnchor(MessageId, f32, f32),
    /// A voice bubble's play disc tapped: play, pause,
    /// or restart the note.
    VoicePlay(MessageId),
    /// A video bubble's tile tapped: open the viewer
    /// stage on it, the egui tile click. View-once
    /// video never raises this: its sealed row has no
    /// open action.
    OpenVideo(MessageId),
    /// A voice bubble's speed pill tapped: cycle the
    /// per-message playback rate.
    VoiceSpeed(MessageId),
    /// A voice bubble's waveform pressed or dragged:
    /// seek to this fraction of the note, the egui
    /// waveform scrubber. The owner moves the real
    /// playhead; a note with no session begins at the
    /// sought position.
    VoiceSeek(MessageId, f32),
    /// A received document or voice note's download
    /// chip tapped: save the file to the downloads
    /// folder through the owner's one deduped funnel,
    /// the egui chip click.
    DownloadMedia(MessageId),
    /// A poll option row tapped: cast, move or retract
    /// my vote, the egui option click.
    PollVote(MessageId, usize),
    /// The poll's View votes row tapped: expand or
    /// collapse the voter rows.
    TogglePollVotes(MessageId),
    /// A contact card's head or Message row tapped:
    /// open a chat with the card's number, the egui
    /// `ContactMessage`.
    ContactMessage(MessageId),
    /// A contact card's Add to contacts row tapped:
    /// open the prefilled new-contact form, the egui
    /// `ContactAdd`.
    ContactAdd(MessageId),
    /// An event RSVP action tapped.
    EventRsvp(MessageId, EventRsvp),
    /// The event guest stepper tapped, delta -1 or +1:
    /// re-sends my Going answer with the new count.
    EventGuests(MessageId, i32),
    /// The event join link row tapped: open it in the
    /// system handler, on this click only.
    OpenJoinLink(MessageId),
    /// An order card tapped: open its details, the egui
    /// order bubble click.
    OpenOrder(MessageId),
    /// A link run inside a body or caption tapped: the
    /// message and the link's index in body order. The
    /// owner resolves the URL from the raw body and hands
    /// it to the external allowlist, on this click only.
    OpenLink(MessageId, usize),
    /// A link preview card tapped: open the preview's
    /// own URL through the external allowlist, on
    /// this click only, the egui embed click.
    OpenPreviewLink(MessageId),
    /// A notice card carrying a learn-more span
    /// tapped: open the service help page for that
    /// notice kind, on this click only.
    OpenNotice(MessageId),
    /// The synthetic encryption notice at the head
    /// of the stream tapped: open the encryption help
    /// page, on this click only, the egui card.
    OpenEncryptionNotice,
    /// Scroll pill tapped: jump to the newest message.
    ScrollToBottom,
    /// A quote card tapped: travel to the quoted
    /// original, the egui quote jump. The quoting
    /// message rides along so a self-named target
    /// refuses outright, the egui resolver rule.
    QuoteJump(MessageId, MessageId),
    /// Selection bar close tapped: leave Select
    /// messages and drop the picks.
    SelectClose,
    /// Selection bar Copy tapped.
    SelectCopy,
    /// Selection bar Star tapped.
    SelectStar,
    /// Selection bar Delete tapped: arms on the first
    /// tap, deletes for me on the second.
    SelectDelete,
    /// Blocked strip Unblock tapped: unblock the open
    /// direct chat, the egui strip's direct toggle.
    UnblockChat,
    /// Safety card Block tapped: block the open
    /// unknown-business chat, the egui card's direct
    /// toggle with no confirm.
    SafetyBlock,
    /// Safety card Continue tapped: latch the card's
    /// dismissal for this chat for the session, the
    /// egui keep action.
    SafetyKeep,
}

/// Callback into the caller entity, a plain function pointer so the
/// render stays stateless and ownership stays in one place.
pub type ConversationHandler<T> = fn(&mut T, ConversationAction, &mut Context<T>);

/// Focus stop ids for the Select messages bar, the same
/// strings the elements stamp, so the shell registry,
/// the painted ring and the keyboard activation cannot
/// disagree about identity, the chat-list selection
/// pattern.
pub const FOCUS_SELECTION_CLOSE: &str = "message-selection-close";
/// The selection bar's Copy stop.
pub const FOCUS_SELECTION_COPY: &str = "message-selection-copy";
/// The selection bar's Star stop.
pub const FOCUS_SELECTION_STAR: &str = "message-selection-star";
/// The selection bar's Delete stop.
pub const FOCUS_SELECTION_DELETE: &str = "message-selection-delete";

/// The focus stop one bubble's Select messages pick
/// stands on, in conversation order in the registry.
#[must_use]
pub fn selection_pick_focus_stop(id: MessageId) -> String {
    format!("message-selection-pick-{}", id.0)
}

/// The message a pick focus stop names, `None` for the
/// bar stops and every other stop.
#[must_use]
pub fn selection_pick_id(stop: &str) -> Option<MessageId> {
    stop.strip_prefix("message-selection-pick-")?.parse::<u64>().ok().map(MessageId)
}

/// The stream row a pick focus stop stands on, the row
/// Tab must reveal when the walk lands on the pick: the
/// registry registers every bubble, but the bottom
/// aligned virtual list paints only the tail, so the
/// oldest pick sits outside the viewport until the
/// owner scrolls it into view, the egui focused bubble
/// rule. `None` for the bar stops, every other stop,
/// and a pick whose message left the rows.
#[must_use]
pub fn selection_pick_row(rows: &[ConversationRow], stop: &str) -> Option<usize> {
    let id = selection_pick_id(stop)?;
    rows.iter().position(|row| row.contains_message(id))
}

/// The action one selection-bar focus stop activates on
/// Enter or Space, the keyboard door to the same picks
/// the pointer makes. `None` for the bubble picks,
/// whose Enter toggles through [`selection_pick_id`],
/// and for every other stop.
#[must_use]
pub fn selection_control_action(stop: &str) -> Option<ConversationAction> {
    match stop {
        FOCUS_SELECTION_CLOSE => Some(ConversationAction::SelectClose),
        FOCUS_SELECTION_COPY => Some(ConversationAction::SelectCopy),
        FOCUS_SELECTION_STAR => Some(ConversationAction::SelectStar),
        FOCUS_SELECTION_DELETE => Some(ConversationAction::SelectDelete),
        _ => None,
    }
}

/// Focus stop ids for the blocked strip and safety card
/// pills, the same strings the elements stamp, so the
/// shell registry, the painted ring and the keyboard
/// activation cannot disagree about identity, the
/// selection-bar pattern.
pub const FOCUS_BLOCKED_UNBLOCK: &str = "blocked-strip-unblock";
/// The safety card's Block pill stop.
pub const FOCUS_SAFETY_BLOCK: &str = "safety-card-block";
/// The safety card's Continue pill stop.
pub const FOCUS_SAFETY_KEEP: &str = "safety-card-keep";

/// The action one blocked-strip or safety-card pill
/// focus stop activates on Enter or Space, the
/// keyboard door to the same picks the pointer makes.
/// The shell dispatch guards each action to the chat
/// the strip or card still stands over, so a stale
/// ring answers nothing. `None` for every other stop.
#[must_use]
pub fn pill_control_action(stop: &str) -> Option<ConversationAction> {
    match stop {
        FOCUS_BLOCKED_UNBLOCK => Some(ConversationAction::UnblockChat),
        FOCUS_SAFETY_BLOCK => Some(ConversationAction::SafetyBlock),
        FOCUS_SAFETY_KEEP => Some(ConversationAction::SafetyKeep),
        _ => None,
    }
}

/// How far the picked bubble's wash and keyboard ring
/// reach past the bubble rect, the egui overlay's
/// `expand(3.0)`.
pub const SELECTION_OVERLAY_EXPAND: f32 = 3.0;
/// The wash's accent alpha, the egui overlay's
/// unmultiplied 36 over whatever stands behind the
/// bubble, never a mix into the bubble fill.
pub const SELECTION_WASH_ALPHA: u8 = 36;

/// The picked bubble's wash color: the accent at the
/// egui alpha, painted over the expanded bubble rect.
#[must_use]
pub fn selection_wash(accent: crate::theme::Color) -> crate::theme::Color {
    crate::theme::Color::with_alpha(accent.hex, SELECTION_WASH_ALPHA)
}

/// How far the locate wash reaches past the bubble
/// rect, the egui overlay's `expand(3.0)`.
pub const LOCATE_OVERLAY_EXPAND: f32 = 3.0;
/// The locate highlight span in seconds, the ui-kit
/// motion law both shells share: long enough to
/// survive the scroll travel to the target.
pub const LOCATE_HIGHLIGHT_SECS: f64 = 1.8;

/// The wash alpha for a locate highlight `elapsed`
/// seconds in, or `None` once the span is over, the
/// ui-kit `locate_highlight_alpha` whole: animated
/// it fades from 70, with animation off it rests
/// steady at 40 for the same span instead of
/// fading, and the caller wakes once for its end.
#[must_use]
pub fn locate_highlight_alpha(elapsed: f64, animated: bool) -> Option<u8> {
    if !(0.0..LOCATE_HIGHLIGHT_SECS).contains(&elapsed) {
        return None;
    }
    if animated {
        Some(((1.0 - elapsed / LOCATE_HIGHLIGHT_SECS) * 70.0) as u8)
    } else {
        Some(40)
    }
}

/// The locate wash color: the accent at the frame's
/// alpha, painted over the expanded bubble rect,
/// never a mix into the bubble fill.
#[must_use]
pub fn locate_wash(accent: crate::theme::Color, alpha: u8) -> crate::theme::Color {
    crate::theme::Color::with_alpha(accent.hex, alpha)
}

/// The locate wash overlay over its parent rect:
/// expanded past it on every side at the bubble
/// radius grown by the same step, the egui
/// `paint_locate_wash` rect.
fn locate_overlay(theme: Theme, alpha: u8) -> Div {
    div()
        .absolute()
        .left(px(-LOCATE_OVERLAY_EXPAND))
        .top(px(-LOCATE_OVERLAY_EXPAND))
        .right(px(-LOCATE_OVERLAY_EXPAND))
        .bottom(px(-LOCATE_OVERLAY_EXPAND))
        .rounded(px(theme.radius.bubble + 2.0))
        .bg(locate_wash(theme.colors.accent, alpha).gpui())
}

/// The quoted message as a bubble head renders it, resolved at
/// snapshot time so the row never looks anything up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    /// Quoted message, for jump-to-original on the owner side.
    pub id: MessageId,
    /// Quoted sender display name ("You" for outgoing).
    pub sender: String,
    /// The quoted text as it paints, rich markers and
    /// mention display names included; a sealed or deleted
    /// original states its placeholder here instead.
    pub preview: String,
    /// The quoted message's resolved mention spans, so
    /// only tagged mentions paint in the card.
    pub mention_spans: Vec<crate::model::MentionSpan>,
    /// The quoted photo or video, when the loaded
    /// original is one and stands unsealed: the card
    /// paints its thumbnail square at the right edge,
    /// the egui quote block. A text quote, a deleted or
    /// view-once original and an original outside the
    /// loaded window carry none, so no sealed or stale
    /// pixels ever ride the card.
    pub media: Option<QuoteMedia>,
}

/// A quoted photo or video as the quote card paints
/// it: the bytes the original itself carries (the
/// wire thumbnail, or full pixels once the fetch
/// upgraded them), shared behind the model's `Arc`.
/// `None` bytes keep the square footprint standing on
/// the tile ground until pixels land, so the card's
/// geometry never depends on the fetch, the egui
/// rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteMedia {
    /// A quoted photo.
    Photo(Option<PhotoBytes>),
    /// A quoted video, its poster under the play disc.
    Video(Option<PhotoBytes>),
}

impl QuoteMedia {
    /// The thumbnail bytes, when the original carries
    /// any yet.
    #[must_use]
    pub fn bytes(&self) -> Option<&PhotoBytes> {
        match self {
            Self::Photo(bytes) | Self::Video(bytes) => bytes.as_ref(),
        }
    }

    /// Whether the thumbnail wears the play disc.
    #[must_use]
    pub fn is_video(&self) -> bool {
        matches!(self, Self::Video(_))
    }
}

/// One message bubble's snapshot: the message plus the stream
/// context (run position, group sender line, resolved quote) that
/// only neighbouring rows can decide.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageRow {
    /// The message itself.
    pub message: Message,
    /// First bubble of a sender run: carries the tail and the
    /// wider gap above.
    pub first_in_run: bool,
    /// Group sender name line, shown on the first incoming bubble
    /// of a run in a group chat.
    pub sender_name: Option<String>,
    /// Group chat, incoming message: reserve the sender-avatar
    /// column at the bubble's left, so every bubble of a run
    /// aligns on the same edge (the egui stream's
    /// `avatar_column`).
    pub avatar_column: bool,
    /// Paint the sender's avatar in the reserved column: the
    /// last message of an incoming group run, bottom-aligned
    /// with its bubble (the egui stream's `show_avatar`).
    pub show_avatar: bool,
    /// Resolved reply quote, when the message replies to one.
    pub quote: Option<Quote>,
    /// Encoded media bytes for an image or location
    /// message, taken from the message itself
    /// ([`Message::paintable_media_bytes`]) when the row
    /// snapshot is built; [`attach_photo_bytes`] may
    /// still override them with caller-resolved full
    /// pixels. Shared behind the model's `Arc`, so the
    /// row snapshot clone is a refcount, never a copy of
    /// the picture. `None` paints the labelled
    /// placeholder tile, and view-once rows always stand
    /// there.
    pub photo: Option<PhotoBytes>,
    /// The per-message playback rate the speed pill
    /// states, stamped by the shell from its rate map.
    pub voice_speed: VoiceSpeed,
    /// A playback session stands on this note: the
    /// disc shows pause while playing, the pill shows,
    /// and the waveform fill follows the playhead.
    pub voice_session: bool,
    /// The session is audibly playing right now.
    pub voice_playing: bool,
    /// Playhead progress 0.0-1.0 from the output's own
    /// consumption, never a timed estimate.
    pub voice_progress: f32,
    /// The note's bytes are being fetched; the disc
    /// stands dim until playback actually starts.
    pub voice_fetching: bool,
    /// A save of this message's media stands in
    /// flight; its download chip stands dim and a
    /// second tap dispatches nothing, the egui
    /// downloads set stamped by the shell.
    pub media_downloading: bool,
    /// The poll's View votes expansion stands open,
    /// stamped by the shell from its open set.
    pub poll_votes_open: bool,
    /// The open chat is the Meta AI bot (the model's
    /// `meta_ai` flag, stamped at snapshot time): a text
    /// body carrying formulas typesets through `latex`,
    /// the egui `frame.meta_ai` gate. Ordinary chats never
    /// typeset, whatever their bodies carry.
    pub meta_ai: bool,
    /// The open chat is a channel: the bubble takes
    /// the post column's cap instead of the chat
    /// bubble share, the egui channel-post rule.
    pub channel_post: bool,
    /// The message's label tags as (name, palette index)
    /// in label-name order, stamped by the shell from
    /// the port's associations; empty paints no strip,
    /// the egui `message_tags` rule.
    pub label_tags: Vec<(String, i32)>,
}

/// Where the conversation's unread divider sits: a snapshot
/// taken when a chat is opened. `count` is the unread count at
/// open time and `first_unread_id` the earliest message of the
/// trailing unread run. Snapshotting keeps the divider fixed in
/// place while opening clears the live badge underneath it, the
/// egui `UnreadDivider` whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnreadDivider {
    /// Unread count at the moment the chat was opened.
    pub count: u32,
    /// The message the divider is painted above.
    pub first_unread_id: MessageId,
}

/// Computes the unread divider for a conversation being opened:
/// walking from the newest message backwards over incoming
/// messages, the divider belongs above the earliest of the last
/// `unread` of them. `None` when nothing is unread, or when the
/// loaded history holds no incoming message to anchor to, the
/// egui `unread_divider_for` whole (official notices never
/// consume the count).
#[must_use]
pub fn unread_divider_for(unread: u32, messages: &[&Message]) -> Option<UnreadDivider> {
    if unread == 0 {
        return None;
    }
    let mut remaining = unread;
    let mut first = None;
    for message in messages.iter().rev() {
        if remaining == 0 {
            break;
        }
        if !message.is_outgoing() && message.kind != MessageKind::Notice {
            first = Some(message.id);
            remaining -= 1;
        }
    }
    first.map(|first_unread_id| UnreadDivider { count: unread, first_unread_id })
}

/// One row of the conversation stream. Date chips, the unread
/// divider and the encryption notice are rows, not stored
/// messages, exactly like the native stream renders them.
#[derive(Debug, Clone, PartialEq)]
pub enum ConversationRow {
    /// Centered day separator ("Today", "Yesterday", ...).
    DateChip(String),
    /// The unread divider above the first unread message,
    /// carrying the unread count as it stood when the chat
    /// was opened.
    UnreadDivider(u32),
    /// The end-to-end encryption notice card.
    EncryptionNotice,
    /// A participant bubble.
    Message(Box<MessageRow>),
    /// Consecutive photos and videos from one sender
    /// as one album grid card, in stream order; the
    /// first item's run context and the last item's
    /// meta govern the card, the egui album run.
    Album(Vec<MessageRow>),
    /// Typing indicator bubble for the named participant.
    Typing(String),
}

impl ConversationRow {
    /// The message rows this stream row carries: one
    /// for a bubble, the whole run for an album, none
    /// for the system rows. Shell bookkeeping that
    /// walks messages (selection presence, starred
    /// jumps, picks) reads through here so an album
    /// item is never invisible to it.
    #[must_use]
    pub fn message_rows(&self) -> Vec<&MessageRow> {
        match self {
            Self::Message(row) => vec![row],
            Self::Album(items) => items.iter().collect(),
            Self::DateChip(_)
            | Self::UnreadDivider(_)
            | Self::EncryptionNotice
            | Self::Typing(_) => Vec::new(),
        }
    }

    /// Whether this row carries the named message,
    /// as its bubble or inside its album grid.
    #[must_use]
    pub fn contains_message(&self, id: MessageId) -> bool {
        self.message_rows().iter().any(|row| row.message.id == id)
    }
}

/// Builds the row snapshot for one chat: a date chip whenever the
/// day changes, the encryption notice under the first chip, bubbles
/// with run context, and the typing bubble last. Pure, so the
/// stream shape is testable without a window.
#[must_use]
pub fn build_rows(
    chat: &Chat,
    messages: &[&Message],
    now_minutes: i64,
    typing: Option<&str>,
) -> Vec<ConversationRow> {
    build_rows_localized(chat, messages, now_minutes, typing, Locale::default(), None)
}

/// [`build_rows`] in the caller's locale: day chips and the
/// quoted-sender name resolve through `i18n` for `locale`. Pass
/// the same locale to [`Conversation::with_locale`] so the
/// snapshot and the pane agree. `divider` is the unread
/// snapshot the shell took when the chat opened
/// ([`unread_divider_for`]); the row lands above its anchor
/// message and breaks the sender run there, the egui stream
/// rule, so a badge clearing or a message landing mid-view
/// never moves it.
#[must_use]
pub fn build_rows_localized(
    chat: &Chat,
    messages: &[&Message],
    now_minutes: i64,
    typing: Option<&str>,
    locale: Locale,
    divider: Option<UnreadDivider>,
) -> Vec<ConversationRow> {
    let mut rows = Vec::with_capacity(messages.len() + 2);
    let mut last_day: Option<i64> = None;
    let mut notice_placed = false;
    // When the loaded window itself carries the wire's
    // encryption notice, the stored card is the one
    // that renders and the synthetic one stands down,
    // so the notice never appears twice, the egui
    // stream rule.
    let stored_e2e_notice =
        messages.iter().any(|message| message.notice == Some(NoticeKind::Encryption));

    // One message's row snapshot with its run context:
    // a notice is not a participant message, so it
    // breaks a sender group instead of joining it and
    // carries no sender line or avatar seat, the egui
    // `group_key` rule.
    let make_row = |index: usize, message: &Message| -> MessageRow {
        let day = message.sent_at.div_euclid(24 * 60);
        let participant = !matches!(message.kind, MessageKind::Notice | MessageKind::Unsupported);
        let first_in_run = !participant
            || index == 0
            || divider.is_some_and(|divider| divider.first_unread_id == message.id)
            || {
                let prev = messages[index - 1];
                matches!(prev.kind, MessageKind::Notice | MessageKind::Unsupported)
                    || prev.sender != message.sender
                    || prev.sent_at.div_euclid(24 * 60) != day
            };
        let sender_name = match (&message.sender, chat.is_group(), first_in_run, participant) {
            (Sender::Other(name), true, true, true) => Some(name.clone()),
            _ => None,
        };
        // The sender avatar column stands for every
        // incoming group bubble and the disc paints on
        // the run's last one: the next message is
        // another sender, another day, a notice, or
        // there is no next message.
        let avatar_column =
            participant && chat.is_group() && matches!(message.sender, Sender::Other(_));
        let last_in_run = messages.get(index + 1).is_none_or(|next| {
            matches!(next.kind, MessageKind::Notice | MessageKind::Unsupported)
                || next.sender != message.sender
                || next.sent_at.div_euclid(24 * 60) != day
                || divider.is_some_and(|divider| divider.first_unread_id == next.id)
        });
        let quote = message.reply_to.map(|id| resolve_quote(messages, message, id, locale));
        MessageRow {
            message: message.clone(),
            first_in_run,
            sender_name,
            avatar_column,
            show_avatar: avatar_column && last_in_run,
            quote,
            // The tile bytes come from the model, not a
            // caller lookup: the thumbnail the wire
            // carried, or the full pixels once the fetch
            // upgraded them. Only the tile kinds take
            // them; view-once never does.
            photo: match message.kind {
                MessageKind::Image | MessageKind::Video | MessageKind::Location => {
                    message.paintable_media_bytes().cloned()
                }
                _ => None,
            },
            voice_speed: VoiceSpeed::default(),
            voice_session: false,
            voice_playing: false,
            voice_progress: 0.0,
            voice_fetching: false,
            media_downloading: false,
            poll_votes_open: false,
            meta_ai: chat.meta_ai,
            channel_post: chat.kind == ChatKind::Channel,
            label_tags: Vec::new(),
        }
    };

    let mut index = 0;
    while index < messages.len() {
        let message = messages[index];
        let day = message.sent_at.div_euclid(24 * 60);
        if last_day != Some(day) {
            rows.push(ConversationRow::DateChip(day_label(message.sent_at, now_minutes, locale)));
            last_day = Some(day);
            if !notice_placed && !stored_e2e_notice {
                rows.push(ConversationRow::EncryptionNotice);
                notice_placed = true;
            }
        }
        // Album: two or more consecutive photos or
        // videos from the same sender collapse into one
        // grid card; the run is consumed in one step,
        // the egui stream rule.
        let run = album_run_len(messages, index);
        // The unread divider stands above its anchor
        // message, under any day chip or notice the same
        // message opened with, the egui stream order. An
        // anchor inside an album run stands above the
        // whole grid card, which is where the run's first
        // unread photo paints.
        if let Some(divider) = divider.filter(|divider| {
            messages[index..index + run].iter().any(|message| message.id == divider.first_unread_id)
        }) {
            rows.push(ConversationRow::UnreadDivider(divider.count));
        }
        if run >= 2 {
            let items = (index..index + run).map(|i| make_row(i, messages[i])).collect();
            rows.push(ConversationRow::Album(items));
            index += run;
            continue;
        }
        rows.push(ConversationRow::Message(Box::new(make_row(index, message))));
        index += 1;
    }

    if !notice_placed && !stored_e2e_notice {
        // An empty conversation still opens on the
        // notice, under today's chip, like the native
        // pane.
        if rows.is_empty() {
            rows.push(ConversationRow::DateChip(day_label(now_minutes, now_minutes, locale)));
        }
        rows.push(ConversationRow::EncryptionNotice);
    }
    if let Some(name) = typing {
        rows.push(ConversationRow::Typing(name.to_owned()));
    }
    rows
}

/// Whether a message can sit inside an album grid: a
/// plain photo or video, not the view-once kind
/// (those carry their own open-once flow), not a
/// tombstone, and not a reply (a quote makes the
/// bubble stand alone), the egui `is_album_item`.
fn is_album_item(message: &Message) -> bool {
    matches!(message.kind, MessageKind::Image | MessageKind::Video)
        && !message.view_once
        && !message.deleted
        && message.reply_to.is_none()
        && message.quoted_body.is_none()
}

/// The length of the album run starting at `start`:
/// consecutive photos or videos from the same sender
/// on the same day with no quote of their own, the
/// egui `album_run_len`. Runs shorter than two never
/// reach the grid; the caller draws a normal bubble.
fn album_run_len(messages: &[&Message], start: usize) -> usize {
    let first = messages[start];
    if !is_album_item(first) {
        return 1;
    }
    let day = first.sent_at.div_euclid(24 * 60);
    let mut n = 1;
    while start + n < messages.len() {
        let next = messages[start + n];
        if !is_album_item(next)
            || next.sender != first.sender
            || next.sent_at.div_euclid(24 * 60) != day
        {
            break;
        }
        n += 1;
    }
    n
}

/// The album caption: the first non-empty caption
/// among the items, photo or video alike. An album
/// whose only caption rides a video still shows it
/// under the grid, the egui `album_caption`.
fn album_caption(items: &[MessageRow]) -> Option<&MessageRow> {
    items.iter().find(|row| !row.message.body.is_empty())
}

/// Override the image rows' bytes with caller-resolved
/// full pixels, keyed by message id, for a caller whose
/// media store stands outside the port model. The rows
/// already carry the model's own thumbnail bytes from
/// [`build_rows`], so a lookup miss keeps those standing
/// instead of clearing back to the placeholder; only a
/// resolved answer replaces them. View-once rows never
/// take bytes here either, and bytes no known format
/// claims paint the placeholder (the sniffer decides at
/// paint, never a broken image).
pub fn attach_photo_bytes(
    rows: &mut [ConversationRow],
    lookup: impl Fn(MessageId) -> Option<PhotoBytes>,
) {
    for row in rows {
        let items: &mut [MessageRow] = match row {
            ConversationRow::Message(row) => std::slice::from_mut(row.as_mut()),
            ConversationRow::Album(items) => items,
            _ => continue,
        };
        for row in items {
            if row.message.kind == MessageKind::Image && !row.message.view_once {
                if let Some(bytes) = lookup(row.message.id) {
                    row.photo = Some(bytes);
                }
            }
        }
    }
}

/// The photo message ids a shown-row fetch should ask
/// about, in stream order: every image row that is not
/// view-once. The adapter's fetch marks deduplicate
/// in-flight, landed, and failed fetches, so the caller
/// asks for every shown row on every rebuild, the same
/// contract as the contact-details fetch; view-once rows
/// are excluded here and refused again in the adapter.
#[must_use]
pub fn shown_photo_ids(rows: &[ConversationRow]) -> Vec<MessageId> {
    rows.iter()
        .flat_map(|row| row.message_rows())
        .filter(|row| row.message.kind == MessageKind::Image && !row.message.view_once)
        .map(|row| row.message.id)
        .collect()
}

/// The video message ids a shown-row poster fetch
/// should ask about, in stream order: every video row
/// that is not view-once and stands on no poster yet.
/// The adapter's fetch marks deduplicate, so the
/// caller asks for every shown row on every rebuild,
/// the photo contract; view-once rows are excluded
/// here and refused again in the adapter.
#[must_use]
pub fn shown_video_ids(rows: &[ConversationRow]) -> Vec<MessageId> {
    rows.iter()
        .flat_map(|row| row.message_rows())
        .filter(|row| {
            row.message.kind == MessageKind::Video && !row.message.view_once && row.photo.is_none()
        })
        .map(|row| row.message.id)
        .collect()
}

/// How many voice notes auto-download prefetches at
/// once: the shell byte cache's own bound, so a long
/// history never queues downloads the cache would
/// evict before a tap.
pub const VOICE_PREFETCH_LIMIT: usize = 8;

/// The voice message ids an auto-download prefetch
/// should ask about: the most recent shown voice rows
/// whose bytes the shell does not hold yet, capped at
/// [`VOICE_PREFETCH_LIMIT`]. View-once notes never
/// prefetch, and the adapter's per-message mark keeps
/// each ask once-only.
#[must_use]
pub fn shown_voice_ids(
    rows: &[ConversationRow],
    held: impl Fn(MessageId) -> bool,
) -> Vec<MessageId> {
    let mut ids: Vec<MessageId> = rows
        .iter()
        .rev()
        .flat_map(|row| row.message_rows())
        .filter(|row| {
            row.message.kind == MessageKind::Voice
                && !row.message.view_once
                && !held(row.message.id)
        })
        .map(|row| row.message.id)
        .take(VOICE_PREFETCH_LIMIT)
        .collect();
    ids.reverse();
    ids
}

/// The GIF tile that owns the one looping player:
/// the first visible GIF in stream order, the egui
/// stream rule where the shared player animates one
/// GIF at a time and the rest keep their posters.
/// `visible` answers for a row index from the list's
/// own viewport query, so a GIF above or below the
/// viewport, or one the list has not measured yet,
/// never owns the player and never asks for its
/// bytes. Inside an album only a shown tile can own
/// it: a GIF past the grid (under or behind the `+N`
/// overlay) paints no frame, so naming it would waste
/// the player and starve a later visible GIF. A
/// view-once GIF is sealed whole: it is
/// never the candidate, so nothing fetches, decodes
/// or loops it, and its row stands sealed as ever.
#[must_use]
pub fn gif_tile_candidate(
    rows: &[ConversationRow],
    visible: impl Fn(usize) -> bool,
) -> Option<(usize, MessageId)> {
    rows.iter().enumerate().find_map(|(index, row)| {
        if !visible(index) {
            return None;
        }
        let shown: &[MessageRow] = match row {
            ConversationRow::Album(items) => &items[..items.len().min(ALBUM_MAX_TILES)],
            ConversationRow::Message(row) => std::slice::from_ref(row.as_ref()),
            _ => &[],
        };
        shown
            .iter()
            .find(|row| {
                row.message.kind == MessageKind::Video
                    && row.message.gif_playback
                    && !row.message.view_once
            })
            .map(|row| (index, row.message.id))
    })
}

/// The model's day label with its two named days localized;
/// older days keep the model's date text.
fn day_label(minutes: i64, now: i64, locale: Locale) -> String {
    match format_day_label(minutes, now).as_str() {
        "Today" => i18n::t("time.today", locale).to_owned(),
        "Yesterday" => i18n::t("time.yesterday", locale).to_owned(),
        label => label.to_owned(),
    }
}

fn resolve_quote(messages: &[&Message], message: &Message, id: MessageId, locale: Locale) -> Quote {
    match messages.iter().find(|candidate| candidate.id == id) {
        // The loaded original as it stands now: an edited
        // target quotes its edited text, a deleted one
        // its placeholder, a view-once one its kind label
        // alone (`preview_in` is sealed-safe). Media with a
        // caption keeps its kind label, and a document its
        // file name, ahead of the rich caption; the mention
        // ranges shift by the label prefix.
        Some(quoted) => {
            let (preview, mention_spans) = if quoted.deleted
                || quoted.view_once
                || quoted.display_text().is_empty()
            {
                (quoted.preview_in(locale), Vec::new())
            } else {
                let label = match quoted.kind {
                    MessageKind::Image => Some(i18n::t("message.photo", locale).to_owned()),
                    MessageKind::Video => Some(i18n::t("message.video", locale).to_owned()),
                    MessageKind::Voice => Some(i18n::t("voice.record_label", locale).to_owned()),
                    MessageKind::Location => Some(i18n::t("attach.location", locale).to_owned()),
                    MessageKind::Document => Some(match &quoted.document_name {
                        Some(name) if !name.is_empty() => {
                            format!("{}: {name}", i18n::t("message.document", locale))
                        }
                        _ => i18n::t("message.document", locale).to_owned(),
                    }),
                    MessageKind::Text
                    | MessageKind::Contact
                    | MessageKind::Unsupported
                    | MessageKind::Poll
                    | MessageKind::Event
                    | MessageKind::Order
                    | MessageKind::Notice => None,
                };
                match label {
                    Some(label) => {
                        let prefix = format!("{label}: ");
                        let spans = quoted
                            .mention_spans
                            .iter()
                            .map(|span| span.shifted(prefix.len()))
                            .collect();
                        (format!("{prefix}{}", quoted.display_text()), spans)
                    }
                    None => (quoted.display_text().to_owned(), quoted.mention_spans.clone()),
                }
            };
            Quote {
                id,
                sender: match &quoted.sender {
                    Sender::Me => i18n::t("profile.you", locale).to_owned(),
                    Sender::Other(name) => name.clone(),
                },
                preview,
                mention_spans,
                // The thumbnail square stands for a
                // loaded photo or video original alone;
                // a tombstone and a sealed view-once
                // original state their placeholder in
                // text and paint no pixels.
                media: if quoted.deleted || quoted.view_once {
                    None
                } else {
                    match quoted.kind {
                        MessageKind::Image => {
                            Some(QuoteMedia::Photo(quoted.paintable_media_bytes().cloned()))
                        }
                        MessageKind::Video => {
                            Some(QuoteMedia::Video(quoted.paintable_media_bytes().cloned()))
                        }
                        _ => None,
                    }
                },
            }
        }
        // The original is outside the loaded window: the
        // excerpt the wire itself carried paints, and
        // only a quote with no stated excerpt says so
        // instead of inventing a body.
        None => Quote {
            id,
            sender: message.quoted_sender.clone().unwrap_or_default(),
            preview: message
                .quoted_body
                .clone()
                .unwrap_or_else(|| i18n::t("message.original_unavailable", locale).to_owned()),
            // The wire excerpt carries no mention metadata
            // for the quoted message, so its @ text is plain.
            mention_spans: Vec::new(),
            // No loaded original, no thumbnail: the
            // excerpt alone paints until the archive
            // row lands in the window.
            media: None,
        },
    }
}

/// The chat-log list configuration: bottom-anchored, following the
/// tail, with overdraw so bubbles scrolling in are already measured.
/// Store the result on the caller entity and pass a clone to
/// [`Conversation::render`] each frame; clones share the state.
#[must_use]
pub fn new_list_state(row_count: usize) -> ListState {
    let state = ListState::new(row_count, ListAlignment::Bottom, px(400.0));
    state.set_follow_mode(FollowMode::Tail);
    state
}

/// Whether the scroll-to-bottom pill should show: only once the
/// list is known to be away from its end. Before the first paint
/// the answer is unknown and the pill stays hidden.
#[must_use]
pub fn should_show_scroll_pill(state: &ListState) -> bool {
    state.is_scrolled_to_end() == Some(false)
}

/// Jumps to the newest row and resumes tail-following. The owner
/// calls this for [`ConversationAction::ScrollToBottom`], then
/// notifies.
pub fn scroll_to_bottom(state: &ListState) {
    state.scroll_to_end();
    state.set_follow_mode(FollowMode::Tail);
}

/// Everything one frame of the pane reads. Build it fresh in the
/// owner's render; nothing here outlives the frame except the row
/// snapshot and list state the owner already holds.
pub struct Conversation<'a> {
    /// Token table for the active scheme.
    pub theme: Theme,
    /// The open chat, or `None` for the empty right pane.
    pub chat: Option<&'a Chat>,
    /// Row snapshot from [`build_rows`].
    pub rows: Rc<Vec<ConversationRow>>,
    /// Owner-held list state, cloned in.
    pub list_state: ListState,
    /// Typing participant, overriding the header presence line.
    /// The matching typing row comes through `rows`.
    pub typing: Option<&'a str>,
    /// Show the floating scroll-to-bottom pill.
    pub show_scroll_pill: bool,
    /// Unread count badged on the pill.
    pub unread_below: u32,
    /// Locale core strings and accessibility labels resolve in.
    pub locale: Locale,
    /// Stream side margin for the pane width the shell paints.
    pub stream_margin: f32,
    /// The pane width the shell paints, zero while
    /// unknown; the poll and event cards cap their
    /// fixed measure against it.
    pub pane_width: f32,
    /// The picked chat wallpaper photo, painted cover-fit
    /// behind the message stream. `None` paints the theme
    /// chat ground (which the shell already tinted to the
    /// standing wallpaper choice).
    pub wallpaper_photo: Option<ImageSource>,
    /// The looping GIF tile's presented frame, keyed
    /// by its message: the shell's one tile player
    /// paints over that tile's poster, badge standing,
    /// the egui in-place animation. `None` leaves
    /// every GIF tile on its poster.
    pub gif_frame: Option<(MessageId, ImageSource)>,
    /// Paint the WhatsApp doodle tile behind the
    /// stream (Settings > Chats, on by default).
    pub chat_doodle: bool,
    /// The pane height the doodle grid covers beside
    /// `pane_width`, the actual painted size the
    /// caller measured; zero or non-finite covers
    /// nothing.
    pub pane_height: f32,
    /// Chat font size step in points (14, 16 or 18);
    /// message body text scales from the 16 default.
    pub font_size_points: u32,
    /// The standing Select messages mode for this chat,
    /// when it stands: the selection bar paints under
    /// the header and every bubble carries its checkbox.
    /// The caller passes it only for the chat it was
    /// made in; a bubble tap then toggles the pick
    /// through the same `Message` action the owner
    /// already answers, and the owner suppresses every
    /// other bubble action while it stands.
    pub selection: Option<&'a MessageSelection>,
    /// The shell's standing keyboard focus stop, so the
    /// selection bar and the picked bubble under the
    /// ring paint it, the chat-list pattern.
    pub focused_stop: Option<&'a str>,
    /// The locate highlight standing on one message
    /// of this chat: its id and the wash alpha this
    /// frame paints. The caller arms it on a jump
    /// landing and clears it at the span's end, the
    /// egui highlight state whole.
    pub locate_highlight: Option<(MessageId, u8)>,
    /// The account's own profile name, for the self
    /// chat's header title (the own name plus the
    /// localized "(You)" suffix, the egui
    /// `display_chat_title`); empty or the placeholder
    /// default falls back to the stored title inside
    /// the shared rule.
    pub own_profile_name: &'a str,
    /// Paint the header back chevron before the avatar:
    /// the single-pane modes only, where the panel page
    /// is not beside the conversation. Two-pane never
    /// paints it, the list itself is the way back.
    pub show_back: bool,
}

impl<'a> Conversation<'a> {
    /// A pane at rest: no typing, pill hidden, no unread badge.
    #[must_use]
    pub fn new(
        theme: Theme,
        chat: Option<&'a Chat>,
        rows: Rc<Vec<ConversationRow>>,
        list_state: ListState,
    ) -> Self {
        Self {
            theme,
            chat,
            rows,
            list_state,
            typing: None,
            show_scroll_pill: false,
            unread_below: 0,
            locale: Locale::default(),
            stream_margin: STREAM_MARGIN,
            pane_width: 0.0,
            wallpaper_photo: None,
            gif_frame: None,
            chat_doodle: true,
            pane_height: 0.0,
            font_size_points: 16,
            selection: None,
            focused_stop: None,
            locate_highlight: None,
            own_profile_name: "",
            show_back: false,
        }
    }

    /// The same pane in `locale`; pair with
    /// [`build_rows_localized`] in the same locale.
    #[must_use]
    pub fn with_locale(mut self, locale: Locale) -> Self {
        self.locale = locale;
        self
    }

    /// The same pane at a known size, so the stream
    /// margin follows the egui clamp instead of the
    /// desktop fallback and the doodle grid covers
    /// the bounds the caller measured (the shell
    /// passes the pane width and the window height;
    /// the layer clips the surplus).
    #[must_use]
    pub fn with_pane_size(mut self, pane_width: f32, pane_height: f32) -> Self {
        self.stream_margin = stream_margin_for_width(pane_width);
        self.pane_width = pane_width;
        self.pane_height = pane_height;
        self
    }

    /// Builds the pane: header, virtualized stream, scroll pill.
    /// With no chat open this is the native empty right side.
    pub fn render<T: 'static>(self, cx: &mut Context<T>, on_action: ConversationHandler<T>) -> Div {
        let theme = scaled_theme(self.theme, self.font_size_points);
        let locale = self.locale;
        let Some(chat) = self.chat else {
            return empty_pane(theme, locale);
        };

        let weak = cx.entity().downgrade();
        let rows = self.rows.clone();
        let margin = self.stream_margin;
        let pane_width = self.pane_width;
        let gif_frame = self.gif_frame.clone();
        // The picked set rides into the list closure by
        // value: the callback is 'static and cannot
        // borrow the selection.
        let selected: Option<Rc<HashSet<MessageId>>> =
            self.selection.map(|selection| Rc::new(selection.selected().clone()));
        let focused_pick = self.focused_stop.and_then(selection_pick_id);
        let locate = self.locate_highlight;
        let focused_stop = self.focused_stop;
        let stream = list(self.list_state.clone(), move |index, _window, _app| {
            let row = &rows[index];
            let room = StreamRoom {
                margin,
                pane_width,
                extra: 0.0,
                selected: selected.as_deref(),
                focused_pick,
                locate,
            };
            row_element(theme, row, locale, room, &weak, on_action, gif_frame.as_ref())
                .into_any_element()
        })
        .flex_1()
        .w_full();

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_chat.gpui())
            .child(header(
                theme,
                chat,
                self.own_profile_name,
                self.typing,
                locale,
                self.show_back,
                focused_stop,
                cx,
                on_action,
            ))
            .when_some(self.selection, |pane, selection| {
                pane.child(selection_bar(theme, selection, locale, focused_stop, cx, on_action))
            })
            .when(blocked_strip_stands(chat), |pane| {
                pane.child(blocked_strip(theme, locale, focused_stop, cx, on_action))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .when(self.chat_doodle && self.wallpaper_photo.is_none(), |pane| {
                        pane.child(doodle_layer(theme, self.pane_width, self.pane_height))
                    })
                    .when_some(self.wallpaper_photo.clone(), |pane, source| {
                        crate::asset_cache::touch(&source, crate::asset_cache::ImageClass::Media);
                        pane.child(
                            img(source)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .child(stream)
                    .when(self.show_scroll_pill, |pane| {
                        pane.child(scroll_pill(
                            theme,
                            self.unread_below,
                            locale,
                            margin,
                            cx,
                            on_action,
                        ))
                    }),
            )
    }
}

/// The theme at one chat font size step: message body
/// text and its leading scale from the 16 pt default,
/// every other rung standing. Pure, so the step seam
/// tests without a window.
#[must_use]
pub fn scaled_theme(mut theme: Theme, font_size_points: u32) -> Theme {
    let scale = font_size_points as f32 / 16.0;
    theme.type_scale.body *= scale;
    theme.type_scale.leading_body *= scale;
    theme
}

/// The vendored WhatsApp doodle tiles, held by the
/// shared ui-kit crate both shells paint from
/// (sourcing record in its doodle module): dark
/// 540x981 white ink, light 550x999 black ink,
/// attenuated to the WDS chat foreground wallpaper
/// token exactly as egui does. The bytes ride a path
/// include because depending on ui-kit would pull
/// egui into this build.
const DOODLE_DARK_PNG: &[u8] = include_bytes!("../../ui-kit/assets/doodle-dark.png");
const DOODLE_LIGHT_PNG: &[u8] = include_bytes!("../../ui-kit/assets/doodle-light.png");

fn doodle_source(dark: bool) -> Option<ImageSource> {
    thread_local! {
        static CACHE: RefCell<Option<(Option<ImageSource>, Option<ImageSource>)>> =
            const { RefCell::new(None) };
    }
    CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let build = |png: &[u8], ink: [u8; 3], peak_alpha: f32| {
                let rgba = image::load_from_memory(png).ok()?.to_rgba8();
                let peak = rgba.pixels().map(|p| p[3]).max().unwrap_or(0) as f32 / 255.0;
                if peak <= 0.0 {
                    return None;
                }
                let scale = peak_alpha / peak;
                let mut out = image::RgbaImage::new(rgba.width(), rgba.height());
                for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
                    let a = (src[3] as f32 * scale).round().clamp(0.0, 255.0) as u8;
                    *dst = image::Rgba([ink[0], ink[1], ink[2], a]);
                }
                Some(ImageSource::Render(std::sync::Arc::new(gpui::RenderImage::new(vec![
                    image::Frame::new(out),
                ]))))
            };
            *slot = Some((
                build(DOODLE_DARK_PNG, [255, 255, 255], 0.10),
                build(DOODLE_LIGHT_PNG, [0xEA, 0xE0, 0xD3], 1.0),
            ));
        }
        let (dark_tile, light_tile) = slot.as_ref()?;
        if dark {
            dark_tile.clone()
        } else {
            light_tile.clone()
        }
    })
}

/// The tile origins covering a `width` by `height`
/// pane at natural tile size, anchored top-left and
/// stepping until the bottom-right is covered, the
/// egui `tile_origins` rule. Degenerate or
/// non-finite sizes cover nothing, and a grid past
/// the ui-kit tile cap covers nothing rather than
/// stalling the frame.
#[must_use]
pub fn doodle_origins(width: f32, height: f32, tile_w: f32, tile_h: f32) -> Vec<(f32, f32)> {
    if !width.is_finite()
        || !height.is_finite()
        || !tile_w.is_finite()
        || !tile_h.is_finite()
        || width <= 0.0
        || height <= 0.0
        || tile_w <= 0.0
        || tile_h <= 0.0
    {
        return Vec::new();
    }
    let columns = (width / tile_w).ceil();
    let rows = (height / tile_h).ceil();
    if !columns.is_finite() || !rows.is_finite() || columns * rows > 10_000.0 {
        return Vec::new();
    }
    let (columns, rows) = (columns as usize, rows as usize);
    let mut origins = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for col in 0..columns {
            origins.push((col as f32 * tile_w, row as f32 * tile_h));
        }
    }
    origins
}

/// The doodle tiled at natural size behind the
/// stream, columns and rows derived from the pane
/// bounds the caller measured, clipped by the layer
/// itself, the egui rect rule.
fn doodle_layer(theme: Theme, width: f32, height: f32) -> Div {
    let dark = theme.scheme == crate::theme::Scheme::Dark;
    let (tile_w, tile_h) = if dark { (540.0, 981.0) } else { (550.0, 999.0) };
    let mut layer = div().absolute().inset_0().overflow_hidden();
    if let Some(source) = doodle_source(dark) {
        for (x, y) in doodle_origins(width, height, tile_w, tile_h) {
            layer = layer.child(
                img(source.clone()).absolute().left(px(x)).top(px(y)).w(px(tile_w)).h(px(tile_h)),
            );
        }
    }
    layer
}

/// Whether the blocked strip stands under the header:
/// a blocked direct chat only, the egui
/// `draw_blocked_strip` gate. A blocked group or
/// channel never paints it; their block state speaks
/// on their own surfaces.
#[must_use]
pub fn blocked_strip_stands(chat: &Chat) -> bool {
    chat.kind == ChatKind::Direct && chat.blocked
}

/// A blocked direct chat's strip under the header,
/// with the way back right there, the egui strip
/// whole: the panel-alt ground, the centred note at
/// 12 pt in the secondary ink, and the secondary
/// Unblock pill beside it (the search-rung fill, the
/// 40 pt pill, the 14 pt medium label). The
/// conversation stays readable and the history stays
/// put; the strip just stops it presenting as a
/// normal conversation.
fn blocked_strip<T: 'static>(
    theme: Theme,
    locale: Locale,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let label = i18n::t("common.unblock", locale);
    div()
        .flex_none()
        .px(px(12.0))
        .py(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .bg(colors.bg_panel_alt.gpui())
        .child(
            div()
                .text_size(px(12.0))
                .text_color(colors.text_secondary.gpui())
                .child(i18n::t("conversation.blocked_note", locale)),
        )
        .child(
            a11y::button(label)
                .apply(
                    div()
                        .id(FOCUS_BLOCKED_UNBLOCK)
                        .h(px(40.0))
                        .flex_none()
                        .px(px(16.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(colors.bg_search.gpui())
                        .when(focused_stop == Some(FOCUS_BLOCKED_UNBLOCK), |pill| {
                            pill.border_2().border_color(colors.focus_ring.gpui())
                        })
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary.gpui())
                        .cursor_pointer()
                        .child(label),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, ConversationAction::UnblockChat, cx);
                })),
        )
}

/// Whether the unknown-business safety card is a
/// candidate over the composer, every egui
/// `unknown_business_safety_card` condition but the
/// fetched business profile: a direct chat whose peer
/// is not in the saved contacts, is not blocked, was
/// not dismissed with the keep action, and carries no
/// outgoing message in the loaded window, so the user
/// has not replied. The candidate arms the profile
/// fetch; only its Loaded answer lets the card stand,
/// an unproven business never shows it.
#[must_use]
pub fn safety_card_candidate(chat: &Chat, dismissed: bool, has_outgoing: bool) -> bool {
    chat.kind == ChatKind::Direct && !chat.saved && !chat.blocked && !dismissed && !has_outgoing
}

/// Whether the safety card stands: a candidate whose
/// business profile fetched Loaded, the egui trigger
/// whole.
#[must_use]
pub fn safety_card_stands(
    chat: &Chat,
    business_loaded: bool,
    dismissed: bool,
    has_outgoing: bool,
) -> bool {
    business_loaded && safety_card_candidate(chat, dismissed, has_outgoing)
}

/// The unknown-business safety card over the composer,
/// the egui card whole: a full-width card on the
/// incoming-bubble ground at the panel radius with the
/// hairline border, its text at 15 pt on the left and
/// the two outline pills on the right, Block in the
/// danger tone with the block mark, Continue in the
/// accent tone with the check-circle mark, each pill
/// 36 pt at the full radius with an 18 pt mark, a 6 pt
/// gap and the 14 pt medium label. Narrow panes stack:
/// the text keeps a 240 pt floor before it starves into
/// a word-per-line column, so the pills wrap to their
/// own row under it, right-aligned, the native phone
/// arrangement. `card_width` is the width the caller
/// paints the card at, so the floor never overflows a
/// pane narrower than the floor itself.
pub fn safety_card<T: 'static>(
    theme: Theme,
    locale: Locale,
    card_width: f32,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let hover = if theme.scheme == crate::theme::Scheme::Dark {
        colors.bubble_in.mix(crate::theme::Color::opaque(0xff_ffff), 0.12)
    } else {
        colors.bubble_in.mix(crate::theme::Color::opaque(0x00_0000), 0.12)
    };
    let pill = |id: &'static str,
                icon: Icon,
                label: &'static str,
                tone: crate::theme::Color,
                action: ConversationAction| {
        a11y::button(label)
            .apply(
                div()
                    .id(id)
                    .h(px(36.0))
                    .flex_none()
                    .px(px(12.0))
                    .rounded(px(18.0))
                    .border_1()
                    .border_color(colors.border.gpui())
                    .when(focused_stop == Some(id), |pill| {
                        pill.border_2().border_color(colors.focus_ring.gpui())
                    })
                    .bg(colors.bubble_in.gpui())
                    .hover(move |style| style.bg(hover.gpui()))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tone.gpui())
                    .cursor_pointer()
                    .child(icons::element_resting(icon, 18.0, tone))
                    .child(label),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }))
    };
    div()
        .w_full()
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(theme.radius.panel))
        .border_1()
        .border_color(colors.border.gpui())
        .bg(colors.bubble_in.gpui())
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(16.0))
        .gap_y(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px((card_width - 32.0).clamp(48.0, 240.0)))
                .text_size(px(15.0))
                .text_color(colors.text_primary.gpui())
                .child(i18n::t("conversation.unknown_business_safety", locale)),
        )
        .child(
            div()
                .flex_none()
                .ml_auto()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(pill(
                    FOCUS_SAFETY_BLOCK,
                    Icon::Block,
                    i18n::t("conversation.safety_block", locale),
                    colors.danger,
                    ConversationAction::SafetyBlock,
                ))
                .child(pill(
                    FOCUS_SAFETY_KEEP,
                    Icon::CheckCircle,
                    i18n::t("conversation.safety_keep", locale),
                    colors.accent,
                    ConversationAction::SafetyKeep,
                )),
        )
}

/// The Select messages bar under the header while the
/// mode stands: close, the live count, and the bulk
/// actions right-aligned in native order (Copy, Star,
/// Delete), each disabled at an empty pick. Delete
/// arms on the first tap and its label becomes the
/// confirm, the egui bar whole.
fn selection_bar<T: 'static>(
    theme: Theme,
    selection: &MessageSelection,
    locale: Locale,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let count = selection.count();
    let enabled = count > 0;
    let action_button =
        |id: &'static str, label: String, danger: bool, action: ConversationAction| {
            let ink = if !enabled {
                colors.text_faint
            } else if danger {
                colors.danger
            } else {
                colors.text_primary
            };
            a11y::button(label.clone())
                .apply(
                    div()
                        .id(id)
                        .px(px(theme.spacing.s3))
                        .py(px(theme.spacing.s1_5))
                        .rounded(px(theme.radius.micro))
                        .bg(colors.bg_panel.gpui())
                        .border_1()
                        .border_color(colors.border.gpui())
                        .when(focused_stop == Some(id), |button| {
                            button.border_2().border_color(colors.focus_ring.gpui())
                        })
                        .text_size(px(theme.type_scale.body2))
                        .text_color(ink.gpui())
                        .when(enabled, |button| button.cursor_pointer())
                        .child(label),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    if enabled {
                        on_action(this, action, cx);
                    }
                }))
        };
    div()
        .flex_none()
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s1_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .bg(colors.bg_panel_alt.gpui())
        .border_b_1()
        .border_color(colors.border.gpui())
        .child(
            a11y::button(i18n::t("common.close", locale))
                .apply(
                    div()
                        .id(FOCUS_SELECTION_CLOSE)
                        .size(px(28.0))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(focused_stop == Some(FOCUS_SELECTION_CLOSE), |disc| {
                            disc.border_2().border_color(colors.focus_ring.gpui())
                        })
                        .child(icons::element_resting(
                            Icon::X,
                            icons::SIZE_ROW,
                            colors.text_secondary,
                        )),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, ConversationAction::SelectClose, cx);
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(colors.text_primary.gpui())
                .child(i18n::tf(
                    "conversation.selected_count",
                    locale,
                    &[("count", &count.to_string())],
                )),
        )
        .child(action_button(
            FOCUS_SELECTION_COPY,
            i18n::t("conversation.copy_selected", locale).to_owned(),
            false,
            ConversationAction::SelectCopy,
        ))
        .child(action_button(
            FOCUS_SELECTION_STAR,
            i18n::t("conversation.star_selected", locale).to_owned(),
            false,
            ConversationAction::SelectStar,
        ))
        .child(action_button(
            FOCUS_SELECTION_DELETE,
            i18n::t(
                if selection.delete_armed {
                    "conversation.delete_selected_confirm"
                } else {
                    "conversation.delete_selected"
                },
                locale,
            )
            .to_owned(),
            true,
            ConversationAction::SelectDelete,
        ))
}

/// The checkbox disc at a bubble's top-left while
/// Select messages stands: accent filled with the
/// check when picked, panel filled with the faint ring
/// when not, the egui overlay disc.
fn select_disc(theme: Theme, picked: bool) -> Div {
    let colors = theme.colors;
    div()
        .absolute()
        .left(px(-8.0))
        .top(px(-8.0))
        .size(px(20.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if picked { colors.accent } else { colors.bg_panel }.gpui())
        .border_1()
        .border_color(if picked { colors.accent } else { colors.text_faint }.gpui())
        .when(picked, |disc| {
            disc.child(icons::element_resting(Icon::Check, 13.0, colors.on_accent))
        })
}

// ----------------------------------------------------------------
// Header
// ----------------------------------------------------------------

/// The header action row for one chat, in native order.
/// Channels, broadcasts and the Meta AI bot take no
/// calls, so their headers offer no call actions at all
/// (the egui header rule) instead of buttons that would
/// silently refuse; search and the overflow stay.
#[must_use]
pub fn header_actions(chat: &Chat) -> Vec<ConversationAction> {
    if chat.meta_ai || matches!(chat.kind, ChatKind::Channel | ChatKind::Broadcast) {
        vec![ConversationAction::Search, ConversationAction::More]
    } else {
        vec![
            ConversationAction::VideoCall,
            ConversationAction::VoiceCall,
            ConversationAction::Search,
            ConversationAction::More,
        ]
    }
}

/// Whether the verified badge stands beside the header
/// title: the chat record's own verified standing whole,
/// the egui header read. The live adapter stamps it from
/// the envelope's asserted top tier for a business, the
/// channel record's server flag, and the bot flag for
/// Meta AI, so a certified business name alone never
/// badges and every kind that carries the standing
/// paints it in the 16 pt seat at 15 pt in the badge
/// fill, the egui geometry.
#[must_use]
pub fn header_badge_stands(chat: &Chat) -> bool {
    chat.verified
}

#[allow(clippy::too_many_arguments)]
fn header<T: 'static>(
    theme: Theme,
    chat: &Chat,
    own_profile_name: &str,
    typing: Option<&str>,
    locale: Locale,
    show_back: bool,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let presence = if typing.is_some() {
        i18n::t("conversation.typing", locale).to_owned()
    } else {
        chat.subtitle.clone()
    };
    let presence_color = if typing.is_some() { colors.accent } else { colors.text_secondary };

    // The single-pane way back, in the header row before
    // the avatar at the egui seat (a 32 pt icon button),
    // never a side rail eating conversation width: the
    // native phone header anatomy. Its ring is the
    // registry stop the shell registers beside it.
    let back = show_back.then(|| {
        a11y::button(i18n::t("common.back", locale))
            .with_accessibility_id("shell-back")
            .apply(
                div()
                    .id("shell-back")
                    .size(px(32.0))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.bg_search.gpui()))
                    .when(focused_stop == Some("shell-back"), |button| {
                        button.border_2().border_color(colors.focus_ring.gpui())
                    })
                    .child(icons::element_resting(
                        Icon::ChevronLeft,
                        icons::SIZE_MENU,
                        colors.text_secondary,
                    )),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, ConversationAction::Back, cx);
            }))
    });

    let title = crate::chat_list::display_title(chat, own_profile_name, locale);
    let identity = a11y::button(title.clone())
        .with_description(presence.clone())
        .apply(
            div()
                .id("conversation-identity")
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .child(avatar(theme, chat))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .overflow_hidden()
                                        .truncate()
                                        .text_color(colors.text_primary.gpui())
                                        .text_size(px(theme.type_scale.body))
                                        .line_height(px(theme.type_scale.leading_body2))
                                        .child(title),
                                )
                                .when(header_badge_stands(chat), |line| {
                                    line.child(
                                        div()
                                            .size(px(16.0))
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icons::element(
                                                Icon::Verified,
                                                15.0,
                                                colors.badge_bg,
                                                true,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .overflow_hidden()
                                .truncate()
                                .text_color(presence_color.gpui())
                                .text_size(px(PRESENCE_SIZE))
                                .line_height(px(theme.type_scale.leading_caption))
                                .child(presence),
                        ),
                ),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ConversationAction::OpenInfo, cx);
        }));

    let actions: Vec<_> = header_actions(chat)
        .into_iter()
        .map(|action| {
            let (icon, label) = match action {
                ConversationAction::VideoCall => {
                    (Icon::Videocam, i18n::t("conversation.video_call", locale))
                }
                ConversationAction::VoiceCall => {
                    (Icon::Phone, i18n::t("conversation.voice_call", locale))
                }
                ConversationAction::Search => {
                    (Icon::Search, i18n::t("search.in_chat_hint", locale))
                }
                // No core i18n key for the overflow label yet.
                _ => (Icon::MoreVert, "More options"),
            };
            (icon, label, action)
        })
        .collect();
    let buttons: Vec<_> = actions
        .into_iter()
        .enumerate()
        .map(|(index, (icon, label, action))| {
            a11y::button(label)
                .apply(
                    div()
                        .id(("conversation-action", index))
                        .size(px(40.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .child(icons::element_resting(
                            icon,
                            icons::SIZE_MENU,
                            colors.text_secondary,
                        )),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action, cx);
                }))
        })
        .collect();

    div()
        .h(px(theme.layout.header))
        .flex_none()
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .justify_between()
        .bg(colors.bg_panel.gpui())
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .children(back)
                .child(identity),
        )
        .child(div().flex_none().flex().items_center().gap(px(theme.spacing.s1)).children(buttons))
}

/// Header avatar through the shared facade: a delivered
/// profile photo as itself, otherwise one initial letter
/// in the identity tint pair for a named person, the
/// silhouette for a bare number, the group glyph for a
/// group, and the WDS flower in its measured gradient for
/// the Meta AI bot (the model's `meta_ai` flag, never the
/// display name). No presence dot: WhatsApp shows online
/// state as the subtitle text only, never as a badge on
/// the avatar.
fn avatar(theme: Theme, chat: &Chat) -> gpui::AnyElement {
    crate::avatar::seeded_bytes(
        theme,
        &chat.name,
        crate::avatar::AvatarKind::for_chat(chat),
        chat.photo.as_deref(),
        theme.layout.avatar_header,
        chat.avatar_seed,
    )
}

/// Width of the group sender-avatar column reserved at the
/// left of incoming group bubbles: a 26 pt disc plus the gap
/// to the bubble (the egui stream's `AVATAR_SLOT`).
const SENDER_AVATAR_SLOT: f32 = 36.0;
/// The sender avatar disc diameter (the egui painter's
/// 13 pt radius).
const SENDER_AVATAR: f32 = 26.0;

/// The reserved sender-avatar column: the disc paints only
/// on the run's last bubble, bottom-aligned with it, in the
/// sender's own tint pair through the shared facade; the
/// other bubbles of the run keep the empty seat so their
/// edges align.
fn sender_avatar_seat(theme: Theme, row: &MessageRow) -> Div {
    let seat = div().w(px(SENDER_AVATAR_SLOT)).flex_none().flex();
    match (&row.message.sender, row.show_avatar) {
        (Sender::Other(name), true) => {
            seat.child(div().ml(px(1.0)).mb(px(1.0)).child(crate::avatar::element(
                theme,
                name,
                crate::avatar::AvatarKind::Person,
                None,
                SENDER_AVATAR,
            )))
        }
        _ => seat,
    }
}

// ----------------------------------------------------------------
// Stream rows
// ----------------------------------------------------------------

fn row_element<T: 'static>(
    theme: Theme,
    row: &ConversationRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Div {
    match row {
        ConversationRow::DateChip(label) => system_row(theme, room.margin, date_chip(theme, label)),
        ConversationRow::UnreadDivider(count) => {
            unread_divider_row(theme, room.margin, *count, locale)
        }
        ConversationRow::EncryptionNotice => {
            let body = i18n::t("conversation.encryption_notice", locale);
            let mut card = encryption_card(theme, locale, room);
            if notice_learn_more_span(body).is_some() {
                let weak = weak.clone();
                card = a11y::link(body.to_owned()).apply(card.cursor_pointer()).on_click(
                    move |_event, _window, app| {
                        let _ = weak.update(app, |this, cx| {
                            on_action(this, ConversationAction::OpenEncryptionNotice, cx);
                        });
                    },
                );
            }
            system_row(theme, room.margin, card)
        }
        ConversationRow::Message(row) => {
            message_row(theme, row, locale, room, weak, on_action, gif_frame)
        }
        ConversationRow::Album(items) => {
            album_row(theme, items, locale, room, weak, on_action, gif_frame)
        }
        ConversationRow::Typing(_name) => typing_row(theme, room.margin),
    }
}

/// Centered system row with the stream's breathing room.
fn system_row(theme: Theme, margin: f32, chip: impl IntoElement) -> Div {
    div()
        .w_full()
        .flex()
        .justify_center()
        .px(px(margin))
        .pt(px(theme.spacing.s3))
        .pb(px(theme.spacing.s1))
        .child(chip)
}

/// Day separator: the small solid pill of the system family.
fn date_chip(theme: Theme, label: &str) -> Div {
    system_chip(theme, label, theme.colors.text_secondary)
}

/// The system family's small solid pill in one ink: the date
/// chip in the secondary tone, the unread divider's pill in
/// the accent, the egui `paint_system_pill` date surface.
fn system_chip(theme: Theme, label: &str, ink: crate::theme::Color) -> Div {
    let colors = theme.colors;
    div()
        .flex_none()
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s1_5))
        .rounded(px(theme.radius.micro))
        .border_1()
        .border_color(colors.border.gpui())
        .bg(colors.bg_panel_alt.gpui())
        .shadow_sm()
        .text_color(ink.gpui())
        .text_size(px(theme.type_scale.caption))
        .child(label.to_owned())
}

/// The unread divider: a hairline across the stream with the
/// system pill in the middle carrying the unread count as it
/// was when the chat was opened, its label the catalog pair
/// the badge already speaks. Only the accent text and the
/// hairline are the divider's own, the egui
/// `unread_divider_row` whole: a 28 pt row, the line through
/// its centre behind the pill.
fn unread_divider_row(theme: Theme, margin: f32, count: u32, locale: Locale) -> Div {
    let colors = theme.colors;
    let label = a11y::unread_badge_label(count, locale).unwrap_or_default();
    let hairline = || div().flex_1().h(px(1.0)).bg(colors.border.gpui());
    div().w_full().flex().items_center().px(px(margin)).pt(px(theme.spacing.s3)).child(
        div()
            .flex_1()
            .h(px(28.0))
            .flex()
            .items_center()
            .child(hairline())
            .child(system_chip(theme, &label, colors.accent))
            .child(hairline()),
    )
}

/// The synthetic encryption notice at the head of
/// the stream: the standing card in WhatsApp's full
/// wording, its learn-more span the card's tap
/// target like a stored notice. A stored wire
/// notice paints through the same card with its
/// own body.
fn encryption_card(theme: Theme, locale: Locale, room: StreamRoom) -> Stateful<Div> {
    notice_card(
        theme,
        NoticeKind::Encryption,
        i18n::t("conversation.encryption_notice", locale),
        room,
    )
}

/// One official notice card: a centered tinted card
/// in the notice family's own tones (the theme's
/// notice tokens), its text centered with the
/// trailing learn-more span in the bold face, the
/// egui `notice_card` whole. The card is never a
/// participant bubble: no selection, no reply, no
/// context menu; its one action is the learn-more
/// span's, wired by the caller when a stored notice
/// carries the span.
fn notice_card(theme: Theme, kind: NoticeKind, body: &str, room: StreamRoom) -> Stateful<Div> {
    let colors = theme.colors;
    let (fill, ink, icon) = match kind {
        NoticeKind::Encryption => (colors.system_chip, colors.system_text, Some(Icon::Lock)),
        NoticeKind::Business => (colors.notice_business, colors.notice_business_text, None),
        NoticeKind::MetaAi => {
            (colors.notice_system, colors.notice_system_text, Some(Icon::Sparkles))
        }
        // The passcode notice never reaches this card
        // (its row routes to its bubble); this arm only
        // keeps the match total, the egui rule.
        NoticeKind::OneTimeCode => {
            (colors.notice_system, colors.notice_system_text, Some(Icon::Key))
        }
    };
    let max_w = if room.pane_width.is_finite() && room.pane_width > 0.0 {
        ((room.pane_width - 2.0 * room.margin) * 0.92).max(0.0)
    } else {
        560.0
    };
    let span = notice_learn_more_span(body);
    let mut highlights = Vec::new();
    if let Some(range) = span {
        let highlight =
            HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
        highlights.push((range, highlight));
    }
    let text = div()
        .flex_1()
        .min_w(px(0.0))
        .text_center()
        .child(StyledText::new(body.to_owned()).with_highlights(highlights));
    let mut card = div()
        .id("conversation-notice-card")
        .max_w(px(max_w))
        .min_w(px(0.0))
        .px(px(20.0))
        .py(px(10.5))
        .rounded(px(theme.radius.panel))
        .bg(fill.gpui())
        .shadow_sm()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .text_color(ink.gpui())
        .text_size(px(12.5))
        .line_height(px(theme.type_scale.leading_caption));
    if let Some(icon) = icon {
        card = card.child(icons::element_resting(icon, icons::SIZE_BADGE, ink));
    }
    card.child(text)
}

/// The one-time passcode notice: a business content
/// placeholder masked from linked devices, rendered
/// in the incoming-bubble silhouette with the key
/// glyph and italic text, the egui
/// `otp_notice_bubble` whole. The trailing learn-more
/// span rides bold in the accent tone and the time
/// closes the bubble at its right.
fn otp_notice_bubble(theme: Theme, row: &MessageRow, room: StreamRoom) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let body = message.display_text();
    let mut highlights = Vec::new();
    if let Some(range) = notice_learn_more_span(body) {
        let highlight = HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            color: Some(gpui::rgb_to_hsla(colors.accent.gpui())),
            ..Default::default()
        };
        highlights.push((range, highlight));
    }
    div().w_full().flex().px(px(room.margin)).pt(px(RUN_GAP)).child(
        div()
            .relative()
            .max_w(px(bubble_max_width(room.pane_width, 0.0, false)))
            .px(px(BUBBLE_PAD_X))
            .py(px(BUBBLE_PAD_Y))
            .rounded(px(theme.radius.bubble))
            .bg(colors.bubble_in.gpui())
            .shadow_sm()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(theme.spacing.s1_5))
                    .child(icons::element_resting(Icon::Key, 15.0, colors.text_secondary))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .italic()
                            .text_color(colors.text_primary.gpui())
                            .text_size(px(15.0))
                            .line_height(px(theme.type_scale.leading_body))
                            .child(StyledText::new(body.to_owned()).with_highlights(highlights)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .text_color(colors.text_faint.gpui())
                    .text_size(px(11.0))
                    .child(format_clock(message.sent_at)),
            )
            .when_some(room.locate.filter(|(id, _)| *id == message.id), |bubble, (_, alpha)| {
                bubble.child(locate_overlay(theme, alpha))
            }),
    )
}

/// Typing indicator: an incoming bubble carrying three dots.
fn typing_row(theme: Theme, margin: f32) -> Div {
    let colors = theme.colors;
    div().w_full().flex().px(px(margin)).pt(px(RUN_GAP)).pb(px(theme.spacing.s4)).child(
        div()
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s2_5))
            .rounded(px(theme.radius.bubble))
            .rounded_tl(px(0.0))
            .bg(colors.bubble_in.gpui())
            .shadow_sm()
            .text_color(colors.text_secondary.gpui())
            .text_size(px(theme.type_scale.body))
            .child("\u{2022}\u{2022}\u{2022}"),
    )
}

// ----------------------------------------------------------------
// Bubbles
// ----------------------------------------------------------------

/// The album card: consecutive photos and videos
/// from one sender as a single grid bubble, the egui
/// `message_album` whole. Every shown tile opens its
/// own message (a video tile opens the viewer, the
/// single-tile rule, and toggles its pick while Select
/// messages stands, the photo tile rule); a GIF tile
/// the shared player presents paints that frame over
/// its poster, the single-tile rule, so the candidate
/// the scan names is never wasted on a poster. The
/// first caption rides under
/// the grid and the last item's time and ticks close
/// the card. Reactions stay per message under the
/// card, and a run-first album carries the tail.
fn album_row<T: 'static>(
    theme: Theme,
    items: &[MessageRow],
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Div {
    let colors = theme.colors;
    let Some(first) = items.first() else {
        return div();
    };
    let outgoing = first.message.is_outgoing();
    let channel_post = first.channel_post;
    let fill = if outgoing { colors.bubble_out } else { colors.bubble_in };
    let shown = items.len().min(ALBUM_MAX_TILES);
    let extra = if first.avatar_column { SENDER_AVATAR_SLOT } else { 0.0 };
    let avail = if room.pane_width.is_finite() && room.pane_width > 0.0 {
        (room.pane_width - 2.0 * room.margin - extra).max(0.0)
    } else {
        ALBUM_TILE_W * 2.0 + ALBUM_GAP
    };
    let cap = bubble_max_width(room.pane_width, extra, channel_post);
    let (tile_w, tile_h, grid_w) = album_grid(avail, cap);
    let picked = room.selected.map(|set| items.iter().any(|row| set.contains(&row.message.id)));
    let focused = room.focused_pick.is_some_and(|id| items.iter().any(|row| row.message.id == id));

    let mut grid = div().flex().flex_col().gap(px(ALBUM_GAP));
    for (row_index, chunk) in items[..shown].chunks(2).enumerate() {
        let mut line = div().flex().gap(px(ALBUM_GAP));
        for (col_index, item) in chunk.iter().enumerate() {
            let index = row_index * 2 + col_index;
            line = line.child(album_tile(
                theme,
                item,
                locale,
                tile_w,
                tile_h,
                index,
                shown,
                items.len(),
                weak,
                on_action,
                gif_frame,
                room.selected.is_some(),
            ));
        }
        grid = grid.child(line);
    }

    let mut card = div()
        .id(("conversation-album", first.message.id.0 as usize))
        .relative()
        .w(px(grid_w))
        .rounded(px(theme.radius.bubble))
        .bg(fill.gpui())
        .shadow_sm()
        .flex()
        .flex_col()
        .child(grid);
    if first.first_in_run && !channel_post {
        card = card.child(tail_triangle(outgoing, fill));
    }
    if let Some(caption) = album_caption(items) {
        card = card.child(
            div()
                .px(px(ALBUM_CAPTION_INSET))
                .pt(px(theme.spacing.s1))
                .child(text_body(theme, caption, weak, on_action, None)),
        );
    }
    // The run's label tags, unioned in item order: the
    // card is one bubble, so its strip names every tag
    // its messages carry once.
    let mut album_tags: Vec<(String, i32)> = Vec::new();
    for item in items {
        for tag in &item.label_tags {
            if !album_tags.contains(tag) {
                album_tags.push(tag.clone());
            }
        }
    }
    if !album_tags.is_empty() {
        card = card.child(div().px(px(ALBUM_CAPTION_INSET)).child(label_strip(theme, &album_tags)));
    }
    if let Some(last) = items.last() {
        // The meta row: the last item's time and ticks,
        // right-aligned in its strip, the newest state
        // of the run.
        card = card.child(
            div().px(px(ALBUM_CAPTION_INSET)).pb(px(theme.spacing.half)).child(meta_line(
                theme,
                &last.message,
                locale,
                false,
            )),
        );
    }
    // Reaction pills stay per message under the grid,
    // exactly as they hang under bubbles.
    let reacted: Vec<&MessageRow> =
        items.iter().filter(|row| !row.message.reactions.is_empty()).collect();
    if !reacted.is_empty() {
        let mut strip = div().absolute().bottom(px(-10.0)).flex().gap(px(theme.spacing.s1));
        strip = if outgoing {
            strip.right(px(theme.spacing.s2))
        } else {
            strip.left(px(theme.spacing.s2))
        };
        for row in reacted {
            strip = strip.child(
                div()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded_full()
                    .border_1()
                    .border_color(colors.hairline.gpui())
                    .bg(colors.popup.gpui())
                    .shadow_sm()
                    .text_size(px(theme.type_scale.caption))
                    .child(reaction_tally_label(&row.message.reactions)),
            );
        }
        card = card.child(strip);
    }
    if picked == Some(true) {
        card = card.child(
            div()
                .absolute()
                .left(px(-SELECTION_OVERLAY_EXPAND))
                .top(px(-SELECTION_OVERLAY_EXPAND))
                .right(px(-SELECTION_OVERLAY_EXPAND))
                .bottom(px(-SELECTION_OVERLAY_EXPAND))
                .rounded(px(theme.radius.bubble + 2.0))
                .bg(selection_wash(colors.accent).gpui()),
        );
    }
    if let Some(picked) = picked {
        card = card.child(select_disc(theme, picked));
    }
    if picked.is_some() && focused {
        card = card.child(
            div()
                .absolute()
                .left(px(-SELECTION_OVERLAY_EXPAND))
                .top(px(-SELECTION_OVERLAY_EXPAND))
                .right(px(-SELECTION_OVERLAY_EXPAND))
                .bottom(px(-SELECTION_OVERLAY_EXPAND))
                .rounded(px(theme.radius.bubble + 2.0))
                .border_2()
                .border_color(colors.accent.gpui()),
        );
    }
    // The album is one bubble: a locate landing on
    // any tile washes the whole card, painted last
    // over the selection wash and ring, the egui
    // paint order.
    if let Some((id, alpha)) = room.locate {
        if items.iter().any(|row| row.message.id == id) {
            card = card.child(locate_overlay(theme, alpha));
        }
    }

    let top = if first.first_in_run { RUN_GAP } else { RUN_TIGHT };
    let bottom = if items.iter().any(|row| !row.message.reactions.is_empty()) {
        REACTION_CLEARANCE
    } else {
        0.0
    };
    let line = if first.avatar_column {
        // The avatar disc paints under the run's last
        // bubble; an album is the whole run segment, so
        // the seat reads the last item's standing.
        let mut seat_row = first.clone();
        seat_row.show_avatar = items.last().is_some_and(|row| row.show_avatar);
        div().flex().items_end().child(sender_avatar_seat(theme, &seat_row)).child(card)
    } else {
        div().flex().child(card)
    };
    div()
        .w_full()
        .flex()
        .px(px(room.margin))
        .pt(px(top))
        .pb(px(bottom))
        .when(channel_post, |row| row.justify_center())
        .when(outgoing && !channel_post, |row| row.justify_end())
        .child(line)
}

/// One album tile: the item's own pixels cover-cropped
/// into the cell, or the neutral tile rung until they
/// resolve, never a borrowed photo. Videos wear the
/// play disc; the last shown tile carries the `+N`
/// overlay when the run outgrows the grid. The tile's
/// outer corners follow the bubble radius where it
/// meets the card's top corners, inner corners the
/// micro step, the egui tile radius rule.
#[allow(clippy::too_many_arguments)]
fn album_tile<T: 'static>(
    theme: Theme,
    item: &MessageRow,
    locale: Locale,
    tile_w: f32,
    tile_h: f32,
    index: usize,
    shown: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
    selecting: bool,
) -> Stateful<Div> {
    let colors = theme.colors;
    let message = &item.message;
    let outer = px(theme.radius.bubble);
    let inner = px(theme.radius.micro);
    // The presented GIF frame belongs to this tile
    // only, the single video tile rule: a frame keyed
    // to another message, or standing on a plain
    // video, never paints here.
    let live_frame = gif_frame
        .filter(|(id, _)| *id == message.id && message.gif_playback)
        .map(|(_, source)| source.clone());
    let animating = live_frame.is_some();
    let content: AnyElement = match live_frame {
        Some(source) => {
            img(source).w(px(tile_w)).h(px(tile_h)).object_fit(ObjectFit::Cover).into_any_element()
        }
        None => match item.photo.as_deref().and_then(crate::avatar::media_source) {
            Some(source) => img(source)
                .w(px(tile_w))
                .h(px(tile_h))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .w(px(tile_w))
                .h(px(tile_h))
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    if message.kind == MessageKind::Video { Icon::Video } else { Icon::Image },
                    icons::SIZE_LARGE,
                    colors.text_faint,
                ))
                .into_any_element(),
        },
    };
    let mut tile = div()
        .id(("conversation-album-tile", message.id.0 as usize))
        .relative()
        .w(px(tile_w))
        .h(px(tile_h))
        .flex_none()
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .cursor_pointer()
        .rounded_tl(if index == 0 { outer } else { inner })
        .rounded_tr(if index < 2 && (index == 1 || shown == 1) { outer } else { inner })
        .rounded_bl(inner)
        .rounded_br(inner)
        .child(content);
    if message.kind == MessageKind::Video && !animating {
        tile = tile.child(
            div()
                .absolute()
                .left(px((tile_w - 28.0) / 2.0))
                .top(px((tile_h - 28.0) / 2.0))
                .size(px(28.0))
                .rounded_full()
                .bg(colors.modal_backdrop.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Play,
                    icons::SIZE_ROW,
                    crate::theme::Color::opaque(0xFF_FFFF),
                )),
        );
    }
    if index == shown - 1 && total > shown {
        tile = tile.child(
            div()
                .absolute()
                .inset_0()
                .bg(colors.modal_backdrop.gpui())
                .flex()
                .items_center()
                .justify_center()
                .text_color(crate::theme::Color::opaque(0xFF_FFFF).gpui())
                .text_size(px(20.0))
                .child(format!("+{}", total - shown)),
        );
    }
    let label = i18n::t(
        if message.kind == MessageKind::Video {
            "profile.gallery_video"
        } else {
            "profile.gallery_photo"
        },
        locale,
    );
    let id = message.id;
    let weak_press = weak.clone();
    let weak_click = weak.clone();
    let is_video = message.kind == MessageKind::Video;
    a11y::button(label)
        .apply(tile)
        .on_mouse_down(MouseButton::Left, move |event, _window, app| {
            let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
            let _ = weak_press.update(app, |this, cx| {
                on_action(this, ConversationAction::MessageAnchor(id, x, y), cx);
            });
        })
        .on_click(move |_event, _window, app| {
            let _ = weak_click.update(app, |this, cx| {
                if is_video && !selecting {
                    cx.stop_propagation();
                    on_action(this, ConversationAction::OpenVideo(id), cx);
                } else {
                    // A photo tile, and any tile while
                    // Select messages stands: the shell
                    // toggles this item's pick on
                    // `Message`, so an album video is
                    // selectable by its tile exactly as
                    // an album photo is.
                    on_action(this, ConversationAction::Message(id), cx);
                }
            });
        })
}

fn message_row<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Div {
    let message = &row.message;
    // Official notices paint their own rows, never a
    // participant bubble: the stub notices are the
    // centered cards, the passcode notice keeps its
    // incoming-bubble silhouette, the egui stream
    // interception whole.
    if message.kind == MessageKind::Unsupported {
        // One quiet centered system line carrying the
        // not-supported notice, never a participant
        // bubble with a sender header and no per-kind
        // subtitle: the payload kind (a live location
        // share above all) stays in the preview and
        // search body, the egui stream row whole.
        // A locate can target this row: the wash
        // covers the whole notice row expanded past
        // it, the egui notice rect, never only the
        // centered chip.
        let row = system_row(
            theme,
            room.margin,
            date_chip(theme, i18n::t("conversation.unsupported", locale)),
        );
        return match room.locate {
            Some((id, alpha)) if id == message.id => {
                div().relative().w_full().child(row).child(locate_overlay(theme, alpha))
            }
            _ => row,
        };
    }
    if let Some(kind) = message.notice {
        if kind == NoticeKind::OneTimeCode {
            return otp_notice_bubble(theme, row, room);
        }
        let mut card = notice_card(theme, kind, message.display_text(), room);
        if notice_learn_more_span(message.display_text()).is_some() {
            let weak = weak.clone();
            let id = message.id;
            card = a11y::link(message.display_text().to_owned())
                .apply(card.cursor_pointer())
                .on_click(move |_event, _window, app| {
                    let _ = weak.update(app, |this, cx| {
                        on_action(this, ConversationAction::OpenNotice(id), cx);
                    });
                });
        }
        // A locate landing on a notice washes its
        // card expanded past it, the bubble rect
        // rule the egui stream paints notices under.
        let card = match room.locate {
            Some((id, alpha)) if id == message.id => {
                div().relative().child(card).child(locate_overlay(theme, alpha)).into_any_element()
            }
            _ => card.into_any_element(),
        };
        return system_row(theme, room.margin, card);
    }
    let outgoing = message.is_outgoing();
    let failed = outgoing && message.status == MessageStatus::Failed;
    let top = if row.first_in_run { RUN_GAP } else { RUN_TIGHT };
    let bottom = if message.reactions.is_empty() { 0.0 } else { REACTION_CLEARANCE };

    // Room the row furniture beside the bubble takes
    // from a capped card: the avatar seat, or the
    // failed disc with its gap.
    let room = StreamRoom {
        extra: if row.avatar_column {
            SENDER_AVATAR_SLOT
        } else if failed {
            FAILED_DISC + theme.spacing.s2
        } else {
            0.0
        },
        ..room
    };
    let bubble = bubble(theme, row, locale, room, weak, on_action, gif_frame);
    let line = if row.avatar_column {
        div().flex().items_end().child(sender_avatar_seat(theme, row)).child(bubble)
    } else if failed {
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(failed_disc(theme, message.id, locale, weak, on_action))
            .child(bubble)
    } else {
        div().flex().child(bubble)
    };

    div()
        .w_full()
        .flex()
        .px(px(room.margin))
        .pt(px(top))
        .pb(px(bottom))
        .when(row.channel_post, |row| row.justify_center())
        .when(outgoing && !row.channel_post, |row| row.justify_end())
        .child(line)
}

/// The bubble label strip: tag pills wrapping on their
/// own line, the egui strip geometry (20 pt pills, 6 pt
/// gaps).
fn label_strip(theme: Theme, tags: &[(String, i32)]) -> Div {
    div()
        .pt(px(theme.spacing.half))
        .flex()
        .flex_wrap()
        .gap(px(6.0))
        .children(tags.iter().map(|(name, color)| label_tag_pill(theme, name, *color)))
}

fn bubble<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let message = &row.message;
    let outgoing = message.is_outgoing();
    // Select messages: a picked bubble stands under the
    // accent wash, the egui overlay's alpha over a rect
    // expanded past the bubble, never a mix into the
    // bubble fill.
    let picked = room.selected.map(|set| set.contains(&message.id));
    let fill = if outgoing { colors.bubble_out } else { colors.bubble_in };
    let radius = px(theme.radius.bubble);
    // The width cap is the egui bubble law: 0.72 of
    // the stream beside the row furniture, at most
    // 620; a channel post fills its column to 760.
    let max_w = bubble_max_width(room.pane_width, room.extra, row.channel_post);

    // Radius 12 on every corner; the first bubble of
    // a run grows the tail triangle fused to its
    // sender-side top corner, straddling the arc.
    let mut bubble = div()
        .id(("conversation-message", message.id.0 as usize))
        .relative()
        .max_w(px(max_w))
        .when(row.channel_post, |bubble| bubble.w(px(max_w)))
        .px(px(BUBBLE_PAD_X))
        .py(px(BUBBLE_PAD_Y))
        .rounded(radius)
        .bg(fill.gpui())
        .shadow_sm()
        .text_color(colors.text_primary.gpui())
        .cursor_pointer();

    bubble = match picked {
        // While selecting, the bubble is the checkbox:
        // role and toggled state say so, the egui
        // widget-info rule.
        Some(picked) => a11y::checkbox(
            format!(
                "{}: {}",
                i18n::t("conversation.select_messages", locale),
                message.preview_in(locale)
            ),
            a11y::TriState::from_bool(picked),
        )
        .apply(bubble),
        None => a11y::button(if row.label_tags.is_empty() {
            message.preview_in(locale)
        } else {
            format!(
                "{}, {}: {}",
                message.preview_in(locale),
                i18n::t("labels.title", locale),
                row.label_tags.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")
            )
        })
        .apply(bubble),
    };
    let weak_click = weak.clone();
    let id = message.id;
    let weak_press = weak.clone();
    bubble = bubble.on_mouse_down(gpui::MouseButton::Left, move |event, _window, app| {
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let _ = weak_press.update(app, |this, cx| {
            on_action(this, ConversationAction::MessageAnchor(id, x, y), cx);
        });
    });
    bubble = bubble.on_click(move |_event, _window, app| {
        let _ = weak_click.update(app, |this, cx| {
            on_action(this, ConversationAction::Message(id), cx);
        });
    });

    if row.first_in_run && !row.channel_post {
        bubble = bubble.child(tail_triangle(outgoing, fill));
    }
    if let Some((label, many)) = message.forwarded_label(locale) {
        bubble = bubble.child(forwarded_line(theme, label, many));
    }
    if let Some(name) = &row.sender_name {
        bubble = bubble.child(
            div()
                .pb(px(theme.spacing.half))
                .text_color(colors.accent.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(name.clone()),
        );
    }
    if let Some(quote) = &row.quote {
        bubble = bubble.child(quote_card(theme, id, quote, fill, weak, on_action));
    }
    if message.deleted {
        // The tombstone: the native deleted sentence in
        // place of every kind's body, media included.
        bubble = bubble.child(
            div()
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(theme.colors.text_secondary.gpui())
                .child(i18n::t(
                    if outgoing { "message.deleted_mine" } else { "message.deleted" },
                    locale,
                )),
        );
    } else {
        // The link embed card rides above the body
        // text, the egui paint order; only a text
        // message carries a preview on the wire.
        if message.kind == MessageKind::Text {
            if let Some(preview) = &message.link_preview {
                bubble = bubble
                    .child(link_preview_card(theme, row, preview, outgoing, room, weak, on_action));
            }
        }
        bubble = bubble.child(message_body(theme, row, locale, room, weak, on_action, gif_frame));
    }
    // The label strip: the message's tags as pills on
    // their own wrapping line under the content, above
    // the meta line, the egui strip placement.
    if !row.label_tags.is_empty() {
        bubble = bubble.child(label_strip(theme, &row.label_tags));
    }
    // A captionless photo carries its meta as an overlay on
    // the tile, the native placement; every other bubble
    // keeps the meta line under its body.
    if !meta_overlays_media(message) {
        bubble = bubble.child(meta_line(theme, message, locale, false));
    }
    if !message.reactions.is_empty() {
        bubble = bubble.child(reaction_pill(theme, &message.reactions, outgoing));
    }
    if picked == Some(true) {
        // The wash paints over the whole bubble and
        // reaches past the bubble on every side
        // at the bubble radius grown by the same step,
        // the egui overlay rect.
        bubble = bubble.child(
            div()
                .absolute()
                .left(px(-SELECTION_OVERLAY_EXPAND))
                .top(px(-SELECTION_OVERLAY_EXPAND))
                .right(px(-SELECTION_OVERLAY_EXPAND))
                .bottom(px(-SELECTION_OVERLAY_EXPAND))
                .rounded(px(theme.radius.bubble + 2.0))
                .bg(selection_wash(colors.accent).gpui()),
        );
    }
    if let Some(picked) = picked {
        bubble = bubble.child(select_disc(theme, picked));
    }
    if picked.is_some() && room.focused_pick == Some(message.id) {
        // The keyboard ring on the expanded rect, the
        // egui overlay's focused stroke, painted last so
        // the disc and wash never cover it.
        bubble = bubble.child(
            div()
                .absolute()
                .left(px(-SELECTION_OVERLAY_EXPAND))
                .top(px(-SELECTION_OVERLAY_EXPAND))
                .right(px(-SELECTION_OVERLAY_EXPAND))
                .bottom(px(-SELECTION_OVERLAY_EXPAND))
                .rounded(px(theme.radius.bubble + 2.0))
                .border_2()
                .border_color(colors.accent.gpui()),
        );
    }
    if let Some((_, alpha)) = room.locate.filter(|(id, _)| *id == message.id) {
        // The locate wash paints over the whole
        // bubble last, over the selection wash, disc
        // and ring, the egui stream order.
        bubble = bubble.child(locate_overlay(theme, alpha));
    }
    bubble
}

/// The forwarded line at the top of the bubble head
/// stack: the forward glyph (doubled, overlapping by
/// 5 pt, for the many-times variant) in the faintest
/// tone, then the label in 12 pt oblique in the
/// secondary tone, the egui head line whole.
fn forwarded_line(theme: Theme, label: &str, many: bool) -> Div {
    let colors = theme.colors;
    let glyph_w = icons::SIZE_BADGE + if many { 5.0 } else { 0.0 };
    let mut glyphs = div().relative().flex_none().w(px(glyph_w)).h(px(icons::SIZE_BADGE)).child(
        div().absolute().left(px(0.0)).top(px(0.0)).child(icons::element_resting(
            Icon::Forward,
            icons::SIZE_BADGE,
            colors.text_faint,
        )),
    );
    if many {
        glyphs =
            glyphs.child(div().absolute().left(px(5.0)).top(px(0.0)).child(
                icons::element_resting(Icon::Forward, icons::SIZE_BADGE, colors.text_faint),
            ));
    }
    div().flex().items_center().gap(px(4.0)).pb(px(4.0)).child(glyphs).child(
        div()
            .italic()
            .text_color(colors.text_secondary.gpui())
            .text_size(px(12.0))
            .child(label.to_owned()),
    )
}

/// The bubble tail: the native triangle fused to
/// the top corner on the sender's side, painted as
/// a filled path in the bubble's own fill through a
/// canvas, the egui `paint_bubble_tail` whole. The
/// canvas box hangs past the corner by the tail's
/// reach; the points stand in [`tail_points`].
fn tail_triangle(outgoing: bool, fill: crate::theme::Color) -> AnyElement {
    let points = tail_points(outgoing);
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let mut builder = PathBuilder::fill();
            for (index, (x, y)) in points.iter().enumerate() {
                let at = point(bounds.origin.x + px(*x), bounds.origin.y + px(*y));
                if index == 0 {
                    builder.move_to(at);
                } else {
                    builder.line_to(at);
                }
            }
            builder.close();
            if let Ok(path) = builder.build() {
                window.paint_path(path, fill.gpui());
            }
        },
    )
    .absolute()
    .top(px(0.0))
    .when(outgoing, |tail| tail.right(px(-TAIL_REACH)))
    .when(!outgoing, |tail| tail.left(px(-TAIL_REACH)))
    .w(px(TAIL_BASE_INSET + TAIL_REACH))
    .h(px(TAIL_SIDE_DROP))
    .into_any_element()
}

/// The link embed card above a text body, the egui
/// `paint_embed` grammar: the stepped inner-card
/// fill at the bubble radius, a 3 pt accent bar over
/// the text block, the site line, the semibold title
/// on one line and the description under it. A
/// carried thumbnail takes the big-left form, a
/// square column as tall as the text block with the
/// text at its right and no bar; without one the
/// text card stands alone. A tap opens the preview
/// URL through the owner, never the bubble menu.
#[allow(clippy::too_many_arguments)]
fn link_preview_card<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    preview: &crate::model::LinkPreview,
    outgoing: bool,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let card_w = card_width_for_pane(EMBED_W, room.pane_width, room.extra);
    let text_block = div()
        .flex_1()
        .min_w(px(0.0))
        .px(px(10.0))
        .py(px(theme.spacing.s1))
        .flex()
        .flex_col()
        .child(
            div()
                .text_color(colors.text_faint.gpui())
                .text_size(px(10.0))
                .line_height(px(13.0))
                .truncate()
                .child(preview_site(&preview.url)),
        )
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(preview.title.clone()),
        )
        .when(!preview.description.is_empty(), |block| {
            block.child(
                div()
                    .text_color(colors.text_secondary.gpui())
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    // Two lines at most, the egui
                    // `ellipsize_lines(.., 2)` budget: a
                    // long Open Graph description never
                    // stretches the card past it.
                    .max_h(px(32.0))
                    .overflow_hidden()
                    .child(preview.description.clone()),
            )
        });
    let mut card = div()
        .id(("conversation-link-preview", row.message.id.0 as usize))
        .mb(px(theme.spacing.s1_5))
        .w(px(card_w))
        .rounded(px(theme.radius.bubble))
        .bg(inner_fill(theme, outgoing).gpui())
        .overflow_hidden()
        .flex()
        .cursor_pointer();
    match preview.thumbnail.as_deref().and_then(crate::avatar::media_source) {
        Some(source) => {
            card = card
                .child(div().relative().w(px(EMBED_THUMB_W)).flex_none().child(
                    img(source).absolute().inset_0().size_full().object_fit(ObjectFit::Cover),
                ))
                .child(text_block);
        }
        None => {
            card =
                card.child(div().w(px(3.0)).flex_none().bg(colors.accent.gpui())).child(text_block);
        }
    }
    let id = row.message.id;
    let weak = weak.clone();
    a11y::link(preview.title.clone()).apply(card).on_click(move |_event, _window, app| {
        let _ = weak.update(app, |this, cx| {
            cx.stop_propagation();
            on_action(this, ConversationAction::OpenPreviewLink(id), cx);
        });
    })
}

/// Reply quote: inner card at the bubble radius, accent bar,
/// sender line over a one-line preview, and a quoted photo
/// or video as a thumbnail square as tall as the card at
/// its right edge, the egui quote block.
fn quote_card<T: 'static>(
    theme: Theme,
    id: MessageId,
    quote: &Quote,
    fill: crate::theme::Color,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    // The square side is the card height itself: the
    // vertical padding plus one caption line for the
    // preview and one more when the sender stands.
    let lines = if quote.sender.is_empty() { 1.0 } else { 2.0 };
    let thumb_side = 2.0 * theme.spacing.s1_5 + lines * theme.type_scale.leading_caption;
    let mut card = div()
        .id(("conversation-quote", id.0 as usize))
        .mb(px(theme.spacing.s1))
        .cursor_pointer()
        .rounded(px(theme.radius.bubble))
        .bg(fill.mix(colors.bg_chat, 0.45).gpui())
        .flex()
        .overflow_hidden()
        .child(div().w(px(3.0)).flex_none().bg(colors.accent.gpui()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .px(px(theme.spacing.s2))
                .py(px(theme.spacing.s1_5))
                .flex()
                .flex_col()
                .when(!quote.sender.is_empty(), |card| {
                    card.child(
                        div()
                            .text_color(colors.accent.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .line_height(px(theme.type_scale.leading_caption))
                            .truncate()
                            .child(quote.sender.clone()),
                    )
                })
                .child(
                    div()
                        .text_color(colors.text_secondary.gpui())
                        .h(px(theme.type_scale.leading_caption))
                        .overflow_hidden()
                        .child(rich_text::element_sized(
                            theme,
                            ("conversation-quote-rich-text", id.0 as usize),
                            id.0,
                            &quote.preview,
                            &quote.mention_spans,
                            theme.type_scale.caption,
                            theme.type_scale.leading_caption,
                            // The card is the tap target: its
                            // links paint plain in one
                            // truncated line, never as a dead
                            // keyboard stop.
                            rich_text::RichOptions::QUOTE,
                            |_index, _app| {},
                        )),
                ),
        );
    if let Some(media) = &quote.media {
        card = card.child(quote_thumbnail(theme, media, thumb_side));
    }
    // The card is the jump target, the native click
    // on a quoted reply: the tap travels to the
    // original instead of opening the quoting
    // bubble's menu, so propagation stops here.
    let target = quote.id;
    let weak = weak.clone();
    let label = if quote.sender.is_empty() {
        quote.preview.clone()
    } else {
        format!("{}: {}", quote.sender, quote.preview)
    };
    a11y::button(label).apply(card).on_click(move |_event, _window, app| {
        let _ = weak.update(app, |this, cx| {
            cx.stop_propagation();
            on_action(this, ConversationAction::QuoteJump(id, target), cx);
        });
    })
}

/// The quoted media square at the quote card's right
/// edge: the original's own bytes cover-cropped into
/// the square, the tile ground standing until pixels
/// land or when no known format claims them, and the
/// play disc over a video poster, the egui thumbnail.
fn quote_thumbnail(theme: Theme, media: &QuoteMedia, side: f32) -> Div {
    let colors = theme.colors;
    let mut thumb = div()
        .relative()
        .w(px(side))
        .h(px(side))
        .flex_none()
        .overflow_hidden()
        .bg(colors.bg_tile.gpui());
    if let Some(source) = media.bytes().and_then(|bytes| crate::avatar::media_source(bytes)) {
        let ground = colors.bg_tile;
        thumb = thumb.child(
            img(source)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .with_loading(move || div().size_full().bg(ground.gpui()).into_any_element())
                .with_fallback(move || div().size_full().bg(ground.gpui()).into_any_element()),
        );
    }
    if media.is_video() {
        // The egui disc: an 18 pt scrim circle with
        // the white play glyph at the square's centre.
        let disc = 18.0;
        thumb = thumb.child(
            div()
                .absolute()
                .left(px((side - disc) / 2.0))
                .top(px((side - disc) / 2.0))
                .size(px(disc))
                .rounded_full()
                .bg(colors.modal_backdrop.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Play,
                    icons::SIZE_BADGE,
                    crate::theme::ON_SCRIM,
                )),
        );
    }
    thumb
}

/// Body per message kind. Non-text kinds render their native
/// anatomy with labelled tiles until real media resolves.
fn message_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Div {
    let message = &row.message;
    match message.kind {
        MessageKind::Text => text_body(theme, row, weak, on_action, math_room(row, room)),
        MessageKind::Image => media_body(theme, row, locale, weak, on_action),
        MessageKind::Video => video_body(theme, row, locale, weak, on_action, gif_frame),
        MessageKind::Voice => voice_body(theme, row, locale, weak, on_action),
        MessageKind::Document => document_body(theme, row, locale, weak, on_action),
        MessageKind::Location => location_body(theme, row, locale),
        MessageKind::Contact => contact_body(theme, row, locale, room, weak, on_action),
        MessageKind::Poll => poll_body(theme, row, locale, room, weak, on_action),
        MessageKind::Event => event_body(theme, row, locale, room, weak, on_action),
        MessageKind::Order => order_body(theme, row, locale, room, weak, on_action),
        // Notices paint their own rows in
        // `message_row` and never reach the bubble
        // body; the text fallback keeps the match
        // total without inventing a second anatomy.
        MessageKind::Notice | MessageKind::Unsupported => {
            text_body(theme, row, weak, on_action, None)
        }
    }
}

/// The bubble inner room a Meta AI math body may typeset
/// in, or None when this row paints ordinary rich text:
/// the egui gate whole, a text kind in a Meta AI chat
/// whose body carries math outside fenced code. Captions
/// and ordinary chats never reach the math path.
fn math_room(row: &MessageRow, room: StreamRoom) -> Option<f32> {
    if !row.meta_ai
        || row.message.kind != MessageKind::Text
        || row.message.deleted
        || !latex::has_math(row.message.display_text())
    {
        return None;
    }
    Some(card_width_for_pane(MAX_BUBBLE_W - 2.0 * BUBBLE_PAD_X, room.pane_width, room.extra))
}

/// The rich text body every text-bearing bubble paints
/// through: a text message, a media caption, and the poll
/// and event fallbacks share this one path, so formatting,
/// mentions and link taps cannot drift between kinds. A
/// link tap reports its index; the owner resolves and
/// allowlists the URL from the raw body. A Meta AI math
/// body paints through `latex` instead when `math` stands.
fn text_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    math: Option<f32>,
) -> Div {
    let message = &row.message;
    let id = message.id;
    if let Some(max_width) = math {
        if let Some(element) =
            latex::element(theme, message.display_text(), &message.mention_spans, max_width)
        {
            return div().child(element);
        }
    }
    let weak_link = weak.clone();
    div().child(rich_text::element(
        theme,
        ("conversation-rich-text", id.0 as usize),
        // The message id scopes the keyboard link
        // selection, so identical text in another
        // message never shares it.
        id.0,
        message.display_text(),
        &message.mention_spans,
        move |index, app| {
            let _ = weak_link.update(app, |this, cx| {
                on_action(this, ConversationAction::OpenLink(id, index), cx);
            });
        },
    ))
}

/// Whether the meta cluster overlays the media tile: only a
/// photo without a caption, exactly where native paints the
/// time and ticks over the image corner. With a caption the
/// meta line returns under the caption text.
fn meta_overlays_media(message: &Message) -> bool {
    // A view-once bubble is a sealed row, never a tile, so
    // its meta keeps the line under the body.
    !message.view_once
        && matches!(message.kind, MessageKind::Image | MessageKind::Video)
        && message.body.is_empty()
}

/// Which view-once row a message paints, the egui
/// bubble's three states: the sealed special row with
/// its phone sentence, the opened photo or video row,
/// and the collapsed opened receipt a spent voice note
/// leaves. `None` for every message that is not
/// view-once media, so no other body can reach a sealed
/// row by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewOnceRow {
    Sealed(&'static str),
    OpenedMedia,
    OpenedReceipt,
}

fn view_once_row(message: &Message) -> Option<ViewOnceRow> {
    if !message.view_once {
        return None;
    }
    Some(match message.kind {
        MessageKind::Image if message.view_once_opened => ViewOnceRow::OpenedMedia,
        MessageKind::Image => ViewOnceRow::Sealed("view_once.photo"),
        MessageKind::Video if message.view_once_opened => ViewOnceRow::OpenedMedia,
        MessageKind::Video => ViewOnceRow::Sealed("view_once.video"),
        MessageKind::Voice if message.view_once_opened => ViewOnceRow::OpenedReceipt,
        MessageKind::Voice => ViewOnceRow::Sealed("view_once.voice"),
        _ => return None,
    })
}

/// Paints whichever view-once row the message stands in,
/// or `None` when it is not view-once media. The sealed
/// row is the egui `paint_view_once_special_row`
/// anatomy; the opened rows are its spent counterparts,
/// the looks-one glyph and the opened label in the
/// faint text color, with the 52 pt thumbnail square
/// standing empty for a photo or video because no
/// thumbnail ever resolved on this device. No row here
/// carries an open action, a fetch, or bytes.
fn view_once_body(theme: Theme, message: &Message, locale: Locale) -> Option<Div> {
    let colors = theme.colors;
    let faint_label = |theme: Theme| {
        div()
            .text_color(theme.colors.text_faint.gpui())
            .text_size(px(theme.type_scale.body))
            .line_height(px(theme.type_scale.leading_body))
            .child(i18n::t("message.opened", locale).to_owned())
    };
    Some(match view_once_row(message)? {
        ViewOnceRow::Sealed(key) => view_once_sealed_row(theme, i18n::t(key, locale)),
        ViewOnceRow::OpenedMedia => div()
            .w(px(VOICE_W))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2_5))
            .child(
                div()
                    .size(px(52.0))
                    .flex_none()
                    .rounded(px(theme.radius.micro))
                    .bg(colors.bg_tile.gpui()),
            )
            .child(icons::element_resting(Icon::LooksOne, icons::SIZE_CONTROL, colors.text_faint))
            .child(faint_label(theme)),
        ViewOnceRow::OpenedReceipt => div()
            .w(px(VOICE_W))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2_5))
            .py(px(theme.spacing.s1))
            .child(icons::element_resting(Icon::LooksOne, icons::SIZE_CONTROL, colors.text_faint))
            .child(faint_label(theme)),
    })
}

/// Photo body: the thumbnail tile, the caption under it when
/// one stands, and the meta overlay on the tile corner when
/// no caption does. Resolved model bytes paint cover-cropped
/// into the tile at its fixed measure (loading and failed
/// decode stand on the tile rung, so layout never shifts);
/// until they resolve, or when no known format claims them,
/// the tile is an honest labelled placeholder at the native
/// fallback proportion, never a fake photo: the vector image
/// mark over a plain "Photo" label on the tile rung.
fn media_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    // View-once photo is the sealed row only, and its
    // opened receipt once the phone reports the view
    // spent: never a tile, never a thumbnail.
    if let Some(body) = view_once_body(theme, message, locale) {
        return body;
    }
    let content: AnyElement = match row.photo.as_deref().and_then(crate::avatar::media_source) {
        Some(source) => {
            let loading = theme;
            let fallback = theme;
            img(source)
                .w(px(MEDIA_W))
                .h(px(MEDIA_H))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div()
                        .w(px(MEDIA_W))
                        .h(px(MEDIA_H))
                        .bg(loading.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .with_fallback(move || photo_placeholder(fallback).into_any_element())
                .into_any_element()
        }
        None => photo_placeholder(theme).into_any_element(),
    };
    let mut tile = div()
        .relative()
        .w(px(MEDIA_W))
        .h(px(MEDIA_H))
        .rounded(px(theme.radius.micro))
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .child(content);
    if meta_overlays_media(message) {
        tile = tile.child(meta_overlay(theme, message, locale));
    }
    let body = div().flex().flex_col().gap(px(theme.spacing.s1)).child(tile);
    if message.body.is_empty() {
        body
    } else {
        body.child(
            div()
                .w(px(MEDIA_W))
                .px(px(theme.spacing.half))
                .child(text_body(theme, row, weak, on_action, None)),
        )
    }
}

/// The labelled placeholder a photo tile stands on until
/// pixels resolve: the vector image mark over a plain
/// "Photo" label, centred at the tile measure.
fn photo_placeholder(theme: Theme) -> Div {
    let colors = theme.colors;
    div()
        .w(px(MEDIA_W))
        .h(px(MEDIA_H))
        .bg(colors.bg_tile.gpui())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .child(icons::element_resting(Icon::Image, icons::SIZE_LARGE, colors.text_faint))
        .child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                // No core i18n key for the photo label yet; the
                // model preview uses the same word.
                .child("Photo"),
        )
}

/// The meta cluster over a captionless photo: time and ticks
/// on a translucent dark pill at the tile's bottom right,
/// readable over any pixels once they land.
fn meta_overlay(theme: Theme, message: &Message, locale: Locale) -> Div {
    div()
        .absolute()
        .right(px(theme.spacing.s2))
        .bottom(px(theme.spacing.s2))
        .px(px(theme.spacing.s1_5))
        .rounded_full()
        .bg(theme.colors.modal_backdrop.gpui())
        .child(meta_line(theme, message, locale, true))
}

/// The sealed view-once row, the egui
/// `paint_view_once_special_row` anatomy: the
/// looks-one glyph in the accent, the standard
/// sentence beside it, no thumbnail, no open action.
/// A linked device is never served view-once content,
/// so this row is the whole presentation.
fn view_once_sealed_row(theme: Theme, sentence: &str) -> Div {
    let colors = theme.colors;
    div()
        .w(px(VOICE_W))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2_5))
        .py(px(theme.spacing.s1))
        .child(icons::element_resting(Icon::LooksOne, icons::SIZE_CONTROL, colors.accent))
        .child(
            div()
                .flex_1()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .child(sentence.to_owned()),
        )
}

/// Video body: the poster tile with the centre play
/// disc and the duration chip, the egui tile anatomy,
/// the caption under it when one stands, and the meta
/// overlay on the tile corner when no caption does.
/// The poster is the wire thumbnail or the fetched
/// hosted frame; until either resolves the tile is
/// the labelled placeholder under the same controls,
/// never a fake frame. A GIF whose tile player
/// presents a frame paints that frame over the
/// poster instead, and the disc and duration stand
/// down under it exactly as the egui frame covers
/// them; the GIF badge rides on. A tap opens the
/// viewer stage either way. View-once video is the
/// sealed row only, GIF or not.
fn video_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
    gif_frame: Option<&(MessageId, ImageSource)>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    if let Some(body) = view_once_body(theme, message, locale) {
        return body;
    }
    // The presented frame belongs to this tile only:
    // a frame keyed to another message, or standing
    // on a plain video, never paints here.
    let live_frame = gif_frame
        .filter(|(id, _)| *id == message.id && message.gif_playback)
        .map(|(_, source)| source.clone());
    let content: AnyElement = match live_frame {
        Some(source) => img(source)
            .w(px(MEDIA_W))
            .h(px(MEDIA_H))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => match row.photo.as_deref().and_then(crate::avatar::media_source) {
            Some(source) => {
                let loading = theme;
                let fallback = theme;
                img(source)
                    .w(px(MEDIA_W))
                    .h(px(MEDIA_H))
                    .object_fit(ObjectFit::Cover)
                    .with_loading(move || {
                        div()
                            .w(px(MEDIA_W))
                            .h(px(MEDIA_H))
                            .bg(loading.colors.bg_tile.gpui())
                            .into_any_element()
                    })
                    .with_fallback(move || video_placeholder(fallback, locale).into_any_element())
                    .into_any_element()
            }
            None => video_placeholder(theme, locale).into_any_element(),
        },
    };
    let animating = matches!(gif_frame, Some((id, _)) if *id == message.id) && message.gif_playback;
    let id = message.id;
    let weak_open = weak.clone();
    let mut tile = div()
        .id(("video-tile", id.0 as usize))
        .relative()
        .w(px(MEDIA_W))
        .h(px(MEDIA_H))
        .rounded(px(theme.radius.micro))
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .cursor_pointer()
        .child(content);
    // The centre disc: a dark translucent circle with
    // the white play glyph, the egui tile. A GIF
    // presenting its live frame offers no disc, the
    // frame covering it in the egui paint; the tap
    // still opens the viewer.
    if !animating {
        tile = tile.child(
            div()
                .absolute()
                .left(px((MEDIA_W - 48.0) / 2.0))
                .top(px((MEDIA_H - 48.0) / 2.0))
                .size(px(48.0))
                .rounded_full()
                .bg(colors.modal_backdrop.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Play,
                    icons::SIZE_LARGE,
                    crate::theme::Color::opaque(0xFF_FFFF),
                )),
        );
    }
    // The duration chip on its dark scrim at the
    // tile's bottom left, the egui placement; a clip
    // whose wire stated no length wears none rather
    // than an invented 0:00.
    if message.video_secs > 0 && !animating {
        tile = tile.child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .bottom(px(theme.spacing.s2))
                .px(px(theme.spacing.s1_5))
                .py(px(2.0))
                .rounded(px(theme.radius.hairline))
                .bg(colors.modal_backdrop.gpui())
                .text_color(crate::theme::Color::opaque(0xFF_FFFF).gpui())
                .text_size(px(theme.type_scale.caption))
                .child(crate::model::voice_duration_label(message.video_secs)),
        );
    }
    if message.gif_playback {
        tile = tile.child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .top(px(theme.spacing.s2))
                .px(px(theme.spacing.s1_5))
                .py(px(2.0))
                .rounded(px(theme.radius.hairline))
                .bg(colors.modal_backdrop.gpui())
                .text_color(crate::theme::Color::opaque(0xFF_FFFF).gpui())
                .text_size(px(theme.type_scale.caption))
                .child("GIF"),
        );
    }
    if meta_overlays_media(message) {
        tile = tile.child(meta_overlay(theme, message, locale));
    }
    let tile = a11y::button(i18n::t("message.video", locale).to_owned()).apply(tile).on_click(
        move |_event, _window, app| {
            let _ = weak_open.update(app, |this, cx| {
                cx.stop_propagation();
                on_action(this, ConversationAction::OpenVideo(id), cx);
            });
        },
    );
    let body = div().flex().flex_col().gap(px(theme.spacing.s1)).child(tile);
    if message.body.is_empty() {
        body
    } else {
        body.child(
            div()
                .w(px(MEDIA_W))
                .px(px(theme.spacing.half))
                .child(text_body(theme, row, weak, on_action, None)),
        )
    }
}

/// The labelled placeholder a video tile stands on
/// until its poster resolves: the video mark over
/// the plain label, the photo tile's rung.
fn video_placeholder(theme: Theme, locale: Locale) -> Div {
    let colors = theme.colors;
    div()
        .w(px(MEDIA_W))
        .h(px(MEDIA_H))
        .bg(colors.bg_tile.gpui())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .child(icons::element_resting(Icon::Video, icons::SIZE_LARGE, colors.text_faint))
        .child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .child(i18n::t("message.video", locale).to_owned()),
        )
}

fn voice_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let outgoing = message.is_outgoing();
    // A view-once voice note is never served to a linked
    // device, the native rule the backend enforces: the
    // bubble is the sealed special row, not a player, so
    // there is no play disc, waveform or seek to offer
    // and nothing here can ask for its bytes. Once the
    // opened receipt lands it collapses to the faint
    // opened receipt, the egui `paint_opened_receipt`.
    if let Some(body) = view_once_body(theme, message, locale) {
        return body;
    }
    // The wire waveform when the note carried one, flat
    // bars when it did not: a waveform is never invented
    // for a note that stated none. Bars the playhead
    // has consumed fill in the accent, and an unplayed
    // incoming note stands faint until heard, the egui
    // played fill.
    let played = message.voice_played || row.voice_session;
    // The whole wire waveform resamples into the
    // painted bars, never its first bars alone: the
    // wire carries more levels than the bubble
    // paints, and truncating them would state the
    // note's opening as its whole shape. Levels read
    // on the wire's 0..=255 scale with the egui
    // floor, so a loud passage and a quiet one keep
    // their relation instead of both clamping tall.
    let levels: Vec<f32> = match message.voice_waveform.as_deref() {
        Some(waveform) if !waveform.is_empty() => {
            waveform.iter().map(|byte| 0.12 + f32::from(*byte) / 255.0 * 0.88).collect()
        }
        _ => vec![0.3; crate::voice::WAVEFORM_BARS],
    };
    let levels = crate::voice::resample_bars(&levels, crate::voice::WAVEFORM_BARS);
    let bars: Vec<_> = (0..crate::voice::WAVEFORM_BARS)
        .map(|index| {
            let level = levels.get(index).copied().unwrap_or(0.3);
            let height = 4.0 + level.clamp(0.04, 1.0) * 18.0;
            let consumed = row.voice_session
                && (index as f32 + 0.5) / crate::voice::WAVEFORM_BARS as f32 <= row.voice_progress;
            let color = if consumed || (played && !row.voice_session) {
                colors.accent
            } else {
                colors.text_faint
            };
            div().w(px(3.0)).h(px(height)).rounded_full().bg(color.gpui())
        })
        .collect();
    // Elapsed while a session stands, the total length
    // otherwise, both m:ss; a note whose wire stated no
    // length keeps its body label.
    let duration = if row.voice_session && message.voice_secs > 0 {
        let elapsed = (row.voice_progress * message.voice_secs as f32).floor() as u32;
        voice_duration_label(elapsed.min(message.voice_secs))
    } else if message.voice_secs > 0 {
        voice_duration_label(message.voice_secs)
    } else if message.body.is_empty() {
        "Voice message".to_owned()
    } else {
        message.body.clone()
    };
    let id = message.id;
    let weak_play = weak.clone();
    let play_disc =
        a11y::button(if row.voice_playing { "Pause voice message" } else { "Play voice message" })
            .apply(
                div()
                    .id(("voice-play", id.0 as usize))
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(colors.bg_search.gpui())
                    .child(icons::element_resting(
                        if row.voice_playing { Icon::Pause } else { Icon::Play },
                        icons::SIZE_MENU,
                        if row.voice_fetching { colors.text_faint } else { colors.text_primary },
                    )),
            )
            .on_click(move |_event, _window, app| {
                let _ = weak_play.update(app, |this, cx| {
                    // The disc is the gesture, not the
                    // bubble under it: the message menu
                    // must not open over the playback.
                    cx.stop_propagation();
                    on_action(this, ConversationAction::VoicePlay(id), cx);
                });
            });
    // The speed pill parks at the waveform's right end
    // while a session stands, the native placement; a
    // tap cycles 1x, 1.5x, 2x for this message only.
    // With no session a received note parks its
    // download chip in the same slot, the egui voice
    // card; the two never stand together.
    let weak_speed = weak.clone();
    let speed_pill = div()
        .flex()
        .items_center()
        .when(!row.voice_session && !outgoing, |row_el| {
            row_el.child(download_chip(theme, row, locale, weak, on_action))
        })
        .when(row.voice_session, |row_el| {
            row_el.child(
                a11y::button(format!("Playback speed: {}", row.voice_speed.label()))
                    .apply(
                        div()
                            .id(("voice-speed", id.0 as usize))
                            .w(px(42.0))
                            .h(px(22.0))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(colors.bg_search.gpui())
                            .text_color(colors.text_primary.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .child(row.voice_speed.label()),
                    )
                    .on_click(move |_event, _window, app| {
                        let _ = weak_speed.update(app, |this, cx| {
                            cx.stop_propagation();
                            on_action(this, ConversationAction::VoiceSpeed(id), cx);
                        });
                    }),
            )
        });
    // The waveform is the scrubber, the egui strip: a
    // press seeks to the pointer's fraction of the bars
    // and a drag keeps seeking until release, so the
    // playhead lands exactly on the bars the user sees.
    // The strip's painted bounds ride a canvas overlay
    // (the composer field's bounds capture), replaced
    // with the element tree each render; the drag state
    // is the move event's own pressed button, which
    // survives the re-render each seek dispatch causes.
    let strip_bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let seek_at = {
        let strip_bounds = Rc::clone(&strip_bounds);
        let weak = weak.clone();
        move |pointer_x: f32, app: &mut gpui::App| {
            let Some(bounds) = *strip_bounds.borrow() else { return };
            let fraction = crate::voice::seek_fraction_for(
                pointer_x,
                f32::from(bounds.origin.x),
                f32::from(bounds.size.width),
            );
            let _ = weak.update(app, |this, cx| {
                on_action(this, ConversationAction::VoiceSeek(id, fraction), cx);
            });
        }
    };
    let waveform = {
        let painted_bounds = Rc::clone(&strip_bounds);
        let press_bounds = Rc::clone(&strip_bounds);
        let press_seek = seek_at.clone();
        let drag_seek = seek_at.clone();
        let weak_click = weak.clone();
        a11y::slider(
            "Seek voice message",
            a11y::NumericValue {
                value: f64::from(row.voice_progress),
                min: 0.0,
                max: 1.0,
                step: None,
            },
            a11y::Axis::Horizontal,
        )
        .apply(
            div()
                .id(("voice-wave", id.0 as usize))
                .relative()
                .flex()
                .items_center()
                .gap(px(2.0))
                .h(px(24.0))
                .cursor_pointer()
                .children(bars)
                .child(
                    canvas(
                        |_bounds, _window, _cx| {},
                        move |bounds, _state, _window, _cx| {
                            *painted_bounds.borrow_mut() = Some(bounds);
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                ),
        )
        .on_mouse_down(MouseButton::Left, move |event, _window, app| {
            // A press that lands before the strip has
            // painted has no fraction to seek to; it
            // still owns the gesture, never the bubble.
            if press_bounds.borrow().is_none() {
                return;
            }
            press_seek(f32::from(event.position.x), app);
        })
        .on_mouse_move(move |event, _window, app| {
            if event.pressed_button == Some(MouseButton::Left) {
                drag_seek(f32::from(event.position.x), app);
            }
        })
        .on_click(move |_event, _window, app| {
            // The seek already dispatched on the press;
            // the click that follows must not open the
            // bubble's message menu over it.
            let _ = weak_click.update(app, |_this, cx| cx.stop_propagation());
        })
    };
    let unplayed_dot = !outgoing && !played;
    div()
        .w(px(VOICE_W))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2_5))
        .py(px(theme.spacing.s1))
        .child(play_disc)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s1))
                .child(div().flex().items_center().gap(px(2.0)).child(waveform).child(speed_pill))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s1_5))
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(duration)
                        .when(unplayed_dot, |line| {
                            line.child(div().size(px(8.0)).rounded_full().bg(colors.accent.gpui()))
                        }),
                ),
        )
}

fn document_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let message = &row.message;
    let name = message
        .document_name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| i18n::t("message.document", locale).to_owned());
    // The egui document card whole: one inner card in
    // the bubble, the document's own embedded preview
    // banner at its top when the payload carried one,
    // then the file row. A view-once document carries
    // no paintable bytes, so it stands on the row
    // alone and offers no download chip.
    let banner: Option<AnyElement> = message
        .paintable_media_bytes()
        .and_then(|bytes| crate::avatar::media_source(bytes))
        .map(|source| {
            let loading = theme;
            let fallback = theme;
            img(source)
                .w(px(MEDIA_W))
                .h(px(DOC_THUMB_H))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div()
                        .w(px(MEDIA_W))
                        .h(px(DOC_THUMB_H))
                        .bg(loading.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .with_fallback(move || {
                    div()
                        .w(px(MEDIA_W))
                        .h(px(DOC_THUMB_H))
                        .bg(fallback.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .into_any_element()
        });
    let card = div()
        .w(px(MEDIA_W))
        .flex()
        .flex_col()
        .rounded(px(theme.radius.small))
        .overflow_hidden()
        .bg(inner_fill(theme, message.is_outgoing()).gpui())
        .children(banner)
        .child(document_tile(theme, row, name, locale, weak, on_action));
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1))
        .child(card)
        .when(!message.body.is_empty(), |body| {
            body.child(div().w(px(MEDIA_W)).child(text_body(theme, row, weak, on_action, None)))
        })
}

/// Height of a document card's preview banner, the
/// egui `DOC_THUMB_H`: the embedded preview
/// cover-crops into the fixed shape, never stretches.
const DOC_THUMB_H: f32 = 96.0;

/// A byte count the way file cards state it, the egui
/// `human_size`: bytes under 1 KiB, whole KiB below
/// 1 MiB, then MiB and GiB with one decimal.
fn human_size(size_bytes: u64) -> String {
    if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{} KB", size_bytes / 1024)
    } else if size_bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", size_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// A document card's sub-line, the egui `doc_sub_line`:
/// the honest size, the page count when the sender's
/// client stated one, and the view-once state for a
/// sealed document.
fn document_sub_line(message: &Message, locale: Locale) -> String {
    let mut line = if message.document_size_bytes > 0 {
        human_size(message.document_size_bytes)
    } else {
        i18n::t("attach.document", locale).to_owned()
    };
    if let Some(pages) = message.document_page_count {
        if pages == 1 {
            line.push_str(&format!(" \u{00b7} {}", i18n::t("message.page_one", locale)));
        } else {
            line.push_str(&format!(
                " \u{00b7} {}",
                i18n::tf("message.pages", locale, &[("count", &pages.to_string())])
            ));
        }
    }
    if message.view_once {
        line.push_str(&format!(
            " \u{00b7} {}",
            i18n::t(
                if message.view_once_opened { "message.opened" } else { "view_once.label" },
                locale,
            )
        ));
    }
    line
}

/// The received file's download chip, the egui chip on
/// document and voice cards: a download disc at the
/// card's right edge, dim while its save stands in
/// flight. The tap reports through the owner's one
/// deduped save funnel and never opens the bubble's
/// menu over it.
fn download_chip<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> AnyElement {
    let colors = theme.colors;
    let id = row.message.id;
    let downloading = row.media_downloading;
    let weak_chip = weak.clone();
    a11y::button(
        i18n::t(if downloading { "menu.downloading" } else { "menu.save_to_device" }, locale)
            .to_owned(),
    )
    .apply(
        div()
            .id(("media-download", id.0 as usize))
            .size(px(34.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(colors.bg_search.gpui())
            .child(icons::element_resting(
                Icon::Download,
                icons::SIZE_MENU,
                if downloading { colors.text_faint } else { colors.accent },
            )),
    )
    .on_click(move |_event, _window, app| {
        let _ = weak_chip.update(app, |this, cx| {
            cx.stop_propagation();
            on_action(this, ConversationAction::DownloadMedia(id), cx);
        });
    })
    .into_any_element()
}

/// The document card's file row: icon disc, file name
/// over the size and page sub-line, and the download
/// chip on a received file. The caption paints rich
/// below the card in `document_body`.
fn document_tile<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    name: String,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(8.0))
        .py(px(6.0))
        .child(
            div()
                .size(px(38.0))
                .flex_none()
                .rounded(px(theme.radius.small))
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.bg_search.gpui())
                .child(icons::element_resting(Icon::Document, icons::SIZE_MENU, colors.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(document_sub_line(message, locale)),
                ),
        )
        .when(!message.is_outgoing() && !message.view_once, |tile| {
            tile.child(download_chip(theme, row, locale, weak, on_action))
        })
}

/// Location body: the map snapshot tile over the place
/// label. The snapshot bytes the message carries paint
/// cover-cropped into the tile at its fixed measure;
/// until they resolve, or when no known format claims
/// them, the tile stands on the pin mark, never an
/// invented map.
fn location_body(theme: Theme, row: &MessageRow, locale: Locale) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let label = if message.body.is_empty() {
        i18n::t("attach.location", locale).to_owned()
    } else {
        message.body.clone()
    };
    let content: AnyElement = match row.photo.as_deref().and_then(crate::avatar::media_source) {
        Some(source) => {
            let loading = theme;
            let fallback = theme;
            img(source)
                .w(px(MEDIA_W))
                .h(px(LOCATION_H))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div()
                        .w(px(MEDIA_W))
                        .h(px(LOCATION_H))
                        .bg(loading.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .with_fallback(move || location_placeholder(fallback).into_any_element())
                .into_any_element()
        }
        None => location_placeholder(theme).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1))
        .child(
            div()
                .w(px(MEDIA_W))
                .h(px(LOCATION_H))
                .rounded(px(theme.radius.micro))
                .overflow_hidden()
                .bg(colors.bg_tile.gpui())
                .child(content),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .child(label),
        )
}

/// The pin tile a location stands on until its map
/// snapshot resolves, at the tile measure.
fn location_placeholder(theme: Theme) -> Div {
    let colors = theme.colors;
    div()
        .w(px(MEDIA_W))
        .h(px(LOCATION_H))
        .bg(colors.bg_tile.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element_resting(Icon::LocationOn, icons::SIZE_LARGE, colors.danger))
}

/// The inner-card fill inside a bubble: the bubble's
/// own fill stepped toward the chat ground, the quote
/// card's rung, where egui steps the bubble token.
fn inner_fill(theme: Theme, outgoing: bool) -> crate::theme::Color {
    let colors = theme.colors;
    let fill = if outgoing { colors.bubble_out } else { colors.bubble_in };
    fill.mix(colors.bg_chat, 0.45)
}

/// Contact card body, the egui card anatomy whole:
/// avatar, name and number at the head, then the
/// native action rows (Message, Add to contacts) as
/// flat accent text rows divided by hairlines. The
/// head and the Message row both start the chat; the
/// Add row opens the prefilled form. A contact kind
/// with no standing paints its name alone, never an
/// invented number.
fn contact_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let Some(contact) = &message.contact else {
        return text_body(theme, row, weak, on_action, None);
    };
    let card_w = card_width_for_pane(CONTACT_W, room.pane_width, room.extra);
    let id = message.id;
    let weak_head = weak.clone();
    let head = a11y::button(format!("{}, {}", contact.name, contact.phone))
        .apply(
            div()
                .id(("contact-head", id.0 as usize))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .cursor_pointer()
                .child(crate::avatar::element(
                    theme,
                    &contact.name,
                    crate::avatar::AvatarKind::Person,
                    None,
                    26.0,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(theme.type_scale.body))
                                .line_height(px(theme.type_scale.leading_body))
                                .child(contact.name.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(contact.phone.clone()),
                        ),
                ),
        )
        .on_click(move |_event, _window, app| {
            let _ = weak_head.update(app, |this, cx| {
                cx.stop_propagation();
                on_action(this, ConversationAction::ContactMessage(id), cx);
            });
        });
    let mut body = div().w(px(card_w)).flex().flex_col().child(head);
    for (index, (icon, label, action)) in [
        (Icon::Chat, "contact.message", ConversationAction::ContactMessage(id)),
        (Icon::PersonAdd, "contact.add", ConversationAction::ContactAdd(id)),
    ]
    .into_iter()
    .enumerate()
    {
        let weak_row = weak.clone();
        body = body.child(
            a11y::button(i18n::t(label, locale))
                .apply(
                    div()
                        .id(("contact-action", (id.0 as usize) * 4 + index))
                        .mt(px(theme.spacing.s1))
                        .h(px(CONTACT_ACTION_H))
                        .border_t_1()
                        .border_color(colors.border.gpui())
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s2))
                        .cursor_pointer()
                        .child(icons::element_resting(icon, icons::SIZE_ROW, colors.accent))
                        .child(
                            div()
                                .text_size(px(theme.type_scale.body2))
                                .text_color(colors.accent.gpui())
                                .child(i18n::t(label, locale)),
                        ),
                )
                .on_click(move |_event, _window, app| {
                    let _ = weak_row.update(app, |this, cx| {
                        cx.stop_propagation();
                        on_action(this, action, cx);
                    });
                }),
        );
    }
    body
}

/// Order card body, the egui card anatomy whole: a disc
/// with the receipt glyph, the title, and the summary
/// line under it. The whole card is the click target
/// and opens the order details.
fn order_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let Some(order) = &message.order else {
        return text_body(theme, row, weak, on_action, None);
    };
    let id = message.id;
    let summary = crate::business::order_summary_line(
        order.item_count,
        order.total_amount_1000,
        &order.currency,
        &order.status,
        locale,
    );
    let weak_click = weak.clone();
    div().child(
        a11y::button(format!("{}, {}", i18n::t("business.order", locale), summary))
            .apply(
                div()
                    .id(("order-card", id.0 as usize))
                    .w(px(card_width_for_pane(CONTACT_W, room.pane_width, room.extra)))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(26.0))
                            .flex_none()
                            .rounded_full()
                            .bg(inner_fill(theme, message.is_outgoing()).gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icons::element_resting(
                                Icon::Receipt,
                                icons::SIZE_ROW,
                                colors.text_primary,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(theme.type_scale.body))
                                    .line_height(px(theme.type_scale.leading_body))
                                    .child(i18n::t("business.order", locale)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(theme.type_scale.caption))
                                    .text_color(colors.text_secondary.gpui())
                                    .child(summary),
                            ),
                    ),
            )
            .on_click(move |_event, _window, app| {
                let _ = weak_click.update(app, |this, cx| {
                    cx.stop_propagation();
                    on_action(this, ConversationAction::OpenOrder(id), cx);
                });
            }),
    )
}

/// Poll body, the egui card anatomy whole: semibold
/// question, the select hint under it, one row per
/// option (13 pt check box, label, vote count at the
/// right, the 4 pt share bar under the label), then
/// the View votes row with its hairline and chevron
/// while any vote stands, expanding to one row per
/// exposed voter (avatar, name, their picks at the
/// right). My own voter row builds from `my_votes`,
/// the egui split; a poll with no exposed ballots
/// expands to nothing invented.
fn poll_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let message = &row.message;
    let outgoing = message.is_outgoing();
    let Some(poll) = &message.poll else {
        // A poll kind with no standing paints its
        // question alone, never an invented option set.
        return text_body(theme, row, weak, on_action, None);
    };
    let total = poll.total_votes().max(1);
    let reveal = poll.quiz_revealed(outgoing);
    let card_w = card_width_for_pane(POLL_W, room.pane_width, room.extra);
    let mut body = div()
        .w(px(card_w))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .font_weight(FontWeight::SEMIBOLD)
                .child(poll.question.clone()),
        )
        .child(
            div()
                .pt(px(2.0))
                .pb(px(theme.spacing.s2))
                .text_size(px(13.0))
                .text_color(theme.colors.text_secondary.gpui())
                .child(i18n::t(
                    if poll.multiple { "poll.select_multiple" } else { "poll.select_one" },
                    locale,
                )),
        );
    for (index, (label, votes)) in poll.options.iter().enumerate() {
        body = body.child(poll_option_row(
            theme, row, poll, card_w, index, label, *votes, total, reveal, weak, on_action,
        ));
    }
    if poll.total_votes() > 0 {
        body = body.child(poll_votes_block(theme, row, poll, locale, weak, on_action));
    }
    body
}

/// One poll option row: the whole row is the vote
/// target, and its click never opens the bubble menu
/// over the vote, the voice disc rule.
#[allow(clippy::too_many_arguments)]
fn poll_option_row<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    poll: &PollMessage,
    card_w: f32,
    index: usize,
    label: &str,
    votes: u32,
    total: u64,
    reveal: bool,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let message = &row.message;
    let mine = poll.my_votes.contains(&index);
    // The mark in the box, the egui quiz rule: my pick
    // checks, a revealed correct option checks, a
    // revealed wrong pick crosses in danger.
    let mark = if reveal && poll.correct != Some(index) && mine {
        Some((Icon::X, colors.danger))
    } else if mine || (reveal && poll.correct == Some(index)) {
        Some((Icon::Check, colors.accent))
    } else {
        None
    };
    let share = votes as f32 / total as f32;
    let id = message.id;
    let weak_click = weak.clone();
    let node = if poll.multiple {
        a11y::checkbox(format!("{label}, {votes}"), a11y::TriState::from_bool(mine))
    } else {
        a11y::radio(format!("{label}, {votes}"), mine, index + 1, poll.options.len())
    };
    node.apply(
        div()
            .id(("poll-option", (id.0 as usize) * 16 + index))
            .min_h(px(36.0))
            .flex()
            .cursor_pointer()
            .child(
                div().w(px(21.0)).flex_none().pt(px(2.0)).child(
                    div()
                        .size(px(13.0))
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(colors.text_secondary.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(mark, |box_el, (icon, color)| {
                            box_el.child(icons::element_resting(icon, 11.0, color))
                        }),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(theme.type_scale.body2))
                                    .line_height(px(theme.type_scale.leading_body2))
                                    .child(label.to_owned()),
                            )
                            .child(
                                div()
                                    .pl(px(theme.spacing.s2))
                                    .text_size(px(theme.type_scale.caption))
                                    .text_color(colors.text_secondary.gpui())
                                    .child(votes.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(5.0))
                            .h(px(4.0))
                            .rounded_full()
                            .bg(inner_fill(theme, message.is_outgoing()).gpui())
                            .child(
                                div()
                                    .h(px(4.0))
                                    .w(px((card_w - 21.0).max(0.0) * share))
                                    .rounded_full()
                                    .bg(colors.accent.gpui()),
                            ),
                    ),
            ),
    )
    .on_click(move |_event, _window, app| {
        let _ = weak_click.update(app, |this, cx| {
            cx.stop_propagation();
            on_action(this, ConversationAction::PollVote(id, index), cx);
        });
    })
}

/// The View votes row and, while open, the voter rows
/// under it, the egui expansion whole.
fn poll_votes_block<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    poll: &PollMessage,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let id = row.message.id;
    let open = row.poll_votes_open;
    let weak_click = weak.clone();
    let mut block = div().flex().flex_col().child(div().h(px(1.0)).bg(colors.border.gpui())).child(
        a11y::button(i18n::t("poll.view_votes", locale))
            .apply(
                div()
                    .id(("poll-view-votes", id.0 as usize))
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.accent.gpui())
                            .child(i18n::t("poll.view_votes", locale)),
                    )
                    .child(icons::element_resting(
                        if open { Icon::ChevronUp } else { Icon::ChevronDown },
                        icons::SIZE_ROW,
                        colors.accent,
                    )),
            )
            .on_click(move |_event, _window, app| {
                let _ = weak_click.update(app, |this, cx| {
                    cx.stop_propagation();
                    on_action(this, ConversationAction::TogglePollVotes(id), cx);
                });
            }),
    );
    if open {
        // Every exposed ballot, mine built from my_votes
        // under the catalog self name, the egui voter
        // list; no ballot, no row.
        let mut voters: Vec<(String, Vec<usize>)> = poll.voters.clone();
        if !poll.my_votes.is_empty() {
            voters.push((i18n::t("profile.you", locale).to_owned(), poll.my_votes.clone()));
        }
        for (voter, picks) in voters {
            let pick_labels: Vec<&str> = picks
                .iter()
                .filter_map(|pick| poll.options.get(*pick).map(|(label, _)| label.as_str()))
                .collect();
            block = block.child(
                div()
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s1_5))
                    .child(crate::avatar::element(
                        theme,
                        &voter,
                        crate::avatar::AvatarKind::Person,
                        None,
                        18.0,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.caption))
                            .child(voter),
                    )
                    .when(!pick_labels.is_empty(), |row_el| {
                        row_el.child(
                            div()
                                .pl(px(theme.spacing.s2))
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(pick_labels.join(", ")),
                        )
                    }),
            );
        }
    }
    block
}

/// The event card's when line for wall-minute start
/// and end: "29 November 2026 · 19:00", the end
/// appended as " – 22:00" on the same day or with its
/// own date across days, the egui `fmt_event_when` on
/// the model grid. A start the payload never stated
/// (unix 0) paints no when line rather than the
/// epoch.
fn event_when_line(event: &EventMessage, locale: Locale) -> Option<String> {
    if event.start_time <= 0 {
        return None;
    }
    let one = |wall: i64| {
        let (y, m, d) = civil_from_wall_minutes(wall);
        format!("{d} {} {y} \u{b7} {}", i18n::month_name(locale, m), format_clock(wall))
    };
    Some(if event.end_time <= 0 {
        one(event.start_wall_minutes)
    } else if event.end_wall_minutes.div_euclid(24 * 60)
        == event.start_wall_minutes.div_euclid(24 * 60)
    {
        format!(
            "{} \u{2013} {}",
            one(event.start_wall_minutes),
            format_clock(event.end_wall_minutes)
        )
    } else {
        format!("{} \u{2013} {}", one(event.start_wall_minutes), one(event.end_wall_minutes))
    })
}

/// The event tally line: the nonzero counts in Going,
/// Maybe, Not going order, or the no-responses label,
/// the egui `event_tally_line` whole.
fn event_tally_line(event: &EventMessage, locale: Locale) -> String {
    let mut parts: Vec<String> = Vec::new();
    if event.going > 0 {
        parts.push(i18n::tf("event.count_going", locale, &[("count", &event.going.to_string())]));
    }
    if event.maybe > 0 {
        parts.push(i18n::tf("event.count_maybe", locale, &[("count", &event.maybe.to_string())]));
    }
    if event.not_going > 0 {
        parts.push(i18n::tf(
            "event.count_not_going",
            locale,
            &[("count", &event.not_going.to_string())],
        ));
    }
    if parts.is_empty() {
        i18n::t("event.no_responses", locale).to_owned()
    } else {
        parts.join(" \u{b7} ")
    }
}

/// Event body, the egui card anatomy whole: the
/// calendar date tile (month over day) beside the name
/// over the when line, location and join-link rows
/// with their glyphs, the description capped at three
/// lines, the tally line (or the canceled sentence in
/// danger), then the flat RSVP row divided by
/// hairlines with my answer in accent semibold, and
/// the guest stepper while it stands. A canceled
/// event paints its state instead of the controls.
fn event_body<T: 'static>(
    theme: Theme,
    row: &MessageRow,
    locale: Locale,
    room: StreamRoom,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let message = &row.message;
    let outgoing = message.is_outgoing();
    let Some(event) = &message.event else {
        return text_body(theme, row, weak, on_action, None);
    };
    let id = message.id;
    let tile = div()
        .size(px(44.0))
        .flex_none()
        .rounded(px(theme.radius.micro))
        .bg(inner_fill(theme, outgoing).gpui())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .when(event.start_time > 0, |tile| {
            let (_, month, day) = civil_from_wall_minutes(event.start_wall_minutes);
            tile.child(
                div()
                    .text_size(px(10.0))
                    .text_color(colors.text_secondary.gpui())
                    .child(i18n::month_name(locale, month).chars().take(3).collect::<String>()),
            )
            .child(
                div().text_size(px(17.0)).font_weight(FontWeight::SEMIBOLD).child(day.to_string()),
            )
        });
    let mut body = div()
        .w(px(card_width_for_pane(EVENT_W, room.pane_width, room.extra)))
        .flex()
        .flex_col()
        .child(
            div().flex().gap(px(theme.spacing.s2)).child(tile).child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(theme.type_scale.body))
                            .line_height(px(theme.type_scale.leading_body))
                            .child(event.name.clone()),
                    )
                    .when_some(event_when_line(event, locale), |col, when| {
                        col.child(
                            div()
                                .pt(px(2.0))
                                .text_size(px(theme.type_scale.body2))
                                .line_height(px(theme.type_scale.leading_body2))
                                .text_color(colors.text_secondary.gpui())
                                .child(when),
                        )
                    }),
            ),
        );
    if !event.location.is_empty() {
        body = body.child(event_meta_row(
            theme,
            Icon::LocationOn,
            colors.text_secondary,
            &event.location,
            colors.text_secondary,
        ));
    }
    if !event.description.trim().is_empty() {
        body = body.child(
            div()
                .pt(px(theme.spacing.s1_5))
                .max_h(px(theme.type_scale.leading_body2 * 3.0))
                .overflow_hidden()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .child(event.description.clone()),
        );
    }
    if !event.join_link.is_empty() {
        let (icon, label) = if event.scheduled_call {
            (Icon::Videocam, i18n::t("event.join_call", locale).to_owned())
        } else {
            (Icon::Link, event.join_link.clone())
        };
        let weak_click = weak.clone();
        body = body.child(
            a11y::button(label.clone())
                .apply(
                    div()
                        .id(("event-join-link", id.0 as usize))
                        .cursor_pointer()
                        .child(event_meta_row(theme, icon, colors.accent, &label, colors.accent)),
                )
                .on_click(move |_event, _window, app| {
                    let _ = weak_click.update(app, |this, cx| {
                        cx.stop_propagation();
                        on_action(this, ConversationAction::OpenJoinLink(id), cx);
                    });
                }),
        );
    }
    body = body.child(
        div()
            .pt(px(theme.spacing.s2))
            .text_size(px(theme.type_scale.body2))
            .line_height(px(theme.type_scale.leading_body2))
            .text_color(if event.canceled { colors.danger } else { colors.text_secondary }.gpui())
            .child(if event.canceled {
                i18n::t("event.canceled", locale).to_owned()
            } else {
                event_tally_line(event, locale)
            }),
    );
    if !event.canceled {
        body = body.child(event_rsvp_row(theme, event, locale, id, weak, on_action));
        if event.shows_guests() {
            body = body
                .child(event_guest_stepper(theme, event, locale, id, outgoing, weak, on_action));
        }
    }
    body
}

/// One event metadata row: glyph in a 20 pt gutter,
/// the line beside it, the egui location and link rows.
fn event_meta_row(
    theme: Theme,
    icon: Icon,
    icon_color: crate::theme::Color,
    label: &str,
    label_color: crate::theme::Color,
) -> Div {
    div()
        .pt(px(theme.spacing.s1_5))
        .flex()
        .items_start()
        .child(div().w(px(20.0)).flex_none().flex().justify_center().child(icons::element_resting(
            icon,
            icons::SIZE_BADGE,
            icon_color,
        )))
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(label_color.gpui())
                .child(label.to_owned()),
        )
}

/// The native RSVP row: flat text actions divided by
/// hairlines, my answer in accent semibold, the
/// others in the plain text face. No fills.
fn event_rsvp_row<T: 'static>(
    theme: Theme,
    event: &EventMessage,
    locale: Locale,
    id: MessageId,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut row = div()
        .mt(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .child(div().h(px(1.0)).bg(colors.border.gpui()));
    let mut actions = div().h(px(36.0)).flex();
    for (index, (key, value)) in [
        ("event.going", EventRsvp::Going),
        ("event.maybe", EventRsvp::Maybe),
        ("event.not_going", EventRsvp::NotGoing),
    ]
    .into_iter()
    .enumerate()
    {
        let selected = event.my_rsvp == Some(value);
        let weak_click = weak.clone();
        actions = actions.child(
            a11y::radio(i18n::t(key, locale), selected, index + 1, 3)
                .apply(
                    div()
                        .id(("event-rsvp", (id.0 as usize) * 4 + index))
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(index > 0, |cell| {
                            cell.border_l_1().border_color(colors.border.gpui())
                        })
                        .text_size(px(theme.type_scale.body2))
                        .when(selected, |cell| {
                            cell.font_weight(FontWeight::SEMIBOLD).text_color(colors.accent.gpui())
                        })
                        .child(i18n::t(key, locale)),
                )
                .on_click(move |_event, _window, app| {
                    let _ = weak_click.update(app, |this, cx| {
                        cx.stop_propagation();
                        on_action(this, ConversationAction::EventRsvp(id, value), cx);
                    });
                }),
        );
    }
    row = row.child(actions);
    row
}

/// The guest stepper: minus disc at the left edge,
/// plus disc at the right, label and count between
/// them, the egui row whole.
fn event_guest_stepper<T: 'static>(
    theme: Theme,
    event: &EventMessage,
    locale: Locale,
    id: MessageId,
    outgoing: bool,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Div {
    let colors = theme.colors;
    let disc = |icon: Icon, delta: i32, label: &str| {
        let weak_click = weak.clone();
        a11y::button(label)
            .apply(
                div()
                    .id(("event-guests", (id.0 as usize) * 2 + usize::from(delta > 0)))
                    .size(px(26.0))
                    .flex_none()
                    .rounded_full()
                    .bg(inner_fill(theme, outgoing).gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icons::element_resting(icon, icons::SIZE_ROW, colors.text_primary)),
            )
            .on_click(move |_event, _window, app| {
                let _ = weak_click.update(app, |this, cx| {
                    cx.stop_propagation();
                    on_action(this, ConversationAction::EventGuests(id, delta), cx);
                });
            })
    };
    div()
        .mt(px(theme.spacing.s1_5))
        .h(px(26.0))
        .flex()
        .items_center()
        .child(disc(Icon::Minus, -1, i18n::t("event.remove_guest", locale)))
        .child(
            div()
                .flex_1()
                .pl(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(i18n::t("event.guests", locale)),
        )
        .child(
            div()
                .pr(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.body))
                .child(event.my_guests.to_string()),
        )
        .child(disc(Icon::Plus, 1, i18n::t("event.add_guest", locale)))
}

/// Time, starred mark and delivery ticks, bottom-right in the
/// bubble like the native meta cluster.
fn meta_line(theme: Theme, message: &Message, locale: Locale, overlay: bool) -> Div {
    let colors = theme.colors;
    let outgoing = message.is_outgoing();
    let failed = outgoing && message.status == MessageStatus::Failed;
    // On the dark overlay pill the ink is the popup white in
    // both schemes; in the bubble it rests faint.
    let meta_color = if failed {
        colors.danger
    } else if overlay {
        crate::theme::ON_SCRIM
    } else {
        colors.text_faint
    };
    let mut line = div()
        .flex()
        .justify_end()
        .items_center()
        .gap(px(theme.spacing.s1))
        .when(!overlay, |line| line.pt(px(theme.spacing.half)))
        .text_color(meta_color.gpui())
        .text_size(px(theme.type_scale.caption));
    if message.pinned {
        line = line.child(icons::element_resting(Icon::Pin, icons::SIZE_BADGE, meta_color));
    }
    if message.starred {
        line = line.child(icons::element_selected(Icon::Star, icons::SIZE_BADGE, meta_color));
    }
    if failed {
        line = line.child(div().child(i18n::t("message.not_sent", locale)));
    }
    if message.edited {
        // The native edited mark beside the time.
        line = line.child(div().child(i18n::t("message.edited", locale)));
    }
    line = line.child(div().child(format_clock(message.sent_at)));
    if outgoing && !failed {
        let (ticks, color) = tick_icon(message.status, theme);
        let color = if overlay && message.status != MessageStatus::Read {
            crate::theme::ON_SCRIM
        } else {
            color
        };
        if let Some(ticks) = ticks {
            line = line.child(icons::element_resting(ticks, icons::SIZE_BADGE, color));
        }
    }
    line
}

/// Tick icon and ink per delivery state: single sent, double
/// delivered, double in the read blue once read. A failed send
/// has no ticks; the failed disc beside the bubble carries it.
fn tick_icon(status: MessageStatus, theme: Theme) -> (Option<Icon>, crate::theme::Color) {
    match status {
        // The native clock while the send is pending.
        MessageStatus::Sending => (Some(Icon::Schedule), theme.colors.text_faint),
        MessageStatus::Sent => (Some(Icon::Done), theme.colors.text_faint),
        MessageStatus::Delivered => (Some(Icon::DoneAll), theme.colors.text_faint),
        MessageStatus::Read => (Some(Icon::DoneAll), theme.colors.tick_read),
        MessageStatus::Failed => (None, theme.colors.danger),
    }
}

/// The tally label inside the reaction pill: each emoji
/// with its count when more than one actor stands on it,
/// the native pill (`\u{2764}\u{fe0f} 2 \u{1f44d}`).
#[must_use]
pub fn reaction_tally_label(reactions: &[(String, u32)]) -> String {
    reactions
        .iter()
        .map(|(emoji, count)| if *count > 1 { format!("{emoji} {count}") } else { emoji.clone() })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reaction pill hanging below the bubble's sender-side
/// edge, carrying the whole tally.
fn reaction_pill(theme: Theme, reactions: &[(String, u32)], outgoing: bool) -> Div {
    let colors = theme.colors;
    let pill = div()
        .absolute()
        .bottom(px(-10.0))
        .px(px(6.0))
        .py(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(colors.hairline.gpui())
        .bg(colors.popup.gpui())
        .shadow_sm()
        .text_size(px(theme.type_scale.caption))
        .child(reaction_tally_label(reactions));
    if outgoing {
        pill.right(px(theme.spacing.s2))
    } else {
        pill.left(px(theme.spacing.s2))
    }
}

/// The red disc beside a failed outgoing bubble; tapping it asks
/// the owner for the resend/delete menu.
fn failed_disc<T: 'static>(
    theme: Theme,
    id: MessageId,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: ConversationHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let weak = weak.clone();
    // The disc keeps its "!" mark: the icon registry has no
    // error glyph, and inventing one is out of bounds.
    a11y::button(i18n::t("menu.status_failed", locale))
        .apply(
            div()
                .id(("conversation-failed", id.0 as usize))
                .size(px(FAILED_DISC))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(colors.danger.gpui())
                .text_color(colors.on_danger.gpui())
                .text_size(px(theme.type_scale.caption))
                .child("!"),
        )
        .on_mouse_down(gpui::MouseButton::Left, {
            let weak = weak.clone();
            move |event, _window, app| {
                let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                let _ = weak.update(app, |this, cx| {
                    on_action(this, ConversationAction::MessageAnchor(id, x, y), cx);
                });
            }
        })
        .on_click(move |_event, _window, app| {
            let _ = weak.update(app, |this, cx| {
                on_action(this, ConversationAction::Message(id), cx);
            });
        })
}

// ----------------------------------------------------------------
// Scroll pill and empty pane
// ----------------------------------------------------------------

fn scroll_pill<T: 'static>(
    theme: Theme,
    unread_below: u32,
    locale: Locale,
    margin: f32,
    cx: &mut Context<T>,
    on_action: ConversationHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    // No core i18n key for the scroll-to-bottom label yet; the
    // unread count rides in the description through its keys.
    let node = a11y::button("Scroll to bottom");
    let node = if unread_below > 0 {
        node.with_description(i18n::plural(
            "conversation.unread_one",
            "conversation.unread_messages",
            u64::from(unread_below),
            locale,
        ))
    } else {
        node
    };
    node.apply(
        div()
            .id("conversation-scroll-pill")
            .absolute()
            .right(px(margin))
            .bottom(px(theme.spacing.s4))
            .size(px(SCROLL_PILL))
            .rounded_full()
            .border_1()
            .border_color(colors.border.gpui())
            .bg(colors.popup.gpui())
            .shadow_lg()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(icons::element_resting(Icon::ChevronDown, 24.0, colors.text_secondary))
            .when(unread_below > 0, |pill| {
                pill.child(
                    div()
                        .absolute()
                        .right(px(-2.0))
                        .top(px(-2.0))
                        .min_w(px(20.0))
                        .h(px(20.0))
                        .px(px(theme.spacing.s1))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(colors.badge_bg.gpui())
                        .text_color(colors.badge_text.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(unread_below.to_string()),
                )
            }),
    )
    .on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, ConversationAction::ScrollToBottom, cx);
    }))
}

/// No chat open: the native empty right side, centered mark and
/// one line of guidance over the chat ground.
fn empty_pane(theme: Theme, _locale: Locale) -> Div {
    let colors = theme.colors;
    div()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s4))
        .bg(colors.bg_chat.gpui())
        .child(
            div()
                .size(px(96.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.bg_tile.gpui())
                .child(icons::element_resting(Icon::ChatLines, icons::SIZE_DISPLAY, colors.accent)),
        )
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.title))
                .line_height(px(theme.type_scale.leading_title))
                .child("whatNext"),
        )
        .child(
            div()
                .max_w(px(420.0))
                .flex()
                .justify_center()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                // No core i18n key for the empty-pane guidance yet.
                .child("Select a chat to start messaging."),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .text_color(colors.text_faint.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(icons::element_resting(Icon::Lock, icons::SIZE_ROW, colors.text_faint))
                // No core i18n key for this line yet.
                .child("End-to-end encrypted"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChatId, DemoModel};

    fn demo_rows() -> (DemoModel, Vec<ConversationRow>) {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let messages = model.messages_for(ChatId(1));
        let rows = build_rows(&chat, &messages, model.now_minutes(), None);
        (model, rows)
    }

    fn photo(id: u64, sender: Sender, sent_at: i64) -> Message {
        let mut message = Message::outgoing(id, 1, "", sent_at);
        message.sender = sender;
        message.kind = MessageKind::Image;
        message
    }

    #[test]
    fn album_groups_consecutive_media_from_one_sender() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let alex = || Sender::Other("Alex".to_owned());
        let mut video = photo(3, alex(), 102);
        video.kind = MessageKind::Video;
        let mut quoted = photo(5, alex(), 104);
        quoted.reply_to = Some(MessageId(1));
        let mut sealed = photo(6, alex(), 105);
        sealed.view_once = true;
        let messages = [
            photo(1, alex(), 100),
            photo(2, alex(), 101),
            video,
            Message::outgoing(4, 1, "mine", 103),
            quoted,
            sealed,
            photo(7, alex(), 24 * 60 + 100),
            photo(8, alex(), 24 * 60 + 101),
        ];
        let refs: Vec<&Message> = messages.iter().collect();
        let rows = build_rows(&chat, &refs, 24 * 60 + 200, None);
        let albums: Vec<Vec<MessageId>> = rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Album(items) => {
                    Some(items.iter().map(|item| item.message.id).collect())
                }
                _ => None,
            })
            .collect();
        // The photo pair and the video collapse; the
        // quoted and view-once photos stand alone, and
        // the next day opens its own album.
        assert_eq!(
            albums,
            vec![vec![MessageId(1), MessageId(2), MessageId(3)], vec![MessageId(7), MessageId(8)],]
        );
        // Album items stay addressable to shell walks.
        assert!(rows.iter().any(|row| row.contains_message(MessageId(3))));
        assert_eq!(
            shown_photo_ids(&rows),
            vec![MessageId(1), MessageId(2), MessageId(5), MessageId(7), MessageId(8)]
        );
    }

    #[test]
    fn notice_rows_break_runs_and_stand_down_the_synthetic_card() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let mut notice = Message::outgoing(2, 1, "This chat is with a business account.", 101);
        notice.kind = MessageKind::Notice;
        notice.notice = Some(NoticeKind::Business);
        let mut stored = Message::outgoing(4, 1, "Messages are encrypted.", 103);
        stored.kind = MessageKind::Notice;
        stored.notice = Some(NoticeKind::Encryption);
        let messages = [
            Message::outgoing(1, 1, "before", 100),
            notice,
            Message::outgoing(3, 1, "after", 102),
            stored,
        ];
        let refs: Vec<&Message> = messages.iter().collect();
        let rows = build_rows(&chat, &refs, 200, None);
        // The stored encryption notice renders, so the
        // synthetic card stands down: no duplicate.
        assert!(!rows.contains(&ConversationRow::EncryptionNotice));
        let after = rows
            .iter()
            .find_map(|row| match row {
                ConversationRow::Message(row) if row.message.id == MessageId(3) => Some(row),
                _ => None,
            })
            .expect("the after bubble stands");
        assert!(after.first_in_run, "a notice breaks the sender run");
    }

    #[test]
    fn bubble_geometry_follows_the_egui_stream_law() {
        // 0.72 of the stream beside the margins, capped
        // at 620; a channel post takes its column to 760.
        let stream = 1000.0 - 2.0 * stream_margin_for_width(1000.0);
        assert_eq!(bubble_max_width(1000.0, 0.0, false), (stream * 0.72).min(620.0));
        assert_eq!(bubble_max_width(4000.0, 0.0, false), 620.0);
        assert_eq!(bubble_max_width(4000.0, 0.0, true), 760.0);
        assert_eq!(bubble_max_width(0.0, 0.0, false), 620.0);
        assert!(bubble_max_width(360.0, 36.0, false) < 360.0 * 0.72);
        // The album grid keeps full size at desktop
        // widths and shrinks with a narrow stream.
        assert_eq!(album_grid(900.0, 620.0), (166.0, 124.0, 334.0));
        let (tile_w, tile_h, grid_w) = album_grid(300.0, 216.0);
        assert_eq!(grid_w, 216.0);
        assert!((tile_h - tile_w * 124.0 / 166.0).abs() < 0.01);
        // The tail triangle: base on the top edge, tip
        // past the side, side point on the edge, mirrored.
        assert_eq!(tail_points(true), [(0.0, 0.0), (17.0, 1.0), (10.0, 9.0)]);
        assert_eq!(tail_points(false), [(17.0, 0.0), (0.0, 1.0), (7.0, 9.0)]);
    }

    #[test]
    fn preview_site_and_notice_span_read_the_egui_rules() {
        assert_eq!(preview_site("https://www.example.com/guide"), "example.com");
        assert_eq!(preview_site("https://blog.example.com/guide"), "blog.example.com");
        assert_eq!(preview_site("example.com"), "example.com");
        let body = "Messages are encrypted. Click to learn more.";
        let span = notice_learn_more_span(body).expect("the span stands");
        assert_eq!(&body[span], "Click to learn more.");
        assert_eq!(notice_learn_more_span("Messages are encrypted."), None);
        let id_body = "Pesan terenkripsi. Pelajari selengkapnya.";
        let span = notice_learn_more_span(id_body).expect("the span stands");
        assert_eq!(&id_body[span], "Pelajari selengkapnya.");
    }

    #[test]
    fn math_typesets_only_for_meta_ai_text_bodies() {
        let room = StreamRoom {
            margin: STREAM_MARGIN,
            pane_width: 1000.0,
            extra: 0.0,
            selected: None,
            focused_pick: None,
            locate: None,
        };
        let row = |meta_ai: bool, kind: MessageKind, body: &str| {
            let mut message = Message::outgoing(1, 1, body, 0);
            message.kind = kind;
            MessageRow {
                message,
                first_in_run: true,
                sender_name: None,
                avatar_column: false,
                show_avatar: false,
                quote: None,
                photo: None,
                voice_speed: VoiceSpeed::default(),
                voice_session: false,
                voice_playing: false,
                voice_progress: 0.0,
                voice_fetching: false,
                media_downloading: false,
                poll_votes_open: false,
                meta_ai,
                channel_post: false,
                label_tags: Vec::new(),
            }
        };
        // The egui gate whole: Meta AI chat, text kind, real
        // math outside fenced code.
        assert!(math_room(&row(true, MessageKind::Text, "Energy $E = mc^2$"), room).is_some());
        assert!(math_room(&row(false, MessageKind::Text, "Energy $E = mc^2$"), room).is_none());
        assert!(math_room(&row(true, MessageKind::Image, "Energy $E = mc^2$"), room).is_none());
        assert!(math_room(&row(true, MessageKind::Text, "costs $5 and $10"), room).is_none());
        assert!(math_room(&row(true, MessageKind::Text, "```\n$x$\n```"), room).is_none());
        // The row snapshot stamps the chat flag, never the
        // chat name.
        let model = DemoModel::demo();
        let bot = model.chats().iter().find(|chat| chat.meta_ai).expect("demo bot");
        let messages = model.messages_for(bot.id);
        let rows = build_rows(bot, &messages, model.now_minutes(), None);
        assert!(rows.iter().all(|row| match row {
            ConversationRow::Message(row) => row.meta_ai,
            _ => true,
        }));
    }

    #[test]
    fn document_sub_line_states_size_pages_and_view_once() {
        let mut document = Message::outgoing(1, 1, "", 0);
        document.kind = MessageKind::Document;
        // No stated size or pages: the kind label alone,
        // never invented metadata.
        assert_eq!(document_sub_line(&document, Locale::En), "Document");
        document.document_size_bytes = 470 * 1024;
        assert_eq!(document_sub_line(&document, Locale::En), "470 KB");
        document.document_page_count = Some(1);
        assert_eq!(document_sub_line(&document, Locale::En), "470 KB \u{00b7} 1 page");
        document.document_page_count = Some(12);
        document.document_size_bytes = 1_572_864;
        assert_eq!(document_sub_line(&document, Locale::En), "1.5 MB \u{00b7} 12 pages");
        document.view_once = true;
        assert_eq!(
            document_sub_line(&document, Locale::En),
            "1.5 MB \u{00b7} 12 pages \u{00b7} View once"
        );
        document.view_once_opened = true;
        assert!(document_sub_line(&document, Locale::En).ends_with("Opened"));
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn quote_preview_labels_media_and_document_file() {
        let mut photo = Message::outgoing(1, 1, "the *caption*", 0);
        photo.kind = MessageKind::Image;
        let reply = Message::outgoing(2, 1, "nice", 1);
        let quote = resolve_quote(&[&photo], &reply, MessageId(1), Locale::En);
        assert_eq!(quote.preview, "Photo: the *caption*");
        let mut document = Message::outgoing(3, 1, "see *this*", 0);
        document.kind = MessageKind::Document;
        document.document_name = Some("report.pdf".to_owned());
        let quote = resolve_quote(&[&document], &reply, MessageId(3), Locale::En);
        assert_eq!(quote.preview, "Document: report.pdf: see *this*");
        // No caption: the labelled preview stands alone.
        let mut bare = Message::outgoing(4, 1, "", 0);
        bare.kind = MessageKind::Document;
        bare.document_name = Some("report.pdf".to_owned());
        let quote = resolve_quote(&[&bare], &reply, MessageId(4), Locale::Id);
        assert_eq!(quote.preview, "Dokumen: report.pdf");
    }

    #[test]
    fn quote_media_thumbnail_rides_only_an_unsealed_loaded_original() {
        let reply = Message::outgoing(9, 1, "nice", 1);
        let bytes: PhotoBytes = std::sync::Arc::from(&b"pixels"[..]);
        // A loaded photo carries its own bytes into the
        // card square; a loaded video with no poster yet
        // still stands the footprint, disc and all.
        let mut photo = Message::outgoing(1, 1, "look", 0);
        photo.kind = MessageKind::Image;
        photo.media_bytes = Some(bytes.clone());
        let quote = resolve_quote(&[&photo], &reply, MessageId(1), Locale::En);
        assert_eq!(quote.media, Some(QuoteMedia::Photo(Some(bytes))));
        let mut video = Message::outgoing(2, 1, "", 0);
        video.kind = MessageKind::Video;
        let quote = resolve_quote(&[&video], &reply, MessageId(2), Locale::En);
        assert_eq!(quote.media, Some(QuoteMedia::Video(None)));
        assert!(quote.media.as_ref().is_some_and(QuoteMedia::is_video));
        // Sealed and tombstone originals paint no
        // pixels, whatever bytes stand behind them.
        let mut sealed = photo.clone();
        sealed.view_once = true;
        let quote = resolve_quote(&[&sealed], &reply, MessageId(1), Locale::En);
        assert_eq!(quote.media, None);
        let mut deleted = video.clone();
        deleted.deleted = true;
        deleted.media_bytes = Some(std::sync::Arc::from(&b"poster"[..]));
        let quote = resolve_quote(&[&deleted], &reply, MessageId(2), Locale::En);
        assert_eq!(quote.media, None);
        // A text original and an original outside the
        // loaded window carry no square at all.
        let text = Message::outgoing(3, 1, "words", 0);
        let quote = resolve_quote(&[&text], &reply, MessageId(3), Locale::En);
        assert_eq!(quote.media, None);
        let quote = resolve_quote(&[], &reply, MessageId(1), Locale::En);
        assert_eq!(quote.media, None);
    }

    #[test]
    fn header_offers_no_calls_to_meta_ai_channels_or_broadcasts() {
        let model = DemoModel::demo();
        let bot = model.chats().iter().find(|chat| chat.meta_ai).expect("demo bot");
        assert_eq!(header_actions(bot), vec![ConversationAction::Search, ConversationAction::More]);
        let plain = model.chat(ChatId(1)).unwrap();
        assert_eq!(header_actions(plain).len(), 4);
        for kind in [ChatKind::Channel, ChatKind::Broadcast] {
            let mut chat = plain.clone();
            chat.kind = kind;
            assert_eq!(
                header_actions(&chat),
                vec![ConversationAction::Search, ConversationAction::More]
            );
        }
    }

    #[test]
    fn header_badge_stands_from_the_chat_verified_standing() {
        let model = DemoModel::demo();
        // The demo bot carries the standing, the egui
        // convert rule, so its header badges; a plain
        // direct chat without it does not.
        let bot = model.chats().iter().find(|chat| chat.meta_ai).expect("demo bot");
        assert!(bot.verified);
        assert!(header_badge_stands(bot));
        let plain = model.chat(ChatId(1)).unwrap();
        assert!(!plain.verified);
        assert!(!header_badge_stands(plain));
        // The standing alone decides, whatever the kind:
        // a verified business, group or channel badges,
        // and retracting the standing takes it down.
        for kind in [ChatKind::Direct, ChatKind::Group, ChatKind::Channel, ChatKind::Broadcast] {
            let mut chat = plain.clone();
            chat.kind = kind;
            chat.verified = true;
            assert!(header_badge_stands(&chat), "{kind:?} badges");
            chat.verified = false;
            assert!(!header_badge_stands(&chat), "{kind:?} unbadges");
        }
    }

    #[test]
    fn blocked_strip_stands_only_on_a_blocked_direct_chat() {
        let model = DemoModel::demo();
        let plain = model.chat(ChatId(1)).unwrap();
        assert_eq!(plain.kind, ChatKind::Direct);
        assert!(!blocked_strip_stands(plain), "an unblocked direct chat paints no strip");
        let mut blocked = plain.clone();
        blocked.blocked = true;
        assert!(blocked_strip_stands(&blocked));
        // A blocked group or channel speaks on its own
        // surface, never through this strip, the egui
        // gate.
        for kind in [ChatKind::Group, ChatKind::Channel, ChatKind::Broadcast] {
            let mut chat = blocked.clone();
            chat.kind = kind;
            assert!(!blocked_strip_stands(&chat), "{kind:?} paints no blocked strip");
        }
    }

    #[test]
    fn safety_card_stands_only_for_an_unknown_business_without_a_reply() {
        let model = DemoModel::demo();
        // The demo business chat: direct and unsaved, so
        // a Loaded profile with no reply and no dismissal
        // stands the card, and every other egui condition
        // takes it down on its own.
        let shop = model.chat(ChatId(1)).unwrap().clone();
        assert_eq!(shop.kind, ChatKind::Direct);
        assert!(!shop.saved, "the demo business is not a saved contact");
        assert!(safety_card_candidate(&shop, false, false));
        assert!(safety_card_stands(&shop, true, false, false));
        assert!(!safety_card_stands(&shop, false, false, false), "unproven business");
        assert!(!safety_card_stands(&shop, true, true, false), "dismissed");
        assert!(!safety_card_stands(&shop, true, false, true), "already replied");
        let mut saved = shop.clone();
        saved.saved = true;
        assert!(!safety_card_stands(&saved, true, false, false), "saved contact");
        let mut blocked = shop.clone();
        blocked.blocked = true;
        assert!(!safety_card_stands(&blocked, true, false, false), "blocked");
        for kind in [ChatKind::Group, ChatKind::Channel, ChatKind::Broadcast] {
            let mut chat = shop.clone();
            chat.kind = kind;
            assert!(!safety_card_stands(&chat, true, false, false), "{kind:?}");
        }
        // The named demo partners stand saved, so no
        // profile answer can card them.
        let partner = model.chat(ChatId(3)).unwrap();
        assert!(partner.saved);
        assert!(!safety_card_candidate(partner, false, false));
    }

    #[test]
    fn pill_stops_map_to_their_strip_and_card_actions() {
        // Each pill stop activates its own action, and
        // no other stop answers for a pill.
        assert_eq!(
            pill_control_action(FOCUS_BLOCKED_UNBLOCK),
            Some(ConversationAction::UnblockChat)
        );
        assert_eq!(pill_control_action(FOCUS_SAFETY_BLOCK), Some(ConversationAction::SafetyBlock));
        assert_eq!(pill_control_action(FOCUS_SAFETY_KEEP), Some(ConversationAction::SafetyKeep));
        assert_eq!(pill_control_action(FOCUS_SELECTION_CLOSE), None);
        assert_eq!(pill_control_action("conversation"), None);
        assert_eq!(pill_control_action("composer"), None);
    }

    #[test]
    fn selection_stops_map_to_bar_actions_and_bubble_picks() {
        // The bar stops activate their own actions; a
        // pick stop names its message and no bar action,
        // and neither answers for the other.
        assert_eq!(
            selection_control_action(FOCUS_SELECTION_CLOSE),
            Some(ConversationAction::SelectClose)
        );
        assert_eq!(
            selection_control_action(FOCUS_SELECTION_COPY),
            Some(ConversationAction::SelectCopy)
        );
        assert_eq!(
            selection_control_action(FOCUS_SELECTION_STAR),
            Some(ConversationAction::SelectStar)
        );
        assert_eq!(
            selection_control_action(FOCUS_SELECTION_DELETE),
            Some(ConversationAction::SelectDelete)
        );
        let pick = selection_pick_focus_stop(MessageId(42));
        assert_eq!(selection_pick_id(&pick), Some(MessageId(42)));
        assert_eq!(selection_control_action(&pick), None);
        assert_eq!(selection_pick_id(FOCUS_SELECTION_CLOSE), None);
        assert_eq!(selection_pick_id("message-selection-pick-"), None);
        assert_eq!(selection_pick_id("conversation"), None);
    }

    #[test]
    fn selection_pick_row_names_the_row_tab_reveals() {
        // Every bubble registers as a pick, oldest
        // first, while the bottom aligned stream paints
        // only the tail: the row Tab lands on is the
        // row the walk reveals, system rows included in
        // the count, so the oldest pick resolves past
        // the date chip and the notice instead of
        // ringing outside the viewport.
        let (_model, rows) = demo_rows();
        let bubbles: Vec<(usize, MessageId)> = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                ConversationRow::Message(message) => Some((index, message.message.id)),
                _ => None,
            })
            .collect();
        assert!(bubbles.len() > 1);
        for (index, id) in &bubbles {
            assert_eq!(selection_pick_row(&rows, &selection_pick_focus_stop(*id)), Some(*index));
        }
        assert_eq!(bubbles[0].0, 2, "the oldest bubble stands under chip and notice");
        // The bar stops and a pick whose message left
        // the rows reveal nothing.
        assert_eq!(selection_pick_row(&rows, FOCUS_SELECTION_CLOSE), None);
        assert_eq!(selection_pick_row(&rows, &selection_pick_focus_stop(MessageId(999_999))), None);
        assert_eq!(selection_pick_row(&rows, "conversation"), None);
    }

    #[test]
    fn selection_wash_is_the_egui_accent_alpha_expanded() {
        // Alpha 36 unmultiplied over the expanded rect,
        // never a percentage mix into the bubble fill.
        let wash = selection_wash(crate::theme::Color::opaque(0x21_c063));
        assert_eq!(wash.hex, 0x21_c063);
        assert_eq!(wash.alpha, 36);
        assert_eq!(SELECTION_OVERLAY_EXPAND, 3.0);
    }

    #[test]
    fn locate_wash_fades_and_rests_like_the_egui_law() {
        // The ui-kit span whole: animated fades from
        // 70 across 1.8 seconds, animation off rests
        // steady at 40, and the span ends the wash
        // either way.
        assert_eq!(locate_highlight_alpha(0.0, true), Some(70));
        assert_eq!(locate_highlight_alpha(0.9, true), Some(35));
        assert_eq!(locate_highlight_alpha(0.0, false), Some(40));
        assert_eq!(locate_highlight_alpha(1.7, false), Some(40), "steady, not fading");
        assert_eq!(locate_highlight_alpha(LOCATE_HIGHLIGHT_SECS, true), None);
        assert_eq!(locate_highlight_alpha(LOCATE_HIGHLIGHT_SECS, false), None);
        assert_eq!(locate_highlight_alpha(-0.1, true), None);
        assert_eq!(locate_highlight_alpha(f64::NAN, true), None);
        assert_eq!(locate_highlight_alpha(f64::INFINITY, false), None);
        let wash = locate_wash(crate::theme::Color::opaque(0x21_c063), 70);
        assert_eq!(wash.hex, 0x21_c063);
        assert_eq!(wash.alpha, 70);
        assert_eq!(LOCATE_OVERLAY_EXPAND, 3.0);
    }

    #[test]
    fn unread_divider_sits_above_the_first_unread_incoming() {
        // History: mine, theirs, mine, theirs, theirs,
        // then a notice. With two unread the divider
        // belongs above the earlier of the last two
        // incoming messages; my own messages and the
        // notice do not consume the count, the egui
        // snapshot rule.
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let theirs = |id: u64, sent_at: i64| {
            let mut message = Message::outgoing(id, 1, "hi", sent_at);
            message.sender = Sender::Other("Ana".to_owned());
            message
        };
        let mut notice = Message::outgoing(6, 1, "notice", 105);
        notice.kind = MessageKind::Notice;
        notice.notice = Some(NoticeKind::Business);
        let messages = [
            Message::outgoing(1, 1, "a", 100),
            theirs(2, 101),
            Message::outgoing(3, 1, "c", 102),
            theirs(4, 103),
            theirs(5, 104),
            notice,
        ];
        let refs: Vec<&Message> = messages.iter().collect();
        let divider = unread_divider_for(2, &refs).expect("two unread anchor a divider");
        assert_eq!(divider.count, 2);
        assert_eq!(divider.first_unread_id, MessageId(4));
        let divider = unread_divider_for(3, &refs).expect("three unread reach further back");
        assert_eq!(divider.first_unread_id, MessageId(2));
        assert!(unread_divider_for(0, &refs).is_none());
        assert!(unread_divider_for(1, &refs[..1]).is_none());

        // The row lands directly above its anchor and
        // breaks the sender run there: the anchor opens
        // a run and the bubble before it closes one,
        // even from the same sender on the same day.
        let same_sender = [theirs(1, 100), theirs(2, 101), theirs(3, 102)];
        let refs: Vec<&Message> = same_sender.iter().collect();
        let divider = unread_divider_for(1, &refs).expect("one unread anchors");
        let rows = build_rows_localized(&chat, &refs, 200, None, Locale::En, Some(divider));
        let at = rows
            .iter()
            .position(|row| *row == ConversationRow::UnreadDivider(1))
            .expect("the divider row stands");
        assert!(matches!(
            &rows[at + 1],
            ConversationRow::Message(row)
                if row.message.id == MessageId(3) && row.first_in_run
        ));
        // The pill label is the catalog pair, singular
        // and plural, in the pane locale.
        assert_eq!(a11y::unread_badge_label(1, Locale::En).as_deref(), Some("1 unread message"));
        assert_eq!(a11y::unread_badge_label(2, Locale::En).as_deref(), Some("2 unread messages"));

        // An anchor inside an album run stands the
        // divider above the whole grid card instead of
        // dropping it.
        let album = [
            photo(1, Sender::Other("Ana".to_owned()), 100),
            photo(2, Sender::Other("Ana".to_owned()), 101),
            photo(3, Sender::Other("Ana".to_owned()), 102),
        ];
        let refs: Vec<&Message> = album.iter().collect();
        let divider = unread_divider_for(2, &refs).expect("two unread photos anchor");
        assert_eq!(divider.first_unread_id, MessageId(2));
        let rows = build_rows_localized(&chat, &refs, 200, None, Locale::En, Some(divider));
        let at = rows
            .iter()
            .position(|row| *row == ConversationRow::UnreadDivider(2))
            .expect("the divider stands over the album");
        assert!(matches!(&rows[at + 1], ConversationRow::Album(items) if items.len() == 3));
    }

    #[test]
    fn stream_opens_with_date_chip_then_encryption_notice() {
        let (_model, rows) = demo_rows();
        assert_eq!(rows[0], ConversationRow::DateChip("Today".to_owned()));
        assert_eq!(rows[1], ConversationRow::EncryptionNotice);
        // Six demo messages follow the two system rows.
        assert_eq!(rows.len(), 8);
    }

    #[test]
    fn runs_quotes_and_reactions_survive_the_snapshot() {
        let (_model, rows) = demo_rows();
        let bubbles: Vec<&MessageRow> = rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Message(row) => Some(row.as_ref()),
                _ => None,
            })
            .collect();
        // Incoming, outgoing, then four incoming sharing
        // one run after the first of them.
        let firsts: Vec<bool> = bubbles.iter().map(|row| row.first_in_run).collect();
        assert_eq!(firsts, vec![true, true, true, false, false, false]);
        assert!(bubbles[1].message.starred);
        assert_eq!(
            bubbles[2].message.reactions,
            vec![("\u{2764}\u{fe0f}".to_owned(), 2), ("\u{1f44d}".to_owned(), 1)]
        );
        assert_eq!(bubbles[2].message.my_reaction.as_deref(), Some("\u{2764}\u{fe0f}"));
        assert_eq!(
            reaction_tally_label(&bubbles[2].message.reactions),
            "\u{2764}\u{fe0f} 2 \u{1f44d}"
        );
        let quote = bubbles[4].quote.as_ref().unwrap();
        assert_eq!(quote.sender, "You");
        assert_eq!(quote.preview, "Rail 64, list 440, bubble radius 8.");
        // Direct chat: no sender name lines.
        assert!(bubbles.iter().all(|row| row.sender_name.is_none()));
    }

    #[test]
    fn group_rows_carry_sender_names_and_typing_lands_last() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(2)).unwrap().clone();
        let messages = model.messages_for(ChatId(2));
        let rows = build_rows(&chat, &messages, model.now_minutes(), Some("Citra"));
        assert_eq!(rows.last(), Some(&ConversationRow::Typing("Citra".to_owned())));
        let names: Vec<Option<&str>> = rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Message(row) => Some(row.sender_name.as_deref()),
                _ => None,
            })
            .collect();
        // Bimo's text and poll share one run, my event
        // carries no name, Citra closes.
        assert_eq!(names, vec![Some("Bimo Aditama"), None, None, Some("Citra Lestari")]);
        // Incoming group bubbles reserve the avatar
        // column; the disc paints on each run's last
        // bubble, the poll for Bimo's run.
        let seats: Vec<(bool, bool)> = rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Message(row) => Some((row.avatar_column, row.show_avatar)),
                _ => None,
            })
            .collect();
        assert_eq!(seats, vec![(true, false), (true, true), (false, false), (true, true)]);
    }

    #[test]
    fn direct_rows_reserve_no_sender_avatar_column() {
        let (_model, rows) = demo_rows();
        assert!(rows.iter().all(|row| match row {
            ConversationRow::Message(row) => !row.avatar_column && !row.show_avatar,
            _ => true,
        }));
    }

    #[test]
    fn empty_conversation_still_opens_on_the_notice() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(3)).unwrap().clone();
        let rows = build_rows(&chat, &[], model.now_minutes(), None);
        assert_eq!(
            rows,
            vec![ConversationRow::DateChip("Today".to_owned()), ConversationRow::EncryptionNotice,]
        );
    }

    #[test]
    fn stream_margin_follows_the_pane_width_clamp() {
        // Phone single-pane and drawer-narrowed panes keep a
        // small margin instead of the desktop 63.
        assert!((stream_margin_for_width(360.0) - 19.8).abs() < 0.01);
        assert!((stream_margin_for_width(936.0) - 51.48).abs() < 0.01);
        assert_eq!(stream_margin_for_width(200.0), 14.0);
        assert_eq!(stream_margin_for_width(2000.0), 72.0);
        assert_eq!(stream_margin_for_width(f32::NAN), STREAM_MARGIN);
    }

    #[test]
    fn poll_and_event_cards_cap_at_the_narrow_pane() {
        // Desktop keeps the fixed measures; a 360 pt
        // portrait pane caps both cards at the stream
        // room so neither outruns the viewport, and
        // the avatar seat narrows the cap further.
        assert_eq!(card_width_for_pane(POLL_W, 936.0, 0.0), POLL_W);
        assert_eq!(card_width_for_pane(EVENT_W, 936.0, 0.0), EVENT_W);
        let room = 360.0 - 2.0 * stream_margin_for_width(360.0) - 2.0 * BUBBLE_PAD_X;
        assert_eq!(card_width_for_pane(POLL_W, 360.0, 0.0), room);
        assert_eq!(card_width_for_pane(EVENT_W, 360.0, 0.0), room);
        assert_eq!(
            card_width_for_pane(EVENT_W, 360.0, SENDER_AVATAR_SLOT),
            room - SENDER_AVATAR_SLOT
        );
        assert_eq!(card_width_for_pane(EVENT_W, 0.0, 0.0), EVENT_W);
        assert_eq!(card_width_for_pane(EVENT_W, f32::NAN, 0.0), EVENT_W);
    }

    #[test]
    fn photo_tile_and_meta_overlay_follow_native_anatomy() {
        // The egui fallback proportion, not a larger card.
        assert_eq!((MEDIA_W, MEDIA_H), (300.0, 200.0));
        let (_model, rows) = demo_rows();
        let photo = rows
            .iter()
            .find_map(|row| match row {
                ConversationRow::Message(row) if row.message.kind == MessageKind::Image => {
                    Some(row.message.clone())
                }
                _ => None,
            })
            .unwrap();
        // The demo photo carries a caption, so its meta line
        // stands under the caption, not over the tile.
        assert!(!photo.body.is_empty());
        assert!(!meta_overlays_media(&photo));
        let mut captionless = photo.clone();
        captionless.body.clear();
        assert!(meta_overlays_media(&captionless));
        let mut text = captionless;
        text.kind = MessageKind::Text;
        assert!(!meta_overlays_media(&text));
    }

    #[test]
    fn rows_carry_the_model_bytes_without_a_lookup() {
        let (_model, rows) = demo_rows();
        for row in &rows {
            if let ConversationRow::Message(row) = row {
                if matches!(row.message.kind, MessageKind::Image | MessageKind::Video) {
                    // The demo photo's and video poster's
                    // labelled bytes ride the row straight
                    // from the model, and the shared
                    // sniffer claims them.
                    let bytes = row.photo.as_deref().expect("image row carries model bytes");
                    assert_eq!(bytes, crate::model::DEMO_PHOTO_PNG);
                    assert!(crate::avatar::photo_source(bytes).is_some());
                } else {
                    assert!(row.photo.is_none(), "only tile kinds take bytes");
                }
            }
        }
        // The shown-row fetch asks about exactly the
        // image rows, in stream order.
        let photo_id = rows
            .iter()
            .find_map(|row| match row {
                ConversationRow::Message(row) if row.message.kind == MessageKind::Image => {
                    Some(row.message.id)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(shown_photo_ids(&rows), vec![photo_id]);
    }

    #[test]
    fn attach_overrides_image_rows_and_a_miss_keeps_the_thumbnail() {
        let (_model, mut rows) = demo_rows();
        let full: PhotoBytes = std::sync::Arc::from(&[0xff, 0xd8, 0xff, 1][..]);
        attach_photo_bytes(&mut rows, |_| Some(full.clone()));
        for row in &rows {
            if let ConversationRow::Message(row) = row {
                if row.message.kind == MessageKind::Image {
                    assert_eq!(row.photo.as_deref(), Some(&full[..]));
                } else if row.message.kind == MessageKind::Video {
                    // The poster stands: the photo override
                    // never replaces a video's frame.
                    assert_eq!(row.photo.as_deref(), Some(crate::model::DEMO_PHOTO_PNG));
                } else {
                    assert!(row.photo.is_none(), "only image rows take the override");
                }
            }
        }
        // A lookup miss keeps the standing bytes instead
        // of clearing back to the placeholder.
        attach_photo_bytes(&mut rows, |_| None);
        for row in &rows {
            if let ConversationRow::Message(row) = row {
                if row.message.kind == MessageKind::Image {
                    assert_eq!(row.photo.as_deref(), Some(&full[..]));
                }
            }
        }
    }

    #[test]
    fn view_once_rows_never_carry_or_fetch_bytes() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let mut messages: Vec<Message> =
            model.messages_for(ChatId(1)).into_iter().cloned().collect();
        for message in &mut messages {
            if matches!(message.kind, MessageKind::Image | MessageKind::Video) {
                message.view_once = true;
            }
        }
        let refs: Vec<&Message> = messages.iter().collect();
        let mut rows = build_rows(&chat, &refs, model.now_minutes(), None);
        // Bytes sit on the message by mistake; the row
        // still stands on its placeholder and no fetch is
        // asked for it.
        assert!(rows.iter().all(|row| match row {
            ConversationRow::Message(row) => row.photo.is_none(),
            _ => true,
        }));
        assert!(shown_photo_ids(&rows).is_empty());
        assert!(shown_video_ids(&rows).is_empty());
        let bytes: PhotoBytes = std::sync::Arc::from(crate::model::DEMO_PHOTO_PNG);
        attach_photo_bytes(&mut rows, |_| Some(bytes.clone()));
        assert!(rows.iter().all(|row| match row {
            ConversationRow::Message(row) => row.photo.is_none(),
            _ => true,
        }));
    }

    #[test]
    fn the_first_visible_gif_owns_the_tile_player_and_view_once_never_does() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let base = model.messages_for(ChatId(1))[0].clone();
        let gif = |id: u64, view_once: bool| {
            let mut message = base.clone();
            message.id = MessageId(id);
            message.kind = MessageKind::Video;
            message.gif_playback = true;
            message.view_once = view_once;
            message
        };
        let mut plain = gif(9, false);
        plain.gif_playback = false;
        let messages = [gif(1, true), plain, gif(2, false), gif(3, false)];
        let refs: Vec<&Message> = messages.iter().collect();
        let rows = build_rows(&chat, &refs, model.now_minutes(), None);
        let row_of =
            |id: u64| rows.iter().position(|row| row.contains_message(MessageId(id))).unwrap();
        // Every row visible: the view-once GIF and the
        // plain video stand aside, the first real GIF
        // owns the player, the second keeps its poster.
        assert_eq!(gif_tile_candidate(&rows, |_| true), Some((row_of(2), MessageId(2))));
        // The plain video and both GIFs stand in one
        // album row, so the row is the visibility unit:
        // scrolled off, no GIF in it owns the player.
        assert_eq!(row_of(2), row_of(3));
        assert_eq!(gif_tile_candidate(&rows, |index| index != row_of(2)), None);
        // Nothing visible, or only the sealed GIF
        // visible: no candidate, so nothing fetches or
        // loops, view-once least of all.
        assert_eq!(gif_tile_candidate(&rows, |_| false), None);
        assert_eq!(gif_tile_candidate(&rows, |index| index == row_of(1)), None);
    }

    #[test]
    fn a_gif_past_the_album_grid_never_wastes_the_tile_player() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let base = model.messages_for(ChatId(1))[0].clone();
        let make = |id: u64, kind: MessageKind, gif: bool| {
            let mut message = base.clone();
            message.id = MessageId(id);
            message.kind = kind;
            message.gif_playback = gif;
            message.view_once = false;
            message
        };
        // Four photos fill the grid and the GIF stands
        // fifth, past every shown tile: it paints no
        // frame, so the player passes to the single GIF
        // after the text break instead of dying on the
        // hidden tile.
        let messages = [
            make(1, MessageKind::Image, false),
            make(2, MessageKind::Image, false),
            make(3, MessageKind::Image, false),
            make(4, MessageKind::Image, false),
            make(5, MessageKind::Video, true),
            make(6, MessageKind::Text, false),
            make(7, MessageKind::Video, true),
        ];
        let refs: Vec<&Message> = messages.iter().collect();
        let rows = build_rows(&chat, &refs, model.now_minutes(), None);
        let row_of =
            |id: u64| rows.iter().position(|row| row.contains_message(MessageId(id))).unwrap();
        assert_eq!(row_of(1), row_of(5));
        assert_eq!(gif_tile_candidate(&rows, |_| true), Some((row_of(7), MessageId(7))));
        // With the single GIF scrolled away the hidden
        // album GIF still owns nothing.
        assert_eq!(gif_tile_candidate(&rows, |index| index != row_of(7)), None);
    }

    #[test]
    fn view_once_rows_paint_sealed_then_opened_in_both_locales() {
        let model = DemoModel::demo();
        let mut message = model.messages_for(ChatId(1))[0].clone();
        // Ordinary media never reaches a view-once row.
        message.kind = MessageKind::Image;
        assert_eq!(view_once_row(&message), None);
        assert!(!meta_overlays_media(&message) || message.body.is_empty());
        // Sealed: the phone sentence per kind, in both
        // locales, and no meta overlay on a tile that
        // does not stand.
        message.view_once = true;
        message.body.clear();
        assert!(!meta_overlays_media(&message));
        for (kind, key, en, id) in [
            (
                MessageKind::Image,
                "view_once.photo",
                "View once photo. For your privacy, it opens only on your phone.",
                "Foto lihat sekali. Demi privasi Anda, foto ini hanya terbuka di telepon Anda.",
            ),
            (
                MessageKind::Video,
                "view_once.video",
                "View once video. For your privacy, it opens only on your phone.",
                "Video lihat sekali. Demi privasi Anda, video ini hanya terbuka di telepon Anda.",
            ),
            (
                MessageKind::Voice,
                "view_once.voice",
                "View once voice message. For your privacy, it opens only on your phone.",
                "Pesan suara lihat sekali. Demi privasi Anda, pesan ini hanya terbuka di telepon Anda.",
            ),
        ] {
            message.kind = kind;
            assert_eq!(view_once_row(&message), Some(ViewOnceRow::Sealed(key)));
            assert_eq!(i18n::t(key, Locale::En), en);
            assert_eq!(i18n::t(key, Locale::Id), id);
        }
        // Opened: photo and video keep the media row,
        // voice collapses to the receipt, both labelled
        // opened in the pane locale.
        message.view_once_opened = true;
        message.kind = MessageKind::Image;
        assert_eq!(view_once_row(&message), Some(ViewOnceRow::OpenedMedia));
        message.kind = MessageKind::Video;
        assert_eq!(view_once_row(&message), Some(ViewOnceRow::OpenedMedia));
        message.kind = MessageKind::Voice;
        assert_eq!(view_once_row(&message), Some(ViewOnceRow::OpenedReceipt));
        assert_eq!(i18n::t("message.opened", Locale::En), "Opened");
        assert_eq!(i18n::t("message.opened", Locale::Id), "Dibuka");
    }

    #[test]
    fn location_rows_carry_the_map_snapshot_bytes() {
        let model = DemoModel::demo();
        let chat = model.chat(ChatId(1)).unwrap().clone();
        let mut location = model.messages_for(ChatId(1))[0].clone();
        location.kind = MessageKind::Location;
        location.body = "Studio".to_owned();
        location.media_bytes = Some(std::sync::Arc::from(crate::model::DEMO_PHOTO_PNG));
        let rows = build_rows(&chat, &[&location], model.now_minutes(), None);
        let row = rows
            .iter()
            .find_map(|row| match row {
                ConversationRow::Message(row) => Some(row),
                _ => None,
            })
            .unwrap();
        assert_eq!(row.photo.as_deref(), Some(crate::model::DEMO_PHOTO_PNG));
        // A location is not a photo fetch candidate.
        assert!(shown_photo_ids(&rows).is_empty());
    }

    #[test]
    fn ticks_follow_native_grammar() {
        let theme = Theme::dark();
        assert_eq!(tick_icon(MessageStatus::Sent, theme).0, Some(Icon::Done));
        assert_eq!(tick_icon(MessageStatus::Read, theme).0, Some(Icon::DoneAll));
        assert_eq!(tick_icon(MessageStatus::Read, theme).1, theme.colors.tick_read);
        assert_eq!(tick_icon(MessageStatus::Delivered, theme).1, theme.colors.text_faint);
        assert_eq!(tick_icon(MessageStatus::Failed, theme).0, None);
    }

    #[test]
    fn event_when_and_tally_lines_match_the_egui_wording() {
        let model = DemoModel::demo();
        let mut event = model.message(crate::model::MessageId(15)).unwrap().event.clone().unwrap();
        // Demo grid day 5 stands at 19:00 to 21:00; the
        // civil date is whatever the grid says, the
        // shape is the egui one.
        let line = event_when_line(&event, Locale::En).unwrap();
        assert!(line.ends_with("19:00 \u{2013} 21:00"), "{line}");
        assert_eq!(event_tally_line(&event, Locale::En), "2 going \u{b7} 1 maybe");
        assert_eq!(event_tally_line(&event, Locale::Id), "2 hadir \u{b7} 1 mungkin");
        event.going = 0;
        event.maybe = 0;
        assert_eq!(event_tally_line(&event, Locale::En), "No responses yet");
        event.start_time = 0;
        assert_eq!(event_when_line(&event, Locale::En), None);
    }

    #[test]
    fn font_step_scales_body_text_only() {
        let base = Theme::dark();
        let large = scaled_theme(base, 18);
        assert_eq!(large.type_scale.body, base.type_scale.body * 18.0 / 16.0);
        assert_eq!(large.type_scale.leading_body, base.type_scale.leading_body * 18.0 / 16.0);
        assert_eq!(scaled_theme(base, 16).type_scale.body, base.type_scale.body);
        assert!(scaled_theme(base, 14).type_scale.body < base.type_scale.body);
    }

    #[test]
    fn voice_prefetch_skips_held_and_view_once() {
        let (_model, mut rows) = demo_rows();
        for row in &mut rows {
            if let ConversationRow::Message(row) = row {
                row.message.kind = MessageKind::Voice;
                row.message.view_once = false;
            }
        }
        let all = shown_voice_ids(&rows, |_| false);
        assert_eq!(all.len(), 6);
        assert!(shown_voice_ids(&rows, |_| true).is_empty());
        if let ConversationRow::Message(row) = &mut rows[2] {
            row.message.view_once = true;
        }
        assert_eq!(shown_voice_ids(&rows, |_| false).len(), 5);
    }

    #[test]
    fn voice_prefetch_caps_at_the_cache_bound() {
        let (_model, mut rows) = demo_rows();
        // Twelve voice rows: only the most recent
        // cache-bound count prefetches.
        while rows.len() < 12 {
            let extra = rows.last().unwrap().clone();
            rows.push(extra);
        }
        for (index, row) in rows.iter_mut().enumerate() {
            if let ConversationRow::Message(row) = row {
                row.message.kind = MessageKind::Voice;
                row.message.view_once = false;
                row.message.id = MessageId(index as u64 + 100);
            }
        }
        let ids = shown_voice_ids(&rows, |_| false);
        assert_eq!(ids.len(), VOICE_PREFETCH_LIMIT);
        assert_eq!(ids.last(), Some(&MessageId(111)), "the newest note prefetches");
    }

    #[test]
    fn doodle_origins_cover_a_4k_pane() {
        let origins = doodle_origins(3840.0, 2160.0, 540.0, 981.0);
        // 8 columns by 3 rows; the last tile passes
        // the bottom-right corner.
        assert_eq!(origins.len(), 24);
        let (x, y) = *origins.last().unwrap();
        assert!(x + 540.0 >= 3840.0);
        assert!(y + 981.0 >= 2160.0);
        assert!(doodle_origins(0.0, 2160.0, 540.0, 981.0).is_empty());
        assert_eq!(doodle_origins(100.0, 100.0, 540.0, 981.0), vec![(0.0, 0.0)]);
        // A small pane paints a small grid, never the
        // 8K cover grid.
        assert_eq!(doodle_origins(1000.0, 900.0, 540.0, 981.0).len(), 2);
        // Non-finite bounds or tiles cover nothing.
        assert!(doodle_origins(f32::NAN, 900.0, 540.0, 981.0).is_empty());
        assert!(doodle_origins(1000.0, f32::INFINITY, 540.0, 981.0).is_empty());
        assert!(doodle_origins(1000.0, 900.0, f32::NAN, 981.0).is_empty());
        assert!(doodle_origins(1000.0, 900.0, 540.0, f32::INFINITY).is_empty());
    }
}
