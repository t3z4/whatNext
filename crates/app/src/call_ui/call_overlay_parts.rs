use super::*;
use crate::state::App;

/// The overlay's computed geometry: the stage size, the scroll
/// budget for the roster and waiting room, and the column the
/// content centers in.
pub(crate) struct CallOverlayLayout {
    pub(crate) stage_on: bool,
    pub(crate) stage_w: f32,
    pub(crate) stage_h: f32,
    pub(crate) sections_budget: f32,
    pub(crate) content_h: f32,
    pub(crate) start_y: f32,
    pub(crate) col_x: f32,
    pub(crate) col_w: f32,
}

pub(crate) fn call_overlay_layout(
    app: &App,
    call: &CallUi,
    window: egui::Rect,
) -> CallOverlayLayout {
    // The video stage: the remote picture, with the
    // local preview in its corner and a caption chip
    // naming who is on it.
    let stage_on = call.phase != CallUiPhase::Incoming
        && (call.video
            || call.video_remote
            || app.calls.media.stage_texture.is_some()
            || app.calls.media.preview_texture.is_some());
    let sections_natural = call_sections_height(call);
    // The stage's fixed chrome, without the stage and
    // the sections themselves: top and bottom pads, the
    // identity block, the reaction row, and the action
    // rows. The stage takes the height the rest leaves
    // after the sections' natural height, at the frame's
    // true aspect: fit the frame inside the available
    // box, never crop or stretch it. Before the first
    // frame lands there is no aspect to honor, so the
    // box itself is the placeholder's shape.
    // The status pill is taller than the plain status
    // line was; the spacings around the name give the
    // difference back, so the identity block keeps its
    // exact height and the stage fit at the minimum
    // window is unchanged.
    let identity_h = STAGE_AVATAR_RADIUS * 2.0
        + 2.0
        + 25.0
        + 4.0
        + 20.0
        + if call.video_note.is_some() { 18.0 } else { 0.0 };
    let reactions_h = if call.phase == CallUiPhase::Active { SP_SECTION + 36.0 } else { 0.0 };
    let group_row =
        call.group && (call.phase == CallUiPhase::Connecting || call.phase == CallUiPhase::Active);
    let discs_h = CALL_DISC + if group_row { SP_2 + CALL_DISC } else { 0.0 };
    let fixed_h =
        STAGE_TOP_PAD + SP_3 + identity_h + reactions_h + SP_SECTION + discs_h + STAGE_BOTTOM_PAD;
    let stage_avail_h = (window.height() - fixed_h - sections_natural).max(0.0);
    let (sw, sh) = app.calls.media.stage_size;
    let col_w = (window.width() - 48.0).min(STAGE_MAX_WIDTH);
    let (stage_w, stage_h) = if !stage_on {
        (0.0, 0.0)
    } else if sw > 0 && sh > 0 {
        fit_stage(sw as f32, sh as f32, col_w, stage_avail_h)
    } else {
        (col_w, stage_avail_h.min(col_w))
    };
    // The roster and the waiting room are the stage's
    // only unbounded sections: they scroll inside the
    // height the window leaves after the stage and the
    // fixed chrome, so the actions stay on screen at any
    // window height.
    // The budget is the sections' natural height capped by
    // what the window leaves, not the whole remainder: a
    // voice call with no stage and no roster is a short
    // column, and it centers in the window instead of
    // clinging to the top with the lower half empty.
    let sections_budget = sections_natural.min((window.height() - fixed_h - stage_h).max(0.0));
    let content_h = fixed_h + stage_h + sections_budget;
    let start_y = ((window.height() - content_h) / 2.0).max(STAGE_TOP_PAD);
    let col_x = (window.width() - col_w) / 2.0;
    CallOverlayLayout {
        stage_on,
        stage_w,
        stage_h,
        sections_budget,
        content_h,
        start_y,
        col_x,
        col_w,
    }
}

