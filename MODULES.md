# MODULES.md: module map, ownership, and boundary rules

This document is the ownership contract for the whatNext codebase.
One feature = one module = one owner. A change names its owning
module; a module's files are the only files its owner edits, plus
the small shared registries listed below, by appending at the
marked points only.

The boundaries are enforced mechanically by
`scripts/check-modules.sh` (see "Fences" below) and by CI: the
`fences` job in `.github/workflows/ci.yml` runs the same script.
Rules here are not conventions: if a rule has a fence, the fence
failing means the change does not land.

The modularization program (steps 0 to 10) is complete. This
document stands as the official ownership record for the
codebase structure it produced.

## Layers and dependency direction

Imports flow downward only. A module may use `core`, `ui-kit`,
`backend::contract`, and the shared `Effect` type. A feature module
never imports another feature module.

| Layer | Crate / area | May depend on |
|---|---|---|
| 0 | `crates/core` (model, theme tokens + generator, filter, crash, update) | nothing in the workspace |
| 1 | `crates/store` (schema, messages, chats, search, media, settings_kv) | `core` |
| 2 | `crates/backend` contract (`contract/`) | `core` |
| 2 | `crates/backend` whatsapp + fake implementations | contract, `core`, the vendored library |
| 3 | `crates/ui-kit` (widgets, icons, doodle, emoji font, anim, motion, theme helpers) | `core`, egui, plus the support crates listed in `scripts/module-fences.conf` |
| 4 | `crates/app` feature modules (below) | all of the above, via contract |
| 5 | `crates/features/*` (stickers) | `core` |

`ui-kit` is pure drawing: functions take a painter/ui, the theme
tokens, and plain view data, and return an optional action. It never
sees `App`, session state, or the backend.

## App feature modules (layer 4)

| Module | Owns (surface) | State partition | Gate command |
|---|---|---|---|
| `shell/` | rail, titlebar, layout (fixed list width, mobile mode), destination router, effect execution | `ShellState` | `cargo test -p app shell::` |
| `chatlist/` | list header, filter chips, rows, archived row (the list body split into `list_body_parts.rs` and `list_body_rows.rs`) | `ChatListState` | `cargo test -p app chat_list::` |
| `conversation/` | message stream, `bubble/` (text, media, poll, voice, system, measure, click, head, paint_media, paint_cards, paint_interactive, tail), composer | `ConversationState` | `cargo test -p app conversation::` |
| `panels/status.rs` | Status panel (module `updates`) | `PanelState` | `cargo test -p app updates::` |
| `panels/channels.rs` | Channels panel (module `channels`) | `PanelState` | `cargo test -p app channels::` |
| `panels/communities.rs` | Communities panel (module `community`) | `PanelState` | `cargo test -p app community::` |
| `panels/calls.rs` | Calls panel (module `calls`; dial in `calls_dial.rs`, Send link picker in `calls_link_send.rs`, join dialog in `calls_link_join.rs`, favorites in `calls_favorites.rs`) | `PanelState` (view), `CallState` (live call) | `cargo test -p app calls::` |
| `panels/starred.rs` | Starred panel (module `starred`) | `PanelState` | `cargo test -p app starred::` |
| `profile/gallery.rs` | Media gallery overlay | `PanelState`, `MediaState` | `cargo test -p app panels::` |
| `settings/` | `mod.rs` is the registry, `shell.rs` the panel shell, one file per settings section | `SettingsState` | `cargo test -p app settings::` |
| `profile/` | profile panel, contact dock, disappearing messages, business card (the profile dock split into `panel/dock_parts.rs`, `panel/dock_group.rs` and `panel/dock_intents.rs`) | `PanelState` | `cargo test -p app profile::` |
| `live/` | session lifecycle, event handlers per domain in `live/events/`, actions, message model | `SessionState` | `cargo test -p app live::` |
| `rich_ui/` | rich-message surfaces and flows: `pickers.rs`, `menus.rs`, `poll.rs`, `interactive.rs`, the create and confirm dialogs | `ConversationState`, `PanelState` | `cargo test -p app rich_ui::` |
| `call_ui.rs` | the call overlay: incoming-call prompt and in-call controls, driven by backend call events (overlay sections in `call_ui/call_overlay_parts.rs`) | `CallState` | `cargo test -p app call_ui::` |
| `video.rs` | received-video playback: the MP4 demuxer, the OpenH264 decode session, and the worker-thread player | `MediaState` | `cargo test -p app video::` |
| `attach.rs` | the attach flow: portal file picking, staging above the composer, media sends; also the location form and the voice recorder wiring | `ConversationState` | `cargo test -p app attach::` |
| `bug_center.rs` | the bug center panel: the session error log, area and cause classification, copy and GitHub report actions | `ShellState` | `cargo test -p app bug_center::` |
| `connect.rs`, `lock_ui.rs`, `crash_ui.rs`, `tray/`, `update.rs` | entry flows and platform glue, one owner each | `SessionState`, `ShellState` | `cargo test -p app` |
| `debug_ui.rs` | debug banner/inspector, trace ring UI, diagnostic bundle export, JSON state dump, dev-agent protocol channel (FOR_YOUR_AGENT.md) | `DebugState` in `ShellState` | `cargo test -p app debug_ui::` |
| `passkey/`, `connect_passkey.rs` | the passkey link gate: the ceremony seam and platform engine in `passkey/`, the gate's connect-card panel in `connect_passkey.rs`; the pattern is `docs/PLATFORM-FEATURES.md` | `SessionState` (on `LiveSession`) | `cargo test -p app passkey::` |

