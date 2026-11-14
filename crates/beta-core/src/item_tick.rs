//! Item entity's dry-land tick, separated from world collision resolution.
//! Lava, pushing out of blocks, entity damage and generic entity effects are
//! outside this model. Call the world collision solver between the two phases.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemTick {
    pub velocity: [f64; 3],
    pub age: i32,
    pub pickup_delay: i32,
    pub removed: bool,
}

impl ItemTick {
    /// Apply pickup delay and gravity; returns the movement requested before
    /// collision. Java uses the f32 representation of 0.04 as a double.
    pub fn begin(&mut self) -> [f64; 3] {
        if self.pickup_delay > 0 {
            self.pickup_delay -= 1;
        }
        self.velocity[1] -= f64::from(0.04_f32);
        self.velocity
    }

    /// Apply drag after collision. Pass collision-adjusted velocity and the
    /// underlying block's native slipperiness; `None` means no block below.
    pub fn finish(&mut self, velocity: [f64; 3], on_ground: bool, slipperiness: Option<f32>) {
        let drag = if on_ground {
            slipperiness.map_or(0.58800006_f32, |s| s * 0.98_f32)
        } else {
            0.98_f32
        };
        self.velocity = [
            velocity[0] * f64::from(drag),
            velocity[1] * f64::from(0.98_f32),
            velocity[2] * f64::from(drag),
        ];
        if on_ground {
            self.velocity[1] *= -0.5;
        }
        self.age = self.age.wrapping_add(1);
        if self.age >= 6000 {
            self.removed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn double_bits(s: &str) -> f64 {
        f64::from_bits(u64::from_str_radix(s, 16).unwrap())
    }

    #[test]
    fn dry_motion_and_timers_match_native() {
        for row in include_str!("../../../tests/fixtures/item_tick/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(f.len(), 16, "{row}");
            let mut state = ItemTick {
                age: f[0].parse().unwrap(),
                pickup_delay: f[1].parse().unwrap(),
                velocity: [double_bits(f[4]), double_bits(f[5]), double_bits(f[6])],
                removed: false,
            };
            let movement = state.begin();
            for i in 0..3 {
                assert_eq!(
                    movement[i].to_bits(),
                    double_bits(f[7 + i]).to_bits(),
                    "{row}"
                );
            }
            let ground = f[2] == "true";
            let slipperiness = match f[3] {
                "0" => None,
                "1" => Some(0.6),
                "79" => Some(0.98),
                _ => panic!("unexpected block"),
            };
            let collision_velocity = [
                movement[0],
                if ground { 0.0 } else { movement[1] },
                movement[2],
            ];
            state.finish(collision_velocity, ground, slipperiness);
            for i in 0..3 {
                assert_eq!(
                    state.velocity[i].to_bits(),
                    double_bits(f[10 + i]).to_bits(),
                    "{row}"
                );
            }
            assert_eq!(state.age, f[13].parse().unwrap(), "{row}");
            assert_eq!(state.pickup_delay, f[14].parse().unwrap(), "{row}");
            assert_eq!(state.removed, f[15].parse().unwrap(), "{row}");
        }
    }
}

/// Constructor state for an item entity. The four values are the successive
/// `Math.random()` draws for phase, yaw, horizontal X and horizontal Z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemSpawn {
    pub motion: crate::motion::MotionState,
    pub tick: ItemTick,
    pub phase: f32,
    pub yaw: f32,
}

impl ItemSpawn {
    #[must_use]
    pub fn new(position: [f64; 3], random: [f64; 4]) -> Self {
        use crate::geometry::Aabb;
        let mut motion = crate::motion::MotionState::new(position);
        motion.bbox = Aabb::new(
            [
                position[0] - 0.125,
                position[1] - 0.125,
                position[2] - 0.125,
            ],
            [
                position[0] + 0.125,
                position[1] + 0.125,
                position[2] + 0.125,
            ],
        );
        motion.y_offset = 0.125;
        motion.step_height = 0.0;
        let horizontal = |r: f64| f64::from((r * f64::from(0.2_f32) - f64::from(0.1_f32)) as f32);
        motion.velocity = [
            horizontal(random[2]),
            f64::from(0.2_f32),
            horizontal(random[3]),
        ];
        Self {
            tick: ItemTick {
                velocity: motion.velocity,
                age: 0,
                pickup_delay: 0,
                removed: false,
            },
            motion,
            phase: (random[0] * std::f64::consts::PI * 2.0) as f32,
            yaw: (random[1] * 360.0) as f32,
        }
    }
}

#[cfg(test)]
mod spawn_tests {
    use super::*;
    fn bits(s: &str) -> u64 {
        u64::from_str_radix(s, 16).unwrap()
    }

