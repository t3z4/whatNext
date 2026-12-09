//! Chat-row preview text and the row's accessible name:
//! the pure string composition the row painter and the
//! screen reader share. Split out of `rows` under the
//! module fences.

use core::model::{Chat, ChatKind};

pub(crate) fn chat_preview_line(chat: &Chat) -> String {
    match (&chat.preview_sender, chat.kind) {
        (Some(s), ChatKind::Group) => format!("{s}: {}", chat.preview),
        _ => chat.preview.clone(),
    }
}

/// Whether a chat's preview text says anything beyond the
/// media label that stands beside it: a captioned photo's
/// preview is its caption (it adds), an uncaptioned photo's
/// preview is the bare word "Photo" (it adds nothing, and
/// painting both produced the duplicated "Photo Photo").
pub(super) fn preview_adds_beyond_label(preview: &str, label: &str) -> bool {
    !(preview.is_empty() || preview == label || label.starts_with(preview))
}

/// The full preview segment a chat row paints, media label
/// included: the media word appears exactly once. When the
/// preview adds a caption, the label leads it as before; when
/// it does not, the composed line is the sender prefix (for
/// groups) plus the label, whose form also carries what the
/// bare preview lacks (a voice note's duration).
pub(crate) fn chat_preview_display(chat: &Chat) -> String {
    let line = chat_preview_line(chat);
    let Some(media) = chat.preview_media else { return line };
    let label = media.label();
    if preview_adds_beyond_label(&chat.preview, &label) {
        format!("{label} {line}")
    } else {
        match (&chat.preview_sender, chat.kind) {
            (Some(s), ChatKind::Group) => format!("{s}: {label}"),
            _ => label.to_owned(),
        }
    }
}

/// The accessible name of a chat row: the display title, the
/// snippet line the row paints (preview, typing, or draft),
/// and the unread count when there is one, joined in reading
/// order. Empty parts drop out rather than leaving stray
/// separators, so a chat with no preview announces as its
/// title alone.
pub(crate) fn chat_row_accessible_label(
    title: &str,
    snippet: &str,
    unread: Option<&str>,
) -> String {
    let mut parts = vec![title.trim()];
    if !snippet.trim().is_empty() {
        parts.push(snippet.trim());
    }
    if let Some(unread) = unread.filter(|u| !u.trim().is_empty()) {
        parts.push(unread.trim());
    }
    parts.join(", ")
}

#[cfg(test)]
mod accessible_label_tests {
    use super::chat_row_accessible_label;

    #[test]
    fn label_joins_title_snippet_and_unread_in_reading_order() {
        assert_eq!(
            chat_row_accessible_label("Ada", "Ada: see you", Some("3 unread messages")),
            "Ada, Ada: see you, 3 unread messages"
        );
    }

    #[test]
    fn label_drops_empty_parts_without_stray_separators() {
        assert_eq!(chat_row_accessible_label("Ada", "", None), "Ada");
        assert_eq!(chat_row_accessible_label("Ada", "  ", Some("")), "Ada");
        assert_eq!(
            chat_row_accessible_label("Ada", "", Some("1 unread messages")),
            "Ada, 1 unread messages"
        );
    }
}

