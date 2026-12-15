use crate::edit_support::scene_area_loaded;
use crate::tick_runtime;
use beta_core::{
    block::BlockScene,
    chunk::{BlockData, split_block_coord},
};
use beta_view::{BlockMapping, Scene};
use std::collections::BTreeSet;
/// Mutable adapter from a working clone of the disposable viewer
/// `BlockScene` to the accepted tick worlds. Reads and writes hit only
/// the clone; changed positions are recorded for one batch publish, so a
/// failed tick discards every edit. Colliders come from the pre-tick
/// render `Scene` snapshot. Weather, lightning, cave sound, tree
/// generation and TNT priming have no viewer runtime: the adapter
/// supplies explicit `false`/counters for them (documented viewer
/// limitations) instead of inventing world data.
pub(crate) struct ViewerTickWorld<'a> {
    pub(crate) scene: &'a mut BlockScene,
    pub(crate) colliders: &'a Scene,
    pub(crate) mappings: &'a [BlockMapping],
    pub(crate) sky_subtraction: u8,
    pub(crate) player_position: [f64; 3],
    pub(crate) pending: Vec<tick_runtime::ScheduleRequest>,
    pub(crate) changed: BTreeSet<(i32, i32, i32)>,
    pub(crate) trees_requested: usize,
    pub(crate) tnt_primed: usize,
    pub(crate) lightning_spawned: usize,
    pub(crate) sounds_played: usize,
    pub(crate) fluid_selections: usize,
    pub(crate) unsupported_selections: usize,
}

impl ViewerTickWorld<'_> {
    pub(crate) fn cell(&self, position: (i32, i32, i32)) -> Result<BlockData, String> {
        self.scene
            .block(position.0, position.1, position.2)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("tick world read unloaded cell {position:?}"))
    }

    /// Read path matching native `fd.a(III)`: outside build height the
    /// block reads as air (0), but the owning chunk must still be loaded
    /// (checked explicitly). Writes keep using [`Self::cell`] and reject
    /// out-of-height targets.
    fn read_cell(&self, position: (i32, i32, i32)) -> Result<BlockData, String> {
        if !(0..128).contains(&position.1) {
            let (chunk_x, _) = split_block_coord(position.0);
            let (chunk_z, _) = split_block_coord(position.2);
            if !self.loaded_chunk(chunk_x, chunk_z) {
                return Err(format!("tick world read unloaded cell {position:?}"));
            }
            return Ok(BlockData::default());
        }
        self.cell(position)
    }

    fn set_cell(&mut self, position: (i32, i32, i32), value: BlockData) -> Result<bool, String> {
        match self
            .scene
            .apply_block_states(&[(position, value)])
            .map_err(|error| error.to_string())?
        {
            Some(_) => {
                self.changed.insert(position);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn set_block_id(&mut self, position: (i32, i32, i32), id: u8) -> Result<bool, String> {
        let mut value = self.cell(position)?;
        value.id = id;
        value.metadata = 0;
        self.set_cell(position, value)
    }

    fn set_meta(&mut self, position: (i32, i32, i32), metadata: u8) -> Result<(), String> {
        let mut value = self.cell(position)?;
        if value.metadata == metadata {
            return Ok(());
        }
        value.metadata = metadata;
        self.set_cell(position, value)?;
        Ok(())
    }

    fn light_at(&self, position: (i32, i32, i32)) -> Result<u8, String> {
        let block = self.read_cell(position)?;
        Ok(block
            .block_light
            .max(block.sky_light.saturating_sub(self.sky_subtraction)))
    }

    fn loaded_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        let (Some(x), Some(z)) = (chunk_x.checked_mul(16), chunk_z.checked_mul(16)) else {
            return false;
        };
        matches!(self.scene.block(x, 64, z), Ok(Some(_)))
    }

    fn solid_id(&self, id: u8) -> bool {
        if id == 0 {
            return false;
        }
        let mut seen = false;
        for mapping in self.mappings.iter().filter(|mapping| mapping.key.id == id) {
            seen = true;
            if mapping.opaque {
                return true;
            }
        }
        if seen {
            false
        } else {
            beta_core::light::opacity_level(id) > 0
        }
    }
}

impl beta_core::grass_tick::GrassWorld for ViewerTickWorld<'_> {
    type Error = String;

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.id)
    }

    fn light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.light_at((x, y, z))
    }

    fn opacity(&self, block: u8) -> u8 {
        beta_core::light::opacity_level(block)
    }
}

