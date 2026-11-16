//! Conservative loaded-scene adapter for native leaf-removal marking.
use beta_core::{block::BlockScene, chunk::BlockData, leaf_leaf_mark};

type MarkedLeaf = ((i32, i32, i32), BlockData);

/// Plan metadata updates after an ID18 leaf has already been removed.
/// Missing ±2 chunks follow the native early return; values outside this
/// viewer's vertical block storage are conservatively left unhandled.
pub fn mark_leaves(scene: &BlockScene, (x, y, z): (i32, i32, i32)) -> Option<Vec<MarkedLeaf>> {
    if !(2..=125).contains(&y) {
        return Some(Vec::new());
    }
    let mut loaded = true;
    for dx in -2_i32..=2 {
        for dz in -2_i32..=2 {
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
    let marks = leaf_leaf_mark::plan((x, y, z), loaded, |(x, y, z)| {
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
    fn removal_marks_neighbors_preserves_species_and_all_lighting() {
        let mut data = ChunkData::new();
        for (x, z, metadata) in [(8, 8, 0), (9, 8, 6), (9, 9, 9), (10, 8, 2)] {
            data.set(
                x,
                64,
                z,
                BlockData {
                    id: 18,
                    metadata,
                    sky_light: 7,
                    block_light: 4,
                },
            )
            .unwrap();
        }
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let mut air = scene.block(8, 64, 8).unwrap().unwrap();
        air.id = 0;
        scene.apply_block_states(&[((8, 64, 8), air)]).unwrap();
        let marks = mark_leaves(&scene, (8, 64, 8)).unwrap();
        assert_eq!(
            marks
                .iter()
                .map(|(p, b)| (*p, b.metadata, b.sky_light, b.block_light))
                .collect::<Vec<_>>(),
            vec![((9, 64, 8), 14, 7, 4), ((9, 64, 9), 9, 7, 4)]
        );
        scene.apply_block_states(&marks).unwrap();
        assert_eq!(scene.block(10, 64, 8).unwrap().unwrap().metadata, 2);
        assert_eq!(scene.block(9, 64, 8).unwrap().unwrap().metadata, 14);
    }
    #[test]
    fn missing_neighborhood_and_vertical_edges_do_not_apply_partial_marks() {
        let scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            }],
        )
        .unwrap();
        assert!(mark_leaves(&scene, (0, 64, 0)).unwrap().is_empty());
        assert!(mark_leaves(&scene, (8, 1, 8)).unwrap().is_empty());
        assert!(mark_leaves(&scene, (8, 126, 8)).unwrap().is_empty());
        assert!(mark_leaves(&scene, (i32::MAX, 64, 8)).is_none());
    }
}
