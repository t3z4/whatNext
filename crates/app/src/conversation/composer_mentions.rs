//! The composer's fragment choosers' shared caret helpers and
//! the mention chooser: the participant popup that opens over
//! the composer while the draft's caret sits inside an `@`
//! fragment in a group chat. Split out of `composer` under the
//! module fences (the composer file is at its legacy ceiling);
//! the quick-reply chooser still draws in `composer` but reads
//! its caret state through the helpers that live here now.

use super::*;

/// Temp-data key for the composer caret (a character index),
/// written by the field's draw and read by the fragment
/// choosers and their Enter gates.
pub(crate) fn qr_caret_id() -> egui::Id {
    egui::Id::unique("qr_caret")
}

/// Temp-data key for the draft text the quick-reply chooser
/// was dismissed for (Escape): the chooser stays down for
/// exactly that draft and reopens when the draft changes.
pub(crate) fn qr_dismissed_id() -> egui::Id {
    egui::Id::unique("qr_dismissed_draft")
}

/// Temp-data key for the quick-reply chooser's keyboard
/// selection: the prefix it belongs to and the selected row
/// index.
pub(crate) fn qr_selected_id() -> egui::Id {
    egui::Id::unique("qr_selected")
}

/// Temp-data key for a caret placement a chooser pick asks
/// the next draw to apply to the field.
pub(crate) fn qr_pending_cursor_id() -> egui::Id {
    egui::Id::unique("qr_pending_cursor")
}

/// Temp-data key for the draft text the mention chooser was
/// dismissed for (Escape): same discipline as the quick-reply
/// chooser's dismissal, its own key so the two choosers never
/// dismiss each other.
fn mention_dismissed_id() -> egui::Id {
    egui::Id::unique("mention_dismissed_draft")
}

/// Temp-data key for the mention chooser's keyboard
/// selection: the prefix it belongs to and the selected row
/// index.
fn mention_selected_id() -> egui::Id {
    egui::Id::unique("mention_selected")
}

/// The draft up to the caret, the text the fragment choosers
/// read their fragment from: a fragment the caret has moved
/// past is finished, and text after the caret never opens or
/// extends one. Without a known caret the whole draft counts.
pub(crate) fn draft_prefix_at_caret(draft: &str, caret_chars: Option<usize>) -> &str {
    match caret_chars {
        Some(n) => {
            let byte = draft.char_indices().nth(n).map(|(b, _)| b).unwrap_or(draft.len());
            &draft[..byte]
        }
        None => draft,
    }
}

