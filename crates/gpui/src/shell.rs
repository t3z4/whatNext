//! The shell entity: navigation, layout, overlays, shortcuts.
//!
//! One entity owns every long-lived thing the frame reads: the
//! backend port and its render snapshot, the active [`Scheme`],
//! the [`Platform`] layout
//! state, the composer entity, the conversation row snapshot and
//! its `ListState`, and the floating-surface state (menu, dialog,
//! toast, emoji picker) from `primitives`. Render builds a fresh
//! element tree from that state and nothing else; handlers mutate
//! state, then `cx.notify()`. That is the GPUI entity/element
//! split the official docs describe (docs.rs/gpui-ce): entities
//! survive between frames, elements are thrown away after paint.
//!
//! Layout is a pure function of the window bounds, read from
//! `Window::viewport_size` every frame and mirrored into
//! [`Platform`] through `Context::observe_window_bounds`, so the
//! breakpoint decision and the painted tree can never disagree:
//!
//! * two-pane: 64 pt rail, list panel fixed at the native
//!   440 pt (yielding only when the window cannot hold it
//!   beside the conversation floor), conversation zone; the
//!   info drawer is
//!   a push column that wraps the conversation narrower, and
//!   only overlays it when the zone is under the conversation
//!   minimum (`platform::drawer_layout` decides, this module
//!   only places what it returns);
//! * single-pane: rail kept, panel and conversation take turns
//!   full-width, drawer is the whole screen;
//! * portrait (true 9:16 only, per `platform::PORTRAIT_MIN_ASPECT`):
//!   no rail, single-pane pages over a bottom navigation bar in
//!   the phone nav colors; the bar leaves while a conversation
//!   or the drawer is open, like the native phone shell.
//!
//! The panel switches between the chat list and one secondary
//! destination: the deep status, channels, communities,
//! calls, search and new-chat modules, the deep settings
//! pages, the business tools, or the media gallery. The
//! remaining [`Surface`] doors route by
//! [`Surface::deep_route`]: theme and about paint their
//! deep settings pages, location the media picker, and
//! the lock unlock screen paints the rotary PIN dial
//! gate whole-window, above every destination. The status viewer and composer, the channels
//! sheet and a live call stand above the shell through
//! their modules' overlay renders, the status share
//! placeholder takes the right pane while Status stands in
//! two-pane mode, and the portrait Updates page stacks the
//! status cards over the channels panel. The connect screen
//! takes the whole window, and the account switcher, bug
//! center, attach picker and its sub-pickers stand as
//! overlays. The rail paints the native stop order (Chats,
//! Calls, Updates, Channels, Communities, Meta AI, then the
//! update and bug-center entries above the profile avatar;
//! no Settings gear), and the portrait bottom bar paints
//! its four phone tabs from the same stop list in phone
//! order, so the two cannot drift.
//! Navigation labels resolve through `i18n` in the shell's
//! [`Locale`]; the deep modules keep their own source-locale
//! wording until their string tables land, except `connect`,
//! whose [`ConnectStrings`] fields the shell overrides from
//! the catalog where a key exists. Icon controls stamp their
//! accessibility node through `a11y` constructors, and Tab
//! walks the `a11y` focus registry the shell rebuilds each
//! frame from the destinations and overlays standing open.
//!
//! Data comes from a boxed `BackendPort`: the demo backend
//! for tests, shots and the default launch, the live adapter
//! when the host asks for a real session. The shell renders
//! from one owned snapshot (`BackendPort::snapshot`) rebuilt
//! whenever drained events say the backend moved, mutations
//! go through the port, and events drain once per frame
//! into connection, scheme and row refresh; a live shell
//! also polls on a timer so incoming rows land while the
//! window idles. UI state the port has no vocabulary for
//! yet (chat filter, search text) lives in the shell and is
//! stamped onto each snapshot, never written back as if the
//! backend owned it. Drafts, star and reaction writes are
//! port vocabulary and go through it.
//! Menus, the confirm dialog and the toast render through
//! `primitives` and anchor with GPUI's `deferred`/`anchored`
//! pair, clamped into the window by `primitives::clamp_origin`.
//! Keyboard commands are the `platform` shortcut registry: this
//! module registers the bindings, declares the `Workspace` key
//! context (and `Call` while the calls surface stands), and
//! answers every action through the `ShortcutGate` rule.
//!
//! Wiring the caller still owes: declare `mod shell;`, call
//! [`register`] once at startup, and open the window with
//! [`window_options`] and `cx.new(|cx| Shell::new(window, cx))`.
//!
//! Honesty notes: the rail and bottom bar paint the `icons`
//! facade paths (the Meta AI flower through its gradient
//! painter); the panel
//! and drawer modules paint at their fixed native widths
//! (440 / 408 pt), so in a narrower single-pane window or a
//! share-capped push drawer this shell clips them with
//! `overflow_hidden` rather than reflowing their internals;
//! actions with no backing transition yet (camera
//! capture on Windows, group creation, a status
//! reply's quoted send) say so in a toast, or settle
//! through the owning
//! module's failure note where it has one, instead of
//! pretending to work. Clear, delete and leave a chat,
//! the status heart, post, privacy, mute, delete and
//! media retry, channel follow and unfollow, list
//! retries, the self chat, poll and event sends, media
//! deletion, calls, and the business tools (own profile
//! and hours saves, catalog and collections, orders,
//! quick replies, labels) run through the port for
//! real; what the contract has no command for (placing
//! or updating an order, catalog item writes, away and
//! greeting messages, payments) names that reason.
//! The deep panels read the backend snapshot's real rows
//! (statuses, channels, communities, calls, chats and
//! messages) mapped into each module's props; what the
//! backend does not carry (a channel directory, community
//! groups and members, broadcast lists, countries) stays
//! an honest empty list, never invented rows. Snapshot minutes map onto unix seconds
//! one-to-one (`minutes * 60`, zone offset zero) so the
//! status and calls modules age their rows on the snapshot
//! clock; the port carries no timezone offset yet, so live
//! clock labels read UTC until that vocabulary lands. Channel
//! favorites, follower mutes, blocks and post reactions
//! settle on the wire through the port; the one
//! shell-local override left is cleared call peers,
//! because the contract carries no call-history delete
//! yet, so that clear stands session-local and never
//! claims to sync. The
//! business pages read the port's business data (the demo
//! backend's labelled fixtures in demo, the wire answers
//! live) and payments paint their unavailable notice,
//! never an invented balance; the connect
//! screen carries no QR payload in demo mode, and none in
//! live mode until the pairing surface owns
//! the QR and passkey events the port does not carry yet;
//! a live shell therefore starts on the connect screen and
//! leaves it when the backend reports linked. UNVERIFIED
//! against gpui-ce 0.2 specifically (read in the latest
//! docs.rs/gpui-ce and in the sibling modules, not compiled;
//! no build runs on this VM, the Upstash gate decides):
//! `observe_window_bounds`, `Context::subscribe` delivery
//! timing (the composer `Changed` handler reads the composer
//! entity), `Entity` as a child element, `deferred` priority,
//! `anchored` position/snap builders, `on_mouse_up_out`,
//! `KeyDownEvent` keystroke fields, the background executor
//! timer with `Context::spawn`, `f32::from(Pixels)`, and focus applied
//! from the render pass for the pending-focus flag.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    deferred, div, prelude::*, px, App, Context, Div, Entity, FocusHandle, FontWeight, ImageSource,
    KeyDownEvent, ListState, MouseButton, RenderImage, ScrollHandle, Subscription, Task, Window,
    WindowOptions,
};

use crate::a11y::{self, FocusEntry, FocusGroup, FocusRegistry};
use crate::app_lock::{GatePurpose, GateState, LockAction};
use crate::backend::{
    BackendError, BackendEvent, BackendPort, BusinessDayHours, BusinessHoursUpdate,
    BusinessOrderLoad, BusinessProfileState, BusinessProfileUpdate, CallControlKind,
    CallPhase as BackendCallPhase, ChannelActionKind, CommunityActionKind, ContactLookup,
    DemoBackend, GroupActionKind, OutgoingMedia, OutgoingMediaKind, OutgoingStatusMedia,
    PrivacyCategory,
};
use crate::business::{self, BusinessAction, BusinessState};
use crate::calls::{self, CallsAction, CallsState};
use crate::channels::{self, ChannelsAction, ChannelsState};
use crate::chat_list::{self, ChatListAction, ChatListState};
use crate::communities::{self, CommunitiesAction, CommunitiesState};
use crate::composer_view::{self, ComposerEvent, ComposerView, MentionCandidate};
use crate::connect::{self, ConnectAction, ConnectStrings, ConnectionState};
use crate::conversation::{self, Conversation, ConversationAction, ConversationRow};
use crate::desktop::{self, TrayRuntime};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::info_dock::{
    self, Disappearing, GalleryItem, GroupDock, GroupField, InfoAction, InfoDockProps, InfoSubpage,
    JoinRequest, MediaCounts, MediaTab, Member, ReportedEntry, StarredEntry,
};
use crate::live::LiveBackend;
use crate::media::{self, AttachKind, GalleryState, MediaAction, PickerState, PickerTab};
use crate::model::{
    ChannelId, ChannelPostKind, ChannelRole, ChatFilter, ChatId, ChatKind, CommunityId, DemoModel,
    MessageId, MessageKind, PhotoBytes, PinDuration, Privacy, Sender, StatusAudienceMode, StatusId,
    StatusKind as ModelStatusKind, StatusMediaFetch as ModelStatusFetch, StatusUpdate,
    StatusVideoSource, QUICK_REACTIONS,
};
use crate::msgmenu::{self, MessageMenuContext, MessageMenuRow};
use crate::new_chat::{self, NewChatAction, NewChatState};
use crate::platform::{
    self, DrawerPlacement, IssueFilter, LayoutMode, Platform, ShortcutAction, ShortcutDecision,
    ShortcutGate, WindowPlacement, WindowSize, CONTEXT_CALL, CONTEXT_WORKSPACE,
};
use crate::primitives::{
    self, ContextMenuState, DialogAction, DialogState, MenuItem, MenuState, NavKey, ToastKind,
    ToastState,
};
use crate::rowmenu::{
    self, BulkAction, ChatSelection, KebabRow, MuteChoice, PendingBusy, RowMenuRow,
};
use crate::search::{self, SearchAction, SearchState};
use crate::settings_deep::{
    self, AppLockError, AppLockStage, LanguageChoice, SettingToggle, SettingsAction,
    SettingsDeepState, SettingsPage, ThemeChoice,
};
use crate::status::{self, StatusAction, StatusState};
use crate::storage::{StorageClear, StorageReport};
use crate::surfaces::{DeepRoute, Surface};
use crate::theme::{Color, Scheme, Theme};
use crate::video_stage::{self, TransportAction as VideoTransportAction, VideoStage};
use crate::voice::{self, RecordingState, VoiceSpeed};

/// Register every key binding the shell answers: the platform
/// shortcut registry and the composer editing bindings. Call
/// once at startup, before opening the window.
pub fn register(cx: &mut App) {
    platform::bind_shortcuts(cx);
    composer_view::register_key_bindings(cx);
}

/// The main window's options for a first launch: the platform
/// default placement, sanitized, with the resize minimums.
#[must_use]
pub fn window_options() -> WindowOptions {
    platform::main_window_options(WindowPlacement::default())
}

/// Encoded profile-photo bytes as a GPUI image source, or
/// `None` when the bytes carry no format the avatar facade
/// can name (the facade then paints the native default
/// form, never a broken-image mark). The sniffing itself
/// lives in [`crate::avatar::photo_source`], the same half
/// of `avatar::seeded_bytes` a row prop carries; the bytes
/// ride along so the shell can tell a changed photo from
/// the standing one without re-sniffing every frame.
fn photo_source(photo: Option<&PhotoBytes>) -> Option<(PhotoBytes, ImageSource)> {
    let bytes = photo?;
    let source = crate::avatar::photo_source(bytes)?;
    Some((bytes.clone(), source))
}

/// One chat row's profile photo as the image source the
/// surface props carry (`status`, `calls`, `communities`
/// rows): the model bytes through the avatar facade's
/// sniffing, `None` while no photo has landed so the
/// surface paints its native default form. The tint seed
/// stays the surface's name hash until those row types
/// carry `chat.avatar_seed`; that half is outside the
/// shell, and this helper does not claim it.
fn chat_photo_source(chat: &crate::model::Chat) -> Option<ImageSource> {
    chat.photo.as_deref().and_then(crate::avatar::photo_source)
}

/// The local camera preview frame as an image source:
/// decoded RGBA pixels encoded once for the image
/// facade. A malformed frame (zero size, short buffer)
/// paints nothing, never a stretched guess.
fn preview_source(rgba: &[u8], width: u32, height: u32) -> Option<ImageSource> {
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image).write_to(&mut png, image::ImageFormat::Png).ok()?;
    crate::avatar::media_source(&png.into_inner())
}

/// The app data directory the egui app and the backend
/// share, so sticker packs read from the same place
/// both shells write.
fn backend_data_dir() -> PathBuf {
    ::backend::data_dir()
}

/// A staged file's mime from its extension, the egui
/// staging classification: photos and audio name their
/// format, a GIF is `image/gif`, everything else rides
/// as a generic document stream.
fn attach_mime(path: &std::path::Path, kind: media::StagedKind) -> String {
    let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
    match kind {
        media::StagedKind::Photo => {
            format!("image/{}", if ext == "jpg" { "jpeg" } else { ext.as_str() })
        }
        media::StagedKind::Gif => "image/gif".to_owned(),
        media::StagedKind::Video => format!("video/{ext}"),
        media::StagedKind::Audio => format!("audio/{ext}"),
        media::StagedKind::Document => "application/octet-stream".to_owned(),
    }
}

/// A staged file's size label, one decimal past bytes.
/// One standing event as draft fields, the cancel
/// dispatch's whole payload: every field rides, the
/// canceled flag aside, the egui rule.
fn event_fields_of(event: &crate::model::EventMessage) -> crate::backend::EventDraftFields {
    crate::backend::EventDraftFields {
        name: event.name.clone(),
        description: event.description.clone(),
        start_wall_minutes: event.start_wall_minutes,
        end_wall_minutes: (event.end_time > 0).then_some(event.end_wall_minutes),
        location: event.location.clone(),
        link: event.join_link.clone(),
        extra_guests: event.extra_guests,
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// Convert a sticker pack file to the 512x512 WebP the
/// wire carries, the egui sticker send's conversion:
/// fitted inside the square, centred on transparency.
fn sticker_webp(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("not a readable image: {e}"))?;
    let fitted = img.resize(512, 512, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(512, 512);
    let x = (512u32.saturating_sub(fitted.width())) / 2;
    let y = (512u32.saturating_sub(fitted.height())) / 2;
    image::imageops::overlay(&mut canvas, &fitted.to_rgba8(), i64::from(x), i64::from(y));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(canvas)
        .write_to(&mut out, image::ImageFormat::WebP)
        .map_err(|e| format!("WebP encode failed: {e}"))?;
    Ok(out.into_inner())
}

/// Prepare a picked profile picture the way every egui
/// picture picker does (`prepare_profile_jpeg`): limited
/// decode of the untrusted bytes, centre square crop,
/// capped at 640, JPEG quality 85. The channel, group
/// and community picture writes carry these bytes as
/// they stand; the caller crops and sizes, the protocol
/// does neither.
fn prepare_picture_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let unusable = || "That image cannot be used.".to_owned();
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unusable())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| unusable())?;
    let (width, height) = (img.width(), img.height());
    let side = width.min(height);
    if side == 0 {
        return Err(unusable());
    }
    let cropped = img.crop_imm((width - side) / 2, (height - side) / 2, side, side);
    let sized = if side > 640 {
        cropped.resize(640, 640, image::imageops::FilterType::Lanczos3)
    } else {
        cropped
    };
    let rgb = sized.to_rgb8();
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    image::ImageEncoder::write_image(
        encoder,
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|_| unusable())?;
    Ok(out)
}

/// Prepare a picked wallpaper photo: decode under the
/// same limits as a picture pick, cap the long side at
/// 1920 keeping the aspect (a wallpaper is not cropped
/// square), and re-encode as JPEG.
fn prepare_wallpaper_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let unusable = || "That image cannot be used.".to_owned();
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unusable())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| unusable())?;
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return Err(unusable());
    }
    let sized = if width.max(height) > 1920 {
        let scale = 1920.0 / f64::from(width.max(height));
        img.resize(
            ((f64::from(width) * scale).round() as u32).max(1),
            ((f64::from(height) * scale).round() as u32).max(1),
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let rgb = sized.to_rgb8();
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    image::ImageEncoder::write_image(
        encoder,
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|_| unusable())?;
    Ok(out)
}

/// Which surface a picture pick stands on. The pick flow
/// is one: platform dialog, square preparation, then the
/// bytes land where the target keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PictureTarget {
    /// The create channel page's photo disc.
    ChannelCreate,
    /// The open channel's photo, set at once.
    ChannelChange(ChannelId),
    /// The new group page's photo circle.
    GroupCreate,
    /// An open group's photo, set at once.
    GroupChange(ChatId),
    /// The create community page's photo step.
    CommunityCreate,
    /// The own profile photo, saved at once through the
    /// profile path and settled by the backend's answer.
    OwnProfile,
    /// The chat wallpaper photo, kept beside the slot
    /// settings document by the live adapter.
    Wallpaper,
}

/// One Nominatim place search, blocking; the caller
/// runs it off the UI thread. The egui picker's query
/// and bounds: five results, no redirects followed, a
/// capped answer, entries whose coordinates do not
/// parse or stand out of range skipped.
fn search_places_blocking(query: &str) -> Result<Vec<media::PlaceResult>, ()> {
    const MAX_SEARCH_BYTES: u64 = 1024 * 1024;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .user_agent("whatNext (https://github.com/t3z4/whatNext)")
        .build()
        .into();
    let mut response = agent
        .get("https://nominatim.openstreetmap.org/search")
        .query("format", "jsonv2")
        .query("limit", "5")
        .query("q", query)
        .call()
        .map_err(|_| ())?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_SEARCH_BYTES)
        .read_to_string()
        .map_err(|_| ())?;
    parse_place_results(&body)
}

/// Parse Nominatim's JSON array into place results.
fn parse_place_results(body: &str) -> Result<Vec<media::PlaceResult>, ()> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| ())?;
    let entries = value.as_array().ok_or(())?;
    let mut places = Vec::new();
    for entry in entries {
        let (Some(name), Some(latitude), Some(longitude)) = (
            entry.get("display_name").and_then(|v| v.as_str()),
            entry.get("lat").and_then(|v| v.as_str()).and_then(|v| v.parse::<f64>().ok()),
            entry.get("lon").and_then(|v| v.as_str()).and_then(|v| v.parse::<f64>().ok()),
        ) else {
            continue;
        };
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            continue;
        }
        places.push(media::PlaceResult {
            name: name.to_owned(),
            address: String::new(),
            latitude,
            longitude,
            distance_label: String::new(),
        });
    }
    Ok(places)
}

/// The WhatsApp Help Center the settings Help row
/// opens, the egui help page's address.
/// The Portrait bottom bar's painted height: the 64 pt
/// tab row over its 1 pt top border. The chat list
/// viewport ends above it, so the Page step measures
/// to there, not the window foot.
const BOTTOM_BAR_H: f32 = 65.0;

const HELP_CENTER_URL: &str = "https://faq.whatsapp.com";
/// The WhatsApp Privacy Policy the settings Help row
/// opens, the egui help page's address.
const PRIVACY_POLICY_URL: &str = "https://www.whatsapp.com/legal/privacy-policy";
/// The WhatsApp legal index the terms rows open, the
/// egui connect screen's address.
const TERMS_URL: &str = "https://www.whatsapp.com/legal";

/// The releases index the settings Help row opens.
fn releases_url() -> String {
    format!("https://github.com/{}/releases", core::crash::GITHUB_REPO)
}

/// Fold the backend's standing pairing QR payload
/// ([`BackendPort::qr_payload`]) into the connect state
/// machine. Returns whether anything moved, so the poll
/// timer knows to repaint: the wire `QrCode` and
/// `QrExpired` events produce no port event, so this
/// comparison on the drain cadence is the only signal
/// that a payload arrived, rotated or died.
///
/// The rules keep the platform gate honest: a payload is
/// refused once linked, settled or passkey-gated (the
/// passkey panel owns the screen and no stale code may
/// paint behind it); in code mode the payload is stored
/// without touching the phase, so switching back to QR
/// paints the current code instead of a waiting slot; a
/// payload that vanished (expired, logged out) retires
/// the painted code back to the waiting phase rather
/// than leaving a dead matrix scannable-looking.
/// The relink respawn decision, pure for its test: fire
/// only behind a logout that is waiting, once the old
/// run has ended, and only with a host factory. A run
/// that ended without a logout (the supervisor gave up)
/// never respawns here; its failure state stands.
/// Whether a composer change states typing: only a
/// user edit does, composing while the text stands
/// non-empty. A programmatic refill (draft restore,
/// edit start) and a bare selection move state
/// nothing, so opening a chat never sends composing.
fn typing_for_change(user_edit: bool, text: &str) -> Option<bool> {
    user_edit.then(|| !text.trim().is_empty())
}

fn should_respawn(awaiting: bool, session_ended: bool, has_factory: bool) -> bool {
    awaiting && session_ended && has_factory
}

fn sync_connect_qr(state: &mut platform::ConnectState, payload: Option<String>) -> bool {
    if !state.phase.is_pairing() || state.passkey.is_some() {
        return false;
    }
    match payload {
        Some(payload) if state.qr_payload.as_deref() != Some(payload.as_str()) => {
            if state.pair_mode == platform::PairMode::Code {
                state.qr_payload = Some(payload);
                true
            } else {
                state.qr_received(payload)
            }
        }
        Some(_) => {
            // Stored while code mode stood; QR mode needs
            // the waiting phase before the gate lets the
            // standing payload paint.
            if state.pair_mode == platform::PairMode::Qr
                && state.phase == platform::ConnectPhase::Starting
            {
                state.phase = platform::ConnectPhase::WaitingQr;
                true
            } else {
                false
            }
        }
        None if state.qr_payload.is_some() => {
            state.qr_payload = None;
            if state.phase == platform::ConnectPhase::WaitingQr {
                state.phase = platform::ConnectPhase::Starting;
            }
            true
        }
        None => false,
    }
}

/// Retires a closing stage's held frame into the
/// queue the next render drains with the window in
/// hand. A stage that presented nothing, or no stage
/// at all, retires nothing.
fn retire_stage_frame<T>(
    stage: Option<T>,
    retired: &mut Vec<Arc<RenderImage>>,
    into_frame: impl FnOnce(T) -> Option<Arc<RenderImage>>,
) {
    if let Some(frame) = stage.and_then(into_frame) {
        retired.push(frame);
    }
}

/// Retires call frames a slot stopped holding into the
/// queue the next render drains with the window in hand,
/// the video stages' rule. Only rendered frames hold an
/// atlas tile to evict; an encoded source (the local
/// preview) rides the asset cache's own bound. A frame
/// already queued is never queued twice, so no tile is
/// double-evicted however many slots named it.
/// The most retired call frames held for the next
/// render's atlas eviction. A window that stops rendering
/// (occluded, minimized) must not accumulate one `Arc`
/// per presented frame without bound, and the dedup scan
/// stays short; past the cap the shell stops applying new
/// frames until a render drains the queue, so the bound
/// holds without dropping an eviction on the floor.
const MAX_RETIRED_CALL_FRAMES: usize = 32;

fn retire_call_frames(frames: Vec<ImageSource>, retired: &mut Vec<Arc<RenderImage>>) {
    for source in frames {
        if let ImageSource::Render(frame) = source {
            if retired.len() < MAX_RETIRED_CALL_FRAMES
                && !retired.iter().any(|queued| Arc::ptr_eq(queued, &frame))
            {
                retired.push(frame);
            }
        }
    }
}

/// One raw decoder session per remote sender: a group
/// call interleaves access units from every camera, and
/// each stream references only its own last unit, so a
/// session belongs to one sender and senders never reset
/// each other. The session count is capped by the caller
/// at the roster size plus the unnamed stage sender, and
/// pruned on roster departure, camera off, call end and
/// account reset.
#[derive(Default)]
struct CallDecoderPool {
    sessions: HashMap<Option<String>, video::RawAuDecoder>,
}

impl CallDecoderPool {
    /// Decodes one drain's access units in arrival order,
    /// chain whole per sender, and returns only the newest
    /// decoded frame per sender: the units between two
    /// drains still decode (each references the last) but
    /// only the frame that will paint is converted and
    /// minted, never one atlas tile per unit that never
    /// presents. A sender past the session cap decodes
    /// nothing until a session frees.
    fn decode_batch(
        &mut self,
        units: Vec<(Option<String>, Vec<u8>, bool)>,
        session_cap: usize,
    ) -> Vec<(Option<String>, video::RawFrame)> {
        let mut latest: Vec<(Option<String>, video::RawFrame)> = Vec::new();
        for (sender, data, keyframe) in units {
            if !self.sessions.contains_key(&sender) {
                if self.sessions.len() >= session_cap {
                    continue;
                }
                let Ok(decoder) = video::RawAuDecoder::new() else {
                    continue;
                };
                self.sessions.insert(sender.clone(), decoder);
            }
            let Some(decoder) = self.sessions.get_mut(&sender) else {
                continue;
            };
            if let Some(frame) = decoder.decode_au(&data, keyframe) {
                match latest.iter_mut().find(|(held, _)| held == &sender) {
                    Some(slot) => slot.1 = frame,
                    None => latest.push((sender, frame)),
                }
            }
        }
        latest
    }

    fn retain(&mut self, keep: impl Fn(&Option<String>) -> bool) {
        self.sessions.retain(|sender, _| keep(sender));
    }

    fn remove(&mut self, sender: &Option<String>) {
        self.sessions.remove(sender);
    }

    fn clear(&mut self) {
        self.sessions.clear();
    }
}

/// The backend poll cadence: while remote call video
/// flows the drain stands at video rate, so access units
/// present as they land instead of bunching behind a
/// 200 ms timer at an effective five frames a second, the
/// egui stage's per-event wake; otherwise the idle
/// cadence stands.
fn poll_delay_ms(call_video_live: bool) -> u64 {
    if call_video_live {
        33
    } else {
        200
    }
}

/// Whether the conversation video pump must stand: a
/// stage already born pumps, and a shown video whose
/// fetch is still in flight keeps a waiting pump so the
/// frame presents the moment its source lands, with no
/// navigation needed to revive it. A settled poster
/// (ready with no source, or failed) waits for the
/// viewer's own fetch gesture instead of spinning.
fn conv_video_timer_wanted(stage_present: bool, fetch: Option<ModelStatusFetch>) -> bool {
    stage_present || fetch == Some(ModelStatusFetch::Loading)
}

/// Whether the GIF tile pump must stand. Only a
/// visible tile ticks: no candidate in the viewport,
/// or the surface hidden behind the app gate, the
/// connect screen, a panel page or a covering
/// overlay, stops the pump whole, the egui stream
/// rule where an unpainted stream does not pump. A stage
/// pumps while it plays, while its first frame is
/// still landing, and while autoplay stands over an
/// ended clip so the loop wraps; a paused first
/// frame or a held last frame under autoplay off, and
/// a failed stream, spin nothing. A fetch in flight
/// keeps a waiting pump so the landed source starts
/// looping with no navigation needed.
#[allow(clippy::too_many_arguments)]
fn gif_tile_timer_wanted(
    surface_hidden: bool,
    stage_present: bool,
    playing: bool,
    has_frame: bool,
    failed: bool,
    autoplay: bool,
    fetch: Option<ModelStatusFetch>,
) -> bool {
    if surface_hidden {
        return false;
    }
    if fetch == Some(ModelStatusFetch::Loading) {
        return true;
    }
    stage_present && !failed && (playing || !has_frame || autoplay)
}

/// Whether the tile asks the backend for a GIF's
/// moving picture: only a real GIF standing on no
/// source yet, not already asked, and never a
/// view-once GIF, whose bytes no linked device may
/// move. A failed fetch waits for the viewer's own
/// retry gesture, and an attempted ask latches so a
/// refusal, demo test mode above all, is asked once
/// and never spun on.
fn gif_tile_fetch_wanted(
    gif_playback: bool,
    view_once: bool,
    source_present: bool,
    fetch: ModelStatusFetch,
    attempted: bool,
) -> bool {
    gif_playback
        && !view_once
        && !source_present
        && !attempted
        && matches!(fetch, ModelStatusFetch::Idle | ModelStatusFetch::Ready)
}

/// Whether the conversation surface a GIF tile
/// stands on is actually painted and uncovered: the
/// app gate and the connect screen hold the whole
/// window, a single-pane panel page or the status
/// placeholder leaves the conversation unpainted, and
/// a covering overlay hides the stream. Only then
/// may the tile pump or fetch; anything else drops
/// the stage whole.
fn gif_tile_surface_visible(
    gate_standing: bool,
    connect_standing: bool,
    conversation_painted: bool,
    overlay_covering: bool,
) -> bool {
    !gate_standing && !connect_standing && conversation_painted && !overlay_covering
}

/// The fetch latch bound: past this many asked GIFs
/// the set clears whole, so a long session scrolling
/// past thousands of GIFs cannot grow it without
/// limit. Clearing can re-ask an old GIF once; the
/// alternative, an unbounded set, is worse.
const GIF_FETCH_LATCH_CAP: usize = 512;

/// Latches one GIF's silent fetch ask. The latch is
/// per message, so a candidate oscillating between
/// two GIFs asks each at most once, never once per
/// swing.
fn latch_gif_fetch(attempted: &mut HashSet<MessageId>, id: MessageId) {
    if attempted.len() >= GIF_FETCH_LATCH_CAP && !attempted.contains(&id) {
        attempted.clear();
    }
    attempted.insert(id);
}

/// Whether the opened viewer loops its GIF badge-only:
/// a real GIF, never view-once (sealed whole in this
/// shell, so its bytes never reach a player here), under
/// animated autoplay. The egui viewer rule: such a GIF
/// plays on sight, wraps at the end, and wears no
/// transport, so no tap, key or transport gesture
/// toggles it. With autoplay off it stands paused on
/// its first frame under the full transport instead,
/// and a plain video never loops.
fn gif_viewer_loop(gif_playback: bool, view_once: bool, autoplay: bool) -> bool {
    gif_playback && !view_once && autoplay
}

/// What one key asks of the open media viewer. Arrows
/// step and then resync the player, Activate toggles
/// the real player (or fetches the shown video), and
/// both are consumed inside the viewer so they never
/// fall through to a text field standing behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewerKeyAction {
    Step,
    TogglePlay,
    Escape,
    Pass,
}

fn viewer_key_action(nav: NavKey) -> ViewerKeyAction {
    match nav {
        NavKey::Left | NavKey::Right => ViewerKeyAction::Step,
        NavKey::Activate => ViewerKeyAction::TogglePlay,
        NavKey::Escape => ViewerKeyAction::Escape,
        _ => ViewerKeyAction::Pass,
    }
}

// ---------------------------------------------------------------------------
// Navigation vocabulary
// ---------------------------------------------------------------------------

/// What a completed lock-code setup does, the egui
/// `CodePrompt` purposes this shell carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupPurpose {
    /// Create then turn app lock on.
    Enable,
    /// Verify the standing code, then replace it.
    Change,
    /// Verify the standing code, then turn app lock off.
    Disable,
    /// Create, then lock this chat into the folder.
    CreateThenLock(ChatId),
    /// Create, then open this locked chat.
    CreateThenOpen(ChatId),
}

/// What the list panel shows. `Chats` is the chat list; every
/// other destination is a secondary surface in the same panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    Chats,
    /// A secondary surface; Status, Channels, Communities,
    /// Calls and Search paint their deep modules, the rest
    /// the generic slicing until their module lands.
    Surface(Surface),
    /// The new-chat family (picker, group, broadcast,
    /// labels, starred, blocked), in the panel. It has no
    /// rail stop: the chat list, its kebab and the
    /// shortcuts are its doors.
    NewChat,
    /// Business tools and their drilled pages, in the panel.
    Business,
    /// The connect screen, whole window. A demo session can
    /// leave it; a live pairing gate would hold it through
    /// the shortcut gate's connect flag.
    Connect,
}

/// What a rail stop does when picked. Most stops switch the
/// panel destination; Meta AI opens its bot chat, and the
/// lower set opens the update entry or the bug center, so
/// none of those three is a destination of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTarget {
    Destination(Destination),
    MetaAi,
    Update,
    BugCenter,
}

/// One rail entry, and for the four phone tabs also a
/// bottom-bar entry. The rail paints [`NAV_ITEMS`] in list
/// order (the native order); the bottom bar paints the
/// entries carrying a `bottom` position in that position
/// order (the phone order), so the two orders can differ
/// without either list drifting from the other.
#[derive(Debug, Clone, Copy)]
struct NavItem {
    target: NavTarget,
    /// Catalog key for the visible and accessible label.
    label_key: &'static str,
    /// Source-locale label for stops the core catalog subset
    /// has not copied a key for yet; the key wins whenever
    /// the catalog carries it.
    fallback: &'static str,
    icon: Icon,
    id: &'static str,
    /// Position in the phone bottom bar, when the stop is
    /// one of its four tabs.
    bottom: Option<usize>,
}

impl NavItem {
    fn label(self, locale: Locale) -> &'static str {
        i18n::try_t(self.label_key, locale).unwrap_or(self.fallback)
    }
}

/// The rail's top set, in the native order (the egui rail,
/// `crates/app/src/shell/rail.rs`): Chats, Calls, Updates,
/// Channels, Communities, Meta AI. The Updates stop paints
/// the status surface, which the portrait page stacks over
/// channels; there is no Settings gear and no switch-account
/// or gallery stop, matching native. Settings keeps its
/// egui doors: the chat-list kebab row, the account menu,
/// and the open-settings shortcut.
const NAV_ITEMS: &[NavItem] = &[
    NavItem {
        target: NavTarget::Destination(Destination::Chats),
        label_key: "nav.chats",
        fallback: "Chats",
        icon: Icon::ChatLines,
        id: "nav-chats",
        bottom: Some(0),
    },
    NavItem {
        target: NavTarget::Destination(Destination::Surface(Surface::Calls)),
        label_key: "nav.calls",
        fallback: "Calls",
        icon: Icon::Phone,
        id: "nav-calls",
        bottom: Some(3),
    },
    NavItem {
        target: NavTarget::Destination(Destination::Surface(Surface::Status)),
        label_key: "nav.updates",
        fallback: "Updates",
        icon: Icon::Status,
        id: "nav-status",
        bottom: Some(1),
    },
    NavItem {
        target: NavTarget::Destination(Destination::Surface(Surface::Channels)),
        label_key: "nav.channels",
        fallback: "Channels",
        icon: Icon::Channel,
        id: "nav-channels",
        bottom: None,
    },
    NavItem {
        target: NavTarget::Destination(Destination::Surface(Surface::Communities)),
        label_key: "nav.communities",
        fallback: "Communities",
        icon: Icon::Communities,
        id: "nav-communities",
        bottom: Some(2),
    },
    NavItem {
        target: NavTarget::MetaAi,
        label_key: "nav.meta_ai",
        fallback: "Meta AI",
        icon: Icon::MetaAi,
        id: "nav-meta-ai",
        bottom: None,
    },
];

/// The rail's lower set, above the profile avatar: the
/// update entry, then the bug center (the egui order).
const RAIL_LOWER: &[NavItem] = &[
    NavItem {
        target: NavTarget::Update,
        label_key: "nav.update",
        fallback: "Update",
        icon: Icon::Update,
        id: "nav-update",
        bottom: None,
    },
    NavItem {
        target: NavTarget::BugCenter,
        label_key: "nav.bug_center",
        fallback: "Bug center",
        icon: Icon::BugReport,
        id: "nav-bug-center",
        bottom: None,
    },
];

/// The phone bottom bar's tabs in painted order: Chats,
/// Updates, Communities, Calls (the egui portrait bar).
/// Exactly four; Settings is not a tab.
fn bottom_items() -> Vec<NavItem> {
    let mut items: Vec<NavItem> =
        NAV_ITEMS.iter().filter(|item| item.bottom.is_some()).copied().collect();
    items.sort_by_key(|item| item.bottom);
    items
}

/// The marker a nav stop paints at its icon's top right:
/// the unread count pill, the plain new-content dot, or
/// nothing. The native language is one or the other, never
/// both (the egui `rail_button` rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavMarker {
    None,
    Count(u32),
    Dot,
}

/// The marker for one stop, from the counts behind it. The
/// rail: Chats carries the unread count, Updates the
/// unviewed dot, the lower set its standing dot; every
/// other stop is bare, Meta AI included. The bottom bar
/// folds channels into Updates, so its dot answers for an
/// unviewed status or an unread channel post alike (the
/// egui portrait rule).
#[allow(clippy::too_many_arguments)]
fn nav_marker(
    target: NavTarget,
    bottom_bar: bool,
    unread: u32,
    unseen_status: u32,
    channel_unread: u32,
    bug_unseen: u32,
    update_standing: bool,
) -> NavMarker {
    match target {
        NavTarget::Destination(Destination::Chats) if unread > 0 => NavMarker::Count(unread),
        NavTarget::Destination(Destination::Surface(Surface::Status))
            if unseen_status > 0 || (bottom_bar && channel_unread > 0) =>
        {
            NavMarker::Dot
        }
        NavTarget::BugCenter if bug_unseen > 0 => NavMarker::Dot,
        NavTarget::Update if update_standing => NavMarker::Dot,
        _ => NavMarker::None,
    }
}

/// The Meta AI bot chat standing in the roster, by the
/// model's `meta_ai` flag (the live adapter sets it from
/// the bot address, never the display name). The backend
/// port carries no offered-but-never-opened bot yet, so a
/// roster without the bot answers `None` and the rail
/// flower's click is an honest no-op, the egui rule when
/// no bot is offered and no chat stands.
fn meta_ai_chat_id(chats: &[crate::model::Chat]) -> Option<ChatId> {
    chats.iter().find(|chat| chat.meta_ai).map(|chat| chat.id)
}

/// Whether the Meta AI stop reads selected: the chats
/// destination stands and the open chat is the bot chat
/// (the egui rule; the Chats stop reads selected beside
/// it, as native paints both).
fn meta_ai_selected(
    destination: Destination,
    open_chat: Option<ChatId>,
    meta_ai: Option<ChatId>,
) -> bool {
    destination == Destination::Chats && meta_ai.is_some() && open_chat == meta_ai
}

/// The selected rail disc's fill: the rail rung stepped
/// toward the ink, the egui `active_surface_step` values
/// (dark `#343535` over the rail, light `#efedea` over the
/// warm rung), computed from the theme tokens the same
/// way core computes them.
fn rail_disc(theme: Theme) -> Color {
    match theme.scheme {
        Scheme::Dark => theme.colors.bg_app.mix(Color::opaque(0xff_ffff), 0.10),
        Scheme::Light => theme.colors.bg_app.mix(Color::opaque(0xc2_bdb8), 0.15),
    }
}

/// Which page a single-pane window shows. Two-pane ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum MobilePage {
    #[default]
    Panel,
    Conversation,
}

/// Focus the next render must apply. Module callbacks
/// (`ChatListHandler` and friends) receive no `Window`, so a
/// handler records intent here and render, which has the
/// window, performs it exactly once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PendingFocus {
    #[default]
    None,
    Shell,
    Composer,
}

/// Which painted text field the shell's keyboard edits. The
/// deep modules paint values and ask for focus; the shell
/// owns the typing, one target at a time, exactly as it
/// already did for the chat-list search pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TextTarget {
    #[default]
    None,
    ChatSearch,
    SettingsSearch,
    GallerySearch,
    PickerSearch,
    /// A business page's painted field, named by its own
    /// `FieldId` vocabulary.
    Business(business::FieldId),
    BugSearch,
    LocationSearch,
    ContactSearch,
    /// A deep module's painted field, named by its own
    /// `Field` vocabulary; the shell edits the state
    /// string behind it.
    Status(status::Field),
    Channels(channels::Field),
    Communities(communities::Field),
    Calls(calls::Field),
    /// The new-chat page's field; `Field::Search` is
    /// whichever page query stands open.
    NewChat(new_chat::Field),
    /// The search family's open page query.
    SearchPage,
    /// The in-chat search bar's query.
    InChatSearch,
    /// An attach draft's field (poll, event, location
    /// name), named by the media module's vocabulary.
    Media(media::FieldId),
    /// A group settings field in the info dock.
    GroupInfo(GroupField),
    /// The own-profile editor's open field.
    Profile(settings_deep::ProfileField),
    /// The open gradient stop editor's hex draft.
    GradientStop,
}

/// Which attach sub-picker stands over the conversation.
/// The attach menu itself is `attach_state.open`; picking a
/// row that opens a picker swaps the menu for that picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaOverlay {
    Location,
    Contacts,
    Poll,
    Event,
    Forward,
}

/// One file staged above the composer: the tray item
/// the media module paints, plus the path and mime the
/// send reads. Bytes stay on disk until Send, the egui
/// staged flow's rule.
struct StagedEntry {
    item: media::StagedItem,
    path: PathBuf,
    mime: String,
}

/// A live camera capture session behind the attach Camera
/// row, the egui dialog's session shape: a worker thread
/// owns the camera (the `camera` crate) and posts RGBA
/// preview frames through a one-slot channel, so stale
/// frames drop instead of lagging the preview; the setup
/// channel carries the open result and any terminal
/// failure. Dropping the session stops the thread, so an
/// abandoned dialog cannot poll the camera forever.
struct CameraCapture {
    frame_rx: std::sync::mpsc::Receiver<(Vec<u8>, u32, u32)>,
    setup_rx: std::sync::mpsc::Receiver<Result<(), String>>,
    stop_tx: std::sync::mpsc::Sender<()>,
    /// Setup finished without error; the preview is live.
    ready: bool,
    /// The setup or terminal failure, when one landed.
    error: Option<String>,
    /// The last preview frame as an image source.
    preview: Option<ImageSource>,
    /// The last preview frame's pixels, kept for Take
    /// photo: the photo is written from these bytes.
    last_frame: Option<(Vec<u8>, u32, u32)>,
}

impl Drop for CameraCapture {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(());
    }
}

/// The capture size the Camera dialog negotiates: the
/// same 640x480 the egui dialog and the call camera use,
/// so one camera serves every caller at one shape.
const CAMERA_CAPTURE_W: u32 = 640;
const CAMERA_CAPTURE_H: u32 = 480;

/// The capture thread behind the Camera dialog, ported
/// from the egui dialog: opens the first camera, posts
/// the setup result, then loops dequeue, convert, post
/// until told to stop. A device error mid-loop posts a
/// terminal failure so the dialog reports it and disables
/// Take photo instead of freezing on the last frame.
/// Frames post at most 10 per second: the preview is a
/// viewfinder, not a recording. The shell's drain timer
/// wakes the UI; this thread never touches it.
fn camera_capture_thread(
    frame_tx: std::sync::mpsc::SyncSender<(Vec<u8>, u32, u32)>,
    setup_tx: std::sync::mpsc::Sender<Result<(), String>>,
    stop_rx: std::sync::mpsc::Receiver<()>,
) {
    let mut camera = match camera::Camera::open_first(CAMERA_CAPTURE_W, CAMERA_CAPTURE_H) {
        Ok(camera) => camera,
        Err(note) => {
            let _ = setup_tx.send(Err(note));
            return;
        }
    };
    if stop_rx.try_recv().is_ok() {
        return;
    }
    let _ = setup_tx.send(Ok(()));
    let (width, height) = (camera.width(), camera.height());
    let frame_interval = Duration::from_millis(100);
    let mut last_post: Option<Instant> = None;
    loop {
        if stop_rx.try_recv().is_ok() {
            return;
        }
        match camera.next_frame(Duration::from_millis(200)) {
            camera::FrameOutcome::Timeout => {}
            camera::FrameOutcome::Failed => {
                let _ =
                    setup_tx.send(Err("The camera stopped. Close this and try again.".to_owned()));
                return;
            }
            camera::FrameOutcome::Frame(frame) => {
                let pace_ok = last_post.is_none_or(|at| at.elapsed() >= frame_interval);
                if pace_ok {
                    last_post = Some(Instant::now());
                    if let Some(rgba) = yuyv_to_rgba(frame.data(), width, height) {
                        // Drop rather than queue stale video:
                        // the channel is shallow on purpose.
                        let _ = frame_tx.try_send((rgba, width, height));
                    }
                }
            }
        }
    }
}

/// Converts one YUYV frame to RGBA pixels (BT.601, the
/// egui conversion): two pixels share one U/V pair, so
/// each pair converts together. `None` for a short
/// buffer, an odd width, or a zero dimension.
fn yuyv_to_rgba(raw: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w % 2 != 0 || raw.len() < w * h * 2 {
        return None;
    }
    let clamp = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in (0..w).step_by(2) {
            let at = (y * w + x) * 2;
            let y0 = f32::from(raw[at]);
            let u = f32::from(raw[at + 1]) - 128.0;
            let y1 = f32::from(raw[at + 2]);
            let v = f32::from(raw[at + 3]) - 128.0;
            for (px, yy) in [(x, y0), (x + 1, y1)] {
                let base = (y * w + px) * 4;
                rgba[base] = clamp(1.164 * (yy - 16.0) + 1.596 * v);
                rgba[base + 1] = clamp(1.164 * (yy - 16.0) - 0.813 * v - 0.391 * u);
                rgba[base + 2] = clamp(1.164 * (yy - 16.0) + 2.018 * u);
                rgba[base + 3] = 255;
            }
        }
    }
    Some(rgba)
}

/// Scan one local GIF directory: the files directly in it
/// and one folder deep (the sticker packs' layout family),
/// only the looping containers [`media::gif_mime`] names.
/// Newest first by modification time, so a just-saved GIF
/// stands first; ids are the stable path hash. A `.gif`
/// file is its own thumbnail; a clip container paints the
/// labelled tile, since no poster frame is decoded here.
/// Nothing is seeded: a missing directory scans empty.
fn scan_local_gifs(
    root: &std::path::Path,
    recents: &[u64],
) -> (Vec<media::GifItem>, HashMap<u64, PathBuf>) {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut collect = |dir: &std::path::Path| {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && media::gif_mime(&path).is_some() {
                    paths.push(path);
                }
            }
        }
    };
    collect(root);
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut dirs: Vec<PathBuf> =
            entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
        dirs.sort();
        for dir in dirs {
            collect(&dir);
        }
    }
    paths.sort_by_key(|path| {
        std::cmp::Reverse(
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH),
        )
    });
    let mut items = Vec::new();
    let mut files = HashMap::new();
    for path in paths {
        let id = media::local_media_id(&path);
        if files.contains_key(&id) {
            continue;
        }
        let label = path
            .file_stem()
            .map_or_else(|| "GIF".to_owned(), |stem| stem.to_string_lossy().into_owned());
        let is_gif = media::gif_mime(&path) == Some("image/gif");
        let duration_secs = if is_gif { gif_duration_secs(&path) } else { 0 };
        files.insert(id, path.clone());
        items.push(media::GifItem {
            id,
            label,
            thumb: is_gif.then(|| {
                crate::asset_cache::resource_source(path, crate::asset_cache::ImageClass::Media)
            }),
            duration_secs,
            recent: recents.contains(&id),
        });
    }
    (items, files)
}

/// One GIF file's loop duration in whole seconds, summed
/// from its frame delays; zero when the file cannot be
/// read as a GIF or is too large to decode for a label,
/// so the tile paints the plain GIF mark instead of a
/// guessed duration.
fn gif_duration_secs(path: &std::path::Path) -> u32 {
    use image::AnimationDecoder;
    const MAX_LABEL_BYTES: u64 = 32 * 1024 * 1024;
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_LABEL_BYTES) {
        return 0;
    }
    let Ok(bytes) = std::fs::read(path) else { return 0 };
    let Ok(decoder) = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)) else {
        return 0;
    };
    let mut millis: u64 = 0;
    for frame in decoder.into_frames().take(600) {
        let Ok(frame) = frame else { return 0 };
        let (numer, denom) = frame.delay().numer_denom_ms();
        if denom > 0 {
            millis += u64::from(numer) / u64::from(denom);
        }
    }
    u32::try_from(millis / 1000).unwrap_or(u32::MAX)
}

/// One frame of status surface data from the port,
/// bundled so the props builder takes it whole.
struct StatusFrameData {
    feed: Vec<status::StatusItem>,
    mine: Vec<status::StatusItem>,
    contacts: Vec<status::StatusContact>,
    audience: status::AudienceRecord,
    emoji: Vec<status::EmojiEntry>,
}

/// One file staged in the status composer: the picked
/// bytes and the derived posting material (JPEG
/// thumbnail, probed duration), ready for the port's
/// media status post. The status module paints only the
/// chip; the shell holds the file behind it.
struct StagedStatusFile {
    name: String,
    video: bool,
    mime: String,
    data: Vec<u8>,
    thumbnail: Vec<u8>,
    seconds: u32,
}

/// The JPEG thumbnail a status post carries: the photo
/// itself at preview fidelity (longest side capped at
/// 320, quality 70), the egui composer's material.
/// Empty when the payload does not decode: the post
/// goes out without a preview, never a fabricated one.
fn status_jpeg_thumbnail(bytes: &[u8]) -> Vec<u8> {
    let Ok(img) = image::load_from_memory(bytes) else {
        return Vec::new();
    };
    let img = if img.width() > 320 || img.height() > 320 {
        img.resize(320, 320, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70);
    if image::ImageEncoder::write_image(
        encoder,
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        image::ExtendedColorType::Rgb8,
    )
    .is_err()
    {
        return Vec::new();
    }
    out
}

/// One staged video's duration in whole seconds, probed
/// from the ISO-BMFF movie header (`mvhd` inside `moov`)
/// MP4 and MOV files carry: duration units over the
/// header's timescale, rounded like the egui demuxer
/// probe. Zero when the container states none (another
/// container, a truncated header, a zero timescale): the
/// post states no duration rather than a guessed one.
/// The poster frame still needs the egui decoder, which
/// this shell does not carry yet, so a video posts
/// without a thumbnail, never a fabricated one.
fn status_video_seconds(bytes: &[u8]) -> u32 {
    fn boxes(bytes: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
        let mut rest = bytes;
        std::iter::from_fn(move || {
            if rest.len() < 8 {
                return None;
            }
            let size = u32::from_be_bytes(rest[0..4].try_into().ok()?) as usize;
            let kind: &[u8; 4] = rest[4..8].try_into().ok()?;
            let (header, total) = match size {
                0 => (8, rest.len()),
                1 => {
                    if rest.len() < 16 {
                        return None;
                    }
                    (16, usize::try_from(u64::from_be_bytes(rest[8..16].try_into().ok()?)).ok()?)
                }
                _ => (8, size),
            };
            if total < header || total > rest.len() {
                return None;
            }
            let body = &rest[header..total];
            rest = &rest[total..];
            Some((kind, body))
        })
    }
    let Some((_, moov)) = boxes(bytes).find(|(kind, _)| *kind == b"moov") else {
        return 0;
    };
    let Some((_, mvhd)) = boxes(moov).find(|(kind, _)| *kind == b"mvhd") else {
        return 0;
    };
    // Version 0: 32-bit creation, modification, timescale,
    // duration. Version 1: 64-bit times, then timescale
    // and a 64-bit duration.
    let (timescale, duration) = match mvhd.first() {
        Some(0) if mvhd.len() >= 20 => (
            u64::from(u32::from_be_bytes(mvhd[12..16].try_into().unwrap())),
            u64::from(u32::from_be_bytes(mvhd[16..20].try_into().unwrap())),
        ),
        Some(1) if mvhd.len() >= 32 => (
            u64::from(u32::from_be_bytes(mvhd[20..24].try_into().unwrap())),
            u64::from_be_bytes(mvhd[24..32].try_into().unwrap()),
        ),
        _ => return 0,
    };
    if timescale == 0 {
        return 0;
    }
    u32::try_from((duration + timescale / 2) / timescale).unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

/// Which menu stands open; the pick index maps back through
/// this, so menu items stay plain labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    ListKebab,
    ConversationMore,
    Message(MessageId),
    /// The chat-row context menu for one chat, anchored
    /// at the right-click point or under its hover
    /// chevron. Its Mute flyout stands beside it.
    RowChat(ChatId),
    /// The label checklist for one chat, opened from the
    /// row menu's list row; toggles apply at once and
    /// the menu stays open until dismissed.
    RowLabels(ChatId),
}

/// The open menu's snapshot: kind, painted items, and
/// the row sets picks map back through (message rows,
/// chat rows, label ids), as they stood at open.
type MenuSnapshot = (MenuKind, Vec<MenuItem>, Vec<MessageMenuRow>, Vec<RowMenuRow>, Vec<String>);

/// A destructive or consequential action waiting on the
/// confirm dialog. Only transitions the model really has run
/// on confirm; the rest report honestly (see `run_confirm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfirmAction {
    ClearChat(ChatId),
    BlockChat(ChatId),
    ReportChat(ChatId),
    DeleteChat(ChatId),
    ExitGroup(ChatId),
    /// The business editor delete the shell staged in
    /// `business_delete` (quick reply or label).
    DeleteBusiness,
    /// The member removal the shell staged in
    /// `group_remove_member`.
    RemoveGroupMember,
    /// Remove the group's photo.
    RemoveGroupPhoto(ChatId),
    /// Report one group message to its admins.
    ReportToAdmins(MessageId),
    /// Report one received message as spam, the menu's
    /// Report row behind its confirm.
    ReportMessage(MessageId),
    /// Cancel one of my own events, the menu's danger
    /// row behind its confirm, bound to its chat.
    CancelEvent(ChatId, MessageId),
    /// Settings chat history: archive every chat that
    /// is not archived yet.
    ArchiveAllChats,
    /// Settings chat history: clear every chat.
    ClearAllChats,
    /// Settings chat history: delete every chat.
    DeleteAllChats,
    /// Settings manage storage: clear cached videos.
    ClearVideoCache,
    /// Settings manage storage: clear saved downloads.
    ClearDownloads,
    /// Settings manage storage: clear the staged
    /// chat's media (`storage_clear_chat`).
    ClearChatMedia,
    /// Account menu: log out, unlinking this device.
    /// The confirm carries the native wording; nothing
    /// dispatches before it.
    LogOut,
}

/// One settings chat-history sweep over every chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AllChats {
    Archive,
    Clear,
    Delete,
}

/// Which business save stands in flight, so its
/// settlement navigates the right editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BusinessSaveKind {
    Profile,
    Hours,
    QuickReply,
    DeleteQuickReply,
    Label,
    DeleteLabel,
}

/// A business delete waiting on the confirm dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BusinessDelete {
    QuickReply(String),
    Label(String),
}

/// The message menu's follow-up choice dialog, the egui
/// `MenuChoice` pair this shell carries: the delete
/// forms alert and the pin duration sheet, each bound to
/// the chat the menu opened in so a pick after a chat
/// switch dispatches nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MsgChoice {
    DeleteForms { chat_id: ChatId, message_id: MessageId, everyone: bool, for_me: bool },
    PinDuration { chat_id: ChatId, message_id: MessageId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DialogKind {
    Confirm {
        title: String,
        body: String,
        confirm_label: String,
        danger: bool,
        action: ConfirmAction,
    },
    Shortcuts,
}

/// The one undo a standing toast can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Undo {
    Archived(ChatId, bool),
    Muted(ChatId, bool),
}

/// How a row-snapshot refresh must tell `ListState` what
/// changed, per the GPUI lists guide: reset for a whole new
/// conversation, splice for inserted/removed rows, remeasure
/// when a standing row changes height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowsRefresh {
    Reset,
    Append,
    Remeasure,
    Remove(usize),
}

/// Which backend stands behind the shell. The distinction is
/// honesty, not rendering: demo data must never pass as a
/// linked account, and a live shell must not borrow demo
/// affordances (the connect screen's demo exit, a pre-opened
/// chat marked read on launch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellMode {
    Demo,
    Live,
}

/// One dispatched outgoing call awaiting adoption: the
/// chat it belongs to (`None` for a link join), its
/// kind, and the approval choice a created link armed
/// for its join, applied once the call goes Active.
struct PendingOutgoingCall {
    chat_id: Option<ChatId>,
    video: bool,
    group: bool,
    link: bool,
    approval: Option<bool>,
}

// ---------------------------------------------------------------------------
// Entity
// ---------------------------------------------------------------------------

/// Spawns a fresh backend session for relinking after a
/// log out: the host's own spawn (the same slot, archive
/// and settings document, prepared fresh), handed back
/// as a port the shell connects at once. The shell never
/// spawns a session itself; without a factory a logged
/// out shell names the state and relinking waits for a
/// fresh launch, the demo standing.
pub type BackendFactory = Box<dyn FnMut() -> Box<dyn BackendPort>>;

/// The shell view entity. Construct with [`Shell::new`] inside
/// `cx.new`; it creates and subscribes to the composer entity
/// itself, so the caller only keeps the window's root handle.
pub struct Shell {
    backend: Box<dyn BackendPort>,
    /// The host's respawn factory for relinking after a
    /// log out; `None` in demo, where no session ends.
    respawn: Option<BackendFactory>,
    /// A `LoggedOut` landed and the fresh session waits
    /// on the old run actually ending (its event channel
    /// closing), the egui teardown order. Cleared by the
    /// respawn itself, so one logout respawns once.
    awaiting_respawn: bool,
    /// The composer entity still holds the ended
    /// account's draft text; the next render syncs it
    /// from the fresh snapshot (the drain that respawns
    /// has no context to update the entity with).
    composer_reset_pending: bool,
    mode: ShellMode,
    /// The render snapshot, rebuilt from the port whenever
    /// drained events say the backend moved, with shell-local
    /// state stamped in (see `refresh_view`).
    view: DemoModel,
    /// The own profile photo as a paintable source, rebuilt
    /// only when the snapshot bytes change: the avatar
    /// facade takes an `ImageSource`, the model carries
    /// encoded bytes, and decoding is GPUI's asset loader
    /// work once the source identity is stable.
    own_photo: Option<(PhotoBytes, ImageSource)>,
    /// Chat list filter chip; shell-local until the port
    /// grows filter vocabulary.
    filter: ChatFilter,
    /// Trimmed chat search query the list filters by.
    search_query: String,
    /// Live event poll cadence while the window idles.
    poll_timer: Option<Task<()>>,
    scheme: Scheme,
    locale: Locale,
    /// Whether the OS window is the active one, fed by
    /// `observe_window_activation`: the notification focus
    /// gate reads it, so a chat open in a background window
    /// still pops up, the egui rule.
    window_active: bool,
    platform: Platform,
    /// Handle to the main window, for the tray and
    /// notification-click paths that raise it from outside
    /// a render pass.
    window_handle: gpui::AnyWindowHandle,
    /// The window is fullscreen, read from the platform
    /// (`Window::is_fullscreen`) by the bounds observer,
    /// by the toggle's own read-back, and by every render
    /// pass, never set optimistically: if the window
    /// manager refuses or defers a toggle, the transport
    /// and viewer glyphs keep painting the real mode.
    window_fullscreen: bool,
    /// A viewer closed on a path with no `Context` to
    /// leave fullscreen through (the backend drain
    /// settling a delete): the exit is latched here and
    /// applied on the next render pass or poll tick,
    /// whichever reaches a window first.
    fullscreen_exit: FullscreenExitLatch,
    /// The running tray backend while the tray setting is
    /// on (live mode only; demo and tests never register
    /// a real tray icon).
    tray: Option<TrayRuntime>,
    /// Chat ids from clicked OS notification popups,
    /// drained on the poll cadence.
    notification_clicks: std::sync::mpsc::Receiver<u64>,
    /// Raw deep links waiting for the link drain: the
    /// cold-start argv token `main` queues here, plus
    /// whatever the poll collects from the platform queue
    /// and the link inbox. Validation happens in the
    /// drain, never at queue time.
    deep_link_queue: Vec<String>,
    /// The window already raised for the links queued
    /// behind the app gate, so the per-frame drain retry
    /// raises once per arrival, never in a notify loop.
    deep_link_gate_raised: bool,
    destination: Destination,
    /// Where a deep door opened from outside its panel
    /// (theme, about, location) returns on Back, instead
    /// of drilling to a parent page the user never stood
    /// on or dropping to the chat list.
    return_destination: Option<Destination>,
    mobile_page: MobilePage,
    /// The chat the conversation pane shows. Shell-owned, not
    /// the model's selection: Escape can close the pane while
    /// the model keeps its send target, and a single-pane
    /// window can rest on the list with a chat already open
    /// behind it.
    open_chat: Option<ChatId>,
    chat_list_state: ChatListState,
    rows: Rc<Vec<ConversationRow>>,
    list_state: ListState,
    composer: Entity<ComposerView>,
    focus_handle: FocusHandle,
    pending_focus: PendingFocus,
    /// Search text as typed; the model stores the trimmed
    /// query it matches with, this keeps the trailing space
    /// the trim would eat mid-word.
    search_text: String,
    text_target: TextTarget,
    settings_state: SettingsDeepState,
    settings_search: String,
    /// The own-profile editor's draft and save standing,
    /// seeded from the backend settings on open and
    /// settled only by the backend's answer.
    profile_editor: settings_deep::ProfileEditorState,
    /// The open gradient stop editor, when one stands.
    gradient_editor: Option<settings_deep::GradientEditorState>,
    /// The measured storage report behind the Storage
    /// pages, taken when a storage page opens and after
    /// a clear, never per frame: walking the folders is
    /// far too expensive to repeat per repaint. `None`
    /// before the first measure or on a backend with no
    /// files (demo), which the page says plainly.
    storage_report: Option<StorageReport>,
    /// The chat media clear staged behind its confirm:
    /// stem user part and the name the dialog worded.
    storage_clear_chat: Option<(String, String)>,
    /// A business-profile name save dispatched through
    /// the own-profile path and awaiting its settlement;
    /// the business editor's guard releases on that
    /// answer, not on dispatch.
    business_name_save_pending: bool,
    status_state: StatusState,
    /// The file staged in the status composer, bytes and
    /// posting material behind the display chip the
    /// status module paints. Cleared when the composer
    /// closes, the chip is removed, or the post lands; a
    /// failed post keeps it for the retry.
    status_staged: Option<StagedStatusFile>,
    /// The status viewer's progress cadence, while a run
    /// stands open.
    status_timer: Option<Task<()>>,
    /// The shown status video's player, while its fetched
    /// source stands. Dropping it stops the decode
    /// worker, the egui viewer's close rule.
    status_video: Option<VideoStage>,
    /// Frames closed stages retired, evicted from the
    /// atlas on the next render, when the window is in
    /// hand. At most one per close or step between
    /// renders, and every render drains it.
    status_video_retired: Vec<Arc<RenderImage>>,
    /// The video frame cadence, while a stage stands.
    status_video_timer: Option<Task<()>>,
    /// The media viewer's video player, while a
    /// conversation or gallery video stands on stage.
    /// Dropping it stops the decode worker: closing or
    /// stepping the viewer pauses by removal, the egui
    /// viewer's close rule.
    conv_video: Option<VideoStage>,
    /// Frames closed conversation stages retired,
    /// evicted from the atlas on the next render,
    /// window in hand, the status stage's rule.
    conv_video_retired: Vec<Arc<RenderImage>>,
    /// The conversation video frame cadence.
    conv_video_timer: Option<Task<()>>,
    /// The looping GIF tile's player, while a visible
    /// GIF owns it: the first visible GIF in stream
    /// order, the egui one-player rule. Dropping it
    /// stops the decode worker when the tile leaves
    /// the viewport or the viewer opens.
    gif_tile: Option<VideoStage>,
    /// The message the tile player stands on, so the
    /// pane keys its presented frame to that tile.
    gif_tile_id: Option<MessageId>,
    /// The GIF tile frame cadence, standing only
    /// while a visible tile actually ticks.
    gif_tile_timer: Option<Task<()>>,
    /// The GIFs whose moving picture the tile already
    /// asked for, one latch per message, so a refusal
    /// or a settled fetch is never re-asked when the
    /// candidate oscillates between two GIFs. Bounded:
    /// a full latch clears whole rather than growing
    /// with the account's history, and the account
    /// reset clears it with the session.
    gif_tile_fetch_attempted: HashSet<MessageId>,
    /// Frames closed GIF tile stages retired, evicted
    /// from the atlas on the next render, window in
    /// hand, the conversation stage's rule.
    gif_tile_retired: Vec<Arc<RenderImage>>,
    channels_state: ChannelsState,
    /// The chat a composing state was last sent for, so
    /// typing starts and stops on actual changes only,
    /// the egui discipline; the port dedupes by JID too.
    typing_sent_for: Option<ChatId>,
    communities_state: CommunitiesState,
    new_chat_state: NewChatState,
    search_state: SearchState,
    calls_state: CallsState,
    /// The remote call video decoder sessions, one per
    /// sender while their access units flow: a group
    /// call's cameras interleave and never reset each
    /// other. Roster departure, the remote camera going
    /// off, a stale frame expiring, the call ending or an
    /// account reset drops the session, and the next
    /// keyframe starts a fresh one.
    call_decoders: CallDecoderPool,
    /// Call frames replaced or torn down, evicted from
    /// the atlas on the next render, window in hand, the
    /// video stages' rule, capped at
    /// [`MAX_RETIRED_CALL_FRAMES`]: every render drains
    /// it, and a window that stops rendering stops
    /// applying new frames at the cap instead of holding
    /// one frame per presented picture.
    call_video_retired: Vec<Arc<RenderImage>>,
    /// Peers whose call history was cleared here; the port
    /// has no history delete yet.
    calls_cleared_peers: HashSet<String>,
    /// An outgoing call start or link join dispatched
    /// and awaiting its first phase report, which
    /// adopts the stage. The flags arm only when the
    /// dispatch actually left, the egui rule, so a dead
    /// channel never paints a later call with this
    /// start's kind.
    pending_outgoing_call: Option<PendingOutgoingCall>,
    /// A dial lookup that resolved, queued by the event
    /// drain; the render pass opens the chat and starts
    /// the voice call, the egui dial resolution.
    pending_dial_call: Option<ChatId>,
    business_state: BusinessState,
    /// The chat whose business is being browsed from its
    /// info dock; `None` stands the panel on the account's
    /// own business tools.
    business_browse_chat: Option<ChatId>,
    /// The dock business section's hours expander.
    business_dock_hours_expanded: bool,
    business_payments: business::PaymentsAvailability,
    /// The business save in flight, settled by
    /// `BusinessSaveSettled` (profile, hours, quick reply
    /// delete) or `LabelsChanged` (label writes).
    pending_business_save: Option<BusinessSaveKind>,
    business_delete: Option<BusinessDelete>,
    gallery_state: GalleryState,
    picker_state: PickerState,
    attach_state: media::AttachState,
    media_overlay: Option<MediaOverlay>,
    media_focused: Option<media::FieldId>,
    location_state: media::LocationState,
    /// Place results for the standing location query,
    /// resolved off the UI thread; `place_search_seq`
    /// names the newest search so a stale answer never
    /// replaces a fresher one.
    place_results: Vec<media::PlaceResult>,
    place_search_seq: u64,
    contact_state: media::ContactState,
    poll_draft: media::PollDraft,
    event_draft: media::EventDraft,
    /// The event the standing draft edits, bound to
    /// its chat so a submit after a chat switch
    /// dispatches nothing; `None` creates.
    event_edit: Option<(ChatId, MessageId)>,
    /// Polls whose View votes expansion stands open,
    /// the egui open set.
    poll_votes_open: HashSet<MessageId>,
    /// Files staged above the composer and their shared
    /// caption, in send order.
    staged: Vec<StagedEntry>,
    staged_caption: String,
    next_staged_id: u64,
    /// Sticker packs read from this device when the
    /// picker opens, with the file behind each sticker
    /// id. Pack favorites are device-local port state,
    /// persisted in the slot document; the synced
    /// favorite set is adopted by the port and never
    /// written from here, the egui rule. Recents are
    /// this session's sends.
    sticker_packs: Vec<media::StickerPack>,
    sticker_files: HashMap<u64, PathBuf>,
    sticker_recents: Vec<u64>,
    /// GIFs on this device, scanned from
    /// `plugin-state/gifs` when the picker opens or its
    /// GIFs tab is picked, with the file behind each id.
    /// Recents are this session's sends, like stickers.
    gif_items: Vec<media::GifItem>,
    gif_files: HashMap<u64, PathBuf>,
    gif_recents: Vec<u64>,
    /// The camera capture session while its dialog stands,
    /// and the drain timer that lands its frames.
    camera_capture: Option<CameraCapture>,
    camera_timer: Option<Task<()>>,
    /// The forward picker's standing state; the overlay
    /// paints it while `media_overlay` names Forward.
    forward_state: media::ForwardState,
    connection: ConnectionState,
    banner_dismissed: bool,
    phone_form: connect::PhoneForm,
    ceremony: connect::PasskeyCeremony,
    account_open: bool,
    /// The update dialog stands open. A manual check
    /// that finds a newer release opens it; Later and
    /// the backdrop close it while the offer (and the
    /// rail dot) stand, the egui dialog rule.
    update_dialog_open: bool,
    /// The standing check came from the silent daily
    /// gate: its checking and up-to-date phases paint
    /// no toast, only a standing offer announces.
    update_check_silent: bool,
    /// The standing offer's release notes, for the
    /// dialog body. `None` until a check lands one.
    update_notes: Option<String>,
    /// The standing offer's full release, kept so Update
    /// now downloads the exact assets the check saw. Set
    /// only while a newer release stands.
    update_release: Option<core::update::ReleaseInfo>,
    /// The staged launch target once a download verified
    /// and staged: the swapped-in binary, or the verified
    /// Windows installer. `None` until then, so Ready is
    /// never claimed before the swap or staging happened.
    update_target: Option<PathBuf>,
    /// This copy came from a system package and cannot
    /// replace itself; the offer points at the release
    /// page. Read once from the install location, the
    /// egui classification.
    update_system_package: bool,
    bug_open: bool,
    bug_filter: IssueFilter,
    bug_query: String,
    bug_expanded: Option<usize>,
    focus_registry: FocusRegistry,
    focus_stop: Option<String>,
    focus_return: Option<String>,
    drawer_subpage: InfoSubpage,
    /// Group settings drafts, seeded from the open
    /// group when the dock first paints it and reseeded
    /// when the open group changes.
    group_subject_draft: String,
    group_description_draft: String,
    group_draft_chat: Option<ChatId>,
    /// Member list search and cap standing, reset when
    /// the drawer opens, the egui dock reset.
    group_member_search: String,
    group_member_search_open: bool,
    group_members_expanded: bool,
    /// The add-participant share-history switch.
    group_share_history: bool,
    /// Own member label draft, its seed chat, whether
    /// the editor stands open under the member list,
    /// and whether a save is in flight.
    group_label_draft: String,
    group_label_draft_chat: Option<ChatId>,
    group_label_open: bool,
    group_label_pending: bool,
    /// A member removal waiting on its confirm dialog:
    /// group, member address, member name.
    group_remove_member: Option<(ChatId, String, String)>,
    /// The standing lock gate (app or folder), when one
    /// holds. While the app gate holds the shell paints
    /// nothing else and the backend poll halts, the egui
    /// rule; the entry inside wipes on every submit.
    gate: Option<GateState>,
    /// The locked chat a folder gate will open.
    pending_locked_chat: Option<ChatId>,
    /// The folder gate passed this session; locking the
    /// app closes it again.
    folder_unlocked: bool,
    /// The setup prompt's entry, held like the gate's:
    /// wiped on settle, cancel and mode switch, never
    /// logged. `settings_state` counts its length only.
    setup_entry: GateState,
    /// The first create entry awaiting its confirmation.
    setup_first: Option<String>,
    /// What a completed setup does.
    setup_purpose: SetupPurpose,
    menu: Option<MenuKind>,
    menu_state: MenuState,
    context_menu_state: ContextMenuState,
    menu_origin: (f32, f32),
    /// The open menu's items and message rows as they
    /// stood at open: a pick reads this snapshot, never
    /// a recomputation whose indices moved under it.
    menu_snapshot: Option<MenuSnapshot>,
    /// The open menu's painted width: the row menu hugs
    /// its longest label inside the measured native box,
    /// the other menus stand at 240.
    menu_width: f32,
    /// The row menu's mute flyout standing beside it, for
    /// this chat; keyboard focus rides `flyout_focused`.
    mute_flyout: Option<ChatId>,
    flyout_state: MenuState,
    flyout_focused: bool,
    /// The open kebab's rows as they stood at open, so a
    /// business answer landing under the menu cannot
    /// re-mean an index.
    kebab_rows: Vec<KebabRow>,
    /// The label checklist's scroll, tracked so keyboard
    /// highlight reveals its row inside the capped
    /// surface.
    checklist_scroll: ScrollHandle,
    /// The standing Select chats mode, entered from the
    /// list kebab and left by its close, Escape, or a
    /// bulk action.
    chat_selection: Option<ChatSelection>,
    /// The clear-chat dialog's keep-starred choice: the
    /// user's last choice stands, default off, no open
    /// site re-arms it.
    clear_keep_starred: bool,
    /// The clear and delete dispatches awaiting their
    /// confirming or failure report: the busy notice
    /// retires only when its own last report lands.
    pending_busy: PendingBusy,
    /// The point that opened the row menu (right-click
    /// or hover chevron), captured for native anchoring.
    row_menu_point: Option<(ChatId, f32, f32)>,
    /// The bubble point that opened the message menu,
    /// captured on mouse down, for native anchoring.
    menu_anchor_point: Option<(MessageId, f32, f32)>,
    /// Keyboard highlight over the reaction strip cells
    /// (the six quick emoji, then the expand disc).
    strip_highlight: Option<usize>,
    dialog: Option<DialogKind>,
    dialog_state: DialogState,
    /// Wire failure notices queued by the event drain,
    /// which has no context to raise a toast with; the
    /// render pass flushes them.
    pending_notices: Vec<String>,
    /// A lookup-resolved chat queued by the event drain,
    /// which has no context to activate it with; the
    /// render pass opens it.
    pending_open_chat: Option<ChatId>,
    toasts: ToastState,
    toast_undo: Option<Undo>,
    toast_timer: Option<Task<()>>,
    emoji_open: bool,
    /// The create channel name field's emoji picker
    /// stands open (the egui create page's emoji button;
    /// a pick appends to the name).
    channels_emoji_open: bool,
    /// The create channel page's picked picture, prepared
    /// square JPEG bytes; the disc previews them through
    /// the draft. The create command carries no photo, so
    /// a submit clones them into
    /// `pending_channel_create_picture` and the created
    /// settlement sets them on the new channel, the egui
    /// pending-picture pattern.
    channel_create_picture: Option<Vec<u8>>,
    pending_channel_create_picture: Option<Vec<u8>>,
    /// The create community page's picked picture and its
    /// preview source; the created settlement sets the
    /// bytes on the parent group.
    community_create_picture: Option<(Vec<u8>, ImageSource)>,
    /// The new group page's picked picture; the bytes
    /// ride the pending group create once that write
    /// stands behind the port.
    group_create_picture: Option<Vec<u8>>,
    /// The picked picture cloned at create dispatch; the
    /// created settlement sets it on the new group, the
    /// channel create's pending-picture pattern.
    pending_group_create_picture: Option<Vec<u8>>,
    /// Emoji picked in the media picker, inserted on the
    /// next frame: the handler has no `Window`, the
    /// composer insertion needs one.
    pending_emoji: Option<String>,
    /// The voice recording in progress and its capture
    /// engine; the bar above the composer paints from
    /// both, and switching chats cancels the take.
    recording: Option<RecordingState>,
    recorder: Option<voice::Recorder>,
    recording_press_at: Option<Instant>,
    recording_timer: Option<Task<()>>,
    /// The own message being edited in the composer,
    /// with the edit bar above it; mutually exclusive
    /// with a fresh send, the egui composer target.
    editing: Option<MessageId>,
    /// Armed reply targets parked per chat, the egui
    /// composer parking: switching chats keeps each
    /// chat's reply bar standing for its return, and a
    /// target never crosses chats.
    reply_targets: HashMap<ChatId, MessageId>,
    /// The message the full reaction picker stands over,
    /// opened from the menu strip's expand affordance or
    /// its React row.
    reaction_picker: Option<MessageId>,
    /// Keyboard highlight over the picker grid cells.
    picker_highlight: Option<usize>,
    /// The delete-forms / pin-duration choice dialog.
    msg_choice: Option<MsgChoice>,
    /// Keyboard highlight over the choice dialog rows,
    /// cancel last.
    choice_highlight: Option<usize>,
    /// Per-message playback rates chosen on the speed
    /// pill, the egui rate map.
    voice_speeds: HashMap<MessageId, VoiceSpeed>,
    /// The standing playback session, one note at a
    /// time; dropping it stops the sound.
    voice_player: Option<(MessageId, voice::VoicePlayer)>,
    /// The note the user most recently asked to hear;
    /// fetched bytes start a player only for this one.
    voice_wanted: Option<MessageId>,
    voice_fetching: HashSet<MessageId>,
    /// A waveform seek parked while its note's bytes are
    /// still fetching, applied when the player is
    /// created, the egui pending seek. A later seek on
    /// the same note replaces it; a play press clears it.
    voice_pending_seek: Option<(MessageId, f32)>,
    /// Decoded-source bytes held for replay: notes
    /// recorded here and notes already fetched, memory
    /// only, bounded by evicting the whole cache past
    /// a handful of notes.
    voice_bytes: HashMap<MessageId, Vec<u8>>,
    voice_timer: Option<Task<()>>,
    /// Fetched voice bytes queued by the drain, which
    /// has no context to start the player with; the
    /// render pass starts it.
    pending_voice_start: Option<(MessageId, Vec<u8>)>,
    started: Instant,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    /// The demo shell: deterministic data for tests, headless
    /// shots and the explicit `--demo` launch. The binary's
    /// default launch is [`Shell::live`]; demo data is never
    /// the final source a plain launch paints.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_backend(window, cx, Box::new(DemoBackend::demo()), ShellMode::Demo, None)
    }

    /// The live shell over a real backend session (or the
    /// fake, which speaks the same contract). Starts on the
    /// connect screen with no chat open; the linked event
    /// moves it to the chat list.
    pub fn live(
        window: &mut Window,
        cx: &mut Context<Self>,
        backend: LiveBackend,
        respawn: BackendFactory,
    ) -> Self {
        Self::with_backend(window, cx, Box::new(backend), ShellMode::Live, Some(respawn))
    }

    /// A shell over any port implementation. The backend is
    /// asked to connect here; a refusal lands in the
    /// connection state and the log, never silently.
    pub fn with_backend(
        window: &mut Window,
        cx: &mut Context<Self>,
        mut backend: Box<dyn BackendPort>,
        mode: ShellMode,
        respawn: Option<BackendFactory>,
    ) -> Self {
        let connect_error = backend.connect().err();
        if let Some(error) = &connect_error {
            eprintln!("whatNext-gpui: backend connect failed: {error}");
        }
        let view = backend.snapshot();
        let scheme = scheme_of(view.settings.theme);
        // Demo opens its first chat so shots and first paint
        // show a conversation; live opens nothing, because
        // opening would mark a real chat read on launch.
        let open_chat = match mode {
            ShellMode::Demo => view.visible_chats().first().map(|chat| chat.id),
            ShellMode::Live => None,
        };
        let settings_state = settings_seed(&view);
        // Lock on launch, the egui rule: an enabled app
        // lock with a verifier gates the whole window
        // before anything else paints. Enabled with no
        // code is no gate (the loader already folded
        // that), and there is no idle timer in egui, so
        // none stands here either.
        let gate = (view.settings.app_lock_enabled && view.settings.lock_code.is_some())
            .then(|| GateState::new(GatePurpose::App));

        // No close interception: gpui-ce 0.2.2 has no
        // window hide API (desktop::WINDOW_HIDE_SUPPORTED),
        // so closing the window quits even while the tray
        // icon stands. Residence returns when the API does.
        let started = Instant::now();
        let composer = cx.new(ComposerView::new);
        let subscriptions = vec![
            cx.subscribe(&composer, |this, composer, event, cx| {
                this.on_composer_event(&composer, event.clone(), cx);
            }),
            cx.observe_window_activation(window, |this, window, _cx| {
                this.window_active = window.is_window_active();
                this.sync_presence();
            }),
            cx.observe_window_bounds(window, |this, window, cx| {
                let size = window.viewport_size();
                let before = this.platform.mode;
                this.platform.on_resize(f32::from(size.width), f32::from(size.height));
                // Fullscreen truth comes from the platform,
                // whoever asked for it (a viewer toggle, the
                // window manager): glyphs sync here, and
                // the platform restores the pre-fullscreen
                // size and position itself on the way out.
                let fullscreen = window.is_fullscreen();
                let fullscreen_changed = fullscreen != this.window_fullscreen;
                this.window_fullscreen = fullscreen;
                if let Some(viewer) = &mut this.gallery_state.viewer {
                    viewer.fullscreen = fullscreen;
                }
                if this.platform.mode != before || fullscreen_changed {
                    cx.notify();
                }
            }),
        ];

        let own_photo = photo_source(view.settings.own_photo.as_ref());
        let mut shell = Self {
            backend,
            respawn,
            awaiting_respawn: false,
            composer_reset_pending: false,
            mode,
            view,
            own_photo,
            filter: ChatFilter::All,
            search_query: String::new(),
            poll_timer: None,
            scheme,
            locale: Locale::default(),
            window_active: window.is_window_active(),
            platform: Platform::new(WindowSize::default()),
            window_handle: window.window_handle(),
            window_fullscreen: window.is_fullscreen(),
            fullscreen_exit: FullscreenExitLatch::default(),
            tray: None,
            notification_clicks: platform::register_notification_clicks(),
            deep_link_queue: Vec::new(),
            deep_link_gate_raised: false,
            destination: match mode {
                ShellMode::Demo => Destination::Chats,
                ShellMode::Live => Destination::Connect,
            },
            return_destination: None,
            mobile_page: MobilePage::Panel,
            open_chat,
            chat_list_state: ChatListState::new(),
            rows: Rc::new(Vec::new()),
            list_state: conversation::new_list_state(0),
            composer,
            focus_handle: cx.focus_handle(),
            pending_focus: PendingFocus::Shell,
            search_text: String::new(),
            text_target: TextTarget::None,
            settings_state,
            settings_search: String::new(),
            profile_editor: settings_deep::ProfileEditorState::default(),
            gradient_editor: None,
            storage_report: None,
            storage_clear_chat: None,
            business_name_save_pending: false,
            status_state: StatusState::new(),
            status_staged: None,
            status_timer: None,
            status_video: None,
            conv_video: None,
            conv_video_retired: Vec::new(),
            conv_video_timer: None,
            status_video_retired: Vec::new(),
            gif_tile: None,
            gif_tile_id: None,
            gif_tile_timer: None,
            gif_tile_fetch_attempted: HashSet::new(),
            gif_tile_retired: Vec::new(),
            status_video_timer: None,
            channels_state: ChannelsState::default(),
            typing_sent_for: None,
            communities_state: CommunitiesState::default(),
            new_chat_state: NewChatState::new(),
            search_state: SearchState::new(),
            calls_state: CallsState::new(),
            call_decoders: CallDecoderPool::default(),
            call_video_retired: Vec::new(),
            calls_cleared_peers: HashSet::new(),
            pending_outgoing_call: None,
            pending_dial_call: None,
            business_state: BusinessState::default(),
            business_browse_chat: None,
            business_dock_hours_expanded: false,
            business_payments: business::PaymentsAvailability::Unavailable(
                "Payments are not available in this build".to_owned(),
            ),
            pending_business_save: None,
            business_delete: None,
            gallery_state: GalleryState::global(),
            picker_state: PickerState::default(),
            attach_state: media::AttachState::default(),
            media_overlay: None,
            media_focused: None,
            location_state: media::LocationState::default(),
            place_results: Vec::new(),
            place_search_seq: 0,
            contact_state: media::ContactState::default(),
            poll_draft: media::PollDraft::default(),
            event_draft: media::EventDraft::default(),
            event_edit: None,
            poll_votes_open: HashSet::new(),
            staged: Vec::new(),
            staged_caption: String::new(),
            next_staged_id: 1,
            sticker_packs: Vec::new(),
            sticker_files: HashMap::new(),
            sticker_recents: Vec::new(),
            gif_items: Vec::new(),
            gif_files: HashMap::new(),
            gif_recents: Vec::new(),
            camera_capture: None,
            camera_timer: None,
            forward_state: media::ForwardState::default(),
            connection: match (mode, &connect_error) {
                (ShellMode::Demo, _) => ConnectionState::Online,
                (ShellMode::Live, Some(error)) => ConnectionState::Lost(error.to_string()),
                (ShellMode::Live, None) => ConnectionState::Offline,
            },
            banner_dismissed: false,
            phone_form: connect::PhoneForm::default(),
            ceremony: connect::PasskeyCeremony::default(),
            account_open: false,
            update_dialog_open: false,
            update_check_silent: false,
            update_notes: None,
            update_release: None,
            update_target: None,
            update_system_package: matches!(
                crate::update::install_location().1,
                core::update::InstallKind::SystemPackage
            ),
            bug_open: false,
            bug_filter: IssueFilter::default(),
            bug_query: String::new(),
            bug_expanded: None,
            focus_registry: FocusRegistry::new(),
            focus_stop: Some("nav-chats".to_owned()),
            focus_return: None,
            drawer_subpage: InfoSubpage::Root,
            group_subject_draft: String::new(),
            group_description_draft: String::new(),
            group_draft_chat: None,
            group_member_search: String::new(),
            group_member_search_open: false,
            group_members_expanded: false,
            group_share_history: false,
            group_label_draft: String::new(),
            group_label_draft_chat: None,
            group_label_open: false,
            group_label_pending: false,
            group_remove_member: None,
            gate,
            pending_locked_chat: None,
            folder_unlocked: false,
            setup_entry: GateState::new(GatePurpose::App),
            setup_first: None,
            setup_purpose: SetupPurpose::Enable,
            menu: None,
            menu_state: MenuState::new(),
            context_menu_state: ContextMenuState::new(),
            menu_origin: (0.0, 0.0),
            menu_snapshot: None,
            menu_width: 240.0,
            mute_flyout: None,
            flyout_state: MenuState::new(),
            flyout_focused: false,
            kebab_rows: Vec::new(),
            checklist_scroll: ScrollHandle::new(),
            chat_selection: None,
            clear_keep_starred: false,
            pending_busy: PendingBusy::new(),
            row_menu_point: None,
            menu_anchor_point: None,
            strip_highlight: None,
            dialog: None,
            dialog_state: DialogState::new(2),
            pending_notices: Vec::new(),
            pending_open_chat: None,
            toasts: ToastState::new(),
            toast_undo: None,
            toast_timer: None,
            emoji_open: false,
            channels_emoji_open: false,
            channel_create_picture: None,
            pending_channel_create_picture: None,
            community_create_picture: None,
            group_create_picture: None,
            pending_group_create_picture: None,
            pending_emoji: None,
            recording: None,
            recorder: None,
            recording_press_at: None,
            recording_timer: None,
            editing: None,
            reply_targets: HashMap::new(),
            reaction_picker: None,
            picker_highlight: None,
            msg_choice: None,
            choice_highlight: None,
            voice_speeds: HashMap::new(),
            voice_player: None,
            voice_wanted: None,
            voice_fetching: HashSet::new(),
            voice_pending_seek: None,
            voice_bytes: HashMap::new(),
            voice_timer: None,
            pending_voice_start: None,
            started,
            _subscriptions: subscriptions,
        };
        if mode == ShellMode::Demo {
            // The demo session stands linked; the connect
            // screen is reachable for inspection but holds
            // no gate. Opening its first chat marks it read
            // through the port, the same transition a tap
            // makes.
            shell.platform.connect.linked();
            if let Some(id) = open_chat {
                let _ = shell.backend.mark_read(id);
            }
        }
        // The persisted stamp seeds the update machine,
        // so the daily gate reads the last completed
        // check across launches, not this process.
        shell.platform.update.last_check_unix = shell.backend.settings().update_last_check;
        // A previous swap's `.old` backup is retired once
        // the new copy is running, the egui startup rule.
        crate::update::cleanup_stale_backup();
        shell.drain_backend_events();
        shell.refresh_view();
        shell.refresh_rows(RowsRefresh::Reset);
        shell.sync_composer(cx);
        if mode == ShellMode::Live {
            // Autostart reconcile against the stored
            // setting, silent like the egui startup: desktop
            // integration must never block the app from
            // starting, and a moved binary repairs its entry
            // here. Tests never write a real entry.
            if !cfg!(test) {
                if let Err(error) = desktop::sync_autostart(shell.backend.settings().autostart) {
                    eprintln!("whatNext-gpui: autostart reconcile failed: {error}");
                }
            }
            shell.tray_step(cx, false);
            shell.start_poll_timer(cx);
            shell.maybe_silent_update_check(cx);
        }
        shell
    }

    /// Poll the live backend while the window idles, so
    /// incoming rows land without waiting for input. The
    /// backend wake callback cannot reach this entity before
    /// the window exists, so a short timer is the honest
    /// cadence; it notifies only when events actually moved.
    fn start_poll_timer(&mut self, cx: &mut Context<Self>) {
        self.poll_timer = Some(cx.spawn(async move |this, cx| loop {
            let delay = this
                .update(cx, |shell, _| {
                    poll_delay_ms(shell.calls_state.active.as_ref().is_some_and(|call| {
                        call.remote_video_on
                            && matches!(
                                call.phase,
                                calls::CallPhase::Ringing
                                    | calls::CallPhase::Connecting
                                    | calls::CallPhase::Active
                            )
                    }))
                })
                .unwrap_or(200);
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    // The app gate halts the backend poll,
                    // the egui lock rule: nothing drains
                    // behind a locked window.
                    // Tray picks and notification clicks
                    // answer even behind the app gate: Open
                    // raises the window, Quit quits, and a
                    // click never opens a chat past the gate.
                    shell.tray_step(cx, true);
                    shell.drain_notification_clicks(cx);
                    shell.drain_deep_links(cx, true);
                    if shell.app_locked() {
                        return true;
                    }
                    let drained = shell.drain_backend_events();
                    shell.sync_presence();
                    shell.apply_pending_fullscreen_exit(cx);
                    if drained {
                        cx.notify();
                    }
                    // A video source that landed in the
                    // drain above stands a stage with no
                    // pump yet; the poll holds the context
                    // the drain lacks, so it arms the timer.
                    shell.ensure_conv_video_timer(cx);
                    // A GIF scrolled into view since the
                    // last tick starts looping on this
                    // cadence; scrolling itself raises no
                    // shell render to arm it from.
                    shell.ensure_gif_tile_timer(cx);
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// The active color scheme, for callers that paint chrome
    /// outside the shell (title bar, tray icon).
    #[must_use]
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Set the color scheme from outside the shell: the
    /// host's appearance choice, and the light shell shot.
    /// The composer follows; settings state is left alone,
    /// because this is a paint choice, not a settings edit.
    pub fn set_scheme(&mut self, scheme: Scheme, cx: &mut Context<Self>) {
        self.scheme = scheme;
        self.composer.update(cx, |composer, cx| composer.set_scheme(scheme, cx));
        cx.notify();
    }

    /// Open one message's menu from outside the shell:
    /// the parity shot of the native menu standing over
    /// the conversation, strip and rows together.
    pub fn open_message_menu(&mut self, id: MessageId, cx: &mut Context<Self>) {
        self.open_menu(MenuKind::Message(id), cx);
    }

    /// Arm one message's reply bar from outside the
    /// shell: the parity shot of the bar standing over
    /// the composer.
    pub fn arm_reply(&mut self, id: MessageId, cx: &mut Context<Self>) {
        self.start_reply(id, cx);
    }

    /// Open one chat from outside the shell, with one
    /// poll's View votes expansion standing when named:
    /// the parity shot of the poll and event cards in
    /// their conversation.
    pub fn show_conversation(
        &mut self,
        chat_id: ChatId,
        expand_poll: Option<MessageId>,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = expand_poll {
            self.poll_votes_open.insert(id);
        }
        self.activate_chat(chat_id, cx);
    }

    /// Open one chat's row menu from outside the shell:
    /// the parity shot of the menu a right-click opens,
    /// anchored over the list like the egui QA hook.
    pub fn open_row_menu_for_shot(&mut self, id: ChatId, cx: &mut Context<Self>) {
        self.open_row_menu(id, 84.0, 236.0, cx);
    }

    /// Stand Select chats with two chats picked from
    /// outside the shell: the parity shot of the
    /// selection bar and check discs.
    pub fn start_selection_for_shot(&mut self, ids: &[ChatId], cx: &mut Context<Self>) {
        let mut selection = ChatSelection::new();
        for id in ids {
            selection.toggle(*id);
        }
        self.chat_selection = Some(selection);
        cx.notify();
    }

    /// Which backend stands behind this shell.
    #[must_use]
    pub fn mode(&self) -> ShellMode {
        self.mode
    }

    fn theme(&self) -> Theme {
        let mut theme = Theme::for_scheme(self.scheme);
        // The whatNext custom theme overlays the native
        // tokens while it stands enabled, the egui
        // `CustomTheme::apply` rule narrowed to what this
        // shell paints from tokens: the accent (the
        // gradient midpoint while the gradient stands,
        // like core), the badge derived from it, and the
        // corner radius ladder scaled. Disabled is the
        // native table byte for byte.
        let state = &self.settings_state;
        if state.custom_theme_enabled {
            let accent = if state.gradient_enabled {
                crate::theme::Color::opaque(state.gradient_from)
                    .mix(crate::theme::Color::opaque(state.gradient_to), 0.5)
            } else {
                state.accent.color(theme)
            };
            if accent != theme.colors.accent {
                theme.colors.accent = accent;
                theme.colors.badge_bg = accent;
                theme.colors.chip_active = theme.colors.bg_chat.mix(accent, 0.24);
            }
            let scale = state.radius_slider.value;
            if (scale - 1.0).abs() > f32::EPSILON {
                let radius = &mut theme.radius;
                radius.panel *= scale;
                radius.dialog *= scale;
                radius.sheet *= scale;
                radius.button *= scale;
                radius.button_medium *= scale;
                radius.small *= scale;
                radius.micro *= scale;
                radius.bubble *= scale;
            }
        }
        theme
    }

    /// The snapshot every surface reads.
    fn model(&self) -> &DemoModel {
        &self.view
    }

    /// Rebuild the render snapshot from the port and stamp
    /// the shell-local state onto it: filter, search query
    /// and the open chat as selection. Drafts, stars and
    /// reactions are port data and ride the snapshot itself.
    fn refresh_view(&mut self) {
        let mut view = self.backend.snapshot();
        view.set_filter(self.filter);
        view.set_search_query(&self.search_query);
        // Selection only: the read transition runs through
        // the port when a chat opens or a message lands in
        // the open chat, never as a snapshot side effect.
        view.set_selected_chat(self.open_chat);
        // The selection narrows to the visible list on
        // every snapshot rebuild, below, once the new
        // view stands.
        if self.own_photo.as_ref().map(|(bytes, _)| bytes) != view.settings.own_photo.as_ref() {
            self.own_photo = photo_source(view.settings.own_photo.as_ref());
        }
        self.view = view;
        self.prune_selection();
        self.prune_stale_row_menu();
    }

    /// A row menu or label checklist whose chat left the
    /// visible list under it (a delete, a filter move, a
    /// remote archive) closes instead of painting stale
    /// rows or picking into a chat that is gone, the egui
    /// list-body rule. Runs on every snapshot rebuild, so
    /// the drain that carries the roster change closes it
    /// in the same frame.
    fn prune_stale_row_menu(&mut self) {
        let visible: Vec<ChatId> =
            self.model().visible_chats().iter().map(|chat| chat.id).collect();
        if stale_row_menu(self.menu, &visible) {
            self.close_menu();
        }
    }

    /// An own-profile save settled on the backend's
    /// answer. Success needs no notice: the read-back
    /// already repainted the standing values. A failure
    /// speaks the backend's words; the editor surface
    /// keeps its draft for a retry.
    fn settle_own_profile_save(&mut self, success: bool, message: Option<String>) {
        let was_business_name = self.business_name_save_pending;
        if was_business_name {
            self.business_name_save_pending = false;
            if self.pending_business_save == Some(BusinessSaveKind::Profile) {
                self.settle_business_save(success, message.clone());
            } else if !success {
                self.business_state.save_failed = message.clone();
            }
        }
        if self.profile_editor.saving {
            self.profile_editor.saving = false;
            if success {
                self.profile_editor.failed = None;
                self.profile_editor.editing = None;
                if matches!(self.text_target, TextTarget::Profile(_)) {
                    self.text_target = TextTarget::None;
                }
                let settings = self.backend.settings();
                self.profile_editor.seed(&settings.profile_name, &settings.about);
                self.profile_editor.seed_about(&settings.about_emoji, settings.about_expiry_secs);
            } else {
                // The draft stays whole for a retry; only
                // the refusal is new.
                self.profile_editor.failed =
                    Some(message.unwrap_or_else(|| "Saving your profile failed.".to_owned()));
            }
        } else if !success && !was_business_name {
            self.pending_notices
                .push(message.unwrap_or_else(|| "Saving your profile failed.".to_owned()));
        }
    }

    /// Toggle a message's star through the port; the drain
    /// rebuilds the snapshot from the confirmed or
    /// optimistic value the backend holds.
    fn toggle_starred(&mut self, id: MessageId) {
        let current =
            self.view.chats().iter().any(|chat| {
                self.view.messages_for(chat.id).iter().any(|m| m.id == id && m.starred)
            });
        let _ = self.backend.set_message_starred(id, !current);
        self.drain_backend_events();
    }

    /// Apply one reaction pick through the port: picking
    /// my standing emoji clears it, picking another moves
    /// it, the egui `apply_reaction` toggle. A refusal
    /// speaks instead of painting a reaction that never
    /// left.
    fn apply_reaction_pick(&mut self, id: MessageId, emoji: &str, cx: &mut Context<Self>) {
        // A tombstone takes no reaction, whatever door
        // the pick came through.
        let message = self
            .view
            .chats()
            .iter()
            .flat_map(|chat| self.view.messages_for(chat.id))
            .find(|message| message.id == id)
            .cloned();
        let Some(message) = message else { return };
        if !msgmenu::reaction_strip_allowed(&message) {
            return;
        }
        let current = message.my_reaction.clone();
        let next = if current.as_deref() == Some(emoji) { None } else { Some(emoji) };
        // One route out of the shell: the adapter
        // delegates a newsletter post to the channel
        // settlement verb keyed by (channel JID, server
        // ID), the same verb the channels surface pills
        // call, so no second mechanism stands here.
        let result = self.backend.set_message_reaction(id, next);
        match result {
            Ok(()) => {
                self.drain_backend_events();
                self.refresh_rows(RowsRefresh::Remeasure);
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
        cx.notify();
    }

    /// Whether the relink respawn may fire: a logout is
    /// waiting on it, the old run has ended, and the host
    /// gave the shell a factory. One logout respawns
    /// once, because firing clears the wait; a respawn
    /// whose connect fails parks on the failed phase
    /// instead of looping, the egui failed-start rule.
    fn maybe_respawn(&mut self) -> bool {
        if !should_respawn(
            self.awaiting_respawn,
            self.backend.session_ended(),
            self.respawn.is_some(),
        ) {
            return false;
        }
        self.awaiting_respawn = false;
        // The old spawn drops before the factory runs:
        // its archive handle and settings document must
        // be released before the host prepares the slot
        // fresh (archive removed, lock cleared) and the
        // new spawn reads them back. The demo backend
        // stands in for the swap only and never paints.
        let old = std::mem::replace(&mut self.backend, Box::new(DemoBackend::demo()));
        drop(old);
        let Some(factory) = &mut self.respawn else {
            return false;
        };
        self.backend = factory();
        self.reset_account_state();
        // Pairing starts on its own, the way a first run
        // does: the connect screen is the plain login
        // page again, not a panel waiting on a tap.
        self.platform.connect.restart_pairing();
        match self.backend.connect() {
            Ok(()) => {
                self.connection = ConnectionState::Offline;
            }
            Err(error) => {
                eprintln!("whatNext-gpui: relink connect failed: {error}");
                self.connection = ConnectionState::Lost(error.to_string());
                self.platform.connect.phase = platform::ConnectPhase::Failed(error.to_string());
            }
        }
        self.refresh_view();
        self.refresh_rows(RowsRefresh::Reset);
        true
    }

    /// The ended account's shell mirrors, reset whole
    /// for the fresh session: chats, contacts, settings
    /// drafts, statuses, channels, communities, calls,
    /// business, staged files, pickers, overlays, gates
    /// and every in-flight flag whose settlement belonged
    /// to the dead run, the egui end-of-session teardown
    /// in this shell's vocabulary. Device and app state
    /// stands: window, tray, locale, update standing and
    /// queued notices are not the account's. The fresh
    /// backend's own mirror starts empty by construction,
    /// so nothing of the old account can paint, notify
    /// or submit under the next link.
    fn reset_account_state(&mut self) {
        // A viewer standing fullscreen when the session
        // ended closes with the account mirrors below,
        // and this path holds no window to leave
        // fullscreen through: latch the exit for the
        // next render pass or poll tick, or the fresh
        // connect screen strands fullscreen with no
        // toggle in sight. The conversation player
        // drops with its viewer, worker and all.
        if respawn_fullscreen_exit_due(
            self.window_fullscreen,
            self.gallery_state.viewer.is_some(),
            self.status_state.viewer.is_some(),
        ) {
            self.fullscreen_exit.latch();
        }
        self.drop_conv_video();
        self.conv_video_timer = None;
        self.drop_gif_tile();
        self.gif_tile_timer = None;
        self.gif_tile_fetch_attempted.clear();
        // Account overlays close with the account: the
        // bug center and the update dialog never stand
        // over the fresh connect screen. The update
        // offer itself is device state and stands.
        self.bug_open = false;
        self.bug_query.clear();
        self.bug_expanded = None;
        self.update_dialog_open = false;
        self.own_photo = None;
        self.filter = ChatFilter::All;
        self.search_query.clear();
        self.search_text.clear();
        self.deep_link_queue.clear();
        self.deep_link_gate_raised = false;
        self.destination = Destination::Connect;
        self.return_destination = None;
        self.mobile_page = MobilePage::Panel;
        self.platform.drawer_open = false;
        self.open_chat = None;
        self.chat_list_state = ChatListState::new();
        self.rows = Rc::new(Vec::new());
        self.list_state = conversation::new_list_state(0);
        self.pending_focus = PendingFocus::Shell;
        self.text_target = TextTarget::None;
        self.composer_reset_pending = true;
        // Settings seed from the fresh snapshot: local
        // preferences the host kept, no account values.
        let fresh = self.backend.snapshot();
        self.scheme = scheme_of(fresh.settings.theme);
        self.settings_state = settings_seed(&fresh);
        self.settings_search.clear();
        self.profile_editor = settings_deep::ProfileEditorState::default();
        self.gradient_editor = None;
        self.storage_report = None;
        self.storage_clear_chat = None;
        self.business_name_save_pending = false;
        self.status_state = StatusState::new();
        self.status_staged = None;
        self.status_timer = None;
        self.drop_status_video();
        self.status_video_timer = None;
        self.channels_state = ChannelsState::default();
        self.typing_sent_for = None;
        self.communities_state = CommunitiesState::default();
        self.new_chat_state = NewChatState::new();
        self.search_state = SearchState::new();
        if let Some(mut active) = self.calls_state.active.take() {
            self.retire_ended_call(&mut active);
        }
        // Sessions clear with the account whether or not a
        // call stood: nothing of the old account's video
        // outlives the reset.
        self.call_decoders.clear();
        self.calls_state = CallsState::new();
        self.calls_cleared_peers.clear();
        self.pending_outgoing_call = None;
        self.pending_dial_call = None;
        self.business_state = BusinessState::default();
        self.business_browse_chat = None;
        self.business_dock_hours_expanded = false;
        self.business_payments = business::PaymentsAvailability::Unavailable(
            "Payments are not available in this build".to_owned(),
        );
        self.pending_business_save = None;
        self.business_delete = None;
        self.gallery_state = GalleryState::global();
        self.picker_state = PickerState::default();
        self.attach_state = media::AttachState::default();
        self.media_overlay = None;
        self.media_focused = None;
        self.location_state = media::LocationState::default();
        self.place_results.clear();
        // A place search still in flight for the ended
        // account answers under its old sequence and is
        // dropped as stale.
        self.place_search_seq += 1;
        self.contact_state = media::ContactState::default();
        self.poll_draft = media::PollDraft::default();
        self.event_draft = media::EventDraft::default();
        self.staged.clear();
        self.staged_caption.clear();
        self.next_staged_id = 1;
        self.sticker_packs.clear();
        self.sticker_files.clear();
        self.sticker_recents.clear();
        self.gif_items.clear();
        self.gif_files.clear();
        self.gif_recents.clear();
        self.camera_capture = None;
        self.camera_timer = None;
        self.forward_state = media::ForwardState::default();
        self.connection = ConnectionState::Offline;
        self.banner_dismissed = false;
        self.phone_form = connect::PhoneForm::default();
        self.ceremony = connect::PasskeyCeremony::default();
        self.account_open = false;
        self.focus_registry = FocusRegistry::new();
        self.focus_stop = Some("nav-chats".to_owned());
        self.focus_return = None;
        self.drawer_subpage = InfoSubpage::Root;
        self.group_subject_draft.clear();
        self.group_description_draft.clear();
        self.group_draft_chat = None;
        self.group_member_search.clear();
        self.group_member_search_open = false;
        self.group_members_expanded = false;
        self.group_share_history = false;
        self.group_label_draft.clear();
        self.group_label_draft_chat = None;
        self.group_label_open = false;
        self.group_label_pending = false;
        self.group_remove_member = None;
        // The lock went with the logout; no gate stands
        // over the fresh link.
        self.gate = None;
        self.pending_locked_chat = None;
        self.folder_unlocked = false;
        self.setup_entry = GateState::new(GatePurpose::App);
        self.setup_first = None;
        self.setup_purpose = SetupPurpose::Enable;
        self.menu = None;
        self.menu_state = MenuState::new();
        self.context_menu_state = ContextMenuState::new();
        self.menu_origin = (0.0, 0.0);
        self.menu_snapshot = None;
        self.mute_flyout = None;
        self.flyout_state = MenuState::new();
        self.flyout_focused = false;
        self.kebab_rows = Vec::new();
        self.checklist_scroll = ScrollHandle::new();
        self.chat_selection = None;
        self.pending_busy = PendingBusy::new();
        self.menu_anchor_point = None;
        self.strip_highlight = None;
        self.dialog = None;
        self.dialog_state = DialogState::new(2);
        self.pending_open_chat = None;
        self.toasts = ToastState::new();
        self.toast_undo = None;
        self.toast_timer = None;
        self.emoji_open = false;
        self.channels_emoji_open = false;
        self.channel_create_picture = None;
        self.pending_channel_create_picture = None;
        self.community_create_picture = None;
        self.group_create_picture = None;
        self.pending_group_create_picture = None;
        self.pending_emoji = None;
        self.recording = None;
        self.recorder = None;
        self.recording_press_at = None;
        self.recording_timer = None;
        self.editing = None;
        self.reply_targets.clear();
        self.reaction_picker = None;
        self.picker_highlight = None;
        self.msg_choice = None;
        self.choice_highlight = None;
        self.voice_speeds.clear();
        self.voice_player = None;
        self.voice_wanted = None;
        self.voice_fetching.clear();
        self.voice_pending_seek = None;
        self.voice_bytes.clear();
        self.voice_timer = None;
        self.pending_voice_start = None;
    }

    /// Route queued backend events into shell state and
    /// rebuild the snapshot when anything moved. Called once
    /// per frame, on the live poll cadence, and after shell
    /// mutations so the next read is never stale. Returns
    /// whether events arrived.
    fn drain_backend_events(&mut self) -> bool {
        // A remote frame whose units stopped expires on
        // this cadence even when no event arrives: the
        // camera-off inside a group call sends no aggregate
        // word, so the stale bound is the only signal.
        let expired = self.expire_call_frames();
        let events = self.backend.drain_events();
        if events.is_empty() {
            if expired {
                return true;
            }
            // The old run may have ended since the drain
            // that carried its LoggedOut: the relink
            // respawn stands on this cadence too.
            if self.maybe_respawn() {
                return true;
            }
            // The pairing QR rides no port event: a payload
            // arriving, rotating or expiring moves nothing
            // else, so the sync stands on this cadence too
            // and its change is the repaint signal.
            return self.sync_qr_payload();
        }
        let mut refresh_rows = false;
        let mut mark_open_read = false;
        let mut roster_moved = false;
        // Live incoming messages queue for the OS popup
        // planner once the snapshot refreshes below, so the
        // chat title, mute and archive flags it reads are
        // the standing ones. History never queues.
        // Remote access units batch until the next event
        // that is not one: the batch decodes chain-whole
        // and only each sender's newest frame mints, and
        // flushing before any other event keeps a camera
        // off or call end behind the units from being
        // overtaken by the frame it clears.
        let mut call_units: Vec<(Option<String>, Vec<u8>, bool)> = Vec::new();
        let mut incoming: Vec<(crate::model::Message, bool)> = Vec::new();
        // Genuinely new live status posts queue the same
        // way; history, redeliveries, media landings and
        // seen receipts never reach this list, the live
        // adapter separates them before the port.
        let mut new_statuses: Vec<StatusUpdate> = Vec::new();
        for event in events {
            if !matches!(event, BackendEvent::CallRemoteAu { .. }) && !call_units.is_empty() {
                self.flush_call_units(std::mem::take(&mut call_units));
            }
            match event {
                BackendEvent::Connected => {
                    self.connection = ConnectionState::Online;
                    self.banner_dismissed = false;
                    self.platform.connect.linked();
                    if let Err(error) = self.backend.request_lists() {
                        eprintln!("whatNext-gpui: list fetch failed: {error}");
                    }
                    // The kebab's business rows key off the
                    // own profile; ask at link time (the
                    // port latches) so the answer stands
                    // before the first kebab open, the egui
                    // header ask.
                    let _ = self.backend.request_own_business_profile(false);
                    if self.mode == ShellMode::Live && self.destination == Destination::Connect {
                        self.destination = Destination::Chats;
                    }
                    roster_moved = true;
                }
                BackendEvent::Disconnected => {
                    self.connection = ConnectionState::Offline;
                    self.banner_dismissed = false;
                    // The adapter forgot its typing marker
                    // with the link; forget the shell's too,
                    // or the first keystroke after a
                    // reconnect dedupes against a composing
                    // state the new link never received.
                    self.typing_sent_for = None;
                }
                BackendEvent::LoggedOut => {
                    // The session ended for good, by the
                    // confirmed log out or from the phone:
                    // forwarded links for the old account
                    // die unread, queued popups and a held
                    // link die with it, and the connect
                    // gate stands again. The fresh session
                    // for relinking respawns once the old
                    // run has actually ended, so whatever
                    // the backend reports behind this event
                    // still lands first, the egui order.
                    self.connection = ConnectionState::Offline;
                    self.banner_dismissed = false;
                    self.typing_sent_for = None;
                    self.account_open = false;
                    if self.mode == ShellMode::Live {
                        desktop::discard_link_inbox(&desktop::gpui_slot_dir());
                        self.deep_link_queue.clear();
                        self.platform.on_logout();
                        self.destination = Destination::Connect;
                        self.pending_notices.push("The device was logged out.".to_owned());
                        self.awaiting_respawn = self.respawn.is_some();
                    }
                }
                BackendEvent::SettingsChanged(settings) => {
                    self.scheme = scheme_of(settings.theme);
                    // A fresh own-profile read-back reseeds
                    // the editor draft only while no edit or
                    // save stands on it: typed text is the
                    // user's until they save or cancel.
                    if self.settings_state.page == SettingsPage::Profile
                        && self.profile_editor.editing.is_none()
                        && self.profile_editor.about_dialog.is_none()
                        && !self.profile_editor.saving
                    {
                        self.profile_editor.seed(&settings.profile_name, &settings.about);
                        self.profile_editor
                            .seed_about(&settings.about_emoji, settings.about_expiry_secs);
                    }
                }
                BackendEvent::OwnProfileSaveSettled { success, message } => {
                    self.settle_own_profile_save(success, message);
                }
                BackendEvent::PrivacyChanged => {
                    self.fold_privacy_records();
                }
                BackendEvent::BroadcastChanged => {}
                BackendEvent::MessageReceived { message, live, mentions_me } => {
                    if Some(message.chat_id) == self.open_chat {
                        refresh_rows = true;
                        mark_open_read = true;
                    }
                    if live {
                        incoming.push((message, mentions_me));
                    }
                }
                BackendEvent::MessageSent { chat_id, .. } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                }
                BackendEvent::MessageDeleted { chat_id, message_id } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                    // A deleted reply target leaves no bar
                    // standing over a message that is gone;
                    // overlays naming it close with it.
                    if self.reply_targets.get(&chat_id) == Some(&message_id) {
                        self.reply_targets.remove(&chat_id);
                    }
                    if self.reaction_picker == Some(message_id) {
                        self.reaction_picker = None;
                    }
                    if matches!(self.msg_choice, Some(MsgChoice::DeleteForms { message_id: id, .. } | MsgChoice::PinDuration { message_id: id, .. }) if id == message_id)
                    {
                        self.msg_choice = None;
                    }
                }
                BackendEvent::MessagePinChanged { chat_id, .. } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                }
                BackendEvent::MessageRevoked { chat_id, message_id } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                    // The tombstone closes what named the
                    // live message, the deleted rule: no
                    // picker, choice or reply bar stands
                    // over content that is gone.
                    if self.reply_targets.get(&chat_id) == Some(&message_id) {
                        self.reply_targets.remove(&chat_id);
                    }
                    if self.reaction_picker == Some(message_id) {
                        self.reaction_picker = None;
                        self.picker_highlight = None;
                    }
                    if matches!(self.msg_choice, Some(MsgChoice::DeleteForms { message_id: id, .. } | MsgChoice::PinDuration { message_id: id, .. }) if id == message_id)
                    {
                        self.msg_choice = None;
                        self.choice_highlight = None;
                    }
                    if self.menu == Some(MenuKind::Message(message_id)) {
                        self.close_menu();
                    }
                }
                BackendEvent::ChatUpserted(_) => {
                    roster_moved = true;
                }
                BackendEvent::ChatCleared(chat_id) => {
                    // Only this shell's own pending clear
                    // retiring last clears the busy notice;
                    // another device's clear leaves it.
                    if self.pending_busy.settle_clear(chat_id) {
                        self.toasts.clear_busy();
                    }
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                }
                BackendEvent::ChatDeleted(chat_id) => {
                    if self.pending_busy.settle_delete(chat_id) {
                        self.toasts.clear_busy();
                    }
                    roster_moved = true;
                    if Some(chat_id) == self.open_chat {
                        self.open_chat = None;
                        self.platform.drawer_open = false;
                        self.mobile_page = MobilePage::Panel;
                        refresh_rows = true;
                    }
                }
                BackendEvent::ActionFailed(message) => {
                    // A refused call start answers this
                    // way; its adoption flags retire with
                    // the notice so no later call adopts
                    // under this start's kind.
                    self.pending_outgoing_call = None;
                    // A failed optimistic business write
                    // (quick reply, label) releases the
                    // editor guard and speaks in place.
                    if self.pending_business_save.is_some() {
                        self.pending_business_save = None;
                        self.business_state.saving = false;
                        self.business_state.save_failed = Some(message.clone());
                    }
                    self.pending_notices.push(message);
                }
                BackendEvent::ChatClearFailed { chat_id, message } => {
                    if self.pending_busy.settle_clear(chat_id) {
                        self.toasts.clear_busy();
                    }
                    self.pending_notices.push(message);
                }
                BackendEvent::ChatDeleteFailed { chat_id, message } => {
                    if self.pending_busy.settle_delete(chat_id) {
                        self.toasts.clear_busy();
                    }
                    self.pending_notices.push(message);
                }
                BackendEvent::BusinessChanged => {
                    // The own-business answer landing under
                    // an open kebab gains its Labels and
                    // Business tools rows live, the egui
                    // per-frame recompute.
                    if self.menu == Some(MenuKind::ListKebab) {
                        self.refresh_kebab_rows();
                    }
                }
                BackendEvent::BusinessSaveSettled { success, message } => {
                    self.settle_business_save(success, message);
                }
                BackendEvent::CommunityActionSettled { community_id, action, success, message } => {
                    self.settle_community_action(community_id, action, success, message);
                }
                BackendEvent::ChannelActionSettled { channel_id, action, success, message } => {
                    self.settle_channel_action(channel_id, action, success, message);
                }
                BackendEvent::GroupActionSettled { chat_id, action, success, message } => {
                    self.settle_group_action(chat_id, action, success, message);
                }
                BackendEvent::ChatReported { chat_id } => {
                    // The egui notice names the chat the
                    // report stood on.
                    let name = self
                        .model()
                        .chat(chat_id)
                        .map_or_else(String::new, |chat| chat.name.clone());
                    self.pending_notices
                        .push(format!("Reported. Thanks for letting us know about {name}"));
                }
                BackendEvent::InvitePreviewReady(preview) => {
                    self.communities_state.note_join_preview(communities::InvitePreview {
                        link: preview.link,
                        title: preview.title,
                        member_count: u64::from(preview.member_count),
                        description: preview.description,
                        creator_label: preview.creator_label,
                        photo: None,
                        community: preview.community,
                    });
                }
                BackendEvent::ContactResolved(chat_id) => {
                    // The dial sheet's lookup and the
                    // new-chat lookup share the wire
                    // answer; the sheet's in-flight input
                    // is the claim, and a resolution it
                    // owns starts the voice call instead
                    // of only opening the chat.
                    if self.calls_state.dial.checking.is_some() {
                        self.calls_state.note_dial_resolved();
                        self.pending_dial_call = Some(chat_id);
                    } else {
                        self.new_chat_state.settle_lookup_resolved();
                        self.pending_open_chat = Some(chat_id);
                    }
                    roster_moved = true;
                }
                BackendEvent::ContactNotFound(ContactLookup::Phone(digits)) => {
                    if self.calls_state.dial.checking.as_deref() == Some(digits.as_str()) {
                        self.calls_state.note_dial_not_found(&digits);
                    } else {
                        self.new_chat_state.settle_phone_not_found(&digits);
                    }
                }
                BackendEvent::ContactNotFound(ContactLookup::Username(handle)) => {
                    self.new_chat_state.settle_username_not_found(&handle);
                }
                BackendEvent::ContactLookupKeyRequired(handle) => {
                    self.new_chat_state.settle_username_key_required(&handle);
                }
                BackendEvent::ContactLookupFailed(message) => {
                    if self.calls_state.dial.checking.is_some() {
                        self.calls_state.note_dial_failed(message);
                    } else {
                        self.new_chat_state.settle_lookup_failed(message);
                    }
                }
                BackendEvent::IncomingCall { call_id, chat_id, video, group } => {
                    let title = self
                        .model()
                        .chat(chat_id)
                        .map(|chat| chat.name.clone())
                        .filter(|name| !name.trim().is_empty() && !name.contains('@'))
                        .unwrap_or_else(|| calls::s("call.unknown_caller", self.locale).to_owned());
                    let adopted = self.calls_state.note_incoming(calls::PendingIncoming {
                        call_id: call_id.clone(),
                        peer_id: chat_id.0.to_string(),
                        title: title.clone(),
                        kind: calls::CallKind::from_video(video),
                        group,
                        started_at: self.snapshot_now_unix(),
                    }) && self.calls_state.active.as_ref().is_some_and(|call| {
                        call.call_id == call_id && call.phase == calls::CallPhase::Incoming
                    });
                    // A ringing overlay in a background
                    // window rings to an empty room: the OS
                    // popup is the ring the user hears, gated
                    // by the Calls switch, mute, block and
                    // focus, the egui rule. Preview off (or a
                    // locked chat) names nobody.
                    if adopted {
                        let settings = self.notify_settings();
                        let chat = self.model().chat(chat_id);
                        let muted = chat.is_some_and(|chat| chat.muted);
                        let blocked = chat.is_some_and(|chat| chat.blocked);
                        if platform::should_notify_call(
                            settings,
                            muted,
                            blocked,
                            self.window_active,
                        ) {
                            let locked = chat.is_some_and(|chat| chat.locked);
                            let (summary, body) = if locked || !settings.preview {
                                (
                                    "whatNext".to_owned(),
                                    calls::s("call.incoming", self.locale).to_owned(),
                                )
                            } else {
                                (
                                    title,
                                    calls::s(
                                        if video {
                                            "call.incoming_video"
                                        } else {
                                            "call.incoming_voice"
                                        },
                                        self.locale,
                                    )
                                    .to_owned(),
                                )
                            };
                            platform::fire_os_notification_for_chat(
                                summary,
                                body,
                                settings.sound,
                                // A locked chat's popup stays
                                // generic, click included.
                                (!locked).then(|| u64::from(chat_id.0)),
                                self.label("shell.tray_open", "Open whatNext").to_owned(),
                            );
                        }
                    }
                }
                BackendEvent::CallPhaseChanged { call_id, chat_id, phase, seconds, reason } => {
                    self.on_call_phase(call_id, chat_id, phase, seconds, reason);
                }
                BackendEvent::CallEndedElsewhere { call_id, answered, .. } => {
                    // Only the ringing call on stage ends
                    // this way; a call past ringing records
                    // through its own end event.
                    let ringing = self.calls_state.active.as_ref().is_some_and(|call| {
                        call.call_id == call_id
                            && call.phase == calls::CallPhase::Incoming
                            && !call.shape.outgoing
                    });
                    if ringing {
                        if let Some(call) = self.calls_state.active.as_mut() {
                            call.reason = Some(
                                calls::s(
                                    if answered {
                                        "call.answered_elsewhere"
                                    } else {
                                        "call.declined_elsewhere"
                                    },
                                    self.locale,
                                )
                                .to_owned(),
                            );
                        }
                        if let Some(mut ended) = self.calls_state.note_ended_elsewhere() {
                            self.retire_ended_call(&mut ended);
                            if let Some(reason) = ended.reason {
                                self.pending_notices.push(reason);
                            }
                        }
                    } else if self
                        .calls_state
                        .pending_incoming
                        .as_ref()
                        .is_some_and(|pending| pending.call_id == call_id)
                    {
                        self.calls_state.pending_incoming = None;
                    }
                }
                BackendEvent::CallMissed { chat_id } => {
                    // It never rang here; name it, the
                    // egui missed-call notice.
                    let title = chat_id
                        .and_then(|id| self.model().chat(id))
                        .map(|chat| chat.name.as_str())
                        .filter(|name| !name.trim().is_empty() && !name.contains('@'));
                    self.pending_notices.push(match title {
                        Some(title) => format!("Missed call from {title}"),
                        None => "Missed call".to_owned(),
                    });
                }
                BackendEvent::CallHistoryChanged => {}
                BackendEvent::CallParticipants(participants) => {
                    // Rows resolve before the stage borrow:
                    // names and photos read the model.
                    let locale = self.locale;
                    let roster: Vec<calls::Participant> = participants
                        .iter()
                        .map(|participant| {
                            let mut row = calls::Participant::new(
                                participant.address.clone(),
                                participant
                                    .name
                                    .clone()
                                    .unwrap_or_else(|| calls::s("call.unknown", locale).to_owned()),
                            );
                            row.is_self = participant.is_self;
                            row.hand_raised = participant.hand_raised;
                            row.sharing = participant.sharing;
                            row.state = participant.state.clone();
                            row.avatar = participant
                                .chat_id
                                .and_then(|id| self.model().chat(id))
                                .and_then(chat_photo_source);
                            row
                        })
                        .collect();
                    if let Some(call) = self.calls_state.active.as_mut() {
                        // A roster carrying the self
                        // participant with the hand state
                        // the oldest send set confirms that
                        // send, in send order; a snapshot
                        // that disagrees settles nothing.
                        let hand_confirmed = call
                            .oldest_control_target(calls::ControlKind::Hand)
                            .is_some_and(|target| {
                                participants
                                    .iter()
                                    .find(|participant| participant.is_self)
                                    .is_some_and(|me| me.hand_raised == target)
                            });
                        if hand_confirmed {
                            call.settle_control(calls::ControlKind::Hand);
                        }
                        let orphaned = call.apply_roster(roster);
                        retire_call_frames(orphaned, &mut self.call_video_retired);
                        // Sessions prune with the roster: a
                        // departed sender's decoder drops, the
                        // unnamed stage sender and the 1:1
                        // peer stand.
                        if let Some(call) = self.calls_state.active.as_ref() {
                            let listed: Vec<Option<String>> = call
                                .participants
                                .iter()
                                .map(|p| Some(p.id.clone()))
                                .chain(call.stage_sender.clone().map(Some))
                                .collect();
                            self.call_decoders
                                .retain(|sender| sender.is_none() || listed.contains(sender));
                        }
                    }
                }
                BackendEvent::CallReaction { address, emoji } => {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        if self.backend.own_addresses().iter().any(|own| own == &address) {
                            // My own reaction echoed back
                            // confirms the oldest send.
                            call.my_reaction = emoji;
                            call.settle_control(calls::ControlKind::Reaction);
                        } else if let Some(participant) =
                            call.participants.iter_mut().find(|p| p.id == address)
                        {
                            participant.reaction = emoji;
                        }
                    }
                }
                BackendEvent::CallWaitingRoom { is_admin, approval_required, users } => {
                    let locale = self.locale;
                    let users: Vec<calls::WaitingUser> = users
                        .into_iter()
                        .map(|user| calls::WaitingUser {
                            id: user.address,
                            name: user
                                .name
                                .or(user.phone)
                                .unwrap_or_else(|| calls::s("call.unknown", locale).to_owned()),
                        })
                        .collect();
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.apply_waiting(calls::WaitingRoom {
                            is_admin,
                            approval_required,
                            users,
                        });
                    }
                }
                BackendEvent::CallAudioState { muted, speaker } => {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        // Each carried field is
                        // authoritative and settles the
                        // oldest unsettled send of its kind.
                        if let Some(muted) = muted {
                            call.muted = muted;
                            call.settle_control(calls::ControlKind::Mute);
                        }
                        if let Some(speaker) = speaker {
                            call.speaker = speaker;
                            call.settle_control(calls::ControlKind::Speaker);
                        }
                    }
                }
                BackendEvent::CallVideoState { local_on, remote_on, local_note } => {
                    let mut cleared = Vec::new();
                    if let Some(call) = self.calls_state.active.as_mut() {
                        if call.oldest_control_target(calls::ControlKind::Camera) == Some(local_on)
                        {
                            call.settle_control(calls::ControlKind::Camera);
                        }
                        call.camera_on = local_on;
                        call.video_note = local_note;
                        if local_on || remote_on {
                            call.kind = calls::CallKind::Video;
                        }
                        if remote_on {
                            call.remote_video_on = true;
                        } else {
                            // The peer's camera went off: the
                            // last frame must not stand as a
                            // frozen face. The avatar tile
                            // returns and the decoder session
                            // ends with the stream.
                            cleared = call.clear_remote_frames();
                        }
                        if !local_on {
                            if let Some(preview) = call.preview.take() {
                                cleared.push(preview);
                            }
                        }
                    }
                    if !remote_on {
                        self.call_decoders.clear();
                    }
                    retire_call_frames(cleared, &mut self.call_video_retired);
                }
                BackendEvent::CallPreviewFrame { rgba, width, height } => {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.preview = preview_source(&rgba, width, height);
                    }
                }
                BackendEvent::CallRemoteAu { sender, data, keyframe, orientation: _ } => {
                    // Orientation is not applied when
                    // painting: desktop peers send
                    // orientation 0, and rotating a decoded
                    // frame needs a texture pass this stage
                    // does not have yet, the egui stage's
                    // standing limit (recorded in PARITY.md).
                    call_units.push((sender, data, keyframe));
                }
                BackendEvent::CallLinkCreated { url, video } => {
                    // The approval choice its dialog
                    // carried rides with the created link
                    // to the join, never armed at creation.
                    let approval = self.calls_state.link_create_approval;
                    self.calls_state.note_link_created(calls::CreatedLink {
                        url,
                        kind: calls::CallKind::from_video(video),
                        approval,
                    });
                }
                BackendEvent::CallLinkPreview(preview) => {
                    self.calls_state.note_link_preview(calls::LinkPreview {
                        url: preview.url,
                        creator: calls::link_creator_name(
                            preview.creator_name.as_deref(),
                            self.locale,
                        ),
                        kind: calls::CallKind::from_video(preview.video),
                        waiting_room: preview.waiting_room,
                    });
                    self.redispatch_queued_link_preview();
                }
                BackendEvent::CallLinkFailed(message) => {
                    self.on_call_link_failed(message);
                }
                BackendEvent::CallControlFailed { control, message } => {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.fail_control(match control {
                            CallControlKind::Mute => calls::ControlKind::Mute,
                            CallControlKind::Speaker => calls::ControlKind::Speaker,
                            CallControlKind::Camera => calls::ControlKind::Camera,
                            CallControlKind::Hand => calls::ControlKind::Hand,
                            CallControlKind::Reaction => calls::ControlKind::Reaction,
                            CallControlKind::Approval => calls::ControlKind::Approval,
                            CallControlKind::WaitingAdmit => calls::ControlKind::WaitingAdmit,
                            CallControlKind::Invite => calls::ControlKind::Invite,
                        });
                    }
                    self.pending_notices.push(message);
                }
                BackendEvent::MediaSaved { path, .. } => {
                    self.pending_notices.push(format!("Saved to {path}"));
                }
                BackendEvent::MessageStarChanged { chat_id, .. }
                | BackendEvent::MessageReactionChanged { chat_id, .. } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                }
                // A status post this shell made landed:
                // the composer closes and the staged file
                // goes with it, the egui settlement.
                BackendEvent::StatusPosted(_) => {
                    self.status_state.note_posted();
                    self.status_staged = None;
                }
                // The post was refused: the stage
                // re-enables with the failure inside, draft
                // and staged file intact for a retry.
                BackendEvent::StatusPostFailed(message) => {
                    self.status_state.note_post_failed(message);
                }
                BackendEvent::StatusDeleteFailed { message, .. } => {
                    let run_len = self.backend.own_statuses().len();
                    let viewer_was_open = self.status_state.viewer.is_some();
                    self.status_state.note_delete_settled(run_len, Some(message));
                    // The drain has no `Context`, so a viewer
                    // this settle closed latches its
                    // fullscreen exit for the next render
                    // pass or poll tick.
                    self.fullscreen_exit.note_viewer_transition(
                        viewer_was_open,
                        self.status_state.viewer.is_some(),
                    );
                }
                BackendEvent::OwnStatusDeleted(_) => {
                    // Settle a delete this viewer asked
                    // for; a delete landing from another
                    // device only repaints.
                    if self.status_state.viewer.as_ref().is_some_and(|viewer| viewer.deleting) {
                        let run_len = self.backend.own_statuses().len();
                        self.status_state.note_delete_settled(run_len, None);
                        // Deleting the last own status closes
                        // the viewer here, on the drain, with
                        // no `Context` to leave fullscreen
                        // through: latch the exit for the
                        // next render pass or poll tick.
                        self.fullscreen_exit
                            .note_viewer_transition(true, self.status_state.viewer.is_some());
                    }
                }
                BackendEvent::MessageEdited { chat_id, .. } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                }
                BackendEvent::MessageChanged { chat_id, .. } => {
                    refresh_rows |= Some(chat_id) == self.open_chat;
                    roster_moved = true;
                }
                BackendEvent::VoiceBytes { message_id, bytes: _ }
                    if self.model().message(message_id).is_some_and(|m| m.view_once) =>
                {
                    // View-once bytes are never held, even
                    // if they arrive anyway: no cache, no
                    // player, nothing persisted. The fetch
                    // that asked for them was refused at
                    // every layer below; this is the last.
                    self.voice_fetching.remove(&message_id);
                    self.voice_bytes.remove(&message_id);
                    if self.voice_wanted == Some(message_id) {
                        self.voice_wanted = None;
                    }
                    if self.voice_pending_seek.is_some_and(|(id, _)| id == message_id) {
                        self.voice_pending_seek = None;
                    }
                }
                BackendEvent::VoiceBytes { message_id, bytes } => {
                    self.voice_fetching.remove(&message_id);
                    if self.voice_bytes.len() > 8 {
                        self.voice_bytes.clear();
                    }
                    self.voice_bytes.insert(message_id, bytes.clone());
                    // Bytes that land late for a note the
                    // user moved past are dropped, not
                    // played over the current one.
                    if self.voice_wanted == Some(message_id) {
                        self.pending_voice_start = Some((message_id, bytes));
                    }
                }
                BackendEvent::VideoReady { message_id } => {
                    // The source stands on the model; a
                    // viewer waiting on this video starts
                    // its player from there.
                    if self
                        .gallery_state
                        .viewer
                        .as_ref()
                        .is_some_and(|viewer| viewer.current.0 == message_id.0)
                    {
                        self.sync_conv_video_player();
                    }
                    refresh_rows |= self.open_chat.is_some();
                }
                BackendEvent::VideoFetchFailed { message, .. } => {
                    self.pending_notices.push(message);
                    refresh_rows |= self.open_chat.is_some();
                }
                BackendEvent::VoiceFetchFailed { message_id, message } => {
                    self.voice_fetching.remove(&message_id);
                    if self.voice_pending_seek.is_some_and(|(id, _)| id == message_id) {
                        self.voice_pending_seek = None;
                    }
                    if self.voice_wanted == Some(message_id) {
                        self.voice_wanted = None;
                    }
                    self.pending_notices.push(message);
                }
                BackendEvent::StatusReceived { status, live } => {
                    if live {
                        new_statuses.push(status);
                    }
                }
                // Draft, own-status, audience, mute and
                // media-fetch changes repaint from the
                // rebuilt snapshot alone; no row moves.
                BackendEvent::DraftChanged { .. }
                | BackendEvent::OwnStatusChanged(_)
                | BackendEvent::StatusSeen(_)
                | BackendEvent::StatusReactionChanged { .. }
                | BackendEvent::StatusAudienceChanged
                | BackendEvent::StatusAuthorMuteChanged { .. }
                | BackendEvent::StatusChanged(_)
                | BackendEvent::ChannelUpdated(_)
                | BackendEvent::CommunityUpdated(_) => {}
                BackendEvent::StickerFavoritesChanged => {
                    self.refresh_sticker_marks();
                }
                BackendEvent::LabelsChanged => {
                    // A label rollback landing under the
                    // open checklist repaints through
                    // `menu_items`, which reads the checks
                    // live; nothing to restamp here.
                    if matches!(
                        self.pending_business_save,
                        Some(BusinessSaveKind::Label | BusinessSaveKind::DeleteLabel)
                    ) {
                        self.settle_business_save(true, None);
                    }
                }
            }
        }
        if !call_units.is_empty() {
            self.flush_call_units(call_units);
        }
        if self.maybe_respawn() {
            // The ended account's mirrors are gone and
            // the fresh session stands on the connect
            // screen: nothing from the batch that carried
            // the logout (notifications, read marks, list
            // asks) may act under the new session. Queued
            // notices survive; they are how a failure
            // reported behind the logout still speaks.
            return true;
        }
        if mark_open_read {
            if let Some(id) = self.open_chat {
                let _ = self.backend.mark_read(id);
            }
        }
        self.refresh_view();
        if !incoming.is_empty() {
            self.post_message_notifications(&incoming);
        }
        if !new_statuses.is_empty() {
            self.post_status_notifications(&new_statuses);
        }
        if roster_moved {
            self.request_list_contact_details();
        }
        if refresh_rows {
            self.refresh_rows(RowsRefresh::Reset);
        }
        // Linked retires the payload in the state machine
        // above; expiry and logout retire it here. Either
        // way the painted code never outlives the backend's.
        let _ = self.sync_qr_payload();
        true
    }

    /// Routes one community settlement into the surface
    /// state: in-flight guards release, create and join
    /// drafts settle or fail in place, a vanished open
    /// community closes to the overview, and a spoken
    /// message (refusal or approval notice) toasts.
    fn settle_community_action(
        &mut self,
        community_id: Option<CommunityId>,
        action: CommunityActionKind,
        success: bool,
        message: Option<String>,
    ) {
        match action {
            CommunityActionKind::Create => {
                if success {
                    self.communities_state.note_create_settled();
                    // The picked picture rides the creation:
                    // set it on the parent group now that
                    // the community stands, the egui
                    // pending-picture pattern. A refusal
                    // answers through its own notice.
                    if let Some((picture, _)) = self.community_create_picture.take() {
                        let parent = community_id.and_then(|id| {
                            self.backend
                                .communities()
                                .into_iter()
                                .find(|community| community.id == id)
                                .and_then(|community| community.announcement_chat)
                        });
                        match parent {
                            Some(chat_id) => {
                                if let Err(error) = self.backend.set_group_picture(chat_id, picture)
                                {
                                    self.pending_notices.push(error.to_string());
                                }
                            }
                            None => self
                                .pending_notices
                                .push("The community photo could not be set.".to_owned()),
                        }
                    }
                } else {
                    self.communities_state.note_create_failed(
                        message.unwrap_or_else(|| "Creating the community failed".to_owned()),
                    );
                }
            }
            CommunityActionKind::PreviewInvite => {
                if !success {
                    if let Some(link) = self.communities_state.join_preview_pending.clone() {
                        self.communities_state.note_join_preview_failed(
                            &link,
                            message.unwrap_or_else(|| {
                                "That invite link could not be checked".to_owned()
                            }),
                        );
                    }
                }
            }
            CommunityActionKind::JoinByLink => {
                if success {
                    self.communities_state.note_join_settled();
                    if let Some(message) = message {
                        self.pending_notices.push(message);
                    }
                } else {
                    self.communities_state.note_join_failed(
                        message.unwrap_or_else(|| "Joining by link failed".to_owned()),
                    );
                }
            }
            CommunityActionKind::CreateSubgroup => {
                self.communities_state.note_subgroup_settled(success);
                if !success {
                    if let Some(message) = message {
                        self.pending_notices.push(message);
                    }
                }
            }
            CommunityActionKind::JoinGroup(group_id) => {
                self.communities_state.note_group_join_settled(&group_id.0.to_string());
                if let Some(message) = message {
                    self.pending_notices.push(message);
                }
            }
            CommunityActionKind::Deactivate | CommunityActionKind::Exit => {
                if success {
                    if let Some(id) = community_id {
                        self.communities_state.note_community_vanished(&id.0.to_string());
                    }
                } else if let Some(message) = message {
                    self.pending_notices.push(message);
                }
            }
            CommunityActionKind::LinkGroup
            | CommunityActionKind::UnlinkGroup
            | CommunityActionKind::RemoveMember
            | CommunityActionKind::MemberAdmin
            | CommunityActionKind::FetchInvite
            | CommunityActionKind::ResetInvite => {
                if !success {
                    if let Some(message) = message {
                        self.pending_notices.push(message);
                    }
                }
            }
        }
    }

    /// One group write's settlement: a created group
    /// opens, takes the picked picture and speaks the
    /// egui created notice; a failed create keeps the
    /// draft and its picture for a retry, the error
    /// inline on the info page.
    fn settle_group_action(
        &mut self,
        chat_id: Option<ChatId>,
        action: GroupActionKind,
        success: bool,
        message: Option<String>,
    ) {
        match action {
            GroupActionKind::Create => {
                if success {
                    let picture = self.pending_group_create_picture.take();
                    self.group_create_picture = None;
                    self.new_chat_state.settle_group_created();
                    if let Some(id) = chat_id {
                        if let Some(picture) = picture {
                            if let Err(error) = self.backend.set_group_picture(id, picture) {
                                self.pending_notices.push(error.to_string());
                            }
                        }
                        self.pending_open_chat = Some(id);
                    }
                    self.pending_notices.push("Group created".to_owned());
                } else {
                    self.pending_group_create_picture = None;
                    self.new_chat_state.settle_group_failed(
                        message.unwrap_or_else(|| "Creating the group failed".to_owned()),
                    );
                }
            }
            // Management writes paint from the refreshed
            // group record; a refusal speaks as a notice,
            // and so does a success that carries its own
            // words (the history outcome, the report).
            // The reported fetch's failure stands on its
            // page with the retry, never also a toast.
            _ => {
                if action == GroupActionKind::SetMemberLabel {
                    self.group_label_pending = false;
                }
                if action != GroupActionKind::FetchReported {
                    if let Some(message) = message {
                        self.pending_notices.push(message);
                    }
                }
                let _ = success;
            }
        }
    }

    /// One channel write's settlement: release the form
    /// guard it stood on and speak a refusal in place or
    /// as a notice, never silence. A created channel
    /// opens and takes the picked picture; a failed
    /// create keeps the draft and its preview for a retry.
    fn settle_channel_action(
        &mut self,
        channel_id: Option<ChannelId>,
        action: ChannelActionKind,
        success: bool,
        message: Option<String>,
    ) {
        match action {
            ChannelActionKind::Create => {
                if success {
                    let picture = self.pending_channel_create_picture.take();
                    self.channel_create_picture = None;
                    if let Some(id) = channel_id {
                        self.channels_state.note_created(id.0.to_string());
                        if let Some(picture) = picture {
                            if let Err(error) = self.backend.set_channel_picture(id, picture) {
                                self.pending_notices.push(error.to_string());
                            }
                        }
                    }
                } else {
                    // The pending picture clears with the
                    // failure; the preview bytes stay so
                    // the retry re-stashes them.
                    self.pending_channel_create_picture = None;
                    self.channels_state.note_create_failed(
                        message.unwrap_or_else(|| "Creating the channel failed".to_owned()),
                    );
                }
            }
            ChannelActionKind::UpdateInfo => {
                if success {
                    if self.channels_state.edit.saving {
                        self.channels_state.edit.note_saved();
                    }
                } else {
                    self.channels_state.edit.saving = false;
                    self.channels_state.edit.error =
                        Some(message.unwrap_or_else(|| "Saving channel changes failed".to_owned()));
                }
            }
            ChannelActionKind::SetPicture
            | ChannelActionKind::CreatePoll
            | ChannelActionKind::EditPost => {
                if !success {
                    if let Some(message) = message {
                        self.pending_notices.push(message);
                    }
                }
            }
        }
    }

    /// Feed the connect state machine from the backend's
    /// standing QR payload; see [`sync_connect_qr`] for
    /// the gate rules. Demo issues no payload, so this is
    /// a standing no-op there.
    fn sync_qr_payload(&mut self) -> bool {
        let payload = self.backend.qr_payload();
        sync_connect_qr(&mut self.platform.connect, payload)
    }

    /// Ask the backend for About and photo of the chat
    /// list rows about to paint. Fetch-once per identity
    /// is the adapter's mark, so asking again on every
    /// roster move sends nothing for rows already asked;
    /// the answers land on the rows as upserts.
    fn request_list_contact_details(&mut self) {
        let ids: Vec<ChatId> = self.view.visible_chats().iter().map(|chat| chat.id).collect();
        if !ids.is_empty() {
            let _ = self.backend.request_contact_details(&ids);
        }
    }

    /// A catalog label in the shell locale, falling back to
    /// the source wording for keys the core subset lacks.
    fn label(&self, key: &str, fallback: &'static str) -> &'static str {
        i18n::try_t(key, self.locale).unwrap_or(fallback)
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    // -- conversation snapshot -------------------------------------------

    fn refresh_rows(&mut self, refresh: RowsRefresh) {
        let old_len = self.rows.len();
        let mut rows = match self.open_chat.and_then(|id| self.model().chat(id)) {
            Some(chat) => {
                let messages = self.model().messages_for(chat.id);
                conversation::build_rows_localized(
                    chat,
                    &messages,
                    self.model().now_minutes(),
                    None,
                    self.locale,
                )
            }
            None => Vec::new(),
        };
        // Full photo bytes for the rows about to paint, so
        // image bubbles resolve past their thumbnails,
        // unless the storage page's auto-download choice
        // says never: then bubbles keep their thumbnails
        // and no fetch leaves on its own.
        if self.settings_state.download_photos != settings_deep::AutoDownload::Never {
            let _ = self.backend.request_photo_bytes(&conversation::shown_photo_ids(&rows));
            let _ = self.backend.request_video_posters(&conversation::shown_video_ids(&rows));
        }
        // Stamp the voice playback standing onto the
        // rows: per-message speed, the session's
        // playhead and the fetch dim.
        for row in &mut rows {
            if let ConversationRow::Message(row) = row {
                let id = row.message.id;
                row.voice_speed = self.voice_speeds.get(&id).copied().unwrap_or_default();
                row.voice_fetching = self.voice_fetching.contains(&id);
                row.poll_votes_open = self.poll_votes_open.contains(&id);
                if let Some((playing_id, player)) = &self.voice_player {
                    if *playing_id == id {
                        row.voice_session = true;
                        row.voice_playing = player.is_playing();
                        row.voice_progress = player.progress();
                    }
                }
            }
        }
        let new_len = rows.len();
        self.rows = Rc::new(rows);
        match refresh {
            RowsRefresh::Reset => self.list_state.reset(new_len),
            RowsRefresh::Append if new_len >= old_len => {
                self.list_state.splice(old_len..old_len, new_len - old_len);
            }
            RowsRefresh::Remeasure if new_len == old_len => {
                self.list_state.remeasure_items(0..new_len);
            }
            RowsRefresh::Remove(index) if new_len + 1 == old_len && index < old_len => {
                self.list_state.splice(index..index + 1, 0);
            }
            _ => self.list_state.reset(new_len),
        }
    }

    /// Push scheme, draft and mention candidates into the
    /// composer entity after a chat or theme switch.
    fn sync_composer(&mut self, cx: &mut Context<Self>) {
        let scheme = self.scheme;
        let enter_to_send = self.model().settings.enter_to_send;
        let draft = self.open_chat.map(|id| self.model().draft(id).to_owned()).unwrap_or_default();
        let mentions = self.mention_candidates();
        self.composer.update(cx, |composer, cx| {
            composer.set_scheme(scheme, cx);
            composer.set_enter_to_send(enter_to_send);
            composer.set_text(&draft, cx);
            composer.set_mentions(mentions, cx);
        });
    }

    fn mention_candidates(&self) -> Vec<MentionCandidate> {
        let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) else {
            return Vec::new();
        };
        if !chat.is_group() {
            return Vec::new();
        }
        let mut names: Vec<String> = Vec::new();
        for message in self.model().messages_for(chat.id) {
            if let Sender::Other(name) = &message.sender {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names.into_iter().map(|name| MentionCandidate::new(name, "")).collect()
    }

    /// Park a composer draft in the port and stamp it into
    /// the standing snapshot, so the chat list draft line
    /// moves without a full snapshot rebuild per keystroke.
    /// The queued DraftChanged settles on the next drain.
    fn set_draft(&mut self, id: ChatId, text: &str) {
        let _ = self.backend.set_draft(id, text);
        self.view.set_draft(id, text);
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.open_chat {
            let text = self.composer.read(cx).text().to_owned();
            self.set_draft(id, &text);
        }
    }

    /// States or pauses the composing chat state, only
    /// on an actual change: composing while the draft
    /// is non-empty, paused on send, clear and chat
    /// switch, the egui discipline. A failed dispatch
    /// leaves the marker unarmed so the next edit
    /// re-earns it.
    fn sync_typing(&mut self, typing: bool) {
        if self.mode != ShellMode::Live {
            return;
        }
        if typing {
            let Some(id) = self.open_chat else { return };
            if self.typing_sent_for == Some(id) {
                return;
            }
            if let Some(old) = self.typing_sent_for.take() {
                let _ = self.backend.set_typing(old, false);
            }
            if self.backend.set_typing(id, true).is_ok() {
                self.typing_sent_for = Some(id);
            }
        } else if let Some(old) = self.typing_sent_for.take() {
            let _ = self.backend.set_typing(old, false);
        }
    }

    /// Publishes own presence and moves the presence
    /// subscription to the open chat, the egui
    /// reconciliation: available only in the foreground
    /// while the fetched `online` privacy value allows
    /// being seen online (an unfetched value is not
    /// permission), and exactly one direct chat watched.
    /// The port dedupes, so the poll cadence may call
    /// this every tick.
    fn sync_presence(&mut self) {
        if self.mode != ShellMode::Live {
            return;
        }
        // Deliberate deviation, stricter than egui: an
        // absent `online` record never announces
        // availability here, where egui allows it once
        // the privacy state fetched without the key.
        // The safe direction for presence privacy.
        let privacy_allows = self
            .backend
            .privacy_records()
            .iter()
            .find(|record| record.category == PrivacyCategory::Online)
            .is_some_and(|record| record.value != "none");
        let _ = self.backend.set_own_presence(self.window_active && privacy_allows);
        let _ = self.backend.set_presence_watch(self.open_chat);
    }

    // -- navigation -------------------------------------------------------

    fn go(&mut self, destination: Destination, cx: &mut Context<Self>) {
        // The lock surface is the whole-window gate,
        // never a panel destination.
        if destination == Destination::Surface(Surface::Lock) {
            self.lock_app_now(cx);
            return;
        }
        // A deep door from outside the settings panel
        // remembers where it was opened from and stands
        // the settings state on the door page, so Back
        // returns there (see `on_settings_action`) and a
        // drill from the door page walks real parents.
        let door_page = match destination {
            Destination::Surface(Surface::Theme) => Some(SettingsPage::ThemePicker),
            Destination::Surface(Surface::About) => Some(SettingsPage::Help),
            _ => None,
        };
        if (door_page.is_some() || destination == Destination::Surface(Surface::Location))
            && destination != self.destination
        {
            self.return_destination = Some(self.destination);
        }
        if let Some(page) = door_page {
            self.settings_state.page = page;
        }
        if destination == Destination::NewChat {
            // The picker rows paint About and photos; ask the
            // backend for each direct identity once (the live
            // adapter deduplicates, the demo answers locally).
            let ids: Vec<ChatId> = self
                .view
                .chats()
                .iter()
                .filter(|chat| chat.kind == ChatKind::Direct)
                .map(|chat| chat.id)
                .collect();
            let _ = self.backend.request_contact_details(&ids);
        }
        if destination == Destination::Chats {
            self.request_list_contact_details();
            // Entering Chats asks for the own business
            // profile the kebab gates on; the port
            // latches, so this is the egui header ask
            // without a per-frame call.
            let _ = self.backend.request_own_business_profile(false);
        }
        if destination == Destination::Business {
            match self.business_browse_chat {
                // Browsing another business asks for its
                // profile, catalog and collections; the
                // port latches failures until a retry.
                Some(chat_id) => {
                    let _ = self.backend.request_business_profile(chat_id, false);
                    let _ = self.backend.request_business_catalog(Some(chat_id), false);
                    let _ = self.backend.request_business_collections(Some(chat_id));
                }
                // The tools pages paint the own profile, its
                // catalog and the category directory; ask
                // once, the port latches failures until a
                // retry.
                None => {
                    let _ = self.backend.request_own_business_profile(false);
                    let _ = self.backend.request_business_categories();
                    let _ = self.backend.request_business_catalog(None, false);
                    let _ = self.backend.request_business_collections(None);
                    let _ = self.backend.request_verified_name(None);
                }
            }
            self.drain_backend_events();
        }
        if destination == Destination::Surface(Surface::Status) {
            // The audience record asks once per session;
            // the answer repaints the privacy rows.
            let _ = self.backend.fetch_status_privacy();
        }
        if destination == Destination::Surface(Surface::Settings) {
            // Privacy rows paint the account's records,
            // not the module defaults.
            let _ = self.backend.fetch_status_privacy();
            self.fold_privacy_records();
        }
        self.destination = destination;
        self.mobile_page = MobilePage::Panel;
        self.prune_selection();
        // The settings root search paints a query but has
        // no focus action; the shell edits it while the
        // settings panel stands and the root holds focus.
        self.text_target = if destination == Destination::Surface(Surface::Settings) {
            TextTarget::SettingsSearch
        } else {
            TextTarget::None
        };
        self.close_menu();
        self.account_open = false;
        self.attach_state.close();
        self.media_overlay = None;
        // A deep overlay belongs to its destination:
        // leaving Status drops the viewer and composer,
        // leaving Channels or Communities drops the sheet,
        // leaving Calls drops its sheet. A live call would
        // stand through navigation, but this shell never
        // starts one, so there is nothing to keep.
        if destination != Destination::Surface(Surface::Status) {
            if self.status_state.viewer.take().is_some() {
                // Navigating away drops the viewer, and
                // fullscreen with it.
                self.exit_window_fullscreen(cx);
            }
            self.status_state.composer = None;
            self.status_state.picker = None;
            self.status_state.delete_confirm = None;
            self.status_state.create_menu_open = false;
            self.status_state.kebab_open = false;
            self.status_state.context_author = None;
            self.status_timer = None;
            self.status_staged = None;
            self.drop_status_video();
            self.status_video_timer = None;
        }
        if destination != Destination::Surface(Surface::Media) {
            // The gallery viewer belongs to Media: leaving
            // it closes the viewer and leaves fullscreen
            // with it, instead of stranding a fullscreen
            // window over the chat list with no toggle.
            let viewer_was_open = self.gallery_state.viewer.is_some();
            self.gallery_state.close_viewer();
            self.gallery_state.menu_for = None;
            self.drop_conv_video();
            self.conv_video_timer = None;
            if viewer_was_open {
                self.exit_window_fullscreen(cx);
            }
        }
        if destination != Destination::Surface(Surface::Channels) {
            self.channels_state.sheet = channels::Sheet::None;
        }
        if destination != Destination::Surface(Surface::Communities) {
            self.communities_state.sheet = communities::Sheet::None;
        }
        if destination != Destination::Surface(Surface::Calls) {
            self.calls_state.sheet = calls::Sheet::None;
        }
        // Focus lands on the destination's own nav stop, so
        // Tab continues from where the user just navigated.
        // Settings has no rail stop, so its panel stop takes
        // the landing instead.
        self.focus_stop = nav_id(destination).map(str::to_owned).or_else(|| {
            matches!(
                destination,
                Destination::Surface(Surface::Settings | Surface::Theme | Surface::About)
            )
            .then(|| "settings-panel".to_owned())
        });
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Open the new-chat family on one page. Entering a
    /// flow page through the module's own transition starts
    /// its draft fresh, the native entry rule.
    fn open_new_chat(&mut self, page: new_chat::NewChatPage, cx: &mut Context<Self>) {
        let strings = new_chat::Strings::for_locale(self.locale);
        self.new_chat_state.apply(&NewChatAction::OpenPage(page), &strings);
        self.go(Destination::NewChat, cx);
    }

    /// Open the search family on one page (global, starred,
    /// labels, blocked, archived).
    fn open_search_page(&mut self, page: search::SearchPage, cx: &mut Context<Self>) {
        self.search_state.apply(&SearchAction::OpenPage(page));
        self.go(Destination::Surface(Surface::Search), cx);
    }

    /// Open the in-chat search bar over the open
    /// conversation; with no chat open the global search
    /// panel is the honest landing.
    fn open_in_chat_search(&mut self, cx: &mut Context<Self>) {
        match self.open_chat {
            Some(id) => {
                self.search_state.in_chat.open(id);
                self.mobile_page = MobilePage::Conversation;
                self.text_target = TextTarget::InChatSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            None => self.open_search_page(search::SearchPage::Global, cx),
        }
    }

    /// Jump to one message: open its chat, then reveal the
    /// row the message stands on.
    fn jump_to_message(&mut self, chat_id: ChatId, message_id: MessageId, cx: &mut Context<Self>) {
        self.activate_chat(chat_id, cx);
        if let Some(row) = self.rows.iter().position(|row| {
            matches!(row, ConversationRow::Message(message) if message.message.id == message_id)
        }) {
            self.list_state.scroll_to_reveal_item(row);
        }
        cx.notify();
    }

    fn activate_chat(&mut self, id: ChatId, cx: &mut Context<Self>) {
        // A take belongs to the chat it was recorded
        // in; switching cancels it, and an armed edit
        // never crosses chats either.
        if self.recording.is_some() {
            self.cancel_recording(cx);
        }
        self.editing = None;
        self.sync_typing(false);
        self.save_draft(cx);
        if self.view.chat(id).is_none() {
            return;
        }
        self.open_chat = Some(id);
        self.sync_presence();
        // Opening marks read through the port, the native
        // tap transition; the drain rebuilds the snapshot
        // with the selection stamped in.
        let _ = self.backend.mark_read(id);
        // The conversation header and info dock paint this
        // identity's About and photo.
        let _ = self.backend.request_contact_details(&[id]);
        self.drain_backend_events();
        self.refresh_view();
        self.destination = Destination::Chats;
        self.mobile_page = MobilePage::Conversation;
        self.drawer_subpage = InfoSubpage::Root;
        self.text_target = TextTarget::None;
        if self.search_state.in_chat.chat_id != Some(id) {
            self.search_state.in_chat.close();
        }
        self.refresh_rows(RowsRefresh::Reset);
        self.sync_composer(cx);
        self.pending_focus = PendingFocus::Composer;
        cx.notify();
    }

    fn close_conversation(&mut self, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            self.cancel_recording(cx);
        }
        self.editing = None;
        self.sync_typing(false);
        self.save_draft(cx);
        self.open_chat = None;
        self.sync_presence();
        self.platform.drawer_open = false;
        self.mobile_page = MobilePage::Panel;
        self.emoji_open = false;
        self.search_state.in_chat.close();
        self.refresh_rows(RowsRefresh::Reset);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Seed the group settings drafts from the open
    /// group when they stand for another chat.
    fn seed_group_drafts(&mut self) {
        if let Some(id) = self.open_chat {
            if self.group_draft_chat != Some(id) {
                if let Some(chat) = self.model().chat(id).filter(|chat| chat.is_group()) {
                    let name = chat.name.clone();
                    self.group_draft_chat = Some(id);
                    self.group_subject_draft = name;
                    self.group_description_draft = self
                        .backend
                        .group_info(id)
                        .and_then(|info| info.description)
                        .unwrap_or_default();
                }
            }
            if self.group_label_draft_chat != Some(id) {
                self.group_label_draft_chat = Some(id);
                self.group_label_draft =
                    self.backend.group_info(id).and_then(|info| info.own_label).unwrap_or_default();
            }
        }
    }

    fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        if self.open_chat.is_none() {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        }
        self.platform.drawer_open = !self.platform.drawer_open;
        if self.platform.drawer_open {
            self.drawer_subpage = InfoSubpage::Root;
            self.group_member_search.clear();
            self.group_member_search_open = false;
            self.group_members_expanded = false;
            self.group_label_open = false;
            // A group dock reads the member record; ask
            // for it on open, fetch-once in the adapter.
            if let Some(id) = self.open_chat {
                if self.model().chat(id).is_some_and(|chat| chat.is_group()) {
                    let _ = self.backend.request_group_info(id);
                    self.drain_backend_events();
                    self.seed_group_drafts();
                }
            }
            self.business_dock_hours_expanded = false;
            // A direct chat's dock paints its business
            // section when one answers; ask once on open,
            // the port deduplicates and latches failures.
            if let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) {
                if chat.kind == ChatKind::Direct {
                    let _ = self.backend.request_business_profile(chat.id, false);
                    self.drain_backend_events();
                }
            }
        }
        cx.notify();
    }

    // -- OS notifications ---------------------------------------------------

    /// The notification settings copied out of the standing
    /// model settings, the one construction every posting
    /// path shares. The persisted granular switches and the
    /// master switch all ride here, so a popup can never
    /// read a stale copy.
    fn notify_settings(&self) -> platform::NotifySettings {
        let settings = &self.model().settings;
        platform::NotifySettings {
            enabled: settings.notifications_enabled,
            messages: settings.notify_messages,
            groups: settings.notify_groups,
            status: settings.notify_status,
            calls: settings.notify_calls,
            sound: settings.notification_sound,
            preview: settings.message_preview_in_notifications,
        }
    }

    /// The localized planner lines for the shell locale,
    /// the egui notice wording whole.
    fn notification_strings(&self) -> platform::NotificationStrings<'static> {
        match self.locale {
            Locale::Id => platform::NotificationStrings {
                new_message: "Pesan baru",
                group_sender: |sender, title| format!("{sender} di {title}"),
                count_summary: |count| {
                    if count == 1 {
                        "1 pesan baru".to_owned()
                    } else {
                        format!("{count} pesan baru")
                    }
                },
                overflow_summary: |messages, chats| match (messages, chats) {
                    (1, 1) => "1 pesan baru di 1 chat".to_owned(),
                    (1, _) => format!("1 pesan baru di {chats} chat"),
                    (_, 1) => format!("{messages} pesan baru di 1 chat"),
                    _ => format!("{messages} pesan baru di {chats} chat"),
                },
            },
            Locale::En => platform::NotificationStrings {
                new_message: "New message",
                group_sender: |sender, title| format!("{sender} in {title}"),
                count_summary: |count| {
                    if count == 1 {
                        "1 new message".to_owned()
                    } else {
                        format!("{count} new messages")
                    }
                },
                overflow_summary: |messages, chats| match (messages, chats) {
                    (1, 1) => "1 new message in 1 chat".to_owned(),
                    (1, _) => format!("1 new message in {chats} chats"),
                    (_, 1) => format!("{messages} new messages in 1 chat"),
                    _ => format!("{messages} new messages in {chats} chats"),
                },
            },
        }
    }

    // -- tray and autostart ------------------------------------------------

    /// The tray menu labels in the active interface
    /// language, the egui catalog wording.
    fn tray_labels(&self) -> (String, String) {
        (
            self.label("shell.tray_open", "Open whatNext").to_owned(),
            self.label("shell.tray_quit", "Quit").to_owned(),
        )
    }

    /// Brings the main window forward with gpui-ce's
    /// `activate_window`, the raise the pinned source
    /// actually offers (X11 `_NET_ACTIVE_WINDOW`, a Wayland
    /// activation token). Used by tray Open and
    /// notification clicks. There is no unhide step: the
    /// window is never hidden, because gpui-ce 0.2.2 has
    /// no window hide API.
    fn raise_window(&mut self, cx: &mut Context<Self>) {
        self.platform.tray.record_show();
        let _ = self.window_handle.update(cx, |_, window, _cx| {
            window.activate_window();
        });
        cx.notify();
    }

    /// Toggle window fullscreen for a viewer, through
    /// gpui-ce's `Window::toggle_fullscreen`: the native
    /// fullscreen on every desktop platform (its own
    /// space on macOS, the window manager's fullscreen
    /// on Linux and Windows), never the macOS-only simple
    /// variant; the platform restores the pre-fullscreen
    /// size and position itself on the way out.
    /// [`Self::window_fullscreen`] takes the platform's
    /// read-back right after the toggle, never the
    /// requested mode: a window manager that refuses or
    /// defers leaves the glyph on the real mode, and the
    /// bounds observer plus the render sync move it when
    /// the platform answer lands.
    fn toggle_window_fullscreen(&mut self, cx: &mut Context<Self>) {
        let mut truth = None;
        let _ = self.window_handle.update(cx, |_, window, _cx| {
            window.toggle_fullscreen();
            truth = Some(window.is_fullscreen());
        });
        if let Some(truth) = truth {
            self.window_fullscreen = truth;
            if let Some(viewer) = &mut self.gallery_state.viewer {
                viewer.fullscreen = truth;
            }
        }
        cx.notify();
    }

    /// Apply a fullscreen exit latched by a viewer close
    /// on a `Context`-less path (the backend drain), now
    /// that a caller holds one.
    fn apply_pending_fullscreen_exit(&mut self, cx: &mut Context<Self>) {
        if self.fullscreen_exit.take() {
            self.exit_window_fullscreen(cx);
        }
    }

    /// Leave fullscreen when a viewer closes, the egui
    /// rule: the window must not stay full-screen over
    /// the surface the viewer closed onto. Reads the
    /// platform truth, so fullscreen entered from the
    /// window manager leaves too; a windowed close is a
    /// no-op.
    fn exit_window_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen_exit.clear();
        let mut truth = None;
        let _ = self.window_handle.update(cx, |_, window, _cx| {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            truth = Some(window.is_fullscreen());
        });
        if let Some(truth) = truth {
            // The read-back, not the request: a deferred
            // exit keeps the record true until the bounds
            // observer or a render pass reads the answer.
            self.window_fullscreen = truth;
            if let Some(viewer) = &mut self.gallery_state.viewer {
                viewer.fullscreen = truth;
            }
            cx.notify();
        }
    }

    /// The per-step tray drive, run on the poll cadence
    /// and each render: start or stop the backend to match
    /// the setting, push labels and the unread count, keep
    /// the platform tray state honest (enabled, genuinely
    /// hosted, unread), and, when `drain_actions` stands,
    /// apply the menu picks. Open raises the window, Quit
    /// quits. Closing the window also quits: gpui-ce
    /// 0.2.2 has no window hide API, so close-to-tray
    /// residence is off and the icon is a launcher and a
    /// quit switch, not a residence. Live mode only: demo
    /// and tests never register a real tray icon.
    fn tray_step(&mut self, cx: &mut Context<Self>, drain_actions: bool) {
        if self.mode != ShellMode::Live {
            return;
        }
        let settings = self.backend.settings();
        let unread = self.backend.unread_badge_count();
        let (open_label, quit_label) = self.tray_labels();
        if settings.tray_residence && self.tray.is_none() && !cfg!(test) {
            self.tray = Some(TrayRuntime::start(open_label.clone(), quit_label.clone(), unread));
        }
        if !settings.tray_residence {
            if let Some(mut tray) = self.tray.take() {
                tray.shutdown();
            }
        }
        if let Some(tray) = &mut self.tray {
            tray.set_labels(open_label, quit_label);
            tray.set_unread(unread);
        }
        self.platform.tray.enabled = settings.tray_residence;
        self.platform.tray.hosted = self.tray.as_ref().is_some_and(|tray| tray.hosted());
        self.platform.tray.unread = unread;
        if !drain_actions {
            return;
        }
        let actions = self.tray.as_mut().map_or_else(Vec::new, |tray| tray.poll_actions());
        for action in actions {
            match action {
                platform::TrayAction::Open => self.raise_window(cx),
                platform::TrayAction::Quit => {
                    self.platform.tray.quit_requested = true;
                    cx.quit();
                }
            }
        }
    }

    /// Applies a start-at-login flip, the egui contract:
    /// write the OS entry first and persist the setting
    /// only on success, so the stored value never claims
    /// autostart the OS does not hold. A failed save rolls
    /// the OS entry back; if the rollback itself fails the
    /// switch keeps the flipped value, which is the state
    /// the OS entry is actually in, and the notice says
    /// so. Demo flips the switch only: no real entry is
    /// written for demo data.
    fn apply_autostart(&mut self, cx: &mut Context<Self>) {
        let previous = self.settings_state.autostart;
        let next = !previous;
        let live = self.mode == ShellMode::Live && !cfg!(test);
        if live {
            if let Err(error) = desktop::sync_autostart(next) {
                let text = i18n::tf(
                    "notifications.autostart_change_failed",
                    self.locale,
                    &[("error", &error.to_string())],
                );
                self.toast(ToastKind::Info, text, None, cx);
                return;
            }
        }
        self.settings_state.autostart = next;
        match self.sync_settings(cx) {
            Ok(()) => cx.notify(),
            Err(error) => {
                let rollback = if live { desktop::sync_autostart(previous) } else { Ok(()) };
                match rollback {
                    Ok(()) => {
                        self.settings_state.autostart = previous;
                        let _ = self.sync_settings(cx);
                        let text = i18n::tf(
                            "notifications.autostart_save_failed",
                            self.locale,
                            &[("error", &error.to_string())],
                        );
                        self.toast(ToastKind::Info, text, None, cx);
                    }
                    Err(rollback_error) => {
                        let text = i18n::tf(
                            "notifications.autostart_save_failed_unrestored",
                            self.locale,
                            &[
                                ("error", &error.to_string()),
                                ("rollback_error", &rollback_error.to_string()),
                            ],
                        );
                        self.toast(ToastKind::Info, text, None, cx);
                    }
                }
            }
        }
    }

    /// Applies clicked notification popups: raise the
    /// window and open the chat the popup named. Behind
    /// the app gate the window raises and nothing opens:
    /// the gate is the way in, and a click must not mark
    /// a chat read behind it. A chat that no longer stands
    /// raises the window only.
    fn drain_notification_clicks(&mut self, cx: &mut Context<Self>) {
        let clicks: Vec<u64> = self.notification_clicks.try_iter().collect();
        for chat_id in clicks {
            self.raise_window(cx);
            if self.app_locked() {
                continue;
            }
            let id = ChatId(u32::try_from(chat_id).unwrap_or(u32::MAX));
            if self.model().chat(id).is_some() {
                self.activate_chat(id, cx);
            }
        }
    }

    /// Queues one raw deep link for the drain: the
    /// cold-start argv token from `main`. Raw capture
    /// only; the drain validates, the egui split.
    pub fn queue_deep_link(&mut self, raw: String) {
        self.deep_link_queue.push(raw);
    }

    /// The deep-link drain. With `collect` standing (the
    /// poll cadence, live mode only) it first gathers the
    /// platform queue (macOS `on_open_urls`) and the link
    /// inbox a second process forwarded into; the render
    /// pass calls it without collecting, so the cold-start
    /// token and a held link retry without file IO per
    /// frame. Every raw string is validated here: an
    /// invalid link ends in one notice, a demo link in the
    /// demo notice, and a valid link is held until the
    /// session links and the app gate lifts, raising the
    /// window either way so a clicked link visibly lands.
    /// Behind the app gate nothing applies, the
    /// notification-click rule.
    fn drain_deep_links(&mut self, cx: &mut Context<Self>, collect: bool) {
        if !cfg!(test) {
            // The platform queue is a mutex take, cheap
            // enough for the render retry; the inbox file
            // drain stays on the poll cadence (`collect`).
            self.deep_link_queue.extend(desktop::take_open_urls());
            if collect && self.mode == ShellMode::Live {
                self.deep_link_queue.extend(desktop::drain_link_inbox(&desktop::gpui_slot_dir()));
            }
        }
        if self.deep_link_queue.is_empty() && !self.platform.pending_link.is_held() {
            return;
        }
        if self.app_locked() {
            // Raise so a fresh click visibly lands on the
            // gate; validation, notices and applying all
            // wait for the unlock, the notification-click
            // rule. A merely held link does not raise: the
            // render pass retries this drain every frame,
            // and raising notifies, which would loop.
            if !self.deep_link_queue.is_empty() && !self.deep_link_gate_raised {
                self.deep_link_gate_raised = true;
                self.raise_window(cx);
            }
            return;
        }
        self.deep_link_gate_raised = false;
        for raw in std::mem::take(&mut self.deep_link_queue) {
            if platform::parse_link(&raw).is_none() {
                let text = self
                    .label(
                        "shell.link_not_openable",
                        "That link is not a whatNext link this build can open.",
                    )
                    .to_owned();
                self.toast(ToastKind::Info, text, None, cx);
            } else if self.mode == ShellMode::Demo {
                // Demo mode has no session and no real JIDs;
                // dropping the link silently would read as a
                // broken handler.
                let text = self
                    .label(
                        "shell.link_demo",
                        "Links open in the live client; the demo cannot follow them.",
                    )
                    .to_owned();
                self.toast(ToastKind::Info, text, None, cx);
            } else {
                self.platform.pending_link.hold(&raw);
                self.raise_window(cx);
            }
        }
        let linked = self.platform.connect.phase.is_linked();
        let Some(action) = self.platform.pending_link.take_when_linked(linked) else {
            return;
        };
        self.apply_link_action(action, cx);
    }

    /// Applies one validated link. A chat link opens the
    /// conversation this account already has at that JID,
    /// never past the locked folder's gate; a join link
    /// pre-fills the join dialog, and nothing joins until
    /// the user confirms there. Neither payload sends,
    /// joins, or changes a setting by itself.
    fn apply_link_action(&mut self, action: platform::LinkAction, cx: &mut Context<Self>) {
        match action {
            platform::LinkAction::OpenChat { jid } => {
                let Some(id) = self.backend.chat_id_for_jid(&jid) else {
                    if self.backend.chats(ChatFilter::All, "").is_empty() {
                        // Linked, but the roster has not
                        // landed yet: the egui shell parks
                        // until its first sync, and this
                        // shell has no synced flag, so an
                        // empty roster is the honest
                        // not-yet signal. The link waits
                        // instead of reporting a chat
                        // missing that may only be late.
                        self.platform
                            .pending_link
                            .hold_action(platform::LinkAction::OpenChat { jid });
                        return;
                    }
                    // The notice names no JID: a chat link
                    // carries a phone number, and a notice
                    // is screenshot-visible chrome, not a
                    // place to echo it back.
                    let text = self
                        .label(
                            "shell.link_chat_missing",
                            "That link points at a chat this account does not have.",
                        )
                        .to_owned();
                    self.toast(ToastKind::Info, text, None, cx);
                    return;
                };
                let locked = self.model().chat(id).is_some_and(|chat| chat.locked);
                if locked && !self.folder_unlocked {
                    // A locked chat stays behind the locked
                    // folder's gate; a link must not route
                    // around it.
                    let text = self
                        .label(
                            "shell.link_chat_locked",
                            "That chat sits in the locked folder; unlock the folder first.",
                        )
                        .to_owned();
                    self.toast(ToastKind::Info, text, None, cx);
                    return;
                }
                self.raise_window(cx);
                self.activate_chat(id, cx);
            }
            platform::LinkAction::JoinGroup { code } => {
                self.raise_window(cx);
                self.destination = Destination::Surface(Surface::Communities);
                self.mobile_page = MobilePage::Panel;
                self.communities_state.join_link = format!("https://chat.whatsapp.com/{code}");
                self.communities_state.join_preview = None;
                self.communities_state.join_preview_pending = None;
                self.communities_state.join_error = None;
                self.communities_state.sheet = communities::Sheet::JoinLink;
                cx.notify();
            }
        }
    }

    /// Queue one drain's live incoming messages into the
    /// platform planner and post what the settings allow:
    /// master and category switches, per-chat mute, block,
    /// lock, archive (with the mention exception), preview
    /// privacy, and the focused open chat all gate here or
    /// in the planner, never after posting.
    fn post_message_notifications(&mut self, incoming: &[(crate::model::Message, bool)]) {
        for (message, mentions_me) in incoming {
            let Some(chat) = self.model().chat(message.chat_id) else {
                continue;
            };
            let sender = match &message.sender {
                Sender::Other(name) if !name.contains('@') => Some(name.clone()),
                _ => None,
            };
            // A view-once caption never reaches a popup,
            // whatever the preview switch says: the queued
            // body is the placeholder, the egui rule.
            let body = if message.view_once {
                core::model::VIEW_ONCE_PREVIEW.to_owned()
            } else {
                message.preview()
            };
            self.platform.notifications.queue(platform::NotifyRequest {
                chat_id: u64::from(message.chat_id.0),
                title: chat.name.clone(),
                kind: match chat.kind {
                    ChatKind::Direct | ChatKind::Broadcast => platform::NotifyChatKind::Direct,
                    ChatKind::Group => platform::NotifyChatKind::Group,
                    ChatKind::Channel => platform::NotifyChatKind::Channel,
                },
                muted: chat.muted,
                blocked: chat.blocked,
                sender,
                body,
                locked: chat.locked,
                archived: chat.archived,
                mentions_me: *mentions_me,
            });
        }
        let conversation_open = self.open_chat.is_some()
            && (!self.platform.mode.is_single_pane()
                || self.mobile_page == MobilePage::Conversation);
        let on_screen = platform::conversation_on_screen(
            self.window_active,
            self.destination == Destination::Chats,
            conversation_open,
            false,
        );
        let looking_at = on_screen.then(|| self.open_chat.map(|id| u64::from(id.0))).flatten();
        let settings = self.notify_settings();
        let strings = self.notification_strings();
        let open_label = self.label("shell.tray_open", "Open whatNext").to_owned();
        for popup in self.platform.notifications.drain(settings, looking_at, strings) {
            platform::fire_os_notification_for_chat(
                popup.title,
                popup.body,
                popup.sound,
                popup.chat_id,
                open_label.clone(),
            );
        }
    }

    /// Post one drain's genuinely new live status posts
    /// through the Status switch, the egui rule: the
    /// master and Status switches, the author's status
    /// mute and block gate the popup, preview off keeps
    /// the caption inside the app, and a locked author
    /// chat (or the app gate standing) names nobody.
    /// The author resolves to a roster chat through the
    /// status contacts, the address identity the feed
    /// keys on; an author with no roster row is neither
    /// blocked nor locked here, and an unresolved name
    /// (the raw address) never titles a popup.
    fn post_status_notifications(&mut self, posts: &[StatusUpdate]) {
        let settings = self.notify_settings();
        let contacts = self.backend.status_contacts();
        for post in posts {
            let author_chat = contacts
                .iter()
                .find(|contact| contact.id == post.author_address)
                .and_then(|contact| contact.chat_id);
            let blocked =
                author_chat.and_then(|id| self.model().chat(id)).is_some_and(|chat| chat.blocked);
            if !platform::should_notify_status(settings, post.own, post.author_muted, blocked) {
                continue;
            }
            let locked = self.app_locked()
                || author_chat.and_then(|id| self.model().chat(id)).is_some_and(|chat| chat.locked);
            let generic_body =
                self.label("notifications.status_body", "New status update").to_owned();
            let (title, body) = if locked {
                ("whatNext".to_owned(), generic_body)
            } else {
                let author = post.author.trim();
                let title = if author.is_empty() || author.contains('@') {
                    self.label("notifications.status_title", "Status").to_owned()
                } else {
                    author.to_owned()
                };
                let body = if settings.preview {
                    platform::preview_text(&post.caption).unwrap_or(generic_body)
                } else {
                    generic_body
                };
                (title, body)
            };
            // An unlocked popup click opens the author's
            // chat, the same click target a message popup
            // carries; a locked popup names nobody and
            // opens nothing, and the click drain holds the
            // app gate either way.
            let open_label = self.label("shell.tray_open", "Open whatNext").to_owned();
            platform::fire_os_notification_for_chat(
                title,
                body,
                settings.sound,
                (!locked).then(|| author_chat.map(|id| u64::from(id.0))).flatten(),
                open_label,
            );
        }
    }

    // -- toast ------------------------------------------------------------

    fn toast(
        &mut self,
        kind: ToastKind,
        text: impl Into<String>,
        undo: Option<Undo>,
        cx: &mut Context<Self>,
    ) {
        let action_label = undo.map(|_| "Undo".to_owned());
        self.toasts.push(kind, text, action_label, self.now_ms());
        self.toast_undo = undo;
        // Wake once at the TTL so the toast dismisses itself
        // even if nothing else redraws; a busy toast never
        // expires and needs no timer.
        self.toast_timer = kind.ttl().map(|ttl| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ttl + Duration::from_millis(50)).await;
                this.update(cx, |shell, cx| {
                    if shell.toasts.tick(shell.now_ms()) {
                        shell.toast_undo = None;
                        cx.notify();
                    }
                })
                .ok();
            })
        });
        cx.notify();
    }

    fn on_toast_action(&mut self, cx: &mut Context<Self>) {
        self.toasts.dismiss();
        if let Some(undo) = self.toast_undo.take() {
            match undo {
                Undo::Archived(id, was_archived) => {
                    let _ = self.backend.set_archived(id, was_archived);
                }
                Undo::Muted(id, was_muted) => {
                    let _ = self.backend.set_muted(id, was_muted);
                }
            }
            self.drain_backend_events();
        }
        cx.notify();
    }

    // -- menus and dialogs --------------------------------------------------

    fn menu_items(&self, kind: MenuKind) -> Vec<MenuItem> {
        // The open menu paints and picks from its open-time
        // snapshot, so a row set that moved underneath
        // never repaints or re-means an index.
        if let Some((open_kind, items, _, row_rows, label_ids)) = &self.menu_snapshot {
            if *open_kind == kind {
                let mut items = items.clone();
                // The label checklist's checks follow the
                // standing associations, not the open-time
                // snapshot: a toggle (or its rollback
                // landing under the open menu) repaints
                // the row it flipped, the egui picker
                // painting from live state every frame.
                // The row order stays the snapshot's, so
                // a pick index never re-means.
                if let MenuKind::RowLabels(id) = kind {
                    let labeled: HashSet<String> = self
                        .backend
                        .labels()
                        .iter()
                        .filter(|label| label.chat_ids.contains(&id))
                        .map(|label| label.id.clone())
                        .collect();
                    for (item, checked) in
                        items.iter_mut().zip(rowmenu::checklist_checked(label_ids, &labeled))
                    {
                        item.checked = Some(checked);
                    }
                }
                // The mute row's expanded state follows
                // the standing flyout, not the open-time
                // snapshot.
                if let Some(index) = row_rows.iter().position(|row| *row == RowMenuRow::Mute) {
                    if let Some(item) = items.get_mut(index) {
                        item.submenu_expanded = self.mute_flyout.is_some();
                    }
                }
                return items;
            }
        }
        match kind {
            MenuKind::ListKebab => self
                .kebab_rows
                .iter()
                .map(|row| {
                    if *row == KebabRow::Separator {
                        MenuItem::separator()
                    } else {
                        MenuItem::new(i18n::t(row.label_key(), self.locale)).with_icon(row.icon())
                    }
                })
                .collect(),
            MenuKind::ConversationMore => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.is_group());
                let muted = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.muted);
                vec![
                    MenuItem::new(if group {
                        self.label("profile.group_info", "Group info")
                    } else {
                        self.label("profile.contact_info", "Contact info")
                    }),
                    MenuItem::new(self.label("profile.search", "Search")),
                    MenuItem::new(if muted {
                        "Unmute notifications"
                    } else {
                        "Mute notifications"
                    }),
                    MenuItem::separator(),
                    MenuItem::new(self.label("profile.clear_chat", "Clear chat")),
                    MenuItem::danger(if group { "Exit group" } else { "Block" }),
                ]
            }
            MenuKind::RowChat(id) => {
                let Some(chat) = self.model().chat(id) else {
                    return Vec::new();
                };
                let has_list = self.chat_has_list(id);
                rowmenu::row_menu_rows(chat)
                    .iter()
                    .map(|row| {
                        let label = i18n::t(row.label_key(has_list), self.locale);
                        let item = if row.danger() {
                            MenuItem::danger(label)
                        } else {
                            MenuItem::new(label)
                        }
                        .with_icon(row.icon());
                        if row.submenu() {
                            item.submenu()
                        } else {
                            item
                        }
                    })
                    .collect()
            }
            MenuKind::RowLabels(id) => {
                let labels = self.backend.labels();
                if labels.is_empty() {
                    // The empty checklist paints its
                    // pictogram header alone, the egui
                    // inline empty state.
                    return Vec::new();
                }
                labels
                    .iter()
                    .map(|label| {
                        MenuItem::new(label.name.clone())
                            .with_dot(business::label_color(label.color))
                            .checked(label.chat_ids.contains(&id))
                    })
                    .collect()
            }
            MenuKind::Message(id) => self
                .message_menu_rows(id)
                .iter()
                .map(|row| {
                    let label = i18n::t(row.label_key(), self.locale);
                    if row.danger() {
                        MenuItem::danger(label)
                    } else {
                        MenuItem::new(label)
                    }
                })
                .collect(),
        }
    }

    fn message_editable(&self, id: MessageId) -> bool {
        let now = self.model().now_minutes();
        self.open_chat.is_some_and(|chat_id| {
            self.model()
                .messages_for(chat_id)
                .iter()
                .any(|message| message.id == id && voice::can_edit(message, now))
        })
    }

    fn message_reportable_to_admins(&self, id: MessageId) -> bool {
        let Some(chat_id) = self.open_chat else {
            return false;
        };
        let allowed = self
            .backend
            .group_info(chat_id)
            .is_some_and(|info| info.permissions.allow_admin_reports == Some(true));
        allowed
            && self
                .model()
                .messages_for(chat_id)
                .iter()
                .any(|message| message.id == id && message.sender != Sender::Me)
    }

    /// The open chat's message by id, cloned for menu
    /// decisions that outlive the snapshot borrow.
    fn open_message(&self, id: MessageId) -> Option<crate::model::Message> {
        let chat_id = self.open_chat?;
        self.model().messages_for(chat_id).into_iter().find(|message| message.id == id).cloned()
    }

    /// The menu gating facts for the open chat: channel
    /// subset, live-only rows, admin delete and reports
    /// from the group record (unknown never offers), and
    /// the edit window verdict.
    fn message_menu_context(&self, id: MessageId) -> MessageMenuContext {
        let chat = self.open_chat.and_then(|chat_id| self.model().chat(chat_id));
        let group = chat.is_some_and(|chat| chat.is_group());
        let info = if group {
            self.open_chat.and_then(|chat_id| self.backend.group_info(chat_id))
        } else {
            None
        };
        MessageMenuContext {
            in_channel: chat.is_some_and(|chat| chat.is_channel()),
            live: self.mode == ShellMode::Live,
            admin_can_delete: group && info.as_ref().is_some_and(|info| info.own_admin),
            admin_reports_allowed: info
                .as_ref()
                .is_some_and(|info| info.permissions.allow_admin_reports == Some(true)),
            editable: self.message_editable(id),
        }
    }

    fn message_menu_rows(&self, id: MessageId) -> Vec<MessageMenuRow> {
        match self.open_message(id) {
            Some(message) => msgmenu::message_menu_rows(&message, self.message_menu_context(id)),
            None => Vec::new(),
        }
    }

    /// Arm the reply bar for one message in the open
    /// chat: the target parks per chat, an armed edit
    /// clears (one composer target at a time), and the
    /// composer takes focus for the answer.
    fn start_reply(&mut self, id: MessageId, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else { return };
        if self.open_message(id).is_none() {
            return;
        }
        self.editing = None;
        self.reply_targets.insert(chat_id, id);
        self.pending_focus = PendingFocus::Composer;
        cx.notify();
    }

    fn cancel_reply(&mut self, cx: &mut Context<Self>) {
        if let Some(chat_id) = self.open_chat {
            self.reply_targets.remove(&chat_id);
        }
        cx.notify();
    }

    /// One message-menu row pick, run after the menu
    /// closed. Every row settles through the port or an
    /// overlay that does; a refusal toasts its words.
    fn on_message_menu_row(&mut self, id: MessageId, row: MessageMenuRow, cx: &mut Context<Self>) {
        match row {
            MessageMenuRow::Reply => self.start_reply(id, cx),
            MessageMenuRow::React => {
                self.reaction_picker = Some(id);
                self.picker_highlight = None;
                cx.notify();
            }
            MessageMenuRow::CopyText => {
                if let Some(body) = self.message_body(id) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(body));
                    self.toast(ToastKind::Info, i18n::t("menu.copied", self.locale), None, cx);
                }
            }
            MessageMenuRow::Edit => self.start_edit(id, cx),
            MessageMenuRow::Forward => {
                // The standing forward picker, sourced
                // from this message exactly as the gallery
                // and status doors source it.
                self.open_forward_picker(vec![media::MediaId(id.0)], cx);
            }
            MessageMenuRow::Star | MessageMenuRow::Unstar => {
                self.toggle_starred(id);
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            MessageMenuRow::Pin => {
                if let Some(chat_id) = self.open_chat {
                    self.msg_choice = Some(MsgChoice::PinDuration { chat_id, message_id: id });
                    cx.notify();
                }
            }
            MessageMenuRow::Unpin => {
                match self.backend.set_message_pinned(id, false, PinDuration::Days7) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_rows(RowsRefresh::Remeasure);
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            MessageMenuRow::Report => {
                let name = self
                    .open_message(id)
                    .and_then(|message| match message.sender {
                        Sender::Other(name) => Some(name),
                        Sender::Me => None,
                    })
                    .unwrap_or_else(|| i18n::t("chat.this_contact", self.locale).to_owned());
                self.open_confirm(
                    i18n::t("chat.report_title", self.locale),
                    &i18n::t("chat.report_body", self.locale).replace("{name}", &name),
                    i18n::t("chat.report_confirm", self.locale),
                    true,
                    ConfirmAction::ReportMessage(id),
                    cx,
                );
            }
            MessageMenuRow::ReportToAdmins => {
                let name = self
                    .open_chat
                    .and_then(|chat_id| self.model().chat(chat_id))
                    .map_or_else(String::new, |chat| chat.name.clone());
                self.open_confirm(
                    i18n::t("group.report_admins_title", self.locale),
                    &i18n::t("group.report_admins_body", self.locale).replace("{name}", &name),
                    i18n::t("group.report_admins_confirm", self.locale),
                    false,
                    ConfirmAction::ReportToAdmins(id),
                    cx,
                );
            }
            MessageMenuRow::EditEvent => self.start_event_edit(id, cx),
            MessageMenuRow::CancelEvent => {
                if let Some(chat_id) = self.open_chat {
                    self.open_confirm(
                        i18n::t("event.cancel_title", self.locale),
                        "",
                        i18n::t("event.cancel_confirm", self.locale),
                        true,
                        ConfirmAction::CancelEvent(chat_id, id),
                        cx,
                    );
                }
            }
            MessageMenuRow::Download => match self.backend.download_media(id) {
                Ok(()) => {
                    self.toast(ToastKind::Info, i18n::t("menu.downloading", self.locale), None, cx)
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            MessageMenuRow::Delete
            | MessageMenuRow::DeleteForMe
            | MessageMenuRow::DeleteForEveryone => {
                if let (Some(chat_id), Some(message)) = (self.open_chat, self.open_message(id)) {
                    let (everyone, for_me) =
                        msgmenu::delete_forms(&message, self.message_menu_context(id));
                    self.msg_choice =
                        Some(MsgChoice::DeleteForms { chat_id, message_id: id, everyone, for_me });
                    cx.notify();
                }
            }
        }
    }

    /// Opens the event form over one of my own events,
    /// seeded from its standing fields, the egui edit
    /// host: an event with no end seeds the end date
    /// from the start date and leaves the end time
    /// empty.
    fn start_event_edit(&mut self, id: MessageId, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else { return };
        let Some(event) = self.open_message(id).and_then(|message| message.event) else {
            return;
        };
        if event.canceled {
            return;
        }
        let (start_date, start_time) = crate::model::event_form_fields(event.start_wall_minutes);
        let (end_date, end_time) = if event.end_time > 0 {
            crate::model::event_form_fields(event.end_wall_minutes)
        } else {
            (start_date.clone(), String::new())
        };
        self.event_draft = media::EventDraft {
            name: event.name.clone(),
            description: event.description.clone(),
            start_date,
            start_time,
            end_date,
            end_time,
            location: event.location.clone(),
            link: event.join_link.clone(),
            allow_extra_guests: event.extra_guests,
        };
        self.event_edit = Some((chat_id, id));
        self.media_overlay = Some(MediaOverlay::Event);
        cx.notify();
    }

    /// The event draft as a submit reads it: while
    /// editing, an untouched end date shifts with a
    /// moved start date, the egui date-only edit rule;
    /// creating reads the draft as typed.
    fn event_draft_for_submit(&self) -> media::EventDraft {
        if let Some((bound_chat, id)) = self.event_edit {
            if self.open_chat == Some(bound_chat) {
                if let Some(event) = self.open_message(id).and_then(|message| message.event) {
                    if event.end_time > 0 {
                        let (start_date, _) =
                            crate::model::event_form_fields(event.start_wall_minutes);
                        let (end_date, _) = crate::model::event_form_fields(event.end_wall_minutes);
                        return self.event_draft.for_edit_submit(&start_date, &end_date);
                    }
                }
            }
        }
        self.event_draft.clone()
    }

    /// Recompute the kebab rows from the own-business
    /// fact as it stands now, repainting the open menu's
    /// snapshot when the kebab stands: the row set gains
    /// or loses its business rows without reopening.
    fn refresh_kebab_rows(&mut self) {
        let is_business =
            matches!(self.backend.own_business_profile(), BusinessProfileState::Loaded(_));
        self.kebab_rows = rowmenu::kebab_rows(is_business);
        if self.menu == Some(MenuKind::ListKebab) {
            let items: Vec<MenuItem> = self
                .kebab_rows
                .iter()
                .map(|row| {
                    if *row == KebabRow::Separator {
                        MenuItem::separator()
                    } else {
                        MenuItem::new(i18n::t(row.label_key(), self.locale)).with_icon(row.icon())
                    }
                })
                .collect();
            // The hug follows the new row set: the right
            // edge stands where the kebab anchored it and
            // the width re-hugs the longest label.
            let width = rowmenu::kebab_menu_width(
                items.iter().map(|item| item.label.chars().count()).max().unwrap_or(0),
            );
            self.menu_origin.0 += self.menu_width - width;
            self.menu_width = width;
            if let Some((_, snapshot_items, _, _, _)) = &mut self.menu_snapshot {
                *snapshot_items = items;
            }
            if let Some(highlighted) = self.menu_state.highlighted {
                self.menu_state.highlighted =
                    Some(highlighted.min(self.kebab_rows.len().saturating_sub(1)));
            }
        }
    }

    fn open_menu(&mut self, kind: MenuKind, cx: &mut Context<Self>) {
        let viewport = (self.platform.window.width, self.platform.window.height);
        let rows = match kind {
            MenuKind::Message(id) => self.message_menu_rows(id),
            _ => Vec::new(),
        };
        let row_rows = match kind {
            MenuKind::RowChat(id) => {
                self.model().chat(id).map_or_else(Vec::new, rowmenu::row_menu_rows)
            }
            _ => Vec::new(),
        };
        let label_ids = match kind {
            MenuKind::RowLabels(_) => {
                self.backend.labels().into_iter().map(|label| label.id).collect()
            }
            _ => Vec::new(),
        };
        if kind == MenuKind::ListKebab {
            // The business rows key off the account's own
            // business profile, asked on Chats entry and
            // at link time; ask again here for the shell
            // that never passed either door. Until the
            // answer lands the menu is the personal one,
            // and `BusinessChanged` refreshes it live.
            let _ = self.backend.request_own_business_profile(false);
            self.drain_backend_events();
            self.refresh_kebab_rows();
        }
        let items = self.menu_items(kind);
        let strip = match kind {
            MenuKind::Message(id) => self
                .open_message(id)
                .is_some_and(|message| msgmenu::reaction_strip_allowed(&message)),
            _ => false,
        };
        let context =
            matches!(kind, MenuKind::Message(_) | MenuKind::RowChat(_) | MenuKind::RowLabels(_));
        let height = if matches!(kind, MenuKind::RowLabels(_)) {
            rowmenu::checklist_height(items.len(), viewport.1)
        } else if context {
            items.len() as f32 * primitives::CONTEXT_ROW_H
                + primitives::CONTEXT_PAD_Y * 2.0
                + if strip { 44.0 } else { 0.0 }
        } else {
            items.len() as f32 * primitives::MENU_ROW_H + 16.0
        };
        // The row menu and the kebab hug their longest
        // label inside the measured native boxes, the
        // egui popup rule; the label checklist stands at
        // the egui menu width.
        self.menu_width = match kind {
            MenuKind::RowChat(_) => rowmenu::row_menu_width(
                items.iter().map(|item| item.label.chars().count()).max().unwrap_or(0),
            ),
            MenuKind::ListKebab => rowmenu::kebab_menu_width(
                items.iter().map(|item| item.label.chars().count()).max().unwrap_or(0),
            ),
            MenuKind::RowLabels(_) => 240.0_f32.min((viewport.0 - 40.0).max(0.0)),
            _ => 240.0,
        };
        let (x, y) = match kind {
            MenuKind::ListKebab => {
                let rail = if self.platform.mode.shows_rail() { platform::RAIL_WIDTH } else { 0.0 };
                (rail + platform::LIST_PANEL_WIDTH - 16.0 - self.menu_width, 56.0)
            }
            MenuKind::ConversationMore => (viewport.0 - 272.0, 56.0),
            MenuKind::Message(id) => {
                // Anchored to the bubble that opened it:
                // the captured press point when a pointer
                // opened it, else the bubble's side and
                // its row's place in the stream, flipped
                // and clamped by the pure anchor rule.
                let outgoing =
                    self.open_message(id).is_some_and(|message| message.sender == Sender::Me);
                let point = match self.menu_anchor_point {
                    Some((anchor_id, x, y)) if anchor_id == id => (x, y),
                    _ => {
                        let row = self.rows.iter().position(|row| {
                            matches!(row, ConversationRow::Message(message) if message.message.id == id)
                        });
                        let fraction = match (row, self.rows.len()) {
                            (Some(row), len) if len > 0 => (row + 1) as f32 / len as f32,
                            _ => 0.5,
                        };
                        let x = if outgoing { viewport.0 - 96.0 } else { viewport.0 * 0.55 };
                        (x, viewport.1 * fraction.clamp(0.15, 0.85))
                    }
                };
                msgmenu::menu_anchor_origin(point, outgoing, (240.0, height), viewport)
            }
            MenuKind::RowChat(id) => {
                let point = match self.row_menu_point {
                    Some((anchor_id, x, y)) if anchor_id == id => (x, y),
                    _ => (120.0, 240.0),
                };
                rowmenu::row_menu_origin(point, (self.menu_width, height), viewport)
            }
            MenuKind::RowLabels(_) => {
                // Anchored where the row menu's list row
                // stood: the pick stashed the point in
                // row_menu_point before opening.
                let point = self.row_menu_point.map_or((120.0, 240.0), |(_, x, y)| (x, y));
                rowmenu::checklist_origin(point, (self.menu_width, height), viewport)
            }
        };
        self.menu_origin = if matches!(kind, MenuKind::RowLabels(_)) {
            // The checklist clamp already ran at the egui
            // margins; the generic 8 pt clamp would undo
            // its right less 32.
            (x, y)
        } else {
            primitives::clamp_origin(x, y, self.menu_width, height, viewport, 8.0)
        };
        if matches!(kind, MenuKind::RowLabels(_)) {
            self.checklist_scroll.set_offset(gpui::Point::default());
        }
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("shell-menu".to_owned());
        self.menu = Some(kind);
        self.menu_snapshot = Some((kind, items, rows, row_rows, label_ids));
        self.mute_flyout = None;
        self.flyout_state.close();
        self.flyout_focused = false;
        self.strip_highlight = None;
        self.menu_state.open_pointer();
        self.context_menu_state.open_at(self.menu_origin.0, self.menu_origin.1);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn close_menu(&mut self) {
        if self.menu.is_some() {
            self.focus_stop = restored_focus(self.focus_return.take(), self.focus_stop.take());
        }
        self.menu = None;
        self.menu_snapshot = None;
        self.strip_highlight = None;
        self.mute_flyout = None;
        self.flyout_state.close();
        self.flyout_focused = false;
        self.menu_state.close();
        self.context_menu_state.close();
    }

    /// Whether any label carries this chat, the row
    /// menu's Add to list / Change list wording.
    fn chat_has_list(&self, id: ChatId) -> bool {
        self.backend.labels().iter().any(|label| label.chat_ids.contains(&id))
    }

    /// Open one chat's row menu at a window point. While
    /// Select chats stands no menu opens. A right-click
    /// on another row while the menu stands closes it
    /// instead of re-anchoring in one gesture, the named
    /// PARITY deviation: the dismissal catcher owns that
    /// click.
    fn open_row_menu(&mut self, id: ChatId, x: f32, y: f32, cx: &mut Context<Self>) {
        // A channel carries no row menu: it lives in the
        // Channels list, never the chat list.
        if self.chat_selection.is_some()
            || self.model().chat(id).is_none_or(|chat| chat.is_channel())
        {
            return;
        }
        self.row_menu_point = Some((id, x, y));
        self.open_menu(MenuKind::RowChat(id), cx);
    }

    /// Open the mute flyout beside the standing row menu,
    /// optionally taking keyboard focus into it.
    fn open_mute_flyout(&mut self, id: ChatId, focus: bool, cx: &mut Context<Self>) {
        self.mute_flyout = Some(id);
        self.flyout_focused = focus;
        if focus {
            let items = self.mute_flyout_items();
            self.flyout_state.open_first(&items);
        } else {
            self.flyout_state.open_pointer();
        }
        cx.notify();
    }

    fn close_mute_flyout(&mut self) {
        self.mute_flyout = None;
        self.flyout_state.close();
        self.flyout_focused = false;
    }

    fn mute_flyout_items(&self) -> Vec<MenuItem> {
        MuteChoice::ALL
            .iter()
            .map(|choice| {
                MenuItem::new(i18n::t(choice.label_key(), self.locale))
                    .with_icon(crate::icons::Icon::BellOff)
            })
            .collect()
    }

    /// Hover over a row-menu row: the Mute row opens its
    /// flyout, a sibling row drops it, the native submenu
    /// rule. Hover inside the flyout washes its row.
    /// The native log out confirm, worded as the egui
    /// shell words it; the confirm button is the accent
    /// primary, not danger, because nothing is deleted,
    /// only this linked session ends. Shared by the
    /// account menu and the list kebab.
    fn confirm_log_out(&mut self, cx: &mut Context<Self>) {
        if self.backend.can_log_out() {
            let title = self.label("account.log_out_title", "Log out?");
            let body = self.label("account.log_out_body", "Do you want to log out?");
            let label = self.label("account.log_out", "Log out");
            self.open_confirm(title, body, label, false, ConfirmAction::LogOut, cx);
        } else {
            self.unavailable("Log out", cx);
        }
    }

    fn on_menu_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(MenuKind::RowChat(id)) = self.menu else { return };
        self.menu_state.highlighted = Some(index);
        let rows =
            self.menu_snapshot.as_ref().map_or_else(Vec::new, |(_, _, _, rows, _)| rows.clone());
        match rows.get(index) {
            Some(RowMenuRow::Mute) => {
                if self.mute_flyout != Some(id) {
                    self.open_mute_flyout(id, false, cx);
                } else {
                    cx.notify();
                }
            }
            _ => {
                if self.mute_flyout.is_some() {
                    self.close_mute_flyout();
                }
                cx.notify();
            }
        }
    }

    fn on_flyout_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        self.flyout_state.highlighted = Some(index);
        cx.notify();
    }

    /// Hover over a checklist or kebab row: the one
    /// highlight follows the pointer, so the hover wash
    /// and the keyboard row never stand apart, the egui
    /// menu row rule.
    fn on_menu_row_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.menu_state.highlighted != Some(index) {
            self.menu_state.highlighted = Some(index);
            cx.notify();
        }
    }

    fn on_menu_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(kind) = self.menu else { return };
        // The label checklist stays open across toggles:
        // each pick applies at once through the port and
        // the rows repaint from the standing associations,
        // the egui picker rule. Only an outside click or
        // Escape dismisses it.
        if let MenuKind::RowLabels(id) = kind {
            let label_ids =
                self.menu_snapshot.as_ref().map_or_else(Vec::new, |(_, _, _, _, ids)| ids.clone());
            let Some(label_id) = label_ids.get(index).cloned() else { return };
            let labeled = self
                .backend
                .labels()
                .iter()
                .find(|label| label.id == label_id)
                .is_some_and(|label| label.chat_ids.contains(&id));
            match self.backend.set_chat_label(&label_id, id, !labeled) {
                Ok(()) => {
                    self.drain_backend_events();
                    // Repaint the checklist from the new
                    // associations without moving its
                    // anchor or dropping the highlight.
                    let highlighted = self.menu_state.highlighted;
                    let items = self.menu_items(kind);
                    if let Some((_, snapshot_items, _, _, _)) = &mut self.menu_snapshot {
                        *snapshot_items = items;
                    }
                    self.menu_state.highlighted = highlighted;
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            }
            return;
        }
        let items = self.menu_items(kind);
        let snapshot_rows =
            self.menu_snapshot.as_ref().map_or_else(Vec::new, |(_, _, rows, _, _)| rows.clone());
        let snapshot_row_rows =
            self.menu_snapshot.as_ref().map_or_else(Vec::new, |(_, _, _, rows, _)| rows.clone());
        if self.menu_state.pick(&items, index).is_none() {
            return;
        }
        // The Mute row opens its flyout instead of
        // closing: the menu stands, the flyout takes
        // keyboard focus, the native submenu step.
        if let (MenuKind::RowChat(id), Some(RowMenuRow::Mute)) =
            (kind, snapshot_row_rows.get(index).copied())
        {
            self.menu_state.open_pointer();
            self.open_mute_flyout(id, true, cx);
            return;
        }
        let menu_origin = self.menu_origin;
        let menu_width = self.menu_width;
        self.close_menu();
        match (kind, index) {
            (MenuKind::ListKebab, index) => {
                match self.kebab_rows.get(index).copied() {
                    Some(KebabRow::NewGroup) => {
                        self.open_new_chat(new_chat::NewChatPage::GroupParticipants, cx)
                    }
                    Some(KebabRow::Starred) => {
                        self.open_search_page(search::SearchPage::Starred, cx)
                    }
                    Some(KebabRow::Labels) => self.open_search_page(search::SearchPage::Labels, cx),
                    Some(KebabRow::SelectChats) => {
                        // Select chats enters the
                        // multi-select mode with an empty
                        // selection, the egui kebab door;
                        // the row menu carries no such row,
                        // exactly as native.
                        self.chat_selection = Some(ChatSelection::new());
                        // Focus lands on the row list, so
                        // the keyboard walk toggles rows
                        // with Enter at once.
                        self.focus_stop = Some(chat_list::FOCUS_LIST.to_owned());
                        cx.notify();
                    }
                    Some(KebabRow::LogOut) => self.confirm_log_out(cx),
                    Some(KebabRow::BusinessTools) => {
                        // The tools entry always stands on
                        // the own business, never a browsed
                        // chat's catalog.
                        self.business_browse_chat = None;
                        self.business_state.page = business::BusinessPage::Tools;
                        self.go(Destination::Business, cx);
                    }
                    Some(KebabRow::Media) => {
                        self.gallery_state = GalleryState::global();
                        self.go(Destination::Surface(Surface::Media), cx);
                    }
                    Some(KebabRow::Shortcuts) => self.open_dialog(DialogKind::Shortcuts, cx),
                    Some(KebabRow::Settings) => {
                        self.go(Destination::Surface(Surface::Settings), cx)
                    }
                    Some(KebabRow::LinkedDevices) => self.go(Destination::Connect, cx),
                    Some(KebabRow::About) => self.go(Destination::Surface(Surface::About), cx),
                    Some(KebabRow::Separator) | None => {}
                }
            }
            (MenuKind::ConversationMore, 0) => self.toggle_drawer(cx),
            (MenuKind::ConversationMore, 1) => self.open_in_chat_search(cx),
            (MenuKind::ConversationMore, 2) => self.toggle_mute_open(cx),
            (MenuKind::ConversationMore, 4) => self.confirm_open_chat(ConfirmAction::ClearChat, cx),
            (MenuKind::ConversationMore, 5) => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.is_group());
                if group {
                    self.confirm_open_chat(ConfirmAction::ExitGroup, cx);
                } else {
                    self.confirm_open_chat(ConfirmAction::BlockChat, cx);
                }
            }
            (MenuKind::Message(id), index) => {
                // The snapshot row at this index, exactly
                // as painted, never a recomputed row set.
                if let Some(row) = snapshot_rows.get(index).copied() {
                    self.on_message_menu_row(id, row, cx);
                }
            }
            (MenuKind::RowChat(id), index) => {
                if let Some(row) = snapshot_row_rows.get(index).copied() {
                    self.on_row_menu_row(id, row, menu_origin, menu_width, index, cx);
                }
            }
            _ => {}
        }
    }

    /// One row-menu pick, run after the menu closed.
    /// Every row settles through the port (dispatch first,
    /// optimistic flip, rollback on the failure event
    /// inside the adapter) or a confirm that does; a
    /// refusal toasts its words. No success toast speaks
    /// for archive, mute, pin, mark, favorite or block:
    /// the flip is the feedback, the egui rule.
    fn on_row_menu_row(
        &mut self,
        id: ChatId,
        row: RowMenuRow,
        menu_origin: (f32, f32),
        menu_width: f32,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        // The chat may have left the roster under the
        // open menu; a pick for a gone chat dispatches
        // nothing.
        if self.model().chat(id).is_none() {
            return;
        }
        let result = match row {
            RowMenuRow::SetArchived(archived) => {
                let result = self.backend.set_archived(id, archived);
                if result.is_ok() && archived && self.open_chat == Some(id) {
                    // Archiving the open chat closes the
                    // pane, the native move.
                    self.open_chat = None;
                    self.platform.drawer_open = false;
                    self.mobile_page = MobilePage::Panel;
                }
                result
            }
            RowMenuRow::Mute => return,
            RowMenuRow::Unmute => self.backend.set_muted(id, false),
            RowMenuRow::SetPinned(pinned) => self.backend.set_pinned(id, pinned),
            RowMenuRow::MarkUnread => self.backend.mark_unread(id),
            RowMenuRow::MarkRead => self.backend.mark_read(id),
            RowMenuRow::SetFavorite(favorite) => self.backend.set_favorite(id, favorite),
            RowMenuRow::List => {
                // The checklist hangs from the list row's
                // right edge, the egui anchor.
                self.row_menu_point = Some((
                    id,
                    menu_origin.0 + menu_width + 4.0,
                    menu_origin.1
                        + primitives::CONTEXT_PAD_Y
                        + index as f32 * primitives::CONTEXT_ROW_H,
                ));
                self.open_menu(MenuKind::RowLabels(id), cx);
                return;
            }
            RowMenuRow::SetBlocked(blocked) => self.backend.set_blocked(id, blocked),
            RowMenuRow::ClearChat => {
                self.confirm_chat(id, ConfirmAction::ClearChat, cx);
                return;
            }
            RowMenuRow::DeleteChat => {
                self.confirm_chat(id, ConfirmAction::DeleteChat, cx);
                return;
            }
        };
        match result {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// One mute-flyout pick: the duration settles through
    /// the port and both menu surfaces close.
    fn on_mute_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(id) = self.mute_flyout else { return };
        let Some(choice) = MuteChoice::ALL.get(index).copied() else { return };
        self.close_menu();
        if self.model().chat(id).is_none() {
            return;
        }
        match self.backend.mute_chat_for(id, choice) {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    fn message_body(&self, id: MessageId) -> Option<String> {
        let chat_id = self.open_chat?;
        self.model()
            .messages_for(chat_id)
            .iter()
            .find(|message| message.id == id)
            .map(|message| message.body.clone())
    }

    /// A retry gesture against the standing lists: ask
    /// the backend for fresh channel, community and
    /// profile data and repaint from whatever lands. The
    /// demo backend answers from its standing data.
    fn refresh_lists(&mut self, cx: &mut Context<Self>) {
        match self.backend.request_lists() {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => {
                self.toast(ToastKind::Info, error.to_string(), None, cx);
            }
        }
    }

    fn unavailable(&mut self, what: &str, cx: &mut Context<Self>) {
        self.toast(ToastKind::Info, format!("{what} is not available in this build yet"), None, cx);
    }

    fn open_dialog(&mut self, kind: DialogKind, cx: &mut Context<Self>) {
        self.close_menu();
        // The clear dialog's keep-starred checkbox is a
        // third trap stop between cancel and confirm.
        self.dialog_state.focus_count =
            if matches!(kind, DialogKind::Confirm { action: ConfirmAction::ClearChat(_), .. }) {
                3
            } else {
                2
            };
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("shell-dialog".to_owned());
        self.dialog = Some(kind);
        self.dialog_state.open();
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Close the standing dialog and hand keyboard focus
    /// back to the stop that held it when the dialog
    /// opened, the egui modal rule. Every exit runs
    /// through here (Cancel, Confirm, backdrop, Escape,
    /// the shortcuts close), so no path strands focus on
    /// the dead dialog stop. Returns the dialog that
    /// stood, for the confirm dispatch.
    fn close_dialog(&mut self) -> Option<DialogKind> {
        let kind = self.dialog.take()?;
        self.dialog_state.close();
        self.focus_stop = restored_focus(self.focus_return.take(), self.focus_stop.take());
        Some(kind)
    }

    fn open_confirm(
        &mut self,
        title: &str,
        body: &str,
        confirm_label: &str,
        danger: bool,
        action: ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        self.open_dialog(
            DialogKind::Confirm {
                title: title.to_owned(),
                body: body.to_owned(),
                confirm_label: confirm_label.to_owned(),
                danger,
                action,
            },
            cx,
        );
    }

    /// Confirm dialog for a chat-scoped danger action, worded
    /// with the chat's real name.
    fn confirm_open_chat(&mut self, make: fn(ChatId) -> ConfirmAction, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        self.confirm_chat(id, make, cx);
    }

    /// Confirm dialog for one chat-scoped danger action,
    /// worded with the chat's real name. Clear and delete
    /// carry the native wording the egui modal carries:
    /// a title alone, no invented body, and the clear
    /// dialog's keep-starred checkbox.
    fn confirm_chat(
        &mut self,
        id: ChatId,
        make: fn(ChatId) -> ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.model().chat(id) else {
            return;
        };
        let name = chat.name.clone();
        let action = make(id);
        // Clear and delete never name a channel, however
        // the confirm was reached.
        if chat.is_channel()
            && matches!(action, ConfirmAction::ClearChat(_) | ConfirmAction::DeleteChat(_))
        {
            return;
        }
        let (title, body, label) = match action {
            ConfirmAction::ClearChat(_) => (
                i18n::t("chat.clear_title", self.locale).to_owned(),
                String::new(),
                i18n::t("chat.clear_confirm", self.locale),
            ),
            ConfirmAction::BlockChat(_) => (
                format!("Block {name}?"),
                "Blocked contacts will no longer be able to call or message you.".to_owned(),
                "Block",
            ),
            ConfirmAction::ReportChat(_) => (
                format!("Report {name}?"),
                "The last messages from this chat will be forwarded for review.".to_owned(),
                "Report",
            ),
            ConfirmAction::DeleteChat(_) => (
                i18n::tf("chat.delete_title", self.locale, &[("name", &name)]),
                String::new(),
                i18n::t("common.delete", self.locale),
            ),
            ConfirmAction::ExitGroup(_) => (
                format!("Exit {name}?"),
                "You will no longer receive messages from this group.".to_owned(),
                "Exit",
            ),
            ConfirmAction::ReportMessage(_) => {
                unreachable!("report message confirm has its own path")
            }
            ConfirmAction::CancelEvent(..) => {
                unreachable!("cancel event confirm has its own path")
            }
            ConfirmAction::DeleteBusiness => {
                unreachable!("business confirm has its own path")
            }
            ConfirmAction::RemoveGroupMember => {
                unreachable!("member removal confirm has its own path")
            }
            ConfirmAction::RemoveGroupPhoto(_) => {
                unreachable!("group photo confirm has its own path")
            }
            ConfirmAction::ReportToAdmins(_) => {
                unreachable!("report to admins confirm has its own path")
            }
            ConfirmAction::ArchiveAllChats
            | ConfirmAction::ClearAllChats
            | ConfirmAction::DeleteAllChats => {
                unreachable!("all-chats confirm has its own path")
            }
            ConfirmAction::ClearVideoCache
            | ConfirmAction::ClearDownloads
            | ConfirmAction::ClearChatMedia => {
                unreachable!("storage confirm has its own path")
            }
            ConfirmAction::LogOut => {
                unreachable!("log out confirm has its own path")
            }
        };
        self.open_confirm(&title, &body, label, true, action, cx);
    }

    fn on_dialog_action(&mut self, action: DialogAction, cx: &mut Context<Self>) {
        match action {
            DialogAction::ToggleCheckbox => {
                self.clear_keep_starred = !self.clear_keep_starred;
                // Focus follows the click: the ring, the
                // next Enter and the next Tab stand on
                // the checkbox just touched.
                self.dialog_state.focus_click(1);
                cx.notify();
            }
            DialogAction::Cancel => {
                self.close_dialog();
                cx.notify();
            }
            DialogAction::Confirm => {
                let kind = self.close_dialog();
                if let Some(DialogKind::Confirm { action, .. }) = kind {
                    self.run_confirm(action, cx);
                }
                cx.notify();
            }
        }
    }

    fn run_confirm(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        match action {
            ConfirmAction::ReportMessage(id) => match self.backend.report_message(id) {
                // The accepted report names itself through
                // the drain's notice; a refusal speaks its
                // own words here.
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            ConfirmAction::BlockChat(id) => {
                // The flip is the feedback, the egui rule:
                // no success toast speaks for a write the
                // server has not agreed to, and a failure
                // rolls the row back with its own notice.
                let blocked = self.model().chat(id).is_some_and(|chat| chat.blocked);
                match self.backend.set_blocked(id, !blocked) {
                    Ok(()) => {
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            ConfirmAction::ClearChat(id) => {
                // The dialog's keep-starred choice rides
                // the dispatch, the egui modal rule. The
                // toast names the dispatch; the stream
                // empties when the backend confirms.
                match self.backend.clear_chat(id, self.clear_keep_starred) {
                    Ok(()) => {
                        self.pending_busy.arm_clear(id);
                        // Busy until the confirming or
                        // failure report, the egui notice;
                        // raised before the drain so an
                        // immediate report retires it.
                        self.toast(
                            ToastKind::Busy,
                            i18n::t("notice.clearing_chat", self.locale),
                            None,
                            cx,
                        );
                        self.drain_backend_events();
                        if Some(id) == self.open_chat {
                            self.refresh_rows(RowsRefresh::Reset);
                        }
                    }
                    Err(error) => {
                        self.toast(ToastKind::Info, error.to_string(), None, cx);
                    }
                }
            }
            ConfirmAction::ReportChat(id) => match self.backend.report_chat(id) {
                // The accepted report names itself through
                // the drain's notice; a refusal speaks its
                // own words here.
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            ConfirmAction::ReportToAdmins(message_id) => {
                if let Some(chat_id) = self.open_chat {
                    match self.backend.report_message_to_admins(chat_id, message_id) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                    }
                }
            }
            ConfirmAction::DeleteChat(id) => match self.backend.delete_chat(id) {
                Ok(()) => {
                    self.pending_busy.arm_deletes([id]);
                    self.toast(
                        ToastKind::Busy,
                        i18n::t("notice.deleting_chat", self.locale),
                        None,
                        cx,
                    );
                    self.drain_backend_events();
                    self.refresh_rows(RowsRefresh::Reset);
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
            ConfirmAction::ClearVideoCache => self.run_clear_storage(StorageClear::VideoCache, cx),
            ConfirmAction::ClearDownloads => self.run_clear_storage(StorageClear::Downloads, cx),
            ConfirmAction::ClearChatMedia => {
                if let Some((user_part, name)) = self.storage_clear_chat.take() {
                    match self.backend.clear_chat_media(&user_part) {
                        Ok(files) => {
                            self.storage_report = self.backend.storage_report();
                            self.toast(
                                ToastKind::Info,
                                format!("Cleared {files} media files from {name}"),
                                None,
                                cx,
                            );
                        }
                        Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                    }
                }
            }
            ConfirmAction::CancelEvent(chat_id, id) => {
                // Bound to its chat: a confirm answered
                // after a chat switch cancels nothing,
                // the egui binding.
                if self.open_chat == Some(chat_id) {
                    if let Some(fields) = self
                        .open_message(id)
                        .and_then(|message| message.event)
                        .map(|event| event_fields_of(&event))
                    {
                        match self.backend.edit_event(id, &fields, true) {
                            Ok(()) => {
                                self.drain_backend_events();
                                self.refresh_rows(RowsRefresh::Remeasure);
                                cx.notify();
                            }
                            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                        }
                    }
                }
            }
            ConfirmAction::ArchiveAllChats => self.run_all_chats(AllChats::Archive, cx),
            ConfirmAction::ClearAllChats => self.run_all_chats(AllChats::Clear, cx),
            ConfirmAction::DeleteAllChats => self.run_all_chats(AllChats::Delete, cx),
            ConfirmAction::DeleteBusiness => self.run_business_delete(cx),
            ConfirmAction::RemoveGroupMember => {
                if let Some((chat_id, address, _name)) = self.group_remove_member.take() {
                    match self.backend.remove_group_member(chat_id, &address) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                    }
                }
            }
            ConfirmAction::RemoveGroupPhoto(id) => match self.backend.remove_group_picture(id) {
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            ConfirmAction::LogOut => match self.backend.log_out() {
                Ok(()) => {
                    // The log out plays out on the connect
                    // screen: its status line names the
                    // in-flight state, then the logged-out
                    // state once the backend answers. The
                    // teardown (link inbox, queue, platform
                    // machines) waits for that answer, so a
                    // deregistration failure the backend
                    // reports is shown before anything is
                    // dropped.
                    self.account_open = false;
                    self.platform.connect.logging_out();
                    self.destination = Destination::Connect;
                    cx.notify();
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
            ConfirmAction::ExitGroup(id) => match self.backend.leave_group(id) {
                Ok(()) => {
                    self.drain_backend_events();
                    self.toast(ToastKind::Info, "You exited the group", None, cx);
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
        }
    }

    /// The settings chat-history confirm: worded for the
    /// whole list, with the standing count, before any
    /// chat is touched. An empty scope says so instead
    /// of opening a dialog that would do nothing.
    fn confirm_all_chats(&mut self, kind: AllChats, cx: &mut Context<Self>) {
        let count = self.all_chats_scope(kind).len();
        if count == 0 {
            let what = match kind {
                AllChats::Archive => "No chats to archive",
                AllChats::Clear => "No chats to clear",
                AllChats::Delete => "No chats to delete",
            };
            self.toast(ToastKind::Info, what, None, cx);
            return;
        }
        let (title, body, label, danger, action) = match kind {
            AllChats::Archive => (
                "Archive all chats?".to_owned(),
                format!("{count} chats will move to Archived. You can unarchive them at any time."),
                "Archive all",
                false,
                ConfirmAction::ArchiveAllChats,
            ),
            AllChats::Clear => (
                "Clear all chats?".to_owned(),
                format!(
                    "All messages in {count} chats will be cleared. The chats stay in your list."
                ),
                "Clear all",
                true,
                ConfirmAction::ClearAllChats,
            ),
            AllChats::Delete => (
                "Delete all chats?".to_owned(),
                format!("{count} chats will be deleted from your chat list."),
                "Delete all",
                true,
                ConfirmAction::DeleteAllChats,
            ),
        };
        self.open_confirm(&title, &body, label, danger, action, cx);
    }

    /// The chats one all-chats action covers, read fresh
    /// from the port: archiving covers the unarchived
    /// list, clearing and deleting cover archived chats
    /// too, so nothing hides from the danger rows.
    fn all_chats_scope(&self, kind: AllChats) -> Vec<ChatId> {
        // A channel rides no all-chats sweep, archived
        // in its state folder included.
        let unarchived: Vec<ChatId> = self
            .backend
            .chats(ChatFilter::All, "")
            .into_iter()
            .filter(|chat| !chat.is_channel())
            .map(|chat| chat.id)
            .collect();
        let archived: Vec<ChatId> = self
            .backend
            .chats(ChatFilter::Archived, "")
            .into_iter()
            .filter(|chat| !chat.is_channel())
            .map(|chat| chat.id)
            .collect();
        all_chats_ids(&unarchived, &archived, kind)
    }

    /// Runs a confirmed media-folder clear, then
    /// re-measures so the page paints what stands now,
    /// not what stood before the confirm.
    fn run_clear_storage(&mut self, target: StorageClear, cx: &mut Context<Self>) {
        match self.backend.clear_storage(target) {
            Ok(outcome) => {
                self.storage_report = self.backend.storage_report();
                let what = match target {
                    StorageClear::VideoCache => "cached videos",
                    StorageClear::Downloads => "downloads",
                };
                let freed = settings_deep::format_bytes(outcome.bytes);
                let text = if outcome.failed == 0 {
                    format!("Cleared {} {what} ({freed})", outcome.files)
                } else {
                    format!(
                        "Cleared {} {what} ({freed}); {} could not be removed",
                        outcome.files, outcome.failed
                    )
                };
                self.toast(ToastKind::Info, text, None, cx);
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
        cx.notify();
    }

    /// The storage clear confirms, worded with the
    /// measured size and what the clear can and cannot
    /// take. An empty folder says so instead of opening
    /// a dialog that would do nothing.
    fn confirm_clear_storage(&mut self, target: StorageClear, cx: &mut Context<Self>) {
        let Some(report) = &self.storage_report else {
            self.unavailable("Manage storage", cx);
            return;
        };
        let (bytes, title, body, label, action) = match target {
            StorageClear::VideoCache => (
                report.video_cache_bytes,
                "Clear cached videos?",
                "Videos you played download again when you play them. Saved downloads and \
                 messages stay."
                    .to_owned(),
                "Clear",
                ConfirmAction::ClearVideoCache,
            ),
            StorageClear::Downloads => (
                report.downloads_bytes,
                "Clear downloads?",
                "Media you saved from chats is deleted from this device, including media \
                 saved from other accounts here. The messages stay in their chats."
                    .to_owned(),
                "Clear",
                ConfirmAction::ClearDownloads,
            ),
        };
        if bytes == 0 {
            self.toast(ToastKind::Info, "Nothing to clear", None, cx);
            return;
        }
        let body = format!("{} will be freed. {body}", settings_deep::format_bytes(bytes));
        self.open_confirm(title, &body, label, true, action, cx);
    }

    /// Runs a confirmed all-chats action through the
    /// per-chat port verbs, one dispatch per chat, the
    /// same transitions the single-chat rows make. The
    /// toast counts what the port accepted and names
    /// refusals plainly; a live clear or delete still
    /// settles on its backend confirmation event, so
    /// the wording claims the dispatch, not the erasure.
    fn run_all_chats(&mut self, kind: AllChats, cx: &mut Context<Self>) {
        let ids = self.all_chats_scope(kind);
        let total = ids.len();
        let mut accepted = 0usize;
        let mut accepted_ids: Vec<ChatId> = Vec::new();
        let mut first_error: Option<String> = None;
        for id in ids {
            let result = match kind {
                AllChats::Archive => self.backend.set_archived(id, true),
                AllChats::Clear => self.backend.clear_chat(id, false),
                AllChats::Delete => self.backend.delete_chat(id),
            };
            match result {
                Ok(()) => {
                    accepted += 1;
                    accepted_ids.push(id);
                }
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error.to_string());
                    }
                }
            }
        }
        // The sweep's clears and deletes are this
        // shell's own pending work: their reports retire
        // the busy notice by identity, never a stranger's.
        match kind {
            AllChats::Clear => self.pending_busy.arm_clears(accepted_ids),
            AllChats::Delete => self.pending_busy.arm_deletes(accepted_ids),
            AllChats::Archive => {}
        }
        self.drain_backend_events();
        self.refresh_rows(RowsRefresh::Reset);
        let verb = match kind {
            AllChats::Archive => "Archiving",
            AllChats::Clear => "Clearing",
            AllChats::Delete => "Deleting",
        };
        let text = if accepted == total {
            format!("{verb} {total} chats")
        } else if let Some(error) = first_error {
            format!("{verb} {accepted} of {total} chats; {error}")
        } else {
            format!("{verb} {accepted} of {total} chats")
        };
        self.toast(ToastKind::Info, text, None, cx);
        cx.notify();
    }

    // -- module action handlers ---------------------------------------------
    // Plain function pointers, matching each module's handler
    // contract; ownership of every mutation stays here.

    fn on_chat_list_action(&mut self, action: ChatListAction, cx: &mut Context<Self>) {
        match action {
            ChatListAction::OpenChat(id) => {
                self.chat_list_state.focused = Some(id);
                self.focus_stop = Some("chat-list".to_owned());
                self.activate_chat(id, cx);
            }
            ChatListAction::SelectFilter(filter) => {
                self.filter = filter;
                self.view.set_filter(filter);
                self.prune_selection();
                cx.notify();
            }
            ChatListAction::OpenArchived => self.open_search_page(search::SearchPage::Archived, cx),
            ChatListAction::NewChat => self.open_new_chat(new_chat::NewChatPage::Picker, cx),
            ChatListAction::OpenMenu => {
                // Focus records the kebab itself, so the
                // menu close hands focus back to it.
                self.focus_stop = Some(chat_list::FOCUS_KEBAB.to_owned());
                self.open_menu(MenuKind::ListKebab, cx);
            }
            ChatListAction::FocusSearch => {
                self.search_text = self.search_query.clone();
                self.text_target = TextTarget::ChatSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ChatListAction::ClearSearch => {
                self.search_text.clear();
                self.search_query.clear();
                self.view.clear_search();
                self.prune_selection();
                cx.notify();
            }
            ChatListAction::RowMenu(id, x, y) => self.open_row_menu(id, x, y, cx),
            ChatListAction::HoverRow(id) => {
                if self.chat_list_state.hovered != id {
                    self.chat_list_state.hovered = id;
                    cx.notify();
                }
            }
            ChatListAction::ToggleSelect(id) => {
                if self.model().chat(id).is_some_and(|chat| chat.is_channel()) {
                    return;
                }
                self.chat_list_state.focused = Some(id);
                self.focus_stop = Some("chat-list".to_owned());
                if let Some(selection) = &mut self.chat_selection {
                    selection.toggle(id);
                    cx.notify();
                }
            }
            ChatListAction::SelectionClose => {
                self.chat_selection = None;
                self.focus_stop = Some(chat_list::FOCUS_LIST.to_owned());
                cx.notify();
            }
            ChatListAction::SelectionBulk(action) => {
                self.focus_stop = Some(chat_list::bulk_focus_stop(action).to_owned());
                self.run_bulk(action, cx);
            }
        }
    }

    /// One selection-bar bulk pick, settled chat by chat
    /// through the same per-chat port verbs the row menu
    /// uses, in roster order. Delete arms on the first
    /// click and fires on the second; every other action
    /// leaves the mode once dispatched. A refusal names
    /// itself and the rest still dispatch, the all-chats
    /// sweep's accounting.
    fn run_bulk(&mut self, action: BulkAction, cx: &mut Context<Self>) {
        // Prune at the bulk door too: a bulk action never
        // reaches a chat the user can no longer see
        // picked, the egui select rule.
        self.prune_selection();
        let Some(selection) = self.chat_selection.clone() else { return };
        if selection.count() == 0 {
            // The bulk buttons leave with the last pick;
            // focus stands on the bar's close, never a
            // button that no longer paints.
            self.focus_stop = Some(chat_list::FOCUS_SELECTION_CLOSE.to_owned());
            cx.notify();
            return;
        }
        if action == BulkAction::Delete && !selection.delete_armed() {
            if let Some(selection) = &mut self.chat_selection {
                selection.arm_delete();
            }
            cx.notify();
            return;
        }
        let plan = rowmenu::bulk_plan(action, &selection, self.model().chats());
        let mut first_error: Option<String> = None;
        let mut accepted_ids: Vec<ChatId> = Vec::new();
        for id in plan.ids {
            let result = match action {
                BulkAction::Archive => self.backend.set_archived(id, plan.archive_target),
                BulkAction::Mute => self.backend.mute_chat_for(id, MuteChoice::Always),
                BulkAction::MarkRead => self.backend.mark_read(id),
                BulkAction::Delete => self.backend.delete_chat(id),
            };
            let accepted = result.is_ok();
            match result {
                Ok(()) => accepted_ids.push(id),
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error.to_string());
                    }
                }
            }
            // Dispatch first: only an accepted archive
            // closes the open pane, the single row's rule.
            // A refused dispatch leaves the pane standing.
            if rowmenu::bulk_archive_closes_pane(
                action,
                plan.archive_target,
                self.open_chat,
                id,
                accepted,
            ) {
                self.open_chat = None;
                self.platform.drawer_open = false;
                self.mobile_page = MobilePage::Panel;
            }
        }
        self.chat_selection = None;
        self.focus_stop = Some(chat_list::FOCUS_LIST.to_owned());
        if action == BulkAction::Delete {
            self.pending_busy.arm_deletes(accepted_ids);
            // The busy notice stands until the deleting
            // reports land, the egui per-chat rule; raised
            // before the drain so an immediate confirming
            // report retires it instead of stranding it.
            self.toast(ToastKind::Busy, i18n::t("notice.deleting_chat", self.locale), None, cx);
        }
        self.drain_backend_events();
        if action == BulkAction::Delete {
            self.refresh_rows(RowsRefresh::Reset);
        }
        if let Some(error) = first_error {
            self.toast(ToastKind::Info, error, None, cx);
        }
        cx.notify();
    }

    /// The overlays standing over the chat list right
    /// now, for the keyboard gates that must not fire
    /// a list control behind one of them.
    fn chat_list_overlay(&self) -> ChatListOverlay {
        ChatListOverlay {
            attach: self.attach_state.open,
            gallery_viewer: self.gallery_state.viewer.is_some(),
            media_picker: self.media_overlay.is_some(),
            camera: self.camera_capture.is_some(),
            account_menu: self.account_open,
            bug_center: self.bug_open,
            update_dialog: self.update_dialog_open,
            emoji_panel: self.emoji_open || self.channels_emoji_open,
            active_call: self.calls_state.active.is_some(),
            status_overlay: self.status_state.overlay_open(),
            about_dialog: self.profile_editor.about_dialog.is_some(),
            channels_sheet: self.channels_state.sheet != channels::Sheet::None,
        }
    }

    /// The deferred overlay stack as it stands right
    /// now, for the Escape peel and the early key
    /// handlers that must answer only while their own
    /// layer stands on top of it.
    fn escape_stack(&self) -> EscapeStack {
        EscapeStack {
            about_dialog: self.profile_editor.about_dialog.is_some(),
            reaction_picker: self.reaction_picker.is_some(),
            msg_choice: self.msg_choice.is_some(),
            dialog: self.dialog.is_some(),
            update_dialog: self.update_dialog_open,
            bug_center: self.bug_open,
            camera: self.camera_capture.is_some(),
            media_picker: self.media_overlay.is_some(),
            active_call: self.calls_state.active.is_some(),
            channels_sheet: self.channels_state.sheet != channels::Sheet::None,
            status_overlay: self.status_state.overlay_open(),
            menu: self.menu.is_some(),
            account_menu: self.account_open,
            attach_menu: self.attach_state.open,
            channels_emoji: self.channels_emoji_open,
            emoji_panel: self.emoji_open,
        }
    }

    /// Narrow the standing selection to the chats the
    /// list currently shows, so a chat that left the
    /// roster or the visible list leaves the selection
    /// with it and the bar's count never names a chat it
    /// cannot act on.
    fn prune_selection(&mut self) {
        if self.chat_selection.is_none() {
            return;
        }
        // A channel never stands picked, even archived
        // in its state folder: bulk reaches no channel.
        let visible: Vec<ChatId> = self
            .model()
            .visible_chats()
            .iter()
            .filter(|chat| !chat.is_channel())
            .map(|chat| chat.id)
            .collect();
        let emptied = match &mut self.chat_selection {
            Some(selection) => {
                selection.retain_visible(&visible);
                selection.count() == 0
            }
            None => false,
        };
        if emptied
            && self.focus_stop.as_deref().is_some_and(|stop| {
                chat_list::control_action(stop)
                    .is_some_and(|action| matches!(action, ChatListAction::SelectionBulk(_)))
            })
        {
            self.focus_stop = Some(chat_list::FOCUS_SELECTION_CLOSE.to_owned());
        }
    }

    /// The conversation and info header call buttons:
    /// the open chat's call through the shared start
    /// path (a group chat's call belongs to the group).
    /// With no chat open the native wording answers.
    fn start_open_chat_call(&mut self, video: bool, cx: &mut Context<Self>) {
        match self.open_chat {
            Some(chat_id) => self.start_call_to(chat_id, video, cx),
            None => self.toast(
                ToastKind::Info,
                calls::s("call.open_chat_first", self.locale).to_owned(),
                None,
                cx,
            ),
        }
    }

    fn on_conversation_action(&mut self, action: ConversationAction, cx: &mut Context<Self>) {
        match action {
            ConversationAction::OpenInfo => self.toggle_drawer(cx),
            ConversationAction::VideoCall => self.start_open_chat_call(true, cx),
            ConversationAction::VoiceCall => self.start_open_chat_call(false, cx),
            ConversationAction::Search => self.open_in_chat_search(cx),
            ConversationAction::More => self.open_menu(MenuKind::ConversationMore, cx),
            ConversationAction::Message(id) => self.open_menu(MenuKind::Message(id), cx),
            ConversationAction::MessageAnchor(id, x, y) => {
                self.menu_anchor_point = Some((id, x, y));
            }
            ConversationAction::VoicePlay(id) => self.voice_play(id, cx),
            ConversationAction::OpenVideo(id) => self.open_video(id, cx),
            ConversationAction::VoiceSpeed(id) => self.cycle_voice_speed(id, cx),
            ConversationAction::VoiceSeek(id, fraction) => self.voice_seek(id, fraction, cx),
            ConversationAction::ScrollToBottom => {
                conversation::scroll_to_bottom(&self.list_state);
                cx.notify();
            }
            ConversationAction::PollVote(id, option) => match self.backend.vote_poll(id, option) {
                Ok(()) => {
                    self.drain_backend_events();
                    self.refresh_rows(RowsRefresh::Remeasure);
                    cx.notify();
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
            ConversationAction::TogglePollVotes(id) => {
                if !self.poll_votes_open.remove(&id) {
                    self.poll_votes_open.insert(id);
                }
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            ConversationAction::EventRsvp(id, response) => {
                let guests = self
                    .open_message(id)
                    .and_then(|message| message.event)
                    .map_or(0, |event| event.my_guests);
                match self.backend.respond_event(id, response, guests) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_rows(RowsRefresh::Remeasure);
                        cx.notify();
                    }
                    Err(error) => {
                        self.toast(ToastKind::Info, error.to_string(), None, cx);
                    }
                }
            }
            ConversationAction::EventGuests(id, delta) => {
                let guests = self
                    .open_message(id)
                    .and_then(|message| message.event)
                    .map_or(0, |event| (event.my_guests + delta).max(0));
                match self.backend.respond_event(id, crate::model::EventRsvp::Going, guests) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_rows(RowsRefresh::Remeasure);
                        cx.notify();
                    }
                    Err(error) => {
                        self.toast(ToastKind::Info, error.to_string(), None, cx);
                    }
                }
            }
            ConversationAction::OpenJoinLink(id) => {
                if let Some(link) = self
                    .open_message(id)
                    .and_then(|message| message.event)
                    .map(|event| event.join_link)
                    .filter(|link| !link.trim().is_empty())
                {
                    platform::open_external_target(&link);
                }
            }
        }
    }

    fn on_info_action(&mut self, action: InfoAction, cx: &mut Context<Self>) {
        match action {
            InfoAction::Close => {
                self.platform.drawer_open = false;
                cx.notify();
            }
            InfoAction::Back => {
                self.drawer_subpage = InfoSubpage::Root;
                cx.notify();
            }
            InfoAction::OpenSubpage(page) => {
                self.drawer_subpage = page;
                if page == InfoSubpage::GroupSettings {
                    self.seed_group_drafts();
                }
                // Opening the invite page fetches the
                // link when none stands, the egui rule.
                if page == InfoSubpage::GroupReported {
                    // Opening the page fetches once; a
                    // standing list or failure paints as
                    // it stands, the egui fetch-once.
                    if let Some(id) = self.open_chat {
                        let standing = self.backend.group_info(id);
                        if standing.as_ref().is_some_and(|info| {
                            info.reported.is_none() && info.reported_error.is_none()
                        }) {
                            let _ = self.backend.request_reported_messages(id);
                            self.drain_backend_events();
                        }
                    }
                }
                if page == InfoSubpage::GroupInvite {
                    if let Some(id) = self.open_chat {
                        let standing =
                            self.backend.group_info(id).and_then(|info| info.invite_link);
                        if standing.is_none() {
                            let _ = self.backend.fetch_group_invite(id, false);
                            self.drain_backend_events();
                        }
                    }
                }
                cx.notify();
            }
            InfoAction::AudioCall => self.start_open_chat_call(false, cx),
            InfoAction::VideoCall => self.start_open_chat_call(true, cx),
            InfoAction::SearchInChat => {
                self.platform.drawer_open = false;
                self.open_in_chat_search(cx);
            }
            InfoAction::ToggleMute => self.toggle_mute_open(cx),
            InfoAction::ToggleChatLock => {
                if let Some(id) = self.open_chat {
                    let locked = self.model().chat(id).is_some_and(|chat| chat.locked);
                    self.set_chat_locked(id, !locked, cx);
                }
            }
            InfoAction::SetDisappearing(value) => {
                if let Some(id) = self.open_chat {
                    match self.backend.set_disappearing_timer(id, value.secs()) {
                        Ok(()) => {
                            self.drain_backend_events();
                            self.drawer_subpage = InfoSubpage::Root;
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                    cx.notify();
                }
            }
            InfoAction::OpenStarred(index) => {
                if let Some(row) = self.starred_row(index) {
                    self.list_state.scroll_to_reveal_item(row);
                    if self.platform.mode.is_single_pane() {
                        self.platform.drawer_open = false;
                        self.mobile_page = MobilePage::Conversation;
                    }
                    cx.notify();
                }
            }
            InfoAction::OpenGalleryItem(index) => {
                // The dock lists this chat's media newest
                // first; the gallery opens scoped to the
                // chat, on that item in the viewer.
                if let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) {
                    let (id, name) = (chat.id, chat.name.clone());
                    self.gallery_state = GalleryState::for_chat(id, name);
                    let items = self.media_items();
                    let item = items
                        .iter()
                        .filter(|item| item.chat == Some(id) && item.kind.viewable())
                        .nth(index)
                        .cloned();
                    if let Some(item) = &item {
                        self.gallery_state.open_viewer(item);
                    }
                    self.platform.drawer_open = false;
                    self.go(Destination::Surface(Surface::Media), cx);
                    // A video opened from the dock fetches
                    // and stages like one opened from its
                    // tile, never a poster waiting on a tap.
                    self.sync_conv_video(cx);
                }
            }
            InfoAction::OpenMember(index) => {
                // A member with a roster direct chat opens
                // it, the egui Message action; the self
                // row and members without a chat stand.
                if let Some(id) = self.open_chat {
                    if let Some(member) = self
                        .backend
                        .group_info(id)
                        .and_then(|info| info.members.into_iter().nth(index))
                    {
                        if let Some(chat_id) = member.chat_id.filter(|_| !member.is_self) {
                            self.platform.drawer_open = false;
                            self.activate_chat(chat_id, cx);
                            return;
                        }
                    }
                }
                cx.notify();
            }
            InfoAction::ToggleFavorite => {
                if let Some(id) = self.open_chat {
                    let favorite = self.model().chat(id).is_some_and(|chat| chat.favorite);
                    let _ = self.backend.set_favorite(id, !favorite);
                    self.drain_backend_events();
                    cx.notify();
                }
            }
            InfoAction::ClearChat => self.confirm_open_chat(ConfirmAction::ClearChat, cx),
            InfoAction::ToggleBlock => self.confirm_open_chat(ConfirmAction::BlockChat, cx),
            InfoAction::Report => self.confirm_open_chat(ConfirmAction::ReportChat, cx),
            InfoAction::DeleteChat => self.confirm_open_chat(ConfirmAction::DeleteChat, cx),
            InfoAction::ExitGroup => self.confirm_open_chat(ConfirmAction::ExitGroup, cx),
            InfoAction::FocusGroupField(field) => {
                self.text_target = TextTarget::GroupInfo(field);
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            InfoAction::SaveGroupInfo => {
                if let Some(id) = self.open_chat {
                    let subject = self.group_subject_draft.clone();
                    let description = self.group_description_draft.clone();
                    match self.backend.update_group_info(id, Some(&subject), Some(&description)) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                    }
                }
            }
            InfoAction::ChangeGroupPhoto => {
                if let Some(id) = self.open_chat {
                    self.prompt_picture(PictureTarget::GroupChange(id), cx);
                }
            }
            InfoAction::RemoveGroupPhoto => {
                if let Some(id) = self.open_chat {
                    self.open_confirm(
                        "Remove group photo?",
                        "",
                        "Remove",
                        true,
                        ConfirmAction::RemoveGroupPhoto(id),
                        cx,
                    );
                }
            }
            InfoAction::AddParticipant(index) => {
                if let Some(id) = self.open_chat {
                    if let Some(candidate) = self.group_add_candidates(id).into_iter().nth(index) {
                        let added = if self.group_share_history {
                            self.backend.add_group_participants_with_history(id, &[candidate])
                        } else {
                            self.backend.add_group_participants(id, &[candidate])
                        };
                        match added {
                            Ok(()) => {
                                self.drain_backend_events();
                                self.drawer_subpage = InfoSubpage::Root;
                                cx.notify();
                            }
                            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                        }
                    }
                }
            }
            InfoAction::ToggleMemberAdmin(index) => {
                if let Some(id) = self.open_chat {
                    if let Some(member) = self
                        .backend
                        .group_info(id)
                        .and_then(|info| info.members.into_iter().nth(index))
                    {
                        match self.backend.set_group_member_admin(
                            id,
                            &member.address,
                            !member.admin,
                        ) {
                            Ok(()) => {
                                self.drain_backend_events();
                                cx.notify();
                            }
                            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                        }
                    }
                }
            }
            InfoAction::RemoveMember(index) => {
                if let Some(id) = self.open_chat {
                    let group_name =
                        self.model().chat(id).map_or_else(String::new, |chat| chat.name.clone());
                    if let Some(member) = self
                        .backend
                        .group_info(id)
                        .and_then(|info| info.members.into_iter().nth(index))
                    {
                        let title = format!("Remove {} from {group_name}?", member.label);
                        self.group_remove_member = Some((id, member.address, member.label));
                        self.open_confirm(
                            &title,
                            "",
                            "Remove",
                            true,
                            ConfirmAction::RemoveGroupMember,
                            cx,
                        );
                    }
                }
            }
            InfoAction::FetchInviteLink => {
                self.group_write(cx, |backend, id| backend.fetch_group_invite(id, false))
            }
            InfoAction::ResetInviteLink => {
                self.group_write(cx, |backend, id| backend.fetch_group_invite(id, true))
            }
            InfoAction::CopyInviteLink => {
                if let Some(link) = self
                    .open_chat
                    .and_then(|id| self.backend.group_info(id))
                    .and_then(|info| info.invite_link)
                {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
                    self.toast(ToastKind::Info, "Invite link copied", None, cx);
                }
            }
            InfoAction::ToggleApproval => {
                let enabled = self
                    .open_chat
                    .and_then(|id| self.backend.group_info(id))
                    .and_then(|info| info.permissions.approval)
                    .unwrap_or(false);
                self.group_write(cx, |backend, id| backend.set_group_approval(id, !enabled))
            }
            InfoAction::SetAnnounce(announce) => {
                self.group_write(cx, |backend, id| backend.set_group_announce(id, announce))
            }
            InfoAction::SetLocked(locked) => {
                self.group_write(cx, |backend, id| backend.set_group_locked(id, locked))
            }
            InfoAction::SetGroupPermission(permission, enabled) => {
                let permission = match permission {
                    info_dock::GroupPermission::MemberAddAdminsOnly => {
                        crate::backend::GroupPermission::MemberAddAdminsOnly
                    }
                    info_dock::GroupPermission::MemberLinkAdminsOnly => {
                        crate::backend::GroupPermission::MemberLinkAdminsOnly
                    }
                    info_dock::GroupPermission::NoFrequentlyForwarded => {
                        crate::backend::GroupPermission::NoFrequentlyForwarded
                    }
                    info_dock::GroupPermission::AllowAdminReports => {
                        crate::backend::GroupPermission::AllowAdminReports
                    }
                    info_dock::GroupPermission::LimitSharing => {
                        crate::backend::GroupPermission::LimitSharing
                    }
                };
                self.group_write(cx, |backend, id| {
                    backend.set_group_permission(id, permission, enabled)
                })
            }
            InfoAction::ToggleMemberSearch => {
                self.group_member_search_open = !self.group_member_search_open;
                if self.group_member_search_open {
                    self.text_target = TextTarget::GroupInfo(GroupField::MemberSearch);
                    self.pending_focus = PendingFocus::Shell;
                }
                cx.notify();
            }
            InfoAction::SeeAllMembers => {
                self.group_members_expanded = true;
                cx.notify();
            }
            InfoAction::OpenMemberLabelEditor => {
                self.seed_group_drafts();
                self.group_label_open = true;
                self.text_target = TextTarget::GroupInfo(GroupField::MemberLabel);
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            InfoAction::SaveMemberLabel => {
                if let Some(id) = self.open_chat {
                    let label = self.group_label_draft.clone();
                    match self.backend.set_own_member_label(id, &label) {
                        Ok(()) => {
                            self.group_label_pending = true;
                            self.group_label_open = false;
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                    }
                }
            }
            InfoAction::ToggleShareHistory => {
                self.group_share_history = !self.group_share_history;
                cx.notify();
            }
            InfoAction::RetryHistoryShare => {
                self.group_write(cx, |backend, id| backend.retry_group_history_share(id))
            }
            InfoAction::FetchJoinRequests => {
                self.group_write(cx, |backend, id| backend.request_join_requests(id))
            }
            InfoAction::ReviewJoinRequest(index, approve) => {
                if let Some(id) = self.open_chat {
                    if let Some(request) = self
                        .backend
                        .group_info(id)
                        .and_then(|info| info.join_requests)
                        .and_then(|requests| requests.into_iter().nth(index))
                    {
                        match self.backend.review_join_request(id, &request.address, approve) {
                            Ok(()) => {
                                self.drain_backend_events();
                                cx.notify();
                            }
                            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                        }
                    }
                }
            }
            InfoAction::RetryReported => {
                self.group_write(cx, |backend, id| backend.request_reported_messages(id))
            }
            InfoAction::OpenBusinessCatalog => {
                if let Some(chat_id) = self.open_chat {
                    self.open_business_browse(chat_id, business::BusinessPage::Catalog, cx);
                }
            }
            InfoAction::OpenBusinessLink(target) => {
                cx.open_url(&target);
            }
            InfoAction::ToggleBusinessHours => {
                self.business_dock_hours_expanded = !self.business_dock_hours_expanded;
                cx.notify();
            }
            InfoAction::RetryBusinessProfile => {
                if let Some(chat_id) = self.open_chat {
                    let _ = self.backend.request_business_profile(chat_id, true);
                    self.drain_backend_events();
                    cx.notify();
                }
            }
        }
    }

    /// One group management write on the open chat:
    /// dispatch, drain its settlement, speak a refusal.
    fn group_write(
        &mut self,
        cx: &mut Context<Self>,
        write: impl FnOnce(
            &mut Box<dyn BackendPort>,
            ChatId,
        ) -> Result<(), crate::backend::BackendError>,
    ) {
        if let Some(id) = self.open_chat {
            match write(&mut self.backend, id) {
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            }
        }
    }

    /// Roster direct chats who are not members of the
    /// group yet, the add-participant candidates in
    /// roster order.
    fn group_add_candidates(&self, group_id: ChatId) -> Vec<ChatId> {
        let members = self.backend.group_info(group_id).map_or_else(Vec::new, |info| {
            info.members.iter().filter_map(|member| member.chat_id).collect::<Vec<_>>()
        });
        self.model()
            .chats()
            .iter()
            .filter(|chat| chat.kind == ChatKind::Direct && !members.contains(&chat.id))
            .map(|chat| chat.id)
            .collect()
    }

    // -- deep settings ------------------------------------------------------

    /// Commit the open gradient stop draft: parse it,
    /// fold it into the settings state, and persist
    /// through the same sync every settings edit takes.
    /// A refused draft stays open with its error and
    /// nothing persists.
    fn save_gradient_stop(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.gradient_editor else {
            return;
        };
        let Some(hex) = editor.parsed() else {
            editor.error = Some((
                "custom_theme.hex_invalid",
                "That is not a hex color. Use six digits, for example #7C3AED.",
            ));
            cx.notify();
            return;
        };
        if editor.from {
            self.settings_state.gradient_from = hex;
        } else {
            self.settings_state.gradient_to = hex;
        }
        self.gradient_editor = None;
        self.text_target = TextTarget::None;
        if let Err(error) = self.sync_settings(cx) {
            self.toast(ToastKind::Info, error.to_string(), None, cx);
        }
        cx.notify();
    }

    /// Fold the settings pages' standing values back into
    /// the backend settings the model carries, and apply
    /// the ones that change the shell itself: scheme,
    /// locale and the composer's Enter rule. The local
    /// preferences (theme, enter to send, keep archived,
    /// the notification switches) persist through the
    /// port: the live adapter writes its slot settings
    /// document on this call. Values with no model
    /// counterpart (renderer, audiences past last seen)
    /// stay in `settings_state` for the session.
    fn sync_settings(&mut self, cx: &mut Context<Self>) -> Result<(), BackendError> {
        let state = self.settings_state;
        let mut settings = self.backend.settings();
        settings.read_receipts = state.read_receipts;
        settings.enter_to_send = state.enter_to_send;
        settings.animated_autoplay = state.animated_autoplay;
        settings.keep_chats_archived = state.keep_chats_archived;
        settings.notifications_enabled = state.show_notifications;
        settings.notify_messages = state.notify_messages;
        settings.notify_groups = state.notify_groups;
        settings.notify_status = state.notify_status;
        settings.notify_calls = state.notify_calls;
        settings.notification_sound = state.notification_sound;
        settings.message_preview_in_notifications = state.notification_preview;
        settings.update_auto_check = state.update_auto_check;
        settings.auto_download_photos = match state.download_photos {
            settings_deep::AutoDownload::Never => crate::model::MediaAutoDownload::Never,
            settings_deep::AutoDownload::Wifi => crate::model::MediaAutoDownload::Wifi,
            settings_deep::AutoDownload::WifiAndMobile => {
                crate::model::MediaAutoDownload::WifiAndMobile
            }
        };
        settings.tray_residence = state.tray_residence;
        settings.autostart = state.autostart;
        // The custom theme and wallpaper are local
        // preferences the port persists beside the
        // session; the advanced overrides the egui page
        // carries stay untouched here.
        settings.custom_theme.enabled = state.custom_theme_enabled;
        settings.custom_theme.accent = match state.accent {
            settings_deep::AccentChoice::Green => core::theme::AccentChoice::Green,
            settings_deep::AccentChoice::Blue => core::theme::AccentChoice::Blue,
            settings_deep::AccentChoice::Purple => core::theme::AccentChoice::Purple,
            settings_deep::AccentChoice::Orange => core::theme::AccentChoice::Orange,
            settings_deep::AccentChoice::Pink => core::theme::AccentChoice::Pink,
        };
        settings.custom_theme.gradient_enabled = state.gradient_enabled;
        settings.custom_theme.gradient_from = format!("#{:06X}", state.gradient_from);
        settings.custom_theme.gradient_to = format!("#{:06X}", state.gradient_to);
        settings.custom_theme.radius_scale_x100 =
            (state.radius_slider.value * 100.0).round() as u16;
        settings.chat_wallpaper = state.wallpaper.key().to_owned();
        if state.wallpaper != settings_deep::WallpaperChoice::Photo {
            settings.wallpaper_photo = None;
        }
        // App lock stands only with its verifier; the
        // verifier itself rides the backend settings
        // untouched here and persists through the live
        // adapter's slot document on this same call.
        settings.app_lock_enabled = state.app_lock_enabled && settings.lock_code.is_some();
        // A list audience has no coarse model value and
        // its write already went through the privacy
        // port; folding it to contacts here would send a
        // bare SetPrivacy that discards the exception
        // list, so the standing value stays.
        if !state.last_seen.needs_list() {
            settings.last_seen_privacy = state.last_seen.to_model();
        }
        match state.theme_choice {
            ThemeChoice::Dark => settings.theme = crate::model::Theme::Dark,
            ThemeChoice::Light => settings.theme = crate::model::Theme::Light,
            // System has no probe in this shell yet; the
            // standing scheme stays rather than guessing.
            ThemeChoice::System => {}
        }
        let result = self.backend.update_settings(settings);
        self.drain_backend_events();
        self.locale = match state.language {
            LanguageChoice::Indonesian => Locale::Id,
            LanguageChoice::English | LanguageChoice::System => Locale::En,
        };
        let scheme = self.scheme;
        let enter_to_send = state.enter_to_send;
        self.composer.update(cx, |composer, cx| {
            composer.set_scheme(scheme, cx);
            composer.set_enter_to_send(enter_to_send);
        });
        result
    }

    /// Leave a deep door (theme, about, location) for the
    /// destination it was opened from. `false` when the
    /// standing destination is not a door, so callers fall
    /// through to their ordinary Back or Escape.
    fn leave_deep_door(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(
            self.destination,
            Destination::Surface(Surface::Theme | Surface::About | Surface::Location)
        ) {
            return false;
        }
        // The settings panel must not reopen standing on
        // the door page the user just left.
        self.settings_state.page = SettingsPage::Root;
        let back = self.return_destination.take().unwrap_or(Destination::Chats);
        self.go(back, cx);
        true
    }

    /// Fold the port's privacy records into the settings
    /// state the pages paint. A category with no record
    /// keeps its standing value; the status audience
    /// folds from its own record.
    fn fold_privacy_records(&mut self) {
        for record in self.backend.privacy_records() {
            let audience = match record.value.as_str() {
                "all" => settings_deep::Audience::Everyone,
                "contacts" | "known" => settings_deep::Audience::MyContacts,
                "none" => settings_deep::Audience::Nobody,
                "contact_blacklist" => settings_deep::Audience::MyContactsExcept,
                _ => continue,
            };
            match record.category {
                PrivacyCategory::LastSeen => self.settings_state.last_seen = audience,
                PrivacyCategory::Online => {
                    self.settings_state.online = if record.value == "match_last_seen" {
                        settings_deep::OnlineAudience::SameAsLastSeen
                    } else {
                        settings_deep::OnlineAudience::Everyone
                    };
                }
                PrivacyCategory::ProfilePhoto => {
                    self.settings_state.profile_photo = audience;
                }
                PrivacyCategory::About => self.settings_state.about_audience = audience,
                PrivacyCategory::Groups => self.settings_state.groups_audience = audience,
                PrivacyCategory::Calls => self.settings_state.calls_audience = audience,
            }
        }
        if let Some(record) = self.backend.status_audience() {
            self.settings_state.status_audience = match record.mode {
                StatusAudienceMode::Contacts => settings_deep::Audience::MyContacts,
                StatusAudienceMode::Except => settings_deep::Audience::MyContactsExcept,
                StatusAudienceMode::ShareWith => settings_deep::Audience::OnlyShareWith,
                StatusAudienceMode::CloseFriends => settings_deep::Audience::CloseFriends,
            };
        }
    }

    /// The privacy category one audience kind writes, or
    /// `None` for Status, whose record is its own.
    fn privacy_category(kind: settings_deep::AudienceKind) -> Option<PrivacyCategory> {
        match kind {
            settings_deep::AudienceKind::LastSeen => Some(PrivacyCategory::LastSeen),
            settings_deep::AudienceKind::ProfilePhoto => Some(PrivacyCategory::ProfilePhoto),
            settings_deep::AudienceKind::About => Some(PrivacyCategory::About),
            settings_deep::AudienceKind::Status => None,
            settings_deep::AudienceKind::Groups => Some(PrivacyCategory::Groups),
            settings_deep::AudienceKind::Calls => Some(PrivacyCategory::Calls),
        }
    }

    /// The standing list one picker edits: the status
    /// audience list for Status, the category's
    /// exception list otherwise.
    fn privacy_list(&self, kind: settings_deep::AudienceKind) -> Vec<String> {
        if kind == settings_deep::AudienceKind::Status {
            return self.backend.status_audience().map_or_else(Vec::new, |r| r.list);
        }
        let Some(category) = Self::privacy_category(kind) else {
            return Vec::new();
        };
        self.backend
            .privacy_records()
            .into_iter()
            .find(|record| record.category == category)
            .map_or_else(Vec::new, |record| record.exceptions)
    }

    /// One audience pick from the Privacy pages. A list
    /// audience opens the contact picker and writes
    /// nothing yet, the egui rule: only a contact toggle
    /// sends, so merely looking cannot flip the
    /// category. A plain audience writes through the
    /// port first and the radio moves only once the
    /// write left.
    fn set_audience(
        &mut self,
        kind: settings_deep::AudienceKind,
        audience: settings_deep::Audience,
        cx: &mut Context<Self>,
    ) {
        if audience.needs_list() {
            // The picker caption reads the audience being
            // edited; the standing record still decides
            // the checked rows until a toggle writes.
            self.settings_state.apply(SettingsAction::SetAudience { kind, audience });
            self.settings_state.page = SettingsPage::PrivacyContacts(kind);
            cx.notify();
            return;
        }
        let result = if kind == settings_deep::AudienceKind::Status {
            let list = self.privacy_list(kind);
            self.backend.set_status_privacy(StatusAudienceMode::Contacts, &list, None, None)
        } else {
            let value = match audience {
                settings_deep::Audience::Everyone => "all",
                settings_deep::Audience::MyContacts => "contacts",
                settings_deep::Audience::Nobody => "none",
                _ => "contacts",
            };
            match Self::privacy_category(kind) {
                Some(category) => self.backend.set_privacy_value(category, value),
                None => Ok(()),
            }
        };
        match result {
            Ok(()) => {
                self.settings_state.apply(SettingsAction::SetAudience { kind, audience });
                let _ = self.sync_settings(cx);
                self.drain_backend_events();
                self.fold_privacy_records();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// One contact toggle in the privacy list picker:
    /// the whole new list writes through the port, the
    /// egui exception editor's dispatch.
    fn toggle_privacy_contact(
        &mut self,
        kind: settings_deep::AudienceKind,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let contacts = self.backend.status_contacts();
        let Some(contact) = contacts.get(index) else {
            return;
        };
        let mut list = self.privacy_list(kind);
        if let Some(position) = list.iter().position(|id| id == &contact.id) {
            list.remove(position);
        } else {
            list.push(contact.id.clone());
        }
        let result = if kind == settings_deep::AudienceKind::Status {
            let mode = match self.settings_state.status_audience {
                settings_deep::Audience::OnlyShareWith => StatusAudienceMode::ShareWith,
                settings_deep::Audience::CloseFriends => StatusAudienceMode::CloseFriends,
                _ => StatusAudienceMode::Except,
            };
            self.backend.set_status_privacy(mode, &list, None, None)
        } else {
            match Self::privacy_category(kind) {
                Some(category) => self.backend.set_privacy_exceptions(category, &list),
                None => Ok(()),
            }
        };
        match result {
            Ok(()) => {
                self.drain_backend_events();
                self.fold_privacy_records();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// Opens the own-profile editor on the Profile page,
    /// optionally with one field's inline editor standing
    /// open. The draft seeds from the standing settings
    /// and a fresh read-back is asked for, the egui
    /// editor-open rule; a save already in flight keeps
    /// its draft and standing instead.
    fn open_profile_editor(
        &mut self,
        field: Option<settings_deep::ProfileField>,
        cx: &mut Context<Self>,
    ) {
        if !self.profile_editor.saving && self.profile_editor.failed.is_none() {
            let settings = self.backend.settings();
            self.profile_editor.seed(&settings.profile_name, &settings.about);
            self.profile_editor.seed_about(&settings.about_emoji, settings.about_expiry_secs);
        }
        if !self.profile_editor.saving {
            // A refused save's draft stands whole for the
            // retry: reopening never reseeds over it.
            // About edits through its dialog, the egui
            // anatomy; only Name stands inline.
            self.profile_editor.editing = match field {
                Some(settings_deep::ProfileField::Name) => field,
                _ => None,
            };
            if field == Some(settings_deep::ProfileField::About) {
                self.profile_editor.open_about_dialog();
            }
        }
        if let Err(error) = self.backend.request_own_profile() {
            self.toast(ToastKind::Info, error.to_string(), None, cx);
        }
        self.drain_backend_events();
        self.settings_state.page = SettingsPage::Profile;
        self.text_target = match field {
            Some(field) => TextTarget::Profile(field),
            None => TextTarget::None,
        };
        self.pending_focus = PendingFocus::Shell;
        self.go(Destination::Surface(Surface::Settings), cx);
        cx.notify();
    }

    /// Commits one profile field's draft through the port.
    /// The editor stands saving until the backend settles
    /// it (the demo settles at once, in the drain below);
    /// a refusal at dispatch or from the backend keeps the
    /// draft whole and speaks in place.
    fn save_profile_field(&mut self, field: settings_deep::ProfileField, cx: &mut Context<Self>) {
        if self.profile_editor.saving {
            return;
        }
        if let Some((key, fallback)) = self.profile_editor.validation_error(field) {
            self.profile_editor.failed =
                Some(settings_deep::label(key, fallback, self.locale).to_owned());
            cx.notify();
            return;
        }
        let mut settings = self.backend.settings();
        match field {
            settings_deep::ProfileField::Name => {
                settings.profile_name = self.profile_editor.name.trim().to_owned();
            }
            settings_deep::ProfileField::About => {
                settings.about = self.profile_editor.about.trim().to_owned();
                settings.about_emoji = self.profile_editor.about_emoji.trim().to_owned();
                settings.about_expiry_secs = self.profile_editor.about_expiry_secs;
            }
        }
        if settings.profile_name == self.backend.settings().profile_name
            && settings.about == self.backend.settings().about
            && settings.about_emoji == self.backend.settings().about_emoji
            && settings.about_expiry_secs == self.backend.settings().about_expiry_secs
        {
            // Nothing differs from the standing profile:
            // close the editor without sending, the egui
            // no-change rule.
            self.profile_editor.editing = None;
            self.text_target = TextTarget::None;
            cx.notify();
            return;
        }
        match self.backend.update_settings(settings) {
            Ok(()) => {
                self.profile_editor.saving = true;
                self.profile_editor.failed = None;
                self.drain_backend_events();
            }
            Err(error) => {
                self.profile_editor.failed = Some(error.to_string());
            }
        }
        cx.notify();
    }

    /// Abandons the open field's draft, restoring the
    /// standing value. A save in flight cannot be
    /// cancelled from here; its settlement decides.
    fn cancel_profile_edit(&mut self, cx: &mut Context<Self>) {
        if self.profile_editor.saving {
            return;
        }
        let settings = self.backend.settings();
        self.profile_editor.seed(&settings.profile_name, &settings.about);
        self.profile_editor.seed_about(&settings.about_emoji, settings.about_expiry_secs);
        self.profile_editor.about_dialog = None;
        self.profile_editor.editing = None;
        self.profile_editor.failed = None;
        if matches!(self.text_target, TextTarget::Profile(_)) {
            self.text_target = TextTarget::None;
        }
        cx.notify();
    }

    /// Opens the About dialog on the profile page: the
    /// draft reseeds from the standing profile (typed
    /// text from an abandoned edit never leaks in, while
    /// a refused save's draft stands for its retry), the
    /// dialog seeds its emoji and duration picks, and
    /// the thought field takes the text routing.
    fn open_about_dialog(&mut self, cx: &mut Context<Self>) {
        if self.profile_editor.saving {
            return;
        }
        if self.profile_editor.failed.is_none() {
            let settings = self.backend.settings();
            self.profile_editor.seed(&settings.profile_name, &settings.about);
            self.profile_editor.seed_about(&settings.about_emoji, settings.about_expiry_secs);
        }
        self.profile_editor.editing = None;
        self.profile_editor.open_about_dialog();
        self.text_target = TextTarget::Profile(settings_deep::ProfileField::About);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Confirms the About dialog: its picks write into
    /// the editor's standing pair, the dialog closes, and
    /// the save dispatches through the one profile path,
    /// settling on the backend's answer with the draft
    /// kept whole on refusal, the egui confirm.
    fn confirm_about_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.profile_editor.about_dialog.take() else {
            return;
        };
        self.profile_editor.about_emoji = dialog.emoji.trim().to_owned();
        self.profile_editor.about_expiry_secs = dialog.expiry_secs;
        self.save_profile_field(settings_deep::ProfileField::About, cx);
    }

    /// The About visibility audience label from the
    /// standing privacy record, the egui value labels
    /// whole; `None` while no record stands, so the
    /// dialog paints its unknown line instead of naming
    /// an audience the app has not read.
    fn about_visibility_label(&self) -> Option<&'static str> {
        let record = self
            .backend
            .privacy_records()
            .into_iter()
            .find(|record| record.category == PrivacyCategory::About)?;
        let (key, fallback) = match record.value.as_str() {
            "all" => ("profile.everyone", "Everyone"),
            "contacts" => ("privacy.status_contacts", "My contacts"),
            "none" => ("privacy.nobody", "Nobody"),
            "contact_blacklist" => {
                ("privacy.contacts_except_ellipsis", "My contacts except\u{2026}")
            }
            "known" => ("privacy.known_contacts", "Known contacts"),
            _ => return None,
        };
        Some(settings_deep::label(key, fallback, self.locale))
    }

    /// The About dialog in the overlay layer while it
    /// stands, over the profile page it was opened from.
    fn about_dialog_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        self.profile_editor.about_dialog.as_ref()?;
        let entries = emoji_entries();
        let catalog: Vec<&str> = entries.iter().map(|entry| entry.glyph.as_str()).collect();
        let mut props = settings_deep::SettingsDeepProps::new(theme, &self.settings_state);
        props.locale = self.locale;
        props.profile_editor = Some(&self.profile_editor);
        props.about_visibility = self.about_visibility_label();
        let about_duration = settings_deep::about_duration_line(
            self.profile_editor
                .about_dialog
                .as_ref()
                .map_or(self.profile_editor.about_expiry_secs, |dialog| dialog.expiry_secs),
            self.model().now_minutes(),
            self.locale,
        );
        props.about_duration = &about_duration;
        props.about_emoji_catalog = &catalog;
        let width = 460.0_f32.min((self.platform.window.width - 32.0).max(280.0));
        settings_deep::render_about_dialog(&props, width, cx, Self::on_settings_action)
            .map(|element| deferred(element).with_priority(3).into_any_element())
    }

    // -- app lock -----------------------------------------------------------

    /// Whether the app gate holds the whole window.
    fn app_locked(&self) -> bool {
        self.gate.as_ref().is_some_and(|gate| gate.purpose == GatePurpose::App)
    }

    /// Locks the whole window now. Only a configured
    /// gate can lock (enabled and a code set), so the
    /// lock screen always has a way out; otherwise the
    /// tap says why instead of painting a dead gate.
    fn lock_app_now(&mut self, cx: &mut Context<Self>) {
        let settings = self.backend.settings();
        if settings.app_lock_enabled && settings.lock_code.is_some() {
            self.account_open = false;
            self.folder_unlocked = false;
            self.pending_locked_chat = None;
            self.gate = Some(GateState::new(GatePurpose::App));
            // Nothing pumps behind the gate: the tile
            // drops now, not on its next tick.
            self.drop_gif_tile();
            self.gif_tile_timer = None;
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
        } else {
            self.toast(ToastKind::Info, "Turn on app lock in Settings first".to_owned(), None, cx);
        }
    }

    /// One tap on the standing gate.
    fn on_lock_action(&mut self, action: LockAction, cx: &mut Context<Self>) {
        let Some(gate) = &mut self.gate else { return };
        match action {
            LockAction::Digit(digit) => gate.push_digit(digit),
            LockAction::Delete => gate.delete(),
            LockAction::Clear => gate.clear(),
            LockAction::TogglePassword => gate.toggle_password(),
            LockAction::ToggleReveal => gate.reveal = !gate.reveal,
            LockAction::Cancel => {
                if gate.purpose == GatePurpose::Folder {
                    self.gate = None;
                    self.pending_locked_chat = None;
                }
            }
            LockAction::Submit => {
                if gate.ready() {
                    self.submit_gate(cx);
                    return;
                }
            }
        }
        cx.notify();
    }

    /// Submits the standing gate's entry: a match opens
    /// what it guards, a miss keeps it shut, wipes the
    /// entry and counts the attempt.
    fn submit_gate(&mut self, cx: &mut Context<Self>) {
        let settings = self.backend.settings();
        let Some(gate) = &mut self.gate else { return };
        let purpose = gate.purpose;
        if !gate.submit(settings.lock_code.as_ref()) {
            cx.notify();
            return;
        }
        self.gate = None;
        match purpose {
            GatePurpose::App => {
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            GatePurpose::Folder => {
                self.folder_unlocked = true;
                if let Some(id) = self.pending_locked_chat.take() {
                    self.activate_chat(id, cx);
                } else {
                    cx.notify();
                }
            }
        }
    }

    /// Opens the folder gate for one locked chat, or the
    /// create prompt first when no code stands yet: an
    /// ungated folder never exists.
    fn open_locked_chat(&mut self, id: ChatId, cx: &mut Context<Self>) {
        if self.folder_unlocked {
            self.activate_chat(id, cx);
            return;
        }
        if self.backend.settings().lock_code.is_some() {
            self.pending_locked_chat = Some(id);
            self.gate = Some(GateState::new(GatePurpose::Folder));
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
        } else {
            self.start_lock_setup(SetupPurpose::CreateThenOpen(id), AppLockStage::Create, cx);
        }
    }

    /// Starts a setup prompt on the app lock page with a
    /// fresh entry.
    fn start_lock_setup(
        &mut self,
        purpose: SetupPurpose,
        stage: AppLockStage,
        cx: &mut Context<Self>,
    ) {
        self.setup_purpose = purpose;
        self.setup_entry = GateState::new(GatePurpose::App);
        if let Some(first) = &mut self.setup_first {
            crate::app_lock::wipe(first);
        }
        self.setup_first = None;
        self.settings_state.page = SettingsPage::AppLockSetup;
        self.settings_state.app_lock_stage = stage;
        self.settings_state.pin_len = 0;
        self.settings_state.pin_use_password = false;
        self.settings_state.pin_reveal = false;
        self.settings_state.app_lock_error = None;
        self.pending_focus = PendingFocus::Shell;
        if self.destination != Destination::Surface(Surface::Settings) {
            self.go(Destination::Surface(Surface::Settings), cx);
        } else {
            cx.notify();
        }
    }

    /// Abandons the setup prompt, wiping every entry.
    fn cancel_lock_setup(&mut self, cx: &mut Context<Self>) {
        self.setup_entry.wipe_entry();
        if let Some(first) = &mut self.setup_first {
            crate::app_lock::wipe(first);
        }
        self.setup_first = None;
        self.settings_state.apply(SettingsAction::CancelAppLockSetup);
        cx.notify();
    }

    /// Writes the standing lock values through the port:
    /// the live adapter persists salt, digest and the
    /// enabled flag in the slot settings document; the
    /// demo backend keeps them for the session only.
    fn persist_lock(&mut self, cx: &mut Context<Self>) {
        let _ = self.sync_settings(cx);
        self.drain_backend_events();
    }

    /// Settles one setup Continue tap by stage. Create
    /// parks its entry for confirmation; Confirm compares
    /// and writes the new verifier; Disable and
    /// VerifyCurrent check the standing code first. A
    /// refusal keeps the prompt open with its error line
    /// and wipes the spent entry.
    fn settle_lock_setup(&mut self, cx: &mut Context<Self>) {
        let stage = self.settings_state.app_lock_stage;
        if self.setup_entry.entry_len() < crate::app_lock::MIN_CODE_LEN {
            self.settings_state.app_lock_error = Some(AppLockError::TooShort);
            cx.notify();
            return;
        }
        match stage {
            AppLockStage::Create => {
                self.setup_first = Some(self.setup_entry.take_entry());
                self.settings_state.app_lock_stage = AppLockStage::Confirm;
                self.settings_state.pin_len = 0;
                self.settings_state.app_lock_error = None;
                cx.notify();
            }
            AppLockStage::Confirm => {
                let mut first = self.setup_first.take().unwrap_or_default();
                let mut second = self.setup_entry.take_entry();
                let matches = first == second;
                if !matches {
                    crate::app_lock::wipe(&mut first);
                    crate::app_lock::wipe(&mut second);
                    self.settings_state.app_lock_stage = AppLockStage::Create;
                    self.settings_state.pin_len = 0;
                    self.settings_state.app_lock_error = Some(AppLockError::Mismatch);
                    cx.notify();
                    return;
                }
                let created = core::lockcode::LockCode::try_new(&first);
                crate::app_lock::wipe(&mut first);
                crate::app_lock::wipe(&mut second);
                let Some(code) = created else {
                    self.settings_state.app_lock_stage = AppLockStage::Create;
                    self.settings_state.pin_len = 0;
                    self.settings_state.app_lock_error = Some(AppLockError::Unavailable);
                    cx.notify();
                    return;
                };
                let mut settings = self.backend.settings();
                settings.lock_code = Some(code);
                let _ = self.backend.update_settings(settings);
                self.settings_state.app_lock_stage = AppLockStage::Idle;
                self.settings_state.pin_len = 0;
                self.settings_state.app_lock_error = None;
                match self.setup_purpose {
                    SetupPurpose::Enable | SetupPurpose::Change => {
                        self.settings_state.app_lock_enabled = true;
                        self.persist_lock(cx);
                        cx.notify();
                    }
                    SetupPurpose::CreateThenLock(id) => {
                        self.persist_lock(cx);
                        self.set_chat_locked(id, true, cx);
                    }
                    SetupPurpose::CreateThenOpen(id) => {
                        self.persist_lock(cx);
                        self.folder_unlocked = true;
                        self.activate_chat(id, cx);
                    }
                    SetupPurpose::Disable => cx.notify(),
                }
            }
            AppLockStage::Disable | AppLockStage::VerifyCurrent => {
                let settings = self.backend.settings();
                if !self.setup_entry.submit(settings.lock_code.as_ref()) {
                    self.settings_state.pin_len = 0;
                    self.settings_state.app_lock_error = Some(AppLockError::WrongCode);
                    cx.notify();
                    return;
                }
                self.settings_state.pin_len = 0;
                self.settings_state.app_lock_error = None;
                if stage == AppLockStage::Disable {
                    self.settings_state.app_lock_stage = AppLockStage::Idle;
                    self.settings_state.app_lock_enabled = false;
                    // The code itself stays for locked
                    // chats, the egui disable rule.
                    self.persist_lock(cx);
                    cx.notify();
                } else {
                    self.settings_state.app_lock_stage = AppLockStage::Create;
                    cx.notify();
                }
            }
            AppLockStage::Idle => {}
        }
    }

    /// One lock tap from the settings pages. Returns
    /// whether it settled here.
    fn on_lock_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) -> bool {
        match action {
            SettingsAction::Toggle(SettingToggle::AppLockEnabled) => {
                if self.settings_state.app_lock_enabled {
                    self.start_lock_setup(SetupPurpose::Disable, AppLockStage::Disable, cx);
                } else if self.backend.settings().lock_code.is_some() {
                    // A code already stands: enabling is
                    // just the switch, and the window does
                    // not lock on the spot.
                    self.settings_state.app_lock_enabled = true;
                    self.persist_lock(cx);
                    cx.notify();
                } else {
                    self.start_lock_setup(SetupPurpose::Enable, AppLockStage::Create, cx);
                }
                true
            }
            SettingsAction::ChangeAppLockCode => {
                if self.backend.settings().lock_code.is_some() {
                    self.start_lock_setup(SetupPurpose::Change, AppLockStage::VerifyCurrent, cx);
                } else {
                    self.start_lock_setup(SetupPurpose::Change, AppLockStage::Create, cx);
                }
                true
            }
            SettingsAction::LockNow => {
                self.lock_app_now(cx);
                true
            }
            SettingsAction::PinDigit(digit) => {
                self.setup_entry.push_digit(digit);
                self.settings_state.pin_len = self.setup_entry.entry_len();
                self.settings_state.app_lock_error = None;
                cx.notify();
                true
            }
            SettingsAction::PinDelete => {
                self.setup_entry.delete();
                self.settings_state.pin_len = self.setup_entry.entry_len();
                cx.notify();
                true
            }
            SettingsAction::PinClear => {
                self.setup_entry.clear();
                self.settings_state.pin_len = 0;
                cx.notify();
                true
            }
            SettingsAction::PinContinue => {
                self.settle_lock_setup(cx);
                true
            }
            SettingsAction::TogglePinPassword => {
                self.setup_entry.toggle_password();
                self.settings_state.apply(action);
                cx.notify();
                true
            }
            SettingsAction::TogglePinReveal => {
                self.setup_entry.reveal = !self.setup_entry.reveal;
                self.settings_state.apply(action);
                cx.notify();
                true
            }
            SettingsAction::CancelAppLockSetup => {
                self.cancel_lock_setup(cx);
                true
            }
            _ => false,
        }
    }

    /// Moves one chat into or out of the locked folder
    /// through the port. Locking with no code set first
    /// runs the create prompt; unlocking a visible chat
    /// never asks, the egui menu rule.
    fn set_chat_locked(&mut self, id: ChatId, locked: bool, cx: &mut Context<Self>) {
        if locked && self.backend.settings().lock_code.is_none() {
            self.start_lock_setup(SetupPurpose::CreateThenLock(id), AppLockStage::Create, cx);
            return;
        }
        match self.backend.set_locked(id, locked) {
            Ok(()) => {
                self.drain_backend_events();
                self.refresh_view();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    fn on_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        if self.on_lock_settings_action(action, cx) {
            return;
        }
        // Back on a door page opened from outside the
        // panel returns to the destination behind the
        // door, not to the page's settings parent. A page
        // drilled past the door walks its parents first
        // and only the door page itself (or the root a
        // drill reached) exits.
        if action == SettingsAction::Back
            && matches!(self.destination, Destination::Surface(Surface::Theme | Surface::About))
            && matches!(
                self.settings_state.page,
                SettingsPage::ThemePicker | SettingsPage::Help | SettingsPage::Root
            )
            && self.leave_deep_door(cx)
        {
            return;
        }
        // Caller-owned effects first, where the shell has a
        // real surface or transition for them.
        match action {
            SettingsAction::Back if self.settings_state.page.parent().is_none() => {
                self.go(Destination::Chats, cx);
                return;
            }
            SettingsAction::Back if self.settings_state.page == SettingsPage::Profile => {
                // Leaving the editor drops the open field;
                // the next open reseeds from the standing
                // profile. A save in flight still settles
                // through its backend answer.
                self.profile_editor.editing = None;
                if matches!(self.text_target, TextTarget::Profile(_)) {
                    self.text_target = TextTarget::None;
                }
                self.settings_state.apply(action);
                cx.notify();
                return;
            }
            SettingsAction::ClearSearch => {
                self.settings_search.clear();
                cx.notify();
                return;
            }
            SettingsAction::UnblockContact(index) => {
                if let Some(id) = self.blocked_ids().get(index).copied() {
                    match self.backend.set_blocked(id, false) {
                        Ok(()) => {
                            self.drain_backend_events();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                }
                cx.notify();
                return;
            }
            SettingsAction::OpenLockedChat(index) => {
                if let Some(id) = self.locked_ids().get(index).copied() {
                    self.open_locked_chat(id, cx);
                }
                return;
            }
            SettingsAction::ReportBug => {
                self.open_bug_center(cx);
                return;
            }
            SettingsAction::BlockContact => {
                self.open_new_chat(new_chat::NewChatPage::BlockPicker, cx);
                return;
            }
            SettingsAction::CheckForUpdates => {
                self.on_update_entry(cx);
                return;
            }
            SettingsAction::Toggle(SettingToggle::Autostart) => {
                self.apply_autostart(cx);
                return;
            }
            SettingsAction::SendTestNotification => {
                // The explicit test posts even with the
                // category switches off, the egui rule: its
                // job is proving the OS lets whatNext post at
                // all. The sound switch still rides.
                platform::fire_os_notification(
                    "whatNext".to_owned(),
                    self.label(
                        "notifications.test_body",
                        "This is a test notification from whatNext.",
                    )
                    .to_owned(),
                    self.notify_settings().sound,
                );
                return;
            }
            SettingsAction::ArchiveAllChats => {
                self.confirm_all_chats(AllChats::Archive, cx);
                return;
            }
            SettingsAction::ClearAllChats => {
                self.confirm_all_chats(AllChats::Clear, cx);
                return;
            }
            SettingsAction::DeleteAllChats => {
                self.confirm_all_chats(AllChats::Delete, cx);
                return;
            }
            // The Help rows open their real pages, the
            // egui help page's addresses: WhatsApp's own
            // pages for the service, this project's
            // releases and issue form for the app.
            SettingsAction::OpenHelpCenter => {
                cx.open_url(HELP_CENTER_URL);
                return;
            }
            SettingsAction::OpenPrivacyPolicy => {
                cx.open_url(PRIVACY_POLICY_URL);
                return;
            }
            SettingsAction::OpenTerms => {
                cx.open_url(TERMS_URL);
                return;
            }
            SettingsAction::OpenReleases => {
                cx.open_url(&releases_url());
                return;
            }
            SettingsAction::ContactUs => {
                cx.open_url(&core::crash::bug_issue_url());
                return;
            }
            SettingsAction::EditProfile => {
                self.open_profile_editor(None, cx);
                return;
            }
            SettingsAction::EditAbout => {
                self.open_profile_editor(Some(settings_deep::ProfileField::About), cx);
                return;
            }
            SettingsAction::EditProfileField(field) => {
                if !self.profile_editor.saving {
                    self.profile_editor.editing = Some(field);
                    self.profile_editor.failed = None;
                    self.text_target = TextTarget::Profile(field);
                    self.pending_focus = PendingFocus::Shell;
                }
                cx.notify();
                return;
            }
            SettingsAction::SaveProfileField(field) => {
                self.save_profile_field(field, cx);
                return;
            }
            SettingsAction::CancelProfileEdit => {
                self.cancel_profile_edit(cx);
                return;
            }
            SettingsAction::OpenAboutDialog => {
                self.open_about_dialog(cx);
                return;
            }
            SettingsAction::CloseAboutDialog => {
                self.cancel_profile_edit(cx);
                return;
            }
            SettingsAction::ToggleAboutEmojiPicker => {
                if let Some(dialog) = &mut self.profile_editor.about_dialog {
                    dialog.emoji_open = !dialog.emoji_open;
                    dialog.duration_open = false;
                }
                cx.notify();
                return;
            }
            SettingsAction::PickAboutEmoji(index) => {
                let glyph = emoji_entries().get(index).map(|entry| entry.glyph.clone());
                if let (Some(dialog), Some(glyph)) = (&mut self.profile_editor.about_dialog, glyph)
                {
                    dialog.emoji = glyph;
                    dialog.emoji_open = false;
                }
                cx.notify();
                return;
            }
            SettingsAction::ToggleAboutDurationPicker => {
                if let Some(dialog) = &mut self.profile_editor.about_dialog {
                    dialog.duration_open = !dialog.duration_open;
                    dialog.emoji_open = false;
                }
                cx.notify();
                return;
            }
            SettingsAction::PickAboutDuration(secs) => {
                if let Some(dialog) = &mut self.profile_editor.about_dialog {
                    dialog.expiry_secs = secs;
                    dialog.duration_open = false;
                }
                cx.notify();
                return;
            }
            SettingsAction::PickAboutPreset(index) => {
                if let Some((glyph, key, fallback)) = settings_deep::ABOUT_PRESETS.get(index) {
                    if let Some(dialog) = &mut self.profile_editor.about_dialog {
                        dialog.emoji = (*glyph).to_owned();
                    }
                    self.profile_editor.about =
                        settings_deep::label(key, fallback, self.locale).to_owned();
                }
                cx.notify();
                return;
            }
            SettingsAction::OpenAboutVisibility => {
                // The audience lives on the Privacy page:
                // discard the dialog draft whole and drill
                // there, the egui visibility row.
                self.cancel_profile_edit(cx);
                self.settings_state.page =
                    SettingsPage::PrivacyAudience(settings_deep::AudienceKind::About);
                cx.notify();
                return;
            }
            SettingsAction::ConfirmAboutDialog => {
                self.confirm_about_dialog(cx);
                return;
            }
            SettingsAction::EditGradientStop { from } => {
                let hex = if from {
                    self.settings_state.gradient_from
                } else {
                    self.settings_state.gradient_to
                };
                self.gradient_editor = Some(settings_deep::GradientEditorState::open(from, hex));
                self.text_target = TextTarget::GradientStop;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
                return;
            }
            SettingsAction::SaveGradientStop => {
                self.save_gradient_stop(cx);
                return;
            }
            SettingsAction::CancelGradientStop => {
                self.gradient_editor = None;
                if self.text_target == TextTarget::GradientStop {
                    self.text_target = TextTarget::None;
                }
                cx.notify();
                return;
            }
            SettingsAction::PickWallpaperPhoto => {
                self.prompt_picture(PictureTarget::Wallpaper, cx);
                return;
            }
            SettingsAction::ChangeProfilePhoto => {
                if self.profile_editor.saving {
                    self.toast(
                        ToastKind::Info,
                        "Saving your profile is already in progress",
                        None,
                        cx,
                    );
                } else {
                    self.prompt_picture(PictureTarget::OwnProfile, cx);
                }
                return;
            }
            SettingsAction::CopyProfilePhone => {
                if let Some((_, phone)) = self.backend.self_contact() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(phone));
                    self.toast(ToastKind::Info, "Phone number copied", None, cx);
                }
                return;
            }
            SettingsAction::SetAudience { kind, audience } => {
                self.set_audience(kind, audience, cx);
                return;
            }
            SettingsAction::SetOnlineAudience(online) => {
                let value = match online {
                    settings_deep::OnlineAudience::Everyone => "all",
                    settings_deep::OnlineAudience::SameAsLastSeen => "match_last_seen",
                };
                match self.backend.set_privacy_value(PrivacyCategory::Online, value) {
                    Ok(()) => {
                        self.settings_state.apply(action);
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => {
                        self.toast(ToastKind::Info, error.to_string(), None, cx);
                    }
                }
                return;
            }
            SettingsAction::TogglePrivacyContact { kind, index } => {
                self.toggle_privacy_contact(kind, index, cx);
                return;
            }
            SettingsAction::OpenPage(SettingsPage::Storage | SettingsPage::ManageStorage) => {
                // Measured on opening, the egui Data and
                // Storage rule: walking the folders per
                // repaint is far too expensive.
                self.storage_report = self.backend.storage_report();
            }
            SettingsAction::ClearVideoCache => {
                self.confirm_clear_storage(StorageClear::VideoCache, cx);
                return;
            }
            SettingsAction::ClearDownloads => {
                self.confirm_clear_storage(StorageClear::Downloads, cx);
                return;
            }
            SettingsAction::ClearChatMedia(index) => {
                let row = self
                    .storage_report
                    .as_ref()
                    .and_then(|report| report.per_chat.get(index))
                    .cloned();
                match row {
                    Some(row) => {
                        let name = self
                            .backend
                            .chat_name_for_user_part(&row.user_part)
                            .unwrap_or_else(|| row.user_part.clone());
                        let body = format!(
                            "{} in {} files will be removed from this device. The messages \
                             stay in the chat.",
                            settings_deep::format_bytes(row.bytes),
                            row.files
                        );
                        self.storage_clear_chat = Some((row.user_part, name.clone()));
                        self.open_confirm(
                            &format!("Clear media from {name}?"),
                            &body,
                            "Clear",
                            true,
                            ConfirmAction::ClearChatMedia,
                            cx,
                        );
                    }
                    None => self.unavailable("Manage storage", cx),
                }
                return;
            }
            _ => {}
        }
        if self.settings_state.apply(action) {
            let _ = self.sync_settings(cx);
            cx.notify();
            return;
        }
        // Everything `apply` leaves to the caller and the
        // shell cannot run yet says so, with the specific
        // reason. The account rows have no command in the
        // backend contract at all: WhatsApp keeps them on
        // the primary phone, so the toast points there
        // instead of promising a linked-device flow.
        let reason = match action {
            SettingsAction::ChangeNumber => {
                "Changing your number is not available in whatNext yet. \
                 Use WhatsApp on your phone to change your number."
            }
            SettingsAction::TwoStepVerification => {
                "Two-step verification cannot be managed in whatNext yet. \
                 Use WhatsApp on your phone to turn it on or change your PIN."
            }
            SettingsAction::RequestAccountInfo => {
                "Requesting account info is not available in whatNext yet. \
                 Use WhatsApp on your phone to request your account report."
            }
            SettingsAction::DeleteAccount => {
                "Deleting your account is not available in whatNext yet. \
                 Use WhatsApp on your phone if you want to delete your account."
            }
            SettingsAction::BackUpNow => {
                "Chat backup is not available in whatNext yet. \
                 Your chats stay in the encrypted archive on this device."
            }
            SettingsAction::ExportChat => "Exporting a chat is not available in whatNext yet.",
            SettingsAction::ClearVideoCache
            | SettingsAction::ClearDownloads
            | SettingsAction::ClearChatMedia(_) => {
                "Manage storage is not available without a linked account's folders."
            }
            _ => "That settings action is not available in this build yet.",
        };
        self.toast(ToastKind::Info, reason.to_owned(), None, cx);
    }

    /// Blocked contact ids in the order the settings
    /// page lists them, so an index action resolves to
    /// the row the user tapped. The port reads the
    /// blocked set itself, so a contact blocked from
    /// the phone with no roster row here still lists,
    /// and a blocked channel never appears on the
    /// contacts page.
    fn blocked_ids(&self) -> Vec<ChatId> {
        self.backend.blocked_contacts().iter().map(|contact| contact.chat_id).collect()
    }

    fn locked_ids(&self) -> Vec<ChatId> {
        let mut ids: Vec<ChatId> =
            self.model().chats().iter().filter(|chat| chat.locked).map(|chat| chat.id).collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    // -- business -----------------------------------------------------------

    /// The own profile as the business module paints it,
    /// name folded in from the account (the certified
    /// name when one answered, else the profile name).
    fn business_profile_load(&self) -> business::ProfileLoad {
        Self::map_business_profile(self.backend.own_business_profile(), self.business_name())
    }

    /// One chat's business profile as the module paints
    /// it, the chat's name folded in (the contract profile
    /// carries no name).
    fn chat_business_profile_load(&self, chat_id: ChatId) -> business::ProfileLoad {
        let name = self.model().chat(chat_id).map(|chat| chat.name.clone()).unwrap_or_default();
        Self::map_business_profile(self.backend.business_profile(chat_id), name)
    }

    fn map_business_profile(state: BusinessProfileState, name: String) -> business::ProfileLoad {
        match state {
            BusinessProfileState::Loading => business::ProfileLoad::Loading,
            BusinessProfileState::Failed(message) => business::ProfileLoad::Failed(message),
            BusinessProfileState::NotBusiness => business::ProfileLoad::NotBusiness,
            BusinessProfileState::Loaded(profile) => {
                business::ProfileLoad::Loaded(business::BusinessProfile {
                    name,
                    description: profile.description,
                    email: profile.email,
                    websites: profile.websites,
                    categories: profile.categories.into_iter().map(|c| c.name).collect(),
                    address: profile.address,
                    hours_timezone: profile.hours_timezone,
                    hours: profile
                        .hours
                        .into_iter()
                        .filter_map(|day| {
                            Some(business::DayHours {
                                day: business::Weekday::from_wire(&day.day.to_lowercase())?,
                                mode: business::HoursMode::from_wire(
                                    &day.mode,
                                    day.open_minutes,
                                    day.close_minutes,
                                ),
                            })
                        })
                        .collect(),
                })
            }
        }
    }

    /// The local weekday and minute the business status
    /// rows read, from the model clock.
    fn business_now(&self) -> (business::Weekday, u32) {
        let now_minutes = self.model().now_minutes();
        let weekday = business::Weekday::WEEK
            [usize::try_from((now_minutes.div_euclid(24 * 60) + 4).rem_euclid(7)).unwrap_or(0)];
        (weekday, u32::try_from(now_minutes.rem_euclid(24 * 60)).unwrap_or(0))
    }

    /// Opens one chat's business browsing on `page` from
    /// its info dock: a fresh cart and query for this
    /// business, its fetches asked through `go`.
    fn open_business_browse(
        &mut self,
        chat_id: ChatId,
        page: business::BusinessPage,
        cx: &mut Context<Self>,
    ) {
        if self.business_browse_chat != Some(chat_id) {
            self.business_state.cart = business::Cart::default();
            self.business_state.catalog_query.clear();
            self.business_state.open_product_id = None;
            self.business_state.hours_expanded = false;
        }
        self.business_browse_chat = Some(chat_id);
        self.business_state.page = page;
        self.business_state.save_failed = None;
        self.platform.drawer_open = false;
        self.go(Destination::Business, cx);
    }

    /// Leaves browsing back to the chat and its dock, the
    /// step the catalog and profile backs take while
    /// browsing (their module parent is the tools list,
    /// which is the own business, not this one).
    fn close_business_browse(&mut self, cx: &mut Context<Self>) {
        self.business_browse_chat = None;
        self.business_state.page = business::BusinessPage::Tools;
        self.go(Destination::Chats, cx);
        self.platform.drawer_open = self.open_chat.is_some();
        cx.notify();
    }

    fn business_name(&self) -> String {
        self.backend
            .verified_name(None)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| self.model().settings.profile_name.clone())
    }

    /// The standing catalog as the module paints it: the
    /// browsed chat's while browsing, the own otherwise.
    /// Product image bytes ride as image sources.
    fn business_catalog_data(&self) -> business::CatalogData {
        let catalog = self.backend.business_catalog(self.business_browse_chat);
        let product = |product: crate::backend::BusinessProduct| business::Product {
            id: product.id,
            name: product.name,
            description: product.description,
            price_amount_1000: product.price_amount_1000,
            sale_amount_1000: product.sale_amount_1000,
            price_currency: product.price_currency,
            availability: product.availability,
            hidden: product.hidden,
            image: product.image.as_deref().and_then(crate::avatar::media_source),
        };
        business::CatalogData {
            products: catalog.products.into_iter().map(product).collect(),
            collections: catalog.collections.map(|collections| {
                collections
                    .into_iter()
                    .map(|collection| business::Collection {
                        id: collection.id,
                        name: collection.name,
                        products: collection.products.into_iter().map(product).collect(),
                    })
                    .collect()
            }),
            loading: catalog.loading,
            collections_loading: catalog.collections_loading,
            failed: catalog.failed,
            collections_failed: catalog.collections_failed,
            has_next_page: catalog.has_next_page,
            landed: catalog.landed,
        }
    }

    fn business_order_props(&self) -> Vec<business::OrderSummary> {
        self.backend
            .business_orders()
            .into_iter()
            .map(|order| business::OrderSummary {
                id: order.order_id,
                peer_name: order.peer_name,
                item_count: order.item_count,
                total_amount_1000: order.total_amount_1000,
                currency: order.currency,
                status: business::OrderStatus::from_wire(&order.status),
                placed_label: self.time_label(order.placed_minutes),
            })
            .collect()
    }

    fn business_order_load(&self) -> Option<business::OrderLoad> {
        let order_id = self.business_state.open_order_id.as_deref()?;
        let summary =
            self.backend.business_orders().into_iter().find(|order| order.order_id == order_id)?;
        match self.backend.business_order_load(summary.chat_id, order_id)? {
            BusinessOrderLoad::Loading => Some(business::OrderLoad::Loading),
            BusinessOrderLoad::Failed(message) => Some(business::OrderLoad::Failed(message)),
            BusinessOrderLoad::Loaded(order) => {
                Some(business::OrderLoad::Loaded(business::Order {
                    items: order
                        .items
                        .into_iter()
                        .map(|item| business::OrderItem {
                            name: item.name,
                            price_amount_1000: item.price_amount_1000,
                            price_currency: item.price_currency,
                            quantity: item.quantity,
                            variant: item.variant,
                        })
                        .collect(),
                    subtotal_amount_1000: order.subtotal_amount_1000,
                    total_amount_1000: order.total_amount_1000,
                    currency: order.currency,
                }))
            }
        }
    }

    fn business_quick_reply_props(&self) -> Vec<business::QuickReply> {
        self.backend
            .quick_replies()
            .into_iter()
            .map(|reply| business::QuickReply {
                id: reply.id,
                shortcut: reply.shortcut,
                message: reply.message,
                keywords: reply.keywords,
                count: reply.count,
            })
            .collect()
    }

    /// Seeds the profile and hours drafts from the loaded
    /// own profile, the editor-open rule. A profile that
    /// has not landed seeds nothing.
    fn seed_business_drafts(&mut self) {
        if let business::ProfileLoad::Loaded(profile) = self.business_profile_load() {
            self.business_state.profile_draft = business::ProfileDraft::from_profile(&profile);
            if self.business_state.profile_draft.websites.is_empty() {
                self.business_state.profile_draft.websites.push(String::new());
            }
            self.business_state.hours_draft = business::HoursDraft::from_profile(&profile);
        }
    }

    /// One typing edit into a business form field.
    fn edit_business_field(&mut self, field: business::FieldId, edit: impl FnOnce(&mut String)) {
        let state = &mut self.business_state;
        match field {
            business::FieldId::CatalogSearch => edit(&mut state.catalog_query),
            business::FieldId::OrdersSearch => edit(&mut state.orders_query),
            business::FieldId::CartNote => edit(&mut state.cart.note),
            business::FieldId::AwayMessage => edit(&mut state.away.message),
            business::FieldId::GreetingMessage => edit(&mut state.greeting.message),
            business::FieldId::QuickReplyMessage => edit(&mut state.quick_reply_draft.message),
            business::FieldId::QuickReplyShortcut => edit(&mut state.quick_reply_draft.shortcut),
            business::FieldId::QuickReplyKeywords => edit(&mut state.quick_reply_draft.keywords),
            business::FieldId::LabelName => edit(&mut state.label_draft.name),
            business::FieldId::Profile(profile_field) => {
                let draft = &mut state.profile_draft;
                match profile_field {
                    business::ProfileField::Name => edit(&mut draft.name),
                    business::ProfileField::Description => edit(&mut draft.description),
                    business::ProfileField::Email => edit(&mut draft.email),
                    business::ProfileField::Address => edit(&mut draft.address),
                    // Websites and categories paint their
                    // own rows; hours drills to its page.
                    business::ProfileField::Websites
                    | business::ProfileField::Categories
                    | business::ProfileField::Hours => {}
                }
            }
            business::FieldId::Website(index) => {
                if let Some(site) = state.profile_draft.websites.get_mut(index) {
                    edit(site);
                }
            }
            business::FieldId::HoursOpen(index) => {
                if let Some(day) = state.hours_draft.days.get_mut(index) {
                    edit(&mut day.open);
                }
            }
            business::FieldId::HoursClose(index) => {
                if let Some(day) = state.hours_draft.days.get_mut(index) {
                    edit(&mut day.close);
                }
            }
            business::FieldId::HoursNote => edit(&mut state.hours_draft.note),
            business::FieldId::ProductName => edit(&mut state.product_draft.name),
            business::FieldId::ProductPrice => edit(&mut state.product_draft.price),
            business::FieldId::ProductDescription => edit(&mut state.product_draft.description),
            business::FieldId::ProductLink => edit(&mut state.product_draft.link),
            business::FieldId::ProductCode => edit(&mut state.product_draft.item_code),
        }
    }

    /// A business save settled: release the guard, close
    /// the editor on success, keep the draft and speak
    /// the failure in place otherwise.
    fn settle_business_save(&mut self, success: bool, message: Option<String>) {
        let Some(kind) = self.pending_business_save.take() else {
            return;
        };
        self.business_state.saving = false;
        if success {
            self.business_state.save_failed = None;
            match kind {
                BusinessSaveKind::Hours => {
                    self.business_state.page = business::BusinessPage::Profile;
                    self.seed_business_drafts();
                }
                BusinessSaveKind::Profile => self.seed_business_drafts(),
                BusinessSaveKind::QuickReply | BusinessSaveKind::DeleteQuickReply => {
                    self.business_state.page = business::BusinessPage::QuickReplies;
                }
                BusinessSaveKind::Label | BusinessSaveKind::DeleteLabel => {
                    self.business_state.page = business::BusinessPage::Labels;
                }
            }
        } else {
            self.business_state.save_failed = message;
        }
    }

    fn run_business_delete(&mut self, cx: &mut Context<Self>) {
        let Some(delete) = self.business_delete.take() else {
            return;
        };
        let (kind, result) = match &delete {
            BusinessDelete::QuickReply(id) => {
                (BusinessSaveKind::DeleteQuickReply, self.backend.delete_quick_reply(id))
            }
            BusinessDelete::Label(id) => {
                (BusinessSaveKind::DeleteLabel, self.backend.delete_label(id))
            }
        };
        match result {
            Ok(()) => {
                self.pending_business_save = Some(kind);
                self.business_state.saving = true;
                self.drain_backend_events();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
        cx.notify();
    }

    /// The profile delta the draft states against the
    /// loaded profile: only changed fields, the egui
    /// `build_update` rule (websites deduped and capped
    /// with extras kept, categories by id, name apart).
    fn business_profile_delta(&self) -> Option<BusinessProfileUpdate> {
        let BusinessProfileState::Loaded(profile) = self.backend.own_business_profile() else {
            return None;
        };
        let draft = &self.business_state.profile_draft;
        let text_delta = |form: &str, current: Option<&str>| {
            let form = form.trim();
            let form = (!form.is_empty()).then(|| form.to_owned());
            (form.as_deref() != current).then_some(form)
        };
        let mut websites: Vec<String> = Vec::new();
        for site in draft.websites.iter().map(|site| site.trim()).filter(|s| !s.is_empty()) {
            if !websites.iter().any(|w| w.eq_ignore_ascii_case(site)) {
                websites.push(site.to_owned());
            }
            if websites.len() == business::MAX_WEBSITES {
                break;
            }
        }
        websites.extend(profile.websites.iter().skip(business::MAX_WEBSITES).cloned());
        let directory = self.backend.business_categories().categories;
        let category_id = |name: &str| {
            profile
                .categories
                .iter()
                .find(|c| c.name == name)
                .or_else(|| directory.iter().find(|c| c.name == name))
                .map(|c| c.id.clone())
        };
        let kept: Vec<String> =
            draft.categories.iter().filter_map(|name| category_id(name)).take(3).collect();
        let mut categories = kept;
        for extra in profile.categories.iter().skip(3) {
            if !categories.contains(&extra.id) {
                categories.push(extra.id.clone());
            }
        }
        let current_ids: Vec<String> = profile.categories.iter().map(|c| c.id.clone()).collect();
        let update = BusinessProfileUpdate {
            description: text_delta(&draft.description, Some(&profile.description)),
            email: text_delta(&draft.email, profile.email.as_deref()),
            address: text_delta(&draft.address, profile.address.as_deref()),
            websites: (websites != profile.websites).then_some(websites),
            categories: (categories != current_ids).then_some(categories),
            hours: None,
        };
        Some(update)
    }

    /// The hours delta the draft states, or `None` when
    /// nothing changed (an all-closed seeded week against
    /// no stated hours counts as unchanged, the egui
    /// rule). The timezone rides from the loaded profile;
    /// the note is update-only.
    fn business_hours_delta(&self) -> Option<BusinessProfileUpdate> {
        let BusinessProfileState::Loaded(profile) = self.backend.own_business_profile() else {
            return None;
        };
        let draft = &self.business_state.hours_draft;
        let days: Vec<BusinessDayHours> = draft
            .days
            .iter()
            .map(|day| {
                let (mode, open_minutes, close_minutes) = match day.saved_mode() {
                    business::HoursMode::Open24h => ("open_24h".to_owned(), None, None),
                    business::HoursMode::Specific { open_minutes, close_minutes } => {
                        ("specific_hours".to_owned(), open_minutes, close_minutes)
                    }
                    business::HoursMode::AppointmentOnly => {
                        ("appointment_only".to_owned(), None, None)
                    }
                    business::HoursMode::Closed => ("closed".to_owned(), None, None),
                    business::HoursMode::Unknown(mode) => (mode, None, None),
                };
                BusinessDayHours {
                    day: day.day.name().to_lowercase(),
                    mode,
                    open_minutes,
                    close_minutes,
                }
            })
            .collect();
        let note = draft.note.trim();
        let days_changed = days != profile.hours
            && !(profile.hours.is_empty() && days.iter().all(|d| d.mode == "closed"));
        if !days_changed && note.is_empty() {
            return Some(BusinessProfileUpdate::default());
        }
        Some(BusinessProfileUpdate {
            hours: Some(BusinessHoursUpdate {
                timezone: profile.hours_timezone.clone(),
                note: (!note.is_empty()).then(|| note.to_owned()),
                days,
            }),
            ..BusinessProfileUpdate::default()
        })
    }

    /// Dispatches one business save kind and arms the
    /// in-flight guard; an empty delta closes the editor
    /// without sending, the egui rule.
    fn dispatch_business_save(
        &mut self,
        kind: BusinessSaveKind,
        update: Option<BusinessProfileUpdate>,
        cx: &mut Context<Self>,
    ) {
        let Some(update) = update else {
            self.business_state.save_failed =
                Some("The business profile has not loaded yet.".to_owned());
            cx.notify();
            return;
        };
        if update.is_empty() {
            self.settle_business_save_direct(kind);
            cx.notify();
            return;
        }
        match self.backend.save_own_business_profile(update) {
            Ok(()) => {
                self.pending_business_save = Some(kind);
                self.business_state.saving = true;
                self.business_state.save_failed = None;
                self.drain_backend_events();
            }
            Err(error) => {
                self.business_state.save_failed = Some(error.to_string());
            }
        }
        cx.notify();
    }

    fn settle_business_save_direct(&mut self, kind: BusinessSaveKind) {
        self.pending_business_save = Some(kind);
        self.settle_business_save(true, None);
    }

    fn on_business_action(&mut self, action: BusinessAction, cx: &mut Context<Self>) {
        match &action {
            BusinessAction::Back
                if self.business_browse_chat.is_some()
                    && matches!(
                        self.business_state.page,
                        business::BusinessPage::Catalog | business::BusinessPage::Profile
                    ) =>
            {
                self.close_business_browse(cx);
                return;
            }
            BusinessAction::Back if self.business_state.page.parent().is_none() => {
                self.go(Destination::Chats, cx);
                return;
            }
            BusinessAction::FocusField(field) => {
                self.text_target = TextTarget::Business(*field);
                self.business_state.apply(action);
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
                return;
            }
            BusinessAction::OpenPage(page) => {
                // Entering a page asks for its data and
                // seeds its editor, the native entry rule.
                match page {
                    business::BusinessPage::Profile | business::BusinessPage::Hours => {
                        match self.business_browse_chat {
                            Some(chat_id) => {
                                let _ = self.backend.request_business_profile(chat_id, false);
                            }
                            None => {
                                let _ = self.backend.request_own_business_profile(false);
                                let _ = self.backend.request_business_categories();
                                self.seed_business_drafts();
                            }
                        }
                        self.drain_backend_events();
                    }
                    business::BusinessPage::Catalog => {
                        let _ =
                            self.backend.request_business_catalog(self.business_browse_chat, false);
                        let _ =
                            self.backend.request_business_collections(self.business_browse_chat);
                        self.drain_backend_events();
                    }
                    _ => {}
                }
                self.business_state.apply(action);
                cx.notify();
                return;
            }
            BusinessAction::AddToCart(product_id) => {
                let catalog = self.business_catalog_data();
                let product = catalog
                    .products
                    .iter()
                    .chain(
                        catalog
                            .collections
                            .as_deref()
                            .unwrap_or_default()
                            .iter()
                            .flat_map(|collection| collection.products.iter()),
                    )
                    .find(|product| &product.id == product_id)
                    .cloned();
                match product {
                    Some(product) if product.purchasable() => {
                        self.business_state.cart.add(product);
                        self.business_state.page = business::BusinessPage::Cart;
                        cx.notify();
                    }
                    Some(_) => {
                        self.toast(
                            ToastKind::Info,
                            "This item cannot be added to the cart",
                            None,
                            cx,
                        );
                    }
                    None => self.unavailable("Add to cart", cx),
                }
                return;
            }
            BusinessAction::EditQuickReply(id) => {
                self.business_state.quick_reply_draft = match id {
                    Some(id) => self
                        .backend
                        .quick_replies()
                        .into_iter()
                        .find(|reply| &reply.id == id)
                        .map(|reply| {
                            business::QuickReplyDraft::from_reply(&business::QuickReply {
                                id: reply.id,
                                shortcut: reply.shortcut,
                                message: reply.message,
                                keywords: reply.keywords,
                                count: reply.count,
                            })
                        })
                        .unwrap_or_default(),
                    None => business::QuickReplyDraft::default(),
                };
                self.business_state.save_failed = None;
                self.business_state.page = business::BusinessPage::QuickReplyEditor;
                cx.notify();
                return;
            }
            BusinessAction::EditLabel(id) => {
                self.business_state.label_draft = match id {
                    Some(id) => self
                        .backend
                        .labels()
                        .into_iter()
                        .find(|label| &label.id == id)
                        .map(|label| business::LabelDraft {
                            id: Some(label.id),
                            name: label.name,
                            color: label.color,
                        })
                        .unwrap_or_default(),
                    None => business::LabelDraft::default(),
                };
                self.business_state.save_failed = None;
                self.business_state.page = business::BusinessPage::LabelEditor;
                cx.notify();
                return;
            }
            BusinessAction::EditCatalogItem(id) => {
                self.business_state.product_draft = match id {
                    Some(id) => self
                        .business_catalog_data()
                        .products
                        .into_iter()
                        .find(|product| &product.id == id)
                        .map(|product| business::ProductDraft {
                            price: product
                                .effective_price_1000()
                                .map(|price| {
                                    business::format_money(
                                        price,
                                        product.price_currency.as_deref().unwrap_or_default(),
                                    )
                                })
                                .unwrap_or_default(),
                            id: Some(product.id),
                            name: product.name.unwrap_or_default(),
                            description: product.description.unwrap_or_default(),
                            link: String::new(),
                            item_code: String::new(),
                            hidden: product.hidden,
                        })
                        .unwrap_or_default(),
                    None => business::ProductDraft::default(),
                };
                self.business_state.page = business::BusinessPage::CatalogItemEditor;
                cx.notify();
                return;
            }
            BusinessAction::FilterByLabel(id) => {
                // The label's chats paint on the search
                // family's label page, the standing label
                // chat surface.
                self.open_search_page(search::SearchPage::LabelChats(id.clone()), cx);
                return;
            }
            BusinessAction::OpenOrder(order_id) => {
                if let Some(summary) = self
                    .backend
                    .business_orders()
                    .into_iter()
                    .find(|order| &order.order_id == order_id)
                {
                    let _ = self.backend.request_business_order(summary.chat_id, order_id);
                    self.drain_backend_events();
                }
                self.business_state.apply(action);
                cx.notify();
                return;
            }
            _ => {}
        }
        if self.business_state.apply(action.clone()) {
            cx.notify();
            return;
        }
        match action {
            BusinessAction::RetryCatalog => {
                let _ = self.backend.request_business_catalog(self.business_browse_chat, false);
                self.drain_backend_events();
                cx.notify();
            }
            BusinessAction::LoadMoreCatalog => {
                let _ = self.backend.request_business_catalog(self.business_browse_chat, true);
                self.drain_backend_events();
                cx.notify();
            }
            BusinessAction::RetryCollections => {
                let _ = self.backend.request_business_collections(self.business_browse_chat);
                self.drain_backend_events();
                cx.notify();
            }
            BusinessAction::RetryOrder => {
                if let Some(order_id) = self.business_state.open_order_id.clone() {
                    if let Some(summary) = self
                        .backend
                        .business_orders()
                        .into_iter()
                        .find(|order| order.order_id == order_id)
                    {
                        let _ = self.backend.request_business_order(summary.chat_id, &order_id);
                        self.drain_backend_events();
                    }
                }
                cx.notify();
            }
            BusinessAction::RetryProfile => {
                match self.business_browse_chat {
                    Some(chat_id) => {
                        let _ = self.backend.request_business_profile(chat_id, true);
                    }
                    None => {
                        let _ = self.backend.request_own_business_profile(true);
                    }
                }
                self.drain_backend_events();
                cx.notify();
            }
            BusinessAction::MessageBusiness(product_id) => {
                // The message action opens the business's
                // chat (the browsed chat, or the self chat
                // for the own catalog) with the product
                // named in the composer draft; no
                // product-message command stands in the
                // contract to quote it on the wire.
                let catalog = self.business_catalog_data();
                let name = catalog
                    .products
                    .into_iter()
                    .chain(
                        catalog
                            .collections
                            .unwrap_or_default()
                            .into_iter()
                            .flat_map(|collection| collection.products),
                    )
                    .find(|product| product.id == product_id)
                    .and_then(|product| product.name);
                let opened = match self.business_browse_chat {
                    Some(chat_id) => Ok(chat_id),
                    None => self.backend.open_self_chat(),
                };
                match opened {
                    Ok(chat_id) => {
                        self.drain_backend_events();
                        self.refresh_view();
                        if let Some(name) = name {
                            let _ = self.backend.set_draft(chat_id, &name);
                        }
                        self.activate_chat(chat_id, cx);
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            BusinessAction::OpenLink(target) => {
                cx.open_url(&target);
            }
            BusinessAction::ShareProfile => {
                // The desktop share: copy the profile's
                // first website, the egui channel share
                // rule. No link stands without one.
                let standing = match self.business_browse_chat {
                    Some(chat_id) => self.backend.business_profile(chat_id),
                    None => self.backend.own_business_profile(),
                };
                let link = match standing {
                    BusinessProfileState::Loaded(profile) => profile
                        .websites
                        .iter()
                        .find_map(|site| business::website_target(site.trim())),
                    _ => None,
                };
                match link {
                    Some(link) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
                        self.toast(ToastKind::Info, "Link copied", None, cx);
                    }
                    None => self.unavailable("Share profile", cx),
                }
            }
            BusinessAction::EditProfileField(field) => {
                self.seed_business_drafts();
                if field == business::ProfileField::Hours {
                    self.business_state.page = business::BusinessPage::Hours;
                } else {
                    self.text_target = TextTarget::Business(business::FieldId::Profile(field));
                    self.pending_focus = PendingFocus::Shell;
                }
                cx.notify();
            }
            BusinessAction::SaveProfile => {
                if let Some(error) = self.business_state.profile_draft.validation_error() {
                    self.business_state.save_failed = Some(error.to_owned());
                    cx.notify();
                    return;
                }
                // The name is the account name and saves
                // through the push-name path, never the
                // business delta.
                let name = self.business_state.profile_draft.name.trim().to_owned();
                let mut name_dispatched = false;
                if name != self.model().settings.profile_name.trim() {
                    let mut settings = self.backend.settings();
                    settings.profile_name = name;
                    if let Err(error) = self.backend.update_settings(settings) {
                        self.business_state.save_failed = Some(error.to_string());
                        cx.notify();
                        return;
                    }
                    // The name settles on the backend's
                    // profile answer, not on dispatch; the
                    // business guard releases there when no
                    // business delta stands beside it.
                    self.business_name_save_pending = true;
                    name_dispatched = true;
                    self.drain_backend_events();
                }
                let delta = self.business_profile_delta();
                if name_dispatched && delta.as_ref().is_some_and(|delta| delta.is_empty()) {
                    if self.business_name_save_pending {
                        self.pending_business_save = Some(BusinessSaveKind::Profile);
                        self.business_state.saving = true;
                        self.business_state.save_failed = None;
                    }
                    cx.notify();
                } else {
                    self.dispatch_business_save(BusinessSaveKind::Profile, delta, cx);
                }
            }
            BusinessAction::SaveHours => {
                if let Some(error) = self.business_state.hours_draft.validation_error() {
                    self.business_state.save_failed = Some(error.to_owned());
                    cx.notify();
                    return;
                }
                let delta = self.business_hours_delta();
                self.dispatch_business_save(BusinessSaveKind::Hours, delta, cx);
            }
            BusinessAction::SaveQuickReply => {
                let draft = self.business_state.quick_reply_draft.clone();
                if let Some(error) = draft.validation_error() {
                    self.business_state.save_failed = Some(error.to_owned());
                    cx.notify();
                    return;
                }
                let keywords: Vec<String> = draft
                    .keywords
                    .split(',')
                    .map(|keyword| keyword.trim().to_owned())
                    .filter(|keyword| !keyword.is_empty())
                    .collect();
                match self.backend.save_quick_reply(
                    draft.id.as_deref(),
                    &draft.shortcut,
                    &draft.message,
                    &keywords,
                ) {
                    Ok(_) => {
                        // Optimistic apply settles at once;
                        // a wire failure rolls back and
                        // speaks through ActionFailed.
                        self.business_state.save_failed = None;
                        self.business_state.page = business::BusinessPage::QuickReplies;
                        self.drain_backend_events();
                    }
                    Err(error) => {
                        self.business_state.save_failed = Some(error.to_string());
                    }
                }
                cx.notify();
            }
            BusinessAction::DeleteQuickReply => {
                if let Some(id) = self.business_state.quick_reply_draft.id.clone() {
                    self.business_delete = Some(BusinessDelete::QuickReply(id));
                    self.open_confirm(
                        "Delete quick reply?",
                        "This quick reply will be deleted.",
                        "Delete",
                        true,
                        ConfirmAction::DeleteBusiness,
                        cx,
                    );
                }
            }
            BusinessAction::SaveLabel => {
                let draft = self.business_state.label_draft.clone();
                let standing = self.label_props();
                if let Some(error) = draft.validation_error(&standing) {
                    self.business_state.save_failed = Some(error.to_owned());
                    cx.notify();
                    return;
                }
                match self.backend.save_label(draft.id.as_deref(), &draft.name, draft.color) {
                    Ok(_) => {
                        self.pending_business_save = Some(BusinessSaveKind::Label);
                        self.business_state.saving = true;
                        self.business_state.save_failed = None;
                        self.drain_backend_events();
                    }
                    Err(error) => {
                        self.business_state.save_failed = Some(error.to_string());
                    }
                }
                cx.notify();
            }
            BusinessAction::DeleteLabel => {
                if let Some(id) = self.business_state.label_draft.id.clone() {
                    self.business_delete = Some(BusinessDelete::Label(id));
                    self.open_confirm(
                        "Delete label?",
                        "This label will be deleted.",
                        "Delete",
                        true,
                        ConfirmAction::DeleteBusiness,
                        cx,
                    );
                }
            }
            // No linked-device command stands behind these
            // in the backend contract; each names its
            // reason instead of pretending to work.
            BusinessAction::PlaceOrder => {
                self.toast(
                    ToastKind::Info,
                    "Placing an order is not available on linked devices yet",
                    None,
                    cx,
                );
            }
            BusinessAction::SetOrderAccepted(_) => {
                self.toast(
                    ToastKind::Info,
                    "Updating an order is not available on linked devices yet",
                    None,
                    cx,
                );
            }
            BusinessAction::AddContact => {
                // No contact-save command stands in the
                // contract; say which wall was hit.
                let words = if self.business_browse_chat.is_some() {
                    "Saving a contact is not available in this build yet"
                } else {
                    "This is your own business profile"
                };
                self.toast(ToastKind::Info, words, None, cx);
            }
            BusinessAction::SaveCatalogItem | BusinessAction::DeleteCatalogItem => {
                self.toast(
                    ToastKind::Info,
                    "Editing the catalog is not available on linked devices yet",
                    None,
                    cx,
                );
            }
            BusinessAction::SaveAutoMessage(_) | BusinessAction::SetRecipients { .. } => {
                self.toast(
                    ToastKind::Info,
                    "Automatic messages are not available on linked devices yet",
                    None,
                    cx,
                );
            }
            BusinessAction::AddPaymentMethod
            | BusinessAction::OpenPaymentMethod(_)
            | BusinessAction::OpenPaymentRecord(_) => {
                self.unavailable("Payments", cx);
            }
            _ => self.unavailable("Business action", cx),
        }
    }

    // -- deep modules: shared mapping --------------------------------------
    // Status, channels, communities, new chat, search and
    // calls paint their deep modules in the panel (business
    // above already does). Each handler follows the same
    // contract: the module's `apply` settles its local half,
    // the shell runs the caller half against the backend or
    // its shell-local overrides, and what has no backing
    // yet settles through the module's failure note or an
    // honest toast, never silence.

    fn snapshot_now_unix(&self) -> i64 {
        snapshot_unix(self.model().now_minutes())
    }

    /// The direct chat carrying this display name, when the
    /// roster has one; status authors and call peers resolve
    /// their identity through it.
    fn direct_chat_id(&self, name: &str) -> Option<ChatId> {
        self.model()
            .chats()
            .iter()
            .find(|chat| chat.kind == ChatKind::Direct && chat.name == name)
            .map(|chat| chat.id)
    }

    /// Row time in the caller's words: the clock today, the
    /// day label before that.
    fn time_label(&self, minutes: i64) -> String {
        let now = self.model().now_minutes();
        if minutes.div_euclid(24 * 60) == now.div_euclid(24 * 60) {
            crate::model::format_clock(minutes)
        } else {
            crate::model::format_day_label(minutes, now)
        }
    }

    /// Starred messages across every chat, newest first:
    /// the search and new-chat starred pages share the rows.
    fn starred_items(&self) -> Vec<search::StarredItem> {
        let mut items = Vec::new();
        for chat in self.model().chats() {
            for message in self.model().messages_for(chat.id) {
                if !message.starred {
                    continue;
                }
                items.push((
                    message.sent_at,
                    search::StarredItem {
                        chat_id: chat.id,
                        message_id: message.id,
                        chat_name: chat.name.clone(),
                        sender_label: self.sender_label(chat, message),
                        body: message.preview(),
                        date_label: crate::model::format_day_label(
                            message.sent_at,
                            self.model().now_minutes(),
                        ),
                        kind: hit_kind(message),
                        outgoing: message.is_outgoing(),
                    },
                ));
            }
        }
        items.sort_by_key(|(sent_at, _)| std::cmp::Reverse(*sent_at));
        items.into_iter().map(|(_, item)| item).collect()
    }

    fn sender_label(
        &self,
        chat: &crate::model::Chat,
        message: &crate::model::Message,
    ) -> Option<String> {
        match &message.sender {
            Sender::Me => Some(self.label("chat.you", "You").to_owned()),
            Sender::Other(name) if chat.is_group() => Some(name.clone()),
            Sender::Other(_) => None,
        }
    }

    /// Blocked contacts for the search and new-chat blocked
    /// pages, keyed by the chat id the unblock echoes back.
    fn blocked_items(&self) -> Vec<search::BlockedItem> {
        self.backend
            .blocked_contacts()
            .into_iter()
            .map(|contact| search::BlockedItem {
                id: contact.chat_id.0.to_string(),
                name: contact.name,
                detail: (!contact.detail.is_empty()).then_some(contact.detail),
            })
            .collect()
    }

    fn unblock_chat_id(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(chat_id) = parse_chat_id(id) {
            match self.backend.set_blocked(chat_id, false) {
                Ok(()) => {
                    self.drain_backend_events();
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            }
        }
    }

    fn unstar_message(&mut self, message_id: MessageId) {
        let starred = self.model().chats().iter().any(|chat| {
            self.model()
                .messages_for(chat.id)
                .iter()
                .any(|message| message.id == message_id && message.starred)
        });
        if starred {
            self.toggle_starred(message_id);
            self.refresh_rows(RowsRefresh::Remeasure);
        }
    }

    // -- status -------------------------------------------------------------

    /// One port status update as the status module
    /// paints it: kind, bytes and fetch state whole, the
    /// author keyed by address, the photo from the
    /// roster row the address names.
    fn status_item(
        &self,
        update: &StatusUpdate,
        contact_chats: &HashMap<String, ChatId>,
    ) -> status::StatusItem {
        let author_chat = contact_chats
            .get(&update.author_address)
            .copied()
            .or_else(|| self.direct_chat_id(&update.author))
            .and_then(|id| self.model().chat(id));
        let image = update
            .media_bytes
            .as_deref()
            .and_then(crate::avatar::media_source)
            .or_else(|| update.thumbnail.as_deref().and_then(crate::avatar::media_source));
        let fetch = match update.media_fetch {
            ModelStatusFetch::Ready => status::MediaFetch::Ready,
            ModelStatusFetch::Idle | ModelStatusFetch::Loading => status::MediaFetch::Loading,
            ModelStatusFetch::Failed => status::MediaFetch::Failed,
        };
        let kind = match &update.kind {
            ModelStatusKind::Text { background_argb, font } => status::StatusKind::Text {
                body: update.caption.clone(),
                background_argb: *background_argb,
                font: *font,
            },
            ModelStatusKind::Photo => {
                status::StatusKind::Photo { image, caption: update.caption.clone(), fetch }
            }
            ModelStatusKind::Video { seconds } => status::StatusKind::Video {
                poster: image,
                caption: update.caption.clone(),
                seconds: *seconds,
                fetch,
                playback: self
                    .status_video
                    .as_ref()
                    .filter(|stage| stage.key() == update.id.0.to_string())
                    .map(|stage| {
                        let transport = stage.transport();
                        status::VideoPlayback {
                            frame: stage.frame(),
                            playing: transport.playing,
                            position_secs: transport.position_secs,
                            duration_secs: transport.duration_secs,
                            muted: transport.muted,
                            fullscreen: self.window_fullscreen,
                            failed: stage
                                .failed()
                                .map(|error| video_stage::video_error_text(error, self.locale)),
                            audio_note: stage
                                .audio_note()
                                .map(|error| video_stage::video_error_text(error, self.locale)),
                            // A status video is never a
                            // looping GIF: egui passes no
                            // GIF standing to this stage.
                            gif_loop: false,
                        }
                    }),
            },
            ModelStatusKind::Voice { seconds } => status::StatusKind::Voice { seconds: *seconds },
            ModelStatusKind::Other(label) => status::StatusKind::Other { label: label.clone() },
        };
        status::StatusItem {
            id: update.id.0.to_string(),
            author_id: update.author_address.clone(),
            author_name: update.author.clone(),
            author_photo: author_chat.and_then(chat_photo_source),
            kind,
            posted_at: snapshot_unix(update.posted_at),
            viewed: update.seen,
            muted: update.author_muted,
            // Viewed-by, name-resolved: the roster chat
            // the address names, else a direct chat under
            // that name (the demo identity), else the
            // masked identifier, never the raw address.
            viewers: update
                .viewers
                .iter()
                .map(|viewer| status::StatusViewer {
                    name: contact_chats
                        .get(&viewer.address)
                        .and_then(|id| self.model().chat(*id))
                        .map(|chat| chat.name.clone())
                        .or_else(|| {
                            self.direct_chat_id(&viewer.address)
                                .and_then(|id| self.model().chat(id))
                                .map(|chat| chat.name.clone())
                        })
                        .unwrap_or_else(|| {
                            if viewer.address.contains('@') {
                                member_fallback_label(&viewer.address)
                            } else {
                                viewer.address.clone()
                            }
                        }),
                    viewed_at: snapshot_unix(viewer.viewed_at),
                })
                .collect(),
            reactions: update.reactions.clone(),
            my_reaction: update.my_reaction.map(|emoji| emoji.to_string()),
        }
    }

    /// The status surfaces' frame data, all from the
    /// port: feed, my own updates, the audience picker
    /// contacts, the standing privacy record (the
    /// contacts default paints until the fetch lands),
    /// and the emoji catalog.
    fn status_data(&self) -> StatusFrameData {
        let port_contacts = self.backend.status_contacts();
        let contact_chats: HashMap<String, ChatId> = port_contacts
            .iter()
            .filter_map(|contact| contact.chat_id.map(|chat_id| (contact.id.clone(), chat_id)))
            .collect();
        let feed = self
            .backend
            .statuses()
            .iter()
            .map(|update| self.status_item(update, &contact_chats))
            .collect();
        let mine = self
            .backend
            .own_statuses()
            .iter()
            .map(|update| self.status_item(update, &contact_chats))
            .collect();
        let contacts = port_contacts
            .into_iter()
            .map(|contact| status::StatusContact {
                photo: contact
                    .chat_id
                    .and_then(|id| self.model().chat(id))
                    .and_then(chat_photo_source),
                id: contact.id,
                name: contact.name,
            })
            .collect();
        let audience =
            self.backend.status_audience().map_or_else(status::AudienceRecord::default, |record| {
                status::AudienceRecord {
                    mode: match record.mode {
                        StatusAudienceMode::Contacts => status::AudienceMode::Contacts,
                        StatusAudienceMode::Except => status::AudienceMode::Except,
                        StatusAudienceMode::ShareWith => status::AudienceMode::ShareWith,
                        StatusAudienceMode::CloseFriends => status::AudienceMode::CloseFriends,
                    },
                    list: record.list,
                    share_facebook: record.share_facebook,
                    share_instagram: record.share_instagram,
                }
            });
        let emoji = emoji_entries()
            .into_iter()
            .map(|entry| status::EmojiEntry { glyph: entry.glyph, keywords: entry.name })
            .collect();
        StatusFrameData { feed, mine, contacts, audience, emoji }
    }

    fn status_props<'a>(
        &'a self,
        theme: Theme,
        data: &'a StatusFrameData,
        load: &'a status::FeedLoad,
    ) -> status::StatusProps<'a> {
        status::StatusProps {
            theme,
            locale: self.locale,
            state: &self.status_state,
            mine: &data.mine,
            feed: &data.feed,
            contacts: &data.contacts,
            audience: &data.audience,
            my_name: &self.model().settings.profile_name,
            my_photo: self.own_photo.as_ref().map(|(_, source)| source),
            load,
            emoji: &data.emoji,
            emoji_tabs: &[],
            now_unix: self.snapshot_now_unix(),
            tz_offset_minutes: 0,
            width: self.platform.window.width,
            height: self.platform.window.height,
        }
    }

    fn status_element(&mut self, theme: Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let data = self.status_data();
        let load = status::FeedLoad::Ready;
        let props = self.status_props(theme, &data, &load);
        if self.platform.mode == LayoutMode::Portrait
            && self.status_state.page == status::Page::Feed
        {
            // Portrait Updates: the status cards over the
            // channels panel, the phone anatomy. The privacy
            // page and picker keep the panel form.
            let section = status::render_portrait(&props, "", cx, Self::on_status_action);
            let channels = self.channels_element(theme, None, cx);
            return div()
                .w_full()
                .h_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(section)
                .child(div().flex_1().overflow_hidden().child(channels))
                .into_any_element();
        }
        status::render(&props, cx, Self::on_status_action).into_any_element()
    }

    /// The Share status placeholder for the right pane
    /// while Status stands in two-pane mode.
    fn status_placeholder_element(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let data = self.status_data();
        let load = status::FeedLoad::Ready;
        let props = self.status_props(theme, &data, &load);
        status::render_placeholder(&props, cx, Self::on_status_action).into_any_element()
    }

    fn status_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.status_state.overlay_open() {
            return None;
        }
        let data = self.status_data();
        let load = status::FeedLoad::Ready;
        let props = self.status_props(theme, &data, &load);
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .child(status::render_overlay(&props, cx, Self::on_status_action)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// The viewer's shown item, once per item: a feed
    /// item marks viewed, and a media item starts its
    /// byte fetch, the caller half of opening and
    /// stepping a run.
    fn sync_status_shown(&mut self) {
        let Some(viewer) = &self.status_state.viewer else {
            return;
        };
        let (mine, author_id, index, shown_id) =
            (viewer.mine, viewer.author_id.clone(), viewer.index, viewer.shown_id.clone());
        let data = self.status_data();
        let run = if mine {
            status::status_run(&data.mine, None, self.snapshot_now_unix())
        } else {
            status::status_run(&data.feed, author_id.as_deref(), self.snapshot_now_unix())
        };
        let Some(item) = run.get(index.min(run.len().saturating_sub(1))) else {
            return;
        };
        if shown_id.as_deref() == Some(item.id.as_str()) {
            return;
        }
        let id = item.id.clone();
        if let Ok(raw) = id.parse::<u32>() {
            if !mine {
                let _ = self.backend.mark_status_seen(StatusId(raw));
            }
            let _ = self.backend.fetch_status_media(StatusId(raw), false);
            self.drain_backend_events();
        }
        self.status_state.note_shown(&id);
    }

    /// Closes the status video stage, retiring its
    /// held frame for atlas eviction on the next
    /// render. Every path that drops the stage goes
    /// through here, never a bare assignment, so a
    /// viewed video leaves no tile behind.
    fn drop_status_video(&mut self) {
        retire_stage_frame(
            self.status_video.take(),
            &mut self.status_video_retired,
            VideoStage::into_retired_frame,
        );
    }

    /// Closes the conversation video stage, retiring
    /// its held frame for atlas eviction on the next
    /// render. Every path that drops the stage goes
    /// through here, never a bare assignment, so a
    /// viewed conversation video leaves no tile
    /// behind, the status stage's rule.
    fn drop_conv_video(&mut self) {
        retire_stage_frame(
            self.conv_video.take(),
            &mut self.conv_video_retired,
            VideoStage::into_retired_frame,
        );
    }

    /// The shown item's video stage, kept in step with
    /// the viewer: a video item whose fetched source has
    /// landed starts its player (paused on the first
    /// frame, the egui rule), stepping away or closing
    /// drops it and stops the worker. Runs on the status
    /// cadence, so a source landing mid-view starts
    /// within a tick.
    fn sync_status_video_player(&mut self) {
        let shown = self.status_state.viewer.as_ref().map(|viewer| {
            let data = self.status_data();
            let run = if viewer.mine {
                status::status_run(&data.mine, None, self.snapshot_now_unix())
            } else {
                status::status_run(
                    &data.feed,
                    viewer.author_id.as_deref(),
                    self.snapshot_now_unix(),
                )
            };
            run.get(viewer.index.min(run.len().saturating_sub(1))).map(|item| {
                let seconds = match &item.kind {
                    status::StatusKind::Video { seconds, .. } => Some(*seconds),
                    _ => None,
                };
                (item.id.clone(), seconds)
            })
        });
        let Some(Some((id, Some(seconds)))) = shown else {
            self.drop_status_video();
            return;
        };
        if self.status_video.as_ref().is_some_and(|stage| stage.key() == id) {
            return;
        }
        let feed = self.backend.statuses();
        let mine = self.backend.own_statuses();
        let source = id.parse::<u32>().ok().and_then(|raw| {
            feed.iter()
                .chain(mine.iter())
                .find(|update| update.id == StatusId(raw))
                .and_then(|update| update.video_source.clone())
        });
        // Stepping to another item closes the old stage
        // first, evicting its last frame's tile.
        self.drop_status_video();
        self.status_video = source.map(|source| {
            let source = match source {
                StatusVideoSource::File(path) => video::VideoSource::File(path),
                StatusVideoSource::Bytes(bytes) => video::VideoSource::Bytes(bytes.to_vec()),
            };
            VideoStage::start(id, source, seconds)
        });
    }

    /// Drive the video stage on the frame cadence while
    /// it stands: pump the player, freeze it with the
    /// viewer's pause reasons, repaint on a new frame or
    /// a moving clock. The task ends with the stage.
    fn ensure_status_video_timer(&mut self, cx: &mut Context<Self>) {
        if self.status_video.is_none() {
            self.status_video_timer = None;
            return;
        }
        if self.status_video_timer.is_some() {
            return;
        }
        self.status_video_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(33)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.status_state.viewer.is_none() || shell.status_video.is_none() {
                        shell.drop_status_video();
                        shell.status_video_timer = None;
                        return false;
                    }
                    let paused =
                        shell.status_state.viewer.as_ref().is_some_and(|viewer| viewer.paused())
                            || shell.status_state.delete_confirm.is_some()
                            || shell.media_overlay == Some(MediaOverlay::Forward);
                    if let Some(stage) = &mut shell.status_video {
                        stage.sync_viewer_paused(paused);
                        let changed = stage.pump(cx);
                        if changed || stage.transport().playing {
                            cx.notify();
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// Drive the viewer clock on the progress cadence while
    /// a run stands; the task ends with the viewer.
    fn ensure_status_timer(&mut self, cx: &mut Context<Self>) {
        if self.status_state.viewer.is_none() {
            self.status_timer = None;
            return;
        }
        if self.status_timer.is_some() {
            return;
        }
        self.status_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.status_state.viewer.is_none() {
                        shell.status_timer = None;
                        return false;
                    }
                    let data = shell.status_data();
                    let (mine, author_id) = shell
                        .status_state
                        .viewer
                        .as_ref()
                        .map_or((false, None), |v| (v.mine, v.author_id.clone()));
                    let run = if mine {
                        status::status_run(&data.mine, None, shell.snapshot_now_unix())
                    } else {
                        status::status_run(
                            &data.feed,
                            author_id.as_deref(),
                            shell.snapshot_now_unix(),
                        )
                    };
                    let seconds = shell
                        .status_state
                        .viewer
                        .as_ref()
                        .and_then(|viewer| run.get(viewer.index.min(run.len().saturating_sub(1))))
                        .map(|item| item.view_seconds())
                        .unwrap_or(status::VIEW_SECONDS);
                    // The forward picker stands over the
                    // viewer from its menu row: the run
                    // holds while the picker does, the menu
                    // pause rule carried over.
                    let tick = if shell.media_overlay == Some(MediaOverlay::Forward) {
                        status::ViewerTick::Playing
                    } else {
                        shell.status_state.tick_viewer(0.1, run.len(), seconds)
                    };
                    if matches!(tick, status::ViewerTick::Advanced(_)) {
                        shell.sync_status_shown();
                    }
                    shell.sync_status_video_player();
                    shell.ensure_status_video_timer(cx);
                    if shell.status_state.viewer.is_none() {
                        // The run ended on its own and the
                        // tick closed the viewer: fullscreen
                        // leaves with it, the egui stage's
                        // rule, not just on a close press.
                        shell.status_timer = None;
                        shell.exit_window_fullscreen(cx);
                        cx.notify();
                        return false;
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// Open the platform file picker for a status media
    /// post and stage what it returns in the composer;
    /// a wrong kind or an unreadable file refuses inside
    /// the composer, named, the egui picker's rule.
    fn prompt_status_media(&mut self, cx: &mut Context<Self>) {
        let prompt = platform::prompt_attach_files(cx, platform::AttachPick::StatusMedia);
        cx.spawn(async move |this, cx| match prompt.await {
            Ok(Some(selection)) => {
                this.update(cx, |shell, cx| shell.stage_status_selection(selection, cx)).ok();
            }
            Ok(None) => {}
            Err(error) => {
                this.update(cx, |shell, cx| {
                    shell.status_state.open_composer_error(error);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Stage the picked status file: kind and MIME from
    /// the extension (a GIF posts as a photo, the egui
    /// rule), the JPEG thumbnail made here for a photo,
    /// and a video's duration probed from its movie
    /// header. A video carries no poster in this shell
    /// yet; the post states none rather than inventing
    /// one.
    fn stage_status_selection(
        &mut self,
        selection: platform::AttachSelection,
        cx: &mut Context<Self>,
    ) {
        if let Some(refused) = selection.refused.first() {
            let error = match refused.refusal {
                platform::AttachRefusal::WrongKind(_) => {
                    status::s("updates.media_kind_error", self.locale).to_owned()
                }
                _ => status::s("updates.media_read_error", self.locale).to_owned(),
            };
            self.status_state.open_composer_error(error);
            cx.notify();
            return;
        }
        let Some(file) = selection.staged.into_iter().next() else {
            return;
        };
        let name = file
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_owned());
        let video = file.kind == platform::AttachFileKind::Video;
        let data = match std::fs::read(&file.path) {
            Ok(data) if !data.is_empty() => data,
            _ => {
                self.status_state.open_composer_error(
                    status::s("updates.media_read_error", self.locale).to_owned(),
                );
                cx.notify();
                return;
            }
        };
        let ext = file
            .path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let mime = if video {
            format!("video/{ext}")
        } else {
            format!("image/{}", if ext == "jpg" { "jpeg" } else { ext.as_str() })
        };
        let thumbnail = if video { Vec::new() } else { status_jpeg_thumbnail(&data) };
        let seconds = if video { status_video_seconds(&data) } else { 0 };
        let size_label = file.size_bytes.map_or_else(String::new, format_bytes);
        let image = (!video).then(|| {
            crate::asset_cache::resource_source(
                file.path.clone(),
                crate::asset_cache::ImageClass::Media,
            )
        });
        self.status_staged =
            Some(StagedStatusFile { name: name.clone(), video, mime, data, thumbnail, seconds });
        self.status_state.open_media_composer(status::StagedMedia {
            name,
            size_label,
            video,
            image,
        });
        cx.notify();
    }

    /// Write one status-privacy change through the port,
    /// merged over the standing record so an audience
    /// edit keeps the cross-post flags and a cross-post
    /// toggle keeps the audience, the egui editors' rule.
    /// A refusal toasts and the rows repaint from the
    /// record the port still holds.
    fn write_status_privacy(
        &mut self,
        mode: status::AudienceMode,
        list: Vec<String>,
        share_facebook: Option<bool>,
        share_instagram: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let mode = match mode {
            status::AudienceMode::Contacts => StatusAudienceMode::Contacts,
            status::AudienceMode::Except => StatusAudienceMode::Except,
            status::AudienceMode::ShareWith => StatusAudienceMode::ShareWith,
            status::AudienceMode::CloseFriends => StatusAudienceMode::CloseFriends,
        };
        match self.backend.set_status_privacy(mode, &list, share_facebook, share_instagram) {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    fn on_status_action(&mut self, action: StatusAction, cx: &mut Context<Self>) {
        if let StatusAction::FocusField(field) = action {
            self.text_target = TextTarget::Status(field);
            self.status_state.set_reply_focused(field == status::Field::Reply);
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
            return;
        }
        // Surfaces that read the audience ask for the
        // record first; the fetch is once per session.
        if matches!(
            action,
            StatusAction::OpenPrivacy
                | StatusAction::OpenAudienceSheet
                | StatusAction::CreateText
                | StatusAction::CreateMedia
                | StatusAction::MyStatusBadge
        ) {
            let _ = self.backend.fetch_status_privacy();
        }
        // The staged file goes with its chip or the
        // composer, unless a post is in flight under it.
        if matches!(action, StatusAction::RemoveStaged | StatusAction::CloseComposer)
            && !self.status_state.composer.as_ref().is_some_and(|composer| composer.posting)
        {
            self.status_staged = None;
        }
        let status_viewer_was_open = self.status_state.viewer.is_some();
        let settled = self.status_state.apply(&action, self.locale);
        if matches!(
            action,
            StatusAction::OpenAuthor { .. }
                | StatusAction::MyStatusRow { .. }
                | StatusAction::ViewerStep { .. }
                | StatusAction::ViewerStageTap { .. }
        ) {
            self.sync_status_shown();
        }
        if settled {
            if self.status_state.viewer.is_none() {
                self.drop_status_video();
                if status_viewer_was_open {
                    // Leaving the viewer leaves fullscreen
                    // too, the egui stage's rule.
                    self.exit_window_fullscreen(cx);
                }
            }
            self.sync_status_video_player();
            self.ensure_status_timer(cx);
            self.ensure_status_video_timer(cx);
            cx.notify();
            return;
        }
        match action {
            StatusAction::VideoTogglePlay => {
                if let Some(stage) = &mut self.status_video {
                    stage.apply(VideoTransportAction::TogglePlay);
                }
                cx.notify();
            }
            StatusAction::VideoSeek(target) => {
                if let Some(stage) = &mut self.status_video {
                    stage.apply(VideoTransportAction::Seek(target));
                }
                cx.notify();
            }
            StatusAction::VideoToggleMute => {
                if let Some(stage) = &mut self.status_video {
                    stage.apply(VideoTransportAction::ToggleMute);
                }
                cx.notify();
            }
            StatusAction::VideoToggleFullscreen => self.toggle_window_fullscreen(cx),
            StatusAction::CreateMedia => self.prompt_status_media(cx),
            StatusAction::ToggleMuteAuthor { author_id } => {
                let muted = self
                    .backend
                    .statuses()
                    .iter()
                    .find(|update| update.author_address == author_id)
                    .is_some_and(|update| update.author_muted);
                match self.backend.set_status_author_muted(&author_id, !muted) {
                    Ok(()) => {
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            StatusAction::SelectAudience { mode } => {
                let list = self.backend.status_audience().map_or_else(Vec::new, |r| r.list);
                self.write_status_privacy(mode, list, None, None, cx);
            }
            StatusAction::ToggleCrossPost { facebook, on } => {
                let record = self.backend.status_audience().unwrap_or_default();
                let mode = match record.mode {
                    StatusAudienceMode::Contacts => status::AudienceMode::Contacts,
                    StatusAudienceMode::Except => status::AudienceMode::Except,
                    StatusAudienceMode::ShareWith => status::AudienceMode::ShareWith,
                    StatusAudienceMode::CloseFriends => status::AudienceMode::CloseFriends,
                };
                if facebook {
                    self.write_status_privacy(mode, record.list, Some(on), None, cx);
                } else {
                    self.write_status_privacy(mode, record.list, None, Some(on), cx);
                }
            }
            StatusAction::PickerConfirm { mode, list } => {
                self.write_status_privacy(mode, list, None, None, cx);
            }
            StatusAction::ConfirmDelete { id } => {
                let result = id
                    .parse::<u32>()
                    .map_err(|_| "That status is no longer available.".to_owned())
                    .and_then(|raw| {
                        self.backend.delete_status(StatusId(raw)).map_err(|e| e.to_string())
                    });
                match result {
                    // Demo settles in the drain; live
                    // settles on the confirming event.
                    Ok(()) => {
                        self.drain_backend_events();
                        // A demo settle in that drain may
                        // have closed the viewer on the last
                        // own status; leave fullscreen now.
                        self.apply_pending_fullscreen_exit(cx);
                        cx.notify();
                    }
                    Err(message) => {
                        let run_len = self.backend.own_statuses().len();
                        let viewer_was_open = self.status_state.viewer.is_some();
                        self.status_state.note_delete_settled(run_len, Some(message));
                        self.fullscreen_exit.note_viewer_transition(
                            viewer_was_open,
                            self.status_state.viewer.is_some(),
                        );
                        self.apply_pending_fullscreen_exit(cx);
                        cx.notify();
                    }
                }
            }
            StatusAction::SendReply { id, text, .. } => {
                let result = id
                    .parse::<u32>()
                    .map_err(|_| "That status is no longer available.".to_owned())
                    .and_then(|raw| {
                        self.backend
                            .reply_to_status(StatusId(raw), &text)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(_) => {
                        self.status_state.note_reply_sent();
                        self.drain_backend_events();
                    }
                    Err(message) => self.status_state.note_reply_failed(message),
                }
                cx.notify();
            }
            StatusAction::PostStatus(payload) => {
                let result = match &payload {
                    status::PostPayload::Text { body, background_argb, font } => {
                        self.backend.post_text_status(body, *background_argb, *font)
                    }
                    status::PostPayload::Media { name, video, caption } => {
                        match self.status_staged.as_ref() {
                            Some(staged) if staged.name == *name && staged.video == *video => {
                                let media = OutgoingStatusMedia {
                                    video: staged.video,
                                    data: staged.data.clone(),
                                    mime: staged.mime.clone(),
                                    caption: caption.clone(),
                                    thumbnail: staged.thumbnail.clone(),
                                    seconds: staged.seconds,
                                };
                                self.backend.post_media_status(&media)
                            }
                            _ => Err(crate::backend::BackendError::Invalid(
                                "That file could not be read.",
                            )),
                        }
                    }
                };
                match result {
                    // Demo settles in the drain; live stays
                    // posting until its answer event.
                    Ok(()) => {
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => {
                        self.status_state.note_post_failed(error.to_string());
                        cx.notify();
                    }
                }
            }
            StatusAction::RetryMedia { id } => {
                if let Ok(raw) = id.parse::<u32>() {
                    let _ = self.backend.fetch_status_media(StatusId(raw), true);
                    self.drain_backend_events();
                }
                self.sync_status_shown();
                cx.notify();
            }
            StatusAction::RetryFeed => {
                let _ = self.backend.fetch_status_privacy();
                self.refresh_lists(cx);
            }
            StatusAction::ReactHeart { id, active, .. } => {
                if let Ok(raw) = id.parse::<u32>() {
                    let next = if active { None } else { Some('\u{2764}') };
                    match self.backend.set_status_reaction(StatusId(raw), next) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                }
            }
            StatusAction::Forward { id } => match id.parse::<u32>() {
                Ok(raw) => {
                    self.forward_state = media::ForwardState::new_status(StatusId(raw));
                    self.media_overlay = Some(MediaOverlay::Forward);
                    self.focus_return = self.focus_stop.clone();
                    self.focus_stop = Some("media-forward".to_owned());
                    self.pending_focus = PendingFocus::Shell;
                    cx.notify();
                }
                Err(_) => {
                    self.toast(
                        ToastKind::Info,
                        "That status is no longer available.".to_owned(),
                        None,
                        cx,
                    );
                }
            },
            StatusAction::Download { id } => {
                let result = id
                    .parse::<u32>()
                    .map_err(|_| "That status is no longer available.".to_owned())
                    .and_then(|raw| {
                        self.backend.download_status_media(StatusId(raw)).map_err(|e| e.to_string())
                    });
                match result {
                    Ok(()) => {
                        self.toast(
                            ToastKind::Info,
                            i18n::t("menu.downloading", self.locale),
                            None,
                            cx,
                        );
                    }
                    Err(message) => self.toast(ToastKind::Info, message, None, cx),
                }
            }
            _ => self.unavailable("Status action", cx),
        }
        self.sync_status_video_player();
        self.ensure_status_timer(cx);
        self.ensure_status_video_timer(cx);
    }

    // -- channels -----------------------------------------------------------

    fn channel_entries(&self) -> Vec<channels::ChannelEntry> {
        self.backend
            .channels()
            .iter()
            .map(|channel| {
                let id = channel.id.0.to_string();
                channels::ChannelEntry {
                    role: match channel.role {
                        ChannelRole::Guest => channels::Role::Guest,
                        ChannelRole::Follower => channels::Role::Follower,
                        ChannelRole::Admin => channels::Role::Admin,
                        ChannelRole::Owner => channels::Role::Owner,
                    },
                    muted: channel.muted,
                    follower_muted: channel.follower_muted,
                    favorite: channel.favorite,
                    blocked: channel.blocked,
                    id,
                    name: channel.name.clone(),
                    description: channel.description.clone(),
                    followers: channel.followers,
                    verified: channel.verified,
                    invite_code: channel.invite_code.clone(),
                    created_label: None,
                    unread: channel.unread_count,
                    last_post: channel.last_post.clone(),
                    last_time_label: self.time_label(channel.last_activity),
                    photo: None,
                    category: None,
                }
            })
            .collect()
    }

    /// The open channel's stream from the port: the
    /// roster chat's cached updates live (poll standing
    /// and media bytes included), the demo model's one
    /// standing post in demo. No history is invented
    /// behind what the backend carries.
    fn channel_posts(&self, entry: &channels::ChannelEntry) -> Vec<channels::Post> {
        let Ok(raw) = entry.id.parse::<u32>() else {
            return Vec::new();
        };
        self.backend
            .channel_posts(ChannelId(raw))
            .into_iter()
            .map(|post| {
                // One tally source: the backend post record
                // the conversation menu also writes, never
                // a shell-local map.
                let my_reaction = post.my_reaction.clone();
                let mut reactions = post.reactions.clone();
                if reactions.is_empty() {
                    if let Some(emoji) = &my_reaction {
                        reactions.push((emoji.clone(), 1));
                    }
                }
                channels::Post {
                    id: post.id,
                    kind: match post.kind {
                        ChannelPostKind::Text => channels::PostKind::Text,
                        ChannelPostKind::Image => channels::PostKind::Image,
                        ChannelPostKind::Voice => channels::PostKind::Voice,
                        ChannelPostKind::Document => channels::PostKind::Document,
                        ChannelPostKind::Poll => channels::PostKind::Poll,
                        ChannelPostKind::Unsupported => channels::PostKind::Unsupported,
                    },
                    body: post.body,
                    time_label: self.time_label(post.sent_at),
                    day_label: None,
                    media: post
                        .media_bytes
                        .as_ref()
                        .and_then(|bytes| crate::avatar::media_source(bytes)),
                    media_label: None,
                    duration_label: None,
                    reactions,
                    my_reaction,
                    poll: post.poll.map(|poll| channels::Poll {
                        question: poll.question,
                        options: poll
                            .options
                            .into_iter()
                            .map(|option| channels::PollOption {
                                label: option.label,
                                votes: option.votes,
                                selected: option.selected,
                            })
                            .collect(),
                        multiple: poll.multiple,
                    }),
                    edited: post.edited,
                    views: post.views,
                }
            })
            .collect()
    }

    fn channels_props<'a>(
        &'a self,
        theme: Theme,
        width: f32,
        entries: &'a [channels::ChannelEntry],
        posts: &'a [channels::Post],
        load: &'a channels::LoadState,
    ) -> channels::ChannelsProps<'a> {
        channels::ChannelsProps {
            theme,
            locale: self.locale,
            state: &self.channels_state,
            followed: entries,
            followed_load: load,
            // No directory fetch exists in this backend.
            directory: &[],
            directory_load: load,
            directory_categories: &[],
            directory_has_more: false,
            open_channel: self
                .channels_state
                .open_id
                .as_deref()
                .and_then(|id| entries.iter().find(|entry| entry.id == id)),
            posts,
            posts_load: load,
            posts_has_older: false,
            admins: &[],
            admin_count: None,
            followers: &[],
            followers_is_sample: false,
            info_load: load,
            media_count: 0,
            live_mode: self.mode == ShellMode::Live,
            // No channel report stands in the backend
            // contract: `ReportSpam` names one message and
            // carries no reason or details, so the report
            // page keeps its honest notice and no submit.
            report_available: false,
            width,
        }
    }

    fn channels_element(
        &mut self,
        theme: Theme,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let entries = self.channel_entries();
        let posts = self
            .channels_state
            .open_id
            .as_deref()
            .and_then(|id| entries.iter().find(|entry| entry.id == id))
            .map(|entry| self.channel_posts(entry))
            .unwrap_or_default();
        let load = channels::LoadState::Ready;
        let props =
            self.channels_props(theme, width.unwrap_or(channels::WIDTH), &entries, &posts, &load);
        channels::render(&props, cx, Self::on_channels_action).into_any_element()
    }

    fn channels_sheet_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if self.channels_state.sheet == channels::Sheet::None {
            return None;
        }
        let entries = self.channel_entries();
        let posts = self
            .channels_state
            .open_id
            .as_deref()
            .and_then(|id| entries.iter().find(|entry| entry.id == id))
            .map(|entry| self.channel_posts(entry))
            .unwrap_or_default();
        let load = channels::LoadState::Ready;
        let props = self.channels_props(theme, channels::WIDTH, &entries, &posts, &load);
        channels::render_sheet(&props, cx, Self::on_channels_action).map(|sheet| {
            deferred(div().absolute().top(px(0.0)).left(px(0.0)).size_full().child(sheet))
                .with_priority(3)
                .into_any_element()
        })
    }

    /// One channel write's settlement in the shell: a
    /// dispatched write drains the confirming events
    /// and repaints; a refusal surfaces its own words,
    /// never the generic unavailable line.
    fn settle_channel_write(
        &mut self,
        result: Result<(), crate::backend::BackendError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => {
                let message = self.channel_error_words(&error.to_string());
                self.toast(ToastKind::Info, message, None, cx);
            }
        }
    }

    /// The channel writes' refusal strings in the
    /// standing locale: the port speaks English, the
    /// shell owns the wording the user reads.
    fn channel_error_words(&self, message: &str) -> String {
        match message {
            "Loading this channel's updates. Try the reaction again in a moment." => self
                .label(
                    "channels.reaction_loading",
                    "Loading this channel's updates. Try the reaction again in a moment.",
                )
                .to_owned(),
            "That channel is still loading. Try again in a moment." => self
                .label(
                    "channels.still_loading",
                    "That channel is still loading. Try again in a moment.",
                )
                .to_owned(),
            "That post is no longer available." => self
                .label("channels.post_unavailable", "That post is no longer available.")
                .to_owned(),
            _ => message.to_owned(),
        }
    }

    /// The open channel's port id, when one stands open.
    fn open_channel_id(&self) -> Option<ChannelId> {
        self.channels_state.open_id.as_deref()?.parse::<u32>().ok().map(ChannelId)
    }

    fn on_channels_action(&mut self, action: ChannelsAction, cx: &mut Context<Self>) {
        if let ChannelsAction::FocusField(field) = action {
            self.channels_state.apply(ChannelsAction::FocusField(field));
            self.text_target = TextTarget::Channels(field);
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
            return;
        }
        let opened = match &action {
            ChannelsAction::OpenChannel(id) | ChannelsAction::OpenInfo(id) => Some(id.clone()),
            _ => None,
        };
        if action == ChannelsAction::Back
            && self.channels_state.page == channels::ChannelsPage::Create
        {
            // Leaving mid-flight abandons the picture
            // send: the pending bytes must not ride a
            // later channel. The preview stays, a draft
            // like the name, and the in-flight mark stays
            // too, the egui rule.
            self.pending_channel_create_picture = None;
        }
        let settled = self.channels_state.apply(action.clone());
        if let Some(id) = opened {
            if let Ok(raw) = id.parse::<u32>() {
                let _ = self.backend.mark_channel_read(ChannelId(raw));
                self.drain_backend_events();
            }
        }
        if self.channels_state.page == channels::ChannelsPage::AdminSettings {
            let entries = self.channel_entries();
            if let Some(entry) = self
                .channels_state
                .open_id
                .as_deref()
                .and_then(|id| entries.iter().find(|entry| entry.id == id))
                .cloned()
            {
                self.channels_state.seed_edit(&entry);
            }
        }
        if settled {
            cx.notify();
            return;
        }
        match action {
            ChannelsAction::Back => self.go(Destination::Chats, cx),
            ChannelsAction::Follow(id) => {
                let followed = id.parse::<u32>().ok().is_some_and(|raw| {
                    self.backend.set_channel_following(ChannelId(raw), true).is_ok()
                });
                if followed {
                    self.drain_backend_events();
                    cx.notify();
                } else {
                    self.channels_state.note_follow_failed(&id);
                    self.unavailable("Follow channel", cx);
                }
            }
            ChannelsAction::SetMuted { id, muted, .. } => {
                if let Ok(raw) = id.parse::<u32>() {
                    let _ = self.backend.set_channel_muted(ChannelId(raw), muted);
                    self.drain_backend_events();
                }
                cx.notify();
            }
            ChannelsAction::SetFollowerMuted(muted) => match self.open_channel_id() {
                Some(id) => {
                    let result = self.backend.set_channel_follower_muted(id, muted);
                    self.settle_channel_write(result, cx);
                }
                None => cx.notify(),
            },
            ChannelsAction::ToggleFavorite => match self.open_channel_id() {
                Some(id) => {
                    let favorite = self
                        .backend
                        .channels()
                        .iter()
                        .find(|channel| channel.id == id)
                        .is_some_and(|channel| channel.favorite);
                    let result = self.backend.set_channel_favorite(id, !favorite);
                    self.settle_channel_write(result, cx);
                }
                None => cx.notify(),
            },
            ChannelsAction::ConfirmAccept(confirm) => match confirm {
                channels::Confirm::Unfollow { id, .. } => {
                    if let Ok(raw) = id.parse::<u32>() {
                        let _ = self.backend.set_channel_following(ChannelId(raw), false);
                        self.drain_backend_events();
                    }
                    cx.notify();
                }
                channels::Confirm::Block { id, .. } => {
                    match id.parse::<u32>().ok().map(ChannelId) {
                        Some(channel_id) => {
                            let result = self.backend.set_channel_blocked(channel_id, true);
                            self.settle_channel_write(result, cx);
                        }
                        None => cx.notify(),
                    }
                }
                channels::Confirm::Unblock { id, .. } => {
                    match id.parse::<u32>().ok().map(ChannelId) {
                        Some(channel_id) => {
                            let result = self.backend.set_channel_blocked(channel_id, false);
                            self.settle_channel_write(result, cx);
                        }
                        None => cx.notify(),
                    }
                }
                channels::Confirm::RemovePicture { .. } => match self.open_channel_id() {
                    Some(id) => {
                        let result = self.backend.remove_channel_picture(id);
                        self.settle_channel_write(result, cx);
                    }
                    None => cx.notify(),
                },
                channels::Confirm::Demote { user_id, .. } => match self.open_channel_id() {
                    Some(id) => {
                        let result = self.backend.demote_channel_admin(id, &user_id);
                        self.settle_channel_write(result, cx);
                    }
                    None => cx.notify(),
                },
                channels::Confirm::Transfer { user_id, .. } => match self.open_channel_id() {
                    Some(id) => {
                        let result = self.backend.transfer_channel_ownership(id, &user_id);
                        self.settle_channel_write(result, cx);
                    }
                    None => cx.notify(),
                },
                channels::Confirm::DeletePost { post_id } => match self.open_channel_id() {
                    Some(id) => {
                        let result = self.backend.delete_channel_post(id, &post_id);
                        self.settle_channel_write(result, cx);
                    }
                    None => cx.notify(),
                },
            },
            ChannelsAction::CreateSubmit => {
                let (name, description) = self.channels_state.create.submission();
                // The picked picture waits for the created
                // settlement: the preview stays for a retry
                // after a failure, so the bytes are cloned
                // into the pending slot, the egui rule.
                self.pending_channel_create_picture = self.channel_create_picture.clone();
                match self.backend.create_channel(&name, &description) {
                    Ok(()) => {
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => {
                        // The command never left: no outcome
                        // is coming, so neither the pending
                        // mark nor the pending picture may
                        // wait for one.
                        self.pending_channel_create_picture = None;
                        self.channels_state.note_create_failed(error.to_string());
                        cx.notify();
                    }
                }
            }
            ChannelsAction::EditSave => {
                let (name, description) = self.channels_state.edit.delta();
                match self.open_channel_id() {
                    Some(id) => match self.backend.update_channel_info(
                        id,
                        name.as_deref(),
                        description.as_deref(),
                    ) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.channels_state.edit.saving = false;
                            self.channels_state.edit.error = Some(error.to_string());
                            cx.notify();
                        }
                    },
                    None => {
                        self.channels_state.edit.saving = false;
                        cx.notify();
                    }
                }
            }
            ChannelsAction::ReportSubmit => {
                // Unreachable while `report_available`
                // stands false; the refusal stays honest if
                // a stray submit lands anyway.
                self.channels_state.note_report_failed(
                    "Reporting a channel is not available in this client yet.".to_owned(),
                );
                cx.notify();
            }
            ChannelsAction::React { post_id, emoji } => match self.open_channel_id() {
                Some(id) => {
                    let standing = self
                        .backend
                        .channel_posts(id)
                        .into_iter()
                        .find(|post| post.id == post_id)
                        .and_then(|post| post.my_reaction);
                    let next = if standing.as_deref() == Some(emoji.as_str()) {
                        ""
                    } else {
                        emoji.as_str()
                    };
                    let result = self.backend.set_channel_reaction(id, &post_id, next);
                    self.settle_channel_write(result, cx);
                }
                None => cx.notify(),
            },
            ChannelsAction::CopyInvite(url) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                self.toast(ToastKind::Info, "Invite link copied", None, cx);
            }
            ChannelsAction::CopyPostText(post_id) => {
                let entries = self.channel_entries();
                let body = entries.iter().find_map(|entry| {
                    self.channel_posts(entry)
                        .into_iter()
                        .find(|post| post.id == post_id)
                        .map(|post| post.body)
                });
                match body {
                    Some(body) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(body));
                        self.toast(ToastKind::Info, "Post copied", None, cx);
                    }
                    None => cx.notify(),
                }
            }
            ChannelsAction::OpenMedia => {
                self.gallery_state = GalleryState::global();
                self.go(Destination::Surface(Surface::Media), cx);
            }
            ChannelsAction::RetryFollowed | ChannelsAction::RetryDirectory => {
                self.refresh_lists(cx)
            }
            ChannelsAction::RetryPosts | ChannelsAction::LoadOlderPosts => {
                match self.channels_state.open_id.clone().and_then(|id| id.parse::<u32>().ok()) {
                    Some(raw) => match self.backend.request_channel_history(ChannelId(raw)) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    },
                    None => self.refresh_lists(cx),
                }
            }
            ChannelsAction::RetryInfo | ChannelsAction::RetryFollowers => {
                match self.channels_state.open_id.clone().and_then(|id| id.parse::<u32>().ok()) {
                    Some(raw) => match self.backend.request_channel_info(ChannelId(raw)) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    },
                    None => self.refresh_lists(cx),
                }
            }
            // No directory paging stands behind the
            // backend contract: it carries no directory
            // fetch at all (the egui panel paints no Find
            // channels surface), so the directory stays
            // the honest empty list and this row, which
            // only paints with a next page, cannot be
            // reached with data behind it.
            ChannelsAction::LoadMoreDirectory => self.unavailable("Channel directory", cx),
            ChannelsAction::ShareChannel(id) => {
                // The desktop share the egui dock performs:
                // the invite link goes to the clipboard.
                // No invite code, no link invented.
                let url = self
                    .channel_entries()
                    .iter()
                    .find(|entry| entry.id == id)
                    .and_then(|entry| entry.invite_url());
                match url {
                    Some(url) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                        self.toast(ToastKind::Info, "Invite link copied", None, cx);
                    }
                    None => self.toast(
                        ToastKind::Info,
                        "Invite link is not available for this channel yet",
                        None,
                        cx,
                    ),
                }
            }
            ChannelsAction::PickCreatePhoto => {
                self.prompt_picture(PictureTarget::ChannelCreate, cx)
            }
            ChannelsAction::ChangePicture => match self.open_channel_id() {
                Some(id) => self.prompt_picture(PictureTarget::ChannelChange(id), cx),
                None => cx.notify(),
            },
            ChannelsAction::PickCreateEmoji => {
                self.channels_emoji_open = !self.channels_emoji_open;
                cx.notify();
            }
            ChannelsAction::VotePoll { post_id, option } => match self.open_channel_id() {
                Some(id) => {
                    let result = self.backend.vote_channel_poll(id, &post_id, option);
                    self.settle_channel_write(result, cx);
                }
                None => cx.notify(),
            },
            ChannelsAction::OpenPostMedia(post_id) => {
                // The post's media opens in the gallery
                // viewer scoped to the channel's roster
                // chat, the info dock's gallery rule. A
                // post with no viewable gallery item (demo
                // text post, unfetched media) says so.
                let opened = self.open_channel_id().and_then(|id| {
                    let channel =
                        self.backend.channels().into_iter().find(|channel| channel.id == id)?;
                    let chat_id = channel.chat_id?;
                    let items = self.media_items();
                    let item = items
                        .iter()
                        .find(|item| {
                            item.chat == Some(chat_id)
                                && item.id.0.to_string() == post_id
                                && item.kind.viewable()
                        })?
                        .clone();
                    self.gallery_state = GalleryState::for_chat(chat_id, channel.name.clone());
                    self.gallery_state.open_viewer(&item).then_some(())
                });
                match opened {
                    Some(()) => {
                        self.go(Destination::Surface(Surface::Media), cx);
                        // A channel video fetches and stages
                        // on open, the conversation rule.
                        self.sync_conv_video(cx);
                    }
                    None => self.unavailable("Open post media", cx),
                }
            }
            _ => self.unavailable("Channel action", cx),
        }
    }

    // -- communities --------------------------------------------------------

    /// One roster group chat as a community group row.
    fn community_group_row(&self, chat_id: ChatId) -> Option<communities::GroupRow> {
        let chat = self.model().chat(chat_id)?;
        Some(communities::GroupRow {
            id: chat.id.0.to_string(),
            title: chat.name.clone(),
            preview: self.model().chat_preview(chat.id),
            time: self.time_label(chat.last_activity),
            unread: chat.unread_count,
            mentions: 0,
            muted: chat.muted,
            pinned: chat.pinned,
            archived: chat.archived,
            member_count: None,
            photo: chat_photo_source(chat),
        })
    }

    fn community_rows(&self) -> Vec<communities::Community> {
        self.backend
            .communities()
            .iter()
            .map(|community| {
                // The announcement row opens the parent chat
                // when the roster carries it; the seeded demo
                // announcement has no chat behind it and keeps
                // its synthetic id, which the open action
                // refuses honestly.
                let announcement = (!community.announcement.is_empty()
                    || community.announcement_chat.is_some())
                .then(|| communities::GroupRow {
                    id: community.announcement_chat.map_or_else(
                        || format!("community-{}-announcement", community.id.0),
                        |chat_id| chat_id.0.to_string(),
                    ),
                    title: community.name.clone(),
                    preview: (!community.announcement.is_empty())
                        .then(|| community.announcement.clone()),
                    time: self.time_label(community.last_activity),
                    unread: community.unread_count,
                    mentions: 0,
                    muted: false,
                    pinned: false,
                    archived: false,
                    member_count: Some(u64::from(community.member_count)),
                    photo: community
                        .announcement_chat
                        .and_then(|chat_id| self.model().chat(chat_id))
                        .and_then(chat_photo_source),
                });
                communities::Community {
                    id: community.id.0.to_string(),
                    name: community.name.clone(),
                    description: community.description.clone(),
                    photo: None,
                    announcement,
                    groups: community
                        .groups
                        .iter()
                        .filter_map(|group| self.community_group_row(*group))
                        .collect(),
                    other_groups: community
                        .other_groups
                        .iter()
                        .map(|group| communities::GroupRow {
                            id: group.id.0.to_string(),
                            title: group.name.clone(),
                            preview: None,
                            time: String::new(),
                            unread: 0,
                            mentions: 0,
                            muted: false,
                            pinned: false,
                            archived: false,
                            member_count: group.member_count.map(u64::from),
                            photo: None,
                        })
                        .collect(),
                    members: community
                        .members
                        .iter()
                        .map(|member| communities::MemberRow {
                            address: member.address.clone(),
                            // An empty wire label resolves from
                            // the roster when a direct chat
                            // stands under the address, else
                            // the address's local part masked
                            // to its last digits, never raw.
                            label: if member.label.is_empty() {
                                member_fallback_label(&member.address)
                            } else {
                                member.label.clone()
                            },
                            detail: None,
                            admin: member.admin,
                            member_label: member.member_label.clone(),
                            photo: None,
                        })
                        .collect(),
                    own_admin: community.own_admin,
                    invite_link: community.invite_link.clone(),
                    link_candidates: community
                        .link_candidates
                        .iter()
                        .filter_map(|group| self.community_group_row(*group))
                        .collect(),
                }
            })
            .collect()
    }

    fn communities_element(&mut self, theme: Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let rows = self.community_rows();
        let load = communities::LoadState::Ready;
        let own_addresses = self.backend.own_addresses();
        let props = communities::CommunitiesProps {
            theme,
            locale: self.locale,
            state: &self.communities_state,
            communities: &rows,
            load: &load,
            own_addresses: &own_addresses,
            live_mode: self.mode == ShellMode::Live,
            create_photo: self.community_create_picture.as_ref().map(|(_, source)| source),
        };
        communities::render(&props, cx, Self::on_communities_action).into_any_element()
    }

    /// The open community's port id, when the home page
    /// stands on one the backend knows.
    fn open_community_id(&self) -> Option<CommunityId> {
        self.communities_state
            .open_community_id()
            .and_then(|id| id.parse::<u32>().ok())
            .map(CommunityId)
    }

    /// Dispatches one community mutation through the port
    /// and drains its settlement: the demo backend settles
    /// synchronously, the live adapter on its answer
    /// event. A dispatch refusal speaks at once and
    /// releases the surface guard the caller names.
    fn dispatch_community(
        &mut self,
        result: Result<(), crate::backend::BackendError>,
        cx: &mut Context<Self>,
    ) -> bool {
        match result {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
                true
            }
            Err(error) => {
                self.toast(ToastKind::Info, error.to_string(), None, cx);
                false
            }
        }
    }

    fn on_communities_action(&mut self, action: CommunitiesAction, cx: &mut Context<Self>) {
        if let CommunitiesAction::FocusField(field) = action {
            self.communities_state.apply(CommunitiesAction::FocusField(field));
            self.text_target = TextTarget::Communities(field);
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
            return;
        }
        if action == CommunitiesAction::Back
            && self.communities_state.page == communities::Page::Overview
        {
            self.go(Destination::Chats, cx);
            return;
        }
        if let CommunitiesAction::OpenHome(id) = &action {
            if let Ok(raw) = id.parse::<u32>() {
                let community_id = CommunityId(raw);
                let _ = self.backend.mark_community_read(community_id);
                // The home's structure fetch, once per
                // community per session behind the port.
                let _ = self.backend.request_community_details(community_id);
                self.drain_backend_events();
            }
        }
        let settled = self.communities_state.apply(action.clone());
        if settled {
            cx.notify();
            return;
        }
        match action {
            CommunitiesAction::OpenChat(id) => match parse_chat_id(&id) {
                Some(chat_id) if self.model().chat(chat_id).is_some() => {
                    self.activate_chat(chat_id, cx)
                }
                // The seeded demo announcement row has no
                // chat behind it; say so instead of opening
                // a conversation that does not exist.
                _ => self.unavailable("Announcement chat", cx),
            },
            CommunitiesAction::SubmitCreate => {
                let Some((name, description)) = self.communities_state.create_draft() else {
                    cx.notify();
                    return;
                };
                let result = self.backend.create_community(&name, description.as_deref());
                if !self.dispatch_community(result, cx) {
                    self.communities_state
                        .note_create_failed("Creating the community failed".to_owned());
                    cx.notify();
                }
            }
            CommunitiesAction::SubmitJoinLink => {
                // Two steps, the native order: preview the
                // link first, join once its preview stands.
                if self.communities_state.join_preview_showing() {
                    let link = self.communities_state.join_link.trim().to_owned();
                    let result = self.backend.join_by_invite_link(&link);
                    if !self.dispatch_community(result, cx) {
                        self.communities_state
                            .note_join_failed("Joining by link failed".to_owned());
                        cx.notify();
                    }
                } else if let Some(link) = self.communities_state.join_preview_pending.clone() {
                    let result = self.backend.preview_invite_link(&link);
                    if !self.dispatch_community(result, cx) {
                        self.communities_state.note_join_preview_failed(
                            &link,
                            "That invite link could not be checked".to_owned(),
                        );
                        cx.notify();
                    }
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::SubmitSubgroup => {
                let name = self.communities_state.subgroup_name.trim().to_owned();
                match self.open_community_id() {
                    Some(id) => {
                        let result = self.backend.create_community_subgroup(id, &name);
                        if !self.dispatch_community(result, cx) {
                            self.communities_state.note_subgroup_settled(false);
                            cx.notify();
                        }
                    }
                    None => {
                        self.communities_state.note_subgroup_settled(false);
                        cx.notify();
                    }
                }
            }
            CommunitiesAction::JoinGroup(group_id) => {
                let parsed = parse_chat_id(&group_id);
                match (self.open_community_id(), parsed) {
                    (Some(id), Some(group)) => {
                        let result = self.backend.join_community_group(id, group);
                        if !self.dispatch_community(result, cx) {
                            self.communities_state.note_group_join_settled(&group_id);
                            cx.notify();
                        }
                    }
                    _ => {
                        self.communities_state.note_group_join_settled(&group_id);
                        cx.notify();
                    }
                }
            }
            CommunitiesAction::LinkGroup(group_id) => {
                if let (Some(id), Some(group)) =
                    (self.open_community_id(), parse_chat_id(&group_id))
                {
                    let result = self.backend.link_community_group(id, group);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::UnlinkGroup(group_id) => {
                if let (Some(id), Some(group)) =
                    (self.open_community_id(), parse_chat_id(&group_id))
                {
                    let result = self.backend.unlink_community_group(id, group);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::RemoveMember(address) => {
                if let Some(id) = self.open_community_id() {
                    let result = self.backend.remove_community_member(id, &address);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::MemberOp { address, op } => {
                if let Some(id) = self.open_community_id() {
                    let admin = matches!(op, communities::MemberOp::Promote);
                    let result = self.backend.set_community_member_admin(id, &address, admin);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::FetchInvite => {
                if let Some(id) = self.open_community_id() {
                    let result = self.backend.fetch_community_invite(id, false);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::ResetInvite => {
                if let Some(id) = self.open_community_id() {
                    let result = self.backend.fetch_community_invite(id, true);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::Deactivate => {
                if let Some(id) = self.open_community_id() {
                    let result = self.backend.deactivate_community(id);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::ExitCommunity => {
                if let Some(id) = self.open_community_id() {
                    let result = self.backend.exit_community(id);
                    self.dispatch_community(result, cx);
                } else {
                    cx.notify();
                }
            }
            CommunitiesAction::CopyInvite(link) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
                self.toast(ToastKind::Info, "Invite link copied", None, cx);
            }
            CommunitiesAction::RetryLoad => self.refresh_lists(cx),
            CommunitiesAction::OpenExamples => {
                // The native help page the egui panel opens.
                cx.open_url(communities::EXAMPLES_URL);
                cx.notify();
            }
            CommunitiesAction::PickCreatePhoto => {
                self.prompt_picture(PictureTarget::CommunityCreate, cx)
            }
            _ => self.unavailable("Community action", cx),
        }
    }

    // -- new chat -----------------------------------------------------------

    /// Standing labels as the label surfaces paint them,
    /// counted from the port associations.
    fn label_props(&self) -> Vec<business::Label> {
        self.backend
            .labels()
            .into_iter()
            .map(|label| business::Label {
                chat_count: label.chat_ids.len(),
                id: label.id,
                name: label.name,
                color: label.color,
            })
            .collect()
    }

    /// Chats under one label, most recent first; empty
    /// when no label page stands.
    fn label_chat_rows(&self, label_id: Option<&str>) -> Vec<search::LabelChat> {
        let Some(label_id) = label_id else { return Vec::new() };
        let Some(label) = self.backend.labels().into_iter().find(|label| label.id == label_id)
        else {
            return Vec::new();
        };
        let mut chats: Vec<&crate::model::Chat> =
            label.chat_ids.iter().filter_map(|id| self.model().chat(*id)).collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.last_activity));
        chats
            .into_iter()
            .map(|chat| search::LabelChat {
                chat_id: chat.id,
                name: chat.name.clone(),
                preview: self.model().chat_preview(chat.id).unwrap_or_default(),
                time_label: self.time_label(chat.last_activity),
                unread_count: chat.unread_count,
                muted: chat.muted,
                pinned: chat.pinned,
                group: chat.is_group(),
            })
            .collect()
    }

    /// Opens the label editor seeded from the standing
    /// label, from either label list.
    fn edit_label(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.label_props().iter().find(|label| label.id == id) {
            Some(label) => {
                let label = label.clone();
                self.new_chat_state.begin_edit_label(&label);
                self.go(Destination::NewChat, cx);
            }
            None => self.toast(ToastKind::Info, "That label no longer exists", None, cx),
        }
    }

    /// Confirmed label deletion through the port; a page
    /// standing on the deleted label steps back to the
    /// list instead of painting a name that left.
    fn delete_label(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.backend.delete_label(id) {
            Ok(()) => {
                if self.new_chat_state.page == new_chat::NewChatPage::LabelChats(id.to_owned()) {
                    self.new_chat_state.page = new_chat::NewChatPage::Labels;
                }
                if self.search_state.page == search::SearchPage::LabelChats(id.to_owned()) {
                    self.search_state.page = search::SearchPage::Labels;
                }
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    fn remove_from_label(&mut self, label_id: &str, chat_id: ChatId, cx: &mut Context<Self>) {
        match self.backend.set_chat_label(label_id, chat_id, false) {
            Ok(()) => {
                self.drain_backend_events();
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// Broadcast lists are a phone-only surface: the
    /// linked-device contract carries no create, edit,
    /// delete or send for them, so a live write refuses
    /// in that wording instead of a build gap. The demo
    /// backend applies the same writes locally.
    fn broadcast_unavailable(&mut self, cx: &mut Context<Self>) {
        self.toast(
            ToastKind::Info,
            "Broadcast lists are not available on linked devices",
            None,
            cx,
        );
    }

    /// A broadcast write's refusal in user words: the
    /// linked-device gap names itself, anything else
    /// speaks its own reason.
    fn broadcast_error(error: &BackendError) -> String {
        match error {
            BackendError::Unsupported(_) => {
                "Broadcast lists are not available on linked devices".to_owned()
            }
            other => other.to_string(),
        }
    }

    fn new_chat_props(&self) -> new_chat::NewChatProps {
        new_chat::NewChatProps {
            contacts: self
                .model()
                .chats()
                .iter()
                .filter(|chat| chat.kind == ChatKind::Direct)
                .map(|chat| {
                    let mut contact = new_chat::Contact::from_chat(chat);
                    contact.blocked = chat.blocked;
                    contact
                })
                .collect(),
            // The own identity when the backend knows it;
            // no Message yourself row is invented without
            // one.
            self_contact: self.backend.self_contact(),
            is_business: false,
            countries: Vec::new(),
            // The port's lists: demo lists with their
            // recipient counts, live roster lists with
            // the count unknown, never invented.
            broadcast_lists: self
                .backend
                .broadcast_lists()
                .into_iter()
                .map(|list| new_chat::BroadcastList {
                    id: list.id,
                    name: list.name,
                    recipient_count: list.recipient_count,
                    last_label: self.time_label(list.last_activity),
                    unread_count: list.unread_count,
                })
                .collect(),
            labels: self.label_props(),
            label_chats: self.label_chat_rows(match &self.new_chat_state.page {
                new_chat::NewChatPage::LabelChats(id) => Some(id.as_str()),
                _ => None,
            }),
            starred: self.starred_items(),
            blocked: self.blocked_items(),
            load: search::LoadState::Ready,
        }
    }

    fn new_chat_element(&mut self, theme: Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let props = self.new_chat_props();
        new_chat::render(
            theme,
            self.locale,
            &self.new_chat_state,
            &props,
            cx,
            Self::on_new_chat_action,
        )
        .into_any_element()
    }

    fn on_new_chat_action(&mut self, action: NewChatAction, cx: &mut Context<Self>) {
        if let NewChatAction::FocusField(field) = action {
            self.text_target = TextTarget::NewChat(field);
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
            return;
        }
        // The standing confirmation is read before `apply`
        // closes it; confirming is the caller's step.
        let confirm = if action == NewChatAction::Confirm {
            self.new_chat_state.confirm.clone()
        } else {
            None
        };
        let strings = new_chat::Strings::for_locale(self.locale);
        let settled = self.new_chat_state.apply(&action, &strings);
        if settled {
            cx.notify();
            return;
        }
        match action {
            NewChatAction::Back => self.go(Destination::Chats, cx),
            NewChatAction::OpenChat(id) => self.activate_chat(id, cx),
            NewChatAction::OpenMessage { chat_id, message_id } => {
                self.jump_to_message(chat_id, message_id, cx)
            }
            NewChatAction::Unstar { message_id, .. } => {
                self.unstar_message(message_id);
                cx.notify();
            }
            NewChatAction::Confirm => match confirm {
                Some(new_chat::Confirm::Block { id, .. }) => {
                    if let Some(chat_id) = parse_chat_id(&id) {
                        match self.backend.set_blocked(chat_id, true) {
                            Ok(()) => {
                                self.drain_backend_events();
                            }
                            Err(error) => {
                                self.toast(ToastKind::Info, error.to_string(), None, cx);
                            }
                        }
                    }
                    cx.notify();
                }
                Some(new_chat::Confirm::Unblock { id, .. }) => {
                    self.unblock_chat_id(&id, cx);
                    cx.notify();
                }
                Some(new_chat::Confirm::DeleteLabel { id, .. }) => self.delete_label(&id, cx),
                Some(new_chat::Confirm::DeleteBroadcast { id, .. }) => {
                    match self.backend.delete_broadcast_list(&id) {
                        Ok(()) => {
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, Self::broadcast_error(&error), None, cx)
                        }
                    }
                }
                _ => cx.notify(),
            },
            NewChatAction::SaveContact => {
                self.new_chat_state.begin_save_contact();
                self.new_chat_state
                    .settle_save_failed("Saving a contact is not available in this build yet");
                cx.notify();
            }
            NewChatAction::CreateGroup => {
                self.new_chat_state.begin_create_group();
                // The picks name picker contacts; the port
                // create names their roster chats. A pick
                // with no roster chat behind it cannot be
                // addressed, so the create refuses inline
                // instead of sending a display name.
                let contacts = self.new_chat_props().contacts;
                let picks = self.new_chat_state.group.participants.clone();
                let participants: Option<Vec<ChatId>> = picks
                    .iter()
                    .map(|pick| {
                        contacts
                            .iter()
                            .find(|contact| &contact.id == pick)
                            .and_then(|contact| contact.chat_id)
                    })
                    .collect();
                match participants {
                    Some(participants) => {
                        self.pending_group_create_picture = self.group_create_picture.clone();
                        let subject = self.new_chat_state.group.subject.clone();
                        match self.backend.create_group(&subject, &participants) {
                            Ok(()) => {
                                self.drain_backend_events();
                            }
                            Err(error) => {
                                self.pending_group_create_picture = None;
                                self.new_chat_state.settle_group_failed(error.to_string());
                            }
                        }
                    }
                    None => {
                        self.new_chat_state
                            .settle_group_failed("A picked contact has no chat to add yet");
                    }
                }
                cx.notify();
            }
            NewChatAction::SaveBroadcast => {
                self.new_chat_state.begin_save_broadcast();
                let draft = self.new_chat_state.broadcast.clone();
                // WhatsApp names a list after its
                // recipients until it is renamed.
                let contacts = self.new_chat_props().contacts;
                let name = draft
                    .recipients
                    .iter()
                    .map(|id| {
                        contacts
                            .iter()
                            .find(|contact| &contact.id == id)
                            .map_or_else(|| id.clone(), |contact| contact.name.clone())
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let result = match &draft.list_id {
                    Some(id) => self
                        .backend
                        .update_broadcast_list(id, &name, &draft.recipients)
                        .map(|()| id.clone()),
                    None => self.backend.create_broadcast_list(&name, &draft.recipients),
                };
                match result {
                    Ok(_) => {
                        self.new_chat_state.settle_broadcast_saved();
                        self.drain_backend_events();
                    }
                    Err(error) => {
                        self.new_chat_state.settle_broadcast_failed(Self::broadcast_error(&error));
                    }
                }
                cx.notify();
            }
            NewChatAction::RunLookup(query) => {
                self.new_chat_state.begin_lookup(&query);
                let lookup = match &query {
                    new_chat::LookupQuery::Phone(digits) => ContactLookup::Phone(digits.clone()),
                    new_chat::LookupQuery::Username(handle) => {
                        ContactLookup::Username(handle.clone())
                    }
                };
                if let Err(error) = self.backend.lookup_contact(&lookup) {
                    self.new_chat_state.settle_lookup_failed(error.to_string());
                }
                cx.notify();
            }
            NewChatAction::ResolveContact(id) => {
                // The picked row's address: its phone or
                // handle when known, else the identity
                // itself.
                let identity = self
                    .new_chat_props()
                    .contacts
                    .into_iter()
                    .find(|contact| contact.id == id)
                    .map_or_else(
                        || id.clone(),
                        |contact| {
                            if !contact.phone.trim().is_empty() {
                                contact.phone
                            } else if !contact.username.trim().is_empty() {
                                format!("@{}", contact.username.trim_start_matches('@'))
                            } else {
                                contact.id
                            }
                        },
                    );
                if let Some(query) = new_chat::classify_query(&identity) {
                    self.new_chat_state.begin_lookup(&query);
                }
                match self.backend.resolve_contact(&identity) {
                    Ok(()) => {
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => {
                        if self.new_chat_state.lookup.is_checking() {
                            self.new_chat_state.settle_lookup_failed(error.to_string());
                            cx.notify();
                        } else {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                }
            }
            NewChatAction::OpenSelfChat => match self.backend.open_self_chat() {
                Ok(id) => {
                    self.drain_backend_events();
                    self.activate_chat(id, cx);
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
            NewChatAction::PickGroupPicture => self.prompt_picture(PictureTarget::GroupCreate, cx),
            NewChatAction::OpenBroadcast(id) => {
                let chat_id = self
                    .backend
                    .broadcast_lists()
                    .into_iter()
                    .find(|list| list.id == id)
                    .and_then(|list| list.chat_id)
                    .or_else(|| parse_chat_id(&id));
                match chat_id {
                    Some(chat_id)
                        if self.model().chat(chat_id).is_some_and(|chat| chat.is_broadcast()) =>
                    {
                        self.activate_chat(chat_id, cx)
                    }
                    _ => self.broadcast_unavailable(cx),
                }
            }
            NewChatAction::EditBroadcast(id) => {
                let list = self.backend.broadcast_lists().into_iter().find(|list| list.id == id);
                match list {
                    // A live list's recipients never reach a
                    // linked device, so there is no roster
                    // to edit; the refusal names that.
                    Some(list) if list.recipient_count.is_some() => {
                        self.new_chat_state.begin_edit_broadcast(list.id, list.recipients);
                        cx.notify();
                    }
                    _ => self.broadcast_unavailable(cx),
                }
            }
            NewChatAction::EditLabel(id) => self.edit_label(&id, cx),
            NewChatAction::RemoveFromLabel { label_id, chat_id } => {
                self.remove_from_label(&label_id, chat_id, cx)
            }
            NewChatAction::SaveLabel => {
                let draft = self.new_chat_state.label_draft.clone();
                if let Some(error) = draft.validation_error(&self.label_props()) {
                    self.toast(ToastKind::Info, error, None, cx);
                } else {
                    match self.backend.save_label(draft.id.as_deref(), &draft.name, draft.color) {
                        Ok(_) => {
                            self.new_chat_state.settle_label_saved();
                            self.drain_backend_events();
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                }
            }
            NewChatAction::Retry => {
                let ids: Vec<ChatId> = self
                    .view
                    .chats()
                    .iter()
                    .filter(|chat| chat.kind == ChatKind::Direct)
                    .map(|chat| chat.id)
                    .collect();
                let _ = self.backend.request_contact_details(&ids);
                self.drain_backend_events();
                cx.notify();
            }
            _ => self.unavailable("New chat action", cx),
        }
    }

    // -- search -------------------------------------------------------------

    fn chat_hit(&self, chat: &crate::model::Chat) -> search::ChatHit {
        search::ChatHit {
            chat_id: chat.id,
            name: chat.name.clone(),
            preview: self.model().chat_preview(chat.id).unwrap_or_default(),
            time_label: self.time_label(chat.last_activity),
            unread_count: chat.unread_count,
            pinned: chat.pinned,
            muted: chat.muted,
            archived: chat.archived,
            favorite: chat.favorite,
            group: chat.is_group(),
        }
    }

    fn search_props(&self) -> search::SearchProps {
        let query = self.search_state.global_query.trim().to_lowercase();
        let chat_hits = if query.is_empty() {
            Vec::new()
        } else {
            self.model()
                .chats()
                .iter()
                .filter(|chat| {
                    chat.name.to_lowercase().contains(&query)
                        || self
                            .model()
                            .chat_preview(chat.id)
                            .is_some_and(|preview| preview.to_lowercase().contains(&query))
                })
                .map(|chat| self.chat_hit(chat))
                .collect()
        };
        let message_hits = self
            .backend
            .search_messages_on(&self.search_state.global_query, self.search_state.date_day)
            .iter()
            .filter_map(|hit| {
                let chat = self.model().chat(hit.chat_id)?;
                Some(search::MessageHit {
                    chat_id: hit.chat_id,
                    message_id: hit.message.id,
                    chat_name: hit.chat_name.clone(),
                    sender_label: self.sender_label(chat, &hit.message),
                    snippet: hit.message.preview(),
                    date_label: crate::model::format_day_label(
                        hit.message.sent_at,
                        self.model().now_minutes(),
                    ),
                    sent_day: Some(hit.message.sent_at.div_euclid(24 * 60)),
                    kind: hit_kind(&hit.message),
                    starred: hit.message.starred,
                    chat_archived: chat.archived,
                    chat_unread_count: chat.unread_count,
                    chat_favorite: chat.favorite,
                    chat_group: chat.is_group(),
                })
            })
            .collect();
        let mut recent: Vec<&crate::model::Chat> =
            self.model().chats().iter().filter(|chat| !chat.archived).collect();
        recent.sort_by_key(|chat| std::cmp::Reverse(chat.last_activity));
        search::SearchProps {
            chat_hits,
            message_hits,
            recent_chats: recent.into_iter().take(10).map(|chat| self.chat_hit(chat)).collect(),
            starred: self.starred_items(),
            labels: self.label_props(),
            label_chats: self.label_chat_rows(match &self.search_state.page {
                search::SearchPage::LabelChats(id) => Some(id.as_str()),
                _ => None,
            }),
            blocked: self.blocked_items(),
            archived: self
                .model()
                .chats()
                .iter()
                .filter(|chat| chat.archived)
                .map(|chat| search::ArchivedItem {
                    chat_id: chat.id,
                    name: chat.name.clone(),
                    preview: self.model().chat_preview(chat.id).unwrap_or_default(),
                    time_label: self.time_label(chat.last_activity),
                    unread_count: chat.unread_count,
                    muted: chat.muted,
                    pinned: chat.pinned,
                    group: chat.is_group(),
                })
                .collect(),
            load: search::LoadState::Ready,
        }
    }

    fn search_element(&mut self, theme: Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        // The calendar's today rides the snapshot clock,
        // the same local-day grid message stamps use.
        self.search_state.today_day = self.model().now_minutes().div_euclid(24 * 60);
        let props = self.search_props();
        search::render(theme, self.locale, &self.search_state, &props, cx, Self::on_search_action)
            .into_any_element()
    }

    /// Recompute the in-chat matches for the standing query
    /// and reveal the standing match.
    fn refresh_in_chat_matches(&mut self) {
        let query = self.search_state.in_chat.query.trim().to_lowercase();
        let matches: Vec<MessageId> = match self.search_state.in_chat.chat_id {
            Some(chat_id) if !query.is_empty() => self
                .model()
                .messages_for(chat_id)
                .iter()
                .filter(|message| message.body.to_lowercase().contains(&query))
                .map(|message| message.id)
                .collect(),
            _ => Vec::new(),
        };
        self.search_state.in_chat.set_matches(matches);
        self.reveal_in_chat_match();
    }

    fn reveal_in_chat_match(&mut self) {
        if let Some(message_id) = self.search_state.in_chat.current_match() {
            if let Some(row) = self.rows.iter().position(|row| {
                matches!(row, ConversationRow::Message(message) if message.message.id == message_id)
            }) {
                self.list_state.scroll_to_reveal_item(row);
            }
        }
    }

    fn on_search_action(&mut self, action: SearchAction, cx: &mut Context<Self>) {
        match action {
            SearchAction::FocusSearch => {
                self.text_target = TextTarget::SearchPage;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
                return;
            }
            SearchAction::FocusInChatSearch => {
                self.text_target = TextTarget::InChatSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
                return;
            }
            _ => {}
        }
        // The standing confirmation is read before `apply`
        // closes it; confirming is the caller's step, except
        // clearing recents, which the module owns.
        let confirm =
            if action == SearchAction::Confirm { self.search_state.confirm.clone() } else { None };
        let settled = self.search_state.apply(&action);
        if settled {
            if matches!(action, SearchAction::ClearInChatSearch | SearchAction::CloseInChatSearch) {
                self.text_target = TextTarget::None;
            }
            cx.notify();
            return;
        }
        match action {
            SearchAction::Back => self.go(Destination::Chats, cx),
            SearchAction::OpenChat(id) => self.activate_chat(id, cx),
            SearchAction::OpenMessage { chat_id, message_id } => {
                self.jump_to_message(chat_id, message_id, cx)
            }
            SearchAction::Unstar { message_id, .. } => {
                self.unstar_message(message_id);
                cx.notify();
            }
            SearchAction::NewLabel => {
                self.open_new_chat(new_chat::NewChatPage::LabelEditor(None), cx)
            }
            SearchAction::EditLabel(id) => self.edit_label(&id, cx),
            SearchAction::RemoveFromLabel { label_id, chat_id } => {
                self.remove_from_label(&label_id, chat_id, cx)
            }
            SearchAction::BlockContact => {
                self.open_new_chat(new_chat::NewChatPage::BlockPicker, cx)
            }
            SearchAction::Unarchive(id) => {
                let _ = self.backend.set_archived(id, false);
                self.drain_backend_events();
                cx.notify();
            }
            SearchAction::Confirm => match confirm {
                Some(search::Confirm::Unblock { id, .. }) => {
                    self.unblock_chat_id(&id, cx);
                    cx.notify();
                }
                Some(search::Confirm::DeleteLabel { id, .. }) => self.delete_label(&id, cx),
                Some(search::Confirm::UnarchiveSelected { .. }) => {
                    let selected = std::mem::take(&mut self.search_state.archived_selected);
                    for id in selected {
                        let _ = self.backend.set_archived(id, false);
                    }
                    self.search_state.end_archived_selection();
                    self.drain_backend_events();
                    cx.notify();
                }
                _ => cx.notify(),
            },
            SearchAction::InChatNext | SearchAction::InChatPrevious => {
                self.reveal_in_chat_match();
                cx.notify();
            }
            // The calendar settles inside the module;
            // this arm only keeps the match whole.
            SearchAction::OpenDateFilter => cx.notify(),
            SearchAction::Retry => self.refresh_lists(cx),
            _ => self.unavailable("Search action", cx),
        }
    }

    // -- calls --------------------------------------------------------------

    fn calls_data(&self) -> (Vec<calls::Contact>, Vec<calls::HistoryEntry>) {
        let contacts = self
            .model()
            .chats()
            .iter()
            .map(|chat| calls::Contact {
                id: chat.id.0.to_string(),
                name: chat.name.clone(),
                address: None,
                subtitle: (!chat.subtitle.is_empty()).then(|| chat.subtitle.clone()),
                favorite: chat.favorite,
                locked: chat.locked,
                group: chat.is_group(),
                // Channels and broadcast lists have no
                // call; the picker and favorites rules
                // exclude them by this flag, the egui
                // picker target rule.
                channel: matches!(chat.kind, ChatKind::Channel | ChatKind::Broadcast),
                avatar: chat_photo_source(chat),
            })
            .collect();
        let history = self
            .backend
            .calls()
            .iter()
            .filter_map(|call| {
                let peer_chat = self.model().chats().iter().find(|chat| chat.name == call.peer);
                let peer_id = peer_chat
                    .map(|chat| chat.id.0.to_string())
                    .unwrap_or_else(|| call.peer.clone());
                if self.calls_cleared_peers.contains(&peer_id) {
                    return None;
                }
                Some(calls::HistoryEntry {
                    id: call.id.0.to_string(),
                    group: peer_chat.is_some_and(|chat| chat.is_group()),
                    peer_id,
                    peer_name: Some(call.peer.clone()),
                    address: None,
                    kind: match call.kind {
                        crate::model::CallKind::Audio => calls::CallKind::Voice,
                        crate::model::CallKind::Video => calls::CallKind::Video,
                    },
                    direction: match call.direction {
                        crate::model::CallDirection::Outgoing => calls::Direction::Outgoing,
                        crate::model::CallDirection::Incoming
                        | crate::model::CallDirection::Missed => calls::Direction::Incoming,
                    },
                    missed: call.direction == crate::model::CallDirection::Missed,
                    started_at: snapshot_unix(call.started_at),
                    duration_secs: call.duration_seconds.unwrap_or(0),
                })
            })
            .collect();
        (contacts, history)
    }

    fn calls_props<'a>(
        &'a self,
        theme: Theme,
        width: f32,
        contacts: &'a [calls::Contact],
        history: &'a [calls::HistoryEntry],
        load: &'a calls::LoadState,
    ) -> calls::CallsProps<'a> {
        calls::CallsProps {
            theme,
            locale: self.locale,
            state: &self.calls_state,
            contacts,
            history,
            history_load: load,
            portrait: self.platform.mode == LayoutMode::Portrait,
            live_mode: self.mode == ShellMode::Live,
            // Windows has no camera capture (the camera
            // crate is a no-op there), so the video disc
            // is not offered; other platforms keep it,
            // the egui stage rule. A camera that cannot
            // open still answers through the video
            // state's note.
            camera_available: cfg!(not(target_os = "windows")),
            now_unix: self.snapshot_now_unix(),
            tz_offset_minutes: 0,
            e2ee_footer: true,
            width,
        }
    }

    fn calls_element(
        &mut self,
        theme: Theme,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (contacts, history) = self.calls_data();
        let load = calls::LoadState::Ready;
        let props =
            self.calls_props(theme, width.unwrap_or(calls::WIDTH), &contacts, &history, &load);
        calls::render(&props, cx, Self::on_calls_action).into_any_element()
    }

    fn calls_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.calls_state.active.as_ref()?;
        let (contacts, history) = self.calls_data();
        let load = calls::LoadState::Ready;
        let props = self.calls_props(theme, self.platform.window.width, &contacts, &history, &load);
        calls::render_overlay(&props, cx, Self::on_calls_action).map(|stage| {
            deferred(div().absolute().top(px(0.0)).left(px(0.0)).size_full().child(stage))
                .with_priority(3)
                .into_any_element()
        })
    }

    /// The live-mode gate every call start, link action
    /// and dial lookup shares, the egui rule: calls work
    /// in live mode, never as a fake call in the offline
    /// demo. Returns true when the action may proceed.
    fn calls_live_gate(&mut self, cx: &mut Context<Self>) -> bool {
        if self.mode == ShellMode::Live {
            return true;
        }
        self.toast(
            ToastKind::Info,
            calls::s("call.live_mode_only", self.locale).to_owned(),
            None,
            cx,
        );
        false
    }

    /// The one start path every call entry point shares:
    /// the conversation and info headers, favorites,
    /// history call-back, the picker and the dial
    /// resolution. A group chat's call belongs to the
    /// group; the Meta AI bot takes no calls; a second
    /// start while a call stands is refused in the
    /// native wording. Dispatch only: the stage opens
    /// when the backend confirms Ringing.
    fn start_call_to(&mut self, chat_id: ChatId, video: bool, cx: &mut Context<Self>) {
        if !self.calls_live_gate(cx) {
            return;
        }
        let Some(chat) = self.model().chat(chat_id) else {
            self.toast(
                ToastKind::Info,
                calls::s("call.open_chat_first", self.locale).to_owned(),
                None,
                cx,
            );
            return;
        };
        if chat.meta_ai || matches!(chat.kind, ChatKind::Channel | ChatKind::Broadcast) {
            return;
        }
        if self.calls_state.call_in_progress() || self.pending_outgoing_call.is_some() {
            self.toast(
                ToastKind::Info,
                calls::s("call.already_in_progress", self.locale).to_owned(),
                None,
                cx,
            );
            return;
        }
        let group = chat.is_group();
        let dispatched = if group {
            self.backend.start_group_call(chat_id, video)
        } else {
            self.backend.start_call(chat_id, video)
        };
        match dispatched {
            Ok(()) => {
                // The adoption flags arm only when the
                // start actually left.
                self.pending_outgoing_call = Some(PendingOutgoingCall {
                    chat_id: Some(chat_id),
                    video,
                    group,
                    link: false,
                    approval: None,
                });
                self.drain_backend_events();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
        cx.notify();
    }

    /// A call tap on a calls-surface row: the chat opens
    /// first and the call starts through the shared
    /// path, the egui call-back rule. In the demo,
    /// opening the chat is the whole action.
    fn call_peer(&mut self, peer_id: &str, video: bool, cx: &mut Context<Self>) {
        match parse_chat_id(peer_id) {
            Some(chat_id) if self.model().chat(chat_id).is_some() => {
                self.activate_chat(chat_id, cx);
                if self.mode == ShellMode::Live {
                    self.start_call_to(chat_id, video, cx);
                }
            }
            _ => self.toast(
                ToastKind::Info,
                calls::s("call.open_chat_first", self.locale).to_owned(),
                None,
                cx,
            ),
        }
    }

    /// Joins the previewed call link in its previewed
    /// kind. The approval choice a created link armed
    /// for this URL rides to the join and applies once
    /// the call goes Active, never at creation.
    fn join_call_link(&mut self, cx: &mut Context<Self>) {
        if !self.calls_live_gate(cx) {
            return;
        }
        let Some(preview) = self.calls_state.standing_preview().cloned() else {
            return;
        };
        if self.calls_state.call_in_progress() || self.pending_outgoing_call.is_some() {
            self.toast(
                ToastKind::Info,
                calls::s("call.already_in_progress", self.locale).to_owned(),
                None,
                cx,
            );
            return;
        }
        let approval = self.calls_state.join_approval_for(&preview.url);
        match self.backend.join_call_link(&preview.url, preview.kind.is_video()) {
            Ok(()) => {
                self.pending_outgoing_call = Some(PendingOutgoingCall {
                    chat_id: None,
                    video: preview.kind.is_video(),
                    group: true,
                    link: true,
                    approval,
                });
                self.calls_state.sheet = calls::Sheet::None;
                self.drain_backend_events();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
        cx.notify();
    }

    /// One drain's remote access units: decode them
    /// chain-whole through each sender's own session and
    /// land only each sender's newest frame on the stage
    /// or their tile, retiring the frame it replaces. A
    /// unit that decodes to nothing (before the first
    /// keyframe, damaged, buffered) leaves the last good
    /// frame standing; the session itself waits for the
    /// next keyframe. While the retired queue stands at
    /// its cap (a window that stopped rendering) units
    /// still decode so chains stay whole, but no new
    /// frame mints or applies until a render drains the
    /// queue.
    fn flush_call_units(&mut self, units: Vec<(Option<String>, Vec<u8>, bool)>) {
        let Some(call) = self.calls_state.active.as_ref() else {
            return;
        };
        if !matches!(
            call.phase,
            calls::CallPhase::Ringing | calls::CallPhase::Connecting | calls::CallPhase::Active
        ) {
            return;
        }
        // The roster plus the unnamed stage sender bounds
        // the sessions, with a floor of two so a group
        // stream that beats its first roster snapshot still
        // decodes beside the stage sender.
        let session_cap = call.participants.len().saturating_add(1).max(2);
        let frames = self.call_decoders.decode_batch(units, session_cap);
        if self.call_video_retired.len() >= MAX_RETIRED_CALL_FRAMES {
            return;
        }
        for (sender, frame) in frames {
            let Some(rendered) = video_stage::frame_source(frame.width, frame.height, &frame.rgba)
            else {
                continue;
            };
            if let Some(call) = self.calls_state.active.as_mut() {
                let replaced =
                    call.apply_remote_frame(sender.as_deref(), ImageSource::Render(rendered));
                retire_call_frames(replaced, &mut self.call_video_retired);
            }
        }
    }

    /// Expires remote frames whose units stopped: two
    /// seconds without a decoded frame is a camera that
    /// went off (inside a group call no aggregate word
    /// says so), and the frozen face falls back to the
    /// avatar with its standing. The expired sender's
    /// session drops too, so a resumed stream resyncs at
    /// its next keyframe. Returns whether anything moved.
    fn expire_call_frames(&mut self) -> bool {
        let Some(call) = self.calls_state.active.as_mut() else {
            return false;
        };
        let (cleared, senders) = call.expire_stale_frames(Instant::now(), Duration::from_secs(2));
        if cleared.is_empty() {
            return false;
        }
        retire_call_frames(cleared, &mut self.call_video_retired);
        for sender in &senders {
            self.call_decoders.remove(sender);
        }
        true
    }

    /// A call left the stage: its frames retire for atlas
    /// eviction and the decoder sessions end with it, so
    /// nothing of the call's video outlives the call. A
    /// waiting incoming call the stage presented in its
    /// place starts frameless, as it should.
    fn retire_ended_call(&mut self, ended: &mut calls::ActiveCall) {
        retire_call_frames(ended.take_frames(), &mut self.call_video_retired);
        self.call_decoders.clear();
    }

    /// One phase report: adopt an outgoing call from its
    /// first Ringing (a link join from its first
    /// Connecting), move the standing call, and speak
    /// the ended reason when the backend gave one. The
    /// history record is the adapter's, filed from the
    /// tracked facts; no summary card stands behind.
    fn on_call_phase(
        &mut self,
        call_id: String,
        chat_id: Option<ChatId>,
        phase: BackendCallPhase,
        seconds: u32,
        reason: Option<String>,
    ) {
        if self.calls_state.active.is_none() {
            let adopt = match (&self.pending_outgoing_call, phase) {
                (Some(pending), BackendCallPhase::Ringing) if !pending.link => {
                    pending.chat_id == chat_id || chat_id.is_none()
                }
                (Some(pending), BackendCallPhase::Connecting) if pending.link => true,
                _ => false,
            };
            if adopt {
                let pending = self.pending_outgoing_call.take().expect("checked above");
                let title = if pending.link {
                    calls::s("call.link_title", self.locale).to_owned()
                } else {
                    pending
                        .chat_id
                        .and_then(|id| self.model().chat(id))
                        .map(|chat| chat.name.clone())
                        .filter(|name| !name.trim().is_empty() && !name.contains('@'))
                        .unwrap_or_else(|| calls::s("call.unknown", self.locale).to_owned())
                };
                let peer_id = pending.chat_id.map(|id| id.0.to_string()).unwrap_or_default();
                self.calls_state.note_outgoing(calls::ActiveCall::fresh(
                    call_id,
                    peer_id,
                    title,
                    calls::CallKind::from_video(pending.video),
                    calls::CallShape { outgoing: true, group: pending.group, link: pending.link },
                    self.snapshot_now_unix(),
                ));
                // The approval choice armed for this
                // link applies once the call is live;
                // park it back until Active.
                if pending.approval.is_some() {
                    self.pending_outgoing_call = Some(PendingOutgoingCall {
                        chat_id: None,
                        video: pending.video,
                        group: true,
                        link: true,
                        approval: pending.approval,
                    });
                }
                return;
            }
            if phase == BackendCallPhase::Ended {
                // A join or start that ended before
                // adoption (a denied waiting room, a
                // refused start): speak the reason and
                // retire the adoption flags.
                if self.pending_outgoing_call.take().is_some() {
                    if let Some(reason) = reason {
                        self.pending_notices.push(reason);
                    }
                }
            }
            return;
        }
        let Some(call) = self.calls_state.active.as_mut() else {
            return;
        };
        if !call.call_id.is_empty() && call.call_id != call_id {
            // A different call's report (the waiting
            // offer's end, a previous call's late end)
            // says nothing about this call's latch.
            if phase == BackendCallPhase::Ended
                && self
                    .calls_state
                    .pending_incoming
                    .as_ref()
                    .is_some_and(|pending| pending.call_id == call_id)
            {
                self.calls_state.pending_incoming = None;
            }
            return;
        }
        call.call_id = call_id;
        call.seconds = seconds;
        if phase == BackendCallPhase::Ended {
            call.reason = reason;
        }
        let mapped = match phase {
            // Our own accept is not a phase change: a
            // Ringing report while the offer stands
            // leaves the incoming stage alone.
            BackendCallPhase::Ringing => {
                if call.phase == calls::CallPhase::Incoming {
                    call.action_pending = false;
                    return;
                }
                calls::CallPhase::Ringing
            }
            BackendCallPhase::Connecting => calls::CallPhase::Connecting,
            BackendCallPhase::Active => calls::CallPhase::Active,
            BackendCallPhase::Ended => calls::CallPhase::Ended,
        };
        if let Some(mut ended) = self.calls_state.note_phase(mapped) {
            self.pending_outgoing_call = None;
            self.retire_ended_call(&mut ended);
            if let Some(reason) = ended.reason {
                self.pending_notices.push(reason);
            }
            return;
        }
        if mapped == calls::CallPhase::Active {
            self.apply_pending_link_approval();
        }
    }

    /// Applies the approval choice the create dialog
    /// remembered for the link this device just joined,
    /// once the call is live and the backend's approval
    /// handle exists, the egui rule.
    fn apply_pending_link_approval(&mut self) {
        let Some(pending) = self.pending_outgoing_call.take() else {
            return;
        };
        if let Some(enabled) = pending.approval {
            if self.calls_state.active.as_ref().is_some_and(|call| call.shape.link)
                && self.backend.set_call_approval(enabled).is_ok()
            {
                if let Some(call) = self.calls_state.active.as_mut() {
                    call.note_approval_send(enabled);
                }
            }
        }
    }

    /// A link create or preview failed. A failure that
    /// belongs to the join dialog stands inline under
    /// its field while the field still holds the attempt
    /// that failed; a stale failure paints nothing and
    /// the newer link, blocked by the busy guard, is
    /// dispatched now. With the join dialog closed the
    /// failure is the create dialog's and stands inline
    /// there too, the module's failure note.
    fn on_call_link_failed(&mut self, message: String) {
        let join_open = self.calls_state.sheet == calls::Sheet::LinkJoin;
        if join_open {
            let current = self.calls_state.link_input.trim().to_owned();
            if !self.calls_state.link_attempt.is_empty() && current == self.calls_state.link_attempt
            {
                self.calls_state.link_preview = None;
                self.calls_state.note_link_failed(message);
                return;
            }
            self.calls_state.link_busy = false;
            self.redispatch_queued_link_preview();
            return;
        }
        self.calls_state.note_link_failed(message);
    }

    /// Dispatches the join field's current link when it
    /// is not the attempt already settled: pasting a
    /// second link while a resolution is in flight is
    /// blocked by the busy guard, so its resolution
    /// goes out when busy clears, the egui rule.
    fn redispatch_queued_link_preview(&mut self) {
        if self.calls_state.sheet != calls::Sheet::LinkJoin || self.calls_state.link_busy {
            return;
        }
        let current = self.calls_state.link_input.trim().to_owned();
        if current.is_empty() || current == self.calls_state.link_attempt {
            return;
        }
        if self.calls_state.link_preview.as_ref().is_some_and(|preview| preview.url == current) {
            return;
        }
        if self.calls_state.apply(CallsAction::PreviewLink) {
            return;
        }
        self.dispatch_link_preview();
    }

    /// Sends the standing preview attempt through the
    /// port. A dispatch that never left answers inline
    /// in the dialog, never a busy flag that only an
    /// answer event could clear.
    fn dispatch_link_preview(&mut self) {
        let link = self.calls_state.link_attempt.clone();
        if self.mode != ShellMode::Live {
            self.calls_state
                .note_link_failed(calls::s("call.live_mode_only", self.locale).to_owned());
            return;
        }
        if let Err(error) = self.backend.preview_call_link(&link) {
            self.calls_state.note_link_failed(error.to_string());
        }
    }

    fn on_calls_action(&mut self, action: CallsAction, cx: &mut Context<Self>) {
        if let CallsAction::FocusField(field) = action {
            self.calls_state.apply(CallsAction::FocusField(field));
            self.text_target = TextTarget::Calls(field);
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
            return;
        }
        // Closing the dial sheet abandons its lookup
        // claim, so a late answer changes nothing, the
        // egui dial close rule.
        if action == CallsAction::CloseSheet && self.calls_state.sheet == calls::Sheet::Dialpad {
            self.calls_state.dial.checking = None;
            self.calls_state.dial.not_found = None;
            self.calls_state.dial.error = None;
        }
        let settled = self.calls_state.apply(action.clone());
        if settled {
            cx.notify();
            return;
        }
        match action {
            CallsAction::Back => self.go(Destination::Chats, cx),
            CallsAction::OpenChat(peer_id) => match parse_chat_id(&peer_id) {
                Some(chat_id) if self.model().chat(chat_id).is_some() => {
                    self.activate_chat(chat_id, cx)
                }
                _ => self.toast(
                    ToastKind::Info,
                    calls::s("call.open_chat_first", self.locale).to_owned(),
                    None,
                    cx,
                ),
            },
            CallsAction::StartCall { peer_id, kind } => {
                self.call_peer(&peer_id, kind.is_video(), cx)
            }
            CallsAction::PickerEnter => match self.calls_state.picker_selected.clone() {
                Some(peer_id) => self.call_peer(&peer_id, false, cx),
                None => cx.notify(),
            },
            CallsAction::DialSubmit => {
                // The same LookupContact check the
                // new-chat dialpad runs; the sheet tracks
                // the in-flight input so a late outcome
                // for a replaced input is ignored.
                if self.mode != ShellMode::Live {
                    self.calls_state
                        .note_dial_failed(calls::s("call.live_mode_only", self.locale).to_owned());
                    cx.notify();
                    return;
                }
                let phone = self.calls_state.dial.number.trim().to_owned();
                if let Err(error) = self.backend.lookup_contact(&ContactLookup::Phone(phone)) {
                    self.calls_state.note_dial_failed(error.to_string());
                }
                cx.notify();
            }
            CallsAction::CreateLink => {
                if self.mode != ShellMode::Live {
                    self.calls_state
                        .note_link_failed(calls::s("call.live_mode_only", self.locale).to_owned());
                    cx.notify();
                    return;
                }
                let video = self.calls_state.link_create_kind.is_video();
                if let Err(error) = self.backend.create_call_link(video) {
                    self.calls_state.note_link_failed(error.to_string());
                }
                cx.notify();
            }
            CallsAction::PreviewLink => {
                self.dispatch_link_preview();
                cx.notify();
            }
            CallsAction::CopyLink(url) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                self.toast(ToastKind::Info, "Call link copied", None, cx);
            }
            CallsAction::ShareLink(url) => {
                // Share hands the resolved link to the
                // send picker, the egui join dialog rule;
                // closing without sending returns there.
                self.calls_state.apply(CallsAction::OpenLinkSend { url, from_join: true });
                cx.notify();
            }
            CallsAction::SendLinkTo(peer_id) => {
                let url = self.calls_state.link_send_url.clone();
                match parse_chat_id(&peer_id) {
                    Some(chat_id) if !url.is_empty() => {
                        match self.backend.send_message(chat_id, &url, None) {
                            Ok(_) => {
                                self.drain_backend_events();
                                self.activate_chat(chat_id, cx);
                            }
                            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                        }
                    }
                    _ => self.toast(
                        ToastKind::Info,
                        calls::s("call.open_chat_first", self.locale).to_owned(),
                        None,
                        cx,
                    ),
                }
            }
            CallsAction::ClearPeerHistory(peer_id) => {
                // No backend command deletes call
                // history; the clear stands locally for
                // this session, as before, and never
                // pretends to sync.
                self.calls_cleared_peers.insert(peer_id);
                cx.notify();
            }
            CallsAction::RetryHistory => match self.backend.request_call_history() {
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            CallsAction::JoinLink => self.join_call_link(cx),
            CallsAction::AcceptCall => {
                self.dispatch_call_action(|backend| backend.accept_call(), cx)
            }
            CallsAction::DeclineCall => {
                self.dispatch_call_action(|backend| backend.reject_call(), cx)
            }
            CallsAction::EndCall => self.dispatch_call_action(|backend| backend.end_call(), cx),
            CallsAction::ToggleControl(kind) => {
                // The flip already settled the display
                // and queued its backup; a dispatch that
                // never left rolls exactly that flip
                // back, because no answer event can come.
                let value = self.calls_state.active.as_ref().map(|call| match kind {
                    calls::ControlKind::Mute => call.muted,
                    calls::ControlKind::Speaker => call.speaker,
                    calls::ControlKind::Camera => call.camera_on,
                    calls::ControlKind::Hand => call.hand_raised,
                    _ => false,
                });
                let Some(value) = value else {
                    cx.notify();
                    return;
                };
                let dispatched = match kind {
                    calls::ControlKind::Mute => self.backend.set_call_muted(value),
                    calls::ControlKind::Speaker => self.backend.set_call_speaker(value),
                    calls::ControlKind::Camera => self.backend.set_call_video(value),
                    calls::ControlKind::Hand => self.backend.set_call_hand_raised(value),
                    _ => Ok(()),
                };
                if let Err(error) = dispatched {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.fail_control(kind);
                    }
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
                cx.notify();
            }
            CallsAction::SendReaction(_) => {
                let emoji =
                    self.calls_state.active.as_ref().and_then(|call| call.my_reaction.clone());
                if let Err(error) = self.backend.send_call_reaction(emoji.as_deref()) {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.fail_control(calls::ControlKind::Reaction);
                    }
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
                cx.notify();
            }
            CallsAction::InviteParticipant(peer_id) => {
                let dispatched = parse_chat_id(&peer_id)
                    .ok_or_else(|| "That contact is no longer available.".to_owned())
                    .and_then(|chat_id| {
                        self.backend
                            .invite_call_participant(chat_id)
                            .map_err(|error| error.to_string())
                    });
                match dispatched {
                    Ok(address) => {
                        // Settlement matches the roster
                        // snapshot's identity for the
                        // invitee, not the picker row.
                        if let Some(call) = self.calls_state.active.as_mut() {
                            call.retarget_invite(&address);
                        }
                    }
                    Err(message) => {
                        if let Some(call) = self.calls_state.active.as_mut() {
                            call.fail_control(calls::ControlKind::Invite);
                        }
                        self.toast(ToastKind::Info, message, None, cx);
                    }
                }
                cx.notify();
            }
            CallsAction::AdmitWaiting(address) => self.dispatch_waiting(&address, true, cx),
            CallsAction::DenyWaiting(address) => self.dispatch_waiting(&address, false, cx),
            CallsAction::ToggleApproval(enabled) => {
                if let Err(error) = self.backend.set_call_approval(enabled) {
                    if let Some(call) = self.calls_state.active.as_mut() {
                        call.fail_control(calls::ControlKind::Approval);
                        if let Some(waiting) = call.waiting.as_mut() {
                            waiting.approval_required = !enabled;
                        }
                    }
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
                cx.notify();
            }
            _ => cx.notify(),
        }
    }

    /// Accept, decline and end share one dispatch rule:
    /// the state already latched `action_pending` (and
    /// the declined flag), and a dispatch that never
    /// left releases the latch, because it clears only
    /// in phase events a dead channel cannot produce.
    fn dispatch_call_action(
        &mut self,
        send: impl FnOnce(&mut dyn BackendPort) -> crate::backend::BackendResult<()>,
        cx: &mut Context<Self>,
    ) {
        match send(&mut *self.backend) {
            Ok(()) => {
                self.drain_backend_events();
            }
            Err(error) => {
                if let Some(call) = self.calls_state.active.as_mut() {
                    call.action_pending = false;
                    call.declined = false;
                }
                self.toast(ToastKind::Info, error.to_string(), None, cx);
            }
        }
        cx.notify();
    }

    /// Admit and deny share the waiting latch: a
    /// dispatch that never left releases exactly that
    /// user's latch, the egui waiting queue rule.
    fn dispatch_waiting(&mut self, address: &str, admit: bool, cx: &mut Context<Self>) {
        let dispatched = if admit {
            self.backend.admit_waiting_user(address)
        } else {
            self.backend.deny_waiting_user(address)
        };
        if let Err(error) = dispatched {
            if let Some(call) = self.calls_state.active.as_mut() {
                call.fail_control(calls::ControlKind::WaitingAdmit);
            }
            self.toast(ToastKind::Info, error.to_string(), None, cx);
        }
        cx.notify();
    }

    // -- media --------------------------------------------------------------

    /// Gallery items resolved from the backend messages:
    /// photos, documents and links, newest first. Each
    /// item takes its message's media payload, so tiles
    /// with pixels paint them and the rest keep their
    /// placeholder; nothing is invented to fill them.
    fn media_items(&self) -> Vec<media::MediaItem> {
        let mut items = Vec::new();
        for chat in self.model().chats() {
            let Ok(messages) = self.backend.messages(chat.id) else {
                continue;
            };
            for message in messages {
                let kind = match message.kind {
                    MessageKind::Image => media::MediaKind::Photo,
                    MessageKind::Video => {
                        media::MediaKind::Video { duration_secs: message.video_secs }
                    }
                    MessageKind::Document => media::MediaKind::Document {
                        name: message.body.clone(),
                        size_bytes: 0,
                        page_count: None,
                    },
                    MessageKind::Text => {
                        let Some(url) =
                            message.body.split_whitespace().find(|word| word.starts_with("http"))
                        else {
                            continue;
                        };
                        media::MediaKind::Link { url: url.to_owned(), title: String::new() }
                    }
                    MessageKind::Voice
                    | MessageKind::Location
                    | MessageKind::Poll
                    | MessageKind::Event => continue,
                };
                let mut item = media::MediaItem::photo(
                    message.id.0,
                    match &message.sender {
                        Sender::Me => "You".to_owned(),
                        Sender::Other(name) => name.clone(),
                    },
                    crate::model::format_day_label(message.sent_at, self.model().now_minutes()),
                );
                item.chat = Some(chat.id);
                item.chat_name = chat.name.clone();
                item.caption = match message.kind {
                    MessageKind::Image | MessageKind::Video => message.body.clone(),
                    _ => String::new(),
                };
                item.kind = kind;
                item.starred = message.starred;
                item.mine = matches!(message.sender, Sender::Me);
                item.apply_message_media(&message);
                items.push((message.sent_at, item));
            }
        }
        items.sort_by_key(|(sent_at, _)| std::cmp::Reverse(*sent_at));
        items.into_iter().map(|(_, item)| item).collect()
    }

    fn on_media_action(&mut self, action: MediaAction, cx: &mut Context<Self>) {
        match action {
            MediaAction::CloseGallery => self.go(Destination::Chats, cx),
            MediaAction::SelectTab(tab) => {
                self.gallery_state.set_tab(tab);
                cx.notify();
            }
            MediaAction::OpenItem(id) => self.open_media_item(id, cx),
            MediaAction::ToggleSelect(id) => {
                self.gallery_state.toggle_select(id);
                cx.notify();
            }
            MediaAction::EnterSelection => {
                self.gallery_state.set_selecting(true);
                cx.notify();
            }
            MediaAction::SelectAllVisible => {
                let items = self.media_items();
                self.gallery_state.select_all_visible(&items);
                cx.notify();
            }
            MediaAction::ClearSelection => {
                self.gallery_state.clear_selection();
                cx.notify();
            }
            MediaAction::ForwardSelection => {
                let selected: Vec<media::MediaId> =
                    self.gallery_state.selection.iter().copied().collect();
                self.open_forward_picker(selected, cx);
            }
            MediaAction::DeleteSelection => {
                let selected: Vec<MessageId> =
                    self.gallery_state.selection.iter().map(|id| MessageId(id.0)).collect();
                let mut deleted = 0usize;
                for id in selected {
                    if self.backend.delete_message(id).is_ok() {
                        deleted += 1;
                    }
                }
                self.gallery_state.clear_selection();
                self.drain_backend_events();
                self.refresh_rows(RowsRefresh::Reset);
                if deleted > 0 {
                    self.toast(
                        ToastKind::Info,
                        if deleted == 1 {
                            i18n::t("menu.deleted_toast", self.locale).to_owned()
                        } else {
                            format!("{deleted} messages deleted")
                        },
                        None,
                        cx,
                    );
                } else {
                    cx.notify();
                }
            }
            MediaAction::OpenItemMenu(id) => {
                self.gallery_state.menu_for = Some(id);
                cx.notify();
            }
            MediaAction::CloseItemMenu => {
                self.gallery_state.menu_for = None;
                cx.notify();
            }
            MediaAction::Item { id, action } => self.on_media_item(id, action, cx),
            MediaAction::ViewerClose => {
                self.gallery_state.close_viewer();
                // Closing drops the player: playback
                // pauses by removal and the worker stops,
                // and fullscreen leaves with the viewer.
                self.drop_conv_video();
                self.conv_video_timer = None;
                self.exit_window_fullscreen(cx);
                self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                cx.notify();
            }
            MediaAction::ViewerPrevious => {
                let items = self.media_items();
                let viewable = self.gallery_state.viewable_ids(&items);
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.previous(&viewable);
                }
                self.sync_conv_video(cx);
                cx.notify();
            }
            MediaAction::ViewerNext => {
                let items = self.media_items();
                let viewable = self.gallery_state.viewable_ids(&items);
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.next(&viewable);
                }
                self.sync_conv_video(cx);
                cx.notify();
            }
            MediaAction::ViewerTogglePlay => {
                // A GIF looping under autoplay wears no
                // transport and no toggle: the tap and
                // the Activate key leave it looping, the
                // egui badge-only rule. With no player
                // standing yet the gesture still fetches.
                if self.conv_video.is_some() && self.viewer_gif_loop() {
                    cx.notify();
                    return;
                }
                // With a player standing the disc toggles
                // it; without one it is the fetch or retry
                // gesture for the shown video. A photo
                // standing in the viewer fetches nothing.
                let toggled = match &mut self.conv_video {
                    Some(stage) => {
                        stage.apply(VideoTransportAction::TogglePlay);
                        true
                    }
                    None => false,
                };
                if toggled {
                    self.ensure_conv_video_timer(cx);
                } else if self.viewer_video_fetch().is_some() {
                    if let Some(viewer) = &self.gallery_state.viewer {
                        let id = MessageId(viewer.current.0);
                        self.fetch_conv_video(id, cx);
                    }
                }
                cx.notify();
            }
            MediaAction::ViewerTransport(action) => {
                // No transport stands over a looping GIF,
                // so no transport gesture reaches it; the
                // header keeps the fullscreen toggle.
                if self.viewer_gif_loop() {
                    cx.notify();
                    return;
                }
                // Fullscreen is the window's, not the
                // player's: the same toggle the viewer
                // header and the status transport take.
                if matches!(action, video_stage::TransportAction::ToggleFullscreen) {
                    self.toggle_window_fullscreen(cx);
                } else if let Some(stage) = &mut self.conv_video {
                    stage.apply(action);
                }
                cx.notify();
            }
            MediaAction::ViewerZoomIn => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom_in();
                }
                cx.notify();
            }
            MediaAction::ViewerZoomOut => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom_out();
                }
                cx.notify();
            }
            MediaAction::ViewerZoomReset => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom = 1.0;
                }
                cx.notify();
            }
            MediaAction::ViewerToggleChrome => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.chrome = !viewer.chrome;
                }
                cx.notify();
            }
            MediaAction::ViewerToggleFullscreen => self.toggle_window_fullscreen(cx),
            MediaAction::ViewerJump(id) => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.current = id;
                    viewer.zoom = 1.0;
                }
                self.sync_conv_video(cx);
                cx.notify();
            }
            MediaAction::Attach(kind) => self.on_attach_kind(kind, cx),
            MediaAction::CloseAttach => {
                self.attach_state.close();
                cx.notify();
            }
            MediaAction::RemoveStaged(id) => {
                self.staged.retain(|entry| entry.item.id != id);
                if self.staged.is_empty() {
                    self.staged_caption.clear();
                }
                cx.notify();
            }
            MediaAction::ToggleStagedViewOnce => {
                if self.staged.len() == 1 {
                    self.staged[0].item.view_once = !self.staged[0].item.view_once;
                }
                cx.notify();
            }
            MediaAction::SendStaged => self.send_staged(cx),
            MediaAction::SelectPickerTab(tab) => {
                if tab == PickerTab::Stickers && self.picker_state.tab != PickerTab::Stickers {
                    self.refresh_sticker_packs();
                }
                if tab == PickerTab::Gifs && self.picker_state.tab != PickerTab::Gifs {
                    self.refresh_local_gifs();
                }
                self.picker_state.tab = tab;
                cx.notify();
            }
            MediaAction::SelectEmojiCategory(category) => {
                self.picker_state.category = category;
                cx.notify();
            }
            MediaAction::SetSkinTone(tone) => {
                self.picker_state.skin_tone = tone;
                cx.notify();
            }
            MediaAction::SelectStickerPack(pack) => {
                self.picker_state.pack = pack;
                cx.notify();
            }
            MediaAction::PickEmoji(glyph) => {
                if self.channels_emoji_open {
                    // The egui create page rule: a pick
                    // appends to the channel name.
                    self.channels_state.create.name.push_str(&glyph);
                    self.channels_emoji_open = false;
                } else {
                    self.pending_emoji = Some(glyph);
                }
                cx.notify();
            }
            MediaAction::PickSticker(id) => self.send_sticker(id, cx),
            MediaAction::ToggleStickerFavorite(id) => {
                let favorite = self.backend.local_sticker_favorites().contains(&id);
                match self.backend.set_local_sticker_favorite(id, !favorite) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_sticker_marks();
                    }
                    Err(error) => {
                        self.toast(ToastKind::Info, error.to_string(), None, cx);
                    }
                }
                cx.notify();
            }
            MediaAction::PickGif(id) => self.send_local_gif(id, cx),
            MediaAction::CameraTakePhoto => self.take_camera_photo(cx),
            MediaAction::CameraCancel => self.close_camera(cx),
            MediaAction::LocationSearch => self.search_places(cx),
            MediaAction::PickPlace(index) => {
                if let Some(place) = self.place_results.get(index).cloned() {
                    self.location_state.pick_place(index, &place);
                }
                cx.notify();
            }
            MediaAction::LocationZoomBy(steps) => {
                self.location_state.zoom_by(steps);
                cx.notify();
            }
            MediaAction::SendLocation => self.send_location(cx),
            MediaAction::CloseLocation if self.leave_deep_door(cx) => {}
            MediaAction::CloseLocation
            | MediaAction::CloseContacts
            | MediaAction::ClosePoll
            | MediaAction::CloseForward => {
                self.media_overlay = None;
                self.text_target = TextTarget::None;
                cx.notify();
            }
            MediaAction::CloseEvent => {
                self.media_overlay = None;
                self.text_target = TextTarget::None;
                self.event_edit = None;
                self.event_draft = media::EventDraft::default();
                cx.notify();
            }
            MediaAction::ToggleContact(id) => {
                self.contact_state.toggle(id);
                cx.notify();
            }
            MediaAction::SendContacts => self.send_contacts(cx),
            MediaAction::ToggleForwardTarget(chat_id) => {
                if !self.forward_state.toggle(chat_id) {
                    self.toast(
                        ToastKind::Info,
                        "You can forward to up to 5 chats at a time.",
                        None,
                        cx,
                    );
                } else {
                    cx.notify();
                }
            }
            MediaAction::SendForward => self.send_forward(cx),
            MediaAction::PollAddOption => {
                self.poll_draft.add_option();
                cx.notify();
            }
            MediaAction::PollRemoveOption(index) => {
                self.poll_draft.remove_option(index);
                cx.notify();
            }
            MediaAction::PollToggleMultiple => {
                self.poll_draft.allow_multiple = !self.poll_draft.allow_multiple;
                cx.notify();
            }
            MediaAction::SendPoll => {
                if let Some(error) = self.poll_draft.validation_error() {
                    self.toast(ToastKind::Info, error, None, cx);
                } else if let Some(chat_id) = self.open_chat {
                    let question = self.poll_draft.question.clone();
                    let options = self.poll_draft.options.clone();
                    let multiple = self.poll_draft.allow_multiple;
                    match self.backend.send_poll(chat_id, &question, &options, multiple) {
                        Ok(()) => {
                            self.poll_draft = media::PollDraft::default();
                            self.media_overlay = None;
                            self.text_target = TextTarget::None;
                            self.drain_backend_events();
                            self.refresh_rows(RowsRefresh::Append);
                            conversation::scroll_to_bottom(&self.list_state);
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                } else {
                    self.toast(ToastKind::Info, "Select a chat first", None, cx);
                }
            }
            MediaAction::EventToggleExtraGuests => {
                self.event_draft.allow_extra_guests = !self.event_draft.allow_extra_guests;
                cx.notify();
            }
            MediaAction::CreateEvent => {
                let effective_draft = self.event_draft_for_submit();
                if let Some(error) = effective_draft.validation_error() {
                    self.toast(ToastKind::Info, i18n::t(error, self.locale), None, cx);
                } else if let Some(chat_id) = self.open_chat {
                    let draft = &effective_draft;
                    let start =
                        media::event_minutes(&draft.start_date, &draft.start_time).unwrap_or(0);
                    let end = if draft.end_time.trim().is_empty() {
                        None
                    } else {
                        let end_date = if draft.end_date.trim().is_empty() {
                            &draft.start_date
                        } else {
                            &draft.end_date
                        };
                        media::event_minutes(end_date, &draft.end_time)
                    };
                    let fields = crate::backend::EventDraftFields {
                        name: draft.name.clone(),
                        description: draft.description.clone(),
                        start_wall_minutes: start,
                        end_wall_minutes: end,
                        location: draft.location.clone(),
                        link: draft.link.clone(),
                        extra_guests: draft.allow_extra_guests,
                    };
                    // The standing draft edits its bound
                    // event or creates a new one; a
                    // binding whose chat no longer stands
                    // open dispatches nothing.
                    let editing = self.event_edit;
                    let outcome = match editing {
                        Some((bound_chat, id)) if bound_chat == chat_id => {
                            self.backend.edit_event(id, &fields, false)
                        }
                        Some(_) => Err(crate::backend::BackendError::Invalid(
                            "That event is no longer available.",
                        )),
                        None => self.backend.create_event(chat_id, &fields),
                    };
                    match outcome {
                        Ok(()) => {
                            self.event_draft = media::EventDraft::default();
                            self.event_edit = None;
                            self.media_overlay = None;
                            self.text_target = TextTarget::None;
                            self.drain_backend_events();
                            if editing.is_some() {
                                self.refresh_rows(RowsRefresh::Remeasure);
                            } else {
                                self.refresh_rows(RowsRefresh::Append);
                                conversation::scroll_to_bottom(&self.list_state);
                            }
                            cx.notify();
                        }
                        Err(error) => {
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                } else {
                    self.toast(ToastKind::Info, "Select a chat first", None, cx);
                }
            }
            MediaAction::FocusField(field) => {
                self.media_focused = Some(field);
                self.text_target = match field {
                    media::FieldId::GallerySearch => TextTarget::GallerySearch,
                    media::FieldId::PickerSearch => TextTarget::PickerSearch,
                    media::FieldId::LocationSearch => TextTarget::LocationSearch,
                    media::FieldId::ContactSearch => TextTarget::ContactSearch,
                    // The attach drafts' fields edit the
                    // shell's draft strings directly.
                    draft_field => TextTarget::Media(draft_field),
                };
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            MediaAction::ClearSearch(target) => {
                match target {
                    media::SearchTarget::Gallery => self.gallery_state.query.clear(),
                    media::SearchTarget::Picker => self.picker_state.query.clear(),
                    media::SearchTarget::Location => self.location_state.query.clear(),
                    media::SearchTarget::Contact => self.contact_state.query.clear(),
                    media::SearchTarget::Forward => self.forward_state.query.clear(),
                }
                cx.notify();
            }
        }
    }

    fn on_media_item(
        &mut self,
        id: media::MediaId,
        action: media::ItemAction,
        cx: &mut Context<Self>,
    ) {
        self.gallery_state.menu_for = None;
        match action {
            media::ItemAction::Open => self.on_media_action(MediaAction::OpenItem(id), cx),
            media::ItemAction::ToggleStar => {
                self.toggle_starred(MessageId(id.0));
                cx.notify();
            }
            media::ItemAction::CopyLink => {
                let link = self.media_items().into_iter().find_map(|item| {
                    if item.id != id {
                        return None;
                    }
                    match item.kind {
                        media::MediaKind::Link { url, .. } => Some(url),
                        _ => None,
                    }
                });
                if let Some(url) = link {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                    self.toast(ToastKind::Info, "Link copied", None, cx);
                }
            }
            media::ItemAction::ShowInChat => {
                let chat =
                    self.media_items().iter().find(|item| item.id == id).and_then(|item| item.chat);
                match chat {
                    Some(chat) => self.activate_chat(chat, cx),
                    None => cx.notify(),
                }
            }
            media::ItemAction::Forward => self.open_forward_picker(vec![id], cx),
            media::ItemAction::Download => match self.backend.download_media(MessageId(id.0)) {
                Ok(()) => {
                    self.toast(ToastKind::Info, i18n::t("menu.downloading", self.locale), None, cx);
                }
                Err(error) => {
                    self.toast(ToastKind::Info, error.to_string(), None, cx);
                }
            },
            media::ItemAction::Delete => {
                if self.backend.delete_message(MessageId(id.0)).is_ok() {
                    self.drain_backend_events();
                    self.refresh_rows(RowsRefresh::Reset);
                    self.toast(
                        ToastKind::Info,
                        i18n::t("menu.deleted_toast", self.locale),
                        None,
                        cx,
                    );
                } else {
                    cx.notify();
                }
            }
        }
    }

    fn on_attach_kind(&mut self, kind: AttachKind, cx: &mut Context<Self>) {
        self.attach_state.close();
        match kind {
            AttachKind::Location => self.media_overlay = Some(MediaOverlay::Location),
            AttachKind::Contact => {
                self.contact_state = media::ContactState { multi: true, ..Default::default() };
                self.media_overlay = Some(MediaOverlay::Contacts);
            }
            AttachKind::Poll => self.media_overlay = Some(MediaOverlay::Poll),
            AttachKind::Event => {
                self.event_edit = None;
                self.event_draft = media::EventDraft::default();
                self.media_overlay = Some(MediaOverlay::Event);
            }
            AttachKind::PhotoVideo => {
                self.prompt_attach(platform::AttachPick::PhotoVideo, cx);
                return;
            }
            AttachKind::Document => {
                self.prompt_attach(platform::AttachPick::Document, cx);
                return;
            }
            AttachKind::Audio => {
                self.prompt_attach(platform::AttachPick::Audio, cx);
                return;
            }
            AttachKind::Camera => {
                self.open_camera_capture(cx);
                return;
            }
        }
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("media-picker".to_owned());
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Open the platform file picker for one attach row
    /// and stage what it returns; refusals are named in
    /// a toast, never silently dropped.
    fn prompt_attach(&mut self, pick: platform::AttachPick, cx: &mut Context<Self>) {
        let prompt = platform::prompt_attach_files(cx, pick);
        cx.spawn(async move |this, cx| match prompt.await {
            Ok(Some(selection)) => {
                this.update(cx, |shell, cx| shell.stage_selection(selection, cx)).ok();
            }
            Ok(None) => {}
            Err(error) => {
                this.update(cx, |shell, cx| {
                    shell.toast(ToastKind::Info, error, None, cx);
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Open the platform file picker for one picture
    /// surface and adopt the pick: read, prepare square
    /// JPEG, then land the bytes where the target keeps
    /// them. A cancelled dialog changes nothing; a file
    /// that cannot be read or is not an image is an
    /// honest toast before anything is stored, the egui
    /// pickers' rule.
    fn prompt_picture(&mut self, target: PictureTarget, cx: &mut Context<Self>) {
        let prompt = platform::prompt_attach_files(cx, platform::AttachPick::Picture);
        cx.spawn(async move |this, cx| match prompt.await {
            Ok(Some(selection)) => {
                this.update(cx, |shell, cx| shell.adopt_picture(target, selection, cx)).ok();
            }
            Ok(None) => {}
            Err(error) => {
                this.update(cx, |shell, cx| {
                    shell.toast(ToastKind::Info, error, None, cx);
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn adopt_picture(
        &mut self,
        target: PictureTarget,
        selection: platform::AttachSelection,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = selection.staged.first() else {
            if let Some(refused) = selection.refused.first() {
                let name = refused
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| refused.path.display().to_string());
                self.toast(
                    ToastKind::Info,
                    format!("Could not use {name}: that file is not an image"),
                    None,
                    cx,
                );
            } else {
                cx.notify();
            }
            return;
        };
        let prepared = std::fs::read(&file.path)
            .map_err(|error| format!("Could not read that file: {error}"))
            .and_then(|bytes| {
                if target == PictureTarget::Wallpaper {
                    prepare_wallpaper_jpeg(&bytes)
                } else {
                    prepare_picture_jpeg(&bytes)
                }
            });
        let jpeg = match prepared {
            Ok(jpeg) => jpeg,
            Err(error) => {
                self.toast(ToastKind::Info, error, None, cx);
                return;
            }
        };
        match target {
            PictureTarget::ChannelCreate => {
                self.channels_state.create.photo = crate::avatar::photo_source(&jpeg);
                self.channel_create_picture = Some(jpeg);
                cx.notify();
            }
            PictureTarget::ChannelChange(id) => {
                let result = self.backend.set_channel_picture(id, jpeg);
                self.settle_channel_write(result, cx);
            }
            PictureTarget::GroupCreate => {
                self.new_chat_state.group.picture_picked = true;
                self.group_create_picture = Some(jpeg);
                cx.notify();
            }
            PictureTarget::GroupChange(id) => match self.backend.set_group_picture(id, jpeg) {
                Ok(()) => {
                    self.drain_backend_events();
                    cx.notify();
                }
                Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
            },
            PictureTarget::OwnProfile => {
                let mut settings = self.backend.settings();
                settings.own_photo = Some(std::sync::Arc::from(jpeg));
                match self.backend.update_settings(settings) {
                    Ok(()) => {
                        self.profile_editor.saving = true;
                        self.profile_editor.failed = None;
                        self.drain_backend_events();
                        cx.notify();
                    }
                    Err(error) => {
                        self.profile_editor.failed = Some(error.to_string());
                        cx.notify();
                    }
                }
            }
            PictureTarget::Wallpaper => {
                // The choice and its bytes persist together
                // through the port: the live adapter keeps
                // the photo beside the slot document.
                self.settings_state.wallpaper = settings_deep::WallpaperChoice::Photo;
                let mut settings = self.backend.settings();
                settings.chat_wallpaper = "photo".to_owned();
                settings.wallpaper_photo = Some(std::sync::Arc::from(jpeg));
                match self.backend.update_settings(settings) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_view();
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            PictureTarget::CommunityCreate => {
                let source = crate::avatar::photo_source(&jpeg);
                self.communities_state.create_photo_picked = true;
                self.community_create_picture = source.map(|source| (jpeg, source));
                cx.notify();
            }
        }
    }

    /// Stage picked, dropped or pasted files above the
    /// composer, in the order they were chosen.
    fn stage_selection(&mut self, selection: platform::AttachSelection, cx: &mut Context<Self>) {
        for file in selection.staged {
            let name = file
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| file.path.display().to_string());
            let kind = match file.kind {
                platform::AttachFileKind::Photo => media::StagedKind::Photo,
                platform::AttachFileKind::Video => media::StagedKind::Video,
                platform::AttachFileKind::Gif => media::StagedKind::Gif,
                platform::AttachFileKind::Audio => media::StagedKind::Audio,
                platform::AttachFileKind::Document => media::StagedKind::Document,
            };
            let thumb = match kind {
                media::StagedKind::Photo | media::StagedKind::Gif => {
                    Some(crate::asset_cache::resource_source(
                        file.path.clone(),
                        crate::asset_cache::ImageClass::Media,
                    ))
                }
                _ => None,
            };
            let id = self.next_staged_id;
            self.next_staged_id += 1;
            self.staged.push(StagedEntry {
                item: media::StagedItem {
                    id,
                    name,
                    kind,
                    thumb,
                    size_label: file.size_bytes.map_or_else(String::new, format_bytes),
                    view_once: false,
                },
                mime: attach_mime(&file.path, kind),
                path: file.path,
            });
        }
        if let Some(refused) = selection.refused.first() {
            let name = refused
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| refused.path.display().to_string());
            let reason = match refused.refusal {
                platform::AttachRefusal::WrongKind(_) => "that file type does not belong here",
                platform::AttachRefusal::NotAFile => "that is not a file",
                platform::AttachRefusal::Empty => "that file is empty",
                platform::AttachRefusal::TooLarge => "that file is too large to send",
            };
            self.toast(ToastKind::Info, format!("Could not attach {name}: {reason}"), None, cx);
        } else {
            cx.notify();
        }
    }

    /// Send every staged file through the port, the
    /// caption riding the first photo, video or
    /// document, the egui staged send's shape. A file
    /// that cannot be read or sent stays staged with
    /// its refusal named; sent files leave the tray.
    fn send_staged(&mut self, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        if self.staged.is_empty() {
            cx.notify();
            return;
        }
        let caption = self.staged_caption.trim().to_owned();
        let mut caption_pending = !caption.is_empty();
        let mut remaining = Vec::new();
        let mut failure: Option<String> = None;
        for entry in std::mem::take(&mut self.staged) {
            let kind = match entry.item.kind {
                media::StagedKind::Photo => OutgoingMediaKind::Photo,
                media::StagedKind::Video => OutgoingMediaKind::Video,
                media::StagedKind::Gif => OutgoingMediaKind::Gif,
                media::StagedKind::Document => OutgoingMediaKind::Document,
                media::StagedKind::Audio => OutgoingMediaKind::Audio,
            };
            let takes_caption = matches!(
                kind,
                OutgoingMediaKind::Photo | OutgoingMediaKind::Video | OutgoingMediaKind::Document
            );
            let data = match std::fs::read(&entry.path) {
                Ok(data) => data,
                Err(error) => {
                    failure = Some(format!("Could not read {}: {error}", entry.item.name));
                    remaining.push(entry);
                    continue;
                }
            };
            let media = OutgoingMedia {
                kind,
                data,
                mime: entry.mime.clone(),
                caption: if caption_pending && takes_caption {
                    caption.clone()
                } else {
                    String::new()
                },
                file_name: Some(entry.item.name.clone()),
                seconds: 0,
                view_once: entry.item.view_once,
                waveform: None,
            };
            match self.backend.send_media(chat_id, &media) {
                Ok(_) => {
                    if takes_caption {
                        caption_pending = false;
                    }
                }
                Err(error) => {
                    failure = Some(error.to_string());
                    remaining.push(entry);
                }
            }
        }
        self.staged = remaining;
        if self.staged.is_empty() {
            self.staged_caption.clear();
        }
        self.drain_backend_events();
        self.refresh_rows(RowsRefresh::Append);
        conversation::scroll_to_bottom(&self.list_state);
        match failure {
            Some(message) => self.toast(ToastKind::Info, message, None, cx),
            None => cx.notify(),
        }
    }

    /// Re-read the sticker packs on this device, the
    /// egui picker's opening rule: the same directory
    /// layout (`plugin-state/stickers`, one folder per
    /// pack, `name.txt` plus PNG files), read when the
    /// picker opens or its stickers tab is picked,
    /// never per frame. No pack is seeded or invented
    /// here; an empty directory paints the empty state.
    fn refresh_sticker_packs(&mut self) {
        let root = backend_data_dir().join("plugin-state").join("stickers");
        let mut packs = Vec::new();
        let mut files = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> =
                entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
            dirs.sort();
            for dir in dirs {
                let declared = std::fs::read_to_string(dir.join("name.txt")).unwrap_or_default();
                let declared = declared.trim();
                let name = if declared.is_empty() {
                    dir.file_name()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
                } else {
                    declared.to_owned()
                };
                let mut stickers: Vec<PathBuf> = std::fs::read_dir(&dir)
                    .map(|read| {
                        read.flatten()
                            .map(|entry| entry.path())
                            .filter(|path| {
                                path.is_file()
                                    && path
                                        .extension()
                                        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                stickers.sort();
                let mut items = Vec::new();
                for path in stickers {
                    // The stable path hash, so favorites
                    // and recents keep naming this file
                    // across rescans and pack changes; a
                    // pick from any entry (pack, favorites,
                    // recents) resolves through one map.
                    let id = media::local_media_id(&path);
                    let label = path.file_stem().map_or_else(
                        || "Sticker".to_owned(),
                        |stem| stem.to_string_lossy().into_owned(),
                    );
                    files.insert(id, path.clone());
                    items.push(media::StickerItem {
                        id,
                        label,
                        thumb: Some(crate::asset_cache::resource_source(
                            path,
                            crate::asset_cache::ImageClass::Sticker,
                        )),
                        favorite: self.backend.local_sticker_favorites().contains(&id),
                        recent: self.sticker_recents.contains(&id),
                    });
                }
                packs.push(media::StickerPack {
                    id: u64::try_from(packs.len() + 1).unwrap_or(u64::MAX),
                    name,
                    stickers: items,
                });
            }
        }
        packs.sort_by(|a, b| a.name.cmp(&b.name));
        self.sticker_packs = packs;
        self.sticker_files = files;
    }

    fn refresh_sticker_marks(&mut self) {
        let favorites = self.backend.local_sticker_favorites();
        for pack in &mut self.sticker_packs {
            for sticker in &mut pack.stickers {
                sticker.favorite = favorites.contains(&sticker.id);
                sticker.recent = self.sticker_recents.contains(&sticker.id);
            }
        }
    }

    /// Send one picked sticker: the pack file converts
    /// to the 512x512 WebP the wire carries, the egui
    /// sticker send's conversion, then rides the port's
    /// media send as a sticker.
    fn send_sticker(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        // A pick whose file left the standing scan (the
        // pack changed under the open picker) rescans
        // once before refusing, so every entry that
        // paints a sticker can still send it.
        if !self.sticker_files.contains_key(&id) {
            self.refresh_sticker_packs();
        }
        let Some(path) = self.sticker_files.get(&id).cloned() else {
            self.toast(ToastKind::Info, "That sticker is no longer on this device", None, cx);
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.refresh_sticker_packs();
                self.toast(
                    ToastKind::Info,
                    format!("Could not read the sticker file: {error}"),
                    None,
                    cx,
                );
                return;
            }
        };
        let webp = match sticker_webp(&bytes) {
            Ok(webp) => webp,
            Err(error) => {
                self.toast(ToastKind::Info, format!("Sticker: {error}"), None, cx);
                return;
            }
        };
        let media = OutgoingMedia {
            kind: OutgoingMediaKind::Sticker,
            data: webp,
            mime: "image/webp".to_owned(),
            caption: String::new(),
            file_name: None,
            seconds: 0,
            view_once: false,
            waveform: None,
        };
        match self.backend.send_media(chat_id, &media) {
            Ok(_) => {
                self.sticker_recents.retain(|recent| *recent != id);
                self.sticker_recents.insert(0, id);
                self.refresh_sticker_marks();
                self.emoji_open = false;
                self.drain_backend_events();
                self.refresh_rows(RowsRefresh::Append);
                conversation::scroll_to_bottom(&self.list_state);
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// A conversation video tile tapped: the gallery
    /// opens scoped to the chat on that video in the
    /// viewer, and its moving picture fetch starts, the
    /// egui tile click. View-once video never reaches
    /// here: its sealed row raises no action, and the
    /// fetch below would refuse it anyway.
    fn open_video(&mut self, id: MessageId, cx: &mut Context<Self>) {
        let Some(message) = self.model().message(id).cloned() else {
            return;
        };
        if message.view_once || message.kind != MessageKind::Video {
            return;
        }
        // The viewer takes the player over: the tile
        // loop stops whole, worker and atlas frames
        // included, the egui stream rule.
        self.drop_gif_tile();
        self.gif_tile_timer = None;
        if let Some(chat) = self.model().chat(message.chat_id) {
            let (chat_id, name) = (chat.id, chat.name.clone());
            self.gallery_state = GalleryState::for_chat(chat_id, name);
        }
        let items = self.media_items();
        if let Some(item) = items.iter().find(|item| item.id.0 == id.0) {
            self.gallery_state.open_viewer(item);
        }
        self.go(Destination::Surface(Surface::Media), cx);
        // One sync fetches a poster-standing video or
        // stages a landed source; asking twice would
        // toast a refusal twice in demo.
        self.sync_conv_video(cx);
        cx.notify();
    }

    /// Ask the backend for one video's moving picture,
    /// or start from the source already on the model.
    /// A refusal answers in the notice line, never a
    /// fake transport.
    fn fetch_conv_video(&mut self, id: MessageId, cx: &mut Context<Self>) {
        match self.backend.fetch_video(id) {
            Ok(()) => {
                self.drain_backend_events();
                self.sync_conv_video_player();
                self.ensure_conv_video_timer(cx);
            }
            Err(error) => {
                self.toast(ToastKind::Info, error.to_string(), None, cx);
            }
        }
    }

    /// Keep the viewer's player in step with the shown
    /// item: a video whose source landed starts paused
    /// on its first frame, stepping away or closing
    /// drops the stage. Also starts the fetch for a
    /// shown video still standing on its poster.
    fn sync_conv_video(&mut self, cx: &mut Context<Self>) {
        self.sync_conv_video_player();
        if self.conv_video.is_none() {
            if let Some(viewer) = &self.gallery_state.viewer {
                let id = MessageId(viewer.current.0);
                if self
                    .model()
                    .message(id)
                    .is_some_and(|m| m.kind == MessageKind::Video && !m.view_once)
                {
                    self.fetch_conv_video(id, cx);
                }
            }
        }
        self.ensure_conv_video_timer(cx);
    }

    /// Whether the viewer's shown item loops badge-only
    /// right now: the pure [`gif_viewer_loop`] rule over
    /// the shown message and the standing setting, read
    /// fresh so a setting flipped under an open viewer
    /// swaps badge and transport like the egui paint.
    fn viewer_gif_loop(&self) -> bool {
        let Some(viewer) = &self.gallery_state.viewer else {
            return false;
        };
        self.model().message(MessageId(viewer.current.0)).is_some_and(|message| {
            message.kind == MessageKind::Video
                && gif_viewer_loop(
                    message.gif_playback,
                    message.view_once,
                    self.settings_state.animated_autoplay,
                )
        })
    }

    fn sync_conv_video_player(&mut self) {
        let Some(viewer) = &self.gallery_state.viewer else {
            self.drop_conv_video();
            return;
        };
        let id = MessageId(viewer.current.0);
        if self.conv_video.as_ref().is_some_and(|stage| stage.key() == id.0.to_string()) {
            return;
        }
        let autoplay = self.settings_state.animated_autoplay;
        let source = self.model().message(id).and_then(|message| {
            if message.kind != MessageKind::Video || message.view_once {
                return None;
            }
            message.video_source.clone().map(|source| {
                (
                    source,
                    message.video_secs,
                    gif_viewer_loop(message.gif_playback, message.view_once, autoplay),
                )
            })
        });
        // Stepping to another item closes the old stage
        // first, evicting its last frame's tile.
        self.drop_conv_video();
        self.conv_video = source.map(|(source, seconds, loop_gif)| {
            let source = match source {
                StatusVideoSource::File(path) => video::VideoSource::File(path),
                StatusVideoSource::Bytes(bytes) => video::VideoSource::Bytes(bytes.to_vec()),
            };
            let mut stage = VideoStage::start(id.0.to_string(), source, seconds);
            // A GIF under autoplay plays on sight and
            // loops in the viewer, the egui
            // `start_video_player` rule; every other
            // video, and a GIF with autoplay off, stands
            // paused on its first frame for the transport.
            if loop_gif {
                stage.play();
            }
            stage
        });
    }

    /// Playback facts for the viewer props, while the
    /// stage stands on the shown item.
    fn conv_video_playback(&self) -> Option<status::VideoPlayback> {
        let viewer = self.gallery_state.viewer.as_ref()?;
        let stage = self.conv_video.as_ref()?;
        if stage.key() != viewer.current.0.to_string() {
            return None;
        }
        let transport = stage.transport();
        Some(status::VideoPlayback {
            frame: stage.frame(),
            playing: transport.playing,
            position_secs: transport.position_secs,
            duration_secs: transport.duration_secs,
            muted: transport.muted,
            fullscreen: self.window_fullscreen,
            failed: stage.failed().map(|error| video_stage::video_error_text(error, self.locale)),
            audio_note: stage
                .audio_note()
                .map(|error| video_stage::video_error_text(error, self.locale)),
            gif_loop: self.viewer_gif_loop(),
        })
    }

    /// The fetch state of the video the viewer shows,
    /// or `None` when it shows anything else. View-once
    /// video never stands in the viewer and never
    /// counts here either.
    fn viewer_video_fetch(&self) -> Option<ModelStatusFetch> {
        let viewer = self.gallery_state.viewer.as_ref()?;
        self.model()
            .message(MessageId(viewer.current.0))
            .filter(|message| message.kind == MessageKind::Video && !message.view_once)
            .map(|message| message.video_fetch)
    }

    /// Drive the conversation video stage on the frame
    /// cadence while it stands, and keep a waiting pump
    /// while the shown video's fetch is in flight: the
    /// source lands through the backend drain, which
    /// holds no context to arm a timer with, so the
    /// waiting pump syncs the player itself each tick
    /// and presents the first frame when it arrives.
    /// The task ends with the viewer, or once the shown
    /// item settles on its poster with no stage.
    fn ensure_conv_video_timer(&mut self, cx: &mut Context<Self>) {
        self.sync_conv_video_player();
        if !conv_video_timer_wanted(self.conv_video.is_some(), self.viewer_video_fetch()) {
            self.conv_video_timer = None;
            return;
        }
        if self.conv_video_timer.is_some() {
            return;
        }
        self.conv_video_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(33)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.gallery_state.viewer.is_none() {
                        shell.drop_conv_video();
                        shell.conv_video_timer = None;
                        return false;
                    }
                    // A source that landed since the last
                    // tick births its stage here; stepping
                    // to another item drops the old one.
                    shell.sync_conv_video_player();
                    if !conv_video_timer_wanted(
                        shell.conv_video.is_some(),
                        shell.viewer_video_fetch(),
                    ) {
                        shell.conv_video_timer = None;
                        return false;
                    }
                    let loop_gif = shell.viewer_gif_loop();
                    let autoplay = shell.settings_state.animated_autoplay;
                    if let Some(stage) = &mut shell.conv_video {
                        // The viewer GIF wraps at the end
                        // under autoplay, the egui pump;
                        // anything else pumps plain and
                        // holds its last frame. Replaced
                        // frames evict inside the pump, the
                        // FrameSlot rule.
                        let changed =
                            if loop_gif { stage.pump_loop(autoplay, cx) } else { stage.pump(cx) };
                        if changed || stage.transport().playing {
                            cx.notify();
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// Drops the GIF tile player whole: the decode
    /// worker stops with the stage, and its held frame
    /// retires into the queue the next render drains
    /// with the window in hand, so a tile that scrolled
    /// away, a viewer tap inside a window update, or an
    /// account reset leaves no atlas entry behind, the
    /// conversation stage's rule. Every path that
    /// drops the tile goes through here, never a bare
    /// assignment.
    fn drop_gif_tile(&mut self) {
        self.gif_tile_id = None;
        retire_stage_frame(
            self.gif_tile.take(),
            &mut self.gif_tile_retired,
            VideoStage::into_retired_frame,
        );
    }

    /// Whether the conversation tile can actually be
    /// seen right now, the pure
    /// [`gif_tile_surface_visible`] rule over the
    /// shell's standing facts: no gate holds the
    /// window, the connect screen does not stand, the
    /// layout paints the conversation (two-pane beside
    /// any panel but the status placeholder; single
    /// pane and portrait only on the conversation page
    /// with no drawer over it), and no covering overlay
    /// stands over the stream.
    fn gif_tile_surface_visible_now(&self) -> bool {
        let conversation_painted = self.open_chat.is_some()
            && match self.platform.mode {
                LayoutMode::TwoPane => self.destination != Destination::Surface(Surface::Status),
                LayoutMode::SinglePane | LayoutMode::Portrait => {
                    self.mobile_page == MobilePage::Conversation && !self.platform.drawer_open
                }
            };
        let overlay_covering = self.gallery_state.viewer.is_some()
            || self.status_state.overlay_open()
            || self.media_overlay.is_some()
            || self.camera_capture.is_some()
            || self.dialog.is_some()
            || self.bug_open
            || self.update_dialog_open;
        gif_tile_surface_visible(
            self.gate.is_some(),
            self.destination == Destination::Connect,
            conversation_painted,
            overlay_covering,
        )
    }

    /// Keep the tile player in step with the stream:
    /// the first visible GIF owns it and loops under
    /// animated autoplay, the rest keep their posters,
    /// and no visible GIF, or the viewer standing
    /// open, drops it. A candidate standing on its
    /// poster asks for its moving picture once,
    /// silently, the egui `ensure_video_fetch` rule;
    /// the answer lands through the backend drain and
    /// the poll cadence restarts the sync. A view-once
    /// GIF is never the candidate, so its bytes are
    /// never asked for here. Returns the candidate's
    /// fetch standing for the pump decision.
    fn sync_gif_tile(&mut self, _cx: &mut Context<Self>) -> Option<ModelStatusFetch> {
        // Only a tile somebody can see pumps or fetches:
        // behind the app gate, on the connect screen, on
        // a single-pane panel page, or under a covering
        // overlay the stage drops whole and no silent
        // fetch fires for a stale candidate, the egui
        // stream rule where an unpainted stream does
        // neither.
        if !self.gif_tile_surface_visible_now() {
            self.drop_gif_tile();
            return None;
        }
        let list_state = self.list_state.clone();
        let candidate = conversation::gif_tile_candidate(&self.rows, |index| {
            list_state.item_is_above_viewport(index) == Some(false)
                && list_state.item_is_below_viewport(index) == Some(false)
        });
        let Some((_, id)) = candidate else {
            self.drop_gif_tile();
            return None;
        };
        let Some(message) = self.model().message(id).cloned() else {
            self.drop_gif_tile();
            return None;
        };
        if message.kind != MessageKind::Video || !message.gif_playback || message.view_once {
            self.drop_gif_tile();
            return None;
        }
        let autoplay = self.settings_state.animated_autoplay;
        if self.gif_tile_id == Some(id) {
            if let Some(stage) = &mut self.gif_tile {
                // The setting switched under a standing
                // tile: autoplay on starts the loop,
                // off holds the presented frame.
                if autoplay && !stage.is_playing() && !stage.ended() {
                    stage.play();
                } else if !autoplay && stage.is_playing() {
                    stage.pause();
                }
            }
            return Some(message.video_fetch);
        }
        self.drop_gif_tile();
        match message.video_source.clone() {
            Some(source) => {
                let source = match source {
                    StatusVideoSource::File(path) => video::VideoSource::File(path),
                    StatusVideoSource::Bytes(bytes) => video::VideoSource::Bytes(bytes.to_vec()),
                };
                let mut stage = VideoStage::start(id.0.to_string(), source, message.video_secs);
                if autoplay {
                    stage.play();
                }
                self.gif_tile = Some(stage);
                self.gif_tile_id = Some(id);
            }
            None => {
                if gif_tile_fetch_wanted(
                    message.gif_playback,
                    message.view_once,
                    false,
                    message.video_fetch,
                    self.gif_tile_fetch_attempted.contains(&id),
                ) {
                    latch_gif_fetch(&mut self.gif_tile_fetch_attempted, id);
                    // Silent by rule: a refusal leaves the
                    // poster standing, never a toast over
                    // a tile the user did not tap.
                    let _ = self.backend.fetch_video(id);
                }
            }
        }
        Some(message.video_fetch)
    }

    /// Drive the GIF tile on the frame cadence while
    /// a visible tile actually ticks, and keep a
    /// waiting pump while its fetch is in flight.
    /// The pump stops whole when the tile leaves the
    /// viewport, the viewer opens, autoplay holds a
    /// settled frame, or the stream fails: no timer
    /// spins for a tile nobody sees.
    fn ensure_gif_tile_timer(&mut self, cx: &mut Context<Self>) {
        let fetch = self.sync_gif_tile(cx);
        if !self.gif_tile_timer_wanted_now(fetch) {
            self.gif_tile_timer = None;
            return;
        }
        if self.gif_tile_timer.is_some() {
            return;
        }
        self.gif_tile_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(33)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    let fetch = shell.sync_gif_tile(cx);
                    if !shell.gif_tile_timer_wanted_now(fetch) {
                        shell.gif_tile_timer = None;
                        return false;
                    }
                    let autoplay = shell.settings_state.animated_autoplay;
                    if let Some(stage) = &mut shell.gif_tile {
                        let changed = stage.pump_loop(autoplay, cx);
                        if changed || stage.is_playing() {
                            cx.notify();
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// The pump decision over the shell's standing
    /// facts, the pure [`gif_tile_timer_wanted`] rule
    /// applied to the tile as it stands.
    fn gif_tile_timer_wanted_now(&self, fetch: Option<ModelStatusFetch>) -> bool {
        gif_tile_timer_wanted(
            !self.gif_tile_surface_visible_now(),
            self.gif_tile.is_some(),
            self.gif_tile.as_ref().is_some_and(|stage| stage.is_playing()),
            self.gif_tile.as_ref().is_some_and(|stage| stage.has_frame()),
            self.gif_tile.as_ref().is_some_and(|stage| stage.failed().is_some()),
            self.settings_state.animated_autoplay,
            fetch,
        )
    }

    fn open_media_item(&mut self, id: media::MediaId, cx: &mut Context<Self>) {
        let items = self.media_items();
        let Some(item) = items.iter().find(|item| item.id == id).cloned() else {
            self.toast(ToastKind::Info, "That media is no longer available", None, cx);
            return;
        };
        match media::open_route(&item) {
            media::OpenRoute::Viewer => {
                if self.gallery_state.open_viewer(&item) {
                    self.focus_return = self.focus_stop.clone();
                    self.focus_stop = Some("media-viewer".to_owned());
                    self.sync_conv_video(cx);
                    cx.notify();
                } else {
                    self.toast(ToastKind::Info, "That media is no longer available", None, cx);
                }
            }
            media::OpenRoute::Download => {
                self.on_media_item(id, media::ItemAction::Download, cx);
            }
            media::OpenRoute::OpenLink(url) => cx.open_url(&url),
            media::OpenRoute::LocateInChat => match item.chat {
                Some(chat) => self.activate_chat(chat, cx),
                None => {
                    self.toast(ToastKind::Info, "View-once media opens in its chat", None, cx);
                }
            },
        }
    }

    /// Re-read the GIFs on this device from
    /// `plugin-state/gifs`, the sticker scan's opening
    /// rule: read when the picker opens or its GIFs tab
    /// is picked, never per frame, and never fetched
    /// from a remote provider.
    fn refresh_local_gifs(&mut self) {
        let root = backend_data_dir().join("plugin-state").join("gifs");
        let (items, files) = scan_local_gifs(&root, &self.gif_recents);
        self.gif_items = items;
        self.gif_files = files;
    }

    /// Send one picked local GIF through the port's
    /// media send as the looping form: the wire carries
    /// it as a video with gif playback, never a remote
    /// catalogue reference.
    fn send_local_gif(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        if !self.gif_files.contains_key(&id) {
            self.refresh_local_gifs();
        }
        let Some(path) = self.gif_files.get(&id).cloned() else {
            self.toast(ToastKind::Info, "That GIF is no longer on this device", None, cx);
            return;
        };
        let Some(mime) = media::gif_mime(&path) else {
            self.refresh_local_gifs();
            self.toast(ToastKind::Info, "That GIF is no longer on this device", None, cx);
            return;
        };
        let data = match std::fs::read(&path) {
            Ok(data) if !data.is_empty() => data,
            Ok(_) => {
                self.refresh_local_gifs();
                self.toast(ToastKind::Info, "That GIF file is empty", None, cx);
                return;
            }
            Err(error) => {
                self.refresh_local_gifs();
                self.toast(
                    ToastKind::Info,
                    format!("Could not read the GIF file: {error}"),
                    None,
                    cx,
                );
                return;
            }
        };
        let seconds =
            self.gif_items.iter().find(|gif| gif.id == id).map_or(0, |gif| gif.duration_secs);
        let media = OutgoingMedia {
            kind: OutgoingMediaKind::Gif,
            data,
            mime: mime.to_owned(),
            caption: String::new(),
            file_name: path.file_name().map(|name| name.to_string_lossy().into_owned()),
            seconds,
            view_once: false,
            waveform: None,
        };
        match self.backend.send_media(chat_id, &media) {
            Ok(_) => {
                self.gif_recents.retain(|recent| *recent != id);
                self.gif_recents.insert(0, id);
                for gif in &mut self.gif_items {
                    gif.recent = self.gif_recents.contains(&gif.id);
                }
                self.emoji_open = false;
                self.drain_backend_events();
                self.refresh_rows(RowsRefresh::Append);
                conversation::scroll_to_bottom(&self.list_state);
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// Open the attach Camera row's capture dialog: a
    /// worker thread opens the first camera and posts
    /// preview frames; the drain timer lands them. When
    /// no camera can open the dialog says so honestly
    /// and offers nothing to take. The previous session,
    /// if any, drops first, so at most one capture
    /// thread runs.
    fn open_camera_capture(&mut self, cx: &mut Context<Self>) {
        let (frame_tx, frame_rx) = std::sync::mpsc::sync_channel::<(Vec<u8>, u32, u32)>(1);
        let (setup_tx, setup_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let spawned = std::thread::Builder::new()
            .name("camera_capture".to_owned())
            .spawn(move || camera_capture_thread(frame_tx, setup_tx, stop_rx))
            .is_ok();
        self.camera_capture = Some(CameraCapture {
            frame_rx,
            setup_rx,
            stop_tx,
            ready: false,
            error: (!spawned).then(|| "Could not start the camera.".to_owned()),
            preview: None,
            last_frame: None,
        });
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("media-camera".to_owned());
        self.start_camera_timer(cx);
        cx.notify();
    }

    /// Drain the capture session on the preview cadence
    /// while its dialog stands; the task ends with the
    /// session. A setup or terminal failure reports
    /// itself and clears `ready`, which disables Take
    /// photo, so a frozen frame is never staged as
    /// fresh; a disconnected frame channel with no
    /// failure post reports the same way.
    fn start_camera_timer(&mut self, cx: &mut Context<Self>) {
        self.camera_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.camera_capture.is_none() {
                        shell.camera_timer = None;
                        return false;
                    }
                    if shell.drain_camera_capture() {
                        cx.notify();
                    }
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// One drain of the capture channels; `true` when
    /// the dialog state moved and the frame repaints.
    fn drain_camera_capture(&mut self) -> bool {
        let Some(capture) = &mut self.camera_capture else { return false };
        let mut moved = false;
        while let Ok(result) = capture.setup_rx.try_recv() {
            moved = true;
            match result {
                Ok(()) => capture.ready = true,
                Err(note) => {
                    capture.ready = false;
                    capture.error = Some(note);
                }
            }
        }
        loop {
            match capture.frame_rx.try_recv() {
                Ok(frame) => {
                    moved = true;
                    capture.preview = preview_source(&frame.0, frame.1, frame.2);
                    capture.last_frame = Some(frame);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if capture.error.is_none() {
                        moved = true;
                        capture.ready = false;
                        capture.error =
                            Some("The camera stopped. Close this and try again.".to_owned());
                    }
                    break;
                }
            }
        }
        moved
    }

    fn close_camera(&mut self, cx: &mut Context<Self>) {
        self.camera_capture = None;
        self.camera_timer = None;
        self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        cx.notify();
    }

    /// Take the photo from the dialog's latest preview
    /// frame: write it as a PNG into the pasted temp
    /// directory (the egui take's file, same lifecycle
    /// as a pasted image) and stage it as a photo above
    /// the composer, then close the dialog. No frame
    /// yet means no photo.
    fn take_camera_photo(&mut self, cx: &mut Context<Self>) {
        let Some((rgba, width, height)) = self
            .camera_capture
            .as_ref()
            .filter(|capture| capture.ready && capture.error.is_none())
            .and_then(|capture| capture.last_frame.clone())
        else {
            return;
        };
        let Some(image) = image::RgbaImage::from_raw(width, height, rgba) else {
            return;
        };
        let dir = backend_data_dir().join("pasted");
        let _ = std::fs::create_dir_all(&dir);
        static CAMERA_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let counter = CAMERA_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!(
            "pasted-{}-{}-{counter}.png",
            self.snapshot_now_unix(),
            std::process::id()
        ));
        if image.save(&path).is_err() {
            self.toast(ToastKind::Info, "Could not save the photo", None, cx);
            return;
        }
        self.camera_capture = None;
        self.camera_timer = None;
        self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        let selection = platform::classify_attach_paths(
            platform::AttachPick::PhotoVideo,
            std::slice::from_ref(&path),
        );
        self.stage_selection(selection, cx);
    }

    /// Run the place search off the UI thread, the egui
    /// picker's Nominatim query; only the newest
    /// search's answer lands.
    fn search_places(&mut self, cx: &mut Context<Self>) {
        let query = self.location_state.query.trim().to_owned();
        if query.is_empty() {
            cx.notify();
            return;
        }
        self.place_search_seq += 1;
        let seq = self.place_search_seq;
        self.location_state.searching = true;
        self.location_state.error = None;
        cx.spawn(async move |this, cx| {
            let outcome =
                cx.background_executor().spawn(async move { search_places_blocking(&query) }).await;
            this.update(cx, |shell, cx| {
                if shell.place_search_seq != seq {
                    return;
                }
                shell.location_state.searching = false;
                match outcome {
                    Ok(places) => {
                        shell.place_results = places;
                        shell.location_state.selected = None;
                    }
                    Err(()) => {
                        shell.place_results.clear();
                        shell.location_state.error =
                            Some("Place search failed. Check your connection.".to_owned());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn send_location(&mut self, cx: &mut Context<Self>) {
        if let Some(error) = self.location_state.validation_error() {
            self.toast(ToastKind::Info, error, None, cx);
            return;
        }
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let (Some(latitude), Some(longitude)) =
            (self.location_state.latitude, self.location_state.longitude)
        else {
            return;
        };
        let name = self.location_state.name.clone();
        match self.backend.send_location(chat_id, &name, latitude, longitude) {
            Ok(_) => {
                self.media_overlay = None;
                self.text_target = TextTarget::None;
                self.location_state = media::LocationState::default();
                self.place_results.clear();
                self.drain_backend_events();
                self.refresh_rows(RowsRefresh::Append);
                conversation::scroll_to_bottom(&self.list_state);
                cx.notify();
            }
            Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
        }
    }

    /// Send every picked contact as its own card, the
    /// native multi-pick settlement; a card the port
    /// refuses stays picked with its refusal named.
    fn send_contacts(&mut self, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let contacts = self.backend.contacts();
        let picked: Vec<u64> = self.contact_state.selected.iter().copied().collect();
        let mut failure: Option<String> = None;
        let mut sent = 0usize;
        for id in picked {
            let Some(contact) = contacts.iter().find(|contact| u64::from(contact.chat_id.0) == id)
            else {
                continue;
            };
            match self.backend.send_contact(chat_id, &contact.name, &contact.phone) {
                Ok(_) => {
                    sent += 1;
                    self.contact_state.selected.remove(&id);
                }
                Err(error) => failure = Some(error.to_string()),
            }
        }
        if sent > 0 && self.contact_state.selected.is_empty() {
            self.media_overlay = None;
            self.text_target = TextTarget::None;
        }
        self.drain_backend_events();
        self.refresh_rows(RowsRefresh::Append);
        conversation::scroll_to_bottom(&self.list_state);
        match failure {
            Some(message) => self.toast(ToastKind::Info, message, None, cx),
            None => cx.notify(),
        }
    }

    /// Open the forward picker over these messages from
    /// a fresh draft, the egui opening rule.
    fn open_forward_picker(&mut self, messages: Vec<media::MediaId>, cx: &mut Context<Self>) {
        if messages.is_empty() {
            cx.notify();
            return;
        }
        self.forward_state = media::ForwardState::new(messages);
        self.media_overlay = Some(MediaOverlay::Forward);
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("media-forward".to_owned());
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    /// Forward every picked message to every picked
    /// chat through the port, one wire command per
    /// pair, then close and clear the gallery selection.
    fn send_forward(&mut self, cx: &mut Context<Self>) {
        if !self.forward_state.can_send() {
            cx.notify();
            return;
        }
        let messages = self.forward_state.messages.clone();
        let status = self.forward_state.status;
        let targets = self.forward_state.picked.clone();
        let mut failure: Option<String> = None;
        for message in &messages {
            for target in &targets {
                if let Err(error) = self.backend.forward_message(MessageId(message.0), *target) {
                    failure = Some(error.to_string());
                }
            }
        }
        if let Some(status) = status {
            for target in &targets {
                if let Err(error) = self.backend.forward_status(status, *target) {
                    failure = Some(error.to_string());
                }
            }
        }
        self.media_overlay = None;
        self.text_target = TextTarget::None;
        self.forward_state = media::ForwardState::default();
        self.gallery_state.clear_selection();
        self.drain_backend_events();
        self.refresh_rows(RowsRefresh::Append);
        match failure {
            Some(message) => self.toast(ToastKind::Info, message, None, cx),
            None => cx.notify(),
        }
    }

    // -- connect ------------------------------------------------------------

    /// Connect strings with the catalog's wording where the
    /// core subset carries the key.
    fn connect_strings(&self) -> ConnectStrings {
        let mut strings = ConnectStrings::default();
        strings.back = self.label("common.back", strings.back);
        strings.close = self.label("common.close", strings.close);
        strings.add_account = self.label("account.add_account", strings.add_account);
        strings.log_out = self.label("account.log_out", strings.log_out);
        strings.quit = self.label("account.quit", strings.quit);
        strings
    }

    fn open_bug_center(&mut self, cx: &mut Context<Self>) {
        self.platform.bugs.mark_opened();
        self.bug_open = true;
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("bug-center".to_owned());
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn on_connect_action(&mut self, action: ConnectAction, cx: &mut Context<Self>) {
        match action {
            ConnectAction::Back | ConnectAction::TryDemo => {
                // A live shell has no demo to fall back to
                // and no chats to return to before linking;
                // the gate holds until the backend links.
                if self.mode == ShellMode::Live && self.platform.connect.gate_holds() {
                    cx.notify();
                    return;
                }
                self.account_open = false;
                self.go(Destination::Chats, cx);
            }
            ConnectAction::SetPairMode(mode) => {
                self.platform.connect.pair_mode = mode;
                self.phone_form.picker_open = false;
                // A payload stored while code mode stood
                // paints as soon as QR mode returns.
                let _ = self.sync_qr_payload();
                cx.notify();
            }
            ConnectAction::ToggleCountryPicker => {
                self.phone_form.picker_open = !self.phone_form.picker_open;
                cx.notify();
            }
            ConnectAction::FocusCountrySearch
            | ConnectAction::FocusPhoneNumber
            | ConnectAction::FocusPasskeyPin => {
                // The editors belong to a text field this
                // shell does not own yet; focus intent is
                // recorded on the shell root.
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ConnectAction::PickCountry(iso) => {
                if let Some(country) =
                    self.phone_form.countries.iter().find(|c| c.iso == iso).cloned()
                {
                    self.phone_form.country_name = country.name;
                    self.phone_form.flag = country.flag;
                    self.phone_form.dial_code = country.dial;
                    self.phone_form.selected_iso = country.iso;
                }
                self.phone_form.picker_open = false;
                cx.notify();
            }
            ConnectAction::MyProfile => {
                self.account_open = false;
                self.open_profile_editor(None, cx);
            }
            ConnectAction::ManageProfiles | ConnectAction::AddAccount => {
                self.account_open = false;
                self.go(Destination::Connect, cx);
            }
            ConnectAction::LockNow => {
                self.lock_app_now(cx);
            }
            ConnectAction::LogOut => {
                self.account_open = false;
                self.confirm_log_out(cx);
            }
            ConnectAction::BannerRetry => {
                self.banner_dismissed = false;
                cx.notify();
            }
            ConnectAction::BannerDismiss => {
                self.banner_dismissed = true;
                cx.notify();
            }
            ConnectAction::UpdateLater => {
                self.update_dialog_open = false;
                cx.notify();
            }
            ConnectAction::UpdatePrimary => match self.platform.update.phase {
                // The toast's and dialog's retry after a
                // failure re-runs the check, the egui rule.
                platform::UpdatePhase::Failed(_) => self.start_update_check(cx),
                // A system package cannot replace itself:
                // its offer primary opens the release page.
                platform::UpdatePhase::Available if self.update_system_package => {
                    cx.open_url(&crate::update::release_page_url());
                }
                platform::UpdatePhase::Available => self.start_update_download(cx),
                platform::UpdatePhase::Ready => self.restart_into_update(cx),
                _ => {}
            },
            ConnectAction::UpdateReleasePage => {
                cx.open_url(&crate::update::release_page_url());
            }
            ConnectAction::NeedHelp => {
                cx.open_url(HELP_CENTER_URL);
            }
            ConnectAction::TermsPrivacy => {
                cx.open_url(TERMS_URL);
            }
            ConnectAction::ClosePanel => {
                self.bug_open = false;
                self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                cx.notify();
            }
            ConnectAction::FocusBugSearch => {
                self.text_target = TextTarget::BugSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ConnectAction::ClearBugSearch => {
                self.bug_query.clear();
                cx.notify();
            }
            ConnectAction::SetBugFilter(filter) => {
                self.bug_filter = filter;
                cx.notify();
            }
            ConnectAction::ToggleBugDetails(index) => {
                self.bug_expanded =
                    if self.bug_expanded == Some(index) { None } else { Some(index) };
                cx.notify();
            }
            ConnectAction::SetBugState(index, state) => {
                let version = (state == platform::IssueState::Fixed)
                    .then(|| env!("CARGO_PKG_VERSION").to_owned());
                self.platform.bugs.set_state(index, state, version);
                cx.notify();
            }
            ConnectAction::DismissBug(index) => {
                self.platform.bugs.dismiss(index);
                self.bug_expanded = None;
                cx.notify();
            }
            ConnectAction::ClearBugs => {
                self.platform.bugs.clear();
                self.bug_expanded = None;
                cx.notify();
            }
            ConnectAction::CopyBugDetails(index) => {
                // One entry's details when named, the
                // whole log bundle otherwise; either way
                // the clipboard carries scrubbed text, so
                // a copied error never leaks an identifier
                // the bundle would have masked.
                let text = index
                    .and_then(|index| self.platform.bugs.entries().get(index))
                    .map(|entry| core::crash::scrub_for_display(&entry.message))
                    .unwrap_or_else(|| self.bug_bundle());
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                self.toast(ToastKind::Info, "Error details copied", None, cx);
            }
            ConnectAction::CopyBugBundle => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.bug_bundle()));
                self.toast(ToastKind::Info, "Error details copied", None, cx);
            }
            ConnectAction::ExportBugBundle => {
                // The same scrubbed markdown the copy
                // carries, written to a real file under
                // the data dir's bug-reports folder, the
                // egui export. The toast names the file
                // that landed, or states the failure.
                let bundle = self.bug_bundle();
                match platform::export_bug_bundle(
                    &bundle,
                    &backend_data_dir(),
                    self.snapshot_now_unix(),
                ) {
                    Ok(path) => {
                        let file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        self.toast(
                            ToastKind::Info,
                            format!("Bug bundle exported: {file}"),
                            None,
                            cx,
                        );
                    }
                    Err(error) => {
                        eprintln!("whatNext-gpui: bug bundle export failed: {error}");
                        self.toast(ToastKind::Error, "Could not export the bug bundle.", None, cx);
                    }
                }
            }
            _ => {
                let what = match action {
                    ConnectAction::RequestPairCode => "Pairing code request",
                    ConnectAction::RetryStart => "Connect retry",
                    ConnectAction::StartFresh => "Start fresh",
                    ConnectAction::GetStarted => "Get started",
                    ConnectAction::StartPasskeyCeremony(_) => "Passkey ceremony",
                    ConnectAction::AnswerPasskeyPin => "Passkey PIN",
                    ConnectAction::CancelPasskeyPin => "Passkey PIN cancel",
                    ConnectAction::ConfirmPasskey => "Passkey confirmation",
                    ConnectAction::SwitchAccount(_) => "Switch account",
                    ConnectAction::ExitDemo => "Exit demo",
                    ConnectAction::Quit => "Quit",
                    ConnectAction::CrashRestart => "Restart",
                    ConnectAction::ReportBug(_) => "Report bug",
                    ConnectAction::ReportAllBugs => "Report all bugs",
                    _ => "Connect action",
                };
                self.unavailable(what, cx);
            }
        }
    }

    /// The bug log as the scrubbed markdown bundle the
    /// copy and export actions both carry, the egui
    /// one-bundle rule.
    fn bug_bundle(&self) -> String {
        self.platform.bugs.bundle_markdown(env!("CARGO_PKG_VERSION"))
    }

    fn starred_row(&self, index: usize) -> Option<usize> {
        let starred: Vec<MessageId> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Message(message) if message.message.starred => {
                    Some(message.message.id)
                }
                _ => None,
            })
            .collect();
        // The dock lists newest first; rows run oldest first.
        let id = starred.iter().rev().nth(index)?;
        self.rows.iter().position(
            |row| matches!(row, ConversationRow::Message(message) if message.message.id == *id),
        )
    }

    fn toggle_mute_open(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let was_muted = self.model().chat(id).is_some_and(|chat| chat.muted);
        let _ = self.backend.set_muted(id, !was_muted);
        self.drain_backend_events();
        self.toast(
            ToastKind::Info,
            if was_muted { "Notifications unmuted" } else { "Notifications muted" },
            Some(Undo::Muted(id, was_muted)),
            cx,
        );
    }

    fn attach_requested(&mut self, cx: &mut Context<Self>) {
        if self.open_chat.is_some() {
            self.attach_state.open_first(&[]);
            self.focus_return = self.focus_stop.clone();
            self.focus_stop = Some("media-attach".to_owned());
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
        } else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
        }
    }

    // -- voice messages and message editing ---------------------------

    /// Mic press: start the take and state the
    /// recording chat state, the egui `start_recording`.
    /// An unavailable microphone surfaces its honest
    /// reason and no bar stands.
    fn start_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        let Some(chat_id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        match voice::Recorder::start() {
            Ok(recorder) => {
                self.recorder = Some(recorder);
                self.recording = Some(RecordingState::held(chat_id));
                self.recording_press_at = Some(Instant::now());
                let _ = self.backend.set_recording(chat_id, true);
                self.start_recording_timer(cx);
                cx.notify();
            }
            Err(message) => self.toast(ToastKind::Info, message, None, cx),
        }
    }

    /// The bar's cadence: repaint the timer and
    /// waveform, and auto-send at the five-minute cap.
    fn start_recording_timer(&mut self, cx: &mut Context<Self>) {
        self.recording_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.recording.is_none() {
                        return false;
                    }
                    if shell.recorder.as_ref().is_some_and(voice::Recorder::capped) {
                        shell.finish_recording(cx);
                        return false;
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// Mic release: a held take sends, a locked take
    /// keeps recording, and a plain click (a press too
    /// short to be a hold) locks, the desktop gesture.
    fn mic_released(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.recording else { return };
        let held_for = self.recording_press_at.map_or(Duration::ZERO, |at| at.elapsed());
        self.recording_press_at = None;
        match state.release() {
            voice::ReleaseOutcome::KeepRecording => cx.notify(),
            voice::ReleaseOutcome::Send if held_for < Duration::from_millis(400) => {
                if let Some(state) = &mut self.recording {
                    state.lock();
                }
                cx.notify();
            }
            voice::ReleaseOutcome::Send => self.finish_recording(cx),
        }
    }

    fn toggle_recording_pause(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &mut self.recording else { return };
        if !state.toggle_pause() {
            return;
        }
        let paused = state.paused;
        let chat_id = state.chat_id;
        if let Some(recorder) = &self.recorder {
            if recorder.is_paused() != paused {
                recorder.toggle_pause();
            }
        }
        // The peer state follows the take: paused reads
        // as no longer recording.
        let _ = self.backend.set_recording(chat_id, !paused);
        cx.notify();
    }

    /// Cancel: the capture drops, the peer state
    /// pauses, nothing sends.
    fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.recording.take() {
            let _ = self.backend.set_recording(state.chat_id, false);
        }
        self.recorder = None;
        self.recording_press_at = None;
        self.recording_timer = None;
        cx.notify();
    }

    /// Stop, encode and send the take as a voice note:
    /// the recording state ends before the note goes
    /// out, exactly as a composing state ends before
    /// its message, the egui finish.
    fn finish_recording(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.recording.take() else { return };
        let Some(recorder) = self.recorder.take() else { return };
        self.recording_press_at = None;
        self.recording_timer = None;
        let _ = self.backend.set_recording(state.chat_id, false);
        let waveform = recorder.waveform();
        match recorder.finish() {
            Ok((bytes, secs)) => {
                let media = OutgoingMedia {
                    kind: OutgoingMediaKind::Voice,
                    data: bytes.clone(),
                    mime: "audio/ogg; codecs=opus".to_owned(),
                    caption: String::new(),
                    file_name: None,
                    seconds: secs,
                    view_once: false,
                    waveform: Some(waveform),
                };
                match self.backend.send_media(state.chat_id, &media) {
                    Ok(id) => {
                        // The sent note plays back from
                        // the bytes just recorded, memory
                        // only.
                        if self.voice_bytes.len() > 8 {
                            self.voice_bytes.clear();
                        }
                        self.voice_bytes.insert(id, bytes);
                        self.drain_backend_events();
                        self.refresh_rows(RowsRefresh::Append);
                        conversation::scroll_to_bottom(&self.list_state);
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            Err(message) => self.toast(ToastKind::Info, message, None, cx),
        }
        cx.notify();
    }

    /// Play disc: pause or resume the standing session,
    /// restart an ended one, play held bytes, or fetch
    /// the note's bytes first.
    fn voice_play(&mut self, id: MessageId, cx: &mut Context<Self>) {
        if self.voice_is_view_once(id) {
            self.refuse_view_once_voice(id, cx);
            return;
        }
        if let Some((playing_id, player)) = &self.voice_player {
            if *playing_id == id {
                if player.is_ended() {
                    player.seek_fraction(0.0);
                }
                player.toggle_pause();
                self.voice_wanted = Some(id);
                self.start_voice_timer(cx);
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
                return;
            }
        }
        self.begin_voice(id, None, cx);
    }

    /// Waveform press or drag: a loaded note seeks in
    /// the engine at once, keeping its playing or paused
    /// state; any other note begins at the sought
    /// position, the seek parked while its bytes fetch
    /// and applied when its player is created. The egui
    /// `seek_voice`, so what the user hears after a
    /// scrub is the note at that fraction, never a
    /// playhead painted over silence.
    fn voice_seek(&mut self, id: MessageId, fraction: f32, cx: &mut Context<Self>) {
        if self.voice_is_view_once(id) {
            self.refuse_view_once_voice(id, cx);
            return;
        }
        if let Some((playing_id, player)) = &self.voice_player {
            if *playing_id == id {
                player.seek_fraction(f64::from(fraction));
                self.voice_wanted = Some(id);
                self.start_voice_timer(cx);
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
                return;
            }
        }
        self.begin_voice(id, Some(fraction), cx);
    }

    /// Whether this note is view-once in the standing
    /// snapshot. The bubble paints no player for such a
    /// note, so this guard is the shell's half of the
    /// refusal the backend port and the wire backend
    /// each state again below it.
    fn voice_is_view_once(&self, id: MessageId) -> bool {
        self.model().message(id).is_some_and(|message| message.view_once)
    }

    /// A view-once voice gesture: no fetch is dispatched,
    /// no held bytes are played, and the specific native
    /// reason stands instead of a generic unavailable.
    fn refuse_view_once_voice(&mut self, id: MessageId, cx: &mut Context<Self>) {
        self.voice_bytes.remove(&id);
        if self.voice_wanted == Some(id) {
            self.voice_wanted = None;
        }
        if self.voice_pending_seek.is_some_and(|(pending, _)| pending == id) {
            self.voice_pending_seek = None;
        }
        self.toast(
            ToastKind::Info,
            "View once voice message. For your privacy, it opens only on your phone.",
            None,
            cx,
        );
    }

    /// Begins hearing one note, optionally at a sought
    /// fraction: from held bytes when there are some,
    /// otherwise by fetching them, the seek parked until
    /// the bytes land. A fetch already running for the
    /// note only moves the parked seek, the egui rule.
    fn begin_voice(&mut self, id: MessageId, seek: Option<f32>, cx: &mut Context<Self>) {
        self.voice_wanted = Some(id);
        self.voice_pending_seek = seek.map(|fraction| (id, fraction));
        if let Some(bytes) = self.voice_bytes.get(&id).cloned() {
            self.voice_pending_seek = None;
            self.start_voice_player(id, &bytes, seek, cx);
            return;
        }
        if self.voice_fetching.contains(&id) {
            return;
        }
        match self.backend.fetch_voice(id) {
            Ok(()) => {
                self.voice_fetching.insert(id);
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            Err(error) => {
                self.voice_wanted = None;
                self.voice_pending_seek = None;
                self.toast(ToastKind::Info, error.to_string(), None, cx);
            }
        }
    }

    /// Decode and start the engine for one note.
    /// Playback actually starting is what a played
    /// receipt means, so the record dispatches here,
    /// the one point every play gesture passes once
    /// real audio is running; a failed start sends
    /// nothing and says why.
    fn start_voice_player(
        &mut self,
        id: MessageId,
        bytes: &[u8],
        seek: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        let pcm = match voice::decode_voice(bytes) {
            Ok(pcm) => std::sync::Arc::from(pcm),
            Err(message) => {
                self.voice_wanted = None;
                self.toast(ToastKind::Info, message, None, cx);
                return;
            }
        };
        let speed = self.voice_speeds.get(&id).copied().unwrap_or_default();
        match voice::VoicePlayer::start(pcm, speed, voice::VoiceSink::Device) {
            Ok(player) => {
                // The parked waveform seek lands on the
                // real engine before the session stands,
                // the egui start order.
                if let Some(fraction) = seek {
                    player.seek_fraction(f64::from(fraction));
                }
                self.voice_player = Some((id, player));
                self.voice_wanted = Some(id);
                let _ = self.backend.mark_voice_played(id);
                self.drain_backend_events();
                self.start_voice_timer(cx);
                self.refresh_rows(RowsRefresh::Remeasure);
            }
            Err(message) => {
                self.voice_wanted = None;
                self.toast(ToastKind::Info, message, None, cx);
            }
        }
        cx.notify();
    }

    /// The playhead cadence while a session plays: the
    /// waveform fill and elapsed label follow the
    /// output's own consumption.
    fn start_voice_timer(&mut self, cx: &mut Context<Self>) {
        self.voice_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    let playing =
                        shell.voice_player.as_ref().is_some_and(|(_, player)| player.is_playing());
                    if playing {
                        shell.refresh_rows(RowsRefresh::Remeasure);
                        cx.notify();
                    }
                    playing
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    /// Speed pill tap: cycle this message's rate and
    /// apply it to the standing session at once.
    fn cycle_voice_speed(&mut self, id: MessageId, cx: &mut Context<Self>) {
        let next = self.voice_speeds.get(&id).copied().unwrap_or_default().next();
        self.apply_voice_speed(id, next, cx);
    }

    /// Speed shortcuts step the wanted note's rate,
    /// clamped at both ends, the egui step.
    fn step_voice_speed(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(id) = self.voice_wanted else { return };
        let current = self.voice_speeds.get(&id).copied().unwrap_or_default();
        let next = if up { current.stepped_up() } else { current.stepped_down() };
        self.apply_voice_speed(id, next, cx);
    }

    fn apply_voice_speed(&mut self, id: MessageId, speed: VoiceSpeed, cx: &mut Context<Self>) {
        self.voice_speeds.insert(id, speed);
        if let Some((playing_id, player)) = &self.voice_player {
            if *playing_id == id {
                player.set_speed(speed);
            }
        }
        self.refresh_rows(RowsRefresh::Remeasure);
        cx.notify();
    }

    /// Start editing one own message: the composer
    /// takes its body and the edit bar stands, the
    /// egui `start_edit`. Outside the native window
    /// or unsettled, nothing arms.
    fn start_edit(&mut self, id: MessageId, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else { return };
        let now = self.model().now_minutes();
        let body = self
            .model()
            .messages_for(chat_id)
            .iter()
            .find(|message| message.id == id && voice::can_edit(message, now))
            .map(|message| message.body.clone());
        let Some(body) = body else { return };
        // One composer target at a time: arming the edit
        // clears the chat's parked reply.
        self.reply_targets.remove(&chat_id);
        self.editing = Some(id);
        self.composer.update(cx, |composer, cx| composer.set_text(&body, cx));
        self.pending_focus = PendingFocus::Composer;
        cx.notify();
    }

    fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.sync_typing(false);
        if self.editing.take().is_some() {
            self.composer.update(cx, |composer, cx| composer.set_text("", cx));
            if let Some(id) = self.open_chat {
                self.set_draft(id, "");
            }
        }
        cx.notify();
    }

    /// Edit-last shortcut: the newest own text message
    /// in the open chat, inside the edit window.
    fn edit_last_message(&mut self, cx: &mut Context<Self>) {
        let Some(chat_id) = self.open_chat else { return };
        let now = self.model().now_minutes();
        let last = self
            .model()
            .messages_for(chat_id)
            .iter()
            .rev()
            .find(|message| voice::can_edit(message, now))
            .map(|message| message.id);
        if let Some(id) = last {
            self.start_edit(id, cx);
        }
    }

    fn on_composer_event(
        &mut self,
        composer: &Entity<ComposerView>,
        event: ComposerEvent,
        cx: &mut Context<Self>,
    ) {
        // The composer entity holds its own focus, so a
        // layer raised over it, an incoming call or an
        // update dialog, never reaches the shell's key
        // handler; the entity is told it stands covered
        // each render and holds its typing and send
        // itself. This gate is the second line for a
        // press that raced that sync: a covered send
        // restores its text as the standing draft instead
        // of leaving, a covered edit states no typing and
        // parks no draft, and the attach, mic, emoji and
        // paste doors stay shut. A recording already
        // standing finishes its own gesture, and the
        // emoji panel and attach menu, the composer's own
        // popovers, never cover it.
        if composer_holds(escape_layer(self.escape_stack()), self.gate.is_some()) {
            match event {
                ComposerEvent::Send(text) => {
                    composer.update(cx, |composer, cx| composer.set_text(&text, cx));
                    cx.notify();
                    return;
                }
                ComposerEvent::Changed { user_edit: true }
                | ComposerEvent::AttachRequested
                | ComposerEvent::MicPressed
                | ComposerEvent::EmojiToggled(true)
                | ComposerEvent::PasteAttachments(_) => return,
                _ => {}
            }
        }
        match event {
            ComposerEvent::Send(text) => {
                self.sync_typing(false);
                if let Some(editing) = self.editing.take() {
                    // The composer submit takes the edit
                    // first, the egui target rule.
                    match self.backend.edit_message(editing, &text) {
                        Ok(()) => {
                            if let Some(id) = self.open_chat {
                                self.set_draft(id, "");
                            }
                            self.drain_backend_events();
                            self.refresh_rows(RowsRefresh::Remeasure);
                        }
                        Err(error) => {
                            self.editing = Some(editing);
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                } else if let Some(id) = self.open_chat {
                    // A broadcast list send goes through
                    // its own port verb: demo files it,
                    // live refuses before any echo, since
                    // the backend rejects broadcast sends
                    // on a linked device.
                    let broadcast = self.model().chat(id).is_some_and(|chat| chat.is_broadcast());
                    // The parked reply rides the send; a
                    // broadcast list has no quote target, so
                    // its reply stays parked for the chat.
                    let reply_to = if broadcast { None } else { self.reply_targets.remove(&id) };
                    let result = if broadcast {
                        self.backend.send_broadcast_message(id, &text)
                    } else {
                        self.backend.send_message(id, &text, reply_to)
                    };
                    match result {
                        Ok(_) => {
                            self.drain_backend_events();
                            self.refresh_rows(RowsRefresh::Append);
                            conversation::scroll_to_bottom(&self.list_state);
                        }
                        Err(error) if broadcast => {
                            self.toast(ToastKind::Info, Self::broadcast_error(&error), None, cx);
                        }
                        Err(error) => {
                            // The send refused: the reply
                            // target parks again so the bar
                            // never claims a quote that did
                            // not leave, and the refusal
                            // speaks.
                            if let Some(reply_to) = reply_to {
                                self.reply_targets.insert(id, reply_to);
                            }
                            self.toast(ToastKind::Info, error.to_string(), None, cx);
                        }
                    }
                }
                cx.notify();
            }
            ComposerEvent::AttachRequested => self.attach_requested(cx),
            ComposerEvent::MicPressed => self.start_recording(cx),
            ComposerEvent::MicReleased => self.mic_released(cx),
            ComposerEvent::MicLock => {
                if let Some(state) = &mut self.recording {
                    state.lock();
                }
                cx.notify();
            }
            ComposerEvent::MicCancel => self.cancel_recording(cx),
            ComposerEvent::EmojiToggled(open) => {
                if open && !self.emoji_open {
                    self.refresh_sticker_packs();
                    self.refresh_local_gifs();
                }
                self.emoji_open = open;
                cx.notify();
            }
            ComposerEvent::PasteAttachments(paths) => {
                let selection = platform::classify_attach_paths(platform::AttachPick::Drop, &paths);
                self.stage_selection(selection, cx);
            }
            ComposerEvent::Changed { user_edit } => {
                self.text_target = TextTarget::None;
                if let Some(id) = self.open_chat {
                    let text = composer.read(cx).text().to_owned();
                    if user_edit {
                        self.set_draft(id, &text);
                        if let Some(typing) = typing_for_change(user_edit, &text) {
                            self.sync_typing(typing);
                        }
                    } else if self.editing.is_none() {
                        // A programmatic refill (chat switch,
                        // draft restore, theme change) parks
                        // the standing draft and sends no
                        // typing: opening a chat with a
                        // parked draft is not composing, the
                        // egui `input_changed` rule. While an
                        // edit stands the composer holds the
                        // message body, which is not a draft
                        // and must not overwrite the parked
                        // one.
                        self.set_draft(id, &text);
                    }
                }
                cx.notify();
            }
        }
    }

    // -- keyboard -----------------------------------------------------------

    fn shortcut_gate(&self) -> ShortcutGate {
        ShortcutGate {
            modal_open: matches!(self.dialog, Some(DialogKind::Confirm { .. })),
            locked: self.app_locked(),
            shortcuts_dialog_open: matches!(self.dialog, Some(DialogKind::Shortcuts)),
            connect_gate: self.destination == Destination::Connect
                && self.platform.connect.gate_holds(),
        }
    }

    /// One registry shortcut, gated first. Escape is the
    /// registry's CloseChat; the overlay stack gets it before
    /// the conversation does, innermost first.
    fn shortcut(&mut self, action: ShortcutAction, cx: &mut Context<Self>) {
        match self.shortcut_gate().decision(action) {
            ShortcutDecision::Suppress => return,
            ShortcutDecision::CloseShortcutsDialog => {
                self.close_dialog();
                cx.notify();
                return;
            }
            ShortcutDecision::Run => {}
        }
        match action {
            ShortcutAction::NewChat => self.open_new_chat(new_chat::NewChatPage::Picker, cx),
            ShortcutAction::NewGroup => {
                self.open_new_chat(new_chat::NewChatPage::GroupParticipants, cx)
            }
            ShortcutAction::NextChat => self.step_chat(1, cx),
            ShortcutAction::PrevChat => self.step_chat(-1, cx),
            ShortcutAction::CloseChat => self.escape(cx),
            ShortcutAction::ToggleArchive => self.toggle_archive_open(cx),
            ShortcutAction::TogglePin => {
                if let Some(id) = self.open_chat {
                    let pinned = self.model().chat(id).is_some_and(|chat| chat.pinned);
                    if self.backend.set_pinned(id, !pinned).is_err() {
                        self.toast(
                            ToastKind::Info,
                            format!("You can pin up to {} chats", crate::model::MAX_PINNED_CHATS),
                            None,
                            cx,
                        );
                    } else {
                        self.drain_backend_events();
                        cx.notify();
                    }
                }
            }
            ShortcutAction::ToggleMute => self.toggle_mute_open(cx),
            ShortcutAction::MarkUnread => {
                if let Some(id) = self.open_chat {
                    let _ = self.backend.mark_unread(id);
                    self.drain_backend_events();
                    cx.notify();
                }
            }
            ShortcutAction::BlockChat => self.confirm_open_chat(ConfirmAction::BlockChat, cx),
            ShortcutAction::FocusSearch => {
                self.destination = Destination::Chats;
                self.mobile_page = MobilePage::Panel;
                self.on_chat_list_action(ChatListAction::FocusSearch, cx);
            }
            ShortcutAction::SearchChat => self.open_in_chat_search(cx),
            ShortcutAction::OpenSettings => self.go(Destination::Surface(Surface::Settings), cx),
            ShortcutAction::ProfileAbout => {
                self.open_profile_editor(None, cx);
            }
            ShortcutAction::ChatInfo => self.toggle_drawer(cx),
            ShortcutAction::AttachOptions => self.attach_requested(cx),
            ShortcutAction::EmojiPanel => {
                self.picker_state.tab = PickerTab::Emoji;
                if !self.emoji_open {
                    self.refresh_sticker_packs();
                    self.refresh_local_gifs();
                }
                self.emoji_open = !self.emoji_open;
                cx.notify();
            }
            ShortcutAction::StickerPanel => {
                self.refresh_sticker_packs();
                self.picker_state.tab = PickerTab::Stickers;
                self.emoji_open = true;
                cx.notify();
            }
            ShortcutAction::VoiceSpeedUp => self.step_voice_speed(true, cx),
            ShortcutAction::VoiceSpeedDown => self.step_voice_speed(false, cx),
            ShortcutAction::SendPtt => {
                // Consumed whether or not a recording
                // stands; an active recording finishes,
                // the egui chord.
                if self.recording.is_some() {
                    self.finish_recording(cx);
                }
            }
            ShortcutAction::EditLastMessage => self.edit_last_message(cx),
            ShortcutAction::CallCamera
            | ShortcutAction::CallMute
            | ShortcutAction::CallHand
            | ShortcutAction::CallEnd => {
                if self.calls_state.active.is_some() {
                    let call_action = match action {
                        ShortcutAction::CallCamera => {
                            CallsAction::ToggleControl(calls::ControlKind::Camera)
                        }
                        ShortcutAction::CallMute => {
                            CallsAction::ToggleControl(calls::ControlKind::Mute)
                        }
                        ShortcutAction::CallHand => {
                            CallsAction::ToggleControl(calls::ControlKind::Hand)
                        }
                        _ => CallsAction::EndCall,
                    };
                    self.on_calls_action(call_action, cx);
                } else {
                    self.toast(ToastKind::Info, "No active call", None, cx);
                }
            }
        }
    }

    /// One gallery Escape layer; closing the viewer this
    /// way leaves fullscreen with it, like the close
    /// button does. Returns whether a layer consumed it.
    fn gallery_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let viewer_was_open = self.gallery_state.viewer.is_some();
        let peeled = self.gallery_state.escape();
        if peeled && viewer_was_open && self.gallery_state.viewer.is_none() {
            self.exit_window_fullscreen(cx);
        }
        peeled
    }

    /// Peel one layer inside the standing deep module:
    /// overlay, sheet, confirmation, drilled page, in that
    /// order, before Escape leaves the destination itself.
    /// Closing the status viewer this way leaves
    /// fullscreen with it. Returns whether a layer
    /// consumed it.
    fn escape_deep(&mut self, cx: &mut Context<Self>) -> bool {
        let peeled = if self.status_state.overlay_open()
            || self.destination == Destination::Surface(Surface::Status)
        {
            let viewer_was_open = self.status_state.viewer.is_some();
            let peeled = self.status_state.escape();
            if peeled && self.status_state.viewer.is_none() {
                self.status_timer = None;
                if viewer_was_open {
                    self.exit_window_fullscreen(cx);
                }
            }
            peeled
        } else if self.destination == Destination::Surface(Surface::Channels) {
            // The sheet itself peels in `escape`, over
            // any destination it rode to; only the
            // drilled page is left for the deep layer.
            if self.channels_state.page.parent().is_some() {
                self.channels_state.apply(ChannelsAction::Back)
            } else {
                false
            }
        } else if self.destination == Destination::Surface(Surface::Communities) {
            if self.communities_state.sheet != communities::Sheet::None {
                self.communities_state.apply(CommunitiesAction::CloseSheet)
            } else if self.communities_state.page != communities::Page::Overview {
                self.communities_state.apply(CommunitiesAction::Back)
            } else {
                false
            }
        } else if self.destination == Destination::Surface(Surface::Calls) {
            if self.calls_state.sheet != calls::Sheet::None {
                self.calls_state.apply(CallsAction::CloseSheet)
            } else if self.calls_state.page.parent().is_some() {
                self.calls_state.apply(CallsAction::Back)
            } else {
                false
            }
        } else if self.destination == Destination::NewChat {
            let strings = new_chat::Strings::for_locale(self.locale);
            if self.new_chat_state.apply(&NewChatAction::Back, &strings) {
                true
            } else {
                self.go(Destination::Chats, cx);
                return true;
            }
        } else if self.search_state.confirm.is_some()
            && self.destination == Destination::Surface(Surface::Search)
        {
            self.search_state.apply(&SearchAction::CancelConfirm)
        } else if self.search_state.in_chat.open {
            self.search_state.apply(&SearchAction::CloseInChatSearch)
        } else if self.destination == Destination::Surface(Surface::Search)
            && self.search_state.page.parent().is_some()
        {
            self.search_state.apply(&SearchAction::Back)
        } else {
            false
        };
        if peeled {
            self.text_target = TextTarget::None;
            self.status_state.set_reply_focused(false);
            cx.notify();
        }
        peeled
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        // The deferred stack peels first, in paint
        // order: `escape_layer` reads the same stack
        // the render paints, so an overlay an async
        // event raised over a standing menu, attach
        // menu or emoji panel (a finished download
        // opening the update dialog, an incoming call
        // raising its stage) answers the press itself
        // instead of the covered layer under its
        // backdrop. A layer that cannot peel, a live
        // call or an about dialog whose save is in
        // flight, holds the press here: nothing behind
        // it answers either. Only with no deferred
        // layer standing do the body layers below
        // answer, in their standing order.
        if let Some(layer) = escape_layer(self.escape_stack()) {
            match layer {
                EscapeLayer::AboutDialog => {
                    // A save in flight cannot be
                    // cancelled from here, the close
                    // button's own refusal, so the press
                    // stops at the dialog instead of
                    // leaking to the search, recording,
                    // drawer or destination behind it.
                    if !self.profile_editor.saving {
                        self.cancel_profile_edit(cx);
                    }
                }
                EscapeLayer::ReactionPicker => {
                    self.reaction_picker = None;
                    self.picker_highlight = None;
                }
                EscapeLayer::MsgChoice => {
                    self.msg_choice = None;
                    self.choice_highlight = None;
                }
                EscapeLayer::Dialog => {
                    self.close_dialog();
                }
                EscapeLayer::UpdateDialog => {
                    // The egui backdrop rule: Escape
                    // closes the dialog and never
                    // cancels the work behind it, so a
                    // dialog that rode over a standing
                    // selection closes itself, not the
                    // picks.
                    self.update_dialog_open = false;
                }
                EscapeLayer::BugCenter => {
                    self.bug_open = false;
                    self.text_target = TextTarget::None;
                    self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                }
                EscapeLayer::Camera => {
                    self.camera_capture = None;
                    self.camera_timer = None;
                    self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                }
                EscapeLayer::MediaPicker => {
                    self.media_overlay = None;
                    self.text_target = TextTarget::None;
                    self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                }
                EscapeLayer::ActiveCall => {
                    // Escape does nothing to a live
                    // call, the egui rule: the End disc
                    // stays the only terminator besides
                    // the peer, and the press reaches
                    // nothing behind the stage either,
                    // the selection included.
                }
                EscapeLayer::ChannelsSheet => {
                    // The sheet paints full-window over
                    // every destination, so it peels
                    // wherever it rode to, not only back
                    // on Channels: a sheet carried into
                    // Chats closes itself and leaves the
                    // picks behind it standing.
                    self.channels_state.apply(ChannelsAction::CloseSheet);
                    self.text_target = TextTarget::None;
                }
                EscapeLayer::StatusOverlay => {
                    // The status layer unwinds inside
                    // `escape_deep`, viewer and composer
                    // included; a posting composer holds
                    // the press there.
                    self.escape_deep(cx);
                    return;
                }
                EscapeLayer::Menu => self.close_menu(),
                EscapeLayer::AccountMenu => {
                    self.account_open = false;
                }
                EscapeLayer::AttachMenu => {
                    self.attach_state.close();
                    self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                }
                EscapeLayer::ChannelsEmoji => {
                    self.channels_emoji_open = false;
                }
                EscapeLayer::EmojiPanel => {
                    self.emoji_open = false;
                    self.text_target = TextTarget::None;
                }
            }
            cx.notify();
            return;
        }
        if self.gradient_editor.is_some() {
            self.gradient_editor = None;
            if self.text_target == TextTarget::GradientStop {
                self.text_target = TextTarget::None;
            }
            cx.notify();
        } else if self.profile_editor.editing.is_some() {
            // The inline editor is a body layer: a save
            // in flight holds the press here too,
            // instead of dropping it to the branches
            // behind the profile page.
            if !self.profile_editor.saving {
                self.cancel_profile_edit(cx);
            }
        } else if self.escape_deep(cx) {
            // One deep layer peeled; see `escape_deep`.
            return;
        } else if (self.destination == Destination::Surface(Surface::Media)
            || self.gallery_state.viewer.is_some())
            && self.gallery_escape(cx)
        {
            // Menu, viewer, then selection unwind inside
            // the gallery before the destination itself.
            // A viewer that just closed drops its player
            // and pump with it.
            if self.gallery_state.viewer.is_none() {
                self.drop_conv_video();
                self.conv_video_timer = None;
            }
        } else if selection_escape_answers(self.chat_selection.is_some(), self.chat_list_overlay())
        {
            // The selection peels last: every overlay
            // above answers Escape first, including the
            // attach menu and gallery viewer, whose own
            // Escape keys land here, so an overlay over
            // a standing selection closes itself and
            // leaves the picks standing. The gate reads
            // the same full enumeration as the control
            // and walk gates, so a standing overlay
            // holds the picks instead of dropping them
            // behind it.
            self.chat_selection = None;
            self.focus_stop = Some(chat_list::FOCUS_LIST.to_owned());
        } else if self.text_target == TextTarget::ChatSearch {
            self.text_target = TextTarget::None;
            self.search_text.clear();
            self.search_query.clear();
            self.view.clear_search();
            self.prune_selection();
        } else if self.recording.is_some() {
            // Escape cancels a live recording before it
            // can close the chat over a hot microphone,
            // the egui layer order.
            self.cancel_recording(cx);
            return;
        } else if self.editing.is_some() {
            self.cancel_edit(cx);
            return;
        } else if self.open_chat.is_some_and(|chat_id| self.reply_targets.contains_key(&chat_id)) {
            self.cancel_reply(cx);
            return;
        } else if self.platform.drawer_open {
            self.platform.drawer_open = false;
        } else if self.destination == Destination::Business
            && self.business_browse_chat.is_some()
            && matches!(
                self.business_state.page,
                business::BusinessPage::Catalog | business::BusinessPage::Profile
            )
        {
            self.close_business_browse(cx);
            return;
        } else if self.destination == Destination::Business
            && self.business_state.page.parent().is_some()
        {
            self.business_state.apply(BusinessAction::Back);
        } else if self.destination == Destination::Surface(Surface::Settings)
            && self.settings_state.page.parent().is_some()
        {
            self.settings_state.apply(SettingsAction::Back);
        } else if self.leave_deep_door(cx) {
            return;
        } else if self.destination != Destination::Chats
            && self.destination != Destination::Surface(Surface::Lock)
        {
            self.go(Destination::Chats, cx);
            return;
        } else if self.platform.mode.is_single_pane()
            && self.mobile_page == MobilePage::Conversation
        {
            self.mobile_page = MobilePage::Panel;
            self.pending_focus = PendingFocus::Shell;
        } else if self.open_chat.is_some() {
            self.close_conversation(cx);
            return;
        } else {
            return;
        }
        cx.notify();
    }

    fn step_chat(&mut self, delta: i32, cx: &mut Context<Self>) {
        let visible: Vec<ChatId> =
            self.model().visible_chats().iter().map(|chat| chat.id).collect();
        if let Some(id) = stepped_chat(&visible, self.open_chat, delta) {
            self.activate_chat(id, cx);
        }
    }

    fn toggle_archive_open(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let was_archived = self.model().chat(id).is_some_and(|chat| chat.archived);
        let _ = self.backend.set_archived(id, !was_archived);
        if !was_archived {
            // Archiving the open chat closes the pane, the
            // native move.
            self.open_chat = None;
            self.platform.drawer_open = false;
            self.mobile_page = MobilePage::Panel;
        }
        self.drain_backend_events();
        if !was_archived {
            self.refresh_rows(RowsRefresh::Reset);
        }
        self.toast(
            ToastKind::Info,
            if was_archived { "Chat unarchived" } else { "Chat archived" },
            Some(Undo::Archived(id, was_archived)),
            cx,
        );
    }

    /// Raw keys the action registry does not cover: menu and
    /// dialog navigation through the primitives' `NavKey`
    /// vocabulary, and search typing while the pill holds
    /// focus. Guarded on the shell itself holding focus, so
    /// composer keystrokes bubbling through the root are never
    /// stolen.
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The gate and the setup prompt own the keyboard
        // while they stand: typed digits, Backspace and
        // Enter work in dial mode, printable characters
        // in password mode, the egui `pin_keyboard` rule.
        // They answer before the focus guard so a lock
        // taken from a focused composer still types.
        if self.gate.is_some()
            || (self.settings_state.app_lock_stage != AppLockStage::Idle
                && self.destination == Destination::Surface(Surface::Settings))
        {
            let key = event.keystroke.key.as_str();
            let typed = event.keystroke.key_char.as_deref().and_then(|text| text.chars().next());
            if self.gate.is_some() {
                match key {
                    "backspace" => self.on_lock_action(LockAction::Delete, cx),
                    "enter" => self.on_lock_action(LockAction::Submit, cx),
                    "escape" => self.on_lock_action(LockAction::Cancel, cx),
                    _ => {
                        if let Some(ch) = typed {
                            if let Some(gate) = &mut self.gate {
                                gate.push_char(ch);
                            }
                            cx.notify();
                        }
                    }
                }
            } else {
                match key {
                    "backspace" => {
                        self.on_lock_settings_action(SettingsAction::PinDelete, cx);
                    }
                    "enter" => {
                        self.on_lock_settings_action(SettingsAction::PinContinue, cx);
                    }
                    "escape" => {
                        self.on_lock_settings_action(SettingsAction::CancelAppLockSetup, cx);
                    }
                    _ => {
                        if let Some(ch) = typed {
                            self.setup_entry.push_char(ch);
                            self.settings_state.pin_len = self.setup_entry.entry_len();
                            self.settings_state.app_lock_error = None;
                            cx.notify();
                        }
                    }
                }
            }
            cx.stop_propagation();
            return;
        }
        if window.focused(cx) != Some(self.focus_handle.clone()) {
            // The composer entity holds its own focus, so
            // its Escape and Tab arrive here only after
            // its own popup handlers propagated them: a
            // covered Escape peels or holds at the
            // covering layer instead of dying at this
            // guard, an uncovered one peels the body
            // layers as the egui global rule does, and a
            // Tab under a deferred layer holds instead of
            // landing focus behind its backdrop. Every
            // other press stays the composer's.
            match event.keystroke.key.as_str() {
                "escape" => {
                    self.escape(cx);
                    cx.stop_propagation();
                }
                "tab" if escape_layer(self.escape_stack()).is_some() => {
                    cx.stop_propagation();
                }
                _ => {}
            }
            return;
        }
        let key = event.keystroke.key.as_str();
        let nav = match key {
            "up" => Some(NavKey::Up),
            "down" => Some(NavKey::Down),
            "left" => Some(NavKey::Left),
            "right" => Some(NavKey::Right),
            "home" => Some(NavKey::Home),
            "end" => Some(NavKey::End),
            "pageup" => Some(NavKey::PageUp),
            "pagedown" => Some(NavKey::PageDown),
            "enter" | "space" => Some(NavKey::Activate),
            "escape" => Some(NavKey::Escape),
            "tab" if event.keystroke.modifiers.shift => Some(NavKey::BackTab),
            "tab" => Some(NavKey::Tab),
            _ => event
                .keystroke
                .key_char
                .as_deref()
                .and_then(|text| text.chars().next())
                .filter(|ch| !ch.is_control())
                .map(NavKey::Char),
        };

        // The early layer handlers answer only while
        // their own layer stands on top of the deferred
        // stack, the paint order `escape` peels in: a
        // menu, choice, reaction picker or dialog an
        // async overlay covered (the update dialog, a
        // call stage, the about dialog) takes no arrow,
        // Enter or Escape from behind that backdrop.
        // Escape then falls through to `escape`, which
        // peels or holds at the covering layer.
        let top_layer = escape_layer(self.escape_stack());
        if top_layer == Some(EscapeLayer::Dialog) {
            if let Some(nav) = nav {
                match self.dialog_state.handle_key(nav) {
                    primitives::DialogOutcome::Cancelled => {
                        self.close_dialog();
                        cx.notify();
                    }
                    primitives::DialogOutcome::Confirmed => {
                        self.on_dialog_action(DialogAction::Confirm, cx)
                    }
                    primitives::DialogOutcome::None => {
                        if nav == NavKey::Activate {
                            // Enter runs the trapped focus: the
                            // safe action first, the clear
                            // dialog's checkbox between, confirm
                            // last.
                            let clear = matches!(
                                self.dialog,
                                Some(DialogKind::Confirm {
                                    action: ConfirmAction::ClearChat(_),
                                    ..
                                })
                            );
                            let action = match (clear, self.dialog_state.focus_index) {
                                (_, 0) => DialogAction::Cancel,
                                (true, 1) => DialogAction::ToggleCheckbox,
                                _ => DialogAction::Confirm,
                            };
                            self.on_dialog_action(action, cx);
                        } else {
                            cx.notify();
                        }
                    }
                }
                cx.stop_propagation();
            }
            return;
        }

        // The choice dialog walks its rows (cancel last)
        // on Up, Down and Tab; Enter picks the washed row.
        let msg_choice =
            if top_layer == Some(EscapeLayer::MsgChoice) { self.msg_choice } else { None };
        if let Some(choice) = msg_choice {
            if let Some(nav) = nav {
                let rows = match choice {
                    MsgChoice::DeleteForms { everyone, for_me, .. } => {
                        usize::from(everyone) + usize::from(for_me) + 1
                    }
                    MsgChoice::PinDuration { .. } => 4,
                };
                match nav {
                    NavKey::Down | NavKey::Tab | NavKey::Right => {
                        self.choice_highlight =
                            msgmenu::stepped_highlight(self.choice_highlight, 1, rows);
                        cx.notify();
                    }
                    NavKey::Up | NavKey::BackTab | NavKey::Left => {
                        self.choice_highlight =
                            msgmenu::stepped_highlight(self.choice_highlight, -1, rows);
                        cx.notify();
                    }
                    NavKey::Activate => {
                        if let Some(index) = self.choice_highlight {
                            self.on_msg_choice_pick(index, cx);
                        }
                    }
                    NavKey::Escape => {
                        self.msg_choice = None;
                        self.choice_highlight = None;
                        cx.notify();
                    }
                    _ => {}
                }
                cx.stop_propagation();
            }
            return;
        }

        // The reaction picker walks its grid (eight cells
        // a row) on the arrows and Tab; Enter picks the
        // washed glyph through the strip toggle.
        let reaction_picker = if top_layer == Some(EscapeLayer::ReactionPicker) {
            self.reaction_picker
        } else {
            None
        };
        if let Some(id) = reaction_picker {
            if let Some(nav) = nav {
                let glyphs = Self::reaction_picker_glyphs();
                let step = match nav {
                    NavKey::Right | NavKey::Tab => Some(1),
                    NavKey::Left | NavKey::BackTab => Some(-1),
                    NavKey::Down => Some(8),
                    NavKey::Up => Some(-8),
                    _ => None,
                };
                match (step, nav) {
                    (Some(delta), _) => {
                        self.picker_highlight =
                            msgmenu::stepped_highlight(self.picker_highlight, delta, glyphs.len());
                        cx.notify();
                    }
                    (None, NavKey::Activate) => {
                        if let Some(glyph) =
                            self.picker_highlight.and_then(|index| glyphs.get(index).cloned())
                        {
                            self.reaction_picker = None;
                            self.picker_highlight = None;
                            self.apply_reaction_pick(id, &glyph, cx);
                        }
                    }
                    (None, NavKey::Escape) => {
                        self.reaction_picker = None;
                        self.picker_highlight = None;
                        cx.notify();
                    }
                    _ => {}
                }
                cx.stop_propagation();
            }
            return;
        }

        let menu = if top_layer == Some(EscapeLayer::Menu) { self.menu } else { None };
        if let Some(kind) = menu {
            if let Some(nav) = nav {
                // Left and Right walk the reaction strip
                // over a message menu; Enter then picks
                // the washed strip cell (or its expand
                // disc). Up and Down return to the rows.
                // One highlight stands at a time, and the
                // paint mirrors it through the context
                // menu state.
                let strip_id = match kind {
                    MenuKind::Message(id)
                        if self
                            .open_message(id)
                            .is_some_and(|message| msgmenu::reaction_strip_allowed(&message)) =>
                    {
                        Some(id)
                    }
                    _ => None,
                };
                match (strip_id, nav) {
                    (Some(_), NavKey::Left) | (Some(_), NavKey::Right) => {
                        let delta = if nav == NavKey::Right { 1 } else { -1 };
                        self.strip_highlight = msgmenu::stepped_highlight(
                            self.strip_highlight,
                            delta,
                            QUICK_REACTIONS.len() + 1,
                        );
                        self.menu_state.highlighted = None;
                        self.context_menu_state.menu.highlighted = None;
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                    (Some(id), NavKey::Activate) if self.strip_highlight.is_some() => {
                        let index = self.strip_highlight.take().unwrap_or_default();
                        self.close_menu();
                        if let Some(emoji) = QUICK_REACTIONS.get(index) {
                            self.apply_reaction_pick(id, emoji, cx);
                        } else {
                            self.reaction_picker = Some(id);
                            self.picker_highlight = None;
                            cx.notify();
                        }
                        cx.stop_propagation();
                        return;
                    }
                    _ => {}
                }
                if matches!(nav, NavKey::Up | NavKey::Down) {
                    self.strip_highlight = None;
                }
                // The row menu's submenu keyboard: Right
                // on the Mute row opens the flyout and
                // enters it, Right on the list row opens
                // the checklist; inside the flyout, Left
                // and Escape step back to the Mute row and
                // only a bare menu closes outright, the
                // egui layer rule.
                if let MenuKind::RowChat(id) = kind {
                    if self.flyout_focused && self.mute_flyout == Some(id) {
                        let items = self.mute_flyout_items();
                        match nav {
                            NavKey::Left | NavKey::Escape => {
                                self.close_mute_flyout();
                                let rows = self
                                    .menu_snapshot
                                    .as_ref()
                                    .map_or_else(Vec::new, |(_, _, _, rows, _)| rows.clone());
                                self.menu_state.highlighted =
                                    rows.iter().position(|row| *row == RowMenuRow::Mute);
                                cx.notify();
                            }
                            NavKey::Activate => {
                                if let Some(index) = self.flyout_state.highlighted {
                                    self.on_mute_pick(index, cx);
                                }
                            }
                            _ => {
                                self.flyout_state.handle_key(&items, nav);
                                cx.notify();
                            }
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if nav == NavKey::Right {
                        let rows = self
                            .menu_snapshot
                            .as_ref()
                            .map_or_else(Vec::new, |(_, _, _, rows, _)| rows.clone());
                        let highlighted =
                            self.menu_state.highlighted.and_then(|index| rows.get(index).copied());
                        match highlighted {
                            Some(RowMenuRow::Mute) => {
                                self.open_mute_flyout(id, true, cx);
                                cx.stop_propagation();
                                return;
                            }
                            Some(RowMenuRow::List) => {
                                if let Some(index) = self.menu_state.highlighted {
                                    self.on_menu_pick(index, cx);
                                }
                                cx.stop_propagation();
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                let items = self.menu_items(kind);
                match self.menu_state.handle_key(&items, nav) {
                    primitives::MenuOutcome::Picked(index) => self.on_menu_pick(index, cx),
                    primitives::MenuOutcome::Closed => {
                        self.close_menu();
                        cx.notify();
                    }
                    primitives::MenuOutcome::Highlighted => {
                        if matches!(kind, MenuKind::RowLabels(_)) {
                            if let Some(index) = self.menu_state.highlighted {
                                self.checklist_scroll.scroll_to_item(index);
                            }
                        }
                        cx.notify();
                    }
                    primitives::MenuOutcome::None => {}
                }
                self.context_menu_state.menu.highlighted = self.menu_state.highlighted;
                cx.stop_propagation();
            }
            return;
        }

        // The header kebab and selection bar answer Enter
        // and Space on their focus stops, the keyboard
        // door to the same picks the pointer makes, so
        // Select chats runs keyboard-only end to end.
        // No overlay stands over the list while they
        // answer: Space belongs to the gallery viewer's
        // play toggle and Enter to the attach menu, and
        // a bulk pick, delete included, never fires
        // behind a picker, menu or dialog. The dialog,
        // choice, reaction and menu layers above already
        // returned, so they need no second gate here.
        // The panel itself must paint, the focus
        // registry's own rule: a standing stop on the
        // single-pane conversation page or behind a
        // full-screen drawer answers nothing, and the
        // kebab stop answers nothing in the Archived
        // destination, whose header paints the back
        // chevron instead of the kebab.
        let panel_painted = chat_list_panel_painted(
            self.platform.mode,
            self.mobile_page,
            self.platform.drawer_open,
            self.open_chat.is_some(),
        );
        if self.destination == Destination::Chats
            && top_layer.is_none()
            && chat_list_keyboard_answers(panel_painted, self.chat_list_overlay())
            && self.text_target == TextTarget::None
            && matches!(key, "enter" | "space")
            && !event.keystroke.modifiers.shift
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.alt
            && !event.keystroke.modifiers.platform
        {
            if let Some(action) = self.focus_stop.as_deref().and_then(chat_list::control_action) {
                if chat_list_control_answers(action, self.model().filter() == ChatFilter::Archived)
                {
                    self.on_chat_list_action(action, cx);
                    cx.stop_propagation();
                    return;
                }
            }
        }

        // The chat list keyboard walk: arrows, Home, End
        // and Page keys move the focused row, Enter opens
        // or toggles it, and the Menu key or Shift+F10
        // opens its row menu under the row, the egui doors.
        // Down from the search pill enters at the first row.
        // The walk answers under the same gate as the
        // header and selection-bar controls above: no
        // overlay stands over the list and the panel
        // itself paints, so a standing chat-list focus
        // stop never walks, opens, toggles or menus a
        // row behind a picker, menu or dialog, nor off
        // the single-pane conversation page.
        let modifiers = event.keystroke.modifiers;
        let bare = !modifiers.shift && !modifiers.control && !modifiers.alt && !modifiers.platform;
        if self.destination == Destination::Chats
            && top_layer.is_none()
            && chat_list_keyboard_answers(panel_painted, self.chat_list_overlay())
            && ((bare
                && self.focus_stop.as_deref() == Some("chat-list")
                && self.text_target == TextTarget::None)
                || (bare && self.text_target == TextTarget::ChatSearch && key == "down")
                || (self.focus_stop.as_deref() == Some("chat-list")
                    && self.text_target == TextTarget::None
                    && media::is_item_menu_key(
                        key,
                        modifiers.shift,
                        modifiers.control,
                        modifiers.alt,
                        modifiers.platform,
                    )))
        {
            let visible: Vec<ChatId> =
                self.model().visible_chats().iter().map(|chat| chat.id).collect();
            // Down from the search pill enters at the
            // first row, never from a stale focused row,
            // the egui walk rule.
            let from_search = self.text_target == TextTarget::ChatSearch;
            let current = if from_search {
                None
            } else {
                self.chat_list_state
                    .focused
                    .and_then(|id| visible.iter().position(|held| *held == id))
            };
            // The list viewport ends above the Portrait
            // bottom bar when it stands, not at the
            // window foot.
            let list_bottom = if self.platform.mode == LayoutMode::Portrait
                && self.mobile_page == MobilePage::Panel
                && !self.platform.drawer_open
            {
                self.platform.window.height - BOTTOM_BAR_H
            } else {
                self.platform.window.height
            };
            let page = rowmenu::page_rows(
                self.chat_list_state.rows_top().unwrap_or(0.0),
                list_bottom,
                chat_list::ROW_H,
            );
            let delta = match key {
                "down" => Some(1),
                "up" => Some(-1),
                "pagedown" => Some(2),
                "pageup" => Some(-2),
                _ => None,
            };
            if let Some(delta) = delta {
                if let Some(target) = rowmenu::focus_target(current, visible.len(), delta, page) {
                    self.chat_list_state.focused = Some(visible[target]);
                    self.chat_list_state.reveal(target);
                    self.focus_stop = Some("chat-list".to_owned());
                    if self.text_target == TextTarget::ChatSearch {
                        self.text_target = TextTarget::None;
                    }
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            if matches!(key, "home" | "end") && !visible.is_empty() {
                let target = if key == "home" { 0 } else { visible.len() - 1 };
                self.chat_list_state.focused = Some(visible[target]);
                self.chat_list_state.reveal(target);
                self.focus_stop = Some("chat-list".to_owned());
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if let Some(index) = current {
                let id = visible[index];
                if matches!(key, "enter" | "space") {
                    if self.chat_selection.is_some() {
                        // The archived channel in its
                        // state folder takes no pick,
                        // the pointer toggle door's
                        // refusal on the keyboard too.
                        if !self.model().chat(id).is_some_and(|chat| chat.is_channel()) {
                            if let Some(selection) = &mut self.chat_selection {
                                selection.toggle(id);
                            }
                            cx.notify();
                        }
                    } else {
                        self.activate_chat(id, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if media::is_item_menu_key(
                    key,
                    event.keystroke.modifiers.shift,
                    event.keystroke.modifiers.control,
                    event.keystroke.modifiers.alt,
                    event.keystroke.modifiers.platform,
                ) {
                    // Anchor under the focused row at the
                    // egui inset, from the row list's
                    // painted top: the Archived explainer
                    // wraps, so no flat chrome estimate
                    // stands in for the real top edge.
                    let rail =
                        if self.platform.mode.shows_rail() { platform::RAIL_WIDTH } else { 0.0 };
                    let top = self.chat_list_state.rows_top().unwrap_or_else(|| {
                        let mut top = 8.0 + 40.0;
                        if self.chat_selection.is_some() {
                            top += 40.0;
                        }
                        if self.model().filter() != ChatFilter::Archived {
                            top += 8.0 + 40.0 + 6.0 + 28.0;
                            if self.model().filter() == ChatFilter::All
                                && self.model().search_query().is_empty()
                                && self.model().archived_count() > 0
                            {
                                top += 4.0 + chat_list::ENTRY_ROW_H;
                            }
                        }
                        top + 4.0
                    });
                    let y = top
                        + (index as f32 + 1.0) * chat_list::ROW_H
                        + self.chat_list_state.scroll_offset_y();
                    self.open_row_menu(id, rail + 16.0 + 52.0, y, cx);
                    cx.stop_propagation();
                    return;
                }
            }
        }

        if top_layer == Some(EscapeLayer::AttachMenu) {
            if let Some(nav) = nav {
                if let Some(kind) = self.attach_state.handle_key(nav, &[]) {
                    self.on_attach_kind(kind, cx);
                } else if nav == NavKey::Escape {
                    self.escape(cx);
                } else {
                    cx.notify();
                }
                cx.stop_propagation();
            }
            return;
        }

        // The gallery viewer is a body layer: it takes
        // its keys only while no deferred overlay
        // stands over it.
        if top_layer.is_none() && self.gallery_state.viewer.is_some() {
            if let Some(nav) = nav {
                match viewer_key_action(nav) {
                    ViewerKeyAction::Step => {
                        let items = self.media_items();
                        let viewable = self.gallery_state.viewable_ids(&items);
                        if let Some(viewer) = &mut self.gallery_state.viewer {
                            viewer.handle_key(nav, &viewable);
                        }
                        // Stepping resyncs the player the
                        // click path does: the old video
                        // stops with its stage and the new
                        // one fetches or stages, even at the
                        // walk's edge where nothing moved.
                        self.sync_conv_video(cx);
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                    ViewerKeyAction::TogglePlay => {
                        // Space and Enter toggle the real
                        // player, or fetch the shown video
                        // standing on its poster, and are
                        // consumed here so they never submit
                        // a text field behind the viewer.
                        self.on_media_action(MediaAction::ViewerTogglePlay, cx);
                        cx.stop_propagation();
                        return;
                    }
                    ViewerKeyAction::Escape => {
                        self.escape(cx);
                        cx.stop_propagation();
                        return;
                    }
                    ViewerKeyAction::Pass => {}
                }
            }
        }

        // The status viewer's arrow keys step the run,
        // unless the reply field is being typed in.
        if top_layer == Some(EscapeLayer::StatusOverlay)
            && self.status_state.viewer.is_some()
            && self.text_target != TextTarget::Status(status::Field::Reply)
            && matches!(key, "left" | "right")
        {
            let data = self.status_data();
            let (mine, author_id) = self
                .status_state
                .viewer
                .as_ref()
                .map_or((false, None), |v| (v.mine, v.author_id.clone()));
            let run_len = if mine {
                status::status_run(&data.mine, None, self.snapshot_now_unix()).len()
            } else {
                status::status_run(&data.feed, author_id.as_deref(), self.snapshot_now_unix()).len()
            };
            self.on_status_action(
                StatusAction::ViewerStep { step: if key == "left" { -1 } else { 1 }, run_len },
                cx,
            );
            cx.stop_propagation();
            return;
        }

        // The new-chat highlight walks its rows on the nav
        // keys, typing or not; Enter fires the row through
        // the text branch below.
        if top_layer.is_none() && self.destination == Destination::NewChat {
            if let Some(nav) = nav {
                if matches!(
                    nav,
                    NavKey::Up
                        | NavKey::Down
                        | NavKey::Home
                        | NavKey::End
                        | NavKey::PageUp
                        | NavKey::PageDown
                ) {
                    let props = self.new_chat_props();
                    if let Some(action) = self.new_chat_state.handle_key(nav, &props) {
                        self.on_new_chat_action(action, cx);
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
            }
        }

        // A painted field answers typing only while the
        // layer that owns it stands on top of the deferred
        // stack: a body field (the chat search, a panel
        // search) answers only with no layer standing, and
        // a layer's own field (the about dialog's thought,
        // the bug center's search, a media picker's draft,
        // the status reply, the emoji picker's search)
        // only while that layer is the top one. An async
        // overlay over a standing field, an incoming call
        // over the chat search or the status reply, an
        // update dialog over either, holds Enter,
        // Backspace and typed text where they stand, so
        // nothing edits or sends behind its backdrop and
        // the chat search never prunes the selection
        // behind a call. Escape still reaches `escape`,
        // which peels or holds at the covering layer, and
        // Tab walks the registry only with no layer
        // standing, the registry's stops naming the body
        // behind every layer but the dialog, menu, choice,
        // reaction and attach handlers above, which walk
        // their own rows and already returned.
        if self.text_target != TextTarget::None {
            let answers = text_target_answers(
                self.text_target,
                top_layer,
                self.profile_editor.about_dialog.is_some(),
                self.channels_emoji_open,
            );
            match key {
                "escape" => self.escape(cx),
                "enter" if answers => {
                    self.text_target_enter(cx);
                    cx.stop_propagation();
                }
                "backspace" if answers => {
                    self.edit_text_target(|text| {
                        text.pop();
                    });
                    cx.notify();
                    cx.stop_propagation();
                }
                "tab" if answers && tab_registry_answers(top_layer) => {
                    self.walk_focus(event.keystroke.modifiers.shift, cx);
                    cx.stop_propagation();
                }
                "enter" | "backspace" | "tab" => cx.stop_propagation(),
                _ if answers => {
                    if let Some(text) = event.keystroke.key_char.as_deref() {
                        if !text.chars().any(char::is_control) {
                            let text = text.to_owned();
                            self.edit_text_target(|target| target.push_str(&text));
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
                _ => cx.stop_propagation(),
            }
            return;
        }

        // Tab walks the accessibility focus registry; the
        // stop it lands on is the shell's focus record, and
        // the composer stop hands real focus to the composer
        // entity, every other stop to the shell root. The
        // walk answers only with no deferred layer
        // standing, for the reason above: a layer whose
        // handler did not already take the press holds it
        // instead of landing focus behind its backdrop.
        if key == "tab" {
            if tab_registry_answers(top_layer) {
                self.walk_focus(event.keystroke.modifiers.shift, cx);
            }
            cx.stop_propagation();
        } else if key == "escape" {
            self.escape(cx);
            cx.stop_propagation();
        }
    }

    fn walk_focus(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let current = self.focus_stop.as_deref();
        let next = if backwards {
            self.focus_registry.previous(current)
        } else {
            self.focus_registry.next(current)
        };
        if let Some(entry) = next {
            let id = entry.id.clone();
            self.pending_focus =
                if id == "composer" { PendingFocus::Composer } else { PendingFocus::Shell };
            self.focus_stop = Some(id);
            cx.notify();
        }
    }

    /// Enter in a painted field: the standing module's
    /// submit for that field, where it has one.
    fn text_target_enter(&mut self, cx: &mut Context<Self>) {
        match self.text_target {
            TextTarget::SearchPage if self.search_state.page == search::SearchPage::Global => {
                let query = self.search_state.global_query.clone();
                self.search_state.push_recent(&query);
                cx.notify();
            }
            TextTarget::InChatSearch => self.on_search_action(SearchAction::InChatNext, cx),
            TextTarget::GroupInfo(GroupField::MemberLabel) => {
                self.on_info_action(InfoAction::SaveMemberLabel, cx)
            }
            TextTarget::GroupInfo(GroupField::MemberSearch) => cx.notify(),
            TextTarget::GroupInfo(_) => self.on_info_action(InfoAction::SaveGroupInfo, cx),
            TextTarget::Profile(settings_deep::ProfileField::About)
                if self.profile_editor.about_dialog.is_some() =>
            {
                self.confirm_about_dialog(cx)
            }
            TextTarget::Profile(field) => self.save_profile_field(field, cx),
            TextTarget::GradientStop => self.save_gradient_stop(cx),
            TextTarget::Calls(calls::Field::LinkInput) => {
                self.on_calls_action(CallsAction::PreviewLink, cx)
            }
            TextTarget::Calls(calls::Field::PickerSearch) => {
                self.on_calls_action(CallsAction::PickerEnter, cx)
            }
            TextTarget::Communities(communities::Field::JoinLink) => {
                self.on_communities_action(CommunitiesAction::SubmitJoinLink, cx)
            }
            TextTarget::Channels(channels::Field::CreateName)
            | TextTarget::Channels(channels::Field::CreateDescription) => {
                self.on_channels_action(ChannelsAction::CreateSubmit, cx)
            }
            TextTarget::Channels(channels::Field::EditName)
            | TextTarget::Channels(channels::Field::EditDescription) => {
                self.on_channels_action(ChannelsAction::EditSave, cx)
            }
            TextTarget::NewChat(new_chat::Field::Search) => {
                let props = self.new_chat_props();
                if let Some(action) = self.new_chat_state.handle_key(NavKey::Activate, &props) {
                    self.on_new_chat_action(action, cx);
                } else {
                    cx.notify();
                }
            }
            TextTarget::Status(status::Field::Reply) => {
                let data = self.status_data();
                let shown = self.status_state.viewer.as_ref().and_then(|viewer| {
                    let run = status::status_run(
                        &data.feed,
                        viewer.author_id.as_deref(),
                        self.snapshot_now_unix(),
                    );
                    run.get(viewer.index.min(run.len().saturating_sub(1)))
                        .map(|item| (item.id.clone(), item.author_id.clone(), viewer.reply.clone()))
                });
                match shown {
                    Some((id, author_id, text)) => {
                        self.on_status_action(StatusAction::SendReply { id, author_id, text }, cx)
                    }
                    None => cx.notify(),
                }
            }
            _ => cx.notify(),
        }
    }

    /// Apply one typing edit to the field the shell is
    /// editing, then mirror the chat search into the model
    /// the list filters by.
    fn edit_text_target(&mut self, edit: impl FnOnce(&mut String)) {
        match self.text_target {
            TextTarget::None => {}
            TextTarget::ChatSearch => {
                edit(&mut self.search_text);
                self.search_query = self.search_text.trim().to_owned();
                let query = self.search_query.clone();
                self.view.set_search_query(&query);
                self.prune_selection();
            }
            TextTarget::SettingsSearch => edit(&mut self.settings_search),
            TextTarget::GallerySearch => edit(&mut self.gallery_state.query),
            TextTarget::PickerSearch => edit(&mut self.picker_state.query),
            TextTarget::Business(field) => self.edit_business_field(field, edit),
            TextTarget::BugSearch => edit(&mut self.bug_query),
            TextTarget::LocationSearch => edit(&mut self.location_state.query),
            TextTarget::ContactSearch => edit(&mut self.contact_state.query),
            TextTarget::Status(field) => {
                // The module's setters are the write-back
                // boundary; edit a copy, then hand it over.
                let mut text = match field {
                    status::Field::ComposerText | status::Field::ComposerCaption => {
                        self.status_state.composer.as_ref().map(|c| c.draft.clone())
                    }
                    status::Field::Reply => {
                        self.status_state.viewer.as_ref().map(|v| v.reply.clone())
                    }
                    status::Field::PickerSearch => {
                        self.status_state.picker.as_ref().map(|p| p.query.clone())
                    }
                    status::Field::EmojiSearch => {
                        self.status_state.composer.as_ref().map(|c| c.emoji_query.clone())
                    }
                }
                .unwrap_or_default();
                edit(&mut text);
                match field {
                    status::Field::ComposerText | status::Field::ComposerCaption => {
                        self.status_state.set_draft(text)
                    }
                    status::Field::Reply => self.status_state.set_reply(text),
                    status::Field::PickerSearch => self.status_state.set_picker_query(text),
                    status::Field::EmojiSearch => self.status_state.set_emoji_query(text),
                }
            }
            TextTarget::Channels(field) => match field {
                channels::Field::FollowedSearch => edit(&mut self.channels_state.query),
                channels::Field::DirectorySearch => edit(&mut self.channels_state.directory_query),
                channels::Field::CreateName => edit(&mut self.channels_state.create.name),
                channels::Field::CreateDescription => {
                    edit(&mut self.channels_state.create.description)
                }
                channels::Field::EditName => edit(&mut self.channels_state.edit.name),
                channels::Field::EditDescription => edit(&mut self.channels_state.edit.description),
                channels::Field::AdminTarget => edit(&mut self.channels_state.admin_target),
                channels::Field::FollowersSearch => edit(&mut self.channels_state.followers_query),
                channels::Field::ReportDetails => edit(&mut self.channels_state.report.details),
                // The channel composer is the caller's own
                // surface, not a painted field to type into.
                channels::Field::Composer => {}
            },
            TextTarget::Communities(field) => match field {
                communities::Field::CreateName => edit(&mut self.communities_state.create_name),
                communities::Field::CreateDescription => {
                    edit(&mut self.communities_state.create_description)
                }
                communities::Field::JoinLink => {
                    edit(&mut self.communities_state.join_link);
                    // A preview answers its exact link only.
                    self.communities_state.join_preview = None;
                    self.communities_state.join_error = None;
                }
                communities::Field::SubgroupName => edit(&mut self.communities_state.subgroup_name),
            },
            TextTarget::Calls(field) => match field {
                calls::Field::PanelSearch => edit(&mut self.calls_state.search),
                calls::Field::PickerSearch => edit(&mut self.calls_state.picker_search),
                calls::Field::LinkInput => {
                    edit(&mut self.calls_state.link_input);
                    self.calls_state.link_preview = None;
                    self.calls_state.link_attempt.clear();
                    self.calls_state.link_error = None;
                }
                calls::Field::LinkSendSearch => edit(&mut self.calls_state.link_send_search),
                calls::Field::InviteSearch => edit(&mut self.calls_state.invite_search),
            },
            TextTarget::NewChat(field) => {
                let mut text = match field {
                    new_chat::Field::Search => self.new_chat_state.query().to_owned(),
                    new_chat::Field::FirstName => self.new_chat_state.contact.first_name.clone(),
                    new_chat::Field::LastName => self.new_chat_state.contact.last_name.clone(),
                    new_chat::Field::Phone => self.new_chat_state.contact.phone_national.clone(),
                    new_chat::Field::GroupSubject => self.new_chat_state.group.subject.clone(),
                    new_chat::Field::LabelName => self.new_chat_state.label_draft.name.clone(),
                };
                edit(&mut text);
                match field {
                    new_chat::Field::Search => self.new_chat_state.set_query(text),
                    new_chat::Field::FirstName => self.new_chat_state.set_first_name(text),
                    new_chat::Field::LastName => self.new_chat_state.set_last_name(text),
                    new_chat::Field::Phone => self.new_chat_state.set_phone_national(text),
                    new_chat::Field::GroupSubject => self.new_chat_state.set_group_subject(text),
                    new_chat::Field::LabelName => self.new_chat_state.set_label_name(text),
                }
            }
            TextTarget::SearchPage => {
                let mut text = self.search_state.page_query().to_owned();
                edit(&mut text);
                self.search_state.set_page_query(text);
            }
            TextTarget::InChatSearch => {
                let mut text = self.search_state.in_chat.query.clone();
                edit(&mut text);
                self.search_state.in_chat.set_query(text);
                self.refresh_in_chat_matches();
            }
            TextTarget::Profile(field) => match field {
                settings_deep::ProfileField::Name => edit(&mut self.profile_editor.name),
                settings_deep::ProfileField::About => {
                    edit(&mut self.profile_editor.about);
                    // The native counter caps the About as
                    // it is typed, counted in chars.
                    if self.profile_editor.about.chars().count() > settings_deep::ABOUT_MAX_CHARS {
                        self.profile_editor.about = self
                            .profile_editor
                            .about
                            .chars()
                            .take(settings_deep::ABOUT_MAX_CHARS)
                            .collect();
                    }
                }
            },
            TextTarget::GradientStop => {
                if let Some(editor) = &mut self.gradient_editor {
                    edit(&mut editor.draft);
                    if editor.draft.chars().count() > 7 {
                        editor.draft = editor.draft.chars().take(7).collect();
                    }
                    editor.error = None;
                }
            }
            TextTarget::GroupInfo(field) => match field {
                GroupField::Subject => edit(&mut self.group_subject_draft),
                GroupField::Description => edit(&mut self.group_description_draft),
                GroupField::MemberSearch => edit(&mut self.group_member_search),
                GroupField::MemberLabel => edit(&mut self.group_label_draft),
            },
            TextTarget::Media(field) => match field {
                media::FieldId::Caption => edit(&mut self.staged_caption),
                media::FieldId::ForwardSearch => edit(&mut self.forward_state.query),
                media::FieldId::LocationName => edit(&mut self.location_state.name),
                media::FieldId::PollQuestion => edit(&mut self.poll_draft.question),
                media::FieldId::PollOption(index) => {
                    if let Some(option) = self.poll_draft.options.get_mut(index) {
                        edit(option);
                    }
                }
                media::FieldId::EventName => edit(&mut self.event_draft.name),
                media::FieldId::EventDescription => edit(&mut self.event_draft.description),
                media::FieldId::EventStartDate => edit(&mut self.event_draft.start_date),
                media::FieldId::EventStartTime => edit(&mut self.event_draft.start_time),
                media::FieldId::EventEndDate => edit(&mut self.event_draft.end_date),
                media::FieldId::EventEndTime => edit(&mut self.event_draft.end_time),
                media::FieldId::EventLocation => edit(&mut self.event_draft.location),
                media::FieldId::EventLink => edit(&mut self.event_draft.link),
                // Search fields keep their own targets.
                _ => {}
            },
        }
    }

    // -- render helpers -----------------------------------------------------

    /// Whether a rail stop reads selected. Destination
    /// stops follow the standing destination, Meta AI the
    /// open bot chat, the bug center its open panel; the
    /// update entry is a plain action and never reads
    /// selected (the egui `selected: None`).
    fn nav_active(&self, target: NavTarget) -> bool {
        match target {
            NavTarget::Destination(destination) => self.destination == destination,
            NavTarget::MetaAi => meta_ai_selected(
                self.destination,
                self.open_chat,
                meta_ai_chat_id(self.model().chats()),
            ),
            NavTarget::Update => false,
            NavTarget::BugCenter => self.bug_open,
        }
    }

    /// The marker one stop paints, from the standing counts.
    fn marker(&self, target: NavTarget, bottom_bar: bool) -> NavMarker {
        nav_marker(
            target,
            bottom_bar,
            self.backend.unread_badge_count(),
            self.model().unseen_status_count() as u32,
            self.backend.channel_unread_count(),
            self.platform.bugs.unseen_count() as u32,
            matches!(
                self.platform.update.phase,
                platform::UpdatePhase::Available | platform::UpdatePhase::Ready
            ),
        )
    }

    /// Pick a rail or bottom-bar stop: destinations switch
    /// the panel, Meta AI opens its bot chat, and the lower
    /// set runs its own entry.
    fn pick_nav(&mut self, target: NavTarget, cx: &mut Context<Self>) {
        match target {
            NavTarget::Destination(destination) => self.go(destination, cx),
            NavTarget::MetaAi => {
                self.open_meta_ai_chat(cx);
            }
            NavTarget::Update => self.on_update_entry(cx),
            NavTarget::BugCenter => {
                if self.bug_open {
                    self.bug_open = false;
                    self.focus_stop = Some("nav-bug-center".to_owned());
                    self.pending_focus = PendingFocus::Shell;
                    cx.notify();
                } else {
                    self.open_bug_center(cx);
                }
            }
        }
    }

    /// Open the Meta AI bot chat from the rail flower. A
    /// bot chat in the roster opens in place, with the
    /// chat-list filter back at All so the selected row
    /// stands in the list (the egui transition); no bot in
    /// the roster is a no-op and nothing is invented.
    /// Returns whether a chat opened.
    fn open_meta_ai_chat(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = meta_ai_chat_id(self.model().chats()) else {
            return false;
        };
        self.filter = ChatFilter::All;
        self.focus_stop = Some("nav-meta-ai".to_owned());
        self.activate_chat(id, cx);
        true
    }

    /// The rail update entry's click, by the platform click
    /// rule: a standing offer or staged restart opens the
    /// update dialog, a resting phase checks in the
    /// background and answers by toast or dialog, and
    /// running work answers with a busy toast. The
    /// settings Help check is the same entry.
    fn on_update_entry(&mut self, cx: &mut Context<Self>) {
        match platform::update_click(&self.platform.update.phase) {
            platform::UpdateClick::ShowDialog => {
                self.update_dialog_open = true;
                cx.notify();
            }
            platform::UpdateClick::CheckInBackground => self.start_update_check(cx),
            platform::UpdateClick::ReportBusy => {
                self.toast(ToastKind::Info, "Update already in progress", None, cx);
            }
        }
    }

    /// Starts a manual update check on a worker, the egui
    /// `start_update_check` shape: the phase moves to
    /// Checking (the update toast speaks for it, no modal
    /// rides a check), and the answer settles through the
    /// platform machine. A newer release opens the offer
    /// dialog with its notes; up to date and failure
    /// answer through the update toast, the failure
    /// keeping its retry. The standing offer's primary
    /// downloads through `start_update_download`.
    fn start_update_check(&mut self, cx: &mut Context<Self>) {
        self.start_update_check_kind(true, cx);
    }

    /// The silent once-a-day check on launch, the egui
    /// startup rule: only when the user has not opted
    /// out and the persisted stamp is at least a day
    /// old. A standing offer raises the rail dot only,
    /// never the dialog, and a failure resets quietly
    /// without stamping, so the next launch retries.
    fn maybe_silent_update_check(&mut self, cx: &mut Context<Self>) {
        let settings = self.backend.settings();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        if platform::auto_check_due(settings.update_auto_check, settings.update_last_check, now) {
            self.start_update_check_kind(false, cx);
        }
    }

    fn start_update_check_kind(&mut self, manual: bool, cx: &mut Context<Self>) {
        if !self.platform.update.start_check() {
            if manual {
                self.toast(ToastKind::Info, "Update already in progress", None, cx);
            }
            return;
        }
        self.update_dialog_open = false;
        self.update_check_silent = !manual;
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { crate::update::check_latest_release() })
                .await;
            this.update(cx, |shell, cx| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_secs());
                match outcome {
                    Ok(release) => {
                        let offered =
                            crate::update::offered_version(&release, env!("CARGO_PKG_VERSION"));
                        shell.update_notes = offered.as_ref().map(|_| release.notes.clone());
                        shell.update_release = offered.as_ref().map(|_| release.clone());
                        shell.platform.update.check_completed(offered, now);
                        // Stamp only a completed check, and
                        // persist it through the settings
                        // port so the daily gate survives
                        // the process, the egui rule.
                        let mut settings = shell.backend.settings();
                        settings.update_last_check = now;
                        let _ = shell.backend.update_settings(settings);
                        shell.drain_backend_events();
                        shell.update_dialog_open = manual
                            && matches!(
                                shell.platform.update.phase,
                                platform::UpdatePhase::Available
                            );
                    }
                    Err(failure) => {
                        if manual {
                            shell.platform.update.fail(failure);
                        } else {
                            // Silent failure: back to idle,
                            // no toast, no stamp.
                            shell.platform.update.phase = platform::UpdatePhase::Idle;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Downloads the standing offer, the egui
    /// `start_update_download` shape: the platform asset,
    /// the checksums and their signature are selected
    /// before any byte moves (a release that cannot verify
    /// fails the offer typed, here, not mid-download), the
    /// dialog closes, and the worker downloads, verifies
    /// the signed checksums, and stages the result on the
    /// background executor while a timer folds the byte
    /// counter into the platform state for the toast's
    /// percent. Ready is entered only with the staged
    /// launch target in hand; a failure keeps its kind and
    /// its retry, and the running binary is untouched.
    fn start_update_download(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.update_release.clone() else {
            return;
        };
        let plan = match crate::update::download_plan(
            &release,
            std::env::consts::OS,
            std::env::consts::ARCH,
        ) {
            Ok(plan) => plan,
            Err(failure) => {
                self.update_dialog_open = false;
                self.platform.update.fail(failure);
                cx.notify();
                return;
            }
        };
        if !self.platform.update.start_download(plan.asset.size) {
            return;
        }
        self.update_dialog_open = false;
        self.update_check_silent = false;
        let progress = std::sync::Arc::new(crate::update::UpdateProgress::default());
        // Progress ticker: the worker records chunks on the
        // shared counter; this folds it into the state the
        // toast paints until the phase leaves Downloading.
        let ticker = progress.clone();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let keep = this
                .update(cx, |shell, cx| {
                    if shell.platform.update.phase != platform::UpdatePhase::Downloading {
                        return false;
                    }
                    shell.platform.update.record_progress(ticker.received());
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(
                    async move { crate::update::download_verify_stage_guarded(&plan, &progress) },
                )
                .await;
            this.update(cx, |shell, cx| {
                match outcome {
                    Ok(target) => {
                        shell.update_target = Some(target);
                        if shell.platform.update.download_completed() {
                            // The staged restart opens its
                            // dialog for the decision, the
                            // egui rule.
                            shell.update_dialog_open = true;
                        }
                    }
                    Err(failure) => {
                        shell.platform.update.fail(failure);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Launches the staged update and exits: the freshly
    /// swapped binary on most platforms, the verified
    /// installer on Windows (exiting first is what lets it
    /// replace this copy). When the target cannot be
    /// started, the app keeps running and says so; the
    /// staged update stays Ready for the next try, and
    /// nothing claims an install that did not happen.
    fn restart_into_update(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.update_target.clone() else {
            return;
        };
        match std::process::Command::new(&target).spawn() {
            Ok(_) => std::process::exit(0),
            Err(_) => {
                self.toast(
                    ToastKind::Info,
                    crate::update::launch_failure_message(&target),
                    None,
                    cx,
                );
            }
        }
    }

    /// The 64 pt rail: the top set in native order, the
    /// lower set (Update, Bug center) above the profile
    /// avatar at the foot. No Settings gear, matching
    /// native; the avatar is the account door.
    fn rail(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let items: Vec<_> =
            NAV_ITEMS.iter().map(|item| self.nav_button(theme, *item, cx)).collect();
        let lower: Vec<_> =
            RAIL_LOWER.iter().map(|item| self.nav_button(theme, *item, cx)).collect();
        div()
            .w(px(theme.layout.rail))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .py(px(theme.spacing.s2))
            .gap(px(theme.spacing.s1))
            .bg(colors.bg_app.gpui())
            .children(items)
            .child(div().flex_1())
            .children(lower)
            .child(
                a11y::disclosure_button(self.label("nav.account", "Account"), self.account_open)
                    .with_accessibility_id("nav-profile")
                    .apply(div().id("nav-profile"))
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.bg_panel_alt.gpui()))
                    .when(self.focus_stop.as_deref() == Some("nav-profile"), |disc| {
                        disc.border_2().border_color(colors.focus_ring.gpui())
                    })
                    .child(crate::avatar::element(
                        theme,
                        &self.view.settings.profile_name,
                        crate::avatar::AvatarKind::Own,
                        self.own_photo.as_ref().map(|(_, source)| source),
                        24.0,
                    ))
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.account_open = !shell.account_open;
                        if shell.account_open {
                            shell.focus_return = shell.focus_stop.clone();
                            shell.focus_stop = Some("account-switcher".to_owned());
                        }
                        cx.notify();
                    })),
            )
    }

    /// One rail stop: the native 40 pt seat with the
    /// selected disc behind the icon, the facade path in
    /// the secondary ink at rest and the primary ink while
    /// selected (filled construction only while selected),
    /// and the count pill or dot at the top right. The
    /// Meta AI flower always paints its gradient, selected
    /// or not, never a tinted glyph.
    fn nav_button(
        &mut self,
        theme: Theme,
        item: NavItem,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let colors = theme.colors;
        let active = self.nav_active(item.target);
        let marker = self.marker(item.target, false);
        let focused = self.focus_stop.as_deref() == Some(item.id);
        let mut node = a11y::button(item.label(self.locale)).with_accessibility_id(item.id);
        if item.target != NavTarget::Update {
            node = node.with_selected(active);
        }
        node = match marker {
            NavMarker::Count(count) => node.with_description(i18n::plural(
                "nav.badge_unread_one",
                "nav.badge_unread",
                u64::from(count),
                self.locale,
            )),
            NavMarker::Dot => node.with_description(self.label("nav.badge_new", "new content")),
            NavMarker::None => node,
        };
        let disc = rail_disc(theme);
        let hover =
            if active { disc.mix(Color::opaque(0xff_ffff), 0.12) } else { colors.bg_panel_alt };
        let ink = if active { colors.text_primary } else { colors.text_secondary };
        let glyph = if item.target == NavTarget::MetaAi {
            icons::element_meta_ai(icons::SIZE_TAB)
        } else {
            icons::element(item.icon, icons::SIZE_TAB, ink, active)
        };
        node.apply(div().id(item.id))
            .relative()
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .when(active, |button| button.bg(disc.gpui()))
            .when(focused, |button| button.border_2().border_color(colors.focus_ring.gpui()))
            .cursor_pointer()
            .hover(move |style| style.bg(hover.gpui()))
            .child(glyph)
            .when(matches!(marker, NavMarker::Count(_)), |button| {
                let NavMarker::Count(count) = marker else { return button };
                button.child(badge_disc(theme, count).absolute().top(px(-6.0)).right(px(-6.0)))
            })
            .when(marker == NavMarker::Dot, |button| {
                button.child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .right(px(0.0))
                        .size(px(10.0))
                        .rounded_full()
                        .bg(colors.accent.gpui()),
                )
            })
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.pick_nav(item.target, cx);
            }))
    }

    /// The phone bottom bar: only the true 9:16 portrait
    /// mode paints it, in the nav-bar tokens, never the
    /// rail fill. Four tabs in the phone order (Chats,
    /// Updates, Communities, Calls); Settings is not a tab.
    fn bottom_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let entries = bottom_items();
        let size = entries.len();
        let items: Vec<_> = entries
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let active = self.nav_active(item.target);
                let marker = self.marker(item.target, true);
                let focused = self.focus_stop.as_deref() == Some(item.id);
                let mut node = a11y::tab(item.label(self.locale), active, index + 1, size)
                    .with_accessibility_id(item.id);
                node = match marker {
                    NavMarker::Count(count) => node.with_description(i18n::plural(
                        "nav.badge_unread_one",
                        "nav.badge_unread",
                        u64::from(count),
                        self.locale,
                    )),
                    NavMarker::Dot => {
                        node.with_description(self.label("nav.badge_new", "new content"))
                    }
                    NavMarker::None => node,
                };
                let ink = if active { colors.nav_selected_glyph } else { colors.text_secondary };
                node.apply(div().id(item.id))
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(theme.spacing.half))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w(px(64.0))
                            .h(px(32.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(active, |pill| pill.bg(colors.chip_active.gpui()))
                            .when(focused, |pill| {
                                pill.border_2().border_color(colors.focus_ring.gpui())
                            })
                            .child(icons::element(item.icon, 24.0, ink, active))
                            .when(matches!(marker, NavMarker::Count(_)), |pill| {
                                let NavMarker::Count(count) = marker else { return pill };
                                pill.child(
                                    badge_disc(theme, count)
                                        .absolute()
                                        .top(px(-4.0))
                                        .right(px(7.0)),
                                )
                            })
                            .when(marker == NavMarker::Dot, |pill| {
                                pill.child(
                                    div()
                                        .absolute()
                                        .top(px(2.0))
                                        .right(px(14.0))
                                        .size(px(9.0))
                                        .rounded_full()
                                        .bg(colors.accent.gpui()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .when(active, |label| label.font_weight(FontWeight::SEMIBOLD))
                            .text_color(
                                if active { colors.text_primary } else { colors.text_secondary }
                                    .gpui(),
                            )
                            .child(item.label(self.locale)),
                    )
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.pick_nav(item.target, cx);
                    }))
            })
            .collect();
        div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(colors.bg_nav_bar.gpui())
            .child(div().w_full().h(px(1.0)).bg(colors.border.gpui()))
            .child(div().h(px(BOTTOM_BAR_H - 1.0)).flex().items_center().children(items))
    }

    /// The list panel: chat list or one secondary surface, at
    /// `width` in two-pane mode or flexing full-width in
    /// single-pane. The modules paint their fixed 440 pt; the
    /// wrapper clips or pads, never reflows them.
    /// The deep settings panel, or one named page of it
    /// for a door outside the panel (theme, about). Both
    /// paint from the same props and action handler; the
    /// door page is the one `go` stood the state on.
    fn settings_element(
        &mut self,
        theme: Theme,
        page: Option<SettingsPage>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let blocked_owned: Vec<(String, String)> = self
            .backend
            .blocked_contacts()
            .into_iter()
            .map(|contact| (contact.name, contact.detail))
            .collect();
        let blocked: Vec<settings_deep::PersonRow<'_>> = blocked_owned
            .iter()
            .map(|(name, detail)| settings_deep::PersonRow { name, subtitle: detail })
            .collect();
        let locked: Vec<settings_deep::PersonRow<'_>> = self
            .locked_ids()
            .iter()
            .filter_map(|id| self.model().chat(*id))
            .map(|chat| settings_deep::PersonRow { name: &chat.name, subtitle: &chat.subtitle })
            .collect();
        // The privacy list picker's contacts, checked
        // against the standing list for the kind being
        // edited; owned rows the props borrow for the
        // frame.
        let picker_kind = match page.unwrap_or(self.settings_state.page) {
            SettingsPage::PrivacyContacts(kind) => Some(kind),
            _ => None,
        };
        let picker_list = picker_kind.map_or_else(Vec::new, |kind| self.privacy_list(kind));
        let picker_rows: Vec<(String, String, bool)> = if picker_kind.is_some() {
            self.backend
                .status_contacts()
                .into_iter()
                .map(|contact| {
                    let subtitle = contact
                        .chat_id
                        .and_then(|id| self.model().chat(id))
                        .map_or_else(String::new, |chat| {
                            chat.about.clone().unwrap_or_else(|| chat.subtitle.clone())
                        });
                    let checked = picker_list.iter().any(|id| id == &contact.id);
                    (contact.name, subtitle, checked)
                })
                .collect()
        } else {
            Vec::new()
        };
        let privacy_contacts: Vec<settings_deep::PrivacyContact<'_>> = picker_rows
            .iter()
            .map(|(name, subtitle, checked)| settings_deep::PrivacyContact {
                name,
                subtitle,
                checked: *checked,
            })
            .collect();
        let settings = &self.model().settings;
        let mut props = settings_deep::SettingsDeepProps::new(theme, &self.settings_state);
        props.locale = self.locale;
        props.profile_name = &settings.profile_name;
        props.about = &settings.about;
        props.about_emoji = &settings.about_emoji;
        props.own_photo = settings.own_photo.as_deref();
        props.username = settings.username.as_deref();
        props.profile_editor = Some(&self.profile_editor);
        props.gradient_editor = self.gradient_editor.as_ref();
        props.wallpaper_photo_standing = settings.wallpaper_photo.is_some()
            && self.settings_state.wallpaper == settings_deep::WallpaperChoice::Photo;
        props.wallpaper_photo = settings.wallpaper_photo.as_deref();
        props.about_visibility = self.about_visibility_label();
        let about_duration = settings_deep::about_duration_line(
            self.profile_editor
                .about_dialog
                .as_ref()
                .map_or(settings.about_expiry_secs, |dialog| dialog.expiry_secs),
            self.model().now_minutes(),
            self.locale,
        );
        props.about_duration = &about_duration;
        let phone = self.backend.self_contact().map(|(_, phone)| phone);
        props.phone = phone.as_deref();
        props.blocked = &blocked;
        props.locked_chats = &locked;
        props.privacy_contacts = &privacy_contacts;
        props.version = Some(env!("CARGO_PKG_VERSION"));
        props.storage = self.storage_report.as_ref().map(|report| settings_deep::StorageUsage {
            chats_bytes: report.chats_bytes,
            downloads_bytes: report.downloads_bytes,
            video_cache_bytes: report.video_cache_bytes,
            other_bytes: report.other_bytes,
        });
        let manage_owned: Vec<(String, String)> = self
            .storage_report
            .as_ref()
            .map(|report| {
                report
                    .per_chat
                    .iter()
                    .map(|row| {
                        let name = self
                            .backend
                            .chat_name_for_user_part(&row.user_part)
                            .unwrap_or_else(|| row.user_part.clone());
                        let subtitle = format!(
                            "{} in {} {}",
                            settings_deep::format_bytes(row.bytes),
                            row.files,
                            if row.files == 1 { "file" } else { "files" }
                        );
                        (name, subtitle)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let manage_rows: Vec<settings_deep::ManageRow<'_>> = manage_owned
            .iter()
            .map(|(name, subtitle)| settings_deep::ManageRow { name, subtitle })
            .collect();
        props.manage_rows = &manage_rows;
        props.search_query = &self.settings_search;
        let pin_masked = self.setup_entry.masked_entry();
        props.pin_masked = &pin_masked;
        props.update_available = matches!(
            self.platform.update.phase,
            platform::UpdatePhase::Available | platform::UpdatePhase::Ready
        );
        match page {
            Some(page) => settings_deep::render_page(page, &props, cx, Self::on_settings_action)
                .into_any_element(),
            None => settings_deep::render(&props, cx, Self::on_settings_action).into_any_element(),
        }
    }

    fn panel(&mut self, theme: Theme, width: Option<f32>, cx: &mut Context<Self>) -> Div {
        // The chat list paints at the theme's fixed 440
        // measure; on a surface narrower than that (the
        // portrait phone, a yielded two-pane window) the
        // measure follows the panel the shell actually
        // paints, or the header discs clip at the right
        // edge. Wider surfaces keep 440 exactly.
        let paint_width = panel_paint_width(width, self.platform.mode, self.platform.window.width);
        let mut list_theme = theme;
        list_theme.layout.chat_list = list_theme.layout.chat_list.min(paint_width);
        let content: gpui::AnyElement = match self.destination {
            Destination::Chats => chat_list::render_localized(
                list_theme,
                self.model(),
                &self.chat_list_state,
                self.locale,
                self.chat_selection.as_ref(),
                (self.text_target == TextTarget::None)
                    .then_some(self.focus_stop.as_deref())
                    .flatten(),
                cx,
                Self::on_chat_list_action,
            )
            .into_any_element(),
            Destination::Business => {
                // Browsing paints the chat's profile and
                // catalog with own=false and none of the
                // own tools' lists; the tools stand on the
                // own business as before.
                let browse = self.business_browse_chat;
                let profile = match browse {
                    Some(chat_id) => self.chat_business_profile_load(chat_id),
                    None => self.business_profile_load(),
                };
                let catalog = self.business_catalog_data();
                let orders =
                    if browse.is_some() { Vec::new() } else { self.business_order_props() };
                let order_load = if browse.is_some() { None } else { self.business_order_load() };
                let quick_replies =
                    if browse.is_some() { Vec::new() } else { self.business_quick_reply_props() };
                let labels = if browse.is_some() { Vec::new() } else { self.label_props() };
                let business_name = match browse {
                    Some(chat_id) => {
                        self.model().chat(chat_id).map(|chat| chat.name.clone()).unwrap_or_default()
                    }
                    None => self.business_name(),
                };
                let props = business::BusinessProps {
                    theme,
                    state: &self.business_state,
                    own: browse.is_none(),
                    business_name: &business_name,
                    profile: &profile,
                    catalog: &catalog,
                    orders: &orders,
                    order_load: order_load.as_ref(),
                    quick_replies: &quick_replies,
                    labels: &labels,
                    payments: &self.business_payments,
                    payment_methods: &[],
                    payment_history: &[],
                    now: Some(self.business_now()),
                    width: business::WIDTH,
                };
                business::render(&props, cx, Self::on_business_action).into_any_element()
            }
            Destination::Surface(Surface::Settings) => self.settings_element(theme, None, cx),
            Destination::Surface(Surface::Media) => {
                let items = self.media_items();
                let playback = self.conv_video_playback();
                let mut props = media::GalleryProps::new(theme, &self.gallery_state, &items);
                props.width = width.unwrap_or(440.0);
                props.playback = playback.as_ref();
                props.locale = self.locale;
                media::render_gallery(&props, cx, Self::on_media_action)
            }
            Destination::Surface(Surface::Status) => self.status_element(theme, cx),
            Destination::Surface(Surface::Channels) => self.channels_element(theme, width, cx),
            Destination::Surface(Surface::Communities) => self.communities_element(theme, cx),
            Destination::Surface(Surface::Calls) => self.calls_element(theme, width, cx),
            Destination::Surface(Surface::Search) => self.search_element(theme, cx),
            Destination::NewChat => self.new_chat_element(theme, cx),
            // The remaining surfaces paint where their deep
            // route stands: theme and about are deep
            // settings pages, location is the media picker
            // over the shell's location state, and lock
            // alone stays the generic unlock slicing (the
            // app lock setup page is a different page and
            // never stands in for it).
            Destination::Surface(surface) => match surface.deep_route() {
                DeepRoute::Settings(page) => self.settings_element(theme, Some(page), cx),
                DeepRoute::LocationPicker => {
                    let props = media::LocationProps {
                        theme,
                        state: &self.location_state,
                        places: &self.place_results,
                        map: None,
                        width: width.unwrap_or(440.0),
                    };
                    media::render_location(&props, cx, Self::on_media_action)
                }
                DeepRoute::AppLock => {
                    unreachable!("the lock gate takes the whole window in render")
                }
                DeepRoute::GenericOnly => {
                    crate::surfaces::render(surface, self.scheme.is_dark()).into_any_element()
                }
                DeepRoute::ShellDeep => {
                    unreachable!("shell-deep surfaces route through their own panel arms")
                }
            },
            // The connect screen replaces the whole window in
            // `render`; the panel never paints it.
            Destination::Connect => div().into_any_element(),
        };
        let strings = self.connect_strings();
        let banner = if self.banner_dismissed {
            None
        } else {
            connect::connection_banner(
                theme,
                &self.connection,
                &strings,
                cx,
                Self::on_connect_action,
            )
        };
        let mut wrapper = div()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_panel.gpui())
            .when(self.destination == Destination::Surface(Surface::Calls), |panel| {
                panel.key_context(CONTEXT_CALL)
            });
        if let Some(banner) = banner {
            wrapper = wrapper.child(banner);
        }
        let wrapper =
            wrapper.child(div().flex_1().min_w(px(0.0)).w_full().overflow_hidden().child(content));
        match width {
            Some(width) => wrapper.w(px(width)).flex_none(),
            None => wrapper.flex_1().min_w(px(0.0)),
        }
    }

    /// The live recording bar above the composer:
    /// pulsing red dot, running timer, level waveform,
    /// pause and cancel, and the send disc once locked,
    /// the egui bar anatomy. A held take states the
    /// native slide hints instead of pause and send.
    fn recording_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let state = self.recording?;
        let colors = theme.colors;
        let secs = self.recorder.as_ref().map_or(0, voice::Recorder::elapsed_secs);
        let levels = self.recorder.as_ref().map_or(Vec::new(), |r| r.levels(24));
        let bars: Vec<_> = levels
            .iter()
            .map(|level| {
                let height = (22.0 * level.clamp(0.04, 1.0)).max(2.0);
                div().w(px(3.0)).h(px(height)).rounded_full().bg(colors.text_secondary.gpui())
            })
            .collect();
        let dot_alpha = if state.paused { 0.35 } else { 1.0 };
        let mut bar = div()
            .flex_none()
            .mx(px(theme.spacing.s4))
            .mb(px(theme.spacing.s2))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.sheet))
            .bg(colors.bg_panel_alt.gpui())
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(
                div().size(px(11.0)).flex_none().rounded_full().bg(Color::with_alpha(
                    colors.danger.hex,
                    (dot_alpha * 255.0) as u8,
                )
                .gpui()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(voice::recording_timer_label(secs)),
            )
            .child(div().flex_1().flex().items_center().gap(px(2.0)).children(bars));
        if state.locked {
            bar = bar
                .child(
                    a11y::button(if state.paused { "Resume recording" } else { "Pause recording" })
                        .apply(
                            div()
                                .id("recording-pause")
                                .size(px(36.0))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icons::element_resting(
                                    if state.paused { Icon::Play } else { Icon::Pause },
                                    icons::SIZE_MENU,
                                    colors.text_primary,
                                )),
                        )
                        .on_click(cx.listener(|shell, _event, _window, cx| {
                            shell.toggle_recording_pause(cx);
                        })),
                )
                .child(
                    a11y::button("Cancel recording")
                        .apply(
                            div()
                                .id("recording-cancel")
                                .size(px(36.0))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icons::element_resting(
                                    Icon::Delete,
                                    icons::SIZE_MENU,
                                    colors.text_primary,
                                )),
                        )
                        .on_click(cx.listener(|shell, _event, _window, cx| {
                            shell.cancel_recording(cx);
                        })),
                )
                .child(
                    a11y::button("Send voice message")
                        .apply(
                            div()
                                .id("recording-send")
                                .size(px(theme.layout.composer))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(colors.accent.gpui())
                                .child(icons::element(
                                    Icon::Send,
                                    icons::SIZE_CONTROL,
                                    colors.on_accent,
                                    true,
                                )),
                        )
                        .on_click(cx.listener(|shell, _event, _window, cx| {
                            shell.finish_recording(cx);
                        })),
                );
        } else {
            bar = bar
                .child(icons::element_resting(Icon::Lock, icons::SIZE_ROW, colors.text_secondary))
                .child(
                    div()
                        .flex_none()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child("Slide to cancel"),
                );
        }
        Some(bar)
    }

    /// The edit bar above the composer: accent edge,
    /// "Editing message", and the cancel cross, the
    /// egui accessory bar treatment.
    /// The reply bar above the composer: sender name and
    /// the quoted excerpt as the message stands now
    /// (edited shows edited, deleted and sealed show
    /// their safe words through `preview`), with the
    /// cancel X. A target that left the chat paints no
    /// bar.
    fn reply_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let chat_id = self.open_chat?;
        let target = *self.reply_targets.get(&chat_id)?;
        let message = self.open_message(target)?;
        let colors = theme.colors;
        let sender = match &message.sender {
            Sender::Me => i18n::t("common.you", self.locale).to_owned(),
            Sender::Other(name) => name.clone(),
        };
        let excerpt: String = message.preview().chars().take(64).collect();
        Some(
            div()
                .flex_none()
                .mx(px(theme.spacing.s4))
                .mb(px(theme.spacing.s2))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .rounded(px(theme.radius.sheet))
                .bg(colors.bg_panel_alt.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .w(px(3.0))
                        .h(px(30.0))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.accent.gpui()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_color(colors.accent.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(sender),
                        )
                        .child(
                            div()
                                .text_color(colors.text_secondary.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .child(excerpt),
                        ),
                )
                .child(
                    a11y::button(self.label("common.cancel", "Cancel"))
                        .apply(
                            div()
                                .id("reply-cancel")
                                .size(px(28.0))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icons::element_resting(
                                    Icon::X,
                                    icons::SIZE_ROW,
                                    colors.text_secondary,
                                )),
                        )
                        .on_click(cx.listener(|shell, _event, _window, cx| {
                            shell.cancel_reply(cx);
                        })),
                ),
        )
    }

    /// The pinned banner under the conversation header:
    /// pin glyph, the newest pinned message's safe
    /// preview, and a count when more stand pinned. A
    /// tap reveals that message in the list.
    fn pinned_banner(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<Div>> {
        let chat_id = self.open_chat?;
        let pinned: Vec<_> = self
            .model()
            .messages_for(chat_id)
            .into_iter()
            .filter(|message| message.pinned && !message.deleted)
            .collect();
        let latest = pinned.last()?;
        let (latest_id, preview, count) = (latest.id, latest.preview(), pinned.len());
        let colors = theme.colors;
        let label = if count > 1 {
            format!("{} \u{b7} {count}", i18n::t("conversation.pinned", self.locale))
        } else {
            i18n::t("conversation.pinned", self.locale).to_owned()
        };
        Some(
            div()
                .id("pinned-banner")
                .role(gpui::Role::Button)
                .aria_label(format!("{label}: {preview}"))
                .flex_none()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .bg(colors.bg_panel.gpui())
                .border_b_1()
                .border_color(colors.hairline.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .child(icons::element_resting(Icon::Pin, icons::SIZE_ROW, colors.accent))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_color(colors.accent.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label),
                        )
                        .child(
                            div()
                                .text_color(colors.text_secondary.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .child(preview),
                        ),
                )
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    if let Some(row) = shell.rows.iter().position(|row| {
                        matches!(row, ConversationRow::Message(message) if message.message.id == latest_id)
                    }) {
                        shell.list_state.scroll_to_reveal_item(row);
                    }
                    cx.notify();
                })),
        )
    }

    fn edit_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<Div> {
        self.editing?;
        let colors = theme.colors;
        Some(
            div()
                .flex_none()
                .mx(px(theme.spacing.s4))
                .mb(px(theme.spacing.s2))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .rounded(px(theme.radius.sheet))
                .bg(colors.bg_panel_alt.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .w(px(3.0))
                        .h(px(18.0))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.accent.gpui()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(self.label("conversation.editing_message", "Editing message")),
                )
                .child(
                    a11y::button("Cancel")
                        .apply(
                            div()
                                .id("edit-cancel")
                                .size(px(28.0))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icons::element_resting(
                                    Icon::X,
                                    icons::SIZE_ROW,
                                    colors.text_secondary,
                                )),
                        )
                        .on_click(cx.listener(|shell, _event, _window, cx| {
                            shell.cancel_edit(cx);
                        })),
                ),
        )
    }

    fn conversation_column(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let pinned_banner = self.pinned_banner(theme, cx);
        let chat = self.open_chat.and_then(|id| self.model().chat(id));
        // The standing wallpaper choice tints the chat
        // ground the pane paints; a picked photo rides
        // into the pane and covers that ground.
        let mut theme = theme;
        theme.colors.bg_chat = self.settings_state.wallpaper.ground(theme);
        let mut pane = Conversation::new(theme, chat, self.rows.clone(), self.list_state.clone())
            .with_pane_width(self.conversation_pane_width());
        if self.settings_state.wallpaper == settings_deep::WallpaperChoice::Photo {
            pane.wallpaper_photo = self
                .model()
                .settings
                .wallpaper_photo
                .as_deref()
                .and_then(crate::avatar::media_source);
        }
        pane.show_scroll_pill = conversation::should_show_scroll_pill(&self.list_state);
        // The visible GIF tile loops in place: hand
        // the pane the presented frame keyed to its
        // tile. Arming the pump stands on the poll
        // cadence and the tile timer itself, never in
        // render, where the window is mid-update and
        // atlas eviction cannot reach it.
        pane.gif_frame = match (&self.gif_tile, self.gif_tile_id) {
            (Some(stage), Some(id)) => stage.frame().map(|frame| (id, frame)),
            _ => None,
        };
        let wallpaper = self.settings_state.wallpaper;
        let mut column =
            div().flex_1().h_full().flex().flex_col().bg(wallpaper.ground(theme).gpui());
        if self.search_state.in_chat.open && self.search_state.in_chat.chat_id == self.open_chat {
            column = column.child(search::render_in_chat_bar(
                theme,
                self.locale,
                &self.search_state.in_chat,
                cx,
                Self::on_search_action,
            ));
        }
        let column = match pinned_banner {
            Some(banner) => column.child(banner),
            None => column,
        };
        let column = column.child(pane.render(cx, Self::on_conversation_action));
        if chat.is_some() {
            let mut column =
                column.on_drop(cx.listener(|shell, paths: &gpui::ExternalPaths, _window, cx| {
                    let selection = platform::dropped_files(paths);
                    shell.stage_selection(selection, cx);
                }));
            if !self.staged.is_empty() {
                let items: Vec<media::StagedItem> =
                    self.staged.iter().map(|entry| entry.item.clone()).collect();
                let props = media::StagedProps {
                    theme,
                    items: &items,
                    caption: &self.staged_caption,
                    sending: false,
                    caption_focused: self.media_focused == Some(media::FieldId::Caption),
                };
                column = column.child(
                    div()
                        .flex_none()
                        .px(px(theme.spacing.s4))
                        .py(px(theme.spacing.s2))
                        .bg(theme.colors.bg_panel.gpui())
                        .child(media::render_staged(&props, cx, Self::on_media_action)),
                );
            }
            if let Some(bar) = self.recording_bar(theme, cx) {
                column = column.child(bar);
            }
            if let Some(bar) = self.edit_bar(theme, cx) {
                column = column.child(bar);
            }
            if let Some(bar) = self.reply_bar(theme, cx) {
                column = column.child(bar);
            }
            column.child(
                div()
                    .flex_none()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .bg(theme.colors.bg_panel.gpui())
                    .child(self.composer.clone()),
            )
        } else {
            column
        }
    }

    /// The width the conversation column actually paints at,
    /// so the stream margin follows the pane instead of a
    /// desktop constant: the zone beside the panel minus a
    /// push drawer in two-pane mode, the page minus rail and
    /// back rail in single-pane, the full page in portrait.
    fn conversation_pane_width(&self) -> f32 {
        let window = self.platform.window.width;
        match self.platform.mode {
            LayoutMode::TwoPane => {
                let zone = conversation_zone_width(window, self.platform.mode);
                let placement = platform::drawer_layout(
                    zone,
                    self.platform.mode,
                    self.platform.drawer_open && self.open_chat.is_some(),
                );
                match placement {
                    DrawerPlacement::Push { width } => (zone - width).max(0.0),
                    _ => zone,
                }
            }
            LayoutMode::SinglePane => (window - platform::RAIL_WIDTH - 48.0).max(0.0),
            LayoutMode::Portrait => window.max(0.0),
        }
    }

    /// The info drawer element, built from the open chat's
    /// real loaded data; unloaded rows stay empty states
    /// inside the dock, never invented here.
    fn drawer(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let chat = self.open_chat.and_then(|id| self.model().chat(id))?;
        let messages = self.model().messages_for(chat.id);
        let counts = MediaCounts::from_messages(messages.iter().copied());
        let tab = match self.drawer_subpage {
            InfoSubpage::Media(tab) => tab,
            _ => MediaTab::Media,
        };
        let slice = info_dock::gallery_messages(&messages, tab);
        let gallery_owned: Vec<(String, String)> = slice
            .iter()
            .map(|message| (message.preview(), crate::model::format_clock(message.sent_at)))
            .collect();
        let gallery: Vec<GalleryItem<'_>> =
            gallery_owned.iter().map(|(title, subtitle)| GalleryItem { title, subtitle }).collect();
        // Tile photos index-aligned with the gallery items.
        let gallery_photos = info_dock::gallery_photos(&slice);
        let starred_owned: Vec<(String, String, String)> = messages
            .iter()
            .filter(|message| message.starred)
            .rev()
            .map(|message| {
                let sender = match &message.sender {
                    Sender::Me => i18n::t("profile.you", self.locale).to_owned(),
                    Sender::Other(name) => name.clone(),
                };
                (sender, crate::model::format_clock(message.sent_at), message.preview())
            })
            .collect();
        let starred: Vec<StarredEntry<'_>> = starred_owned
            .iter()
            .map(|(sender, meta, snippet)| StarredEntry { sender, meta, snippet })
            .collect();
        // Group members paint from the port record,
        // never the subtitle: admin badges, labels and
        // the self row are the backend's facts. The
        // search filters name, member label and the
        // self row's localized "You", and the painted list caps
        // at the egui 200 until See all lifts it; each
        // row keeps its full-list index for its actions.
        let group_info = if chat.is_group() { self.backend.group_info(chat.id) } else { None };
        let query = self.group_member_search.trim().to_lowercase();
        let filtered: Vec<(usize, String, String, bool, bool)> = group_info
            .as_ref()
            .map(|info| {
                info.members
                    .iter()
                    .enumerate()
                    .filter(|(_, member)| {
                        query.is_empty()
                            || member.label.to_lowercase().contains(&query)
                            || member
                                .member_label
                                .as_deref()
                                .is_some_and(|label| label.to_lowercase().contains(&query))
                            || (member.is_self
                                && (i18n::t("profile.you", self.locale)
                                    .to_lowercase()
                                    .contains(&query)
                                    || "you".contains(&query)))
                    })
                    .map(|(index, member)| {
                        let name = if member.is_self {
                            i18n::t("profile.you", self.locale).to_owned()
                        } else if member.label.is_empty() {
                            i18n::t("call.unknown", self.locale).to_owned()
                        } else {
                            member.label.clone()
                        };
                        (
                            index,
                            name,
                            member.member_label.clone().unwrap_or_default(),
                            member.admin,
                            member.is_self,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let shown =
            if self.group_members_expanded { filtered.len() } else { filtered.len().min(200) };
        let see_all_more = (filtered.len() > shown).then(|| filtered.len() - shown);
        let member_owned: Vec<(usize, String, String, bool, bool)> =
            filtered.into_iter().take(shown).collect();
        let members: Vec<Member<'_>> = member_owned
            .iter()
            .map(|(index, name, subtitle, admin, is_self)| Member {
                index: *index,
                name,
                subtitle,
                admin: *admin,
                is_self: *is_self,
            })
            .collect();
        let request_owned: Vec<String> = group_info
            .as_ref()
            .and_then(|info| info.join_requests.as_ref())
            .map(|requests| requests.iter().map(|request| request.label.clone()).collect())
            .unwrap_or_default();
        let requests: Vec<JoinRequest<'_>> =
            request_owned.iter().map(|name| JoinRequest { name }).collect();
        let reported_owned: Vec<(Option<(String, String)>, String)> = group_info
            .as_ref()
            .and_then(|info| info.reported.as_ref())
            .map(|rows| {
                rows.iter().map(|row| (row.snippet.clone(), row.reporters.join(", "))).collect()
            })
            .unwrap_or_default();
        let reported: Vec<ReportedEntry<'_>> = reported_owned
            .iter()
            .map(|(snippet, reporters)| ReportedEntry {
                snippet: snippet.as_ref().map(|(sender, text)| (sender.as_str(), text.as_str())),
                reporters,
            })
            .collect();
        let candidate_owned: Vec<String> = if chat.is_group() {
            self.group_add_candidates(chat.id)
                .iter()
                .filter_map(|id| self.model().chat(*id).map(|chat| chat.name.clone()))
                .collect()
        } else {
            Vec::new()
        };
        let candidates: Vec<Member<'_>> = candidate_owned
            .iter()
            .enumerate()
            .map(|(index, name)| Member { index, name, subtitle: "", admin: false, is_self: false })
            .collect();
        let business_profile =
            (chat.kind == ChatKind::Direct).then(|| self.chat_business_profile_load(chat.id));
        let mut props = InfoDockProps::new(theme, chat);
        props.locale = self.locale;
        props.business =
            business_profile.as_ref().map(|profile| crate::info_dock::BusinessSection {
                profile,
                now: Some(self.business_now()),
                hours_expanded: self.business_dock_hours_expanded,
            });
        props.subpage = self.drawer_subpage;
        props.counts = counts;
        props.gallery_items = &gallery;
        props.gallery_photos = &gallery_photos;
        props.starred = &starred;
        props.members = &members;
        props.description = group_info.as_ref().and_then(|info| info.description.as_deref());
        if let Some(info) = &group_info {
            props.group = Some(GroupDock {
                own_admin: info.own_admin,
                members_loaded: info.members_loaded,
                member_count: info.members.len(),
                invite_link: info.invite_link.as_deref(),
                permissions: info_dock::GroupPermissions {
                    approval: info.permissions.approval,
                    announce: info.permissions.announce,
                    locked: info.permissions.locked,
                    member_add_admins_only: info.permissions.member_add_admins_only,
                    member_link_admins_only: info.permissions.member_link_admins_only,
                    no_frequently_forwarded: info.permissions.no_frequently_forwarded,
                    allow_admin_reports: info.permissions.allow_admin_reports,
                    limit_sharing: info.permissions.limit_sharing,
                },
                subject: &self.group_subject_draft,
                description_draft: &self.group_description_draft,
                focused_field: match self.text_target {
                    TextTarget::GroupInfo(field) => Some(field),
                    _ => None,
                },
                add_candidates: &candidates,
                has_photo: chat.photo.is_some(),
                member_search_open: self.group_member_search_open,
                member_search: &self.group_member_search,
                see_all_more,
                share_history: self.group_share_history,
                history_retry: info.history_retry,
                member_label_draft: &self.group_label_draft,
                own_label: info.own_label.as_deref(),
                member_label_open: self.group_label_open,
                member_label_pending: self.group_label_pending,
                join_requests: info.join_requests.as_ref().map(|_| requests.as_slice()),
                reported: info.reported.as_ref().map(|_| reported.as_slice()),
                reported_error: info.reported_error.as_deref(),
            });
        }
        props.disappearing = Disappearing::from_secs(chat.disappearing_secs);
        props.locked = chat.locked;
        props.blocked = chat.blocked;
        Some(info_dock::render(&props, cx, Self::on_info_action))
    }

    /// Conversation plus drawer in the zone beside the panel:
    /// push column at desktop widths (the conversation wraps
    /// narrower), overlay only under the conversation minimum.
    fn conversation_zone(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        // Status stands as panel plus Share placeholder in
        // two-pane mode; the conversation and its drawer
        // wait behind the destination.
        if self.destination == Destination::Surface(Surface::Status) {
            return div()
                .relative()
                .flex_1()
                .h_full()
                .flex()
                .child(self.status_placeholder_element(theme, cx));
        }
        let zone_width = conversation_zone_width(self.platform.window.width, self.platform.mode);
        let placement = platform::drawer_layout(
            zone_width,
            self.platform.mode,
            self.platform.drawer_open && self.open_chat.is_some(),
        );
        let zone =
            div().relative().flex_1().h_full().flex().child(self.conversation_column(theme, cx));
        match placement {
            DrawerPlacement::Closed => zone,
            DrawerPlacement::Push { width } => match self.drawer(theme, cx) {
                Some(dock) => zone
                    .child(div().w(px(width)).h_full().flex_none().overflow_hidden().child(dock)),
                None => zone,
            },
            DrawerPlacement::Overlay { width } | DrawerPlacement::FullScreen { width } => {
                match self.drawer(theme, cx) {
                    Some(dock) => zone.child(
                        div()
                            .absolute()
                            .top(px(0.0))
                            .right(px(0.0))
                            .w(px(width))
                            .h_full()
                            .overflow_hidden()
                            .child(dock),
                    ),
                    None => zone,
                }
            }
        }
    }

    /// The single-pane page: drawer, conversation (with a back
    /// rail the conversation module does not paint), or panel.
    fn single_pane_page(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        if self.platform.drawer_open && self.open_chat.is_some() {
            if let Some(dock) = self.drawer(theme, cx) {
                return div()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .bg(theme.colors.bg_panel.gpui())
                    .child(dock);
            }
        }
        if self.mobile_page == MobilePage::Conversation && self.open_chat.is_some() {
            let colors = theme.colors;
            return div()
                .flex_1()
                .h_full()
                .flex()
                .child(
                    div()
                        .w(px(48.0))
                        .h_full()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .pt(px(theme.spacing.s3))
                        .bg(colors.bg_panel.gpui())
                        .child(
                            div()
                                .id("shell-back")
                                .role(gpui::Role::Button)
                                .aria_label("Back to chats")
                                .size(px(40.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(colors.text_secondary.gpui())
                                .text_size(px(theme.type_scale.heading))
                                .cursor_pointer()
                                .hover(move |style| style.bg(colors.bg_search.gpui()))
                                .child("\u{2039}")
                                .on_click(cx.listener(|shell, _event, _window, cx| {
                                    shell.mobile_page = MobilePage::Panel;
                                    shell.pending_focus = PendingFocus::Shell;
                                    cx.notify();
                                })),
                        ),
                )
                .child(self.conversation_column(theme, cx));
        }
        div().flex_1().min_w(px(0.0)).h_full().flex().child(self.panel(theme, None, cx))
    }

    // -- overlays -----------------------------------------------------------

    /// The message menu's quick-reaction strip: the six
    /// native quick emoji plus the expand disc opening
    /// the full picker, my standing reaction washed.
    /// Picking a glyph settles through the same toggle
    /// the picker uses and closes the menu.
    fn reaction_strip(&mut self, id: MessageId, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let mine = self.open_message(id).and_then(|message| message.my_reaction);
        let highlighted = self.strip_highlight;
        let react_label = i18n::t("menu.react", self.locale).to_owned();
        let cells: Vec<_> = QUICK_REACTIONS
            .iter()
            .enumerate()
            .map(|(index, emoji)| {
                let emoji = (*emoji).to_owned();
                let standing = mine.as_deref() == Some(emoji.as_str());
                div()
                    .id(("shell-reaction-strip", index))
                    .role(gpui::Role::Button)
                    .aria_label(format!("{react_label} {emoji}"))
                    .w(px(32.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme.radius.micro))
                    .text_size(px(20.0))
                    .cursor_pointer()
                    .when(standing || highlighted == Some(index), |cell| {
                        cell.bg(colors.context_menu_hover().gpui())
                    })
                    .child(emoji.clone())
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.close_menu();
                        shell.apply_reaction_pick(id, &emoji, cx);
                    }))
            })
            .collect();
        div().flex().items_center().justify_center().gap(px(2.0)).pb(px(8.0)).children(cells).child(
            div()
                .id("shell-reaction-expand")
                .role(gpui::Role::Button)
                .aria_label(i18n::t("menu.react_more", self.locale))
                .w(px(26.0))
                .h(px(26.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(colors.context_menu_hover().gpui())
                .when(highlighted == Some(QUICK_REACTIONS.len()), |cell| {
                    cell.border_1().border_color(colors.accent.gpui())
                })
                .cursor_pointer()
                .child(icons::element_resting(Icon::Plus, 16.0, colors.text_primary))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.close_menu();
                    shell.reaction_picker = Some(id);
                    shell.picker_highlight = None;
                    cx.notify();
                })),
        )
    }

    fn menu_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let kind = self.menu?;
        let items = self.menu_items(kind);
        // One highlight, painted where the keyboard put
        // it: the context menu paint reads its own state,
        // so it mirrors the keyboard state every frame.
        self.context_menu_state.menu.highlighted = self.menu_state.highlighted;
        let surface = match kind {
            MenuKind::Message(id) => {
                // A tombstone menu carries no reaction strip.
                let strip = self
                    .open_message(id)
                    .filter(msgmenu::reaction_strip_allowed)
                    .map(|_| self.reaction_strip(id, theme, cx));
                primitives::context_menu_with_header(
                    theme,
                    &self.context_menu_state,
                    &items,
                    240.0,
                    "shell-context-menu",
                    cx,
                    Self::on_menu_pick,
                    strip,
                )
                .into_any_element()
            }
            MenuKind::RowChat(_) => primitives::context_menu_with_hover(
                theme,
                &self.context_menu_state,
                &items,
                self.menu_width,
                "shell-row-menu",
                cx,
                Self::on_menu_pick,
                Self::on_menu_hover,
            )
            .into_any_element(),
            MenuKind::RowLabels(_) => {
                // An empty label set paints the pictogram
                // empty state alone at the egui height.
                let header = items.is_empty().then(|| {
                    div()
                        .h(px(182.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(theme.spacing.s2))
                        .child(icons::element_resting(
                            crate::icons::Icon::Label,
                            40.0,
                            theme.colors.text_faint,
                        ))
                        .child(
                            div()
                                .text_size(px(theme.type_scale.body2))
                                .text_color(theme.colors.text_secondary.gpui())
                                .child(i18n::t("labels.empty", self.locale)),
                        )
                });
                primitives::context_menu_capped(
                    theme,
                    &self.context_menu_state,
                    &items,
                    self.menu_width,
                    rowmenu::checklist_height(items.len(), self.platform.window.height),
                    &self.checklist_scroll,
                    "shell-label-menu",
                    cx,
                    Self::on_menu_pick,
                    Self::on_menu_row_hover,
                    header,
                )
                .into_any_element()
            }
            MenuKind::ListKebab | MenuKind::ConversationMore => primitives::menu_with_hover(
                theme,
                &self.menu_state,
                &items,
                self.menu_width,
                "shell-menu",
                cx,
                Self::on_menu_pick,
                Self::on_menu_row_hover,
            )
            .into_any_element(),
        };
        // The mute flyout stands beside the row menu, the
        // native submenu anatomy: both surfaces paint,
        // hover and keyboard move between them.
        let flyout = self.mute_flyout.map(|_| {
            let viewport = (self.platform.window.width, self.platform.window.height);
            let flyout_height = 3.0 * primitives::CONTEXT_ROW_H + primitives::CONTEXT_PAD_Y * 2.0;
            let origin = rowmenu::mute_flyout_origin(
                self.menu_origin,
                self.menu_width,
                flyout_height,
                viewport,
            );
            let state = ContextMenuState { menu: self.flyout_state, origin };
            let items = self.mute_flyout_items();
            swallow_menu_presses(div().absolute().left(px(origin.0)).top(px(origin.1)), &mut *cx)
                .child(primitives::context_menu_with_hover(
                    theme,
                    &state,
                    &items,
                    rowmenu::MUTE_FLYOUT_W,
                    "shell-mute-flyout",
                    cx,
                    Self::on_mute_pick,
                    Self::on_flyout_hover,
                ))
        });
        // The catcher owns the dismissal press, every
        // button: it never activates what stands under
        // the menu. The surface swallows every button,
        // so a press inside never reaches the catcher.
        let mut root =
            div().id("shell-menu-dismiss").absolute().top(px(0.0)).left(px(0.0)).size_full();
        for button in MENU_PRESS_BUTTONS {
            root = root.on_mouse_down(
                button,
                cx.listener(|shell, _event, _window, cx| {
                    cx.stop_propagation();
                    shell.close_menu();
                    cx.notify();
                }),
            );
        }
        let root = root
            .child(
                swallow_menu_presses(
                    div().absolute().left(px(self.menu_origin.0)).top(px(self.menu_origin.1)),
                    cx,
                )
                .child(surface),
            )
            .when_some(flyout, |root, flyout| root.child(flyout));
        Some(deferred(root).with_priority(2).into_any_element())
    }

    /// Settle one choice-dialog pick. The dialog bound
    /// itself to a chat and message at open; a pick after
    /// the chat switched, the message left, or the
    /// eligibility moved dispatches nothing, the egui
    /// revalidation rule.
    fn on_msg_choice_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(choice) = self.msg_choice.take() else { return };
        self.choice_highlight = None;
        match choice {
            MsgChoice::DeleteForms { chat_id, message_id, everyone, for_me } => {
                let mut forms: Vec<bool> = Vec::new();
                if everyone {
                    forms.push(true);
                }
                if for_me {
                    forms.push(false);
                }
                let Some(for_everyone) = forms.get(index).copied() else {
                    cx.notify();
                    return;
                };
                if self.open_chat != Some(chat_id) {
                    cx.notify();
                    return;
                }
                let Some(message) = self.open_message(message_id) else {
                    cx.notify();
                    return;
                };
                if for_everyone
                    && (message.deleted
                        || !msgmenu::delete_forms(&message, self.message_menu_context(message_id))
                            .0)
                {
                    cx.notify();
                    return;
                }
                let result = if for_everyone {
                    self.backend.delete_message_for_everyone(message_id)
                } else {
                    self.backend.delete_message(message_id)
                };
                match result {
                    Ok(()) => {
                        self.drain_backend_events();
                        if for_everyone {
                            self.refresh_rows(RowsRefresh::Remeasure);
                        } else {
                            self.refresh_rows(RowsRefresh::Reset);
                            self.toast(
                                ToastKind::Info,
                                i18n::t("menu.deleted_toast", self.locale),
                                None,
                                cx,
                            );
                        }
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
            MsgChoice::PinDuration { chat_id, message_id } => {
                let durations = [PinDuration::Hours24, PinDuration::Days7, PinDuration::Days30];
                let Some(duration) = durations.get(index).copied() else {
                    cx.notify();
                    return;
                };
                if self.open_chat != Some(chat_id)
                    || self
                        .open_message(message_id)
                        .is_none_or(|message| message.pinned || message.deleted)
                {
                    cx.notify();
                    return;
                }
                match self.backend.set_message_pinned(message_id, true, duration) {
                    Ok(()) => {
                        self.drain_backend_events();
                        self.refresh_rows(RowsRefresh::Remeasure);
                        cx.notify();
                    }
                    Err(error) => self.toast(ToastKind::Info, error.to_string(), None, cx),
                }
            }
        }
    }

    /// The delete-forms / pin-duration choice dialog:
    /// title over stacked plain rows and Cancel, the
    /// egui sheet anatomy on the dialog scrim.
    fn msg_choice_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let choice = self.msg_choice?;
        let colors = theme.colors;
        let (title, rows): (&str, Vec<(&str, bool, bool)>) = match choice {
            MsgChoice::DeleteForms { everyone, for_me, .. } => {
                let mut rows = Vec::new();
                if everyone {
                    rows.push((i18n::t("menu.delete_for_everyone", self.locale), true, false));
                }
                if for_me {
                    rows.push((i18n::t("menu.delete_for_me", self.locale), false, false));
                }
                (i18n::t("menu.delete_title", self.locale), rows)
            }
            MsgChoice::PinDuration { .. } => (
                i18n::t("menu.pin_message", self.locale),
                vec![
                    (i18n::t("menu.pin_24h", self.locale), false, true),
                    (i18n::t("menu.pin_7d", self.locale), false, true),
                    (i18n::t("menu.pin_30d", self.locale), false, true),
                ],
            ),
        };
        let cancel_index = rows.len();
        let highlighted = self.choice_highlight;
        let mut row_elements: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(index, (label, danger, pin_icon))| {
                div()
                    .id(("shell-msg-choice", index))
                    .role(gpui::Role::Button)
                    .aria_label(label.to_owned())
                    .h(px(primitives::CONTEXT_ROW_H))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .px(px(theme.spacing.s4))
                    .rounded(px(theme.radius.micro))
                    .text_size(px(theme.type_scale.body2))
                    .text_color(
                        if danger { colors.context_menu_danger } else { colors.text_primary }
                            .gpui(),
                    )
                    .cursor_pointer()
                    .when(highlighted == Some(index), |row| {
                        row.bg(colors.context_menu_hover().gpui())
                    })
                    .when(pin_icon, |row| {
                        row.child(icons::element_resting(Icon::Pin, 20.0, colors.text_secondary))
                    })
                    .child(label.to_owned())
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.on_msg_choice_pick(index, cx);
                    }))
            })
            .collect();
        row_elements.push(
            div()
                .id(("shell-msg-choice", cancel_index))
                .role(gpui::Role::Button)
                .aria_label(self.label("common.cancel", "Cancel").to_owned())
                .h(px(primitives::CONTEXT_ROW_H))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .px(px(theme.spacing.s4))
                .rounded(px(theme.radius.micro))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_primary.gpui())
                .cursor_pointer()
                .when(highlighted == Some(cancel_index), |row| {
                    row.bg(colors.context_menu_hover().gpui())
                })
                .child(icons::element_resting(Icon::X, 20.0, colors.text_secondary))
                .child(self.label("common.cancel", "Cancel").to_owned())
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.on_msg_choice_pick(cancel_index, cx);
                })),
        );
        let card = div()
            .id("shell-msg-choice-card")
            .role(gpui::Role::Dialog)
            .aria_label(title.to_owned())
            .w(px(300.0))
            .py(px(primitives::CONTEXT_PAD_Y))
            .flex()
            .flex_col()
            .bg(colors.popup.gpui())
            .border_1()
            .border_color(colors.hairline.gpui())
            .rounded(px(theme.radius.dialog))
            .shadow_lg()
            .child(
                div()
                    .px(px(theme.spacing.s4))
                    .pb(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.dialog_title))
                    .text_color(colors.text_primary.gpui())
                    .child(title.to_owned()),
            )
            .children(row_elements)
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _event, _window, cx| {
                    shell.msg_choice = None;
                    shell.choice_highlight = None;
                    cx.notify();
                }),
            );
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colors.modal_backdrop.gpui())
                    .child(card),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// The picker grid's glyphs in paint order, shared
    /// by the overlay and its keyboard walk.
    fn reaction_picker_glyphs() -> Vec<String> {
        let mut glyphs: Vec<String> =
            QUICK_REACTIONS.iter().map(|emoji| (*emoji).to_owned()).collect();
        for entry in emoji_entries() {
            if !glyphs.contains(&entry.glyph) {
                glyphs.push(entry.glyph);
            }
        }
        glyphs
    }

    /// The full reaction picker: the quick six first,
    /// then the shell's standing emoji set, one grid on
    /// the popup surface. A pick settles through the
    /// strip's toggle and closes.
    fn reaction_picker_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let id = self.reaction_picker?;
        // A tombstone picker never paints, however it was
        // opened before the revoke landed.
        if self.open_message(id).is_none_or(|message| !msgmenu::reaction_strip_allowed(&message)) {
            return None;
        }
        let colors = theme.colors;
        let mine = self.open_message(id).and_then(|message| message.my_reaction);
        let highlighted = self.picker_highlight;
        let react_label = i18n::t("menu.react", self.locale).to_owned();
        let glyphs = Self::reaction_picker_glyphs();
        let cells: Vec<_> = glyphs
            .into_iter()
            .enumerate()
            .map(|(index, glyph)| {
                let standing = mine.as_deref() == Some(glyph.as_str());
                div()
                    .id(("shell-reaction-picker", index))
                    .role(gpui::Role::Button)
                    .aria_label(format!("{react_label} {glyph}"))
                    .w(px(40.0))
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme.radius.micro))
                    .text_size(px(22.0))
                    .cursor_pointer()
                    .when(standing || highlighted == Some(index), |cell| {
                        cell.bg(colors.context_menu_hover().gpui())
                    })
                    .child(glyph.clone())
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.reaction_picker = None;
                        shell.picker_highlight = None;
                        shell.apply_reaction_pick(id, &glyph, cx);
                    }))
            })
            .collect();
        let card = primitives::surface(theme)
            .id("shell-reaction-picker-card")
            .role(gpui::Role::Dialog)
            .aria_label(i18n::t("menu.react_more", self.locale))
            .w(px(352.0))
            .p(px(theme.spacing.s3))
            .flex()
            .flex_wrap()
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _event, _window, cx| {
                    shell.reaction_picker = None;
                    shell.picker_highlight = None;
                    cx.notify();
                }),
            )
            .children(cells);
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(card),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn dialog_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let kind = self.dialog.clone()?;
        let element = match kind {
            DialogKind::Confirm { title, body, confirm_label, danger, action } => {
                let checkbox = matches!(action, ConfirmAction::ClearChat(_))
                    .then(|| (i18n::t("chat.keep_starred", self.locale), self.clear_keep_starred));
                div().absolute().top(px(0.0)).left(px(0.0)).size_full().child(
                    primitives::dialog_with_checkbox(
                        theme,
                        &title,
                        &body,
                        checkbox,
                        self.label("common.cancel", "Cancel"),
                        &confirm_label,
                        danger,
                        self.dialog_state.focus_index,
                        cx,
                        Self::on_dialog_action,
                    ),
                )
            }
            DialogKind::Shortcuts => self.shortcuts_dialog(theme, cx),
        };
        Some(deferred(element).with_priority(3).into_any_element())
    }

    fn shortcuts_dialog(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let rows: Vec<_> = platform::SHORTCUTS
            .iter()
            .map(|shortcut| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(theme.spacing.s1_5))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_primary.gpui())
                            .child(shortcut_label(shortcut.action)),
                    )
                    .child(
                        div()
                            .px(px(theme.spacing.s2))
                            .py(px(theme.spacing.half))
                            .rounded(px(theme.radius.micro))
                            .bg(colors.bg_search.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(shortcut.chord),
                    )
            })
            .collect();
        // The backdrop answers a press with the close,
        // the egui dialog rule; the card swallows its
        // own presses so reading the table never
        // dismisses it.
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.modal_backdrop.gpui())
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|shell, _event, _window, cx| {
                    shell.close_dialog();
                    cx.notify();
                }),
            )
            .child(
                primitives::surface(theme)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|_shell, _event, _window, cx| cx.stop_propagation()),
                    )
                    .w(px(560.0))
                    .max_h(px(560.0))
                    .p(px(theme.layout.dialog_padding))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s3))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(theme.type_scale.dialog_title))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Keyboard shortcuts"),
                            )
                            .child(
                                div()
                                    .id("shortcuts-close")
                                    .role(gpui::Role::Button)
                                    .aria_label("Close")
                                    .size(px(32.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(colors.text_secondary.gpui())
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(colors.bg_search.gpui()))
                                    .child("\u{2715}")
                                    .on_click(cx.listener(|shell, _event, _window, cx| {
                                        shell.close_dialog();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("shortcuts-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(rows),
                    ),
            )
    }

    fn emoji_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if self.channels_emoji_open {
            // The create channel name field's picker,
            // over the channels panel.
            let emojis = emoji_entries();
            let props = media::PickerProps::new(theme, &self.picker_state, &emojis, &[], &[]);
            return Some(
                deferred(
                    div()
                        .absolute()
                        .right(px(theme.spacing.s4))
                        .bottom(px(88.0))
                        .child(media::render_picker(&props, cx, Self::on_media_action)),
                )
                .with_priority(1)
                .into_any_element(),
            );
        }
        if !self.emoji_open || self.open_chat.is_none() {
            return None;
        }
        let emojis = emoji_entries();
        // The GIF tab lists only GIFs already on this
        // device, scanned from `plugin-state/gifs` when
        // the picker opens; no remote catalogue exists.
        let props = media::PickerProps::new(
            theme,
            &self.picker_state,
            &emojis,
            &self.sticker_packs,
            &self.gif_items,
        );
        Some(
            deferred(
                div()
                    .absolute()
                    .right(px(theme.spacing.s4))
                    .bottom(px(88.0))
                    .child(media::render_picker(&props, cx, Self::on_media_action)),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn attach_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.attach_state.open {
            return None;
        }
        let props = media::AttachProps { theme, state: &self.attach_state, disabled: &[] };
        Some(
            deferred(
                div()
                    .absolute()
                    .left(px(theme.spacing.s4))
                    .bottom(px(88.0))
                    .child(media::render_attach(&props, cx, Self::on_media_action)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Location, contact, poll, event and forward
    /// pickers over the conversation, in the dialog
    /// layer. Contacts resolve from the port's contact
    /// cards (direct chats with a phone number, the
    /// number under the name); places are the standing
    /// search results.
    fn media_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let overlay = self.media_overlay?;
        let width = 440.0_f32.min((self.platform.window.width - 32.0).max(280.0));
        let body: gpui::AnyElement = match overlay {
            MediaOverlay::Location => {
                let props = media::LocationProps {
                    theme,
                    state: &self.location_state,
                    places: &self.place_results,
                    map: None,
                    width,
                };
                media::render_location(&props, cx, Self::on_media_action)
            }
            MediaOverlay::Contacts => {
                let contacts: Vec<media::ContactEntry> = self
                    .backend
                    .contacts()
                    .iter()
                    .map(|contact| media::ContactEntry {
                        id: u64::from(contact.chat_id.0),
                        name: contact.name.clone(),
                        subtitle: contact.phone.clone(),
                        avatar: self.model().chat(contact.chat_id).and_then(chat_photo_source),
                    })
                    .collect();
                let props = media::ContactProps {
                    theme,
                    state: &self.contact_state,
                    contacts: &contacts,
                    width,
                };
                media::render_contacts(&props, cx, Self::on_media_action)
            }
            MediaOverlay::Poll => {
                let props = media::PollProps {
                    theme,
                    draft: &self.poll_draft,
                    focused: self.media_focused,
                    width,
                };
                media::render_poll(&props, cx, Self::on_media_action).into_any_element()
            }
            MediaOverlay::Event => {
                let props = media::EventProps {
                    theme,
                    draft: &self.event_draft,
                    focused: self.media_focused,
                    width,
                    editing: self.event_edit.is_some(),
                    locale: self.locale,
                    can_submit: self.event_draft_for_submit().can_create(),
                };
                media::render_event(&props, cx, Self::on_media_action).into_any_element()
            }
            MediaOverlay::Forward => {
                // Every chat but the open one, the egui
                // forward picker's targets.
                let targets: Vec<media::ForwardTarget> = self
                    .model()
                    .chats()
                    .iter()
                    .filter(|chat| Some(chat.id) != self.open_chat)
                    .map(|chat| media::ForwardTarget {
                        chat_id: chat.id,
                        name: chat.name.clone(),
                        avatar: chat_photo_source(chat),
                    })
                    .collect();
                let props = media::ForwardProps {
                    theme,
                    state: &self.forward_state,
                    targets: &targets,
                    width,
                };
                media::render_forward(&props, cx, Self::on_media_action)
            }
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .child(body),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// The camera capture dialog over the conversation,
    /// in the dialog layer: the live preview from the
    /// capture session, Take photo to stage the frame.
    fn camera_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let capture = self.camera_capture.as_ref()?;
        let width = 440.0_f32.min((self.platform.window.width - 32.0).max(280.0));
        let props = media::CameraProps {
            theme,
            preview: capture.preview.as_ref(),
            ready: capture.ready,
            error: capture.error.as_deref(),
            width,
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .child(media::render_camera(&props, cx, Self::on_media_action)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn account_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.account_open {
            return None;
        }
        let strings = self.connect_strings();
        let settings = &self.model().settings;
        let current = connect::AccountSlotView {
            id: match self.mode {
                ShellMode::Demo => "demo".to_owned(),
                ShellMode::Live => "live".to_owned(),
            },
            label: settings.profile_name.clone(),
            subtitle: connect::phase_label(&self.platform.connect.phase, &strings),
            initial: settings.profile_name.chars().next().unwrap_or('Y').to_string(),
            unread: self.backend.unread_badge_count(),
        };
        let view = connect::AccountSwitcherView {
            current: &current,
            others: &[],
            can_log_out: self.backend.can_log_out(),
            demo_active: self.mode == ShellMode::Demo,
            app_lock_enabled: self.settings_state.app_lock_enabled,
            window_width: self.platform.window.width,
            window_height: self.platform.window.height,
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .left(px(theme.layout.rail + theme.spacing.s2))
                    .bottom(px(theme.spacing.s3))
                    .child(connect::account_switcher(
                        theme,
                        &view,
                        &strings,
                        cx,
                        Self::on_connect_action,
                    )),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn bug_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.bug_open {
            return None;
        }
        let strings = self.connect_strings();
        let query = self.bug_query.trim().to_lowercase();
        let visible: Vec<usize> = self
            .platform
            .bugs
            .visible_indices(self.bug_filter)
            .into_iter()
            .filter(|index| {
                query.is_empty()
                    || self
                        .platform
                        .bugs
                        .entries()
                        .get(*index)
                        .is_some_and(|entry| entry.message.to_lowercase().contains(&query))
            })
            .collect();
        let view = connect::BugCenterView {
            log: &self.platform.bugs,
            filter: self.bug_filter,
            query: &self.bug_query,
            visible: &visible,
            expanded: self.bug_expanded,
            width: 560.0_f32.min((self.platform.window.width - 32.0).max(280.0)),
            height: 520.0_f32.min((self.platform.window.height - 32.0).max(280.0)),
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .child(connect::bug_center(
                        theme,
                        &view,
                        &strings,
                        cx,
                        Self::on_connect_action,
                    )),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// Update dialog and toast, painted only while the
    /// platform update machine stands in a phase that owns
    /// them: checking, up to date and failure speak by
    /// toast, a standing offer opens its dialog when the
    /// check or the rail entry asked for it.
    fn update_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let strings = self.connect_strings();
        let view = connect::UpdateView {
            state: &self.platform.update,
            current_version: env!("CARGO_PKG_VERSION"),
            notes: self.update_notes.as_deref(),
            staged_installer: crate::update::target_is_installer(self.update_target.as_deref()),
            system_package: self.update_system_package,
            dialog_open: self.update_dialog_open,
        };
        if let Some(dialog) =
            connect::update_dialog(theme, &view, &strings, cx, Self::on_connect_action)
        {
            return Some(
                deferred(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.colors.modal_backdrop.gpui())
                        .child(dialog),
                )
                .with_priority(3)
                .into_any_element(),
            );
        }
        if self.update_check_silent
            && matches!(
                self.platform.update.phase,
                platform::UpdatePhase::Checking | platform::UpdatePhase::UpToDate
            )
        {
            return None;
        }
        connect::update_toast(theme, &view, &strings, cx, Self::on_connect_action).map(|toast| {
            deferred(div().absolute().left(px(0.0)).bottom(px(0.0)).w_full().child(toast))
                .with_priority(4)
                .into_any_element()
        })
    }

    /// The connect screen as the whole window. The QR
    /// slot paints the backend's standing payload, fed
    /// into the connect state machine by
    /// [`Shell::sync_qr_payload`] on the drain cadence and
    /// encoded by the connect surface itself behind its
    /// `can_show_qr` gate; demo issues no payload, so its
    /// slot names itself instead of inventing a code. Back
    /// returns to the chats only once linked.
    fn connect_body(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let strings = self.connect_strings();
        let view = connect::ConnectView {
            state: &self.platform.connect,
            qr: None,
            phone: &self.phone_form,
            ceremony: &self.ceremony,
            start_error: None,
            demo: self.mode == ShellMode::Demo,
            can_go_back: !self.platform.connect.gate_holds(),
            window_width: self.platform.window.width,
        };
        connect::connect_screen(theme, &view, &strings, cx, Self::on_connect_action)
    }

    /// Rebuild the focus registry from what stands open:
    /// rail destinations, the panel, conversation and
    /// composer, then whichever overlay traps traversal.
    fn rebuild_focus_registry(&mut self) {
        let mut registry = FocusRegistry::new();
        for entry in focus_entries(
            self.destination,
            self.platform.mode,
            self.mobile_page,
            self.open_chat.is_some(),
            self.locale,
            self.dialog.is_some(),
            self.menu.is_some(),
            self.bug_open
                || self.media_overlay.is_some()
                || self.status_state.overlay_open()
                || self.channels_state.sheet != channels::Sheet::None
                || self.calls_state.active.is_some(),
            self.attach_state.open,
            self.account_open,
            self.platform.drawer_open,
            Some(ChatListControls {
                archived: self.model().filter() == ChatFilter::Archived,
                selection_count: self.chat_selection.as_ref().map(ChatSelection::count),
                all_archived: self.chat_selection.as_ref().is_some_and(|selection| {
                    rowmenu::selection_all_archived(selection, self.model().chats())
                }),
                delete_armed: self.chat_selection.as_ref().is_some_and(ChatSelection::delete_armed),
            }),
        ) {
            let _ = registry.register(entry);
        }
        self.focus_registry = registry;
    }

    fn toast_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let toast = self.toasts.current()?.clone();
        Some(
            deferred(
                div().absolute().left(px(0.0)).bottom(px(0.0)).w_full().child(primitives::toast(
                    theme,
                    &toast,
                    cx,
                    Self::on_toast_action,
                )),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Opt-in frame cadence probe (frame_probe.rs); a cached
        // no-op unless its env var armed it for this launch.
        crate::frame_probe::tick(window);
        // Retired video frames leave the atlas here,
        // window in hand: closing a stage inside a
        // window update cannot name that window to
        // drop_image, so the eviction waits for this
        // render, before the new tree paints.
        for frame in std::mem::take(&mut self.status_video_retired) {
            cx.drop_image(frame, Some(window));
        }
        for frame in std::mem::take(&mut self.conv_video_retired) {
            cx.drop_image(frame, Some(window));
        }
        for frame in std::mem::take(&mut self.gif_tile_retired) {
            cx.drop_image(frame, Some(window));
        }
        for frame in std::mem::take(&mut self.call_video_retired) {
            cx.drop_image(frame, Some(window));
        }
        // The app-wide asset-cache bound drains here too,
        // window in hand and before the new tree builds:
        // entries past the egui caps that no frame painted
        // recently leave the asset cache and the atlas
        // (asset_cache.rs).
        crate::asset_cache::drain_evictions(window, cx);
        // Window bounds are the layout truth: mirror them into
        // the platform state, then paint the mode they imply.
        let viewport = window.viewport_size();
        self.platform.on_resize(f32::from(viewport.width), f32::from(viewport.height));
        // Keep the tray backend and the shared close state
        // current with the standing settings, unread count
        // and language. Picks drain on the poll cadence,
        // never inside a render pass.
        self.tray_step(cx, false);
        if self.toasts.tick(self.now_ms()) {
            self.toast_undo = None;
        }
        // Behind the app gate nothing drains and no
        // queued notice or open lands, the egui halt.
        if !self.app_locked() {
            self.drain_backend_events();
        }
        // A viewer the drain just closed (the last own
        // status deleted) latched its fullscreen exit;
        // this pass holds the window, so apply it here
        // rather than waiting for the poll tick. Then the
        // glyph record takes the platform truth, so a
        // refused or deferred toggle never paints a mode
        // the window is not in.
        if self.fullscreen_exit.take() && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.window_fullscreen = window.is_fullscreen();
        if let Some(viewer) = &mut self.gallery_state.viewer {
            viewer.fullscreen = self.window_fullscreen;
        }
        if self.composer_reset_pending {
            self.composer_reset_pending = false;
            self.sync_composer(cx);
        }
        for notice in std::mem::take(&mut self.pending_notices) {
            self.toast(ToastKind::Info, notice, None, cx);
        }
        if let Some(chat_id) = self.pending_open_chat.take() {
            self.activate_chat(chat_id, cx);
        }
        // The cold-start link and a held link retry here;
        // collecting from the inbox and the platform queue
        // stays on the poll cadence, never per frame.
        self.drain_deep_links(cx, false);
        if let Some(chat_id) = self.pending_dial_call.take() {
            // The dial sheet resolved: the chat opens and
            // the voice call starts through the shared
            // start path, the egui dial resolution.
            self.activate_chat(chat_id, cx);
            self.start_call_to(chat_id, false, cx);
        }
        if let Some((message_id, bytes)) = self.pending_voice_start.take() {
            let seek = self
                .voice_pending_seek
                .take_if(|(id, _)| *id == message_id)
                .map(|(_, fraction)| fraction);
            self.start_voice_player(message_id, &bytes, seek, cx);
        }
        // The composer entity takes typing and Enter on
        // its own focus, past the shell's key handler, so
        // each render tells it whether a deferred layer
        // or a standing gate covers it; the setter
        // answers only on a change, so a steady frame
        // stays quiet. A picked emoji waits out a cover
        // raised between the pick and this frame, then
        // lands when it lifts.
        let covered = composer_holds(escape_layer(self.escape_stack()), self.gate.is_some());
        self.composer.update(cx, |composer, cx| composer.set_covered(covered, cx));
        if !covered {
            if let Some(glyph) = self.pending_emoji.take() {
                self.composer.update(cx, |composer, cx| {
                    composer.insert_emoji(&glyph, window, cx);
                });
            }
        }
        self.rebuild_focus_registry();
        match std::mem::take(&mut self.pending_focus) {
            PendingFocus::None => {}
            PendingFocus::Shell => window.focus(&self.focus_handle, cx),
            PendingFocus::Composer => {
                let handle = gpui::Focusable::focus_handle(self.composer.read(cx), cx);
                window.focus(&handle, cx);
            }
        }

        let theme = self.theme();
        let mode = self.platform.mode;
        let body = if let Some(gate) = &self.gate {
            // The gate is the whole window: no rail, no
            // panel, no conversation behind it.
            div().size_full().child(crate::app_lock::render_gate(
                theme,
                gate,
                cx,
                Self::on_lock_action,
            ))
        } else if self.destination == Destination::Connect {
            div().size_full().child(self.connect_body(theme, cx))
        } else {
            match mode {
                LayoutMode::TwoPane => {
                    let panel_width = two_pane_panel_width(self.platform.window.width);
                    div()
                        .size_full()
                        .flex()
                        .child(self.rail(theme, cx))
                        .child(self.panel(theme, Some(panel_width), cx))
                        .child(self.conversation_zone(theme, cx))
                }
                LayoutMode::SinglePane => div()
                    .size_full()
                    .flex()
                    .child(self.rail(theme, cx))
                    .child(self.single_pane_page(theme, cx)),
                LayoutMode::Portrait => {
                    let page_is_panel =
                        self.mobile_page == MobilePage::Panel && !self.platform.drawer_open;
                    let page = self.single_pane_page(theme, cx);
                    let column = div().size_full().flex().flex_col().child(page);
                    if page_is_panel {
                        column.child(self.bottom_bar(theme, cx))
                    } else {
                        column
                    }
                }
            }
        };

        let mut root = div()
            .relative()
            .size_full()
            .bg(theme.colors.bg_app.gpui())
            .text_color(theme.colors.text_primary.gpui())
            .font_family("sans-serif");
        // Emoji fallback families ride the root text style so
        // every descendant inherits them. gpui-ce has no
        // `Styled::font_fallbacks` setter; the refinement
        // field is the documented path (`TextStyleRefinement`
        // in the pinned 0.2.2 docs).
        root.text_style().font_fallbacks = Some(crate::emoji_font::font_fallbacks());
        let mut root = root
            .key_context(CONTEXT_WORKSPACE)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|s, _: &platform::NewChat, _w, cx| {
                s.shortcut(ShortcutAction::NewChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::NewGroup, _w, cx| {
                s.shortcut(ShortcutAction::NewGroup, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::NextChat, _w, cx| {
                s.shortcut(ShortcutAction::NextChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::PrevChat, _w, cx| {
                s.shortcut(ShortcutAction::PrevChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CloseChat, _w, cx| {
                s.shortcut(ShortcutAction::CloseChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ToggleArchive, _w, cx| {
                s.shortcut(ShortcutAction::ToggleArchive, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::TogglePin, _w, cx| {
                s.shortcut(ShortcutAction::TogglePin, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ToggleMute, _w, cx| {
                s.shortcut(ShortcutAction::ToggleMute, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::MarkUnread, _w, cx| {
                s.shortcut(ShortcutAction::MarkUnread, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::BlockChat, _w, cx| {
                s.shortcut(ShortcutAction::BlockChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::FocusSearch, _w, cx| {
                s.shortcut(ShortcutAction::FocusSearch, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::SearchChat, _w, cx| {
                s.shortcut(ShortcutAction::SearchChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::OpenSettings, _w, cx| {
                s.shortcut(ShortcutAction::OpenSettings, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ProfileAbout, _w, cx| {
                s.shortcut(ShortcutAction::ProfileAbout, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ChatInfo, _w, cx| {
                s.shortcut(ShortcutAction::ChatInfo, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::AttachOptions, _w, cx| {
                s.shortcut(ShortcutAction::AttachOptions, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::EmojiPanel, _w, cx| {
                s.shortcut(ShortcutAction::EmojiPanel, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::StickerPanel, _w, cx| {
                s.shortcut(ShortcutAction::StickerPanel, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::VoiceSpeedUp, _w, cx| {
                s.shortcut(ShortcutAction::VoiceSpeedUp, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::VoiceSpeedDown, _w, cx| {
                s.shortcut(ShortcutAction::VoiceSpeedDown, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::SendPtt, _w, cx| {
                s.shortcut(ShortcutAction::SendPtt, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::EditLastMessage, _w, cx| {
                s.shortcut(ShortcutAction::EditLastMessage, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallCamera, _w, cx| {
                s.shortcut(ShortcutAction::CallCamera, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallMute, _w, cx| {
                s.shortcut(ShortcutAction::CallMute, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallHand, _w, cx| {
                s.shortcut(ShortcutAction::CallHand, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallEnd, _w, cx| {
                s.shortcut(ShortcutAction::CallEnd, cx)
            }))
            .child(body);
        if self.gate.is_none() {
            if let Some(overlay) = self.status_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.channels_sheet_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.calls_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.emoji_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.attach_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.account_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.media_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.camera_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.bug_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.update_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.menu_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.dialog_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.msg_choice_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.reaction_picker_overlay(theme, cx) {
                root = root.child(overlay);
            }
            if let Some(overlay) = self.about_dialog_overlay(theme, cx) {
                root = root.child(overlay);
            }
        }
        if let Some(overlay) = self.toast_overlay(theme, cx) {
            root = root.child(overlay);
        }
        root
    }
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// Seed the deep settings state from the backend settings,
/// so the pages open on the standing values instead of the
/// module defaults where the model already has an answer.
/// The scope one all-chats sweep covers: archiving
/// takes the unarchived list only, clearing and
/// deleting take archived chats too.
fn all_chats_ids(unarchived: &[ChatId], archived: &[ChatId], kind: AllChats) -> Vec<ChatId> {
    let mut ids = unarchived.to_vec();
    if kind != AllChats::Archive {
        ids.extend_from_slice(archived);
    }
    ids
}

fn settings_seed(model: &DemoModel) -> SettingsDeepState {
    let settings = &model.settings;
    SettingsDeepState {
        theme_choice: match settings.theme {
            crate::model::Theme::Dark => ThemeChoice::Dark,
            crate::model::Theme::Light => ThemeChoice::Light,
        },
        read_receipts: settings.read_receipts,
        enter_to_send: settings.enter_to_send,
        animated_autoplay: settings.animated_autoplay,
        keep_chats_archived: settings.keep_chats_archived,
        show_notifications: settings.notifications_enabled,
        notify_messages: settings.notify_messages,
        notify_groups: settings.notify_groups,
        notify_status: settings.notify_status,
        notify_calls: settings.notify_calls,
        notification_sound: settings.notification_sound,
        notification_preview: settings.message_preview_in_notifications,
        update_auto_check: settings.update_auto_check,
        download_photos: match settings.auto_download_photos {
            crate::model::MediaAutoDownload::Never => settings_deep::AutoDownload::Never,
            crate::model::MediaAutoDownload::Wifi => settings_deep::AutoDownload::Wifi,
            crate::model::MediaAutoDownload::WifiAndMobile => {
                settings_deep::AutoDownload::WifiAndMobile
            }
        },
        autostart: settings.autostart,
        tray_residence: settings.tray_residence,
        wallpaper: settings_deep::WallpaperChoice::from_key(&settings.chat_wallpaper),
        custom_theme_enabled: settings.custom_theme.enabled,
        accent: match settings.custom_theme.accent {
            core::theme::AccentChoice::Green => settings_deep::AccentChoice::Green,
            core::theme::AccentChoice::Blue => settings_deep::AccentChoice::Blue,
            core::theme::AccentChoice::Purple => settings_deep::AccentChoice::Purple,
            core::theme::AccentChoice::Orange => settings_deep::AccentChoice::Orange,
            core::theme::AccentChoice::Pink => settings_deep::AccentChoice::Pink,
        },
        gradient_enabled: settings.custom_theme.gradient_enabled,
        gradient_from: settings_deep::parse_hex_stop(&settings.custom_theme.gradient_from)
            .unwrap_or(0x7c_3aed),
        gradient_to: settings_deep::parse_hex_stop(&settings.custom_theme.gradient_to)
            .unwrap_or(0xdb_2777),
        radius_slider: crate::primitives::SliderState::new(
            settings_deep::RADIUS_MIN,
            settings_deep::RADIUS_MAX,
            settings_deep::RADIUS_STEP,
            settings.custom_theme.radius_scale(),
        ),
        app_lock_enabled: settings.app_lock_enabled && settings.lock_code.is_some(),
        last_seen: match settings.last_seen_privacy {
            Privacy::Everyone => settings_deep::Audience::Everyone,
            Privacy::MyContacts => settings_deep::Audience::MyContacts,
            Privacy::Nobody => settings_deep::Audience::Nobody,
        },
        ..SettingsDeepState::default()
    }
}

/// Snapshot minutes onto unix seconds, one-to-one, so the
/// status and calls modules age rows on the snapshot clock
/// at zone offset zero.
fn snapshot_unix(minutes: i64) -> i64 {
    minutes * 60
}

/// The chat id a deep module echoes back as a string, when
/// it is one this shell stamped.
fn parse_chat_id(id: &str) -> Option<ChatId> {
    id.parse::<u32>().ok().map(ChatId)
}

/// A member label when the wire carried no display name:
/// the address local part masked to its last four
/// characters, never the raw phone number or LID.
fn member_fallback_label(address: &str) -> String {
    let local = address.split(['@', ':']).next().unwrap_or(address);
    let tail: String = local.chars().rev().take(4).collect::<String>().chars().rev().collect();
    if local.chars().count() > 4 {
        format!("\u{2026}{tail}")
    } else {
        tail
    }
}

/// The search family's kind for one backend message.
fn hit_kind(message: &crate::model::Message) -> search::HitKind {
    match message.kind {
        MessageKind::Image => search::HitKind::Photo,
        MessageKind::Video => search::HitKind::Video,
        MessageKind::Voice => search::HitKind::Voice,
        MessageKind::Document => search::HitKind::Document,
        MessageKind::Location => search::HitKind::Location,
        MessageKind::Poll => search::HitKind::Poll,
        MessageKind::Event => search::HitKind::Event,
        MessageKind::Text if message.body.contains("http") => search::HitKind::Link,
        MessageKind::Text => search::HitKind::Text,
    }
}

fn scheme_of(theme: crate::model::Theme) -> Scheme {
    match theme {
        crate::model::Theme::Dark => Scheme::Dark,
        crate::model::Theme::Light => Scheme::Light,
    }
}

/// The two-pane list panel width the shell paints: the native
/// fixed 440 pt, never the platform share growth past it (a
/// 1920 pt window keeps a 440 pt list, like the native client;
/// the panel is not draggable and does not stretch). Below the
/// width that holds 440 beside the conversation floor the
/// platform yielding rule still applies, so a narrow two-pane
/// window keeps a usable conversation instead of clipping it.
fn two_pane_panel_width(window_width: f32) -> f32 {
    platform::list_panel_width(window_width).min(platform::LIST_PANEL_WIDTH)
}

/// The width the panel actually paints at: the caller's
/// measure in two-pane, the page minus the rail in
/// single-pane, the full page in portrait. Non-finite or
/// negative inputs rest at zero, never a negative measure.
fn panel_paint_width(width: Option<f32>, mode: LayoutMode, window_width: f32) -> f32 {
    let width = match width {
        Some(width) => width,
        None => match mode {
            LayoutMode::TwoPane => platform::LIST_PANEL_WIDTH,
            LayoutMode::SinglePane => window_width - platform::RAIL_WIDTH,
            LayoutMode::Portrait => window_width,
        },
    };
    if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    }
}

/// The conversation zone beside the painted panel. Computed
/// from the painted widths, not the platform share rule, so
/// drawer placement measures the zone that is actually on
/// screen at wide windows.
fn conversation_zone_width(window_width: f32, mode: LayoutMode) -> f32 {
    let width = match mode {
        LayoutMode::TwoPane => {
            window_width - platform::RAIL_WIDTH - two_pane_panel_width(window_width)
        }
        LayoutMode::SinglePane => window_width - platform::RAIL_WIDTH,
        LayoutMode::Portrait => window_width,
    };
    if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    }
}

/// The nav stop id for a destination, when the rail paints
/// one. Settings has no rail stop (its doors are the
/// chat-list kebab, the account menu and the shortcut), and
/// Connect stands whole-window with no rail either.
fn nav_id(destination: Destination) -> Option<&'static str> {
    NAV_ITEMS
        .iter()
        .find(|item| item.target == NavTarget::Destination(destination))
        .map(|item| item.id)
}

/// The pointer buttons a menu press answers: every one
/// dismisses from outside the menu surface and every one
/// is swallowed inside it, so a right or middle press
/// inside the menu never closes it and a middle press
/// outside never leaves it standing, the egui outside
/// rect rule.
const MENU_PRESS_BUTTONS: [MouseButton; 3] =
    [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

/// Swallow every menu press button on one surface, so
/// no press inside it reaches the dismissal catcher.
fn swallow_menu_presses(mut element: Div, cx: &mut Context<Shell>) -> Div {
    for button in MENU_PRESS_BUTTONS {
        element = element.on_mouse_down(
            button,
            cx.listener(|_shell, _event, _window, cx| cx.stop_propagation()),
        );
    }
    element
}

/// The focus stop a closing overlay hands back: the
/// stop that held focus when it opened, or the standing
/// stop when nothing was recorded, never a dead overlay
/// stop left behind.
fn restored_focus(return_to: Option<String>, current: Option<String>) -> Option<String> {
    return_to.or(current)
}

/// The overlays that can stand over the chat list
/// while a header, selection-bar or chat-list focus
/// stop still stands behind them. The list keys belong
/// to the overlay while any of them stands: Enter and
/// Space on the controls, and the walk's arrows, Home,
/// End, Page, Enter, Space, Menu and Shift+F10 keys,
/// plus Down out of the search pill, widened from the
/// walk's old attach and gallery rule to every picker,
/// menu and dialog the Chats destination can carry.
/// The enumeration is the shell render's global
/// overlay stack, one disposition each: status,
/// channels sheet, call, emoji (both pickers),
/// attach, account, media, camera, bug, update
/// dialog and about stand here; the shell dialog
/// (shortcuts included), choice, reaction and menu
/// layers answer in the key handler only while they
/// stand on top of the deferred stack, and the
/// control and walk gates additionally require no
/// deferred layer at all; the app-lock gate
/// answers before all of them; the toast and update
/// toast are bottom notices that cover no header or
/// bar control and claim no Enter. Panel-internal
/// sheets (communities, calls, search, settings,
/// business, new chat) paint only on their own
/// destination, and the drawer and composer popups
/// paint beside the two-pane panel, never over it,
/// while single-pane already answers nothing off
/// the panel page. A new global overlay belongs in
/// this list or in the early answers, nowhere else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ChatListOverlay {
    attach: bool,
    gallery_viewer: bool,
    media_picker: bool,
    camera: bool,
    account_menu: bool,
    bug_center: bool,
    update_dialog: bool,
    emoji_panel: bool,
    active_call: bool,
    status_overlay: bool,
    about_dialog: bool,
    channels_sheet: bool,
}

impl ChatListOverlay {
    /// Whether any overlay stands, so the header kebab,
    /// the selection bar and the list walk keep their
    /// hands off the keys until it closes.
    fn blocks_controls(self) -> bool {
        self.attach
            || self.gallery_viewer
            || self.media_picker
            || self.camera
            || self.account_menu
            || self.bug_center
            || self.update_dialog
            || self.emoji_panel
            || self.active_call
            || self.status_overlay
            || self.about_dialog
            || self.channels_sheet
    }
}

/// Whether the chat-list panel itself paints, the focus
/// registry's own rule: two-pane always paints it beside
/// the conversation, single-pane only on the panel page,
/// and a full-screen drawer over an open chat replaces
/// both pages. A standing kebab or selection-bar stop
/// answers Enter and Space only while this holds.
fn chat_list_panel_painted(
    mode: LayoutMode,
    mobile_page: MobilePage,
    drawer_open: bool,
    chat_open: bool,
) -> bool {
    (mode == LayoutMode::TwoPane || mobile_page == MobilePage::Panel)
        && !(drawer_open && mode.is_single_pane() && chat_open)
}

/// Whether a painted header or selection-bar control
/// answers its focus stop: every control does, except
/// the kebab in the Archived destination, whose header
/// paints the back chevron instead of the kebab.
fn chat_list_control_answers(action: ChatListAction, archived: bool) -> bool {
    action != ChatListAction::OpenMenu || !archived
}

/// Whether the chat list's keyboard doors answer at
/// all: the panel itself paints and no overlay stands
/// over it. One gate for the header kebab and
/// selection bar and for the row walk, so the two
/// never drift apart again.
fn chat_list_keyboard_answers(panel_painted: bool, overlay: ChatListOverlay) -> bool {
    panel_painted && !overlay.blocks_controls()
}

/// Whether Escape releases the chat selection: a
/// selection stands and no overlay over it is still
/// standing, read from the same full enumeration the
/// control and walk gates use, so the three can never
/// drift apart. Every overlay in that list answers
/// Escape above the selection branch (the update
/// dialog and channels sheet close, a live call holds
/// the press, the rest peel in their own branches);
/// this gate is the backstop for a standing overlay
/// whose branch could not peel, which must hold the
/// picks rather than drop them behind it.
fn selection_escape_answers(selection_standing: bool, overlay: ChatListOverlay) -> bool {
    selection_standing && !overlay.blocks_controls()
}

/// The deferred overlays as they stand, one flag each,
/// for the Escape peel. The render paints them as
/// deferred children of the root in this child order:
/// status, channels sheet, call stage, emoji, attach,
/// account, media, camera, bug, update, menu, dialog,
/// choice, reaction, about. Deferred priority, not
/// child order, decides the stack between groups:
/// priority 3 (status, sheet, call, media, camera,
/// bug, update, dialog, choice, reaction, about)
/// paints over priority 2 (attach, account, menu),
/// which paints over priority 1 (the emoji pickers).
/// Within one priority the later child paints over
/// the earlier. The toast and update toast paint at
/// priority 4 but claim no Escape, so they stand
/// outside this stack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct EscapeStack {
    about_dialog: bool,
    reaction_picker: bool,
    msg_choice: bool,
    dialog: bool,
    update_dialog: bool,
    bug_center: bool,
    camera: bool,
    media_picker: bool,
    active_call: bool,
    channels_sheet: bool,
    status_overlay: bool,
    menu: bool,
    account_menu: bool,
    attach_menu: bool,
    channels_emoji: bool,
    emoji_panel: bool,
}

/// One deferred layer Escape can peel or hold at, in
/// the order `escape_layer` returns them: priority 3
/// in reverse child order, then priority 2 in reverse
/// child order, then priority 1, the channels emoji
/// picker before the conversation one it paints over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EscapeLayer {
    AboutDialog,
    ReactionPicker,
    MsgChoice,
    Dialog,
    UpdateDialog,
    BugCenter,
    Camera,
    MediaPicker,
    ActiveCall,
    ChannelsSheet,
    StatusOverlay,
    Menu,
    AccountMenu,
    AttachMenu,
    ChannelsEmoji,
    EmojiPanel,
}

/// The topmost standing deferred layer, the one
/// Escape peels or holds at and the one whose early
/// key handler may answer. `None` leaves Escape to
/// the body layers: the gradient and profile
/// editors, the deep destinations, the gallery, the
/// selection and the conversation behind them.
fn escape_layer(stack: EscapeStack) -> Option<EscapeLayer> {
    // Priority 3, reverse child order.
    if stack.about_dialog {
        Some(EscapeLayer::AboutDialog)
    } else if stack.reaction_picker {
        Some(EscapeLayer::ReactionPicker)
    } else if stack.msg_choice {
        Some(EscapeLayer::MsgChoice)
    } else if stack.dialog {
        Some(EscapeLayer::Dialog)
    } else if stack.update_dialog {
        Some(EscapeLayer::UpdateDialog)
    } else if stack.bug_center {
        Some(EscapeLayer::BugCenter)
    } else if stack.camera {
        Some(EscapeLayer::Camera)
    } else if stack.media_picker {
        Some(EscapeLayer::MediaPicker)
    } else if stack.active_call {
        Some(EscapeLayer::ActiveCall)
    } else if stack.channels_sheet {
        Some(EscapeLayer::ChannelsSheet)
    } else if stack.status_overlay {
        Some(EscapeLayer::StatusOverlay)
    // Priority 2, reverse child order: the menu
    // paints over the account and attach menus, and
    // all three paint under every priority 3 layer,
    // however late the menu child stands.
    } else if stack.menu {
        Some(EscapeLayer::Menu)
    } else if stack.account_menu {
        Some(EscapeLayer::AccountMenu)
    } else if stack.attach_menu {
        Some(EscapeLayer::AttachMenu)
    // Priority 1: the channels picker paints in
    // place of the conversation one.
    } else if stack.channels_emoji {
        Some(EscapeLayer::ChannelsEmoji)
    } else if stack.emoji_panel {
        Some(EscapeLayer::EmojiPanel)
    } else {
        None
    }
}

/// The deferred layer that owns a painted text field,
/// `None` for a body field no layer owns. The about
/// thought belongs to its dialog only while the dialog
/// stands, the same field editing inline on the profile
/// page otherwise; the emoji picker's search belongs to
/// whichever picker paints it, the channels one over
/// the create name field or the conversation one over
/// the composer. The staged caption rides the tray
/// above the composer, a body field; every other media
/// field stands in a media picker. The channels fields
/// paint on the channels pages themselves, the sheet
/// over them carrying menus only, and the calls fields
/// on the calls pages, the call stage painting over
/// both.
fn text_target_layer(
    target: TextTarget,
    about_dialog_open: bool,
    channels_emoji_open: bool,
) -> Option<EscapeLayer> {
    match target {
        TextTarget::PickerSearch | TextTarget::Media(media::FieldId::PickerSearch) => {
            Some(if channels_emoji_open {
                EscapeLayer::ChannelsEmoji
            } else {
                EscapeLayer::EmojiPanel
            })
        }
        TextTarget::BugSearch => Some(EscapeLayer::BugCenter),
        TextTarget::LocationSearch
        | TextTarget::ContactSearch
        | TextTarget::Media(
            media::FieldId::LocationSearch
            | media::FieldId::LocationName
            | media::FieldId::ContactSearch
            | media::FieldId::ForwardSearch
            | media::FieldId::PollQuestion
            | media::FieldId::PollOption(_)
            | media::FieldId::EventName
            | media::FieldId::EventDescription
            | media::FieldId::EventStartDate
            | media::FieldId::EventStartTime
            | media::FieldId::EventEndDate
            | media::FieldId::EventEndTime
            | media::FieldId::EventLocation
            | media::FieldId::EventLink,
        ) => Some(EscapeLayer::MediaPicker),
        TextTarget::Status(_) => Some(EscapeLayer::StatusOverlay),
        TextTarget::Profile(settings_deep::ProfileField::About) if about_dialog_open => {
            Some(EscapeLayer::AboutDialog)
        }
        TextTarget::None
        | TextTarget::ChatSearch
        | TextTarget::SettingsSearch
        | TextTarget::GallerySearch
        | TextTarget::Business(_)
        | TextTarget::Channels(_)
        | TextTarget::Communities(_)
        | TextTarget::Calls(_)
        | TextTarget::NewChat(_)
        | TextTarget::SearchPage
        | TextTarget::InChatSearch
        | TextTarget::Media(media::FieldId::GallerySearch | media::FieldId::Caption)
        | TextTarget::GroupInfo(_)
        | TextTarget::Profile(_)
        | TextTarget::GradientStop => None,
    }
}

/// Whether a painted field takes typing now: its owning
/// layer is the top deferred layer, a body field
/// answering only while no layer stands.
fn text_target_answers(
    target: TextTarget,
    top_layer: Option<EscapeLayer>,
    about_dialog_open: bool,
    channels_emoji_open: bool,
) -> bool {
    target != TextTarget::None
        && text_target_layer(target, about_dialog_open, channels_emoji_open) == top_layer
}

/// Whether Tab walks the focus registry now. The
/// registry names the rail, the standing panel, the
/// conversation and the composer, so a walk under any
/// deferred layer lands focus behind that layer; the
/// dialog, choice, reaction, menu and attach handlers
/// walk their own rows before Tab reaches the registry.
fn tab_registry_answers(top_layer: Option<EscapeLayer>) -> bool {
    top_layer.is_none()
}

/// Whether a deferred layer covers the composer entity,
/// which holds its own focus and takes typing and Enter
/// without the shell's key handler ever seeing them.
/// The emoji panel and the attach menu are the
/// composer's own popovers and never cover it; every
/// other standing layer, a call stage or an update
/// dialog raised over a focused composer included,
/// holds its typing and its send.
fn composer_covered(top_layer: Option<EscapeLayer>) -> bool {
    !matches!(top_layer, None | Some(EscapeLayer::EmojiPanel | EscapeLayer::AttachMenu))
}

/// Whether the composer holds now: a covering deferred
/// layer, or any standing gate. The folder gate replaces
/// the whole window exactly as the app gate does, so it
/// covers the composer the same way even though the app
/// itself is not locked.
fn composer_holds(top_layer: Option<EscapeLayer>, gate_open: bool) -> bool {
    composer_covered(top_layer) || gate_open
}

/// Whether a standing row menu or label checklist names
/// a chat the visible list no longer carries.
fn stale_row_menu(menu: Option<MenuKind>, visible: &[ChatId]) -> bool {
    match menu {
        Some(MenuKind::RowChat(id) | MenuKind::RowLabels(id)) => !visible.contains(&id),
        _ => false,
    }
}

/// The chat-list header and selection-bar controls as
/// they stand this frame, for the focus registry: the
/// kebab stands only off the Archived destination, the
/// bar only while Select chats stands, and its bulk
/// buttons only while something is picked, exactly as
/// painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChatListControls {
    archived: bool,
    selection_count: Option<usize>,
    all_archived: bool,
    delete_armed: bool,
}

/// Focus stops for one frame, in registry order, scoped to
/// what the layout actually paints: the rail (or the portrait
/// bottom bar, never both), the standing panel, the
/// conversation and composer only while a chat stands open on
/// screen, the drawer, then the open overlay. A dialog stop
/// traps traversal inside the registry itself. Stops for
/// surfaces the frame does not paint would let Tab walk
/// invisible controls, so they are not registered at all.
#[allow(clippy::too_many_arguments)]
fn focus_entries(
    destination: Destination,
    mode: LayoutMode,
    mobile_page: MobilePage,
    chat_open: bool,
    locale: Locale,
    dialog_open: bool,
    menu_open: bool,
    modal_overlay_open: bool,
    attach_open: bool,
    account_open: bool,
    drawer_open: bool,
    chat_controls: Option<ChatListControls>,
) -> Vec<FocusEntry> {
    let mut entries: Vec<FocusEntry> = Vec::new();
    let connect = destination == Destination::Connect;
    if !connect && mode == LayoutMode::Portrait && mobile_page == MobilePage::Panel && !drawer_open
    {
        // The bottom bar replaces the rail on the panel page
        // (it leaves while a conversation or the drawer
        // stands): its four tabs are the navigation stops, in
        // painted order.
        for (order, item) in bottom_items().iter().enumerate() {
            entries.push(FocusEntry::new(
                item.id,
                item.label(locale),
                FocusGroup::Rail,
                order as i32,
            ));
        }
    } else if !connect {
        // The rail in painted order: the top set, the lower
        // set, then the profile avatar at the foot.
        let rail = NAV_ITEMS.iter().chain(RAIL_LOWER.iter());
        for (index, item) in rail.enumerate() {
            entries.push(FocusEntry::new(
                item.id,
                item.label(locale),
                FocusGroup::Rail,
                index as i32,
            ));
        }
        entries.push(FocusEntry::new(
            "nav-profile",
            i18n::try_t("nav.account", locale).unwrap_or("Account"),
            FocusGroup::Rail,
            (NAV_ITEMS.len() + RAIL_LOWER.len()) as i32,
        ));
    }
    let (panel_id, panel_label, panel_group) = match destination {
        Destination::Chats => ("chat-list", "Chats", FocusGroup::ChatList),
        Destination::Business => ("business-panel", "Business tools", FocusGroup::Settings),
        Destination::Surface(Surface::Settings) => {
            ("settings-panel", "Settings", FocusGroup::Settings)
        }
        Destination::Surface(Surface::Theme) => ("settings-panel", "Theme", FocusGroup::Settings),
        Destination::Surface(Surface::About) => ("settings-panel", "About", FocusGroup::Settings),
        Destination::Surface(Surface::Location) => {
            ("surface-panel", "Location", FocusGroup::ChatList)
        }
        Destination::Surface(Surface::Media) => ("media-gallery", "Media", FocusGroup::ChatList),
        Destination::Surface(Surface::Status) => ("status-panel", "Status", FocusGroup::ChatList),
        Destination::Surface(Surface::Channels) => {
            ("channels-panel", "Channels", FocusGroup::ChatList)
        }
        Destination::Surface(Surface::Communities) => {
            ("communities-panel", "Communities", FocusGroup::ChatList)
        }
        Destination::Surface(Surface::Calls) => ("calls-panel", "Calls", FocusGroup::ChatList),
        Destination::Surface(Surface::Search) => ("search-panel", "Search", FocusGroup::ChatList),
        Destination::NewChat => ("new-chat-panel", "New chat", FocusGroup::ChatList),
        Destination::Surface(_) => ("surface-panel", "Panel", FocusGroup::ChatList),
        Destination::Connect => ("connect-screen", "Connect", FocusGroup::ChatList),
    };
    // Single-pane pages take turns: the panel stop stands only
    // on the panel page, and a full-screen drawer replaces
    // both pages. Two-pane paints panel and conversation side
    // by side, except Status, whose right side is the share
    // placeholder with no conversation or composer.
    let drawer_full_screen = drawer_open && mode.is_single_pane() && chat_open;
    let panel_painted =
        connect || (mode == LayoutMode::TwoPane || mobile_page == MobilePage::Panel);
    if panel_painted && !drawer_full_screen {
        // The chat-list header kebab and the selection
        // bar tab before the row list, in painted order,
        // so Select chats is reachable and operable by
        // keyboard alone, the egui doors. Their labels
        // are the painted buttons' own.
        if destination == Destination::Chats {
            if let Some(controls) = chat_controls {
                if !controls.archived {
                    entries.push(FocusEntry::new(
                        chat_list::FOCUS_KEBAB,
                        i18n::t("conversation.more_options", locale),
                        FocusGroup::ChatList,
                        -6,
                    ));
                }
                if let Some(count) = controls.selection_count {
                    entries.push(FocusEntry::new(
                        chat_list::FOCUS_SELECTION_CLOSE,
                        i18n::t("common.close", locale),
                        FocusGroup::ChatList,
                        -5,
                    ));
                    if count > 0 {
                        entries.push(FocusEntry::new(
                            chat_list::FOCUS_SELECTION_ARCHIVE,
                            i18n::t(rowmenu::archive_label_key(controls.all_archived), locale),
                            FocusGroup::ChatList,
                            -4,
                        ));
                        entries.push(FocusEntry::new(
                            chat_list::FOCUS_SELECTION_MUTE,
                            i18n::t("chats.mute_selected", locale),
                            FocusGroup::ChatList,
                            -3,
                        ));
                        entries.push(FocusEntry::new(
                            chat_list::FOCUS_SELECTION_READ,
                            i18n::t("chats.mark_read_selected", locale),
                            FocusGroup::ChatList,
                            -2,
                        ));
                        entries.push(FocusEntry::new(
                            chat_list::FOCUS_SELECTION_DELETE,
                            i18n::t(
                                if controls.delete_armed {
                                    "chats.delete_selected_confirm"
                                } else {
                                    "chats.delete_selected"
                                },
                                locale,
                            ),
                            FocusGroup::ChatList,
                            -1,
                        ));
                    }
                }
            }
        }
        entries.push(FocusEntry::new(panel_id, panel_label, panel_group, 0));
    }
    let conversation_painted = chat_open
        && !connect
        && destination != Destination::Surface(Surface::Status)
        && !drawer_full_screen
        && (mode == LayoutMode::TwoPane || mobile_page == MobilePage::Conversation);
    if conversation_painted {
        entries.push(FocusEntry::new("conversation", "Conversation", FocusGroup::Conversation, 0));
        entries.push(FocusEntry::new("composer", "Message", FocusGroup::Composer, 0));
    }
    if drawer_open && chat_open && !connect {
        entries.push(FocusEntry::new("info-drawer", "Chat info", FocusGroup::Drawer, 0));
    }
    if menu_open {
        entries.push(FocusEntry::new("shell-menu", "Menu", FocusGroup::Menu, 0));
    }
    if attach_open {
        entries.push(FocusEntry::new("media-attach", "Attach", FocusGroup::Menu, 1));
    }
    if account_open {
        entries.push(FocusEntry::new("account-switcher", "Account", FocusGroup::Menu, 2));
    }
    if modal_overlay_open {
        entries.push(FocusEntry::new("media-picker", "Picker", FocusGroup::Dialog, 0));
    }
    if dialog_open {
        entries.push(FocusEntry::new("shell-dialog", "Dialog", FocusGroup::Dialog, 1));
    }
    entries
}

/// The emoji the picker offers: the shell's standing set,
/// filed under Smileys & People and marked recent so the
/// picker's first category is never empty. Sticker packs
/// and local GIFs stay empty until a device source exists.
fn emoji_entries() -> Vec<media::EmojiEntry> {
    const EMOJI: &[(&str, &str)] = &[
        ("\u{1f600}", "grinning face"),
        ("\u{1f602}", "face with tears of joy"),
        ("\u{1f923}", "rolling on the floor laughing"),
        ("\u{1f60a}", "smiling face with smiling eyes"),
        ("\u{1f60d}", "smiling face with heart eyes"),
        ("\u{1f618}", "face blowing a kiss"),
        ("\u{1f60e}", "smiling face with sunglasses"),
        ("\u{1f914}", "thinking face"),
        ("\u{1f622}", "crying face"),
        ("\u{1f62d}", "loudly crying face"),
        ("\u{1f621}", "enraged face"),
        ("\u{1f64f}", "folded hands"),
        ("\u{1f44d}", "thumbs up"),
        ("\u{1f44e}", "thumbs down"),
        ("\u{1f44f}", "clapping hands"),
        ("\u{1f525}", "fire"),
        ("\u{2764}", "red heart"),
        ("\u{1f389}", "party popper"),
        ("\u{1f440}", "eyes"),
        ("\u{1f4af}", "hundred points"),
        ("\u{2705}", "check mark button"),
        ("\u{274c}", "cross mark"),
        ("\u{2b50}", "star"),
        ("\u{1f319}", "crescent moon"),
    ];
    EMOJI
        .iter()
        .map(|(glyph, name)| media::EmojiEntry {
            glyph: (*glyph).to_owned(),
            name: (*name).to_owned(),
            category: media::EmojiCategory::SmileysPeople,
            recent: true,
        })
        .collect()
}

/// The chat `delta` steps from `current` in the visible
/// order, wrapping at both ends; the first chat when nothing
/// is open or the open chat left the visible set.
/// The pending fullscreen exit a viewer close asks for.
///
/// Leaving a viewer leaves fullscreen with it, the egui
/// stage's rule, on every close path: the close button,
/// Escape, a status run ending on its own, deleting the
/// last own status, navigating away. Most paths hold a
/// `Context` and exit at once; the backend drain settling
/// a delete holds none, so it latches the exit here and
/// the next render pass or poll tick applies it. The
/// latch is the seam the tests drive: each close path
/// reports its viewer transition, and exactly one exit
/// comes out.
#[derive(Debug, Default)]
struct FullscreenExitLatch {
    pending: bool,
}

impl FullscreenExitLatch {
    /// Report a viewer open-to-closed check: latches the
    /// exit only on a real close, never while the viewer
    /// stands or was already gone. Returns whether an
    /// exit now stands latched.
    fn note_viewer_transition(&mut self, was_open: bool, now_open: bool) -> bool {
        if was_open && !now_open {
            self.pending = true;
        }
        self.pending
    }

    /// Latch an exit outright, for a close no viewer
    /// transition reports: the account reset on
    /// respawn, which holds no window either.
    fn latch(&mut self) {
        self.pending = true;
    }

    /// Take the latched exit to apply it; a second take
    /// without a new close applies nothing.
    fn take(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }

    /// Drop a latched exit an immediate exit already
    /// covered, so it cannot fire twice.
    fn clear(&mut self) {
        self.pending = false;
    }
}

/// Whether an account reset owes the window a
/// fullscreen exit: the window stands fullscreen, or a
/// viewer that could have taken it there stands open.
/// A plain logout from the chat list owes nothing.
fn respawn_fullscreen_exit_due(
    window_fullscreen: bool,
    gallery_viewer_open: bool,
    status_viewer_open: bool,
) -> bool {
    window_fullscreen || gallery_viewer_open || status_viewer_open
}

fn stepped_chat(visible: &[ChatId], current: Option<ChatId>, delta: i32) -> Option<ChatId> {
    if visible.is_empty() {
        return None;
    }
    let Some(position) = current.and_then(|id| visible.iter().position(|chat| *chat == id)) else {
        return visible.first().copied();
    };
    let len = visible.len() as i32;
    let next = (position as i32 + delta).rem_euclid(len) as usize;
    Some(visible[next])
}

fn badge_disc(theme: Theme, count: u32) -> Div {
    div()
        .min_w(px(18.0))
        .h(px(18.0))
        .px(px(theme.spacing.s1))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.badge_bg.gpui())
        .text_color(theme.colors.badge_text.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::SEMIBOLD)
        .child(if count > 99 { "99+".to_owned() } else { count.to_string() })
}

/// Display label for one registry shortcut, in the dialog's
/// voice; the registry's `label_key` stays the i18n handle.
fn shortcut_label(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::NewChat => "New chat",
        ShortcutAction::NewGroup => "New group",
        ShortcutAction::NextChat => "Next chat",
        ShortcutAction::PrevChat => "Previous chat",
        ShortcutAction::CloseChat => "Close chat",
        ShortcutAction::ToggleArchive => "Archive chat",
        ShortcutAction::TogglePin => "Pin chat",
        ShortcutAction::ToggleMute => "Mute chat",
        ShortcutAction::MarkUnread => "Mark as unread",
        ShortcutAction::BlockChat => "Block chat",
        ShortcutAction::FocusSearch => "Search",
        ShortcutAction::SearchChat => "Search in chat",
        ShortcutAction::OpenSettings => "Settings",
        ShortcutAction::ProfileAbout => "Profile and about",
        ShortcutAction::ChatInfo => "Chat info",
        ShortcutAction::AttachOptions => "Attach",
        ShortcutAction::EmojiPanel => "Emoji panel",
        ShortcutAction::StickerPanel => "Sticker panel",
        ShortcutAction::VoiceSpeedUp => "Voice speed up",
        ShortcutAction::VoiceSpeedDown => "Voice speed down",
        ShortcutAction::SendPtt => "Send voice message",
        ShortcutAction::EditLastMessage => "Edit last message",
        ShortcutAction::CallCamera => "Call camera",
        ShortcutAction::CallMute => "Call mute",
        ShortcutAction::CallHand => "Raise hand",
        ShortcutAction::CallEnd => "End call",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_video_seconds_probes_the_movie_header() {
        fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut out = u32::try_from(body.len() + 8).unwrap().to_be_bytes().to_vec();
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out
        }
        // Version 0 mvhd: 7.5 seconds at timescale 600
        // rounds to 8, behind an ftyp box.
        let mut mvhd = vec![0u8; 4];
        mvhd.extend_from_slice(&[0; 8]);
        mvhd.extend_from_slice(&600u32.to_be_bytes());
        mvhd.extend_from_slice(&4_500u32.to_be_bytes());
        let mut file = bx(b"ftyp", b"isom");
        file.extend(bx(b"moov", &bx(b"mvhd", &mvhd)));
        assert_eq!(status_video_seconds(&file), 8);
        // Version 1 mvhd: 64-bit times and duration.
        let mut mvhd = vec![1u8, 0, 0, 0];
        mvhd.extend_from_slice(&[0; 16]);
        mvhd.extend_from_slice(&1_000u32.to_be_bytes());
        mvhd.extend_from_slice(&12_400u64.to_be_bytes());
        assert_eq!(status_video_seconds(&bx(b"moov", &bx(b"mvhd", &mvhd))), 12);
        // No movie header, a truncated box and a zero
        // timescale state no duration.
        assert_eq!(status_video_seconds(b"not a video"), 0);
        assert_eq!(status_video_seconds(&file[..file.len() - 4]), 0);
        let mut mvhd = vec![0u8; 12];
        mvhd.extend_from_slice(&0u32.to_be_bytes());
        mvhd.extend_from_slice(&4_500u32.to_be_bytes());
        assert_eq!(status_video_seconds(&bx(b"moov", &bx(b"mvhd", &mvhd))), 0);
    }

    #[test]
    fn place_results_parse_and_skip_bad_coordinates() {
        let body = r#"[
            {"display_name":"Campus, Balikpapan","lat":"-1.2379","lon":"116.8529"},
            {"display_name":"Broken","lat":"north","lon":"116.8"},
            {"display_name":"Off world","lat":"91.0","lon":"0.0"}
        ]"#;
        let places = parse_place_results(body).unwrap();
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].name, "Campus, Balikpapan");
        assert!((places[0].latitude - -1.2379).abs() < f64::EPSILON);
        assert!(parse_place_results("not json").is_err());
        assert!(parse_place_results("{}").is_err());
    }

    #[test]
    fn respawn_fires_once_behind_an_ended_logout_only() {
        // Waiting on a logout, old run ended, factory in
        // hand: the one firing case.
        assert!(should_respawn(true, true, true));
        // The run is still reporting behind its LoggedOut.
        assert!(!should_respawn(true, false, true));
        // A run that ended without a logout (supervisor
        // gave up) keeps its failure state standing.
        assert!(!should_respawn(false, true, true));
        // No factory (demo): the logged-out screen names
        // the state instead of painting a dead QR slot.
        assert!(!should_respawn(true, true, false));
    }

    #[test]
    fn programmatic_composer_change_never_states_typing() {
        // Opening a chat with a parked draft, starting
        // an edit, and moving the selection all refill
        // the composer programmatically: no typing.
        assert_eq!(typing_for_change(false, "parked draft"), None);
        assert_eq!(typing_for_change(false, ""), None);
        // The first real keystroke states composing
        // once; clearing the text pauses.
        assert_eq!(typing_for_change(true, "h"), Some(true));
        assert_eq!(typing_for_change(true, "  "), Some(false));
        assert_eq!(typing_for_change(true, ""), Some(false));
    }

    #[test]
    fn qr_payload_sync_feeds_rotates_and_retires_the_connect_gate() {
        let mut state = platform::ConnectState::default();
        assert!(!state.can_show_qr(), "nothing issued, nothing paints");
        assert!(!sync_connect_qr(&mut state, None), "no payload, no move");

        // First issue: the gate opens on the backend payload.
        assert!(sync_connect_qr(&mut state, Some("2@ONE".to_owned())));
        assert!(state.can_show_qr());
        assert_eq!(state.qr_payload.as_deref(), Some("2@ONE"));
        // The standing payload re-read on the next drain is
        // not a repaint.
        assert!(!sync_connect_qr(&mut state, Some("2@ONE".to_owned())));

        // Rotation replaces the painted code in place.
        assert!(sync_connect_qr(&mut state, Some("2@TWO".to_owned())));
        assert_eq!(state.qr_payload.as_deref(), Some("2@TWO"));
        assert!(state.can_show_qr());

        // Expiry (the backend stops handing the payload
        // out) retires the code back to waiting; a dead
        // matrix never stands.
        assert!(sync_connect_qr(&mut state, None));
        assert_eq!(state.qr_payload, None);
        assert_eq!(state.phase, platform::ConnectPhase::Starting);
        assert!(!state.can_show_qr());
    }

    #[test]
    fn qr_payload_sync_respects_code_mode_passkey_and_link() {
        // Code mode stores the rotating payload without
        // touching the phase; returning to QR mode opens
        // the gate on the standing payload.
        let mut state = platform::ConnectState {
            pair_mode: platform::PairMode::Code,
            ..platform::ConnectState::default()
        };
        assert!(sync_connect_qr(&mut state, Some("2@CODE".to_owned())));
        assert_eq!(state.phase, platform::ConnectPhase::Starting);
        assert!(!state.can_show_qr(), "code mode never paints the QR");
        state.pair_mode = platform::PairMode::Qr;
        assert!(sync_connect_qr(&mut state, Some("2@CODE".to_owned())));
        assert!(state.can_show_qr());

        // The passkey gate owns the screen: a payload
        // arriving behind it changes nothing.
        let mut gated = platform::ConnectState::default();
        assert!(gated.passkey_required("{}".to_owned()));
        assert!(!sync_connect_qr(&mut gated, Some("2@LATE".to_owned())));
        assert_eq!(gated.qr_payload, None);
        assert!(!gated.can_show_qr());

        // Linked is settled: a late payload never repaints
        // a QR over the session.
        let mut linked = platform::ConnectState::default();
        assert!(sync_connect_qr(&mut linked, Some("2@ONE".to_owned())));
        linked.linked();
        assert!(!sync_connect_qr(&mut linked, Some("2@LATE".to_owned())));
        assert_eq!(linked.qr_payload, None);
        assert_eq!(linked.phase, platform::ConnectPhase::Linked);
    }

    #[test]
    fn stepping_wraps_and_recovers() {
        let visible = [ChatId(1), ChatId(2), ChatId(3)];
        assert_eq!(stepped_chat(&visible, Some(ChatId(1)), 1), Some(ChatId(2)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(3)), 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(1)), -1), Some(ChatId(3)));
        assert_eq!(stepped_chat(&visible, None, 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(9)), 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&[], Some(ChatId(1)), 1), None);
    }

    #[test]
    fn conv_video_pump_waits_for_an_in_flight_fetch() {
        // The regression: a fetch started on the poster
        // with no stage yet must keep the pump standing,
        // or the landed source never presents a frame.
        assert!(conv_video_timer_wanted(false, Some(ModelStatusFetch::Loading)));
        // A born stage pumps whatever the fetch settled.
        assert!(conv_video_timer_wanted(true, Some(ModelStatusFetch::Ready)));
        assert!(conv_video_timer_wanted(true, None));
        // A settled poster and a photo standing in the
        // viewer spin no pump.
        assert!(!conv_video_timer_wanted(false, Some(ModelStatusFetch::Ready)));
        assert!(!conv_video_timer_wanted(false, Some(ModelStatusFetch::Failed)));
        assert!(!conv_video_timer_wanted(false, Some(ModelStatusFetch::Idle)));
        assert!(!conv_video_timer_wanted(false, None));
    }

    #[test]
    fn closing_a_stage_retires_its_frame_for_the_render_drain() {
        // The conversation stage closes through the
        // same retire queue as the status stage: a held
        // frame waits for the render drain, a stage
        // that presented nothing and no stage at all
        // retire nothing, and the drain empties it.
        let frame = Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::from_raw(1, 1, vec![0, 0, 0, 255]).expect("a 1x1 frame"),
        )]));
        let mut retired = Vec::new();
        retire_stage_frame(Some(frame.clone()), &mut retired, Some);
        retire_stage_frame(None::<Arc<RenderImage>>, &mut retired, Some);
        retire_stage_frame(Some(frame.clone()), &mut retired, |_| None);
        assert_eq!(retired.len(), 1);
        assert!(Arc::ptr_eq(&retired[0], &frame));
        let drained = std::mem::take(&mut retired);
        assert_eq!(drained.len(), 1);
        assert!(retired.is_empty());
    }

    #[test]
    fn call_decoder_pool_interleaves_senders_and_keeps_only_the_newest_frame() {
        // The video crate's synthetic fixture stream: a
        // 64x48 keyframe and two inter units. Two senders
        // interleave the same stream; each session decodes
        // its own chain whole and only the newest frame
        // per sender comes back, so one drain mints at most
        // one frame (and retires at most one) per sender.
        const FIXTURE: &[u8] = include_bytes!("../../video/src/testdata/call-au-fixture.h264");
        let mut units = Vec::new();
        let mut at = 0;
        while at + 5 <= FIXTURE.len() {
            let len = u32::from_le_bytes([
                FIXTURE[at],
                FIXTURE[at + 1],
                FIXTURE[at + 2],
                FIXTURE[at + 3],
            ]) as usize;
            let keyframe = FIXTURE[at + 4] != 0;
            let start = at + 5;
            let Some(unit) = FIXTURE.get(start..start + len) else { break };
            units.push((unit.to_vec(), keyframe));
            at = start + len;
        }
        assert_eq!(units.len(), 4);
        let mut pool = CallDecoderPool::default();
        let mut batch = Vec::new();
        for (data, keyframe) in &units[..3] {
            batch.push((Some("a".to_owned()), data.clone(), *keyframe));
            batch.push((Some("b".to_owned()), data.clone(), *keyframe));
        }
        let frames = pool.decode_batch(batch, 3);
        assert_eq!(frames.len(), 2, "both senders decode, one frame each");
        assert!(frames.iter().all(|(_, frame)| (frame.width, frame.height) == (64, 48)));
        // A sender past the session cap decodes nothing
        // until a session frees; pruning frees it.
        let (data, keyframe) = &units[0];
        let refused = pool.decode_batch(vec![(Some("c".to_owned()), data.clone(), *keyframe)], 2);
        assert!(refused.is_empty(), "the cap refuses a third session");
        pool.retain(|sender| sender.as_deref() == Some("a"));
        let admitted = pool.decode_batch(vec![(Some("c".to_owned()), data.clone(), *keyframe)], 2);
        assert_eq!(admitted.len(), 1, "a pruned pool admits the next sender");
        // The poll cadence stands at video rate only while
        // remote video flows.
        assert_eq!(poll_delay_ms(true), 33);
        assert_eq!(poll_delay_ms(false), 200);
    }

    #[test]
    fn retired_call_frames_dedupe_and_stop_at_the_cap() {
        let frame = || {
            ImageSource::Render(
                video_stage::frame_source(1, 1, &[0, 0, 0, 255]).expect("a 1x1 frame"),
            )
        };
        let mut retired = Vec::new();
        let held = frame();
        retire_call_frames(vec![held.clone(), held], &mut retired);
        assert_eq!(retired.len(), 1, "one frame never queues twice");
        for _ in 0..MAX_RETIRED_CALL_FRAMES + 8 {
            retire_call_frames(vec![frame()], &mut retired);
        }
        assert_eq!(retired.len(), MAX_RETIRED_CALL_FRAMES, "the queue stops at its cap");
    }

    #[test]
    fn gif_tile_pump_ticks_only_for_a_visible_unsettled_tile() {
        let loading = Some(ModelStatusFetch::Loading);
        // Playing, first frame landing, ended under
        // autoplay waiting to wrap, and a fetch in
        // flight each keep the pump.
        assert!(gif_tile_timer_wanted(false, true, true, true, false, true, None));
        assert!(gif_tile_timer_wanted(false, true, false, false, false, false, None));
        assert!(gif_tile_timer_wanted(false, true, false, true, false, true, None));
        assert!(gif_tile_timer_wanted(false, false, false, false, false, true, loading));
        // Settled under autoplay off, failed, no tile
        // in the viewport, and a hidden surface each
        // stop it whole: nothing spins offscreen.
        assert!(!gif_tile_timer_wanted(false, true, false, true, false, false, None));
        assert!(!gif_tile_timer_wanted(false, true, false, true, true, true, None));
        assert!(!gif_tile_timer_wanted(false, false, false, false, false, true, None));
        assert!(!gif_tile_timer_wanted(true, true, true, true, false, true, loading));
    }

    #[test]
    fn gif_tile_fetch_asks_once_and_never_for_view_once() {
        use ModelStatusFetch::{Failed, Idle, Loading, Ready};
        assert!(gif_tile_fetch_wanted(true, false, false, Idle, false));
        assert!(gif_tile_fetch_wanted(true, false, false, Ready, false));
        // Sealed whole: a view-once GIF never fetches.
        assert!(!gif_tile_fetch_wanted(true, true, false, Idle, false));
        // Not a GIF, source already here, already
        // asked, in flight, or failed: no re-ask on
        // the frame cadence.
        assert!(!gif_tile_fetch_wanted(false, false, false, Idle, false));
        assert!(!gif_tile_fetch_wanted(true, false, true, Idle, false));
        assert!(!gif_tile_fetch_wanted(true, false, false, Idle, true));
        assert!(!gif_tile_fetch_wanted(true, false, false, Loading, false));
        assert!(!gif_tile_fetch_wanted(true, false, false, Failed, false));
    }

    #[test]
    fn gif_tile_pumps_only_on_a_painted_uncovered_surface() {
        // Painted conversation, nothing over it: the
        // tile may pump and fetch.
        assert!(gif_tile_surface_visible(false, false, true, false));
        // The app gate, the connect screen, an
        // unpainted conversation (single-pane panel
        // page, status placeholder, drawer page) and a
        // covering overlay each hide it whole, so the
        // sync drops the stage and asks for nothing.
        assert!(!gif_tile_surface_visible(true, false, true, false));
        assert!(!gif_tile_surface_visible(false, true, true, false));
        assert!(!gif_tile_surface_visible(false, false, false, false));
        assert!(!gif_tile_surface_visible(false, false, true, true));
    }

    #[test]
    fn gif_fetch_latch_holds_per_message_across_oscillation() {
        let mut attempted = HashSet::new();
        let (a, b) = (MessageId(1), MessageId(2));
        // Candidate swings A, B, A, B: each asks once,
        // the return swing never re-asks.
        for id in [a, b, a, b] {
            if !attempted.contains(&id) {
                latch_gif_fetch(&mut attempted, id);
            }
        }
        assert_eq!(attempted.len(), 2);
        assert!(attempted.contains(&a) && attempted.contains(&b));
        // Bounded: a full latch clears whole on the
        // next new ask instead of growing forever.
        for raw in 0..GIF_FETCH_LATCH_CAP as u64 {
            attempted.insert(MessageId(1000 + raw));
        }
        latch_gif_fetch(&mut attempted, MessageId(9999));
        assert_eq!(attempted.len(), 1);
        assert!(attempted.contains(&MessageId(9999)));
    }

    #[test]
    fn closing_the_gif_tile_retires_its_frame_for_the_render_drain() {
        // The tile closes through the same retire queue
        // as the conversation and status stages: the
        // held frame waits for the render drain with
        // the window in hand, never a bare assignment
        // or a windowless eviction on the tap path.
        let frame = Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::from_raw(1, 1, vec![0, 0, 0, 255]).expect("a 1x1 frame"),
        )]));
        let mut gif_tile_retired = Vec::new();
        retire_stage_frame(Some(frame.clone()), &mut gif_tile_retired, Some);
        retire_stage_frame(None::<Arc<RenderImage>>, &mut gif_tile_retired, Some);
        assert_eq!(gif_tile_retired.len(), 1);
        assert!(Arc::ptr_eq(&gif_tile_retired[0], &frame));
        let drained = std::mem::take(&mut gif_tile_retired);
        assert_eq!(drained.len(), 1);
        assert!(gif_tile_retired.is_empty());
    }

    #[test]
    fn call_frames_retire_once_and_encoded_sources_hold_no_tile() {
        // The call stage retires through the same queue
        // as the video stages: a replaced or torn-down
        // frame waits for the render drain, the same
        // frame named twice queues once (never a
        // double-evicted tile), and the encoded preview
        // source holds no atlas tile to evict.
        let frame = Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::from_raw(1, 1, vec![0, 0, 0, 255]).expect("a 1x1 frame"),
        )]));
        let mut retired = Vec::new();
        retire_call_frames(
            vec![
                ImageSource::Render(frame.clone()),
                ImageSource::Render(frame.clone()),
                preview_source(&[0, 0, 0, 255], 1, 1).expect("a preview source"),
            ],
            &mut retired,
        );
        assert_eq!(retired.len(), 1);
        assert!(Arc::ptr_eq(&retired[0], &frame));
        let drained = std::mem::take(&mut retired);
        assert_eq!(drained.len(), 1);
        assert!(retired.is_empty());
    }

    #[test]
    fn gif_viewer_loops_only_under_autoplay_and_never_view_once() {
        // The egui viewer rule whole: a GIF under
        // autoplay plays on sight, wraps, badge only.
        assert!(gif_viewer_loop(true, false, true));
        // Autoplay off: paused first frame, transport.
        assert!(!gif_viewer_loop(true, false, false));
        // Sealed whole: a view-once GIF never loops here.
        assert!(!gif_viewer_loop(true, true, true));
        assert!(!gif_viewer_loop(true, true, false));
        // A plain video never loops, either setting.
        assert!(!gif_viewer_loop(false, false, true));
        assert!(!gif_viewer_loop(false, false, false));
    }

    #[test]
    fn viewer_keys_step_toggle_and_escape_inside_the_viewer() {
        assert_eq!(viewer_key_action(NavKey::Left), ViewerKeyAction::Step);
        assert_eq!(viewer_key_action(NavKey::Right), ViewerKeyAction::Step);
        // Space and Enter arrive as Activate and toggle
        // the player instead of reaching a text field.
        assert_eq!(viewer_key_action(NavKey::Activate), ViewerKeyAction::TogglePlay);
        assert_eq!(viewer_key_action(NavKey::Escape), ViewerKeyAction::Escape);
        assert_eq!(viewer_key_action(NavKey::Tab), ViewerKeyAction::Pass);
        assert_eq!(viewer_key_action(NavKey::Char('a')), ViewerKeyAction::Pass);
    }

    #[test]
    fn status_run_ending_latches_one_fullscreen_exit() {
        // The timer path: tick_viewer closes the viewer
        // when the run plays out, and the shell reports
        // that transition to the latch the exit reads.
        let mut state = StatusState::new();
        state.apply(
            &StatusAction::OpenAuthor { author_id: "Alya".to_owned(), open_index: 0 },
            Locale::En,
        );
        let mut latch = FullscreenExitLatch::default();
        // Still playing: no exit is due.
        let was_open = state.viewer.is_some();
        assert_eq!(state.tick_viewer(1.0, 1, status::VIEW_SECONDS), status::ViewerTick::Playing);
        assert!(!latch.note_viewer_transition(was_open, state.viewer.is_some()));
        assert!(!latch.take());
        // The run ends on its own: exactly one exit.
        let was_open = state.viewer.is_some();
        assert_eq!(state.tick_viewer(99.0, 1, status::VIEW_SECONDS), status::ViewerTick::Closed);
        assert!(state.viewer.is_none());
        assert!(latch.note_viewer_transition(was_open, state.viewer.is_some()));
        assert!(latch.take(), "the latched exit applies once");
        assert!(!latch.take(), "and never twice");
    }

    #[test]
    fn deleting_last_own_status_latches_the_fullscreen_exit() {
        // The drain path: note_delete_settled with an
        // empty run closes the viewer with no Context in
        // hand, so the exit rides the latch.
        let mut state = StatusState::new();
        state.apply(&StatusAction::MyStatusRow { has_mine: true }, Locale::En);
        assert!(state.viewer.is_some());
        let mut latch = FullscreenExitLatch::default();
        // A failed delete keeps the viewer: no exit.
        let was_open = state.viewer.is_some();
        state.note_delete_settled(1, Some("refused".to_owned()));
        assert!(state.viewer.is_some());
        assert!(!latch.note_viewer_transition(was_open, state.viewer.is_some()));
        // The last own status gone closes it: one exit.
        let was_open = state.viewer.is_some();
        state.note_delete_settled(0, None);
        assert!(state.viewer.is_none());
        assert!(latch.note_viewer_transition(was_open, state.viewer.is_some()));
        assert!(latch.take());
        assert!(!latch.take());
        // A settle with no viewer open latches nothing.
        state.note_delete_settled(0, None);
        assert!(!latch.note_viewer_transition(false, state.viewer.is_some()));
        assert!(!latch.take());
    }

    #[test]
    fn leaving_media_closes_gallery_viewer_and_latches_exit() {
        // The go() path: navigating away from Media closes
        // the gallery viewer; the transition it reports
        // is the one the fullscreen exit reads.
        let mut gallery = GalleryState::global();
        gallery.viewer = Some(media::ViewerState::open(media::MediaId(1)));
        let mut latch = FullscreenExitLatch::default();
        let was_open = gallery.viewer.is_some();
        gallery.close_viewer();
        assert!(gallery.viewer.is_none());
        assert!(latch.note_viewer_transition(was_open, gallery.viewer.is_some()));
        // An immediate exit clears a latch it covered.
        latch.clear();
        assert!(!latch.take());
        // Closing an already closed viewer latches nothing.
        let was_open = gallery.viewer.is_some();
        gallery.close_viewer();
        assert!(!latch.note_viewer_transition(was_open, gallery.viewer.is_some()));
        assert!(!latch.take());
    }

    #[test]
    fn respawn_reset_latches_the_fullscreen_exit_it_owes() {
        // Fullscreen with either viewer open, or the
        // window fullscreen alone: the reset owes an
        // exit, latched for the pass holding the window.
        assert!(respawn_fullscreen_exit_due(true, true, false));
        assert!(respawn_fullscreen_exit_due(true, false, true));
        assert!(respawn_fullscreen_exit_due(true, false, false));
        assert!(respawn_fullscreen_exit_due(false, true, false));
        assert!(respawn_fullscreen_exit_due(false, false, true));
        // A plain logout owes nothing.
        assert!(!respawn_fullscreen_exit_due(false, false, false));
        let mut latch = FullscreenExitLatch::default();
        latch.latch();
        assert!(latch.take(), "the latched exit applies once");
        assert!(!latch.take(), "and never twice");
    }

    #[test]
    fn all_chats_scope_covers_archived_only_for_danger_rows() {
        let unarchived = [ChatId(1), ChatId(2)];
        let archived = [ChatId(3)];
        assert_eq!(
            all_chats_ids(&unarchived, &archived, AllChats::Archive),
            [ChatId(1), ChatId(2)]
        );
        assert_eq!(
            all_chats_ids(&unarchived, &archived, AllChats::Clear),
            [ChatId(1), ChatId(2), ChatId(3)]
        );
        assert_eq!(
            all_chats_ids(&unarchived, &archived, AllChats::Delete),
            [ChatId(1), ChatId(2), ChatId(3)]
        );
        assert!(all_chats_ids(&[], &[], AllChats::Delete).is_empty());
    }

    #[test]
    fn scheme_follows_model_theme() {
        assert_eq!(scheme_of(crate::model::Theme::Dark), Scheme::Dark);
        assert_eq!(scheme_of(crate::model::Theme::Light), Scheme::Light);
    }

    #[test]
    fn every_shortcut_has_a_label() {
        for shortcut in platform::SHORTCUTS {
            assert!(!shortcut_label(shortcut.action).is_empty());
        }
    }

    #[test]
    fn nav_labels_resolve_through_the_catalog() {
        let chats = NAV_ITEMS[0];
        assert_eq!(chats.label(Locale::En), "Chats");
        assert_ne!(chats.label(Locale::Id), "Chats");
        assert_eq!(nav_id(Destination::Connect), None);
        // Media, business tools and global search are not rail
        // stops in the native shell; they stay reachable from
        // the chat-list kebab and the search shortcuts.
        assert_eq!(nav_id(Destination::Business), None);
        assert_eq!(nav_id(Destination::Surface(Surface::Media)), None);
        assert_eq!(nav_id(Destination::Surface(Surface::Search)), None);
        // Settings has no rail gear, matching native; its
        // doors are the kebab row, the account menu and the
        // shortcut.
        assert_eq!(nav_id(Destination::Surface(Surface::Settings)), None);
        let rail: Vec<&str> = NAV_ITEMS.iter().map(|item| item.label(Locale::En)).collect();
        assert_eq!(rail, ["Chats", "Calls", "Updates", "Channels", "Communities", "Meta AI"]);
        let lower: Vec<&str> = RAIL_LOWER.iter().map(|item| item.label(Locale::En)).collect();
        assert_eq!(lower, ["Update", "Bug center"]);
        // The rail icons are the facade's native rail set, in
        // the same order, lower set included.
        let icons: Vec<Icon> =
            NAV_ITEMS.iter().chain(RAIL_LOWER.iter()).map(|item| item.icon).collect();
        assert_eq!(icons, icons::RAIL_ICONS);
    }

    #[test]
    fn focus_registry_traps_on_dialog_and_walks_the_rail() {
        let mut registry = FocusRegistry::new();
        for entry in focus_entries(
            Destination::Chats,
            LayoutMode::TwoPane,
            MobilePage::Panel,
            true,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ) {
            registry.register(entry).expect("valid focus entry");
        }
        assert_eq!(registry.first().map(|e| e.id.as_str()), Some("nav-chats"));
        assert_eq!(registry.next(Some("nav-chats")).map(|e| e.id.as_str()), Some("nav-calls"));
        // The walk runs the whole painted rail: top set,
        // lower set, profile avatar last.
        assert_eq!(registry.next(Some("nav-meta-ai")).map(|e| e.id.as_str()), Some("nav-update"));
        assert_eq!(
            registry.next(Some("nav-bug-center")).map(|e| e.id.as_str()),
            Some("nav-profile")
        );
        let mut trapped = FocusRegistry::new();
        for entry in focus_entries(
            Destination::Chats,
            LayoutMode::TwoPane,
            MobilePage::Panel,
            true,
            Locale::En,
            true,
            false,
            false,
            false,
            false,
            false,
            None,
        ) {
            trapped.register(entry).expect("valid focus entry");
        }
        assert!(trapped.is_trapped());
        assert_eq!(trapped.ordered_ids(), ["shell-dialog"]);
    }

    #[test]
    fn deep_destinations_have_panel_stops_and_no_fake_rail_stop() {
        // New chat is reached from the list, not the rail.
        assert_eq!(nav_id(Destination::NewChat), None);
        for (destination, panel) in [
            (Destination::Surface(Surface::Status), "status-panel"),
            (Destination::Surface(Surface::Channels), "channels-panel"),
            (Destination::Surface(Surface::Communities), "communities-panel"),
            (Destination::Surface(Surface::Calls), "calls-panel"),
            (Destination::Surface(Surface::Search), "search-panel"),
            (Destination::NewChat, "new-chat-panel"),
        ] {
            let entries = focus_entries(
                destination,
                LayoutMode::TwoPane,
                MobilePage::Panel,
                true,
                Locale::En,
                false,
                false,
                false,
                false,
                false,
                false,
                None,
            );
            assert!(entries.iter().any(|entry| entry.id == panel), "{panel} focus stop stands");
        }
    }

    #[test]
    fn snapshot_clock_and_echoed_ids_map_one_to_one() {
        assert_eq!(snapshot_unix(90), 5_400);
        assert_eq!(parse_chat_id("7"), Some(ChatId(7)));
        assert_eq!(parse_chat_id("community-1-announcement"), None);
        assert_eq!(parse_chat_id(""), None);
    }

    #[test]
    fn two_pane_panel_stays_at_the_fixed_native_width() {
        // Desktop and wide windows: 440 exactly, no share growth.
        assert_eq!(two_pane_panel_width(1440.0), 440.0);
        assert_eq!(two_pane_panel_width(1920.0), 440.0);
        assert_eq!(two_pane_panel_width(2560.0), 440.0);
        // Narrow two-pane still yields so the conversation
        // keeps its 440 floor beside the 64 rail.
        assert_eq!(two_pane_panel_width(900.0), 396.0);
        assert_eq!(conversation_zone_width(900.0, LayoutMode::TwoPane), 440.0);
        // The zone the drawer measures is the painted remainder.
        assert_eq!(conversation_zone_width(1920.0, LayoutMode::TwoPane), 1416.0);
        assert_eq!(conversation_zone_width(480.0, LayoutMode::SinglePane), 416.0);
        assert_eq!(conversation_zone_width(405.0, LayoutMode::Portrait), 405.0);
        assert_eq!(conversation_zone_width(f32::NAN, LayoutMode::TwoPane), 0.0);
    }

    #[test]
    fn panel_paint_width_follows_the_surface() {
        // Portrait phone: the panel is the whole 405 page,
        // so the chat list measure yields under 440 and the
        // new-chat disc stands inside the right edge.
        assert_eq!(panel_paint_width(None, LayoutMode::Portrait, 405.0), 405.0);
        assert_eq!(panel_paint_width(None, LayoutMode::SinglePane, 480.0), 416.0);
        assert_eq!(panel_paint_width(Some(396.0), LayoutMode::TwoPane, 900.0), 396.0);
        assert_eq!(panel_paint_width(Some(440.0), LayoutMode::TwoPane, 1440.0), 440.0);
        assert_eq!(panel_paint_width(None, LayoutMode::Portrait, f32::NAN), 0.0);
    }

    #[test]
    fn focus_stops_match_the_painted_layout() {
        let ids = |entries: Vec<FocusEntry>| {
            entries.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>()
        };
        // Portrait: bottom-bar tabs, no rail stops, and no
        // conversation stops while the panel page stands.
        let portrait = ids(focus_entries(
            Destination::Chats,
            LayoutMode::Portrait,
            MobilePage::Panel,
            true,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ));
        assert_eq!(
            portrait,
            ["nav-chats", "nav-status", "nav-communities", "nav-calls", "chat-list"]
        );
        // No chat open: no conversation or composer stop.
        let idle = ids(focus_entries(
            Destination::Chats,
            LayoutMode::TwoPane,
            MobilePage::Panel,
            false,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ));
        assert!(!idle.iter().any(|id| id == "conversation" || id == "composer"));
        // Connect stands whole-window: only its own stop.
        let connect = ids(focus_entries(
            Destination::Connect,
            LayoutMode::TwoPane,
            MobilePage::Panel,
            true,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ));
        assert_eq!(connect, ["connect-screen"]);
        // A full-screen drawer replaces both single-pane pages.
        let drawer = ids(focus_entries(
            Destination::Chats,
            LayoutMode::SinglePane,
            MobilePage::Conversation,
            true,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            true,
            None,
        ));
        assert!(drawer.iter().any(|id| id == "info-drawer"));
        assert!(!drawer.iter().any(|id| id == "composer" || id == "chat-list"));
    }

    #[test]
    fn dialog_close_hands_focus_back_to_the_opener() {
        // The stop recorded at open wins over the dead
        // dialog stop, on every close path that runs the
        // one helper.
        assert_eq!(
            restored_focus(Some("chat-list".to_owned()), Some("shell-dialog".to_owned())),
            Some("chat-list".to_owned())
        );
        assert_eq!(
            restored_focus(
                Some(chat_list::FOCUS_KEBAB.to_owned()),
                Some("shell-dialog".to_owned())
            ),
            Some(chat_list::FOCUS_KEBAB.to_owned())
        );
        // Nothing recorded: the standing stop stands,
        // never nothing while a stop exists.
        assert_eq!(
            restored_focus(None, Some("chat-list".to_owned())),
            Some("chat-list".to_owned())
        );
        assert_eq!(restored_focus(None, None), None);
    }

    #[test]
    fn stale_row_menu_closes_when_its_chat_leaves() {
        let visible = [ChatId(1), ChatId(2)];
        assert!(!stale_row_menu(Some(MenuKind::RowChat(ChatId(1))), &visible));
        assert!(stale_row_menu(Some(MenuKind::RowChat(ChatId(9))), &visible));
        assert!(stale_row_menu(Some(MenuKind::RowLabels(ChatId(9))), &visible));
        assert!(!stale_row_menu(Some(MenuKind::ListKebab), &visible));
        assert!(!stale_row_menu(None, &visible));
        assert!(stale_row_menu(Some(MenuKind::RowChat(ChatId(1))), &[]));
    }

    /// Every overlay in the full enumeration, one
    /// standing at a time: the single list the control,
    /// walk and Escape gates are each checked against,
    /// so a new overlay field joins every gate's test
    /// by joining this list once.
    fn every_chat_list_overlay() -> [ChatListOverlay; 12] {
        [
            ChatListOverlay { attach: true, ..Default::default() },
            ChatListOverlay { gallery_viewer: true, ..Default::default() },
            ChatListOverlay { media_picker: true, ..Default::default() },
            ChatListOverlay { camera: true, ..Default::default() },
            ChatListOverlay { account_menu: true, ..Default::default() },
            ChatListOverlay { bug_center: true, ..Default::default() },
            ChatListOverlay { update_dialog: true, ..Default::default() },
            ChatListOverlay { emoji_panel: true, ..Default::default() },
            ChatListOverlay { active_call: true, ..Default::default() },
            ChatListOverlay { status_overlay: true, ..Default::default() },
            ChatListOverlay { about_dialog: true, ..Default::default() },
            ChatListOverlay { channels_sheet: true, ..Default::default() },
        ]
    }

    #[test]
    fn chat_list_controls_stay_shut_behind_every_overlay() {
        // No overlay: the kebab and selection bar
        // answer Enter and Space on their focus stops.
        assert!(!ChatListOverlay::default().blocks_controls());
        // Each overlay the Chats destination can carry
        // owns the keys while it stands, so a bulk
        // pick never fires behind the gallery viewer,
        // the attach menu or any picker, menu or
        // dialog over the list.
        for overlay in every_chat_list_overlay() {
            assert!(overlay.blocks_controls(), "{overlay:?} must block the controls");
        }
    }

    #[test]
    fn chat_list_controls_answer_only_while_the_panel_paints() {
        use LayoutMode::{Portrait, SinglePane, TwoPane};
        use MobilePage::{Conversation, Panel};
        // Two-pane paints the panel beside the
        // conversation and beside the drawer alike.
        assert!(chat_list_panel_painted(TwoPane, Conversation, false, true));
        assert!(chat_list_panel_painted(TwoPane, Panel, true, true));
        // Single-pane paints it only on the panel page,
        // and a full-screen drawer over an open chat
        // replaces it; a drawer with no chat open stands
        // over nothing, the registry's own rule.
        assert!(chat_list_panel_painted(SinglePane, Panel, false, true));
        assert!(!chat_list_panel_painted(SinglePane, Conversation, false, true));
        assert!(!chat_list_panel_painted(Portrait, Panel, true, true));
        assert!(chat_list_panel_painted(SinglePane, Panel, true, false));
        assert!(!chat_list_panel_painted(Portrait, Conversation, false, false));
        // The kebab stop answers nothing in Archived,
        // whose header paints the back chevron; the
        // selection bar answers there as painted.
        assert!(!chat_list_control_answers(ChatListAction::OpenMenu, true));
        assert!(chat_list_control_answers(ChatListAction::OpenMenu, false));
        assert!(chat_list_control_answers(ChatListAction::SelectionClose, true));
    }

    #[test]
    fn chat_list_walk_stays_shut_behind_every_overlay() {
        // Painted panel, no overlay: the walk answers
        // its arrows, Home, End, Page, Enter, Space,
        // Menu and Shift+F10 keys, and Down out of the
        // search pill.
        assert!(chat_list_keyboard_answers(true, ChatListOverlay::default()));
        // Every overlay that shuts the header and
        // selection-bar controls shuts the walk too,
        // not just the attach menu and gallery viewer
        // it used to name: a standing chat-list focus
        // stop walks, opens, toggles and menus nothing
        // behind a picker, menu or dialog.
        for overlay in every_chat_list_overlay() {
            assert!(!chat_list_keyboard_answers(true, overlay), "{overlay:?} must shut the walk");
        }
        // Off the painted panel the walk answers
        // nothing either, overlay or not: the standing
        // stop on the single-pane conversation page or
        // behind a full-screen drawer is stale.
        assert!(!chat_list_keyboard_answers(false, ChatListOverlay::default()));
    }

    #[test]
    fn escape_peels_every_overlay_before_the_selection() {
        // A standing selection with nothing over it:
        // Escape releases the picks.
        assert!(selection_escape_answers(true, ChatListOverlay::default()));
        // Each overlay in the full enumeration holds
        // the picks until it peels: the update dialog
        // and the channels sheet close on Escape
        // wherever they rode to, a live call holds
        // the press without ending, and the attach
        // menu's and gallery viewer's own Escape keys
        // close the overlay, never the selection
        // behind it.
        for overlay in every_chat_list_overlay() {
            assert!(
                !selection_escape_answers(true, overlay),
                "{overlay:?} must peel before the selection"
            );
        }
        // No selection standing: nothing to release,
        // overlay or not.
        assert!(!selection_escape_answers(false, ChatListOverlay::default()));
    }

    #[test]
    fn escape_peels_the_deferred_stack_in_paint_order() {
        use EscapeLayer::*;
        let layer = |stack: EscapeStack| escape_layer(stack);
        // Nothing standing: Escape reaches the body
        // layers.
        assert_eq!(layer(EscapeStack::default()), None);
        // A finished download raises the update dialog
        // over a standing row menu without closing it:
        // the dialog paints at priority 3 over the
        // menu at priority 2, so it peels first and
        // the covered menu stands for the next press.
        assert_eq!(
            layer(EscapeStack { menu: true, update_dialog: true, ..Default::default() }),
            Some(UpdateDialog)
        );
        // An incoming call raises its stage over a
        // standing menu, attach menu or emoji panel
        // the same way: the stage holds the press
        // before any of them peels behind it.
        for covered in [
            EscapeStack { menu: true, ..Default::default() },
            EscapeStack { attach_menu: true, ..Default::default() },
            EscapeStack { emoji_panel: true, ..Default::default() },
            EscapeStack { channels_emoji: true, ..Default::default() },
        ] {
            assert_eq!(
                layer(EscapeStack { active_call: true, ..covered }),
                Some(ActiveCall),
                "{covered:?} must not peel behind the call stage"
            );
        }
        // Priority 3 peels in reverse child order: the
        // about dialog over the reaction picker, choice
        // and dialog it paints after, and the dialog
        // over the update, bug, camera and media layers
        // painted before it.
        assert_eq!(
            layer(EscapeStack {
                about_dialog: true,
                reaction_picker: true,
                msg_choice: true,
                dialog: true,
                ..Default::default()
            }),
            Some(AboutDialog)
        );
        assert_eq!(
            layer(EscapeStack {
                reaction_picker: true,
                msg_choice: true,
                dialog: true,
                ..Default::default()
            }),
            Some(ReactionPicker)
        );
        assert_eq!(
            layer(EscapeStack { msg_choice: true, dialog: true, ..Default::default() }),
            Some(MsgChoice)
        );
        assert_eq!(
            layer(EscapeStack {
                dialog: true,
                update_dialog: true,
                bug_center: true,
                camera: true,
                media_picker: true,
                active_call: true,
                channels_sheet: true,
                status_overlay: true,
                ..Default::default()
            }),
            Some(Dialog)
        );
        // The call stage paints after the channels
        // sheet and status overlay at the same
        // priority, so it holds before either peels;
        // the sheet then peels before the status layer.
        assert_eq!(
            layer(EscapeStack {
                active_call: true,
                channels_sheet: true,
                status_overlay: true,
                ..Default::default()
            }),
            Some(ActiveCall)
        );
        assert_eq!(
            layer(EscapeStack {
                channels_sheet: true,
                status_overlay: true,
                emoji_panel: true,
                ..Default::default()
            }),
            Some(ChannelsSheet)
        );
        // Priority 2 peels in reverse child order, all
        // of it under priority 3 and over the emoji
        // pickers at priority 1.
        assert_eq!(
            layer(EscapeStack {
                menu: true,
                account_menu: true,
                attach_menu: true,
                emoji_panel: true,
                ..Default::default()
            }),
            Some(Menu)
        );
        assert_eq!(
            layer(EscapeStack {
                account_menu: true,
                attach_menu: true,
                emoji_panel: true,
                ..Default::default()
            }),
            Some(AccountMenu)
        );
        assert_eq!(
            layer(EscapeStack { attach_menu: true, emoji_panel: true, ..Default::default() }),
            Some(AttachMenu)
        );
        assert_eq!(
            layer(EscapeStack { channels_emoji: true, emoji_panel: true, ..Default::default() }),
            Some(ChannelsEmoji)
        );
        // The about dialog is the top layer whether or
        // not its save is in flight: `escape` holds
        // the press at a saving dialog instead of
        // falling through to the search, recording,
        // drawer or destination branches behind it,
        // because a standing layer always answers
        // before the body chain runs.
        assert_eq!(
            layer(EscapeStack { about_dialog: true, ..Default::default() }),
            Some(AboutDialog)
        );
    }

    #[test]
    fn text_fields_answer_only_under_their_owning_layer() {
        use EscapeLayer::*;
        let answers = |target, top, about, channels_emoji| {
            text_target_answers(target, top, about, channels_emoji)
        };
        // A body field answers with no layer standing
        // and holds under every one: the chat search
        // under an incoming call or an update dialog
        // takes no typing, Backspace or Enter, so it
        // never edits or prunes the selection behind
        // the backdrop.
        assert!(answers(TextTarget::ChatSearch, None, false, false));
        for top in [ActiveCall, UpdateDialog, StatusOverlay, Menu, EmojiPanel] {
            assert!(
                !answers(TextTarget::ChatSearch, Some(top), false, false),
                "chat search must hold under {top:?}"
            );
        }
        // A layer's own field answers while that layer
        // stands on top and holds under any other: the
        // status reply under its viewer, never under a
        // call covering it, where Enter would send the
        // reply behind the call stage.
        let reply = TextTarget::Status(status::Field::Reply);
        assert!(answers(reply, Some(StatusOverlay), false, false));
        assert!(!answers(reply, Some(ActiveCall), false, false));
        assert!(!answers(reply, None, false, false));
        assert!(answers(TextTarget::BugSearch, Some(BugCenter), false, false));
        assert!(!answers(TextTarget::BugSearch, Some(UpdateDialog), false, false));
        let poll = TextTarget::Media(media::FieldId::PollQuestion);
        assert!(answers(poll, Some(MediaPicker), false, false));
        assert!(!answers(poll, Some(ActiveCall), false, false));
        assert!(answers(TextTarget::LocationSearch, Some(MediaPicker), false, false));
        // The emoji picker's search belongs to whichever
        // picker paints it.
        assert!(answers(TextTarget::PickerSearch, Some(EmojiPanel), false, false));
        assert!(answers(TextTarget::PickerSearch, Some(ChannelsEmoji), false, true));
        assert!(!answers(TextTarget::PickerSearch, Some(ChannelsEmoji), false, false));
        // The about thought belongs to its dialog only
        // while the dialog stands; inline on the profile
        // page it is a body field.
        let about = TextTarget::Profile(settings_deep::ProfileField::About);
        assert!(answers(about, Some(AboutDialog), true, false));
        assert!(!answers(about, Some(ActiveCall), true, false));
        assert!(answers(about, None, false, false));
        assert!(!answers(about, Some(AboutDialog), false, false));
        // The staged caption is a body field, and no
        // target answers nothing.
        let caption = TextTarget::Media(media::FieldId::Caption);
        assert!(answers(caption, None, false, false));
        assert!(!answers(caption, Some(EmojiPanel), false, false));
        assert!(!answers(TextTarget::None, None, false, false));
    }

    #[test]
    fn tab_registry_and_composer_hold_under_covering_layers() {
        use EscapeLayer::*;
        // Tab walks the registry only with no deferred
        // layer standing; the dialog, choice, reaction,
        // menu and attach handlers walk their own rows
        // before the registry is reached.
        assert!(tab_registry_answers(None));
        for top in [
            AboutDialog,
            ReactionPicker,
            MsgChoice,
            Dialog,
            UpdateDialog,
            BugCenter,
            Camera,
            MediaPicker,
            ActiveCall,
            ChannelsSheet,
            StatusOverlay,
            Menu,
            AccountMenu,
            AttachMenu,
            ChannelsEmoji,
            EmojiPanel,
        ] {
            assert!(!tab_registry_answers(Some(top)), "tab must hold under {top:?}");
        }
        // The composer answers uncovered and under its
        // own emoji panel and attach menu, and holds
        // under every other layer, a call stage or an
        // update dialog raised over its focus included.
        assert!(!composer_covered(None));
        assert!(!composer_covered(Some(EmojiPanel)));
        assert!(!composer_covered(Some(AttachMenu)));
        for top in [
            AboutDialog,
            ReactionPicker,
            MsgChoice,
            Dialog,
            UpdateDialog,
            BugCenter,
            Camera,
            MediaPicker,
            ActiveCall,
            ChannelsSheet,
            StatusOverlay,
            Menu,
            AccountMenu,
            ChannelsEmoji,
        ] {
            assert!(composer_covered(Some(top)), "composer must hold under {top:?}");
        }
        // Any standing gate covers it too, the folder
        // gate replacing the whole window exactly as
        // the app gate does; no gate and no layer, or
        // only its own popovers, leaves it answering.
        assert!(composer_holds(None, true));
        assert!(composer_holds(Some(EmojiPanel), true));
        assert!(!composer_holds(None, false));
        assert!(!composer_holds(Some(AttachMenu), false));
    }

    #[test]
    fn menu_presses_answer_every_button() {
        // Outside dismisses and inside swallows, for
        // left, right and middle alike.
        assert_eq!(
            MENU_PRESS_BUTTONS,
            [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
        );
    }

    #[test]
    fn chat_list_controls_tab_before_the_row_list() {
        let ids = |entries: Vec<FocusEntry>| {
            entries.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>()
        };
        let controls = |archived, selection_count| {
            Some(ChatListControls {
                archived,
                selection_count,
                all_archived: false,
                delete_armed: false,
            })
        };
        let entries = |chat_controls| {
            ids(focus_entries(
                Destination::Chats,
                LayoutMode::TwoPane,
                MobilePage::Panel,
                false,
                Locale::En,
                false,
                false,
                false,
                false,
                false,
                false,
                chat_controls,
            ))
        };
        // The kebab alone stands before the list.
        let plain = entries(controls(false, None));
        let kebab = plain.iter().position(|id| id == chat_list::FOCUS_KEBAB).unwrap();
        let list = plain.iter().position(|id| id == "chat-list").unwrap();
        assert!(kebab < list);
        assert!(!plain.iter().any(|id| id == chat_list::FOCUS_SELECTION_CLOSE));
        // Select chats with picks: close and the four
        // bulk buttons tab in painted order before the
        // list, so the mode runs keyboard-only.
        let selecting = entries(controls(false, Some(2)));
        let bar: Vec<&str> = selecting
            .iter()
            .map(String::as_str)
            .filter(|id| id.starts_with("chat-list-selection"))
            .collect();
        assert_eq!(
            bar,
            [
                chat_list::FOCUS_SELECTION_CLOSE,
                chat_list::FOCUS_SELECTION_ARCHIVE,
                chat_list::FOCUS_SELECTION_MUTE,
                chat_list::FOCUS_SELECTION_READ,
                chat_list::FOCUS_SELECTION_DELETE,
            ]
        );
        // Nothing picked: only the close stands, as
        // painted. Archived: no kebab, the back chevron
        // stands instead.
        let empty = entries(controls(false, Some(0)));
        assert!(empty.iter().any(|id| id == chat_list::FOCUS_SELECTION_CLOSE));
        assert!(!empty.iter().any(|id| id == chat_list::FOCUS_SELECTION_DELETE));
        let archived = entries(controls(true, None));
        assert!(!archived.iter().any(|id| id == chat_list::FOCUS_KEBAB));
    }

    #[test]
    fn bottom_bar_is_the_native_four() {
        let bottom: Vec<&str> = bottom_items().iter().map(|item| item.label(Locale::En)).collect();
        // The phone order, exactly four tabs; Settings is
        // not a tab and Meta AI stays on the rail.
        assert_eq!(bottom, ["Chats", "Updates", "Communities", "Calls"]);
    }

    #[test]
    fn update_offer_only_when_the_release_is_newer() {
        let release = |tag: &str| core::update::ReleaseInfo {
            tag: tag.to_owned(),
            version: core::update::Version::parse(tag).unwrap(),
            name: String::new(),
            notes: String::new(),
            assets: Vec::new(),
        };
        assert_eq!(
            crate::update::offered_version(&release("v0.3.0"), "0.2.0").as_deref(),
            Some("0.3.0")
        );
        assert_eq!(crate::update::offered_version(&release("v0.2.0"), "0.2.0"), None);
        assert_eq!(crate::update::offered_version(&release("v0.1.9"), "0.2.0"), None);
        // An unparseable own version offers nothing.
        assert_eq!(crate::update::offered_version(&release("v9.9.9"), "not-a-version"), None);
        assert!(crate::update::release_page_url().contains("/releases/latest"));
    }

    #[test]
    fn meta_ai_stop_opens_the_roster_bot_and_no_ops_without_one() {
        let model = DemoModel::demo();
        let bot = meta_ai_chat_id(model.chats()).expect("demo roster carries the bot");
        assert!(model.chat(bot).is_some_and(|chat| chat.meta_ai));
        // A roster with no bot chat: no id, so the click is
        // a no-op and no chat is invented.
        let plain: Vec<_> = model.chats().iter().filter(|chat| !chat.meta_ai).cloned().collect();
        assert_eq!(meta_ai_chat_id(&plain), None);
        assert_eq!(meta_ai_chat_id(&[]), None);
        // Selected only while the bot chat stands open on
        // the chats destination.
        assert!(meta_ai_selected(Destination::Chats, Some(bot), Some(bot)));
        assert!(!meta_ai_selected(Destination::Chats, Some(ChatId(1)), Some(bot)));
        assert!(!meta_ai_selected(Destination::Chats, None, Some(bot)));
        assert!(!meta_ai_selected(Destination::Surface(Surface::Calls), Some(bot), Some(bot)));
        assert!(!meta_ai_selected(Destination::Chats, Some(bot), None));
    }

    #[test]
    fn nav_markers_follow_the_native_badge_language() {
        let chats = NavTarget::Destination(Destination::Chats);
        let updates = NavTarget::Destination(Destination::Surface(Surface::Status));
        let calls = NavTarget::Destination(Destination::Surface(Surface::Calls));
        // Chats: the unread count pill, bare at zero.
        assert_eq!(nav_marker(chats, false, 3, 0, 0, 0, false), NavMarker::Count(3));
        assert_eq!(nav_marker(chats, false, 0, 0, 0, 0, false), NavMarker::None);
        // Updates: the dot, never a count; the bottom tab's
        // dot also answers for unread channels, the rail's
        // does not.
        assert_eq!(nav_marker(updates, false, 0, 2, 0, 0, false), NavMarker::Dot);
        assert_eq!(nav_marker(updates, false, 0, 0, 5, 0, false), NavMarker::None);
        assert_eq!(nav_marker(updates, true, 0, 0, 5, 0, false), NavMarker::Dot);
        // Calls, Channels, Communities and Meta AI are bare
        // on the rail whatever stands behind them.
        assert_eq!(nav_marker(calls, false, 9, 9, 9, 9, true), NavMarker::None);
        assert_eq!(nav_marker(NavTarget::MetaAi, false, 9, 9, 9, 9, true), NavMarker::None);
        // The lower set: standing dots only.
        assert_eq!(nav_marker(NavTarget::Update, false, 0, 0, 0, 0, true), NavMarker::Dot);
        assert_eq!(nav_marker(NavTarget::Update, false, 0, 0, 0, 0, false), NavMarker::None);
        assert_eq!(nav_marker(NavTarget::BugCenter, false, 0, 0, 0, 1, false), NavMarker::Dot);
        assert_eq!(nav_marker(NavTarget::BugCenter, false, 0, 0, 0, 0, false), NavMarker::None);
    }

    #[test]
    fn picture_preparation_crops_square_and_caps_the_size() {
        let png = |width: u32, height: u32| {
            let img = image::RgbaImage::from_pixel(width, height, image::Rgba([1, 2, 3, 255]));
            let mut out = Vec::new();
            image::ImageEncoder::write_image(
                image::codecs::png::PngEncoder::new(&mut out),
                img.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
            out
        };
        let jpeg = prepare_picture_jpeg(&png(900, 300)).unwrap();
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (300, 300), "centre square crop");
        let jpeg = prepare_picture_jpeg(&png(900, 900)).unwrap();
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (640, 640), "capped at 640");
        assert!(prepare_picture_jpeg(b"not an image").is_err());
        assert!(prepare_picture_jpeg(&[]).is_err());
    }

    #[test]
    fn rail_disc_lands_on_the_native_values() {
        assert_eq!(rail_disc(Theme::dark()).hex, 0x34_3535);
        assert_eq!(rail_disc(Theme::light()).hex, 0xef_edea);
    }
    #[test]
    fn local_gif_scan_reads_only_looping_files() {
        let root = std::env::temp_dir().join(format!("whatnext-gpui-gifs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("saved")).unwrap();
        std::fs::write(root.join("loop.gif"), b"GIF89a").unwrap();
        std::fs::write(root.join("clip.mp4"), b"clip").unwrap();
        std::fs::write(root.join("still.png"), b"still").unwrap();
        std::fs::write(root.join("saved").join("deep.webm"), b"deep").unwrap();
        let loop_id = media::local_media_id(&root.join("loop.gif"));
        let (items, files) = scan_local_gifs(&root, &[loop_id]);
        let labels: Vec<&str> = items.iter().map(|gif| gif.label.as_str()).collect();
        assert_eq!(items.len(), 3, "png never scans: {labels:?}");
        assert!(labels.contains(&"loop") && labels.contains(&"clip") && labels.contains(&"deep"));
        let looped = items.iter().find(|gif| gif.id == loop_id).unwrap();
        assert!(looped.recent && looped.thumb.is_some());
        let clip = items.iter().find(|gif| gif.label == "clip").unwrap();
        assert!(clip.thumb.is_none(), "no poster is invented for a clip");
        assert_eq!(files.len(), 3);
        let (empty, _) = scan_local_gifs(&root.join("missing"), &[]);
        assert!(empty.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn gif_duration_sums_frame_delays() {
        let root =
            std::env::temp_dir().join(format!("whatnext-gpui-gif-duration-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("two.gif");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            for _ in 0..2 {
                let frame = image::Frame::from_parts(
                    image::RgbaImage::new(2, 2),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(600, 1),
                );
                encoder.encode_frame(frame).unwrap();
            }
        }
        assert_eq!(gif_duration_secs(&path), 1);
        assert_eq!(gif_duration_secs(&root.join("missing.gif")), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn yuyv_converts_and_rejects_degenerate_frames() {
        let black = yuyv_to_rgba(&[16, 128, 16, 128, 16, 128, 16, 128], 2, 2).unwrap();
        assert_eq!(black, [0, 0, 0, 255].repeat(4));
        let white = yuyv_to_rgba(&[235, 128, 235, 128, 235, 128, 235, 128], 2, 2).unwrap();
        assert_eq!(white, [255, 255, 255, 255].repeat(4));
        assert!(yuyv_to_rgba(&[0u8; 4], 2, 2).is_none());
        assert!(yuyv_to_rgba(&[0u8; 6], 3, 1).is_none());
        assert!(yuyv_to_rgba(&[], 0, 0).is_none());
    }
}
