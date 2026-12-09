//! Connect flow, in the WA Web link page's shell (the shell's
//! painters live in `connect_shell`), and the account
//! switcher popup anchored to the rail avatar.
//! The QR area is gated by
//! [`crate::live::ConnectQr`]: only a current server-issued
//! payload is ever painted as a code; every other state (demo,
//! connecting, failed start, down session) renders words. The
//! demo pairing code is a deterministic placeholder.

use crate::icons::{draw as draw_icon, Icon};
use crate::state::{App, Notice, PairMode, Screen};
use crate::theme::{rgb, SP_1_5, SP_2, SP_2_5, SP_3, SP_4, SP_4_5, SP_6, SP_HALF};
use crate::tokens;
use core::theme::Tokens;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, RichText, Sense, Stroke, Vec2,
};

/// The QR slot's edge: a square that holds the plate, its 10pt
/// margin, the quiet zone, and the code (see `qr_layout`).
pub(crate) const QR_SLOT: f32 = 264.0;
/// The pairing form's width: the country selector, the number
/// field, and the picker all span exactly it (the shell's
/// form width, one source for both modules).
pub(crate) const FIELD_W: f32 = crate::connect_shell::FORM_W;

impl App {
    /// Full-window connect screen: the WA Web link page's
    /// shell (see `connect_shell`): the brand row over the
    /// cream wash, one white card holding the link flow, the
    /// footer lines under the card. The shell is light in both
    /// app themes (WA Web serves this page light), so the
    /// frame's visuals are set to the native light set here;
    /// the shell reapplies the app visuals next frame.
    ///
    /// A logged-out device returns to the plain login page:
    /// a fresh link starts here on its own, the way a first
    /// run does, instead of parking on a "Link again" panel
    /// (P6-02). The guard fires once per logout: a started
    /// session clears the flag, and a failed start parks the
    /// error, so neither path can loop.
    ///
    /// The screen is a gate, not a place with an exit: while
    /// no session is linked there is no cancel, skip or back
    /// on it (the screen-switching chords are gated in
    /// `shortcuts.rs` as well), because native has no way into
    /// the chats before connecting. The one top-right action,
    /// Back, exists only while a linked session views its
    /// connection state here through the account menu's
    /// Connection row; leaving a status view is not a pairing
    /// bypass. Demo and QA reach their seeded states through
    /// the CLI entry points (`--demo`, `--live
    /// --fake-backend`), never through this screen.
    fn connect_palette(&self) -> crate::connect_shell::Palette {
        let dark = self.shell.theme_choice.resolve(true) == core::theme::ThemeId::Dark;
        crate::connect_shell::palette(dark)
    }

