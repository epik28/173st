//! Pure Beta 1.7.3 player damage, death, equipment-drop, timer, respawn and
//! game-over screen state machine.
//!
//! This is a bounded model of the pinned client methods `gs.a(sn,int)`,
//! `ls.a(sn,int)`, `gs.b(int)`, `ls.b(int)`, `gs.b(sn)`, `ls.U()`, `gs.K()`,
//! `gs.a(fd,br)`, `ve.f(fd,iiii)`, `Minecraft.a(boolean,int)`,
//! `Minecraft.a(da)`, `dc.p_()` and `ch.a(ke)`, in the synthetic
//! environments recorded by the frozen SURVIVAL-001-C02 corpus:
//!
//! * the world is not remote, difficulty 3, spawn point `(0,64,0)`, and the
//!   chunk provider is the synthetic provider (no chunk store, no save);
//! * the old player starts at `(0.5,64,0.5)` with yaw/pitch 0 and sizes
//!   `0.6 x 1.8`, eye height `1.62`; its `java.util.Random` is seeded with
//!   `0xC02` as in the oracle;
//! * the attacker is a player at `(5,64,0)`, so the difficulty adjustment
//!   for mob/projectile attackers in `gs.a` never applies, and the
//!   knockback direction does not take the `Math.random` branch used when
//!   attacker and victim coincide in XZ. Such attackers are rejected
//!   before any mutation;
//! * water, drowning and splash branches of `ls.U()`/`sn.U()` are not
//!   taken by that synthetic world (its material and solid queries answer
//!   false outside the single configured bed cell), so they emit nothing
//!   and consume no randomness. The one random draw `ls.U()` always makes
//!   before its timers -- `nextInt(1000)` for the ambient-sound counter,
//!   whose sound name is null for a player -- is modelled explicitly.
//!
//! Event order is deterministic and matches the native call order:
//! stat, armor reduction (with armor-break stats inside it), health
//! subtraction, hurt particles/sound, then death and its drops. Death
//! drops inventory slots 0..35 then armor slots 0..3; the equipment drop
//! (`gs.K()`) drops only the cursor, through container `d` then `e`.

use std::{error::Error, fmt};

use crate::armor_equipment;
use crate::items::{DamageHolder, ItemStack};
use crate::java_random::JavaRandom;

/// Seed of the synthetic player's `java.util.Random` in the C02 oracle.
pub const PLAYER_RANDOM_SEED: i64 = 0xC02;
/// `jl.x` (stat.damageTaken).
pub const STAT_DAMAGE_TAKEN: i32 = 2021;
/// `jl.y` (stat.deaths).
pub const STAT_DEATHS: i32 = 2022;
/// `jl.A` (stat.playerKills).
pub const STAT_PLAYER_KILLS: i32 = 2024;
/// `jl.v` (stat.drop).
pub const STAT_DROP: i32 = 2011;
/// `jl.F[id]` base index (stat.breakItem.*).
pub const STAT_BREAK_ITEM_BASE: i32 = 16_973_824;
/// Block ID of the bed (`uu.T.bn`) used by `gs.a(fd,br)`.
pub const BED_BLOCK_ID: i32 = 26;
/// Synthetic screen size reported by `da.a` for a custom screen.
pub const SCREEN_WIDTH: i32 = 854;
pub const SCREEN_HEIGHT: i32 = 480;
/// Largest death-time over which `ls.U()` still only counts.
pub const DEATH_TIME_MAX_ITEMS: i32 = 20;

const MAX_HEALTH_VALUE: i32 = 100;
const MAX_TIMER_VALUE: i32 = 1000;
const MAX_DEATH_TIME_VALUE: i32 = 10_000;
const MAX_AMOUNT: i32 = 100;
const MAX_COORD: i32 = 30_000_000;

/// Who a recorded stat/role refers to in the synthetic oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerRole {
    Old,
    Attacker,
    New,
}

impl PlayerRole {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Old => "old",
            Self::Attacker => "attacker",
            Self::New => "new",
        }
    }
}

/// Current GUI screen of the synthetic `Minecraft` object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    None,
    /// Native `ch` game-over screen.
    GameOver,
    /// The spy screen used by the `screen_arg` corpus case.
    Custom,
}

impl Screen {
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "null",
            Self::GameOver => "ch",
            Self::Custom => "SpyScreen",
        }
    }
}

/// Minimal `Minecraft` session state the death/respawn flow observes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeathSession {
    pub screen: Screen,
}

/// Synthetic world facts (`SpyWorld` in the oracle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathWorld {
    /// Spawn point returned by `fd.u()`.
    pub spawn_point: (i32, i32, i32),
    /// World difficulty `fd.q`; the oracle uses 3.
    pub difficulty: i32,
    /// The single configured bed cell, if any.
    pub bed_cell: Option<(i32, i32, i32)>,
    /// Whether `fd.a(bed)` reports the bed block for that cell.
    pub bed_block_valid: bool,
}

impl Default for DeathWorld {
    fn default() -> Self {
        Self {
            spawn_point: (0, 64, 0),
            difficulty: 3,
            bed_cell: None,
            bed_block_valid: false,
        }
    }
}

impl DeathWorld {
    pub fn new(
        spawn_point: (i32, i32, i32),
        difficulty: i32,
        bed_cell: Option<(i32, i32, i32)>,
        bed_block_valid: bool,
    ) -> Result<Self, DeathError> {
        let world = Self {
            spawn_point,
            difficulty,
            bed_cell,
            bed_block_valid,
        };
        world.validate().map(|()| world)
    }

    fn validate(&self) -> Result<(), DeathError> {
        check_range("difficulty", self.difficulty, 0, 3)?;
        check_spawn_coord(self.spawn_point)?;
        if let Some((x, y, z)) = self.bed_cell {
            check_coord("bed x", x)?;
            check_range("bed y", y, 0, 255)?;
            check_coord("bed z", z)?;
        }
        Ok(())
    }

    fn block_id_at(&self, x: i32, y: i32, z: i32) -> i32 {
        if self.bed_cell == Some((x, y, z)) && self.bed_block_valid {
            BED_BLOCK_ID
        } else {
            0
        }
    }

    fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        let _ = x;
        let _ = z;
        match self.bed_cell {
            Some((_, bed_y, _)) => self.bed_block_valid && y < bed_y,
            None => false,
        }
    }

    fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        self.block_id_at(x, y, z) == 0
    }
}

/// The synthetic attacker player of the oracle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attacker {
    pub position: (f64, f64, f64),
    pub is_player: bool,
    /// Native `ls.T` score added in `attacker.c(target, T)`; the oracle
    /// allocates the attacker with `T = 0`, so no score is gained.
    pub score: i32,
}

impl Attacker {
    pub const fn oracle_default() -> Self {
        Self {
            position: (5.0, 64.0, 0.0),
            is_player: true,
            score: 0,
        }
    }
}

/// Scalar initialization of one synthetic player (one corpus input row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerInit {
    pub health: i32,
    pub max_health: i32,
    pub hurt_resistant: i32,
    pub last_damage: i32,
    pub hurt_time: i32,
    pub attack_time: i32,
    pub death_time: i32,
    pub armor: [Option<ItemStack>; 4],
    pub inventory: [Option<ItemStack>; 36],
    pub cursor: Option<ItemStack>,
    pub bed: Option<(i32, i32, i32)>,
    pub dimension: i32,
}

impl PlayerInit {
    fn validate(&self) -> Result<(), DeathError> {
        check_range("health", self.health, -100, MAX_HEALTH_VALUE)?;
        check_range("max_health", self.max_health, 1, MAX_HEALTH_VALUE)?;
        if self.health > self.max_health {
            return Err(DeathError::HealthExceedsMax {
                health: self.health,
                max_health: self.max_health,
            });
        }
        check_range("hurt_resistant", self.hurt_resistant, 0, MAX_TIMER_VALUE)?;
        check_range("last_damage", self.last_damage, -100, MAX_HEALTH_VALUE)?;
        check_range("hurt_time", self.hurt_time, 0, MAX_TIMER_VALUE)?;
        check_range("attack_time", self.attack_time, 0, MAX_TIMER_VALUE)?;
        check_range("death_time", self.death_time, 0, MAX_DEATH_TIME_VALUE)?;
        check_range("dimension", self.dimension, -1, 1)?;
        if let Some((x, y, z)) = self.bed {
            check_coord("bed x", x)?;
            check_range("bed y", y, 0, 255)?;
            check_coord("bed z", z)?;
        }
        Ok(())
    }
}

/// Rejected death/respawn input or operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeathError {
    OutOfRange {
        field: &'static str,
        value: i32,
        low: i32,
        high: i32,
    },
    HealthExceedsMax {
        health: i32,
        max_health: i32,
    },
    NonFinitePosition,
    AttackerTooClose,
    DeathTimeOverflow,
    InvalidBound(i32),
}

impl fmt::Display for DeathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange {
                field,
                value,
                low,
                high,
            } => write!(f, "{field} {value} is outside {low}..={high}"),
            Self::HealthExceedsMax { health, max_health } => {
                write!(f, "health {health} exceeds max_health {max_health}")
            }
            Self::NonFinitePosition => write!(f, "entity position is not finite"),
            Self::AttackerTooClose => {
                write!(f, "attacker coincides with victim in XZ")
            }
            Self::DeathTimeOverflow => write!(f, "death_time overflow"),
            Self::InvalidBound(bound) => {
                write!(f, "random bound {bound} is not positive")
            }
        }
    }
}

impl Error for DeathError {}

fn check_range(field: &'static str, value: i32, low: i32, high: i32) -> Result<(), DeathError> {
    if (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(DeathError::OutOfRange {
            field,
            value,
            low,
            high,
        })
    }
}

fn check_coord(field: &'static str, value: i32) -> Result<(), DeathError> {
    check_range(field, value, -MAX_COORD, MAX_COORD)
}

fn check_spawn_coord(point: (i32, i32, i32)) -> Result<(), DeathError> {
    check_coord("spawn x", point.0)?;
    check_range("spawn y", point.1, -2048, 2048)?;
    check_coord("spawn z", point.2)
}

/// `java.util.Random` plus its cached polar-method spare, as used by
/// `Random.nextGaussian()` (which uses `StrictMath.log`/`StrictMath.sqrt`).
#[derive(Debug, Clone, PartialEq)]
struct GaussianRandom {
    rng: JavaRandom,
    spare: Option<f64>,
}

impl GaussianRandom {
    fn new(seed: i64) -> Self {
        Self {
            rng: JavaRandom::new(seed),
            spare: None,
        }
    }

    fn next_float(&mut self) -> f32 {
        self.rng.next_float()
    }

    fn next_int_bound(&mut self, bound: i32) -> Result<i32, DeathError> {
        self.rng
            .next_int_bound(bound)
            .map_err(|_| DeathError::InvalidBound(bound))
    }

    fn next_double(&mut self) -> f64 {
        self.rng.next_double()
    }

    fn next_gaussian(&mut self) -> f64 {
        if let Some(value) = self.spare.take() {
            return value;
        }
        let (v1, v2, s) = loop {
            let a = 2.0 * self.next_double() - 1.0;
            let b = 2.0 * self.next_double() - 1.0;
            let sum = a * a + b * b;
            if sum < 1.0 && sum != 0.0 {
                break (a, b, sum);
            }
        };
        let multiplier = (-2.0 * strict_log(s) / s).sqrt();
        self.spare = Some(v2 * multiplier);
        v1 * multiplier
    }
}

