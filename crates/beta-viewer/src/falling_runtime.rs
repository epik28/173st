//! Bounded falling-block tick planner for caller-supplied, confirmed colliders.
//!
//! This does not schedule block ticks, query world collision boxes, render the
//! entity, notify neighbors, relight or persist. Callers must supply a complete
//! ordered native-compatible collider set and apply actions in order atomically.

use beta_core::{
    falling_entity_tick::{self, CollisionResult, FallingAction, FallingState, LandingContext},
    geometry::Aabb,
    motion::{self, MotionState},
    sand_fall,
};

pub type Position = (i32, i32, i32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeError {
    UnsupportedState,
    UnavailableCell,
    UnsupportedCell,
    TooManyColliders,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TickPlan {
    pub state: FallingState,
    pub position: Position,
    pub actions: Vec<FallingAction>,
}

/// Plan one tick without changing the input entity or world. `block_at` must
/// reject unloaded cells rather than return air. This bounded implementation
/// accepts only vertical sand/gravel motion and known landing cell IDs; side effects
/// from setting blocks are the integrator's responsibility.
pub fn plan_tick(
    state: FallingState,
    colliders: &[Aabb],
    mut block_at: impl FnMut(Position) -> Option<u8>,
) -> Result<TickPlan, RuntimeError> {
    if !matches!(state.block_id, 12 | 13)
        || state.velocity[0] != 0.0
        || state.velocity[2] != 0.0
        || state.dead
        || state
            .position
            .iter()
            .chain(&state.velocity)
            .any(|v| !v.is_finite())
    {
        return Err(RuntimeError::UnsupportedState);
    }
    if colliders.len() > 512 {
        return Err(RuntimeError::TooManyColliders);
    }
    if colliders.iter().any(|a| {
        (0..3).any(|i| !a.min[i].is_finite() || !a.max[i].is_finite() || a.min[i] > a.max[i])
    }) {
        return Err(RuntimeError::UnsupportedState);
    }
    let half = f64::from(0.98_f32 / 2.0_f32);
    let mut movement = MotionState::new(state.position);
    movement.bbox = Aabb::new(
        [
            state.position[0] - half,
            state.position[1] - half,
            state.position[2] - half,
        ],
        [
            state.position[0] + half,
            state.position[1] + half,
            state.position[2] + half,
        ],
    );
    movement.y_offset = 0.98_f32 / 2.0_f32;
    movement.step_height = 0.0;
    movement.velocity = state.velocity;
    movement.velocity[1] -= f64::from(0.04_f32);
    let velocity = movement.velocity;
    motion::move_entity(&mut movement, velocity, colliders);
    let position = movement.position;
    if position
        .iter()
        .any(|&v| v.floor() < f64::from(i32::MIN) || v.floor() > f64::from(i32::MAX))
    {
        return Err(RuntimeError::UnsupportedState);
    }
    let p = (
        position[0].floor() as i32,
        position[1].floor() as i32,
        position[2].floor() as i32,
    );
    let current = block_at(p).ok_or(RuntimeError::UnavailableCell)?;
    let below_passable = if movement.on_ground {
        let below = (
            p.0,
            p.1.checked_sub(1).ok_or(RuntimeError::UnsupportedState)?,
            p.2,
        );
        let id = block_at(below).ok_or(RuntimeError::UnavailableCell)?;
        sand_fall::known_passable(id).ok_or(RuntimeError::UnsupportedCell)?
    } else {
        false
    };
    // Only air and the matching falling block (which native removes first)
    // are known to permit landing. Other replaceable materials need parity.
    if movement.on_ground && current != 0 && current != state.block_id {
        return Err(RuntimeError::UnsupportedCell);
    }
    let context = LandingContext {
        current_block: current,
        below_passable,
        can_place: true,
        set_succeeds: true,
        remote: false,
    };
    let mut next = state;
    let actions = falling_entity_tick::tick(&mut next, context, |_, _| CollisionResult {
        position: movement.position,
        velocity: movement.velocity,
        on_ground: movement.on_ground,
    });
    Ok(TickPlan {
        state: next,
        position: p,
        actions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn full_block_floor_matches_original_motion_and_ordered_edits() {
        let fixture = include_str!("../../../tests/fixtures/falling_motion_world/native.tsv");
        let mut world = BTreeMap::<Position, u8>::new();
        let mut current = (0_u8, 0_i32);
        let mut state = FallingState {
            block_id: 12,
            age: 0,
            position: [0.5, 0.0, 0.5],
            previous_position: [0.0; 3],
            velocity: [0.0; 3],
            dead: false,
        };
        let floor = Aabb::new([0.0, 62.0, 0.0], [1.0, 63.0, 1.0]);
        let mut count = 0;
        for row in fixture.lines().skip(1) {
            let f: Vec<_> = row.split('\t').collect();
            let id: u8 = f[0].parse().unwrap();
            let source: i32 = f[1].parse().unwrap();
            if current != (id, source) {
                current = (id, source);
                world.clear();
                world.insert((0, 62, 0), 1);
                world.insert((0, source, 0), id);
                state = FallingState {
                    block_id: id,
                    age: 0,
                    position: [0.5, f64::from(source) + 0.5, 0.5],
                    previous_position: [0.0; 3],
                    velocity: [0.0; 3],
                    dead: false,
                };
            }
            let plan = plan_tick(state, &[floor], |p| Some(*world.get(&p).unwrap_or(&0))).unwrap();
            assert_eq!(
                plan.state.position[1].to_bits(),
                u64::from_str_radix(f[3], 16).unwrap(),
                "{row}"
            );
            assert_eq!(
                plan.state.velocity[1].to_bits(),
                u64::from_str_radix(f[4], 16).unwrap(),
                "{row}"
            );
            assert_eq!(plan.state.age, f[2].parse::<i32>().unwrap(), "{row}");
            assert_eq!(plan.state.dead, f[6] == "true", "{row}");
            assert_eq!(
                plan.actions.contains(&FallingAction::CheckPlacement),
                f[5] == "true",
                "{row}"
            );
            let mut events = Vec::new();
            for a in &plan.actions {
                match a {
                    FallingAction::RemoveSource => {
                        world.insert(plan.position, 0);
                        events.push(format!("set:{}:0", plan.position.1));
                    }
                    FallingAction::CheckPlacement => {
                        events.push(format!("canPlace:{}", plan.position.1))
                    }
                    FallingAction::PlaceBlock => {
                        world.insert(plan.position, id);
                        events.push(format!("set:{}:{id}", plan.position.1));
                    }
                    FallingAction::DropItem => panic!("fixture does not drop"),
                }
            }
            let actual = if events.is_empty() {
                "-".into()
            } else {
                events.join(",")
            };
            assert_eq!(actual, f[7], "{row}");
            state = plan.state;
            count += 1;
        }
        assert_eq!(count, 42);
    }

    #[test]
    fn rejects_unknown_or_unloaded_landing_without_mutating_input() {
        let state = FallingState {
            block_id: 12,
            age: 0,
            position: [0.5, 63.5, 0.5],
            previous_position: [0.0; 3],
            velocity: [0.0; 3],
            dead: false,
        };
        let floor = Aabb::new([0.0, 62.0, 0.0], [1.0, 63.0, 1.0]);
        assert_eq!(
            plan_tick(state, &[floor], |_| None),
            Err(RuntimeError::UnavailableCell)
        );
        assert_eq!(
            plan_tick(state, &[floor], |p| Some(if p.1 == 62 { 54 } else { 0 })),
            Err(RuntimeError::UnsupportedCell)
        );
        assert_eq!(state.age, 0);
    }
}