/// One mention chooser row: the participant's avatar disc,
/// their display name and, under it, the number the roster
/// shows for them. The keyboard selection wears the spring
/// seat in the panel-alt step, the same resting highlight the
/// quick-reply rows use. Returns the row's response, so the
/// caller can scroll the keyboard selection into view.
fn mention_row(
    ui: &mut egui::Ui,
    t: Tokens,
    row: &crate::state::MemberRow,
    photo: crate::widgets::AvatarPhoto,
    selected: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::click());
    // The seat springs between rows as the keyboard selection
    // moves (and the hover wash rides the same springs), so
    // arrowing through the roster reads as one highlight
    // travelling, not a flat fill teleporting. The row used
    // to paint the selected fill statically and ignore hover
    // entirely, so the mouse and the keyboard disagreed about
    // which row was live.
    let seat = crate::anim::selection_factor(ui, ("mention_seat", &row.address), selected);
    let hov = crate::anim::hover_factor(ui, ("mention_hover", &row.address), resp.hovered());
    let wash = seat.clamp(0.0, 1.0).max(hov * 0.55);
    if wash > 0.001 {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(t.radius.micro),
            rgb(core::theme::mix(t.bg_panel, t.bg_panel_alt, wash)),
        );
    }
    let center = egui::pos2(rect.left() + 27.0, rect.center().y);
    let seed = (row.label.bytes().map(u32::from).sum::<u32>() % 8) as u8;
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        center,
        18.0 + seat.clamp(0.0, 1.0),
        &row.label,
        seed,
        photo,
    );
    // Truncate by measured width, not character count: a
    // wide-glyph name at the old 42-character cap painted
    // past the popup edge on a narrow window.
    let text_budget = (rect.width() - 54.0 - 12.0).max(0.0);
    let name = crate::widgets::ellipsize(
        ui,
        &row.label,
        crate::theme::medium(crate::theme::TEXT_BODY),
        text_budget,
    );
    let name_y = if row.detail.is_some() {
        rect.top() + 8.0
    } else {
        rect.center().y - crate::theme::TEXT_BODY / 2.0
    };
    ui.painter().text(
        egui::pos2(rect.left() + 54.0, name_y),
        egui::Align2::LEFT_TOP,
        &name,
        crate::theme::medium(crate::theme::TEXT_BODY),
        rgb(t.text_primary),
    );
    if let Some(detail) = &row.detail {
        let detail = crate::widgets::ellipsize(
            ui,
            detail,
            egui::FontId::proportional(crate::theme::TEXT_LABEL),
            text_budget,
        );
        ui.painter().text(
            egui::pos2(rect.left() + 54.0, rect.top() + 29.0),
            egui::Align2::LEFT_TOP,
            &detail,
            egui::FontId::proportional(crate::theme::TEXT_LABEL),
            rgb(t.text_secondary),
        );
    }
    let row_label = match &row.detail {
        Some(detail) if !detail.is_empty() => format!("{}, {}", row.label, detail),
        _ => row.label.clone(),
    };
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, row_label.clone())
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The mention chooser's open state for the current draft
/// and caret: the caret prefix, the byte index of the `@`
/// that opened the fragment, and the roster rows the
/// fragment matches. `None` whenever the chooser must stay
/// down: no live session, the open chat is not a group (a
/// DM has nobody to mention, like native), a comment is
/// armed (a comment send carries no mentions), a message
/// edit is in flight, media is staged (the field edits its
/// caption), the group roster has not landed, the caret is
/// not inside a fragment, the chooser was dismissed for
/// this exact draft, or nothing matches. Pure reads, so the
/// Enter gate at the top of the composer draw and the
/// chooser draw at its end always agree.
fn mention_chooser_state(
    app: &App,
    ctx: &egui::Context,
) -> Option<(String, usize, Vec<crate::state::MemberRow>)> {
    if app.session.live.is_none()
        || app.conversation.composer.comment_to.is_some()
        || app.conversation.composer.editing_id.is_some()
        || !app.conversation.composer.staged.is_empty()
    {
        return None;
    }
    let chat = app.chatlist.chats.iter().find(|c| c.id == app.chatlist.selected_chat)?;
    if chat.kind != core::model::ChatKind::Group {
        return None;
    }
    let members = app.panels.groups.live_members.get(&app.chatlist.selected_chat)?;
    if members.is_empty() {
        return None;
    }
    if ctx.data(|d| d.get_temp::<String>(mention_dismissed_id())).as_deref()
        == Some(app.conversation.composer.draft.as_str())
    {
        return None;
    }
    let caret = ctx.data(|d| d.get_temp::<Option<usize>>(qr_caret_id())).flatten();
    let prefix = draft_prefix_at_caret(&app.conversation.composer.draft, caret);
    let (at, fragment) = crate::live::mention_fragment(prefix)?;
    let matches = crate::live::mention_matches(members, fragment, &app.own_jids());
    if matches.is_empty() {
        return None;
    }
    Some((prefix.to_owned(), at, matches))
}

/// The mention chooser's keyboard gate, decided from the
/// draft and caret the previous frame left, mirroring the
/// quick-reply gate: while the chooser is open, Enter
/// belongs to it, so the field must not turn the keystroke
/// into a newline and the send path must not read it as a
/// send.
pub(crate) fn mention_gate_open(app: &App, ctx: &egui::Context) -> bool {
    mention_chooser_state(app, ctx).is_some()
}

