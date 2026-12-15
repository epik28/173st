//! Font metrics and text drawing.

use super::assets::{FONT_ORIGIN, MenuAssets};
use super::layout::Layout;
use super::primitives::{Vertex, quad};

pub(super) const FONT_GLYPH_DRAW_WIDTH: f32 = 7.99;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_centered_text(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    center_x: f32,
    y: f32,
    text: &str,
    color: [f32; 4],
    shadow: bool,
) {
    // Beta's `Gui.drawCenteredString` subtracts integer `stringWidth / 2`.
    // Flooring the floating-point half-width moves odd-width labels one pixel
    // left of the native position.
    let x = center_x - (text_width(assets, text) / 2) as f32;
    if shadow {
        draw_shadowed_text_at(out, size, layout, assets, x, y, text, color);
    } else {
        draw_text(out, size, layout, assets, x, y, text, color);
    }
}

/// Native `sj` shadow: `(color & 0xFCFCFC) >> 2` with the alpha preserved.
pub(super) fn shadow_color(color: [f32; 4]) -> [f32; 4] {
    let channel = |component: f32| {
        let byte = (component * 255.0).round() as u8;
        f32::from((byte & 0xfc) >> 2) / 255.0
    };
    [
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        color[3],
    ]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_shadowed_text_at(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    x: f32,
    y: f32,
    text: &str,
    color: [f32; 4],
) {
    draw_text(
        out,
        size,
        layout,
        assets,
        x + 1.0,
        y + 1.0,
        text,
        shadow_color(color),
    );
    draw_text(out, size, layout, assets, x, y, text, color);
}

pub(super) fn text_width(assets: &MenuAssets, text: &str) -> u32 {
    let mut width = 0_u32;
    let mut skip = false;
    for character in text.chars() {
        if skip {
            skip = false;
            continue;
        }
        if character == '\u{a7}' {
            skip = true;
            continue;
        }
        let Some(byte) = char_to_font_byte(character) else {
            continue;
        };
        width += u32::from(assets.glyphs[byte as usize].width);
    }
    width
}

pub(super) fn char_to_font_byte(character: char) -> Option<u8> {
    let value = u32::from(character);
    (value < 256).then_some(value as u8)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_text(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    mut x: f32,
    y: f32,
    text: &str,
    color: [f32; 4],
) {
    let mut skip = false;
    for character in text.chars() {
        if skip {
            skip = false;
            continue;
        }
        if character == '\u{a7}' {
            skip = true;
            continue;
        }
        let Some(byte) = char_to_font_byte(character) else {
            continue;
        };
        let glyph = assets.glyphs[byte as usize];
        let width = f32::from(glyph.width);
        let uv_x = FONT_ORIGIN.0 as f32 + f32::from(byte % 16) * 8.0;
        let uv_y = FONT_ORIGIN.1 as f32 + f32::from(byte / 16) * 8.0;
        // Native sj display lists draw a 7.99×7.99 quad for every codepoint;
        // the independently scanned glyph metric controls only the next x.
        quad(
            out,
            size,
            layout.scale as f32,
            [x, y, FONT_GLYPH_DRAW_WIDTH, FONT_GLYPH_DRAW_WIDTH],
            [uv_x, uv_y, FONT_GLYPH_DRAW_WIDTH, FONT_GLYPH_DRAW_WIDTH],
            color,
        );
        x += width;
    }
}
