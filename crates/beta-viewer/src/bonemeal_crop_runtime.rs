//! Native bone meal use on wheat in an already-resolved block interaction.
//!
//! Pure decision only: the caller publishes metadata and inventory together,
//! and handles interaction routing, notifications, rendering, and persistence.
use beta_core::items::ItemStack;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropBonemeal {
    /// `Some(7)` is a native metadata setter, including already mature wheat.
    /// `None` represents a handled remote-client call without a local edit.
    pub metadata_write: Option<u8>,
    pub held_after: Option<ItemStack>,
}

/// Outer `None` means this adapter did not handle the item/target. It handles
/// only the isolated wheat branch, not saplings or the grass-growth branch.
pub fn use_on_crop(
    stack: ItemStack,
    target_id: u8,
    target_age: u8,
    side: u8,
    remote: bool,
) -> Option<CropBonemeal> {
    if stack.id() != 351 || stack.damage() != 15 || target_id != 59 || target_age > 7 || side > 5 {
        return None;
    }
    if remote {
        return Some(CropBonemeal {
            metadata_write: None,
            held_after: Some(stack),
        });
    }
    let held_after = if stack.count() == 1 {
        None
    } else {
        Some(ItemStack::new(351, stack.count() - 1, 15).ok()?)
    };
    Some(CropBonemeal {
        metadata_write: Some(7),
        held_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheat_use_matches_native_all_faces_counts_and_remote_state() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/bonemeal_crop/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let target = f[0].parse().unwrap();
            let age = f[1].parse().unwrap();
            let dye = f[2].parse().unwrap();
            let count = f[3].parse().unwrap();
            let side = f[4].parse().unwrap();
            let remote = f[5] == "true";
            let original = ItemStack::new(351, count, dye).unwrap();
            let result = use_on_crop(original, target, age, side, remote);
            assert_eq!(result.is_some(), f[6] == "true", "{row}");
            if let Some(result) = result {
                let expected_age = f[7].parse().unwrap();
                assert_eq!(result.metadata_write.unwrap_or(age), expected_age, "{row}");
                assert_eq!(
                    result.held_after.map_or(0, |stack| stack.count()),
                    f[8].parse().unwrap(),
                    "{row}"
                );
                assert_eq!(
                    result
                        .metadata_write
                        .map_or("-".to_string(), |value| format!("set:{value}")),
                    f[9],
                    "{row}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 1728);
    }
    #[test]
    fn invalid_state_and_wrong_item_remain_unhandled() {
        let meal = ItemStack::new(351, 1, 15).unwrap();
        assert!(use_on_crop(meal, 59, 8, 0, false).is_none());
        assert!(use_on_crop(meal, 59, 0, 6, false).is_none());
        assert!(use_on_crop(ItemStack::new(295, 1, 0).unwrap(), 59, 0, 0, false).is_none());
    }
}
