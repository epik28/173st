//! Beta 1.7.3 chat HUD (P4b): bounded history, fade and the input line.
//!
//! Every rule here is bytecode-derived from the pinned client JAR and pinned
//! by `tests/fixtures/chat_p4b/`:
//!
//! * history (`uq`, GuiIngame): `addChatMessage` measures with `sj.a(String)`
//!   and splits at a width of 320; each segment is inserted at list index 0
//!   (`sw`) and the list is trimmed to 50 from the end. The overlay draws the
//!   first 10 lines (20 while the chat screen is open) at
//!   `y = height - 48 - 9*i`, fading with `alpha = (int)(255.0d * d*d)` where
//!   `d = clamp((1.0d - age/200.0d) * 10.0d, 0, 1)`, skipping lines with
//!   `age >= 200` unless the screen is open.
//! * input (`gc`, GuiChat): a 100 UTF-16-unit message, blink `(i/6)%2`, Enter
//!   trims and closes, Escape closes, Backspace removes one UTF-16 unit.
//!
//! The native input field has no cursor: it appends and removes the last code
//! unit. The cursor, arrows, Home/End, Delete and paste are viewer extensions
//! documented on [`ChatInput`]. Commands are never executed: the pinned
//! `Minecraft.b(String)` always returns false and `dc.a(String)` is empty.

pub const MAX_HISTORY: usize = 50;
pub const WRAP_WIDTH: i32 = 320;
pub const LINE_HEIGHT: i32 = 9;
pub const MAX_VISIBLE_CLOSED: usize = 10;
pub const MAX_VISIBLE_OPEN: usize = 20;
pub const CHAT_BOTTOM_OFFSET: i32 = 48;
pub const MAX_MESSAGE_LENGTH: usize = 100;
pub const INPUT_TEXT_COLOR: u32 = 0x00E0_E0E0;
pub const INPUT_BACKGROUND: u32 = 0x8000_0000;
pub const FONT_ATLAS_SIZE: u32 = 128;
pub const GLYPH_SIZE: f32 = 7.99;

/// Native `sj` glyph widths: one advance per font-atlas cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontMetrics {
    widths: [u8; 256],
}

impl FontMetrics {
    /// Scan the pinned 128x128 font atlas exactly like the native `sj`
    /// constructor: rightmost column of the 8x8 cell with a non-transparent
    /// pixel, advance `column + 2`; space is fixed to 4 and a fully
    /// transparent cell advances by 1.
    pub fn from_atlas(atlas: &image::RgbaImage) -> Self {
        assert_eq!(
            atlas.dimensions(),
            (FONT_ATLAS_SIZE, FONT_ATLAS_SIZE),
            "native font atlas is 128x128"
        );
        let mut widths = [0_u8; 256];
        for (cell, width) in widths.iter_mut().enumerate() {
            let column = (cell % 16) as u32;
            let row = (cell / 16) as u32;
            let mut x = 7_i32;
            while x >= 0 {
                let opaque =
                    (0..8).any(|y| atlas.get_pixel(column * 8 + x as u32, row * 8 + y).0[3] > 0);
                if opaque {
                    break;
                }
                x -= 1;
            }
            if cell == 32 {
                x = 2;
            }
            *width = (x + 2) as u8;
        }
        Self { widths }
    }

    /// Metrics from a pinned width table (used by the fixture tests).
    #[must_use]
    pub const fn from_widths(widths: [u8; 256]) -> Self {
        Self { widths }
    }

    #[must_use]
    pub const fn glyph_width(&self, cell: u8) -> u8 {
        self.widths[cell as usize]
    }

    /// Font-atlas cell of one UTF-16 code unit, or `None` when the native
    /// `fp.a` lookup would skip it.
    ///
    /// ASCII printable characters map to their own cell except the backtick,
    /// which is absent from `fp.a`. Extended Latin-1 characters are also
    /// skipped: the native font.txt order is not modelled here.
    #[must_use]
    pub fn cell_for_unit(unit: u16) -> Option<u8> {
        match unit {
            0x20..=0x7E if unit != u16::from(b'`') => Some(unit as u8),
            _ => None,
        }
    }

    /// Native `sj.a(String)` over UTF-16 code units.
    #[must_use]
    pub fn width(&self, text: &[u16]) -> i32 {
        let mut width = 0;
        let mut index = 0;
        while index < text.len() {
            if text[index] == 0xA7 {
                index += 1;
            } else if let Some(cell) = Self::cell_for_unit(text[index]) {
                width += i32::from(self.widths[cell as usize]);
            }
            index += 1;
        }
        width
    }
}

/// One native `sw` chat line: wrapped text and its age in ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    text: Vec<u16>,
    age: i32,
}

impl ChatLine {
    #[must_use]
    pub fn text(&self) -> &[u16] {
        &self.text
    }

    #[must_use]
    pub const fn age(&self) -> i32 {
        self.age
    }
}

/// Native `uq.e`: newest line first, at most 50 entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatLog {
    lines: Vec<ChatLine>,
}

impl ChatLog {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Native `uq.a(String)`: wrap at 320 and insert every segment at index 0.
    pub fn add_message(&mut self, message: &str, font: &FontMetrics) {
        self.add_units(message.encode_utf16().collect(), font);
    }

    fn add_units(&mut self, units: Vec<u16>, font: &FontMetrics) {
        // Native recursion splits [p1, p2, ...] and inserts every segment at
        // index 0 in textual order, which leaves the list reversed (newest
        // bottom line first). Collect the segments iteratively (no deep
        // recursion on long messages) and insert them in the same order.
        let mut segments = Vec::new();
        let mut rest = units;
        loop {
            if font.width(&rest) > WRAP_WIDTH {
                let mut cut = 1;
                while cut < rest.len() && font.width(&rest[..=cut]) <= WRAP_WIDTH {
                    cut += 1;
                }
                let tail = rest.split_off(cut);
                segments.push(rest);
                rest = tail;
            } else {
                segments.push(rest);
                break;
            }
        }
        for text in segments {
            self.lines.insert(0, ChatLine { text, age: 0 });
            while self.lines.len() > MAX_HISTORY {
                self.lines.pop();
            }
        }
    }

    /// Native `uq.a()` per tick: every line ages by one (Java int wrap).
    pub fn tick(&mut self) {
        for line in &mut self.lines {
            line.age = line.age.wrapping_add(1);
        }
    }

    /// Native `uq.b()`.
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    #[must_use]
    pub fn lines(&self) -> &[ChatLine] {
        &self.lines
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Native `gc` message buffer plus the viewer's cursor extension.
///
/// The buffer is a sequence of UTF-16 code units, like Java `String`: native
/// backspace is `substring(0, length()-1)` and may split a surrogate pair.
/// Cursor movement, Delete, Home/End and cursor paste are extensions; with
/// the cursor at the end they reduce to the native append/backspace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatInput {
    units: Vec<u16>,
    cursor: usize,
    counter: i32,
}

impl ChatInput {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn text(&self) -> &[u16] {
        &self.units
    }

    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    #[must_use]
    pub const fn counter(&self) -> i32 {
        self.counter
    }

