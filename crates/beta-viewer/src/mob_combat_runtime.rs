//! ENTITIES-003 A02: viewer bridge between the accepted synthetic mob runtime
//! and the pure ENTITIES-003 combat state.
//!
//! The bridge keeps a stable combat entry per in-scope mob kind, syncs the
//! accepted `mob_runtime` positions into the pure model, routes left-click
//! attacks, and collects mob melee damage for the accepted survival path
//! (`armor_runtime::ArmorRuntime::apply_damage`). It never damps or reimplements
//! that path. Dead mobs are hidden by the caller and their drops are handed to
//! the accepted `item_entities` runtime. No save is written.

use beta_core::{
    entities::registry::MobKind,
    entities_combat::{
        AttackRay, CombatError, MOB_MAX_HEALTH, MobCombatState, PlayerAttack, PlayerAttackOutcome,
    },
    geometry::Aabb,
    item_entities::DroppedItem,
    java_random::JavaRandom,
};

/// One mob's current scene pose, copied from the accepted mob runtime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobPose {
    pub kind: MobKind,
    pub position: [f64; 3],
    pub bbox: Aabb,
}

/// Damage and events produced by one 20 Hz combat tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MobAttackTick {
    /// Accepted ENTITIES-001 decision events, in mob order.
    pub events: Vec<String>,
    /// Total raw melee damage to feed into the survival path.
    pub damage: i32,
    /// Number of mobs whose melee decision produced damage.
    pub attackers: usize,
}

/// Bounded viewer-side mob combat runtime.
#[derive(Debug, Clone)]
pub struct MobCombatRuntime {
    combat: MobCombatState,
    rng: JavaRandom,
    /// Registration order; a combat entry's index is its position here.
    registered: Vec<MobKind>,
}

impl MobCombatRuntime {
    /// Creates the runtime with one explicit, deterministic Java RNG stream
    /// for drop spawning (the native side uses `Math.random()`).
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self {
            combat: MobCombatState::new(),
            rng: JavaRandom::new(seed),
            registered: Vec::new(),
        }
    }

    fn index_of(&self, kind: MobKind) -> Option<usize> {
        self.registered
            .iter()
            .position(|candidate| *candidate == kind)
    }

    /// Registers one mob at its initial pose; re-registering a kind only
    /// updates its pose. Failure leaves the registration list unchanged.
    pub fn register(&mut self, pose: MobPose, max_health: i32) -> Result<(), CombatError> {
        if let Some(index) = self.index_of(pose.kind) {
            return self.combat.set_mob_pose(index, pose.position, pose.bbox);
        }
        let index = self
            .combat
            .add_mob(pose.kind, pose.position, pose.bbox, max_health)?;
        debug_assert_eq!(index, self.registered.len());
        self.registered.push(pose.kind);
        Ok(())
    }

    /// Syncs current poses; a registered kind missing from the scene is
    /// retired without drops (the accepted runtime already removed it).
    pub fn sync(&mut self, poses: &[MobPose]) -> Result<(), CombatError> {
        for kind in self.registered.clone() {
            let index = self.index_of(kind).expect("registered kind has an index");
            if let Some(pose) = poses.iter().find(|pose| pose.kind == kind) {
                self.combat.set_mob_pose(index, pose.position, pose.bbox)?;
            } else {
                self.combat.retire_mob(index)?;
            }
        }
        Ok(())
    }

    /// True once the mob was killed or retired; the caller hides it.
    #[must_use]
    pub fn is_dead(&self, kind: MobKind) -> bool {
        self.index_of(kind)
            .and_then(|index| self.combat.mob(index))
            .is_some_and(|mob| mob.dead)
    }

    /// Current health of a registered mob.
    #[allow(dead_code)] // read by the focused runtime tests
    #[must_use]
    pub fn health(&self, kind: MobKind) -> Option<i32> {
        self.index_of(kind)
            .and_then(|index| self.combat.mob(index))
            .map(|mob| mob.health)
    }

    /// Routes one left-click attack through the pure combat state.
    pub fn attack(
        &mut self,
        ray: AttackRay,
        reach: f32,
        held_item: Option<u16>,
        falling: bool,
    ) -> Result<PlayerAttackOutcome, CombatError> {
        self.combat.player_attack(
            PlayerAttack {
                ray,
                reach,
                held_item,
                falling,
            },
            &mut self.rng,
        )
    }

    /// Ticks one 20 Hz combat step: ages timers, syncs poses, then lets every
    /// monster run the accepted target/attack decisions in registration order.
    pub fn tick(
        &mut self,
        poses: &[MobPose],
        player_position: [f64; 3],
        player_health: i32,
    ) -> Result<MobAttackTick, CombatError> {
        self.combat.tick();
        self.sync(poses)?;
        let mut tick = MobAttackTick::default();
        if player_health <= 0 {
            return Ok(tick);
        }
        let mut remaining = player_health;
        for index in 0..self.registered.len() {
            let outcome = self
                .combat
                .mob_tick_attack(index, player_position, remaining)?;
            tick.events.extend(outcome.events);
            if outcome.damage > 0 {
                tick.attackers += 1;
                tick.damage = tick.damage.saturating_add(outcome.damage);
                remaining = remaining.saturating_sub(outcome.damage);
            }
        }
        Ok(tick)
    }

    /// Hands every spawned drop entity to the caller's accepted item runtime.
    pub fn take_drops(&mut self) -> Vec<DroppedItem> {
        self.combat.drain_drops()
    }
}

impl Default for MobCombatRuntime {
    fn default() -> Self {
        Self::new(0)
    }
}

/// The viewer's uniform mob maximum health (`ls.E = 20`).
pub const VIEWER_MOB_MAX_HEALTH: i32 = MOB_MAX_HEALTH;
