//! Connect flow tests: QR layout and pairing-flow geometry.

#[cfg(test)]
mod qr_layout_tests {
    use super::super::qr_layout;
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn plate_margin_and_quiet_zone_are_reserved() {
        // The connect slot is 248pt; payloads run from version 2
        // (25 modules) up past version 13 (61) for pairing data.
        for modules in [25usize, 41, 61, 97] {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(248.0));
            let (inner, cell) = qr_layout(rect, modules);
            // The plate margin is exactly 10pt on every side.
            assert_eq!(inner.left(), 10.0);
            assert_eq!(inner.top(), 10.0);
            assert_eq!(inner.width(), 228.0);
            // The cell spans code plus both four-module quiet
            // zones, no more and no less: the first dark module
            // lands four cells in from the inner edge.
            let spanned = cell * (modules + 8) as f32;
            assert!((spanned - inner.width()).abs() < 0.05, "modules {modules}");
            assert!(cell > 0.0);
        }
    }

    #[test]
    fn cell_at_the_connect_slot_stays_legible() {
        // A pairing payload encodes to roughly 61 modules; at
        // the 248pt slot the module size must stay comfortably
        // above the size phone cameras resolve at arm's length.
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(248.0));
        let (_, cell) = qr_layout(rect, 61);
        assert!(cell > 3.0, "cell was {cell}");
    }
}

#[cfg(test)]
mod connect_flow_tests {
    use super::super::{country_name_galley, country_picker_rect, pair_code_tiles, FIELD_W};
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn pair_tiles_are_empty_while_waiting_and_filled_by_a_real_code() {
        assert_eq!(pair_code_tiles(None), [None; 8]);
        assert_eq!(
            pair_code_tiles(Some("ABCD2345")),
            [
                Some('A'),
                Some('B'),
                Some('C'),
                Some('D'),
                Some('2'),
                Some('3'),
                Some('4'),
                Some('5'),
            ]
        );
    }

    #[test]
    fn picker_drops_from_the_selector_at_the_form_width() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
        let card = Rect::from_min_size(Pos2::new(190.0, 200.0), Vec2::new(1060.0, 400.0));
        let selector = Rect::from_min_size(
            Pos2::new(520.0, 300.0),
            Vec2::new(FIELD_W, crate::tokens::connect::FIELD_H),
        );
        let rect = country_picker_rect(area, Some(card), Some(selector));
        // The picker wears the form's width and the selector's
        // left edge, not the card's: it belongs to the field
        // that summoned it.
        assert_eq!(rect.left(), selector.left());
        assert_eq!(rect.width(), FIELD_W);
        assert_eq!(rect.top(), selector.bottom() + 6.0);
        // Without anchor rects it still lands on screen at the
        // form width, centred under the top bar.
        let fallback = country_picker_rect(area, None, None);
        assert_eq!(fallback.width(), FIELD_W);
        assert!(area.contains_rect(fallback));
    }

    #[test]
    fn picker_stays_on_screen_at_the_minimum_window() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 480.0));
        let card = Rect::from_min_size(Pos2::new(-20.0, 60.0), Vec2::new(360.0, 400.0));
        let selector = Rect::from_min_size(Pos2::new(20.0, 100.0), Vec2::new(280.0, 52.0));
        let rect = country_picker_rect(area, Some(card), Some(selector));
        assert_eq!(rect.width(), 304.0);
        assert!(area.contains_rect(rect));
        let fallback = country_picker_rect(area, None, None);
        assert_eq!(fallback.width(), 304.0);
        assert!(area.contains_rect(fallback));
    }

    /// The selector's name slot ends before its chevron:
    /// at the form width every name in the table paints
    /// whole (the longest, Saint Vincent and the
    /// Grenadines, measures 236 px against the slot's
    /// 298 px), and the truncation machinery still guards
    /// the slot: a name wider than a budget ends inside
    /// it with the ellipsis mark, so no name can paint
    /// across the chevron. Widths and marks are read
    /// from the laid-out rows, not the job's source
    /// text, which layout never rewrites.
    #[test]
    fn country_names_fit_or_truncate_inside_the_selector() {
        let ctx = egui::Context::default();
        // The app's own fonts decide the measured widths:
        // install them, then run one empty pass so they
        // load before measuring.
        crate::theme::install_fonts(&ctx);
        let mut warm = ctx.run_pass(egui::RawInput::default(), |_| {});
        warm.textures_delta.clear();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("country_selector_test"),
        ));
        // The selector's slot: the form width minus the
        // flag's offset (54) and the chevron's zone (48).
        let budget = FIELD_W - 54.0 - 48.0;
        for c in crate::countries::COUNTRIES.iter() {
            let galley = country_name_galley(&painter, c.name, budget, egui::Color32::WHITE);
            assert!(
                galley.size().x <= budget + 0.5,
                "{} paints {:.1}px into a {budget:.1}px budget",
                c.name,
                galley.size().x
            );
            let row_text = galley.rows.first().map(|r| r.text()).unwrap_or_default();
            assert_eq!(row_text, c.name, "{} fits its budget and paints whole", c.name);
        }
        // The guard itself: the longest name in a narrow
        // budget truncates inside it with the mark.
        let longest = crate::countries::COUNTRIES
            .iter()
            .max_by_key(|c| c.name.len())
            .expect("the country table is not empty");
        let narrow = country_name_galley(&painter, longest.name, 120.0, egui::Color32::WHITE);
        assert!(narrow.size().x <= 120.5, "a truncated name stays inside its budget");
        let row_text = narrow.rows.first().map(|r| r.text()).unwrap_or_default();
        assert!(
            row_text.ends_with('\u{2026}'),
            "{} exceeds its budget and truncates with the mark",
            longest.name
        );
    }
}

#[cfg(test)]
mod combobox_tests {
    use super::super::combobox_highlight;

    #[test]
    fn highlight_moves_and_clamps_without_wrapping() {
        assert_eq!(combobox_highlight(0, 5, 1), 1);
        assert_eq!(combobox_highlight(4, 5, 1), 4, "rests on the last match");
        assert_eq!(combobox_highlight(0, 5, -1), 0, "rests on the first match");
        assert_eq!(combobox_highlight(2, 5, -1), 1);
        assert_eq!(combobox_highlight(0, 0, 1), 0, "empty list rests at 0");
        assert_eq!(combobox_highlight(3, 1, 1), 0);
    }
}
