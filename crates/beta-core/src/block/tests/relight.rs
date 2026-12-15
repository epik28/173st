use super::*;

#[test]
fn relight_queue_limit_is_atomic_and_reports_sorted_dirty_state() {
    let bounds = BlockSceneBounds::new(0, 0, 1, 1).unwrap();
    let mut world = scene(
        bounds,
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: ChunkData::new(),
        }],
    );
    let before = world.clone();
    assert_eq!(
        world.relight((0, 64, 0), 1, |id, _| (if id == 0 { 0 } else { 15 }, 0)),
        Err(RelightError::QueueLimitExceeded { limit: 1 })
    );
    assert_eq!(world.revision(), before.revision());
    assert_eq!(world.block(0, 64, 0), before.block(0, 64, 0));
    assert!(matches!(
        world.relight((0, 64, 0), 0, |_, _| (0, 0)),
        Err(RelightError::InvalidQueueLimit)
    ));
}

#[test]
fn relight_marks_loaded_neighbor_whose_mesh_samples_changed_light() {
    let mut world = scene(
        BlockSceneBounds::new(-1, 0, 2, 1).unwrap(),
        vec![
            BlockSceneChunk {
                x: -1,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            },
        ],
    );
    // Relighting x=-2 changes the light at x=-1, whose value can be
    // sampled by the mesh for x=0. Native propagation may also raise the
    // dark all-air light inside chunk 0, so only the pre-existing update
    // at the seam and the dirty set are asserted.
    let result = world
        .relight((-2, 64, 5), MAX_RELIGHT_CELLS, |_, _| (0, 0))
        .unwrap();
    assert!(result.light_updates.iter().any(|(pos, _, _)| pos.0 == -1));
    assert_eq!(result.dirty_chunks, vec![(-1, 0), (0, 0)]);
}

#[test]
fn relight_does_not_schedule_unloaded_neighbor_meshes() {
    let mut world = scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![BlockSceneChunk {
            x: 0,
            z: 0,
            data: ChunkData::new(),
        }],
    );
    let result = world
        .relight((1, 64, 1), MAX_RELIGHT_CELLS, |_, _| (0, 0))
        .unwrap();
    // Columns whose 3x3 chunk footprint leaves this chunk are skipped, so
    // no update or dirty entry may reference an unloaded chunk.
    assert!(!result.light_updates.is_empty());
    assert!(
        result
            .light_updates
            .iter()
            .all(|((x, _, z), _, _)| (0..16).contains(x) && (0..16).contains(z))
    );
    assert_eq!(result.dirty_chunks, vec![(0, 0)]);
}
