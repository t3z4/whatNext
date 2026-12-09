//! The message context menu's reaction strip and Reply
//! row. The strip sits at the menu's top, the native
//! anatomy: the six quick reactions plus the expand
//! affordance that opens the anchored picker on its full
//! emoji grid. Both paths run through the same reaction
//! machinery the picker itself uses (`apply_reaction` for
//! a pick, `open_reaction_picker` for the expand), never a
//! fork of it. The Reply row returns whether it was
//! clicked (the menu then closes); arming the reply clears
//! the comment target, so a later submit can never act on
//! a stale target left armed behind it.

use super::*;

use core::theme::Tokens;

/// What a press on the reaction strip asks the menu to do
/// next: apply the picked reaction, or hand over to the
/// anchored picker's expanded grid. Either way the menu
/// itself closes.
pub(crate) enum StripPick {
    React(String),
    Expand,
}

/// The quick-reaction strip at the menu's top: the shared
/// quick set as glyph cells (the picker's own cell, hover
/// wash and press dip included), then the expand
/// affordance. A pick applies through the caller's
/// `apply_reaction`, exactly like a pick in the anchored
/// pill; the strip paints no row of its own and carries no
/// close button, the menu dismisses around it.
pub(crate) fn reaction_strip(ui: &mut egui::Ui, t: Tokens) -> Option<StripPick> {
    let mut pick = None;
    ui.horizontal(|ui| {
        // Tight strip spacing: six 30 pt cells plus the
        // expand disc must stay inside the native menu width
        // family, which the grid's 33 pt pitch broke.
        ui.spacing_mut().item_spacing.x = 4.0;
        for emoji in QUICK_REACTIONS {
            if super::super::picker_cells::glyph_button(
                ui,
                t,
                emoji,
                19.0,
                30.0,
                false,
                ("reaction_strip", emoji),
            )
            .clicked()
            {
                pick = Some(StripPick::React(emoji.to_owned()));
            }
        }
        if crate::widgets::icon_button(
            ui,
            t,
            crate::icons::Icon::Plus,
            26.0,
            &crate::i18n::t("menu.react_more"),
            None,
        )
        .clicked()
        {
            pick = Some(StripPick::Expand);
        }
    });
    pick
}

/// The Reply row: arms the quote for the next send.
pub(crate) fn reply_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    msg: &Message,
    in_channel: bool,
) -> bool {
    if !in_channel
        && msg.kind != MessageKind::Unavailable
        && crate::widgets::menu_item_text(ui, t, &crate::i18n::t("menu.reply")).clicked()
    {
        app.conversation.composer.reply_to = Some((
            msg.id,
            msg.sender.clone().unwrap_or_else(|| crate::i18n::t("viewer.you")),
            crate::widgets::truncate_chars(&msg.body, 80),
        ));
        app.conversation.composer.comment_to = None;
        return true;
    }
    false
}
