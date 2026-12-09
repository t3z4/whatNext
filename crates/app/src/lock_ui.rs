//! The lock surfaces: the app lock screen and the code
//! prompt modal (the locked folder's gate, the create-code
//! flow, app lock enable/disable).
//!
//! Design (owner direction, 9 Dec 2026): the gate is a
//! quiet, centred column, not a form card floating in a
//! void. Entry is a rotary dial, not a keypad grid: the
//! digits ring a ticked circle, the brand mark sits at
//! its centre naming whose door this is, and PIN progress
//! is an arc around the mark that grows past the minimum
//! length. Codes may still be alphanumeric passphrases, so
//! "Use password instead" swaps the dial for the masked
//! field with show/hide; creation uses the same dial in
//! two stages (choose, confirm) with the same fallback.
//! Keyboard digits, Backspace and Enter work in dial mode.
//!
//! The prompt speaks plainly about what the code is: a
//! local gate. It stops casual access; it does not encrypt
//! the archive, and the code never leaves this machine.
//! See core::lockcode for the stored form.

use crate::lock_pin::{
    brand_mark, centered_label, draw_pin_dial, lock_error_slot, lock_primary_button, mode_toggle,
    pin_keyboard, shake_offset,
};
use crate::state::{App, CodeError, CodePrompt};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5, SP_3, SP_4, SP_6};
use crate::tokens::{lock, TEXT_BODY2, TEXT_CAPTION, TEXT_HEADLINE1};
use eframe::egui::{self, Align2, RichText, Vec2};

/// View state for the code prompt, kept in egui temp data:
/// pure presentation, reset every time the prompt closes,
/// so a prompt always opens masked, in dial mode, at the
/// first create stage.
#[derive(Clone, Copy, Default)]
struct PromptView {
    reveal: bool,
    reveal_repeat: bool,
    password_mode: bool,
    /// Create flow stage in dial mode: 0 choose, 1 confirm.
    stage: u8,
    /// Whether the stage was seeded from prefilled entries
    /// (the mismatch screenshot rig), so it opens on the
    /// confirm stage exactly once.
    stage_seeded: bool,
}

