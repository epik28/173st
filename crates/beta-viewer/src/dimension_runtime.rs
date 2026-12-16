//! DIMENSIONS-003-A02: viewer-side Overworld (0) <-> Nether (-1) switching.
//!
//! Two in-memory slots hold at most 25 chunks each. The inactive slot is
//! never re-read from disk: the Overworld slot is the scene loaded at
//! world entry, and the Nether slot is generated from `WorldMetadata.seed`
//! through the accepted A01 `WorldType::Hell` generator (terrain, columns
//! and Hell caves; no populate, no `DIM-1` read). A switch is planned on
//! clones — scale, destination portal find/create through the accepted
//! `travel_via_portal`, atomic apply of its writes — and only published
//! to `App` once the destination scene, mesh caches and GPU buffers all
//! built successfully. While the Nether is active, saving is refused
//! (see [`ensure_save_allowed`]); the Nether is never written to
//! `DIM-1`, an Overworld region file, or `level.dat`.
//!
//! Position convention (explicit): the viewer controller stores the feet
//! point ([`MotionState::position`]: bbox bottom-center). The native
//! entity triple `sn.aM/aN/aO` is the saved eye point used throughout the
//! accepted travel model: `sn.y = feet.y + (double)(f32) 1.62`, exactly
//! the conversion the accepted save/load paths use
//! (`saved_eye_position` / `position_from_player`). [`feet_to_sn`] and
//! [`sn_to_feet`] are inverse operations; yaw is kept and pitch becomes
//! 0 on travel, matching the accepted `teleport_to_portal`.
//!
//! Viewer determinism policy for the teleporter RNG: native `ur` draws
//! from an unseeded `java.util.Random`. The viewer is otherwise seeded
//! from the world seed (weather, drops, mobs), so each crossing seeds
//! its teleporter RNG deterministically from the world seed, the
//! from/to dimensions and the scaled `sn` position bits
//! ([`teleporter_seed`]). Same crossing, same portal orientation draw.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use beta_core::block::{BlockEdit, BlockScene, BlockSceneBounds, BlockSceneChunk};
use beta_core::chunk::{ChunkData, NIBBLES_LEN};
use beta_core::dimensions::{
    DimensionsError, Grid, PortalWrite, TravelEntity, TravelOutcome, scale_travel,
    travel_via_portal,
};
use beta_core::java_random::JavaRandom;
use beta_core::light::emission_level;
use beta_core::worldgen::{GeneratedChunk, WorldType, generate_chunk};
use beta_view::{BlockMapping, Scene, SceneBounds, SceneChunk};

use crate::edit_support::sync_edited_blocks;

/// Native player eye height as f32 widened to f64 (`sn.bo` = 1.62f), the
/// exact offset between the viewer's feet point and `sn.aM/aN/aO`.
pub const PLAYER_EYE_HEIGHT: f64 = beta_viewer::player_inventory_save::PLAYER_EYE_HEIGHT as f64;

/// 25 chunks * 32768 cells: the grid cap for one 5x5 window.
pub const MAX_GRID_CELLS: usize = 819_200;

/// Maximum chunks per dimension slot.
pub const MAX_SLOT_CHUNKS: usize = 25;

/// Errors rejected before anything is published; a failed switch leaves
/// the active dimension, scene and controller position untouched.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionSwitchError {
    NonFinitePosition,
    InvalidDimension(i32),
    InvalidDimensionPair { from: i32, to: i32 },
    CoordinateOverflow,
    TooManyChunks { dimension: i32, count: usize },
    DestinationDimensionMismatch { expected: i32, actual: i32 },
    MissingSlot(i32),
    GridTooLarge { cells: usize },
    UnsupportedTravelWrite { position: (i32, i32, i32), id: u8 },
    TargetUnloaded { position: (i32, i32, i32) },
    PortalNotFoundAfterTravel,
    ChunkSync(String),
    Dimensions(DimensionsError),
    Block(beta_core::block::BlockError),
    Chunk(beta_core::chunk::ChunkError),
    Worldgen(beta_core::worldgen::WorldGenError),
    View(beta_view::ViewError),
}

