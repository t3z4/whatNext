use crate::state::{App, Screen, RAIL_WIDTH};
use crate::theme::{rgb, SP_1, SP_2};
use crate::widgets::rail_button;
use core::filter::total_unread;
use core::theme::Tokens;
use eframe::egui::{self, Align, Layout, Sense, Vec2};

impl App {
    // Rail: the reference client's left-edge navigation
    // column. The phone arrangement (portrait mode) has no
    // rail at all (the bottom bar takes its place); every
    // other mode draws it, single-pane included.
    //
    // Order follows the reference rail (REPORT section 2.1):
    // Chats, Calls, Status, Channels, Communities, Meta AI,
    // then the lower set with the own avatar at the bottom.
    // There is no switch-account icon and no BETA label: the
    // profile avatar at the bottom left is the account door,
    // matching native. The gallery icon does not ship either:
    // it opened the cross-chat Media hub, an invented
    // composite with no native counterpart (WhatsApp
    // galleries are per chat), removed in . The Meta AI
    // flower always shows; its click still needs an offered
    // bot (see `meta_ai_chat_id`), otherwise it is a no-op.
    // The update entry (owner order) sits above the
    // bug center entry.
    pub(crate) fn draw_rail(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let unread = total_unread(&self.chatlist.chats);
        let status_unviewed = self.updates_has_unviewed();
        let panel = egui::Panel::left("rail")
            .exact_size(RAIL_WIDTH)
            .resizable(false)
            .frame(egui::Frame::new().fill(rgb(t.bg_app)))
            .show(root, |ui| {
                ui.vertical_centered(|ui| {
                    // No app logo, the rail starts straight with navigation.
                    ui.add_space(SP_2);
                    // The reference client's rail set, in its
                    // order: Chats, Calls, Status, Channels,
                    // Communities. Starred, Archived and the
                    // group filter live in the chat list's own
                    // surfaces, not on the rail.
                    let rail_labels = [
                        (Screen::Chats, crate::icons::Icon::ChatLines, crate::i18n::t("nav.chats")),
                        (Screen::Calls, crate::icons::Icon::Phone, crate::i18n::t("nav.calls")),
                        (
                            Screen::Updates,
                            crate::icons::Icon::Status,
                            crate::i18n::t("nav.updates"),
                        ),
                        (
                            Screen::Channels,
                            crate::icons::Icon::Channel,
                            crate::i18n::t("nav.channels"),
                        ),
                        (
                            Screen::Communities,
                            crate::icons::Icon::Communities,
                            crate::i18n::t("nav.communities"),
                        ),
                    ];
                    for (screen, icon, label) in &rail_labels {
                        let screen = *screen;
                        // The badge language: Chats carries the
                        // total unread count pill; Status carries
                        // the plain accent dot while an unviewed
                        // update exists. Channels carries no
                        // marker: the corpus documents the dot
                        // for Status only (REPORT section 2.1;
                        // ).
                        let count = match screen {
                            Screen::Chats => unread,
                            _ => 0,
                        };
                        let dot = screen == Screen::Updates && status_unviewed;
                        let a11y = nav_a11y_label(label, count, dot);
                        if rail_button(
                            ui,
                            *icon,
                            label,
                            &a11y,
                            Some(self.shell.screen == screen),
                            count,
                            dot,
                            t,
                        ) {
                            self.shell.screen = screen;
                            // Rail navigation lands on the new
                            // screen's list; only in single-pane
                            // mode does that close the conversation.
                            if self.shell.single_pane {
                                self.shell.conversation_open = false;
                            }
                            self.chatlist.filter = screen.filter();
                            self.panels.open_community = None;
                            self.panels.community_home_from_overview = false;
                            self.panels.community_origin = None;
                        }
                        ui.add_space(SP_1);
                    }
                    self.rail_meta_ai_entry(ui, t);
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        ui.add_space(SP_2);
                        self.rail_profile_entry(ui, t);
                        ui.add_space(SP_1);
                        self.rail_bug_center_entry(ui, t);
                        ui.add_space(SP_1);
                        // The update entry, above the bug center
                        // entry: a click opens the update
                        // dialog (and starts a manual check when
                        // nothing stands); the dot is the standing
                        // offer or staged restart, the same signal
                        // the Settings > About row carries.
                        {
                            let dot = self.update_available();
                            let label = crate::i18n::t("nav.update");
                            // The tooltip stays the plain entry
                            // name; the accessible name says
                            // when an update is standing.
                            let a11y = if dot {
                                crate::i18n::t("about_page.dialog_title_available")
                            } else {
                                label.clone()
                            };
                            if rail_button(
                                ui,
                                crate::icons::Icon::Update,
                                &label,
                                &a11y,
                                None,
                                0,
                                dot,
                                t,
                            ) {
                                let ctx = ui.ctx().clone();
                                self.open_update_dialog(&ctx);
                            }
                        }
                    });
                });
            });
        // The rail sits one ladder step above the panel; the
        // crisp column line closes the step so the boundary
        // reads as a deliberate line.
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
    }

    /// The Meta AI flower, directly after Communities: the reference
    /// shows it unconditionally in the top set (REPORT section 2.1;
    /// ). Its click opens the bot chat when one is offered,
    /// and is a no-op otherwise (see `meta_ai_chat_id`).
    fn rail_meta_ai_entry(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let selected = self.meta_ai_chat_id().is_some_and(|meta_id| {
            self.shell.screen == Screen::Chats && self.chatlist.selected_chat == meta_id
        });
        let label = crate::i18n::t("nav.meta_ai");
        if rail_button(ui, crate::icons::Icon::MetaAi, &label, &label, Some(selected), 0, false, t)
        {
            self.open_meta_ai_chat();
        }
    }

    /// The bug center entry in the rail's lower set, directly
    /// above the profile avatar: a click opens the collected
    /// error log in the left panel. The dot is an unviewed
    /// entry, the same signal the Status and Channels entries
    /// carry; opening the panel clears it.
    fn rail_bug_center_entry(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let dot = self.shell.bug_log.unseen_count() > 0;
        let label = crate::i18n::t("nav.bug_center");
        let selected = self.shell.bug_log.open;
        let a11y = nav_a11y_label(&label, 0, dot);
        if rail_button(ui, crate::icons::Icon::BugReport, &label, &a11y, Some(selected), 0, dot, t)
        {
            self.shell.bug_log.open = !self.shell.bug_log.open;
        }
    }

    /// The profile entry at the rail's bottom: the own
    /// avatar disc in a 40-point allocation with the halo
    /// wash, crossfading on the shared factors like every
    /// other rail control. The allocation is the rail
    /// button's 40 so the bottom cluster keeps the rail's
    /// rhythm; the disc painted in it is the native profile
    /// disc, measured at 24 points across.
    fn rail_profile_entry(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
        self.shell.profile_anchor = Some(rect.center());
        // Pointer feedback: a halo wash behind
        // the disc, crossfading on the shared
        // factors like every other rail control.
        let hov = crate::anim::hover_factor(ui, "rail_profile_avatar", resp.hovered());
        let press =
            crate::anim::press_factor(ui, "rail_profile_avatar", resp.is_pointer_button_down_on());
        // One wash at the stronger of the two alphas: the
        // branched form suppressed the hover wash while the
        // press decayed, then snapped it back in.
        let wash_a = (hov * 115.0).max(press * 170.0);
        if wash_a > 0.5 {
            ui.painter().circle_filled(
                rect.center(),
                15.0,
                crate::theme::glass_wash(t, t.bg_panel_alt, wash_a as u8),
            );
        }
        if resp.has_focus() {
            ui.painter().circle_stroke(
                rect.center(),
                19.25,
                egui::Stroke::new(1.5_f32, rgb(t.accent)),
            );
        }
        crate::profile::paint_my_avatar_disc(
            ui.painter(),
            rect.center(),
            12.0,
            &self.panels.my_profile,
            t,
        );
        // The keyboard focus ring, the rail button's own
        // circle: the avatar is a click target like every
        // other rail control, so tabbing to it must show.
        if resp.has_focus() {
            ui.painter().circle_stroke(
                rect.center(),
                19.25,
                egui::Stroke::new(1.5_f32, rgb(t.accent)),
            );
        }
        let account_label = crate::i18n::t("nav.account");
        let menu_open = self.shell.account_menu_open;
        resp.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, account_label);
            info.selected = Some(menu_open);
            info
        });
        if resp.clicked() {
            // The avatar is the account popup's
            // door (owner's ruling, 6 Dec 2026:
            // the switcher lives in the sidebar,
            // not riding through Settings).
            self.toggle_account_menu(ui.ctx());
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t("nav.account"));
    }

    /// Toggles the account popup. The opening frame is recorded
    /// because the popup is drawn later in this same frame and
    /// its outside-click check must not read this click as a
    /// dismissal.
    fn toggle_account_menu(&mut self, ctx: &egui::Context) {
        self.shell.account_menu_open = !self.shell.account_menu_open;
        if self.shell.account_menu_open {
            self.shell.account_menu_open_frame = Some(ctx.cumulative_frame_nr());
        }
    }

    /// The Meta AI chat's ID when the entry may show: the bot
    /// the backend's directory read offered this account, or a
    /// bot chat already standing in the roster (an account with
    /// history with the assistant keeps its entry even before a
    /// fresh directory answer lands). No offer and no chat: no
    /// entry (the rail flower still shows; its click is then a
    /// no-op, see `open_meta_ai_chat`).
    pub(crate) fn meta_ai_chat_id(&self) -> Option<u64> {
        if let Some(session) = &self.session.live {
            if let Some(jid) = &session.meta_ai_jid {
                return Some(crate::live::jid_id(jid));
            }
        }
        self.chatlist.chats.iter().find(|c| c.meta_ai).map(|c| c.id)
    }

    /// Opens the Meta AI chat from the rail entry. A chat
    /// already in the roster is selected in place; an offered
    /// chat never opened stands in the detached slot (the
    /// community announcement pattern) until its first messages
    /// land it in the roster.
    pub(crate) fn open_meta_ai_chat(&mut self) {
        let Some(id) = self.meta_ai_chat_id() else {
            return;
        };
        if !self.chatlist.chats.iter().any(|c| c.id == id)
            && self.conversation.detached_chat.as_ref().is_none_or(|c| c.id != id)
        {
            let offered =
                self.session.live.as_ref().is_some_and(|session| session.meta_ai_jid.is_some());
            if offered {
                self.conversation.detached_chat = Some(core::model::Chat {
                    id,
                    kind: core::model::ChatKind::Dm,
                    title: "Meta AI".to_owned(),
                    subtitle: String::new(),
                    preview: String::new(),
                    preview_sender: None,
                    preview_mine: false,
                    preview_delivery: None,
                    preview_media: None,
                    time: String::new(),
                    unread: 0,
                    mentions: 0,
                    pinned: false,
                    archived: false,
                    locked: false,
                    ephemeral_secs: 0,
                    muted: false,
                    mute_until: 0,
                    favorite: false,
                    avatar_seed: (id % 251) as u8,
                    verified: true,
                    meta_ai: true,
                    community: None,
                    messages: Vec::new(),
                });
            }
        }
        self.shell.screen = Screen::Chats;
        if self.shell.single_pane {
            self.shell.conversation_open = true;
        }
        self.chatlist.filter = Screen::Chats.filter();
        self.panels.open_community = None;
        self.panels.community_home_from_overview = false;
        self.panels.community_origin = None;
        self.select_chat_now(id);
    }
}

/// The navigation entry's accessible name: the plain label, plus
/// what its badge or dot says visually, so a screen reader
/// hears the unread count or the new-content marker the
/// sighted user sees. The tooltip keeps the plain label.
pub(crate) fn nav_a11y_label(label: &str, count: u32, dot: bool) -> String {
    if count == 1 {
        format!("{label}, {}", crate::i18n::t("nav.badge_unread_one"))
    } else if count > 1 {
        format!("{label}, {}", crate::i18n::tf("nav.badge_unread", "count", &count.to_string()))
    } else if dot {
        format!("{label}, {}", crate::i18n::t("nav.badge_new"))
    } else {
        label.to_owned()
    }
}
