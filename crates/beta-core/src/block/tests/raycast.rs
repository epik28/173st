use super::*;
use crate::chunk::{BlockData, split_block_coord};
use crate::geometry::Aabb;

#[test]
fn cactus_ray_and_neighbor_break_match_native() {
    let rays = [
        ([-1.0, 0.75, 0.25], [2.0, 0.75, 0.25]),
        ([-1.0, 0.25, 0.25], [2.0, 0.25, 0.25]),
        ([0.25, 2.0, 0.25], [0.25, -1.0, 0.25]),
        ([0.75, 0.75, -1.0], [0.75, 0.75, 2.0]),
        ([0.5, 0.5, 0.5], [2.0, 0.5, 0.5]),
    ];
    for line in include_str!("../../../../../tests/fixtures/cactus_ray/native.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let meta: u8 = f[1].parse().unwrap();
        let ray: usize = f[2].parse().unwrap();
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(0, 0, 0, 81, meta)]),
            }],
        );
        let (a, b) = rays[ray];
        let hit = world
            .raycast_segment_with_shapes(
                Vec3::new(a[0], a[1], a[2]),
                Vec3::new(b[0], b[1], b[2]),
                false,
                &|id, _| {
                    if id == 81 {
                        RayShape::Cactus
                    } else {
                        RayShape::Unsupported
                    }
                },
            )
            .unwrap();
        let RayResult::Hit(hit) = hit else {
            panic!("expected hit: {line}")
        };
        assert_eq!(hit.face, f[3].parse().unwrap());
        let p: Vec<f64> = f[4..7].iter().map(|x| x.parse().unwrap()).collect();
        assert_eq!(
            [hit.position.x, hit.position.y, hit.position.z],
            [p[0], p[1], p[2]]
        );
    }
    for line in include_str!("../../../../../tests/fixtures/cactus_break/native.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let height: u8 = f[0].parse().unwrap();
        let target: u8 = f[1].parse().unwrap();
        let mut data = ChunkData::new();
        for y in 1..=height {
            data.set(
                0,
                y,
                0,
                BlockData {
                    id: 81,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 0,
            y: i32::from(target),
            z: 0,
            face: 0,
            position: Vec3::new(0., 0., 0.),
            kind: BlockHitKind::Cactus,
            id: 81,
            metadata: 0,
        };
        world.break_block(hit, &|_, _| false).unwrap();
        for y in 1..=3 {
            assert_eq!(
                world.block(0, y, 0).unwrap().unwrap().id,
                f[(y + 1) as usize].parse().unwrap(),
                "{line}"
            );
        }
    }
}

#[test]
fn stairs_native_ray_and_break_use_full_selection_cube() {
    let rays = [
        ([-1.0, 0.75, 0.25], [2.0, 0.75, 0.25]),
        ([-1.0, 0.25, 0.25], [2.0, 0.25, 0.25]),
        ([0.25, 2.0, 0.25], [0.25, -1.0, 0.25]),
        ([0.75, 0.75, -1.0], [0.75, 0.75, 2.0]),
        ([0.5, 0.5, 0.5], [2.0, 0.5, 0.5]),
    ];
    for line in include_str!("../../../../../tests/fixtures/stairs_ray/native.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let id: u8 = f[0].parse().unwrap();
        let meta: u8 = f[1].parse().unwrap();
        let ray: usize = f[2].parse().unwrap();
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(0, 0, 0, id, meta)]),
            }],
        );
        let (a, b) = rays[ray];
        let (a, b) = (Vec3::new(a[0], a[1], a[2]), Vec3::new(b[0], b[1], b[2]));
        let hit = world
            .raycast_segment_with_shapes(a, b, false, &|id, m| {
                if matches!(id, 53 | 67) && m < 4 {
                    RayShape::Stairs
                } else {
                    RayShape::Unsupported
                }
            })
            .unwrap();
        let RayResult::Hit(hit) = hit else {
            panic!("expected stair hit for {line}")
        };
        assert_eq!(hit.face, f[3].parse().unwrap(), "{line}");
        let p: Vec<f64> = f[4..7].iter().map(|x| x.parse().unwrap()).collect();
        assert_eq!(
            [hit.position.x, hit.position.y, hit.position.z],
            [p[0], p[1], p[2]],
            "{line}"
        );
        let edit = world.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(edit.changed, (0, 0, 0));
        assert_eq!(world.block(0, 0, 0).unwrap().unwrap().id, 0);
    }
}

