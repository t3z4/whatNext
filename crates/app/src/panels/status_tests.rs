//! Tests for the status panel (split from status.rs).
use super::{
    status_age_label, status_audience, status_item_seconds, status_preview, status_progress,
    status_ring_segments, status_wake_secs, viewer_step_target, STATUS_VIEW_SECONDS,
};
use crate::state::{App, Args, Screen};
use eframe::egui::{Pos2, Vec2};

/// A demo-mode app (no live session) on the Updates
/// screen, the harness the status tests drive state and
/// frames through.
fn updates_app(ctx: &egui::Context) -> App {
    crate::theme::install_fonts(ctx);
    // App::new may have attempted a real live start against
    // this machine's data dir; the test owns the state from
    // here (the calls tests' pattern).
    let mut app = App::new(Args::from_env(), ctx);
    app.session.live = None;
    app.shell.screen = Screen::Updates;
    app
}

fn status(
    id: &str,
    author_jid: &str,
    name: &str,
    body: &str,
    timestamp: i64,
    from_me: bool,
) -> backend::LiveStatus {
    backend::LiveStatus {
        id: id.to_owned(),
        author_jid: author_jid.to_owned(),
        author_name: if from_me { None } else { Some(name.to_owned()) },
        body: body.to_owned(),
        timestamp,
        from_me,
        kind: backend::LiveMessageKind::Text,
        background_argb: Some(0xFF00_A884),
        reactions: Vec::new(),
        my_reaction: None,
        photo_ref: None,
        photo_thumbnail: None,
        video_ref: None,
        video_thumbnail: None,
        poster_ref: None,
        video_width: None,
        video_height: None,
    }
}

const SARAH: &str = "628111@s.whatsapp.net";
const EMMA: &str = "628222@s.whatsapp.net";

#[test]
fn feed_groups_by_author_newest_first() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "morning", 1_000, false));
    app.apply_status_received(status("e1", EMMA, "Emma", "hi", 2_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "later", 3_000, false));
    let rows = app.feed_rows();
    assert_eq!(rows.len(), 2);
    // Sarah's newest (3000) outranks Emma's (2000).
    assert_eq!(rows[0].author_jid, SARAH);
    assert_eq!(rows[0].count, 2);
    assert_eq!(rows[0].unviewed, 2);
    // One ring segment per status, oldest first, both
    // unviewed; the row carries no content preview.
    assert_eq!(rows[0].segments, vec![false, false]);
    assert_eq!(rows[1].author_jid, EMMA);
    assert_eq!(rows[1].count, 1);
    assert_eq!(rows[1].segments, vec![false]);
}

#[test]
fn same_status_id_from_two_authors_keeps_both() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    // Protocol IDs are per-author: a shared ID must not make
    // one author's post replace the other's.
    app.apply_status_received(status("same", SARAH, "Sarah", "morning", 1_000, false));
    app.apply_status_received(status("same", EMMA, "Emma", "hi", 2_000, false));
    let rows = app.feed_rows();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.count == 1));
    // A re-delivery from the same author still replaces.
    app.apply_status_received(status("same", SARAH, "Sarah", "edited", 1_500, false));
    let rows = app.feed_rows();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.count == 1));
}

#[test]
fn muted_authors_are_flagged_on_their_feed_rows() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "morning", 1_000, false));
    app.apply_status_received(status("e1", EMMA, "Emma", "hi", 2_000, false));
    app.set_status_muted(SARAH, true);
    let rows = app.feed_rows();
    let sarah = rows.iter().find(|r| r.author_jid == SARAH).unwrap();
    let emma = rows.iter().find(|r| r.author_jid == EMMA).unwrap();
    assert!(sarah.muted, "the muted author files under the muted section");
    assert!(!emma.muted);
    app.set_status_muted(SARAH, false);
    let rows = app.feed_rows();
    assert!(!rows.iter().find(|r| r.author_jid == SARAH).unwrap().muted);
}

