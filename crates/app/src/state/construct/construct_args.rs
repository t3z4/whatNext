use super::*;
use crate::state::App;

pub(crate) fn apply_early_args(app: &mut App, args: &Args) {
    app.load_persisted_state();
    // The persisted load recorded any stored language
    // choice; resolve the UI locale now (stored choice,
    // then the system language), before the first frame
    // looks a string up.
    crate::i18n::activate();
    app.shell.tokens = app.base_tokens();
    crate::update::cleanup_stale_backup();
    if !args.live {
        // Demo data exercises the chat list's two transient row states: Alex is typing in the
        // Sunrise Yoga Club group, and a draft is parked in the Maple Street Neighbors group.
        app.session.typing_names.insert(3, "Alex".to_owned());
        app.conversation
            .composer
            .chat_drafts
            .insert(6, "Can we move the block cleanup to Saturday?".to_owned());
    }
    if app.shell.debug.mode {
        core::debug::set_debug(true);
        app.trace_push("ui", "debug mode on (banner + inspector + tracing)", None);
    }
}

pub(crate) fn apply_live_args(app: &mut App, args: &Args, egui_ctx: &egui::Context) {
    if args.live {
        app.start_live(egui_ctx, args.fake_backend, args.fake_linked);
        if !args.screen_explicit {
            // A plain launch lands on the link screen until the backend reports a linked session; the
            // Connected event then moves to Chats on its own (see live.rs). An explicit --screen always wins.
            app.shell.screen = Screen::Connect;
            // Session-restore gate: with a stored session, the link screen's
            // pairing composition must never paint, not even for one frame: the shell
            // holds the first paint on the restoring spinner until the backend's outcome is known. A start failure owns the connect screen instead.
            if app.session.stored_session
                && app.session.live_start_error.is_none()
                && app.session.live.is_some()
            {
                app.session.restore_gate = Some(std::time::Instant::now());
            }
        }
    }
}

pub(crate) fn apply_demo_session_arg(app: &mut App, args: &Args) {
    // QA hook (--demo-session): the in-app demo exactly as
    // the connect screen's faded entry opens it, banner and
    // exit included, for screenshots. Demo and fake runs
    // only: a real linked session is never replaced by it.
    if args.demo_session && !args.live {
        app.enter_demo_session();
    }
    // QA seed (WHATNEXT_QA_ACCOUNTS=Label One,Label Two):
    // stored slots for the switcher capture, demo/fake only.
    if !args.live {
        if let Ok(labels) = std::env::var("WHATNEXT_QA_ACCOUNTS") {
            app.session.known_accounts = labels
                .split(',')
                .enumerate()
                .map(|(i, label)| crate::state::AccountSlot {
                    id: if i == 0 { "default".to_owned() } else { format!("account-{}", i + 1) },
                    label: label.trim().to_owned(),
                })
                .collect();
        }
    }
}

pub(crate) fn apply_fake_backend(app: &mut App, args: &Args) {
    if args.fake_backend {
        // QA seeds for the connect screen's failure and
        // logged-out states (rig scenarios
        // `connect-start-failed` and `connect-logged-out`):
        // neither state is reachable from a clean fake
        // start, so the rig asks for them by name. Both
        // seed exactly the state the real paths produce, and
        // both are inert unless the toggle is set.
        if std::env::var_os("WHATNEXT_FAKE_START_ERROR").is_some() {
            // The key failure a real start reports, with a
            // fixed detail so the capture is deterministic.
            // No session exists behind it, and the notice
            // matches it, so the connect screen suppresses
            // the banner over the prompt exactly as it does
            // for a real failure. The spawned fake backend
            // is shut down first, so no orphan keeps
            // running behind the seeded state.
            let message = "whatNext could not unlock your saved chats, so it did not connect. The unlock key stored on this device could not be read (the key file could not be read). Nothing was changed. Make the key available again (the key file in the app data folder, or unlock your keyring) and try connecting again.".to_owned();
            app.send_backend(backend::BackendCommand::Shutdown);
            app.session.live = None;
            app.session.live_start_error = Some(message.clone());
            app.shell.notice = Some(crate::state::Notice::error(message));
        }
        if std::env::var_os("WHATNEXT_FAKE_START_FRESH_DIALOG").is_some()
            && app.session.live_start_error.is_some()
        {
            // The dialog the failed-start prompt's Start
            // fresh button parks (rig scenario
            // `connect-start-fresh-dialog`): exactly the
            // parked confirm the real button click leaves
            // behind, so the capture shows the dialog over
            // the retry prompt. Inert unless the toggle is
            // set, and only on top of a seeded start
            // failure, never on a clean start.
            app.shell.ui_confirm = Some(crate::state::UiConfirm::StartFresh);
        }
        if std::env::var_os("WHATNEXT_FAKE_LOGGED_OUT").is_some() {
            // The state the logout path leaves behind: no
            // session, the logged-out flag set. The connect
            // screen starts a fresh link from here on its
            // own, so the capture shows the plain login
            // page the relink lands on. The spawned fake
            // backend is shut down first, like a real
            // logout does.
            app.send_backend(backend::BackendCommand::Shutdown);
            app.session.live = None;
            app.session.logged_out = true;
        }
    }
}