WP-24 landed the final state split: `state/mod.rs` is now a
thin module root (module declarations and re-exports only), and
its former contents live in sibling files under `state/`:
`args.rs` (CLI arguments, treatment overrides), `layout.rs`
(screens, layout modes, geometry), `prompts.rs` (pairing and
modal prompt choices), `presence.rs` (debug, animation,
presence fetch state), `groups.rs` (group membership and
permissions), `catalog.rs` (catalog, product images, order
dialog), `business.rs` (own business profile form),
`pickers.rs` (update and media pickers), `composer.rs`
(composer drafts and the standing notice), `search.rs` (search
state and the photo editor), `drafts.rs` (poll, event, staged
media and location drafts), `root.rs` (the root `App` struct
and time helpers), `construct.rs` (`App` construction) and
`tests.rs` (the `state::tests` module, path unchanged). The
domain partitions are sibling files of the same directory:
`session.rs` (`SessionState`), `services.rs` (`Services`),
`chatlist.rs`, `conversation.rs`, `panels.rs`, `settings.rs`,
`shell.rs`, `calls.rs` (`CallState`), `media.rs` (`MediaState`),
and `new_chat.rs` (the new-chat and group-create flows). Every
item is re-exported from `state/mod.rs`, so `crate::state::*`
paths are unchanged.

### State contents map (`crates/app/src/state/`)

Every file under `state/`, the types it holds, and where the
type sits. The root `App` struct (in `root.rs`) holds exactly
nine domain fields: `session`, `services`, `chatlist`,
`conversation`, `panels`, `calls`, `settings`, `media`,
`shell`. Domain partitions landed at step 3 (see the legacy
debt section); the WP-24 files hold the former `state/mod.rs`
contents. New state goes into the owning file below, never
into `mod.rs` or `root.rs`.

| File | Holds | Sits as |
|---|---|---|
| `mod.rs` | module root: declarations and `pub(crate)` re-exports only | n/a |
| `root.rs` | `App`, `UnreadDivider`, `now_unix`, `today_string`, `unread_divider_for`, the voice-rate `impl App` block | the root struct |
| `construct.rs` | `App::new` construction from `Args` and stored settings | n/a |
| `construct/construct_parts.rs` | the domain sub-struct literal builders `App::new` assembles | n/a |
| `construct/construct_args.rs` | the `Args` and QA-hook setup helpers `App::new` applies | n/a |
| `session.rs` | `SessionState`, `InteractiveAnswer` | `app.session` |
| `services.rs` | `Services` (egui context, tray runtime, updater, quit latch) | `app.services` |
| `chatlist.rs` | `ChatListState` | `app.chatlist` |
| `conversation.rs` | `ConversationState` | `app.conversation` |
| `panels.rs` | `PanelState` (incl. `new_chat: NewChatState`), `MediaHubState`, `UpdatesState`, `StatusEntry`, `StatusViewer`, `StagedStatusMedia`, `GallerySection`, `ChannelFindFilter`, `upsert_status` | `app.panels` |
| `new_chat.rs` | `NewChatState` | inside `PanelState` |
| `calls.rs` | `CallState`, `CallDialState` | `app.calls` |
| `media.rs` | `MediaState` | `app.media` |
| `settings.rs` | `SettingsState` | `app.settings` |
| `shell.rs` | `ShellState` | `app.shell` |
| `args.rs` | `Args`, `TreatmentOverride`, `resolve_tokens` | parsed once, consumed by `construct.rs` |
| `layout.rs` | `Screen`, `LayoutMode`, the layout geometry constants (`RAIL_WIDTH`, `LIST_PANEL_WIDTH`, `SINGLE_PANE_BREAKPOINT`, and kin), `list_panel_width`, `layout_mode_for_size`, `layout_mode_for_content` | read by the shell |
| `prompts.rs` | `PairMode`, `CodePrompt`, `CodeError`, `MenuChoice`, `UiConfirm` | fields on the domain states that prompt |
| `presence.rs` | `DebugState`, `AnimState`, `PhotoFetchState`, `VoiceFetchState`, `ContactPresence` | fields on `SessionState` / `MediaState` |
| `groups.rs` | `GroupsState`, `GroupPermissions`, `MemberRow`, `ReportedRow`, `NewChatStep`, `NewChatContact` | inside `PanelState` |
| `catalog.rs` | `CatalogState`, `LabelForm`, `ListsCreateDraft`, `ProductImageState`, `ProductImageMap`, `OrderDialog`, `OrderDialogState` | inside `PanelState` |
| `business.rs` | `BusinessState`, `OwnBusinessForm`, `OwnBusinessDayForm`, `OwnBusinessCategoryForm`, `LabelPickerTarget` | inside `PanelState` |
| `pickers.rs` | `UpdateState`, `PickerState` | inside `ShellState` / `MediaState` |
| `composer.rs` | `ComposerState`, `ParkedComposer`, `TextSelection`, `Notice`, `NoticeKind`, the `impl App` notice methods | inside `ConversationState` |
| `search.rs` | `GlobalSearch`, `GlobalHit`, `ChatSearch`, `SearchHit`, `PhotoEditor`, `CropAspect` | inside `ShellState` / `ConversationState` / `MediaState` |
| `drafts.rs` | `PollDraft`, `EventDraft`, `StagedMedia`, `StagedKind`, `StagedSendState`, `LocationDraft` | inside `ComposerState` |
| `tests.rs` | the `state::tests` module (path unchanged) | test only |

### Live sub-map (`crates/app/src/live/`)

The inbound path in one paragraph: each frame,
`events/mod.rs::poll_backend` tops the event queue up from
the backend channel (`events/intake.rs`), drains it into an
`EventBatch` (`batch.rs`), and routes each `BackendEvent`
through `events/mod.rs::apply_event`, which offers it in
order to `sync::try_apply`, `messages::try_apply`,
`groups::try_apply`, `profile::try_apply`, then
`calls::try_apply`; each family claims its own variants and
hands the rest back, and a variant nobody claims trips an
assert. The five canonical lookups: a message event lands in
`events/messages.rs` (mirror filing in `messages/upsert.rs`);
a session lifecycle change in `events/sync.rs` (session
machinery in `session/`); a business sync in
`events/profile.rs` (apply side) and `business.rs` (action
side), state in `state/business.rs` and `state/catalog.rs`;
a media download in `events/messages.rs` plus
`events/messages/landing.rs` and `download.rs`, fetch state
in `media.rs`; a profile update in `events/profile.rs` plus
`profile.rs`, state in `SessionState`.

Root and shared helpers:

