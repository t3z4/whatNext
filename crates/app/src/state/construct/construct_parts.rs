use super::*;

pub(crate) fn initial_chats(args: &Args) -> (Vec<core::model::Chat>, Vec<core::model::Message>) {
    // In live mode the demo dataset is discarded the moment
    // start_live runs, so building it was pure startup waste.
    if args.live {
        (Vec::new(), Vec::new())
    } else {
        demo_seed_chats()
    }
}

/// The demo dataset as the shell presents it: ordinary
/// December chats under foreign names, a few archived, a few
/// starred. Shared by the `--demo` launch and the in-app
/// demo session entered from the connect screen, so both
/// show exactly the same demo.
pub(crate) fn demo_seed_chats() -> (Vec<core::model::Chat>, Vec<core::model::Message>) {
    {
        let mut chats = core::model::demo_chats();
        // Every demo chat carries its own consistent conversation
        // (see core::model::demo_messages_for and its invariants).
        for chat in &mut chats {
            chat.messages = core::model::demo_messages_for(chat.id);
            chat.sync_preview_from_last();
        }
        // Demo presentation seeds: a few archived chats (so the
        // Archived screen and its rail badge have real content) and a few starred messages (so the Starred screen is not
        // empty). Chat 4 keeps unread 2 and chat 12 unread 1, so the archived unread badge counts 2; chat 11 has none.
        // Channels stay unarchived so that screen stays populated.
        for chat in &mut chats {
            if matches!(chat.id, 4 | 11 | 12) {
                chat.archived = true;
            }
            for msg in &mut chat.messages {
                if matches!(msg.id, 102 | 2003 | 3003) {
                    msg.starred = true;
                }
            }
        }
        // The open conversation is chat 1's messages after
        // seeding, so its starred copy matches the store.
        let conversation = chats
            .iter()
            .find(|c| c.id == 1)
            .map(|c| c.messages.clone())
            .unwrap_or_else(core::model::demo_conversation);
        (chats, conversation)
    }
}

pub(crate) fn initial_settings(args: &Args, tab_arg: &Option<String>) -> SettingsState {
    SettingsState {
        settings_search: args.settings_search.clone().unwrap_or_default(),
        zoom_percent: 100,
        advanced_renderer: "glow".to_owned(),
        advanced_render_scale: 100,
        advanced_frame_cap: 0,
        advanced_animations: true,
        advanced_media_cap: 1024,
        advanced_cache_scale: 100,
        advanced_debug: false,
        app_lock_enabled: false,
        advanced_last_frame: None,
        enter_sends: true,
        spell_check: true,
        spell_personal: Vec::new(),
        spell_personal_text: String::new(),
        spell_checker: None,
        spell_names_chat: None,
        replace_emoticons: true,
        animated_autoplay: true,
        settings_tab: SettingsTabState {
            parents: Vec::new(),
            tab: match tab_arg.as_deref() {
                Some("chats") => "Chats",
                Some("notifications") => "Notifications",
                Some("privacy") => "Privacy & Security",
                Some("help") => "Help",
                Some("about") => "About",
                Some("advanced") => "Advanced",
                Some("custom-theme") => "Custom Theme",
                // The Appearance page is gone; its tab
                // name (and the no-flag default, which
                // used to land there) now lands on the
                // Chats page, where the theme row lives.
                _ => "Chats",
            },
        },
        notify_messages: true,
        notify_groups: true,
        notify_status: false,
        notify_calls: true,
        notify_sound: true,
        notify_outgoing_sound: false,
        notify_preview: false,
        read_receipts: true,
        default_ephemeral_secs: 0,
        chat_doodle: true,
        saturation: args.saturation,
        contrast: args.contrast,
        treatment_override: args.treatment_override,
        link_previews: true,
        link_previews_synced: None,
        notify_snapshot: None,
        custom_theme: args.custom_theme_seed.clone().unwrap_or_default(),
    }
}

