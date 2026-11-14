//! Deterministic block-drop callbacks for an audited subset of Beta blocks.
//! This is not a harvest decision or an item entity: callers must perform the
//! native tool check and spawn/pick up items separately. Random drops and custom
//! block harvest callbacks are deliberately unsupported.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropSpec {
    pub count: u8,
    pub item_id: u16,
    pub damage: u8,
}

/// Returns native count/item/damage callback values for known simple blocks.
#[must_use]
pub fn deterministic(block: u8, metadata: u8) -> Option<DropSpec> {
    if metadata > 15 {
        return None;
    }
    let (count, item_id, damage) = match block {
        1 => (1, 4, 0),
        2 => (1, 3, 0),
        3..=5 | 12 | 41 | 42 | 45 | 48..=50 | 57 | 58 | 81 | 86..=88 | 91 => {
            (1, u16::from(block), 0)
        }
        17 | 35 | 44 => (1, u16::from(block), metadata),
        20 | 47 => (0, u16::from(block), 0),
        43 => (2, 44, metadata),
        56 => (1, 264, 0),
        61 | 62 => (1, 61, 0),
        67 => (1, 4, 0),
        80 => (4, 332, 0),
        82 => (4, 337, 0),
        _ => return None,
    };
    Some(DropSpec {
        count,
        item_id,
        damage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audited_drops_match_native_callbacks() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/block_drop/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let (block, meta) = (f[0].parse().unwrap(), f[1].parse().unwrap());
            if let Some(spec) = deterministic(block, meta) {
                assert_eq!(
                    (spec.count, spec.item_id, spec.damage),
                    (
                        f[3].parse().unwrap(),
                        f[4].parse().unwrap(),
                        f[5].parse().unwrap()
                    ),
                    "{row}"
                );
                checked += 1;
            }
        }
        assert!(checked > 3_000);
        assert_eq!(deterministic(18, 0), None);
        assert_eq!(deterministic(1, 16), None);
    }
}