#[test]
fn unviewed_dot_follows_the_feed_split() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    // An empty feed carries no dot.
    assert!(!app.updates_has_unviewed());
    app.apply_status_received(status("s1", SARAH, "Sarah", "morning", 1_000, false));
    app.apply_status_received(status("e1", EMMA, "Emma", "hi", 2_000, false));
    // Fresh statuses from either author light the dot.
    assert!(app.updates_has_unviewed());
    // Viewing one author's run leaves the other's dot.
    app.panels.updates.viewed.insert("s1".to_owned());
    assert!(app.updates_has_unviewed());
    // Viewing everything clears it.
    app.panels.updates.viewed.insert("e1".to_owned());
    assert!(!app.updates_has_unviewed());
    // A muted author's unviewed status never lights it.
    app.apply_status_received(status("s2", SARAH, "Sarah", "later", 3_000, false));
    app.set_status_muted(SARAH, true);
    assert!(!app.updates_has_unviewed());
    app.set_status_muted(SARAH, false);
    assert!(app.updates_has_unviewed());
}

#[test]
fn unviewed_dot_ignores_expired_statuses() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "morning", 1_000, false));
    // In its own era the status is fresh and lights the dot.
    assert!(app.updates_has_unviewed());
    // A newer status moves the timeline more than a
    // lifetime past the first one; viewed, it contributes
    // nothing itself, and the expired first status must
    // not hold the dot lit either.
    app.apply_status_received(status("e1", EMMA, "Emma", "next day", 91_000, false));
    app.panels.updates.viewed.insert("e1".to_owned());
    assert!(!app.updates_has_unviewed());
}

#[test]
fn status_audience_applies_the_privacy_mode() {
    let contacts: Vec<String> = ["a@s.whatsapp.net", "b@s.whatsapp.net", "c@s.whatsapp.net"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(status_audience(&contacts, "contacts", &[]), contacts);
    assert_eq!(
        status_audience(&contacts, "except", &["b@s.whatsapp.net".to_owned()]),
        ["a@s.whatsapp.net".to_owned(), "c@s.whatsapp.net".to_owned()]
    );
    assert_eq!(
        status_audience(
            &contacts,
            "share_with",
            &["c@s.whatsapp.net".to_owned(), "c@s.whatsapp.net".to_owned()],
        ),
        ["c@s.whatsapp.net".to_owned()],
        "the share list is the audience, duplicates dropped"
    );
    assert_eq!(
        status_audience(
            &contacts,
            "close_friends",
            &["b@s.whatsapp.net".to_owned(), "b@s.whatsapp.net".to_owned()],
        ),
        ["b@s.whatsapp.net".to_owned()],
        "close friends is an inclusion list: exactly the named people"
    );
    assert_eq!(
        status_audience(&contacts, "unknown-mode", &[]),
        contacts,
        "an unknown mode falls back to the contacts audience"
    );
}

#[test]
fn viewed_marks_advance_the_open_index() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "one", 1_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "two", 2_000, false));
    app.panels.updates.viewed.insert("s1".to_owned());
    let rows = app.feed_rows();
    assert_eq!(rows[0].unviewed, 1);
    // The run is oldest first: s1 viewed, so the viewer
    // opens at s2 (index 1), and the ring reads viewed
    // then unviewed.
    assert_eq!(rows[0].open_index, 1);
    assert_eq!(rows[0].segments, vec![true, false]);
    app.panels.updates.viewed.insert("s2".to_owned());
    let rows = app.feed_rows();
    assert_eq!(rows[0].unviewed, 0);
    assert_eq!(rows[0].open_index, 0);
}

#[test]
fn feed_rows_order_segments_by_timestamp_not_arrival() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    // Arrival order is newest first; the ring and the open
    // index still read oldest first.
    app.apply_status_received(status("s3", SARAH, "Sarah", "three", 3_000, false));
    app.apply_status_received(status("s1", SARAH, "Sarah", "one", 1_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "two", 2_000, false));
    app.panels.updates.viewed.insert("s1".to_owned());
    let rows = app.feed_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].count, 3);
    assert_eq!(rows[0].latest, 3_000);
    assert_eq!(rows[0].segments, vec![true, false, false]);
    assert_eq!(rows[0].open_index, 1);
}

#[test]
fn posted_then_echo_keeps_one_entry() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_posted("Shipping day".to_owned(), "m1".to_owned());
    assert_eq!(app.panels.updates.mine.len(), 1);
    // The same post redelivered by the broadcast replaces
    // the local entry instead of doubling it.
    app.apply_status_received(status("m1", "", "", "Shipping day", 5_000, true));
    assert_eq!(app.panels.updates.mine.len(), 1);
}

