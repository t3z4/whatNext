use super::*;
use crate::state::App;
use crate::theme::{rgb, SP_1, SP_2, SP_2_5, SP_3, SP_3_5, SP_SECTION};
use crate::tokens;

/// The sentence a failed settings save shows. The error
/// rides along so the notice names the cause instead of
/// asking the user to guess why the change did not stick.
pub(super) fn settings_save_failed_text(error: &str) -> String {
    crate::i18n::tf("settings.save_failed", "error", error)
}

impl App {
    pub(crate) fn draw_simple_list_panel(&mut self, root: &mut egui::Ui, title: &str) {
        let t = self.tokens();
        let panel = egui::Panel::left("simple_list")
            .exact_size(280.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                ui.label(
                    RichText::new(title).font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
                );
                ui.add_space(SP_2_5);
                for item in panel_items(title) {
                    let selected = false;
                    let icon: Option<crate::icons::Icon> = None;
                    let (rect, response) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                    // Selected is the steady fill; hover/press
                    // are eased washes, never the selected read.
                    if selected {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(t.radius.small),
                            rgb(t.bg_panel_alt),
                        );
                    } else {
                        let hov = crate::anim::hover_factor(
                            ui,
                            ("settings_simple_row", item),
                            response.hovered(),
                        );
                        if hov > 0.001 {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(t.radius.small),
                                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
                            );
                        }
                        let press = crate::anim::press_factor(
                            ui,
                            ("settings_simple_row", item),
                            response.is_pointer_button_down_on(),
                        );
                        if press > 0.001 {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(t.radius.small),
                                crate::theme::glass_wash(t, t.bg_panel_alt, (press * 170.0) as u8),
                            );
                        }
                    }
                    let label_color =
                        if selected { rgb(t.text_primary) } else { rgb(t.text_secondary) };
                    let mut text_x = rect.left() + 12.0;
                    if let Some(icon) = icon {
                        crate::icons::draw(
                            ui.painter(),
                            icon,
                            Pos2::new(rect.left() + 21.0, rect.center().y),
                            crate::icons::SIZE_ROW,
                            if selected { rgb(t.accent) } else { rgb(t.text_secondary) },
                            rgb(t.bg_panel),
                        );
                        text_x = rect.left() + 40.0;
                    }
                    ui.painter().text(
                        Pos2::new(text_x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        tab_label(item),
                        FontId::proportional(tokens::settings::ROW_SIZE),
                        label_color,
                    );
                    let row_label = tab_label(item);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            selected,
                            row_label.clone(),
                        )
                    });
                    if response.has_focus() {
                        crate::widgets::paint_row_focus_ring(ui, t, rect);
                    }
                }
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
    }

    pub(crate) fn draw_settings(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        self.shell.settings_painted_frame = Some(root.ctx().cumulative_frame_nr());
        if self.shell.single_pane {
            self.draw_settings_single_pane(root, t);
            return;
        }
        // Two-pane: the settings panel replaces the chat list
        // at the standard list-panel width, and a picked row's
        // page drills into that same panel (the native drill:
        // the panel's content swaps from the menu list to the
        // page, and the page's back step returns to the list).
        // The content area on the right carries no settings
        // page but one: Help and feedback is presented there
        // (see help_open below), while every other page drills
        // into the panel and the right side keeps the empty
        // conversation placeholder. While the Edit profile
        // panel is open it takes the left panel's place
        // instead (the native S5 layout: the editor stays in
        // the list zone).
        let width = crate::state::list_panel_width(root.ctx().content_rect().width());
        let profile_open = self.panels.my_profile_open;
        // The Help destination is the exception: the panel
        // keeps the settings menu (its Help row shows
        // selected) and the page presents in the content area.
        let help_open = !profile_open
            && self.shell.settings_dest_open
            && self.settings.settings_tab.tab == "Help";
        let page_open = !profile_open
            && (self.shell.settings_dest_open || self.panels.settings_blocked_open)
            && !help_open;
        // The drill key for the panel slide: the landing is
        // depth 0, every page drilled into is depth 1, and the
        // key names the page so a page-to-page step (Privacy to
        // its blocked list) slides forward too. The blocked
        // list is Privacy's own sub-page, so it sits one depth
        // deeper: the step in slides forward and the step back
        // out slides back, instead of both reading as forward.
        let (page_key, page_depth) = if profile_open {
            (crate::shell::panel_key_str("profile"), 1)
        } else if self.panels.settings_blocked_open {
            (crate::shell::panel_key_str("blocked"), 2)
        } else if page_open {
            (
                crate::shell::panel_key_str(self.settings.settings_tab.tab),
                1 + self.settings.settings_tab.parents.len() as u8,
            )
        } else {
            (0, 0)
        };
        let mut profile_intents = crate::profile::MyProfileIntents::default();
        let panel = egui::Panel::left("settings_panel")
            .exact_size(width)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                profile_intents = self.with_panel_slide(ui, page_key, page_depth, |this, ui| {
                    let mut intents = crate::profile::MyProfileIntents::default();
                    if profile_open {
                        intents = this.settings_my_profile_body(ui, t);
                    } else if page_open {
                        this.settings_panel_page(ui, t);
                    } else {
                        this.settings_panel_body(ui, t);
                    }
                    intents
                });
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        self.apply_my_profile_intents(profile_intents);
        // The native landing state: the ordinary Chats empty
        // state on the right while Settings is open, the same
        // placeholder the conversation pane shows when no
        // chat is selected. With the Help destination open,
        // the Help and feedback page takes that area instead.
        if help_open {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_app))).show(
                root,
                |ui| {
                    self.draw_help_page(ui, t);
                },
            );
        } else {
            self.draw_conversation_placeholder(root);
        }
    }

    /// A picked row's page inside the two-pane left panel:
    /// the shared back header (chevron plus the row's title)
    /// over the page, and its back step closes the
    /// destination so the panel shows the menu list again.
    /// The Chats, Notifications and Privacy pages and the
    /// blocked-contacts page draw their own native back
    /// headers, so the shared one is skipped for them, the
    /// same rule the single-pane layout uses.
    fn settings_panel_page(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        if !self.panels.settings_blocked_open
            && self.settings.settings_tab.tab != "Chats"
            && self.settings.settings_tab.tab != "Notifications"
            && self.settings.settings_tab.tab != "Privacy & Security"
        {
            ui.horizontal(|ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronLeft,
                    32.0,
                    &crate::i18n::t("common.back"),
                    None,
                )
                .clicked()
                {
                    self.settings_back();
                }
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(tab_label(self.settings.settings_tab.tab))
                        .font(crate::theme::semibold(tokens::settings::HEADING_SIZE)),
                );
            });
            ui.add_space(SP_3_5);
        }
        self.settings_page(ui, t, true);
    }

    /// Single-pane Settings: the panel takes the whole width
    /// (its header chevron leaves Settings for the chats);
    /// picking a row swaps the panel for that row's page, and
    /// the page's chevron steps back to the panel. The
    /// two-step pattern the old full-screen settings used,
    /// generalized to the panel.
    fn draw_settings_single_pane(&mut self, root: &mut egui::Ui, t: core::theme::Tokens) {
        if self.panels.my_profile_open {
            self.draw_settings_single_pane_profile(root, t);
            return;
        }
        if !self.shell.settings_page_open {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(rgb(t.bg_panel))
                        .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
                )
                .show(root, |ui| {
                    self.with_panel_slide(ui, 0, 0, |this, ui| {
                        if crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::ChevronLeft,
                            32.0,
                            &crate::i18n::t("settings.back_chats"),
                            None,
                        )
                        .clicked()
                        {
                            this.shell.screen = crate::state::Screen::Chats;
                        }
                        this.settings_panel_body(ui, t);
                    });
                });
            // A panel frame ends the page visit: clearing the
            // painted frame makes the next page frame count as
            // a reopen in draw_settings.
            self.shell.settings_painted_frame = None;
            return;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_app))
                    .inner_margin(Margin::symmetric(28, SP_SECTION as i8)),
            )
            .show(root, |ui| {
                let (page_key, page_depth) = if self.panels.settings_blocked_open {
                    (crate::shell::panel_key_str("blocked"), 2)
                } else {
                    (
                        crate::shell::panel_key_str(self.settings.settings_tab.tab),
                        1 + self.settings.settings_tab.parents.len() as u8,
                    )
                };
                self.with_panel_slide(ui, page_key, page_depth, |this, ui| {
                    // The Chats, Notifications and Privacy
                    // pages draw their own native headers, so
                    // the shared single-pane header would
                    // double them; every other page keeps the
                    // shared header.
                    if this.settings.settings_tab.tab != "Chats"
                        && this.settings.settings_tab.tab != "Notifications"
                        && this.settings.settings_tab.tab != "Privacy & Security"
                    {
                        ui.horizontal(|ui| {
                            if crate::widgets::icon_button(
                                ui,
                                t,
                                crate::icons::Icon::ChevronLeft,
                                32.0,
                                &crate::i18n::t("common.back"),
                                None,
                            )
                            .clicked()
                            {
                                this.settings_back();
                            }
                            ui.add_space(SP_1);
                            ui.label(
                                RichText::new(tab_label(this.settings.settings_tab.tab))
                                    .font(crate::theme::semibold(tokens::settings::HEADING_SIZE)),
                            );
                        });
                        ui.add_space(SP_3_5);
                    }
                    this.settings_page(ui, t, false);
                });
            });
    }

    /// Single-pane Edit profile: the panel takes the whole
    /// width; its back arrow returns to the settings landing.
    fn draw_settings_single_pane_profile(&mut self, root: &mut egui::Ui, t: core::theme::Tokens) {
        // Single-pane: the Edit profile panel takes the
        // whole width, like every settings sub-panel in
        // this layout; its back arrow returns to the
        // settings landing.
        let mut profile_intents = crate::profile::MyProfileIntents::default();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                profile_intents = self.with_panel_slide(
                    ui,
                    crate::shell::panel_key_str("profile"),
                    1,
                    |this, ui| this.settings_my_profile_body(ui, t),
                );
            });
        self.apply_my_profile_intents(profile_intents);
        self.shell.settings_painted_frame = None;
    }

    /// The account's own phone number in display form
    /// ("+<digits>"), from the own-profile read-back's
    /// phone-number JID: the user part before the server,
    /// with any device suffix dropped. None before a
    /// read-back lands (demo mode, or a live session that
    /// has not adopted one yet). The profile editor's Phone
    /// row is its only reader: the identity read-back lives
    /// there, not on a settings page of its own.
    pub(crate) fn own_phone_number(&self) -> Option<String> {
        self.own_jids().into_iter().find_map(|jid| {
            if !jid.ends_with("@s.whatsapp.net") {
                return None;
            }
            let user = jid.split('@').next().unwrap_or("");
            let digits = user.split(':').next().unwrap_or("");
            if digits.is_empty() {
                None
            } else {
                Some(format!("+{digits}"))
            }
        })
    }

    /// The Edit profile panel's body in the settings flow:
    /// the profile editor drawn into the panel the settings
    /// layout is hosting (the left panel, or the full width
    /// in single-pane mode), with the account's phone number
    /// from the own-profile read-back above.
    fn settings_my_profile_body(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
    ) -> crate::profile::MyProfileIntents {
        let mode = self.my_profile_mode();
        let phone = self.own_phone_number();
        let username = self.own_username();
        // The own business profile section rides the same
        // panel under the personal form (live mode only:
        // the own-profile fetch needs a live session, and in
        // demo mode there is no account business profile to
        // load, so the section stays absent there rather
        // than loading forever).
        if mode == crate::profile::MyProfileMode::Live {
            self.ensure_own_business_profile();
        }
        let about_visibility = self
            .session
            .privacy_state
            .get("status")
            .map(|value| crate::live::privacy_value_label(value));
        let panels = &mut self.panels;
        let business = if mode == crate::profile::MyProfileMode::Live {
            Some(&mut panels.business)
        } else {
            None
        };
        crate::profile::draw_my_profile_body(
            ui,
            t,
            &mut panels.my_profile,
            mode,
            crate::profile::MyProfileRows {
                username: if username.is_empty() { None } else { Some(username.as_str()) },
                phone: phone.as_deref(),
                about_visibility: about_visibility.as_deref(),
            },
            business,
        )
    }

    /// Applies the Edit profile panel's intents after its
    /// draw (the pattern the modal host used). The panel
    /// has no save button: a committed field editor raises
    /// `save`, a photo removal raises `remove_photo` (no UI
    /// raises it anymore; native Edit profile has no Remove
    /// photo button), and a photo pick that actually landed
    /// raises it too; all three persist at once through the
    /// in-place save, and the panel stays open. The back
    /// arrow's close intent returns to the settings landing
    /// by clearing the open flag.
    fn apply_my_profile_intents(&mut self, intents: crate::profile::MyProfileIntents) {
        if intents.pick_photo {
            let picked_before = self.panels.my_profile.picked_photo.clone();
            let path_before = self.panels.my_profile.photo_path.clone();
            self.pick_my_profile_photo();
            let landed = self.panels.my_profile.picked_photo != picked_before
                || self.panels.my_profile.photo_path != path_before;
            if landed {
                self.save_my_profile_in_place();
            }
        }
        if intents.save || intents.remove_photo {
            self.save_my_profile_in_place();
        }
        // Commit before edit: a box losing focus to the
        // next field's tap saves in place first, and only
        // then does the tapped field seed its draft, so
        // the save never reads a freshly reseeded draft.
        if let Some(field) = intents.own_business_commit {
            self.commit_own_business_field(field);
        }
        if intents.own_business_edit.is_some() {
            self.begin_own_business_field();
        }
        if intents.own_business_cancel {
            self.cancel_own_business_field();
        }
        if intents.own_business_fetch_categories {
            self.ensure_business_categories();
        }
        if intents.own_business_retry_profile {
            self.retry_own_business_profile();
        }
        if intents.open_about_visibility {
            self.panels.my_profile_open = false;
            self.settings.settings_tab.parents.clear();
            self.settings.settings_tab.tab = "Privacy & Security";
            self.clear_settings_subpages();
            self.panels.privacy_subpage = Some("about");
            self.shell.settings_dest_open = true;
            // Single-pane keys the open page off this
            // flag; without it the drill landed back on
            // the panel list instead of the subpage.
            self.shell.settings_page_open = true;
        }
        if intents.close {
            self.panels.my_profile_open = false;
        }
    }

    /// The account name the panel header titles itself with:
    /// the profile's own name once seeded, else the account
    /// read-back's name, else the signed-in session's label,
    /// else the demo account's name (the same fallback chain
    /// the account popup's header uses).
    pub(super) fn settings_account_name(&self) -> String {
        let own = self.panels.my_profile.name.trim();
        if !own.is_empty() {
            return own.to_owned();
        }
        if let Some(account) = &self.panels.my_profile.account {
            if !account.name.trim().is_empty() {
                return account.name.clone();
            }
        }
        if self.session.live_mode {
            return self.session.live.as_ref().map_or_else(
                || crate::i18n::t("settings.live_account"),
                |s| {
                    if s.account.is_empty() {
                        crate::i18n::t("settings.live_account")
                    } else {
                        s.account.clone()
                    }
                },
            );
        }
        "t3z4".to_owned()
    }

    /// The settings panel's body, shared by the two-pane
    /// left panel and the single-pane full-width panel: the
    /// account name as the title, the search field under it,
    /// the centred avatar block, and the menu rows the search
    /// keeps. Log out lives in the account menu, not here:
    /// the native S4 row list carries no Log out row.
    pub(super) fn settings_panel_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let name = self.settings_account_name();
        let name = crate::widgets::ellipsize(
            ui,
            &name,
            crate::theme::semibold(tokens::TEXT_HEADING),
            ui.available_width(),
        );
        ui.label(RichText::new(name).font(crate::theme::semibold(tokens::TEXT_HEADING)));
        ui.add_space(SP_2_5);
        let search = crate::widgets::text_field(
            ui,
            t,
            &mut self.settings.settings_search,
            &crate::i18n::t("settings.panel_search"),
            ui.available_width().max(120.0),
        );
        ui.add_space(SP_2);
        let query = self.settings.settings_search.trim().to_lowercase();
        let scroll_h = ui.available_height().max(80.0);
        // One arrow-key walk over the panel: the avatar
        // block first, then the menu rows the search keeps,
        // with ArrowDown entering from the search field.
        crate::widgets::list_nav_begin(ui.ctx(), "settings_panel", Some(search.id), None, scroll_h);
        crate::widgets::show_scroll_area_at_panel_edge(
            ui,
            "settings_panel",
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(scroll_h),
            |ui| {
                if query.is_empty() {
                    self.settings_avatar_block(ui, t);
                    ui.add_space(SP_3);
                    if self.session.live.as_ref().is_some_and(|session| session.sync_paused) {
                        settings_sync_paused_row(ui, t);
                        ui.add_space(SP_2);
                    }
                }
                let rows = panel_rows_for_query(&query);
                for row in rows {
                    let selected = self.shell.settings_dest_open
                        && row.tab.is_some()
                        && row.tab == Some(self.settings.settings_tab.tab);
                    let dot = row.id == "help" && self.update_available();
                    if settings_panel_row(ui, t, row, selected, dot) {
                        match row.tab {
                            Some(tab) => self.open_settings_panel_tab(tab),
                            None if row.id == "shortcuts" => {
                                // The Keyboard shortcuts row
                                // opens the shortcuts dialog
                                // directly, the native entry's
                                // destination: there is no
                                // shortcuts page behind it.
                                self.shell.shortcuts_open = true;
                            }
                            None => {
                                // The Profile row opens the Edit
                                // profile panel in this same panel
                                // zone (see draw_settings).
                                self.open_my_profile();
                            }
                        }
                    }
                }
                if !query.is_empty() && panel_rows_for_query(&query).is_empty() {
                    crate::empty_states::inline(
                        ui,
                        t,
                        crate::empty_states::Pictogram::Search,
                        &crate::i18n::t("settings.no_match"),
                    );
                }
            },
        );
        crate::widgets::list_nav_end(ui.ctx(), "settings_panel");
    }

    /// The panel's centred identity block: the thought
    /// bubble over a large own avatar. The bubble carries
    /// the profile's about line (the existing status text)
    /// when one is set, and the native placeholder line
    /// otherwise. The whole block is the account surface's
    /// entry point: it opens the account popup (My Profile,
    /// connection, log out, quit), the door the old profile
    /// header row carried, so every account action stays
    /// reachable from the panel. The opening frame is
    /// recorded so the modal's outside-click check does not
    /// read this click as a dismissal.
    fn settings_avatar_block(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let about = self.panels.my_profile.about.trim();
        let bubble_text = if about.is_empty() {
            crate::i18n::t("settings.panel_mood_hint")
        } else {
            about.to_owned()
        };
        let bubble_font = FontId::proportional(tokens::TEXT_BODY2);
        let text_w = ui.ctx().fonts_mut(|f| {
            f.layout_no_wrap(bubble_text.clone(), bubble_font.clone(), egui::Color32::WHITE)
                .size()
                .x
        });
        let bubble_w = (text_w + 36.0).min(ui.available_width());
        let bubble_h = 34.0;
        // The native avatar disc spans about a third of the
        // panel's width (measured on the native refs: a
        // ~150 px disc across the ~450 px settings panel of
        // image-c45aab2e.png), so the radius follows the
        // panel width instead of a fixed size.
        let avatar_r = ui.available_width() / 6.0;
        // The thought bubble's tail is two descending dots
        // between the pill and the disc (measured on the
        // same refs): a larger dot tucked under the pill,
        // then a smaller one, both sized off the disc.
        let dot_big_r = avatar_r * 0.15;
        let dot_small_r = avatar_r * 0.075;
        let tail_h = dot_big_r * 2.0 + dot_small_r * 2.0 + 4.0;
        let total_h = bubble_h + tail_h + avatar_r * 2.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), total_h), Sense::click());
        crate::widgets::list_nav_register(ui, &response);
        let bubble = egui::Rect::from_min_size(
            Pos2::new(rect.center().x - bubble_w / 2.0, rect.top()),
            Vec2::new(bubble_w, bubble_h),
        );
        ui.painter().rect_filled(
            bubble,
            CornerRadius::same((bubble_h / 2.0) as u8),
            rgb(t.bg_search),
        );
        // The thought bubble's tail: two descending dots,
        // the larger tucked under the pill and the smaller
        // below it, pointing at the avatar.
        let dot_big_c = Pos2::new(rect.center().x, bubble.bottom() + dot_big_r * 0.55);
        ui.painter().circle_filled(dot_big_c, dot_big_r, rgb(t.bg_search));
        ui.painter().circle_filled(
            Pos2::new(rect.center().x, dot_big_c.y + dot_big_r + 2.0 + dot_small_r),
            dot_small_r,
            rgb(t.bg_search),
        );
        let shown =
            crate::widgets::ellipsize(ui, &bubble_text, bubble_font.clone(), bubble_w - 24.0);
        ui.painter().text(
            bubble.center(),
            egui::Align2::CENTER_CENTER,
            shown,
            bubble_font,
            rgb(t.text_secondary),
        );
        crate::profile::paint_my_avatar_disc(
            ui.painter(),
            Pos2::new(rect.center().x, rect.top() + bubble_h + tail_h + avatar_r),
            avatar_r,
            &self.panels.my_profile,
            t,
        );
        let block_label = if self.panels.my_profile.name.trim().is_empty() {
            bubble_text.clone()
        } else {
            format!("{}, {}", self.panels.my_profile.name.trim(), bubble_text)
        };
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, block_label.clone())
        });
        if response.has_focus() {
            crate::widgets::paint_row_focus_ring(ui, t, rect);
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.shell.account_menu_open = true;
            self.shell.account_menu_open_frame = Some(ui.ctx().cumulative_frame_nr());
        }
    }

    /// The selected category's page in its scroll area, shared
    /// by the two-pane layout (inside the left panel, under
    /// the shared back header) and the single-pane layout
    /// (the whole width). `at_panel_edge` is the two-pane
    /// case: the page's bar then hugs the left panel's right
    /// edge (see `show_scroll_area_at_panel_edge`); the
    /// single-pane page sits in its own wider frame, where
    /// the bar hugs the window edge through
    /// `show_scroll_area_at_right_edge` with the frame's
    /// 28 px inset.
    /// The settings page crossfade progress for this frame:
    /// a key change arms the fade, retargeting a run still in
    /// flight so rapid tab switches keep their opacity
    /// instead of dropping back to transparent.
    fn settings_fade_p(&mut self, ui: &egui::Ui) -> f32 {
        let key = (self.settings.settings_tab.tab, self.panels.settings_blocked_open);
        match self.shell.anim.settings_key {
            None => self.shell.anim.settings_key = Some(key),
            Some(prev) if prev != key => {
                self.shell.anim.settings_key = Some(key);
                let slot = self.shell.anim.settings_fade;
                self.shell.anim.settings_fade =
                    Some(self.retarget_or_fresh(slot, crate::motion::dur::SWITCH, ui.ctx()));
            }
            _ => {}
        }
        let now = ui.ctx().input(|i| i.time);
        crate::motion::Anim::drive_with(
            &mut self.shell.anim.settings_fade,
            ui.ctx(),
            now,
            crate::motion::ease_wa_signature,
        )
        .clamp(0.0, 1.0)
    }

    fn settings_page(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, at_panel_edge: bool) {
        // A tab switch (or the blocked page opening or closing)
        // crossfades the page in on the motion system's SWITCH
        // run, the way screen switches fade in the shell: the
        // nav column beside it never fades, only the page does.
        // The key is compared before the page draws, and the nav
        // is drawn earlier in the same frame, so a click's first
        // frame of the new page already starts at zero.
        let fade_p = self.settings_fade_p(ui);
        let page_area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        let page_body = |ui: &mut egui::Ui| {
            if fade_p < 0.999 {
                ui.set_opacity(fade_p);
            }
            // The page itself is a vertical stack whatever
            // layout the hosting scroll area inherits, so
            // force it here.
            ui.vertical(|ui| {
                // The 680 cap holds when the window offers
                // it; below that the column takes what the
                // window actually has, so the page shrinks
                // instead of clipping at the window edge
                // under display scaling.
                ui.set_max_width(ui.available_width().min(680.0));
                if self.panels.settings_blocked_open {
                    // The blocked-contacts page lives inside
                    // the settings panel (reached from Privacy
                    // & Security): a left list panel like every
                    // secondary surface, never a full screen.
                    self.page_blocked(ui, t);
                } else {
                    // Settings pages carry the reference
                    // client's 24 px content inset: the page
                    // title, the section headers and the row
                    // titles all share that one left axis, and
                    // controls end the same distance from the
                    // right edge. The blocked page above is a
                    // list panel and keeps the list geometry.
                    egui::Frame::new().inner_margin(Margin::symmetric(24, 0)).show(ui, |ui| {
                        match self.settings.settings_tab.tab {
                            "Chats" => self.page_chats(ui, t),
                            "Notifications" => self.page_notifications(ui, t),
                            "Privacy & Security" => self.page_privacy(ui, t),
                            "Help" => self.page_help(ui, t),
                            "About" => self.page_about(ui, t),
                            "Advanced" => super::advanced::page_advanced(self, ui, t),
                            "Custom Theme" => super::custom_theme::page_custom_theme(self, ui, t),
                            // Any other tab value is stale
                            // (the removed Appearance page is
                            // the one a stored or launched
                            // state can still name): it lands
                            // on the Chats page, the theme
                            // row's native home, never on a
                            // page it did not ask for.
                            _ => self.page_chats(ui, t),
                        }
                    });
                }
                ui.add_space(SP_3);
            });
        };
        if at_panel_edge {
            crate::widgets::show_scroll_area_at_panel_edge(
                ui,
                "settings_page",
                page_area,
                page_body,
            );
        } else {
            // The single-pane page's frame insets its content
            // by 28 px on the sides, so the plain area's bar
            // would float one inset inside the window edge;
            // the right-edge variant docks it instead.
            crate::widgets::show_scroll_area_at_right_edge(
                ui,
                "settings_page",
                page_area,
                28.0,
                page_body,
            );
        }
    }

    /// Clears every page-local drill state. A subpage
    /// belongs to the visit that opened it: leaving the
    /// page (the shared back header above a Privacy
    /// subpage, a panel row pick while Help shows a
    /// subpage) must not resurrect that subpage on the
    /// next visit, skipping the page home the row names.
    pub(crate) fn clear_settings_subpages(&mut self) {
        self.panels.settings_blocked_open = false;
        self.panels.block_picker_open = false;
        self.panels.privacy_subpage = None;
        self.session.privacy_exceptions_open = None;
        self.panels.help_subpage = None;
        self.panels.notify_subpage = None;
    }

    /// Opens a settings page from its panel row: a fresh
    /// visit at the page home, with no parent stack and
    /// no subpage left over from an earlier visit.
    pub(crate) fn open_settings_panel_tab(&mut self, tab: &'static str) {
        self.settings.settings_tab.parents.clear();
        self.settings.settings_tab.tab = tab;
        self.clear_settings_subpages();
        self.shell.settings_dest_open = true;
        // In single-pane mode this swaps the panel for
        // the page (ignored in two-pane mode).
        self.shell.settings_page_open = true;
    }

    /// Drills from the current settings page into
    /// another page, remembering the parent so the back
    /// step returns there instead of the settings home
    /// (Custom Theme from Advanced is the case the owner
    /// caught). A drill to the page already showing is
    /// a no-op and pushes nothing.
    pub(crate) fn open_settings_page(&mut self, tab: &'static str) {
        if self.shell.settings_dest_open && self.settings.settings_tab.tab != tab {
            self.settings.settings_tab.parents.push(self.settings.settings_tab.tab);
        }
        self.settings.settings_tab.tab = tab;
        self.shell.settings_dest_open = true;
        self.shell.settings_page_open = true;
    }

    /// The settings back step, shared by every page
    /// header: pop to the parent page when this page
    /// was drilled into from one, else close the
    /// destination and return to the settings home list
    /// (single-pane swaps the page back for the panel
    /// list through `settings_page_open`).
    pub(crate) fn settings_back(&mut self) {
        match self.settings.settings_tab.parents.pop() {
            Some(parent) => {
                self.settings.settings_tab.tab = parent;
                self.shell.settings_dest_open = true;
                self.shell.settings_page_open = true;
            }
            None => {
                self.clear_settings_subpages();
                self.shell.settings_dest_open = false;
                self.shell.settings_page_open = false;
            }
        }
    }

    /// Jumps to one settings row: switch to the row's page,
    /// open it (in single-pane mode the page replaces the
    /// category list), and clear the search field. A shortcut
    /// entry has no page: the jump raises the shortcuts
    /// dialog and leaves the current page alone.
    pub(crate) fn open_setting(&mut self, tab: &'static str, id: &'static str) {
        if tab == "Shortcuts" {
            // The dialog is the whole destination: the
            // page behind it stays exactly as it was. In
            // particular a jump from the panel list must
            // not open whatever stale tab was last shown
            // behind the dialog.
            self.shell.shortcuts_open = true;
            self.settings.settings_search.clear();
            return;
        }
        self.settings.settings_tab.parents.clear();
        self.settings.settings_tab.tab = tab;
        self.clear_settings_subpages();
        // The jump lands on the surface that paints the row:
        // the lock code lives inside the app lock subpage.
        // Open that subpage for it, and clear any stale
        // subpage for the rest.
        self.panels.privacy_subpage =
            if id == "privacy.lock_code" { Some("app_lock") } else { None };
        // The Help rows live one drill down: the WhatsApp
        // pair inside the WhatsApp help sub-page, Contact us
        // inside the project sub-page. Open the sub-page
        // that paints the row, and clear any stale one for
        // the rest.
        self.panels.help_subpage = match id {
            "help.help_center" | "help.privacy_policy" => Some("whatsapp"),
            "help.contact_us" => Some("github"),
            _ => None,
        };
        self.shell.settings_dest_open = true;
        self.shell.settings_page_open = true;
        self.settings.settings_search.clear();
    }

    /// Persists the settings document after a settings
    /// surface changed it, surfacing a failed save as an
    /// error notice. A settings change that cannot be
    /// written would otherwise look applied and silently
    /// revert on the next launch; the notice is the honest
    /// state, the same treatment the autostart flip
    /// already gives its save.
    pub(super) fn persist_settings_or_notice(&mut self) {
        if let Err(error) = self.persist_settings() {
            self.shell.notice = Some(Notice::error(settings_save_failed_text(&error.to_string())));
        }
    }
}

