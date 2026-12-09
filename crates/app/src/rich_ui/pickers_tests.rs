//! Tests for the pickers (split from pickers.rs).
use super::forward_target_matches;
use super::sticker_webp;
use super::synced_sticker_fetch_plan;
use super::toggle_forward_target;
use super::Message;
use super::MessageKind;
use super::SYNCED_STICKER_FETCH_BUDGET;

fn scan_of(hashes: &[String]) -> Vec<(String, backend::StickerRef, i64)> {
    hashes
        .iter()
        .map(|h| {
            (
                h.clone(),
                backend::StickerRef {
                    direct_path: format!("/{h}"),
                    media_key: vec![0; 32],
                    file_sha256: vec![0; 32],
                    file_enc_sha256: vec![0; 32],
                    file_length: 1,
                },
                0,
            )
        })
        .collect()
}

/// Opening the tab plans at most the budget of
/// fetches, however many tiles are unresolved: the
/// rest wait for later draws as fetches settle.
#[test]
fn the_fetch_plan_never_exceeds_the_in_flight_budget() {
    let hashes: Vec<String> = (0..46).map(|i| format!("hash-{i}")).collect();
    let scan = scan_of(&hashes);
    let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, 0);
    assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET);
    assert_eq!(plan[0].0, "hash-0", "the plan keeps the row order");
    let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, 4);
    assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET - 4);
    let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, SYNCED_STICKER_FETCH_BUDGET);
    assert!(plan.is_empty(), "a full in-flight set plans nothing new");
}

/// Hashes that need nothing (bytes in, in flight, or
/// failed) never enter the plan and never consume
/// budget.
#[test]
fn the_fetch_plan_skips_hashes_that_need_nothing() {
    let hashes: Vec<String> = (0..10).map(|i| format!("hash-{i}")).collect();
    let scan = scan_of(&hashes);
    let plan = synced_sticker_fetch_plan(&hashes, &scan, |h| h != "hash-0" && h != "hash-1", 0);
    assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET);
    assert_eq!(plan[0].0, "hash-2", "skipped hashes consume no budget");
    assert!(plan.iter().all(|(h, _)| h != "hash-0" && h != "hash-1"));
}

use crate::state::{App, Args};

/// A demo-mode app with the popup motion off, so the
/// forward picker paints at its final geometry right
/// away (the same harness shape as the context menu
/// tests in menus.rs).
fn picker_app(ctx: &egui::Context) -> App {
    crate::theme::install_fonts(ctx);
    // The test constructor keeps App::new out of live
    // mode, so no real session starts against this
    // machine's data dir; the test owns the state from
    // here and wants the plain demo roster.
    let mut app = App::new(Args::for_test(), ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.chatlist.chats = core::model::demo_chats();
    app.chatlist.selected_chat = 1;
    app
}

fn run_picker(
    app: &mut App,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    time: f64,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| app.draw_forward_picker(ctx));
    // No renderer will ever apply this frame's texture
    // deltas; clear them so dropping the output is quiet.
    out.textures_delta.clear();
    out
}

/// Runs one headless frame of the media picker at the
/// screenshot rig's viewport (1440x900), the same
/// harness shape as [`run_picker`].
fn run_sticker_picker(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| app.draw_picker(ctx));
    out.textures_delta.clear();
    out
}

/// The painted bounds of one output shape, for the
/// shapes the picker paints: frame rects, tile
/// wait tiles and their labels, texture meshes, discs.
fn shape_bounds(shape: &egui::Shape) -> Option<egui::Rect> {
    match shape {
        egui::Shape::Rect(r) => Some(r.rect),
        egui::Shape::Text(t) => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
        egui::Shape::Mesh(m) => {
            let mut bounds: Option<egui::Rect> = None;
            for v in &m.vertices {
                let point = egui::Rect::from_min_size(v.pos, egui::Vec2::ZERO);
                bounds = Some(bounds.map_or(point, |b| b.union(point)));
            }
            bounds
        }
        egui::Shape::Circle(c) => {
            Some(egui::Rect::from_center_size(c.center, egui::Vec2::splat(2.0 * c.radius)))
        }
        _ => None,
    }
}

fn paints_texture(out: &egui::FullOutput, tex: egui::TextureId) -> bool {
    out.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Mesh(mesh) => mesh.texture_id == tex,
        _ => false,
    })
}

fn paints_text(out: &egui::FullOutput, text: &str) -> bool {
    out.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Text(t) => t.galley.job.text == text,
        _ => false,
    })
}

