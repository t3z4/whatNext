//! The Custom Theme page: a whatNext settings surface,
//! separate from the WhatsApp settings rows, laid out
//! with the native chat-theme anatomy the owner pointed
//! at: a Theme section whose cards preview the wallpaper
//! and bubbles live, a See all pill, the WhatsApp doodle
//! toggle card, and a Customize section with chat-bubble
//! and wallpaper rows. The native tables are the default
//! and stay exact while the opt-in switch is off; picking
//! a card turns the directed choice on, Reset returns to
//! native. Layout and wording stay native either way.

use super::*;
use crate::tokens;
use core::theme::{mix, AccentChoice, CustomTheme, Rgb};

/// One theme card's width in the three-card row: the row
/// width minus the two gaps between cards, shared three
/// ways and capped at the reference card size. There is
/// no floor: a floor wider than the row (the old 96 px
/// minimum in a 216 px single-pane column) pushed the
/// third card past the page edge instead of shrinking
/// the previews to the room there is.
fn theme_card_width(row_w: f32, gap: f32) -> f32 {
    ((row_w - gap * 2.0) / 3.0).clamp(0.0, 240.0)
}

pub(super) fn page_custom_theme(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let before = app.settings.custom_theme.clone();
    let doodle_before = app.settings.chat_doodle;
    let native = if app.shell.theme_choice.resolve(true) == ThemeId::Dark {
        core::theme::Tokens::native_dark()
    } else {
        core::theme::Tokens::native_light()
    };
    // The preview paints the candidate as if enabled, so
    // the choices are visible before the switch is on.
    let candidate_theme = CustomTheme { enabled: true, ..app.settings.custom_theme.clone() };
    let (candidate, warnings) = candidate_theme.apply(native);

    theme_cards_section(app, ui, t, &native);
    doodle_card(app, ui, t);
    customize_section(app, ui, t, candidate);
    custom_theme_preview(ui, t, candidate);
    contrast_warnings(ui, t, &warnings);
    custom_theme_radius(app, ui, t);
    custom_theme_advanced(app, ui, t);
    custom_theme_reset(app, ui, t);

    if app.settings.custom_theme != before || app.settings.chat_doodle != doodle_before {
        // Live apply, then persist: the whole app
        // repaints in the candidate colors this frame.
        app.apply_theme_choice(ui.ctx());
        app.persist_settings_or_notice();
    }
}

/// The Theme header: title and change line on the left,
/// the See all pill on the right, then the card grid.
fn theme_cards_section(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    native: &core::theme::Tokens,
) {
    let see_all_id = egui::Id::unique("custom_theme_see_all");
    let row_two_selected = app.settings.custom_theme.gradient_enabled
        || matches!(app.settings.custom_theme.accent, AccentChoice::Orange | AccentChoice::Pink);
    let mut expanded =
        ui.ctx().data_mut(|d| d.get_temp::<bool>(see_all_id).unwrap_or(row_two_selected));
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("custom_theme.theme"))
                    .font(crate::theme::semibold(tokens::TEXT_BODY))
                    .color(rgb(t.text_primary)),
            );
            ui.label(
                RichText::new(crate::i18n::t("custom_theme.theme_sub"))
                    .size(tokens::TEXT_BODY2)
                    .color(rgb(t.text_secondary)),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if expanded {
                crate::i18n::t("custom_theme.see_less")
            } else {
                crate::i18n::t("custom_theme.see_all")
            };
            if crate::widgets::button(ui, t, &label, crate::widgets::Btn::Secondary).clicked() {
                expanded = !expanded;
                ui.ctx().data_mut(|d| d.insert_temp(see_all_id, expanded));
            }
        });
    });
    ui.add_space(SP_3);

    // Five accent cards plus the gradient card. Collapsed
    // shows the first row, See all unfolds the rest, the
    // native page's own disclosure.
    let choices: Vec<Option<AccentChoice>> =
        AccentChoice::ALL.iter().map(|c| Some(*c)).chain([None]).collect();
    let shown = if expanded { choices.len() } else { 3 };
    let gap = SP_3;
    let card_w = theme_card_width(ui.available_width(), gap);
    let card_h = card_w * 0.72;
    for row in choices[..shown].chunks(3) {
        ui.horizontal(|ui| {
            for (i, choice) in row.iter().enumerate() {
                if i > 0 {
                    ui.add_space(gap);
                }
                theme_card(app, ui, t, native, *choice, Vec2::new(card_w, card_h));
            }
        });
        ui.add_space(gap);
    }
    if app.settings.custom_theme.gradient_enabled {
        hex_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.gradient_from"),
            &mut app.settings.custom_theme.gradient_from,
        );
        hex_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.gradient_to"),
            &mut app.settings.custom_theme.gradient_to,
        );
    }
    ui.add_space(SP_2);
}

