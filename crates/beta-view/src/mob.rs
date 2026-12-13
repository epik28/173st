//! Native-verified CPU geometry for the four ENTITIES-002 mob models.
//!
//! The part, quad, UV, rotation and mask table is a hardcoded transcription of the
//! frozen `tests/fixtures/entities_render/native.tsv` corpus (ENTITIES-002-C01); it is
//! never read from the fixture at runtime. Every float keeps its exact native bits,
//! including negative zero.
//!
//! [`append_posed_vertices`] applies the pose fixed by C01:
//! `p = position + Ry(yaw) * (rotation_point * 0.0625 + Rz(az) * Ry(ay) * Rx(ax) * (v * 0.0625))`.

use std::error::Error;
use std::fmt;

use beta_core::entities::registry::MobKind;

/// Native `ps.a(float)` model scale applied to rotation points and vertices.
pub const POSE_SCALE: f32 = 0.0625;
/// Native `tz` quads always have four corners.
pub const CORNERS_PER_QUAD: usize = 4;
/// The pinned corpus has six quads per part.
pub const QUADS_PER_PART: usize = 6;
/// Posed-vertex cap for one output buffer; the four rendered models total exactly 600.
pub const MAX_POSED_VERTICES: usize = 600;

/// One raw model vertex: native `bt` position and `ib` texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
}

/// One native `tz` quad in fixed corner order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobQuad {
    pub corners: [MobVertex; CORNERS_PER_QUAD],
}

/// One native `ps` part, including the flags observed at pose P0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobPart {
    /// `<declaring_class>.<field>` exactly as in the native corpus.
    pub field: &'static str,
    /// Native `ps.a/b/c` rotation point in model units.
    pub rotation_point: [f32; 3],
    /// Native `ps.d/e/f` rotation angles in radians.
    pub angles: [f32; 3],
    /// Native `ps.g`.
    pub mirror: bool,
    /// Native `ps.h`.
    pub show: bool,
    /// Native `ps.i`.
    pub hidden: bool,
    /// Whether `ko.a(...)` actually submitted this part at pose P0.
    pub rendered: bool,
    pub quads: [MobQuad; QUADS_PER_PART],
}

/// One native model class and its lexicographic part order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobModel {
    pub native_class: &'static str,
    pub parts: &'static [MobPart],
}

/// Rejected pose input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobError {
    /// The posed output would exceed [`MAX_POSED_VERTICES`]; nothing was appended.
    VertexLimitExceeded { requested: usize, limit: usize },
    /// Position or yaw was NaN or infinite; nothing was appended.
    NonFinitePose,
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
        }
    }
}

impl Error for MobError {}

/// Returns the hardcoded native model for `kind`.
#[must_use]
pub fn model(kind: MobKind) -> &'static MobModel {
    match kind {
        MobKind::Creeper => &CREEPER_MODEL,
        MobKind::Pig => &PIG_MODEL,
        MobKind::Sheep => &SHEEP_MODEL,
        MobKind::Zombie => &ZOMBIE_MODEL,
    }
}