    /// Native `gc.a()`: the blink counter, one per tick while open.
    pub fn tick(&mut self) {
        self.counter = self.counter.wrapping_add(1);
    }

    /// Native `gc.a(CI)`: append while the message is shorter than 100
    /// UTF-16 units. A non-BMP `char` contributes two units, each gated by
    /// the same native length check.
    pub fn type_char(&mut self, character: char) -> bool {
        let mut encoded = [0_u16; 2];
        let mut changed = false;
        let units = character.encode_utf16(&mut encoded);
        for &unit in units.iter() {
            if self.units.len() >= MAX_MESSAGE_LENGTH {
                break;
            }
            self.units.insert(self.cursor, unit);
            self.cursor += 1;
            changed = true;
        }
        changed
    }

    /// Native backspace: remove one UTF-16 unit before the cursor.
    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        self.units.remove(self.cursor);
        true
    }

    /// Extension: Delete removes the unit at the cursor.
    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.units.len() {
            return false;
        }
        self.units.remove(self.cursor);
        true
    }

    /// Extension: one UTF-16 unit left.
    pub fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    /// Extension: one UTF-16 unit right.
    pub fn move_right(&mut self) -> bool {
        if self.cursor >= self.units.len() {
            return false;
        }
        self.cursor += 1;
        true
    }

    /// Extension: Home.
    pub fn home(&mut self) -> bool {
        let changed = self.cursor != 0;
        self.cursor = 0;
        changed
    }

    /// Extension: End.
    pub fn end(&mut self) -> bool {
        let changed = self.cursor != self.units.len();
        self.cursor = self.units.len();
        changed
    }

    /// Paste at the cursor, then the native truncation to 100 units.
    ///
    /// The native mouse-click paste appends at the end and truncates with
    /// `substring(0, 100)`; with the cursor at the end this is identical.
    pub fn paste(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        for unit in text.encode_utf16() {
            if self.units.len() >= MAX_MESSAGE_LENGTH {
                break;
            }
            self.units.insert(self.cursor, unit);
            self.cursor += 1;
        }
        if self.units.len() > MAX_MESSAGE_LENGTH {
            self.units.truncate(MAX_MESSAGE_LENGTH);
            self.cursor = self.cursor.min(self.units.len());
        }
        true
    }

    /// Native Enter path: Java `trim()` (code units `<= 0x20`), then clear.
    /// Returns `None` for an empty message.
    pub fn submit(&mut self) -> Option<String> {
        let trimmed = java_trim(&self.units).to_vec();
        self.clear();
        if trimmed.is_empty() {
            None
        } else {
            Some(String::from_utf16_lossy(&trimmed))
        }
    }

    pub fn clear(&mut self) {
        self.units.clear();
        self.cursor = 0;
    }

    /// Native blink: `(i/6)%2 == 0`.
    #[must_use]
    #[allow(clippy::manual_is_multiple_of)] // i32 has no is_multiple_of here
    pub const fn blink(&self) -> bool {
        (self.counter / 6) % 2 == 0
    }

    /// The input-line string: `'>' + message + blink`, with the blink
    /// underscore at the cursor (the native field always has it at the end).
    #[must_use]
    pub fn display_units(&self) -> Vec<u16> {
        let mut out = Vec::with_capacity(self.units.len() + 2);
        out.push(u16::from(b'>'));
        out.extend_from_slice(&self.units[..self.cursor]);
        if self.blink() {
            out.push(u16::from(b'_'));
        }
        out.extend_from_slice(&self.units[self.cursor..]);
        out
    }
}

/// Java `String.trim()`: strip UTF-16 units `<= 0x20` at both ends.
#[must_use]
pub fn java_trim(units: &[u16]) -> &[u16] {
    let mut start = 0;
    let mut end = units.len();
    while start < end && units[start] <= 0x20 {
        start += 1;
    }
    while end > start && units[end - 1] <= 0x20 {
        end -= 1;
    }
    &units[start..end]
}

/// Chat keys the input line understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKey {
    Enter,
    Escape,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
}

/// Result of one key press in the chat screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatOutcome {
    Ignored,
    Edited,
    /// Enter with a non-empty trimmed message; the screen also closes.
    Send(String),
    /// Escape, or Enter with an empty message.
    Closed,
}

/// Native `uq.e` plus `gc` state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatHud {
    log: ChatLog,
    input: ChatInput,
    open: bool,
    /// Viewer wiring: Ctrl state for the paste extension.
    ctrl: bool,
}

impl ChatHud {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open the chat screen; a fresh `gc` starts with an empty message.
    pub fn open(&mut self) -> bool {
        if self.open {
            return false;
        }
        self.open = true;
        self.input = ChatInput::new();
        true
    }

    pub fn close(&mut self) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        self.input = ChatInput::new();
        true
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn log(&self) -> &ChatLog {
        &self.log
    }

    pub fn log_mut(&mut self) -> &mut ChatLog {
        &mut self.log
    }

    #[must_use]
    pub const fn input(&self) -> &ChatInput {
        &self.input
    }

    pub fn input_mut(&mut self) -> &mut ChatInput {
        &mut self.input
    }

    /// Viewer wiring: track the Ctrl modifier for the paste extension.
    pub fn set_ctrl(&mut self, ctrl: bool) {
        self.ctrl = ctrl;
    }

    #[must_use]
    pub const fn ctrl(&self) -> bool {
        self.ctrl
    }

    /// One game tick: history ages always, the input blink only while open.
    pub fn tick(&mut self) {
        self.log.tick();
        if self.open {
            self.input.tick();
        }
    }

    pub fn type_char(&mut self, character: char) -> bool {
        self.open && self.input.type_char(character)
    }

    pub fn key(&mut self, key: ChatKey) -> ChatOutcome {
        if !self.open {
            return ChatOutcome::Ignored;
        }
        match key {
            ChatKey::Escape => {
                self.close();
                ChatOutcome::Closed
            }
            ChatKey::Enter => match self.input.submit() {
                Some(line) => {
                    self.close();
                    ChatOutcome::Send(line)
                }
                None => {
                    self.close();
                    ChatOutcome::Closed
                }
            },
            ChatKey::Backspace => edited(self.input.backspace()),
            ChatKey::Delete => edited(self.input.delete()),
            ChatKey::Left => edited(self.input.move_left()),
            ChatKey::Right => edited(self.input.move_right()),
            ChatKey::Home => edited(self.input.home()),
            ChatKey::End => edited(self.input.end()),
        }
    }

    /// Enter: submit the trimmed line, close, and append it to the local log
    /// as a player message. Commands are not executed: the pinned client has
    /// no command handler (`Minecraft.b` always false, `dc.a` empty).
    pub fn submit(&mut self, font: &FontMetrics) -> Option<String> {
        let line = self.input.submit();
        self.close();
        if let Some(line) = &line {
            self.log.add_message(&format!("<Player> {line}"), font);
        }
        line
    }

