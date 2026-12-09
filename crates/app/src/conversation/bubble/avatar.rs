//! The group sender avatar under a run's last bubble: the
//! sender's photo when one resolved, otherwise the painted
//! placeholder in the sender's own tint pair.

use egui::{Painter, Pos2};

use super::sender_seed;

/// Paints the sender avatar disc at `center`: the photo
/// clipped to the disc when the sender has one, the sender's
/// initial in their tint pair when only a name is known, and
/// the unnamed fallback when neither is.
pub(super) fn paint_sender_avatar(
    painter: &Painter,
    center: Pos2,
    sender: Option<&str>,
    photo: crate::widgets::AvatarPhoto,
) {
    match sender {
        Some(name) => crate::widgets::paint_person_avatar_state(
            painter,
            center,
            13.0,
            name,
            sender_seed(name),
            photo,
        ),
        // No sender identity yet: the disc is loading, never
        // the silhouette standing in for a person not known.
        None => crate::widgets::paint_avatar_unnamed_state(
            painter,
            center,
            13.0,
            false,
            0,
            crate::widgets::AvatarPhoto::Loading,
        ),
    }
}
