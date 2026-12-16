use crate::gpu::GpuChunkMesh;
use crate::{Vertex, inventory_screen, weather_runtime};
use beta_core::chunk::BlockData;
use beta_core::light::{LightDimension, sample_brightness};
use beta_view::{BlockMapping, Mesh};
use beta_viewer::{furnace_runtime, hud_overlay};
use wgpu::util::DeviceExt;
use winit::dpi::PhysicalSize;
/// Scalar day/night darkening of the clear color. This is deliberately not a
/// native sky renderer: it only scales the fixed blue background by the
/// accepted clear-weather sky subtraction, with a small floor so the world
/// stays visible at night. Rain particles and cloud layers are out of scope.
pub(crate) fn sky_clear_color(sky_subtraction: u8) -> wgpu::Color {
    let daylight = 0.15 + 0.85 * f64::from(weather_runtime::daylight_factor(sky_subtraction));
    wgpu::Color {
        r: 0.46 * daylight,
        g: 0.66 * daylight,
        b: 0.9 * daylight,
        a: 1.0,
    }
}

/// Native `uu.bb.bn` runtime value: the pumpkin item/block id.
const PUMPKIN_ITEM_ID: u16 = 86;

/// Native `uq.a(FZII)V` pumpkin gate for the viewer.
///
/// `hide_gui` is fixed to the native default `false` (the viewer has no
/// hide-GUI setting) and the helmet item comes from armor slot 3
/// (`fall_health.slots[3]`, native `ix.d(3)`). The armor model only accepts
/// ids 298..=317, so a pumpkin helmet is not representable today and this
/// branch is dormant; the gate itself is unit-tested.
pub(crate) fn pumpkin_blur_visible(helmet: Option<beta_core::armor_equipment::ArmorPiece>) -> bool {
    hud_overlay::pumpkin_blur_visible(false, helmet.map(|piece| piece.id), PUMPKIN_ITEM_ID)
}

/// Convert a logical GUI-space overlay quad to clip space.
///
/// The quad spans the whole viewport, so the GUI scale cancels out; UVs and
/// the vertex tint are preserved. The logical size is floored at one to keep
/// the transform finite for a degenerate window.
pub(crate) fn overlay_clip_vertices(
    vertices: [hud_overlay::OverlayVertex; 6],
    logical_width: f32,
    logical_height: f32,
) -> [hud_overlay::OverlayVertex; 6] {
    let width = logical_width.max(1.0);
    let height = logical_height.max(1.0);
    vertices.map(|mut vertex| {
        vertex.position = [
            vertex.position[0] / width * 2.0 - 1.0,
            1.0 - vertex.position[1] / height * 2.0,
        ];
        vertex
    })
}

pub(crate) fn preferred_surface_format(
    formats: &[wgpu::TextureFormat],
) -> Option<wgpu::TextureFormat> {
    [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ]
    .into_iter()
    .find(|format| formats.contains(format))
}