/// One theme card: the wallpaper ground tinted toward the
/// accent, doodle over it when the doodle is on, an
/// incoming and an outgoing bubble mock, and the selected
/// border with its check disc. Picking a card applies it.
fn theme_card(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    native: &core::theme::Tokens,
    choice: Option<AccentChoice>,
    size: Vec2,
) {
    let theme = &app.settings.custom_theme;
    // The current choice wears the check even while the
    // opt-in switch is off: green is the native theme in
    // use, the way the native page marks its current card.
    let selected = match choice {
        Some(c) => theme.accent == c && !theme.gradient_enabled,
        None => theme.gradient_enabled,
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    // Hover lift: the card grows a breath toward the
    // pointer on the hover spring, so picking a theme
    // feels like handling the card, not a flat tile.
    let hov = crate::anim::hover_factor(
        ui,
        ("custom_theme_card", choice.map(|c| c as u8).unwrap_or(9)),
        response.hovered(),
    );
    let rect = rect.expand(hov * 2.0);
    let painter = ui.painter();
    let dark = !native.is_light();
    let accent = choice.map_or_else(
        || {
            theme
                .gradient()
                .map_or(AccentChoice::Purple.rgb(native), core::theme::Gradient::midpoint)
        },
        |c| c.rgb(native),
    );
    let wallpaper = if choice == Some(AccentChoice::Green) {
        native.bg_chat
    } else {
        mix(native.bg_chat, accent, if dark { 0.16 } else { 0.20 })
    };
    let radius = CornerRadius::same(t.radius.panel);
    painter.rect_filled(rect, radius, rgb(wallpaper));
    if app.settings.chat_doodle {
        let clipped = painter.with_clip_rect(rect);
        crate::doodle::paint(&clipped, rect, dark);
    }
    // Incoming bubble, top left; outgoing, right and lower.
    let bw = size.x * 0.42;
    let bh = (size.y * 0.20).max(14.0);
    let incoming = egui::Rect::from_min_size(
        Pos2::new(rect.left() + size.x * 0.10, rect.top() + size.y * 0.16),
        Vec2::new(bw, bh),
    );
    painter.rect_filled(incoming, CornerRadius::same(t.radius.bubble), rgb(native.bubble_in));
    let outgoing = egui::Rect::from_min_size(
        Pos2::new(rect.right() - size.x * 0.10 - bw, rect.top() + size.y * 0.44),
        Vec2::new(bw, bh),
    );
    match (choice, theme.gradient()) {
        (None, Some(gradient)) => {
            crate::theme::paint_gradient_rounded_rect(painter, outgoing, t.radius.bubble, gradient);
        }
        (None, None) => {
            let gradient = core::theme::Gradient {
                from: AccentChoice::Purple.rgb(native),
                to: AccentChoice::Pink.rgb(native),
            };
            crate::theme::paint_gradient_rounded_rect(painter, outgoing, t.radius.bubble, gradient);
        }
        (Some(AccentChoice::Green), _) => {
            painter.rect_filled(
                outgoing,
                CornerRadius::same(t.radius.bubble),
                rgb(native.bubble_out),
            );
        }
        (Some(_), _) => {
            let bubble = mix(native.bg_panel, accent, if dark { 0.42 } else { 0.24 });
            painter.rect_filled(outgoing, CornerRadius::same(t.radius.bubble), rgb(bubble));
        }
    }
    if hov > 0.001 && !selected {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.5_f32, rgb(core::theme::mix(t.border, t.accent, hov))),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(2.0_f32, rgb(t.text_primary)),
            egui::StrokeKind::Inside,
        );
        let center = Pos2::new(rect.center().x, rect.bottom() - 18.0);
        painter.circle_filled(center, 11.0, rgb(t.text_primary));
        crate::icons::draw(
            painter,
            crate::icons::Icon::Check,
            center,
            14.0,
            rgb(t.bg_panel),
            rgb(t.text_primary),
        );
    }
    let name = crate::i18n::t(match choice {
        Some(AccentChoice::Green) => "custom_theme.accent_green",
        Some(AccentChoice::Blue) => "custom_theme.accent_blue",
        Some(AccentChoice::Purple) => "custom_theme.accent_purple",
        Some(AccentChoice::Orange) => "custom_theme.accent_orange",
        Some(AccentChoice::Pink) => "custom_theme.accent_pink",
        None => "custom_theme.gradient",
    });
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name.clone())
    });
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked() {
        match choice {
            Some(c) => {
                app.settings.custom_theme.accent = c;
                app.settings.custom_theme.gradient_enabled = false;
            }
            None => {
                app.settings.custom_theme.gradient_enabled = true;
                if app.settings.custom_theme.gradient().is_none() {
                    app.settings.custom_theme.gradient_from = "#7C3AED".to_owned();
                    app.settings.custom_theme.gradient_to = "#DB2777".to_owned();
                }
            }
        }
        app.settings.custom_theme.enabled = true;
    }
}

