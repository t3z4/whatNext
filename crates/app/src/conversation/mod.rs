//! Conversation screen: the header and the panel shell live
//! here; the message stream is in `stream`, the composer in
//! `composer`.

pub(crate) mod anchor;
mod chrome;
mod composer;
mod composer_mentions;
mod composer_recording;
mod dock_overlay;
mod message_select;
mod quote_jump;
mod search_panel;
pub(crate) mod selection;
mod stream;

/// The stream's centered system pill, shared with the bubble
/// renderer (its system-message fallback draws the same pill).
pub(crate) use composer::composer_input_id;
pub(crate) use stream::{notice_card, otp_notice_bubble, system_pill, SystemPillKind};

/// The floating composer's lift off the bottom edge of the
/// conversation panel: the composer stack, the stream's bottom
/// clearance and the scroll-to-bottom button all derive their
/// positions from this one measure, so the stream can never
/// slide under the composer and the button can never overlap
/// the stream.
pub(crate) const COMPOSER_LIFT: f32 = 12.0;

/// The breathing room between the last bubble and the top of
/// the floating composer stack, reserved as the stream's
/// bottom inset on top of the composer's own height and lift.
pub(crate) const STREAM_COMPOSER_GAP: f32 = 8.0;

/// The gap between the scroll-to-bottom button and the top of
/// the floating composer stack: the button parks above the
/// composer, never over the messages.
pub(crate) const SCROLL_BUTTON_GAP: f32 = 8.0;

/// The stream's bottom inset for a composer stack of height
/// `stack_h`: the stack itself, its lift off the bottom edge,
/// and the gap above it. The last bubble always rests at
/// least this far above the panel's bottom edge, fully clear
/// of the composer.
pub(crate) fn composer_clearance(stack_h: f32) -> f32 {
    stack_h + COMPOSER_LIFT + STREAM_COMPOSER_GAP
}

/// The top edge of the scroll-to-bottom button for a stream
/// panel ending at `full_bottom` with a composer stack of
/// height `stack_h`: the button's bottom sits
/// [`SCROLL_BUTTON_GAP`] above the composer's top edge.
pub(crate) fn scroll_bottom_button_top(full_bottom: f32, stack_h: f32, size: f32) -> f32 {
    full_bottom - COMPOSER_LIFT - stack_h - SCROLL_BUTTON_GAP - size
}

/// The in-chat search cache's content fold: an
/// FNV pass over each message's id, visible text and
/// deleted flag, exactly the fields the text matcher
/// reads, so an in-place change the matcher can see (a
/// body edit, a revoke, a document's name or a media
/// caption carried on the kind) moves the key
/// without moving the conversation's length or edge ids.
/// The stream pre-pass folds bodies into its own memo
/// key for the same blindness.
pub(crate) fn chat_search_fold(conversation: &[core::model::Message]) -> u64 {
    let mut fold: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for b in bytes {
            fold ^= u64::from(*b);
            fold = fold.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for m in conversation {
        mix(&m.id.to_le_bytes());
        mix(core::filter::visible_text(m).as_bytes());
        mix(&[u8::from(m.deleted)]);
    }
    fold
}

use crate::bubble::{message_bubble, BubbleAction, MediaCtx};
use crate::state::App;
use crate::theme::{rgb, SP_1, SP_2, SP_HALF};
use core::model::{Delivery, Message};
use core::theme::Tokens;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke, Vec2,
};

/// The conversation column's side margin: the stream, the
/// composer stack and the scroll-to-bottom button all inset
/// from the panel edges by this one measure. A phone-width
/// pane keeps a small fixed inset instead: the percentage
/// would still leave the composer pill too little width for
/// its input.
pub(super) fn side_margin(panel_w: f32) -> f32 {
    if panel_w < 480.0 {
        10.0
    } else {
        (panel_w * 0.055).clamp(14.0, 72.0)
    }
}

/// The content width of a composer-anchored chooser popup
/// (quick replies, mentions): the composer width less its
/// side margins and the reserved send slot, floored at
/// 200 pt while the pane can hold that floor. The floor
/// yields to the pane itself (less the popup frame's side
/// margins) so a raised render scale, which shrinks the
/// point width under the window minimum, cannot push the
/// popup past the conversation's right edge.
pub(super) fn composer_popup_width(panel_w: f32, fmargin: f32) -> f32 {
    let cap = (panel_w - fmargin * 2.0 - 24.0).max(0.0);
    (panel_w - fmargin * 2.0 - 90.0).max(200.0_f32.min(cap)).min(cap)
}