    #[test]
    fn spawn_size_and_vertical_motion_match_native_constructor() {
        for row in include_str!("../../../tests/fixtures/item_spawn/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let item = ItemSpawn::new(
                [
                    f64::from_bits(bits(f[0])),
                    f64::from_bits(bits(f[1])),
                    f64::from_bits(bits(f[2])),
                ],
                [0.5; 4],
            );
            for i in 0..3 {
                assert_eq!(item.motion.bbox.min[i].to_bits(), bits(f[3 + i]), "{row}");
            }
            for i in 0..3 {
                assert_eq!(item.motion.bbox.max[i].to_bits(), bits(f[6 + i]), "{row}");
            }
            assert_eq!(item.tick.velocity[1].to_bits(), bits(f[9]), "{row}");
            assert_eq!(item.tick.age, f[10].parse().unwrap());
            assert_eq!(item.tick.pickup_delay, f[11].parse().unwrap());
            assert_eq!(f[12], "true");
        }
    }
}

impl ItemSpawn {
    /// Tick in dry air using the shared native entity collision solver.
    /// The caller supplies collision boxes and the ground slipperiness selected
    /// at the post-collision position. Lava and embedded-block push are separate.
    pub fn dry_tick(
        &mut self,
        colliders: &[crate::geometry::Aabb],
        ground_slipperiness: Option<f32>,
    ) {
        self.tick.velocity = self.motion.velocity;
        let movement = self.tick.begin();
        self.motion.velocity = movement;
        crate::motion::move_entity(&mut self.motion, movement, colliders);
        self.tick.finish(
            self.motion.velocity,
            self.motion.on_ground,
            ground_slipperiness,
        );
        self.motion.velocity = self.tick.velocity;
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;
    use crate::geometry::Aabb;
    fn bits(s: &str) -> u64 {
        u64::from_str_radix(s, 16).unwrap()
    }
    fn val(s: &str) -> f64 {
        f64::from_bits(bits(s))
    }

    #[test]
    fn dry_tick_collision_matches_native_entity() {
        for row in include_str!("../../../tests/fixtures/item_collision/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let mut item = ItemSpawn::new([val(f[1]), val(f[2]), val(f[3])], [0.5; 4]);
            item.motion.velocity = [val(f[4]), val(f[5]), val(f[6])];
            let mut boxes = Vec::new();
            if matches!(f[0], "floor" | "corner") {
                boxes.push(Aabb::new([-4.0, 0.0, -4.0], [4.0, 1.0, 4.0]));
            }
            if matches!(f[0], "wall" | "corner") {
                boxes.push(Aabb::new([1.0, 0.0, -4.0], [2.0, 4.0, 4.0]));
            }
            item.dry_tick(&boxes, None);
            for i in 0..3 {
                assert_eq!(item.motion.position[i].to_bits(), bits(f[7 + i]), "{row}");
                assert_eq!(item.motion.velocity[i].to_bits(), bits(f[10 + i]), "{row}");
                assert_eq!(item.motion.bbox.min[i].to_bits(), bits(f[14 + i]), "{row}");
                assert_eq!(item.motion.bbox.max[i].to_bits(), bits(f[17 + i]), "{row}");
            }
            assert_eq!(item.motion.on_ground, f[13] == "true", "{row}");
        }
    }
}