/// The conditional sync-paused warning row of the native
/// Settings home: a yellow triangle with two lines beside
/// it, shown only while the catch-up drain stands
/// interrupted (the session's `sync_paused`). It is a
/// status row, not a destination: no click target.
pub(super) fn settings_sync_paused_row(ui: &mut egui::Ui, t: core::theme::Tokens) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::hover());
    let center = Pos2::new(rect.left() + 22.0, rect.center().y);
    let half = 11.0;
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - half),
            Pos2::new(center.x + half, center.y + half * 0.8),
            Pos2::new(center.x - half, center.y + half * 0.8),
        ],
        rgb(t.warning),
        egui::Stroke::NONE,
    ));
    ui.painter().text(
        Pos2::new(center.x, center.y + 3.0),
        egui::Align2::CENTER_CENTER,
        "!",
        crate::theme::semibold(tokens::settings::META_SIZE),
        rgb(t.bg_panel),
    );
    let text_x = rect.left() + 52.0;
    let wrap = (rect.right() - text_x).max(80.0);
    let title = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t("settings.sync_paused"),
        crate::theme::medium(tokens::TEXT_BODY),
        wrap,
    );
    ui.painter().text(
        Pos2::new(text_x, rect.top() + 8.0),
        egui::Align2::LEFT_TOP,
        title,
        crate::theme::medium(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let sub = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t("settings.sync_paused_sub"),
        FontId::proportional(tokens::TEXT_BODY2),
        wrap,
    );
    ui.painter().text(
        Pos2::new(text_x, rect.top() + 30.0),
        egui::Align2::LEFT_TOP,
        sub,
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(t.text_secondary),
    );
}