/// fdlibm `e_log.c`, the algorithm behind `StrictMath.log`. The constants
/// are constructed from their documented hexadecimal bit patterns so the
/// double rounding of the polynomial is reproduced exactly.
fn strict_log(x: f64) -> f64 {
    const LN2_HI: u64 = 0x3fe6_2e42_fee0_0000;
    const LN2_LO: u64 = 0x3dea_39ef_3579_3c76;
    const TWO54: u64 = 0x4350_0000_0000_0000;
    const LG1: u64 = 0x3fe5_5555_5555_5593;
    const LG2: u64 = 0x3fd9_9999_9997_fa04;
    const LG3: u64 = 0x3fd2_4924_9422_9359;
    const LG4: u64 = 0x3fcc_71c5_1d8e_78af;
    const LG5: u64 = 0x3fc7_4664_96cb_03de;
    const LG6: u64 = 0x3fc3_9a09_d078_c69f;
    const LG7: u64 = 0x3fc2_f112_df3e_5244;
    let ln2_hi = f64::from_bits(LN2_HI);
    let ln2_lo = f64::from_bits(LN2_LO);
    let two54 = f64::from_bits(TWO54);
    let lg1 = f64::from_bits(LG1);
    let lg2 = f64::from_bits(LG2);
    let lg3 = f64::from_bits(LG3);
    let lg4 = f64::from_bits(LG4);
    let lg5 = f64::from_bits(LG5);
    let lg6 = f64::from_bits(LG6);
    let lg7 = f64::from_bits(LG7);

    let bits = x.to_bits();
    let mut hx = (bits >> 32) as u32;
    let lx = bits as u32;
    let mut k: i32 = 0;
    let mut x = x;
    if (hx as i32) < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) | lx) == 0 {
            return -two54 / 0.0;
        }
        if (hx as i32) < 0 {
            return f64::NAN;
        }
        k -= 54;
        x *= two54;
        hx = (x.to_bits() >> 32) as u32;
    }
    if (hx as i32) >= 0x7ff0_0000 {
        return x + x;
    }
    k += ((hx as i32) >> 20) - 1023;
    hx &= 0x000f_ffff;
    let i = (hx.wrapping_add(0x95f64)) & 0x0010_0000;
    let high = hx | (i ^ 0x3ff0_0000);
    x = f64::from_bits(((u64::from(high)) << 32) | u64::from(lx));
    k += (i >> 20) as i32;
    let f = x - 1.0;
    if (0x000f_ffff & (2u32.wrapping_add(hx))) < 3 {
        if f == 0.0 {
            if k == 0 {
                return 0.0;
            }
            let dk = f64::from(k);
            return dk * ln2_hi + dk * ln2_lo;
        }
        let r = f * f * (0.5 - 0.333_333_333_333_333_3 * f);
        if k == 0 {
            return f - r;
        }
        let dk = f64::from(k);
        return dk * ln2_hi - ((r - dk * ln2_lo) - f);
    }
    let s = f / (2.0 + f);
    let dk = f64::from(k);
    let z = s * s;
    let i_branch = (hx as i32).wrapping_sub(0x6147a);
    let w = z * z;
    let j_branch = 0x6b851i32.wrapping_sub(hx as i32);
    let t1 = w * (lg2 + w * (lg4 + w * lg6));
    let t2 = z * (lg1 + w * (lg3 + w * (lg5 + w * lg7)));
    let r = t2 + t1;
    if (i_branch | j_branch) > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (hfsq - s * (hfsq + r))
        } else {
            dk * ln2_hi - ((hfsq - (s * (hfsq + r) + dk * ln2_lo)) - f)
        }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * ln2_hi - ((s * (f - r) - dk * ln2_lo) - f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InitialTemplate {
    health: i32,
    max_health: i32,
    hurt_resistant: i32,
    last_damage: i32,
    hurt_time: i32,
    attack_time: i32,
    death_time: i32,
}

/// Bounded synthetic player state (`dc` in the corpus).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerState {
    pub health: i32,
    pub prev_health: i32,
    pub max_health: i32,
    pub hurt_resistant_time: i32,
    pub last_damage: i32,
    pub hurt_time: i32,
    /// `ls.ab`: hurt-time value set together with `hurt_time` by damage;
    /// plain ticks only decrease `hurt_time`.
    pub hurt_time_max: i32,
    pub attack_time: i32,
    pub death_time: i32,
    pub dead: bool,
    pub removed: bool,
    /// `gs.bO`, the fractional armor remainder.
    pub armor_remainder: i32,
    pub dimension: i32,
    pub position: (f64, f64, f64),
    pub bed: Option<(i32, i32, i32)>,
    pub yaw: f32,
    pub pitch: f32,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    /// Entity ID (`sn.aD`) carried across respawn; 0 in the corpus.
    pub entity_id: i32,
    /// `ls.T`, score handed to the attacker on death; 0 in the corpus.
    pub attack_strength: i32,
    pub inventory: [Option<ItemStack>; 36],
    pub armor: [Option<ItemStack>; 4],
    pub cursor: Option<ItemStack>,
    rng: GaussianRandom,
    ambient_counter: i32,
    initial: InitialTemplate,
    last_drop_motion: (f64, f64, f64),
}

impl PlayerState {
    pub fn new(init: PlayerInit) -> Result<Self, DeathError> {
        init.validate()?;
        Ok(Self {
            health: init.health,
            prev_health: init.health,
            max_health: init.max_health,
            hurt_resistant_time: init.hurt_resistant,
            last_damage: init.last_damage,
            hurt_time: init.hurt_time,
            hurt_time_max: init.hurt_time,
            attack_time: init.attack_time,
            death_time: init.death_time,
            dead: false,
            removed: false,
            armor_remainder: 0,
            dimension: init.dimension,
            position: (0.5, 64.0, 0.5),
            bed: init.bed,
            yaw: 0.0,
            pitch: 0.0,
            width: 0.6,
            height: 1.8,
            eye_height: 1.62,
            entity_id: 0,
            attack_strength: 0,
            inventory: init.inventory,
            armor: init.armor,
            cursor: init.cursor,
            rng: GaussianRandom::new(PLAYER_RANDOM_SEED),
            ambient_counter: 0,
            initial: InitialTemplate {
                health: init.health,
                max_health: init.max_health,
                hurt_resistant: init.hurt_resistant,
                last_damage: init.last_damage,
                hurt_time: init.hurt_time,
                attack_time: init.attack_time,
                death_time: init.death_time,
            },
            last_drop_motion: (0.0, 0.0, 0.0),
        })
    }
}

/// Ordered events of one damage application.
#[derive(Debug, Clone, PartialEq)]
pub struct DamageOutcome {
    pub accepted: bool,
    pub events: Vec<DeathEvent>,
}

