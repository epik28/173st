//! Leaf support checks for a fully loaded Beta 1.7.3 neighborhood.
//!
//! The original uses a block-wide scratch buffer even when nearby chunks are
//! unavailable, so this API explicitly refuses incomplete neighborhoods. It
//! reports decay separately from drop generation and world mutation.

use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafTick {
    Unchanged,
    ClearCheckBit(u8),
    Decay,
    IncompleteNeighborhood,
}

/// Read block IDs at relative coordinates. Return `None` if any required chunk
/// is unavailable. Caller must also check availability in the enclosing ±5 box.
pub fn random_tick(
    metadata: u8,
    box_loaded: bool,
    mut block: impl FnMut(i32, i32, i32) -> Option<u8>,
) -> LeafTick {
    if metadata & 8 == 0 {
        return LeafTick::Unchanged;
    }
    if !box_loaded {
        return LeafTick::IncompleteNeighborhood;
    }
    let mut visited = [false; 9 * 9 * 9];
    let mut queue = VecDeque::from([(0_i32, 0_i32, 0_i32, 0_u8)]);
    visited[4 * 81 + 4 * 9 + 4] = true;
    while let Some((x, y, z, distance)) = queue.pop_front() {
        if distance == 4 {
            continue;
        }
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let idx = ((nx + 4) * 81 + (ny + 4) * 9 + nz + 4) as usize;
            if visited[idx] {
                continue;
            }
            visited[idx] = true;
            match block(nx, ny, nz) {
                None => return LeafTick::IncompleteNeighborhood,
                Some(17) => return LeafTick::ClearCheckBit(metadata & !8),
                Some(18) => queue.push_back((nx, ny, nz, distance + 1)),
                _ => {}
            }
        }
    }
    LeafTick::Decay
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn native_leaf_support_patterns() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/leaf_decay/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<u8> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            let mut blocks = HashMap::new();
            blocks.insert((0, 0, 0), 18);
            let pattern = f[0];
            if (1..=5).contains(&pattern) {
                for i in 1..pattern {
                    blocks.insert((i as i32, 0, 0), 18);
                }
                blocks.insert((pattern as i32, 0, 0), 17);
            }
            match pattern {
                6 => {
                    blocks.insert((1, 0, 0), 17);
                    blocks.insert((0, 1, 0), 1);
                }
                7 => {
                    blocks.insert((1, 0, 0), 18);
                    blocks.insert((1, 1, 0), 17);
                }
                8 => {
                    blocks.insert((1, 1, 0), 17);
                }
                9 => {
                    blocks.insert((1, 0, 0), 18);
                    blocks.insert((2, 0, 0), 1);
                    blocks.insert((3, 0, 0), 17);
                }
                _ => {}
            }
            let actual = random_tick(f[1], true, |x, y, z| {
                Some(*blocks.get(&(x, y, z)).unwrap_or(&0))
            });
            let expected = if f[4] != 0 {
                LeafTick::Decay
            } else if f[3] != 0 {
                LeafTick::ClearCheckBit(f[2])
            } else {
                LeafTick::Unchanged
            };
            assert_eq!(actual, expected, "{row}");
            count += 1;
        }
        assert_eq!(count, 160);
    }

    #[test]
    fn incomplete_neighborhood_never_removes_leaf() {
        assert_eq!(
            random_tick(8, false, |_, _, _| Some(0)),
            LeafTick::IncompleteNeighborhood
        );
        assert_eq!(
            random_tick(8, true, |_, _, _| None),
            LeafTick::IncompleteNeighborhood
        );
    }
}
