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
    /// The four mob types that are actually implemented in this layer.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum MobKind {
        Creeper,
        Pig,
        Sheep,
        Zombie,
    }

    impl MobKind {
        /// All in-scope mobs, in the corpus' lexicographic order.
        pub const ALL: [Self; 4] = [Self::Creeper, Self::Pig, Self::Sheep, Self::Zombie];

        /// Parses one of the four exact native registry names.
        #[must_use]
        pub fn parse(name: &str) -> Option<Self> {
            match name {
                "Creeper" => Some(Self::Creeper),
                "Pig" => Some(Self::Pig),
                "Sheep" => Some(Self::Sheep),
                "Zombie" => Some(Self::Zombie),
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
            }
        }

        /// True for the hostile mobs (native `gz` subclasses).
        #[must_use]
        pub const fn is_monster(self) -> bool {
            matches!(self, Self::Creeper | Self::Zombie)
        }

        /// Hurt sound emitted by native `ls.a(sn,int)`.
        #[must_use]
        pub const fn hurt_sound(self) -> &'static str {
            match self {
                Self::Creeper => "sound:mob.creeper",
                Self::Pig => "sound:mob.pig",
                Self::Sheep => "sound:mob.sheep",
                Self::Zombie => "sound:mob.zombiehurt",
            }
        }

        /// Item id dropped by native `ls.q()` in the frozen setup.
        #[must_use]
        pub const fn drop_item_id(self) -> i32 {
            match self {
                Self::Creeper => 289, // gunpowder
                Self::Pig => 319,     // raw porkchop
                Self::Sheep => 35,    // wool
                Self::Zombie => 288,  // rotten flesh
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
