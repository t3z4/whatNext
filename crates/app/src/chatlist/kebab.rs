//! The chat-list header kebab: the native list menu, in
//! the native order, every row with its glyph. Split out
//! of chatlist/mod.rs, which sits at its size fence; the
//! draw returns the pick and the caller performs it (the
//! popup closure cannot reach the app while it draws).

use super::*;

/// What the list kebab's open menu was picked for;
/// `None` while it is closed or dismissed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum KebabPick {
    None,
    NewGroup,
    Starred,
    SelectChats,
    Labels,
    LogOut,
}

/// Draws the kebab button and its popup menu. The
/// destinations the menu used to carry keep their own
/// native entries elsewhere: Locked and Labels are list
/// rows above the chats, Settings is the rail's gear.
/// The native personal rows are New group, Starred
/// messages, Select chats and Log out (App lock left
/// with the local-code lock, RIF-102; Mark all as read
/// was an invented composite, RIF-85). Select chats
/// enters the chat-list multi-select mode (select.rs).
/// A business account's native menu carries extra rows
/// above and between these (Business tools, Advertise,
/// Business broadcast, Catalog, Orders, Quick replies,
/// Select chats). None of them has a destination in the
/// app today, so none is drawn: a row that opens
/// nothing is worse than its absence. The one business
/// row with a real destination is Labels, drawn in its
/// native slot (after Starred) only while the account
/// is known to be a business account; until the
/// own-profile answer lands the menu is the personal
/// one, so a business row never shows on a guess.
pub(crate) fn list_kebab(ui: &mut egui::Ui, t: Tokens, is_business: bool) -> KebabPick {
    let mut pick = KebabPick::None;
    let kebab = crate::widgets::panel_kebab(ui, t, &crate::i18n::t("conversation.more_options"));
    crate::widgets::stock_menu_popup(
        &kebab,
        t,
        Some(crate::tokens::chatlist::KEBAB_MENU_WIDTH),
        crate::widgets::StockMenuFrame::Menu,
        |ui| {
            let p = list_kebab_menu(ui, t, is_business);
            if p != KebabPick::None {
                pick = p;
                ui.close();
            }
        },
    );
    pick
}

/// The kebab menu's rows, shared by the popup above and
/// the --list-menu QA staging, which draws the same body
/// in an area so the screenshot rig can capture the
/// surface (the rig cannot click the kebab). Returns the
/// row picked this frame, if any; closing the surface
/// stays the caller's job.
pub(crate) fn list_kebab_menu(ui: &mut egui::Ui, t: Tokens, is_business: bool) -> KebabPick {
    let mut pick = KebabPick::None;
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::GroupAdd),
        &crate::i18n::t("chats.new_group"),
        None,
    )
    .clicked()
    {
        pick = KebabPick::NewGroup;
    }
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::Star),
        &crate::i18n::t("profile.starred_messages"),
        None,
    )
    .clicked()
    {
        pick = KebabPick::Starred;
    }
    if is_business
        && crate::widgets::menu_item_icon(
            ui,
            t,
            Some(crate::icons::Icon::Label),
            &crate::i18n::t("nav.labels"),
            None,
        )
        .clicked()
    {
        pick = KebabPick::Labels;
    }
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::CheckCircle),
        &crate::i18n::t("chats.select_chats"),
        None,
    )
    .clicked()
    {
        pick = KebabPick::SelectChats;
    }
    // The separator above the account group, where
    // the native menu breaks before Log out.
    ui.add_space(SP_HALF);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0_f32, rgb(t.border)));
    ui.add_space(SP_HALF);
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::LogOut),
        &crate::i18n::t("account.log_out"),
        None,
    )
    .clicked()
    {
        pick = KebabPick::LogOut;
    }
    pick
}