    /// Native draw model for the current state at a logical GUI viewport.
    #[must_use]
    pub fn frame(&self, font: &FontMetrics, width: i32, height: i32) -> ChatFrame {
        let mut frame = ChatFrame::default();
        let visible = if self.open {
            MAX_VISIBLE_OPEN
        } else {
            MAX_VISIBLE_CLOSED
        };
        for (index, line) in self.log.lines().iter().take(visible).enumerate() {
            if line.age >= 200 && !self.open {
                continue;
            }
            let alpha = if self.open { 255 } else { fade_alpha(line.age) };
            if alpha <= 0 {
                continue;
            }
            let y = height - CHAT_BOTTOM_OFFSET - LINE_HEIGHT * index as i32;
            frame.rects.push(ChatRect {
                x1: 2,
                y1: y - 1,
                x2: 2 + WRAP_WIDTH,
                y2: y + 8,
                color: background_color(alpha),
            });
            append_text(
                &mut frame.glyphs,
                line.text(),
                2,
                y,
                text_color(alpha),
                font,
                true,
            );
        }
        if self.open {
            frame.rects.push(ChatRect {
                x1: 2,
                y1: height - 14,
                x2: width - 2,
                y2: height - 2,
                color: INPUT_BACKGROUND,
            });
            append_text(
                &mut frame.glyphs,
                &self.input.display_units(),
                4,
                height - 12,
                INPUT_TEXT_COLOR,
                font,
                false,
            );
        }
        frame
    }
}

fn edited(changed: bool) -> ChatOutcome {
    if changed {
        ChatOutcome::Edited
    } else {
        ChatOutcome::Ignored
    }
}

/// Native fade of `uq.a(FZII)V` offsets 1908..1990 in Java double order.
#[must_use]
pub fn fade_alpha(age: i32) -> i32 {
    let mut value = f64::from(age) / 200.0;
    value = 1.0 - value;
    value *= 10.0;
    // Native `dcmpg; ifge`: NaN and negatives both take the clamp branch.
    if value.is_nan() || value < 0.0 {
        value = 0.0;
    }
    if value > 1.0 {
        value = 1.0;
    }
    value *= value;
    (255.0 * value) as i32
}

#[must_use]
pub fn text_color(alpha: i32) -> u32 {
    (0x00FF_FFFF_u32).wrapping_add((alpha as u32) << 24)
}

#[must_use]
pub fn shadow_color(color: u32) -> u32 {
    (color & 0xFF00_0000) | ((color & 0x00FC_FCFC) >> 2)
}

#[must_use]
pub fn background_color(alpha: i32) -> u32 {
    ((alpha as u32) / 2) << 24
}

/// Native colour-code RGB (`sj` constructor): code 0..15.
#[must_use]
pub fn color_code_rgb(code: u8) -> (u8, u8, u8) {
    let code = i32::from(code & 15);
    let base = ((code >> 3) & 1) * 85;
    let red = ((code >> 2) & 1) * 170 + base + if code == 6 { 85 } else { 0 };
    let green = ((code >> 1) & 1) * 170 + base;
    let blue = (code & 1) * 170 + base;
    (red as u8, green as u8, blue as u8)
}

/// The colour-code display list colour (`glColor3f`, opaque).
#[must_use]
pub fn color_code_argb(code: u8) -> u32 {
    let (red, green, blue) = color_code_rgb(code);
    0xFF00_0000 | (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue)
}

/// The shadow display list colour: each channel divided by four.
#[must_use]
pub fn color_code_shadow_argb(code: u8) -> u32 {
    let (red, green, blue) = color_code_rgb(code);
    0xFF00_0000 | (u32::from(red >> 2) << 16) | (u32::from(green >> 2) << 8) | u32::from(blue >> 2)
}

fn color_index(unit: u16) -> u8 {
    let character = char::from_u32(u32::from(unit))
        .map(|character| character.to_ascii_lowercase())
        .unwrap_or('?');
    "0123456789abcdef"
        .find(character)
        .map_or(15, |index| index as u8)
}

/// One glyph of the native chat text model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatGlyph {
    pub cell: u8,
    pub x: i32,
    pub y: i32,
    /// Native ARGB colour; `§` codes are opaque display-list colours.
    pub color: u32,
    pub shadow: bool,
}

/// One native solid rectangle (`ub.a(IIIII)`), in logical GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatRect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub color: u32,
}

/// Everything one native chat draw call would emit, before GPU conversion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatFrame {
    pub rects: Vec<ChatRect>,
    pub glyphs: Vec<ChatGlyph>,
}

fn append_text(
    out: &mut Vec<ChatGlyph>,
    units: &[u16],
    x: i32,
    y: i32,
    color: u32,
    font: &FontMetrics,
    with_shadow: bool,
) {
    // Native `sj.a(String,I,I,I)` draws the shadow pass first at (x+1, y+1).
    if with_shadow {
        append_pass(out, units, x + 1, y + 1, shadow_color(color), font, true);
    }
    append_pass(out, units, x, y, color, font, false);
}

fn append_pass(
    out: &mut Vec<ChatGlyph>,
    units: &[u16],
    mut x: i32,
    y: i32,
    mut color: u32,
    font: &FontMetrics,
    shadow: bool,
) {
    let mut index = 0;
    while index < units.len() {
        if units[index] == 0xA7 {
            if index + 1 < units.len() {
                let code = color_index(units[index + 1]);
                color = if shadow {
                    color_code_shadow_argb(code)
                } else {
                    color_code_argb(code)
                };
                index += 2;
                continue;
            }
            index += 1;
            continue;
        }
        if let Some(cell) = FontMetrics::cell_for_unit(units[index]) {
            out.push(ChatGlyph {
                cell,
                x,
                y,
                color,
                shadow,
            });
            x += i32::from(font.glyph_width(cell));
        }
        index += 1;
    }
}

/// The 28-byte `vs_hud_cube` vertex: position, UV and RGB tint.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ChatVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 3],
}

/// Convert the native glyph model to HUD-cube vertices in draw order.
///
/// Positions are logical GUI pixels scaled by the native GUI scale and mapped
/// to clip space by the physical viewport; UVs address the 128x128 font atlas.
#[must_use]
pub fn glyph_vertices(frame: &ChatFrame, viewport: (u32, u32), scale: u32) -> Vec<ChatVertex> {
    let width = viewport.0.max(1) as f32;
    let height = viewport.1.max(1) as f32;
    let scale = scale.max(1) as f32;
    let mut out = Vec::with_capacity(frame.glyphs.len() * 6);
    for glyph in &frame.glyphs {
        let x = glyph.x as f32;
        let y = glyph.y as f32;
        let left = 2.0 * x * scale / width - 1.0;
        let right = 2.0 * (x + GLYPH_SIZE) * scale / width - 1.0;
        let top = 1.0 - 2.0 * y * scale / height;
        let bottom = 1.0 - 2.0 * (y + GLYPH_SIZE) * scale / height;
        let u0 = f32::from(glyph.cell % 16) * 8.0 / FONT_ATLAS_SIZE as f32;
        let v0 = f32::from(glyph.cell / 16) * 8.0 / FONT_ATLAS_SIZE as f32;
        let u1 = u0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32;
        let v1 = v0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32;
        let color = [
            f32::from((glyph.color >> 16) as u8) / 255.0,
            f32::from((glyph.color >> 8) as u8) / 255.0,
            f32::from(glyph.color as u8) / 255.0,
        ];
        let corners = [
            (left, bottom, u0, v1),
            (right, bottom, u1, v1),
            (right, top, u1, v0),
            (left, top, u0, v0),
        ];
        for index in [0, 1, 2, 0, 2, 3] {
            let (px, py, u, v) = corners[index];
            out.push(ChatVertex {
                position: [px, py],
                uv: [u, v],
                color,
            });
        }
    }
    out
}