/// Re-seeds an [`egui::Area`]'s stored width from the width the
/// caller is about to dictate to its content. An Area positions
/// itself from the size stored last frame, before its content
/// lays out, and egui clamps that rect into the window: after a
/// window shrink the stored width still belongs to the wider
/// layout, the rect overflows the window on the right, and the
/// clamp shoves the Area left by the overflow until a later
/// frame stores the new size (the composer pill
/// sat ~87 px left for seconds after a shrink). A floating
/// surface whose width is dictated from the current panel rect
/// on every frame must store that width before it is shown, so
/// its position is a pure function of the current panel, never
/// of a stale frame. The stored height is left alone: it is
/// genuinely measured from content, and the vertical anchor
/// comes from the caller's fixed position and pivot.
pub(crate) fn seed_area_width(ctx: &egui::Context, id: egui::Id, order: egui::Order, width: f32) {
    if let Some(mut state) = egui::AreaState::load(ctx, id) {
        if let Some(size) = state.size.as_mut() {
            size.x = width;
            ctx.memory_mut(|mem| {
                mem.areas_mut().set_state(egui::LayerId::new(order, id), state);
            });
        }
    }
}

impl App {
    /// The conversation header overflow menu: chat-level and
    /// feature actions live here, not as standing buttons in the
    /// chat surface.
    pub(crate) fn draw_header_menu(&mut self, ctx: &egui::Context) {
        // Visibility runs through the popup phase machine: the
        // menu keeps drawing while its exit runs, then stops.
        let Some(menu_p) =
            crate::anim::popup_phase(ctx, "header_menu", self.chatlist.header_menu_open)
        else {
            return;
        };
        let exiting = !self.chatlist.header_menu_open;
        let t = self.tokens();
        let chat = self.selected().clone();
        // A channel's header menu swaps the chat-only rows for
        // its own, in order: Channel info, mute toggle, unfollow
        // . Post view counts are not drawn; no such
        // field reaches the app (see docs/FEATURE-MATRIX.md).
        let is_channel = chat.kind == core::model::ChatKind::Channel;
        let channel_meta = if is_channel { self.channel_meta_for(chat.id) } else { None };
        let mut action: Option<&'static str> = None;
        let screen = ctx.content_rect();
        // The one menu popup shell draws the menu (anchored
        // top-right under the overflow button, fading and
        // scaling in from it on the house circ curve; the
        // exit is the same motion, shorter, reversed) and
        // reports Escape / outside-click dismissal; the rows
        // below only record the pick. The shell sizes the
        // menu to its content (A1-18), no fixed width.
        let ((), shown) = crate::widgets::menu_popup(
            ctx,
            t,
            "header_menu",
            menu_p,
            exiting,
            crate::widgets::MenuAnchor::At(Pos2::new(screen.right() - 252.0, 58.0)),
            Pos2::new(screen.right() - 24.0, 44.0),
            crate::widgets::MenuDismiss::Catcher,
            |ui| {
                // The rows are the shared menu-item
                // components: one row anatomy
                // for every menu in the app, instead of
                // a hand-rolled painter here.
                let mut row = |ui: &mut egui::Ui,
                               icon: crate::icons::Icon,
                               label: &str,
                               key: &'static str| {
                    // No exit guard on the pick: the
                    // shell draws the rows disabled
                    // while the menu exits, so a row
                    // cannot be clicked through it.
                    if crate::widgets::menu_item_icon(ui, t, Some(icon), label, None).clicked() {
                        action = Some(key);
                    }
                };
                // Every row in this menu is the neutral
                // row, Clear and Delete included: the
                // native menu paints all of its rows in
                // the primary text colour, so the danger
                // treatment stays in the info panels,
                // where native carries it.
                // Membership and order follow the native
                // menu (REPORT section 2.13, S8/S9):
                // Add to contacts, Contact info, Mute
                // notifications, Disappearing messages,
                // Add to favorites, Report, Block, Clear
                // chat, Delete chat. The native rows this
                // menu does NOT carry, and why:
                // - Search: the header's own icon opens
                // the same search panel, so no second
                // row duplicates it.
                // - Chat theme, Add to list: no such
                // feature exists in this client yet, so
                // there is nothing real to open.
                // - Export chat: removed with the other
                // composite actions .
                // - Close chat, Send call link, New group
                // call: native rows the owner's
                // screenshot reference (strict re-audit
                // P1-9, as this menu's earlier comment
                // cited it) excludes, so they stay out
                // per the owner
                // - Mute stays one row parking the
                // duration dialog: the durations are the
                // native set, and this menu has no
                // submenu infrastructure yet.
                // A group reads Group info for its first
                // row; a DM reads Contact info. Report
                // and Block are DM-only, like the info
                // dock's own rows: the report flow and
                // the block command are both scoped to
                // contacts there.
                if is_channel {
                    row(
                        ui,
                        crate::icons::Icon::Info,
                        &crate::i18n::t("profile.channel_info"),
                        "profile",
                    );
                    let muted = channel_meta.as_ref().is_some_and(|m| m.muted);
                    if muted {
                        row(
                            ui,
                            crate::icons::Icon::Bell,
                            &crate::i18n::t("channels.unmute"),
                            "channelmute",
                        );
                    } else {
                        row(
                            ui,
                            crate::icons::Icon::BellOff,
                            &crate::i18n::t("channels.mute"),
                            "channelmute",
                        );
                    }
                } else {
                    self.header_menu_chat_rows(ui, t, &chat, &mut row);
                }
                // The destructive rows are neutral here
                // too (see the row note above): Clear
                // carries the circled-minus glyph, Delete
                // the trash glyph, and a channel's
                // unfollow reads like every other row.
                if is_channel {
                    // A channel's destructive action
                    // is leaving it: unfollow, behind
                    // the confirmation modal. The
                    // owner cannot unfollow their own
                    // channel, and a guest has nothing
                    // to leave.
                    if matches!(
                        channel_meta.as_ref().map(|m| m.role),
                        Some(backend::LiveChannelRole::Follower | backend::LiveChannelRole::Admin)
                    ) {
                        row(
                            ui,
                            crate::icons::Icon::Delete,
                            &crate::i18n::t("channels.unfollow"),
                            "unfollow",
                        );
                    }
                } else {
                    self.header_menu_report_rows(ui, t, &chat, &mut row);
                }
            },
        );
        let mut close = shown.dismissed;
        match action {
            Some("profile") => {
                if is_channel {
                    self.open_channel_info(chat.id);
                } else {
                    self.open_profile_dock();
                }
                close = true;
            }
            Some("addcontact") => {
                self.open_add_contact(&chat);
                close = true;
            }
            Some("report") => {
                self.report_chat(chat.id);
                close = true;
            }
            Some("block") => {
                self.toggle_block_contact(chat.id);
                close = true;
            }
            Some("channelmute") => {
                let muted = channel_meta.as_ref().is_some_and(|m| m.muted);
                if let Some(jid) = self.live_jid(chat.id) {
                    self.send_backend(backend::BackendCommand::SetChannelMuted {
                        jid,
                        muted: !muted,
                    });
                }
                close = true;
            }
            Some("unfollow") => {
                self.shell.ui_confirm = Some(crate::state::UiConfirm::UnfollowChannel {
                    chat_id: chat.id,
                    name: chat.title.clone(),
                });
                close = true;
            }
            Some("disappearing") => {
                self.open_profile_dock();
                self.shell.disappearing_open = true;
                close = true;
            }
            Some("select") => {
                message_select::start_message_selection(ctx, chat.id);
                close = true;
            }
            Some("favorite") => {
                self.apply_favorite(chat.id, !chat.favorite);
                close = true;
            }
            Some("mute") => {
                if chat.muted {
                    // Unmute: through apply_chat_action, like
                    // pin: the flip applies locally at once
                    // and, in live mode, the backend command
                    // follows, so the account's mute state
                    // changes too instead of only this
                    // window's. The detached announcement
                    // chat is covered by the same call's
                    // detached fallback (local-only, as
                    // before).
                    self.apply_chat_action(chat.id, chat.archived, chat.pinned, false);
                } else {
                    // Mute: the row parks the duration choice
                    // (8 hours, 1 week, always) in the shared
                    // menu-choice dialog, the official
                    // client's shape; picking one performs it
                    // through apply_mute_for.
                    self.conversation.menu_choice =
                        Some(crate::state::MenuChoice::MuteDuration { chat_id: chat.id });
                }
                close = true;
            }
            Some("clear") => {
                self.shell.ui_confirm = Some(crate::state::UiConfirm::ClearChat {
                    chat_id: chat.id,
                    name: chat.title.clone(),
                });
                close = true;
            }
            Some("delete") => {
                self.shell.ui_confirm = Some(crate::state::UiConfirm::DeleteChat {
                    chat_id: chat.id,
                    name: chat.title.clone(),
                });
                close = true;
            }
            _ => {}
        }
        if close {
            self.chatlist.header_menu_open = false;
        }
    }

    /// The header menu's rows for a DM or group chat, in
    /// native order: Add to contacts (an unsaved DM only),
    /// Contact info (Group info for a group), Mute,
    /// Disappearing, Add to favorites. The `row` closure
    /// is the menu's shared row painter from
    /// draw_header_menu; a click records its action key
    /// there. Channels carry their own rows in
    /// draw_header_menu.
    fn header_menu_chat_rows(
        &self,
        ui: &mut egui::Ui,
        _t: Tokens,
        chat: &core::model::Chat,
        row: &mut dyn FnMut(&mut egui::Ui, crate::icons::Icon, &str, &'static str),
    ) {
        if chat.kind == core::model::ChatKind::Dm && !self.dm_peer_is_saved(chat.id) {
            row(ui, crate::icons::Icon::PersonAdd, &crate::i18n::t("contact.add"), "addcontact");
        }
        row(
            ui,
            crate::icons::Icon::Info,
            &crate::i18n::t(if chat.kind == core::model::ChatKind::Group {
                "profile.group_info"
            } else {
                "conversation.contact_info"
            }),
            "profile",
        );
        if chat.muted {
            row(
                ui,
                crate::icons::Icon::Bell,
                &crate::i18n::t("conversation.unmute_notifications"),
                "mute",
            );
        } else {
            row(
                ui,
                crate::icons::Icon::BellOff,
                &crate::i18n::t("conversation.mute_notifications"),
                "mute",
            );
        }
        row(ui, crate::icons::Icon::Timer, &crate::i18n::t("profile.disappearing"), "disappearing");
        let fav_label = if chat.favorite {
            crate::i18n::t("conversation.remove_from_favorites")
        } else {
            crate::i18n::t("conversation.add_to_favorites")
        };
        row(ui, crate::icons::Icon::Heart, &fav_label, "favorite");
        row(
            ui,
            crate::icons::Icon::CheckCircle,
            &crate::i18n::t("conversation.select_messages"),
            "select",
        );
    }

    /// The header menu's closing rows for a DM or group
    /// chat: the native separator, then Report and Block
    /// for DMs, then Clear and Delete. Channels close with
    /// unfollow instead, in draw_header_menu.
    fn header_menu_report_rows(
        &self,
        ui: &mut egui::Ui,
        t: Tokens,
        chat: &core::model::Chat,
        row: &mut dyn FnMut(&mut egui::Ui, crate::icons::Icon, &str, &'static str),
    ) {
        if chat.kind == core::model::ChatKind::Dm {
            // The separator above the Report group, where
            // the native menu breaks before Report, Block,
            // Clear and Delete (REPORT 2.13).
            ui.add_space(SP_HALF);
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(
                r.x_range(),
                r.center().y,
                egui::Stroke::new(1.0_f32, rgb(t.border)),
            );
            ui.add_space(SP_HALF);
            row(ui, crate::icons::Icon::Shield, &crate::i18n::t("menu.report"), "report");
            let block_label = if self.session.blocked_chats.contains(&chat.id) {
                crate::i18n::t("common.unblock")
            } else {
                crate::i18n::t("conversation.safety_block")
            };
            row(ui, crate::icons::Icon::Cancel, &block_label, "block");
        }
        row(
            ui,
            crate::icons::Icon::RemoveCircleOutline,
            &crate::i18n::t("chat.clear_menu"),
            "clear",
        );
        row(ui, crate::icons::Icon::Delete, &crate::i18n::t("chat.delete_menu"), "delete");
    }

    /// Whether this DM's peer is already a saved contact:
    /// the same read the unknown-business safety card makes
    /// (the JID itself, or its canonical form through the
    /// saved-contact forms). A saved peer never shows the
    /// menu's Add to contacts row, like native.
    fn dm_peer_is_saved(&self, chat_id: u64) -> bool {
        let Some(jid) = self.live_jid(chat_id) else {
            return false;
        };
        let Some(session) = &self.session.live else {
            return false;
        };
        session.saved_contacts.contains_key(&jid)
            || session
                .saved_contact_forms
                .get(&jid)
                .is_some_and(|c| session.saved_contacts.contains_key(c))
    }

    /// Opens the new-contact form prefilled for this DM's
    /// peer: the same entry the info dock's Add circle and
    /// the contact card's Add row use. The number is the
    /// peer's phone form from its JID, empty in demo mode
    /// where no JID exists; nothing is saved until the
    /// form's own Save action runs. The form state is
    /// reset clean, like the dock's entry: a lookup or
    /// save still in flight from the form's previous use
    /// is keyed on those markers, and its late outcome
    /// would otherwise act on this form.
    fn open_add_contact(&mut self, chat: &core::model::Chat) {
        let number =
            self.live_jid(chat.id).map(|jid| self.contact_phone_form(&jid)).unwrap_or_default();
        self.panels.new_chat.first_name = chat.title.clone();
        self.panels.new_chat.last_name = String::new();
        self.panels.new_chat.phone = number;
        self.panels.new_chat.form_dirty = false;
        self.panels.new_chat.save_error = None;
        self.panels.new_chat.error = None;
        self.panels.new_chat.not_found = None;
        self.panels.new_chat.checking = None;
        self.panels.new_chat.saving = None;
        self.panels.new_chat.username_checking = None;
        self.panels.new_chat.open = true;
        self.panels.new_chat.step = crate::state::NewChatStep::ContactForm;
    }

    /// Builds the demo photo texture only when this view can
    /// actually show it: when the open conversation contains
    /// a photo or video message.
    fn ensure_demo_photo_texture(&mut self, ctx: &egui::Context) {
        if self.media.photo_texture.is_none()
            && self.conversation.conversation.iter().any(|m| {
                matches!(
                    m.kind,
                    core::model::MessageKind::Image { .. } | core::model::MessageKind::Video { .. }
                )
            })
        {
            self.media.photo_texture = Some(crate::media::demo_photo(ctx));
        }
    }

    pub(crate) fn draw_conversation(&mut self, root: &mut egui::Ui) {
        // The header badges from the same verified book as
        // the chat list.
        self.apply_verified_badges();
        let t = self.tokens();
        self.ensure_demo_photo_texture(root.ctx());
        let now = root.ctx().input(|i| i.time);
        // Bottom clearance for the floating composer stack: the
        // stack's height as measured the last time it was drawn
        // (accessory lines and the pill
        // itself), plus its lift off the bottom edge and the
        // stream's gap above it (see composer_clearance).
        // Measured, not estimated, so the clearance
        // cannot desync when the stack changes shape; the
        // measurement is stored where the composer is drawn,
        // further down.
        let clearance = composer_clearance(self.conversation.composer.stack_h);
        let mut pending_actions: Vec<BubbleAction> = Vec::new();
        let chat = self.selected().clone();
        // Files dropped from the OS stage through the attach
        // flow, the WA Web drop surface (see chrome).
        let drop_blocked = chrome::handle_drop(self, root.ctx(), &chat);
        // Chat switching cuts instantly, like native:
        // the 180 ms fade veil over the switch is removed.
        // Read-by-action engagement detected during this draw
        // (scroll to the newest messages, composer use, a sent
        // reply). Flushed after the panel; see live.rs.
        let mut engaged = false;
        // The right dock slot: the chat info dock. Its width
        // glides on the house slide duration; while it closes,
        // the body still renders into the shrinking panel but
        // its intents are discarded. The scalar runs every frame
        // so the width state exists before the first open. At
        // narrow widths the dock overlays the conversation
        // instead of taking layout space (see dock_overlay).
        let zone_rect = root.available_rect_before_wrap();
        let dock_open = self.panels.profile_open;
        let (dock_overlay, dock_target) =
            dock_overlay::dock_layout(zone_rect.width(), self.shell.single_pane, dock_open);
        self.panels.profile_dock_overlay = dock_overlay;
        let dock_secs = (crate::motion::dur::SLIDE / 1000.0) as f32;
        let dock_w = crate::anim::scalar(root, "profile_dock_w", dock_target, dock_secs);
        let dock_exiting = !dock_open;
        if dock_w > 0.5 && !dock_overlay {
            let panel = egui::Panel::right("profile_dock")
                .exact_size(dock_w)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(rgb(t.bg_panel))
                        .inner_margin(Margin::symmetric(16, 12)),
                )
                .show(root, |ui| {
                    self.draw_dock_content(ui, dock_exiting);
                });
            // The seam separating the dock from the
            // conversation column it narrows, at the standard
            // soft alpha like every panel seam.
            let seam = rgb(t.border);
            root.painter().vline(
                panel.response.rect.left() + 0.5,
                panel.response.rect.y_range(),
                Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(seam.r(), seam.g(), seam.b(), 100),
                ),
            );
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_chat))).show(
            root,
            |ui| {
                let _panel_rect = ui.available_rect_before_wrap();
                // The header bar is flat and solid: the panel
                // color with a 1 px hairline along its bottom,
                // no glass tint and no top highlight. It is the
                // one chrome surface that stays solid while the
                // floating layers wear glass.
                let header_frame = egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Single-pane: the way back to the
                            // list this conversation was opened
                            // from. Only in single-pane mode (the
                            // list is always visible beside the
                            // conversation otherwise), and yielded
                            // to the community back below when the
                            // chat was entered through a community
                            // home: that one leads back to the
                            // home, whose own back reaches the list.
                            if self.shell.single_pane
                                && self.panels.community_origin.is_none()
                                && crate::widgets::icon_button(
                                    ui,
                                    t,
                                    crate::icons::Icon::ChevronLeft,
                                    32.0,
                                    &crate::i18n::t("common.back"),
                                    None,
                                )
                                .clicked()
                            {
                                self.shell.conversation_open = false;
                            }
                            // Entered through a community home:
                            // a way back to it, offered while the
                            // open chat still belongs to that
                            // community (a chat picked from the
                            // list clears the origin instead).
                            if let Some(origin) = self.panels.community_origin {
                                let belongs =
                                    self.communities().iter().find(|c| c.id == origin).is_some_and(
                                        |c| {
                                            c.announcement_chat_id == chat.id
                                                || c.group_chat_ids.contains(&chat.id)
                                                || c.other_group_ids.contains(&chat.id)
                                        },
                                    );
                                if belongs
                                    && crate::widgets::icon_button(
                                        ui,
                                        t,
                                        crate::icons::Icon::ChevronLeft,
                                        32.0,
                                        &crate::i18n::t("community.back"),
                                        None,
                                    )
                                    .clicked()
                                {
                                    self.panels.open_community = Some(origin);
                                    self.panels.community_origin = None;
                                }
                            }
                            let header_photo = self.chat_avatar_state(ui.ctx(), &chat);
                            if header_avatar(ui, &chat, header_photo, self.is_own_chat(&chat)) {
                                // A channel's identity surface
                                // is its info dialog, not the
                                // contact/group profile dock.
                                if chat.kind == core::model::ChatKind::Channel {
                                    self.open_channel_info(chat.id);
                                } else {
                                    self.open_profile_dock();
                                }
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    // The title ellipsizes to the
                                    // width left after the header's
                                    // action buttons (three 28 px
                                    // buttons plus their spacing):
                                    // an untruncated label reserves
                                    // its full single-line width and
                                    // paints straight through the
                                    // buttons, and the reserved
                                    // width widens the whole
                                    // conversation column with it.
                                    let badge_w = if chat.verified { 20.0 } else { 0.0 };
                                    // Reserve the real action row:
                                    // four 28-point buttons plus
                                    // the 9-point rule and spacing
                                    // (two buttons on a channel or
                                    // the Meta AI chat, which carries
                                    // no call actions).
                                    // The old flat 112 under-
                                    // reserved and the title
                                    // painted through the video
                                    // button at narrow widths.
                                    let actions_w = if chat.kind == core::model::ChatKind::Channel
                                        || chat.meta_ai
                                    {
                                        72.0
                                    } else {
                                        168.0
                                    };
                                    // No width floor here: a
                                    // floor wider than the space
                                    // left after the actions
                                    // paints the title through
                                    // the buttons on a narrow
                                    // window. The ellipsize
                                    // helper ends the title with
                                    // the mark, or with nothing
                                    // when even the mark cannot
                                    // fit beside the actions.
                                    let title_budget =
                                        (ui.available_width() - actions_w - badge_w).max(0.0);
                                    // The header title is the
                                    // shared display title (the
                                    // self chat's "(You)" form);
                                    // the avatar beside it still
                                    // paints from the stored chat.
                                    let title_text = crate::widgets::ellipsize(
                                        ui,
                                        &core::bidi::display(&self.display_chat_title(&chat)),
                                        crate::theme::medium(16.0),
                                        title_budget,
                                    );
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(title_text)
                                                    .font(crate::theme::medium(16.0)),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_text(crate::i18n::t("conversation.view_profile"))
                                        .clicked()
                                    {
                                        if chat.kind == core::model::ChatKind::Channel {
                                            self.open_channel_info(chat.id);
                                        } else {
                                            self.open_profile_dock();
                                        }
                                    }
                                    if chat.verified {
                                        let (r, _) = ui
                                            .allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                        if chat.meta_ai {
                                            // The bot's badge is
                                            // WhatsApp's own verified
                                            // glyph (the WDS asset in
                                            // the icon font), drawn in
                                            // the badge color.
                                            crate::icons::draw(
                                                ui.painter(),
                                                crate::icons::Icon::Verified,
                                                r.center(),
                                                15.0,
                                                rgb(t.badge_bg),
                                                rgb(t.bg_panel),
                                            );
                                        } else {
                                            crate::widgets::verified_badge(
                                                ui.painter(),
                                                r.center(),
                                                7.5,
                                                t,
                                            );
                                        }
                                    }
                                });
                                let typing_now = self
                                    .session
                                    .live_typing
                                    .get(&chat.id)
                                    .is_some_and(|at| at.elapsed().as_secs() < 6);
                                if typing_now && self.session.live.is_some() {
                                    // Animated typing state: the
                                    // label (without its static
                                    // ellipsis) plus three bouncing
                                    // dots from the anim helpers.
                                    let label = crate::i18n::t("conversation.typing");
                                    let label = label.trim_end_matches(['.', '…']);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(label).size(13.0).color(rgb(t.accent)),
                                        );
                                        crate::anim::typing_dots(ui, rgb(t.accent));
                                    });
                                } else {
                                    // A channel's subtitle is
                                    // its follower count when
                                    // the metadata has landed;
                                    // the generic subtitle is
                                    // the fallback until then.
                                    let subtitle = if chat.kind == core::model::ChatKind::Channel {
                                        self.channel_meta_for(chat.id)
                                            .map(|m| crate::channels::followers_text(m.followers))
                                            .unwrap_or_else(|| self.header_subtitle(&chat))
                                    } else {
                                        self.header_subtitle(&chat)
                                    };
                                    // Same truncation rule as
                                    // the title: the subtitle
                                    // (a long member list, a long
                                    // last-seen line) never runs
                                    // under the action buttons.
                                    let subtitle_text = crate::widgets::ellipsize(
                                        ui,
                                        &subtitle,
                                        FontId::proportional(13.0),
                                        (ui.available_width()
                                            - if chat.kind == core::model::ChatKind::Channel
                                                || chat.meta_ai
                                            {
                                                72.0
                                            } else {
                                                168.0
                                            })
                                        .max(0.0),
                                    );
                                    ui.label(
                                        RichText::new(subtitle_text)
                                            .size(13.0)
                                            .color(rgb(t.text_secondary)),
                                    );
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if crate::widgets::icon_button(
                                    ui,
                                    t,
                                    crate::icons::Icon::MoreVert,
                                    28.0,
                                    &crate::i18n::t("conversation.more_options"),
                                    None,
                                )
                                .clicked()
                                {
                                    self.chatlist.header_menu_open =
                                        !self.chatlist.header_menu_open;
                                }
                                if crate::widgets::icon_button(
                                    ui,
                                    t,
                                    crate::icons::Icon::Search,
                                    28.0,
                                    &crate::i18n::t("shortcuts.search_in_chat"),
                                    None,
                                )
                                .clicked()
                                {
                                    self.open_chat_search();
                                }
                                // Channels and the Meta AI bot
                                // cannot be called: the call
                                // actions are not offered on
                                // their headers, matching native.
                                if chat.kind != core::model::ChatKind::Channel && !chat.meta_ai {
                                    // The hairline native draws
                                    // between the call actions
                                    // and the search and menu
                                    // actions.
                                    let (rule, _) = ui.allocate_exact_size(
                                        egui::vec2(9.0, 24.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().vline(
                                        rule.center().x,
                                        rule.y_range(),
                                        Stroke::new(1.0_f32, rgb(t.border)),
                                    );
                                    if crate::widgets::icon_button(
                                        ui,
                                        t,
                                        crate::icons::Icon::Phone,
                                        28.0,
                                        &crate::i18n::t("conversation.voice_call"),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.start_call_from_header();
                                    }
                                    if crate::widgets::icon_button(
                                        ui,
                                        t,
                                        crate::icons::Icon::Video,
                                        28.0,
                                        &crate::i18n::t("conversation.video_call"),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        self.start_video_call_from_header();
                                    }
                                }
                            });
                        });
                    });
                ui.painter().hline(
                    header_frame.response.rect.x_range(),
                    header_frame.response.rect.bottom() - 0.5,
                    Stroke::new(1.0_f32, rgb(t.border)),
                );
                self.draw_chat_search_strip(ui);

                message_select::draw_message_selection_bar(self, ui, t);
                chrome::draw_blocked_strip(self, ui, t, &chat);

                let (scroll_out, full_rect) = self.draw_stream(
                    ui,
                    &chat,
                    t,
                    now,
                    clearance,
                    &mut pending_actions,
                    &mut engaged,
                );
                // A channel the user cannot post to swaps the
                // composer for the follower bar: channels are
                // one-way, and a composer that cannot send
                // would be a dead control.
                if let Some(role) = self.channel_composer_blocked(&chat) {
                    self.draw_channel_follower_bar(ui, full_rect, &chat, role);
                } else {
                    self.draw_composer(ui, full_rect, t, now, &mut engaged);
                }
                self.draw_scroll_bottom(ui, full_rect, &chat, &scroll_out, t, &mut engaged);
                // The document preview screen covers the whole
                // panel while it is open (see attach.rs).
                self.draw_doc_preview(ui, full_rect, &mut engaged);
            },
        );
        // Read-by-action flush: if the user acted during this
        // draw (the newest messages were presented at the
        // bottom of the focused window, the user scrolled to
        // them, used the composer, sent a reply), pending
        // receipts for the open chat go out now and its badge
        // clears. Nothing here runs on passive arrival in an
        // unfocused window or on selection without presentation.
        if engaged && self.session.live_mode && self.note_read_engagement() > 0 {
            // The local-read zero persists through the same
            // store write the server read path uses: a memory
            // only zero resurrects from the archive on restart.
            let chat_id = self.chatlist.selected_chat;
            self.apply_chat_read_changed(chat_id, true, 0);
        }
        // The overlay dock (see dock_overlay): drawn over
        // the central panel the conversation just rendered
        // into, at the zone's right edge.
        if dock_overlay && dock_w > 0.5 {
            dock_overlay::paint_overlay_dock(self, root, t, zone_rect, dock_w, dock_exiting);
        }
        chrome::paint_drop_overlay_if_hovering(
            root,
            zone_rect,
            dock_w,
            dock_overlay,
            drop_blocked,
            t,
        );
        self.draw_conversation_popups(root.ctx());
        self.draw_header_menu(root.ctx());
    }
}

