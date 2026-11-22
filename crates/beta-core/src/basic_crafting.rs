//! Player inventory 2×2 crafting entry point.
//!
//! The public `Stack` type and `result` signature are preserved; lookup now
//! delegates to the complete frozen registry in [`crate::crafting`]. Slot
//! interaction remains in the viewer screens.

/// An ingredient or result; `damage` is item metadata, not stack size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
}

/// Find the first matching recipe in the full native registry.
/// Slots are row-major; additional ingredients prevent a match.
#[must_use]
pub fn result(slots: [Option<Stack>; 4]) -> Option<Stack> {
    crate::crafting::result_2x2(slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_stack(value: &str) -> Option<Stack> {
        if value == "-" {
            return None;
        }
        let mut values = value.split(':');
        Some(Stack {
            id: values.next().unwrap().parse().unwrap(),
            count: values.next().unwrap().parse().unwrap(),
            damage: values.next().unwrap().parse().unwrap(),
        })
    }

    #[test]
    fn recipes_match_original_client_corpus() {
        let fixture = include_str!("../../../tests/fixtures/basic_crafting/native.tsv");
        for line in fixture.lines().skip(1) {
            let (name, expected) = line.split_once('\t').unwrap();
            let mut ids = [0; 4];
            let mut damage = [0; 4];
            if name.starts_with("log_") {
                let parts: Vec<_> = name.split('_').collect();
                let index: usize = parts[3].parse().unwrap();
                ids[index] = 17;
                damage[index] = parts[1].parse().unwrap();
            } else {
                ids = match name {
                    "sticks_left" => [5, 0, 5, 0],
                    "sticks_right" => [0, 5, 0, 5],
                    "horizontal_planks" => [5, 5, 0, 0],
                    "horizontal_planks_bottom" => [0, 0, 5, 5],
                    "crafting_table" => [5, 5, 5, 5],
                    "extra_item" => [5, 3, 5, 0],
                    _ => panic!("unknown corpus case {name}"),
                };
            }
            let grid = std::array::from_fn(|i| {
                (ids[i] != 0).then_some(Stack {
                    id: ids[i],
                    count: 1,
                    damage: damage[i],
                })
            });
            let actual = result(grid).map_or_else(
                || "-".to_string(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(actual, expected, "{name}");
        }
    }

    #[test]
    fn torch_recipes_match_native_oracle_inputs_and_outputs() {
        let fixture = include_str!("../../../tests/fixtures/basic_crafting/torch_native.tsv");
        for line in fixture.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let slots: [Option<Stack>; 4] = fields[1]
                .split(',')
                .map(parse_stack)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let expected = parse_stack(fields[2]);
            assert_eq!(result(slots), expected, "{}", fields[0]);
        }
    }

    #[test]
    fn utility_recipes_match_extension_oracle_inputs_and_outputs() {
        let fixture = include_str!("../../../tests/fixtures/basic_crafting/utility_native.tsv");
        for line in fixture.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let slots: [Option<Stack>; 4] = fields[1]
                .split(',')
                .map(parse_stack)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let expected = parse_stack(fields[2]);
            assert_eq!(result(slots), expected, "{}", fields[0]);
        }
    }

    #[test]
    fn material_recipes_match_original_client() {
        for line in include_str!("../../../tests/fixtures/basic_crafting/material_native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let slots: [Option<Stack>; 4] = fields[1]
                .split(',')
                .map(parse_stack)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            assert_eq!(result(slots), parse_stack(fields[2]), "{}", fields[0]);
        }
    }

    #[test]
    fn wool_dye_combinations_match_original_player_crafting() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/basic_crafting/wool_dye_native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let wool_damage = fields[0].parse().unwrap();
            let dye_damage = fields[1].parse().unwrap();
            let wool_slot: usize = fields[2].parse().unwrap();
            let dye_slot: usize = fields[3].parse().unwrap();
            let mut slots = [None; 4];
            slots[wool_slot] = Some(Stack {
                id: 35,
                count: 1,
                damage: wool_damage,
            });
            slots[dye_slot] = Some(Stack {
                id: 351,
                count: 1,
                damage: dye_damage,
            });
            assert_eq!(result(slots), parse_stack(fields[4]), "{line}");
            cases += 1;
        }
        assert_eq!(cases, 3072);
    }

    #[test]
    fn dye_mixes_match_native_for_all_pairs_and_slot_positions() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/basic_crafting/dye_mix_native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let first_damage = fields[0].parse().unwrap();
            let second_damage = fields[1].parse().unwrap();
            let first_slot: usize = fields[2].parse().unwrap();
            let second_slot: usize = fields[3].parse().unwrap();
            let mut slots = [None; 4];
            slots[first_slot] = Some(Stack {
                id: 351,
                count: 1,
                damage: first_damage,
            });
            slots[second_slot] = Some(Stack {
                id: 351,
                count: 1,
                damage: second_damage,
            });
            assert_eq!(result(slots), parse_stack(fields[4]), "{line}");
            cases += 1;
        }
        assert_eq!(cases, 3072);
        assert_eq!(
            result([
                Some(Stack {
                    id: 351,
                    count: 1,
                    damage: 0
                }),
                Some(Stack {
                    id: 351,
                    count: 1,
                    damage: 15
                }),
                Some(Stack {
                    id: 3,
                    count: 1,
                    damage: 0
                }),
                None,
            ]),
            None
        );
    }
}
