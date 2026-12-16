//! Bounded relight engine and native light propagation.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    chunk::{BlockData, split_block_coord},
    light_queue_model::{Queue, Region},
};

use super::raycast::chunk_neighbor_offsets;
use super::{BlockError, BlockScene, MAX_RELIGHT_CELLS, RelightError, RelightResult};

impl BlockScene {
    /// Recomputes bounded block and sky light in the already loaded scene by
    /// replaying the native light-update queue (`fd.a`/`fd.j`/`st.a`).
    ///
    /// The operation is pure with respect to disk and reports unloaded
    /// boundary cells explicitly. `material` must return stable properties for
    /// each ID/metadata pair; its call count is unspecified.
    pub fn relight<F>(
        &mut self,
        changed: (i32, i32, i32),
        max_visited_cells: usize,
        material: F,
    ) -> Result<RelightResult, RelightError>
    where
        F: Fn(u8, u8) -> (u8, u8),
    {
        if !(1..=MAX_RELIGHT_CELLS).contains(&max_visited_cells) {
            return Err(RelightError::InvalidQueueLimit);
        }
        if !(0..128).contains(&changed.1) {
            return Err(RelightError::InvalidCoordinate);
        }
        if self
            .block(changed.0, changed.1, changed.2)
            .map_err(RelightError::from)?
            .is_none()
        {
            return Err(RelightError::InvalidCoordinate);
        }
        let original = self.clone();
        let mut next = self.clone();
        let (written, unloaded) = {
            let mut engine = RelightEngine {
                scene: &mut next,
                material: &material,
                heights: std::collections::HashMap::new(),
                queue: Queue::default(),
                written: BTreeSet::new(),
                unloaded: Vec::new(),
                changed_cells: BTreeSet::from([changed]),
                visited: 0,
                max_visited: max_visited_cells,
            };
            engine.submit_edit(changed)?;
            engine.drain()?;
            (engine.written, engine.unloaded)
        };
        let mut updates = Vec::new();
        for &(x, y, z) in &written {
            let before = original.block(x, y, z).map_err(RelightError::from)?;
            let after = next.block(x, y, z).map_err(RelightError::from)?;
            if let (Some(before), Some(after)) = (before, after)
                && (before.block_light, before.sky_light) != (after.block_light, after.sky_light)
            {
                updates.push(((x, y, z), after.block_light, after.sky_light));
            }
        }
        let mut dirty = vec![(changed.0 >> 4, changed.2 >> 4)];
        for &((x, _, z), _, _) in &updates {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            for dx in chunk_neighbor_offsets(lx) {
                for dz in chunk_neighbor_offsets(lz) {
                    let key = (cx + dx, cz + dz);
                    if next.chunks.contains_key(&key) {
                        dirty.push(key);
                    }
                }
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        let mut unloaded = unloaded;
        unloaded.sort_unstable();
        unloaded.dedup();
        *self = next;
        Ok(RelightResult {
            changed,
            light_updates: updates,
            dirty_chunks: dirty,
            unloaded_neighbors: unloaded,
        })
    }

    /// Applies a whole packet of block-state edits and relights once.
    ///
    /// Each edit is `((x, y, z), id, metadata)`; the light nibbles already
    /// stored at the edited cell are preserved, exactly as a caller doing
    /// `apply_block_states` with a value derived from the current cell would.
    /// All edits are validated and applied to a single candidate clone, the
    /// native light queue is then seeded from every edited cell (in input
    /// order) and drained once, and the candidate is published only on
    /// success. Any error -- an invalid queue limit, an empty packet, a
    /// duplicate or unloaded coordinate, an exhausted revision, an invalid
    /// material, or an exceeded cell/queue budget -- leaves this scene,
    /// including its revision, unchanged.
    ///
    /// `max_visited_cells` is the budget for the whole packet and must lie
    /// in `1..=MAX_RELIGHT_CELLS`, as for [`BlockScene::relight`]. The
    /// returned [`RelightResult`] reports the first edited cell in
    /// `changed`, the net light changes against the pre-packet scene in
    /// `light_updates`, and the union of the edited chunks with every chunk
    /// a net-changed light cell can be sampled by in `dirty_chunks` (the
    /// single-edit [`BlockScene::relight`] formula, generalized). A packet
    /// that changes at least one block advances the revision by exactly one;
    /// a packet of already-current states relights without advancing it,
    /// mirroring `apply_block_states` followed by `relight`.
    pub fn apply_edits_and_relight<F>(
        &mut self,
        edits: &[((i32, i32, i32), u8, u8)],
        max_visited_cells: usize,
        material: F,
    ) -> Result<RelightResult, RelightError>
    where
        F: Fn(u8, u8) -> (u8, u8),
    {
        if !(1..=MAX_RELIGHT_CELLS).contains(&max_visited_cells) {
            return Err(RelightError::InvalidQueueLimit);
        }
        if edits.is_empty() {
            return Err(RelightError::InvalidCoordinate);
        }
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(RelightError::from(BlockError::RevisionExhausted))?;
        // Validate every edit against the pre-packet scene and resolve the
        // full BlockData (preserving stored light nibbles) before cloning,
        // mirroring the validation order of `apply_block_states`.
        let mut seen = BTreeSet::new();
        let mut updates: Vec<((i32, i32, i32), BlockData)> = Vec::with_capacity(edits.len());
        for &((x, y, z), id, metadata) in edits {
            if !seen.insert((x, y, z)) {
                return Err(BlockError::DuplicateBlockUpdate { x, y, z }.into());
            }
            let current = self
                .block(x, y, z)?
                .ok_or(BlockError::TargetUnloaded { x, y, z })?;
            let mut value = current;
            value.id = id;
            value.metadata = metadata;
            updates.push(((x, y, z), value));
        }
        // The one candidate clone for the whole packet. `self` stays intact
        // until publication and serves as the pre-packet snapshot for the
        // net light diff, so no second snapshot clone is needed.
        let mut next = self.clone();
        let mut any_changed = false;
        for &((x, y, z), value) in &updates {
            let current = next
                .block(x, y, z)?
                .ok_or(BlockError::TargetUnloaded { x, y, z })?;
            if current == value {
                continue;
            }
            next.revision = self.revision;
            next.set_block(x, y, z, value)?;
            any_changed = true;
        }
        next.revision = if any_changed {
            next_revision
        } else {
            self.revision
        };
        let changed_cells: Vec<(i32, i32, i32)> = edits.iter().map(|edit| edit.0).collect();
        let (written, unloaded) = {
            let mut engine = RelightEngine {
                scene: &mut next,
                material: &material,
                heights: std::collections::HashMap::new(),
                queue: Queue::default(),
                written: BTreeSet::new(),
                unloaded: Vec::new(),
                changed_cells: changed_cells.iter().copied().collect(),
                visited: 0,
                max_visited: max_visited_cells,
            };
            // Seed each edit exactly as a single relight would, except that
            // the wide 3x3-column base sweep is submitted only for footprint
            // columns no earlier edit in this packet has covered yet:
            // overlapping packets (the population case) would otherwise
            // re-sweep the same columns once per edit. The union of swept
            // columns is unchanged; the per-edit height, point and
            // neighbourhood submissions below are not deduplicated.
            let mut covered_columns: BTreeSet<(i32, i32)> = BTreeSet::new();
            for &changed in &changed_cells {
                engine.submit_fresh_base(changed, &mut covered_columns)?;
                engine.submit_edit_rest(changed)?;
            }
            engine.drain()?;
            (engine.written, engine.unloaded)
        };
        let mut light_updates = Vec::new();
        for &(x, y, z) in &written {
            let before = self.block(x, y, z)?;
            let after = next.block(x, y, z)?;
            if let (Some(before), Some(after)) = (before, after)
                && (before.block_light, before.sky_light) != (after.block_light, after.sky_light)
            {
                light_updates.push(((x, y, z), after.block_light, after.sky_light));
            }
        }
        let mut dirty: Vec<(i32, i32)> = changed_cells
            .iter()
            .map(|&(x, _, z)| (x >> 4, z >> 4))
            .collect();
        for &((x, _, z), _, _) in &light_updates {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            for dx in chunk_neighbor_offsets(lx) {
                for dz in chunk_neighbor_offsets(lz) {
                    let key = (cx + dx, cz + dz);
                    if next.chunks.contains_key(&key) {
                        dirty.push(key);
                    }
                }
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        let mut unloaded = unloaded;
        unloaded.sort_unstable();
        unloaded.dedup();
        let changed = changed_cells[0];
        *self = next;
        Ok(RelightResult {
            changed,
            light_updates,
            dirty_chunks: dirty,
            unloaded_neighbors: unloaded,
        })
    }
}

/// Native `fd.C`/`fd.j` queue limit: the original clears the list above one
/// million pending regions. The bounded port reports it as an error instead of
/// silently continuing with incomplete light.
const NATIVE_QUEUE_LIMIT: usize = 1_000_000;
/// `fd.j` processes at most 499 regions per call and is called until empty.
const NATIVE_REGIONS_PER_CALL: usize = 499;
/// `st.a` silently skips regions above this volume.
const NATIVE_MAX_REGION_VOLUME: i32 = 32768;
/// Neighbor order of `st.a`: -X, +X, -Z, +Y, +Z, -Y.
const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, 0, -1),
    (0, 1, 0),
    (0, 0, 1),
    (0, -1, 0),
];

/// Mutable view of one scene while the native light queue drains.
struct RelightEngine<'a, F> {
    scene: &'a mut BlockScene,
    material: &'a F,
    /// Maintained height map equivalent (`lm.h`): top opaque cell + 1, or 0.
    heights: std::collections::HashMap<(i32, i32), i32>,
    queue: Queue,
    /// Cells whose nibble was written; the final diff filters no-ops.
    written: BTreeSet<(i32, i32, i32)>,
    unloaded: Vec<(i32, i32, i32)>,
    /// Every cell submitted to this drain; side-neighbour reporting for
    /// skipped unloaded columns is relative to any of them.
    changed_cells: BTreeSet<(i32, i32, i32)>,
    visited: usize,
    max_visited: usize,
}

impl<F> RelightEngine<'_, F>
where
    F: Fn(u8, u8) -> (u8, u8),
{
    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.scene.chunks.contains_key(&(chunk_x, chunk_z))
    }