    pub(crate) fn draw_connect(&mut self, root: &mut egui::Ui) {
        if self.session.logged_out
            && self.session.live_mode
            && self.session.live.is_none()
            && self.session.live_start_error.is_none()
        {
            let fake = self.session.live_fake;
            let ctx = root.ctx().clone();
            self.start_live(&ctx, fake, false);
        }
        let pal = self.connect_palette();
        let t = if pal.dark { Tokens::native_dark() } else { Tokens::native_light() };
        crate::theme::apply_visuals(root.ctx(), t);
        let frame_ctx = root.ctx().clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(pal.wash))).show(
            root,
            |ui| {
                let area = ui.max_rect();
                let bar = egui::Rect::from_min_size(area.min, Vec2::new(area.width(), 64.0));
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                bar_ui.add_space(28.0);
                crate::connect_shell::brand_row(&mut bar_ui, pal);
                if self.stepper_complete() || self.session.return_account.is_some() {
                    let mut back_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(bar)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    back_ui.add_space(28.0);
                    if crate::widgets::button(
                        &mut back_ui,
                        t,
                        &crate::i18n::t("common.back"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                    {
                        if self.session.return_account.is_some() && !self.stepper_complete() {
                            self.cancel_add_account(&frame_ctx);
                        } else {
                            self.shell.screen = Screen::Chats;
                        }
                    }
                }
                // The column's height is estimated per mode
                // only to place it on the page; the content
                // itself flows, inside a scroll area so the
                // minimum window still reaches every control.
                let body = egui::Rect::from_min_max(
                    Pos2::new(area.left(), bar.bottom()),
                    Pos2::new(area.right(), area.bottom()),
                );
                let card_w = crate::connect_shell::card_width(area.width());
                let content_h = match self.session.pair_mode {
                    PairMode::Qr if crate::connect_shell::two_column(card_w) => 580.0,
                    PairMode::Qr => 920.0,
                    PairMode::Code => 640.0,
                };
                let top_pad = ((body.height() - content_h) * 0.30).clamp(0.0, 140.0);
                let col_rect = egui::Rect::from_min_size(
                    Pos2::new(area.center().x - card_w / 2.0, body.top() + top_pad),
                    Vec2::new(card_w, body.height() - top_pad),
                );
                let mut col = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(col_rect)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                egui::ScrollArea::vertical()
                    .max_height(col_rect.height())
                    .auto_shrink([false, false])
                    .show(&mut col, |ui| self.connect_body(ui, t, pal, card_w));
            },
        );
    }

    /// The connect screen's centred column under the brand
    /// row: the white card, and the footer lines. Drawn inside
    /// the screen's scroll area: at the minimum window the
    /// column is taller than the body, and every control in it
    /// must stay reachable.
    fn connect_body(
        &mut self,
        col: &mut egui::Ui,
        t: Tokens,
        pal: crate::connect_shell::Palette,
        card_w: f32,
    ) {
        // The one card: white, the native radius, a soft
        // shadow on the wash. It holds the whole link flow;
        // nothing else on the page is a surface.
        // Narrow windows get a tighter inset so the card
        // content, the QR slot included, fits the window
        // instead of painting past its edges.
        let pad_x = if card_w < 560.0 { 20.0 } else { crate::connect_shell::CARD_PAD_X };
        let card = egui::Frame::new()
            .fill(rgb(pal.card))
            .corner_radius(egui::CornerRadius::same(crate::connect_shell::CARD_RADIUS))
            .shadow(tokens::connect::CARD_SHADOW)
            .inner_margin(Margin::symmetric(pad_x as i8, crate::connect_shell::CARD_PAD_Y as i8))
            .show(&mut *col, |ui| {
                ui.set_width(card_w - 2.0 * pad_x);
                match self.session.pair_mode {
                    PairMode::Qr => self.connect_qr_card(ui, t, pal, card_w, pad_x),
                    PairMode::Code => {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            self.connect_card_main(ui, t, pal);
                        });
                    }
                }
            });
        // The country picker anchors to the selector, and
        // the card rect is its fallback anchor, so it is
        // remembered each frame.
        self.session.connect_card_rect = Some(card.response.rect);
        col.add_space(SP_6);
        crate::connect_shell::footer(&mut *col, pal);
        // The demo entry: faded, under the footer, in the
        // page's quietest voice. It opens the full demo
        // session with no pairing; the banner there marks
        // it as demo and exits back to this screen.
        col.add_space(SP_2);
        if crate::connect_shell::demo_entry(&mut *col, pal, &crate::i18n::t("connect.try_demo"))
            .clicked()
        {
            self.enter_demo_session();
        }
    }

    /// The card's QR layout, the native page's own: heading
    /// and step list on the left, the code (or its state
    /// panel) on the right, the help link under the steps,
    /// and the mode switch at the card's bottom right. The
    /// native page carries no status line under the steps
    /// and no caption under the code, so neither does this
    /// card; the pairing-code mode carries no status line
    /// either, only a failure label when linking fails.
    /// A card too narrow for two columns stacks the same
    /// parts in one column. One state owns the whole card
    /// instead: the passkey gate (it replaces the flow until
    /// it resolves). A failed live start does not: it renders
    /// as an inline retry prompt in the QR slot, the steps
    /// staying on the card, because WA Web's failure is a
    /// retry prompt on the login card, not a panel of its own
    /// (P6-02).
    fn connect_qr_card(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
        pal: crate::connect_shell::Palette,
        card_w: f32,
        pad_x: f32,
    ) {
        if self.session.live.as_ref().and_then(|s| s.passkey.clone()).is_some() {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                self.connect_card_main(ui, t, pal);
            });
            return;
        }
        let steps = [
            crate::i18n::t("connect.step_open_phone"),
            crate::i18n::t("connect.step_linked_devices"),
            crate::i18n::t("connect.step_point_phone"),
        ];
        let complete = self.stepper_complete();
        let title = RichText::new(crate::i18n::t("connect.title"))
            .font(FontId::proportional(tokens::connect::TITLE_SIZE))
            .color(rgb(pal.ink));
        if crate::connect_shell::two_column(card_w) {
            let left_w = card_w - 2.0 * pad_x - QR_SLOT - 48.0;
            let inner_w = card_w - 2.0 * pad_x;
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, 304.0), Sense::hover());
            let left_rect = egui::Rect::from_min_size(row_rect.min, Vec2::new(left_w, 304.0));
            let mut left = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            left.label(title);
            left.add_space(26.0);
            crate::connect_shell::steps(&mut left, pal, &steps, complete);
            left.add_space(16.0);
            self.connect_help_link(&mut left, pal);
            let qr_rect = egui::Rect::from_min_size(
                Pos2::new(row_rect.left() + left_w + 48.0, row_rect.top()),
                Vec2::new(QR_SLOT, QR_SLOT + 34.0),
            );
            let mut qr_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(qr_rect)
                    .layout(egui::Layout::top_down(egui::Align::Center)),
            );
            self.connect_card_main(&mut qr_ui, t, pal);
        } else {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.label(title);
            });
            ui.add_space(22.0);
            crate::connect_shell::steps(ui, pal, &steps, complete);
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                self.connect_card_main(ui, t, pal);
            });
            ui.add_space(14.0);
            self.connect_help_link(ui, pal);
        }
        ui.add_space(24.0);
        // The switch row gets an explicit height: a
        // right-to-left layout child would otherwise claim
        // the frame's remaining height and centre the link
        // in it, ballooning the card.
        let inner_w = card_w - 2.0 * pad_x;
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, 23.0), Sense::hover());
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if crate::connect_shell::link(
            &mut row,
            pal,
            &crate::i18n::t("connect.link_with_number"),
            Some(Icon::ChevronRight),
        )
        .clicked()
        {
            self.session.pair_mode = PairMode::Code;
            self.session.country_picker_open = false;
        }
    }

    /// The native page's help link under the steps. It opens
    /// WhatsApp's help centre in the browser, the same
    /// destination the privacy settings' help row opens.
    fn connect_help_link(&mut self, ui: &mut egui::Ui, pal: crate::connect_shell::Palette) {
        let label = format!("{} \u{2197}", crate::i18n::t("connect.need_help"));
        if crate::connect_shell::link(ui, pal, &label, None).clicked() {
            let _ = open::that("https://faq.whatsapp.com");
        }
    }

    /// Whether the connect flow has actually finished: the
    /// steps are actions the user takes on their phone, which
    /// this screen cannot observe one by one, so no step is
    /// marked done while pairing is still in progress. A linked
    /// session is the one event that proves every step happened,
    /// and only then do the steps wear checks (see
    /// [`step_marks`]).
    fn stepper_complete(&self) -> bool {
        self.session.live.as_ref().is_some_and(|s| s.status.is_linked())
    }

    /// The card's main content: the QR side of the flow, or the
    /// pairing entry in code mode. Shared by the narrow card and
    /// the wide card's right pane, so both arrangements present
    /// exactly the same states.
    fn connect_card_main(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
        pal: crate::connect_shell::Palette,
    ) {
        // A passkey gate owns the card in either pair mode: the
        // server interrupted the pairing with a check the
        // QR/code content cannot answer, so that content steps
        // aside until the gate resolves (its state underneath
        // is untouched).
        if let Some(stage) = self.session.live.as_ref().and_then(|s| s.passkey.clone()) {
            crate::connect_passkey::connect_passkey_panel(self, ui, t, &stage);
            return;
        }
        match self.session.pair_mode {
            PairMode::Qr => {
                let slot = QR_SLOT.min(ui.available_width().max(0.0));
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(slot), Sense::hover());
                // The pairing gate (live.rs): a matrix is
                // painted only for the Live state, which
                // requires a pairable session holding a
                // current server-issued payload. Every other
                // state renders words in this slot, never a
                // code-shaped graphic; a failed start renders
                // its inline retry prompt here too, in the
                // slot, instead of owning the card (P6-02).
                match self.connect_qr() {
                    crate::live::ConnectQr::Live(matrix) => {
                        draw_qr_matrix(ui.painter(), rect, matrix);
                    }
                    _ => self.connect_qr_placeholder(ui, rect, t),
                }
            }
            PairMode::Code => self.connect_code_panel(ui, t, pal),
        }
    }

    /// The QR slot's non-code states (see
    /// [`crate::live::ConnectQr`]): each is plain words centered
    /// in the slot, so the eye lands on the state, not on a
    /// graphic that looks scannable but is not.
    fn connect_qr_placeholder(&mut self, ui: &mut egui::Ui, rect: egui::Rect, t: Tokens) {
        enum Slot {
            Connecting,
            Unavailable(String),
            Demo,
            StartFailed(String),
        }
        let state = match self.connect_qr() {
            crate::live::ConnectQr::Live(_) => return,
            crate::live::ConnectQr::StartFailed(message) => Slot::StartFailed(message.to_owned()),
            crate::live::ConnectQr::Connecting => Slot::Connecting,
            crate::live::ConnectQr::Unavailable(status) => Slot::Unavailable(status.label()),
            crate::live::ConnectQr::Demo => Slot::Demo,
            // Logged out never paints here: draw_connect
            // starts a fresh link the moment it sees the
            // logged-out state, so by paint time the slot is
            // Connecting (or StartFailed, when that start
            // fails). The waiting words are the fallback if
            // that start has not run yet.
            crate::live::ConnectQr::LoggedOut => Slot::Connecting,
        };
        let mut slot = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        match state {
            Slot::Connecting => {
                // The QR has not arrived: a skeleton block in
                // the slot (never a code-shaped graphic), with
                // the waiting words under it.
                let side = (rect.width() - 56.0).max(80.0);
                slot.add_space(28.0);
                let (block, _) =
                    slot.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                crate::widgets::paint_skeleton_block(slot.painter(), block, 8, t, 0);
                slot.add_space(SP_2);
                slot.label(
                    RichText::new(crate::i18n::t("connect.waiting_qr"))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_secondary)),
                );
            }
            Slot::Unavailable(label) => {
                slot.add_space(96.0);
                slot.label(
                    RichText::new(label).size(tokens::TEXT_LABEL).color(rgb(t.text_secondary)),
                );
            }
            Slot::Demo => {
                slot.add_space(84.0);
                slot.label(
                    RichText::new(crate::i18n::t("connect.demo_title"))
                        .size(tokens::connect::NOTICE_TITLE_SIZE)
                        .strong(),
                );
                slot.add_space(SP_2);
                slot.label(
                    RichText::new(crate::i18n::t("connect.demo_body"))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_secondary)),
                );
            }
            Slot::StartFailed(message) => {
                slot.add_space(28.0);
                self.connect_start_retry_prompt(&mut slot, t, &message);
            }
        }
    }

    /// The failed-live-start prompt, inline on the login card:
    /// the plain-language reason and the two ways out: retry
    /// the start, or start fresh (the stranded data is set
    /// aside; that path is destructive, so its button only
    /// parks the house confirmation). WA Web's failure is a
    /// retry prompt, not a bug-report form, so there is no
    /// error-report rig here: no Copy error details, no
    /// Report on GitHub (P6-02). Shared by the QR slot and
    /// the pairing-code panel, so both pair modes present
    /// exactly the same prompt.
    fn connect_start_retry_prompt(&mut self, ui: &mut egui::Ui, t: Tokens, message: &str) {
        ui.label(RichText::new(message).size(tokens::TEXT_LABEL).color(rgb(t.text_secondary)));
        ui.add_space(SP_2);
        ui.horizontal(|ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("connect.try_again"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                let fake = self.session.live_fake;
                self.start_live(&ctx, fake, false);
            }
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("connect.start_fresh"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                self.shell.ui_confirm = Some(crate::state::UiConfirm::StartFresh);
            }
        });
    }

    /// The pairing entry inside the connect card: first the
    /// phone field, then the eight code boxes, centered in the
    /// column like everything else on this screen.
    fn connect_code_panel(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
        pal: crate::connect_shell::Palette,
    ) {
        self.connect_code_status_label(ui, t);
        if let Some(message) = self.session.live_start_error.clone() {
            self.connect_start_retry_prompt(ui, t, &message);
        } else if self.session.pair_code_shown {
            ui.label(
                RichText::new(crate::i18n::t("connect.enter_code_on_phone"))
                    .size(tokens::connect::NOTICE_TITLE_SIZE)
                    .strong(),
            );
            ui.add_space(SP_3);
            // The tiles show a code only when a real one
            // exists: while the flow is still waiting for one,
            // the tiles stay empty, because a dotted tile reads
            // as a masked code that has already arrived.
            let live_code = self.session.live.as_ref().and_then(|s| s.pair_code.clone());
            let code: Option<String> = if self.session.live_mode {
                live_code
            } else {
                Some(pairing_code(&self.session.pair_phone))
            };
            let tiles = pair_code_tiles(code.as_deref());
            draw_pair_code_tiles(ui, t, tiles);
            // No caption under the tiles: the native panel
            // shows the code and its instruction only, with
            // no expiry countdown and no demo label. The one
            // state that still speaks is the wait for a code
            // that has not arrived, so empty tiles are never
            // left unexplained.
            let waiting_code = self.session.live_mode
                && self.session.live.as_ref().and_then(|s| s.pair_code_at).is_none();
            if waiting_code {
                ui.add_space(SP_2);
                let (bar, _) =
                    ui.allocate_exact_size(egui::vec2(240.0, 12.0), egui::Sense::hover());
                crate::widgets::paint_skeleton_bar(ui.painter(), bar, t, 0);
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("connect.waiting_code"))
                        .size(tokens::connect::WAITING_CODE_SIZE)
                        .color(rgb(t.text_faint)),
                );
            }
        } else {
            // The native page's form header: the heading and
            // its one instruction line, centred over the form.
            ui.label(
                RichText::new(crate::i18n::t("connect.enter_phone_number"))
                    .font(FontId::proportional(tokens::connect::PHONE_TITLE_SIZE))
                    .color(rgb(pal.ink)),
            );
            ui.add_space(SP_2);
            ui.label(
                RichText::new(crate::i18n::t("connect.phone_subtitle"))
                    .size(tokens::connect::SUBTITLE_SIZE)
                    .color(rgb(pal.ink_secondary)),
            );
            ui.add_space(SP_4_5);
            let country = crate::countries::by_iso(&self.session.pair_country_iso)
                .unwrap_or_else(|| crate::countries::default_country());
            // The country selector: the selected country's flag
            // and name over a chevron, in the native pill.
            // Opens the searchable country picker.
            if self.country_selector(ui, pal, country) {
                self.session.country_picker_open = !self.session.country_picker_open;
                if self.session.country_picker_open {
                    self.session.country_search.clear();
                }
            }
            ui.add_space(SP_2_5);
            // The number field: the selected dial code as a fixed
            // prefix slot inside the field, the national number
            // after it. Every edit recomposes `pair_phone`, the
            // full international number the request consumes.
            let changed = self.phone_number_field(ui, pal, country);
            if changed {
                self.session.pair_phone =
                    crate::countries::compose_number(country.dial, &self.session.pair_national);
            }
            ui.add_space(SP_4);
            // The native page's green pill, sized to its label.
            let bresp = crate::connect_shell::primary_button(
                ui,
                pal,
                &crate::i18n::t("connect.get_pairing_code"),
            );
            if bresp.clicked() {
                if self.session.pair_national.chars().any(|c| c.is_ascii_digit()) {
                    // The shown latch arms only for a code
                    // that is actually coming: a
                    // failed dispatch would otherwise strand
                    // the panel on the empty tiles with no
                    // code ever requested.
                    if self.session.live_mode {
                        if self.request_pair_code() {
                            self.session.pair_code_shown = true;
                        }
                    } else {
                        self.session.pair_code_shown = true;
                    }
                } else {
                    self.shell.notice =
                        Some(Notice::info(crate::i18n::t("connect.enter_number_first")));
                }
            }
        }
        // The way back to the QR path: the native page's
        // underlined switch link, centred under the form (and
        // under the code tiles once a code is shown).
        ui.add_space(SP_4_5);
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            if crate::connect_shell::link(
                ui,
                pal,
                &crate::i18n::t("connect.link_with_qr"),
                Some(Icon::ChevronRight),
            )
            .clicked()
            {
                self.session.pair_mode = PairMode::Qr;
                self.session.country_picker_open = false;
            }
        });
        self.draw_country_picker(ui.ctx(), t);
    }
    /// The failed-link status label above the code panel,
    /// split from `connect_code_panel`.
    fn connect_code_status_label(&mut self, ui: &mut egui::Ui, t: Tokens) {
        // A failed live start owns the card's main area: the demo code
        // path below must never present itself as the real flow to a
        // user whose live start just failed. It renders as the same
        // inline retry prompt the QR slot shows, not a panel of its own
        // (P6-02). A logged-out device needs no branch here: draw_connect
        // starts a fresh link on its own, so by paint time a session is
        // starting (or the start failed, which the branch above covers).
        // Either way the mode switch below still renders, as it did
        // when it sat under the old card.
        // A failed, banned, lost or crashed link speaks here,
        // in the panel: the screen carries no standing status
        // line, so this label is the failure's only surface in
        // code mode (the QR slot names it in QR mode).
        if self.session.live_start_error.is_none() {
            if let Some(session) = &self.session.live {
                if matches!(
                    session.status,
                    crate::live::LinkStatus::Failed(_)
                        | crate::live::LinkStatus::Banned(_)
                        | crate::live::LinkStatus::Lost(_)
                        | crate::live::LinkStatus::Crashed(_)
                ) {
                    ui.label(
                        RichText::new(session.status.label())
                            .size(tokens::TEXT_LABEL)
                            .color(rgb(t.danger)),
                    );
                    ui.add_space(SP_2);
                }
            }
        }
    }

    /// The country selector over the number field: the
    /// native page's pill (flag and country name over a
    /// chevron; the dial code lives in the number field,
    /// not here). Returns whether it was clicked.
    fn country_selector(
        &mut self,
        ui: &mut egui::Ui,
        pal: crate::connect_shell::Palette,
        country: &'static crate::countries::Country,
    ) -> bool {
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(FIELD_W.min(ui.available_width().max(0.0)), tokens::connect::FIELD_H),
            Sense::click(),
        );
        // The picker anchors to this rect (see
        // draw_country_picker), so it is remembered each frame.
        self.session.country_anchor = Some(rect);
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(tokens::connect::FIELD_RADIUS), rgb(pal.card));
        painter.rect_stroke(
            rect,
            CornerRadius::same(tokens::connect::FIELD_RADIUS),
            Stroke::new(1.0_f32, rgb(if resp.hovered() { pal.ink_faint } else { pal.hairline })),
            egui::StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Align2::LEFT_CENTER,
            crate::countries::flag_emoji(country.iso),
            FontId::proportional(tokens::connect::FLAG_SIZE),
            rgb(pal.ink),
        );
        // The name truncates before the chevron: at the
        // fixed form width the longest names otherwise paint
        // across it and the pill's edge.
        let name_max_w = (rect.right() - 48.0 - (rect.left() + 54.0)).max(0.0);
        let name_galley = country_name_galley(painter, country.name, name_max_w, rgb(pal.ink));
        painter.galley(
            Pos2::new(rect.left() + 54.0, rect.center().y - name_galley.size().y / 2.0),
            name_galley,
            rgb(pal.ink),
        );
        draw_icon(
            painter,
            Icon::ChevronDown,
            Pos2::new(rect.right() - 24.0, rect.center().y),
            crate::icons::SIZE_MENU,
            rgb(pal.ink_secondary),
            rgb(pal.card),
        );
        resp.clicked()
    }

    /// The number field under the selector: the native
    /// page's pill with the selected dial code as a fixed
    /// prefix slot inside it, the national number editor
    /// after it. Painted on an exact rect (like the code
    /// tiles) so the field is the form width at every window
    /// size; the editor starts after the prefix's measured
    /// width, so every dial code length leaves it room.
    /// Returns whether the national number changed.
    fn phone_number_field(
        &mut self,
        ui: &mut egui::Ui,
        pal: crate::connect_shell::Palette,
        country: &'static crate::countries::Country,
    ) -> bool {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(FIELD_W.min(ui.available_width().max(0.0)), tokens::connect::FIELD_H),
            Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(tokens::connect::FIELD_RADIUS), rgb(pal.card));
        painter.rect_stroke(
            rect,
            CornerRadius::same(tokens::connect::FIELD_RADIUS),
            Stroke::new(1.0_f32, rgb(pal.hairline)),
            egui::StrokeKind::Inside,
        );
        let prefix = format!("+{}", country.dial);
        let prefix_font = FontId::proportional(tokens::connect::PREFIX_SIZE);
        let prefix_w =
            painter.layout_no_wrap(prefix.clone(), prefix_font.clone(), rgb(pal.ink)).size().x;
        painter.text(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Align2::LEFT_CENTER,
            prefix,
            prefix_font,
            rgb(pal.ink_secondary),
        );
        let edit_rect = egui::Rect::from_min_max(
            Pos2::new(rect.left() + 30.0 + prefix_w, rect.top()),
            Pos2::new(rect.right() - 12.0, rect.bottom()),
        );
        let mut slot = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(edit_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let resp = slot.add(
            egui::TextEdit::singleline(&mut self.session.pair_national)
                .frame(egui::Frame::NONE)
                .font(FontId::proportional(tokens::connect::PREFIX_SIZE))
                .text_color(rgb(pal.ink))
                .hint_text("812 3456 7890")
                .desired_width(edit_rect.width()),
        );
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(tokens::connect::FIELD_RADIUS),
                Stroke::new(1.5_f32, rgb(pal.button_green)),
                egui::StrokeKind::Inside,
            );
        }
        resp.changed()
    }

    /// The country picker popup: a search field over the full
    /// country list (flag, name, dial code per row), anchored to
    /// the country selector: it drops from the selector's bottom
    /// edge at the form's width, aligned with the selector, so
    /// it opens where the control that summoned it sits instead
    /// of floating over the card header. Closes on a selection,
    /// on Escape, or on a click outside it (a click that opened
    /// it this frame does not count).
    fn draw_country_picker(&mut self, ctx: &egui::Context, t: Tokens) {
        // Whether the picker was already open when this frame
        // began: the click that opens it lands outside the
        // popup by construction and must not close it again in
        // the same frame.
        let was_open = ctx
            .data(|d| d.get_temp::<bool>(egui::Id::unique("country_picker_seen")))
            .unwrap_or(false);
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("country_picker_seen"),
                self.session.country_picker_open,
            );
        });
        // The entrance runs on the shared popup phase (FADE in,
        // EXIT out) like every other menu and dialog. While the exit
        // runs the picker still draws, but its dismissals and
        // selections are ignored, the same contract the other
        // popup_phase surfaces follow.
        let Some(pick_p) =
            crate::anim::popup_phase(ctx, "country_picker", self.session.country_picker_open)
        else {
            return;
        };
        let exiting = !self.session.country_picker_open;
        let area = ctx.content_rect();
        let rect =
            country_picker_rect(area, self.session.connect_card_rect, self.session.country_anchor);
        let size = rect.size();
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.session.country_picker_open = false;
            return;
        }
        if !exiting && was_open && ctx.input(|i| i.pointer.any_click()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !rect.contains(pos) {
                    self.session.country_picker_open = false;
                    return;
                }
            }
        }
        let mut chosen: Option<&'static crate::countries::Country> = None;
        egui::Area::new(egui::Id::unique("country_picker"))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if pick_p < 0.999 {
                    ui.set_opacity(pick_p);
                }
                let _frame = crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(size.x - 24.0);
                    crate::widgets::text_field(
                        ui,
                        t,
                        &mut self.session.country_search,
                        &crate::i18n::t("connect.search_country"),
                        size.x - 48.0,
                    );
                    ui.add_space(SP_2);
                    // Only the visible rows are built
                    // (show_rows): building all ~225 rows
                    // every frame would lay out every flag
                    // glyph in the colour emoji font at once
                    // and overflow the font atlas, which
                    // stalls the frame entirely.
                    let filtered: Vec<&crate::countries::Country> = crate::countries::COUNTRIES
                        .iter()
                        .filter(|c| crate::countries::matches(c, &self.session.country_search))
                        .collect();
                    crate::widgets::show_scroll_rows(
                        ui,
                        "country_list",
                        egui::ScrollArea::vertical().max_height(262.0),
                        38.0,
                        filtered.len(),
                        |ui, range| {
                            for &country in &filtered[range] {
                                let (row, resp) = ui.allocate_exact_size(
                                    Vec2::new(size.x - 24.0, 38.0),
                                    Sense::click(),
                                );
                                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        row,
                                        CornerRadius::same(t.radius.micro),
                                        rgb(t.bg_panel_alt),
                                    );
                                }
                                ui.painter().text(
                                    Pos2::new(row.left() + 8.0, row.center().y),
                                    Align2::LEFT_CENTER,
                                    crate::countries::flag_emoji(country.iso),
                                    FontId::proportional(tokens::connect::PICKER_FLAG_SIZE),
                                    rgb(t.text_primary),
                                );
                                let dial_text = format!("+{}", country.dial);
                                let dial_w = ui
                                    .painter()
                                    .layout_no_wrap(
                                        dial_text.clone(),
                                        FontId::proportional(tokens::TEXT_LABEL),
                                        rgb(t.text_faint),
                                    )
                                    .size()
                                    .x;
                                // The name truncates before the
                                // dial code: at the clamped
                                // picker width the longest name
                                // otherwise paints across it.
                                let name_max_w =
                                    (row.right() - 16.0 - dial_w - (row.left() + 48.0)).max(0.0);
                                let name_galley = country_name_galley(
                                    ui.painter(),
                                    country.name,
                                    name_max_w,
                                    rgb(t.text_primary),
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        row.left() + 48.0,
                                        row.center().y - name_galley.size().y / 2.0,
                                    ),
                                    name_galley,
                                    rgb(t.text_primary),
                                );
                                ui.painter().text(
                                    Pos2::new(row.right() - 8.0, row.center().y),
                                    Align2::RIGHT_CENTER,
                                    dial_text,
                                    FontId::proportional(tokens::TEXT_LABEL),
                                    rgb(t.text_faint),
                                );
                                if resp.clicked() {
                                    chosen = Some(country);
                                }
                            }
                        },
                    );
                });
            });
        if !exiting {
            if let Some(country) = chosen {
                self.session.pair_country_iso = country.iso.to_owned();
                self.session.pair_phone =
                    crate::countries::compose_number(country.dial, &self.session.pair_national);
                self.session.country_picker_open = false;
            }
        }
    }

    /// Account switcher as a compact popup anchored to the
    /// rail avatar (the owner's ruling of 6 Dec 2026: profile
    /// switching lives in the sidebar, not riding through
    /// Settings). The popup lists every account slot stored
    /// on this device: the running account in the header,
    /// the others as switch rows, and Add account below,
    /// which pairs a fresh slot without touching the rest.
    /// The
    /// Settings home's profile header opens this same popup;
    /// anchorless, it centres.
    pub(crate) fn draw_account_menu(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let Some(menu_p) =
            crate::anim::popup_phase(&ctx, "account_menu", self.shell.account_menu_open)
        else {
            return;
        };
        let exiting = !self.shell.account_menu_open;
        let t = self.tokens();
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.account_menu_open = false;
            return;
        }
        // The popup grows by one row while a linked session can
        // be logged out; the Quit row is always there. The width
        // clamps to the window like every other popup.
        if self.shell.account_menu_open_frame == Some(ctx.cumulative_frame_nr()) {
            self.refresh_known_accounts();
        }
        let other_slots = self
            .session
            .known_accounts
            .iter()
            .filter(|slot| slot.id != self.session.account_id)
            .count();
        let area = root.max_rect();
        let size = Vec2::new(
            (area.width() - 24.0).min(320.0),
            (if self.can_log_out() { 371.0 } else { 321.0 })
                + other_slots as f32 * 50.0
                + if self.session.demo_active { 50.0 } else { 0.0 }
                + if self.settings.app_lock_enabled { 50.0 } else { 0.0 },
        );
        let anchor = self.shell.profile_anchor;
        let rect = crate::connect_shell::account_popup_rect(anchor, size, area);
        // The opening frame is exempt: the rail avatar toggle
        // runs earlier in that frame, so the click visible here
        // is the one that opened the menu, not a dismissal.
        if !exiting
            && self.shell.account_menu_open_frame != Some(ctx.cumulative_frame_nr())
            && ctx.input(|i| i.pointer.any_click())
            && !rect.contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO)))
        {
            self.shell.account_menu_open = false;
            return;
        }
        // The one shared menu popup shell draws the menu
        // (RIF-131): same Area, popup frame, opacity and
        // menu transform this surface used to hand-roll.
        // Dismissal stays with the caller (MenuDismiss::None)
        // because the opening-frame exemption above is this
        // menu's own rule; Escape is handled above too.
        let ((), _shown) = crate::widgets::menu_popup(
            &ctx,
            t,
            "account_modal",
            menu_p,
            exiting,
            crate::widgets::MenuAnchor::At(rect.min),
            anchor.unwrap_or_else(|| rect.center()),
            crate::widgets::MenuDismiss::None,
            |ui| {
                ui.set_width(size.x - 24.0);
                egui::Frame::new()
                    .fill(rgb(t.bg_panel_alt))
                    .corner_radius(CornerRadius::same(t.radius.small))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(size.x - 48.0);
                        ui.horizontal(|ui| {
                            // The account's own photo when
                            // one is loaded (the same state
                            // the profile editor edits),
                            // the generic avatar otherwise.
                            if self.panels.my_profile.photo_texture.is_some() {
                                crate::profile::paint_my_avatar_disc(
                                    ui.painter(),
                                    ui.cursor().min + Vec2::new(17.0, 17.0),
                                    17.0,
                                    &self.panels.my_profile,
                                    t,
                                );
                            } else {
                                crate::widgets::paint_own_avatar(
                                    ui.painter(),
                                    ui.cursor().min + Vec2::new(17.0, 17.0),
                                    17.0,
                                );
                            }
                            ui.add_space(42.0);
                            ui.vertical(|ui| {
                                let (name, sub) = if self.session.live_mode {
                                    let session = self.session.live.as_ref();
                                    // The header names the
                                    // account by its real
                                    // push name once the
                                    // profile read-back has
                                    // landed; the session's
                                    // generic label is only
                                    // the pre-read-back
                                    // placeholder.
                                    let profile_name = self
                                        .panels
                                        .my_profile
                                        .account
                                        .as_ref()
                                        .map(|a| a.name.clone())
                                        .filter(|n| !n.trim().is_empty());
                                    let name = profile_name.unwrap_or_else(|| {
                                        session.map_or_else(
                                            || crate::i18n::t("settings.live_account"),
                                            |s| {
                                                if s.account.is_empty() {
                                                    crate::i18n::t("settings.live_account")
                                                } else {
                                                    s.account.clone()
                                                }
                                            },
                                        )
                                    });
                                    // Under the name, the
                                    // account's own number once
                                    // the read-back carries it;
                                    // before that, the status line.
                                    let number = self
                                        .panels
                                        .my_profile
                                        .account
                                        .as_ref()
                                        .map(|a| a.jid.as_str())
                                        .filter(|j| !j.trim().is_empty())
                                        .and_then(|j| {
                                            crate::profile::identity::contact_number_line(self, j)
                                        });
                                    let sub = number.unwrap_or_else(|| {
                                        session
                                            .map(|s| {
                                                if s.fake {
                                                    crate::i18n::tf(
                                                        "connect.test_mode_line",
                                                        "status",
                                                        &s.status.label(),
                                                    )
                                                } else {
                                                    s.status.label()
                                                }
                                            })
                                            .unwrap_or_default()
                                    });
                                    (name, sub)
                                } else {
                                    (
                                        crate::i18n::t("account.demo_session"),
                                        crate::i18n::t("account.demo_not_linked"),
                                    )
                                };
                                // A long push name or number
                                // truncates inside the header
                                // instead of painting over the
                                // check mark beside it.
                                ui.set_max_width((size.x - 132.0).max(80.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name)
                                            .size(tokens::connect::ROW_LABEL_SIZE)
                                            .strong(),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(sub)
                                            .size(tokens::TEXT_LABEL)
                                            .color(rgb(t.text_secondary)),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (crect, _) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                                    draw_icon(
                                        ui.painter(),
                                        Icon::Check,
                                        crect.center(),
                                        crate::icons::SIZE_MENU,
                                        rgb(t.accent),
                                        rgb(t.bg_panel_alt),
                                    );
                                },
                            );
                        });
                    });
                self.account_menu_actions(ui, t, size, exiting);
            },
        );
    }

    /// The account menu's action rows under the header:
    /// switch rows for the other stored accounts, profile,
    /// manage, add account, exit demo, log out, quit.
    fn account_menu_actions(&mut self, ui: &mut egui::Ui, t: Tokens, size: Vec2, exiting: bool) {
        // The action rows share one shape: a
        // 44-point row with the hover wash, an icon
        // slot at +26 and the label at +52. The
        // closure paints the wash and label and
        // returns the icon centre and the click;
        // each row paints its icon and runs its action.
        let row = |ui: &mut egui::Ui, label: &str, danger: bool| -> (Pos2, bool) {
            let (rrect, rresp) =
                ui.allocate_exact_size(Vec2::new(size.x - 28.0, 44.0), Sense::click());
            if rresp.hovered() {
                ui.painter().rect_filled(
                    rrect,
                    CornerRadius::same(tokens::RADIUS_SMALL),
                    rgb(t.bg_panel_alt),
                );
            }
            let label_galley = menu_label_galley(
                ui.painter(),
                label,
                (rrect.width() - 64.0).max(0.0),
                rgb(if danger { t.danger } else { t.text_primary }),
            );
            ui.painter().galley(
                Pos2::new(rrect.left() + 52.0, rrect.center().y - label_galley.size().y / 2.0),
                label_galley,
                rgb(if danger { t.danger } else { t.text_primary }),
            );
            (Pos2::new(rrect.left() + 26.0, rrect.center().y), rresp.clicked())
        };
        if let Some(slot_id) = account_switch_rows(
            ui,
            t,
            size.x,
            &self.session.known_accounts,
            &self.session.account_id,
            exiting,
        ) {
            self.shell.account_menu_open = false;
            let ctx = ui.ctx().clone();
            self.switch_account(&ctx, &slot_id);
        }
        ui.add_space(SP_1_5);
        // My profile: the signed-in user's own
        // profile editor (name, about, photo).
        let (icon_at, clicked) = row(ui, &crate::i18n::t("profile.my_title"), false);
        crate::widgets::paint_own_avatar(ui.painter(), icon_at, 14.0);
        if clicked && !exiting {
            self.shell.account_menu_open = false;
            self.open_my_profile();
        }
        ui.add_space(SP_1_5);
        // Manage profiles: the deep link to the
        // Settings home, this popup's management surface.
        let (icon_at, clicked) = row(ui, &crate::i18n::t("account.manage_profiles"), false);
        draw_icon(
            ui.painter(),
            Icon::Settings,
            icon_at,
            crate::icons::SIZE_MENU,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        if clicked && !exiting {
            self.shell.account_menu_open = false;
            self.shell.screen = Screen::Settings;
            self.shell.conversation_open = false;
        }
        ui.add_space(SP_1_5);
        // Add account always pairs a fresh slot:
        // the linked account parks untouched and the
        // connect screen shows a new QR code, never
        // the existing account's linked state.
        let (icon_at, clicked) = row(ui, &crate::i18n::t("account.add_account"), false);
        draw_icon(
            ui.painter(),
            Icon::Plus,
            icon_at,
            crate::icons::SIZE_MENU,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        if clicked && !exiting {
            self.shell.account_menu_open = false;
            let ctx = self.services.egui_ctx.clone().unwrap_or_else(|| ui.ctx().clone());
            self.add_account(&ctx);
        }
        if self.settings.app_lock_enabled {
            ui.add_space(SP_1_5);
            // Lock whatNext: the manual app-lock action,
            // beside the account actions it belongs with.
            let (icon_at, clicked) = row(ui, &crate::i18n::t("app_lock.lock_now"), false);
            draw_icon(
                ui.painter(),
                Icon::Lock,
                icon_at,
                crate::icons::SIZE_MENU,
                rgb(t.accent),
                rgb(t.bg_panel),
            );
            if clicked && !exiting {
                self.lock_app_now();
            }
        }
        if self.session.demo_active {
            ui.add_space(SP_1_5);
            let (icon_at, clicked) = row(ui, &crate::i18n::t("account.exit_demo"), false);
            draw_icon(
                ui.painter(),
                Icon::LogOut,
                icon_at,
                crate::icons::SIZE_MENU,
                rgb(t.accent),
                rgb(t.bg_panel),
            );
            if clicked && !exiting {
                self.shell.account_menu_open = false;
                let ctx = ui.ctx().clone();
                self.exit_demo_session(&ctx);
            }
        }
        if self.can_log_out() {
            ui.add_space(SP_1_5);
            // Log out: unlinks this device. A
            // destructive action, so the row only
            // parks the house confirmation.
            let (icon_at, clicked) = row(ui, &crate::i18n::t("account.log_out"), true);
            draw_icon(
                ui.painter(),
                Icon::LogOut,
                icon_at,
                crate::icons::SIZE_MENU,
                rgb(t.danger),
                rgb(t.bg_panel),
            );
            if clicked && !exiting {
                self.shell.account_menu_open = false;
                self.shell.ui_confirm = Some(crate::state::UiConfirm::LogOut);
            }
        }
        ui.add_space(SP_1_5);
        // Quit: the in-app exit, reachable whenever
        // the window is visible, tray or no tray; the
        // flag tells the tray's close path not to hide it.
        let (icon_at, clicked) = row(ui, &crate::i18n::t("account.quit"), false);
        draw_icon(
            ui.painter(),
            Icon::X,
            icon_at,
            crate::icons::SIZE_MENU,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        if clicked && !exiting {
            self.shell.account_menu_open = false;
            self.services.quit_requested.store(true, std::sync::atomic::Ordering::Relaxed);
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
#[path = "connect_account_tests.rs"]
mod connect_account_tests;

/// An account-menu row label on one line, truncated
/// with an ellipsis to the row's width: a long account
/// label or localized action name ends inside the
/// popup, never past its edge.
fn menu_label_galley(
    painter: &egui::Painter,
    label: &str,
    max_w: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        label.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(tokens::connect::ROW_LABEL_SIZE),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_w.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

/// The other stored accounts as switch rows in the account
/// menu: one row each, so every session on this device is
/// reachable from the switcher. Returns the clicked slot.
fn account_switch_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    width: f32,
    known: &[crate::state::AccountSlot],
    current: &str,
    exiting: bool,
) -> Option<String> {
    let mut chosen = None;
    for slot in known.iter().filter(|slot| slot.id != current) {
        ui.add_space(SP_1_5);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width - 28.0, 44.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(tokens::RADIUS_SMALL),
                rgb(t.bg_panel_alt),
            );
        }
        crate::widgets::paint_own_avatar(
            ui.painter(),
            Pos2::new(rect.left() + 26.0, rect.center().y),
            14.0,
        );
        let label = if slot.label.is_empty() {
            crate::i18n::t("account.stored_account")
        } else {
            slot.label.clone()
        };
        let label_galley = menu_label_galley(
            ui.painter(),
            &label,
            (rect.width() - 64.0).max(0.0),
            rgb(t.text_primary),
        );
        ui.painter().galley(
            Pos2::new(rect.left() + 52.0, rect.center().y - label_galley.size().y / 2.0),
            label_galley,
            rgb(t.text_primary),
        );
        if resp.clicked() && !exiting {
            chosen = Some(slot.id.clone());
        }
    }
    chosen
}

/// The eight code tiles in two rows of four, shared by the
/// pairing code panel and the passkey verification panel: one
/// flat-card tile per character, empty while no code exists.
pub(crate) fn draw_pair_code_tiles(ui: &mut egui::Ui, t: Tokens, tiles: [Option<char>; 8]) {
    ui.vertical_centered(|ui| {
        for row in 0..2 {
            ui.horizontal(|ui| {
                for i in 0..4 {
                    let ch = tiles[row * 4 + i];
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(t.radius.small),
                        rgb(t.bg_panel_alt),
                    );
                    // The tiles sit inside one flat card, so
                    // their frame takes the softened inset form
                    // (the border token at the shared separator
                    // alpha), not the full-contrast stroke of a
                    // floating surface.
                    let bc = rgb(t.border);
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(t.radius.small),
                        Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(bc.r(), bc.g(), bc.b(), 100),
                        ),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(ch) = ch {
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            ch.to_string(),
                            FontId::proportional(tokens::connect::TILE_SIZE),
                            rgb(t.text_primary),
                        );
                    }
                    // The gap lives between tiles only, so the
                    // row's outer edges stay flush.
                    if i < 3 {
                        ui.add_space(SP_HALF);
                    }
                }
            });
            ui.add_space(SP_2);
        }
    });
}

