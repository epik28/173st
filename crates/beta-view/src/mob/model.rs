use beta_core::entities::registry::MobKind;

/// Native `tz` quads always have four corners.
pub const CORNERS_PER_QUAD: usize = 4;
/// The pinned corpus has six quads per part.
pub const QUADS_PER_PART: usize = 6;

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

impl MobModel {
    /// True when a frozen native capture proved this model's geometry.
    ///
    /// The ENTITIES-004 types have no captured render corpus, so their model
    /// is [`NOT_RENDERED_MODEL`] and this returns false. They are never drawn
    /// with an approximated or invented model.
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        !self.parts.is_empty()
    }
}

/// Explicit marker for mob types without a native-verified viewer model.
///
/// ENTITIES-004 added `Chicken`, `Cow`, `Skeleton` and `Spider` to
/// [`MobKind`], but no frozen native render capture exists for them in this
/// worktree. They carry this empty model instead of invented geometry;
/// [`crate::mob::append_posed_vertices`] rejects them with
/// [`crate::mob::MobError::NotRendered`].
pub static NOT_RENDERED_MODEL: MobModel = MobModel {
    native_class: "not_rendered",
    parts: &[],
};

/// Returns the hardcoded native model for `kind`.
///
/// The four ENTITIES-002 types have captured geometry; the four ENTITIES-004
/// types explicitly return [`NOT_RENDERED_MODEL`].
#[must_use]
pub fn model(kind: MobKind) -> &'static MobModel {
    match kind {
        MobKind::Creeper => &CREEPER_MODEL,
        MobKind::Pig => &PIG_MODEL,
        MobKind::Sheep => &SHEEP_MODEL,
        MobKind::Zombie => &ZOMBIE_MODEL,
        MobKind::Chicken | MobKind::Cow | MobKind::Skeleton | MobKind::Spider => {
            &NOT_RENDERED_MODEL
        }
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