| File | Owns | Entry points |
|---|---|---|
| `mod.rs` | module root, `LinkStatus`, `MuteChoice`, shared live constants | the submodule registry below |
| `live_session.rs` | the `LiveSession` value: channels, link state, the live data mirrors, `ArchiveLoad` snapshots | `LiveSession` |
| `live_session_ops.rs` | operations on `LiveSession`: thumb/avatar caches, message index, ephemeral tracking, roster name resolution, the QR connect flow | `LiveSession` methods (`push_message`, `names_resolve`, `take_due_ephemeral`) |
| `batch.rs` | the per-frame `EventBatch`, deferred store writes, tally writes, chat sort cadence | `EventBatch`, `chat_sort_cadence` |
| `budget.rs` | byte budgets for the live mirrors: retention and paging constants, `ByteBudget` | `ByteBudget` |
| `convert.rs` | backend to UI model conversion: chats, messages, kinds, RSVPs, call entries, delivery states | `to_chat`, `to_message_with_flags`, `chat_to_live` |
| `identity.rs` | JID and identifier helpers: numeric IDs, raw/masked identifier detection, phone formatting, `human_error` | `jid_id`, `is_raw_identifier` |
| `labels.rs` | person and privacy labels: reaction counts, person label resolution, privacy audience wording | `resolve_person_label`, `privacy_audiences` |
| `timefmt.rs` | time conversion and formatting: unix timestamps to local days and display strings | `fmt_time`, `fmt_day`, `local_day`, `last_seen_label` |
| `stranded.rs` | store key decisions and stranded data recovery | `key_decision`, `move_stranded_data_aside` |
| `replay.rs` | synthetic first-link sync replay harness for the event pipeline's burst cost (test only) | feeds `poll_backend` |

Session (`live/session/`): start, lifecycle, outbound path.

| File | Owns | Entry points |
|---|---|---|
| `session/mod.rs` | session module root, the staged archive apply state (`PendingArchiveApply`) | `note_window_visibility` |
| `session/start.rs` | session start (fresh or live) and the deferred archive load with its staged snapshot apply | `start_fresh`, `start_live`, `poll_archive_load`, `advance_archive_apply` |
| `session/lifecycle.rs` | lifecycle while live: presence publication, the backend command channel, log out, app-state resync, teardown | `send_backend`, `log_out`, `start_app_state_resync`, `end_live_session`, `request_pair_code` |
| `session/sending.rs` | the outbound message path: quoting, local echoes, sending, sent confirmations, resend of failures | `send_live_text`, `push_local_message`, `apply_message_sent`, `resend_failed_message` |
| `session/passkey_link.rs` | the passkey gate's session plumbing and the in-app ceremony thread | `confirm_passkey_link`, `start_passkey_ceremony`, `poll_passkey_ceremony` |
| `session/archive_load.rs` | archive snapshot loading from the store and apply-slice arithmetic | `load_archive_snapshot`, `archive_slice_len` |
| `session/pending_waits.rs` | the clear, delete and contact-removal waits a session end releases | `release_in_flight_state` helper set |
| `session/session_mirrors.rs` | contact and privacy mirror cleanup at session end | `clear_contact_and_privacy_mirrors` |
| `session/teardown.rs` | per-account status mirror clear at teardown | split out of `lifecycle.rs` |

Events (`live/events/`): one `try_apply` per domain family;
each returns the event unclaimed when it is not theirs.

| File | Owns | Entry point | Contract events consumed |
|---|---|---|---|
| `events/mod.rs` | the inbound drain and dispatch, chat upserts and renames, conversation re-sync | `poll_backend`, `apply_event`, `apply_chat_upsert`, `sync_conversation` | `ChatUpsert`, `ChatRenamed` and every variant routed to the families below |
| `events/batch_steps.rs` | the `finish_event_batch` step helpers: budget, deferral, deferred-write arms | called from `events/mod.rs` | none directly |
| `events/intake.rs` | per-frame intake: the capped channel top-up and the logged chat-row flush | `top_up_event_queue`, `upsert_chats_logged` | none directly (moves events and chat rows) |
| `events/chat_merge.rs` | upsert merge protections: fields an upsert cannot know are preserved | `protect_mute` | none directly (called from the upsert path) |
| `events/receipt_split.rs` | receipt ID chunking for the event drain | `split_receipt_ids` | none directly |
| `events/sync.rs` | session and sync events: pairing, connection lifecycle, sync progress, app-state adoption order | `try_apply` | `Connected`, `ConnectionLost`, `LoggedOut`, `Crashed`, `QrCode`, `QrExpired`, `PairCode`, `SyncProgress`, `SyncCompleted`, `SyncInterrupted`, `AppStateResynced`, `AppStateResyncFailed`, `PasskeyRequired`, `PasskeyConfirmation`, `PasskeyFailed`, `TemporaryBan`, `AccountRestricted`, `MetaAiOffered`, `JoinRequestPending`, `Error` |
| `events/messages.rs` | message events: upserts, receipts, reactions, edits, revokes, media bytes, history pages, status posts | `try_apply` | `MessageUpsert`, `MessageSent`, `MessageEdited`, `MessageRevoked`, `MessageDeletedForMe`, `Receipt`, `ReactionUpdate`, `PollVote`, `EventResponse`, `EventEdited`, `HistoryPageFetched`, `MediaSaved`, `MediaRefreshed`, the media byte/failure family (`PhotoBytes`, `VideoBytes`, `VoiceBytes`, `StickerBytes` and their `*FetchFailed`), the changed family (`MuteChanged`, `PinChanged`, `LockChanged`, `ArchiveChanged`, `ChatReadChanged`, `DisappearingChanged`, `StarChanged`, `FavoritesSync`, `LinkPreviewsChanged`) and the matching `*Failed` action failures |
| `events/messages/landing.rs` | landing handlers for fetched media files and the shared deletion guard | `settle_media_saved`, `settle_video_ready`, `sweep_if_chat_deleted` | called from `messages::try_apply` for `MediaSaved` / `VideoReady` |
| `events/messages/download.rs` | the `MediaDownloadFailed` settle and the one ZIP settle it may perform | `apply_failed` | called from `messages::try_apply` |
| `events/messages/reaction_write.rs` | reaction store-write coalescing, inside a batch and outside one | `record_reaction_write` | called from `messages::try_apply` |
| `events/groups.rs` | group, community and channel events: membership, group info, channel admin and counters | `try_apply` | the `Group*`, `Community*` and `Channel*` families (`GroupMembers`, `GroupInfoSaved`, `ChatCommunity`, `ParticipatingCommunities`, `ChannelFound`, `ChannelFollowed`, `ChannelCountersUpdated`, `ChannelsListed`, and kin) |
| `events/groups/channel_admin.rs` | channel admin and metadata answers, consulted first by the group family | `try_apply`, `try_apply_mute` | `ChannelInfoUpdated`, `ChannelPictureChanged`, `ChannelOwnershipTransferred`, `ChannelAdminDemoted`, `ChannelFollowerMuteSet`, `ChannelMuteSet` and their `*Failed` |
| `events/profile.rs` | profile and identity events: own and business profiles, contacts, presence, avatars, labels, quick replies | `try_apply` | `OwnProfile`, `OwnBusinessProfileFetched`, `BusinessProfileFetched`, `CatalogFetched`, `ContactInfo`, `ContactResolved`, `ContactSaved`, `ContactRemoved`, `SavedContacts`, `PresenceReceived`, `TypingReceived`, `AvatarBytes`, `AvatarChanged`, `Blocklist`, `PrivacyState`, `VerifiedNameResult`, `SenderNamed`, the label and quick-reply families and their `*Failed` |
| `events/profile/identity.rs` | contact identity, username lookup outcomes and blocklist adoption for the profile family | `apply_contact_info`, `apply_blocklist` | called from `profile::try_apply` |
| `events/profile/contact_remove.rs` | contact save-failure and removal outcome handlers | `apply_contact_save_failed`, `apply_contact_removed`, `apply_contact_remove_failed` | called from `profile::try_apply` |
| `events/calls.rs` | call events: signalling, call state, links, history records | `try_apply`, `load_call_history`, `record_ended_call` | `IncomingCall`, `CallChanged`, `CallEndedElsewhere`, `CallMissed`, `CallHistoryRecord`, `CallParticipants`, `CallReaction`, `CallLinkCreated`, `CallLinkPreview`, `CallWaitingRoom`, `CallAudioState`, `CallVideoState`, `CallVideoAu`, `CallVideoFrame` and the `*Failed` family |

