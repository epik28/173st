//! ENTITIES-003 A01: pure deterministic composition of the accepted
//! ENTITIES-001 mob damage/death/drop/AI decisions into a bounded combat
//! state, plus the native entity-reach formula.
//!
//! Reach is taken from the pinned client bytecode, not guessed:
//! `px.a(float)` starts from the player-controller block reach `ob.b()` = 5.0f,
//! shortens it to the aimed block's hit distance when a block is under the
//! crosshair, caps it at 3.0f for non-creative controllers and uses 32.0f for
//! the creative controller; `ls.a(DF)` builds the segment
//! `eye + look * reach`; `fw`/`eq` pick the nearest entity whose bounding box
//! (expanded by `sn.m_()` = 0.1f) intersects that segment. This module mirrors
//! exactly that selection, including the native strict-`<` tie order.
//!
//! There is deliberately no new native oracle for this composition: every
//! decision it composes is already natively verified by ENTITIES-001-C01
//! (`entities --strict`) and SURVIVAL-001. Integration proof is unit tests
//! only. The model never touches the filesystem, the GUI, a world or a save;
//! all randomness is the Java LCG passed explicitly by the caller.

use std::{error::Error, fmt};

use crate::{
    attack_item,
    entities::{entity, mob, mob_drop, registry::MobKind},
    geometry::{Aabb, Vec3},
    item_entities::{DroppedItem, ItemEntities},
    items::ItemStack,
    java_random::JavaRandom,
    math::sqrt_f64_to_f32,
};

/// Native block reach (`ob.b()` returns 5.0f), already accepted by BLOCK-001.
pub const BLOCK_REACH: f32 = 5.0;
/// Non-creative entity reach cap from `px.a(float)`.
pub const ENTITY_REACH_CAP: f32 = 3.0;
/// Creative entity reach from `px.a(float)` (`pj` controller branch).
pub const CREATIVE_ENTITY_REACH: f32 = 32.0;
/// Native monster follow range (`ii.f_` passes 16.0f to `fd.a(sn,sn,float)`).
pub const TARGET_RADIUS: f64 = 16.0;
/// Native melee gate `distance < 2.0f` (`gz.a(sn,float)`).
pub const ATTACK_RANGE: f32 = 2.0;
/// Native attack cooldown set by `gz.a(sn,float)` (`ae = 20`).
pub const ATTACK_COOLDOWN: i32 = 20;
/// Native living-entity maximum health (`ls.E = 20`).
pub const MOB_MAX_HEALTH: i32 = 20;
/// Native dropped-item pickup delay (`hl.c = 10`).
pub const DROP_PICKUP_DELAY: i32 = 10;
/// Native entity collision border `sn.m_()`.
pub const COLLISION_BORDER: f64 = 0.1;

/// Largest reach the native click path can produce (creative controller).
const MAX_REACH: f32 = CREATIVE_ENTITY_REACH;

/// Atomic rejection reasons for the combat model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatError {
    /// Reach was not finite or outside `0..=32`.
    InvalidReach,
    /// Ray origin/direction was non-finite or the direction was zero.
    InvalidRay,
    /// Mob position or bounding box was non-finite or inverted.
    InvalidMobBox,
    /// Maximum health was outside `1..=1000` or a health value was invalid.
    InvalidHealth,
    /// The held item has no accepted attack profile.
    InvalidHeldItem(u16),
    /// No mob exists at this index.
    UnknownMob(usize),
    /// The mob is already dead.
    MobAlreadyDead(usize),
    /// Player position was non-finite.
    InvalidPlayerPosition,
    /// Player health was negative.
    InvalidPlayerHealth,
    /// A native drop id could not become a valid item stack.
    DropStack,
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidReach => write!(f, "invalid attack reach"),
            Self::InvalidRay => write!(f, "invalid attack ray"),
            Self::InvalidMobBox => write!(f, "invalid mob position or bounding box"),
            Self::InvalidHealth => write!(f, "invalid mob health"),
            Self::InvalidHeldItem(id) => write!(f, "held item {id} has no attack profile"),
            Self::UnknownMob(index) => write!(f, "unknown mob index {index}"),
            Self::MobAlreadyDead(index) => write!(f, "mob {index} is already dead"),
            Self::InvalidPlayerPosition => write!(f, "invalid player position"),
            Self::InvalidPlayerHealth => write!(f, "invalid player health"),
            Self::DropStack => write!(f, "native mob drop is not a valid item stack"),
        }
    }
}