#[test]
fn door_ray_bounds_match_native_fixture_and_raycast() {
    for line in include_str!("../../../../../tests/fixtures/door_collision/native.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let meta: u8 = f[1].parse().unwrap();
        let n: Vec<f64> = f[2..].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(
            door_bounds(meta, 0, 0, 0),
            Aabb::new([n[0], n[1], n[2]], [n[3], n[4], n[5]])
        );
    }
    let world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: chunk_with(&[(0, 0, 0, 64, 0)]),
        }],
    );
    let hit = world
        .raycast_segment_with_shapes(
            Vec3::new(-1.0, 0.5, 0.5),
            Vec3::new(2.0, 0.5, 0.5),
            false,
            &|id, _| {
                if id == 64 {
                    RayShape::Door
                } else {
                    RayShape::Unsupported
                }
            },
        )
        .unwrap();
    assert!(matches!(
        hit,
        RayResult::Hit(BlockHit {
            kind: BlockHitKind::Door,
            ..
        })
    ));
}

#[test]
fn ray_hits_all_six_faces_and_reports_the_exact_full_cube_cell() {
    let cases = [
        (Vec3::new(0.5, 12.0, 0.5), Vec3::new(0.0, -1.0, 0.0), 1),
        (Vec3::new(0.5, 8.0, 0.5), Vec3::new(0.0, 1.0, 0.0), 0),
        (Vec3::new(0.5, 10.5, -2.0), Vec3::new(0.0, 0.0, 1.0), 2),
        (Vec3::new(0.5, 10.5, 3.0), Vec3::new(0.0, 0.0, -1.0), 3),
        (Vec3::new(-2.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), 4),
        (Vec3::new(3.0, 10.5, 0.5), Vec3::new(-1.0, 0.0, 0.0), 5),
    ];
    for (origin, direction, face) in cases {
        let data = chunk_with(&[(0, 10, 0, 1, 0)]);
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let RayResult::Hit(hit) = ray(origin, direction, &world) else {
            panic!("expected full cube hit")
        };
        assert_eq!(
            (hit.x, hit.y, hit.z, hit.face, hit.id, hit.metadata),
            (0, 10, 0, face, 1, 0)
        );
    }
}

