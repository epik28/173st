use super::*;

use glam::Vec3;

use crate::view::vertex::glass_face_visible;

#[test]
fn farmland_top_uses_above_light_when_its_own_light_is_zero() {
    let mut data = ChunkData::new();
    data.set(
        8,
        64,
        8,
        BlockData {
            id: 60,
            ..Default::default()
        },
    )
    .unwrap();
    data.set(
        8,
        65,
        8,
        BlockData {
            sky_light: 15,
            ..Default::default()
        },
    )
    .unwrap();
    let scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk { x: 0, z: 0, data }],
        vec![],
    )
    .unwrap();
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    let top: Vec<_> = mesh
        .vertices
        .iter()
        .filter(|v| v.position[1] == 64.9375)
        .collect();
    assert!(top.iter().any(|v| v.sky_light == 15));
}

#[test]
fn chunk_mesh_face_uses_light_from_adjacent_chunk() {
    let mut left = ChunkData::new();
    left.set(
        15,
        64,
        4,
        beta_core::chunk::BlockData {
            id: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let mut right = ChunkData::new();
    right
        .set(
            0,
            64,
            4,
            beta_core::chunk::BlockData {
                sky_light: 14,
                ..Default::default()
            },
        )
        .unwrap();
    let scene = Scene::new(
        SceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![
            SceneChunk {
                x: 0,
                z: 0,
                data: left,
            },
            SceneChunk {
                x: 1,
                z: 0,
                data: right,
            },
        ],
        vec![mapping(1)],
    )
    .unwrap();
    let mesh = scene
        .mesh_chunks_with_tint_and_emission(
            MeshLimits::default(),
            &[(0, 0)],
            |_, _, _, _| 0xffffff,
            |_| 0,
        )
        .unwrap();
    let east_face = &mesh.vertices[20..24];
    assert!(
        east_face
            .iter()
            .all(|v| v.sky_light == 14 && v.position[0] == 16.0)
    );
}

#[test]
fn mesh_emits_six_outward_faces_with_native_shade_uv_and_light() {
    let mut data = ChunkData::new();
    data.set(
        0,
        1,
        0,
        beta_core::chunk::BlockData {
            id: 1,
            metadata: 0,
            block_light: 3,
            sky_light: 14,
        },
    )
    .unwrap();
    for (coord, block_light, sky_light) in [
        ((0, 0, 0), 4, 10),
        ((0, 2, 0), 5, 11),
        ((0, 1, 1), 6, 12),
        ((1, 1, 0), 7, 13),
    ] {
        data.set(
            coord.0,
            coord.1,
            coord.2,
            beta_core::chunk::BlockData {
                block_light,
                sky_light,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk { x: 0, z: 0, data }],
        vec![mapping(1)],
    )
    .unwrap();
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.visible_faces, 6);
    assert_eq!(mesh.vertices.len(), 24);
    assert_eq!(mesh.indices.len(), 36);
    let positions = [
        [
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
        ],
        [
            [1.0, 2.0, 1.0],
            [1.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 1.0],
        ],
        [
            [0.0, 2.0, 0.0],
            [1.0, 2.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        [
            [0.0, 2.0, 1.0],
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 2.0, 1.0],
        ],
        [
            [0.0, 2.0, 1.0],
            [0.0, 2.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
        ],
        [
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [1.0, 2.0, 0.0],
            [1.0, 2.0, 1.0],
        ],
    ];
    let u0 = 16.0 / 256.0;
    let u1 = (16.0 + 15.99) / 256.0;
    let v0 = 0.0;
    let v1 = 15.99 / 256.0;
    let uvs = [
        [[u0, v1], [u0, v0], [u1, v0], [u1, v1]],
        [[u1, v1], [u1, v0], [u0, v0], [u0, v1]],
        [[u1, v0], [u0, v0], [u0, v1], [u1, v1]],
        [[u0, v0], [u0, v1], [u1, v1], [u1, v0]],
        [[u1, v0], [u0, v0], [u0, v1], [u1, v1]],
        [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
    ];
    let lights = [(4, 10), (5, 11), (0, 0), (6, 12), (0, 0), (7, 13)];
    for face in 0..6 {
        let vertices = &mesh.vertices[usize::from(face) * 4..usize::from(face) * 4 + 4];
        for corner in 0..4 {
            assert_eq!(
                vertices[corner].position,
                positions[usize::from(face)][corner]
            );
            assert_eq!(vertices[corner].uv, uvs[usize::from(face)][corner]);
            assert_eq!(vertices[corner].block_light, lights[usize::from(face)].0);
            assert_eq!(vertices[corner].sky_light, lights[usize::from(face)].1);
            assert_eq!(vertices[corner].shade, face_shade(face).unwrap());
        }
        let a = Vec3::from_array(vertices[0].position);
        let b = Vec3::from_array(vertices[1].position);
        let c = Vec3::from_array(vertices[2].position);
        let (dx, dy, dz) = face_delta(face).unwrap();
        let normal = (b - a).cross(c - a);
        assert!(
            normal.dot(Vec3::new(dx as f32, dy as f32, dz as f32)) > 0.0,
            "face {face} winding"
        );
    }
}

#[test]
fn selected_chunk_mesh_keeps_neighbor_occlusion_and_chunk_replace_updates_data() {
    let mut west = ChunkData::new();
    west.set(
        15,
        10,
        4,
        beta_core::chunk::BlockData {
            id: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let mut east = ChunkData::new();
    east.set(
        0,
        10,
        4,
        beta_core::chunk::BlockData {
            id: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let bounds = SceneBounds::new(0, 0, 2, 1).unwrap();
    let mut scene = Scene::new(
        bounds,
        vec![
            SceneChunk {
                x: 0,
                z: 0,
                data: west,
            },
            SceneChunk {
                x: 1,
                z: 0,
                data: east.clone(),
            },
        ],
        vec![mapping(1)],
    )
    .unwrap();
    let full = scene.mesh(MeshLimits::default()).unwrap();
    let selected = scene
        .mesh_chunks_with_tint_and_emission(
            MeshLimits::default(),
            &[(0, 0)],
            |_, _, _, _| 0x00ff_ffff,
            beta_core::light::emission_level,
        )
        .unwrap();
    assert_eq!(full.visible_faces, 10);
    assert_eq!(selected.visible_faces, 5);
    assert_eq!(selected.vertices.len(), 20);

    east.set(0, 10, 4, beta_core::chunk::BlockData::default())
        .unwrap();
    scene
        .replace_chunk(SceneChunk {
            x: 1,
            z: 0,
            data: east,
        })
        .unwrap();
    let updated = scene
        .mesh_chunks_with_tint_and_emission(
            MeshLimits::default(),
            &[(0, 0)],
            |_, _, _, _| 0x00ff_ffff,
            beta_core::light::emission_level,
        )
        .unwrap();
    assert_eq!(updated.visible_faces, 6);
    assert_eq!(updated.vertices.len(), 24);
}

#[test]
fn section_mesh_preserves_cross_section_and_cross_chunk_occlusion() {
    let mut west = ChunkData::new();
    let mut east = ChunkData::new();
    for y in [15, 16] {
        west.set(
            15,
            y,
            4,
            beta_core::chunk::BlockData {
                id: 1,
                sky_light: 12,
                ..Default::default()
            },
        )
        .unwrap();
        east.set(
            0,
            y,
            4,
            beta_core::chunk::BlockData {
                id: 1,
                sky_light: 9,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let scene = Scene::new(
        SceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![
            SceneChunk {
                x: 0,
                z: 0,
                data: west,
            },
            SceneChunk {
                x: 1,
                z: 0,
                data: east,
            },
        ],
        vec![mapping(1)],
    )
    .unwrap();
    let tint = |_, _, _, _| 0x00ff_ffff;
    let emission = |_| 0;
    let selected = scene
        .mesh_chunks_with_tint_and_emission(MeshLimits::default(), &[(0, 0)], tint, emission)
        .unwrap();
    assert_eq!(selected.visible_faces, 8);
    assert_eq!(selected.vertices.len(), 32);

    for section_y in 0..=1 {
        let section = scene
            .mesh_section_with_tint_and_emission(
                MeshLimits::default(),
                (0, 0),
                section_y,
                tint,
                emission,
            )
            .unwrap();
        let start = usize::from(section_y) * 16;
        assert_eq!(section.visible_faces, 4);
        assert_eq!(section.vertices, selected.vertices[start..start + 16]);
        let expected_indices: Vec<_> = selected.indices[start / 4 * 6..(start + 16) / 4 * 6]
            .iter()
            .map(|index| index - start as u32)
            .collect();
        assert_eq!(section.indices, expected_indices);
        assert!(section.vertices.iter().all(|vertex| {
            vertex.position[1] >= f32::from(section_y * 16)
                && vertex.position[1] <= f32::from(section_y * 16 + 16)
        }));
    }

    // The neighbor blocks in the east chunk hide the west blocks' east faces,
    // while the blocks in the adjacent Y section hide their top/bottom faces.
    assert!(
        selected.vertices[..16]
            .iter()
            .all(|vertex| vertex.position[0] <= 16.0)
    );
    assert!(selected.vertices[..16].chunks_exact(4).all(|face| {
        let a = Vec3::from_array(face[0].position);
        let b = Vec3::from_array(face[1].position);
        let c = Vec3::from_array(face[2].position);
        (b - a).cross(c - a).x <= 0.0
    }));
    assert!(matches!(
        scene
            .mesh_section_with_tint_and_emission(MeshLimits::default(), (0, 0), 8, tint, emission,),
        Err(ViewError::InvalidMeshSection(8))
    ));

    let mut top_data = ChunkData::new();
    top_data
        .set(
            2,
            127,
            3,
            beta_core::chunk::BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
    let top_scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk {
            x: 0,
            z: 0,
            data: top_data,
        }],
        vec![mapping(1)],
    )
    .unwrap();
    let full_top = top_scene.mesh(MeshLimits::default()).unwrap();
    let section_top = top_scene
        .mesh_section_with_tint_and_emission(MeshLimits::default(), (0, 0), 7, tint, emission)
        .unwrap();
    assert_eq!(section_top.vertices, full_top.vertices);
    assert_eq!(section_top.indices, full_top.indices);
    assert_eq!(section_top.visible_faces, full_top.visible_faces);
}

#[test]
fn section_mesh_multiset_matches_mixed_multi_chunk_meshes() {
    type VertexKey = ([u32; 3], [u32; 2], u8, u8, u8, u32, [u32; 3], bool);
    let vertex_key = |vertex: Vertex| -> VertexKey {
        (
            vertex.position.map(f32::to_bits),
            vertex.uv.map(f32::to_bits),
            vertex.block_light,
            vertex.sky_light,
            vertex.minimum_light,
            vertex.shade.to_bits(),
            vertex.tint.map(f32::to_bits),
            vertex.tint_after_light,
        )
    };
    let triangle_multiset = |mesh: &Mesh| {
        let mut triangles = Vec::with_capacity(mesh.indices.len() / 3);
        for triangle in mesh.indices.chunks_exact(3) {
            let mut key = [
                vertex_key(mesh.vertices[triangle[0] as usize]),
                vertex_key(mesh.vertices[triangle[1] as usize]),
                vertex_key(mesh.vertices[triangle[2] as usize]),
            ];
            key.sort_unstable();
            triangles.push(key);
        }
        triangles.sort_unstable();
        triangles
    };

    let mut chunks = Vec::new();
    // Four chunks, four corner columns per chunk, and a deterministic mixture of
    // full cubes, transparent cubes, partial blocks, plants, and attached blocks.
    // Populate every vertical section and both sides of the 16-block section edges.
    for chunk_z in 0..2_i32 {
        for chunk_x in 0..2_i32 {
            let mut data = ChunkData::new();
            for &local_x in &[0_u8, 1, 14, 15] {
                for &local_z in &[0_u8, 1, 14, 15] {
                    for y in 0..128_u8 {
                        let world_x = chunk_x * 16 + i32::from(local_x);
                        let world_z = chunk_z * 16 + i32::from(local_z);
                        let selector =
                            (world_x * 13 + world_z * 7 + i32::from(y) * 3).rem_euclid(17);
                        if selector >= 7 {
                            continue;
                        }
                        let (id, metadata) = match selector {
                            0 => (1, 0),
                            1 => (2, 0),
                            2 => (20, 0),
                            3 => (53, 0),
                            4 => (44, 0),
                            5 => (65, 2),
                            _ => (50, 5),
                        };
                        data.set(
                            local_x,
                            y,
                            local_z,
                            beta_core::chunk::BlockData {
                                id,
                                metadata,
                                block_light: ((world_x + world_z + i32::from(y)) & 15) as u8,
                                sky_light: ((world_x * 3 + world_z + i32::from(y)) & 15) as u8,
                            },
                        )
                        .unwrap();
                    }
                }
            }
            chunks.push(SceneChunk {
                x: chunk_x,
                z: chunk_z,
                data,
            });
        }
    }
    let scene = Scene::new(
        SceneBounds::new(0, 0, 2, 2).unwrap(),
        chunks,
        vec![mapping(1), mapping(2)],
    )
    .unwrap();
    let tint = |id, metadata, x, z| {
        0xff00_0000 | (u32::from(id) << 16) | (u32::from(metadata) << 8) | ((x ^ z) as u8 as u32)
    };
    let emission = |id| id % 16;
    let limits = MeshLimits::default();
    let chunk_coords = [(0, 0), (1, 0), (0, 1), (1, 1)];

    for chunk in chunk_coords {
        let full = scene
            .mesh_chunks_with_tint_and_emission(limits, &[chunk], tint, emission)
            .unwrap();
        let expected = triangle_multiset(&full);
        let mut section_triangles = Vec::new();
        let mut section_faces = 0;
        for section_y in 0..8 {
            let section = scene
                .mesh_section_with_tint_and_emission(limits, chunk, section_y, tint, emission)
                .unwrap();
            assert_eq!(section.indices.len() % 3, 0);
            section_faces += section.visible_faces;
            section_triangles.extend(triangle_multiset(&section));
        }
        section_triangles.sort_unstable();
        assert_eq!(
            section_faces, full.visible_faces,
            "face count differs for chunk {chunk:?}"
        );
        assert_eq!(
            section_triangles, expected,
            "section triangles differ from full chunk mesh for {chunk:?}"
        );
    }
}

#[test]
fn adjacent_confirmed_cubes_cull_shared_face_and_missing_neighbors_are_air() {
    let mesh = one_block_scene(true).mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.visible_faces, 10);
}

#[test]
fn glass_mesh_matches_native_vertices_and_visibility() {
    let scene = blocks_scene(&[(0, 1, 0, 20, 0)], vec![]);
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.unsupported_blocks, 0);
    assert_eq!(mesh.visible_faces, 6);
    let mut count = 0;
    for line in include_str!("../../../../../tests/fixtures/glass_render/native.tsv")
        .lines()
        .filter(|l| l.starts_with("vertex\t20\t"))
    {
        let row: Vec<_> = line.split('\t').collect();
        let index: usize = row[3].parse().unwrap();
        let bits: Vec<_> = row[4..9]
            .iter()
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        let vertex = mesh.vertices[mesh.indices[index] as usize];
        assert_eq!(
            [
                vertex.position[0].to_bits(),
                (vertex.position[1] - 1.0).to_bits(),
                vertex.position[2].to_bits()
            ],
            [bits[0], bits[1], bits[2]]
        ); // native reference is at y=0
        assert_eq!(vertex.uv.map(f32::to_bits), [bits[3], bits[4]]);
        count += 1;
    }
    assert_eq!(count, 16 * 36);
    for line in include_str!("../../../../../tests/fixtures/glass_render/visibility.tsv").lines() {
        let row: Vec<_> = line.split('\t').collect();
        let neighbor: u8 = row[0].parse().unwrap();
        assert_eq!(
            glass_face_visible(neighbor, neighbor == 1),
            row[2] == "1",
            "neighbor={neighbor} face={}",
            row[1]
        );
    }
}

#[test]
fn tall_grass_scene_uses_native_biome_sample_and_white_shrub() {
    let scene = blocks_scene(&[(0, 1, 0, 31, 0), (1, 1, 0, 31, 1)], vec![]);
    let mut sampled = Vec::new();
    let mesh = scene
        .mesh_with_tint(MeshLimits::default(), |id, meta, x, z| {
            sampled.push((id, meta, x, z));
            0x0076923d
        })
        .unwrap();
    let (x, z) = tall_grass_biome_coords(1, 1, 0);
    assert_eq!(sampled, vec![(31, 1, x, z)]);
    assert_eq!(mesh.unsupported_blocks, 0);
    assert_eq!(mesh.vertices.len(), 48);
    assert!(mesh.vertices[..24].iter().all(|v| v.tint == [1.0; 3]));
    assert!(
        mesh.vertices[24..]
            .iter()
            .all(|v| v.tint == color_tint(0x0076923d))
    );
}

#[test]
fn fancy_leaf_tiles_tint_and_occlusion_match_native_fixture() {
    let leaf = blocks_scene(&[(0, 1, 0, 18, 1)], vec![]);
    assert_eq!(
        leaf.mesh(MeshLimits::default()).unwrap().unsupported_blocks,
        1
    );

    let mut leaf = leaf;
    leaf.enable_fancy_leaves();
    let color = 0x0012_3456;
    let mesh = leaf
        .mesh_with_tint(MeshLimits::default(), |id, meta, x, z| {
            assert_eq!((id, meta, x, z), (18, 1, 0, 0));
            color
        })
        .unwrap();
    assert_eq!(mesh.visible_faces, 6);
    assert!(mesh.vertices.iter().all(|v| v.tint == color_tint(color)));
    let tile132_u0 = (132 % 16) as f32 * TILE_SIZE / ATLAS_SIZE;
    assert_eq!(mesh.vertices[0].uv[0], tile132_u0);

    let mut two_leaves = blocks_scene(&[(0, 1, 0, 18, 1), (1, 1, 0, 18, 0)], vec![]);
    two_leaves.enable_fancy_leaves();
    let mesh = two_leaves.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.visible_faces, 12, "fancy leaves retain shared faces");

    let mut leaf_and_stone = blocks_scene(&[(0, 1, 0, 18, 1), (1, 1, 0, 1, 0)], vec![mapping(1)]);
    leaf_and_stone.enable_fancy_leaves();
    assert_eq!(
        leaf_and_stone
            .mesh(MeshLimits::default())
            .unwrap()
            .visible_faces,
        11,
        "opaque stone faces are retained against nonopaque fancy leaves"
    );

    let stale_opaque_leaf_mapping = BlockMapping {
        key: BlockStateKey {
            id: 18,
            metadata: 0,
            above_id: None,
        },
        ..mapping(18)
    };
    let mut two_leaves = blocks_scene(
        &[(0, 1, 0, 18, 0), (1, 1, 0, 18, 0)],
        vec![stale_opaque_leaf_mapping],
    );
    two_leaves.enable_fancy_leaves();
    assert_eq!(
        two_leaves
            .mesh(MeshLimits::default())
            .unwrap()
            .visible_faces,
        12,
        "fancy mode must override a stale opaque mapping for leaves"
    );
}

#[test]
fn fancy_leaf_tile_selection_matches_native_metadata_fixture() {
    for metadata in 0_u8..=15 {
        let scene = blocks_scene(&[(0, 1, 0, 18, metadata)], vec![]);
        let mut scene = scene;
        scene.enable_fancy_leaves();
        let mesh = scene.mesh(MeshLimits::default()).unwrap();
        assert_eq!(mesh.visible_faces, 6);
        for face in 0_u8..6 {
            let row = include_str!("../../../../../tests/fixtures/leaf/native.tsv")
                .lines()
                .find(|line| {
                    let fields: Vec<_> = line.split('\t').collect();
                    fields.len() == 6
                        && fields[0] == "leaf"
                        && fields[1] == "1"
                        && fields[2].parse::<u8>().ok() == Some(metadata)
                        && fields[3].parse::<u8>().ok() == Some(face)
                        && fields[4] == "0"
                })
                .expect("native fixture has every fancy metadata/face case");
            let native_tile = row.split('\t').nth(5).unwrap().parse::<u16>().unwrap();
            let u0 = (native_tile % 16) as f32 * TILE_SIZE / ATLAS_SIZE;
            let v0 = (native_tile / 16) as f32 * TILE_SIZE / ATLAS_SIZE;
            let u1 = u0 + (TILE_SIZE - TILE_INSET) / ATLAS_SIZE;
            let v1 = v0 + (TILE_SIZE - TILE_INSET) / ATLAS_SIZE;
            let vertices = &mesh.vertices[usize::from(face) * 4..usize::from(face) * 4 + 4];
            assert!(
                vertices.iter().all(|vertex| {
                    vertex.uv[0] >= u0 - 1.0e-6
                        && vertex.uv[0] <= u1 + 1.0e-6
                        && vertex.uv[1] >= v0 - 1.0e-6
                        && vertex.uv[1] <= v1 + 1.0e-6
                }),
                "metadata {metadata} face {face}: expected native tile {native_tile}"
            );
        }
    }
}

#[test]
fn grass_palette_tints_top_and_native_side_overlays_only() {
    let mut grass_mapping = mapping(2);
    grass_mapping.tiles = [2, 0, 3, 3, 3, 3];
    let scene = blocks_scene(&[(0, 1, 0, 2, 0)], vec![grass_mapping]);
    let legacy_mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(legacy_mesh.visible_faces, 6);
    assert!(legacy_mesh.vertices.iter().all(|v| v.tint == [1.0; 3]));
    assert!(legacy_mesh.vertices.iter().all(|v| !v.tint_after_light));
    let color = 0x00a1_b2c3;
    let mesh = scene
        .mesh_with_tint(MeshLimits::default(), |id, meta, x, z| {
            assert_eq!((id, meta, x, z), (2, 0, 0, 0));
            color
        })
        .unwrap();
    assert_eq!(mesh.visible_faces, 10);
    assert_eq!(mesh.vertices.len(), 40);
    assert!(
        mesh.vertices[0..8]
            .iter()
            .all(|vertex| !vertex.tint_after_light)
    );
    for side in 2_usize..6 {
        let base = side * 8 - 8;
        assert!(
            mesh.vertices[base..base + 4]
                .iter()
                .all(|vertex| !vertex.tint_after_light)
        );
        assert!(
            mesh.vertices[base + 4..base + 8]
                .iter()
                .all(|vertex| vertex.tint_after_light)
        );
    }
    assert_eq!(
        &mesh.vertices[0..4]
            .iter()
            .map(|v| v.tint)
            .collect::<Vec<_>>(),
        &vec![[1.0; 3]; 4]
    );
    assert!(
        mesh.vertices[4..8]
            .iter()
            .all(|v| v.tint == color_tint(color))
    );
    for side in 2_u8..6 {
        let base = (usize::from(side) + usize::from(side - 2)) * 4;
        assert!(
            mesh.vertices[base..base + 4]
                .iter()
                .all(|v| v.tint == [1.0; 3])
        );
        let overlay = base + 4;
        assert!(
            mesh.vertices[overlay..overlay + 4]
                .iter()
                .all(|v| v.tint == color_tint(color))
        );
        assert_eq!(
            mesh.vertices[base..base + 4]
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>(),
            mesh.vertices[overlay..overlay + 4]
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>()
        );
        let overlay_u0 = (38 % 16) as f32 * TILE_SIZE / ATLAS_SIZE;
        assert!(
            mesh.vertices[overlay..overlay + 4]
                .iter()
                .all(|v| v.uv[0] >= overlay_u0)
        );
    }
    assert!(
        scene
            .mesh_with_tint(
                MeshLimits {
                    max_vertices: 39,
                    max_indices: 100
                },
                |_, _, _, _| color,
            )
            .is_err()
    );
}

#[test]
fn emission_minimum_is_source_block_value_on_base_and_overlay_vertices() {
    let mut grass_mapping = mapping(2);
    grass_mapping.tiles = [2, 0, 3, 3, 3, 3];
    let scene = blocks_scene(&[(0, 1, 0, 2, 0)], vec![grass_mapping]);
    let legacy = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(legacy.visible_faces, 6);
    assert!(
        legacy
            .vertices
            .iter()
            .all(|vertex| vertex.minimum_light == 0)
    );

    let tinted = scene
        .mesh_with_tint(MeshLimits::default(), |_, _, _, _| 0x00aabbcc)
        .unwrap();
    assert!(
        tinted
            .vertices
            .iter()
            .all(|vertex| vertex.minimum_light == 0)
    );

    let mut seen = Vec::new();
    let emitted = scene
        .mesh_with_tint_and_emission(
            MeshLimits::default(),
            |_, _, _, _| 0x00aabbcc,
            |id| {
                seen.push(id);
                7
            },
        )
        .unwrap();
    assert_eq!(emitted.visible_faces, 10);
    assert_eq!(seen, vec![2]);
    assert!(
        emitted
            .vertices
            .iter()
            .all(|vertex| vertex.minimum_light == 7)
    );
    assert!(
        emitted
            .vertices
            .iter()
            .any(|vertex| vertex.uv[0] >= (38 % 16) as f32 * TILE_SIZE / ATLAS_SIZE)
    );
}

#[test]
fn scene_sends_lava_to_depth_writing_opaque_pass_and_water_to_translucent() {
    let scene = blocks_scene(&[(0, 64, 0, 10, 0), (2, 64, 0, 9, 0)], vec![]);
    let solid = scene.mesh(MeshLimits::default()).unwrap();
    let fluid = scene.fluid_mesh(MeshLimits::default()).unwrap();
    // Lava keeps its accepted depth-writing opaque path: only lava is in the
    // solid mesh, with the lava UV window and the source emission minimum.
    assert!(!solid.vertices.is_empty());
    assert!(
        solid
            .vertices
            .iter()
            .all(|v| v.uv[1] >= 0.875 && v.minimum_light == 15)
    );
    // The fluid pass now routes both families through `fluid::mesh`, so it
    // carries water (translucent) and the same lava geometry as well.
    assert!(fluid.vertices.iter().any(|v| v.uv[1] < 0.875));
    assert!(fluid.vertices.iter().any(|v| v.uv[1] >= 0.875));
    assert_eq!(solid.unsupported_blocks, 0);
}

#[test]
fn world_aware_mapping_uses_exact_above_block_context() {
    let mut data = ChunkData::new();
    data.set(
        0,
        1,
        0,
        beta_core::chunk::BlockData {
            id: 2,
            metadata: 0,
            ..Default::default()
        },
    )
    .unwrap();
    data.set(
        0,
        2,
        0,
        beta_core::chunk::BlockData {
            id: 8,
            metadata: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let mut grass = mapping(2);
    grass.key.above_id = Some(8);
    grass.tiles = [2, 0, 68, 68, 68, 68];
    let scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk { x: 0, z: 0, data }],
        vec![grass.clone()],
    )
    .unwrap();
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.visible_faces, 6);
    assert_eq!(mesh.unsupported_blocks, 0);
    assert_eq!(
        mesh.vertices[8].uv[0],
        ((68 % 16) as f32 * 16.0 + TILE_SIZE - TILE_INSET) / ATLAS_SIZE
    );
}

#[test]
fn unsupported_states_are_reported_and_mesh_limits_are_hard() {
    let mut data = ChunkData::new();
    data.set(
        0,
        0,
        0,
        beta_core::chunk::BlockData {
            id: 7,
            metadata: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk { x: 0, z: 0, data }],
        vec![],
    )
    .unwrap();
    assert_eq!(
        scene
            .mesh(MeshLimits::default())
            .unwrap()
            .unsupported_blocks,
        1
    );
    assert!(matches!(
        one_block_scene(false).mesh(MeshLimits {
            max_vertices: 3,
            max_indices: 3
        }),
        Err(ViewError::MeshLimitExceeded { .. })
    ));
}
