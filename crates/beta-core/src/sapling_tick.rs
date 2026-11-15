//! The random-tick stage of a surviving Beta 1.7.3 sapling.
//!
//! This models only the native `he.a` transition after sapling survival has
//! been checked. The caller must schedule random ticks, handle unsupported
//! saplings, and implement the requested tree generator independently.
use crate::java_random::JavaRandom;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaplingTick {
    Unchanged,
    SetMetadata(u8),
    GenerateTree,
}

/// Perform the native stage transition. A `GenerateTree` result does not mean
/// generation succeeded: native generators may fail and restore the sapling.
pub fn random_tick(
    remote: bool,
    metadata: u8,
    light_above: u8,
    rng: &mut JavaRandom,
) -> SaplingTick {
    random_tick_with(remote, metadata, light_above, |bound| {
        rng.next_int_bound(bound).expect("positive sapling bound")
    })
}

fn random_tick_with(
    remote: bool,
    metadata: u8,
    light_above: u8,
    mut next_int: impl FnMut(i32) -> i32,
) -> SaplingTick {
    if remote || light_above < 9 || next_int(30) != 0 {
        SaplingTick::Unchanged
    } else if metadata & 8 == 0 {
        SaplingTick::SetMetadata(metadata | 8)
    } else {
        SaplingTick::GenerateTree
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_match_original_with_intercepted_generator() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/sapling_tick/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<i32> = row.split('\t').map(|v| v.parse().unwrap()).collect();
            assert_eq!(f.len(), 7);
            let mut bound = -1;
            let outcome = random_tick_with(f[0] != 0, f[1] as u8, f[2] as u8, |b| {
                bound = b;
                f[3]
            });
            assert_eq!(bound, f[4], "{row}");
            let expected = if f[6] != 0 {
                SaplingTick::GenerateTree
            } else if f[5] != f[1] {
                SaplingTick::SetMetadata(f[5] as u8)
            } else {
                SaplingTick::Unchanged
            };
            assert_eq!(outcome, expected, "{row}");
            count += 1;
        }
        assert_eq!(count, 384);
    }
}