#[test]
fn native_c01_segments_match_faces_ties_open_endpoints_and_unsupported_slab() {
    let cubes = |id, _metadata| id == 1;
    let world_for = |x: i32, y: i32, z: i32, id: u8| {
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        let data = chunk_with(&[(lx, y as u8, lz, id, 0)]);
        scene(
            BlockSceneBounds::new(cx, cz, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: cx, z: cz, data }],
        )
    };
    let faces = [
        (
            Vec3::new(-2.0, 0.5, 0.5),
            Vec3::new(2.0, 0.5, 0.5),
            4,
            [0.0, 0.5, 0.5],
        ),
        (
            Vec3::new(2.0, 0.5, 0.5),
            Vec3::new(-2.0, 0.5, 0.5),
            5,
            [1.0, 0.5, 0.5],
        ),
        (
            Vec3::new(0.5, -2.0, 0.5),
            Vec3::new(0.5, 2.0, 0.5),
            0,
            [0.5, 0.0, 0.5],
        ),
        (
            Vec3::new(0.5, 2.0, 0.5),
            Vec3::new(0.5, -2.0, 0.5),
            1,
            [0.5, 1.0, 0.5],
        ),
        (
            Vec3::new(0.5, 0.5, -2.0),
            Vec3::new(0.5, 0.5, 2.0),
            2,
            [0.5, 0.5, 0.0],
        ),
        (
            Vec3::new(0.5, 0.5, 2.0),
            Vec3::new(0.5, 0.5, -2.0),
            3,
            [0.5, 0.5, 1.0],
        ),
    ];
    let world = world_for(0, 0, 0, 1);
    for (start, end, face, point) in faces {
        let RayResult::Hit(hit) = world.raycast_segment(start, end, &cubes).unwrap() else {
            panic!("expected native full-cube hit")
        };
        assert_eq!((hit.x, hit.y, hit.z, hit.face), (0, 0, 0, face));
        assert_eq!(
            [
                hit.position.x.to_bits(),
                hit.position.y.to_bits(),
                hit.position.z.to_bits()
            ],
            point.map(f64::to_bits)
        );
    }

    assert_eq!(
        world.raycast_segment(Vec3::new(-2.0, 2.0, 0.5), Vec3::new(2.0, 2.0, 0.5), &cubes),
        Ok(RayResult::Miss)
    );

    let tie = world_for(0, 0, 0, 1);
    let RayResult::Hit(hit) = tie
        .raycast_segment(
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(2.0, 2.0, 2.0),
            &cubes,
        )
        .unwrap()
    else {
        panic!("expected native corner hit")
    };
    assert_eq!((hit.x, hit.y, hit.z, hit.face), (0, 0, 0, 4));
    assert_eq!(
        [
            hit.position.x.to_bits(),
            hit.position.y.to_bits(),
            hit.position.z.to_bits()
        ],
        [0_u64; 3]
    );

    let endpoint_world = world_for(0, 0, 0, 1);
    for endpoint in [-f64::EPSILON, 0.0] {
        assert_eq!(
            endpoint_world.raycast_segment(
                Vec3::new(-2.0, 0.5, 0.5),
                Vec3::new(endpoint, 0.5, 0.5),
                &cubes
            ),
            Ok(RayResult::Miss)
        );
    }

    let negative = world_for(-1, 0, 0, 1);
    let RayResult::Hit(hit) = negative
        .raycast_segment(Vec3::new(-2.0, 0.5, 0.5), Vec3::new(2.0, 0.5, 0.5), &cubes)
        .unwrap()
    else {
        panic!("expected negative-coordinate native hit")
    };
    assert_eq!((hit.x, hit.y, hit.z, hit.face), (-1, 0, 0, 4));
    assert_eq!(hit.position.x.to_bits(), (-1.0_f64).to_bits());

    let shapes = |id, metadata| match (id, metadata) {
        (1, 0) => RayShape::FullCube,
        (44, 0) => RayShape::LowerSlab,
        (60, 0) => RayShape::Farmland,
        (8, 0) => RayShape::Liquid,
        _ => RayShape::Unsupported,
    };
    let slab = world_for(0, 0, 0, 44);
    let RayResult::Hit(hit) = slab
        .raycast_segment_with_shapes(
            Vec3::new(-2.0, 0.25, 0.5),
            Vec3::new(2.0, 0.25, 0.5),
            false,
            &shapes,
        )
        .unwrap()
    else {
        panic!("expected native lower-slab hit")
    };
    assert_eq!(
        (hit.x, hit.y, hit.z, hit.face, hit.kind),
        (0, 0, 0, 4, BlockHitKind::LowerSlab)
    );
    let farmland = world_for(0, 0, 0, 60);
    let RayResult::Hit(farmland_hit) = farmland
        .raycast_segment_with_shapes(
            Vec3::new(0.5, 2.0, 0.5),
            Vec3::new(0.5, -1.0, 0.5),
            false,
            &shapes,
        )
        .unwrap()
    else {
        panic!("expected farmland hit")
    };
    let bounds = include_str!("../../../../../tests/fixtures/seed_use/farmland_bounds.tsv");
    let expected: f64 = bounds
        .lines()
        .nth(1)
        .unwrap()
        .split('\t')
        .nth(5)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(farmland_hit.kind, BlockHitKind::Farmland);
    assert_eq!(farmland_hit.position.y, expected);
    assert_eq!(
        [
            hit.position.x.to_bits(),
            hit.position.y.to_bits(),
            hit.position.z.to_bits()
        ],
        [0.0_f64.to_bits(), 0.25_f64.to_bits(), 0.5_f64.to_bits()]
    );
    let mut slab_edits = slab.clone();
    assert_eq!(
        slab_edits.break_block(hit, &|_, _| true),
        Err(BlockError::HitNotEditable)
    );
    assert_eq!(slab_edits.revision(), 0);
    assert_eq!(
        slab.raycast_segment(
            Vec3::new(-2.0, 0.25, 0.5),
            Vec3::new(2.0, 0.25, 0.5),
            &cubes,
        ),
        Ok(RayResult::Unsupported(UnsupportedBlock {
            x: 0,
            y: 0,
            z: 0,
            id: 44,
            metadata: 0
        }))
    );

    let liquid = world_for(0, 0, 0, 8);
    assert_eq!(
        liquid.raycast_segment_with_shapes(
            Vec3::new(-2.0, 0.5, 0.5),
            Vec3::new(2.0, 0.5, 0.5),
            false,
            &shapes
        ),
        Ok(RayResult::Miss)
    );
    let RayResult::Hit(hit) = liquid
        .raycast_segment_with_shapes(
            Vec3::new(-2.0, 0.5, 0.5),
            Vec3::new(2.0, 0.5, 0.5),
            true,
            &shapes,
        )
        .unwrap()
    else {
        panic!("expected native stop-on-liquid hit")
    };
    assert_eq!(
        (hit.x, hit.y, hit.z, hit.face, hit.kind),
        (0, 0, 0, 4, BlockHitKind::Liquid)
    );
    assert_eq!(
        [
            hit.position.x.to_bits(),
            hit.position.y.to_bits(),
            hit.position.z.to_bits()
        ],
        [0.0_f64.to_bits(), 0.5_f64.to_bits(), 0.5_f64.to_bits()]
    );
    let mut liquid_edits = liquid.clone();
    assert_eq!(
        liquid_edits.place_block(hit, 1, 0, &|_, _| true),
        Err(BlockError::HitNotEditable)
    );
    assert_eq!(liquid_edits.revision(), 0);

    let range = world_for(5, 0, 0, 1);
    for endpoint in [4.999, 5.0] {
        assert_eq!(
            range.raycast_segment(
                Vec3::new(0.0, 0.5, 0.5),
                Vec3::new(endpoint, 0.5, 0.5),
                &cubes
            ),
            Ok(RayResult::Miss)
        );
    }
    let Ok(RayResult::Hit(hit)) =
        range.raycast_segment(Vec3::new(0.0, 0.5, 0.5), Vec3::new(5.001, 0.5, 0.5), &cubes)
    else {
        panic!("expected hit beyond the exact five-block endpoint")
    };
    assert_eq!((hit.x, hit.y, hit.z, hit.face), (5, 0, 0, 4));
    assert_eq!(
        [
            hit.position.x.to_bits(),
            hit.position.y.to_bits(),
            hit.position.z.to_bits()
        ],
        [
            0x4014_0000_0000_0000,
            0x3fe0_0000_0000_0000,
            0x3fe0_0000_0000_0000
        ]
    );
}

