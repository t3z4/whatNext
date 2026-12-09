//! The Advanced page: whatNext's own settings, separate
//! from the WhatsApp settings (owner, 9 Dec 2026).
//! Renderer, render scale, frame rate, animations,
//! media quality, cache size and debug logging live
//! here; nothing on this page touches the WhatsApp
//! account or the native settings surfaces. Choice
//! groups are segmented tracks with a spring seat and
//! detent dots, the page's own whatNext craft: the
//! current value reads at a glance and the seat glides
//! between detents instead of a stack of radio rows.
//! Every row
//! is wired to the behavior it names and persists in
//! settings.json under advanced_* keys. The renderer
//! and debug rows apply on the next launch, which
//! their captions say; the rest apply live.

use super::*;
use crate::tokens;

/// One choice group: the section label with the current
/// value read out at its right edge, then one segmented
/// track. Returns the picked value when it changes.
fn advanced_choices(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label_key: &str,
    current: u32,
    choices: &[(u32, String)],
) -> Option<u32> {
    let labels: Vec<String> = choices.iter().map(|(_, label)| label.clone()).collect();
    let current_idx = choices.iter().position(|(value, _)| *value == current).unwrap_or(0);
    let pick = segmented_track(ui, t, label_key, &labels, current_idx)?;
    let value = choices[pick].0;
    (value != current).then_some(value)
}

/// The segmented track every Advanced choice group
/// shares: a recessed rail (the search rung), a seat in
/// the selected-chip tone gliding between detents on the
/// scalar spring, one detent dot per stop, and the
/// current label read out beside the group title so the
/// value scans without hunting the seat. Segments are
/// equal stops; a label too wide for its stop ellipsizes
/// and keeps its full text on hover. The seat honours
/// the Animations switch through the shared spring
/// helpers, so off lands it on its stop the same frame.
/// The seat's x offset inside its track for a spring
/// position in detent units, clamped so overshoot past
/// either end stays on the track.
fn seat_offset(pos: f32, seg_w: f32, stops: usize) -> f32 {
    pos.clamp(0.0, stops.saturating_sub(1) as f32) * seg_w
}

fn segmented_track(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label_key: &str,
    labels: &[String],
    current_idx: usize,
) -> Option<usize> {
    let title = crate::i18n::t(label_key);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&title)
                .font(crate::theme::semibold(tokens::TEXT_BODY2))
                .color(rgb(t.text_secondary)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(current) = labels.get(current_idx) {
                ui.label(
                    RichText::new(current)
                        .font(crate::theme::semibold(tokens::settings::META_SIZE))
                        .color(rgb(t.accent)),
                );
            }
        });
    });
    ui.add_space(SP_2);
    let mut pick = None;
    settings_card(ui, t, |ui| {
        let width = ui.available_width();
        let height = 48.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let painter = ui.painter();
        let radius = CornerRadius::same(t.radius.panel);
        painter.rect_filled(rect, radius, rgb(t.bg_search));
        if labels.is_empty() {
            return;
        }
        let seg_w = width / labels.len() as f32;
        // The seat glides as one object between detents.
        let seat_pos = crate::anim::scalar(
            ui,
            ("advanced_seat", label_key),
            current_idx as f32,
            (crate::motion::dur::SEAT / 1000.0) as f32,
        );
        let seat = egui::Rect::from_min_size(
            Pos2::new(
                rect.left() + seat_offset(seat_pos, seg_w, labels.len()) + 4.0,
                rect.top() + 4.0,
            ),
            Vec2::new((seg_w - 8.0).max(24.0), height - 8.0),
        );
        painter.rect_filled(seat, CornerRadius::same(t.radius.small), rgb(t.chip_active));
        for (idx, label) in labels.iter().enumerate() {
            let seg = egui::Rect::from_min_size(
                Pos2::new(rect.left() + idx as f32 * seg_w, rect.top()),
                Vec2::new(seg_w, height),
            );
            let response = ui.interact(seg, ui.scope_id().with((label_key, idx)), Sense::click());
            let hov =
                crate::anim::hover_factor(ui, ("advanced_seg", label_key, idx), response.hovered());
            if hov > 0.001 && idx != current_idx {
                let wash = core::theme::mix(t.bg_search, t.bg_panel_alt, hov * 0.55);
                painter.rect_filled(seg.shrink(4.0), CornerRadius::same(t.radius.small), rgb(wash));
            }
            let selected = idx == current_idx;
            let font = if selected {
                crate::theme::semibold(tokens::settings::OPTION_SIZE)
            } else {
                FontId::proportional(tokens::settings::OPTION_SIZE)
            };
            let shown = crate::widgets::ellipsize(ui, label, font.clone(), seg_w - 16.0);
            painter.text(
                Pos2::new(seg.center().x, seg.center().y - 3.0),
                egui::Align2::CENTER_CENTER,
                shown,
                font,
                rgb(if selected { t.text_primary } else { t.text_secondary }),
            );
            // One detent dot per stop; the current stop
            // wears the accent, the rest stay quiet.
            painter.circle_filled(
                Pos2::new(seg.center().x, rect.bottom() - 9.0),
                if selected { 2.5 } else { 1.8 },
                rgb(if selected { t.accent } else { t.text_faint }),
            );
            let info_label = format!("{title}, {label}");
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    true,
                    selected,
                    info_label.clone(),
                )
            });
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(label)
                .clicked()
            {
                pick = Some(idx);
            }
        }
    });
    pick
}

