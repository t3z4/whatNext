//! The channel info dock's body rows, split out of
//! `App::draw_profile_dock` so that function stays under its
//! fence ceiling. Everything here reads the real channel
//! metadata and info payload; a channel whose metadata has
//! not landed shows the rows its chat data supports and
//! nothing invented.

use super::dock::{dock_info_row, dock_separator, dock_toggle_row, media_thumb_strip};
use super::ProfileIntents;
use crate::icons::Icon;
use crate::state::{App, Notice, UiConfirm};
use crate::theme::{rgb, SP_1, SP_3};
use crate::tokens;
use eframe::egui::{self, RichText};

/// What the channel dock body raised: the mute flip, a copied
/// invite link, the admin section's picks, and the unfollow tap.
/// `App::draw_channel_dock_body` gathers it;
/// `App::apply_channel_dock_out` applies it after the draw,
/// the way the other dock intents are applied.
pub(crate) struct ChannelDockOut {
    pub(crate) mute_toggle: bool,
    pub(crate) copy_invite: Option<String>,
    pub(crate) picks: crate::channel_admin::ChannelAdminPicks,
    pub(crate) unfollow: bool,
}

/// The description under the identity (the header above
/// carries the name and the real follower count), the role
/// note for owners and admins, and the mute switch row.
/// Returns whether the mute switch was flipped.
pub(crate) fn channel_dock_head(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    chat: &core::model::Chat,
    meta: Option<&backend::LiveChannel>,
    exiting: bool,
) -> bool {
    if let Some(m) = meta {
        if !m.description.is_empty() {
            ui.add_space(SP_3);
            ui.label(
                RichText::new(&m.description)
                    .size(tokens::profile::BODY_SIZE)
                    .color(rgb(t.text_primary)),
            );
        }
        let role_note = match m.role {
            backend::LiveChannelRole::Owner => Some(crate::i18n::t("channels.role_owner")),
            backend::LiveChannelRole::Admin => Some(crate::i18n::t("channels.role_admin")),
            _ => None,
        };
        if let Some(note) = role_note {
            ui.add_space(SP_1);
            ui.label(RichText::new(note).size(tokens::TEXT_CAPTION).color(rgb(t.accent)));
        }
    }
    ui.add_space(SP_3);
    let channel_muted = meta.map_or(chat.muted, |m| m.muted);
    let bell_icon = if channel_muted { Icon::BellOff } else { Icon::Bell };
    dock_toggle_row(
        ui,
        t,
        Some((bell_icon, t.text_secondary)),
        &crate::i18n::t("profile.mute_notifications"),
        channel_muted,
    ) && !exiting
}

/// The single Media row with its thumbnail strip. The row
/// opens the gallery on Media; a tile does the same.
pub(crate) fn channel_dock_media(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    total: usize,
    strip_tiles: &[Option<(egui::TextureId, f32)>],
    intents: &mut ProfileIntents,
) {
    dock_separator(ui, t);
    if dock_info_row(
        ui,
        t,
        Some((Icon::Image, t.text_secondary)),
        &crate::i18n::t("profile.media"),
        None,
        Some(&total.to_string()),
        t.text_primary,
    )
    .clicked()
    {
        intents.gallery = Some(crate::state::GallerySection::Media);
    }
    media_thumb_strip(ui, t, strip_tiles, intents);
}

/// The facts the info fetch carries: the invite link (a
/// click copies it), the creation day, and the admin count.
/// Returns the invite link when its row was clicked.
pub(crate) fn channel_dock_facts(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    meta: Option<&backend::LiveChannel>,
    info: Option<&backend::LiveChannelInfo>,
    exiting: bool,
) -> Option<String> {
    let mut copy_invite = None;
    if let Some(m) = meta {
        dock_separator(ui, t);
        if let Some(code) = &m.invite_code {
            let url = format!("https://whatsapp.com/channel/{code}");
            if dock_info_row(
                ui,
                t,
                Some((Icon::Link, t.text_secondary)),
                &crate::i18n::t("channels.info_invite"),
                Some(&url),
                None,
                t.text_primary,
            )
            .clicked()
                && !exiting
            {
                copy_invite = Some(url);
            }
        }
        if m.created_at > 0 {
            dock_info_row(
                ui,
                t,
                Some((Icon::Schedule, t.text_secondary)),
                &crate::i18n::t("channels.info_created"),
                Some(&crate::live::fmt_day(m.created_at)),
                None,
                t.text_primary,
            );
        }
    }
    if let Some(info) = info {
        if let Some(admins) = info.admin_count {
            dock_info_row(
                ui,
                t,
                Some((Icon::Shield, t.text_secondary)),
                &crate::i18n::t("channels.info_admins"),
                Some(&admins.to_string()),
                None,
                t.text_primary,
            );
        }
    }
    copy_invite
}