/// Ordered outcome of a respawn transition.
#[derive(Debug, Clone, PartialEq)]
pub struct RespawnOutcome {
    pub player: PlayerState,
    pub events: Vec<DeathEvent>,
}

/// One observable native call/effect, in corpus order.
#[derive(Debug, Clone, PartialEq)]
pub enum DeathEvent {
    DamageBegin {
        amount: i32,
        health: i32,
        hurt_resistant: i32,
        last_damage: i32,
        death_time: i32,
        dead: bool,
    },
    DamageEnd {
        result: bool,
        health: i32,
        hurt_resistant: i32,
        last_damage: i32,
        death_time: i32,
        dead: bool,
        removed: bool,
        prev_health: i32,
    },
    ArmorBegin {
        amount: i32,
        health: i32,
        remainder: i32,
        points: i32,
        armor: [Option<ItemStack>; 4],
    },
    ArmorEnd {
        health: i32,
        remainder: i32,
        armor: [Option<ItemStack>; 4],
    },
    DeathBegin {
        health: i32,
        death_time: i32,
        dead: bool,
        removed: bool,
        source: PlayerRole,
    },
    DeathEnd {
        health: i32,
        death_time: i32,
        dead: bool,
        removed: bool,
        inventory: Box<[Option<ItemStack>; 36]>,
        armor: [Option<ItemStack>; 4],
        cursor: Option<ItemStack>,
    },
    Stat {
        index: i32,
        amount: i32,
        role: PlayerRole,
    },
    AttackerHurt {
        amount: i32,
        target: PlayerRole,
    },
    AttackerSee {
        target: PlayerRole,
    },
    WorldParticles {
        particle_type: i32,
    },
    WorldSound {
        name: &'static str,
        volume: f32,
        pitch: f32,
    },
    WorldSpawn {
        item: ItemStack,
    },
    WorldParticle {
        x: f64,
        y: f64,
        z: f64,
        dx: f64,
        dy: f64,
        dz: f64,
    },
    ContainerDrop {
        name: char,
        cursor: Option<ItemStack>,
    },
    EquipmentBegin {
        cursor: Option<ItemStack>,
        removed: bool,
    },
    EquipmentEnd {
        cursor: Option<ItemStack>,
        removed: bool,
    },
    RespawnRequest {
        keep_bed: bool,
        dimension: i32,
    },
    RespawnDone {
        role: PlayerRole,
        health: i32,
        screen: Screen,
    },
    RespawnButtonBegin {
        screen: Screen,
    },
    RespawnButtonEnd {
        screen: Screen,
    },
    BedQuery {
        bed: Option<(i32, i32, i32)>,
    },
    BedSet {
        bed: Option<(i32, i32, i32)>,
    },
    PlayerMessage {
        text: &'static str,
    },
    WorldSpawnPoint {
        x: i32,
        y: i32,
        z: i32,
    },
    WorldProvider {
        class: &'static str,
    },
    ChunkLoad {
        x: i32,
        z: i32,
    },
    WorldCall {
        name: char,
    },
    WorldRemove {
        class: &'static str,
        role: PlayerRole,
    },
    ControllerCreate {
        world_class: &'static str,
    },
    PlayerTick {
        health_before: i32,
        death_time_before: i32,
        health_after: i32,
        death_time_after: i32,
    },
    PosSet {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    },
    ControllerPlayer {
        method: char,
        role: PlayerRole,
    },
    WorldAddPlayer {
        role: PlayerRole,
    },
    PlayerV,
    LoadingTitle {
        text: &'static str,
    },
    LoadingText {
        text: &'static str,
    },
    ScreenBefore {
        arg: Screen,
        current: Screen,
    },
    ScreenAfter {
        current: Screen,
    },
    ScreenInit {
        width: i32,
        height: i32,
    },
    StatsCall {
        call: char,
    },
    MinecraftFocus,
}

/// Native `ix.f()`: armor score over slots holding armor items.
fn armor_points(armor: &[Option<ItemStack>; 4]) -> i32 {
    let mut protection: i32 = 0;
    let mut total_max: i32 = 0;
    let mut remaining: i32 = 0;
    for piece in armor.iter().flatten() {
        if let Some((value, max)) = armor_equipment::properties(piece.id()) {
            protection += i32::from(value);
            total_max += i32::from(max);
            remaining += i32::from(max) - piece.signed_damage();
        }
    }
    if total_max == 0 {
        0
    } else {
        (protection - 1) * remaining / total_max + 1
    }
}

/// Spawn one dropped stack (`gs.a(iz,boolean)`): consumes the native
/// random draws for the drop motion (2 floats thrown, 4 floats placed),
/// then records the world spawn and the drop stat.
fn spawn_drop(
    state: &mut PlayerState,
    stack: ItemStack,
    thrown: bool,
    events: &mut Vec<DeathEvent>,
) {
    if thrown {
        let speed = state.rng.next_float() * 0.5f32;
        let angle = state.rng.next_float() * std::f32::consts::PI * 2.0f32;
        state.last_drop_motion = (
            -f64::from(angle.sin()) * f64::from(speed),
            0.2,
            f64::from(angle.cos()) * f64::from(speed),
        );
    } else {
        // Look-direction motion (yaw/pitch are 0 in this model) precedes
        // the randomised placement; only the draw order is observable.
        state.last_drop_motion = (0.0, 0.1, 0.0);
        let angle = state.rng.next_float() * std::f32::consts::PI * 2.0f32;
        let speed = 0.02f32 * state.rng.next_float();
        let along = f64::from(angle.cos()) * f64::from(speed);
        let up = f64::from((state.rng.next_float() - state.rng.next_float()) * 0.1f32);
        let side = f64::from(angle.sin()) * f64::from(speed);
        state.last_drop_motion = (along, 0.1 + up, side);
    }
    events.push(DeathEvent::WorldSpawn { item: stack });
    events.push(DeathEvent::Stat {
        index: STAT_DROP,
        amount: 1,
        role: PlayerRole::Old,
    });
}

