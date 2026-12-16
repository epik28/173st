//! Additive, pure decision models for the narrow Beta 1.7.3 mob/entity layer
//! frozen by `ENTITIES-001-C01`.
//!
//! Everything here is deterministic: the only randomness is the Java LCG in
//! [`crate::java_random::JavaRandom`] seeded explicitly by the caller. The
//! models never touch the filesystem, GUI, world data or other engine modules;
//! they reproduce the *decisions* of the native `jc/ls/ii/gz/fw/cy` methods on
//! the synthetic 16x4x16 grid used by the frozen native corpus.
//!
//! Deliberately out of scope: GoalSelector, breeding, natural world spawning,
//! later-version mechanics, rendering and side effects outside the returned
//! event lists.

/// Mob type registry as captured from the native `jc` maps.
pub mod registry {
    /// The mob types implemented by this layer: the four ENTITIES-001 types
    /// plus the four ENTITIES-004 v2 types.
    ///
    /// The declaration order keeps the v1 variants first so
    /// [`Self::ALL`] and every existing v1 consumer stay unchanged.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum MobKind {
        Creeper,
        Pig,
        Sheep,
        Zombie,
        Chicken,
        Cow,
        Skeleton,
        Spider,
    }

    impl MobKind {
        /// The four in-scope mobs of the frozen ENTITIES-001 corpus, in its
        /// lexicographic order.
        pub const ALL: [Self; 4] = [Self::Creeper, Self::Pig, Self::Sheep, Self::Zombie];

        /// The four mobs of the frozen ENTITIES-004 v2 corpus, in the
        /// document's lexicographic order.
        pub const V2_CORPUS: [Self; 4] = [Self::Chicken, Self::Cow, Self::Skeleton, Self::Spider];

        /// Parses one of the eight exact native registry names.
        #[must_use]
        pub fn parse(name: &str) -> Option<Self> {
            match name {
                "Creeper" => Some(Self::Creeper),
                "Pig" => Some(Self::Pig),
                "Sheep" => Some(Self::Sheep),
                "Zombie" => Some(Self::Zombie),
                "Chicken" => Some(Self::Chicken),
                "Cow" => Some(Self::Cow),
                "Skeleton" => Some(Self::Skeleton),
                "Spider" => Some(Self::Spider),
                _ => None,
            }
        }

        /// The exact native registry name.
        #[must_use]
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Creeper => "Creeper",
                Self::Pig => "Pig",
                Self::Sheep => "Sheep",
                Self::Zombie => "Zombie",
                Self::Chicken => "Chicken",
                Self::Cow => "Cow",
                Self::Skeleton => "Skeleton",
                Self::Spider => "Spider",
            }
        }

        /// True for the hostile mobs (native `gz` subclasses).
        #[must_use]
        pub const fn is_monster(self) -> bool {
            matches!(
                self,
                Self::Creeper | Self::Zombie | Self::Skeleton | Self::Spider
            )
        }

        /// Hurt sound emitted by native `ls.a(sn,int)`.
        #[must_use]
        pub const fn hurt_sound(self) -> &'static str {
            match self {
                Self::Creeper => "sound:mob.creeper",
                Self::Pig => "sound:mob.pig",
                Self::Sheep => "sound:mob.sheep",
                Self::Zombie => "sound:mob.zombiehurt",
                Self::Chicken => "sound:mob.chickenhurt",
                Self::Cow => "sound:mob.cowhurt",
                Self::Skeleton => "sound:mob.skeletonhurt",
                Self::Spider => "sound:mob.spider",
            }
        }

        /// Item id dropped by native `ls.q()` in the frozen setup.
        ///
        /// The ENTITIES-004 v2 document has no drops row, so the four v2 types
        /// return `-1` (not captured) instead of inventing an item id.
        #[must_use]
        pub const fn drop_item_id(self) -> i32 {
            match self {
                Self::Creeper => 289, // gunpowder
                Self::Pig => 319,     // raw porkchop
                Self::Sheep => 35,    // wool
                Self::Zombie => 288,  // rotten flesh
                Self::Chicken | Self::Cow | Self::Skeleton | Self::Spider => -1,
            }
        }

        /// Native constructor size and max health, as pinned by the C01 oracle.
        ///
        /// `None` for the v1 types (their sizes were never part of a frozen
        /// document); the values for the v2 types come from `mobV2` in
        /// `tools/oracle/src/EntityMobOracle.java`, which observes the real
        /// constructors of the pinned JAR.
        #[must_use]
        pub const fn v2_profile(self) -> Option<super::v2::MobProfile> {
            match self {
                Self::Chicken => Some(super::v2::MobProfile {
                    width: 0.3,
                    height: 0.4,
                    health: 4,
                }),
                Self::Cow => Some(super::v2::MobProfile {
                    width: 0.9,
                    height: 1.3,
                    health: 10,
                }),
                Self::Skeleton => Some(super::v2::MobProfile {
                    width: 0.6,
                    height: 1.8,
                    health: 20,
                }),
                Self::Spider => Some(super::v2::MobProfile {
                    width: 1.4,
                    height: 0.9,
                    health: 20,
                }),
                _ => None,
            }
        }
    }

    /// One row of the native `jc` registry (lexicographically ordered).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct RegistryEntry {
        pub name: &'static str,
        pub native_class: &'static str,
        pub id: i32,
        pub in_scope: bool,
    }

    /// The 24 native registry rows, sorted by name exactly as `registryRows()`
    /// in the frozen native adapter sorts them.
    pub static REGISTRY: [RegistryEntry; 24] = [
        RegistryEntry {
            name: "Arrow",
            native_class: "sl",
            id: 10,
            in_scope: false,
        },
        RegistryEntry {
            name: "Boat",
            native_class: "fz",
            id: 41,
            in_scope: false,
        },
        RegistryEntry {
            name: "Chicken",
            native_class: "ww",
            id: 93,
            in_scope: false,
        },
        RegistryEntry {
            name: "Cow",
            native_class: "bx",
            id: 92,
            in_scope: false,
        },
        RegistryEntry {
            name: "Creeper",
            native_class: "gb",
            id: 50,
            in_scope: true,
        },
        RegistryEntry {
            name: "FallingSand",
            native_class: "ju",
            id: 21,
            in_scope: false,
        },
        RegistryEntry {
            name: "Ghast",
            native_class: "bp",
            id: 56,
            in_scope: false,
        },
        RegistryEntry {
            name: "Giant",
            native_class: "nt",
            id: 53,
            in_scope: false,
        },
        RegistryEntry {
            name: "Item",
            native_class: "hl",
            id: 1,
            in_scope: false,
        },
        RegistryEntry {
            name: "Minecart",
            native_class: "yl",
            id: 40,
            in_scope: false,
        },
        RegistryEntry {
            name: "Mob",
            native_class: "ls",
            id: 48,
            in_scope: false,
        },
        RegistryEntry {
            name: "Monster",
            native_class: "gz",
            id: 49,
            in_scope: false,
        },
        RegistryEntry {
            name: "Painting",
            native_class: "qv",
            id: 9,
            in_scope: false,
        },
        RegistryEntry {
            name: "Pig",
            native_class: "wh",
            id: 90,
            in_scope: true,
        },
        RegistryEntry {
            name: "PigZombie",
            native_class: "ya",
            id: 57,
            in_scope: false,
        },
        RegistryEntry {
            name: "PrimedTnt",
            native_class: "qw",
            id: 20,
            in_scope: false,
        },
        RegistryEntry {
            name: "Sheep",
            native_class: "dl",
            id: 91,
            in_scope: true,
        },
        RegistryEntry {
            name: "Skeleton",
            native_class: "fr",
            id: 51,
            in_scope: false,
        },
        RegistryEntry {
            name: "Slime",
            native_class: "uw",
            id: 55,
            in_scope: false,
        },
        RegistryEntry {
            name: "Snowball",
            native_class: "by",
            id: 11,
            in_scope: false,
        },
        RegistryEntry {
            name: "Spider",
            native_class: "cn",
            id: 52,
            in_scope: false,
        },
        RegistryEntry {
            name: "Squid",
            native_class: "xt",
            id: 94,
            in_scope: false,
        },
        RegistryEntry {
            name: "Wolf",
            native_class: "gi",
            id: 95,
            in_scope: false,
        },
        RegistryEntry {
            name: "Zombie",
            native_class: "uz",
            id: 54,
            in_scope: true,
        },
    ];

    /// Looks up a name in the native registry table.
    #[must_use]
    pub fn lookup(name: &str) -> Option<&'static RegistryEntry> {
        REGISTRY.iter().find(|entry| entry.name == name)
    }
}

/// Entity state and the `ls.a(sn,int)` damage/cooldown decision.
pub mod entity {
    use super::registry::MobKind;

