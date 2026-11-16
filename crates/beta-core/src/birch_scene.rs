//! Atomic, in-memory adapter for the separately verified birch generator.
//!
//! This adapter changes only IDs and metadata. It does not relight, update the
//! height map, notify neighboring blocks, spawn drops, persist data, or schedule
//! tree growth. The caller must handle those effects before using this as an
//! actual game operation. The caller must supply the native `uu.o` opacity table
//! for its runtime settings; transparency and light opacity are different.
use crate::birch_generator::{self, BirchWorld};
use crate::block::{BlockEdit, BlockError, BlockScene};
use crate::chunk::BlockData;
use crate::java_random::JavaRandom;
use std::collections::BTreeMap;

type Pos = (i32, i32, i32);

/// A native generator write, before deduplication for the scene batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BirchWrite {
    pub pos: Pos,
    pub id: u8,
    pub metadata: u8,
    /// True for the separate `fd.c` dirt write, false for `fd.a` writes.
    pub dirt_method: bool,
}

#[derive(Debug)]
pub struct BirchSceneOutcome {
    pub generated: bool,
    /// All native write requests, including repeated coordinates, in order.
    pub writes: Vec<BirchWrite>,
    pub edit: Option<BlockEdit>,
}

struct Buffered<'a, F> {
    blocks: BTreeMap<Pos, BlockData>,
    writes: Vec<BirchWrite>,
    opacity: &'a F,
}
impl<F: Fn(u8) -> bool> Buffered<'_, F> {
    fn write(&mut self, pos: Pos, id: u8, metadata: u8, dirt_method: bool) {
        let cell = self
            .blocks
            .get_mut(&pos)
            .expect("preflight covers generator writes");
        cell.id = id;
        cell.metadata = metadata;
        self.writes.push(BirchWrite {
            pos,
            id,
            metadata,
            dirt_method,
        });
    }
}
impl<F: Fn(u8) -> bool> BirchWorld for Buffered<'_, F> {
    fn block_id(&self, x: i32, y: i32, z: i32) -> u8 {
        self.blocks
            .get(&(x, y, z))
            .expect("preflight covers generator reads")
            .id
    }
    fn is_opaque_cube(&self, id: u8) -> bool {
        (self.opacity)(id)
    }
    fn set_dirt(&mut self, x: i32, y: i32, z: i32) {
        self.write((x, y, z), 3, 0, true);
    }
    fn set_block_with_metadata(&mut self, x: i32, y: i32, z: i32, id: u8, metadata: u8) {
        self.write((x, y, z), id, metadata, false);
    }
}

