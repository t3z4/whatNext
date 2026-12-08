//! The Chats settings page: the native Chat settings
//! panel. Display holds the theme row (a chevron whose
//! value label names the current choice; the click opens
//! the native theme chooser dialog, the popup the native
//! client shows for this choice, not a page) and the chat
//! doodle switch (the conversation background the app
//! actually has, kept with the theme row family it
//! belongs to). Chat settings holds the toggles: spell
//! check (with the personal dictionary under it while it
//! is on), replace text with emoji, enter to send, and
//! autoplay animated images. Every row is wired to the
//! behavior it names. There is no Appearance page any
//! more: the theme choice is the row above, and the
//! font-size and motion controls had no native settings
//! counterpart (their stored values still load and
//! apply; see the appearance module).
//!
//! Keep chats archived is not on this panel, and it is
//! not in the Archived panel either: the native Chat
//! settings panel does not carry it (the vendored WA
//! Web chats settings drawer and the settings hierarchy
//! list no archive row, and the owner's native Chat
//! frame shows none), and the native Archived panel is
//! its back header, the explainer and the rows only.
//! The explainer names the switch's real home: Settings
//! > Chats on the phone. On this client the setting has
//! > no switch; the persisted key and the behavior it
//! > drives are unchanged.
//!
//! The native panel's media rows and Default chat theme
//! row carry their real backing (RIF-198): upload quality
//! sets the photo send default (Standard runs the
//! native 1600 px transform, HD sends verbatim; GIFs,
//! videos and documents keep their bytes), the auto-download row gates the on-view media
//! fetch (photos and video posters/bytes; voice notes and
//! documents still fetch on the user's tap, as native),
//! and the default chat theme tints the conversation
//! ground. There is no native Auto-download quality
//! row on this panel, so none is drawn. The values are
//! local to this client: whatsapp-rust exposes no
//! app-state setting for them, so they do not sync with
//! the phone. The same record lives in
//! docs/FEATURE-MATRIX.md.

use super::*;

impl App {
    /// The Chat panel's back step, shared by both layouts:
    /// it closes the open settings page and the destination
    /// together, so the wide layout returns to the settings
    /// panel list beside the placeholder and the single-pane
    /// layout swaps the page back for the panel list (its
    /// frame keys off `settings_page_open`).
    pub(crate) fn chats_back(&mut self) {
        self.shell.settings_page_open = false;
        self.shell.settings_dest_open = false;
    }