    /// Inputs of the damage decision (the native initial state of the victim).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DamageInput {
        pub health: i32,
        pub max_health: i32,
        /// Native `sn.by` (hurt cooldown) before the call.
        pub hurt_cooldown: i32,
        /// Native `ls.au` (last accumulated damage) before the call.
        pub recent_damage: i32,
        pub amount: i32,
    }

    /// The ordered fields of one native damage observation.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DamageOutcome {
        pub health_before: i32,
        pub amount: i32,
        pub by_before: i32,
        pub applied: bool,
        pub health_after: i32,
        pub by: i32,
        pub z: i32,
        pub au: i32,
        pub aa: i32,
        pub ab: i32,
        pub av: i32,
        /// Event tokens in native order (`effect:2` then the hurt sound).
        pub events: Vec<&'static str>,
    }

    /// Models `ls.a(sn,int)` on the frozen synthetic attacker/victim layout.
    ///
    /// The cooldown gate is `by > E/2` (native f32 division). An attack that is
    /// blocked leaves health, `by`, `Z`, `au`, `aa` and `ab` untouched; an
    /// accepted attack resets `by` to max health and sets `aa`/`ab` to 10.
    #[must_use]
    pub fn apply_damage(kind: MobKind, input: DamageInput) -> DamageOutcome {
        let mut result = DamageOutcome {
            health_before: input.health,
            amount: input.amount,
            by_before: input.hurt_cooldown,
            applied: true,
            health_after: input.health,
            by: input.hurt_cooldown,
            z: 0,
            au: input.recent_damage,
            aa: 0,
            ab: 0,
            av: 0,
            events: Vec::new(),
        };
        if input.health <= 0 {
            result.applied = false;
            return result;
        }

        let half = (input.max_health as f32) / 2.0f32;
        if (input.hurt_cooldown as f32) > half {
            // Invulnerability window. Damage can only chip through when it
            // exceeds the previously accumulated amount; otherwise nothing
            // changes (atomic rejection).
            if input.amount <= input.recent_damage {
                result.applied = false;
                return result;
            }
            result.health_after = input.health - (input.amount - input.recent_damage);
            result.au = input.amount;
            result.applied = false;
            return result;
        }

        result.au = input.amount;
        result.z = input.health;
        result.by = input.max_health;
        result.health_after = input.health - input.amount;
        result.aa = 10;
        result.ab = 10;
        result.events.push("effect:2");
        result.events.push(kind.hurt_sound());
        result
    }
}

/// Death drops: `ls.b(sn)` -> `ls.q()` -> `b(int,int)`/`sn.a(iz,float)`.
pub mod mob_drop {
    use super::registry::MobKind;

    /// Drop id/count and the ordered native events of a death.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DropOutcome {
        pub item_id: i32,
        pub count: i32,
        pub events: Vec<String>,
    }

    /// Models one death in the frozen synthetic world.
    #[must_use]
    pub fn death_drops(kind: MobKind) -> DropOutcome {
        DropOutcome {
            item_id: kind.drop_item_id(),
            count: 1,
            events: vec![
                format!("drop:{}:1", kind.drop_item_id()),
                "effect:3".to_string(),
            ],
        }
    }
}

/// Mob AI decisions: `ii.E()` wander, `gz.g_()` target and `ii.f_()` attack.
pub mod mob {
    use super::registry::MobKind;
    use crate::java_random::JavaRandom;

    /// Result of `ii.E()` on the synthetic world (all ten candidates inspected).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WanderDecision {
        pub path_len: i32,
        pub tx: i32,
        pub ty: i32,
        pub tz: i32,
        pub events: Vec<String>,
    }

    /// Models `ii.E()`: ten candidates, strict `>` on the stand score.
    ///
    /// Monsters score `0.5 - world.c(...)` and passive creatures score `0`;
    /// the frozen synthetic world returns a constant for every candidate, so
    /// the first candidate always wins. All ten candidates still consume RNG
    /// draws, preserving the native stream.
    #[must_use]
    pub fn wander(kind: MobKind, seed: i64, x: f64, y: f64, z: f64) -> WanderDecision {
        let mut rng = JavaRandom::new(seed.wrapping_add(505));
        let mut found = false;
        let mut best = -99_999.0f32;
        let mut tx = -1;
        let mut ty = -1;
        let mut tz = -1;
        for _ in 0..10 {
            let dx = rng.next_int_bound(13).unwrap_or(0);
            let dy = rng.next_int_bound(7).unwrap_or(0);
            let dz = rng.next_int_bound(13).unwrap_or(0);
            let cx = floor_f64(x + f64::from(dx) - 6.0);
            let cy = floor_f64(y + f64::from(dy) - 3.0);
            let cz = floor_f64(z + f64::from(dz) - 6.0);
            let score = if kind.is_monster() { 0.5f32 } else { 0.0f32 };
            if score > best {
                best = score;
                tx = cx;
                ty = cy;
                tz = cz;
                found = true;
            }
        }
        if found {
            WanderDecision {
                path_len: 1,
                tx,
                ty,
                tz,
                events: vec![format!("path_coords:{tx};{ty};{tz}")],
            }
        } else {
            WanderDecision {
                path_len: 0,
                tx: -1,
                ty: -1,
                tz: -1,
                events: Vec::new(),
            }
        }
    }

    fn floor_f64(value: f64) -> i32 {
        // Matches native `in.b(double)` on the in-range corpus coordinates.
        value.floor() as i32
    }

    /// Result of the `g_()` target lookup.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TargetDecision {
        pub found: bool,
        pub tx: i32,
        pub ty: i32,
        pub tz: i32,
    }

    /// Hostile mobs see the injected player within radius 16; passive mobs
    /// have no target (`ii.g_()` returns null).
    #[must_use]
    pub fn target(kind: MobKind, player: (f64, f64, f64)) -> TargetDecision {
        if kind.is_monster() {
            TargetDecision {
                found: true,
                tx: floor_f64(player.0),
                ty: floor_f64(player.1),
                tz: floor_f64(player.2),
            }
        } else {
            TargetDecision {
                found: false,
                tx: -1,
                ty: -1,
                tz: -1,
            }
        }
    }

    /// Result of one `gz.o()`/`ls.o()` tick followed by `ii.a(sn,float)`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AiDecision {
        pub av: i32,
        pub ae: i32,
        pub path_len: i32,
        pub target_found: bool,
        pub attack_cooldown: i32,
        pub player_health: i32,
        pub events: Vec<String>,
    }

    /// Models the frozen AI tick.
    ///
    /// The synthetic player stands 0.4 blocks away, so the native attack range
    /// gate (`< 2.0`) is passed. A creeper only ignites its fuse (sound, no
    /// damage), while a zombie applies `gz.c` damage and enters its 20-tick
    /// attack cooldown. Passive mobs take the `ls.f_()` branch (`av += 1`).
    #[must_use]
    pub fn ai_tick(
        kind: MobKind,
        player_pos: (f64, f64, f64),
        distance: f32,
        player_health: i32,
        attack_damage: i32,
        attack_cooldown_before: i32,
    ) -> AiDecision {
        let mut result = AiDecision {
            av: 0,
            ae: attack_cooldown_before,
            path_len: 0,
            target_found: false,
            attack_cooldown: attack_cooldown_before,
            player_health,
            events: Vec::new(),
        };
        if !kind.is_monster() {
            // ii.f_(): no target -> path is null -> ls.f_() bumps av.
            result.av = 1;
            return result;
        }

        let target = target(kind, player_pos);
        result.target_found = target.found;
        result.events.push(format!(
            "path_entity:{};{};{}",
            target.tx, target.ty, target.tz
        ));
        if attack_cooldown_before > 0 || distance >= 2.0f32 {
            return result;
        }
        match kind {
            MobKind::Creeper => {
                // gb.a(sn,float): fuse starts at zero -> "random.fuse", no hit.
                result.events.push("sound:random.fuse".to_string());
            }
            MobKind::Zombie => {
                // gz.a(sn,float): set cooldown, damage target, emit hurt cues.
                result.ae = 20;
                result.attack_cooldown = 20;
                result.player_health = player_health - attack_damage;
                result.events.push("effect:2".to_string());
                result.events.push("sound:random.hurt".to_string());
            }
            MobKind::Pig | MobKind::Sheep => unreachable!(),
            MobKind::Chicken | MobKind::Cow | MobKind::Skeleton | MobKind::Spider => {
                // ENTITIES-004 types are covered by the `v2` models; this v1
                // tick has no frozen rows for them.
                unreachable!("v1 ai_tick does not cover ENTITIES-004 mobs")
            }
        }
        result
    }
}

