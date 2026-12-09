//! Scroll area wrappers with native bar geometry.
//!
//! The global scroll style (`theme::apply_visuals`) rests
//! every bar at a whisper: a 3 px sliver at dormant opacity,
//! firming up only when the pointer hovers the area or the
//! bar, the plain thin scrollbar WA Web draws. There is no
//! scroll-activity boost: scrolling with the pointer parked
//! elsewhere leaves the bar dormant, like native .
//! These wrappers only fix geometry: where the floating bar
//! lands relative to panel and pane edges, and the content
//! inset that keeps rows clear of it.

use egui;

/// Shows `area` in `ui`. `salt` names the area: it becomes the area's egui
/// id salt, so callers pass the salt the area already had, or
/// a fresh stable one. The closure is the area's contents,
/// exactly as with `ScrollArea::show`.
pub fn show_scroll_area<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_area(ui, area.id_salt(salt), |area, ui| area.show(ui, contents))
}

/// The contents-inset counterpart of [`show_scroll_area`]:
/// the area keeps its full width, so its floating bar
/// keeps the area's own right edge, while the contents
/// are inset on the right by `right`, reserving a gutter
/// the bar floats over instead of over the content
/// itself. The info dock's body uses it: its cards and
/// rows end before the bar's strip, so the bar never
/// paints across a card and the cards keep a clear
/// margin from the frame edge behind the bar.
pub fn show_scroll_area_inset_right<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    right: i8,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_area(ui, area.id_salt(salt), |area, ui| {
        area.show(ui, |ui| inset_right_by(ui, right, contents))
    })
}

/// The variable-height counterpart of [`show_scroll_rows`]:
/// for lists whose rows do not all share one height (the chat
/// list's parent-line rows stand taller than the standard
/// rows), where `show_rows`' single row height cannot express
/// the layout. Prefix sums over `row_heights` give the
/// content height and the visible range for the viewport,
/// the same construction `show_rows` performs for the
/// uniform case; the closure receives that range, exactly
/// as with `show_rows`.
pub fn show_scroll_rows_variable<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    row_heights: &[f32],
    contents: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_area(ui, area.id_salt(salt), |area, ui| {
        area.show_viewport(ui, |ui, viewport| {
            let spacing_y = ui.spacing().item_spacing.y;
            let total = row_heights.len();
            // One prefix vector: a row's bottom edge is its
            // top plus its height, so the second vector the
            // range search used to build beside this one was
            // the same numbers restated, allocated per frame
            // over the whole list.
            let mut tops: Vec<f32> = Vec::with_capacity(total + 1);
            tops.push(0.0);
            for h in row_heights {
                let top = *tops.last().unwrap_or(&0.0);
                tops.push(top + h + spacing_y);
            }
            ui.set_height((tops[total] - spacing_y).max(0.0));
            // The first row whose bottom edge passes the
            // viewport top, by binary search over the same
            // prefix sums (bottom edges rise with tops).
            let mut min_row = {
                let (mut lo, mut hi) = (0, total);
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if tops[mid] + row_heights[mid] <= viewport.min.y {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                lo
            };
            let mut max_row = tops[..total].partition_point(|&t| t < viewport.max.y) + 1;
            if max_row > total {
                let diff = max_row.saturating_sub(min_row);
                max_row = total;
                min_row = total.saturating_sub(diff);
            }
            let y_min = ui.max_rect().top() + tops[min_row];
            let y_max = ui.max_rect().top() + tops[max_row];
            let rect = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), y_min..=y_max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.skip_ahead_auto_ids(min_row);
                contents(ui, min_row..max_row)
            })
            .inner
        })
    })
}

/// The `show_rows` counterpart of [`show_scroll_area`].
pub fn show_scroll_rows<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    row_height: f32,
    total_rows: usize,
    contents: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_area(ui, area.id_salt(salt), |area, ui| {
        area.show_rows(ui, row_height, total_rows, contents)
    })
}

/// The panel-edge counterpart of [`show_scroll_area`], for
/// the left list panels. A panel frame insets its content
/// by [`crate::theme::LIST_PANEL_INSET_X`] on both sides,
/// and a floating scroll bar anchors to its scroll area's
/// outer rect, so inside the inset frame the bar floats
/// one inset short of the panel's right edge: a bright
/// full-height strip hanging in the panel's margin, which
/// reads as a drag grip on the seam. This variant widens
/// the area's ui by the inset on the right, so the bar
/// lands flush on the panel edge like the native client's,
/// and hands the inset back to the contents as a right
/// margin, so the rows keep exactly the geometry the plain
/// variant gives them. Only the bar moves.
pub fn show_scroll_area_at_panel_edge<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_at_panel_edge(ui, |ui| show_scroll_area(ui, salt, area, |ui| inset_right(ui, contents)))
}

