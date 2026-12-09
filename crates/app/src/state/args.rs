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
    custom_theme: &core::theme::CustomTheme,
) -> Tokens {
    let treatment = treatment_override.effective(dark);
    let scheme = if dark { Tokens::dark() } else { Tokens::light() };
    // The Custom Theme layers over the native scheme before
    // the calibration adjust, so saturation and contrast
    // treat custom colors like native ones. Disabled, it is
    // the identity and the native table paints exactly.
    let (scheme, _warnings) = custom_theme.apply(scheme);
    scheme.with_treatment(treatment).adjust(saturation, contrast).with_glow(false)
}

#[derive(Debug, Clone, Default)]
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
    /// QA hook (--demo-session): enter the in-app demo
    /// session as the connect screen's demo entry does
    /// (screenshots).
    pub(crate) demo_session: bool,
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
    /// QA hook (--gallery-item-menu): open the profile
    /// dock gallery on Media with the first item's context
    /// menu staged open (screenshots; demo/fake only,
    /// implies --gallery media).
    pub(crate) gallery_item_menu: bool,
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
    /// QA hook (--own-business-editor [hours|categories|
    /// below-fold]): open Settings on the Edit profile panel
    /// with that own business surface staged (screenshots;
    /// pairs with --fake-backend --fake-linked and the fake
    /// business fixture). Bare means the hours editor.
    pub(crate) own_business_editor: Option<OwnBusinessQa>,
    /// QA hook (--stage <path>): stage this file in the
    /// selected chat's composer (screenshots).
    pub(crate) stage: Option<String>,
    /// QA hook (--editor): open the photo editor on the staged
    /// photo (screenshots; pairs with --stage).
    pub(crate) editor: bool,
    /// QA hook (--editor-tools): seed the open editor with a
    /// pen stroke, placed text and a sticker, HD on
    /// (screenshots; pairs with --stage --editor).
    pub(crate) editor_tools: bool,
    /// QA hook (--send-staged): send whatever --stage staged,
    /// so a staged photo lands in the stream as a sent message
    /// (screenshots; pairs with --stage).
    pub(crate) send_staged: bool,
    pub(crate) live: bool,
    pub(crate) screen_explicit: bool,
    pub(crate) fake_backend: bool,
    pub(crate) fake_linked: bool,
    pub(crate) saturation: f32,
    /// QA hook (--custom-theme green|blue|purple|orange|pink|gradient):
    /// seed an enabled Custom Theme for captures.
    pub(crate) custom_theme_seed: Option<core::theme::CustomTheme>,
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
    /// QA hook (--debug-overlay): debug mode with the live
    /// performance overlay already open (screenshots).
    pub(crate) debug_overlay: bool,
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
    /// QA hook (--notifications): open the profile dock on
    /// its notifications page (screenshots).
    pub(crate) notifications: bool,
    /// QA hook (--group-page settings|invite|reported|requests):
    /// open the profile dock on a drilled group management
    /// page (screenshots).
    pub(crate) group_page: Option<&'static str>,
    pub(crate) header_menu: bool,
    /// QA hook (--row-menu): open the first chat's row
    /// context menu over the chat list (screenshots).
    pub(crate) row_menu: bool,
    /// QA hook (--hover-row): stage the first chat row's
    /// hover menu chevron (screenshots; the rig has no
    /// pointer to hover with).
    pub(crate) hover_row: bool,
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
    /// QA hook (--event-calendar): open the event builder
    /// with its date calendar grid already open
    /// (screenshots; demo/fake only, implies
    /// --event-builder).
    pub(crate) event_calendar: bool,
    /// QA hook (--location-dialog): open the location dialog
    /// over the selected chat with a seeded draft
    /// (screenshots).
    pub(crate) location_dialog: bool,
    /// QA hook (--location-state <word>): seed the location
    /// dialog in one of its states (results, searching,
    /// empty, tiles-failed) for screenshots. Implies
    /// --location-dialog.
    pub(crate) location_state: Option<&'static str>,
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
    /// QA hook (--lists-intro): open the Lists intro popup
    /// over the chat list (screenshots).
    pub(crate) lists_intro: bool,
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
    /// QA hook (--app-lock): start on the app lock
    /// screen (screenshots).
    pub(crate) app_lock: bool,
    /// QA hook (--app-lock-state <word>): seed the app lock
    /// screen in one of its states (filled, wrong,
    /// password) for screenshots. Implies --app-lock.
    pub(crate) app_lock_state: Option<&'static str>,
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
    /// QA hook (--notify-page <key>): open Settings >
    /// Notifications on one category sub-page (screenshots).
    pub(crate) notify_page: Option<&'static str>,
    /// QA hook (--about-dialog): open the profile About
    /// dialog (screenshots).
    pub(crate) about_dialog: bool,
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
    /// QA hook (--status-composer-surface <name>): open the
    /// full-screen status composer on one of its surfaces
    /// (emoji, privacy, picker, media) for screenshots.
    pub(crate) status_composer_surface: Option<&'static str>,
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
    /// (screenshots of the error snackbar and its actions).
    pub(crate) error_notice: bool,
    /// QA hook (--frame-fallback): seed the renderer panic
    /// counter at its limit so the fallback surface draws
    /// (screenshots of the contained-frame surface).
    pub(crate) frame_fallback: bool,
    /// QA hook (--info-notice): seed a fresh Info toast
    /// (screenshots of the unified bottom-centered snackbar).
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
        let mut args = Self::from_env();
        args.live = false;
        args
    }

    pub(crate) fn from_env() -> Self {
        Self::parse(std::env::args().collect())
    }

    pub(crate) fn parse(argv: Vec<String>) -> Self {
        // Live is the default: an installed copy opens as the
        // real client (link screen or the stored session).
        // Demo data is opt-in via --demo only. Saturation and
        // contrast start neutral; every other flag is off.
        let mut args = Self { live: true, saturation: 1.0, contrast: 1.0, ..Self::default() };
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
                "--emboss" | "--ladder" | "--warmth" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.parse_treatment(&argv[i], v);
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
                "--event-calendar" => {
                    args.event_calendar = true;
                    args.event_builder = true;
                }
                "--gallery-item-menu" => {
                    args.gallery_item_menu = true;
                    args.gallery = Some("media".to_owned());
                    args.profile = true;
                }
                "--location-dialog" => args.location_dialog = true,
                "--location-state" => {
                    args.location_state = qa_state(
                        argv.get(i + 1),
                        &["results", "searching", "empty", "tiles-failed"],
                    );
                    args.location_dialog |= args.location_state.is_some();
                    i += usize::from(argv.get(i + 1).is_some());
                }
                "--forward-picker" => args.forward_picker = true,
                "--attach-menu" => args.attach_menu = true,
                "--menu-choice" => args.menu_choice = true,
                "--join-group" => args.join_group = true,
                "--contact-picker" => args.contact_picker = true,
                "--lists-intro" => args.lists_intro = true,
                "--channel-info" => args.channel_info = true,
                "--channel-poll" => args.channel_poll = true,
                "--lock-prompt" => args.lock_prompt = true,
                "--lock-create" => args.lock_create = true,
                "--lock-create-mismatch" => args.lock_create_mismatch = true,
                "--locked-open" => args.locked_open = true,
                "--app-lock" => args.app_lock = true,
                "--app-lock-state" => {
                    args.app_lock_state =
                        qa_state(argv.get(i + 1), &["filled", "wrong", "password"]);
                    args.app_lock |= args.app_lock_state.is_some();
                    i += usize::from(argv.get(i + 1).is_some());
                }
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
                            _ => None,
                        };
                    }
                }
                "--notify-page" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.notify_page = match v.as_str() {
                            "messages" => Some("messages"),
                            "groups" => Some("groups"),
                            "status" => Some("status"),
                            "calls" => Some("calls"),
                            _ => None,
                        };
                    }
                }
                "--about-dialog" => {
                    args.about_dialog = true;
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
                "--status-composer-surface" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.status_composer_surface = match v.as_str() {
                            "emoji" => Some("emoji"),
                            "privacy" => Some("privacy"),
                            "picker" => Some("picker"),
                            "media" => Some("media"),
                            _ => None,
                        };
                    }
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
                "--frame-fallback" => {
                    args.frame_fallback = true;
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
                // QA hook: drilled group page (screenshots).
                "--group-page" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.group_page = Some(match v.as_str() {
                            "invite" => "invite",
                            "reported" => "reported",
                            "requests" => "requests",
                            _ => "settings",
                        });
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
                "--editor" | "--editor-tools" => {
                    args.editor = true;
                    args.editor_tools = argv[i] == "--editor-tools";
                }
                "--send-staged" => args.send_staged = true,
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
                "--account-menu" => args.account_menu = true,
                "--demo-session" => args.demo_session = true,
                "--labels-menu" => args.labels_menu = true,
                "--live" => args.live = true,
                "--fake-backend" => {
                    // Live mode against the deterministic fake backend
                    // (implies --live; --fake-linked completes pairing).
                    args.live = true;
                    args.fake_backend = true;
                }
                "--fake-linked" => args.fake_linked = true,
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
                "--profile" => args.profile = true,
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
                "--notifications" => {
                    args.notifications = true;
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
                    args.own_business_editor = Some(match argv.get(i + 1).map(String::as_str) {
                        Some("categories") => {
                            i += 1;
                            OwnBusinessQa::Categories
                        }
                        Some("below-fold") => {
                            i += 1;
                            OwnBusinessQa::BelowFold
                        }
                        Some("hours") => {
                            i += 1;
                            OwnBusinessQa::Hours
                        }
                        _ => OwnBusinessQa::Hours,
                    });
                }
                "--header-menu" | "--row-menu" | "--list-menu" | "--hover-row" => {
                    args.header_menu |= argv[i] == "--header-menu";
                    args.row_menu |= argv[i] == "--row-menu";
                    args.hover_row |= argv[i] == "--hover-row";
                    args.list_menu |= argv[i] == "--list-menu";
                }
                "--reaction-picker" => args.reaction_picker = true,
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
                    // structured tracing (FOR_YOUR_AGENT.md).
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
                    // structured tracing.
                    args.debug = true;
                }
                "--debug-overlay" => {
                    args.debug = true;
                    args.debug_overlay = true;
                }
                "--custom-theme" => {
                    if let Some(v) = argv.get(i + 1) {
                        args.custom_theme_seed = parse_custom_theme_seed(v);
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
    /// The treatment sweep flags: each restamps one
    /// calibration field for this run only.
    fn parse_treatment(&mut self, flag: &str, v: &str) {
        match flag {
            "--emboss" => {
                self.treatment_override.emboss = match v {
                    "off" => Some(core::theme::EmbossStrength::Off),
                    "subtle" => Some(core::theme::EmbossStrength::Subtle),
                    "light" => Some(core::theme::EmbossStrength::Light),
                    "medium" => Some(core::theme::EmbossStrength::Medium),
                    _ => self.treatment_override.emboss,
                };
            }
            "--ladder" => {
                self.treatment_override.ladder_x100 = match v {
                    "1" => Some(100),
                    "1.5" => Some(150),
                    "2" => Some(200),
                    _ => self.treatment_override.ladder_x100,
                };
            }
            _ => {
                self.treatment_override.warmth = match v {
                    "cool" => Some(core::theme::Warmth::Cool),
                    "neutral" => Some(core::theme::Warmth::Neutral),
                    "warm" => Some(core::theme::Warmth::Warm),
                    _ => self.treatment_override.warmth,
                };
            }
        }
    }
}

/// The `--custom-theme` QA seed: an enabled theme in the
/// named accent, or the gradient example, for captures.
fn parse_custom_theme_seed(v: &str) -> Option<core::theme::CustomTheme> {
    use core::theme::{AccentChoice, CustomTheme};
    let accent = match v {
        "green" => AccentChoice::Green,
        "blue" => AccentChoice::Blue,
        "purple" => AccentChoice::Purple,
        "orange" => AccentChoice::Orange,
        "pink" => AccentChoice::Pink,
        "gradient" => {
            return Some(CustomTheme {
                enabled: true,
                gradient_enabled: true,
                gradient_from: "#7C3AED".to_owned(),
                gradient_to: "#DB2777".to_owned(),
                radius_scale_x100: 150,
                ..CustomTheme::default()
            });
        }
        _ => return None,
    };
    Some(CustomTheme { enabled: true, accent, ..CustomTheme::default() })
}

/// One QA state word from the next argv entry, when it is
/// one of the states the hook knows. Unknown words seed
/// nothing, like every QA hook.
fn qa_state<'a>(value: Option<&String>, known: &[&'a str]) -> Option<&'a str> {
    value.and_then(|v| known.iter().copied().find(|state| *state == v.as_str()))
}
