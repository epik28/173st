//! Beta 1.7.3 full-screen HUD overlays: vignette state and overlay geometry.
//!
//! This mirrors the full-screen overlays drawn by `uq.a(FZII)V` in the
//! pinned client JAR:
//!
//! * the vignette (`uq.a(FII)V`): a `/misc/vignette.png` quad, blend
//!   `(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)`, vertex color `(c, c, c)`, where
//!   `c = uq.c` is updated once per rendered frame toward `1 - brightness`;
//! * the pumpkin blur (`uq.a(II)V`): a `/misc/pumpkinblur.png` quad with
//!   normal alpha blending and white vertex color, gated by the helmet slot;
//! * the P4d overlays (PRESENT-006): the Nether-portal wash
//!   (`uq.b(FII)V`), the sleep tint inside `uq.a(FZII)V` and the hotbar
//!   stack popup (`uq.a(IIIF)V`).
//!
//! Geometry is in logical GUI coordinates, the native `Tessellator` input:
//! corners `(0,h) (w,h) (w,0) (0,0)` with UVs `(0,1) (1,1) (1,0) (0,0)`,
//! expanded to triangles `(0,1,2)` and `(0,2,3)`. The pinned layout table
//! (`tests/fixtures/hud_overlay/layout.tsv`) is the source of truth for this
//! corner order. The caller applies the GUI scale and the logical-to-clip
//! transform; this module never samples or uploads a texture.
//!
//! The P4d tables in `tests/fixtures/hud_p4d/` are bytecode-derived from the
//! pinned JAR, not a native numeric capture: the three private methods need
//! GL11 and the render engine and have no GL-free entry point. Every f32 step
//! below keeps the native operation order and the tests compare raw bits.

/// One vertex of the 28-byte HUD-cube layout used by `vs_hud_cube`:
/// position at offset 0, UV at 8, RGB tint at 16.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct OverlayVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub tint: [f32; 3],
}

/// Native quad-to-triangle expansion: `(0,1,2)` and `(0,2,3)`.
const QUAD_TRIANGLES: [usize; 6] = [0, 1, 2, 0, 2, 3];

/// The full-viewport quad in logical GUI pixels (y grows downwards).
///
/// No division is performed, so a zero viewport is accepted and every
/// component stays finite.
fn quad_vertices(width: f32, height: f32, tint: [f32; 3]) -> [OverlayVertex; 6] {
    let corners = [
        OverlayVertex {
            position: [0.0, height],
            uv: [0.0, 1.0],
            tint,
        },
        OverlayVertex {
            position: [width, height],
            uv: [1.0, 1.0],
            tint,
        },
        OverlayVertex {
            position: [width, 0.0],
            uv: [1.0, 0.0],
            tint,
        },
        OverlayVertex {
            position: [0.0, 0.0],
            uv: [0.0, 0.0],
            tint,
        },
    ];
    QUAD_TRIANGLES.map(|index| corners[index])
}

/// The pumpkin blur draw gate of `uq.a(FZII)V`.
///
/// Native order: `!kv.A` (hide GUI) first, then the helmet stack
/// (`ix.d(3)`) must exist and its item id must equal `uu.bb.bn` (86 at
/// runtime; parameterized here). The held item is irrelevant.
#[must_use]
pub fn pumpkin_blur_visible(hide_gui: bool, helmet_item: Option<u16>, pumpkin_item: u16) -> bool {
    !hide_gui && helmet_item == Some(pumpkin_item)
}

/// Geometry of the pumpkin blur quad with white vertex color.
#[must_use]
pub fn pumpkin_blur_vertices(width: f32, height: f32) -> [OverlayVertex; 6] {
    quad_vertices(width, height, [1.0; 3])
}

/// The native `uq.c` vignette brightness state.
///
/// The ramp is updated once per rendered frame, so it is frame-rate
/// dependent, exactly like the original.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vignette {
    level: f32,
}

impl Vignette {
    /// The pinned ramp start `0.0f` used by `vignette.tsv`.
    ///
    /// The native `uq` constructor sets `1.0f`; the fixture deliberately
    /// starts at `0.0f` so the 20-step sequence covers the full range (see
    /// `tests/fixtures/hud_overlay/provenance.md`).
    #[must_use]
    pub const fn new() -> Self {
        Self { level: 0.0 }
    }

    /// Current `uq.c` brightness.
    #[must_use]
    pub const fn level(&self) -> f32 {
        self.level
    }

    /// One frame update of `uq.a(FII)V` and returns the new level.
    ///
    /// Exact native order: `target = 1.0f - brightness` in f32, clamp with
    /// `fcmpg`/`fcmpl` comparisons, `diff = target - level` in f32, then
    /// `level = (f32)((double)level + (double)diff * 0.01d)`.
    ///
    /// NaN brightness propagates: both native comparisons are false for NaN,
    /// and `f32::clamp` likewise returns NaN for a NaN input, so the value is
    /// not replaced by a bound.
    pub fn tick(&mut self, brightness: f32) -> f32 {
        let target = (1.0 - brightness).clamp(0.0, 1.0);
        let diff = target - self.level;
        self.level = (f64::from(self.level) + f64::from(diff) * 0.01) as f32;
        self.level
    }

    /// Vertex color `(c, c, c)` of the vignette quad.
    #[must_use]
    pub fn tint(&self) -> [f32; 3] {
        [self.level; 3]
    }

    /// Geometry of the vignette quad in logical GUI pixels.
    #[must_use]
    pub fn vertices(&self, width: f32, height: f32) -> [OverlayVertex; 6] {
        quad_vertices(width, height, self.tint())
    }
}

// ---------------------------------------------------------------------------
// PRESENT-006 P4d overlays: portal wash, sleep tint, hotbar stack popup.
// ---------------------------------------------------------------------------

/// Native terrain atlas is a 16x16 grid of tiles (`ak.bm` indexes it).
pub const TERRAIN_TILES_PER_ROW: i32 = 16;
/// Native portal quad depth `ldc2_w -90.0d`; HUD vertices are 2D and drop it.
pub const PORTAL_QUAD_Z: f64 = -90.0;
/// Native portal blend factors: `GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA`.
pub const PORTAL_BLEND: [u32; 2] = [770, 771];
/// Native sleep-tint blend factors from `ub.a(IIIII)`: same pair.
pub const SLEEP_TINT_BLEND: [u32; 2] = [770, 771];
/// Native sleep-tint RGB base `1052704` (`0x101020`).
pub const SLEEP_TINT_RGB: u32 = 1_052_704;
/// Highest reachable sleep timer: capped at 100 while sleeping, reset at 110.
pub const SLEEP_TIMER_MAX: i32 = 110;
/// Native popup counter after a hotbar switch (`iz.b = 40`).
pub const ITEM_POPUP_MAX: i32 = 40;
/// Native `0.0125f` `timeInPortal` rise per contacting tick.
pub const PORTAL_TIME_RISE: f32 = f32::from_bits(0x3c4c_cccd);
/// Native `0.05f` `timeInPortal` decay per non-contacting tick.
pub const PORTAL_TIME_DECAY: f32 = f32::from_bits(0x3d4c_cccd);
/// Native `0.8f` multiplier of the portal alpha transform.
pub const PORTAL_ALPHA_SCALE: f32 = f32::from_bits(0x3f4c_cccd);
/// Native `0.2f` addend of the portal alpha transform.
pub const PORTAL_ALPHA_OFFSET: f32 = f32::from_bits(0x3e4c_cccd);

const F32_ONE: f32 = 1.0;
const F32_TWO: f32 = 2.0;
const F32_FIVE: f32 = 5.0;
const F32_TEN: f32 = 10.0;
const F32_SIXTEEN: f32 = 16.0;
const F32_HUNDRED: f32 = 100.0;
const F32_SLEEP_SCALE: f32 = 220.0;
const F32_CHANNEL_MAX: f32 = 255.0;

/// Rejection reasons for P4d overlay inputs.
///
/// Every constructor validates all inputs before producing a value, so a
/// rejected input never yields a partially updated state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudOverlayError {
    /// A floating-point input is NaN or infinite.
    NonFinite { field: &'static str },
    /// A counter or timer is negative.
    Negative { field: &'static str },
    /// A value is outside the range the pinned bytecode can produce.
    OutOfRange { field: &'static str },
    /// A hotbar slot outside the native `0..=8`.
    SlotOutOfRange { slot: i32 },
    /// A P4d frame would exceed the fixed GPU vertex buffer.
    CapacityExceeded { vertices: usize },
}

impl std::fmt::Display for HudOverlayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinite { field } => write!(formatter, "{field} is not finite"),
            Self::Negative { field } => write!(formatter, "{field} is negative"),
            Self::OutOfRange { field } => write!(formatter, "{field} is out of range"),
            Self::SlotOutOfRange { slot } => {
                write!(formatter, "hotbar slot {slot} is outside 0..=8")
            }
            Self::CapacityExceeded { vertices } => {
                write!(
                    formatter,
                    "P4d frame of {vertices} vertices exceeds the buffer"
                )
            }
        }
    }
}

impl std::error::Error for HudOverlayError {}

fn validate_unit(field: &'static str, value: f32) -> Result<(), HudOverlayError> {
    if !value.is_finite() {
        return Err(HudOverlayError::NonFinite { field });
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(HudOverlayError::OutOfRange { field });
    }
    Ok(())
}

