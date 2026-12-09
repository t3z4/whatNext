//! Avatars and identity painting: avatar discs, the WhatsApp
//! default avatars, the verified badge and per-sender name colors.

use crate::theme::rgb;
use core::theme::{Rgb, Tokens};
use egui::{self, Color32, CornerRadius, Pos2, Stroke, Vec2};

/// A WhatsApp default-avatar tint pair: a tinted disc and the
/// deeper (dark theme: brighter) tone of the mark laid over it,
/// one hue family. What the mark is follows the native rule the
/// owner's current WhatsApp builds show: a photo-less identity
/// with a display name paints the name's initial letter in the
/// pair's glyph tone; a bare number (no name to take a letter
/// from) paints the person silhouette in the same tone. The
/// pair is chosen per identity by seed.
/// The dark pairs are sampled from the owner's WhatsApp; the
/// light pairs for the pink, salmon, purple and blue slots are
/// pixel-sampled from the owner's native light chat list
/// (disc #FFDAE7 / glyph #D42A66, #FEE2D8 / #C4532D,
/// #E8E0FF / #5E47DE, #D2E8FE / #0063CB); the remaining light
/// slots extend the same register (pale pastel disc, deep
/// saturated glyph) to hues the sample does not reach and are
/// UNVERIFIED, as is the seed-to-pair assignment itself:
/// native's exact per-identity assignment rule is not sourced,
/// only the palette register and the letter/silhouette rule
/// are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarPair {
    pub disc: Color32,
    pub glyph: Color32,
}

/// What an identity's profile picture is doing right now, the
/// three states every avatar surface must tell apart. `Photo`
/// paints the picture. `Loading` paints the skeleton disc:
/// the fetch is in flight and whether a picture exists is not
/// known yet, so no initial, silhouette or glyph may stand in
/// for it. `Absent` paints the WhatsApp default avatar: the
/// identity is known to have no picture (a fresh negative, a
/// demo persona without a portrait, a surface with no fetch
/// behind it), and only then is the default honest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarPhoto {
    Photo(egui::TextureId),
    Loading,
    #[default]
    Absent,
}

impl AvatarPhoto {
    /// The texture, when one has landed.
    pub fn photo(self) -> Option<egui::TextureId> {
        match self {
            AvatarPhoto::Photo(tex) => Some(tex),
            AvatarPhoto::Loading | AvatarPhoto::Absent => None,
        }
    }

    /// Whether the picture fetch is still in flight.
    pub fn is_loading(self) -> bool {
        matches!(self, AvatarPhoto::Loading)
    }
}

impl From<Option<egui::TextureId>> for AvatarPhoto {
    fn from(photo: Option<egui::TextureId>) -> Self {
        match photo {
            Some(tex) => AvatarPhoto::Photo(tex),
            None => AvatarPhoto::Absent,
        }
    }
}

/// The dark tint pair for an identity seed. The seed already
/// derives deterministically from the identity (see
/// `Chat::avatar_seed`), so a contact keeps its pair across
/// surfaces and sessions.
pub fn avatar_pair(seed: u8) -> AvatarPair {
    const PALETTE: [AvatarPair; 8] = [
        AvatarPair {
            disc: Color32::from_rgb(0x32, 0x1B, 0x28),
            glyph: Color32::from_rgb(0xEB, 0x7C, 0x9F),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x32, 0x23, 0x1E),
            glyph: Color32::from_rgb(0xF0, 0x9C, 0x7C),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x1A, 0x34, 0x28),
            glyph: Color32::from_rgb(0xD9, 0xF6, 0xE3),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x2B, 0x21, 0x35),
            glyph: Color32::from_rgb(0xC4, 0xA6, 0xE8),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x1E, 0x2A, 0x38),
            glyph: Color32::from_rgb(0x8F, 0xB8, 0xE8),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x22, 0x33, 0x1C),
            glyph: Color32::from_rgb(0xA8, 0xD6, 0x8F),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x33, 0x30, 0x1C),
            glyph: Color32::from_rgb(0xE8, 0xD8, 0x8F),
        },
        AvatarPair {
            disc: Color32::from_rgb(0x1C, 0x30, 0x38),
            glyph: Color32::from_rgb(0x8F, 0xD4, 0xE8),
        },
    ];
    PALETTE[(seed as usize) % PALETTE.len()]
}

