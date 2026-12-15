use super::*;

#[test]
fn padded_uvs_stay_inside_their_tile_at_every_mip_level() {
    assert_eq!(TERRAIN_ATLAS_DIMENSION as f32, TERRAIN_ATLAS_SIZE);
    assert_eq!(TERRAIN_TILE_PITCH_TEXELS as f32, TERRAIN_TILE_PITCH);
    assert_eq!(TERRAIN_TILE_GUTTER_TEXELS as f32, TERRAIN_TILE_GUTTER);
    for tile in 0..256_u16 {
        let [u0, v0, u1, v1] = terrain_tile_uv(tile);
        let tile_x = f32::from(tile % 16);
        let tile_y = f32::from(tile / 16);
        for level in 0..TERRAIN_MIP_LEVELS {
            let scale = (1_u32 << level) as f32;
            let atlas = TERRAIN_ATLAS_SIZE / scale;
            let pitch = TERRAIN_TILE_PITCH / scale;
            let gutter = TERRAIN_TILE_GUTTER / scale;
            let content = TILE_SIZE / scale;
            let cell = [tile_x * pitch, tile_y * pitch];
            let start = [cell[0] + gutter, cell[1] + gutter];
            let end = [start[0] + content, start[1] + content];
            // Minimum corner sits exactly on the content edge; maximum
            // corner keeps the native inset inside it.
            for (axis, value) in [(0, u0), (1, v0)] {
                assert!(
                    (value * atlas - start[axis]).abs() <= 1.0e-4,
                    "tile {tile} level {level} axis {axis} min {value} vs {start:?}"
                );
            }
            for (axis, value) in [(0, u1), (1, v1)] {
                assert!(
                    value * atlas <= end[axis] + 1.0e-4,
                    "tile {tile} level {level} axis {axis} max {value} vs {end:?}"
                );
            }
            // One bilinear tap reaches half a texel around the UV; it
            // must stay inside this tile's cell at every level.
            for (axis, value) in [(0, u0), (1, v0), (0, u1), (1, v1)] {
                assert!(
                    value * atlas - 0.5 >= cell[axis] - 1.0e-4
                        && value * atlas + 0.5 <= cell[axis] + pitch + 1.0e-4,
                    "tile {tile} level {level} axis {axis} tap {value} leaves cell {cell:?}+{pitch}"
                );
            }
        }
    }
}

#[test]
fn native_uv_remap_matches_the_padded_tile_rectangle() {
    for tile in 0..256_u16 {
        let [u0, v0, u1, v1] = terrain_tile_uv(tile);
        let tx = f32::from(tile % 16) * TILE_SIZE;
        let ty = f32::from(tile / 16) * TILE_SIZE;
        let native = [
            [tx / ATLAS_SIZE, ty / ATLAS_SIZE],
            [tx / ATLAS_SIZE, (ty + TILE_SIZE - TILE_INSET) / ATLAS_SIZE],
            [(tx + TILE_SIZE - TILE_INSET) / ATLAS_SIZE, ty / ATLAS_SIZE],
            [
                (tx + TILE_SIZE - TILE_INSET) / ATLAS_SIZE,
                (ty + TILE_SIZE - TILE_INSET) / ATLAS_SIZE,
            ],
        ];
        let expected = [[u0, v0], [u0, v1], [u1, v0], [u1, v1]];
        for (native, expected) in native.into_iter().zip(expected) {
            let padded = padded_terrain_uv(native);
            for axis in 0..2 {
                assert!(
                    (padded[axis] - expected[axis]).abs() <= 1.0e-6,
                    "tile {tile} native {native:?}: padded {padded:?} vs {expected:?}"
                );
            }
        }
        // Nearest sampling picks the same content texel in both layouts,
        // including every exact texel boundary (where f32 rounding could
        // otherwise flip into the neighbouring texel).
        for axis in 0..2 {
            let tile_coord = if axis == 0 {
                f32::from(tile % 16)
            } else {
                f32::from(tile / 16)
            };
            for local in 0..16_u32 {
                let mut native = [0.0; 2];
                native[axis] = (tile_coord * TILE_SIZE + local as f32) / ATLAS_SIZE;
                let padded = padded_terrain_uv(native);
                let expected = tile_coord * TERRAIN_TILE_PITCH + TERRAIN_TILE_GUTTER + local as f32;
                assert_eq!(
                    (padded[axis] * TERRAIN_ATLAS_SIZE).floor(),
                    expected,
                    "tile {tile} axis {axis} local {local}"
                );
            }
        }
    }
}
