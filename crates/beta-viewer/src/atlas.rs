/// Native terrain atlas edge in texels.
const NATIVE_ATLAS_DIMENSION: u32 = 256;
/// Native terrain tile edge in texels.
pub(crate) const NATIVE_TILE_SIZE: u32 = 16;
/// Padded terrain atlas edge in texels (16x16 cells of 32x32).
pub(crate) const PADDED_ATLAS_DIMENSION: u32 = 512;
/// One padded cell: a 16x16 native tile plus two 8 texel gutters.
pub(crate) const PADDED_TILE_PITCH: u32 = 32;
/// Gutter width around each native tile in the padded atlas.
pub(crate) const PADDED_TILE_GUTTER: u32 = 8;
/// Padded mip levels: 0..=4 (512 down to 32). Level 4 still has 2x2 cells.
pub(crate) const ATLAS_MIP_LEVELS: u32 = beta_view::TERRAIN_MIP_LEVELS;

/// `BETA_TEXTURE_MIPMAPS=1` opts into the padded, mipmapped terrain path.
/// Without it the viewer keeps the native nearest/LOD-0 sampling, native UVs
/// and the native 256x256 atlas bind byte-for-byte.
pub(crate) fn terrain_mipmapped() -> bool {
    std::env::var_os("BETA_TEXTURE_MIPMAPS").is_some_and(|value| value == "1")
}

fn average_rgba(samples: [image::Rgba<u8>; 4]) -> image::Rgba<u8> {
    let mut rgba = [0_u8; 4];
    for (channel, value) in rgba.iter_mut().enumerate() {
        let total: u16 = samples
            .iter()
            .map(|pixel| u16::from(pixel.0[channel]))
            .sum();
        *value = ((total + 2) / 4) as u8;
    }
    image::Rgba(rgba)
}

/// Halves an RGBA image with the same 2x2 box average used by the native atlas
/// mips. Cell boundaries are even at every kept level, so no average crosses a
/// padded cell boundary.
pub(crate) fn downsample_half(previous: &image::RgbaImage) -> image::RgbaImage {
    let (width, height) = previous.dimensions();
    let mut next = image::RgbaImage::new(width / 2, height / 2);
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            next.put_pixel(
                x,
                y,
                average_rgba([
                    *previous.get_pixel(x * 2, y * 2),
                    *previous.get_pixel(x * 2 + 1, y * 2),
                    *previous.get_pixel(x * 2, y * 2 + 1),
                    *previous.get_pixel(x * 2 + 1, y * 2 + 1),
                ]),
            );
        }
    }
    next
}

/// One sub-rectangle of one atlas mip level that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MipWrite {
    pub(crate) level: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) size: u32,
}

/// Rebuilds one square region of `levels[level]` from the 2x2 box average of
/// the matching region at the previous level. `origin` and `size` are in the
/// target level's texels and `origin` is even-aligned in the previous level.
fn rebuild_mip_region(levels: &mut [image::RgbaImage], level: u32, origin: [u32; 2], size: u32) {
    let source = [origin[0] * 2, origin[1] * 2];
    let previous = &levels[level as usize - 1];
    let mut cell = image::RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            cell.put_pixel(
                x,
                y,
                average_rgba([
                    *previous.get_pixel(source[0] + x * 2, source[1] + y * 2),
                    *previous.get_pixel(source[0] + x * 2 + 1, source[1] + y * 2),
                    *previous.get_pixel(source[0] + x * 2, source[1] + y * 2 + 1),
                    *previous.get_pixel(source[0] + x * 2 + 1, source[1] + y * 2 + 1),
                ]),
            );
        }
    }
    for y in 0..size {
        for x in 0..size {
            levels[level as usize].put_pixel(origin[0] + x, origin[1] + y, *cell.get_pixel(x, y));
        }
    }
}

/// Uploads one changed mip sub-rectangle of an atlas texture.
pub(crate) fn upload_atlas_subregion(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip: &image::RgbaImage,
    write: MipWrite,
) {
    let full_width = mip.width();
    let offset = ((write.y * full_width + write.x) * 4) as usize;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: write.level,
            origin: wgpu::Origin3d {
                x: write.x,
                y: write.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &mip.as_raw()[offset..],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(full_width * 4),
            rows_per_image: Some(write.size),
        },
        wgpu::Extent3d {
            width: write.size,
            height: write.size,
            depth_or_array_layers: 1,
        },
    );
}

/// CPU copy of the padded terrain atlas and its mip chain.
///
/// Every native 16x16 tile lives in the center of a 32x32 cell of a 512x512
/// atlas; the 8 texel gutter repeats the tile edges. Mip level L keeps the
/// same layout at half scale, so a bilinear tap from tile content can never
/// reach a neighbouring tile. Only levels 0..=4 exist: at level 4 a cell is
/// 2x2 texels and the next level would merge different tiles.
pub(crate) struct PaddedAtlas {
    pub(crate) levels: Vec<image::RgbaImage>,
}

