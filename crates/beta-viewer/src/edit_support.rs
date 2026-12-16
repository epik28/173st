use crate::{CapturedSeedAction, RayShape, crop_support};
use beta_core::block::{BlockEdit, BlockScene};
use beta_core::chunk::{BlockData, split_block_coord};
use beta_core::fluids::FluidPos;
use beta_view::{BlockMapping, SceneChunk};
use beta_viewer::fluid_runtime::CapturedFluidSeedAction;
use std::collections::BTreeMap;
type PlantSupportDrop = ((i32, i32, i32), u8);

pub(crate) fn saplings_losing_support(
    before: &BlockScene,
    after: &BlockScene,
    changed: &[(i32, i32, i32)],
) -> Result<Vec<PlantSupportDrop>, Box<dyn std::error::Error>> {
    let mut candidates = BTreeMap::new();
    for &(x, y, z) in changed {
        let Some(above_y) = y.checked_add(1).filter(|y| *y < 128) else {
            continue;
        };
        let (Some(old_support), Some(new_support), Some(old_sapling), Some(new_sapling)) = (
            before.block(x, y, z)?,
            after.block(x, y, z)?,
            before.block(x, above_y, z)?,
            after.block(x, above_y, z)?,
        ) else {
            continue;
        };
        if old_sapling.id == 6
            && old_sapling.id == new_sapling.id
            && old_sapling.metadata == new_sapling.metadata
            && beta_viewer::sapling_support::support_loss_drop(
                old_sapling.metadata,
                old_support.id,
                new_support.id,
            )
            .is_some()
        {
            candidates.insert((x, above_y, z), old_sapling.metadata);
        }
    }
    Ok(candidates.into_iter().collect())
}

pub(crate) fn crops_losing_support(
    before: &BlockScene,
    after: &BlockScene,
    changed: &[(i32, i32, i32)],
) -> Result<Vec<PlantSupportDrop>, Box<dyn std::error::Error>> {
    let mut candidates = BTreeMap::new();
    for &(x, y, z) in changed {
        let Some(above_y) = y.checked_add(1).filter(|y| *y < 128) else {
            continue;
        };
        let (Some(old_support), Some(new_support), Some(old_crop), Some(new_crop)) = (
            before.block(x, y, z)?,
            after.block(x, y, z)?,
            before.block(x, above_y, z)?,
            after.block(x, above_y, z)?,
        ) else {
            continue;
        };
        if old_crop.id == 59
            && old_crop.id == new_crop.id
            && old_crop.metadata == new_crop.metadata
            && crop_support::loses_support(old_support.id, new_support.id)
        {
            candidates.insert((x, above_y, z), old_crop.metadata);
        }
    }
    Ok(candidates.into_iter().collect())
}

pub(crate) fn interaction_shape(mappings: &[BlockMapping], id: u8, metadata: u8) -> RayShape {
    if id == 18 && metadata <= 15 {
        return RayShape::Leaves;
    }
    if id == 59 && metadata <= 15 {
        return RayShape::Wheat;
    }
    if id == 6 && metadata <= 15 {
        return RayShape::Sapling;
    }
    if id == 50 && metadata <= 15 {
        return RayShape::Torch;
    }
    if id == 81 {
        return RayShape::Cactus;
    }
    if matches!(id, 53 | 67) && metadata < 4 {
        return RayShape::Stairs;
    }
    if matches!(id, 64 | 71) && metadata <= 15 {
        return RayShape::Door;
    }
    if id == 60 && metadata <= 15 {
        return RayShape::Farmland;
    }
    if mappings.iter().any(|mapping| {
        mapping.key.id == id && mapping.key.metadata == metadata && mapping.is_renderable_cube()
    }) {
        RayShape::FullCube
    } else {
        match (id, metadata) {
            (44, 0) => RayShape::LowerSlab,
            (31, 0..=2) => RayShape::TallGrass,
            (8, 0) => RayShape::Liquid,
            _ => RayShape::Unsupported,
        }
    }
}