/// The WhatsApp doodle toggle card, wired to the same
/// chat_doodle setting the conversation paints from.
fn doodle_card(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(t.radius.panel), rgb(t.bg_search));
    crate::icons::draw(
        painter,
        crate::icons::Icon::Smile,
        Pos2::new(rect.left() + 28.0, rect.center().y),
        22.0,
        rgb(t.text_secondary),
        rgb(t.bg_search),
    );
    let doodle_label = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t("custom_theme.doodle"),
        FontId::proportional(16.0),
        (width - 56.0 - crate::widgets::SWITCH_W - 24.0).max(0.0),
    );
    painter.text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        doodle_label,
        FontId::proportional(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let srect = egui::Rect::from_min_size(
        Pos2::new(
            rect.right() - 16.0 - crate::widgets::SWITCH_W,
            rect.center().y - crate::widgets::SWITCH_H / 2.0,
        ),
        Vec2::new(crate::widgets::SWITCH_W, crate::widgets::SWITCH_H),
    );
    crate::widgets::switch_hosted(
        ui,
        srect,
        t,
        app.settings.chat_doodle,
        &response,
        &crate::i18n::t("custom_theme.doodle"),
    );
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.settings.chat_doodle = !app.settings.chat_doodle;
    }
    ui.add_space(SP_4);
}

/// The Customize section: chat-bubble and wallpaper rows
/// with their live swatches, each unfolding its hex
/// fields, and the opt-in switch closing the section.
fn customize_section(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    candidate: core::theme::Tokens,
) {
    group_label(ui, t, &crate::i18n::t("custom_theme.customize"));
    if customize_row(
        ui,
        t,
        crate::icons::Icon::Chat,
        &crate::i18n::t("custom_theme.chat_bubble"),
        "custom_theme_expand_bubble",
        |painter, rect| {
            painter.circle_filled(rect.center(), 14.0, rgb(candidate.bubble_out));
        },
    ) {
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.bubble_in"),
            &mut app.settings.custom_theme.bubble_in,
        );
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.bubble_out"),
            &mut app.settings.custom_theme.bubble_out,
        );
    }
    if customize_row(
        ui,
        t,
        crate::icons::Icon::Image,
        &crate::i18n::t("custom_theme.wallpaper"),
        "custom_theme_expand_wallpaper",
        |painter, rect| {
            let thumb = egui::Rect::from_center_size(rect.center(), Vec2::new(40.0, 28.0));
            painter.rect_filled(thumb, CornerRadius::same(t.radius.micro), rgb(candidate.bg_chat));
            if app.settings.chat_doodle {
                let clipped = painter.with_clip_rect(thumb);
                crate::doodle::paint(&clipped, thumb, !candidate.is_light());
            }
        },
    ) {
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.surface"),
            &mut app.settings.custom_theme.surface,
        );
    }
    switch_row_with(
        ui,
        t,
        &crate::i18n::t("custom_theme.enable"),
        &crate::i18n::t("custom_theme.enable_sub"),
        &mut app.settings.custom_theme.enabled,
    );
    ui.add_space(SP_4);
}

