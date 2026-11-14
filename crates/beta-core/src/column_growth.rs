//! Random-tick growth shared by cactus and sugar cane in Beta 1.7.3.
//!
//! Neighbor survival and placement effects are separate world operations. A
//! growth attempt resets the old block's age even if setting the new block fails.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnGrowth {
    Unchanged,
    Age(u8),
    PlaceAboveAndResetAge,
}

/// `height` counts this block and all contiguous same-type blocks below it.
/// This native callback does not consume the world's random generator.
pub fn random_tick(age: u8, height: usize, air_above: bool) -> ColumnGrowth {
    if !air_above || height >= 3 {
        ColumnGrowth::Unchanged
    } else if age == 15 {
        ColumnGrowth::PlaceAboveAndResetAge
    } else {
        ColumnGrowth::Age(age.wrapping_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_native_cactus_and_cane_callbacks() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/column_growth/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<usize> = row.split('\t').map(|v| v.parse().unwrap()).collect();
            let result = random_tick(f[2] as u8, f[1], f[3] != 0);
            let (age, placed) = match result {
                ColumnGrowth::Unchanged => (f[2], 0),
                ColumnGrowth::Age(age) => (age as usize, 0),
                ColumnGrowth::PlaceAboveAndResetAge => (0, if f[4] != 0 { f[0] } else { 0 }),
            };
            assert_eq!((age, placed, 0), (f[5], f[6], f[7]), "{row}");
            count += 1;
        }
        assert_eq!(count, 640);
    }
}
