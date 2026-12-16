//! Textured mob vertex assembly over the native-verified A01 model geometry.
//!
//! `beta_view::mob` emits one corner per native `tz` quad in fixed order; the
//! viewer draws non-indexed triangle lists, so each quad is expanded to two
//! triangles keeping that corner order. This module only adds the triangle
//! split, a flat per-vertex brightness and the `[x, y, z, u, v, r, g, b]`
//! layout shared with the opaque terrain pipeline. It performs no lighting,
//! animation or native-parity claim.

use beta_core::entities::registry::MobKind;
use beta_view::mob::append_posed_vertices;

/// Floats per viewer vertex: position 3, UV 2, RGB color 3.
pub const VERTEX_FLOATS: usize = 8;
/// Corner indices of the two triangles covering one native quad.
pub const QUAD_TRIANGLES: [[usize; 3]; 2] = [[0, 1, 2], [0, 2, 3]];
/// Capacity for one mob of each in-scope type: 216 + 216 + 216 + 252.
pub const MAX_VIEWER_MOB_VERTICES: usize = 900;

/// Builds the textured opaque vertices of one mob at a world position.
///
/// `yaw` is the A01 model-space Y rotation in radians; `brightness` is copied
/// into all three color channels. Invalid pose input or an unexpected geometry
/// error yields an empty vector, so this never panics.
#[must_use]
pub fn vertices(
    kind: MobKind,
    position: [f32; 3],
    yaw: f32,
    brightness: f32,
) -> Vec<[f32; VERTEX_FLOATS]> {
    let mut corners = Vec::new();
    if append_posed_vertices(kind, position, yaw, &mut corners).is_err() {
        return Vec::new();
    }
    let brightness = if brightness.is_finite() {
        brightness.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut out = Vec::with_capacity(corners.len() / 4 * QUAD_TRIANGLES.len() * 3);
    for quad in corners.chunks_exact(4) {
        for triangle in QUAD_TRIANGLES {
            for corner in triangle {
                let vertex = quad[corner];
                out.push([
                    vertex.position[0],
                    vertex.position[1],
                    vertex.position[2],
                    vertex.uv[0],
                    vertex.uv[1],
                    brightness,
                    brightness,
                    brightness,
                ]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_vertex_counts_match_two_triangles_per_native_quad() {
        let expected = [216_usize, 216, 216, 252];
        let mut total = 0;
        for (kind, expected) in MobKind::ALL.into_iter().zip(expected) {
            let vertices = vertices(kind, [8.0, 2.0, 8.0], 0.5, 0.75);
            assert_eq!(vertices.len(), expected, "{}", kind.as_str());
            total += vertices.len();
        }
        assert_eq!(total, MAX_VIEWER_MOB_VERTICES);
    }

    #[test]
    fn mob_vertices_are_finite_bounded_uvs_with_brightness_in_color() {
        for kind in MobKind::ALL {
            let vertices = vertices(kind, [8.0, 2.0, 8.0], -1.25, 0.5);
            assert!(!vertices.is_empty());
            for vertex in vertices {
                assert!(vertex.iter().all(|value| value.is_finite()));
                assert!((0.0..=1.0).contains(&vertex[3]));
                assert!((0.0..=1.0).contains(&vertex[4]));
                assert_eq!(&vertex[5..], &[0.5; 3]);
            }
        }
    }

    #[test]
    fn v2_mob_kinds_are_explicitly_not_rendered() {
        for kind in MobKind::V2_CORPUS {
            assert!(
                !beta_view::mob::model(kind).is_rendered(),
                "{}",
                kind.as_str()
            );
            assert!(
                vertices(kind, [8.0, 2.0, 8.0], 0.5, 0.75).is_empty(),
                "{} produced vertices",
                kind.as_str()
            );
        }
    }

    #[test]
    fn invalid_pose_or_brightness_never_panics() {
        assert!(vertices(MobKind::Pig, [f32::NAN, 0.0, 0.0], 0.0, 1.0).is_empty());
        let vertices = vertices(MobKind::Pig, [0.0, 0.0, 0.0], 0.0, f32::NAN);
        assert!(!vertices.is_empty());
        assert!(vertices.iter().all(|vertex| vertex[5] == 1.0));
    }
}