/// The stage caption: who is sharing, or whose picture this is
/// in a group call, as a chip on the stage's bottom edge.
pub(crate) fn paint_call_stage_caption(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
    rect: egui::Rect,
) {
    let t = app.shell.tokens;
    let sharing_jid = call.participants.iter().find(|p| p.sharing).map(|p| p.jid.clone());
    let caption = if let Some(jid) = &sharing_jid {
        Some(format!(
            "{} {}",
            app.call_participant_name(call, jid),
            crate::i18n::t("call.is_sharing_screen"),
        ))
    } else if call.group {
        call.stage_sender.as_ref().map(|jid| app.call_participant_name(call, jid))
    } else {
        None
    };
    if let Some(caption) = caption {
        let galley = ui.painter().layout_no_wrap(
            caption,
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        );
        let chip = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 8.0, rect.max.y - galley.size().y - 14.0),
            galley.size() + Vec2::new(14.0, 6.0),
        );
        // The chip paints only
        // when the stage contains
        // it: anchored to the
        // stage's bottom, on a
        // stage shrunk to zero
        // height it would sit
        // entirely above the
        // stage.
        if rect.contains_rect(chip) {
            ui.painter().rect_filled(
                chip,
                f32::from(t.radius.micro),
                crate::tokens::media::CALL_CHIP,
            );
            ui.painter().galley(chip.min + Vec2::new(7.0, 3.0), galley, egui::Color32::WHITE);
        }
    }
}

/// The video stage: the remote picture, the local preview in its
/// corner, and the caption chip naming who is on it.
pub(crate) fn draw_call_stage(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
    stage_w: f32,
    stage_h: f32,
) {
    let t = app.shell.tokens;
    let media_stage = app.calls.media.stage_texture.clone();
    let media_preview = app.calls.media.preview_texture.clone();
    let (rect, _stage_resp) = ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());
    ui.painter().add(
        crate::theme::modal_shadow(t).as_shape(rect, egui::CornerRadius::same(t.radius.panel)),
    );
    ui.painter().rect_filled(rect, f32::from(t.radius.panel), rgb(t.bg_panel_alt));
    if let Some(ref tex) = media_stage {
        crate::widgets::paint_rounded_image(
            ui.painter(),
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::CornerRadius::same(t.radius.panel),
            egui::Color32::WHITE,
        );
    } else {
        // No remote frame yet: the stage is a loading
        // block, never a placeholder glyph.
        crate::widgets::paint_loading_block(ui.painter(), rect, t.radius.panel, t, 0);
    }
    // The local preview tile. It
    // paints only when the stage
    // can contain it: the
    // cap can shrink the stage
    // below the tile's fixed size,
    // and an unguarded tile would
    // paint above the stage, over
    // the stage and window edge.
    if rect.width() >= 96.0 && rect.height() >= 70.0 {
        let tile = egui::Rect::from_min_size(
            egui::pos2(rect.max.x - 96.0, rect.max.y - 70.0),
            Vec2::new(88.0, 62.0),
        );
        if media_preview.is_none() && call.video {
            crate::widgets::paint_loading_block(ui.painter(), tile, t.radius.micro, t, 1);
        }
    }
    if let Some(ref tex) = media_preview {
        if rect.width() >= 96.0 && rect.height() >= 70.0 {
            let tile = egui::Rect::from_min_size(
                egui::pos2(rect.max.x - 96.0, rect.max.y - 70.0),
                Vec2::new(88.0, 62.0),
            );
            crate::widgets::paint_rounded_image(
                ui.painter(),
                tex.id(),
                tile,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::CornerRadius::same(t.radius.micro),
                egui::Color32::WHITE,
            );
            ui.painter().rect_stroke(
                tile,
                f32::from(t.radius.micro),
                egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)),
                egui::StrokeKind::Inside,
            );
        }
    }
    // The stage caption: who is
    // sharing, or whose picture
    // this is in a group call.
    paint_call_stage_caption(ui, app, call, rect);
    ui.add_space(SP_3);
}

