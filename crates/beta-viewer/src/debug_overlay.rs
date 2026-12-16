//! Beta 1.7.3 F3 debug screen, as drawn by `uq.a(FZII)V` offsets 1135..1648.
//!
//! The native screen is gated only by `kv.B` (toggled by F3 while no screen is
//! open) and has eleven lines in this exact order:
//!
//! | # | column | y | color | text |
//! | - | --- | --- | --- | --- |
//! | 0 | left | 2 | `0xFFFFFF` | `Minecraft Beta 1.7.3 (<K>)` |
//! | 1 | left | 12 | `0xFFFFFF` | `Minecraft.o()` |
//! | 2 | left | 22 | `0xFFFFFF` | `Minecraft.p()` |
//! | 3 | left | 32 | `0xFFFFFF` | `Minecraft.r()` |
//! | 4 | left | 42 | `0xFFFFFF` | `Minecraft.q()` |
//! | 5 | right | 2 | `0xE0E0E0` | `Used memory:...` |
//! | 6 | right | 12 | `0xE0E0E0` | `Allocated memory:...` |
//! | 7 | left | 64 | `0xE0E0E0` | `x:<aM>` |
//! | 8 | left | 72 | `0xE0E0E0` | `y:<aN>` |
//! | 9 | left | 80 | `0xE0E0E0` | `z:<aO>` |
//! | 10 | left | 88 | `0xE0E0E0` | `f:<facing>` |
//!
//! Right-aligned x is `qq.a() - sj.a(text) - 2` in logical GUI pixels. Every
//! line uses the shadow variant (`sj.a`): the shadow is drawn at `(x+1, y+1)`
//! with `(color & 0xFF000000) | ((color & 0x00FCFCFC) >> 2)`, then the text.
//! Glyph quads are `(0,0)..(7.99f,7.99f)` of the 128x128 font atlas and each
//! glyph advances by its native char width.
//!
//! Values the viewer cannot model are [`DebugValue::Unavailable`] with a
//! reason and render as `?`; they are never replaced by constants. The
//! b1.7.3 screen has no biome, light, world-time or chunk-coordinate lines, so
//! none are invented. [`process_memory`] is a documented native-process
//! mapping of the JVM heap counters, not JVM heap semantics.

use std::error::Error;
use std::fmt;
use std::time::Instant;

use image::RgbaImage;

/// `0xFFFFFF`: the five white lines.
pub const WHITE: u32 = 0x00FF_FFFF;
/// `0xE0E0E0`: memory and position lines.
pub const GREY: u32 = 0x00E0_E0E0;
/// Native `Minecraft.H > 0` shifts the whole block down by 32 logical pixels.
pub const NATIVE_OFFSET_Y: i32 = 32;
/// Left column x in logical pixels.
pub const LEFT_X: i32 = 2;
/// Right column margin: `x = width - stringWidth - 2`.
pub const RIGHT_MARGIN: i32 = 2;
/// Native `7.99f` glyph quad size in the 8x8 font cell.
pub const GLYPH_SIZE: f32 = 7.99;
/// Native font atlas edge (`uv = pixel / 128.0f`).
pub const FONT_SIZE: f32 = 128.0;
/// Upper bound for one frame's debug vertices (shadow and text).
pub const MAX_VERTICES: usize = 16_384;

/// A native value: either real state or an explicit, documented absence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugValue<T> {
    Known(T),
    Unavailable(&'static str),
}

impl<T> DebugValue<T> {
    #[must_use]
    pub const fn known(value: T) -> Self {
        Self::Known(value)
    }

    #[must_use]
    pub const fn unavailable(reason: &'static str) -> Self {
        Self::Unavailable(reason)
    }

    #[must_use]
    pub const fn value(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unavailable(_) => None,
        }
    }

    #[must_use]
    pub const fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Known(_) => None,
            Self::Unavailable(reason) => Some(reason),
        }
    }

    fn validate(&self, field: &'static str) -> Result<(), DebugError> {
        match self.reason() {
            Some("") => Err(DebugError::EmptyUnavailableReason { field }),
            _ => Ok(()),
        }
    }

    fn display(&self) -> String
    where
        T: fmt::Display,
    {
        match self.value() {
            Some(value) => value.to_string(),
            None => "?".to_owned(),
        }
    }
}

/// A rejected debug state. Nothing is rendered when one is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugError {
    EmptyUnavailableReason { field: &'static str },
    InvalidMemory(MemoryError),
    TooManyVertices { needed: usize, capacity: usize },
}

impl fmt::Display for DebugError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyUnavailableReason { field } => {
                write!(formatter, "{field} is unavailable without a reason")
            }
            Self::InvalidMemory(error) => write!(formatter, "invalid memory snapshot: {error}"),
            Self::TooManyVertices { needed, capacity } => {
                write!(
                    formatter,
                    "{needed} debug vertices exceed the {capacity} capacity"
                )
            }
        }
    }
}

impl Error for DebugError {}

/// Why a memory snapshot cannot be divided like the native `Runtime` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryError {
    MaxNotPositive,
    NegativeTotal,
    NegativeFree,
    FreeExceedsTotal,
}