/// Run the native generator against a complete conservative 5×5×height box.
/// Missing cells cause an error without changing scene or RNG. The conservative
/// box can reject an incomplete neighboring chunk even if the original would
/// have returned early before reading it. On normal generator rejection, the
/// native RNG draw is retained. Inputs must not contain the original sapling;
/// the parent sapling callback removes/restores it separately.
pub fn generate(
    scene: &mut BlockScene,
    rng: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    is_opaque_cube: impl Fn(u8) -> bool,
) -> Result<BirchSceneOutcome, BlockError> {
    let mut next_rng = *rng;
    let height = 5 + next_rng.next_int_bound(3).expect("positive bound");
    let bounds = (
        x.checked_sub(2),
        x.checked_add(2),
        z.checked_sub(2),
        z.checked_add(2),
    );
    // The original draws height before rejecting an out-of-range site. Its
    // preflight also rejects y=128 without reading any world cell there.
    if !(1..=127).contains(&y)
        || y + height + 1 >= 128
        || bounds.0.is_none()
        || bounds.1.is_none()
        || bounds.2.is_none()
        || bounds.3.is_none()
    {
        *rng = next_rng;
        return Ok(BirchSceneOutcome {
            generated: false,
            writes: Vec::new(),
            edit: None,
        });
    }
    let (xmin, xmax, zmin, zmax) = (
        bounds.0.unwrap(),
        bounds.1.unwrap(),
        bounds.2.unwrap(),
        bounds.3.unwrap(),
    );
    let mut blocks = BTreeMap::new();
    // Soil plus the entire conservative region (including all leaves/trunk).
    for yy in y - 1..=y + height + 1 {
        for xx in xmin..=xmax {
            for zz in zmin..=zmax {
                let block = scene.block(xx, yy, zz)?.ok_or(BlockError::TargetUnloaded {
                    x: xx,
                    y: yy,
                    z: zz,
                })?;
                blocks.insert((xx, yy, zz), block);
            }
        }
    }
    let mut buffered = Buffered {
        blocks,
        writes: Vec::new(),
        opacity: &is_opaque_cube,
    };
    // Replay the actual algorithm from the caller's original RNG state.
    next_rng = *rng;
    let generated = birch_generator::generate(&mut buffered, &mut next_rng, x, y, z);
    let mut final_updates = Vec::new();
    let mut visited = std::collections::BTreeSet::new();
    for write in &buffered.writes {
        if visited.insert(write.pos) {
            final_updates.push((write.pos, buffered.blocks[&write.pos]));
        }
    }
    let edit = scene.apply_block_states(&final_updates)?;
    *rng = next_rng;
    Ok(BirchSceneOutcome {
        generated,
        writes: buffered.writes,
        edit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSceneBounds, BlockSceneChunk};
    use crate::chunk::ChunkData;

    fn scene() -> BlockScene {
        let mut c = ChunkData::new();
        c.set(
            8,
            63,
            8,
            BlockData {
                id: 2,
                metadata: 4,
                block_light: 3,
                sky_light: 12,
            },
        )
        .unwrap();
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
    fn matches_native_write_trace_and_preserves_lighting() {
        let row = include_str!("../../../tests/fixtures/birch_generator/native.tsv")
            .lines()
            .nth(1)
            .unwrap();
        let fields: Vec<_> = row.split('\t').collect();
        let mut s = scene();
        let mut rng = JavaRandom::new(0);
        let result = generate(&mut s, &mut rng, 8, 64, 8, |id| id != 0).unwrap();
        assert!(result.generated);
        let trace = result
            .writes
            .iter()
            .map(|w| {
                format!(
                    "{},{},{},{},{}",
                    w.pos.0 - 8,
                    w.pos.1,
                    w.pos.2 - 8,
                    w.id,
                    w.metadata
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        assert_eq!(trace, fields[5]);
        assert_eq!(rng.next_long(), fields[4].parse().unwrap());
        assert_eq!(
            s.block(8, 63, 8).unwrap().unwrap(),
            BlockData {
                id: 3,
                metadata: 0,
                block_light: 3,
                sky_light: 12
            }
        );
        assert_eq!(s.block(8, 64, 8).unwrap().unwrap().metadata, 2);
        assert_eq!(s.revision(), 1);
    }
    #[test]
    fn unloaded_area_does_not_change_scene_or_rng() {
        let mut s = scene();
        let mut rng = JavaRandom::new(0);
        let before = rng;
        let revision = s.revision();
        let soil = s.block(8, 63, 8).unwrap();
        assert!(matches!(
            generate(&mut s, &mut rng, 0, 64, 8, |id| id != 0),
            Err(BlockError::TargetUnloaded { .. })
        ));
        assert_eq!(rng, before);
        assert_eq!(s.revision(), revision);
        assert_eq!(s.block(8, 63, 8).unwrap(), soil);
    }
    #[test]
    fn height_rejection_advances_rng_without_mutation() {
        let mut s = scene();
        let mut rng = JavaRandom::new(0);
        let mut expected = rng;
        expected.next_int_bound(3).unwrap();
        let result = generate(&mut s, &mut rng, 8, 127, 8, |id| id != 0).unwrap();
        assert!(!result.generated);
        assert!(result.writes.is_empty());
        assert_eq!(s.revision(), 0);
        assert_eq!(rng, expected);
    }
}
