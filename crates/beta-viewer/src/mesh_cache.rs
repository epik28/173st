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

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::chunk::{BlockData, ChunkData};
    use beta_view::Vertex;

    #[test]
    fn fluid_upload_is_skipped_only_for_identical_chunk_meshes() {
        let vertex = beta_view::fluid::Vertex {
            position: [0.0, 1.0, 2.0],
            uv: [0.25, 0.5],
            color: 0x12345678,
        };
        let original = super::FluidMesh {
            vertices: vec![vertex],
        };
        let cache = BTreeMap::from([((0, 0), original.clone())]);
        assert!(!super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(original.clone())), ((1, 0), None)]
        ));
        assert!(super::fluid_cache_changed(&cache, &[((0, 0), None)]));
        let mut changed = original.clone();
        changed.vertices[0].color ^= 1;
        assert!(super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(changed))]
        ));
        let mut signed_zero = original;
        signed_zero.vertices[0].position[0] = -0.0;
        assert!(super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(signed_zero))]
        ));
    }

    fn scene_chunks_at(coords: &[(i32, i32)]) -> Vec<SceneChunk> {
        coords
            .iter()
            .map(|&(x, z)| SceneChunk {
                x,
                z,
                data: ChunkData::new(),
            })
            .collect()
    }

    #[test]
    fn section_dirty_diff_tracks_ids_metadata_and_both_light_nibbles() {
        for state in [
            BlockData {
                id: 1,
                ..Default::default()
            },
            BlockData {
                metadata: 1,
                ..Default::default()
            },
            BlockData {
                block_light: 1,
                ..Default::default()
            },
            BlockData {
                sky_light: 1,
                ..Default::default()
            },
        ] {
            let before = scene_chunks_at(&[(0, 0)]);
            let mut after = before.clone();
            after[0].data.set(5, 40, 7, state).unwrap();
            assert_eq!(
                super::dirty_sections_between(&before, &after).unwrap(),
                std::collections::BTreeSet::from([(0, 0, 2)])
            );
        }
    }

    #[test]
    fn section_dirty_diff_expands_across_all_chunk_faces_at_a_corner() {
        let keys = [(-1, 1), (-1, 2), (0, 1), (0, 2)];
        let before = scene_chunks_at(&keys);
        let mut after = before.clone();
        let edited_chunk = after
            .iter_mut()
            .find(|chunk| (chunk.x, chunk.z) == (-1, 1))
            .unwrap();
        edited_chunk
            .data
            .set(
                15,
                15,
                15,
                BlockData {
                    id: 1,
                    ..Default::default()
                },
            )
            .unwrap();
        let dirty = super::dirty_sections_between(&before, &after).unwrap();
        assert_eq!(dirty.len(), 8);
        for (x, z) in [(-1, 1), (-1, 2), (0, 1), (0, 2)] {
            assert!(dirty.contains(&(x, z, 0)));
            assert!(dirty.contains(&(x, z, 1)));
        }
    }

    #[test]
    fn section_cache_stats_and_limits_sum_without_joining_meshes() {
        let vertex = Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            block_light: 0,
            sky_light: 0,
            minimum_light: 0,
            shade: 1.0,
            tint: [1.0; 3],
            tint_after_light: false,
        };
        let section = Mesh {
            vertices: vec![vertex; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            visible_faces: 1,
            unsupported_blocks: 2,
        };
        let sections = SectionMeshCache::from([
            ((0, 0, 0), section.clone()),
            ((0, 0, 1), section.clone()),
            ((1, 0, 0), section),
        ]);
        assert_eq!(super::section_mesh_stats(&sections), (3, 6));
        assert_eq!(super::section_mesh_vertex_count(&sections), 12);
        assert_eq!(
            super::section_mesh_vertex_count_for_chunks(&sections, &[(0, 0)]),
            8
        );
        let chunks = std::collections::BTreeSet::from([(0, 0)]);
        let limits = beta_view::MeshLimits {
            max_vertices: 7,
            max_indices: 11,
        };
        assert!(
            super::validate_section_mesh_limits(
                &sections,
                &super::SectionMeshReplacements::new(),
                &chunks,
                limits,
            )
            .is_err()
        );
        assert!(
            super::validate_section_mesh_limits(
                &sections,
                &super::SectionMeshReplacements::from([((0, 0, 1), None)]),
                &chunks,
                limits,
            )
            .is_ok()
        );
    }

    #[test]
    fn section_gpu_key_order_matches_chunk_then_section_draw_order() {
        let sections = BTreeMap::from([
            ((1, -1, 2), ()),
            ((-2, 3, 4), ()),
            ((1, -1, 0), ()),
            ((-2, 3, 1), ()),
            ((1, 2, 0), ()),
        ]);
        assert_eq!(
            sections.keys().copied().collect::<Vec<_>>(),
            vec![(-2, 3, 1), (-2, 3, 4), (1, -1, 0), (1, -1, 2), (1, 2, 0)]
        );
    }

    #[test]
    fn fluid_cache_updates_match_full_join_order_and_removals() {
        let vertex = |x| beta_view::fluid::Vertex {
            position: [x, 0.0, 0.0],
            uv: [0.0, 0.0],
            color: 0,
        };
        let cache: ChunkFluidMeshCache = BTreeMap::from([
            (
                (0, 0),
                FluidMesh {
                    vertices: vec![vertex(1.0)],
                },
            ),
            (
                (1, 0),
                FluidMesh {
                    vertices: vec![vertex(2.0), vertex(3.0)],
                },
            ),
            (
                (0, 1),
                FluidMesh {
                    vertices: vec![vertex(4.0)],
                },
            ),
        ]);
        let replacements = [
            (
                (1, 0),
                Some(FluidMesh {
                    vertices: vec![vertex(5.0)],
                }),
            ),
            ((0, 1), None),
            (
                (2, 0),
                Some(FluidMesh {
                    vertices: vec![vertex(6.0)],
                }),
            ),
        ];
        let result =
            super::join_fluid_cache_with_updates(&cache, &[(1, 0), (0, 1), (2, 0)], &replacements);
        assert_eq!(
            result
                .vertices
                .iter()
                .map(|v| v.position[0])
                .collect::<Vec<_>>(),
            [1.0, 5.0, 6.0]
        );
        assert_eq!(
            super::join_fluid_cache(&cache)
                .vertices
                .iter()
                .map(|v| v.position[0])
                .collect::<Vec<_>>(),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    #[ignore = "manual CPU benchmark for fluid cache update strategy"]
    fn benchmark_fluid_cache_update_strategy() {
        use std::time::Instant;

        let vertices: Vec<_> = (0..8192)
            .map(|i| beta_view::fluid::Vertex {
                position: [i as f32, 0.0, 0.0],
                uv: [0.0, 0.0],
                color: 0,
            })
            .collect();
        let cache: ChunkFluidMeshCache = (0..25)
            .map(|i| {
                (
                    (i % 5, i / 5),
                    FluidMesh {
                        vertices: vertices.clone(),
                    },
                )
            })
            .collect();
        let replacement = vec![vertex_for_benchmark(9000.0); 8192];
        let updates = [(
            (2, 2),
            Some(FluidMesh {
                vertices: replacement,
            }),
        )];
        let dirty = [(2, 2)];
        let rounds = 100;
        let start = Instant::now();
        let mut baseline_count = 0;
        for _ in 0..rounds {
            let mut cloned = cache.clone();
            cloned.insert((2, 2), updates[0].1.as_ref().unwrap().clone());
            baseline_count += super::join_fluid_cache(&cloned).vertices.len();
        }
        let baseline = start.elapsed();
        let start = Instant::now();
        let mut updated_count = 0;
        for _ in 0..rounds {
            updated_count += super::join_fluid_cache_with_updates(&cache, &dirty, &updates)
                .vertices
                .len();
        }
        let optimized = start.elapsed();
        assert_eq!(baseline_count, updated_count);
        eprintln!(
            "fluid cache benchmark: baseline={baseline:?}, updated={optimized:?}, rounds={rounds}, vertices/round={}",
            baseline_count / rounds
        );
    }

    fn vertex_for_benchmark(x: f32) -> beta_view::fluid::Vertex {
        beta_view::fluid::Vertex {
            position: [x, 0.0, 0.0],
            uv: [0.0, 0.0],
            color: 0,
        }
    }

    #[test]
    fn transparent_water_quad_indices_sort_groups_without_reordering_triangles() {
        let quad = |x: f32| {
            let points = [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 1.0, 1.0], [x, 0.0, 1.0]];
            [0, 1, 2, 0, 2, 3].map(|index| beta_view::fluid::Vertex {
                position: points[index],
                uv: [index as f32, 0.0],
                color: index as u32,
            })
        };
        let mut submitted = Vec::new();
        submitted.extend(quad(1.0));
        submitted.extend(quad(2.0));
        submitted.extend(quad(3.0));
        let indices = sort_fluid_quad_indices(&submitted, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!(
            indices,
            (12..18).chain(6..12).chain(0..6).collect::<Vec<_>>()
        );
        assert_eq!(indices.len(), submitted.len());
        assert_eq!(
            indices.chunks_exact(6).next().unwrap(),
            &(12..18).collect::<Vec<_>>()
        );
        assert_eq!(submitted[indices[0] as usize].uv[0], 0.0);
        assert_eq!(submitted[indices[1] as usize].uv[0], 1.0);
        assert_eq!(submitted[indices[2] as usize].uv[0], 2.0);
    }

    #[test]
    fn transparent_water_index_order_preserves_equal_depth_submission_order() {
        let make_quad = |x: f32| {
            [0, 0, 0, 0, 0, 0].map(|_| beta_view::fluid::Vertex {
                position: [x, 0.0, 0.0],
                uv: [x, 0.0],
                color: 0,
            })
        };
        let submitted: Vec<_> = [make_quad(-2.0), make_quad(2.0), make_quad(1.0)]
            .into_iter()
            .flatten()
            .collect();
        let indices = sort_fluid_quad_indices(&submitted, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!(indices, (0..18).collect::<Vec<_>>());
    }

    #[test]
    fn transparent_water_overlapping_depths_keep_farther_quad_first() {
        let quad = |depths: [f32; 4]| {
            let points = [
                [0.0, 0.0, depths[0]],
                [0.0, 1.0, depths[1]],
                [1.0, 1.0, depths[2]],
                [1.0, 0.0, depths[3]],
            ];
            [0, 1, 2, 0, 2, 3].map(|corner| beta_view::fluid::Vertex {
                position: points[corner],
                uv: [corner as f32, depths[corner]],
                color: 0,
            })
        };
        // These quads cover the same projected square and their depth ranges
        // overlap ([4, 6] and [4.3, 5.3]). Their weighted six-vertex centers are
        // at z=5 and z=4.8, so the first quad is unambiguously farther away.
        let submitted: Vec<_> = [quad([4.0, 6.0, 6.0, 4.0]), quad([4.3, 5.3, 5.3, 4.3])]
            .into_iter()
            .flatten()
            .collect();
        let indices = sort_fluid_quad_indices(&submitted, [0.0; 3]).unwrap();
        assert_eq!(indices, (0..6).chain(6..12).collect::<Vec<_>>());
        assert_eq!(
            indices
                .iter()
                .map(|&index| submitted[index as usize].position)
                .collect::<Vec<_>>(),
            submitted
                .iter()
                .map(|vertex| vertex.position)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn fluid_frame_upload_accounting_excludes_static_vertices() {
        let bytes = fluid_frame_upload_bytes(6 * 257).unwrap();
        assert_eq!(bytes.vertex, 0);
        assert_eq!(bytes.indices, 6 * 257 * std::mem::size_of::<u32>());
        assert_eq!(bytes.indices, 6 * 257 * 4);
        assert!(fluid_frame_upload_bytes(usize::MAX).is_none());
    }

    #[test]
    fn fluid_index_sort_rejects_incomplete_quad() {
        let vertex = beta_view::fluid::Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            color: 0,
        };
        assert_eq!(
            sort_fluid_quad_indices(&[vertex], [0.0; 3]),
            Err("fluid mesh vertex count is not a whole number of quads")
        );
    }

    #[test]
    fn fluid_gpu_layout_checks_byte_sizes_and_draw_count() {
        assert_eq!(super::fluid_gpu_layout(12).unwrap(), (384, 48, 12));
        assert!(super::fluid_gpu_layout(1).is_err());
        let aligned_huge = usize::MAX - usize::MAX % 6;
        assert!(super::fluid_gpu_layout(aligned_huge).is_err());
    }
}
