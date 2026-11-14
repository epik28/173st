//! Native wheat survival and growth once the world selects a random tick.
//! Scheduling random ticks, crop drops, and updating world cells are separate.
use crate::java_random::JavaRandom;

#[derive(Debug, Clone, Copy)]
pub struct CropEnvironment {
    /// Farmland moisture, or `None` for a non-farmland block, ordered x then z.
    pub soil: [Option<u8>; 9],
    /// Presence of wheat at the same level, ordered x then z.
    pub neighbors: [bool; 9],
    pub light_at_crop: u8,
    pub sees_sky: bool,
    pub light_above: u8,
}

pub fn survives(env: &CropEnvironment) -> bool {
    (env.light_at_crop >= 8 || env.sees_sky) && env.soil[4].is_some()
}

/// The result and order match the native f32 arithmetic in `ni.i`.
pub fn growth_factor(env: &CropEnvironment) -> f32 {
    let mut factor = 1.0;
    for x in 0..3 {
        for z in 0..3 {
            let mut value = match env.soil[x * 3 + z] {
                None => 0.0,
                Some(0) => 1.0,
                Some(_) => 3.0,
            };
            if x != 1 || z != 1 {
                value /= 4.0;
            }
            factor += value;
        }
    }
    let diagonal = env.neighbors[0] || env.neighbors[2] || env.neighbors[6] || env.neighbors[8];
    let x_axis = env.neighbors[1] || env.neighbors[7];
    let z_axis = env.neighbors[3] || env.neighbors[5];
    if diagonal || (x_axis && z_axis) {
        factor /= 2.0;
    }
    factor
}

/// The native RNG bound, or `None` when no random draw occurs. Caller must
/// first apply survival/removal; the original block can still continue its tick.
pub fn growth_bound(env: &CropEnvironment, age: u8) -> Option<i32> {
    (env.light_above >= 9 && age < 7).then(|| (100.0_f32 / growth_factor(env)) as i32)
}

pub fn random_tick_age(env: &CropEnvironment, age: u8, rng: &mut JavaRandom) -> u8 {
    let Some(bound) = growth_bound(env, age) else {
        return age;
    };
    if rng
        .next_int_bound(bound)
        .expect("valid native growth bound")
        == 0
    {
        age + 1
    } else {
        age
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_and_survival_match_native_controlled_rng() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/crop_growth/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let parse = |i: usize| f[i].parse::<u8>().unwrap();
            let soil = parse(0);
            let neighbor = parse(1);
            let mut env = CropEnvironment {
                soil: [None; 9],
                neighbors: [false; 9],
                light_at_crop: parse(3),
                sees_sky: parse(4) != 0,
                light_above: parse(5),
            };
            env.soil[4] = match soil {
                0 => None,
                1 => Some(0),
                _ => Some(1),
            };
            if soil >= 3 {
                env.soil = [Some(if soil == 3 { 0 } else { 7 }); 9];
            }
            if neighbor == 1 {
                env.neighbors[1] = true;
            }
            if neighbor == 2 {
                env.neighbors[1] = true;
                env.neighbors[3] = true;
            }
            if neighbor == 3 {
                env.neighbors[0] = true;
            }
            assert_eq!(survives(&env), parse(7) != 0, "{row}");
            assert_eq!(
                growth_factor(&env).to_bits(),
                u32::from_str_radix(f[8], 16).unwrap(),
                "{row}"
            );
            if survives(&env) {
                let bound = growth_bound(&env, parse(2));
                assert_eq!(bound.unwrap_or(-1), f[9].parse::<i32>().unwrap(), "{row}");
                let expected = if bound.is_some() && parse(6) != 0 {
                    parse(2) + 1
                } else {
                    parse(2)
                };
                assert_eq!(expected, parse(10), "{row}");
            }
            count += 1;
        }
        assert_eq!(count, 2880);
    }
}
