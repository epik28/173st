//! Native logical layout, hit testing and pause widget geometry.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Scaled (logical) width: Java `qq.j`.
    pub width: u32,
    /// Scaled (logical) height: Java `qq.k`.
    pub height: u32,
    pub scale: u32,
    /// Physical framebuffer width: Java `Minecraft.d`.
    pub display_width: u32,
    /// Physical framebuffer height: Java `Minecraft.e`.
    pub display_height: u32,
}

impl Layout {
    /// `setting` follows the client option: zero selects automatic scale;
    /// values one through three select that exact GUI scale.
    pub fn with_gui_scale(width: u32, height: u32, setting: u32) -> Self {
        // Native `qq`: the setting is an upper bound (auto substitutes 1000)
        // and the factor only grows while the next logical size stays at
        // least 320x240. Even a fixed setting is bounded by that minimum.
        let max = if setting == 0 {
            1000
        } else {
            setting.clamp(1, 3)
        };
        let mut scale = 1;
        while scale < max && width / (scale + 1) >= 320 && height / (scale + 1) >= 240 {
            scale += 1;
        }
        Self {
            width: width.div_ceil(scale),
            height: height.div_ceil(scale),
            scale,
            display_width: width,
            display_height: height,
        }
    }

    /// Native `da.f`: `mouseX * width / displayWidth` with Java int
    /// arithmetic, and the LWJGL bottom-left `mouseY` converted back through
    /// `height - mouseY * height / displayHeight - 1`.
    pub fn point(self, physical: (f32, f32)) -> (f32, f32) {
        let display_width = self.display_width.max(1) as i32;
        let display_height = self.display_height.max(1) as i32;
        let mouse_x = physical.0 as i32;
        let mouse_y = physical.1 as i32;
        let x = mouse_x * self.width as i32 / display_width;
        let bottom_y = display_height - mouse_y - 1;
        let y = self.height as i32 - bottom_y * self.height as i32 / display_height - 1;
        (x as f32, y as f32)
    }

    /// Native `lg.d`: `max_scroll = content - (viewport - 4)`; a negative
    /// value is halved with Java integer truncation to center short lists.
    pub fn max_scroll(self, count: usize) -> f32 {
        let content = count as i32 * 36;
        let viewport = self.height as i32 - 64 - 32;
        let mut max = content - (viewport - 4);
        if max < 0 {
            max /= 2;
        }
        max as f32
    }

    /// Native `lg.d` clamp order: lower bound zero first, then the (possibly
    /// negative) upper bound.
    pub fn clamp_scroll(self, scroll: f32, count: usize) -> f32 {
        let max = self.max_scroll(count);
        let mut scroll = if scroll < 0.0 { 0.0 } else { scroll };
        if scroll > max {
            scroll = max;
        }
        scroll
    }

    /// Native `lg.c`/`lg.a` row hit test. `scroll` is the float `m` field and
    /// is truncated with Java `f2i` semantics.
    pub fn row_at(self, x: f32, y: f32, count: usize, scroll: f32) -> Option<usize> {
        let left = (self.width / 2) as i32 - 110;
        let right = (self.width / 2) as i32 + 110;
        let top = 32;
        let bottom = self.height as i32 - 64;
        let mouse_x = x as i32;
        let mouse_y = y as i32;
        if !(left..=right).contains(&mouse_x) || !(top..=bottom).contains(&mouse_y) {
            return None;
        }
        let row_y = mouse_y - top + scroll as i32 - 4;
        if row_y < 0 {
            return None;
        }
        let row = row_y / 36;
        (row >= 0 && (row as usize) < count).then_some(row as usize)
    }

    fn center_x(self) -> f32 {
        (self.width / 2) as f32
    }

    fn quarter_y(self) -> f32 {
        (self.height / 4) as f32
    }

    pub fn singleplayer(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() - 100.0,
            self.quarter_y() + 48.0,
            200.0,
            20.0,
        )
    }

    pub fn quit(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() + 2.0,
            self.quarter_y() + 132.0,
            98.0,
            20.0,
        )
    }

    /// Main-menu Options button (native `fu.a` id 0), left of Quit.
    pub fn options(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() - 100.0,
            self.quarter_y() + 132.0,
            98.0,
            20.0,
        )
    }

    /// Pause-menu button id under the cursor, from the pinned `oz.b` layout.
    pub fn pause_button(self, x: f32, y: f32) -> Option<u32> {
        pause_widgets(self)
            .into_iter()
            .find(|(_, rect, _)| self.button_hit(x, y, rect[0], rect[1], rect[2], rect[3]))
            .map(|(id, _, _)| id)
    }

    pub fn select_world(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() - 154.0,
            self.height as f32 - 52.0,
            150.0,
            20.0,
        )
    }

    /// World list Create button (native `mg.a`), right of Play.
    pub fn world_list_create(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() + 4.0,
            self.height as f32 - 52.0,
            150.0,
            20.0,
        )
    }

    pub fn cancel(self, x: f32, y: f32) -> bool {
        self.button_hit(
            x,
            y,
            self.center_x() + 4.0,
            self.height as f32 - 28.0,
            150.0,
            20.0,
        )
    }

    fn button_hit(self, x: f32, y: f32, bx: f32, by: f32, width: f32, height: f32) -> bool {
        (bx..bx + width).contains(&x) && (by..by + height).contains(&y)
    }
}

pub const PAUSE_OPTIONS: u32 = 0;
pub const PAUSE_QUIT: u32 = 1;
pub const PAUSE_BACK: u32 = 4;
pub const PAUSE_ACHIEVEMENTS: u32 = 5;
pub const PAUSE_STATISTICS: u32 = 6;

/// Native `oz.b()` buttons: id, logical rect and label.
pub(super) fn pause_widgets(layout: Layout) -> Vec<(u32, [f32; 4], &'static str)> {
    let half = (layout.width / 2) as f32;
    let quarter = (layout.height / 4) as f32;
    vec![
        (
            PAUSE_QUIT,
            [half - 100.0, quarter + 104.0, 200.0, 20.0],
            "Save and quit to title",
        ),
        (
            PAUSE_BACK,
            [half - 100.0, quarter + 8.0, 200.0, 20.0],
            "Back to game",
        ),
        (
            PAUSE_OPTIONS,
            [half - 100.0, quarter + 80.0, 200.0, 20.0],
            "Options...",
        ),
        (
            PAUSE_ACHIEVEMENTS,
            [half - 100.0, quarter + 32.0, 98.0, 20.0],
            "Achievements",
        ),
        (
            PAUSE_STATISTICS,
            [half + 2.0, quarter + 32.0, 98.0, 20.0],
            "Statistics",
        ),
    ]
}
