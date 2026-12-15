//! Native Beta 1.7.3 main-menu and world-list presentation primitives.

use crate::create_world_screen;
use beta_viewer::{options_screen, settings::GameSettings};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{collections::HashMap, error::Error, path::Path, process::Command};

const SHEET_SIZE: u32 = 512;
const BACKGROUND_ORIGIN: (u32, u32) = (0, 0);
const GUI_ORIGIN: (u32, u32) = (0, 32);
const LOGO_ORIGIN: (u32, u32) = (256, 0);
const FONT_ORIGIN: (u32, u32) = (256, 256);
const WHITE_PIXEL: (u32, u32) = (511, 511);
const FONT_GLYPH_DRAW_WIDTH: f32 = 7.99;
const NATIVE_BACKGROUND_TINT: f32 = 64.0 / 255.0;
/// `lg` overlay: 0x202020 multiplied into the dirt texture.
const NATIVE_LIST_OVERLAY_TINT: f32 = 32.0 / 255.0;

/// The 48-bit LCG behind `java.util.Random`.
pub struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    pub fn new(seed: u64) -> Self {
        Self {
            seed: (seed ^ 0x0005_deec_e66d) & ((1 << 48) - 1),
        }
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(0x0005_deec_e66d).wrapping_add(0xb) & ((1 << 48) - 1);
        (self.seed >> (48 - bits)) as i32
    }

    /// `java.util.Random.nextInt(int)`, including the power-of-two path and
    /// the rejection loop.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        if bound & bound.wrapping_neg() == bound {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits - value + (bound - 1) >= 0 {
                return value;
            }
        }
    }
}

fn splash_seed() -> u64 {
    // Native `new Random()` seeds from a static uniquifier XOR nanoTime. The
    // exact seed is intentionally nondeterministic; the nextInt distribution
    // is what has to match.
    static UNIQUIFIER: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let unique = UNIQUIFIER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    unique ^ nanos
}

pub fn parse_splashes(resource: &str) -> Vec<String> {
    resource
        .lines()
        // java.lang.String.trim removes UTF-16 code units <= U+0020 rather
        // than applying Unicode whitespace normalization.
        .map(|line| line.trim_matches(|character: char| character <= '\u{20}'))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Native `fu` picks `lines.get(random.nextInt(lines.size()))` with an
/// unseeded `java.util.Random`.
pub fn choose_splash(lines: &[String], seed: u64) -> String {
    if lines.is_empty() {
        return "missingno".to_owned();
    }
    let mut random = JavaRandom::new(seed);
    lines[random.next_int(lines.len() as i32) as usize].clone()
}

pub fn date_override(month: u32, day: u32) -> Option<&'static str> {
    match (month, day) {
        (11, 9) => Some("Happy birthday, ez!"),
        (6, 1) => Some("Happy birthday, Notch!"),
        (12, 24) => Some("Merry X-mas!"),
        (1, 1) => Some("Happy new year!"),
        _ => None,
    }
}

pub fn splash_for_date(random: String, month: u32, day: u32) -> String {
    date_override(month, day).unwrap_or(&random).to_owned()
}

fn parse_month_day(output: &str) -> Option<(u32, u32)> {
    let mut fields = output.split_whitespace();
    let month = fields.next()?.parse::<u32>().ok()?;
    let day = fields.next()?.parse::<u32>().ok()?;
    if fields.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((month, day))
}

fn local_month_day() -> Option<(u32, u32)> {
    #[cfg(unix)]
    let output = Command::new("date").arg("+%m %d").output().ok()?;
    #[cfg(windows)]
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[DateTime]::Now.ToString('MM dd')",
        ])
        .output()
        .ok()?;
    #[cfg(not(any(unix, windows)))]
    return None;

    #[cfg(any(unix, windows))]
    {
        if !output.status.success() {
            return None;
        }
        parse_month_day(std::str::from_utf8(&output.stdout).ok()?)
    }
}

