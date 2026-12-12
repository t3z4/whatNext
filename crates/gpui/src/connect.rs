//! Connect and session surfaces for the GPUI rewrite: the link
//! screen (QR, phone pairing code, passkey gate), the account
//! switcher, loading and sync, the offline and reconnect
//! banner, the update dialog and toast, crash recovery, and
//! the bug center.
//!
//! Anatomy ported from the settled egui shell, not invented:
//!
//! * link screen: `crates/app/src/connect.rs` over
//!   `connect_shell.rs`, the WA Web link page's own shell
//!   (cream wash `#FCF5EB`, one white card capped at 1060 pt
//!   with the 24 pt sheet radius and 52 by 44 pt padding,
//!   brand row, footer lines under the card). Two columns at
//!   card width 880 and up (heading and numbered steps left,
//!   the 264 pt QR slot right, help link under the steps,
//!   mode-switch link at the card's bottom right); one stacked
//!   column below that. The dark scheme follows the app's
//!   measured native dark ladder instead of flashing the light
//!   page inside a dark app, exactly as the egui palette does.
//! * phone mode: the centred 400 pt form column, country pill
//!   and number pill both 52 pt tall at radius 26, the green
//!   pill Next button, then the eight 52 pt code tiles in two
//!   rows of four. No caption under the tiles and no expiry
//!   countdown, the native panel's rule.
//! * passkey gate: `connect_passkey.rs`. The gate owns the
//!   whole card while it stands; the assertion stage is a
//!   chooser (security key first, phone second), then the
//!   running ceremony's progress line or hybrid QR, with the
//!   PIN prompt taking over the stage; the verification stage
//!   shows the code in the same tiles over a Confirm button.
//! * account switcher: `connect/account_menu.rs`, a 320 pt
//!   popup, current account in the header, one 44 pt row per
//!   other stored account (avatar slot at 26, label at 52),
//!   then profile, manage, add account, and the session rows
//!   with log out in the danger voice.
//! * update: `update/dialog.rs`. Checking and downloading are
//!   background work reported by toast and never open the
//!   dialog; the dialog is the decision surface for a standing
//!   offer, a staged restart, and a failure with a retry, on
//!   the house modal anatomy (scrim, 400 pt card, safe action
//!   first, confirming action last).
//! * bug center: `bug_center/popup.rs` over the platform
//!   [`BugLog`]: header with summary, search pill, state filter
//!   chips, report and bundle actions, the privacy note, then
//!   the entries with severity, state, count and meta lines.
//!   There is no crash banner (the platform rule): a pending
//!   crash report surfaces here, and [`crash_recovery`] is the
//!   dialog the caller opens for it, never an automatic strip.
//! * banner: the native list carries no syncing row, so
//!   [`connection_banner`] stays silent while online and while
//!   an ordinary sync runs with progress; it speaks for the
//!   states the egui shell names in the list (crashed, banned,
//!   in the danger voice) plus offline, reconnecting and
//!   sync-paused, in the warning voice of the sync-paused
//!   triangle family.
//!
//! Discipline, following `primitives` and `chat_list`: this
//! module owns no entity and no state. The caller entity owns
//! the platform state machines ([`ConnectState`],
//! [`UpdateState`], [`BugLog`]) and the small view values
//! below, passes them by reference each frame, and receives
//! every interaction back as a [`ConnectAction`] through a
//! plain function pointer. Text editing (phone number, PIN,
//! searches) belongs to the caller, as in the chat list's
//! search pill: fields here paint the value and report a focus
//! action. Animation clocks likewise stay with the caller; the
//! one animated value, the loading bar's phase, arrives as a
//! plain fraction.
//!
//! Strings arrive in [`ConnectStrings::for_locale`]: fields
//! with a catalog key resolve through [`crate::i18n`], the
//! rest carry paired English and Indonesian wording in the
//! constructor. Pre-formatted lines (account subtitles, bug
//! meta) ride in the view values.
//!
//! Honesty notes: icons paint through the vector
//! [`crate::icons`] facade; the brand disc carries the WDS
//! chat mark because no WhatsApp logo asset ships in the
//! facade, and the banner warning carries the info mark
//! because the bundled Material subset has no warning glyph.
//! Account avatars paint through the shared facade as the
//! own-account silhouette (no profile photo source stands
//! yet); the QR centre carries a plain disc where the egui shell paints the brand texture; font
//! weights need the bundled families registered before the
//! medium and semibold steps paint as measured; the loading
//! screen's wording and the offline banner's title have no
//! egui counterpart and are UNVERIFIED against a native
//! capture; the toast wears the primitives popup fill,
//! UNVERIFIED against a native snackbar capture, as
//! `primitives` already records.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, Stateful};

use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::platform::{
    pair_code_tiles, BugArea, BugKind, ConnectPhase, ConnectState, IssueFilter, IssueState,
    PairMode, PasskeyStage, Severity, UpdatePhase, UpdateState,
};
use crate::theme::{Color, Theme};
use crate::{a11y, primitives};

// ----------------------------------------------------------------
// Geometry, from the egui connect shell and tokens
// ----------------------------------------------------------------

/// The card never grows past this, however wide the window.
pub const CARD_MAX_W: f32 = 1060.0;
/// Card horizontal padding at desktop widths.
pub const CARD_PAD_X: f32 = 52.0;
/// Card horizontal padding on a narrow card.
pub const CARD_PAD_X_NARROW: f32 = 20.0;
/// Card vertical padding.
pub const CARD_PAD_Y: f32 = 44.0;
/// The phone form's width: country pill, number pill and
/// picker all span exactly it.
pub const FORM_W: f32 = 400.0;
/// The QR slot's side.
pub const QR_SLOT: f32 = 264.0;
/// Field pill height (country and number fields).
pub const FIELD_H: f32 = 52.0;
/// Field pill radius, half the field height.
pub const FIELD_RADIUS: f32 = 26.0;
/// Pair-code tile side; eight tiles, two rows of four.
pub const TILE: f32 = 52.0;
/// Account popup width cap.
pub const ACCOUNT_MENU_W: f32 = 320.0;
/// Account menu row height.
pub const ACCOUNT_ROW_H: f32 = 44.0;
/// Brand bar height over the connect wash.
pub const BRAND_BAR_H: f32 = 64.0;

/// The card's width for a window: the max sheet, or the window
/// minus a page margin on each side when narrower.
#[must_use]
pub fn card_width(window_width: f32) -> f32 {
    if !window_width.is_finite() || window_width <= 0.0 {
        return CARD_MAX_W;
    }
    CARD_MAX_W.min((window_width - 48.0).max(0.0))
}

/// Whether a card of this width lays the QR flow out in two
/// columns (steps left, code right) or stacks it.
#[must_use]
pub fn two_column(card_w: f32) -> bool {
    card_w >= 880.0
}

/// The account popup's height: one row per other stored
/// account plus the session rows, capped at the window so the
/// rows scroll inside it. The egui formula, unchanged.
#[must_use]
pub fn account_menu_height(
    can_log_out: bool,
    other_slots: usize,
    demo_active: bool,
    app_lock_enabled: bool,
    area_h: f32,
) -> f32 {
    let natural = (if can_log_out { 384.0 } else { 334.0 })
        + other_slots as f32 * 50.0
        + if demo_active { 50.0 } else { 0.0 }
        + if app_lock_enabled { 50.0 } else { 0.0 };
    if area_h.is_finite() {
        natural.min((area_h - 16.0).max(0.0))
    } else {
        natural
    }
}

// ----------------------------------------------------------------
// Palette: the link page's own in light, the native dark
// ladder in dark (connect_shell::Palette, ported 1:1)
// ----------------------------------------------------------------

/// The connect shell's palette in one scheme. Light is the WA
/// Web link page's own sourced values; dark follows the app
/// theme so the screen matches the scheme already chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectPalette {
    /// Page wash behind the card.
    pub wash: Color,
    /// Card surface.
    pub card: Color,
    /// Primary ink.
    pub ink: Color,
    /// Secondary ink (captions, footer lock line).
    pub ink_secondary: Color,
    /// Faint ink (terms and disclaimer under the card).
    pub ink_faint: Color,
    /// Hairlines: field borders, step discs, connectors.
    pub hairline: Color,
    /// Primary button green.
    pub button_green: Color,
    /// Link underline green.
    pub link_green: Color,
    /// QR module ink, a deep teal-charcoal, not pure black.
    pub qr_ink: Color,
    /// Whether this is the dark palette.
    pub dark: bool,
}

impl ConnectPalette {
    /// The palette for a theme. Light values are the sourced
    /// link-page tokens; dark reads the theme's measured
    /// rungs, so the two shells cannot drift.
    #[must_use]
    pub fn for_theme(theme: Theme) -> Self {
        let colors = theme.colors;
        if theme.is_dark() {
            Self {
                wash: colors.bg_panel,
                card: colors.bg_panel_alt,
                ink: colors.text_primary,
                ink_secondary: colors.text_secondary,
                ink_faint: colors.text_faint,
                hairline: colors.bg_tile_alt,
                button_green: colors.accent,
                link_green: colors.accent,
                qr_ink: Color::opaque(0x19_3234),
                dark: true,
            }
        } else {
            Self {
                wash: Color::opaque(0xfc_f5eb),
                card: Color::opaque(0xffffff),
                ink: Color::opaque(0x1c_1e21),
                ink_secondary: Color::opaque(0x54_656f),
                ink_faint: Color::opaque(0x63_737d),
                hairline: Color::opaque(0xd1_d7db),
                button_green: Color::opaque(0x22_a861),
                link_green: Color::opaque(0x25_d366),
                qr_ink: Color::opaque(0x19_3234),
                dark: false,
            }
        }
    }
}

// ----------------------------------------------------------------
// Strings
// ----------------------------------------------------------------

/// Every label these surfaces paint, resolved for one locale
/// by [`ConnectStrings::for_locale`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectStrings {
    /// Brand wordmark beside the mark.
    pub wordmark: &'static str,
    /// Back button on the brand bar.
    pub back: &'static str,
    /// QR card heading.
    pub title: &'static str,
    /// Step one.
    pub step_open_phone: &'static str,
    /// Step two.
    pub step_linked_devices: &'static str,
    /// Step three.
    pub step_point_phone: &'static str,
    /// Help link under the steps, arrow included by render.
    pub need_help: &'static str,
    /// Mode switch to phone pairing.
    pub link_with_number: &'static str,
    /// Mode switch back to QR.
    pub link_with_qr: &'static str,
    /// QR slot while the payload is on its way.
    pub waiting_qr: &'static str,
    /// Pairing-code wait under the empty tiles.
    pub waiting_code: &'static str,
    /// Phone form heading.
    pub enter_phone_number: &'static str,
    /// Phone form instruction line.
    pub phone_subtitle: &'static str,
    /// Number field placeholder.
    pub phone_placeholder: &'static str,
    /// Country picker search placeholder.
    pub search_country: &'static str,
    /// The green pill that requests the code.
    pub get_pairing_code: &'static str,
    /// Tiles heading once a code stands.
    pub enter_code_on_phone: &'static str,
    /// Demo slot title.
    pub demo_title: &'static str,
    /// Demo slot body.
    pub demo_body: &'static str,
    /// Demo entry pill under the footer.
    pub try_demo: &'static str,
    /// Retry on a failed start.
    pub try_again: &'static str,
    /// Destructive fresh start beside the retry.
    pub start_fresh: &'static str,
    /// Footer sign-up line, first half.
    pub no_account: &'static str,
    /// Footer sign-up link.
    pub get_started: &'static str,
    /// Footer encryption line.
    pub footer_encrypted: &'static str,
    /// Footer terms line.
    pub terms_privacy: &'static str,
    /// Footer unofficial-client disclaimer.
    pub disclaimer: &'static str,
    /// Passkey card title.
    pub passkey_title: &'static str,
    /// Passkey chooser body.
    pub passkey_waiting_body: &'static str,
    /// Chooser primary: a security key.
    pub passkey_use_key: &'static str,
    /// Chooser secondary: the phone.
    pub passkey_use_phone: &'static str,
    /// Ceremony searching for the key.
    pub passkey_searching: &'static str,
    /// Ceremony waiting for the key touch.
    pub passkey_touch_key: &'static str,
    /// Ceremony hybrid QR instruction.
    pub passkey_phone_scan: &'static str,
    /// Ceremony phone connecting.
    pub passkey_phone_connecting: &'static str,
    /// Ceremony phone connected, approve there.
    pub passkey_phone_connected: &'static str,
    /// Ceremony waiting for phone approval.
    pub passkey_phone_authenticating: &'static str,
    /// Ceremony attempt refused, retry.
    pub passkey_uv_retry: &'static str,
    /// PIN prompt title.
    pub passkey_pin_title: &'static str,
    /// PIN set prompt title.
    pub passkey_pin_set_title: &'static str,
    /// PIN prompt body.
    pub passkey_pin_body: &'static str,
    /// PIN set prompt body.
    pub passkey_pin_set_body: &'static str,
    /// PIN field placeholder.
    pub passkey_pin_placeholder: &'static str,
    /// PIN continue.
    pub passkey_pin_continue: &'static str,
    /// PIN cancel.
    pub passkey_pin_cancel: &'static str,
    /// PIN attempts left template, `{count}` filled
    /// (the catalog `connect.passkey_pin_attempts`).
    pub passkey_pin_attempts: &'static str,
    /// Assertion submitted, finishing the link.
    pub passkey_verifying: &'static str,
    /// Verification stage body over the tiles.
    pub passkey_confirm_body: &'static str,
    /// Verification stage confirm button.
    pub passkey_confirm_button: &'static str,
    /// Account menu: profile row.
    pub my_profile: &'static str,
    /// Account menu: manage profiles row.
    pub manage_profiles: &'static str,
    /// Account menu: add account row.
    pub add_account: &'static str,
    /// Account menu: lock now row.
    pub lock_now: &'static str,
    /// Account menu: exit demo row.
    pub exit_demo: &'static str,
    /// Account menu: log out row.
    pub log_out: &'static str,
    /// Account menu: quit row.
    pub quit: &'static str,
    /// Stored account fallback label.
    pub stored_account: &'static str,
    /// Status line: backend starting.
    pub status_connecting: &'static str,
    /// Status line: waiting for the QR scan.
    pub status_waiting_scan: &'static str,
    /// Status line: pairing code ready.
    pub status_code_ready: &'static str,
    /// Status line: passkey gate standing.
    pub status_passkey_required: &'static str,
    /// Status line: passkey confirmation standing.
    pub status_passkey_confirm: &'static str,
    /// Status line: linked.
    pub status_linked: &'static str,
    /// Status line: log out in flight.
    pub status_logging_out: &'static str,
    /// Status line: logged out.
    pub status_logged_out: &'static str,
    /// Status line prefix: the connection stopped.
    pub status_crashed: &'static str,
    /// Loading screen title. UNVERIFIED wording, see module.
    pub loading_title: &'static str,
    /// Sync banner title while a sync runs.
    pub syncing: &'static str,
    /// Sync-paused banner title.
    pub sync_paused: &'static str,
    /// Sync-paused banner body.
    pub sync_paused_sub: &'static str,
    /// Offline banner title. UNVERIFIED wording, see module.
    pub offline_title: &'static str,
    /// Offline banner body.
    pub offline_sub: &'static str,
    /// Reconnecting banner title.
    pub reconnecting: &'static str,
    /// Connection stopped banner title.
    pub connection_stopped: &'static str,
    /// Banned banner title.
    pub account_banned: &'static str,
    /// Banner retry action.
    pub retry: &'static str,
    /// Banner and dialog close.
    pub close: &'static str,
    /// Update dialog title, offer standing.
    pub update_title_available: &'static str,
    /// Update dialog title, staged.
    pub update_title_ready: &'static str,
    /// Update dialog title, failed.
    pub update_title_failed: &'static str,
    /// Update dialog title, current.
    pub update_title_up_to_date: &'static str,
    /// Update dialog current version row.
    pub update_current_version: &'static str,
    /// Update dialog new version row.
    pub update_new_version: &'static str,
    /// Update dialog release notes heading.
    pub update_notes_heading: &'static str,
    /// Update dialog safe action.
    pub update_later: &'static str,
    /// Update primary: download the offer.
    pub update_now: &'static str,
    /// Update primary: restart into the staged build.
    pub update_restart_now: &'static str,
    /// Update primary: run the staged installer.
    pub update_install_now: &'static str,
    /// Update primary after a failure.
    pub update_retry: &'static str,
    /// Update checking body and busy toast.
    pub update_checking: &'static str,
    /// Update toast offer line template, `{version}` filled
    /// (the catalog `about_page.status_available`).
    pub update_available: &'static str,
    /// Update toast offer line with no version named.
    pub update_available_generic: &'static str,
    /// Update toast downloading template, `{percent}` filled
    /// (the catalog `about_page.dialog_downloading`).
    pub update_downloading: &'static str,
    /// Update toast downloading line with no fraction known.
    pub update_downloading_unknown: &'static str,
    /// Update dialog ready body template, `{version}` filled
    /// (the catalog `about_page.dialog_ready_body`).
    pub update_ready_body: &'static str,
    /// Update dialog ready body, staged installer template,
    /// `{version}` filled (the catalog
    /// `about_page.dialog_ready_body_installer`).
    pub update_ready_body_installer: &'static str,
    /// Update toast ready line, staged build.
    pub update_status_ready: &'static str,
    /// Update toast ready line, staged installer.
    pub update_status_ready_installer: &'static str,
    /// Update up-to-date body.
    pub update_up_to_date: &'static str,
    /// System-package update body.
    pub update_system_package_body: &'static str,
    /// System-package release page link.
    pub update_release_page: &'static str,
    /// Crash recovery title.
    pub crash_title: &'static str,
    /// Crash recovery restart action.
    pub crash_restart: &'static str,
    /// Report action, crash and bug rows.
    pub report: &'static str,
    /// Copy error details action.
    pub copy_details: &'static str,
    /// Bug center title.
    pub bug_center: &'static str,
    /// Bug center search placeholder.
    pub bug_search_hint: &'static str,
    /// Bug center empty title.
    pub bug_empty: &'static str,
    /// Bug center empty caption.
    pub bug_empty_caption: &'static str,
    /// Bug center no-matches line.
    pub bug_no_matches: &'static str,
    /// Bug center report-all action.
    pub bug_report_all: &'static str,
    /// Bug center copy-bundle action.
    pub bug_copy_bundle: &'static str,
    /// Bug center export-bundle action.
    pub bug_export_bundle: &'static str,
    /// Bug center clear-all action.
    pub bug_clear_all: &'static str,
    /// Why the bundle actions rest disabled while no issue
    /// is visible (the catalog `bug_center.nothing_to_report`,
    /// the egui hover reason).
    pub bug_nothing_to_report: &'static str,
    /// Bug center privacy note.
    pub bug_privacy_note: &'static str,
    /// Bug entry crash meta.
    pub bug_crash: &'static str,
    /// Bug entry last-seen meta word.
    pub bug_last: &'static str,
    /// Bug entry details toggle, closed.
    pub bug_details: &'static str,
    /// Bug entry details toggle, open.
    pub bug_hide_details: &'static str,
    /// Bug entry mark-seen action.
    pub bug_mark_seen: &'static str,
    /// Bug entry mark-reported action.
    pub bug_mark_reported: &'static str,
    /// Bug entry mark-fixed action.
    pub bug_mark_fixed: &'static str,
    /// Bug entry reopen action.
    pub bug_reopen: &'static str,
    /// Bug filter chip: all states.
    pub bug_filter_all: &'static str,
    /// Bug filter chip and state label: new.
    pub bug_filter_new: &'static str,
    /// Bug filter chip and state label: seen.
    pub bug_filter_seen: &'static str,
    /// Bug filter chip and state label: reported.
    pub bug_filter_reported: &'static str,
    /// Bug filter chip and state label: fixed.
    pub bug_filter_fixed: &'static str,
    /// Bug entry fixed-in template, `{version}` filled
    /// (the catalog `bug_center.fixed_in`).
    pub bug_fixed_in: &'static str,
    /// Bug severity label: low.
    pub bug_severity_low: &'static str,
    /// Bug severity label: medium.
    pub bug_severity_medium: &'static str,
    /// Bug severity label: high.
    pub bug_severity_high: &'static str,
    /// Bug severity label: critical.
    pub bug_severity_critical: &'static str,
    /// Bug center summary template, counts filled (the
    /// catalog `bug_center.summary`).
    pub bug_summary: &'static str,
    /// Empty bug center report action.
    pub bug_report_bug: &'static str,
    /// No-matches recovery action.
    pub bug_show_all: &'static str,
    /// No-matches caption.
    pub bug_no_match_caption: &'static str,
    /// Bug search clear accessible name.
    pub bug_search_clear: &'static str,
    /// Bug row copy-markdown action.
    pub bug_copy_markdown: &'static str,
    /// Bug detail fingerprint label.
    pub bug_fingerprint: &'static str,
    /// Bug severity chip accessible description.
    pub bug_change_severity: &'static str,
    /// Bug detail severity action template, `{level}`
    /// filled (the catalog `bug_center.severity_action`).
    pub bug_severity_action: &'static str,
    /// Pairing-code request with no number typed.
    pub enter_number_first: &'static str,
    /// The standing pairing code expired unscanned.
    pub code_expired: &'static str,
    /// A switch target no stored slot stands behind.
    pub account_not_stored: &'static str,
}