/// Draws the mention chooser above the composer when its
/// state is open, and applies a pick: the `@fragment` under
/// the caret becomes the participant's `@<user>` span plus a
/// space, the pick is recorded on the composer for the send
/// path, and the caret placement rides through temp data to
/// the next draw, the same choreography as the quick-reply
/// chooser in `composer`.
pub(crate) fn draw_mention_chooser(
    app: &mut App,
    ui: &mut egui::Ui,
    full_rect: egui::Rect,
    t: Tokens,
    fmargin: f32,
) {
    if app.media.recorder.is_some() {
        return;
    }
    let Some((prefix, at, matches)) = mention_chooser_state(app, ui.ctx()) else {
        // Reset the entrance phase while closed, so the next
        // fragment morphs the chooser in instead of inheriting
        // the settled run of the last one.
        let _ = crate::anim::popup_phase(ui.ctx(), "mention_popup", false);
        return;
    };
    let photos: Vec<crate::widgets::AvatarPhoto> = matches
        .iter()
        .map(|row| app.member_avatar_state(ui.ctx(), &row.address, &row.label))
        .collect();
    let mut selected = {
        let stored = ui.ctx().data(|d| d.get_temp::<(String, usize)>(mention_selected_id()));
        match stored {
            Some((key, idx)) if key == prefix => idx.min(matches.len() - 1),
            _ => 0,
        }
    };
    let (up, down, enter, escape) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::Enter) && !i.modifiers.shift,
            i.key_pressed(egui::Key::Escape),
        )
    });
    if escape {
        // Escape dismisses the chooser for this exact
        // draft; typing on (which changes the draft)
        // reopens it for the new fragment.
        let draft = app.conversation.composer.draft.clone();
        ui.ctx().data_mut(|d| d.insert_temp(mention_dismissed_id(), draft));
        return;
    }
    let arrowed = up || down;
    if down {
        selected = (selected + 1) % matches.len();
    }
    if up {
        selected = (selected + matches.len() - 1) % matches.len();
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(mention_selected_id(), (prefix.clone(), selected));
    });
    let mut picked: Option<crate::state::MemberRow> =
        if enter { Some(matches[selected].clone()) } else { None };
    // Same stale-width seed as the composer float and the
    // quick-reply popup: the popup's width is dictated
    // from the panel rect.
    super::seed_area_width(
        ui.ctx(),
        egui::Id::unique("mention_popup"),
        egui::Order::Foreground,
        super::composer_popup_width(full_rect.width(), fmargin) + 24.0,
    );
    // The shared menu entrance (fade, rise, scale from the
    // composer's edge): the chooser used to pop in at full
    // opacity the frame the fragment matched.
    let Some(phase) = crate::anim::popup_phase(ui.ctx(), "mention_popup", true) else {
        return;
    };
    let anchor = egui::Pos2::new(
        full_rect.left() + fmargin,
        full_rect.bottom() - COMPOSER_LIFT - app.conversation.composer.stack_h - 8.0,
    );
    egui::Area::new(egui::Id::unique("mention_popup"))
        .fixed_pos(anchor)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            if phase < 0.999 {
                ui.set_opacity(phase);
            }
            crate::theme::popup_frame(t).show(ui, |ui| {
                ui.set_width(super::composer_popup_width(full_rect.width(), fmargin));
                // Six rows stand, the rest scroll: a bare `@`
                // in a large group matched eight rows and the
                // popup grew past the conversation's top on a
                // short window, taking the first rows (and
                // the keyboard selection) off screen.
                let _ = crate::widgets::show_scroll_area(
                    ui,
                    "mention_rows",
                    egui::ScrollArea::vertical().max_height(52.0 * 6.0),
                    |ui| {
                        for (idx, row) in matches.iter().enumerate() {
                            let resp = mention_row(ui, t, row, photos[idx], idx == selected);
                            if arrowed && idx == selected {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            if resp.clicked() {
                                picked = Some(row.clone());
                            }
                        }
                    },
                );
            });
        });
    crate::anim::menu_transform(ui.ctx(), egui::Id::unique("mention_popup"), anchor, phase);
    if let Some(row) = picked {
        // Replace only the fragment: the text before the
        // `@` and after the caret stays, the participant's
        // span lands where the fragment was with a space
        // behind it, and the draft stays unsent for
        // editing. The pick is recorded (one entry per
        // participant) for the send path's mention set.
        let span = crate::live::mention_span_for(&row.address);
        let caret_byte = prefix.len();
        let before = app.conversation.composer.draft[..at].to_owned();
        let after = app.conversation.composer.draft[caret_byte..].to_owned();
        let inserted = format!("{span} ");
        let new_caret = before.chars().count() + inserted.chars().count();
        app.conversation.composer.draft = format!("{before}{inserted}{after}");
        app.conversation.composer.mentions.retain(|p| p.jid != row.address);
        app.conversation
            .composer
            .mentions
            .push(crate::state::MentionPick { jid: row.address.clone(), span });
        ui.ctx().data_mut(|d| d.insert_temp(qr_pending_cursor_id(), new_caret));
        let _ = app.persist_settings();
    }
}

/// Clears the composer's draft and the mention picks that
/// belong to it: the picks are spans of the draft, so every
/// path that clears the text (a send, a cancelled edit)
/// clears them with it instead of leaking one chat's picks
/// into the next send.
pub(crate) fn clear_composer_draft(app: &mut App) {
    app.conversation.composer.draft.clear();
    app.conversation.composer.mentions.clear();
}

/// The composer send's live path: the mention set the
/// draft's picks still stand for (see
/// `crate::live::mention_send_set`) rides the send, so only
/// spans the user actually picked, and did not edit away,
/// attach as mentions.
pub(crate) fn send_live_text_from_composer(
    app: &mut App,
    body: &str,
    quoted: Option<backend::QuotedRef>,
) {
    let mentions = crate::live::mention_send_set(body, &app.conversation.composer.mentions);
    app.send_live_text(body, quoted, &mentions);
}

#[cfg(test)]
mod tests {
    use super::super::composer_popup_width;

    #[test]
    fn composer_popup_width_yields_to_a_scaled_pane() {
        // Desktop pane: the reserved send slot comes off.
        assert_eq!(composer_popup_width(800.0, 44.0), 622.0);
        // Narrow pane: the 200 pt floor stands while it fits.
        assert_eq!(composer_popup_width(320.0, 10.0), 210.0);
        // A raised render scale leaves 213 pt of pane: the
        // floor yields so popup plus frame stays inside the
        // side margins instead of painting past the edge.
        let w = composer_popup_width(213.0, 10.0);
        assert_eq!(w, 169.0);
        assert!(10.0 + w + 24.0 <= 213.0 - 10.0);
        assert_eq!(composer_popup_width(30.0, 10.0), 0.0);
    }
}
