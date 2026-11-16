use beta_core::{java_random::JavaRandom, wheat_drop};

/// Native callback positions for a changed block, in Beta 1.7.3 order.
pub const NEIGHBOR_OFFSETS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheatNeighbor {
    pub metadata: u8,
    pub supported_by_farmland: bool,
    pub alive: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheatEffect {
    pub index: usize,
    pub removed: bool,
    pub drops: Vec<u16>,
}

/// Resolve only loaded wheat neighbors, in native order. `alive` must be computed
/// from the caller's native-equivalent farmland and light/sky visibility data.
pub fn resolve(neighbors: [Option<WheatNeighbor>; 6], rng: &mut JavaRandom) -> Vec<WheatEffect> {
    let mut out = Vec::new();
    for (index, neighbor) in neighbors.into_iter().enumerate() {
        let Some(crop) = neighbor else { continue };
        if crop.supported_by_farmland && crop.alive {
            continue;
        }
        let mut drops = Vec::new();
        let _ = wheat_drop::harvest_with(crop.metadata, rng, |id, random| {
            drops.push(id);
            // Native item entity placement consumes three world RNG floats per stack.
            for _ in 0..3 {
                random.next_float();
            }
        });
        out.push(WheatEffect {
            index,
            removed: true,
            drops,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_matches_callback_order_drops_and_rng_for_all_seeds() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/bonemeal_neighbors/native.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
        {
            let f: Vec<_> = line.split('\t').collect();
            let seed: i64 = f[0].parse().unwrap();
            let actual_states: Vec<_> = f[2].split(';').collect();
            assert_eq!(actual_states, ["0:0", "59:7", "60:7", "0:0", "0:0", "0:0"]);
            let crops = [
                Some(WheatNeighbor {
                    metadata: 0,
                    supported_by_farmland: false,
                    alive: false,
                }),
                Some(WheatNeighbor {
                    metadata: 7,
                    supported_by_farmland: true,
                    alive: true,
                }),
                None, // -Y is the target's farmland block
                Some(WheatNeighbor {
                    metadata: 2,
                    supported_by_farmland: false,
                    alive: false,
                }),
                Some(WheatNeighbor {
                    metadata: 7,
                    supported_by_farmland: false,
                    alive: false,
                }),
                Some(WheatNeighbor {
                    metadata: 3,
                    supported_by_farmland: false,
                    alive: false,
                }),
            ];
            let mut rng = JavaRandom::new(seed);
            let effects = resolve(crops, &mut rng);
            let actual_drops = effects
                .iter()
                .flat_map(|e| e.drops.iter())
                .map(|id| format!("{id}:1:0"))
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(actual_drops, f[4], "seed={seed}");
            assert_eq!(rng.next_int(), f[5].parse::<i32>().unwrap(), "seed={seed}");
            assert_eq!(
                effects.iter().map(|e| e.index).collect::<Vec<_>>(),
                [0, 3, 4, 5]
            );
            cases += 1;
        }
        assert_eq!(cases, 4);
    }
}