/// The conversation header avatar. Returns true when clicked (opens the profile panel).
fn header_avatar(
    ui: &mut egui::Ui,
    chat: &core::model::Chat,
    photo: crate::widgets::AvatarPhoto,
    own_account: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    if own_account {
        crate::widgets::paint_chat_avatar_state_own(ui.painter(), rect.center(), 20.0, chat, photo);
    } else {
        crate::widgets::paint_chat_avatar_state(ui.painter(), rect.center(), 20.0, chat, photo);
    }
    response.on_hover_text(crate::i18n::t("conversation.view_profile")).clicked()
}

/// The mute-duration choice sheet body (the header menu's
/// Mute notifications follow-up): the three durations,
/// each writing into the caller's pick slot. Hosted here
/// because rich_ui/menus.rs sits at its size fence;
/// draw_menu_choice dispatches to it.
pub(crate) fn mute_sheet(ui: &mut egui::Ui, t: Tokens, pick: &mut Option<crate::live::MuteChoice>) {
    ui.label(RichText::new(crate::i18n::t("conversation.mute_notifications")).size(15.0).strong());
    ui.add_space(SP_2);
    for (label, choice) in [
        (crate::i18n::t("conversation.mute_8_hours"), crate::live::MuteChoice::Hours8),
        (crate::i18n::t("conversation.mute_1_week"), crate::live::MuteChoice::Week),
        (crate::i18n::t("conversation.mute_always"), crate::live::MuteChoice::Always),
    ] {
        if crate::widgets::menu_item_icon(ui, t, Some(crate::icons::Icon::BellOff), &label, None)
            .clicked()
        {
            *pick = Some(choice);
        }
    }
}

