//! App construction: building the root state from arguments and stored settings.

use super::*;
use construct_args::*;
use construct_parts::*;

mod construct_args;
mod construct_parts;
pub(crate) use construct_parts::demo_seed_chats;

impl App {
    pub(crate) fn new(args: Args, egui_ctx: &egui::Context) -> Self {
        let (chats, conversation) = initial_chats(&args);
        // The initially open chat (id 1) gets its unread divider snapshot, like any chat opened later.
        let initial_divider = unread_divider_for(
            chats.iter().find(|c| c.id == 1).map_or(0, |c| c.unread),
            &conversation,
        );
        // The --tab QA hook names the settings page a
        // screenshot or test run lands on. Keyboard shortcuts
        // is not a page: its hook opens the shortcuts dialog
        // over the settings landing instead of naming a tab.
        let tab_arg = std::env::args()
            .collect::<Vec<_>>()
            .windows(2)
            .find(|w| w[0] == "--tab")
            .map(|w| w[1].clone());
        let tab_opens_shortcuts = tab_arg.as_deref() == Some("shortcuts");
        let mut app = Self {
            settings: initial_settings(&args, &tab_arg),
            shell: initial_shell(&args, tab_opens_shortcuts),
            chatlist: initial_chatlist(chats, &args),
            conversation: initial_conversation(conversation, &args, initial_divider),
            panels: initial_panels(&args),
            calls: initial_calls(&args),
            session: initial_session(&args),
            services: initial_services(&args, egui_ctx),
            media: initial_media(&args),
        };
        apply_early_args(&mut app, &args);
        apply_live_args(&mut app, &args, egui_ctx);
        apply_fake_backend(&mut app, &args);
        apply_demo_session_arg(&mut app, &args);
        apply_status_args(&mut app, &args);
        apply_selection_args(&mut app, &args);
        apply_dialog_args(&mut app, &args);
        apply_channel_args(&mut app, &args);
        apply_failed_args(&mut app, &args);
        apply_media_args(&mut app, &args);
        apply_misc_args(&mut app, &args, egui_ctx);
        #[cfg(target_os = "macos")]
        macos_url::set_repaint_callback(Some(std::sync::Arc::new({
            let ctx = egui_ctx.clone();
            move || ctx.request_repaint()
        })));
        // The file counterpart of that wake: a link the second
        // process left in the inbox cannot request a repaint
        // itself, so the watcher thread watches for it.
        crate::deep_link::start_inbox_watcher(egui_ctx);
        app
    }

    /// Joins a community group offered in a community home's Other groups section. A no-op when the group was already
    /// joined or is already in the chat list. Otherwise the group is recorded as joined and, when it is not listed yet, its
    /// demo chat value is pushed with its demo messages so it
    /// behaves like any other listed group. Live mode has no
    /// other groups, so nothing resolves there.
    pub(crate) fn join_community_group(&mut self, chat_id: u64) {
        if self.session.live_mode {
            return;
        }
        // A known other-group id is recorded as joined BEFORE the
        // already-listed early return below, so home resolution
        // can never show a listed group under Other groups.
        let was_joined = self.panels.joined_community_groups.contains(&chat_id);
        let is_other_group =
            core::model::demo_communities().iter().any(|c| c.other_group_ids.contains(&chat_id));
        if is_other_group {
            self.panels.joined_community_groups.insert(chat_id);
        }
        if was_joined {
            return;
        }
        if self.chatlist.chats.iter().any(|c| c.id == chat_id) {
            return;
        }
        let mut found: Option<Chat> = None;
        for community in core::model::demo_communities() {
            if let Some(c) = core::model::demo_community_other_groups(community.id)
                .into_iter()
                .find(|c| c.id == chat_id)
            {
                found = Some(c);
                break;
            }
        }
        let Some(mut chat) = found else {
            return;
        };
        chat.messages = core::model::demo_messages_for(chat_id);
        chat.sync_preview_from_last();
        self.chatlist.chats.push(chat);
    }

