//! Narrow sapling neighbour support-loss handling from the native callback.
//!
//! The caller must verify that the sapling and both support states are loaded,
//! and must apply the removal, lighting update and drop atomically. This only
//! models a transition from a valid support to one of the observed invalid
//! supports. Native low-light checks and other support IDs are outside scope.
use beta_core::items::ItemStack;

/// Returns the sapling item to spawn when the observed support transition
/// requires removing the sapling. `None` includes uncaptured transitions and
/// must not be interpreted as a complete native survival predicate.
pub fn support_loss_drop(metadata: u8, old_support: u8, new_support: u8) -> Option<ItemStack> {
    if metadata > 15 || !matches!(old_support, 2 | 3 | 60) || !matches!(new_support, 0 | 1 | 12) {
        return None;
    }
    ItemStack::new(6, 1, u16::from(metadata & 3)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_support_loss_matches_native_callback() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/sapling_support/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let metadata: u8 = f[0].parse().unwrap();
            let support: u8 = f[1].parse().unwrap();
            let result = support_loss_drop(metadata, 3, support);
            if let Some(item) = result {
                assert_eq!(f[2], "0", "{row}");
                assert_eq!(
                    f[3],
                    format!("{}:{}:{}", item.id(), item.count(), item.damage()),
                    "{row}"
                );
            } else {
                assert_eq!(
                    f[2].parse::<u16>().unwrap(),
                    96 + u16::from(metadata),
                    "{row}"
                );
                assert_eq!(f[3], "-", "{row}");
            }
            cases += 1;
        }
        assert_eq!(cases, 96);
    }

    #[test]
    fn unknown_transitions_are_left_to_future_native_coverage() {
        assert!(support_loss_drop(0, 1, 0).is_none());
        assert!(support_loss_drop(0, 3, 255).is_none());
        assert!(support_loss_drop(16, 3, 0).is_none());
    }
}
