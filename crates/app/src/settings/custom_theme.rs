//! The Custom Theme page: a whatNext settings surface,
//! separate from the WhatsApp settings rows. The native
//! tables are the default and stay exact while the opt-in
//! switch is off; turning it on applies the directed
//! choices (five accent colors, an optional hex gradient,
//! a radius scale, advanced surface overrides) live, with
//! a conversation preview painted from the candidate
//! tokens so the result is visible before it is kept.
//! Layout, wording, and anatomy stay native either way.

use super::*;
use core::theme::{AccentChoice, CustomTheme, Rgb};

pub(super) fn page_custom_theme(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let before = app.settings.custom_theme.clone();
    custom_theme_enable(app, ui, t);

    // The preview paints the candidate as if enabled, so
    // the choices are visible before the switch is on.
    let native = if app.shell.theme_choice.resolve(true) == ThemeId::Dark {
        core::theme::Tokens::native_dark()
    } else {
        core::theme::Tokens::native_light()
    };
    let candidate_theme = CustomTheme { enabled: true, ..app.settings.custom_theme.clone() };
    let (candidate, warnings) = candidate_theme.apply(native);
    custom_theme_preview(ui, t, candidate);
    custom_theme_accent(app, ui, t, &native);
    custom_theme_radius(app, ui, t);
    custom_theme_advanced(app, ui, t, &warnings);
    custom_theme_reset(app, ui, t);

    if app.settings.custom_theme != before {
        // Live apply, then persist: the whole app
        // repaints in the candidate colors this frame.
        app.apply_theme_choice(ui.ctx());
        let _ = app.persist_settings();
    }
}

fn custom_theme_enable(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.group"));
    settings_card(ui, t, |ui| {
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("custom_theme.enable"),
            &crate::i18n::t("custom_theme.enable_sub"),
            &mut app.settings.custom_theme.enabled,
        );
    });
}

fn custom_theme_preview(ui: &mut egui::Ui, t: core::theme::Tokens, candidate: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.preview"));
    settings_card(ui, t, |ui| {
        paint_preview(ui, candidate);
    });
}

fn custom_theme_accent(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    native: &core::theme::Tokens,
) {
    group_label(ui, t, &crate::i18n::t("custom_theme.accent"));
    settings_card(ui, t, |ui| {
        ui.horizontal(|ui| {
            for choice in AccentChoice::ALL {
                let color = choice.rgb(native);
                let selected = app.settings.custom_theme.accent == choice
                    && !app.settings.custom_theme.gradient_enabled;
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 16.0, rgb(color));
                if selected {
                    ui.painter().circle_stroke(
                        rect.center(),
                        19.0,
                        egui::Stroke::new(2.0_f32, rgb(t.text_primary)),
                    );
                }
                let name = crate::i18n::t(match choice {
                    AccentChoice::Green => "custom_theme.accent_green",
                    AccentChoice::Blue => "custom_theme.accent_blue",
                    AccentChoice::Purple => "custom_theme.accent_purple",
                    AccentChoice::Orange => "custom_theme.accent_orange",
                    AccentChoice::Pink => "custom_theme.accent_pink",
                });
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(name)
                    .clicked()
                {
                    app.settings.custom_theme.accent = choice;
                    app.settings.custom_theme.gradient_enabled = false;
                }
                ui.add_space(SP_2);
            }
        });
        divider(ui, t);
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("custom_theme.gradient"),
            &crate::i18n::t("custom_theme.gradient_sub"),
            &mut app.settings.custom_theme.gradient_enabled,
        );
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
    });
}

fn custom_theme_radius(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.radius"));
    settings_card(ui, t, |ui| {
        let mut scale = app.settings.custom_theme.radius_scale();
        ui.horizontal(|ui| {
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
        if ui
            .add(
                egui::Slider::new(&mut scale, 0.25..=2.0)
                    .step_by(0.05)
                    .text(crate::i18n::t("custom_theme.radius_scale")),
            )
            .changed()
        {
            // The slider value lands below with the
            // presets through the same assignment.
        }
        app.settings.custom_theme.radius_scale_x100 = (scale * 100.0).round() as u16;
    });
}

fn custom_theme_advanced(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    warnings: &[core::theme::ContrastWarning],
) {
    group_label(ui, t, &crate::i18n::t("custom_theme.advanced"));
    settings_card(ui, t, |ui| {
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.surface"),
            &mut app.settings.custom_theme.surface,
        );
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
        advanced_field(
            ui,
            t,
            &crate::i18n::t("custom_theme.text_primary"),
            &mut app.settings.custom_theme.text_primary,
        );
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
                .size(13.0)
                .color(rgb(t.danger)),
            );
        }
    });
}

fn custom_theme_reset(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    settings_card(ui, t, |ui| {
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
}

/// One hex input with its validation error state: an
/// unparseable value paints the danger line under the
/// field and applies nothing.
fn hex_field(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.0));
        ui.add_space(SP_2);
        crate::widgets::text_field(ui, t, value, "#RRGGBB", 140.0);
        if let Ok(color) = Rgb::parse_hex(value) {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(t.radius.micro), rgb(color));
        }
    });
    if !value.trim().is_empty() && Rgb::parse_hex(value).is_err() {
        ui.label(
            RichText::new(crate::i18n::t("custom_theme.hex_error")).size(13.0).color(rgb(t.danger)),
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
            FontId::proportional(15.0),
            rgb(c.text_primary),
        );
        painter.text(
            Pos2::new(row.left() + 56.0, row.center().y + 11.0),
            egui::Align2::LEFT_CENTER,
            preview,
            FontId::proportional(13.0),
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
                FontId::proportional(12.0),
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
        FontId::proportional(14.0),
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
        FontId::proportional(14.0),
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
        FontId::proportional(14.0),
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
