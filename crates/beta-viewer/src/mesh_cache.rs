use std::collections::BTreeMap;

use beta_core::{chunk::split_block_coord, light::LightDimension};
use beta_view::{Mesh, Scene, SceneChunk, fluid::Mesh as FluidMesh};
use wgpu::util::DeviceExt;

use crate::render::{native_packed_vertex_color, saved_vertex_brightness};
pub(crate) fn section_mesh_stats(cache: &SectionMeshCache) -> (usize, usize) {
    cache.values().fold((0, 0), |(faces, unsupported), mesh| {
        (
            faces + mesh.visible_faces,
            unsupported + mesh.unsupported_blocks,
        )
    })
}

pub(crate) fn section_mesh_vertex_count(cache: &SectionMeshCache) -> usize {
    cache.values().map(|mesh| mesh.vertices.len()).sum()
}

pub(crate) fn section_mesh_vertex_count_for_chunks(
    cache: &SectionMeshCache,
    chunks: &[(i32, i32)],
) -> usize {
    chunks
        .iter()
        .flat_map(|&(x, z)| (0..8_u8).map(move |section_y| (x, z, section_y)))
        .filter_map(|key| cache.get(&key))
        .map(|mesh| mesh.vertices.len())
        .sum()
}

pub(crate) fn join_fluid_cache(cache: &BTreeMap<(i32, i32), FluidMesh>) -> FluidMesh {
    FluidMesh {
        vertices: ordered_chunk_meshes(cache)
            .into_iter()
            .flat_map(|(_, chunk_mesh)| chunk_mesh.vertices.iter().copied())
            .collect(),
    }
}

/// Rebuilds the combined fluid mesh while borrowing unchanged chunk geometry.
/// The final vertex vector still has to be replaced for GPU upload, but this
/// avoids a temporary cloned fluid cache and preserves the established order.
pub(crate) fn join_fluid_cache_with_updates(
    cache: &ChunkFluidMeshCache,
    dirty: &[(i32, i32)],
    replacements: &[((i32, i32), Option<FluidMesh>)],
) -> FluidMesh {
    let mut keys: Vec<_> = cache.keys().copied().collect();
    for (key, mesh) in replacements {
        if mesh.is_some() && !cache.contains_key(key) {
            keys.push(*key);
        }
    }
    keys.sort_by_key(|(x, z)| (*z, *x));
    keys.dedup();
    let capacity = keys
        .iter()
        .map(|key| {
            if dirty.contains(key) {
                replacements
                    .iter()
                    .find(|(replacement_key, _)| replacement_key == key)
                    .and_then(|(_, mesh)| mesh.as_ref())
                    .map_or(0, |mesh| mesh.vertices.len())
            } else {
                cache.get(key).map_or(0, |mesh| mesh.vertices.len())
            }
        })
        .sum();
    let mut vertices = Vec::with_capacity(capacity);
    for key in keys {
        let mesh = if dirty.contains(&key) {
            replacements
                .iter()
                .find(|(replacement_key, _)| *replacement_key == key)
                .and_then(|(_, mesh)| mesh.as_ref())
        } else {
            cache.get(&key)
        };
        if let Some(mesh) = mesh {
            vertices.extend_from_slice(&mesh.vertices);
        }
    }
    FluidMesh { vertices }
}

/// Reuse the published fluid buffers only if every rebuilt fluid chunk is
/// byte-for-byte identical to its cached mesh, including vertex colors.
pub(crate) fn fluid_cache_changed(
    cache: &ChunkFluidMeshCache,
    replacements: &[((i32, i32), Option<FluidMesh>)],
) -> bool {
    replacements
        .iter()
        .any(|(key, mesh)| match (cache.get(key), mesh) {
            (None, None) => false,
            (Some(old), Some(new)) if old.vertices.len() == new.vertices.len() => {
                old.vertices.iter().zip(&new.vertices).any(|(a, b)| {
                    a.color != b.color
                        || a.position
                            .iter()
                            .zip(b.position)
                            .any(|(x, y)| x.to_bits() != y.to_bits())
                        || a.uv
                            .iter()
                            .zip(b.uv)
                            .any(|(x, y)| x.to_bits() != y.to_bits())
                })
            }
            _ => true,
        })
}