/// An emoji search with no match paints the composed
/// empty state, not a blank grid.
#[test]
fn emoji_search_with_no_match_says_so() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.picker.open = true;
    app.conversation.picker.tab = "emoji".to_owned();
    // A fresh opening clears the search, so the query
    // lands after the first frame, as typing would.
    let mut out = run_sticker_picker(&mut app, &ctx, 0.0);
    app.conversation.picker.emoji_search = "zzqqx".to_owned();
    for i in 1..10 {
        out = run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05);
    }
    assert!(
        paints_text(&out, &crate::i18n::t("search.no_results")),
        "the empty search names itself"
    );
}

/// A staged live session (the literal mirrors the one in
/// the demo_avatars gate tests): no backend behind it,
/// just the session state the avatar funnel reads.
fn staged_session() -> crate::live::LiveSession {
    use std::collections::{HashMap, HashSet};
    let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
    let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
    crate::live::LiveSession {
        saved_contacts: HashMap::new(),
        saved_contact_forms: HashMap::new(),
        retired_contact_forms: HashMap::new(),
        saved_contacts_report_step: 0,
        orphaned_contact_forms: HashSet::new(),
        chat_positions: HashMap::new(),
        pending_archive: None,
        channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
        status: crate::live::LinkStatus::Linked,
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
        channel_info_requested: HashSet::new(),
        history_armed: HashSet::new(),
        paged_chats: HashSet::new(),
        paged_to_start: HashSet::new(),
        history_boundary: HashSet::new(),
        poll_ballots: HashMap::new(),
        event_ballots: HashMap::new(),
    }
}

/// A demo sticker send files a sticker bubble, not a
/// photo: the demo conversation shows the same kind the
/// live echo and the received-message path use.
#[test]
fn demo_sticker_files_as_a_sticker_bubble() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    // Args::parse defaults to live mode, where the send
    // takes the backend path and files no demo bubble;
    // the demo send under test needs the demo dataset.
    let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
    let before = app.conversation.conversation.len();
    app.send_sticker(&ctx, std::path::Path::new("star.png"), "Star");
    assert_eq!(app.conversation.conversation.len(), before + 1);
    let sent = app.conversation.conversation.last().expect("the sticker is filed");
    assert!(matches!(sent.kind, MessageKind::Sticker), "got {:?}", sent.kind);
}

/// The pack list follows the disk when it is
/// refreshed (picker open, pack changes) instead of
/// being re-listed on every drawn frame.
#[test]
fn refresh_sticker_packs_reflects_the_disk() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
    let root = crate::extras::feature_state_dir().join("stickers");
    let name = format!("refresh-probe-{}", std::process::id());
    let dir = root.join(&name);
    std::fs::create_dir_all(&dir).expect("the probe pack dir is created");
    std::fs::write(dir.join("name.txt"), &name).expect("the probe pack is named");
    app.refresh_sticker_packs();
    assert!(
        app.conversation.picker.sticker_packs.iter().any(|p| p.name == name),
        "a refresh lists the pack that exists on disk"
    );
    std::fs::remove_dir_all(&dir).expect("the probe pack is removed");
    app.refresh_sticker_packs();
    assert!(
        !app.conversation.picker.sticker_packs.iter().any(|p| p.name == name),
        "a refresh after the delete no longer lists it"
    );
}