/// The follower sample as avatar rows: a seed disc with
/// the name's initial (the sample carries names only, no
/// photos to show) and the name beside it, the member
/// rows' anatomy. Rows outside the visible area are
/// skipped, so a long sample never pays for paint it
/// cannot show.
pub(crate) fn channel_dock_followers(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    info: Option<&backend::LiveChannelInfo>,
) {
    let Some(info) = info else {
        return;
    };
    if info.follower_names.iter().all(|name| name.trim().is_empty()) {
        return;
    }
    ui.add_space(SP_3);
    ui.label(
        RichText::new(crate::i18n::t("channels.info_followers_sample"))
            .size(tokens::TEXT_CAPTION)
            .color(rgb(t.text_secondary)),
    );
    ui.add_space(SP_1);
    for name in &info.follower_names {
        // A blank display name carries nothing to show:
        // painting it would leave an empty disc row in
        // the sample.
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let seed = name.bytes().fold(0u8, |acc, b| acc.wrapping_add(b));
        let disc = crate::widgets::avatar_color(seed);
        let center = egui::pos2(rect.left() + 20.0, rect.center().y);
        ui.painter().circle_filled(center, 16.0, disc);
        let initial =
            name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            initial,
            crate::theme::medium(tokens::profile::BODY_SIZE),
            egui::Color32::WHITE,
        );
        // The name ellipsizes to the row like the member
        // rows' names: a long display name painted whole
        // runs past the dock's right edge.
        let shown = crate::widgets::ellipsize(
            ui,
            name,
            crate::theme::medium(tokens::profile::BODY_SIZE),
            (rect.width() - 48.0).max(0.0),
        );
        ui.painter().text(
            egui::pos2(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            shown,
            crate::theme::medium(tokens::profile::BODY_SIZE),
            rgb(t.text_primary),
        );
    }
}

/// The admin surface for the roles that hold it, then the
/// bottom action group: favorite, unfollow, and block.
/// Returns whether the unfollow row was tapped.
/// There is no Report row here on purpose: the vendored
/// protocol library carries no channel report flow
/// (SpamFlow has no newsletter variant) and the client's
/// report path is per message, which a channel post
/// cannot carry (no protocol id), so a Report row could
/// only refuse or misreport. The group dock documents
/// the same absence for groups.
#[allow(clippy::too_many_arguments)]
pub(crate) fn channel_dock_actions(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    chat: &core::model::Chat,
    meta: Option<&backend::LiveChannel>,
    blocked: bool,
    panels: &mut crate::state::PanelState,
    picks: &mut crate::channel_admin::ChannelAdminPicks,
    intents: &mut ProfileIntents,
    exiting: bool,
) -> bool {
    if let Some(m) = meta {
        crate::channel_admin::draw_channel_admin_section(ui, t, panels, m, picks);
        if exiting {
            // The dock is sliding away: its other rows
            // ignore clicks while exiting, and the admin
            // picks (a picture dialog, a demote or
            // transfer confirmation) must not fire from
            // a surface the user already dismissed.
            *picks = crate::channel_admin::ChannelAdminPicks::default();
        }
    }
    dock_separator(ui, t);
    let fav_label = crate::i18n::t(if chat.favorite {
        "profile.remove_favorite"
    } else {
        "profile.add_favorite"
    });
    if dock_info_row(
        ui,
        t,
        Some((Icon::Heart, t.text_secondary)),
        &fav_label,
        None,
        None,
        t.text_primary,
    )
    .clicked()
        && !exiting
    {
        intents.toggle_favorite = true;
    }
    if dock_info_row(
        ui,
        t,
        Some((Icon::RemoveCircleOutline, t.danger)),
        &crate::i18n::t("channels.unfollow"),
        None,
        None,
        t.danger,
    )
    .clicked()
        && !exiting
    {
        return true;
    }
    // The native bottom row after Unfollow: Block channel,
    // red with the contact Block row's Cancel icon, flipping
    // to Unblock while the channel sits in the blocked set.
    // The flip rides the same toggle the contact row uses:
    // the block command is JID-generic, so a newsletter JID
    // blocks the same way a contact JID does.
    let block_label =
        crate::i18n::t(if blocked { "channels.unblock_channel" } else { "channels.block_channel" });
    if dock_info_row(ui, t, Some((Icon::Cancel, t.danger)), &block_label, None, None, t.danger)
        .clicked()
        && !exiting
    {
        intents.toggle_block = true;
    }
    false
}