/// The light tint pair for an identity seed: the same hue
/// families in the same slot order as [`avatar_pair`], in the
/// light register (pale pastel disc, deep saturated glyph).
/// Slots 0, 1, 3 and 4 are pixel-sampled from the owner's
/// native light chat list; slots 2, 5, 6 and 7 extend the
/// sampled register and are UNVERIFIED.
pub fn avatar_pair_light(seed: u8) -> AvatarPair {
    const PALETTE: [AvatarPair; 8] = [
        AvatarPair {
            disc: Color32::from_rgb(0xFF, 0xDA, 0xE7),
            glyph: Color32::from_rgb(0xD4, 0x2A, 0x66),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xFE, 0xE2, 0xD8),
            glyph: Color32::from_rgb(0xC4, 0x53, 0x2D),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xD8, 0xF3, 0xE5),
            glyph: Color32::from_rgb(0x0E, 0x7A, 0x52),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xE8, 0xE0, 0xFF),
            glyph: Color32::from_rgb(0x5E, 0x47, 0xDE),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xD2, 0xE8, 0xFE),
            glyph: Color32::from_rgb(0x00, 0x63, 0xCB),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xDF, 0xF2, 0xCC),
            glyph: Color32::from_rgb(0x55, 0x8B, 0x0F),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xFC, 0xEF, 0xC7),
            glyph: Color32::from_rgb(0x9C, 0x7A, 0x08),
        },
        AvatarPair {
            disc: Color32::from_rgb(0xD0, 0xF0, 0xF4),
            glyph: Color32::from_rgb(0x0E, 0x7C, 0x96),
        },
    ];
    PALETTE[(seed as usize) % PALETTE.len()]
}

/// The tint pair for an identity under the active theme: the
/// light register on a light theme, the dark register
/// otherwise, the hue slot identical either way so an identity
/// keeps its hue family across themes.
pub fn avatar_pair_themed(seed: u8, t: Tokens) -> AvatarPair {
    if t.is_light() {
        avatar_pair_light(seed)
    } else {
        avatar_pair(seed)
    }
}

/// The tint pair for an identity under the theme the painter's
/// context currently carries: the app applies its resolved
/// tokens to the egui visuals every frame (see
/// `apply_visuals`), so the visuals' dark-mode flag is the
/// painted theme's own luminance, read where the paint happens
/// instead of threading the tokens through every call site.
fn painter_pair(painter: &egui::Painter, seed: u8) -> AvatarPair {
    if painter.ctx().global_style().visuals.dark_mode {
        avatar_pair(seed)
    } else {
        avatar_pair_light(seed)
    }
}

/// The initial a photo-less identity paints: the first letter
/// of the display name, uppercased, the letter native takes.
/// `None` when the name carries no leading letter (a bare
/// phone number above all): those identities paint the person
/// silhouette instead, as native's own number rows do. One
/// native sample showed a letter over a number-titled row,
/// evidently taken from push-name data the row title does not
/// carry; where a surface's name is that number, the
/// silhouette is what the data honestly supports.
pub fn avatar_initial(name: &str) -> Option<char> {
    let first = name.trim_start().chars().next()?;
    first.is_alphabetic().then(|| first.to_uppercase().next().unwrap_or(first))
}