impl fmt::Display for MemoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::MaxNotPositive => "maxMemory() must be positive (native long division by zero)",
            Self::NegativeTotal => "totalMemory() is negative",
            Self::NegativeFree => "freeMemory() is negative",
            Self::FreeExceedsTotal => "freeMemory() exceeds totalMemory()",
        };
        formatter.write_str(text)
    }
}

impl Error for MemoryError {}

/// `Runtime.maxMemory()/totalMemory()/freeMemory()`, all `long`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryStats {
    pub max: i64,
    pub total: i64,
    pub free: i64,
}

impl MemoryStats {
    #[must_use]
    pub const fn new(max: i64, total: i64, free: i64) -> Self {
        Self { max, total, free }
    }

    /// Native `used = totalMemory() - freeMemory()`.
    #[must_use]
    pub const fn used(self) -> i64 {
        self.total.wrapping_sub(self.free)
    }

    pub fn validate(self) -> Result<(), MemoryError> {
        if self.max <= 0 {
            return Err(MemoryError::MaxNotPositive);
        }
        if self.total < 0 {
            return Err(MemoryError::NegativeTotal);
        }
        if self.free < 0 {
            return Err(MemoryError::NegativeFree);
        }
        if self.free > self.total {
            return Err(MemoryError::FreeExceedsTotal);
        }
        Ok(())
    }

    /// The five appended `long`s, in native order and with Java wrapping.
    pub fn strings(self) -> Result<MemoryStrings, MemoryError> {
        self.validate()?;
        let used = self.used();
        let max_mb = self.max / 1024 / 1024;
        Ok(MemoryStrings {
            used_pct: used.wrapping_mul(100) / self.max,
            used_mb: used / 1024 / 1024,
            max_mb,
            alloc_pct: self.total.wrapping_mul(100) / self.max,
            alloc_mb: self.total / 1024 / 1024,
        })
    }
}

/// The five memory numbers in native append order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryStrings {
    pub used_pct: i64,
    pub used_mb: i64,
    pub max_mb: i64,
    pub alloc_pct: i64,
    pub alloc_mb: i64,
}

/// Native renderer counters read by `n.b()`/`n.c()`.
///
/// The field letters are the obfuscated letters of class `n`; their
/// renderer-internal meaning is not re-derived here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RendererStats {
    pub p: i32,
    pub m: i32,
    pub n: i32,
    pub o: i32,
    pub q: i32,
    pub k: i32,
    pub j: i32,
    pub l: i32,
}

impl RendererStats {
    /// `Minecraft.o()`: `"C:"+P+"/"+M+". F: "+N+", O: "+O+", E: "+Q`.
    #[must_use]
    pub fn counters(&self) -> String {
        format!(
            "C:{}/{}. F: {}, O: {}, E: {}",
            self.p, self.m, self.n, self.o, self.q
        )
    }

    /// `Minecraft.p()`: `"E:"+K+"/"+J+". B: "+L+", I: "+(J-L-K)`.
    #[must_use]
    pub fn more_counters(&self) -> String {
        format!(
            "E:{}/{}. B: {}, I: {}",
            self.k,
            self.j,
            self.l,
            self.j.wrapping_sub(self.l).wrapping_sub(self.k)
        )
    }
}

/// `Minecraft.K`: the once-per-second fps/chunk-update string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionInfo {
    pub fps: DebugValue<i32>,
    pub chunk_updates: DebugValue<i32>,
}

impl VersionInfo {
    /// Native `K = fps + " fps, " + dk.b + " chunk updates"`.
    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "{} fps, {} chunk updates",
            self.fps.display(),
            self.chunk_updates.display()
        )
    }

    fn validate(&self) -> Result<(), DebugError> {
        self.fps.validate("version.fps")?;
        self.chunk_updates.validate("version.chunk_updates")
    }
}

/// Everything the native debug screen reads in one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugState {
    pub version: VersionInfo,
    pub renderer: DebugValue<RendererStats>,
    pub profiler_sections: DebugValue<i32>,
    pub entity_count: DebugValue<i32>,
    pub chunk_provider: DebugValue<String>,
    pub memory: DebugValue<MemoryStats>,
    /// Native `sn.aM/aN/aO`: entity position in doubles.
    pub position: [f64; 3],
    /// Native `sn.aS`: rotation yaw in degrees, a float.
    pub yaw: f32,
    /// Native `Minecraft.H > 0` shifts the block down by 32 pixels.
    pub native_offset: i64,
}

impl DebugState {
    pub fn validate(&self) -> Result<(), DebugError> {
        self.version.validate()?;
        self.renderer.validate("renderer")?;
        self.profiler_sections.validate("profiler_sections")?;
        self.entity_count.validate("entity_count")?;
        self.chunk_provider.validate("chunk_provider")?;
        self.memory.validate("memory")?;
        if let DebugValue::Known(memory) = &self.memory {
            memory.validate().map_err(DebugError::InvalidMemory)?;
        }
        Ok(())
    }

