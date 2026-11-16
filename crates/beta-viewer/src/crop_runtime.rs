//! Bounded wheat growth using already loaded scene cells.
//!
//! Only crops confirmed alive by light >= 8 and farmland support are handled.
//! Unknown/unloaded cells and low-light survival are left for a fuller world tick.
use beta_core::{
    block::BlockScene,
    crop_growth::{self, CropEnvironment},
    java_random::JavaRandom,
};

pub fn growth_age(
    scene: &BlockScene,
    (x, y, z): (i32, i32, i32),
    sky_subtraction: u8,
    rng: &mut JavaRandom,
) -> Option<u8> {
    if !(1..=126).contains(&y) {
        return None;
    }
    let center = scene.block(x, y, z).ok()??;
    if center.id != 59 || center.metadata > 7 {
        return None;
    }
    let light = |cell: beta_core::chunk::BlockData| {
        cell.block_light
            .max(cell.sky_light.saturating_sub(sky_subtraction))
    };
    let light_at_crop = light(center);
    if light_at_crop < 8 {
        return None;
    }
    let light_above = light(scene.block(x, y + 1, z).ok()??);
    let mut soil = [None; 9];
    let mut neighbors = [false; 9];
    for dx in -1..=1 {
        for dz in -1..=1 {
            let px = x.checked_add(dx)?;
            let pz = z.checked_add(dz)?;
            let ground = scene.block(px, y - 1, pz).ok()??;
            let crop = scene.block(px, y, pz).ok()??;
            let index = ((dx + 1) * 3 + dz + 1) as usize;
            if ground.id == 60 {
                if ground.metadata > 7 {
                    return None;
                }
                soil[index] = Some(ground.metadata);
            }
            neighbors[index] = crop.id == 59;
        }
    }
    soil[4]?;
    let env = CropEnvironment {
        soil,
        neighbors,
        light_at_crop,
        sees_sky: false,
        light_above,
    };
    let next = crop_growth::random_tick_age(&env, center.metadata, rng);
    (next != center.metadata).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        block::{BlockSceneBounds, BlockSceneChunk},
        chunk::{BlockData, ChunkData},
    };

    #[test]
    fn loaded_lit_crop_uses_native_growth_and_preserves_rng_when_unsupported() {
        let mut data = ChunkData::new();
        data.set(
            8,
            63,
            8,
            BlockData {
                id: 60,
                metadata: 7,
                ..BlockData::default()
            },
        )
        .unwrap();
        data.set(
            8,
            64,
            8,
            BlockData {
                id: 59,
                metadata: 2,
                sky_light: 15,
                ..BlockData::default()
            },
        )
        .unwrap();
        data.set(
            8,
            65,
            8,
            BlockData {
                sky_light: 15,
                ..BlockData::default()
            },
        )
        .unwrap();
        let scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let mut found = false;
        for seed in 0..200 {
            let mut actual = JavaRandom::new(seed);
            let mut expected = actual;
            let env = CropEnvironment {
                soil: [None, None, None, None, Some(7), None, None, None, None],
                neighbors: [false, false, false, false, true, false, false, false, false],
                light_at_crop: 15,
                sees_sky: false,
                light_above: 15,
            };
            let age = crop_growth::random_tick_age(&env, 2, &mut expected);
            assert_eq!(
                growth_age(&scene, (8, 64, 8), 0, &mut actual),
                (age != 2).then_some(age)
            );
            assert_eq!(actual.next_int(), expected.next_int());
            found |= age == 3;
        }
        assert!(found);
        let mut rng = JavaRandom::new(0);
        let mut before = rng;
        assert_eq!(growth_age(&scene, (0, 64, 0), 0, &mut rng), None);
        assert_eq!(rng.next_int(), before.next_int());
    }
}
