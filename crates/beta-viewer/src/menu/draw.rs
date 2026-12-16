//! Menu page drawing: buttons, text, splash and world list.

use crate::create_world_screen;
use beta_viewer::{
    controls_screen, options_screen,
    settings::{GameSettings, KeyBinding},
    video_settings_screen,
};

use super::assets::{BACKGROUND_ORIGIN, FONT_ORIGIN, GUI_ORIGIN, MenuAssets, WHITE_PIXEL};
use super::format::world_summary;
use super::layout::{Layout, pause_widgets};
use super::primitives::{Vertex, draw_button, inside, quad, quad_gradient, solid_quad};
use super::splash::{splash_transform, system_epoch_millis};
use super::text::{
    FONT_GLYPH_DRAW_WIDTH, char_to_font_byte, draw_centered_text, draw_shadowed_text_at, draw_text,
    shadow_color, text_width,
};
use super::{CreateWorldView, Page};

const NATIVE_BACKGROUND_TINT: f32 = 64.0 / 255.0;
/// `lg` overlay: 0x202020 multiplied into the dirt texture.
const NATIVE_LIST_OVERLAY_TINT: f32 = 32.0 / 255.0;

#[allow(clippy::too_many_arguments)]
pub fn vertices(
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    entries: &[beta_viewer::world_select::WorldEntry],
    selected: Option<usize>,
    scroll: f32,
    page: Page,
    cursor: (f32, f32),
    settings: &GameSettings,
    create: CreateWorldView<'_>,
    status: &str,
) -> Vec<Vertex> {
    let mut out = Vec::new();
    let scale = layout.scale as f32;
    // Native `da.b` draws ONE background quad (0,0)-(width,height) with UV
    // (width/32, height/32) and GL_REPEAT on the standalone 16x16 dirt
    // texture. The composed 512px atlas is sampled with a clamp-to-edge
    // sampler, so one atlas quad cannot repeat a 16px sub-rectangle; splitting
    // at the exact repeat boundaries (multiples of 32 logical px) is
    // texel-identical to that one quad. The final partial tile keeps the
    // remaining width and UV width/2 — at GUI3 its right edge is logical
    // 427*3 = 1281 on a 1280 surface, and `quad_gradient` deliberately does
    // not clamp that vertex, so the GPU clips it exactly like native GL
    // instead of compressing the UV gradient across the tile.
    for y in (0..layout.height).step_by(32) {
        for x in (0..layout.width).step_by(32) {
            let tile_width = (layout.width - x).min(32) as f32;
            let tile_height = (layout.height - y).min(32) as f32;
            quad(
                &mut out,
                size,
                scale,
                [x as f32, y as f32, tile_width, tile_height],
                [
                    BACKGROUND_ORIGIN.0 as f32,
                    BACKGROUND_ORIGIN.1 as f32,
                    tile_width / 2.0,
                    tile_height / 2.0,
                ],
                [
                    NATIVE_BACKGROUND_TINT,
                    NATIVE_BACKGROUND_TINT,
                    NATIVE_BACKGROUND_TINT,
                    1.0,
                ],
            );
        }
    }
    match page {
        Page::MainMenu => draw_main_menu(&mut out, size, layout, assets, cursor),
        Page::WorldList => draw_world_list(
            &mut out, size, layout, assets, entries, selected, scroll, cursor,
        ),
        Page::Options(_) => draw_options(&mut out, size, layout, assets, settings, status, cursor),
        Page::VideoSettings => {
            draw_video_settings(&mut out, size, layout, assets, settings, status, cursor)
        }
        Page::Controls => draw_controls(&mut out, size, layout, assets, settings, status, cursor),
        Page::Pause => draw_pause(&mut out, size, layout, assets, status, cursor),
        Page::CreateWorld => {
            draw_create_world(&mut out, size, layout, assets, create, cursor, status)
        }
    }
    out
}

