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

#[cfg(test)]
mod tests {
    use super::*;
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
