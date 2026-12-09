//! The Join with a link dialog: its window and wiring, the
//! link field, the creator name resolution, and the join
//! preview the field resolves to. Split out of the parent
//! Calls module so that file stays within its size fence;
//! the parent keeps only the dialog's entry point.

use crate::theme::{rgb, SP_2, SP_SECTION};
use crate::tokens;
use core::model::Chat;
use eframe::egui::{self, RichText, Sense, Vec2};

/// The name the join preview shows for a call link's creator:
/// the resolved chat's title when the creator's JID belongs
/// to a chat (a title that is itself a raw address does not
/// count as a name), otherwise the creator's number alone
/// when the JID is a phone address whose local part is one,
/// otherwise the generic unknown label. A raw JID is never
/// the displayed name: the number fallback belongs to phone
/// addresses only, so a numeric LID or group id (an opaque
/// identifier, not a phone number) falls back to the unknown
/// label instead of displaying verbatim.
pub(crate) fn link_creator_name(chat: Option<&Chat>, creator_jid: &str) -> String {
    if let Some(chat) = chat {
        let title = chat.title.trim();
        if !title.is_empty() && !title.contains('@') {
            return title.to_owned();
        }
    }
    let (local, domain) = creator_jid.split_once('@').unwrap_or((creator_jid, ""));
    if domain == "s.whatsapp.net"
        && !local.is_empty()
        && local.bytes().all(|b| b.is_ascii_digit() || b == b'+')
    {
        return local.to_owned();
    }
    crate::i18n::t("call.unknown")
}

/// The creator side of the join preview, resolved from the
/// resolution's own data before the dialog paints.
pub(super) struct CreatorPreview {
    /// The chat the creator's JID belongs to, if any.
    pub chat: Option<Chat>,
    /// The name the preview shows (see [`link_creator_name`]).
    pub name: String,
    /// The creator chat's picture, if it has one.
    pub photo: crate::widgets::AvatarPhoto,
    /// The fallback avatar seed for a creator with no chat.
    pub seed: u8,
}

/// Resolves a preview's creator: the chat the creator JID
/// belongs to gives its name and picture; with no chat, the
/// name falls back to the creator's number.
pub(super) fn creator_preview(
    app: &mut crate::state::App,
    ctx: &egui::Context,
    facts: &crate::call_ui::LinkPreviewUi,
) -> CreatorPreview {
    let chat = app
        .chatlist
        .chats
        .iter()
        .find(|c| app.live_jid(c.id).as_deref() == Some(facts.creator_jid.as_str()))
        .cloned();
    let name = link_creator_name(chat.as_ref(), &facts.creator_jid);
    let photo = match &chat {
        Some(chat) => app.chat_avatar_state(ctx, chat),
        None => app.member_avatar_state(ctx, &facts.creator_jid, &name),
    };
    let seed = facts.creator_jid.bytes().fold(0u8, |acc, b| acc.wrapping_add(b));
    CreatorPreview { chat, name, photo, seed }
}

/// What one frame of the link field did.
pub(super) struct LinkFieldOutcome {
    /// The text changed this frame.
    pub changed: bool,
    /// The clear action was clicked.
    pub clear: bool,
    /// Enter was pressed while the field held focus.
    pub submit: bool,
}

/// Paints the join dialog's link field: a link glyph at its
/// left, the single-line text field, and a clear action at
/// its right once the field holds text.
pub(super) fn paint_link_field(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    input: &mut String,
    has_input: bool,
) -> LinkFieldOutcome {
    let mut outcome = LinkFieldOutcome { changed: false, clear: false, submit: false };
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Link,
            icon_rect.center(),
            crate::icons::SIZE_ROW,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        let response = ui.add(
            egui::TextEdit::singleline(input)
                .hint_text(crate::i18n::t("call.link_paste_hint"))
                .desired_width(f32::INFINITY),
        );
        outcome.changed = response.changed();
        if has_input
            && crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::X,
                28.0,
                &crate::i18n::t("common.close"),
                None,
            )
            .clicked()
        {
            outcome.clear = true;
        }
        outcome.submit = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    outcome
}

/// What one frame of the join preview did.
pub(super) struct LinkPreviewOutcome {
    /// The Join call action was clicked.
    pub join: bool,
    /// The Share action was clicked.
    pub share: bool,
}

