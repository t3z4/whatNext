//! The new call picker's trailing voice and video actions,
//! split from the Calls panel so that file stays within its
//! size fence.

use crate::theme::rgb;
use eframe::egui::{self, Pos2, Sense, Vec2};

/// One trailing action on a new call picker row: the call kind
/// it starts, the glyph it draws and the locale key that names
/// it. The picker renders exactly this list per row, so a row
/// can never offer one kind without the other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PickerAction {
    video: bool,
    icon: crate::icons::Icon,
    label_key: &'static str,
}

/// The call actions a picker row carries, voice first. Both
/// kinds start real calls in every mode that can call at all:
/// video calling is built (the call card carries the stage
/// and the camera toggle), so the video action is a real
/// offer everywhere it is listed. Windows has no camera
/// capture (the camera crate is a no-op there), so the video
/// action is not offered on Windows: offering it would
/// promise a camera that can never open.
pub(super) fn picker_call_actions(_live_mode: bool) -> Vec<PickerAction> {
    let mut actions = vec![PickerAction {
        video: false,
        icon: crate::icons::Icon::Phone,
        label_key: "calls.voice",
    }];
    if !cfg!(target_os = "windows") {
        actions.push(PickerAction {
            video: true,
            icon: crate::icons::Icon::Video,
            label_key: "calls.video",
        });
    }
    actions
}

/// The new call picker row's trailing voice and video
/// actions, right-aligned at the row's edge. Returns the
/// picked call kind (true for video) when one is clicked.
pub(super) fn picker_row_actions(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    chat_id: u64,
    rect: egui::Rect,
    live_mode: bool,
) -> Option<bool> {
    // The trailing actions, in
    // the list's own order (voice,
    // then video). Their click
    // zones sit over the row's and
    // are checked first, like the
    // row paradigm's call-back.
    let mut action_chosen: Option<bool> = None;
    // The actions right-align: the
    // trailing button always sits
    // 22 px from the row's edge,
    // so a one-action row (voice
    // only on Windows) leaves no
    // hole where video would sit.
    let painter = ui.painter();
    let actions = picker_call_actions(live_mode);
    for (i, action) in actions.iter().enumerate() {
        let btn_rect = egui::Rect::from_center_size(
            Pos2::new(
                rect.right()
                    - 22.0
                    - 34.0 * (actions.len() - 1 - i) as f32,
                rect.center().y,
            ),
            Vec2::splat(32.0),
        );
        let btn_resp = ui.interact(
            btn_rect,
            egui::Id::unique(("picker_call", chat_id, action.video)),
            Sense::click(),
        );
        if btn_resp.hovered() {
            painter.circle_filled(
                btn_rect.center(),
                16.0,
                rgb(t.bg_panel),
            );
        }
        crate::icons::draw(
            painter,
            action.icon,
            btn_rect.center(),
            crate::icons::SIZE_MENU,
            rgb(t.text_secondary),
            rgb(t.bg_panel_alt),
        );
        if btn_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t(action.label_key))
            .clicked()
        {
            action_chosen = Some(action.video);
        }
    }
    action_chosen
}

