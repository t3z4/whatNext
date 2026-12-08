//! Command line arguments and the QA treatment overrides.

use super::*;

/// The QA treatment overrides: hidden flags kept for
/// capture-script compatibility. Since wave 0.6.0 (RIF-227)
/// the shipped treatment is flat and every override resolves
/// to it, so the flags parse as before but can no longer
/// raise a surface, widen the ladder, or tint the neutrals.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TreatmentOverride {
    /// QA hook (--emboss off|subtle|light|medium).
    emboss: Option<core::theme::EmbossStrength>,
    /// QA hook (--ladder 1|1.5|2), as a multiplier times 100.
    ladder_x100: Option<u16>,
    /// QA hook (--warmth cool|neutral|warm).
    warmth: Option<core::theme::Warmth>,
}

impl TreatmentOverride {
    /// The effective treatment for a scheme: always the flat
    /// shipped treatment (RIF-227). The parsed overrides are
    /// intentionally unused.
    fn effective(self, dark: bool) -> core::theme::Treatment {
        let _ = (self.emboss, self.ladder_x100, self.warmth);
        core::theme::Treatment::for_scheme(dark)
    }
}

/// Resolves the active token source to a token set: the
/// built-in scheme for `dark`, the fixed native table (there
/// is no user seed and there are no other token sources; the
/// named presets were retired with the theme simplification).
/// The calibration adjust and the app's glow stamp apply over
/// the scheme, and the effective treatment is stamped over it
/// too.
pub(crate) fn resolve_tokens(
    dark: bool,
    saturation: f32,
    contrast: f32,
    treatment_override: TreatmentOverride,
) -> Tokens {
    let treatment = treatment_override.effective(dark);
    let scheme = if dark { Tokens::dark() } else { Tokens::light() };
    scheme.with_treatment(treatment).adjust(saturation, contrast).with_glow(false)
}