    /// The eleven native lines in draw order. Any invalid state is rejected
    /// before a single line is produced.
    pub fn lines(
        &self,
        viewport: (u32, u32),
        scale: u32,
        metrics: &FontMetrics,
    ) -> Result<Vec<DebugLine>, DebugError> {
        self.validate()?;
        let scale = scale.max(1);
        let width = i32::try_from(viewport.0.div_ceil(scale)).unwrap_or(i32::MAX);
        let offset = if self.native_offset > 0 {
            NATIVE_OFFSET_Y
        } else {
            0
        };
        let memory = match &self.memory {
            DebugValue::Known(memory) => Some(memory.strings().map_err(DebugError::InvalidMemory)?),
            DebugValue::Unavailable(_) => None,
        };
        let memory_text =
            |value: Option<i64>| value.map_or_else(|| "?".to_owned(), |value| value.to_string());
        let renderer_lines = (
            self.renderer.display_with(RendererStats::counters),
            self.renderer.display_with(RendererStats::more_counters),
        );
        let profiler_line = format!(
            "P: {}. T: All:{}",
            self.profiler_sections.display(),
            self.entity_count.display()
        );
        let facing = facing(self.yaw);
        let texts = [
            format!("Minecraft Beta 1.7.3 ({})", self.version.text()),
            renderer_lines.0,
            renderer_lines.1,
            profiler_line,
            self.chunk_provider.display(),
            format!(
                "Used memory:{}% ({}MB) of{}MB",
                memory_text(memory.map(|memory| memory.used_pct)),
                memory_text(memory.map(|memory| memory.used_mb)),
                memory_text(memory.map(|memory| memory.max_mb)),
            ),
            format!(
                "Allocated memory:{}% ({}MB)",
                memory_text(memory.map(|memory| memory.alloc_pct)),
                memory_text(memory.map(|memory| memory.alloc_mb)),
            ),
            format!("x:{}", java_double_to_string(self.position[0])),
            format!("y:{}", java_double_to_string(self.position[1])),
            format!("z:{}", java_double_to_string(self.position[2])),
            format!("f:{facing}"),
        ];
        let mut lines = Vec::with_capacity(texts.len());
        for (order, text) in texts.into_iter().enumerate() {
            let (column, y, color) = match order {
                0..=4 => (Column::Left, [2, 12, 22, 32, 42][order], WHITE),
                5 => (Column::Right, 2, GREY),
                6 => (Column::Right, 12, GREY),
                7 => (Column::Left, 64, GREY),
                8 => (Column::Left, 72, GREY),
                9 => (Column::Left, 80, GREY),
                10 => (Column::Left, 88, GREY),
                _ => unreachable!(),
            };
            let x = match column {
                Column::Left => LEFT_X,
                Column::Right => width - metrics.string_width(&text) - RIGHT_MARGIN,
            };
            lines.push(DebugLine {
                order,
                column,
                x,
                y: y + offset,
                color,
                shadow: true,
                text,
            });
        }
        Ok(lines)
    }
}

impl DebugValue<RendererStats> {
    fn display_with(&self, f: impl Fn(&RendererStats) -> String) -> String {
        match self {
            Self::Known(value) => f(value),
            Self::Unavailable(_) => "?".to_owned(),
        }
    }
}

/// Which column a debug line is anchored to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Left,
    Right,
}

/// One native line: logical GUI position, ARGB color, shadow and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugLine {
    pub order: usize,
    pub column: Column,
    pub x: i32,
    pub y: i32,
    pub color: u32,
    pub shadow: bool,
    pub text: String,
}

/// Native shadow color: `(c & 0xFF000000) | ((c & 0x00FCFCFC) >> 2)`.
#[must_use]
pub const fn shadow_color(color: u32) -> u32 {
    (color & 0xFF00_0000) | ((color & 0x00FC_FCFC) >> 2)
}

/// `in.b(D)I` floor: Java `d2i` saturation then `i - 1` with int wrap.
#[must_use]
pub fn native_floor_double(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) {
        truncated.wrapping_sub(1)
    } else {
        truncated
    }
}

/// Native `f:` value: `in.b((double)(yaw*4.0f/360.0f)+0.5d) & 3`.
#[must_use]
pub fn facing(yaw: f32) -> i32 {
    let scaled = yaw * 4.0;
    let scaled = scaled / 360.0;
    native_floor_double(f64::from(scaled) + 0.5) & 3
}

/// Java `Double.toString` presentation of the shortest round-trip digits.
///
/// Rust's `Display` supplies the shortest digits that round-trip; this
/// function only re-formats them exactly like `Double.toString`: plain
/// notation for `1e-3 <= |v| < 1e7`, `d.dddE<exp>` otherwise, at least one
/// fractional digit, `NaN`/`Infinity`/`-Infinity` and signed zero.
///
/// The pinned JDK 17 `FloatingDecimal` is not always shortest (for example
/// `4.9E-324` for the minimum subnormal); this follows the `Double.toString`
/// specification instead, and the pinned corpus excludes the known divergent
/// values. Player positions are never subnormal.
#[must_use]
pub fn java_double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == f64::INFINITY {
        return "Infinity".to_owned();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".to_owned();
    }
    let negative = value.is_sign_negative();
    let magnitude = value.abs();
    if magnitude == 0.0 {
        return if negative { "-0.0" } else { "0.0" }.to_owned();
    }
    let shortest = format!("{magnitude}");
    let (digits, exponent) = shortest_digits(&shortest);
    let mut text = if (-3..7).contains(&exponent) {
        if exponent >= 0 {
            let split = usize::try_from(exponent + 1).expect("positive exponent fits");
            if digits.len() <= split {
                format!("{digits}{}.0", "0".repeat(split - digits.len()))
            } else {
                format!("{}.{}", &digits[..split], &digits[split..])
            }
        } else {
            let zeros = "0".repeat(usize::try_from(-exponent - 1).expect("magnitude"));
            format!("0.{zeros}{digits}")
        }
    } else {
        let fraction = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!("{}.{fraction}E{exponent}", &digits[..1])
    };
    if negative {
        text.insert(0, '-');
    }
    text
}

