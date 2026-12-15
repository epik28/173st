//! Beta 1.7.3 full-screen HUD overlays: vignette state and overlay geometry.
//!
//! This mirrors the two full-screen overlays drawn by `uq.a(FZII)V` in the
//! pinned client JAR:
//!
//! * the vignette (`uq.a(FII)V`): a `/misc/vignette.png` quad, blend
//!   `(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)`, vertex color `(c, c, c)`, where
//!   `c = uq.c` is updated once per rendered frame toward `1 - brightness`;
//! * the pumpkin blur (`uq.a(II)V`): a `/misc/pumpkinblur.png` quad with
//!   normal alpha blending and white vertex color, gated by the helmet slot.
//!
//! Geometry is in logical GUI coordinates, the native `Tessellator` input:
//! corners `(0,h) (w,h) (w,0) (0,0)` with UVs `(0,1) (1,1) (1,0) (0,0)`,
//! expanded to triangles `(0,1,2)` and `(0,2,3)`. The pinned layout table
//! (`tests/fixtures/hud_overlay/layout.tsv`) is the source of truth for this
//! corner order. The caller applies the GUI scale and the logical-to-clip
//! transform; this module never samples or uploads a texture.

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