/// A* path decision on the synthetic 16x4x16 grid (`fw.a(...)` -> `dh`/`d`).
pub mod path {
    /// Passability of one synthetic grid cell. Mirrors the native adapter's
    /// `grid(x,y,z,input)`: solid outside 0..=15 / 0..=3, and optional walls.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct SyntheticGrid {
        pub walls: bool,
    }

    impl SyntheticGrid {
        /// Native block id at a cell: 0 = air (passable), 1 = stone.
        #[must_use]
        pub fn block_id(self, x: i32, y: i32, z: i32) -> i32 {
            if !(0..=3).contains(&y) || !(0..=15).contains(&x) || !(0..=15).contains(&z) {
                return 1;
            }
            if self.walls && (x == 4 || x == 8 || x == 12) && (1..=3).contains(&y) {
                return 1;
            }
            0
        }

        /// Native `fw` passability check over the entity-sized box.
        /// All cells air -> 1, any solid -> 0. The native adapter uses a world
        /// whose metadata/material answers are constant, so the `-1`/`-2`
        /// branches are never reached in the frozen corpus.
        #[must_use]
        pub fn passable(self, x: i32, y: i32, z: i32, size: (i32, i32, i32)) -> i32 {
            for i in x..x + size.0 {
                for j in y..y + size.1 {
                    for k in z..z + size.2 {
                        if self.block_id(i, j, k) != 0 {
                            return 0;
                        }
                    }
                }
            }
            1
        }
    }

    #[derive(Debug, Clone)]
    struct Point {
        x: i32,
        y: i32,
        z: i32,
        /// Cost from start (`d.e`).
        cost: f32,
        /// Heuristic to goal (`d.f`).
        heuristic: f32,
        /// Heap key (`d.g`).
        total: f32,
        /// Parent in the reconstructed path (`d.h`).
        parent: Option<usize>,
        expanded: bool,
        /// Index in the open heap, or `usize::MAX` when not queued.
        heap_index: usize,
    }

    impl Point {
        fn distance(&self, other: &Self) -> f32 {
            let dx = (other.x - self.x) as f32;
            let dy = (other.y - self.y) as f32;
            let dz = (other.z - self.z) as f32;
            (dx * dx + dy * dy + dz * dz).sqrt()
        }
    }

    /// A binary min-heap with the native `lf` tie-breaking (strict `<`).
    #[derive(Debug, Default)]
    struct OpenHeap {
        items: Vec<usize>,
    }

    impl OpenHeap {
        fn clear(&mut self) {
            self.items.clear();
        }

        fn is_empty(&self) -> bool {
            self.items.is_empty()
        }

        fn add(&mut self, points: &mut [Point], index: usize) {
            points[index].heap_index = self.items.len();
            self.items.push(index);
            self.sift_up(points, points[index].heap_index);
        }

        fn poll(&mut self, points: &mut [Point]) -> usize {
            let result = self.items[0];
            let last = *self.items.last().unwrap();
            self.items.pop();
            if !self.items.is_empty() {
                self.items[0] = last;
                points[last].heap_index = 0;
                self.sift_down(points, 0);
            }
            points[result].heap_index = usize::MAX;
            result
        }

        fn update(&mut self, points: &mut [Point], index: usize, total: f32) {
            let old = points[index].total;
            points[index].total = total;
            if total < old {
                self.sift_up(points, points[index].heap_index);
            } else {
                self.sift_down(points, points[index].heap_index);
            }
        }

        fn sift_up(&mut self, points: &mut [Point], mut index: usize) {
            let moving = self.items[index];
            while index > 0 {
                let parent = (index - 1) / 2;
                // All costs are finite; `>=` is the native strict-`<` inverse.
                if points[moving].total >= points[self.items[parent]].total {
                    break;
                }
                self.items[index] = self.items[parent];
                points[self.items[index]].heap_index = index;
                index = parent;
            }
            self.items[index] = moving;
            points[moving].heap_index = index;
        }

        fn sift_down(&mut self, points: &mut [Point], mut index: usize) {
            let moving = self.items[index];
            loop {
                let left = 2 * index + 1;
                if left >= self.items.len() {
                    break;
                }
                let right = left + 1;
                let mut chosen = left;
                if right < self.items.len()
                    && points[self.items[right]].total < points[self.items[left]].total
                {
                    chosen = right;
                }
                if points[self.items[chosen]].total >= points[moving].total {
                    break;
                }
                self.items[index] = self.items[chosen];
                points[self.items[index]].heap_index = index;
                index = chosen;
            }
            self.items[index] = moving;
            points[moving].heap_index = index;
        }
    }

    /// A path as returned by native `dh`: ordered nodes from start to end.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Path {
        pub nodes: Vec<(i32, i32, i32)>,
        /// Native `dh.c` cursor; a freshly built path starts at zero.
        cursor: usize,
    }

    impl Path {
        /// Native `dh.a`: number of nodes.
        #[must_use]
        pub fn len(&self) -> usize {
            self.nodes.len()
        }

        /// True for an empty (failed) path.
        #[must_use]
        pub fn is_empty(&self) -> bool {
            self.nodes.is_empty()
        }

        /// Native `dh.b()`: true once the cursor reached the node count.
        #[must_use]
        pub fn is_finished(&self) -> bool {
            self.cursor >= self.nodes.len()
        }

        /// Native `dh.c()`: the final node.
        #[must_use]
        pub fn end(&self) -> Option<(i32, i32, i32)> {
            self.nodes.last().copied()
        }
    }

    /// Native `fw` pathfinder on one synthetic grid.
    #[derive(Debug)]
    pub struct PathFinder {
        grid: SyntheticGrid,
        points: Vec<Point>,
        open: OpenHeap,
    }

    impl PathFinder {
        /// Creates a finder over the given synthetic grid.
        #[must_use]
        pub fn new(grid: SyntheticGrid) -> Self {
            Self {
                grid,
                points: Vec::new(),
                open: OpenHeap::default(),
            }
        }

        fn point(&mut self, x: i32, y: i32, z: i32) -> usize {
            if let Some(index) = self
                .points
                .iter()
                .position(|point| point.x == x && point.y == y && point.z == z)
            {
                return index;
            }
            let index = self.points.len();
            self.points.push(Point {
                x,
                y,
                z,
                cost: 0.0,
                heuristic: 0.0,
                total: 0.0,
                parent: None,
                expanded: false,
                heap_index: usize::MAX,
            });
            index
        }

        /// Native `fw.a(sn,int,int,int,d,int)`: optional step-up then falling.
        fn neighbor(
            &mut self,
            x: i32,
            y: i32,
            z: i32,
            size: (i32, i32, i32),
            step_up: i32,
        ) -> Option<usize> {
            let mut point = None;
            let mut cy = y;
            if self.grid.passable(x, cy, z, size) == 1 {
                point = Some(self.point(x, cy, z));
            }
            if point.is_none() && step_up > 0 && self.grid.passable(x, cy + step_up, z, size) == 1 {
                cy += step_up;
                point = Some(self.point(x, cy, z));
            }
            if point.is_some() {
                let mut drops = 0;
                let mut below = 0;
                while cy > 0 {
                    below = self.grid.passable(x, cy - 1, z, size);
                    if below == 1 {
                        drops += 1;
                        if drops >= 4 {
                            return None;
                        }
                        cy -= 1;
                        // The native loop exits before rebinding the point at y=0.
                        if cy <= 0 {
                            break;
                        }
                        point = Some(self.point(x, cy, z));
                    }
                }
                if below == -2 {
                    return None;
                }
            }
            point
        }

        fn build_path(&self, end: usize) -> Path {
            let mut nodes = Vec::new();
            let mut current = end;
            loop {
                let point = &self.points[current];
                nodes.push((point.x, point.y, point.z));
                match point.parent {
                    Some(parent) => current = parent,
                    None => break,
                }
            }
            nodes.reverse();
            Path { nodes, cursor: 0 }
        }

        /// Native `fw.a(sn,double,double,double,float)` core A* search.
        #[must_use]
        pub fn find(
            &mut self,
            start: (i32, i32, i32),
            goal: (i32, i32, i32),
            size: (i32, i32, i32),
            max_distance: f32,
        ) -> Option<Path> {
            self.open.clear();
            let start_index = self.point(start.0, start.1, start.2);
            let goal_index = self.point(goal.0, goal.1, goal.2);
            let start_cost = self.points[start_index].distance(&self.points[goal_index]);
            let start_point = &mut self.points[start_index];
            start_point.cost = 0.0;
            start_point.heuristic = start_cost;
            start_point.total = start_cost;
            self.open.add(&mut self.points, start_index);

            let mut closest = start_index;
            while !self.open.is_empty() {
                let current = self.open.poll(&mut self.points);
                if current == goal_index {
                    return Some(self.build_path(current));
                }
                let current_dist = self.points[current].distance(&self.points[goal_index]);
                let closest_dist = self.points[closest].distance(&self.points[goal_index]);
                if current_dist < closest_dist {
                    closest = current;
                }
                self.points[current].expanded = true;

                let cx = self.points[current].x;
                let cy = self.points[current].y;
                let cz = self.points[current].z;
                let step_up = i32::from(self.grid.passable(cx, cy + 1, cz, size) != 1);
                let candidates = [
                    (cx, cy + 1, cz),
                    (cx - 1, cy, cz),
                    (cx + 1, cy, cz),
                    (cx, cy, cz - 1),
                    (cx, cy, cz + 1),
                ];
                let mut options = [usize::MAX; 5];
                let mut count = 0;
                for (nx, ny, nz) in candidates {
                    if let Some(neighbor) = self.neighbor(nx, ny, nz, size, step_up)
                        && !self.points[neighbor].expanded
                        && self.points[neighbor].distance(&self.points[goal_index]) < max_distance
                    {
                        options[count] = neighbor;
                        count += 1;
                    }
                }

                for &option in options.iter().take(count) {
                    let step = self.points[current].distance(&self.points[option]);
                    let cost = self.points[current].cost + step;
                    let in_open = self.points[option].heap_index != usize::MAX;
                    if in_open && cost >= self.points[option].cost {
                        continue;
                    }
                    let heuristic = self.points[option].distance(&self.points[goal_index]);
                    let neighbor = &mut self.points[option];
                    neighbor.parent = Some(current);
                    neighbor.cost = cost;
                    neighbor.heuristic = heuristic;
                    let total = neighbor.cost + neighbor.heuristic;
                    neighbor.total = total;
                    if in_open {
                        self.open.update(&mut self.points, option, total);
                    } else {
                        self.open.add(&mut self.points, option);
                    }
                }
            }
            if closest == start_index {
                None
            } else {
                Some(self.build_path(closest))
            }
        }
    }

    /// Runs the two native path queries used by the frozen corpus.
    ///
    /// The by-coords query targets integer `(14,1,14)` with the native `+0.5`
    /// convention; the by-entity query targets the same synthetic destination.
    #[must_use]
    pub fn decision(input: &str) -> (Option<Path>, Option<Path>) {
        let grid = SyntheticGrid {
            walls: input == "wall",
        };
        let size = (1, 2, 1); // floor(0.6+1), floor(1.8+1), floor(0.6+1)
        let by_coords = PathFinder::new(grid).find((1, 1, 1), (14, 1, 14), size, 48.0);
        let by_entity = PathFinder::new(grid).find((1, 1, 1), (14, 1, 14), size, 48.0);
        (by_coords, by_entity)
    }
}

