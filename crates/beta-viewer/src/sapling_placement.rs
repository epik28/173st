//! Native sapling ItemBlock placement predicate for an already resolved cell.
//!
//! Callers resolve the hit face and ensure the destination/support are loaded,
//! the destination is within native build height, and the click is valid.
use beta_core::items::ItemStack;

/// On success returns the placed metadata and the selected stack after use.
///
/// Only the air destination and grass, dirt, and farmland support cases covered
/// by the original-client fixture are accepted. Other situations remain
/// unsupported until their native behavior is captured.
pub fn placement_result(
    stack: ItemStack,
    destination: u8,
    support: u8,
) -> Option<(u8, Option<ItemStack>)> {
    if stack.id() != 6 || destination != 0 || !matches!(support, 2 | 3 | 60) {
        return None;
    }
    let metadata = u8::try_from(stack.damage()).ok()?;
    if metadata > 3 {
        return None;
    }
    let remaining = if stack.count() == 1 {
        None
    } else {
        Some(ItemStack::new(6, stack.count() - 1, stack.damage()).ok()?)
    };
    Some((metadata, remaining))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_matches_all_original_client_cases() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/sapling_placement/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(f.len(), 9);
            let clicked: u8 = f[0].parse().unwrap();
            let side: u8 = f[1].parse().unwrap();
            let below: u8 = f[2].parse().unwrap();
            let destination: u8 = f[3].parse().unwrap();
            let damage: u16 = f[4].parse().unwrap();
            let stack = ItemStack::new(6, 4, damage).unwrap();
            let support = if side == 1 { clicked } else { below };
            let result = placement_result(stack, destination, support);
            assert_eq!(result.is_some(), f[5] == "true", "{row}");
            if let Some((metadata, remaining)) = result {
                assert_eq!(f[6], format!("6:{metadata}"), "{row}");
                let remaining = remaining.unwrap();
                assert_eq!(f[7], remaining.count().to_string(), "{row}");
                assert_eq!(f[8], remaining.damage().to_string(), "{row}");
            } else {
                assert_eq!(f[7], "4", "{row}");
                assert_eq!(f[8], damage.to_string(), "{row}");
            }
            count += 1;
        }
        assert_eq!(count, 1800);
    }

    #[test]
    fn consuming_final_sapling_empties_stack() {
        assert_eq!(
            placement_result(ItemStack::new(6, 1, 2).unwrap(), 0, 2),
            Some((2, None))
        );
        assert_eq!(
            placement_result(ItemStack::new(3, 1, 0).unwrap(), 0, 2),
            None
        );
    }
}
