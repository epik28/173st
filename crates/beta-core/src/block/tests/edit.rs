use super::*;
use crate::block::raycast::face_offset;
use crate::chunk::{BlockData, split_block_coord};

#[test]
fn places_supported_inventory_block_variants() {
    for (id, metadata) in [(1, 0), (3, 0), (4, 0), (17, 2), (17, 3), (35, 14)] {
        let data = chunk_with(&[(1, 10, 1, 1, 0)]);
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 1,
            y: 10,
            z: 1,
            face: 1,
            position: Vec3::new(1.5, 11.0, 1.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        world.place_block(hit, id, metadata, &|_, _| true).unwrap();
        let placed = world.block(1, 11, 1).unwrap().unwrap();
        assert_eq!((placed.id, placed.metadata), (id, metadata));
    }
}

#[test]
fn torch_placement_matches_native_client_fixture() {
    let rows = include_str!("../../../../../tests/fixtures/torch_placement/native.tsv");
    for row in rows.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 13, "{row}");
        let support = fields[1].parse::<u8>().unwrap();
        let face = fields[2].parse::<u8>().unwrap();
        let expected_action = fields[3] == "true";
        let (sx, sy, sz) = (8_u8, 10_u8, 8_u8);
        let mut data = ChunkData::new();
        if support != 0 {
            data.set(
                sx,
                sy,
                sz,
                BlockData {
                    id: support,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: i32::from(sx),
            y: i32::from(sy),
            z: i32::from(sz),
            face,
            position: Vec3::new(8.5, 10.5, 8.5),
            kind: BlockHitKind::FullCube,
            id: support,
            metadata: 0,
        };
        let action = world.place_torch_from_hit(hit, &|id, _| CUBES[id as usize]);
        assert_eq!(action.is_ok(), expected_action, "{row}: {action:?}");
        let target = face_offset(face).map(|(dx, dy, dz)| {
            world.block(i32::from(sx) + dx, i32::from(sy) + dy, i32::from(sz) + dz)
        });
        let placed = target.unwrap().unwrap().unwrap();
        let expected = fields[4];
        assert_eq!(
            format!("{}:{}", placed.id, placed.metadata),
            expected,
            "{row}"
        );
        let (dx, dy, dz) = face_offset(face).unwrap();
        let (lx, ly, lz) = (i32::from(sx) + dx, i32::from(sy) + dy, i32::from(sz) + dz);
        world
            .relight((lx, ly, lz), MAX_RELIGHT_CELLS, |id, _| {
                (
                    crate::light::opacity_level(id),
                    crate::light::emission_level(id),
                )
            })
            .unwrap();
        let light_cells = [
            (lx, ly, lz),
            (lx - 1, ly, lz),
            (lx + 1, ly, lz),
            (lx, ly - 1, lz),
            (lx, ly + 1, lz),
            (lx, ly, lz - 1),
            (lx, ly, lz + 1),
        ];
        for (cell, expected) in light_cells.iter().zip(&fields[6..13]) {
            let actual = world
                .block(cell.0, cell.1, cell.2)
                .unwrap()
                .unwrap()
                .block_light;
            assert_eq!(actual.to_string(), *expected, "{row}; light at {cell:?}");
        }
    }
}

#[test]
fn breaking_sapling_requires_matching_current_state() {
    let mut data = ChunkData::new();
    data.set(
        8,
        10,
        8,
        BlockData {
            id: 6,
            metadata: 2,
            ..BlockData::default()
        },
    )
    .unwrap();
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 8,
        y: 10,
        z: 8,
        face: 1,
        position: Vec3::new(8.5, 10.8, 8.5),
        kind: BlockHitKind::Sapling,
        id: 6,
        metadata: 2,
    };
    let mut stale = hit;
    stale.metadata = 1;
    assert!(matches!(
        world.break_block(stale, &|_, _| false),
        Err(BlockError::StaleHit)
    ));
    world.break_block(hit, &|_, _| false).unwrap();
    assert_eq!(world.block(8, 10, 8).unwrap().unwrap().id, 0);
}