impl App {
    /// The code prompt modal: a centred dialog over the
    /// unified dim. Escape or a click on the dim cancels;
    /// only the primary button (or Enter) submits, so the
    /// click that asked can never be the click that opens
    /// the gate.
    pub(crate) fn draw_code_prompt(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        if let Some(prompt) = &self.session.code_prompt {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("code_prompt_snap"), prompt.clone()));
        }
        let view_id = egui::Id::unique("code_prompt_view");
        let Some(p) =
            crate::anim::popup_phase(ctx, "code_prompt", self.session.code_prompt.is_some())
        else {
            ctx.data_mut(|d| d.remove_temp::<PromptView>(view_id));
            return;
        };
        let mut view = ctx.data(|d| d.get_temp::<PromptView>(view_id)).unwrap_or_default();
        let exiting = self.session.code_prompt.is_none();
        let Some(prompt) =
            ctx.data(|d| d.get_temp::<CodePrompt>(egui::Id::unique("code_prompt_snap")))
        else {
            return;
        };
        let create = matches!(
            prompt,
            CodePrompt::CreateThenFolder
                | CodePrompt::CreateThenLock(_)
                | CodePrompt::CreateThenEnableAppLock
        );
        if create && !view.stage_seeded {
            view.stage_seeded = true;
            if !self.session.code_entry.is_empty() && !self.session.code_entry_repeat.is_empty() {
                view.stage = 1;
            }
        }
        let mut cancel = false;
        let mut submit = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if crate::widgets::dialog_backdrop(ctx, "code_prompt", t, p) && !exiting {
            cancel = true;
        }
        egui::Area::new(egui::Id::unique("code_prompt"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                crate::widgets::dialog_frame(t).show(ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    // At the minimum window the dial column is
                    // taller than the dialog can be: it scrolls
                    // inside the frame so Cancel and the primary
                    // action stay reachable. Roomy windows draw
                    // it plain: a scroll area inside the centred
                    // Area would cap the dialog at the Area's
                    // initial height instead of the content's.
                    let mut content = |ui: &mut egui::Ui| {
                            ui.add_enabled_ui(!exiting, |ui| {
                                let (title, body) = match prompt {
                                    CodePrompt::CreateThenEnableAppLock => (
                                        crate::i18n::t("app_lock.create_title"),
                                        crate::i18n::t("app_lock.create_body"),
                                    ),
                                    CodePrompt::DisableAppLock => (
                                        crate::i18n::t("app_lock.disable_title"),
                                        crate::i18n::t("app_lock.disable_body"),
                                    ),
                                    _ if create => (
                                        crate::i18n::t("locked.create_title"),
                                        crate::i18n::t("locked.create_body"),
                                    ),
                                    _ => (
                                        crate::i18n::t("nav.locked"),
                                        crate::i18n::t("locked.prompt_body"),
                                    ),
                                };
                                if view.password_mode {
                                    let (c, s) = self.code_prompt_password_form(
                                        ui, ctx, t, &prompt, create, &title, &body, &mut view,
                                    );
                                    cancel |= c;
                                    submit |= s;
                                } else {
                                    let (c, s) = self.code_prompt_pin_form(
                                        ui, ctx, t, &prompt, create, &title, &body, &mut view,
                                    );
                                    cancel |= c;
                                    submit |= s;
                                }
                            });
                    };
                    if ctx.content_rect().height() < 640.0 {
                        egui::ScrollArea::vertical()
                            .max_height((ctx.content_rect().height() - 96.0).max(240.0))
                            .auto_shrink([false, true])
                            .show(ui, &mut content);
                    } else {
                        content(ui);
                    }
                });
            });
        ctx.data_mut(|d| d.insert_temp(view_id, view));
        crate::anim::popup_transform(
            ctx,
            egui::Id::unique("code_prompt"),
            ctx.content_rect().center(),
            p,
        );
        if cancel && !exiting {
            self.close_code_prompt();
        }
        if submit && !exiting {
            self.submit_code_prompt();
        }
    }

    /// The dial form of the code prompt: centred badge,
    /// title and body, PIN dots, the numeric dial, then
    /// Cancel / primary, with the password fallback under
    /// it. Creating runs choose then confirm on the same
    /// dial; a mismatch is stated on the confirm stage and
    /// the confirm entry clears, never a silent reset.
    #[allow(clippy::too_many_arguments)]
    fn code_prompt_pin_form(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: core::theme::Tokens,
        prompt: &CodePrompt,
        create: bool,
        title: &str,
        body: &str,
        view: &mut PromptView,
    ) -> (bool, bool) {
        let mut cancel = false;
        let mut submit = false;
        let confirm_stage = create && view.stage == 1;
        let content_w = ui.available_width();
        ui.vertical_centered(|ui| {
            // No badge row: the brand mark lives at the
            // dial's centre, the same identity the unlock
            // screen wears, and the modal keeps no void
            // above its title.
            // Title centred, close at the right edge: the
            // same exit the location dialog wears, present
            // in every stage.
            let (header, _) =
                ui.allocate_exact_size(Vec2::new(content_w, 36.0), egui::Sense::hover());
            ui.painter().text(
                header.center(),
                Align2::CENTER_CENTER,
                title,
                crate::theme::semibold(lock::HEADING_SIZE),
                rgb(t.text_primary),
            );
            if close_button(ui, t, egui::Pos2::new(header.max.x - 18.0, header.center().y)) {
                cancel = true;
            }
            ui.add_space(SP_1);
            centered_label(
                ui,
                &if confirm_stage {
                    crate::i18n::t("app_lock.confirm_pin")
                } else if create {
                    crate::i18n::t("app_lock.create_pin")
                } else {
                    body.to_owned()
                },
                egui::FontId::proportional(lock::META_SIZE),
                rgb(t.text_secondary),
                content_w,
            );
            ui.add_space(SP_4);
            let entry_len = if confirm_stage {
                self.session.code_entry_repeat.chars().count()
            } else {
                self.session.code_entry.chars().count()
            };
            let error = self.session.code_error;
            let shake = shake_offset(ctx, "code_prompt", u32::from(error.is_some()));
            // Reserved error slot: the dial never jumps when
            // a state arrives.
            let (slot, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), egui::Sense::hover());
            let message = if confirm_stage
                && !self.session.code_entry_repeat.is_empty()
                && self.session.code_entry_repeat.chars().count()
                    >= self.session.code_entry.chars().count()
                && self.session.code_entry_repeat != self.session.code_entry
            {
                Some(crate::i18n::t("locked.mismatch"))
            } else {
                error.map(|error| {
                    crate::i18n::t(match error {
                        CodeError::Wrong => "locked.wrong_code",
                        CodeError::Mismatch => "locked.mismatch",
                        CodeError::TooShort => "locked.too_short",
                        CodeError::CreateFailed => "locked.create_failed",
                    })
                })
            };
            if let Some(message) = message {
                ui.painter().text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    message,
                    egui::FontId::proportional(lock::CAPTION_SIZE),
                    rgb(t.danger),
                );
            } else if entry_len > 0 && entry_len < core::lockcode::MIN_CODE_LEN {
                // The length hint appears only once typing
                // has started, in the dial's own unit
                // (digits), and never as an error-looking
                // line before any input.
                ui.painter().text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    crate::i18n::t("app_lock.pin_too_short"),
                    egui::FontId::proportional(lock::CAPTION_SIZE),
                    rgb(t.text_secondary),
                );
            }
            ui.add_space(SP_1);
            let enter = if confirm_stage {
                pin_keyboard(ctx, &mut self.session.code_entry_repeat)
            } else {
                pin_keyboard(ctx, &mut self.session.code_entry)
            };
            // The dial fills the modal's content width
            // without crowding its padding.
            let dial_d = (content_w - 64.0).clamp(240.0, 288.0);
            if confirm_stage {
                draw_pin_dial(
                    ui,
                    t,
                    &mut self.session.code_entry_repeat,
                    dial_d,
                    shake,
                    "code_prompt",
                );
            } else {
                draw_pin_dial(ui, t, &mut self.session.code_entry, dial_d, shake, "code_prompt");
            }
            ui.add_space(SP_3);
            let ready = entry_len >= core::lockcode::MIN_CODE_LEN;
            ui.horizontal(|ui| {
                // One exit on the left in every stage:
                // Cancel, or Back while confirming (the
                // modal's close, Escape and the backdrop
                // still cancel from there).
                if confirm_stage {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("common.back"),
                        crate::widgets::Btn::Quiet,
                    )
                    .clicked()
                    {
                        view.stage = 0;
                        self.session.code_entry_repeat.clear();
                        self.session.code_error = None;
                    }
                } else if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("common.cancel"),
                    crate::widgets::Btn::Quiet,
                )
                .clicked()
                {
                    cancel = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if create && !confirm_stage {
                        crate::i18n::t("app_lock.continue")
                    } else if create {
                        crate::i18n::t("locked.create_code")
                    } else if matches!(prompt, CodePrompt::DisableAppLock) {
                        crate::i18n::t("app_lock.disable")
                    } else {
                        crate::i18n::t("locked.unlock")
                    };
                    let clicked = lock_primary_button(ui, t, &label, ready, 148.0);
                    if clicked || (enter && ready) {
                        if create && !confirm_stage {
                            view.stage = 1;
                            self.session.code_error = None;
                        } else if confirm_stage
                            && self.session.code_entry != self.session.code_entry_repeat
                        {
                            self.session.code_error = Some(CodeError::Mismatch);
                            self.session.code_entry_repeat.clear();
                        } else {
                            submit = true;
                        }
                    }
                });
            });
            ui.add_space(SP_2);
            if mode_toggle(ui, t, &crate::i18n::t("app_lock.use_password")) {
                view.password_mode = true;
            }
        });
        (cancel, submit)
    }

    /// The password form of the code prompt: the original
    /// labelled masked fields, kept whole for alphanumeric
    /// codes, with the dial one tap back.
    #[allow(clippy::too_many_arguments)]
    fn code_prompt_password_form(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: core::theme::Tokens,
        prompt: &CodePrompt,
        create: bool,
        title: &str,
        body: &str,
        view: &mut PromptView,
    ) -> (bool, bool) {
        let mut cancel = false;
        let mut submit = false;
        if code_prompt_header(ui, t, title) {
            cancel = true;
        }
        ui.add_space(SP_2);
        crate::widgets::dialog_body(ui, t, body);
        ui.add_space(SP_2_5);
        let (enter, live_error) = self.code_prompt_fields(ui, ctx, t, create, &mut view.reveal);
        if enter {
            submit = true;
        }
        if self.code_prompt_second(ui, ctx, t, create, live_error, &mut view.reveal_repeat) {
            submit = true;
        }
        ui.add_space(SP_2_5);
        ui.horizontal(|ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("common.cancel"),
                crate::widgets::Btn::Quiet,
            )
            .clicked()
            {
                cancel = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let enabled = !create
                    || crate::state::validate_new_code(
                        &self.session.code_entry,
                        &self.session.code_entry_repeat,
                    )
                    .is_ok();
                if lock_primary_button(
                    ui,
                    t,
                    &crate::i18n::t(match prompt {
                        CodePrompt::DisableAppLock => "app_lock.disable",
                        _ if create => "locked.create_code",
                        _ => "locked.unlock",
                    }),
                    enabled,
                    148.0,
                ) {
                    submit = true;
                }
            });
        });
        ui.add_space(SP_2);
        ui.vertical_centered(|ui| {
            if mode_toggle(ui, t, &crate::i18n::t("app_lock.use_pin")) {
                view.password_mode = false;
            }
        });
        (cancel, submit)
    }

    /// The code prompt's first field (password form): its
    /// label, the field itself with its show/hide toggle,
    /// and the create form's live error. Returns (Enter
    /// asked to submit, the live error).
    fn code_prompt_fields(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: core::theme::Tokens,
        create: bool,
        reveal: &mut bool,
    ) -> (bool, Option<CodeError>) {
        let live_error = if create {
            crate::state::live_create_error(
                &self.session.code_entry,
                &self.session.code_entry_repeat,
            )
            .or(
                if self.session.code_entry.is_empty() && self.session.code_entry_repeat.is_empty() {
                    self.session.code_error
                } else {
                    None
                },
            )
        } else {
            None
        };
        code_field_label(
            ui,
            t,
            crate::i18n::t(if create { "locked.new_code_hint" } else { "locked.code_hint" }),
        );
        let shown = *reveal;
        let field = crate::widgets::text_field_password_reveal(
            ui,
            t,
            &mut self.session.code_entry,
            "",
            ui.available_width(),
            reveal,
            &crate::i18n::t(if shown { "locked.hide_code" } else { "locked.show_code" }),
        );
        if !field.has_focus() && self.session.code_error.is_none() {
            field.request_focus();
        }
        let enter = field.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        (enter, live_error)
    }

    /// The code prompt's second half (password form).
    /// Creating: the requirement line, the repeat field,
    /// the mismatch line. Unlocking: the submit's stated
    /// error. Returns whether Enter asked to submit.
    fn code_prompt_second(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: core::theme::Tokens,
        create: bool,
        live_error: Option<CodeError>,
        reveal_repeat: &mut bool,
    ) -> bool {
        if create {
            ui.add_space(SP_1);
            ui.label(RichText::new(crate::i18n::t("locked.too_short")).size(TEXT_CAPTION).color(
                rgb(if live_error == Some(CodeError::TooShort) { t.danger } else { t.text_faint }),
            ));
            ui.add_space(SP_2);
            code_field_label(ui, t, crate::i18n::t("locked.repeat_hint"));
            let shown = *reveal_repeat;
            let repeat = crate::widgets::text_field_password_reveal(
                ui,
                t,
                &mut self.session.code_entry_repeat,
                "",
                ui.available_width(),
                reveal_repeat,
                &crate::i18n::t(if shown { "locked.hide_code" } else { "locked.show_code" }),
            );
            let enter = repeat.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
            if live_error == Some(CodeError::Mismatch) {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::t("locked.mismatch"))
                        .size(TEXT_CAPTION)
                        .color(rgb(t.danger)),
                );
            }
            enter
        } else {
            if let Some(error) = self.session.code_error {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::t(match error {
                        CodeError::Wrong => "locked.wrong_code",
                        CodeError::Mismatch => "locked.mismatch",
                        CodeError::TooShort => "locked.too_short",
                        CodeError::CreateFailed => "locked.create_failed",
                    }))
                    .size(TEXT_CAPTION)
                    .color(rgb(t.danger)),
                );
            }
            false
        }
    }
}