pub(crate) fn initial_shell(args: &Args, tab_opens_shortcuts: bool) -> ShellState {
    ShellState {
        screen: if args.screen == crate::state::Screen::BugCenter {
            crate::state::Screen::Chats
        } else {
            args.screen
        },
        theme_choice: args.theme,
        tokens: resolve_tokens(
            args.theme.resolve(true) == ThemeId::Dark,
            args.saturation,
            args.contrast,
            args.treatment_override,
            &core::theme::CustomTheme::default(),
        ),
        single_pane: false,
        portrait: false,
        conversation_open: false,
        settings_page_open: false,
        settings_dest_open: (std::env::args().any(|a| a == "--tab") && !tab_opens_shortcuts)
            || args.settings_search.is_some(),
        settings_painted_frame: None,
        shortcuts_open: tab_opens_shortcuts,
        theme_dialog_open: false,
        theme_dialog_pick: args.theme,
        account_menu_open: args.account_menu,
        account_menu_open_frame: None,
        profile_anchor: None,
        notice: if args.error_notice {
            Some(Notice::error("Export failed: the export worker stopped."))
        } else {
            args.info_notice.then(|| Notice::info("Saved to /tmp/whatnext-export.pdf".to_owned()))
        },
        ui_panic_count: if args.frame_fallback { 3 } else { 0 },
        bug_log: crate::bug_center::BugLog::new(args.screen == crate::state::Screen::BugCenter),
        error_copied_at: None,
        ui_confirm: None,
        clear_keep_starred: false,
        anim: AnimState {
            picker: None,
            picker_was_open: false,
            picker_tab_was: String::new(),
            picker_closing: false,
            started: 0,
            settings_fade: None,
            settings_key: None,
            panel_slide: None,
            panel_key: None,
            panel_dir: 1.0,
            subpanel_slide: None,
            subpanel_key: None,
            subpanel_dir: 1.0,
        },
        disappearing_open: false,
        debug: DebugState {
            mode: args.debug,
            trace: core::debug::TraceRing::default(),
            flow_start: std::time::Instant::now(),
            export_open: false,
            include_bodies: false,
            reveal_bodies: false,
            dev_protocol: args.dev_protocol,
            pending_state_dump: args.state_dump.clone().map(std::path::PathBuf::from),
            pending_bundle: args.diagnostic_bundle,
            last_dev_request: None,
            overlay: args.debug_overlay,
            frame_ms: std::collections::VecDeque::new(),
            event_stamps: std::collections::VecDeque::new(),
            log_max_rank: None,
            log_filter: String::new(),
            language_menu_open: args.language_menu,
            app_lock_password_qa: args.app_lock_state == Some("password"),
        },
    }
}

pub(crate) fn initial_chatlist(chats: Vec<core::model::Chat>, args: &Args) -> ChatListState {
    ChatListState {
        preview_sources: std::collections::HashMap::new(),
        fallback_chat: core::model::Chat {
            id: 0,
            kind: core::model::ChatKind::Dm,
            title: "No chats yet".to_owned(),
            subtitle: String::new(),
            preview: String::new(),
            preview_sender: None,
            preview_mine: false,
            preview_delivery: None,
            preview_media: None,
            time: String::new(),
            unread: 0,
            mentions: 0,
            pinned: false,
            muted: false,
            mute_until: 0,
            favorite: false,
            avatar_seed: 0,
            verified: false,
            meta_ai: false,
            community: None,
            archived: false,
            locked: false,
            ephemeral_secs: 0,
            messages: Vec::new(),
        },
        chats,
        selected_chat: 1,
        pending_select_chat: None,
        pending_community: None,
        filter: if args.screen == crate::state::Screen::Chats {
            args.chat_filter.unwrap_or_else(|| args.screen.filter())
        } else {
            args.screen.filter()
        },
        search: String::new(),
        qa_scroll_top: args.scroll_top,
        qa_scroll_to: args.scroll_to,
        keep_archived: true,
        filter_memo: std::cell::RefCell::new(None),
        header_menu_open: args.header_menu,
        labels_menu_open: args.labels_menu,
        qa_row_menu: if args.row_menu {
            crate::state::RowMenuQa::Menu
        } else if args.hover_row {
            crate::state::RowMenuQa::Hover
        } else {
            crate::state::RowMenuQa::Off
        },
        qa_list_menu: args.list_menu,
        row_menu: None,
    }
}

pub(crate) fn initial_composer(args: &Args) -> ComposerState {
    ComposerState {
        draft: if args.demo_draft {
            "Sure, I will send the file tomorrow".to_owned()
        } else {
            String::new()
        },
        chat_drafts: std::collections::HashMap::new(),
        chat_parked: std::collections::HashMap::new(),
        staged_chat: None,
        stack_h: 84.0,
        rich_menu_open: false,
        poll_draft: None,
        event_draft: None,
        staged: Vec::new(),
        staged_caption: String::new(),
        doc_preview: None,
        location_draft: None,
        camera_capture: None,
        reply_to: None,
        comment_to: None,
        editing_id: None,
        mentions: Vec::new(),
    }
}

