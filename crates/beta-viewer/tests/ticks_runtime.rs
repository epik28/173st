//! TICKS-001-A03 focused viewer-runtime tests over a synthetic in-memory
//! world. These exercise the accepted core queue/random models through
//! the viewer adapter; they are component tests, not a native-parity
//! claim (that evidence lives in the TICKS-001 C01/C02 fixtures).

#[path = "../src/grass_runtime.rs"]
mod grass_runtime;
#[path = "../src/tick_runtime.rs"]
mod tick_runtime;

use beta_core::geometry::Aabb;
use beta_core::grass_tick::GrassWorld;
use beta_core::java_random::JavaRandom;
use beta_core::random_block_runtime::{Dispatch, RandomBlockWorld};
use beta_core::random_tick::{ChunkState, LightKind, Player, RandomTickWorld};
use beta_core::sand_fall;
use beta_core::tick_queue::ScheduleOutcome;
use std::collections::{BTreeMap, BTreeSet};
use tick_runtime::{Position, RandomReport, ScheduleRequest, TickRuntime, TickWorld};

#[derive(Clone, Copy, Debug, Default)]
struct Cell {
    id: u8,
    metadata: u8,
    sky_light: u8,
    block_light: u8,
}

#[derive(Default)]
struct TestWorld {
    cells: BTreeMap<Position, Cell>,
    loaded: BTreeSet<(i32, i32)>,
    pending: Vec<ScheduleRequest>,
    events: Vec<String>,
    dispatches: Vec<(u8, Dispatch)>,
    trees: usize,
    tnt: usize,
    fail_dispatch_id: Option<u8>,
}

impl TestWorld {
    fn load_rect(&mut self, x0: i32, x1: i32, z0: i32, z1: i32) {
        for cx in x0..=x1 {
            for cz in z0..=z1 {
                self.loaded.insert((cx, cz));
            }
        }
    }

    fn set(&mut self, position: Position, id: u8) {
        self.cells.insert(
            position,
            Cell {
                id,
                metadata: 0,
                sky_light: 15,
                block_light: 0,
            },
        );
    }

    fn set_dark(&mut self, position: Position, id: u8) {
        self.cells.insert(
            position,
            Cell {
                id,
                metadata: 0,
                sky_light: 0,
                block_light: 0,
            },
        );
    }

    fn cell(&self, position: Position) -> Cell {
        self.cells.get(&position).copied().unwrap_or_default()
    }

    fn id_at(&self, position: Position) -> u8 {
        self.cell(position).id
    }

    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.loaded.contains(&(chunk_x, chunk_z))
    }

    fn area_loaded(&self, (x, y, z): Position, radius: i32) -> bool {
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
        let (cx0, _) = beta_core::chunk::split_block_coord(x0);
        let (cx1, _) = beta_core::chunk::split_block_coord(x1);
        let (cz0, _) = beta_core::chunk::split_block_coord(z0);
        let (cz1, _) = beta_core::chunk::split_block_coord(z1);
        (cx0..=cx1).all(|cx| (cz0..=cz1).all(|cz| self.chunk_loaded(cx, cz)))
    }

    fn set_block_inner(&mut self, position: Position, id: u8) -> Result<bool, String> {
        let (cx, _) = beta_core::chunk::split_block_coord(position.0);
        let (cz, _) = beta_core::chunk::split_block_coord(position.2);
        if !self.chunk_loaded(cx, cz) || !(0..128).contains(&position.1) {
            return Err(format!("set in unloaded cell {position:?}"));
        }
        let current = self.cell(position);
        if current.id == id && current.metadata == 0 {
            return Ok(false);
        }
        self.cells.insert(
            position,
            Cell {
                id,
                metadata: 0,
                sky_light: current.sky_light,
                block_light: current.block_light,
            },
        );
        self.events.push(format!("set:{id}@{position:?}"));
        Ok(true)
    }

    fn unload_origin(&mut self) {
        self.loaded.remove(&(0, 0));
    }

    fn light(&self, position: Position) -> Result<u8, String> {
        let (cx, _) = beta_core::chunk::split_block_coord(position.0);
        let (cz, _) = beta_core::chunk::split_block_coord(position.2);
        if !self.chunk_loaded(cx, cz) {
            return Err(format!("light in unloaded cell {position:?}"));
        }
        if !(0..128).contains(&position.1) {
            return Ok(0);
        }
        let cell = self.cell(position);
        Ok(cell.block_light.max(cell.sky_light))
    }
}

