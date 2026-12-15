//! Vertex format and quad/button drawing primitives.

use super::assets::{GUI_ORIGIN, SHEET_SIZE, WHITE_PIXEL};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

pub(super) fn inside(point: (f32, f32), x: f32, y: f32, width: f32, height: f32) -> bool {
    (x..x + width).contains(&point.0) && (y..y + height).contains(&point.1)
}

pub(super) fn solid_quad(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    rect: [f32; 4],
    color: [f32; 4],
) {
    quad(
        out,
        size,
        scale,
        rect,
        [WHITE_PIXEL.0 as f32, WHITE_PIXEL.1 as f32, 1.0, 1.0],
        color,
    );
}

pub(super) fn draw_button(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    rect: [f32; 4],
    state: u32,
) {
    // Native `ke.a`: the texture is split with Java int division.
    let half = (rect[2] as i32 / 2) as f32;
    let v = 46.0 + state as f32 * 20.0;
    quad(
        out,
        size,
        scale,
        [rect[0], rect[1], half, rect[3]],
        [GUI_ORIGIN.0 as f32, GUI_ORIGIN.1 as f32 + v, half, 20.0],
        [1.0; 4],
    );
    quad(
        out,
        size,
        scale,
        [rect[0] + half, rect[1], half, rect[3]],
        [
            GUI_ORIGIN.0 as f32 + 200.0 - half,
            GUI_ORIGIN.1 as f32 + v,
            half,
            20.0,
        ],
        [1.0; 4],
    );
}

pub(super) fn quad(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
) {
    quad_gradient(out, size, scale, rect, uv, color, color);
}

/// Quad with independent top and bottom vertex colors, used by the native
/// alpha-gradient fades.
pub(super) fn quad_gradient(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    rect: [f32; 4],
    uv: [f32; 4],
    top_color: [f32; 4],
    bottom_color: [f32; 4],
) {
    let [x, y, width, height] = rect;
    if width <= 0.0 || height <= 0.0 || size.0 == 0 || size.1 == 0 {
        return;
    }
    // Do not clamp positions to NDC [-1, 1]: the GPU clips exactly like
    // native GL, while clamping a vertex that lies past the edge (the last
    // partial dirt tile at 427x240/GUI3, whose right edge is logical 427*3
    // on a 1280-wide surface, or the copyright's final '.' glyph quad,
    // which extends past the text end) compresses the UV gradient across
    // the whole quad and shifts/skips texels at the right edge.
    let x0 = 2.0 * x * scale / size.0 as f32 - 1.0;
    let x1 = 2.0 * (x + width) * scale / size.0 as f32 - 1.0;
    let y0 = 1.0 - 2.0 * y * scale / size.1 as f32;
    let y1 = 1.0 - 2.0 * (y + height) * scale / size.1 as f32;
    let [u, v, uw, vh] = uv;
    let uv0 = [u / SHEET_SIZE as f32, v / SHEET_SIZE as f32];
    let uv1 = [(u + uw) / SHEET_SIZE as f32, (v + vh) / SHEET_SIZE as f32];
    let a = Vertex {
        position: [x0, y0],
        uv: uv0,
        color: top_color,
    };
    let b = Vertex {
        position: [x1, y0],
        uv: [uv1[0], uv0[1]],
        color: top_color,
    };
    let c = Vertex {
        position: [x1, y1],
        uv: uv1,
        color: bottom_color,
    };
    let d = Vertex {
        position: [x0, y1],
        uv: [uv0[0], uv1[1]],
        color: bottom_color,
    };
    out.extend_from_slice(&[a, b, c, a, c, d]);
}