/// The sticker picker is a bounded panel: its content
/// is 340 pt wide inside the popup frame (364 with the
/// frame's margins), anchored at the composer's left edge
/// (the conversation column's left edge, never a
/// hard-coded screen offset). However many stickers a
/// pack holds, the tiles wrap into rows inside that
/// panel; nothing the picker paints may leave the
/// panel's bounds. A pack with far more stickers than
/// one row holds is the case that used to stretch the
/// panel across the whole window. The bounds below derive
/// from that anchor (12 pt of slack each side), not from
/// a hard-coded position, so the test follows the anchor
/// when the layout does.
#[test]
fn sticker_picker_stays_bounded_with_a_large_pack() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    // Stage the large pack on the real feature dir
    // (the refresh test's pattern), under a probe name
    // this test removes again before it asserts.
    let root = crate::extras::feature_state_dir().join("stickers");
    let name = format!("bounds-probe-{}", std::process::id());
    let dir = root.join(&name);
    std::fs::create_dir_all(&dir).expect("the probe pack dir is created");
    std::fs::write(dir.join("name.txt"), &name).expect("the probe pack is named");
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([180, 60, 60, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("png encode");
    let png = png.into_inner();
    for i in 0..20 {
        std::fs::write(dir.join(format!("s{i:02}.png")), &png).expect("sticker file");
    }
    app.conversation.picker.open = true;
    app.conversation.picker.tab = "stickers".to_owned();
    let mut out = None;
    for i in 0..4 {
        out = Some(run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05));
    }
    let out = out.expect("the picker painted");
    std::fs::remove_dir_all(&dir).expect("the probe pack is removed");
    assert!(paints_text(&out, &name), "control: the probe pack section painted");
    let mut max_x = f32::MIN;
    let mut min_x = f32::MAX;
    let mut tile_rows: std::collections::BTreeSet<i32> = std::collections::BTreeSet::new();
    let mut tiles = 0usize;
    assert!(!paints_text(&out, "Sticker"), "no placeholder label on wait tiles");
    for clipped in &out.shapes {
        if let egui::Shape::Rect(r) = &clipped.shape {
            let size = r.rect.size();
            if (50.0..=54.0).contains(&size.x) && (50.0..=54.0).contains(&size.y) && r.fill.a() > 0
            {
                tiles += 1;
                tile_rows.insert((r.rect.center().y / 10.0).round() as i32);
            }
        }
        if let Some(rect) = shape_bounds(&clipped.shape) {
            max_x = max_x.max(rect.max.x);
            min_x = min_x.min(rect.min.x);
        }
    }
    assert!(tiles >= 15, "control: the probe pack's tiles painted as wait tiles ({tiles})");
    assert!(
        tile_rows.len() >= 3,
        "the tiles wrap into rows inside the panel ({} row bands)",
        tile_rows.len()
    );
    // The panel's left edge in this harness viewport
    // (1440x900, two-pane): the same anchor the draw path
    // reads, with the test app's own layout flags.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let left = crate::state::composer_left(screen, app.shell.single_pane, app.shell.portrait);
    assert!(
        max_x <= left + 376.0,
        "nothing the picker paints leaves the panel's right edge (max x {max_x})"
    );
    assert!(
        min_x >= left - 12.0,
        "nothing the picker paints leaves the panel's left edge (min x {min_x})"
    );
}

/// A synced tile whose bytes landed but produced no
/// texture (the landing decode failed, and it is never
/// retried) rests at full strength with a border, the
/// pack tiles' failed look, instead of spinning
/// forever like a sticker still being fetched. The
/// still-fetching tile next to it keeps its spinner.
#[test]
fn synced_tile_with_undecodable_bytes_comes_to_rest() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    let landed = "landed-hash".to_owned();
    let fetching = "fetching-hash".to_owned();
    let hashes = vec![landed.clone(), fetching.clone()];
    app.conversation.picker.open = true;
    app.conversation.picker.tab = "stickers".to_owned();
    // The first frame plays the opening transition,
    // which clears the synced scan cache; the staging
    // lands after it, the way a resolved archive scan
    // would.
    let mut warm = run_sticker_picker(&mut app, &ctx, 0.0);
    warm.textures_delta.clear();
    app.session.live_mode = true;
    app.conversation.picker.synced_sticker_refs = Some(scan_of(&hashes));
    app.session.synced_sticker_favorites.insert(landed.clone());
    app.session.synced_sticker_favorites.insert(fetching.clone());
    // A removal at the scan's own timestamp covers the
    // use, so both hashes stay out of Recents and each
    // paints exactly once, in Favorites.
    app.session.synced_recent_sticker_removals.insert(landed.clone(), 0);
    app.session.synced_recent_sticker_removals.insert(fetching.clone(), 0);
    // The landed tile's bytes are in (they arrived with
    // the fetch), but no texture was ever made from
    // them: the decode failed on landing.
    app.conversation.picker.synced_sticker_bytes.insert(landed, vec![1, 2, 3]);
    let mut out = None;
    for i in 1..4 {
        out = Some(run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05));
    }
    let out = out.expect("the picker painted");
    // The synced sections paint first in the tab, in
    // scan order, so the first two tile fills in paint
    // order are the two Favorites tiles (the landed one
    // first). Pack tiles paint below them and are not
    // consulted: the packs on disk are shared with the
    // suite's other tests, so their number and labels
    // are not this test's business.
    let mut fills: Vec<(egui::Rect, u8)> = Vec::new();
    let mut bordered: Vec<egui::Rect> = Vec::new();
    for clipped in &out.shapes {
        if let egui::Shape::Rect(r) = &clipped.shape {
            let s = r.rect.size();
            if (50.0..=54.0).contains(&s.x) && (50.0..=54.0).contains(&s.y) {
                if r.stroke.width > 0.0 {
                    bordered.push(r.rect);
                } else if r.fill.a() > 0 {
                    fills.push((r.rect, r.fill.a()));
                }
            }
        }
    }
    assert!(fills.len() >= 2, "control: both synced tiles painted");
    let (landed_rect, landed_alpha) = fills[0];
    let (_, fetching_alpha) = fills[1];
    assert_eq!(bordered.first(), Some(&landed_rect), "the landed tile wears a border");
    // Both tiles wear the same soft gray wait fill at
    // the same strength: no skeleton pulse separates
    // them (owner, 9 Dec 2026). The landed tile's border
    // and the fetching tile's spinner are the states.
    assert_eq!(landed_alpha, fetching_alpha, "both wait tiles paint at full strength");
}