pub(super) fn page_advanced(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    page_header(ui, &crate::i18n::t("advanced_page.title"));
    ui.label(
        RichText::new(crate::i18n::t("advanced_page.intro"))
            .size(tokens::TEXT_BODY2)
            .color(rgb(t.text_secondary)),
    );
    ui.add_space(SP_4);
    advanced_theme_row(app, ui, t);
    advanced_app_lock(app, ui, t);
    advanced_language(app, ui, t);
    advanced_renderer(app, ui, t);
    advanced_scale_and_frame(app, ui, t);
    advanced_behavior(app, ui, t);
    advanced_media_and_cache(app, ui, t);
}

/// Custom Theme lives inside Advanced: whatNext's
/// own appearance choice, separate from the native
/// theme row in Chats. The row drills to its page.
fn advanced_theme_row(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("custom_theme.group"));
    settings_card(ui, t, |ui| {
        if nav_row(
            ui,
            "advanced.custom_theme",
            t,
            &crate::i18n::t("custom_theme.title"),
            &crate::i18n::t("custom_theme.panel_sub"),
        ) {
            app.open_settings_page("Custom Theme");
        }
    });
}

/// App lock: whatNext's own gate, separate from
/// the WhatsApp settings. The switch enables the
/// lock screen at launch (creating the local code
/// first when none exists); turning it off asks
/// for the code. Lock now gates the window at
/// once. The caption states the honesty bound:
/// a casual-access gate, not encryption.
fn advanced_app_lock(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("app_lock.group"));
    settings_card(ui, t, |ui| {
        let mut v = app.settings.app_lock_enabled;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("app_lock.title"),
            &crate::i18n::t("app_lock.caption"),
            &mut v,
        );
        if v != app.settings.app_lock_enabled {
            if v {
                app.request_enable_app_lock();
            } else {
                app.request_disable_app_lock();
            }
        }
        if app.settings.app_lock_enabled {
            divider(ui, t);
            if nav_row(
                ui,
                "advanced.app_lock_now",
                t,
                &crate::i18n::t("app_lock.lock_now"),
                &crate::i18n::t("app_lock.lock_now_sub"),
            ) {
                app.lock_app_now();
            }
        }
    });
}

/// App language: a dropdown field, not a radio list,
/// so the picker scales as languages are added. The
/// field shows the current language with a chevron;
/// the menu lists every choice with a check on the
/// current one, and a pick applies live. The choice
/// persists as the settings document's `language`
/// key; System default clears it.
fn advanced_language(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("advanced_page.language"));
    let choices = [
        (None, "advanced_page.language_system"),
        (Some(crate::i18n::Locale::En), "advanced_page.language_en"),
        (Some(crate::i18n::Locale::Id), "advanced_page.language_id"),
    ];
    let current = crate::i18n::language_override();
    let current_label = choices
        .iter()
        .find(|(choice, _)| *choice == current)
        .map(|(_, key)| crate::i18n::t(key))
        .unwrap_or_default();
    let mut pick = None;
    settings_card(ui, t, |ui| {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 48.0), Sense::click());
        let hov = crate::anim::hover_factor(ui, "advanced_language_field", response.hovered());
        let fill = core::theme::mix(t.bg_search, t.chip_active, hov * 0.6);
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.small), rgb(fill));
        ui.painter().text(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &current_label,
            FontId::proportional(tokens::settings::ROW_SIZE),
            rgb(t.text_primary),
        );
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::ChevronDown,
            Pos2::new(rect.right() - 20.0, rect.center().y),
            22.0,
            rgb(t.text_secondary),
            rgb(fill),
        );
        let info_label = format!("{}, {}", crate::i18n::t("advanced_page.language"), current_label);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::ComboBox, true, info_label.clone())
        });
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        crate::widgets::stock_menu_popup_forced(
            &response,
            t,
            Some(width),
            crate::widgets::StockMenuFrame::Menu,
            app.shell.debug.language_menu_open,
            |ui| {
                for (choice, key) in choices {
                    let label = crate::i18n::t(key);
                    let icon =
                        if choice == current { Some(crate::icons::Icon::Check) } else { None };
                    if crate::widgets::menu_item_icon(ui, t, icon, &label, None).clicked() {
                        pick = Some(choice);
                        ui.close();
                    }
                }
            },
        );
    });
    if let Some(choice) = pick {
        if choice != current {
            crate::i18n::apply_language_choice(choice);
            app.persist_settings_or_notice();
        }
    }
}