fn validate_viewport(width: f32, height: f32) -> Result<(), HudOverlayError> {
    for (field, value) in [("overlay width", width), ("overlay height", height)] {
        if !value.is_finite() {
            return Err(HudOverlayError::NonFinite { field });
        }
        if value < 0.0 {
            return Err(HudOverlayError::OutOfRange { field });
        }
    }
    Ok(())
}

/// One native P4d overlay vertex: logical GUI position, atlas UV and the
/// RGBA vertex color set by `glColor4f`.
///
/// 32 bytes with no padding. Unlike [`OverlayVertex`] it carries the alpha
/// channel; it is the uploaded layout of the additive P4d pipelines
/// (`p4d_pipeline`/`p4d_solid_pipeline`), which no fixed HUD pipeline uses.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct P4dVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// WGSL for the additive P4d pipelines: a per-vertex RGBA HUD vertex with the
/// native fixed-pipeline colour modulate, plus a textureless solid variant
/// for `ub.a(IIIII)` rectangles such as the sleep tint.
pub const P4D_SHADER: &str = r#"
struct P4dVertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};
struct P4dVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};
override OUTPUT_SRGB: u32 = 0u;
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;
fn p4d_srgb_to_linear(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / vec3<f32>(12.92);
    let high = pow((encoded + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(low, high, encoded > vec3<f32>(0.04045));
}
@vertex fn vs_p4d(input: P4dVertexIn) -> P4dVertexOut {
    var out: P4dVertexOut;
    out.clip = vec4<f32>(input.position, 0.0, 1.0);
    out.uv = input.uv;
    out.color = input.color;
    return out;
}
@fragment fn fs_p4d(input: P4dVertexOut) -> @location(0) vec4<f32> {
    // Native fixed pipeline modulate: texture times per-vertex colour,
    // alpha included.
    let rgba = textureSample(atlas, atlas_sampler, input.uv) * input.color;
    if OUTPUT_SRGB != 0u {
        return vec4<f32>(p4d_srgb_to_linear(rgba.rgb), rgba.a);
    }
    return rgba;
}
@fragment fn fs_p4d_solid(input: P4dVertexOut) -> @location(0) vec4<f32> {
    if OUTPUT_SRGB != 0u {
        return vec4<f32>(p4d_srgb_to_linear(input.color.rgb), input.color.a);
    }
    return input.color;
}
"#;

/// Bytes per uploaded P4d vertex (32-byte `P4dVertex`).
pub const P4D_VERTEX_BYTES: usize = std::mem::size_of::<P4dVertex>();
/// Fixed GPU buffer capacity: portal quad, the widest popup (a 36-vertex
/// terrain cube plus a 6-vertex item overlay) and the sleep-tint quad.
pub const P4D_VERTEX_CAPACITY: usize = 6 + 36 + 6 + 6;

/// Logical GUI-space vertex to clip space, the same transform as
/// `hud::quad_vertices`: the logical size is floored at one so a degenerate
/// window stays finite.
fn clip_vertex(vertex: P4dVertex, width: f32, height: f32) -> P4dVertex {
    let width = width.max(1.0);
    let height = height.max(1.0);
    P4dVertex {
        position: [
            vertex.position[0] / width * 2.0 - 1.0,
            1.0 - vertex.position[1] / height * 2.0,
        ],
        ..vertex
    }
}

/// One frame of P4d GPU vertices in native draw order, with the ranges each
/// draw call uses.
///
/// The native order inside `uq.a(FZII)V` is portal wash (offset 200), the
/// hotbar item loop (974..1021: scaled icon then count/durability overlay),
/// then the sleep tint (1032..1132). Ranges are recorded in push order, so
/// callers push portal, popup terrain, popup items and sleep in that order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct P4dFrame {
    vertices: Vec<P4dVertex>,
    portal: Option<std::ops::Range<u32>>,
    popup_terrain: Option<std::ops::Range<u32>>,
    popup_items: Option<std::ops::Range<u32>>,
    sleep: Option<std::ops::Range<u32>>,
}

impl P4dFrame {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            vertices: Vec::new(),
            portal: None,
            popup_terrain: None,
            popup_items: None,
            sleep: None,
        }
    }

    /// Unchecked append; the caller has already bounded `vertices`.
    fn append(&mut self, vertices: impl IntoIterator<Item = P4dVertex>) -> std::ops::Range<u32> {
        let start = self.vertices.len() as u32;
        self.vertices.extend(vertices);
        start..self.vertices.len() as u32
    }

    /// Appends the portal quad, converting the native logical vertices to
    /// clip space. `None` keeps the native `f > 0` gate closed.
    pub fn push_portal(
        &mut self,
        vertices: Option<[P4dVertex; 6]>,
        width: f32,
        height: f32,
    ) -> Result<(), HudOverlayError> {
        let Some(vertices) = vertices else {
            return Ok(());
        };
        validate_viewport(width, height)?;
        if self.vertices.len() + vertices.len() > P4D_VERTEX_CAPACITY {
            return Err(HudOverlayError::CapacityExceeded {
                vertices: self.vertices.len() + vertices.len(),
            });
        }
        self.portal = Some(self.append(vertices.map(|vertex| clip_vertex(vertex, width, height))));
        Ok(())
    }

    /// Appends the scaled hotbar icon vertices drawn by `bb.a` on the terrain
    /// atlas. The vertices are already clip space (the caller applies the
    /// popup transform).
    pub fn push_popup_terrain(
        &mut self,
        vertices: impl IntoIterator<Item = P4dVertex>,
    ) -> Result<(), HudOverlayError> {
        let vertices: Vec<P4dVertex> = vertices.into_iter().collect();
        if self.vertices.len() + vertices.len() > P4D_VERTEX_CAPACITY {
            return Err(HudOverlayError::CapacityExceeded {
                vertices: self.vertices.len() + vertices.len(),
            });
        }
        if !vertices.is_empty() {
            self.popup_terrain = Some(self.append(vertices));
        }
        Ok(())
    }

    /// Appends the scaled hotbar icon vertices drawn by `bb.a` on the items
    /// atlas (already clip space).
    pub fn push_popup_items(
        &mut self,
        vertices: impl IntoIterator<Item = P4dVertex>,
    ) -> Result<(), HudOverlayError> {
        let vertices: Vec<P4dVertex> = vertices.into_iter().collect();
        if self.vertices.len() + vertices.len() > P4D_VERTEX_CAPACITY {
            return Err(HudOverlayError::CapacityExceeded {
                vertices: self.vertices.len() + vertices.len(),
            });
        }
        if !vertices.is_empty() {
            self.popup_items = Some(self.append(vertices));
        }
        Ok(())
    }

    /// Appends the full-screen sleep tint when the native gate `dc.P() > 0`
    /// is open.
    pub fn push_sleep(
        &mut self,
        tint: &SleepTint,
        width: f32,
        height: f32,
    ) -> Result<(), HudOverlayError> {
        if !tint.visible() {
            return Ok(());
        }
        let vertices = tint.vertices(width, height)?;
        if self.vertices.len() + vertices.len() > P4D_VERTEX_CAPACITY {
            return Err(HudOverlayError::CapacityExceeded {
                vertices: self.vertices.len() + vertices.len(),
            });
        }
        self.sleep = Some(self.append(vertices.map(|vertex| clip_vertex(vertex, width, height))));
        Ok(())
    }

    #[must_use]
    pub fn vertices(&self) -> &[P4dVertex] {
        &self.vertices
    }

    /// The exact vertex bytes uploaded to the P4d GPU buffer.
    #[must_use]
    pub fn upload(&self) -> &[u8] {
        bytemuck::cast_slice(&self.vertices)
    }

    #[must_use]
    pub fn portal(&self) -> Option<std::ops::Range<u32>> {
        self.portal.clone()
    }

    #[must_use]
    pub fn popup_terrain(&self) -> Option<std::ops::Range<u32>> {
        self.popup_terrain.clone()
    }

    #[must_use]
    pub fn popup_items(&self) -> Option<std::ops::Range<u32>> {
        self.popup_items.clone()
    }

    #[must_use]
    pub fn sleep(&self) -> Option<std::ops::Range<u32>> {
        self.sleep.clone()
    }
}

/// Native quad corners `(0,h) (w,h) (w,0) (0,0)` expanded to the two
/// triangles `(0,1,2)` and `(0,2,3)`; `uv` is in that corner order.
fn p4d_quad(width: f32, height: f32, uv: [[f32; 2]; 4], color: [f32; 4]) -> [P4dVertex; 6] {
    let corners = [
        P4dVertex {
            position: [0.0, height],
            uv: uv[0],
            color,
        },
        P4dVertex {
            position: [width, height],
            uv: uv[1],
            color,
        },
        P4dVertex {
            position: [width, 0.0],
            uv: uv[2],
            color,
        },
        P4dVertex {
            position: [0.0, 0.0],
            uv: uv[3],
            color,
        },
    ];
    QUAD_TRIANGLES.map(|index| corners[index])
}

/// Native terrain-tile UV window derived from `uu.bf.bm` (`ak.bm`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainUv {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

impl TerrainUv {
    /// `u0=(bm%16)/16.0f; v0=(bm/16)/16.0f; u1=(bm%16+1)/16.0f; v1=(bm/16+1)/16.0f`.
    ///
    /// A tile outside the 16x16 atlas is rejected: Java's `%` would produce
    /// negative UVs for a negative `bm`, which the pinned client never does.
    pub fn from_tile(tile: i32) -> Result<Self, HudOverlayError> {
        if !(0..TERRAIN_TILES_PER_ROW * TERRAIN_TILES_PER_ROW).contains(&tile) {
            return Err(HudOverlayError::OutOfRange {
                field: "terrain tile",
            });
        }
        let column = (tile % TERRAIN_TILES_PER_ROW) as f32;
        let row = (tile / TERRAIN_TILES_PER_ROW) as f32;
        Ok(Self {
            u0: column / F32_SIXTEEN,
            v0: row / F32_SIXTEEN,
            u1: (column + F32_ONE) / F32_SIXTEEN,
            v1: (row + F32_ONE) / F32_SIXTEEN,
        })
    }