impl GrassWorld for TestWorld {
    type Error = String;
    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        let (cx, _) = beta_core::chunk::split_block_coord(x);
        let (cz, _) = beta_core::chunk::split_block_coord(z);
        if !self.chunk_loaded(cx, cz) {
            return Err(format!("read unloaded cell ({x},{y},{z})"));
        }
        if !(0..128).contains(&y) {
            return Ok(0);
        }
        Ok(self.cell((x, y, z)).id)
    }
    fn light(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        self.light((x, y, z))
    }
    fn opacity(&self, block: u8) -> u8 {
        beta_core::light::opacity_level(block)
    }
}

impl RandomBlockWorld for TestWorld {
    fn farmland_environment(
        &self,
        (x, y, z): Position,
    ) -> Result<beta_core::farmland_tick::FarmlandEnvironment, String> {
        let mut water_nearby = false;
        for dx in -4_i32..=4 {
            for dz in -4_i32..=4 {
                for py in [y, y + 1] {
                    let px = x + dx;
                    let pz = z + dz;
                    // Propagate unavailability rather than guessing air.
                    let id = <Self as GrassWorld>::block(self, px, py, pz)?;
                    if matches!(id, 8 | 9) {
                        water_nearby = true;
                    }
                }
            }
        }
        Ok(beta_core::farmland_tick::FarmlandEnvironment {
            moisture: self.cell((x, y, z)).metadata,
            water_nearby,
            rain_above: false,
            wheat_above: self.id_at((x, y + 1, z)) == 59,
        })
    }
    fn column_height(&self, position: Position, block: u8) -> Result<usize, String> {
        let mut height = 0;
        let mut y = position.1;
        while y >= 0 {
            if <Self as GrassWorld>::block(self, position.0, y, position.2)? != block {
                break;
            }
            height += 1;
            y -= 1;
        }
        Ok(height)
    }
    fn metadata(&self, position: Position) -> Result<u8, String> {
        Ok(self.cell(position).metadata)
    }
    fn set_metadata(&mut self, position: Position, metadata: u8) -> Result<(), String> {
        let mut cell = self.cell(position);
        cell.metadata = metadata;
        self.cells.insert(position, cell);
        Ok(())
    }
    fn set_block(&mut self, position: Position, block: u8) -> Result<bool, String> {
        self.set_block_inner(position, block)
    }
    fn remote(&self) -> bool {
        false
    }
    fn light_above(&self, position: Position) -> Result<u8, String> {
        self.light((position.0, position.1 + 1, position.2))
    }
    fn neighborhood_loaded(&self, position: Position, radius: i32) -> Result<bool, String> {
        Ok(self.area_loaded(position, radius))
    }
    fn generate_tree(&mut self, position: Position) -> Result<(), String> {
        self.trees += 1;
        self.events.push(format!("tree@{position:?}"));
        Ok(())
    }
    fn remove_leaves(&mut self, position: Position) -> Result<(), String> {
        self.set_block_inner(position, 0)?;
        Ok(())
    }
    fn crop_environment(
        &self,
        (x, y, z): Position,
    ) -> Result<beta_core::crop_growth::CropEnvironment, String> {
        let mut soil = [None; 9];
        let mut neighbors = [false; 9];
        for dx in -1_i32..=1 {
            for dz in -1_i32..=1 {
                let px = x + dx;
                let pz = z + dz;
                let ground = <Self as GrassWorld>::block(self, px, y - 1, pz)?;
                let _ = ground;
                let ground_cell = self.cell((px, y - 1, pz));
                let index = ((dx + 1) * 3 + dz + 1) as usize;
                if ground_cell.id == 60 {
                    soil[index] = Some(ground_cell.metadata);
                }
                neighbors[index] = self.id_at((px, y, pz)) == 59;
            }
        }
        Ok(beta_core::crop_growth::CropEnvironment {
            soil,
            neighbors,
            light_at_crop: self.light((x, y, z))?,
            sees_sky: false,
            light_above: self.light((x, y + 1, z))?,
        })
    }
    fn crop_age(&self, position: Position) -> Result<u8, String> {
        Ok(self.cell(position).metadata)
    }
    fn remove_crop(&mut self, position: Position) -> Result<(), String> {
        self.set_block_inner(position, 0)?;
        Ok(())
    }
    fn set_age(&mut self, position: Position, age: u8) -> Result<(), String> {
        self.set_metadata(position, age)
    }
    fn block_is_normal_cube(&self, position: Position) -> Result<bool, String> {
        Ok(matches!(
            self.id_at(position),
            1 | 2 | 3 | 4 | 5 | 7 | 17 | 20 | 49
        ))
    }
    fn fire_is_raining(&self) -> Result<bool, String> {
        Ok(false)
    }
    fn fire_can_lightning_strike_at(&self, _position: Position) -> Result<bool, String> {
        Ok(false)
    }
    fn fire_schedule(&mut self, position: Position, id: u8, delay: i32) -> Result<(), String> {
        self.pending.push(ScheduleRequest {
            position,
            id,
            delay,
        });
        self.events.push(format!("schedule:{id}@{position:?}"));
        Ok(())
    }
    fn prime_tnt(&mut self, position: Position) -> Result<(), String> {
        self.tnt += 1;
        self.events.push(format!("tnt@{position:?}"));
        Ok(())
    }
    fn mushroom_saved_light(&self, position: Position) -> Result<u8, String> {
        self.light(position)
    }
}