#[test]
fn breaking_wheat_requires_matching_current_state() {
    let mut data = ChunkData::new();
    data.set(
        8,
        10,
        8,
        BlockData {
            id: 59,
            metadata: 2,
            ..BlockData::default()
        },
    )
    .unwrap();
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 8,
        y: 10,
        z: 8,
        face: 1,
        position: Vec3::new(8.5, 10.8, 8.5),
        kind: BlockHitKind::Wheat,
        id: 59,
        metadata: 2,
    };
    let mut stale = hit;
    stale.metadata = 1;
    assert!(matches!(
        world.break_block(stale, &|_, _| false),
        Err(BlockError::StaleHit)
    ));
    world.break_block(hit, &|_, _| false).unwrap();
    assert_eq!(world.block(8, 10, 8).unwrap().unwrap().id, 0);
}

#[test]
fn edits_are_atomic_validated_and_report_chunks_to_rebuild() {
    let data = chunk_with(&[(15, 10, 8, 1, 0)]);
    let neighbor = chunk_with(&[(0, 10, 8, 3, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![
            BlockSceneChunk { x: 0, z: 0, data },
            BlockSceneChunk {
                x: 1,
                z: 0,
                data: neighbor,
            },
        ],
    );
    let hit = BlockHit {
        x: 15,
        y: 10,
        z: 8,
        face: 5,
        position: Vec3::new(16.0, 10.5, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    assert_eq!(
        world.place_block(hit, 2, 1, &|id, _| CUBES[id as usize]),
        Err(BlockError::UnsupportedPlacement { id: 2, metadata: 1 })
    );
    assert_eq!(world.block(16, 10, 8).unwrap().unwrap().id, 3);
    assert_eq!(world.revision(), 0);
    assert_eq!(
        world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
        Err(BlockError::TargetOccupied)
    );
    assert_eq!(world.revision(), 0);
    let edit = world.break_block(hit, &|id, _| CUBES[id as usize]).unwrap();
    assert_eq!(edit.revision, 1);
    assert_eq!(edit.changed, (15, 10, 8));
    assert_eq!(edit.dirty_chunks, vec![(0, 0), (1, 0)]);
    let broken = world.block(15, 10, 8).unwrap().unwrap();
    assert_eq!(
        (
            broken.id,
            broken.metadata,
            broken.block_light,
            broken.sky_light
        ),
        (0, 0, 4, 7)
    );
    let other_data = chunk_with(&[(1, 10, 8, 1, 0)]);
    let mut place_world = scene(
        BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![
            BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 1,
                z: 0,
                data: other_data,
            },
        ],
    );
    let support_hit = BlockHit {
        x: 17,
        y: 10,
        z: 8,
        face: 4,
        position: Vec3::new(17.0, 10.5, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    let edit = place_world
        .place_block(support_hit, 2, 0, &|id, _| CUBES[id as usize])
        .unwrap();
    assert_eq!(edit.revision, 1);
    assert_eq!(place_world.block(16, 10, 8).unwrap().unwrap().id, 2);
    assert_eq!(edit.dirty_chunks, vec![(0, 0), (1, 0)]);
}

#[test]
fn tallgrass_break_removes_supported_variants_and_rejects_stale_hits() {
    for metadata in 0..=2 {
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(1, 10, 1, 31, metadata)]),
            }],
        );
        let hit = BlockHit {
            x: 1,
            y: 10,
            z: 1,
            face: 1,
            position: Vec3::new(1.5, 10.8, 1.5),
            kind: BlockHitKind::TallGrass,
            id: 31,
            metadata,
        };
        let supported = |_: u8, _: u8| false;
        world.break_block(hit, &supported).unwrap();
        assert_eq!(world.block(1, 10, 1).unwrap().unwrap().id, 0);
        assert!(matches!(
            world.break_block(hit, &supported),
            Err(BlockError::StaleHit)
        ));
    }
}

