//! Notice UI: the shared open-a-URL helper (cross-platform
//! via the `open` crate; falls back to copying the URL + a note),
//! the shared Copy details / Report actions the form-inline
//! error surfaces offer, and the one notice system.
//!
//! The notice system draws every notice (Busy, Error, Info) in
//! a single geometry, a compact popup-frame snackbar centered
//! at the bottom of the window, clear of the composer, sized to
//! its message up to a capped width: the WA Web snackbar
//! anatomy, never a full-width bar across the top. A transient notice
//! dismisses itself when its TTL elapses (see
//! [`crate::state::Notice::ttl`]); an Error notice shows its
//! actual message in the banner itself, with a Retry action when
//! the failed operation carries one. There is no crash banner
//! and no crash details modal, the native behaviour:
//! a crash is recorded to disk by the panic hook
//! (`core::crash`), and the bug center (`crate::bug_center`)
//! is the sole surface that lists the pending report on the
//! next start. The banner pass below is its hook: it records
//! every Error notice once and reads the pending crash report
//! off disk once into the center's log.
//!
//! Form-inline error surfaces (label editor, channel create,
//! update check, order details) still offer the shared
//! Copy details / Report actions through
//! [`App::draw_error_actions`]; those surfaces are outside
//! the banner scope.

use crate::state::{App, Notice, NoticeKind};
use crate::theme::{context_menu_fill_rgb, rgb, SP_2, SP_2_5, SP_3, TEXT_BODY2};
use eframe::egui::{self, RichText, Vec2};

/// The snackbar's widest card: long messages wrap inside this
/// cap instead of stretching across the window.
const NOTICE_MAX_W: f32 = 520.0;
/// The snackbar never comes closer than this to a window edge.
const NOTICE_EDGE: f32 = 16.0;
/// The snackbar's lift from the window bottom on the main
/// screens: clear of the composer row and the portrait bottom
/// bar, the WA Web snackbar's seat above the composer.
const NOTICE_BOTTOM: f32 = 84.0;
/// The same lift on the connect screen, which has no composer.
const NOTICE_BOTTOM_CONNECT: f32 = 24.0;
/// The message type size, the WDS Body2 step.
const NOTICE_TEXT: f32 = TEXT_BODY2;

/// The snackbar card's width for one notice: the measured
/// message plus its chrome (padding, the leading glyph or
/// spinner, the one action, the close button), capped at
/// [`NOTICE_MAX_W`] and at the window width minus both edges,
/// so a short notice is a short card and a long one wraps in
/// a neat column instead of spanning the window.
fn notice_card_width(area_w: f32, text_w: f32, chrome_w: f32) -> f32 {
    let cap = NOTICE_MAX_W.min((area_w - 2.0 * NOTICE_EDGE).max(0.0));
    (text_w + chrome_w).min(cap)
}

/// Whether a URL may go to the system browser opener. Every
/// caller builds an https link in code (issue forms, the
/// release page), so anything else is a bug or tampered data
/// and must not reach the OS handler, where another scheme
/// could invoke a local application. Whitespace, control
/// characters and backslashes are refused for the same
/// parser-disagreement reason the fetch validators refuse
/// them.
fn browser_url_allowed(url: &str) -> bool {
    url.starts_with("https://")
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
}

/// Opens `url` in the system browser. On failure, copies the URL to
/// the clipboard and sets a notice telling the user what happened.
pub(crate) fn open_or_copy(app: &mut App, ui: &egui::Ui, url: &str) {
    open_or_copy_with(app, ui, url, |url: &str| open::that(url));
}

/// [`open_or_copy`] for callers that hold the egui context but
/// no `Ui` (a dialog applying its action flags after its draw
/// closures have closed).
pub(crate) fn open_or_copy_ctx(app: &mut App, ctx: &egui::Context, url: &str) {
    if !browser_url_allowed(url) || open::that(url).is_err() {
        ctx.copy_text(url.to_owned());
        app.shell.notice = Some(Notice::info(crate::i18n::t("notice.link_copied")));
    }
}

