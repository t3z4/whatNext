//! The lock surfaces: the code prompt modal (the locked
//! folder's gate and the create-code flow) and the full-window
//! app lock screen.
//!
//! Both surfaces speak plainly about what the code is: a local
//! window gate. It stops casual access to the open window; it
//! does not encrypt the archive, and the chat-lock state that
//! syncs to the account carries no code with it (the code
//! never leaves this machine). See core::lockcode for the
//! stored form and the full honesty bounds.

use crate::state::{App, CodeError, CodePrompt};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5};
use eframe::egui::{self, Align2, Margin, RichText, Vec2};

impl App {
    /// The code prompt modal: a centered glass card over the
    /// unified dim, in the house confirmation modal's shape.
    /// Escape or a click on the dim cancels; only the primary
    /// button (or Enter in a field) submits, so the click that
    /// asked can never be the click that opens the gate.
    pub(crate) fn draw_code_prompt(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        if let Some(prompt) = &self.session.code_prompt {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("code_prompt_snap"), prompt.clone()));
        }
        // The fields' show/hide state rides in egui temp
        // data, not the session: it is pure view state, and
        // clearing it once the popup has fully closed (the
        // phase runs out below) means a prompt always opens
        // masked, however the last one was left.
        let reveal_id = egui::Id::unique("code_prompt_reveal");
        let Some(p) = crate::anim::popup_phase(
            ctx,
            "code_prompt",
            self.session.code_prompt.is_some(),
            self.settings.motion,
        ) else {
            ctx.data_mut(|d| d.remove_temp::<(bool, bool)>(reveal_id));
            return;
        };
        let (mut reveal, mut reveal_repeat) =
            ctx.data(|d| d.get_temp::<(bool, bool)>(reveal_id)).unwrap_or_default();
        let exiting = self.session.code_prompt.is_none();
        let Some(prompt) =
            ctx.data(|d| d.get_temp::<CodePrompt>(egui::Id::unique("code_prompt_snap")))
        else {
            return;
        };
        let create = !matches!(prompt, CodePrompt::OpenFolder);
        let mut cancel = false;
        let mut submit = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        egui::Area::new(egui::Id::unique("code_prompt_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().content_rect();
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(p));
                if resp.clicked() && !exiting {
                    cancel = true;
                }
            });
        egui::Area::new(egui::Id::unique("code_prompt"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let frame = crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL)
                    .inner_margin(Margin::symmetric(12, 10))
                    .fill(crate::theme::popup_fill(t));
                frame.show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.add_enabled_ui(!exiting, |ui| {
                        let (title, body) = if create {
                            (
                                crate::i18n::t("locked.create_title"),
                                crate::i18n::t("locked.create_body"),
                            )
                        } else {
                            (crate::i18n::t("nav.locked"), crate::i18n::t("locked.prompt_body"))
                        };
                        code_prompt_header(ui, t, &title);
                        ui.add_space(SP_2);
                        ui.label(RichText::new(body).size(12.0).color(rgb(t.text_secondary)));
                        ui.add_space(SP_2_5);
                        let (enter, live_error) =
                            self.code_prompt_fields(ui, ctx, t, create, &mut reveal);
                        if enter {
                            submit = true;
                        }
                        if self.code_prompt_second(
                            ui,
                            ctx,
                            t,
                            create,
                            live_error,
                            &mut reveal_repeat,
                        ) {
                            submit = true;
                        }
                        ui.add_space(SP_2_5);
                        ui.horizontal(|ui| {
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("common.cancel"),
                                crate::widgets::Btn::Secondary,
                            )
                            .clicked()
                            {
                                cancel = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    // The create button arms only
                                    // when the form validates; the
                                    // unlock button always submits
                                    // (its failure is the inline
                                    // Wrong error, as before).
                                    let enabled = !create
                                        || crate::state::validate_new_code(
                                            &self.session.code_entry,
                                            &self.session.code_entry_repeat,
                                        )
                                        .is_ok();
                                    if crate::widgets::button_enabled(
                                        ui,
                                        t,
                                        &crate::i18n::t(if create {
                                            "locked.create_code"
                                        } else {
                                            "locked.unlock"
                                        }),
                                        crate::widgets::Btn::Primary,
                                        enabled,
                                    )
                                    .clicked()
                                    {
                                        submit = true;
                                    }
                                },
                            );
                        });
                    });
                });
            });
        ctx.data_mut(|d| d.insert_temp(reveal_id, (reveal, reveal_repeat)));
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

    /// The code prompt's first field: its label, the field
    /// itself with its show/hide toggle, and the create
    /// form's live error, computed from what has been typed
    /// (the same checks the submit runs, spoken only about
    /// what has been typed, plus the last submit's error
    /// while both fields are still empty: an empty submit is
    /// the one failure live validation stays silent on).
    /// Returns (Enter in the field asked to submit, the live
    /// error).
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
            .or(if self.session.code_entry.is_empty() && self.session.code_entry_repeat.is_empty() {
                self.session.code_error
            } else {
                None
            })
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
            280.0,
            reveal,
            &crate::i18n::t(if shown { "locked.hide_code" } else { "locked.show_code" }),
        );
        if !field.has_focus() && self.session.code_error.is_none() {
            // Focus the code field on open so the code can
            // be typed at once.
            field.request_focus();
        }
        let enter = field.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        (enter, live_error)
    }

    /// The code prompt's second half. Creating: the
    /// requirement line (faint while it is guidance, the
    /// danger tone once the typed code violates it), the
    /// repeat field with its own toggle, and the mismatch
    /// line. Unlocking: the submit's stated error instead.
    /// Returns whether Enter in the repeat field asked to
    /// submit.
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
            ui.label(
                RichText::new(crate::i18n::t("locked.too_short"))
                    .size(12.0)
                    .color(rgb(if live_error == Some(CodeError::TooShort) {
                        t.danger
                    } else {
                        t.text_faint
                    })),
            );
            ui.add_space(SP_2);
            code_field_label(ui, t, crate::i18n::t("locked.repeat_hint"));
            let shown = *reveal_repeat;
            let repeat = crate::widgets::text_field_password_reveal(
                ui,
                t,
                &mut self.session.code_entry_repeat,
                "",
                280.0,
                reveal_repeat,
                &crate::i18n::t(if shown { "locked.hide_code" } else { "locked.show_code" }),
            );
            let enter = repeat.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
            if live_error == Some(CodeError::Mismatch) {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::t("locked.mismatch"))
                        .size(12.0)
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
                    }))
                    .size(12.0)
                    .color(rgb(t.danger)),
                );
            }
            false
        }
    }

    /// The app lock screen: the whole window while the app is
    /// locked. Backend polling continues behind it (the shell
    /// polls before drawing this), but nothing of the account
    /// shows: no chats, no previews, no names. The recovery for
    /// a forgotten code is stated on the surface: log out to
    /// unlink this device (the chats on the phone are not
    /// affected); the log-out arms on the first click and
    /// fires on the second, the house confirmation discipline
    /// inside the locked surface.
    pub(crate) fn draw_lock_screen(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens();
        let mut submit = false;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_app))).show(
            ui,
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.24).max(24.0));
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), egui::Sense::hover());
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::Lock,
                        rect.center(),
                        44.0,
                        rgb(t.text_secondary),
                        rgb(t.bg_app),
                    );
                    ui.add_space(SP_2);
                    ui.label(
                        RichText::new("whatNext")
                            .font(crate::theme::semibold(19.0))
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(crate::i18n::t("lockscreen.body"))
                            .color(rgb(t.text_secondary)),
                    );
                    ui.add_space(SP_2_5);
                    // The field's frame fills its allocation,
                    // so the allocation is what sets the width:
                    // a fixed 240 pt slot, centered by the
                    // layout, never the whole window.
                    let field = ui
                        .allocate_ui(Vec2::new(240.0, 38.0), |ui| {
                            crate::widgets::text_field_password(
                                ui,
                                t,
                                &mut self.session.code_entry,
                                &crate::i18n::t("locked.code_hint"),
                                240.0,
                            )
                        })
                        .inner;
                    if !field.has_focus() && self.session.code_error.is_none() {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if let Some(error) = self.session.code_error {
                        ui.add_space(SP_1);
                        ui.label(
                            RichText::new(crate::i18n::t(match error {
                                CodeError::Wrong => "locked.wrong_code",
                                _ => "locked.wrong_code",
                            }))
                            .size(12.0)
                            .color(rgb(t.danger)),
                        );
                    }
                    ui.add_space(SP_2);
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("locked.unlock"),
                        crate::widgets::Btn::Primary,
                    )
                    .clicked()
                    {
                        submit = true;
                    }
                    if self.session.live.is_some() {
                        ui.add_space(SP_2_5);
                        ui.label(
                            RichText::new(crate::i18n::t("lockscreen.forgot"))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_1);
                        let label = if self.session.lock_logout_armed {
                            crate::i18n::t("lockscreen.logout_confirm")
                        } else {
                            crate::i18n::t("account.log_out")
                        };
                        if crate::widgets::button(
                            ui,
                            t,
                            &label,
                            if self.session.lock_logout_armed {
                                crate::widgets::Btn::Danger
                            } else {
                                crate::widgets::Btn::Secondary
                            },
                        )
                        .clicked()
                        {
                            if self.session.lock_logout_armed {
                                self.log_out();
                            } else {
                                self.session.lock_logout_armed = true;
                            }
                        }
                    }
                });
            },
        );
        if submit {
            if self.session.lock_code.as_ref().is_some_and(|c| c.verify(&self.session.code_entry)) {
                self.session.app_locked_now = false;
                self.session.lock_logout_armed = false;
                self.session.code_entry.clear();
                self.session.code_error = None;
            } else {
                self.session.code_error = Some(CodeError::Wrong);
            }
        }
    }
}