#[test]
fn segment_rejects_a_voxel_path_that_exceeds_the_cell_visit_budget() {
    let data = chunk_with(&[(11, 11, 11, 1, 0)]);
    let world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    assert_eq!(
        world.raycast_segment(
            Vec3::new(0.999, 0.999, 0.999),
            Vec3::new(11.5, 11.5, 11.5),
            &|id, _| id == 1
        ),
        Err(BlockError::RayStepLimit)
    );
}

#[test]
fn ray_supports_negative_world_coordinates_and_rejects_unknown_shapes_explicitly() {
    let data = chunk_with(&[(15, 10, 0, 1, 0), (14, 10, 0, 3, 0)]);
    let world = scene(
        BlockSceneBounds::new(-1, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: -1, z: 0, data }],
    );
    assert!(matches!(
        ray(Vec3::new(2.0, 10.5, 0.5), Vec3::new(-1.0, 0.0, 0.0), &world),
        RayResult::Hit(BlockHit { x: -1, .. })
    ));
    assert!(matches!(
        ray(
            Vec3::new(-1.5, 10.5, 0.5),
            Vec3::new(-1.0, 0.0, 0.0),
            &world
        ),
        RayResult::Unsupported(UnsupportedBlock { x: -2, .. })
    ));
}

#[test]
fn ray_enforces_five_block_reach_ties_misses_and_unloaded_cells() {
    let data = chunk_with(&[(5, 10, 0, 1, 0)]);
    let world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    assert_eq!(
        ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
        RayResult::Miss
    );
    assert!(matches!(
        world.raycast_segment(
            Vec3::new(0.0, 10.5, 0.5),
            Vec3::new(5.001, 10.5, 0.5),
            &|id, _| CUBES[id as usize]
        ),
        Ok(RayResult::Hit(BlockHit { x: 5, face: 4, .. }))
    ));
    let beyond = chunk_with(&[(6, 10, 0, 1, 0)]);
    let world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: beyond,
        }],
    );
    assert_eq!(
        ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
        RayResult::Miss
    );
    assert_eq!(
        ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(0.0, 1.0, 0.0), &world),
        RayResult::Miss
    );
    assert!(matches!(
        ray(Vec3::new(15.5, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
        RayResult::Miss
    ));
    let partial = scene(
        BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: ChunkData::new(),
        }],
    );
    assert!(matches!(
        ray(
            Vec3::new(15.5, 10.5, 0.5),
            Vec3::new(1.0, 0.0, 0.0),
            &partial
        ),
        RayResult::Unloaded { x: 16, .. }
    ));
    assert!(matches!(
        ray(Vec3::new(0.5, 10.5, 0.5), Vec3::new(1.0, 1.0, 0.0), &world),
        RayResult::Miss | RayResult::Hit(_)
    ));
}

