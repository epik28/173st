//! Native `EntityFX` particle state and per-tick physics for Beta 1.7.3.
//!
//! The pinned native classes are `xw` (the particle base), its direct
//! subclasses `xn`, `qu`, `gy`, `qm`, and the `dn` effect renderer. Every
//! constructor and `xw.w_()` override is replayed in bytecode order with the
//! original `java.util.Random` semantics: Java `float` and `double`
//! operations, narrowing casts and integer division are mirrored exactly.
//!
//! A particle owns two independent native RNG streams, both seeded from the
//! same replay seed: the `java.util.Random` behind `Math.random()` and
//! `sn.bs` (the per-particle random used for texture, size, lifetime and
//! colour). This is a replay protocol, not a claim about gameplay randomness.
//!
//! Movement goes through [`crate::motion::move_entity`], the port of
//! `sn.b(DDD)`, with the native particle box (`bg = bh = 0.2`, `bf = 0.1`,
//! step height `0`). `qu` sets `bq = true` (no clip), exactly like the
//! original constructor.

use crate::geometry::Aabb;
use crate::java_random::JavaRandom;
use crate::math::sqrt_f64_to_f32;
use crate::motion::{MotionState, move_entity};

/// The four `EntityFX` subclasses pinned by the PRESENT-002 native fixtures.
///
/// Every other direct subclass of `xw` (`ae`, `cr`, `em`, `fg`, `gl`, `im`,
/// `kc`, `mu`, `op`, `pb`, `xd`) and the indirect `sy` are `not_implemented`:
/// [`ParticleKind::from_native_name`] returns `None` for them instead of
/// approximating their behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParticleKind {
    /// `xn` (smoke/large smoke): extra gravity, texture fade and horizontal
    /// speed-up while not descending.
    Xn,
    /// `qu` (flame): no clip, no gravity, short lifetime.
    Qu,
    /// `gy` (explosion): strong drag and larger scale.
    Gy,
    /// `qm` (block destroy/hit): the only pinned type in render layer 1.
    Qm,
}

impl ParticleKind {
    /// All implemented kinds in native fixture order.
    pub const ALL: [Self; 4] = [Self::Xn, Self::Qu, Self::Gy, Self::Qm];

    /// Returns the pinned obfuscated native class name.
    #[must_use]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Xn => "xn",
            Self::Qu => "qu",
            Self::Gy => "gy",
            Self::Qm => "qm",
        }
    }

    /// Maps a native class name to a kind.
    ///
    /// Returns `None` for every subclass this card does not implement
    /// (`not_implemented`), including `ae`, `cr`, `em`, `fg`, `gl`, `im`,
    /// `kc`, `mu`, `op`, `pb`, `xd` and `sy`.
    #[must_use]
    pub fn from_native_name(name: &str) -> Option<Self> {
        match name {
            "xn" => Some(Self::Xn),
            "qu" => Some(Self::Qu),
            "gy" => Some(Self::Gy),
            "qm" => Some(Self::Qm),
            _ => None,
        }
    }

    /// Native render layer from `xw.c_()`: 0 for the particles atlas, 1 for
    /// terrain (`qm` overrides `c_()` to return 1).
    #[must_use]
    pub const fn layer(self) -> u8 {
        match self {
            Self::Qm => 1,
            Self::Xn | Self::Qu | Self::Gy => 0,
        }
    }
}

/// The `uu` block inputs consumed by the `qm` constructor.
///
/// `qm.<init>` reads `uu.a(0, metadata)` for the texture index stored in
/// `xw.b`, and `uu.bz` for gravity. The remaining block data and the
/// constructor's separate texture-variation argument (`qm.o`, not part of
/// the captured state) are not modelled here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleBlock {
    /// Native texture index (`xw.b`), i.e. `uu.a(0, metadata)`.
    pub texture: i32,
    /// Native gravity (`xw.h`), i.e. `uu.bz`.
    pub gravity: f32,
}

