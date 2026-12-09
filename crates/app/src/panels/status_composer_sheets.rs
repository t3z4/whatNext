//! The status composer sheets' free helpers; the sheet
//! methods live on `App` in `panels/status.rs`. The sheet row helpers and the emoji picker (search
//! plus category tabs), the Status privacy sheet the
//! audience pill opens (radio audiences plus the Instagram
//! story toggle), and that sheet's contact picker (selected
//! chips, checkbox rows, footer with the green confirm
//! FAB). Split from `status_composer.rs`, which holds the
//! stage itself; every write here goes through the same
//! setters the panel privacy page uses.

use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, Vec2};

/// One emoji grid cell.
pub(crate) fn emoji_cell(ui: &mut egui::Ui, t: core::theme::Tokens, emoji: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    crate::widgets::list_nav_register(ui, &resp);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(128, 128, 128, 40),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        emoji,
        FontId::proportional(24.0),
        rgb(t.text_primary),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, emoji.to_owned()));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(8),
            egui::Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One picker contact row: avatar, name, and the checkbox
/// at the right edge (the WA picker anatomy). Returns the
/// click.
pub(crate) fn picker_contact_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    jid: &str,
    name: &str,
    checked: bool,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), rgb(t.bg_panel_alt));
    }
    let photo = app.member_avatar_state(ui.ctx(), jid, name);
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        Pos2::new(rect.left() + 24.0, rect.center().y),
        20.0,
        name,
        (crate::live::jid_id(jid) & 0xff) as u8,
        photo,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        crate::widgets::ellipsize(
            ui,
            name,
            FontId::proportional(15.0),
            (rect.right() - 44.0 - (rect.left() + 56.0)).max(0.0),
        ),
        FontId::proportional(15.0),
        rgb(t.text_primary),
    );
    let bx = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::splat(20.0),
    );
    if checked {
        ui.painter().rect_filled(bx, CornerRadius::same(4), rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            bx.center(),
            13.0,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
    } else {
        ui.painter().rect_stroke(
            bx,
            CornerRadius::same(4),
            egui::Stroke::new(1.5, rgb(t.text_faint)),
            egui::StrokeKind::Inside,
        );
    }
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::CheckBox, true, name.to_owned());
        info.selected = Some(checked);
        info
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(8),
            egui::Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The emoji category tabs: one per group, the
/// group first emoji as its glyph, the selected tab
/// underlined in the accent.
pub(crate) fn composer_emoji_tabs(app: &mut App, child: &mut egui::Ui, t: core::theme::Tokens) {
    // The category tabs: one per group, the group's first
    // emoji as its glyph, the selected tab underlined in
    // the accent.
    let tab = app.panels.updates.composer_emoji_tab;
    child.horizontal(|ui| {
        for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
            let glyph = group.emoji.first().map(|e| e.0).unwrap_or("");
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 36.0), Sense::click());
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(tokens::status::EMOJI_TAB_SIZE),
                rgb(t.text_primary),
            );
            if idx == tab {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        Pos2::new(rect.left() + 6.0, rect.bottom() - 3.0),
                        Vec2::new(rect.width() - 12.0, 3.0),
                    ),
                    CornerRadius::same(tokens::RADIUS_HAIRLINE),
                    rgb(t.accent),
                );
            }
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Tab,
                    true,
                    idx == tab,
                    crate::i18n::t(group.label_key),
                )
            });
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    rect.shrink(0.75),
                    CornerRadius::same(8),
                    egui::Stroke::new(1.5, rgb(t.accent)),
                    egui::StrokeKind::Inside,
                );
            }
            let resp = resp.on_hover_text(crate::i18n::t(group.label_key));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.panels.updates.composer_emoji_tab = idx;
            }
        }
    });
}

