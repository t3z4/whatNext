//! The blocked-contacts page (parity row 101), reached from
//! Privacy & Security and drawn inside the settings panel:
//! the secondary-surface rule applies here too, so the page
//! is a list in the panel, never a full screen.
//!
//! One row per blocked contact this client can name (the
//! chat roster, then the live session's address book: the
//! same sources the profile panel reasons from). Every
//! toggle, in both directions, rides the profile panel's
//! block path: the set flips at once, the confirming
//! Blocklist report speaks the success, and a BlockFailed
//! restores the set exactly. Unblock is a direct action on
//! the row itself (the native affordance), not a menu.
//! The header's add action opens the "Block a contact"
//! picker over the roster's direct chats not yet blocked;
//! its rows are contacts, and picking one blocks it
//! through the same path. With nobody blocked the page
//! shows the native empty state (illustration, title and
//! line) instead of a bare label.

use super::*;
use crate::tokens;

/// The width a blocked row's name column may take: the
/// row minus the 40 px avatar, the gaps around the
/// column, and the Unblock action at its measured width.
fn blocked_name_max(row_w: f32, unblock_w: f32) -> f32 {
    (row_w - 40.0 - 16.0 - unblock_w - 8.0).max(0.0)
}

impl App {
    /// The profile photos for the blocked page's rows, keyed
    /// by chat id and resolved through the same funnels the
    /// chat list and the conversation header paint from
    /// ([`App::chat_avatar_state`] for a roster chat,
    /// [`App::member_avatar_state`] for an address-book
    /// identity the roster has no chat for): a contact that
    /// wears its photo on those surfaces wears it here too,
    /// and a contact with no photo resolves to no entry, so
    /// its row keeps the painted fallback. The resolution
    /// runs up front, before the page paints, because the
    /// resolver needs the app mutably (its ensure pass
    /// starts fetches and decodes into the shared texture
    /// caches).
    pub(crate) fn blocked_photos(
        &mut self,
        ctx: &egui::Context,
    ) -> std::collections::HashMap<u64, crate::widgets::AvatarPhoto> {
        let mut photos = std::collections::HashMap::new();
        for id in self.session.blocked_chats.iter().copied().collect::<Vec<u64>>() {
            if let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == id).cloned() {
                photos.insert(id, self.chat_avatar_state(ctx, &chat));
            } else {
                let address = self.session.live.as_ref().and_then(|session| {
                    session.jids.get(&id).map(|jid| {
                        let name = session
                            .names
                            .get(jid)
                            .filter(|n| !n.is_empty())
                            .cloned()
                            .unwrap_or_else(|| jid.clone());
                        (jid.clone(), name)
                    })
                });
                if let Some((jid, name)) = address {
                    photos.insert(id, self.member_avatar_state(ctx, &jid, &name));
                }
            }
        }
        photos
    }

    /// The blocked rows: one row per named blocked contact,
    /// avatar, name and subtitle, with the native unblock
    /// text action at the row's right edge. Returns the id
    /// to toggle (unblock) when its action is clicked.
    pub(crate) fn blocked_rows(
        &mut self,
        ui: &mut egui::Ui,
        t: core::theme::Tokens,
        entries: &[(u64, String, String)],
        photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
    ) -> Option<u64> {
        let mut toggle = None;
        settings_card(ui, t, |ui| {
            for (idx, (id, title, subtitle)) in entries.iter().enumerate() {
                if idx > 0 {
                    divider(ui, t);
                }
                let chat = self.chatlist.chats.iter().find(|c| c.id == *id);
                // The name column ellipsizes inside the
                // room the avatar and the Unblock action
                // leave it: an unbounded label would push
                // the action off the row (or paint under
                // it) for a long contact name, the same
                // bound the picker rows already keep.
                let unblock_label = crate::i18n::t("profile.unblock");
                let unblock_w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        unblock_label.clone(),
                        crate::theme::medium(15.0),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
                });
                let name_max = blocked_name_max(ui.available_width(), unblock_w);
                let shown_title =
                    crate::widgets::ellipsize(ui, title, crate::theme::medium(15.0), name_max);
                let shown_subtitle =
                    crate::widgets::ellipsize(ui, subtitle, FontId::proportional(12.0), name_max);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    match chat {
                        Some(chat) => {
                            crate::widgets::paint_chat_avatar_state(
                                ui.painter(),
                                rect.center(),
                                20.0,
                                chat,
                                photos.get(id).copied().unwrap_or_default(),
                            );
                        }
                        None => {
                            crate::widgets::paint_person_avatar_state(
                                ui.painter(),
                                rect.center(),
                                20.0,
                                title,
                                (*id % 251) as u8,
                                photos.get(id).copied().unwrap_or_default(),
                            );
                        }
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(shown_title)
                                .font(crate::theme::medium(tokens::settings::ROW_SIZE))
                                .color(rgb(t.text_primary)),
                        );
                        if !subtitle.is_empty() {
                            ui.label(
                                RichText::new(shown_subtitle)
                                    .size(tokens::TEXT_CAPTION)
                                    .color(rgb(t.text_secondary)),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Unblock is a direct row action
                        // (the native affordance): a text
                        // action on the row itself, not a
                        // one-item kebab menu.
                        let unblock = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(unblock_label)
                                        .font(crate::theme::medium(tokens::settings::ROW_SIZE))
                                        .color(rgb(t.accent)),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if unblock.clicked() {
                            toggle = Some(*id);
                        }
                    });
                });
            }
        });
        toggle
    }

    /// The block picker's candidates: direct chats not
    /// yet blocked, in title order (the blocked list's
    /// own order; the roster is recency-sorted, which
    /// buries the contact being looked for).
    fn blocked_candidates(&self) -> Vec<(u64, String)> {
        let mut candidates: Vec<(u64, String)> = self
            .chatlist
            .chats
            .iter()
            .filter(|c| {
                c.kind == core::model::ChatKind::Dm && !self.session.blocked_chats.contains(&c.id)
            })
            .map(|c| (c.id, c.title.clone()))
            .collect();
        candidates.sort_by_key(|c| c.1.to_lowercase());
        candidates
    }

    pub(crate) fn page_blocked(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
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
            ui.label(
                RichText::new(crate::i18n::t("privacy.blocked"))
                    .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
            );
            // The native add action: an add-contact icon
            // at the header's right edge opening the
            // contact list to block from.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::PersonAdd,
                    28.0,
                    &crate::i18n::t("privacy.block_contact"),
                    None,
                )
                .clicked()
                {
                    self.panels.block_picker_open = !self.panels.block_picker_open;
                }
            });
        });
        if back {
            self.panels.settings_blocked_open = false;
            self.settings.settings_tab.tab = "Privacy & Security";
            return;
        }
        ui.add_space(SP_4);
        // The named blocked contacts, in title order. An id
        // the roster and the address book cannot name does
        // not render: a row without a name would be a dead
        // surface, and the count on the Privacy page still
        // reports the set's full size.
        let mut entries: Vec<(u64, String, String)> = Vec::new();
        for id in self.session.blocked_chats.iter().copied().collect::<Vec<u64>>() {
            if let Some(chat) = self.chatlist.chats.iter().find(|c| c.id == id) {
                entries.push((id, chat.title.clone(), chat.subtitle.clone()));
            } else if let Some(session) = &self.session.live {
                if let Some(jid) = session.jids.get(&id) {
                    let name = session
                        .names
                        .get(jid)
                        .filter(|n| !n.is_empty())
                        .cloned()
                        .unwrap_or_else(|| jid.clone());
                    entries.push((id, name, jid.clone()));
                }
            }
        }
        entries.sort_by_key(|e| e.1.to_lowercase());
        let photos = self.blocked_photos(ui.ctx());
        let mut toggle: Option<u64> = None;
        if entries.is_empty() {
            // The native empty state: the block glyph in a
            // disc, the title, and the line under it, the
            // composed anatomy every catalogued native
            // empty state uses, not a bare label in a card.
            ui.add_space(SP_4);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 36.0, rgb(t.bg_panel_alt));
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::Block,
                    rect.center(),
                    crate::icons::SIZE_TAB,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("privacy.blocked_none"))
                        .font(crate::theme::semibold(tokens::TEXT_BODY))
                        .color(rgb(t.text_primary)),
                );
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::t("privacy.blocked_none_caption"))
                        .size(tokens::TEXT_BODY2)
                        .color(rgb(t.text_secondary)),
                );
            });
        } else if let Some(id) = self.blocked_rows(ui, t, &entries, &photos) {
            toggle = Some(id);
        }
        ui.add_space(SP_4);
        // Block a contact: the header's add action opens
        // this picker; it lists the roster's direct chats
        // not yet blocked as plain contact rows, and
        // picking a row blocks it through the same path
        // and closes the picker.
        if self.panels.block_picker_open {
            ui.add_space(SP_2);
            let candidates = self.blocked_candidates();
            let cand_photos: std::collections::HashMap<u64, crate::widgets::AvatarPhoto> =
                candidates
                    .iter()
                    .filter_map(|(id, _)| {
                        self.chatlist
                            .chats
                            .iter()
                            .find(|c| c.id == *id)
                            .cloned()
                            .map(|chat| (*id, self.chat_avatar_state(ui.ctx(), &chat)))
                    })
                    .collect();
            settings_card(ui, t, |ui| {
                if candidates.is_empty() {
                    crate::empty_states::inline(
                        ui,
                        t,
                        crate::empty_states::Pictogram::Lock,
                        &crate::i18n::t("privacy.block_picker_none"),
                    );
                }
                for (idx, (id, title)) in candidates.iter().enumerate() {
                    if idx > 0 {
                        divider(ui, t);
                    }
                    // The row is the contact: avatar and
                    // name, and the whole row is the pick
                    // target. There is no per-row Block
                    // button; picking the contact is the
                    // block action, the native picker
                    // grammar. The click registers with
                    // ui.interact over the row band: the
                    // scope response never fired clicked(),
                    // so a row pick blocked nothing .
                    let painted = ui
                        .scope(|ui| {
                            ui.horizontal(|ui| {
                                let chat = self.chatlist.chats.iter().find(|c| c.id == *id);
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                                match chat {
                                    Some(chat) => {
                                        crate::widgets::paint_chat_avatar_state(
                                            ui.painter(),
                                            rect.center(),
                                            20.0,
                                            chat,
                                            cand_photos.get(id).copied().unwrap_or_default(),
                                        );
                                    }
                                    None => {
                                        crate::widgets::paint_person_avatar_state(
                                            ui.painter(),
                                            rect.center(),
                                            20.0,
                                            title,
                                            (*id % 251) as u8,
                                            crate::widgets::AvatarPhoto::Loading,
                                        );
                                    }
                                }
                                // The name truncates at the
                                // row's width: an unbounded
                                // label would paint past the
                                // row and the card.
                                let name_max = (ui.available_width() - 48.0).max(0.0);
                                let shown = crate::widgets::ellipsize(
                                    ui,
                                    title,
                                    crate::theme::medium(tokens::settings::ROW_SIZE),
                                    name_max,
                                );
                                ui.label(
                                    RichText::new(shown)
                                        .font(crate::theme::medium(tokens::settings::ROW_SIZE))
                                        .color(rgb(t.text_primary)),
                                );
                            });
                        })
                        .response
                        .rect;
                    // The band spans the card's full width,
                    // not just the painted content, so the
                    // whole row is the pick target.
                    let row_rect = egui::Rect::from_min_max(
                        painted.min,
                        egui::pos2(ui.max_rect().right(), painted.max.y),
                    );
                    let row_resp = ui.interact(
                        row_rect,
                        egui::Id::unique(("block_picker_row", *id)),
                        egui::Sense::click(),
                    );
                    if row_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        toggle = Some(*id);
                        self.panels.block_picker_open = false;
                    }
                }
            });
        }
        if let Some(id) = toggle {
            self.toggle_block_contact(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::live::{LinkStatus, LiveSession};
    use std::collections::HashMap;

    /// The demo dataset in the state a `--demo` launch
    /// builds: `App::new` under a plain launch starts live
    /// and discards the dataset, so the test installs it the
    /// same way the demo branch of `App::new` does.
    fn demo_app(ctx: &egui::Context) -> crate::state::App {
        let mut app = crate::state::App::new(crate::state::Args::from_env(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        app.chatlist.chats = core::model::demo_chats();
        app
    }

    /// A minimal live session for the address-book path:
    /// channels over a local pair, nothing staged.
    fn test_session() -> LiveSession {
        let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        LiveSession {
            saved_contacts: HashMap::new(),
            saved_contact_forms: HashMap::new(),
            retired_contact_forms: HashMap::new(),
            saved_contacts_report_step: 0,
            orphaned_contact_forms: std::collections::HashSet::new(),
            chat_positions: HashMap::new(),
            pending_archive: None,
            channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
            status: LinkStatus::Linked,
            qr: None,
            qr_expires_at: None,
            pair_code: None,
            pair_code_at: None,
            passkey: None,
            passkey_ceremony: Default::default(),
            account: String::new(),
            meta_ai_jid: None,
            connected_at: None,
            syncing: false,
            sync_paused: false,
            sync_last_activity: None,
            synced_once: false,
            roster_generation: 0,
            archive_starred_generation: 0,
            seeded_unread: std::collections::HashSet::new(),
            msg_index: HashMap::new(),
            msg_index_complete: std::collections::HashSet::new(),
            ephemeral_index: std::collections::BTreeMap::new(),
            store: None,
            jids: HashMap::new(),
            messages: HashMap::new(),
            times: HashMap::new(),
            fake: false,
            logout_requested: false,
            flags: HashMap::new(),
            engaged_chats: std::collections::HashSet::new(),
            photo_refs: HashMap::new(),
            voice_refs: HashMap::new(),
            video_refs: HashMap::new(),
            video_thumbs: HashMap::new(),
            poster_refs: HashMap::new(),
            video_dims: HashMap::new(),
            document_refs: HashMap::new(),
            gif_videos: std::collections::HashSet::new(),
            sticker_anim: HashMap::new(),
            sticker_thumbs: HashMap::new(),
            document_thumbs: HashMap::new(),
            location_thumbs: HashMap::new(),
            preview_thumbs: HashMap::new(),
            view_once_ids: std::collections::HashSet::new(),
            verified_names: HashMap::new(),
            verified_levels: HashMap::new(),
            verified_checked: std::collections::HashSet::new(),
            sticker_refs: HashMap::new(),
            photo_thumbs: HashMap::new(),
            message_mentions: HashMap::new(),
            names: HashMap::new(),
            avatar_bytes: HashMap::new(),
            media_thumb_budget: crate::live::ByteBudget::default(),
            avatar_byte_budget: crate::live::ByteBudget::default(),
            avatar_missing: HashMap::new(),
            avatar_requested: std::collections::HashSet::new(),
            history: HashMap::new(),
            channel_meta: HashMap::new(),
            channel_infos: HashMap::new(),
            server_ids: HashMap::new(),
            channel_history: HashMap::new(),
            pending_channel_votes: HashMap::new(),
            channels_list_requested: false,
            channel_info_requested: std::collections::HashSet::new(),
            history_armed: std::collections::HashSet::new(),
            paged_chats: std::collections::HashSet::new(),
            paged_to_start: std::collections::HashSet::new(),
            history_boundary: std::collections::HashSet::new(),
            poll_ballots: HashMap::new(),
            event_ballots: HashMap::new(),
        }
    }

    #[test]
    fn blocked_rows_resolve_the_chat_list_photo() {
        // Sarah Miller's bundled portrait is the photo the
        // chat list paints for her one-to-one chat. With her
        // chat blocked, the blocked page must resolve the
        // same texture for her row instead of painting the
        // fallback disc.
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let sarah = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Sarah Miller")
            .expect("the demo set has Sarah Miller")
            .clone();
        app.session.blocked_chats.insert(sarah.id);
        let list_photo = app.chat_avatar_state(&ctx, &sarah);
        assert!(list_photo.photo().is_some(), "the chat list paints Sarah's portrait");
        let photos = app.blocked_photos(&ctx);
        assert_eq!(
            photos.get(&sarah.id),
            Some(&list_photo),
            "the blocked row resolves the same photo as the chat list"
        );
    }

    #[test]
    fn blocked_photos_invent_nothing_the_list_lacks() {
        // The showcase group carries no photo in demo mode:
        // the chat list paints its glyph, and the blocked
        // page must resolve no photo for it either.
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let group = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Lake House Christmas")
            .expect("the demo set has the showcase group")
            .clone();
        app.session.blocked_chats.insert(group.id);
        assert_eq!(app.chat_avatar_state(&ctx, &group), crate::widgets::AvatarPhoto::Absent);
        let photos = app.blocked_photos(&ctx);
        assert_eq!(photos.get(&group.id).copied(), Some(crate::widgets::AvatarPhoto::Absent));
    }

    #[test]
    fn blocked_address_book_rows_resolve_a_staged_picture() {
        // A blocked identity the roster has no chat for is
        // named from the session's address book. Bytes
        // staged for its JID decode through the member
        // funnel (the conversation header's path), and the
        // blocked page must resolve the same texture for
        // its row instead of painting the initials disc.
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let jid = "5551234@s.whatsapp.net";
        let id: u64 = 987_654;
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([200, 30, 30, 255]),
        ))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
        let mut session = test_session();
        session.jids.insert(id, jid.to_owned());
        session.names.insert(jid.to_owned(), "Blocked Promo".to_owned());
        session.put_avatar_bytes(jid.to_owned(), png);
        app.session.live = Some(session);
        app.session.blocked_chats.insert(id);
        assert!(app.chatlist.chats.iter().all(|c| c.id != id), "no roster chat carries this id");
        let direct = app.member_avatar_state(&ctx, jid, "Blocked Promo");
        assert!(direct.photo().is_some(), "the member funnel resolves the staged picture");
        let photos = app.blocked_photos(&ctx);
        assert_eq!(
            photos.get(&id),
            Some(&direct),
            "the blocked row resolves the same photo as the member funnel"
        );
    }

    #[test]
    fn blocked_name_max_reserves_the_unblock_action() {
        // A 392 px panel row with a 64 px action leaves
        // the name column the rest, never the whole row.
        assert_eq!(super::blocked_name_max(392.0, 64.0), 264.0);
        assert_eq!(super::blocked_name_max(100.0, 64.0), 0.0);
    }
}