#[test]
fn sapling_raycast_matches_native_axis_probes() {
    let mut rows =
        include_str!("../../../../../tests/fixtures/sapling_ray_shape/native.tsv").lines();
    assert!(
        rows.next()
            .unwrap()
            .starts_with("#SAPLING_RAY_SHAPE_NATIVE\t1\t")
    );
    rows.next().unwrap();
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 15, "{row}");
        let metadata = fields[0].parse::<u8>().unwrap();
        let numbers: Vec<f64> = fields[1..7]
            .iter()
            .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
            .collect();
        let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
            unreachable!()
        };
        let (cx, cy, cz) = (
            (min_x + max_x) * 0.5,
            (min_y + max_y) * 0.5,
            (min_z + max_z) * 0.5,
        );
        let rays = [
            (
                Vec3::new(min_x - 1.0, cy, cz),
                Vec3::new(max_x + 1.0, cy, cz),
            ),
            (
                Vec3::new(max_x + 1.0, cy, cz),
                Vec3::new(min_x - 1.0, cy, cz),
            ),
            (
                Vec3::new(cx, min_y - 1.0, cz),
                Vec3::new(cx, max_y + 1.0, cz),
            ),
            (
                Vec3::new(cx, max_y + 1.0, cz),
                Vec3::new(cx, min_y - 1.0, cz),
            ),
            (
                Vec3::new(cx, cy, min_z - 1.0),
                Vec3::new(cx, cy, max_z + 1.0),
            ),
            (
                Vec3::new(cx, cy, max_z + 1.0),
                Vec3::new(cx, cy, min_z - 1.0),
            ),
        ];
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 6,
                metadata,
                ..BlockData::default()
            },
        )
        .unwrap();
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
            let result = world
                .raycast_segment_with_shapes(
                    Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                    Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                    false,
                    &|id, _| {
                        if id == 6 {
                            RayShape::Sapling
                        } else {
                            RayShape::Unsupported
                        }
                    },
                )
                .unwrap();
            if *native == "miss" {
                assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                continue;
            }
            let parts: Vec<_> = native.split(',').collect();
            let RayResult::Hit(hit) = result else {
                panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
            };
            assert_eq!(hit.kind, BlockHitKind::Sapling, "metadata={metadata}");
            assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
            let expected = [
                f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
            ];
            assert_eq!(
                [hit.position.x, hit.position.y, hit.position.z],
                expected,
                "metadata={metadata}; native={native}"
            );
        }
    }
}