/// Page title, the same on every settings page: the heading
/// step in semibold, the reference client's settings page
/// title. No description line under it: entries in this app
/// read as title plus control, the native settings pattern.
pub(super) fn page_header(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).font(crate::theme::semibold(crate::theme::TEXT_HEADING)));
    ui.add_space(SP_4);
}

/// Section header above a settings group: semibold at the
/// 14 px step in the secondary tone, the native settings
/// panel's section line. SP_2 of air under it binds the
/// label to its group; the larger gap belongs above the
/// label, where the previous group's close puts it.
pub(super) fn group_label(ui: &mut egui::Ui, t: core::theme::Tokens, text: &str) {
    ui.label(
        RichText::new(text)
            .font(crate::theme::semibold(crate::tokens::TEXT_BODY2))
            .color(rgb(t.text_secondary)),
    );
    ui.add_space(SP_2);
}

/// One group of settings rows. The group is flat, the
/// reference client's presentation: no card fill, no
/// radius, no shadow, and no hairline under it; the rows
/// sit on the page itself at the page inset, and the
/// group closes with air alone (SP_4 twice), so the next
/// section label lands 32 px below the last row on every
/// page. Call sites add no space of their own between
/// groups: this close plus `group_label` own the rhythm.
pub(super) fn settings_card(
    ui: &mut egui::Ui,
    _t: core::theme::Tokens,
    body: impl FnOnce(&mut egui::Ui),
) {
    body(ui);
    ui.add_space(SP_4);
    ui.add_space(SP_4);
}
