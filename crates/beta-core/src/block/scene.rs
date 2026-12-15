//! `BlockScene` construction, accessors and state application.

use std::collections::{BTreeMap, BTreeSet};

use crate::chunk::{BlockData, ChunkData, split_block_coord};

use super::{BlockEdit, BlockError, BlockSceneBounds, BlockSceneChunk, FullCubeStates};

/// Owned bounded scene, containing only chunks which have actually been loaded.
#[derive(Debug, Clone)]
pub struct BlockScene {
    pub(super) bounds: BlockSceneBounds,
    pub(super) chunks: BTreeMap<(i32, i32), ChunkData>,
    pub(super) revision: u64,
}

impl BlockScene {
    pub fn new(bounds: BlockSceneBounds, chunks: Vec<BlockSceneChunk>) -> Result<Self, BlockError> {
        let bounds = BlockSceneBounds::new(
            bounds.min_chunk_x,
            bounds.min_chunk_z,
            bounds.width,
            bounds.depth,
        )?;
        if chunks.len() > usize::from(bounds.width) * usize::from(bounds.depth) {
            return Err(BlockError::InvalidBounds);
        }
        let mut loaded = BTreeMap::new();
        for chunk in chunks {
            if !bounds.contains(chunk.x, chunk.z) {
                return Err(BlockError::ChunkOutsideScene {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
            if loaded.insert((chunk.x, chunk.z), chunk.data).is_some() {
                return Err(BlockError::DuplicateChunk {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
        }
        Ok(Self {
            bounds,
            chunks: loaded,
            revision: 0,
        })
    }

    #[must_use]
    pub fn bounds(&self) -> BlockSceneBounds {
        self.bounds
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the immutable NBT height snapshot for a loaded chunk, if known.
    /// This is provenance only and is not updated when the scene is edited.
    #[must_use]
    pub fn source_height_map(&self, chunk_x: i32, chunk_z: i32) -> Option<&[u8; 256]> {
        self.chunks.get(&(chunk_x, chunk_z))?.source_height_map()
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Result<Option<BlockData>, BlockError> {
        if !(0..128).contains(&y) {
            return Ok(None);
        }
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        let Some(chunk) = self.chunks.get(&(cx, cz)) else {
            return Ok(None);
        };
        Ok(Some(chunk.get(lx, y as u8, lz)?))
    }

    /// Applies a deterministic batch of already-validated runtime block states
    /// as one atomic scene revision. A failed coordinate/chunk update leaves
    /// this scene unchanged.
    pub fn apply_block_states(
        &mut self,
        updates: &[((i32, i32, i32), BlockData)],
    ) -> Result<Option<BlockEdit>, BlockError> {
        if updates.is_empty() {
            return Ok(None);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let mut staged = self.clone();
        let mut changed = Vec::new();
        let mut dirty_chunks = Vec::new();
        let mut seen = BTreeSet::new();
        for &((x, y, z), value) in updates {
            if !seen.insert((x, y, z)) {
                return Err(BlockError::DuplicateBlockUpdate { x, y, z });
            }
            let current = staged
                .block(x, y, z)?
                .ok_or(BlockError::TargetUnloaded { x, y, z })?;
            if current == value {
                continue;
            }
            staged.revision = self.revision;
            let edit = staged.set_block(x, y, z, value)?;
            changed.push((x, y, z));
            dirty_chunks.extend(edit.dirty_chunks);
        }
        if changed.is_empty() {
            return Ok(None);
        }
        dirty_chunks.sort_unstable();
        dirty_chunks.dedup();
        staged.revision = revision;
        *self = staged;
        Ok(Some(BlockEdit {
            changed: changed[0],
            additional_changed: changed.into_iter().skip(1).collect(),
            dirty_chunks,
            revision,
        }))
    }

    /// Find loaded torches attached to any of `changed` whose support is no
    /// longer a supported full cube. A torch or support outside this scene is
    /// left untouched because its state is unknown.
    pub fn torches_losing_support<S: FullCubeStates>(
        &self,
        before: &BlockScene,
        changed: &[(i32, i32, i32)],
        supported: &S,
    ) -> Result<Vec<(i32, i32, i32)>, BlockError> {
        let mut removed = BTreeSet::new();
        for &(x, y, z) in changed {
            let candidates = [
                (x.checked_add(1).map(|nx| (nx, y, z)), 1),
                (x.checked_sub(1).map(|nx| (nx, y, z)), 2),
                (z.checked_add(1).map(|nz| (x, y, nz)), 3),
                (z.checked_sub(1).map(|nz| (x, y, nz)), 4),
                (y.checked_add(1).map(|ny| (x, ny, z)), 5),
            ];
            for (torch_pos, metadata) in candidates {
                let Some(torch_pos) = torch_pos else { continue };
                let Some(torch) = self.block(torch_pos.0, torch_pos.1, torch_pos.2)? else {
                    continue;
                };
                if torch.id == 50 && torch.metadata == metadata {
                    let Some(old_support) = before.block(x, y, z)? else {
                        continue;
                    };
                    let Some(support) = self.block(x, y, z)? else {
                        continue;
                    };
                    // Fence top placement is explicitly confirmed by the pinned
                    // torch-placement oracle although fences are not full cubes.
                    let recognized_old_support = old_support.id == 85 && metadata == 5
                        || supported.is_full_cube(old_support.id, old_support.metadata);
                    // The reviewed native corpus establishes loss on removal
                    // (air). Unknown replacement materials are retained until
                    // their support behavior has its own native capture.
                    if recognized_old_support && support.id == 0 {
                        removed.insert(torch_pos);
                    }
                }
            }
        }
        Ok(removed.into_iter().collect())
    }
}