/// The eight pairing tiles' contents: the code's characters
/// when a real code exists, and empty tiles while the flow is
/// still waiting for one, so nothing on screen pretends a code
/// has arrived before it has.
pub(crate) fn pair_code_tiles(code: Option<&str>) -> [Option<char>; 8] {
    let mut tiles = [None; 8];
    if let Some(code) = code {
        for (tile, ch) in tiles.iter_mut().zip(code.chars()) {
            *tile = Some(ch);
        }
    }
    tiles
}

/// The country picker's rect: the form's width, its left edge
/// aligned with the country selector, dropping 6pt below it.
/// The anchor rects are the previous frame's (the picker is
/// drawn from inside the card, before this frame's card rect
/// exists); before any frame has supplied them it falls back
/// to the card's left edge, then to the form width centred in
/// the window, under the top bar. The rect is clamped on
/// screen.
/// A country name laid out on one line in the picker's
/// and the selector's shared slot, truncated with an
/// ellipsis to `max_w`: a long name must end before the
/// dial code it shares the row with, never paint across
/// it.
fn country_name_galley(
    painter: &egui::Painter,
    name: &str,
    max_w: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        name.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(tokens::connect::PICKER_NAME_SIZE),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_w.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

fn country_picker_rect(
    area: egui::Rect,
    card: Option<egui::Rect>,
    selector: Option<egui::Rect>,
) -> egui::Rect {
    let width = FIELD_W.min((area.width() - 16.0).max(0.0));
    let size = Vec2::new(width, 352.0);
    let (left, top) = match (card, selector) {
        (_, Some(selector)) => (selector.left(), selector.bottom() + 6.0),
        (Some(card), None) => (card.left(), area.top() + 110.0),
        _ => (area.center().x - size.x / 2.0, area.top() + 110.0),
    };
    let top = top.min(area.bottom() - size.y - 8.0).max(area.top() + 8.0);
    let left = left.min(area.right() - size.x - 8.0).max(area.left() + 8.0);
    egui::Rect::from_min_size(Pos2::new(left, top), size)
}

/// A deterministic demo pairing code derived from the typed number,
/// stable for screenshots, obviously not a real credential.
fn pairing_code(phone: &str) -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut h: u32 = 0x811C_9DC5;
    for b in phone.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    (0..8)
        .map(|i| {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            CHARS[(((h >> (i % 16)) & 31) as usize) % CHARS.len()] as char
        })
        .collect()
}

