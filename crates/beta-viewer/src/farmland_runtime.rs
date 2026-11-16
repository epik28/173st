//! Bounded farmland random-tick adapter for loaded scene cells.
//!
//! The caller supplies the native rain-at-position result, selects tick targets,
//! and applies the returned change with the appropriate world notifications.
//! An unknown neighbor aborts before consuming RNG; this is a conservative
//! viewer policy rather than native unloaded-chunk behavior.
use beta_core::{
    block::BlockScene,
    farmland_tick::{self, FarmlandChange, FarmlandEnvironment},
    java_random::JavaRandom,
};

/// Return `None` when the scene cannot safely evaluate this callback.
/// `Some(Unchanged)` is a supported native callback that produced no change.
pub fn tick(
    scene: &BlockScene,
    (x, y, z): (i32, i32, i32),
    rain_above: bool,
    rng: &mut JavaRandom,
) -> Option<FarmlandChange> {
    tick_with_rain(scene, (x, y, z), Some(rain_above), rng)
}

/// Run only callbacks whose outcome does not depend on unknown weather.
pub fn tick_known_water(
    scene: &BlockScene,
    pos: (i32, i32, i32),
    rng: &mut JavaRandom,
) -> Option<FarmlandChange> {
    tick_with_rain(scene, pos, None, rng)
}

fn tick_with_rain(
    scene: &BlockScene,
    (x, y, z): (i32, i32, i32),
    rain_above: Option<bool>,
    rng: &mut JavaRandom,
) -> Option<FarmlandChange> {
    if !(0..=126).contains(&y) {
        return None;
    }
    let center = scene.block(x, y, z).ok()??;
    if center.id != 60 || center.metadata > 7 {
        return None;
    }
    let above = scene.block(x, y + 1, z).ok()??;
    let mut water_nearby = false;
    let mut unknown = false;
    'water_search: for dx in -4_i32..=4 {
        for dz in -4_i32..=4 {
            let px = x.checked_add(dx)?;
            let pz = z.checked_add(dz)?;
            for py in y..=y + 1 {
                match scene.block(px, py, pz) {
                    Ok(Some(cell)) if matches!(cell.id, 8 | 9) => {
                        water_nearby = true;
                        break 'water_search;
                    }
                    Ok(Some(_)) => {}
                    _ => unknown = true,
                }
            }
        }
    }
    // A known water block makes every other cell irrelevant to hydration.
    if !water_nearby && (rain_above.is_none() || unknown && rain_above != Some(true)) {
        return None;
    }
    Some(farmland_tick::tick(
        FarmlandEnvironment {
            moisture: center.metadata,
            water_nearby,
            rain_above: rain_above.unwrap_or(false),
            wheat_above: above.id == 59,
        },
        rng,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        block::{BlockSceneBounds, BlockSceneChunk},
        chunk::{BlockData, ChunkData},
    };

    fn scene(moisture: u8, water: Option<(u8, u8, u8, u8)>, wheat: bool) -> BlockScene {
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 60,
                metadata: moisture,
                ..BlockData::default()
            },
        )
        .unwrap();
        if wheat {
            data.set(
                8,
                11,
                8,
                BlockData {
                    id: 59,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        if let Some((x, y, z, id)) = water {
            data.set(
                x,
                y,
                z,
                BlockData {
                    id,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap()
    }

    #[test]
    fn native_fixture_transitions_and_rng_on_loaded_scene() {
        let fixture = include_str!("../../../tests/fixtures/farmland_tick/native.tsv");
        let mut count = 0;
        for line in fixture.lines().skip(1) {
            let f: Vec<u8> = line.split('\t').map(|s| s.parse().unwrap()).collect();
            let water = match f[1] {
                0 => None,
                1 => Some((8, 10, 8, 9)), // fixture puts water at farmland center: cannot do so in a real scene
                2 => Some((12, 10, 8, 9)),
                3 => Some((4, 10, 8, 8)),
                4 => Some((13, 10, 8, 9)),
                5 => Some((8, 12, 8, 9)),
                6 => Some((8, 11, 8, 9)),
                _ => unreachable!(),
            };
            // Real block storage cannot simultaneously contain farmland/water or
            // wheat/water. The original oracle uses independent mock answers.
            if f[1] == 1 || (f[1] == 6 && f[3] != 0) {
                continue;
            }
            let scene = scene(f[0], water, f[3] != 0);
            let seed = (0..100)
                .find(|&seed| {
                    JavaRandom::new(seed).next_int_bound(5).unwrap()
                        == if f[4] != 0 { 0 } else { 1 }
                })
                .unwrap();
            let mut actual = JavaRandom::new(seed);
            let mut expected = actual;
            let change = tick(&scene, (8, 10, 8), f[2] != 0, &mut actual).unwrap();
            let (id, moisture) = match change {
                FarmlandChange::Unchanged => (60, f[0]),
                FarmlandChange::Moisture(m) => (60, m),
                FarmlandChange::Dirt => (3, f[0]),
            };
            assert_eq!((id, moisture), (f[5], f[6]), "{line}");
            expected.next_int_bound(5).unwrap();
            assert_eq!(actual, expected, "{line}");
            count += 1;
        }
        assert_eq!(count, 352);
    }

    #[test]
    fn unknown_weather_only_allows_known_water_callbacks() {
        let dry = scene(2, None, false);
        let mut rng = JavaRandom::new(17);
        let before = rng;
        assert_eq!(tick_known_water(&dry, (8, 10, 8), &mut rng), None);
        assert_eq!(rng, before);
        let wet = scene(2, Some((12, 10, 8, 9)), false);
        let mut expected = rng;
        let expected_change = farmland_tick::tick(
            FarmlandEnvironment {
                moisture: 2,
                water_nearby: true,
                rain_above: false,
                wheat_above: false,
            },
            &mut expected,
        );
        assert_eq!(
            tick_known_water(&wet, (8, 10, 8), &mut rng),
            Some(expected_change)
        );
        assert_eq!(rng, expected);
    }

    #[test]
    fn unknown_neighbors_abort_without_rng_but_known_water_allows_tick() {
        let mut data = ChunkData::new();
        data.set(
            0,
            10,
            8,
            BlockData {
                id: 60,
                metadata: 1,
                ..BlockData::default()
            },
        )
        .unwrap();
        let make = |data| {
            BlockScene::new(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            )
            .unwrap()
        };
        let mut rng = JavaRandom::new(5);
        let before = rng;
        assert_eq!(tick(&make(data.clone()), (0, 10, 8), false, &mut rng), None);
        assert_eq!(rng, before);
        data.set(
            1,
            10,
            8,
            BlockData {
                id: 8,
                ..BlockData::default()
            },
        )
        .unwrap();
        assert!(tick(&make(data), (0, 10, 8), false, &mut rng).is_some());
    }
}