/// The radio audience rows of the privacy sheet,
/// with their Edit sublines opening the picker.
pub(crate) fn composer_privacy_rows(app: &mut App, child: &mut egui::Ui, t: core::theme::Tokens) {
    let current_mode = app.panels.updates.status_privacy_mode.clone();
    let current_list = app.panels.updates.status_privacy_list.clone();
    let mut change: Option<(String, Vec<String>)> = None;
    let mut open_picker: Option<String> = None;
    let excluded = app.panels.updates.status_privacy_list.len();
    for (value, key, icon, check_badge, glyph, subline) in
        crate::updates::status_audience_rows(excluded, app.status_audience_label())
    {
        let label = crate::i18n::t(key);
        match crate::updates::status_audience_row(
            child,
            t,
            icon,
            check_badge,
            glyph,
            &label,
            subline.as_deref(),
            current_mode == value,
        ) {
            crate::updates::AudienceRowAction::Select => {
                change = Some((value.to_owned(), current_list.clone()));
            }
            crate::updates::AudienceRowAction::OpenPicker => {
                open_picker = Some(value.to_owned());
            }
            crate::updates::AudienceRowAction::None => {}
        }
    }
    if let Some((mode, jids)) = change {
        app.set_status_privacy(&mode, jids);
    }
    if let Some(mode) = open_picker {
        app.panels.updates.privacy_picker_draft = app.panels.updates.status_privacy_list.clone();
        app.panels.updates.composer_picker_query.clear();
        app.panels.updates.composer_picker = Some(mode);
    }
}

/// The Instagram story toggle row.
pub(crate) fn composer_instagram_row(app: &mut App, child: &mut egui::Ui, t: core::theme::Tokens) {
    // The Instagram story toggle, the WA Web row.
    let on = app.panels.updates.status_share_ig;
    let (rect, resp) =
        child.allocate_exact_size(Vec2::new(child.available_width(), 52.0), Sense::click());
    child.painter().text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        crate::i18n::t("updates.instagram_story"),
        FontId::proportional(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let switch_rect = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 32.0, rect.center().y),
        Vec2::new(44.0, 26.0),
    );
    crate::widgets::switch_hosted(
        child,
        switch_rect,
        t,
        on,
        resp.id,
        resp.hovered(),
        resp.is_pointer_button_down_on(),
        resp.has_focus(),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Switch,
            true,
            on,
            crate::i18n::t("updates.instagram_story"),
        )
    });
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.set_status_cross_post(None, Some(!on));
    }
}

/// The selected chips: avatar, name, remove cross.
pub(crate) fn composer_picker_chips(
    app: &mut App,
    child: &mut egui::Ui,
    t: core::theme::Tokens,
    contacts: &[(String, String)],
) {
    // The selected chips: avatar, name, remove cross.
    let draft = app.panels.updates.privacy_picker_draft.clone();
    if !draft.is_empty() {
        child.add_space(10.0);
        let mut remove: Option<String> = None;
        child.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for jid in &draft {
                let name = contacts
                    .iter()
                    .find(|(j, _)| j == jid)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_else(|| crate::live::masked_identifier(jid));
                let galley = ui.painter().layout_no_wrap(
                    name.clone(),
                    FontId::proportional(tokens::status::META_SIZE),
                    rgb(t.text_primary),
                );
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(galley.size().x + 62.0, 34.0), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(tokens::status::NAME_CHIP_RADIUS),
                    rgb(t.bg_search),
                );
                let photo = app.member_avatar_state(ui.ctx(), jid, &name);
                crate::widgets::paint_person_avatar_state(
                    ui.painter(),
                    Pos2::new(rect.left() + 17.0, rect.center().y),
                    13.0,
                    &name,
                    (crate::live::jid_id(jid) & 0xff) as u8,
                    photo,
                );
                ui.painter().galley(
                    Pos2::new(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0),
                    galley,
                    rgb(t.text_primary),
                );
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::X,
                    Pos2::new(rect.right() - 14.0, rect.center().y),
                    12.0,
                    rgb(t.text_secondary),
                    rgb(t.bg_search),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        format!("{}: {name}", crate::i18n::t("common.remove")),
                    )
                });
                if resp.has_focus() {
                    ui.painter().rect_stroke(
                        rect.shrink(0.75),
                        CornerRadius::same(tokens::status::NAME_CHIP_RADIUS),
                        egui::Stroke::new(1.5, rgb(t.accent)),
                        egui::StrokeKind::Inside,
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    remove = Some(jid.clone());
                }
            }
        });
        if let Some(jid) = remove {
            app.panels.updates.privacy_picker_draft.retain(|j| j != &jid);
        }
    }
    child.add_space(10.0);
}

