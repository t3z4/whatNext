//! The one avatar facade every GPUI surface paints through:
//! a profile photo when the model carries one, otherwise the
//! native WhatsApp default form for the identity kind. No
//! surface draws its own initial disc any more: chat list,
//! channels, the conversation header and group sender
//! column, and the connect account switcher adopted the
//! facade in batch 11, the surfaces batch 10 left behind.
//!
//! The default forms are the settled egui construction
//! (`crates/ui-kit/src/widgets/avatars.rs`), which records the
//! owner's native evidence, not an invention:
//!
//! * a named person paints the name's first letter (one
//!   letter, never two) in the identity's tint pair;
//! * a bare number or a name with no leading letter paints
//!   the person silhouette in the same pair;
//! * a group paints the group glyph in its tint pair, a
//!   channel the channel glyph in the neutral pair, and a
//!   community the communities glyph on a rounded square;
//! * the signed-in account paints the silhouette in the
//!   neutral gray pair, with no hue;
//! * Meta AI paints the WDS flower in its measured gradient
//!   ([`crate::icons::element_meta_ai`]) on the neutral disc,
//!   driven by the model's `meta_ai` flag the way the egui
//!   row and header read `chat.meta_ai`: the live adapter
//!   sets it from the bot address alone and the demo
//!   dataset carries one labelled fixture, so the kind is
//!   never guessed from a display name. The shell rail
//!   stop is the shell lane's; it paints the same flower
//!   through [`crate::icons::element_meta_ai`].
//!
//! The tint pairs live in [`crate::theme`]. Which slot an
//! identity lands in is UNVERIFIED against native (the egui
//! table says the same): the model now carries
//! `avatar_seed` (derived from the JID by the live adapter,
//! the egui derivation, since the wire carries no seed), and
//! callers whose row has it pass it to [`seeded`].
//! [`seed_for`] stays only for surfaces whose row type has
//! no seed yet.
//!
//! Photo states follow the egui three-state rule as far as
//! the GPUI model can express it: a photo source paints the
//! photo (cover-cropped into the disc), its loading state
//! paints the plain tile disc with no mark standing in, and
//! a failed load or no source paints the default form, which
//! is only honest for an identity known to have no picture.

use std::sync::Arc;

use gpui::{
    div, img, prelude::*, px, AnyElement, FontWeight, Image, ImageFormat, ImageSource, ObjectFit,
};

use crate::icons::{self, Icon};
use crate::theme::{AvatarPair, Color, Theme};

/// Which native default form an identity wears without a
/// photo. The kind is the caller's fact (chat kind, own
/// account, channel), never guessed from the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarKind {
    /// A one-to-one contact: initial letter, or the person
    /// silhouette when the name yields no letter.
    Person,
    /// A group chat: the group glyph in the tint pair.
    Group,
    /// A channel: the channel glyph in the neutral pair.
    Channel,
    /// A community: the communities glyph on a rounded
    /// square, the one non-disc shape native uses.
    Community,
    /// The signed-in account: silhouette, neutral pair.
    Own,
    /// Meta AI: the gradient flower on the neutral disc.
    MetaAi,
}

impl AvatarKind {
    /// The kind a chat row or header paints, from the
    /// chat's own facts in the egui dispatch order
    /// (`paint_chat_avatar_photo_as`): the Meta AI flag
    /// first, then group, then channel, then the own
    /// account's neutral form, then the direct person
    /// form. A delivered photo still wins over every
    /// default form in [`seeded`], the flower included.
    #[must_use]
    pub fn for_chat(chat: &crate::model::Chat) -> Self {
        if chat.meta_ai {
            Self::MetaAi
        } else if chat.is_group() {
            Self::Group
        } else if chat.is_channel() {
            Self::Channel
        } else if chat.own {
            Self::Own
        } else {
            Self::Person
        }
    }

