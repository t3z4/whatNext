//! Rounded image painting: a texture clipped to a rounded
//! rect, per corner, so a photo never sticks square corners
//! out of the rounded card, tile or band that holds it.
//!
//! `Painter::image` paints the full square; every surface
//! whose backing is rounded (chat media tiles, link-preview
//! bands, gallery cells, the viewer stage) needs the picture
//! itself cut to the same silhouette. The mesh is a fan from
//! the rect's centre to a boundary that follows the rounded
//! outline, with UVs mapped linearly across the rect, so a
//! cover-crop UV window keeps working exactly as it did for
//! the square paint. Stickers and transparent illustrations
//! are the deliberate exception and keep the square paint:
//! their alpha is their shape.

use egui::{Color32, CornerRadius, Pos2, Rect, Vec2};

/// The boundary points of `rect` rounded by `radius` per
/// corner, clockwise from the top edge. Each corner radius
/// clamps to half the smaller side, so a radius past the
/// rect's own size reads as a pill or disc, never a fold.
fn rounded_boundary(rect: Rect, radius: CornerRadius) -> Vec<Pos2> {
    let max_r = (rect.width().min(rect.height()) / 2.0).max(0.0);
    let corners = [
        // (centre, radius, start angle) clockwise from top-left.
        (
            Pos2::new(
                rect.left() + f32::from(radius.nw).min(max_r),
                rect.top() + f32::from(radius.nw).min(max_r),
            ),
            f32::from(radius.nw).min(max_r),
            std::f32::consts::PI,
        ),
        (
            Pos2::new(
                rect.right() - f32::from(radius.ne).min(max_r),
                rect.top() + f32::from(radius.ne).min(max_r),
            ),
            f32::from(radius.ne).min(max_r),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            Pos2::new(
                rect.right() - f32::from(radius.se).min(max_r),
                rect.bottom() - f32::from(radius.se).min(max_r),
            ),
            f32::from(radius.se).min(max_r),
            0.0,
        ),
        (
            Pos2::new(
                rect.left() + f32::from(radius.sw).min(max_r),
                rect.bottom() - f32::from(radius.sw).min(max_r),
            ),
            f32::from(radius.sw).min(max_r),
            std::f32::consts::FRAC_PI_2,
        ),
    ];
    const SEGMENTS: usize = 6;
    let mut points = Vec::with_capacity(corners.len() * (SEGMENTS + 1));
    for (centre, r, start) in corners {
        if r <= 0.01 {
            points.push(centre);
            continue;
        }
        for i in 0..=SEGMENTS {
            let angle = start + std::f32::consts::FRAC_PI_2 * i as f32 / SEGMENTS as f32;
            let (sin, cos) = angle.sin_cos();
            points.push(centre + Vec2::new(cos * r, sin * r));
        }
    }
    points
}

/// Paints `tex` into `rect` sampled through `uv`, clipped to
/// the per-corner `radius` silhouette and tinted by `tint`
/// (white for the picture as-is). A zero radius on every
/// corner is the plain square paint.
pub fn paint_rounded_image(
    painter: &egui::Painter,
    tex: egui::TextureId,
    rect: Rect,
    uv: Rect,
    radius: CornerRadius,
    tint: Color32,
) {
    if radius == CornerRadius::ZERO || rect.width() <= 0.0 || rect.height() <= 0.0 {
        painter.image(tex, rect, uv, tint);
        return;
    }
    let boundary = rounded_boundary(rect, radius);
    let uv_at = |pos: Pos2| {
        Pos2::new(
            uv.left() + uv.width() * (pos.x - rect.left()) / rect.width(),
            uv.top() + uv.height() * (pos.y - rect.top()) / rect.height(),
        )
    };
    let mut mesh = egui::Mesh::with_texture(tex);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.center(),
        uv: uv_at(rect.center()),
        color: tint,
    });
    for pos in &boundary {
        mesh.vertices.push(egui::epaint::Vertex { pos: *pos, uv: uv_at(*pos), color: tint });
    }
    for i in 0..boundary.len() {
        let rim = 1 + i as u32;
        let next = 1 + ((i + 1) % boundary.len()) as u32;
        mesh.indices.extend_from_slice(&[0, rim, next]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::rounded_boundary;
    use egui::{CornerRadius, Pos2, Rect, Vec2};

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(100.0, 60.0))
    }

    #[test]
    fn boundary_stays_inside_the_rect_and_cuts_the_corners() {
        let points = rounded_boundary(rect(), CornerRadius::same(12));
        assert!(points.iter().all(|p| rect().contains(*p)));
        // No boundary point sits on a square corner.
        for corner in
            [rect().left_top(), rect().right_top(), rect().right_bottom(), rect().left_bottom()]
        {
            assert!(points.iter().all(|p| p.distance(corner) > 4.0), "corner {corner:?} kept");
        }
    }

    #[test]
    fn a_zero_corner_keeps_its_square_point() {
        let radius = CornerRadius { nw: 12, ne: 12, se: 0, sw: 0 };
        let points = rounded_boundary(rect(), radius);
        assert!(points.contains(&rect().right_bottom()));
        assert!(points.contains(&rect().left_bottom()));
        assert!(points.iter().all(|p| p.distance(rect().left_top()) > 4.0));
    }

    #[test]
    fn an_oversized_radius_clamps_to_the_smaller_side() {
        let points = rounded_boundary(rect(), CornerRadius::same(200));
        assert!(points.iter().all(|p| rect().contains(*p)));
    }
}
