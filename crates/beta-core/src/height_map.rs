//! Beta 1.7.3 incremental chunk HeightMap updates.
//!
//! This models `lm.a(... block edit ...)`'s HeightMap branch and private
//! `lm.g(x, y, z)` column scan. It does not implement the separate initial
//! `lm.c()` rebuild and does not update skylight, entities, or NBT. Callers
//! must not persist edited chunks until all dependent state is reconciled.

use crate::chunk::BLOCKS_LEN;
use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightMapError {
    InvalidCoordinates,
    InvalidBlockArrayLength { actual: usize },
    InvalidOldHeight { height: u8 },
    BlockIdMismatch { actual: u8, expected: u8 },
}

impl fmt::Display for HeightMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCoordinates => {
                f.write_str("chunk coordinates must satisfy x,z < 16 and y < 128")
            }
            Self::InvalidBlockArrayLength { actual } => {
                write!(f, "Blocks has {actual} bytes; expected {BLOCKS_LEN}")
            }
            Self::InvalidOldHeight { height } => {
                write!(f, "HeightMap value {height} exceeds the native maximum 128")
            }
            Self::BlockIdMismatch { actual, expected } => write!(
                f,
                "edited Blocks cell contains ID {actual}; expected new ID {expected}"
            ),
        }
    }
}

impl Error for HeightMapError {}

/// Apply the native incremental HeightMap rule after the block array has been
/// changed. `opacity[id]` follows the native `uu.q` table: any nonzero value
/// blocks the height scan; its magnitude is irrelevant. `old_height` is the
/// previous unsigned HeightMap byte, including the native value 128.
///
/// The block array uses Beta's raw index `(x << 11) | (z << 7) | y`. The
/// caller is responsible for updating the matching HeightMap slot at
/// `(z << 4) | x` and for reconciling all other chunk state.
pub fn height_after_block_edit(
    blocks: &[u8],
    x: usize,
    y: usize,
    z: usize,
    new_id: u8,
    old_height: u8,
    opacity: &[u8; 256],
) -> Result<u8, HeightMapError> {
    if blocks.len() != BLOCKS_LEN {
        return Err(HeightMapError::InvalidBlockArrayLength {
            actual: blocks.len(),
        });
    }
    if x >= 16 || y >= 128 || z >= 16 {
        return Err(HeightMapError::InvalidCoordinates);
    }
    if old_height > 128 {
        return Err(HeightMapError::InvalidOldHeight { height: old_height });
    }

    let base = (x << 11) | (z << 7);
    let actual = blocks[base | y];
    if actual != new_id {
        return Err(HeightMapError::BlockIdMismatch {
            actual,
            expected: new_id,
        });
    }

    let mut candidate = if opacity[new_id as usize] != 0 && y >= old_height as usize {
        y + 1
    } else if opacity[new_id as usize] == 0 && y + 1 == old_height as usize {
        y
    } else {
        return Ok(old_height);
    };

    while candidate > 0 {
        let id = blocks[base | (candidate - 1)];
        if opacity[id as usize] != 0 {
            break;
        }
        candidate -= 1;
    }
    Ok(candidate as u8)
}

/// HeightMap slot index `(z << 4) | x` for a valid local column, or `None`
/// when `x`/`z` are outside `0..16`.
#[must_use]
pub const fn height_map_index(x: usize, z: usize) -> Option<usize> {
    if x < 16 && z < 16 {
        Some((z << 4) | x)
    } else {
        None
    }
}

/// Apply the native incremental HeightMap transition for one already-edited
/// block cell to a whole HeightMap copy, returning the new column height.
///
/// `blocks` must already contain `new_id` at `(x, y, z)`. Coordinates are
/// validated before anything is read, and the map is mutated only after
/// [`height_after_block_edit`] has accepted every input, so a rejected edit
/// leaves `height_map` byte-for-byte unchanged.
pub fn apply_height_after_block_edit(
    height_map: &mut [u8; 256],
    blocks: &[u8],
    x: usize,
    y: usize,
    z: usize,
    new_id: u8,
    opacity: &[u8; 256],
) -> Result<u8, HeightMapError> {
    let index = height_map_index(x, z).ok_or(HeightMapError::InvalidCoordinates)?;
    let new_height = height_after_block_edit(blocks, x, y, z, new_id, height_map[index], opacity)?;
    height_map[index] = new_height;
    Ok(new_height)
}

