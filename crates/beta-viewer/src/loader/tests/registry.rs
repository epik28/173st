use beta_core::chunk::BlockData;
use beta_view::{BlockStateKey, MeshLimits, Scene, SceneBounds, SceneChunk};

use crate::loader::registry::{
    Neighbor, State, mapping_for_state, mapping_registry, native_registry, observed_rows,
    visibility,
};

#[test]
fn native_registry_has_unique_states_and_complete_neighbor_schema() {
    let (states, neighbors) = native_registry();
    assert_eq!(states.len(), 50);
    assert_eq!(neighbors.len(), 1619);
    assert_eq!(
        mapping_for_state(State {
            id: 2,
            meta: 0,
            above: 17
        })
        .unwrap()
        .tiles,
        [2, 0, 3, 3, 3, 3]
    );
    assert_eq!(
        visibility(Neighbor {
            id: 2,
            meta: 0,
            face: 2,
            other: 0,
            other_meta: 0
        })
        .unwrap(),
        1
    );
    assert_eq!(
        visibility(Neighbor {
            id: 3,
            meta: 0,
            face: 2,
            other: 9,
            other_meta: 6,
        })
        .unwrap(),
        1
    );
    assert_eq!(
        visibility(Neighbor {
            id: 9,
            meta: 6,
            face: 3,
            other: 3,
            other_meta: 0,
        })
        .unwrap(),
        0
    );
    assert!(
        visibility(Neighbor {
            id: 255,
            meta: 0,
            face: 0,
            other: 0,
            other_meta: 0
        })
        .is_err()
    );
}

#[test]
fn viewer_extra_cubes_cull_shared_faces_without_expanding_strict_registry() {
    let mappings = mapping_registry();
    let fixture = include_str!("../../../../../tests/fixtures/view/block-cubes-meta0.tsv");
    let rows: Vec<_> = fixture
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(rows.len(), 14);
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 9);
        let id = fields[0].parse::<u8>().unwrap();
        let key = BlockStateKey {
            id,
            metadata: 0,
            above_id: None,
        };
        let mapping = mappings.iter().find(|mapping| mapping.key == key).unwrap();
        assert!(mapping.is_renderable_cube());
        assert_eq!(mapping.render_type.to_string(), fields[1]);
        assert_eq!(u8::from(mapping.opaque).to_string(), fields[2]);
        assert_eq!(fields[3], "0.0,0.0,0.0,1.0,1.0,1.0");
        assert_eq!(
            mapping.tiles.map(|tile| tile.to_string()).join(","),
            fields[4]
        );
        assert_eq!(fields[5], "111111");
        assert_eq!(fields[6], "000000");
        assert_eq!(fields[7], "000000");
        assert_eq!(fields[8], vec!["000000"; 14].join(","));
        assert!(
            mapping_for_state(State {
                id,
                meta: 0,
                above: -1
            })
            .is_none()
        );
        let mut data = beta_core::chunk::ChunkData::new();
        for (x, block_id) in [(1, 1), (2, id)] {
            data.set(
                x,
                1,
                1,
                BlockData {
                    id: block_id,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let scene = Scene::new(
            SceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![SceneChunk { x: 0, z: 0, data }],
            mappings.clone(),
        )
        .unwrap();
        let mesh = scene.mesh(MeshLimits::default()).unwrap();
        assert_eq!(mesh.unsupported_blocks, 0);
        assert_eq!(mesh.visible_faces, 10, "stone adjacent to {id}");
    }
}

#[test]
fn placing_stone_above_grass_preserves_mesh_and_collision() {
    let mappings = mapping_registry();
    let mut data = beta_core::chunk::ChunkData::new();
    data.set(
        1,
        1,
        1,
        BlockData {
            id: 2,
            ..Default::default()
        },
    )
    .unwrap();
    let mut scene = Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk {
            x: 0,
            z: 0,
            data: data.clone(),
        }],
        mappings.clone(),
    )
    .unwrap();
    let grass_volume = beta_core::geometry::Aabb::new([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]);
    assert_eq!(
        scene.colliders_in(grass_volume).unwrap(),
        vec![grass_volume]
    );
    data.set(
        1,
        2,
        1,
        BlockData {
            id: 1,
            ..Default::default()
        },
    )
    .unwrap();
    scene
        .replace_chunk(SceneChunk { x: 0, z: 0, data })
        .unwrap();
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.unsupported_blocks, 0);
    assert_eq!(mesh.visible_faces, 10);
    assert_eq!(
        scene.colliders_in(grass_volume).unwrap(),
        vec![grass_volume]
    );
    let default = mappings
        .iter()
        .find(|m| m.key.id == 2 && m.key.above_id.is_none())
        .unwrap();
    assert_eq!(default.tiles, [2, 0, 3, 3, 3, 3]);
    for above in [78, 80] {
        let snow = mappings
            .iter()
            .find(|m| m.key.id == 2 && m.key.above_id == Some(above))
            .unwrap();
        assert_eq!(snow.tiles, [2, 0, 68, 68, 68, 68]);
    }
}

#[test]
fn metadata_cubes_match_native_fixture_for_every_state() {
    let mappings = mapping_registry();
    let fixture = include_str!("../../../../../tests/fixtures/view/block-metadata-cubes.tsv");
    let rows: Vec<_> = fixture
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(rows.len(), 32);
    for row in rows {
        let f: Vec<_> = row.split('\t').collect();
        assert_eq!(f.len(), 9);
        let key = BlockStateKey {
            id: f[0].parse().unwrap(),
            metadata: f[1].parse().unwrap(),
            above_id: None,
        };
        let found: Vec<_> = mappings
            .iter()
            .filter(|mapping| mapping.key == key)
            .collect();
        assert_eq!(found.len(), 1, "{key:?}");
        let mapping = found[0];
        assert!(mapping.is_renderable_cube());
        assert_eq!(mapping.render_type.to_string(), f[2]);
        assert_eq!(u8::from(mapping.opaque).to_string(), f[3]);
        assert_eq!(f[4], "0.0,0.0,0.0,1.0,1.0,1.0");
        assert_eq!(mapping.tiles.map(|tile| tile.to_string()).join(","), f[5]);
        assert_eq!(&f[6..], &["111111", "000000", "000000"]);
    }
}

#[test]
fn scene_observation_is_deterministic_and_keeps_grass_context() {
    let mut data = beta_core::chunk::ChunkData::new();
    data.set(
        1,
        1,
        1,
        BlockData {
            id: 2,
            metadata: 0,
            ..Default::default()
        },
    )
    .unwrap();
    data.set(
        1,
        2,
        1,
        BlockData {
            id: 17,
            metadata: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let mut chunks = Vec::new();
    for z in -2..=2 {
        for x in -2..=2 {
            chunks.push(SceneChunk {
                x,
                z,
                data: if x == 0 && z == 0 {
                    data.clone()
                } else {
                    beta_core::chunk::ChunkData::new()
                },
            });
        }
    }
    let first = observed_rows(&chunks, -2, -2).unwrap();
    let second = observed_rows(&chunks, -2, -2).unwrap();
    assert_eq!(first, second);
    assert!(first.0.contains(&State {
        id: 2,
        meta: 0,
        above: 17
    }));
    assert_eq!(
        visibility(Neighbor {
            id: 2,
            meta: 0,
            face: 2,
            other: 0,
            other_meta: 0
        })
        .unwrap(),
        1
    );
}