pub(crate) fn dirty_chunk_union(edit: &[(i32, i32)], relight: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut result = edit.to_vec();
    result.extend_from_slice(relight);
    result.sort_unstable();
    result.dedup();
    result
}

/// The accepted viewer edit hook still reports the original water-shaped
/// captured action; only the runtime it feeds is fluid-generalized.
pub(crate) fn fluid_seed_action(action: CapturedSeedAction) -> CapturedFluidSeedAction {
    match action {
        CapturedSeedAction::PlaceFlowing(position) => CapturedFluidSeedAction::PlaceFlowing {
            position,
            id: beta_core::fluids::WATER_FLOW,
        },
        CapturedSeedAction::PlaceAdjacentSolidAndNotify(position) => {
            CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify { position }
        }
        CapturedSeedAction::RemoveSourceSupportAndNotify(position) => {
            CapturedFluidSeedAction::RemoveSourceSupportAndNotify { position }
        }
    }
}

pub(crate) fn captured_seed_action_for_edit(
    before: &BlockScene,
    after: &BlockScene,
    breaking: bool,
    hit_id: u8,
    edit: &BlockEdit,
) -> Option<CapturedSeedAction> {
    if !edit.additional_changed.is_empty() {
        return None;
    }
    let (x, y, z) = edit.changed;
    if breaking
        && hit_id == 1
        && before
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|b| b.id == 1)
    {
        let water_y = y.checked_add(1)?;
        return before
            .block(x, water_y, z)
            .ok()
            .flatten()
            .filter(|water| water.id == 9 && water.metadata == 0)
            .map(|_| CapturedSeedAction::RemoveSourceSupportAndNotify(edit.changed));
    }
    if !breaking
        && before
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|block| block.id == 0)
        && after
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|block| block.id == 1 && block.metadata == 0)
    {
        let water_x = x.checked_sub(1)?;
        let support_y = y.checked_sub(1)?;
        let water = before.block(water_x, y, z).ok().flatten()?;
        let support = before.block(water_x, support_y, z).ok().flatten()?;
        if water.id == 9 && water.metadata == 0 && support.id == 1 {
            return Some(CapturedSeedAction::PlaceAdjacentSolidAndNotify(
                edit.changed,
            ));
        }
    }
    None
}

pub(crate) fn captured_horizontal_water_edit(
    before: &BlockScene,
    after: &BlockScene,
    breaking: bool,
    edit: &BlockEdit,
) -> Option<FluidPos> {
    if !edit.additional_changed.is_empty() {
        return None;
    }
    let (x, y, z) = edit.changed;
    let old = before.block(x, y, z).ok().flatten()?;
    let new = after.block(x, y, z).ok().flatten()?;
    let expected = if breaking { (1, 0) } else { (0, 1) };
    if (old.id, new.id) != expected || old.metadata != 0 || new.metadata != 0 {
        return None;
    }
    let support_y = y.checked_sub(1)?;
    let mut candidates = Vec::new();
    for (dx, dz) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
        let (Some(wx), Some(wz)) = (x.checked_add(dx), z.checked_add(dz)) else {
            continue;
        };
        let water = before.block(wx, y, wz).ok().flatten();
        let support = before.block(wx, support_y, wz).ok().flatten();
        if water.is_some_and(|b| b.id == 9 && b.metadata == 0) && support.is_some_and(|b| b.id == 1)
        {
            candidates.push((wx, y, wz));
        }
    }
    (candidates.len() == 1).then(|| candidates[0])
}

pub(crate) fn sync_edited_blocks(
    block_scene: &BlockScene,
    scene_chunks: &mut [SceneChunk],
    changed: &[(i32, i32, i32)],
) -> Result<(), Box<dyn std::error::Error>> {
    for &(x, y, z) in changed {
        let value: BlockData = block_scene
            .block(x, y, z)?
            .ok_or("edited cell is no longer loaded")?;
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let chunk = scene_chunks
            .iter_mut()
            .find(|chunk| chunk.x == chunk_x && chunk.z == chunk_z)
            .ok_or("edited chunk is not in the disposable scene")?;
        chunk.data.set(local_x, y as u8, local_z, value)?;
    }
    Ok(())
}