impl beta_core::random_block_runtime::RandomBlockWorld for ViewerTickWorld<'_> {
    fn farmland_environment(
        &self,
        (x, y, z): (i32, i32, i32),
    ) -> Result<beta_core::farmland_tick::FarmlandEnvironment, Self::Error> {
        let center = self.cell((x, y, z))?;
        let mut water_nearby = false;
        for dx in -4_i32..=4 {
            for dz in -4_i32..=4 {
                for py in [y, y + 1] {
                    let (Some(px), Some(pz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                        return Err("farmland water scan overflow".to_string());
                    };
                    if matches!(self.read_cell((px, py, pz))?.id, 8 | 9) {
                        water_nearby = true;
                    }
                }
            }
        }
        let above_y = y.checked_add(1).ok_or("farmland above overflow")?;
        Ok(beta_core::farmland_tick::FarmlandEnvironment {
            moisture: center.metadata,
            water_nearby,
            // The viewer has no weather runtime; rain is supplied as
            // absent rather than guessed from climate sampling.
            rain_above: false,
            wheat_above: self.read_cell((x, above_y, z))?.id == 59,
        })
    }

    fn column_height(&self, position: (i32, i32, i32), block: u8) -> Result<usize, Self::Error> {
        let mut height = 0;
        let mut y = position.1;
        while y >= 0 {
            if self.cell((position.0, y, position.2))?.id != block {
                break;
            }
            height += 1;
            y -= 1;
        }
        Ok(height)
    }

    fn metadata(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        Ok(self.read_cell(position)?.metadata)
    }

    fn set_metadata(&mut self, position: (i32, i32, i32), metadata: u8) -> Result<(), Self::Error> {
        self.set_meta(position, metadata)
    }

    fn set_block(&mut self, position: (i32, i32, i32), block: u8) -> Result<bool, Self::Error> {
        self.set_block_id(position, block)
    }

    fn remote(&self) -> bool {
        false
    }

    fn light_above(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        let above_y = position.1.checked_add(1).ok_or("light above overflow")?;
        self.light_at((position.0, above_y, position.2))
    }

    fn neighborhood_loaded(
        &self,
        position: (i32, i32, i32),
        radius: i32,
    ) -> Result<bool, Self::Error> {
        Ok(scene_area_loaded(self.scene, position, radius))
    }

    fn generate_tree(&mut self, _position: (i32, i32, i32)) -> Result<(), Self::Error> {
        // Bounded viewer limitation: no tree generator is wired into the
        // tick pass. The sapling's growth-stage metadata write (handled
        // by the dispatch before this call) still applies.
        self.trees_requested += 1;
        Ok(())
    }

    fn remove_leaves(&mut self, position: (i32, i32, i32)) -> Result<(), Self::Error> {
        self.set_block_id(position, 0)?;
        Ok(())
    }

    fn crop_environment(
        &self,
        (x, y, z): (i32, i32, i32),
    ) -> Result<beta_core::crop_growth::CropEnvironment, Self::Error> {
        let mut soil = [None; 9];
        let mut neighbors = [false; 9];
        for dx in -1_i32..=1 {
            for dz in -1_i32..=1 {
                let (Some(px), Some(pz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                    return Err("crop neighbourhood overflow".to_string());
                };
                let ground = self.read_cell((px, y - 1, pz))?;
                let crop = self.read_cell((px, y, pz))?;
                let index = ((dx + 1) * 3 + dz + 1) as usize;
                if ground.id == 60 {
                    soil[index] = Some(ground.metadata);
                }
                neighbors[index] = crop.id == 59;
            }
        }
        Ok(beta_core::crop_growth::CropEnvironment {
            soil,
            neighbors,
            light_at_crop: self.light_at((x, y, z))?,
            // Same bounded policy as the former crop adapter: no sky
            // raycast, survival rests on the light test alone.
            sees_sky: false,
            light_above: self.light_at((x, y + 1, z))?,
        })
    }

    fn crop_age(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        self.metadata(position)
    }

    fn remove_crop(&mut self, position: (i32, i32, i32)) -> Result<(), Self::Error> {
        self.set_block_id(position, 0)?;
        Ok(())
    }

    fn set_age(&mut self, position: (i32, i32, i32), age: u8) -> Result<(), Self::Error> {
        self.set_meta(position, age)
    }

    fn block_is_normal_cube(&self, position: (i32, i32, i32)) -> Result<bool, Self::Error> {
        let block = self.read_cell(position)?;
        if block.id == 0 {
            return Ok(false);
        }
        if let Some(mapping) = self
            .mappings
            .iter()
            .find(|mapping| mapping.key.id == block.id && mapping.key.metadata == block.metadata)
        {
            return Ok(mapping.full_cube);
        }
        // Fallback only for states with no verified mapping at all.
        Ok(beta_core::light::opacity_level(block.id) == 255)
    }

    fn fire_is_raining(&self) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn fire_can_lightning_strike_at(
        &self,
        _position: (i32, i32, i32),
    ) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn fire_schedule(
        &mut self,
        position: (i32, i32, i32),
        id: u8,
        delay: i32,
    ) -> Result<(), Self::Error> {
        self.pending.push(tick_runtime::ScheduleRequest {
            position,
            id,
            delay,
        });
        Ok(())
    }

    fn prime_tnt(&mut self, _position: (i32, i32, i32)) -> Result<(), Self::Error> {
        // Bounded viewer limitation: fire spread into TNT is counted but
        // no primed-TNT entity exists in this runtime.
        self.tnt_primed += 1;
        Ok(())
    }

    fn mushroom_saved_light(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        self.light_at(position)
    }
}

impl beta_core::random_tick::RandomTickWorld for ViewerTickWorld<'_> {
    type Error = String;

    fn chunk_state(&self, chunk_x: i32, chunk_z: i32) -> beta_core::random_tick::ChunkState {
        if self.loaded_chunk(chunk_x, chunk_z) {
            beta_core::random_tick::ChunkState::Loaded
        } else {
            beta_core::random_tick::ChunkState::Unloaded
        }
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.id)
    }

    fn metadata(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.metadata)
    }

    fn saved_light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.light_at((x, y, z))
    }

    fn light_value(
        &self,
        kind: beta_core::random_tick::LightKind,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<u8, Self::Error> {
        let block = self.read_cell((x, y, z))?;
        Ok(match kind {
            beta_core::random_tick::LightKind::Sky => {
                block.sky_light.saturating_sub(self.sky_subtraction)
            }
            beta_core::random_tick::LightKind::Block => block.block_light,
        })
    }

    fn chunk_light(
        &self,
        kind: beta_core::random_tick::LightKind,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<u8, Self::Error> {
        let block = self.read_cell((x, y, z))?;
        Ok(match kind {
            beta_core::random_tick::LightKind::Sky => block.sky_light,
            beta_core::random_tick::LightKind::Block => block.block_light,
        })
    }

    fn height(&self, x: i32, z: i32) -> Result<i32, Self::Error> {
        for y in (0..128).rev() {
            if beta_core::light::opacity_level(self.cell((x, y, z))?.id) > 0 {
                return Ok(y + 1);
            }
        }
        Ok(0)
    }

    fn biome_can_snow(&self, _x: i32, _z: i32) -> Result<bool, Self::Error> {
        // Bounded viewer limitation: the rain/snow branch never places
        // snow or ice in the disposable scene.
        Ok(false)
    }

    fn is_raining(&self) -> bool {
        false
    }

    fn is_thundering(&self) -> bool {
        false
    }

    fn can_lightning_strike_at(&self, _x: i32, _y: i32, _z: i32) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn nearest_player(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
    ) -> Result<Option<beta_core::random_tick::Player>, Self::Error> {
        let player = beta_core::random_tick::Player {
            position: self.player_position,
        };
        Ok((player.distance([x, y, z]) <= radius).then_some(player))
    }

    fn play_sound(
        &mut self,
        _x: f64,
        _y: f64,
        _z: f64,
        _sound: &str,
        _volume: f32,
        _pitch: f32,
    ) -> Result<(), Self::Error> {
        self.sounds_played += 1;
        Ok(())
    }

    fn snow_can_place_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error> {
        if self.cell((x, y, z))?.id != 0 {
            return Ok(false);
        }
        let below_y = y.checked_sub(1).ok_or("snow below overflow")?;
        Ok(beta_core::light::opacity_level(self.read_cell((x, below_y, z))?.id) > 0)
    }

    fn is_solid_block(&self, id: u8) -> bool {
        self.solid_id(id)
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), Self::Error> {
        self.set_block_id((x, y, z), id)?;
        Ok(())
    }

    fn spawn_lightning(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), Self::Error> {
        self.lightning_spawned += 1;
        Ok(())
    }

    fn is_random_tickable(&self, id: u8) -> bool {
        beta_core::random_block_runtime::is_native_random_tickable(id)
    }

    fn has_random_tick_callback(&self, id: u8) -> bool {
        !matches!(
            beta_core::random_block_runtime::route(id),
            beta_core::random_block_runtime::Route::Unsupported(_)
        )
    }

    fn dispatch_random_tick(
        &mut self,
        _id: u8,
        x: i32,
        y: i32,
        z: i32,
        _selection: usize,
        rng: &mut beta_core::java_random::JavaRandom,
    ) -> Result<(), Self::Error> {
        match beta_core::random_block_runtime::tick_selected(self, (x, y, z), rng)? {
            beta_core::random_block_runtime::Dispatch::Fluid(_) => {
                self.fluid_selections += 1;
            }
            beta_core::random_block_runtime::Dispatch::Unsupported(_) => {
                self.unsupported_selections += 1;
            }
            beta_core::random_block_runtime::Dispatch::Handled
            | beta_core::random_block_runtime::Dispatch::IncompleteNeighborhood => {}
        }
        Ok(())
    }
}

impl tick_runtime::TickWorld for ViewerTickWorld<'_> {
    fn area_loaded(&self, position: (i32, i32, i32), radius: i32) -> bool {
        scene_area_loaded(self.scene, position, radius)
    }

    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.loaded_chunk(chunk_x, chunk_z)
    }

    fn queue_schedule(&mut self, request: tick_runtime::ScheduleRequest) {
        self.pending.push(request);
    }

    fn take_pending_schedules(&mut self) -> Vec<tick_runtime::ScheduleRequest> {
        std::mem::take(&mut self.pending)
    }

    fn colliders_in(
        &self,
        area: beta_core::geometry::Aabb,
    ) -> Result<Vec<beta_core::geometry::Aabb>, String> {
        self.colliders
            .colliders_in(area)
            .map_err(|error| error.to_string())
    }
}