/// One Customize row; returns whether it stands unfolded.
fn customize_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    label: &str,
    expand_key: &'static str,
    swatch: impl FnOnce(&egui::Painter, egui::Rect),
) -> bool {
    let id = egui::Id::unique(expand_key);
    let mut expanded = ui.ctx().data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::click());
    let painter = ui.painter();
    crate::icons::draw(
        painter,
        icon,
        Pos2::new(rect.left() + 16.0, rect.center().y),
        22.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    let shown = crate::widgets::ellipsize(
        ui,
        label,
        FontId::proportional(16.0),
        (width - 48.0 - 64.0).max(0.0),
    );
    painter.text(
        Pos2::new(rect.left() + 48.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        shown,
        FontId::proportional(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let swatch_rect = egui::Rect::from_min_size(
        Pos2::new(rect.right() - 56.0, rect.center().y - 16.0),
        Vec2::new(48.0, 32.0),
    );
    swatch(painter, swatch_rect);
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        expanded = !expanded;
        ui.ctx().data_mut(|d| d.insert_temp(id, expanded));
    }
    expanded
}

fn custom_theme_preview(ui: &mut egui::Ui, t: core::theme::Tokens, candidate: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.preview"));
    settings_card(ui, t, |ui| {
        paint_preview(ui, candidate);
    });
}

fn custom_theme_radius(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.radius"));
    settings_card(ui, t, |ui| {
        let mut scale = app.settings.custom_theme.radius_scale();
        ui.horizontal_wrapped(|ui| {
            for (label_key, preset) in [
                ("custom_theme.radius_sharp", 0.5_f32),
                ("custom_theme.radius_native", 1.0),
                ("custom_theme.radius_soft", 1.5),
                ("custom_theme.radius_round", 2.0),
            ] {
                let selected = (scale - preset).abs() < 0.01;
                let kind = if selected {
                    crate::widgets::Btn::Primary
                } else {
                    crate::widgets::Btn::Secondary
                };
                if crate::widgets::button(ui, t, &crate::i18n::t(label_key), kind).clicked() {
                    scale = preset;
                }
                ui.add_space(SP_2);
            }
        });
        ui.add_space(SP_2);
        radius_scale_slider(ui, t, &mut scale);
        app.settings.custom_theme.radius_scale_x100 = (scale * 100.0).round() as u16;
    });
}

/// The radius scale slider in the native slider anatomy:
/// the label and the standing value on one line, a 4 pt
/// rounded track under them filled in the accent up to a
/// 20 pt thumb. The stock egui slider wore the toolkit
/// rail, handle and value box. Dragging or tapping the
/// track moves the value in the same 0.05 steps; the
/// arrow keys step it while the track holds focus.
fn radius_scale_slider(ui: &mut egui::Ui, t: core::theme::Tokens, scale: &mut f32) {
    let label = crate::i18n::t("custom_theme.radius_scale");
    ui.horizontal(|ui| {
        ui.label(RichText::new(&label).size(tokens::settings::ROW_SIZE).color(rgb(t.text_primary)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{scale:.2}"))
                    .size(tokens::settings::META_SIZE)
                    .color(rgb(t.text_secondary)),
            );
        });
    });
    let width = ui.available_width();
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*scale), &label));
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.center().y - 2.0),
        egui::pos2(rect.right() - 10.0, rect.center().y + 2.0),
    );
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let f = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            *scale = ((0.25 + f * 1.75) / 0.05).round() * 0.05;
        }
    }
    if resp.has_focus() {
        let step = ui.input(|i| {
            let mut step = 0.0;
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp) {
                step += 0.05;
            }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown) {
                step -= 0.05;
            }
            step
        });
        if step != 0.0 {
            *scale = (*scale + step).clamp(0.25, 2.0);
        }
    }
    let thumb_x = track.left() + track.width() * (((*scale - 0.25) / 1.75).clamp(0.0, 1.0));
    ui.painter().rect_filled(track, egui::CornerRadius::same(2), rgb(t.bg_search));
    let filled = egui::Rect::from_min_max(track.min, egui::pos2(thumb_x, track.bottom()));
    ui.painter().rect_filled(filled, egui::CornerRadius::same(2), rgb(t.accent));
    let thumb = egui::pos2(thumb_x, rect.center().y);
    ui.painter().circle_filled(thumb, 10.0, rgb(t.accent));
    ui.painter().circle_stroke(thumb, 10.0, egui::Stroke::new(2.0_f32, rgb(t.bg_panel)));
    if resp.has_focus() {
        ui.painter().circle_stroke(thumb, 13.0, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// The contrast warnings, directly under the preview they
/// describe: a gradient or hex choice that breaks a pair
/// is named where the user just made the choice, not
/// buried in the advanced section below.
fn contrast_warnings(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    warnings: &[core::theme::ContrastWarning],
) {
    for warning in warnings {
        ui.label(
            RichText::new(
                crate::i18n::tf(
                    "custom_theme.contrast_warning",
                    "pair",
                    &crate::i18n::t(&format!("custom_theme.pair_{}", warning.pair)),
                )
                .replace("{ratio}", &format!("{:.1}", f32::from(warning.ratio_x100) / 100.0)),
            )
            .size(tokens::settings::META_SIZE)
            .color(rgb(t.danger)),
        );
    }
    if !warnings.is_empty() {
        ui.add_space(SP_2);
    }
}

fn custom_theme_advanced(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.advanced"));
    settings_card(ui, t, |ui| {
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.text_primary"),
            &mut app.settings.custom_theme.text_primary,
        );
    });
}

fn custom_theme_reset(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    // A real container, not floating text: settings_card is
    // air alone, so the reset action rides a bordered card
    // row like every other settings group.
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(t.radius.panel))
        .stroke(egui::Stroke::new(1.0, rgb(t.border)))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::t("custom_theme.reset"))
                        .size(tokens::settings::ROW_SIZE)
                        .color(rgb(t.text_primary)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("custom_theme.reset"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                    {
                        app.settings.custom_theme = CustomTheme::default();
                    }
                });
            });
        });
    ui.add_space(SP_4);
    ui.add_space(SP_4);
}