Actions, changed-state adoption and the message mirror:

| File | Owns | Entry points |
|---|---|---|
| `actions.rs` | chat actions from menus and panels: favorites, clear/delete, mute durations, contact cards, channel paging, the new-chat lookup | `apply_chat_action`, `apply_favorite`, `open_channel`, `fetch_channel_page` |
| `actions/username_lookup.rs` | the new-chat picker's username lookup dispatch | `start_username_lookup` |
| `favorites.rs` | favorite toggles in live mode: outbound dispatch and rollback of a refused toggle | `begin_favorite_toggle`, `restore_favorite_action` |
| `readmarks.rs` | mark-as-read action (one chat) | `mark_chat_read` |
| `changed/mod.rs` | server-reported chat and message state adoption: module root | the `changed/` files below |
| `changed/chat_state.rs` | the `apply_*_changed` family and its shared write-through, read-state adoption | `apply_mute_changed`, `apply_pin_changed`, `apply_archive_changed`, `apply_chat_read_changed` |
| `changed/deletion.rs` | deletion adoption: deleted and cleared chats, delete-for-me, and the restores | `apply_chat_deleted`, `apply_chat_cleared`, `apply_message_deleted_for_me`, `restore_chat_action` |
| `messages/mod.rs` | message-level mirror work: module root | the `messages/` files below |
| `messages/upsert.rs` | the message upsert: filing one incoming or echoed message into the mirror, archive and open conversation | `apply_message_upsert` |
| `messages/upsert_parts.rs` | the `apply_message_upsert` step helpers: placement, preview, echo collapse | called from `messages/upsert.rs` |
| `messages/mirror.rs` | mirror bookkeeping around upserts: chat sorting, reactions, receipt pruning, flags, view-once, revokes, typing | `sort_live_chats`, `apply_revoke`, `set_typing` |
| `messages/polls_events.rs` | poll and event mirror work: votes, responses, edits, retractions, tally persistence | `apply_poll_vote`, `apply_event_response`, `apply_event_edit` |
| `business.rs` | business surfaces' live wiring: the apply side of business, label and quick-reply events, the matching user actions, archive write-through | `submit_label_editor`, `set_chat_label`, `commit_own_business_field`, `quick_reply_matches` |
| `media.rs` | media state: photo, sticker, video and voice fetch and playback bookkeeping, avatars, verified badges | `ensure_photo_fetch`, `ensure_avatar`, `toggle_voice`, `video_tile` |
| `profile.rs` | own profile and privacy: the profile save path, privacy state and cycling, member row resolution, read engagement | `open_my_profile`, `save_my_profile_in_place`, `cycle_privacy`, `mark_selected_chat_read` |
| `comment.rs` | channel comments on community announcement posts: the announcement gate, comment target resolution, the comment send with local echo | `send_live_comment`, `live_comment_target` |
| `restriction.rs` | account restriction notices: wording and presentation as a shell error notice | `apply_account_restricted`, `restriction_message` |

Live test files (each pins the behavior named; harness
helpers live in `events/burst_drain_tests/mod.rs` and
`events/chat_state_routing_tests/mod.rs`):

