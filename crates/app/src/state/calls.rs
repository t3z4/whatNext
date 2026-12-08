//! Call domain state: the call log, the active call,
//! and the call link and picker surfaces. Owned by
//! [`crate::state::App`] as `app.calls`; see MODULES.md
//! rule 1 and docs/STATE-FIELDS.md for the partition
//! map. Renamed from `CallsState` and moved out of
//! `state/mod.rs` at modularization step 3c.

/// Calls state: the call log behind the Calls panel, its search and filters, the new-call picker, and the one live call's UI state.
pub(crate) struct CallState {
    /// The demo mode call log, scripted from the demo contacts.
    /// Demo mode only: live mode renders [`Self::live_entries`]
    /// instead, and the two lists never mix.
    pub(crate) entries: Vec<core::model::CallEntry>,
    /// The live call history: the archive's persisted records,
    /// loaded when a live session starts and extended as calls
    /// complete, newest first (the order the archive reads back).
    pub(crate) live_entries: Vec<core::model::CallEntry>,
    /// Protocol call IDs already written into the history this
    /// run. A call can be reported twice (its end event and a
    /// missed-call event), and the archive's own uniqueness is
    /// the second line of defense, not the first.
    pub(crate) recorded_ids: std::collections::HashSet<String>,
    /// The Calls panel's own search text.
    pub(crate) search: String,
    /// The portrait Calls screen's Missed chip state: the
    /// desktop panel carries no chip row (N20).
    pub(crate) missed_only: bool,
    /// The portrait Calls screen's search field is expanded
    /// (its header carries a search icon, the phone pattern,
    /// instead of the always-open pill the panel shows in the
    /// other modes).
    pub(crate) search_open: bool,
    /// The Calls panel's new call contact picker is open.
    pub(crate) picker_open: bool,
    /// The new-call picker's selected row, if any: a row click
    /// selects the contact and nothing else (the trailing voice
    /// and video discs start the call, and Enter on a selected
    /// row dials voice). No row is selected at rest.
    pub(crate) picker_selected: Option<u64>,
    /// The kind of the outgoing call most recently started from
    /// the app, remembered until the backend's first Ringing
    /// event adopts it: that event carries no kind of its own,
    /// so without this the adopted call UI would always claim
    /// the call is a voice call.
    pub(crate) outgoing_video: bool,
    /// The outgoing call most recently started from the app is
    /// a call-link join, remembered until its first phase event
    /// adopts it: a link join's first event is Connecting (not
    /// Ringing) and carries no chat, so adoption needs this
    /// flag to tell it apart from an unrelated phase report.
    pub(crate) outgoing_link: bool,
    /// The new call picker's own search text.
    pub(crate) picker_search: String,
    /// The call-a-number dial sheet's state (the Calls
    /// empty state's dial tile's own surface, not the
    /// contact picker).
    pub(crate) dial: CallDialState,
    /// The one live call's UI state, if any (see call_ui.rs).
    pub(crate) active: Option<crate::call_ui::CallUi>,
    /// An incoming call that rang while another call held the
    /// card: the backend holds its offer, so it waits here to
    /// be presented when the card clears (see call_ui.rs).
    /// Only the first such call is kept, the same rule the
    /// backend applies to its ringing slot.
    pub(crate) pending_incoming: Option<crate::call_ui::PendingIncoming>,
    /// The call-link create dialog is open.
    pub(crate) link_create_open: bool,
    /// The kind the create dialog will make (video or audio).
    pub(crate) link_create_video: bool,
    /// The create dialog's "Require approval to join" choice:
    /// whether guests of the new link wait for the host. The
    /// library exposes approval only through the live call
    /// handle, so this choice is remembered with the created
    /// URL (see [`Self::pending_link_approval`]) and applied
    /// when this device joins that link, never at creation.
    pub(crate) link_create_approval: bool,
    /// A created link's URL with the approval choice its
    /// dialog carried, stashed when the backend answers the
    /// creation: the choice rides to the join, where it is
    /// armed (see [`Self::join_link_approval`]). Cleared when
    /// the dialog closes or the link is joined.
    pub(crate) pending_link_approval: Option<(String, bool)>,
    /// The approval choice armed for the link join in flight:
    /// set by [`crate::call_ui::App::join_call_link`] when the
    /// joined URL is the one [`Self::pending_link_approval`]
    /// holds, and applied once the link call goes Active (see
    /// [`crate::call_ui::App::apply_pending_link_approval`]).
    pub(crate) join_link_approval: Option<bool>,
    /// The created link's URL and kind, shown in the create
    /// dialog once the backend answers.
    pub(crate) link_created: Option<(String, bool)>,
    /// The send-link destination picker is open: choosing a
    /// chat sends the link there as a text message.
    pub(crate) link_send_open: bool,
    /// The link URL the send picker will send: a created
    /// link's, or a resolved join preview's.
    pub(crate) link_send_url: String,
    /// The send picker was opened from the join dialog's
    /// Share action (rather than the create dialog's send):
    /// closing it without sending returns to the join dialog.
    pub(crate) link_send_from_join: bool,
    /// The send-link picker's own search text.
    pub(crate) link_send_search: String,
    /// The call-link join dialog is open.
    pub(crate) link_join_open: bool,
    /// The join dialog's link text field.
    pub(crate) link_input: String,
    /// The join dialog's preview, once the backend answers.
    pub(crate) link_preview: Option<crate::call_ui::LinkPreviewUi>,
    /// The trimmed link text the current resolution was
    /// dispatched for: a preview counts as the preview of
    /// the field only while the field still holds this text
    /// (or the preview's canonical URL), and a new dispatch
    /// for the same text is not repeated.
    pub(crate) link_attempt: String,
    /// The join dialog's inline error, in user words, when
    /// the last resolution failed or the field was submitted
    /// empty. Shown inside the dialog under the field, never
    /// only as a toast.
    pub(crate) link_error: Option<String>,
    /// A link create or preview is in flight.
    pub(crate) link_busy: bool,
    /// The in-call Add people picker is open.
    pub(crate) invite_open: bool,
    /// The invite picker's own search text: candidates filter
    /// by name as it is typed.
    pub(crate) invite_search: String,
    /// Decoded call video: the stage and preview textures and
    /// the decoder behind them (see call_ui.rs).
    pub(crate) media: crate::call_ui::CallMediaState,
}

/// The call-a-number dial sheet's state: whether it stands,
/// the number as typed, and the WhatsApp lookup it runs.
/// The lookup's three outcomes stay distinct in the state
/// itself, exactly like the new-chat dialog's (section 23):
/// a check in flight, a definitive not-on-WhatsApp answer,
/// and a failed lookup (an error, never reported as not
/// found).
#[derive(Default)]
pub(crate) struct CallDialState {
    /// The dial sheet is open.
    pub(crate) open: bool,
    /// The number as typed (any formatting; the backend
    /// boundary normalizes it).
    pub(crate) number: String,
    /// The number whose lookup is in flight, as typed. The
    /// outcome events carry the number back, and only an
    /// outcome for this exact input moves the sheet.
    pub(crate) checking: Option<String>,
    /// The number the server answered is not on WhatsApp.
    pub(crate) not_found: Option<String>,
    /// The lookup failed, in user words, shown on the sheet.
    pub(crate) error: Option<String>,
}