/// Renderer: applies on the next launch (the
/// backend is chosen before the window exists).
fn advanced_renderer(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    // Windows builds carry no wgpu renderer, so the
    // page offers glow only there.
    #[cfg(not(windows))]
    let options: &[(&str, &str)] =
        &[("glow", "advanced_page.renderer_glow"), ("wgpu", "advanced_page.renderer_wgpu_short")];
    #[cfg(windows)]
    let options: &[(&str, &str)] = &[("glow", "advanced_page.renderer_glow")];
    let labels: Vec<String> = options.iter().map(|(_, key)| crate::i18n::t(key)).collect();
    let current_idx =
        options.iter().position(|(value, _)| *value == app.settings.advanced_renderer).unwrap_or(0);
    if let Some(pick) = segmented_track(ui, t, "advanced_page.renderer", &labels, current_idx) {
        if options[pick].0 != app.settings.advanced_renderer {
            app.settings.advanced_renderer = options[pick].0.to_owned();
            app.persist_settings_or_notice();
        }
    }
    // The caption sits under the track, inside the same
    // group rhythm: which backends wgpu means, and that
    // the choice applies on restart.
    ui.label(
        RichText::new(crate::i18n::t("advanced_page.renderer_note"))
            .size(tokens::settings::META_SIZE)
            .color(rgb(t.text_secondary)),
    );
    ui.add_space(SP_4);
    ui.add_space(SP_4);
}

fn advanced_scale_and_frame(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let pct = |v: u32| format!("{v}%");
    if let Some(v) = advanced_choices(
        ui,
        t,
        "advanced_page.render_scale",
        app.settings.advanced_render_scale,
        &[75, 90, 100, 110, 125, 150].map(|v| (v, pct(v))),
    ) {
        app.settings.advanced_render_scale = v;
        app.persist_settings_or_notice();
    }

    let fps = |v: u32| {
        if v == 0 {
            crate::i18n::t("advanced_page.frame_cap_unlimited")
        } else {
            format!("{v} fps")
        }
    };
    if let Some(v) = advanced_choices(
        ui,
        t,
        "advanced_page.frame_cap",
        app.settings.advanced_frame_cap,
        &[0, 30, 60, 120].map(|v| (v, fps(v))),
    ) {
        app.settings.advanced_frame_cap = v;
        app.settings.advanced_last_frame = None;
        app.persist_settings_or_notice();
    }
}

fn advanced_behavior(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("advanced_page.behavior"));
    settings_card(ui, t, |ui| {
        let mut v = app.settings.advanced_animations;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("advanced_page.animations"),
            &crate::i18n::t("advanced_page.animations_caption"),
            &mut v,
        );
        if v != app.settings.advanced_animations {
            app.settings.advanced_animations = v;
            app.persist_settings_or_notice();
        }
        divider(ui, t);
        let mut d = app.settings.advanced_debug;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("advanced_page.debug"),
            &crate::i18n::t("advanced_page.debug_caption"),
            &mut d,
        );
        if d != app.settings.advanced_debug {
            // Applies on the next launch, as the caption
            // says: turning it on used to raise debug
            // mode live while turning it off waited for
            // the restart, so the switch and the banner
            // disagreed for the rest of the session.
            app.settings.advanced_debug = d;
            app.persist_settings_or_notice();
        }
    });
}

fn advanced_media_and_cache(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let pct = |v: u32| format!("{v}%");
    if let Some(v) = advanced_choices(
        ui,
        t,
        "advanced_page.media_quality",
        app.settings.advanced_media_cap,
        &[
            (512, crate::i18n::t("advanced_page.media_low")),
            (1024, crate::i18n::t("advanced_page.media_standard")),
            (2048, crate::i18n::t("advanced_page.media_high")),
        ],
    ) {
        app.settings.advanced_media_cap = v;
        crate::media::set_display_photo_cap(v);
        app.persist_settings_or_notice();
    }

    if let Some(v) = advanced_choices(
        ui,
        t,
        "advanced_page.cache_size",
        app.settings.advanced_cache_scale,
        &[50, 100, 200, 400].map(|v| (v, pct(v))),
    ) {
        app.settings.advanced_cache_scale = v;
        app.apply_cache_scale();
        app.persist_settings_or_notice();
    }
}

#[cfg(test)]
mod tests {
    use super::seat_offset;

    #[test]
    fn seat_offset_clamps_to_the_detents() {
        // Resting stops land on their segment starts.
        assert_eq!(seat_offset(0.0, 100.0, 4), 0.0);
        assert_eq!(seat_offset(2.0, 100.0, 4), 200.0);
        // Spring overshoot past either end never leaves
        // the track.
        assert_eq!(seat_offset(-0.4, 100.0, 4), 0.0);
        assert_eq!(seat_offset(3.6, 100.0, 4), 300.0);
        // A single stop has nowhere to travel.
        assert_eq!(seat_offset(1.0, 100.0, 1), 0.0);
    }
}
