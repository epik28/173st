use super::*;

use std::collections::BTreeMap;

use beta_core::{chunk::BlockData, geometry::Aabb, motion::WaterMotionCell};

use crate::view::scene::{door_collision, partial_block_collision, thin_block_collision};

#[test]
fn partial_block_light_matches_native_world_query() {
    for row in include_str!("../../../../../tests/fixtures/special_light/native.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let values: Vec<u8> = row.split('\t').map(|s| s.parse().unwrap()).collect();
        let mut data = ChunkData::new();
        data.set(
            8,
            64,
            8,
            BlockData {
                id: values[0],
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
        data.set(
            9,
            64,
            8,
            BlockData {
                block_light: 10,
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
        let light = scene.render_light(8, 64, 8).unwrap();
        assert_eq!(
            light
                .block_light
                .max(light.sky_light.saturating_sub(values[1])),
            values[2],
            "{row}"
        );
    }
}

#[test]
fn portal_is_routed_to_the_separate_portal_mesh_only() {
    let scene = blocks_scene(&[(3, 10, 4, 90, 0), (4, 10, 4, 90, 0)], vec![]);
    let opaque = scene.mesh(MeshLimits::default()).unwrap();
    assert!(opaque.vertices.is_empty());
    assert_eq!(opaque.unsupported_blocks, 0);
    let portal = scene
        .portal_mesh_chunks(MeshLimits::default(), &[(0, 0)])
        .unwrap();
    // The shared face between the two portal cells is culled.
    assert_eq!(portal.visible_faces, 10);
    assert_eq!(portal.vertices.len(), 40);
    assert_eq!(portal.indices.len(), 60);
    // The X-adjacent pair is thin in Z.
    assert!(
        portal
            .vertices
            .iter()
            .all(|vertex| (4.375..=4.625).contains(&vertex.position[2]))
    );
    let elsewhere = scene
        .portal_mesh_chunks(MeshLimits::default(), &[(1, 0)])
        .unwrap();
    assert!(elsewhere.vertices.is_empty());
}

#[test]
fn water_is_routed_to_bounded_transparent_mesh_only() {
    let scene = blocks_scene(&[(3, 10, 4, 9, 0)], vec![]);
    let opaque = scene.mesh(MeshLimits::default()).unwrap();
    let fluid = scene.fluid_mesh(MeshLimits::default()).unwrap();
    assert_eq!(opaque.unsupported_blocks, 0);
    assert!(opaque.vertices.is_empty());
    assert_eq!(fluid.vertices.len(), 30);
    assert_eq!(fluid.vertices[0].position[0], 3.0);
    assert_eq!(fluid.vertices[0].position[2], 4.0);
    assert!((fluid.vertices[0].position[1] - 10.698_413).abs() < 0.000_001);
    assert!(matches!(
        scene.fluid_mesh(MeshLimits {
            max_vertices: 29,
            max_indices: 0
        }),
        Err(ViewError::MeshLimitExceeded { .. })
    ));
}

#[test]
fn bounded_water_cell_query_returns_ids_and_metadata_in_scene_coordinates() {
    let scene = blocks_scene(
        &[(3, 10, 4, 9, 6), (4, 10, 4, 8, 2), (5, 10, 4, 1, 0)],
        vec![],
    );
    let cells = scene
        .water_cells_in(Aabb::new([2.0, 9.0, 3.0], [6.0, 12.0, 5.0]))
        .unwrap();
    assert_eq!(
        cells,
        BTreeMap::from([
            ((3, 10, 4), WaterMotionCell { id: 9, metadata: 6 }),
            ((4, 10, 4), WaterMotionCell { id: 8, metadata: 2 }),
        ])
    );
    assert!(matches!(
        scene.water_cells_in(Aabb::new([0.0, 0.0, 0.0], [1.0, 33.0, 1.0])),
        Err(ViewError::InvalidColliderQuery)
    ));
}

#[test]
fn web_contact_matches_native_inset_boundaries() {
    let scene = blocks_scene(&[(0, 1, 0, 30, 0)], vec![]);
    for line in include_str!("../../../../../tests/fixtures/web_contact/native.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let edge: f64 = fields[0].parse().unwrap();
        let expected: bool = fields[1].parse().unwrap();
        let query = Aabb::new([edge - 0.25, 1.1, 0.25], [edge, 1.9, 0.75]);
        assert_eq!(scene.web_contact(query).unwrap(), expected, "edge={edge}");
    }
}

#[test]
fn staircase_scene_exposes_two_native_colliders() {
    for id in [53, 67] {
        for meta in 0..4 {
            let scene = blocks_scene(&[(0, 1, 0, id, meta)], vec![]);
            let area = Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0]);
            assert_eq!(
                scene.colliders_in(area).unwrap(),
                stairs::collision(meta, 0, 1, 0)
            );
            assert_eq!(
                scene.mesh(MeshLimits::default()).unwrap().vertices.len(),
                72
            );
        }
    }
}

#[test]
fn doors_collision_matches_native_all_states() {
    for line in include_str!("../../../../../tests/fixtures/door_collision/native.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let id: u8 = f[0].parse().unwrap();
        let meta: u8 = f[1].parse().unwrap();
        let n: Vec<f64> = f[2..].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(
            door_collision(meta, 0, 0, 0),
            Aabb::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]),
            "id={id}, meta={meta}"
        );
        let scene = blocks_scene(&[(0, 1, 0, id, meta)], vec![]);
        assert_eq!(
            scene
                .colliders_in(Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0]))
                .unwrap()
                .len(),
            1
        );
    }
}

