//! Conversation screen: the header and the panel shell live
//! here; the message stream is in `stream`, the composer in
//! `composer`.

pub(crate) mod anchor;
mod composer;
mod composer_mentions;
mod dock_overlay;
mod search_panel;
pub(crate) mod selection;
mod stream;

/// The stream's centered system pill, shared with the bubble
/// renderer (its system-message fallback draws the same pill).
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
use crate::state::{App, Notice};
use crate::theme::{rgb, SP_1, SP_2, SP_2_5, SP_HALF};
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
        let Some(menu_p) = crate::anim::popup_phase(
            ctx,
            "header_menu",
            self.chatlist.header_menu_open,
            self.settings.motion,
        ) else {
            return;
        };
        let exiting = !self.chatlist.header_menu_open;
        let t = self.tokens();
        let chat = self.selected().clone();
        // A channel's header menu swaps the chat-only rows
        // (timed mutes, clear, delete) for the channel's own:
        // a single mute toggle through the channel contract,
        // and unfollow as the destructive action.
        let is_channel = chat.kind == core::model::ChatKind::Channel;
        let channel_meta = if is_channel { self.channel_meta_for(chat.id) } else { None };
        let mut close = false;
        let mut action: Option<&'static str> = None;

        if !exiting {
            egui::Area::new(egui::Id::unique("header_menu_catcher"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::ZERO)
                .show(ctx, |ui| {
                    let screen = ui.ctx().content_rect();
                    if ui.allocate_rect(screen, Sense::click()).clicked() {
                        close = true;
                    }
                });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        }
        let screen = ctx.content_rect();
        // Fade in while the menu's layer scales from 0.95 around
        // the overflow button that opened it, on the house circ
        // curve; the exit is the same motion, shorter, reversed.
        egui::Area::new(egui::Id::unique("header_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(screen.right() - 252.0, 58.0))
            .show(ctx, |ui| {
                if menu_p < 0.999 {
                    ui.set_opacity(menu_p);
                }
                let _menu_frame = crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(220.0);
                    // The rows are the shared menu-item
                    // components: one row anatomy
                    // for every menu in the app, instead of
                    // a hand-rolled painter here.
                    let mut row = |ui: &mut egui::Ui,
                                   icon: crate::icons::Icon,
                                   label: &str,
                                   key: &'static str| {
                        if crate::widgets::menu_item_icon(ui, t, Some(icon), label, None).clicked()
                            && !exiting
                        {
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
                    // menu (strict re-audit P1-9, the owner's
                    // screenshot): Contact info, Select
                    // messages, Mute notifications,
                    // Disappearing messages, Add to favorites,
                    // Clear chat, Delete chat.
                    // Select messages is the one member not
                    // drawn: this client has no message
                    // multi-select mode for it to enter, so
                    // the row is omitted instead of shown dead
                    // (the named gap is recorded in the
                    // re-audit fix report). Search is not a
                    // row: it is the header's own icon. Close
                    // chat, Send call link and New group call
                    // are not members of this menu in the
                    // reference and are gone.
                    row(
                        ui,
                        crate::icons::Icon::Info,
                        &crate::i18n::t("conversation.contact_info"),
                        "profile",
                    );
                    if is_channel {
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
                    } else if chat.muted {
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
                    if !is_channel {
                        row(
                            ui,
                            crate::icons::Icon::Timer,
                            &crate::i18n::t("profile.disappearing"),
                            "disappearing",
                        );
                        let fav_label = if chat.favorite {
                            crate::i18n::t("conversation.remove_from_favorites")
                        } else {
                            crate::i18n::t("conversation.add_to_favorites")
                        };
                        row(ui, crate::icons::Icon::Heart, &fav_label, "favorite");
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
                            Some(
                                backend::LiveChannelRole::Follower
                                    | backend::LiveChannelRole::Admin
                            )
                        ) {
                            row(
                                ui,
                                crate::icons::Icon::Delete,
                                &crate::i18n::t("channels.unfollow"),
                                "unfollow",
                            );
                        }
                    } else {
                        row(
                            ui,
                            crate::icons::Icon::RemoveCircleOutline,
                            &crate::i18n::t("chat.clear_title"),
                            "clear",
                        );
                        row(
                            ui,
                            crate::icons::Icon::Delete,
                            &crate::i18n::t("chat.delete_title"),
                            "delete",
                        );
                    }
                });
            });
        crate::anim::menu_transform(
            ctx,
            egui::Id::unique("header_menu"),
            Pos2::new(screen.right() - 24.0, 44.0),
            menu_p,
        );
        match action {
            Some("profile") => {
                if is_channel {
                    self.open_channel_info(chat.id);
                } else {
                    self.open_profile_dock();
                }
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


    pub(crate) fn draw_conversation(&mut self, root: &mut egui::Ui) {
        // The header badges from the same verified book as
        // the chat list.
        self.apply_verified_badges();
        let t = self.tokens();
        // The demo photo texture is built only when this view can
        // actually show it: when the open conversation contains a
        // photo or video message.
        if self.media.photo_texture.is_none()
            && self.conversation.conversation.iter().any(|m| {
                matches!(
                    m.kind,
                    core::model::MessageKind::Image { .. } | core::model::MessageKind::Video { .. }
                )
            })
        {
            self.media.photo_texture = Some(crate::media::demo_photo(root.ctx()));
        }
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
        // Motion: a short fade covers the switch between chats.
        if self.shell.anim.chat_fade_pending {
            self.shell.anim.chat_fade_pending = false;
            self.shell.anim.chat_fade =
                Some(self.fresh_anim(crate::motion::dur::SWITCH, root.ctx()));
        }
        let switch_p = crate::motion::Anim::drive_with(
            &mut self.shell.anim.chat_fade,
            root.ctx(),
            now,
            crate::motion::ease_wa_signature,
        );
        // Read-by-action engagement detected during this draw
        // (scroll to the newest messages, composer use, a sent
        // reply). Flushed after the panel; see live.rs.
        let mut engaged = false;
        // The right dock slot: the chat info dock, or the
        // in-chat search panel while a search session holds
        // the slot (opening search takes it over). Its width
        // glides on the house slide duration; while it closes,
        // the body still renders into the shrinking panel but
        // its intents are discarded. The scalar runs every frame
        // so the width state exists before the first open. At
        // narrow widths the dock overlays the conversation
        // instead of taking layout space (see dock_overlay).
        let zone_rect = root.available_rect_before_wrap();
        let dock_open = self.panels.profile_open
            || self.conversation.chat_search.open
            || self.conversation.message_info_id.is_some();
        let (dock_overlay, dock_target) =
            dock_overlay::dock_layout(zone_rect.width(), self.shell.single_pane, dock_open);
        self.panels.profile_dock_overlay = dock_overlay;
        let dock_secs = (self.settings.motion.duration(crate::motion::dur::SLIDE) / 1000.0) as f32;
        let dock_w = crate::anim::scalar(root, "profile_dock_w", dock_target, dock_secs);
        let dock_exiting = !dock_open;
        if !self.conversation.chat_search.open && dock_w <= 0.5 {
            // The slot has fully closed on the search panel:
            // its content latch releases.
            self.conversation.chat_search.in_dock = false;
        }
        if self.conversation.message_info_id.is_none() && dock_w <= 0.5 {
            // The slot has fully closed on the message-info
            // dock: its content latch releases.
            self.conversation.message_info_latch = None;
        }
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
                let panel_rect = ui.available_rect_before_wrap();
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
                            let header_photo = self.chat_avatar_photo(ui.ctx(), &chat);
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
                                    let badge_w = if chat.verified { 20.0 } else { 0.0 }
                                        + if chat.meta_ai { 26.0 } else { 0.0 };
                                    let title_budget =
                                        (ui.available_width() - 112.0 - badge_w).max(48.0);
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
                                    if chat.meta_ai {
                                        let (r, _) = ui.allocate_exact_size(
                                            Vec2::new(22.0, 14.0),
                                            Sense::hover(),
                                        );
                                        crate::widgets::ai_chip(
                                            ui.painter(),
                                            Pos2::new(r.left(), r.center().y),
                                            t,
                                        );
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
                                        ui.available_width().max(48.0),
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
                                // Channels cannot be called:
                                // the call actions are not
                                // offered on a channel header.
                                if chat.kind != core::model::ChatKind::Channel {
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

                // A blocked direct chat says so under its header,
                // with the way back right there. The conversation
                // stays readable and the history stays put
                // (WhatsApp keeps blocked chats in the list and
                // openable); the strip just stops it presenting
                // as a normal conversation.
                if chat.kind == core::model::ChatKind::Dm
                    && self.session.blocked_chats.contains(&chat.id)
                {
                    let mut unblock = false;
                    egui::Frame::new()
                        .fill(rgb(t.bg_panel_alt))
                        .inner_margin(Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.with_layout(
                                Layout::left_to_right(Align::Center).with_main_align(Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(crate::i18n::t("conversation.blocked_note"))
                                            .size(12.0)
                                            .color(rgb(t.text_secondary)),
                                    );
                                    ui.add_space(SP_2_5);
                                    if crate::widgets::button(
                                        ui,
                                        t,
                                        &crate::i18n::t("common.unblock"),
                                        crate::widgets::Btn::Secondary,
                                    )
                                    .clicked()
                                    {
                                        unblock = true;
                                    }
                                },
                            );
                        });
                    if unblock {
                        self.toggle_block_contact(chat.id);
                    }
                }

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
                // Switch fade overlay: bg_chat at fading alpha over
                // the whole panel; gone (and not repainting) once
                // the animation completes.
                if switch_p < 1.0 {
                    let alpha = ((1.0 - switch_p) * 220.0) as u8;
                    ui.painter().rect_filled(
                        panel_rect,
                        0.0,
                        egui::Color32::from_rgba_unmultiplied(
                            t.bg_chat.0,
                            t.bg_chat.1,
                            t.bg_chat.2,
                            alpha,
                        ),
                    );
                }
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
        self.draw_conversation_popups(root.ctx());
        self.draw_header_menu(root.ctx());
    }
}

/// The conversation header avatar. Returns true when clicked (opens the profile panel).
fn header_avatar(
    ui: &mut egui::Ui,
    chat: &core::model::Chat,
    photo: Option<egui::TextureId>,
    own_account: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    if own_account {
        crate::widgets::paint_chat_avatar_photo_own(ui.painter(), rect.center(), 20.0, chat, photo);
    } else {
        crate::widgets::paint_chat_avatar_photo(ui.painter(), rect.center(), 20.0, chat, photo);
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
