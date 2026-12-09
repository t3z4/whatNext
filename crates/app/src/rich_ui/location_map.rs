//! The attach-menu location picker map: OpenStreetMap
//! tiles under a draggable pin, place search through Nominatim.
//!
//! Privacy: tile and search requests happen only while the
//! picker dialog is open, because the fetch channel and tile
//! cache live inside the draft and die with it. Nothing is
//! fetched for a received location card; that stays the
//! payload's own snapshot. Requests carry a whatNext
//! User-Agent, as the OSM tile and Nominatim policies require,
//! and the map paints the OpenStreetMap attribution. In the
//! dark scheme the standard tiles are darkened on the client
//! (invert, hue-rotate back, desaturate) so the map sits in
//! the dark dialog instead of glaring out of it; the tile
//! source and attribution are unchanged. There is no
//! current-location button: the app has no geolocation
//! source, and a button that guessed would be a fake.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::state::{
    LocationDraft, LocationFetch, LocationSearchHit, LocationSearchState, LocationTile,
};
use core::theme::Tokens;

use crate::theme::rgb;

/// Tile edge in pixels, the OSM raster standard.
const TILE_PX: f64 = 256.0;
/// Web Mercator latitude bound.
const MAX_LATITUDE: f64 = 85.051_128_78;
const MIN_ZOOM: u8 = 3;
const MAX_ZOOM: u8 = 18;
const USER_AGENT: &str = "whatNext (https://github.com/t3z4/whatNext)";
/// Response caps for the two fixed-host fetches below. A tile
/// is a 256 px PNG and a search answer is five short entries,
/// so both caps sit far above a real answer and far below a
/// body worth buffering from a broken or hostile endpoint.
const MAX_TILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SEARCH_BYTES: u64 = 1024 * 1024;
/// Largest tile edge accepted after decoding. The tile
/// source serves 256 px tiles; anything larger is not a tile
/// and decoding it only spends memory.
const MAX_TILE_EDGE: u32 = 512;
/// Tile cache bound for one picker session. A 256 px tile is
/// 256 KiB decoded, and panning or zooming across a city
/// otherwise keeps every tile it ever showed alive until the
/// dialog closes. 96 tiles (about 24 MiB) holds several
/// viewports around the pin; tiles past the bound that are
/// off screen are dropped and refetched if panned back to.
const MAX_MAP_TILES: usize = 96;

/// Drops off-screen tiles once the cache passes its bound.
/// Visible tiles always stay, whatever the count.
fn prune_tile_cache(
    tiles: &mut std::collections::HashMap<(u8, u32, u32), LocationTile>,
    visible: &[(u8, u32, u32)],
) {
    if tiles.len() > MAX_MAP_TILES {
        tiles.retain(|key, _| visible.contains(key));
    }
}

/// World-pixel coordinates of a point at a zoom level (Web
/// Mercator, origin at the north-west corner).
pub(crate) fn world_pixel(latitude: f64, longitude: f64, zoom: u8) -> (f64, f64) {
    let scale = TILE_PX * f64::from(1u32 << zoom);
    let lat = latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    let x = (longitude + 180.0) / 360.0 * scale;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * scale;
    (x, y)
}

/// The latitude/longitude at a world-pixel point.
pub(crate) fn lat_lon_at_pixel(x: f64, y: f64, zoom: u8) -> (f64, f64) {
    let scale = TILE_PX * f64::from(1u32 << zoom);
    let longitude = x / scale * 360.0 - 180.0;
    let n = std::f64::consts::PI * (1.0 - 2.0 * y / scale);
    let latitude = n.sinh().atan().to_degrees();
    (latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE), longitude.clamp(-180.0, 180.0))
}

/// The tile containing a point at a zoom level.
#[cfg(test)]
pub(crate) fn tile_at(latitude: f64, longitude: f64, zoom: u8) -> (u32, u32) {
    let (x, y) = world_pixel(latitude, longitude, zoom);
    let max = (1u32 << zoom) - 1;
    (
        ((x / TILE_PX).floor() as i64).clamp(0, i64::from(max)) as u32,
        ((y / TILE_PX).floor() as i64).clamp(0, i64::from(max)) as u32,
    )
}

/// The OpenStreetMap link for a received location card, or
/// `None` when the coordinates are not a real place. The
/// values are sender-controlled payload, so a non-finite or
/// out-of-range pair opens nothing instead of handing the
/// system browser a malformed link.
pub(crate) fn osm_map_url(latitude: f64, longitude: f64) -> Option<String> {
    if !latitude.is_finite()
        || !longitude.is_finite()
        || !(-90.0..=90.0).contains(&latitude)
        || !(-180.0..=180.0).contains(&longitude)
    {
        return None;
    }
    Some(format!(
        "https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=16/{latitude}/{longitude}"
    ))
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        // The hosts are fixed in code. A redirect would leave
        // them, so it yields no tile and no results instead of
        // being followed to an endpoint nobody chose.
        .max_redirects(0)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Darkens one tile's RGBA pixels for the dark scheme: the
/// standard client-side dark-map treatment (invert, then
/// hue-rotate 180 degrees so greens stay green and roads
/// stay warm, then desaturate and dim a step). Pure and
/// unit-tested; alpha is untouched.
pub(crate) fn darken_tile_pixels(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let (r, g, b) =
            (255.0 - f32::from(px[0]), 255.0 - f32::from(px[1]), 255.0 - f32::from(px[2]));
        // Hue-rotate 180 degrees (the CSS filter matrix).
        let (r, g, b) = (
            -0.574 * r + 1.430 * g + 0.144 * b,
            0.426 * r + 0.430 * g + 0.144 * b,
            0.426 * r + 1.430 * g - 0.856 * b,
        );
        // Desaturate toward luma and dim, so the map reads
        // as a dark surface under the dialog, not a photo.
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let mix = |c: f32| ((luma + (c - luma) * 0.82) * 0.92).clamp(0.0, 255.0) as u8;
        px[0] = mix(r);
        px[1] = mix(g);
        px[2] = mix(b);
    }
}