/// The pin-duration choice sheet body (the message
/// menu's Pin row follow-up): the three durations, each
/// writing into the caller's pick slot. Hosted here with
/// the mute sheet because rich_ui/menus.rs sits at its
/// size fence; draw_menu_choice dispatches to it.
pub(crate) fn pin_sheet(ui: &mut egui::Ui, t: Tokens, pick: &mut Option<backend::PinDuration>) {
    ui.label(RichText::new(crate::i18n::t("menu.pin_message")).size(15.0).strong());
    ui.add_space(SP_2);
    for (label, duration) in [
        (crate::i18n::t("menu.pin_24h"), backend::PinDuration::Hours24),
        (crate::i18n::t("menu.pin_7d"), backend::PinDuration::Days7),
        (crate::i18n::t("menu.pin_30d"), backend::PinDuration::Days30),
    ] {
        if crate::widgets::menu_item_icon(ui, t, Some(crate::icons::Icon::Pin), &label, None)
            .clicked()
        {
            *pick = Some(duration);
        }
    }
}

/// Applies the mute-duration sheet's outcome: a pick
/// clears the dialog and performs the mute on the chat
/// the dialog names (the roster id travels with the
/// dialog, so it performs on that chat even if the
/// selection moved while the dialog was parked); a
/// cancel just clears it.
pub(crate) fn mute_apply(
    app: &mut App,
    chat_id: u64,
    pick: Option<crate::live::MuteChoice>,
    cancel: bool,
) {
    if let Some(choice) = pick {
        app.conversation.menu_choice = None;
        app.apply_mute_for(chat_id, choice);
    } else if cancel {
        app.conversation.menu_choice = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_search_fold_detects_in_place_edits_and_revokes() {
        // The match cache keyed only on the query,
        // length and edge ids, so an in-place edit or revoke
        // left stale matches. The fold must move for exactly
        // those changes and stay put otherwise.
        let msg = |id: u64, body: &str| {
            let mut m = core::model::Message::mine(id, body.to_owned(), "12:00");
            m.deleted = false;
            m
        };
        let base = vec![msg(1, "alpha"), msg(2, "beta")];
        let settled = chat_search_fold(&base);
        assert_eq!(chat_search_fold(&base), settled, "the fold is stable");
        let edited = vec![msg(1, "alpha"), msg(2, "gamma")];
        assert_ne!(chat_search_fold(&edited), settled, "an in-place edit moves the fold");
        let mut revoked = base.clone();
        revoked[1].deleted = true;
        assert_ne!(chat_search_fold(&revoked), settled, "a revoke moves the fold");
    }

    #[test]
    fn chat_search_fold_detects_a_document_name_change() {
        // The matcher reads a document's name
        // from its kind, not the body, so a name change in
        // place must move the fold even with the body, id
        // and deleted flag identical.
        let doc = |name: &str| {
            let mut m = core::model::Message::mine(7, "quarterly numbers".to_owned(), "12:00");
            m.kind = core::model::MessageKind::Document {
                name: name.to_owned(),
                size_bytes: 1,
                page_count: None,
            };
            m.deleted = false;
            m
        };
        let report = vec![doc("report.pdf")];
        let invoice = vec![doc("invoice.pdf")];
        assert!(core::filter::message_text_matches(&report[0], "report"), "control");
        assert!(!core::filter::message_text_matches(&invoice[0], "report"), "control");
        assert_ne!(
            chat_search_fold(&report),
            chat_search_fold(&invoice),
            "a document name change moves the fold"
        );
    }

    #[test]
    fn stream_clearance_clears_the_floating_composer() {
        // For any stack height, the reserved inset is the stack
        // plus its lift plus the gap: the last bubble can never
        // rest under the composer or flush against it.
        for stack_h in [0.0, 52.0, 84.0, 160.0] {
            assert_eq!(composer_clearance(stack_h), stack_h + COMPOSER_LIFT + STREAM_COMPOSER_GAP);
            assert!(composer_clearance(stack_h) > stack_h + COMPOSER_LIFT);
        }
    }

    #[test]
    fn scroll_button_parks_above_the_composer() {
        // The button's bottom edge sits exactly SCROLL_BUTTON_GAP
        // above the composer stack's top edge, for any stack
        // height: it floats over the gap, never over messages
        // and never over the composer.
        let size = 46.0;
        for stack_h in [52.0, 84.0, 160.0] {
            let top = scroll_bottom_button_top(900.0, stack_h, size);
            let button_bottom = top + size;
            let composer_top = 900.0 - COMPOSER_LIFT - stack_h;
            assert_eq!(composer_top - button_bottom, SCROLL_BUTTON_GAP);
        }
    }
}