#[test]
fn my_status_subtitle_reads_the_post_time() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    // Nothing posted yet: the add prompt.
    assert_eq!(app.my_status_subtitle(44_230), crate::i18n::t("updates.add_prompt"));
    // A post at 44_200 (12:16:40 UTC) reads as its time,
    // never its content.
    app.apply_status_received(status("m1", "", "", "Shipping day", 44_200, true));
    assert_eq!(
        app.my_status_subtitle(44_230),
        format!("Today at {}", crate::live::fmt_time(44_200))
    );
}

#[test]
fn revoke_removes_from_feed_and_mine() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "gone soon", 1_000, false));
    app.apply_status_received(status("m1", "", "", "mine", 2_000, true));
    app.panels.updates.viewed.insert("s1".to_owned());
    app.apply_status_revoked("s1");
    assert!(app.panels.updates.feed.is_empty());
    assert!(!app.panels.updates.viewed.contains("s1"));
    app.apply_status_revoked("m1");
    assert!(app.panels.updates.mine.is_empty());
}

#[test]
fn prune_drops_the_maps_of_pruned_statuses() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("old", SARAH, "Sarah", "expired", 1_000, false));
    app.apply_status_received(status("new", SARAH, "Sarah", "fresh", 91_000, false));
    app.panels.updates.viewed.insert("old".to_owned());
    app.panels.updates.viewed.insert("new".to_owned());
    app.panels.updates.reaction_actors.insert(
        "old".to_owned(),
        std::collections::HashMap::from([("628333@s.whatsapp.net".to_owned(), "❤️".to_owned())]),
    );
    app.panels.updates.reaction_actors.insert(
        "new".to_owned(),
        std::collections::HashMap::from([("628333@s.whatsapp.net".to_owned(), "👍".to_owned())]),
    );
    app.prune_statuses();
    assert_eq!(app.panels.updates.feed.len(), 1);
    assert!(
        !app.panels.updates.viewed.contains("old"),
        "a pruned status takes its viewed mark with it"
    );
    assert!(
        !app.panels.updates.reaction_actors.contains_key("old"),
        "a pruned status takes its reaction actors with it"
    );
    assert!(app.panels.updates.viewed.contains("new"));
    assert!(app.panels.updates.reaction_actors.contains_key("new"));
}

#[test]
fn reactions_count_by_actor_and_mine_settles() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "look", 1_000, false));
    app.apply_status_reaction("s1", "628333@s.whatsapp.net", "❤️");
    app.apply_status_reaction("s1", "628444@s.whatsapp.net", "❤️");
    app.apply_status_reaction("s1", "628555@s.whatsapp.net", "👍");
    let entry = &app.panels.updates.feed[0];
    let mut counts = entry.status.reactions.clone();
    counts.sort();
    assert_eq!(counts, vec![("❤️".to_owned(), 2), ("👍".to_owned(), 1)]);
    // An actor changing their reaction moves the count.
    app.apply_status_reaction("s1", "628555@s.whatsapp.net", "❤️");
    let entry = &app.panels.updates.feed[0];
    assert_eq!(entry.status.reactions, vec![("❤️".to_owned(), 3)]);
    // My own reaction settles from the server's word.
    app.apply_status_reaction("s1", "Me", "😂");
    assert_eq!(app.panels.updates.feed[0].status.my_reaction.as_deref(), Some("😂"));
    app.apply_status_reaction("s1", "Me", "");
    assert_eq!(app.panels.updates.feed[0].status.my_reaction, None);
}

#[test]
fn reaction_failure_rolls_back_to_the_previous() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "look", 1_000, false));
    app.panels.updates.feed[0].status.my_reaction = Some("❤️".to_owned());
    app.panels.updates.reaction_pending.insert("s1".to_owned(), Some("❤️".to_owned()));
    app.panels.updates.feed[0].status.my_reaction = Some("👍".to_owned());
    app.apply_status_reaction_failed("s1", "boom");
    assert_eq!(app.panels.updates.feed[0].status.my_reaction.as_deref(), Some("❤️"));
    assert!(!app.panels.updates.reaction_pending.contains_key("s1"));
}

