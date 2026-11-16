//! Audited subset of 3×3 crafting-table recipes. No UI or consumption.

use crate::basic_crafting::Stack;

/// Find a captured tool recipe in a row-major 3×3 grid. The pattern is
/// translated and may be reflected, as in the native shaped-recipe matcher.
#[must_use]
pub fn result(grid: [Option<Stack>; 9]) -> Option<Stack> {
    if grid.iter().flatten().any(|stack| {
        stack.count == 0
            || !(stack.damage == 0
                || matches!(stack.id, 4 | 5 | 17)
                || stack.id == 351 && stack.damage <= 15
                || stack.id == 263 && stack.damage == 1)
    }) {
        return None;
    }
    let ids = grid.map(|s| s.map_or(0, |stack| stack.id));
    // Native dye recipes are shapeless, including slots that do not fit
    // inside a 2×2 window of the crafting table.
    let mut items = grid.iter().flatten().copied();
    if let (Some(a), Some(b), None) = (items.next(), items.next(), items.next())
        && ((matches!(a.id, 35 | 351) && b.id == 351) || (a.id == 351 && b.id == 35))
    {
        return crate::basic_crafting::result([Some(a), Some(b), None, None]);
    }
    for (material, outputs) in [
        (5, [270, 268, 269, 271, 290]),
        (4, [274, 272, 273, 275, 291]),
        (265, [257, 267, 256, 258, 292]),
        (264, [278, 276, 277, 279, 293]),
        (266, [285, 283, 284, 286, 294]),
    ] {
        let patterns: [(&[u16], usize, usize); 5] = [
            (&[material, material, material, 0, 280, 0, 0, 280, 0], 3, 3),
            (&[material, material, 280], 1, 3),
            (&[material, 280, 280], 1, 3),
            (&[material, material, material, 280, 0, 280], 2, 3),
            (&[material, material, 0, 280, 0, 280], 2, 3),
        ];
        for (index, (pattern, width, height)) in patterns.iter().enumerate() {
            for y in 0..=3 - height {
                for x in 0..=3 - width {
                    for mirrored in [false, true] {
                        let matches = (0..3).all(|row| {
                            (0..3).all(|column| {
                                let expected = if row >= y
                                    && row < y + height
                                    && column >= x
                                    && column < x + width
                                {
                                    let local = column - x;
                                    pattern[(row - y) * width
                                        + if mirrored { width - 1 - local } else { local }]
                                } else {
                                    0
                                };
                                ids[row * 3 + column] == expected
                            })
                        });
                        if matches {
                            return Some(Stack {
                                id: outputs[index],
                                count: 1,
                                damage: 0,
                            });
                        }
                    }
                }
            }
        }
    }
    // Other common shaped recipes whose ingredients and outputs are in the
    // supported item registry. Match only exact shapes, translated and (for
    // symmetric recipes) reflected like the native shaped-recipe matcher.
    for (pattern, width, height, output, count) in [
        (&[296, 296, 296][..], 3, 1, 297, 1), // bread
        (&[338, 338, 338][..], 3, 1, 339, 3), // paper
        (&[318, 280, 288][..], 1, 3, 262, 4), // arrows
        (&[0, 0, 280, 0, 280, 287, 280, 0, 287][..], 3, 3, 346, 1), // fishing rod
        (&[0, 280, 287, 280, 0, 287, 0, 280, 287][..], 3, 3, 261, 1), // bow
        (&[5, 0, 5, 0, 5, 0][..], 3, 2, 281, 4), // bowl
        (&[5, 5, 5, 5, 0, 5, 5, 5, 5][..], 3, 3, 54, 1), // chest
        (&[4, 4, 4, 4, 0, 4, 4, 4, 4][..], 3, 3, 61, 1), // furnace
    ] {
        for y in 0..=3 - height {
            for x in 0..=3 - width {
                for mirrored in [false, true] {
                    let matches = (0..3).all(|row| {
                        (0..3).all(|column| {
                            let expected = if row >= y
                                && row < y + height
                                && column >= x
                                && column < x + width
                            {
                                let local = column - x;
                                pattern[(row - y) * width
                                    + if mirrored { width - 1 - local } else { local }]
                            } else {
                                0
                            };
                            ids[row * 3 + column] == expected
                        })
                    });
                    if matches {
                        return Some(Stack {
                            id: output,
                            count,
                            damage: 0,
                        });
                    }
                }
            }
        }
    }
    // The workbench uses the same recipe registry: a 2×2 recipe can be
    // positioned anywhere in the larger grid, provided outside slots are empty.
    for y in 0..=1 {
        for x in 0..=1 {
            if (0..3).any(|row| {
                (0..3).any(|column| {
                    (row < y || row >= y + 2 || column < x || column >= x + 2)
                        && grid[row * 3 + column].is_some()
                })
            }) {
                continue;
            }
            let input = [
                grid[y * 3 + x],
                grid[y * 3 + x + 1],
                grid[(y + 1) * 3 + x],
                grid[(y + 1) * 3 + x + 1],
            ];
            if let Some(result) = crate::basic_crafting::result(input) {
                return Some(result);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_and_fishing_rods_match_native() {
        for line in include_str!("../../../tests/fixtures/table_crafting/combat_native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let ids: Vec<u16> = fields[1].split(',').map(|s| s.parse().unwrap()).collect();
            let grid = std::array::from_fn(|i| {
                (ids[i] != 0).then_some(Stack {
                    id: ids[i],
                    count: 1,
                    damage: 0,
                })
            });
            let actual = result(grid).map_or_else(
                || "-".to_string(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(actual, fields[2], "{}", fields[0]);
        }
    }

    #[test]
    fn dye_recipes_match_original_in_every_table_slot_pair() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/table_crafting/dye_native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let first_id = fields[0].parse().unwrap();
            let first_damage = fields[1].parse().unwrap();
            let second_damage = fields[2].parse().unwrap();
            let first_slot: usize = fields[3].parse().unwrap();
            let second_slot: usize = fields[4].parse().unwrap();
            let mut grid = [None; 9];
            grid[first_slot] = Some(Stack {
                id: first_id,
                count: 1,
                damage: first_damage,
            });
            grid[second_slot] = Some(Stack {
                id: 351,
                count: 1,
                damage: second_damage,
            });
            let actual = result(grid).map_or_else(
                || "-".to_string(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(actual, fields[5], "{line}");
            cases += 1;
        }
        assert_eq!(cases, 36864);
    }

    #[test]
    fn tool_recipes_match_original_client() {
        for line in include_str!("../../../tests/fixtures/table_crafting/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            let ids: Vec<u16> = fields[1].split(',').map(|s| s.parse().unwrap()).collect();
            let metadata: Vec<u16> = match fields[0] {
                "wood_pickaxe_mixed" => vec![0, 1, 2, 0, 0, 0, 0, 0, 0],
                "torch_charcoal_right" => vec![0, 0, 0, 0, 0, 1, 0, 0, 0],
                "wooden_pickaxe_plank_meta4" => vec![4, 0, 0, 0, 0, 0, 0, 0, 0],
                "wooden_pickaxe_stick_meta_bad" => vec![0, 0, 0, 0, 1, 0, 0, 0, 0],
                "stone_pickaxe_ore_meta_bad" => vec![1, 0, 0, 0, 0, 0, 0, 0, 0],
                "iron_pickaxe_ore_meta_bad"
                | "diamond_pickaxe_ore_meta_bad"
                | "gold_pickaxe_ore_meta_bad" => vec![1, 0, 0, 0, 0, 0, 0, 0, 0],
                "bow_stick_meta_bad" => vec![0, 1, 0, 0, 0, 0, 0, 0, 0],
                "bow_string_meta_bad" => vec![0, 0, 0, 0, 0, 0, 0, 0, 1],
                "torch_coal_meta2" => vec![0, 0, 0, 0, 0, 2, 0, 0, 0],
                "2x2_sticks_plank_meta4" => vec![4, 0, 0, 4, 0, 0, 0, 0, 0],
                "2x2_torch_charcoal" => vec![1, 0, 0, 0, 0, 0, 0, 0, 0],
                "2x2_torch_coal_meta2" => vec![2, 0, 0, 0, 0, 0, 0, 0, 0],
                _ => vec![0; 9],
            };
            let grid = std::array::from_fn(|i| {
                (ids[i] != 0).then_some(Stack {
                    id: ids[i],
                    count: 1,
                    damage: metadata[i],
                })
            });
            let actual = result(grid).map_or_else(
                || "-".to_string(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(actual, fields[2], "{}", fields[0]);
        }
    }
}
