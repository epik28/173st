//! Farmland neighbor update for a block placed directly above it.
//!
//! This adapter prepares one metadata/ID edit only. The caller must publish the
//! edit atomically with the triggering block and perform light and mesh updates.
use beta_core::{block::BlockScene, chunk::BlockData};

/// Native Beta 1.7.3 material solidity, captured from the farmland callback.
/// Unknown/unregistered block IDs are rejected rather than assumed air.
pub fn material_is_solid(id: u8) -> Option<bool> {
    Some(match id {
        1..=5
        | 7
        | 12..=26
        | 29
        | 30
        | 33..=36
        | 41..=49
        | 52..=54
        | 56..=58
        | 60..=64
        | 67
        | 68
        | 70..=74
        | 79..=82
        | 84..=89
        | 91
        | 92
        | 95
        | 96 => true,
        0
        | 6
        | 8..=11
        | 27
        | 28
        | 31
        | 32
        | 37..=40
        | 50
        | 51
        | 55
        | 59
        | 65
        | 66
        | 69
        | 75..=78
        | 83
        | 90
        | 93
        | 94 => false,
        _ => return None,
    })
}

/// Inspect the farmland after the triggering neighbor block change. `None`
/// means an unloaded/unknown state; `Some(None)` means native leaves it alone.
pub fn cover_edit(scene: &BlockScene, (x, y, z): (i32, i32, i32)) -> Option<Option<BlockData>> {
    if !(0..=126).contains(&y) {
        return None;
    }
    let mut farmland = scene.block(x, y, z).ok()??;
    if farmland.id != 60 {
        return Some(None);
    }
    let above = scene.block(x, y + 1, z).ok()??;
    if !material_is_solid(above.id)? {
        return Some(None);
    }
    farmland.id = 3;
    farmland.metadata = 0;
    Some(Some(farmland))
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        block::{BlockSceneBounds, BlockSceneChunk},
        chunk::ChunkData,
    };
    #[test]
    fn every_material_matches_native_neighbor_callback() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/farmland_cover/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(
                material_is_solid(f[0].parse().unwrap()),
                Some(f[3] == "true"),
                "{row}"
            );
            count += 1;
        }
        assert_eq!(count, 582);
        assert_eq!(material_is_solid(255), None);
    }
    #[test]
    fn loaded_solid_cover_turns_farmland_to_dirt_without_changing_light() {
        let mut data = ChunkData::new();
        data.set(
            8,
            64,
            8,
            BlockData {
                id: 60,
                metadata: 7,
                sky_light: 11,
                block_light: 4,
            },
        )
        .unwrap();
        data.set(
            8,
            65,
            8,
            BlockData {
                id: 1,
                ..BlockData::default()
            },
        )
        .unwrap();
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        assert_eq!(
            cover_edit(&scene, (8, 64, 8)),
            Some(Some(BlockData {
                id: 3,
                metadata: 0,
                sky_light: 11,
                block_light: 4
            }))
        );
        let mut above = scene.block(8, 65, 8).unwrap().unwrap();
        above.id = 59;
        scene.apply_block_states(&[((8, 65, 8), above)]).unwrap();
        assert_eq!(cover_edit(&scene, (8, 64, 8)), Some(None));
        assert_eq!(cover_edit(&scene, (16, 64, 8)), None);
    }
}
