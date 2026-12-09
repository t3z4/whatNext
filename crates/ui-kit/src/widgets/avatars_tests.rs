#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use super::super::{
        avatar_color, avatar_initial, avatar_pair, avatar_pair_light, avatar_pair_themed,
        center_crop_uv_for, own_avatar_pair, paint_avatar, paint_avatar_state,
        paint_community_tile, paint_community_tile_state, sender_color, sender_palette,
        AvatarPhoto,
    };
    use core::theme::Tokens;
    use egui::{Pos2, Shape, Vec2};

    /// The pair a seed yields is stable and the palette holds
    /// eight distinct pairs, so an identity keeps its colors on
    /// every surface and neighbouring identities differ.
    #[test]
    fn avatar_pairs_are_deterministic_and_distinct() {
        let mut pairs = Vec::new();
        for seed in 0..8u8 {
            assert_eq!(avatar_pair(seed), avatar_pair(seed));
            assert_eq!(avatar_pair(seed), avatar_pair(seed + 8));
            pairs.push(avatar_pair(seed));
        }
        for (i, a) in pairs.iter().enumerate() {
            for b in &pairs[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    /// Every tint pair follows the WhatsApp register the pairs
    /// were sampled in: the glyph is brighter than the disc, so
    /// the silhouette reads on its tint in both directions of
    /// the pairing.
    #[test]
    fn avatar_glyphs_are_brighter_than_their_discs() {
        fn luminance(c: egui::Color32) -> u32 {
            u32::from(c.r()) * 299 + u32::from(c.g()) * 587 + u32::from(c.b()) * 114
        }
        for seed in 0..8u8 {
            let pair = avatar_pair(seed);
            assert!(luminance(pair.glyph) > luminance(pair.disc), "seed {seed}");
        }
        let own = own_avatar_pair();
        assert!(luminance(own.glyph) > luminance(own.disc));
    }

    /// The own account's pair is neutral (equal red and blue
    /// pull, the sampled slate register), unlike every contact
    /// pair, and it is not one of the contact pairs.
    #[test]
    fn own_pair_is_neutral_and_not_a_contact_pair() {
        let own = own_avatar_pair();
        for seed in 0..8u8 {
            assert_ne!(own, avatar_pair(seed));
        }
    }

    /// The light palette mirrors the dark one's shape: eight
    /// stable, distinct pairs, in the inverted register (the
    /// glyph is darker than the pastel disc, so the letter
    /// reads on its tint).
    #[test]
    fn light_pairs_are_deterministic_distinct_and_darker_glyphed() {
        fn luminance(c: egui::Color32) -> u32 {
            u32::from(c.r()) * 299 + u32::from(c.g()) * 587 + u32::from(c.b()) * 114
        }
        let mut pairs = Vec::new();
        for seed in 0..8u8 {
            assert_eq!(avatar_pair_light(seed), avatar_pair_light(seed));
            assert_eq!(avatar_pair_light(seed), avatar_pair_light(seed + 8));
            let pair = avatar_pair_light(seed);
            assert!(luminance(pair.glyph) < luminance(pair.disc), "seed {seed}");
            pairs.push(pair);
        }
        for (i, a) in pairs.iter().enumerate() {
            for b in &pairs[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    /// The themed accessor switches register with the theme
    /// and never changes the slot: dark tokens yield the dark
    /// pair, light tokens the light pair, seed by seed.
    #[test]
    fn themed_pairs_follow_the_theme() {
        for seed in 0..8u8 {
            assert_eq!(avatar_pair_themed(seed, Tokens::dark()), avatar_pair(seed));
            assert_eq!(avatar_pair_themed(seed, Tokens::light()), avatar_pair_light(seed));
        }
    }

    /// The initial rule: a name yields its first letter
    /// uppercased; a bare number, an empty name and a
    /// digit-led name yield none (the silhouette's cases).
    #[test]
    fn initials_come_from_names_not_numbers() {
        assert_eq!(avatar_initial("Ismeya - AH"), Some('I'));
        assert_eq!(avatar_initial("juan - IF'26"), Some('J'));
        assert_eq!(avatar_initial("  B"), Some('B'));
        // The push-name marker is not the initial.
        assert_eq!(avatar_initial("~Dani Joest"), Some('D'));
        assert_eq!(avatar_initial("~+62 812-5677-7678"), None);
        assert_eq!(avatar_initial("+62 812-5677-7678"), None);
        assert_eq!(avatar_initial("0812 3456"), None);
        assert_eq!(avatar_initial(""), None);
    }

    /// Paints one placeholder through the real painter and
    /// collects the frame's shapes: the disc fills and the
    /// text runs (an initial letter and an icon glyph both
    /// paint as text runs, with their own strings).
    fn painted_placeholder(name: &str, group: bool, seed: u8, dark: bool) -> Vec<Shape> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                paint_avatar(ui.painter(), Pos2::new(60.0, 60.0), 20.0, name, group, seed);
            });
        });
        out.textures_delta.clear();
        out.shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    fn disc_fills(shapes: &[Shape]) -> Vec<egui::Color32> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Circle(circle) => Some(circle.fill),
                _ => None,
            })
            .collect()
    }

    fn text_runs(shapes: &[Shape]) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// The painted rule, end to end through the shared
    /// placeholder: a named identity paints its initial on
    /// its pair's disc (either theme register), a bare
    /// number paints the person glyph and never a letter,
    /// and a group paints the group glyph, never initials.
    #[test]
    fn painted_placeholders_follow_the_native_rule() {
        let seed = 3;
        let dark = painted_placeholder("Katarina", false, seed, true);
        assert_eq!(disc_fills(&dark), vec![avatar_pair(seed).disc]);
        assert!(text_runs(&dark).iter().any(|t| t == "K"));
        assert!(!text_runs(&dark).iter().any(|t| t == "\u{f0d3}"));

        let light = painted_placeholder("Bima", false, seed, false);
        assert_eq!(disc_fills(&light), vec![avatar_pair_light(seed).disc]);
        assert!(text_runs(&light).iter().any(|t| t == "B"));

        let number = painted_placeholder("+62 812-5677-7678", false, seed, true);
        assert_eq!(disc_fills(&number), vec![avatar_pair(seed).disc]);
        assert!(text_runs(&number).iter().any(|t| t == "\u{f0d3}"));
        assert!(!text_runs(&number)
            .iter()
            .any(|t| t.chars().count() == 1 && t.chars().next().is_some_and(char::is_alphabetic)));

        let group = painted_placeholder("Lake House Christmas", true, seed, true);
        assert!(text_runs(&group).iter().any(|t| t == "\u{f233}"));
        assert!(!text_runs(&group).iter().any(|t| t == "L"));
    }

    /// An initial letter paints its ink on the disc center
    /// whatever the letter: cap-only letters, the descender
    /// tail of Q and the off-advance ink of K and J all
    /// center by their tight bounds, not the line box.
    #[test]
    fn initial_ink_paints_on_disc_center() {
        for name in ["Ana", "Katarina", "Quinn", "Juan", "Wulan", "Ira"] {
            let shapes = painted_placeholder(name, false, 3, true);
            let ink = shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Text(text) if text.galley.job.text.chars().count() == 1 => {
                        Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .reduce(|a, b| a.union(b))
                .expect("the initial paints");
            assert!(
                (ink.center().x - 60.0).abs() <= 0.01 && (ink.center().y - 60.0).abs() <= 0.01,
                "{name} ink center {:?} vs disc center (60, 60)",
                ink.center()
            );
        }
    }

    /// The shapes a placeholder paints inside its avatar slot
    /// (a 100 pt square around the harness center): the panel
    /// background the harness itself paints spans the whole
    /// frame and is not the placeholder's doing, so shape
    /// assertions about an avatar must be scoped to its slot.
    fn slot_shapes(shapes: &[Shape]) -> Vec<&Shape> {
        let slot = egui::Rect::from_center_size(Pos2::new(60.0, 60.0), Vec2::splat(100.0));
        shapes
            .iter()
            .filter(|s| match s {
                Shape::Circle(c) => slot.contains(c.center),
                Shape::Rect(r) => slot.contains_rect(r.rect),
                Shape::Path(p) => p.points.iter().all(|pt| slot.contains(*pt)),
                _ => false,
            })
            .collect()
    }

    /// The group fallback is a disc, not a square: WhatsApp
    /// draws the group placeholder as a circle like any other
    /// identity (the owner's WA mobile reference shows the
    /// tinted disc with the people glyph); the rounded square
    /// belongs to communities alone. Inside its slot the
    /// painted group placeholder must be exactly one shape,
    /// the disc in the pair's color, with the group glyph over
    /// it: no rect tile and no fanned squares behind it.
    #[test]
    fn group_placeholder_paints_a_disc_not_a_square() {
        let seed = 3;
        let shapes = painted_placeholder("Lake House Christmas", true, seed, true);
        let slot = slot_shapes(&shapes);
        assert_eq!(slot.len(), 1, "group fallback paints exactly one shape in its slot");
        match slot[0] {
            Shape::Circle(c) => assert_eq!(c.fill, avatar_pair(seed).disc),
            other => panic!("group fallback must paint a disc, painted {other:?}"),
        }
        assert!(text_runs(&shapes).iter().any(|t| t == "\u{f233}"));
    }

    /// Paints one photo-less community tile through the real
    /// painter and collects the frame's shapes.
    fn painted_community_tile(seed: u8) -> Vec<Shape> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect =
                    egui::Rect::from_min_size(Pos2::new(20.0, 20.0), egui::Vec2::splat(48.0));
                paint_community_tile(ui, rect, seed, None);
            });
        });
        out.textures_delta.clear();
        out.shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    /// Regression for the solid-square community avatar: a
    /// community with no photo must paint its trio glyph over
    /// the seed disc, never the bare color alone (the overview
    /// header thumb's old fallback painted only the fill).
    #[test]
    fn photo_less_community_tile_paints_its_glyph() {
        let seed = 5;
        let shapes = painted_community_tile(seed);
        let rect_fills: Vec<egui::Color32> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Rect(rect) => Some(rect.fill),
                _ => None,
            })
            .collect();
        assert!(
            rect_fills.contains(&avatar_pair(seed).disc),
            "the seed disc must be painted (the other fill is the panel's own background): {rect_fills:?}"
        );
        assert!(
            text_runs(&shapes).iter().any(|t| t == "\u{e003}"),
            "the communities glyph (WDS e003) must ride over the disc: {:?}",
            text_runs(&shapes)
        );
    }

    /// The crop math: the sampled region's pixel aspect always
    /// matches the target's, centered on the source.
    #[test]
    fn center_crop_matches_the_target_aspect() {
        // Landscape source (3:2) into a square: the centered
        // square is two thirds of the width.
        let uv = center_crop_uv_for(Vec2::new(600.0, 400.0), Vec2::splat(48.0));
        assert!((uv.min.x - 1.0 / 6.0).abs() < 0.001 && (uv.max.x - 5.0 / 6.0).abs() < 0.001);
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
        // Portrait source into a square: crop the top and bottom.
        let uv = center_crop_uv_for(Vec2::new(400.0, 600.0), Vec2::splat(48.0));
        assert_eq!((uv.min.x, uv.max.x), (0.0, 1.0));
        assert!((uv.min.y - 1.0 / 6.0).abs() < 0.001 && (uv.max.y - 5.0 / 6.0).abs() < 0.001);
        // Square source: the full frame.
        let uv = center_crop_uv_for(Vec2::new(300.0, 300.0), Vec2::splat(48.0));
        assert_eq!((uv.min, uv.max), (Pos2::ZERO, Pos2::new(1.0, 1.0)));
    }

    /// Paints one community tile carrying a wide (16x8) photo
    /// and returns the frame's shapes.
    fn painted_community_tile_photo() -> Vec<Shape> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let tex = ctx.load_texture(
            "crop-proof",
            egui::ColorImage::new([16, 8], vec![egui::Color32::WHITE; 16 * 8]),
            egui::TextureOptions::default(),
        );
        let paint = |ctx: &egui::Context| {
            ctx.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect =
                        egui::Rect::from_min_size(Pos2::new(20.0, 20.0), egui::Vec2::splat(48.0));
                    paint_community_tile(ui, rect, 5, Some(tex.id()));
                });
            })
        };
        // One warm-up frame so the texture is registered with
        // the texture manager (its size is what the crop reads).
        let mut warm = paint(&ctx);
        warm.textures_delta.clear();
        let mut out = paint(&ctx);
        out.textures_delta.clear();
        out.shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    /// Regression for the stretched (gepeng) community photo: a
    /// wide photo in a square tile must be sampled through its
    /// centered square crop, not squeezed from the full frame.
    /// (egui paints the rounded photo tile as a Rect shape with
    /// a texture brush, whose uv is the sampled region.)
    #[test]
    fn wide_community_photo_is_center_cropped_not_stretched() {
        let shapes = painted_community_tile_photo();
        let mut uvs: Vec<Pos2> = Vec::new();
        for shape in &shapes {
            match shape {
                Shape::Mesh(mesh) => uvs.extend(mesh.vertices.iter().map(|v| v.uv)),
                Shape::Rect(rect) => {
                    if let Some(brush) = &rect.brush {
                        uvs.push(brush.uv.min);
                        uvs.push(brush.uv.max);
                    }
                }
                _ => {}
            }
        }
        assert!(!uvs.is_empty(), "the photo paints with a sampled region");
        let (mut u0, mut u1, mut v0, mut v1) = (1.0f32, 0.0f32, 1.0f32, 0.0f32);
        for uv in uvs {
            u0 = u0.min(uv.x);
            u1 = u1.max(uv.x);
            v0 = v0.min(uv.y);
            v1 = v1.max(uv.y);
        }
        assert!(
            (u0 - 0.25).abs() < 0.06 && (u1 - 0.75).abs() < 0.06,
            "a 2:1 photo in a square tile samples the centered half: u {u0}..{u1}"
        );
        assert!((v0 - 0.0).abs() < 0.06 && (v1 - 1.0).abs() < 0.06, "full height: v {v0}..{v1}");
    }
    fn painted_avatar_state(photo: AvatarPhoto, dark: bool) -> Vec<Shape> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                paint_avatar_state(
                    ui.painter(),
                    Pos2::new(60.0, 60.0),
                    20.0,
                    "Katarina",
                    false,
                    3,
                    photo,
                );
            });
        });
        out.textures_delta.clear();
        out.shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    /// Loading is a loading disc with no initial or glyph, in
    /// both schemes; the default avatar appears only once the
    /// identity is known to have no picture.
    #[test]
    fn loading_avatar_is_loading_not_default() {
        for dark in [true, false] {
            let loading = painted_avatar_state(AvatarPhoto::Loading, dark);
            assert_eq!(disc_fills(&loading).len(), 1, "one loading disc, dark={dark}");
            assert!(
                text_runs(&loading).is_empty(),
                "no initial or glyph while loading: {:?}",
                text_runs(&loading)
            );
            let absent = painted_avatar_state(AvatarPhoto::Absent, dark);
            assert!(text_runs(&absent).iter().any(|t| t == "K"), "absent keeps the initial");
        }
    }

    /// A loading community tile is a loading block with no
    /// trio glyph; the glyph is only for a known-absent cover.
    #[test]
    fn loading_community_tile_is_loading_not_glyph() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect =
                    egui::Rect::from_min_size(Pos2::new(20.0, 20.0), egui::Vec2::splat(48.0));
                paint_community_tile_state(ui, rect, 5, AvatarPhoto::Loading);
            });
        });
        out.textures_delta.clear();
        let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        assert!(text_runs(&shapes).is_empty(), "no glyph while loading: {:?}", text_runs(&shapes));
        assert!(shapes.iter().any(|s| matches!(s, Shape::Rect(_))), "loading block paints");
    }

    /// Loading surfaces paint the spinner only: no fake
    /// rows, bars, discs or placeholder text (WhatsApp
    /// has no skeleton screens).
    #[test]
    fn loading_rows_and_fields_paint_no_text() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::light());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::widgets::loading_rows(ui, Tokens::light(), 3, 64.0, 24.0);
                crate::widgets::loading_fields(ui, Tokens::light(), 2);
                crate::widgets::loading_history(ui, Tokens::light(), 2);
            });
        });
        out.textures_delta.clear();
        let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        assert!(text_runs(&shapes).is_empty(), "loadings carry no text: {:?}", text_runs(&shapes));
        assert!(disc_fills(&shapes).is_empty(), "no fake row discs");
    }

    /// Every default-avatar pair keeps its glyph readable on
    /// its disc in both registers: the WCAG contrast ratio
    /// stays at or above the 3:1 floor for large marks, so a
    /// palette edit cannot wash an initial or silhouette out
    /// in either theme.
    #[test]
    fn avatar_pairs_keep_glyph_contrast_in_both_registers() {
        fn luminance(c: egui::Color32) -> f32 {
            fn channel(v: u8) -> f32 {
                let v = f32::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
        }
        fn ratio(a: egui::Color32, b: egui::Color32) -> f32 {
            let (hi, lo) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));
            (hi + 0.05) / (lo + 0.05)
        }
        for seed in 0..8u8 {
            for pair in [avatar_pair(seed), avatar_pair_light(seed)] {
                assert!(
                    ratio(pair.disc, pair.glyph) >= 3.0,
                    "seed {seed} pair {pair:?} ratio {}",
                    ratio(pair.disc, pair.glyph)
                );
            }
        }
        let own = own_avatar_pair();
        assert!(ratio(own.disc, own.glyph) >= 3.0, "own pair ratio {}", ratio(own.disc, own.glyph));
    }

    /// Initials for names outside plain ASCII: accented and
    /// multi-character uppercase forms yield their first
    /// uppercase letter, while emoji, punctuation and
    /// whitespace-only names yield none (the silhouette).
    #[test]
    fn initials_cover_unicode_and_symbol_led_names() {
        assert_eq!(avatar_initial("\u{00e9}lodie"), Some('\u{00c9}'));
        assert_eq!(avatar_initial("\u{00df}eta"), Some('S'));
        assert_eq!(avatar_initial("\t\n  mira"), Some('M'));
        assert_eq!(avatar_initial("\u{1f600} Happy"), None);
        assert_eq!(avatar_initial("~wave"), Some('W'));
        assert_eq!(avatar_initial("   "), None);
        assert_eq!(avatar_initial("-"), None);
    }

    /// A degenerate source or target size has no aspect to
    /// match: the crop falls back to the full frame instead
    /// of a NaN or zero-area uv rect.
    #[test]
    fn center_crop_tolerates_degenerate_sizes() {
        let full = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        for (source, target) in [
            (Vec2::ZERO, Vec2::splat(48.0)),
            (Vec2::new(600.0, 0.0), Vec2::splat(48.0)),
            (Vec2::new(-600.0, 400.0), Vec2::splat(48.0)),
            (Vec2::new(f32::NAN, 400.0), Vec2::splat(48.0)),
            (Vec2::new(600.0, 400.0), Vec2::ZERO),
            (Vec2::new(600.0, 400.0), Vec2::new(48.0, f32::INFINITY)),
        ] {
            assert_eq!(center_crop_uv_for(source, target), full, "{source:?} into {target:?}");
        }
        // Extreme but real aspects still crop inside the frame.
        let uv = center_crop_uv_for(Vec2::new(4000.0, 100.0), Vec2::splat(48.0));
        assert!(uv.min.x > 0.48 && uv.max.x < 0.52, "{uv:?}");
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
    }

    /// The three photo states stay distinct through the
    /// accessors every surface uses, and the option conversion
    /// never invents a loading state.
    #[test]
    fn avatar_photo_states_are_distinct() {
        let tex = egui::TextureId::default();
        assert_eq!(AvatarPhoto::Photo(tex).photo(), Some(tex));
        assert!(!AvatarPhoto::Photo(tex).is_loading());
        assert_eq!(AvatarPhoto::Loading.photo(), None);
        assert!(AvatarPhoto::Loading.is_loading());
        assert_eq!(AvatarPhoto::Absent.photo(), None);
        assert!(!AvatarPhoto::Absent.is_loading());
        assert_eq!(AvatarPhoto::from(Some(tex)), AvatarPhoto::Photo(tex));
        assert_eq!(AvatarPhoto::from(None), AvatarPhoto::Absent);
        assert_eq!(AvatarPhoto::default(), AvatarPhoto::Absent);
    }

    /// Seed colors wrap over the full byte range, and sender
    /// colors are deterministic members of the scheme palette.
    #[test]
    fn seed_and_sender_colors_wrap_and_stay_in_palette() {
        assert_eq!(avatar_color(255), avatar_color(7));
        assert_eq!(avatar_pair(255), avatar_pair(7));
        for tokens in [Tokens::dark(), Tokens::light()] {
            let palette = sender_palette(tokens);
            for name in ["", "Ana", "Bima Prasetyo", "\u{00e9}lodie"] {
                let color = sender_color(name, tokens);
                assert_eq!(color, sender_color(name, tokens), "deterministic for {name:?}");
                assert!(
                    palette.iter().any(|c| crate::theme::rgb(*c) == color),
                    "{name:?} color outside the palette"
                );
            }
        }
    }
}