/// The panel-edge counterpart of [`show_scroll_rows`];
/// see [`show_scroll_area_at_panel_edge`].
pub fn show_scroll_rows_at_panel_edge<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    row_height: f32,
    total_rows: usize,
    contents: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_at_panel_edge(ui, |ui| {
        show_scroll_rows(ui, salt, area, row_height, total_rows, |ui, range| {
            inset_right(ui, |ui| contents(ui, range))
        })
    })
}

/// The panel-edge counterpart of
/// [`show_scroll_rows_variable`]; see
/// [`show_scroll_area_at_panel_edge`].
pub fn show_scroll_rows_variable_at_panel_edge<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    row_heights: &[f32],
    contents: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_at_panel_edge(ui, |ui| {
        show_scroll_rows_variable(ui, salt, area, row_heights, |ui, range| {
            inset_right(ui, |ui| contents(ui, range))
        })
    })
}

/// The conversation counterpart of
/// [`show_scroll_area_at_panel_edge`], for an inset that
/// is only known at runtime: the message stream lays its
/// contents out in a column inset from the pane's edges
/// by the conversation side margin, so a plain area's
/// bar floats one margin short of the pane's right edge,
/// the column the scroll-to-bottom button's right edge
/// also sits on, and the two land on each other. This
/// variant widens the area's ui by `right_inset` on the
/// right, so the bar lands flush on the pane edge like
/// the native client's, and hands the inset back to the
/// contents as a right margin, so the bubbles keep
/// exactly the geometry the plain variant gives them.
/// Only the bar moves; with the bar on the edge, the
/// button on the margin line stands clear of it.
pub fn show_scroll_area_at_right_edge<R>(
    ui: &mut egui::Ui,
    salt: &str,
    area: egui::ScrollArea,
    right_inset: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_at_right_edge(ui, right_inset, |ui| {
        show_scroll_area(ui, salt, area, |ui| inset_right_f32(ui, right_inset, contents))
    })
}

/// [`show_at_right_edge`] at the list panel inset.
fn show_at_panel_edge<R>(
    ui: &mut egui::Ui,
    show: impl FnOnce(&mut egui::Ui) -> egui::scroll_area::ScrollAreaOutput<R>,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show_at_right_edge(ui, f32::from(crate::theme::LIST_PANEL_INSET_X), show)
}

/// Runs `show` in a child ui widened on the right by
/// `right_inset`, so a scroll area shown inside reaches
/// the hosting surface's right edge; the child's height
/// is handed back to the parent's layout as usual. The
/// hand-back advances the parent's cursor after a rect
/// with the child's height but the ORIGINAL right edge:
/// advancing after the widened rect (what a scope does)
/// hands the widened edge to every sibling that follows,
/// so a second widened area in the same surface would
/// inset from the surface edge itself and its rows would
/// run one inset too wide. The widening is this area's
/// alone.
///
/// The child's clip rect is grown with it: a child
/// inherits its parent's clip, and a panel slide narrows
/// that clip to the frame's content rect, one inset
/// inside the surface edge, so egui clamps the floating
/// bar back to the clip and the bar floats inside the
/// edge (the Settings and chat-list bars sat
/// one inset inside the panel). Growing the clip's right
/// edge to the widened rect, never past it and never
/// past the inherited clip plus the inset, puts the bar
/// on the surface edge; content stays inside the area's
/// own viewport, so nothing paints past the surface.
fn show_at_right_edge<R>(
    ui: &mut egui::Ui,
    right_inset: f32,
    show: impl FnOnce(&mut egui::Ui) -> egui::scroll_area::ScrollAreaOutput<R>,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let avail = ui.available_rect_before_wrap();
    let mut wide = avail;
    wide.max.x += right_inset;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(wide).layout(*ui.layout()));
    let clip = child.clip_rect();
    let mut grown = clip;
    grown.max.x = (clip.max.x + right_inset).min(wide.max.x);
    child.set_clip_rect(grown);
    let out = show(&mut child);
    let mut placed = child.min_rect();
    placed.max.x = avail.max.x;
    ui.advance_cursor_after_rect(placed);
    out
}