fn draw_main_menu(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    cursor: (f32, f32),
) {
    let w = layout.width as f32;
    let h = layout.height as f32;
    // Native `fu.a` computes every position from Java int fields.
    let center = (layout.width / 2) as f32;
    quad(
        out,
        size,
        layout.scale as f32,
        [center - 137.0, 30.0, 155.0, 44.0],
        [256.0, 0.0, 155.0, 44.0],
        [1.0; 4],
    );
    quad(
        out,
        size,
        layout.scale as f32,
        [center + 18.0, 30.0, 155.0, 44.0],
        [256.0, 45.0, 155.0, 44.0],
        [1.0; 4],
    );
    // Native fu.a renders both logo quads before the splash layer.
    draw_splash(out, size, layout, assets, assets.splash.as_str());
    let y = (layout.height / 4) as f32 + 48.0;
    for (index, key) in ["menu.singleplayer", "menu.multiplayer", "menu.mods"]
        .into_iter()
        .enumerate()
    {
        let button_y = y + index as f32 * 24.0;
        let hover = inside(cursor, center - 100.0, button_y, 200.0, 20.0);
        draw_button(
            out,
            size,
            layout.scale as f32,
            [center - 100.0, button_y, 200.0, 20.0],
            if hover { 2 } else { 1 },
        );
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            center,
            button_y + 6.0,
            assets.label(key),
            if hover {
                [1.0, 1.0, 160.0 / 255.0, 1.0]
            } else {
                [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0]
            },
            true,
        );
    }
    let bottom_y = (layout.height / 4) as f32 + 132.0;
    let options = [center - 100.0, bottom_y, 98.0, 20.0];
    let quit = [center + 2.0, bottom_y, 98.0, 20.0];
    for (rect, key) in [(options, "menu.options"), (quit, "menu.quit")] {
        let hover = inside(cursor, rect[0], rect[1], rect[2], rect[3]);
        draw_button(
            out,
            size,
            layout.scale as f32,
            rect,
            if hover { 2 } else { 1 },
        );
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            rect[0] + rect[2] / 2.0,
            rect[1] + 6.0,
            assets.label(key),
            if hover {
                [1.0, 1.0, 160.0 / 255.0, 1.0]
            } else {
                [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0]
            },
            true,
        );
    }

    // Pinned fu.a draws these two shadowed strings after the logo/buttons.
    draw_shadowed_text_at(
        out,
        size,
        layout,
        assets,
        2.0,
        2.0,
        "Minecraft Beta 1.7.3",
        [80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 1.0],
    );
    let copyright = "Copyright Mojang AB. Do not distribute.";
    draw_shadowed_text_at(
        out,
        size,
        layout,
        assets,
        w - text_width(assets, copyright) as f32 - 2.0,
        h - 10.0,
        copyright,
        [1.0; 4],
    );
}

const BUTTON_TEXT: [f32; 4] = [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0];
const HOVER_TEXT: [f32; 4] = [1.0, 1.0, 160.0 / 255.0, 1.0];
const STATUS_TEXT: [f32; 4] = [1.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];

fn draw_pause(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    status: &str,
    cursor: (f32, f32),
) {
    let scale = layout.scale as f32;
    // Native `oz.a`: "Game menu" centered at (width/2, 40).
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        (layout.width / 2) as f32,
        40.0,
        "Game menu",
        [1.0; 4],
        true,
    );
    for (_, rect, label) in pause_widgets(layout) {
        let hover = inside(cursor, rect[0], rect[1], rect[2], rect[3]);
        draw_button(out, size, scale, rect, if hover { 2 } else { 1 });
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            rect[0] + rect[2] / 2.0,
            rect[1] + 6.0,
            label,
            if hover { HOVER_TEXT } else { BUTTON_TEXT },
            true,
        );
    }
    draw_status(out, size, layout, assets, status);
}