/// The 32-byte P4d RGBA vertex used by the additive HUD pipelines.
///
/// Byte-identical layout to [`crate::hud_overlay::P4dVertex`]; the alias keeps
/// the chat GPU model readable next to [`ChatVertex`].
pub type ChatP4dVertex = crate::hud_overlay::P4dVertex;

/// Chat overlay vertices for the P4d RGBA pipelines.
///
/// `rects` is the solid `ub.a(IIIII)` pass (history backgrounds in model
/// order, then the input field) and `glyphs` is the textured `sj.a` pass.
/// [`ChatFrame`] stores the two classes separately, and native background
/// rectangles never overlap text quads, so drawing every rectangle before
/// every glyph is pixel-equivalent to the native per-line `rect, shadow,
/// text` order; the order inside each class is exactly the model order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatP4dFrame {
    vertices: Vec<ChatP4dVertex>,
    rects: Option<std::ops::Range<u32>>,
    glyphs: Option<std::ops::Range<u32>>,
}

impl ChatP4dFrame {
    #[must_use]
    pub fn vertices(&self) -> &[ChatP4dVertex] {
        &self.vertices
    }

    /// The exact vertex bytes uploaded to the P4d GPU buffer.
    #[must_use]
    pub fn upload(&self) -> &[u8] {
        bytemuck::cast_slice(&self.vertices)
    }

    /// The solid-pipeline range: every background rectangle, in model order.
    #[must_use]
    pub fn rects(&self) -> Option<std::ops::Range<u32>> {
        self.rects.clone()
    }