#[test]
fn wheat_raycast_matches_native_axis_probes() {
    let mut rows = include_str!("../../../../../tests/fixtures/wheat_ray/native.tsv").lines();
    assert!(
        rows.next()
            .unwrap()
            .starts_with("#WHEAT_RAY_SHAPE_NATIVE\t1\t")
    );
    rows.next().unwrap();
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 15, "{row}");
        let metadata = fields[0].parse::<u8>().unwrap();
        let numbers: Vec<f64> = fields[1..7]
            .iter()
            .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
            .collect();
        let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
            unreachable!()
        };
        let (cx, cy, cz) = (
            (min_x + max_x) * 0.5,
            (min_y + max_y) * 0.5,
            (min_z + max_z) * 0.5,
        );
        let rays = [
            (
                Vec3::new(min_x - 1.0, cy, cz),
                Vec3::new(max_x + 1.0, cy, cz),
            ),
            (
                Vec3::new(max_x + 1.0, cy, cz),
                Vec3::new(min_x - 1.0, cy, cz),
            ),
            (
                Vec3::new(cx, min_y - 1.0, cz),
                Vec3::new(cx, max_y + 1.0, cz),
            ),
            (
                Vec3::new(cx, max_y + 1.0, cz),
                Vec3::new(cx, min_y - 1.0, cz),
            ),
            (
                Vec3::new(cx, cy, min_z - 1.0),
                Vec3::new(cx, cy, max_z + 1.0),
            ),
            (
                Vec3::new(cx, cy, max_z + 1.0),
                Vec3::new(cx, cy, min_z - 1.0),
            ),
        ];
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 59,
                metadata,
                ..BlockData::default()
            },
        )
        .unwrap();
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
            let result = world
                .raycast_segment_with_shapes(
                    Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                    Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                    false,
                    &|id, _| {
                        if id == 59 {
                            RayShape::Wheat
                        } else {
                            RayShape::Unsupported
                        }
                    },
                )
                .unwrap();
            if *native == "miss" {
                assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                continue;
            }
            let parts: Vec<_> = native.split(',').collect();
            let RayResult::Hit(hit) = result else {
                panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
            };
            assert_eq!(hit.kind, BlockHitKind::Wheat, "metadata={metadata}");
            assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
            let expected = [
                f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
            ];
            assert_eq!(
                [hit.position.x, hit.position.y, hit.position.z],
                expected,
                "metadata={metadata}; native={native}"
            );
        }
    }
}