/// Appends every vertex of the rendered parts of `kind` at `position` with entity `yaw`.
///
/// Parts and quads keep the fixed native corpus order; non-rendered parts are skipped.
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
fn posed_position(part: &MobPart, vertex: [f32; 3], position: [f32; 3], yaw: f32) -> [f32; 3] {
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
fn rotate_axis(point: [f32; 3], axis: usize, angle: f32) -> [f32; 3] {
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

static CREEPER_PARTS: [MobPart; 7] = [
    MobPart {
        field: "il.a",
        rotation_point: [0.0, 4.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.3734375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2515625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.2515625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1234375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.0015625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.0015625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.1234375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.2484375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.1265625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1265625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2484375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.3734375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.2515625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.2515625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3734375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2484375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1265625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.1265625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.2484375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.4984375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.3765625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3765625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.4984375, 0.496875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.b",
        rotation_point: [0.0, 4.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: false,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.8734375, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7515625, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.7515625, 0.496875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6234375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.5015625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.5015625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.6234375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.7484375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.6265625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6265625, 0.246875],
                    },
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7484375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.8734375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.7515625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.7515625, 0.246875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8734375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7484375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6265625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.6265625, 0.496875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.7484375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.9984375, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.8765625, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8765625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.9984375, 0.496875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.c",
        rotation_point: [0.0, 4.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.4984375, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4390625, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.4390625, 0.996875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.4984375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3109375, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.2515625, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.2515625, 0.996875],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.3109375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.4359375, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.3140625, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3140625, 0.621875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4359375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.5609375, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.4390625, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.4390625, 0.621875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.5609375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4359375, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3140625, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.3140625, 0.996875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.4359375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.6234375, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.5015625, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.5015625, 0.996875],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.6234375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.d",
        rotation_point: [-2.0, 16.0, 4.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.e",
        rotation_point: [2.0, 16.0, 4.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.f",
        rotation_point: [-2.0, 16.0, -4.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "il.g",
        rotation_point: [2.0, 16.0, -4.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
];
static CREEPER_MODEL: MobModel = MobModel {
    native_class: "il",
    parts: &CREEPER_PARTS,
};

static PIG_PARTS: [MobPart; 6] = [
    MobPart {
        field: "nn.d",
        rotation_point: [0.0, 12.0, -6.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -4.0, 0.0],
                        uv: [0.3734375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -4.0, -8.0],
                        uv: [0.2515625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 4.0, -8.0],
                        uv: [0.2515625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 4.0, 0.0],
                        uv: [0.3734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -4.0, -8.0],
                        uv: [0.1234375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -4.0, 0.0],
                        uv: [0.0015625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, 0.0],
                        uv: [0.0015625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, -8.0],
                        uv: [0.1234375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -4.0, 0.0],
                        uv: [0.2484375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -4.0, 0.0],
                        uv: [0.1265625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -4.0, -8.0],
                        uv: [0.1265625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, -4.0, -8.0],
                        uv: [0.2484375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 4.0, -8.0],
                        uv: [0.3734375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, -8.0],
                        uv: [0.2515625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, 0.0],
                        uv: [0.2515625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, 4.0, 0.0],
                        uv: [0.3734375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -4.0, -8.0],
                        uv: [0.2484375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -4.0, -8.0],
                        uv: [0.1265625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, -8.0],
                        uv: [0.1265625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 4.0, -8.0],
                        uv: [0.2484375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -4.0, 0.0],
                        uv: [0.4984375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -4.0, 0.0],
                        uv: [0.3765625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 4.0, 0.0],
                        uv: [0.3765625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 4.0, 0.0],
                        uv: [0.4984375, 0.496875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.e",
        rotation_point: [0.0, 11.0, 2.0],
        angles: [1.5707964, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, -1e+01, 1.0],
                        uv: [0.8421875, 0.503125],
                    },
                    MobVertex {
                        position: [5.0, -1e+01, -7.0],
                        uv: [0.7203125, 0.503125],
                    },
                    MobVertex {
                        position: [5.0, 6.0, -7.0],
                        uv: [0.7203125, 0.996875],
                    },
                    MobVertex {
                        position: [5.0, 6.0, 1.0],
                        uv: [0.8421875, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-5.0, -1e+01, -7.0],
                        uv: [0.5609375, 0.503125],
                    },
                    MobVertex {
                        position: [-5.0, -1e+01, 1.0],
                        uv: [0.4390625, 0.503125],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, 1.0],
                        uv: [0.4390625, 0.996875],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, -7.0],
                        uv: [0.5609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, -1e+01, 1.0],
                        uv: [0.7171875, 0.253125],
                    },
                    MobVertex {
                        position: [-5.0, -1e+01, 1.0],
                        uv: [0.5640625, 0.253125],
                    },
                    MobVertex {
                        position: [-5.0, -1e+01, -7.0],
                        uv: [0.5640625, 0.496875],
                    },
                    MobVertex {
                        position: [5.0, -1e+01, -7.0],
                        uv: [0.7171875, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, 6.0, -7.0],
                        uv: [0.8734375, 0.253125],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, -7.0],
                        uv: [0.7203125, 0.253125],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, 1.0],
                        uv: [0.7203125, 0.496875],
                    },
                    MobVertex {
                        position: [5.0, 6.0, 1.0],
                        uv: [0.8734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, -1e+01, -7.0],
                        uv: [0.7171875, 0.503125],
                    },
                    MobVertex {
                        position: [-5.0, -1e+01, -7.0],
                        uv: [0.5640625, 0.503125],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, -7.0],
                        uv: [0.5640625, 0.996875],
                    },
                    MobVertex {
                        position: [5.0, 6.0, -7.0],
                        uv: [0.7171875, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-5.0, -1e+01, 1.0],
                        uv: [0.9984375, 0.503125],
                    },
                    MobVertex {
                        position: [5.0, -1e+01, 1.0],
                        uv: [0.8453125, 0.503125],
                    },
                    MobVertex {
                        position: [5.0, 6.0, 1.0],
                        uv: [0.8453125, 0.996875],
                    },
                    MobVertex {
                        position: [-5.0, 6.0, 1.0],
                        uv: [0.9984375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.f",
        rotation_point: [-3.0, 18.0, 7.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.g",
        rotation_point: [3.0, 18.0, 7.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.h",
        rotation_point: [-3.0, 18.0, -5.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.i",
        rotation_point: [3.0, 18.0, -5.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.0015625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0609375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, -2.0],
                        uv: [0.0640625, 0.809375],
                    },
                    MobVertex {
                        position: [2.0, 6.0, -2.0],
                        uv: [0.1234375, 0.809375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 6.0, 2.0],
                        uv: [0.1890625, 0.809375],
                    },
                    MobVertex {
                        position: [-2.0, 6.0, 2.0],
                        uv: [0.2484375, 0.809375],
                    },
                ],
            },
        ],
    },
];
static PIG_MODEL: MobModel = MobModel {
    native_class: "eh",
    parts: &PIG_PARTS,
};

static SHEEP_PARTS: [MobPart; 6] = [
    MobPart {
        field: "nn.d",
        rotation_point: [0.0, 6.0, -8.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -4.0, 2.0],
                        uv: [0.3421875, 0.253125],
                    },
                    MobVertex {
                        position: [3.0, -4.0, -6.0],
                        uv: [0.2203125, 0.253125],
                    },
                    MobVertex {
                        position: [3.0, 2.0, -6.0],
                        uv: [0.2203125, 0.434375],
                    },
                    MobVertex {
                        position: [3.0, 2.0, 2.0],
                        uv: [0.3421875, 0.434375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -4.0, -6.0],
                        uv: [0.1234375, 0.253125],
                    },
                    MobVertex {
                        position: [-3.0, -4.0, 2.0],
                        uv: [0.0015625, 0.253125],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, 2.0],
                        uv: [0.0015625, 0.434375],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, -6.0],
                        uv: [0.1234375, 0.434375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -4.0, 2.0],
                        uv: [0.2171875, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, -4.0, 2.0],
                        uv: [0.1265625, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, -4.0, -6.0],
                        uv: [0.1265625, 0.246875],
                    },
                    MobVertex {
                        position: [3.0, -4.0, -6.0],
                        uv: [0.2171875, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, 2.0, -6.0],
                        uv: [0.3109375, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, -6.0],
                        uv: [0.2203125, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, 2.0],
                        uv: [0.2203125, 0.246875],
                    },
                    MobVertex {
                        position: [3.0, 2.0, 2.0],
                        uv: [0.3109375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -4.0, -6.0],
                        uv: [0.2171875, 0.253125],
                    },
                    MobVertex {
                        position: [-3.0, -4.0, -6.0],
                        uv: [0.1265625, 0.253125],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, -6.0],
                        uv: [0.1265625, 0.434375],
                    },
                    MobVertex {
                        position: [3.0, 2.0, -6.0],
                        uv: [0.2171875, 0.434375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -4.0, 2.0],
                        uv: [0.4359375, 0.253125],
                    },
                    MobVertex {
                        position: [3.0, -4.0, 2.0],
                        uv: [0.3453125, 0.253125],
                    },
                    MobVertex {
                        position: [3.0, 2.0, 2.0],
                        uv: [0.3453125, 0.434375],
                    },
                    MobVertex {
                        position: [-3.0, 2.0, 2.0],
                        uv: [0.4359375, 0.434375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.e",
        rotation_point: [0.0, 5.0, 2.0],
        angles: [1.5707964, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -1e+01, -1.0],
                        uv: [0.7484375, 0.440625],
                    },
                    MobVertex {
                        position: [4.0, -1e+01, -7.0],
                        uv: [0.6578125, 0.440625],
                    },
                    MobVertex {
                        position: [4.0, 6.0, -7.0],
                        uv: [0.6578125, 0.934375],
                    },
                    MobVertex {
                        position: [4.0, 6.0, -1.0],
                        uv: [0.7484375, 0.934375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -1e+01, -7.0],
                        uv: [0.5296875, 0.440625],
                    },
                    MobVertex {
                        position: [-4.0, -1e+01, -1.0],
                        uv: [0.4390625, 0.440625],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -1.0],
                        uv: [0.4390625, 0.934375],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -7.0],
                        uv: [0.5296875, 0.934375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -1e+01, -1.0],
                        uv: [0.6546875, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -1e+01, -1.0],
                        uv: [0.5328125, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -1e+01, -7.0],
                        uv: [0.5328125, 0.434375],
                    },
                    MobVertex {
                        position: [4.0, -1e+01, -7.0],
                        uv: [0.6546875, 0.434375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 6.0, -7.0],
                        uv: [0.7796875, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -7.0],
                        uv: [0.6578125, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -1.0],
                        uv: [0.6578125, 0.434375],
                    },
                    MobVertex {
                        position: [4.0, 6.0, -1.0],
                        uv: [0.7796875, 0.434375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -1e+01, -7.0],
                        uv: [0.6546875, 0.440625],
                    },
                    MobVertex {
                        position: [-4.0, -1e+01, -7.0],
                        uv: [0.5328125, 0.440625],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -7.0],
                        uv: [0.5328125, 0.934375],
                    },
                    MobVertex {
                        position: [4.0, 6.0, -7.0],
                        uv: [0.6546875, 0.934375],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -1e+01, -1.0],
                        uv: [0.8734375, 0.440625],
                    },
                    MobVertex {
                        position: [4.0, -1e+01, -1.0],
                        uv: [0.7515625, 0.440625],
                    },
                    MobVertex {
                        position: [4.0, 6.0, -1.0],
                        uv: [0.7515625, 0.934375],
                    },
                    MobVertex {
                        position: [-4.0, 6.0, -1.0],
                        uv: [0.8734375, 0.934375],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.f",
        rotation_point: [-3.0, 12.0, 7.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.g",
        rotation_point: [3.0, 12.0, 7.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.h",
        rotation_point: [-3.0, 12.0, -5.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "nn.i",
        rotation_point: [3.0, 12.0, -5.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                ],
            },
        ],
    },
];
static SHEEP_MODEL: MobModel = MobModel {
    native_class: "mw",
    parts: &SHEEP_PARTS,
};