/// `gs.b(int)`: armor reduction and wear, then `ls.b(int)` health loss.
fn apply_armor_health(state: &mut PlayerState, amount: i32, events: &mut Vec<DeathEvent>) {
    let points = armor_points(&state.armor);
    events.push(DeathEvent::ArmorBegin {
        amount,
        health: state.health,
        remainder: state.armor_remainder,
        points,
        armor: state.armor,
    });
    // `25 - points` would be the inverse factor in gs.b.
    let weighted = amount * (25 - points) + state.armor_remainder;
    // `ix.e(amount)`: wear every armor piece in slot order. A piece whose
    // damage passes its maximum breaks (player stat) and its slot empties.
    for slot in &mut state.armor {
        let Some(stack) = slot.as_mut() else {
            continue;
        };
        if armor_equipment::properties(stack.id()).is_none() {
            continue;
        }
        let outcome = stack.apply_damage(amount, DamageHolder::Player);
        if let Some(id) = outcome.stat_item {
            events.push(DeathEvent::Stat {
                index: STAT_BREAK_ITEM_BASE + i32::from(id),
                amount: 1,
                role: PlayerRole::Old,
            });
        }
        if stack.count() == 0 {
            *slot = None;
        }
    }
    let health_damage = weighted / 25;
    state.armor_remainder = weighted % 25;
    state.health -= health_damage;
    events.push(DeathEvent::ArmorEnd {
        health: state.health,
        remainder: state.armor_remainder,
        armor: state.armor,
    });
}

fn hurt_sound(state: &mut PlayerState, events: &mut Vec<DeathEvent>) {
    let pitch = 1.0f32 + (state.rng.next_float() - state.rng.next_float()) * 0.2f32;
    events.push(DeathEvent::WorldSound {
        name: "random.hurt",
        volume: 1.0,
        pitch,
    });
}

/// `ls.b(sn)` + `gs.b(sn)`: attacker credit, death flag, inventory and
/// armor drops (`ix.g()`), death stat. The cursor is not dropped here.
fn apply_death(state: &mut PlayerState, attacker: &Attacker, events: &mut Vec<DeathEvent>) {
    events.push(DeathEvent::DeathBegin {
        health: state.health,
        death_time: state.death_time,
        dead: state.dead,
        removed: state.removed,
        source: PlayerRole::Attacker,
    });
    if state.attack_strength >= 0 {
        events.push(DeathEvent::AttackerHurt {
            amount: state.attack_strength,
            target: PlayerRole::Old,
        });
        if attacker.is_player {
            events.push(DeathEvent::Stat {
                index: STAT_PLAYER_KILLS,
                amount: 1,
                role: PlayerRole::Attacker,
            });
        }
    }
    events.push(DeathEvent::AttackerSee {
        target: PlayerRole::Old,
    });
    state.dead = true;
    events.push(DeathEvent::WorldParticles { particle_type: 3 });
    state.width = 0.2;
    state.height = 0.2;
    let inventory_drops: Vec<ItemStack> = state.inventory.iter().filter_map(|slot| *slot).collect();
    state.inventory = [None; 36];
    for stack in inventory_drops {
        spawn_drop(state, stack, true, events);
    }
    let armor_drops: Vec<ItemStack> = state.armor.iter().filter_map(|slot| *slot).collect();
    state.armor = [None; 4];
    for stack in armor_drops {
        spawn_drop(state, stack, true, events);
    }
    state.eye_height = 0.1;
    events.push(DeathEvent::Stat {
        index: STAT_DEATHS,
        amount: 1,
        role: PlayerRole::Old,
    });
    events.push(DeathEvent::DeathEnd {
        health: state.health,
        death_time: state.death_time,
        dead: state.dead,
        removed: state.removed,
        inventory: Box::new(state.inventory),
        armor: state.armor,
        cursor: state.cursor,
    });
}

/// Direct native death (`gs.b(sn)`), as in the `drop` corpus case.
pub fn on_death(state: &mut PlayerState, attacker: &Attacker) -> Vec<DeathEvent> {
    let mut events = Vec::new();
    apply_death(state, attacker, &mut events);
    events
}

fn damage_end(state: &PlayerState, result: bool, events: &mut Vec<DeathEvent>) -> DamageOutcome {
    events.push(DeathEvent::DamageEnd {
        result,
        health: state.health,
        hurt_resistant: state.hurt_resistant_time,
        last_damage: state.last_damage,
        death_time: state.death_time,
        dead: state.dead,
        removed: state.removed,
        prev_health: state.prev_health,
    });
    DamageOutcome {
        accepted: result,
        events: std::mem::take(events),
    }
}

/// `gs.a(sn,int)` over `ls.a(sn,int)`: cooldown gate, stat, armor ->
/// health (via `gs.b(int)`), hurt feedback, then death when health <= 0.
pub fn damage_player(
    state: &mut PlayerState,
    attacker: &Attacker,
    amount: i32,
) -> Result<DamageOutcome, DeathError> {
    check_range("amount", amount, -MAX_AMOUNT, MAX_AMOUNT)?;
    if !state.position.0.is_finite()
        || !state.position.1.is_finite()
        || !state.position.2.is_finite()
        || !attacker.position.0.is_finite()
        || !attacker.position.1.is_finite()
        || !attacker.position.2.is_finite()
    {
        return Err(DeathError::NonFinitePosition);
    }
    let dx = attacker.position.0 - state.position.0;
    let dz = attacker.position.2 - state.position.2;
    if dx * dx + dz * dz < 0.0001 {
        return Err(DeathError::AttackerTooClose);
    }

    let mut events = Vec::new();
    events.push(DeathEvent::DamageBegin {
        amount,
        health: state.health,
        hurt_resistant: state.hurt_resistant_time,
        last_damage: state.last_damage,
        death_time: state.death_time,
        dead: state.dead,
    });
    if state.health <= 0 {
        return Ok(damage_end(state, false, &mut events));
    }
    if amount == 0 {
        return Ok(damage_end(state, false, &mut events));
    }
    events.push(DeathEvent::Stat {
        index: STAT_DAMAGE_TAKEN,
        amount,
        role: PlayerRole::Old,
    });

    let mut fresh_hit = true;
    let effective = if (state.hurt_resistant_time as f32) > (state.max_health as f32) / 2.0 {
        if amount <= state.last_damage {
            return Ok(damage_end(state, false, &mut events));
        }
        let reduced = amount - state.last_damage;
        state.last_damage = amount;
        fresh_hit = false;
        reduced
    } else {
        state.last_damage = amount;
        state.prev_health = state.health;
        state.hurt_resistant_time = state.max_health;
        state.hurt_time_max = 10;
        state.hurt_time = 10;
        amount
    };

    apply_armor_health(state, effective, &mut events);

    if fresh_hit {
        events.push(DeathEvent::WorldParticles { particle_type: 2 });
    }
    if state.health <= 0 {
        if fresh_hit {
            hurt_sound(state, &mut events);
        }
        apply_death(state, attacker, &mut events);
    } else if fresh_hit {
        hurt_sound(state, &mut events);
    }
    Ok(damage_end(state, true, &mut events))
}