#[test]
fn delete_landing_removes_and_settles_the_viewer() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("m1", "", "", "mine", 1_000, true));
    app.open_status_viewer(None, true, 0);
    app.panels.updates.viewer.as_mut().unwrap().deleting = true;
    app.apply_status_deleted("m1");
    assert!(app.panels.updates.mine.is_empty());
    assert!(!app.panels.updates.viewer.as_ref().unwrap().deleting);
}

#[test]
fn prune_uses_the_status_timeline_clock() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    // A scripted-era timeline: the newest status anchors
    // "now", so the one 25 hours older is past its life
    // while both are far from the wall clock.
    app.apply_status_received(status("old", SARAH, "Sarah", "old", 1_000, false));
    app.apply_status_received(status("new", SARAH, "Sarah", "new", 1_000 + 25 * 3600, false));
    assert_eq!(app.panels.updates.feed.len(), 1);
    assert_eq!(app.panels.updates.feed[0].status.id, "new");
}

#[test]
fn demo_text_post_is_local_and_closes_the_composer() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.panels.updates.composer_open = true;
    app.panels.updates.draft = "  Shipping day  ".to_owned();
    app.post_my_status();
    assert_eq!(app.panels.updates.mine.len(), 1);
    assert_eq!(app.panels.updates.mine[0].status.id, "local-status-1");
    assert_eq!(app.panels.updates.mine[0].status.body, "Shipping day");
    assert!(!app.panels.updates.composer_open);
    // An empty draft refuses inside the composer.
    app.panels.updates.composer_open = true;
    app.panels.updates.draft = "   ".to_owned();
    app.post_my_status();
    assert_eq!(app.panels.updates.mine.len(), 1);
    assert!(app.panels.updates.error.is_some());
    assert!(app.panels.updates.composer_open);
}

/// The viewer's reply in demo mode lands as a local echo
/// in the author's chat: the regression test for the
/// send that used to return early without a session and
/// swallow the typed text whole.
#[test]
fn demo_status_reply_lands_in_the_authors_chat() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_000, false));
    app.open_status_viewer(Some(SARAH.to_owned()), false, 0);
    app.panels.updates.viewer.as_mut().unwrap().reply = "  nice one  ".to_owned();
    app.send_status_reply();
    assert!(
        app.panels.updates.viewer.as_ref().unwrap().reply.is_empty(),
        "the reply field clears once the reply lands"
    );
    let chat_id = crate::live::jid_id(SARAH);
    let chat = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .expect("the reply opens the author's direct chat");
    let echo = chat.messages.last().expect("the echo landed in the chat");
    assert_eq!(echo.body, "nice one");
    assert_eq!(echo.quoted_body.as_deref(), Some("hello status"));
}

/// A demo-mode reaction lands on the local status and a
/// second tap of the same emoji takes it back: the
/// regression test for the emoji row that was inert
/// without a session.
#[test]
fn demo_status_reaction_lands_on_the_status() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_000, false));
    let shown = app.panels.updates.feed[0].status.clone();
    app.react_to_status(&shown, "\u{2764}");
    assert_eq!(
        app.panels.updates.feed[0].status.my_reaction.as_deref(),
        Some("\u{2764}"),
        "the reaction lands on the local status"
    );
    let shown = app.panels.updates.feed[0].status.clone();
    app.react_to_status(&shown, "\u{2764}");
    assert_eq!(
        app.panels.updates.feed[0].status.my_reaction, None,
        "the same emoji again removes it"
    );
}

#[test]
fn previews_and_age_labels_read_like_the_reference() {
    let photo = status("p1", SARAH, "Sarah", "", 1_000, false);
    let mut photo = photo;
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: String::new(),
        seconds: 0,
        size_bytes: 0,
    };
    assert_eq!(status_preview(&photo), "Photo");
    photo.body = "at the beach".to_owned();
    assert_eq!(status_preview(&photo), "at the beach");
    // A status at 44_200 (12:16:40 UTC): same day it
    // reads "Today at <clock>", the next day "Yesterday
    // at <clock>". The day split is exact in every IANA
    // zone for the chosen timestamps (the epoch day
    // boundary is far from both), so the label does not
    // depend on the machine's zone.
    assert_eq!(
        status_age_label(44_230, 44_200),
        format!("Today at {}", crate::live::fmt_time(44_200))
    );
    assert_eq!(
        status_age_label(134_200, 44_200),
        format!("Yesterday at {}", crate::live::fmt_time(44_200))
    );
}

