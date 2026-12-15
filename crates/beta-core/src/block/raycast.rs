//! Ray casting, block shapes and ray-edge helpers.

use crate::{
    chunk::split_block_coord,
    geometry::{Aabb, Vec3},
};

use super::{
    BLOCK_REACH, BlockError, BlockHit, BlockHitKind, BlockScene, BlockSceneBounds, FullCubeStates,
    MAX_RAY_STEPS, RayResult, RayShape, RayShapes, UnsupportedBlock, door_bounds,
};

impl BlockScene {
    /// Traces a normalized direction for the native controller's five-block reach.
    /// Shape support is supplied by the caller from the committed native mapping.
    pub fn raycast<S: FullCubeStates>(
        &self,
        origin: Vec3,
        direction: Vec3,
        supported: &S,
    ) -> Result<RayResult, BlockError> {
        if !finite(origin) || !finite(direction) || direction.length() == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let direction = direction.normalize();
        if !finite(direction) || direction.length() == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let end = origin.add_xyz(
            direction.x * BLOCK_REACH,
            direction.y * BLOCK_REACH,
            direction.z * BLOCK_REACH,
        );
        self.raycast_segment(origin, end, supported)
    }

    /// Traces the exact native start/end segment. A cell entered exactly at the
    /// endpoint is excluded, matching the client's open ray endpoint behavior.
    pub fn raycast_segment<S: FullCubeStates>(
        &self,
        origin: Vec3,
        end: Vec3,
        supported: &S,
    ) -> Result<RayResult, BlockError> {
        self.raycast_segment_with_shapes(origin, end, false, &|id, metadata| {
            if supported.is_full_cube(id, metadata) {
                RayShape::FullCube
            } else {
                RayShape::Unsupported
            }
        })
    }

    /// Traces a native segment with the C01-confirmed block shapes and the
    /// native stop-on-liquid option. Only those exact shapes should be supplied.
    pub fn raycast_segment_with_shapes<S: RayShapes>(
        &self,
        origin: Vec3,
        end: Vec3,
        stop_on_liquid: bool,
        shapes: &S,
    ) -> Result<RayResult, BlockError> {
        if !finite(origin) || !finite(end) {
            return Err(BlockError::InvalidRay);
        }
        let delta = origin.vector_to(end);
        if delta.x == 0.0 && delta.y == 0.0 && delta.z == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let required_cells = 1.0
            + axis_crossings(origin.x, end.x)
            + axis_crossings(origin.y, end.y)
            + axis_crossings(origin.z, end.z);
        if !required_cells.is_finite() || required_cells > MAX_RAY_STEPS as f64 {
            return Err(BlockError::RayStepLimit);
        }
        let mut cell = [
            floor_i32(origin.x)?,
            floor_i32(origin.y)?,
            floor_i32(origin.z)?,
        ];
        let step = [sign(delta.x), sign(delta.y), sign(delta.z)];
        let t_delta = [delta_t(delta.x), delta_t(delta.y), delta_t(delta.z)];
        let mut t_max = [
            first_t(origin.x, cell[0], step[0], delta.x),
            first_t(origin.y, cell[1], step[1], delta.y),
            first_t(origin.z, cell[2], step[2], delta.z),
        ];

        for _ in 0..MAX_RAY_STEPS {
            let [x, y, z] = cell;
            if (0..128).contains(&y) {
                let (cx, _) = split_block_coord(x);
                let (cz, _) = split_block_coord(z);
                if self.bounds.contains(cx, cz) {
                    let Some(block) = self.block(x, y, z)? else {
                        return Ok(RayResult::Unloaded { x, y, z });
                    };
                    if block.id != 0 {
                        let shape = shapes.ray_shape(block.id, block.metadata);
                        if shape == RayShape::Liquid && !stop_on_liquid {
                            // With stopOnLiquid=false, liquids do not participate
                            // in native block targeting.
                            let axis = min_axis(t_max);
                            if !t_max[axis].is_finite() || t_max[axis] >= 1.0 {
                                break;
                            }
                            t_max[axis] += t_delta[axis];
                            cell[axis] = cell[axis]
                                .checked_add(step[axis])
                                .ok_or(BlockError::InvalidRay)?;
                            continue;
                        }
                        let bounds = match shape {
                            RayShape::Door => door_bounds(block.metadata, x, y, z),
                            RayShape::Farmland => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [
                                    f64::from(x) + 1.0,
                                    f64::from(y) + 0.9375,
                                    f64::from(z) + 1.0,
                                ],
                            ),
                            RayShape::LowerSlab => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 0.5, f64::from(z) + 1.0],
                            ),
                            RayShape::Wheat => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 0.25, f64::from(z) + 1.0],
                            ),
                            RayShape::TallGrass | RayShape::Sapling => {
                                let min = f64::from(0.5_f32 - 0.4_f32);
                                let max = f64::from(0.5_f32 + 0.4_f32);
                                Aabb::new(
                                    [f64::from(x) + min, f64::from(y), f64::from(z) + min],
                                    [
                                        f64::from(x) + max,
                                        f64::from(y) + f64::from(0.8_f32),
                                        f64::from(z) + max,
                                    ],
                                )
                            }
                            RayShape::Torch => crate::torch_shape::raycast_bounds(block.metadata)
                                .offset(f64::from(x), f64::from(y), f64::from(z)),
                            _ => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 1.0, f64::from(z) + 1.0],
                            ),
                        };
                        let hit = bounds.ray_intersect(origin, end);
                        if let Some(hit) = hit {
                            if shape == RayShape::Unsupported {
                                return Ok(RayResult::Unsupported(UnsupportedBlock {
                                    x,
                                    y,
                                    z,
                                    id: block.id,
                                    metadata: block.metadata,
                                }));
                            }
                            let result = BlockHit {
                                x,
                                y,
                                z,
                                face: hit.face,
                                position: hit.position,
                                kind: match shape {
                                    RayShape::FullCube => BlockHitKind::FullCube,
                                    RayShape::Leaves => BlockHitKind::Leaves,
                                    RayShape::LowerSlab => BlockHitKind::LowerSlab,
                                    RayShape::Farmland => BlockHitKind::Farmland,
                                    RayShape::Door => BlockHitKind::Door,
                                    RayShape::Stairs => BlockHitKind::Stairs,
                                    RayShape::Cactus => BlockHitKind::Cactus,
                                    RayShape::TallGrass => BlockHitKind::TallGrass,
                                    RayShape::Sapling => BlockHitKind::Sapling,
                                    RayShape::Wheat => BlockHitKind::Wheat,
                                    RayShape::Torch => BlockHitKind::Torch,
                                    RayShape::Liquid => BlockHitKind::Liquid,
                                    RayShape::Unsupported => unreachable!("returned above"),
                                },
                                id: block.id,
                                metadata: block.metadata,
                            };
                            return Ok(RayResult::Hit(result));
                        }
                    }
                } else if cell_intersects_xz_bounds(self.bounds, x, z) {
                    return Ok(RayResult::Unloaded { x, y, z });
                }
            }

            let axis = min_axis(t_max);
            if !t_max[axis].is_finite() || t_max[axis] >= 1.0 {
                break;
            }
            t_max[axis] += t_delta[axis];
            cell[axis] = cell[axis]
                .checked_add(step[axis])
                .ok_or(BlockError::InvalidRay)?;
        }
        Ok(RayResult::Miss)
    }
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn floor_i32(value: f64) -> Result<i32, BlockError> {
    let value = value.floor();
    if value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        Err(BlockError::InvalidRay)
    } else {
        Ok(value as i32)
    }
}

