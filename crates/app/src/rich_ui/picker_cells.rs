//! The media picker's cells and chrome rows: the tab row,
//! the skin-tone selector, the category rail, and the glyph
//! cells they and the grids share. Split from `pickers`
//! under the module fences; the picker panes stay there.

use super::*;

/// The icon for one picker tab, by tab id: the
/// picker strip owns the tab icons, so the feature tabs
/// only contribute an id and a label (the icon lives here
/// rather than on `PickerTab`, whose file sits exactly at
/// its legacy ceiling). Unknown ids fall back to the emoji
/// tab's smile.
pub(super) fn picker_tab_icon(tab_id: &str) -> crate::icons::Icon {
    match tab_id {
        "stickers" => crate::icons::Icon::Sticker,
        _ => crate::icons::Icon::Smile,
    }
}

/// The one tab row for the whole picker, along the bottom
/// for every tab: icon tabs, no close button .
/// Emoji (always present) plus the feature-owned tabs
/// declare their own tab icon; the active tab wears the
/// spring seat (an accent-tinted disc that morphs between
/// tabs) with its glyph in the accent, the rest in the
/// secondary text colour.
/// Dismissal is the composer emoji button toggle, a
/// primary click outside the panel, or Escape (see
/// draw_picker).
pub(super) fn picker_tab_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    active: &str,
) {
    ui.horizontal(|ui| {
        let tab_size = crate::tokens::pickers::TAB_BUTTON_SIZE;
        if picker_tab_button(
            ui,
            t,
            crate::icons::Icon::Smile,
            tab_size,
            &crate::i18n::t("emoji.tab"),
            active == "emoji",
        ) {
            app.conversation.picker.tab = "emoji".to_owned();
        }
        for tab in App::picker_tabs() {
            if picker_tab_button(
                ui,
                t,
                picker_tab_icon(&tab.tab_id),
                tab_size,
                &tab.label,
                active == tab.tab_id,
            ) {
                app.conversation.picker.tab = tab.tab_id.clone();
            }
        }
    });
}

/// Skin-tone selector: the raised hand in the default
/// presentation and each Fitzpatrick tone; the pick
/// applies to hands and people as they insert.
pub(super) fn picker_skin_tone_row(app: &mut App, ui: &mut egui::Ui) {
    let t = app.shell.tokens;
    ui.horizontal(|ui| {
        for tone in 0..=5u8 {
            let hand = crate::rich_ui::emoji::apply_skin_tone("✋", tone);
            let selected = app.conversation.picker.emoji_skin_tone == tone;
            let resp = glyph_button(ui, t, &hand, 16.0, 28.0, selected, ("skin_tone", tone))
                .on_hover_text(crate::i18n::t("emoji.skin_tone"));
            if resp.clicked() {
                app.conversation.picker.emoji_skin_tone = tone;
            }
        }
    });
}

/// The category rail: one representative emoji per
/// group, native's left rail; a click scrolls the
/// grid to that group and seats that rail cell.
/// The WA Web category tabs: one horizontal row of category
/// representatives under the search pill, the active tab
/// seated, clicking jumps the grid to that section.
pub(super) fn picker_category_tabs(app: &mut App, ui: &mut egui::Ui) {
    let t = app.shell.tokens;
    // The last jumped-to category keeps the seat, so the
    // rail says where the grid stands after the scroll
    // lands; temp data, because it is view state, not
    // picker state worth persisting.
    let active_id = egui::Id::unique("emoji_category_active");
    let active = ui.ctx().data(|d| d.get_temp::<usize>(active_id));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
            if let Some((rep, _)) = group.emoji.first() {
                let resp = glyph_button(
                    ui,
                    t,
                    rep,
                    17.0,
                    32.0,
                    active == Some(idx),
                    ("emoji_category", idx),
                )
                .on_hover_text(crate::i18n::t(group.label_key));
                if resp.clicked() {
                    app.conversation.picker.emoji_category_jump = Some(idx);
                    ui.ctx().data_mut(|d| d.insert_temp(active_id, idx));
                }
            }
        }
    });
}

/// A section label inside the picker grids (Recent, the
/// category names, Favorites): medium 12 pt in the secondary
/// ink, the label rung of the type ladder, not a 10 pt shout.
pub(super) fn section_label(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str) {
    ui.label(
        RichText::new(label)
            .font(crate::theme::medium(crate::tokens::TEXT_LABEL))
            .color(rgb(t.text_secondary)),
    );
    ui.add_space(SP_1);
}

