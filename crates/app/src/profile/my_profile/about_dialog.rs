//! The About modal: preset thoughts, duration
//! choices, and the dialog itself.

use super::*;

/// The About dialog's duration choices, in seconds; `None`
/// is "until I change it", the native last choice.
const ABOUT_DURATIONS: [(Option<u64>, &str); 6] = [
    (Some(3_600), "profile.my_about_dur_1h"),
    (Some(14_400), "profile.my_about_dur_4h"),
    (Some(28_800), "profile.my_about_dur_8h"),
    (Some(86_400), "profile.my_about_dur_1d"),
    (Some(604_800), "profile.my_about_dur_1w"),
    (None, "profile.my_about_duration"),
];

/// The native preset thoughts: emoji plus label key.
const ABOUT_PRESETS: [(&str, &str); 5] = [
    ("\u{1F7E2}", "profile.my_about_preset_available"),
    ("\u{23F0}", "profile.my_about_preset_slow"),
    ("\u{1F973}", "profile.my_about_preset_friends"),
    ("\u{2708}\u{FE0F}", "profile.my_about_preset_traveling"),
    ("\u{1F525}", "profile.my_about_preset_exciting"),
];

fn about_dlg_get<T: Clone + Send + Sync + 'static>(ui: &egui::Ui, key: &str) -> Option<T> {
    ui.data_mut(|d| d.get_persisted::<T>(egui::Id::unique(key)))
}

fn about_dlg_set<T: Clone + Send + Sync + 'static>(ui: &egui::Ui, key: &str, value: T) {
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique(key), value));
}

/// Opens the About dialog seeded from the current buffers.
pub(super) fn open_about_dialog(ui: &mut egui::Ui, state: &MyProfileState) {
    about_dlg_set(ui, "about_dlg_open", true);
    about_dlg_set(ui, "about_dlg_text", state.about.clone());
    about_dlg_set(ui, "about_dlg_emoji", state.about_emoji.clone());
    about_dlg_set(ui, "about_dlg_expiry", state.about_expiry_secs.map(|s| s as i64).unwrap_or(-1));
    about_dlg_set(ui, "about_dlg_emoji_open", false);
    about_dlg_set(ui, "about_dlg_dur_open", false);
}

/// The duration subline under the About row and inside the
/// dialog: "Until I change it", or the until moment in the
/// native form ("Until Thursday at 12.15").
pub(super) fn about_duration_line(expiry_secs: Option<u64>) -> String {
    match expiry_secs {
        None => crate::i18n::t("profile.my_about_duration"),
        Some(secs) => {
            let until = crate::state::now_unix() as i64 + secs as i64;
            let day = crate::live::local_day(until);
            let weekday = crate::i18n::weekday_name(((day + 4).rem_euclid(7)) as u32);
            crate::i18n::tf("profile.my_about_until", "weekday", &weekday)
                .replace("{time}", &crate::live::fmt_time(until))
        }
    }
}

