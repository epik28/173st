//! Captured wheat support-loss transitions for player edits in loaded scenes.

/// Restrict handling to transitions observed in the native callback fixture.
pub fn loses_support(old_support: u8, new_support: u8) -> bool {
    old_support == 60 && matches!(new_support, 0 | 1 | 2 | 3 | 12)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{java_random::JavaRandom, wheat_drop};

    #[test]
    fn native_support_loss_matches_harvest_and_rng() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/crop_support/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let fields: Vec<_> = row.split('\t').collect();
            let metadata: u8 = fields[0].parse().unwrap();
            let support: u8 = fields[1].parse().unwrap();
            let mut rng = JavaRandom::new(fields[2].parse().unwrap());
            if loses_support(60, support) {
                assert_eq!(fields[3], "0", "{row}");
                let drops = wheat_drop::harvest(metadata, &mut rng).unwrap();
                let actual = if drops.is_empty() {
                    "-".into()
                } else {
                    drops
                        .iter()
                        .map(|id| format!("{id}:1:0"))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                assert_eq!(actual, fields[4], "{row}");
            } else {
                assert_eq!(
                    fields[3].parse::<u16>().unwrap(),
                    59 * 16 + u16::from(metadata)
                );
                assert_eq!(fields[4], "-");
            }
            assert_eq!(rng.next_int(), fields[5].parse::<i32>().unwrap(), "{row}");
            cases += 1;
        }
        assert_eq!(cases, 384);
        assert!(!loses_support(60, 255));
    }
}
