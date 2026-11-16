//! Generator selection for the original sapling growth callback.
//!
//! The caller must first remove the sapling, then select and invoke the
//! generator, and restore a sapling with `restored_metadata` if it fails.
//! Tree geometry, world mutation, block notifications, and RNG draws made by
//! the generators themselves are outside this module.
use crate::java_random::JavaRandom;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeGenerator {
    Spruce,
    Birch,
    Oak,
    LargeOak,
}

/// Select the original generator, consuming `nextInt(10)` only for oak.
#[must_use]
pub fn select(metadata: u8, random: &mut JavaRandom) -> TreeGenerator {
    match metadata & 3 {
        1 => TreeGenerator::Spruce,
        2 => TreeGenerator::Birch,
        _ if random.next_int_bound(10).expect("positive bound") == 0 => TreeGenerator::LargeOak,
        _ => TreeGenerator::Oak,
    }
}

/// Native failed generation restores only the two species bits.
#[must_use]
pub const fn restored_metadata(metadata: u8) -> u8 {
    metadata & 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_selection_and_restoration_match_original_height_limit_cases() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/sapling_generator/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let metadata: u8 = f[0].parse().unwrap();
            let seed: i64 = f[1].parse().unwrap();
            let mut rng = JavaRandom::new(seed);
            let selected = select(metadata, &mut rng);
            let expected = match f[3] {
                "ws" => TreeGenerator::Spruce,
                "k" => TreeGenerator::Birch,
                "yh" => TreeGenerator::Oak,
                "ih" => TreeGenerator::LargeOak,
                _ => panic!("unknown generator: {row}"),
            };
            assert_eq!(selected, expected, "{row}");
            let mut probe = JavaRandom::new(seed);
            if matches!(metadata & 3, 0 | 3) {
                assert_eq!(
                    probe.next_int_bound(10).unwrap(),
                    f[2].parse().unwrap(),
                    "{row}"
                );
            } else {
                assert_eq!(f[2], "-1", "{row}");
            }
            assert_eq!(rng, probe, "generator selection RNG state: {row}");
            assert_eq!(f[4], "6", "{row}");
            assert_eq!(restored_metadata(metadata), f[5].parse().unwrap(), "{row}");
            assert_eq!(f[6], "2", "{row}");
            count += 1;
        }
        assert_eq!(count, 1024);
    }
}
