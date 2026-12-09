//! The Advanced page: whatNext's own settings, separate
//! from the WhatsApp settings (owner, 9 Dec 2026).
//! Renderer, render scale, frame rate, animations,
//! media quality, cache size and debug logging live
//! here; nothing on this page touches the WhatsApp
//! account or the native settings surfaces. Every row
//! is wired to the behavior it names and persists in
//! settings.json under advanced_* keys. The renderer
//! and debug rows apply on the next launch, which
//! their captions say; the rest apply live.

use super::*;

/// One choice group: the section label, then radio
/// rows. Returns the picked value when it changes.
fn advanced_choices(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label_key: &str,
    current: u32,
    choices: &[(u32, String)],
) -> Option<u32> {
    group_label(ui, t, &crate::i18n::t(label_key));
    let mut pick = None;
    settings_card(ui, t, |ui| {
        for (value, label) in choices {
            if radio_row(ui, t, current == *value, None, label, "") && current != *value {
                pick = Some(*value);
            }
        }
    });
    pick
}

pub(super) fn page_advanced(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    page_header(ui, &crate::i18n::t("advanced_page.title"));
    ui.label(
        RichText::new(crate::i18n::t("advanced_page.intro"))
            .size(14.0)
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
            app.settings.settings_tab = "Custom Theme";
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

/// App language: English or Indonesian, applied live.
/// The choice persists as the settings document's
/// `language` key; System default clears it.
fn advanced_language(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("advanced_page.language"));
    settings_card(ui, t, |ui| {
        let current = crate::i18n::language_override();
        for (choice, key) in [
            (None, "advanced_page.language_system"),
            (Some(crate::i18n::Locale::En), "advanced_page.language_en"),
            (Some(crate::i18n::Locale::Id), "advanced_page.language_id"),
        ] {
            let label = crate::i18n::t(key);
            if radio_row(ui, t, current == choice, None, &label, "") && current != choice {
                crate::i18n::apply_language_choice(choice);
                let _ = app.persist_settings();
            }
        }
    });
}

/// Renderer: applies on the next launch (the
/// backend is chosen before the window exists).
fn advanced_renderer(app: &mut App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    group_label(ui, t, &crate::i18n::t("advanced_page.renderer"));
    settings_card(ui, t, |ui| {
        // Windows builds carry no wgpu renderer, so the
        // page offers glow only there.
        #[cfg(not(windows))]
        let options: &[(&str, &str)] = &[
            ("glow", "advanced_page.renderer_glow"),
            ("wgpu", "advanced_page.renderer_wgpu"),
        ];
        #[cfg(windows)]
        let options: &[(&str, &str)] = &[("glow", "advanced_page.renderer_glow")];
        for &(value, key) in options {
            let label = crate::i18n::t(key);
            if radio_row(ui, t, app.settings.advanced_renderer == value, None, &label, "")
                && app.settings.advanced_renderer != value
            {
                app.settings.advanced_renderer = value.to_owned();
                let _ = app.persist_settings();
            }
        }
        ui.label(
            RichText::new(crate::i18n::t("advanced_page.restart_note"))
                .size(13.0)
                .color(rgb(t.text_secondary)),
        );
    });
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
        let _ = app.persist_settings();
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
        let _ = app.persist_settings();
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
            let _ = app.persist_settings();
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
            app.settings.advanced_debug = d;
            if d {
                app.shell.debug.mode = true;
            }
            let _ = app.persist_settings();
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
        let _ = app.persist_settings();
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
        let _ = app.persist_settings();
    }
}