pub(crate) fn apply_status_args(app: &mut App, args: &Args) {
    if args.calls_join_link_preview {
        // QA hook: resolve the seeded fake call link, so
        // the screenshot captures the join dialog's preview
        // state once the backend's answer lands.
        app.start_call_link_preview();
    }
    if args.status_viewer && !app.session.live_mode {
        // QA hook: seed a two-item demo run from one
        // author and open the viewer on its first item,
        // so screenshots can reach the viewer without
        // clicking through the panel. Demo mode only:
        // the seeded statuses are rig fixtures and never
        // enter a live session.
        let now = now_unix() as i64;
        for (id, body, ago) in [
            ("qa-status-1", "First seeded status", 900),
            ("qa-status-2", "Second seeded status", 300),
        ] {
            app.apply_status_received(backend::LiveStatus {
                id: id.to_owned(),
                author_jid: "628111@s.whatsapp.net".to_owned(),
                author_name: Some("Sarah".to_owned()),
                body: body.to_owned(),
                timestamp: now - ago,
                from_me: false,
                kind: backend::LiveMessageKind::Text,
                background_argb: Some(0xFF00_A884),
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            });
        }
        app.open_status_viewer(Some("628111@s.whatsapp.net".to_owned()), false, 0);
    }
    if args.status_feed && !app.session.live_mode {
        seed_status_feed_demo(app);
    }
    if args.status_composer && !app.session.live_mode {
        // QA hook: open the full-screen status composer on
        // its empty coloured stage, so screenshots can
        // reach it without clicking through the panel.
        // Demo mode only.
        app.panels.updates.composer_open = true;
    }
    if let Ok(surface) = std::env::var("WHATNEXT_STATUS_COMPOSER_SURFACE") {
        // QA hook: open the composer on one named surface
        // (emoji sheet, privacy sheet, contact picker, or a
        // staged photo) for screenshots. The picker seeds
        // two fake contacts so its chips render; the media
        // surface stages a bundled demo photo.
        app.panels.updates.composer_open = true;
        match surface.as_str() {
            "emoji" => app.panels.updates.composer_emoji_open = true,
            "privacy" => {
                app.panels.updates.status_privacy_mode = "except".to_owned();
                app.panels.updates.composer_privacy_open = true;
            }
            "picker" => {
                app.panels.updates.status_privacy_mode = "except".to_owned();
                app.panels.updates.composer_privacy_open = true;
                app.panels.updates.privacy_picker_draft = vec![
                    "10000000001@s.whatsapp.net".to_owned(),
                    "10000000042@s.whatsapp.net".to_owned(),
                ];
                app.panels.updates.composer_picker = Some("except".to_owned());
            }
            "media" => {
                let bytes = include_bytes!("../../../assets/demo-avatars/sarah-miller.png");
                app.panels.updates.staged = Some(crate::state::StagedStatusMedia {
                    kind: backend::MediaKind::Photo,
                    name: "sarah-miller.png".to_owned(),
                    data: bytes.to_vec(),
                    mime: "image/png".to_owned(),
                    thumbnail: bytes.to_vec(),
                    seconds: 0,
                });
            }
            _ => {}
        }
    }
}