/// Paints one photo-less identity's mark on a filled disc of
/// its pair: the initial letter when the name yields one, the
/// person silhouette otherwise. The letter's cap height is
/// about 0.59 of the radius, the proportion measured on the
/// owner's native samples; the silhouette spans about half
/// the disc, the proportion WhatsApp's own fallback uses.
fn paint_identity_mark(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    pair: AvatarPair,
    name: &str,
) {
    painter.circle_filled(center, radius, pair.disc);
    match avatar_initial(name) {
        Some(initial) => {
            // Optical centre: CENTER_CENTER centres the
            // line box, whose descender space sits below the
            // cap, so a bare initial reads high in the disc.
            // A small downward shift centres the cap itself.
            painter.text(
                center + egui::Vec2::new(0.0, radius * 0.04),
                egui::Align2::CENTER_CENTER,
                initial.to_string(),
                crate::theme::medium(radius * 0.85),
                pair.glyph,
            );
        }
        None => {
            crate::icons::draw(
                painter,
                crate::icons::Icon::Person,
                center,
                radius * 1.1,
                pair.glyph,
                pair.disc,
            );
        }
    }
}

/// The own account's default-avatar pair: neutral grays, a light
/// gray silhouette on a slate disc, sampled from the owner's
/// WhatsApp settings home. WhatsApp gives the signed-in account
/// no hue, unlike contacts.
pub fn own_avatar_pair() -> AvatarPair {
    AvatarPair {
        disc: Color32::from_rgb(0x66, 0x76, 0x83),
        glyph: Color32::from_rgb(0xD0, 0xD7, 0xDD),
    }
}

/// Bright disc colors for the painted marks that are not the
/// no-photo identity fallback: the AI avatar's disc, the
/// community announcement row's override disc and the community
/// cover placeholder.
pub fn avatar_color(seed: u8) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(0xE1, 0x70, 0x76),
        Color32::from_rgb(0xED, 0x9F, 0x5A),
        Color32::from_rgb(0xA6, 0x95, 0xE7),
        Color32::from_rgb(0x7B, 0xC8, 0x62),
        Color32::from_rgb(0x6E, 0xC9, 0xCB),
        Color32::from_rgb(0x65, 0xAA, 0xDD),
        Color32::from_rgb(0xEE, 0x7A, 0xAE),
        Color32::from_rgb(0x5E, 0xB8, 0x8F),
    ];
    PALETTE[(seed as usize) % PALETTE.len()]
}

/// Paints the default avatar centred at `center`: the
/// identity's initial letter (or the person silhouette for a
/// name with no leading letter) in the identity's themed tint
/// pair, or the group treatment for a group.
pub fn paint_avatar(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    group: bool,
    seed: u8,
) {
    if group {
        paint_group_avatar(painter, center, radius, seed);
    } else {
        paint_identity_mark(painter, center, radius, painter_pair(painter, seed), name);
    }
}

/// [`paint_avatar`] with the picture state: the photo when
/// it landed, the skeleton disc while it loads, the default
/// form only when the identity is known to have no picture.
pub fn paint_avatar_state(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    group: bool,
    seed: u8,
    photo: AvatarPhoto,
) {
    match photo {
        AvatarPhoto::Photo(tex) => paint_photo_avatar(painter, center, radius, tex),
        AvatarPhoto::Loading => super::paint_skeleton_disc(painter, center, radius),
        AvatarPhoto::Absent => paint_avatar(painter, center, radius, name, group, seed),
    }
}

/// The person case of [`paint_avatar`]: a one-to-one identity
/// with a display name, never a group.
pub fn paint_person_avatar(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    seed: u8,
) {
    paint_identity_mark(painter, center, radius, painter_pair(painter, seed), name);
}

/// The no-name case of [`paint_avatar`]: the identity has no
/// display name to take an initial from (a call or row whose
/// chat is not loaded), so it paints the silhouette, or the
/// group treatment for a group.
pub fn paint_avatar_unnamed(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    group: bool,
    seed: u8,
) {
    paint_avatar(painter, center, radius, "", group, seed);
}

/// The person avatar with its picture state: the photo when
/// it landed, the skeleton disc while it loads, the default
/// initial/silhouette only when the identity is known to have
/// no picture.
pub fn paint_person_avatar_state(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    seed: u8,
    photo: AvatarPhoto,
) {
    match photo {
        AvatarPhoto::Photo(tex) => paint_photo_avatar(painter, center, radius, tex),
        AvatarPhoto::Loading => super::paint_skeleton_disc(painter, center, radius),
        AvatarPhoto::Absent => paint_person_avatar(painter, center, radius, name, seed),
    }
}