type ChunkPortalMeshCache = BTreeMap<(i32, i32), Mesh>;

/// Fully prepared portal pass state; published only after the edit succeeds.
pub(crate) struct PreparedPortal {
    pub(crate) cache: ChunkPortalMeshCache,
    pub(crate) vertices: Vec<[f32; 8]>,
    pub(crate) gpu: Option<(wgpu::Buffer, u32)>,
}

pub(crate) fn build_portal_mesh_cache(
    scene: &Scene,
) -> Result<ChunkPortalMeshCache, Box<dyn std::error::Error>> {
    let mut portals = BTreeMap::new();
    let bounds = scene.bounds();
    for z in bounds.min_chunk_z..bounds.min_chunk_z + i32::from(bounds.depth) {
        for x in bounds.min_chunk_x..bounds.min_chunk_x + i32::from(bounds.width) {
            let mesh = scene.portal_mesh_chunks(beta_view::MeshLimits::default(), &[(x, z)])?;
            if !mesh.vertices.is_empty() {
                portals.insert((x, z), mesh);
            }
        }
    }
    Ok(portals)
}

/// Expands the indexed portal quads into the water-compatible vertex layout
/// consumed by the blended `fs_fluid` pipeline.
fn pack_portal_mesh(
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    mesh.indices
        .iter()
        .map(|&index| {
            let vertex = mesh
                .vertices
                .get(index as usize)
                .ok_or("portal mesh index out of range")?;
            let brightness = saved_vertex_brightness(vertex, sky_subtraction, dimension)?;
            let color = native_packed_vertex_color(vertex, brightness);
            Ok([
                vertex.position[0],
                vertex.position[1],
                vertex.position[2],
                vertex.uv[0],
                vertex.uv[1],
                color[0],
                color[1],
                color[2],
            ])
        })
        .collect()
}

pub(crate) fn join_portal_cache(
    cache: &ChunkPortalMeshCache,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    let mut vertices = Vec::new();
    for (_, mesh) in ordered_chunk_meshes(cache) {
        vertices.extend(pack_portal_mesh(mesh, sky_subtraction, dimension)?);
    }
    Ok(vertices)
}

pub(crate) fn prepare_portal_gpu_buffer(
    device: &wgpu::Device,
    vertices: &[[f32; 8]],
) -> Result<(wgpu::Buffer, u32), Box<dyn std::error::Error>> {
    let vertex_bytes = vertices
        .len()
        .checked_mul(std::mem::size_of::<[f32; 8]>())
        .ok_or("portal vertex buffer size overflow")?;
    if vertex_bytes > 128 * 1024 * 1024 {
        return Err("portal GPU buffer exceeds viewer buffer limits".into());
    }
    let vertex_count =
        u32::try_from(vertices.len()).map_err(|_| "portal mesh exceeds u32 draw range")?;
    let contents = if vertices.is_empty() {
        bytemuck::cast_slice(&[[0.0_f32; 8]])
    } else {
        bytemuck::cast_slice(vertices)
    };
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("translucent portal vertices"),
        contents,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    Ok((vertex, vertex_count))
}

fn ordered_chunk_meshes<T>(cache: &BTreeMap<(i32, i32), T>) -> Vec<(&(i32, i32), &T)> {
    let mut chunks: Vec<_> = cache.iter().collect();
    chunks.sort_by_key(|((x, z), _)| (*z, *x));
    chunks
}

pub(crate) type ChunkFluidMeshCache = BTreeMap<(i32, i32), FluidMesh>;
pub(crate) type SectionMeshKey = (i32, i32, u8);
pub(crate) type SectionMeshCache = BTreeMap<SectionMeshKey, Mesh>;
pub(crate) type SectionMeshReplacements = BTreeMap<SectionMeshKey, Option<Mesh>>;

