//! Community avatar photo tests (split from communities.rs).
//! The community home's group rows must wear the same
//! resolved photo the chat list paints for the same chat:
//! in a live session a group's real picture comes through
//! the shared funnel (`App::chat_avatar_state`), and a row
//! that paints the fallback disc instead drops it. These
//! tests stage a fake live session whose avatar pipeline
//! has already decoded a distinct texture per group, then
//! paint the real home and inspect the frame's meshes.

use crate::live::{LinkStatus, LiveSession};
use crate::state::{App, Args};
use core::model::{Chat, ChatKind};
use std::collections::{HashMap, HashSet};

const ANN_ID: u64 = 101;
const GROUP_ID: u64 = 102;
const CANDIDATE_ID: u64 = 103;
const NO_PHOTO_ID: u64 = 104;
const ANN_JID: &str = "111111111111111111@g.us";
const GROUP_JID: &str = "222222222222222222@g.us";
const CANDIDATE_JID: &str = "333333333333333333@g.us";
const NO_PHOTO_JID: &str = "444444444444444444@g.us";
const COMMUNITY_NAME: &str = "Proof Community";

fn session() -> LiveSession {
    let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
    let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
    LiveSession {
        saved_contacts: HashMap::new(),
        saved_contact_forms: HashMap::new(),
        retired_contact_forms: HashMap::new(),
        saved_contacts_report_step: 0,
        orphaned_contact_forms: HashSet::new(),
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
        seeded_unread: HashSet::new(),
        msg_index: HashMap::new(),
        msg_index_complete: HashSet::new(),
        ephemeral_index: std::collections::BTreeMap::new(),
        store: None,
        jids: HashMap::new(),
        messages: HashMap::new(),
        times: HashMap::new(),
        fake: false,
        logout_requested: false,
        flags: HashMap::new(),
        engaged_chats: HashSet::new(),
        photo_refs: HashMap::new(),
        voice_refs: HashMap::new(),
        video_refs: HashMap::new(),
        video_thumbs: HashMap::new(),
        poster_refs: HashMap::new(),
        video_dims: HashMap::new(),
        document_refs: HashMap::new(),
        gif_videos: HashSet::new(),
        sticker_anim: HashMap::new(),
        sticker_thumbs: HashMap::new(),
        document_thumbs: HashMap::new(),
        location_thumbs: HashMap::new(),
        preview_thumbs: HashMap::new(),
        view_once_ids: HashSet::new(),
        verified_names: HashMap::new(),
        verified_levels: HashMap::new(),
        verified_checked: HashSet::new(),
        sticker_refs: HashMap::new(),
        photo_thumbs: HashMap::new(),
        message_mentions: HashMap::new(),
        names: HashMap::new(),
        avatar_bytes: HashMap::new(),
        media_thumb_budget: crate::live::ByteBudget::default(),
        avatar_byte_budget: crate::live::ByteBudget::default(),
        avatar_missing: HashMap::new(),
        avatar_requested: HashSet::new(),
        history: HashMap::new(),
        channel_meta: HashMap::new(),
        channel_infos: HashMap::new(),
        server_ids: HashMap::new(),
        channel_history: HashMap::new(),
        pending_channel_votes: HashMap::new(),
        channels_list_requested: false,
        channel_directory: Vec::new(),
        channel_directory_requested: false,
        channel_directory_failures: 0,
        channel_directory_retry_at: None,
        channel_info_requested: HashSet::new(),
        history_armed: HashSet::new(),
        paged_chats: HashSet::new(),
        paged_to_start: HashSet::new(),
        history_boundary: HashSet::new(),
        poll_ballots: HashMap::new(),
        event_ballots: HashMap::new(),
    }
}

fn group_chat(id: u64, title: &str, community: Option<&str>, seed: u8) -> Chat {
    Chat {
        id,
        kind: ChatKind::Group,
        title: title.to_owned(),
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
        muted: false,
        mute_until: 0,
        favorite: false,
        avatar_seed: seed,
        verified: false,
        meta_ai: false,
        community: community.map(str::to_owned),
        archived: false,
        locked: false,
        ephemeral_secs: 0,
        messages: Vec::new(),
    }
}

struct Proof {
    app: App,
    ctx: egui::Context,
    ann_tex: egui::TextureId,
    group_tex: egui::TextureId,
    candidate_tex: egui::TextureId,
}

