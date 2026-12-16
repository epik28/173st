//! Block break/place and creative edits.

use crate::chunk::{BlockData, split_block_coord};

use super::raycast::{chunk_neighbor_offsets, face_offset};
use super::{BlockEdit, BlockError, BlockHit, BlockHitKind, BlockScene, FullCubeStates};

/// Captured special-block placement result (BLOCK-ORIENT-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialPlacement {
    /// The native action placed the block. `consumed` is false only for the
    /// captured snow-layer no-op, which leaves the stack untouched.
    Placed { metadata: u8, consumed: bool },
    /// The native action rejected the placement.
    Rejected,
}

/// The seven cells the captured special placement rules read.
///
/// `None` means the cell is not loaded; every rule treats it as unusable
/// support instead of panicking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlacementNeighbors {
    pub above: Option<BlockData>,
    pub below: Option<BlockData>,
    pub north: Option<BlockData>,
    pub south: Option<BlockData>,
    pub west: Option<BlockData>,
    pub east: Option<BlockData>,
}

/// Native stairs metadata from the player yaw: 0->2, 90->1, 180->3, 270->0.
#[must_use]
pub fn stairs_metadata(yaw: f32) -> u8 {
    let quadrant = ((yaw * 4.0 / 360.0) + 0.5).floor() as i32 & 3;
    [2, 1, 3, 0][quadrant as usize]
}

/// Captured native placement rule for the accepted special block IDs.
///
/// `side` is the native hit side 0..=5 and `yaw` the player rotation in
/// degrees. Pitch was captured over -90/0/90 and never changed a result, so it
/// is not an input. `supported` answers the same accepted full-cube question
/// the viewer passes to [`BlockScene::place_block`].
#[must_use]
pub fn special_placement<S: FullCubeStates>(
    id: u8,
    item_damage: u8,
    side: u8,
    yaw: f32,
    target: BlockData,
    neighbors: PlacementNeighbors,
    supported: &S,
) -> SpecialPlacement {
    use SpecialPlacement::{Placed, Rejected};
    if side > 5 {
        return Rejected;
    }
    let solid = |state: Option<BlockData>| {
        state.is_some_and(|block| block.id != 0 && supported.is_full_cube(block.id, block.metadata))
    };
    let behind = match side {
        0 => neighbors.above,
        1 => neighbors.below,
        2 => neighbors.south,
        3 => neighbors.north,
        4 => neighbors.east,
        _ => neighbors.west,
    };
    let floor = solid(neighbors.below);
    if target.id != 0 {
        return if id == 78 && target.metadata == 0 && side == 1 {
            Placed {
                metadata: 0,
                consumed: false,
            }
        } else {
            Rejected
        };
    }
    match id {
        // Rails, pressure plates, snow layer and fence: floor support.
        27 | 28 | 66 | 70 | 72 | 78 | 85 => {
            if floor {
                Placed {
                    metadata: 0,
                    consumed: true,
                }
            } else {
                Rejected
            }
        }
        // Doors occupy one captured cell and need floor support and air above.
        64 | 71 => {
            if floor && neighbors.above.is_some_and(|block| block.id == 0) {
                Placed {
                    metadata: 0,
                    consumed: true,
                }
            } else {
                Rejected
            }
        }
        // Torches: floor state 5 or a wall state pointing away from the face.
        50 | 75 | 76 => match side {
            0 | 1 if floor => Placed {
                metadata: 5,
                consumed: true,
            },
            2..=5 if solid(behind) => Placed {
                metadata: 6 - side,
                consumed: true,
            },
            _ => Rejected,
        },
        // Ladders hang on the clicked wall only.
        65 => match side {
            2..=5 if solid(behind) => Placed {
                metadata: side,
                consumed: true,
            },
            _ => Rejected,
        },
        53 | 67 => Placed {
            metadata: stairs_metadata(yaw),
            consumed: true,
        },
        // Slabs keep the item variant; captured damages are 0..=2.
        44 => {
            if item_damage <= 2 {
                Placed {
                    metadata: item_damage,
                    consumed: true,
                }
            } else {
                Rejected
            }
        }
        54 | 60 | 90 => Placed {
            metadata: 0,
            consumed: true,
        },
        // Cactus needs sand below and no solid horizontal neighbour.
        81 => {
            let horizontal = [
                neighbors.east,
                neighbors.west,
                neighbors.north,
                neighbors.south,
            ];
            if neighbors.below.is_some_and(|block| block.id == 12)
                && !horizontal.into_iter().any(solid)
            {
                Placed {
                    metadata: 0,
                    consumed: true,
                }
            } else {
                Rejected
            }
        }
        _ => Rejected,
    }
}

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
            // Stairs need the player yaw, which this call site does not carry;
            // they stay explicit instead of being placed in a guessed facing.
            if matches!(id, 53 | 67) {
                return Err(BlockError::UnsupportedPlacement { id, metadata });
            }
            return self.place_special_block(hit, id, metadata, 0.0, supported);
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

    /// Places a special (non-full-cube) block using the captured
    /// BLOCK-ORIENT-003 native rules.
    ///
    /// All neighbour reads happen before the single mutation, so a rejected
    /// placement leaves the scene and revision untouched. Unloaded neighbours
    /// are treated as unusable support, never as a panic.
    pub fn place_special_block<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        id: u8,
        item_damage: u8,
        yaw: f32,
        supported: &S,
    ) -> Result<BlockEdit, BlockError> {
        if hit.face > 5 {
            return Err(BlockError::HitNotEditable);
        }
        if id == 0 {
            return Err(BlockError::InvalidBlockId);
        }
        if item_damage > 15 {
            return Err(BlockError::InvalidMetadata(item_damage));
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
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
        let read = |x: i32, y: i32, z: i32| -> Result<Option<BlockData>, BlockError> {
            self.block(x, y, z)
        };
        let above = y.checked_add(1).map_or(Ok(None), |y| read(x, y, z))?;
        let below = y.checked_sub(1).map_or(Ok(None), |y| read(x, y, z))?;
        let north = z.checked_sub(1).map_or(Ok(None), |z| read(x, y, z))?;
        let south = z.checked_add(1).map_or(Ok(None), |z| read(x, y, z))?;
        let west = x.checked_sub(1).map_or(Ok(None), |x| read(x, y, z))?;
        let east = x.checked_add(1).map_or(Ok(None), |x| read(x, y, z))?;
        let neighbors = PlacementNeighbors {
            above,
            below,
            north,
            south,
            west,
            east,
        };
        match special_placement(id, item_damage, hit.face, yaw, target, neighbors, supported) {
            SpecialPlacement::Rejected => Err(BlockError::UnsupportedPlacement {
                id,
                metadata: item_damage,
            }),
            // The captured snow no-op changes nothing, so the edit API cannot
            // represent it without pretending a write happened.
            SpecialPlacement::Placed {
                consumed: false, ..
            } => Err(BlockError::TargetOccupied),
            SpecialPlacement::Placed { metadata, .. } => {
                let mut placed = target;
                placed.id = id;
                placed.metadata = metadata;
                self.set_block(x, y, z, placed)
            }
        }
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
