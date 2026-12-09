//! Composer drafts, parked composers and the standing notice.

use super::*;

/// A cross-message text selection: the anchor and
/// focus as (message id, character index into the message's
/// painted body text). Either direction is stored as made;
/// stream order normalizes it at highlight and copy time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextSelection {
    pub(crate) anchor: (u64, usize),
    pub(crate) focus: (u64, usize),
}

/// One participant picked from the composer's mention chooser:
/// the participant's JID and the body span the pick inserted
/// (`@<user part>`). A pick attaches at send time only while its
/// span still stands in the draft, so editing the span away (or
/// retyping it by hand) drops the mention, matching native
/// behavior where only a picker choice carries metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MentionPick {
    pub(crate) jid: String,
    pub(crate) span: String,
}

/// The send-relevant composer attachments of one chat, parked
/// while another chat is open: staged files and their caption,
/// the quote and edit targets, and the poll and location drafts.
/// Every one of these is consumed against the open chat at send
/// time, so each belongs to exactly one chat and travels with
/// it, exactly like the parked draft text in
/// [`ComposerState::chat_drafts`].
pub(crate) struct ParkedComposer {
    pub(crate) staged: Vec<StagedMedia>,
    pub(crate) staged_caption: String,
    pub(crate) reply_to: Option<(u64, String, String)>,
    pub(crate) comment_to: Option<(u64, String, String)>,
    pub(crate) editing_id: Option<u64>,
    pub(crate) poll_draft: Option<PollDraft>,
    pub(crate) location_draft: Option<LocationDraft>,
    pub(crate) event_draft: Option<EventDraft>,
    pub(crate) mentions: Vec<MentionPick>,
}

impl ParkedComposer {
    pub(crate) fn is_empty(&self) -> bool {
        self.staged.is_empty()
            && self.staged_caption.is_empty()
            && self.reply_to.is_none()
            && self.comment_to.is_none()
            && self.editing_id.is_none()
            && self.poll_draft.is_none()
            && self.location_draft.is_none()
            && self.event_draft.is_none()
            && self.mentions.is_empty()
    }
}

/// Composer state: the draft and parked per-chat drafts, staged media and captions, the poll and location drafts, quote and edit targets, and the composer's measured stack heights.
pub(crate) struct ComposerState {
    pub(crate) draft: String,
    /// Composer drafts parked per chat: switching chats stores
    /// the current draft here and restores the target chat's, so
    /// a half-typed message survives a detour. The open chat's
    /// draft lives in `draft`; this map holds the parked ones,
    /// and the chat list reads it for its Draft row state.
    pub(crate) chat_drafts: std::collections::HashMap<u64, String>,
    /// Composer attachments parked per chat while another chat
    /// is open (see [`ParkedComposer`]). Switching chats parks
    /// the live attachments here and restores the target chat's,
    /// so staged files, a quote, or an edit target created in
    /// one chat can never be sent into another.
    pub(crate) chat_parked: std::collections::HashMap<u64, ParkedComposer>,
    /// The chat the currently staged files were attached in.
    /// Recorded at stage time and checked again in
    /// `send_staged`: the hard backstop that refuses the send
    /// if the stage ever outlives a switch that did not park it.
    pub(crate) staged_chat: Option<u64>,
    /// Measured height of the floating composer stack (accessory
    /// lines and pill) from the last frame
    /// it was drawn. The conversation reserves exactly this much
    /// bottom clearance, so the clearance cannot desync when the
    /// stack changes shape.
    pub(crate) stack_h: f32,
    /// The composer's "+" rich-message menu is open.
    pub(crate) rich_menu_open: bool,
    /// The poll builder draft, when open.
    pub(crate) poll_draft: Option<PollDraft>,
    /// The event builder draft, when open (attach menu).
    pub(crate) event_draft: Option<EventDraft>,
    /// Files staged in the composer (attach menu), sent together.
    pub(crate) staged: Vec<StagedMedia>,
    /// Caption typed for the staged media (applies to the first
    /// photo of the set, or the document).
    pub(crate) staged_caption: String,
    /// The document preview screen, when open: WhatsApp's
    /// full-screen preview the attach flow lands on when a
    /// document is picked, carrying the staged set, its
    /// caption field and its send button. `Some(index)` is
    /// the staged file the screen is showing; the caption and
    /// the send cover the whole set regardless. Photos alone
    /// keep the composer strip and the photo editor; a staged
    /// document opens this screen.
    pub(crate) doc_preview: Option<usize>,
    /// The location form, when open (attach menu).
    pub(crate) location_draft: Option<LocationDraft>,
    /// A live camera capture session, when the attach Camera
    /// row's dialog is open. Not parked on chat switch: the
    /// switch cancels it (see switch_composer_chat), like a
    /// voice recording in progress.
    pub(crate) camera_capture: Option<CameraCapture>,
    /// Quote context for the next sent message: (id, sender, excerpt).
    pub(crate) reply_to: Option<(u64, String, String)>,
    /// Comment context for the next sent message: the
    /// announcement post it comments on, as (id, sender,
    /// excerpt). Armed only in a community announcement group;
    /// a send with this armed goes out as a channel comment on
    /// that post instead of an ordinary chat message.
    pub(crate) comment_to: Option<(u64, String, String)>,
    /// The message currently being edited, if any.
    pub(crate) editing_id: Option<u64>,
    /// Participants picked from the mention chooser for the
    /// draft in `draft` (see [`MentionPick`]). Consumed at send
    /// time against the final body; parked per chat with the
    /// rest of the composer attachments.
    pub(crate) mentions: Vec<MentionPick>,
}