impl RandomTickWorld for TestWorld {
    type Error = String;
    fn chunk_state(&self, cx: i32, cz: i32) -> ChunkState {
        if self.chunk_loaded(cx, cz) {
            ChunkState::Loaded
        } else {
            ChunkState::Unloaded
        }
    }
    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        <Self as GrassWorld>::block(self, x, y, z)
    }
    fn metadata(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        Ok(self.cell((x, y, z)).metadata)
    }
    fn saved_light(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        self.light((x, y, z))
    }
    fn light_value(&self, kind: LightKind, x: i32, y: i32, z: i32) -> Result<u8, String> {
        let cell = self.cell((x, y, z));
        Ok(match kind {
            LightKind::Sky => cell.sky_light,
            LightKind::Block => cell.block_light,
        })
    }
    fn chunk_light(&self, kind: LightKind, x: i32, y: i32, z: i32) -> Result<u8, String> {
        self.light_value(kind, x, y, z)
    }
    fn height(&self, x: i32, z: i32) -> Result<i32, String> {
        let (cx, _) = beta_core::chunk::split_block_coord(x);
        let (cz, _) = beta_core::chunk::split_block_coord(z);
        if !self.chunk_loaded(cx, cz) {
            return Err("height in unloaded chunk".to_string());
        }
        for y in (0..128).rev() {
            if self.id_at((x, y, z)) != 0 {
                return Ok(y + 1);
            }
        }
        Ok(0)
    }
    fn biome_can_snow(&self, _x: i32, _z: i32) -> Result<bool, String> {
        Ok(false)
    }
    fn is_raining(&self) -> bool {
        false
    }
    fn is_thundering(&self) -> bool {
        false
    }
    fn can_lightning_strike_at(&self, _x: i32, _y: i32, _z: i32) -> Result<bool, String> {
        Ok(false)
    }
    fn nearest_player(&self, _x: f64, _y: f64, _z: f64, _r: f64) -> Result<Option<Player>, String> {
        Ok(None)
    }
    fn play_sound(
        &mut self,
        _x: f64,
        _y: f64,
        _z: f64,
        _s: &str,
        _v: f32,
        _p: f32,
    ) -> Result<(), String> {
        self.events.push("sound".to_string());
        Ok(())
    }
    fn snow_can_place_at(&self, x: i32, y: i32, z: i32) -> Result<bool, String> {
        Ok(self.id_at((x, y, z)) == 0)
    }
    fn is_solid_block(&self, id: u8) -> bool {
        id != 0 && beta_core::light::opacity_level(id) > 0
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
        self.set_block_inner((x, y, z), id)?;
        Ok(())
    }
    fn spawn_lightning(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), String> {
        self.events.push("lightning".to_string());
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
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        _selection: usize,
        rng: &mut JavaRandom,
    ) -> Result<(), String> {
        self.events.push(format!("dispatch:{id}@({x},{y},{z})"));
        if self.fail_dispatch_id == Some(id) {
            return Err("injected dispatch failure".to_string());
        }
        let result = beta_core::random_block_runtime::tick_selected(self, (x, y, z), rng)?;
        self.dispatches.push((id, result));
        Ok(())
    }
}