/// `gs.K()`: drop the cursor through containers `d` then `e` and mark the
/// player removed (`sn.be`). Inventory and armor are untouched.
pub fn drop_equipment(state: &mut PlayerState) -> Vec<DeathEvent> {
    let mut events = Vec::new();
    events.push(DeathEvent::EquipmentBegin {
        cursor: state.cursor,
        removed: state.removed,
    });
    state.removed = true;
    for name in ['d', 'e'] {
        events.push(DeathEvent::ContainerDrop {
            name,
            cursor: state.cursor,
        });
        if let Some(stack) = state.cursor.take() {
            spawn_drop(state, stack, false, &mut events);
        }
    }
    events.push(DeathEvent::EquipmentEnd {
        cursor: state.cursor,
        removed: state.removed,
    });
    events
}

/// One `ls.U()` living tick. The caller records the `timer` row from the
/// resulting state after the tick, as the oracle does.
pub fn tick_player(
    state: &mut PlayerState,
    world: &DeathWorld,
) -> Result<Vec<DeathEvent>, DeathError> {
    world.validate()?;
    if state.health <= 0 && state.death_time == i32::MAX {
        return Err(DeathError::DeathTimeOverflow);
    }
    // Ambient-sound counter draw: always consumed, never audible here
    // because the player's sound name (`ls.g()`) is null.
    let roll = state.rng.next_int_bound(1000)?;
    let previous_counter = state.ambient_counter;
    state.ambient_counter = state.ambient_counter.wrapping_add(1);
    if roll < previous_counter {
        state.ambient_counter = -80;
    }

    if state.attack_time > 0 {
        state.attack_time -= 1;
    }
    if state.hurt_time > 0 {
        state.hurt_time -= 1;
    }
    if state.hurt_resistant_time > 0 {
        state.hurt_resistant_time -= 1;
    }

    let mut events = Vec::new();
    if state.health <= 0 {
        state.death_time += 1;
        if state.death_time > DEATH_TIME_MAX_ITEMS {
            events.extend(drop_equipment(state));
            for _ in 0..20 {
                let dx = state.rng.next_gaussian() * 0.02;
                let dy = state.rng.next_gaussian() * 0.02;
                let dz = state.rng.next_gaussian() * 0.02;
                let x = state.position.0 + f64::from(state.rng.next_float() * state.width * 2.0)
                    - f64::from(state.width);
                let y = state.position.1 + f64::from(state.rng.next_float() * state.height);
                let z = state.position.2 + f64::from(state.rng.next_float() * state.width * 2.0)
                    - f64::from(state.width);
                events.push(DeathEvent::WorldParticle {
                    x,
                    y,
                    z,
                    dx,
                    dy,
                    dz,
                });
            }
        }
    }
    Ok(events)
}

/// `ve.f(fd,x,y,z,0)`: first cell around the bed (first direction, meta 0)
/// that is solid below and air at the bed level and above it.
fn bed_spawn(world: &DeathWorld, bed: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    // Direction table `ve.a[meta & 3]`; the synthetic bed metadata is 0.
    let (dir_x, dir_z) = (0, 1);
    for i in 0..=1 {
        let x1 = bed.0 - dir_x * i - 1;
        let z1 = bed.2 - dir_z * i - 1;
        let x2 = x1 + 2;
        let z2 = z1 + 2;
        let mut x = x1;
        while x <= x2 {
            let mut z = z1;
            while z <= z2 {
                if world.is_solid(x, bed.1 - 1, z)
                    && world.is_air(x, bed.1 - 1, z)
                    && world.is_air(x, bed.1 + 1, z)
                {
                    return Some((x, bed.1, z));
                }
                z += 1;
            }
            x += 1;
        }
    }
    None
}

/// `gs.a(fd,br)`: load the four chunks around the bed, then resolve the
/// bed-adjacent spawn cell if the bed block is really there.
fn resolve_bed_spawn(
    world: &DeathWorld,
    bed: (i32, i32, i32),
    events: &mut Vec<DeathEvent>,
) -> Option<(i32, i32, i32)> {
    events.push(DeathEvent::WorldProvider {
        class: "SpyChunkProvider",
    });
    for &(cx, cz) in &[
        ((bed.0 - 3) >> 4, (bed.2 - 3) >> 4),
        ((bed.0 + 3) >> 4, (bed.2 - 3) >> 4),
        ((bed.0 - 3) >> 4, (bed.2 + 3) >> 4),
        ((bed.0 + 3) >> 4, (bed.2 + 3) >> 4),
    ] {
        events.push(DeathEvent::ChunkLoad { x: cx, z: cz });
    }
    if world.block_id_at(bed.0, bed.1, bed.2) != BED_BLOCK_ID {
        return None;
    }
    bed_spawn(world, bed)
}