/// Draws a real QR payload matrix (from the `backend` crate, which
/// owns QR encoding) with a 4-module quiet zone.
/// Layout of a painted code inside its slot: the white plate
/// fills the slot, and modules begin after a 10pt plate margin
/// plus the standard four-module quiet zone on every side. One
/// cell size spans the whole code; it is fractional at the
/// connect slot's size, which is safe because the painter draws
/// vector rectangles (nothing is rasterized or resampled).
fn qr_layout(rect: egui::Rect, modules: usize) -> (egui::Rect, f32) {
    let inner = rect.shrink(10.0);
    (inner, inner.width() / (modules + 8) as f32)
}

pub(crate) fn draw_qr_matrix(
    painter: &egui::Painter,
    rect: egui::Rect,
    matrix: &backend::QrMatrix,
) {
    painter.rect_filled(rect, crate::theme::RADIUS_SMALL, Color32::WHITE);
    let (inner, cell) = qr_layout(rect, matrix.size);
    let black = rgb(crate::connect_shell::QR_INK);
    for y in 0..matrix.size {
        for x in 0..matrix.size {
            if matrix.dark(x, y) {
                let min = Pos2::new(
                    inner.left() + (x + 4) as f32 * cell,
                    inner.top() + (y + 4) as f32 * cell,
                );
                painter.rect_filled(
                    egui::Rect::from_min_size(min, Vec2::splat(cell + 0.5)),
                    CornerRadius::ZERO,
                    black,
                );
            }
        }
    }
    // The native code carries the WA glyph at its centre, on
    // a white disc that clears the modules under it (the
    // centre modules are error-correction surplus; the code
    // still scans, as it does on the native page).
    crate::connect_shell::paint_qr_center(painter, rect);
}