    /// Native corner UV order `(u0,v1) (u1,v1) (u1,v0) (u0,v0)`.
    #[must_use]
    pub const fn quad(self) -> [[f32; 2]; 4] {
        [
            [self.u0, self.v1],
            [self.u1, self.v1],
            [self.u1, self.v0],
            [self.u0, self.v0],
        ]
    }
}

/// `uq.b(FII)V` offsets 0..21: `f<1 ? (f*f)*(f*f)*0.8f+0.2f : f`.
///
/// Every operation is rounded to f32 in the native order. `NaN` is not
/// `< 1` (`fcmpg`), so it skips the transform like Rust's `<`.
#[must_use]
pub fn portal_alpha(f: f32) -> f32 {
    let mut f = f;
    if f < F32_ONE {
        f *= f;
        f *= f;
        let scaled = f * PORTAL_ALPHA_SCALE;
        f = scaled + PORTAL_ALPHA_OFFSET;
    }
    f
}

/// Native `dc.B`/`dc.C` `timeInPortal` pair used by the portal wash.
///
/// The render call site computes `f = C + (B - C) * partial` in f32 and draws
/// only when `f > 0` (`fcmpl/ifle`). `dc.o()V` copies `C = B` first, then
/// rises by `0.0125f` (capped at 1) while in a portal or decays by `0.05f`
/// (clamped at 0) otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PortalOverlay {
    previous: f32,
    current: f32,
}

impl PortalOverlay {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            previous: 0.0,
            current: 0.0,
        }
    }

    /// Both native times must be finite and inside `[0, 1]` (the timer is
    /// clamped by `dc.o()V`).
    pub fn from_times(previous: f32, current: f32) -> Result<Self, HudOverlayError> {
        validate_unit("portal previous time", previous)?;
        validate_unit("portal current time", current)?;
        Ok(Self { previous, current })
    }

    /// External-timer constructor: the viewer's `PortalRuntime` keeps only
    /// the current `dc.B`, so without a stored `dc.C` the interpolation is
    /// evaluated at `partial = 1` (`f = B`).
    pub fn from_current(current: f32) -> Result<Self, HudOverlayError> {
        Self::from_times(current, current)
    }

    /// Validates both times first, so a rejected pair leaves the state as is.
    pub fn set_times(&mut self, previous: f32, current: f32) -> Result<(), HudOverlayError> {
        let next = Self::from_times(previous, current)?;
        *self = next;
        Ok(())
    }

    #[must_use]
    pub const fn previous(&self) -> f32 {
        self.previous
    }

    #[must_use]
    pub const fn current(&self) -> f32 {
        self.current
    }

    /// Records one observed `dc.B` value (after each native tick). Whenever
    /// the value changes, the previous one becomes `dc.C`, exactly like
    /// `dc.o()V`'s `C = B` before the update; repeated observations are
    /// no-ops.
    pub fn observe(&mut self, current: f32) -> Result<(), HudOverlayError> {
        validate_unit("portal current time", current)?;
        if current.to_bits() != self.current.to_bits() {
            self.previous = self.current;
            self.current = current;
        }
        Ok(())
    }

    /// One `dc.o()V` tick; returns the new `dc.B`.
    pub fn tick(&mut self, in_portal: bool) -> f32 {
        self.previous = self.current;
        if in_portal {
            self.current += PORTAL_TIME_RISE;
            if self.current >= F32_ONE {
                self.current = F32_ONE;
            }
        } else {
            if self.current > 0.0 {
                self.current -= PORTAL_TIME_DECAY;
            }
            if self.current < 0.0 {
                self.current = 0.0;
            }
        }
        self.current
    }

    /// `f = C + (B - C) * partial` with the native f32 order.
    pub fn interpolated_time(&self, partial: f32) -> Result<f32, HudOverlayError> {
        validate_unit("partial tick", partial)?;
        let delta = self.current - self.previous;
        Ok(self.previous + delta * partial)
    }

    /// The native `f > 0` gate plus the alpha transform; `None` skips the
    /// draw exactly like `fcmpl/ifle`.
    pub fn alpha(&self, partial: f32) -> Result<Option<f32>, HudOverlayError> {
        let f = self.interpolated_time(partial)?;
        Ok((f > 0.0).then(|| portal_alpha(f)))
    }

    /// Native quad vertices with the exact RGBA vertex color `(1,1,1,f)`.
    ///
    /// `None` when the native gate is closed. The viewport and tile are
    /// validated before any vertex is produced.
    pub fn vertices(
        &self,
        width: f32,
        height: f32,
        tile: i32,
        partial: f32,
    ) -> Result<Option<[P4dVertex; 6]>, HudOverlayError> {
        validate_viewport(width, height)?;
        let Some(alpha) = self.alpha(partial)? else {
            return Ok(None);
        };
        let uv = TerrainUv::from_tile(tile)?;
        Ok(Some(p4d_quad(
            width,
            height,
            uv.quad(),
            [1.0, 1.0, 1.0, alpha],
        )))
    }
}

/// `uq.a(FZII)V` offsets 1069..1109 sleep tint. The pinned bytecode reads
/// `dc.P()` (`gs.a`, the NBT `SleepTimer`), not health: the card's
/// "damage tint" label is recorded as a discrepancy by the C01 audit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SleepTint {
    timer: i32,
    factor: f32,
    alpha: i32,
    color: u32,
}

impl SleepTint {
    #[must_use]
    pub const fn timer(&self) -> i32 {
        self.timer
    }

    /// Native draw gate `dc.P() > 0`.
    #[must_use]
    pub const fn visible(&self) -> bool {
        self.timer > 0
    }

    #[must_use]
    pub const fn factor(&self) -> f32 {
        self.factor
    }

    #[must_use]
    pub const fn alpha(&self) -> i32 {
        self.alpha
    }

    /// Packed ARGB `(alpha<<24)|1052704`.
    #[must_use]
    pub const fn color(&self) -> u32 {
        self.color
    }

    /// Native `ub.a` channel split, in `glColor4f(r, g, b, a)` order.
    #[must_use]
    pub fn color_rgba(&self) -> [f32; 4] {
        let channel = |shift: u32| ((self.color >> shift) & 255) as f32 / F32_CHANNEL_MAX;
        [channel(16), channel(8), channel(0), channel(24)]
    }

    /// Full-screen solid rect (`ub.a(0, 0, width, height, color)`).
    pub fn vertices(&self, width: f32, height: f32) -> Result<[P4dVertex; 6], HudOverlayError> {
        validate_viewport(width, height)?;
        Ok(p4d_quad(width, height, [[0.0; 2]; 4], self.color_rgba()))
    }
}

/// Native sleep-tint state for a `SleepTimer` value.
///
/// The formula is exact: `f=(float)t/100.0f; if(f>1)f=1.0f-(float)(t-100)/10.0f;
/// alpha=(int)(220.0f*f); color=(alpha<<24)|1052704`. The timer is limited to
/// the reachable `0..=110`; anything else is rejected instead of silently
/// producing the Java overflow behavior the pinned client never reaches.
pub fn sleep_tint(timer: i32) -> Result<SleepTint, HudOverlayError> {
    if timer < 0 {
        return Err(HudOverlayError::Negative {
            field: "sleep timer",
        });
    }
    if timer > SLEEP_TIMER_MAX {
        return Err(HudOverlayError::OutOfRange {
            field: "sleep timer",
        });
    }
    let mut factor = timer as f32 / F32_HUNDRED;
    // fcmpl/ifle: NaN is not > 1 and would skip the adjustment.
    if factor > F32_ONE {
        let wake = (timer - 100) as f32;
        factor = F32_ONE - wake / F32_TEN;
    }
    let scaled = F32_SLEEP_SCALE * factor;
    // Java f2i truncates toward zero; every value here is in 0..=220.
    let alpha = scaled as i32;
    let color = ((alpha as u32) << 24) | SLEEP_TINT_RGB;
    Ok(SleepTint {
        timer,
        factor,
        alpha,
        color,
    })
}

/// Native `gs.a` (`SleepTimer`) from the saved player NBT.
///
/// `gs.n(nu)` reads the short tag `SleepTimer`; the last duplicate wins like
/// the native map put. Values outside the reachable `0..=110` (a corrupt or
/// hand-edited save) are rejected instead of producing the Java overflow
/// behavior the pinned client never reaches.
pub fn saved_sleep_timer(player: Option<&beta_core::nbt::Tag>) -> Option<i32> {
    let beta_core::nbt::Tag::Compound(fields) = player? else {
        return None;
    };
    let (_, tag) = fields.iter().rev().find(|(name, _)| name == "SleepTimer")?;
    let beta_core::nbt::Tag::Short(timer) = tag else {
        return None;
    };
    let timer = i32::from(*timer);
    (0..=SLEEP_TIMER_MAX).contains(&timer).then_some(timer)
}