impl ConnectStrings {
    /// The table for a locale: fields with a catalog key
    /// resolve through it, so the paint cannot drift from
    /// the catalog the completion copied in; the rest pick
    /// between the two wordings below, kept side by side so
    /// the pair cannot drift apart. A field-to-key mapping
    /// test below pins every catalog field.
    #[must_use]
    pub fn for_locale(locale: Locale) -> Self {
        Self {
            wordmark: "whatNext",
            back: i18n::t("common.back", locale),
            title: i18n::t("connect.title", locale),
            step_open_phone: i18n::t("connect.step_open_phone", locale),
            step_linked_devices: i18n::t("connect.step_linked_devices", locale),
            step_point_phone: i18n::t("connect.step_point_phone", locale),
            need_help: i18n::t("connect.need_help", locale),
            link_with_number: i18n::t("connect.link_with_number", locale),
            link_with_qr: i18n::t("connect.link_with_qr", locale),
            waiting_qr: i18n::t("connect.waiting_qr", locale),
            waiting_code: i18n::t("connect.waiting_code", locale),
            enter_phone_number: i18n::t("connect.enter_phone_number", locale),
            phone_subtitle: i18n::t("connect.phone_subtitle", locale),
            phone_placeholder: "812 3456 7890",
            search_country: i18n::t("connect.search_country", locale),
            get_pairing_code: i18n::t("connect.get_pairing_code", locale),
            enter_code_on_phone: i18n::t("connect.enter_code_on_phone", locale),
            demo_title: i18n::t("connect.demo_title", locale),
            demo_body: i18n::t("connect.demo_body", locale),
            try_demo: i18n::t("connect.try_demo", locale),
            try_again: i18n::t("connect.try_again", locale),
            start_fresh: i18n::t("connect.start_fresh", locale),
            no_account: i18n::t("connect.no_account", locale),
            get_started: i18n::t("connect.get_started", locale),
            footer_encrypted: i18n::t("connect.footer_encrypted", locale),
            terms_privacy: i18n::t("connect.terms_privacy", locale),
            disclaimer: i18n::t("connect.disclaimer", locale),
            passkey_title: i18n::t("connect.passkey_title", locale),
            passkey_waiting_body: i18n::t("connect.passkey_waiting_body", locale),
            passkey_use_key: i18n::t("connect.passkey_use_key", locale),
            passkey_use_phone: i18n::t("connect.passkey_use_phone", locale),
            passkey_searching: i18n::t("connect.passkey_searching", locale),
            passkey_touch_key: i18n::t("connect.passkey_touch_key", locale),
            passkey_phone_scan: i18n::t("connect.passkey_phone_scan", locale),
            passkey_phone_connecting: i18n::t("connect.passkey_phone_connecting", locale),
            passkey_phone_connected: i18n::t("connect.passkey_phone_connected", locale),
            passkey_phone_authenticating: i18n::t("connect.passkey_phone_authenticating", locale),
            passkey_uv_retry: i18n::t("connect.passkey_uv_retry", locale),
            passkey_pin_title: i18n::t("connect.passkey_pin_title", locale),
            passkey_pin_set_title: i18n::t("connect.passkey_pin_set_title", locale),
            passkey_pin_body: i18n::t("connect.passkey_pin_body", locale),
            passkey_pin_set_body: i18n::t("connect.passkey_pin_set_body", locale),
            passkey_pin_placeholder: "PIN",
            passkey_pin_continue: i18n::t("connect.passkey_pin_continue", locale),
            passkey_pin_cancel: i18n::t("connect.passkey_pin_cancel", locale),
            passkey_pin_attempts: i18n::t("connect.passkey_pin_attempts", locale),
            passkey_verifying: i18n::t("connect.passkey_verifying", locale),
            passkey_confirm_body: i18n::t("connect.passkey_confirm_body", locale),
            passkey_confirm_button: i18n::t("connect.passkey_confirm_button", locale),
            my_profile: i18n::t("profile.my_title", locale),
            manage_profiles: i18n::t("account.manage_profiles", locale),
            add_account: i18n::t("account.add_account", locale),
            lock_now: pick(locale, "Lock now", "Kunci sekarang"),
            exit_demo: i18n::t("account.exit_demo", locale),
            log_out: i18n::t("account.log_out", locale),
            quit: i18n::t("account.quit", locale),
            stored_account: i18n::t("account.stored_account", locale),
            status_connecting: i18n::t("connect.status_connecting", locale),
            status_waiting_scan: i18n::t("connect.status_waiting_scan", locale),
            status_code_ready: i18n::t("connect.status_code_ready", locale),
            status_passkey_required: i18n::t("connect.status_passkey_required", locale),
            status_passkey_confirm: i18n::t("connect.status_passkey_confirm", locale),
            status_linked: i18n::t("connect.status_linked", locale),
            status_logging_out: i18n::t("connect.status_logging_out", locale),
            status_logged_out: i18n::t("connect.status_logged_out", locale),
            status_crashed: pick(locale, "The connection stopped", "Koneksi berhenti"),
            loading_title: pick(locale, "Loading your chats", "Memuat chat Anda\u{2026}"),
            syncing: pick(locale, "Syncing\u{2026}", "Menyinkronkan\u{2026}"),
            sync_paused: i18n::t("settings.sync_paused", locale),
            sync_paused_sub: i18n::t("settings.sync_paused_sub", locale),
            offline_title: pick(locale, "No connection", "Tidak ada koneksi internet"),
            offline_sub: pick(
                locale,
                "Check your internet connection.",
                "Periksa koneksi Anda; whatNext akan menyambung lagi sendiri.",
            ),
            reconnecting: pick(locale, "Reconnecting\u{2026}", "Menyambung lagi\u{2026}"),
            connection_stopped: i18n::t("chats.connection_stopped", locale),
            account_banned: i18n::t("chats.account_banned", locale),
            retry: i18n::t("notice.retry", locale),
            close: i18n::t("common.close", locale),
            update_title_available: i18n::t("about_page.dialog_title_available", locale),
            update_title_ready: i18n::t("about_page.dialog_title_ready", locale),
            update_title_failed: i18n::t("about_page.dialog_title_failed", locale),
            update_title_up_to_date: i18n::t("about_page.dialog_title_up_to_date", locale),
            update_current_version: i18n::t("about_page.dialog_current_version", locale),
            update_new_version: i18n::t("about_page.dialog_new_version", locale),
            update_notes_heading: i18n::t("about_page.dialog_notes_heading", locale),
            update_later: i18n::t("about_page.dialog_later", locale),
            update_now: i18n::t("about_page.update_now", locale),
            update_restart_now: i18n::t("about_page.restart_now", locale),
            update_install_now: i18n::t("about_page.install_now", locale),
            update_retry: i18n::t("about_page.dialog_retry", locale),
            update_checking: i18n::t("about_page.status_checking", locale),
            update_available: i18n::t("about_page.status_available", locale),
            update_available_generic: i18n::t("about_page.status_available_generic", locale),
            update_downloading: i18n::t("about_page.dialog_downloading", locale),
            update_downloading_unknown: i18n::t("about_page.dialog_downloading_unknown", locale),
            update_ready_body: i18n::t("about_page.dialog_ready_body", locale),
            update_ready_body_installer: i18n::t("about_page.dialog_ready_body_installer", locale),
            update_status_ready: i18n::t("about_page.status_ready", locale),
            update_status_ready_installer: i18n::t("about_page.status_ready_installer", locale),
            update_up_to_date: i18n::t("about_page.status_up_to_date", locale),
            update_system_package_body: i18n::t("about_page.system_package_body", locale),
            update_release_page: i18n::t("about_page.release_page", locale),
            crash_title: i18n::t("bug_center.crash", locale),
            crash_restart: pick(locale, "Restart whatNext", "Mulai ulang whatNext"),
            report: i18n::t("error.report", locale),
            copy_details: i18n::t("error.copy_details", locale),
            bug_center: i18n::t("nav.bug_center", locale),
            bug_search_hint: i18n::t("bug_center.search_hint", locale),
            bug_empty: i18n::t("bug_center.empty", locale),
            bug_empty_caption: i18n::t("bug_center.empty_caption", locale),
            bug_no_matches: i18n::t("bug_center.no_matches", locale),
            bug_report_all: i18n::t("bug_center.report_all", locale),
            bug_copy_bundle: i18n::t("bug_center.copy_bundle", locale),
            bug_export_bundle: i18n::t("bug_center.export_bundle", locale),
            bug_clear_all: i18n::t("bug_center.clear_all", locale),
            bug_nothing_to_report: i18n::t("bug_center.nothing_to_report", locale),
            bug_privacy_note: i18n::t("bug_center.privacy_note", locale),
            bug_crash: i18n::t("bug_center.crash", locale),
            bug_last: i18n::t("bug_center.last", locale),
            bug_details: i18n::t("bug_center.details", locale),
            bug_hide_details: i18n::t("bug_center.hide_details", locale),
            bug_mark_seen: i18n::t("bug_center.mark_seen", locale),
            bug_mark_reported: i18n::t("bug_center.mark_reported", locale),
            bug_mark_fixed: i18n::t("bug_center.mark_fixed", locale),
            bug_reopen: i18n::t("bug_center.reopen", locale),
            bug_filter_all: i18n::t("bug_center.filter_all", locale),
            bug_filter_new: i18n::t("bug_center.state_new", locale),
            bug_filter_seen: i18n::t("bug_center.state_seen", locale),
            bug_filter_reported: i18n::t("bug_center.state_reported", locale),
            bug_filter_fixed: i18n::t("bug_center.state_fixed", locale),
            bug_fixed_in: i18n::t("bug_center.fixed_in", locale),
            bug_severity_low: i18n::t("bug_center.severity_low", locale),
            bug_severity_medium: i18n::t("bug_center.severity_medium", locale),
            bug_severity_high: i18n::t("bug_center.severity_high", locale),
            bug_severity_critical: i18n::t("bug_center.severity_critical", locale),
            bug_summary: i18n::t("bug_center.summary", locale),
            bug_report_bug: i18n::t("bug_center.report_bug", locale),
            bug_show_all: i18n::t("bug_center.show_all", locale),
            bug_no_match_caption: i18n::t("chats.no_match_caption", locale),
            bug_search_clear: i18n::t("search.clear", locale),
            bug_copy_markdown: i18n::t("bug_center.copy_markdown", locale),
            bug_fingerprint: i18n::t("bug_center.fingerprint", locale),
            bug_change_severity: i18n::t("bug_center.change_severity", locale),
            bug_severity_action: i18n::t("bug_center.severity_action", locale),
            enter_number_first: i18n::t("connect.enter_number_first", locale),
            code_expired: i18n::t("connect.code_expired", locale),
            account_not_stored: pick(
                locale,
                "That account is not stored on this device.",
                "Akun itu tidak tersimpan di perangkat ini.",
            ),
        }
    }
}

/// One line with no catalog key yet, in the locale asked
/// for, kept side by side so the pair cannot drift apart.
fn pick(locale: Locale, en: &'static str, id: &'static str) -> &'static str {
    match locale {
        Locale::En => en,
        Locale::Id => id,
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Which authenticator the passkey chooser picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasskeyTransport {
    /// A security key on this computer.
    SecurityKey,
    /// The phone holding the passkey, over the hybrid QR.
    Phone,
}

/// Everything these surfaces can ask their owner to do. The
/// owner applies the mutation (platform state machine, backend
/// dispatch, navigation) and notifies; this module never
/// mutates anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectAction {
    /// Leave the connect screen (linked status view, or cancel
    /// an add-account pairing back to the parked account).
    Back,
    /// Open WhatsApp's help centre.
    NeedHelp,
    /// Switch the pair mode; the owner flips
    /// [`ConnectState::pair_mode`] and closes the picker.
    SetPairMode(PairMode),
    /// Open or close the country picker.
    ToggleCountryPicker,
    /// Focus the country picker's search editor.
    FocusCountrySearch,
    /// Pick a country by ISO code.
    PickCountry(String),
    /// Focus the phone number editor.
    FocusPhoneNumber,
    /// The green Next pill: request the pairing code. The
    /// owner validates the number first, as the egui flow does.
    RequestPairCode,
    /// Retry a failed live start.
    RetryStart,
    /// Start fresh over stranded data. Destructive: the owner
    /// parks its confirmation, this action never confirms.
    StartFresh,
    /// Enter the demo session from the footer pill.
    TryDemo,
    /// Footer sign-up link.
    GetStarted,
    /// Footer terms link.
    TermsPrivacy,
    /// Passkey chooser pick.
    StartPasskeyCeremony(PasskeyTransport),
    /// Focus the PIN editor.
    FocusPasskeyPin,
    /// Hand the typed PIN to the waiting authenticator.
    AnswerPasskeyPin,
    /// Cancel the PIN prompt, ending the check.
    CancelPasskeyPin,
    /// Confirm the verification code; only dispatched while
    /// [`ConnectState::can_confirm_passkey`] holds.
    ConfirmPasskey,
    /// Switch to a stored account slot by id.
    SwitchAccount(String),
    /// Account menu: my profile.
    MyProfile,
    /// Account menu: manage profiles.
    ManageProfiles,
    /// Account menu: pair a fresh account slot.
    AddAccount,
    /// Account menu: lock the app now.
    LockNow,
    /// Account menu: leave the demo session.
    ExitDemo,
    /// Account menu: log out. The owner confirms first.
    LogOut,
    /// Account menu: quit the app.
    Quit,
    /// Banner retry (reconnect, resume sync).
    BannerRetry,
    /// Banner dismiss; the owner records it for this episode.
    BannerDismiss,
    /// Update dialog safe action, backdrop click, or toast
    /// dismiss: close without acting.
    UpdateLater,
    /// Update primary: download, restart, install or retry,
    /// decided by the phase the owner already holds.
    UpdatePrimary,
    /// System-package update: open the release page.
    UpdateReleasePage,
    /// Crash recovery: restart the app.
    CrashRestart,
    /// Crash recovery or a bug row: report on GitHub.
    ReportBug(Option<usize>),
    /// Crash recovery or a bug row: copy the scrubbed details.
    CopyBugDetails(Option<usize>),
    /// Crash recovery close, or bug center close.
    ClosePanel,
    /// Bug center: focus the search editor.
    FocusBugSearch,
    /// Bug center: clear the search query.
    ClearBugSearch,
    /// Bug center: pick a state filter chip.
    SetBugFilter(IssueFilter),
    /// Bug center: report every visible issue.
    ReportAllBugs,
    /// Bug center: copy the bundle markdown.
    CopyBugBundle,
    /// Bug center: export the bundle to a file.
    ExportBugBundle,
    /// Bug center: clear the log.
    ClearBugs,
    /// Bug row: expand or collapse the details.
    ToggleBugDetails(usize),
    /// Bug row: move the entry to a state.
    SetBugState(usize, IssueState),
    /// Bug row: dismiss the entry.
    DismissBug(usize),
    /// Bug center empty state: report a new bug.
    ReportNewBug,
    /// Bug center no-matches state: clear query and filter.
    ClearBugFilters,
    /// Bug row: copy the entry as GitHub markdown.
    CopyBugMarkdown(usize),
    /// Bug row: cycle the entry severity.
    CycleBugSeverity(usize),
}

/// Callback into the caller entity, a plain function pointer
/// so the render helpers stay stateless.
pub type ConnectHandler<T> = fn(&mut T, ConnectAction, &mut Context<T>);

// ----------------------------------------------------------------
// View values the caller snapshots per frame
// ----------------------------------------------------------------

/// A QR module matrix, row-major, `width` modules a side.
/// The caller may hand a pre-encoded matrix over only while
/// [`ConnectState::can_show_qr`] holds; when it hands none,
/// the slot encodes the platform state's standing payload
/// itself through [`qr_matrix_for_payload`], so a stale
/// payload can never paint either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    /// Modules a side.
    pub width: usize,
    /// Row-major dark modules.
    pub modules: Vec<bool>,
}

impl QrMatrix {
    /// A matrix from row strings (`#` or `1` is a dark module),
    /// for tests and the fake backend. `None` unless the rows
    /// form a non-empty square.
    #[must_use]
    pub fn from_rows(rows: &[&str]) -> Option<Self> {
        let width = rows.len();
        if width == 0 || rows.iter().any(|row| row.chars().count() != width) {
            return None;
        }
        let modules =
            rows.iter().flat_map(|row| row.chars()).map(|c| c == '#' || c == '1').collect();
        Some(Self { width, modules })
    }

    /// Whether the matrix is a paintable square.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.modules.len() == self.width * self.width
    }

    /// The backend encoder's matrix, converted: the
    /// backend crate owns QR encoding (`backend::qr_matrix`,
    /// the `qrcode` crate already in the workspace), so the
    /// surface adds no encoder dependency of its own.
    #[must_use]
    pub fn from_backend(matrix: backend::QrMatrix) -> Self {
        Self { width: matrix.size, modules: matrix.modules }
    }

    /// One row as horizontal dark runs `(start, length)`, so
    /// the painter emits a handful of rects per row instead of
    /// one element per module.
    #[must_use]
    pub fn row_runs(&self, row: usize) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        if !self.is_valid() || row >= self.width {
            return runs;
        }
        let mut start: Option<usize> = None;
        for col in 0..self.width {
            let dark = self.modules[row * self.width + col];
            match (dark, start) {
                (true, None) => start = Some(col),
                (false, Some(begin)) => {
                    runs.push((begin, col - begin));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(begin) = start {
            runs.push((begin, self.width - begin));
        }
        runs
    }
}

/// Encode one pairing payload into the paintable matrix,
/// through the backend crate's encoder. `None` when the
/// payload does not fit a QR code, which real pairing
/// payloads always do; the slot then keeps its waiting
/// words instead of painting a broken code.
#[must_use]
pub fn qr_matrix_for_payload(payload: &str) -> Option<QrMatrix> {
    backend::qr_matrix(payload).ok().map(QrMatrix::from_backend)
}

/// One country in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountryOption {
    /// ISO code, reported back on pick.
    pub iso: String,
    /// Display name.
    pub name: String,
    /// Dial code without the plus.
    pub dial: String,
    /// Flag emoji text, caller-supplied.
    pub flag: String,
}

/// The phone pairing form's snapshot. The editors live with
/// the caller; this is what paints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhoneForm {
    /// Selected country name on the selector pill.
    pub country_name: String,
    /// Selected country flag emoji text.
    pub flag: String,
    /// Selected dial code without the plus; the field's fixed
    /// prefix slot.
    pub dial_code: String,
    /// National number as typed, empty for the placeholder.
    pub national_number: String,
    /// Whether the country picker stands open.
    pub picker_open: bool,
    /// Picker search query as typed.
    pub picker_query: String,
    /// Picker rows, already filtered by the caller.
    pub countries: Vec<CountryOption>,
    /// ISO code of the selected country, for the check mark.
    pub selected_iso: String,
    /// The code tiles stand instead of the form.
    pub code_shown: bool,
}

/// Where a running passkey ceremony stands, mirroring the
/// egui ceremony phases one for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyPhase {
    /// Ceremony starting.
    Starting,
    /// Looking for the security key.
    SearchingKey,
    /// Waiting for the key touch.
    TouchKey,
    /// Hybrid QR on screen, waiting for the phone scan.
    PhoneQr,
    /// Phone scanned, connecting.
    PhoneConnecting,
    /// Phone connected, approve there.
    PhoneConnected,
    /// Waiting for the phone approval.
    PhoneAuthenticating,
    /// Attempt refused; attempts left when the key reports it.
    UvRetry {
        /// Attempts remaining, when known.
        attempts_left: Option<u32>,
    },
}

/// The ceremony's PIN prompt snapshot. The draft itself stays
/// with the caller and is wiped when answered; only its
/// masked length paints here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinPrompt {
    /// Setting a new PIN rather than entering one.
    pub set_new: bool,
    /// Attempts remaining, when the key reports it.
    pub attempts_left: Option<u32>,
    /// Masked draft length for the field's dots.
    pub draft_len: usize,
}

/// The passkey ceremony's snapshot beside the platform stage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasskeyCeremony {
    /// Running phase; `None` is the chooser.
    pub phase: Option<CeremonyPhase>,
    /// A PIN prompt stands and owns the stage.
    pub pin_prompt: Option<PinPrompt>,
    /// The assertion was submitted; finishing the link.
    pub submitted: bool,
    /// The hybrid QR matrix while [`CeremonyPhase::PhoneQr`]
    /// stands.
    pub hybrid_qr: Option<QrMatrix>,
}

/// The connect screen's whole snapshot.
#[derive(Debug, Clone)]
pub struct ConnectView<'a> {
    /// The platform connect state machine.
    pub state: &'a ConnectState,
    /// The encoded QR matrix, only while the gate allows it.
    pub qr: Option<&'a QrMatrix>,
    /// Phone form snapshot for code mode.
    pub phone: &'a PhoneForm,
    /// Passkey ceremony snapshot while the gate stands.
    pub ceremony: &'a PasskeyCeremony,
    /// A failed live start's plain-language reason. Renders as
    /// the inline retry prompt in the QR slot or code panel,
    /// never a panel of its own.
    pub start_error: Option<&'a str>,
    /// The demo session: the slot names itself instead of
    /// painting a code-shaped graphic.
    pub demo: bool,
    /// The brand bar carries Back (linked status view, or an
    /// add-account pairing that can cancel). A plain pairing
    /// gate has no exit, the native rule.
    pub can_go_back: bool,
    /// Another stored account stands, so the brand bar
    /// carries the account switcher entry: a pairing or
    /// failed start is never a dead end while a stored
    /// account can be resumed, the egui account menu's
    /// reach from the connect screen.
    pub has_other_accounts: bool,
    /// Window width in points, for the card geometry.
    pub window_width: f32,
}