fn sign(value: f64) -> i32 {
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

fn delta_t(direction: f64) -> f64 {
    if direction == 0.0 {
        f64::INFINITY
    } else {
        direction.abs().recip()
    }
}

/// Number of voxel-boundary crossings before the open segment endpoint.
fn axis_crossings(start: f64, end: f64) -> f64 {
    if end > start {
        let crossings = end.floor() - start.floor();
        if end.fract() == 0.0 {
            (crossings - 1.0).max(0.0)
        } else {
            crossings
        }
    } else if end < start {
        start.floor() - end.floor()
    } else {
        0.0
    }
}

fn first_t(origin: f64, cell: i32, step: i32, direction: f64) -> f64 {
    if step == 0 {
        f64::INFINITY
    } else {
        let plane = if step > 0 {
            f64::from(cell) + 1.0
        } else {
            f64::from(cell)
        };
        (plane - origin) / direction
    }
}

fn min_axis(values: [f64; 3]) -> usize {
    if values[0] <= values[1] && values[0] <= values[2] {
        0
    } else if values[1] <= values[2] {
        1
    } else {
        2
    }
}

pub(super) fn face_offset(face: u8) -> Option<(i32, i32, i32)> {
    match face {
        0 => Some((0, -1, 0)),
        1 => Some((0, 1, 0)),
        2 => Some((0, 0, -1)),
        3 => Some((0, 0, 1)),
        4 => Some((-1, 0, 0)),
        5 => Some((1, 0, 0)),
        _ => None,
    }
}

pub(super) fn chunk_neighbor_offsets(local: u8) -> impl Iterator<Item = i32> {
    let at_low_edge = local == 0;
    let at_high_edge = local == 15;
    [-1, 0, 1].into_iter().filter(move |offset| match offset {
        -1 => at_low_edge,
        1 => at_high_edge,
        _ => true,
    })
}

fn cell_intersects_xz_bounds(bounds: BlockSceneBounds, x: i32, z: i32) -> bool {
    let min_x = i64::from(bounds.min_chunk_x) * 16;
    let min_z = i64::from(bounds.min_chunk_z) * 16;
    let max_x = min_x + i64::from(bounds.width) * 16;
    let max_z = min_z + i64::from(bounds.depth) * 16;
    i64::from(x) >= min_x && i64::from(x) < max_x && i64::from(z) >= min_z && i64::from(z) < max_z
}
