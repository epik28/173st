//! Conservative leaf random tick on a fully loaded viewer neighborhood.
use beta_core::{
    block::BlockScene,
    leaf_decay::{self, LeafTick},
};

/// Evaluate only loaded leaves with the native check bit set. Any unavailable
/// cell in the enclosing five-block neighborhood prevents a destructive edit.
pub fn tick(scene: &BlockScene, (x, y, z): (i32, i32, i32)) -> LeafTick {
    let Some(center) = scene.block(x, y, z).ok().flatten() else {
        return LeafTick::IncompleteNeighborhood;
    };
    if center.id != 18 || center.metadata & 8 == 0 {
        return LeafTick::Unchanged;
    }
    for dx in -5_i32..=5 {
        for dz in -5_i32..=5 {
            let (Some(wx), Some(wz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                return LeafTick::IncompleteNeighborhood;
            };
            // Scene storage covers the full native height in each loaded chunk.
            if scene.block(wx, y, wz).ok().flatten().is_none() {
                return LeafTick::IncompleteNeighborhood;
            }
        }
    }
    if !(5..=122).contains(&y) {
        return LeafTick::IncompleteNeighborhood;
    }
    leaf_decay::random_tick(center.metadata, true, |dx, dy, dz| {
        scene
            .block(x.checked_add(dx)?, y.checked_add(dy)?, z.checked_add(dz)?)
            .ok()
            .flatten()
            .map(|b| b.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::block::{BlockSceneBounds, BlockSceneChunk};
    use beta_core::chunk::{BlockData, ChunkData};
    fn scene(log: bool) -> BlockScene {
        let mut chunk = ChunkData::new();
        chunk
            .set(
                8,
                64,
                8,
                BlockData {
                    id: 18,
                    metadata: 9,
                    ..BlockData::default()
                },
            )
            .unwrap();
        if log {
            chunk
                .set(
                    9,
                    64,
                    8,
                    BlockData {
                        id: 17,
                        ..BlockData::default()
                    },
                )
                .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk,
            }],
        )
        .unwrap()
    }
    #[test]
    fn leaf_tick_preserves_loaded_neighborhood_safety() {
        assert_eq!(tick(&scene(true), (8, 64, 8)), LeafTick::ClearCheckBit(1));
        assert_eq!(tick(&scene(false), (8, 64, 8)), LeafTick::Decay);
        assert_eq!(tick(&scene(false), (0, 64, 0)), LeafTick::Unchanged);
        let mut edge = ChunkData::new();
        edge.set(
            0,
            64,
            0,
            BlockData {
                id: 18,
                metadata: 8,
                ..BlockData::default()
            },
        )
        .unwrap();
        let edge = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: edge,
            }],
        )
        .unwrap();
        assert_eq!(tick(&edge, (0, 64, 0)), LeafTick::IncompleteNeighborhood);
    }
}