fn draw_options(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    settings: &GameSettings,
    status: &str,
    cursor: (f32, f32),
) {
    let scale = layout.scale as f32;
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        (layout.width / 2) as f32,
        20.0,
        "Options",
        [1.0; 4],
        true,
    );
    for widget in options_screen::widgets(layout.width, layout.height) {
        let hover = inside(cursor, widget.x, widget.y, widget.width, widget.height);
        draw_button(
            out,
            size,
            scale,
            [widget.x, widget.y, widget.width, widget.height],
            if hover { 2 } else { 1 },
        );
        if widget.kind == options_screen::WidgetKind::Slider
            && let Some(setting) = widget.setting
        {
            // Native `vz.b` knob: two 4x20 slices at (0,66) and (196,66).
            let value = settings.value(setting);
            let knob = widget.x + ((widget.width - 8.0) * value) as i32 as f32;
            quad(
                out,
                size,
                scale,
                [knob, widget.y, 4.0, 20.0],
                [GUI_ORIGIN.0 as f32, GUI_ORIGIN.1 as f32 + 66.0, 4.0, 20.0],
                [1.0; 4],
            );
            quad(
                out,
                size,
                scale,
                [knob + 4.0, widget.y, 4.0, 20.0],
                [
                    GUI_ORIGIN.0 as f32 + 196.0,
                    GUI_ORIGIN.1 as f32 + 66.0,
                    4.0,
                    20.0,
                ],
                [1.0; 4],
            );
        }
        let label = match (widget.setting, widget.id) {
            (Some(setting), _) => settings.label(setting),
            (None, options_screen::VIDEO_ID) => "Video Settings...".to_owned(),
            (None, options_screen::CONTROLS_ID) => "Controls...".to_owned(),
            (None, options_screen::DONE_ID) => "Done".to_owned(),
            _ => continue,
        };
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            widget.x + widget.width / 2.0,
            widget.y + 6.0,
            &label,
            if hover { HOVER_TEXT } else { BUTTON_TEXT },
            true,
        );
    }
    draw_status(out, size, layout, assets, status);
}

fn draw_video_settings(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    settings: &GameSettings,
    status: &str,
    cursor: (f32, f32),
) {
    let scale = layout.scale as f32;
    let (title_x, title_y) = video_settings_screen::title_anchor(layout.width);
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        title_x,
        title_y,
        "Video Settings",
        [1.0; 4],
        true,
    );
    for widget in video_settings_screen::widgets(layout.width, layout.height) {
        let hover = inside(cursor, widget.x, widget.y, widget.width, widget.height);
        draw_button(
            out,
            size,
            scale,
            [widget.x, widget.y, widget.width, widget.height],
            if hover { 2 } else { 1 },
        );
        let label = match widget.setting {
            Some(setting) => settings.video.label(setting),
            None => "Done".to_owned(),
        };
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            widget.x + widget.width / 2.0,
            widget.y + 6.0,
            &label,
            if hover { HOVER_TEXT } else { BUTTON_TEXT },
            true,
        );
    }
    draw_status(out, size, layout, assets, status);
}

fn draw_controls(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    settings: &GameSettings,
    status: &str,
    cursor: (f32, f32),
) {
    let scale = layout.scale as f32;
    let (title_x, title_y) = controls_screen::title_anchor(layout.width);
    draw_centered_text(
        out, size, layout, assets, title_x, title_y, "Controls", [1.0; 4], true,
    );
    for widget in controls_screen::widgets(layout.width, layout.height) {
        let hover = inside(cursor, widget.x, widget.y, widget.width, widget.height);
        draw_button(
            out,
            size,
            scale,
            [widget.x, widget.y, widget.width, widget.height],
            if hover { 2 } else { 1 },
        );
        let label = match widget.binding {
            Some(binding) => settings.keys.key_name(binding),
            None if widget.id == controls_screen::RESET_ID => "Reset Keys".to_owned(),
            None => "Done".to_owned(),
        };
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            widget.x + widget.width / 2.0,
            widget.y + 6.0,
            &label,
            if hover { HOVER_TEXT } else { BUTTON_TEXT },
            true,
        );
    }
    // Native `up.a`: the binding description in white at the right of each
    // 70-wide button.
    for binding in KeyBinding::ALL {
        let (x, y) =
            controls_screen::description_anchor(layout.width, layout.height, binding.index());
        draw_text(
            out,
            size,
            layout,
            assets,
            x,
            y,
            binding.description(),
            [1.0; 4],
        );
    }
    draw_status(out, size, layout, assets, status);
}

