//! Headless game-over screen layout, input, and GUI vertices.
//!
//! The button rectangles and Respawn dispatch are covered by the native
//! `game_over/native.tsv` capture. Background shading and text placement follow
//! the pinned client's draw calls and still need a native frame comparison.

use image::RgbaImage;

const ATLAS_SIZE: f32 = 512.0;
const GUI_ORIGIN: (f32, f32) = (0.0, 32.0);
const FONT_ORIGIN: (u32, u32) = (256, 256);
const WHITE_PIXEL: (f32, f32) = (511.0, 511.0);
const BUTTON_WIDTH: f32 = 200.0;
const BUTTON_HEIGHT: f32 = 20.0;
const FONT_DRAW_SIZE: f32 = 7.99;

/// Vertex layout matches the menu GUI pipeline: position, UV, RGBA.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, PartialEq)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub physical_width: u32,
    pub physical_height: u32,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
}

impl Layout {
    /// `setting == 0` selects the client's automatic scale; 1..=3 select a
    /// fixed GUI scale. Coordinates in `buttons()` are logical GUI pixels.
    pub fn new(width: u32, height: u32, setting: u32) -> Self {
        let scale = if setting == 0 {
            auto_scale(width, height)
        } else {
            setting.clamp(1, 3)
        };
        Self {
            physical_width: width,
            physical_height: height,
            width: width.div_ceil(scale),
            height: height.div_ceil(scale),
            scale,
        }
    }

    pub fn physical_to_logical(self, point: (f32, f32)) -> (f32, f32) {
        (point.0 / self.scale as f32, point.1 / self.scale as f32)
    }
}