/// Seed the demo status feed for the --status-feed QA hook.
pub(crate) fn seed_status_feed_demo(app: &mut App) {
    // QA hook: seed a demo feed and stay on the panel,
    // so screenshots can show the feed rows (segmented
    // rings, time-only subtitles, Recent/Viewed split)
    // and the empty-state ovals without opening the
    // viewer. Demo mode only: the seeded statuses are
    // rig fixtures and never enter a live session.
    let now = now_unix() as i64;
    for (id, jid, name, body, ago) in [
        ("qa-feed-s1", "628111@s.whatsapp.net", "Sarah", "First seeded status", 900),
        ("qa-feed-s2", "628111@s.whatsapp.net", "Sarah", "Second seeded status", 300),
        ("qa-feed-s3", "628111@s.whatsapp.net", "Sarah", "Third seeded status", 60),
        ("qa-feed-e1", "628222@s.whatsapp.net", "Emma", "Seeded status", 7_200),
        ("qa-feed-l1", "628333@s.whatsapp.net", "Liam", "Viewed already", 10_800),
    ] {
        app.apply_status_received(backend::LiveStatus {
            id: id.to_owned(),
            author_jid: jid.to_owned(),
            author_name: Some(name.to_owned()),
            body: body.to_owned(),
            timestamp: now - ago,
            from_me: false,
            kind: backend::LiveMessageKind::Text,
            background_argb: Some(0xFF00_A884),
            reactions: Vec::new(),
            my_reaction: None,
            photo_ref: None,
            photo_thumbnail: None,
            video_ref: None,
            video_thumbnail: None,
            poster_ref: None,
            video_width: None,
            video_height: None,
        });
    }
    for (id, body, ago) in [
        ("qa-feed-m1", "My first seeded status", 1_800),
        ("qa-feed-m2", "My second seeded status", 600),
    ] {
        app.apply_status_received(backend::LiveStatus {
            id: id.to_owned(),
            author_jid: String::new(),
            author_name: None,
            body: body.to_owned(),
            timestamp: now - ago,
            from_me: true,
            kind: backend::LiveMessageKind::Text,
            background_argb: Some(0xFF00_A884),
            reactions: Vec::new(),
            my_reaction: None,
            photo_ref: None,
            photo_thumbnail: None,
            video_ref: None,
            video_thumbnail: None,
            poster_ref: None,
            video_width: None,
            video_height: None,
        });
    }
    // Liam's run is fully viewed, so it files under
    // Viewed; Sarah's oldest is viewed, so her ring
    // mixes one viewed segment with two unviewed ones.
    app.panels.updates.viewed.insert("qa-feed-l1".to_owned());
    app.panels.updates.viewed.insert("qa-feed-s1".to_owned());
}

pub(crate) fn apply_selection_args(app: &mut App, args: &Args) {
    if let Some(id) = args.select_chat {
        // The demo announcement chat can be selected directly (screenshots,
        // debugging): it takes the detached slot, never a chat-list place.
        if !app.session.live_mode && id == core::model::demo_announcement_chat().id {
            let mut announcement = core::model::demo_announcement_chat();
            announcement.messages = core::model::demo_announcement_messages();
            app.conversation.detached_chat = Some(announcement);
        }
        if app.chatlist.chats.iter().any(|c| c.id == id)
            || app.conversation.detached_chat.as_ref().is_some_and(|c| c.id == id)
        {
            app.select_chat_now(id);
        } else if app.session.live_mode {
            // Live chats arrive via backend events; defer.
            app.chatlist.pending_select_chat = Some(id);
        }
    }
    if let Some(id) = args.community {
        // QA hook: open the community home when it resolves,
        // so screenshots can reach it without a click.
        if app.communities().iter().any(|c| c.id == id) {
            app.panels.open_community = Some(id);
        } else if app.session.live_mode {
            // Live communities derive from the chat list, which the deferred archive load fills after
            // startup; the load's completion resolves this.
            app.chatlist.pending_community = Some(id);
        }
    }
    if let Some(kind) = args.confirm {
        // QA hook: park a confirmation dialog over the
        // selected chat (or the first chat when none is
        // selected), so the rig can capture the shared
        // confirmation chrome without clicking through.
        let target = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.id == app.chatlist.selected_chat)
            .or_else(|| app.chatlist.chats.first())
            .map(|c| (c.id, c.title.clone()));
        if let Some((chat_id, name)) = target {
            app.shell.ui_confirm = Some(match kind {
                "clear" => UiConfirm::ClearChat { chat_id, name },
                "report" => UiConfirm::ReportSpam { chat_id, msg_id: 1, name },
                _ => UiConfirm::DeleteChat { chat_id, name },
            });
        }
    }
}

