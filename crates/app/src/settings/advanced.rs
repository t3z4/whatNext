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

impl App {
    /// One choice group: the section label, then radio
    /// rows. Returns the picked value when it changes.
    fn advanced_choices(
        &mut self,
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

    pub(crate) fn page_advanced(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        page_header(ui, &crate::i18n::t("advanced_page.title"));
        ui.label(
            RichText::new(crate::i18n::t("advanced_page.intro"))
                .size(14.0)
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_4);

        // Custom Theme lives inside Advanced: whatNext's
        // own appearance choice, separate from the native
        // theme row in Chats. The row drills to its page.
        group_label(ui, t, &crate::i18n::t("custom_theme.group"));
        settings_card(ui, t, |ui| {
            if nav_row(
                ui,
                "advanced.custom_theme",
                t,
                &crate::i18n::t("custom_theme.title"),
                &crate::i18n::t("custom_theme.panel_sub"),
            ) {
                self.settings.settings_tab = "Custom Theme";
            }
        });

        // App lock: whatNext's own gate, separate from
        // the WhatsApp settings. The switch enables the
        // lock screen at launch (creating the local code
        // first when none exists); turning it off asks
        // for the code. Lock now gates the window at
        // once. The caption states the honesty bound:
        // a casual-access gate, not encryption.
        group_label(ui, t, &crate::i18n::t("app_lock.group"));
        settings_card(ui, t, |ui| {
            let mut v = self.settings.app_lock_enabled;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("app_lock.title"),
                &crate::i18n::t("app_lock.caption"),
                &mut v,
            );
            if v != self.settings.app_lock_enabled {
                if v {
                    self.request_enable_app_lock();
                } else {
                    self.request_disable_app_lock();
                }
            }
            if self.settings.app_lock_enabled {
                divider(ui, t);
                if nav_row(
                    ui,
                    "advanced.app_lock_now",
                    t,
                    &crate::i18n::t("app_lock.lock_now"),
                    &crate::i18n::t("app_lock.lock_now_sub"),
                ) {
                    self.lock_app_now();
                }
            }
        });

        // App language: English or Indonesian, applied live.
        // The choice persists as the settings document's
        // `language` key; System default clears it.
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
                    let _ = self.persist_settings();
                }
            }
        });

        // Renderer: applies on the next launch (the
        // backend is chosen before the window exists).
        group_label(ui, t, &crate::i18n::t("advanced_page.renderer"));
        settings_card(ui, t, |ui| {
            for (value, key) in
                [("glow", "advanced_page.renderer_glow"), ("wgpu", "advanced_page.renderer_wgpu")]
            {
                let label = crate::i18n::t(key);
                if radio_row(ui, t, self.settings.advanced_renderer == value, None, &label, "")
                    && self.settings.advanced_renderer != value
                {
                    self.settings.advanced_renderer = value.to_owned();
                    let _ = self.persist_settings();
                }
            }
            ui.label(
                RichText::new(crate::i18n::t("advanced_page.restart_note"))
                    .size(13.0)
                    .color(rgb(t.text_secondary)),
            );
        });

        let pct = |v: u32| format!("{v}%");
        if let Some(v) = self.advanced_choices(
            ui,
            t,
            "advanced_page.render_scale",
            self.settings.advanced_render_scale,
            &[75, 90, 100, 110, 125, 150].map(|v| (v, pct(v))),
        ) {
            self.settings.advanced_render_scale = v;
            let _ = self.persist_settings();
        }

        let fps = |v: u32| {
            if v == 0 {
                crate::i18n::t("advanced_page.frame_cap_unlimited")
            } else {
                format!("{v} fps")
            }
        };
        if let Some(v) = self.advanced_choices(
            ui,
            t,
            "advanced_page.frame_cap",
            self.settings.advanced_frame_cap,
            &[0, 30, 60, 120].map(|v| (v, fps(v))),
        ) {
            self.settings.advanced_frame_cap = v;
            self.settings.advanced_last_frame = None;
            let _ = self.persist_settings();
        }

        group_label(ui, t, &crate::i18n::t("advanced_page.behavior"));
        settings_card(ui, t, |ui| {
            let mut v = self.settings.advanced_animations;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("advanced_page.animations"),
                &crate::i18n::t("advanced_page.animations_caption"),
                &mut v,
            );
            if v != self.settings.advanced_animations {
                self.settings.advanced_animations = v;
                let _ = self.persist_settings();
            }
            divider(ui, t);
            let mut d = self.settings.advanced_debug;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("advanced_page.debug"),
                &crate::i18n::t("advanced_page.debug_caption"),
                &mut d,
            );
            if d != self.settings.advanced_debug {
                self.settings.advanced_debug = d;
                if d {
                    self.shell.debug.mode = true;
                }
                let _ = self.persist_settings();
            }
        });

        if let Some(v) = self.advanced_choices(
            ui,
            t,
            "advanced_page.media_quality",
            self.settings.advanced_media_cap,
            &[
                (512, crate::i18n::t("advanced_page.media_low")),
                (1024, crate::i18n::t("advanced_page.media_standard")),
                (2048, crate::i18n::t("advanced_page.media_high")),
            ],
        ) {
            self.settings.advanced_media_cap = v;
            crate::media::set_display_photo_cap(v);
            let _ = self.persist_settings();
        }

        if let Some(v) = self.advanced_choices(
            ui,
            t,
            "advanced_page.cache_size",
            self.settings.advanced_cache_scale,
            &[50, 100, 200, 400].map(|v| (v, pct(v))),
        ) {
            self.settings.advanced_cache_scale = v;
            self.apply_cache_scale();
            let _ = self.persist_settings();
        }
    }
}