pub(crate) fn saved_vertex_brightness(
    vertex: &Vertex,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<f32, beta_core::light::LightError> {
    sample_brightness(
        vertex.block_light,
        vertex.sky_light,
        sky_subtraction,
        vertex.minimum_light,
        dimension,
    )
}

pub(crate) fn native_packed_vertex_color(vertex: &Vertex, brightness: f32) -> [f32; 3] {
    std::array::from_fn(|channel| {
        let shaded = if vertex.tint_after_light {
            vertex.shade * brightness
        } else {
            vertex.shade * vertex.tint[channel]
        };
        let encoded = if vertex.tint_after_light {
            shaded * vertex.tint[channel]
        } else {
            shaded * brightness
        };
        let packed = (encoded * 255.0).trunc().clamp(0.0, 255.0) as u8;
        f32::from(packed) / 255.0
    })
}

fn pack_opaque_mesh(
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
    padded: bool,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    mesh.vertices
        .iter()
        .map(|vertex| {
            let brightness = saved_vertex_brightness(vertex, sky_subtraction, dimension)?;
            let color = native_packed_vertex_color(vertex, brightness);
            // beta-view keeps producing pinned native UVs. The padded terrain
            // atlas expects the same tile at its padded cell, so the opt-in
            // path converts here, the single conversion point for section
            // meshes; the native path keeps the pinned UV unchanged.
            let uv = if padded {
                beta_view::padded_terrain_uv(vertex.uv)
            } else {
                vertex.uv
            };
            Ok([
                vertex.position[0],
                vertex.position[1],
                vertex.position[2],
                uv[0],
                uv[1],
                color[0],
                color[1],
                color[2],
            ])
        })
        .collect()
}

pub(crate) fn create_gpu_section_mesh(
    device: &wgpu::Device,
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
    padded: bool,
) -> Result<GpuChunkMesh, Box<dyn std::error::Error>> {
    let packed = pack_opaque_mesh(mesh, sky_subtraction, dimension, padded)?;
    let packed_bytes = packed.len() * std::mem::size_of::<[f32; 8]>();
    let index_bytes = mesh.indices.len() * std::mem::size_of::<u32>();
    if packed_bytes > 128 * 1024 * 1024 || index_bytes > 64 * 1024 * 1024 {
        return Err("section mesh exceeds viewer GPU buffer limits".into());
    }
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk opaque mesh vertices"),
        contents: if packed.is_empty() {
            bytemuck::cast_slice(&[[0.0_f32; 8]])
        } else {
            bytemuck::cast_slice(&packed)
        },
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk opaque mesh indices"),
        contents: if mesh.indices.is_empty() {
            bytemuck::cast_slice(&[0_u32])
        } else {
            bytemuck::cast_slice(&mesh.indices)
        },
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
    });
    Ok(GpuChunkMesh {
        vertex,
        index,
        index_count: mesh.indices.len() as u32,
    })
}
#[cfg(test)]
pub(crate) fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn depth(device: &wgpu::Device, size: PhysicalSize<u32>) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth buffer"),
            size: wgpu::Extent3d {
                width: size.width.max(1),
                height: size.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
pub(crate) fn drop_item_is_renderable(mappings: &[BlockMapping], id: u16, metadata: u8) -> bool {
    dropped_sprite_tile(id, u16::from(metadata)).is_some()
        || mappings.iter().any(|m| {
            u16::from(m.key.id) == id && m.key.metadata == metadata && m.is_renderable_cube()
        })
}

pub(crate) fn dropped_sprite_uses_terrain(id: u16) -> bool {
    matches!(id, 6 | 18 | 50)
}

pub(crate) fn dropped_sprite_tile(id: u16, damage: u16) -> Option<u8> {
    // Sapling and leaf drops use the native terrain icon as a visible fallback.
    // Leaf block faces are alpha-rendered (not eligible for the opaque cube path),
    // and this viewer has no native dropped-entity geometry capture for leaves.
    if !matches!(
        id,
        6 | 18 | 50 | 263 | 264 | 295 | 296 | 318 | 332 | 337 | 348
    ) {
        return None;
    }
    let rect = inventory_screen::item_icon_uv(id, damage).ok()?;
    Some((rect.y as u8 / 16) * 16 + (rect.x as u8 / 16))
}

/// Unlit (61) and lit (62) furnace blocks share the same container.
pub(crate) fn is_furnace_block(id: u8) -> bool {
    matches!(id, 61 | 62)
}

/// Furnace tick gate: the open furnace always ticks; other furnaces tick only
/// while they are near the player and still exist as a furnace block.
pub(crate) fn furnace_should_tick(
    position: [i32; 3],
    open: Option<[i32; 3]>,
    player: [f64; 3],
    block: Option<BlockData>,
) -> bool {
    if open == Some(position) {
        return true;
    }
    furnace_runtime::is_near(player, position, furnace_runtime::NEARBY_RADIUS)
        && block.is_some_and(|block| is_furnace_block(block.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::light::LightDimension;
    use beta_view::Vertex;

    #[test]
    fn overlay_quad_maps_logical_gui_corners_to_clip_space() {
        let vertices = super::overlay_clip_vertices(
            beta_viewer::hud_overlay::pumpkin_blur_vertices(640.0, 480.0),
            640.0,
            480.0,
        );
        // Native corners (0,h) (w,h) (w,0) (0,0), expanded as (0,1,2)(0,2,3).
        assert_eq!(vertices[0].position, [-1.0, -1.0]);
        assert_eq!(vertices[1].position, [1.0, -1.0]);
        assert_eq!(vertices[2].position, [1.0, 1.0]);
        assert_eq!(vertices[5].position, [-1.0, 1.0]);
        // UVs and the tint pass through unchanged.
        assert_eq!(vertices[0].uv, [0.0, 1.0]);
        assert_eq!(vertices[2].uv, [1.0, 0.0]);
        assert!(vertices.iter().all(|vertex| vertex.tint == [1.0; 3]));
        // A degenerate logical size stays finite.
        let zero = super::overlay_clip_vertices(
            beta_viewer::hud_overlay::pumpkin_blur_vertices(0.0, 0.0),
            0.0,
            0.0,
        );
        assert!(
            zero.iter()
                .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
        );
    }

    #[test]
    fn pumpkin_blur_gate_reads_armor_slot_three_and_is_dormant_for_real_armor() {
        use beta_core::armor_equipment::ArmorPiece;
        assert!(!super::pumpkin_blur_visible(None));
        assert!(!super::pumpkin_blur_visible(ArmorPiece::new(298, 0)));
        // `read_armor` only accepts 298..=317, so a pumpkin helmet cannot be
        // represented today; the native gate itself is proven with a literal.
        assert!(super::pumpkin_blur_visible(Some(ArmorPiece {
            id: 86,
            damage: 0
        })));
        assert!(!super::pumpkin_blur_visible(Some(ArmorPiece {
            id: 87,
            damage: 0
        })));
    }

    #[test]
    fn gravel_flint_passes_the_production_drop_renderability_gate() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 318, 0));
        assert!(!super::drop_item_is_renderable(&mappings, 318, 1));
        assert!(!super::drop_item_is_renderable(&mappings, 999, 0));
        let sprite = crate::dropped_item_mesh::sprite(6, [0.0; 3], 0.0, 0, 0.0, 0.0, 1.0)
            .expect("production flint sprite tile");
        assert_eq!(sprite.len(), 6);
    }

    #[test]
    fn furnace_interaction_gate_accepts_unlit_and_lit_blocks_only() {
        assert!(super::is_furnace_block(61));
        assert!(super::is_furnace_block(62));
        for id in [0, 4, 58, 60, 63, 255] {
            assert!(!super::is_furnace_block(id), "block {id}");
        }
    }

    #[test]
    fn furnace_tick_gate_uses_open_screen_and_nearby_furnace_block() {
        let player = [10.0, 64.0, 10.0];
        let furnace = beta_core::chunk::BlockData {
            id: 61,
            ..Default::default()
        };
        let lit = beta_core::chunk::BlockData {
            id: 62,
            ..Default::default()
        };
        let stone = beta_core::chunk::BlockData {
            id: 1,
            ..Default::default()
        };
        // The open furnace ticks regardless of distance or block state.
        assert!(super::furnace_should_tick(
            [0, 64, 0],
            Some([0, 64, 0]),
            player,
            None
        ));
        // Nearby furnace blocks tick, lit or unlit.
        assert!(super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(furnace)
        ));
        assert!(super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(lit)
        ));
        // Too far, absent or non-furnace blocks do not.
        assert!(!super::furnace_should_tick(
            [10, 64, 19],
            None,
            player,
            Some(furnace)
        ));
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            None
        ));
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(stone)
        ));
        // A different open furnace does not activate this one.
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            Some([1, 2, 3]),
            player,
            None
        ));
    }

    #[test]
    fn snowballs_and_glowstone_dust_pass_drop_renderability_gate() {
        let mappings = [];
        for id in [332, 348] {
            assert!(super::drop_item_is_renderable(&mappings, id, 0));
            assert!(!super::drop_item_is_renderable(&mappings, id, 1));
        }
    }

    #[test]
    fn torch_drop_passes_the_production_sprite_gate() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 50, 0));
        assert!(!super::drop_item_is_renderable(&mappings, 50, 1));
        let sprite = crate::dropped_item_mesh::sprite(80, [0.0; 3], 0.0, 0, 0.0, 0.0, 1.0)
            .expect("production torch sprite tile");
        assert_eq!(sprite.len(), 6);
        assert!(super::dropped_sprite_uses_terrain(50));
        assert!(!super::dropped_sprite_uses_terrain(318));
        assert_eq!(super::dropped_sprite_tile(50, 0), Some(80));
        assert_eq!(super::dropped_sprite_tile(318, 0), Some(6));

        let mut entities = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(41),
            beta_core::java_random::JavaRandom::new(42),
        );
        crate::drop_runtime::spawn(
            &mut entities,
            [8, 10, 8],
            (50, 5),
            None,
            &mut rng,
            &mut visual_rng,
            |id, metadata| super::drop_item_is_renderable(&mappings, id, metadata),
        );
        assert_eq!(entities.items().len(), 1);
        assert_eq!(entities.items()[0].stack.id(), 50);
    }

    #[test]
    fn native_leaf_drops_pass_the_production_gate_and_use_terrain_tiles() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 6, 0));
        assert!(super::drop_item_is_renderable(&mappings, 6, 3));
        assert!(super::drop_item_is_renderable(&mappings, 18, 0));
        assert!(super::drop_item_is_renderable(&mappings, 18, 3));
        assert!(!super::drop_item_is_renderable(&mappings, 6, 4));
        assert_eq!(super::dropped_sprite_tile(6, 0), Some(15));
        assert_eq!(super::dropped_sprite_tile(6, 1), Some(63));
        assert_eq!(super::dropped_sprite_tile(6, 2), Some(79));
        assert_eq!(super::dropped_sprite_tile(6, 3), Some(15));
        assert_eq!(super::dropped_sprite_tile(18, 1), Some(132));
        assert_eq!(super::dropped_sprite_tile(18, 5), Some(132));
        assert!(super::dropped_sprite_uses_terrain(6));
        assert!(super::dropped_sprite_uses_terrain(18));

        let mut entities = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(42),
        );
        crate::drop_runtime::spawn(
            &mut entities,
            [8, 10, 8],
            (18, 2),
            Some(359),
            &mut rng,
            &mut visual_rng,
            |id, metadata| super::drop_item_is_renderable(&mappings, id, metadata),
        );
        assert_eq!(entities.items().len(), 1);
        assert_eq!(
            entities.items()[0].stack,
            beta_core::items::ItemStack::new(18, 1, 2).unwrap()
        );
    }

    #[test]
    fn mined_coal_and_diamonds_have_renderable_item_sprites() {
        for id in [263, 264, 337] {
            assert!(super::drop_item_is_renderable(&[], id, 0));
            assert!(!super::dropped_sprite_uses_terrain(id));
        }
        assert!(!super::drop_item_is_renderable(&[], 264, 1));
    }

    #[test]
    fn surface_format_prefers_native_numeric_unorm_with_srgb_fallback() {
        use wgpu::TextureFormat as F;

        assert_eq!(
            preferred_surface_format(&[F::Rgba8UnormSrgb, F::Rgba8Unorm, F::Bgra8Unorm]),
            Some(F::Bgra8Unorm)
        );
        assert_eq!(
            preferred_surface_format(&[F::Bgra8UnormSrgb, F::Rgba8UnormSrgb]),
            Some(F::Bgra8UnormSrgb)
        );
        assert_eq!(preferred_surface_format(&[F::Rgba16Float]), None);
    }

    #[test]
    fn inverse_srgb_attachment_conversion_matches_known_channels() {
        let byte_cases = [
            (0_u8, 0.0),
            (10, 0.003_035_27),
            (11, 0.003_346_536),
            (128, 0.215_860_5),
            (255, 1.0),
        ];
        for (encoded_byte, expected_linear) in byte_cases {
            let encoded = f32::from(encoded_byte) / 255.0;
            assert!((srgb_to_linear(encoded) - expected_linear).abs() < 1.0e-7);
        }
        assert!((srgb_to_linear(0.04045) - (0.04045 / 12.92)).abs() < 1.0e-7);
        assert!(include_str!("shader.wgsl").contains("override OUTPUT_SRGB: u32 = 0u;"));
        assert!(include_str!("shader.wgsl").contains("if OUTPUT_SRGB != 0u {"));
        assert!(include_str!("shader.wgsl").contains("srgb_to_linear(native_rgb)"));
    }

    #[test]
    fn sky_clear_color_darkens_monotonically_with_sky_subtraction() {
        let noon = super::sky_clear_color(0);
        assert_eq!((noon.r, noon.g, noon.b), (0.46, 0.66, 0.9));
        let mut previous = noon;
        for subtraction in 0..=15 {
            let color = super::sky_clear_color(subtraction);
            assert!(color.r <= previous.r && color.g <= previous.g && color.b <= previous.b);
            previous = color;
        }
        assert!(super::sky_clear_color(11).r < noon.r);
        assert_eq!(super::sky_clear_color(11), super::sky_clear_color(15));
    }

    #[test]
    fn saved_time_brightness_applies_dimension_subtraction_and_emission_minimum() {
        let vertex = Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            block_light: 0,
            sky_light: 15,
            minimum_light: 0,
            shade: 1.0,
            tint: [1.0; 3],
            tint_after_light: false,
        };
        let day_subtraction =
            beta_core::light::sky_subtraction(6_000, 1.0, LightDimension::Overworld).unwrap();
        let night_subtraction =
            beta_core::light::sky_subtraction(18_000, 1.0, LightDimension::Overworld).unwrap();
        assert_eq!(day_subtraction, 0);
        assert_eq!(night_subtraction, 11);
        assert_eq!(
            saved_vertex_brightness(&vertex, day_subtraction, LightDimension::Overworld),
            Ok(1.0)
        );
        assert_eq!(
            saved_vertex_brightness(&vertex, night_subtraction, LightDimension::Overworld),
            Ok(beta_core::light::brightness(4, LightDimension::Overworld).unwrap())
        );
        let dark_sample = Vertex {
            sky_light: 0,
            ..vertex
        };
        assert_eq!(
            saved_vertex_brightness(&dark_sample, 0, LightDimension::Overworld),
            Ok(0.05)
        );
        assert_eq!(
            saved_vertex_brightness(&dark_sample, 0, LightDimension::Nether),
            Ok(0.1)
        );
        let emitted = Vertex {
            minimum_light: 15,
            ..vertex
        };
        assert_eq!(
            saved_vertex_brightness(&emitted, night_subtraction, LightDimension::Overworld),
            Ok(1.0)
        );
    }

    #[test]
    fn packed_vertex_colors_match_direct_native_capture() {
        const FIXTURE: &str = include_str!("../../../tests/fixtures/light/vertex-color.tsv");
        let mut cases = 0;
        let mut vertices = 0;
        for line in FIXTURE.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            if fields[0] == "case" {
                assert_eq!(fields[4], "1", "native renderer should render this case");
                cases += 1;
            } else if fields[0] == "vertex" {
                let block_id = fields[1].parse::<u8>().unwrap();
                let brightness = f32::from_bits(u32::from_str_radix(fields[2], 16).unwrap());
                let face_shade = match fields[4] {
                    "down" => 0.5,
                    "up" => 1.0,
                    "north" | "south" => 0.8,
                    "west" | "east" => 0.6,
                    other => panic!("unknown native face {other}"),
                };
                let tint_after_light = fields[5] == "overlay";
                let mut tint = [0.0; 3];
                for (channel, bits) in tint.iter_mut().zip(&fields[7..10]) {
                    *channel = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
                }
                // Native grass base sides use white; the top and overlays use palette tint.
                if block_id == 2 && fields[5] == "base" && fields[4] != "up" {
                    tint = [1.0; 3];
                }
                let vertex = Vertex {
                    position: [0.0; 3],
                    uv: [0.0; 2],
                    block_light: 0,
                    sky_light: 0,
                    minimum_light: 0,
                    shade: face_shade,
                    tint,
                    tint_after_light,
                };
                let actual = native_packed_vertex_color(&vertex, brightness);
                let packed = u32::from_str_radix(fields[10], 16).unwrap();
                let expected = [packed & 0xff, (packed >> 8) & 0xff, (packed >> 16) & 0xff];
                for channel in 0..3 {
                    let actual = (actual[channel] * 255.0).round() as u32;
                    assert_eq!(actual, expected[channel], "native row: {line}");
                }
                vertices += 1;
            } else {
                panic!("unknown vertex-color fixture row: {line}");
            }
        }
        assert_eq!(cases, 12);
        assert_eq!(vertices, 504);
    }
}