#[cfg(test)]
mod qr_layout_tests {
    use super::qr_layout;
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn plate_margin_and_quiet_zone_are_reserved() {
        // The connect slot is 248pt; payloads run from version 2
        // (25 modules) up past version 13 (61) for pairing data.
        for modules in [25usize, 41, 61, 97] {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(248.0));
            let (inner, cell) = qr_layout(rect, modules);
            // The plate margin is exactly 10pt on every side.
            assert_eq!(inner.left(), 10.0);
            assert_eq!(inner.top(), 10.0);
            assert_eq!(inner.width(), 228.0);
            // The cell spans code plus both four-module quiet
            // zones, no more and no less: the first dark module
            // lands four cells in from the inner edge.
            let spanned = cell * (modules + 8) as f32;
            assert!((spanned - inner.width()).abs() < 0.05, "modules {modules}");
            assert!(cell > 0.0);
        }
    }

    #[test]
    fn cell_at_the_connect_slot_stays_legible() {
        // A pairing payload encodes to roughly 61 modules; at
        // the 248pt slot the module size must stay comfortably
        // above the size phone cameras resolve at arm's length.
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(248.0));
        let (_, cell) = qr_layout(rect, 61);
        assert!(cell > 3.0, "cell was {cell}");
    }
}

#[cfg(test)]
mod connect_flow_tests {
    use super::{country_name_galley, country_picker_rect, pair_code_tiles, FIELD_W};
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn pair_tiles_are_empty_while_waiting_and_filled_by_a_real_code() {
        assert_eq!(pair_code_tiles(None), [None; 8]);
        assert_eq!(
            pair_code_tiles(Some("ABCD2345")),
            [
                Some('A'),
                Some('B'),
                Some('C'),
                Some('D'),
                Some('2'),
                Some('3'),
                Some('4'),
                Some('5'),
            ]
        );
    }