impl Error for CombatError {}

/// Native `px.a(float)` entity reach.
///
/// `block_reach` is the controller reach (5.0 in single player),
/// `block_hit_distance` is the aimed block hit distance when the block ray
/// hit something, and `creative` selects the `pj` controller branch.
pub fn entity_reach(
    block_reach: f32,
    block_hit_distance: Option<f32>,
    creative: bool,
) -> Result<f32, CombatError> {
    if !block_reach.is_finite() || !(0.0..=MAX_REACH).contains(&block_reach) {
        return Err(CombatError::InvalidReach);
    }
    if let Some(distance) = block_hit_distance
        && (!distance.is_finite() || distance < 0.0)
    {
        return Err(CombatError::InvalidReach);
    }
    if creative {
        // Native overwrites both the block and entity reach with 32.0f.
        return Ok(CREATIVE_ENTITY_REACH);
    }
    let mut reach = block_reach;
    if let Some(distance) = block_hit_distance
        && distance < reach
    {
        reach = distance;
    }
    if reach > ENTITY_REACH_CAP {
        reach = ENTITY_REACH_CAP;
    }
    Ok(reach)
}

/// A validated attack segment origin/direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackRay {
    origin: Vec3,
    direction: Vec3,
}

impl AttackRay {
    /// Validates and stores the native eye position and look vector.
    pub fn new(origin: [f64; 3], direction: [f64; 3]) -> Result<Self, CombatError> {
        if !origin.iter().chain(direction.iter()).all(|v| v.is_finite()) {
            return Err(CombatError::InvalidRay);
        }
        let origin = Vec3::new(origin[0], origin[1], origin[2]);
        let direction = Vec3::new(direction[0], direction[1], direction[2]);
        if direction.x == 0.0 && direction.y == 0.0 && direction.z == 0.0 {
            return Err(CombatError::InvalidRay);
        }
        Ok(Self { origin, direction })
    }

    #[must_use]
    pub const fn origin(self) -> Vec3 {
        self.origin
    }

    #[must_use]
    pub const fn direction(self) -> Vec3 {
        self.direction
    }

    /// Native `eye + look * reach` end point of `ls.a(DF)`.
    #[must_use]
    pub fn end(self, reach: f32) -> Vec3 {
        let reach = f64::from(reach);
        self.origin.add_xyz(
            self.direction.x * reach,
            self.direction.y * reach,
            self.direction.z * reach,
        )
    }
}

/// One mob tracked by the combat state.
#[derive(Debug, Clone, PartialEq)]
pub struct CombatMob {
    pub kind: MobKind,
    /// Bottom-center position (native `aM/aN/aO`).
    pub position: [f64; 3],
    pub bbox: Aabb,
    pub health: i32,
    pub max_health: i32,
    pub hurt_cooldown: i32,
    pub recent_damage: i32,
    pub attack_cooldown: i32,
    pub age: i32,
    pub dead: bool,
}

impl CombatMob {
    #[must_use]
    pub fn is_alive(&self) -> bool {
        !self.dead
    }
}

/// One player attack input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerAttack {
    pub ray: AttackRay,
    pub reach: f32,
    pub held_item: Option<u16>,
    /// Native `aQ < 0` branch in `gs.d(sn)`: a falling swing adds one damage.
    pub falling: bool,
}

/// Result of one player attack.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerAttackOutcome {
    pub target: Option<usize>,
    pub hit: bool,
    /// Health actually removed from the mob.
    pub damage: i32,
    pub health_after: i32,
    pub died: bool,
    pub drop_ids: Vec<i32>,
    pub events: Vec<String>,
}

/// Result of one monster attack decision.
#[derive(Debug, Clone, PartialEq)]
pub struct MobAttackOutcome {
    pub index: usize,
    /// A target was found inside the native 16-block follow range.
    pub targeted: bool,
    /// The `< 2.0f` melee gate passed and a decision was produced.
    pub attacked: bool,
    pub cooldown_after: i32,
    /// Damage to feed into the accepted player survival path.
    pub damage: i32,
    pub events: Vec<String>,
}

