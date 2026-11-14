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