    /// The textured-pipeline range: every glyph quad, in model order.
    #[must_use]
    pub fn glyphs(&self) -> Option<std::ops::Range<u32>> {
        self.glyphs.clone()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

/// Native alpha byte of a HUD colour as an f32.
///
/// Legacy HUD colours use a zero high byte for "no alpha given"
/// (`INPUT_TEXT_COLOR` is `0x00E0E0E0`, while the chat fade carries its
/// integer alpha in the high byte), so a zero byte keeps the fixed-pipeline
/// default of full opacity and any other byte is used exactly. This never
/// raises a non-zero alpha: the fade path is unchanged.
fn color_alpha(color: u32) -> f32 {
    let alpha = (color >> 24) as u8;
    if alpha == 0 {
        1.0
    } else {
        f32::from(alpha) / 255.0
    }
}

/// Native ARGB bits as the P4d RGBA vertex colour, each byte over 255.
fn argb_color(color: u32) -> [f32; 4] {
    [
        f32::from((color >> 16) as u8) / 255.0,
        f32::from((color >> 8) as u8) / 255.0,
        f32::from(color as u8) / 255.0,
        color_alpha(color),
    ]
}

/// Expand native quad corners `(0,h) (w,h) (w,0) (0,0)` to the two
/// triangles `(0,1,2)` and `(0,2,3)`.
fn push_quad(
    out: &mut Vec<ChatP4dVertex>,
    corners: [[f32; 2]; 4],
    uv: [[f32; 2]; 4],
    color: [f32; 4],
) {
    for index in [0, 1, 2, 0, 2, 3] {
        out.push(ChatP4dVertex {
            position: corners[index],
            uv: uv[index],
            color,
        });
    }
}

/// Convert the native chat model to P4d RGBA vertices in model order.
///
/// Rectangles come first as the solid pass, then glyph quads as the textured
/// pass. Positions use the same logical-pixel-to-clip transform as
/// [`glyph_vertices`], so glyph geometry and RGB bits are identical; the
/// per-vertex alpha is the native integer alpha byte of the model colour,
/// unchanged (no global brightness increase).
#[must_use]
pub fn p4d_frame(frame: &ChatFrame, viewport: (u32, u32), scale: u32) -> ChatP4dFrame {
    let mut result = ChatP4dFrame::default();
    if !frame.rects.is_empty() {
        let width = viewport.0.max(1) as f32;
        let height = viewport.1.max(1) as f32;
        let scale = scale.max(1) as f32;
        for rect in &frame.rects {
            let left = 2.0 * rect.x1 as f32 * scale / width - 1.0;
            let right = 2.0 * rect.x2 as f32 * scale / width - 1.0;
            let top = 1.0 - 2.0 * rect.y1 as f32 * scale / height;
            let bottom = 1.0 - 2.0 * rect.y2 as f32 * scale / height;
            push_quad(
                &mut result.vertices,
                [[left, bottom], [right, bottom], [right, top], [left, top]],
                [[0.0; 2]; 4],
                argb_color(rect.color),
            );
        }
        result.rects = Some(0..result.vertices.len() as u32);
    }
    let start = result.vertices.len() as u32;
    let hud_cube = glyph_vertices(frame, viewport, scale);
    for (glyph, quad) in frame.glyphs.iter().zip(hud_cube.chunks(6)) {
        for vertex in quad {
            result.vertices.push(ChatP4dVertex {
                position: vertex.position,
                uv: vertex.uv,
                color: [
                    vertex.color[0],
                    vertex.color[1],
                    vertex.color[2],
                    color_alpha(glyph.color),
                ],
            });
        }
    }
    if result.vertices.len() as u32 > start {
        result.glyphs = Some(start..result.vertices.len() as u32);
    }
    result
}

/// Read text from the system clipboard without adding a dependency.
///
/// Tries the usual Linux clipboard tools in order; any other platform (or a
/// missing tool) yields `None`. This only feeds [`ChatInput::paste`]; the
/// native client's own paste branch is unreachable in the pinned JAR.
#[cfg(target_os = "linux")]
pub fn read_clipboard() -> Option<String> {
    const TOOLS: &[(&str, &[&str])] = &[
        ("wl-paste", &["-n"]),
        ("xclip", &["-selection", "clipboard", "-o"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    for (program, arguments) in TOOLS {
        let Ok(output) = std::process::Command::new(program)
            .args(*arguments)
            .output()
        else {
            continue;
        };
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub fn read_clipboard() -> Option<String> {
    None
}

thread_local! {
    /// The viewer runs one HUD on the UI thread. `App` is constructed in
    /// `scene_loader.rs`, outside this card's file ownership, so the P4b state
    /// is a UI-thread singleton like the native per-client `uq` instance
    /// instead of a new `App` field.
    static HUD: std::cell::RefCell<ChatHud> = std::cell::RefCell::new(ChatHud::new());
}

/// Access the UI-thread chat HUD. The closure must not call `with_hud` again.
pub fn with_hud<R>(f: impl FnOnce(&mut ChatHud) -> R) -> R {
    HUD.with(|hud| f(&mut hud.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    const FADE: &str = include_str!("../../../tests/fixtures/chat_p4b/fade.tsv");
    const HISTORY: &str = include_str!("../../../tests/fixtures/chat_p4b/history_layout.tsv");
    const INPUT: &str = include_str!("../../../tests/fixtures/chat_p4b/input.tsv");
    const COLORS: &str = include_str!("../../../tests/fixtures/chat_p4b/colors.tsv");
    const FONT: &str = include_str!("../../../tests/fixtures/chat_p4b/font.tsv");
    const WRAP: &str = include_str!("../../../tests/fixtures/chat_p4b/wrap.tsv");
    const JAR_SHA256: &str = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

    type WrapSegments = Vec<(u32, Vec<u16>, i32)>;
    type WrapCase = (u32, Vec<u16>, WrapSegments);

    fn parse_i32(field: &str) -> i32 {
        let value: i32 = field.parse().expect("i32 field");
        assert_eq!(value.to_string(), field, "canonical integer {field:?}");
        value
    }

    fn parse_u32(field: &str) -> u32 {
        let value: u32 = field.parse().expect("u32 field");
        assert_eq!(value.to_string(), field, "canonical integer {field:?}");
        value
    }

    fn hex8(field: &str) -> u32 {
        assert_eq!(field.len(), 8, "8 hex digits in {field:?}");
        assert!(
            field
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
            "lowercase hex in {field:?}"
        );
        u32::from_str_radix(field, 16).expect("hex bits")
    }

    fn hex_units(field: &str) -> Vec<u16> {
        assert!(field.len().is_multiple_of(4), "UTF-16 hex in {field:?}");
        field
            .as_bytes()
            .chunks(4)
            .map(|chunk| {
                let text = std::str::from_utf8(chunk).unwrap();
                u16::from_str_radix(text, 16).expect("UTF-16 unit")
            })
            .collect()
    }

    fn document<'a>(text: &'a str, magic: &str) -> Vec<Vec<&'a str>> {
        let mut lines = text.lines();
        let first = lines.next().expect("header");
        assert!(
            first.starts_with(magic) && first.ends_with(JAR_SHA256),
            "pinned {magic} header: {first:?}"
        );
        lines
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split('\t').collect())
            .collect()
    }

    fn font_metrics() -> FontMetrics {
        let rows = document(FONT, "#CHAT_P4B_FONT");
        let mut widths = [0_u8; 256];
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), 2);
            assert_eq!(parse_u32(row[0]), index as u32, "font cells are ordered");
            widths[index] = row[1].parse().expect("width");
        }
        FontMetrics::from_widths(widths)
    }

    fn ascii_allowed() -> String {
        (32_u8..=126)
            .map(char::from)
            .filter(|character| *character != '`')
            .collect()
    }

    fn local_client_jar() -> Option<std::path::PathBuf> {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(manifest.join("../../config/local.toml")).ok()?;
        let mut in_paths = false;
        let mut client_jar = None;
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
                client_jar = Some(value.trim().trim_matches('"').to_owned());
                break;
            }
        }
        let path = std::path::PathBuf::from(client_jar?);
        let path = if path.is_absolute() {
            path
        } else {
            manifest.join("../..").join(path)
        };
        path.is_file().then_some(path)
    }

    #[test]
    fn fade_table_matches_every_pinned_row() {
        let rows = document(FADE, "#CHAT_P4B_FADE");
        assert_eq!(rows.len(), 211);
        for row in rows {
            assert_eq!(row.len(), 6);
            let age = parse_i32(row[0]);
            let drawn = parse_i32(row[1]) == 1;
            let alpha = parse_i32(row[2]);
            assert_eq!(alpha, fade_alpha(age), "age {age} alpha");
            assert_eq!(drawn, age < 200, "age {age} skip gate");
            assert_eq!(hex8(row[3]), text_color(alpha), "age {age} text");
            assert_eq!(
                hex8(row[4]),
                shadow_color(text_color(alpha)),
                "age {age} shadow"
            );
            assert_eq!(
                hex8(row[5]),
                background_color(alpha),
                "age {age} background"
            );
        }
        assert_eq!(fade_alpha(-1), 255, "int overflow clamps to full");
    }

    #[test]
    fn history_layout_matches_every_pinned_row() {
        let rows = document(HISTORY, "#CHAT_P4B_HISTORY_LAYOUT");
        assert_eq!(rows.len(), 20);
        for row in rows {
            assert_eq!(row.len(), 12);
            let index = parse_i32(row[0]);
            let y = 240 - CHAT_BOTTOM_OFFSET - LINE_HEIGHT * index;
            assert_eq!(parse_i32(row[1]), y, "line {index} y");
            assert_eq!(
                row[2..]
                    .iter()
                    .map(|field| parse_i32(field))
                    .collect::<Vec<_>>(),
                vec![2, y, 3, y + 1, 2, y - 1, 2 + WRAP_WIDTH, y + 8, 10, 20],
                "line {index} geometry"
            );
        }
    }

    #[test]
    fn input_blink_matches_the_pinned_period() {
        let rows = document(INPUT, "#CHAT_P4B_INPUT");
        assert_eq!(rows.len(), 13);
        let mut input = ChatInput::new();
        for row in rows {
            let counter = parse_i32(row[0]);
            assert_eq!(input.counter(), counter);
            assert_eq!(
                i32::from(input.blink()),
                parse_i32(row[1]),
                "counter {counter}"
            );
            input.tick();
        }
        assert!(input.blink(), "12 ticks is one full period");
    }

    #[test]
    fn color_table_matches_the_pinned_palette() {
        let rows = document(COLORS, "#CHAT_P4B_COLORS");
        assert_eq!(rows.len(), 16);
        for row in rows {
            assert_eq!(row.len(), 7);
            let code = parse_u32(row[0]) as u8;
            let (red, green, blue) = color_code_rgb(code);
            assert_eq!(
                (red, green, blue),
                (
                    parse_u32(row[2]) as u8,
                    parse_u32(row[3]) as u8,
                    parse_u32(row[4]) as u8
                )
            );
            assert_eq!(hex8(row[5]), color_code_argb(code));
            assert_eq!(hex8(row[6]), color_code_shadow_argb(code));
        }
    }

    #[test]
    fn font_widths_match_the_pinned_atlas_or_skip_without_jar() {
        let Some(jar) = local_client_jar() else {
            eprintln!("skip: local pinned client JAR is not available");
            return;
        };
        let atlas = crate::hud::load_font_atlas(&jar).unwrap();
        let metrics = FontMetrics::from_atlas(&atlas);
        let rows = document(FONT, "#CHAT_P4B_FONT");
        for row in rows {
            let cell = parse_u32(row[0]) as u8;
            assert_eq!(
                metrics.glyph_width(cell),
                row[1].parse::<u8>().unwrap(),
                "cell {cell}"
            );
        }
    }

    #[test]
    fn wrap_table_matches_the_native_replay() {
        let font = font_metrics();
        let allowed = ascii_allowed();
        let rows = document(WRAP, "#CHAT_P4B_WRAP");
        let mut cases: Vec<WrapCase> = Vec::new();
        for row in rows {
            assert_eq!(row.len(), 5);
            let case = parse_u32(row[0]);
            let message = hex_units(row[1]);
            let index = parse_u32(row[2]);
            let segment = hex_units(row[3]);
            let width = parse_i32(row[4]);
            if cases.last().map(|(id, _, _)| *id) != Some(case) {
                cases.push((case, message, Vec::new()));
            }
            cases.last_mut().unwrap().2.push((index, segment, width));
        }
        for (case, message, segments) in cases {
            let mut log = ChatLog::new();
            log.add_message(&String::from_utf16(&message).unwrap(), &font);
            let expected: WrapSegments = segments;
            let actual: WrapSegments = log
                .lines()
                .iter()
                .enumerate()
                .map(|(index, line)| (index as u32, line.text().to_vec(), font.width(line.text())))
                .collect();
            assert_eq!(actual, expected, "wrap case {case}");
            for (_, segment, width) in expected {
                assert_eq!(font.width(&segment), width);
            }
        }
        // The charset matters: the backtick is skipped, everything else is
        // measured by its own cell.
        assert_eq!(font.width(&[u16::from(b'`')]), 0);
        assert_eq!(
            font.width(&[u16::from(b'A')]),
            i32::from(font.glyph_width(b'A'))
        );
        assert!(allowed.contains('A'));
    }

    #[test]
    fn input_follows_native_utf16_semantics() {
        let mut input = ChatInput::new();
        assert!(input.paste("ab"));
        assert!(input.backspace());
        assert_eq!(input.text(), &[u16::from(b'a')]);
        input.clear();
        assert!(input.type_char('\u{1F600}'));
        assert_eq!(input.text().len(), 2, "emoji is two UTF-16 units");
        assert!(input.backspace());
        assert_eq!(input.text(), &[0xD83D], "native backspace splits the pair");
        input.clear();
        for _ in 0..101 {
            input.type_char('a');
        }
        assert_eq!(input.text().len(), MAX_MESSAGE_LENGTH);
        assert!(input.paste(&"b".repeat(150)));
        assert_eq!(input.text().len(), MAX_MESSAGE_LENGTH);
        assert_eq!(input.cursor(), MAX_MESSAGE_LENGTH);
    }

    #[test]
    fn input_cursor_edits_are_bounded_extensions() {
        let mut input = ChatInput::new();
        for character in "abc".chars() {
            input.type_char(character);
        }
        assert!(input.home());
        assert!(input.type_char('X'));
        assert_eq!(input.text(), "Xabc".encode_utf16().collect::<Vec<_>>());
        assert!(input.end());
        assert!(input.type_char('Y'));
        assert!(input.move_left());
        assert!(input.delete());
        assert_eq!(input.text(), "Xabc".encode_utf16().collect::<Vec<_>>());
        assert!(!input.delete(), "delete at the end is ignored");
        assert!(input.move_left() && input.move_left() && input.move_left());
        assert!(input.move_left(), "fourth step reaches the start");
        assert!(!input.move_left());
        assert!(input.move_right());
        assert_eq!(input.cursor(), 1);
    }

    #[test]
    fn submit_uses_java_trim_and_never_executes_commands() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        assert!(hud.open());
        hud.type_char(' ');
        hud.type_char('h');
        hud.type_char('i');
        hud.type_char(' ');
        assert_eq!(hud.key(ChatKey::Enter), ChatOutcome::Send("hi".to_owned()));
        assert!(!hud.is_open());
        assert!(hud.log().is_empty(), "key() leaves logging to the caller");
        assert!(hud.open());
        hud.type_char('o');
        hud.type_char('k');
        assert_eq!(hud.submit(&font), Some("ok".to_owned()));
        assert_eq!(hud.log().len(), 1);
        assert_eq!(
            hud.log().lines()[0].text(),
            "<Player> ok".encode_utf16().collect::<Vec<_>>()
        );
        assert!(hud.open());
        assert_eq!(hud.submit(&font), None, "empty input sends nothing");
        assert!(hud.open());
        for character in "/give 1 2".chars() {
            hud.type_char(character);
        }
        assert_eq!(
            hud.submit(&font),
            Some("/give 1 2".to_owned()),
            "commands are only logged, not executed"
        );
        assert!(hud.log().lines()[0].text().starts_with(&[u16::from(b'<')]));
        // Java trim removes only units <= 0x20.
        assert_eq!(
            java_trim(&[0x20, 0xA0, b'x' as u16, 0x20]),
            &[0xA0, b'x' as u16]
        );
    }