pub(crate) fn apply_dialog_args(app: &mut App, args: &Args) {
    if args.delete_forms {
        // QA hook: park the DeleteForms choice dialog over
        // the selected chat's first own message, so the rig
        // can capture the delete choice sheet (both forms,
        // only the everyone form danger-styled) without
        // clicking through the bubble menu.
        let chat_id = app.chatlist.selected_chat;
        if let Some(msg) =
            app.conversation.conversation.iter().find(|m| m.sender.is_none()).map(|m| m.id)
        {
            app.conversation.menu_choice = Some(crate::state::MenuChoice::DeleteForms {
                msg_id: msg,
                chat_id,
                everyone: true,
                for_me: true,
            });
        }
    }
    if args.poll_builder || args.event_builder || args.location_dialog {
        // QA hooks: open the composer builders over the
        // selected chat with seeded drafts, so the rig can
        // capture the dialog shells without clicking
        // through the attach menu.
        if args.poll_builder {
            app.conversation.composer.poll_draft = Some(crate::state::PollDraft {
                question: "Lunch?".to_owned(),
                options: vec!["Yes".to_owned(), "No".to_owned()],
                multiple: false,
                channel: None,
            });
        }
        if args.event_builder {
            app.conversation.composer.event_draft = Some(crate::state::EventDraft {
                name: "Team sync".to_owned(),
                description: String::new(),
                date: "2026-12-12".to_owned(),
                start_time: "10:00".to_owned(),
                end_date: "2026-12-13".to_owned(),
                end_time: "11:00".to_owned(),
                location: String::new(),
                link: String::new(),
                scheduled_call: true,
                extra_guests: false,
                error: None,
            });
        }
        if args.location_dialog {
            app.conversation.composer.location_draft = Some(seed_location_draft(args));
        }
    }
    if args.attach_menu {
        // QA hook: open the attach menu over the selected
        // chat (screenshots).
        app.conversation.composer.rich_menu_open = true;
    }
    if args.forward_picker || args.menu_choice {
        // QA hooks: open the forward picker / the
        // delete-forms sheet over the open conversation's
        // first message.
        if let Some(msg) = app.conversation.conversation.first() {
            let msg_id = msg.id;
            if args.forward_picker {
                app.open_forward_picker(msg_id);
            }
            if args.menu_choice {
                app.conversation.menu_choice = Some(crate::state::MenuChoice::DeleteForms {
                    msg_id,
                    chat_id: app.chatlist.selected_chat,
                    everyone: true,
                    for_me: true,
                });
            }
        }
    }
    if args.join_group {
        // QA hook: open the join-group-via-link dialog.
        app.panels.groups.join_link_open = true;
    }
    if args.contact_picker {
        // QA hook: open the contact-share picker.
        app.panels.contact_picker_open = true;
    }
    if args.lists_intro {
        // QA hook: open the Lists intro popup.
        app.panels.business.lists_intro_open = true;
    }
}

pub(crate) fn apply_channel_args(app: &mut App, args: &Args) {
    if args.channel_info || args.channel_poll {
        // QA hooks: open the channel surfaces on the first
        // channel chat in the list. The id is copied out
        // first: opening the info surface borrows the app
        // mutably, which the live chat borrow would forbid.
        let channel_id = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.kind == core::model::ChatKind::Channel)
            .map(|c| c.id);
        if let Some(chat_id) = channel_id {
            if args.channel_info {
                app.open_channel_info(chat_id);
            }
            if args.channel_poll {
                app.chatlist.selected_chat = chat_id;
                app.conversation.composer.poll_draft = Some(crate::state::PollDraft {
                    question: String::new(),
                    options: vec![String::new(), String::new()],
                    multiple: false,
                    channel: Some(chat_id),
                });
            }
        }
    }
    if let Some(query) = &args.search {
        // QA hook: seed the chat list's search field.
        app.chatlist.search = query.clone();
    }
    if let Some(query) = &args.chat_search {
        // QA hook: open the in-chat search panel with a query already typed. The session is bound to the
        // selected chat here, or its reset clears the query.
        app.open_chat_search();
        app.conversation.chat_search.chat_id = app.chatlist.selected_chat;
        app.conversation.chat_search.query = query.clone();
    }
    if args.reaction_picker {
        // QA hook: open the reaction pill on the open
        // conversation's last message. No bubble rect
        // exists yet; the stream refreshes the anchor for
        // the picker's message while it is open and the
        // picker adopts it.
        if let Some(msg) = app.conversation.conversation.last() {
            app.conversation.reaction_picker_id = Some(msg.id);
        }
    }
}