#[test]
fn status_ring_segments_split_the_circle() {
    assert!(status_ring_segments(0).is_empty());
    let one = status_ring_segments(1);
    assert_eq!(one.len(), 1);
    // A lone status reads as one near-full arc with its
    // 8-degree gap at the top.
    assert!((one[0].0 - -86.0).abs() < 0.01);
    assert!((one[0].1 - 352.0).abs() < 0.01);
    let three = status_ring_segments(3);
    assert_eq!(three.len(), 3);
    // Three 114-degree arcs with 6-degree gaps: 342 of
    // the 360 degrees are painted.
    assert!(three.iter().all(|(_, sweep)| (*sweep - 114.0).abs() < 0.01));
    assert!((three.iter().map(|(_, s)| *s).sum::<f32>() - 342.0).abs() < 0.01);
}

/// The Updates screen, the viewer over a text status, and
/// the composer all draw real frames without panicking:
/// draw-time side effects (the viewed mark, the fetch
/// dispatch) are exercised, not just state assignments.
#[test]
fn updates_surfaces_draw_frames() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_700_000_000, false));
    app.apply_status_received(status("m1", "", "", "my own", 1_700_000_100, true));
    let mut time = 0.0f64;
    let drive = |app: &mut App, time: &mut f64| {
        *time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(*time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("updates_test_root"),
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            );
            app.draw_updates(&mut root);
            app.draw_status_composer(ctx);
            app.draw_status_viewer(ctx);
        });
        out.textures_delta.clear();
    };
    drive(&mut app, &mut time);
    app.open_status_viewer(Some(SARAH.to_owned()), false, 0);
    drive(&mut app, &mut time);
    drive(&mut app, &mut time);
    assert!(app.panels.updates.viewed.contains("s1"), "viewing marks the status viewed");
    app.panels.updates.viewer = None;
    app.panels.updates.composer_open = true;
    app.panels.updates.draft = "draft".to_owned();
    drive(&mut app, &mut time);
}

#[test]
fn viewer_timer_uses_the_item_length() {
    let text = status("s1", SARAH, "Sarah", "hi", 1_000, false);
    assert_eq!(status_item_seconds(&text), STATUS_VIEW_SECONDS);
    let mut video = text.clone();
    video.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Video,
        caption: String::new(),
        seconds: 12,
        size_bytes: 0,
    };
    assert_eq!(status_item_seconds(&video), 12.0);
    assert_eq!(status_progress(0.0, 5.0), 0.0);
    assert_eq!(status_progress(2.5, 5.0), 0.5);
    assert_eq!(status_progress(9.0, 5.0), 1.0);
    assert_eq!(status_progress(-1.0, 5.0), 0.0);
}

/// The viewer advances on its own when the shown
/// item's time plays out, and closes at the end of the
/// run: the regression test for the progress that used
/// to fill instantly with no timer behind it.
#[test]
fn viewer_timer_advances_and_closes_the_run() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "one", 1_700_000_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "two", 1_700_000_100, false));
    app.open_status_viewer(Some(SARAH.to_owned()), false, 0);
    let drive = |app: &mut App, time: f64| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            app.draw_status_viewer(ctx);
        });
        out.textures_delta.clear();
    };
    drive(&mut app, 0.05);
    drive(&mut app, 1.0);
    assert_eq!(
        app.panels.updates.viewer.as_ref().unwrap().index,
        0,
        "one second in, the first item still shows"
    );
    drive(&mut app, 6.0);
    drive(&mut app, 6.05);
    assert_eq!(
        app.panels.updates.viewer.as_ref().unwrap().index,
        1,
        "past the item length, the timer advanced the run"
    );
    drive(&mut app, 12.0);
    drive(&mut app, 12.05);
    assert!(app.panels.updates.viewer.is_none(), "past the last item, the viewer closed");
}

