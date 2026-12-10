//! Scroll anchoring for the message stream: the pure
//! window math the stream's windowing is built on.
//!
//! Model: a stream is a list of rows. Each row has a measured
//! height once it has rendered; until then an estimate stands
//! in. A window renders a contiguous range and replaces the
//! rest with two spacers (top, bottom) whose heights come
//! from the same height table, so the scrollable content
//! height never changes shape when the window moves. The
//! anchor is the first row intersecting the viewport top,
//! plus the pixel offset inside it: the pair the scroll
//! position must preserve across prepends, appends,
//! measurement corrections, and resizes.

/// Identity of one stream row across frames: rows are
/// rebuilt from the conversation every frame, so a row is
/// keyed by the message it belongs to (heights and the anchor
/// follow the message when older pages prepend in front of
/// it, never by position).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RowKey {
    /// A message row (a bubble, a system chip, or an album
    /// run), keyed by its first message.
    Row(u64),
}

/// The height table, stored as prefix sums: `prefix[i]` is
/// the content offset of row `i`'s top edge and
/// `prefix[len]` is the total. The stream rebuilds this
/// table every frame and then asks for offsets, totals, the
/// anchor at an offset and the visible range; with the sums
/// folded in at construction each of those is O(1) or a
/// binary search, where the row list it replaces re-summed
/// prefixes on every query. `None` rows read as `estimate`.
pub(crate) struct Heights {
    prefix: Vec<f32>,
}

impl Heights {
    #[cfg(test)]
    pub(crate) fn new(items: Vec<Option<f32>>, estimate: f32) -> Self {
        let mut prefix = Vec::with_capacity(items.len() + 1);
        let mut y = 0.0;
        prefix.push(y);
        for item in items {
            y += item.unwrap_or(estimate);
            prefix.push(y);
        }
        Self { prefix }
    }

    /// The table over already-resolved heights (measured or
    /// estimated by the caller), consumed in place: the
    /// stream's per-frame table costs this one allocation
    /// instead of a resolved vector, an option vector and a
    /// prefix vector.
    pub(crate) fn from_resolved(mut heights: Vec<f32>) -> Self {
        let mut y = 0.0;
        for height in &mut heights {
            let row = *height;
            *height = y;
            y += row;
        }
        heights.push(y);
        Self { prefix: heights }
    }

    fn len(&self) -> usize {
        self.prefix.len() - 1
    }

    pub(crate) fn height(&self, index: usize) -> f32 {
        self.prefix[index + 1] - self.prefix[index]
    }

    /// Content offset of a row's top edge.
    pub(crate) fn offset_of(&self, index: usize) -> f32 {
        self.prefix[index]
    }

    /// Prefix sums of the whole table: `prefix[i]` is
    /// `offset_of(i)` and `prefix[len]` is the total.
    pub(crate) fn prefix_sums(&self) -> &[f32] {
        &self.prefix
    }

    pub(crate) fn total(&self) -> f32 {
        *self.prefix.last().expect("prefix always holds the zero origin")
    }

    /// The anchor at a scroll offset: the first row whose
    /// bottom edge is below the offset, and the pixels from
    /// its top edge to the offset. An offset past the end
    /// anchors the last row at its bottom.
    pub(crate) fn anchor_at(&self, offset: f32) -> (usize, f32) {
        // The first row whose bottom edge passes the offset:
        // every row before it ends at or above the offset.
        let index = self.prefix[1..].partition_point(|bottom| *bottom <= offset);
        if index >= self.len() {
            let last = self.len().saturating_sub(1);
            return (last, if self.len() == 0 { 0.0 } else { self.height(last) });
        }
        (index, offset - self.prefix[index])
    }

    /// The scroll offset that puts an anchor at the viewport
    /// top: the exact inverse of `anchor_at` for anchors
    /// inside the content.
    pub(crate) fn offset_for_anchor(&self, anchor: (usize, f32)) -> f32 {
        self.offset_of(anchor.0) + anchor.1
    }

    /// The render window for a viewport: the contiguous range
    /// of rows intersecting `[offset, offset + viewport)`,
    /// expanded by `overscan` rows on each side, and the
    /// spacer heights replacing the rows outside the range.
    /// top + rendered + bottom always equals the total
    /// content height.
    pub(crate) fn visible_range(
        &self,
        offset: f32,
        viewport: f32,
        overscan: usize,
    ) -> (usize, usize, f32, f32) {
        if self.len() == 0 {
            return (0, 0, 0.0, 0.0);
        }
        let (first, _) = self.anchor_at(offset);
        // The first row starting at or past the viewport's
        // bottom edge ends the intersecting range.
        let mut end = self.prefix[..self.len()].partition_point(|top| *top < offset + viewport);
        end = end.max(first);
        let start = first.saturating_sub(overscan);
        let end = (end + overscan).min(self.len());
        let top_spacer = self.offset_of(start);
        let bottom_spacer = self.total() - self.offset_of(end);
        (start, end, top_spacer, bottom_spacer)
    }