#[test]
fn sticker_webp_produces_a_512_square_webp() {
    // A small non-square PNG, like the packs render.
    let img = image::RgbaImage::from_pixel(100, 50, image::Rgba([200, 30, 30, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("png encode");
    let webp = sticker_webp(&png.into_inner()).expect("conversion");
    let decoded = image::load_from_memory(&webp).expect("webp decodes");
    assert_eq!((decoded.width(), decoded.height()), (512, 512));
}

#[test]
fn sticker_webp_rejects_non_image_bytes() {
    assert!(sticker_webp(b"not an image").is_err());
}

/// The forward picker's DM rows: a contact whose portrait
/// the chat list paints (the shared funnel resolves it)
/// must wear that portrait in the picker too, not the
/// initials disc.
#[test]
fn forward_picker_paints_a_dm_targets_portrait() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    let liam = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.title == "Liam Walker")
        .expect("the demo set carries Liam")
        .clone();
    let portrait = app
        .chat_avatar_state(&ctx, &liam)
        .photo()
        .expect("control: the funnel resolves the portrait the chat list paints");
    app.conversation.forward_from = Some(9001);
    // The first frame only sizes the popup area; the rows
    // are readable on the second.
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    assert!(paints_text(&painted, "Liam Walker"), "control: the picker painted its rows");
    assert!(
        paints_texture(&painted, portrait),
        "the DM row wears the portrait, not the initials disc"
    );
    assert!(!paints_text(&painted, "LW"), "no initials disc for a contact with a photo");
}

/// The forward picker's group and channel rows in a live
/// session: the funnel resolves a group's and a channel's
/// own picture through their JIDs (the chat list paints
/// them), so the picker rows must wear those pictures
/// instead of the group glyph and the initials disc.
#[test]
fn forward_picker_paints_live_group_and_channel_photos() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    let group_jid = "120363000000000003@g.us";
    let channel_jid = "120363000000000005@newsletter";
    let mut session = staged_session();
    session.jids.insert(3, group_jid.to_owned());
    session.jids.insert(5, channel_jid.to_owned());
    app.session.live = Some(session);
    app.session.live_mode = true;
    let group_tex = ctx.load_texture(
        "fwd-test-group",
        egui::ColorImage::new([4, 4], vec![egui::Color32::from_rgb(200, 40, 40); 16]),
        egui::TextureOptions::default(),
    );
    let group_photo = group_tex.id();
    app.media.live_avatar_textures.insert(group_jid.to_owned(), group_tex);
    let channel_tex = ctx.load_texture(
        "fwd-test-channel",
        egui::ColorImage::new([4, 4], vec![egui::Color32::from_rgb(40, 40, 200); 16]),
        egui::TextureOptions::default(),
    );
    let channel_photo = channel_tex.id();
    app.media.live_avatar_textures.insert(channel_jid.to_owned(), channel_tex);
    let group = app.chatlist.chats.iter().find(|c| c.id == 3).expect("demo group").clone();
    let channel = app.chatlist.chats.iter().find(|c| c.id == 5).expect("demo channel").clone();
    assert_eq!(
        app.chat_avatar_state(&ctx, &group),
        crate::widgets::AvatarPhoto::Photo(group_photo),
        "control: the funnel resolves the group's own picture"
    );
    assert_eq!(
        app.chat_avatar_state(&ctx, &channel),
        crate::widgets::AvatarPhoto::Photo(channel_photo),
        "control: the funnel resolves the channel's own picture"
    );
    app.conversation.forward_from = Some(9001);
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    assert!(paints_texture(&painted, group_photo), "the group row wears its own picture");
    assert!(paints_texture(&painted, channel_photo), "the channel row wears its own picture");
}

