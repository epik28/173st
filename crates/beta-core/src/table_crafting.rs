//! 3×3 workbench recipe lookup backed by the full frozen native registry.
//!
//! The public `result` signature is preserved; slot interaction and output
//! clicks remain in the viewer screens. No smelting or GUI behavior here.

use crate::basic_crafting::Stack;

/// Find the first matching recipe in the full native registry.
/// The pattern is translated and may be reflected, as in the native
/// shaped-recipe matcher.
#[must_use]
pub fn result(grid: [Option<Stack>; 9]) -> Option<Stack> {
    crate::crafting::result_3x3(grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shears_recipe_matches_native_inventory_and_workbench() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/shears_recipe/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let cells: Vec<Option<Stack>> = f[2]
                .split(',')
                .map(|cell| {
                    if cell == "-" {
                        return None;
                    }
                    let p: Vec<u16> = cell.split(':').map(|v| v.parse().unwrap()).collect();
                    Some(Stack {
                        id: p[0],
                        count: p[1] as u8,
                        damage: p[2],
                    })
                })
                .collect();
            let actual = if f[1] == "2x2" {
                crate::basic_crafting::result(cells.try_into().unwrap())
            } else {
                result(cells.try_into().unwrap())
            };
            let text = actual.map_or_else(
                || "-".to_owned(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(text, f[3], "{row}");
            cases += 1;
        }
        assert_eq!(cases, 45);
    }

    #[test]
    fn lapis_and_bookshelf_recipes_match_native() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/lapis_bookshelf_crafting/native.tsv")
            .lines()
            .chain(
                include_str!("../../../tests/fixtures/lapis_bookshelf_crafting/unpack-native.tsv")
                    .lines(),
            )
            .filter(|row| !row.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let inputs: Vec<Option<Stack>> = f[2]
                .split(',')
                .map(|cell| {
                    if cell == "-" {
                        return None;
                    }
                    let p: Vec<u16> = cell.split(':').map(|v| v.parse().unwrap()).collect();
                    Some(Stack {
                        id: p[0],
                        count: p[1] as u8,
                        damage: p[2],
                    })
                })
                .collect();
            let actual = if f[1] == "2x2" {
                crate::basic_crafting::result(inputs.try_into().unwrap())
            } else {
                result(inputs.try_into().unwrap())
            };
            let text = actual.map_or_else(
                || "-".to_owned(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(text, f[3], "{row}");
            cases += 1;
        }
        assert_eq!(cases, 31);
    }

    #[test]
    fn block_pack_recipes_match_original_inventory_and_table() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/block_pack_crafting/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let inputs: Vec<Option<Stack>> = f[2]
                .split(',')
                .map(|cell| {
                    if cell == "-" {
                        return None;
                    }
                    let parts: Vec<u16> = cell.split(':').map(|v| v.parse().unwrap()).collect();
                    Some(Stack {
                        id: parts[0],
                        count: parts[1] as u8,
                        damage: parts[2],
                    })
                })
                .collect();
            let actual = if f[1] == "inventory2x2" {
                crate::basic_crafting::result(inputs.try_into().unwrap())
            } else {
                result(inputs.try_into().unwrap())
            };
            let expected = if f[3] == "-" {
                None
            } else {
                Some(Stack {
                    id: f[3].parse().unwrap(),
                    count: f[4].parse().unwrap(),
                    damage: f[5].parse().unwrap(),
                })
            };
            assert_eq!(actual, expected, "{row}");
            cases += 1;
        }
        assert_eq!(cases, 114);
    }

    #[test]
    fn armor_recipes_match_native_shapes_and_extra_items() {
        let patterns = [
            &["###", "# #"][..],
            &["# #", "###", "###"][..],
            &["###", "# #", "# #"][..],
            &["# #", "# #"][..],
        ];
        for row in include_str!("../../../tests/fixtures/table_armor_crafting/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = row.split('\t').collect();
            let material = fields[0].parse().unwrap();
            let shape: usize = fields[1].parse().unwrap();
            let y: usize = fields[3].parse().unwrap();
            let mut grid = [None; 9];
            for (dy, line) in patterns[shape].iter().enumerate() {
                for (x, c) in line.bytes().enumerate() {
                    if c == b'#' {
                        grid[(y + dy) * 3 + x] = Some(Stack {
                            id: material,
                            count: 1,
                            damage: 0,
                        });
                    }
                }
            }
            if fields[4] == "1" {
                *grid.iter_mut().find(|slot| slot.is_none()).unwrap() = Some(Stack {
                    id: 1,
                    count: 1,
                    damage: 0,
                });
            }
            let actual = result(grid).map_or_else(
                || "-".to_owned(),
                |s| format!("{}:{}:{}", s.id, s.count, s.damage),
            );
            assert_eq!(actual, fields[5], "{row}");
        }
    }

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
