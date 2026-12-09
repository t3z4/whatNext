//! The attach-menu location picker map (RIF-218): OpenStreetMap
//! tiles under a draggable pin, place search through Nominatim.
//!
//! Privacy: tile and search requests happen only while the
//! picker dialog is open, because the fetch channel and tile
//! cache live inside the draft and die with it. Nothing is
//! fetched for a received location card; that stays the
//! payload's own snapshot. Requests carry a whatNext
//! User-Agent, as the OSM tile and Nominatim policies require,
//! and the map paints the OpenStreetMap attribution.

use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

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

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Fetches one tile's pixels on a worker thread. Failure is a
/// `None` result, never a panic and never a fake tile.
fn spawn_tile_fetch(draft: &LocationDraft, key: (u8, u32, u32)) {
    let tx = draft.fetch_tx.clone();
    std::thread::spawn(move || {
        let (zoom, x, y) = key;
        let url = format!("https://tile.openstreetmap.org/{zoom}/{x}/{y}.png");
        let pixels = http_agent()
            .get(&url)
            .call()
            .ok()
            .and_then(|mut response| response.body_mut().read_to_vec().ok())
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|image| {
                let rgba = image.to_rgba8();
                let (width, height) = rgba.dimensions();
                (rgba.into_raw(), width, height)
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
    let body = response.body_mut().read_to_string().map_err(|_| ())?;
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
                draft.tiles.insert(key, slot);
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

/// The map's projection for one frame: zoom plus the
/// centre and top-left origin in world pixels.
struct MapView {
    zoom: u8,
    center_x: f64,
    center_y: f64,
    origin_x: f64,
    origin_y: f64,
}

/// Draws the map, pin, search row, and results into the dialog.
/// Returns nothing; the draft carries every change.
pub(crate) fn draw_location_map(ui: &mut egui::Ui, t: Tokens, draft: &mut LocationDraft) {
    drain_fetches(ui.ctx(), draft);
    draw_location_search(ui, t, draft);
    ui.add_space(crate::theme::SP_1);

    // The map itself.
    let width = ui.available_width();
    let height = 300.0_f32.min(width * 0.85);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(t.radius.panel), rgb(t.bg_tile));
    let view = paint_map_tiles(ui, t, draft, rect, &painter);
    let (pin_pos, pin_x, pin_y) = paint_map_pin(&painter, t, rect, draft, &view);
    paint_map_attribution(&painter, t, rect);
    handle_map_interaction(ui, draft, &response, rect, &view, pin_pos, pin_x, pin_y);
    // Zoom controls and the pin readout under the map.
    ui.horizontal(|ui| {
        if ui.add_enabled(draft.zoom > MIN_ZOOM, egui::Button::new("−")).clicked() {
            draft.zoom -= 1;
        }
        if ui.add_enabled(draft.zoom < MAX_ZOOM, egui::Button::new("+")).clicked() {
            draft.zoom += 1;
        }
        ui.label(
            RichText::new(format!("{:.5}, {:.5}", draft.pin_latitude, draft.pin_longitude))
                .font(FontId::proportional(12.0))
                .color(rgb(t.text_secondary)),
        );
        ui.label(
            RichText::new(crate::i18n::t("attach.location_map_hint"))
                .font(FontId::proportional(12.0))
                .color(rgb(t.text_secondary)),
        );
    });
}

/// The search row, its state line, and the result
/// list; picking a result centres the map and drops
/// the pin on it.
fn draw_location_search(ui: &mut egui::Ui, t: Tokens, draft: &mut LocationDraft) {
    // Search row: query field plus the search action. Enter in
    // the field searches too.
    let mut start_search = false;
    ui.horizontal(|ui| {
        let field_width = (ui.available_width() - 92.0).max(120.0);
        let response = crate::widgets::text_field(
            ui,
            t,
            &mut draft.search,
            &crate::i18n::t("attach.location_search_hint"),
            field_width,
        );
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            start_search = true;
        }
        if ui
            .add_enabled(
                draft.search_state != LocationSearchState::Searching
                    && !draft.search.trim().is_empty(),
                egui::Button::new(crate::i18n::t("attach.location_search")),
            )
            .clicked()
        {
            start_search = true;
        }
    });
    if start_search {
        draft.search_state = LocationSearchState::Searching;
        draft.results.clear();
        spawn_search(draft, draft.search.trim().to_owned());
    }
    match draft.search_state {
        LocationSearchState::Searching => {
            ui.label(
                RichText::new(crate::i18n::t("attach.location_searching"))
                    .font(FontId::proportional(12.0))
                    .color(rgb(t.text_secondary)),
            );
        }
        LocationSearchState::Failed => {
            ui.label(
                RichText::new(crate::i18n::t("attach.location_search_failed"))
                    .font(FontId::proportional(12.0))
                    .color(rgb(t.danger)),
            );
        }
        LocationSearchState::Empty => {
            ui.label(
                RichText::new(crate::i18n::t("attach.location_search_empty"))
                    .font(FontId::proportional(12.0))
                    .color(rgb(t.text_secondary)),
            );
        }
        LocationSearchState::Idle => {}
    }
    let mut picked: Option<LocationSearchHit> = None;
    for hit in &draft.results {
        let label = RichText::new(&hit.name).font(FontId::proportional(13.0));
        if ui
            .add(egui::Button::new(label).frame(false))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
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

/// Paints every tile the viewport covers, spawning
/// fetches for the missing ones, and returns the
/// frame's projection.
fn paint_map_tiles(
    ui: &mut egui::Ui,
    t: Tokens,
    draft: &mut LocationDraft,
    rect: Rect,
    painter: &egui::Painter,
) -> MapView {
    let zoom = draft.zoom;
    let (center_x, center_y) = world_pixel(draft.center_latitude, draft.center_longitude, zoom);
    let origin_x = center_x - f64::from(rect.width()) / 2.0;
    let origin_y = center_y - f64::from(rect.height()) / 2.0;
    let first_tile_x = (origin_x / TILE_PX).floor() as i64;
    let first_tile_y = (origin_y / TILE_PX).floor() as i64;
    let tiles_across = (f64::from(rect.width()) / TILE_PX).ceil() as i64 + 1;
    let tiles_down = (f64::from(rect.height()) / TILE_PX).ceil() as i64 + 1;
    let max_tile = i64::from((1u32 << zoom) - 1);

    let mut missing: Vec<(u8, u32, u32)> = Vec::new();
    for ty in first_tile_y..first_tile_y + tiles_down {
        for tx in first_tile_x..first_tile_x + tiles_across {
            if tx < 0 || ty < 0 || tx > max_tile || ty > max_tile {
                continue;
            }
            let key = (zoom, tx as u32, ty as u32);
            let tile_rect = Rect::from_min_size(
                Pos2::new(
                    rect.min.x + (tx as f64 * TILE_PX - origin_x) as f32,
                    rect.min.y + (ty as f64 * TILE_PX - origin_y) as f32,
                ),
                Vec2::splat(TILE_PX as f32),
            );
            match draft.tiles.get(&key) {
                Some(LocationTile::Ready(texture)) => {
                    painter.image(
                        texture.id(),
                        tile_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                Some(LocationTile::Loading) | Some(LocationTile::Failed) => {
                    painter.rect_stroke(
                        tile_rect,
                        0.0,
                        Stroke::new(1.0_f32, rgb(t.border)),
                        egui::StrokeKind::Inside,
                    );
                }
                None => missing.push(key),
            }
        }
    }
    for key in missing {
        draft.tiles.insert(key, LocationTile::Loading);
        spawn_tile_fetch(draft, key);
    }
    if draft.tiles.values().any(|tile| matches!(tile, LocationTile::Loading))
        || draft.search_state == LocationSearchState::Searching
    {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
    MapView { zoom, center_x, center_y, origin_x, origin_y }
}

/// The pin at its coordinates, tip on the point.
/// Returns the pin's screen position and world pixel.
fn paint_map_pin(
    painter: &egui::Painter,
    t: Tokens,
    rect: Rect,
    draft: &LocationDraft,
    view: &MapView,
) -> (Pos2, f64, f64) {
    let (pin_x, pin_y) = world_pixel(draft.pin_latitude, draft.pin_longitude, view.zoom);
    let pin_pos = Pos2::new(
        rect.min.x + (pin_x - view.origin_x) as f32,
        rect.min.y + (pin_y - view.origin_y) as f32,
    );
    crate::icons::draw_filled(
        painter,
        crate::icons::Icon::LocationOn,
        Pos2::new(pin_pos.x, pin_pos.y - 18.0),
        40.0,
        rgb(t.danger),
        Color32::TRANSPARENT,
    );
    (pin_pos, pin_x, pin_y)
}

/// Attribution, as the OSM tile policy requires.
fn paint_map_attribution(painter: &egui::Painter, t: Tokens, rect: Rect) {
    let attribution = "© OpenStreetMap contributors";
    let galley = painter.layout_no_wrap(
        attribution.to_owned(),
        FontId::proportional(10.0),
        rgb(t.text_secondary),
    );
    let chip = Rect::from_min_size(
        Pos2::new(rect.max.x - galley.size().x - 12.0, rect.max.y - galley.size().y - 8.0),
        Vec2::new(galley.size().x + 8.0, galley.size().y + 4.0),
    );
    painter.rect_filled(chip, 4.0, rgb(t.bg_panel).gamma_multiply(0.9));
    painter.galley(chip.min + Vec2::new(4.0, 2.0), galley, rgb(t.text_secondary));
}

/// Drag pans the map, a click drops the pin,
/// dragging near the pin moves the pin, wheel zooms.
#[allow(clippy::too_many_arguments)]
fn handle_map_interaction(
    ui: &mut egui::Ui,
    draft: &mut LocationDraft,
    response: &egui::Response,
    rect: Rect,
    view: &MapView,
    pin_pos: Pos2,
    pin_x: f64,
    pin_y: f64,
) {
    let zoom = view.zoom;
    let (center_x, center_y) = (view.center_x, view.center_y);
    let (origin_x, origin_y) = (view.origin_x, view.origin_y);
    if response.dragged() {
        let delta = response.drag_delta();
        let near_pin =
            response.interact_pointer_pos().is_some_and(|pos| pos.distance(pin_pos) < 36.0);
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
        if let Some(pos) = response.interact_pointer_pos() {
            let (lat, lon) = lat_lon_at_pixel(
                origin_x + f64::from(pos.x - rect.min.x),
                origin_y + f64::from(pos.y - rect.min.y),
                zoom,
            );
            draft.pin_latitude = lat;
            draft.pin_longitude = lon;
        }
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll > 24.0 && draft.zoom < MAX_ZOOM {
            draft.zoom += 1;
        } else if scroll < -24.0 && draft.zoom > MIN_ZOOM {
            draft.zoom -= 1;
        }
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
            {"lat":"1.0","lon":"2.0"}
        ]"#;
        let hits = parse_search_results(body).expect("array parses");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Monas, Jakarta");
        assert!((hits[0].latitude + 6.1754).abs() < 1e-9);
        assert!(parse_search_results("not json").is_err());
        assert!(parse_search_results("{}").is_err());
    }
}