| File | Pins |
|---|---|
| `actions/channel_admin_tests.rs` | channel admin operations and channel creation |
| `actions/channel_directory_tests.rs` | the channel directory ask latch and its failure banner detail |
| `changed/star_pin_tests.rs` | the changed-state adoption family (star, pin, mute, lock, delete and their failures) |
| `events/burst_drain_tests/mod.rs` | the burst-drain harness root and shared event builders |
| `events/burst_drain_tests/burst_archive_tests.rs` | burst drain: archive, delete, edit, pin, revoke and star landings |
| `events/burst_drain_tests/landing_sends_tests.rs` | burst drain: sends, send failures, call and avatar landings |
| `events/burst_drain_tests/media_fetch_tests.rs` | burst drain: media fetch bytes and failures |
| `events/burst_drain_tests/receipts_presence_tests.rs` | burst drain: receipts, presence, typing, contacts, group pictures |
| `events/burst_drain_tests/status_audience_tests.rs` | burst drain: status, privacy audience and call state |
| `events/burst_drain_tests/sync_roster_tests.rs` | burst drain: sync lifecycle and roster naming |
| `events/burst_drain_tests/username_tests.rs` | username lookup outcomes in the burst drain |
| `events/chat_state_routing_tests/mod.rs` | the chat-state routing harness root |
| `events/chat_state_routing_tests/call_controls_tests.rs` | call controls routing |
| `events/chat_state_routing_tests/catalog_media_tests.rs` | catalog and business media routing |
| `events/chat_state_routing_tests/channel_info_layout_tests.rs` | channel info and layout routing |
| `events/chat_state_routing_tests/dead_channel_snapshot_tests.rs` | dead channel and session snapshot routing |
| `events/chat_state_routing_tests/dispatch_session_tests.rs` | dispatch and session routing |
| `events/chat_state_routing_tests/engagement_and_server_chat_tests.rs` | engagement and server-reported chat state routing |
| `events/chat_state_routing_tests/event_edit_tests.rs` | event edit and poll vote routing |
| `events/chat_state_routing_tests/flush_failure_tests.rs` | chat-row flush failure handling |
| `events/chat_state_routing_tests/flush_preview_tests.rs` | flush and preview routing |
| `events/chat_state_routing_tests/gather_toggles_tests.rs` | gather and toggle routing (blocklist, lock, mute, media) |
| `events/chat_state_routing_tests/profile_settings_tests.rs` | profile and settings routing |
| `events/chat_state_routing_tests/unread_history_tests.rs` | unread and history routing |
| `events/community_query_tests.rs` | community query answers replacing the tag-derived sets |
| `events/favorite_tests.rs` | the favorite toggle's outbound path and rollback |
| `events/media_landing_tests.rs` | media landing after chat deletion; rejected privacy exception edits |
| `events/own_profile_proof_tests.rs` | the stale own-profile read proof |
| `events/passkey_gate_tests.rs` | the passkey gate event flow |
| `events/presence_tests.rs` | own-presence publication and recording chat-state discipline |
| `events/reaction_batch_tests.rs` | reaction write ordering inside one event batch |
| `events/remove_contact_tests.rs` | the remove-contact flow's event side |
| `events/restriction_tests.rs` | the account restriction notice presentation |
| `events/settle_regression_tests.rs` | step-5a settle regressions (call mute restore, ZIP document wait) |
| `events/profile/link_previews_tests.rs` | link preview change handling |
| `messages/mirror_pruning_tests.rs` | mirror receipt pruning, polls and reactions |
| `messages/poll_quiz_tests.rs` | quiz poll drafts from the live composer |
| `messages/reaction_tests.rs` | reaction mirror application |
| `session/archive_apply_tests.rs` | the staged archive apply across polls |
| `session/archive_slice_tests.rs` | archive apply slice boundary arithmetic |
| `session/qr_gate_tests.rs` | the pairing QR gate and payload lifecycle |
| `session/start_fresh_tests.rs` | fresh-start stranded data handling |

The split steps through step 9 have landed: `chatlist/` and
`shell/` (step 6, without `chatlist/archived.rs`: archived is a
filter mode of the one list, drawn by the same row loop; and
without `shell/effects.rs`: the Effect queue was deferred at
step 2, so there is no enum to move yet), `settings/shell.rs`
(step 7), and the destination panels under `panels/` (step 7:
status, channels, communities, calls, starred; the panel files
keep their pre-split module names via #[path] attributes in
main.rs, so call sites and test paths are unchanged). The
backend (step 8) and store (step 9) layouts are in their own
sections below.

## Backend modules (layer 2, step 8)

Step 8 split the three backend monoliths along the contract and
per-domain seams; `lib.rs` re-exports the full public API, so
the app crate is unchanged.

| Area | Layout | Owns |
|---|---|---|
| `contract/` | `mod.rs`, `commands.rs`, `events.rs`, `types.rs` | the `BackendCommand` / `BackendEvent` contract and the `Live*` types the app consumes |
| `downloads.rs` | one file at the crate root | downloaded-media file naming, eviction, and per-chat/per-message removal |
| `whatsapp/session/` | `mod.rs` (setup, event wiring, the dispatch loop), `dispatch.rs` (router + core commands), `dispatch_messages.rs`, `dispatch_media.rs`, `dispatch_calls.rs`, `dispatch_status.rs`, `tests.rs` | the live session driver; command arms live in the per-domain `try_handle_*` handlers, which return the command unclaimed when it is not theirs |
| `whatsapp/` domain modules | `privacy.rs`, `status_privacy.rs`, `groups.rs`, `community.rs`, `channels.rs`, `channel_mex.rs`, `business.rs`, `profile.rs`, `heal_titles.rs`, `send_queue.rs`, `reupload.rs`, `contact_ops.rs`, `history_page.rs`, `session_helpers.rs` | the session command handlers and helpers for one domain each, called from the session router |
| `whatsapp/translate/` | `mod.rs`, `messages.rs`, `profile.rs`, `groups.rs`, `calls.rs`, `tests/` | protocol-to-contract translation per payload domain |
| `fake/` | `mod.rs` (the `FakeBackend` run loop and router), `messages.rs`, `chats.rs`, `channels.rs`, `calls.rs`, `groups.rs`, `group_permissions.rs`, `community.rs`, `business.rs`, `profile.rs`, `contacts.rs`, `status.rs`, `poll_quiz.rs`, `env.rs`, `png.rs`, `tests.rs` | the scripted fake backend, one fixture/handler file per domain |

