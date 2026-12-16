//! Bounded viewer-side mob runtime for the four ENTITIES-002 mobs.
//!
//! Exactly one synthetic mob of each in-scope type is placed near the player
//! start, then gravity/floor collision runs at 20 Hz and feeds the accepted
//! ENTITIES-001 decision models. Decisions are counted and logged only: this
//! module never damages the player, kills mobs or drops items, and it never
//! spawns naturally. It is a bounded gameplay slice, not native movement or AI
//! parity.

use beta_core::{
    block::BlockScene,
    chunk::BlockData,
    entities::{mob, registry::MobKind, v2},
    entities_combat::mob_attack_damage,
    geometry::Aabb,
    motion::{self, MotionState},
};
use beta_view::Scene;

/// Native living-entity gravity per tick.
pub const GRAVITY: f64 = 0.08;
/// Drag applied to vertical motion after each move.
pub const DRAG: f64 = 0.98;
/// Bounded horizontal speed per tick. Not native speed parity.
pub const HORIZONTAL_SPEED: f64 = 0.02;
/// Native monster target radius (follow range 16).
pub const MONSTER_TARGET_RADIUS: f64 = 16.0;
/// Native melee range gate (`< 2.0`).
pub const ATTACK_RANGE: f32 = 2.0;
/// Cooldown set after one accepted attack decision.
pub const ATTACK_COOLDOWN: i32 = 20;
/// Passive wander interval in ticks.
pub const WANDER_INTERVAL: i32 = 40;
/// Deterministic block offsets around the anchor, one per [`MobKind::ALL`].
pub const SPAWN_OFFSETS: [(i32, i32); 4] = [(2, 0), (-2, 0), (0, 2), (0, -2)];
/// Deterministic block offsets for [`MobKind::V2_CORPUS`], same order.
pub const V2_SPAWN_OFFSETS: [(i32, i32); 4] = [(4, 0), (-4, 0), (0, 4), (0, -4)];
/// Brightness of the frozen ENTITIES-004 synthetic world (always 0.0).
const V2_BRIGHTNESS: f32 = 0.0;
/// Far control distance of the frozen Skeleton arrow row.
const V2_FAR_ARROW_DISTANCE: f32 = 12.0;

/// Width and height from the native entity constructors.
///
/// Creeper/Zombie keep the default 0.6x1.8 `sn` box; Pig is 0.9x0.9 and Sheep
/// 0.9x1.3 (`wh`/`dl` call `b(FF)`). The ENTITIES-004 types take the size from
/// the accepted C01 registry profile (`v2_profile`); if that profile were ever
/// missing, the explicit fallback is the native default `sn` box.
#[must_use]
pub fn mob_size(kind: MobKind) -> (f32, f32) {
    match kind {
        MobKind::Creeper | MobKind::Zombie => (0.6, 1.8),
        MobKind::Pig => (0.9, 0.9),
        MobKind::Sheep => (0.9, 1.3),
        MobKind::Chicken | MobKind::Cow | MobKind::Skeleton | MobKind::Spider => kind
            .v2_profile()
            .map_or((0.6, 1.8), |profile| (profile.width, profile.height)),
    }
}

/// Read-only world queries needed by the mob runtime.
///
/// `block` returns `None` for an unloaded chunk or out-of-range height so
/// missing data can never be mistaken for air; `colliders` returns `None` when
/// the bounded local query itself failed.
pub trait MobWorld {
    fn colliders(&self, area: Aabb) -> Option<Vec<Aabb>>;
    fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockData>;
    fn in_bounds(&self, x: i32, z: i32) -> bool;
}

/// Viewer adapter over the loaded scene and its editable block view.
pub struct ViewerWorld<'a> {
    pub scene: &'a Scene,
    pub blocks: &'a BlockScene,
}