/// Fetches one tile's pixels on a worker thread. Failure is a
/// `None` result, never a panic and never a fake tile. In
/// the dark scheme the pixels are darkened before they
/// reach the texture (see `darken_tile_pixels`).
fn spawn_tile_fetch(draft: &LocationDraft, key: (u8, u32, u32), dark: bool) {
    let tx = draft.fetch_tx.clone();
    std::thread::spawn(move || {
        let (zoom, x, y) = key;
        let url = format!("https://tile.openstreetmap.org/{zoom}/{x}/{y}.png");
        let pixels = http_agent()
            .get(&url)
            .call()
            .ok()
            .and_then(|mut response| {
                response.body_mut().with_config().limit(MAX_TILE_BYTES).read_to_vec().ok()
            })
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .filter(|image| image.width() <= MAX_TILE_EDGE && image.height() <= MAX_TILE_EDGE)
            .map(|image| {
                let rgba = image.to_rgba8();
                let (width, height) = rgba.dimensions();
                let mut raw = rgba.into_raw();
                if dark {
                    darken_tile_pixels(&mut raw);
                }
                (raw, width, height)
            });
        let _ = tx.send(LocationFetch::Tile { key, pixels });
    });
}

/// Runs a Nominatim place search on a worker thread. Any
/// failure (network, status, shape) is an honest `Err`.
fn spawn_search(draft: &LocationDraft, query: String) {
    let tx = draft.fetch_tx.clone();
    std::thread::spawn(move || {
        let outcome = search_places(&query);
        let _ = tx.send(LocationFetch::Search(outcome));
    });
}

fn search_places(query: &str) -> Result<Vec<LocationSearchHit>, ()> {
    let mut response = http_agent()
        .get("https://nominatim.openstreetmap.org/search")
        .query("format", "jsonv2")
        .query("limit", "5")
        .query("q", query)
        .call()
        .map_err(|_| ())?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_SEARCH_BYTES)
        .read_to_string()
        .map_err(|_| ())?;
    parse_search_results(&body)
}

/// Parses Nominatim's JSON array into hits, skipping entries
/// whose coordinates do not parse.
pub(crate) fn parse_search_results(body: &str) -> Result<Vec<LocationSearchHit>, ()> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| ())?;
    let entries = value.as_array().ok_or(())?;
    let mut hits = Vec::new();
    for entry in entries {
        let (Some(name), Some(lat), Some(lon)) = (
            entry.get("display_name").and_then(|v| v.as_str()),
            entry.get("lat").and_then(|v| v.as_str()).and_then(|v| v.parse::<f64>().ok()),
            entry.get("lon").and_then(|v| v.as_str()).and_then(|v| v.parse::<f64>().ok()),
        ) else {
            continue;
        };
        // Coordinates outside the valid ranges (or not
        // finite, which a JSON string can still spell) are
        // not a place the pin can stand on.
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            continue;
        }
        hits.push(LocationSearchHit { name: name.to_owned(), latitude: lat, longitude: lon });
    }
    Ok(hits)
}

/// Drains finished fetches into the draft: tiles become
/// textures, a search outcome replaces the result list.
fn drain_fetches(ctx: &egui::Context, draft: &mut LocationDraft) {
    while let Ok(fetch) = draft.fetch_rx.try_recv() {
        match fetch {
            LocationFetch::Tile { key, pixels } => {
                let slot = match pixels {
                    Some((rgba, width, height)) => {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width as usize, height as usize],
                            &rgba,
                        );
                        LocationTile::Ready(ctx.load_texture(
                            format!("osm-tile-{}-{}-{}", key.0, key.1, key.2),
                            image,
                            egui::TextureOptions::LINEAR,
                        ))
                    }
                    None => LocationTile::Failed,
                };
                // A landing for a tile the cache already
                // pruned does not regrow it past the bound;
                // panning back refetches through the paint
                // path's missing-tile spawn.
                if draft.tiles.len() < MAX_MAP_TILES || draft.tiles.contains_key(&key) {
                    draft.tiles.insert(key, slot);
                }
            }
            LocationFetch::Search(Ok(hits)) => {
                draft.search_state = if hits.is_empty() {
                    LocationSearchState::Empty
                } else {
                    LocationSearchState::Idle
                };
                draft.results = hits;
            }
            LocationFetch::Search(Err(())) => {
                draft.search_state = LocationSearchState::Failed;
                draft.results.clear();
            }
        }
    }
}

