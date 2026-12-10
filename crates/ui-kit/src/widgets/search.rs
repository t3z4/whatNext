//! The search field atom: one exact-height pill for the list
//! panels, pickers and the in-chat search strip, split from
//! the general inputs so each file stays inside the module
//! fence.

use crate::theme::rgb;
use crate::tokens::widgets;
use core::theme::Tokens;
use egui::{self, Color32, CornerRadius, FontId, Sense, Stroke, Vec2};

/// The search field's fixed height: the native field stands
/// 40 pt tall with a fully round (20 pt) corner, empty or
/// carrying a query. The clear disc rides inside that height;
/// it never grows the field.
pub const SEARCH_FIELD_H: f32 = 40.0;
/// The search field's corner radius, half its height.
pub const SEARCH_FIELD_RADIUS: u8 = widgets::SEARCH_PILL_RADIUS;

/// The editor's share of the search pill at a row width:
/// the pill's fixed parts (frame margins, glyph, gaps, the
/// clear disc while a query stands) come off the row, and
/// the editor takes what remains, down to nothing in a
/// row too narrow for the fixed parts alone. A floor here
/// only pushed the pill past the panel edge.
fn search_editor_width(available_width: f32, has_query: bool) -> f32 {
    // Exact slot arithmetic, in points from the frame's left
    // edge: margin 16, glyph slot 20, item spacing 12, the
    // editor, then while a query stands item spacing 12 and
    // the 24 pt clear slot, and the closing margin 16.
    let clear_w = if has_query { 36.0 } else { 0.0 };
    (available_width - 64.0 - clear_w).max(0.0)
}

/// The one search pill for list panels (chat list, starred,
/// calls) and the pickers: a 40 pt pill on the active surface
/// wash, the search glyph 16 px in with a 12 px gap to the
/// frameless 15 pt editor (the reference search bar's pointer
/// density), a clear disc while the query is
/// non-empty (the native field's own way out, so a query never
/// has to be selected and deleted by hand), and the shared
/// accent focus ring, which fades in on the switch spring
/// while the glyph takes the accent with it. Each panel passes
/// its own stable [`egui::Id`] so the panels keep separate
/// editor state, and the localized clear label for the disc's
/// tooltip. Returns the editor's response; a clear marks it
/// changed, like typing does.
pub fn search_pill(
    ui: &mut egui::Ui,
    t: Tokens,
    id: egui::Id,
    hint: &str,
    clear_label: &str,
    value: &mut String,
) -> egui::Response {
    let width = ui.available_width();
    search_pill_sized(ui, t, id, hint, clear_label, value, width)
}