impl fmt::Display for DimensionSwitchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinitePosition => formatter.write_str("position is not finite"),
            Self::InvalidDimension(dimension) => {
                write!(formatter, "unsupported dimension {dimension}")
            }
            Self::InvalidDimensionPair { from, to } => {
                write!(
                    formatter,
                    "dimension pair {from} -> {to} is not Overworld/Nether travel"
                )
            }
            Self::CoordinateOverflow => formatter.write_str("coordinate arithmetic overflowed"),
            Self::TooManyChunks { dimension, count } => {
                write!(
                    formatter,
                    "dimension {dimension} slot holds {count} chunks (max {MAX_SLOT_CHUNKS})"
                )
            }
            Self::DestinationDimensionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "destination slot is dimension {actual}, expected {expected}"
                )
            }
            Self::MissingSlot(dimension) => {
                write!(formatter, "no in-memory slot for dimension {dimension}")
            }
            Self::GridTooLarge { cells } => {
                write!(
                    formatter,
                    "portal grid would hold {cells} cells (max {MAX_GRID_CELLS})"
                )
            }
            Self::UnsupportedTravelWrite { position, id } => {
                write!(
                    formatter,
                    "travel write at {position:?} has unsupported block id {id}"
                )
            }
            Self::TargetUnloaded { position } => {
                write!(formatter, "travel write targets unloaded cell {position:?}")
            }
            Self::PortalNotFoundAfterTravel => {
                formatter.write_str("no destination portal found after travel")
            }
            Self::ChunkSync(error) => write!(formatter, "chunk sync failed: {error}"),
            Self::Dimensions(error) => write!(formatter, "{error}"),
            Self::Block(error) => write!(formatter, "{error}"),
            Self::Chunk(error) => write!(formatter, "{error}"),
            Self::Worldgen(error) => write!(formatter, "{error}"),
            Self::View(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for DimensionSwitchError {}

impl From<DimensionsError> for DimensionSwitchError {
    fn from(error: DimensionsError) -> Self {
        Self::Dimensions(error)
    }
}

impl From<beta_core::block::BlockError> for DimensionSwitchError {
    fn from(error: beta_core::block::BlockError) -> Self {
        Self::Block(error)
    }
}

impl From<beta_core::chunk::ChunkError> for DimensionSwitchError {
    fn from(error: beta_core::chunk::ChunkError) -> Self {
        Self::Chunk(error)
    }
}

impl From<beta_core::worldgen::WorldGenError> for DimensionSwitchError {
    fn from(error: beta_core::worldgen::WorldGenError) -> Self {
        Self::Worldgen(error)
    }
}

impl From<beta_view::ViewError> for DimensionSwitchError {
    fn from(error: beta_view::ViewError) -> Self {
        Self::View(error)
    }
}

pub type DimensionSwitchResult<T> = Result<T, DimensionSwitchError>;

/// Viewer feet point -> native `sn.aM/aN/aO` eye-point triple.
#[must_use]
pub fn feet_to_sn(feet: [f64; 3]) -> [f64; 3] {
    [feet[0], feet[1] + PLAYER_EYE_HEIGHT, feet[2]]
}

/// Native `sn.aM/aN/aO` eye-point triple -> viewer feet point.
#[must_use]
pub fn sn_to_feet(sn: [f64; 3]) -> [f64; 3] {
    [sn[0], sn[1] - PLAYER_EYE_HEIGHT, sn[2]]
}

/// Floor-divide a world coordinate by 16 to its chunk coordinate.
pub fn chunk_coord_of(value: f64) -> DimensionSwitchResult<i32> {
    if !value.is_finite() {
        return Err(DimensionSwitchError::NonFinitePosition);
    }
    let chunk = (value / 16.0).floor();
    if chunk < f64::from(i32::MIN) || chunk > f64::from(i32::MAX) {
        return Err(DimensionSwitchError::CoordinateOverflow);
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(chunk as i32)
}

/// Save guard (DIMENSIONS-003-A02): while a non-Overworld dimension is
/// active, no save may be published. Wired at the top of
/// `save_disposable_copy_inner`; the Nether window therefore never
/// reaches `DIM-1`, an Overworld region, or `level.dat`.
pub fn ensure_save_allowed(active_dimension: i32) -> Result<(), String> {
    if active_dimension == 0 {
        Ok(())
    } else {
        Err(format!(
            "save refused while dimension {active_dimension} is active; \
             return to the Overworld (dimension 0) through a portal first \
             (the Nether is never saved)"
        ))
    }
}

/// Deterministic per-crossing teleporter seed (viewer policy, see the
/// module docs): world seed mixed with direction and scaled position.
#[must_use]
pub fn teleporter_seed(world_seed: i64, from: i32, to: i32, scaled_sn: [f64; 3]) -> i64 {
    let mut seed = world_seed;
    seed ^= i64::from(to).wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64);
    seed = seed.wrapping_add(i64::from(from));
    seed ^= (scaled_sn[0].to_bits() as i64).wrapping_mul(0xBF58_476D_1CE4_E5B9_u64 as i64);
    seed ^= (scaled_sn[1].to_bits() as i64).wrapping_mul(0x94D0_49BB_1331_11EB_u64 as i64);
    seed ^= (scaled_sn[2].to_bits() as i64).rotate_left(32);
    seed
}

/// One dimension's bounded scene: at most 25 chunks, held in memory.
#[derive(Debug, Clone)]
pub struct DimensionSlot {
    pub dimension: i32,
    pub scene_chunks: Vec<SceneChunk>,
    pub block_scene: BlockScene,
}

impl DimensionSlot {
    pub fn new(
        dimension: i32,
        scene_chunks: Vec<SceneChunk>,
        block_scene: BlockScene,
    ) -> DimensionSwitchResult<Self> {
        let slot = Self {
            dimension,
            scene_chunks,
            block_scene,
        };
        slot.validate()?;
        Ok(slot)
    }

    pub fn validate(&self) -> DimensionSwitchResult<()> {
        if !matches!(self.dimension, 0 | -1) {
            return Err(DimensionSwitchError::InvalidDimension(self.dimension));
        }
        if self.scene_chunks.len() > MAX_SLOT_CHUNKS {
            return Err(DimensionSwitchError::TooManyChunks {
                dimension: self.dimension,
                count: self.scene_chunks.len(),
            });
        }
        let bounds = self.block_scene.bounds();
        let mut unique = BTreeSet::new();
        for chunk in &self.scene_chunks {
            if chunk.x < bounds.min_chunk_x
                || chunk.x >= bounds.min_chunk_x + i32::from(bounds.width)
                || chunk.z < bounds.min_chunk_z
                || chunk.z >= bounds.min_chunk_z + i32::from(bounds.depth)
                || !unique.insert((chunk.x, chunk.z))
            {
                return Err(DimensionSwitchError::CoordinateOverflow);
            }
        }
        Ok(())
    }

    /// Centre chunk of the slot window (the chunk a generation centred
    /// on, or the middle of the loaded window).
    #[must_use]
    pub fn centre_chunk(&self) -> (i32, i32) {
        let bounds = self.block_scene.bounds();
        (
            bounds.min_chunk_x + i32::from(bounds.width / 2),
            bounds.min_chunk_z + i32::from(bounds.depth / 2),
        )
    }
}

/// The two dimension slots plus the active dimension. The Overworld
/// slot always exists (loaded at world entry); the Nether slot is
/// generated on first travel and thereafter kept in memory.
#[derive(Debug, Clone)]
pub struct DimensionRuntime {
    seed: i64,
    overworld: DimensionSlot,
    nether: Option<DimensionSlot>,
    active: i32,
}

impl DimensionRuntime {
    pub fn new(seed: i64, initial: DimensionSlot) -> DimensionSwitchResult<Self> {
        initial.validate()?;
        let active = initial.dimension;
        let (overworld, nether) = match initial.dimension {
            0 => (initial, None),
            -1 => {
                let empty_overworld = DimensionSlot {
                    dimension: 0,
                    scene_chunks: Vec::new(),
                    block_scene: BlockScene::new(BlockSceneBounds::new(0, 0, 1, 1)?, Vec::new())?,
                };
                (empty_overworld, Some(initial))
            }
            dimension => return Err(DimensionSwitchError::InvalidDimension(dimension)),
        };
        Ok(Self {
            seed,
            overworld,
            nether,
            active,
        })
    }

    #[must_use]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    #[must_use]
    pub const fn active_dimension(&self) -> i32 {
        self.active
    }

    #[must_use]
    pub fn slot(&self, dimension: i32) -> Option<&DimensionSlot> {
        match dimension {
            0 => Some(&self.overworld),
            -1 => self.nether.as_ref(),
            _ => None,
        }
    }

    /// Replace the slot for `slot.dimension` (the inactive slot stays in
    /// memory; nothing is ever re-read from disk).
    pub fn store(&mut self, slot: DimensionSlot) -> DimensionSwitchResult<()> {
        slot.validate()?;
        match slot.dimension {
            0 => self.overworld = slot,
            -1 => self.nether = Some(slot),
            dimension => return Err(DimensionSwitchError::InvalidDimension(dimension)),
        }
        Ok(())
    }

    pub fn set_active(&mut self, dimension: i32) -> DimensionSwitchResult<()> {
        if !matches!(dimension, 0 | -1) {
            return Err(DimensionSwitchError::InvalidDimension(dimension));
        }
        if self.slot(dimension).is_none() {
            return Err(DimensionSwitchError::MissingSlot(dimension));
        }
        self.active = dimension;
        Ok(())
    }
}

/// Build the accepted portal/travel `Grid` from a `BlockScene`: nonzero
/// cells only, capped at [`MAX_GRID_CELLS`].
pub fn grid_from_block_scene(scene: &BlockScene) -> DimensionSwitchResult<Grid> {
    let bounds = scene.bounds();
    let x0 = bounds.min_chunk_x * 16;
    let z0 = bounds.min_chunk_z * 16;
    let x1 = x0 + i32::from(bounds.width) * 16;
    let z1 = z0 + i32::from(bounds.depth) * 16;
    let mut grid: Grid = BTreeMap::new();
    for x in x0..x1 {
        for z in z0..z1 {
            for y in 0..128 {
                let block = scene
                    .block(x, y, z)
                    .map_err(DimensionSwitchError::Block)?
                    .unwrap_or_default();
                if block.id != 0 {
                    grid.insert((x, y, z), (block.id, block.metadata));
                    if grid.len() > MAX_GRID_CELLS {
                        return Err(DimensionSwitchError::GridTooLarge { cells: grid.len() });
                    }
                }
            }
        }
    }
    Ok(grid)
}

/// A travel write is supported when it clears a cell, writes the portal
/// block (rendered by the dedicated portal pass), or writes an id the
/// viewer has a render mapping for at that metadata.
fn travel_write_supported(write: &PortalWrite, mappings: &[BlockMapping]) -> bool {
    write.id == 0
        || write.id == crate::portal_runtime::PORTAL_BLOCK_ID
        || mappings
            .iter()
            .any(|mapping| mapping.key.id == write.id && mapping.key.metadata == write.metadata)
}

/// Apply `TravelOutcome`/portal `writes` to a cloned destination scene
/// atomically: every write is validated (supported id, loaded target)
/// before any state changes, duplicates collapse last-write-wins, and
/// the batch goes through the accepted `apply_block_states`. An
/// unsupported id therefore rolls back the whole destination scene.
pub fn apply_travel_writes(
    scene: &mut BlockScene,
    writes: &[PortalWrite],
    mappings: &[BlockMapping],
) -> DimensionSwitchResult<Option<BlockEdit>> {
    let mut unique: BTreeMap<(i32, i32, i32), PortalWrite> = BTreeMap::new();
    for write in writes {
        unique.insert(write.position, *write);
    }
    let mut updates = Vec::with_capacity(unique.len());
    for write in unique.values() {
        if !travel_write_supported(write, mappings) {
            return Err(DimensionSwitchError::UnsupportedTravelWrite {
                position: write.position,
                id: write.id,
            });
        }
        let current = scene
            .block(write.position.0, write.position.1, write.position.2)
            .map_err(DimensionSwitchError::Block)?
            .ok_or(DimensionSwitchError::TargetUnloaded {
                position: write.position,
            })?;
        updates.push((
            write.position,
            beta_core::chunk::BlockData {
                id: write.id,
                metadata: write.metadata,
                // No light propagation in this slice: a written emitter
                // (portal 90) carries its accepted emission level, other
                // writes carry none; sky light is preserved as loaded
                // (all zero in the generated Nether window).
                block_light: if write.id == 0 {
                    0
                } else {
                    emission_level(write.id)
                },
                sky_light: current.sky_light,
            },
        ));
    }
    scene
        .apply_block_states(&updates)
        .map_err(DimensionSwitchError::Block)
}

/// Convert one accepted A01 Hell chunk into viewer `ChunkData`:
/// metadata from the generator (all zero), `sky_light = 0`, and
/// `block_light` only on emitters (lava 10/11, glowstone 89) at their
/// accepted `emission_level` (15). No light propagation in this slice.
fn nether_chunk_data(generated: &GeneratedChunk) -> DimensionSwitchResult<ChunkData> {
    let mut block_light = vec![0_u8; NIBBLES_LEN];
    for (index, &id) in generated.blocks.iter().enumerate() {
        let level = match id {
            10 | 11 | 89 => emission_level(id),
            _ => 0,
        };
        if level != 0 {
            if index & 1 == 0 {
                block_light[index >> 1] |= level & 0x0F;
            } else {
                block_light[index >> 1] |= (level & 0x0F) << 4;
            }
        }
    }
    Ok(ChunkData::from_raw(
        generated.blocks.to_vec(),
        generated.metadata.to_vec(),
        block_light,
        vec![0_u8; NIBBLES_LEN],
    )?)
}

/// Generate the 5x5 Nether window centred on `centre` (the chunk
/// containing the scaled arrival point) from the world seed via A01.
pub fn generate_nether_slot(seed: i64, centre: (i32, i32)) -> DimensionSwitchResult<DimensionSlot> {
    let min_x = centre
        .0
        .checked_sub(2)
        .ok_or(DimensionSwitchError::CoordinateOverflow)?;
    let min_z = centre
        .1
        .checked_sub(2)
        .ok_or(DimensionSwitchError::CoordinateOverflow)?;
    let bounds = BlockSceneBounds::new(min_x, min_z, 5, 5)?;
    let mut scene_chunks = Vec::with_capacity(MAX_SLOT_CHUNKS);
    let mut block_chunks = Vec::with_capacity(MAX_SLOT_CHUNKS);
    for cz in min_z..min_z + 5 {
        for cx in min_x..min_x + 5 {
            let generated = generate_chunk(seed, cx, cz, WorldType::Hell)?;
            let data = nether_chunk_data(&generated)?;
            scene_chunks.push(SceneChunk {
                x: cx,
                z: cz,
                data: data.clone(),
            });
            block_chunks.push(BlockSceneChunk { x: cx, z: cz, data });
        }
    }
    let block_scene = BlockScene::new(bounds, block_chunks)?;
    DimensionSlot::new(-1, scene_chunks, block_scene)
}

/// Result of planning one crossing against a destination slot clone.
#[derive(Debug, Clone)]
pub struct TravelPlan {
    /// Destination slot with portal writes applied and chunks synced.
    pub slot: DimensionSlot,
    /// Viewer feet position after the accepted teleport.
    pub feet: [f64; 3],
    /// Native `sn.aM/aN/aO` triple after the accepted teleport.
    pub sn_position: [f64; 3],
    /// Yaw kept by the teleport (wrapped by `sn.c` semantics).
    pub yaw: f32,
    pub outcome: TravelOutcome,
}

/// Plan one crossing purely: scale the `sn` position, run the accepted
/// find/make/travel over a grid built from the destination slot, apply
/// its writes atomically to the slot's `BlockScene`, and sync the
/// slot's scene chunks. Nothing in `App` is touched here.
pub fn plan_dimension_travel(
    feet: [f64; 3],
    yaw: f32,
    from: i32,
    to: i32,
    mut destination: DimensionSlot,
    world_seed: i64,
    mappings: &[BlockMapping],
) -> DimensionSwitchResult<TravelPlan> {
    if feet.iter().any(|value| !value.is_finite()) || !yaw.is_finite() {
        return Err(DimensionSwitchError::NonFinitePosition);
    }
    if destination.dimension != to {
        return Err(DimensionSwitchError::DestinationDimensionMismatch {
            expected: to,
            actual: destination.dimension,
        });
    }
    if !matches!((from, to), (0, -1) | (-1, 0)) {
        return Err(DimensionSwitchError::InvalidDimensionPair { from, to });
    }
    let sn = feet_to_sn(feet);
    let scaled_sn = scale_travel(sn, from, to)?;
    let mut grid = grid_from_block_scene(&destination.block_scene)?;
    let mut entity = TravelEntity::new(scaled_sn, [0.0; 3], yaw, 0.0, PLAYER_EYE_HEIGHT as f32)?;
    let mut teleporter_rng = JavaRandom::new(teleporter_seed(world_seed, from, to, scaled_sn));
    let outcome = travel_via_portal(&mut grid, &mut entity, &mut teleporter_rng)?;
    if !outcome.found_after {
        return Err(DimensionSwitchError::PortalNotFoundAfterTravel);
    }
    let edit = apply_travel_writes(&mut destination.block_scene, &outcome.writes, mappings)?;
    if let Some(edit) = edit {
        let mut changed = vec![edit.changed];
        changed.extend(edit.additional_changed.iter().copied());
        sync_edited_blocks(
            &destination.block_scene,
            &mut destination.scene_chunks,
            &changed,
        )
        .map_err(|error| DimensionSwitchError::ChunkSync(error.to_string()))?;
    }
    destination.validate()?;
    Ok(TravelPlan {
        feet: sn_to_feet(entity.position),
        sn_position: entity.position,
        yaw: entity.yaw,
        slot: destination,
        outcome,
    })
}

/// What a successful `App` switch published (for logging).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionSwitchReport {
    pub from: i32,
    pub to: i32,
    pub found_before: bool,
    pub created: bool,
    pub found_after: bool,
    pub writes_applied: usize,
    pub feet: [f64; 3],
    pub sn_position: [f64; 3],
}

