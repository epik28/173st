//! Coordinate selection for the random block ticks in Beta 1.7.3's `World.n`.
//!
//! This is only the 80-selection loop: the same LCG is also advanced by cave
//! ambience and weather before this loop. The caller must preserve that ordering
//! and use a shared state across chunks. Block callbacks use the separate world
//! `java.util.Random`, not this coordinate generator.

pub const SELECTIONS_PER_CHUNK: usize = 80;

/// Original `yy.hashCode()`. This is not the final Java HashMap bucket hash;
/// the JVM's own HashMap spreads and organizes it according to its version.
pub fn native_chunk_hash(x: i32, z: i32) -> i32 {
    let x_sign = if x < 0 { i32::MIN } else { 0 };
    let z_sign = if z < 0 { 0x8000 } else { 0 };
    x_sign | ((x & 0x7fff) << 16) | z_sign | (z & 0x7fff)
}

/// Candidate chunks in first-insertion order, with duplicates removed. The
/// actual native HashSet iteration order differs and depends on the JVM; never
/// use this vector as the random-tick execution order without an ordering layer.
pub fn active_chunk_candidates(players: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for &(x, z) in players {
        for dx in -9_i32..=9 {
            for dz in -9_i32..=9 {
                let pos = (x.wrapping_add(dx), z.wrapping_add(dz));
                if seen.insert(pos) {
                    result.push(pos);
                }
            }
        }
    }
    result
}

/// Resumable per-chunk selection cursor. Callers must perform all native
/// cave/weather steps first and supply chunks in the native active-set order.
/// The visitor reads the current block and performs its full callback before
/// the next selection. `world_random` is shared across every visitor call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkTickCursor {
    chunk_x: i32,
    chunk_z: i32,
    remaining: usize,
}

impl ChunkTickCursor {
    pub const fn new(chunk_x: i32, chunk_z: i32) -> Self {
        Self {
            chunk_x,
            chunk_z,
            remaining: SELECTIONS_PER_CHUNK,
        }
    }

    pub const fn remaining(&self) -> usize {
        self.remaining
    }