    /// Demo mode: writes the open conversation (the working copy)
    /// back into the store copy of the chat being left: the listed
    /// chat, or the detached announcement chat when the listed one
    /// does not hold it. Every chat-switch path in demo mode goes
    /// through this one helper so the rule cannot drift. Live mode
    /// keeps its conversation in the session and archive, so this is a no-op there.
    pub(crate) fn write_back_conversation(&mut self, leaving: u64) {
        if self.session.live_mode {
            return;
        }
        if let Some(old) = self.chatlist.chats.iter_mut().find(|c| c.id == leaving) {
            old.messages = self.conversation.conversation.clone();
        } else if let Some(old) =
            self.conversation.detached_chat.as_mut().filter(|c| c.id == leaving)
        {
            old.messages = self.conversation.conversation.clone();
        }
    }

    /// Whether a message id belongs to the OPEN conversation.
    /// Message ids are unique per chat in both modes (demo ids
    /// are namespaced per chat, live ids are derived from the
    /// chat JID and the protocol id), so membership is an
    /// identity check: an id minted in another chat is never
    /// found here. Send paths that resolve a composer target
    /// against global maps (the edit command, the wire quote)
    /// gate on this, so a target can never be paired with the
    /// wrong chat even if the per-chat parking is bypassed.
    pub(crate) fn in_open_conversation(&self, msg_id: u64) -> bool {
        self.conversation.conversation.iter().any(|m| m.id == msg_id)
    }

    /// The excerpt a quote of `msg_id` must carry if it is
    /// used now: the target's CURRENT body in the open conversation, not the snapshot parked in
    /// `composer.reply_to` when the reply was armed. A message
    /// edited since the reply was armed quotes its edited
    /// text, and a message deleted for everyone since then
    /// quotes the placeholder its tombstone carries, never
    /// the wiped text itself: the parked snapshot would
    /// smuggle a deleted body onto the wire inside the quote
    /// (and into the local echo), defeating the deletion for
    /// every recipient. A target outside the open
    /// conversation keeps the parked snapshot; the send paths
    /// apply their own boundary checks to it.
    pub(crate) fn quote_excerpt_now(&self, msg_id: u64, snapshot: &str) -> String {
        match self.conversation.conversation.iter().find(|m| m.id == msg_id) {
            // A deleted row quotes its tombstone, never its
            // body: the revoke normally replaces the body with
            // the placeholder, but a late edit landing after
            // the revoke can write text back into the row
            // without clearing the flag, and that text was
            // wiped on purpose. The words are the ones the bubble itself paints for such a row.
            Some(m) if m.deleted && !m.deleted_by_sender => "This message was deleted".to_owned(),
            Some(m) => m.body.chars().take(80).collect(),
            None => snapshot.to_owned(),
        }
    }

