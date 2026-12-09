//! Interned bundled font families: the names egui font ids
//! carry, shared instead of allocated per call.

/// The bold UI family (the bundled bold subset face).
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, named_family("bold"))
}

/// The oblique UI family (the bundled oblique subset face).
pub fn oblique(size: f32) -> egui::FontId {
    egui::FontId::new(size, named_family("oblique"))
}

/// A named font family with its name shared, not allocated:
/// `FontFamily::Name` holds an `Arc<str>`, and building one
/// from a string literal allocates a fresh copy of the name
/// on every call. Icon and label painters build font ids
/// per glyph and per row, so the bundled families' names
/// are interned once and cloned by refcount from there.
/// An unlisted name still works, allocated as before.
pub fn named_family(name: &'static str) -> egui::FontFamily {
    use std::sync::{Arc, OnceLock};
    macro_rules! interned {
        ($slot:ident, $name:literal) => {{
            static $slot: OnceLock<Arc<str>> = OnceLock::new();
            egui::FontFamily::Name($slot.get_or_init(|| Arc::from($name)).clone())
        }};
    }
    match name {
        "semibold" => interned!(SEMIBOLD, "semibold"),
        "medium" => interned!(MEDIUM, "medium"),
        "bold" => interned!(BOLD, "bold"),
        "oblique" => interned!(OBLIQUE, "oblique"),
        "whatNext-material" => interned!(MATERIAL, "whatNext-material"),
        "whatNext-material-filled" => interned!(MATERIAL_FILLED, "whatNext-material-filled"),
        "whatNext-wds" => interned!(WDS, "whatNext-wds"),
        "whatNext-wds-filled" => interned!(WDS_FILLED, "whatNext-wds-filled"),
        other => egui::FontFamily::Name(other.into()),
    }
}

/// The semibold UI family for names and headings: egui has no
/// weight axis, so weights are separate families. The native
/// emphasis weight is the Roboto variable `wght` 545
/// . No variable Roboto face is bundled, so this
/// family leads with the bundled static Roboto SemiBold face
/// (600), which brackets 545 from above, with Medium (500)
/// second for any glyph the SemiBold subset lacks, and Inter
/// SemiBold (600) behind it per glyph: the rendered emphasis
/// stays Roboto first, like native, at 600 instead of 500.
pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, named_family("semibold"))
}

/// The medium UI family (Roboto Medium) for emphasised labels.
pub fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, named_family("medium"))
}

