//! Native wooden-door activation on a bounded two-cell snapshot.
use beta_core::chunk::BlockData;

pub fn activate(
    id: u8,
    clicked_top: bool,
    lower: Option<BlockData>,
    upper: Option<BlockData>,
) -> (Option<BlockData>, Option<BlockData>) {
    if id != 64 {
        return (lower, upper);
    }
    let Some(mut bottom) = lower.filter(|b| b.id == id) else {
        return (lower, upper);
    };
    if clicked_top && upper.is_none_or(|b| b.id != id) {
        return (lower, upper);
    }
    bottom.metadata ^= 4;
    let top = upper.map(|mut b| {
        if b.id == id {
            b.metadata = bottom.metadata + 8;
        }
        b
    });
    (Some(bottom), top)
}

/// Remove a clicked half and its matching adjacent half, retaining stored light.
pub fn destroy(clicked: BlockData, other: Option<BlockData>) -> (BlockData, Option<BlockData>) {
    let mut air = clicked;
    air.id = 0;
    air.metadata = 0;
    let adjacent = other.map(|mut block| {
        if block.id == clicked.id {
            block.id = 0;
            block.metadata = 0;
        }
        block
    });
    (air, adjacent)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destroy_pair_matches_native_neighbors_and_preserves_light() {
        for line in include_str!("../../../tests/fixtures/door_break/native.tsv").lines() {
            let f: Vec<_> = line.split('\t').collect();
            let id: u8 = f[0].parse().unwrap();
            let metadata: u8 = f[1].parse().unwrap();
            let top = f[2] == "1";
            let pair = f[3] == "1";
            let clicked = BlockData {
                id,
                metadata: metadata + if top { 8 } else { 0 },
                block_light: 3,
                sky_light: 9,
            };
            let other = pair.then_some(BlockData {
                id,
                metadata: metadata + if top { 0 } else { 8 },
                block_light: 2,
                sky_light: 11,
            });
            let (a, b) = destroy(clicked, other);
            let (lower, upper) = if top {
                (b.map_or(0, |v| v.id), a.id)
            } else {
                (a.id, b.map_or(0, |v| v.id))
            };
            assert_eq!(
                (lower, upper),
                (f[4].parse().unwrap(), f[5].parse().unwrap()),
                "{line}"
            );
            assert_eq!((a.block_light, a.sky_light), (3, 9));
            if let Some(b) = b {
                assert_eq!((b.block_light, b.sky_light), (2, 11));
            }
        }
        let clicked = BlockData {
            id: 64,
            ..Default::default()
        };
        let other = BlockData {
            id: 71,
            ..Default::default()
        };
        assert_eq!(destroy(clicked, Some(other)).1, Some(other));
    }

    #[test]
    fn destroyed_door_pair_is_removed_through_relight() {
        use beta_core::block::{BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS};
        use beta_core::chunk::ChunkData;
        let lower = BlockData {
            id: 64,
            metadata: 1,
            block_light: 0,
            sky_light: 15,
        };
        let upper = BlockData {
            id: 64,
            metadata: 9,
            block_light: 0,
            sky_light: 15,
        };
        let mut chunk = ChunkData::new();
        chunk.set(8, 64, 8, lower).unwrap();
        chunk.set(8, 65, 8, upper).unwrap();
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk,
            }],
        )
        .unwrap();
        let (a, b) = destroy(upper, Some(lower));
        let edit = scene
            .apply_block_states(&[((8, 65, 8), a), ((8, 64, 8), b.unwrap())])
            .unwrap()
            .unwrap();
        assert_eq!(edit.additional_changed.len(), 1);
        for position in [(8, 64, 8), (8, 65, 8)] {
            scene
                .relight(position, MAX_RELIGHT_CELLS, |id, _| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                })
                .unwrap();
        }
        assert_eq!(scene.block(8, 64, 8).unwrap().unwrap().id, 0);
        assert_eq!(scene.block(8, 65, 8).unwrap().unwrap().id, 0);
    }

    #[test]
    fn two_halves_survive_atomic_update_and_relight() {
        use beta_core::block::{BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS};
        use beta_core::chunk::ChunkData;
        let lower = BlockData {
            id: 64,
            metadata: 1,
            block_light: 3,
            sky_light: 12,
        };
        let upper = BlockData {
            id: 64,
            metadata: 9,
            block_light: 2,
            sky_light: 11,
        };
        let mut chunk = ChunkData::new();
        chunk.set(8, 64, 8, lower).unwrap();
        chunk.set(8, 65, 8, upper).unwrap();
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk,
            }],
        )
        .unwrap();
        let (a, b) = activate(64, false, Some(lower), Some(upper));
        let edit = scene
            .apply_block_states(&[((8, 64, 8), a.unwrap()), ((8, 65, 8), b.unwrap())])
            .unwrap()
            .unwrap();
        assert_eq!(edit.additional_changed.len(), 1);
        for position in [(8, 64, 8), (8, 65, 8)] {
            scene
                .relight(position, MAX_RELIGHT_CELLS, |id, _| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                })
                .unwrap();
        }
        assert_eq!(scene.block(8, 64, 8).unwrap().unwrap().metadata, 5);
        assert_eq!(scene.block(8, 65, 8).unwrap().unwrap().metadata, 13);
    }

    #[test]
    fn activation_matches_native_both_halves_and_missing_pairs() {
        let data = include_str!("../../../tests/fixtures/door_use/native.tsv");
        for line in data.lines() {
            let f: Vec<_> = line.split('\t').collect();
            let id: u8 = f[0].parse().unwrap();
            let meta: u8 = f[1].parse().unwrap();
            let top = f[2] == "1";
            let pair = f[3] == "1";
            let bottom = (!top || pair).then_some(BlockData {
                id,
                metadata: meta,
                ..Default::default()
            });
            let upper = (top || pair).then_some(BlockData {
                id,
                metadata: meta + 8,
                ..Default::default()
            });
            let (a, b) = activate(id, top, bottom, upper);
            if let Some(a) = a {
                assert_eq!(a.metadata, f[5].parse::<u8>().unwrap(), "{line}");
            }
            if let Some(b) = b {
                assert_eq!(b.metadata, f[6].parse::<u8>().unwrap(), "{line}");
            }
        }
    }
}