    /// Moves the composer state between chats: everything the
    /// composer holds for the chat being left (the draft text,
    /// staged files and their caption, the quote and edit
    /// targets, the poll and location drafts) is parked under
    /// that chat, and whatever was parked for the chat being
    /// entered is restored. Every chat switch runs this (the
    /// chat list directly, every other path through
    /// `select_chat_now`), so composer state follows its chat
    /// on every route and can never leak into the conversation
    /// that happens to be open next. A voice recording is the
    /// one composer-adjacent state that does not park: it
    /// belongs to the chat it was started in, so a switch
    /// cancels it instead (see below).
    pub(crate) fn switch_composer_chat(&mut self, previous: u64, next: u64) {
        if previous == next {
            return;
        }
        // A recording in progress is cancelled by the switch,
        // through the same path as the composer's cancel
        // button: the recorder is dropped, its capture thread
        // stops and the partial take is discarded. Parking the
        // take instead would let it be finished into the chat
        // that happens to be open next, a wrong-recipient
        // hazard; cancelling matches WhatsApp's own behavior.
        self.cancel_recording();
        // A camera capture in progress is cancelled the same
        // way: dropping the session stops its thread, and the
        // dialog belongs to the chat it opened in.
        self.conversation.composer.camera_capture = None;
        // The draft text keeps its existing parking rule (an
        // empty draft leaves no entry; the chat list's Draft row
        // state reads the same map).
        let leaving = std::mem::take(&mut self.conversation.composer.draft);
        if leaving.trim().is_empty() {
            self.conversation.composer.chat_drafts.remove(&previous);
        } else {
            self.conversation.composer.chat_drafts.insert(previous, leaving);
        }
        self.conversation.composer.draft =
            self.conversation.composer.chat_drafts.remove(&next).unwrap_or_default();
        // Leaving the chat dismisses the document preview
        // screen (WhatsApp leaves its preview the same way);
        // the staged files themselves park and restore with
        // the bundle below, back in the composer strip.
        self.conversation.composer.doc_preview = None;
        // The attachments park as one bundle; a chat with
        // nothing attached leaves no entry behind.
        let parked = ParkedComposer {
            staged: std::mem::take(&mut self.conversation.composer.staged),
            staged_caption: std::mem::take(&mut self.conversation.composer.staged_caption),
            reply_to: self.conversation.composer.reply_to.take(),
            comment_to: self.conversation.composer.comment_to.take(),
            editing_id: self.conversation.composer.editing_id.take(),
            poll_draft: self.conversation.composer.poll_draft.take(),
            location_draft: self.conversation.composer.location_draft.take(),
            event_draft: self.conversation.composer.event_draft.take(),
            mentions: std::mem::take(&mut self.conversation.composer.mentions),
        };
        self.conversation.composer.staged_chat = None;
        if parked.is_empty() {
            self.conversation.composer.chat_parked.remove(&previous);
        } else {
            self.conversation.composer.chat_parked.insert(previous, parked);
        }
        if let Some(parked) = self.conversation.composer.chat_parked.remove(&next) {
            self.conversation.composer.staged = parked.staged;
            self.conversation.composer.staged_caption = parked.staged_caption;
            self.conversation.composer.reply_to = parked.reply_to;
            self.conversation.composer.comment_to = parked.comment_to;
            self.conversation.composer.editing_id = parked.editing_id;
            self.conversation.composer.poll_draft = parked.poll_draft;
            self.conversation.composer.location_draft = parked.location_draft;
            self.conversation.composer.event_draft = parked.event_draft;
            self.conversation.composer.mentions = parked.mentions;
            if !self.conversation.composer.staged.is_empty() {
                self.conversation.composer.staged_chat = Some(next);
            }
        }
    }

