//! The forward picker's target list, chips, and send button
//! (split from pickers.rs).

use super::super::*;

/// WhatsApp's per-forward cap: one forwarded message goes
/// to at most five chats at once.
pub(crate) const FORWARD_MAX_TARGETS: usize = 5;

/// Whether one forward target matches the picker's search:
/// a case-insensitive substring of the chat title, with an
/// empty query matching every target. Pure, so the filter is
/// testable without a UI.
pub(super) fn forward_target_matches(title: &str, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    title.to_lowercase().contains(&query.to_lowercase())
}

/// Toggles one chat id in the forward picker's pick list, in
/// pick order. Returns false when the pick would pass the
/// five-chat cap, leaving the list untouched; the caller
/// reports the refusal. Pure, so the cap is testable without
/// a UI.
pub(super) fn toggle_forward_target(targets: &mut Vec<u64>, id: u64) -> bool {
    if let Some(pos) = targets.iter().position(|t| *t == id) {
        targets.remove(pos);
        true
    } else if targets.len() >= FORWARD_MAX_TARGETS {
        false
    } else {
        targets.push(id);
        true
    }
}

/// One picked chat's chip on the forward picker: the chat's
/// photo (or initials avatar), the name, and a trailing x,
/// on a pill. Returns true when the x is clicked (the pick
/// is removed). The new-group participant picker's chip,
/// repainted for a chat instead of a contact.
pub(super) fn forward_target_chip(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    title: &str,
    seed: u8,
    group: bool,
    photo: crate::widgets::AvatarPhoto,
) -> bool {
    let mut remove = false;
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(tokens::rich::CHIP_RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                crate::widgets::paint_avatar_state(
                    ui.painter(),
                    rect.center(),
                    12.0,
                    title,
                    group,
                    seed,
                    photo,
                );
                // Long names truncate in the chip; the full
                // name stays on hover and in the label below.
                ui.scope(|ui| {
                    ui.set_max_width(180.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .size(tokens::rich::BODY_SIZE)
                                .color(rgb(t.text_primary)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(title);
                });
                // 24 pt hit target, the WCAG 2.5.8 AA floor.
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                if resp.has_focus() {
                    ui.painter().circle_stroke(
                        rect.center(),
                        11.25,
                        egui::Stroke::new(1.5_f32, rgb(t.accent)),
                    );
                }
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::X,
                    rect.center(),
                    crate::icons::SIZE_BADGE,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
                let remove_label = crate::i18n::tf("common.remove_named", "name", title);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, remove_label.clone())
                });
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(remove_label)
                    .clicked()
                {
                    remove = true;
                }
            });
        });
    remove
}

/// The forward picker's round green send button: the
/// native forward affordance, a 48 px accent disc with a
/// light send glyph, at the dialog's bottom right. Returns
/// true when clicked. The new-group flow's action button,
/// with the send glyph instead of the next check.
pub(super) fn forward_send_button(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::click());
    ui.painter().circle_filled(rect.center(), 24.0, rgb(t.accent));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Send,
        rect.center(),
        // Derived scale: half the 48 px hit box, the FAB's
        // own proportion.
        24.0,
        rgb(t.on_accent()),
        rgb(t.accent),
    );
    let send_label = crate::i18n::t("common.send");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, send_label.clone()));
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            23.25,
            egui::Stroke::new(1.5_f32, rgb(t.on_accent())),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One forward target row: the avatar slot is part of the
