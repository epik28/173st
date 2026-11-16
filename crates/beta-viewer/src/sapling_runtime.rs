//! A bounded first growth stage for loaded birch saplings.
//!
//! This does not generate trees: mature saplings are left untouched until the
//! generator's light and neighbor side effects can be published correctly.
//! The caller remains responsible for scheduling and applying the metadata.
use beta_core::{
    block::BlockScene,
    java_random::JavaRandom,
    sapling_tick::{self, SaplingTick},
};

/// Returns new metadata when an immature birch sapling grows one stage.
/// Unknown cells, unsupported soil and unhandled mature/species variants are
/// skipped without consuming the RNG. Light uses the viewer's sky subtraction.
pub fn immature_birch_tick(
    scene: &BlockScene,
    (x, y, z): (i32, i32, i32),
    sky_subtraction: u8,
    rng: &mut JavaRandom,
) -> Option<u8> {
    if !(1..=126).contains(&y) {
        return None;
    }
    let sapling = scene.block(x, y, z).ok()??;
    if sapling.id != 6 || sapling.metadata != 2 {
        return None;
    }
    let soil = scene.block(x, y - 1, z).ok()??;
    if !matches!(soil.id, 2 | 3 | 60) {
        return None;
    }
    let light = |cell: beta_core::chunk::BlockData| {
        cell.block_light
            .max(cell.sky_light.saturating_sub(sky_subtraction))
    };
    // The native plant-survival callback executes first. Limit this adapter to
    // lit plants rather than guessing whether a shaded one can see the sky.
    if light(sapling) < 8 {
        return None;
    }
    let above = scene.block(x, y + 1, z).ok()??;
    match sapling_tick::random_tick(false, sapling.metadata, light(above), rng) {
        SaplingTick::SetMetadata(metadata) => Some(metadata),
        SaplingTick::Unchanged => None,
        SaplingTick::GenerateTree => unreachable!("only immature saplings are selected"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        block::{BlockSceneBounds, BlockSceneChunk},
        chunk::{BlockData, ChunkData},
    };

    fn scene(metadata: u8, support: u8, light: u8) -> BlockScene {
        let mut chunk = ChunkData::new();
        for (y, state) in [
            (
                63,
                BlockData {
                    id: support,
                    ..BlockData::default()
                },
            ),
            (
                64,
                BlockData {
                    id: 6,
                    metadata,
                    sky_light: light,
                    ..BlockData::default()
                },
            ),
            (
                65,
                BlockData {
                    sky_light: light,
                    ..BlockData::default()
                },
            ),
        ] {
            chunk.set(8, y, 8, state).unwrap();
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
    fn lit_birch_matches_native_stage_and_rng() {
        let world = scene(2, 3, 15);
        let mut grew = false;
        for seed in 0..200 {
            let mut actual_rng = JavaRandom::new(seed);
            let mut expected_rng = actual_rng;
            let expected = match sapling_tick::random_tick(false, 2, 15, &mut expected_rng) {
                SaplingTick::SetMetadata(value) => Some(value),
                _ => None,
            };
            let actual = immature_birch_tick(&world, (8, 64, 8), 0, &mut actual_rng);
            assert_eq!(actual, expected);
            assert_eq!(actual_rng, expected_rng);
            grew |= actual == Some(10);
        }
        assert!(grew);
    }

    #[test]
    fn unhandled_saplings_are_left_untouched_without_rng_draws() {
        for world in [
            scene(10, 3, 15),
            scene(0, 3, 15),
            scene(2, 1, 15),
            scene(2, 3, 0),
        ] {
            let mut rng = JavaRandom::new(4);
            let before = rng;
            assert_eq!(immature_birch_tick(&world, (8, 64, 8), 0, &mut rng), None);
            assert_eq!(rng, before);
        }
        let world = scene(2, 3, 15);
        let mut rng = JavaRandom::new(4);
        let before = rng;
        assert_eq!(immature_birch_tick(&world, (16, 64, 8), 0, &mut rng), None);
        assert_eq!(rng, before);
    }
}