/// The timer advances on repaint requests alone, the
/// way a real event loop wakes: frames run only when the
/// context asked for one, and the run still closes on its
/// own. This catches a timer that advances only when the
/// harness drives frames by hand: without a repaint
/// request on the advance frame, the loop stalls with
/// the run still open, and without one on the exit's
/// first frame, the run closes in state but stays
/// painted on screen.
#[test]
fn viewer_timer_advances_on_repaint_requests_alone() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "one", 1_700_000_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "two", 1_700_000_100, false));
    app.open_status_viewer(Some(SARAH.to_owned()), false, 0);
    let mut time = 0.05f64;
    let mut frames = 0;
    let mut last_painted: Vec<String> = Vec::new();
    while time < 30.0 && frames < 10_000 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            app.draw_status_viewer(ctx);
        });
        out.textures_delta.clear();
        frames += 1;
        last_painted = painted_texts(&out.shapes);
        let delay = out
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .min()
            .unwrap_or(std::time::Duration::MAX);
        assert!(
            app.panels.updates.viewer.is_none() || delay != std::time::Duration::MAX,
            "frame {frames} at {time:.2}s asked for no repaint, the live loop stalls here"
        );
        if delay == std::time::Duration::MAX {
            // Nothing asked for another frame: the live
            // loop goes idle here, so this is the last
            // frame it would ever paint.
            break;
        }
        time += delay.as_secs_f64().max(0.016);
    }
    assert!(
        app.panels.updates.viewer.is_none(),
        "the run did not close on repaint requests alone after {frames} frames"
    );
    assert!(
        !last_painted.iter().any(|text| text == "one" || text == "two"),
        "the last painted frame still shows a status after the run closed: {last_painted:?}"
    );
}

/// Every text a frame painted, recursively: the
/// portrait composition tests read the surface by what
/// is actually on it.
fn painted_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for shape in shapes {
        collect(&shape.shape, &mut out);
    }
    out
}

/// Drives the portrait Updates surface at phone size
/// and returns the texts the frame painted.
fn drive_portrait(ctx: &egui::Context, app: &mut App) -> Vec<String> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(450.0, 800.0))),
        time: Some(1.0),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("portrait_updates_test_root"),
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(450.0, 800.0))),
        );
        app.draw_updates(&mut root);
    });
    // The headless frame's texture deltas (the font
    // atlas on a fresh context) have no renderer to
    // apply them; clear them, as the other frame
    // drivers do, so the drop does not panic.
    out.textures_delta.clear();
    painted_texts(&out.shapes)
}

/// Drives the desktop Updates surface at window size and
/// returns the texts the frame painted.
fn drive_desktop(ctx: &egui::Context, app: &mut App) -> Vec<String> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
        time: Some(1.0),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("desktop_updates_test_root"),
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
        );
        app.draw_updates(&mut root);
    });
    // The headless frame's texture deltas (the font
    // atlas on a fresh context) have no renderer to
    // apply them; clear them, as the other frame
    // drivers do, so the drop does not panic.
    out.textures_delta.clear();
    painted_texts(&out.shapes)
}

/// A feed row's second line is its newest status's age
/// alone: no preview body, no update count. The My Status
/// row carries no Privacy pill, and the right side shows
/// the two oval actions.
#[test]
fn feed_row_subtitle_is_the_age_alone() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.apply_status_received(status("s1", SARAH, "Sarah", "morning", 1_000, false));
    app.apply_status_received(status("s2", SARAH, "Sarah", "later", 3_000, false));
    let texts = drive_desktop(&ctx, &mut app);
    // The subtitle is the age label ("Today at HH:MM"),
    // not the bare clock time. The label follows the
    // process-wide locale, which a parallel test can
    // flip to Indonesian mid-run, so both wordings
    // count; either way it ends with the newest time.
    let newest = crate::live::fmt_time(3_000);
    assert!(
        texts.iter().any(|x| {
            (x.starts_with("Today at ") || x.starts_with("Hari Ini Pukul ")) && x.ends_with(&newest)
        }),
        "newest status age on the row: {texts:?}"
    );
    assert!(
        !texts.iter().any(|x| x == "later" || x.contains("2 updates")),
        "no preview body and no update count on the row: {texts:?}"
    );
    assert!(
        !texts.iter().any(|x| x == "Privacy"),
        "no Privacy pill on the My Status row: {texts:?}"
    );
    assert!(texts.iter().any(|x| x == "Text status"), "text status oval action: {texts:?}");
    assert!(texts.iter().any(|x| x == "Photo and video"), "photo and video oval action: {texts:?}");
}