pub(crate) fn validate_section_mesh_limits(
    sections: &SectionMeshCache,
    replacements: &SectionMeshReplacements,
    chunks: &std::collections::BTreeSet<(i32, i32)>,
    limits: beta_view::MeshLimits,
) -> Result<(), Box<dyn std::error::Error>> {
    for &(x, z) in chunks {
        let mut vertex_count = 0_usize;
        let mut index_count = 0_usize;
        for section_y in 0..8_u8 {
            let key = (x, z, section_y);
            let section_mesh = match replacements.get(&key) {
                Some(mesh) => mesh.as_ref(),
                None => sections.get(&key),
            };
            if let Some(section_mesh) = section_mesh {
                vertex_count = vertex_count
                    .checked_add(section_mesh.vertices.len())
                    .ok_or("combined section vertex count overflow")?;
                index_count = index_count
                    .checked_add(section_mesh.indices.len())
                    .ok_or("combined section index count overflow")?;
            }
        }
        if vertex_count > limits.max_vertices || index_count > limits.max_indices {
            return Err("combined section mesh exceeds viewer mesh limits".into());
        }
    }
    Ok(())
}

pub(crate) fn dirty_sections_between(
    before: &[SceneChunk],
    after: &[SceneChunk],
) -> Result<std::collections::BTreeSet<SectionMeshKey>, Box<dyn std::error::Error>> {
    let mut chunk_keys = std::collections::BTreeSet::new();
    chunk_keys.extend(before.iter().map(|chunk| (chunk.x, chunk.z)));
    chunk_keys.extend(after.iter().map(|chunk| (chunk.x, chunk.z)));
    let after_keys: std::collections::BTreeSet<_> =
        after.iter().map(|chunk| (chunk.x, chunk.z)).collect();
    let mut dirty = std::collections::BTreeSet::new();
    for (chunk_x, chunk_z) in chunk_keys {
        let before_chunk = before
            .iter()
            .find(|chunk| (chunk.x, chunk.z) == (chunk_x, chunk_z));
        let after_chunk = after
            .iter()
            .find(|chunk| (chunk.x, chunk.z) == (chunk_x, chunk_z));
        if let (Some(old), Some(new)) = (before_chunk, after_chunk)
            && old.data == new.data
        {
            continue;
        }
        for local_x in 0..16_u8 {
            for local_z in 0..16_u8 {
                for y in 0..128_u8 {
                    let old = before_chunk
                        .map(|chunk| chunk.data.get(local_x, y, local_z))
                        .transpose()?
                        .unwrap_or_default();
                    let new = after_chunk
                        .map(|chunk| chunk.data.get(local_x, y, local_z))
                        .transpose()?
                        .unwrap_or_default();
                    if (old.id, old.metadata, old.block_light, old.sky_light)
                        == (new.id, new.metadata, new.block_light, new.sky_light)
                    {
                        continue;
                    }
                    let world_x = chunk_x
                        .checked_mul(16)
                        .and_then(|base| base.checked_add(i32::from(local_x)))
                        .ok_or("mesh diff world x coordinate overflow")?;
                    let world_z = chunk_z
                        .checked_mul(16)
                        .and_then(|base| base.checked_add(i32::from(local_z)))
                        .ok_or("mesh diff world z coordinate overflow")?;
                    // Face visibility samples neighbors and their above IDs.
                    // Keep a two-block vertical halo to cover that dependency.
                    for affected_y in (i32::from(y) - 2).max(0)..=(i32::from(y) + 2).min(127) {
                        for affected_z in world_z.saturating_sub(1)..=world_z.saturating_add(1) {
                            for affected_x in world_x.saturating_sub(1)..=world_x.saturating_add(1)
                            {
                                let (section_x, _) = split_block_coord(affected_x);
                                let (section_z, _) = split_block_coord(affected_z);
                                if after_keys.contains(&(section_x, section_z)) {
                                    dirty.insert((section_x, section_z, (affected_y / 16) as u8));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(dirty)
}
/// Alpha-blended water must be submitted back-to-front. Geometry emits each
/// quad as two consecutive triangles, so sort whole six-vertex quads and keep
/// their native vertex order intact.
pub(crate) fn sort_fluid_quad_indices(
    vertices: &[beta_view::fluid::Vertex],
    camera: [f32; 3],
) -> Result<Vec<u32>, &'static str> {
    if !vertices.len().is_multiple_of(6) {
        return Err("fluid mesh vertex count is not a whole number of quads");
    }
    let quad_count = vertices.len() / 6;
    if vertices.len() > u32::MAX as usize {
        return Err("fluid mesh exceeds u32 index range");
    }
    let mut order: Vec<_> = vertices
        .chunks_exact(6)
        .enumerate()
        .map(|(index, quad)| {
            let center = std::array::from_fn::<_, 3, _>(|axis| {
                quad.iter().map(|vertex| vertex.position[axis]).sum::<f32>() / 6.0
            });
            let distance = (0..3)
                .map(|axis| (center[axis] - camera[axis]).powi(2))
                .sum::<f32>();
            (distance, index)
        })
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut sorted = Vec::with_capacity(vertices.len());
    for (_, index) in order {
        let base = u32::try_from(index.checked_mul(6).ok_or("fluid index overflow")?)
            .map_err(|_| "fluid mesh exceeds u32 index range")?;
        sorted.extend(base..base + 6);
    }
    debug_assert_eq!(sorted.len(), quad_count * 6);
    Ok(sorted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FluidFrameUploadBytes {
    pub(crate) vertex: usize,
    pub(crate) indices: usize,
}

pub(crate) fn fluid_frame_upload_bytes(index_count: usize) -> Option<FluidFrameUploadBytes> {
    Some(FluidFrameUploadBytes {
        vertex: 0,
        indices: index_count.checked_mul(std::mem::size_of::<u32>())?,
    })
}

pub(crate) fn fluid_gpu_layout(vertex_count: usize) -> Result<(usize, usize, u32), &'static str> {
    if !vertex_count.is_multiple_of(6) {
        return Err("fluid mesh vertex count is not a whole number of quads");
    }
    let vertex_bytes = vertex_count
        .checked_mul(std::mem::size_of::<[f32; 8]>())
        .ok_or("fluid vertex buffer size overflow")?;
    let index_bytes = vertex_count
        .checked_mul(std::mem::size_of::<u32>())
        .ok_or("fluid index buffer size overflow")?;
    let vertex_count_u32 =
        u32::try_from(vertex_count).map_err(|_| "fluid mesh exceeds u32 draw range")?;
    if vertex_bytes > 128 * 1024 * 1024 || index_bytes > 128 * 1024 * 1024 {
        return Err("fluid GPU buffers exceed viewer buffer limits");
    }
    Ok((vertex_bytes, index_bytes, vertex_count_u32))
}

pub(crate) fn prepare_fluid_gpu_buffers(
    device: &wgpu::Device,
    vertices: &[beta_view::fluid::Vertex],
) -> Result<(wgpu::Buffer, wgpu::Buffer, u32), Box<dyn std::error::Error>> {
    let (vertex_bytes, index_bytes, vertex_count) = fluid_gpu_layout(vertices.len())?;
    let packed: Vec<[f32; 8]> = vertices
        .iter()
        .map(|v| {
            [
                v.position[0],
                v.position[1],
                v.position[2],
                v.uv[0],
                v.uv[1],
                ((v.color >> 16) & 255) as f32 / 255.0,
                ((v.color >> 8) & 255) as f32 / 255.0,
                (v.color & 255) as f32 / 255.0,
            ]
        })
        .collect();
    debug_assert_eq!(packed.len() * std::mem::size_of::<[f32; 8]>(), vertex_bytes);
    let vertex_contents = if packed.is_empty() {
        bytemuck::cast_slice(&[[0.0_f32; 8]])
    } else {
        bytemuck::cast_slice(&packed)
    };
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("static transparent water vertices"),
        contents: vertex_contents,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sorted transparent water indices"),
        size: index_bytes.max(4) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    Ok((vertex_buffer, index_buffer, vertex_count))
}
