//! Small, native-observed subset of the player inventory's 2×2 recipes.
//! This does not implement crafting-slot interaction or the complete recipe set.

/// An ingredient or result; `damage` is item metadata, not stack size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
}

/// Find one of the recipes captured in `basic_crafting/native.tsv`.
/// Slots are row-major. Additional ingredients prevent a match.
#[must_use]
pub fn result(slots: [Option<Stack>; 4]) -> Option<Stack> {
    if slots.iter().flatten().any(|stack| {
        stack.count == 0
            || (stack.id == 17 && stack.damage > 3)
            || (stack.id == 5 && stack.damage != 0)
    }) {
        return None;
    }
    let ids = slots.map(|stack| stack.map(|s| s.id).unwrap_or(0));
    let (id, count) = if ids.iter().filter(|&&id| id == 17).count() == 1
        && ids.iter().filter(|&&id| id != 0).count() == 1
    {
        (5, 4)
    } else {
        match ids {
            [5, 0, 5, 0] | [0, 5, 0, 5] => (280, 4),
            [5, 5, 0, 0] | [0, 0, 5, 5] => (72, 1),
            [5, 5, 5, 5] => (58, 1),
            _ => return None,
        }
    };
    Some(Stack {
        id,
        count,
        damage: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