#[derive(Debug, Clone)]
pub(crate) struct Args {
    pub(crate) theme: ThemeId,
    pub(crate) screen: Screen,
    pub(crate) open_viewonce: bool,
    pub(crate) demo_draft: bool,
    pub(crate) settings_search: Option<String>,
    pub(crate) scroll_top: bool,
    /// QA hook (--community-scroll <px>): vertical scroll offset
    /// for the community home (screenshots of its lower sections).
    pub(crate) community_scroll: f32,
    /// QA hook (--new-chat-scroll <px>): vertical scroll offset
    /// for the new-chat picker's contact list (screenshots of the
    /// list at a scrolled position).
    pub(crate) new_chat_scroll: f32,
    pub(crate) pair_code: bool,
    /// QA hook (--country-picker): open the connect form's
    /// country picker (screenshots).
    pub(crate) country_picker: bool,
    /// QA hook (--pair-form): open the connect screen on the
    /// phone-number form, before any code is requested
    /// (screenshots).
    pub(crate) pair_form: bool,
    pub(crate) account_menu: bool,
    /// QA hook (--labels-menu): hold the chat list filter
    /// row's labels dropdown open (screenshots).
    pub(crate) labels_menu: bool,
    /// QA hook (--search <text>): seed the chat list's search
    /// field (screenshots of the global search results).
    pub(crate) search: Option<String>,
    /// QA hook (--chat-search <text>): open the in-chat search
    /// strip with this query (screenshots).
    pub(crate) chat_search: Option<String>,
    /// QA hook (--gallery media|links|docs): open the profile
    /// dock on a gallery section (screenshots).
    pub(crate) gallery: Option<String>,
    /// QA hook (--disappearing): open the profile dock on the
    /// disappearing-messages panel (screenshots).
    pub(crate) disappearing: bool,
    /// QA hook (--catalog): open the profile dock on the
    /// selected business chat's catalog (screenshots).
    pub(crate) catalog: bool,
    /// QA hook (--product-detail): open the profile dock
    /// on the selected business chat's catalog with the
    /// first product's detail page open (screenshots;
    /// implies --catalog).
    pub(crate) product_detail: bool,
    /// QA hook (--own-business-editor): open Settings on the
    /// Edit profile panel with the own business profile
    /// editor open (screenshots; pairs with --fake-backend
    /// --fake-linked and the fake business fixture).
    pub(crate) own_business_editor: bool,
    /// QA hook (--stage <path>): stage this file in the
    /// selected chat's composer (screenshots).
    pub(crate) stage: Option<String>,
    /// QA hook (--editor): open the photo editor on the staged
    /// photo (screenshots; pairs with --stage).
    pub(crate) editor: bool,
    pub(crate) live: bool,
    pub(crate) screen_explicit: bool,
    pub(crate) fake_backend: bool,
    pub(crate) fake_linked: bool,
    pub(crate) saturation: f32,
    pub(crate) contrast: f32,
    /// QA hooks for the candidate captures
    /// (--emboss / --ladder / --warmth): restamp the surface
    /// treatment for this run only; nothing persists.
    pub(crate) treatment_override: TreatmentOverride,
    pub(crate) debug: bool,
    /// Dev-agent protocol (--dev-protocol): poll the local
    /// file channel in the data dir for JSON requests
    /// (state, navigate, select_chat, surfaces,
    /// export_bundle, screenshot). Opt-in only; see
    /// FOR_YOUR_AGENT.md.
    pub(crate) dev_protocol: bool,
    /// QA/dev hook (--state-dump <path>): write the JSON
    /// state dump to this path on the first frame.
    pub(crate) state_dump: Option<String>,
    /// One-click diagnostic bundle (--diagnostic-bundle):
    /// export the bundle (logs + state summary + build info,
    /// bodies excluded) on the first frame, no dialog.
    pub(crate) diagnostic_bundle: bool,
    pub(crate) select_chat: Option<u64>,
    pub(crate) scroll_to: Option<usize>,
    pub(crate) picker: Option<String>,
    /// QA hook (--sticker-pack): open the sticker pack view on
    /// the first local pack (screenshots).
    pub(crate) sticker_pack: bool,
    pub(crate) profile: bool,
    /// QA hook (--verify): open the profile dock on the
    /// verify-security-code panel (screenshots).
    pub(crate) verify: bool,
    /// QA hook (--dock-starred): open the profile dock on its
    /// starred-messages page (screenshots).
    pub(crate) dock_starred: bool,
    /// QA hook (--chat-lock): open the profile dock on its
    /// chat lock page (screenshots).
    pub(crate) chat_lock: bool,
    pub(crate) header_menu: bool,
    /// QA hook (--row-menu): open the first chat's row
    /// context menu over the chat list (screenshots).
    pub(crate) row_menu: bool,
    /// QA hook (--list-menu): open the chat list's kebab
    /// menu over the chat list (screenshots).
    pub(crate) list_menu: bool,
    /// QA hook (--reaction-picker): open the reaction pill
    /// on the open conversation's last message (screenshots).
    pub(crate) reaction_picker: bool,
    /// QA hook (--message-info): open the message-info dock
    /// on the open conversation's last own message
    /// (screenshots).
    pub(crate) message_info: bool,
    /// QA hook (--message-menu): open the message context
    /// menu on the open conversation's last message
    /// (screenshots; the rig cannot right-click).
    pub(crate) message_menu: bool,
    /// QA hook (--failed-message): mark the open
    /// conversation's last own message Failed, the state a
    /// real send failure lands in (screenshots; the rig
    /// cannot fail a send).
    pub(crate) failed_message: bool,
    /// QA hook (--failed-menu): open the failed-send disc
    /// menu on that message (screenshots; the rig cannot
    /// click the disc). Pairs with --failed-message.
    pub(crate) failed_menu: bool,
    /// QA hook (--viewer-photo): open the media viewer on the
    /// open conversation's first regular photo (screenshots).
    pub(crate) viewer_photo: bool,
    /// QA hook (--community <id>): open this community's home, so
    /// a screenshot can show it without clicking through.
    pub(crate) community: Option<u64>,
    /// QA hook (--create-community): open the New community form
    /// over the Communities panel (screenshots).
    pub(crate) create_community: bool,
    /// QA hook (--calls-filter missed): open the Calls panel
    /// with its Missed chip active (screenshots).
    pub(crate) calls_missed: bool,
    /// QA hook (--filter favorites): open the Chats list with
    /// that chip filter active (screenshots of a filter's empty
    /// state). Honored only on the Chats screen: a filtered
    /// destination (Groups, Archived, Locked) owns its own
    /// filter, and a chip filter over it would lie about the
    /// header the destination paints.
    pub(crate) chat_filter: Option<core::filter::ChatFilter>,
    /// QA hook (--calls-picker): open the Calls panel's new
    /// call contact picker (screenshots).
    pub(crate) calls_picker: bool,
    /// QA hook (--calls-join-link): open the Calls panel's
    /// Join with a link dialog in its entry state (screenshots).
    pub(crate) calls_join_link: bool,
    /// QA hook (--calls-join-link-preview): open the Join with
    /// a link dialog with a fake call link seeded and its
    /// resolution dispatched, so the preview state is captured
    /// once the fake backend answers (screenshots).
    pub(crate) calls_join_link_preview: bool,
    /// QA hook (--call-link-create): open the Calls panel's
    /// Create call link dialog (screenshots).
    pub(crate) call_link_create: bool,
    /// QA hook (--poll-builder): open the poll builder over
    /// the selected chat with a seeded draft (screenshots).
    pub(crate) poll_builder: bool,
    /// QA hook (--event-builder): open the event builder over
    /// the selected chat with a seeded draft (screenshots).
    pub(crate) event_builder: bool,
    /// QA hook (--location-dialog): open the location dialog
    /// over the selected chat with a seeded draft
    /// (screenshots).
    pub(crate) location_dialog: bool,
    /// QA hook (--forward-picker): open the forward picker
    /// over the selected chat's first message (screenshots).
    pub(crate) forward_picker: bool,
    /// QA hook (--attach-menu): open the attach menu over the
    /// selected chat (screenshots).
    pub(crate) attach_menu: bool,
    /// QA hook (--menu-choice): open the delete-forms choice
    /// sheet over the selected chat's first message
    /// (screenshots).
    pub(crate) menu_choice: bool,
    /// QA hook (--join-group): open the join-group-via-link
    /// dialog (screenshots).
    pub(crate) join_group: bool,
    /// QA hook (--contact-picker): open the contact-share
    /// picker over the selected chat (screenshots).
    pub(crate) contact_picker: bool,
    /// QA hook (--channel-info): open the channel info dialog
    /// on the first channel chat (screenshots).
    pub(crate) channel_info: bool,
    /// QA hook (--channel-poll): open the channel poll
    /// composer on the first channel chat (screenshots).
    pub(crate) channel_poll: bool,
    /// QA hook (--lock-prompt): open the locked-folder code
    /// prompt over the chat list (screenshots).
    pub(crate) lock_prompt: bool,
    /// QA hook (--lock-create): open the code prompt in its
    /// create form (no code set), for screenshots of the
    /// create flow.
    pub(crate) lock_create: bool,
    /// QA hook (--lock-create-mismatch): the create form with
    /// two different codes typed and the mismatch stated, the
    /// create flow's error state (screenshots).
    pub(crate) lock_create_mismatch: bool,
    /// QA hook (--locked-open): start with the locked
    /// folder unlocked (screenshots; the folder still
    /// needs a lock code to exist in the data home).
    pub(crate) locked_open: bool,
    /// QA hook (--blocked): open Settings on the
    /// blocked-contacts page (screenshots).
    pub(crate) blocked_page: bool,
    /// QA hook (--help-page): open Settings with the Help
    /// and feedback page presented (screenshots).
    pub(crate) help_page: bool,
    /// QA hook (--help-sub <key>): open the Help page on
    /// one of its sub-pages (screenshots).
    pub(crate) help_sub: Option<&'static str>,
    /// QA hook (--update-badge / --update-available /
    /// --update-downloading / --update-ready): stage one of the
    /// sidebar update states on the demo release (screenshots).
    /// 0 = off, 1 = badge, 2 = offer dialog, 3 = downloading,
    /// 4 = restart ready.
    pub(crate) update_stage: u8,
    /// QA hook (--privacy-page <key>): open Settings >
    /// Privacy on one of its sub-pages (screenshots).
    pub(crate) privacy_page: Option<&'static str>,
    /// QA hook (--status-privacy-page <mode>): open the
    /// Status panel's Status privacy page with the named
    /// audience mode seeded (screenshots).
    pub(crate) status_privacy_page: Option<&'static str>,
    /// QA hook (--status-viewer): seed a two-item demo
    /// status run and open the viewer on it (screenshots).
    pub(crate) status_viewer: bool,
    /// QA hook (--status-feed): seed a demo status feed and
    /// stay on the panel (screenshots): two authors recent,
    /// one fully viewed, plus my own statuses, so the feed
    /// rows render without opening the viewer.
    pub(crate) status_feed: bool,
    /// QA hook (--status-composer): open the status
    /// composer on a seeded text draft (screenshots).
    pub(crate) status_composer: bool,
    /// QA hook (--status-privacy-picker <mode>): open the
    /// Status privacy page's contact picker for the named
    /// list audience (screenshots).
    pub(crate) status_privacy_picker: Option<&'static str>,
    /// QA hook (--new-chat): open the unified new-chat popup
    /// on its contact picker step (screenshots).
    pub(crate) new_chat_open: bool,
    /// QA hook (--new-contact): open the unified new-chat
    /// popup on its new-contact form step (screenshots).
    pub(crate) new_contact_form: bool,
    /// QA hook (--new-group): open the unified new-chat popup
    /// on the new-group flow's participant picker step
    /// (screenshots).
    pub(crate) new_group: bool,
    /// QA hook (--new-group-info): open the new-group flow on
    /// its group-info step with one participant picked
    /// (screenshots).
    pub(crate) new_group_info: bool,
    /// QA hook (--error-notice): seed a standing Error notice
    /// (screenshots of the error banner and its actions).
    pub(crate) error_notice: bool,
    /// QA hook (--info-notice): seed a fresh Info toast
    /// (screenshots of the unified toast in the banner column).
    pub(crate) info_notice: bool,
    /// QA hook (--confirm delete|clear|report): park that
    /// confirmation dialog over the selected chat at startup
    /// (screenshots of the shared confirmation chrome: delete
    /// is the destructive variant, report the accent one,
    /// clear carries the keep-starred checkbox).
    pub(crate) confirm: Option<&'static str>,
    /// QA hook (--delete-forms): park the DeleteForms choice
    /// dialog over the selected chat's first own message at
    /// startup (screenshots of the delete choice sheet).
    pub(crate) delete_forms: bool,
    /// QA hook (--empty-communities): report no communities
    /// at all (screenshots of the Communities empty state).
    pub(crate) empty_communities: bool,
    /// A deep link handed over by the OS as a positional
    /// argument (a `whatNext://` or legacy `whatNext://`
    /// URL), captured raw; the link parser validates it at the
    /// point of use.
    pub(crate) deep_link: Option<String>,
}