/// One hex input with its validation error state: an
/// unparseable value paints the danger line under the
/// field and applies nothing.
fn hex_field(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(tokens::TEXT_BODY2));
        ui.add_space(SP_2);
        crate::widgets::text_field(ui, t, value, "#RRGGBB", 140.0);
        if let Ok(color) = Rgb::parse_hex(value) {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(t.radius.micro), rgb(color));
        }
    });
    if !value.trim().is_empty() && Rgb::parse_hex(value).is_err() {
        ui.label(
            RichText::new(crate::i18n::t("custom_theme.hex_error"))
                .size(tokens::settings::META_SIZE)
                .color(rgb(t.danger)),
        );
    }
    ui.add_space(SP_2);
}

/// An advanced override field: empty means native. The
/// stored value is the typed hex; clearing the field
/// clears the override.
fn advanced_field(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label: &str,
    value: &mut Option<String>,
) {
    let mut text = value.clone().unwrap_or_default();
    hex_field(ui, t, label, &mut text);
    *value = if text.trim().is_empty() { None } else { Some(text) };
}

/// The conversation preview: chat list rows over a
/// conversation with incoming and outgoing bubbles and the
/// composer, painted with the candidate tokens and radius
/// in the real component shapes. Sample names and lines
/// are the preview's own, clearly a mock.
fn paint_preview(ui: &mut egui::Ui, c: core::theme::Tokens) {
    let width = ui.available_width().min(520.0);
    let height = 340.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(c.radius.panel), rgb(c.bg_panel));
    let y = paint_preview_rows(painter, rect, width, c);
    paint_preview_conversation(painter, rect, c, y);
    paint_preview_composer(painter, rect, width, c);
}

/// The preview's chat list rows; returns the y below them.
fn paint_preview_rows(
    painter: &egui::Painter,
    rect: egui::Rect,
    width: f32,
    c: core::theme::Tokens,
) -> f32 {
    let mut y = rect.top() + 12.0;
    for (name, preview, badge) in
        [("Ada", "See you at the lab", Some("2")), ("Bima", "The build is green", None)]
    {
        let row = egui::Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, y),
            Vec2::new(width - 24.0, 52.0),
        );
        if badge.is_some() {
            painter.rect_filled(row, CornerRadius::same(c.radius.small), rgb(c.bg_panel_alt));
        }
        painter.circle_filled(Pos2::new(row.left() + 26.0, row.center().y), 18.0, rgb(c.bg_search));
        painter.text(
            Pos2::new(row.left() + 56.0, row.center().y - 10.0),
            egui::Align2::LEFT_CENTER,
            name,
            FontId::proportional(tokens::settings::ROW_SIZE),
            rgb(c.text_primary),
        );
        painter.text(
            Pos2::new(row.left() + 56.0, row.center().y + 11.0),
            egui::Align2::LEFT_CENTER,
            preview,
            FontId::proportional(tokens::settings::META_SIZE),
            rgb(c.text_secondary),
        );
        if let Some(count) = badge {
            let center = Pos2::new(row.right() - 18.0, row.center().y + 10.0);
            if let Some(gradient) = c.gradient {
                crate::theme::paint_gradient_disc(painter, center, 10.0, gradient);
            } else {
                painter.circle_filled(center, 10.0, rgb(c.badge_bg));
            }
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                count,
                FontId::proportional(tokens::TEXT_CAPTION),
                rgb(c.badge_text),
            );
        }
        y += 58.0;
    }
    y
}

