//! Tests for the empty-state pictograms: native glyph
//! scale, raster aspect, and the generated set.

use super::{calls_tiles_scale, fit_pictogram, pictogram_for, Pictogram};
use eframe::egui::Vec2;

#[test]
fn destination_pictograms_are_native_glyphs_without_raster() {
    // WhatsApp has originals for these three and shows
    // them as plain grey filled glyphs; a generated
    // raster here is the mismatch the owner rejected.
    for (pictogram, icon) in [
        (Pictogram::Status, crate::icons::Icon::Status),
        (Pictogram::Channels, crate::icons::Icon::Channel),
        (Pictogram::Communities, crate::icons::Icon::Communities),
    ] {
        assert_eq!(pictogram.native_glyph().map(|(i, _)| i), Some(icon));
        assert!(pictogram.bytes().is_none(), "{pictogram:?} carries no asset");
        assert!(pictogram.name().is_none());
    }
    assert_eq!(pictogram_for(crate::icons::Icon::Communities), Pictogram::Communities);
    assert_eq!(pictogram_for(crate::icons::Icon::Status), Pictogram::Status);
    assert_eq!(pictogram_for(crate::icons::Icon::Channel), Pictogram::Channels);
}

#[test]
fn native_glyph_sizes_are_the_measured_ink_sizes() {
    assert_eq!(Pictogram::Status.display_size(), Vec2::new(73.0, 72.0));
    assert_eq!(Pictogram::Channels.display_size(), Vec2::new(73.0, 73.0));
    assert_eq!(Pictogram::Communities.display_size(), Vec2::new(86.0, 54.0));
}

#[test]
fn native_glyph_ink_spans_the_display_rect() {
    // The font-size factor times the glyph's ink width
    // in em fractions lands the ink exactly on the
    // display width, and the display height follows the
    // ink height at that scale (within rounding): the
    // Communities factor once claimed 22/24 ink for a
    // glyph that inks the full em, painting it about
    // 8 pt wider than its rect.
    for (pictogram, ink_w, ink_h) in [
        (Pictogram::Status, 20.0 / 24.0, 19.7 / 24.0),
        (Pictogram::Channels, 20.0 / 24.0, 20.0 / 24.0),
        (Pictogram::Communities, 24.0 / 24.0, 15.0 / 24.0),
    ] {
        let (_, factor) = pictogram.native_glyph().expect("native glyph");
        let size = pictogram.display_size();
        let font_size = size.x * factor;
        assert!(
            (font_size * ink_w - size.x).abs() <= 0.5,
            "{pictogram:?} ink width {} vs rect {}",
            font_size * ink_w,
            size.x
        );
        assert!(
            (font_size * ink_h - size.y).abs() <= 1.0,
            "{pictogram:?} ink height {} vs rect {}",
            font_size * ink_h,
            size.y
        );
    }
}

#[test]
fn lists_intro_asset_matches_its_display_aspect() {
    // The stored raster is exactly twice the display
    // size in each dimension, so painting it into the
    // display rect cannot stretch the artwork (the
    // 512 x 272 file with its renderer margin stretched
    // about 6 percent sideways in the 240 x 120 rect).
    let img =
        image::load_from_memory(Pictogram::ListsIntro.bytes().expect("raster")).expect("decodes");
    let size = Pictogram::ListsIntro.display_size();
    assert_eq!(img.width() as f32, size.x * 2.0);
    assert_eq!(img.height() as f32, size.y * 2.0);
}

#[test]
fn generated_set_stays_raster_for_surfaces_whatsapp_lacks() {
    // The audit's other half: surfaces WhatsApp has no
    // empty-state original for keep the generated
    // illustrations, and ListsIntro keeps WhatsApp Web's
    // own artwork. None of them is a native glyph.
    for pictogram in [
        Pictogram::CommunitiesIntro,
        Pictogram::ListsIntro,
        Pictogram::Bug,
        Pictogram::Search,
        Pictogram::Chat,
        Pictogram::Call,
        Pictogram::Star,
        Pictogram::Archive,
        Pictogram::Group,
        Pictogram::Lock,
        Pictogram::Label,
        Pictogram::Person,
        Pictogram::Catalog,
        Pictogram::Media,
    ] {
        assert!(pictogram.native_glyph().is_none(), "{pictogram:?}");
        assert!(pictogram.bytes().is_some_and(|b| !b.is_empty()), "{pictogram:?}");
    }
}

#[test]
fn pictograms_and_calls_tiles_fit_a_narrow_pane() {
    // Wide surfaces keep the measured sizes untouched.
    assert_eq!(fit_pictogram(Vec2::new(240.0, 120.0), 440.0), Vec2::new(240.0, 120.0));
    assert_eq!(calls_tiles_scale(800.0), 1.0);
    // A 272 pt pane leaves 240 pt inside the insets: the
    // Lists intro fits exactly and the Calls row scales
    // to the same inner width instead of clipping.
    assert_eq!(fit_pictogram(Vec2::new(240.0, 120.0), 272.0), Vec2::new(240.0, 120.0));
    let shrunk = fit_pictogram(Vec2::new(240.0, 120.0), 152.0);
    assert_eq!(shrunk, Vec2::new(120.0, 60.0), "aspect kept while shrinking");
    assert!((330.0 * calls_tiles_scale(272.0) - 240.0).abs() < 0.01);
    assert_eq!(calls_tiles_scale(32.0), 0.0);
}
