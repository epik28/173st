//! Beta 1.7.3 Nether portal block (id 90) render geometry.
//!
//! The plate bounds are the native `ak.a(xp, III)` values from the pinned
//! client bytecode: when either X neighbour is another portal block the plate
//! is thin in Z (`0.375..=0.625`), otherwise it is thin in X. The native
//! renderer (`cv.b` -> render type 0 box path) draws the six faces of that
//! box with the portal tile (terrain tile 14, animated by `hs`). This module
//! keeps the same box, tile and per-face shade; UVs are the tile sub-range
//! selected by the box bounds (the two large faces span the whole tile).
//!
//! This is bytecode-derived geometry, not an oracle capture: the pinned
//! DIMENSIONS corpus does not include a portal renderer capture.

use beta_core::chunk::BlockData;

use crate::{ATLAS_SIZE, Mesh, MeshLimits, TILE_INSET, TILE_SIZE, Vertex, ViewError, face_shade};

/// Native portal block id (`uu.bf`).
pub const PORTAL_BLOCK: u8 = 90;
/// Portal terrain tile (`ak` constructor texture index 14, animated by `hs`).
pub const PORTAL_TILE: u16 = 14;

/// Native box bounds of one portal plate, relative to its block cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortalBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Native `ak.a(xp, III)`: a plate 0.25 thick on the axis perpendicular to the
/// portal plane. The native code tests the two X neighbours, so an X-adjacent
/// portal pair is thin in Z and every other case is thin in X.
#[must_use]
pub const fn native_bounds(west_portal: bool, east_portal: bool) -> PortalBounds {
    if west_portal || east_portal {
        PortalBounds {
            min: [0.0, 0.0, 0.375],
            max: [1.0, 1.0, 0.625],
        }
    } else {
        PortalBounds {
            min: [0.375, 0.0, 0.0],
            max: [0.625, 1.0, 1.0],
        }
    }
}

/// One portal cell and the six face neighbours in `face_delta` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalNeighborhood {
    pub center: BlockData,
    /// Block id at X-1, used by the native plate orientation test.
    pub west_id: u8,
    /// Block id at X+1, used by the native plate orientation test.
    pub east_id: u8,
    /// Neighbour cells for faces 0..=5 (down, up, north, south, west, east).
    pub faces: [BlockData; 6],
    /// Whether each face neighbour is an opaque full cube and hides the face.
    pub opaque_faces: [bool; 6],
}

fn tile_u(tile: u16, bound: f32) -> f32 {
    (f32::from(tile % 16) * TILE_SIZE + bound * TILE_SIZE) / ATLAS_SIZE
}

fn tile_v(tile: u16, bound: f32) -> f32 {
    (f32::from(tile / 16) * TILE_SIZE + bound * TILE_SIZE) / ATLAS_SIZE
}

/// Maximum-edge UV keeps the native 0.01 texel inset (`cv` box renderer).
fn tile_max(value: f32) -> f32 {
    value - TILE_INSET / ATLAS_SIZE
}

fn face_positions(origin: [i32; 3], bounds: PortalBounds, face: u8) -> [[f32; 3]; 4] {
    let x = origin[0] as f32;
    let y = origin[1] as f32;
    let z = origin[2] as f32;
    let [x0, y0, z0] = bounds.min;
    let [x1, y1, z1] = bounds.max;
    match face {
        0 => [
            [x + x0, y + y0, z + z1],
            [x + x0, y + y0, z + z0],
            [x + x1, y + y0, z + z0],
            [x + x1, y + y0, z + z1],
        ],
        1 => [
            [x + x1, y + y1, z + z1],
            [x + x1, y + y1, z + z0],
            [x + x0, y + y1, z + z0],
            [x + x0, y + y1, z + z1],
        ],
        2 => [
            [x + x0, y + y1, z + z0],
            [x + x1, y + y1, z + z0],
            [x + x1, y + y0, z + z0],
            [x + x0, y + y0, z + z0],
        ],
        3 => [
            [x + x0, y + y1, z + z1],
            [x + x0, y + y0, z + z1],
            [x + x1, y + y0, z + z1],
            [x + x1, y + y1, z + z1],
        ],
        4 => [
            [x + x0, y + y1, z + z1],
            [x + x0, y + y1, z + z0],
            [x + x0, y + y0, z + z0],
            [x + x0, y + y0, z + z1],
        ],
        _ => [
            [x + x1, y + y0, z + z1],
            [x + x1, y + y0, z + z0],
            [x + x1, y + y1, z + z0],
            [x + x1, y + y1, z + z1],
        ],
    }
}