pub fn splash_scale(text_width: u32, epoch_millis: u128) -> f32 {
    let phase = (epoch_millis % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    (100.0 / (text_width as f32 + 32.0)) * (1.8 - 0.1 * phase.sin().abs())
}

pub fn splash_transform(width: u32, text_width: u32, epoch_millis: u128) -> ([f32; 2], f32) {
    (
        // Native `fu.a`: glTranslatef(width / 2 + 90, 70, 0) with Java int
        // division before the int-to-float conversion.
        [(width / 2) as f32 + 90.0, 70.0],
        splash_scale(text_width, epoch_millis),
    )
}

/// `java.util.Date` rendered by `new SimpleDateFormat()` with en_US data on
/// the Java 8 runtime Beta 1.7.3 ships against: pattern `M/d/yy h:mm a`.
/// The parity capture pins `TZ=UTC`; the native JVM would otherwise use its
/// own default timezone.
pub fn format_last_played(epoch_millis: i64) -> String {
    let seconds = epoch_millis.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3600;
    let minute = (day_seconds % 3600) / 60;
    let (hour, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!(
        "{}/{}/{:02} {}:{:02} {}",
        month,
        day,
        year.rem_euclid(100),
        hour,
        minute,
        suffix
    )
}

/// Howard Hinnant's `civil_from_days`, for proleptic Gregorian UTC dates.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = (days - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Native `mg.a`: `((SizeOnDisk / 1024) * 100 / 1024) / 100.0f` printed with
/// `Float.toString`.
pub fn format_size_mb(size_on_disk: i64) -> String {
    let hundredths = size_on_disk / 1024 * 100 / 1024;
    let value = hundredths as f32 / 100.0;
    let mut text = format!("{value}");
    if !text.contains(['.', 'e', 'E']) {
        text.push_str(".0");
    }
    text
}

/// Native `mg.a` summary line: `folder (date, X MB)`.
pub fn world_summary(entry: &beta_viewer::world_select::WorldEntry) -> String {
    format!(
        "{} ({}, {} MB)",
        entry.folder,
        format_last_played(entry.last_played),
        format_size_mb(entry.size_on_disk)
    )
}

#[allow(dead_code)]
pub fn system_epoch_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[derive(Clone)]
pub struct MenuAssets {
    pub atlas: image::RgbaImage,
    pub labels: HashMap<String, String>,
    glyphs: [Glyph; 256],
    pub splash: String,
}

#[derive(Clone, Copy, Debug, Default)]
struct Glyph {
    width: u8,
}

impl MenuAssets {
    pub fn load(jar: &Path) -> Result<Self, Box<dyn Error>> {
        let (background, gui, font, logo, lang) = super::hud::load_menu_resources(jar)?;
        let splash_lines = parse_splashes(&super::hud::load_menu_splashes(jar)?);
        let random_splash = choose_splash(&splash_lines, splash_seed());
        let splash = local_month_day()
            .map(|(month, day)| splash_for_date(random_splash.clone(), month, day))
            .unwrap_or(random_splash);
        let mut atlas = image::RgbaImage::new(SHEET_SIZE, SHEET_SIZE);
        blit(&mut atlas, &background, BACKGROUND_ORIGIN);
        blit(&mut atlas, &gui, GUI_ORIGIN);
        blit(&mut atlas, &logo, LOGO_ORIGIN);
        blit(&mut atlas, &font, FONT_ORIGIN);
        atlas.put_pixel(WHITE_PIXEL.0, WHITE_PIXEL.1, image::Rgba([255; 4]));
        let glyphs = std::array::from_fn(|index| glyph(&font, index as u8));
        let labels = lang
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        Ok(Self {
            atlas,
            labels,
            glyphs,
            splash,
        })
    }

    #[cfg(test)]
    fn synthetic() -> Self {
        let mut atlas = image::RgbaImage::new(SHEET_SIZE, SHEET_SIZE);
        // Give glyphs a deterministic opaque pixel so tests exercise atlas UVs
        // and font metric-derived advances without requiring a local JAR.
        for index in 0..256_u32 {
            atlas.put_pixel(
                FONT_ORIGIN.0 + (index % 16) * 8,
                FONT_ORIGIN.1 + (index / 16) * 8,
                image::Rgba([255; 4]),
            );
        }
        atlas.put_pixel(WHITE_PIXEL.0, WHITE_PIXEL.1, image::Rgba([255; 4]));
        let mut labels = HashMap::new();
        for (key, value) in [
            ("menu.singleplayer", "Singleplayer"),
            ("menu.multiplayer", "Multiplayer"),
            ("menu.mods", "Mods and Texture Packs"),
            ("menu.options", "Options..."),
            ("menu.quit", "Quit Game"),
            ("selectWorld.title", "Select World"),
            ("selectWorld.select", "Play Selected World"),
            ("selectWorld.rename", "Rename"),
            ("selectWorld.delete", "Delete"),
            ("selectWorld.create", "Create New World"),
            ("selectWorld.conversion", "Must be converted!"),
            ("gui.cancel", "Cancel"),
        ] {
            labels.insert(key.to_owned(), value.to_owned());
        }
        Self {
            atlas,
            labels,
            glyphs: [Glyph { width: 8 }; 256],
            splash: "missingno".to_owned(),
        }
    }

    fn label<'a>(&'a self, key: &'a str) -> &'a str {
        self.labels.get(key).map(String::as_str).unwrap_or(key)
    }
}

fn blit(destination: &mut image::RgbaImage, source: &image::RgbaImage, at: (u32, u32)) {
    for y in 0..source.height() {
        for x in 0..source.width() {
            destination.put_pixel(at.0 + x, at.1 + y, *source.get_pixel(x, y));
        }
    }
}

fn glyph(font: &image::RgbaImage, character: u8) -> Glyph {
    if character == b' ' {
        return Glyph { width: 4 };
    }
    let x0 = u32::from(character % 16) * 8;
    let y0 = u32::from(character / 16) * 8;
    let right = (0..8)
        .rev()
        .find(|x| (0..8).any(|y| font.get_pixel(x0 + x, y0 + y).0[3] != 0));
    // The native sj constructor leaves i at -1 for a fully transparent cell,
    // then stores i + 2. Such a glyph therefore advances by one pixel.
    let Some(right) = right else {
        return Glyph { width: 1 };
    };
    Glyph {
        width: (right + 2) as u8,
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsParent {
    MainMenu,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    MainMenu,
    WorldList,
    Options(OptionsParent),
    Pause,
    CreateWorld,
}

/// Create World page state plus the folder preview computed by the caller
/// (collision checking touches the filesystem, so it stays out of the draw).
#[derive(Clone, Copy, Debug)]
pub struct CreateWorldView<'a> {
    pub state: &'a create_world_screen::CreateWorldState,
    pub folder: &'a str,
}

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

pub const PAUSE_OPTIONS: u32 = 0;
pub const PAUSE_QUIT: u32 = 1;
pub const PAUSE_BACK: u32 = 4;
pub const PAUSE_ACHIEVEMENTS: u32 = 5;
pub const PAUSE_STATISTICS: u32 = 6;

const BUTTON_TEXT: [f32; 4] = [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0];
const HOVER_TEXT: [f32; 4] = [1.0, 1.0, 160.0 / 255.0, 1.0];
const STATUS_TEXT: [f32; 4] = [1.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];

/// Native `oz.b()` buttons: id, logical rect and label.
fn pause_widgets(layout: Layout) -> Vec<(u32, [f32; 4], &'static str)> {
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

fn rotate_vertices(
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
fn draw_list_overlay(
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

fn inside(point: (f32, f32), x: f32, y: f32, width: f32, height: f32) -> bool {
    (x..x + width).contains(&point.0) && (y..y + height).contains(&point.1)
}

fn solid_quad(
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

fn draw_button(out: &mut Vec<Vertex>, size: (u32, u32), scale: f32, rect: [f32; 4], state: u32) {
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

#[allow(clippy::too_many_arguments)]
fn draw_centered_text(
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
fn shadow_color(color: [f32; 4]) -> [f32; 4] {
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
fn draw_shadowed_text_at(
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

fn text_width(assets: &MenuAssets, text: &str) -> u32 {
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

fn char_to_font_byte(character: char) -> Option<u8> {
    let value = u32::from(character);
    (value < 256).then_some(value as u8)
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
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

fn quad(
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
fn quad_gradient(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn menu_vertices(
        size: (u32, u32),
        layout: Layout,
        assets: &MenuAssets,
        entries: &[beta_viewer::world_select::WorldEntry],
        selected: Option<usize>,
        scroll: f32,
        page: Page,
        cursor: (f32, f32),
    ) -> Vec<Vertex> {
        let create = create_world_screen::CreateWorldState::new();
        vertices(
            size,
            layout,
            assets,
            entries,
            selected,
            scroll,
            page,
            cursor,
            &GameSettings::default(),
            CreateWorldView {
                state: &create,
                folder: "New World",
            },
            "",
        )
    }

    #[test]
    fn splash_resource_matches_java_trim_filter_and_order() {
        let parsed = parse_splashes("  first\r\n\t\r\nsecond  \n third\n");
        assert_eq!(parsed, ["first", "second", "third"]);
        assert_eq!(
            parse_splashes("\u{00a0}kept\u{00a0}\n"),
            ["\u{00a0}kept\u{00a0}"]
        );
        assert_eq!(choose_splash(&[], 42), "missingno");
        // Every seed still selects an in-range line through nextInt.
        for seed in 0..32 {
            assert!(parsed.contains(&choose_splash(&parsed, seed)));
        }
    }

    #[test]
    fn splash_date_overrides_use_native_month_day_contract() {
        assert_eq!(date_override(11, 9), Some("Happy birthday, ez!"));
        assert_eq!(date_override(6, 1), Some("Happy birthday, Notch!"));
        assert_eq!(date_override(12, 24), Some("Merry X-mas!"));
        assert_eq!(date_override(1, 1), Some("Happy new year!"));
        assert_eq!(splash_for_date("random".into(), 2, 29), "random");
    }

    #[test]
    fn local_calendar_output_accepts_only_valid_month_and_day_fields() {
        assert_eq!(parse_month_day("11 09\n"), Some((11, 9)));
        assert_eq!(parse_month_day("6 1"), Some((6, 1)));
        assert_eq!(parse_month_day("13 1"), None);
        assert_eq!(parse_month_day("12 32"), None);
        assert_eq!(parse_month_day("12 24 extra"), None);
        assert_eq!(parse_month_day("not a date"), None);
    }

    #[test]
    fn splash_transform_has_native_anchor_and_bounded_wave() {
        let (anchor, scale) = splash_transform(427, 100, 0);
        // 427 / 2 = 213 with Java int division, then + 90.
        assert_eq!(anchor, [303.0, 70.0]);
        assert!((scale - 1.363_636_4).abs() < 1e-6);
        let (_, peak) = splash_transform(427, 100, 250);
        assert!(peak < scale);
        assert!((splash_scale(100, 750) - peak).abs() < 1e-6);
    }

    #[test]
    fn splash_rotation_uses_native_angle_around_logical_anchor() {
        let mut vertex = Vertex {
            position: [1.0, 0.0],
            uv: [0.0; 2],
            color: [1.0; 4],
        };
        rotate_vertices(
            std::slice::from_mut(&mut vertex),
            (100, 100),
            1.0,
            [50.0, 50.0],
            -std::f32::consts::FRAC_PI_2,
        );
        assert!(vertex.position[0].abs() < 1e-6);
        assert!((vertex.position[1] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn splash_rotation_preserves_pixel_distance_on_widescreen() {
        let mut vertex = Vertex {
            position: [0.25, 0.0],
            uv: [0.0; 2],
            color: [1.0; 4],
        };
        rotate_vertices(
            std::slice::from_mut(&mut vertex),
            (800, 400),
            1.0,
            [400.0, 200.0],
            std::f32::consts::FRAC_PI_2,
        );
        assert!(vertex.position[0].abs() < 1e-6);
        assert!((vertex.position[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn narrow_buttons_crop_texture_from_both_ends() {
        let mut vertices = Vec::new();
        draw_button(&mut vertices, (400, 200), 1.0, [10.0, 20.0, 70.0, 20.0], 1);
        assert_eq!(vertices[0].uv[0], 0.0);
        assert_eq!(vertices[1].uv[0], 35.0 / 512.0);
        assert_eq!(vertices[6].uv[0], 165.0 / 512.0);
        assert_eq!(vertices[7].uv[0], 200.0 / 512.0);
    }

    #[test]
    fn main_menu_draws_splash_after_both_native_logo_quads() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(854, 480, 1);
        let vertices = menu_vertices(
            (854, 480),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::MainMenu,
            (0.0, 0.0),
        );
        let first_yellow = vertices
            .iter()
            .position(|vertex| vertex.color == [1.0, 1.0, 0.0, 1.0])
            .expect("synthetic splash emits yellow glyphs");
        assert!(first_yellow >= 24, "both logo quads precede the splash");
    }

    #[test]
    fn auto_scaled_resolution_matches_pinned_native_profiles_and_resize() {
        for (width, height, scale, logical) in [
            (854, 480, 2, (427, 240)),
            (1280, 720, 3, (427, 240)),
            (1280, 800, 3, (427, 267)),
        ] {
            let layout = Layout::with_gui_scale(width, height, 0);
            assert_eq!(layout.scale, scale);
            assert_eq!((layout.width, layout.height), logical);
        }
        // Native da.f: 640 * 427 / 1280 = 213 (int), and the bottom-left
        // LWJGL mouse y converts back to 120.
        assert_eq!(
            Layout::with_gui_scale(1280, 720, 0).point((640.0, 360.0)),
            (213.0, 120.0)
        );
        for (width, height, setting, scale) in [(854, 480, 1, 1), (1280, 720, 3, 3)] {
            assert_eq!(Layout::with_gui_scale(width, height, setting).scale, scale);
        }
        // Pinned native.tsv row: a fixed Large setting still stops at 2 for
        // 854x480 because scale 3 would be below 320x240.
        let bounded = Layout::with_gui_scale(854, 480, 3);
        assert_eq!(
            (bounded.scale, bounded.width, bounded.height),
            (2, 427, 240)
        );
    }

    #[test]
    fn native_menu_buttons_use_scaled_geometry_and_hover_state() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(1280, 720, 0);
        assert!(layout.singleplayer(640.0 / 3.0, 120.0));
        assert!(!layout.singleplayer(10.0, 10.0));
        assert!(layout.quit(
            layout.width as f32 / 2.0 + 50.0,
            layout.height as f32 / 4.0 + 140.0
        ));
        let vertices = menu_vertices(
            (1280, 720),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::MainMenu,
            (layout.width as f32 / 2.0, 110.0),
        );
        assert!(vertices.len() > 1000);
        // Positions may lie past NDC [-1, 1] (right-edge dirt tile, final
        // copyright glyph); the GPU clips them like native GL instead of
        // the vertices being clamped, which would rescale UVs.
        assert!(
            vertices
                .iter()
                .all(|v| v.position.iter().all(|p| p.is_finite()))
        );
        // The native GUI button texture is sampled in its atlas region.
        assert!(
            vertices
                .iter()
                .any(|v| v.uv[0] >= GUI_ORIGIN.0 as f32 / 512.0
                    && v.uv[1] >= (GUI_ORIGIN.1 + 46) as f32 / 512.0)
        );
    }

    #[test]
    fn native_tiled_menu_background_uses_the_original_tessellator_tint() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(854, 480, 1);
        let vertices = menu_vertices(
            (854, 480),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::MainMenu,
            (0.0, 0.0),
        );
        let expected = [64.0 / 255.0, 64.0 / 255.0, 64.0 / 255.0, 1.0];
        assert!(vertices[..6].iter().all(|vertex| vertex.color == expected));
    }

    #[test]
    fn native_font_draws_full_cell_while_advancing_by_scanned_metrics() {
        let mut assets = MenuAssets::synthetic();
        assets.glyphs[b'A' as usize].width = 5;
        assets.glyphs[b'B' as usize].width = 3;
        let layout = Layout {
            width: 100,
            height: 100,
            scale: 1,
            display_width: 100,
            display_height: 100,
        };
        let mut vertices = Vec::new();
        draw_text(
            &mut vertices,
            (100, 100),
            layout,
            &assets,
            10.0,
            20.0,
            "AB",
            [1.0; 4],
        );
        assert_eq!(vertices.len(), 12);

        let ndc_x = |x: f32| 2.0 * x / 100.0 - 1.0;
        let ndc_y = |y: f32| 1.0 - 2.0 * y / 100.0;
        assert_eq!(vertices[0].position, [ndc_x(10.0), ndc_y(20.0)]);
        assert_eq!(vertices[1].position[0], ndc_x(10.0 + FONT_GLYPH_DRAW_WIDTH));
        assert_eq!(vertices[6].position, [ndc_x(15.0), ndc_y(20.0)]);
        assert_eq!(vertices[7].position[0], ndc_x(15.0 + FONT_GLYPH_DRAW_WIDTH));
        assert_eq!(vertices[0].uv, [264.0 / 512.0, 288.0 / 512.0]);
        assert_eq!(vertices[6].uv, [272.0 / 512.0, 288.0 / 512.0]);
    }

    #[test]
    fn native_centered_text_uses_integer_half_width_for_odd_labels() {
        let mut assets = MenuAssets::synthetic();
        // Reproduce the pinned font metric width that makes the Mods label odd.
        let text = "Mods and Texture Packs";
        assets.glyphs.fill(Glyph { width: 4 });
        assert_eq!(text_width(&assets, text), 88);
        assets.glyphs[b'M' as usize].width = 5;
        assert_eq!(text_width(&assets, text), 89);

        let mut vertices = Vec::new();
        let layout = Layout {
            width: 854,
            height: 480,
            scale: 1,
            display_width: 854,
            display_height: 480,
        };
        draw_centered_text(
            &mut vertices,
            (854, 480),
            layout,
            &assets,
            427.0,
            100.0,
            text,
            [1.0; 4],
            false,
        );
        let expected_x = 427.0 - (89 / 2) as f32;
        let actual_x = (vertices[0].position[0] + 1.0) * 854.0 / 2.0;
        assert_eq!(actual_x, expected_x);
        assert_eq!(expected_x, 383.0);
    }

    #[test]
    fn blank_font_cells_keep_the_native_one_pixel_advance() {
        let blank = image::RgbaImage::new(128, 128);
        assert_eq!(glyph(&blank, b'A').width, 1);
        assert_eq!(glyph(&blank, b' ').width, 4);
    }

    #[test]
    fn main_menu_includes_pinned_version_and_copyright_decorations() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(854, 480, 1);
        let vertices = menu_vertices(
            (854, 480),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::MainMenu,
            (0.0, 0.0),
        );
        let at = |x: f32, y: f32, color: [f32; 4]| {
            let position = [2.0 * x / 854.0 - 1.0, 1.0 - 2.0 * y / 480.0];
            vertices
                .iter()
                .any(|vertex| vertex.position == position && vertex.color == color)
        };
        assert!(at(
            2.0,
            2.0,
            [80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 1.0]
        ));
        assert!(at(
            3.0,
            3.0,
            [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0]
        ));
        let footer_x =
            854.0 - text_width(&assets, "Copyright Mojang AB. Do not distribute.") as f32 - 2.0;
        assert!(at(footer_x, 470.0, [1.0; 4]));
        assert!(at(
            footer_x + 1.0,
            471.0,
            [63.0 / 255.0, 63.0 / 255.0, 63.0 / 255.0, 1.0]
        ));
    }

    #[test]
    fn splash_selection_uses_java_util_random_next_int() {
        // Sequences captured from java.util.Random on the pinned Java 8 JVM.
        let mut random = JavaRandom::new(42);
        let values: Vec<i32> = (0..8).map(|_| random.next_int(100)).collect();
        assert_eq!(values, [30, 63, 48, 84, 70, 25, 5, 18]);
        let mut random = JavaRandom::new(123_456_789);
        let values: Vec<i32> = (0..8).map(|_| random.next_int(37)).collect();
        assert_eq!(values, [33, 6, 21, 35, 32, 9, 0, 10]);
        // Power-of-two and rejection paths stay in range.
        let mut random = JavaRandom::new(7);
        for bound in [1, 2, 4, 8, 16, 3, 37, 226] {
            for _ in 0..64 {
                let value = random.next_int(bound);
                assert!((0..bound).contains(&value));
            }
        }
        let lines: Vec<String> = (0..37).map(|index| format!("line {index}")).collect();
        assert_eq!(choose_splash(&lines, 123_456_789), "line 33");
    }

    #[test]
    fn native_world_rows_format_java_date_and_float_size() {
        // new SimpleDateFormat() with en_US data on Java 8, TZ=UTC.
        assert_eq!(format_last_played(0), "1/1/70 12:00 AM");
        assert_eq!(format_last_played(86_400_000), "1/2/70 12:00 AM");
        assert_eq!(format_last_played(1_292_345_678_000), "12/14/10 4:54 PM");
        assert_eq!(format_last_played(1_700_000_400_000), "11/14/23 10:20 PM");
        assert_eq!(format_last_played(1_700_000_399_000), "11/14/23 10:19 PM");
        // Float.toString((SizeOnDisk / 1024 * 100 / 1024) / 100.0f).
        assert_eq!(format_size_mb(0), "0.0");
        assert_eq!(format_size_mb(1_024), "0.0");
        assert_eq!(format_size_mb(1_048_576), "1.0");
        assert_eq!(format_size_mb(1_536_000), "1.46");
        assert_eq!(format_size_mb(234_567), "0.22");
        assert_eq!(format_size_mb(67_108_864), "64.0");
        assert_eq!(format_size_mb(51_200), "0.04");
        let entry = entry("MenuCurrent", 1_700_000_300_000, 1_536_000, 19132);
        assert_eq!(
            world_summary(&entry),
            "MenuCurrent (11/14/23 10:18 PM, 1.46 MB)"
        );
    }

    fn entry(
        folder: &str,
        last_played: i64,
        size_on_disk: i64,
        version: i32,
    ) -> beta_viewer::world_select::WorldEntry {
        beta_viewer::world_select::WorldEntry {
            folder: folder.into(),
            display_name: folder.into(),
            last_played,
            size_on_disk,
            version,
            spawn: [0, 64, 0],
            regions: vec![],
            launch_reason: None,
            native_visible: true,
            pins: vec![],
        }
    }

    #[test]
    fn world_list_rows_and_native_button_grid_fit_resized_scaled_viewport() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(854, 480, 0);
        let entry = entry("world-a", 4, 0, 19132);
        let scroll = layout.clamp_scroll(0.0, 1);
        assert_eq!(layout.row_at(213.0, 100.0, 1, scroll), Some(0));
        assert_eq!(layout.row_at(31.0, 100.0, 1, scroll), None);
        assert!(layout.select_world(100.0, layout.height as f32 - 48.0));
        assert!(layout.cancel(220.0, layout.height as f32 - 20.0));
        let vertices = menu_vertices(
            (854, 480),
            layout,
            &assets,
            &[entry],
            Some(0),
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        );
        assert!(vertices.len() > 200);
        assert!(vertices.iter().all(|v| {
            v.position
                .iter()
                .all(|p| p.is_finite() && (-1.0..=1.0).contains(p))
        }));
    }

    #[test]
    fn native_layout_uses_java_integer_halves_for_odd_widths() {
        // 427 logical pixels is odd: 427/2 = 213, never 213.5.
        let layout = Layout::with_gui_scale(427, 240, 1);
        assert_eq!(layout.width, 427);
        assert!(layout.singleplayer(213.0, 118.0));
        assert!(layout.singleplayer(113.0, 118.0));
        assert!(!layout.singleplayer(112.0, 118.0));
        // Button hit tests use half-open [x, x+width) ranges.
        assert!(!layout.singleplayer(313.0, 118.0));
        // height / 4 = 60, so the Options/Quit row starts at 192.
        assert!(layout.quit(215.0, 192.0));
        assert!(!layout.quit(215.0, 191.0));
    }

    #[test]
    fn native_mouse_mapping_uses_integer_da_f_arithmetic() {
        let layout = Layout::with_gui_scale(1280, 720, 0);
        assert_eq!(layout.scale, 3);
        // x = mouseX * 427 / 1280; y converts the bottom-left LWJGL mouse.
        assert_eq!(layout.point((640.0, 360.0)), (213.0, 120.0));
        assert_eq!(layout.point((0.0, 0.0)), (0.0, 0.0));
        assert_eq!(layout.point((1279.0, 719.0)), (426.0, 239.0));
        // Not physical / scale: 100 / 3 = 33.33 truncates to 33.
        assert_eq!(layout.point((100.0, 100.0)), (33.0, 33.0));
    }

    #[test]
    fn native_short_list_centers_with_java_truncation_and_clamps_scroll() {
        let layout = Layout::with_gui_scale(427, 240, 1);
        // content 3*36 = 108, viewport 144-4 = 140 -> max = -32 -> /2 = -16.
        assert_eq!(layout.max_scroll(3), -16.0);
        assert_eq!(layout.clamp_scroll(0.0, 3), -16.0);
        // Odd negative maximum truncates toward zero: 36-(145-4) = -105 -> -52.
        let odd = Layout::with_gui_scale(427, 241, 1);
        assert_eq!(odd.max_scroll(1), -52.0);
        // Overflow clamps into [0, max].
        assert_eq!(layout.max_scroll(10), 220.0);
        assert_eq!(layout.clamp_scroll(-5.0, 10), 0.0);
        assert_eq!(layout.clamp_scroll(1000.0, 10), 220.0);
    }

    #[test]
    fn native_row_hitbox_uses_scroll_and_inclusive_horizontal_bounds() {
        let layout = Layout::with_gui_scale(427, 240, 1);
        let scroll = layout.clamp_scroll(0.0, 3); // -16, first row top = 52
        assert_eq!(layout.row_at(213.0, 52.0, 3, scroll), Some(0));
        assert_eq!(layout.row_at(213.0, 87.0, 3, scroll), Some(0));
        assert_eq!(layout.row_at(213.0, 88.0, 3, scroll), Some(1));
        assert_eq!(layout.row_at(103.0, 52.0, 3, scroll), Some(0));
        assert_eq!(layout.row_at(323.0, 52.0, 3, scroll), Some(0));
        assert_eq!(layout.row_at(102.0, 52.0, 3, scroll), None);
        assert_eq!(layout.row_at(324.0, 52.0, 3, scroll), None);
        assert_eq!(layout.row_at(213.0, 31.0, 3, scroll), None);
        assert_eq!(layout.row_at(213.0, 177.0, 3, scroll), None);
        assert_eq!(layout.row_at(213.0, 124.0, 2, scroll), None);
    }

    #[test]
    fn native_list_overlay_tiles_dirt_with_scroll_phase() {
        let mut vertices = Vec::new();
        draw_list_overlay(&mut vertices, (427, 240), 1.0, 100, 32, 100, 5);
        // First texel row is ((32 + 5) mod 32) / 2 = 2.5.
        assert_eq!(vertices[0].uv[1] * 512.0, 2.5);
        assert_eq!(
            vertices[0].color,
            [32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0, 1.0]
        );
        // The 16-texel atlas tile is never sampled outside its own region.
        assert!(
            vertices
                .iter()
                .all(|v| (0.0..=16.0).contains(&(v.uv[1] * 512.0)))
        );

        // A phase near the wrap boundary splits one 32-pixel tile.
        let mut wrapped = Vec::new();
        draw_list_overlay(&mut wrapped, (427, 240), 1.0, 32, 32, 64, 30);
        // v starts at 15 and wraps through 16 -> 0.
        assert!(wrapped.iter().any(|v| v.uv[1] * 512.0 == 15.0));
        assert!(wrapped.iter().any(|v| v.uv[1] * 512.0 == 0.0));
        assert!(
            wrapped
                .iter()
                .all(|v| (0.0..=16.0).contains(&(v.uv[1] * 512.0)))
        );
    }

    #[test]
    fn native_row_text_starts_at_integer_left_edge() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(427, 240, 1);
        let scroll = layout.clamp_scroll(0.0, 1); // -52, row top = 88
        let vertices = menu_vertices(
            (427, 240),
            layout,
            &assets,
            &[entry("World", 0, 0, 19132)],
            None,
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        );
        let ndc = |x: f32, y: f32| [2.0 * x / 427.0 - 1.0, 1.0 - 2.0 * y / 240.0];
        // width/2 - 106 = 107 for the main text, +1 for the native shadow.
        assert!(vertices.iter().any(|v| v.position == ndc(107.0, 89.0)));
        assert!(vertices.iter().any(|v| v.position == ndc(108.0, 90.0)));
        // Summary line is 11 pixels lower.
        assert!(vertices.iter().any(|v| v.position == ndc(107.0, 100.0)));
    }

    #[test]
    fn native_conversion_line_is_drawn_only_for_non_current_versions() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(427, 240, 1);
        let scroll = layout.clamp_scroll(0.0, 1);
        let count = |version: i32| {
            menu_vertices(
                (427, 240),
                layout,
                &assets,
                &[entry("World", 0, 0, version)],
                None,
                scroll,
                Page::WorldList,
                (0.0, 0.0),
            )
            .len()
        };
        // "Must be converted! " is 16 letters + 3 spaces = 19 glyphs, drawn
        // as a shadow pass plus the main pass.
        assert_eq!(count(0) - count(19132), 19 * 6 * 2);
    }

    #[test]
    fn native_selection_outline_is_gray_outer_and_black_inner() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(427, 240, 1);
        let scroll = layout.clamp_scroll(0.0, 1);
        let vertices = menu_vertices(
            (427, 240),
            layout,
            &assets,
            &[entry("World", 0, 0, 19132)],
            Some(0),
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        );
        let ndc_x = |x: f32| 2.0 * x / 427.0 - 1.0;
        let ndc_y = |y: f32| 1.0 - 2.0 * y / 240.0;
        // Row top is 88: outer border spans y 86..122, inner 87..121.
        assert!(vertices.iter().any(|v| v.color
            == [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]
            && v.position == [ndc_x(103.0), ndc_y(86.0)]));
        assert!(
            vertices
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 1.0]
                    && v.position == [ndc_x(104.0), ndc_y(87.0)])
        );
    }

    #[test]
    fn native_scrollbar_and_edge_fades_follow_lg_geometry() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(427, 240, 1);
        let entries: Vec<_> = (0..10)
            .map(|index| entry(&format!("w{index}"), index, 0, 19132))
            .collect();
        let scroll = layout.clamp_scroll(0.0, entries.len());
        let frame = menu_vertices(
            (427, 240),
            layout,
            &assets,
            &entries,
            None,
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        );
        let ndc_x = |x: f32| 2.0 * x / 427.0 - 1.0;
        let ndc_y = |y: f32| 1.0 - 2.0 * y / 240.0;
        // Track: black, x = width/2 + 124 = 337, full viewport 32..176.
        assert!(
            frame
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 1.0]
                    && v.position == [ndc_x(337.0), ndc_y(32.0)])
        );
        // Thumb: gray 0x808080 and light 0xC0C0C0 highlight.
        assert!(frame.iter().any(|v| v.color
            == [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]
            && v.position[0] == ndc_x(337.0)));
        assert!(frame.iter().any(|v| v.color
            == [192.0 / 255.0, 192.0 / 255.0, 192.0 / 255.0, 1.0]
            && v.position[0] == ndc_x(337.0)));
        // Top fade: opaque black at y=32, transparent at y=36.
        assert!(
            frame
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 0.0] && v.position[1] == ndc_y(36.0))
        );
        assert!(
            frame
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 0.0] && v.position[1] == ndc_y(172.0))
        );

        // A short list has no scrollbar.
        let short = menu_vertices(
            (427, 240),
            layout,
            &assets,
            &[entry("only", 0, 0, 19132)],
            None,
            layout.clamp_scroll(0.0, 1),
            Page::WorldList,
            (0.0, 0.0),
        );
        assert!(
            !short
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position[0] == ndc_x(337.0))
        );
    }

    #[test]
    fn native_create_is_always_enabled_and_row_buttons_follow_selection() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(427, 240, 1);
        let scroll = layout.clamp_scroll(0.0, 1);
        let half = (layout.width / 2) as f32;
        // Native button texture state rows: 46 (disabled), 66 (normal).
        let state_of = |selected: Option<usize>, x: f32, y: f32| -> u32 {
            let vertices = menu_vertices(
                (427, 240),
                layout,
                &assets,
                &[entry("World", 0, 0, 19132)],
                selected,
                scroll,
                Page::WorldList,
                (0.0, 0.0),
            );
            let ndc = [2.0 * x / 427.0 - 1.0, 1.0 - 2.0 * y / 240.0];
            let vertex = vertices
                .iter()
                .find(|v| {
                    v.position == ndc && v.uv[0] == 0.0 && v.uv[1] >= GUI_ORIGIN.1 as f32 / 512.0
                })
                .expect("button quad vertex");
            ((vertex.uv[1] * 512.0 - GUI_ORIGIN.1 as f32 - 46.0) / 20.0) as u32
        };
        let top = 240.0 - 52.0;
        let bottom = 240.0 - 28.0;
        assert_eq!(state_of(None, half - 154.0, top), 0); // Play
        assert_eq!(state_of(None, half - 154.0, bottom), 0); // Rename
        assert_eq!(state_of(None, half - 74.0, bottom), 0); // Delete
        assert_eq!(state_of(None, half + 4.0, top), 1); // Create
        assert_eq!(state_of(None, half + 4.0, bottom), 1); // Cancel
        for (x, y) in [
            (half - 154.0, top),
            (half - 154.0, bottom),
            (half - 74.0, bottom),
            (half + 4.0, top),
            (half + 4.0, bottom),
        ] {
            assert_eq!(state_of(Some(0), x, y), 1);
        }
    }

    #[test]
    fn right_edge_quads_keep_unclamped_uv_gradient_for_dirt_and_final_period() {
        // GUI3 last partial dirt tile: logical x 416, width 11 on a
        // 427x240 scaled surface shown at 1280x720 (427*3 = 1281 > 1280).
        // Clamping the right vertex to NDC 1.0 compressed its 5.5-texel UV
        // span and flipped texels at physical x=1265/1271/1277.
        let mut tile = Vec::new();
        quad(
            &mut tile,
            (1280, 720),
            3.0,
            [416.0, 0.0, 11.0, 32.0],
            [0.0, 0.0, 5.5, 16.0],
            [1.0; 4],
        );
        let expected_right = 2.0 * 427.0 * 3.0 / 1280.0 - 1.0;
        assert!(expected_right > 1.0);
        assert!((tile[1].position[0] - expected_right).abs() < 1e-6);
        assert_eq!(tile[1].uv[0] - tile[0].uv[0], 5.5 / 512.0);

        // Copyright final '.' (glyph width 2 from the pinned font): its
        // 7.99-wide quad starts 2 logical px before the right edge and
        // extends past it at GUI2/GUI3. Unclamped, screen-space
        // interpolation still lands physical pixels 1270/1271 (GUI3) and
        // 1016/1017 (GUI2) inside ink texel 0.
        let assets = MenuAssets::synthetic();
        for (size, scale, glyph_x, ink_pixels) in [
            ((1280_u32, 720_u32), 3.0_f32, 423.0_f32, [1270.0, 1271.0]),
            ((1024_u32, 768_u32), 2.0_f32, 508.0_f32, [1016.0, 1017.0]),
        ] {
            let layout = Layout {
                width: (size.0 as f32 / scale) as u32,
                height: (size.1 as f32 / scale) as u32,
                scale: scale as u32,
                display_width: size.0,
                display_height: size.1,
            };
            let mut glyph = Vec::new();
            draw_text(
                &mut glyph, size, layout, &assets, glyph_x, 0.0, ".", [1.0; 4],
            );
            let expected = 2.0 * (glyph_x + FONT_GLYPH_DRAW_WIDTH) * scale / size.0 as f32 - 1.0;
            assert!(expected > 1.0, "period quad extends past the edge");
            assert!((glyph[1].position[0] - expected).abs() < 1e-6);
            assert!((glyph[1].uv[0] - glyph[0].uv[0] - FONT_GLYPH_DRAW_WIDTH / 512.0).abs() < 1e-7);
            for pixel in ink_pixels {
                let fraction = (pixel + 0.5 - glyph_x * scale) / (FONT_GLYPH_DRAW_WIDTH * scale);
                assert!(
                    fraction * FONT_GLYPH_DRAW_WIDTH < 1.0,
                    "pixel {pixel} must sample ink texel 0"
                );
            }
        }
    }

    #[test]
    fn background_tiles_match_one_repeat_quad_at_the_partial_right_tile() {
        // Native one-quad mapping at 1280x720/GUI3: texel =
        // floor(logical_x / 2) mod 16, logical_x = (pixel + 0.5) / 3.
        // The Rust tiles split only at 32-logical repeat boundaries, so the
        // last partial tile (logical x 416, width 11) must carry the same
        // texels as the one quad — including columns 1265/1271/1277.
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(1280, 720, 3);
        let frame = menu_vertices(
            (1280, 720),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::MainMenu,
            (0.0, 0.0),
        );
        // 14 tiles per row (0, 32, ..., 416); the first row's last tile is
        // vertices 78..84, tinted with the native background tint.
        let tile = &frame[78..84];
        let logical_x = |ndc_x: f32| (ndc_x + 1.0) * 1280.0 / 6.0;
        assert_eq!(logical_x(tile[0].position[0]), 416.0);
        assert_eq!(logical_x(tile[1].position[0]), 427.0);
        assert_eq!(tile[0].uv[0], 0.0);
        assert_eq!(tile[1].uv[0] - tile[0].uv[0], 5.5 / 512.0);
        // Derive the sampled texel from the vertices the renderer will
        // actually interpolate, not from a re-derived formula: the GPU walks
        // the UV linearly, atlas px = u * SHEET_SIZE, and the dirt tile is
        // one atlas px per native texel (16 atlas px per 32 logical px), so
        // the native texel is floor(atlas px). It must equal native's
        // one-quad texel floor(logical / 2) — 208 texels (416 logical px)
        // into the row is a whole repeat, so the residues match.
        let u0 = tile[0].uv[0] as f64;
        let u1 = tile[1].uv[0] as f64;
        let sampled_texel = |pixel: u32| -> i64 {
            let logical = (2.0 * pixel as f64 + 1.0) / 6.0;
            let fraction = (logical - 416.0) / 11.0;
            ((u0 + fraction * (u1 - u0)) * SHEET_SIZE as f64).floor() as i64
        };
        for pixel in 1248..1280_u32 {
            assert_eq!(
                sampled_texel(pixel).rem_euclid(16),
                (((2 * pixel + 1) / 12) as i64).rem_euclid(16),
                "physical pixel {pixel}"
            );
        }
        // The three columns the C02 paired report flagged at GUI3: with the
        // old clamped right vertex these sampled a compressed UV and flipped
        // to the wrong texel (native ink was there, Rust drew dirt).
        for (pixel, expected) in [(1265_u32, 2_i64), (1271, 3), (1277, 4)] {
            assert_eq!(
                sampled_texel(pixel).rem_euclid(16),
                expected,
                "flagged dirt column {pixel}"
            );
        }
    }

    #[test]
    fn world_list_hides_native_discarded_rows_and_draws_backup_summary_natively() {
        let assets = MenuAssets::synthetic();
        let layout = Layout::with_gui_scale(1280, 720, 3);

        let mut backup = entry("MenuFallback", 1_700_000_200_000, 345_678, 19132);
        backup.display_name = "Native Backup".into();
        // Internal launch gate only (metadata from level.dat_old).
        backup.launch_reason = Some("level.dat unavailable; metadata from level.dat_old".into());
        let current = entry("MenuCurrent", 1_700_000_300_000, 123_456, 19132);
        let mut invalid = entry("MenuInvalid", 0, 0, 19132);
        invalid.display_name = "Malformed world".into();
        invalid.native_visible = false;
        invalid.launch_reason = Some("neither level.dat nor level.dat_old parses".into());

        assert_eq!(
            world_summary(&backup),
            "MenuFallback (11/14/23 10:16 PM, 0.32 MB)"
        );

        let with_invalid = menu_vertices(
            (1280, 720),
            layout,
            &assets,
            &[current.clone(), backup.clone(), invalid],
            None,
            0.0,
            Page::WorldList,
            (0.0, 0.0),
        );
        let visible_only = menu_vertices(
            (1280, 720),
            layout,
            &assets,
            &[current.clone(), backup.clone()],
            None,
            0.0,
            Page::WorldList,
            (0.0, 0.0),
        );
        // The discarded directory adds no row and does not recenter the
        // listed rows, their overlay phase, or the scrollbar.
        assert_eq!(with_invalid.len(), visible_only.len());
        assert!(
            with_invalid
                .iter()
                .zip(&visible_only)
                .all(|(a, b)| a.position == b.position && a.uv == b.uv && a.color == b.color)
        );

        // A gated backup row draws exactly like a launchable row with the
        // same metadata: native white name + summary, no safety reason text.
        let mut launchable_backup = backup.clone();
        launchable_backup.launch_reason = None;
        let launchable = menu_vertices(
            (1280, 720),
            layout,
            &assets,
            &[current, launchable_backup],
            None,
            0.0,
            Page::WorldList,
            (0.0, 0.0),
        );
        assert_eq!(visible_only.len(), launchable.len());
        assert!(
            visible_only
                .iter()
                .zip(&launchable)
                .all(|(a, b)| a.position == b.position && a.color == b.color)
        );

        // Two rows fit the GUI3 viewport, so there is no scrollbar track
        // at x = width/2 + 124 (logical 337).
        let scrollbar_x = 2.0 * 337.0 * 3.0 / 1280.0 - 1.0;
        assert!(
            !visible_only
                .iter()
                .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position[0] == scrollbar_x)
        );
    }

    #[test]
    fn pause_buttons_match_the_pinned_oz_layout() {
        for (width, height) in [(320, 240), (854, 480)] {
            let layout = Layout {
                width,
                height,
                scale: 1,
                display_width: width,
                display_height: height,
            };
            let half = (width / 2) as f32;
            let quarter = (height / 4) as f32;
            for (id, rect, _) in pause_widgets(layout) {
                assert_eq!(
                    layout.pause_button(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0),
                    Some(id),
                    "{width}x{height} button {id}"
                );
            }
            assert_eq!(layout.pause_button(half, quarter + 60.0), None);
        }
    }

    #[test]
    fn main_menu_options_button_matches_the_pinned_fu_rect() {
        let layout = Layout {
            width: 427,
            height: 240,
            scale: 2,
            display_width: 854,
            display_height: 480,
        };
        assert!(layout.options(213.0 - 51.0, 60.0 + 142.0));
        assert!(!layout.options(213.0 + 51.0, 60.0 + 142.0));
        assert!(layout.quit(213.0 + 51.0, 60.0 + 142.0));
    }

    #[test]
    fn options_page_draws_labels_and_slider_knobs() {
        let assets = MenuAssets::synthetic();
        let layout = Layout {
            width: 427,
            height: 240,
            scale: 1,
            display_width: 427,
            display_height: 240,
        };
        let settings = GameSettings {
            music: 0.25,
            sensitivity: 0.5,
            ..GameSettings::default()
        };
        let vertices = vertices(
            (427, 240),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::Options(OptionsParent::MainMenu),
            (0.0, 0.0),
            &settings,
            CreateWorldView {
                state: &create_world_screen::CreateWorldState::new(),
                folder: "New World",
            },
            "Video Settings is not implemented",
        );
        assert!(!vertices.is_empty());
        // The music knob starts one quarter along the 142-pixel slider track.
        let knob_x = (427 / 2) as f32 - 155.0 + (142.0_f32 * 0.25) as i32 as f32;
        assert!(vertices.iter().any(|vertex| {
            vertex.uv[0] == 0.0
                && vertex.uv[1] == (32.0 + 66.0) / 512.0
                && (vertex.position[0] * 427.0 / 2.0 + 427.0 / 2.0 - knob_x).abs() < 0.01
        }));
    }

    #[test]
    fn create_world_page_draws_pinned_widgets_and_field_text() {
        let assets = MenuAssets::synthetic();
        let layout = Layout {
            width: 427,
            height: 240,
            scale: 1,
            display_width: 427,
            display_height: 240,
        };
        let mut state = create_world_screen::CreateWorldState::new();
        state.name =
            create_world_screen::TextField::new("My World", create_world_screen::NAME_MAX_LENGTH);
        let vertices = vertices(
            (427, 240),
            layout,
            &assets,
            &[],
            None,
            0.0,
            Page::CreateWorld,
            (0.0, 0.0),
            &GameSettings::default(),
            CreateWorldView {
                state: &state,
                folder: "My World",
            },
            "",
        );
        assert!(!vertices.is_empty());
        // Buttons at the native world_create coordinates exist in the atlas
        // region used by `ke`, and the focused name field adds a cursor quad.
        let create = create_world_screen::buttons(427, 240)[0];
        assert!(vertices.iter().any(|v| v.uv[1] >= (32.0 + 46.0) / 512.0));
        assert!(create.contains(create.x + 2.0, create.y + 2.0));
        // The focused field draws the native 1x8 white cursor quad.
        assert!(vertices.chunks(6).any(|quad| {
            quad[0].uv == [511.0 / 512.0, 511.0 / 512.0]
                && ((quad[1].position[0] - quad[0].position[0]) - 2.0 / 427.0).abs() < 1e-6
                && ((quad[0].position[1] - quad[2].position[1]) - 16.0 / 240.0).abs() < 1e-6
        }));
    }

    #[test]
    fn world_list_create_button_hit_test_matches_the_drawn_rect() {
        let layout = Layout {
            width: 427,
            height: 240,
            scale: 1,
            display_width: 427,
            display_height: 240,
        };
        assert!(layout.world_list_create(213.0 + 4.0, 240.0 - 52.0));
        assert!(layout.world_list_create(213.0 + 153.0, 240.0 - 33.0));
        assert!(!layout.world_list_create(213.0 + 3.0, 240.0 - 52.0));
        assert!(!layout.world_list_create(213.0 + 4.0, 240.0 - 53.0));
        // The Play button occupies the left half of the same row.
        assert!(layout.select_world(213.0 - 154.0, 240.0 - 52.0));
        assert!(!layout.world_list_create(213.0 - 154.0, 240.0 - 52.0));
    }
}
