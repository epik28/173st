use std::error::Error;
use std::fmt;

use beta_core::entities::registry::MobKind;

use super::model::{CORNERS_PER_QUAD, MobPart, MobVertex, QUADS_PER_PART, model};

/// Native `ps.a(float)` model scale applied to rotation points and vertices.
pub const POSE_SCALE: f32 = 0.0625;

/// Posed-vertex cap for one output buffer; the four rendered models total exactly 600.
pub const MAX_POSED_VERTICES: usize = 600;

/// Rejected pose input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobError {
    /// The posed output would exceed [`MAX_POSED_VERTICES`]; nothing was appended.
    VertexLimitExceeded { requested: usize, limit: usize },
    /// Position or yaw was NaN or infinite; nothing was appended.
    NonFinitePose,
    /// The mob has no native-verified viewer model (ENTITIES-004 types);
    /// nothing was appended and no model was invented.
    NotRendered(MobKind),
}

impl fmt::Display for MobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VertexLimitExceeded { requested, limit } => {
                write!(
                    f,
                    "posed vertex limit exceeded: requested {requested}, limit {limit}"
                )
            }
            Self::NonFinitePose => write!(f, "pose position and yaw must be finite"),
            Self::NotRendered(kind) => write!(
                f,
                "no native-verified model for {}: not rendered",
                kind.as_str()
            ),
        }
    }
}

impl Error for MobError {}

/// Appends every vertex of the rendered parts of `kind` at `position` with entity `yaw`.
///
/// Parts and quads keep the fixed native corpus order; non-rendered parts are skipped.
/// The ENTITIES-004 types have no native-verified model and return
/// [`MobError::NotRendered`] without appending anything.
/// The call is atomic: on error `out` is unchanged.
pub fn append_posed_vertices(
    kind: MobKind,
    position: [f32; 3],
    yaw: f32,
    out: &mut Vec<MobVertex>,
) -> Result<(), MobError> {
    if !yaw.is_finite() || position.iter().any(|value| !value.is_finite()) {
        return Err(MobError::NonFinitePose);
    }
    let native = model(kind);
    if !native.is_rendered() {
        return Err(MobError::NotRendered(kind));
    }
    let rendered = native.parts.iter().filter(|part| part.rendered).count();
    let requested = out.len() + rendered * QUADS_PER_PART * CORNERS_PER_QUAD;
    if requested > MAX_POSED_VERTICES {
        return Err(MobError::VertexLimitExceeded {
            requested,
            limit: MAX_POSED_VERTICES,
        });
    }
    for part in native.parts.iter().filter(|part| part.rendered) {
        for quad in &part.quads {
            for corner in &quad.corners {
                out.push(MobVertex {
                    position: posed_position(part, corner.position, position, yaw),
                    uv: corner.uv,
                });
            }
        }
    }
    Ok(())
}

/// Applies the C01 pose to one raw vertex.
///
/// Native `ps.a(f)` post-multiplies translate(rotation point) with Rz, Ry and Rx; the
/// entity yaw is a further Ry around the origin. Zero rotations and zero translations
/// are exact identities so raw bits (including `-0.0`) survive unchanged.
pub(super) fn posed_position(
    part: &MobPart,
    vertex: [f32; 3],
    position: [f32; 3],
    yaw: f32,
) -> [f32; 3] {
    let mut p = vertex.map(|value| value * POSE_SCALE);
    p = rotate_axis(p, 0, part.angles[0]);
    p = rotate_axis(p, 1, part.angles[1]);
    p = rotate_axis(p, 2, part.angles[2]);
    for (axis, rotation_point) in part.rotation_point.iter().enumerate() {
        p[axis] += *rotation_point * POSE_SCALE;
    }
    p = rotate_axis(p, 1, yaw);
    for (axis, offset) in position.iter().enumerate() {
        if *offset != 0.0 {
            p[axis] += offset;
        }
    }
    p
}

/// Native `glRotatef(angle * 57.295776, axis)`; axes are applied in the fixed Z, Y, X order.
pub(super) fn rotate_axis(point: [f32; 3], axis: usize, angle: f32) -> [f32; 3] {
    if angle == 0.0 {
        return point;
    }
    let radians = (angle * 57.295_776).to_radians();
    let (sin, cos) = radians.sin_cos();
    match axis {
        0 => [
            point[0],
            point[1] * cos - point[2] * sin,
            point[1] * sin + point[2] * cos,
        ],
        1 => [
            point[0] * cos + point[2] * sin,
            point[1],
            -point[0] * sin + point[2] * cos,
        ],
        _ => [
            point[0] * cos - point[1] * sin,
            point[0] * sin + point[1] * cos,
            point[2],
        ],
    }
}
