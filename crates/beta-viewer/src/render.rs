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