/// The channel dock body, split out of `App::draw_profile_dock`
/// so that function stays under its fence ceiling: the setup
/// (the real metadata and info payload, the edit form seed)
/// plus the body rows below, gathered into the outcome
/// `apply_channel_dock_out` applies after the draw.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_channel_dock_body(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    chat: &core::model::Chat,
    media_count: usize,
    link_count: usize,
    doc_count: usize,
    strip_tiles: &[Option<(egui::TextureId, f32)>],
    intents: &mut ProfileIntents,
    exiting: bool,
) -> ChannelDockOut {
    // The dock's channel arm reads the channel's real
    // metadata (description, follower count, role,
    // invite) and the info fetch's payload (admin count,
    // follower sample). The edit form seeds from the
    // metadata the first time the dock shows this chat;
    // a later open keeps the draft.
    let channel_meta = app.channel_meta_for(chat.id);
    let channel_info = app.session.live.as_ref().and_then(|s| {
        let jid = s.jids.get(&chat.id)?;
        s.channel_infos.get(jid).cloned()
    });
    crate::channel_admin::seed_channel_edit_form(app, chat.id, channel_meta.as_ref());
    let mut picks = crate::channel_admin::ChannelAdminPicks::default();
    let mute_toggle = channel_dock_head(ui, t, chat, channel_meta.as_ref(), exiting);
    channel_dock_media(ui, t, media_count + link_count + doc_count, strip_tiles, intents);
    let copy_invite =
        channel_dock_facts(ui, t, channel_meta.as_ref(), channel_info.as_ref(), exiting);
    channel_dock_followers(ui, t, channel_info.as_ref());
    let unfollow = channel_dock_actions(
        ui,
        t,
        chat,
        channel_meta.as_ref(),
        app.session.blocked_chats.contains(&chat.id),
        &mut app.panels,
        &mut picks,
        intents,
        exiting,
    );
    ChannelDockOut { mute_toggle, copy_invite, picks, unfollow }
}

/// Applies what the channel dock body raised, after the
/// draw: the mute flip, the copied invite link, the admin
/// section's picks, and the unfollow tap. Mute follows
/// the header menu's routing; the destructive admin
/// actions park in the confirm modal via the picks.
pub(crate) fn apply_channel_dock_out(
    app: &mut App,
    ctx: &egui::Context,
    chat: &core::model::Chat,
    out: ChannelDockOut,
) {
    let channel_meta = app.channel_meta_for(chat.id);
    if out.mute_toggle {
        // The channel dock's mute switch: a live channel
        // mutes through the channel command against the
        // metadata's state (the header menu's own path);
        // without live metadata the generic chat action
        // carries the flip, as the old dock row did.
        match (&channel_meta, app.live_jid(chat.id)) {
            (Some(m), Some(jid)) => {
                app.send_backend(backend::BackendCommand::SetChannelMuted { jid, muted: !m.muted });
            }
            _ => app.apply_chat_action(chat.id, chat.archived, chat.pinned, !chat.muted),
        }
    }
    if let Some(url) = out.copy_invite {
        ctx.copy_text(url);
        app.shell.notice = Some(Notice::info(crate::i18n::t("profile.link_copied")));
    }
    if out.picks.follower_mute.is_some()
        || out.picks.edit_save
        || out.picks.picture_pick
        || out.picks.picture_remove
        || out.picks.transfer_pick
        || out.picks.demote_pick
    {
        crate::channel_admin::apply_channel_admin_picks(
            app,
            chat.id,
            channel_meta.as_ref(),
            &out.picks,
        );
    }
    if out.unfollow {
        app.shell.ui_confirm =
            Some(UiConfirm::UnfollowChannel { chat_id: chat.id, name: chat.title.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::channel_dock_followers;

    fn info(names: Vec<String>) -> backend::LiveChannelInfo {
        backend::LiveChannelInfo {
            channel: backend::LiveChannel {
                jid: "10000000008@newsletter".to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 3,
                verified: false,
                role: backend::LiveChannelRole::Owner,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            },
            admin_count: Some(1),
            follower_names: names,
        }
    }

    /// A long follower display name ellipsizes inside
    /// the dock row instead of painting past its right
    /// edge, and a blank name paints no row at all.
    #[test]
    fn follower_rows_truncate_long_names_and_skip_blanks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let t = core::theme::Tokens::dark();
        let info = info(vec![
            "Keluarga Besar Wijaya Kusuma Sejahtera 2026".to_owned(),
            "   ".to_owned(),
        ]);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 600.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let rect = egui::Rect::from_min_max(egui::pos2(16.0, 0.0), egui::pos2(304.0, 200.0));
            let mut row_ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("channel-follower-row-test"),
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            channel_dock_followers(&mut row_ui, t, Some(&info));
        });
        out.textures_delta.clear();
        let texts: Vec<(String, egui::Rect)> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.job.text.clone(), clipped.shape.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect();
        let name = texts
            .iter()
            .find(|(text, _)| text.starts_with("Keluarga"))
            .expect("the follower name paints");
        assert!(
            name.1.right() <= 304.0,
            "the name ends at {:.1}, past the row's right edge (304): {texts:?}",
            name.1.right()
        );
        assert!(
            texts.iter().all(|(text, _)| !text.trim().is_empty()),
            "the blank name paints no row: {texts:?}"
        );
    }
}