The session and fake run loops share one shape: a thin driver
owns the loop state (a `SessionCtx` / `FakeCtx`), and each
domain handler takes the context plus the command and either
handles it or hands it back unclaimed.

Split plans for successor files still over 1,500 lines (rule
6): `contract/events.rs` (2,257) and `contract/types.rs` (1,797) are flat enum/type catalogs; if they grow past their
ceilings they split per domain (chats, calls, business) along
the `commands.rs` grouping. `fake/messages.rs` (3,324) splits
per fixture family (scripted chats, stress, friend threads) if it
grows. `whatsapp/translate/messages.rs` (2,866) splits the
history-sync payload path from the live-message path if it
grows. `whatsapp/util.rs` (2,909) and `whatsapp/calls.rs`
(1,768) predate step 8; WP-24 split them along their own
seams (below). `panels/calls.rs` (1,652) splits the new-call
picker, then the create-link dialog, into their own files if
it grows past its ceiling.

| Area | Layout | Owns |
|---|---|---|
| `whatsapp/util/` | `mod.rs` (cache locking, latest-task slot, message targets, JID parsing), `secrets.rs`, `download.rs`, `refs.rs`, `meta.rs`, `fields.rs`, `tests.rs` | the shared whatsapp helpers per subject; `mod.rs` re-exports every item, so `super::util::*` paths are unchanged |
| `whatsapp/calls/` | `mod.rs` (call slots, incoming-offer translation, call adoption), `setup.rs`, `video.rs`, `pump.rs`, `tests.rs` | voice call signalling per subject; `mod.rs` re-exports every item, so `super::calls::*` paths are unchanged |

## Store modules (layer 1, step 9)

Step 9 split the store monolith per entity; `lib.rs` keeps the
crate root (the error type, the encryption entry points, the
shared message payload type, the flag constants, the `Store`
struct and its counters, and the crate's test module, which is
most of the file's remaining lines) and re-exports the public
API, so callers are unchanged.

| File | Owns |
|---|---|
| `schema.rs` | schema version, the migration ladder, the open path, and the one-time maintenance passes (freelist purge, view-once caption scrub, deleted-space reclaim) |
| `messages.rs` | the message write path (the single owner of the drain path) and message reads: upserts, row decoding, deletes, flag and ref updates, tallies, delivery and reaction writes, starred reads |
| `chats.rs` | chat rows and renames, favorites, labels, quick replies, the call history, and the JSON export |
| `search.rs` | the global message search and its `SearchHit` type |
| `media.rs` | profile picture rows and the sticker references derived from archived messages |
| `settings_kv.rs` | the `store_meta` key-value settings: blocked chats, sticker favorites, recent-sticker removal cutoffs |

Six helper methods are `pub(crate)` because a sibling module
(or the crate-root test module) calls them across the new file
boundaries: `Store::init`, `Store::scrub_view_once_captions_once`,
`Store::reclaim_deleted` and `Store::checkpoint_truncate`
(schema), `Store::parse_message_data` (messages), and
`Store::set_meta_raw` (settings_kv). No public signature
changed. Split plan for the one successor file over 1,500
lines (rule 6): `messages.rs` (1,594) splits the read path
(messages, newest, before, reporting, starred) from the write
path if it grows past its ceiling.

## Platform seam

Platform-specific code lives behind a small contract, one
module per platform, with a no-op module as a deliberate
sibling. Shared files contain no per-OS cfg branches beyond
module selection. The rule for new platform work: a new
platform is a new module file plus one module declaration
at the seam, never a new cfg branch inside a shared file,
and never a second copy of the shared decision logic.

The two landed seams:

| Seam | Contract | Modules |
|---|---|---|
| `crates/app/src/tray/` | the `TrayBackend` trait in `tray/mod.rs`; `mod.rs` also owns every platform-neutral decision (hide verification, the close decision, the frame step) exactly once | `linux.rs` (ksni over D-Bus), `windows.rs` and `macos.rs` (tray-icon), and the no-op frame step, which lives at the bottom of `mod.rs` as a cfg-gated `impl App`: it cannot move to a `noop.rs` sibling without a new `implapp` manifest entry, and the ratchet forbids new entries, so the no-op stays in the root by recorded exception |
| `crates/camera/src/` | the public API in `lib.rs` (`Camera`, `Frame`, `FrameOutcome`, unchanged by the split) | `v4l2.rs` (Linux), `windows.rs` (Media Foundation), `macos.rs` (AVFoundation), `noop.rs` (every other platform: `open_first` answers the no-camera sentence) |

DX-09 landed the camera split. The moved code is verbatim:
the only edits inside moved bodies are the module gates
replacing the per-item cfg attributes, and two visibility
widenings the module boundary forces (`queue` is
`pub(crate)` in `v4l2.rs` and `windows.rs`, as it already
was in `macos.rs`, and `WinState` is `pub(crate)`, as
`macos::Backend` already was). One gate narrowed on
purpose: the V4L2 backend previously compiled on every
target that was not Windows or macOS; it is Linux code
(V4L2, `/dev/video*`), so it is now gated on Linux, and
other Unix targets get the no-op instead of a Linux
backend they cannot run. The supported platforms (Linux,
Windows, macOS; the CI matrix) are unchanged. Successor
mapping for the manifest: the `bigfn` entry for
`negotiate` moved from `crates/camera/src/lib.rs` to
`crates/camera/src/v4l2.rs` at the same ceiling (110);
no ceiling was raised.

Outside the two seams, platform code is confined to
single-purpose modules that are platform glue by
definition: `crates/macos-url` (a macOS-only crate),
`crates/app/src/autostart.rs`, `crates/app/src/deep_link.rs`,
`crates/app/src/passkey/` (its own seam in miniature:
`engine.rs` is the Linux engine and the unsupported
engine in `mod.rs` is its no-op sibling; DX-10 codifies
that pattern),
`crates/ui-kit/src/emoji_font.rs` (per-OS font lookup),
and the per-OS branches in `crates/app/src/main.rs`,
`crates/app/src/settings/notifications.rs`, and
`crates/core/src/update.rs`. A change that needs a new
cfg branch in a shared file outside this list belongs
behind one of the seams, or in a new seam of the same
shape, instead.

Cross-checks for the seam, run from a Linux host with the
cross targets installed (`rustup target add
x86_64-pc-windows-gnu aarch64-apple-darwin`):

```bash
cargo check -p camera --target x86_64-pc-windows-gnu
cargo check -p camera --target aarch64-apple-darwin
```

`scripts/check-change.sh --platform` runs both as gating
legs, plus the workspace Windows GNU cross-check
(`cargo check --workspace --target x86_64-pc-windows-gnu`)
as a report-only leg: the full app does not cross-check
for Windows yet (the sqlcipher/OpenSSL gap, owned by the
platform program), and the leg prints that status honestly
instead of hiding it or failing every preflight for it.
When the platform program closes the gap, the leg starts
gating.

## Interface rules

1. A feature module mutates only its own domain state partition.
   Reading another domain's state goes through a query method the
   owning domain exposes; writing another domain's fields is
   forbidden.
2. Cross-domain effects travel as typed `Effect` values returned to
   the shell, which executes them. Feature code never calls another
   feature module's functions directly. (The `Effect` enum arrives
   at modularization step 2; from that step the fence checks that
   feature modules do not import each other.)