/// The peer identity: avatar, title, status line, and the video
/// note when one is set.
pub(crate) fn draw_call_identity(ui: &mut egui::Ui, app: &mut App, call: &CallUi) {
    let t = app.shell.tokens;
    // The peer identity, on the shared
    // chat avatar dispatch (section
    // 20): a 1:1 call shows its chat, a
    // group call its group, a link call
    // the silhouette. The stage has no
    // drag handle: it fills the window,
    // and the identity sits on it.
    let radius = STAGE_AVATAR_RADIUS;
    {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0), Sense::hover());
        let center = rect.center();
        // A quiet halo seat behind the identity avatar: the
        // alt-panel disc and its hairline lift the face off
        // the flat stage ground without inventing a card.
        ui.painter().circle_filled(center, radius + 6.0, rgb(t.bg_panel_alt));
        ui.painter().circle_stroke(center, radius + 6.0, egui::Stroke::new(1.0, rgb(t.border)));
        if matches!(call.phase, CallUiPhase::Incoming | CallUiPhase::Ringing)
            && crate::motion::enabled(ui.ctx())
        {
            // The ringing halo: one soft accent ring breathing
            // out of the avatar seat while the call waits, the
            // same cycle the Accept disc pulses on, gone the
            // frame the call connects or ends. Motion off
            // rests it, like every other ringing cue.
            let now = ui.ctx().input(|i| i.time);
            let cycle = (now % 1.6) / 1.6;
            let alpha = ((1.0 - cycle) * 90.0) as u8;
            let accent = rgb(t.accent);
            ui.painter().circle_stroke(
                center,
                radius + 8.0 + (cycle as f32) * 10.0,
                egui::Stroke::new(
                    2.0,
                    egui::Color32::from_rgba_unmultiplied(
                        accent.r(),
                        accent.g(),
                        accent.b(),
                        alpha,
                    ),
                ),
            );
            ui.ctx().request_repaint();
        }
        match app.chatlist.chats.iter().find(|c| c.id == call.chat_id).cloned() {
            Some(chat) => {
                let photo = app.chat_avatar_state(ui.ctx(), &chat);
                crate::widgets::paint_chat_avatar_state(ui.painter(), center, radius, &chat, photo);
            }
            None => crate::widgets::paint_avatar_unnamed_state(
                ui.painter(),
                center,
                radius,
                call.group,
                (call.chat_id % 251) as u8,
                crate::widgets::AvatarPhoto::Loading,
            ),
        }
    }
    ui.add_space(2.0);
    ui.label(
        RichText::new(&call.title).font(crate::theme::semibold(19.0)).color(rgb(t.text_primary)),
    );
    ui.add_space(4.0);
    // The status line as a small pill on the alt-panel
    // tone: ringing, connecting and the talk timer are the
    // stage's live fact, so they sit in a seat of their own
    // instead of floating as faint text under the name.
    {
        let status = call.status_line();
        let galley = ui.painter().layout_no_wrap(
            status,
            egui::FontId::proportional(12.0),
            rgb(t.text_secondary),
        );
        let (rect, _) =
            ui.allocate_exact_size(galley.size() + Vec2::new(24.0, 6.0), Sense::hover());
        ui.painter().rect_filled(rect, f32::from(t.radius.panel), rgb(t.bg_panel_alt));
        ui.painter().galley(rect.min + Vec2::new(12.0, 3.0), galley, rgb(t.text_secondary));
    }
    if let Some(note) = &call.video_note {
        ui.add_space(2.0);
        ui.label(RichText::new(note).size(12.0).color(rgb(t.text_secondary)));
    }
}

/// The roster strip: group and link calls past the ringing phase.
pub(crate) fn draw_call_roster(ui: &mut egui::Ui, app: &mut App, call: &CallUi) {
    let t = app.shell.tokens;
    // The roster strip: group
    // and link calls past the
    // ringing phase.
    if call.group && !call.participants.is_empty() && call.phase != CallUiPhase::Incoming {
        ui.add_space(SP_SECTION);
        let shown = call.participants.len().min(6);
        for participant in call.participants.iter().take(shown) {
            app.draw_call_participant_row(ui, call, participant, t);
        }
        if call.participants.len() > shown {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!(
                        "+{} {}",
                        call.participants.len() - shown,
                        crate::i18n::t("call.more_people"),
                    ))
                    .size(12.0)
                    .color(rgb(t.text_faint)),
                );
            });
        }
    }
}

