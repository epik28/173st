//! Coordinate selection for the random block ticks in Beta 1.7.3's `World.n`.
//!
//! This is only the 80-selection loop: the same LCG is also advanced by cave
//! ambience and weather before this loop. The caller must preserve that ordering
//! and use a shared state across chunks. Block callbacks use the separate world
//! `java.util.Random`, not this coordinate generator.

pub const SELECTIONS_PER_CHUNK: usize = 80;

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
}
