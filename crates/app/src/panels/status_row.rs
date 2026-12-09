//! The My Status row of the Updates panel, split from
//! `panels/status.rs` so that file stays under its fence
//! ceiling. The row's anatomy and split click rule are
//! documented on the method.

use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use core::theme::Tokens;
use eframe::egui::{self, Align2, FontId, Pos2, Sense, Vec2};

impl App {
    /// The My Status row: my avatar with the add badge, the
    /// title, and the state subtitle. Returns
    /// (open_composer, open_mine): the badge zone opens the
    /// composer; the rest of the row opens my statuses in
    /// the viewer when I have any, and the composer when I
    /// have none (the reference client's split).
    pub(crate) fn my_status_row(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, now: i64) -> (bool, bool) {
        let mut open_composer = false;
        let mut open_mine = false;
        {
            // The My Status row is a shared list row, on the
            // shared grid like every other panel row. Native
            // S11 carries no trailing control here: avatar,
            // title and time only, so the subtitle takes the
            // full row width. Status privacy lives in the
            // header kebab instead.
            let row = crate::widgets::list_row_std(ui, t, "my_status_row", false, Sense::click());
            let rect = row.rect;
            let resp = &row.response;
            let painter = ui.painter();
            let avatar_center = row.avatar_center();
            crate::profile::paint_my_avatar_disc(
                painter,
                avatar_center,
                crate::widgets::AVATAR_R,
                &self.panels.my_profile,
                t,
            );
            // The ring: one arc per own status, all accent —
            // the reference client's ring is segmented by the
            // run, and my own statuses read unviewed.
            if !self.panels.updates.mine.is_empty() {
                let segments = vec![false; self.panels.updates.mine.len()];
                crate::updates::paint_status_ring(
                    painter,
                    t,
                    avatar_center,
                    crate::widgets::AVATAR_R + 2.5,
                    2.0,
                    &segments,
                    false,
                );
            }
            Self::paint_my_status_badge(painter, t, avatar_center);
            let text_left = row.text_left();
            painter.text(
                Pos2::new(text_left, rect.top() + crate::widgets::TITLE_DY),
                Align2::LEFT_CENTER,
                crate::i18n::t("updates.my_status"),
                crate::theme::medium(tokens::status::TITLE_SIZE),
                rgb(t.text_primary),
            );
            let subtitle = crate::widgets::ellipsize(
                ui,
                &self.my_status_subtitle(now),
                FontId::proportional(tokens::TEXT_BODY2),
                (rect.right() - 16.0 - text_left).max(0.0),
            );
            painter.text(
                Pos2::new(text_left, rect.top() + crate::widgets::SNIPPET_DY),
                Align2::LEFT_CENTER,
                subtitle,
                FontId::proportional(tokens::TEXT_BODY2),
                rgb(t.text_secondary),
            );
            row.response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    crate::i18n::t("updates.my_status"),
                )
            });
            let pointer_pos = resp.interact_pointer_pos();
            if row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                // Keyboard activation carries no pointer
                // position: it opens the viewer when there
                // is something of mine, the composer
                // otherwise, the row body's own rule.
                if pointer_pos.is_none() {
                    if self.panels.updates.mine.is_empty() {
                        open_composer = true;
                    } else {
                        open_mine = true;
                    }
                } else if let Some(pos) = pointer_pos {
                    // The badge zone always opens the composer;
                    // the rest of the row opens the viewer, or
                    // the composer when there is nothing of mine
                    // to view yet. Status privacy lives in the
                    // header kebab now: the native row is avatar
                    // + title + time only, no trailing control
                    // (S11), so the old Privacy pill is gone.
                    if pos.x < rect.left() + 64.0 || self.panels.updates.mine.is_empty() {
                        open_composer = true;
                    } else {
                        open_mine = true;
                    }
                }
            }
        }
        (open_composer, open_mine)
    }

    /// The add badge on the My Status avatar: a near-white
    /// disc on the lower right with a dark plus, the native
    /// badge's measured colors, ringed in the panel color.
    fn paint_my_status_badge(painter: &egui::Painter, t: Tokens, avatar_center: Pos2) {
        // The add badge: a near-white disc on the avatar's
        // lower right with a dark plus, the native badge's
        // measured colors (#FAFAFA disc, near-black glyph),
        // ringed in the panel color so it reads as sitting
        // on the avatar, not beside it.
        let badge_center = avatar_center + Vec2::new(17.0, 17.0);
        painter.circle_filled(badge_center, 10.0, rgb(t.bg_panel));
        painter.circle_filled(badge_center, 8.5, tokens::status::ADD_BADGE_DISC);
        crate::icons::draw(
            painter,
            crate::icons::Icon::Plus,
            badge_center,
            crate::icons::SIZE_BADGE,
            tokens::status::ADD_BADGE_GLYPH,
            tokens::status::ADD_BADGE_DISC,
        );    }
}