/// The waiting room, for the host, while the call is live: admit
/// and deny buttons per user, plus the approval switch.
pub(crate) fn draw_call_waiting_room(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
) -> Option<String> {
    let t = app.shell.tokens;
    let mut action: Option<String> = None;
    // The waiting room, for
    // the host, while the call
    // is live.
    {
        if let Some(waiting) = &call.waiting {
            if waiting.is_admin {
                if !waiting.users.is_empty() {
                    ui.add_space(SP_SECTION);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("call.waiting_room"))
                                .size(12.0)
                                .strong()
                                .color(rgb(t.text_secondary)),
                        );
                    });
                    for user in &waiting.users {
                        let name = user
                            .phone
                            .clone()
                            .unwrap_or_else(|| app.call_participant_name(call, &user.jid));
                        ui.add_space(SP_2);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).size(12.0).color(rgb(t.text_primary)));
                            let pending =
                                call.waiting_queue.iter().any(|queued| queued == &user.jid);
                            if !pending {
                                if crate::widgets::button(
                                    ui,
                                    t,
                                    &crate::i18n::t("call.admit"),
                                    crate::widgets::Btn::Primary,
                                )
                                .clicked()
                                {
                                    action = Some(format!("admit:{}", user.jid));
                                }
                                if crate::widgets::button(
                                    ui,
                                    t,
                                    &crate::i18n::t("call.deny"),
                                    crate::widgets::Btn::Secondary,
                                )
                                .clicked()
                                {
                                    action = Some(format!("deny:{}", user.jid));
                                }
                            }
                        });
                    }
                }
                // The approval switch:
                // hosts decide whether
                // joining needs them at
                // all.
                ui.add_space(SP_3);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::i18n::t("call.require_approval"))
                            .size(12.0)
                            .color(rgb(t.text_primary)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut approval = waiting.approval_required;
                        crate::widgets::switch(
                            ui,
                            &mut approval,
                            t,
                            &crate::i18n::t("call.require_approval"),
                        );
                        if approval != waiting.approval_required {
                            action = Some(format!("approval:{approval}"));
                        }
                    });
                });
            }
        }
    }
    action
}

/// The roster and the waiting room, scrolling inside the budget
/// the draw computed up front, so the actions stay on screen at
/// any window height.
pub(crate) fn draw_call_sections(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
    sections_budget: f32,
) -> Option<String> {
    let mut action: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("call_sections")
        .max_height(sections_budget)
        .auto_shrink([true, true])
        .show(ui, |ui| {
            draw_call_roster(ui, app, call);
            if let Some(hit) = draw_call_waiting_room(ui, app, call) {
                action = Some(hit);
            }
            // The area advances the parent
            // by its height plus the item
            // spacing; that extra advance is
            // not part of the card's layout,
            // so it is handed back
            // here. (Zeroing the spacing
            // instead would leak into the
            // area's own rows.)
            ui.add_space(-ui.spacing().item_spacing.y);
        });
    action
}

/// The reaction row, while the call is live.
pub(crate) fn draw_call_reactions(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
) -> Option<String> {
    let t = app.shell.tokens;
    let mut action: Option<String> = None;
    // The reaction row, while the call
    // is live.
    if call.phase == CallUiPhase::Active {
        ui.add_space(SP_SECTION);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(18.0);
            for emoji in REACTIONS {
                let mine = call.my_reaction.as_deref() == Some(emoji);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                let hov = crate::anim::hover_factor(ui, ("call_reaction", emoji), resp.hovered());
                let press = crate::anim::press_factor(
                    ui,
                    ("call_reaction", emoji),
                    resp.is_pointer_button_down_on(),
                );
                if mine || hov > 0.001 || press > 0.001 {
                    let alpha =
                        if mine { 255 } else { (hov * 150.0 + press * 105.0).min(255.0) as u8 };
                    ui.painter().circle_filled(
                        rect.center(),
                        18.0 - press * 1.0,
                        crate::theme::glass_wash(t, t.bg_panel_alt, alpha),
                    );
                }
                if mine {
                    ui.painter().circle_stroke(
                        rect.center(),
                        18.0,
                        egui::Stroke::new(1.5, rgb(t.accent)),
                    );
                }
                if resp.has_focus() {
                    ui.painter().circle_stroke(
                        rect.center(),
                        20.0,
                        egui::Stroke::new(1.5, rgb(t.accent)),
                    );
                }
                let galley = ui.painter().layout_no_wrap(
                    emoji.to_owned(),
                    egui::FontId::proportional(crate::theme::TEXT_HEADING),
                    rgb(t.text_primary),
                );
                ui.painter().galley(
                    rect.center() - galley.size() / 2.0,
                    galley,
                    rgb(t.text_primary),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, mine, emoji.to_owned())
                });
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(emoji)
                    .clicked()
                {
                    action = Some(format!("react:{emoji}"));
                }
            }
        });
    }
    action
}