pub(crate) fn initial_picker(args: &Args) -> PickerState {
    PickerState {
        open: args.picker.is_some(),
        tab: args.picker.clone().unwrap_or_else(|| "emoji".to_owned()),
        emoji_search: String::new(),
        sticker_search: String::new(),
        emoji_skin_tone: 0,
        emoji_category_jump: None,
        emoji_recents: crate::rich_ui::emoji::load_recents(),
        sticker_packs: Vec::new(),
        sticker_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_STICKER_TEXTURES,
            crate::extras::MAX_STICKER_TEXTURE_BYTES,
        ),
        sticker_failures: crate::extras::StickerFailureCache::default(),
        sticker_pending: std::collections::HashSet::new(),
        sticker_tx: None,
        sticker_rx: None,
        synced_sticker_refs: None,
        synced_sticker_bytes: std::collections::HashMap::new(),
        synced_sticker_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_STICKER_TEXTURES,
            crate::extras::MAX_STICKER_TEXTURE_BYTES,
        ),
        synced_sticker_fetching: std::collections::HashSet::new(),
        synced_sticker_failed: std::collections::HashSet::new(),
        sticker_pack_view: None,
        sticker_pack_arg: args.sticker_pack,
    }
}

pub(crate) fn initial_conversation(
    conversation: Vec<core::model::Message>,
    args: &Args,
    initial_divider: Option<UnreadDivider>,
) -> ConversationState {
    ConversationState {
        conversation,
        composer: initial_composer(args),
        unread_divider: initial_divider,
        scroll_bottom_requested: false,
        sent_counter: 0,
        last_expiry_scan: 0,
        last_expiry_reconcile: 0,
        expiry_anchor: None,
        reaction_actors: std::collections::HashMap::new(),
        my_reactions: std::collections::HashMap::new(),
        pending_reactions: std::collections::HashMap::new(),
        pending_channel_reactions: std::collections::HashMap::new(),
        pending_stars: std::collections::HashMap::new(),
        pending_pins: std::collections::HashMap::new(),
        pending_keeps: std::collections::HashMap::new(),
        pending_poll_votes: std::collections::HashMap::new(),
        pending_event_rsvps: std::collections::HashMap::new(),
        pending_event_edits: std::collections::HashMap::new(),
        event_edit_draft: None,
        event_guests: std::collections::HashMap::new(),
        poll_votes_open: std::collections::HashSet::new(),
        pending_chat_actions: std::collections::HashMap::new(),
        pending_lock_actions: std::collections::HashMap::new(),
        pending_favorites: std::collections::HashMap::new(),
        pending_unread: std::collections::HashMap::new(),
        pending_blocks: std::collections::HashMap::new(),
        pending_contact_remove: None,
        contact_remove_seq: 0,
        pending_group_info: std::collections::HashMap::new(),
        pending_leave: std::collections::HashMap::new(),
        pending_timers: std::collections::HashMap::new(),
        pending_edits: std::collections::HashMap::new(),
        pending_revokes: std::collections::HashMap::new(),
        pending_delete_for_me: std::collections::HashMap::new(),
        pending_clears: std::collections::HashMap::new(),
        pending_chat_deletes: std::collections::HashSet::new(),
        picker: initial_picker(args),
        message_info_id: None,
        reaction_picker_id: None,
        reaction_picker_anchor: None,
        reaction_picker_expanded: false,
        scroll_to_message: None,
        stream_heights: std::collections::HashMap::new(),
        stream_anchor: None,
        stream_anchor_offset: 0.0,
        stream_anchor_chat: 0,
        stream_last_offset: 0.0,
        stream_last_viewport: 0.0,
        stream_was_bottom: true,
        stream_scroll_memory: std::collections::HashMap::new(),
        stream_restore_offset: None,
        highlight_message: None,
        highlight_started: None,
        chat_search: ChatSearch::default(),
        photo_editor: None,
        detached_chat: None,
        staged_send: None,
        bubble_menu: None,
        failed_menu: None,
        menu_choice: None,
        text_selection: None,
        selection_chat: None,
        selection_drag: false,
        forward_from: None,
        forward_targets: Vec::new(),
        forward_search: String::new(),
        typing_sent_for: None,
        recording_sent_for: None,
    }
}