impl TickWorld for TestWorld {
    fn area_loaded(&self, position: Position, radius: i32) -> bool {
        self.area_loaded(position, radius)
    }
    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.chunk_loaded(chunk_x, chunk_z)
    }
    fn queue_schedule(&mut self, request: ScheduleRequest) {
        self.pending.push(request);
    }
    fn take_pending_schedules(&mut self) -> Vec<ScheduleRequest> {
        std::mem::take(&mut self.pending)
    }
    fn colliders_in(&self, area: Aabb) -> Result<Vec<Aabb>, String> {
        let mut result = Vec::new();
        let x0 = area.min[0].floor() as i32;
        let x1 = area.max[0].ceil() as i32;
        let y0 = area.min[1].floor() as i32;
        let y1 = area.max[1].ceil() as i32;
        let z0 = area.min[2].floor() as i32;
        let z1 = area.max[2].ceil() as i32;
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    if self.id_at((x, y, z)) == 1 {
                        result.push(Aabb::new(
                            [f64::from(x), f64::from(y), f64::from(z)],
                            [f64::from(x) + 1.0, f64::from(y) + 1.0, f64::from(z) + 1.0],
                        ));
                    }
                }
            }
        }
        Ok(result)
    }
}

/// Sand column helper: stone floor, air below the source.
fn sand_column(world: &mut TestWorld, x: i32, z: i32) {
    world.set((x, 62, z), 1);
    world.set((x, 64, z), 12);
}

#[test]
fn scheduled_pump_runs_before_random_pass() {
    let mut world = TestWorld::default();
    world.load_rect(-2, 2, -2, 2);
    // Fire block scheduled due now (pump), grass everywhere (random).
    world.set((0, 63, 0), 1);
    world.set((0, 64, 0), 51);
    for x in 0..16 {
        for z in 0..16 {
            for y in 1..128 {
                if (x, y, z) != (0, 64, 0) {
                    world.set((x, y, z), 2);
                }
            }
        }
    }
    let mut runtime = TickRuntime::new(7);
    assert_eq!(
        runtime.schedule_with_world(&world, (0, 64, 0), 51, 0),
        Ok(ScheduleOutcome::Queued)
    );
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.pump_processed, 1);
    let schedule_at = world
        .events
        .iter()
        .position(|event| event.starts_with("schedule:51"))
        .expect("pump fire callback must schedule itself");
    let dispatch_at = world
        .events
        .iter()
        .position(|event| event.starts_with("dispatch:"))
        .expect("random pass must dispatch");
    assert!(
        schedule_at < dispatch_at,
        "pump events must precede random events: schedule@{schedule_at} dispatch@{dispatch_at} events={:?}",
        &world.events[..dispatch_at.min(8)]
    );
    assert!(matches!(
        report.random,
        RandomReport::Completed {
            chunks: 1,
            selections: 80,
            ..
        }
    ));
}

#[test]
fn due_batches_follow_due_then_sequence_and_time_gate() {
    let mut world = TestWorld::default();
    // ±32 fully loaded so scheduled sand spawns falling entities.
    world.load_rect(-3, 3, -3, 3);
    for x in [0, 1, 2] {
        sand_column(&mut world, x, 0);
    }
    let mut runtime = TickRuntime::new(1);
    runtime
        .schedule_with_world(&world, (0, 64, 0), 12, 5)
        .unwrap();
    runtime
        .schedule_with_world(&world, (1, 64, 0), 12, 0)
        .unwrap();
    runtime
        .schedule_with_world(&world, (2, 64, 0), 12, 5)
        .unwrap();

    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.pump_processed, 1, "only the due-now entry runs");
    assert_eq!(report.falling_spawned, 1);
    for _ in 0..4 {
        let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
        assert_eq!(report.pump_processed, 0, "time gate holds until due");
    }
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.pump_processed, 2);
    assert_eq!(report.falling_spawned, 2);
    let xs: Vec<f64> = runtime
        .falling_entities()
        .entities()
        .iter()
        .map(|entity| entity.position[0])
        .filter(|x| *x != 1.5)
        .collect();
    assert_eq!(xs, vec![0.5, 2.5], "equal due keeps sequence order");
}