/// The About modal, sliced to the native dialog: scrim,
/// X plus title, emoji button beside the rounded thought
/// input with clear button and 0/50 counter, the visibility
/// row, the duration outlined dropdown with its until
/// line, the preset list, and the confirm check FAB.
/// Confirming writes the buffers and raises the save
/// intent; the emoji and duration ride the same save.
pub(super) fn draw_about_dialog(
    ui: &mut egui::Ui,
    t: Tokens,
    state: &mut MyProfileState,
    rows: MyProfileRows<'_>,
    intents: &mut MyProfileIntents,
) {
    if state.about_dialog_seed {
        state.about_dialog_seed = false;
        open_about_dialog(ui, state);
    }
    if !about_dlg_get::<bool>(ui, "about_dlg_open").unwrap_or(false) {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut text = about_dlg_get::<String>(ui, "about_dlg_text").unwrap_or_default();
    let mut emoji = about_dlg_get::<String>(ui, "about_dlg_emoji").unwrap_or_default();
    let expiry_raw = about_dlg_get::<i64>(ui, "about_dlg_expiry").unwrap_or(-1);
    let mut expiry: Option<u64> = (expiry_raw >= 0).then_some(expiry_raw as u64);
    let mut emoji_open = about_dlg_get::<bool>(ui, "about_dlg_emoji_open").unwrap_or(false);
    let mut dur_open = about_dlg_get::<bool>(ui, "about_dlg_dur_open").unwrap_or(false);
    let mut close = false;
    let mut confirm = false;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if crate::widgets::dialog_backdrop(&ctx, "about_dialog", t, 1.0) {
        close = true;
    }
    egui::Area::new(egui::Id::unique("about_dialog"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            crate::widgets::dialog_frame(t).show(ui, |ui| {
                // The shared dialog width already clamps to
                // the window; forcing a wider floor painted
                // the dialog past both edges at the minimum
                // window. The column scrolls inside the frame
                // on short windows so the confirm check stays
                // reachable.
                ui.set_width(crate::widgets::dialog_content_width(&ctx));
                // Short windows scroll the column (see the
                // lock prompt for why roomy ones draw plain).
                let mut content = |ui: &mut egui::Ui| {
                        ui.horizontal(|ui| {
                            if crate::widgets::icon_button(
                                ui,
                                t,
                                Icon::X,
                                32.0,
                                &crate::i18n::t("common.cancel"),
                                None,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                            ui.add_space(SP_1);
                            ui.label(
                                RichText::new(crate::i18n::t("profile.my_about_dialog_title"))
                                    .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
                            );
                        });
                        ui.add_space(SP_2_5);
                        ui.horizontal(|ui| {
                            // Emoji button: the chosen emoji, or the
                            // green smiley while none is chosen.
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::click());
                            ui.painter().rect_stroke(
                                rect,
                                egui::CornerRadius::same(crate::theme::RADIUS_SMALL),
                                Stroke::new(1.0_f32, rgb(t.border)),
                                egui::StrokeKind::Inside,
                            );
                            if emoji.trim().is_empty() {
                                crate::icons::draw(
                                    ui.painter(),
                                    Icon::Smile,
                                    rect.center(),
                                    26.0,
                                    rgb(t.accent),
                                    rgb(t.bg_panel),
                                );
                            } else {
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    emoji.trim(),
                                    egui::FontId::proportional(24.0),
                                    rgb(t.text_primary),
                                );
                            }
                            let emoji_label = crate::i18n::t("profile.my_about_prompt");
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    true,
                                    emoji_label.clone(),
                                )
                            });
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                emoji_open = !emoji_open;
                                dur_open = false;
                            }
                            ui.add_space(SP_1);
                            let field_w = (ui.available_width() - 4.0).max(120.0);
                            let resp = text_field(
                                ui,
                                t,
                                &mut text,
                                &crate::i18n::t("profile.my_about_prompt"),
                                field_w,
                            );
                            let _ = resp;
                        });
                        // 50-character cap, counted in chars like the
                        // native counter.
                        if text.chars().count() > 50 {
                            text = text.chars().take(50).collect();
                        }
                        {
                            let width = ui.available_width();
                            let (rect, _) = ui
                                .allocate_exact_size(Vec2::new(width, 16.0), egui::Sense::hover());
                            ui.painter().text(
                                egui::Pos2::new(rect.right(), rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                format!("{}/50", text.chars().count()),
                                egui::FontId::proportional(12.0),
                                rgb(t.text_secondary),
                            );
                        }
                        if emoji_open {
                            ui.add_space(SP_1);
                            egui::ScrollArea::vertical()
                                .max_height(160.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for group in crate::rich_ui::emoji::GROUPS {
                                            for (glyph, _) in group.emoji {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(*glyph).size(20.0),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    emoji = (*glyph).to_owned();
                                                    emoji_open = false;
                                                }
                                            }
                                        }
                                    });
                                });
                        }
                        ui.add_space(SP_2_5);
                        // Visibility row: lock, label, audience, chevron.
                        // No read-back yet means the audience is
                        // unknown, not "My contacts": naming an
                        // audience the app has not read would state
                        // a privacy setting it cannot prove.
                        let visibility = rows.about_visibility.map(str::to_owned);
                        let width = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(width, 44.0), egui::Sense::click());
                        let cy = rect.center().y;
                        crate::icons::draw(
                            ui.painter(),
                            Icon::Lock,
                            egui::Pos2::new(rect.left() + 12.0, cy),
                            20.0,
                            rgb(t.text_secondary),
                            rgb(t.bg_panel),
                        );
                        let vis_text = match &visibility {
                            Some(audience) => {
                                crate::i18n::tf("profile.my_about_visibility", "audience", audience)
                            }
                            None => crate::i18n::t("profile.my_about_visibility_unknown"),
                        };
                        ui.painter().text(
                            egui::Pos2::new(rect.left() + 40.0, cy),
                            egui::Align2::LEFT_CENTER,
                            vis_text.clone(),
                            egui::FontId::proportional(14.0),
                            rgb(t.text_secondary),
                        );
                        crate::icons::draw(
                            ui.painter(),
                            Icon::ChevronRight,
                            egui::Pos2::new(rect.right() - 12.0, cy),
                            18.0,
                            rgb(t.text_secondary),
                            rgb(t.bg_panel),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, vis_text.clone())
                        });
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            intents.open_about_visibility = true;
                            close = true;
                        }
                        ui.add_space(SP_1);
                        // Duration dropdown.
                        let dur_label = ABOUT_DURATIONS
                            .iter()
                            .find(|(secs, _)| *secs == expiry)
                            .map(|(_, key)| crate::i18n::t(key))
                            .unwrap_or_else(|| crate::i18n::t("profile.my_about_duration"));
                        ui.horizontal(|ui| {
                            crate::icons::draw(
                                ui.painter(),
                                Icon::Schedule,
                                ui.cursor().min + Vec2::new(12.0, 24.0),
                                20.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel),
                            );
                            ui.add_space(40.0);
                            let field_w = (ui.available_width() - 4.0).max(120.0);
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(field_w, 48.0),
                                egui::Sense::click(),
                            );
                            ui.painter().rect_stroke(
                                rect,
                                egui::CornerRadius::same(crate::theme::RADIUS_SMALL),
                                Stroke::new(1.0_f32, rgb(t.border)),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                egui::Pos2::new(rect.left() + 12.0, rect.top() + 8.0),
                                egui::Align2::LEFT_TOP,
                                crate::i18n::t("profile.my_about_duration_label"),
                                egui::FontId::proportional(11.0),
                                rgb(t.text_secondary),
                            );
                            ui.painter().text(
                                egui::Pos2::new(rect.left() + 12.0, rect.center().y + 6.0),
                                egui::Align2::LEFT_CENTER,
                                dur_label.clone(),
                                egui::FontId::proportional(15.0),
                                rgb(t.text_primary),
                            );
                            crate::icons::draw(
                                ui.painter(),
                                Icon::ChevronDown,
                                egui::Pos2::new(rect.right() - 16.0, rect.center().y),
                                18.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel),
                            );
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    true,
                                    dur_label.clone(),
                                )
                            });
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                dur_open = !dur_open;
                                emoji_open = false;
                            }
                        });
                        if dur_open {
                            for (secs, key) in ABOUT_DURATIONS {
                                let selected = secs == expiry;
                                let label = crate::i18n::t(key);
                                let width = ui.available_width();
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(width, 40.0),
                                    egui::Sense::click(),
                                );
                                if selected {
                                    ui.painter().rect_filled(
                                        rect,
                                        egui::CornerRadius::same(crate::theme::RADIUS_SMALL),
                                        rgb(t.bg_panel_alt),
                                    );
                                }
                                ui.painter().text(
                                    egui::Pos2::new(rect.left() + 52.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    label,
                                    egui::FontId::proportional(15.0),
                                    rgb(t.text_primary),
                                );
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    expiry = secs;
                                    dur_open = false;
                                }
                            }
                        }
                        ui.add_space(SP_1);
                        ui.horizontal(|ui| {
                            ui.add_space(52.0);
                            ui.label(
                                RichText::new(about_duration_line(expiry))
                                    .size(13.0)
                                    .color(rgb(t.text_secondary)),
                            );
                        });
                        ui.add_space(SP_2_5);
                        crate::widgets::soft_separator(ui, t);
                        ui.add_space(SP_1);
                        for (glyph, key) in ABOUT_PRESETS {
                            let label = crate::i18n::t(key);
                            let width = ui.available_width();
                            let (rect, resp) = ui
                                .allocate_exact_size(Vec2::new(width, 48.0), egui::Sense::click());
                            let hov = crate::anim::hover_factor(
                                ui,
                                ("about_preset", key),
                                resp.hovered(),
                            );
                            if hov > 0.001 {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(crate::theme::RADIUS_SMALL),
                                    rgb(t.bg_panel_alt),
                                );
                            }
                            ui.painter().text(
                                egui::Pos2::new(rect.left() + 20.0, rect.center().y),
                                egui::Align2::CENTER_CENTER,
                                glyph,
                                egui::FontId::proportional(20.0),
                                rgb(t.text_primary),
                            );
                            ui.painter().text(
                                egui::Pos2::new(rect.left() + 52.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label.clone(),
                                egui::FontId::proportional(15.0),
                                rgb(t.text_primary),
                            );
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone())
                            });
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                emoji = glyph.to_owned();
                                text = label;
                            }
                        }
                        ui.add_space(SP_2_5);
                        {
                            let width = ui.available_width();
                            let (row, _) = ui
                                .allocate_exact_size(Vec2::new(width, 52.0), egui::Sense::hover());
                            let rect = egui::Rect::from_min_size(
                                egui::Pos2::new(row.right() - 52.0, row.top()),
                                Vec2::splat(52.0),
                            );
                            let resp = ui.interact(
                                rect,
                                egui::Id::unique("about_confirm"),
                                egui::Sense::click(),
                            );
                            ui.painter().circle_filled(rect.center(), 26.0, rgb(t.accent));
                            crate::icons::draw(
                                ui.painter(),
                                Icon::Check,
                                rect.center(),
                                24.0,
                                rgb(t.on_accent()),
                                rgb(t.accent),
                            );
                            let confirm_label = crate::i18n::t("common.save");
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    true,
                                    confirm_label.clone(),
                                )
                            });
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                confirm = true;
                            }
                        }
                };
                if ctx.content_rect().height() < 760.0 {
                    egui::ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() - 96.0).max(240.0))
                        .auto_shrink([false, true])
                        .show(ui, &mut content);
                } else {
                    content(ui);
                }
            });
        });
    about_dlg_set(ui, "about_dlg_text", text.clone());
    about_dlg_set(ui, "about_dlg_emoji", emoji.clone());
    about_dlg_set(ui, "about_dlg_expiry", expiry.map(|s| s as i64).unwrap_or(-1));
    about_dlg_set(ui, "about_dlg_emoji_open", emoji_open);
    about_dlg_set(ui, "about_dlg_dur_open", dur_open);
    if confirm {
        state.about = text.trim().to_owned();
        state.about_emoji = emoji.trim().to_owned();
        state.about_expiry_secs = expiry;
        state.about_dirty = true;
        intents.save = true;
        close = true;
    }
    if close {
        about_dlg_set(ui, "about_dlg_open", false);
    }
}