3. No new `impl App` blocks. Feature logic is free functions or
   `impl` on the domain state struct:
   `fn draw(state: &mut ChatListState, svc: &Services, t: &Tokens, ui) -> Vec<Effect>`.
4. `ui-kit` knows nothing about `App`, `Services`, or the backend.
5. Locale strings are per domain: `crates/app/locales/<domain>.toml`
   (from step 1). Adding a key edits the domain's own file only.
   The Indonesian translation mirrors the same split one level
   down (`crates/app/locales/id/<domain>.toml`) for the six
   domains it covers (there is no `id/calls.toml` yet; those keys
   fall back to English); the fence counts the seven top-level
   source files, and the i18n tests hold the translations to the
   same key ownership.
6. New `.rs` files over 1,000 lines (production) or 2,500 lines
   (dedicated test files) cannot land; see the fences. A file over
   1,500 lines must carry a split plan in this document.

## Fences (scripts/check-modules.sh)

Where the fences run: locally with `scripts/check-modules.sh`,
in CI by the `fences` job in `.github/workflows/ci.yml`, and
before merge through the change preflight
(`scripts/check-change.sh`, CONTRIBUTING.md section 4), which
runs the fences plain and with `--ratchet` against the change's
merge-base and reports inherited drift separately from
violations the change itself introduces.
That workflow is manual-dispatch only (owner rule for this
repository), so the fences run on every manual dispatch. The
`--ratchet <base-ref>` comparison is a local / pre-push gate run
against the change's own base; a manual dispatch has no
per-change base ref, so CI runs the plain fence pass, which
enforces every ceiling in the manifest directly. Exit code 1
with named violations when any fence fails.

| Fence | Rule | Number |
|---|---|---|
| File length | production `.rs` ceiling | 1,000 lines |
| File length | dedicated test file ceiling | 2,500 lines |
| Function length | new function ceiling (brace count; clippy is the backstop) | 100 lines |
| Function length | clippy `too_many_lines`, denied via workspace lints | threshold in `clippy.toml` |
| Function complexity | clippy `cognitive_complexity`, denied via workspace lints | threshold in `clippy.toml` |
| `impl App` | allowed only in the frozen legacy manifest set | shrink-only |
| Root `App` fields | allowed only in the frozen baseline field list; new state goes to the owning domain partition | shrink-only |
| Domain state fields | the field set of each partitioned domain struct (`SessionState`, `Services`, and the step 3b/3c structs as they land) is frozen in the manifest (`statefield` entries); a new field needs the same review as a new root field | shrink-only, active from step 3a |
| Oversize legacy files/functions | per-entry ceilings in `scripts/module-fences-manifest.txt` | shrink-only |
| Dependency direction | ui-kit code (widgets, icons, doodle, emoji_font, anim, motion, theme) must not reference state, live, shell, or feature modules; since step 4 the code lives in `crates/ui-kit`, so the crate boundary enforces this and its dependencies are restricted to the allowlist in `scripts/module-fences.conf` | allowlist, active from step 4 |
| Locale domains | `crates/app/locales/` holds exactly the seven domain files (`common`, `shell`, `chatlist`, `conversation`, `calls`, `panels`, `settings`); every key's first segment belongs to its file's domain (mapping in `scripts/check_modules.py`); no key defined twice | active from step 1 |

RATCHET RULE (owner directive): every number above, every
threshold in `clippy.toml`, and every ceiling in the manifest may
only ever decrease. `scripts/check-modules.sh --ratchet <base-ref>`
verifies this against a base commit; it runs locally and
pre-push, against the change's own base (CI runs the plain fence
pass, per "Where the fences run" above). Loosening any limit
requires the repository owner's explicit approval.

Trunk re-baseline (8 Dec 2026, owner-approved): merges had
drifted main to 98 fence violations against the manifest
(33 files and 38 functions over their ceilings, 6 new oversize
files, 14 new oversize functions, 2 new `impl App` files, and
5 new domain state fields), so the manifest ceilings were
reset once to the measured sizes on trunk, in the same pass
tightening what had shrunk (3 file and 35 function ceilings
lowered; 17 stale `bigfn` and 8 stale `statefield` entries
removed). No limit in `scripts/module-fences.conf` or
`clippy.toml` changed. The manifest header records the
re-baseline; from that baseline the ratchet rule above applies
again in full, and `--ratchet` against pre-re-baseline refs
reports the reset as loosening by design.

Tightening schedule: each modularization split step lowered the
clippy thresholds to the new measured maximum of the tree and
removed or lowered the manifest entries for the files it split.
The entries that remain at program end are the standing legacy
ceilings; successor files over 1,500 lines carry split plans in
the module sections above.

Split successors: when a step splits a manifest file, the file's
entries are replaced by entries for the successor files at their
measured sizes (the moved code keeps its per-function ceilings;
the split itself is not growth). A successor swap may add entries
and will flag under `--ratchet` against the pre-split base; the
step record carries the mapping. No successor entry may exceed
the size of the code that moved into it, and every successor
entry only shrinks from there.