impl crate::App {
    /// Handle one `PortalEvent::Travel` crossing: plan against the
    /// destination slot, build its scene/mesh/GPU state on clones, then
    /// swap the active slot, weather/light/sky and controller position.
    /// The f32 `PortalRuntime` is not reset; its travel cooldown is
    /// armed (`z = 10`) after a successful switch.
    pub(crate) fn switch_dimension_on_portal_travel(
        &mut self,
    ) -> Result<DimensionSwitchReport, Box<dyn std::error::Error>> {
        use crate::mesh_cache::{
            build_portal_mesh_cache, join_fluid_cache, join_portal_cache,
            prepare_fluid_gpu_buffers, prepare_portal_gpu_buffer, section_mesh_stats,
        };
        use crate::render::create_gpu_section_mesh;

        let from = self.dimension_runtime.active_dimension();
        let to = match from {
            0 => -1,
            -1 => 0,
            other => {
                return Err(format!("cannot switch from dimension {other}").into());
            }
        };
        let feet = self.controller.state.position;
        let yaw = self.controller.state.yaw_degrees;
        if self.weather_runtime.dimension() != from {
            return Err(format!(
                "weather dimension {} disagrees with active dimension {from}",
                self.weather_runtime.dimension()
            )
            .into());
        }
        let scaled_sn = scale_travel(feet_to_sn(feet), from, to)?;
        let destination_base = if to == -1 {
            let centre = (chunk_coord_of(scaled_sn[0])?, chunk_coord_of(scaled_sn[2])?);
            match self.dimension_runtime.slot(-1) {
                Some(slot) if slot.centre_chunk() == centre => slot.clone(),
                _ => generate_nether_slot(self.dimension_runtime.seed(), centre)?,
            }
        } else {
            self.dimension_runtime
                .slot(0)
                .cloned()
                .ok_or(DimensionSwitchError::MissingSlot(0))?
        };
        let plan = plan_dimension_travel(
            feet,
            yaw,
            from,
            to,
            destination_base,
            self.dimension_runtime.seed(),
            &self.mappings,
        )?;

        let bounds = plan.slot.block_scene.bounds();
        let mut destination_scene = Scene::new(
            SceneBounds::new(
                bounds.min_chunk_x,
                bounds.min_chunk_z,
                bounds.width,
                bounds.depth,
            )?,
            plan.slot.scene_chunks.clone(),
            self.mappings.clone(),
        )?;
        destination_scene.enable_fancy_leaves();
        let destination_light = if to == -1 {
            beta_core::light::LightDimension::Nether
        } else {
            beta_core::light::LightDimension::Overworld
        };
        let destination_subtraction = beta_core::light::sky_subtraction(
            self.weather_runtime.world_time(),
            1.0,
            destination_light,
        )?;
        let (new_sections, new_fluids) = crate::scene_loader::build_section_mesh_cache(
            &destination_scene,
            &self.color_maps,
            &mut self.climate_cache,
        )?;
        let new_fluid_mesh = join_fluid_cache(&new_fluids);
        let new_portal_cache = build_portal_mesh_cache(&destination_scene)?;
        let new_portal_vertices = join_portal_cache(
            &new_portal_cache,
            destination_subtraction,
            destination_light,
        )?;
        let (visible_faces, unsupported_blocks) = section_mesh_stats(&new_sections);
        let loaded_chunks = destination_scene.loaded_chunks();

        // Prepare every GPU buffer before publishing anything.
        let prepared_gpu = match self.gpu.as_ref() {
            Some(gpu) => {
                let mut sections = BTreeMap::new();
                for (key, mesh) in &new_sections {
                    if !mesh.indices.is_empty() {
                        sections.insert(
                            *key,
                            create_gpu_section_mesh(
                                &gpu.device,
                                mesh,
                                destination_subtraction,
                                destination_light,
                                gpu.terrain_mipmapped,
                            )?,
                        );
                    }
                }
                let fluid = prepare_fluid_gpu_buffers(&gpu.device, &new_fluid_mesh.vertices)?;
                let portal = prepare_portal_gpu_buffer(&gpu.device, &new_portal_vertices)?;
                Some((sections, fluid, portal))
            }
            None => None,
        };

        // Validate both slots before mutating anything in `App`.
        let current_slot = DimensionSlot {
            dimension: from,
            scene_chunks: self.scene_chunks.clone(),
            block_scene: self.block_scene.clone(),
        };
        current_slot.validate()?;
        plan.slot.validate()?;

        self.dimension_runtime.store(current_slot)?;
        self.dimension_runtime.store(plan.slot.clone())?;
        self.dimension_runtime.set_active(to)?;

        self.scene_chunks = plan.slot.scene_chunks.clone();
        self.block_scene = plan.slot.block_scene.clone();
        self.scene = destination_scene;
        self.section_meshes = new_sections;
        self.chunk_fluid_meshes = new_fluids;
        self.fluid_mesh = new_fluid_mesh;
        self.chunk_portal_meshes = new_portal_cache;
        self.portal_vertices = new_portal_vertices;
        self.visible_faces = visible_faces;
        self.unsupported_blocks = unsupported_blocks;
        self.loaded_chunks = loaded_chunks;
        self.light_dimension = destination_light;
        self.sky_subtraction = destination_subtraction;
        self.weather_runtime.set_dimension(to);

        if let Some((sections, fluid, portal)) = prepared_gpu {
            let gpu = self
                .gpu
                .as_mut()
                .expect("GPU buffers were prepared from a present GPU");
            gpu.section_meshes = sections;
            gpu.fluid_vertex = fluid.0;
            gpu.fluid_index = fluid.1;
            gpu.fluid_vertex_count = fluid.2;
            gpu.fluid_index_count = 0;
            gpu.portal_vertex = portal.0;
            gpu.portal_vertex_count = portal.1;
        }

        let debug_flight = self.controller.debug_flight;
        let mut state = beta_core::motion::MotionState::new(plan.feet);
        state.yaw_degrees = plan.yaw;
        self.controller = beta_viewer::controller::MotionController::new(state);
        self.controller.debug_flight = debug_flight;
        self.native_pitch_degrees = 0.0;
        self.camera.pitch = 0.0;
        self.camera.yaw = -yaw.to_radians();
        self.aimed_hit = None;
        self.mining.reset();
        self.portal_runtime.arm_travel_cooldown();

        Ok(DimensionSwitchReport {
            from,
            to,
            found_before: plan.outcome.found_before,
            created: plan.outcome.created,
            found_after: plan.outcome.found_after,
            writes_applied: plan.outcome.writes.len(),
            feet: plan.feet,
            sn_position: plan.sn_position,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::block::BlockSceneChunk;
    use beta_core::chunk::BlockData;
    use beta_view::{BlockStateKey, SceneChunk};

    fn mapping(id: u8) -> BlockMapping {
        BlockMapping {
            key: BlockStateKey {
                id,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [0; 6],
            supported: true,
        }
    }

    fn test_mappings() -> Vec<BlockMapping> {
        vec![
            mapping(1),
            mapping(7),
            mapping(13),
            mapping(49),
            mapping(87),
            mapping(88),
        ]
    }

    fn small_slot(
        dimension: i32,
        min_chunk: i32,
        width: u8,
        states: &[(i32, i32, i32, u8)],
    ) -> DimensionSlot {
        let mut chunks = Vec::new();
        let mut block_chunks = Vec::new();
        for cz in min_chunk..min_chunk + i32::from(width) {
            for cx in min_chunk..min_chunk + i32::from(width) {
                let mut data = ChunkData::new();
                for &(x, y, z, id) in states {
                    if x >> 4 == cx && z >> 4 == cz {
                        data.set(
                            (x & 15) as u8,
                            y as u8,
                            (z & 15) as u8,
                            BlockData {
                                id,
                                ..BlockData::default()
                            },
                        )
                        .unwrap();
                    }
                }
                chunks.push(SceneChunk {
                    x: cx,
                    z: cz,
                    data: data.clone(),
                });
                block_chunks.push(BlockSceneChunk { x: cx, z: cz, data });
            }
        }
        let block_scene = BlockScene::new(
            BlockSceneBounds::new(min_chunk, min_chunk, width, width).unwrap(),
            block_chunks,
        )
        .unwrap();
        DimensionSlot::new(dimension, chunks, block_scene).unwrap()
    }

    /// Prebuilt along-X portal frame with its lower-left interior at
    /// `origin` (interior portal cells are (ox..ox+1, oy..oy+2, oz)).
    fn portal_frame_states(origin: (i32, i32, i32)) -> Vec<(i32, i32, i32, u8)> {
        let mut states = Vec::new();
        for a in 0..4 {
            for b in -1..4 {
                let border = a == 0 || a == 3 || b == -1 || b == 3;
                states.push((
                    origin.0 + a - 1,
                    origin.1 + b,
                    origin.2,
                    if border { 49 } else { 90 },
                ));
            }
        }
        states
    }

    #[test]
    fn dimension_position_round_trip_is_exact() {
        for feet in [
            [0.0, 0.0, 0.0],
            [8.5, 64.0, -3.25],
            [-16.0, 65.5, 16.0],
            [100.25, 127.0, -100.75],
            [8.0, 1.0, 8.0],
        ] {
            let sn = feet_to_sn(feet);
            assert_eq!(sn[0], feet[0]);
            assert_eq!(sn[2], feet[2]);
            assert_eq!(sn[1].to_bits(), (feet[1] + PLAYER_EYE_HEIGHT).to_bits());
            assert_eq!(sn_to_feet(sn), feet, "round-trip for {feet:?}");
        }
        // The offset is exactly the f32 1.62 widened, as on the save path.
        assert_eq!(PLAYER_EYE_HEIGHT.to_bits(), f64::from(1.62_f32).to_bits());
    }

    #[test]
    fn dimension_chunk_coord_floors_like_native() {
        assert_eq!(chunk_coord_of(0.0).unwrap(), 0);
        assert_eq!(chunk_coord_of(15.9).unwrap(), 0);
        assert_eq!(chunk_coord_of(16.0).unwrap(), 1);
        assert_eq!(chunk_coord_of(-0.1).unwrap(), -1);
        assert_eq!(chunk_coord_of(-16.0).unwrap(), -1);
        assert_eq!(chunk_coord_of(-16.1).unwrap(), -2);
        assert!(chunk_coord_of(f64::NAN).is_err());
    }

    #[test]
    fn dimension_slots_keep_inactive_slot_in_memory() {
        let overworld = small_slot(0, 0, 1, &[(1, 64, 1, 1)]);
        let mut runtime = DimensionRuntime::new(42, overworld).unwrap();
        assert_eq!(runtime.active_dimension(), 0);
        assert_eq!(runtime.seed(), 42);
        let nether = small_slot(-1, -1, 3, &[]);
        runtime.store(nether).unwrap();
        runtime.set_active(-1).unwrap();
        assert_eq!(runtime.active_dimension(), -1);
        // The inactive Overworld slot is still the in-memory original.
        let stored = runtime.slot(0).unwrap();
        assert_eq!(stored.scene_chunks.len(), 1);
        assert_eq!(stored.block_scene.block(1, 64, 1).unwrap().unwrap().id, 1);
        runtime.set_active(0).unwrap();
        assert_eq!(runtime.slot(-1).unwrap().scene_chunks.len(), 9);
        // Dimension and capacity guards.
        assert!(runtime.set_active(1).is_err());
        let too_many = DimensionSlot {
            dimension: 0,
            scene_chunks: (0..26)
                .map(|i| SceneChunk {
                    x: i,
                    z: 0,
                    data: ChunkData::new(),
                })
                .collect(),
            block_scene: small_slot(0, 0, 1, &[]).block_scene,
        };
        assert!(matches!(
            runtime.store(too_many),
            Err(DimensionSwitchError::TooManyChunks { count: 26, .. })
        ));
    }

    #[test]
    fn dimension_save_guard_rejects_nether() {
        assert!(ensure_save_allowed(0).is_ok());
        for dimension in [-1, 1] {
            let error = ensure_save_allowed(dimension).unwrap_err();
            assert!(error.contains("refused"), "{error}");
            assert!(error.contains("never saved"), "{error}");
        }
    }

    #[test]
    fn dimension_grid_contains_only_nonzero_cells() {
        let slot = small_slot(0, 0, 1, &[(1, 64, 1, 1), (2, 64, 1, 87)]);
        let grid = grid_from_block_scene(&slot.block_scene).unwrap();
        assert_eq!(grid.len(), 2);
        assert_eq!(grid[&(1, 64, 1)], (1, 0));
        assert_eq!(grid[&(2, 64, 1)], (87, 0));
        assert!(!grid.contains_key(&(0, 64, 0)));
    }

    #[test]
    fn dimension_atomic_rollback_on_unsupported_write() {
        let mut slot = small_slot(0, 0, 1, &[(1, 64, 1, 1)]);
        let revision_before = slot.block_scene.revision();
        let writes = vec![
            PortalWrite {
                position: (2, 64, 1),
                id: 49,
                metadata: 0,
            },
            PortalWrite {
                position: (3, 64, 1),
                id: 200,
                metadata: 0,
            },
        ];
        let error =
            apply_travel_writes(&mut slot.block_scene, &writes, &test_mappings()).unwrap_err();
        assert!(matches!(
            error,
            DimensionSwitchError::UnsupportedTravelWrite { id: 200, .. }
        ));
        // Nothing was applied: the valid write rolled back with the rest.
        assert_eq!(slot.block_scene.revision(), revision_before);
        assert_eq!(slot.block_scene.block(2, 64, 1).unwrap().unwrap().id, 0);
        assert_eq!(slot.block_scene.block(1, 64, 1).unwrap().unwrap().id, 1);
    }

    #[test]
    fn dimension_travel_creates_portal_on_small_grid() {
        // Arrival scaled position (8, *, 8) in an empty 3x3 window:
        // the accepted teleporter must create a frame and land in it.
        let destination = small_slot(-1, -1, 3, &[]);
        let plan = plan_dimension_travel(
            [64.0, 64.0, 64.0],
            123.0,
            0,
            -1,
            destination,
            7,
            &test_mappings(),
        )
        .unwrap();
        assert!(plan.outcome.created);
        assert!(plan.outcome.found_after);
        assert_eq!(plan.yaw, 123.0);
        // Feet sit half a block above the portal frame's bottom
        // interior row; x/z are the portal centre (8.5-ish).
        let feet_block = plan
            .slot
            .block_scene
            .block(
                plan.feet[0].floor() as i32,
                plan.feet[1].floor() as i32,
                plan.feet[2].floor() as i32,
            )
            .unwrap()
            .unwrap();
        assert_eq!(feet_block.id, 90);
        // Centre-adjusted by the accepted teleport: a neighbouring
        // portal cell shifts the landing point by 0.5 from cell+0.5.
        assert_eq!(plan.feet[0], 8.5);
        assert_eq!(plan.feet[2], 9.0);
    }

    #[test]
    fn dimension_return_finds_overworld_portal() {
        // Prebuilt Overworld frame around block x 64 (inverse-scaled
        // arrival), in a 3x3-chunk window starting at chunk (3,3).
        let mut states = portal_frame_states((63, 64, 64));
        states.push((63, 63, 64, 1));
        let destination = small_slot(0, 3, 3, &states);
        let plan = plan_dimension_travel(
            [8.0, 64.5, 8.0],
            -45.0,
            -1,
            0,
            destination,
            7,
            &test_mappings(),
        )
        .unwrap();
        assert!(plan.outcome.found_before);
        assert!(!plan.outcome.created);
        assert!(plan.outcome.writes.is_empty());
        // Scaled arrival (64, *, 64): the tie keeps the first segment
        // (x=63), and the neighbouring portal cell at x=64 shifts the
        // landing point by +0.5 (accepted centre adjustment).
        assert_eq!(plan.feet[0], 64.0);
        assert_eq!(plan.feet[2], 64.5);
        assert_eq!(plan.yaw, -45.0);
    }

    #[test]
    fn dimension_teleporter_seed_is_deterministic_per_crossing() {
        let scaled = [8.0, 66.62, 8.0];
        let first = teleporter_seed(99, 0, -1, scaled);
        assert_eq!(first, teleporter_seed(99, 0, -1, scaled));
        assert_ne!(first, teleporter_seed(99, 0, -1, [9.0, 66.62, 8.0]));
        assert_ne!(first, teleporter_seed(99, -1, 0, scaled));
    }

    #[test]
    fn nether_slot_generation_uses_hell_chunks_and_emitter_light_only() {
        let slot = generate_nether_slot(0, (0, 0)).unwrap();
        assert_eq!(slot.dimension, -1);
        assert_eq!(slot.scene_chunks.len(), 25);
        assert_eq!(slot.centre_chunk(), (0, 0));
        // Chunk (0,0): hellrock and bedrock present, metadata zero,
        // sky light zero, block light only on lava/glowstone emitters.
        let centre = slot
            .scene_chunks
            .iter()
            .find(|chunk| chunk.x == 0 && chunk.z == 0)
            .unwrap();
        let (blocks, metadata, block_light, sky_light) = centre.data.raw_arrays();
        assert!(blocks.contains(&87));
        assert!(blocks.contains(&7));
        assert!(metadata.iter().all(|byte| *byte == 0));
        assert!(sky_light.iter().all(|byte| *byte == 0));
        for index in 0..blocks.len() {
            let byte = block_light[index >> 1];
            let level = if index & 1 == 0 {
                byte & 0x0F
            } else {
                byte >> 4
            };
            if level != 0 {
                assert_eq!(level, 15, "emitter light at {index}");
                assert!(
                    matches!(blocks[index], 10 | 11 | 89),
                    "non-emitter {} lit at {index}",
                    blocks[index]
                );
            }
        }
    }
}