static ZOMBIE_PARTS: [MobPart; 9] = [
    MobPart {
        field: "fh.a",
        rotation_point: [0.0, 0.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.3734375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2515625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.2515625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1234375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.0015625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.0015625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.1234375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.2484375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.1265625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1265625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2484375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.3734375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.2515625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.2515625, 0.246875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3734375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, -8.0, -4.0],
                        uv: [0.2484375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, -8.0, -4.0],
                        uv: [0.1265625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -4.0],
                        uv: [0.1265625, 0.496875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -4.0],
                        uv: [0.2484375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, -8.0, 4.0],
                        uv: [0.4984375, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, -8.0, 4.0],
                        uv: [0.3765625, 0.253125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 4.0],
                        uv: [0.3765625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 4.0],
                        uv: [0.4984375, 0.496875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.b",
        rotation_point: [0.0, 0.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.8734375, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7515625, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.7515625, 0.496875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8734375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6234375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.5015625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.5015625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.6234375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.7484375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.6265625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6265625, 0.246875],
                    },
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7484375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.8734375, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.7515625, 0.003125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.7515625, 0.246875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8734375, 0.246875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.5, -8.5, -4.5],
                        uv: [0.7484375, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, -8.5, -4.5],
                        uv: [0.6265625, 0.253125],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, -4.5],
                        uv: [0.6265625, 0.496875],
                    },
                    MobVertex {
                        position: [4.5, 0.5, -4.5],
                        uv: [0.7484375, 0.496875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.5, -8.5, 4.5],
                        uv: [0.9984375, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, -8.5, 4.5],
                        uv: [0.8765625, 0.253125],
                    },
                    MobVertex {
                        position: [4.5, 0.5, 4.5],
                        uv: [0.8765625, 0.496875],
                    },
                    MobVertex {
                        position: [-4.5, 0.5, 4.5],
                        uv: [0.9984375, 0.496875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.c",
        rotation_point: [0.0, 0.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.4984375, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4390625, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.4390625, 0.996875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.4984375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3109375, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.2515625, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.2515625, 0.996875],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.3109375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.4359375, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.3140625, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3140625, 0.621875],
                    },
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4359375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.5609375, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.4390625, 0.503125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.4390625, 0.621875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.5609375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [4.0, 0.0, -2.0],
                        uv: [0.4359375, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 0.0, -2.0],
                        uv: [0.3140625, 0.628125],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, -2.0],
                        uv: [0.3140625, 0.996875],
                    },
                    MobVertex {
                        position: [4.0, 12.0, -2.0],
                        uv: [0.4359375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-4.0, 0.0, 2.0],
                        uv: [0.6234375, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 0.0, 2.0],
                        uv: [0.5015625, 0.628125],
                    },
                    MobVertex {
                        position: [4.0, 12.0, 2.0],
                        uv: [0.5015625, 0.996875],
                    },
                    MobVertex {
                        position: [-4.0, 12.0, 2.0],
                        uv: [0.6234375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.d",
        rotation_point: [-5.0, 2.0, 0.0],
        angles: [-1.5707964, -0.1, 0.1],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [1.0, -2.0, 2.0],
                        uv: [0.8109375, 0.628125],
                    },
                    MobVertex {
                        position: [1.0, -2.0, -2.0],
                        uv: [0.7515625, 0.628125],
                    },
                    MobVertex {
                        position: [1.0, 1e+01, -2.0],
                        uv: [0.7515625, 0.996875],
                    },
                    MobVertex {
                        position: [1.0, 1e+01, 2.0],
                        uv: [0.8109375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -2.0, -2.0],
                        uv: [0.6859375, 0.628125],
                    },
                    MobVertex {
                        position: [-3.0, -2.0, 2.0],
                        uv: [0.6265625, 0.628125],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, 2.0],
                        uv: [0.6265625, 0.996875],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, -2.0],
                        uv: [0.6859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [1.0, -2.0, 2.0],
                        uv: [0.7484375, 0.503125],
                    },
                    MobVertex {
                        position: [-3.0, -2.0, 2.0],
                        uv: [0.6890625, 0.503125],
                    },
                    MobVertex {
                        position: [-3.0, -2.0, -2.0],
                        uv: [0.6890625, 0.621875],
                    },
                    MobVertex {
                        position: [1.0, -2.0, -2.0],
                        uv: [0.7484375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [1.0, 1e+01, -2.0],
                        uv: [0.8109375, 0.503125],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, -2.0],
                        uv: [0.7515625, 0.503125],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, 2.0],
                        uv: [0.7515625, 0.621875],
                    },
                    MobVertex {
                        position: [1.0, 1e+01, 2.0],
                        uv: [0.8109375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [1.0, -2.0, -2.0],
                        uv: [0.7484375, 0.628125],
                    },
                    MobVertex {
                        position: [-3.0, -2.0, -2.0],
                        uv: [0.6890625, 0.628125],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, -2.0],
                        uv: [0.6890625, 0.996875],
                    },
                    MobVertex {
                        position: [1.0, 1e+01, -2.0],
                        uv: [0.7484375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -2.0, 2.0],
                        uv: [0.8734375, 0.628125],
                    },
                    MobVertex {
                        position: [1.0, -2.0, 2.0],
                        uv: [0.8140625, 0.628125],
                    },
                    MobVertex {
                        position: [1.0, 1e+01, 2.0],
                        uv: [0.8140625, 0.996875],
                    },
                    MobVertex {
                        position: [-3.0, 1e+01, 2.0],
                        uv: [0.8734375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.e",
        rotation_point: [5.0, 2.0, -0.0],
        angles: [-1.5707964, 0.1, -0.1],
        mirror: true,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-1.0, 1e+01, 2.0],
                        uv: [0.8109375, 0.996875],
                    },
                    MobVertex {
                        position: [-1.0, 1e+01, -2.0],
                        uv: [0.7515625, 0.996875],
                    },
                    MobVertex {
                        position: [-1.0, -2.0, -2.0],
                        uv: [0.7515625, 0.628125],
                    },
                    MobVertex {
                        position: [-1.0, -2.0, 2.0],
                        uv: [0.8109375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, 1e+01, -2.0],
                        uv: [0.6859375, 0.996875],
                    },
                    MobVertex {
                        position: [3.0, 1e+01, 2.0],
                        uv: [0.6265625, 0.996875],
                    },
                    MobVertex {
                        position: [3.0, -2.0, 2.0],
                        uv: [0.6265625, 0.628125],
                    },
                    MobVertex {
                        position: [3.0, -2.0, -2.0],
                        uv: [0.6859375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-1.0, -2.0, -2.0],
                        uv: [0.7484375, 0.621875],
                    },
                    MobVertex {
                        position: [3.0, -2.0, -2.0],
                        uv: [0.6890625, 0.621875],
                    },
                    MobVertex {
                        position: [3.0, -2.0, 2.0],
                        uv: [0.6890625, 0.503125],
                    },
                    MobVertex {
                        position: [-1.0, -2.0, 2.0],
                        uv: [0.7484375, 0.503125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-1.0, 1e+01, 2.0],
                        uv: [0.8109375, 0.621875],
                    },
                    MobVertex {
                        position: [3.0, 1e+01, 2.0],
                        uv: [0.7515625, 0.621875],
                    },
                    MobVertex {
                        position: [3.0, 1e+01, -2.0],
                        uv: [0.7515625, 0.503125],
                    },
                    MobVertex {
                        position: [-1.0, 1e+01, -2.0],
                        uv: [0.8109375, 0.503125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-1.0, 1e+01, -2.0],
                        uv: [0.7484375, 0.996875],
                    },
                    MobVertex {
                        position: [3.0, 1e+01, -2.0],
                        uv: [0.6890625, 0.996875],
                    },
                    MobVertex {
                        position: [3.0, -2.0, -2.0],
                        uv: [0.6890625, 0.628125],
                    },
                    MobVertex {
                        position: [-1.0, -2.0, -2.0],
                        uv: [0.7484375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, 1e+01, 2.0],
                        uv: [0.8734375, 0.996875],
                    },
                    MobVertex {
                        position: [-1.0, 1e+01, 2.0],
                        uv: [0.8140625, 0.996875],
                    },
                    MobVertex {
                        position: [-1.0, -2.0, 2.0],
                        uv: [0.8140625, 0.628125],
                    },
                    MobVertex {
                        position: [3.0, -2.0, 2.0],
                        uv: [0.8734375, 0.628125],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.f",
        rotation_point: [-2.0, 12.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.g",
        rotation_point: [2.0, 12.0, 0.0],
        angles: [-0.0, 0.0, 0.0],
        mirror: true,
        show: true,
        hidden: false,
        rendered: true,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.1265625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.1859375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.0609375, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.0015625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.0015625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.0609375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.0640625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.1234375, 0.503125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1859375, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.1265625, 0.621875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.1265625, 0.503125],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1859375, 0.503125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-2.0, 12.0, -2.0],
                        uv: [0.1234375, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 12.0, -2.0],
                        uv: [0.0640625, 0.996875],
                    },
                    MobVertex {
                        position: [2.0, 0.0, -2.0],
                        uv: [0.0640625, 0.628125],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, -2.0],
                        uv: [0.1234375, 0.628125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [2.0, 12.0, 2.0],
                        uv: [0.2484375, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 12.0, 2.0],
                        uv: [0.1890625, 0.996875],
                    },
                    MobVertex {
                        position: [-2.0, 0.0, 2.0],
                        uv: [0.1890625, 0.628125],
                    },
                    MobVertex {
                        position: [2.0, 0.0, 2.0],
                        uv: [0.2484375, 0.628125],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.h",
        rotation_point: [0.0, 0.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: false,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -6.0, 0.0],
                        uv: [0.4984375, 0.034375],
                    },
                    MobVertex {
                        position: [3.0, -6.0, -1.0],
                        uv: [0.4859375, 0.034375],
                    },
                    MobVertex {
                        position: [3.0, 0.0, -1.0],
                        uv: [0.4859375, 0.215625],
                    },
                    MobVertex {
                        position: [3.0, 0.0, 0.0],
                        uv: [0.4984375, 0.215625],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -6.0, -1.0],
                        uv: [0.3890625, 0.034375],
                    },
                    MobVertex {
                        position: [-3.0, -6.0, 0.0],
                        uv: [0.3765625, 0.034375],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, 0.0],
                        uv: [0.3765625, 0.215625],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, -1.0],
                        uv: [0.3890625, 0.215625],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -6.0, 0.0],
                        uv: [0.4828125, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, -6.0, 0.0],
                        uv: [0.3921875, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, -6.0, -1.0],
                        uv: [0.3921875, 0.028125],
                    },
                    MobVertex {
                        position: [3.0, -6.0, -1.0],
                        uv: [0.4828125, 0.028125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, 0.0, -1.0],
                        uv: [0.5765625, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, -1.0],
                        uv: [0.4859375, 0.003125],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, 0.0],
                        uv: [0.4859375, 0.028125],
                    },
                    MobVertex {
                        position: [3.0, 0.0, 0.0],
                        uv: [0.5765625, 0.028125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [3.0, -6.0, -1.0],
                        uv: [0.4828125, 0.034375],
                    },
                    MobVertex {
                        position: [-3.0, -6.0, -1.0],
                        uv: [0.3921875, 0.034375],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, -1.0],
                        uv: [0.3921875, 0.215625],
                    },
                    MobVertex {
                        position: [3.0, 0.0, -1.0],
                        uv: [0.4828125, 0.215625],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-3.0, -6.0, 0.0],
                        uv: [0.5921875, 0.034375],
                    },
                    MobVertex {
                        position: [3.0, -6.0, 0.0],
                        uv: [0.5015625, 0.034375],
                    },
                    MobVertex {
                        position: [3.0, 0.0, 0.0],
                        uv: [0.5015625, 0.215625],
                    },
                    MobVertex {
                        position: [-3.0, 0.0, 0.0],
                        uv: [0.5921875, 0.215625],
                    },
                ],
            },
        ],
    },
    MobPart {
        field: "fh.i",
        rotation_point: [0.0, 0.0, 0.0],
        angles: [0.0, 0.0, 0.0],
        mirror: false,
        show: true,
        hidden: false,
        rendered: false,
        quads: [
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, 0.0, 0.0],
                        uv: [0.1859375, 0.034375],
                    },
                    MobVertex {
                        position: [5.0, 0.0, -1.0],
                        uv: [0.1734375, 0.034375],
                    },
                    MobVertex {
                        position: [5.0, 16.0, -1.0],
                        uv: [0.1734375, 0.528125],
                    },
                    MobVertex {
                        position: [5.0, 16.0, 0.0],
                        uv: [0.1859375, 0.528125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-5.0, 0.0, -1.0],
                        uv: [0.0140625, 0.034375],
                    },
                    MobVertex {
                        position: [-5.0, 0.0, 0.0],
                        uv: [0.0015625, 0.034375],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, 0.0],
                        uv: [0.0015625, 0.528125],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, -1.0],
                        uv: [0.0140625, 0.528125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, 0.0, 0.0],
                        uv: [0.1703125, 0.003125],
                    },
                    MobVertex {
                        position: [-5.0, 0.0, 0.0],
                        uv: [0.0171875, 0.003125],
                    },
                    MobVertex {
                        position: [-5.0, 0.0, -1.0],
                        uv: [0.0171875, 0.028125],
                    },
                    MobVertex {
                        position: [5.0, 0.0, -1.0],
                        uv: [0.1703125, 0.028125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, 16.0, -1.0],
                        uv: [0.3265625, 0.003125],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, -1.0],
                        uv: [0.1734375, 0.003125],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, 0.0],
                        uv: [0.1734375, 0.028125],
                    },
                    MobVertex {
                        position: [5.0, 16.0, 0.0],
                        uv: [0.3265625, 0.028125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [5.0, 0.0, -1.0],
                        uv: [0.1703125, 0.034375],
                    },
                    MobVertex {
                        position: [-5.0, 0.0, -1.0],
                        uv: [0.0171875, 0.034375],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, -1.0],
                        uv: [0.0171875, 0.528125],
                    },
                    MobVertex {
                        position: [5.0, 16.0, -1.0],
                        uv: [0.1703125, 0.528125],
                    },
                ],
            },
            MobQuad {
                corners: [
                    MobVertex {
                        position: [-5.0, 0.0, 0.0],
                        uv: [0.3421875, 0.034375],
                    },
                    MobVertex {
                        position: [5.0, 0.0, 0.0],
                        uv: [0.1890625, 0.034375],
                    },
                    MobVertex {
                        position: [5.0, 16.0, 0.0],
                        uv: [0.1890625, 0.528125],
                    },
                    MobVertex {
                        position: [-5.0, 16.0, 0.0],
                        uv: [0.3421875, 0.528125],
                    },
                ],
            },
        ],
    },
];
static ZOMBIE_MODEL: MobModel = MobModel {
    native_class: "ej",
    parts: &ZOMBIE_PARTS,
};

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../tests/fixtures/entities_render/native.tsv");

    fn fixture_parts() -> Vec<(MobKind, &'static MobPart)> {
        MobKind::ALL
            .iter()
            .flat_map(|kind| native_parts(*kind).map(move |part| (*kind, part)))
            .collect()
    }

    fn native_parts(kind: MobKind) -> impl Iterator<Item = &'static MobPart> {
        model(kind).parts.iter()
    }

    fn hex(value: &str) -> u32 {
        u32::from_str_radix(value, 16).unwrap()
    }

    fn bits(values: &[f32]) -> Vec<u32> {
        values.iter().map(|value| value.to_bits()).collect()
    }

    #[test]
    fn raw_table_matches_native_fixture_bit_for_bit() {
        let flat = fixture_parts();
        assert_eq!(flat.len(), 28);
        let (mut cases, mut parts, mut vertices) = (0, 0, 0);
        for line in FIXTURE.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[0] {
                "case" => {
                    let kind = MobKind::ALL[cases];
                    let native = model(kind);
                    assert_eq!(fields[1], kind.as_str());
                    assert_eq!(fields[2], native.native_class);
                    assert_eq!(
                        fields[3..9].join("\t"),
                        "00000000\t00000000\t00000000\t00000000\t00000000\t3d800000"
                    );
                    assert_eq!(fields[9].parse::<usize>().unwrap(), native.parts.len());
                    assert_eq!(
                        fields[10].parse::<usize>().unwrap(),
                        native.parts.len() * QUADS_PER_PART * CORNERS_PER_QUAD
                    );
                    cases += 1;
                }
                "part" => {
                    let (kind, part) = flat[parts];
                    assert_eq!(fields[1], kind.as_str());
                    assert_eq!(fields[2], model(kind).native_class);
                    assert_eq!(fields[3].parse::<usize>().unwrap(), parts);
                    assert_eq!(fields[4], part.field);
                    assert_eq!(
                        bits(&part.rotation_point),
                        [hex(fields[5]), hex(fields[6]), hex(fields[7])],
                        "{}",
                        part.field
                    );
                    assert_eq!(
                        bits(&part.angles),
                        [hex(fields[8]), hex(fields[9]), hex(fields[10])],
                        "{}",
                        part.field
                    );
                    assert_eq!(fields[11] == "1", part.mirror, "{}", part.field);
                    assert_eq!(fields[12] == "1", part.show, "{}", part.field);
                    assert_eq!(fields[13] == "1", part.hidden, "{}", part.field);
                    assert_eq!(fields[14] == "1", part.rendered, "{}", part.field);
                    parts += 1;
                }
                "vertex" => {
                    let (kind, part) = flat[fields[3].parse::<usize>().unwrap()];
                    let quad = fields[4].parse::<usize>().unwrap();
                    let corner = fields[5].parse::<usize>().unwrap();
                    assert_eq!(fields[1], kind.as_str());
                    assert_eq!(fields[2], model(kind).native_class);
                    let vertex = part.quads[quad].corners[corner];
                    assert_eq!(
                        bits(&vertex.position),
                        [hex(fields[6]), hex(fields[7]), hex(fields[8])],
                        "{} quad {quad} corner {corner}",
                        part.field
                    );
                    assert_eq!(
                        bits(&vertex.uv),
                        [hex(fields[9]), hex(fields[10])],
                        "{} quad {quad} corner {corner}",
                        part.field
                    );
                    vertices += 1;
                }
                row if row.starts_with('#') => {}
                other => panic!("unexpected native row {other}"),
            }
        }
        assert_eq!((cases, parts, vertices), (4, 28, 672));
    }

    #[test]
    fn negative_zero_is_preserved() {
        let mut rotation_zeros = 0;
        for (_, part) in fixture_parts() {
            for value in part.rotation_point.into_iter().chain(part.angles) {
                if value.to_bits() == 0x8000_0000 {
                    assert!(value.is_sign_negative());
                    assert_eq!(value, 0.0);
                    rotation_zeros += 1;
                }
            }
        }
        // Native `-0.0` occurs in part angles and in fh.e's rotation point.
        assert_eq!(rotation_zeros, 8);
        assert_ne!((-0.0f32).to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn rendered_mask_matches_native_counts() {
        for (kind, count) in [
            (MobKind::Creeper, 6),
            (MobKind::Pig, 6),
            (MobKind::Sheep, 6),
            (MobKind::Zombie, 7),
        ] {
            let native = model(kind);
            assert_eq!(
                native.parts.iter().filter(|part| part.rendered).count(),
                count,
                "{}",
                kind.as_str()
            );
            assert!(native.parts.iter().all(|part| part.show && !part.hidden));
        }
        assert!(!model(MobKind::Creeper).parts[1].rendered);
        let zombie = model(MobKind::Zombie);
        assert!(zombie.parts[6].rendered);
        assert!(!zombie.parts[7].rendered);
        assert!(!zombie.parts[8].rendered);
    }

    #[test]
    fn posed_vertex_count_is_600() {
        let mut out = Vec::new();
        for kind in MobKind::ALL {
            let before = out.len();
            append_posed_vertices(kind, [0.0; 3], 0.0, &mut out).unwrap();
            let expected = if kind == MobKind::Zombie { 168 } else { 144 };
            assert_eq!(out.len() - before, expected, "{}", kind.as_str());
        }
        assert_eq!(out.len(), MAX_POSED_VERTICES);
        let full = out.clone();
        assert_eq!(
            append_posed_vertices(MobKind::Creeper, [0.0; 3], 0.0, &mut out),
            Err(MobError::VertexLimitExceeded {
                requested: 744,
                limit: 600
            })
        );
        assert_eq!(out, full);
        assert_eq!(
            append_posed_vertices(MobKind::Zombie, [f32::NAN, 0.0, 0.0], 0.0, &mut out),
            Err(MobError::NonFinitePose)
        );
        assert_eq!(out, full);
    }

    #[test]
    fn zero_angles_match_scale_formula_exactly() {
        let mut checked = 0;
        for (_, part) in fixture_parts() {
            if part.angles != [0.0; 3] {
                continue;
            }
            for quad in part.quads {
                for vertex in quad.corners {
                    let posed = posed_position(part, vertex.position, [0.0; 3], 0.0);
                    let expected = [0, 1, 2].map(|axis| {
                        part.rotation_point[axis] * POSE_SCALE + vertex.position[axis] * POSE_SCALE
                    });
                    assert_eq!(
                        posed.map(f32::to_bits),
                        expected.map(f32::to_bits),
                        "{}",
                        part.field
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 0);
    }

    fn synthetic_part(rotation_point: [f32; 3], angles: [f32; 3]) -> MobPart {
        let vertex = MobVertex {
            position: [0.0; 3],
            uv: [0.0; 2],
        };
        MobPart {
            field: "test.part",
            rotation_point,
            angles,
            mirror: false,
            show: true,
            hidden: false,
            rendered: true,
            quads: [MobQuad {
                corners: [vertex; CORNERS_PER_QUAD],
            }; QUADS_PER_PART],
        }
    }

    #[test]
    fn quarter_turn_z_maps_x_to_y() {
        let rotated = rotate_axis([1.0, 0.0, 0.0], 2, std::f32::consts::FRAC_PI_2);
        assert!(rotated[0].abs() <= 1e-6, "{rotated:?}");
        assert!((rotated[1] - 1.0).abs() <= 1e-6, "{rotated:?}");
        assert!(rotated[2].abs() <= 1e-6, "{rotated:?}");
        let part = synthetic_part([0.0; 3], [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
        let posed = posed_position(&part, [16.0, 0.0, 0.0], [0.0; 3], 0.0);
        assert!(posed[0].abs() <= 1e-6, "{posed:?}");
        assert!((posed[1] - 1.0).abs() <= 1e-6, "{posed:?}");
    }

    #[test]
    fn rotation_point_is_translated_after_rotation() {
        let part = synthetic_part([1.0, 0.0, 0.0], [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
        let posed = posed_position(&part, [0.0; 3], [0.0; 3], 0.0);
        // Post-multiplied translate-then-rotate puts the rotation point at +X*scale;
        // a pre-multiplied rotation would put it at +Y*scale instead.
        assert!((posed[0] - POSE_SCALE).abs() <= 1e-6, "{posed:?}");
        assert!(posed[1].abs() <= 1e-6, "{posed:?}");
        assert!(posed[2].abs() <= 1e-6, "{posed:?}");
    }

    #[test]
    fn yaw_rotates_the_whole_part_around_the_entity_origin() {
        let part = synthetic_part([0.0; 3], [0.0; 3]);
        let posed = posed_position(
            &part,
            [16.0, 0.0, 0.0],
            [0.0; 3],
            std::f32::consts::FRAC_PI_2,
        );
        // v * 0.0625 = (1, 0, 0); Ry(90 degrees) maps +X to -Z.
        assert!(posed[0].abs() <= 1e-6, "{posed:?}");
        assert!(posed[1].abs() <= 1e-6, "{posed:?}");
        assert!((posed[2] + 1.0).abs() <= 1e-6, "{posed:?}");
    }

    #[test]
    fn posed_vertices_are_finite_and_bounded() {
        let mut out = Vec::new();
        for kind in MobKind::ALL {
            append_posed_vertices(kind, [0.0; 3], 0.0, &mut out).unwrap();
        }
        for vertex in &out {
            for value in vertex.position.into_iter().chain(vertex.uv) {
                assert!(value.is_finite(), "{value}");
                assert!(value.abs() <= 4.0, "{value}");
            }
        }
        let mut extreme = Vec::new();
        append_posed_vertices(
            MobKind::Zombie,
            [1.0e6, -1.0e6, 1.0e6],
            123.456,
            &mut extreme,
        )
        .unwrap();
        assert_eq!(extreme.len(), 168);
        assert!(
            extreme
                .iter()
                .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
        );
    }
}
