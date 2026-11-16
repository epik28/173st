//! Conservative loaded-scene adapter for native log-removal leaf marking.
use beta_core::{block::BlockScene, chunk::BlockData, log_leaf_mark};

type MarkedLeaf = ((i32, i32, i32), BlockData);

pub fn mark_leaves(scene: &BlockScene, (x, y, z): (i32, i32, i32)) -> Option<Vec<MarkedLeaf>> {
    if !(5..=122).contains(&y) {
        return Some(Vec::new());
    }
    let mut loaded = true;
    for dx in -5_i32..=5 {
        for dz in -5_i32..=5 {
            let (Some(wx), Some(wz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                return None;
            };
            if scene.block(wx, y, wz).ok().flatten().is_none() {
                loaded = false;
                break;
            }
        }
        if !loaded {
            break;
        }
    }
    let marks = log_leaf_mark::plan((x, y, z), loaded, |(x, y, z)| {
        let b = scene.block(x, y, z).ok().flatten()?;
        Some((b.id, b.metadata))
    })?;
    marks
        .into_iter()
        .map(|(pos, metadata)| {
            let mut state = scene.block(pos.0, pos.1, pos.2).ok().flatten()?;
            state.metadata = metadata;
            Some((pos, state))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::block::{BlockSceneBounds, BlockSceneChunk};
    use beta_core::chunk::ChunkData;
    #[test]
    fn marking_preserves_leaf_species_and_requires_loaded_neighborhood() {
        let mut data = ChunkData::new();
        for (x, z, metadata) in [(8, 8, 1), (9, 8, 6), (10, 8, 9)] {
            data.set(
                x,
                64,
                z,
                BlockData {
                    id: 18,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        let scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let marks = mark_leaves(&scene, (8, 64, 8)).unwrap();
        assert_eq!(
            marks
                .iter()
                .map(|(p, b)| (*p, b.metadata))
                .collect::<Vec<_>>(),
            vec![((8, 64, 8), 9), ((9, 64, 8), 14)]
        );
        assert!(mark_leaves(&scene, (0, 64, 0)).unwrap().is_empty());
    }

    #[test]
    fn removed_log_marks_leaf_that_then_decays_without_support() {
        let mut data = ChunkData::new();
        data.set(
            8,
            64,
            8,
            BlockData {
                id: 17,
                ..BlockData::default()
            },
        )
        .unwrap();
        data.set(
            9,
            64,
            8,
            BlockData {
                id: 18,
                metadata: 2,
                ..BlockData::default()
            },
        )
        .unwrap();
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let mut air = scene.block(8, 64, 8).unwrap().unwrap();
        air.id = 0;
        scene.apply_block_states(&[((8, 64, 8), air)]).unwrap();
        let marks = mark_leaves(&scene, (8, 64, 8)).unwrap();
        scene.apply_block_states(&marks).unwrap();
        assert_eq!(scene.block(9, 64, 8).unwrap().unwrap().metadata, 10);
        assert_eq!(
            crate::leaf_runtime::tick(&scene, (9, 64, 8)),
            beta_core::leaf_decay::LeafTick::Decay
        );
    }
}