/// The location dialog's content width: a wide landscape
/// rectangle (the map is the content, so the dialog takes
/// the map's shape, not the 400 pt form-dialog class),
/// clamped so the whole dialog still fits a narrow window
/// with a margin on both sides.
pub(crate) fn location_dialog_content_width(screen_width: f32) -> f32 {
    (screen_width - 96.0).clamp(280.0, 832.0)
}

/// The map's height for a content width: roughly 16:9 at
/// full width so the pin has country around it, never so
/// tall that the header and footer leave the window, and
/// never a postage stamp on a narrow window.
pub(crate) fn location_map_height(content_width: f32, screen_height: f32) -> f32 {
    let target = (content_width * 0.54).clamp(260.0, 452.0);
    target.min((screen_height - 372.0).max(200.0))
}

/// Draws the map surface into the dialog: the tiles and pin
/// fill the whole rectangle, the place search floats over
/// its top-left corner (the map-app anatomy: search is a
/// layer on the map, not a form row above it), the zoom
/// capsule floats at the right edge, and the attribution
/// sits quiet in the bottom-left. The dialog owns the
/// header and the footer bar (place name, coordinates,
/// actions); this owns everything inside the map rect.
/// Returns nothing; the draft carries every change.
pub(crate) fn draw_location_map(ui: &mut egui::Ui, t: Tokens, draft: &mut LocationDraft) {
    drain_fetches(ui.ctx(), draft);
    let width = ui.available_width();
    let height = location_map_height(width, ui.ctx().content_rect().height());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    // The loading ground: one flat tile-rung fill while
    // tiles load, never a bordered grid of empty cells.
    painter.rect_filled(rect, egui::CornerRadius::same(t.radius.panel), rgb(t.bg_tile));

    let (any_ready, any_failed, pin_pos, (origin_x, origin_y)) =
        paint_map_tiles(ui, t, draft, rect, &painter);
    // The honest tile-failure state: no tile arrived at all,
    // so the map says so in the middle instead of posing as
    // an empty grey rectangle. The pin still works.
    if any_failed && !any_ready {
        let label = crate::i18n::t("attach.location_tiles_failed");
        let galley =
            painter.layout_no_wrap(label, crate::theme::medium(13.0), rgb(t.text_secondary));
        let chip = Rect::from_center_size(
            rect.center(),
            Vec2::new(galley.size().x + 28.0, galley.size().y + 16.0),
        );
        painter.rect_filled(
            chip.translate(Vec2::new(0.0, 3.0)),
            egui::CornerRadius::same(t.radius.panel),
            Color32::from_black_alpha(48),
        );
        painter.rect_filled(chip, egui::CornerRadius::same(t.radius.panel), rgb(t.bg_panel));
        painter.rect_stroke(
            chip,
            egui::CornerRadius::same(t.radius.panel),
            Stroke::new(1.0_f32, layer_stroke(t)),
            egui::StrokeKind::Inside,
        );
        painter.galley(chip.center() - galley.size() / 2.0, galley, rgb(t.text_secondary));
    }

    // Pin at its coordinates, tip on the point. Drawn by
    // hand (head disc, tapered tip, white centre, ground
    // shadow) at one fixed geometry, so it renders
    // identically at every dialog width and theme instead
    // of depending on an icon glyph's hole alignment.
    if rect.contains(pin_pos) {
        draw_pin(&painter, t, pin_pos);
    }

    // Attribution, as the OSM tile policy requires: legible,
    // quiet, out of the pin's way in the bottom-left.
    let attribution = "© OpenStreetMap contributors";
    let galley = painter.layout_no_wrap(
        attribution.to_owned(),
        FontId::proportional(10.0),
        rgb(t.text_secondary),
    );
    let chip = Rect::from_min_size(
        Pos2::new(rect.min.x + 10.0, rect.max.y - galley.size().y - 14.0),
        Vec2::new(galley.size().x + 12.0, galley.size().y + 6.0),
    );
    painter.rect_filled(
        chip,
        egui::CornerRadius::same(t.radius.micro),
        rgb(t.bg_panel).gamma_multiply(0.92),
    );
    painter.galley(chip.min + Vec2::new(6.0, 3.0), galley, rgb(t.text_secondary));

    // The floating layers. Their rects are computed first so
    // the map's own click/drag/wheel handling below can stay
    // out of their way.
    let search_rect = Rect::from_min_size(
        rect.min + Vec2::splat(14.0),
        Vec2::new((rect.width() - 92.0).clamp(200.0, 392.0), 46.0),
    );
    let panel_rect = search_panel_rect(search_rect, draft);
    let zoom_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - 54.0, rect.center().y - 44.0),
        Vec2::new(40.0, 88.0),
    );
    let over_layer = |pos: Pos2| {
        search_rect.contains(pos)
            || zoom_rect.contains(pos)
            || panel_rect.is_some_and(|panel| panel.contains(pos))
    };

    map_interaction(ui, draft, rect, &response, pin_pos, (origin_x, origin_y), &over_layer);
    draw_search_layer(ui, t, draft, search_rect, panel_rect);
    draw_zoom_capsule(ui, t, draft, zoom_rect);
}