/// [`open_or_copy`] with the system opener injected, so the
/// fallback is exercisable in tests that have no browser.
fn open_or_copy_with(
    app: &mut App,
    ui: &egui::Ui,
    url: &str,
    opener: impl Fn(&str) -> std::io::Result<()>,
) {
    if !browser_url_allowed(url) || opener(url).is_err() {
        ui.ctx().copy_text(url.to_owned());
        app.shell.notice = Some(Notice::info(crate::i18n::t("notice.link_copied")));
    }
}

/// The two-action row itself, without side effects: surfaces
/// drawn inside closures that cannot touch `App` render this
/// row, collect the two flags, and apply them afterwards with
/// the same copy/open calls [`App::draw_error_actions`] uses.
/// Returns `(copy_clicked, report_clicked)`.
pub(crate) fn error_action_row(ui: &mut egui::Ui, t: core::theme::Tokens) -> (bool, bool) {
    let mut copy = false;
    let mut report = false;
    ui.horizontal(|ui| {
        if crate::widgets::text_action(ui, t, &crate::i18n::t("error.copy_details"), t.accent, 12.0)
        {
            copy = true;
        }
        ui.add_space(SP_2_5);
        if crate::widgets::text_action(ui, t, &crate::i18n::t("error.report"), t.accent, 12.0) {
            report = true;
        }
    });
    (copy, report)
}

impl App {
    /// Whether the "copied" confirmation is still fresh
    /// enough to show next to an error surface's actions.
    pub(crate) fn error_copied_fresh(&self) -> bool {
        matches!(self.shell.error_copied_at, Some(at) if at.elapsed() < std::time::Duration::from_secs(4))
    }