/// The portrait Updates surface composes the phone
/// anatomy: the surface title, the Add status card
/// leading the card row, the author cards, and the
/// channels under their own section title, with no
/// search field anywhere while the search state is
/// closed.
#[test]
fn portrait_updates_surface_composes_cards() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.shell.single_pane = true;
    app.shell.portrait = true;
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_700_000_000, false));
    let texts = drive_portrait(&ctx, &mut app);
    assert!(texts.iter().any(|x| x == "Updates"), "surface title: {texts:?}");
    assert!(texts.iter().any(|x| x == "Add status"), "add card: {texts:?}");
    assert!(texts.iter().any(|x| x == "Sarah"), "author card: {texts:?}");
    assert!(texts.iter().any(|x| x == "Channels"), "channels section: {texts:?}");
    assert!(
        !texts.iter().any(|x| x.contains("Search…")),
        "no search field while closed: {texts:?}"
    );
}

/// A portrait Updates search that matches no status
/// author says so under the card row instead of leaving
/// the section looking merely short.
#[test]
fn portrait_updates_search_no_match_says_so() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.shell.single_pane = true;
    app.shell.portrait = true;
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_700_000_000, false));
    app.panels.updates.portrait_search_open = true;
    app.panels.updates.portrait_search = "zzz-no-match".to_owned();
    let texts = drive_portrait(&ctx, &mut app);
    assert!(texts.iter().any(|x| x.contains("No results")), "the no-match note paints: {texts:?}");
    assert!(!texts.iter().any(|x| x == "Sarah"), "the filtered author card is gone: {texts:?}");
}

/// A text status's card cover is the status's own
/// background colour at card size: the cover is the
/// status itself, never stock imagery.
#[test]
fn portrait_status_card_cover_is_the_status_colour() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.shell.single_pane = true;
    app.shell.portrait = true;
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello status", 1_700_000_000, false));
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(450.0, 800.0))),
        time: Some(1.0),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("portrait_updates_cover_test_root"),
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(450.0, 800.0))),
        );
        app.draw_updates(&mut root);
    });
    out.textures_delta.clear();
    let cover = egui::Color32::from_rgb(0x00, 0xA8, 0x84);
    let found = out.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Rect(r) => {
            r.fill == cover
                && (r.rect.width() - super::STATUS_CARD_W).abs() < 0.5
                && (r.rect.height() - super::STATUS_CARD_H).abs() < 0.5
        }
        _ => false,
    });
    assert!(found, "the text status paints its colour as a card cover");
}

/// The portrait surface's one search filters both
/// sections: status authors by name and channel rows
/// by title, from the one field (its hint paints once
/// while the field is empty).
#[test]
fn portrait_updates_search_filters_both_sections() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    app.shell.single_pane = true;
    app.shell.portrait = true;
    app.apply_status_received(status("s1", SARAH, "Sarah", "hello", 1_700_000_000, false));
    app.apply_status_received(status("e1", EMMA, "Emma", "hi", 1_700_000_100, false));
    app.panels.updates.portrait_search_open = true;
    let texts = drive_portrait(&ctx, &mut app);
    assert_eq!(
        texts.iter().filter(|x| x.contains("Search…")).count(),
        1,
        "exactly one search field on the surface: {texts:?}"
    );
    app.panels.updates.portrait_search = "sarah".to_owned();
    let texts = drive_portrait(&ctx, &mut app);
    assert!(texts.iter().any(|x| x == "Sarah"), "match stays: {texts:?}");
    assert!(!texts.iter().any(|x| x == "Emma"), "non-match filtered: {texts:?}");
    assert!(
        !texts.iter().any(|x| x == "City News Daily"),
        "channels filter by the same field: {texts:?}"
    );
}

/// One transparent pixel as a PNG: the smallest image
/// `decode_photo` accepts, standing in for a video
/// thumbnail in the cover tests.
const ONE_PIXEL_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 4,
    133, 1, 128, 132, 169, 140, 33, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A local video post's cover: its own bytes are video