    /// Selects a chat and loads its conversation (live: from the
    /// archive; demo: the chat's messages). Selection alone never
    /// marks anything read: in live mode the unread badge and the
    /// protocol receipts both wait for a real read action in the
    /// conversation (the newest messages presented at the bottom
    /// of a focused window, a scroll to them, the composer, a
    /// sent reply), which flushes them together via
    /// `note_read_engagement`. The `mark_selected_chat_read` call
    /// below is gate-safe: without engagement it sends nothing.
    pub(crate) fn select_chat_now(&mut self, id: u64) {
        // Selecting a chat opens it: in the single-pane layout
        // this is what brings the conversation on screen over
        // the list (the two-pane layout ignores the flag).
        self.shell.conversation_open = true;
        // The composer state belongs to the chat being left:
        // park it and restore the target chat's before anything
        // else observes the new selection.
        let previous = self.chatlist.selected_chat;
        self.switch_composer_chat(previous, id);
        self.chatlist.selected_chat = id;
        // The unread count at open time, from the chat store or
        // the detached slot: captured before the demo branch
        // below clears the detached badge, so the divider
        // snapshot still sees it.
        let unread = self
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.unread)
            .or_else(|| {
                self.conversation.detached_chat.as_ref().filter(|c| c.id == id).map(|c| c.unread)
            })
            .unwrap_or(0);
        if self.session.live_mode {
            self.sync_conversation();
            // Opening a conversation warms its send caches, so
            // the first send typed here does not pay the cold
            // preparatory queries inline (fire-and-forget).
            self.warm_chat_cache(id);
            self.mark_selected_chat_read();
            // Opening a chat arms its older-history trigger
            // (design standard section 22): a conversation that
            // opens at its top may ask the phone for the page
            // before it.
            if let Some(session) = &mut self.session.live {
                session.history_armed.insert(id);
            }
            // A channel opens on its backend record: live
            // updates armed and the newest history page
            // fetched (the roster alone only carries the
            // latest post).
            let is_channel = self
                .chatlist
                .chats
                .iter()
                .find(|c| c.id == id)
                .is_some_and(|c| c.kind == core::model::ChatKind::Channel);
            if is_channel {
                self.open_channel(id);
            }
        } else {
            // The detached slot (the community announcement chat)
            // loads exactly like a listed chat; it is only the
            // chat list that never sees it.
            self.conversation.conversation = self
                .chatlist
                .chats
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.messages.clone())
                .or_else(|| {
                    self.conversation
                        .detached_chat
                        .as_ref()
                        .filter(|c| c.id == id)
                        .map(|c| c.messages.clone())
                })
                .unwrap_or_default();
            // Opening the detached chat clears its badge, like
            // opening a listed chat does on the chat-list path;
            // without this the announcement badge could never
            // clear, since the list never renders the slot.
            if let Some(detached) = self.conversation.detached_chat.as_mut().filter(|c| c.id == id)
            {
                detached.unread = 0;
            }
        }
        // Snapshot the unread divider for the newly opened chat:
        // the count and position are frozen now, so the
        // read-by-action flush clearing the badge as the user
        // engages does not move or remove the divider mid-view.
        self.conversation.unread_divider =
            unread_divider_for(unread, &self.conversation.conversation);
    }

    /// Runs feature code with panic containment: if the feature
    /// panics, a notice is shown instead of the panic taking the
    /// whole app down. Features are built in with no switch,
    /// so containment only drops the value and
    /// reports; the feature stays available for the next call.
    ///
    /// `AssertUnwindSafe` is sound here because the closure only reads
    /// app state to compute a value; after a caught panic no value
    /// crosses the boundary, so no inconsistent state is observed
    /// afterwards.
    #[allow(dead_code)]
    pub(crate) fn guard_feature<T>(
        &mut self,
        feature_id: &str,
        f: impl FnOnce(&Self) -> T,
    ) -> Option<T> {
        let this: &Self = self;
        let result = core::crash::guard_subsystem(feature_id, || f(this));
        if let Ok(value) = result {
            Some(value)
        } else {
            self.shell.notice = Some(Notice::error(format!(
                "The {feature_id} feature crashed. \
                 The rest of whatNext is unaffected."
            )));
            None
        }
    }

    pub(crate) fn tokens(&self) -> Tokens {
        self.shell.tokens
    }

    /// The token set the current Appearance state resolves to:
    /// the built-in scheme for the choice, with the calibration
    /// sliders and the app's glow stamp applied.
    pub(crate) fn base_tokens(&self) -> Tokens {
        resolve_tokens(
            self.shell.theme_choice.resolve(true) == ThemeId::Dark,
            self.settings.saturation,
            self.settings.contrast,
            self.settings.treatment_override,
            &self.settings.custom_theme,
        )
    }

    pub(crate) fn apply_theme_choice(&mut self, ctx: &egui::Context) {
        // Theme changes apply instantly, like native (RIF-174):
        // the 450 ms crossfade and the Motion setting that gated
        // it are both removed, so the new scheme is the token set
        // from this frame on.
        self.shell.tokens = self.base_tokens();
        apply_visuals(ctx, self.shell.tokens);
    }

    pub(crate) fn selected(&self) -> &Chat {
        self.chatlist
            .chats
            .iter()
            .find(|c| c.id == self.chatlist.selected_chat)
            .or_else(|| {
                self.conversation
                    .detached_chat
                    .as_ref()
                    .filter(|c| c.id == self.chatlist.selected_chat)
            })
            .or_else(|| self.chatlist.chats.first())
            .unwrap_or(&self.chatlist.fallback_chat)
    }

    /// Whether the selected chat is a member of the list the
    /// current screen shows. Always true outside the filtered
    /// list destinations; on Channels, Groups and Archived the
    /// selected chat must pass that destination's filter. The
    /// shell uses this to keep the two panes in agreement: a
    /// selection outside the filter shows the empty conversation
    /// placeholder instead of a foreign chat. The selection
    /// itself is never changed by this check, so returning to
    /// the plain Chats list reopens the same chat.
    pub(crate) fn selection_in_current_filter(&self) -> bool {
        if !self.shell.screen.is_filtered_list() {
            return true;
        }
        let filter = self.shell.screen.filter();
        self.chatlist
            .chats
            .iter()
            .find(|c| c.id == self.chatlist.selected_chat)
            .is_some_and(|c| filter.matches(c))
            || self
                .conversation
                .detached_chat
                .as_ref()
                .is_some_and(|c| c.id == self.chatlist.selected_chat && filter.matches(c))
    }
}
