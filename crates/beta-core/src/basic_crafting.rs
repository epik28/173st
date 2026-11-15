//! Small, native-observed subset of the player inventory's 2×2 recipes.
//! This does not implement crafting-slot interaction or the complete recipe set.

/// An ingredient or result; `damage` is item metadata, not stack size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
}

/// Find one of the bounded recipes captured in `basic_crafting/*.tsv`.
/// Slots are row-major. Additional ingredients prevent a match.
#[must_use]
pub fn result(slots: [Option<Stack>; 4]) -> Option<Stack> {
    if slots.iter().flatten().any(|stack| {
        stack.count == 0
            || (stack.damage != 0
                && !matches!(stack.id, 5 | 17)
                && !(stack.id == 263 && stack.damage == 1))
    }) {
        return None;
    }
    let ids = slots.map(|stack| stack.map(|s| s.id).unwrap_or(0));
    let (id, count, damage) = if ids.iter().filter(|&&id| id == 17).count() == 1
        && ids.iter().filter(|&&id| id != 0).count() == 1
    {
        (5, 4, 0)
    } else if ids.iter().filter(|&&id| id == 352).count() == 1
        && ids.iter().filter(|&&id| id != 0).count() == 1
    {
        (351, 3, 15)
    } else if matches!(ids, [263, 0, 280, 0] | [0, 263, 0, 280]) {
        (50, 4, 0)
    } else {
        match ids {
            [5, 0, 5, 0] | [0, 5, 0, 5] => (280, 4, 0),
            [5, 5, 0, 0] | [0, 0, 5, 5] => (72, 1, 0),
            [5, 5, 5, 5] => (58, 1, 0),
            [287, 287, 287, 287] => (35, 1, 0),
            _ => return None,
        }
    };
    Some(Stack { id, count, damage })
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
}