/// and never decode as a photo, so the cover must fall
/// through to the video thumbnail instead of giving up
/// on the first candidate.
#[test]
fn cover_texture_falls_through_to_the_video_thumbnail() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    let mut video = status("v1", "me", "", "", 1_700_000_000, true);
    video.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Video,
        caption: String::new(),
        seconds: 4,
        size_bytes: 1024,
    };
    video.video_thumbnail = Some(ONE_PIXEL_PNG.to_vec());
    let entry = crate::state::StatusEntry {
        status: video,
        // An MP4 header: image bytes it is not, so the
        // photo decode fails and the fall-through is
        // what the test exercises.
        local_bytes: Some(vec![0, 0, 0, 24, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm']),
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
    let ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::unique("cover_test_root"),
        egui::UiBuilder::new().max_rect(screen),
    );
    assert!(
        app.status_cover_texture(&ui, &entry).is_some(),
        "the video thumbnail covers a local video whose own bytes never decode as a photo"
    );
}

/// The first candidate still wins when it decodes: a
/// photo post's own bytes are the cover, and the
/// fall-through never runs.
#[test]
fn cover_texture_keeps_the_first_decodable_candidate() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    let mut photo = status("p1", "me", "", "", 1_700_000_000, true);
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: String::new(),
        seconds: 0,
        size_bytes: 70,
    };
    photo.photo_thumbnail = Some(ONE_PIXEL_PNG.to_vec());
    let entry =
        crate::state::StatusEntry { status: photo, local_bytes: Some(ONE_PIXEL_PNG.to_vec()) };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
    let ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::unique("cover_first_candidate_root"),
        egui::UiBuilder::new().max_rect(screen),
    );
    assert!(
        app.status_cover_texture(&ui, &entry).is_some(),
        "a photo post still covers from its own bytes"
    );
}

/// The My Status card reads a cached poster without
/// the entry: once the thumbnail is decoded, the
/// card's cover lookup needs no media bytes, so the
/// video file behind the post is never copied to
/// paint it.
#[test]
fn my_status_card_reads_the_cached_poster_without_the_entry() {
    let ctx = egui::Context::default();
    let mut app = updates_app(&ctx);
    let mut video = status("v1", "me", "", "", 1_700_000_000, true);
    video.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Video,
        caption: String::new(),
        seconds: 4,
        size_bytes: 1_000_000,
    };
    video.video_thumbnail = Some(ONE_PIXEL_PNG.to_vec());
    let entry = crate::state::StatusEntry {
        status: video,
        // A megabyte of video bytes: the copy the old
        // card made on every frame.
        local_bytes: Some(vec![0u8; 1_000_000]),
    };
    app.panels.updates.mine.push(entry.clone());
    assert!(app.my_status_cover_cached().is_none(), "no poster cached yet");
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
    let ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::unique("my_status_cached_root"),
        egui::UiBuilder::new().max_rect(screen),
    );
    assert!(
        app.status_cover_texture(&ui, &entry).is_some(),
        "the first frame decodes the thumbnail"
    );
    assert!(app.my_status_cover_cached().is_some(), "once cached, the card needs no entry bytes");
}

#[test]
fn status_viewer_wakes_on_the_progress_cadence() {
    // Mid-item the wake is the cadence, so the segment fill
    // moves with the timer; near the end it is the remaining
    // span, so the advance lands on time; at the end it is
    // immediate.
    assert_eq!(status_wake_secs(0.0, 5.0), 0.05);
    assert_eq!(status_wake_secs(2.5, 5.0), 0.05);
    assert!((status_wake_secs(4.98, 5.0) - 0.02).abs() < 1e-9);
    assert_eq!(status_wake_secs(5.0, 5.0), 0.0);
    assert_eq!(status_wake_secs(6.0, 5.0), 0.0);
}

#[test]
fn viewer_step_back_from_the_first_item_restarts_it() {
    assert_eq!(viewer_step_target(0, 3, -1), (0, true));
    assert_eq!(viewer_step_target(2, 3, -1), (1, false));
    assert_eq!(viewer_step_target(0, 3, 1), (1, false));
    assert_eq!(viewer_step_target(2, 3, 1), (2, false));
    assert_eq!(viewer_step_target(0, 1, -1), (0, true));
}