/// The contents-side half of the panel-edge widening: the
/// list inset as a right margin, so content shown in the
/// widened area keeps its inset from the panel edge.
fn inset_right<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    inset_right_by(ui, crate::theme::LIST_PANEL_INSET_X, contents)
}

/// [`inset_right`] with the margin named by the caller.
fn inset_right_by<R>(ui: &mut egui::Ui, right: i8, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin { right, ..Default::default() })
        .show(ui, contents)
        .inner
}

/// The f32 contents-side inset, for insets that are not
/// whole points: a child ui narrowed on the right by
/// `inset`, its height handed back to the parent's
/// layout the way [`show_at_right_edge`] hands its
/// widening back, so the contents keep their flow
/// position and only their right edge moves in.
fn inset_right_f32<R>(
    ui: &mut egui::Ui,
    inset: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let avail = ui.available_rect_before_wrap();
    let mut inner = avail;
    inner.max.x -= inset;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(*ui.layout()));
    let out = contents(&mut child);
    let mut placed = child.min_rect();
    placed.max.x = avail.max.x;
    ui.advance_cursor_after_rect(placed);
    out
}

fn show_area<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    show: impl FnOnce(egui::ScrollArea, &mut egui::Ui) -> egui::scroll_area::ScrollAreaOutput<R>,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    show(area, ui)
}

#[cfg(test)]
mod tests {
    use super::show_scroll_area_at_panel_edge;

    /// The panel-edge area's bar must hug the panel edge even
    /// when the hosting ui's clip rect is narrowed to the
    /// panel frame's content rect, the way a panel slide
    /// scopes its body: egui clamps a floating bar
    /// to the clip, so widening the area alone left the bar
    /// one inset inside the edge.
    #[test]
    fn panel_edge_scroll_bar_docks_under_a_narrowed_clip() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // The panel: rail 64 + list 440, so the panel edge
        // sits at x=504; the frame insets its content by
        // LIST_PANEL_INSET_X on both sides, so the slide
        // scope clips at x=488.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
        let panel_edge = 504.0;
        let content_right = panel_edge - f32::from(crate::theme::LIST_PANEL_INSET_X);
        let mut last_out = None;
        for pass in 0..6 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0 + pass as f64 * 0.5),
                ..Default::default()
            };
            let mut out = ctx.run_pass(input, |ctx| {
                let mut root = egui::Ui::new(
                    ctx.clone(),
                    // A stable id, not `Id::unique`: the bar's
                    // show factor animates against the area's
                    // id, and a fresh id every pass would restart
                    // the animation at zero on each pass.
                    egui::Id::unique("rif248-root"),
                    egui::UiBuilder::new()
                        .max_rect(screen)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                // The slide scope: a child ui over the frame's
                // content rect with the clip narrowed to it.
                let frame = egui::Rect::from_min_max(
                    egui::pos2(80.0, 0.0),
                    egui::pos2(content_right, 900.0),
                );
                let mut slide = root.new_child(
                    egui::UiBuilder::new()
                        .max_rect(frame)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                slide.set_clip_rect(frame);
                show_scroll_area_at_panel_edge(
                    &mut slide,
                    "rif248-panel-edge-bar",
                    egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(400.0),
                    |ui| {
                        for i in 0..30 {
                            ui.label(format!("row {i}"));
                        }
                    },
                );
            });
            out.textures_delta.clear();
            last_out = Some(out);
        }
        let out = last_out.expect("ran passes");
        let handle = out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                let r = rect.rect;
                // The bar handle: a narrow strip, at least the
                // minimum handle length tall and shorter than
                // the viewport, sitting in the panel band. The
                // dormant floating width is 2 px in the default
                // style (3 px in the app theme), so the band
                // starts below that; the panel seam is a 1 px
                // full-height strip and the rows are wider, so
                // neither matches.
                if (1.5..=6.5).contains(&r.width())
                    && r.height() >= 32.0
                    && r.height() < 400.0
                    && (480.0..=504.0).contains(&r.right())
                {
                    Some(r)
                } else {
                    None
                }
            }
            _ => None,
        });
        let handle = handle.expect("a scrollbar handle is painted");
        assert!(
            (handle.right() - panel_edge).abs() < 1.0,
            "bar handle right edge {} should dock on the panel edge {panel_edge}",
            handle.right()
        );
    }
}