/// What owns the connect card this frame. One state owns the
/// whole card (the passkey gate); a failed start does not, it
/// renders inline in the slot the flow already shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectPresentation {
    /// Heading, steps and the QR slot (or its placeholder).
    Qr,
    /// The phone form.
    CodeForm,
    /// The eight code tiles.
    CodeTiles,
    /// The passkey gate replaces the flow.
    Passkey,
}

/// Decide the card's presentation from the state machine.
/// The passkey stage wins in either pair mode, exactly as the
/// egui card does.
#[must_use]
pub fn connect_presentation(view: &ConnectView<'_>) -> ConnectPresentation {
    if view.state.passkey.is_some() {
        return ConnectPresentation::Passkey;
    }
    match view.state.pair_mode {
        PairMode::Qr => ConnectPresentation::Qr,
        PairMode::Code if view.phone.code_shown => ConnectPresentation::CodeTiles,
        PairMode::Code => ConnectPresentation::CodeForm,
    }
}

/// One keyboard stop on these surfaces: the registry
/// entry Tab walks and the action Enter or Space
/// fires, so the painted control, its accessibility
/// node and its keyboard activation are one identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectFocusStop {
    /// The focus registry entry (id, name, order).
    pub entry: a11y::FocusEntry,
    /// The action activation dispatches.
    pub action: ConnectAction,
}

fn focus_stop(
    stops: &mut Vec<ConnectFocusStop>,
    group: a11y::FocusGroup,
    id: impl Into<String>,
    label: impl Into<String>,
    action: ConnectAction,
) {
    let order = i32::try_from(stops.len()).unwrap_or(i32::MAX);
    stops.push(ConnectFocusStop { entry: a11y::FocusEntry::new(id, label, group, order), action });
}

/// The connect screen's keyboard stops in painted
/// order: brand bar, the card's standing presentation,
/// then the footer. Only controls the frame paints
/// stand here, so Tab never walks an invisible stop.
/// The country rows are listbox options under the
/// search field, not stops of their own: typing
/// filters and Enter picks, the egui picker rule.
#[must_use]
pub fn connect_focus_stops(
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
) -> Vec<ConnectFocusStop> {
    let group = a11y::FocusGroup::ChatList;
    let mut stops = Vec::new();
    if view.has_other_accounts {
        focus_stop(
            &mut stops,
            group,
            "connect-accounts",
            strings.manage_profiles,
            ConnectAction::ManageProfiles,
        );
    }
    if view.can_go_back {
        focus_stop(&mut stops, group, "connect-back", strings.back, ConnectAction::Back);
    }
    let start_error_stops = |stops: &mut Vec<ConnectFocusStop>| {
        focus_stop(
            stops,
            group,
            "connect-retry-start",
            strings.try_again,
            ConnectAction::RetryStart,
        );
        focus_stop(
            stops,
            group,
            "connect-start-fresh",
            strings.start_fresh,
            ConnectAction::StartFresh,
        );
    };
    match connect_presentation(view) {
        ConnectPresentation::Qr => {
            if view.start_error.is_some() {
                start_error_stops(&mut stops);
            }
            focus_stop(
                &mut stops,
                group,
                "connect-help",
                strings.need_help,
                ConnectAction::NeedHelp,
            );
            focus_stop(
                &mut stops,
                group,
                "connect-to-phone",
                strings.link_with_number,
                ConnectAction::SetPairMode(PairMode::Code),
            );
        }
        ConnectPresentation::CodeForm | ConnectPresentation::CodeTiles => {
            if view.start_error.is_some() {
                start_error_stops(&mut stops);
            } else if !view.phone.code_shown {
                focus_stop(
                    &mut stops,
                    group,
                    "connect-country",
                    view.phone.country_name.clone(),
                    ConnectAction::ToggleCountryPicker,
                );
                if view.phone.picker_open {
                    focus_stop(
                        &mut stops,
                        group,
                        "connect-country-search",
                        strings.search_country,
                        ConnectAction::FocusCountrySearch,
                    );
                }
                focus_stop(
                    &mut stops,
                    group,
                    "connect-phone",
                    strings.enter_phone_number,
                    ConnectAction::FocusPhoneNumber,
                );
                focus_stop(
                    &mut stops,
                    group,
                    "connect-next",
                    strings.get_pairing_code,
                    ConnectAction::RequestPairCode,
                );
            }
            focus_stop(
                &mut stops,
                group,
                "connect-to-qr",
                strings.link_with_qr,
                ConnectAction::SetPairMode(PairMode::Qr),
            );
        }
        ConnectPresentation::Passkey => {
            if view.state.can_confirm_passkey() {
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-confirm",
                    strings.passkey_confirm_button,
                    ConnectAction::ConfirmPasskey,
                );
            } else if view.ceremony.pin_prompt.is_some() {
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-pin",
                    strings.passkey_pin_placeholder,
                    ConnectAction::FocusPasskeyPin,
                );
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-pin-continue",
                    strings.passkey_pin_continue,
                    ConnectAction::AnswerPasskeyPin,
                );
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-pin-cancel",
                    strings.passkey_pin_cancel,
                    ConnectAction::CancelPasskeyPin,
                );
            } else if !view.ceremony.submitted && view.ceremony.phase.is_none() {
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-key",
                    strings.passkey_use_key,
                    ConnectAction::StartPasskeyCeremony(PasskeyTransport::SecurityKey),
                );
                focus_stop(
                    &mut stops,
                    group,
                    "connect-passkey-phone",
                    strings.passkey_use_phone,
                    ConnectAction::StartPasskeyCeremony(PasskeyTransport::Phone),
                );
            }
        }
    }
    focus_stop(
        &mut stops,
        group,
        "connect-get-started",
        strings.get_started,
        ConnectAction::GetStarted,
    );
    focus_stop(
        &mut stops,
        group,
        "connect-terms",
        strings.terms_privacy,
        ConnectAction::TermsPrivacy,
    );
    focus_stop(&mut stops, group, "connect-demo", strings.try_demo, ConnectAction::TryDemo);
    stops
}

/// The crash dialog's keyboard stops, in the dialog
/// group so the registry traps Tab inside the modal
/// while it stands. Escape closes it through the
/// shell's escape path.
#[must_use]
pub fn crash_focus_stops(can_restart: bool, strings: &ConnectStrings) -> Vec<ConnectFocusStop> {
    let group = a11y::FocusGroup::Dialog;
    let mut stops = Vec::new();
    focus_stop(&mut stops, group, "crash-report", strings.report, ConnectAction::ReportBug(None));
    focus_stop(
        &mut stops,
        group,
        "crash-copy",
        strings.copy_details,
        ConnectAction::CopyBugDetails(None),
    );
    focus_stop(&mut stops, group, "crash-close", strings.close, ConnectAction::ClosePanel);
    if can_restart {
        focus_stop(
            &mut stops,
            group,
            "crash-restart",
            strings.crash_restart,
            ConnectAction::CrashRestart,
        );
    }
    stops
}

/// The account switcher's keyboard stops in painted
/// order: one per other stored account, then the
/// action rows the frame paints. The stops carry the
/// trapping account-switcher group, so Tab walks the
/// switcher only and never the connect controls (or
/// the rail) behind it while it stands open.
#[must_use]
pub fn account_focus_stops(
    view: &AccountSwitcherView<'_>,
    strings: &ConnectStrings,
) -> Vec<ConnectFocusStop> {
    let group = a11y::FocusGroup::AccountSwitcher;
    let mut stops = Vec::new();
    for slot in view.others {
        let label = if slot.label.is_empty() {
            strings.stored_account.to_owned()
        } else {
            slot.label.clone()
        };
        focus_stop(
            &mut stops,
            group,
            format!("account-switch-{}", slot.id),
            label,
            ConnectAction::SwitchAccount(slot.id.clone()),
        );
    }
    focus_stop(
        &mut stops,
        group,
        "account-my-profile",
        strings.my_profile,
        ConnectAction::MyProfile,
    );
    focus_stop(
        &mut stops,
        group,
        "account-manage",
        strings.manage_profiles,
        ConnectAction::ManageProfiles,
    );
    focus_stop(&mut stops, group, "account-add", strings.add_account, ConnectAction::AddAccount);
    if view.app_lock_enabled {
        focus_stop(&mut stops, group, "account-lock-now", strings.lock_now, ConnectAction::LockNow);
    }
    // Exit demo and Log out stand independently, the
    // egui menu rule: its height counts both rows, so
    // neither hides the other when both stand.
    if view.demo_active {
        focus_stop(
            &mut stops,
            group,
            "account-exit-demo",
            strings.exit_demo,
            ConnectAction::ExitDemo,
        );
    }
    if view.can_log_out {
        focus_stop(&mut stops, group, "account-log-out", strings.log_out, ConnectAction::LogOut);
    }
    focus_stop(&mut stops, group, "account-quit", strings.quit, ConnectAction::Quit);
    stops
}

/// The status line for a phase, in the locale's voice. The
/// card carries no standing status line while pairing; this
/// speaks only where a state must name itself (the QR slot's
/// unavailable words, the code panel's failure label, the
/// account header's subtitle).
#[must_use]
pub fn phase_label(phase: &ConnectPhase, strings: &ConnectStrings) -> String {
    match phase {
        ConnectPhase::Starting => strings.status_connecting.to_owned(),
        ConnectPhase::WaitingQr => strings.status_waiting_scan.to_owned(),
        ConnectPhase::CodeReady => strings.status_code_ready.to_owned(),
        ConnectPhase::PasskeyRequired => strings.status_passkey_required.to_owned(),
        ConnectPhase::PasskeyConfirm => strings.status_passkey_confirm.to_owned(),
        ConnectPhase::Linked => strings.status_linked.to_owned(),
        ConnectPhase::LoggingOut => strings.status_logging_out.to_owned(),
        ConnectPhase::LoggedOut => strings.status_logged_out.to_owned(),
        ConnectPhase::Banned(seconds) => {
            format!("{} ({seconds}s)", strings.account_banned.trim_end_matches('.'))
        }
        ConnectPhase::Lost(message) | ConnectPhase::Failed(message) => message.clone(),
        ConnectPhase::Crashed(summary) => format!("{}: {summary}", strings.status_crashed),
    }
}

/// Whether a phase is a terminal failure the code panel names
/// in the danger voice above the form.
#[must_use]
pub const fn phase_is_failure(phase: &ConnectPhase) -> bool {
    matches!(
        phase,
        ConnectPhase::Failed(_)
            | ConnectPhase::Banned(_)
            | ConnectPhase::Lost(_)
            | ConnectPhase::Crashed(_)
    )
}

/// One stored account in the switcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSlotView {
    /// Slot id, reported back on switch.
    pub id: String,
    /// Display label; empty falls back to the stored-account
    /// string, the egui rule.
    pub label: String,
    /// Subtitle under the header label (number, status line,
    /// demo line), pre-formatted by the caller.
    pub subtitle: String,
    /// Avatar initial, kept for the caller's snapshot: the
    /// own-account avatar paints the native silhouette
    /// through the shared facade, so no initial paints
    /// until a profile photo source stands.
    pub initial: String,
    /// Unread count for the switch row badge; zero hides it.
    pub unread: u32,
}

/// The account switcher's snapshot.
#[derive(Debug, Clone)]
pub struct AccountSwitcherView<'a> {
    /// The account in the header.
    pub current: &'a AccountSlotView,
    /// The other stored accounts, one switch row each.
    pub others: &'a [AccountSlotView],
    /// A linked session stands, so log out is offered.
    pub can_log_out: bool,
    /// The demo session stands; exit demo stands beside
    /// log out when both apply, the egui menu rule.
    pub demo_active: bool,
    /// App lock is enabled; the lock-now row stands.
    pub app_lock_enabled: bool,
    /// Window width in points, for the popup width cap.
    pub window_width: f32,
    /// Window height in points, for the height cap.
    pub window_height: f32,
}

/// Where the connection stands, for the banner and the
/// loading screen. The caller derives it from the session;
/// `Online` is silence.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    /// Linked and caught up: no banner.
    Online,
    /// A sync episode is running; progress when the backend
    /// reports it. Ordinary sync is silent in the list, so
    /// this only paints where the caller asks for it (the
    /// loading screen, an empty list).
    Syncing {
        /// Completion fraction, when known.
        progress: Option<f32>,
    },
    /// Sync interrupted; it continues when the connection
    /// returns.
    SyncPaused,
    /// No connection at all.
    Offline,
    /// The backend is reconnecting on its own.
    Reconnecting,
    /// Connection lost with a reason; reconnecting.
    Lost(String),
    /// The worker crashed; terminal until restarted.
    Crashed(String),
    /// Temporarily banned; terminal in the danger voice.
    Banned,
}

impl ConnectionState {
    /// Whether the banner speaks for this state. Online is
    /// silent, and an ordinary sync is silent too: the native
    /// list carries no syncing row.
    #[must_use]
    pub const fn banner_speaks(&self) -> bool {
        !matches!(self, Self::Online | Self::Syncing { .. })
    }

    /// Whether the banner wears the danger voice (terminal
    /// states) rather than the warning voice.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Crashed(_) | Self::Banned)
    }
}

/// What the banner's Retry actually dispatches, decided
/// from the state alone so the rule is testable without
/// a UI: a dropped or paused link reconnects (which
/// resumes sync), a crashed worker restarts through the
/// respawn factory, and a state whose banner paints no
/// Retry dispatches nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerRetry {
    /// Reconnect the standing session.
    Reconnect,
    /// Restart the crashed worker in its slot.
    RestartWorker,
    /// No Retry stands for this state.
    None,
}

/// The [`BannerRetry`] for `state`, matching the states
/// [`connection_banner`] paints a Retry for.
#[must_use]
pub const fn banner_retry(state: &ConnectionState) -> BannerRetry {
    match state {
        ConnectionState::Offline | ConnectionState::Lost(_) | ConnectionState::SyncPaused => {
            BannerRetry::Reconnect
        }
        ConnectionState::Crashed(_) => BannerRetry::RestartWorker,
        ConnectionState::Online
        | ConnectionState::Syncing { .. }
        | ConnectionState::Reconnecting
        | ConnectionState::Banned => BannerRetry::None,
    }
}

/// The update surfaces' snapshot.
#[derive(Debug, Clone)]
pub struct UpdateView<'a> {
    /// The platform update state machine.
    pub state: &'a UpdateState,
    /// The running version, for the dialog's version rows.
    pub current_version: &'a str,
    /// The offered release's own notes, when it published any.
    pub notes: Option<&'a str>,
    /// The staged target is an installer rather than a binary
    /// swap, which changes the ready wording and primary.
    pub staged_installer: bool,
    /// This copy came from a system package and cannot replace
    /// itself; the dialog points at the release page.
    pub system_package: bool,
    /// The dialog stands open. Checking and downloading close
    /// it regardless, the egui rule.
    pub dialog_open: bool,
}

/// What the update dialog offers, decided from the phase
/// alone so the rule is testable without a UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePresentation {
    /// No dialog: idle, or background work the toast owns.
    Hidden,
    /// A standing offer with version rows and notes.
    Offer,
    /// A staged update waiting for its restart or install.
    Ready,
    /// A failure with its message and a retry.
    Failed,
    /// The running build is current.
    UpToDate,
}

/// Decide the dialog presentation. Only a standing offer, a
/// staged restart, a failure and an up-to-date answer ever
/// open the dialog; a check or download in flight never does.
#[must_use]
pub fn update_presentation(view: &UpdateView<'_>) -> UpdatePresentation {
    if !view.dialog_open {
        return UpdatePresentation::Hidden;
    }
    match view.state.phase {
        UpdatePhase::Available => UpdatePresentation::Offer,
        UpdatePhase::Ready => UpdatePresentation::Ready,
        UpdatePhase::Failed(_) => UpdatePresentation::Failed,
        UpdatePhase::UpToDate => UpdatePresentation::UpToDate,
        UpdatePhase::Idle | UpdatePhase::Checking | UpdatePhase::Downloading => {
            UpdatePresentation::Hidden
        }
    }
}

/// The crash recovery dialog's snapshot. Opened by the caller
/// (from the bug center's crash entry, or a crashed session's
/// restart path); there is no automatic crash banner.
#[derive(Debug, Clone, Copy)]
pub struct CrashView<'a> {
    /// The scrubbed crash summary.
    pub message: &'a str,
    /// Scrubbed detail lines, when the report carries them.
    pub details: Option<&'a str>,
    /// A restart is on offer (a crashed worker the supervisor
    /// could not revive in place).
    pub can_restart: bool,
}

/// The bug center's snapshot.
#[derive(Debug, Clone)]
pub struct BugCenterView<'a> {
    /// The platform bug log.
    pub log: &'a crate::platform::BugLog,
    /// The standing state filter.
    pub filter: IssueFilter,
    /// Search query as typed; filtering is the caller's, the
    /// visible indices below already reflect it.
    pub query: &'a str,
    /// Indices into the log to paint, the egui visible
    /// set: groups flattened in first-appearance order,
    /// newest first inside a group, already filtered by
    /// state and query.
    pub visible: &'a [usize],
    /// The expanded entry, when its details stand open.
    pub expanded: Option<usize>,
    /// Now, unix seconds on the caller's wall grid, for
    /// the entries' relative day lines.
    pub now_unix: i64,
    /// Locale for those day lines.
    pub locale: Locale,
    /// Panel width in points.
    pub width: f32,
    /// Panel height in points; the entry list scrolls inside.
    pub height: f32,
}

/// Which bug center whole-set actions stand enabled, decided
/// from the counts alone so the rule is testable without a
/// UI. The egui popup disables report-all, copy-bundle and
/// export-bundle while no issue is visible (their hover
/// names the reason) and only offers clear-all while entries
/// stand; an enabled action over an empty set would copy or
/// export an empty bundle and toast success for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BugBundleActions {
    /// Report every visible issue.
    pub report_all: bool,
    /// Copy the visible bundle.
    pub copy_bundle: bool,
    /// Export the visible bundle.
    pub export_bundle: bool,
    /// Clear the whole log.
    pub clear_all: bool,
}

/// The [`BugBundleActions`] for a log of `total_entries`
/// entries with `visible` of them standing under the filter
/// and query.
#[must_use]
pub const fn bug_bundle_actions(total_entries: usize, visible: usize) -> BugBundleActions {
    let bundle = visible > 0;
    BugBundleActions {
        report_all: bundle,
        copy_bundle: bundle,
        export_bundle: bundle,
        clear_all: total_entries > 0,
    }
}

// ----------------------------------------------------------------
// Shared paint helpers
// ----------------------------------------------------------------

/// A clickable row or button reporting one action. The id is
/// stable per surface so GPUI keeps hover state across frames,
/// and the accessibility node (role, name, state from the
/// `a11y` constructors) stamps onto the same element, so no
/// control here is mouse-only in the accessibility tree.
fn pressable<T: 'static>(
    id: &'static str,
    node: a11y::A11y,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    node.apply(div().id(id).cursor_pointer().on_click(cx.listener(
        move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        },
    )))
}

/// The native page's primary button: a green pill, white
/// medium 15 pt label, sized to its text with the measured
/// 28 pt side padding, 40 pt tall.
fn primary_pill<T: 'static>(
    pal: ConnectPalette,
    id: &'static str,
    label: &str,
    enabled: bool,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let fill = if enabled { pal.button_green } else { pal.button_green.mix(pal.card, 0.55) };
    let button = pressable(id, a11y::button(label).with_disabled(!enabled), action, cx, on_action)
        .h(px(40.0))
        .px(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill.gpui())
        .text_color(Color::opaque(0xffffff).gpui())
        .text_size(px(15.0))
        .font_weight(FontWeight::MEDIUM)
        .child(label.to_owned());
    if enabled {
        button.hover(move |style| style.bg(fill.mix(pal.ink, 0.08).gpui()))
    } else {
        button
    }
}

/// The quiet secondary pill beside a primary: hairline ring,
/// ink label, same 40 pt height.
fn secondary_pill<T: 'static>(
    pal: ConnectPalette,
    id: &'static str,
    label: &str,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    pressable(id, a11y::button(label), action, cx, on_action)
        .h(px(40.0))
        .px(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(pal.hairline.gpui())
        .text_color(pal.ink.gpui())
        .text_size(px(15.0))
        .font_weight(FontWeight::MEDIUM)
        .hover(move |style| style.bg(pal.hairline.mix(pal.card, 0.6).gpui()))
        .child(label.to_owned())
}

/// One underlined link in the native page's voice: ink text at
/// 15 pt, a 2 pt green underline spanning the words, and an
/// optional trailing icon (the diagonal arrow on help links,
/// the chevron on mode switches).
fn underlined_link<T: 'static>(
    pal: ConnectPalette,
    id: &'static str,
    label: String,
    icon: Option<Icon>,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let mut row = pressable(id, a11y::link(label.clone()), action, cx, on_action)
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_color(pal.ink.gpui())
                        .text_size(px(15.0))
                        .line_height(px(20.0))
                        .child(label),
                )
                .child(div().h(px(2.0)).w_full().bg(pal.link_green.gpui())),
        );
    if let Some(icon) = icon {
        row = row.child(icons::element_resting(icon, icons::SIZE_ROW, pal.ink));
    }
    row
}