/// Spawner decision: `cy.n_()` with deterministic world RNG.
pub mod spawn {
    use super::registry::MobKind;
    use crate::java_random::JavaRandom;

    /// Result of one native spawner tick.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SpawnDecision {
        pub delay_before: i32,
        pub delay_after: i32,
        /// Raw bits of native `cy.b` after the tick.
        pub delay_bits: u64,
        pub spawned: bool,
        /// Raw bits of the fixed spawn coordinates emitted by the corpus.
        pub x_bits: u64,
        pub y_bits: u64,
        pub z_bits: u64,
        pub events: Vec<&'static str>,
    }

    /// Models `cy.n_()` on the frozen synthetic world.
    ///
    /// The world RNG is `Random(seed + 1101)`. The frozen world reports six
    /// nearby entities for `input == "wall"` (native cap: 6 in an 8x4x8 box),
    /// so spawning aborts immediately there. Passive mobs do not pass the
    /// native `ls.d()` spawn gate in this synthetic setup; hostile mobs spawn
    /// on all four attempts and reset the delay each time.
    #[must_use]
    pub fn tick(kind: MobKind, seed: i64, tick: i32, input: &str) -> SpawnDecision {
        let mut rng = JavaRandom::new(seed.wrapping_add(1101));
        // Three native nextFloat() draws for the smoke/flame origin.
        let _ = rng.next_float();
        let _ = rng.next_float();
        let _ = rng.next_float();

        let delay_before: i32 = if tick == 0 { -1 } else { 0 };
        let mut b = 0.0f64;
        let increment = 1000.0f32 / (delay_before.wrapping_add(200) as f32);
        b += f64::from(increment);
        while b > 360.0 {
            b -= 360.0;
        }

        let mut events = vec!["particle:smoke", "particle:flame"];
        let mut spawned = false;

        let mut delay = delay_before;
        if delay == -1 {
            delay = 200 + rng.next_int_bound(600).unwrap_or(0);
        }
        if delay > 0 {
            delay -= 1;
        } else if input == "wall" {
            // Six entities in the 8x4x8 box: reset delay and abort.
            delay = 200 + rng.next_int_bound(600).unwrap_or(0);
        } else {
            for _ in 0..4 {
                // Native spawn-position draws from the world RNG (order matters).
                let _ = rng.next_double();
                let _ = rng.next_double();
                let _ = rng.next_int_bound(3);
                let _ = rng.next_double();
                let _ = rng.next_double();
                let _ = rng.next_float();
                if kind.is_monster() {
                    events.push("spawn");
                    for _ in 0..20 {
                        // Each particle position consumes three nextFloat draws.
                        let _ = rng.next_float();
                        let _ = rng.next_float();
                        let _ = rng.next_float();
                        events.push("particle:smoke");
                        events.push("particle:flame");
                    }
                    // ls.V(): twenty "explode" particles on the spawn effect.
                    events.extend(std::iter::repeat_n("particle:explode", 20));
                    spawned = true;
                    delay = 200 + rng.next_int_bound(600).unwrap_or(0);
                }
            }
        }

        SpawnDecision {
            delay_before,
            delay_after: delay,
            delay_bits: b.to_bits(),
            spawned,
            x_bits: 8.5f64.to_bits(),
            y_bits: 4.0f64.to_bits(),
            z_bits: 8.5f64.to_bits(),
            events,
        }
    }
}

/// ENTITIES-004 v2: the four additional Beta 1.7.3 mob types and their native
/// decisions.
///
/// The models reproduce the frozen `native_v2.tsv` protocol captured by
/// `EntityMobOracle v2` from `Unsafe`-allocated subclasses of the pinned client
/// classes. Each scenario starts from fresh synthetic entities, so its RNG
/// stream is independent; every model draws in the same order as the native
/// method it mirrors.
pub mod v2 {
    use super::registry::{MobKind, REGISTRY};
    use crate::geometry::Aabb;
    use crate::java_compat::f64_to_i32;
    use crate::java_random::JavaRandom;
    use crate::math::{floor_f64, sqrt_f64_to_f32};
    use crate::motion::{MotionState, Surface, TravelInput, travel_with_ladder_query};

    /// Static provenance header of the frozen v2 native capture.
    ///
    /// These are the protocol constants recorded by C01 (JAR hash, 25 class
    /// hashes and the eight row schemas), not computed results.
    pub const DOCUMENT_HEADER: &str = concat!(
        "#ENTITIES_NATIVE_V2 2 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\n",
        "#class_sha256 sn b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be\n",
        "#class_sha256 ls b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078\n",
        "#class_sha256 gs 52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202\n",
        "#class_sha256 ii ab344d121ef7f2adfb4e7625020bb924d8a7f80a8eebe61d37909916f51b7e7a\n",
        "#class_sha256 bg 1ec2f78d6b83857057aba06f728e62b4559fdfc54f0f98a2c79735e3ef21f991\n",
        "#class_sha256 gz 1754401116a87cd6237ccf135a4703affee9087d44a856fcd66f099801795088\n",
        "#class_sha256 jc 2097eee35d1de249a4bb5fa097e54bed51783c04349f7d2907d6013a1a41da21\n",
        "#class_sha256 fw 1be5650e3527a05a418a85e13b3651fb858b322003ae8dbde15c5ef31e36c660\n",
        "#class_sha256 dh 46cf2daccf44a8f3cd16b1b1b0abb73a949ce98beee3057591948348c1a08611\n",
        "#class_sha256 d 3c21b8d3e20430f8ef8f1deff88a4cbd9c10c1461ef978541e11c0fd5beb1bb5\n",
        "#class_sha256 hl 403c67f6e31523ad11931b707effdaedf34a49154b9e1138b7d55ef5b3b1f665\n",
        "#class_sha256 ju 0e9cdae6a5ae0ea2e6199e0d690fd8c7d93c056cf0696de33f66c401d997fb25\n",
        "#class_sha256 cy 7c02938b60b4198e68f8565a3f178b00ff86b1c3e67cefba325eed8e462ce653\n",
        "#class_sha256 fd b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100\n",
        "#class_sha256 eq 81a4cf4a682b2c830e78160d944aa71342e2f6b6d415863c9f18600b08cd191f\n",
        "#class_sha256 iz 3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6\n",
        "#class_sha256 nu a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a\n",
        "#class_sha256 bx b2623c9b8efb769a232d1971a0930b744dd7ecefb6f05743a94cbf36c4d858d2\n",
        "#class_sha256 ww bbc5d93b2f1fca90312343baa9b52694e339c4e9d5817bc1548b5b2082ed4dab\n",
        "#class_sha256 cn eab8ff832ffed1ab433ddbd5c6ca8a7ee56f660f54a3db8cf7c68110d598be62\n",
        "#class_sha256 fr 0d0c0af7691d2ddca6f2462d17176ca43fc55a0b4c57a197adbe97e5f676a057\n",
        "#class_sha256 sl 2ba2e27fbc558a78b87c26316968cd5e9595656b96c861b2975cae79201d3a45\n",
        "#class_sha256 gm f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7\n",
        "#class_sha256 uu caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845\n",
        "#class_sha256 ix 03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009\n",
        "#row registry name class id in_scope\n",
        "#row wander case_id mob seed tick input path_len tx ty tz events\n",
        "#row panic case_id mob seed tick input health_before amount by_before applied health_after by au aa ab aP aQ aR ac events\n",
        "#row target case_id mob seed tick input found tx ty tz brightness\n",
        "#row melee case_id mob seed tick input distance ae_before ae_after damage target_health_before target_health_after events\n",
        "#row leap case_id mob seed tick input distance on_ground ae_before ae_after aP aQ aR target_found events\n",
        "#row climb case_id mob seed tick input wall steps aY p aQ aP\n",
        "#row arrow case_id mob seed tick input distance ae_before ae_after fired yaw sound_pitch arrow_y far_fired far_ae_after events\n",
    );