#[test]
fn pump_limit_is_1000_per_tick() {
    let mut world = TestWorld::default();
    world.load_rect(-1, 63, -3, 3);
    for x in 0..1001 {
        world.set((x, 62, 0), 1);
        world.set((x, 64, 0), 12);
    }
    let mut runtime = TickRuntime::new(3);
    for x in 0..1001 {
        runtime
            .schedule_with_world(&world, (x, 64, 0), 12, 0)
            .unwrap();
    }
    assert_eq!(runtime.pending_scheduled(), 1001);
    let first = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(first.pump_processed, 1000);
    assert!(first.pump_remaining);
    assert_eq!(first.falling_spawned, 64);
    assert!(runtime.falling_entities().len() <= 64);
    let second = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(second.pump_processed, 1);
    assert!(!second.pump_remaining);
}

#[test]
fn unloaded_schedule_is_refused_and_unloaded_pump_entry_is_dropped() {
    let mut world = TestWorld::default();
    world.load_rect(-1, 0, -1, 0);
    sand_column(&mut world, 0, 0);
    let mut runtime = TickRuntime::new(5);
    assert_eq!(
        runtime.schedule_with_world(&world, (100, 64, 0), 12, 3),
        Ok(ScheduleOutcome::Unloaded)
    );
    assert_eq!(runtime.pending_scheduled(), 0);
    assert_eq!(
        runtime.queue().next_sequence(),
        1,
        "sequence still consumed"
    );

    runtime
        .schedule_with_world(&world, (0, 64, 0), 12, 0)
        .unwrap();
    // Unload the chunk between scheduling and pumping: the entry is
    // removed without a callback, exactly like native fd.a.
    world.unload_origin();
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.pump_processed, 1);
    assert_eq!(report.falling_spawned, 0);
    assert_eq!(runtime.pending_scheduled(), 0);
}

#[test]
fn random_pass_skips_whole_when_active_set_not_fully_loaded() {
    let mut world = TestWorld::default();
    world.load_rect(-3, 3, -3, 3);
    sand_column(&mut world, 0, 0);
    let mut runtime = TickRuntime::new(11);
    runtime
        .schedule_with_world(&world, (0, 64, 0), 12, 0)
        .unwrap();
    let state_before = *runtime.random_state();
    // (4, 0) is outside the loaded rectangle (-3..=3).
    let report = runtime.tick(&mut world, &[(0, 0), (4, 0)]).unwrap();
    assert_eq!(
        report.random,
        RandomReport::SkippedUnloaded {
            chunk_x: 4,
            chunk_z: 0
        }
    );
    assert_eq!(*runtime.random_state(), state_before, "no RNG advance");
    assert_eq!(runtime.skipped_random_passes(), 1);
    assert_eq!(runtime.world_time(), 1, "pump tick still advanced time");
    assert_eq!(report.falling_spawned, 1, "pump still ran");
}

#[test]
fn falling_spawn_is_bounded_at_64_with_counted_refusals() {
    let mut world = TestWorld::default();
    world.load_rect(-3, 10, -3, 3);
    let mut runtime = TickRuntime::new(13);
    for x in 0..70 {
        sand_column(&mut world, x, 0);
        runtime
            .schedule_with_world(&world, (x, 64, 0), 12, 0)
            .unwrap();
    }
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.falling_spawned, 64);
    assert_eq!(report.falling_refused_capacity, 6);
    assert_eq!(runtime.falling_entities().len(), 64);
}