impl MobWorld for ViewerWorld<'_> {
    fn colliders(&self, area: Aabb) -> Option<Vec<Aabb>> {
        self.scene.colliders_in(area).ok()
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockData> {
        self.blocks.block(x, y, z).ok().flatten()
    }

    fn in_bounds(&self, x: i32, z: i32) -> bool {
        let bounds = self.blocks.bounds();
        let chunk_x = x.div_euclid(16);
        let chunk_z = z.div_euclid(16);
        let max_chunk_x = bounds.min_chunk_x.saturating_add(i32::from(bounds.width));
        let max_chunk_z = bounds.min_chunk_z.saturating_add(i32::from(bounds.depth));
        chunk_x >= bounds.min_chunk_x
            && chunk_z >= bounds.min_chunk_z
            && chunk_x < max_chunk_x
            && chunk_z < max_chunk_z
    }
}

/// One synthetic mob.
#[derive(Clone, Debug, PartialEq)]
pub struct MobState {
    pub kind: MobKind,
    pub motion: MotionState,
    pub health: i32,
    pub hurt_cooldown: i32,
    pub attack_cooldown: i32,
    pub ai_timer: i32,
    /// A01 model-space Y rotation in radians; 0 faces +Z. Viewer convention,
    /// not the native render yaw.
    pub yaw: f32,
    pub age: i32,
    /// Current horizontal walk target in world blocks.
    pub target: Option<[f64; 3]>,
}

impl MobState {
    /// Creates one mob standing at `position` (bottom-center) with its native
    /// constructor box.
    #[must_use]
    pub fn new(kind: MobKind, position: [f64; 3]) -> Self {
        let (width, height) = mob_size(kind);
        let half = f64::from(width) / 2.0;
        let mut motion = MotionState::new(position);
        motion.bbox = Aabb::new(
            [position[0] - half, position[1], position[2] - half],
            [
                position[0] + half,
                position[1] + f64::from(height),
                position[2] + half,
            ],
        );
        Self {
            kind,
            motion,
            // No damage is applied in this bounded runtime, so health is only
            // carried and never reduced. The v2 types use their native
            // constructor health; the v1 types keep the previous 20.
            health: kind.v2_profile().map_or(20, |profile| profile.health),
            hurt_cooldown: 0,
            attack_cooldown: 0,
            ai_timer: 0,
            yaw: 0.0,
            age: 0,
            target: None,
        }
    }
}

/// Summary of one 20 Hz mob tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MobTick {
    /// Accepted ENTITIES-001 decision events produced by this tick.
    pub events: Vec<String>,
    /// Mobs removed because they left the bounds or entered unloaded chunks.
    pub removed: usize,
}

/// All synthetic mobs plus deterministic decision bookkeeping.
#[derive(Clone, Debug, PartialEq)]
pub struct MobEntities {
    mobs: Vec<MobState>,
    seed: i64,
    /// Total accepted ENTITIES-001 decision events since construction.
    pub event_count: u64,
    /// Events produced by the most recent tick.
    pub last_events: Vec<String>,
}