/// The Help page's sub-page keys the `--help-sub` QA hook
/// accepts; anything else is ignored, like every QA hook.
fn help_sub_key(v: &str) -> Option<&'static str> {
    match v {
        "about" => Some("about"),
        "github" => Some("github"),
        "whatsapp" => Some("whatsapp"),
        _ => None,
    }
}

impl Args {
    /// Test constructor for code outside this module: the
    /// plain demo dataset (no live session, no backend), the
    /// same state this module's own tests build by setting
    /// `live = false` directly.
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        let mut args = Self::parse();
        args.live = false;
        args
    }

    pub(crate) fn parse() -> Self {
        Self::parse_from(std::env::args().collect())
    }

    pub(crate) fn parse_from(argv: Vec<String>) -> Self {
        let mut args = Self {
            theme: ThemeId::Dark,
            screen: Screen::Chats,
            open_viewonce: false,
            demo_draft: false,
            settings_search: None,
            scroll_top: false,
            community_scroll: 0.0,
            new_chat_scroll: 0.0,
            pair_code: false,
            country_picker: false,
            pair_form: false,
            account_menu: false,
            labels_menu: false,
            search: None,
            chat_search: None,
            gallery: None,
            disappearing: false,
            catalog: false,
            product_detail: false,
            own_business_editor: false,
            stage: None,
            editor: false,
            // Live is the default: an installed copy opens as the
            // real client (link screen or the stored session).
            // Demo data is opt-in via --demo only.
            live: true,
            screen_explicit: false,
            fake_backend: false,
            fake_linked: false,
            debug: false,
            dev_protocol: false,
            state_dump: None,
            diagnostic_bundle: false,
            select_chat: None,
            scroll_to: None,
            picker: None,
            sticker_pack: false,
            profile: false,
            verify: false,
            dock_starred: false,
            chat_lock: false,
            header_menu: false,
            row_menu: false,
            list_menu: false,
            reaction_picker: false,
            message_info: false,
            message_menu: false,
            failed_message: false,
            failed_menu: false,
            viewer_photo: false,
            community: None,
            create_community: false,
            calls_missed: false,
            chat_filter: None,
            calls_picker: false,
            calls_join_link: false,
            calls_join_link_preview: false,
            call_link_create: false,
            poll_builder: false,
            event_builder: false,
            location_dialog: false,
            forward_picker: false,
            attach_menu: false,
            menu_choice: false,
            join_group: false,
            contact_picker: false,
            channel_info: false,
            channel_poll: false,
            lock_prompt: false,
            lock_create: false,
            lock_create_mismatch: false,
            locked_open: false,
            blocked_page: false,
            help_page: false,
            help_sub: None,
            update_stage: 0,
            privacy_page: None,
            status_privacy_page: None,
            status_viewer: false,
            status_feed: false,
            status_composer: false,
            status_privacy_picker: None,
            new_chat_open: false,
            new_contact_form: false,
            new_group: false,
            new_group_info: false,
            error_notice: false,
            info_notice: false,
            delete_forms: false,
            confirm: None,
            empty_communities: false,
            deep_link: None,
            saturation: 1.0,
            contrast: 1.0,
            treatment_override: TreatmentOverride::default(),
        };
        let mut i = 0;
        while i < argv.len() {
            match argv[i].as_str() {
                "--theme" => {
                    if let Some(v) = argv.get(i + 1) {
                        // A scheme name; a retired preset name
                        // degrades to Dark through the same parse
                        // (see ThemeId::parse).
                        args.theme = ThemeId::parse(v).unwrap_or(args.theme);
                        i += 1;
                    }
                }
                "--seed" => {
                    if let Some(_v) = argv.get(i + 1) {
                        // The seed system is retired: appearance
                        // is theme-based now. The flag stays
                        // accepted and ignored for the QA scripts
                        // that pass it.
                        i += 1;
                    }
                }
                "--emboss" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.treatment_override.emboss = match v.as_str() {
                            "off" => Some(core::theme::EmbossStrength::Off),
                            "subtle" => Some(core::theme::EmbossStrength::Subtle),
                            "light" => Some(core::theme::EmbossStrength::Light),
                            "medium" => Some(core::theme::EmbossStrength::Medium),
                            _ => args.treatment_override.emboss,
                        };
                        i += 1;
                    }
                }
                "--ladder" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.treatment_override.ladder_x100 = match v.as_str() {
                            "1" => Some(100),
                            "1.5" => Some(150),
                            "2" => Some(200),
                            _ => args.treatment_override.ladder_x100,
                        };
                        i += 1;
                    }
                }
                "--warmth" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.treatment_override.warmth = match v.as_str() {
                            "cool" => Some(core::theme::Warmth::Cool),
                            "neutral" => Some(core::theme::Warmth::Neutral),
                            "warm" => Some(core::theme::Warmth::Warm),
                            _ => args.treatment_override.warmth,
                        };
                        i += 1;
                    }
                }
                "--screen" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.screen = Screen::parse(v).unwrap_or(args.screen);
                        args.screen_explicit = true;
                        i += 1;
                    }
                }
                "--tab" => {
                    // The settings tab seed is read from the
                    // raw argv by the shell state constructor
                    // (it also arms the settings drill). The
                    // arm exists so the flag is a declared
                    // parser flag; it only consumes the value.
                    if argv.get(i + 1).is_some() {
                        i += 1;
                    }
                }
                "--calls-filter" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.calls_missed = v == "missed";
                        i += 1;
                    }
                }
                "--filter" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.chat_filter = core::filter::ChatFilter::parse(v);
                        i += 1;
                    }
                }
                "--calls-picker" => {
                    args.calls_picker = true;
                }
                "--calls-join-link" => args.calls_join_link = true,
                "--calls-join-link-preview" => args.calls_join_link_preview = true,
                "--call-link-create" => args.call_link_create = true,
                "--poll-builder" => args.poll_builder = true,
                "--event-builder" => args.event_builder = true,
                "--location-dialog" => args.location_dialog = true,
                "--forward-picker" => args.forward_picker = true,
                "--attach-menu" => args.attach_menu = true,
                "--menu-choice" => args.menu_choice = true,
                "--join-group" => args.join_group = true,
                "--contact-picker" => args.contact_picker = true,
                "--channel-info" => args.channel_info = true,
                "--channel-poll" => args.channel_poll = true,
                "--lock-prompt" => args.lock_prompt = true,
                "--lock-create" => args.lock_create = true,
                "--lock-create-mismatch" => args.lock_create_mismatch = true,
                "--locked-open" => args.locked_open = true,
                "--blocked" => {
                    args.blocked_page = true;
                }
                "--help-page" => {
                    args.help_page = true;
                }
                "--help-sub" => {
                    // QA hook: open the Help page on the
                    // named sub-page (screenshots). Unknown
                    // keys are ignored, like every QA hook.
                    if let Some(v) = argv.get(i + 1) {
                        args.help_sub = help_sub_key(v);
                    }
                }
                "--update-badge" => args.update_stage = 1,
                "--update-available" => args.update_stage = 2,
                "--update-downloading" => args.update_stage = 3,
                "--update-ready" => args.update_stage = 4,
                "--privacy-page" => {
                    // QA hook: open Settings > Privacy on the
                    // named sub-page (screenshots). Unknown
                    // keys are ignored, like every QA hook.
                    if let Some(v) = argv.get(i + 1) {
                        args.privacy_page = match v.as_str() {
                            "last_seen" => Some("last_seen"),
                            "profile" => Some("profile"),
                            "about" => Some("about"),
                            "groups" => Some("groups"),
                            "calls" => Some("calls"),
                            "status" => Some("status"),
                            "timer" => Some("timer"),
                            "app_lock" => Some("app_lock"),
                            _ => None,
                        };
                    }
                }
                "--status-privacy-page" => {
                    // QA hook: open the Status panel's Status
                    // privacy page with the named audience
                    // mode seeded (screenshots). Unknown keys
                    // are ignored, like every QA hook.
                    if let Some(v) = argv.get(i + 1) {
                        args.status_privacy_page = match v.as_str() {
                            "contacts" => Some("contacts"),
                            "except" => Some("except"),
                            "share_with" => Some("share_with"),
                            "close_friends" => Some("close_friends"),
                            _ => None,
                        };
                    }
                }
                "--status-viewer" => {
                    args.status_viewer = true;
                }
                "--status-feed" => {
                    args.status_feed = true;
                }
                "--status-composer" => {
                    args.status_composer = true;
                }
                "--status-privacy-picker" => {
                    // QA hook: open the Status privacy page's
                    // contact picker for the named list
                    // audience (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.status_privacy_picker = match v.as_str() {
                            "except" => Some("except"),
                            "share_with" => Some("share_with"),
                            "close_friends" => Some("close_friends"),
                            _ => None,
                        };
                    }
                }
                "--new-chat" => {
                    args.new_chat_open = true;
                }
                "--new-contact" => {
                    args.new_contact_form = true;
                }
                "--new-group" => {
                    args.new_group = true;
                }
                "--new-group-info" => {
                    args.new_group_info = true;
                }
                "--error-notice" => {
                    args.error_notice = true;
                }
                "--info-notice" => {
                    args.info_notice = true;
                }
                "--delete-forms" => {
                    args.delete_forms = true;
                }
                "--confirm" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.confirm = match v.as_str() {
                            "delete" => Some("delete"),
                            "clear" => Some("clear"),
                            "report" => Some("report"),
                            _ => None,
                        };
                        i += 1;
                    }
                }
                "--empty-communities" => {
                    args.empty_communities = true;
                }
                "--create-community" => args.create_community = true,
                "--demo" => {
                    // Offline demo dataset, no network, no backend.
                    // The only way into demo mode; a plain launch is
                    // always the real client.
                    args.live = false;
                }
                "--demo-draft" => {
                    args.demo_draft = true;
                }
                "--scroll-top" => {
                    // Open the conversation at the top instead of
                    // sticking to the newest message (screenshots).
                    args.scroll_top = true;
                }
                "--community-scroll" => {
                    // QA hook: open the community home scrolled
                    // (screenshots of its lower sections).
                    if let Some(v) = argv.get(i + 1) {
                        args.community_scroll = v.parse().unwrap_or(0.0);
                        i += 1;
                    }
                }
                "--new-chat-scroll" => {
                    // QA hook: open the new-chat picker with its
                    // list scrolled (screenshots of the list at a
                    // scrolled position).
                    if let Some(v) = argv.get(i + 1) {
                        args.new_chat_scroll = v.parse().unwrap_or(0.0);
                        i += 1;
                    }
                }
                "--settings-search" => {
                    // Seed the Settings search field (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.settings_search = Some(v.clone());
                        i += 1;
                    }
                }
                "--search" => {
                    // Seed the chat list's search field
                    // (screenshots of the global search results).
                    if let Some(v) = argv.get(i + 1) {
                        args.search = Some(v.clone());
                        i += 1;
                    }
                }
                "--chat-search" => {
                    // Open the in-chat search strip with a query
                    // (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.chat_search = Some(v.clone());
                        i += 1;
                    }
                }
                "--gallery" => {
                    // Open the profile dock on a gallery section
                    // (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.gallery = Some(v.clone());
                        i += 1;
                    }
                }
                "--stage" => {
                    // Stage a file in the selected chat's
                    // composer (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.stage = Some(v.clone());
                        i += 1;
                    }
                }
                "--editor" => {
                    args.editor = true;
                }
                "--open-viewonce" => {
                    args.open_viewonce = true;
                }
                "--pair-code" => {
                    args.pair_code = true;
                }
                "--country-picker" => {
                    args.country_picker = true;
                }
                "--pair-form" => {
                    args.pair_form = true;
                }
                "--account-menu" => {
                    args.account_menu = true;
                }
                "--labels-menu" => {
                    args.labels_menu = true;
                }
                "--live" => {
                    args.live = true;
                }
                "--fake-backend" => {
                    // Live mode against the deterministic fake backend
                    // (implies --live; --fake-linked completes pairing).
                    args.live = true;
                    args.fake_backend = true;
                }
                "--fake-linked" => {
                    args.fake_linked = true;
                }
                "--select-chat" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.select_chat = v.parse().ok();
                        i += 1;
                    }
                }
                "--scroll-to" => {
                    // QA hook: open the selected conversation
                    // located at the Nth message (1-based), the
                    // same locate the search jump uses (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.scroll_to = v.parse().ok();
                        i += 1;
                    }
                }
                "--community" => {
                    // QA hook: open a community home (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.community = v.parse().ok();
                        i += 1;
                    }
                }
                "--profile" => {
                    args.profile = true;
                }
                "--verify" => {
                    args.verify = true;
                    args.profile = true;
                }
                "--dock-starred" => {
                    args.dock_starred = true;
                    args.profile = true;
                }
                "--chat-lock" => {
                    args.chat_lock = true;
                    args.profile = true;
                }
                "--catalog" => {
                    args.catalog = true;
                    args.profile = true;
                }
                "--product-detail" => {
                    args.product_detail = true;
                    args.catalog = true;
                    args.profile = true;
                }
                "--own-business-editor" => {
                    args.own_business_editor = true;
                }
                "--header-menu" | "--row-menu" | "--list-menu" => {
                    args.header_menu |= argv[i] == "--header-menu";
                    args.row_menu |= argv[i] == "--row-menu";
                    args.list_menu |= argv[i] == "--list-menu";
                }
                "--reaction-picker" => {
                    args.reaction_picker = true;
                }
                "--message-info" => {
                    args.message_info = true;
                }
                "--message-menu" => {
                    args.message_menu = true;
                }
                "--failed-message" => {
                    args.failed_message = true;
                }
                "--failed-menu" => {
                    args.failed_menu = true;
                }
                "--viewer-photo" => {
                    args.viewer_photo = true;
                }
                "--disappearing" => {
                    args.disappearing = true;
                    args.profile = true;
                }
                "--picker" => {
                    // Open the media picker on a tab (screenshots).
                    if let Some(v) = argv.get(i + 1) {
                        args.picker = Some(v.clone());
                        i += 1;
                    }
                }
                "--sticker-pack" => {
                    args.sticker_pack = true;
                }
                "--debug" => {
                    // Opt-in debug mode: banner + inspector +
                    // structured tracing (docs/REAL-TEST-FLOW.md).
                    args.debug = true;
                }
                "--dev-protocol" => {
                    // Opt-in local dev-agent channel; implies
                    // debug so the trace ring feeds state dumps.
                    args.dev_protocol = true;
                    args.debug = true;
                }
                "--state-dump" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.state_dump = Some(v.clone());
                        i += 1;
                    }
                }
                "--diagnostic-bundle" => {
                    args.diagnostic_bundle = true;
                }
                "--surface" => {
                    // One flag per surface (RIF-271): the
                    // catalog in QA_SURFACES maps each name to
                    // the screen or QA hook that opens it.
                    if let Some(v) = argv.get(i + 1) {
                        args.apply_surface(v);
                        i += 1;
                    }
                }
                "--saturation" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.saturation = v.parse().unwrap_or(1.0);
                        i += 1;
                    }
                }
                "--contrast" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.contrast = v.parse().unwrap_or(1.0);
                        i += 1;
                    }
                }
                _ => {
                    // A positional token with a registered link
                    // scheme is a deep link the OS handed over;
                    // every other unknown token stays ignored,
                    // exactly as before.
                    crate::deep_link::capture_arg(&mut args.deep_link, &argv[i]);
                }
            }
            i += 1;
        }
        args
    }

    /// Opens the named QA surface (RIF-271): a top-level
    /// screen by name, or one of the dialog/panel surfaces in
    /// [`QA_SURFACES`], each mapped to the existing QA hook
    /// that seeds it. Unknown names are ignored, like every
    /// QA hook. Returns whether the name was known.
    pub(crate) fn apply_surface(&mut self, name: &str) -> bool {
        if let Some(screen) = Screen::parse(name) {
            self.screen = screen;
            self.screen_explicit = true;
            if screen == Screen::Debug {
                self.debug = true;
            }
            return true;
        }
        match name {
            "new-chat" => self.new_chat_open = true,
            "new-contact" => self.new_contact_form = true,
            "new-group" => self.new_group = true,
            "new-group-info" => self.new_group_info = true,
            "create-community" => self.create_community = true,
            "calls-picker" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.calls_picker = true;
            }
            "call-link-create" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.call_link_create = true;
            }
            "calls-join-link" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.calls_join_link = true;
            }
            "profile" => self.profile = true,
            "verify" => {
                self.verify = true;
                self.profile = true;
            }
            "catalog" => {
                self.catalog = true;
                self.profile = true;
            }
            "help" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.help_page = true;
            }
            "blocked" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.blocked_page = true;
            }
            "own-business-editor" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.own_business_editor = true;
            }
            "status-composer" => {
                self.screen = Screen::Updates;
                self.screen_explicit = true;
                self.status_composer = true;
            }
            "status-viewer" => {
                self.screen = Screen::Updates;
                self.screen_explicit = true;
                self.status_viewer = true;
            }
            "pair-form" => {
                self.screen = Screen::Connect;
                self.screen_explicit = true;
                self.pair_form = true;
            }
            "lock-prompt" => self.lock_prompt = true,
            "error-notice" => self.error_notice = true,
            _ => return false,
        }
        true
    }
}

