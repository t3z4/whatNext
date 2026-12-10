//! Discovery and registration of the device's own color
//! emoji font for the GPUI shell.
//!
//! Emoji are content, and every platform already ships a
//! color emoji typeface the user expects to see: Noto Color
//! Emoji on Linux, Segoe UI Emoji on Windows, Apple Color
//! Emoji on macOS. Nothing is bundled. This module looks
//! that font up on THIS device (the same candidate locations
//! and fontconfig lookup the egui shell uses in
//! `crates/ui-kit/src/emoji_font.rs`, rewritten here so the
//! GPUI crate does not depend on the egui ui-kit) and
//! registers it with GPUI's text system. When no usable
//! color emoji font exists, startup continues exactly as
//! before and emoji keep whatever fallback the platform
//! text backend supplies; that outcome is logged, never
//! fatal and never dressed up as color support.
//!
//! How fallback resolves in the pinned gpui-ce 0.2.2, read
//! in its docs.rs documentation before writing this:
//!
//! * `TextSystem::add_fonts` registers font files by the
//!   family names in each font's name table (not the file
//!   name), takes one byte buffer per file (`Cow::Owned`
//!   for bytes loaded at runtime), and returns an error
//!   when an entry contains no supported face; the Parley
//!   backend checks every entry before registering any, so
//!   a failed call leaves the font set unchanged. That
//!   error is this module's parse validation: a candidate
//!   that passes the signature check but does not parse is
//!   rejected by `add_fonts` and the next candidate is
//!   tried, so no extra font parser dependency is needed.
//! * `FontFallbacks` is the explicit fallback list: family
//!   names tried in order when the primary family lacks a
//!   glyph for a cluster, set on `Font::fallbacks` or
//!   `TextStyle::font_fallbacks`. There is no
//!   `Styled::font_fallbacks` setter in 0.2.2, so the shell
//!   root `div` cannot attach the list through the builder
//!   chain it uses today. [`font_fallbacks`] and
//!   [`EMOJI_FAMILIES`] are the public wiring the shell
//!   lane can apply where it builds a `Font` or
//!   `TextStyle`, or through the style refinement if it
//!   chooses to write that field directly.
//! * A missing face or glyph can still trigger fallback
//!   through the platform text backend (the gpui-ce text
//!   guide), and `TextSystem::all_font_names` reports the
//!   families the backend can already resolve, which on
//!   native platforms includes system fonts. So when the
//!   device emoji family is already resolvable, this module
//!   registers nothing and says so instead of reading a
//!   10-24 MB file to duplicate a face the backend has.
//! * The text guide also warns to register fonts before
//!   the first layout requests the family, because a
//!   fallback shaped first can enter the layout cache.
//!   Unlike the egui shell, which lazy-loads behind a font
//!   epoch that invalidates laid-out text, GPUI gives this
//!   module no such invalidation hook. Registration is
//!   therefore synchronous in `main.rs` before the window
//!   opens: honest blocking on the startup path when a
//!   file actually has to be read, in exchange for the
//!   first frame already shaping with the color face.
//!
//! UNVERIFIED: that shaped emoji clusters actually paint
//! in color. That needs a real window on a device with a
//! color emoji font; registration, family resolution and
//! the fallback list are as far as this lane can prove
//! without pixels.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use gpui::{App, FontFallbacks};

/// The color emoji families, in the order a fallback list
/// should try them. Names are the family names from each
/// font's name table, which is how GPUI resolves a
/// registered or system face. Listing all three is
/// deliberate: a fallback list is portable, and a family
/// the device does not have simply never supplies a glyph.
pub const EMOJI_FAMILIES: &[&str] = &["Noto Color Emoji", "Segoe UI Emoji", "Apple Color Emoji"];

/// The explicit emoji fallback list for a `Font` or
/// `TextStyle`: [`EMOJI_FAMILIES`] in order. The shell
/// root sets only `font_family("sans-serif")` today and
/// gpui-ce 0.2.2 has no `Styled::font_fallbacks` setter,
/// so attaching this list is shell-lane wiring; until
/// then, div text relies on the platform backend fallback
/// described in the module note.
#[must_use]
pub fn font_fallbacks() -> FontFallbacks {
    FontFallbacks::from_fonts(EMOJI_FAMILIES.iter().map(|family| (*family).to_owned()).collect())
}