/// A progress track with an accent fill. `fraction` clamps to
/// the track; a non-finite fraction rests empty rather than
/// painting past the ends.
fn progress_bar(theme: Theme, width: f32, height: f32, fraction: f32) -> Div {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    div()
        .w(px(width))
        .h(px(height))
        .rounded(px(theme.radius.hairline))
        .bg(theme.colors.bg_search.gpui())
        .child(
            div()
                .w(px(width * fraction))
                .h(px(height))
                .rounded(px(theme.radius.hairline))
                .bg(theme.colors.accent.gpui()),
        )
}

/// The indeterminate loading bar: a fixed accent segment
/// riding the track at the caller-supplied phase, so the
/// animation clock stays with the shell.
fn loading_bar(theme: Theme, width: f32, phase: f32) -> Div {
    let phase = if phase.is_finite() { phase.rem_euclid(1.0) } else { 0.0 };
    let segment = width * 0.4;
    div()
        .w(px(width))
        .h(px(4.0))
        .relative()
        .overflow_hidden()
        .rounded(px(theme.radius.hairline))
        .bg(theme.colors.bg_search.gpui())
        .child(
            div()
                .absolute()
                .left(px((width - segment) * phase))
                .w(px(segment))
                .h(px(4.0))
                .rounded(px(theme.radius.hairline))
                .bg(theme.colors.accent.gpui()),
        )
}

/// An own-account avatar through the shared facade: the
/// silhouette in the neutral gray pair, the egui account
/// menu's `paint_own_avatar` construction, until a profile
/// photo source stands behind the switcher.
fn avatar_disc(theme: Theme, diameter: f32, label: &str) -> gpui::AnyElement {
    crate::avatar::element(theme, label, crate::avatar::AvatarKind::Own, None, diameter)
}

/// The eight code tiles in two rows of four: 52 pt tiles at
/// the small radius on the panel-alt rung, 2 pt between tiles,
/// 8 pt between rows, 23 pt characters. Empty tiles stay
/// empty; a dotted tile would read as a masked code that has
/// already arrived.
fn code_tiles(theme: Theme, tiles: [Option<char>; 8]) -> Div {
    let colors = theme.colors;
    let mut column = div().flex().flex_col().gap(px(theme.spacing.s2));
    for row in 0..2 {
        let mut line = div().flex().gap(px(theme.spacing.half));
        for col in 0..4 {
            let ch = tiles[row * 4 + col];
            line = line.child(
                div()
                    .size(px(TILE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme.radius.small))
                    .bg(colors.bg_panel_alt.gpui())
                    .border_1()
                    .border_color(Color::with_alpha(colors.border.hex, 100).gpui())
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(23.0))
                    .child(ch.map(|c| c.to_string()).unwrap_or_default()),
            );
        }
        column = column.child(line);
    }
    column
}

/// The QR matrix in its slot: white ground in both schemes
/// (the code must scan), module ink from the palette, runs
/// merged per row, and the centre disc where the brand mark
/// rides. The caller guarantees the gate; this paints what it
/// is handed and nothing code-shaped otherwise.
fn qr_slot(pal: ConnectPalette, matrix: &QrMatrix, side: f32) -> Div {
    let cell = side / matrix.width.max(1) as f32;
    let mut rows = div().flex().flex_col().size(px(side));
    for row in 0..matrix.width {
        let mut line = div().flex().h(px(cell)).w(px(side));
        let mut cursor = 0usize;
        for (start, length) in matrix.row_runs(row) {
            if start > cursor {
                line = line.child(div().w(px(cell * (start - cursor) as f32)).h(px(cell)));
            }
            line = line.child(div().w(px(cell * length as f32)).h(px(cell)).bg(pal.qr_ink.gpui()));
            cursor = start + length;
        }
        if cursor < matrix.width {
            line = line.child(div().w(px(cell * (matrix.width - cursor) as f32)).h(px(cell)));
        }
        rows = rows.child(line);
    }
    div()
        .size(px(side))
        .relative()
        .overflow_hidden()
        .bg(Color::opaque(0xffffff).gpui())
        .child(rows)
        .child(
            div()
                .absolute()
                .left(px(side / 2.0 - 22.0))
                .top(px(side / 2.0 - 22.0))
                .size(px(44.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(Color::opaque(0xffffff).gpui())
                .child(icons::element_resting(Icon::ChatLines, icons::SIZE_MENU, pal.button_green)),
        )
}

// ----------------------------------------------------------------
// Connect screen
// ----------------------------------------------------------------

/// The full-window connect screen: brand bar over the wash,
/// one card holding the link flow, footer lines under it, and
/// the demo entry pill last. Fills its parent; the caller
/// renders it as the gate surface while no session is linked.
pub fn connect_screen<T: 'static>(
    theme: Theme,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let pal = ConnectPalette::for_theme(theme);
    let card_w = card_width(view.window_width);
    let pad_x = if card_w < 560.0 { CARD_PAD_X_NARROW } else { CARD_PAD_X };
    let card = div()
        .w(px(card_w))
        .px(px(pad_x))
        .py(px(CARD_PAD_Y))
        .flex()
        .flex_col()
        .rounded(px(theme.radius.sheet))
        .bg(pal.card.gpui())
        .shadow_lg()
        .child(connect_card(theme, pal, view, strings, card_w, pad_x, cx, on_action));
    let column = div()
        .w(px(card_w))
        .flex()
        .flex_col()
        .items_center()
        .child(card)
        .child(div().h(px(theme.spacing.s6)))
        .child(connect_footer(pal, strings, cx, on_action))
        .child(div().h(px(theme.spacing.s2)))
        .child(demo_entry(pal, strings, cx, on_action));
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(pal.wash.gpui())
        .child(brand_bar(theme, pal, view, strings, cx, on_action))
        .child(
            div()
                .id("connect-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .px(px(theme.spacing.s6))
                .py(px(theme.spacing.s6))
                .child(column),
        )
}

/// The page's top bar: brand mark and wordmark at the left,
/// Back at the right only while a linked session views its
/// connection state or an add-account pairing can cancel.
fn brand_bar<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let bar = div()
        .h(px(BRAND_BAR_H))
        .flex_none()
        .px(px(28.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(
                    div()
                        .size(px(30.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(pal.button_green.gpui())
                        .child(icons::element_resting(
                            Icon::ChatLines,
                            icons::SIZE_ROW,
                            Color::opaque(0xffffff),
                        )),
                )
                .child(
                    div()
                        .text_color(pal.ink.gpui())
                        .text_size(px(19.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(strings.wordmark),
                ),
        );
    let mut actions = div().flex().items_center().gap(px(8.0));
    if view.has_other_accounts {
        actions = actions.child(secondary_pill(
            pal,
            "connect-accounts",
            strings.manage_profiles,
            ConnectAction::ManageProfiles,
            cx,
            on_action,
        ));
    }
    if view.can_go_back {
        actions = actions.child(secondary_pill(
            pal,
            "connect-back",
            strings.back,
            ConnectAction::Back,
            cx,
            on_action,
        ));
    }
    bar.child(actions)
}

/// The card's content, by presentation. The passkey gate owns
/// the whole card in either pair mode; the QR flow splits or
/// stacks by card width; phone mode centres its form column.
#[allow(clippy::too_many_arguments)]
fn connect_card<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    card_w: f32,
    pad_x: f32,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    match connect_presentation(view) {
        ConnectPresentation::Passkey => div()
            .flex()
            .flex_col()
            .items_center()
            .child(passkey_panel(theme, pal, view, strings, cx, on_action)),
        ConnectPresentation::CodeForm | ConnectPresentation::CodeTiles => div()
            .flex()
            .flex_col()
            .items_center()
            .child(code_panel(theme, pal, view, strings, cx, on_action)),
        ConnectPresentation::Qr => qr_card(theme, pal, view, strings, card_w, pad_x, cx, on_action),
    }
}

/// The QR layout: heading and steps left, code right, help
/// under the steps, mode switch at the bottom right. A narrow
/// card stacks the same parts in one column.
#[allow(clippy::too_many_arguments)]
fn qr_card<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    card_w: f32,
    pad_x: f32,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let complete = view.state.phase.is_linked();
    let title = div()
        .text_color(pal.ink.gpui())
        .text_size(px(30.0))
        .line_height(px(36.0))
        .child(strings.title);
    let help = underlined_link(
        pal,
        "connect-help",
        strings.need_help.to_owned(),
        Some(Icon::OpenInNew),
        ConnectAction::NeedHelp,
        cx,
        on_action,
    );
    let main = if two_column(card_w) {
        let left_w = (card_w - 2.0 * pad_x - QR_SLOT - 48.0).max(0.0);
        div()
            .flex()
            .gap(px(48.0))
            .child(
                div()
                    .w(px(left_w))
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(title)
                    .child(div().h(px(26.0)))
                    .child(steps(pal, strings, complete))
                    .child(div().h(px(theme.spacing.s4)))
                    .child(help),
            )
            .child(
                div()
                    .w(px(QR_SLOT))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(qr_main(theme, pal, view, strings, cx, on_action)),
            )
    } else {
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(title)
            .child(div().h(px(22.0)))
            .child(steps(pal, strings, complete))
            .child(div().h(px(theme.spacing.s4)))
            .child(qr_main(theme, pal, view, strings, cx, on_action))
            .child(div().h(px(14.0)))
            .child(help)
    };
    div().flex().flex_col().child(main).child(div().h(px(theme.spacing.s6))).child(
        div().flex().justify_end().child(underlined_link(
            pal,
            "connect-to-phone",
            strings.link_with_number.to_owned(),
            Some(Icon::ChevronRight),
            ConnectAction::SetPairMode(PairMode::Code),
            cx,
            on_action,
        )),
    )
}

/// The native step list: a disc with a hairline ring and its
/// number per step, a hairline connector down the discs' axis.
/// Checks only once linked, which proves the whole sequence;
/// while pairing every step stays numbered, because this
/// screen cannot observe the phone actions one by one.
fn steps(pal: ConnectPalette, strings: &ConnectStrings, complete: bool) -> Div {
    let items = [strings.step_open_phone, strings.step_linked_devices, strings.step_point_phone];
    let mut column = div().flex().flex_col().w_full();
    for (index, text) in items.iter().enumerate() {
        let disc = if complete {
            div()
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(pal.button_green.gpui())
                .child(icons::element_resting(
                    Icon::Check,
                    icons::SIZE_BADGE,
                    Color::opaque(0xffffff),
                ))
        } else {
            div()
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(pal.card.gpui())
                .border_1()
                .border_color(pal.hairline.gpui())
                .text_color(pal.ink.gpui())
                .text_size(px(14.5))
                .child((index + 1).to_string())
        };
        let rail = div()
            .w(px(28.0))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(disc)
            .when(index + 1 < items.len(), |rail| {
                rail.child(div().w(px(1.0)).flex_1().bg(pal.hairline.gpui()))
            });
        column = column.child(
            div().min_h(px(54.0)).flex().gap(px(16.0)).child(rail).child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .text_color(pal.ink.gpui())
                    .text_size(px(16.5))
                    .line_height(px(22.0))
                    .child(*text),
            ),
        );
    }
    column
}

/// The QR slot's content: the live matrix only while the gate
/// allows it, plain words in the slot otherwise, never a
/// code-shaped graphic that is not scannable.
fn qr_main<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    if view.state.can_show_qr() {
        if let Some(matrix) = view.qr.filter(|matrix| matrix.is_valid()) {
            return qr_slot(pal, matrix, QR_SLOT);
        }
        // No pre-encoded matrix handed over: encode the
        // standing payload the gate just approved. The
        // payload is the server-issued string the live
        // adapter cached from the wire QrCode event, never
        // a demo or stale code (can_show_qr is the gate).
        if let Some(matrix) = view.state.qr_payload.as_deref().and_then(qr_matrix_for_payload) {
            return qr_slot(pal, &matrix, QR_SLOT);
        }
    }
    let slot = div()
        .size(px(QR_SLOT))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s4));
    if let Some(message) = view.start_error {
        return slot.child(start_retry_prompt(pal, message, strings, cx, on_action));
    }
    if view.demo {
        return slot
            .child(
                div()
                    .text_color(pal.ink.gpui())
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(strings.demo_title),
            )
            .child(
                div()
                    .text_color(pal.ink_secondary.gpui())
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .child(strings.demo_body),
            );
    }
    match &view.state.phase {
        ConnectPhase::Starting | ConnectPhase::WaitingQr => slot
            .child(
                div()
                    .size(px(QR_SLOT - 56.0))
                    .rounded(px(theme.radius.micro))
                    .bg(pal.hairline.mix(pal.card, 0.55).gpui()),
            )
            .child(
                div()
                    .text_color(pal.ink_secondary.gpui())
                    .text_size(px(12.0))
                    .child(strings.waiting_qr),
            ),
        phase => slot.child(
            div()
                .text_color(
                    if phase_is_failure(phase) { theme.colors.danger } else { pal.ink_secondary }
                        .gpui(),
                )
                .text_size(px(12.0))
                .line_height(px(16.0))
                .child(phase_label(phase, strings)),
        ),
    }
}

/// The failed-start prompt, inline on the login card: the
/// plain reason and the two ways out. Start fresh is
/// destructive, so its action only parks the owner's
/// confirmation. No error-report rig here: the native failure
/// is a retry prompt, not a bug form.
fn start_retry_prompt<T: 'static>(
    pal: ConnectPalette,
    message: &str,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_color(pal.ink_secondary.gpui())
                .text_size(px(12.0))
                .line_height(px(16.0))
                .child(message.to_owned()),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(primary_pill(
                    pal,
                    "connect-retry-start",
                    strings.try_again,
                    true,
                    ConnectAction::RetryStart,
                    cx,
                    on_action,
                ))
                .child(secondary_pill(
                    pal,
                    "connect-start-fresh",
                    strings.start_fresh,
                    ConnectAction::StartFresh,
                    cx,
                    on_action,
                )),
        )
}

/// The footer block under the card, centred: sign-up line,
/// encryption line with its lock, terms line, and the
/// unofficial-client disclaimer last in the faintest voice.
fn connect_footer<T: 'static>(
    pal: ConnectPalette,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div().text_color(pal.ink.gpui()).text_size(px(15.0)).child(strings.no_account),
                )
                .child(underlined_link(
                    pal,
                    "connect-get-started",
                    strings.get_started.to_owned(),
                    Some(Icon::OpenInNew),
                    ConnectAction::GetStarted,
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(icons::element_resting(Icon::Lock, icons::SIZE_ROW, pal.ink_secondary))
                .child(
                    div()
                        .text_color(pal.ink_secondary.gpui())
                        .text_size(px(14.0))
                        .child(strings.footer_encrypted),
                ),
        )
        .child(
            pressable(
                "connect-terms",
                a11y::link(strings.terms_privacy),
                ConnectAction::TermsPrivacy,
                cx,
                on_action,
            )
            .text_color(pal.ink_faint.gpui())
            .text_size(px(12.5))
            .child(strings.terms_privacy),
        )
        .child(div().text_color(pal.ink_faint.gpui()).text_size(px(11.5)).child(strings.disclaimer))
}

/// The demo entry under the footer: a quiet pill in the
/// footer's voice, discoverable without competing with the
/// pairing flow.
fn demo_entry<T: 'static>(
    pal: ConnectPalette,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    pressable("connect-demo", a11y::button(strings.try_demo), ConnectAction::TryDemo, cx, on_action)
        .h(px(34.0))
        .px(px(22.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded_full()
        .border_1()
        .border_color(pal.hairline.gpui())
        .text_color(pal.ink_secondary.gpui())
        .text_size(px(13.0))
        .hover(move |style| style.bg(pal.button_green.mix(pal.card, 0.88).gpui()))
        .child(div().size(px(6.0)).rounded_full().bg(pal.button_green.gpui()))
        .child(strings.try_demo)
}

// ----------------------------------------------------------------
// Phone pairing code
// ----------------------------------------------------------------

/// The pairing entry inside the card: first the phone form,
/// then the eight code boxes, centred in the column. The
/// failure label stands above either, the one status voice
/// code mode carries.
fn code_panel<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let mut column = div().w(px(FORM_W)).flex().flex_col().items_center();
    if view.start_error.is_none() && phase_is_failure(&view.state.phase) {
        column = column
            .child(
                div()
                    .text_color(theme.colors.danger.gpui())
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .child(phase_label(&view.state.phase, strings)),
            )
            .child(div().h(px(theme.spacing.s2)));
    }
    if let Some(message) = view.start_error {
        column = column.child(start_retry_prompt(pal, message, strings, cx, on_action));
    } else if view.phone.code_shown {
        column = column.child(code_tiles_panel(theme, pal, view, strings));
    } else {
        column = column.child(phone_form(theme, pal, view, strings, cx, on_action));
    }
    column.child(div().h(px(18.0))).child(underlined_link(
        pal,
        "connect-to-qr",
        strings.link_with_qr.to_owned(),
        Some(Icon::ChevronRight),
        ConnectAction::SetPairMode(PairMode::Qr),
        cx,
        on_action,
    ))
}

/// The tiles stage: instruction heading, the eight tiles, and
/// the wait line while a requested code has not arrived, so
/// empty tiles are never left unexplained.
fn code_tiles_panel(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
) -> Div {
    let tiles = pair_code_tiles(view.state.pair_code.as_deref());
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .text_color(pal.ink.gpui())
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(strings.enter_code_on_phone),
        )
        .child(code_tiles(theme, tiles));
    if view.state.pair_code.is_none() && !view.demo {
        column = column.child(loading_bar(theme, 240.0, 0.0)).child(
            div().text_color(pal.ink_faint.gpui()).text_size(px(14.0)).child(strings.waiting_code),
        );
    }
    column
}

/// The phone form: heading, instruction, country pill, number
/// pill with its fixed dial prefix, and the green Next pill.
/// The editors live with the caller; fields paint the value
/// and report focus.
fn phone_form<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let form = view.phone;
    let mut column = div()
        .w(px(FORM_W))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .text_color(pal.ink.gpui())
                .text_size(px(27.0))
                .line_height(px(32.0))
                .child(strings.enter_phone_number),
        )
        .child(div().h(px(theme.spacing.s2)))
        .child(
            div()
                .text_color(pal.ink_secondary.gpui())
                .text_size(px(14.5))
                .child(strings.phone_subtitle),
        )
        .child(div().h(px(18.0)))
        .child(country_selector(pal, form, cx, on_action));
    if form.picker_open {
        column = column
            .child(div().h(px(theme.spacing.s2)))
            .child(country_picker(theme, pal, form, strings, cx, on_action));
    }
    column
        .child(div().h(px(10.0)))
        .child(phone_field(pal, form, strings, cx, on_action))
        .child(div().h(px(theme.spacing.s4)))
        .child(primary_pill(
            pal,
            "connect-next",
            strings.get_pairing_code,
            true,
            ConnectAction::RequestPairCode,
            cx,
            on_action,
        ))
}

/// The country selector pill: flag and name over a chevron, in
/// the native 52 pt pill at the form's width.
fn country_selector<T: 'static>(
    pal: ConnectPalette,
    form: &PhoneForm,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    pressable(
        "connect-country",
        a11y::disclosure_button(form.country_name.clone(), form.picker_open),
        ConnectAction::ToggleCountryPicker,
        cx,
        on_action,
    )
    .w(px(FORM_W))
    .h(px(FIELD_H))
    .px(px(20.0))
    .flex()
    .items_center()
    .gap(px(12.0))
    .rounded(px(FIELD_RADIUS))
    .bg(pal.card.gpui())
    .border_1()
    .border_color(pal.hairline.gpui())
    .hover(move |style| style.border_color(pal.ink_faint.gpui()))
    .child(div().text_size(px(20.0)).child(form.flag.clone()))
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_color(pal.ink.gpui())
            .text_size(px(15.0))
            .child(form.country_name.clone()),
    )
    .child(icons::element_resting(Icon::ChevronDown, icons::SIZE_MENU, pal.ink_secondary))
}

/// The country picker under the selector: search pill, then
/// the filtered rows scrolling at the form's width, flag and
/// name left, dial code right, check on the selected row.
fn country_picker<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    form: &PhoneForm,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let search = pressable(
        "connect-country-search",
        a11y::search_input(
            strings.search_country,
            form.picker_query.clone(),
            strings.search_country,
        ),
        ConnectAction::FocusCountrySearch,
        cx,
        on_action,
    )
    .h(px(theme.layout.search_pill))
    .px(px(theme.spacing.s4))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s2))
    .rounded_full()
    .bg(theme.colors.bg_search.gpui())
    .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, pal.ink_faint))
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_color(if form.picker_query.is_empty() { pal.ink_faint } else { pal.ink }.gpui())
            .text_size(px(14.0))
            .child(if form.picker_query.is_empty() {
                strings.search_country.to_owned()
            } else {
                form.picker_query.clone()
            }),
    );
    let mut rows =
        div().id("connect-country-list").max_h(px(262.0)).overflow_y_scroll().flex().flex_col();
    for (index, country) in form.countries.iter().enumerate() {
        let selected = country.iso == form.selected_iso;
        rows = rows.child(
            a11y::list_box_option(
                format!("{} +{}", country.name, country.dial),
                selected,
                selected,
                index + 1,
                form.countries.len(),
            )
            .apply(
                div()
                    .id(("connect-country-row", index))
                    .h(px(44.0))
                    .px(px(theme.spacing.s4))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .rounded(px(theme.radius.micro))
                    .cursor_pointer()
                    .hover(move |style| style.bg(pal.hairline.mix(pal.card, 0.6).gpui()))
                    .on_click(cx.listener({
                        let iso = country.iso.clone();
                        move |this, _event, _window, cx| {
                            on_action(this, ConnectAction::PickCountry(iso.clone()), cx);
                        }
                    }))
                    .child(div().text_size(px(19.0)).child(country.flag.clone()))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_color(pal.ink.gpui())
                            .text_size(px(15.0))
                            .child(country.name.clone()),
                    )
                    .child(
                        div()
                            .text_color(pal.ink_secondary.gpui())
                            .text_size(px(14.0))
                            .child(format!("+{}", country.dial)),
                    )
                    .when(selected, |row| {
                        row.child(icons::element_resting(
                            Icon::Check,
                            icons::SIZE_ROW,
                            pal.button_green,
                        ))
                    }),
            ),
        );
    }
    primitives::surface(theme)
        .w(px(FORM_W))
        .p(px(theme.spacing.s3))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(search)
        .child(rows)
}