#[test]
fn instant_fall_when_radius32_not_loaded_schedules_block_above() {
    let mut world = TestWorld::default();
    // Only the ±8 neighbourhood is loaded, not ±32.
    world.load_rect(-1, 0, -1, 0);
    world.set((0, 62, 0), 1);
    world.set((0, 64, 0), 12);
    world.set((0, 65, 0), 12);
    let mut runtime = TickRuntime::new(17);
    runtime
        .schedule_with_world(&world, (0, 64, 0), 12, 0)
        .unwrap();
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert_eq!(report.falling_spawned, 0);
    assert_eq!(world.id_at((0, 64, 0)), 0);
    assert_eq!(world.id_at((0, 63, 0)), 12);
    let entries: Vec<_> = runtime.queue().entries().copied().collect();
    assert_eq!(entries.len(), 1, "block above was rescheduled");
    assert_eq!(
        (entries[0].x, entries[0].y, entries[0].z, entries[0].id),
        (0, 65, 0, 12)
    );
    assert_eq!(
        entries[0].due,
        i64::from(sand_fall::native_schedule_delay()),
        "due is schedule tick + native delay 3"
    );
}

#[test]
fn falling_entity_lands_places_block_and_is_removed() {
    let mut world = TestWorld::default();
    world.load_rect(-3, 3, -3, 3);
    for x in -1..=1 {
        for z in -1..=1 {
            world.set((x, 62, z), 1);
        }
    }
    world.set((0, 64, 0), 12);
    let mut runtime = TickRuntime::new(19);
    runtime
        .schedule_with_world(&world, (0, 64, 0), 12, 0)
        .unwrap();
    for _ in 0..40 {
        runtime.tick(&mut world, &[(0, 0)]).unwrap();
        if runtime.falling_entities().is_empty() {
            break;
        }
    }
    assert!(runtime.falling_entities().is_empty());
    assert_eq!(world.id_at((0, 63, 0)), 12, "landed block placed");
    assert_eq!(world.id_at((0, 64, 0)), 0, "source removed");
}

#[test]
fn fire_dispatches_through_registry_and_reschedules_itself() {
    let mut world = TestWorld::default();
    world.load_rect(-1, 1, -1, 1);
    for x in 0..16 {
        for z in 0..16 {
            world.set((x, 59, z), 1);
            for y in 60..=70 {
                world.set((x, y, z), 51);
            }
        }
    }
    let mut runtime = TickRuntime::new(23);
    let report = runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert!(matches!(report.random, RandomReport::Completed { .. }));
    assert!(
        world
            .dispatches
            .iter()
            .any(|(id, result)| *id == 51 && *result == Dispatch::Handled),
        "fire must dispatch as Handled, dispatches={:?}",
        world.dispatches.iter().take(4).collect::<Vec<_>>()
    );
    assert!(
        runtime
            .queue()
            .entries()
            .any(|tick| tick.id == 51 && tick.due == 40),
        "fire reschedules itself with native delay 40"
    );
}

#[test]
fn mushroom_dispatches_through_registry() {
    let mut world = TestWorld::default();
    world.load_rect(-1, 1, -1, 1);
    for x in 0..16 {
        for z in 0..16 {
            world.set_dark((x, 0, z), 1);
            for y in 1..128 {
                world.set_dark((x, y, z), 39);
            }
        }
    }
    let mut runtime = TickRuntime::new(29);
    runtime.tick(&mut world, &[(0, 0)]).unwrap();
    assert!(
        world
            .dispatches
            .iter()
            .any(|(id, result)| *id == 39 && *result == Dispatch::Handled),
        "mushroom must dispatch as Handled"
    );
}

#[test]
fn world_failure_is_atomic_for_the_runtime() {
    let mut world = TestWorld::default();
    world.load_rect(-1, 1, -1, 1);
    for x in 0..16 {
        for z in 0..16 {
            for y in 1..128 {
                world.set((x, y, z), 2);
            }
        }
    }
    world.fail_dispatch_id = Some(2);
    let mut runtime = TickRuntime::new(31);
    let before = runtime.clone();
    let error = runtime.tick(&mut world, &[(0, 0)]).unwrap_err();
    assert!(error.to_string().contains("injected"), "{error}");
    assert_eq!(runtime, before, "time/queue/random/falling unchanged");
    assert_eq!(runtime.world_time(), 0);
}