    /// `fd.b(x, 0, z, 1)`: every chunk intersecting x-1..x+1 and z-1..z+1.
    fn column_available(&self, x: i32, z: i32) -> bool {
        let min_x = x.wrapping_sub(1) >> 4;
        let max_x = x.wrapping_add(1) >> 4;
        let min_z = z.wrapping_sub(1) >> 4;
        let max_z = z.wrapping_add(1) >> 4;
        (min_x..=max_x)
            .all(|chunk_x| (min_z..=max_z).all(|chunk_z| self.chunk_loaded(chunk_x, chunk_z)))
    }

    fn height(&mut self, x: i32, z: i32) -> i32 {
        if let Some(&height) = self.heights.get(&(x, z)) {
            return height;
        }
        let height = self.scan_height(x, z, None);
        self.heights.insert((x, z), height);
        height
    }

    fn scan_height(&self, x: i32, z: i32, skip: Option<i32>) -> i32 {
        for y in (0..128).rev() {
            if skip == Some(y) {
                continue;
            }
            let Ok(Some(block)) = self.scene.block(x, y, z) else {
                continue;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                return y + 1;
            }
        }
        0
    }

    /// `fd.a(eb, x, y, z)`: saved light with native y clamping; unloaded
    /// chunks read as zero.
    fn light(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        let y = y.clamp(0, 127) as u8;
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let Some(chunk) = self.scene.chunks.get(&(chunk_x, chunk_z)) else {
            return 0;
        };
        let Ok(block) = chunk.get(local_x, y, local_z) else {
            return 0;
        };
        if sky {
            block.sky_light
        } else {
            block.block_light
        }
    }