/// The incoming call's discs: decline and accept.
pub(crate) fn draw_call_incoming_discs(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
) -> Option<String> {
    let t = app.shell.tokens;
    let mut action: Option<String> = None;
    let discs = [
        (
            Icon::CallEnd,
            rgb(t.danger),
            rgb(t.on_danger()),
            crate::i18n::t("call.decline"),
            "reject",
        ),
        (Icon::Phone, rgb(t.accent), rgb(t.on_accent()), crate::i18n::t("call.accept"), "accept"),
    ];
    if let Some(hit) = call_disc_row(ui, &discs, t, call.action_pending) {
        action = Some(hit.to_owned());
    }
    action
}

/// The group row's discs, while the call is connecting or live:
/// raise hand and add people.
pub(crate) fn draw_call_group_discs(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
) -> Option<String> {
    let t = app.shell.tokens;
    let mut action: Option<String> = None;
    if call.group && (call.phase == CallUiPhase::Connecting || call.phase == CallUiPhase::Active) {
        ui.add_space(SP_2);
        let (hand_bg, hand_glyph) = if call.hand_raised {
            (rgb(t.accent), rgb(t.on_accent()))
        } else {
            (rgb(t.bg_panel_alt), rgb(t.text_primary))
        };
        let group_discs = [
            (
                Icon::BackHand,
                hand_bg,
                hand_glyph,
                crate::i18n::t(if call.hand_raised {
                    "call.lower_hand"
                } else {
                    "call.raise_hand"
                }),
                "hand",
            ),
            (
                Icon::GroupAdd,
                rgb(t.bg_panel_alt),
                rgb(t.text_primary),
                crate::i18n::t("call.add_people"),
                "invite",
            ),
        ];
        if let Some(hit) = call_disc_row(ui, &group_discs, t, call.action_pending) {
            action = Some(hit.to_owned());
        }
    }
    action
}

/// The active call's discs: mute, speaker, video where the
/// platform has a camera, and end, plus the group row.
pub(crate) fn draw_call_active_discs(
    ui: &mut egui::Ui,
    app: &mut App,
    call: &CallUi,
) -> Option<String> {
    let t = app.shell.tokens;
    let mut action: Option<String> = None;
    // Windows has no camera capture
    // (the camera crate is a no-op
    // there), so the row is 3 discs
    // and the video toggle is not
    // offered; other platforms keep 4.
    let mute_icon = if call.muted { Icon::MicOff } else { Icon::Mic };
    let (speaker_bg, speaker_glyph) = if call.speaker {
        (rgb(t.accent), rgb(t.on_accent()))
    } else {
        (rgb(t.bg_panel_alt), rgb(t.text_primary))
    };
    let mut discs = vec![
        (
            mute_icon,
            rgb(t.bg_panel_alt),
            rgb(t.text_primary),
            crate::i18n::t(if call.muted { "common.unmute" } else { "common.mute" }),
            "mute",
        ),
        (Icon::VolumeUp, speaker_bg, speaker_glyph, crate::i18n::t("call.speaker"), "speaker"),
    ];
    // Windows has no camera
    // capture, so no video toggle
    // is offered: the toggle would
    // promise a camera that can
    // never open. A video call on
    // Windows stays receive-only
    // (see the camera note under
    // the status line).
    #[cfg(not(target_os = "windows"))]
    {
        let (video_bg, video_glyph) = if call.video_local {
            (rgb(t.accent), rgb(t.on_accent()))
        } else {
            (rgb(t.bg_panel_alt), rgb(t.text_primary))
        };
        discs.push((
            if call.video_local { Icon::Videocam } else { Icon::VideocamOff },
            video_bg,
            video_glyph,
            crate::i18n::t("call.video"),
            "video",
        ));
    }
    discs.push((
        Icon::CallEnd,
        rgb(t.danger),
        rgb(t.on_danger()),
        crate::i18n::t("call.end"),
        "end",
    ));
    if let Some(hit) = call_disc_row(ui, &discs, t, call.action_pending) {
        action = Some(hit.to_owned());
    }
    if let Some(hit) = draw_call_group_discs(ui, app, call) {
        action = Some(hit);
    }
    action
}

