//! End-to-end pure physics comparison: native ju/sn movement over a stone cube.
#[path = "../src/falling_entity_tick.rs"]
mod falling_entity_tick;

use beta_core::{
    geometry::Aabb,
    motion::{MotionState, move_entity},
};
use falling_entity_tick::{CollisionResult, FallingAction, FallingState, LandingContext, tick};

fn move_falling(y: f64, velocity: [f64; 3], floor: bool) -> MotionState {
    let half = f64::from(0.98_f32 / 2.0);
    let height = f64::from(0.98_f32);
    let mut state = MotionState::new([8.5, y, 8.5]);
    state.bbox = Aabb::new(
        [8.5 - half, y - half, 8.5 - half],
        [8.5 + half, y - half + height, 8.5 + half],
    );
    state.y_offset = 0.98_f32 / 2.0;
    state.step_height = 0.0;
    state.velocity = velocity;
    let colliders = if floor {
        vec![Aabb::new([8.0, 63.0, 8.0], [9.0, 64.0, 9.0])]
    } else {
        vec![]
    };
    move_entity(&mut state, velocity, &colliders);
    state
}

#[test]
fn real_collision_and_tick_match_native_one_tick() {
    let mut count = 0;
    for row in include_str!("../../../tests/fixtures/falling_collision/native.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = row.split('\t').collect();
        let floor = f[0] == "true";
        let y: f64 = f[1].parse().unwrap();
        let vy: f64 = f[2].parse().unwrap();
        let mut state = FallingState {
            block_id: 12,
            age: 0,
            position: [8.5, y, 8.5],
            previous_position: [8.5, y, 8.5],
            velocity: [0.0, vy, 0.0],
            dead: false,
        };
        let movement = move_falling(y, [0.0, vy - f64::from(0.04_f32), 0.0], floor);
        let current_block = if movement.position[1].floor() == 64.0 {
            12
        } else {
            0
        };
        let below_passable = !(floor && movement.position[1].floor() == 64.0);
        let context = LandingContext {
            current_block,
            below_passable,
            can_place: true,
            set_succeeds: true,
            remote: false,
        };
        let actions = tick(&mut state, context, |_, velocity| {
            let m = move_falling(y, velocity, floor);
            CollisionResult {
                position: m.position,
                velocity: m.velocity,
                on_ground: m.on_ground,
            }
        });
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
        assert_eq!(movement.on_ground, f[5] == "true", "{row}");
        assert_eq!(state.dead, f[6] == "true", "{row}");
        let mut block = 12;
        for action in actions {
            match action {
                FallingAction::RemoveSource => block = 0,
                FallingAction::PlaceBlock if movement.position[1].floor() == 64.0 => block = 12,
                _ => {}
            }
        }
        assert_eq!(block, f[7].parse::<u8>().unwrap(), "{row}");
        assert_eq!(state.age, f[8].parse::<i32>().unwrap(), "{row}");
        count += 1;
    }
    assert_eq!(count, 12);
}
