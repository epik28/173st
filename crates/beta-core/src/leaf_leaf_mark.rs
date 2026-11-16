//! Plan the Beta 1.7.3 leaf-removal leaf-decay marking callback.
//!
//! The native callback checks a ±2 area for availability, then scans a ±1
//! cube in x/y/z order. It sets metadata bit 8 on every leaf (including already-marked leaves). This
//! helper produces an atomic plan only; the caller applies metadata changes
//! and handles rendering, persistence, scheduling and any other side effects.

pub type BlockPos = (i32, i32, i32);

/// `loaded_box` must mean the same full ±2 area check as the native world.
/// Unavailable areas produce an empty plan, matching the native early return.
/// If an asserted-loaded cell cannot be read, returns `None` without a plan.
/// Coordinate overflow also returns `None`; no read treats unknown as air.
pub fn plan(
    (x, y, z): BlockPos,
    loaded_box: bool,
    mut read: impl FnMut(BlockPos) -> Option<(u8, u8)>,
) -> Option<Vec<(BlockPos, u8)>> {
    for coordinate in [x, y, z] {
        coordinate.checked_sub(2)?;
        coordinate.checked_add(2)?;
    }
    if !loaded_box {
        return Some(Vec::new());
    }
    let mut result = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let pos = (x + dx, y + dy, z + dz);
                let (id, metadata) = read(pos)?;
                if metadata > 15 {
                    return None;
                }
                if id == 18 {
                    result.push((pos, metadata | 8));
                }
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_native_loaded_unloaded_radius_and_metadata() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/leaf_leaf_mark/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let loaded = f[0] == "true";
            let offset = (
                f[1].parse::<i32>().unwrap(),
                f[2].parse::<i32>().unwrap(),
                f[3].parse::<i32>().unwrap(),
            );
            let id = f[4].parse::<u8>().unwrap();
            let md = f[5].parse::<u8>().unwrap();
            assert_eq!(f[6], "-2,62,-2:2,66,2", "{row}");
            let actual = plan((0, 64, 0), loaded, |pos| {
                Some(if pos == (offset.0, 64 + offset.1, offset.2) {
                    (id, md)
                } else {
                    (0, 0)
                })
            })
            .unwrap();
            let actual = actual
                .iter()
                .map(|(pos, md)| format!("{},{},{}:{}", pos.0, pos.1, pos.2, md))
                .collect::<Vec<_>>()
                .join(";");
            assert_eq!(if actual.is_empty() { "-" } else { &actual }, f[7], "{row}");
            cases += 1;
        }
        assert_eq!(cases, 2048);
    }
    #[test]
    fn failed_preflight_never_returns_partial_writes() {
        assert_eq!(
            plan((0, 64, 0), true, |pos| if pos == (1, 65, 1) {
                None
            } else {
                Some((18, 0))
            }),
            None
        );
        assert_eq!(plan((i32::MAX, 64, 0), true, |_| Some((18, 0))), None);
        assert_eq!(
            plan((0, 64, 0), false, |_| panic!(
                "unloaded area must not be read"
            )),
            Some(vec![])
        );
    }
}