/// One native particle instance (`xw` plus its `sn` base state).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleState {
    pub kind: ParticleKind,
    /// Current position (`sn.aM/aN/aO`).
    pub position: [f64; 3],
    /// Position at the previous tick (`sn.aJ/aK/aL`); the constructor leaves
    /// these at the Java default `0.0`.
    pub previous_position: [f64; 3],
    /// Current motion (`sn.aP/aQ/aR`).
    pub motion: [f64; 3],
    /// `xw.e`.
    pub age: i32,
    /// `xw.f`.
    pub max_age: i32,
    /// `xw.b`.
    pub texture: i32,
    /// `xw.g` (render scale is `0.1 * size`).
    pub size: f32,
    /// `xw.i/j/k` (red, green, blue).
    pub rgb: [f32; 3],
    /// `xw.h`.
    pub gravity: f32,
    /// `xw.c` (constructor random, not used by `w_`).
    pub c: f32,
    /// `xw.d` (constructor random, not used by `w_`).
    pub d: f32,
    /// `sn.aX`.
    pub on_ground: bool,
    /// `sn.be` (`K()` made the particle dead; the flag is sticky).
    pub dead: bool,
    /// `xw.c_()` render layer captured at spawn.
    pub layer: u8,
    /// Native `sn` collision box and movement flags used by `move_entity`.
    motion_state: MotionState,
}

impl ParticleState {
    /// Native bounding box (`sn.aW`).
    #[must_use]
    pub const fn bbox(&self) -> Aabb {
        self.motion_state.bbox
    }

    /// Native movement state (`sn` box, flags and the no-clip flag).
    #[must_use]
    pub const fn motion_state(&self) -> &MotionState {
        &self.motion_state
    }

    /// Replays one native `w_()` call plus the subclass override.
    ///
    /// The native tick does not return after `K()` marks the particle dead:
    /// physics continues, and `dn.a()` removes the particle afterwards. Callers
    /// that need removal semantics use [`ParticleSystem::tick`].
    pub fn tick(&mut self, colliders: &[Aabb]) {
        self.previous_position = self.position;
        // Native is `if (e++ >= f) K()`: the comparison uses the age before
        // the increment, and K() only sets be (execution continues).
        if self.age >= self.max_age {
            self.dead = true;
        }
        self.age = self.age.wrapping_add(1);
        match self.kind {
            ParticleKind::Xn => {
                // xn.w_: texture fade, extra upward motion, special drag.
                self.texture = 7 - self.age.wrapping_mul(8) / self.max_age;
                self.motion[1] += 0.004;
                self.move_native(colliders);
                if self.position[1] == self.previous_position[1] {
                    self.motion[0] *= 1.1;
                    self.motion[2] *= 1.1;
                }
                for axis in &mut self.motion {
                    *axis *= f64::from(0.96_f32);
                }
            }
            ParticleKind::Qu => {
                // qu.w_: no gravity term.
                self.move_native(colliders);
                for axis in &mut self.motion {
                    *axis *= f64::from(0.96_f32);
                }
            }
            ParticleKind::Gy => {
                // gy.w_: texture fade, extra upward motion, strong drag.
                self.texture = 7 - self.age.wrapping_mul(8) / self.max_age;
                self.motion[1] += 0.004;
                self.move_native(colliders);
                for axis in &mut self.motion {
                    *axis *= f64::from(0.9_f32);
                }
            }
            ParticleKind::Qm => {
                // qm does not override w_: the xw base implementation.
                self.motion[1] -= 0.04 * f64::from(self.gravity);
                self.move_native(colliders);
                for axis in &mut self.motion {
                    *axis *= f64::from(0.98_f32);
                }
            }
        }
        if self.on_ground {
            self.motion[0] *= f64::from(0.7_f32);
            self.motion[2] *= f64::from(0.7_f32);
        }
    }