#[test]
fn torch_raycast_matches_native_axis_probes_and_break_clears_emitted_light() {
    let mut rows = include_str!("../../../../../tests/fixtures/torch_ray_shape/native.tsv").lines();
    assert!(
        rows.next()
            .unwrap()
            .starts_with("#TORCH_RAY_SHAPE_NATIVE\t1\t")
    );
    rows.next().unwrap();
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 15, "{row}");
        let metadata = fields[0].parse::<u8>().unwrap();
        let numbers: Vec<f64> = fields[1..7]
            .iter()
            .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
            .collect();
        let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
            unreachable!()
        };
        let (cx, cy, cz) = (
            (min_x + max_x) * 0.5,
            (min_y + max_y) * 0.5,
            (min_z + max_z) * 0.5,
        );
        let rays = [
            (
                Vec3::new(min_x - 1.0, cy, cz),
                Vec3::new(max_x + 1.0, cy, cz),
            ),
            (
                Vec3::new(max_x + 1.0, cy, cz),
                Vec3::new(min_x - 1.0, cy, cz),
            ),
            (
                Vec3::new(cx, min_y - 1.0, cz),
                Vec3::new(cx, max_y + 1.0, cz),
            ),
            (
                Vec3::new(cx, max_y + 1.0, cz),
                Vec3::new(cx, min_y - 1.0, cz),
            ),
            (
                Vec3::new(cx, cy, min_z - 1.0),
                Vec3::new(cx, cy, max_z + 1.0),
            ),
            (
                Vec3::new(cx, cy, max_z + 1.0),
                Vec3::new(cx, cy, min_z - 1.0),
            ),
        ];
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 50,
                metadata,
                ..BlockData::default()
            },
        )
        .unwrap();
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
            let result = world
                .raycast_segment_with_shapes(
                    Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                    Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                    false,
                    &|id, _| {
                        if id == 50 {
                            RayShape::Torch
                        } else {
                            RayShape::Unsupported
                        }
                    },
                )
                .unwrap();
            if *native == "miss" {
                assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                continue;
            }
            let parts: Vec<_> = native.split(',').collect();
            let RayResult::Hit(hit) = result else {
                panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
            };
            assert_eq!(hit.kind, BlockHitKind::Torch, "metadata={metadata}");
            assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
            let expected = [
                f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
            ];
            assert_eq!(
                [hit.position.x, hit.position.y, hit.position.z],
                expected,
                "metadata={metadata}; native={native}"
            );
        }
    }

    let mut data = ChunkData::new();
    data.set(
        8,
        10,
        8,
        BlockData {
            id: 50,
            metadata: 5,
            ..BlockData::default()
        },
    )
    .unwrap();
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let material = |id, _| {
        (
            crate::light::opacity_level(id),
            crate::light::emission_level(id),
        )
    };
    world
        .relight((8, 10, 8), MAX_RELIGHT_CELLS, material)
        .unwrap();
    assert_eq!(world.block(8, 10, 8).unwrap().unwrap().block_light, 14);
    assert_eq!(world.block(9, 10, 8).unwrap().unwrap().block_light, 13);
    let hit = BlockHit {
        x: 8,
        y: 10,
        z: 8,
        face: 1,
        position: Vec3::new(8.5, 10.6, 8.5),
        kind: BlockHitKind::Torch,
        id: 50,
        metadata: 5,
    };
    world.break_block(hit, &|_, _| false).unwrap();
    world
        .relight((8, 10, 8), MAX_RELIGHT_CELLS, material)
        .unwrap();
    assert_eq!(world.block(8, 10, 8).unwrap().unwrap().block_light, 0);
    assert_eq!(world.block(9, 10, 8).unwrap().unwrap().block_light, 0);
}

#[test]
fn construction_and_rays_reject_invalid_bounds_and_nonfinite_vectors() {
    assert_eq!(
        BlockSceneBounds::new(0, 0, 6, 1),
        Err(BlockError::InvalidBounds)
    );
    let world = scene(BlockSceneBounds::new(0, 0, 1, 1).unwrap(), vec![]);
    assert_eq!(
        world.raycast(
            Vec3::new(f64::NAN, 1.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            &|_, _| true
        ),
        Err(BlockError::InvalidRay)
    );
    assert_eq!(
        world.raycast(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            &|_, _| true
        ),
        Err(BlockError::InvalidRay)
    );
}