#[test]
fn tallgrass_placement_matches_every_captured_action_row() {
    let rows = include_str!("../../../../../tests/fixtures/block-placement/native.tsv");
    let mut tested = 0;
    for line in rows
        .lines()
        .filter(|line| line.starts_with("target31_side"))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let id: u8 = fields[1].parse().unwrap();
        let metadata: u8 = fields[2].parse().unwrap();
        let x: i32 = fields[3].parse().unwrap();
        let y: i32 = fields[4].parse().unwrap();
        let z: i32 = fields[5].parse().unwrap();
        let face: u8 = fields[6].parse().unwrap();
        let action: bool = fields[9].parse().unwrap();
        assert!(action, "{}", fields[0]);

        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let mut chunks = Vec::new();
        for cx in -1..=1 {
            for cz in -1..=1 {
                chunks.push(BlockSceneChunk {
                    x: cx,
                    z: cz,
                    data: if (cx, cz) == (chunk_x, chunk_z) {
                        chunk_with(&[(local_x, y as u8, local_z, id, metadata)])
                    } else {
                        ChunkData::new()
                    },
                });
            }
        }
        let mut world = scene(BlockSceneBounds::new(-1, -1, 3, 3).unwrap(), chunks);
        let hit = BlockHit {
            x,
            y,
            z,
            face,
            position: Vec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
            kind: BlockHitKind::TallGrass,
            id,
            metadata,
        };
        let edit = world.place_from_tallgrass_hit(hit, 1, 0).unwrap();
        let (dx, dy, dz) = face_offset(face).unwrap();
        assert_eq!(edit.changed, (x + dx, y + dy, z + dz), "{}", fields[0]);
        assert_eq!(edit.additional_changed, vec![(x, y, z)], "{}", fields[0]);
        assert_eq!(edit.revision, 1, "{}", fields[0]);
        let expected: Vec<_> = fields[11].split(':').collect();
        let expected_id: u8 = expected[0].parse().unwrap();
        let expected_metadata: u8 = expected[1].parse().unwrap();
        let actual = world.block(x + dx, y + dy, z + dz).unwrap().unwrap();
        assert_eq!(
            (actual.id, actual.metadata),
            (expected_id, expected_metadata),
            "{}",
            fields[0]
        );
        let target_state = fields[23]
            .split(',')
            .find_map(|entry| {
                let (offset, state) = entry.split_once('=')?;
                (offset == "0:0:0").then_some(state)
            })
            .unwrap();
        let target_expected: Vec<_> = target_state.split(':').collect();
        let target_expected_id: u8 = target_expected[0].parse().unwrap();
        let target_expected_metadata: u8 = target_expected[1].parse().unwrap();
        let target_actual = world.block(x, y, z).unwrap().unwrap();
        assert_eq!(
            (target_actual.id, target_actual.metadata),
            (target_expected_id, target_expected_metadata),
            "{}",
            fields[0]
        );
        tested += 1;
    }
    assert_eq!(tested, 6);
}

#[test]
fn tallgrass_placement_keeps_target_when_adjacent_cell_is_occupied() {
    let mut world = scene(
        BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
        vec![
            BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(0, 10, 0, 31, 0), (0, 9, 0, 2, 0)]),
            },
            BlockSceneChunk {
                x: -1,
                z: -1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: -1,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: -1,
                z: 1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 0,
                z: -1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 0,
                z: 1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 1,
                z: -1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 1,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 1,
                z: 1,
                data: ChunkData::new(),
            },
        ],
    );
    let hit = BlockHit {
        x: 0,
        y: 10,
        z: 0,
        face: 0,
        position: Vec3::new(0.5, 10.0, 0.5),
        kind: BlockHitKind::TallGrass,
        id: 31,
        metadata: 0,
    };
    assert_eq!(
        world.place_from_tallgrass_hit(hit, 1, 0),
        Err(BlockError::TargetOccupied)
    );
    assert_eq!(world.block(0, 10, 0).unwrap().unwrap().id, 31);
    assert_eq!(world.block(0, 9, 0).unwrap().unwrap().id, 2);
    assert_eq!(world.revision(), 0);
}