impl MobEntities {
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self {
            mobs: Vec::new(),
            seed,
            event_count: 0,
            last_events: Vec::new(),
        }
    }

    #[must_use]
    pub fn mobs(&self) -> &[MobState] {
        &self.mobs
    }

    /// Places at most one mob of each kind on deterministic offsets around
    /// `start_position`, falling back to `safe_spawn`.
    ///
    /// The floor search goes through [`MobWorld`] and only accepts loaded
    /// chunks. A mob whose placement fails is skipped, never panicked. Returns
    /// the number of spawned mobs.
    pub fn spawn(
        &mut self,
        world: &impl MobWorld,
        start_position: [f64; 3],
        safe_spawn: [f64; 3],
    ) -> usize {
        self.spawn_kinds(
            world,
            start_position,
            safe_spawn,
            &MobKind::ALL,
            &SPAWN_OFFSETS,
        )
    }

    /// Places at most one mob of each ENTITIES-004 v2 type (Chicken, Cow,
    /// Skeleton, Spider) on deterministic offsets around `start_position`.
    ///
    /// The app still spawns only the v1 set because the v2 types are
    /// `not_rendered`; this entry point keeps the v2 spawn/tick path exercised
    /// and ready for a future native render model.
    #[allow(dead_code)] // exercised by the v2 runtime tests; no app caller yet
    pub fn spawn_v2(
        &mut self,
        world: &impl MobWorld,
        start_position: [f64; 3],
        safe_spawn: [f64; 3],
    ) -> usize {
        self.spawn_kinds(
            world,
            start_position,
            safe_spawn,
            &MobKind::V2_CORPUS,
            &V2_SPAWN_OFFSETS,
        )
    }

    fn spawn_kinds(
        &mut self,
        world: &impl MobWorld,
        start_position: [f64; 3],
        safe_spawn: [f64; 3],
        kinds: &[MobKind],
        offsets: &[(i32, i32)],
    ) -> usize {
        let anchors = [start_position, safe_spawn];
        let mut spawned = 0;
        for (kind, offset) in kinds.iter().zip(offsets) {
            if let Some(state) = anchors
                .iter()
                .find_map(|anchor| spawn_at(world, *kind, *anchor, *offset))
            {
                self.mobs.push(state);
                spawned += 1;
            }
        }
        spawned
    }

    /// Runs one 20 Hz tick for every mob: accepted decisions first, then
    /// gravity/collision, drag and the bounds/unloaded removal check.
    pub fn tick(
        &mut self,
        world: &impl MobWorld,
        player_position: [f64; 3],
        player_health: i32,
    ) -> MobTick {
        let mut outcome = MobTick::default();
        let mut index = 0;
        while index < self.mobs.len() {
            let mob = &mut self.mobs[index];
            mob.age = mob.age.wrapping_add(1);
            mob.ai_timer = mob.ai_timer.wrapping_add(1);
            if mob.attack_cooldown > 0 {
                mob.attack_cooldown -= 1;
            }
            if mob.hurt_cooldown > 0 {
                mob.hurt_cooldown -= 1;
            }
            if is_v2_kind(mob.kind) {
                tick_v2(
                    mob,
                    self.seed,
                    player_position,
                    player_health,
                    &mut outcome.events,
                );
            } else if mob.kind.is_monster() {
                let distance_sq = squared_distance(mob.motion.position, player_position);
                if distance_sq <= MONSTER_TARGET_RADIUS * MONSTER_TARGET_RADIUS {
                    let target = mob::target(mob.kind, tuple(player_position));
                    if target.found {
                        mob.target = Some(player_position);
                        mob.yaw = yaw_towards(mob.motion.position, player_position);
                        let distance = distance_sq.sqrt() as f32;
                        if distance < ATTACK_RANGE && mob.attack_cooldown == 0 {
                            let decision = mob::ai_tick(
                                mob.kind,
                                tuple(player_position),
                                distance,
                                player_health,
                                // Damage is counted as an event only; the
                                // runtime never applies it to the player.
                                0,
                                mob.attack_cooldown,
                            );
                            outcome.events.extend(decision.events);
                            // Uniform bounded cooldown after an accepted
                            // decision (the creeper decision itself has a fuse
                            // instead of a cooldown).
                            mob.attack_cooldown = ATTACK_COOLDOWN;
                        }
                    }
                } else {
                    mob.target = None;
                }
            } else if mob.ai_timer.rem_euclid(WANDER_INTERVAL) == 0 {
                let seed = decision_seed(self.seed, mob);
                let decision = mob::wander(
                    mob.kind,
                    seed,
                    mob.motion.position[0],
                    mob.motion.position[1],
                    mob.motion.position[2],
                );
                if decision.path_len > 0 {
                    let target = [
                        f64::from(decision.tx) + 0.5,
                        f64::from(decision.ty),
                        f64::from(decision.tz) + 0.5,
                    ];
                    mob.target = Some(target);
                    mob.yaw = yaw_towards(mob.motion.position, target);
                } else {
                    mob.target = None;
                }
            }

            let horizontal = horizontal_step(mob.motion.position, mob.target);
            mob.motion.velocity[1] -= GRAVITY;
            let delta = [horizontal[0], mob.motion.velocity[1], horizontal[1]];
            let query = mob
                .motion
                .bbox
                .swept(delta[0], delta[1], delta[2])
                .expanded(0.1, 0.1, 0.1);
            let Some(colliders) = world.colliders(query) else {
                index += 1;
                continue;
            };
            motion::move_entity(&mut mob.motion, delta, &colliders);
            if mob.motion.on_ground {
                mob.motion.velocity[1] = 0.0;
            }
            mob.motion.velocity[1] *= DRAG;
            mob.motion.velocity[0] = 0.0;
            mob.motion.velocity[2] = 0.0;

            let x = mob.motion.position[0].floor() as i32;
            let y = mob.motion.position[1].floor() as i32;
            let z = mob.motion.position[2].floor() as i32;
            if world.in_bounds(x, z) && world.block(x, y, z).is_some() {
                index += 1;
            } else {
                self.mobs.remove(index);
                outcome.removed += 1;
            }
        }
        self.event_count = self.event_count.wrapping_add(outcome.events.len() as u64);
        self.last_events = outcome.events.clone();
        outcome
    }
}