    /// The corner radius at `size`: a disc for every kind
    /// except the community rounded square (egui corner is
    /// 22 percent of the tile width).
    fn radius(self, size: f32) -> f32 {
        match self {
            Self::Community => (size * 0.22).round(),
            _ => size / 2.0,
        }
    }
}

/// The initial a photo-less person paints: the first letter
/// of the display name, uppercased. `None` when the name
/// carries no leading letter (a bare phone number above
/// all): those identities paint the silhouette. Ported from
/// ui-kit `avatar_initial`, push-name marker included.
#[must_use]
pub fn initial(name: &str) -> Option<char> {
    let name = name.trim_start();
    let name = name.strip_prefix('~').map_or(name, str::trim_start);
    let first = name.chars().next()?;
    first.is_alphabetic().then(|| first.to_uppercase().next().unwrap_or(first))
}

/// A stable tint slot seed for an identity name: FNV-1a over
/// the trimmed, lowercased name, so the same identity keeps
/// its hue on every surface. The native assignment rule is
/// UNVERIFIED (see the module note); this only guarantees
/// stability, not the native slot.
#[must_use]
pub fn seed_for(name: &str) -> u8 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.trim().bytes() {
        hash ^= u32::from(byte.to_ascii_lowercase());
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash % 251) as u8
}

/// Paints one avatar at `size` points: the photo when
/// `photo` carries a source, else the native default form
/// for `kind`, tinted by the name's stable seed. The element
/// is decorative (no id, role or label): the row that owns
/// it names the identity, the same split the icon facade
/// uses.
#[must_use]
pub fn element(
    theme: Theme,
    name: &str,
    kind: AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
) -> AnyElement {
    seeded(theme, name, kind, photo, size, seed_for(name))
}

/// [`element`] with an explicit identity seed, for callers
/// whose model already carries the backend `avatar_seed`.
#[must_use]
pub fn seeded(
    theme: Theme,
    name: &str,
    kind: AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
    seed: u8,
) -> AnyElement {
    let size = if size.is_finite() && size > 0.0 { size } else { theme.layout.avatar_list };
    match photo {
        Some(source) => {
            crate::asset_cache::touch(source, crate::asset_cache::ImageClass::Avatar);
            let radius = kind.radius(size);
            let loading = theme;
            let fallback_name = name.to_owned();
            img(source.clone())
                .w(px(size))
                .h(px(size))
                .flex_none()
                .rounded(px(radius))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div()
                        .size(px(size))
                        .flex_none()
                        .rounded(px(radius))
                        .bg(loading.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .with_fallback(move || {
                    default_mark(theme, &fallback_name, kind, size, seed).into_any_element()
                })
                .into_any_element()
        }
        None => default_mark(theme, name, kind, size, seed).into_any_element(),
    }
}

/// An [`ImageSource`] for encoded profile photo bytes, the
/// shape the backend delivers (`AvatarBytes`, JPEG as
/// served; the demo photo is PNG). The format is sniffed
/// from the magic bytes, never assumed from the caller;
/// bytes no known format claims return `None` and the
/// caller paints the default form, the same honesty a
/// failed decode gets from the facade's fallback.
#[must_use]
pub fn photo_source(bytes: &[u8]) -> Option<ImageSource> {
    source_with_class(bytes, crate::asset_cache::ImageClass::Avatar)
}

/// [`photo_source`] for media bytes (message photos,
/// posters, product and wallpaper images): the same
/// sniffing, registered under the media cap of the
/// asset-cache bound instead of the avatar cap, and
/// re-encoded under the Advanced media quality cap
/// when the bytes stand over it (the egui display
/// photo rule; avatars keep their served size).
#[must_use]
pub fn media_source(bytes: &[u8]) -> Option<ImageSource> {
    let format = sniff_format(bytes)?;
    let source = match crate::asset_cache::capped_media_bytes(bytes, format) {
        Some((capped_format, capped)) => {
            ImageSource::Image(Arc::new(Image::from_bytes(capped_format, capped)))
        }
        None => ImageSource::Image(Arc::new(Image::from_bytes(format, bytes.to_vec()))),
    };
    crate::asset_cache::touch(&source, crate::asset_cache::ImageClass::Media);
    Some(source)
}

/// The encoded format the magic bytes claim, or
/// `None` for bytes no known format claims.
fn sniff_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(ImageFormat::Png)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else if bytes.starts_with(b"GIF8") {
        Some(ImageFormat::Gif)
    } else {
        None
    }
}