pub(crate) fn apply_failed_args(app: &mut App, args: &Args) {
    if args.failed_message {
        // QA hook: mark the open conversation's last own
        // message Failed, the state a real send failure
        // lands in (delivery Failed, "Not sent" meta, and
        // the error disc beside the bubble). The showcase
        // data keeps its Sending clock; only this hook
        // flips it, so no other scenario's baseline moves,
        // and the chat-list preview is untouched (the
        // flipped message is not the conversation's last).
        if let Some(msg) =
            app.conversation.conversation.iter_mut().rev().find(|m| m.sender.is_none())
        {
            msg.delivery = Some(core::model::Delivery::Failed);
        }
    }
    if args.failed_menu {
        // QA hook: stage the failed-send disc menu open on
        // the open conversation's last failed own message
        // (the rig cannot click the disc). Pairs with
        // --failed-message: without a failed message there
        // is no disc to hang the menu from.
        if let Some(msg) = app
            .conversation
            .conversation
            .iter()
            .rev()
            .find(|m| m.sender.is_none() && m.delivery == Some(core::model::Delivery::Failed))
        {
            app.conversation.failed_menu = Some(msg.id);
        }
    }
    if args.message_menu {
        // QA hook: stage the message context menu open
        // on the open conversation's last message (the
        // rig cannot right-click a bubble).
        if let Some(msg) = app.conversation.conversation.last() {
            app.conversation.bubble_menu = Some(msg.id);
        }
    }
    if args.message_info {
        // QA hook: open the message-info popup on the open
        // conversation's last own message (the only kind
        // the info surface is offered for).
        if let Some(msg) = app.conversation.conversation.iter().rev().find(|m| m.sender.is_none()) {
            let id = msg.id;
            app.open_message_info(id);
        }
    }
}

pub(crate) fn apply_media_args(app: &mut App, args: &Args) {
    if args.viewer_photo {
        // QA hook: open the media viewer on the open
        // conversation's first regular photo (the rig
        // cannot click a bubble's media); a view-once
        // photo is the fallback so the hook still opens
        // the viewer in a chat that carries only one.
        let photo = app
            .conversation
            .conversation
            .iter()
            .find(|m| matches!(&m.kind, core::model::MessageKind::Image { view_once: false, .. }))
            .or_else(|| {
                app.conversation
                    .conversation
                    .iter()
                    .find(|m| matches!(&m.kind, core::model::MessageKind::Image { .. }))
            });
        if let Some(msg) = photo {
            app.media.viewing_photo = Some(msg.id);
        }
    }
    if args.catalog {
        // QA hook: stage the business catalog open in the
        // profile dock (performed on its first draw).
        app.panels.business.catalog_qa_open = true;
    }
    if args.product_detail {
        // QA hook: stage the first catalog product's
        // detail open once the catalog lands (the
        // catalog body performs the staging on draw).
        app.panels.business.product_detail_qa_open = true;
    }
    if let Some(qa) = args.own_business_editor {
        // QA hook: stage the own business surface inside
        // the Edit profile panel (performed once the own
        // profile fetch lands).
        app.panels.business.own_editor_qa_open = Some(qa);
    }
}