/// The map pin at `tip`: a danger-red head with a white
/// centre and ring, a tapered tip landing on the point,
/// and a soft ground shadow. One geometry everywhere.
fn draw_pin(painter: &egui::Painter, t: Tokens, tip: Pos2) {
    let head = Pos2::new(tip.x, tip.y - 30.0);
    painter.circle_filled(Pos2::new(tip.x, tip.y + 2.0), 7.0, Color32::from_black_alpha(72));
    // Tapered tip from the head's lower flanks to the point.
    painter.add(egui::Shape::convex_polygon(
        vec![Pos2::new(head.x - 11.0, head.y + 10.0), Pos2::new(head.x + 11.0, head.y + 10.0), tip],
        rgb(t.danger),
        Stroke::NONE,
    ));
    painter.circle_filled(head, 16.0, rgb(t.danger));
    painter.circle_stroke(head, 16.0, Stroke::new(2.0_f32, Color32::WHITE));
    painter.circle_filled(head, 6.0, Color32::WHITE);
}

/// The hairline that separates a floating layer (search
/// pill, zoom capsule, results panel, failure chip) from
/// the tiles under it: the border rung stepped toward the
/// faint ink, visible on light tiles where the plain
/// border rung vanishes.
pub(crate) fn layer_stroke(t: Tokens) -> Color32 {
    rgb(core::theme::mix(t.border, t.text_faint, 0.45))
}