/// A live session holding one community (announcement
/// group 101, member group 102, photo-less member group
/// 104) plus an unlinked admin group 103, with a decoded
/// avatar texture staged per JID, exactly the state the
/// avatar pipeline reaches once the pictures have landed.
fn proof_app() -> Proof {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    let mut session = session();
    session.jids.insert(ANN_ID, ANN_JID.to_owned());
    session.jids.insert(GROUP_ID, GROUP_JID.to_owned());
    session.jids.insert(CANDIDATE_ID, CANDIDATE_JID.to_owned());
    session.jids.insert(NO_PHOTO_ID, NO_PHOTO_JID.to_owned());
    app.session.live = Some(session);
    app.session.live_mode = true;
    let solid = |name: &'static str, color: egui::Color32| {
        ctx.load_texture(
            name,
            egui::ColorImage::new([8, 8], vec![color; 8 * 8]),
            egui::TextureOptions::default(),
        )
    };
    let ann = solid("proof-ann", egui::Color32::from_rgb(200, 30, 30));
    let grp = solid("proof-group", egui::Color32::from_rgb(30, 200, 30));
    let cand = solid("proof-candidate", egui::Color32::from_rgb(30, 30, 200));
    app.media.live_avatar_textures.insert(ANN_JID.to_owned(), ann.clone());
    app.media.live_avatar_textures.insert(GROUP_JID.to_owned(), grp.clone());
    app.media.live_avatar_textures.insert(CANDIDATE_JID.to_owned(), cand.clone());
    app.chatlist.chats = vec![
        group_chat(ANN_ID, "Proof Announcements", Some(COMMUNITY_NAME), 7),
        group_chat(GROUP_ID, "Proof Group", Some(COMMUNITY_NAME), 8),
        group_chat(CANDIDATE_ID, "Proof Candidate", None, 9),
        group_chat(NO_PHOTO_ID, "Proof No Photo", Some(COMMUNITY_NAME), 10),
    ];
    app.session.chat_parents.insert(ANN_ID, ANN_ID);
    app.panels.groups.own_admin.insert(ANN_ID, true);
    app.panels.groups.own_admin.insert(CANDIDATE_ID, true);
    app.panels.groups.members_requested.insert(ANN_ID);
    app.panels.community_link_picker_open = true;
    app.panels.community_add_group_open = Some(1);
    app.panels.open_community = Some(1);
    Proof { app, ctx, ann_tex: ann.id(), group_tex: grp.id(), candidate_tex: cand.id() }
}

fn paint_home(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
    let input = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(time),
        events: Vec::new(),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("community-proof-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_community_home(&mut root);
    });
    out.textures_delta.clear();
    out
}

fn mesh_texture_ids(out: &egui::FullOutput) -> HashSet<egui::TextureId> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
            // The community tile paints its photo as a
            // rounded Rect with a texture brush, not a mesh.
            egui::Shape::Rect(rect) => rect.brush.as_ref().map(|brush| brush.fill_texture_id),
            _ => None,
        })
        .collect()
}

#[test]
fn the_funnel_resolves_the_group_photos_the_rows_display() {
    // Control: the shared funnel resolves a real photo
    // for the member group and the link candidate (the
    // chat list paints both for the very same chats), and
    // resolves nothing for the group whose picture never
    // landed.
    let mut proof = proof_app();
    let (group, candidate, no_photo) = {
        let find = |id: u64| proof.app.chatlist.chats.iter().find(|c| c.id == id).unwrap().clone();
        (find(GROUP_ID), find(CANDIDATE_ID), find(NO_PHOTO_ID))
    };
    assert_eq!(
        proof.app.chat_avatar_state(&proof.ctx, &group),
        crate::widgets::AvatarPhoto::Photo(proof.group_tex)
    );
    assert_eq!(
        proof.app.chat_avatar_state(&proof.ctx, &candidate),
        crate::widgets::AvatarPhoto::Photo(proof.candidate_tex)
    );
    // The staged channel's receiver is dropped, so the fetch
    // cannot leave and the known-absent default stands; with
    // the fetch in flight the same chat reads Loading.
    proof
        .app
        .session
        .live
        .as_mut()
        .unwrap()
        .avatar_requested
        .insert(NO_PHOTO_JID.to_owned());
    assert_eq!(
        proof.app.chat_avatar_state(&proof.ctx, &no_photo),
        crate::widgets::AvatarPhoto::Loading,
        "a picture still in flight reads Loading, never the default"
    );
}

#[test]
fn admin_home_rows_paint_the_resolved_group_photos() {
    // The admin view paints member groups through the
    // managed row and link candidates through the join
    // row: both must wear the resolved photo, not the
    // fallback glyph.
    let mut proof = proof_app();
    let mut out = paint_home(&mut proof.app, &proof.ctx, 0.05);
    for frame in 1..3 {
        out = paint_home(&mut proof.app, &proof.ctx, 0.05 * f64::from(frame + 1));
    }
    let ids = mesh_texture_ids(&out);
    assert!(
        ids.contains(&proof.ann_tex),
        "control: the cover and identity block paint the community photo"
    );
    assert!(
        ids.contains(&proof.group_tex),
        "the managed group row must paint the group's resolved photo"
    );
    assert!(
        ids.contains(&proof.candidate_tex),
        "the link candidate row must paint the candidate's resolved photo"
    );
}

#[test]
fn member_home_rows_paint_the_resolved_group_photo() {
    // The non-admin view paints member groups through
    // the shared chat row: it must wear the resolved
    // photo too.
    let mut proof = proof_app();
    proof.app.panels.groups.own_admin.insert(ANN_ID, false);
    proof.app.panels.community_link_picker_open = false;
    let mut out = paint_home(&mut proof.app, &proof.ctx, 0.05);
    for frame in 1..3 {
        out = paint_home(&mut proof.app, &proof.ctx, 0.05 * f64::from(frame + 1));
    }
    let ids = mesh_texture_ids(&out);
    assert!(
        ids.contains(&proof.group_tex),
        "the member group row must paint the group's resolved photo"
    );
}