/// The picker footer: the selected count at the
/// left, the green confirm FAB at the right.
/// Returns the confirm click.
pub(crate) fn composer_picker_footer(
    app: &mut App,
    ui: &mut egui::Ui,
    screen: egui::Rect,
    t: core::theme::Tokens,
    footer_h: f32,
) -> bool {
    let mut done = false;
    // The footer: the selected count at the left, the
    // green confirm FAB at the right.
    let footer = egui::Rect::from_min_max(
        Pos2::new(screen.left() + 20.0, screen.bottom() - footer_h),
        Pos2::new(screen.right() - 20.0, screen.bottom() - 16.0),
    );
    ui.painter().text(
        Pos2::new(footer.left(), footer.center().y),
        Align2::LEFT_CENTER,
        crate::i18n::tf(
            "updates.selected_count",
            "count",
            &app.panels.updates.privacy_picker_draft.len().to_string(),
        ),
        FontId::proportional(tokens::TEXT_BODY2),
        rgb(t.text_secondary),
    );
    let center = Pos2::new(footer.right() - 28.0, footer.center().y);
    let rect = egui::Rect::from_center_size(center, Vec2::splat(56.0));
    let resp = ui.interact(rect, egui::Id::unique("status_composer_picker_done"), Sense::click());
    ui.painter().circle_filled(center, 28.0, rgb(t.accent));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Check,
        center,
        crate::icons::SIZE_CONTROL,
        egui::Color32::WHITE,
        rgb(t.accent),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("common.done"))
    });
    if resp.has_focus() {
        ui.painter().circle_stroke(center, 31.0, egui::Stroke::new(1.5, rgb(t.accent)));
    }
    let resp = resp.on_hover_text(crate::i18n::t("common.done"));
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        done = true;
    }
    done
}
/// The viewer media caption: wrapped and centred on a
/// dark band across the stage foot, so it stays readable
/// over a bright photo instead of ellipsizing to one line
/// over the image itself.
pub(crate) fn paint_status_caption(
    ui: &egui::Ui,
    stage_rect: egui::Rect,
    stage_w: f32,
    caption: &str,
    radius: u8,
) {
    let painter = ui.painter().clone();
    if !caption.trim().is_empty() {
        // The caption rests on a dark band
        // across the stage foot, wrapped and
        // centred like the native viewer, so
        // it stays readable over a bright
        // photo instead of ellipsizing to one
        // line over the image itself.
        let mut job = egui::text::LayoutJob {
            halign: egui::Align::Center,
            wrap: egui::text::TextWrapping {
                max_width: stage_w - 32.0,
                max_rows: 3,
                ..Default::default()
            },
            ..Default::default()
        };
        job.append(
            caption.trim(),
            0.0,
            egui::text::TextFormat {
                font_id: FontId::proportional(tokens::TEXT_LABEL),
                color: crate::shell::VIEWER_TEXT,
                ..Default::default()
            },
        );
        let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
        let band_h = galley.size().y + 20.0;
        let band = egui::Rect::from_min_max(
            Pos2::new(stage_rect.left(), stage_rect.bottom() - band_h),
            stage_rect.max,
        );
        painter.rect_filled(
            band,
            CornerRadius { nw: 0, ne: 0, sw: radius, se: radius },
            tokens::status::CAPTION_FILL,
        );
        painter.galley(
            Pos2::new(
                stage_rect.center().x - galley.size().x / 2.0,
                band.center().y - galley.size().y / 2.0,
            ),
            galley,
            crate::shell::VIEWER_TEXT,
        );
    }
}

/// The viewer's progress segments: one per status in the
/// run. Played segments read full, the shown segment fills
/// with the timer's elapsed share, later segments stay on
/// the track.
pub(crate) fn paint_status_segments(
    painter: &egui::Painter,
    stage_x: f32,
    stage_w: f32,
    top: f32,
    run_len: usize,
    index: usize,
    shown_frac: f32,
) {
    let seg_gap = 4.0;
    let seg_w = (stage_w - seg_gap * (run_len as f32 - 1.0).max(0.0)) / run_len.max(1) as f32;
    for i in 0..run_len {
        let seg = egui::Rect::from_min_size(
            Pos2::new(stage_x + i as f32 * (seg_w + seg_gap), top),
            Vec2::new(seg_w, 3.0),
        );
        painter.rect_filled(
            seg,
            CornerRadius::same(tokens::RADIUS_HAIRLINE),
            tokens::status::SEGMENT_TRACK,
        );
        let frac = if i < index {
            1.0
        } else if i == index {
            shown_frac
        } else {
            0.0
        };
        if frac > 0.0 {
            let filled =
                egui::Rect::from_min_size(seg.min, Vec2::new(seg.width() * frac, seg.height()));
            painter.rect_filled(
                filled,
                CornerRadius::same(tokens::RADIUS_HAIRLINE),
                crate::shell::VIEWER_TEXT,
            );
        }
    }
}