/// Full native `lm.b()`/`lm.c()` height scan over a chunk's block array.
///
/// For every column `(x, z)` it walks down from `y = 127` while the block below
/// is transparent and stores the resulting height at `(z << 4) | x`. The second
/// return value is the minimum column height (`lm.i`), also tracked natively.
pub fn scan_chunk_height_map(
    blocks: &[u8],
    opacity: &[u8; 256],
) -> Result<([u8; 256], u8), HeightMapError> {
    if blocks.len() != BLOCKS_LEN {
        return Err(HeightMapError::InvalidBlockArrayLength {
            actual: blocks.len(),
        });
    }
    let mut map = [0u8; 256];
    let mut minimum = 127u8;
    for x in 0..16usize {
        for z in 0..16usize {
            let base = (x << 11) | (z << 7);
            let mut y = 127usize;
            while y > 0 && opacity[blocks[base + y - 1] as usize] == 0 {
                y -= 1;
            }
            map[(z << 4) | x] = y as u8;
            if (y as u8) < minimum {
                minimum = y as u8;
            }
        }
    }
    Ok((map, minimum))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opacity() -> [u8; 256] {
        let mut table = [0; 256];
        table[1] = 255; // stone
        table[3] = 255; // dirt
        table[8] = 3; // water
        table[18] = 1; // leaves
        table[20] = 0; // glass
        table
    }

    fn blocks_with(edits: &[(usize, usize, usize, u8)]) -> Vec<u8> {
        let mut blocks = vec![0; BLOCKS_LEN];
        for &(x, y, z, id) in edits {
            blocks[(x << 11) | (z << 7) | y] = id;
        }
        blocks
    }

    #[test]
    fn matches_pinned_native_incremental_fixture() {
        for line in include_str!("../../../tests/fixtures/height_map/native.tsv")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 9, "fixture row: {line}");
            let name = fields[0];
            let x = fields[1].parse().unwrap();
            let y = fields[2].parse().unwrap();
            let z = fields[3].parse().unwrap();
            let old_height = fields[4].parse().unwrap();
            let new_id = fields[5].parse().unwrap();
            let cell_edits = fields[6];
            let expected = fields[7].parse().unwrap();
            let edits = if cell_edits == "-" {
                Vec::new()
            } else {
                cell_edits
                    .split(';')
                    .map(|cell| {
                        let mut parts = cell.split(',');
                        (
                            parts.next().unwrap().parse().unwrap(),
                            parts.next().unwrap().parse().unwrap(),
                            parts.next().unwrap().parse().unwrap(),
                            parts.next().unwrap().parse().unwrap(),
                        )
                    })
                    .collect()
            };
            let _captured_native_new_height: u8 = fields[8].parse().unwrap();
            let blocks = blocks_with(&edits);
            assert_eq!(
                height_after_block_edit(&blocks, x, y, z, new_id, old_height, &opacity()).unwrap(),
                expected,
                "fixture scenario {name}"
            );
            assert_eq!(
                expected, _captured_native_new_height,
                "bad fixture row {line}"
            );
        }
    }

    #[test]
    fn scans_top_block_including_y_127_and_preserves_unsigned_128() {
        let blocks = blocks_with(&[(2, 0, 11, 1), (2, 127, 11, 1)]);
        assert_eq!(
            height_after_block_edit(&blocks, 2, 127, 11, 1, 1, &opacity()),
            Ok(128)
        );
        let blocks = blocks_with(&[(2, 0, 11, 1)]);
        assert_eq!(
            height_after_block_edit(&blocks, 2, 127, 11, 0, 128, &opacity()),
            Ok(1)
        );
    }

    #[test]
    fn nonzero_opacity_magnitude_does_not_change_the_height_rule() {
        let blocks = blocks_with(&[(11, 63, 2, 8), (11, 64, 2, 18)]);
        assert_eq!(
            height_after_block_edit(&blocks, 11, 64, 2, 18, 0, &opacity()),
            Ok(65)
        );
        let blocks = blocks_with(&[(11, 63, 2, 8)]);
        assert_eq!(
            height_after_block_edit(&blocks, 11, 64, 2, 0, 65, &opacity()),
            Ok(64)
        );
    }

    #[test]
    fn rejects_malformed_inputs_and_mismatched_post_edit_array() {
        let blocks = vec![0; BLOCKS_LEN - 1];
        assert!(matches!(
            height_after_block_edit(&blocks, 0, 0, 0, 0, 0, &opacity()),
            Err(HeightMapError::InvalidBlockArrayLength { .. })
        ));
        let blocks = vec![0; BLOCKS_LEN];
        assert_eq!(
            height_after_block_edit(&blocks, 16, 0, 0, 0, 0, &opacity()),
            Err(HeightMapError::InvalidCoordinates)
        );
        assert_eq!(
            height_after_block_edit(&blocks, 0, 0, 0, 0, 129, &opacity()),
            Err(HeightMapError::InvalidOldHeight { height: 129 })
        );
        let blocks = blocks_with(&[(0, 0, 0, 1)]);
        assert_eq!(
            height_after_block_edit(&blocks, 0, 0, 0, 0, 0, &opacity()),
            Err(HeightMapError::BlockIdMismatch {
                actual: 1,
                expected: 0
            })
        );
    }

    #[test]
    fn apply_updates_only_the_edited_column_and_is_atomic_on_error() {
        assert_eq!(height_map_index(3, 4), Some((4 << 4) | 3));
        assert_eq!(height_map_index(16, 0), None);
        assert_eq!(height_map_index(0, 16), None);

        let mut height = [0u8; 256];
        height[(4 << 4) | 3] = 11;
        let blocks = blocks_with(&[(3, 10, 4, 3), (3, 9, 4, 1)]);
        let before = height;
        assert_eq!(
            apply_height_after_block_edit(&mut height, &blocks, 3, 10, 4, 3, &opacity()),
            Ok(11)
        );
        assert_eq!(height, before);

        // Raising an opaque block to the old top raises the column.
        let blocks = blocks_with(&[(3, 11, 4, 1)]);
        assert_eq!(
            apply_height_after_block_edit(&mut height, &blocks, 3, 11, 4, 1, &opacity()),
            Ok(12)
        );
        assert_eq!(height[(4 << 4) | 3], 12);

        let snapshot = height;
        assert_eq!(
            apply_height_after_block_edit(&mut height, &blocks, 16, 11, 4, 1, &opacity()),
            Err(HeightMapError::InvalidCoordinates)
        );
        assert_eq!(
            apply_height_after_block_edit(&mut height, &blocks, 3, 11, 4, 0, &opacity()),
            Err(HeightMapError::BlockIdMismatch {
                actual: 1,
                expected: 0
            })
        );
        assert_eq!(height, snapshot);
    }
}
