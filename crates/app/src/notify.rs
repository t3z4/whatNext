//! Native desktop notifications for incoming messages.
//!
//! The decision half is pure and unit-tested: it reads the
//! existing Settings > Notifications toggles (messages, groups,
//! sound, preview), the per-chat mute flag, the blocked state
//! of the chat or sender, and whether the user
//! is already looking at the chat in a focused window. Two gates
//! keep the past quiet: messages stamped before the current
//! connection came up are history and never queue at all (the
//! gate itself lives here, the queueing call site in live.rs),
//! and whatever survives a drain is coalesced to at most one
//! popup per chat plus a hard cap. A chat that stays archived
//! (the keep-archived rule) never pops up either, matching
//! WhatsApp's own rule for archived chats; the one exception
//! WhatsApp keeps, a group message that mentions the account
//! holder, still notifies. The firing half hands popups
//! to a single worker thread (notify-rust) over a bounded
//! channel; a missing notification daemon or a headless session
//! makes it a silent no-op, never an error the user sees.

use core::model::ChatKind;
use eframe::egui;

use crate::state::App;

/// One pending notification request, queued by the message-upsert
/// path for genuinely new incoming messages only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotifyRequest {
    /// App chat id the message landed in.
    pub chat_id: u64,
    /// Chat title for the notification heading.
    pub title: String,
    /// Chat kind, for the messages/groups toggle split.
    pub kind: ChatKind,
    /// Whether the chat is muted (per-chat silent mode).
    pub muted: bool,
    /// Whether the sender is blocked: the chat itself for a
    /// direct chat with a blocked contact, or the message's
    /// sender inside a group. The server stops delivering a
    /// blocked contact's messages, but anything already in
    /// flight or synced can still land here, and it must not
    /// pop up.
    pub blocked: bool,
    /// Sender display name for group messages, when known.
    pub sender: Option<String>,
    /// Message body (used only when the preview toggle is on).
    pub body: String,
    /// Whether the chat is locked: a locked chat's popup
    /// carries no title, sender or text at all, whatever the
    /// preview toggle says. The chat's existence behind the
    /// lock code is itself protected content.
    pub locked: bool,
    /// Whether the chat is archived at queue time. The
    /// keep-archived rule runs before queueing, so a chat the
    /// arrival itself unarchived (keep-archived off) is not
    /// archived here and notifies normally; only a chat that
    /// stays archived is silenced, per WhatsApp's rule that
    /// archived chats do not notify.
    pub archived: bool,
    /// Whether the message mentions the account holder (the
    /// wire's mentioned JIDs against the account's own JIDs).
    /// WhatsApp's one exception to the archived silence: a
    /// mention in an archived group still notifies.
    pub mentions_me: bool,
}

/// The user's notification settings, copied out of App state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotifySettings {
    pub messages: bool,
    pub groups: bool,
    pub status: bool,
    pub calls: bool,
    pub sound: bool,
    pub preview: bool,
}

/// Decides whether a queued request becomes an OS notification.
/// `looking_at_it` is true when the chat is open in a focused
/// window, in which case a desktop popup would be noise.
pub(crate) fn should_notify(
    settings: NotifySettings,
    req: &NotifyRequest,
    looking_at_it: bool,
) -> bool {
    if looking_at_it || req.muted || req.blocked {
        return false;
    }
    match req.kind {
        ChatKind::Dm => settings.messages,
        ChatKind::Group | ChatKind::Channel => settings.groups,
    }
}

/// Whether the selected conversation is the surface the user
/// is actually looking at: the window holds focus, the screen
/// is one that draws the conversation beside its panel, a
/// conversation is open (in two-pane mode the placeholder, not
/// the selected chat, fills the column until one is opened),
/// and no community home covers it (in single-pane mode the
/// home takes the whole width; in two-pane mode the
/// conversation stays beside it). Focus alone is not looking:
/// a focused Settings page, Updates page, or chat list with no
/// conversation open must not swallow the selected chat's
/// popup.
pub(crate) fn conversation_on_screen(
    focused: bool,
    list_screen: bool,
    conversation_open: bool,
    community_home_covers: bool,
) -> bool {
    focused && list_screen && conversation_open && !community_home_covers
}