    /// Runs the native `sn.b(DDD)` collision solver and copies its results back.
    fn move_native(&mut self, colliders: &[Aabb]) {
        self.motion_state.velocity = self.motion;
        self.motion_state.on_ground = self.on_ground;
        move_entity(&mut self.motion_state, self.motion, colliders);
        self.position = self.motion_state.position;
        self.motion = self.motion_state.velocity;
        self.on_ground = self.motion_state.on_ground;
    }
}

/// Spawns one pinned particle exactly like its native constructor.
///
/// Both native RNG streams are seeded with `seed`: the `Math.random()` stream
/// and the per-particle `sn.bs` stream. `position` and `motion` are the
/// constructor arguments (not the post-construction state). `block` is only
/// read by `qm`; other kinds ignore it.
#[must_use]
pub fn spawn(
    kind: ParticleKind,
    seed: i64,
    position: [f64; 3],
    motion: [f64; 3],
    block: ParticleBlock,
) -> ParticleState {
    let mut math = JavaRandom::new(seed);
    let mut particle = JavaRandom::new(seed);

    // sn.<init> + xw.<init>: the native box is 0.2 x 0.2 with a 0.1 y offset
    // and the position at the box centre.
    let width = 0.2_f32;
    let height = 0.2_f32;
    let y_offset = height / 2.0_f32;
    let half_width = f64::from(width / 2.0_f32);
    let y_offset_64 = f64::from(y_offset);
    let bbox = Aabb::new(
        [
            position[0] - half_width,
            position[1] - y_offset_64,
            position[2] - half_width,
        ],
        [
            position[0] + half_width,
            position[1] - y_offset_64 + f64::from(height),
            position[2] + half_width,
        ],
    );

    // aP/aQ/aR = v + (float)(Math.random() * 2 - 1) * 0.4 (then f2d).
    // xn.<init> passes zero motion to xw.<init> and adds the real motion later.
    let base_motion = match kind {
        ParticleKind::Xn => [0.0; 3],
        ParticleKind::Qu | ParticleKind::Gy | ParticleKind::Qm => motion,
    };
    let mut velocity = [
        position_motion_jitter(&mut math, base_motion[0], 0.4_f32),
        position_motion_jitter(&mut math, base_motion[1], 0.4_f32),
        position_motion_jitter(&mut math, base_motion[2], 0.4_f32),
    ];
    // float scale = (float)(Math.random() + Math.random() + 1.0) * 0.15f.
    let scale = (math.next_double() + math.next_double() + 1.0) as f32 * 0.15_f32;
    // float magnitude = in.a(aP*aP + aQ*aQ + aR*aR) = (float)Math.sqrt(sum).
    let magnitude = f64::from(sqrt_f64_to_f32(
        velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2],
    ));
    let spread = 0.400_000_005_960_464_5_f64;
    velocity[0] = velocity[0] / magnitude * f64::from(scale) * spread;
    velocity[1] = velocity[1] / magnitude * f64::from(scale) * spread + 0.100_000_001_490_116_12;
    velocity[2] = velocity[2] / magnitude * f64::from(scale) * spread;

    // sn.bs draws in xw.<init> order: c, d, g, f.
    let c = particle.next_float() * 3.0_f32;
    let d = particle.next_float() * 3.0_f32;
    let mut size = (particle.next_float() * 0.5_f32 + 0.5_f32) * 2.0_f32;
    let mut max_age = (4.0_f32 / (particle.next_float() * 0.9_f32 + 0.1_f32)) as i32;

    let mut texture = 0_i32;
    let mut gravity = 0.0_f32;
    let rgb: [f32; 3];
    let mut no_clip = false;

    match kind {
        ParticleKind::Xn => {
            // xn.<init>: motion = motion * 0.1 + constructor argument.
            velocity[0] = velocity[0] * f64::from(0.1_f32) + motion[0];
            velocity[1] = velocity[1] * f64::from(0.1_f32) + motion[1];
            velocity[2] = velocity[2] * f64::from(0.1_f32) + motion[2];
            let shade = (math.next_double() * f64::from(0.3_f32)) as f32;
            rgb = [shade; 3];
            let constructor_scale = 1.0_f32;
            size *= 0.75_f32;
            size *= constructor_scale;
            max_age = (8.0 / (math.next_double() * 0.8 + 0.2)) as i32;
            max_age = (max_age as f32 * constructor_scale) as i32;
        }
        ParticleKind::Qu => {
            // qu.<init>: motion = motion * 0.01 + constructor argument. The
            // native position jitter is computed and discarded, but it still
            // consumes six sn.bs floats.
            velocity[0] = velocity[0] * f64::from(0.01_f32) + motion[0];
            velocity[1] = velocity[1] * f64::from(0.01_f32) + motion[1];
            velocity[2] = velocity[2] * f64::from(0.01_f32) + motion[2];
            for _ in 0..3 {
                let _ = (particle.next_float() - particle.next_float()) * 0.05_f32;
            }
            rgb = [1.0; 3];
            max_age = (8.0 / (math.next_double() * 0.8 + 0.2)) as i32 + 4;
            no_clip = true;
            texture = 48;
        }
        ParticleKind::Gy => {
            // gy.<init>: a second, smaller Math.random jitter on each axis.
            velocity[0] = motion[0] + f64::from(random_signed(&mut math) * 0.05_f32);
            velocity[1] = motion[1] + f64::from(random_signed(&mut math) * 0.05_f32);
            velocity[2] = motion[2] + f64::from(random_signed(&mut math) * 0.05_f32);
            let shade = particle.next_float() * 0.3_f32 + 0.7_f32;
            rgb = [shade; 3];
            size = particle.next_float() * particle.next_float() * 6.0_f32 + 1.0_f32;
            max_age = (16.0 / (particle.next_float() * 0.8 + 0.2)) as i32 + 2;
        }
        ParticleKind::Qm => {
            // qm.<init>: the block supplies texture and gravity; rgb is 0.6.
            texture = block.texture;
            gravity = block.gravity;
            rgb = [0.6; 3];
            size /= 2.0_f32;
        }
    }

    let mut native = MotionState::new(position);
    native.bbox = bbox;
    native.velocity = velocity;
    native.y_offset = y_offset;
    native.y_size = 0.0;
    native.step_height = 0.0;
    native.allow_slide = true;
    native.no_clip = no_clip;

    ParticleState {
        kind,
        position,
        previous_position: [0.0; 3],
        motion: velocity,
        age: 0,
        max_age,
        texture,
        size,
        rgb,
        gravity,
        c,
        d,
        on_ground: false,
        dead: false,
        layer: kind.layer(),
        motion_state: native,
    }
}