fn auto_scale(width: u32, height: u32) -> u32 {
    let mut scale = 1;
    while scale < 4 && width / (scale + 1) >= 320 && height / (scale + 1) >= 240 {
        scale += 1;
    }
    scale
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonId {
    Respawn,
    TitleMenu,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub id: ButtonId,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub label: &'static str,
    pub enabled: bool,
}

impl Button {
    fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Mirrors the native button request `(keepBed=false, dimension=0)`.
    /// The caller still owns and must verify the world/player respawn lifecycle.
    RespawnRequested {
        keep_bed: bool,
        dimension: i32,
    },
    TitleMenuRequested,
}

#[derive(Clone, Debug)]
pub struct GameOverScreen {
    pub layout: Layout,
    pub score: i32,
    title_menu_enabled: bool,
}

impl GameOverScreen {
    pub fn new(
        width: u32,
        height: u32,
        gui_scale_setting: u32,
        score: i32,
        title_menu_enabled: bool,
    ) -> Self {
        Self {
            layout: Layout::new(width, height, gui_scale_setting),
            score,
            title_menu_enabled,
        }
    }

    pub fn buttons(&self) -> [Button; 2] {
        let x = (self.layout.width / 2) as f32 - 100.0;
        let y = (self.layout.height / 4) as f32 + 72.0;
        [
            Button {
                id: ButtonId::Respawn,
                x,
                y,
                width: BUTTON_WIDTH,
                height: BUTTON_HEIGHT,
                label: "Respawn",
                enabled: true,
            },
            Button {
                id: ButtonId::TitleMenu,
                x,
                y: y + 24.0,
                width: BUTTON_WIDTH,
                height: BUTTON_HEIGHT,
                label: "Title menu",
                enabled: self.title_menu_enabled,
            },
        ]
    }

    /// Dispatch a left-button click in physical window coordinates.
    pub fn click(&self, physical_x: f32, physical_y: f32) -> Option<Action> {
        let (x, y) = self.layout.physical_to_logical((physical_x, physical_y));
        self.buttons()
            .into_iter()
            .find(|button| button.enabled && button.contains(x, y))
            .map(|button| match button.id {
                ButtonId::Respawn => Action::RespawnRequested {
                    keep_bed: false,
                    dimension: 0,
                },
                ButtonId::TitleMenu => Action::TitleMenuRequested,
            })
    }

    /// The native game-over key handler ignores key presses, including Escape.
    pub fn key_pressed(&self, _key: GameOverKey) -> Option<Action> {
        None
    }

    /// Native `ch.c()` reports false: the game-over screen does not pause.
    pub const fn pauses_game(&self) -> bool {
        false
    }

    /// Build GUI vertices compatible with the menu renderer's 512×512 atlas.
    /// Atlas input is the existing menu atlas with GUI at (0,32), font at
    /// (256,256), and its opaque white pixel at (511,511).
    pub fn vertices(&self, atlas: &RgbaImage, cursor_physical: Option<(f32, f32)>) -> Vec<Vertex> {
        assert_eq!(
            atlas.dimensions(),
            (512, 512),
            "expected combined menu atlas"
        );
        let size = (self.layout.physical_width, self.layout.physical_height);
        if size.0 == 0 || size.1 == 0 {
            return Vec::new();
        }
        let mut output = Vec::with_capacity(300);
        overlay(&mut output, size, self.layout);

        let cursor = cursor_physical.map(|point| self.layout.physical_to_logical(point));
        for button in self.buttons() {
            let hovered = button.enabled && cursor.is_some_and(|(x, y)| button.contains(x, y));
            let state = if !button.enabled {
                0
            } else if hovered {
                2
            } else {
                1
            };
            draw_button(&mut output, size, self.layout, button, state);
            let color = if button.enabled {
                [1.0; 4]
            } else {
                [0.5, 0.5, 0.5, 1.0]
            };
            draw_centered_text(
                &mut output,
                size,
                atlas,
                (self.layout.width / 2) as f32,
                button.y + 6.0,
                button.label,
                color,
                self.layout.scale as f32,
            );
        }

        // ch.a draws the title at 2× scale, then the score at normal scale.
        draw_centered_text(
            &mut output,
            size,
            atlas,
            (self.layout.width / 4) as f32,
            30.0,
            "Game over!",
            [1.0; 4],
            self.layout.scale as f32 * 2.0,
        );
        draw_score(
            &mut output,
            size,
            self.layout,
            atlas,
            (self.layout.width / 2) as f32,
            100.0,
            self.score,
        );
        output
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameOverKey {
    Escape,
    Other,
}

fn overlay(out: &mut Vec<Vertex>, size: (u32, u32), layout: Layout) {
    let top = argb(0x6050_0000);
    let bottom = argb(0xa080_3030);
    let rect = [
        (0.0, 0.0, top),
        (layout.width as f32, 0.0, top),
        (layout.width as f32, layout.height as f32, bottom),
        (0.0, layout.height as f32, bottom),
    ];
    let points =
        rect.map(|(x, y, color)| vertex(size, layout.scale as f32, [x, y], WHITE_PIXEL, color));
    out.extend_from_slice(&[
        points[0], points[1], points[2], points[0], points[2], points[3],
    ]);
}

fn argb(value: u32) -> [f32; 4] {
    [
        ((value >> 16) & 255) as f32 / 255.0,
        ((value >> 8) & 255) as f32 / 255.0,
        (value & 255) as f32 / 255.0,
        ((value >> 24) & 255) as f32 / 255.0,
    ]
}

fn draw_button(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    button: Button,
    state: u32,
) {
    let half = button.width / 2.0;
    let v = GUI_ORIGIN.1 + 46.0 + state as f32 * BUTTON_HEIGHT;
    quad(
        out,
        size,
        layout.scale as f32,
        [button.x, button.y, half, button.height],
        [GUI_ORIGIN.0, v, half, button.height],
        [1.0; 4],
    );
    quad(
        out,
        size,
        layout.scale as f32,
        [button.x + half, button.y, half, button.height],
        [GUI_ORIGIN.0 + 200.0 - half, v, half, button.height],
        [1.0; 4],
    );
}

fn draw_score(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    layout: Layout,
    atlas: &RgbaImage,
    center_x: f32,
    y: f32,
    score: i32,
) {
    let prefix = "Score: ";
    let number = score.to_string();
    let total_width = text_width(atlas, prefix) + text_width(atlas, &number);
    let start = center_x - (total_width / 2) as f32;
    draw_text(
        out,
        size,
        atlas,
        start,
        y,
        prefix,
        [1.0; 4],
        layout.scale as f32,
    );
    draw_text(
        out,
        size,
        atlas,
        start + text_width(atlas, prefix) as f32,
        y,
        &number,
        [1.0, 1.0, 85.0 / 255.0, 1.0],
        layout.scale as f32,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_text(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    atlas: &RgbaImage,
    center_x: f32,
    y: f32,
    text: &str,
    color: [f32; 4],
    scale: f32,
) {
    let start = center_x - (text_width(atlas, text) / 2) as f32;
    draw_text(
        out,
        size,
        atlas,
        start + 1.0,
        y + 1.0,
        text,
        [0.0, 0.0, 0.0, 1.0],
        scale,
    );
    draw_text(out, size, atlas, start, y, text, color, scale);
}

fn text_width(atlas: &RgbaImage, text: &str) -> u32 {
    text.chars()
        .map(|character| glyph_width(atlas, character))
        .sum()
}

fn glyph_width(atlas: &RgbaImage, character: char) -> u32 {
    if character == ' ' {
        return 4;
    }
    let byte = character as u32 as u8;
    let x0 = FONT_ORIGIN.0 + u32::from(byte % 16) * 8;
    let y0 = FONT_ORIGIN.1 + u32::from(byte / 16) * 8;
    (0..8)
        .rev()
        .find(|&x| (0..8).any(|y| atlas.get_pixel(x0 + x, y0 + y).0[3] != 0))
        .map_or(1, |right| right + 2)
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    atlas: &RgbaImage,
    mut x: f32,
    y: f32,
    text: &str,
    color: [f32; 4],
    scale: f32,
) {
    for character in text.chars() {
        let byte = character as u32 as u8;
        let uv_x = FONT_ORIGIN.0 as f32 + f32::from(byte % 16) * 8.0;
        let uv_y = FONT_ORIGIN.1 as f32 + f32::from(byte / 16) * 8.0;
        quad(
            out,
            size,
            scale,
            [x, y, FONT_DRAW_SIZE, FONT_DRAW_SIZE],
            [uv_x, uv_y, FONT_DRAW_SIZE, FONT_DRAW_SIZE],
            color,
        );
        x += glyph_width(atlas, character) as f32;
    }
}

fn vertex(
    size: (u32, u32),
    scale: f32,
    point: [f32; 2],
    uv: (f32, f32),
    color: [f32; 4],
) -> Vertex {
    Vertex {
        position: [
            (2.0 * point[0] * scale / size.0 as f32 - 1.0).clamp(-1.0, 1.0),
            (1.0 - 2.0 * point[1] * scale / size.1 as f32).clamp(-1.0, 1.0),
        ],
        uv: [(uv.0 + 0.5) / ATLAS_SIZE, (uv.1 + 0.5) / ATLAS_SIZE],
        color,
    }
}

fn quad(
    out: &mut Vec<Vertex>,
    size: (u32, u32),
    scale: f32,
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
) {
    let [x, y, width, height] = rect;
    if width <= 0.0 || height <= 0.0 || size.0 == 0 || size.1 == 0 {
        return;
    }
    let [u, v, uw, vh] = uv;
    let uv1 = [u + uw, v + vh];
    let points = [
        vertex(size, scale, [x, y], (u, v), color),
        vertex(size, scale, [x + width, y], (uv1[0], v), color),
        vertex(
            size,
            scale,
            [x + width, y + height],
            (uv1[0], uv1[1]),
            color,
        ),
        vertex(size, scale, [x, y + height], (u, uv1[1]), color),
    ];
    out.extend_from_slice(&[
        points[0], points[1], points[2], points[0], points[2], points[3],
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_native_fixture() -> GameOverScreen {
        let fixture = include_str!("../../../tests/fixtures/game_over/native.tsv");
        let rows: Vec<_> = fixture.lines().collect();
        assert_eq!(rows[0], "type\tid\tx\ty\twidth\theight\tlabel\tenabled");
        let buttons: Vec<_> = rows
            .iter()
            .skip(1)
            .take_while(|row| row.starts_with("button\t"))
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .collect();
        assert_eq!(buttons.len(), 2);
        let screen = GameOverScreen::new(854, 480, 1, 0, buttons[1][7].parse().unwrap());
        for (button, row) in screen.buttons().iter().zip(buttons) {
            assert_eq!(button.x as i32, row[2].parse().unwrap());
            assert_eq!(button.y as i32, row[3].parse().unwrap());
            assert_eq!(button.width as i32, row[4].parse().unwrap());
            assert_eq!(button.height as i32, row[5].parse().unwrap());
            assert_eq!(button.label, row[6]);
            assert_eq!(button.enabled, row[7].parse().unwrap());
        }
        screen
    }

    #[test]
    fn buttons_match_native_capture_and_respawn_dispatch_contract() {
        let screen = from_native_fixture();
        let respawn = screen.buttons()[0];
        assert_eq!(
            screen.click(respawn.x + 1.0, respawn.y + 1.0),
            Some(Action::RespawnRequested {
                keep_bed: false,
                dimension: 0,
            })
        );
        let title = screen.buttons()[1];
        assert_eq!(screen.click(title.x + 1.0, title.y + 1.0), None);
        assert_eq!(screen.click(respawn.x - 1.0, respawn.y), None);
        assert!(!screen.pauses_game());
        assert_eq!(screen.key_pressed(GameOverKey::Escape), None);
    }

    #[test]
    fn scaled_layout_maps_clicks_back_to_native_logical_button_bounds() {
        let screen = GameOverScreen::new(1280, 720, 2, 12, true);
        let button = screen.buttons()[0];
        assert_eq!(screen.layout.width, 640);
        assert_eq!(screen.layout.height, 360);
        assert_eq!(
            screen.click((button.x + 2.0) * 2.0, (button.y + 2.0) * 2.0),
            Some(Action::RespawnRequested {
                keep_bed: false,
                dimension: 0,
            })
        );
    }

    #[test]
    fn odd_viewport_button_and_text_centers_follow_java_integer_division() {
        let screen = GameOverScreen::new(855, 481, 1, 0, true);
        let [respawn, title] = screen.buttons();
        // Native ch.b() computes center and quarter with Java integer division.
        assert_eq!(respawn.x, 327.0); // 855 / 2 - 100
        assert_eq!(respawn.y, 192.0); // 481 / 4 + 72
        assert_eq!(title.x, 327.0);
        assert_eq!(title.y, 216.0);

        let title_center_x = (screen.layout.width / 4) as f32;
        let score_center_x = (screen.layout.width / 2) as f32;
        assert_eq!(title_center_x, 213.0); // native c / 2 / 2
        assert_eq!(score_center_x, 427.0); // native c / 2
    }

    #[test]
    fn renderer_returns_menu_pipeline_vertices_and_empty_for_minimized_size() {
        let mut atlas = RgbaImage::new(512, 512);
        atlas.put_pixel(511, 511, image::Rgba([255; 4]));
        let screen = GameOverScreen::new(854, 480, 1, 123, false);
        let vertices = screen.vertices(&atlas, None);
        assert!(!vertices.is_empty());
        assert_eq!(vertices.len() % 3, 0);
        assert!(vertices.iter().all(|vertex| {
            vertex.position.iter().all(|value| value.is_finite())
                && vertex.uv.iter().all(|value| value.is_finite())
        }));
        let minimized = GameOverScreen::new(0, 0, 1, 0, false);
        assert!(minimized.vertices(&atlas, None).is_empty());
    }
}