pub(crate) fn initial_updates(args: &Args) -> UpdatesState {
    UpdatesState {
        feed: Vec::new(),
        mine: Vec::new(),
        viewed: std::collections::HashSet::new(),
        status_muted: std::collections::HashSet::new(),
        muted_expanded: false,
        portrait_search_open: false,
        portrait_search: String::new(),
        status_privacy_mode: args
            .status_privacy_picker
            .or(args.status_privacy_page)
            .unwrap_or("contacts")
            .to_owned(),
        status_privacy_list: Vec::new(),
        status_share_fb: false,
        status_share_ig: false,
        privacy_open: args.status_privacy_page.is_some() || args.status_privacy_picker.is_some(),
        privacy_picker: args.status_privacy_picker.map(str::to_owned),
        privacy_picker_draft: Vec::new(),
        status_privacy_synced: false,
        viewer: None,
        composer_open: false,
        draft: String::new(),
        composer_bg: 0,
        composer_font: 0,
        composer_emoji_open: false,
        composer_emoji_query: String::new(),
        composer_emoji_tab: 0,
        composer_privacy_open: false,
        composer_picker: None,
        composer_picker_query: String::new(),
        pending_bg_argb: 0xFF00_A884,
        staged: None,
        pending_media: None,
        error: None,
        posting: false,
        last_audience: Vec::new(),
        post_audiences: std::collections::HashMap::new(),
        local_seq: 0,
        reaction_actors: std::collections::HashMap::new(),
        reaction_pending: std::collections::HashMap::new(),
        status_viewers: std::collections::HashMap::new(),
        clock_anchor: None,
    }
}

pub(crate) fn initial_groups() -> GroupsState {
    GroupsState {
        profile_group_page: None,
        live_members: std::collections::HashMap::new(),
        own_admin: std::collections::HashMap::new(),
        members_requested: std::collections::HashSet::new(),
        invite_link: None,
        approval: std::collections::HashMap::new(),
        modes: std::collections::HashMap::new(),
        permissions: std::collections::HashMap::new(),
        join_requests: None,
        join_link_open: false,
        join_link_input: String::new(),
        join_link_error: None,
        join_preview: None,
        join_preview_pending: None,
        own_member_labels: std::collections::HashMap::new(),
        member_search: String::new(),
        member_search_open: false,
        members_expanded: false,
        member_label_open: false,
        member_label_draft: String::new(),
        member_label_draft_chat: None,
        member_label_pending: None,
        share_history: false,
        history_retry_chat: None,
        reported: None,
        reported_requested: std::collections::HashSet::new(),
        reported_error: None,
        create_error: None,
        create_pending: false,
        participant_add_awaiting: None,
        create_name: String::new(),
        create_participants: Vec::new(),
        create_search: String::new(),
        create_picture: None,
        pending_create_picture: None,
    }
}

pub(crate) fn initial_panels(args: &Args) -> PanelState {
    PanelState {
        updates: initial_updates(args),
        qa_community_scroll: args.community_scroll,
        qa_new_chat_scroll: args.new_chat_scroll,
        groups: initial_groups(),
        new_chat: NewChatState::new(args),
        business: BusinessState::new(),
        settings_blocked_open: args.blocked_page,
        privacy_subpage: args.privacy_page,
        help_subpage: args.help_sub,
        notify_subpage: args.notify_page,
        block_picker_open: false,
        profile_form_for: None,
        contact_picker_open: false,
        add_participant_input: String::new(),
        group_subject_edit: String::new(),
        group_desc_edit: String::new(),
        group_desc_edit_open: false,
        add_member_open: false,
        profile_open: args.profile,
        profile_dock_overlay: false,
        profile_verify: args.verify,
        profile_starred: args.dock_starred,
        profile_notifications: args.notifications,
        profile_chat_lock: args.chat_lock,
        my_profile: crate::profile::MyProfileState::with_about_dialog_seed(args.about_dialog),
        my_profile_open: args.own_business_editor.is_some() || args.about_dialog,
        joined_community_groups: std::collections::HashSet::new(),
        community_desc_expanded: None,
        open_community: None,
        community_home_from_overview: false,
        gallery_section: None,
        community_origin: None,
        channel_follow_pending: std::collections::HashSet::new(),
        channel_create_open: false,
        channel_panel_query: String::new(),
        channel_create_name: String::new(),
        channel_create_desc: String::new(),
        channel_create_picture: None,
        pending_channel_create_picture: None,
        channel_create_pending: false,
        channel_create_error: None,
        channel_create_error_reportable: false,
        channel_edit_name: String::new(),
        channel_edit_desc: String::new(),
        channel_edit_seeded_for: None,
        channel_edit_seed_name: String::new(),
        channel_edit_seed_desc: String::new(),
        channel_admin_target: String::new(),
        community_create_open: args.create_community,
        community_create_name: String::new(),
        community_create_description: String::new(),
        community_create_error: None,
        community_create_picture: None,
        pending_community_create: None,
        community_archive_open: None,
        community_add_group_open: None,
        community_link_picker_open: false,
        community_subgroup_name: String::new(),
        starred_memo: std::cell::RefCell::new(None),
    }
}