    /// The eight registry names the v2 document marks in scope.
    pub const IN_SCOPE: [&str; 8] = [
        "Chicken", "Cow", "Creeper", "Pig", "Sheep", "Skeleton", "Spider", "Zombie",
    ];

    /// True when the v2 native registry marks `name` in scope.
    #[must_use]
    pub fn in_scope(name: &str) -> bool {
        IN_SCOPE.contains(&name)
    }

    /// Native constructor facts for one mob (size and initial health).
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct MobProfile {
        pub width: f32,
        pub height: f32,
        pub health: i32,
    }

    /// The native bottom-center box the C01 oracle installs on a v2 mob.
    ///
    /// Java widens the `f32` width to `f64` before halving it; the same order is
    /// kept here so the box edges are bit-identical.
    #[must_use]
    pub fn mob_box(kind: MobKind, position: [f64; 3]) -> Option<Aabb> {
        kind.v2_profile().map(|profile| {
            let half = f64::from(profile.width) / 2.0;
            Aabb::new(
                [position[0] - half, position[1], position[2] - half],
                [
                    position[0] + half,
                    position[1] + f64::from(profile.height),
                    position[2] + half,
                ],
            )
        })
    }

    /// Typed errors of the v2 models and document.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum V2Error {
        /// The mob has no v2 corpus scenario.
        UnsupportedMob(MobKind),
        /// The frozen matrix only contains ticks 0 and 1.
        InvalidTick(i32),
        /// The input name is neither `air` nor `wall`.
        InvalidInput,
        /// The native hurt reaction retries with `Math.random()` when the
        /// attacker and victim are at the same position; a deterministic model
        /// rejects that unreachable-in-corpus case instead of inventing randomness.
        CoincidentAttacker,
    }

    impl std::fmt::Display for V2Error {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::UnsupportedMob(kind) => {
                    write!(formatter, "unsupported v2 mob: {}", kind.as_str())
                }
                Self::InvalidTick(tick) => write!(formatter, "invalid v2 tick: {tick}"),
                Self::InvalidInput => formatter.write_str("invalid v2 input name"),
                Self::CoincidentAttacker => {
                    formatter.write_str("attacker and victim positions coincide")
                }
            }
        }
    }

    impl std::error::Error for V2Error {}

    /// The two synthetic-world inputs of the v2 corpus.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Input {
        Air,
        Wall,
    }

    impl Input {
        /// Parses the exact native input name.
        #[must_use]
        pub fn parse(text: &str) -> Option<Self> {
            match text {
                "air" => Some(Self::Air),
                "wall" => Some(Self::Wall),
                _ => None,
            }
        }

        /// The exact native input name.
        #[must_use]
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Air => "air",
                Self::Wall => "wall",
            }
        }
    }

    /// One row of the 64-case v2 input matrix.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Case {
        pub mob: MobKind,
        pub seed: i64,
        pub tick: i32,
        pub input: Input,
    }

    /// The 64 frozen v2 cases in document order.
    #[must_use]
    pub fn corpus_cases() -> Vec<Case> {
        let mut cases = Vec::with_capacity(64);
        for mob in MobKind::V2_CORPUS {
            for seed in [0i64, 1, 42, 12_345] {
                for tick in [0i32, 1] {
                    for input in [Input::Air, Input::Wall] {
                        cases.push(Case {
                            mob,
                            seed,
                            tick,
                            input,
                        });
                    }
                }
            }
        }
        cases
    }

    fn event_field<S: AsRef<str>>(tokens: &[S]) -> String {
        if tokens.is_empty() {
            "-".to_string()
        } else {
            tokens
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",")
        }
    }

    /// Native stand score `ii.a`/`gz.a`/`bg.a` in the synthetic world.
    ///
    /// The world reports light `0.0` and block id `0` below the candidate, so
    /// the `bg` grass-block bonus never applies. All ten candidates see the same
    /// score and the first one wins the native strict `>` comparison.
    fn stand_score(kind: MobKind, light: f32) -> f32 {
        match kind {
            MobKind::Chicken | MobKind::Cow | MobKind::Pig | MobKind::Sheep => light - 0.5,
            MobKind::Skeleton | MobKind::Spider | MobKind::Creeper | MobKind::Zombie => 0.5 - light,
        }
    }

    /// One `ii.E()` wander decision.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WanderOutcome {
        pub path_len: i32,
        pub tx: i32,
        pub ty: i32,
        pub tz: i32,
        pub events: Vec<String>,
    }

    /// Models `ii.E()` on the frozen v2 synthetic world.
    ///
    /// The C01 adapter seeds `sn.bs` with `Random(seed + 2101)` and stands the
    /// mob at `(8.5, 2.5, 8.5)`. Ten candidates each draw `nextInt(13)`,
    /// `nextInt(7)`, `nextInt(13)` in that order.
    #[must_use]
    pub fn animal_wander(kind: MobKind, seed: i64) -> WanderOutcome {
        let mut rng = JavaRandom::new(seed.wrapping_add(2101));
        let mut best = -99_999.0f32;
        let mut tx = -1;
        let mut ty = -1;
        let mut tz = -1;
        let mut found = false;
        for _ in 0..10 {
            let dx = rng.next_int_bound(13).unwrap_or(0);
            let dy = rng.next_int_bound(7).unwrap_or(0);
            let dz = rng.next_int_bound(13).unwrap_or(0);
            let x = floor_f64(8.5 + f64::from(dx) - 6.0);
            let y = floor_f64(2.5 + f64::from(dy) - 3.0);
            let z = floor_f64(8.5 + f64::from(dz) - 6.0);
            let score = stand_score(kind, 0.0);
            if score > best {
                best = score;
                tx = x;
                ty = y;
                tz = z;
                found = true;
            }
        }
        if found {
            WanderOutcome {
                path_len: 1,
                tx,
                ty,
                tz,
                events: vec![format!("path_coords:{tx};{ty};{tz}")],
            }
        } else {
            WanderOutcome {
                path_len: 0,
                tx: -1,
                ty: -1,
                tz: -1,
                events: Vec::new(),
            }
        }
    }

    /// Inputs of the native hurt reaction.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct HurtInput {
        pub health: i32,
        pub max_health: i32,
        pub by_before: i32,
        pub recent_damage: i32,
        pub amount: i32,
        pub attacker: [f64; 3],
        pub victim: [f64; 3],
        pub yaw: f32,
    }

    /// The ordered fields of one native hurt observation.
    #[derive(Debug, Clone, PartialEq)]
    pub struct PanicOutcome {
        pub health_before: i32,
        pub amount: i32,
        pub by_before: i32,
        pub applied: bool,
        pub health_after: i32,
        pub by: i32,
        pub au: i32,
        pub aa: i32,
        pub ab: i32,
        pub a_p: f64,
        pub a_q: f64,
        pub a_r: f64,
        pub ac: f32,
        pub events: Vec<&'static str>,
    }

    /// Models `ls.a(sn,int)` plus the native knockback `ls.a(sn,int,DD)`.
    ///
    /// Motion starts at zero (fresh v2 mob). The knockback keeps the native
    /// operation order: `f32` distance, `0.4f` widened to `f64`, `aP / 2.0`
    /// then `-= dx / (double) d * (double) 0.4f`, and the `aQ` cap.
    /// The two hurt-sound `nextFloat()` draws only build the unobserved pitch,
    /// so they are not carried in the outcome.
    pub fn hurt_reaction(kind: MobKind, input: HurtInput) -> Result<PanicOutcome, V2Error> {
        let mut outcome = PanicOutcome {
            health_before: input.health,
            amount: input.amount,
            by_before: input.by_before,
            applied: true,
            health_after: input.health,
            by: input.by_before,
            au: input.recent_damage,
            aa: 0,
            ab: 0,
            a_p: 0.0,
            a_q: 0.0,
            a_r: 0.0,
            ac: 0.0,
            events: Vec::new(),
        };
        if input.health <= 0 {
            outcome.applied = false;
            return Ok(outcome);
        }

        let half = input.max_health as f32 / 2.0f32;
        if (input.by_before as f32) > half {
            if input.amount <= input.recent_damage {
                outcome.applied = false;
                return Ok(outcome);
            }
            outcome.health_after = input.health - (input.amount - input.recent_damage);
            outcome.au = input.amount;
            outcome.applied = false;
            return Ok(outcome);
        }

        outcome.au = input.amount;
        outcome.by = input.max_health;
        outcome.health_after = input.health - input.amount;
        outcome.aa = 10;
        outcome.ab = 10;

        let dx = input.attacker[0] - input.victim[0];
        let dz = input.attacker[2] - input.victim[2];
        if dx * dx + dz * dz < 1.0e-4 {
            return Err(V2Error::CoincidentAttacker);
        }
        let distance = sqrt_f64_to_f32(dx * dx + dz * dz);
        outcome.a_p = 0.0 - dx / f64::from(distance) * f64::from(0.4f32);
        outcome.a_q = 0.0 + 0.400_000_005_960_464_5;
        outcome.a_r = 0.0 - dz / f64::from(distance) * f64::from(0.4f32);
        if outcome.a_q > 0.400_000_005_960_464_5 {
            outcome.a_q = 0.400_000_005_960_464_5;
        }
        // Native uses the f32 value of pi widened to f64, then narrows to f32.
        outcome.ac = (dz.atan2(dx) * 180.0 / f64::from(std::f32::consts::PI)) as f32 - input.yaw;
        outcome.events.push("effect:2");
        outcome.events.push(kind.hurt_sound());
        Ok(outcome)
    }

    /// The frozen panic scenario of one Cow/Chicken case.
    ///
    /// The attacker stands at `(9.5, 2.0, 9.5)`, the victim at
    /// `(8.5, 2.0, 8.5)`. `tick == 0` starts from no hurt cooldown; `tick == 1`
    /// starts from the native `by = 300`, `au = 5` window where the 2-damage hit
    /// is rejected atomically. The adapter pins `ls.E = 20` for every v2 mob.
    pub fn animal_panic(kind: MobKind, tick: i32) -> Result<PanicOutcome, V2Error> {
        let profile = kind.v2_profile().ok_or(V2Error::UnsupportedMob(kind))?;
        hurt_reaction(
            kind,
            HurtInput {
                health: profile.health,
                max_health: 20,
                by_before: if tick == 0 { 0 } else { 300 },
                recent_damage: if tick == 0 { 0 } else { 5 },
                amount: 2,
                attacker: [9.5, 2.0, 9.5],
                victim: [8.5, 2.0, 8.5],
                yaw: 0.0,
            },
        )
    }

    /// Result of the `g_()` target lookup.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct TargetOutcome {
        pub brightness: f32,
        pub found: bool,
        pub tx: i32,
        pub ty: i32,
        pub tz: i32,
    }

    /// Models `gz.g_()` and the Spider override `cn.g_()`.
    ///
    /// The Spider only targets when `brightness < 0.5`; the `gz` types also
    /// require the target to be visible (`e(sn)`). Passive mobs inherit the
    /// `ii.g_()` null result. Coordinates use Java's truncating cast.
    #[must_use]
    pub fn monster_target(
        kind: MobKind,
        brightness: f32,
        player: Option<[f64; 3]>,
        can_see: bool,
    ) -> TargetOutcome {
        let visible = match kind {
            MobKind::Spider => {
                if brightness < 0.5 {
                    player
                } else {
                    None
                }
            }
            MobKind::Skeleton | MobKind::Creeper | MobKind::Zombie => player.filter(|_| can_see),
            MobKind::Chicken | MobKind::Cow | MobKind::Pig | MobKind::Sheep => None,
        };
        match visible {
            Some(position) => TargetOutcome {
                brightness,
                found: true,
                tx: f64_to_i32(position[0]),
                ty: f64_to_i32(position[1]),
                tz: f64_to_i32(position[2]),
            },
            None => TargetOutcome {
                brightness,
                found: false,
                tx: -1,
                ty: -1,
                tz: -1,
            },
        }
    }

    /// Result of `gz.a(sn,float)` on a Spider.
    #[derive(Debug, Clone, PartialEq)]
    pub struct MeleeOutcome {
        pub distance: f32,
        pub ae_before: i32,
        pub ae_after: i32,
        pub damage: i32,
        pub target_health_before: i32,
        pub target_health_after: i32,
        pub events: Vec<&'static str>,
    }

    /// Models the native melee call: `ae <= 0`, `distance < 2.0f` and the
    /// vertical box overlap gate. A hit resets `ae` to 20 and hurts the player
    /// (`gs` hurt sound), exactly as the v2 melee rows capture.
    #[must_use]
    pub fn spider_melee(
        distance: f32,
        ae_before: i32,
        damage: i32,
        target_health: i32,
        target_box: Aabb,
        spider_box: Aabb,
    ) -> MeleeOutcome {
        let overlaps =
            target_box.max[1] > spider_box.min[1] && target_box.min[1] < spider_box.max[1];
        let hit = ae_before <= 0 && distance < 2.0f32 && overlaps;
        MeleeOutcome {
            distance,
            ae_before,
            ae_after: if hit { 20 } else { ae_before },
            damage,
            target_health_before: target_health,
            target_health_after: if hit {
                target_health - damage
            } else {
                target_health
            },
            events: if hit {
                vec!["effect:2", "sound:random.hurt"]
            } else {
                Vec::new()
            },
        }
    }

    /// Result of the Spider leap decision inside `cn.a(sn,float)`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct LeapOutcome {
        pub distance: f32,
        pub on_ground: bool,
        pub ae_before: i32,
        pub ae_after: i32,
        pub a_p: f64,
        pub a_q: f64,
        pub a_r: f64,
        pub target_found: bool,
        pub events: Vec<&'static str>,
    }

    /// Models the leap branch of `cn.a(sn,float)`.
    ///
    /// RNG order is native: the brightness check may draw `nextInt(100)`, then
    /// a distance in `(2, 6)` draws exactly one `nextInt(10)` even when the
    /// Spider is airborne. The frozen scenario has `distance = 4.0`; the
    /// `super.a` branch cannot land a hit there, so `ae` is unchanged and the
    /// AI tick that would set `ii.d` is not part of this scenario.
    #[must_use]
    #[allow(clippy::too_many_arguments)] // one frozen scenario has eight independent captures
    #[allow(clippy::collapsible_if)] // collapsing would skip the native nextInt(10) when airborne
    pub fn spider_leap(
        seed: i64,
        on_ground: bool,
        distance: f32,
        brightness: f32,
        target: [f64; 3],
        position: [f64; 3],
        ae_before: i32,
        motion: [f64; 3],
    ) -> LeapOutcome {
        let mut rng = JavaRandom::new(seed.wrapping_add(2817));
        let mut a_p = motion[0];
        let mut a_q = motion[1];
        let mut a_r = motion[2];
        let mut target_found = false;

        if brightness > 0.5 && rng.next_int_bound(100).unwrap_or(1) == 0 {
            // Native clears `ii.d` and returns without moving.
            target_found = false;
        } else if distance > 2.0f32 && distance < 6.0f32 && rng.next_int_bound(10).unwrap_or(1) == 0
        {
            if on_ground {
                let dx = target[0] - position[0];
                let dz = target[2] - position[2];
                let horizontal = sqrt_f64_to_f32(dx * dx + dz * dz);
                a_p = dx / f64::from(horizontal) * 0.5 * 0.800_000_011_920_929
                    + a_p * 0.200_000_002_980_232_24;
                a_r = dz / f64::from(horizontal) * 0.5 * 0.800_000_011_920_929
                    + a_r * 0.200_000_002_980_232_24;
                a_q = 0.400_000_005_960_464_5;
            }
        }
        // else: gz.a(target, distance) cannot land at distance 4.0.

        LeapOutcome {
            distance,
            on_ground,
            ae_before,
            ae_after: ae_before,
            a_p,
            a_q,
            a_r,
            target_found,
            events: Vec::new(),
        }
    }

    /// Result of the three-step Spider climb scenario.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ClimbOutcome {
        pub wall: bool,
        pub steps: i32,
        pub collided_horizontally: bool,
        pub on_ladder: bool,
        pub a_q: u64,
        pub a_p: u64,
    }

    /// Models three `ls.a_(0.0f, 1.0f)` calls on the Spider.
    ///
    /// The mob stands at `(8.25, 2.0, 8.5)` facing -90 degrees. With
    /// `collision` the synthetic world reports one solid box
    /// `(9.0, 2.0, 0.0)-(10.0, 3.8, 16.0)`; without it the world is empty.
    /// `cn.p()` is the Spider override returning `isCollidedHorizontally`, so
    /// the native ladder clamp and the post-move `motionY = 0.2` both follow
    /// the previous move. The `wall` input of the corpus only changes the
    /// friction block id to stone, whose `0.6f * 0.91f` is bit-identical to
    /// the air friction `0.54600006f`.
    #[must_use]
    pub fn spider_climb(collision: bool, steps: usize) -> ClimbOutcome {
        let profile = MobKind::Spider
            .v2_profile()
            .expect("the Spider profile is part of the v2 contract");
        let half = f64::from(profile.width) / 2.0;
        let height = f64::from(profile.height);
        let mut state = MotionState::new([8.25, 2.0, 8.5]);
        state.bbox = Aabb::new(
            [8.25 - half, 2.0, 8.5 - half],
            [8.25 + half, 2.0 + height, 8.5 + half],
        );
        state.y_size = 0.0;
        state.y_offset = 0.0;
        state.step_height = 0.0;
        state.fall_distance = 0.0;
        state.yaw_degrees = -90.0;
        state.on_ground = true; // mobV2 sets sn.aX = true.
        let colliders = if collision {
            vec![Aabb::new([9.0, 2.0, 0.0], [10.0, 3.8, 16.0])]
        } else {
            Vec::new()
        };
        let input = TravelInput {
            strafe: 0.0,
            forward: 1.0,
            yaw_degrees: -90.0,
            jump: false,
            sneaking: false,
        };
        for _ in 0..steps {
            travel_with_ladder_query(&mut state, input, &colliders, Surface::Air, |motion| {
                motion.collided_horizontally
            });
        }
        ClimbOutcome {
            wall: collision,
            steps: i32::try_from(steps).unwrap_or(i32::MAX),
            collided_horizontally: state.collided_horizontally,
            on_ladder: state.collided_horizontally,
            a_q: state.velocity[1].to_bits(),
            a_p: state.velocity[0].to_bits(),
        }
    }

    /// Result of the Skeleton arrow decision `fr.a(sn,float)`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct ArrowOutcome {
        pub distance: f32,
        pub ae_before: i32,
        pub ae_after: i32,
        pub fired: bool,
        pub yaw: f32,
        pub sound_pitch: f32,
        pub arrow_y: Option<f64>,
        pub far_fired: bool,
        pub far_ae_after: i32,
        pub events: Vec<&'static str>,
    }

    /// Models one `fr.a(sn,float)` call plus the far-distance control call.
    ///
    /// The near call uses `distance`; the second call uses `far_distance` with
    /// `ae` reset to zero, exactly like the C01 adapter. `dx`/`dz` are the
    /// target offsets. Only the decision and its fields are modelled: the
    /// arrow flight and the arrow's own unseeded `Random` are out of scope.
    #[must_use]
    pub fn skeleton_arrow(
        seed: i64,
        ae_before: i32,
        distance: f32,
        far_distance: f32,
        dx: f64,
        dz: f64,
    ) -> ArrowOutcome {
        let profile = MobKind::Skeleton
            .v2_profile()
            .expect("the Skeleton profile is part of the v2 contract");
        let mut rng = JavaRandom::new(seed.wrapping_add(3001));
        let mut outcome = ArrowOutcome {
            distance,
            ae_before,
            ae_after: ae_before,
            fired: false,
            yaw: 0.0,
            sound_pitch: 0.0,
            arrow_y: None,
            far_fired: false,
            far_ae_after: 0,
            events: Vec::new(),
        };
        if distance < 10.0f32 {
            if outcome.ae_after == 0 {
                // sl(fd, ls): owner y + w() - 0.1, then the adapter adds 1.4f.
                let arrow_y = 2.0 + f64::from(profile.height * 0.85f32) - 0.100_000_001_490_116_12
                    + 1.399_999_976_158_142;
                outcome.arrow_y = Some(arrow_y);
                outcome.sound_pitch = 1.0f32 / (rng.next_float() * 0.4f32 + 0.8f32);
                outcome.events.push("sound:random.bow");
                outcome.events.push("spawn");
                outcome.ae_after = 30;
                outcome.fired = true;
            }
            outcome.yaw = (dz.atan2(dx) * 180.0 / f64::from(std::f32::consts::PI)) as f32 - 90.0f32;
        }
        // The adapter resets `ae` to zero before the far control call, so the
        // far outcome is independent of the near one.
        let mut far_ae = 0;
        if far_distance < 10.0f32 {
            let _ = rng.next_float();
            far_ae = 30;
            outcome.far_fired = true;
        }
        outcome.far_ae_after = far_ae;
        outcome
    }

    /// Builds the complete v2 native document for the ordered cases.
    ///
    /// Returns the whole document or an error; there is never partial output.
    pub fn document(cases: &[Case]) -> Result<String, V2Error> {
        let mut out = String::with_capacity(96 * 1024);
        out.push_str(DOCUMENT_HEADER);
        for entry in REGISTRY {
            out.push_str(&format!(
                "registry\t{}\t{}\t{}\t{}\n",
                entry.name,
                entry.native_class,
                entry.id,
                u8::from(in_scope(entry.name))
            ));
        }
        for case in cases {
            if !MobKind::V2_CORPUS.contains(&case.mob) {
                return Err(V2Error::UnsupportedMob(case.mob));
            }
            if !(0..=1).contains(&case.tick) {
                return Err(V2Error::InvalidTick(case.tick));
            }
            // Native rows repeat the case id and its five-column matrix
            // prefix before the row-specific fields.
            let prefix = format!(
                "{}|{:05}|{}|{}\t{}\t{}\t{}\t{}",
                case.mob.as_str(),
                case.seed,
                case.tick,
                case.input.as_str(),
                case.mob.as_str(),
                case.seed,
                case.tick,
                case.input.as_str()
            );
            match case.mob {
                MobKind::Chicken | MobKind::Cow => {
                    let wander = animal_wander(case.mob, case.seed);
                    out.push_str(&format!(
                        "wander\t{prefix}\t{}\t{}\t{}\t{}\t{}\n",
                        wander.path_len,
                        wander.tx,
                        wander.ty,
                        wander.tz,
                        event_field(&wander.events)
                    ));
                    let panic = animal_panic(case.mob, case.tick)?;
                    out.push_str(&format!(
                        "panic\t{prefix}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:016x}\t{:016x}\t{:016x}\t{:08x}\t{}\n",
                        panic.health_before,
                        panic.amount,
                        panic.by_before,
                        u8::from(panic.applied),
                        panic.health_after,
                        panic.by,
                        panic.au,
                        panic.aa,
                        panic.ab,
                        panic.a_p.to_bits(),
                        panic.a_q.to_bits(),
                        panic.a_r.to_bits(),
                        panic.ac.to_bits(),
                        event_field(&panic.events)
                    ));
                }
                MobKind::Skeleton | MobKind::Spider => {
                    // The synthetic world's light is 0.0f and the player stands
                    // at (10.0, 2.0, 8.5) for the target row.
                    let target = monster_target(case.mob, 0.0, Some([10.0, 2.0, 8.5]), true);
                    out.push_str(&format!(
                        "target\t{prefix}\t{}\t{}\t{}\t{}\t{:08x}\n",
                        u8::from(target.found),
                        target.tx,
                        target.ty,
                        target.tz,
                        target.brightness.to_bits()
                    ));
                    if case.mob == MobKind::Skeleton {
                        let arrow = skeleton_arrow(case.seed, case.tick * 30, 4.0, 12.0, 4.0, 0.0);
                        let arrow_y = arrow.arrow_y.map_or_else(
                            || "-".to_string(),
                            |value| format!("{:016x}", value.to_bits()),
                        );
                        out.push_str(&format!(
                            "arrow\t{prefix}\t{:08x}\t{}\t{}\t{}\t{:08x}\t{:08x}\t{}\t{}\t{}\t{}\n",
                            arrow.distance.to_bits(),
                            arrow.ae_before,
                            arrow.ae_after,
                            u8::from(arrow.fired),
                            arrow.yaw.to_bits(),
                            arrow.sound_pitch.to_bits(),
                            arrow_y,
                            u8::from(arrow.far_fired),
                            arrow.far_ae_after,
                            event_field(&arrow.events)
                        ));
                    } else {
                        let spider_box = mob_box(MobKind::Spider, [8.5, 2.0, 8.5])
                            .expect("the Spider profile is part of the v2 contract");
                        let player_box = Aabb::new([8.6, 2.0, 8.2], [9.2, 3.8, 8.8]);
                        let melee =
                            spider_melee(1.5, case.tick * 30, 2, 100, player_box, spider_box);
                        out.push_str(&format!(
                            "melee\t{prefix}\t{:08x}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                            melee.distance.to_bits(),
                            melee.ae_before,
                            melee.ae_after,
                            melee.damage,
                            melee.target_health_before,
                            melee.target_health_after,
                            event_field(&melee.events)
                        ));
                        let leap = spider_leap(
                            case.seed,
                            case.tick == 0,
                            4.0,
                            0.0,
                            [12.5, 2.0, 8.5],
                            [8.5, 2.0, 8.5],
                            0,
                            [0.0; 3],
                        );
                        out.push_str(&format!(
                            "leap\t{prefix}\t{:08x}\t{}\t{}\t{}\t{:016x}\t{:016x}\t{:016x}\t{}\t{}\n",
                            leap.distance.to_bits(),
                            u8::from(leap.on_ground),
                            leap.ae_before,
                            leap.ae_after,
                            leap.a_p.to_bits(),
                            leap.a_q.to_bits(),
                            leap.a_r.to_bits(),
                            u8::from(leap.target_found),
                            event_field(&leap.events)
                        ));
                        let climb = spider_climb(case.tick == 0, 3);
                        out.push_str(&format!(
                            "climb\t{prefix}\t{}\t{}\t{}\t{}\t{:016x}\t{:016x}\n",
                            u8::from(climb.wall),
                            climb.steps,
                            u8::from(climb.collided_horizontally),
                            u8::from(climb.on_ladder),
                            climb.a_q,
                            climb.a_p
                        ));
                    }
                }
                MobKind::Creeper | MobKind::Pig | MobKind::Sheep | MobKind::Zombie => {
                    return Err(V2Error::UnsupportedMob(case.mob));
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_rows_are_sorted_and_only_four_are_in_scope() {
        assert_eq!(registry::REGISTRY.len(), 24);
        for pair in registry::REGISTRY.windows(2) {
            assert!(pair[0].name < pair[1].name);
        }
        let scoped: Vec<_> = registry::REGISTRY
            .iter()
            .filter(|entry| entry.in_scope)
            .map(|entry| (entry.name, entry.id))
            .collect();
        assert_eq!(
            scoped,
            vec![("Creeper", 50), ("Pig", 90), ("Sheep", 91), ("Zombie", 54)]
        );
        for kind in registry::MobKind::ALL {
            assert!(registry::lookup(kind.as_str()).is_some_and(|entry| entry.in_scope));
        }
        assert!(registry::lookup("Ghast").is_some_and(|entry| !entry.in_scope));
        assert!(registry::lookup("Unknown").is_none());
    }

    #[test]
    fn damage_cooldown_boundary_and_atomic_rejection() {
        let base = entity::DamageInput {
            health: 20,
            max_health: 20,
            hurt_cooldown: 0,
            recent_damage: 0,
            amount: 2,
        };
        let applied = entity::apply_damage(registry::MobKind::Zombie, base);
        assert!(applied.applied);
        assert_eq!(
            (applied.health_after, applied.by, applied.z, applied.au),
            (18, 20, 20, 2)
        );
        assert_eq!(applied.aa, 10);
        assert_eq!(applied.ab, 10);
        assert_eq!(applied.events, vec!["effect:2", "sound:mob.zombiehurt"]);

        // by == E/2 is NOT enough to enter the cooldown branch.
        let mut boundary = base;
        boundary.hurt_cooldown = 10;
        assert!(entity::apply_damage(registry::MobKind::Zombie, boundary).applied);

        // by > E/2 and amount <= au: nothing changes.
        let blocked = entity::DamageInput {
            health: 20,
            max_health: 20,
            hurt_cooldown: 300,
            recent_damage: 5,
            amount: 3,
        };
        let outcome = entity::apply_damage(registry::MobKind::Creeper, blocked);
        assert!(!outcome.applied);
        assert_eq!(
            (outcome.health_after, outcome.by, outcome.z, outcome.au),
            (20, 300, 0, 5)
        );
        assert!(outcome.events.is_empty());

        // Dead victims and non-positive health never take damage.
        let mut dead = base;
        dead.health = 0;
        assert!(!entity::apply_damage(registry::MobKind::Pig, dead).applied);
        let mut negative = base;
        negative.health = -3;
        assert!(!entity::apply_damage(registry::MobKind::Pig, negative).applied);
    }

    #[test]
    fn wander_is_deterministic_and_first_candidate_wins() {
        let expected = [
            (0, (9, 0, 4)),
            (1, (11, 4, 9)),
            (42, (9, 1, 6)),
            (12_345, (6, 3, 9)),
        ];
        for (seed, target) in expected {
            let decision = mob::wander(registry::MobKind::Creeper, seed, 8.5, 2.5, 8.5);
            assert_eq!((decision.tx, decision.ty, decision.tz), target);
            assert_eq!(decision.path_len, 1);
            assert_eq!(
                decision.events,
                vec![format!(
                    "path_coords:{};{};{}",
                    decision.tx, decision.ty, decision.tz
                )]
            );
            // Passive creatures consume the same RNG stream; score is constant too.
            assert_eq!(
                mob::wander(registry::MobKind::Sheep, seed, 8.5, 2.5, 8.5),
                decision
            );
        }
    }

    #[test]
    fn path_grid_boundaries_and_both_corpus_routes() {
        let air = path::SyntheticGrid { walls: false };
        let wall = path::SyntheticGrid { walls: true };
        assert_eq!(air.block_id(-1, 1, 1), 1);
        assert_eq!(air.block_id(1, -1, 1), 1);
        assert_eq!(air.block_id(1, 4, 1), 1);
        assert_eq!(air.block_id(1, 1, 1), 0);
        assert_eq!(wall.block_id(4, 1, 1), 1);
        assert_eq!(wall.block_id(4, 0, 1), 0);
        assert_eq!(air.passable(1, 1, 1, (1, 2, 1)), 1);
        assert_eq!(wall.passable(4, 1, 1, (1, 2, 1)), 0);

        let (air_coords, air_entity) = path::decision("air");
        assert_eq!(air_coords.as_ref().unwrap().len(), 27);
        assert_eq!(air_coords.as_ref().unwrap().end(), Some((14, 1, 14)));
        assert!(!air_coords.as_ref().unwrap().is_finished());
        assert_eq!(air_entity.unwrap().len(), 27);

        let (wall_coords, wall_entity) = path::decision("wall");
        assert_eq!(wall_coords.as_ref().unwrap().len(), 16);
        assert_eq!(wall_coords.as_ref().unwrap().end(), Some((3, 1, 14)));
        assert_eq!(wall_entity.unwrap().len(), 16);
    }

    #[test]
    fn spawn_delay_bits_raw_and_event_order_are_deterministic() {
        for &(seed, delay) in &[(0i64, 419), (1, 574), (42, 462), (12_345, 587)] {
            let first = spawn::tick(registry::MobKind::Zombie, seed, 0, "air");
            assert_eq!(first.delay_before, -1);
            assert_eq!(first.delay_after, delay);
            assert_eq!(first.delay_bits, 0x4014_19ba_8000_0000);
            assert_eq!(first.events, vec!["particle:smoke", "particle:flame"]);
            assert!(!first.spawned);
            assert_eq!(
                first,
                spawn::tick(registry::MobKind::Zombie, seed, 0, "air")
            );
        }
        let monster = spawn::tick(registry::MobKind::Zombie, 0, 1, "air");
        assert_eq!(monster.delay_before, 0);
        assert_eq!(monster.delay_after, 657);
        assert_eq!(monster.delay_bits, 0x4014_0000_0000_0000);
        assert_eq!(monster.x_bits, 8.5f64.to_bits());
        assert_eq!(monster.y_bits, 4.0f64.to_bits());
        assert_eq!(monster.z_bits, 8.5f64.to_bits());
        assert!(monster.spawned);
        assert_eq!(monster.events.len(), 246);
        assert_eq!(monster.events.iter().filter(|e| **e == "spawn").count(), 4);
        assert_eq!(
            monster
                .events
                .iter()
                .filter(|e| **e == "particle:explode")
                .count(),
            80
        );

        let passive = spawn::tick(registry::MobKind::Pig, 0, 1, "air");
        assert_eq!(passive.delay_after, 0);
        assert!(!passive.spawned);
        assert_eq!(passive.events.len(), 2);

        let wall = spawn::tick(registry::MobKind::Zombie, 0, 1, "wall");
        assert_eq!(wall.delay_after, 420);
        assert_eq!(wall.events.len(), 2);
    }

    #[test]
    fn drops_and_ai_follow_mob_categories() {
        for kind in registry::MobKind::ALL {
            let drops = mob_drop::death_drops(kind);
            assert_eq!(drops.count, 1);
            assert_eq!(drops.events[1], "effect:3");
            assert_eq!(drops.item_id, kind.drop_item_id());
        }
        let zombie = mob::ai_tick(registry::MobKind::Zombie, (8.9, 2.0, 8.5), 0.4, 100, 3, 0);
        assert_eq!(
            (zombie.ae, zombie.attack_cooldown, zombie.player_health),
            (20, 20, 97)
        );
        assert!(zombie.target_found);
        assert_eq!(
            zombie.events,
            vec!["path_entity:8;2;8", "effect:2", "sound:random.hurt"]
        );
        let creeper = mob::ai_tick(registry::MobKind::Creeper, (8.9, 2.0, 8.5), 0.4, 100, 3, 0);
        assert_eq!(creeper.player_health, 100);
        assert_eq!(
            creeper.events,
            vec!["path_entity:8;2;8", "sound:random.fuse"]
        );
        let pig = mob::ai_tick(registry::MobKind::Pig, (8.9, 2.0, 8.5), 0.4, 100, 3, 0);
        assert_eq!((pig.av, pig.player_health), (1, 100));
        assert!(pig.events.is_empty());
        // Out-of-range or cooling-down attacks do not land.
        let far = mob::ai_tick(registry::MobKind::Zombie, (8.9, 2.0, 8.5), 2.0, 100, 3, 0);
        assert_eq!(far.player_health, 100);
        let cooling = mob::ai_tick(registry::MobKind::Zombie, (8.9, 2.0, 8.5), 0.4, 100, 3, 5);
        assert_eq!(cooling.player_health, 100);
    }
}