fn draw_create_world(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    create: CreateWorldView<'_>,
    cursor: (f32, f32),
    status: &str,
) {
    let scale = layout.scale as f32;
    let width = layout.width;
    let height = layout.height;
    let anchors = create_world_screen::anchors(width, height);
    let label_color = [160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 1.0];
    // Native `fj.a`: drawCenteredString title, then plain left-aligned labels.
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        anchors.title[0],
        anchors.title[1],
        create_world_screen::TITLE,
        [1.0; 4],
        false,
    );
    let folder_line = format!("{} {}", create_world_screen::FOLDER_PREFIX, create.folder);
    for (anchor, text) in [
        (anchors.name_label, create_world_screen::NAME_LABEL),
        (anchors.folder_label, folder_line.as_str()),
        (anchors.seed_label, create_world_screen::SEED_LABEL),
        (anchors.seed_info, create_world_screen::SEED_INFO),
    ] {
        draw_text(
            out,
            size,
            layout,
            assets,
            anchor[0],
            anchor[1],
            text,
            label_color,
        );
    }
    for widget in create_world_screen::fields(width, height) {
        let (text, focused) = match widget.field {
            create_world_screen::Field::Name => {
                (create.state.name.text(), create.state.focus == widget.field)
            }
            create_world_screen::Field::Seed => {
                (create.state.seed.text(), create.state.focus == widget.field)
            }
        };
        draw_text_field(out, size, layout, assets, widget, text, focused);
    }
    for button in create_world_screen::buttons(width, height) {
        let hover = inside(cursor, button.x, button.y, button.width, button.height);
        draw_button(
            out,
            size,
            scale,
            [button.x, button.y, button.width, button.height],
            if hover { 2 } else { 1 },
        );
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            button.x + button.width / 2.0,
            button.y + 6.0,
            button.label,
            if hover { HOVER_TEXT } else { BUTTON_TEXT },
            true,
        );
    }
    draw_status(out, size, layout, assets, status);
}

/// Native `ro.a`: the 200x20 widget texture at `(x-1, y-1)` grown by two, the
/// text at `(x+4, y+6)` and a 1px cursor while focused. Text wider than the
/// field is shifted left so the tail stays visible (native scrolls similarly).
fn draw_text_field(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    widget: create_world_screen::FieldWidget,
    text: &str,
    focused: bool,
) {
    quad(
        out,
        size,
        layout.scale as f32,
        [
            widget.x - 1.0,
            widget.y - 1.0,
            widget.width + 2.0,
            widget.height + 2.0,
        ],
        [
            GUI_ORIGIN.0 as f32,
            GUI_ORIGIN.1 as f32,
            widget.width + 2.0,
            widget.height + 2.0,
        ],
        [1.0; 4],
    );
    let text_width = text_width(assets, text) as f32;
    let offset = (text_width - (widget.width - 8.0)).max(0.0);
    draw_text(
        out,
        size,
        layout,
        assets,
        widget.x + 4.0 - offset,
        widget.y + 6.0,
        text,
        [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0],
    );
    if focused {
        solid_quad(
            out,
            size,
            layout.scale as f32,
            [
                widget.x + 4.0 + text_width - offset,
                widget.y + 6.0,
                1.0,
                8.0,
            ],
            [1.0; 4],
        );
    }
}

fn draw_status(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    status: &str,
) {
    if status.is_empty() {
        return;
    }
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        (layout.width / 2) as f32,
        layout.height as f32 - 10.0,
        status,
        STATUS_TEXT,
        true,
    );
}