/// The preview's conversation ground and bubbles.
fn paint_preview_conversation(
    painter: &egui::Painter,
    rect: egui::Rect,
    c: core::theme::Tokens,
    y: f32,
) {
    let chat = egui::Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, y + 4.0),
        Pos2::new(rect.right() - 12.0, rect.bottom() - 64.0),
    );
    painter.rect_filled(chat, CornerRadius::same(c.radius.panel), rgb(c.bg_chat));
    // Incoming bubble.
    let incoming = egui::Rect::from_min_size(
        Pos2::new(chat.left() + 12.0, chat.top() + 12.0),
        Vec2::new(220.0, 40.0),
    );
    painter.rect_filled(incoming, CornerRadius::same(c.radius.bubble), rgb(c.bubble_in));
    painter.text(
        Pos2::new(incoming.left() + 12.0, incoming.center().y),
        egui::Align2::LEFT_CENTER,
        "How does this look?",
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(c.text_primary),
    );
    // Outgoing bubble, gradient when one is set.
    let outgoing = egui::Rect::from_min_size(
        Pos2::new(chat.right() - 232.0, chat.top() + 62.0),
        Vec2::new(220.0, 40.0),
    );
    if let Some(gradient) = c.gradient {
        crate::theme::paint_gradient_rounded_rect(painter, outgoing, c.radius.bubble, gradient);
    } else {
        painter.rect_filled(outgoing, CornerRadius::same(c.radius.bubble), rgb(c.bubble_out));
    }
    painter.text(
        Pos2::new(outgoing.left() + 12.0, outgoing.center().y),
        egui::Align2::LEFT_CENTER,
        "Like this, live.",
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(c.text_primary),
    );
}

/// The preview's composer pill and send disc.
fn paint_preview_composer(
    painter: &egui::Painter,
    rect: egui::Rect,
    width: f32,
    c: core::theme::Tokens,
) {
    let composer = egui::Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 52.0),
        Vec2::new(width - 76.0, 40.0),
    );
    painter.rect_filled(composer, CornerRadius::same(c.radius.panel.max(20)), rgb(c.bg_panel_alt));
    painter.text(
        Pos2::new(composer.left() + 16.0, composer.center().y),
        egui::Align2::LEFT_CENTER,
        "Message",
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(c.text_secondary),
    );
    let send_center = Pos2::new(rect.right() - 32.0, rect.bottom() - 32.0);
    if let Some(gradient) = c.gradient {
        crate::theme::paint_gradient_disc(painter, send_center, 20.0, gradient);
    } else {
        painter.circle_filled(send_center, 20.0, rgb(c.accent));
    }
    crate::icons::draw(
        painter,
        crate::icons::Icon::Send,
        send_center,
        18.0,
        rgb(c.on_accent()),
        rgb(c.accent),
    );
}

#[cfg(test)]
mod tests {
    use super::theme_card_width;

    #[test]
    fn theme_cards_fit_the_row_at_every_width() {
        // Single-pane minimum column, panel column, and
        // the cap: three cards plus two gaps never exceed
        // the row they sit in.
        for row_w in [216.0, 392.0, 680.0] {
            let card_w = theme_card_width(row_w, 12.0);
            assert!(card_w * 3.0 + 24.0 <= row_w + 0.01, "{row_w}: {card_w}");
        }
        assert!((theme_card_width(680.0, 12.0) - 218.67).abs() < 0.01);
        assert_eq!(theme_card_width(900.0, 12.0), 240.0);
    }
}