/// Every surface reachable by `--surface <name>` (RIF-271):
/// all top-level screens plus the dialog/panel surfaces.
/// The dev protocol's `surfaces` action returns this list;
/// keep it in lockstep with `apply_surface`.
pub(crate) const QA_SURFACES: &[&str] = &[
    "chats",
    "calls",
    "channels",
    "groups",
    "communities",
    "starred",
    "archived",
    "locked",
    "labels",
    "updates",
    "settings",
    "connect",
    "debug",
    "new-chat",
    "new-contact",
    "new-group",
    "new-group-info",
    "create-community",
    "calls-picker",
    "call-link-create",
    "calls-join-link",
    "profile",
    "verify",
    "catalog",
    "help",
    "blocked",
    "own-business-editor",
    "status-composer",
    "status-viewer",
    "pair-form",
    "lock-prompt",
    "error-notice",
];

#[cfg(test)]
mod surface_tests {
    use super::*;

    fn parse(argv: &[&str]) -> Args {
        Args::parse_from(argv.iter().map(|s| (*s).to_owned()).collect())
    }

    #[test]
    fn every_catalog_surface_is_reachable_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for name in QA_SURFACES {
            assert!(seen.insert(*name), "duplicate surface {name}");
            let mut args = parse(&["whatNext"]);
            assert!(args.apply_surface(name), "surface {name} is catalogued but not reachable");
        }
        for screen in Screen::ALL {
            assert!(QA_SURFACES.contains(&screen.name()), "screen {} missing", screen.name());
        }
    }

    #[test]
    fn dev_flags_parse() {
        let args = parse(&[
            "whatNext",
            "--dev-protocol",
            "--state-dump",
            "/tmp/dump.json",
            "--diagnostic-bundle",
            "--surface",
            "calls-picker",
        ]);
        assert!(args.dev_protocol && args.debug && args.diagnostic_bundle);
        assert_eq!(args.state_dump.as_deref(), Some("/tmp/dump.json"));
        assert!(args.calls_picker && args.screen == Screen::Calls);
        let plain = parse(&["whatNext"]);
        assert!(!plain.dev_protocol && !plain.diagnostic_bundle && plain.state_dump.is_none());
    }
}
