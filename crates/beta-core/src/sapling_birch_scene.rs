//! In-memory composition of the birch sapling generator callback.
//!
//! The caller must supply the native opacity predicate. This operation only
//! changes block IDs and metadata; it does not perform lighting, height-map
//! updates, neighbor notifications, scheduling, drops or persistence. In
//! particular, the returned write trace cannot replace native world callbacks.
//! Never use this adapter directly as a complete game tick.
use crate::birch_scene::{self, BirchWrite};
use crate::block::{BlockEdit, BlockError, BlockScene};
use crate::java_random::JavaRandom;
use std::collections::BTreeSet;

#[derive(Debug)]
pub enum BirchSaplingError {
    Scene(BlockError),
    NotBirchSapling,
}
impl From<BlockError> for BirchSaplingError {
    fn from(value: BlockError) -> Self {
        Self::Scene(value)
    }
}

#[derive(Debug)]
pub struct BirchSaplingOutcome {
    pub generated: bool,
    /// Native generator writes after the initial sapling removal. This does not
    /// include the removal or failure restoration and does not execute callbacks.
    pub generator_writes: Vec<BirchWrite>,
    pub edit: Option<BlockEdit>,
}

/// Compose the birch-only growth callback after it has been selected by the
/// caller. Missing scene cells leave both scene and RNG unchanged. Normal
/// generator rejection still consumes the native RNG and restores species-only
/// metadata, as in the original. `metadata & 3` must equal 2.
pub fn grow(
    scene: &mut BlockScene,
    rng: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    is_opaque_cube: impl Fn(u8) -> bool,
) -> Result<BirchSaplingOutcome, BirchSaplingError> {
    let pos = (x, y, z);
    let original = scene
        .block(x, y, z)?
        .ok_or(BlockError::TargetUnloaded { x, y, z })?;
    if original.id != 6 || original.metadata & 3 != 2 {
        return Err(BirchSaplingError::NotBirchSapling);
    }
    let mut staged = scene.clone();
    let mut next_rng = *rng;
    let mut removed = original;
    removed.id = 0;
    removed.metadata = 0;
    staged.apply_block_states(&[(pos, removed)])?;
    let result = birch_scene::generate(&mut staged, &mut next_rng, x, y, z, is_opaque_cube)?;
    if !result.generated {
        let mut restored = original;
        restored.metadata &= 3;
        staged.apply_block_states(&[(pos, restored)])?;
    }
    let mut positions = BTreeSet::from([pos]);
    positions.extend(result.writes.iter().map(|write| write.pos));
    let mut updates = Vec::with_capacity(positions.len());
    for position in positions {
        let value = staged.block(position.0, position.1, position.2)?.ok_or(
            BlockError::TargetUnloaded {
                x: position.0,
                y: position.1,
                z: position.2,
            },
        )?;
        updates.push((position, value));
    }
    let edit = scene.apply_block_states(&updates)?;
    *rng = next_rng;
    Ok(BirchSaplingOutcome {
        generated: result.generated,
        generator_writes: result.writes,
        edit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSceneBounds, BlockSceneChunk};
    use crate::chunk::{BlockData, ChunkData};

    fn scene(y: u8, blocked: bool) -> BlockScene {
        let mut c = ChunkData::new();
        c.set(
            8,
            y - 1,
            8,
            BlockData {
                id: 2,
                ..BlockData::default()
            },
        )
        .unwrap();
        c.set(
            8,
            y,
            8,
            BlockData {
                id: 6,
                metadata: 10,
                sky_light: 12,
                ..BlockData::default()
            },
        )
        .unwrap();
        if blocked {
            c.set(
                9,
                y + 3,
                8,
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: c,
            }],
        )
        .unwrap()
    }

    #[test]
    fn successful_growth_matches_native_generator_and_consumption() {
        let mut scene = scene(64, false);
        let mut rng = JavaRandom::new(0);
        let out = grow(&mut scene, &mut rng, 8, 64, 8, |id| id != 0).unwrap();
        assert!(out.generated);
        assert_eq!(scene.block(8, 64, 8).unwrap().unwrap().id, 17);
        assert_eq!(scene.block(8, 63, 8).unwrap().unwrap().id, 3);
        assert_eq!(rng.next_long(), 425784808157066482);
        assert_eq!(scene.revision(), 1);
    }
    #[test]
    fn normal_failure_restores_species_metadata_and_advances_rng() {
        let mut scene = scene(64, true);
        let mut rng = JavaRandom::new(0);
        let out = grow(&mut scene, &mut rng, 8, 64, 8, |id| id != 0).unwrap();
        assert!(!out.generated);
        assert!(out.generator_writes.is_empty());
        let sapling = scene.block(8, 64, 8).unwrap().unwrap();
        assert_eq!(
            (sapling.id, sapling.metadata, sapling.sky_light),
            (6, 2, 12)
        );
        assert_eq!(rng.next_long(), -3109364765729502342);
    }
    #[test]
    fn unavailable_neighbor_is_atomic() {
        let mut scene = scene(64, false);
        let mut c = scene.block(8, 64, 8).unwrap().unwrap();
        c.id = 0;
        scene.apply_block_states(&[((8, 64, 8), c)]).unwrap();
        c.id = 6;
        c.metadata = 10;
        scene.apply_block_states(&[((0, 64, 8), c)]).unwrap();
        let before = scene.revision();
        let mut rng = JavaRandom::new(0);
        let initial = rng;
        assert!(matches!(
            grow(&mut scene, &mut rng, 0, 64, 8, |id| id != 0),
            Err(BirchSaplingError::Scene(BlockError::TargetUnloaded { .. }))
        ));
        assert_eq!(rng, initial);
        assert_eq!(scene.revision(), before);
        assert_eq!(scene.block(0, 64, 8).unwrap().unwrap().metadata, 10);
    }
}