/// The action discs, on the one center axis: a row of unlabeled
/// discs, as on native.
pub(crate) fn draw_call_discs(ui: &mut egui::Ui, app: &mut App, call: &CallUi) -> Option<String> {
    match call.phase {
        CallUiPhase::Incoming => draw_call_incoming_discs(ui, app, call),
        _ => draw_call_active_discs(ui, app, call),
    }
}

/// One row of unlabeled call action discs, as on native: the
/// discs sit on the row's center axis with the gap between
/// them clamped to 12..32 px, and the disc itself is the
/// click target. The label is the accessibility name and the
/// hover text, never painted: a call action never hides its
/// meaning, but the stage reads it from the glyph. While an
/// action is latched (the `pending` argument, fed from the
/// call's action_pending flag) the disc and its glyph paint
/// dimmed, so the latch the click handling enforces is
/// visible instead of silently swallowing further clicks.
/// Returns the id of the disc that was clicked, if any.
pub(crate) fn call_disc_row(
    ui: &mut egui::Ui,
    discs: &[(Icon, egui::Color32, egui::Color32, String, &'static str)],
    t: core::theme::Tokens,
    pending: bool,
) -> Option<&'static str> {
    let n = discs.len() as f32;
    if n == 0.0 {
        return None;
    }
    let gap = ((ui.available_width() - n * CALL_DISC) / (n - 1.0).max(1.0)).clamp(12.0, 32.0);
    let row_w = n * CALL_DISC + (n - 1.0) * gap;
    let mut clicked = None;
    ui.horizontal(|ui| {
        // The gap is the row's own spacing: egui's item
        // spacing on top of it pushed the last disc past
        // the column edge at the minimum window width.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((ui.available_width() - row_w).max(0.0) / 2.0);
        for (icon, bg, glyph, label, id) in discs {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(CALL_DISC), Sense::click());
            let dim = |c: egui::Color32| {
                egui::Color32::from_rgba_unmultiplied(
                    c.r(),
                    c.g(),
                    c.b(),
                    (f32::from(c.a()) * 0.55) as u8,
                )
            };
            // Hover and press step the disc fill through the
            // shared factors, the same endpoints the dock rows
            // use, so a call action answers the pointer like
            // every other control instead of sitting flat until
            // it is clicked.
            let hov =
                crate::anim::hover_factor(ui, ("call_action", label.as_str()), response.hovered());
            let press = crate::anim::press_factor(
                ui,
                ("call_action", label.as_str()),
                response.is_pointer_button_down_on(),
            );
            let base = core::theme::Rgb(bg.r(), bg.g(), bg.b());
            let stepped = crate::widgets::wash_fill(
                base,
                core::theme::hover_step(base),
                core::theme::pressed_step(base),
                hov,
                press,
            );
            let bg = egui::Color32::from_rgba_unmultiplied(stepped.0, stepped.1, stepped.2, bg.a());
            let (bg, glyph) = if pending { (dim(bg), dim(*glyph)) } else { (bg, *glyph) };
            let center = rect.center();
            // The discs float on the stage: the overlay
            // shadow grounds each one, and a press dips the
            // disc a touch on the press spring, the same
            // answer the send disc gives on the doc stage.
            ui.painter().add(
                crate::theme::overlay_shadow(t)
                    .as_shape(rect, egui::CornerRadius::same((CALL_DISC / 2.0) as u8)),
            );
            if *id == "accept" && !pending && crate::motion::enabled(ui.ctx()) {
                // A ringing call says so on the Accept disc:
                // one soft ring breathing out of it while the
                // call waits, gone the frame it is answered
                // or declined. Real state only; an active
                // call's discs never pulse.
                let now = ui.ctx().input(|i| i.time);
                let cycle = (now % crate::motion::CALL_RING_CYCLE_SECS)
                    / crate::motion::CALL_RING_CYCLE_SECS;
                let alpha = ((1.0 - cycle) * 110.0) as u8;
                ui.painter().circle_stroke(
                    center,
                    CALL_DISC / 2.0 + 3.0 + (cycle as f32) * 9.0,
                    egui::Stroke::new(
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), alpha),
                    ),
                );
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(
                    crate::motion::SPINNER_REPAINT_MS,
                ));
            }
            ui.painter().circle_filled(center, CALL_DISC / 2.0 - press * 1.5, bg);
            // The keyboard focus ring, in the house widget
            // idiom (1.5 px accent stroke): the click sense
            // makes the disc tab-focusable and egui turns
            // Space/Enter into a click for the focused widget,
            // so the ring is the one piece the discs had to
            // add to be keyboard reachable. It rings outside
            // the disc, on the stage's own ground, so it reads
            // on every disc fill.
            if response.has_focus() {
                ui.painter().circle_stroke(
                    center,
                    CALL_DISC / 2.0 + 3.0,
                    egui::Stroke::new(1.5, rgb(t.accent)),
                );
            }
            icons::draw(ui.painter(), *icon, center, crate::icons::SIZE_TAB, glyph, bg);
            // The accessibility label: the control's own
            // caption, so a screen reader names the disc
            // exactly as the stage would caption it.
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !pending, label));
            // The pending latch swallows the click here, at
            // the row: the discs paint dimmed while an action
            // is in flight, and every action behind them
            // (speaker, hand, invite included) waits for the
            // phase event that clears the latch.
            if !pending
                && response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(label)
                    .clicked()
            {
                clicked = Some(*id);
            }
            ui.add_space(gap);
        }
    });
    clicked
}