impl PaddedAtlas {
    pub(crate) fn from_native(native: &image::RgbaImage) -> Self {
        assert_eq!(
            native.dimensions(),
            (NATIVE_ATLAS_DIMENSION, NATIVE_ATLAS_DIMENSION),
            "native terrain atlas must be 256x256"
        );
        let mut base = image::RgbaImage::new(PADDED_ATLAS_DIMENSION, PADDED_ATLAS_DIMENSION);
        for tile_y in 0..16 {
            for tile_x in 0..16 {
                Self::write_cell(&mut base, tile_x, tile_y, |x, y| {
                    *native.get_pixel(tile_x * NATIVE_TILE_SIZE + x, tile_y * NATIVE_TILE_SIZE + y)
                });
            }
        }
        let mut levels = vec![base];
        for _ in 1..ATLAS_MIP_LEVELS {
            let next = downsample_half(levels.last().expect("previous mip level exists"));
            levels.push(next);
        }
        Self { levels }
    }

    /// Fills one 32x32 cell: the 16x16 source is centered and its edges are
    /// cloned into the 8 texel gutter on every side.
    fn write_cell(
        image: &mut image::RgbaImage,
        tile_x: u32,
        tile_y: u32,
        source: impl Fn(u32, u32) -> image::Rgba<u8>,
    ) {
        for y in 0..PADDED_TILE_PITCH {
            for x in 0..PADDED_TILE_PITCH {
                let sx = x
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let sy = y
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                image.put_pixel(
                    tile_x * PADDED_TILE_PITCH + x,
                    tile_y * PADDED_TILE_PITCH + y,
                    source(sx, sy),
                );
            }
        }
    }

    /// Writes one animated 16x16 tile into its cell of level 0 and rebuilds
    /// that cell at every mip level. Other cells are untouched, so their bytes
    /// stay identical.
    pub(crate) fn update_tile(
        &mut self,
        tile_x: u32,
        tile_y: u32,
        image: &[u8; 1024],
    ) -> Vec<MipWrite> {
        Self::write_cell(&mut self.levels[0], tile_x, tile_y, |x, y| {
            let index = ((y * NATIVE_TILE_SIZE + x) * 4) as usize;
            image::Rgba([
                image[index],
                image[index + 1],
                image[index + 2],
                image[index + 3],
            ])
        });
        let mut writes = vec![MipWrite {
            level: 0,
            x: tile_x * PADDED_TILE_PITCH,
            y: tile_y * PADDED_TILE_PITCH,
            size: PADDED_TILE_PITCH,
        }];
        for level in 1..ATLAS_MIP_LEVELS {
            let size = PADDED_TILE_PITCH >> level;
            let origin = [tile_x * size, tile_y * size];
            rebuild_mip_region(&mut self.levels, level, origin, size);
            writes.push(MipWrite {
                level,
                x: origin[0],
                y: origin[1],
                size,
            });
        }
        writes
    }
}

/// Native tile-isolated mip chain kept in sync with the animated 256x256 atlas.
///
/// Unlike the padded chain this is the original layout: level L has one
/// `16 >> L` square per native tile and each level is averaged only inside its
/// tile, exactly like [`build_atlas_mips`].
pub(crate) struct NativeAtlasMips {
    pub(crate) levels: Vec<image::RgbaImage>,
}

impl NativeAtlasMips {
    pub(crate) fn from_base(base: &image::RgbaImage) -> Self {
        Self {
            levels: build_atlas_mips(base),
        }
    }

    /// Writes one animated 16x16 tile into level 0 and rebuilds its region at
    /// every mip level. Other tiles are untouched.
    pub(crate) fn update_tile(
        &mut self,
        tile_x: u32,
        tile_y: u32,
        image: &[u8; 1024],
    ) -> Vec<MipWrite> {
        for y in 0..NATIVE_TILE_SIZE {
            for x in 0..NATIVE_TILE_SIZE {
                let index = ((y * NATIVE_TILE_SIZE + x) * 4) as usize;
                self.levels[0].put_pixel(
                    tile_x * NATIVE_TILE_SIZE + x,
                    tile_y * NATIVE_TILE_SIZE + y,
                    image::Rgba([
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3],
                    ]),
                );
            }
        }
        let mut writes = vec![MipWrite {
            level: 0,
            x: tile_x * NATIVE_TILE_SIZE,
            y: tile_y * NATIVE_TILE_SIZE,
            size: NATIVE_TILE_SIZE,
        }];
        for level in 1..ATLAS_MIP_LEVELS {
            let size = NATIVE_TILE_SIZE >> level;
            let origin = [tile_x * size, tile_y * size];
            rebuild_mip_region(&mut self.levels, level, origin, size);
            writes.push(MipWrite {
                level,
                x: origin[0],
                y: origin[1],
                size,
            });
        }
        writes
    }
}