/// Paints the visible tiles (spawning fetches for the
/// missing ones; the cache lives and dies with the draft)
/// and rounds the map corners. Returns (any tile ready,
/// any tile failed, pin position, world-pixel origin) for
/// the pin, failure state and interaction that follow.
fn paint_map_tiles(
    ui: &egui::Ui,
    t: Tokens,
    draft: &mut LocationDraft,
    rect: Rect,
    painter: &egui::Painter,
) -> (bool, bool, Pos2, (f64, f64)) {
    let zoom = draft.zoom;
    let (center_x, center_y) = world_pixel(draft.center_latitude, draft.center_longitude, zoom);
    let origin_x = center_x - f64::from(rect.width()) / 2.0;
    let origin_y = center_y - f64::from(rect.height()) / 2.0;
    let first_tile_x = (origin_x / TILE_PX).floor() as i64;
    let first_tile_y = (origin_y / TILE_PX).floor() as i64;
    let tiles_across = (f64::from(rect.width()) / TILE_PX).ceil() as i64 + 1;
    let tiles_down = (f64::from(rect.height()) / TILE_PX).ceil() as i64 + 1;
    let max_tile = i64::from((1u32 << zoom) - 1);

    // Tiles carry the scheme they were fetched for; a
    // theme switch while the dialog is open refetches
    // instead of leaving bright tiles in a dark dialog
    // (or darkened ones in a light dialog).
    let dark = !t.is_light();
    if draft.tiles_dark.is_some_and(|fetched_dark| fetched_dark != dark) {
        draft.tiles.clear();
    }
    draft.tiles_dark = Some(dark);
    let mut missing: Vec<(u8, u32, u32)> = Vec::new();
    let mut visible: Vec<(u8, u32, u32)> = Vec::new();
    let mut any_ready = false;
    let mut any_failed = false;
    let mut any_loading = false;
    for ty in first_tile_y..first_tile_y + tiles_down {
        for tx in first_tile_x..first_tile_x + tiles_across {
            if tx < 0 || ty < 0 || tx > max_tile || ty > max_tile {
                continue;
            }
            let key = (zoom, tx as u32, ty as u32);
            visible.push(key);
            let tile_rect = Rect::from_min_size(
                Pos2::new(
                    rect.min.x + (tx as f64 * TILE_PX - origin_x) as f32,
                    rect.min.y + (ty as f64 * TILE_PX - origin_y) as f32,
                ),
                Vec2::splat(TILE_PX as f32),
            );
            match draft.tiles.get(&key) {
                Some(LocationTile::Ready(texture)) => {
                    any_ready = true;
                    painter.image(
                        texture.id(),
                        tile_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                Some(LocationTile::Failed) => any_failed = true,
                Some(LocationTile::Loading) => any_loading = true,
                None => missing.push(key),
            }
        }
    }
    if !missing.is_empty() {
        any_loading = true;
    }
    for key in missing {
        draft.tiles.insert(key, LocationTile::Loading);
        spawn_tile_fetch(draft, key, dark);
    }
    prune_tile_cache(&mut draft.tiles, &visible);
    // Only a visible tile still loading (or a search in
    // flight) needs the repaint tick; an off-screen fetch
    // landing changes nothing on screen.
    if any_loading || draft.search_state == LocationSearchState::Searching {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
    // Round the map's corners against the dialog fill: the
    // tiles are square, so the four corner wedges outside
    // the panel radius are painted back in the dialog's own
    // surface colour.
    paint_map_corners(painter, rect, f32::from(t.radius.panel), crate::theme::popup_fill(t));

    let (pin_x, pin_y) = world_pixel(draft.pin_latitude, draft.pin_longitude, zoom);
    let pin_pos =
        Pos2::new(rect.min.x + (pin_x - origin_x) as f32, rect.min.y + (pin_y - origin_y) as f32);
    (any_ready, any_failed, pin_pos, (origin_x, origin_y))
}

/// Map interaction: drag pans, a click drops the pin,
/// dragging near the pin moves it, wheel zooms. Pointers
/// over the floating layers are left to those layers.
#[allow(clippy::too_many_arguments)]
fn map_interaction(
    ui: &egui::Ui,
    draft: &mut LocationDraft,
    rect: Rect,
    response: &egui::Response,
    pin_pos: Pos2,
    origin: (f64, f64),
    over_layer: &impl Fn(Pos2) -> bool,
) {
    let zoom = draft.zoom;
    let (origin_x, origin_y) = origin;
    let (pin_x, pin_y) = world_pixel(draft.pin_latitude, draft.pin_longitude, zoom);
    let (center_x, center_y) = world_pixel(draft.center_latitude, draft.center_longitude, zoom);
    // Interaction: drag pans the map, a click drops the pin,
    // dragging near the pin moves the pin, wheel zooms.
    let pointer = response.interact_pointer_pos();
    // The map wears the drag cursor family every map wears:
    // an open hand over the tiles, a closed hand while
    // panning, and the pointing hand near the pin, where a
    // drag moves the pin instead of the map. The floating
    // layers keep their own cursors.
    let hover = ui.input(|i| i.pointer.hover_pos());
    if response.dragged() && !pointer.is_some_and(over_layer) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if response.hovered() && !hover.is_some_and(over_layer) {
        let near_pin = hover.is_some_and(|pos| pos.distance(pin_pos) < 40.0);
        ui.ctx().set_cursor_icon(if near_pin {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Grab
        });
    }
    if response.dragged() && !pointer.is_some_and(over_layer) {
        let delta = response.drag_delta();
        let near_pin = pointer.is_some_and(|pos| pos.distance(pin_pos) < 40.0);
        if near_pin {
            let (lat, lon) =
                lat_lon_at_pixel(pin_x + f64::from(delta.x), pin_y + f64::from(delta.y), zoom);
            draft.pin_latitude = lat;
            draft.pin_longitude = lon;
        } else {
            let (lat, lon) = lat_lon_at_pixel(
                center_x - f64::from(delta.x),
                center_y - f64::from(delta.y),
                zoom,
            );
            draft.center_latitude = lat;
            draft.center_longitude = lon;
        }
    }
    if response.clicked() {
        if let Some(pos) = pointer.filter(|pos| !over_layer(*pos)) {
            let (lat, lon) = lat_lon_at_pixel(
                origin_x + f64::from(pos.x - rect.min.x),
                origin_y + f64::from(pos.y - rect.min.y),
                zoom,
            );
            draft.pin_latitude = lat;
            draft.pin_longitude = lon;
        }
    }
    if response.hovered() && !ui.input(|i| i.pointer.hover_pos()).is_some_and(over_layer) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll > 24.0 && draft.zoom < MAX_ZOOM {
            draft.zoom += 1;
        } else if scroll < -24.0 && draft.zoom > MIN_ZOOM {
            draft.zoom -= 1;
        }
    }
}

/// The results/state panel's rect under the search bar, when
/// there is anything to show: result rows, or one honest
/// state row (searching, failed, empty). `None` keeps the
/// map clean while the user is just looking at it.
fn search_panel_rect(search_rect: Rect, draft: &LocationDraft) -> Option<Rect> {
    let rows = if draft.results.is_empty() {
        match draft.search_state {
            LocationSearchState::Idle => return None,
            _ => 1,
        }
    } else {
        draft.results.len().min(5)
    };
    Some(Rect::from_min_size(
        Pos2::new(search_rect.min.x, search_rect.max.y + 8.0),
        Vec2::new(search_rect.width(), rows as f32 * 46.0 + 8.0),
    ))
}

/// The floating search bar and its results panel: one pill
/// (search glyph, field, clear, the Search action in the
/// accent) and, under it, the panel of place rows. Picking
/// a row moves the centre and the pin and fills an empty
/// place name, exactly as the old list did.
fn draw_search_layer(
    ui: &mut egui::Ui,
    t: Tokens,
    draft: &mut LocationDraft,
    search_rect: Rect,
    panel_rect: Option<Rect>,
) {
    let mut start_search = false;
    let mut layer = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(search_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    layer.set_clip_rect(search_rect);
    let painter = layer.painter().clone();
    painter.rect_filled(
        search_rect.translate(Vec2::new(0.0, 3.0)),
        egui::CornerRadius::same(23),
        Color32::from_black_alpha(40),
    );
    painter.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        search_rect,
        egui::CornerRadius::same(23),
        rgb(t.bg_panel),
        Stroke::new(1.0_f32, layer_stroke(t)),
        egui::StrokeKind::Inside,
    )));
    layer.add_space(14.0);
    let (icon_rect, _) = layer.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    crate::icons::draw(
        &painter,
        crate::icons::Icon::Search,
        icon_rect.center(),
        19.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    layer.add_space(8.0);
    let has_query = !draft.search.trim().is_empty();
    let action_w = if has_query { 76.0 } else { 0.0 };
    let clear_w = if draft.search.is_empty() { 0.0 } else { 30.0 };
    let field_w = (search_rect.width() - 14.0 - 20.0 - 8.0 - clear_w - action_w - 12.0).max(60.0);
    let field = layer.add(
        egui::TextEdit::singleline(&mut draft.search)
            .hint_text(crate::i18n::t("attach.location_search_hint"))
            .font(FontId::proportional(14.5))
            .frame(egui::Frame::NONE)
            .desired_width(field_w),
    );
    if field.has_focus() {
        super::picker_cells::focus_ring(&painter, search_rect, 23, t);
    }
    if field.lost_focus() && layer.input(|i| i.key_pressed(egui::Key::Enter)) && has_query {
        start_search = true;
    }
    if clear_w > 0.0 {
        let (clear_rect, clear_resp) = layer.allocate_exact_size(Vec2::splat(30.0), Sense::click());
        let hov = crate::anim::hover_factor(&layer, "location_search_clear", clear_resp.hovered());
        if hov > 0.001 {
            painter.circle_filled(
                clear_rect.center(),
                13.0,
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 160.0) as u8),
            );
        }
        crate::icons::draw(
            &painter,
            crate::icons::Icon::X,
            clear_rect.center(),
            16.0,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        let clear_label = crate::i18n::t("attach.location_search_clear");
        super::picker_cells::tile_label(&clear_resp, clear_label.clone());
        if clear_resp.has_focus() {
            painter.circle_stroke(clear_rect.center(), 14.25, Stroke::new(1.5_f32, rgb(t.accent)));
        }
        if clear_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(clear_label)
            .clicked()
        {
            draft.search.clear();
            draft.results.clear();
            draft.search_state = LocationSearchState::Idle;
        }
    }
    if has_query {
        let searching = draft.search_state == LocationSearchState::Searching;
        let label = crate::i18n::t("attach.location_search");
        let action_sense = if searching { Sense::hover() } else { Sense::click() };
        let (action_rect, action_resp) =
            layer.allocate_exact_size(Vec2::new(action_w, 34.0), action_sense);
        let hov = crate::anim::hover_factor(&layer, "location_search_go", action_resp.hovered());
        if hov > 0.001 && !searching {
            painter.rect_filled(
                action_rect,
                egui::CornerRadius::same(17),
                crate::theme::glass_wash(t, t.chip_active, (hov * 200.0) as u8),
            );
        }
        if action_resp.has_focus() && !searching {
            painter.rect_stroke(
                action_rect,
                egui::CornerRadius::same(17),
                Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        action_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, !searching, label.clone())
        });
        painter.text(
            action_rect.center(),
            Align2::CENTER_CENTER,
            &label,
            crate::theme::semibold(13.5),
            rgb(if searching { t.text_faint } else { t.accent }),
        );
        super::picker_cells::tile_label_enabled(&action_resp, !searching, label.clone());
        if !searching && action_resp.has_focus() {
            super::picker_cells::focus_ring(&painter, action_rect, 17, t);
        }
        if !searching && action_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            start_search = true;
        }
    }
    if start_search {
        draft.search_state = LocationSearchState::Searching;
        draft.results.clear();
        spawn_search(draft, draft.search.trim().to_owned());
    }

    let Some(panel) = panel_rect else { return };
    let painter = ui.painter_at(panel);
    painter.rect_filled(
        panel.translate(Vec2::new(0.0, 3.0)),
        egui::CornerRadius::same(t.radius.panel),
        Color32::from_black_alpha(40),
    );
    painter.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        panel,
        egui::CornerRadius::same(t.radius.panel),
        rgb(t.bg_panel),
        Stroke::new(1.0_f32, layer_stroke(t)),
        egui::StrokeKind::Inside,
    )));
    if draft.results.is_empty() {
        let (text, color) = match draft.search_state {
            LocationSearchState::Searching => {
                (crate::i18n::t("attach.location_searching"), t.text_secondary)
            }
            LocationSearchState::Failed => {
                (crate::i18n::t("attach.location_search_failed"), t.danger)
            }
            _ => (crate::i18n::t("attach.location_search_empty"), t.text_secondary),
        };
        if draft.search_state == LocationSearchState::Searching {
            let mut slot = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(
                Pos2::new(panel.min.x + 24.0, panel.center().y),
                Vec2::splat(18.0),
            )));
            crate::widgets::spinner(&mut slot, 18.0);
        } else {
            crate::icons::draw(
                &painter,
                crate::icons::Icon::Search,
                Pos2::new(panel.min.x + 24.0, panel.center().y),
                18.0,
                rgb(color),
                rgb(t.bg_panel),
            );
        }
        painter.text(
            Pos2::new(panel.min.x + 44.0, panel.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(13.0),
            rgb(color),
        );
        return;
    }
    let mut picked: Option<LocationSearchHit> = None;
    for (index, hit) in draft.results.iter().take(5).enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(panel.min.x + 4.0, panel.min.y + 4.0 + index as f32 * 46.0),
            Vec2::new(panel.width() - 8.0, 46.0),
        );
        let resp = ui.interact(row, egui::Id::unique(("location_result", index)), Sense::click());
        let hov = crate::anim::hover_factor(ui, ("location_result", index), resp.hovered());
        if hov > 0.001 {
            painter.rect_filled(
                row,
                egui::CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 150.0) as u8),
            );
        }
        let badge = Pos2::new(row.min.x + 24.0, row.center().y);
        painter.circle_filled(badge, 15.0, rgb(t.chip_active));
        crate::icons::draw_filled(
            &painter,
            crate::icons::Icon::LocationOn,
            badge,
            17.0,
            rgb(t.accent),
            rgb(t.chip_active),
        );
        if resp.has_focus() {
            super::picker_cells::focus_ring(&painter, row, t.radius.small, t);
        }
        super::picker_cells::tile_label(&resp, hit.name.clone());
        // Ellipsized to the row, not clipped mid-glyph.
        let shown = crate::widgets::ellipsize(
            ui,
            &hit.name,
            FontId::proportional(13.5),
            (row.width() - 62.0).max(0.0),
        );
        painter.text(
            Pos2::new(row.min.x + 50.0, row.center().y),
            Align2::LEFT_CENTER,
            shown,
            FontId::proportional(13.5),
            rgb(t.text_primary),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            picked = Some(hit.clone());
        }
    }
    if let Some(hit) = picked {
        draft.center_latitude = hit.latitude;
        draft.center_longitude = hit.longitude;
        draft.pin_latitude = hit.latitude;
        draft.pin_longitude = hit.longitude;
        if draft.name.trim().is_empty() {
            draft.name = hit.name.split(',').next().unwrap_or(&hit.name).trim().to_owned();
        }
        draft.results.clear();
        draft.zoom = draft.zoom.max(15);
    }
}