    /// `fd.b(eb, x, y, z, value)`: writes one light nibble and records it.
    fn write_light(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        value: u8,
    ) -> Result<(), RelightError> {
        if !(0..128).contains(&y) {
            return Ok(());
        }
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let Some(chunk) = self.scene.chunks.get_mut(&(chunk_x, chunk_z)) else {
            return Ok(());
        };
        let mut block = chunk
            .get(local_x, y as u8, local_z)
            .map_err(|error| RelightError::Scene(error.into()))?;
        let current = if sky {
            &mut block.sky_light
        } else {
            &mut block.block_light
        };
        if *current == value {
            return Ok(());
        }
        *current = value;
        chunk
            .set(local_x, y as u8, local_z, block)
            .map_err(|error| RelightError::Scene(error.into()))?;
        self.written.insert((x, y, z));
        Ok(())
    }

    /// `fd.o(x, y, z)`: above the height map is direct sky; outside the
    /// world above is open, below is covered, unloaded chunks are covered.
    fn can_see_sky(&mut self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return false;
        }
        if y >= 128 {
            return true;
        }
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return false;
        }
        y >= self.height(x, z)
    }

    /// `fd.a(eb, bounds, merge)`: offers a region to the native queue.
    fn enqueue(
        &mut self,
        sky: bool,
        min: [i32; 3],
        max: [i32; 3],
        merge: bool,
    ) -> Result<(), RelightError> {
        let middle_x = min[0].wrapping_add(max[0]) / 2;
        let middle_z = min[2].wrapping_add(max[2]) / 2;
        if !self.chunk_loaded(middle_x >> 4, middle_z >> 4) {
            return Ok(());
        }
        self.queue.enqueue(Region::new(sky, min, max), merge);
        if self.queue.len() > NATIVE_QUEUE_LIMIT {
            return Err(RelightError::QueueLimitExceeded {
                limit: NATIVE_QUEUE_LIMIT,
            });
        }
        Ok(())
    }

    /// `fd.a(eb, x, y, z, level)`: queues a point only when the value the
    /// propagation expects differs from the saved one.
    fn enqueue_point(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        mut level: u8,
    ) -> Result<(), RelightError> {
        if !(0..128).contains(&y) {
            return Ok(());
        }
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return Ok(());
        }
        if sky {
            if self.can_see_sky(x, y, z) {
                level = 15;
            }
        } else if let Some(block) = self.scene.block(x, y, z).map_err(RelightError::from)? {
            let emission = (self.material)(block.id, block.metadata).1;
            if emission > level {
                level = emission;
            }
        }
        if self.light(sky, x, y, z) != level {
            self.enqueue(sky, [x, y, z], [x, y, z], true)?;
        }
        Ok(())
    }

    /// The enqueue/st.a side of one native block change, reconstructed from
    /// the edited scene: `lm.a` height-map update, point regions, `lm.c`
    /// neighbour height refresh and the capture driver's 3x3x3 settle region.
    fn submit_edit(&mut self, changed: (i32, i32, i32)) -> Result<(), RelightError> {
        self.submit_base(changed)?;
        self.submit_edit_rest(changed)
    }

    /// The wide 3x3 column base region every native edit starts from. The
    /// probes submit it for the no-edit sparse case as well, so it is kept
    /// as the base of every edit.
    fn submit_base(&mut self, changed: (i32, i32, i32)) -> Result<(), RelightError> {
        let (x, _, z) = changed;
        self.enqueue(
            true,
            [x.wrapping_sub(1), 0, z.wrapping_sub(1)],
            [x.wrapping_add(1), 127, z.wrapping_add(1)],
            true,
        )
    }

    /// Batched variant of [`RelightEngine::submit_base`]: enqueue base
    /// regions only for the footprint columns of `changed` that no earlier
    /// edit of the packet has covered, grouping each row of fresh columns
    /// into one region. The middle column of a fresh run can fall into an
    /// unloaded chunk (where `enqueue` would silently drop the run), so
    /// such a run falls back to the full per-edit base region, whose middle
    /// is the edited -- always loaded -- cell.
    fn submit_fresh_base(
        &mut self,
        changed: (i32, i32, i32),
        covered_columns: &mut BTreeSet<(i32, i32)>,
    ) -> Result<(), RelightError> {
        let (x, _, z) = changed;
        let mut fresh_by_row: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        for dz in [-1, 0, 1] {
            for dx in [-1, 0, 1] {
                let column = (x.wrapping_add(dx), z.wrapping_add(dz));
                if covered_columns.insert(column) {
                    fresh_by_row.entry(column.1).or_default().push(column.0);
                }
            }
        }
        let mut needs_fallback = false;
        for (row_z, mut xs) in fresh_by_row {
            xs.sort_unstable();
            let mut run_start = xs[0];
            let mut previous = xs[0];
            for &column_x in &xs[1..] {
                if column_x == previous.wrapping_add(1) {
                    previous = column_x;
                    continue;
                }
                if !self.enqueue_base_run(run_start, previous, row_z)? {
                    needs_fallback = true;
                }
                run_start = column_x;
                previous = column_x;
            }
            if !self.enqueue_base_run(run_start, previous, row_z)? {
                needs_fallback = true;
            }
        }
        if needs_fallback {
            self.submit_base(changed)?;
        }
        Ok(())
    }

    /// Enqueues one fresh base run; returns false when the run's middle
    /// column is in an unloaded chunk and the native queue would drop it.
    fn enqueue_base_run(&mut self, min_x: i32, max_x: i32, z: i32) -> Result<bool, RelightError> {
        let middle_x = min_x.wrapping_add(max_x) / 2;
        if !self.chunk_loaded(middle_x >> 4, z >> 4) {
            return Ok(false);
        }
        self.enqueue(true, [min_x, 0, z], [max_x, 127, z], true)?;
        Ok(true)
    }

    /// Everything [`RelightEngine::submit_edit`] submits after the base
    /// region, shared by the single and batched paths.
    fn submit_edit_rest(&mut self, changed: (i32, i32, i32)) -> Result<(), RelightError> {
        let (x, y, z) = changed;
        let block = self
            .scene
            .block(x, y, z)
            .map_err(RelightError::from)?
            .ok_or(RelightError::InvalidCoordinate)?;
        let opacity = (self.material)(block.id, block.metadata).0;
        let height_without_cell = self.scan_height(x, z, Some(y));
        if opacity != 0 && y >= height_without_cell {
            // lm.a: an opaque block above the old height column.
            self.run_height_update(x, y + 1, z, height_without_cell)?;
        } else if opacity == 0 {
            let height = self.scan_height(x, z, None);
            if height <= y {
                // lm.a: the removed block was the top of its column.
                self.run_height_update(x, y, z, y + 1)?;
            }
        }
        // lm.a queues both light types for the changed cell.
        self.enqueue(true, [x, y, z], [x, y, z], true)?;
        self.enqueue(false, [x, y, z], [x, y, z], true)?;
        // lm.c refreshes the four neighbouring columns against the new height.
        let height = self.height(x, z);
        for (neighbor_x, neighbor_z) in [
            (x.wrapping_sub(1), z),
            (x.wrapping_add(1), z),
            (x, z.wrapping_sub(1)),
            (x, z.wrapping_add(1)),
        ] {
            let neighbor_height = self.neighbor_height(neighbor_x, neighbor_z);
            if neighbor_height > height {
                self.enqueue(
                    true,
                    [neighbor_x, height, neighbor_z],
                    [neighbor_x, neighbor_height, neighbor_z],
                    true,
                )?;
            } else if neighbor_height < height {
                self.enqueue(
                    true,
                    [neighbor_x, neighbor_height, neighbor_z],
                    [neighbor_x, height, neighbor_z],
                    true,
                )?;
            }
        }
        // The native capture driver settles the 3x3x3 neighbourhood of an edit.
        self.enqueue(
            true,
            [x.wrapping_sub(1), y.wrapping_sub(1), z.wrapping_sub(1)],
            [x.wrapping_add(1), y.wrapping_add(1), z.wrapping_add(1)],
            true,
        )?;
        Ok(())
    }

    fn neighbor_height(&mut self, x: i32, z: i32) -> i32 {
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return 0;
        }
        self.height(x, z)
    }

    /// `lm.g(x, height, z)`: maintain the height map and rewrite the affected
    /// sky column directly, then queue the follow-up regions.
    fn run_height_update(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        old_height: i32,
    ) -> Result<(), RelightError> {
        let mut new_height = y.max(old_height);
        while new_height > 0 {
            let Some(block) = self
                .scene
                .block(x, new_height - 1, z)
                .map_err(RelightError::from)?
            else {
                break;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                break;
            }
            new_height -= 1;
        }
        if new_height == old_height {
            return Ok(());
        }
        self.heights.insert((x, z), new_height);
        if new_height < old_height {
            for sky_y in new_height..old_height {
                self.write_light(true, x, sky_y, z, 15)?;
            }
        } else {
            self.enqueue(true, [x, old_height, z], [x, new_height, z], true)?;
            for sky_y in old_height..new_height {
                self.write_light(true, x, sky_y, z, 0)?;
            }
        }
        let mut level: i32 = 15;
        let mut sky_y = new_height;
        while sky_y > 0 && level > 0 {
            sky_y -= 1;
            let Some(block) = self.scene.block(x, sky_y, z).map_err(RelightError::from)? else {
                break;
            };
            let mut opacity = i32::from((self.material)(block.id, block.metadata).0);
            if opacity == 0 {
                opacity = 1;
            }
            level -= opacity;
            if level < 0 {
                level = 0;
            }
            self.write_light(true, x, sky_y, z, level as u8)?;
        }
        while sky_y > 0 {
            let Some(block) = self
                .scene
                .block(x, sky_y - 1, z)
                .map_err(RelightError::from)?
            else {
                break;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                break;
            }
            sky_y -= 1;
        }
        if sky_y != new_height {
            self.enqueue(
                true,
                [x.wrapping_sub(1), sky_y, z.wrapping_sub(1)],
                [x.wrapping_add(1), new_height, z.wrapping_add(1)],
                true,
            )?;
        }
        Ok(())
    }

    /// Drains the queue in native `fd.j` batches of 499 regions.
    fn drain(&mut self) -> Result<(), RelightError> {
        while !self.queue.is_empty() {
            for _ in 0..NATIVE_REGIONS_PER_CALL {
                let Some(region) = self.queue.pop() else {
                    break;
                };
                self.process(region)?;
            }
        }
        Ok(())
    }

    /// `st.a(fd)`: walks one region and propagates the selected light type.
    fn process(&mut self, region: Region) -> Result<(), RelightError> {
        let dx = region.max[0].wrapping_sub(region.min[0]).wrapping_add(1);
        let dy = region.max[1].wrapping_sub(region.min[1]).wrapping_add(1);
        let dz = region.max[2].wrapping_sub(region.min[2]).wrapping_add(1);
        if dx.wrapping_mul(dy).wrapping_mul(dz) > NATIVE_MAX_REGION_VOLUME {
            return Ok(());
        }
        if region.min[0] > region.max[0] || region.min[2] > region.max[2] {
            return Ok(());
        }
        let min_y = region.min[1].max(0);
        let max_y = region.max[1].min(127);
        let mut x = region.min[0];
        loop {
            let mut z = region.min[2];
            loop {
                if self.column_available(x, z) {
                    for y in min_y..=max_y {
                        self.process_cell(region.sky, x, y, z, region, max_y)?;
                    }
                } else {
                    for y in min_y..=max_y {
                        if self
                            .scene
                            .block(x, y, z)
                            .map_err(RelightError::from)?
                            .is_none()
                            && self.is_changed_side_neighbor(x, y, z)
                        {
                            self.unloaded.push((x, y, z));
                        }
                    }
                }
                if z == region.max[2] {
                    break;
                }
                z = z.wrapping_add(1);
            }
            if x == region.max[0] {
                break;
            }
            x = x.wrapping_add(1);
        }
        Ok(())
    }

    fn is_changed_side_neighbor(&self, x: i32, y: i32, z: i32) -> bool {
        // A changed cell sits one step away in x or z and at most one step
        // away in y; enumerating those candidates keeps this independent of
        // how many cells were submitted to the drain.
        let side_neighbors = [
            (x.wrapping_sub(1), z),
            (x.wrapping_add(1), z),
            (x, z.wrapping_sub(1)),
            (x, z.wrapping_add(1)),
        ];
        side_neighbors
            .into_iter()
            .any(|(cx, cz)| (y - 1..=y + 1).any(|cy| self.changed_cells.contains(&(cx, cy, cz))))
    }

    fn process_cell(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        region: Region,
        max_y: i32,
    ) -> Result<(), RelightError> {
        self.visited += 1;
        if self.visited > self.max_visited {
            return Err(RelightError::QueueLimitExceeded {
                limit: self.max_visited,
            });
        }
        let old = self.light(sky, x, y, z);
        let block = self
            .scene
            .block(x, y, z)
            .map_err(RelightError::from)?
            .ok_or(RelightError::InvalidCoordinate)?;
        let (opacity, emission_level) = (self.material)(block.id, block.metadata);
        if emission_level > 15 {
            return Err(RelightError::InvalidMaterial);
        }
        let attenuation = opacity.max(1);
        let mut emission = 0;
        if sky {
            if self.can_see_sky(x, y, z) {
                emission = 15;
            }
        } else if emission_level > emission {
            emission = emission_level;
        }
        let mut expected = 0;
        if attenuation < 15 || emission != 0 {
            let mut max_neighbor = 0;
            for (dx, dy, dz) in NEIGHBORS {
                max_neighbor = max_neighbor.max(self.light(
                    sky,
                    x.wrapping_add(dx),
                    y + dy,
                    z.wrapping_add(dz),
                ));
            }
            expected = max_neighbor.saturating_sub(attenuation);
            if emission > expected {
                expected = emission;
            }
        }
        if old == expected {
            return Ok(());
        }
        self.write_light(sky, x, y, z, expected)?;
        let next_level = expected.saturating_sub(1);
        self.enqueue_point(sky, x.wrapping_sub(1), y, z, next_level)?;
        self.enqueue_point(sky, x, y.wrapping_sub(1), z, next_level)?;
        self.enqueue_point(sky, x, y, z.wrapping_sub(1), next_level)?;
        if x.wrapping_add(1) >= region.max[0] {
            self.enqueue_point(sky, x.wrapping_add(1), y, z, next_level)?;
        }
        if y + 1 >= max_y {
            self.enqueue_point(sky, x, y + 1, z, next_level)?;
        }
        if z.wrapping_add(1) >= region.max[2] {
            self.enqueue_point(sky, x, y, z.wrapping_add(1), next_level)?;
        }
        Ok(())
    }
}