/// What [`register`] found and did, for the caller's log
/// and for tests of the wiring. Every variant is a normal
/// startup outcome; none of them stops the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmojiFontStatus {
    /// The text backend already resolves this emoji
    /// family from the system fonts, so nothing was read
    /// or registered.
    AlreadyAvailable(&'static str),
    /// The device font at this path was read, validated
    /// and registered with the text system.
    Registered(PathBuf),
    /// No usable color emoji font was found on this
    /// device. Emoji keep the platform fallback.
    NotFound,
}

/// Well-known Linux install locations of Noto Color Emoji,
/// in the order they should be tried. Packaging varies the
/// most on Linux, so this covers the distro layouts plus
/// the per-user font dir under `home` when one is known.
fn linux_candidate_paths(home: Option<&Path>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = [
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-color-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/NotoColorEmoji.ttf",
        "/usr/local/share/fonts/NotoColorEmoji.ttf",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = home {
        paths.push(home.join(".local/share/fonts/NotoColorEmoji.ttf"));
    }
    paths
}

/// The Windows color emoji font: Segoe UI Emoji, shipped
/// with the OS in the system fonts directory.
fn windows_candidate_paths() -> Vec<PathBuf> {
    vec![PathBuf::from(r"C:\Windows\Fonts\seguiemj.ttf")]
}

/// The macOS color emoji font: Apple Color Emoji, shipped
/// with the OS as a TrueType collection.
fn macos_candidate_paths() -> Vec<PathBuf> {
    vec![PathBuf::from("/System/Library/Fonts/Apple Color Emoji.ttc")]
}

/// The candidate locations for this platform, in try
/// order. Empty on platforms with no known device emoji
/// font; registration then reports [`EmojiFontStatus::NotFound`]
/// unless the backend already resolves a family.
fn candidate_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        linux_candidate_paths(std::env::var_os("HOME").map(PathBuf::from).as_deref())
    }
    #[cfg(target_os = "windows")]
    {
        windows_candidate_paths()
    }
    #[cfg(target_os = "macos")]
    {
        macos_candidate_paths()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Asks fontconfig which file backs the generic `emoji`
/// family (Linux only). This honours the user's own
/// fontconfig setup, so a device whose emoji font lives
/// somewhere unusual (Twemoji, a user-installed Noto) is
/// still found. `None` when fontconfig is absent or
/// answers with something unusable.
#[cfg(target_os = "linux")]
fn fc_match_emoji() -> Option<PathBuf> {
    let output =
        std::process::Command::new("fc-match").args(["-f", "%{file}", "emoji"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_fc_match(&String::from_utf8_lossy(&output.stdout))
}

/// The pure half of the fontconfig lookup: fontconfig
/// prints the resolved file path with no decoration under
/// `-f %{file}`; anything empty or not an absolute path is
/// rejected. Kept platform-independent so its tests run
/// everywhere, even though only Linux calls it.
fn parse_fc_match(text: &str) -> Option<PathBuf> {
    let path = text.trim();
    if path.is_empty() || !path.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(path))
}

/// True when the bytes carry a font container signature:
/// a TrueType/OpenType face or a TrueType collection.
/// This is only the cheap prefilter. The real parse
/// validation is `add_fonts` itself, which errors on a
/// file with no supported face; a truncated or corrupt
/// file behind a valid signature is rejected there and
/// the next candidate is tried.
fn looks_like_font(bytes: &[u8]) -> bool {
    matches!(bytes.get(0..4), Some([0x00, 0x01, 0x00, 0x00] | b"true" | b"OTTO" | b"ttcf"))
}

/// The known emoji family the text backend can already
/// resolve, if any. Family names compare case-insensitively
/// because backends do not all report the name table's
/// exact casing.
fn already_available(known_families: &[String]) -> Option<&'static str> {
    EMOJI_FAMILIES.iter().copied().find(|family| {
        known_families.iter().any(|known| known.eq_ignore_ascii_case(family))
    })
}

/// Registers the device's color emoji font with GPUI's
/// text system, or reports why there was nothing to
/// register. Call once at startup, before the first window
/// lays out text (see the module note on the layout
/// cache). Synchronous by design and never fatal: every
/// failure is logged and startup continues with the
/// platform fallback.
pub fn register(cx: &App) -> EmojiFontStatus {
    if let Some(family) = already_available(&cx.text_system().all_font_names()) {
        eprintln!(
            "whatNext-gpui: color emoji family {family} already resolvable from system \
             fonts; nothing to register"
        );
        return EmojiFontStatus::AlreadyAvailable(family);
    }

    // Only the Linux fontconfig lookup below pushes onto
    // the list, so off Linux the binding is never mutated.
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut candidates = candidate_paths();
    #[cfg(target_os = "linux")]
    if let Some(path) = fc_match_emoji() {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    }

    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("whatNext-gpui: could not read {}: {error}", path.display());
                continue;
            }
        };
        if !looks_like_font(&bytes) {
            eprintln!(
                "whatNext-gpui: {} exists but is not a font file, ignoring it",
                path.display()
            );
            continue;
        }
        match cx.text_system().add_fonts(vec![Cow::Owned(bytes)]) {
            Ok(()) => {
                // Name the family the backend now resolves
                // when it is one of the known three. A
                // fontconfig answer such as Twemoji
                // registers under its own family name,
                // which is not in EMOJI_FAMILIES, and the
                // log says that plainly instead of claiming
                // a family it did not verify.
                match already_available(&cx.text_system().all_font_names()) {
                    Some(family) => eprintln!(
                        "whatNext-gpui: registered color emoji font {} as {family}",
                        path.display()
                    ),
                    None => eprintln!(
                        "whatNext-gpui: registered color emoji font {} under a family \
                         outside the known list; explicit fallback wiring will not name it",
                        path.display()
                    ),
                }
                return EmojiFontStatus::Registered(path);
            }
            Err(error) => {
                eprintln!(
                    "whatNext-gpui: {} did not parse as a usable font ({error}), \
                     trying the next candidate",
                    path.display()
                );
            }
        }
    }

    eprintln!(
        "whatNext-gpui: no color emoji font found on this device; emoji keep the \
         platform text fallback"
    );
    EmojiFontStatus::NotFound
}