    #[test]
    fn escape_closes_without_sending() {
        let mut hud = ChatHud::new();
        assert!(hud.open());
        hud.type_char('x');
        assert_eq!(hud.key(ChatKey::Escape), ChatOutcome::Closed);
        assert!(!hud.is_open());
        assert!(hud.log().is_empty());
        assert_eq!(
            hud.key(ChatKey::Enter),
            ChatOutcome::Ignored,
            "screen closed"
        );
    }

    #[test]
    fn history_keeps_the_newest_fifty_lines() {
        let font = font_metrics();
        let mut log = ChatLog::new();
        for index in 0..60 {
            log.add_message(&format!("m{index}"), &font);
        }
        assert_eq!(log.len(), MAX_HISTORY);
        assert_eq!(
            log.lines()[0].text(),
            "m59".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(
            log.lines()[49].text(),
            "m10".encode_utf16().collect::<Vec<_>>()
        );
    }

    #[test]
    fn frame_matches_native_history_and_input_geometry() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("A", &font);
        let frame = hud.frame(&font, 320, 240);
        assert_eq!(frame.rects.len(), 1);
        assert_eq!(
            frame.rects[0],
            ChatRect {
                x1: 2,
                y1: 191,
                x2: 322,
                y2: 200,
                color: 0x7F00_0000
            }
        );
        // Shadow 'A' then foreground 'A'.
        assert_eq!(frame.glyphs.len(), 2);
        assert!(frame.glyphs[0].shadow);
        assert_eq!((frame.glyphs[0].x, frame.glyphs[0].y), (3, 193));
        assert_eq!(frame.glyphs[0].color, shadow_color(text_color(255)));
        assert!(!frame.glyphs[1].shadow);
        assert_eq!((frame.glyphs[1].x, frame.glyphs[1].y), (2, 192));
        assert_eq!(frame.glyphs[1].color, text_color(255));

        assert!(hud.open());
        let frame = hud.frame(&font, 320, 240);
        assert_eq!(
            frame.rects.last().unwrap(),
            &ChatRect {
                x1: 2,
                y1: 226,
                x2: 318,
                y2: 238,
                color: INPUT_BACKGROUND
            }
        );
        // '>' plus the blinking underscore at counter 0 (no shadow).
        assert_eq!(frame.glyphs.len(), 2 + 2);
    }

