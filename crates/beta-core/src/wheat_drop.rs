//! Native crop harvest drop decisions, including the world RNG consumed by
//! spawned entity position selection. This does not spawn item entities.

use crate::java_random::JavaRandom;

/// Returns one item id per spawned stack for block 59 at drop chance 1.0.
/// Only the server-side harvest path is modeled. Metadata outside the native
/// nibble is rejected without consuming RNG. Items always have count 1 and
/// damage 0. The caller must not consume position RNG again when spawning.
#[must_use]
pub fn harvest(metadata: u8, random: &mut JavaRandom) -> Option<Vec<u16>> {
    let mut items = Vec::with_capacity(4);
    harvest_with(metadata, random, |id, random| {
        items.push(id);
        for _ in 0..3 {
            random.next_float();
        }
    })?;
    Some(items)
}

/// Calls `spawn` at each native spawn point, in RNG order. The callback must
/// consume exactly the three native world-RNG position draws for each item.
pub fn harvest_with(
    metadata: u8,
    random: &mut JavaRandom,
    mut spawn: impl FnMut(u16, &mut JavaRandom),
) -> Option<()> {
    if metadata > 15 {
        return None;
    }
    // The generic block callback consumes one chance draw, even for an
    // immature crop that then returns a negative item ID.
    random.next_float();
    if metadata == 7 {
        spawn(296, random);
    }
    for _ in 0..3 {
        if random.next_int_bound(15).ok()? <= i32::from(metadata) {
            spawn(295, random);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_harvest_and_following_rng_match() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/wheat_drop/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let fields: Vec<_> = row.split('\t').collect();
            let metadata: u8 = fields[0].parse().unwrap();
            let seed: i64 = fields[1].parse().unwrap();
            let expected: Vec<u16> = if fields[2] == "-" {
                vec![]
            } else {
                fields[2]
                    .split(',')
                    .map(|s| {
                        let mut parts = s.split(':');
                        let id = parts.next().unwrap().parse().unwrap();
                        assert_eq!(parts.next(), Some("1"));
                        assert_eq!(parts.next(), Some("0"));
                        id
                    })
                    .collect()
            };
            let mut random = JavaRandom::new(seed);
            assert_eq!(harvest(metadata, &mut random), Some(expected), "{row}");
            assert_eq!(random.next_int(), fields[3].parse().unwrap(), "{row}");
            cases += 1;
        }
        assert_eq!(cases, 2048);
        let mut random = JavaRandom::new(1);
        let mut original = random;
        assert_eq!(harvest(16, &mut random), None);
        assert_eq!(random.next_int(), original.next_int());
    }
}