/// Search from `anchor.y + 3` down for solid ground with enough clearance.
///
/// Returns `None` when the column is outside the bounds, a chunk is unloaded
/// or no valid floor exists.
fn spawn_at(
    world: &impl MobWorld,
    kind: MobKind,
    anchor: [f64; 3],
    offset: (i32, i32),
) -> Option<MobState> {
    if anchor.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let x = anchor[0].floor() as i32 + offset.0;
    let z = anchor[2].floor() as i32 + offset.1;
    if !world.in_bounds(x, z) {
        return None;
    }
    let clearance = mob_size(kind).1.ceil() as i32;
    let top = (anchor[1].floor() as i32)
        .saturating_add(3)
        .min(128 - clearance);
    for y in (1..=top).rev() {
        if world.block(x, y - 1, z)?.id == 0 {
            continue;
        }
        let mut clear = true;
        for dy in 0..clearance {
            if world.block(x, y + dy, z)?.id != 0 {
                clear = false;
                break;
            }
        }
        if clear {
            return Some(MobState::new(
                kind,
                [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
            ));
        }
    }
    None
}

/// Horizontal step toward `target`, bounded by [`HORIZONTAL_SPEED`].
fn horizontal_step(position: [f64; 3], target: Option<[f64; 3]>) -> [f64; 2] {
    let Some(target) = target else {
        return [0.0, 0.0];
    };
    let dx = target[0] - position[0];
    let dz = target[2] - position[2];
    let distance = (dx * dx + dz * dz).sqrt();
    if !distance.is_finite() || distance <= f64::EPSILON {
        return [0.0, 0.0];
    }
    let step = HORIZONTAL_SPEED.min(distance);
    [dx / distance * step, dz / distance * step]
}

fn yaw_towards(from: [f64; 3], to: [f64; 3]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    if dx == 0.0 && dz == 0.0 {
        return 0.0;
    }
    dx.atan2(dz) as f32
}

fn squared_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn tuple(value: [f64; 3]) -> (f64, f64, f64) {
    (value[0], value[1], value[2])
}

fn kind_ordinal(kind: MobKind) -> i64 {
    MobKind::ALL
        .iter()
        .chain(MobKind::V2_CORPUS.iter())
        .position(|candidate| *candidate == kind)
        .unwrap_or(0) as i64
}

/// Deterministic viewer seed for one mob decision at its current age.
fn decision_seed(world_seed: i64, mob: &MobState) -> i64 {
    world_seed
        .wrapping_add(i64::from(mob.age))
        .wrapping_add(kind_ordinal(mob.kind).wrapping_mul(0x9E37_79B9))
}

fn is_v2_kind(kind: MobKind) -> bool {
    MobKind::V2_CORPUS.contains(&kind)
}

/// Native `gs` player box: 0.6 wide, 1.8 tall, bottom-center at `position`.
fn player_box(position: [f64; 3]) -> Aabb {
    Aabb::new(
        [position[0] - 0.3, position[1], position[2] - 0.3],
        [position[0] + 0.3, position[1] + 1.8, position[2] + 0.3],
    )
}

/// Runs the accepted ENTITIES-004 v2 decisions for one new mob.
///
/// Brightness is the pinned synthetic-world value `0.0` and line of sight is
/// clear: those are the only native-verified inputs. The animal wander model
/// is pinned at the frozen origin `(8.5, 2.5, 8.5)`, so its block offset is
/// applied to the live position. Combat outcomes are logged only: this
/// runtime never damages the player.
fn tick_v2(
    mob: &mut MobState,
    world_seed: i64,
    player_position: [f64; 3],
    player_health: i32,
    events: &mut Vec<String>,
) {
    let seed = decision_seed(world_seed, mob);
    match mob.kind {
        MobKind::Chicken | MobKind::Cow => {
            if mob.ai_timer.rem_euclid(WANDER_INTERVAL) != 0 {
                return;
            }
            let decision = v2::animal_wander(mob.kind, seed);
            if decision.path_len == 0 {
                mob.target = None;
                return;
            }
            let target = [
                mob.motion.position[0] + f64::from(decision.tx - 8),
                mob.motion.position[1],
                mob.motion.position[2] + f64::from(decision.tz - 8),
            ];
            mob.target = Some(target);
            mob.yaw = yaw_towards(mob.motion.position, target);
            events.extend(decision.events);
        }
        MobKind::Skeleton => {
            let Some(distance) = v2_monster_target(mob, player_position) else {
                return;
            };
            if distance < 10.0 && mob.attack_cooldown == 0 {
                let decision = v2::skeleton_arrow(
                    seed,
                    mob.attack_cooldown,
                    distance,
                    V2_FAR_ARROW_DISTANCE,
                    player_position[0] - mob.motion.position[0],
                    player_position[2] - mob.motion.position[2],
                );
                events.extend(decision.events.iter().map(|event| (*event).to_string()));
                mob.attack_cooldown = decision.ae_after;
            }
        }
        MobKind::Spider => {
            let Some(distance) = v2_monster_target(mob, player_position) else {
                return;
            };
            if distance < ATTACK_RANGE && mob.attack_cooldown == 0 {
                let decision = v2::spider_melee(
                    distance,
                    mob.attack_cooldown,
                    mob_attack_damage(mob.kind),
                    player_health,
                    player_box(player_position),
                    mob.motion.bbox,
                );
                events.extend(decision.events.iter().map(|event| (*event).to_string()));
                mob.attack_cooldown = decision.ae_after;
            } else if distance > 2.0 && distance < 6.0 {
                let leap = v2::spider_leap(
                    seed,
                    mob.motion.on_ground,
                    distance,
                    V2_BRIGHTNESS,
                    player_position,
                    mob.motion.position,
                    mob.attack_cooldown,
                    mob.motion.velocity,
                );
                mob.motion.velocity = [leap.a_p, leap.a_q, leap.a_r];
            }
        }
        MobKind::Creeper | MobKind::Pig | MobKind::Sheep | MobKind::Zombie => {}
    }
}

/// Accepted v2 target lookup for Skeleton/Spider; returns the distance.
fn v2_monster_target(mob: &mut MobState, player_position: [f64; 3]) -> Option<f32> {
    let distance_sq = squared_distance(mob.motion.position, player_position);
    if distance_sq > MONSTER_TARGET_RADIUS * MONSTER_TARGET_RADIUS {
        mob.target = None;
        return None;
    }
    let target = v2::monster_target(mob.kind, V2_BRIGHTNESS, Some(player_position), true);
    if !target.found {
        mob.target = None;
        return None;
    }
    mob.target = Some(player_position);
    mob.yaw = yaw_towards(mob.motion.position, player_position);
    Some(distance_sq.sqrt() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const SIZE: i32 = 16;

    struct FakeWorld {
        blocks: BTreeMap<(i32, i32, i32), u8>,
        min: i32,
        max: i32,
    }

    impl FakeWorld {
        fn flat() -> Self {
            let mut world = Self {
                blocks: BTreeMap::new(),
                min: 0,
                max: SIZE - 1,
            };
            for x in 0..SIZE {
                for z in 0..SIZE {
                    world.blocks.insert((x, 0, z), 1);
                }
            }
            world
        }
    }

    impl MobWorld for FakeWorld {
        fn colliders(&self, area: Aabb) -> Option<Vec<Aabb>> {
            Some(
                self.blocks
                    .iter()
                    .filter(|(_, id)| **id != 0)
                    .filter_map(|(&(x, y, z), _)| {
                        let cube = Aabb::new(
                            [f64::from(x), f64::from(y), f64::from(z)],
                            [f64::from(x) + 1.0, f64::from(y) + 1.0, f64::from(z) + 1.0],
                        );
                        cube.intersects(area).then_some(cube)
                    })
                    .collect(),
            )
        }

        fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockData> {
            if x < self.min || x > self.max || z < self.min || z > self.max {
                return None;
            }
            Some(BlockData {
                id: self.blocks.get(&(x, y, z)).copied().unwrap_or(0),
                metadata: 0,
                block_light: 15,
                sky_light: 15,
            })
        }

        fn in_bounds(&self, x: i32, z: i32) -> bool {
            x >= self.min && x <= self.max && z >= self.min && z <= self.max
        }
    }

    #[test]
    fn mob_falls_lands_and_stabilizes_on_the_floor() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        entities
            .mobs
            .push(MobState::new(MobKind::Zombie, [8.5, 4.0, 8.5]));
        // A far-away player keeps the monster target gate closed.
        for _ in 0..60 {
            entities.tick(&world, [1000.0, 1.0, 1000.0], 20);
        }
        let mob = &entities.mobs[0];
        assert_eq!(mob.motion.position[1], 1.0);
        assert!(mob.motion.on_ground);
        let landed = mob.motion.position;
        for _ in 0..10 {
            entities.tick(&world, [1000.0, 1.0, 1000.0], 20);
        }
        assert_eq!(entities.mobs[0].motion.position, landed);
        assert!(entities.mobs[0].motion.on_ground);
    }

    #[test]
    fn spawned_mobs_sit_on_the_floor_at_deterministic_offsets() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        assert_eq!(entities.spawn(&world, [8.5, 3.0, 8.5], [1.5, 3.0, 1.5]), 4);
        assert_eq!(
            entities
                .mobs()
                .iter()
                .map(|mob| mob.kind)
                .collect::<Vec<_>>(),
            MobKind::ALL
        );
        let positions: Vec<[f64; 3]> = entities
            .mobs()
            .iter()
            .map(|mob| mob.motion.position)
            .collect();
        assert_eq!(
            positions,
            vec![
                [10.5, 1.0, 8.5],
                [6.5, 1.0, 8.5],
                [8.5, 1.0, 10.5],
                [8.5, 1.0, 6.5],
            ]
        );
    }

    #[test]
    fn spawn_skips_a_mob_without_a_loaded_floor() {
        let mut world = FakeWorld::flat();
        world.blocks.remove(&(10, 0, 8)); // Creeper offset (+2, 0)
        let mut entities = MobEntities::new(0);
        assert_eq!(entities.spawn(&world, [8.5, 3.0, 8.5], [8.5, 3.0, 8.5]), 3);
        assert!(
            entities
                .mobs()
                .iter()
                .all(|mob| mob.kind != MobKind::Creeper)
        );
    }

    #[test]
    fn mobs_stay_inside_bounds_or_are_removed() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(7);
        entities
            .mobs
            .push(MobState::new(MobKind::Creeper, [8.5, 1.0, 8.5]));
        entities
            .mobs
            .push(MobState::new(MobKind::Zombie, [8.5, 1.0, 12.5]));
        // Outside the 16x16 bounds but within the native 16-block target gate,
        // so both monsters keep walking toward it until they leave the world.
        let player = [8.5, 1.0, 20.0];
        let mut removals = 0;
        for _ in 0..1000 {
            removals += entities.tick(&world, player, 20).removed;
            for mob in entities.mobs() {
                let x = mob.motion.position[0].floor() as i32;
                let z = mob.motion.position[2].floor() as i32;
                assert!(world.in_bounds(x, z), "mob outside bounds at {x},{z}");
            }
        }
        assert_eq!(removals, 2);
        assert!(entities.mobs().is_empty());
    }

    #[test]
    fn one_hundred_ticks_are_deterministic() {
        let world = FakeWorld::flat();
        let mut first = MobEntities::new(42);
        let mut second = MobEntities::new(42);
        assert_eq!(first.spawn(&world, [8.5, 3.0, 8.5], [8.5, 3.0, 8.5]), 4);
        assert_eq!(second.spawn(&world, [8.5, 3.0, 8.5], [8.5, 3.0, 8.5]), 4);
        for tick in 0..100 {
            let player = [8.5, 1.0, 8.5];
            assert_eq!(
                first.tick(&world, player, 20),
                second.tick(&world, player, 20),
                "tick {tick}"
            );
            assert_eq!(first, second, "tick {tick}");
        }
    }

    #[test]
    fn passive_wander_retargets_every_forty_ticks() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(1234);
        entities
            .mobs
            .push(MobState::new(MobKind::Pig, [8.5, 1.0, 8.5]));
        for _ in 0..39 {
            entities.tick(&world, [0.0; 3], 20);
        }
        assert_eq!(entities.mobs[0].target, None);
        entities.tick(&world, [0.0; 3], 20);
        let first = entities.mobs[0].target;
        assert!(first.is_some());
        for _ in 0..39 {
            entities.tick(&world, [0.0; 3], 20);
        }
        assert_eq!(entities.mobs[0].target, first);
        entities.tick(&world, [0.0; 3], 20);
        assert!(entities.mobs[0].target.is_some());
        assert_ne!(entities.mobs[0].target, first);
    }

    #[test]
    fn monster_target_is_gated_to_sixteen_blocks() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        entities
            .mobs
            .push(MobState::new(MobKind::Zombie, [8.5, 1.0, 8.5]));
        entities.tick(&world, [8.5 + 16.5, 1.0, 8.5], 20);
        assert_eq!(entities.mobs[0].target, None);
        entities.tick(&world, [8.5 + 16.0, 1.0, 8.5], 20);
        assert_eq!(entities.mobs[0].target, Some([24.5, 1.0, 8.5]));
    }

    #[test]
    fn attack_sets_a_twenty_tick_cooldown() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        entities
            .mobs
            .push(MobState::new(MobKind::Zombie, [8.5, 1.0, 8.5]));
        let player = [9.0, 1.0, 8.5];
        let first = entities.tick(&world, player, 20);
        assert_eq!(entities.mobs[0].attack_cooldown, ATTACK_COOLDOWN);
        assert_eq!(first.events.len(), 3);
        for _ in 0..19 {
            assert!(entities.tick(&world, player, 20).events.is_empty());
        }
        assert_eq!(entities.mobs[0].attack_cooldown, 1);
        assert!(!entities.tick(&world, player, 20).events.is_empty());
        assert_eq!(entities.mobs[0].attack_cooldown, ATTACK_COOLDOWN);
    }

    #[test]
    fn accepted_events_are_counted_and_kept() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        entities
            .mobs
            .push(MobState::new(MobKind::Zombie, [8.5, 1.0, 8.5]));
        let tick = entities.tick(&world, [9.0, 1.0, 8.5], 20);
        assert_eq!(entities.event_count, tick.events.len() as u64);
        assert_eq!(entities.last_events, tick.events);
        assert!(tick.events.iter().any(|event| event == "effect:2"));
    }

    #[test]
    fn mob_size_and_health_cover_every_registry_kind() {
        // The four v1 types keep their exact previous native boxes and health.
        assert_eq!(mob_size(MobKind::Creeper), (0.6, 1.8));
        assert_eq!(mob_size(MobKind::Pig), (0.9, 0.9));
        assert_eq!(mob_size(MobKind::Sheep), (0.9, 1.3));
        assert_eq!(mob_size(MobKind::Zombie), (0.6, 1.8));
        for kind in MobKind::ALL {
            assert_eq!(MobState::new(kind, [0.0; 3]).health, 20);
        }
        // The four v2 types take size and health from the accepted profile.
        for kind in MobKind::V2_CORPUS {
            let profile = kind.v2_profile().expect("v2 corpus kind has a profile");
            assert_eq!(mob_size(kind), (profile.width, profile.height));
            assert_eq!(MobState::new(kind, [0.0; 3]).health, profile.health);
        }
    }

    #[test]
    fn one_new_mob_of_each_type_spawns_and_ticks() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(42);
        assert_eq!(
            entities.spawn_v2(&world, [8.5, 3.0, 8.5], [1.5, 3.0, 1.5]),
            4
        );
        assert_eq!(
            entities
                .mobs()
                .iter()
                .map(|mob| mob.kind)
                .collect::<Vec<_>>(),
            MobKind::V2_CORPUS
        );
        let player = [8.5, 1.0, 8.5];
        for _ in 0..100 {
            entities.tick(&world, player, 20);
        }
        assert_eq!(entities.mobs().len(), 4, "a v2 mob left the world");
        assert!(entities.event_count > 0, "v2 decisions produced no events");
    }

    #[test]
    fn v2_ticks_are_deterministic() {
        let world = FakeWorld::flat();
        let mut first = MobEntities::new(7);
        let mut second = MobEntities::new(7);
        assert_eq!(first.spawn_v2(&world, [8.5, 3.0, 8.5], [8.5, 3.0, 8.5]), 4);
        assert_eq!(second.spawn_v2(&world, [8.5, 3.0, 8.5], [8.5, 3.0, 8.5]), 4);
        for tick in 0..100 {
            let player = [8.5, 1.0, 8.5];
            assert_eq!(
                first.tick(&world, player, 20),
                second.tick(&world, player, 20),
                "tick {tick}"
            );
            assert_eq!(first, second, "tick {tick}");
        }
    }

    #[test]
    fn v2_monsters_target_only_inside_the_native_radius() {
        let world = FakeWorld::flat();
        let mut entities = MobEntities::new(0);
        entities
            .mobs
            .push(MobState::new(MobKind::Skeleton, [8.5, 1.0, 8.5]));
        entities.tick(&world, [8.5 + 16.5, 1.0, 8.5], 20);
        assert_eq!(entities.mobs[0].target, None);
        entities.tick(&world, [8.5 + 16.0, 1.0, 8.5], 20);
        assert_eq!(entities.mobs[0].target, Some([24.5, 1.0, 8.5]));
    }
}
