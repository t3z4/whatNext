//! The chat row's hover menu chevron: the visible door
//! WhatsApp Web and the desktop app put at the right end of
//! a hovered chat row, opening the same menu a right-click
//! opens. Split out of rows.rs so that file stays under its
//! size ceiling; the row painter itself lives there.

use super::rows::{chat_row_impl, RowState};
use core::model::Chat;
use core::theme::Tokens;
use eframe::egui::{self, Pos2};

/// What one painted chat row hands back: the row response
/// plus, when the hover menu chevron was clicked, the anchor
/// the row menu opens from. The chevron is the visible door
/// WhatsApp Web and the desktop app put at the right end of
/// a hovered chat row; right-click opens the same menu.
pub(crate) struct ChatRowOutcome {
    pub(crate) response: egui::Response,
    pub(crate) menu_anchor: Option<Pos2>,
}

/// The hover menu chevron's hit rect: a 28 pt square ending
/// 4 pt short of the row's right edge, centred on the
/// snippet line (the line the chevron shares in WhatsApp
/// Web, overlaying the pin and badge end of that line).
pub(crate) fn hover_menu_rect(rect: egui::Rect, snippet_dy: f32) -> egui::Rect {
    egui::Rect::from_center_size(
        Pos2::new(rect.right() - 18.0, rect.top() + snippet_dy),
        egui::Vec2::splat(28.0),
    )
}

/// The plain chat row, without the hover menu chevron: the
/// channels and community rows, whose menus are not the
/// chat row menu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chat_row(
    ui: &mut egui::Ui,
    chat: &Chat,
    title: &str,
    selected: bool,
    t: Tokens,
    row_state: Option<RowState>,
    avatar_icon: Option<crate::icons::Icon>,
    photo: crate::widgets::AvatarPhoto,
    own_account: bool,
    tags: &[crate::labels::ChatTag],
    parent_line: bool,
    community_avatar: Option<(u8, crate::widgets::AvatarPhoto)>,
) -> egui::Response {
    chat_row_impl(
        ui,
        chat,
        title,
        selected,
        t,
        row_state,
        avatar_icon,
        photo,
        own_account,
        tags,
        parent_line,
        community_avatar,
        false,
        false,
        "",
    )
    .response
}

#[cfg(test)]
mod hover_menu_tests {
    use super::hover_menu_rect;
    use eframe::egui::{Pos2, Rect, Vec2};

    #[test]
    fn chevron_sits_at_snippet_line_right_end() {
        let row = Rect::from_min_size(Pos2::new(64.0, 100.0), Vec2::new(440.0, 64.0));
        let chevron = hover_menu_rect(row, 44.0);
        assert_eq!(chevron.center(), Pos2::new(486.0, 144.0));
        assert_eq!(chevron.size(), Vec2::splat(28.0));
        assert!(row.contains_rect(chevron));
    }
}