/// Shortest digits and the exponent `k` with `value = d1.d2... * 10^k`.
fn shortest_digits(positional: &str) -> (String, i32) {
    let (integer, fraction) = positional.split_once('.').unwrap_or((positional, ""));
    let raw = format!("{integer}{fraction}");
    let lead = raw.bytes().position(|byte| byte != b'0').unwrap_or(0);
    let digits = raw[lead..].trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let exponent = i32::try_from(integer.len()).expect("string length")
        - 1
        - i32::try_from(lead).expect("string length");
    (digits.to_owned(), exponent)
}

/// Native font metrics: per-cell widths of `font/default.png`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontMetrics {
    widths: [u8; 256],
}

impl FontMetrics {
    /// Native `sj` constructor scan: space is 4, otherwise the rightmost
    /// column with a non-transparent pixel plus 2, or 1 when fully empty.
    #[must_use]
    pub fn from_atlas(font: &RgbaImage) -> Self {
        let mut widths = [1_u8; 256];
        for (code, width) in widths.iter_mut().enumerate() {
            if code == 32 {
                *width = 4;
                continue;
            }
            let x0 = (code % 16) as u32 * 8;
            let y0 = (code / 16) as u32 * 8;
            let right = (0..8)
                .rev()
                .find(|&x| (0..8).any(|y| font.get_pixel(x0 + x, y0 + y).0[3] != 0));
            *width = right.map_or(1, |x| (x + 2) as u8);
        }
        Self { widths }
    }

    #[cfg(test)]
    #[must_use]
    pub const fn from_widths(widths: [u8; 256]) -> Self {
        Self { widths }
    }

    /// Advance for one character. The debug screen only emits printable
    /// ASCII, which the audit proves is in `fp.a`; the native table indexes
    /// those at their own code, so no other character advances here.
    #[must_use]
    pub fn glyph_width(&self, character: char) -> i32 {
        let code = character as u32;
        if (32..=126).contains(&code) {
            i32::from(self.widths[code as usize])
        } else {
            0
        }
    }

    /// Native `sj.a(String)`: sum advances, skipping `§` and the next char.
    #[must_use]
    pub fn string_width(&self, text: &str) -> i32 {
        let mut total = 0;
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
            total += self.glyph_width(character);
        }
        total
    }
}

/// One text vertex in the 28-byte `vs_hud_cube` layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DebugVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 3],
}

/// Native quad-to-triangle expansion of the Tessellator.
const QUAD_TRIANGLES: [usize; 6] = [0, 1, 2, 0, 2, 3];

fn rgb(color: u32) -> [f32; 3] {
    [
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    ]
}

/// Append one native glyph run at physical `(x, y)`.
///
/// Corner order is the native display list: bottom-left, bottom-right,
/// top-right, top-left, expanded as `(0,1,2)` and `(0,2,3)`.
fn text_vertices(
    out: &mut Vec<DebugVertex>,
    text: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: [f32; 3],
    metrics: &FontMetrics,
) {
    let size = GLYPH_SIZE * scale;
    let mut cursor = x;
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
        let advance = metrics.glyph_width(character);
        if advance == 0 {
            continue;
        }
        let code = character as usize;
        let cell_x = (code % 16) as f32 * 8.0;
        let cell_y = (code / 16) as f32 * 8.0;
        let u0 = cell_x / FONT_SIZE;
        let v0 = cell_y / FONT_SIZE;
        let u1 = (cell_x + GLYPH_SIZE) / FONT_SIZE;
        let v1 = (cell_y + GLYPH_SIZE) / FONT_SIZE;
        let corners = [
            ([cursor, y + size], [u0, v1]),
            ([cursor + size, y + size], [u1, v1]),
            ([cursor + size, y], [u1, v0]),
            ([cursor, y], [u0, v0]),
        ];
        for index in QUAD_TRIANGLES {
            let (position, uv) = corners[index];
            out.push(DebugVertex {
                position,
                uv,
                color,
            });
        }
        cursor += advance as f32 * scale;
    }
}

/// Every debug vertex for one frame, in native line order with each line's
/// shadow quads before its text quads. Invalid state is rejected atomically.
pub fn overlay_vertices(
    state: &DebugState,
    viewport: (u32, u32),
    scale: u32,
    metrics: &FontMetrics,
) -> Result<Vec<DebugVertex>, DebugError> {
    let lines = state.lines(viewport, scale, metrics)?;
    let scale = scale.max(1) as f32;
    let mut vertices = Vec::new();
    for line in &lines {
        let x = line.x as f32 * scale;
        let y = line.y as f32 * scale;
        let shadow = shadow_color(line.color);
        if line.shadow {
            text_vertices(
                &mut vertices,
                &line.text,
                x + scale,
                y + scale,
                scale,
                rgb(shadow),
                metrics,
            );
        }
        text_vertices(
            &mut vertices,
            &line.text,
            x,
            y,
            scale,
            rgb(line.color),
            metrics,
        );
        if vertices.len() > MAX_VERTICES {
            return Err(DebugError::TooManyVertices {
                needed: vertices.len(),
                capacity: MAX_VERTICES,
            });
        }
    }
    Ok(vertices)
}