/// The resolver behind the rows: for every target it
/// returns exactly what the shared funnel resolves for
/// that chat, and it invents nothing for a chat with no
/// photo anywhere.
#[test]
fn forward_photos_match_the_funnel_for_every_target() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    // A DM with no portrait anywhere joins the roster as
    // the no-photo control.
    let mut no_photo =
        app.chatlist.chats.iter().find(|c| c.title == "David Kim").expect("demo DM").clone();
    no_photo.id = 990;
    no_photo.title = "Zed Noportrait".to_owned();
    app.chatlist.chats.push(no_photo);
    let photos = app.forward_photos(&ctx);
    let selected = app.chatlist.selected_chat;
    let chats: Vec<core::model::Chat> = app.chatlist.chats.clone();
    for chat in chats.iter().filter(|c| c.id != selected) {
        assert_eq!(
            photos.get(&chat.id).copied().unwrap_or_default(),
            app.chat_avatar_state(&ctx, chat),
            "row {} resolves exactly what the funnel resolves",
            chat.title
        );
    }
    let liam = chats.iter().find(|c| c.title == "Liam Walker").expect("demo DM");
    assert!(photos.contains_key(&liam.id), "a DM portrait resolves in demo mode");
    let group = chats.iter().find(|c| c.kind == core::model::ChatKind::Group).expect("demo group");
    assert_eq!(
        photos.get(&group.id).copied().unwrap_or_default(),
        crate::widgets::AvatarPhoto::Absent,
        "demo groups have no photo to resolve"
    );
    assert_eq!(
        photos.get(&990).copied(),
        Some(crate::widgets::AvatarPhoto::Absent),
        "nothing is invented for a photo-less DM"
    );
    assert!(!photos.contains_key(&app.chatlist.selected_chat), "the open chat is not a target");
}

/// The centre of the last painted label `label`: the
/// row's copy when the picked-chips strip paints the same
/// name above it.
fn row_label_centre(out: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                let size = text.galley.size();
                Some(egui::pos2(text.pos.x + size.x / 2.0, text.pos.y + size.y / 2.0))
            }
            _ => None,
        })
        .next_back()
}

/// Presses and releases the primary button at `at`,
/// driving `draw_forward_picker` for both halves of the
/// click (the menus.rs click harness, for this picker).
fn click(app: &mut App, ctx: &egui::Context, at: egui::Pos2, time: f64) {
    let press = vec![
        egui::Event::PointerMoved(at),
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    let _ = run_picker(app, ctx, press, time);
    let release = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let _ = run_picker(app, ctx, release, time + 0.05);
}

/// The centre of the send button's disc in a frame's
/// output shapes: the only disc above 20 px the picker
/// paints (the check discs are 11 px and the avatars
/// 13 px). The radius is matched loosely, not exactly:
/// the popup's enter scale shrinks every painted radius
/// a little while the dialog fades in, so the 24 px disc
/// reads a touch under 24 in a mid-animation frame.
fn fab_centre(out: &egui::FullOutput) -> Option<egui::Pos2> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Circle(c) if c.radius > 20.0 => Some(c.center),
        _ => None,
    })
}

/// The filter is a case-insensitive substring of the
/// chat title, and an empty query matches everything.
#[test]
fn forward_target_matches_is_case_insensitive() {
    assert!(forward_target_matches("Liam Walker", ""));
    assert!(forward_target_matches("Liam Walker", "  "));
    assert!(forward_target_matches("Liam Walker", "liam"));
    assert!(forward_target_matches("Liam Walker", "LIAM"));
    assert!(forward_target_matches("Liam Walker", "Walker"));
    assert!(!forward_target_matches("Liam Walker", "ethan"));
}

/// The five-chat cap: picks toggle off freely, a sixth
/// pick is refused, and the refusal leaves the list
/// untouched.
#[test]
fn toggle_forward_target_caps_at_five() {
    let mut targets = vec![1, 2, 3, 4, 5];
    assert!(!toggle_forward_target(&mut targets, 6));
    assert_eq!(targets, vec![1, 2, 3, 4, 5]);
    assert!(toggle_forward_target(&mut targets, 3), "unpicking still works at the cap");
    assert_eq!(targets, vec![1, 2, 4, 5]);
    assert!(toggle_forward_target(&mut targets, 6), "the freed slot takes a new pick");
    assert_eq!(targets, vec![1, 2, 4, 5, 6]);
}