pub(crate) fn apply_misc_args(app: &mut App, args: &Args, egui_ctx: &egui::Context) {
    if let Some(section) = &args.gallery {
        // QA hook: open the profile dock on a gallery section.
        app.panels.gallery_section = Some(match section.as_str() {
            "links" => GallerySection::Links,
            "docs" => GallerySection::Docs,
            _ => GallerySection::Media,
        });
        app.panels.profile_open = true;
    }
    if args.gallery_item_menu && (!args.live || args.fake_backend) {
        // QA hook: stage the first gallery item's context
        // menu open. Demo/fake only, so a live launch can
        // never stage a menu over a real chat.
        egui_ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("qa_gallery_item_menu"), true);
        });
    }
    if args.event_calendar && (!args.live || args.fake_backend) {
        // QA hook: seed the calendar picker's shown month
        // (the exact temp state its toggle click writes,
        // keyed for the create form) from the seeded
        // draft's date, so the grid is open on the first
        // frame. Demo/fake only.
        let month = app
            .conversation
            .composer
            .event_draft
            .as_ref()
            .and_then(|d| core::rich::event_date_parts(d.date.trim()))
            .map(|(year, month, _)| (year, month));
        if let Some(month) = month {
            egui_ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique(("event_calendar", false, false)), Some(month));
            });
        }
    }
    apply_settings_qa_args(app, args);
    if let Some(page) = args.group_page {
        // QA hook: open the profile dock on a drilled group
        // management page, the state its dock row's click
        // produces.
        app.panels.groups.profile_group_page = Some(page);
        app.panels.profile_open = true;
    }
    if args.disappearing {
        // QA hook: open the profile dock on the
        // disappearing-messages panel.
        app.shell.disappearing_open = true;
        app.panels.profile_open = true;
    }
    if let Some(path) = &args.stage {
        // QA hook: stage a file in the selected chat's
        // composer.
        app.stage_files(egui_ctx, vec![std::path::PathBuf::from(path)]);
    }
    if args.send_staged {
        // QA hook: send whatever --stage staged, so the
        // staged photo lands in the stream as a sent
        // message (screenshots; pairs with --stage).
        let mut engaged = false;
        app.send_staged(&mut engaged);
    }
    if args.editor {
        // QA hook: open the photo editor on the first
        // staged photo.
        app.open_photo_editor(0);
    }
    if args.editor_tools {
        // QA hook: seed the editor tools state (pen stroke,
        // text, sticker, HD) for the screenshot rig.
        app.seed_editor_tools_for_qa();
    }
    if args.new_group_info {
        // QA hook: the group-info step is screenshotted
        // with a participant picked (the state the flow
        // reaches it in), so seed the draft with the
        // picker's first contact.
        if let Some(contact) = app.new_chat_contacts().into_iter().next() {
            app.panels.groups.create_participants = vec![contact];
        }
    }
    // macOS delivers links as Apple Events outside any egui
    // pass: the handler wakes the app through this repaint
    // request, so the hidden-window pass drains a queued
    // link instead of waiting for the window to be shown.
}

/// The location dialog's QA seed: a named pin on Jakarta,
/// plus the search/tile state the rig asked for, staged
/// without the network.
fn seed_location_draft(args: &Args) -> crate::state::LocationDraft {
    let mut draft = crate::state::LocationDraft::new();
    draft.name = "Office".to_owned();
    match args.location_state {
        Some("results") => {
            draft.search = "Monas".to_owned();
            draft.results = [
                ("Monas, Gambir, Jakarta", -6.1754, 106.8272),
                ("Monas Park, Central Jakarta", -6.175, 106.827),
                ("National Monument Museum", -6.176, 106.828),
            ]
            .into_iter()
            .map(|(name, latitude, longitude)| crate::state::LocationSearchHit {
                name: name.to_owned(),
                latitude,
                longitude,
            })
            .collect();
        }
        Some("searching") => {
            draft.search = "Monas".to_owned();
            draft.search_state = crate::state::LocationSearchState::Searching;
        }
        Some("empty") => {
            draft.search = "Nowhereville".to_owned();
            draft.search_state = crate::state::LocationSearchState::Empty;
        }
        Some("tiles-failed") => {
            // Every tile the dialog could ask for at its
            // opening zoom, already failed, so the failure
            // chip is what paints.
            for x in 6518..=6538 {
                for y in 4228..=4248 {
                    draft.tiles.insert((draft.zoom, x, y), crate::state::LocationTile::Failed);
                }
            }
        }
        _ => {}
    }
    draft
}

/// The settings-surface QA hooks: the theme chooser dialog,
/// the Help page, and the staged update states, each the
/// state its real entry point produces.
fn apply_settings_qa_args(app: &mut App, args: &Args) {
    if args.theme_dialog {
        app.open_theme_dialog();
    }
    if args.help_page {
        app.settings.settings_tab.tab = "Help";
        app.shell.settings_dest_open = true;
        app.shell.settings_page_open = true;
    }
    if args.update_stage > 0 {
        app.seed_qa_update(args.update_stage);
    }
}
