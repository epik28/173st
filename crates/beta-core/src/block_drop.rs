//! Deterministic block-drop callbacks for an audited subset of Beta blocks.
//! This is not a harvest decision or an item entity: callers must perform the
//! native tool check and spawn/pick up items separately. Gravel flint and the
//! native leaf/sapling callbacks are modeled; other custom callbacks remain
//! unsupported.

use crate::java_random::JavaRandom;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropSpec {
    pub count: u8,
    pub item_id: u16,
    pub damage: u8,
}

/// Returns native count/item/damage callback values for known simple blocks.
#[must_use]
pub fn deterministic(block: u8, metadata: u8) -> Option<DropSpec> {
    if metadata > 15 {
        return None;
    }
    let (count, item_id, damage) = match block {
        1 => (1, 4, 0),
        16 => (1, 263, 0),
        60 => (1, 3, 0),
        2 => (1, 3, 0),
        3..=5 | 12 | 14 | 15 | 22 | 24 | 41 | 42 | 45 | 48..=50 | 57 | 58 | 81 | 86..=88 | 91 => {
            (1, u16::from(block), 0)
        }
        6 => (1, 6, metadata & 3),
        17 | 35 | 44 => (1, u16::from(block), metadata),
        20 | 47 => (0, u16::from(block), 0),
        43 => (2, 44, metadata),
        56 => (1, 264, 0),
        61 | 62 => (1, 61, 0),
        67 => (1, 4, 0),
        80 => (4, 332, 0),
        82 => (4, 337, 0),
        _ => return None,
    };
    Some(DropSpec {
        count,
        item_id,
        damage,
    })
}

/// Returns the captured native callback result for gravel and the deterministic
/// subset. Gravel consumes one world-RNG draw even when it drops gravel instead
/// of flint.
#[must_use]
pub fn with_random(block: u8, metadata: u8, random: &mut JavaRandom) -> Option<DropSpec> {
    if block == 89 {
        if metadata > 15 {
            return None;
        }
        return Some(DropSpec {
            count: 2 + random.next_int_bound(3).ok()? as u8,
            item_id: 348,
            damage: 0,
        });
    }
    if block == 31 {
        if metadata > 15 {
            return None;
        }
        return Some(DropSpec {
            count: u8::from(random.next_int_bound(8).ok()? == 0),
            item_id: 295,
            damage: 0,
        });
    }
    if block == 18 {
        if metadata > 15 {
            return None;
        }
        return Some(DropSpec {
            count: u8::from(random.next_int_bound(20).ok()? == 0),
            item_id: 6,
            damage: metadata & 3,
        });
    }
    if block == 13 {
        if metadata > 15 {
            return None;
        }
        let item_id = if random.next_int_bound(10).ok()? == 0 {
            318
        } else {
            13
        };
        return Some(DropSpec {
            count: 1,
            item_id,
            damage: 0,
        });
    }
    deterministic(block, metadata)
}

/// Returns native drop values with the special leaf shears harvest route.
/// Shears yield one leaf block with its species damage and do not consume the
/// callback RNG; other tools use the ordinary randomized sapling callback.
#[must_use]
pub fn with_tool_random(
    block: u8,
    metadata: u8,
    tool: Option<u16>,
    random: &mut JavaRandom,
) -> Option<DropSpec> {
    if block == 18 && tool == Some(359) {
        if metadata > 15 {
            return None;
        }
        return Some(DropSpec {
            count: 1,
            item_id: 18,
            damage: metadata & 3,
        });
    }
    with_random(block, metadata, random)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tall_grass_seed_drop_and_rng_match_native() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/tall_grass_drop/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let metadata = f[0].parse().unwrap();
            let mut rng = JavaRandom::new(f[1].parse().unwrap());
            let result = with_random(31, metadata, &mut rng).unwrap();
            let native_item: i32 = f[3].parse().unwrap();
            assert_eq!(f[2], "1", "{row}");
            assert_eq!(result.count, u8::from(native_item == 295), "{row}");
            assert_eq!(result.item_id, 295, "{row}");
            assert_eq!(result.damage, f[4].parse().unwrap(), "{row}");
            assert_eq!(rng.next_long(), f[5].parse().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 2048);
    }
    #[test]
    fn audited_drops_match_native_callbacks() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/block_drop/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let (block, meta) = (f[0].parse().unwrap(), f[1].parse().unwrap());
            if let Some(spec) = deterministic(block, meta) {
                assert_eq!(
                    (spec.count, spec.item_id, spec.damage),
                    (
                        f[3].parse().unwrap(),
                        f[4].parse().unwrap(),
                        f[5].parse().unwrap()
                    ),
                    "{row}"
                );
                checked += 1;
            }
        }
        assert!(checked > 3_000);
        assert_eq!(deterministic(18, 0), None);
        assert_eq!(deterministic(1, 16), None);
    }

    #[test]
    fn randomized_gravel_callback_matches_native_seeded_matrix() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/block_drop/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let block = f[0].parse::<u8>().unwrap();
            if block != 13 {
                continue;
            }
            let metadata = f[1].parse::<u8>().unwrap();
            let seed = f[2].parse::<i64>().unwrap();
            let mut random = JavaRandom::new(seed);
            let drop = with_random(block, metadata, &mut random).unwrap();
            assert_eq!(
                (drop.count, drop.item_id, drop.damage),
                (
                    f[3].parse().unwrap(),
                    f[4].parse().unwrap(),
                    f[5].parse().unwrap()
                ),
                "{row}"
            );
            checked += 1;
        }
        assert_eq!(checked, 128);
        assert_eq!(deterministic(13, 0), None);
    }

    #[test]
    fn native_leaf_sapling_and_shears_routes_match_pinned_fixture() {
        let fixture = include_str!("../../../tests/fixtures/leaf_drop/native.tsv");
        let mut callbacks = 0;
        let mut shears = 0;
        for row in fixture.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = row.split('\t').collect();
            let route = fields[0];
            let metadata: u8 = fields[1].parse().unwrap();
            let tool: Option<u16> = (fields[3] != "-").then(|| fields[3].parse().unwrap());
            let expected = DropSpec {
                count: fields[4].parse().unwrap(),
                item_id: fields[5].parse().unwrap(),
                damage: fields[6].parse().unwrap(),
            };
            if route == "callback" {
                let seed: i64 = fields[2].parse().unwrap();
                let mut random = JavaRandom::new(seed);
                assert_eq!(
                    with_tool_random(18, metadata, tool, &mut random),
                    Some(expected),
                    "{row}"
                );
                callbacks += 1;
            } else {
                assert_eq!(route, "shears", "{row}");
                let mut actual_rng = JavaRandom::new(71);
                let mut expected_rng = actual_rng;
                assert_eq!(
                    with_tool_random(18, metadata, tool, &mut actual_rng),
                    Some(expected),
                    "{row}"
                );
                assert_eq!(
                    actual_rng.next_int(),
                    expected_rng.next_int(),
                    "shears consumed callback RNG: {row}"
                );
                shears += 1;
            }
        }
        assert_eq!(callbacks, 128);
        assert_eq!(shears, 16);
        let mut random = JavaRandom::new(0);
        assert_eq!(
            with_random(18, 1, &mut random).unwrap(),
            DropSpec {
                count: 1,
                item_id: 6,
                damage: 1
            }
        );
        assert_eq!(with_random(18, 16, &mut random), None);
    }
}