/// One glyph cell (an emoji, a skin tone, a category
/// representative): a fixed square so wrapped rows lay out as
/// an even grid regardless of each glyph's own advance width
/// (color glyphs from the device emoji font are a full em
/// wide, the monochrome fallback's are not). The cell answers
/// the pointer like every other control in the app: a hover
/// wash and a press dip on the shared springs, a spring seat
/// while selected, and the accent ring under keyboard focus.
/// The stock frameless button it replaces gave no feedback
/// at all, so the grid read as printed text.
pub(super) fn glyph_button(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    glyph: &str,
    size: f32,
    cell: f32,
    selected: bool,
    key: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), egui::Sense::click());
    let seat = crate::anim::selection_factor(ui, ("glyph_seat", &key), selected);
    let hov = crate::anim::hover_factor(ui, ("glyph_hover", &key), resp.hovered());
    let press = crate::anim::press_scale_factor(
        ui,
        ("glyph_press", &key),
        resp.is_pointer_button_down_on(),
    );
    let wash = (hov * 0.55).max(seat.clamp(0.0, 1.0));
    if wash > 0.001 {
        let base =
            if selected { core::theme::mix(t.bg_panel, t.accent, 0.22) } else { t.bg_panel_alt };
        let fill = core::theme::mix(t.bg_panel, base, wash);
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.micro), rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let scale = 1.0 + 0.08 * hov - 0.10 * press;
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(size * scale),
        rgb(t.text_primary),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One emoji cell of the grid: the glyph cell at the grid's
/// 33 pt pitch, inserting into the draft on click (the caller
/// records the recent use).
pub(super) fn emoji_button(ui: &mut egui::Ui, t: core::theme::Tokens, emoji: &str) -> bool {
    glyph_button(ui, t, emoji, 19.0, 33.0, false, ("emoji_cell", emoji)).clicked()
}

/// One picker tab: the icon on the spring seat while active
/// (the accent-tinted disc morphs between tabs instead of
/// the glyph merely changing colour), hover and press on the
/// shared springs, the accent ring under keyboard focus.
pub(super) fn picker_tab_button(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    size: f32,
    tooltip: &str,
    active: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let seat = crate::anim::selection_factor(ui, ("picker_tab_seat", tooltip), active);
    let hov = crate::anim::hover_factor(ui, ("picker_tab_hover", tooltip), resp.hovered());
    let press = crate::anim::press_scale_factor(
        ui,
        ("picker_tab_press", tooltip),
        resp.is_pointer_button_down_on(),
    );
    let disc = (seat.clamp(0.0, 1.0)).max(hov * 0.6);
    if disc > 0.001 {
        let base =
            if active { core::theme::mix(t.bg_panel, t.accent, 0.22) } else { t.bg_panel_alt };
        let fill = core::theme::mix(t.bg_panel, base, disc);
        ui.painter().circle_filled(rect.center(), size / 2.0 - 2.0, rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            size / 2.0 - 2.75,
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
        );
    }
    let ink = core::theme::mix(t.text_secondary, t.accent, seat.clamp(0.0, 1.0));
    crate::icons::draw(
        ui.painter(),
        icon,
        rect.center(),
        crate::icons::snap_size(size * 0.58) * (1.0 - 0.08 * press),
        rgb(ink),
        rgb(t.bg_panel),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tooltip).clicked()
}

/// A picker search with no match says so in the shared
/// empty anatomy instead of leaving a blank grid that reads
/// as a picker that failed to load: the search illustration
/// bare at inline size, the title under it, then the hint,
/// the same form every other search empty state carries.
pub(super) fn picker_empty_search(ui: &mut egui::Ui, t: core::theme::Tokens) {
    crate::empty_states::inline(
        ui,
        t,
        crate::empty_states::Pictogram::Search,
        &crate::i18n::t("search.no_results"),
    );
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(crate::i18n::t("chats.no_match_caption"))
                .size(14.0)
                .color(rgb(t.text_secondary)),
        );
    });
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
            crate::theme::medium(12.0),
            (row.rect.right() - 52.0 - (row.rect.left() + 36.0)).max(0.0),
        ),
        crate::theme::medium(12.0),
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