/// Result of a death and its item drops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathOutcome {
    pub index: usize,
    pub kind: MobKind,
    pub item_ids: Vec<i32>,
    pub events: Vec<String>,
}

/// Combat state for a bounded set of mobs plus their spawned drop entities.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MobCombatState {
    mobs: Vec<CombatMob>,
    drops: ItemEntities,
}

impl MobCombatState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a mob with full health and returns its stable index.
    pub fn add_mob(
        &mut self,
        kind: MobKind,
        position: [f64; 3],
        bbox: Aabb,
        max_health: i32,
    ) -> Result<usize, CombatError> {
        validate_pose(position, bbox)?;
        if !(1..=1000).contains(&max_health) {
            return Err(CombatError::InvalidHealth);
        }
        let index = self.mobs.len();
        self.mobs.push(CombatMob {
            kind,
            position,
            bbox,
            health: max_health,
            max_health,
            hurt_cooldown: 0,
            recent_damage: 0,
            attack_cooldown: 0,
            age: 0,
            dead: false,
        });
        Ok(index)
    }

    #[must_use]
    pub fn mobs(&self) -> &[CombatMob] {
        &self.mobs
    }

    #[must_use]
    pub fn mob(&self, index: usize) -> Option<&CombatMob> {
        self.mobs.get(index)
    }

    #[must_use]
    pub fn drops(&self) -> &[DroppedItem] {
        self.drops.items()
    }

    /// Takes every spawned drop entity out of the combat state.
    pub fn drain_drops(&mut self) -> Vec<DroppedItem> {
        std::mem::take(&mut self.drops).items().to_vec()
    }

    /// Updates a mob's scene position/box (the viewer syncs movement here).
    pub fn set_mob_pose(
        &mut self,
        index: usize,
        position: [f64; 3],
        bbox: Aabb,
    ) -> Result<(), CombatError> {
        validate_pose(position, bbox)?;
        let mob = self
            .mobs
            .get_mut(index)
            .ok_or(CombatError::UnknownMob(index))?;
        mob.position = position;
        mob.bbox = bbox;
        Ok(())
    }

    /// Marks a mob as gone without drops (viewer reconciliation when the
    /// accepted mob runtime removed it for leaving the loaded bounds).
    pub fn retire_mob(&mut self, index: usize) -> Result<(), CombatError> {
        let mob = self
            .mobs
            .get_mut(index)
            .ok_or(CombatError::UnknownMob(index))?;
        mob.dead = true;
        Ok(())
    }

    /// One native living-entity tick of the tracked timers.
    pub fn tick(&mut self) {
        for mob in &mut self.mobs {
            mob.age = mob.age.wrapping_add(1);
            mob.hurt_cooldown = mob.hurt_cooldown.saturating_sub(1);
            mob.attack_cooldown = mob.attack_cooldown.saturating_sub(1);
        }
    }

    /// Native nearest-entity selection from `px.a(float)` over the expanded
    /// mob boxes: an eye inside a box wins at distance zero, otherwise the
    /// nearest ray hit wins and equal distances keep the earlier mob.
    fn pick_target(&self, origin: Vec3, end: Vec3) -> Option<usize> {
        let mut chosen = None;
        let mut best = 0.0_f64;
        for (index, mob) in self.mobs.iter().enumerate() {
            if mob.dead {
                continue;
            }
            let expanded = mob
                .bbox
                .expanded(COLLISION_BORDER, COLLISION_BORDER, COLLISION_BORDER);
            if expanded.contains(origin) {
                if best > 0.0 {
                    continue;
                }
                chosen = Some(index);
                best = 0.0;
                continue;
            }
            let Some(hit) = expanded.ray_intersect(origin, end) else {
                continue;
            };
            // Native `bt.c(bt)` narrows the square root to f32.
            let distance = f64::from(sqrt_f64_to_f32(origin.distance_squared(hit.position)));
            if distance < best || best == 0.0 {
                chosen = Some(index);
                best = distance;
            }
        }
        chosen
    }

    /// Applies one player attack: native target selection, accepted
    /// `ls.a(sn,int)` damage, then accepted death drops.
    pub fn player_attack(
        &mut self,
        attack: PlayerAttack,
        rng: &mut JavaRandom,
    ) -> Result<PlayerAttackOutcome, CombatError> {
        if !attack.reach.is_finite() || !(0.0..=MAX_REACH).contains(&attack.reach) {
            return Err(CombatError::InvalidReach);
        }
        let profile = attack_item::attack_profile(attack.held_item).ok_or_else(|| {
            // `None` (bare hand) always has a profile; only an out-of-range
            // held item id can fail.
            CombatError::InvalidHeldItem(attack.held_item.unwrap_or(u16::MAX))
        })?;
        let end = attack.ray.end(attack.reach);
        let Some(index) = self.pick_target(attack.ray.origin(), end) else {
            return Ok(PlayerAttackOutcome {
                target: None,
                hit: false,
                damage: 0,
                health_after: 0,
                died: false,
                drop_ids: Vec::new(),
                events: Vec::new(),
            });
        };

        let mob = &self.mobs[index];
        let mut damage = i32::from(profile.damage);
        if damage > 0 && attack.falling {
            damage += 1;
        }
        let decision = entity::apply_damage(
            mob.kind,
            entity::DamageInput {
                health: mob.health,
                max_health: mob.max_health,
                hurt_cooldown: mob.hurt_cooldown,
                recent_damage: mob.recent_damage,
                amount: damage,
            },
        );
        let health_before = mob.health;
        let health_after = decision.health_after;
        let died = health_after <= 0 && !mob.dead;
        // Prepare drops before mutating anything so a failure is atomic.
        let mut drop_stacks = Vec::new();
        let mut drop_ids = Vec::new();
        let mut death_events = Vec::new();
        if died {
            let drops = mob_drop::death_drops(mob.kind);
            death_events = drops.events.clone();
            for _ in 0..drops.count.max(0) {
                let id = u16::try_from(drops.item_id).map_err(|_| CombatError::DropStack)?;
                let stack = ItemStack::new(id, 1, 0).map_err(|_| CombatError::DropStack)?;
                drop_stacks.push(stack);
                drop_ids.push(drops.item_id);
            }
        }
        let position = mob.position;
        {
            let mob = &mut self.mobs[index];
            mob.health = health_after;
            mob.hurt_cooldown = decision.by;
            mob.recent_damage = decision.au;
            if died {
                mob.dead = true;
            }
        }
        for stack in drop_stacks {
            let random = std::array::from_fn(|_| rng.next_double());
            self.drops.spawn(DroppedItem::spawn(
                stack,
                position,
                random,
                DROP_PICKUP_DELAY,
            ));
        }
        let mut events: Vec<String> = decision.events.into_iter().map(str::to_owned).collect();
        events.extend(death_events);
        Ok(PlayerAttackOutcome {
            target: Some(index),
            hit: health_after != health_before,
            damage: health_before - health_after,
            health_after,
            died,
            drop_ids,
            events,
        })
    }

    /// One monster melee decision using the accepted `mob::target` and
    /// `mob::ai_tick` models. The native 16-block radius gate is applied here
    /// because the accepted target model does not check distance.
    pub fn mob_tick_attack(
        &mut self,
        index: usize,
        player_position: [f64; 3],
        player_health: i32,
    ) -> Result<MobAttackOutcome, CombatError> {
        let mob = self.mobs.get(index).ok_or(CombatError::UnknownMob(index))?;
        if !player_position.iter().all(|value| value.is_finite()) {
            return Err(CombatError::InvalidPlayerPosition);
        }
        if player_health < 0 {
            return Err(CombatError::InvalidPlayerHealth);
        }
        let mut outcome = MobAttackOutcome {
            index,
            targeted: false,
            attacked: false,
            cooldown_after: mob.attack_cooldown,
            damage: 0,
            events: Vec::new(),
        };
        if mob.dead || !mob.kind.is_monster() {
            return Ok(outcome);
        }
        let dx = player_position[0] - mob.position[0];
        let dy = player_position[1] - mob.position[1];
        let dz = player_position[2] - mob.position[2];
        let distance_squared = dx * dx + dy * dy + dz * dz;
        if distance_squared > TARGET_RADIUS * TARGET_RADIUS {
            return Ok(outcome);
        }
        let target = mob::target(
            mob.kind,
            (player_position[0], player_position[1], player_position[2]),
        );
        if !target.found {
            return Ok(outcome);
        }
        outcome.targeted = true;
        let distance = distance_squared.sqrt() as f32;
        if mob.attack_cooldown > 0 || distance >= ATTACK_RANGE || player_health <= 0 {
            return Ok(outcome);
        }
        let decision = mob::ai_tick(
            mob.kind,
            (player_position[0], player_position[1], player_position[2]),
            distance,
            player_health,
            mob_attack_damage(mob.kind),
            mob.attack_cooldown,
        );
        let damage = (player_health - decision.player_health).max(0);
        let mob = &mut self.mobs[index];
        // The accepted ENTITIES-002 runtime sets the uniform 20-tick cooldown
        // after any accepted decision (the creeper decision itself is a fuse).
        mob.attack_cooldown = ATTACK_COOLDOWN;
        outcome.attacked = true;
        outcome.cooldown_after = ATTACK_COOLDOWN;
        outcome.damage = damage;
        outcome.events = decision.events;
        Ok(outcome)
    }

    /// Native `ls.b(sn)` death path: accepted `mob_drop::death_drops` spawns
    /// item entities through the accepted `item_entities` runtime.
    pub fn death_and_drops(
        &mut self,
        index: usize,
        rng: &mut JavaRandom,
    ) -> Result<DeathOutcome, CombatError> {
        let mob = self.mobs.get(index).ok_or(CombatError::UnknownMob(index))?;
        if mob.dead {
            return Err(CombatError::MobAlreadyDead(index));
        }
        let kind = mob.kind;
        let position = mob.position;
        let drops = mob_drop::death_drops(kind);
        let mut stacks = Vec::new();
        let mut item_ids = Vec::new();
        for _ in 0..drops.count.max(0) {
            let id = u16::try_from(drops.item_id).map_err(|_| CombatError::DropStack)?;
            let stack = ItemStack::new(id, 1, 0).map_err(|_| CombatError::DropStack)?;
            stacks.push(stack);
            item_ids.push(drops.item_id);
        }
        for stack in stacks {
            let random = std::array::from_fn(|_| rng.next_double());
            self.drops.spawn(DroppedItem::spawn(
                stack,
                position,
                random,
                DROP_PICKUP_DELAY,
            ));
        }
        let mob = &mut self.mobs[index];
        mob.dead = true;
        mob.health = mob.health.min(0);
        Ok(DeathOutcome {
            index,
            kind,
            item_ids,
            events: drops.events,
        })
    }
}