/// What a transient notice is doing, so its banner speaks in
/// the right voice (design standard section 14): an ordinary
/// result in the plain voice, work still in flight with the
/// shared spinner riding in front of its text, and a failure
/// in the danger token like every other failure in the app.
/// A notice is replaced wholesale by the next one, so an
/// in-flight notice never outlives the result that replaces
/// or clears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Info,
    Busy,
    Error,
}

/// The one action a notice can carry, offered as a button in
/// the notice bar when present (the native snackbar's single
/// action). The set is closed: an action is only offered where
/// the failed operation genuinely supports it, never as
/// decoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeAction {
    /// Resend the failed message echo with this local id
    /// (the message send failure's retry: the echo keeps its
    /// protocol id bound, so the resend is the same send).
    ResendFailedMessage(u64),
}

/// How long a transient notice stays before it dismisses
/// itself, the WA Web snackbar behaviour: an Info result
/// stays 5 seconds, an Error stays 10 (longer, because the
/// banner now carries the full message and its action). A
/// Busy notice never expires: it is in flight and is replaced
/// or cleared by the result that ends it.
pub(crate) const NOTICE_INFO_TTL: std::time::Duration = std::time::Duration::from_secs(5);
pub(crate) const NOTICE_ERROR_TTL: std::time::Duration = std::time::Duration::from_secs(10);

/// A transient user-facing notice: its text and its kind.
/// Built through the named constructors so every assignment
/// site declares which voice it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub text: String,
    pub kind: NoticeKind,
    /// When this notice was raised. Transient kinds dismiss
    /// themselves once their TTL (see [`Notice::ttl`]) has
    /// elapsed since this instant.
    pub created_at: std::time::Instant,
    /// The notice's one action, when the operation behind it
    /// supports one (see [`NoticeAction`]).
    pub action: Option<NoticeAction>,
    /// Exact failure origin when the raising site knows it
    /// (subsystem, operation, kind, cause chain). The bug
    /// log and the auditable report carry it verbatim; a
    /// bare notice leaves it None and the log derives a
    /// coarse area from the text instead.
    pub origin: Option<core::error_report::ErrorOrigin>,
    /// Underlying source detail for the report, never shown
    /// in the banner itself.
    pub detail: Option<String>,
}

impl Notice {
    pub(crate) fn info(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: NoticeKind::Info,
            created_at: std::time::Instant::now(),
            action: None,
            origin: None,
            detail: None,
        }
    }

    pub(crate) fn busy(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: NoticeKind::Busy,
            created_at: std::time::Instant::now(),
            action: None,
            origin: None,
            detail: None,
        }
    }

    pub(crate) fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: NoticeKind::Error,
            created_at: std::time::Instant::now(),
            action: None,
            origin: None,
            detail: None,
        }
    }

    /// This notice with its one action attached (see
    /// [`NoticeAction`]): the builder the few call sites whose
    /// operation supports an action use.
    /// An Error notice with its exact origin and source
    /// detail attached: the constructor sites that know
    /// precisely what failed use, so the bug log entry and
    /// its report name the operation, not a guessed area.
    #[cfg(test)]
    pub(crate) fn error_detailed(
        text: impl Into<String>,
        origin: core::error_report::ErrorOrigin,
        detail: impl Into<String>,
    ) -> Self {
        let mut notice = Self::error(text);
        notice.origin = Some(origin);
        notice.detail = Some(detail.into());
        notice
    }

    pub(crate) fn with_action(mut self, action: NoticeAction) -> Self {
        self.action = Some(action);
        self
    }

    /// How long this notice stays before it dismisses itself,
    /// by kind (see the TTL constants); a Busy notice has no
    /// TTL and never dismisses itself.
    pub(crate) fn ttl(&self) -> Option<std::time::Duration> {
        match self.kind {
            NoticeKind::Info => Some(NOTICE_INFO_TTL),
            NoticeKind::Error => Some(NOTICE_ERROR_TTL),
            NoticeKind::Busy => None,
        }
    }

    /// Whether this notice's TTL has elapsed by `now`, so the
    /// banner pass can clear it instead of painting it again.
    pub(crate) fn is_expired_at(&self, now: std::time::Instant) -> bool {
        match self.ttl() {
            Some(ttl) => now.duration_since(self.created_at) >= ttl,
            None => false,
        }
    }
}