/// The number field pill: the dial code as a fixed prefix
/// slot, the national number after it, placeholder in the
/// faint voice while empty.
fn phone_field<T: 'static>(
    pal: ConnectPalette,
    form: &PhoneForm,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    pressable(
        "connect-phone",
        a11y::text_input(
            strings.enter_phone_number,
            form.national_number.clone(),
            strings.phone_placeholder,
        ),
        ConnectAction::FocusPhoneNumber,
        cx,
        on_action,
    )
    .w(px(FORM_W))
    .h(px(FIELD_H))
    .px(px(20.0))
    .flex()
    .items_center()
    .gap(px(10.0))
    .rounded(px(FIELD_RADIUS))
    .bg(pal.card.gpui())
    .border_1()
    .border_color(pal.hairline.gpui())
    .child(
        div().text_color(pal.ink.gpui()).text_size(px(15.5)).child(format!("+{}", form.dial_code)),
    )
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_color(
                if form.national_number.is_empty() { pal.ink_faint } else { pal.ink }.gpui(),
            )
            .text_size(px(15.5))
            .child(if form.national_number.is_empty() {
                strings.phone_placeholder.to_owned()
            } else {
                form.national_number.clone()
            }),
    )
}

// ----------------------------------------------------------------
// Passkey gate
// ----------------------------------------------------------------

/// The passkey gate's card content. The assertion stage is a
/// chooser until a ceremony starts, the running ceremony's
/// state while it runs, and a plain waiting line once an
/// assertion has been submitted; a pending PIN prompt takes
/// over the stage. The verification stage shows the code in
/// the house tiles over the Confirm button.
fn passkey_panel<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let mut column =
        div().w(px(FORM_W)).flex().flex_col().items_center().gap(px(theme.spacing.s3)).child(
            div()
                .text_color(pal.ink.gpui())
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(strings.passkey_title),
        );
    match &view.state.passkey {
        Some(PasskeyStage::AwaitingConfirmation { code }) => {
            let display: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            column = column
                .child(passkey_body(pal, strings.passkey_confirm_body))
                .child(code_tiles(theme, pair_code_tiles(Some(&display))))
                .child(primary_pill(
                    pal,
                    "connect-passkey-confirm",
                    strings.passkey_confirm_button,
                    view.state.can_confirm_passkey(),
                    ConnectAction::ConfirmPasskey,
                    cx,
                    on_action,
                ));
        }
        _ => {
            column = column.child(passkey_assertion(theme, pal, view, strings, cx, on_action));
        }
    }
    column
}

/// A centred caption-voice body line on the passkey card.
fn passkey_body(pal: ConnectPalette, text: &str) -> Div {
    div()
        .text_color(pal.ink_secondary.gpui())
        .text_size(px(12.0))
        .line_height(px(16.0))
        .child(text.to_owned())
}

/// The assertion stage: PIN prompt first, then the submitted
/// waiting line, then the chooser, then the running ceremony.
fn passkey_assertion<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    view: &ConnectView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let ceremony = view.ceremony;
    if let Some(prompt) = ceremony.pin_prompt {
        return passkey_pin(theme, pal, prompt, strings, cx, on_action);
    }
    if ceremony.submitted {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .child(passkey_body(pal, strings.passkey_verifying));
    }
    match ceremony.phase {
        None => div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(passkey_body(pal, strings.passkey_waiting_body))
            .child(primary_pill(
                pal,
                "connect-passkey-key",
                strings.passkey_use_key,
                true,
                ConnectAction::StartPasskeyCeremony(PasskeyTransport::SecurityKey),
                cx,
                on_action,
            ))
            .child(secondary_pill(
                pal,
                "connect-passkey-phone",
                strings.passkey_use_phone,
                ConnectAction::StartPasskeyCeremony(PasskeyTransport::Phone),
                cx,
                on_action,
            )),
        Some(phase) => passkey_phase_line(theme, pal, ceremony, phase, strings),
    }
}

/// The ceremony's PIN prompt: title, body, attempts left, the
/// masked field, and Continue beside Cancel. The draft stays
/// with the caller, wiped when answered, never stored.
fn passkey_pin<T: 'static>(
    theme: Theme,
    pal: ConnectPalette,
    prompt: PinPrompt,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .text_color(pal.ink.gpui())
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if prompt.set_new {
                    strings.passkey_pin_set_title
                } else {
                    strings.passkey_pin_title
                }),
        )
        .child(passkey_body(
            pal,
            if prompt.set_new { strings.passkey_pin_set_body } else { strings.passkey_pin_body },
        ));
    if let Some(left) = prompt.attempts_left {
        column = column.child(
            div()
                .text_color(pal.ink_faint.gpui())
                .text_size(px(11.0))
                .child(strings.passkey_pin_attempts.replace("{count}", &left.to_string())),
        );
    }
    column
        .child(
            pressable(
                "connect-passkey-pin",
                a11y::text_input(
                    strings.passkey_pin_placeholder,
                    "\u{2022}".repeat(prompt.draft_len),
                    strings.passkey_pin_placeholder,
                ),
                ConnectAction::FocusPasskeyPin,
                cx,
                on_action,
            )
            .w(px(FORM_W))
            .h(px(FIELD_H))
            .px(px(20.0))
            .flex()
            .items_center()
            .rounded(px(FIELD_RADIUS))
            .bg(pal.card.gpui())
            .border_1()
            .border_color(pal.hairline.gpui())
            .text_color(if prompt.draft_len == 0 { pal.ink_faint } else { pal.ink }.gpui())
            .text_size(px(15.5))
            .child(if prompt.draft_len == 0 {
                strings.passkey_pin_placeholder.to_owned()
            } else {
                "\u{2022}".repeat(prompt.draft_len)
            }),
        )
        .child(
            div()
                .flex()
                .gap(px(theme.spacing.s2))
                .child(primary_pill(
                    pal,
                    "connect-passkey-pin-continue",
                    strings.passkey_pin_continue,
                    true,
                    ConnectAction::AnswerPasskeyPin,
                    cx,
                    on_action,
                ))
                .child(secondary_pill(
                    pal,
                    "connect-passkey-pin-cancel",
                    strings.passkey_pin_cancel,
                    ConnectAction::CancelPasskeyPin,
                    cx,
                    on_action,
                )),
        )
}

/// The running ceremony's progress line, and for the phone
/// transport its hybrid QR over the instruction.
fn passkey_phase_line(
    theme: Theme,
    pal: ConnectPalette,
    ceremony: &PasskeyCeremony,
    phase: CeremonyPhase,
    strings: &ConnectStrings,
) -> Div {
    let mut column = div().flex().flex_col().items_center().gap(px(theme.spacing.s3));
    let line = match phase {
        CeremonyPhase::Starting | CeremonyPhase::SearchingKey => strings.passkey_searching,
        CeremonyPhase::TouchKey => strings.passkey_touch_key,
        CeremonyPhase::PhoneQr => strings.passkey_phone_scan,
        CeremonyPhase::PhoneConnecting => strings.passkey_phone_connecting,
        CeremonyPhase::PhoneConnected => strings.passkey_phone_connected,
        CeremonyPhase::PhoneAuthenticating => strings.passkey_phone_authenticating,
        CeremonyPhase::UvRetry { .. } => strings.passkey_uv_retry,
    };
    if phase == CeremonyPhase::PhoneQr {
        if let Some(matrix) = ceremony.hybrid_qr.as_ref().filter(|m| m.is_valid()) {
            column = column.child(qr_slot(pal, matrix, QR_SLOT));
        }
    }
    column = column.child(passkey_body(pal, line));
    if let CeremonyPhase::UvRetry { attempts_left: Some(left) } = phase {
        column = column.child(
            div()
                .text_color(pal.ink_faint.gpui())
                .text_size(px(11.0))
                .child(strings.passkey_pin_attempts.replace("{count}", &left.to_string())),
        );
    }
    column
}

// ----------------------------------------------------------------
// Account switcher
// ----------------------------------------------------------------

/// The account switcher popup: current account in the header,
/// one switch row per other stored account, then the action
/// rows. The caller anchors it at the rail avatar and clamps
/// with `primitives::clamp_origin`; the rows scroll inside the
/// height cap instead of running off the window.
pub fn account_switcher<T: 'static>(
    theme: Theme,
    view: &AccountSwitcherView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let width = ACCOUNT_MENU_W.min((view.window_width - 24.0).max(0.0));
    let height = account_menu_height(
        view.can_log_out,
        view.others.len(),
        view.demo_active,
        view.app_lock_enabled,
        view.window_height,
    );
    let current = view.current;
    let header = div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s2))
        .py(px(theme.spacing.s2))
        .child(avatar_disc(theme, 34.0, &current.label))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(15.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(if current.label.is_empty() {
                            strings.stored_account.to_owned()
                        } else {
                            current.label.clone()
                        }),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(12.0))
                        .child(current.subtitle.clone()),
                ),
        )
        .child(
            div()
                .size(px(20.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.accent.gpui())
                .child(icons::element_resting(Icon::Check, icons::SIZE_BADGE, colors.on_accent)),
        );
    let mut rows = div().id("account-switcher-rows").flex_1().overflow_y_scroll().flex().flex_col();
    for (index, slot) in view.others.iter().enumerate() {
        rows = rows.child(account_switch_row(theme, slot, index, strings, cx, on_action));
    }
    rows = rows
        .child(account_row(
            theme,
            "account-my-profile",
            Icon::AccountCircle,
            strings.my_profile,
            false,
            ConnectAction::MyProfile,
            cx,
            on_action,
        ))
        .child(account_row(
            theme,
            "account-manage",
            Icon::Settings,
            strings.manage_profiles,
            false,
            ConnectAction::ManageProfiles,
            cx,
            on_action,
        ))
        .child(account_row(
            theme,
            "account-add",
            Icon::Plus,
            strings.add_account,
            false,
            ConnectAction::AddAccount,
            cx,
            on_action,
        ));
    if view.app_lock_enabled {
        rows = rows.child(account_row(
            theme,
            "account-lock-now",
            Icon::Lock,
            strings.lock_now,
            false,
            ConnectAction::LockNow,
            cx,
            on_action,
        ));
    }
    if view.demo_active {
        rows = rows.child(account_row(
            theme,
            "account-exit-demo",
            Icon::LogOut,
            strings.exit_demo,
            false,
            ConnectAction::ExitDemo,
            cx,
            on_action,
        ));
    }
    if view.can_log_out {
        rows = rows.child(account_row(
            theme,
            "account-log-out",
            Icon::LogOut,
            strings.log_out,
            true,
            ConnectAction::LogOut,
            cx,
            on_action,
        ));
    }
    rows = rows.child(account_row(
        theme,
        "account-quit",
        Icon::X,
        strings.quit,
        false,
        ConnectAction::Quit,
        cx,
        on_action,
    ));
    primitives::surface(theme)
        .w(px(width))
        .h(px(height))
        .p(px(theme.spacing.s3_5))
        .flex()
        .flex_col()
        .child(header)
        .child(div().h(px(1.0)).my(px(theme.spacing.s2)).bg(colors.hairline.gpui()))
        .child(rows)
}

/// One stored-account switch row: 44 pt, avatar in the 26 pt
/// slot, label at 52, unread badge at the trailing edge.
fn account_switch_row<T: 'static>(
    theme: Theme,
    slot: &AccountSlotView,
    _index: usize,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label =
        if slot.label.is_empty() { strings.stored_account.to_owned() } else { slot.label.clone() };
    let mut row = a11y::menu_item(label.clone(), false).apply(
        div()
            .id(format!("account-switch-{}", slot.id))
            .h(px(ACCOUNT_ROW_H))
            .flex()
            .items_center()
            .rounded(px(theme.radius.small))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.bg_panel_alt.gpui()))
            .on_click(cx.listener({
                let id = slot.id.clone();
                move |this, _event, _window, cx| {
                    on_action(this, ConnectAction::SwitchAccount(id.clone()), cx);
                }
            }))
            .child(div().w(px(52.0)).flex_none().flex().justify_center().child(avatar_disc(
                theme,
                28.0,
                &slot.label,
            )))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .truncate()
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(15.0))
                    .child(label),
            ),
    );
    if slot.unread > 0 {
        row = row.child(
            div()
                .mr(px(theme.spacing.s3))
                .min_w(px(20.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.badge_bg.gpui())
                .text_color(colors.badge_text.gpui())
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(crate::platform::format_count(u64::from(slot.unread))),
        );
    }
    row
}

/// One account-menu action row: 44 pt, icon in the 26 pt
/// slot, label at 52, danger voice for log out.
#[allow(clippy::too_many_arguments)]
fn account_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Icon,
    label: &str,
    danger: bool,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let ink = if danger { colors.danger } else { colors.text_primary };
    pressable(id, a11y::menu_item(label, false), action, cx, on_action)
        .h(px(ACCOUNT_ROW_H))
        .flex()
        .items_center()
        .rounded(px(theme.radius.small))
        .hover(move |style| style.bg(colors.bg_panel_alt.gpui()))
        .child(div().w(px(52.0)).flex_none().flex().justify_center().child(icons::element_resting(
            icon,
            icons::SIZE_MENU,
            ink,
        )))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_color(ink.gpui())
                .text_size(px(15.0))
                .child(label.to_owned()),
        )
}

// ----------------------------------------------------------------
// Loading, sync and the connection banner
// ----------------------------------------------------------------

/// The loading screen while a restored session syncs: brand
/// disc, title, and the progress track (determinate when the
/// backend reports a fraction, the riding segment otherwise).
/// `phase` is the caller's animation clock, 0.0 to 1.0.
pub fn loading_screen(
    theme: Theme,
    state: &ConnectionState,
    phase: f32,
    strings: &ConnectStrings,
) -> Div {
    let colors = theme.colors;
    let bar = match state {
        ConnectionState::Syncing { progress: Some(fraction) } => {
            progress_bar(theme, 320.0, 4.0, *fraction)
        }
        _ => loading_bar(theme, 320.0, phase),
    };
    let caption = match state {
        ConnectionState::Syncing { .. } => Some(strings.syncing),
        ConnectionState::SyncPaused => Some(strings.sync_paused_sub),
        ConnectionState::Offline => Some(strings.offline_sub),
        _ => None,
    };
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s4))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.accent.gpui())
                .child(icons::element_resting(
                    Icon::ChatLines,
                    icons::SIZE_LARGE,
                    colors.on_accent,
                )),
        )
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::MEDIUM)
                .child(strings.loading_title),
        )
        .child(bar);
    if let Some(caption) = caption {
        column = column.child(
            div()
                .max_w(px(320.0))
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .child(caption),
        );
    }
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.bg_panel.gpui())
        .child(column)
}

/// The connection banner over the list: silent while online
/// and while an ordinary sync runs, warning voice for
/// offline, reconnecting and sync-paused, danger voice for
/// the terminal states. One action at most, plus dismiss,
/// the snackbar discipline. Returns `None` when it must not
/// paint, so the caller lays out nothing for it.
pub fn connection_banner<T: 'static>(
    theme: Theme,
    state: &ConnectionState,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Option<Div> {
    if !state.banner_speaks() {
        return None;
    }
    let colors = theme.colors;
    let (title, body, retry) = match state {
        ConnectionState::SyncPaused => (strings.sync_paused, Some(strings.sync_paused_sub), true),
        ConnectionState::Offline => (strings.offline_title, Some(strings.offline_sub), true),
        ConnectionState::Reconnecting => (strings.reconnecting, None, false),
        ConnectionState::Lost(message) => (strings.reconnecting, Some(message.as_str()), true),
        ConnectionState::Crashed(message) => {
            (strings.connection_stopped, Some(message.as_str()), true)
        }
        ConnectionState::Banned => (strings.account_banned, None, false),
        ConnectionState::Online | ConnectionState::Syncing { .. } => return None,
    };
    let voice = if state.is_terminal() { colors.danger } else { colors.warning };
    let mut text = div().flex_1().flex().flex_col().child(
        div()
            .text_color(colors.text_primary.gpui())
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .line_height(px(theme.type_scale.leading_body2))
            .child(title.to_owned()),
    );
    if let Some(body) = body {
        text = text.child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .child(body.to_owned()),
        );
    }
    let mut banner = div()
        .w_full()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .bg(colors.bg_panel_alt.gpui())
        .border_b_1()
        .border_color(colors.border.gpui())
        .child(
            div()
                .size(px(32.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(voice.mix(colors.bg_panel_alt, 0.82).gpui())
                .child(icons::element_resting(Icon::Info, icons::SIZE_MENU, voice)),
        )
        .child(text);
    if retry {
        banner = banner.child(
            pressable(
                "banner-retry",
                a11y::button(strings.retry),
                ConnectAction::BannerRetry,
                cx,
                on_action,
            )
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.button_medium))
            .text_color(colors.accent.gpui())
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .hover(move |style| style.bg(colors.bg_search.gpui()))
            .child(strings.retry),
        );
    }
    Some(
        banner.child(
            pressable(
                "banner-dismiss",
                a11y::button(strings.close),
                ConnectAction::BannerDismiss,
                cx,
                on_action,
            )
            .size(px(28.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |style| style.bg(colors.bg_search.gpui()))
            .child(icons::element_resting(
                Icon::X,
                icons::SIZE_ROW,
                colors.text_secondary,
            )),
        ),
    )
}

// ----------------------------------------------------------------
// Update dialog and toast
// ----------------------------------------------------------------

/// The update dialog over the tinted scrim, or `None` while
/// it must not paint (closed, idle, or background work the
/// toast owns). Safe action first, confirming action last;
/// a system-package copy gets the release-page link instead
/// of a primary it cannot honour.
pub fn update_dialog<T: 'static>(
    theme: Theme,
    view: &UpdateView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Option<Div> {
    let presentation = update_presentation(view);
    if presentation == UpdatePresentation::Hidden {
        return None;
    }
    let colors = theme.colors;
    let pal = ConnectPalette::for_theme(theme);
    let title = match presentation {
        UpdatePresentation::Offer => strings.update_title_available,
        UpdatePresentation::Ready => strings.update_title_ready,
        UpdatePresentation::Failed => strings.update_title_failed,
        UpdatePresentation::UpToDate => strings.update_title_up_to_date,
        UpdatePresentation::Hidden => return None,
    };
    let mut card = div()
        .w(px(400.0))
        .p(px(theme.layout.dialog_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .bg(colors.popup.gpui())
        .border_1()
        .border_color(colors.hairline.gpui())
        .rounded(px(theme.radius.dialog))
        .shadow_lg()
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.dialog_title))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(update_dialog_body(theme, view, presentation, strings, cx, on_action));
    let primary = match presentation {
        UpdatePresentation::Offer if !view.system_package => Some(strings.update_now),
        UpdatePresentation::Ready => Some(if view.staged_installer {
            strings.update_install_now
        } else {
            strings.update_restart_now
        }),
        UpdatePresentation::Failed => Some(strings.update_retry),
        _ => None,
    };
    let mut actions =
        div().flex().justify_end().gap(px(theme.spacing.s2)).pt(px(theme.spacing.s3)).child(
            secondary_pill(
                pal,
                "update-later",
                strings.update_later,
                ConnectAction::UpdateLater,
                cx,
                on_action,
            ),
        );
    if let Some(label) = primary {
        actions = actions.child(primary_pill(
            pal,
            "update-primary",
            label,
            true,
            ConnectAction::UpdatePrimary,
            cx,
            on_action,
        ));
    }
    card = card.child(actions);
    Some(
        div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.modal_backdrop.gpui())
            .child(
                pressable(
                    "update-backdrop",
                    a11y::button(strings.update_later),
                    ConnectAction::UpdateLater,
                    cx,
                    on_action,
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(card),
    )
}

/// The dialog body by presentation: version rows and release
/// notes for an offer, the staged line for ready, the failure
/// message, or the up-to-date line.
fn update_dialog_body<T: 'static>(
    theme: Theme,
    view: &UpdateView<'_>,
    presentation: UpdatePresentation,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let body_text = |text: String| {
        div()
            .text_color(colors.text_secondary.gpui())
            .text_size(px(theme.type_scale.dialog_body))
            .line_height(px(20.0))
            .child(text)
    };
    match presentation {
        UpdatePresentation::Offer => {
            let offered = view.state.offered_version.as_deref().unwrap_or_default();
            let mut column = div()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s2))
                .child(version_row(theme, strings.update_current_version, view.current_version))
                .child(version_row(theme, strings.update_new_version, offered));
            if view.system_package {
                column =
                    column.child(body_text(strings.update_system_package_body.to_owned())).child(
                        pressable(
                            "update-release-page",
                            a11y::link(strings.update_release_page),
                            ConnectAction::UpdateReleasePage,
                            cx,
                            on_action,
                        )
                        .text_color(colors.accent.gpui())
                        .text_size(px(theme.type_scale.dialog_body))
                        .child(strings.update_release_page),
                    );
            } else if let Some(notes) = view.notes.filter(|notes| !notes.trim().is_empty()) {
                column = column
                    .child(
                        div()
                            .pt(px(theme.spacing.s2))
                            .text_color(colors.text_primary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .font_weight(FontWeight::MEDIUM)
                            .child(strings.update_notes_heading),
                    )
                    .child(
                        div()
                            .id("update-notes")
                            .max_h(px(150.0))
                            .overflow_y_scroll()
                            .text_color(colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .line_height(px(theme.type_scale.leading_body2))
                            .child(notes.trim().to_owned()),
                    );
            }
            column
        }
        UpdatePresentation::Ready => {
            let version = view.state.offered_version.as_deref().unwrap_or_default();
            body_text(if view.staged_installer {
                strings.update_ready_body_installer.replace("{version}", version)
            } else {
                strings.update_ready_body.replace("{version}", version)
            })
        }
        UpdatePresentation::Failed => match &view.state.phase {
            UpdatePhase::Failed(failure) => div()
                .text_color(colors.danger.gpui())
                .text_size(px(theme.type_scale.dialog_body))
                .line_height(px(20.0))
                .child(failure.message.clone()),
            _ => body_text(String::new()),
        },
        // The egui up-to-date body names the standing
        // version under its line, so the answer is
        // checkable instead of a bare claim.
        UpdatePresentation::UpToDate => div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2))
            .child(body_text(strings.update_up_to_date.to_owned()))
            .child(version_row(theme, strings.update_current_version, view.current_version)),
        UpdatePresentation::Hidden => div(),
    }
}