/// [`search_pill`] at an exact total width, for strips that
/// share their row with other controls (the in-chat search
/// strip keeps its count pill, step arrows and close button
/// beside the field). The geometry is exact: the frame is
/// `width` wide and [`SEARCH_FIELD_H`] tall in both the empty
/// and the query state, the glyph centres 26 pt from the
/// field's left edge and the editor's text starts at 48 pt,
/// the shipped list-panel axis.
pub fn search_pill_sized(
    ui: &mut egui::Ui,
    t: Tokens,
    id: egui::Id,
    hint: &str,
    clear_label: &str,
    value: &mut String,
    width: f32,
) -> egui::Response {
    let has_query = !value.is_empty();
    let search_width = search_editor_width(width, has_query);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let focus_p = crate::anim::switch_factor(ui, ("search_pill_focus", id), focused);
    let fill = core::theme::active_surface_step(t.bg_panel, t.text_primary);
    let search_frame = egui::Frame::new()
        .fill(rgb(fill))
        .corner_radius(CornerRadius::same(SEARCH_FIELD_RADIUS))
        .inner_margin(egui::Margin::symmetric(16, crate::theme::SP_2 as i8))
        .show(ui, |ui| {
            ui.set_width((width - 32.0).max(0.0));
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.horizontal(|ui| {
                {
                    let (irect, _) = ui.allocate_exact_size(Vec2::new(20.0, 24.0), Sense::hover());
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::Search,
                        irect.center(),
                        crate::icons::SIZE_MENU,
                        rgb(core::theme::mix(t.text_faint, t.accent, focus_p)),
                        rgb(fill),
                    );
                }
                let search = egui::TextEdit::singleline(value)
                    .id(id)
                    .hint_text(hint)
                    .font(FontId::proportional(widgets::BODY_SIZE))
                    .desired_width(search_width)
                    .frame(egui::Frame::NONE);
                let resp = ui.add_sized([search_width, 24.0], search);
                let mut cleared = false;
                if has_query {
                    let (x_rect, x_slot) =
                        ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
                    // The slot stays 24 pt so the pill geometry
                    // never moves; the hit rect expands to the
                    // shared floor inside the 40 pt field.
                    let grow = (widgets::HIT_TARGET_MIN - 24.0) / 2.0;
                    let x_resp = ui.interact(x_rect.expand(grow), x_slot.id, Sense::click());
                    let hov =
                        crate::anim::hover_factor(ui, ("search_pill_clear", id), x_resp.hovered());
                    let press = crate::anim::press_scale_factor(
                        ui,
                        ("search_pill_clear", id),
                        x_resp.is_pointer_button_down_on(),
                    );
                    let wash_press = crate::anim::press_factor(
                        ui,
                        ("search_pill_clear", id),
                        x_resp.is_pointer_button_down_on(),
                    );
                    if hov > 0.001 || wash_press > 0.001 {
                        // The disc steps on press as well as
                        // dipping, chained through the hover
                        // fill so a release never snaps.
                        let fill = super::wash_fill(
                            t.bg_search,
                            t.bg_panel_alt,
                            core::theme::pressed_step(t.bg_panel_alt),
                            hov,
                            wash_press,
                        );
                        ui.painter().circle_filled(
                            x_rect.center(),
                            11.0 * (1.0 - 0.08 * press),
                            rgb(fill),
                        );
                    }
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::X,
                        x_rect.center(),
                        15.0 * (1.0 - 0.08 * press),
                        rgb(core::theme::mix(t.text_secondary, t.text_primary, hov)),
                        rgb(fill),
                    );
                    if x_resp.has_focus() {
                        ui.painter().circle_stroke(
                            x_rect.center(),
                            11.25,
                            Stroke::new(1.5_f32, rgb(t.accent)),
                        );
                    }
                    x_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, clear_label.to_owned())
                    });
                    let x_resp = x_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(clear_label);
                    if x_resp.clicked() {
                        value.clear();
                        cleared = true;
                    }
                }
                (resp, cleared)
            })
            .inner
        });
    super::inputs::paint_field_hover_ring(
        ui,
        t,
        search_frame.response.rect,
        CornerRadius::same(SEARCH_FIELD_RADIUS),
        id,
        ui.is_enabled() && ui.rect_contains_pointer(search_frame.response.rect),
        focused,
    );
    if focus_p > 0.001 {
        let ring = t.accent;
        ui.painter().rect_stroke(
            search_frame.response.rect,
            CornerRadius::same(SEARCH_FIELD_RADIUS),
            Stroke::new(
                1.5_f32,
                Color32::from_rgba_unmultiplied(ring.0, ring.1, ring.2, (255.0 * focus_p) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }
    let (mut resp, cleared) = search_frame.inner;
    if cleared {
        resp.mark_changed();
        resp.request_focus();
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::{search_editor_width, search_pill_sized, SEARCH_FIELD_H};

    #[test]
    fn search_editor_width_never_overflows_a_narrow_row() {
        assert_eq!(search_editor_width(440.0, false), 376.0);
        assert_eq!(search_editor_width(440.0, true), 340.0);
        assert_eq!(search_editor_width(80.0, true), 0.0);
        assert_eq!(search_editor_width(40.0, false), 0.0);
    }

    /// The field stands exactly SEARCH_FIELD_H tall and the
    /// exact width it was given, empty and with a query: the
    /// clear disc must not grow the field (it once stretched
    /// the row from 40 to 44 pt on the first typed character,
    /// shifting every row under the search).
    #[test]
    fn search_field_geometry_is_exact_in_both_states() {
        for query in ["", "hello"] {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            crate::theme::apply_visuals(&ctx, core::theme::Tokens::dark());
            let t = core::theme::Tokens::dark();
            let mut value = query.to_owned();
            let mut out = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    let rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(408.0, 100.0));
                    let mut ui = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique("a4-search-field"),
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    search_pill_sized(
                        &mut ui,
                        t,
                        egui::Id::unique("a4-search-editor"),
                        "Search",
                        "Clear",
                        &mut value,
                        408.0,
                    );
                },
            );
            out.textures_delta.clear();
            // The field's own painted frame: the widest rect
            // shape in the pass, filled with the active
            // surface wash.
            let frame_rect = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill
                            == crate::theme::rgb(core::theme::active_surface_step(
                                t.bg_panel,
                                t.text_primary,
                            )) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .max_by(|a, b| a.width().total_cmp(&b.width()))
                .expect("the field frame paints");
            assert_eq!(frame_rect.width(), 408.0, "query {query:?}: exact width");
            assert_eq!(
                frame_rect.height(),
                SEARCH_FIELD_H,
                "query {query:?}: exact height, clear disc included"
            );
        }
    }

    /// The clear disc's slot is 24 pt of layout, but its
    /// hit rect reaches the shared 32 pt floor: a click
    /// 3 pt left of the slot (in the gap before it, inside
    /// the expanded rect) still clears the query.
    #[test]
    fn clear_disc_answers_on_the_expanded_hit_rect() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply_visuals(&ctx, core::theme::Tokens::dark());
        let t = core::theme::Tokens::dark();
        let mut value = "hello".to_owned();
        // Pill 408 wide at the origin: the clear slot ends
        // at 392 (16 pt frame margin) and starts at 368.
        let pos = egui::pos2(365.0, 20.0);
        let frame = |ctx: &egui::Context, value: &mut String, events: Vec<egui::Event>| {
            let mut out = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    let rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(408.0, 100.0));
                    let mut ui = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique("hit-search-field"),
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    search_pill_sized(
                        &mut ui,
                        t,
                        egui::Id::unique("hit-search-editor"),
                        "Search",
                        "Clear",
                        value,
                        408.0,
                    );
                },
            );
            out.textures_delta.clear();
        };
        frame(&ctx, &mut value, vec![]);
        frame(
            &ctx,
            &mut value,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert!(value.is_empty(), "the expanded hit rect cleared the query");
    }
}
