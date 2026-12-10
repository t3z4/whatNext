//! Tests for the location map (split from location_map.rs).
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
    assert_eq!(location_dialog_content_width(1440.0), 832.0);
    assert_eq!(location_dialog_content_width(480.0), 384.0);
    assert_eq!(location_dialog_content_width(320.0), 224.0);
    assert!(location_dialog_content_width(320.0) + 48.0 < 320.0);
    // The map is wider than tall at full width.
    let h = location_map_height(832.0, 900.0);
    assert!(832.0 / h > 1.7, "map aspect {}", 832.0 / h);
    // A short window shrinks the map, not the footer.
    assert!(location_map_height(832.0, 640.0) <= 268.0);
    assert!(location_map_height(384.0, 800.0) >= 220.0);
}