/// The floating zoom capsule at the map's right edge: plus
/// over minus in one pill, the map-app control, replacing
/// the stock buttons that used to sit under the map.
fn draw_zoom_capsule(ui: &mut egui::Ui, t: Tokens, draft: &mut LocationDraft, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 3.0)),
        egui::CornerRadius::same(20),
        Color32::from_black_alpha(40),
    );
    painter.rect_filled(rect, egui::CornerRadius::same(20), rgb(t.bg_panel));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(20),
        Stroke::new(1.0_f32, layer_stroke(t)),
        egui::StrokeKind::Inside,
    );
    let half = rect.height() / 2.0;
    let divider = Rect::from_min_size(
        Pos2::new(rect.min.x + 10.0, rect.min.y + half - 0.5),
        Vec2::new(rect.width() - 20.0, 1.0),
    );
    painter.rect_filled(divider, 0.0, rgb(t.border));
    for (index, (glyph, enabled, hint_key)) in [
        ("+", draft.zoom < MAX_ZOOM, "attach.location_zoom_in"),
        ("−", draft.zoom > MIN_ZOOM, "attach.location_zoom_out"),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.min.y + index as f32 * half),
            Vec2::new(rect.width(), half),
        );
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(cell, egui::Id::unique(("location_zoom", index)), sense);
        let hov = crate::anim::hover_factor(ui, ("location_zoom", index), resp.hovered());
        if hov > 0.001 && enabled {
            painter.rect_filled(
                cell.shrink(3.0),
                egui::CornerRadius::same(t.radius.panel),
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 150.0) as u8),
            );
        }
        if resp.has_focus() && enabled {
            painter.rect_stroke(
                cell.shrink(3.0),
                egui::CornerRadius::same(t.radius.panel),
                Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        let hint = crate::i18n::t(hint_key);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint.clone()));
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(20.0),
            rgb(if enabled { t.text_primary } else { t.text_faint }),
        );
        super::picker_cells::tile_label_enabled(&resp, enabled, crate::i18n::t(hint_key));
        if enabled && resp.has_focus() {
            painter.rect_stroke(
                cell.shrink(3.75),
                egui::CornerRadius::same(t.radius.panel),
                Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        if enabled
            && resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(hint).clicked()
        {
            if index == 0 {
                draft.zoom += 1;
            } else {
                draft.zoom -= 1;
            }
        }
    }
}