    #[test]
    fn picker_drops_from_the_selector_at_the_form_width() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
        let card = Rect::from_min_size(Pos2::new(190.0, 200.0), Vec2::new(1060.0, 400.0));
        let selector = Rect::from_min_size(
            Pos2::new(520.0, 300.0),
            Vec2::new(FIELD_W, crate::tokens::connect::FIELD_H),
        );
        let rect = country_picker_rect(area, Some(card), Some(selector));
        // The picker wears the form's width and the selector's
        // left edge, not the card's: it belongs to the field
        // that summoned it.
        assert_eq!(rect.left(), selector.left());
        assert_eq!(rect.width(), FIELD_W);
        assert_eq!(rect.top(), selector.bottom() + 6.0);
        // Without anchor rects it still lands on screen at the
        // form width, centred under the top bar.
        let fallback = country_picker_rect(area, None, None);
        assert_eq!(fallback.width(), FIELD_W);
        assert!(area.contains_rect(fallback));
    }

    #[test]
    fn picker_stays_on_screen_at_the_minimum_window() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 480.0));
        let card = Rect::from_min_size(Pos2::new(-20.0, 60.0), Vec2::new(360.0, 400.0));
        let selector = Rect::from_min_size(Pos2::new(20.0, 100.0), Vec2::new(280.0, 52.0));
        let rect = country_picker_rect(area, Some(card), Some(selector));
        assert_eq!(rect.width(), 304.0);
        assert!(area.contains_rect(rect));
        let fallback = country_picker_rect(area, None, None);
        assert_eq!(fallback.width(), 304.0);
        assert!(area.contains_rect(fallback));
    }

    /// The selector's name slot ends before its chevron:
    /// at the form width every name in the table paints
    /// whole (the longest, Saint Vincent and the
    /// Grenadines, measures 236 px against the slot's
    /// 298 px), and the truncation machinery still guards
    /// the slot: a name wider than a budget ends inside
    /// it with the ellipsis mark, so no name can paint
    /// across the chevron. Widths and marks are read
    /// from the laid-out rows, not the job's source
    /// text, which layout never rewrites.
    #[test]
    fn country_names_fit_or_truncate_inside_the_selector() {
        let ctx = egui::Context::default();
        // The app's own fonts decide the measured widths:
        // install them, then run one empty pass so they
        // load before measuring.
        crate::theme::install_fonts(&ctx);
        let mut warm = ctx.run_pass(egui::RawInput::default(), |_| {});
        warm.textures_delta.clear();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("country_selector_test"),
        ));
        // The selector's slot: the form width minus the
        // flag's offset (54) and the chevron's zone (48).
        let budget = FIELD_W - 54.0 - 48.0;
        for c in crate::countries::COUNTRIES.iter() {
            let galley = country_name_galley(&painter, c.name, budget, egui::Color32::WHITE);
            assert!(
                galley.size().x <= budget + 0.5,
                "{} paints {:.1}px into a {budget:.1}px budget",
                c.name,
                galley.size().x
            );
            let row_text = galley.rows.first().map(|r| r.text()).unwrap_or_default();
            assert_eq!(row_text, c.name, "{} fits its budget and paints whole", c.name);
        }
        // The guard itself: the longest name in a narrow
        // budget truncates inside it with the mark.
        let longest = crate::countries::COUNTRIES
            .iter()
            .max_by_key(|c| c.name.len())
            .expect("the country table is not empty");
        let narrow = country_name_galley(&painter, longest.name, 120.0, egui::Color32::WHITE);
        assert!(narrow.size().x <= 120.5, "a truncated name stays inside its budget");
        let row_text = narrow.rows.first().map(|r| r.text()).unwrap_or_default();
        assert!(
            row_text.ends_with('\u{2026}'),
            "{} exceeds its budget and truncates with the mark",
            longest.name
        );
    }
}