    /// On error the selected position has been consumed. The visitor owns the
    /// atomicity of any mutation and random draws it performed before failing.
    pub fn run<R, E>(
        &mut self,
        generator: &mut RandomChunkTicks,
        world_random: &mut R,
        mut visit: impl FnMut(i32, i32, i32, &mut R) -> Result<(), E>,
    ) -> Result<(), E> {
        while self.remaining != 0 {
            let (x, y, z) = generator.next_position(self.chunk_x, self.chunk_z);
            self.remaining -= 1;
            visit(x, y, z, world_random)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomChunkTicks {
    state: i32,
}

impl RandomChunkTicks {
    pub const fn new(state: i32) -> Self {
        Self { state }
    }

    pub const fn state(&self) -> i32 {
        self.state
    }

    /// Advance once and decode the same local x, y, z bits as the native loop.
    /// Chunk multiplication and coordinate addition wrap like Java integers.
    pub fn next_position(&mut self, chunk_x: i32, chunk_z: i32) -> (i32, i32, i32) {
        self.state = self.state.wrapping_mul(3).wrapping_add(1_013_904_223);
        let bits = self.state >> 2;
        (
            chunk_x.wrapping_mul(16).wrapping_add(bits & 15),
            (bits >> 16) & 127,
            chunk_z.wrapping_mul(16).wrapping_add((bits >> 8) & 15),
        )
    }

    /// Invoke a callback for each selected position in native selection order.
    /// The callback decides whether that block is eligible for a random tick.
    pub fn tick_chunk(&mut self, chunk_x: i32, chunk_z: i32, mut visit: impl FnMut(i32, i32, i32)) {
        for _ in 0..SELECTIONS_PER_CHUNK {
            let (x, y, z) = self.next_position(chunk_x, chunk_z);
            visit(x, y, z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_world_loop_positions_and_final_state() {
        check_fixture(
            include_str!("../../../tests/fixtures/random_chunk_tick/native.tsv"),
            false,
        );
        check_fixture(
            include_str!("../../../tests/fixtures/random_chunk_tick/cave.tsv"),
            true,
        );
    }

    fn check_fixture(fixture: &str, cave_active: bool) {
        let mut generator = RandomChunkTicks::new(0);
        let mut case = None;
        let mut count = 0;
        for row in fixture.lines().skip(1) {
            let fields: Vec<i32> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            let key = (fields[0], fields[1], fields[2]);
            if case != Some(key) {
                generator = RandomChunkTicks::new(key.0);
                if cave_active {
                    generator.next_position(key.1, key.2);
                }
                case = Some(key);
                assert_eq!(fields[3], 0);
            }
            assert_eq!(
                generator.next_position(key.1, key.2),
                (fields[4], fields[5], fields[6]),
                "{row}"
            );
            if fields[3] == 79 {
                assert_eq!(generator.state(), fields[7], "{row}");
            }
            count += 1;
        }
        assert_eq!(count, 960);
    }

    #[test]
    fn chunk_visits_advance_shared_state() {
        let mut first = RandomChunkTicks::new(-1);
        let mut second = first;
        let mut positions = Vec::new();
        first.tick_chunk(-2, 3, |x, y, z| positions.push((x, y, z)));
        let expected: Vec<_> = (0..80).map(|_| second.next_position(-2, 3)).collect();
        assert_eq!(positions, expected);
        assert_eq!(first, second);
    }

    #[test]
    fn dispatches_active_blocks_in_native_order_and_shares_world_random() {
        let fixture = include_str!("../../../tests/fixtures/random_tick_dispatch/native.tsv");
        for state in [0, 1, -1, 123456789, i32::MIN, i32::MAX] {
            let rows: Vec<Vec<i32>> = fixture
                .lines()
                .skip(1)
                .map(|row| row.split('\t').map(|v| v.parse().unwrap()).collect())
                .filter(|f: &Vec<i32>| f[0] == state)
                .collect();
            let mut actual = Vec::new();
            let mut draws = 0_i32;
            let mut generator = RandomChunkTicks::new(state);
            let mut cursor = ChunkTickCursor::new(-2, 3);
            cursor
                .run(&mut generator, &mut draws, |x, y, z, draws| {
                    // The native synthetic chunk contains active ID 200 at x % 3 == 0,
                    // inert ID 201 at x % 3 == 1 and air at x % 3 == 2.
                    if (x + 32) % 3 == 0 {
                        actual.push((x, y, z, (*draws * 7) % 37));
                        *draws += 1;
                    }
                    Ok::<(), ()>(())
                })
                .unwrap();
            assert_eq!(cursor.remaining(), 0);
            assert_eq!(rows.len(), actual.len());
            for (row, result) in rows.iter().zip(actual) {
                assert_eq!(result, (row[2], row[3], row[4], row[5]));
                assert_eq!((generator.state(), draws), (row[6], row[7]));
            }
        }
    }

    #[test]
    fn cursor_continues_after_a_failed_callback_without_repeating_a_selection() {
        let mut expected = RandomChunkTicks::new(1);
        let mut actual = expected;
        let mut cursor = ChunkTickCursor::new(0, 0);
        let mut rng = ();
        let mut calls = Vec::new();
        let failed = cursor.run(&mut actual, &mut rng, |x, y, z, _| {
            calls.push((x, y, z));
            Err(())
        });
        assert_eq!(failed, Err(()));
        assert_eq!(cursor.remaining(), 79);
        cursor
            .run(&mut actual, &mut rng, |x, y, z, _| {
                calls.push((x, y, z));
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(
            calls,
            (0..80)
                .map(|_| expected.next_position(0, 0))
                .collect::<Vec<_>>()
        );
        assert_eq!(actual, expected);
    }

    #[test]
    fn active_chunk_membership_matches_native_hashset_across_clears() {
        use std::collections::HashSet;
        let phases: [&[(i32, i32)]; 6] = [
            &[(0, 0)],
            &[(-20, 19), (-10, 20)],
            &[(12, -30)],
            &[(32767, -32768), (32768, 32767)],
            &[],
            &[(-1, -1), (-1, -1)],
        ];
        let fixture = include_str!("../../../tests/fixtures/active_chunk_set/native_jdk17.tsv");
        for (phase, players) in phases.iter().enumerate() {
            let reference: HashSet<_> = fixture
                .lines()
                .skip(1)
                .map(|row| {
                    row.split('\t')
                        .map(|v| v.parse::<i32>().unwrap())
                        .collect::<Vec<_>>()
                })
                .filter(|row| row[0] == phase as i32)
                .map(|row| (row[2], row[3]))
                .collect();
            let candidates = active_chunk_candidates(players);
            let actual: HashSet<_> = candidates.iter().copied().collect();
            assert_eq!(candidates.len(), actual.len());
            assert_eq!(actual, reference, "phase {phase}");
        }
    }

    #[test]
    fn native_chunk_hash_has_expected_sign_and_truncation() {
        assert_eq!(native_chunk_hash(0, 0), 0);
        assert_eq!(native_chunk_hash(-1, -1), -1);
        assert_eq!(native_chunk_hash(32768, 65536), 0);
        assert_eq!(native_chunk_hash(1, 2), 0x00010002);
    }
}