/// Whether an incoming call earns an OS popup: the Calls
/// toggle gates it (not the message/group toggles), with the
/// same mute, block and focus suppression messages get.
pub(crate) fn should_notify_call(
    settings: NotifySettings,
    muted: bool,
    blocked: bool,
    focused: bool,
) -> bool {
    settings.calls && !muted && !blocked && !focused
}

/// Whether a new status post earns an OS popup: the Status
/// toggle gates it; a blocked author's post never pops up,
/// and the user's own post is not news.
pub(crate) fn should_notify_status(settings: NotifySettings, from_me: bool, blocked: bool) -> bool {
    settings.status && !from_me && !blocked
}

/// Composes the (summary, body) pair for the OS notification,
/// honoring the preview toggle: off means the message text never
/// leaves the app.
/// Longest preview an OS popup carries, in characters. The
/// popup is a glance, not a reading surface: past this the
/// text is cut with an ellipsis instead of handing the
/// desktop daemon an unbounded body (a pasted document could
/// otherwise ride into the notification history whole).
pub(crate) const PREVIEW_MAX_CHARS: usize = 140;

/// The popup-ready form of a message or status body: runs of
/// whitespace (newlines included) collapse to single spaces,
/// so a multi-line message reads as one preview line, and
/// the result is capped at [`PREVIEW_MAX_CHARS`]. `None`
/// when nothing printable remains, so callers fall back to
/// their generic body instead of showing a blank popup.
pub(crate) fn preview_text(body: &str) -> Option<String> {
    // Bidi overrides and other format controls are dropped:
    // a crafted body must not reorder the popup text around
    // itself. Zero-width joiners stay, emoji sequences need
    // them.
    let cleaned: String = body
        .chars()
        .filter(|c| {
            !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
                && (!c.is_control() || c.is_whitespace())
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    if collapsed.chars().count() > PREVIEW_MAX_CHARS {
        let cut: String = collapsed.chars().take(PREVIEW_MAX_CHARS - 1).collect();
        Some(format!("{}\u{2026}", cut.trim_end()))
    } else {
        Some(collapsed)
    }
}

pub(crate) fn compose(settings: NotifySettings, req: &NotifyRequest) -> (String, String) {
    if req.locked {
        // A locked chat notifies without identifying itself:
        // the app name and the plain body, nothing else.
        return ("whatNext".to_owned(), crate::i18n::t("notice.new_message"));
    }
    let title = req.title.trim();
    let summary = match (&req.sender, req.kind) {
        (Some(sender), ChatKind::Group) if !sender.trim().is_empty() && !title.is_empty() => {
            crate::i18n::tf2("notice.group_sender", ("sender", sender.trim()), ("title", title))
        }
        _ if !title.is_empty() => title.to_owned(),
        // A chat whose title has not resolved yet still gets
        // a named popup, never a blank summary.
        _ => "whatNext".to_owned(),
    };
    let body = if settings.preview {
        preview_text(&req.body).unwrap_or_else(|| crate::i18n::t("notice.new_message"))
    } else {
        crate::i18n::t("notice.new_message")
    };
    (summary, body)
}

/// Whether a message counts as history for notification
/// purposes: it was stamped before the current connection came
/// up (`connected_at`, unix seconds), so it reached this client
/// as first-sync or offline catch-up rather than live. Nothing
/// is live before the first connect completes, so a missing
/// stamp counts as history too. A live message that merely
/// arrives while a backlog drains carries a current stamp and
/// is NOT history: the gate reads the message's own clock, not
/// the queue's depth.
pub(crate) fn is_history(message_ts: i64, connected_at: Option<i64>) -> bool {
    match connected_at {
        Some(connected) => message_ts < connected,
        None => true,
    }
}

/// Most popups one drain may fire. Per-chat coalescing already
/// keeps the count at one per chat; this cap bounds even the
/// pathological case of many chats landing in the same frame,
/// folding the overflow into a single combined summary.
pub(crate) const MAX_POPUPS_PER_DRAIN: usize = 3;

/// Turns a drained request queue into the popups to fire:
/// settings filtering first (a muted, toggled-off or
/// still-archived chat never contributes, not even to a
/// count), then one popup per chat
/// in first-appearance order, a per-chat count summary when
/// several of its messages landed together, and one combined
/// summary for whatever exceeds [`MAX_POPUPS_PER_DRAIN`].
pub(crate) fn plan_popups(
    settings: NotifySettings,
    requests: &[NotifyRequest],
    looking_at: Option<u64>,
) -> Vec<(String, String)> {
    let mut groups: Vec<(&NotifyRequest, usize)> = Vec::new();
    for req in requests {
        // WhatsApp's archived rule, applied to messages only:
        // a chat that stays archived never pops up, and its
        // messages do not even contribute to a count, unless
        // the message mentions the account holder. Calls do
        // not pass through here; archive organizes the list,
        // it does not silence ringing (mute and block do).
        if req.archived && !req.mentions_me {
            continue;
        }
        if !should_notify(settings, req, looking_at == Some(req.chat_id)) {
            continue;
        }
        match groups.iter_mut().find(|(rep, _)| rep.chat_id == req.chat_id) {
            Some((_, count)) => *count += 1,
            None => groups.push((req, 1)),
        }
    }
    let (head, tail) = if groups.len() > MAX_POPUPS_PER_DRAIN {
        groups.split_at(MAX_POPUPS_PER_DRAIN - 1)
    } else {
        (&groups[..], &groups[..0])
    };
    let mut popups: Vec<(String, String)> =
        head.iter().map(|(rep, count)| popup_for(settings, rep, *count)).collect();
    if !tail.is_empty() {
        let messages: usize = tail.iter().map(|(_, count)| count).sum();
        popups.push(("whatNext".to_owned(), overflow_summary(messages, tail.len())));
    }
    popups
}

/// The coalesced count line, singular and plural forms both
/// localized (Indonesian keeps one form; English needs both).
fn new_messages_summary(count: usize) -> String {
    if count == 1 {
        crate::i18n::t("notice.new_messages_one")
    } else {
        crate::i18n::tf("notice.new_messages", "count", &count.to_string())
    }
}

/// The overflow line for chats folded past the popup cap,
/// with each count's singular/plural form chosen on its own.
fn overflow_summary(messages: usize, chats: usize) -> String {
    match (messages, chats) {
        (1, 1) => crate::i18n::t("notice.new_message_in_one_chat"),
        (1, _) => crate::i18n::tf("notice.new_message_in_chats", "chats", &chats.to_string()),
        (_, 1) => {
            crate::i18n::tf("notice.new_messages_in_one_chat", "messages", &messages.to_string())
        }
        _ => crate::i18n::tf2(
            "notice.new_messages_in_chats",
            ("messages", &messages.to_string()),
            ("chats", &chats.to_string()),
        ),
    }
}

/// The popup for one chat's surviving requests: the composed
/// single-message notification when there is one, a count
/// summary when several landed together. The summary carries
/// no message text, so it is safe with the preview toggle off
/// and on alike.
fn popup_for(settings: NotifySettings, rep: &NotifyRequest, count: usize) -> (String, String) {
    if count == 1 {
        compose(settings, rep)
    } else if rep.locked || rep.title.trim().is_empty() {
        ("whatNext".to_owned(), new_messages_summary(count))
    } else {
        (rep.title.trim().to_owned(), new_messages_summary(count))
    }
}

/// Hands one popup to the single notification worker: a lazily
/// started thread fed by a bounded channel, replacing a fresh
/// thread per popup. Best effort: the drain already coalesces
/// and caps what arrives here, the channel bound is the second
/// line of defence, a full channel drops the popup, and every
/// OS-side failure (no daemon, no session bus, unsupported
/// platform plumbing) is swallowed by design. A worker that
/// died (channel disconnected) is replaced once per call.
pub(crate) fn fire_os_notification(summary: String, body: String, sound: bool) {
    type Popup = (String, String, bool);
    static SENDER: std::sync::OnceLock<
        std::sync::Mutex<Option<std::sync::mpsc::SyncSender<Popup>>>,
    > = std::sync::OnceLock::new();
    let cell = SENDER.get_or_init(|| std::sync::Mutex::new(None));
    let mut slot = cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_none() {
        *slot = Some(spawn_notify_worker());
    }
    let sender = slot.as_ref().expect("the slot was just filled").clone();
    match sender.try_send((summary, body, sound)) {
        Ok(()) => {}
        Err(std::sync::mpsc::TrySendError::Disconnected(popup)) => {
            let replacement = spawn_notify_worker();
            let _ = replacement.try_send(popup);
            *slot = Some(replacement);
        }
        Err(std::sync::mpsc::TrySendError::Full(_)) => {}
    }
}

/// Spawns the notification worker thread and returns its
/// channel. If the OS refuses the thread, the receiver drops
/// with the failed closure and sends against the channel fail
/// disconnected, which the caller treats as best-effort loss.
fn spawn_notify_worker() -> std::sync::mpsc::SyncSender<(String, String, bool)> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<(String, String, bool)>(16);
    std::thread::Builder::new()
        .name("whatNext-notify".to_owned())
        .spawn(move || {
            while let Ok((summary, body, sound)) = rx.recv() {
                let mut n = notify_rust::Notification::new();
                n.appname("whatNext").summary(&summary).body(&body);
                // The popup carries the app mark, not the
                // daemon's generic placeholder: on Linux the
                // themed icon name the desktop integration
                // installs (the same name the tray item and
                // the window app id resolve through). Windows
                // and macOS take the icon from the app
                // registration and bundle instead, so the
                // freedesktop name is set on Linux only.
                #[cfg(target_os = "linux")]
                n.icon("whatNext");
                if sound {
                    n.sound_name("message-new-instant");
                }
                let _ = n.show();
            }
        })
        .ok();
    tx
}

/// Plays the outgoing-message sound: a short synthesized
/// two-tone blip on the default output device, on its own
/// thread. Best effort like the popup worker: no audio
/// device is a silent no-op, never an error.
pub(crate) fn play_outgoing_sound() {
    std::thread::Builder::new()
        .name("whatNext-outgoing-sound".to_owned())
        .spawn(|| {
            use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
            let host = cpal::default_host();
            let Some(device) = host.default_output_device() else { return };
            let Ok(config) = device.default_output_config() else { return };
            let sample_rate = config.sample_rate() as f32;
            let channels = config.channels() as usize;
            let total = (sample_rate * 0.14) as usize;
            let mut frame = 0_usize;
            let stream = device.build_output_stream(
                config.config(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for chunk in data.chunks_mut(channels) {
                        let t = frame as f32 / sample_rate;
                        // Two short notes, the second higher:
                        // the sent-message chirp.
                        let freq = if t < 0.07 { 880.0 } else { 1318.5 };
                        let envelope = (1.0 - frame as f32 / total.max(1) as f32).max(0.0);
                        let sample =
                            (2.0 * std::f32::consts::PI * freq * t).sin() * 0.12 * envelope;
                        for slot in chunk.iter_mut() {
                            *slot = sample;
                        }
                        frame += 1;
                    }
                },
                |_| {},
                None,
            );
            if let Ok(stream) = stream {
                if stream.play().is_ok() {
                    std::thread::sleep(std::time::Duration::from_millis(180));
                }
            }
        })
        .ok();
}

impl App {
    /// The notification settings copied out of App state, the
    /// one construction every firing path shares.
    pub(crate) fn notify_settings(&self) -> NotifySettings {
        NotifySettings {
            messages: self.settings.notify_messages,
            groups: self.settings.notify_groups,
            status: self.settings.notify_status,
            calls: self.settings.notify_calls,
            sound: self.settings.notify_sound,
            preview: self.settings.notify_preview,
        }
    }

    /// Drains queued notification requests (filled by the upsert
    /// path for new incoming messages) and fires the popups the
    /// settings allow, coalesced by [`plan_popups`]: one popup
    /// per chat at most, never a storm. Called per frame with
    /// the egui context so focus can suppress popups for the
    /// chat on screen.
    pub(crate) fn drain_os_notifications(&mut self, ctx: &egui::Context) {
        if self.session.pending_notifications.is_empty() {
            return;
        }
        let settings = self.notify_settings();
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let on_screen = conversation_on_screen(
            focused,
            self.shell.screen.is_list_screen(),
            self.shell.conversation_open,
            self.shell.single_pane && self.panels.open_community.is_some(),
        );
        let looking_at = on_screen.then_some(self.chatlist.selected_chat);
        let queued: Vec<NotifyRequest> = std::mem::take(&mut self.session.pending_notifications);
        let popups = plan_popups(settings, &queued, looking_at);
        for (summary, body) in popups {
            fire_os_notification(summary, body, settings.sound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(kind: ChatKind) -> NotifyRequest {
        NotifyRequest {
            chat_id: 7,
            title: "Ada".to_owned(),
            kind,
            muted: false,
            blocked: false,
            sender: None,
            body: "hello there".to_owned(),
            locked: false,
            archived: false,
            mentions_me: false,
        }
    }

    fn settings() -> NotifySettings {
        NotifySettings {
            messages: true,
            groups: true,
            status: true,
            calls: true,
            sound: true,
            preview: true,
        }
    }

    #[test]
    fn toggles_gate_by_chat_kind() {
        let mut s = settings();
        assert!(should_notify(s, &req(ChatKind::Dm), false));
        s.messages = false;
        assert!(!should_notify(s, &req(ChatKind::Dm), false));
        assert!(should_notify(s, &req(ChatKind::Group), false));
        s.groups = false;
        assert!(!should_notify(s, &req(ChatKind::Group), false));
        assert!(!should_notify(s, &req(ChatKind::Channel), false));
    }

    /// Focus alone is not looking at the selected chat: only
    /// a focused list screen with the conversation open and
    /// uncovered suppresses its popup. A focused Settings or
    /// Updates page, the two-pane placeholder, and a
    /// single-pane community home all leave the popup live.
    #[test]
    fn only_the_open_conversation_on_a_focused_list_screen_suppresses() {
        assert!(conversation_on_screen(true, true, true, false));
        assert!(!conversation_on_screen(false, true, true, false), "blurred window");
        assert!(!conversation_on_screen(true, false, true, false), "Settings or Updates page");
        assert!(!conversation_on_screen(true, true, false, false), "placeholder column");
        assert!(!conversation_on_screen(true, true, true, true), "community home covers it");
    }

    #[test]
    fn call_and_status_toggles_gate_their_own_categories() {
        let mut s = settings();
        assert!(should_notify_call(s, false, false, false));
        s.calls = false;
        assert!(!should_notify_call(s, false, false, false), "calls toggle off silences calls");
        assert!(should_notify(s, &req(ChatKind::Dm), false), "messages unaffected");
        s.calls = true;
        assert!(!should_notify_call(s, true, false, false), "muted chat call stays silent");
        assert!(!should_notify_call(s, false, true, false), "blocked caller stays silent");
        assert!(!should_notify_call(s, false, false, true), "focused window sees the overlay");
        assert!(should_notify_status(s, false, false));
        s.status = false;
        assert!(!should_notify_status(s, false, false), "status toggle off silences status");
        s.status = true;
        assert!(!should_notify_status(s, true, false), "own post is not news");
        assert!(!should_notify_status(s, false, true), "blocked author stays silent");
    }

    #[test]
    fn muted_and_focus_suppress() {
        let mut r = req(ChatKind::Dm);
        r.muted = true;
        assert!(!should_notify(settings(), &r, false), "muted chats stay silent");
        assert!(
            !should_notify(settings(), &req(ChatKind::Dm), true),
            "the chat on screen in a focused window needs no popup"
        );
    }

    #[test]
    fn blocked_sender_suppresses() {
        let mut r = req(ChatKind::Dm);
        r.blocked = true;
        assert!(!should_notify(settings(), &r, false), "a blocked contact never pops up");
        let popups = plan_popups(settings(), std::slice::from_ref(&r), None);
        assert!(popups.is_empty(), "blocked requests do not contribute to counts either");
    }

    #[test]
    fn preview_toggle_controls_the_body() {
        let mut s = settings();
        let (_, body) = compose(s, &req(ChatKind::Dm));
        assert_eq!(body, "hello there");
        s.preview = false;
        let (_, body) = compose(s, &req(ChatKind::Dm));
        assert_eq!(body, "New message", "no message text leaves the app when preview is off");
    }

    #[test]
    fn locked_chat_popup_identifies_nothing() {
        let mut r = req(ChatKind::Dm);
        r.locked = true;
        // Preview on, a sender named, a body present: none of
        // it may reach the popup.
        let (summary, body) = compose(settings(), &r);
        assert_eq!(summary, "whatNext");
        assert_eq!(body, "New message");
        let popups = plan_popups(settings(), &[r.clone(), r], None);
        assert_eq!(
            popups,
            vec![("whatNext".to_owned(), "2 new messages".to_owned())],
            "even the coalesced count popup hides the chat's title"
        );
    }

    #[test]
    fn archived_chat_stays_silent_unless_it_mentions_me() {
        let mut r = req(ChatKind::Dm);
        r.archived = true;
        let popups = plan_popups(settings(), std::slice::from_ref(&r), None);
        assert!(popups.is_empty(), "a chat that stays archived never pops up");
        // A burst in the archived chat contributes nothing,
        // not even to another chat's overflow count.
        let mut other = req(ChatKind::Dm);
        other.chat_id = 8;
        let popups = plan_popups(settings(), &[r.clone(), r.clone(), other], None);
        assert_eq!(popups.len(), 1, "only the unarchived chat pops up: {popups:?}");
        // WhatsApp's exception: a mention of the account
        // holder in an archived group still notifies.
        let mut g = req(ChatKind::Group);
        g.archived = true;
        g.mentions_me = true;
        let popups = plan_popups(settings(), std::slice::from_ref(&g), None);
        assert_eq!(popups.len(), 1, "a mention in an archived group still notifies");
    }

    #[test]
    fn group_summary_names_the_sender() {
        let mut r = req(ChatKind::Group);
        r.title = "Weekend Plans".to_owned();
        r.sender = Some("Mike".to_owned());
        let (summary, _) = compose(settings(), &r);
        assert_eq!(summary, "Mike in Weekend Plans");
    }

    #[test]
    fn history_gate_compares_against_connect_time() {
        assert!(is_history(1_000, Some(2_000)), "stamped before connect: catch-up");
        assert!(!is_history(2_000, Some(2_000)), "stamped at connect: live");
        assert!(!is_history(3_000, Some(2_000)), "stamped after connect: live");
        assert!(is_history(3_000, None), "no connect yet: nothing is live");
    }

    #[test]
    fn single_message_popup_is_the_composed_one() {
        let r = req(ChatKind::Dm);
        let popups = plan_popups(settings(), std::slice::from_ref(&r), None);
        assert_eq!(popups, vec![compose(settings(), &r)], "one live message, one popup, same text");
    }

    #[test]
    fn burst_in_one_chat_coalesces_to_a_count() {
        let reqs: Vec<NotifyRequest> = (0..5)
            .map(|i| {
                let mut r = req(ChatKind::Dm);
                r.body = format!("message {i}");
                r
            })
            .collect();
        let popups = plan_popups(settings(), &reqs, None);
        assert_eq!(popups, vec![("Ada".to_owned(), "5 new messages".to_owned())]);
    }

    #[test]
    fn muted_and_open_chats_never_contribute() {
        let mut muted = req(ChatKind::Dm);
        muted.chat_id = 9;
        muted.muted = true;
        let mut open = req(ChatKind::Dm);
        open.chat_id = 11;
        let popups = plan_popups(settings(), &[muted, open], Some(11));
        assert!(popups.is_empty(), "muted and on-screen chats stay silent, counts included");
    }

    #[test]
    fn many_chats_fold_into_the_cap() {
        let reqs: Vec<NotifyRequest> = (0..6)
            .map(|i| {
                let mut r = req(ChatKind::Dm);
                r.chat_id = 100 + i;
                r.title = format!("Chat {i}");
                r
            })
            .collect();
        let popups = plan_popups(settings(), &reqs, None);
        assert_eq!(popups.len(), MAX_POPUPS_PER_DRAIN, "the cap holds however wide the burst");
        assert_eq!(popups[0].0, "Chat 0", "first chats keep their own popups, in order");
        assert_eq!(popups[1].0, "Chat 1");
        assert_eq!(popups[2].1, "4 new messages in 4 chats", "the overflow folds into one summary");
    }

    #[test]
    fn preview_text_collapses_whitespace_and_caps_length() {
        assert_eq!(preview_text("  hello\n\n  there \t "), Some("hello there".to_owned()));
        assert_eq!(preview_text(" \n\t "), None, "whitespace-only is no preview");
        assert_eq!(
            preview_text("pay \u{202e}txet\u{202c} now"),
            Some("pay txet now".to_owned()),
            "bidi overrides never reach the popup"
        );
        let long = "word ".repeat(80);
        let cut = preview_text(&long).expect("long body previews");
        assert!(cut.chars().count() <= PREVIEW_MAX_CHARS, "capped: {cut}");
        assert!(cut.ends_with('\u{2026}'), "cut is marked: {cut}");
        // Multi-byte text cuts on a character boundary.
        let emoji = "\u{1f600}".repeat(PREVIEW_MAX_CHARS + 10);
        let cut = preview_text(&emoji).expect("emoji body previews");
        assert_eq!(cut.chars().count(), PREVIEW_MAX_CHARS);
    }

    #[test]
    fn blank_title_and_sender_never_make_a_blank_summary() {
        let mut r = req(ChatKind::Group);
        r.title = "  ".to_owned();
        r.sender = Some(" ".to_owned());
        let (summary, _) = compose(settings(), &r);
        assert_eq!(summary, "whatNext");
        r.body = " \n ".to_owned();
        let (_, body) = compose(settings(), &r);
        assert_eq!(body, "New message", "a whitespace body falls back, preview on or not");
    }

    #[test]
    fn group_summary_inserts_placeholder_like_names_verbatim() {
        // A sender literally named "{title}" (and a chat titled
        // "{sender}") must not be substituted a second time:
        // both values land exactly as written.
        let mut r = req(ChatKind::Group);
        r.title = "{sender}".to_owned();
        r.sender = Some("{title}".to_owned());
        let (summary, _) = compose(settings(), &r);
        assert_eq!(summary, "{title} in {sender}");
    }

    #[test]
    fn coalesced_summaries_pick_singular_and_plural_forms() {
        assert_eq!(new_messages_summary(1), "1 new message");
        assert_eq!(new_messages_summary(2), "2 new messages");
        assert_eq!(overflow_summary(1, 1), "1 new message in 1 chat");
        assert_eq!(overflow_summary(1, 3), "1 new message in 3 chats");
        assert_eq!(overflow_summary(3, 1), "3 new messages in 1 chat");
        assert_eq!(overflow_summary(3, 2), "3 new messages in 2 chats");
    }
}
