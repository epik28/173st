//! Limited block drops available in the current viewer.
use beta_core::{
    block_drop,
    item_entities::{ItemEntities, spawn_block_drop},
    items::ItemStack,
    java_random::JavaRandom,
    mining,
};

/// Spawn audited cube drops after a block has actually been removed. The
/// caller supplies a renderability check so unsupported invisible drops are
/// not introduced into this temporary viewer.
pub fn spawn(
    entities: &mut ItemEntities,
    block: [i32; 3],
    state: (u8, u8),
    tool: Option<u16>,
    rng: &mut JavaRandom,
    visual_rng: &mut JavaRandom,
    is_renderable: impl Fn(u16, u8) -> bool,
) {
    let (id, metadata) = state;
    if id == 59 {
        if !mining::properties(id, tool).is_some_and(|p| p.can_harvest)
            || !is_renderable(295, 0)
            || !is_renderable(296, 0)
        {
            return;
        }
        let _ = beta_core::wheat_drop::harvest_with(metadata, rng, |item, rng| {
            let stack = ItemStack::new(item, 1, 0).expect("native crop drop is a valid stack");
            let random = std::array::from_fn(|_| visual_rng.next_double());
            entities.spawn(spawn_block_drop(stack, block, rng, random));
        });
        return;
    }
    // Native bookshelf drop count is zero, so no item or chance RNG is used.
    if id == 47 {
        return;
    }
    if !matches!(id, 1..=6 | 12..=18 | 22 | 24 | 31 | 35 | 41 | 42 | 45 | 48..=50 | 56..=58 | 60 | 80 | 82 | 87 | 89)
        || !mining::properties(id, tool).is_some_and(|p| p.can_harvest)
    {
        return;
    }
    // Block.dropBlockAsItemWithChance draws a chance before the item callback,
    // even when that callback yields no item. Sheared leaves use a separate
    // direct-spawn route, with no chance draw.
    let sheared_leaves = id == 18 && tool == Some(359);
    if id != 18 && id != 89 {
        rng.next_float();
    }
    let Some(drop) = block_drop::with_tool_random(id, metadata, tool, rng) else {
        return;
    };
    // Leaves decide count with nextInt(20) before the per-item chance draw.
    if (id == 18 && !sheared_leaves || id == 89) && drop.count != 0 {
        rng.next_float();
    }
    let Ok(stack) = ItemStack::new(drop.item_id, 1, u16::from(drop.damage)) else {
        return;
    };
    if !is_renderable(drop.item_id, drop.damage) {
        return;
    }
    for index in 0..drop.count {
        if index > 0 && !sheared_leaves {
            rng.next_float();
        }
        let random = std::array::from_fn(|_| visual_rng.next_double());
        entities.spawn(spawn_block_drop(stack, block, rng, random));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{geometry::Aabb, items::Inventory};

    #[test]
    fn lapis_and_bookshelf_drops_match_native_rng() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/safe_cube_harvest/native.tsv")
            .lines()
            .filter(|row| row.starts_with("drop\t22\t") || row.starts_with("drop\t47\t"))
        {
            let f: Vec<_> = row.split('\t').collect();
            let id: u8 = f[1].parse().unwrap();
            let mut rng = JavaRandom::new(f[4].parse().unwrap());
            let mut visual = JavaRandom::new(42);
            let mut entities = ItemEntities::default();
            spawn(
                &mut entities,
                [8, 64, 8],
                (id, 0),
                Some(257),
                &mut rng,
                &mut visual,
                |_, _| true,
            );
            let drops = entities
                .items()
                .iter()
                .map(|item| {
                    format!(
                        "{}:{}:{}",
                        item.stack.id(),
                        item.stack.count(),
                        item.stack.damage()
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(if drops.is_empty() { "-" } else { &drops }, f[12], "{row}");
            assert_eq!(rng.next_long(), f[13].parse::<i64>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 512);
        let mut tool_cases = 0;
        for row in include_str!("../../../tests/fixtures/safe_cube_harvest/native.tsv")
            .lines()
            .filter(|row| row.starts_with("tool\t22\t") || row.starts_with("tool\t47\t"))
        {
            let f: Vec<_> = row.split('\t').collect();
            let item: u16 = f[3].parse().unwrap();
            let props =
                mining::properties(f[1].parse().unwrap(), (item != 0).then_some(item)).unwrap();
            assert_eq!(props.can_harvest, f[7] == "1", "{row}");
            assert_eq!(
                props.speed.to_bits(),
                u32::from_str_radix(f[6], 16).unwrap(),
                "{row}"
            );
            tool_cases += 1;
        }
        assert_eq!(tool_cases, 32);
    }

    #[test]
    fn additional_block_harvests_match_native_items_and_world_rng() {
        let mut tool_cases = 0;
        let mut drop_cases = 0;
        for row in include_str!("../../../tests/fixtures/placeable_harvest/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let block: u8 = f[1].parse().unwrap();
            if f[0] == "tool" {
                let item: u16 = f[3].parse().unwrap();
                let p = mining::properties(block, (item != 0).then_some(item)).unwrap();
                assert_eq!(
                    p.hardness.to_bits(),
                    u32::from_str_radix(f[5], 16).unwrap(),
                    "{row}"
                );
                assert_eq!(
                    p.speed.to_bits(),
                    u32::from_str_radix(f[6], 16).unwrap(),
                    "{row}"
                );
                assert_eq!(p.can_harvest, f[7] == "1", "{row}");
                for (column, (underwater, on_ground)) in
                    [(false, true), (false, false), (true, true), (true, false)]
                        .into_iter()
                        .enumerate()
                {
                    assert_eq!(
                        mining::progress_per_tick(p, underwater, on_ground).to_bits(),
                        u32::from_str_radix(f[8 + column], 16).unwrap(),
                        "{row}"
                    );
                }
                tool_cases += 1;
                continue;
            }
            let tool = if block == 49 {
                278
            } else if block == 80 {
                256
            } else {
                257
            };
            let mut rng = JavaRandom::new(f[4].parse().unwrap());
            let mut visual = JavaRandom::new(42);
            let mut entities = ItemEntities::default();
            spawn(
                &mut entities,
                [8, 64, 8],
                (block, 0),
                Some(tool),
                &mut rng,
                &mut visual,
                |_, _| true,
            );
            let drops = entities
                .items()
                .iter()
                .map(|item| {
                    format!(
                        "{}:{}:{}",
                        item.stack.id(),
                        item.stack.count(),
                        item.stack.damage()
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(if drops.is_empty() { "-" } else { &drops }, f[12], "{row}");
            assert_eq!(rng.next_long(), f[13].parse::<i64>().unwrap(), "{row}");
            drop_cases += 1;
        }
        assert_eq!(tool_cases, 192);
        assert_eq!(drop_cases, 3072);
    }

    #[test]
    fn grass_can_spawn_pickable_seeds() {
        let mut saw_seeds = false;
        let mut saw_empty = false;
        for seed in 0..128 {
            let mut items = ItemEntities::default();
            let (mut rng, mut visual_rng) = (JavaRandom::new(seed * 9973), JavaRandom::new(0));
            spawn(
                &mut items,
                [0, 10, 0],
                (31, 1),
                None,
                &mut rng,
                &mut visual_rng,
                |id, meta| id == 295 && meta == 0,
            );
            if let Some(item) = items.items().first() {
                assert_eq!(item.stack, ItemStack::new(295, 1, 0).unwrap());
                saw_seeds = true;
            } else {
                saw_empty = true;
            }
        }
        assert!(saw_seeds && saw_empty);
    }

    #[test]
    fn grass_harvest_matches_native_world_rng_and_spawn() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/tall_grass_harvest/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let mut rng = JavaRandom::new(f[1].parse().unwrap());
            let mut visual = JavaRandom::new(123);
            let mut items = ItemEntities::default();
            spawn(
                &mut items,
                [8, 64, 8],
                (31, f[0].parse().unwrap()),
                None,
                &mut rng,
                &mut visual,
                |id, data| id == 295 && data == 0,
            );
            assert_eq!(items.items().len(), f[2].parse::<usize>().unwrap(), "{row}");
            if let Some(item) = items.items().first() {
                assert_eq!(item.stack.id(), f[3].parse().unwrap(), "{row}");
                assert_eq!(item.stack.damage(), f[4].parse().unwrap(), "{row}");
            }
            assert_eq!(rng.next_long(), f[5].parse().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 384);
    }

    #[test]
    fn simple_block_harvest_matches_full_native_spawn_and_rng() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/generic_harvest/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let mut rng = JavaRandom::new(f[2].parse().unwrap());
            let mut visual = JavaRandom::new(42);
            let mut entities = ItemEntities::default();
            spawn(
                &mut entities,
                [8, 64, 8],
                (f[0].parse().unwrap(), f[1].parse().unwrap()),
                Some(257),
                &mut rng,
                &mut visual,
                |_, _| true,
            );
            let drops = entities
                .items()
                .iter()
                .map(|item| {
                    format!(
                        "{}:{}:{}",
                        item.stack.id(),
                        item.stack.count(),
                        item.stack.damage()
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(if drops.is_empty() { "-" } else { &drops }, f[3], "{row}");
            assert_eq!(rng.next_long(), f[4].parse().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 2560);
    }

    #[test]
    fn sheared_leaf_harvest_matches_native_spawn_and_rng() {
        let mut checked = 0;
        for row in include_str!("../../../tests/fixtures/sheared_leaf_harvest/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let mut rng = JavaRandom::new(f[1].parse().unwrap());
            let mut visual = JavaRandom::new(42);
            let mut entities = ItemEntities::default();
            spawn(
                &mut entities,
                [8, 64, 8],
                (18, f[0].parse().unwrap()),
                Some(359),
                &mut rng,
                &mut visual,
                |_, _| true,
            );
            assert_eq!(entities.items().len(), 1, "{row}");
            assert_eq!(
                entities.items()[0].stack.id(),
                f[2].parse().unwrap(),
                "{row}"
            );
            assert_eq!(
                entities.items()[0].stack.damage(),
                f[3].parse().unwrap(),
                "{row}"
            );
            assert_eq!(rng.next_long(), f[4].parse().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 256);
    }

    #[test]
    fn coal_and_diamond_ore_require_native_harvest_tools() {
        for (block, good_tool, item) in [(16, 270, 263), (56, 257, 264)] {
            for (tool, expected) in [(None, false), (Some(good_tool), true)] {
                let mut entities = ItemEntities::default();
                let (mut rng, mut visual_rng) = (JavaRandom::new(0), JavaRandom::new(1));
                spawn(
                    &mut entities,
                    [0, 10, 0],
                    (block, 0),
                    tool,
                    &mut rng,
                    &mut visual_rng,
                    |id, data| id == item && data == 0,
                );
                assert_eq!(
                    !entities.items().is_empty(),
                    expected,
                    "block {block}, tool {tool:?}"
                );
                if expected {
                    assert_eq!(entities.items()[0].stack.id(), item);
                }
            }
        }
        let mut entities = ItemEntities::default();
        let (mut rng, mut visual_rng) = (JavaRandom::new(0), JavaRandom::new(1));
        spawn(
            &mut entities,
            [0, 10, 0],
            (56, 0),
            Some(270),
            &mut rng,
            &mut visual_rng,
            |_, _| true,
        );
        assert!(
            entities.items().is_empty(),
            "wooden pickaxe cannot harvest diamond ore"
        );
    }

    #[test]
    fn sand_and_raw_ores_drop_only_with_native_harvest_tools() {
        for (block, tool, denied) in [
            (12, None, None),
            (14, Some(257), Some(270)),
            (15, Some(274), Some(270)),
        ] {
            let mut entities = ItemEntities::default();
            let (mut rng, mut visual_rng) = (JavaRandom::new(0), JavaRandom::new(1));
            spawn(
                &mut entities,
                [0, 10, 0],
                (block, 0),
                tool,
                &mut rng,
                &mut visual_rng,
                |id, data| id == u16::from(block) && data == 0,
            );
            assert_eq!(entities.items().len(), 1, "block {block}");
            assert_eq!(
                entities.items()[0].stack,
                ItemStack::new(u16::from(block), 1, 0).unwrap()
            );
            if let Some(tool) = denied {
                let mut rejected = ItemEntities::default();
                spawn(
                    &mut rejected,
                    [0, 10, 0],
                    (block, 0),
                    Some(tool),
                    &mut rng,
                    &mut visual_rng,
                    |_, _| true,
                );
                assert!(rejected.items().is_empty(), "block {block}, tool {tool}");
            }
        }
    }

    #[test]
    fn clay_block_drops_four_pickable_clay_balls() {
        let mut entities = ItemEntities::default();
        let (mut rng, mut visual_rng) = (JavaRandom::new(0), JavaRandom::new(1));
        spawn(
            &mut entities,
            [0, 10, 0],
            (82, 0),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| id == 337 && data == 0,
        );
        assert_eq!(entities.items().len(), 4);
        assert!(
            entities
                .items()
                .iter()
                .all(|item| item.stack == ItemStack::new(337, 1, 0).unwrap())
        );
        for _ in 0..10 {
            for index in 0..4 {
                entities.tick_one(index, &[], None);
            }
        }
        let mut inventory = Inventory::new();
        entities.pickup(
            &mut inventory,
            Aabb::new([-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]),
            true,
        );
        assert!(entities.items().is_empty());
        assert_eq!(
            inventory.stack_at(0).unwrap(),
            Some(ItemStack::new(337, 4, 0).unwrap())
        );
    }

    #[test]
    fn mined_coal_can_be_picked_up_and_used_for_torches() {
        let mut entities = ItemEntities::default();
        let (mut rng, mut visual_rng) = (JavaRandom::new(0), JavaRandom::new(1));
        spawn(
            &mut entities,
            [0, 10, 0],
            (16, 0),
            Some(270),
            &mut rng,
            &mut visual_rng,
            |id, data| id == 263 && data == 0,
        );
        for _ in 0..10 {
            entities.tick_one(0, &[], None);
        }
        let mut inventory = Inventory::new();
        entities.pickup(
            &mut inventory,
            Aabb::new([-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]),
            true,
        );
        assert!(entities.items().is_empty());
        let coal = inventory.stack_at(0).unwrap().unwrap();
        assert_eq!(coal, ItemStack::new(263, 1, 0).unwrap());
        let item = |id| {
            Some(beta_core::basic_crafting::Stack {
                id,
                count: 1,
                damage: 0,
            })
        };
        assert_eq!(
            beta_core::basic_crafting::result([item(coal.id()), None, item(280), None]),
            Some(beta_core::basic_crafting::Stack {
                id: 50,
                count: 4,
                damage: 0
            })
        );
    }

    #[test]
    fn wheat_drops_and_rng_match_native_harvest() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/wheat_drop/native.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let fields: Vec<_> = row.split('\t').collect();
            let meta: u8 = fields[0].parse().unwrap();
            let seed: i64 = fields[1].parse().unwrap();
            let expected: Vec<u16> = if fields[2] == "-" {
                Vec::new()
            } else {
                fields[2]
                    .split(',')
                    .map(|item| item.split(':').next().unwrap().parse().unwrap())
                    .collect()
            };
            let mut entities = ItemEntities::default();
            let mut rng = JavaRandom::new(seed);
            let mut visual_rng = JavaRandom::new(1);
            spawn(
                &mut entities,
                [8, 10, 8],
                (59, meta),
                None,
                &mut rng,
                &mut visual_rng,
                |id, data| matches!(id, 295 | 296) && data == 0,
            );
            assert_eq!(
                entities
                    .items()
                    .iter()
                    .map(|item| item.stack.id())
                    .collect::<Vec<_>>(),
                expected,
                "{row}"
            );
            assert_eq!(rng.next_int(), fields[3].parse::<i32>().unwrap(), "{row}");
            cases += 1;
        }
        assert_eq!(cases, 2048);
    }

    #[test]
    fn crafted_planks_and_table_can_be_recovered_after_breaking() {
        for id in [5, 58] {
            let mut entities = ItemEntities::default();
            let (mut rng, mut visual_rng) = (JavaRandom::new(42), JavaRandom::new(43));
            spawn(
                &mut entities,
                [0, 10, 0],
                (id, 0),
                None,
                &mut rng,
                &mut visual_rng,
                |item, data| item == u16::from(id) && data == 0,
            );
            assert_eq!(entities.items().len(), 1);
            assert_eq!(entities.items()[0].stack.id(), u16::from(id));
        }
    }

    #[test]
    fn native_gravel_outcomes_spawn_and_pick_up_with_supported_icons() {
        // Native full-harvest fixture includes the chance draw before gravel's
        // nextInt(10): seed 69811 produces flint, while seed 0 gives gravel.
        for (seed, expected_id) in [(69811, 318), (0, 13)] {
            let mut entities = ItemEntities::default();
            let mut inventory = Inventory::new();
            let (mut rng, mut visual_rng) = (JavaRandom::new(seed), JavaRandom::new(43));
            spawn(
                &mut entities,
                [0, 10, 0],
                (13, 0),
                None,
                &mut rng,
                &mut visual_rng,
                |item, data| crate::inventory_screen::item_icon_uv(item, u16::from(data)).is_ok(),
            );
            assert_eq!(entities.items().len(), 1, "seed {seed}");
            assert_eq!(entities.items()[0].stack.id(), expected_id, "seed {seed}");

            for _ in 0..10 {
                entities.tick_one(0, &[], None);
            }
            let player_box = Aabb::new([-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]);
            entities.pickup(&mut inventory, player_box, true);
            assert!(entities.items().is_empty(), "seed {seed}");
            assert_eq!(
                inventory.stack_at(0).unwrap(),
                Some(ItemStack::new(expected_id, 1, 0).unwrap()),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn saplings_drop_their_species_even_with_growth_metadata() {
        for metadata in 0..16 {
            let mut entities = ItemEntities::default();
            let (mut rng, mut visual_rng) = (JavaRandom::new(42), JavaRandom::new(43));
            spawn(
                &mut entities,
                [0, 10, 0],
                (6, metadata),
                None,
                &mut rng,
                &mut visual_rng,
                |id, data| id == 6 && data == metadata & 3,
            );
            assert_eq!(entities.items().len(), 1, "metadata {metadata}");
            assert_eq!(entities.items()[0].stack.damage(), u16::from(metadata & 3));
        }
    }

    #[test]
    fn native_leaf_callbacks_spawn_sapling_or_sheared_leaf_and_pick_up() {
        for (seed, tool, expected_id, expected_damage, expected_count) in [
            (0, None, 6, 2, 1),
            (1, None, 6, 0, 0),
            (0, Some(359), 18, 2, 1),
        ] {
            let mut entities = ItemEntities::default();
            let mut inventory = Inventory::new();
            let (mut rng, mut visual_rng) = (JavaRandom::new(seed), JavaRandom::new(45));
            spawn(
                &mut entities,
                [0, 10, 0],
                (18, 2),
                tool,
                &mut rng,
                &mut visual_rng,
                |id, data| crate::inventory_screen::item_icon_uv(id, u16::from(data)).is_ok(),
            );
            assert_eq!(
                entities.items().len(),
                expected_count,
                "seed {seed}, tool {tool:?}"
            );
            if expected_count == 0 {
                continue;
            }
            assert_eq!(entities.items()[0].stack.id(), expected_id);
            assert_eq!(entities.items()[0].stack.damage(), expected_damage);
            for _ in 0..10 {
                entities.tick_one(0, &[], None);
            }
            entities.pickup(
                &mut inventory,
                Aabb::new([-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]),
                true,
            );
            assert!(entities.items().is_empty());
            assert_eq!(
                inventory.stack_at(0).unwrap(),
                Some(ItemStack::new(expected_id, 1, expected_damage).unwrap())
            );
        }
    }

    #[test]
    fn mined_stone_spawns_then_is_pickable_after_delay() {
        let mut items = ItemEntities::default();
        let mut inventory = Inventory::new();
        let (mut rng, mut visual_rng) = (JavaRandom::new(42), JavaRandom::new(43));
        spawn(
            &mut items,
            [0, 10, 0],
            (1, 0),
            Some(270),
            &mut rng,
            &mut visual_rng,
            |id, data| (id, data) == (4, 0),
        );
        assert_eq!(items.items().len(), 1);
        assert_eq!(items.items()[0].stack.id(), 4);
        assert_eq!(items.items()[0].entity.tick.pickup_delay, 10);
        let player_box = Aabb::new([-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]);
        for expected in (1..=10).rev() {
            items.pickup(&mut inventory, player_box, true);
            assert_eq!(items.items()[0].entity.tick.pickup_delay, expected);
            assert_eq!(inventory.stack_at(0).unwrap(), None);
            items.tick_one(0, &[], None);
        }
        items.pickup(&mut inventory, player_box, true);
        assert!(items.items().is_empty());
        assert_eq!(
            inventory.stack_at(0).unwrap(),
            Some(ItemStack::new(4, 1, 0).unwrap())
        );
    }

    #[test]
    fn mined_torch_drops_torch_item_with_the_native_stack_state() {
        let mut items = ItemEntities::default();
        let (mut rng, mut visual_rng) = (JavaRandom::new(42), JavaRandom::new(43));
        spawn(
            &mut items,
            [2, 12, 4],
            (50, 5),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| (id, data) == (50, 0),
        );
        assert_eq!(items.items().len(), 1);
        assert_eq!(items.items()[0].stack, ItemStack::new(50, 1, 0).unwrap());
        assert_eq!(items.items()[0].entity.tick.pickup_delay, 10);
    }

    #[test]
    fn bare_hand_stone_and_unrenderable_drops_do_not_spawn() {
        let mut items = ItemEntities::default();
        let (mut rng, mut visual_rng) = (JavaRandom::new(42), JavaRandom::new(43));
        spawn(
            &mut items,
            [0, 10, 0],
            (1, 0),
            None,
            &mut rng,
            &mut visual_rng,
            |_, _| true,
        );
        assert!(items.items().is_empty());
        spawn(
            &mut items,
            [0, 10, 0],
            (1, 0),
            Some(270),
            &mut rng,
            &mut visual_rng,
            |_, _| false,
        );
        assert!(items.items().is_empty());
    }
}