## Legacy debt at step 0 (measured on the nui base)

- 43 production/test files over their ceiling, the largest
  `crates/app/src/live/events.rs` at 26,491 lines (split: step 2),
  `crates/app/src/state.rs` at 5,952 (step 3), `crates/app/src/bubble.rs`
  at 4,764 (step 5), `crates/backend/src/lib.rs` at 6,853,
  `crates/backend/src/whatsapp/translate.rs` at 7,272, and
  `crates/backend/src/fake.rs` at 9,228 (step 8),
  `crates/store/src/lib.rs` at 6,856 (step 9).
- 56 files contain `impl App` blocks (frozen set in the manifest;
  the count includes the path-qualified `impl crate::state::App`
  form used across `live/` and `motion.rs`, which a plain text
  search undercounts).
- The root `App` struct carries 238 fields (frozen set in the
  manifest; partitioned at step 3). Step 3a landed: `state.rs`
  became `state/mod.rs` (5,676 lines) plus `state/session.rs`
  and `state/services.rs`; the root struct now carries 175
  fields, 58 of them moved to `SessionState` and 7 to
  `Services`. The full field mapping is in
  `docs/STATE-FIELDS.md`. Steps 3b and 3c partition the rest.
  One documented scaffolding cost: `App::new` measures 664
  lines against its 660 ceiling (the two nested constructor
  literals add four header/closer lines); its manifest entry
  moved to the `state/mod.rs` path at the measured size.
  Step 3b landed: `state/chatlist.rs`, `state/conversation.rs`,
  and `state/panels.rs` hold 13 + 56 + 47 more fields; the root
  struct is down to 62 fields. Step 3c completed the partition:
  `state/settings.rs` (26 fields), `state/shell.rs` (28),
  `state/calls.rs` (the `CallState`, renamed from `CallsState`),
  and `state/media.rs` (`MediaState`, which also absorbed the
  root `recorder` field). The root `App` struct now holds
  exactly the nine domain fields: session, services, chatlist,
  conversation, calls, panels, settings, media, shell.
  Measurement rule (learned at 3b): access-path lengthening
  makes rustfmt reflow lines, so a step's manifest entries are
  re-measured on the final formatted tree, never before the
  formatting pass; entries corrected this way are reflow
  corrections, not code growth, and the step record lists them.
- Functions over 100 lines: 131 by the fence's brace-count measure,
  the largest `draw_profile_dock` at about 1,809 lines (frozen
  per-function ceilings in the manifest; split with their owning
  steps).
- Two legacy ui-kit seed dependency references (manifest `uidep`
  entries): `widgets/buttons.rs` test code and `motion.rs` read
  `crate::state`; both were removed at step 4, when the seed code
  moved into `crates/ui-kit` (the `impl App` block stayed in the
  app's motion facade; the buttons test pins the rail width with
  a local constant). The `uidep` manifest section is now empty.
- Step 4 allowlist note (the dependency-direction change the
  fence config requires a note for): `UIKIT_ALLOWED_DEPS` gained
  `unicode-segmentation` (UAX #29 grapheme boundaries for the
  ellipsize helpers in `widgets/indicators.rs`) and `image`
  (bundled-icon decoding in `widgets/brand.rs`). Both are pure
  support libraries; ui-kit still knows nothing about App,
  state, or the backend.
- Phase 1 CodeRabbit fix wave allowlist note (the same
  dependency-direction change): `UIKIT_ALLOWED_DEPS` gained
  `skrifa`, so `emoji_font.rs` can parse a candidate system
  emoji font with the parser egui's own rasterizer uses and
  skip a corrupt file instead of registering it unchecked.
  skrifa is a pure font-parsing library already in the tree
  as egui's dependency; ui-kit still knows nothing about App,
  state, or the backend.
- Phase 1 CodeRabbit fix wave successor swaps (the same
  pattern as step 4's media_hub split; no ceiling was
  raised): the status panel state (`UpdatesState` and its
  entry/viewer types, plus the decode-negative cache that
  sat beside it) moved from `state/mod.rs` to
  `state/panels.rs`, and `upsert_status` moved from
  `panels/status.rs` to join it; `live/session.rs` shed
  `live/session/archive_load.rs` (the archive snapshot
  read and the apply-slice arithmetic) and
  `live/session/teardown.rs` (the status mirror clear);
  `live/events/messages.rs` shed
  `live/events/messages/reaction_write.rs` (reaction
  store-write coalescing); `live/events/mod.rs` shed
  `live/events/chat_merge.rs` (the upsert mute merge) and
  `live/events/intake.rs` (the capped channel intake and
  the logged chat-row flush); two proof tests moved out
  of the legacy test files into
  `live/events/reaction_batch_tests.rs` and
  `live/events/own_profile_proof_tests.rs`, and the voice
  waveform tests moved from `conversation/bubble/mod.rs`
  to `conversation/bubble/voice.rs`, the geometry's home.
  The `shell/viewer.rs` manifest file entry was removed:
  the file is back under the default ceiling, so the
  legacy entry went stale.
- RIF-129 giant-function splits (successor swaps, no ceiling
  raised): the six largest functions were split into helper
  modules with identical behavior: `draw_profile_dock` into
  `profile/panel/dock_parts.rs`, `panel/dock_group.rs` and
  `panel/dock_intents.rs`; `draw_chat_list_body` into
  `chatlist/list_body_parts.rs` and `chatlist/list_body_rows.rs`;
  `finish_event_batch` into `live/events/batch_steps.rs`;
  `draw_call_overlay` into `call_ui/call_overlay_parts.rs`;
  `App::new` into `state/construct/construct_parts.rs` and
  `state/construct/construct_args.rs`; `apply_message_upsert`
  into `live/messages/upsert_parts.rs`. Every helper measures
  at most 100 lines. The `state/construct.rs` and
  `profile/panel.rs` manifest file entries were removed: both
  files are back under the default ceiling, so the legacy
  entries went stale.