/// The no-name avatar with its picture state, for a call or
/// row whose chat is not loaded: loading paints the skeleton
/// disc, never the silhouette standing in for an identity
/// that has not arrived yet.
pub fn paint_avatar_unnamed_state(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    group: bool,
    seed: u8,
    photo: AvatarPhoto,
) {
    match photo {
        AvatarPhoto::Photo(tex) => paint_photo_avatar(painter, center, radius, tex),
        AvatarPhoto::Loading => super::paint_skeleton_disc(painter, center, radius),
        AvatarPhoto::Absent => paint_avatar_unnamed(painter, center, radius, group, seed),
    }
}

/// The own account's default avatar: the person silhouette in
/// the neutral gray pair (see [`own_avatar_pair`]).
pub fn paint_own_avatar(painter: &egui::Painter, center: Pos2, radius: f32) {
    let pair = own_avatar_pair();
    painter.circle_filled(center, radius, pair.disc);
    crate::icons::draw(
        painter,
        crate::icons::Icon::Person,
        center,
        radius * 1.1,
        pair.glyph,
        pair.disc,
    );
}

/// The own account's avatar as the native new-chat panel paints
/// it: a light teal silhouette on a dark teal disc, measured
/// from the native panel's self row (disc #092D2F, glyph
/// #42C7B8). Panel-local on purpose: the Settings surfaces keep
/// the neutral gray pair (see [`own_avatar_pair`]), this panel's
/// native evidence carries the teal pair.
pub fn paint_own_avatar_new_chat(painter: &egui::Painter, center: Pos2, radius: f32) {
    let disc = Color32::from_rgb(0x09, 0x2D, 0x2F);
    let glyph = Color32::from_rgb(0x42, 0xC7, 0xB8);
    painter.circle_filled(center, radius, disc);
    crate::icons::draw(painter, crate::icons::Icon::Person, center, radius * 1.1, glyph, disc);
}

/// The group default avatar: the group glyph in the identity's
/// tint pair on a disc, the same construction as every other
/// identity fallback in the app. WhatsApp draws the group
/// placeholder as a circle like any contact (the owner's WA
/// mobile reference shows the plain tinted disc with the
/// people glyph); the rounded square belongs to communities
/// alone (`paint_community_tile`, the composite's community
/// element). This painter used to draw a rounded square with
/// two plainer squares fanned behind it, which put a
/// community-shaped tile on every group surface.
pub fn paint_group_avatar(painter: &egui::Painter, center: Pos2, radius: f32, seed: u8) {
    let pair = painter_pair(painter, seed);
    painter.circle_filled(center, radius, pair.disc);
    crate::icons::draw(
        painter,
        crate::icons::Icon::Group,
        center,
        radius * 1.16,
        pair.glyph,
        pair.disc,
    );
}

/// The channel default avatar: the broadcast bubble glyph in
/// the neutral gray pair, the reference client's channel mark.
pub fn paint_channel_avatar(painter: &egui::Painter, center: Pos2, radius: f32) {
    let pair = own_avatar_pair();
    painter.circle_filled(center, radius, pair.disc);
    crate::icons::draw(
        painter,
        crate::icons::Icon::Channel,
        center,
        radius * 1.1,
        pair.glyph,
        pair.disc,
    );
}

/// A community's identity tile: a rounded square carrying the
/// community's own photo when the caller resolved one, painted
/// into `rect`. The photo is sampled through the centered crop
/// of its real aspect for the rect's aspect, so a photo that is
/// not square itself fills the tile undistorted (the first
/// version of this tile, and the home header that reused it,
/// sampled a crop computed from the demo cover's aspect or the
/// full frame, and any other photo rendered stretched). Without
/// a photo the tile is the seed tint pair with the communities
/// trio glyph over it, the same fallback rule every other avatar
/// in the app follows. The overview's header thumb used to paint
/// the bare seed color with no glyph in this branch, which read
/// as a broken solid square next to rows whose fallbacks all
/// carry their glyph.
pub fn paint_community_tile(
    ui: &egui::Ui,
    rect: egui::Rect,
    seed: u8,
    photo: Option<egui::TextureId>,
) {
    paint_community_tile_state(ui, rect, seed, photo.into());
}