/// The unfiltered list carries the Recent chats section
/// header and the native title.
#[test]
fn forward_picker_shows_the_recent_chats_section() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.forward_from = Some(9001);
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    assert!(paints_text(&painted, "Recent chats"), "the section header paints");
    assert!(paints_text(&painted, "Forward message to"), "the native title paints");
}

/// The search filters the target list by title: only
/// the match paints, and the section header stays off
/// a filtered list.
#[test]
fn forward_search_filters_targets_by_title() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.forward_from = Some(9001);
    app.conversation.forward_search = "liam".to_owned();
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    assert!(paints_text(&painted, "Liam Walker"), "the match paints");
    assert!(!paints_text(&painted, "Ethan Brooks"), "a non-match does not paint");
    assert!(!paints_text(&painted, "Recent chats"), "no section header on a filtered list");
}

/// A row tap toggles the pick and forwards nothing:
/// the picker stays open, no copy lands anywhere, and
/// a second tap unpicks.
#[test]
fn forward_row_tap_toggles_the_pick_and_forwards_nothing() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.forward_from = Some(9001);
    let liam = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.title == "Liam Walker")
        .expect("the demo set carries Liam")
        .id;
    let before: Vec<usize> = app.chatlist.chats.iter().map(|c| c.messages.len()).collect();
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    let at = row_label_centre(&painted, "Liam Walker").expect("the picker painted its rows");
    click(&mut app, &ctx, at, 0.10);
    assert_eq!(app.conversation.forward_targets, vec![liam], "the tap picked the row");
    assert!(app.conversation.forward_from.is_some(), "the picker stays open after a pick");
    let after: Vec<usize> = app.chatlist.chats.iter().map(|c| c.messages.len()).collect();
    assert_eq!(before, after, "a pick forwards nothing");
    // The chips strip moved the rows down since the
    // first tap, so the row's centre is re-measured
    // before the second tap.
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.20);
    let at = row_label_centre(&painted, "Liam Walker").expect("the row still paints after a pick");
    click(&mut app, &ctx, at, 0.25);
    assert!(app.conversation.forward_targets.is_empty(), "a second tap unpicks");
}

/// The send button forwards to every picked chat at
/// once and closes the picker, clearing the draft.
#[test]
fn forward_send_button_forwards_to_every_picked_target_and_closes() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.conversation = vec![Message::theirs(9001, "Alice", "hello there", "09:41")];
    app.conversation.forward_from = Some(9001);
    let liam = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.title == "Liam Walker")
        .expect("the demo set carries Liam")
        .id;
    let ethan = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.title == "Ethan Brooks")
        .expect("the demo set carries Ethan")
        .id;
    app.conversation.forward_targets = vec![liam, ethan];
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    let at = fab_centre(&painted).expect("the send button paints once a chat is picked");
    click(&mut app, &ctx, at, 0.10);
    assert_eq!(app.conversation.forward_from, None, "the send closes the picker");
    assert!(app.conversation.forward_targets.is_empty(), "the draft clears on send");
    for title in ["Liam Walker", "Ethan Brooks"] {
        let chat = app.chatlist.chats.iter().find(|c| c.title == title).expect("demo chat");
        assert!(chat.messages.iter().any(|m| m.forwarded), "the copy landed in {title}");
    }
}

/// The sixth pick is refused at the cap: the list
/// stays at five and the picker reports it. The five
/// picks are the later chats, so the first rows stay
/// unpicked: the headless viewport shows only the
/// first few rows, and a row below the fold is painted
/// but not clickable, so the refused pick has to target
/// a visible row.
#[test]
fn forward_cap_refuses_the_sixth_pick() {
    let ctx = egui::Context::default();
    let mut app = picker_app(&ctx);
    app.conversation.forward_from = Some(9001);
    // Five picks: City News Daily, Maple Street
    // Neighbors, Emma Wilson, Downtown Book Club, Rust
    // Weekly. Liam Walker stays unpicked and visible.
    app.conversation.forward_targets = vec![5, 6, 7, 8, 9];
    let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
    let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
    let at = row_label_centre(&painted, "Liam Walker").expect("the next row paints");
    click(&mut app, &ctx, at, 0.10);
    assert_eq!(app.conversation.forward_targets, vec![5, 6, 7, 8, 9], "the sixth pick is refused");
    assert!(app.shell.notice.is_some(), "the refusal is reported");
}
