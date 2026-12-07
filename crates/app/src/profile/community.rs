//! The community info dock: the header and body for a
//! community's announcement chat. The dock describes the
//! community, not the chat as an ordinary group: the
//! description, the single Media row with its thumbnail
//! strip, the mute row, the announcement group first and
//! then the groups the user is in, and the bottom action
//! group. Groups the user has not joined are not listed:
//! they have no open action here, and the join surface
//! belongs to RIF-232.

use super::dock::{
    dock_card_section, dock_info_row, dock_prose, dock_row, dock_separator, dock_toggle_row,
    info_bottom_rows, media_thumb_strip, profile_title_block, InfoDanger,
};
use super::{ProfileIntents, ProfileKind};
use crate::icons::Icon;
use crate::state::UiConfirm;
use crate::theme::{rgb, SP_2, SP_3};
use core::model::{Chat, Community};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// The community info header: the community's rounded tile
/// (never a round avatar: the tile is the community's shape
/// everywhere, home header and panel rows included), then the
/// shared centred name + subtitle block. `chat` is the
/// announcement chat, carried for the title treatment's badge
/// and scroll identity; the tile seed and photo are the
/// community's own.
pub(super) fn profile_community_header(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &Chat,
    avatar_seed: u8,
    title: &str,
    subtitle: &str,
    photo: Option<egui::TextureId>,
) {
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 96.0), egui::Sense::hover());
        crate::widgets::paint_community_tile(ui, rect, avatar_seed, photo);
    });
    profile_title_block(ui, t, chat, title, subtitle);
}

/// The community header line: the community's group count,
/// joined plus not-yet-joined, the same count the home
/// header carries. No community on hand means no groups.
pub(super) fn community_subtitle(community: Option<&Community>) -> String {
    let total = community
        .map(|c| c.group_chat_ids.len() + c.other_group_ids.len())
        .unwrap_or(0);
    crate::i18n::tf("community.subtitle", "count", &total.to_string())
}

/// The leave confirm for the dock: the community's name
/// ("Exit Downtown Community?"), not the announcement
/// chat's title ("Announcements"), when the dock is a
/// community dock; the chat's own title otherwise.
pub(super) fn leave_confirm(
    chat: &Chat,
    kind: ProfileKind,
    community: Option<&Community>,
) -> UiConfirm {
    let name = match community {
        Some(community) if kind == ProfileKind::Community => community.name.clone(),
        _ => chat.title.clone(),
    };
    UiConfirm::LeaveGroup { chat_id: chat.id, name }
}

/// The community info body, top to bottom: the description,
/// the single Media row with its thumbnail strip, the mute
/// row, the announcement group first and then the groups the
/// user is in, and the bottom action group. Nothing renders
/// when the dock has no community on hand: the kind is
/// Community only when the classification found one, so that
/// is the caller's dead branch, not a surface.
#[allow(clippy::too_many_arguments)]
pub(super) fn profile_community_body(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &Chat,
    community: Option<&Community>,
    siblings: &[(u64, String)],
    strip_tiles: &[Option<(egui::TextureId, f32)>],
    counts: (usize, usize, usize),
    exiting: bool,
    intents: &mut ProfileIntents,
) {
    let Some(community) = community else { return };
    ui.add_space(SP_3);
    community_description_media(ui, t, chat, community, strip_tiles, counts, exiting, intents);
    community_groups(ui, t, chat, siblings, intents);
}

/// The description, the single Media row with its thumbnail
/// strip, and the mute row. The announcement chat has no
/// member list, settings rows or group management to show:
/// this dock describes the community, not the chat as an
/// ordinary group.
#[allow(clippy::too_many_arguments)]
fn community_description_media(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &Chat,
    community: &Community,
    strip_tiles: &[Option<(egui::TextureId, f32)>],
    counts: (usize, usize, usize),
    exiting: bool,
    intents: &mut ProfileIntents,
) {
    let desc = community
        .description
        .clone()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| crate::i18n::t("profile.no_description"));
    dock_prose(ui, |ui| {
        ui.label(RichText::new(desc).size(13.0).color(rgb(t.text_primary)));
    });
    ui.add_space(SP_2);
    dock_separator(ui, t);
    let total = counts.0 + counts.1 + counts.2;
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
    dock_separator(ui, t);
    let bell_icon = if chat.muted { Icon::BellOff } else { Icon::Bell };
    if dock_toggle_row(
        ui,
        t,
        Some((bell_icon, t.text_secondary)),
        &crate::i18n::t("profile.mute_notifications"),
        chat.muted,
    ) && !exiting
    {
        intents.toggle_mute = true;
    }
    dock_separator(ui, t);
}

/// The groups section and the bottom action group: the
/// announcement group first, the way the community home
/// files it first among the user's groups, then the joined
/// groups. Every row opens its chat and closes the dock
/// onto it, the same contract the Group arm's sibling rows
/// keep. The bottom group acts on the announcement chat;
/// exit leaves the community (leaving the announcement
/// group is leaving the community), through the shared
/// leave confirm with the community's name.
fn community_groups(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &Chat,
    siblings: &[(u64, String)],
    intents: &mut ProfileIntents,
) {
    let mut rows: Vec<(u64, String, Icon)> = vec![(
        chat.id,
        crate::i18n::t("community.announcements"),
        Icon::Megaphone,
    )];
    rows.extend(
        siblings
            .iter()
            .map(|(id, title)| (*id, title.clone(), Icon::Group)),
    );
    dock_card_section(
        ui,
        t,
        &crate::i18n::t("community.your_groups"),
        None,
        |ui| {
            for (i, (id, title, icon)) in rows.iter().enumerate() {
                if i > 0 {
                    dock_separator(ui, t);
                }
                if dock_row(
                    ui,
                    t,
                    Some((*icon, t.text_secondary)),
                    title,
                    t.text_primary,
                    true,
                )
                .clicked()
                {
                    intents.open_chat = Some(*id);
                }
            }
        },
    );
    dock_separator(ui, t);
    info_bottom_rows(
        ui,
        t,
        chat.favorite,
        InfoDanger::ExitCommunity,
        None,
        intents,
    );
}