/// Native fps counter: one update per 1000 ms, then the window base advances.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FpsCounter {
    frames: i32,
    fps: i32,
    window_start_ms: Option<u64>,
}

impl FpsCounter {
    /// Count one rendered frame at `now_ms` and return the current fps.
    pub fn observe(&mut self, now_ms: u64) -> i32 {
        let start = *self.window_start_ms.get_or_insert(now_ms);
        self.frames = self.frames.wrapping_add(1);
        if now_ms.saturating_sub(start) >= 1000 {
            self.fps = self.frames;
            self.frames = 0;
            self.window_start_ms = Some(start.saturating_add(1000));
        }
        self.fps
    }
}

/// Toggle state and fps clock of the running viewer.
///
/// The viewer event loop is single-threaded, so this lives in thread-local
/// storage instead of `App`, exactly like the accepted `chunk_window` state:
/// it keeps the wiring out of `scene_loader.rs` (owned elsewhere).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugOverlay {
    enabled: bool,
    fps: FpsCounter,
    clock: Option<Instant>,
}

impl DebugOverlay {
    /// Native `kv.B` starts false: the overlay is disabled by default.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            enabled: false,
            fps: FpsCounter {
                frames: 0,
                fps: 0,
                window_start_ms: None,
            },
            clock: None,
        }
    }

    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// F3: flip the gate and return the new state.
    pub const fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    /// Count one rendered frame and return the current fps.
    pub fn observe_frame(&mut self, now: Instant) -> i32 {
        let origin = *self.clock.get_or_insert(now);
        let elapsed =
            u64::try_from(now.saturating_duration_since(origin).as_millis()).unwrap_or(u64::MAX);
        self.fps.observe(elapsed)
    }
}

thread_local! {
    static OVERLAY: std::cell::Cell<DebugOverlay> = const { std::cell::Cell::new(DebugOverlay::new()) };
}

fn with_overlay<R>(f: impl FnOnce(&mut DebugOverlay) -> R) -> R {
    OVERLAY.with(|cell| {
        let mut overlay = cell.get();
        let result = f(&mut overlay);
        cell.set(overlay);
        result
    })
}

/// Current F3 gate (`kv.B`).
#[must_use]
pub fn is_enabled() -> bool {
    with_overlay(|overlay| overlay.enabled())
}

/// F3 toggle of the running viewer; returns the new gate.
pub fn toggle() -> bool {
    with_overlay(DebugOverlay::toggle)
}

/// Count one rendered frame of the running viewer; returns the current fps.
pub fn observe_frame() -> i32 {
    with_overlay(|overlay| overlay.observe_frame(Instant::now()))
}

/// Forget the F3 gate and fps clock (tests and a fresh world).
#[cfg(test)]
pub fn reset_runtime() {
    with_overlay(|overlay| *overlay = DebugOverlay::new());
}

/// Real native-process memory for the two memory lines.
///
/// This is a documented viewer mapping, not JVM heap semantics:
/// `max` is the machine's `MemTotal`, `total` is this process's resident set
/// (`VmRSS`) and `free` is 0 because resident memory is by definition in use.
/// The native screen reports `Runtime.maxMemory()/totalMemory()/freeMemory()`;
/// those JVM counters do not exist in a native process. `None` when `/proc`
/// is unavailable (non-Linux) or the resident set exceeds `MemTotal`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn process_memory() -> Option<MemoryStats> {
    fn kib(text: &str, key: &str) -> Option<i64> {
        text.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next() == Some(key) {
                fields.next()?.parse().ok()
            } else {
                None
            }
        })
    }
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let max = kib(&meminfo, "MemTotal:")?.checked_mul(1024)?;
    let total = kib(&status, "VmRSS:")?.checked_mul(1024)?;
    // The resident set can transiently exceed MemTotal in a namespaced
    // sandbox; that is not a valid snapshot, so report it as unavailable.
    if total > max {
        return None;
    }
    Some(MemoryStats::new(max, total, 0))
}

/// See the Linux implementation; other platforms have no mapped counters.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn process_memory() -> Option<MemoryStats> {
    None
}

#[cfg(test)]
mod tests {
    use std::mem::{align_of, offset_of, size_of};

    use super::*;

    const LINES: &str = include_str!("../../../tests/fixtures/f3_p4c/lines.tsv");
    const VALUES: &str = include_str!("../../../tests/fixtures/f3_p4c/values.tsv");
    const FACING: &str = include_str!("../../../tests/fixtures/f3_p4c/facing.tsv");
    const FORMATS: &str = include_str!("../../../tests/fixtures/f3_p4c/formats.tsv");
    const FONT: &str = include_str!("../../../tests/fixtures/f3_p4c/font.tsv");

    fn data_rows(text: &str, header: usize) -> Vec<&str> {
        text.lines().skip(header).collect()
    }

    fn hex8(field: &str) -> u32 {
        assert_eq!(field.len(), 8, "8 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "lowercase hex in {field:?}"
        );
        u32::from_str_radix(field, 16).expect("hex")
    }