impl App {
    /// The app lock screen (redesigned 9 Dec
    /// 2026): the whole window is the gate while
    /// `app_locked` holds, and the gate is a quiet centred
    /// column on the app ground, no card: the brand mark,
    /// the title, PIN dots, the numeric dial, Unlock, the
    /// password fallback, and the honest note at the foot.
    /// No cancel: the way out is the code, quitting, or
    /// logging out from another device, and the note says
    /// so plainly. Security is unchanged: the verifier is
    /// hashed, the shell halts before the backend poll
    /// while locked, and a miss clears the entry and counts
    /// the attempt.
    pub(crate) fn draw_app_lock_screen(&mut self, root: &mut egui::Ui) {
        let t = self.shell.tokens;
        let ctx = root.ctx().clone();
        let view_id = egui::Id::unique("app_lock_view");
        let mut view = ctx
            .data(|d| d.get_temp::<(bool, bool)>(view_id))
            .unwrap_or((self.shell.debug.app_lock_password_qa, false));
        let (mut password_mode, mut reveal) = view;
        let mut submit = false;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_panel))).show(
            root,
            |ui| {
                // The gate column scrolls at the minimum
                // window instead of pushing Unlock and the
                // password fallback off the bottom edge: a
                // lock screen whose way out is off-screen is
                // not a gate, it is a trap.
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    submit = self.app_lock_column(ui, t, &ctx, &mut password_mode, &mut reveal);
                });
            },
        );
        view = (password_mode, reveal);
        ctx.data_mut(|d| d.insert_temp(view_id, view));
        if submit {
            self.submit_app_unlock();
        }
    }

    /// The lock column itself: brand, title, dots or
    /// password field, dial, Unlock, fallback toggle and
    /// the honest note, centred in the window. Returns
    /// whether Unlock (or Enter) asked to submit.
    fn app_lock_column(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        ctx: &egui::Context,
        password_mode: &mut bool,
        reveal: &mut bool,
    ) -> bool {
        let mut submit = false;
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        // The dial shrinks on a short or narrow window
        // instead of pushing Unlock off it; the column is
        // the dial's width so every row aligns to it.
        let dial_d = (avail_w - 64.0).min(avail_h - 400.0).clamp(232.0, 312.0);
        let column_w = dial_d.max(280.0);
        let content_h = if *password_mode {
            52.0 + SP_3
                + 34.0
                + SP_1
                + 20.0
                + SP_6
                + 44.0
                + SP_1
                + 18.0
                + SP_3
                + 44.0
                + SP_2
                + 30.0
                + SP_4
                + 40.0
        } else {
            34.0 + SP_1
                + 20.0
                + SP_3
                + 18.0
                + SP_1
                + dial_d
                + 10.0
                + 40.0
                + SP_3
                + 44.0
                + SP_2
                + 30.0
                + SP_4
                + 40.0
        };
        let top = ((avail_h - content_h) / 2.0).max(16.0);
        ui.vertical_centered(|ui| {
            ui.add_space(top);
            ui.allocate_ui_with_layout(
                Vec2::new(column_w, 0.0),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    if *password_mode {
                        // The dial carries the brand at its
                        // centre; the password form heads
                        // with the same mark.
                        brand_mark(ui, t, 52.0);
                        ui.add_space(SP_3);
                    }
                    centered_label(
                        ui,
                        &crate::i18n::t("app_lock.title"),
                        crate::theme::semibold(TEXT_HEADLINE1),
                        rgb(t.text_primary),
                        column_w,
                    );
                    ui.add_space(SP_1);
                    centered_label(
                        ui,
                        &crate::i18n::t(if *password_mode {
                            "app_lock.enter_password"
                        } else {
                            "app_lock.enter_pin"
                        }),
                        egui::FontId::proportional(TEXT_BODY2),
                        rgb(t.text_secondary),
                        column_w,
                    );
                    if *password_mode {
                        ui.add_space(SP_6);
                        let shown = *reveal;
                        let field = crate::widgets::text_field_password_reveal(
                            ui,
                            t,
                            &mut self.session.app_lock_entry,
                            "",
                            column_w,
                            reveal,
                            &crate::i18n::t(if shown {
                                "locked.hide_code"
                            } else {
                                "locked.show_code"
                            }),
                        );
                        if !field.has_focus() {
                            field.request_focus();
                        }
                        if field.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            submit = true;
                        }
                        ui.add_space(SP_1);
                        lock_error_slot(
                            ui,
                            t,
                            self.session.app_lock_error.then(|| {
                                crate::i18n::tf(
                                    "app_lock.wrong",
                                    "count",
                                    &self.session.app_lock_attempts.to_string(),
                                )
                            }),
                        );
                        ui.add_space(SP_3);
                    } else {
                        ui.add_space(SP_3);
                        lock_error_slot(
                            ui,
                            t,
                            self.session.app_lock_error.then(|| {
                                crate::i18n::tf(
                                    "app_lock.wrong",
                                    "count",
                                    &self.session.app_lock_attempts.to_string(),
                                )
                            }),
                        );
                        ui.add_space(SP_1);
                        if pin_keyboard(ctx, &mut self.session.app_lock_entry)
                            && self.session.app_lock_entry.chars().count()
                                >= core::lockcode::MIN_CODE_LEN
                        {
                            submit = true;
                        }
                        let shake = shake_offset(ctx, "app_lock", self.session.app_lock_attempts);
                        draw_pin_dial(
                            ui,
                            t,
                            &mut self.session.app_lock_entry,
                            dial_d,
                            shake,
                            "app_lock",
                        );
                        ui.add_space(SP_3);
                    }
                    let ready =
                        self.session.app_lock_entry.chars().count() >= core::lockcode::MIN_CODE_LEN;
                    if lock_primary_button(ui, t, &crate::i18n::t("locked.unlock"), ready, column_w)
                    {
                        submit = true;
                    }
                    ui.add_space(SP_2);
                    if mode_toggle(
                        ui,
                        t,
                        &crate::i18n::t(if *password_mode {
                            "app_lock.use_pin"
                        } else {
                            "app_lock.use_password"
                        }),
                    ) {
                        *password_mode = !*password_mode;
                        self.session.app_lock_entry.clear();
                        self.session.app_lock_error = false;
                    }
                    ui.add_space(SP_4);
                    centered_label(
                        ui,
                        &crate::i18n::t("app_lock.body"),
                        egui::FontId::proportional(TEXT_CAPTION),
                        rgb(t.text_secondary),
                        column_w,
                    );
                },
            );
        });
        submit
    }
}