#[test]
fn corner_edits_mark_diagonal_chunk_dirty_for_neighbor_sampling() {
    let bounds = BlockSceneBounds::new(0, 0, 2, 2).unwrap();
    let mut world = scene(
        bounds,
        vec![
            BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(15, 10, 15, 1, 0)]),
            },
            BlockSceneChunk {
                x: 1,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 0,
                z: 1,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 1,
                z: 1,
                data: ChunkData::new(),
            },
        ],
    );
    let hit = BlockHit {
        x: 15,
        y: 10,
        z: 15,
        face: 1,
        position: Vec3::new(15.5, 11.0, 15.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    let edit = world.break_block(hit, &|_, _| true).unwrap();
    assert_eq!(edit.dirty_chunks, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
}

#[test]
fn three_sequential_breaks_keep_each_in_memory_edit_and_advance_revision() {
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: chunk_with(&[(2, 10, 2, 1, 0), (3, 10, 2, 1, 0), (4, 10, 2, 1, 0)]),
        }],
    );
    for (revision, x) in [(1, 2), (2, 3), (3, 4)] {
        let hit = BlockHit {
            x,
            y: 10,
            z: 2,
            face: 1,
            position: Vec3::new(f64::from(x) + 0.5, 11.0, 2.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        let edit = world.break_block(hit, &|_, _| true).unwrap();
        assert_eq!(edit.revision, revision);
        assert_eq!(world.block(x, 10, 2).unwrap().unwrap().id, 0);
    }
    assert_eq!(world.revision(), 3);
}

#[test]
fn placement_rejects_unloaded_and_stale_hits_without_partial_mutation() {
    let data = chunk_with(&[(15, 10, 8, 1, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 15,
        y: 10,
        z: 8,
        face: 5,
        position: Vec3::new(16.0, 10.5, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    assert!(matches!(
        world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
        Err(BlockError::TargetUnloaded { x: 16, .. })
    ));
    assert_eq!(world.revision(), 0);
    let stale = BlockHit { id: 2, ..hit };
    assert_eq!(
        world.break_block(stale, &|id, _| CUBES[id as usize]),
        Err(BlockError::StaleHit)
    );
    assert_eq!(world.revision(), 0);
}

#[test]
fn placement_at_native_build_height_limit_is_rejected_atomically() {
    let row = include_str!("../../../../../tests/fixtures/block-placement/native.tsv")
        .lines()
        .find(|line| line.starts_with("place_at_127\t"))
        .expect("C01 native build-height boundary row");
    let fields: Vec<_> = row.split('\t').collect();
    assert_eq!(fields[4], "126");
    assert_eq!(fields[6], "1");
    assert_eq!(fields[9], "false");

    let data = chunk_with(&[(0, 126, 0, 1, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 0,
        y: 126,
        z: 0,
        face: 1,
        position: Vec3::new(0.5, 127.0, 0.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };

    assert_eq!(
        world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
        Err(BlockError::BuildHeightExceeded { y: 127 })
    );
    assert_eq!(world.block(0, 126, 0).unwrap().unwrap().id, 1);
    assert_eq!(world.block(0, 127, 0).unwrap().unwrap().id, 0);
    assert_eq!(world.revision(), 0);
}

#[test]
fn special_placement_matches_every_native_block_orient_row() {
    let fixture = include_str!("../../../../../tests/fixtures/block_orient/native.tsv");
    let supported = |id: u8, _: u8| matches!(id, 1 | 12);
    let mut tested = 0;
    for line in fixture.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 21, "{line}");
        let item: u8 = fields[1].parse().unwrap();
        let damage: u8 = fields[2].parse().unwrap();
        let side: u8 = fields[3].parse().unwrap();
        let yaw: f32 = fields[4].parse().unwrap();
        let accepted = fields[8] == "true";
        let expected_target = fields[9];
        let stack_before = fields[12];
        let stack_after = fields[13];

        let mut data = ChunkData::new();
        let mut target_before = None;
        for cell in fields[19].split(',') {
            let (offset, state) = cell.split_once('=').unwrap();
            if state == "unloaded" {
                continue;
            }
            let offset: Vec<i32> = offset.split(':').map(|v| v.parse().unwrap()).collect();
            let state: Vec<u8> = state.split(':').map(|v| v.parse().unwrap()).collect();
            let (x, y, z) = (8 + offset[0], 10 + offset[1], 8 + offset[2]);
            if offset == [0, 0, 0] {
                target_before = Some((state[0], state[1]));
            }
            data.set(
                (x & 15) as u8,
                y as u8,
                (z & 15) as u8,
                BlockData {
                    id: state[0],
                    metadata: state[1],
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let (dx, dy, dz) = face_offset(side).unwrap();
        let clicked = (8 - dx, 10 - dy, 8 - dz);
        let clicked_state = world
            .block(clicked.0, clicked.1, clicked.2)
            .unwrap()
            .unwrap();
        let hit = BlockHit {
            x: clicked.0,
            y: clicked.1,
            z: clicked.2,
            face: side,
            position: Vec3::new(
                f64::from(clicked.0) + 0.5,
                f64::from(clicked.1) + 0.5,
                f64::from(clicked.2) + 0.5,
            ),
            kind: BlockHitKind::FullCube,
            id: clicked_state.id,
            metadata: clicked_state.metadata,
        };
        let result = world.place_special_block(hit, item, damage, yaw, &supported);
        let no_op = accepted
            && expected_target
                == format!("{}:{}", target_before.unwrap().0, target_before.unwrap().1);
        if accepted && !no_op {
            result.unwrap_or_else(|error| panic!("{line}: {error}"));
            let placed = world.block(8, 10, 8).unwrap().unwrap();
            assert_eq!(
                format!("{}:{}", placed.id, placed.metadata),
                expected_target,
                "{line}"
            );
            assert_eq!(stack_after, "0", "{line}");
        } else if no_op {
            assert_eq!(result, Err(BlockError::TargetOccupied), "{line}");
            assert_eq!(stack_after, stack_before, "{line}");
        } else {
            assert!(result.is_err(), "{line}");
            let target = world.block(8, 10, 8).unwrap().unwrap();
            assert_eq!(stack_after, stack_before, "{line}");
            assert_eq!(
                format!("{}:{}", target.id, target.metadata),
                expected_target,
                "{line}"
            );
            assert_eq!(world.revision(), 0, "{line}");
        }
        tested += 1;
    }
    assert_eq!(tested, 2112);
}

#[test]
fn place_block_routes_special_ids_but_keeps_stairs_explicit() {
    let data = chunk_with(&[(8, 10, 8, 1, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 8,
        y: 10,
        z: 8,
        face: 1,
        position: Vec3::new(8.5, 11.0, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    let supported = |id: u8, _: u8| matches!(id, 1 | 12);
    let edit = world.place_block(hit, 50, 0, &supported).unwrap();
    assert_eq!(edit.changed, (8, 11, 8));
    assert_eq!(edit.revision, 1);
    let torch = world.block(8, 11, 8).unwrap().unwrap();
    assert_eq!((torch.id, torch.metadata), (50, 5));
    let stairs = world.place_block(hit, 53, 0, &supported);
    assert_eq!(
        stairs,
        Err(BlockError::UnsupportedPlacement {
            id: 53,
            metadata: 0
        })
    );
    assert_eq!(world.revision(), 1);
}

#[test]
fn special_placement_reads_unloaded_neighbors_without_panicking() {
    let data = chunk_with(&[(14, 10, 8, 1, 0), (15, 9, 8, 1, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 14,
        y: 10,
        z: 8,
        face: 5,
        position: Vec3::new(15.0, 10.5, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    // East of the target is chunk (1, 0), which this scene does not load.
    let edit = world
        .place_special_block(hit, 64, 0, 0.0, &|id: u8, _: u8| id == 1 || id == 12)
        .unwrap();
    assert_eq!(edit.changed, (15, 10, 8));
    assert_eq!(world.block(15, 10, 8).unwrap().unwrap().id, 64);
}

#[test]
fn special_placement_rejections_leave_block_and_revision_untouched() {
    let data = chunk_with(&[(8, 10, 8, 1, 0)]);
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    let hit = BlockHit {
        x: 8,
        y: 10,
        z: 8,
        face: 1,
        position: Vec3::new(8.5, 11.0, 8.5),
        kind: BlockHitKind::FullCube,
        id: 1,
        metadata: 0,
    };
    // Wheat has no accepted block-item route; a stale hit and an occupied
    // target must also fail before any mutation.
    assert_eq!(
        world.place_special_block(hit, 59, 0, 0.0, &|_: u8, _: u8| true),
        Err(BlockError::UnsupportedPlacement {
            id: 59,
            metadata: 0
        })
    );
    let stale = BlockHit { metadata: 1, ..hit };
    assert_eq!(
        world.place_special_block(stale, 27, 0, 0.0, &|_: u8, _: u8| true),
        Err(BlockError::StaleHit)
    );
    let mut occupied = world.clone();
    let mut cell = occupied.block(8, 11, 8).unwrap().unwrap();
    cell.id = 3;
    occupied.apply_block_states(&[((8, 11, 8), cell)]).unwrap();
    let revision = occupied.revision();
    assert_eq!(
        occupied.place_special_block(hit, 27, 0, 0.0, &|_: u8, _: u8| true),
        Err(BlockError::UnsupportedPlacement {
            id: 27,
            metadata: 0
        })
    );
    assert_eq!(occupied.revision(), revision);
    assert_eq!(occupied.block(8, 11, 8).unwrap().unwrap().id, 3);
    assert_eq!(world.revision(), 0);
    assert_eq!(world.block(8, 11, 8).unwrap().unwrap().id, 0);
}