    fn hex16(field: &str) -> u64 {
        assert_eq!(field.len(), 16, "16 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "lowercase hex in {field:?}"
        );
        u64::from_str_radix(field, 16).expect("hex")
    }

    fn pinned_widths() -> FontMetrics {
        let mut widths = [0_u8; 256];
        for (index, row) in data_rows(FONT, 3).iter().enumerate() {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 3);
            assert_eq!(fields[0].parse::<usize>().unwrap(), index);
            widths[index] = fields[1].parse().unwrap();
        }
        FontMetrics::from_widths(widths)
    }

    fn synthetic_state() -> DebugState {
        DebugState {
            version: VersionInfo {
                fps: DebugValue::known(60),
                chunk_updates: DebugValue::known(3),
            },
            renderer: DebugValue::known(RendererStats {
                p: 1,
                m: 2,
                n: 3,
                o: 4,
                q: 5,
                k: 6,
                j: 7,
                l: 8,
            }),
            profiler_sections: DebugValue::known(9),
            entity_count: DebugValue::known(10),
            chunk_provider: DebugValue::known("ChunkCache:25".to_owned()),
            memory: DebugValue::known(MemoryStats::new(64 << 20, 32 << 20, 8 << 20)),
            position: [1.5, 64.0, -2.25],
            yaw: 90.0,
            native_offset: 0,
        }
    }

    /// Expected substitution of every `values.tsv` placeholder for
    /// [`synthetic_state`], pinned independently of the model code.
    fn pinned_substitutions() -> Vec<(&'static str, &'static str)> {
        vec![
            ("K", "60 fps, 3 chunk updates"),
            ("o", "C:1/2. F: 3, O: 4, E: 5"),
            ("p", "E:6/7. B: 8, I: -7"),
            ("r", "P: 9. T: All:10"),
            ("q", "ChunkCache:25"),
            ("used_pct", "37"),
            ("used_mb", "24"),
            ("max_mb", "64"),
            ("alloc_pct", "50"),
            ("alloc_mb", "32"),
            ("pos_x", "1.5"),
            ("pos_y", "64.0"),
            ("pos_z", "-2.25"),
            ("facing", "1"),
        ]
    }

    #[test]
    fn every_pinned_format_row_matches_java() {
        let mut doubles = 0;
        for row in data_rows(FORMATS, 3) {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 3, "{row:?}");
            let (kind, bits, text) = (fields[0], fields[1], fields[2]);
            let rendered = match kind {
                "f64" => {
                    doubles += 1;
                    java_double_to_string(f64::from_bits(hex16(bits)))
                }
                "i32" => (hex8(bits) as i32).to_string(),
                "i64" => (hex16(bits) as i64).to_string(),
                other => panic!("unexpected kind {other:?}"),
            };
            assert_eq!(rendered, text, "{kind} {bits}");
        }
        assert_eq!(doubles, 26, "pinned f64 rows");
    }

    #[test]
    fn every_pinned_facing_row_matches_native_order() {
        for row in data_rows(FACING, 3) {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 2);
            let yaw = f32::from_bits(hex8(fields[0]));
            assert_eq!(facing(yaw), fields[1].parse::<i32>().unwrap(), "{yaw}");
        }
    }

    #[test]
    fn facing_uses_f32_then_f64_order() {
        // 90 * 4 / 360 is exact in f32; 0.5 is added in f64.
        assert_eq!(facing(90.0), 1);
        assert_eq!(facing(180.0), 2);
        assert_eq!(facing(270.0), 3);
        assert_eq!(facing(-90.0), 3);
        assert_eq!(facing(-0.0), 0);
        assert_eq!(facing(f32::NAN), 0);
        assert_eq!(facing(f32::INFINITY), 3);
        assert_eq!(facing(f32::NEG_INFINITY), 3);
    }

    #[test]
    fn lines_match_every_pinned_template() {
        let metrics = pinned_widths();
        let state = synthetic_state();
        let lines = state.lines((854, 480), 1, &metrics).unwrap();
        assert_eq!(lines.len(), 11);
        let substitutions = pinned_substitutions();
        for (index, row) in data_rows(LINES, 3).iter().enumerate() {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 7, "{row:?}");
            assert_eq!(fields[0].parse::<usize>().unwrap(), index);
            let mut expected = fields[6].to_owned();
            for (name, value) in &substitutions {
                expected = expected.replace(&format!("{{{name}}}"), value);
            }
            let line = &lines[index];
            assert_eq!(line.order, index);
            assert_eq!(line.text, expected, "line {index}");
            assert_eq!(line.column == Column::Right, fields[1] == "right");
            assert_eq!(line.y, fields[2].parse::<i32>().unwrap());
            assert_eq!(line.color, fields[4].parse::<u32>().unwrap());
            assert_eq!(line.shadow, fields[5] == "1");
            let x = if fields[3] == "2" {
                2
            } else {
                let margin: i32 = fields[3].strip_prefix("right:").unwrap().parse().unwrap();
                854 - metrics.string_width(&line.text) - margin
            };
            assert_eq!(line.x, x, "line {index} x");
        }
    }

    #[test]
    fn every_template_placeholder_is_declared_in_values() {
        let declared: Vec<&str> = data_rows(VALUES, 2)
            .iter()
            .map(|row| row.split('\t').next().unwrap())
            .collect();
        for row in data_rows(LINES, 3) {
            let template = row.split('\t').nth(6).unwrap();
            for name in template
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            {
                assert!(declared.contains(&name), "{name} is not in values.tsv");
            }
        }
    }

    #[test]
    fn right_column_is_the_text_width_away_from_the_edge() {
        let metrics = pinned_widths();
        let state = synthetic_state();
        let lines = state.lines((320, 240), 1, &metrics).unwrap();
        for line in lines.iter().filter(|line| line.column == Column::Right) {
            assert_eq!(line.x, 320 - metrics.string_width(&line.text) - 2);
        }
        // A wider viewport moves the right column further right.
        let wider = state.lines((854, 480), 1, &metrics).unwrap();
        assert_eq!(
            wider[5].x - lines[5].x,
            854 - 320,
            "right alignment follows qq.a()"
        );
    }

    #[test]
    fn native_offset_shifts_every_line_by_thirty_two() {
        let metrics = pinned_widths();
        let mut state = synthetic_state();
        let base = state.lines((854, 480), 1, &metrics).unwrap();
        state.native_offset = 1;
        let shifted = state.lines((854, 480), 1, &metrics).unwrap();
        for (before, after) in base.iter().zip(&shifted) {
            assert_eq!(after.y, before.y + 32);
        }
        state.native_offset = -1;
        let negative = state.lines((854, 480), 1, &metrics).unwrap();
        assert_eq!(negative[0].y, base[0].y, "only H > 0 shifts");
    }

    #[test]
    fn shadow_colors_are_native() {
        assert_eq!(shadow_color(0x00FF_FFFF), 0x003F_3F3F);
        assert_eq!(shadow_color(0x00E0_E0E0), 0x0038_3838);
    }

    #[test]
    fn debug_vertex_matches_the_28_byte_hud_cube_layout() {
        assert_eq!(size_of::<DebugVertex>(), 28);
        assert_eq!(align_of::<DebugVertex>(), 4);
        assert_eq!(offset_of!(DebugVertex, position), 0);
        assert_eq!(offset_of!(DebugVertex, uv), 8);
        assert_eq!(offset_of!(DebugVertex, color), 16);
        let vertex = DebugVertex {
            position: [1.0, 2.0],
            uv: [3.0, 4.0],
            color: [5.0, 6.0, 7.0],
        };
        assert_eq!(
            bytemuck::from_bytes::<DebugVertex>(bytemuck::bytes_of(&vertex)),
            &vertex
        );
    }

    #[test]
    fn glyph_vertices_follow_the_native_display_list() {
        let metrics = pinned_widths();
        let mut vertices = Vec::new();
        text_vertices(
            &mut vertices,
            "A",
            10.0,
            20.0,
            2.0,
            [1.0, 1.0, 1.0],
            &metrics,
        );
        assert_eq!(vertices.len(), 6);
        let size = GLYPH_SIZE * 2.0;
        let width = metrics.glyph_width('A') as f32;
        assert_eq!(vertices[0].position, [10.0, 20.0 + size]);
        assert_eq!(vertices[1].position, [10.0 + size, 20.0 + size]);
        assert_eq!(vertices[2].position, [10.0 + size, 20.0]);
        assert_eq!(vertices[3], vertices[0]);
        assert_eq!(vertices[4], vertices[2]);
        assert_eq!(vertices[5].position, [10.0, 20.0]);
        assert_eq!(vertices[0].uv[1], (32.0 + GLYPH_SIZE) / FONT_SIZE);
        assert_eq!(vertices[5].uv, [8.0 / FONT_SIZE, 32.0 / FONT_SIZE]);
        assert_eq!(vertices[0].color, [1.0; 3]);
        // The next glyph starts one native advance later.
        let mut next = Vec::new();
        text_vertices(&mut next, "AB", 0.0, 0.0, 1.0, [0.0; 3], &metrics);
        assert_eq!(next[6].position[0], width);
    }

    #[test]
    fn overlay_vertices_are_shadow_then_text_per_line() {
        let metrics = pinned_widths();
        let state = synthetic_state();
        let vertices = overlay_vertices(&state, (854, 480), 1, &metrics).unwrap();
        let lines = state.lines((854, 480), 1, &metrics).unwrap();
        let expected: usize = lines
            .iter()
            .map(|line| 12 * line.text.chars().filter(|c| *c != '\u{a7}').count())
            .sum();
        assert_eq!(vertices.len(), expected);
        // Shadow quads of line 0 come first, at (+1,+1), then the white text.
        let first_text = &lines[0].text;
        let first_chars = first_text
            .chars()
            .filter(|c| metrics.glyph_width(*c) > 0)
            .count();
        assert_eq!(vertices[0].position, [3.0, 3.0 + GLYPH_SIZE]);
        assert_eq!(vertices[0].color, rgb(shadow_color(WHITE)));
        assert_eq!(vertices[first_chars * 6].position, [2.0, 2.0 + GLYPH_SIZE]);
        assert_eq!(vertices[first_chars * 6].color, rgb(WHITE));
    }

    #[test]
    fn unavailable_values_are_explicit_and_never_invented() {
        let metrics = pinned_widths();
        let mut state = synthetic_state();
        state.renderer = DebugValue::unavailable("no renderer counters");
        state.profiler_sections = DebugValue::unavailable("no profiler");
        state.entity_count = DebugValue::unavailable("no entity count");
        state.chunk_provider = DebugValue::unavailable("no provider");
        state.memory = DebugValue::unavailable("no heap");
        state.version.chunk_updates = DebugValue::unavailable("no chunk updates");
        let lines = state.lines((854, 480), 1, &metrics).unwrap();
        assert_eq!(
            lines[0].text,
            "Minecraft Beta 1.7.3 (60 fps, ? chunk updates)"
        );
        assert_eq!(lines[1].text, "?");
        assert_eq!(lines[2].text, "?");
        assert_eq!(lines[3].text, "P: ?. T: All:?");
        assert_eq!(lines[4].text, "?");
        assert_eq!(lines[5].text, "Used memory:?% (?MB) of?MB");
        assert_eq!(lines[6].text, "Allocated memory:?% (?MB)");
        // Position and facing still come from real state.
        assert_eq!(lines[7].text, "x:1.5");
        assert_eq!(lines[10].text, "f:1");
    }

    #[test]
    fn invalid_memory_is_rejected_atomically() {
        let metrics = pinned_widths();
        let state = synthetic_state();
        let mut overlay = DebugOverlay::new();
        overlay.toggle();
        let good = overlay.enabled();
        assert!(good);
        for memory in [
            MemoryStats::new(0, 1, 0),
            MemoryStats::new(-1, 1, 0),
            MemoryStats::new(10, -1, 0),
            MemoryStats::new(10, 1, -1),
            MemoryStats::new(10, 1, 2),
        ] {
            let mut invalid = state.clone();
            invalid.memory = DebugValue::known(memory);
            let error = invalid.lines((854, 480), 1, &metrics).unwrap_err();
            assert!(matches!(error, DebugError::InvalidMemory(_)), "{memory:?}");
            assert!(overlay_vertices(&invalid, (854, 480), 1, &metrics).is_err());
        }
        // Zero max is the native long-division-by-zero case.
        assert_eq!(
            MemoryStats::new(0, 0, 0).strings(),
            Err(MemoryError::MaxNotPositive)
        );
        let strings = MemoryStats::new(64 << 20, 32 << 20, 8 << 20)
            .strings()
            .unwrap();
        assert_eq!(
            strings,
            MemoryStrings {
                used_pct: 37,
                used_mb: 24,
                max_mb: 64,
                alloc_pct: 50,
                alloc_mb: 32,
            }
        );
    }

    #[test]
    fn empty_unavailable_reason_is_rejected() {
        let mut state = synthetic_state();
        state.chunk_provider = DebugValue::unavailable("");
        let error = state.lines((854, 480), 1, &pinned_widths()).unwrap_err();
        assert_eq!(
            error,
            DebugError::EmptyUnavailableReason {
                field: "chunk_provider"
            }
        );
    }

    #[test]
    fn overlay_is_disabled_by_default() {
        let mut overlay = DebugOverlay::new();
        assert!(!overlay.enabled());
        assert!(overlay.toggle());
        assert!(overlay.enabled());
        assert!(!overlay.toggle());
        assert!(!overlay.enabled());
    }

    #[test]
    fn fps_counter_updates_once_per_second() {
        let mut counter = FpsCounter::default();
        assert_eq!(counter.observe(0), 0);
        for frame in 1..=59 {
            assert_eq!(counter.observe(frame * 16), 0, "first second is not over");
        }
        assert_eq!(counter.observe(1000), 61);
        assert_eq!(counter.observe(1001), 61, "kept until the next window");
        for frame in 0..30 {
            counter.observe(1016 + frame * 16);
        }
        assert_eq!(counter.observe(2000), 32);
    }

    #[test]
    fn overlay_toggle_is_thread_local_and_resettable() {
        reset_runtime();
        assert!(!is_enabled());
        assert!(toggle());
        assert!(is_enabled());
        reset_runtime();
        assert!(!is_enabled());
    }

    fn local_client_jar() -> Option<std::path::PathBuf> {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(manifest.join("../../config/local.toml")).ok()?;
        let mut in_paths = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_paths = line == "[paths]";
                continue;
            }
            if in_paths
                && let Some((key, value)) = line.split_once('=')
                && key.trim() == "client_jar"
            {
                let path = std::path::PathBuf::from(value.trim().trim_matches('"'));
                let path = if path.is_absolute() {
                    path
                } else {
                    manifest.join("../..").join(path)
                };
                return path.is_file().then_some(path);
            }
        }
        None
    }

    #[test]
    fn font_widths_from_the_pinned_atlas_match_the_fixture_or_skip_without_jar() {
        let Some(jar) = local_client_jar() else {
            eprintln!("skip: local pinned client JAR is not available");
            return;
        };
        let atlas: RgbaImage = crate::hud::load_font_atlas(&jar).unwrap();
        assert_eq!(FontMetrics::from_atlas(&atlas), pinned_widths());
    }

    #[test]
    fn process_memory_is_a_valid_snapshot_when_available() {
        if let Some(memory) = process_memory() {
            memory.validate().unwrap();
            assert!(memory.max > 0);
            assert!(memory.total > 0);
            assert_eq!(memory.free, 0);
            assert!(memory.used() <= memory.max);
        }
    }
}
