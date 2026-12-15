use crate::{ATLAS_SIZE, TILE_INSET, TILE_SIZE, view::error::ViewError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshLimits {
    /// Caller may lower this cap; the implementation also enforces `MAX_MESH_VERTICES`.
    pub max_vertices: usize,
    /// Caller may lower this cap; the implementation also enforces `MAX_MESH_INDICES`.
    pub max_indices: usize,
}
impl Default for MeshLimits {
    fn default() -> Self {
        Self {
            max_vertices: 5_000_000,
            max_indices: 7_500_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub block_light: u8,
    pub sky_light: u8,
    /// Source block's minimum saved-light level; zero for legacy mesh helpers.
    pub minimum_light: u8,
    /// Native renderer's standard-cube directional shade for this face.
    pub shade: f32,
    /// Encoded RGB multiplier from the exact native palette ARGB/RGB result.
    pub tint: [f32; 3],
    /// Grass side overlays multiply shade, brightness, then tint in native call order.
    pub tint_after_light: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub visible_faces: usize,
    pub unsupported_blocks: usize,
}

pub(crate) fn glass_face_visible(neighbor_id: u8, neighbor_opaque: bool) -> bool {
    neighbor_id != 20 && !neighbor_opaque
}

pub const fn face_delta(face: u8) -> Result<(i32, i32, i32), ViewError> {
    match face {
        0 => Ok((0, -1, 0)),
        1 => Ok((0, 1, 0)),
        2 => Ok((0, 0, -1)),
        3 => Ok((0, 0, 1)),
        4 => Ok((-1, 0, 0)),
        5 => Ok((1, 0, 0)),
        _ => Err(ViewError::InvalidFace(face)),
    }
}

pub const fn face_shade(face: u8) -> Result<f32, ViewError> {
    match face {
        0 => Ok(0.5),
        1 => Ok(1.0),
        2 | 3 => Ok(0.8),
        4 | 5 => Ok(0.6),
        _ => Err(ViewError::InvalidFace(face)),
    }
}

#[cfg(test)]
pub(crate) fn append_face(
    mesh: &mut Mesh,
    origin: [i32; 3],
    face: u8,
    tile: u16,
    block_light: u8,
    sky_light: u8,
) -> Result<(), ViewError> {
    append_face_tinted(
        mesh,
        origin,
        face,
        tile,
        block_light,
        sky_light,
        [1.0; 3],
        0,
        false,
    )
}

pub(crate) fn color_tint(argb: u32) -> [f32; 3] {
    [
        ((argb >> 16) & 0xff) as f32 / 255.0,
        ((argb >> 8) & 0xff) as f32 / 255.0,
        (argb & 0xff) as f32 / 255.0,
    ]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn append_face_tinted(
    mesh: &mut Mesh,
    origin: [i32; 3],
    face: u8,
    tile: u16,
    block_light: u8,
    sky_light: u8,
    tint: [f32; 3],
    minimum_light: u8,
    tint_after_light: bool,
) -> Result<(), ViewError> {
    let tile = usize::from(tile);
    let tx = (tile % 16) as f32 * TILE_SIZE;
    let ty = (tile / 16) as f32 * TILE_SIZE;
    let u0 = tx / ATLAS_SIZE;
    let v0 = ty / ATLAS_SIZE;
    let u1 = (tx + TILE_SIZE - TILE_INSET) / ATLAS_SIZE;
    let v1 = (ty + TILE_SIZE - TILE_INSET) / ATLAS_SIZE;
    let x = origin[0] as f32;
    let y = origin[1] as f32;
    let z = origin[2] as f32;
    // Vertices are counter-clockwise when viewed from outside the block.
    let positions = match face {
        0 => [
            [x, y, z + 1.0],
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
        ],
        1 => [
            [x + 1.0, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z],
            [x, y + 1.0, z],
            [x, y + 1.0, z + 1.0],
        ],
        2 => [
            [x, y + 1.0, z],
            [x + 1.0, y + 1.0, z],
            [x + 1.0, y, z],
            [x, y, z],
        ],
        3 => [
            [x, y + 1.0, z + 1.0],
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
        ],
        4 => [
            [x, y + 1.0, z + 1.0],
            [x, y + 1.0, z],
            [x, y, z],
            [x, y, z + 1.0],
        ],
        5 => [
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y, z],
            [x + 1.0, y + 1.0, z],
            [x + 1.0, y + 1.0, z + 1.0],
        ],
        _ => return Err(ViewError::InvalidFace(face)),
    };
    let base = u32::try_from(mesh.vertices.len()).map_err(|_| ViewError::IndexOverflow)?;
    let shade = face_shade(face)?;
    let uvs = match face {
        0 => [[u0, v1], [u0, v0], [u1, v0], [u1, v1]],
        1 => [[u1, v1], [u1, v0], [u0, v0], [u0, v1]],
        2 | 4 => [[u1, v0], [u0, v0], [u0, v1], [u1, v1]],
        3 => [[u0, v0], [u0, v1], [u1, v1], [u1, v0]],
        5 => [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
        _ => return Err(ViewError::InvalidFace(face)),
    };
    for (position, uv) in positions.into_iter().zip(uvs) {
        mesh.vertices.push(Vertex {
            position,
            uv,
            block_light,
            sky_light,
            minimum_light,
            shade,
            tint,
            tint_after_light,
        });
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    mesh.visible_faces += 1;
    Ok(())
}
