//! The random hydration tick of Beta farmland, independent of world storage.
use crate::java_random::JavaRandom;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarmlandEnvironment {
    pub moisture: u8,
    /// Water material within x/z ±4 and y in [farmland_y, farmland_y + 1].
    pub water_nearby: bool,
    /// The world's native rain-at-position check for the block above.
    pub rain_above: bool,
    /// Wheat block directly above the farmland.
    pub wheat_above: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FarmlandChange {
    Unchanged,
    Moisture(u8),
    Dirt,
}

/// One block callback. The `nextInt(5)` draw occurs even when no change follows.
pub fn tick(env: FarmlandEnvironment, rng: &mut JavaRandom) -> FarmlandChange {
    transition(env, rng.next_int_bound(5).expect("positive bound") == 0)
}

fn transition(env: FarmlandEnvironment, selected: bool) -> FarmlandChange {
    if !selected {
        FarmlandChange::Unchanged
    } else if env.water_nearby || env.rain_above {
        FarmlandChange::Moisture(7)
    } else if env.moisture > 0 {
        FarmlandChange::Moisture(env.moisture - 1)
    } else if env.wheat_above {
        FarmlandChange::Unchanged
    } else {
        FarmlandChange::Dirt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_native_random_tick_transitions() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/farmland_tick/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<u8> = row.split('\t').map(|v| v.parse().unwrap()).collect();
            let env = FarmlandEnvironment {
                moisture: f[0],
                water_nearby: matches!(f[1], 1..=3 | 6),
                rain_above: f[2] != 0,
                wheat_above: f[3] != 0,
            };
            let result = transition(env, f[4] != 0);
            let (id, moisture) = match result {
                FarmlandChange::Unchanged => (60, env.moisture),
                FarmlandChange::Moisture(value) => (60, value),
                FarmlandChange::Dirt => (3, env.moisture),
            };
            assert_eq!((id, moisture, f[7], f[8]), (f[5], f[6], 1, 5), "{row}");
            count += 1;
        }
        assert_eq!(count, 448);
    }

    #[test]
    fn consumes_exactly_one_bound_five_world_draw() {
        let env = FarmlandEnvironment {
            moisture: 0,
            water_nearby: false,
            rain_above: false,
            wheat_above: false,
        };
        for seed in 0..100 {
            let mut actual = JavaRandom::new(seed);
            let mut expected = actual;
            let selected = expected.next_int_bound(5).unwrap() == 0;
            assert_eq!(tick(env, &mut actual), transition(env, selected));
            assert_eq!(actual, expected);
        }
    }
}
