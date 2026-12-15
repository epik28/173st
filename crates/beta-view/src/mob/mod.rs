//! Native-verified CPU geometry for the four ENTITIES-002 mob models.
//!
//! The part, quad, UV, rotation and mask table is a hardcoded transcription of the
//! frozen `tests/fixtures/entities_render/native.tsv` corpus (ENTITIES-002-C01); it is
//! never read from the fixture at runtime. Every float keeps its exact native bits,
//! including negative zero.
//!
//! [`append_posed_vertices`] applies the pose fixed by C01:
//! `p = position + Ry(yaw) * (rotation_point * 0.0625 + Rz(az) * Ry(ay) * Rx(ax) * (v * 0.0625))`.

mod geometry;
mod model;

#[cfg(test)]
mod tests;

pub use geometry::{MAX_POSED_VERTICES, MobError, POSE_SCALE, append_posed_vertices};
pub use model::{CORNERS_PER_QUAD, MobModel, MobPart, MobQuad, MobVertex, QUADS_PER_PART, model};