fn source_with_class(bytes: &[u8], class: crate::asset_cache::ImageClass) -> Option<ImageSource> {
    let format = sniff_format(bytes)?;
    let source = ImageSource::Image(Arc::new(Image::from_bytes(format, bytes.to_vec())));
    crate::asset_cache::touch(&source, class);
    Some(source)
}

/// [`seeded`] for a row whose photo is encoded bytes, the
/// model shape (`Chat.photo`): sniff, then paint through
/// the one facade.
#[must_use]
pub fn seeded_bytes(
    theme: Theme,
    name: &str,
    kind: AvatarKind,
    photo: Option<&[u8]>,
    size: f32,
    seed: u8,
) -> AnyElement {
    let source = photo.and_then(photo_source);
    seeded(theme, name, kind, source.as_ref(), size, seed)
}

/// The community composite geometry at seat `size`, the
/// egui `paint_community_composite` measures: the community
/// square's side (the standalone tile's 1.9 radii), the
/// group circle's diameter (0.68 of the side, inscribed at
/// the square's bottom right) and the circle's left and top
/// offset inside the seat, ring excluded.
#[must_use]
pub fn composite_geometry(size: f32) -> (f32, f32, f32) {
    let side = size * 0.95;
    let circle = side * 0.68;
    let offset = (size - side) / 2.0 + side - circle;
    (side, circle, offset)
}

/// The composite square's photo-less glyph seat: its size
/// (0.46 of the side) and its left and top origin inside
/// the square. The glyph stands centered in the square
/// exactly, origin `(side - glyph) / 2` on both axes,
/// whatever the group circle overlaps: the egui
/// composite offsets it up and left to clear the circle,
/// and the owner overrode that offset on 12 Dec 2026
/// (the glyph stays in the middle, overlap or not).
#[must_use]
pub fn composite_glyph_geometry(side: f32) -> (f32, f32) {
    let glyph = side * 0.46;
    ((side - glyph) / 2.0, glyph)
}

