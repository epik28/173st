//! Native falling-block entity callback with collision supplied by the caller.
//!
//! This is a pure decision model: it does not perform collision detection,
//! modify the world, spawn item entities, or implement entity RNG. Inputs must
//! describe the world at the post-collision position. This model only accepts
//! a known result of the native fall-through predicate.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallingState {
    pub block_id: u8,
    pub age: i32,
    pub position: [f64; 3],
    pub previous_position: [f64; 3],
    pub velocity: [f64; 3],
    pub dead: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionResult {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub on_ground: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingContext {
    pub current_block: u8,
    pub below_passable: bool,
    pub can_place: bool,
    pub set_succeeds: bool,
    pub remote: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FallingAction {
    RemoveSource,
    CheckPlacement,
    PlaceBlock,
    DropItem,
}

/// One callback, with the native movement function replaced by `collide`.
/// World action success values are injected; the caller must execute actions in
/// order and respect native block notifications before treating this as runtime.
pub fn tick(
    state: &mut FallingState,
    context: LandingContext,
    mut collide: impl FnMut([f64; 3], [f64; 3]) -> CollisionResult,
) -> Vec<FallingAction> {
    let mut actions = Vec::new();
    if state.block_id == 0 {
        state.dead = true;
        return actions;
    }
    state.previous_position = state.position;
    state.age = state.age.wrapping_add(1);
    state.velocity[1] -= f64::from(0.04_f32);
    let moved = collide(state.position, state.velocity);
    state.position = moved.position;
    state.velocity = moved.velocity.map(|v| v * f64::from(0.98_f32));
    if context.current_block == state.block_id {
        actions.push(FallingAction::RemoveSource);
    }
    if moved.on_ground {
        state.velocity[0] *= f64::from(0.7_f32);
        state.velocity[2] *= f64::from(0.7_f32);
        state.velocity[1] *= -0.5;
        state.dead = true;
        actions.push(FallingAction::CheckPlacement);
        if context.can_place && !context.below_passable {
            actions.push(FallingAction::PlaceBlock);
            if !context.set_succeeds && !context.remote {
                actions.push(FallingAction::DropItem);
            }
        } else if !context.remote {
            actions.push(FallingAction::DropItem);
        }
    } else if state.age > 100 && !context.remote {
        actions.push(FallingAction::DropItem);
        state.dead = true;
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_callback_matches_native_with_injected_motion() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/falling_entity/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let parse_bool = |i| f[i] == "true";
            let mut state = FallingState {
                block_id: f[0].parse().unwrap(),
                age: f[1].parse().unwrap(),
                position: [0.5, 64.5, 0.5],
                previous_position: [0.0; 3],
                velocity: [0.0; 3],
                dead: false,
            };
            let context = LandingContext {
                current_block: f[3].parse().unwrap(),
                below_passable: f[4] == "0",
                can_place: parse_bool(5),
                set_succeeds: parse_bool(6),
                remote: parse_bool(7),
            };
            let actions = tick(&mut state, context, |position, velocity| CollisionResult {
                position: std::array::from_fn(|i| position[i] + velocity[i]),
                velocity: if parse_bool(2) {
                    [velocity[0], 0.0, velocity[2]]
                } else {
                    velocity
                },
                on_ground: parse_bool(2),
            });
            assert_eq!(
                state.velocity[1].to_bits(),
                u64::from_str_radix(f[9], 16).unwrap(),
                "{row}"
            );
            assert_eq!(state.age, f[10].parse().unwrap(), "{row}");
            assert_eq!(state.dead, parse_bool(11), "{row}");
            let actual = actions
                .iter()
                .map(|action| match action {
                    FallingAction::RemoveSource => "set:0".to_owned(),
                    FallingAction::CheckPlacement => "canPlace".to_owned(),
                    FallingAction::PlaceBlock => format!("set:{}", state.block_id),
                    FallingAction::DropItem => format!("drop:{}:1", state.block_id),
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(
                if actual.is_empty() { "-" } else { &actual },
                f[12],
                "{row}"
            );
            count += 1;
        }
        assert_eq!(count, 384);
    }
}
