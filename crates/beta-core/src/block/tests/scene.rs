use super::*;
use crate::chunk::BlockData;

#[test]
fn torch_neighbors_are_removed_only_when_loaded_support_is_lost() {
    for (torch_dx, torch_dy, torch_dz, metadata) in [
        (1, 0, 0, 1),
        (-1, 0, 0, 2),
        (0, 0, 1, 3),
        (0, 0, -1, 4),
        (0, 1, 0, 5),
    ] {
        let (sx, sy, sz) = (8, 10, 8);
        let mut data = ChunkData::new();
        data.set(
            sx,
            sy,
            sz,
            BlockData {
                id: 1,
                ..BlockData::default()
            },
        )
        .unwrap();
        data.set(
            (i32::from(sx) + torch_dx) as u8,
            (i32::from(sy) + torch_dy) as u8,
            (i32::from(sz) + torch_dz) as u8,
            BlockData {
                id: 50,
                metadata,
                ..BlockData::default()
            },
        )
        .unwrap();
        let before = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let mut world = before.clone();
        world
            .set_block(sx as i32, sy as i32, sz as i32, BlockData::default())
            .unwrap();
        assert_eq!(
            world.torches_losing_support(
                &before,
                &[(sx as i32, sy as i32, sz as i32)],
                &|id, _| id == 1
            ),
            Ok(vec![(
                sx as i32 + torch_dx,
                sy as i32 + torch_dy,
                sz as i32 + torch_dz
            )])
        );
    }

    let mut data = ChunkData::new();
    data.set(0, 10, 8, BlockData::default()).unwrap();
    data.set(
        15,
        10,
        8,
        BlockData {
            id: 50,
            metadata: 2,
            ..BlockData::default()
        },
    )
    .unwrap();
    let world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    );
    assert_eq!(
        world.torches_losing_support(&world.clone(), &[(0, 10, 8)], &|_, _| false),
        Ok(Vec::new())
    );
}

#[test]
fn torch_support_removal_matches_native_world_light_and_drop_fixture() {
    for row in include_str!("../../../../../tests/fixtures/torch_support/native.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<_> = row.split('\t').collect();
        let metadata: u8 = fields[0].parse().unwrap();
        let support_id: u8 = fields[1].parse().unwrap();
        assert_eq!(fields[2], "0", "native removed torch state: {row}");
        assert_eq!(fields[3], "0,0,0,0,0,0,0", "native resulting light: {row}");
        assert_eq!(fields[4], "1", "native spawned item entity: {row}");
        let (tx, ty, tz) = (8_i32, 10_i32, 8_i32);
        let support = match metadata {
            1 => (tx - 1, ty, tz),
            2 => (tx + 1, ty, tz),
            3 => (tx, ty, tz - 1),
            4 => (tx, ty, tz + 1),
            5 => (tx, ty - 1, tz),
            _ => unreachable!(),
        };
        let mut data = ChunkData::new();
        data.set(
            support.0 as u8,
            support.1 as u8,
            support.2 as u8,
            BlockData {
                id: support_id,
                ..BlockData::default()
            },
        )
        .unwrap();
        data.set(
            tx as u8,
            ty as u8,
            tz as u8,
            BlockData {
                id: 50,
                metadata,
                ..BlockData::default()
            },
        )
        .unwrap();
        let before = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let mut after = before.clone();
        after
            .set_block(support.0, support.1, support.2, BlockData::default())
            .unwrap();
        let lost = after
            .torches_losing_support(&before, &[support], &|id, _| id == 1)
            .unwrap();
        assert_eq!(
            lost,
            vec![(tx, ty, tz)],
            "native attachment metadata={metadata}, support={support_id}"
        );
        after
            .apply_block_states(&[(lost[0], BlockData::default())])
            .unwrap();
        for changed in [support, (tx, ty, tz)] {
            after
                .relight(changed, MAX_RELIGHT_CELLS, |id, _| {
                    (
                        crate::light::opacity_level(id),
                        crate::light::emission_level(id),
                    )
                })
                .unwrap();
        }
        assert_eq!(after.block(tx, ty, tz).unwrap().unwrap().block_light, 0);
        for (x, y, z) in [
            (tx - 1, ty, tz),
            (tx + 1, ty, tz),
            (tx, ty - 1, tz),
            (tx, ty + 1, tz),
            (tx, ty, tz - 1),
            (tx, ty, tz + 1),
        ] {
            assert_eq!(
                after.block(x, y, z).unwrap().unwrap().block_light,
                0,
                "{row}"
            );
        }
    }
}

#[test]
fn runtime_block_state_batches_are_atomic_and_advance_one_revision() {
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: chunk_with(&[(1, 10, 1, 1, 0)]),
        }],
    );
    let first = BlockData {
        id: 8,
        metadata: 0,
        block_light: 2,
        sky_light: 3,
    };
    let second = BlockData {
        id: 9,
        metadata: 1,
        block_light: 0,
        sky_light: 0,
    };
    assert_eq!(
        world.apply_block_states(&[((1, 10, 1), first), ((16, 10, 1), second),]),
        Err(BlockError::TargetUnloaded { x: 16, y: 10, z: 1 })
    );
    assert_eq!(world.revision(), 0);
    assert_eq!(world.block(1, 10, 1).unwrap().unwrap().id, 1);
    assert_eq!(
        world.apply_block_states(&[((1, 10, 1), first), ((1, 10, 1), second)]),
        Err(BlockError::DuplicateBlockUpdate { x: 1, y: 10, z: 1 })
    );
    assert_eq!(world.revision(), 0);

    let edit = world
        .apply_block_states(&[((1, 10, 1), first), ((2, 10, 1), second)])
        .unwrap()
        .unwrap();
    assert_eq!(edit.changed, (1, 10, 1));
    assert_eq!(edit.additional_changed, vec![(2, 10, 1)]);
    assert_eq!(edit.revision, 1);
    assert_eq!(world.revision(), 1);
    assert_eq!(world.block(1, 10, 1).unwrap(), Some(first));
    assert_eq!(world.block(2, 10, 1).unwrap(), Some(second));
}

#[test]
fn scene_keeps_original_height_snapshot_through_atomic_block_edit() {
    let data = ChunkData::new().with_source_height_map([128; 256]);
    let mut scene = BlockScene::new(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk { x: 0, z: 0, data }],
    )
    .unwrap();
    assert_eq!(scene.source_height_map(0, 0), Some(&[128; 256]));
    let block = BlockData {
        id: 1,
        ..BlockData::default()
    };
    scene.apply_block_states(&[((3, 64, 3), block)]).unwrap();
    assert_eq!(scene.source_height_map(0, 0), Some(&[128; 256]));
    assert_eq!(scene.source_height_map(1, 0), None);
}