/// One version row: label left in the secondary voice, version
/// right in the primary.
fn version_row(theme: Theme, label: &str, version: &str) -> Div {
    div()
        .flex()
        .justify_between()
        .child(
            div()
                .text_color(theme.colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.dialog_body))
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_color(theme.colors.text_primary.gpui())
                .text_size(px(theme.type_scale.dialog_body))
                .font_weight(FontWeight::MEDIUM)
                .child(version.to_owned()),
        )
}

/// The update toast: how checking and downloading report, and
/// how a standing offer or staged restart announces itself
/// without a modal. One action at most, centred at the bottom
/// of the bar the caller anchors. `None` while idle: not
/// every event earns a toast.
pub fn update_toast<T: 'static>(
    theme: Theme,
    view: &UpdateView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Option<Div> {
    let colors = theme.colors;
    let (text, action_label, busy, error) = match &view.state.phase {
        UpdatePhase::Idle => return None,
        UpdatePhase::Checking => (strings.update_checking.to_owned(), None, true, false),
        UpdatePhase::UpToDate => (strings.update_up_to_date.to_owned(), None, false, false),
        UpdatePhase::Available => {
            let text = match &view.state.offered_version {
                Some(version) => strings.update_available.replace("{version}", version),
                None => strings.update_available_generic.to_owned(),
            };
            (text, Some(strings.update_now), false, false)
        }
        UpdatePhase::Downloading => {
            let text = match view.state.fraction() {
                Some(fraction) => strings
                    .update_downloading
                    .replace("{percent}", &((fraction * 100.0).round() as u32).to_string()),
                None => strings.update_downloading_unknown.to_owned(),
            };
            (text, None, true, false)
        }
        UpdatePhase::Ready => (
            if view.staged_installer {
                strings.update_status_ready_installer.to_owned()
            } else {
                strings.update_status_ready.to_owned()
            },
            Some(if view.staged_installer {
                strings.update_install_now
            } else {
                strings.update_restart_now
            }),
            false,
            false,
        ),
        UpdatePhase::Failed(failure) => {
            (failure.message.clone(), Some(strings.update_retry), false, true)
        }
    };
    let mut card = primitives::surface(theme)
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .text_size(px(theme.type_scale.body2));
    if busy {
        card = card.child(div().size(px(8.0)).flex_none().rounded_full().bg(colors.accent.gpui()));
    }
    card = card.child(
        div()
            .text_color(if error { colors.danger } else { colors.text_primary }.gpui())
            .child(text),
    );
    if let Some(label) = action_label {
        card = card.child(
            pressable(
                "update-toast-action",
                a11y::button(label),
                ConnectAction::UpdatePrimary,
                cx,
                on_action,
            )
            .text_color(colors.accent.gpui())
            .font_weight(FontWeight::MEDIUM)
            .child(label),
        );
    }
    Some(div().w_full().flex().justify_center().pb(px(theme.spacing.s5)).child(card))
}

// ----------------------------------------------------------------
// Crash recovery and the bug center
// ----------------------------------------------------------------

/// The crash recovery dialog: what stopped, the scrubbed
/// details when they exist, and the ways out (report, copy,
/// restart when offered, close). Opened by the caller only;
/// there is no crash banner.
pub fn crash_recovery<T: 'static>(
    theme: Theme,
    view: &CrashView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let pal = ConnectPalette::for_theme(theme);
    let mut card = a11y::alert_dialog(strings.crash_title).apply(
        div()
            .id("crash-dialog")
            .w(px(400.0))
            .p(px(theme.layout.dialog_padding))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s3))
            .bg(colors.popup.gpui())
            .border_1()
            .border_color(colors.hairline.gpui())
            .rounded(px(theme.radius.dialog))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(colors.danger.mix(colors.popup, 0.82).gpui())
                            .child(icons::element_resting(
                                Icon::Info,
                                icons::SIZE_MENU,
                                colors.danger,
                            )),
                    )
                    .child(
                        div()
                            .text_color(colors.text_primary.gpui())
                            .text_size(px(theme.type_scale.dialog_title))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(strings.crash_title),
                    ),
            )
            .child(
                div()
                    .text_color(colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.dialog_body))
                    .line_height(px(20.0))
                    .child(view.message.to_owned()),
            ),
    );
    if let Some(details) = view.details.filter(|details| !details.trim().is_empty()) {
        card = card.child(
            div()
                .id("crash-details")
                .max_h(px(150.0))
                .overflow_y_scroll()
                .p(px(theme.spacing.s3))
                .rounded(px(theme.radius.small))
                .bg(colors.bg_panel_alt.gpui())
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .child(details.trim().to_owned()),
        );
    }
    card = card
        .child(
            div()
                .flex()
                .gap(px(theme.spacing.s4))
                .child(text_action(
                    theme,
                    "crash-report",
                    strings.report,
                    true,
                    true,
                    None,
                    ConnectAction::ReportBug(None),
                    cx,
                    on_action,
                ))
                .child(text_action(
                    theme,
                    "crash-copy",
                    strings.copy_details,
                    false,
                    true,
                    None,
                    ConnectAction::CopyBugDetails(None),
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(theme.spacing.s2))
                .pt(px(theme.spacing.s2))
                .child(secondary_pill(
                    pal,
                    "crash-close",
                    strings.close,
                    ConnectAction::ClosePanel,
                    cx,
                    on_action,
                ))
                .when(view.can_restart, |row| {
                    row.child(primary_pill(
                        pal,
                        "crash-restart",
                        strings.crash_restart,
                        true,
                        ConnectAction::CrashRestart,
                        cx,
                        on_action,
                    ))
                }),
        );
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .child(card)
}

/// A quiet text action in the accent or secondary voice, the
/// bug center's row-action shape. A disabled action rests in
/// the faint voice, carries its reason as the accessibility
/// description, and answers no click, so a blocked action
/// looks blocked and cannot dispatch.
#[allow(clippy::too_many_arguments)]
fn text_action<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &str,
    accent: bool,
    enabled: bool,
    disabled_reason: Option<&str>,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let mut node = a11y::button(label).with_disabled(!enabled);
    if !enabled {
        if let Some(reason) = disabled_reason {
            node = node.with_description(reason.to_owned());
        }
    }
    let base =
        node.apply(div().id(id)).text_size(px(theme.type_scale.caption)).child(label.to_owned());
    if enabled {
        base.cursor_pointer()
            .text_color(
                if accent { theme.colors.accent } else { theme.colors.text_secondary }.gpui(),
            )
            .hover(move |style| style.text_color(theme.colors.text_primary.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
    } else {
        base.text_color(theme.colors.text_faint.gpui())
    }
}

/// The bug center panel, the egui popup anatomy: header
/// with the summary, then either the empty state with its
/// Report a bug action (no search, filter or bundle
/// controls over an empty log) or the search pill, state
/// filter chips, bundle actions and privacy note over the
/// entries scrolling inside the height the caller gives
/// it. The pending crash report stands here as a critical
/// entry; this is its sole surface.
pub fn bug_center<T: 'static>(
    theme: Theme,
    view: &BugCenterView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (total, new, critical) = view.log.summary_counts();
    let bundle = bug_bundle_actions(total, view.visible.len());
    let bundle_reason = (!bundle.report_all).then_some(strings.bug_nothing_to_report);
    let mut title = div().flex_1().flex().flex_col().child(
        div()
            .text_color(colors.text_primary.gpui())
            .text_size(px(theme.type_scale.heading))
            .font_weight(FontWeight::SEMIBOLD)
            .child(strings.bug_center),
    );
    if total > 0 {
        title = title.child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(
                    strings
                        .bug_summary
                        .replace("{total}", &total.to_string())
                        .replace("{new}", &new.to_string())
                        .replace("{critical}", &critical.to_string()),
                ),
        );
    }
    let header = div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.chip_active.gpui())
                .child(icons::element_resting(Icon::BugReport, icons::SIZE_MENU, colors.accent)),
        )
        .child(title)
        .child(
            pressable(
                "bug-close",
                a11y::button(strings.close),
                ConnectAction::ClosePanel,
                cx,
                on_action,
            )
            .size(px(32.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |style| style.bg(colors.bg_search.gpui()))
            .child(icons::element_resting(
                Icon::X,
                icons::SIZE_ROW,
                colors.text_secondary,
            )),
        );
    let mut panel = div()
        .w(px(view.width))
        .h(px(view.height))
        .p(px(theme.spacing.s4))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .child(header);
    if view.log.entries().is_empty() {
        let pal = ConnectPalette::for_theme(theme);
        return panel.child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.spacing.s2))
                .child(icons::element_resting(Icon::BugReport, icons::SIZE_MENU, colors.text_faint))
                .child(
                    div()
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(strings.bug_empty),
                )
                .child(
                    div()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .child(strings.bug_empty_caption),
                )
                .child(primary_pill(
                    pal,
                    "bug-report-new",
                    strings.bug_report_bug,
                    true,
                    ConnectAction::ReportNewBug,
                    cx,
                    on_action,
                )),
        );
    }
    panel = panel
        .child(bug_search(theme, view, strings, cx, on_action))
        .child(bug_filter_chips(theme, view, strings, cx, on_action))
        .child(
            div()
                .flex()
                .gap(px(theme.spacing.s4))
                .child(text_action(
                    theme,
                    "bug-report-all",
                    strings.bug_report_all,
                    true,
                    bundle.report_all,
                    bundle_reason,
                    ConnectAction::ReportAllBugs,
                    cx,
                    on_action,
                ))
                .child(text_action(
                    theme,
                    "bug-copy-bundle",
                    strings.bug_copy_bundle,
                    false,
                    bundle.copy_bundle,
                    bundle_reason,
                    ConnectAction::CopyBugBundle,
                    cx,
                    on_action,
                ))
                .child(text_action(
                    theme,
                    "bug-export-bundle",
                    strings.bug_export_bundle,
                    false,
                    bundle.export_bundle,
                    bundle_reason,
                    ConnectAction::ExportBugBundle,
                    cx,
                    on_action,
                ))
                .child(text_action(
                    theme,
                    "bug-clear-all",
                    strings.bug_clear_all,
                    false,
                    bundle.clear_all,
                    None,
                    ConnectAction::ClearBugs,
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .text_color(colors.text_faint.gpui())
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .child(strings.bug_privacy_note),
        );
    if view.visible.is_empty() {
        panel = panel.child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.spacing.s2))
                .child(
                    div()
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(strings.bug_no_matches),
                )
                .child(
                    div()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .child(strings.bug_no_match_caption),
                )
                .child(text_action(
                    theme,
                    "bug-show-all",
                    strings.bug_show_all,
                    true,
                    true,
                    None,
                    ConnectAction::ClearBugFilters,
                    cx,
                    on_action,
                )),
        );
    } else {
        let mut list = div()
            .id("bug-center-list")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2));
        // The egui grouped list: one header naming the
        // group and its count over each run, groups in
        // first-appearance order over the visible set
        // the caller flattened from the same groups, so
        // a run never splits under two headers.
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for &index in view.visible {
            if let Some(entry) = view.log.entries().get(index) {
                let key = entry.group_key();
                match groups.iter_mut().find(|(standing, _)| *standing == key) {
                    Some((_, members)) => members.push(index),
                    None => groups.push((key, vec![index])),
                }
            }
        }
        for (group, members) in &groups {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(
                        div()
                            .text_color(colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(bug_group_label(group, view.locale, strings)),
                    )
                    .child(
                        div()
                            .text_color(colors.text_faint.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .child(members.len().to_string()),
                    ),
            );
            for &index in members {
                if let Some(entry) = view.log.entries().get(index) {
                    list = list.child(bug_entry_row(
                        theme,
                        entry,
                        index,
                        view.expanded == Some(index),
                        view.now_unix,
                        view.locale,
                        strings,
                        cx,
                        on_action,
                    ));
                }
            }
        }
        panel = panel.child(list);
    }
    panel
}

/// The bug center search pill: paints the query, offers the
/// clear disc, reports focus. The editor is the caller's.
fn bug_search<T: 'static>(
    theme: Theme,
    view: &BugCenterView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let mut pill = pressable(
        "bug-search",
        a11y::search_input(strings.bug_search_hint, view.query.to_owned(), strings.bug_search_hint),
        ConnectAction::FocusBugSearch,
        cx,
        on_action,
    )
    .h(px(theme.layout.search_pill))
    .px(px(theme.spacing.s4))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s2))
    .rounded_full()
    .bg(colors.bg_search.gpui())
    .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, colors.text_faint))
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_color(
                if view.query.is_empty() { colors.text_faint } else { colors.text_primary }.gpui(),
            )
            .text_size(px(theme.type_scale.body2))
            .child(if view.query.is_empty() {
                strings.bug_search_hint.to_owned()
            } else {
                view.query.to_owned()
            }),
    );
    if !view.query.is_empty() {
        pill = pill.child(
            pressable(
                "bug-search-clear",
                a11y::button(strings.bug_search_clear),
                ConnectAction::ClearBugSearch,
                cx,
                on_action,
            )
            .size(px(20.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(
                Icon::X,
                icons::SIZE_BADGE,
                colors.text_secondary,
            )),
        );
    }
    pill
}

/// The state filter chips, counted from the log so a chip
/// never promises rows it does not hold.
fn bug_filter_chips<T: 'static>(
    theme: Theme,
    view: &BugCenterView<'_>,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut row = div().flex().gap(px(theme.spacing.s2));
    for (chip_index, filter) in IssueFilter::ALL.into_iter().enumerate() {
        let count = view.log.entries().iter().filter(|entry| filter.matches(entry.state)).count();
        let label = match filter {
            IssueFilter::All => strings.bug_filter_all,
            IssueFilter::New => strings.bug_filter_new,
            IssueFilter::Seen => strings.bug_filter_seen,
            IssueFilter::Reported => strings.bug_filter_reported,
            IssueFilter::Fixed => strings.bug_filter_fixed,
        };
        let selected = view.filter == filter;
        row = row.child(
            a11y::tab(label, selected, chip_index + 1, IssueFilter::ALL.len()).apply(
                div()
                    .id(("bug-filter", chip_index))
                    .h(px(28.0))
                    .px(px(theme.spacing.s3))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if selected { colors.chip_active } else { colors.bg_search }.gpui())
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .font_weight(if selected { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, ConnectAction::SetBugFilter(filter), cx);
                    }))
                    .child(format!("{label} {count}")),
            ),
        );
    }
    row
}

/// The severity chip's fill and ink, the egui chip: low
/// stays neutral, medium and high tint the card rung and
/// step their tone toward the primary text until it
/// clears the AA floor on its own tint (the raw warning
/// tone on its light tint sits near 1.6:1, illegible at
/// caption size), and critical stands solid danger with
/// its on-color.
fn severity_chip_colors(theme: Theme, severity: Severity) -> (Color, Color) {
    let colors = theme.colors;
    let rgb = |color: Color| {
        core::theme::Rgb((color.hex >> 16) as u8, (color.hex >> 8) as u8, color.hex as u8)
    };
    let color = |rgb: core::theme::Rgb| {
        Color::opaque((u32::from(rgb.0) << 16) | (u32::from(rgb.1) << 8) | u32::from(rgb.2))
    };
    let tinted = |tone: Color, amount: f32| {
        let fill = core::theme::mix(rgb(colors.bg_panel_alt), rgb(tone), amount);
        let ink = core::theme::contrast_stepped(rgb(tone), fill, rgb(colors.text_primary));
        (color(fill), color(ink))
    };
    match severity {
        Severity::Low => (colors.bg_search, colors.text_secondary),
        Severity::Medium => tinted(colors.warning, 0.28),
        Severity::High => tinted(colors.danger, 0.24),
        Severity::Critical => (colors.danger, colors.on_danger),
    }
}

/// One bug group header's label, the egui `group_label`:
/// a derived area group names its localized area, the
/// crash group its crash word, and a recorded subsystem
/// stands as itself, scrubbed for display.
fn bug_group_label(group: &str, locale: Locale, strings: &ConnectStrings) -> String {
    let area = match group {
        "export" => Some(BugArea::Export),
        "messagesend" => Some(BugArea::MessageSend),
        "media" => Some(BugArea::Media),
        "calls" => Some(BugArea::Calls),
        "sync" => Some(BugArea::Sync),
        "groups" => Some(BugArea::Groups),
        "app" => Some(BugArea::App),
        "crash" => return strings.bug_crash.to_owned(),
        _ => None,
    };
    match area {
        Some(area) => i18n::t(area.locale_key(), locale).to_owned(),
        None => core::crash::scrub_for_display(group),
    }
}

/// One bug entry's meta line, the egui popup row: a
/// crash names its crash word, a recorded origin stands
/// ahead of the sighting window, and a bare entry names
/// its derived area and likely cause ahead of the
/// window, so the diagnostics the search haystack and
/// the report carry also stand on the card.
fn bug_meta_line(
    entry: &crate::platform::BugEntry,
    seen: &str,
    first_seen: &str,
    locale: Locale,
    strings: &ConnectStrings,
) -> String {
    if entry.kind == BugKind::Crash {
        format!("{first_seen} \u{b7} {}", strings.bug_crash)
    } else if let Some(origin) = &entry.origin {
        format!(
            "{} \u{b7} {seen}",
            core::crash::scrub_for_display(&format!(
                "{}/{} \u{b7} {}",
                origin.subsystem, origin.operation, origin.kind
            ))
        )
    } else {
        format!(
            "{} \u{b7} {}: {} \u{b7} {seen}",
            i18n::t(entry.area().locale_key(), locale),
            i18n::t("bug_center.likely", locale),
            i18n::t(entry.cause().locale_key(), locale),
        )
    }
}