/// The community tile with its picture state: while the
/// community picture loads the tile is a skeleton block in
/// the tile's own rounded-square shape, never the trio glyph
/// standing in for a picture that may still arrive; the glyph
/// tile is only for a community known to have no picture.
pub fn paint_community_tile_state(ui: &egui::Ui, rect: egui::Rect, seed: u8, photo: AvatarPhoto) {
    let corner = (rect.width() * 0.22).round() as u8;
    match photo {
        AvatarPhoto::Loading => {
            let fill = super::skeleton_fill_painter(ui.painter(), 0);
            ui.painter().rect_filled(rect, CornerRadius::same(corner), fill);
        }
        AvatarPhoto::Photo(tex) => {
            let uv = texture_size(ui, tex)
                .map(|size| center_crop_uv_for(size, rect.size()))
                .unwrap_or_else(|| egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
            egui::Image::new((tex, rect.size())).uv(uv).corner_radius(corner).paint_at(ui, rect);
        }
        AvatarPhoto::Absent => {
            let painter = ui.painter();
            let pair = painter_pair(painter, seed);
            painter.rect_filled(rect, CornerRadius::same(corner), pair.disc);
            crate::icons::draw(
                painter,
                crate::icons::Icon::Communities,
                rect.center(),
                rect.width() * 0.62,
                pair.glyph,
                pair.disc,
            );
        }
    }
}

/// The fallback avatar for AI chats (Meta AI) known to have
/// no profile picture: the
/// neutral own-account disc carrying WhatsApp's own Meta
/// AI glyph (the WDS flower the rail paints), never an
/// invented crystal or sparkle mark. The bot's real
/// picture, once the avatar pipeline has it, outranks
/// this disc like any other chat's photo (see the
/// dispatch below).
pub fn paint_ai_avatar(painter: &egui::Painter, center: Pos2, radius: f32, disc: Color32) {
    painter.circle_filled(center, radius, disc);
    crate::icons::draw(
        painter,
        crate::icons::Icon::MetaAi,
        center,
        radius * 1.25,
        Color32::from_rgba_unmultiplied(255, 255, 255, 240),
        disc,
    );
}

/// Avatar dispatch with an optional profile photo: a chat
/// with a photo wears the photo, clipped to the disc, groups
/// included (a group's own picture outranks the generic group
/// tile, as in WhatsApp); every other case falls through to
/// the painted forms.
pub fn paint_chat_avatar_photo(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    chat: &core::model::Chat,
    photo: Option<egui::TextureId>,
) {
    paint_chat_avatar_photo_as(painter, center, radius, chat, photo.into(), false);
}

/// The same dispatch for the signed-in account's own chat: a
/// one-to-one own chat without a photo wears the own account's
/// neutral gray default, not a contact tint pair.
pub fn paint_chat_avatar_photo_own(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    chat: &core::model::Chat,
    photo: Option<egui::TextureId>,
) {
    paint_chat_avatar_photo_as(painter, center, radius, chat, photo.into(), true);
}

/// The chat avatar dispatch with the picture state: while
/// the picture loads, every kind (contact, group, channel,
/// Meta AI, own account) paints the skeleton disc; the
/// default forms, the Meta AI glyph disc included, are only
/// for a chat known to have no picture.
pub fn paint_chat_avatar_state(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    chat: &core::model::Chat,
    photo: AvatarPhoto,
) {
    paint_chat_avatar_photo_as(painter, center, radius, chat, photo, false);
}

/// The own-account form of [`paint_chat_avatar_state`].
pub fn paint_chat_avatar_state_own(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    chat: &core::model::Chat,
    photo: AvatarPhoto,
) {
    paint_chat_avatar_photo_as(painter, center, radius, chat, photo, true);
}

fn paint_chat_avatar_photo_as(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    chat: &core::model::Chat,
    photo: AvatarPhoto,
    own_account: bool,
) {
    if photo.is_loading() {
        super::paint_skeleton_disc(painter, center, radius);
    } else if let Some(tex) = photo.photo() {
        paint_photo_avatar(painter, center, radius, tex);
    } else if chat.meta_ai {
        paint_ai_avatar(painter, center, radius, own_avatar_pair().disc);
    } else if chat.kind == core::model::ChatKind::Group {
        paint_group_avatar(painter, center, radius, chat.avatar_seed);
    } else if chat.kind == core::model::ChatKind::Channel {
        paint_channel_avatar(painter, center, radius);
    } else if own_account {
        paint_own_avatar(painter, center, radius);
    } else {
        paint_avatar(painter, center, radius, &chat.title, false, chat.avatar_seed);
    }
}

/// A profile photo clipped to a disc: a textured circle fan with
/// the image's centre mapped to the disc's centre.
pub fn paint_photo_avatar(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    tex: egui::TextureId,
) {
    paint_photo_avatar_cropped(
        painter,
        center,
        radius,
        tex,
        egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
    );
}

/// The photo avatar with its texture sampled from `uv`
/// instead of the full frame: the composite's group circle
/// passes the texture's centered square crop, so a photo
/// whose aspect is not 1:1 fills the circle undistorted
/// instead of being squeezed into it.
pub fn paint_photo_avatar_cropped(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    tex: egui::TextureId,
    uv: egui::Rect,
) {
    const SEGMENTS: usize = 40;
    let mut mesh = egui::Mesh::with_texture(tex);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: uv.center(),
        color: egui::Color32::WHITE,
    });
    for i in 0..SEGMENTS {
        let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let (sin, cos) = angle.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + egui::vec2(cos * radius, sin * radius),
            uv: Pos2::new(
                uv.center().x + 0.5 * uv.width() * cos,
                uv.center().y + 0.5 * uv.height() * sin,
            ),
            color: egui::Color32::WHITE,
        });
    }
    for i in 0..SEGMENTS {
        let rim = 1 + i as u32;
        let next = 1 + ((i + 1) % SEGMENTS) as u32;
        mesh.indices.extend_from_slice(&[0, rim, next]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The centered sub-rect of a `source`-sized texture whose
/// pixel aspect matches `target`'s aspect: sampling a photo
/// through it fills the target without stretching, whatever
/// the photo's own aspect. A square target always gets the
/// centered square of the source.
pub fn center_crop_uv_for(source: Vec2, target: Vec2) -> egui::Rect {
    let src_aspect = source.x / source.y.max(1.0);
    let target_aspect = target.x / target.y.max(1.0);
    if target_aspect >= src_aspect {
        // Target is wider than the source: full width, crop height.
        let f = src_aspect / target_aspect;
        let y0 = (1.0 - f) / 2.0;
        egui::Rect::from_min_max(Pos2::new(0.0, y0), Pos2::new(1.0, y0 + f))
    } else {
        // Target is narrower: full height, crop width.
        let f = target_aspect / src_aspect;
        let x0 = (1.0 - f) / 2.0;
        egui::Rect::from_min_max(Pos2::new(x0, 0.0), Pos2::new(x0 + f, 1.0))
    }
}

/// A texture's pixel size, read from the texture manager:
/// the crop math above needs the photo's real aspect, which
/// a bare TextureId does not carry.
fn texture_size(ui: &egui::Ui, tex: egui::TextureId) -> Option<Vec2> {
    let manager = ui.ctx().tex_manager();
    let manager = manager.read();
    manager.meta(tex).map(|meta| Vec2::new(meta.size[0] as f32, meta.size[1] as f32))
}

/// The community group row's composite avatar, the native
/// chat list's construction for a group that belongs to a
/// community (measured on image-5632bfe4 and image-b1283f27):
/// the community's own avatar as a large rounded square
/// behind at the top left of the slot, and the group's own
/// avatar as a smaller circle overlapping it at the bottom
/// right in front. In the references the square spans the
/// same side as a standalone group tile and the circle's
/// diameter is about 0.68 of that side, inscribed at the
/// square's bottom-right corner with a thin rim in the
/// row's surface color separating the two elements.
///
/// The community element paints from the community entity's
/// own rendering inputs, the ones the community home itself
/// uses: the community's photo when the caller resolved one,
/// otherwise the tint pair of the community's `avatar_seed`
/// with the group glyph. The group element is the group's
/// own avatar in circular form: its photo clipped to the
/// circle, otherwise its tint pair with the group glyph.
/// Sourcing, stated honestly: the composite uses the
/// community entity's own seed/photo, the same inputs as the
/// community home; in live mode that seed is currently
/// derived from the community name in community.rs because
/// real community metadata does not exist yet.
/// The community glyph does not sit at the square's centre:
/// the group circle inscribed at the bottom right covers
/// that centre almost entirely. It sits in the square's
/// exposed upper-left area, sized to read fully there, with
/// the circle overlapping only its bottom-right edge (the
/// native crops, image-5632bfe4, show the same arrangement).
/// `radius` is the row's avatar radius (hover lift included),
/// so the composite scales with the row like every avatar.
/// `row_surface` is the row's actual painted background
/// (selected wash included), used for the circle's rim so
/// the rim follows the surface the row rests on.
#[allow(clippy::too_many_arguments)]
pub fn paint_community_composite(
    ui: &egui::Ui,
    center: Pos2,
    radius: f32,
    group_chat: &core::model::Chat,
    group_photo: Option<egui::TextureId>,
    community_seed: u8,
    community_photo: Option<egui::TextureId>,
    row_surface: Color32,
) {
    paint_community_composite_state(
        ui,
        center,
        radius,
        group_chat,
        group_photo.into(),
        community_seed,
        community_photo.into(),
        row_surface,
    );
}

/// The composite with picture states: a loading community
/// picture paints the skeleton square and a loading group
/// picture the skeleton circle, each in its element's shape;
/// the glyph forms are only for elements known to have no
/// picture.
#[allow(clippy::too_many_arguments)]
pub fn paint_community_composite_state(
    ui: &egui::Ui,
    center: Pos2,
    radius: f32,
    group_chat: &core::model::Chat,
    group_photo: AvatarPhoto,
    community_seed: u8,
    community_photo: AvatarPhoto,
    row_surface: Color32,
) {
    let painter = ui.painter();
    // The community square: the standalone group tile's side
    // and corner, centred on the slot like every other tile.
    let side = radius * 1.9;
    let corner = side * 0.22;
    let square = egui::Rect::from_center_size(center, Vec2::splat(side));
    match community_photo {
        AvatarPhoto::Loading => {
            let fill = super::skeleton_fill_painter(painter, 0);
            painter.rect_filled(square, CornerRadius::same(corner.round() as u8), fill);
        }
        AvatarPhoto::Photo(tex) => {
            let uv = texture_size(ui, tex)
                .map(|size| center_crop_uv_for(size, square.size()))
                .unwrap_or_else(|| egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
            egui::Image::new((tex, square.size()))
                .uv(uv)
                .corner_radius(CornerRadius::same(corner.round() as u8))
                .paint_at(ui, square);
        }
        AvatarPhoto::Absent => {
            let pair = painter_pair(painter, community_seed);
            painter.rect_filled(square, CornerRadius::same(corner.round() as u8), pair.disc);
            // The glyph in the square's exposed upper-left
            // area: offset up and left from the square's
            // centre by 0.17 of the side and sized 0.46 of
            // the side, so its body clears the group circle
            // (centre offset 0.16, radius 0.34 of the side)
            // and only its bottom-right edge meets it.
            let glyph_center = center + Vec2::new(-side * 0.17, -side * 0.17);
            crate::icons::draw(
                painter,
                crate::icons::Icon::Group,
                glyph_center,
                side * 0.46,
                pair.glyph,
                pair.disc,
            );
        }
    }
    // The group circle, inscribed at the square's bottom
    // right: its rim is a ring in the row's own surface
    // color painted first, so the circle reads as a separate
    // element laid over the square, as in the references,
    // without a foreign ring on a selected or hovered row.
    let circle_r = side * 0.34;
    let circle_center = center + Vec2::splat(side / 2.0 - circle_r);
    painter.circle_filled(circle_center, circle_r + 2.0, row_surface);
    match group_photo {
        AvatarPhoto::Loading => {
            let fill = super::skeleton_fill_painter(painter, 1);
            painter.circle_filled(circle_center, circle_r, fill);
        }
        AvatarPhoto::Photo(tex) => {
            let uv = texture_size(ui, tex)
                .map(|size| center_crop_uv_for(size, Vec2::splat(1.0)))
                .unwrap_or_else(|| egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
            paint_photo_avatar_cropped(painter, circle_center, circle_r, tex, uv);
        }
        AvatarPhoto::Absent => {
            let pair = painter_pair(painter, group_chat.avatar_seed);
            painter.circle_filled(circle_center, circle_r, pair.disc);
            crate::icons::draw(
                painter,
                crate::icons::Icon::Group,
                circle_center,
                circle_r * 1.16,
                pair.glyph,
                pair.disc,
            );
        }
    }
}

/// The verified badge: a scalloped disc in the theme's success
/// color with a white check, WhatsApp-style.
pub fn verified_badge(painter: &egui::Painter, center: Pos2, radius: f32, t: Tokens) {
    let mut pts = Vec::with_capacity(24);
    for i in 0..24 {
        let angle = std::f32::consts::TAU * i as f32 / 24.0;
        let rr = if i % 2 == 0 { radius } else { radius * 0.84 };
        pts.push(center + Vec2::new(angle.cos() * rr, angle.sin() * rr));
    }
    painter.add(egui::Shape::convex_polygon(pts, rgb(t.badge_bg), Stroke::NONE));
    // The check is the icon font's glyph, like every other
    // check in the app; the scalloped disc stays, it is the
    // badge's shape, not an icon.
    crate::icons::draw(
        painter,
        crate::icons::Icon::Check,
        center,
        radius * 1.1,
        Color32::WHITE,
        rgb(t.badge_bg),
    );
}

/// The sender-name palette for the scheme: six colors chosen
/// for contrast on the bubble background. The stream assigns
/// them per conversation without replacement (see
/// `assign_sender_colors` in the conversation stream); the
/// standalone `sender_color` below is the fallback for surfaces
/// that name a sender outside a conversation.
pub fn sender_palette(t: Tokens) -> [Rgb; 6] {
    if t.is_light() {
        [
            Rgb(0xD9, 0x2B, 0x2B),
            Rgb(0x00, 0x80, 0x69),
            Rgb(0x7B, 0x3F, 0xB5),
            Rgb(0xC7, 0x51, 0x03),
            Rgb(0x1D, 0x6F, 0xB8),
            Rgb(0xA8, 0x1C, 0x6B),
        ]
    } else {
        [
            Rgb(0xFF, 0x8A, 0x80),
            Rgb(0x82, 0xB1, 0xFF),
            Rgb(0xEA, 0x80, 0xFC),
            Rgb(0xFF, 0xD1, 0x80),
            Rgb(0xA7, 0xFF, 0xEB),
            Rgb(0xCC, 0xFF, 0x90),
        ]
    }
}

/// Deterministic per-person color for group sender names.
/// Real WhatsApp colors each member's name; so do we.
pub fn sender_color(name: &str, t: Tokens) -> Color32 {
    let palette = sender_palette(t);
    let hash: usize = name.bytes().map(usize::from).sum();
    rgb(palette[hash % palette.len()])
}

#[cfg(test)]
#[path = "avatars_tests.rs"]
mod tests;