/// The password form's header: the shared brand mark
/// beside the title, the same identity the dial carries
/// at its centre.
fn code_prompt_header(ui: &mut egui::Ui, t: core::theme::Tokens, title: &str) -> bool {
    let mut cancel = false;
    ui.horizontal(|ui| {
        brand_mark(ui, t, 34.0);
        ui.add_space(SP_1_5);
        crate::widgets::dialog_title(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
            if close_button(ui, t, rect.center()) {
                cancel = true;
            }
        });
    });
    cancel
}

/// The modal close disc at `center`: hover wash, X glyph,
/// labelled for assistive tech. Returns whether clicked.
fn close_button(ui: &mut egui::Ui, t: core::theme::Tokens, center: egui::Pos2) -> bool {
    let rect = egui::Rect::from_center_size(center, Vec2::splat(36.0));
    let resp =
        ui.interact(rect, egui::Id::unique(("lock_close", center.x as i32)), egui::Sense::click());
    let label = crate::i18n::t("common.close");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    let hov = crate::anim::hover_factor(ui, "lock_close", resp.hovered());
    if hov > 0.001 {
        // The search rung stepped in: panel-alt at partial
        // alpha painted white on the white light dialog.
        let surface = if t.is_light() { t.bg_panel } else { t.bg_app };
        let fill = core::theme::mix(surface, t.bg_search, hov);
        ui.painter().circle_filled(center, 18.0, rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(center, 17.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::X,
        center,
        18.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked()
}

/// A code field's label, set above its field.
fn code_field_label(ui: &mut egui::Ui, t: core::theme::Tokens, text: String) {
    ui.label(
        RichText::new(text)
            .font(crate::theme::semibold(lock::CAPTION_SIZE))
            .color(rgb(t.text_primary)),
    );
    ui.add_space(SP_1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    /// A test app for the code prompt; the asserted frame
    /// comes from settled_prompt past the modal span, so
    /// it paints at its final geometry.
    fn prompt_app(ctx: &egui::Context, prompt: CodePrompt) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(Args::for_test(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.session.code_prompt = Some(prompt);
        app
    }

    fn run_prompt(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_code_prompt(ctx));
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    fn text_bounds(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.job.text == text => {
                // A centre-aligned galley paints centred on
                // its pos, not rightward from it.
                let size = t.galley.size();
                let min = if t.galley.job.halign == egui::Align::Center {
                    egui::Pos2::new(t.pos.x - size.x / 2.0, t.pos.y)
                } else {
                    t.pos
                };
                Some(egui::Rect::from_min_size(min, size))
            }
            _ => None,
        })
    }

    /// The painted bounds of the leaf shapes a card can
    /// be: the glass frame groups its fill, stroke and
    /// shadow in a vec shape, plain fills are rects and
    /// rounded fills are paths.
    fn collect_card_bounds(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.rect),
            egui::Shape::Path(p) => {
                let mut bounds: Option<egui::Rect> = None;
                for point in &p.points {
                    let pt = egui::Rect::from_min_size(*point, egui::Vec2::ZERO);
                    bounds = Some(bounds.map_or(pt, |b| b.union(pt)));
                }
                if let Some(bounds) = bounds {
                    out.push(bounds);
                }
            }
            egui::Shape::Vec(v) => {
                for inner in v {
                    collect_card_bounds(inner, out);
                }
            }
            _ => {}
        }
    }

    /// The whole prompt inside one card: every expected
    /// text painted, and one card-sized shape containing
    /// all of them. The first implementation's header
    /// layout painted the title alone, with no card
    /// around it and nothing after it; that header-only
    /// render is the failure this guards against.
    fn assert_full_card(
        out: &egui::FullOutput,
        keys: &[&str],
        height: std::ops::RangeInclusive<f32>,
    ) {
        let bounds: Vec<egui::Rect> = keys
            .iter()
            .map(|key| {
                let text = crate::i18n::t(key);
                text_bounds(out, &text)
                    .unwrap_or_else(|| panic!("the prompt paints the '{key}' text"))
            })
            .collect();
        let mut candidates = Vec::new();
        for clipped in &out.shapes {
            collect_card_bounds(&clipped.shape, &mut candidates);
        }
        let card = candidates.iter().find(|rect| {
            // The 400 pt dialog class:
            // 352 of content inside the frame's 24 pt padding.
            (380.0..=420.0).contains(&rect.width())
                && height.contains(&rect.height())
                && bounds.iter().all(|b| rect.contains_rect(*b))
        });
        assert!(
            card.is_some(),
            "one card shape contains the whole prompt; bounds {bounds:?}, candidates {:?}",
            candidates.iter().filter(|r| r.width() > 300.0).collect::<Vec<_>>()
        );
    }

    fn settled_prompt(prompt: CodePrompt) -> egui::FullOutput {
        let ctx = egui::Context::default();
        let mut app = prompt_app(&ctx, prompt);
        let mut out = run_prompt(&mut app, &ctx, 0.0);
        for step in 1..=4 {
            out = run_prompt(&mut app, &ctx, f64::from(step) * 0.1);
        }
        out
    }

    #[test]
    fn the_unlock_prompt_paints_its_whole_card() {
        let out = settled_prompt(CodePrompt::OpenFolder);
        assert_full_card(
            &out,
            &[
                "nav.locked",
                "locked.prompt_body",
                "app_lock.use_password",
                "common.cancel",
                "locked.unlock",
            ],
            480.0..=780.0,
        );
    }

    /// the app lock screen paints its whole
    /// gate column: title, PIN prompt, honest body, the
    /// Unlock button and the password fallback.
    #[test]
    fn the_app_lock_screen_paints_its_whole_card() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        app.session.app_locked = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("app-lock-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_app_lock_screen(&mut root);
        });
        out.textures_delta.clear();
        for key in [
            "app_lock.title",
            "app_lock.body",
            "app_lock.enter_pin",
            "locked.unlock",
            "app_lock.use_password",
        ] {
            let text = crate::i18n::t(key);
            assert!(text_bounds(&out, &text).is_some(), "the lock screen paints '{key}'");
        }
    }

    #[test]
    fn the_app_lock_screen_opens_at_the_minimum_window() {
        // 320x480 is the window floor: the gate must paint
        // its title and PIN prompt inside it (the rest of
        // the column scrolls) instead of centring a column
        // taller than the window.
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        app.session.app_locked = true;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 480.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("app-lock-min-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_app_lock_screen(&mut root);
        });
        out.textures_delta.clear();
        for key in ["app_lock.title", "app_lock.enter_pin"] {
            let text = crate::i18n::t(key);
            let bounds = text_bounds(&out, &text)
                .unwrap_or_else(|| panic!("the lock screen paints '{key}' at the minimum window"));
            assert!(screen.contains_rect(bounds), "'{key}' at {bounds:?} inside {screen:?}");
        }
    }

    #[test]
    fn the_create_prompt_paints_its_whole_card() {
        let out = settled_prompt(CodePrompt::CreateThenFolder);
        assert_full_card(
            &out,
            &[
                "locked.create_title",
                "app_lock.create_pin",
                "app_lock.continue",
                "common.cancel",
                "app_lock.use_password",
            ],
            480.0..=780.0,
        );
    }
}