pub(crate) fn initial_calls(args: &Args) -> CallState {
    CallState {
        entries: if args.live {
            Vec::new()
        } else {
            crate::calls::demo_call_log(now_unix() as i64)
        },
        live_entries: Vec::new(),
        recorded_ids: std::collections::HashSet::new(),
        search: String::new(),
        missed_only: args.calls_missed,
        search_open: false,
        picker_open: args.calls_picker,
        picker_selected: None,
        outgoing_video: false,
        outgoing_link: false,
        picker_search: String::new(),
        dial: CallDialState::default(),
        active: None,
        pending_incoming: None,
        link_create_open: args.call_link_create,
        link_create_video: true,
        link_create_approval: false,
        pending_link_approval: None,
        join_link_approval: None,
        link_created: None,
        link_send_open: false,
        link_send_url: String::new(),
        link_send_from_join: false,
        link_send_search: String::new(),
        link_join_open: args.calls_join_link || args.calls_join_link_preview,
        link_input: if args.calls_join_link_preview {
            "https://call.whatsapp.com/video/fake-link-1622".to_owned()
        } else {
            String::new()
        },
        link_preview: None,
        link_attempt: String::new(),
        link_error: None,
        link_busy: false,
        invite_open: false,
        invite_search: String::new(),
        media: crate::call_ui::CallMediaState::default(),
    }
}

pub(crate) fn initial_session(args: &Args) -> SessionState {
    SessionState {
        pair_mode: if args.pair_code || args.pair_form { PairMode::Code } else { PairMode::Qr },
        pair_phone: crate::countries::compose_number(crate::countries::default_country().dial, ""),
        pair_country_iso: crate::countries::default_country().iso.to_owned(),
        pair_national: String::new(),
        country_picker_open: args.country_picker,
        country_search: String::new(),
        country_anchor: None,
        connect_card_rect: None,
        pair_code_shown: args.pair_code,
        account_id: "default".to_owned(),
        known_accounts: Vec::new(),
        return_account: None,
        demo_active: false,
        demo_resume_account: None,
        live_mode: false,
        live: None,
        live_start_error: None,
        live_fake: false,
        logged_out: false,
        stored_session: false,
        restore_gate: None,
        archive_load: None,
        archive_load_gen: 0,
        archive_reopen: None,
        privacy_state: std::collections::BTreeMap::new(),
        own_presence_sent: None,
        contact_about: std::collections::HashMap::new(),
        contact_about_requested: std::collections::HashSet::new(),
        contact_info: std::collections::HashMap::new(),
        contact_info_requested: std::collections::HashSet::new(),
        username_lookup_in_flight: None,
        privacy_exception_lists: std::collections::BTreeMap::new(),
        privacy_exceptions_open: None,
        protocol_ids: std::collections::HashMap::new(),
        sender_jids: std::collections::HashMap::new(),
        interactive_answers: std::collections::HashMap::new(),
        sender_msgs: std::collections::HashMap::new(),
        unread_live: std::collections::HashMap::new(),
        self_read_adopted: std::collections::HashSet::new(),
        receipt_log: std::collections::HashMap::new(),
        receipt_log_order: std::collections::VecDeque::new(),
        live_typing: std::collections::HashMap::new(),
        live_presence: std::collections::HashMap::new(),
        presence_watch: None,
        typing_names: std::collections::HashMap::new(),
        blocked_chats: std::collections::HashSet::new(),
        lock_code: None,
        folder_unlocked: args.locked_open,
        code_prompt: crate::state::qa_code_prompt(args),
        code_entry: crate::state::qa_code_entry(args),
        code_entry_repeat: crate::state::qa_code_repeat(args),
        code_error: None,
        app_locked: args.app_lock,
        app_lock_entry: if args.app_lock_state == Some("filled") {
            "2468".to_owned()
        } else {
            String::new()
        },
        app_lock_error: args.app_lock_state == Some("wrong"),
        app_lock_attempts: u32::from(args.app_lock_state == Some("wrong")),
        synced_sticker_favorites: std::collections::HashSet::new(),
        synced_recent_sticker_removals: std::collections::HashMap::new(),
        session_communities: Vec::new(),
        participating_communities: Vec::new(),
        participating_loaded: false,
        qa_empty_communities: args.empty_communities,
        participating_requested: false,
        community_subgroups: std::collections::HashMap::new(),
        community_query_requested: std::collections::HashSet::new(),
        community_other_chats: Vec::new(),
        community_linked_members: std::collections::HashMap::new(),
        chat_parents: std::collections::HashMap::new(),
        session_announcements: Vec::new(),
        pending_notifications: Vec::new(),
        event_queue: std::collections::VecDeque::new(),
        event_batch: crate::live::EventBatch::default(),
    }
}