/// Paints the join preview the resolved link produced: the
/// creator's picture and name, the call kind with its glyph,
/// and the waiting-room note when joining needs the host's
/// approval. Returns which preview action clicked: Join call,
/// the preview's primary action, or Share, which sends the
/// resolved link on.
pub(super) fn paint_link_preview(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    facts: &crate::call_ui::LinkPreviewUi,
    name: &str,
    chat: Option<&Chat>,
    photo: crate::widgets::AvatarPhoto,
    seed: u8,
) -> LinkPreviewOutcome {
    let mut outcome = LinkPreviewOutcome { join: false, share: false };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        match chat {
            Some(chat) => {
                crate::widgets::paint_chat_avatar_state(
                    ui.painter(),
                    rect.center(),
                    20.0,
                    chat,
                    photo,
                );
            }
            None => {
                crate::widgets::paint_person_avatar_state(
                    ui.painter(),
                    rect.center(),
                    20.0,
                    name,
                    seed,
                    photo,
                );
            }
        }
        ui.vertical(|ui| {
            ui.label(
                RichText::new(name)
                    .font(crate::theme::semibold(tokens::rich::ROW_SIZE))
                    .color(rgb(t.text_primary)),
            );
            ui.horizontal(|ui| {
                let (kind_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                crate::icons::draw(
                    ui.painter(),
                    if facts.video {
                        crate::icons::Icon::Videocam
                    } else {
                        crate::icons::Icon::Phone
                    },
                    kind_rect.center(),
                    crate::icons::SIZE_ROW,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel),
                );
                ui.label(
                    RichText::new(crate::i18n::t(if facts.video {
                        "call.link_kind_video"
                    } else {
                        "call.link_kind_audio"
                    }))
                    .size(tokens::TEXT_CAPTION)
                    .color(rgb(t.text_secondary)),
                );
            });
        });
    });
    if facts.waiting_room {
        ui.add_space(crate::theme::SP_2);
        ui.label(
            RichText::new(crate::i18n::t("call.link_waiting_note"))
                .size(tokens::TEXT_CAPTION)
                .color(rgb(t.text_secondary)),
        );
    }
    ui.add_space(crate::theme::SP_SECTION);
    // The preview's actions ride the standard dialog action
    // row: Share at the left, the primary Join call anchored
    // at the right edge, the placement the confirm shell gives
    // its primary (owner triage on a single primary
    // button follows the standard UI treatment, right side;
    // Share is the quiet second action beside it).
    ui.horizontal(|ui| {
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("call.share_link"),
            crate::widgets::Btn::Quiet,
        )
        .clicked()
        {
            outcome.share = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("call.join_call"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
                outcome.join = true;
            }
        });
    });
    outcome
}

/// The dialog's title row: the title at the dialog step and
/// the shared icon close at the right edge. Returns true
/// when the close action clicked.
fn paint_dialog_title(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        crate::widgets::dialog_title(ui, &crate::i18n::t("call.join_link"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::X,
                28.0,
                &crate::i18n::t("common.close"),
                None,
            )
            .clicked()
            {
                close = true;
            }
        });
    });
    close
}

/// Paints the join preview for the resolved link, if the
/// field still holds it, and reports which action clicked:
/// the join (URL + kind) or the share (URL). Nothing paints
/// before a resolution, so the entry state stays a field.
fn join_preview_outcome(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    facts: Option<&crate::call_ui::LinkPreviewUi>,
    creator: Option<&CreatorPreview>,
) -> (Option<(String, bool)>, Option<String>) {
    let Some(facts) = facts else { return (None, None) };
    let Some(creator) = creator else { return (None, None) };
    ui.add_space(SP_SECTION);
    let outcome = paint_link_preview(
        ui,
        t,
        facts,
        &creator.name,
        creator.chat.as_ref(),
        creator.photo,
        creator.seed,
    );
    let join = outcome.join.then_some((facts.url.clone(), facts.video));
    let share = outcome.share.then_some(facts.url.clone());
    (join, share)
}

