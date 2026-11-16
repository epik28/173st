#[path = "../src/falling_entity_tick.rs"]
mod falling_entity_tick;
use beta_core::{
    geometry::Aabb,
    motion::{MotionState, move_entity},
};
use falling_entity_tick::{CollisionResult, FallingAction, FallingState, LandingContext, tick};
use std::collections::BTreeMap;
#[test]
fn multi_tick_native() {
    let input = include_str!("../../../tests/fixtures/falling_multi/native.tsv");
    for scenario in ["floor", "air"] {
        let mut world = BTreeMap::from([(66, 12)]);
        if scenario == "floor" {
            world.insert(63, 1);
        }
        let half = f64::from(0.98_f32 / 2.0);
        let height = f64::from(0.98_f32);
        let mut motion = MotionState::new([8.5, 66.5, 8.5]);
        motion.bbox = Aabb::new(
            [8.5 - half, 66.5 - half, 8.5 - half],
            [8.5 + half, 66.5 - half + height, 8.5 + half],
        );
        motion.y_offset = 0.98_f32 / 2.0;
        motion.step_height = 0.0;
        let mut state = FallingState {
            block_id: 12,
            age: 0,
            position: [8.5, 66.5, 8.5],
            previous_position: [8.5, 66.5, 8.5],
            velocity: [0.0; 3],
            dead: false,
        };
        for row in input
            .lines()
            .skip(1)
            .filter(|line| line.starts_with(scenario))
        {
            let f: Vec<_> = row.split('\t').collect();
            let boxes: Vec<_> = world
                .iter()
                .filter(|(_, id)| **id != 0)
                .map(|(y, _)| Aabb::new([8.0, f64::from(*y), 8.0], [9.0, f64::from(*y) + 1.0, 9.0]))
                .collect();
            let mut preview = motion;
            let velocity = [
                state.velocity[0],
                state.velocity[1] - f64::from(0.04_f32),
                state.velocity[2],
            ];
            preview.velocity = velocity;
            move_entity(&mut preview, velocity, &boxes);
            let target = preview.position[1].floor() as i32;
            let current = *world.get(&target).unwrap_or(&0);
            let below = *world.get(&(target - 1)).unwrap_or(&0);
            let context = LandingContext {
                current_block: current,
                below_passable: below == 0,
                can_place: current == 0 || current == 12,
                set_succeeds: true,
                remote: false,
            };
            let actions = tick(&mut state, context, |_, velocity| {
                motion.velocity = velocity;
                move_entity(&mut motion, velocity, &boxes);
                CollisionResult {
                    position: motion.position,
                    velocity: motion.velocity,
                    on_ground: motion.on_ground,
                }
            });
            for action in actions {
                match action {
                    FallingAction::RemoveSource => {
                        world.insert(target, 0);
                    }
                    FallingAction::PlaceBlock => {
                        world.insert(target, 12);
                    }
                    _ => {}
                }
            }
            assert_eq!(
                state.position[1].to_bits(),
                u64::from_str_radix(f[3], 16).unwrap(),
                "{row}"
            );
            assert_eq!(
                state.velocity[1].to_bits(),
                u64::from_str_radix(f[4], 16).unwrap(),
                "{row}"
            );
            assert_eq!(motion.on_ground, f[5] == "true", "{row}");
            assert_eq!(state.dead, f[6] == "true", "{row}");
            assert_eq!(
                *world.get(&64).unwrap_or(&0),
                f[7].parse::<u8>().unwrap(),
                "{row}"
            );
            assert_eq!(
                *world.get(&66).unwrap_or(&0),
                f[8].parse::<u8>().unwrap(),
                "{row}"
            );
            assert_eq!(state.age, f[9].parse::<i32>().unwrap(), "{row}");
        }
    }
}