/// `Minecraft.a(da)`: screen transition in the synthetic client. A null
/// argument opens the game-over screen when the current player is dead,
/// otherwise it clears the screen and regains focus.
pub fn transition_screen(
    session: &mut DeathSession,
    current_health: i32,
    arg: Screen,
) -> Vec<DeathEvent> {
    let mut events = Vec::new();
    events.push(DeathEvent::ScreenBefore {
        arg,
        current: session.screen,
    });
    events.push(DeathEvent::StatsCall { call: 'c' });
    let effective = if arg != Screen::None {
        arg
    } else if current_health <= 0 {
        Screen::GameOver
    } else {
        Screen::None
    };
    session.screen = effective;
    if effective == Screen::Custom {
        events.push(DeathEvent::ScreenInit {
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
        });
    } else if effective == Screen::None {
        events.push(DeathEvent::MinecraftFocus);
    }
    events.push(DeathEvent::ScreenAfter { current: effective });
    events
}

/// `Minecraft.a(boolean,int)`: replace the old player with a fresh one
/// built from the old player's corpus template, resolve bed/spawn, run
/// the synthetic loading loop, and close a game-over screen if present.
pub fn respawn(
    session: &mut DeathSession,
    old: &PlayerState,
    world: &DeathWorld,
    keep_bed: bool,
    dimension: i32,
) -> Result<RespawnOutcome, DeathError> {
    check_range("dimension", dimension, -1, 1)?;
    world.validate()?;
    let mut events = Vec::new();
    events.push(DeathEvent::RespawnRequest {
        keep_bed,
        dimension,
    });

    let mut bed_local: Option<(i32, i32, i32)> = None;
    let mut resolved: Option<(i32, i32, i32)> = None;
    if !keep_bed {
        bed_local = old.bed;
        events.push(DeathEvent::BedQuery { bed: bed_local });
        if let Some(bed) = bed_local {
            resolved = resolve_bed_spawn(world, bed, &mut events);
            if resolved.is_none() {
                events.push(DeathEvent::PlayerMessage {
                    text: "tile.bed.notValid",
                });
            }
        }
    }
    let bed_spawn_found = resolved.is_some();
    if resolved.is_none() {
        resolved = Some(world.spawn_point);
        events.push(DeathEvent::WorldSpawnPoint {
            x: world.spawn_point.0,
            y: world.spawn_point.1,
            z: world.spawn_point.2,
        });
    }
    let spawn = resolved.expect("spawn resolved above");
    events.push(DeathEvent::WorldProvider {
        class: "SpyChunkProvider",
    });
    events.push(DeathEvent::WorldCall { name: 'd' });
    events.push(DeathEvent::WorldCall { name: 'v' });
    events.push(DeathEvent::WorldRemove {
        class: "SpyPlayer",
        role: PlayerRole::Old,
    });
    events.push(DeathEvent::ControllerCreate {
        world_class: "SpyWorld",
    });

    let template = old.initial;
    let mut player = PlayerState::new(PlayerInit {
        health: template.health,
        max_health: template.max_health,
        hurt_resistant: template.hurt_resistant,
        last_damage: template.last_damage,
        hurt_time: template.hurt_time,
        attack_time: template.attack_time,
        death_time: template.death_time,
        armor: [None; 4],
        inventory: [None; 36],
        cursor: None,
        bed: None,
        dimension,
    })?;
    player.entity_id = old.entity_id;

    // `gs.t_()`: restores size/eye height, runs `sn.t_()` (motion cleared,
    // position kept in this empty synthetic world), sets health 20.
    let health_before = player.health;
    let death_time_before = player.death_time;
    player.eye_height = 1.62;
    player.width = 0.6;
    player.height = 1.8;
    if player.position.1 > 0.0 {
        // `sn.t_()` collision lift: the synthetic world reports no
        // colliding blocks, so the position does not change.
    }
    player.pitch = 0.0;
    player.health = 20;
    player.death_time = 0;
    events.push(DeathEvent::PlayerTick {
        health_before,
        death_time_before,
        health_after: player.health,
        death_time_after: player.death_time,
    });

    if bed_spawn_found {
        player.bed = bed_local;
        events.push(DeathEvent::BedSet { bed: bed_local });
        let x = f64::from((spawn.0 as f32) + 0.5f32);
        let y = f64::from((spawn.1 as f32) + 0.1f32);
        let z = f64::from((spawn.2 as f32) + 0.5f32);
        events.push(DeathEvent::PosSet {
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
        });
        // `sn.c(...)`: yaw/pitch assigned, position stored with the eye
        // height added to Y.
        player.position = (x, y + f64::from(player.eye_height), z);
        player.yaw = 0.0;
        player.pitch = 0.0;
    }

    events.push(DeathEvent::ControllerPlayer {
        method: 'a',
        role: PlayerRole::New,
    });
    events.push(DeathEvent::WorldAddPlayer {
        role: PlayerRole::New,
    });
    events.push(DeathEvent::PlayerV);
    events.push(DeathEvent::ControllerPlayer {
        method: 'b',
        role: PlayerRole::New,
    });
    events.push(DeathEvent::LoadingTitle { text: "Respawning" });
    events.push(DeathEvent::LoadingText {
        text: "Building terrain",
    });
    events.push(DeathEvent::WorldProvider {
        class: "SpyChunkProvider",
    });
    events.push(DeathEvent::WorldSpawnPoint {
        x: world.spawn_point.0,
        y: world.spawn_point.1,
        z: world.spawn_point.2,
    });
    events.push(DeathEvent::LoadingText {
        text: "Simulating world for a bit",
    });
    events.push(DeathEvent::WorldCall { name: 'p' });

    let mut next_session = *session;
    if next_session.screen == Screen::GameOver {
        let mut screen_events = transition_screen(&mut next_session, player.health, Screen::None);
        events.append(&mut screen_events);
    }
    *session = next_session;
    events.push(DeathEvent::RespawnDone {
        role: PlayerRole::New,
        health: player.health,
        screen: session.screen,
    });

    Ok(RespawnOutcome { player, events })
}