/// The Join with a link dialog: one link field that resolves
/// in place (paste or Enter) to the join preview below it,
/// with the resolution failure standing inline under the
/// field. The window sizes to its content in both states:
/// the entry state is the title, the field and at most one
/// status line; the preview state adds the preview card and
/// the Share and Join call actions. Each state rides its own
/// window id so the auto sizing never inherits the other
/// state's size.
pub(super) fn draw_link_join_dialog(app: &mut crate::state::App, ctx: &egui::Context) {
    let t = app.shell.tokens;
    let mut close = false;
    let mut resolve = false;
    let mut clear = false;
    let mut join: Option<(String, bool)> = None;
    let mut share: Option<String> = None;
    // The preview counts only while the field still holds
    // the link it was resolved for (the typed text or the
    // preview's canonical URL).
    let trimmed = app.calls.link_input.trim().to_owned();
    let preview_state = app.calls.link_preview.clone().filter(|facts| {
        !app.calls.link_attempt.is_empty()
            && (trimmed == app.calls.link_attempt || trimmed == facts.url)
    });
    let creator = preview_state.as_ref().map(|facts| creator_preview(app, ctx, facts));
    let busy = app.calls.link_busy;
    let error_state = app.calls.link_error.clone();
    let has_input = !trimmed.is_empty();
    // A paste lands in the field this frame: the pasted
    // link resolves at once, no button press in between.
    let pasted = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
    close |= crate::widgets::dialog_dismissed(ctx, "call_link_join", t);
    egui::Window::new(crate::i18n::t("call.join_link"))
        .id(egui::Id::unique(if preview_state.is_some() {
            "call_link_join_preview"
        } else {
            "call_link_join_entry"
        }))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .auto_sized()
        .frame(crate::widgets::dialog_frame(t))
        .show(ctx, |ui| {
            ui.set_width(crate::widgets::dialog_content_width(ctx));
            if paint_dialog_title(ui, t) {
                close = true;
            }
            ui.add_space(SP_2);
            let field = paint_link_field(ui, t, &mut app.calls.link_input, has_input);
            if field.clear {
                clear = true;
            }
            if field.changed {
                // Editing retires the previous attempt's
                // outcome: a preview or error for a link
                // the field no longer holds must not stay
                // on screen under the new text.
                let now = app.calls.link_input.trim().to_owned();
                if now != app.calls.link_attempt {
                    app.calls.link_preview = None;
                    app.calls.link_error = None;
                }
            }
            // The paste decision reads the field's
            // post-paint text, not the pre-paint snapshot:
            // a paste into the empty field only becomes
            // visible once the field has painted, and the
            // Paste event exists for this frame alone.
            let has_input_now = !app.calls.link_input.trim().is_empty();
            if pasted && has_input_now && !busy {
                resolve = true;
            }
            if field.submit {
                if let Some(facts) = &preview_state {
                    join = Some((facts.url.clone(), facts.video));
                } else if !busy {
                    resolve = true;
                }
            }
            if busy {
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("call.link_resolving"))
                        .size(tokens::TEXT_CAPTION)
                        .color(rgb(t.text_secondary)),
                );
            }
            if let Some(error) = &error_state {
                ui.add_space(SP_2);
                ui.label(RichText::new(error).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
            }
            let (preview_join, preview_share) =
                join_preview_outcome(ui, t, preview_state.as_ref(), creator.as_ref());
            if preview_join.is_some() {
                join = preview_join;
            }
            if preview_share.is_some() {
                share = preview_share;
            }
        });
    finish_link_join_dialog(app, close, clear, resolve, join, share);
}

/// Applies one frame's dialog outcomes: clear the field,
/// dispatch a resolution, join through the resolved link,
/// share it through the send picker, or close. Every exit
/// clears the attempt state, so a reopened dialog starts
/// from its entry state.
fn finish_link_join_dialog(
    app: &mut crate::state::App,
    close: bool,
    clear: bool,
    resolve: bool,
    join: Option<(String, bool)>,
    share: Option<String>,
) {
    if clear {
        app.calls.link_input.clear();
        app.calls.link_preview = None;
        app.calls.link_error = None;
        app.calls.link_attempt.clear();
    }
    if resolve {
        app.start_call_link_preview();
    }
    if let Some((url, video)) = join {
        app.calls.link_join_open = false;
        app.calls.link_preview = None;
        app.calls.link_error = None;
        app.calls.link_attempt.clear();
        app.join_call_link(&url, video);
    }
    if let Some(url) = share {
        // Share hands the resolved link to the send picker;
        // the join dialog closes, but the preview state stays,
        // so closing the picker without sending returns to it.
        app.calls.link_send_url = url;
        app.calls.link_send_open = true;
        app.calls.link_send_from_join = true;
        app.calls.link_join_open = false;
    }
    if close {
        app.calls.link_join_open = false;
        app.calls.link_preview = None;
        app.calls.link_error = None;
        app.calls.link_attempt.clear();
    }
}