/// Native melee damage after the per-type constructor override:
/// `gz.c = 2` is raised to `5` by `uz` (Zombie); `gb` (Creeper) only ignites a
/// fuse and passive mobs never attack.
#[must_use]
pub const fn mob_attack_damage(kind: MobKind) -> i32 {
    match kind {
        MobKind::Zombie => 5,
        // `fr`/`cn` keep the `gz` constructor damage; `gb` only ignites a fuse.
        MobKind::Skeleton | MobKind::Spider => 2,
        MobKind::Creeper | MobKind::Pig | MobKind::Sheep | MobKind::Chicken | MobKind::Cow => 0,
    }
}

fn validate_pose(position: [f64; 3], bbox: Aabb) -> Result<(), CombatError> {
    if !position.iter().all(|value| value.is_finite())
        || !bbox
            .min
            .iter()
            .chain(bbox.max.iter())
            .all(|v| v.is_finite())
        || (0..3).any(|axis| bbox.min[axis] > bbox.max[axis])
    {
        return Err(CombatError::InvalidMobBox);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mob_box(position: [f64; 3]) -> Aabb {
        Aabb::new(
            [position[0] - 0.3, position[1], position[2] - 0.3],
            [position[0] + 0.3, position[1] + 1.8, position[2] + 0.3],
        )
    }

    fn ray(origin: [f64; 3], direction: [f64; 3]) -> AttackRay {
        AttackRay::new(origin, direction).unwrap()
    }

    fn attack(ray: AttackRay, reach: f32, held_item: Option<u16>, falling: bool) -> PlayerAttack {
        PlayerAttack {
            ray,
            reach,
            held_item,
            falling,
        }
    }

    fn state_with(kind: MobKind, position: [f64; 3]) -> (MobCombatState, usize) {
        let mut state = MobCombatState::new();
        let index = state
            .add_mob(kind, position, mob_box(position), MOB_MAX_HEALTH)
            .unwrap();
        (state, index)
    }

    #[test]
    fn native_reach_formula_matches_px_bytecode() {
        assert_eq!(entity_reach(BLOCK_REACH, None, false).unwrap(), 3.0);
        assert_eq!(entity_reach(BLOCK_REACH, Some(2.5), false).unwrap(), 2.5);
        assert_eq!(entity_reach(BLOCK_REACH, Some(4.0), false).unwrap(), 3.0);
        // Creative overwrites the entity reach regardless of the block hit.
        assert_eq!(entity_reach(BLOCK_REACH, Some(1.0), true).unwrap(), 32.0);
        assert_eq!(entity_reach(BLOCK_REACH, None, true).unwrap(), 32.0);
        assert_eq!(
            entity_reach(f32::NAN, None, false),
            Err(CombatError::InvalidReach)
        );
        assert_eq!(
            entity_reach(-1.0, None, false),
            Err(CombatError::InvalidReach)
        );
        assert_eq!(
            entity_reach(BLOCK_REACH, Some(f32::INFINITY), false),
            Err(CombatError::InvalidReach)
        );
        assert_eq!(
            AttackRay::new([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]),
            Err(CombatError::InvalidRay)
        );
        assert_eq!(
            AttackRay::new([0.0; 3], [0.0; 3]),
            Err(CombatError::InvalidRay)
        );
    }

    #[test]
    fn player_attack_picks_nearest_mob_along_the_ray_and_misses() {
        let mut state = MobCombatState::new();
        state
            .add_mob(
                MobKind::Zombie,
                [2.0, 0.0, 0.0],
                mob_box([2.0, 0.0, 0.0]),
                20,
            )
            .unwrap();
        state
            .add_mob(MobKind::Pig, [1.0, 0.0, 0.0], mob_box([1.0, 0.0, 0.0]), 20)
            .unwrap();
        let mut rng = JavaRandom::new(0);
        let outcome = state
            .player_attack(
                attack(ray([0.0, 0.9, 0.0], [1.0, 0.0, 0.0]), 3.0, None, false),
                &mut rng,
            )
            .unwrap();
        // Nearest hit (index 1), not insertion order.
        assert_eq!(outcome.target, Some(1));
        assert!(outcome.hit);
        assert_eq!(outcome.damage, 1);

        let before = state.clone();
        let miss = state
            .player_attack(
                attack(ray([0.0, 0.9, 0.0], [0.0, 0.0, 1.0]), 3.0, None, false),
                &mut rng,
            )
            .unwrap();
        assert_eq!(miss.target, None);
        assert!(!miss.hit);
        assert!(!miss.died);
        assert!(miss.drop_ids.is_empty());
        assert_eq!(state, before, "a miss must not change the state");

        // Mobs behind the eye are not hit by a forward ray.
        let miss = state
            .player_attack(
                attack(ray([0.0, 0.9, 0.0], [-1.0, 0.0, 0.0]), 3.0, None, false),
                &mut rng,
            )
            .unwrap();
        assert_eq!(miss.target, None);

        // An eye inside a mob box wins at distance zero.
        let outcome = state
            .player_attack(
                attack(ray([2.0, 0.9, 0.0], [0.0, 0.0, 1.0]), 3.0, None, false),
                &mut rng,
            )
            .unwrap();
        assert_eq!(outcome.target, Some(0));
    }

    #[test]
    fn hurt_cooldown_blocks_repeat_damage_until_the_native_half_gate() {
        let (mut state, index) = state_with(MobKind::Zombie, [0.0; 3]);
        let mut rng = JavaRandom::new(3);
        let ray = ray([-2.0, 0.9, 0.0], [1.0, 0.0, 0.0]);
        let first = state
            .player_attack(attack(ray, 3.0, None, false), &mut rng)
            .unwrap();
        assert!(first.hit);
        assert_eq!(state.mob(index).unwrap().health, 19);
        assert_eq!(state.mob(index).unwrap().hurt_cooldown, 20);
        let rng_after_first = rng;

        let blocked = state
            .player_attack(attack(ray, 3.0, None, false), &mut rng)
            .unwrap();
        assert!(!blocked.hit);
        assert_eq!(blocked.damage, 0);
        assert_eq!(state.mob(index).unwrap().health, 19);
        assert_eq!(rng, rng_after_first, "blocked attacks consume no RNG");

        // Native gate is `by > E/2`, so at exactly 10 it is open again.
        for _ in 0..10 {
            state.tick();
        }
        assert_eq!(state.mob(index).unwrap().hurt_cooldown, 10);
        assert_eq!(state.mob(index).unwrap().age, 10);
        let second = state
            .player_attack(attack(ray, 3.0, None, false), &mut rng)
            .unwrap();
        assert!(second.hit);
        assert_eq!(state.mob(index).unwrap().health, 18);

        // During the cooldown a stronger hit only chips past `recent_damage`.
        let chip = state
            .player_attack(attack(ray, 3.0, Some(256), false), &mut rng)
            .unwrap();
        assert!(chip.hit);
        assert_eq!(chip.health_after, 16); // 18 - (3 - 1)
        let blocked = state
            .player_attack(attack(ray, 3.0, None, false), &mut rng)
            .unwrap();
        assert!(!blocked.hit);
        assert_eq!(state.mob(index).unwrap().health, 16);
    }

    #[test]
    fn death_at_exactly_zero_spawns_every_native_drop_id() {
        for kind in MobKind::ALL {
            let (mut state, index) = state_with(kind, [4.0, 2.0, -4.0]);
            state.mobs[index].health = 1;
            let mut rng = JavaRandom::new(11);
            let mut expected_rng = rng;
            for _ in 0..4 {
                expected_rng.next_double();
            }
            let outcome = state
                .player_attack(
                    attack(
                        ray([4.0, 2.9, -4.0 - 2.0], [0.0, 0.0, 1.0]),
                        3.0,
                        None,
                        false,
                    ),
                    &mut rng,
                )
                .unwrap();
            assert_eq!(outcome.health_after, 0, "{kind:?}");
            assert!(outcome.died, "{kind:?}");
            assert_eq!(outcome.drop_ids, vec![kind.drop_item_id()], "{kind:?}");
            assert!(state.mob(index).unwrap().dead);
            assert_eq!(state.drops().len(), 1);
            let drop = &state.drops()[0];
            assert_eq!(drop.stack.id(), kind.drop_item_id() as u16);
            assert_eq!(drop.stack.count(), 1);
            assert_eq!(drop.entity.tick.pickup_delay, DROP_PICKUP_DELAY);
            assert_eq!(drop.entity.motion.position, [4.0, 2.0, -4.0]);
            assert_eq!(rng, expected_rng, "four Math.random draws per drop");

            // Direct death is idempotent only in the sense that it rejects.
            assert_eq!(
                state.death_and_drops(index, &mut rng),
                Err(CombatError::MobAlreadyDead(index))
            );
            assert_eq!(state.drops().len(), 1);
            let drained = state.drain_drops();
            assert_eq!(drained.len(), 1);
            assert!(state.drops().is_empty());
        }
    }

    #[test]
    fn death_and_drops_rejects_unknown_indices_atomically() {
        let mut state = MobCombatState::new();
        let mut rng = JavaRandom::new(5);
        let rng_before = rng;
        assert_eq!(
            state.death_and_drops(0, &mut rng),
            Err(CombatError::UnknownMob(0))
        );
        assert_eq!(rng, rng_before);
        assert!(state.drops().is_empty());
    }

    #[test]
    fn monster_attack_obeys_radius_range_and_cooldown() {
        let (mut state, index) = state_with(MobKind::Zombie, [0.0; 3]);
        // Outside the 16-block follow range.
        let far = state.mob_tick_attack(index, [17.0, 0.0, 0.0], 20).unwrap();
        assert!(!far.targeted);
        assert!(!far.attacked);
        assert_eq!(far.damage, 0);
        // Inside the follow range but outside the 2.0 melee gate.
        let reachable = state.mob_tick_attack(index, [15.0, 0.0, 0.0], 20).unwrap();
        assert!(reachable.targeted);
        assert!(!reachable.attacked);
        assert_eq!(reachable.damage, 0);
        // Native melee.
        let hit = state.mob_tick_attack(index, [1.5, 0.0, 0.0], 20).unwrap();
        assert!(hit.targeted && hit.attacked);
        assert_eq!(hit.damage, 5);
        assert_eq!(hit.cooldown_after, ATTACK_COOLDOWN);
        assert_eq!(state.mob(index).unwrap().attack_cooldown, 20);
        assert!(hit.events.iter().any(|event| event == "sound:random.hurt"));
        // Cooldown blocks the immediate repeat.
        let blocked = state.mob_tick_attack(index, [1.5, 0.0, 0.0], 20).unwrap();
        assert!(!blocked.attacked);
        assert_eq!(blocked.damage, 0);
        for _ in 0..20 {
            state.tick();
        }
        let again = state.mob_tick_attack(index, [1.5, 0.0, 0.0], 20).unwrap();
        assert!(again.attacked);
        assert_eq!(again.damage, 5);
        // A dead or passive mob never attacks.
        state.mobs[index].dead = true;
        assert!(
            !state
                .mob_tick_attack(index, [1.5, 0.0, 0.0], 20)
                .unwrap()
                .attacked
        );
        let (mut pigs, pig) = state_with(MobKind::Pig, [0.0; 3]);
        let pig_tick = pigs.mob_tick_attack(pig, [1.0, 0.0, 0.0], 20).unwrap();
        assert!(!pig_tick.targeted);
        assert!(!pig_tick.attacked);
        // Invalid inputs are rejected atomically.
        let before = state.clone();
        assert_eq!(
            state.mob_tick_attack(index, [f64::NAN, 0.0, 0.0], 20),
            Err(CombatError::InvalidPlayerPosition)
        );
        assert_eq!(
            state.mob_tick_attack(index, [1.0, 0.0, 0.0], -1),
            Err(CombatError::InvalidPlayerHealth)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn creeper_fuse_sets_cooldown_without_melee_damage() {
        let (mut state, index) = state_with(MobKind::Creeper, [0.0; 3]);
        let tick = state.mob_tick_attack(index, [0.5, 0.0, 0.0], 20).unwrap();
        assert!(tick.attacked);
        assert_eq!(tick.damage, 0);
        assert_eq!(tick.cooldown_after, ATTACK_COOLDOWN);
        assert!(tick.events.iter().any(|event| event == "sound:random.fuse"));
        assert_eq!(mob_attack_damage(MobKind::Zombie), 5);
        assert_eq!(mob_attack_damage(MobKind::Creeper), 0);
    }

    #[test]
    fn invalid_inputs_are_rejected_without_state_or_rng_changes() {
        let (mut state, _) = state_with(MobKind::Sheep, [0.0; 3]);
        let mut rng = JavaRandom::new(9);
        let before = state.clone();
        let rng_before = rng;
        let ray = ray([-2.0, 0.9, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(
            state.player_attack(attack(ray, f32::NAN, None, false), &mut rng),
            Err(CombatError::InvalidReach)
        );
        assert_eq!(
            state.player_attack(attack(ray, 3.0, Some(360), false), &mut rng),
            Err(CombatError::InvalidHeldItem(360))
        );
        assert_eq!(state, before);
        assert_eq!(rng, rng_before);

        assert_eq!(
            state.add_mob(MobKind::Pig, [f64::NAN; 3], mob_box([0.0; 3]), 20),
            Err(CombatError::InvalidMobBox)
        );
        assert_eq!(
            state.add_mob(MobKind::Pig, [0.0; 3], mob_box([0.0; 3]), 0),
            Err(CombatError::InvalidHealth)
        );
        assert_eq!(state.mobs().len(), 1);
        assert_eq!(
            state.set_mob_pose(7, [0.0; 3], mob_box([0.0; 3])),
            Err(CombatError::UnknownMob(7))
        );
        assert_eq!(
            state.mob_tick_attack(7, [0.0; 3], 20),
            Err(CombatError::UnknownMob(7))
        );
    }
}