    /// The native header for this panel: a back arrow
    /// returning to the settings panel list and the title
    /// "Chat", not the shared bare page title. Returns true
    /// when the back arrow was clicked (the back step has
    /// already run; the caller stops drawing the page).
    fn chats_header(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
        let mut back = false;
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ArrowBack,
                32.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.add_space(SP_1);
            ui.label(
                RichText::new(crate::i18n::t("chats_page.title"))
                    .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
            );
        });
        if back {
            self.chats_back();
        }
        back
    }

    /// The Chat settings card: spell check (with the personal
    /// dictionary under it while it is on), replace text with
    /// emoji, enter to send, and autoplay animated images.
    pub(crate) fn chats_chat_settings_card(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        settings_card(ui, t, |ui| {
            self.spell_section(ui, t);
            divider(ui, t);
            let mut v = self.settings.replace_emoticons;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("chats_page.replace_emoticons"),
                &crate::i18n::t("chats_page.replace_emoticons_caption"),
                &mut v,
            );
            if v != self.settings.replace_emoticons {
                self.settings.replace_emoticons = v;
                let _ = self.persist_settings();
            }
            divider(ui, t);
            let mut v = self.settings.enter_sends;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("chats_page.enter_sends"),
                &crate::i18n::t("chats_page.enter_sends_caption"),
                &mut v,
            );
            if v != self.settings.enter_sends {
                self.settings.enter_sends = v;
                let _ = self.persist_settings();
            }
            divider(ui, t);
            let mut v = self.settings.animated_autoplay;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("chats_page.animated_autoplay"),
                &crate::i18n::t("chats_page.animated_autoplay_caption"),
                &mut v,
            );
            if v != self.settings.animated_autoplay {
                self.settings.animated_autoplay = v;
                let _ = self.persist_settings();
            }
        });
    }

    /// Which media row stands expanded (egui temp data:
    /// 0 none, 1 upload, 3 media, 4 theme).
    fn chats_expanded(ui: &egui::Ui) -> u8 {
        ui.ctx().data(|d| d.get_temp::<u8>(egui::Id::unique("chats_media_expanded"))).unwrap_or(0)
    }

    fn set_chats_expanded(ui: &egui::Ui, value: u8) {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("chats_media_expanded"), value));
    }

    /// The Media card: upload quality and auto-download
    /// media, each a chevron row
    /// expanding its picker in place.
    pub(crate) fn chats_media_card(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let expanded = Self::chats_expanded(ui);
        settings_card(ui, t, |ui| {
            let upload_value = crate::i18n::t(if self.settings.media_upload_hd {
                "chats_page.quality_hd"
            } else {
                "chats_page.quality_standard"
            });
            if nav_row(
                ui,
                "chats.upload_quality",
                t,
                &crate::i18n::t("chats_page.media_upload_quality"),
                &upload_value,
            ) {
                Self::set_chats_expanded(ui, if expanded == 1 { 0 } else { 1 });
            }
            if expanded == 1 {
                for (hd, key) in
                    [(false, "chats_page.quality_standard"), (true, "chats_page.quality_hd")]
                {
                    if radio_row(
                        ui,
                        t,
                        self.settings.media_upload_hd == hd,
                        None,
                        &crate::i18n::t(key),
                        "",
                    ) && self.settings.media_upload_hd != hd
                    {
                        self.settings.media_upload_hd = hd;
                        let _ = self.persist_settings();
                    }
                }
            }
            divider(ui, t);
            let media_value =
                match (self.settings.auto_download_photos, self.settings.auto_download_videos) {
                    (true, true) => crate::i18n::t("chats_page.auto_download_all"),
                    (true, false) => crate::i18n::t("chats_page.media_photos"),
                    (false, true) => crate::i18n::t("chats_page.media_videos"),
                    (false, false) => crate::i18n::t("chats_page.auto_download_none"),
                };
            if nav_row(
                ui,
                "chats.auto_download_media",
                t,
                &crate::i18n::t("chats_page.auto_download_media"),
                &media_value,
            ) {
                Self::set_chats_expanded(ui, if expanded == 3 { 0 } else { 3 });
            }
            if expanded == 3 {
                if crate::widgets::checkbox_row(
                    ui,
                    t,
                    self.settings.auto_download_photos,
                    &crate::i18n::t("chats_page.media_photos"),
                ) {
                    self.settings.auto_download_photos = !self.settings.auto_download_photos;
                    let _ = self.persist_settings();
                }
                if crate::widgets::checkbox_row(
                    ui,
                    t,
                    self.settings.auto_download_videos,
                    &crate::i18n::t("chats_page.media_videos"),
                ) {
                    self.settings.auto_download_videos = !self.settings.auto_download_videos;
                    let _ = self.persist_settings();
                }
            }
        });
    }

    /// The media rows' persisted values, load half: called
    /// from `apply_settings_document` (extras.rs sits at
    /// its size fence, so the media keys live here).
    pub(crate) fn apply_media_settings_document(&mut self, v: &serde_json::Value) {
        self.settings.media_upload_hd = v["media_upload_hd"].as_bool().unwrap_or(false);
        self.settings.auto_download_photos = v["auto_download_photos"].as_bool().unwrap_or(true);
        self.settings.auto_download_videos = v["auto_download_videos"].as_bool().unwrap_or(true);
        self.settings.default_chat_theme =
            v["default_chat_theme"].as_u64().unwrap_or(0).min(6) as u8;
    }

    /// The media rows' persisted values, save half.
    pub(crate) fn insert_media_settings(&self, doc: &mut serde_json::Value) {
        doc["media_upload_hd"] = serde_json::json!(self.settings.media_upload_hd);
        doc["auto_download_photos"] = serde_json::json!(self.settings.auto_download_photos);
        doc["auto_download_videos"] = serde_json::json!(self.settings.auto_download_videos);
        doc["default_chat_theme"] = serde_json::json!(self.settings.default_chat_theme);
    }

    pub(crate) fn page_chats(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        if self.chats_header(ui, t) {
            return;
        }
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("chats_page.display"));
        let mut open_theme = false;
        settings_card(ui, t, |ui| {
            let theme_value = match self.shell.theme_choice {
                ThemeId::Auto => crate::i18n::t("chats_page.theme_system_default"),
                choice => choice.label().to_owned(),
            };
            if nav_row(ui, "chats.theme", t, &crate::i18n::t("chats.theme"), &theme_value) {
                // The native client answers this row with
                // its theme chooser dialog, not a page jump.
                open_theme = true;
            }
            divider(ui, t);
            // The doodle switch lives here, with the theme
            // row family: it is the conversation background
            // the app actually has, and the Chat settings
            // Display group is its native home now that the
            // Appearance page is gone.
            let mut doodle = self.settings.chat_doodle;
            switch_row_with(
                ui,
                t,
                &crate::i18n::t("appearance.doodle"),
                &crate::i18n::t("appearance.doodle_caption"),
                &mut doodle,
            );
            if doodle != self.settings.chat_doodle {
                self.settings.chat_doodle = doodle;
                let _ = self.persist_settings();
            }
            divider(ui, t);
            let chat_theme_value = crate::i18n::t(match self.settings.default_chat_theme {
                1 => "chats_page.chat_theme_sand",
                2 => "chats_page.chat_theme_sage",
                3 => "chats_page.chat_theme_sky",
                4 => "chats_page.chat_theme_rose",
                5 => "chats_page.chat_theme_lilac",
                6 => "chats_page.chat_theme_slate",
                _ => "chats_page.chat_theme_default",
            });
            if nav_row(
                ui,
                "chats.default_chat_theme",
                t,
                &crate::i18n::t("chats_page.default_chat_theme"),
                &chat_theme_value,
            ) {
                let expanded = Self::chats_expanded(ui);
                Self::set_chats_expanded(ui, if expanded == 4 { 0 } else { 4 });
            }
            if Self::chats_expanded(ui) == 4 {
                let dark = self.shell.theme_choice.resolve(true) == ThemeId::Dark;
                ui.horizontal(|ui| {
                    for theme in 0..=6u8 {
                        let fill = match crate::state::default_chat_theme_rgb(theme, dark) {
                            Some((r, g, b)) => egui::Color32::from_rgb(r, g, b),
                            None => rgb(t.bg_chat),
                        };
                        let (rect, response) =
                            ui.allocate_exact_size(egui::Vec2::splat(36.0), Sense::click());
                        ui.painter().circle_filled(rect.center(), 16.0, fill);
                        if self.settings.default_chat_theme == theme {
                            ui.painter().circle_stroke(
                                rect.center(),
                                17.0,
                                egui::Stroke::new(2.0_f32, rgb(t.accent)),
                            );
                        }
                        if response.has_focus() {
                            ui.painter().circle_stroke(
                                rect.center(),
                                19.0,
                                egui::Stroke::new(1.5_f32, rgb(t.text_primary)),
                            );
                        }
                        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                            && self.settings.default_chat_theme != theme
                        {
                            self.settings.default_chat_theme = theme;
                            let _ = self.persist_settings();
                        }
                    }
                });
            }
        });
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("chats_page.chat_settings"));
        self.chats_chat_settings_card(ui, t);
        ui.add_space(SP_4);
        group_label(ui, t, &crate::i18n::t("chats_page.media"));
        self.chats_media_card(ui, t);
        if open_theme {
            self.open_theme_dialog();
        }
    }

    /// The spell check row and, under it while spell
    /// check is on, the personal dictionary editor. The
    /// row is the plain shared switch row: the custom
    /// expansion chevron it used to carry is gone, so the
    /// four toggle rows read as one native family, and
    /// the dictionary is simply there while the feature
    /// it belongs to is on.
    fn spell_section(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let mut v = self.settings.spell_check;
        switch_row_with(
            ui,
            t,
            &crate::i18n::t("chats_page.spell_check"),
            &crate::i18n::t("chats_page.spell_check_caption"),
            &mut v,
        );
        if v != self.settings.spell_check {
            self.settings.spell_check = v;
            let _ = self.persist_settings();
        }
        if self.settings.spell_check {
            divider(ui, t);
            // The personal dictionary rides under the spell
            // row as a field group: the sub-label, its
            // explanation as a wrapping caption (the full
            // sentence truncates inside a single-line field,
            // which is what made the field read as a cramped
            // box), then the field itself at full width with
            // a short hint. The parse and persistence below
            // are unchanged.
            ui.label(
                egui::RichText::new(crate::i18n::t("chats_page.spell_personal"))
                    .size(14.0)
                    .color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_1);
            ui.label(
                egui::RichText::new(crate::i18n::t("chats_page.spell_personal_caption"))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
            ui.add_space(SP_1);
            let response = crate::widgets::text_field(
                ui,
                t,
                &mut self.settings.spell_personal_text,
                &crate::i18n::t("chats_page.spell_personal_hint"),
                ui.available_width(),
            );
            if response.changed() {
                // The personal dictionary is a word list:
                // comma or whitespace separated, stored
                // sorted and deduplicated, and the live
                // checker follows at once.
                let mut words: Vec<String> = self
                    .settings
                    .spell_personal_text
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .map(|w| w.trim().to_owned())
                    .filter(|w| !w.is_empty())
                    .collect();
                words.sort();
                words.dedup();
                self.settings.spell_personal = words;
                if let Some(checker) = &mut self.settings.spell_checker {
                    checker.set_personal(&self.settings.spell_personal);
                }
                let _ = self.persist_settings();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// The demo dataset in the state a `--demo` launch
    /// builds, the same install the blocked page's tests
    /// use.
    fn demo_app(ctx: &egui::Context) -> crate::state::App {
        let mut app = crate::state::App::new(crate::state::Args::from_env(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        app.chatlist.chats = core::model::demo_chats();
        app
    }

    #[test]
    fn chats_back_closes_the_page_in_both_layouts() {
        // The wide layout keys the open page off
        // settings_dest_open and the single-pane layout off
        // settings_page_open; the one back action must
        // clear both so the panel list returns either way.
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.shell.settings_page_open = true;
        app.shell.settings_dest_open = true;
        app.chats_back();
        assert!(!app.shell.settings_page_open);
        assert!(!app.shell.settings_dest_open);
    }

    #[test]
    fn spell_row_carries_no_expansion_chevron() {
        // The spell row is the plain shared switch row:
        // the custom expansion chevron (and the row built
        // to carry it) is gone from this page's source.
        let src = include_str!("chats.rs");
        assert!(!src.contains(concat!("fn spell", "_row(")), "the custom spell row is gone");
        assert!(!src.contains(concat!("Chevron", "Down")), "no expansion chevron remains");
        assert!(!src.contains(concat!("Chevron", "Up")), "no collapse chevron remains");
    }

    #[test]
    fn chats_page_has_no_resync_group() {
        // The Sync / Resync app state group was invented
        // chrome with no native counterpart: the page no
        // longer renders it (the resync behaviour itself
        // stays in the session layer, unrendered here).
        let src = include_str!("chats.rs");
        assert!(!src.contains(concat!("resync_app_state", "_card")), "the Sync group is gone");
        assert!(!src.contains(concat!("chats_page", ".sync")), "the Sync group label is gone");
    }

    #[test]
    fn chats_page_uses_the_shared_section_system() {
        // The hierarchy unification (RIF-78): this page's
        // private section label and group close are gone;
        // the shared group_label and settings_card carry
        // the same values for every settings page now.
        let src = include_str!("chats.rs");
        assert!(!src.contains(concat!("fn chats", "_group_label")), "no private section label");
        assert!(!src.contains(concat!("fn chats", "_group(")), "no private group close");
        assert!(src.contains(concat!("settings", "_card(ui, t")), "the shared card carries them");
    }

    #[test]
    fn section_system_is_the_unified_one() {
        // The shared helpers carry the unified system
        // (RIF-78): the section label is semibold 14 in
        // the secondary tone, and the group close is air
        // alone (SP_4 twice, no hairline), so every page
        // inherits one rhythm. This test lives here, with
        // the page that used to carry private copies of
        // these values, so settings/mod.rs does not grow.
        let src = include_str!("mod.rs");
        let label_start = src.find("fn group_label").expect("group_label exists");
        let card_start = src.find("fn settings_card").expect("settings_card exists");
        let card_end = card_start + src[card_start..].find("\n}\n").expect("the card fn closes");
        let label_body = &src[label_start..card_start];
        assert!(label_body.contains("semibold(14.0)"), "the section label is semibold 14");
        let card_body = &src[card_start..card_end];
        assert_eq!(card_body.matches("add_space(SP_4)").count(), 2, "the close is SP_4 twice");
        assert!(!card_body.contains("border"), "the group close paints no hairline");
    }

    #[test]
    fn dictionary_explanation_lives_in_the_caption_not_the_hint() {
        // The dictionary block's full sentence wraps as a
        // caption under the sub-label; the field's hint is
        // the short instruction, so nothing truncates
        // inside the single-line field. Both locales carry
        // the split; the rig pair shows the block rendered.
        let en = include_str!("../../locales/chatlist.toml");
        assert!(en.contains(
            "\"chats_page.spell_personal_caption\" = \"Words you use that the dictionary does not know, separated by commas\""
        ));
        assert!(en.contains("\"chats_page.spell_personal_hint\" = \"Separate words by commas\""));
        let id = include_str!("../../locales/id/chatlist.toml");
        assert!(id.contains(
            "\"chats_page.spell_personal_caption\" = \"Kata yang Anda gunakan yang tidak dikenal kamus, dipisahkan dengan koma\""
        ));
        assert!(id.contains("\"chats_page.spell_personal_hint\" = \"Pisahkan kata dengan koma\""));
    }
}
