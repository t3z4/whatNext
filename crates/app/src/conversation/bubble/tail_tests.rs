//! Tail geometry and forwarded-label tests for the bubble
//! module, split out of `mod.rs` under the module fences:
//! the geometry is pure, so it tests without a painter, and
//! the label rule tests against the message's own forward
//! metadata.

use super::tail::views_label;
use super::{forwarded_label, tail_points, BUBBLE_RADIUS, TAIL_REACH};
use eframe::egui::{Pos2, Rect, Vec2};

#[test]
fn tail_triangle_fuses_the_speaker_side_top_corner() {
    // Outgoing: the base sits on the top edge 10 px in
    // from the right corner, the tip reaches 7 px past
    // the right edge 1 px below the top, and the third
    // point sits 9 px down the right edge. Incoming is
    // the same shape on the left corner.
    let rect = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 110.0));
    assert_eq!(
        tail_points(rect, true),
        [Pos2::new(290.0, 50.0), Pos2::new(307.0, 51.0), Pos2::new(300.0, 59.0)]
    );
    assert_eq!(
        tail_points(rect, false),
        [Pos2::new(110.0, 50.0), Pos2::new(93.0, 51.0), Pos2::new(100.0, 59.0)]
    );
}

#[test]
fn tail_triangle_covers_the_rounded_corner() {
    // The triangle must stay attached to the bubble: the
    // rounded corner's arc midpoint (where the fill
    // passes along the corner diagonal) has to lie inside
    // the triangle, or a notch of background opens
    // between the tail and the bubble along the diagonal.
    let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(220.0, 60.0));
    let inset = BUBBLE_RADIUS as f32 * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    let inside = |p: Pos2, tri: [Pos2; 3]| {
        let sign =
            |a: Pos2, b: Pos2, c: Pos2| (a.x - c.x) * (b.y - c.y) - (b.x - c.x) * (a.y - c.y);
        let d1 = sign(p, tri[0], tri[1]);
        let d2 = sign(p, tri[1], tri[2]);
        let d3 = sign(p, tri[2], tri[0]);
        let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(neg && pos)
    };
    for outgoing in [true, false] {
        let corner = if outgoing {
            Pos2::new(rect.right(), rect.top())
        } else {
            Pos2::new(rect.left(), rect.top())
        };
        let inward = if outgoing { -1.0 } else { 1.0 };
        let arc_point = Pos2::new(corner.x + inward * inset, corner.y + inset);
        assert!(inside(arc_point, tail_points(rect, outgoing)), "arc point inside the tail");
    }
}

#[test]
fn tail_triangle_mirrors_between_directions() {
    let rect = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 110.0));
    let out = tail_points(rect, true);
    let inc = tail_points(rect, false);
    // Mirrored about the rect's vertical centerline,
    // point for point in the same order: base to base,
    // tip to tip, side to side.
    let mid_x = (rect.left() + rect.right()) / 2.0;
    let mirror = |p: Pos2| Pos2::new(2.0 * mid_x - p.x, p.y);
    for (o, i) in out.iter().zip(inc.iter()) {
        assert_eq!(mirror(*o), *i);
    }
    // The tail never reaches past the corner's
    // neighborhood: every point stays within the tip's
    // reach of the rect's horizontal span.
    for p in inc.iter().chain(out.iter()) {
        assert!(p.x >= rect.left() - TAIL_REACH);
        assert!(p.x <= rect.right() + TAIL_REACH);
    }
}

#[test]
fn tail_never_rises_above_the_bubble_top() {
    // The native tail is fused to the corner: no part of
    // it pokes above the bubble's top edge. A shape that
    // rises above the edge reads as a detached diamond
    // floating on the corner (owner report, 6 Dec 2026).
    let rect = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 110.0));
    for outgoing in [true, false] {
        for p in tail_points(rect, outgoing) {
            assert!(
                p.y >= rect.top() - 0.001,
                "tail point {p:?} rises above the bubble top {}",
                rect.top()
            );
        }
    }
}

#[test]
fn tail_is_a_single_triangle_fused_to_the_corner() {
    // Three points: one on the top edge inside the
    // corner's span, one on the speaker-side edge below
    // the top, and the single tip beyond that edge. The
    // base straddles the rounded corner, so the tail and
    // the bubble read as one silhouette.
    let rect = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 110.0));
    for (outgoing, corner_x, inward) in [(true, 300.0_f32, -1.0_f32), (false, 100.0, 1.0)] {
        let pts = tail_points(rect, outgoing);
        assert_eq!(pts.len(), 3, "the tail is one triangle");
        let on_top = pts
            .iter()
            .filter(|p| (p.y - rect.top()).abs() < 0.001 && (p.x - corner_x) * inward > 0.0)
            .count();
        let on_side =
            pts.iter().filter(|p| (p.x - corner_x).abs() < 0.001 && p.y > rect.top()).count();
        let tips = pts.iter().filter(|p| (p.x - corner_x) * inward < 0.0).count();
        assert_eq!((on_top, on_side, tips), (1, 1, 1));
    }
}

#[test]
fn forwarded_label_follows_the_forward_metadata() {
    // No forward metadata, no line. A forwarded message
    // gets the plain label; at the backend's many-times
    // threshold the label and the doubled glyph switch on.
    let mut msg = core::model::Message::theirs(7, "Ana", "read the docs", "10:00");
    assert_eq!(forwarded_label(&msg), None);
    msg.forwarded = true;
    msg.forwarding_score = 1;
    assert_eq!(forwarded_label(&msg), Some(("Forwarded".to_owned(), false)));
    msg.forwarding_score = backend::FORWARDED_MANY_TIMES_THRESHOLD - 1;
    assert_eq!(forwarded_label(&msg), Some(("Forwarded".to_owned(), false)));
    msg.forwarding_score = backend::FORWARDED_MANY_TIMES_THRESHOLD;
    assert_eq!(
        forwarded_label(&msg),
        Some(("Forwarded many times".to_owned(), true))
    );
}

#[test]
fn views_label_only_for_a_reported_counter() {
    // No counter reported, no label: a follower's post
    // paints no eye. A reported counter paints compactly.
    let mut msg = core::model::Message::theirs(9, "City News", "post", "10:00");
    assert_eq!(views_label(&msg), None);
    msg.views_count = Some(128);
    assert_eq!(views_label(&msg).as_deref(), Some("128"));
    msg.views_count = Some(1_240);
    assert_eq!(views_label(&msg).as_deref(), Some("1K+"));
}

#[test]
fn channel_views_hide_only_for_a_known_non_admin_role() {
    use backend::LiveChannelRole;
    assert!(super::tail::views_hidden(Some(LiveChannelRole::Follower)));
    assert!(super::tail::views_hidden(Some(LiveChannelRole::Guest)));
    assert!(!super::tail::views_hidden(Some(LiveChannelRole::Admin)));
    assert!(!super::tail::views_hidden(Some(LiveChannelRole::Owner)));
    assert!(!super::tail::views_hidden(None));
    let mut msg = core::model::Message::theirs(9, "City News", "post", "10:00");
    msg.views_count = Some(128);
    assert!(super::tail::display_message(&msg, None, false).is_none());
    let stripped = super::tail::display_message(&msg, None, true).unwrap();
    assert_eq!(stripped.views_count, None);
    assert_eq!(stripped.body, "post");
}