/// `uq.a(IIIF)V` hotbar stack popup transform.
///
/// Native order: `anim=(float)iz.b-partial`; when `anim > 0` push, translate
/// to `(x+8, y+12)`, scale `(1/factor, (factor+1)/2, 1)` with
/// `factor=1.0f+anim/5.0f`, translate back, draw the stack, pop, then draw
/// the unscaled count/durability overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemNamePopup {
    anim: f32,
    factor: Option<f32>,
    scale_x: Option<f32>,
    scale_y: Option<f32>,
    anchor: [f32; 2],
}

impl ItemNamePopup {
    #[must_use]
    pub const fn anim(&self) -> f32 {
        self.anim
    }

    /// Whether the native `anim > 0` branch pushed the matrix.
    #[must_use]
    pub const fn pushed(&self) -> bool {
        self.factor.is_some()
    }

    #[must_use]
    pub const fn factor(&self) -> Option<f32> {
        self.factor
    }

    #[must_use]
    pub const fn scale_x(&self) -> Option<f32> {
        self.scale_x
    }

    #[must_use]
    pub const fn scale_y(&self) -> Option<f32> {
        self.scale_y
    }

    #[must_use]
    pub const fn anchor(&self) -> [f32; 2] {
        self.anchor
    }

    /// `T(anchor) * S * T(-anchor)` applied to one logical point.
    ///
    /// The pinned tables pin only the scale components, so this uses the
    /// direct `anchor + (p - anchor) * scale` form rather than reproducing
    /// GL's f32 matrix-composition rounding.
    #[must_use]
    pub fn transform(&self, point: [f32; 2]) -> [f32; 2] {
        match (self.scale_x, self.scale_y) {
            (Some(scale_x), Some(scale_y)) => [
                self.anchor[0] + (point[0] - self.anchor[0]) * scale_x,
                self.anchor[1] + (point[1] - self.anchor[1]) * scale_y,
            ],
            _ => point,
        }
    }

    /// Transformed icon rectangle `[x, y, width, height]`; unchanged when the
    /// popup is not pushed.
    #[must_use]
    pub fn icon_rect(&self, rect: [f32; 4]) -> [f32; 4] {
        if !self.pushed() {
            return rect;
        }
        let top_left = self.transform([rect[0], rect[1]]);
        let bottom_right = self.transform([rect[0] + rect[2], rect[1] + rect[3]]);
        [
            top_left[0],
            top_left[1],
            bottom_right[0] - top_left[0],
            bottom_right[1] - top_left[1],
        ]
    }

    /// The native logical anchor mapped to clip space for a physical
    /// viewport: `anchor * gui_scale` then the `hud::quad_vertices` transform.
    #[must_use]
    pub fn clip_anchor(&self, gui_scale: u32, width: u32, height: u32) -> [f32; 2] {
        let scale = gui_scale.max(1) as f32;
        let width = width.max(1) as f32;
        let height = height.max(1) as f32;
        [
            self.anchor[0] * scale / width * 2.0 - 1.0,
            1.0 - self.anchor[1] * scale / height * 2.0,
        ]
    }

    /// Applies the pinned scale around `anchor` in clip space.
    ///
    /// `T(anchor) * S * T(-anchor)` is affine, so applying it after the
    /// logical-to-clip mapping gives the same result as applying it in GUI
    /// space first.
    #[must_use]
    pub fn transform_clip(&self, point: [f32; 2], anchor: [f32; 2]) -> [f32; 2] {
        match (self.scale_x, self.scale_y) {
            (Some(scale_x), Some(scale_y)) => [
                anchor[0] + (point[0] - anchor[0]) * scale_x,
                anchor[1] + (point[1] - anchor[1]) * scale_y,
            ],
            _ => point,
        }
    }
}

/// Native anchor `(x+8, y+12)` for `x=width/2-90+20*slot+2`, `y=height-19`,
/// with Java integer division and 32-bit int math.
pub fn item_name_anchor(width: u32, height: u32, slot: i32) -> Result<[f32; 2], HudOverlayError> {
    if !(0..=8).contains(&slot) {
        return Err(HudOverlayError::SlotOutOfRange { slot });
    }
    let width = i32::try_from(width).map_err(|_| HudOverlayError::OutOfRange {
        field: "viewport width",
    })?;
    let height = i32::try_from(height).map_err(|_| HudOverlayError::OutOfRange {
        field: "viewport height",
    })?;
    let x = width / 2 - 90 + 20 * slot + 2;
    let y = height - 16 - 3;
    Ok([(x + 8) as f32, (y + 12) as f32])
}

/// Popup state for one hotbar slot at `time = iz.b` and the frame partial tick.
pub fn item_name_popup(
    time: i32,
    partial: f32,
    width: u32,
    height: u32,
    slot: i32,
) -> Result<ItemNamePopup, HudOverlayError> {
    if !(0..=ITEM_POPUP_MAX).contains(&time) {
        return Err(HudOverlayError::OutOfRange {
            field: "item popup time",
        });
    }
    validate_unit("partial tick", partial)?;
    let anchor = item_name_anchor(width, height, slot)?;
    let anim = time as f32 - partial;
    let (factor, scale_x, scale_y) = if anim > 0.0 {
        let factor = F32_ONE + anim / F32_FIVE;
        (
            Some(factor),
            Some(F32_ONE / factor),
            Some((factor + F32_ONE) / F32_TWO),
        )
    } else {
        (None, None, None)
    };
    Ok(ItemNamePopup {
        anim,
        factor,
        scale_x,
        scale_y,
        anchor,
    })
}

/// Native per-stack popup counter model (`iz.b`): a hotbar switch restarts it
/// at 40 and `iz.a(fd,sn,int,boolean)` decrements it once per tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HotbarPopup {
    slot: u8,
    time: i32,
    /// False until the first tick adopts the already-selected slot, so
    /// loading a world with a saved selection does not replay the switch
    /// animation.
    primed: bool,
}

