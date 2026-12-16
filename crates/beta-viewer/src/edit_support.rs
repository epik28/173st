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