/// `(float)(Math.random() * 2.0 - 1.0)`, shared by the constructor jitters.
fn random_signed(random: &mut JavaRandom) -> f32 {
    (random.next_double() * 2.0 - 1.0) as f32
}

/// `base + (double)((float)(Math.random() * 2.0 - 1.0) * spread)`.
fn position_motion_jitter(random: &mut JavaRandom, base: f64, spread: f32) -> f64 {
    base + f64::from(random_signed(random) * spread)
}

/// The four-layer native `dn` effect renderer.
#[derive(Debug, Clone, Default)]
pub struct ParticleSystem {
    layers: [Vec<ParticleState>; 4],
}

impl ParticleSystem {
    /// Native per-layer cap from `dn.a(xw)` (`sipush 4000`).
    pub const LAYER_CAPACITY: usize = 4000;

    /// Creates an empty system with four layers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a particle to its native layer (`dn.a(xw)`).
    ///
    /// At the cap the oldest entry (index 0) is dropped first, then the new
    /// particle is appended.
    pub fn add(&mut self, particle: ParticleState) {
        let layer = &mut self.layers[usize::from(particle.layer)];
        if layer.len() >= Self::LAYER_CAPACITY {
            layer.remove(0);
        }
        layer.push(particle);
    }

    /// Ticks every layer and removes dead particles (`dn.a()V`).
    ///
    /// Each particle is ticked exactly once in insertion order, including
    /// particles that are already dead on entry; a dead particle is removed
    /// right after its tick.
    pub fn tick(&mut self, colliders: &[Aabb]) {
        for layer in &mut self.layers {
            layer.retain_mut(|particle| {
                particle.tick(colliders);
                !particle.dead
            });
        }
    }