    /// The clamped scroll offset for stick-to-bottom: the
    /// newest row's bottom edge sits at the viewport's bottom
    /// edge, and the offset never goes negative on content
    /// shorter than the viewport.
    pub(crate) fn offset_stuck_to_bottom(&self, viewport: f32) -> f32 {
        (self.total() - viewport).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(list: &[f32]) -> Heights {
        Heights::new(list.iter().map(|h| Some(*h)).collect(), 50.0)
    }

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    /// Invariant 1 (prepend): prepending rows shifts every
    /// existing row down by the prepended height; moving the
    /// scroll offset by the same amount keeps the anchor row
    /// at the exact same viewport position.
    #[test]
    fn prepend_preserves_the_anchor_position_exactly() {
        let before = heights(&[40.0, 60.0, 30.0, 80.0, 50.0]);
        let offset = 95.0;
        let anchor = before.anchor_at(offset);
        let pos_before = before.offset_of(anchor.0) - offset;

        let mut items: Vec<Option<f32>> = vec![Some(25.0), Some(35.0)];
        items.extend((0..before.len()).map(|i| Some(before.height(i))));
        let after = Heights::new(items, 50.0);
        let shifted = offset + 60.0;
        let anchor_after = after.anchor_at(shifted);
        assert_eq!(anchor_after.0, anchor.0 + 2, "the anchor row moved down by the prepend count");
        assert!(approx(anchor_after.1, anchor.1), "the intra-row offset is unchanged");
        let pos_after = after.offset_of(anchor_after.0) - shifted;
        assert!(approx(pos_before, pos_after), "the anchor's viewport position is exact");
    }

    /// Invariant 4 (append + stick): with stick-to-bottom
    /// engaged, appending rows moves the clamped offset so
    /// the newest bottom stays at the viewport bottom.
    #[test]
    fn append_with_stick_keeps_the_newest_bottom_pinned() {
        let table = heights(&[40.0, 60.0, 30.0]);
        let viewport = 100.0;
        assert!(approx(table.offset_stuck_to_bottom(viewport), 30.0));
        let table = heights(&[40.0, 60.0, 30.0, 70.0]);
        let stuck = table.offset_stuck_to_bottom(viewport);
        assert!(approx(stuck, 100.0), "the offset follows the growth");
        assert!(
            approx(table.offset_of(3) + table.height(3) - stuck, viewport),
            "the last row's bottom is at the viewport's bottom"
        );
    }

    /// Invariant 5 (resize): the anchor is a property of the
    /// content, not the viewport; a viewport height change
    /// keeps the anchor and its offset identical.
    #[test]
    fn resize_keeps_the_anchor() {
        let table = heights(&[40.0, 60.0, 30.0, 80.0, 50.0]);
        let offset = 135.0;
        let anchor = table.anchor_at(offset);
        let _range_small = table.visible_range(offset, 120.0, 0);
        let _range_large = table.visible_range(offset, 400.0, 0);
        assert_eq!(table.anchor_at(offset), anchor);
        assert!(approx(table.offset_for_anchor(anchor), offset), "anchor and offset are inverses");
    }

    /// Invariant 6 (spacer conservation): for any offset,
    /// viewport, and overscan, top spacer + rendered range +
    /// bottom spacer equals the total height, and the range
    /// covers every row intersecting the viewport.
    #[test]
    fn spacers_conserve_the_total_and_cover_the_viewport() {
        let table =
            Heights::new(vec![Some(40.0), None, Some(30.0), Some(80.0), None, Some(50.0)], 55.0);
        for offset in [0.0, 39.0, 40.0, 95.0, 200.0, 259.0] {
            for viewport in [60.0, 130.0, 400.0] {
                let (start, end, top, bottom) = table.visible_range(offset, viewport, 2);
                let rendered: f32 = (start..end).map(|i| table.height(i)).sum();
                assert!(
                    approx(top + rendered + bottom, table.total()),
                    "spacers conserve the total at offset {offset} viewport {viewport}"
                );
                assert!(
                    approx(top, table.offset_of(start)),
                    "the top spacer is the range's prefix"
                );
                let (first, _) = table.anchor_at(offset);
                assert!(start <= first && first < end, "the top row is rendered");
                let mut last = first;
                let mut y = table.offset_of(first);
                while last + 1 < table.len() && y + table.height(last) < offset + viewport {
                    y += table.height(last);
                    last += 1;
                }
                assert!(last < end, "the bottom row is rendered");
            }
        }
    }

    /// The prefix sums the stream paints spacers from agree
    /// with the table's own offsets everywhere.
    #[test]
    fn prefix_sums_match_offsets() {
        let table = Heights::new(vec![Some(40.0), None, Some(30.0), None], 55.0);
        let prefix = table.prefix_sums();
        assert_eq!(prefix.len(), 5);
        for (i, p) in prefix.iter().enumerate().take(5) {
            assert!(approx(*p, table.offset_of(i)), "prefix {i}");
        }
        assert!(approx(prefix[4], table.total()));
    }
}