pub(crate) fn initial_services(args: &Args, egui_ctx: &egui::Context) -> Services {
    Services {
        egui_ctx: Some(egui_ctx.clone()),
        tray_residence: true,
        autostart: false,
        pending_link: args.deep_link.clone(),
        quit_requested: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        tray_hide_notice_shown: false,
        tray_hide_failed_notice_shown: false,
        tray: None,
        tray_last_unread: 0,
        update: UpdateState {
            phase: crate::update::UpdatePhase::Idle,
            release: None,
            rx: None,
            last_check: 0,
            auto_check: true,
            manual: false,
            startup_done: false,
            target: None,
            dialog_open: false,
            progress: None,
            worker_started: None,
        },
    }
}

pub(crate) fn initial_media(args: &Args) -> MediaState {
    MediaState {
        photo_texture: None,
        textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_MEDIA_TEXTURES,
            crate::extras::MAX_MEDIA_TEXTURE_BYTES,
        ),
        avatar_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_AVATAR_TEXTURES,
            crate::extras::MAX_AVATAR_TEXTURE_BYTES,
        ),
        live_avatar_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_AVATAR_TEXTURES,
            crate::extras::MAX_AVATAR_TEXTURE_BYTES,
        ),
        sticker_fetch: std::collections::HashMap::new(),
        photo_thumb_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_MEDIA_TEXTURES,
            crate::extras::MAX_MEDIA_TEXTURE_BYTES,
        ),
        opened_view_once: std::collections::HashSet::new(),
        played_voice: std::collections::HashSet::new(),
        viewing_photo: if args.open_viewonce { Some(112) } else { None },
        photo_fetch: std::collections::HashMap::new(),
        downloads: std::collections::HashSet::new(),
        view_once_shown: None,
        voice_player: None,
        voice_fetch: std::collections::HashMap::new(),
        voice_wanted: None,
        voice_pcm: None,
        voice_pending_seek: std::collections::HashMap::new(),
        voice_sink: crate::player::VoiceSink::Device,
        voice_rates: std::collections::HashMap::new(),
        video_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_MEDIA_TEXTURES,
            crate::extras::MAX_MEDIA_TEXTURE_BYTES,
        ),
        embedded_textures: crate::extras::TextureCache::with_budgets(
            crate::extras::MAX_MEDIA_TEXTURES,
            crate::extras::MAX_MEDIA_TEXTURE_BYTES,
        ),
        thumb_decode_failed: std::collections::HashSet::new(),
        avatar_decode_failed: std::collections::HashSet::new(),
        video_fetch: std::collections::HashMap::new(),
        poster_fetch: std::collections::HashMap::new(),
        video_files: std::collections::HashMap::new(),
        video_file_sizes: std::collections::HashMap::new(),
        video_bytes: std::collections::HashMap::new(),
        video_player: None,
        video_presented: None,
        video_frame: None,
        video_frame_key: None,
        recorder: None,
    }
}