/// Native `fd.a` area check over a loaded scene: the Y box must fit
/// `0..128` and every overlapping chunk must be present. Used for the
/// ±8 scheduling check after player edits (the tick adapter below uses
/// the same helper against its working scene).
pub(crate) fn scene_area_loaded(
    scene: &BlockScene,
    (x, y, z): (i32, i32, i32),
    radius: i32,
) -> bool {
    if radius < 0 {
        return false;
    }
    let (Some(x0), Some(x1), Some(y0), Some(y1), Some(z0), Some(z1)) = (
        x.checked_sub(radius),
        x.checked_add(radius),
        y.checked_sub(radius),
        y.checked_add(radius),
        z.checked_sub(radius),
        z.checked_add(radius),
    ) else {
        return false;
    };
    if y0 < 0 || y1 >= 128 {
        return false;
    }
    let (cx0, _) = split_block_coord(x0);
    let (cx1, _) = split_block_coord(x1);
    let (cz0, _) = split_block_coord(z0);
    let (cz1, _) = split_block_coord(z1);
    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let (Some(px), Some(pz)) = (cx.checked_mul(16), cz.checked_mul(16)) else {
                return false;
            };
            if !matches!(scene.block(px, 64, pz), Ok(Some(_))) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::block::{BlockSceneBounds, BlockSceneChunk};
    use beta_core::chunk::ChunkData;
    use beta_view::BlockStateKey;
    use beta_viewer::water_runtime::{CapturedSeedAction, WaterRuntime};

    fn block_scene_with(states: &[(i32, i32, i32, u8)]) -> BlockScene {
        let mut data = ChunkData::new();
        for &(x, y, z, id) in states {
            data.set(
                x as u8,
                y as u8,
                z as u8,
                BlockData {
                    id,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap()
    }

    #[test]
    fn sapling_support_loss_only_uses_observed_loaded_transitions() {
        let mut before = block_scene_with(&[(1, 63, 1, 3), (1, 64, 1, 6)]);
        let mut sapling = before.block(1, 64, 1).unwrap().unwrap();
        sapling.metadata = 10;
        before.apply_block_states(&[((1, 64, 1), sapling)]).unwrap();
        let mut after = before.clone();
        let mut support = after.block(1, 63, 1).unwrap().unwrap();
        support.id = 0;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert_eq!(
            super::saplings_losing_support(&before, &after, &[(1, 63, 1), (1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 10)]
        );
        support.id = 255;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert!(
            super::saplings_losing_support(&before, &after, &[(1, 63, 1)])
                .unwrap()
                .is_empty()
        );
        assert!(
            super::saplings_losing_support(&before, &after, &[(15, 63, 15)])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn wheat_support_loss_requires_observed_loaded_transition() {
        let mut before = block_scene_with(&[(1, 63, 1, 60), (1, 64, 1, 59)]);
        let mut crop = before.block(1, 64, 1).unwrap().unwrap();
        crop.metadata = 7;
        before.apply_block_states(&[((1, 64, 1), crop)]).unwrap();
        let mut after = before.clone();
        let mut support = after.block(1, 63, 1).unwrap().unwrap();
        support.id = 0;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert_eq!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1), (1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 7)]
        );
        support.id = 255;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1)])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn farmland_can_be_broken_and_wheat_support_loss_is_detected() {
        let before = block_scene_with(&[(1, 63, 1, 60), (1, 64, 1, 59)]);
        assert_eq!(interaction_shape(&[], 60, 0), RayShape::Farmland);
        let hit = beta_core::block::BlockHit {
            x: 1,
            y: 63,
            z: 1,
            face: 1,
            position: beta_core::geometry::Vec3::new(1.5, 63.9375, 1.5),
            kind: beta_core::block::BlockHitKind::Farmland,
            id: 60,
            metadata: 0,
        };
        let mut after = before.clone();
        after.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 0)]
        );
        let mut drops = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(1),
        );
        crate::drop_runtime::spawn(
            &mut drops,
            [1, 63, 1],
            (60, 0),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| id == 3 && data == 0,
        );
        assert_eq!(
            drops.items()[0].stack,
            beta_core::items::ItemStack::new(3, 1, 0).unwrap()
        );
    }

    #[test]
    fn sapling_selection_and_drop_are_connected_to_viewer_paths() {
        assert_eq!(interaction_shape(&[], 6, 3), RayShape::Sapling);
        assert_eq!(interaction_shape(&[], 6, 16), RayShape::Unsupported);
        let (metadata, remaining) = beta_viewer::sapling_placement::placement_result(
            beta_core::items::ItemStack::new(6, 2, 3).unwrap(),
            0,
            2,
        )
        .unwrap();
        assert_eq!(metadata, 3);
        assert_eq!(remaining.unwrap().count(), 1);
        let mut scene = block_scene_with(&[(1, 63, 1, 2)]);
        let mut sapling = scene.block(1, 64, 1).unwrap().unwrap();
        sapling.id = 6;
        sapling.metadata = metadata;
        scene
            .apply_block_states(&[((1, 64, 1), sapling)])
            .unwrap()
            .unwrap();
        let hit = beta_core::block::BlockHit {
            x: 1,
            y: 64,
            z: 1,
            face: 1,
            position: beta_core::geometry::Vec3::new(1.5, 64.8, 1.5),
            kind: beta_core::block::BlockHitKind::Sapling,
            id: 6,
            metadata,
        };
        scene.break_block(hit, &|_, _| false).unwrap();
        let mut drops = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(1),
        );
        crate::drop_runtime::spawn(
            &mut drops,
            [1, 64, 1],
            (6, metadata),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| crate::render::drop_item_is_renderable(&[], id, data),
        );
        assert_eq!(
            drops.items()[0].stack,
            beta_core::items::ItemStack::new(6, 1, 3).unwrap()
        );
    }

    #[test]
    fn wheat_selection_and_drops_use_viewer_paths() {
        assert_eq!(interaction_shape(&[], 59, 7), RayShape::Wheat);
        assert_eq!(interaction_shape(&[], 59, 16), RayShape::Unsupported);
        for id in [295, 296] {
            assert!(crate::render::drop_item_is_renderable(&[], id, 0));
            assert!(!crate::render::dropped_sprite_uses_terrain(id));
        }
    }

    #[test]
    fn leaves_can_be_targeted_and_broken_despite_transparency() {
        assert_eq!(interaction_shape(&[], 18, 2), RayShape::Leaves);
        assert_eq!(interaction_shape(&[], 18, 16), RayShape::Unsupported);
        let mut scene = block_scene_with(&[(8, 64, 8, 18)]);
        let hit = beta_core::block::BlockHit {
            x: 8,
            y: 64,
            z: 8,
            face: 1,
            position: beta_core::geometry::Vec3::new(8.5, 65.0, 8.5),
            kind: beta_core::block::BlockHitKind::Leaves,
            id: 18,
            metadata: 0,
        };
        scene.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(scene.block(8, 64, 8).unwrap().unwrap().id, 0);
        assert!(crate::render::drop_item_is_renderable(&[], 6, 0));
        assert!(crate::render::drop_item_is_renderable(&[], 18, 0));
    }

    #[test]
    fn horizontal_water_edit_finds_one_supported_source_in_each_direction() {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            for breaking in [false, true] {
                let (wx, wz) = (8 + dx, 8 + dz);
                let before = block_scene_with(&[
                    (wx, 63, wz, 1),
                    (wx, 64, wz, 9),
                    (8, 64, 8, u8::from(breaking)),
                ]);
                let mut after = before.clone();
                let edit = after
                    .apply_block_states(&[(
                        (8, 64, 8),
                        BlockData {
                            id: u8::from(!breaking),
                            ..BlockData::default()
                        },
                    )])
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    captured_horizontal_water_edit(&before, &after, breaking, &edit),
                    Some((wx, 64, wz))
                );
            }
        }
    }

    #[test]
    fn block_edit_seed_hook_runs_only_the_two_captured_neighbor_orientations() {
        let before_place = block_scene_with(&[(0, 63, 0, 1), (0, 64, 0, 9)]);
        let mut after_place = before_place.clone();
        let place_edit = after_place
            .apply_block_states(&[(
                (1, 64, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        let action =
            captured_seed_action_for_edit(&before_place, &after_place, false, 1, &place_edit);
        assert_eq!(
            action,
            Some(CapturedSeedAction::PlaceAdjacentSolidAndNotify((1, 64, 0)))
        );
        let mut runtime = WaterRuntime::default();
        let seed = runtime
            .apply_captured_seed(
                std::collections::BTreeMap::from([
                    (
                        (1, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 0,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 9,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 63, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 1,
                            metadata: 0,
                        }),
                    ),
                ]),
                action.unwrap(),
            )
            .unwrap();
        assert_eq!(
            seed.cells[&(0, 64, 0)],
            beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                id: 8,
                metadata: 0
            })
        );
        assert_eq!(runtime.queue().len(), 1);

        // The opposite horizontal face is not in the frozen corpus and must
        // not be assigned the captured east-neighbor operation.
        let opposite = block_scene_with(&[(2, 63, 0, 1), (2, 64, 0, 9)]);
        let mut opposite_after = opposite.clone();
        let opposite_edit = opposite_after
            .apply_block_states(&[(
                (1, 64, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&opposite, &opposite_after, false, 1, &opposite_edit),
            None
        );

        let before_break = block_scene_with(&[(0, 63, 0, 1), (0, 64, 0, 9)]);
        let mut after_break = before_break.clone();
        let break_edit = after_break
            .apply_block_states(&[((0, 63, 0), BlockData::default())])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&before_break, &after_break, true, 1, &break_edit),
            Some(CapturedSeedAction::RemoveSourceSupportAndNotify((0, 63, 0)))
        );
        let mut break_runtime = WaterRuntime::default();
        let break_seed = break_runtime
            .apply_captured_seed(
                std::collections::BTreeMap::from([
                    (
                        (0, 63, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 1,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 9,
                            metadata: 0,
                        }),
                    ),
                ]),
                CapturedSeedAction::RemoveSourceSupportAndNotify((0, 63, 0)),
            )
            .unwrap();
        assert_eq!(
            break_seed.cells[&(0, 64, 0)],
            beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                id: 8,
                metadata: 0
            })
        );
        assert_eq!(break_runtime.queue().len(), 1);

        let irrelevant = BlockEdit {
            changed: (0, 127, 0),
            additional_changed: Vec::new(),
            dirty_chunks: Vec::new(),
            revision: 1,
        };
        let top = block_scene_with(&[(0, 127, 0, 1)]);
        let mut top_after_break = top.clone();
        top_after_break
            .apply_block_states(&[((0, 127, 0), BlockData::default())])
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&top, &top_after_break, true, 1, &irrelevant),
            None
        );
        assert_eq!(top_after_break.block(0, 127, 0).unwrap().unwrap().id, 0);

        let top_place_before = block_scene_with(&[(0, 126, 0, 1), (0, 127, 0, 0)]);
        let mut top_place_after = top_place_before.clone();
        let top_place_edit = top_place_after
            .apply_block_states(&[(
                (0, 127, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(
                &top_place_before,
                &top_place_after,
                false,
                1,
                &top_place_edit,
            ),
            None
        );
        assert_eq!(top_place_after.block(0, 127, 0).unwrap().unwrap().id, 1);
    }

    #[test]
    fn edited_block_sync_copies_primary_and_additional_cells_to_render_scene() {
        let mut data = ChunkData::new();
        data.set(
            0,
            10,
            0,
            BlockData {
                id: 0,
                metadata: 0,
                block_light: 2,
                sky_light: 3,
            },
        )
        .unwrap();
        data.set(
            0,
            9,
            0,
            BlockData {
                id: 1,
                metadata: 0,
                block_light: 0,
                sky_light: 0,
            },
        )
        .unwrap();
        let block_scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let mut stale_render_data = ChunkData::new();
        stale_render_data
            .set(
                0,
                10,
                0,
                BlockData {
                    id: 31,
                    ..BlockData::default()
                },
            )
            .unwrap();
        let mut scene_chunks = vec![SceneChunk {
            x: 0,
            z: 0,
            data: stale_render_data,
        }];

        sync_edited_blocks(&block_scene, &mut scene_chunks, &[(0, 9, 0), (0, 10, 0)]).unwrap();

        assert_eq!(scene_chunks[0].data.get(0, 9, 0).unwrap().id, 1);
        assert_eq!(scene_chunks[0].data.get(0, 10, 0).unwrap().id, 0);
        assert_eq!(scene_chunks[0].data.get(0, 10, 0).unwrap().sky_light, 3);
    }

    #[test]
    fn dirty_chunk_union_keeps_edit_corner_and_relight_neighbors() {
        assert_eq!(
            super::dirty_chunk_union(&[(1, 1), (0, 0), (1, 1)], &[(2, 1), (0, 0), (-1, 0)]),
            vec![(-1, 0), (0, 0), (1, 1), (2, 1)]
        );
    }

    #[test]
    fn special_placement_marks_dirty_chunk_and_syncs_render_state() {
        let mut scene = block_scene_with(&[(1, 10, 1, 1)]);
        let hit = beta_core::block::BlockHit {
            x: 1,
            y: 10,
            z: 1,
            face: 5,
            position: beta_core::geometry::Vec3::new(2.0, 10.5, 1.5),
            kind: beta_core::block::BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        let supported = |id: u8, metadata: u8| matches!((id, metadata), (1, 0) | (12, 0));
        let edit = scene.place_block(hit, 65, 0, &supported).unwrap();
        assert_eq!(edit.changed, (2, 10, 1));
        assert!(edit.dirty_chunks.contains(&(0, 0)));
        let placed = scene.block(2, 10, 1).unwrap().unwrap();
        assert_eq!((placed.id, placed.metadata), (65, 5));
        assert!(beta_view::classify(65).accepts_metadata(5));
        let mut chunks = vec![SceneChunk {
            x: 0,
            z: 0,
            data: ChunkData::new(),
        }];
        sync_edited_blocks(&scene, &mut chunks, std::slice::from_ref(&edit.changed)).unwrap();
        let synced = chunks[0].data.get(2, 10, 1).unwrap();
        assert_eq!((synced.id, synced.metadata), (65, 5));
        assert_eq!(interaction_shape(&[], 65, 5), RayShape::Unsupported);
    }

    #[test]
    fn targeting_uses_only_verified_full_cubes_slab_liquid_and_unknown_is_explicit() {
        let mapping = BlockMapping {
            key: BlockStateKey {
                id: 1,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [1; 6],
            supported: true,
        };
        let mappings = [mapping];
        assert_eq!(interaction_shape(&mappings, 1, 0), RayShape::FullCube);
        assert_eq!(interaction_shape(&mappings, 44, 0), RayShape::LowerSlab);
        assert_eq!(interaction_shape(&mappings, 8, 0), RayShape::Liquid);
        assert_eq!(interaction_shape(&mappings, 31, 0), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 1), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 2), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 3), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 44, 1), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 3, 0), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 50, 0), RayShape::Torch);
        assert_eq!(interaction_shape(&mappings, 50, 15), RayShape::Torch);
        assert_eq!(interaction_shape(&mappings, 50, 16), RayShape::Unsupported);
    }
}