    /// The shared auditable-error affordance: the two actions
    /// every error surface offers, rendered the same way
    /// everywhere. Copy puts the composed report on the
    /// clipboard and confirms inline, next to the actions, so
    /// the error itself stays on screen and can still be
    /// reported afterwards; Report opens the prefilled GitHub
    /// issue in the browser (through the shared open-or-copy
    /// helper) and sends nothing by itself.
    pub(crate) fn draw_error_actions(
        &mut self,
        ui: &mut egui::Ui,
        message: &str,
        source: Option<&str>,
        context: &str,
    ) {
        let report = self.error_report_for(message, source, context);
        let t = self.tokens();
        let (copy, report_it) = error_action_row(ui, t);
        if self.error_copied_fresh() {
            ui.label(
                RichText::new(crate::i18n::t("error.copied"))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
        }
        if copy {
            ui.ctx().copy_text(report.to_text());
            self.shell.error_copied_at = Some(std::time::Instant::now());
        }
        if report_it {
            let url = report.issue_url();
            open_or_copy(self, ui, &url);
        }
    }

    /// Banners on the main screens, drawn as overlays above the
    /// screen: the standing notice (any kind) is the one
    /// snackbar card, compact and bottom-centered, whatever
    /// screen raised it.
    pub(crate) fn draw_banners(&mut self, root: &mut egui::Ui) {
        self.draw_banners_impl(root, false);
    }

    /// The connect screen's banner pass. One difference from
    /// the main screens, from the owner's v0.3.0 report: a
    /// notice that only repeats the failed start's reason is
    /// not painted here, because the failed-start panel inside
    /// the card already shows that text in flow.
    pub(crate) fn draw_banners_on_connect(&mut self, root: &mut egui::Ui) {
        self.draw_banners_impl(root, true);
    }

    fn draw_banners_impl(&mut self, root: &mut egui::Ui, on_connect: bool) {
        let area = root.max_rect();
        // Transient notices dismiss themselves: an Info or
        // Error notice whose TTL has elapsed is cleared here
        // instead of being painted again, and while one is
        // standing the frame schedules its own repaint for the
        // moment the TTL runs out, so the dismissal lands even
        // when nothing else is animating.
        if let Some(notice) = &self.shell.notice {
            let now = std::time::Instant::now();
            if notice.is_expired_at(now) {
                self.shell.notice = None;
            } else if let Some(ttl) = notice.ttl() {
                let remaining = ttl.saturating_sub(now.duration_since(notice.created_at));
                root.ctx().request_repaint_after(remaining);
            }
        }
        // The bug center's log: every standing Error notice
        // is recorded once (deduped by its creation instant),
        // and the pending crash report from a previous run is
        // read off disk once, so both survive the banner's own
        // TTL instead of vanishing with it. Only the notice's
        // text, kind and creation instant are read here.
        let standing = self.shell.notice.clone();
        if let Some(notice) = &standing {
            if notice.kind == NoticeKind::Error {
                self.shell.bug_log.log_error(notice);
            }
        }
        self.shell.bug_log.load_crash_once();
        let notice = self.shell.notice.clone().filter(|notice| {
            !notice.text.trim().is_empty()
                && !(on_connect && self.session.live_start_error.as_deref() == self.notice_str())
        });
        // The snackbar morphs out instead of vanishing: the
        // last notice is kept in temp data while its exit
        // spring runs (dismissal and TTL expiry both land
        // here), and a replacement notice morphs the card
        // width from the previous card instead of jumping.
        let keep_id = egui::Id::unique("notice_banner_last");
        let bottom = if on_connect { NOTICE_BOTTOM_CONNECT } else { NOTICE_BOTTOM };
        match &notice {
            Some(notice) => {
                root.ctx().data_mut(|d| d.insert_temp(keep_id, Some(notice.clone())));
                let _ = self.draw_notice_strip(root, notice, area.width(), bottom, true);
            }
            None => {
                let kept = root
                    .ctx()
                    .data_mut(|d| d.get_temp_mut_or_default::<Option<Notice>>(keep_id).clone());
                if let Some(kept) = kept {
                    if self.draw_notice_strip(root, &kept, area.width(), bottom, false).is_none() {
                        root.ctx().data_mut(|d| d.insert_temp(keep_id, Option::<Notice>::None));
                    }
                } else {
                    // Keep the phase machine's bookkeeping
                    // current while no card stands.
                    let _ = crate::anim::popup_phase(root.ctx(), "notice_banner", false);
                }
            }
        }
    }

    /// The standing notice, drawn as the one snackbar card:
    /// compact, bottom-centered, sized to its message (see
    /// [`notice_card_width`]) through the shared popup frame.
    /// Applies its own actions when the frame closes: Retry runs
    /// the notice's action, the close button dismisses the
    /// notice. There is no Copy details / Report pair on the
    /// card: the native snackbar carries at most one action
    /// . Returns the height it painted at, or None while
    /// its popup phase is fully closed.
    fn draw_notice_strip(
        &mut self,
        root: &mut egui::Ui,
        notice: &Notice,
        area_w: f32,
        bottom: f32,
        live: bool,
    ) -> Option<f32> {
        let t = self.tokens();
        let banner_p = crate::anim::popup_phase(root.ctx(), "notice_banner", live)?;
        let slide = (1.0 - banner_p) * 10.0;
        // Measure the message and the action so the card hugs
        // its content: padding 16 a side, the leading glyph or
        // spinner slot, the action, the close button.
        let measure = |text: &str| {
            root.ctx().fonts_mut(|f| {
                f.layout_no_wrap(
                    text.to_owned(),
                    egui::FontId::proportional(NOTICE_TEXT),
                    rgb(t.text_primary),
                )
                .size()
                .x
            })
        };
        let mut chrome = 32.0;
        if notice.kind != NoticeKind::Info {
            chrome += 20.0 + SP_3;
        }
        if notice.action.is_some() {
            chrome += SP_3 + measure(&crate::i18n::t("notice.retry")) + 16.0;
        }
        if notice.kind != NoticeKind::Info {
            chrome += SP_2 + 28.0;
        }
        // The card width morphs between notices on the snappy
        // spring instead of jumping to the new message's
        // measure; the first card seeds at its own width.
        let card_w = crate::anim::scalar(
            root,
            "notice_card_w",
            notice_card_width(area_w, measure(&notice.text), chrome),
            (crate::motion::dur::FADE / 1000.0) as f32,
        );
        let mut flags = (false, false);
        let mut strip_h = 0.0;
        egui::Area::new(egui::Id::unique("notice_strip"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -(bottom - slide)))
            .order(egui::Order::Foreground)
            .show(root.ctx(), |ui| {
                if banner_p < 0.999 {
                    ui.set_opacity(banner_p);
                }
                // The elevated floating fill (the context menu's
                // measured rung), not the rail tone: the card
                // floats over the chat ground and must separate
                // from it at a glance in both schemes.
                let frame = crate::theme::popup_frame(t)
                    .fill(crate::theme::context_menu_fill(t))
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_width(card_w - 32.0);
                        flags = self.notice_strip_content(ui, notice);
                    });
                strip_h = frame.response.rect.height();
            });
        // While the exit morph runs the card is inert: its
        // actions must not fire a second time.
        let (dismiss, retry) = if live { flags } else { (false, false) };
        if retry {
            // The notice's one action, applied here where the
            // whole app is reachable: a resend re-dispatches the
            // failed echo's send, and the notice clears only
            // when the resend actually went out (a refused
            // resend keeps the failure, and its Retry, on
            // screen).
            if let Some(crate::state::NoticeAction::ResendFailedMessage(id)) = notice.action {
                if self.resend_failed_message(id) {
                    self.shell.notice = None;
                }
            }
        }
        if dismiss {
            self.shell.notice = None;
        }
        Some(strip_h)
    }

    /// The card's content, the one notice anatomy for every
    /// kind: one row, the leading glyph or spinner, the message
    /// itself wrapping in the primary ink, then the notice's
    /// one action and the close button beside it. No headline
    /// above the message: the message says what happened, and
    /// an Error is marked by its danger glyph alone, the WA
    /// Web snackbar's plain voice. Dismissal: an Error or Busy
    /// notice keeps the close button; an Info notice carries
    /// none, it dismisses itself when its TTL elapses, like the
    /// native snackbar. Returns `(dismiss, retry)` for the
    /// caller to apply.
    fn notice_strip_content(&self, ui: &mut egui::Ui, notice: &Notice) -> (bool, bool) {
        let t = self.tokens();
        let mut dismiss = false;
        let mut retry = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            notice_strip_glyph(ui, t, notice.kind);
            // The message takes the row's remaining width, so
            // the action and close stay beside it, never
            // stranded at a far edge.
            let retry_w = if notice.action.is_some() {
                SP_3 + 16.0
                    + ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(
                            crate::i18n::t("notice.retry"),
                            crate::theme::medium(NOTICE_TEXT),
                            rgb(t.accent),
                        )
                        .size()
                        .x
                    })
            } else {
                0.0
            };
            let trailing =
                retry_w + (if notice.kind != NoticeKind::Info { SP_2 + 28.0 } else { 0.0 });
            let text_w = (ui.available_width() - trailing).max(0.0);
            ui.scope(|ui| {
                ui.set_width(text_w);
                // The alert role is what lets a screen reader
                // announce the snackbar when it appears; a
                // plain painted label is silent to it.
                let label = notice.text.clone();
                ui.add(
                    egui::Label::new(
                        RichText::new(&notice.text).size(NOTICE_TEXT).color(rgb(t.text_primary)),
                    )
                    .wrap(),
                )
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Alert, true, label.clone()));
            });
            if notice.action.is_some() {
                ui.add_space(SP_3);
                // The shared text action: a real hit area,
                // hover wash and focus ring, where a bare
                // clickable label gave none of the three.
                if crate::widgets::text_action(
                    ui,
                    t,
                    &crate::i18n::t("notice.retry"),
                    // The accent stepped to AA on the
                    // card's own fill and on the hover
                    // wash behind it: the raw light
                    // accent on the white card is
                    // 3.0:1 at this size.
                    core::theme::contrast_stepped(
                        core::theme::contrast_stepped(
                            t.accent,
                            context_menu_fill_rgb(t),
                            t.text_primary,
                        ),
                        t.bg_search,
                        t.text_primary,
                    ),
                    NOTICE_TEXT,
                ) {
                    retry = true;
                }
            }
            if notice.kind != NoticeKind::Info {
                ui.add_space(SP_2);
                // Nudge the button up so its disc centers on
                // the message's first line, not below it.
                ui.vertical(|ui| {
                    ui.add_space(-4.0);
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        dismiss = true;
                    }
                });
            }
        });
        (dismiss, retry)
    }
}