    #[test]
    fn open_chat_keeps_twenty_lines_and_forces_alpha() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        for index in 0..25 {
            hud.log_mut().add_message(&format!("line {index}"), &font);
        }
        for _ in 0..250 {
            hud.log_mut().tick();
        }
        let closed = hud.frame(&font, 320, 240);
        assert!(
            closed.rects.is_empty(),
            "aged lines are skipped when closed"
        );
        assert!(hud.open());
        let opened = hud.frame(&font, 320, 240);
        assert_eq!(
            opened.rects.len(),
            MAX_VISIBLE_OPEN + 1,
            "20 lines plus input"
        );
        assert_eq!(hud.log().len(), 25);
    }

    #[test]
    fn color_codes_change_glyph_colors_and_become_opaque() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("\u{a7}cA", &font);
        let frame = hud.frame(&font, 320, 240);
        let glyphs: Vec<_> = frame.glyphs.iter().filter(|glyph| !glyph.shadow).collect();
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].cell, u16::from(b'A') as u8);
        assert_eq!(glyphs[0].color, color_code_argb(12));
        let shadow: Vec<_> = frame.glyphs.iter().filter(|glyph| glyph.shadow).collect();
        assert_eq!(shadow[0].color, color_code_shadow_argb(12));
        // An invalid code falls back to white (code 15).
        assert_eq!(color_index(u16::from(b'z')), 15);
    }

    #[test]
    fn vertex_layout_matches_the_hud_cube_format() {
        assert_eq!(size_of::<ChatVertex>(), 28);
        assert_eq!(offset_of!(ChatVertex, position), 0);
        assert_eq!(offset_of!(ChatVertex, uv), 8);
        assert_eq!(offset_of!(ChatVertex, color), 16);
    }

    #[test]
    fn glyph_vertices_use_native_quad_and_uv_order() {
        let frame = ChatFrame {
            rects: Vec::new(),
            glyphs: vec![ChatGlyph {
                cell: u16::from(b'A') as u8,
                x: 2,
                y: 192,
                color: 0xFFFF_FFFF,
                shadow: false,
            }],
        };
        let vertices = glyph_vertices(&frame, (320, 240), 1);
        assert_eq!(vertices.len(), 6);
        // Native quad corners: (x, y+7.99) (x+7.99, y+7.99) (x+7.99, y) (x, y).
        let u0 = 8.0 / FONT_ATLAS_SIZE as f32;
        let v0 = 32.0 / FONT_ATLAS_SIZE as f32;
        assert_eq!(vertices[0].uv[0], u0, "cell column 1");
        assert_eq!(vertices[0].uv[1], v0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32);
        assert_eq!(vertices[2].uv[0], u0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32);
        assert_eq!(vertices[2].uv[1], v0);
        assert_eq!(vertices[5].uv, [u0, v0]);
        assert_eq!(vertices[0].position[0], vertices[3].position[0]);
        assert_eq!(vertices[0].position[1], vertices[1].position[1]);
        assert!(vertices[0].position[0] < vertices[1].position[0]);
        assert!(vertices[0].position[1] < vertices[2].position[1]);
        assert_eq!(vertices[0].color, [1.0; 3]);
        assert!(glyph_vertices(&ChatFrame::default(), (320, 240), 1).is_empty());
    }

    #[test]
    fn guard_tests_reject_deliberate_mutations() {
        // A wrong alpha bit in the fade table is observable.
        let rows = document(FADE, "#CHAT_P4B_FADE");
        let alpha = parse_i32(rows[150][2]);
        assert_ne!(fade_alpha(150), alpha ^ 1);
        // A wrong glyph width changes the wrap split of a long message.
        let mut widths = [0_u8; 256];
        for (index, row) in document(FONT, "#CHAT_P4B_FONT").iter().enumerate() {
            widths[index] = row[1].parse().unwrap();
        }
        let font = FontMetrics::from_widths(widths);
        let message = "W".repeat(60);
        let mut log = ChatLog::new();
        log.add_message(&message, &font);
        let native_len = log.lines().len();
        widths[u16::from(b'W') as usize] -= 1;
        let mutated = FontMetrics::from_widths(widths);
        let mut other = ChatLog::new();
        other.add_message(&message, &mutated);
        assert_ne!(
            native_len,
            other.lines().len(),
            "width mutation changes wrap"
        );
    }

    fn model_clip(x: f32, y: f32, viewport: (u32, u32), scale: u32) -> [f32; 2] {
        let width = viewport.0.max(1) as f32;
        let height = viewport.1.max(1) as f32;
        let scale = scale.max(1) as f32;
        [
            2.0 * x * scale / width - 1.0,
            1.0 - 2.0 * y * scale / height,
        ]
    }

    fn model_color(color: u32) -> [f32; 4] {
        let alpha = (color >> 24) as u8;
        [
            f32::from((color >> 16) as u8) / 255.0,
            f32::from((color >> 8) as u8) / 255.0,
            f32::from(color as u8) / 255.0,
            if alpha == 0 {
                1.0
            } else {
                f32::from(alpha) / 255.0
            },
        ]
    }

    fn model_rect(rect: ChatRect, viewport: (u32, u32), scale: u32) -> Vec<ChatP4dVertex> {
        let corners = [
            model_clip(rect.x1 as f32, rect.y2 as f32, viewport, scale),
            model_clip(rect.x2 as f32, rect.y2 as f32, viewport, scale),
            model_clip(rect.x2 as f32, rect.y1 as f32, viewport, scale),
            model_clip(rect.x1 as f32, rect.y1 as f32, viewport, scale),
        ];
        [0, 1, 2, 0, 2, 3]
            .map(|index| ChatP4dVertex {
                position: corners[index],
                uv: [0.0; 2],
                color: model_color(rect.color),
            })
            .to_vec()
    }

    fn model_glyph(glyph: ChatGlyph, viewport: (u32, u32), scale: u32) -> Vec<ChatP4dVertex> {
        let width = viewport.0.max(1) as f32;
        let height = viewport.1.max(1) as f32;
        let scale = scale.max(1) as f32;
        let x = glyph.x as f32;
        let y = glyph.y as f32;
        let left = 2.0 * x * scale / width - 1.0;
        let right = 2.0 * (x + GLYPH_SIZE) * scale / width - 1.0;
        let top = 1.0 - 2.0 * y * scale / height;
        let bottom = 1.0 - 2.0 * (y + GLYPH_SIZE) * scale / height;
        let u0 = f32::from(glyph.cell % 16) * 8.0 / FONT_ATLAS_SIZE as f32;
        let v0 = f32::from(glyph.cell / 16) * 8.0 / FONT_ATLAS_SIZE as f32;
        let u1 = u0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32;
        let v1 = v0 + GLYPH_SIZE / FONT_ATLAS_SIZE as f32;
        let corners = [
            (left, bottom, u0, v1),
            (right, bottom, u1, v1),
            (right, top, u1, v0),
            (left, top, u0, v0),
        ];
        let color = model_color(glyph.color);
        [0, 1, 2, 0, 2, 3]
            .map(|index| {
                let (px, py, u, v) = corners[index];
                ChatP4dVertex {
                    position: [px, py],
                    uv: [u, v],
                    color,
                }
            })
            .to_vec()
    }

    fn assert_p4d_matches_model(frame: &ChatFrame, viewport: (u32, u32), scale: u32) {
        let p4d = p4d_frame(frame, viewport, scale);
        let expected: Vec<ChatP4dVertex> = frame
            .rects
            .iter()
            .flat_map(|rect| model_rect(*rect, viewport, scale))
            .chain(
                frame
                    .glyphs
                    .iter()
                    .flat_map(|glyph| model_glyph(*glyph, viewport, scale)),
            )
            .collect();
        assert_eq!(p4d.vertices(), expected.as_slice());
        assert_eq!(
            p4d.upload().len(),
            expected.len() * size_of::<ChatP4dVertex>()
        );
        let rect_len = (frame.rects.len() * 6) as u32;
        let glyph_len = (frame.glyphs.len() * 6) as u32;
        assert_eq!(p4d.rects(), (rect_len > 0).then_some(0..rect_len));
        assert_eq!(
            p4d.glyphs(),
            (glyph_len > 0).then_some(rect_len..rect_len + glyph_len)
        );
    }

    #[test]
    fn p4d_vertices_are_bit_identical_to_the_chat_model() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("A\u{a7}cB", &font);
        hud.log_mut().add_message("hello", &font);
        for _ in 0..190 {
            hud.log_mut().tick();
        }
        let closed = hud.frame(&font, 320, 240);
        assert!(!closed.rects.is_empty() && !closed.glyphs.is_empty());
        assert_p4d_matches_model(&closed, (640, 480), 2);
        assert!(hud.open());
        hud.type_char('x');
        let opened = hud.frame(&font, 320, 240);
        assert_p4d_matches_model(&opened, (640, 480), 2);
        assert_p4d_matches_model(&opened, (1, 1), 1);
    }

    #[test]
    fn p4d_alpha_keeps_the_native_integer_path() {
        // A zero high byte is the legacy "no alpha given" colour: the input
        // text stays opaque while the chat fade uses its integer alpha.
        assert_eq!(
            argb_color(INPUT_TEXT_COLOR),
            [224.0_f32 / 255.0, 224.0_f32 / 255.0, 224.0_f32 / 255.0, 1.0]
        );
        assert_eq!(argb_color(0x3F00_0000)[3], 63.0_f32 / 255.0);
        let font = font_metrics();
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("A", &font);
        for _ in 0..190 {
            hud.log_mut().tick();
        }
        let alpha = fade_alpha(190);
        assert_eq!(alpha, 63);
        let frame = hud.frame(&font, 320, 240);
        let p4d = p4d_frame(&frame, (320, 240), 1);
        // Background: native `(alpha / 2) << 24`.
        assert_eq!(p4d.vertices()[0].color, [0.0, 0.0, 0.0, 31.0_f32 / 255.0]);
        // Shadow and text keep the native alpha byte, never full brightness.
        let text = &p4d.vertices()[6..];
        assert!(
            text.iter()
                .all(|vertex| vertex.color[3] == 63.0_f32 / 255.0)
        );
        assert!(text.iter().all(|vertex| vertex.color[3] < 1.0));
        // A `§` code switches to the opaque display-list colour.
        hud.log_mut().clear();
        hud.log_mut().add_message("\u{a7}cA", &font);
        let frame = hud.frame(&font, 320, 240);
        let p4d = p4d_frame(&frame, (320, 240), 1);
        assert!(p4d.vertices()[6..].iter().all(|v| v.color[3] == 1.0));
        // Open chat forces full alpha on history glyphs and the input line.
        assert!(hud.open());
        let frame = hud.frame(&font, 320, 240);
        let p4d = p4d_frame(&frame, (320, 240), 1);
        let glyphs = p4d.glyphs().expect("open chat always has glyphs");
        assert!(
            p4d.vertices()[glyphs.start as usize..glyphs.end as usize]
                .iter()
                .all(|vertex| vertex.color[3] == 1.0)
        );
    }

    #[test]
    fn p4d_solid_pass_draws_model_rectangles_in_order() {
        let font = font_metrics();
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("A", &font);
        assert!(hud.open());
        let frame = hud.frame(&font, 320, 240);
        assert_eq!(frame.rects.len(), 2, "history background then input field");
        let p4d = p4d_frame(&frame, (320, 240), 1);
        assert_eq!(p4d.rects(), Some(0..12));
        let history = &p4d.vertices()[..6];
        assert!(
            history
                .iter()
                .all(|vertex| vertex.color == [0.0, 0.0, 0.0, 127.0_f32 / 255.0])
        );
        let input = &p4d.vertices()[6..12];
        assert!(
            input
                .iter()
                .all(|vertex| vertex.color == [0.0, 0.0, 0.0, 128.0_f32 / 255.0])
        );
        // Input quad corners follow `ub.a`: (x1,y2) (x2,y2) (x2,y1) (x1,y1).
        assert_eq!(input[0].position, model_clip(2.0, 238.0, (320, 240), 1));
        assert_eq!(input[1].position, model_clip(318.0, 238.0, (320, 240), 1));
        assert_eq!(input[2].position, model_clip(318.0, 226.0, (320, 240), 1));
        assert_eq!(input[5].position, model_clip(2.0, 226.0, (320, 240), 1));
    }

    #[test]
    fn p4d_path_does_not_panic_on_empty_long_or_non_ascii() {
        let font = font_metrics();
        // Empty frame: no vertices and no draw ranges.
        let empty = p4d_frame(&ChatFrame::default(), (1, 1), 0);
        assert!(empty.is_empty());
        assert_eq!(empty.rects(), None);
        assert_eq!(empty.glyphs(), None);
        assert!(empty.upload().is_empty());

        // A very long message wraps into the bounded history and stays finite.
        let mut hud = ChatHud::new();
        hud.log_mut().add_message(&"W".repeat(4000), &font);
        let frame = hud.frame(&font, 320, 240);
        assert_eq!(frame.rects.len(), MAX_VISIBLE_CLOSED);
        let p4d = p4d_frame(&frame, (0, 0), 0);
        assert!(!p4d.is_empty());
        assert!(p4d.vertices().iter().all(|vertex| {
            vertex.position.iter().all(|value| value.is_finite())
                && vertex.uv.iter().all(|value| value.is_finite())
                && vertex.color.iter().all(|value| value.is_finite())
        }));

        // Non-ASCII history and input: unsupported units are skipped, no panic.
        let mut hud = ChatHud::new();
        hud.log_mut().add_message("привет \u{a7}cмир 😀", &font);
        assert!(hud.open());
        for character in "привет😀".chars() {
            hud.type_char(character);
        }
        let frame = hud.frame(&font, 320, 240);
        let p4d = p4d_frame(&frame, (320, 240), 1);
        assert!(!p4d.is_empty());
        assert!(p4d.vertices().len().is_multiple_of(6));
    }
}