#[cfg(test)]
mod tests {
    use super::{
        already_available, font_fallbacks, linux_candidate_paths, looks_like_font,
        macos_candidate_paths, parse_fc_match, windows_candidate_paths, EMOJI_FAMILIES,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn linux_candidates_cover_distro_layouts_and_user_dir() {
        let paths = linux_candidate_paths(Some(Path::new("/home/example")));
        assert_eq!(
            paths.first(),
            Some(&PathBuf::from("/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf"))
        );
        assert!(paths.contains(&PathBuf::from(
            "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf"
        )));
        assert_eq!(
            paths.last(),
            Some(&PathBuf::from("/home/example/.local/share/fonts/NotoColorEmoji.ttf"))
        );
        // Without a home dir the per-user candidate is
        // absent, not a relative guess.
        let system_only = linux_candidate_paths(None);
        assert_eq!(system_only.len(), paths.len() - 1);
        assert!(system_only.iter().all(|path| path.is_absolute()));
    }

    #[test]
    fn windows_and_macos_candidates_are_the_os_emoji_fonts() {
        assert_eq!(windows_candidate_paths(), [PathBuf::from(r"C:\Windows\Fonts\seguiemj.ttf")]);
        assert_eq!(
            macos_candidate_paths(),
            [PathBuf::from("/System/Library/Fonts/Apple Color Emoji.ttc")]
        );
    }

    #[test]
    fn fc_match_output_parsing() {
        assert_eq!(
            parse_fc_match("/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf\n"),
            Some(PathBuf::from("/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf"))
        );
        assert_eq!(parse_fc_match(""), None);
        assert_eq!(parse_fc_match("   \n"), None);
        assert_eq!(parse_fc_match("NotoColorEmoji.ttf"), None);
    }

    #[test]
    fn font_magic_is_recognized() {
        assert!(looks_like_font(&[0x00, 0x01, 0x00, 0x00, 1, 2]));
        assert!(looks_like_font(b"true...."));
        assert!(looks_like_font(b"OTTO...."));
        assert!(looks_like_font(b"ttcf...."));
        assert!(!looks_like_font(b"not a font"));
        assert!(!looks_like_font(&[0x00, 0x01]));
        assert!(!looks_like_font(&[]));
    }

    #[test]
    fn already_available_matches_known_families_only() {
        let known = vec!["DejaVu Sans".to_owned(), "noto color emoji".to_owned()];
        assert_eq!(already_available(&known), Some("Noto Color Emoji"));
        assert_eq!(already_available(&["DejaVu Sans".to_owned()]), None);
        assert_eq!(already_available(&[]), None);
    }

    #[test]
    fn fallback_list_names_the_emoji_families_in_order() {
        assert_eq!(font_fallbacks().fallback_list(), EMOJI_FAMILIES);
    }
}