#[test]
fn thin_block_collisions_match_native_and_are_queried() {
    for line in
        include_str!("../../../../../tests/fixtures/thin_block_collision/native.tsv").lines()
    {
        let fields: Vec<_> = line.split('\t').collect();
        let id: u8 = fields[0].parse().unwrap();
        let metadata: u8 = fields[1].parse().unwrap();
        let expected = if fields[2] == "none" {
            None
        } else {
            let n: Vec<f64> = fields[2..].iter().map(|s| s.parse().unwrap()).collect();
            Some(Aabb::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]))
        };
        assert_eq!(
            thin_block_collision(id, metadata, 0, 0, 0),
            expected,
            "id={id} metadata={metadata}"
        );
        let scene = blocks_scene(&[(0, 1, 0, id, metadata)], vec![]);
        let query = Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0]);
        let result = scene.colliders_in(query).unwrap();
        assert_eq!(
            result.len(),
            usize::from(expected.is_some()),
            "id={id} metadata={metadata}"
        );
    }
}

#[test]
fn surface_lookup_uses_native_block_id_not_collision_shape() {
    for line in include_str!("../../../../../tests/fixtures/slipperiness/native.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let id: u8 = fields[0].parse().unwrap();
        let bits = u32::from_str_radix(fields[1], 16).unwrap();
        let scene = blocks_scene(&[(0, 1, 0, id, 0)], vec![]);
        let body = Aabb::new([0.2, 2.0, 0.2], [0.8, 3.8, 0.8]);
        let expected = if bits == 0x3f7ae148 {
            beta_core::motion::Surface::Ice
        } else {
            assert_eq!(bits, 0x3f19999a);
            beta_core::motion::Surface::Stone
        };
        assert_eq!(scene.surface_below(body).unwrap(), expected, "id={id}");
    }
    // Standing on the lower half-slab samples the voxel below it in the native client.
    let scene = blocks_scene(&[(0, 1, 0, 44, 0)], vec![]);
    assert_eq!(
        scene
            .surface_below(Aabb::new([0.2, 1.5, 0.2], [0.8, 3.3, 0.8]))
            .unwrap(),
        beta_core::motion::Surface::Air
    );
}

#[test]
fn partial_collision_shapes_match_native_and_enter_scene_queries() {
    for line in
        include_str!("../../../../../tests/fixtures/partial_block_collision/native.tsv").lines()
    {
        let fields: Vec<_> = line.split('\t').collect();
        let id = fields[0].parse().unwrap();
        let x = fields[1].parse().unwrap();
        let y = fields[2].parse().unwrap();
        let z = fields[3].parse().unwrap();
        let nums: Vec<f64> = fields[4..].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(
            partial_block_collision(id, x, y, z),
            Aabb::new([nums[0], nums[1], nums[2]], [nums[3], nums[4], nums[5]])
        );
    }
    for (id, height) in [(44, 0.5), (60, 1.0), (81, 0.9375)] {
        let scene = blocks_scene(&[(0, 1, 0, id, 0)], vec![]);
        let query = Aabb::new([0.2, 1.1, 0.2], [0.8, 1.2, 0.8]);
        let result = scene.colliders_in(query).unwrap();
        assert_eq!(result.len(), 1, "block {id}");
        assert_eq!(result[0].max[1], 1.0 + height, "block {id}");
    }
}