fn draw_splash(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    text: &str,
) {
    let (anchor, scale) = splash_transform(
        layout.width,
        text_width(assets, text),
        system_epoch_millis(),
    );
    let width = (text_width(assets, text) / 2) as f32 * scale;
    let x = anchor[0] - width;
    let y = anchor[1] - 8.0 * scale;
    // The sprite pipeline has no matrix stack; preserve the native anchor,
    // animation and colors while emitting scaled glyph quads directly.
    // Native shadow color is `(color & 0xFCFCFC) >> 2`, i.e. dark yellow.
    let yellow = [1.0, 1.0, 0.0, 1.0];
    let shadow_color = shadow_color(yellow);
    for (shadow, color) in [(true, shadow_color), (false, yellow)] {
        let mut cursor = x + if shadow { scale } else { 0.0 };
        for ch in text.chars() {
            let Some(byte) = char_to_font_byte(ch) else {
                continue;
            };
            let advance = f32::from(assets.glyphs[byte as usize].width) * scale;
            let start = out.len();
            quad(
                out,
                size,
                layout.scale as f32,
                [
                    cursor,
                    y + if shadow { scale } else { 0.0 },
                    FONT_GLYPH_DRAW_WIDTH * scale,
                    FONT_GLYPH_DRAW_WIDTH * scale,
                ],
                [
                    FONT_ORIGIN.0 as f32 + f32::from(byte % 16) * 8.0,
                    FONT_ORIGIN.1 as f32 + f32::from(byte / 16) * 8.0,
                    FONT_GLYPH_DRAW_WIDTH,
                    FONT_GLYPH_DRAW_WIDTH,
                ],
                color,
            );
            rotate_vertices(
                &mut out[start..],
                size,
                layout.scale as f32,
                anchor,
                -20.0_f32.to_radians(),
            );
            cursor += advance;
        }
    }
}