/// The chat list parent-line avatar: the community's own
/// avatar as a large rounded square behind, the group's own
/// avatar as a smaller circle overlapping it at the bottom
/// right with a ring in the row's surface, the native
/// construction the egui composite paints. The square's
/// photo-less glyph stands centered in the square at
/// 0.46 of the side, the group circle overlapping it as
/// it falls (the owner override recorded on
/// [`composite_glyph_geometry`]); the circle's glyph
/// spans 0.58 of its diameter. A delivered photo paints
/// as itself in either element.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn community_composite(
    theme: Theme,
    community_name: &str,
    community_photo: Option<&[u8]>,
    community_seed: u8,
    group_name: &str,
    group_photo: Option<&[u8]>,
    group_seed: u8,
    size: f32,
    surface: Color,
) -> gpui::Div {
    let (side, circle, offset) = composite_geometry(size);
    let square = match community_photo.and_then(photo_source) {
        Some(source) => seeded(
            theme,
            community_name,
            AvatarKind::Community,
            Some(&source),
            side,
            community_seed,
        ),
        None => {
            let pair = pair_for(theme, AvatarKind::Community, community_seed);
            let (glyph_origin, glyph_size) = composite_glyph_geometry(side);
            div()
                .size(px(side))
                .flex_none()
                .rounded(px(AvatarKind::Community.radius(side)))
                .bg(pair.disc.gpui())
                .relative()
                .child(div().absolute().left(px(glyph_origin)).top(px(glyph_origin)).child(glyph(
                    Icon::Group,
                    glyph_size,
                    pair,
                )))
                .into_any_element()
        }
    };
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(
            div()
                .absolute()
                .left(px((size - side) / 2.0))
                .top(px((size - side) / 2.0))
                .child(square),
        )
        .child(
            div()
                .absolute()
                .left(px(offset - 2.0))
                .top(px(offset - 2.0))
                .size(px(circle + 4.0))
                .rounded_full()
                .bg(surface.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(match group_photo.and_then(photo_source) {
                    Some(source) => seeded(
                        theme,
                        group_name,
                        AvatarKind::Group,
                        Some(&source),
                        circle,
                        group_seed,
                    ),
                    None => {
                        let pair = pair_for(theme, AvatarKind::Group, group_seed);
                        div()
                            .size(px(circle))
                            .flex_none()
                            .rounded_full()
                            .bg(pair.disc.gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(Icon::Group, circle * 0.58, pair))
                            .into_any_element()
                    }
                }),
        )
}

/// The photo-less form: the kind's mark on its disc (or the
/// community rounded square). Glyph proportions are the egui
/// painter's: silhouette and channel span 0.67 of the disc,
/// group 0.72, community 0.72 of the tile, the Meta AI
/// flower 0.625, and the initial's font size 0.425 of the
/// disc (cap height about 0.59 of the radius).
fn default_mark(theme: Theme, name: &str, kind: AvatarKind, size: f32, seed: u8) -> gpui::Div {
    let pair = pair_for(theme, kind, seed);
    let disc = div()
        .size(px(size))
        .flex_none()
        .rounded(px(kind.radius(size)))
        .bg(pair.disc.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_color(pair.glyph.gpui());
    match kind {
        AvatarKind::Person => match initial(name) {
            Some(letter) => disc
                .text_size(px(size * 0.425))
                .font_weight(FontWeight::MEDIUM)
                .child(letter.to_string()),
            None => disc.child(glyph(Icon::Person, size * 0.67, pair)),
        },
        AvatarKind::Group => disc.child(glyph(Icon::Group, size * 0.72, pair)),
        AvatarKind::Channel => disc.child(glyph(Icon::Channel, size * 0.67, pair)),
        AvatarKind::Community => disc.child(glyph(Icon::Communities, size * 0.72, pair)),
        AvatarKind::Own => disc.child(glyph(Icon::Person, size * 0.67, pair)),
        AvatarKind::MetaAi => disc.child(icons::element_meta_ai(size * 0.625)),
    }
}

/// One filled vector glyph in the pair's glyph tone: the
/// silhouette and group marks are filled shapes in native,
/// never outline icons.
fn glyph(icon: Icon, size: f32, pair: AvatarPair) -> AnyElement {
    icons::element(icon, size, pair.glyph, true)
}

/// The tint pair a kind paints in: identity hues for person,
/// group and community; the neutral own-account pair for
/// channel, own account and Meta AI.
fn pair_for(theme: Theme, kind: AvatarKind, seed: u8) -> AvatarPair {
    match kind {
        AvatarKind::Person | AvatarKind::Group | AvatarKind::Community => theme.avatar_pair(seed),
        AvatarKind::Channel | AvatarKind::Own | AvatarKind::MetaAi => theme.own_avatar_pair(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;

    #[test]
    fn composite_geometry_inscribes_the_group_circle() {
        // The 49 pt list seat: square 46.55, circle 31.654
        // ending flush with the square's bottom right edge.
        let (side, circle, offset) = composite_geometry(49.0);
        assert!((side - 46.55).abs() < 0.001);
        assert!((circle - side * 0.68).abs() < 0.001);
        assert!((offset + circle - ((49.0 - side) / 2.0 + side)).abs() < 0.001);
        assert!(offset > 0.0 && offset + circle < 49.0);
    }

    #[test]
    fn composite_glyph_stands_centered_in_the_square() {
        // Owner rule, 12 Dec 2026: the community glyph
        // stays in the middle of its square no matter
        // what the group circle overlaps. Origin plus
        // half the glyph size is half the side, both
        // axes, at the list seat and off it.
        for size in [49.0_f32, 40.0, 64.0] {
            let (side, _, _) = composite_geometry(size);
            let (origin, glyph) = composite_glyph_geometry(side);
            assert!((glyph - side * 0.46).abs() < 0.001);
            assert!((origin + glyph / 2.0 - side / 2.0).abs() < 0.001);
            assert!((origin - (side - glyph) / 2.0).abs() < 0.001);
        }
    }

    #[test]
    fn initial_is_one_letter_or_the_silhouette() {
        assert_eq!(initial("Alya Prameswari"), Some('A'));
        assert_eq!(initial("Keluarga"), Some('K'));
        assert_eq!(initial("~Bima"), Some('B'));
        assert_eq!(initial("  citra"), Some('C'));
        // A bare number and an empty name paint the
        // silhouette, never a digit or a question mark.
        assert_eq!(initial("+62 851-9651-9731"), None);
        assert_eq!(initial("628123456789"), None);
        assert_eq!(initial(""), None);
        assert_eq!(initial("   "), None);
    }

    #[test]
    fn seed_is_stable_per_identity() {
        assert_eq!(seed_for("Alya Prameswari"), seed_for(" alya prameswari "));
        assert_ne!(seed_for("Alya"), seed_for("Bima"));
    }

    #[test]
    fn photo_source_sniffs_the_encoded_format() {
        // The demo PNG and a JPEG header both claim a
        // source; unknown or empty bytes claim none, so
        // the default form paints instead of a broken img.
        assert!(photo_source(crate::model::DEMO_PHOTO_PNG).is_some());
        assert!(photo_source(&[0xff, 0xd8, 0xff, 0xe0, 0, 0]).is_some());
        assert!(photo_source(b"RIFF\x00\x00\x00\x00WEBP").is_some());
        assert!(photo_source(b"not an image").is_none());
        assert!(photo_source(&[]).is_none());
    }

    #[test]
    fn for_chat_reads_the_flag_before_the_group_kind() {
        let model = crate::model::DemoModel::demo();
        let kind_of = |id: u32| AvatarKind::for_chat(model.chat(crate::model::ChatId(id)).unwrap());
        // The labelled demo Meta AI fixture, a demo group
        // and a direct chat, in the egui dispatch order.
        assert_eq!(kind_of(8), AvatarKind::MetaAi);
        assert_eq!(kind_of(2), AvatarKind::Group);
        assert_eq!(kind_of(1), AvatarKind::Person);
        // The rest of the egui dispatch: a channel wears
        // the channel glyph and the self chat the neutral
        // own form, never a person initial in a tint pair.
        let mut channel = model.chat(crate::model::ChatId(1)).unwrap().clone();
        channel.kind = crate::model::ChatKind::Channel;
        assert_eq!(AvatarKind::for_chat(&channel), AvatarKind::Channel);
        let mut own = model.chat(crate::model::ChatId(1)).unwrap().clone();
        own.own = true;
        assert_eq!(AvatarKind::for_chat(&own), AvatarKind::Own);
    }

    #[test]
    fn kinds_pick_their_native_pair_and_shape() {
        let dark = Theme::for_scheme(Scheme::Dark);
        let light = Theme::for_scheme(Scheme::Light);
        // Own, channel and Meta AI share the neutral pair in
        // both schemes; a person keeps the hue slot across
        // schemes while the register changes.
        for kind in [AvatarKind::Own, AvatarKind::Channel, AvatarKind::MetaAi] {
            assert_eq!(pair_for(dark, kind, 3), dark.own_avatar_pair());
            assert_eq!(pair_for(light, kind, 3), light.own_avatar_pair());
        }
        assert_ne!(pair_for(dark, AvatarKind::Person, 3), pair_for(light, AvatarKind::Person, 3));
        assert_eq!(AvatarKind::Person.radius(49.0), 24.5);
        assert_eq!(AvatarKind::Community.radius(49.0), 11.0);
    }
}