/// The notice strip's leading glyph: a spinner for Busy, the
/// danger info mark for Error, nothing for Info.
fn notice_strip_glyph(ui: &mut egui::Ui, t: core::theme::Tokens, kind: NoticeKind) {
    match kind {
        NoticeKind::Busy => {
            // The spinner rides in a fixed slot aligned
            // with the message's first line.
            ui.allocate_ui_with_layout(
                Vec2::new(20.0, 20.0),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| crate::widgets::spinner(ui, 16.0),
            );
            ui.add_space(SP_3);
        }
        NoticeKind::Error => {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), egui::Sense::hover());
            crate::icons::draw(
                ui.painter(),
                crate::icons::Icon::Info,
                rect.center(),
                20.0,
                rgb(t.danger),
                rgb(t.bg_app),
            );
            ui.add_space(SP_3);
        }
        NoticeKind::Info => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;
    use eframe::egui::Pos2;

    const URL: &str = "https://example.invalid/whatNext-test-link";

    fn demo_app(ctx: &egui::Context) -> App {
        let mut app = App::new(Args::from_env(), ctx);
        // App::new may have attempted a real live start against
        // this machine's data dir (and left its failure notice
        // behind when that start refused); the test owns the
        // state from here and wants a clean demo shell.
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        app
    }

    fn no_browser(_: &str) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no opener in the test rig"))
    }

    fn browser(_: &str) -> std::io::Result<()> {
        Ok(())
    }

    fn run(
        app: &mut App,
        ctx: &egui::Context,
        opener: fn(&str) -> std::io::Result<()>,
    ) -> egui::FullOutput {
        ctx.begin_pass(egui::RawInput::default());
        egui::Area::new(egui::Id::unique("open-or-copy-test")).show(ctx, |ui| {
            open_or_copy_with(app, ui, URL, opener);
        });
        let mut out = ctx.end_pass();
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    fn copied_texts(out: &egui::FullOutput) -> Vec<&str> {
        out.platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_plain_https_urls_reach_the_browser_opener() {
        assert!(browser_url_allowed("https://github.com/t3z4/whatNext/issues/new"));
        assert!(!browser_url_allowed("http://github.com/t3z4/whatNext"));
        assert!(!browser_url_allowed("file:///etc/passwd"));
        assert!(!browser_url_allowed("whatNext://chat/123"));
        assert!(!browser_url_allowed("https://github.com\\@evil.example/"));
        assert!(!browser_url_allowed("https://github.com/a b"));
        assert!(!browser_url_allowed(""));
    }

    /// The About page's Report a bug action reaches the browser
    /// through open_or_copy: when the opener fails, the exact URL
    /// must land on the clipboard and the user must be told.
    #[test]
    fn a_failed_open_copies_the_url_and_says_so() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let out = run(&mut app, &ctx, no_browser);
        assert_eq!(copied_texts(&out), [URL], "the link lands on the clipboard instead");
        assert_eq!(
            app.notice_str(),
            Some("Could not open a browser, the link was copied to your clipboard.")
        );
    }

    fn draw_banners_frame(app: &mut App, ctx: &egui::Context) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("notice_banner_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_banners(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn shown_texts(out: &egui::FullOutput) -> Vec<&str> {
        fn collect<'a>(shape: &'a egui::Shape, into: &mut Vec<&'a str>) {
            match shape {
                egui::Shape::Text(text) => into.push(text.galley.text()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, into);
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            collect(&clipped.shape, &mut texts);
        }
        texts
    }

    /// The Error strip shows its message and offers no Copy
    /// details / Report pair: the native snackbar carries at
    /// most one action, and there is no native report-to-GitHub
    /// affordance . RED on the old strip, which rendered
    /// both actions under the message.
    #[test]
    fn an_error_notice_shows_no_copy_or_report_action() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(Notice::error("Could not save the pasted image: disk full."));
        // Two frames: the first advances the strip's popup
        // phase from its opening progress, the second paints
        // it settled, so the text shapes are really there.
        draw_banners_frame(&mut app, &ctx);
        let out = draw_banners_frame(&mut app, &ctx);
        let texts = shown_texts(&out);
        assert_eq!(
            app.notice_str(),
            Some("Could not save the pasted image: disk full."),
            "the notice itself survives the banner pass"
        );
        assert!(
            texts.iter().any(|t| t.contains("Could not save the pasted image")),
            "the message is shown in the banner itself: {texts:?}"
        );
        assert!(
            !texts.contains(&"Something went wrong"),
            "no red headline above the message: {texts:?}"
        );
        assert!(!texts.contains(&"Copy error details"), "{texts:?}");
        assert!(!texts.contains(&"Report"), "{texts:?}");
    }

    /// A transient Info notice whose TTL has elapsed is gone
    /// after the banner pass: the auto-dismiss the native
    /// snackbar has, without any click.
    #[test]
    fn an_expired_info_notice_dismisses_itself_in_the_banner_pass() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut notice = Notice::info("Link copied.");
        notice.created_at = std::time::Instant::now()
            - (crate::state::NOTICE_INFO_TTL + std::time::Duration::from_secs(1));
        app.shell.notice = Some(notice);
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.shell.notice, None, "the expired notice cleared itself");
    }

    /// A fresh Info notice survives the banner pass, and a
    /// Busy notice survives however old it is.
    #[test]
    fn fresh_and_busy_notices_survive_the_banner_pass() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(Notice::info("Link copied."));
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.notice_str(), Some("Link copied."));
        let mut busy = Notice::busy("Sending...");
        busy.created_at = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        app.shell.notice = Some(busy);
        draw_banners_frame(&mut app, &ctx);
        assert_eq!(app.notice_str(), Some("Sending..."));
    }

    /// A notice with no text paints no empty card: the
    /// banner pass leaves it standing (its raiser owns it)
    /// but shows nothing for it.
    #[test]
    fn an_empty_notice_paints_no_card() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.notice = Some(Notice::info("  "));
        draw_banners_frame(&mut app, &ctx);
        let out = draw_banners_frame(&mut app, &ctx);
        assert!(shown_texts(&out).iter().all(|t| t.trim().is_empty()), "{:?}", shown_texts(&out));
    }

    /// When the opener succeeds, nothing is copied and no
    /// notice appears: the browser has the link.
    #[test]
    fn a_successful_open_leaves_clipboard_and_notice_alone() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let out = run(&mut app, &ctx, browser);
        assert!(copied_texts(&out).is_empty());
        assert_eq!(app.shell.notice, None);
    }

    /// The snackbar hugs a short message, caps a long one at
    /// the neat column width, and never crosses a narrow
    /// window's edges: the three widths the old full-width
    /// bar got wrong.
    #[test]
    fn the_snackbar_width_hugs_caps_and_fits() {
        assert_eq!(notice_card_width(1440.0, 120.0, 92.0), 212.0, "short hugs");
        assert_eq!(notice_card_width(1440.0, 900.0, 92.0), NOTICE_MAX_W, "long caps");
        assert_eq!(notice_card_width(360.0, 900.0, 92.0), 328.0, "narrow fits edges");
        assert_eq!(notice_card_width(20.0, 900.0, 92.0), 0.0, "degenerate stays safe");
    }
}