impl App {
    /// The standing notice's text, if any: the read the banner's
    /// duplicate suppression and the tests need, without
    /// threading the kind through call sites that only care
    /// what the notice says.
    pub(crate) fn notice_str(&self) -> Option<&str> {
        self.shell.notice.as_ref().map(|n| n.text.as_str())
    }

    /// Clears the standing notice when it is a Busy one: the
    /// in-flight marker an async start left behind, whose
    /// completion has now landed without a result notice of
    /// its own. A standing Info or Error notice is a result
    /// and is never cleared by this.
    /// The fixed-vocabulary session summary an auditable error
    /// report carries: mode, connected or not, and sync state,
    /// and nothing else. Built from coarse state only, so it
    /// can never hold an identifier or a name.
    pub(crate) fn error_session_summary(&self) -> core::error_report::SessionSummary {
        if !self.session.live_mode {
            return core::error_report::SessionSummary::demo();
        }
        let (connected, sync) = match &self.session.live {
            Some(s) => {
                let sync = if s.syncing {
                    "syncing"
                } else if s.synced_once {
                    "synced"
                } else {
                    "not synced"
                };
                (s.status.is_linked(), sync)
            }
            None => (false, "not synced"),
        };
        core::error_report::SessionSummary::new("live", connected, sync)
    }

    /// Composes the auditable error report for one failure:
    /// the message as shown, its source detail when known,
    /// where it happened, the app version, the session summary,
    /// and the capture time (all inside the core type).
    pub(crate) fn error_report_for(
        &self,
        message: &str,
        source: Option<&str>,
        context: &str,
    ) -> core::error_report::ErrorReport {
        core::error_report::ErrorReport::capture(
            message,
            source,
            context,
            env!("CARGO_PKG_VERSION"),
            self.error_session_summary(),
        )
    }

    /// The auditable report for a bug log entry: exact
    /// origin, source detail and dedupe bookkeeping included.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn error_report_detailed(
        &self,
        message: &str,
        source: Option<&str>,
        context: &str,
        origin: Option<core::error_report::ErrorOrigin>,
        occurrences: u32,
        first_seen_unix: Option<i64>,
        last_seen_unix: Option<i64>,
    ) -> core::error_report::ErrorReport {
        core::error_report::ErrorReport::capture_detailed(
            message,
            source,
            context,
            origin,
            occurrences,
            first_seen_unix,
            last_seen_unix,
            env!("CARGO_PKG_VERSION"),
            self.error_session_summary(),
        )
    }

    pub(crate) fn clear_busy_notice(&mut self) {
        if self.shell.notice.as_ref().is_some_and(|n| n.kind == NoticeKind::Busy) {
            self.shell.notice = None;
        }
    }
}

#[cfg(test)]
mod notice_tests {
    use super::{Notice, NoticeAction, NOTICE_ERROR_TTL, NOTICE_INFO_TTL};

    /// The transient contract: an Info notice dismisses
    /// itself once its TTL elapses, and not a moment before.
    #[test]
    fn an_info_notice_expires_only_after_its_ttl() {
        let notice = Notice::info("Saved.");
        assert!(!notice.is_expired_at(notice.created_at));
        assert!(!notice.is_expired_at(
            notice.created_at + NOTICE_INFO_TTL - std::time::Duration::from_millis(1)
        ));
        assert!(notice.is_expired_at(notice.created_at + NOTICE_INFO_TTL));
    }

    /// An Error notice outlives an Info one (its banner
    /// carries the full message), then also dismisses itself.
    #[test]
    fn an_error_notice_lives_longer_than_an_info_notice() {
        let notice = Notice::error("Export failed: disk full");
        assert!(!notice.is_expired_at(notice.created_at + NOTICE_INFO_TTL));
        assert!(notice.is_expired_at(notice.created_at + NOTICE_ERROR_TTL));
    }

    /// A Busy notice is in flight: it never expires on its
    /// own, however long the operation runs.
    #[test]
    fn a_busy_notice_never_expires() {
        let notice = Notice::busy("Sending...");
        assert_eq!(notice.ttl(), None);
        assert!(!notice.is_expired_at(notice.created_at + std::time::Duration::from_secs(3600)));
    }

    /// A notice carries no action unless a call site attaches
    /// one, and the builder attaches exactly the action given.
    #[test]
    fn an_action_is_carried_only_when_attached() {
        assert_eq!(Notice::error("Sending failed.").action, None);
        let notice =
            Notice::error("Sending failed.").with_action(NoticeAction::ResendFailedMessage(42));
        assert_eq!(notice.action, Some(NoticeAction::ResendFailedMessage(42)));
    }
}