#[test]
fn fence_collision_extends_half_block_above_voxel() {
    let scene = blocks_scene(&[(0, 1, 0, 85, 0)], vec![]);
    let upper = Aabb::new([0.2, 2.1, 0.2], [0.8, 2.4, 0.8]);
    assert_eq!(
        scene.colliders_in(upper).unwrap(),
        vec![Aabb::new([0.0, 1.0, 0.0], [1.0, 2.5, 1.0])]
    );
    let clear = Aabb::new([0.2, 2.5, 0.2], [0.8, 3.0, 0.8]);
    assert!(scene.colliders_in(clear).unwrap().is_empty());
}

#[test]
fn fancy_leaf_collision_remains_full_cube() {
    let mut scene = blocks_scene(&[(0, 1, 0, 18, 0)], vec![]);
    scene.enable_fancy_leaves();
    let unit = Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0]);
    assert_eq!(scene.colliders_in(unit).unwrap(), vec![unit]);
    // The floor block is at Y=1 and the confirmed clearance starts at Y=2,
    // so the native-style pose level is the floor itself (eye = 1 + 1.62).
    assert_eq!(scene.safe_spawn_near([0, 2, 0]).unwrap(), [0.5, 1.0, 0.5]);
    assert_eq!(
        scene
            .surface_below(Aabb::new([0.2, 2.0, 0.2], [0.8, 3.8, 0.8]))
            .unwrap(),
        beta_core::motion::Surface::Stone
    );
}

#[test]
fn collision_query_is_local_and_safe_spawn_requires_confirmed_floor() {
    let scene = one_block_scene(false);
    assert_eq!(
        scene
            .colliders_in(Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0]))
            .unwrap(),
        vec![Aabb::new([0.0, 1.0, 0.0], [1.0, 2.0, 1.0])]
    );
    assert_eq!(scene.safe_spawn_near([0, 2, 0]).unwrap(), [0.5, 1.0, 0.5]);
    assert!(
        scene
            .colliders_in(Aabb::new([0.0, 0.0, 0.0], [1.0, 33.0, 1.0]))
            .is_err()
    );
    assert!(
        Scene::new(SceneBounds::new(0, 0, 1, 1).unwrap(), vec![], vec![])
            .unwrap()
            .safe_spawn_near([0, 64, 0])
            .is_err()
    );
}

#[test]
fn safe_spawn_moves_off_a_blocked_column_and_reports_the_floor_level() {
    let mut blocks = Vec::new();
    for y in 1..128u8 {
        blocks.push((0, y, 0, 1, 0));
    }
    blocks.push((1, 1, 0, 1, 0));
    let scene = blocks_scene(&blocks, vec![mapping(1)]);
    assert_eq!(scene.safe_spawn_near([0, 2, 0]).unwrap(), [1.5, 1.0, 0.5]);
}

#[test]
fn valid_upper_i32_scene_bounds_do_not_overflow_exclusive_edges() {
    let bounds = SceneBounds::new(134_217_727, 0, 1, 1).unwrap();
    let scene = Scene::new(bounds, vec![], vec![]).unwrap();
    let max = f64::from(i32::MAX);
    assert!(
        scene
            .colliders_in(Aabb::new([max, 0.0, 0.0], [max + 1.0, 1.0, 1.0]))
            .unwrap()
            .is_empty()
    );
    assert!(scene.safe_spawn_near([i32::MAX, 64, 0]).is_err());
    assert_eq!(
        scene
            .surface_below(Aabb::new(
                [max, f64::from(i32::MIN), 0.0],
                [max + 1.0, f64::from(i32::MIN) + 1.0, 1.0]
            ))
            .unwrap(),
        beta_core::motion::Surface::Air
    );
    assert_eq!(
        scene
            .surface_below(Aabb::new(
                [0.0, -f64::MAX, 0.0],
                [1.0, -f64::MAX + 1.0, 1.0],
            ))
            .unwrap(),
        beta_core::motion::Surface::Air
    );
}