/// row itself, covered by its wash and click, with the
/// accent check disc on a picked row and nothing at all on
/// an unpicked one. Returns true when clicked (a click
/// toggles the pick; nothing forwards here).
#[allow(clippy::too_many_arguments)]
pub(super) fn forward_target_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    id: u64,
    title: &str,
    seed: u8,
    group: bool,
    photo: crate::widgets::AvatarPhoto,
    selected: bool,
) -> bool {
    let row = crate::widgets::list_row(
        ui,
        t,
        ("forward_target", id),
        36.0,
        selected,
        egui::Sense::click(),
    );
    let center = egui::pos2(row.rect.left() + 13.0, row.rect.center().y);
    // A chat with a resolved photo wears it, clipped to
    // the disc the same way the chat list's photo branch
    // paints it. The rest keep the same no-photo avatar the
    // chat list paints for this chat (the initial in the
    // identity's tint pair, the group tile for groups).
    crate::widgets::paint_avatar_state(ui.painter(), center, 13.0, title, group, seed, photo);
    // The title stops short of the check disc's zone at
    // the right edge, so a long name never runs under it.
    ui.painter().text(
        egui::pos2(row.rect.left() + 36.0, row.rect.center().y),
        egui::Align2::LEFT_CENTER,
        crate::widgets::ellipsize(
            ui,
            title,
            crate::theme::medium(tokens::TEXT_CAPTION),
            (row.rect.right() - 52.0 - (row.rect.left() + 36.0)).max(0.0),
        ),
        crate::theme::medium(tokens::TEXT_CAPTION),
        rgb(t.text_primary),
    );
    // WhatsApp paints the accent disc with its check on a
    // picked row and nothing at all on an unpicked one.
    if selected {
        let disc = egui::pos2(row.rect.right() - 26.0, row.rect.center().y);
        ui.painter().circle_filled(disc, 11.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            disc,
            crate::icons::SIZE_ROW,
            rgb(t.on_accent()),
            rgb(t.accent),
        );
    }
    let row_label = title.to_owned();
    row.response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, row_label.clone())
    });
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The forward picker's list height: the scroll area's
/// viewport, sized to its content up to the 320 pt cap, so
/// the dialog shows eight rows when the roster is long and
/// stays compact when it is short. The Area sizes itself
/// to its content, so without this fixed allocation the
/// viewport collapses to whatever height the area happens
/// to converge on (about four rows in an 800 px window).
/// The pitch is the row height (36) plus the layout's row
/// gap, measured at 38.7 in the headless harness; the
/// section header and the empty state are one spaced label
/// each (SP_2 + a 13 pt line + SP_1).
pub(super) fn forward_target_list_height(shown: usize, searching: bool) -> f32 {
    const ROW_PITCH: f32 = 39.0;
    const LABEL_BLOCK: f32 = SP_2 + 17.0 + SP_1;
    if shown == 0 {
        return LABEL_BLOCK;
    }
    let header = if searching { 0.0 } else { LABEL_BLOCK };
    (header + shown as f32 * ROW_PITCH).min(320.0)
}

/// The forward picker's target list: the scroll area with
/// the Recent chats section over the unfiltered list (a
/// search shows its matches flat, with no section to
/// name), or the no-match line when the filter is empty.
/// Returns the toggled target, if a row was clicked.
pub(super) fn forward_target_list(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    shown: &[&(u64, String, u8, bool, crate::widgets::AvatarPhoto)],
    picked: &[u64],
    searching: bool,
) -> Option<u64> {
    let mut toggled = None;
    crate::widgets::show_scroll_area(
        ui,
        "forward_targets",
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]),
        |ui| {
            if shown.is_empty() {
                ui.add_space(SP_2);
                crate::empty_states::inline(
                    ui,
                    t,
                    crate::empty_states::Pictogram::Media,
                    &crate::i18n::t("chats.no_match"),
                );
                ui.add_space(SP_1);
                return;
            }
            if !searching {
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("forward.recent_chats"))
                        .size(tokens::rich::BODY_SIZE)
                        .color(rgb(t.text_secondary)),
                );
                ui.add_space(SP_1);
            }
            for target in shown {
                let id = target.0;
                if forward_target_row(
                    ui,
                    t,
                    id,
                    &target.1,
                    target.2,
                    target.3,
                    target.4,
                    picked.contains(&id),
                ) {
                    toggled = Some(id);
                }
            }
        },
    );
    toggled
}

/// The forward picker's picked-chips strip: one removable
/// chip per picked chat, above the target list. Returns the
/// removed target, if a chip's x was clicked.
pub(super) fn forward_picked_chips(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    picked_rows: &[(u64, String, u8, bool, crate::widgets::AvatarPhoto)],
) -> Option<u64> {
    let mut remove = None;
    ui.add_space(SP_2);
    ui.horizontal_wrapped(|ui| {
        for target in picked_rows {
            if forward_target_chip(ui, t, &target.1, target.2, target.3, target.4) {
                remove = Some(target.0);
            }
        }
    });
    remove
}