/// Tile UVs in the native full-cube corner order, scaled by the plate bounds.
/// `u` follows X for faces 0..=3 and Z for faces 4/5; `v` follows Z for the
/// horizontal faces and Y for the four sides (always the full tile height).
fn face_uv(bounds: PortalBounds, face: u8) -> [[f32; 2]; 4] {
    let [x0, y0, z0] = bounds.min;
    let [x1, y1, z1] = bounds.max;
    let (ua, ub, va, vb) = match face {
        0 => (x0, x1, z0, z1),
        1 => (x0, x1, z0, z1),
        2 | 3 => (x0, x1, y0, y1),
        _ => (z0, z1, y0, y1),
    };
    let u0 = tile_u(PORTAL_TILE, ua);
    let u1 = tile_max(tile_u(PORTAL_TILE, ub));
    let v0 = tile_v(PORTAL_TILE, va);
    let v1 = tile_max(tile_v(PORTAL_TILE, vb));
    match face {
        0 => [[u0, v1], [u0, v0], [u1, v0], [u1, v1]],
        1 => [[u1, v1], [u1, v0], [u0, v0], [u0, v1]],
        2 => [[u1, v1], [u0, v1], [u0, v0], [u1, v0]],
        3 => [[u0, v1], [u0, v0], [u1, v0], [u1, v1]],
        4 => [[u1, v1], [u0, v1], [u0, v0], [u1, v0]],
        _ => [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
    }
}

/// Builds the portal plate at `origin`. Every face whose neighbour is not the
/// same portal block and not an opaque full cube is emitted as one quad.
pub fn mesh(
    origin: [i32; 3],
    input: PortalNeighborhood,
    limits: MeshLimits,
) -> Result<Mesh, ViewError> {
    if input.center.id != PORTAL_BLOCK {
        return Err(ViewError::UnsupportedPortal(input.center.id));
    }
    let bounds = native_bounds(input.west_id == PORTAL_BLOCK, input.east_id == PORTAL_BLOCK);
    let vertex_limit = limits.max_vertices.min(crate::MAX_MESH_VERTICES);
    let index_limit = limits.max_indices.min(crate::MAX_MESH_INDICES);
    let mut mesh = Mesh::default();
    for face in 0..6_u8 {
        let neighbor = input.faces[usize::from(face)];
        if neighbor.id == PORTAL_BLOCK || input.opaque_faces[usize::from(face)] {
            continue;
        }
        if mesh.vertices.len().saturating_add(4) > vertex_limit
            || mesh.indices.len().saturating_add(6) > index_limit
        {
            return Err(ViewError::MeshLimitExceeded {
                vertices: mesh.vertices.len() + 4,
                indices: mesh.indices.len() + 6,
            });
        }
        let positions = face_positions(origin, bounds, face);
        let uvs = face_uv(bounds, face);
        let shade = face_shade(face)?;
        let base = u32::try_from(mesh.vertices.len()).map_err(|_| ViewError::IndexOverflow)?;
        for (position, uv) in positions.into_iter().zip(uvs) {
            mesh.vertices.push(Vertex {
                position,
                uv,
                block_light: neighbor.block_light,
                sky_light: neighbor.sky_light,
                minimum_light: beta_core::light::emission_level(PORTAL_BLOCK),
                shade,
                tint: [1.0; 3],
                tint_after_light: false,
            });
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        mesh.visible_faces += 1;
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air() -> BlockData {
        BlockData::default()
    }

    fn portal() -> BlockData {
        BlockData {
            id: PORTAL_BLOCK,
            ..BlockData::default()
        }
    }

    fn neighborhood(west: u8, east: u8) -> PortalNeighborhood {
        PortalNeighborhood {
            center: portal(),
            west_id: west,
            east_id: east,
            faces: [air(); 6],
            opaque_faces: [false; 6],
        }
    }

    fn full_tile(face: u8) -> [[f32; 2]; 4] {
        face_uv(
            PortalBounds {
                min: [0.0; 3],
                max: [1.0; 3],
            },
            face,
        )
    }

    #[test]
    fn native_bounds_are_thin_z_when_x_neighbours_are_portals() {
        let thin_z = native_bounds(false, true);
        assert_eq!((thin_z.min[2], thin_z.max[2]), (0.375, 0.625));
        assert_eq!((thin_z.min[0], thin_z.max[0]), (0.0, 1.0));
        assert_eq!(native_bounds(true, false), thin_z);
        let thin_x = native_bounds(false, false);
        assert_eq!((thin_x.min[0], thin_x.max[0]), (0.375, 0.625));
        assert_eq!((thin_x.min[2], thin_x.max[2]), (0.0, 1.0));
    }

    #[test]
    fn large_faces_span_the_whole_pinned_tile() {
        // X-oriented portal: north/south are the large faces.
        let mesh = mesh(
            [0, 64, 0],
            neighborhood(PORTAL_BLOCK, 0),
            MeshLimits::default(),
        )
        .unwrap();
        assert_eq!(mesh.visible_faces, 6);
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        // Each face emits four vertices, so face 2 starts at 8 and face 3 at 12.
        for (face, start) in [(2_u8, 8_usize), (3, 12)] {
            let expected = full_tile(face);
            for (corner, vertex) in mesh.vertices[start..start + 4].iter().enumerate() {
                assert_eq!(
                    vertex.uv.map(f32::to_bits),
                    expected[corner].map(f32::to_bits)
                );
            }
        }
        // Top/bottom are thin in Z: their V range is a sub-range of the tile.
        assert!(mesh.vertices[0].uv[1] > tile_v(PORTAL_TILE, 0.0));
        assert!(mesh.vertices[0].uv[1] < tile_v(PORTAL_TILE, 1.0));
    }

    #[test]
    fn z_oriented_large_faces_span_the_whole_tile() {
        // No X neighbour is a portal: thin in X, so west/east are the large faces.
        let mesh = mesh([0, 64, 0], neighborhood(0, 0), MeshLimits::default()).unwrap();
        for (face, start) in [(4_u8, 16_usize), (5, 20)] {
            let expected = full_tile(face);
            for (corner, vertex) in mesh.vertices[start..start + 4].iter().enumerate() {
                assert_eq!(
                    vertex.uv.map(f32::to_bits),
                    expected[corner].map(f32::to_bits)
                );
            }
        }
    }

    #[test]
    fn faces_are_culled_against_opaque_neighbours_and_portal_itself() {
        let mut input = neighborhood(PORTAL_BLOCK, 0);
        input.faces[0] = BlockData {
            id: 49,
            ..BlockData::default()
        };
        input.opaque_faces[0] = true;
        input.faces[1] = portal();
        let mesh = mesh([0, 64, 0], input, MeshLimits::default()).unwrap();
        assert_eq!(mesh.visible_faces, 4);
        assert_eq!(mesh.vertices.len(), 16);
    }

    #[test]
    fn portal_minimum_light_is_the_native_emission() {
        let mesh = mesh([0, 64, 0], neighborhood(0, 0), MeshLimits::default()).unwrap();
        assert!(
            mesh.vertices
                .iter()
                .all(|vertex| vertex.minimum_light == 11)
        );
    }

    #[test]
    fn unsupported_center_is_rejected_atomically() {
        let mut input = neighborhood(0, 0);
        input.center = BlockData {
            id: 49,
            ..BlockData::default()
        };
        assert_eq!(
            mesh([0, 64, 0], input, MeshLimits::default()),
            Err(ViewError::UnsupportedPortal(49))
        );
    }

    #[test]
    fn mesh_limit_failure_returns_no_partial_mesh() {
        let limits = MeshLimits {
            max_vertices: 4,
            max_indices: 6,
        };
        assert_eq!(
            mesh([0, 64, 0], neighborhood(0, 0), limits),
            Err(ViewError::MeshLimitExceeded {
                vertices: 8,
                indices: 12
            })
        );
    }

    #[test]
    fn positions_use_the_native_plate_bounds() {
        let mesh = mesh(
            [2, 64, 3],
            neighborhood(0, PORTAL_BLOCK),
            MeshLimits::default(),
        )
        .unwrap();
        for vertex in &mesh.vertices {
            assert!((2.0..=3.0).contains(&vertex.position[0]));
            assert!((64.0..=65.0).contains(&vertex.position[1]));
            assert!((3.375..=3.625).contains(&vertex.position[2]));
        }
    }

    #[test]
    fn face_delta_order_matches_the_neighborhood() {
        // Guards the documented down/up/north/south/west/east order.
        assert_eq!(crate::face_delta(0).unwrap(), (0, -1, 0));
        assert_eq!(crate::face_delta(1).unwrap(), (0, 1, 0));
        assert_eq!(crate::face_delta(2).unwrap(), (0, 0, -1));
        assert_eq!(crate::face_delta(3).unwrap(), (0, 0, 1));
        assert_eq!(crate::face_delta(4).unwrap(), (-1, 0, 0));
        assert_eq!(crate::face_delta(5).unwrap(), (1, 0, 0));
    }
}