pub(super) fn rotate_vertices(
    vertices: &mut [Vertex],
    size: (u32, u32),
    scale: f32,
    anchor: [f32; 2],
    angle: f32,
) {
    if size.0 == 0 || size.1 == 0 {
        return;
    }
    let pivot = [
        2.0 * anchor[0] * scale / size.0 as f32 - 1.0,
        1.0 - 2.0 * anchor[1] * scale / size.1 as f32,
    ];
    let (sin, cos) = angle.sin_cos();
    for vertex in vertices {
        let dx = (vertex.position[0] - pivot[0]) * size.0 as f32;
        let dy = (vertex.position[1] - pivot[1]) * size.1 as f32;
        vertex.position = [
            pivot[0] + (dx * cos - dy * sin) / size.0 as f32,
            pivot[1] + (dx * sin + dy * cos) / size.1 as f32,
        ];
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_world_list(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    entries: &[beta_viewer::world_select::WorldEntry],
    selected: Option<usize>,
    scroll: f32,
    cursor: (f32, f32),
) {
    let scale = layout.scale as f32;
    let width = layout.width as i32;
    let height = layout.height as i32;
    let half = width / 2;
    let top = 32;
    let bottom = height - 64;
    // Native `hi.b` discards directories whose metadata does not parse.
    // The Rust safety catalog retains them, but they must not become a
    // visible row or shift centering/scroll/scrollbar for the listed rows.
    // `selected` indexes this visible list (the chooser is fed the same
    // filtered catalog).
    let visible: Vec<&beta_viewer::world_select::WorldEntry> = entries
        .iter()
        .filter(|entry| entry.native_visible)
        .collect();
    let scroll = layout.clamp_scroll(scroll, visible.len());
    // Native `lg` keeps the scroll as a float and truncates it with `f2i`
    // for every draw and hit-test.
    let scroll_int = scroll as i32;

    draw_list_overlay(out, size, scale, width, top, bottom, scroll_int);

    let row_top = top + 4 - scroll_int;
    for (index, entry) in visible.iter().enumerate() {
        let row_y = row_top + index as i32 * 36;
        if row_y > bottom {
            break;
        }
        if row_y + 32 < top {
            continue;
        }
        let row_y = row_y as f32;
        if selected == Some(index) {
            // Native `lg`: 0x808080 outer border and a black inner border.
            solid_quad(
                out,
                size,
                scale,
                [half as f32 - 110.0, row_y - 2.0, 220.0, 36.0],
                [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0],
            );
            solid_quad(
                out,
                size,
                scale,
                [half as f32 - 109.0, row_y - 1.0, 218.0, 34.0],
                [0.0, 0.0, 0.0, 1.0],
            );
        }
        // Native `mg` has no unavailable-save state: every listed row is
        // drawn white with the native summary, including worlds that only
        // the internal Rust launch gate refuses to load (e.g. metadata from
        // `level.dat_old`). The gate lives in `activate`/`snapshot`, not in
        // the row presentation.
        let primary = [1.0; 4];
        // Native `mg`: text left-aligned at width/2 - 106, shadowed.
        let text_x = (half - 106) as f32;
        let name = if entry.display_name.is_empty() {
            format!("World {}", index + 1)
        } else {
            entry.display_name.clone()
        };
        draw_shadowed_text_at(
            out,
            size,
            layout,
            assets,
            text_x,
            row_y + 1.0,
            &name,
            primary,
        );
        let secondary = world_summary(entry);
        let gray = [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];
        draw_shadowed_text_at(
            out,
            size,
            layout,
            assets,
            text_x,
            row_y + 12.0,
            &secondary,
            gray,
        );
        if entry.version != 19132 {
            // Native `mg` appends the localized conversion label and a space.
            let conversion = format!("{} ", assets.label("selectWorld.conversion"));
            draw_shadowed_text_at(
                out,
                size,
                layout,
                assets,
                text_x,
                row_y + 22.0,
                &conversion,
                gray,
            );
        }
    }

    draw_list_fades(out, size, scale, width, top, bottom);
    draw_list_scrollbar(
        out,
        size,
        scale,
        width,
        top,
        bottom,
        visible.len() as i32 * 36,
        scroll,
    );

    // Native `rq.a` draws the title after the list widget.
    draw_centered_text(
        out,
        size,
        layout,
        assets,
        half as f32,
        20.0,
        assets.label("selectWorld.title"),
        [1.0; 4],
        true,
    );
    let selected_valid = selected.is_some_and(|index| index < visible.len());
    // Native `mg.a` toggles select/rename/delete purely from the selected
    // row; Create is never disabled. Rust still refuses to *load* a gated
    // world inside `ChooserState::activate`/`snapshot`, so an enabled Play
    // button for such a row can never start an unsafe load. Actions are
    // separate tasks, not faked here.
    let enable_select = selected_valid;
    for (rect, key, enabled) in [
        (
            [half - 154, height - 52, 150, 20],
            "selectWorld.select",
            enable_select,
        ),
        (
            [half - 154, height - 28, 70, 20],
            "selectWorld.rename",
            selected_valid,
        ),
        (
            [half - 74, height - 28, 70, 20],
            "selectWorld.delete",
            selected_valid,
        ),
        ([half + 4, height - 52, 150, 20], "selectWorld.create", true),
        ([half + 4, height - 28, 150, 20], "gui.cancel", true),
    ] {
        let rect = [
            rect[0] as f32,
            rect[1] as f32,
            rect[2] as f32,
            rect[3] as f32,
        ];
        let hover = enabled && inside(cursor, rect[0], rect[1], rect[2], rect[3]);
        draw_button(
            out,
            size,
            scale,
            rect,
            if hover {
                2
            } else if enabled {
                1
            } else {
                0
            },
        );
        draw_centered_text(
            out,
            size,
            layout,
            assets,
            rect[0] + rect[2] / 2.0,
            rect[1] + 6.0,
            assets.label(key),
            if !enabled {
                [160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 1.0]
            } else if hover {
                [1.0, 1.0, 160.0 / 255.0, 1.0]
            } else {
                [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0]
            },
            true,
        );
    }
}

/// Native `lg` list overlay: dirt texture with UV `(x/32, (y+scroll)/32)`,
/// tint `0x202020` and GL_REPEAT. The atlas stores one 16x16 dirt tile, so the
/// repeat is emulated with 32-pixel tiles split at the texture wrap boundary.
pub(super) fn draw_list_overlay(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    width: i32,
    top: i32,
    bottom: i32,
    scroll: i32,
) {
    const TILE: i32 = 32;
    let tint = [
        NATIVE_LIST_OVERLAY_TINT,
        NATIVE_LIST_OVERLAY_TINT,
        NATIVE_LIST_OVERLAY_TINT,
        1.0,
    ];
    let mut y = top;
    while y < bottom {
        let tile_height = (bottom - y).min(TILE);
        let v_origin = (y + scroll).rem_euclid(TILE) as f32 / 2.0;
        let mut x = 0;
        while x < width {
            let tile_width = (width - x).min(TILE);
            let mut offset = 0.0_f32;
            let mut v = v_origin;
            while offset < tile_height as f32 {
                if v >= 16.0 {
                    v = 0.0;
                }
                let piece = (tile_height as f32 - offset).min((16.0 - v) * 2.0);
                if piece <= 0.0 {
                    v = 0.0;
                    continue;
                }
                quad(
                    out,
                    size,
                    scale,
                    [x as f32, y as f32 + offset, tile_width as f32, piece],
                    [
                        BACKGROUND_ORIGIN.0 as f32,
                        BACKGROUND_ORIGIN.1 as f32 + v,
                        tile_width as f32 / 2.0,
                        piece / 2.0,
                    ],
                    tint,
                );
                offset += piece;
                v += piece / 2.0;
            }
            x += tile_width;
        }
        y += tile_height;
    }
}

/// Native `lg` 4-pixel black fades at the top and bottom list edges.
fn draw_list_fades(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    width: i32,
    top: i32,
    bottom: i32,
) {
    let transparent = [0.0, 0.0, 0.0, 0.0];
    let opaque = [0.0, 0.0, 0.0, 1.0];
    let uv = [WHITE_PIXEL.0 as f32, WHITE_PIXEL.1 as f32, 1.0, 1.0];
    quad_gradient(
        out,
        size,
        scale,
        [0.0, top as f32, width as f32, 4.0],
        uv,
        opaque,
        transparent,
    );
    quad_gradient(
        out,
        size,
        scale,
        [0.0, (bottom - 4) as f32, width as f32, 4.0],
        uv,
        transparent,
        opaque,
    );
}

/// Native `lg` scrollbar: black track, gray thumb and a light inner highlight.
#[allow(clippy::too_many_arguments)]
fn draw_list_scrollbar(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    width: i32,
    top: i32,
    bottom: i32,
    content: i32,
    scroll: f32,
) {
    let viewport = bottom - top;
    // Native `lg.a` draws track/thumb only when the content overflows the
    // usable viewport (`viewport - 4`); when it fits there is no thumb.
    let max = content - (viewport - 4);
    if content <= viewport - 4 {
        return;
    }
    let x = (width / 2 + 124) as f32;
    solid_quad(
        out,
        size,
        scale,
        [x, top as f32, 6.0, viewport as f32],
        [0.0, 0.0, 0.0, 1.0],
    );
    let mut thumb = viewport * viewport / content;
    if thumb < 32 {
        thumb = 32;
    }
    if thumb > viewport - 8 {
        thumb = viewport - 8;
    }
    let mut thumb_top = (scroll as i32) * (viewport - thumb) / max + top;
    if thumb_top < top {
        thumb_top = top;
    }
    solid_quad(
        out,
        size,
        scale,
        [x, thumb_top as f32, 6.0, thumb as f32],
        [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0],
    );
    solid_quad(
        out,
        size,
        scale,
        [x, thumb_top as f32, 5.0, (thumb - 1) as f32],
        [192.0 / 255.0, 192.0 / 255.0, 192.0 / 255.0, 1.0],
    );
}