impl HotbarPopup {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slot: 0,
            time: 0,
            primed: false,
        }
    }

    #[must_use]
    pub const fn slot(&self) -> u8 {
        self.slot
    }

    #[must_use]
    pub const fn time(&self) -> i32 {
        self.time
    }

    /// One tick for the selected slot; a switch returns 40, otherwise the
    /// counter decays by one. Slots above 8 are clamped like the hotbar.
    ///
    /// The first tick only adopts the current slot: the counter starts at
    /// zero on world load, not at a switch.
    pub fn tick(&mut self, selected: u8) -> i32 {
        let selected = selected.min(8);
        if !self.primed {
            self.primed = true;
            self.slot = selected;
            return self.time;
        }
        if selected != self.slot {
            self.slot = selected;
            self.time = ITEM_POPUP_MAX;
        } else if self.time > 0 {
            self.time -= 1;
        }
        self.time
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::mem::{align_of, offset_of, size_of};

    use super::*;

    const LAYOUT: &str = include_str!("../../../tests/fixtures/hud_overlay/layout.tsv");
    const VIGNETTE: &str = include_str!("../../../tests/fixtures/hud_overlay/vignette.tsv");

    fn hex_bits(field: &str) -> u32 {
        assert_eq!(field.len(), 8, "8 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "lowercase hex in {field:?}"
        );
        u32::from_str_radix(field, 16).expect("hex bits")
    }

    fn parse_u32(field: &str) -> u32 {
        let value: u32 = field.parse().expect("u32 field");
        assert_eq!(value.to_string(), field, "canonical integer {field:?}");
        value
    }

    /// `(tick, brightness bits, level bits)`, strict about the pinned header,
    /// the column count and tick order.
    fn vignette_rows() -> Vec<(u32, u32, u32)> {
        let mut lines = VIGNETTE.lines();
        assert!(
            lines
                .next()
                .expect("vignette header")
                .starts_with("#HUD_VIGNETTE 1 ")
        );
        let mut rows = Vec::new();
        for line in lines {
            if line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 3, "vignette row {line:?}");
            let tick = parse_u32(fields[0]);
            assert_eq!(tick, rows.len() as u32, "ticks are consecutive from 0");
            rows.push((tick, hex_bits(fields[1]), hex_bits(fields[2])));
        }
        assert_eq!(rows.len(), 21, "initial state plus 20 ticks");
        rows
    }

    /// Replays the ramp with the native f32/f64 order and returns level bits.
    fn native_ramp(rows: &[(u32, u32, u32)]) -> Vec<u32> {
        let mut vignette = Vignette::new();
        let mut levels = vec![vignette.level().to_bits()];
        for &(_, brightness, _) in &rows[1..] {
            levels.push(vignette.tick(f32::from_bits(brightness)).to_bits());
        }
        levels
    }

    /// Mutation variant: `diff` stays in f64 instead of being rounded back to
    /// f32 before the multiply-add.
    fn double_precision_diff_ramp(rows: &[(u32, u32, u32)]) -> Vec<u32> {
        let mut level = 0.0_f32;
        let mut levels = vec![level.to_bits()];
        for &(_, brightness, _) in &rows[1..] {
            let target = (1.0 - f32::from_bits(brightness)).clamp(0.0, 1.0);
            let diff = f64::from(target) - f64::from(level);
            level = (f64::from(level) + diff * 0.01) as f32;
            levels.push(level.to_bits());
        }
        levels
    }

    #[test]
    fn vignette_ramp_matches_every_pinned_row_as_raw_bits() {
        let rows = vignette_rows();
        let pinned: Vec<u32> = rows.iter().map(|&(_, _, bits)| bits).collect();
        assert_eq!(pinned[0], 0.0_f32.to_bits(), "row 0 is the ramp start");
        assert_eq!(native_ramp(&rows), pinned);
    }

    #[test]
    fn every_pinned_vignette_row_is_load_bearing() {
        let rows = vignette_rows();
        let actual = native_ramp(&rows);
        for row in 0..rows.len() {
            let mut mutated: Vec<u32> = rows.iter().map(|&(_, _, bits)| bits).collect();
            mutated[row] ^= 1;
            let first_mismatch = actual
                .iter()
                .zip(&mutated)
                .position(|(left, right)| left != right);
            assert_eq!(first_mismatch, Some(row), "mutated row {row} must fail");
        }
    }

    #[test]
    fn double_precision_diff_fails_a_pinned_row() {
        let rows = vignette_rows();
        let pinned: Vec<u32> = rows.iter().map(|&(_, _, bits)| bits).collect();
        let variant = double_precision_diff_ramp(&rows);
        let first_mismatch = pinned
            .iter()
            .zip(&variant)
            .position(|(left, right)| left != right);
        assert_eq!(
            first_mismatch,
            Some(6),
            "keeping diff in f64 must diverge from a pinned row"
        );
    }

    #[test]
    fn brightness_is_clamped_by_native_comparisons() {
        let mut warm = Vignette::new();
        for _ in 0..7 {
            warm.tick(0.0);
        }
        let mut upper = warm;
        let mut neutral = warm;
        assert_eq!(
            upper.tick(-1.0).to_bits(),
            neutral.tick(0.0).to_bits(),
            "brightness -1 clamps target to 1 like brightness 0"
        );
        let mut lower = warm;
        let mut dark = warm;
        assert_eq!(
            lower.tick(2.0).to_bits(),
            dark.tick(1.0).to_bits(),
            "brightness 2 clamps target to 0 like brightness 1"
        );
        assert!((0.0..=1.0).contains(&upper.level()));
        assert!((0.0..=1.0).contains(&lower.level()));
    }

    #[test]
    fn nan_brightness_propagates_without_an_extra_clamp() {
        // fcmpg/fcmpl are both false for NaN, so the native target stays NaN
        // and the level becomes NaN; `f32::clamp` would hide this by
        // returning a bound.
        let mut vignette = Vignette::new();
        assert!(vignette.tick(f32::NAN).is_nan());
        assert!(vignette.level().is_nan());
        // NaN is sticky: the next update has a NaN diff as well.
        assert!(vignette.tick(0.0).is_nan());
        assert!(vignette.tint().iter().all(|component| component.is_nan()));
    }

    #[test]
    fn overlay_vertex_matches_the_28_byte_hud_cube_layout() {
        assert_eq!(size_of::<OverlayVertex>(), 28);
        assert_eq!(align_of::<OverlayVertex>(), 4);
        assert_eq!(offset_of!(OverlayVertex, position), 0);
        assert_eq!(offset_of!(OverlayVertex, uv), 8);
        assert_eq!(offset_of!(OverlayVertex, tint), 16);

        let vertex = OverlayVertex {
            position: [1.0, 2.0],
            uv: [3.0, 4.0],
            tint: [5.0, 6.0, 7.0],
        };
        let bytes = bytemuck::bytes_of(&vertex);
        assert_eq!(bytes.len(), size_of::<OverlayVertex>());
        assert_eq!(bytemuck::from_bytes::<OverlayVertex>(bytes), &vertex);
        let zeroed: OverlayVertex = bytemuck::Zeroable::zeroed();
        assert_eq!(zeroed.position, [0.0; 2]);
        assert_eq!(zeroed.uv, [0.0; 2]);
        assert_eq!(zeroed.tint, [0.0; 3]);
    }

    /// Native quad corners `(0,h) (w,h) (w,0) (0,0)` recovered from the
    /// triangle expansion `(0,1,2)` and `(0,2,3)`.
    fn quad_corners(vertices: &[OverlayVertex; 6]) -> [([f32; 2], [f32; 2]); 4] {
        assert_eq!(vertices[0], vertices[3], "shared first corner");
        assert_eq!(vertices[2], vertices[4], "shared last corner");
        [
            (vertices[0].position, vertices[0].uv),
            (vertices[1].position, vertices[1].uv),
            (vertices[2].position, vertices[2].uv),
            (vertices[5].position, vertices[5].uv),
        ]
    }

    #[derive(Debug)]
    struct LayoutRow {
        viewport: (u32, u32),
        scale: u32,
        overlay: &'static str,
        corner: usize,
        logical: [f32; 2],
        uv: [f32; 2],
    }

    fn layout_rows() -> Vec<LayoutRow> {
        let mut lines = LAYOUT.lines();
        assert!(
            lines
                .next()
                .expect("layout header")
                .starts_with("#HUD_OVERLAY_LAYOUT 1 ")
        );
        assert!(lines.next().expect("scale note").starts_with("#qq_scale:"));
        assert_eq!(
            lines.next().expect("column header"),
            "#row viewport_w viewport_h scale overlay corner lx ly u v px py"
        );
        let mut rows = Vec::new();
        let mut keys = BTreeSet::new();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 11, "layout row {line:?}");
            let viewport = (parse_u32(fields[0]), parse_u32(fields[1]));
            let scale = parse_u32(fields[2]);
            assert!(scale >= 1);
            let overlay = match fields[3] {
                "pumpkin_blur" | "vignette" => fields[3],
                other => panic!("unknown overlay {other:?}"),
            };
            let corner = parse_u32(fields[4]) as usize;
            assert!(corner < 4, "corner {corner}");
            let logical = [parse_u32(fields[5]) as f32, parse_u32(fields[6]) as f32];
            let uv = [parse_u32(fields[7]) as f32, parse_u32(fields[8]) as f32];
            let physical = [parse_u32(fields[9]), parse_u32(fields[10])];
            assert_eq!(
                physical,
                [logical[0] as u32 * scale, logical[1] as u32 * scale],
                "physical corner is the logical corner times the scale"
            );
            assert!(keys.insert((viewport, overlay, corner)), "duplicate row");
            rows.push(LayoutRow {
                viewport,
                scale,
                overlay,
                corner,
                logical,
                uv,
            });
        }
        assert_eq!(rows.len(), 48, "6 viewports x 2 overlays x 4 corners");
        rows
    }

    #[test]
    fn overlay_geometry_matches_the_pinned_layout_table() {
        let rows = layout_rows();
        let mut viewports = Vec::new();
        for row in &rows {
            if !viewports.contains(&row.viewport) {
                viewports.push(row.viewport);
            }
        }
        assert_eq!(
            viewports,
            [
                (320, 240),
                (854, 480),
                (1280, 720),
                (1281, 721),
                (1920, 1080),
                (2560, 1440)
            ]
        );
        for viewport in viewports {
            let (viewport_width, viewport_height) = viewport;
            let scales: BTreeSet<u32> = rows
                .iter()
                .filter(|row| row.viewport == viewport)
                .map(|row| row.scale)
                .collect();
            assert_eq!(scales.len(), 1, "one scale per viewport");
            let scale = *scales.iter().next().unwrap();
            let width = viewport_width.div_ceil(scale) as f32;
            let height = viewport_height.div_ceil(scale) as f32;
            for overlay in ["pumpkin_blur", "vignette"] {
                let vertices = match overlay {
                    "pumpkin_blur" => pumpkin_blur_vertices(width, height),
                    "vignette" => Vignette::new().vertices(width, height),
                    other => panic!("unknown overlay {other:?}"),
                };
                let corners = quad_corners(&vertices);
                for (corner, &(position, uv)) in corners.iter().enumerate() {
                    let row = rows
                        .iter()
                        .find(|row| {
                            row.viewport == viewport
                                && row.overlay == overlay
                                && row.corner == corner
                        })
                        .expect("pinned corner row");
                    assert_eq!(
                        position, row.logical,
                        "{viewport:?} {overlay} corner {corner} position"
                    );
                    assert_eq!(uv, row.uv, "{viewport:?} {overlay} corner {corner} uv");
                }
            }
        }
    }

    #[test]
    fn zero_viewport_is_accepted_and_finite() {
        for vertices in [
            Vignette::new().vertices(0.0, 0.0),
            pumpkin_blur_vertices(0.0, 0.0),
        ] {
            for vertex in vertices {
                assert!(
                    vertex
                        .position
                        .iter()
                        .chain(&vertex.uv)
                        .chain(&vertex.tint)
                        .all(|component| component.is_finite())
                );
                assert_eq!(vertex.position, [0.0, 0.0]);
            }
            assert_eq!(
                quad_corners(&vertices).map(|corner| corner.1),
                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]
            );
        }
    }

    #[test]
    fn tint_follows_the_vignette_level() {
        let mut vignette = Vignette::new();
        assert_eq!(vignette.tint(), [0.0; 3]);
        vignette.tick(0.0);
        assert_eq!(vignette.level().to_bits(), 0x3c23_d70a);
        assert_eq!(vignette.tint(), [vignette.level(); 3]);
        assert!(
            vignette
                .vertices(320.0, 240.0)
                .iter()
                .all(|vertex| vertex.tint == vignette.tint())
        );
        assert!(
            pumpkin_blur_vertices(320.0, 240.0)
                .iter()
                .all(|vertex| vertex.tint == [1.0; 3])
        );
    }

    #[test]
    fn pumpkin_blur_gate_truth_table() {
        // hide GUI wins over a pumpkin helmet
        assert!(!pumpkin_blur_visible(true, Some(86), 86));
        // no helmet
        assert!(!pumpkin_blur_visible(false, None, 86));
        // pumpkin helmet
        assert!(pumpkin_blur_visible(false, Some(86), 86));
        // another helmet item
        assert!(!pumpkin_blur_visible(false, Some(298), 86));
        // the compared id is the parameter, not a hard-coded 86
        assert!(!pumpkin_blur_visible(false, Some(86), 87));
        assert!(pumpkin_blur_visible(false, Some(87), 87));
    }
}