    /// Read-only view of one native layer.
    #[must_use]
    pub fn layer(&self, index: usize) -> &[ParticleState] {
        &self.layers[index]
    }

    /// Removes every particle from all layers (`dn.a(fd)`).
    pub fn clear(&mut self) {
        for layer in &mut self.layers {
            layer.clear();
        }
    }

    /// Total number of live particles across all layers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.layers.iter().map(Vec::len).sum()
    }

    /// Returns `true` when every layer is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../tests/fixtures/particles/native.tsv");
    const PIN_POSITION: [f64; 3] = [0.5, 64.5, 0.5];
    const PIN_MOTION: [f64; 3] = [0.1, 0.2, 0.3];
    const PIN_BLOCK: ParticleBlock = ParticleBlock {
        texture: 0,
        gravity: 1.0,
    };
    /// `uu.a(0, 0)` for the pinned `uu.m[1]` stone block used by the qm scenario
    /// (`block_texture` in the scenario header is the constructor variation
    /// stored in `qm.o`, not the `xw.b` texture index).
    const QM_STONE_TEXTURE: i32 = 1;

    struct Scenario {
        kind: ParticleKind,
        seed: i64,
        position: [f64; 3],
        motion: [f64; 3],
        block: ParticleBlock,
    }

    struct Row<'a> {
        kind: ParticleKind,
        seed: i64,
        tick: i32,
        columns: Vec<&'a str>,
    }

    fn hex_f64(text: &str) -> f64 {
        f64::from_bits(u64::from_str_radix(text, 16).unwrap())
    }

    fn hex_f32(text: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(text, 16).unwrap())
    }

    fn scenarios() -> Vec<Scenario> {
        FIXTURE
            .lines()
            .filter(|line| !line.starts_with('#') && line.split('\t').count() == 10)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                Some(Scenario {
                    kind: ParticleKind::from_native_name(fields[0])?,
                    seed: fields[1].parse().unwrap(),
                    position: [hex_f64(fields[2]), hex_f64(fields[3]), hex_f64(fields[4])],
                    motion: [hex_f64(fields[5]), hex_f64(fields[6]), hex_f64(fields[7])],
                    block: ParticleBlock {
                        // The scenario column is the constructor variation
                        // (qm.o), which is not part of the captured state;
                        // the pinned uu.m[1] stone block has texture index 1.
                        texture: QM_STONE_TEXTURE,
                        gravity: hex_f32(fields[9]),
                    },
                })
            })
            .collect()
    }

    fn rows() -> Vec<Row<'static>> {
        FIXTURE
            .lines()
            .filter(|line| !line.starts_with('#') && line.split('\t').count() == 24)
            .map(|line| {
                let columns: Vec<&str> = line.split('\t').collect();
                Row {
                    kind: ParticleKind::from_native_name(columns[0]).unwrap(),
                    seed: columns[1].parse().unwrap(),
                    tick: columns[2].parse().unwrap(),
                    columns,
                }
            })
            .collect()
    }

    fn row_for<'a>(rows: &'a [Row<'a>], kind: ParticleKind, seed: i64, tick: i32) -> &'a Row<'a> {
        rows.iter()
            .find(|row| row.kind == kind && row.seed == seed && row.tick == tick)
            .unwrap()
    }

    /// Compares every captured raw bit and returns the first mismatch.
    fn mismatch(columns: &[&str], state: &ParticleState) -> Option<String> {
        let check_f64 = |index: usize, value: f64, name: &str| {
            let expected = u64::from_str_radix(columns[index], 16).unwrap();
            (value.to_bits() != expected).then(|| {
                format!(
                    "{name}: {value:?} ({:016x}) != {}",
                    value.to_bits(),
                    columns[index]
                )
            })
        };
        let check_f32 = |index: usize, value: f32, name: &str| {
            let expected = u32::from_str_radix(columns[index], 16).unwrap();
            (value.to_bits() != expected).then(|| {
                format!(
                    "{name}: {value:?} ({:08x}) != {}",
                    value.to_bits(),
                    columns[index]
                )
            })
        };
        let check_i32 = |index: usize, value: i32, name: &str| {
            let expected: i32 = columns[index].parse().unwrap();
            (value != expected).then(|| format!("{name}: {value} != {expected}"))
        };
        let check_bool = |index: usize, value: bool, name: &str| {
            let expected = columns[index] == "1";
            (value != expected).then(|| format!("{name}: {value} != {expected}"))
        };

        for (index, name) in [(3, "posx"), (4, "posy"), (5, "posz")] {
            if let Some(mismatch) = check_f64(index, state.position[index - 3], name) {
                return Some(mismatch);
            }
        }
        for (index, name) in [(6, "velx"), (7, "vely"), (8, "velz")] {
            if let Some(mismatch) = check_f64(index, state.motion[index - 6], name) {
                return Some(mismatch);
            }
        }
        for (index, name) in [(9, "prevx"), (10, "prevy"), (11, "prevz")] {
            if let Some(mismatch) = check_f64(index, state.previous_position[index - 9], name) {
                return Some(mismatch);
            }
        }
        if let Some(mismatch) = check_bool(12, state.on_ground, "on_ground") {
            return Some(mismatch);
        }
        if let Some(mismatch) = check_bool(13, state.dead, "dead") {
            return Some(mismatch);
        }
        if let Some(mismatch) = check_i32(14, state.texture, "tex") {
            return Some(mismatch);
        }
        if let Some(mismatch) = check_i32(15, state.age, "age") {
            return Some(mismatch);
        }
        if let Some(mismatch) = check_i32(16, state.max_age, "max_age") {
            return Some(mismatch);
        }
        for (index, name) in [(17, "c"), (18, "d"), (19, "g"), (20, "h")] {
            let value = match index {
                17 => state.c,
                18 => state.d,
                19 => state.size,
                _ => state.gravity,
            };
            if let Some(mismatch) = check_f32(index, value, name) {
                return Some(mismatch);
            }
        }
        for (index, name) in [(21, "i"), (22, "j"), (23, "k")] {
            if let Some(mismatch) = check_f32(index, state.rgb[index - 21], name) {
                return Some(mismatch);
            }
        }
        None
    }

    #[test]
    fn native_particle_state_replays_every_raw_bit() {
        let scenarios = scenarios();
        let rows = rows();
        assert_eq!(scenarios.len(), 8);
        assert_eq!(rows.len(), 808);
        let mut checked = 0;
        for scenario in &scenarios {
            let mut state = spawn(
                scenario.kind,
                scenario.seed,
                scenario.position,
                scenario.motion,
                scenario.block,
            );
            for tick in 0..=100 {
                let row = row_for(&rows, scenario.kind, scenario.seed, tick);
                if let Some(mismatch) = mismatch(&row.columns, &state) {
                    panic!(
                        "{} seed {} tick {}: {mismatch}",
                        scenario.kind.native_name(),
                        scenario.seed,
                        tick
                    );
                }
                checked += 1;
                if tick < 100 {
                    state.tick(&[]);
                }
            }
        }
        assert_eq!(checked, 808);
    }

    #[test]
    fn wrong_seed_type_or_tick_is_rejected() {
        let scenarios = scenarios();
        let rows = rows();
        let xn = &scenarios[0];
        assert_eq!((xn.kind, xn.seed), (ParticleKind::Xn, 0));

        // Wrong seed: the same scenario spawned with seed 1234.
        let wrong_seed = spawn(ParticleKind::Xn, 1234, xn.position, xn.motion, xn.block);
        assert!(mismatch(&row_for(&rows, ParticleKind::Xn, 0, 0).columns, &wrong_seed).is_some());

        // Wrong type: an xn row compared against a qu particle.
        let qu = spawn(ParticleKind::Qu, 0, xn.position, xn.motion, xn.block);
        assert!(mismatch(&row_for(&rows, ParticleKind::Xn, 0, 0).columns, &qu).is_some());

        // Wrong tick: the tick-1 row compared against the tick-0 state.
        let tick_zero = spawn(ParticleKind::Xn, 0, xn.position, xn.motion, xn.block);
        assert!(mismatch(&row_for(&rows, ParticleKind::Xn, 0, 1).columns, &tick_zero).is_some());
    }

    #[test]
    fn only_the_four_pinned_native_types_are_implemented() {
        for kind in ParticleKind::ALL {
            assert_eq!(
                ParticleKind::from_native_name(kind.native_name()),
                Some(kind)
            );
        }
        for name in [
            "ae", "cr", "em", "fg", "gl", "im", "kc", "mu", "op", "pb", "xd", "sy", "unknown",
        ] {
            assert_eq!(ParticleKind::from_native_name(name), None, "{name}");
        }
        assert_eq!(ParticleKind::Xn.layer(), 0);
        assert_eq!(ParticleKind::Qu.layer(), 0);
        assert_eq!(ParticleKind::Gy.layer(), 0);
        assert_eq!(ParticleKind::Qm.layer(), 1);
    }

    #[test]
    fn system_routes_to_native_layers_and_caps_each_layer_at_4000() {
        let mut system = ParticleSystem::new();
        for kind in ParticleKind::ALL {
            system.add(spawn(kind, 0, PIN_POSITION, PIN_MOTION, PIN_BLOCK));
        }
        assert_eq!(system.layer(0).len(), 3);
        assert_eq!(system.layer(1).len(), 1);
        assert_eq!(system.layer(1)[0].kind, ParticleKind::Qm);
        assert_eq!(system.layer(2).len(), 0);
        assert_eq!(system.layer(3).len(), 0);

        let mut capped = ParticleSystem::new();
        let base = spawn(ParticleKind::Xn, 0, PIN_POSITION, PIN_MOTION, PIN_BLOCK);
        for age in 0..ParticleSystem::LAYER_CAPACITY as i32 {
            let mut particle = base.clone();
            particle.age = age;
            capped.add(particle);
        }
        assert_eq!(capped.layer(0).len(), ParticleSystem::LAYER_CAPACITY);
        let mut newest = base.clone();
        newest.age = ParticleSystem::LAYER_CAPACITY as i32;
        capped.add(newest);
        assert_eq!(capped.layer(0).len(), ParticleSystem::LAYER_CAPACITY);
        // Index 0 (age 0) was dropped; the oldest remaining is age 1.
        assert_eq!(capped.layer(0)[0].age, 1);
        assert_eq!(
            capped.layer(0)[ParticleSystem::LAYER_CAPACITY - 1].age,
            ParticleSystem::LAYER_CAPACITY as i32
        );
    }

    #[test]
    fn tick_continues_after_death_and_the_system_removes_it() {
        let mut state = spawn(ParticleKind::Xn, 0, PIN_POSITION, PIN_MOTION, PIN_BLOCK);
        let mut ticks = 0;
        while !state.dead {
            state.tick(&[]);
            ticks += 1;
            assert!(ticks <= 100, "particle never died");
        }
        assert_eq!(state.age, state.max_age + 1);
        let position_at_death = state.position;
        let age_at_death = state.age;

        // Native w_() keeps running after K(): age and motion still advance.
        state.tick(&[]);
        assert!(state.dead);
        assert_eq!(state.age, age_at_death + 1);
        assert_ne!(state.position, position_at_death);

        let mut system = ParticleSystem::new();
        system.add(state);
        system.tick(&[]);
        assert!(system.layer(0).is_empty());
        assert!(system.is_empty());
    }
}