/// One bug entry card: severity pill, state and count, the
/// scrubbed message, the meta line, and the row actions.
/// Expanded, the details and state moves stand under it.
#[allow(clippy::too_many_arguments)]
fn bug_entry_row<T: 'static>(
    theme: Theme,
    entry: &crate::platform::BugEntry,
    index: usize,
    expanded: bool,
    now_unix: i64,
    locale: Locale,
    strings: &ConnectStrings,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (severity_fill, severity_ink) = severity_chip_colors(theme, entry.severity);
    let severity_label = match entry.severity {
        Severity::Low => strings.bug_severity_low,
        Severity::Medium => strings.bug_severity_medium,
        Severity::High => strings.bug_severity_high,
        Severity::Critical => strings.bug_severity_critical,
    };
    let state_label = match (&entry.state, &entry.fixed_in) {
        (IssueState::Fixed, Some(version)) => strings.bug_fixed_in.replace("{version}", version),
        (IssueState::New, _) => strings.bug_filter_new.to_owned(),
        (IssueState::Seen, _) => strings.bug_filter_seen.to_owned(),
        (IssueState::Reported, _) => strings.bug_filter_reported.to_owned(),
        (IssueState::Fixed, None) => strings.bug_filter_fixed.to_owned(),
    };
    // The egui meta line: the day and clock in the
    // reader's words, never raw unix seconds. The
    // caller's timestamps ride its wall grid, so the
    // calls day grid reads them at offset zero, the
    // same grid the shell stamps them on.
    let when = |unix: i64| {
        format!(
            "{}, {}",
            crate::calls::relative_day(unix, now_unix, 0, locale),
            crate::calls::time_label(unix, 0)
        )
    };
    let seen = if entry.count > 1 {
        format!("{} \u{b7} {} {}", when(entry.first_unix), strings.bug_last, when(entry.last_unix))
    } else {
        when(entry.first_unix)
    };
    let meta = bug_meta_line(entry, &seen, &when(entry.first_unix), locale, strings);
    let mut card = div()
        .p(px(theme.spacing.s3))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .rounded(px(theme.radius.panel))
        .bg(colors.bg_panel_alt.gpui())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(
                    a11y::button(severity_label)
                        .with_description(strings.bug_change_severity.to_owned())
                        .apply(
                            div()
                                .id(("bug-severity", index))
                                .h(px(20.0))
                                .px(px(theme.spacing.s2))
                                .flex()
                                .items_center()
                                .rounded_full()
                                .cursor_pointer()
                                .bg(severity_fill.gpui())
                                .text_color(severity_ink.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .font_weight(FontWeight::MEDIUM)
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    on_action(this, ConnectAction::CycleBugSeverity(index), cx);
                                }))
                                .child(severity_label),
                        ),
                )
                .child(
                    div()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(state_label),
                )
                .when(entry.count > 1, |row| {
                    row.child(
                        div()
                            .text_color(colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .child(format!("\u{d7}{}", entry.count)),
                    )
                })
                .child(div().flex_1())
                .child(
                    a11y::button(strings.close).apply(
                        div()
                            .id(("bug-dismiss", index))
                            .size(px(24.0))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(colors.bg_search.gpui()))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_action(this, ConnectAction::DismissBug(index), cx);
                            }))
                            .child(icons::element_resting(
                                Icon::X,
                                icons::SIZE_BADGE,
                                colors.text_secondary,
                            )),
                    ),
                ),
        )
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .child(core::crash::scrub_for_display(&entry.message)),
        )
        .child(
            div()
                .text_color(colors.text_faint.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(meta),
        )
        .child(
            div()
                .flex()
                .gap(px(theme.spacing.s4))
                .child(bug_row_action(
                    theme,
                    index,
                    0,
                    strings.report,
                    true,
                    ConnectAction::ReportBug(Some(index)),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    1,
                    strings.copy_details,
                    false,
                    ConnectAction::CopyBugDetails(Some(index)),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    2,
                    strings.bug_copy_markdown,
                    false,
                    ConnectAction::CopyBugMarkdown(index),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    3,
                    if expanded { strings.bug_hide_details } else { strings.bug_details },
                    false,
                    ConnectAction::ToggleBugDetails(index),
                    cx,
                    on_action,
                )),
        );
    if expanded {
        let (fixed_label, fixed_state) = if entry.state == IssueState::Fixed {
            (strings.bug_reopen, IssueState::New)
        } else {
            (strings.bug_mark_fixed, IssueState::Fixed)
        };
        // The developer detail under the fingerprint:
        // the recorded origin, its numbered cause chain
        // and the source detail, scrubbed as the egui
        // detail paints them. A bare entry stands at
        // the fingerprint alone.
        let mut detail_lines =
            vec![format!("{}: {}", strings.bug_fingerprint, entry.fingerprint())];
        if let Some(origin) = &entry.origin {
            detail_lines.push(core::crash::scrub_for_display(&format!(
                "{}/{} ({})",
                origin.subsystem, origin.operation, origin.kind
            )));
            for (index, cause) in origin.chain.iter().enumerate() {
                detail_lines
                    .push(core::crash::scrub_for_display(&format!("  {}. {cause}", index + 1)));
            }
        }
        if let Some(detail) = &entry.detail {
            detail_lines.push(core::crash::scrub_for_display(detail));
        }
        card = card.child(div().flex().flex_col().children(detail_lines.into_iter().map(|line| {
            div()
                .text_color(colors.text_faint.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(line)
        })));
        card = card.child(
            div()
                .flex()
                .gap(px(theme.spacing.s4))
                .child(bug_row_action(
                    theme,
                    index,
                    4,
                    strings.bug_mark_seen,
                    false,
                    ConnectAction::SetBugState(index, IssueState::Seen),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    5,
                    strings.bug_mark_reported,
                    false,
                    ConnectAction::SetBugState(index, IssueState::Reported),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    6,
                    fixed_label,
                    false,
                    ConnectAction::SetBugState(index, fixed_state),
                    cx,
                    on_action,
                ))
                .child(bug_row_action(
                    theme,
                    index,
                    7,
                    &strings.bug_severity_action.replace("{level}", severity_label),
                    false,
                    ConnectAction::CycleBugSeverity(index),
                    cx,
                    on_action,
                )),
        );
    }
    card
}

/// A bug row text action with a per-row id, so rows keep
/// their hover state independently.
#[allow(clippy::too_many_arguments)]
fn bug_row_action<T: 'static>(
    theme: Theme,
    index: usize,
    slot: usize,
    label: &str,
    accent: bool,
    action: ConnectAction,
    cx: &mut Context<T>,
    on_action: ConnectHandler<T>,
) -> Stateful<Div> {
    a11y::button(label).apply(
        div()
            .id(("bug-row-action", index * 8 + slot))
            .cursor_pointer()
            .text_color(
                if accent { theme.colors.accent } else { theme.colors.text_secondary }.gpui(),
            )
            .text_size(px(theme.type_scale.caption))
            .hover(move |style| style.text_color(theme.colors.text_primary.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
            .child(label.to_owned()),
    )
}

// ----------------------------------------------------------------
// Tests: the pure decisions, no window needed
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::BugLog;

    fn view<'a>(
        state: &'a ConnectState,
        phone: &'a PhoneForm,
        ceremony: &'a PasskeyCeremony,
    ) -> ConnectView<'a> {
        ConnectView {
            state,
            qr: None,
            phone,
            ceremony,
            start_error: None,
            demo: false,
            can_go_back: false,
            has_other_accounts: false,
            window_width: 1440.0,
        }
    }

    #[test]
    fn card_geometry_matches_the_native_page() {
        assert_eq!(card_width(1440.0), CARD_MAX_W);
        assert_eq!(card_width(800.0), 752.0);
        assert_eq!(card_width(f32::NAN), CARD_MAX_W);
        assert!(two_column(880.0));
        assert!(!two_column(879.0));
        assert_eq!(account_menu_height(true, 12, true, true, 480.0), 464.0);
        assert_eq!(account_menu_height(false, 1, false, false, 900.0), 384.0);
    }

    #[test]
    fn palettes_keep_light_page_and_dark_ladder_apart() {
        let light = ConnectPalette::for_theme(Theme::light());
        assert_eq!(light.wash.hex, 0xfc_f5eb);
        assert_eq!(light.card.hex, 0xffffff);
        assert_eq!(light.button_green.hex, 0x22_a861);
        assert_eq!(light.qr_ink.hex, 0x19_3234);
        let dark = ConnectPalette::for_theme(Theme::dark());
        assert_eq!(dark.wash, Theme::dark().colors.bg_panel);
        assert_eq!(dark.card, Theme::dark().colors.bg_panel_alt);
        assert_eq!(dark.button_green, Theme::dark().colors.accent);
        assert_ne!(light.wash, dark.wash);
    }

    #[test]
    fn presentation_follows_mode_and_passkey_wins() {
        let phone = PhoneForm::default();
        let ceremony = PasskeyCeremony::default();
        let mut state = ConnectState::default();
        assert_eq!(connect_presentation(&view(&state, &phone, &ceremony)), ConnectPresentation::Qr);
        state.pair_mode = PairMode::Code;
        assert_eq!(
            connect_presentation(&view(&state, &phone, &ceremony)),
            ConnectPresentation::CodeForm
        );
        let shown = PhoneForm { code_shown: true, ..PhoneForm::default() };
        assert_eq!(
            connect_presentation(&view(&state, &shown, &ceremony)),
            ConnectPresentation::CodeTiles
        );
        assert!(state.passkey_required("{}".to_owned()));
        assert_eq!(
            connect_presentation(&view(&state, &shown, &ceremony)),
            ConnectPresentation::Passkey,
            "the gate owns the card in either pair mode"
        );
    }

    #[test]
    fn focus_stops_walk_the_painted_controls() {
        let strings = ConnectStrings::for_locale(Locale::En);
        let ids = |stops: &[ConnectFocusStop]| {
            stops.iter().map(|stop| stop.entry.id.clone()).collect::<Vec<_>>()
        };
        // QR presentation: help and the mode switch,
        // then the footer; no field stops stand.
        let phone = PhoneForm::default();
        let ceremony = PasskeyCeremony::default();
        let state = ConnectState::default();
        assert_eq!(
            ids(&connect_focus_stops(&view(&state, &phone, &ceremony), &strings)),
            [
                "connect-help",
                "connect-to-phone",
                "connect-get-started",
                "connect-terms",
                "connect-demo"
            ]
        );
        // Code form with the picker open: the country
        // selector, its search field, the number field
        // and Next, in painted order.
        let code = ConnectState { pair_mode: PairMode::Code, ..ConnectState::default() };
        let picker = PhoneForm { picker_open: true, ..PhoneForm::default() };
        assert_eq!(
            ids(&connect_focus_stops(&view(&code, &picker, &ceremony), &strings)),
            [
                "connect-country",
                "connect-country-search",
                "connect-phone",
                "connect-next",
                "connect-to-qr",
                "connect-get-started",
                "connect-terms",
                "connect-demo",
            ]
        );
        // A start failure leads with its recovery pair
        // and the switcher stands in the brand bar.
        let mut failed = view(&state, &phone, &ceremony);
        failed.start_error = Some("could not unlock");
        failed.has_other_accounts = true;
        failed.can_go_back = true;
        assert_eq!(
            ids(&connect_focus_stops(&failed, &strings))[..4],
            ["connect-accounts", "connect-back", "connect-retry-start", "connect-start-fresh"]
        );
        // Passkey chooser, then the PIN prompt.
        let mut gate = ConnectState::default();
        assert!(gate.passkey_required("{}".to_owned()));
        assert_eq!(
            ids(&connect_focus_stops(&view(&gate, &phone, &ceremony), &strings))[..2],
            ["connect-passkey-key", "connect-passkey-phone"]
        );
        let pin = PasskeyCeremony {
            pin_prompt: Some(PinPrompt { set_new: false, attempts_left: None, draft_len: 0 }),
            ..PasskeyCeremony::default()
        };
        assert_eq!(
            ids(&connect_focus_stops(&view(&gate, &phone, &pin), &strings))[..3],
            ["connect-passkey-pin", "connect-passkey-pin-continue", "connect-passkey-pin-cancel"]
        );
        // The crash dialog traps: dialog-group stops
        // only, restart only while it can restart.
        let crash = crash_focus_stops(true, &strings);
        assert_eq!(ids(&crash), ["crash-report", "crash-copy", "crash-close", "crash-restart"]);
        assert!(crash.iter().all(|stop| stop.entry.group == a11y::FocusGroup::Dialog));
        assert_eq!(crash_focus_stops(false, &strings).len(), 3);
        // The account switcher: one stop per other
        // account, then the painted action rows.
        let current = AccountSlotView {
            id: "gpui".to_owned(),
            label: "Me".to_owned(),
            subtitle: String::new(),
            initial: "M".to_owned(),
            unread: 0,
        };
        let others = [AccountSlotView {
            id: "gpui-2".to_owned(),
            label: "Work".to_owned(),
            subtitle: String::new(),
            initial: "W".to_owned(),
            unread: 0,
        }];
        let switcher = AccountSwitcherView {
            current: &current,
            others: &others,
            can_log_out: true,
            demo_active: false,
            app_lock_enabled: false,
            window_width: 1440.0,
            window_height: 900.0,
        };
        assert_eq!(
            ids(&account_focus_stops(&switcher, &strings)),
            [
                "account-switch-gpui-2",
                "account-my-profile",
                "account-manage",
                "account-add",
                "account-log-out",
                "account-quit",
            ]
        );
        // Exit demo and Log out stand together when both
        // apply, the egui menu rule its height counts.
        let both = AccountSwitcherView { demo_active: true, ..switcher.clone() };
        assert_eq!(
            ids(&account_focus_stops(&both, &strings)),
            [
                "account-switch-gpui-2",
                "account-my-profile",
                "account-manage",
                "account-add",
                "account-exit-demo",
                "account-log-out",
                "account-quit",
            ]
        );
        // The combined registry the shell rebuilds on the
        // connect destination with the switcher open: the
        // connect stops stand registered behind it, yet
        // Tab walks the switcher rows only, wrapping
        // inside them, so no connect control behind the
        // switcher is reachable while it stands.
        let mut combined = a11y::FocusRegistry::new();
        for stop in connect_focus_stops(&failed, &strings) {
            combined.register(stop.entry).expect("valid connect stop");
        }
        for stop in account_focus_stops(&switcher, &strings) {
            combined.register(stop.entry).expect("valid account stop");
        }
        assert!(combined.is_trapped());
        assert_eq!(
            combined.ordered_ids(),
            [
                "account-switch-gpui-2",
                "account-my-profile",
                "account-manage",
                "account-add",
                "account-log-out",
                "account-quit",
            ]
        );
        assert_eq!(
            combined.next(Some("account-quit")).map(|e| e.id.as_str()),
            Some("account-switch-gpui-2"),
            "the trap wraps inside the switcher"
        );
        assert_eq!(
            combined.next(Some("connect-accounts")).map(|e| e.id.as_str()),
            Some("account-switch-gpui-2"),
            "focus left on the connect pill lands on the first switcher row"
        );
    }

    #[test]
    fn qr_matrix_validates_and_merges_runs() {
        let matrix = QrMatrix::from_rows(&["#.#", "##.", ".##"]).expect("square");
        assert!(matrix.is_valid());
        assert_eq!(matrix.row_runs(0), vec![(0, 1), (2, 1)]);
        assert_eq!(matrix.row_runs(1), vec![(0, 2)]);
        assert_eq!(matrix.row_runs(9), Vec::<(usize, usize)>::new());
        assert!(QrMatrix::from_rows(&["##", "#"]).is_none());
        assert!(QrMatrix::from_rows(&[]).is_none());
    }

    #[test]
    fn qr_payload_encodes_through_the_backend_encoder() {
        // A pairing-shaped payload encodes to a real,
        // paintable matrix with finder patterns, the same
        // matrix the backend encoder produces.
        let payload = "2@FAKE0PAYLOAD,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        let matrix = qr_matrix_for_payload(payload).expect("encodes");
        assert!(matrix.is_valid());
        assert!(matrix.width >= 21);
        assert!(matrix.modules[0], "finder pattern starts dark");
        assert_eq!(matrix, QrMatrix::from_backend(backend::qr_matrix(payload).unwrap()));
        assert!(qr_matrix_for_payload(&"x".repeat(10_000)).is_none());
    }

    #[test]
    fn banner_speaks_only_where_the_native_list_does() {
        assert!(!ConnectionState::Online.banner_speaks());
        assert!(!ConnectionState::Syncing { progress: Some(0.5) }.banner_speaks());
        assert!(ConnectionState::Offline.banner_speaks());
        assert!(ConnectionState::Reconnecting.banner_speaks());
        assert!(ConnectionState::SyncPaused.banner_speaks());
        assert!(ConnectionState::Crashed("x".into()).is_terminal());
        assert!(ConnectionState::Banned.is_terminal());
        assert!(!ConnectionState::Offline.is_terminal());
    }

    #[test]
    fn banner_retry_dispatches_per_state() {
        assert_eq!(banner_retry(&ConnectionState::Offline), BannerRetry::Reconnect);
        assert_eq!(banner_retry(&ConnectionState::Lost("x".into())), BannerRetry::Reconnect);
        assert_eq!(banner_retry(&ConnectionState::SyncPaused), BannerRetry::Reconnect);
        assert_eq!(banner_retry(&ConnectionState::Crashed("x".into())), BannerRetry::RestartWorker);
        assert_eq!(banner_retry(&ConnectionState::Online), BannerRetry::None);
        assert_eq!(banner_retry(&ConnectionState::Reconnecting), BannerRetry::None);
        assert_eq!(banner_retry(&ConnectionState::Banned), BannerRetry::None);
    }

    #[test]
    fn passkey_attempts_speak_the_catalog_template() {
        assert_eq!(
            ConnectStrings::for_locale(Locale::En).passkey_pin_attempts.replace("{count}", "2"),
            "2 attempts left"
        );
        assert_eq!(
            ConnectStrings::for_locale(Locale::Id).passkey_pin_attempts.replace("{count}", "2"),
            "2 percobaan tersisa"
        );
    }

    #[test]
    fn update_dialog_never_rides_background_work() {
        let mut state = UpdateState::default();
        fn make<'a>(state: &'a UpdateState, open: bool) -> UpdateView<'a> {
            UpdateView {
                state,
                current_version: "0.2.0",
                notes: None,
                staged_installer: false,
                system_package: false,
                dialog_open: open,
            }
        }
        assert_eq!(update_presentation(&make(&state, true)), UpdatePresentation::Hidden);
        assert!(state.start_check());
        assert_eq!(
            update_presentation(&make(&state, true)),
            UpdatePresentation::Hidden,
            "checking reports by toast"
        );
        assert!(state.check_completed(Some("0.3.0".into()), 1));
        assert_eq!(update_presentation(&make(&state, true)), UpdatePresentation::Offer);
        assert_eq!(
            update_presentation(&make(&state, false)),
            UpdatePresentation::Hidden,
            "a closed dialog stays closed over a standing offer"
        );
        assert!(state.start_download(100));
        assert_eq!(
            update_presentation(&make(&state, true)),
            UpdatePresentation::Hidden,
            "downloading reports by toast"
        );
        assert!(state.download_completed());
        assert_eq!(update_presentation(&make(&state, true)), UpdatePresentation::Ready);
    }

    #[test]
    fn phase_labels_and_failure_voice() {
        let strings = ConnectStrings::for_locale(Locale::En);
        assert_eq!(
            phase_label(&ConnectPhase::Linked, &strings),
            "Linked, this computer is connected."
        );
        assert!(phase_label(&ConnectPhase::Banned(60), &strings).contains("60s"));
        assert!(phase_is_failure(&ConnectPhase::Lost("x".into())));
        assert!(!phase_is_failure(&ConnectPhase::WaitingQr));
    }

    #[test]
    fn bug_log_feeds_the_center_counts() {
        let mut log = BugLog::new();
        let mut report = core::crash::CrashReport::capture(
            "0.2.0",
            "panic in sync".to_owned(),
            None,
            String::new(),
        );
        report.timestamp_unix = 10;
        log.load_crash_once(Some(report));
        log.log_error("send failed", Severity::Medium, 20);
        assert_eq!(log.summary_counts(), (2, 2, 1));
        assert_eq!(log.visible_indices(IssueFilter::New).len(), 2);
        log.set_state(0, IssueState::Fixed, Some("0.3.0".into()));
        assert_eq!(log.visible_indices(IssueFilter::Fixed), vec![0]);
    }

    #[test]
    fn bug_meta_line_names_area_and_likely_cause_like_egui() {
        // PARITY: the egui popup meta line. A bare entry
        // names its derived area and likely cause ahead
        // of the sighting window in the shell locale; an
        // origin entry keeps its exact origin and a crash
        // its crash word, neither gaining a derived pair.
        let mut log = BugLog::new();
        log.log_error("Could not save the pasted image: disk full", Severity::Medium, 10);
        log.log_error_detailed(
            "Export failed.",
            Severity::Low,
            20,
            core::error_report::ErrorOrigin::new(
                "bug_center",
                "export_bundle",
                "write failed",
                vec!["denied".to_owned()],
            ),
            "denied".to_owned(),
        );
        let en = ConnectStrings::for_locale(Locale::En);
        let id = ConnectStrings::for_locale(Locale::Id);
        let bare = &log.entries()[1];
        assert_eq!(
            bug_meta_line(bare, "Today, 10:00", "Today, 10:00", Locale::En, &en),
            "Media \u{b7} Likely: Storage full or unavailable \u{b7} Today, 10:00"
        );
        assert_eq!(
            bug_meta_line(bare, "Hari ini, 10:00", "Hari ini, 10:00", Locale::Id, &id),
            "Media \u{b7} Kemungkinan: Penyimpanan penuh atau tidak tersedia \u{b7} Hari ini, 10:00"
        );
        let detailed = &log.entries()[0];
        assert_eq!(
            bug_meta_line(detailed, "Today, 11:00", "Today, 11:00", Locale::En, &en),
            "bug_center/export_bundle \u{b7} write failed \u{b7} Today, 11:00"
        );
        let mut crashed = BugLog::new();
        let mut report = core::crash::CrashReport::capture(
            "0.2.0",
            "panic in sync".to_owned(),
            None,
            String::new(),
        );
        report.timestamp_unix = 10;
        crashed.load_crash_once(Some(report));
        assert_eq!(
            bug_meta_line(&crashed.entries()[0], "Today, 09:00", "Today, 09:00", Locale::En, &en),
            "Today, 09:00 \u{b7} App crash"
        );
    }

    #[test]
    fn bug_groups_stand_in_first_appearance_order_with_egui_labels() {
        // PARITY: the egui popup grouped list. Interleaved
        // areas gather under one header each, groups in
        // first-appearance order over the newest-first set
        // and newest first inside a group, so the painted
        // sequence is the groups flattened, never the flat
        // interleaving. A recorded subsystem groups under
        // its own name ahead of the derived areas it
        // precedes, and the filter and query narrow the
        // groups with the set.
        let mut log = BugLog::new();
        log.log_error("Could not save the pasted image: disk full", Severity::Medium, 10);
        log.log_error("Something went wrong", Severity::Low, 20);
        log.log_error("The photo download failed", Severity::Medium, 30);
        log.log_error_detailed(
            "Export failed.",
            Severity::Low,
            40,
            core::error_report::ErrorOrigin::new(
                "bug_center",
                "export_bundle",
                "write failed",
                vec!["denied".to_owned()],
            ),
            "denied".to_owned(),
        );
        assert_eq!(
            log.visible_groups(IssueFilter::All, ""),
            vec![
                ("bug_center".to_owned(), vec![0]),
                ("media".to_owned(), vec![1, 3]),
                ("app".to_owned(), vec![2]),
            ]
        );
        assert_eq!(
            log.visible_groups(IssueFilter::All, "photo"),
            vec![("media".to_owned(), vec![1])]
        );
        log.set_state(1, IssueState::Fixed, None);
        assert_eq!(
            log.visible_groups(IssueFilter::New, ""),
            vec![
                ("bug_center".to_owned(), vec![0]),
                ("app".to_owned(), vec![2]),
                ("media".to_owned(), vec![3]),
            ]
        );
        // The header labels: a derived area in the shell
        // locale, the crash group in its crash word, and a
        // subsystem as itself.
        let en = ConnectStrings::for_locale(Locale::En);
        let id = ConnectStrings::for_locale(Locale::Id);
        assert_eq!(bug_group_label("media", Locale::En, &en), "Media");
        assert_eq!(bug_group_label("messagesend", Locale::Id, &id), "Mengirim pesan");
        assert_eq!(bug_group_label("crash", Locale::En, &en), "App crash");
        assert_eq!(bug_group_label("crash", Locale::Id, &id), "Crash aplikasi");
        assert_eq!(bug_group_label("bug_center", Locale::En, &en), "bug_center");
    }

    #[test]
    fn severity_chip_ink_steps_to_legible_in_light() {
        let light = Theme::light();
        // Critical stands solid, low stays neutral, the
        // egui chip in both schemes.
        assert_eq!(
            severity_chip_colors(light, Severity::Critical),
            (light.colors.danger, light.colors.on_danger)
        );
        assert_eq!(
            severity_chip_colors(light, Severity::Low),
            (light.colors.bg_search, light.colors.text_secondary)
        );
        // The raw warning and danger tones are illegible
        // on their light tints, so their inks step toward
        // the primary text instead of painting raw.
        let (_, medium_ink) = severity_chip_colors(light, Severity::Medium);
        assert_ne!(medium_ink, light.colors.warning);
        let (_, high_ink) = severity_chip_colors(light, Severity::High);
        assert_ne!(high_ink, light.colors.danger);
    }

    #[test]
    fn bug_bundle_actions_rest_over_an_empty_visible_set() {
        // No entries at all: nothing stands enabled, so an
        // empty bundle is never copied, exported or cleared.
        assert_eq!(
            bug_bundle_actions(0, 0),
            BugBundleActions {
                report_all: false,
                copy_bundle: false,
                export_bundle: false,
                clear_all: false,
            }
        );
        // Entries stand but the filter and query hide every
        // one: the bundle actions rest (the egui rule) while
        // clear-all still stands over the real log.
        assert_eq!(
            bug_bundle_actions(3, 0),
            BugBundleActions {
                report_all: false,
                copy_bundle: false,
                export_bundle: false,
                clear_all: true,
            }
        );
        // A visible issue enables the whole set.
        assert_eq!(
            bug_bundle_actions(3, 1),
            BugBundleActions {
                report_all: true,
                copy_bundle: true,
                export_bundle: true,
                clear_all: true,
            }
        );
        // The disabled reason resolves in both locales.
        let en = ConnectStrings::for_locale(Locale::En);
        let id = ConnectStrings::for_locale(Locale::Id);
        assert_eq!(en.bug_nothing_to_report, "No visible issues to report.");
        assert_ne!(en.bug_nothing_to_report, id.bug_nothing_to_report);
        assert!(!id.bug_nothing_to_report.is_empty());
    }

    #[test]
    fn default_strings_are_the_source_locale() {
        let strings = ConnectStrings::for_locale(Locale::En);
        assert_eq!(strings.title, "Scan to log in");
        assert_eq!(strings.link_with_number, "Log in with phone number");
        assert_eq!(strings.passkey_title, "Passkey verification");
        assert_eq!(strings.bug_center, "Bug center");
        assert!(!strings.disclaimer.is_empty());
    }

    #[test]
    fn indonesian_strings_cover_the_connect_surface() {
        let en = ConnectStrings::for_locale(Locale::En);
        let id = ConnectStrings::for_locale(Locale::Id);
        assert_ne!(en.title, id.title);
        assert_ne!(en.enter_number_first, id.enter_number_first);
        assert_ne!(en.code_expired, id.code_expired);
        assert!(!id.passkey_title.is_empty());
        assert!(!id.crash_title.is_empty());
        assert!(!id.add_account.is_empty());
    }

    #[test]
    fn catalog_fields_resolve_through_their_keys() {
        // Every field with a catalog key paints the catalog
        // value in both locales; a swapped mapping or a
        // struct copy drifting from the catalog fails here.
        let en = ConnectStrings::for_locale(Locale::En);
        let id = ConnectStrings::for_locale(Locale::Id);
        let entries = [
            ("back", "common.back", en.back, id.back),
            ("title", "connect.title", en.title, id.title),
            ("step_open_phone", "connect.step_open_phone", en.step_open_phone, id.step_open_phone),
            (
                "step_linked_devices",
                "connect.step_linked_devices",
                en.step_linked_devices,
                id.step_linked_devices,
            ),
            (
                "step_point_phone",
                "connect.step_point_phone",
                en.step_point_phone,
                id.step_point_phone,
            ),
            ("need_help", "connect.need_help", en.need_help, id.need_help),
            (
                "link_with_number",
                "connect.link_with_number",
                en.link_with_number,
                id.link_with_number,
            ),
            ("link_with_qr", "connect.link_with_qr", en.link_with_qr, id.link_with_qr),
            ("waiting_qr", "connect.waiting_qr", en.waiting_qr, id.waiting_qr),
            ("waiting_code", "connect.waiting_code", en.waiting_code, id.waiting_code),
            (
                "enter_phone_number",
                "connect.enter_phone_number",
                en.enter_phone_number,
                id.enter_phone_number,
            ),
            ("phone_subtitle", "connect.phone_subtitle", en.phone_subtitle, id.phone_subtitle),
            ("search_country", "connect.search_country", en.search_country, id.search_country),
            (
                "get_pairing_code",
                "connect.get_pairing_code",
                en.get_pairing_code,
                id.get_pairing_code,
            ),
            (
                "enter_code_on_phone",
                "connect.enter_code_on_phone",
                en.enter_code_on_phone,
                id.enter_code_on_phone,
            ),
            ("demo_title", "connect.demo_title", en.demo_title, id.demo_title),
            ("demo_body", "connect.demo_body", en.demo_body, id.demo_body),
            ("try_demo", "connect.try_demo", en.try_demo, id.try_demo),
            ("try_again", "connect.try_again", en.try_again, id.try_again),
            ("start_fresh", "connect.start_fresh", en.start_fresh, id.start_fresh),
            ("no_account", "connect.no_account", en.no_account, id.no_account),
            ("get_started", "connect.get_started", en.get_started, id.get_started),
            (
                "footer_encrypted",
                "connect.footer_encrypted",
                en.footer_encrypted,
                id.footer_encrypted,
            ),
            ("terms_privacy", "connect.terms_privacy", en.terms_privacy, id.terms_privacy),
            ("disclaimer", "connect.disclaimer", en.disclaimer, id.disclaimer),
            ("passkey_title", "connect.passkey_title", en.passkey_title, id.passkey_title),
            (
                "passkey_waiting_body",
                "connect.passkey_waiting_body",
                en.passkey_waiting_body,
                id.passkey_waiting_body,
            ),
            ("passkey_use_key", "connect.passkey_use_key", en.passkey_use_key, id.passkey_use_key),
            (
                "passkey_use_phone",
                "connect.passkey_use_phone",
                en.passkey_use_phone,
                id.passkey_use_phone,
            ),
            (
                "passkey_searching",
                "connect.passkey_searching",
                en.passkey_searching,
                id.passkey_searching,
            ),
            (
                "passkey_touch_key",
                "connect.passkey_touch_key",
                en.passkey_touch_key,
                id.passkey_touch_key,
            ),
            (
                "passkey_phone_scan",
                "connect.passkey_phone_scan",
                en.passkey_phone_scan,
                id.passkey_phone_scan,
            ),
            (
                "passkey_phone_connecting",
                "connect.passkey_phone_connecting",
                en.passkey_phone_connecting,
                id.passkey_phone_connecting,
            ),
            (
                "passkey_phone_connected",
                "connect.passkey_phone_connected",
                en.passkey_phone_connected,
                id.passkey_phone_connected,
            ),
            (
                "passkey_phone_authenticating",
                "connect.passkey_phone_authenticating",
                en.passkey_phone_authenticating,
                id.passkey_phone_authenticating,
            ),
            (
                "passkey_uv_retry",
                "connect.passkey_uv_retry",
                en.passkey_uv_retry,
                id.passkey_uv_retry,
            ),
            (
                "passkey_pin_title",
                "connect.passkey_pin_title",
                en.passkey_pin_title,
                id.passkey_pin_title,
            ),
            (
                "passkey_pin_set_title",
                "connect.passkey_pin_set_title",
                en.passkey_pin_set_title,
                id.passkey_pin_set_title,
            ),
            (
                "passkey_pin_body",
                "connect.passkey_pin_body",
                en.passkey_pin_body,
                id.passkey_pin_body,
            ),
            (
                "passkey_pin_set_body",
                "connect.passkey_pin_set_body",
                en.passkey_pin_set_body,
                id.passkey_pin_set_body,
            ),
            (
                "passkey_pin_continue",
                "connect.passkey_pin_continue",
                en.passkey_pin_continue,
                id.passkey_pin_continue,
            ),
            (
                "passkey_pin_cancel",
                "connect.passkey_pin_cancel",
                en.passkey_pin_cancel,
                id.passkey_pin_cancel,
            ),
            (
                "passkey_pin_attempts",
                "connect.passkey_pin_attempts",
                en.passkey_pin_attempts,
                id.passkey_pin_attempts,
            ),
            (
                "passkey_verifying",
                "connect.passkey_verifying",
                en.passkey_verifying,
                id.passkey_verifying,
            ),
            (
                "passkey_confirm_body",
                "connect.passkey_confirm_body",
                en.passkey_confirm_body,
                id.passkey_confirm_body,
            ),
            (
                "passkey_confirm_button",
                "connect.passkey_confirm_button",
                en.passkey_confirm_button,
                id.passkey_confirm_button,
            ),
            ("my_profile", "profile.my_title", en.my_profile, id.my_profile),
            ("manage_profiles", "account.manage_profiles", en.manage_profiles, id.manage_profiles),
            ("add_account", "account.add_account", en.add_account, id.add_account),
            ("exit_demo", "account.exit_demo", en.exit_demo, id.exit_demo),
            ("log_out", "account.log_out", en.log_out, id.log_out),
            ("quit", "account.quit", en.quit, id.quit),
            ("stored_account", "account.stored_account", en.stored_account, id.stored_account),
            (
                "status_connecting",
                "connect.status_connecting",
                en.status_connecting,
                id.status_connecting,
            ),
            (
                "status_waiting_scan",
                "connect.status_waiting_scan",
                en.status_waiting_scan,
                id.status_waiting_scan,
            ),
            (
                "status_code_ready",
                "connect.status_code_ready",
                en.status_code_ready,
                id.status_code_ready,
            ),
            (
                "status_passkey_required",
                "connect.status_passkey_required",
                en.status_passkey_required,
                id.status_passkey_required,
            ),
            (
                "status_passkey_confirm",
                "connect.status_passkey_confirm",
                en.status_passkey_confirm,
                id.status_passkey_confirm,
            ),
            ("status_linked", "connect.status_linked", en.status_linked, id.status_linked),
            (
                "status_logging_out",
                "connect.status_logging_out",
                en.status_logging_out,
                id.status_logging_out,
            ),
            (
                "status_logged_out",
                "connect.status_logged_out",
                en.status_logged_out,
                id.status_logged_out,
            ),
            ("sync_paused", "settings.sync_paused", en.sync_paused, id.sync_paused),
            ("sync_paused_sub", "settings.sync_paused_sub", en.sync_paused_sub, id.sync_paused_sub),
            (
                "connection_stopped",
                "chats.connection_stopped",
                en.connection_stopped,
                id.connection_stopped,
            ),
            ("account_banned", "chats.account_banned", en.account_banned, id.account_banned),
            ("retry", "notice.retry", en.retry, id.retry),
            ("close", "common.close", en.close, id.close),
            (
                "update_title_available",
                "about_page.dialog_title_available",
                en.update_title_available,
                id.update_title_available,
            ),
            (
                "update_title_ready",
                "about_page.dialog_title_ready",
                en.update_title_ready,
                id.update_title_ready,
            ),
            (
                "update_title_failed",
                "about_page.dialog_title_failed",
                en.update_title_failed,
                id.update_title_failed,
            ),
            (
                "update_title_up_to_date",
                "about_page.dialog_title_up_to_date",
                en.update_title_up_to_date,
                id.update_title_up_to_date,
            ),
            (
                "update_current_version",
                "about_page.dialog_current_version",
                en.update_current_version,
                id.update_current_version,
            ),
            (
                "update_new_version",
                "about_page.dialog_new_version",
                en.update_new_version,
                id.update_new_version,
            ),
            (
                "update_notes_heading",
                "about_page.dialog_notes_heading",
                en.update_notes_heading,
                id.update_notes_heading,
            ),
            ("update_later", "about_page.dialog_later", en.update_later, id.update_later),
            ("update_now", "about_page.update_now", en.update_now, id.update_now),
            (
                "update_restart_now",
                "about_page.restart_now",
                en.update_restart_now,
                id.update_restart_now,
            ),
            (
                "update_install_now",
                "about_page.install_now",
                en.update_install_now,
                id.update_install_now,
            ),
            ("update_retry", "about_page.dialog_retry", en.update_retry, id.update_retry),
            (
                "update_checking",
                "about_page.status_checking",
                en.update_checking,
                id.update_checking,
            ),
            (
                "update_available",
                "about_page.status_available",
                en.update_available,
                id.update_available,
            ),
            (
                "update_available_generic",
                "about_page.status_available_generic",
                en.update_available_generic,
                id.update_available_generic,
            ),
            (
                "update_downloading",
                "about_page.dialog_downloading",
                en.update_downloading,
                id.update_downloading,
            ),
            (
                "update_downloading_unknown",
                "about_page.dialog_downloading_unknown",
                en.update_downloading_unknown,
                id.update_downloading_unknown,
            ),
            (
                "update_ready_body",
                "about_page.dialog_ready_body",
                en.update_ready_body,
                id.update_ready_body,
            ),
            (
                "update_ready_body_installer",
                "about_page.dialog_ready_body_installer",
                en.update_ready_body_installer,
                id.update_ready_body_installer,
            ),
            (
                "update_status_ready",
                "about_page.status_ready",
                en.update_status_ready,
                id.update_status_ready,
            ),
            (
                "update_status_ready_installer",
                "about_page.status_ready_installer",
                en.update_status_ready_installer,
                id.update_status_ready_installer,
            ),
            (
                "update_up_to_date",
                "about_page.status_up_to_date",
                en.update_up_to_date,
                id.update_up_to_date,
            ),
            (
                "update_system_package_body",
                "about_page.system_package_body",
                en.update_system_package_body,
                id.update_system_package_body,
            ),
            (
                "update_release_page",
                "about_page.release_page",
                en.update_release_page,
                id.update_release_page,
            ),
            ("crash_title", "bug_center.crash", en.crash_title, id.crash_title),
            ("report", "error.report", en.report, id.report),
            ("copy_details", "error.copy_details", en.copy_details, id.copy_details),
            ("bug_center", "nav.bug_center", en.bug_center, id.bug_center),
            ("bug_search_hint", "bug_center.search_hint", en.bug_search_hint, id.bug_search_hint),
            ("bug_empty", "bug_center.empty", en.bug_empty, id.bug_empty),
            (
                "bug_empty_caption",
                "bug_center.empty_caption",
                en.bug_empty_caption,
                id.bug_empty_caption,
            ),
            ("bug_no_matches", "bug_center.no_matches", en.bug_no_matches, id.bug_no_matches),
            ("bug_report_all", "bug_center.report_all", en.bug_report_all, id.bug_report_all),
            ("bug_copy_bundle", "bug_center.copy_bundle", en.bug_copy_bundle, id.bug_copy_bundle),
            (
                "bug_export_bundle",
                "bug_center.export_bundle",
                en.bug_export_bundle,
                id.bug_export_bundle,
            ),
            ("bug_clear_all", "bug_center.clear_all", en.bug_clear_all, id.bug_clear_all),
            (
                "bug_nothing_to_report",
                "bug_center.nothing_to_report",
                en.bug_nothing_to_report,
                id.bug_nothing_to_report,
            ),
            (
                "bug_privacy_note",
                "bug_center.privacy_note",
                en.bug_privacy_note,
                id.bug_privacy_note,
            ),
            ("bug_crash", "bug_center.crash", en.bug_crash, id.bug_crash),
            ("bug_last", "bug_center.last", en.bug_last, id.bug_last),
            ("bug_details", "bug_center.details", en.bug_details, id.bug_details),
            (
                "bug_hide_details",
                "bug_center.hide_details",
                en.bug_hide_details,
                id.bug_hide_details,
            ),
            ("bug_mark_seen", "bug_center.mark_seen", en.bug_mark_seen, id.bug_mark_seen),
            (
                "bug_mark_reported",
                "bug_center.mark_reported",
                en.bug_mark_reported,
                id.bug_mark_reported,
            ),
            ("bug_mark_fixed", "bug_center.mark_fixed", en.bug_mark_fixed, id.bug_mark_fixed),
            ("bug_reopen", "bug_center.reopen", en.bug_reopen, id.bug_reopen),
            ("bug_filter_all", "bug_center.filter_all", en.bug_filter_all, id.bug_filter_all),
            ("bug_filter_new", "bug_center.state_new", en.bug_filter_new, id.bug_filter_new),
            ("bug_filter_seen", "bug_center.state_seen", en.bug_filter_seen, id.bug_filter_seen),
            (
                "bug_filter_reported",
                "bug_center.state_reported",
                en.bug_filter_reported,
                id.bug_filter_reported,
            ),
            (
                "bug_filter_fixed",
                "bug_center.state_fixed",
                en.bug_filter_fixed,
                id.bug_filter_fixed,
            ),
            ("bug_fixed_in", "bug_center.fixed_in", en.bug_fixed_in, id.bug_fixed_in),
            (
                "bug_severity_low",
                "bug_center.severity_low",
                en.bug_severity_low,
                id.bug_severity_low,
            ),
            (
                "bug_severity_medium",
                "bug_center.severity_medium",
                en.bug_severity_medium,
                id.bug_severity_medium,
            ),
            (
                "bug_severity_high",
                "bug_center.severity_high",
                en.bug_severity_high,
                id.bug_severity_high,
            ),
            (
                "bug_severity_critical",
                "bug_center.severity_critical",
                en.bug_severity_critical,
                id.bug_severity_critical,
            ),
            ("bug_summary", "bug_center.summary", en.bug_summary, id.bug_summary),
            ("bug_report_bug", "bug_center.report_bug", en.bug_report_bug, id.bug_report_bug),
            ("bug_show_all", "bug_center.show_all", en.bug_show_all, id.bug_show_all),
            (
                "bug_no_match_caption",
                "chats.no_match_caption",
                en.bug_no_match_caption,
                id.bug_no_match_caption,
            ),
            ("bug_search_clear", "search.clear", en.bug_search_clear, id.bug_search_clear),
            (
                "bug_copy_markdown",
                "bug_center.copy_markdown",
                en.bug_copy_markdown,
                id.bug_copy_markdown,
            ),
            ("bug_fingerprint", "bug_center.fingerprint", en.bug_fingerprint, id.bug_fingerprint),
            (
                "bug_change_severity",
                "bug_center.change_severity",
                en.bug_change_severity,
                id.bug_change_severity,
            ),
            (
                "bug_severity_action",
                "bug_center.severity_action",
                en.bug_severity_action,
                id.bug_severity_action,
            ),
            (
                "enter_number_first",
                "connect.enter_number_first",
                en.enter_number_first,
                id.enter_number_first,
            ),
            ("code_expired", "connect.code_expired", en.code_expired, id.code_expired),
        ];
        let mut checked = 0;
        for (field, key, en_value, id_value) in entries {
            checked += 1;
            // `try_t` first: comparing against `t` alone
            // cannot catch a key that lives in a module table
            // instead of the central catalog, because both
            // sides would be the raw key itself.
            assert_eq!(
                i18n::try_t(key, Locale::En),
                Some(en_value),
                "{field} {key} does not resolve in the central catalog"
            );
            assert_eq!(
                i18n::try_t(key, Locale::Id),
                Some(id_value),
                "{field} {key} does not resolve in the central catalog"
            );
            assert_ne!(en_value, key, "{field} resolves to itself");
            assert_ne!(id_value, key, "{field} resolves to itself");
        }
        // The count is pinned so a catalog field added to
        // the struct without a mapping row fails here
        // instead of standing outside the guard.
        assert_eq!(checked, 134, "catalog field mapping rows");
    }
}