/// Builds tile-isolated mip levels so minification does not alias and neighboring
/// terrain atlas tiles cannot bleed into one another at lower levels.
pub(crate) fn build_atlas_mips(base: &image::RgbaImage) -> Vec<image::RgbaImage> {
    debug_assert_eq!(base.dimensions(), (256, 256));
    let mut levels = vec![base.clone()];
    for level in 1..=4 {
        let previous = levels.last().expect("base atlas level exists");
        let tile_size = 16_u32 >> level;
        let source_tile_size = tile_size * 2;
        let dimension = 256_u32 >> level;
        let mut next = image::RgbaImage::new(dimension, dimension);
        for tile_y in 0..16 {
            for tile_x in 0..16 {
                for y in 0..tile_size {
                    for x in 0..tile_size {
                        let sx = tile_x * source_tile_size + x * 2;
                        let sy = tile_y * source_tile_size + y * 2;
                        let samples = [
                            previous.get_pixel(sx, sy),
                            previous.get_pixel(sx + 1, sy),
                            previous.get_pixel(sx, sy + 1),
                            previous.get_pixel(sx + 1, sy + 1),
                        ];
                        let mut rgba = [0_u8; 4];
                        for (channel, value) in rgba.iter_mut().enumerate() {
                            let total: u16 = samples
                                .iter()
                                .map(|pixel| u16::from(pixel.0[channel]))
                                .sum();
                            *value = ((total + 2) / 4) as u8;
                        }
                        next.put_pixel(
                            tile_x * tile_size + x,
                            tile_y * tile_size + y,
                            image::Rgba(rgba),
                        );
                    }
                }
            }
        }
        levels.push(next);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_mips_preserve_tile_colors_without_neighbor_bleed() {
        let mut atlas = image::RgbaImage::new(256, 256);
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                let color = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                for y in tile_y * 16..tile_y * 16 + 16 {
                    for x in tile_x * 16..tile_x * 16 + 16 {
                        atlas.put_pixel(x, y, color);
                    }
                }
            }
        }

        let levels = build_atlas_mips(&atlas);
        assert_eq!(levels.len(), 5);
        for (level, mip) in levels.iter().enumerate() {
            let tile_size = 16_u32 >> level;
            assert_eq!(mip.dimensions(), (256 >> level, 256 >> level));
            for tile_y in 0..16_u32 {
                for tile_x in 0..16_u32 {
                    let expected = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                    for y in tile_y * tile_size..tile_y * tile_size + tile_size {
                        for x in tile_x * tile_size..tile_x * tile_size + tile_size {
                            assert_eq!(*mip.get_pixel(x, y), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_geometry_matches_beta_view_constants() {
        assert_eq!(PADDED_ATLAS_DIMENSION as f32, beta_view::TERRAIN_ATLAS_SIZE);
        assert_eq!(PADDED_TILE_PITCH as f32, beta_view::TERRAIN_TILE_PITCH);
        assert_eq!(PADDED_TILE_GUTTER as f32, beta_view::TERRAIN_TILE_GUTTER);
        assert_eq!(ATLAS_MIP_LEVELS, beta_view::TERRAIN_MIP_LEVELS);
        assert_eq!(PADDED_ATLAS_DIMENSION, 16 * PADDED_TILE_PITCH);
        assert_eq!(PADDED_TILE_PITCH, 16 + 2 * PADDED_TILE_GUTTER);
    }

    fn native_test_atlas() -> image::RgbaImage {
        let mut atlas = image::RgbaImage::new(256, 256);
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                let color = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                for y in 0..16 {
                    for x in 0..16 {
                        atlas.put_pixel(tile_x * 16 + x, tile_y * 16 + y, color);
                    }
                }
            }
        }
        atlas
    }

    #[test]
    fn padded_atlas_centers_are_native_tiles_and_gutters_clone_edges() {
        let native = native_test_atlas();
        let padded = PaddedAtlas::from_native(&native);
        let base = &padded.levels[0];
        assert_eq!(base.dimensions(), (512, 512));
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                for y in 0..32_u32 {
                    for x in 0..32_u32 {
                        // The 16x16 native tile sits at local 8..24; every
                        // gutter texel repeats the nearest tile edge.
                        let sx = x.saturating_sub(8).min(NATIVE_TILE_SIZE - 1);
                        let sy = y.saturating_sub(8).min(NATIVE_TILE_SIZE - 1);
                        assert_eq!(
                            *base.get_pixel(tile_x * 32 + x, tile_y * 32 + y),
                            *native.get_pixel(tile_x * 16 + sx, tile_y * 16 + sy),
                            "cell ({tile_x},{tile_y}) local ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_mips_never_mix_neighbouring_tiles() {
        let padded = PaddedAtlas::from_native(&native_test_atlas());
        assert_eq!(padded.levels.len(), ATLAS_MIP_LEVELS as usize);
        for (level, mip) in padded.levels.iter().enumerate() {
            let pitch = PADDED_TILE_PITCH >> level as u32;
            assert_eq!(mip.dimensions(), (512 >> level, 512 >> level));
            for tile_y in 0..16_u32 {
                for tile_x in 0..16_u32 {
                    let expected = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                    for y in 0..pitch {
                        for x in 0..pitch {
                            assert_eq!(
                                *mip.get_pixel(tile_x * pitch + x, tile_y * pitch + y),
                                expected,
                                "level {level} cell ({tile_x},{tile_y}) local ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_animation_rebuilds_one_cell_and_leaves_others_identical() {
        let mut padded = PaddedAtlas::from_native(&native_test_atlas());
        let before = padded.levels.clone();
        let image: [u8; 1024] = std::array::from_fn(|index| (index % 251) as u8);
        let writes = padded.update_tile(3, 7, &image);
        assert_eq!(writes.len(), ATLAS_MIP_LEVELS as usize);
        for (level, write) in writes.iter().enumerate() {
            assert_eq!(write.level, level as u32);
            assert_eq!(write.x, 3 * (PADDED_TILE_PITCH >> level as u32));
            assert_eq!(write.y, 7 * (PADDED_TILE_PITCH >> level as u32));
            assert_eq!(write.size, PADDED_TILE_PITCH >> level as u32);
        }
        // The whole cell, gutters included, is the animated image.
        for y in 0..PADDED_TILE_PITCH {
            for x in 0..PADDED_TILE_PITCH {
                let sx = x
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let sy = y
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let index = ((sy * 16 + sx) * 4) as usize;
                assert_eq!(
                    padded.levels[0].get_pixel(3 * 32 + x, 7 * 32 + y).0,
                    [
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3]
                    ]
                );
            }
        }
        // Every level outside that cell is byte-identical after the tick.
        for (level, mip) in padded.levels.iter().enumerate() {
            let pitch = PADDED_TILE_PITCH >> level as u32;
            let (cell_x, cell_y) = (3 * pitch, 7 * pitch);
            for y in 0..mip.height() {
                for x in 0..mip.width() {
                    if (cell_x..cell_x + pitch).contains(&x)
                        && (cell_y..cell_y + pitch).contains(&y)
                    {
                        continue;
                    }
                    assert_eq!(
                        *mip.get_pixel(x, y),
                        *before[level].get_pixel(x, y),
                        "level {level} at ({x},{y})"
                    );
                }
            }
        }
        // Incremental updates equal a full rebuild from the updated base.
        let mut rebuilt = vec![padded.levels[0].clone()];
        for _ in 1..ATLAS_MIP_LEVELS {
            rebuilt.push(downsample_half(rebuilt.last().expect("previous level")));
        }
        assert_eq!(padded.levels, rebuilt);
    }

    #[test]
    fn native_atlas_animation_rebuilds_one_tile_and_leaves_others_identical() {
        let mut mips = NativeAtlasMips::from_base(&native_test_atlas());
        let before = mips.levels.clone();
        let image: [u8; 1024] = std::array::from_fn(|index| (index % 251) as u8);
        let writes = mips.update_tile(3, 7, &image);
        assert_eq!(writes.len(), 5);
        for (level, write) in writes.iter().enumerate() {
            let size = 16_u32 >> level as u32;
            assert_eq!(write.level, level as u32);
            assert_eq!((write.x, write.y, write.size), (3 * size, 7 * size, size));
        }
        for y in 0..16_u32 {
            for x in 0..16_u32 {
                let index = ((y * 16 + x) * 4) as usize;
                assert_eq!(
                    mips.levels[0].get_pixel(3 * 16 + x, 7 * 16 + y).0,
                    [
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3]
                    ]
                );
            }
        }
        // Every level outside that tile is byte-identical after the tick.
        for (level, mip) in mips.levels.iter().enumerate() {
            let size = 16_u32 >> level as u32;
            let (tile_x, tile_y) = (3 * size, 7 * size);
            for y in 0..mip.height() {
                for x in 0..mip.width() {
                    if (tile_x..tile_x + size).contains(&x) && (tile_y..tile_y + size).contains(&y)
                    {
                        continue;
                    }
                    assert_eq!(
                        *mip.get_pixel(x, y),
                        *before[level].get_pixel(x, y),
                        "level {level} at ({x},{y})"
                    );
                }
            }
        }
        // Incremental updates equal a full tile-isolated rebuild.
        assert_eq!(mips.levels, build_atlas_mips(&mips.levels[0]));
    }
}