/// What one overlay action does, split out of the draw so
/// the stage's paint and its consequences stay separate
/// reads. The speaker arm stages its optimistic flip here
/// because it is the one action with no method of its own.
pub(crate) fn dispatch_call_action(app: &mut App, action: Option<String>) {
    match action.as_deref() {
        Some("accept") => app.accept_active_call(),
        Some("reject") => app.reject_active_call(),
        Some("end") => app.end_active_call(),
        Some("mute") => app.toggle_call_mute(),
        Some("speaker") => {
            let staged =
                app.calls.active.as_ref().map(|call| (!call.speaker, (call.muted, call.speaker)));
            if let Some((speaker, backup)) = staged {
                if app.send_backend_outcome(BackendCommand::SetCallSpeaker { speaker }) {
                    if let Some(call) = &mut app.calls.active {
                        call.speaker_queue.push(backup.1);
                        call.speaker = speaker;
                        call.note_control_send(CallControlKind::AudioSpeaker);
                    }
                }
            }
        }
        Some("video") => app.toggle_call_video(),
        Some("hand") => app.toggle_call_hand(),
        Some("invite") => {
            app.calls.invite_open = true;
            app.ensure_call_members();
        }
        Some(other) => {
            if let Some(enabled) = other.strip_prefix("approval:") {
                app.set_call_approval_enabled(enabled == "true");
            } else if let Some(jid) = other.strip_prefix("admit:") {
                app.admit_waiting_user(jid);
            } else if let Some(jid) = other.strip_prefix("deny:") {
                app.deny_waiting_user(jid);
            } else if let Some(emoji) = other.strip_prefix("react:") {
                let emoji = emoji.to_owned();
                app.send_call_reaction(&emoji);
            }
        }
        None => {}
    }
}