/// PRESENT-006-A01: raw-bit comparison with the bytecode-derived C01 tables.
#[cfg(test)]
mod p4d_tests {
    use std::collections::BTreeSet;
    use std::mem::{align_of, offset_of, size_of};

    use super::*;

    const PORTAL: &str = include_str!("../../../tests/fixtures/hud_p4d/portal.tsv");
    const DAMAGE: &str = include_str!("../../../tests/fixtures/hud_p4d/damage.tsv");
    const ITEM_NAME: &str = include_str!("../../../tests/fixtures/hud_p4d/item_name.tsv");

    /// Strict data rows: the first line must carry `magic`, every other
    /// comment starts with `#`, no blank rows, tab separated fields.
    fn rows<'a>(text: &'a str, magic: &str) -> Vec<Vec<&'a str>> {
        let mut lines = text.lines();
        let header = lines.next().expect("fixture header");
        assert!(header.starts_with(magic), "magic {magic:?} in {header:?}");
        let mut rows = Vec::new();
        for line in lines {
            if line.starts_with('#') {
                continue;
            }
            assert!(!line.is_empty(), "no blank rows");
            rows.push(line.split('\t').collect());
        }
        rows
    }

    fn hex32(field: &str) -> u32 {
        assert_eq!(field.len(), 8, "8 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "lowercase hex in {field:?}"
        );
        u32::from_str_radix(field, 16).expect("hex bits")
    }

    fn hex64(field: &str) -> u64 {
        assert_eq!(field.len(), 16, "16 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "lowercase hex in {field:?}"
        );
        u64::from_str_radix(field, 16).expect("hex bits")
    }

    fn canonical_i32(field: &str) -> i32 {
        let value: i32 = field.parse().expect("i32 field");
        assert_eq!(value.to_string(), field, "canonical integer {field:?}");
        value
    }

    #[test]
    fn portal_table_matches_raw_bits() {
        let rows = rows(PORTAL, "#HUD_P4D_PORTAL 1 ");
        assert_eq!(rows.len(), 6);
        let mut seen = BTreeSet::new();
        for row in rows {
            assert_eq!(row.len(), 4, "portal row {row:?}");
            let f: f32 = row[0].parse().expect("canonical f text");
            let f_bits = hex32(row[1]);
            assert_eq!(f.to_bits(), f_bits, "f text and bits differ for {f:?}");
            assert!(seen.insert(f_bits), "duplicate f row");
            assert_eq!(
                portal_alpha(f).to_bits(),
                hex32(row[2]),
                "alpha differs for f={f:?}"
            );
            if f > 0.0 && f <= 1.0 {
                // The native timer is clamped to [0, 1]; 2.0 only probes the
                // untransformed branch of the formula.
                let vertices = PortalOverlay::from_times(f, f)
                    .unwrap()
                    .vertices(320.0, 240.0, 0, 0.0)
                    .unwrap()
                    .expect("f > 0 draws");
                assert!(
                    vertices
                        .iter()
                        .all(|vertex| vertex.color[3].to_bits() == hex32(row[2])),
                    "uploaded alpha differs for f={f:?}"
                );
            }
            assert_eq!(PORTAL_QUAD_Z.to_bits(), hex64(row[3]), "z bits");
        }
    }

    #[test]
    fn damage_table_matches_raw_bits() {
        let rows = rows(DAMAGE, "#HUD_P4D_DAMAGE 1 ");
        assert_eq!(rows.len(), (SLEEP_TIMER_MAX + 1) as usize);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), 4, "damage row {row:?}");
            let timer = canonical_i32(row[0]);
            assert_eq!(timer, index as i32, "timers are consecutive from 0");
            let tint = sleep_tint(timer).expect("reachable timer");
            assert_eq!(tint.timer(), timer);
            assert_eq!(tint.visible(), timer > 0, "native gate dc.P() > 0");
            assert_eq!(
                tint.factor().to_bits(),
                hex32(row[1]),
                "factor bits at {timer}"
            );
            assert_eq!(tint.alpha(), canonical_i32(row[2]), "alpha at {timer}");
            assert_eq!(tint.color(), hex32(row[3]), "color bits at {timer}");
            let color = hex32(row[3]);
            let channel = |shift: u32| ((color >> shift) & 255) as f32 / 255.0;
            assert_eq!(
                tint.vertices(320.0, 240.0).unwrap()[0].color,
                [channel(16), channel(8), channel(0), channel(24)],
                "ub.a channel split at {timer}"
            );
        }
    }

    #[test]
    fn item_name_table_matches_raw_bits() {
        let rows = rows(ITEM_NAME, "#HUD_P4D_ITEM_NAME 1 ");
        assert_eq!(rows.len(), 5);
        for row in rows {
            assert_eq!(row.len(), 9, "item-name row {row:?}");
            let time = canonical_i32(row[0]);
            assert_eq!(hex32(row[1]), 0.0f32.to_bits(), "partial is pinned 0");
            let popup = item_name_popup(time, 0.0, 320, 240, 0).expect("pinned geometry");
            assert_eq!(popup.anim().to_bits(), hex32(row[2]), "anim bits at {time}");
            assert_eq!(
                u32::from(popup.pushed()),
                canonical_i32(row[3]) as u32,
                "pushed flag at {time}"
            );
            let scale = &row[4..7];
            if popup.pushed() {
                assert_eq!(popup.factor().unwrap().to_bits(), hex32(scale[0]));
                assert_eq!(popup.scale_x().unwrap().to_bits(), hex32(scale[1]));
                assert_eq!(popup.scale_y().unwrap().to_bits(), hex32(scale[2]));
            } else {
                assert_eq!(*scale, ["-", "-", "-"], "no scale when not pushed");
            }
            let anchor = popup.anchor();
            assert_eq!(anchor[0].to_bits(), hex32(row[7]), "anchor x");
            assert_eq!(anchor[1].to_bits(), hex32(row[8]), "anchor y");
            let clip = popup.clip_anchor(1, 320, 240);
            assert_eq!(
                clip[0].to_bits(),
                (anchor[0] / 320.0 * 2.0 - 1.0).to_bits(),
                "clip anchor x"
            );
            assert_eq!(
                clip[1].to_bits(),
                (1.0 - anchor[1] / 240.0 * 2.0).to_bits(),
                "clip anchor y"
            );
        }
    }

    #[test]
    fn every_pinned_alpha_is_load_bearing() {
        for row in rows(PORTAL, "#HUD_P4D_PORTAL 1 ") {
            let f: f32 = row[0].parse().unwrap();
            let pinned = hex32(row[2]);
            assert_ne!(
                portal_alpha(f).to_bits() ^ 1,
                pinned,
                "bit flip must differ"
            );
        }
        for row in rows(DAMAGE, "#HUD_P4D_DAMAGE 1 ") {
            let tint = sleep_tint(canonical_i32(row[0])).unwrap();
            assert_ne!(tint.alpha() ^ 1, canonical_i32(row[2]));
            assert_ne!(tint.color() ^ 1, hex32(row[3]));
        }
        for row in rows(ITEM_NAME, "#HUD_P4D_ITEM_NAME 1 ") {
            let popup = item_name_popup(canonical_i32(row[0]), 0.0, 320, 240, 0).unwrap();
            assert_ne!(popup.anim().to_bits() ^ 1, hex32(row[2]));
            if popup.pushed() {
                assert_ne!(popup.scale_x().unwrap().to_bits() ^ 1, hex32(row[5]));
            }
        }
    }

    #[test]
    fn portal_state_rejects_invalid_times_atomically() {
        let mut overlay = PortalOverlay::from_times(0.25, 0.5).unwrap();
        let before = overlay;
        for (previous, current) in [
            (f32::NAN, 0.5),
            (0.5, f32::INFINITY),
            (-0.1, 0.5),
            (0.5, 1.1),
        ] {
            assert!(overlay.set_times(previous, current).is_err());
            assert_eq!(overlay, before, "rejected input must not change state");
        }
        overlay.set_times(0.75, 1.0).unwrap();
        assert_eq!(overlay.previous().to_bits(), 0.75f32.to_bits());
        assert_eq!(overlay.current().to_bits(), 1.0f32.to_bits());
        assert_eq!(
            PortalOverlay::from_times(f32::NAN, 0.0),
            Err(HudOverlayError::NonFinite {
                field: "portal previous time"
            })
        );
    }

    #[test]
    fn portal_time_tick_matches_the_native_order() {
        let mut overlay = PortalOverlay::new();
        for tick in 1..=81 {
            overlay.tick(true);
            if tick == 1 {
                assert_eq!(overlay.current().to_bits(), 0.0125f32.to_bits());
                assert_eq!(overlay.previous().to_bits(), 0.0f32.to_bits());
            }
        }
        // f32 accumulation reaches the 1.0 cap on the 81st contacting tick,
        // the same crossing pinned by `portal_runtime`.
        assert_eq!(overlay.current().to_bits(), 1.0f32.to_bits());
        overlay.tick(true);
        assert_eq!(overlay.current().to_bits(), 1.0f32.to_bits());
        for _ in 0..20 {
            overlay.tick(false);
        }
        assert_eq!(overlay.current().to_bits(), 0.0f32.to_bits());
        for _ in 0..5 {
            overlay.tick(false);
        }
        assert_eq!(overlay.current().to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn portal_interpolation_uses_the_f32_call_site_order() {
        let overlay = PortalOverlay::from_times(0.5, 1.0).unwrap();
        assert_eq!(overlay.interpolated_time(0.0).unwrap(), 0.5);
        assert_eq!(overlay.interpolated_time(1.0).unwrap(), 1.0);
        let expected = 0.5f32 + (1.0f32 - 0.5) * 0.25;
        assert_eq!(
            overlay.interpolated_time(0.25).unwrap().to_bits(),
            expected.to_bits()
        );
        assert!(overlay.interpolated_time(f32::NAN).is_err());
        assert!(overlay.interpolated_time(1.5).is_err());
    }

    #[test]
    fn portal_alpha_is_a_bounded_monotone_fade() {
        let mut previous = portal_alpha(0.0);
        assert_eq!(previous.to_bits(), 0.2f32.to_bits());
        for step in 1..=1000 {
            let f = step as f32 / 1000.0;
            let alpha = portal_alpha(f);
            assert!((0.0..=1.0).contains(&alpha), "alpha stays a fraction");
            assert!(alpha >= previous, "the fade never rises above native");
            previous = alpha;
        }
        assert_eq!(portal_alpha(1.0).to_bits(), 1.0f32.to_bits());
    }

    #[test]
    fn portal_zero_time_closes_the_gate_but_alpha_stays_pinned() {
        let overlay = PortalOverlay::new();
        assert_eq!(overlay.alpha(0.0).unwrap(), None);
        // f = 0 is below 1, so the transform still runs: 0^4*0.8+0.2 = 0.2.
        assert_eq!(portal_alpha(0.0).to_bits(), 0.2f32.to_bits());
        // NaN is not < 1 (fcmpg): the transform is skipped.
        assert!(portal_alpha(f32::NAN).is_nan());
    }

    #[test]
    fn portal_uv_uses_the_terrain_tile_grid() {
        let uv = TerrainUv::from_tile(14).unwrap();
        assert_eq!(uv.u0, 14.0f32 / 16.0);
        assert_eq!(uv.v0, 0.0);
        assert_eq!(uv.u1, 15.0f32 / 16.0);
        assert_eq!(uv.v1, 1.0f32 / 16.0);
        let row = TerrainUv::from_tile(16).unwrap();
        assert_eq!(
            (row.u0, row.v0, row.u1, row.v1),
            (0.0, 1.0f32 / 16.0, 1.0f32 / 16.0, 2.0f32 / 16.0)
        );
        let last = TerrainUv::from_tile(255).unwrap();
        assert_eq!(
            (last.u0, last.v0, last.u1, last.v1),
            (15.0 / 16.0, 15.0 / 16.0, 1.0, 1.0)
        );
    }

    #[test]
    fn portal_tile_outside_the_atlas_is_rejected() {
        for tile in [-1, 256, i32::MIN, i32::MAX] {
            assert_eq!(
                TerrainUv::from_tile(tile),
                Err(HudOverlayError::OutOfRange {
                    field: "terrain tile"
                })
            );
        }
    }

    #[test]
    fn portal_vertices_keep_native_corner_and_uv_order() {
        let overlay = PortalOverlay::from_times(1.0, 1.0).unwrap();
        let vertices = overlay
            .vertices(320.0, 240.0, 14, 0.0)
            .unwrap()
            .expect("f > 0");
        assert_eq!(vertices[0].position, [0.0, 240.0]);
        assert_eq!(vertices[0].uv, [14.0f32 / 16.0, 1.0f32 / 16.0]);
        assert_eq!(vertices[1].position, [320.0, 240.0]);
        assert_eq!(vertices[1].uv, [15.0f32 / 16.0, 1.0f32 / 16.0]);
        assert_eq!(vertices[2].position, [320.0, 0.0]);
        assert_eq!(vertices[2].uv, [15.0f32 / 16.0, 0.0]);
        assert_eq!(vertices[5].position, [0.0, 0.0]);
        assert_eq!(vertices[5].uv, [14.0f32 / 16.0, 0.0]);
        assert_eq!(vertices[3], vertices[0], "shared first triangle corner");
        assert_eq!(vertices[4], vertices[2], "shared last triangle corner");
        assert_eq!(vertices[0].color, [1.0, 1.0, 1.0, 1.0]);
        assert!(overlay.vertices(0.0, 0.0, 0, 0.0).unwrap().is_some());
        assert_eq!(
            overlay.vertices(f32::NAN, 1.0, 0, 0.0),
            Err(HudOverlayError::NonFinite {
                field: "overlay width"
            })
        );
        assert!(overlay.vertices(1.0, 1.0, -1, 0.0).is_err());
    }

    #[test]
    fn sleep_tint_rejects_unreachable_timers() {
        assert_eq!(
            sleep_tint(-1),
            Err(HudOverlayError::Negative {
                field: "sleep timer"
            })
        );
        assert_eq!(
            sleep_tint(SLEEP_TIMER_MAX + 1),
            Err(HudOverlayError::OutOfRange {
                field: "sleep timer"
            })
        );
        assert!(!sleep_tint(0).unwrap().visible());
        assert!(sleep_tint(1).unwrap().visible());
        // The gate is the timer; 110 draws a fully transparent rect.
        assert!(sleep_tint(SLEEP_TIMER_MAX).unwrap().visible());
        assert_eq!(sleep_tint(SLEEP_TIMER_MAX).unwrap().alpha(), 0);
    }

    #[test]
    fn sleep_tint_color_channels_match_the_native_argb_split() {
        let tint = sleep_tint(100).unwrap();
        assert_eq!(tint.factor().to_bits(), 1.0f32.to_bits());
        assert_eq!(tint.alpha(), 220);
        assert_eq!(tint.color(), 0xdc10_1020);
        assert_eq!(
            tint.color_rgba(),
            [
                16.0f32 / 255.0,
                16.0f32 / 255.0,
                32.0f32 / 255.0,
                220.0f32 / 255.0
            ]
        );
        let vertices = tint.vertices(320.0, 240.0).unwrap();
        assert_eq!(vertices[0].position, [0.0, 240.0]);
        assert_eq!(vertices[0].uv, [0.0, 0.0]);
        assert_eq!(vertices[0].color, tint.color_rgba());
        assert_eq!(vertices[3], vertices[0]);
        assert_eq!(vertices[4], vertices[2]);
        assert!(tint.vertices(f32::INFINITY, 1.0).is_err());
    }

    #[test]
    fn item_anchor_moves_twenty_pixels_per_slot() {
        for slot in 0..9 {
            let anchor = item_name_anchor(320, 240, slot).unwrap();
            assert_eq!(anchor, [(80 + 20 * slot) as f32, 233.0]);
        }
        assert_eq!(
            item_name_anchor(320, 240, -1),
            Err(HudOverlayError::SlotOutOfRange { slot: -1 })
        );
        assert_eq!(
            item_name_anchor(320, 240, 9),
            Err(HudOverlayError::SlotOutOfRange { slot: 9 })
        );
    }

    #[test]
    fn item_popup_rejects_invalid_inputs() {
        for time in [-1, ITEM_POPUP_MAX + 1] {
            assert_eq!(
                item_name_popup(time, 0.0, 320, 240, 0),
                Err(HudOverlayError::OutOfRange {
                    field: "item popup time"
                })
            );
        }
        for partial in [f32::NAN, f32::INFINITY, -0.5, 1.5] {
            assert!(item_name_popup(0, partial, 320, 240, 0).is_err());
        }
    }

    #[test]
    fn item_popup_transform_is_identity_without_animation() {
        let popup = item_name_popup(0, 0.0, 320, 240, 0).unwrap();
        assert!(!popup.pushed());
        assert_eq!(popup.factor(), None);
        assert_eq!(popup.transform([72.0, 221.0]), [72.0, 221.0]);
        assert_eq!(
            popup.icon_rect([72.0, 221.0, 16.0, 16.0]),
            [72.0, 221.0, 16.0, 16.0]
        );
    }

    #[test]
    fn item_popup_scales_around_the_anchor() {
        let popup = item_name_popup(ITEM_POPUP_MAX, 0.0, 320, 240, 0).unwrap();
        assert!(popup.pushed());
        assert_eq!(popup.transform(popup.anchor()), popup.anchor());
        let corner = [72.0, 221.0];
        let expected = [
            80.0f32 + (corner[0] - 80.0) * popup.scale_x().unwrap(),
            233.0f32 + (corner[1] - 233.0) * popup.scale_y().unwrap(),
        ];
        assert_eq!(popup.transform(corner), expected);
        let rect = popup.icon_rect([72.0, 221.0, 16.0, 16.0]);
        assert_eq!(rect[0], expected[0]);
        assert_eq!(rect[1], expected[1]);
        assert!(rect[2] < 16.0 && rect[3] > 16.0);
    }

    #[test]
    fn hotbar_popup_restarts_on_switch_and_decays_one_per_tick() {
        let mut popup = HotbarPopup::new();
        assert_eq!(popup.tick(0), 0, "no switch and no animation");
        assert_eq!(popup.tick(3), ITEM_POPUP_MAX);
        assert_eq!(popup.tick(3), ITEM_POPUP_MAX - 1);
        for _ in 0..(ITEM_POPUP_MAX - 1) {
            popup.tick(3);
        }
        assert_eq!(popup.time(), 0);
        assert_eq!(popup.tick(3), 0);
        assert_eq!(popup.tick(4), ITEM_POPUP_MAX);
        assert_eq!(popup.slot(), 4);
        // Out-of-range slots clamp like the nine-slot hotbar.
        assert_eq!(popup.tick(200), ITEM_POPUP_MAX);
        assert_eq!(popup.slot(), 8);
    }

    #[test]
    fn p4d_vertex_is_a_32_byte_rgba_layout() {
        assert_eq!(size_of::<P4dVertex>(), 32);
        assert_eq!(align_of::<P4dVertex>(), 4);
        assert_eq!(offset_of!(P4dVertex, position), 0);
        assert_eq!(offset_of!(P4dVertex, uv), 8);
        assert_eq!(offset_of!(P4dVertex, color), 16);
        let vertex = P4dVertex {
            position: [1.0, 2.0],
            uv: [3.0, 4.0],
            color: [5.0, 6.0, 7.0, 8.0],
        };
        let bytes = bytemuck::bytes_of(&vertex);
        assert_eq!(bytes.len(), size_of::<P4dVertex>());
        assert_eq!(bytemuck::from_bytes::<P4dVertex>(bytes), &vertex);
    }

    fn portal_quad(alpha: f32) -> [P4dVertex; 6] {
        p4d_quad(320.0, 240.0, [[0.0; 2]; 4], [1.0, 1.0, 1.0, alpha])
    }

    #[test]
    fn p4d_frame_records_ranges_in_native_draw_order() {
        let mut frame = P4dFrame::new();
        frame
            .push_portal(Some(portal_quad(1.0)), 320.0, 240.0)
            .unwrap();
        frame
            .push_popup_terrain([P4dVertex {
                position: [0.0; 2],
                uv: [0.0; 2],
                color: [1.0; 4],
            }])
            .unwrap();
        frame
            .push_popup_items([P4dVertex {
                position: [0.0; 2],
                uv: [0.0; 2],
                color: [1.0; 4],
            }])
            .unwrap();
        frame
            .push_sleep(&sleep_tint(100).unwrap(), 320.0, 240.0)
            .unwrap();
        let portal = frame.portal().expect("portal");
        let terrain = frame.popup_terrain().expect("popup terrain");
        let items = frame.popup_items().expect("popup items");
        let sleep = frame.sleep().expect("sleep");
        assert_eq!(portal, 0..6);
        assert_eq!(terrain, 6..7);
        assert_eq!(items, 7..8);
        assert_eq!(sleep, 8..14);
        // Native call order: portal (200) < popup (1015) < sleep tint (1120).
        assert!(portal.end <= terrain.start);
        assert!(terrain.end <= items.start);
        assert!(items.end <= sleep.start);
        assert_eq!(frame.vertices().len(), 14);
        assert_eq!(frame.upload().len(), 14 * P4D_VERTEX_BYTES);
        assert_eq!(
            bytemuck::from_bytes::<P4dVertex>(&frame.upload()[..P4D_VERTEX_BYTES]),
            &frame.vertices()[0]
        );
    }

    #[test]
    fn p4d_frame_portal_keeps_the_pinned_alpha_bits() {
        let overlay = PortalOverlay::from_times(0.5, 1.0).unwrap();
        let f = overlay.interpolated_time(0.5).unwrap();
        assert_eq!(f.to_bits(), 0.75f32.to_bits());
        let vertices = overlay
            .vertices(320.0, 240.0, 0, 0.5)
            .unwrap()
            .expect("f > 0");
        let mut frame = P4dFrame::new();
        frame.push_portal(Some(vertices), 320.0, 240.0).unwrap();
        // 0.75 -> f*f, f*f, *0.8f, +0.2f = 0.453125 = 0x3ee80000 (portal.tsv).
        let alpha = 0.453_125f32;
        assert_eq!(alpha.to_bits(), 0x3ee8_0000);
        for vertex in frame.vertices() {
            assert_eq!(vertex.color[0].to_bits(), 1.0f32.to_bits());
            assert_eq!(vertex.color[1].to_bits(), 1.0f32.to_bits());
            assert_eq!(vertex.color[2].to_bits(), 1.0f32.to_bits());
            assert_eq!(vertex.color[3].to_bits(), alpha.to_bits());
        }
    }

    #[test]
    fn p4d_frame_clips_logical_vertices_like_the_hud_quad() {
        let tint = sleep_tint(100).unwrap();
        let mut frame = P4dFrame::new();
        frame.push_sleep(&tint, 320.0, 240.0).unwrap();
        let vertices = frame.vertices();
        assert_eq!(vertices[0].position, [-1.0, -1.0]);
        assert_eq!(vertices[1].position, [1.0, -1.0]);
        assert_eq!(vertices[2].position, [1.0, 1.0]);
        assert_eq!(vertices[5].position, [-1.0, 1.0]);
        // The tint colour is untouched by the position transform.
        assert_eq!(vertices[0].color, tint.color_rgba());
        // A zero viewport is floored at one, so every position stays finite.
        let mut degenerate = P4dFrame::new();
        degenerate.push_sleep(&tint, 0.0, 0.0).unwrap();
        assert!(
            degenerate
                .vertices()
                .iter()
                .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
        );
    }

    #[test]
    fn p4d_frame_closed_sleep_gate_appends_nothing() {
        let mut frame = P4dFrame::new();
        frame
            .push_sleep(&sleep_tint(0).unwrap(), 320.0, 240.0)
            .unwrap();
        assert!(frame.vertices().is_empty());
        assert_eq!(frame.sleep(), None);
        frame.push_portal(None, 320.0, 240.0).unwrap();
        assert!(frame.vertices().is_empty());
        assert_eq!(frame.portal(), None);
    }

    #[test]
    fn p4d_frame_overflow_is_rejected_atomically() {
        let mut frame = P4dFrame::new();
        frame
            .push_sleep(&sleep_tint(100).unwrap(), 320.0, 240.0)
            .unwrap();
        let before = frame.clone();
        let sample = P4dVertex {
            position: [0.0; 2],
            uv: [0.0; 2],
            color: [1.0; 4],
        };
        let oversized = std::iter::repeat_n(sample, P4D_VERTEX_CAPACITY - 6 + 1);
        assert_eq!(
            frame.push_popup_terrain(oversized),
            Err(HudOverlayError::CapacityExceeded {
                vertices: P4D_VERTEX_CAPACITY + 1
            })
        );
        assert_eq!(frame, before);
        // Exactly the remaining capacity is accepted.
        let fits = std::iter::repeat_n(sample, P4D_VERTEX_CAPACITY - 6);
        frame.push_popup_terrain(fits).unwrap();
        assert_eq!(frame.vertices().len(), P4D_VERTEX_CAPACITY);
    }

    #[test]
    fn popup_clip_anchor_maps_the_pinned_logical_anchor() {
        let popup = item_name_popup(ITEM_POPUP_MAX, 0.0, 320, 240, 0).unwrap();
        let anchor = popup.anchor();
        assert_eq!(anchor, [80.0, 233.0]);
        let clip = popup.clip_anchor(1, 320, 240);
        assert_eq!(clip[0].to_bits(), (-0.5f32).to_bits());
        assert_eq!(clip[1].to_bits(), (1.0f32 - 233.0 / 240.0 * 2.0).to_bits());
        // The anchor itself is the fixed point of the scale.
        assert_eq!(popup.transform_clip(clip, clip), clip);
        // GUI scale multiplies the logical anchor before the clip mapping.
        let scaled = popup.clip_anchor(2, 854, 480);
        assert_eq!(
            scaled[0].to_bits(),
            (80.0f32 * 2.0 / 854.0 * 2.0 - 1.0).to_bits()
        );
        assert_eq!(
            scaled[1].to_bits(),
            (1.0f32 - 233.0 * 2.0 / 480.0 * 2.0).to_bits()
        );
        let point = [0.25, -0.5];
        assert_eq!(
            popup.transform_clip(point, clip),
            [
                clip[0] + (point[0] - clip[0]) * popup.scale_x().unwrap(),
                clip[1] + (point[1] - clip[1]) * popup.scale_y().unwrap(),
            ]
        );
    }

    #[test]
    fn saved_sleep_timer_reads_only_the_reachable_short() {
        let player = |tag: beta_core::nbt::Tag| {
            Some(beta_core::nbt::Tag::Compound(vec![(
                "SleepTimer".to_owned(),
                tag,
            )]))
        };
        assert_eq!(saved_sleep_timer(None), None);
        assert_eq!(
            saved_sleep_timer(Some(&beta_core::nbt::Tag::String("bad".to_owned()))),
            None
        );
        assert_eq!(
            saved_sleep_timer(player(beta_core::nbt::Tag::Short(42)).as_ref()),
            Some(42)
        );
        assert_eq!(
            saved_sleep_timer(player(beta_core::nbt::Tag::Short(110)).as_ref()),
            Some(110)
        );
        for rejected in [
            beta_core::nbt::Tag::Short(-1),
            beta_core::nbt::Tag::Short(111),
            beta_core::nbt::Tag::Int(42),
        ] {
            assert_eq!(saved_sleep_timer(player(rejected).as_ref()), None);
        }
    }

    #[test]
    fn hotbar_popup_primes_the_saved_slot_without_animating() {
        let mut popup = HotbarPopup::new();
        assert_eq!(popup.tick(5), 0, "the load slot is adopted silently");
        assert_eq!(popup.slot(), 5);
        assert_eq!(popup.tick(5), 0);
        assert_eq!(popup.tick(2), ITEM_POPUP_MAX);
        assert_eq!(popup.tick(2), ITEM_POPUP_MAX - 1);
    }
}
