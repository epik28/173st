//! Block break/place and creative edits.

use crate::chunk::{BlockData, split_block_coord};

use super::raycast::{chunk_neighbor_offsets, face_offset};
use super::{BlockEdit, BlockError, BlockHit, BlockHitKind, BlockScene, FullCubeStates};

impl BlockScene {
    pub fn break_block<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        supported: &S,
    ) -> Result<BlockEdit, BlockError> {
        if !matches!(
            hit.kind,
            BlockHitKind::FullCube
                | BlockHitKind::Leaves
                | BlockHitKind::Farmland
                | BlockHitKind::Stairs
                | BlockHitKind::Cactus
                | BlockHitKind::TallGrass
                | BlockHitKind::Sapling
                | BlockHitKind::Wheat
                | BlockHitKind::Torch
        ) {
            return Err(BlockError::HitNotEditable);
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !(supported.is_full_cube(current.id, current.metadata)
            || hit.kind == BlockHitKind::Leaves && current.id == 18 && current.metadata <= 15
            || hit.kind == BlockHitKind::Farmland && current.id == 60 && current.metadata <= 15
            || hit.kind == BlockHitKind::Stairs
                && matches!(current.id, 53 | 67)
                && current.metadata < 4
            || hit.kind == BlockHitKind::Cactus && current.id == 81
            || hit.kind == BlockHitKind::TallGrass && current.id == 31 && current.metadata <= 2
            || hit.kind == BlockHitKind::Sapling && current.id == 6
            || hit.kind == BlockHitKind::Wheat && current.id == 59 && current.metadata <= 15
            || hit.kind == BlockHitKind::Torch && current.id == 50 && current.metadata <= 15)
        {
            return Err(BlockError::HitNotEditable);
        }
        let mut air = current;
        air.id = 0;
        air.metadata = 0;
        if hit.kind == BlockHitKind::Cactus {
            let mut updates = vec![((hit.x, hit.y, hit.z), air)];
            for y in hit.y + 1..128 {
                let Some(mut above) = self.block(hit.x, y, hit.z)? else {
                    break;
                };
                if above.id != 81 {
                    break;
                }
                above.id = 0;
                above.metadata = 0;
                updates.push(((hit.x, y, hit.z), above));
            }
            return self
                .apply_block_states(&updates)?
                .ok_or(BlockError::StaleHit);
        }
        self.set_block(hit.x, hit.y, hit.z, air)
    }

    pub fn place_block<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        id: u8,
        metadata: u8,
        supported: &S,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::FullCube {
            return Err(BlockError::HitNotEditable);
        }
        if metadata > 15 {
            return Err(BlockError::InvalidMetadata(metadata));
        }
        if id == 0 {
            return Err(BlockError::InvalidBlockId);
        }
        if !(metadata == 0 || id == 17 && metadata <= 3 || id == 35)
            || !supported.is_full_cube(id, metadata)
        {
            return Err(BlockError::UnsupportedPlacement { id, metadata });
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !supported.is_full_cube(current.id, current.metadata) {
            return Err(BlockError::HitNotEditable);
        }
        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }
        let mut placed = target;
        placed.id = id;
        placed.metadata = metadata;
        self.set_block(x, y, z, placed)
    }

    /// Places a Beta 1.7.3 torch against the targeted normal cube.
    ///
    /// Torch metadata points away from the supporting face: 1 east, 2 west,
    /// 3 south, 4 north, and 5 floor. The native torch has no ceiling state.
    pub fn place_torch_from_hit<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        normal_cubes: &S,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::FullCube || !(1..=5).contains(&hit.face) {
            return Err(BlockError::HitNotEditable);
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !normal_cubes.is_full_cube(current.id, current.metadata) {
            return Err(BlockError::HitNotEditable);
        }

        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }

        let metadata = match hit.face {
            1 => 5,
            2 => 4,
            3 => 3,
            4 => 2,
            5 => 1,
            _ => unreachable!("face validated above"),
        };
        let mut torch = target;
        torch.id = 50;
        torch.metadata = metadata;
        self.set_block(x, y, z, torch)
    }

    /// Applies the captured held-item ID 1 action against a native ID 31:0
    /// target. The side-specific result is deliberately limited to the six
    /// confirmed C01 setup faces.
    pub fn place_from_tallgrass_hit(
        &mut self,
        hit: BlockHit,
        held_id: u8,
        held_metadata: u8,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::TallGrass
            || hit.id != 31
            || hit.metadata != 0
            || held_id != 1
            || held_metadata != 0
            || hit.face > 5
        {
            return Err(BlockError::UnsupportedPlacement {
                id: held_id,
                metadata: held_metadata,
            });
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata {
            return Err(BlockError::StaleHit);
        }
        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }
        let mut placed = target;
        placed.id = if matches!(hit.face, 2 | 4) { 13 } else { 1 };
        placed.metadata = 0;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let mut staged = self.clone();
        let mut cleared = current;
        cleared.id = 0;
        cleared.metadata = 0;
        let removed = staged.set_block(hit.x, hit.y, hit.z, cleared)?;
        // Both writes form one user action and therefore share one revision.
        staged.revision = self.revision;
        let mut edit = staged.set_block(x, y, z, placed)?;
        staged.revision = revision;
        edit.revision = revision;
        edit.additional_changed.push((hit.x, hit.y, hit.z));
        edit.dirty_chunks.extend(removed.dirty_chunks);
        edit.dirty_chunks.sort_unstable();
        edit.dirty_chunks.dedup();
        *self = staged;
        Ok(edit)
    }

    pub(super) fn set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        value: BlockData,
    ) -> Result<BlockEdit, BlockError> {
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let chunk = self
            .chunks
            .get_mut(&(cx, cz))
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        chunk.set(
            lx,
            u8::try_from(y).map_err(|_| BlockError::HitNotEditable)?,
            lz,
            value,
        )?;
        self.revision = next_revision;
        let mut dirty = vec![(cx, cz)];
        // Fluid corner heights sample diagonal chunks too. Rebuild all chunks
        // touching the edited chunk corner, not only cardinal edge neighbors.
        for dx in chunk_neighbor_offsets(lx) {
            for dz in chunk_neighbor_offsets(lz) {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let key = (cx + dx, cz + dz);
                if self.chunks.contains_key(&key) && !dirty.contains(&key) {
                    dirty.push(key);
                }
            }
        }
        dirty.sort_unstable();
        Ok(BlockEdit {
            changed: (x, y, z),
            additional_changed: Vec::new(),
            dirty_chunks: dirty,
            revision: self.revision,
        })
    }
}