/// `ch.a(ke)` with the Respawn button (`f == 1`): `dc.p_()` performs
/// `Minecraft.a(false,0)`, then that same click clears the screen with
/// `Minecraft.a(null)`.
pub fn click_respawn_button(
    session: &mut DeathSession,
    old: &PlayerState,
    world: &DeathWorld,
) -> Result<RespawnOutcome, DeathError> {
    let mut events = vec![DeathEvent::RespawnButtonBegin {
        screen: session.screen,
    }];
    let outcome = respawn(session, old, world, false, 0)?;
    events.extend(outcome.events);
    events.push(DeathEvent::RespawnButtonEnd {
        screen: session.screen,
    });
    let mut screen_events = transition_screen(session, outcome.player.health, Screen::None);
    events.append(&mut screen_events);
    Ok(RespawnOutcome {
        player: outcome.player,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemStack;

    fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
        ItemStack::from_native_fields(id, count, damage).unwrap()
    }

    fn empty_init(health: i32) -> PlayerInit {
        PlayerInit {
            health,
            max_health: 20,
            hurt_resistant: 0,
            last_damage: 0,
            hurt_time: 0,
            attack_time: 0,
            death_time: 0,
            armor: [None; 4],
            inventory: [None; 36],
            cursor: None,
            bed: None,
            dimension: 0,
        }
    }

    #[test]
    fn strict_log_matches_java_strictmath_bits() {
        // Java StrictMath.log bits for these inputs (not Math.log/glibc).
        let cases = [
            (0x3fbf_32d7_6491_6953u64, 0xc000_d6a3_9c59_90b0u64),
            (0x3fac_e661_618f_1a3cu64, 0xc006_fef2_591d_ca76u64),
            (0x3fe2_89ee_a6b5_8919u64, 0xbfe1_77c4_c279_b2c0u64),
        ];
        for (input, expected) in cases {
            assert_eq!(strict_log(f64::from_bits(input)).to_bits(), expected);
        }
    }

    #[test]
    fn cooldown_reject_and_apply_follow_native_order() {
        let attacker = Attacker::oracle_default();
        let mut init = empty_init(20);
        init.hurt_resistant = 11;
        init.last_damage = 5;
        let mut player = PlayerState::new(init).unwrap();
        let rejected = damage_player(&mut player, &attacker, 3).unwrap();
        assert!(!rejected.accepted);
        assert_eq!(player.health, 20);
        assert!(
            !rejected
                .events
                .iter()
                .any(|event| matches!(event, DeathEvent::ArmorBegin { .. }))
        );

        let mut player = PlayerState::new(init).unwrap();
        let applied = damage_player(&mut player, &attacker, 8).unwrap();
        assert!(applied.accepted);
        assert_eq!((player.health, player.last_damage), (17, 8));
        assert_eq!(player.hurt_resistant_time, 11);
        assert!(
            !applied
                .events
                .iter()
                .any(|event| matches!(event, DeathEvent::WorldSound { .. }))
        );
    }

    #[test]
    fn lethal_damage_drops_inventory_but_keeps_cursor() {
        let mut init = empty_init(1);
        init.inventory[0] = Some(stack(1, 1, 0));
        init.inventory[5] = Some(stack(267, 1, 10));
        init.cursor = Some(stack(263, 5, 0));
        let mut player = PlayerState::new(init).unwrap();
        let outcome = damage_player(&mut player, &Attacker::oracle_default(), 1).unwrap();
        assert!(outcome.accepted);
        assert!(player.dead);
        assert_eq!(player.inventory, [None; 36]);
        assert_eq!(player.cursor, Some(stack(263, 5, 0)));
        let spawns = outcome
            .events
            .iter()
            .filter(|event| matches!(event, DeathEvent::WorldSpawn { .. }))
            .count();
        assert_eq!(spawns, 2);
    }

    #[test]
    fn death_timer_drops_cursor_only_after_twenty() {
        let mut init = empty_init(0);
        init.cursor = Some(stack(263, 5, 0));
        let mut player = PlayerState::new(init).unwrap();
        let world = DeathWorld::default();
        for _ in 0..20 {
            let events = tick_player(&mut player, &world).unwrap();
            assert!(events.is_empty());
            assert!(!player.removed);
        }
        assert_eq!(player.death_time, 20);
        let events = tick_player(&mut player, &world).unwrap();
        assert!(player.removed);
        assert_eq!(player.cursor, None);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, DeathEvent::WorldParticle { .. }))
                .count(),
            20
        );
    }

    #[test]
    fn armor_break_emits_break_stat_inside_reduction() {
        let mut init = empty_init(20);
        init.armor = [
            Some(stack(306, 1, 131)),
            Some(stack(307, 1, 0)),
            Some(stack(308, 1, 0)),
            Some(stack(309, 1, 0)),
        ];
        let mut player = PlayerState::new(init).unwrap();
        let outcome = damage_player(&mut player, &Attacker::oracle_default(), 5).unwrap();
        assert!(outcome.accepted);
        assert_eq!(player.health, 19);
        assert_eq!(player.armor[0], None);
        assert!(outcome.events.iter().any(|event| matches!(
            event,
            DeathEvent::Stat {
                index,
                amount: 1,
                role: PlayerRole::Old
            } if *index == STAT_BREAK_ITEM_BASE + 306
        )));
    }

    #[test]
    fn respawn_bed_valid_sets_bed_and_position() {
        let mut init = empty_init(0);
        init.bed = Some((4, 64, 4));
        let old = PlayerState::new(init).unwrap();
        let world = DeathWorld::new((0, 64, 0), 3, Some((4, 64, 4)), true).unwrap();
        let mut session = DeathSession::default();
        let outcome = respawn(&mut session, &old, &world, false, 0).unwrap();
        assert_eq!(outcome.player.health, 20);
        assert_eq!(outcome.player.bed, Some((4, 64, 4)));
        assert_eq!(outcome.player.position.0.to_bits(), 0x400c_0000_0000_0000);
        assert_eq!(outcome.player.position.1.to_bits(), 0x4050_6e14_7480_0000);
        assert_eq!(outcome.player.position.2.to_bits(), 0x400c_0000_0000_0000);
    }

    #[test]
    fn invalid_player_init_is_rejected_without_state() {
        let mut init = empty_init(21);
        assert!(PlayerState::new(init).is_err());
        init.health = 25;
        assert!(matches!(
            PlayerState::new(init),
            Err(DeathError::HealthExceedsMax { .. })
        ));
    }
}