/// Paints the four corner wedges of a rounded rect in the
/// surrounding surface colour, so square map tiles read as
/// a panel-radius card instead of poking past its corners.
fn paint_map_corners(painter: &egui::Painter, rect: Rect, radius: f32, fill: Color32) {
    let corners = [
        (rect.min, Vec2::new(1.0, 1.0)),
        (Pos2::new(rect.max.x, rect.min.y), Vec2::new(-1.0, 1.0)),
        (Pos2::new(rect.min.x, rect.max.y), Vec2::new(1.0, -1.0)),
        (rect.max, Vec2::new(-1.0, -1.0)),
    ];
    for (corner, dir) in corners {
        let center = corner + dir * radius;
        let mut points = vec![corner];
        let steps = 8;
        for step in 0..=steps {
            let angle = (step as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            points.push(Pos2::new(
                center.x - dir.x * radius * angle.cos(),
                center.y - dir.y * radius * angle.sin(),
            ));
        }
        painter.add(egui::Shape::convex_polygon(points, fill, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mercator_round_trips() {
        for (lat, lon) in [(-6.2088, 106.8456), (0.0, 0.0), (51.5074, -0.1278), (-33.86, 151.21)] {
            let (x, y) = world_pixel(lat, lon, 13);
            let (back_lat, back_lon) = lat_lon_at_pixel(x, y, 13);
            assert!((back_lat - lat).abs() < 1e-6, "{lat} vs {back_lat}");
            assert!((back_lon - lon).abs() < 1e-6, "{lon} vs {back_lon}");
        }
    }

    #[test]
    fn tile_at_matches_osm_reference() {
        // Jakarta at zoom 13 sits in tile x=6527, y=4237 on
        // tile.openstreetmap.org.
        assert_eq!(tile_at(-6.2088, 106.8456, 13), (6527, 4237));
        // The origin at zoom 1 is the south-east tile corner.
        assert_eq!(tile_at(0.0, 0.0, 1), (1, 1));
    }

    #[test]
    fn latitude_clamps_to_mercator_bound() {
        let (_, y) = world_pixel(89.0, 0.0, 10);
        let (lat, _) = lat_lon_at_pixel(0.0, y, 10);
        assert!(lat <= MAX_LATITUDE + 1e-9);
    }

    #[test]
    fn search_results_parse_and_skip_bad_entries() {
        let body = r#"[
            {"display_name":"Monas, Jakarta","lat":"-6.1754","lon":"106.8272"},
            {"display_name":"Broken","lat":"nope","lon":"106.8"},
            {"display_name":"Offworld","lat":"999.0","lon":"106.8"},
            {"display_name":"Not finite","lat":"NaN","lon":"106.8"},
            {"lat":"1.0","lon":"2.0"}
        ]"#;
        let hits = parse_search_results(body).expect("array parses");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Monas, Jakarta");
        assert!((hits[0].latitude + 6.1754).abs() < 1e-9);
        assert!(parse_search_results("not json").is_err());
        assert!(parse_search_results("{}").is_err());
    }
    #[test]
    fn dark_tiles_darken_without_flipping_hues() {
        // White map ground becomes a dark surface.
        let mut white = vec![255, 255, 255, 255];
        darken_tile_pixels(&mut white);
        assert!(white[0] < 40 && white[1] < 40 && white[2] < 40, "{white:?}");
        assert_eq!(white[3], 255, "alpha untouched");
        // A park green stays green-dominant, only darker.
        let mut green = vec![180, 220, 180, 255];
        darken_tile_pixels(&mut green);
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
        assert!(green[1] < 140, "{green:?}");
        // A motorway orange stays warm-dominant.
        let mut orange = vec![240, 180, 120, 255];
        darken_tile_pixels(&mut orange);
        assert!(orange[0] > orange[2], "{orange:?}");
    }

    #[test]
    fn osm_map_url_refuses_coordinates_that_are_not_a_place() {
        assert!(osm_map_url(-6.1754, 106.8272).is_some());
        assert!(osm_map_url(90.0, 180.0).is_some());
        assert!(osm_map_url(90.1, 0.0).is_none());
        assert!(osm_map_url(0.0, -180.1).is_none());
        assert!(osm_map_url(f64::NAN, 0.0).is_none());
        assert!(osm_map_url(0.0, f64::INFINITY).is_none());
    }

    #[test]
    fn tile_cache_prunes_offscreen_tiles_past_the_bound() {
        let mut tiles: std::collections::HashMap<(u8, u32, u32), LocationTile> =
            (0..MAX_MAP_TILES as u32 + 20).map(|x| ((13, x, 0), LocationTile::Failed)).collect();
        let visible = vec![(13, 0, 0), (13, 1, 0)];
        prune_tile_cache(&mut tiles, &visible);
        assert_eq!(tiles.len(), 2, "only the visible tiles stay");
        assert!(tiles.contains_key(&(13, 0, 0)));
        // Under the bound nothing is pruned, so panning back
        // a little still hits the cache.
        let mut small: std::collections::HashMap<(u8, u32, u32), LocationTile> =
            (0..10).map(|x| ((13, x, 0), LocationTile::Failed)).collect();
        prune_tile_cache(&mut small, &visible);
        assert_eq!(small.len(), 10);
    }

    #[test]
    fn dialog_is_wide_landscape_and_clamps_narrow() {
        // Full window: the 880 pt landscape class.
        assert_eq!(location_dialog_content_width(1440.0), 832.0);
        // Narrow window: fits with margins, never the form class.
        assert_eq!(location_dialog_content_width(480.0), 384.0);
        assert_eq!(location_dialog_content_width(320.0), 280.0);
        // The map is wider than tall at full width.
        let h = location_map_height(832.0, 900.0);
        assert!(832.0 / h > 1.7, "map aspect {}", 832.0 / h);
        // A short window shrinks the map, not the footer.
        assert!(location_map_height(832.0, 640.0) <= 268.0);
        assert!(location_map_height(384.0, 800.0) >= 220.0);
    }
}