/// The code prompt's header: the lock badge beside the
/// title, the secret-code pattern (name the gate, then the
/// body under it says what the code protects).
fn code_prompt_header(ui: &mut egui::Ui, t: core::theme::Tokens, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
        let tint = core::theme::mix(t.accent, t.bg_panel, 0.82);
        ui.painter().rect_filled(rect, 10.0, rgb(tint));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Lock,
            rect.center(),
            19.0,
            rgb(t.accent),
            rgb(tint),
        );
        ui.add_space(SP_1_5);
        ui.label(RichText::new(title).size(15.0).strong());
    });
}

/// A code field's label, set above its field (the field
/// itself carries no hint text; the label is the name).
fn code_field_label(ui: &mut egui::Ui, t: core::theme::Tokens, text: String) {
    ui.label(
        RichText::new(text).font(crate::theme::semibold(12.5)).color(rgb(t.text_primary)),
    );
    ui.add_space(SP_1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    /// A test app with the popup motion off, so the code
    /// prompt paints at its final geometry in the first
    /// frames (the harness shape of the picker tests).
    fn prompt_app(ctx: &egui::Context, prompt: CodePrompt) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(Args::for_test(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.settings.motion = crate::motion::MotionSetting::Off;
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
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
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
            (320.0..=380.0).contains(&rect.width())
                && height.contains(&rect.height())
                && bounds.iter().all(|b| rect.contains_rect(*b))
        });
        assert!(card.is_some(), "one card shape contains the whole prompt");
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
                "locked.code_hint",
                "common.cancel",
                "locked.unlock",
            ],
            190.0..=340.0,
        );
    }

    #[test]
    fn the_create_prompt_paints_its_whole_card() {
        let out = settled_prompt(CodePrompt::CreateThenFolder);
        assert_full_card(
            &out,
            &[
                "locked.create_title",
                "locked.create_body",
                "locked.new_code_hint",
                "locked.too_short",
                "locked.repeat_hint",
                "common.cancel",
                "locked.create_code",
            ],
            290.0..=470.0,
        );
    }
}
