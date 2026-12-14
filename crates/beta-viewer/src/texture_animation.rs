//! Beta 1.7.3 terrain texture animation (`aw` and its six subclasses).
//!
//! This mirrors the original bytecode operation order of the pinned client
//! classes `cg`, `if` (water family), `vs`, `oh` (lava family), `hs` (portal)
//! and `sd` (flame). Each animation owns the original fields (`g,h,i,j` float
//! buffers, the frame counters `k`, the portal's `byte[32][1024]` frame cache,
//! the flame's 320-entry buffers) and produces the original 1024-byte RGBA
//! image (`aw.a`).
//!
//! `Math.random()` draws are taken from a caller-supplied
//! [`JavaRandom`] (`nextDouble`, exactly `java.util.Random.nextDouble`).
//! `hs` ignores that generator: its constructor builds the 32 frame images
//! with its own `new Random(100L)`, as pinned by PRESENT-001-C01. The seeded
//! replay is an oracle protocol, not the game's unseeded random order.
//!
//! The atlas helper writes the animated 16x16 tiles into the loaded 256x256
//! terrain image at the pinned icon index. `ji.a()V` uploads `aw.e` by `aw.e`
//! tiles starting there (`e` is 1 except for the two flowing families, where
//! it is 2), once per rendered frame; only mip 0 is written because the viewer
//! sampler clamps LOD to 0.

use beta_core::java_random::JavaRandom;
use beta_core::math::sin;

/// One `aw.a` image: 16x16 RGBA texels.
pub const IMAGE_BYTES: usize = 1024;
/// Terrain atlas edge in texels.
pub const ATLAS_SIZE: u32 = 256;
/// One animated tile edge in texels.
pub const TILE_SIZE: u32 = 16;
/// Bytes of one 256x256 RGBA terrain atlas.
pub const ATLAS_BYTES: usize = (ATLAS_SIZE * ATLAS_SIZE * 4) as usize;
/// `if` and `oh` upload a 2x2 tile block; the other four upload one tile.
const MAX_FRAME_TILES: usize = 12;
const PI: f32 = std::f32::consts::PI;

/// The six animated terrain textures, keyed by pinned obfuscated class name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextureFxKind {
    /// `cg` — still water.
    Cg,
    /// `if` — flowing water.
    If,
    /// `hs` — nether portal.
    Hs,
    /// `sd` — flame.
    Sd,
    /// `vs` — still lava.
    Vs,
    /// `oh` — flowing lava.
    Oh,
}

impl TextureFxKind {
    /// Native type order used by the fixture (`cg, if, hs, sd, vs, oh`).
    pub const ALL: [Self; 6] = [Self::Cg, Self::If, Self::Hs, Self::Sd, Self::Vs, Self::Oh];

    /// Pinned obfuscated class name. Used by the fixture tests to key rows.
    #[allow(dead_code)]
    #[must_use]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Cg => "cg",
            Self::If => "if",
            Self::Hs => "hs",
            Self::Sd => "sd",
            Self::Vs => "vs",
            Self::Oh => "oh",
        }
    }

    /// Parses a pinned obfuscated class name. Used by the fixture tests.
    #[allow(dead_code)]
    #[must_use]
    pub fn from_native_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.native_name() == name)
    }

    /// `aw.b` icon index for the pinned scenario (`sd(0)` for the flame).
    #[must_use]
    pub const fn pinned_icon(self) -> usize {
        match self {
            Self::Cg => 237,
            Self::If => 238,
            Self::Hs => 14,
            Self::Sd => 31,
            Self::Vs => 205,
            Self::Oh => 206,
        }
    }

    /// `aw.e`: tile-grid edge uploaded around the icon index.
    #[must_use]
    pub const fn tile_grid(self) -> u32 {
        match self {
            Self::If | Self::Oh => 2,
            Self::Cg | Self::Hs | Self::Sd | Self::Vs => 1,
        }
    }
}

/// Per-class state. Each variant mirrors the fields of one original class.
enum FxState {
    Water(Water),
    WaterFlow(WaterFlow),
    Portal(Box<Portal>),
    Flame(Flame),
    Lava(Lava),
    LavaFlow(LavaFlow),
}

/// `cg` fields (`aw` base fields live in [`TextureFx`]).
struct Water {
    g: [f32; 256],
    h: [f32; 256],
    i: [f32; 256],
    j: [f32; 256],
}

/// `if` fields: the `cg` buffers plus the frame counter `k`.
struct WaterFlow {
    g: [f32; 256],
    h: [f32; 256],
    i: [f32; 256],
    j: [f32; 256],
    k: i32,
}

impl WaterFlow {
    fn new() -> Self {
        Self {
            g: [0.0; 256],
            h: [0.0; 256],
            i: [0.0; 256],
            j: [0.0; 256],
            k: 0,
        }
    }
}

/// `hs` fields: frame counter and 32 cached images. The constructor's
/// `new java.util.Random(100L)` is a local, not a field, exactly as in the
/// original class.
struct Portal {
    g: i32,
    h: [[u8; IMAGE_BYTES]; 32],
}

/// `sd` fields.
struct Flame {
    g: [f32; 320],
    h: [f32; 320],
}

/// `vs` fields.
struct Lava {
    g: [f32; 256],
    h: [f32; 256],
    i: [f32; 256],
    j: [f32; 256],
}

impl Lava {
    fn new() -> Self {
        Self {
            g: [0.0; 256],
            h: [0.0; 256],
            i: [0.0; 256],
            j: [0.0; 256],
        }
    }
}

/// `oh` fields.
struct LavaFlow {
    g: [f32; 256],
    h: [f32; 256],
    i: [f32; 256],
    j: [f32; 256],
    k: i32,
}

impl LavaFlow {
    fn new() -> Self {
        Self {
            g: [0.0; 256],
            h: [0.0; 256],
            i: [0.0; 256],
            j: [0.0; 256],
            k: 0,
        }
    }
}

/// One animated texture: the `aw` base fields plus the subclass state.
pub struct TextureFx {
    image: [u8; IMAGE_BYTES],
    icon: usize,
    tiles: u32,
    /// `aw.c`, set from `kv.g` (fancy graphics) by `ji.a()V`.
    fancy: bool,
    state: FxState,
}

impl TextureFx {
    /// Constructs one fresh animation exactly like the native constructor
    /// (including the portal's 32 frame images built with its fixed-seed
    /// generator).
    #[must_use]
    pub fn new(kind: TextureFxKind) -> Self {
        let state = match kind {
            TextureFxKind::Cg => FxState::Water(Water::new()),
            TextureFxKind::If => FxState::WaterFlow(WaterFlow::new()),
            TextureFxKind::Hs => FxState::Portal(Box::new(Portal::new())),
            TextureFxKind::Sd => FxState::Flame(Flame::new()),
            TextureFxKind::Vs => FxState::Lava(Lava::new()),
            TextureFxKind::Oh => FxState::LavaFlow(LavaFlow::new()),
        };
        Self {
            image: [0; IMAGE_BYTES],
            icon: kind.pinned_icon(),
            tiles: kind.tile_grid(),
            fancy: false,
            state,
        }
    }

    /// Current `aw.a` image.
    #[must_use]
    pub const fn image(&self) -> &[u8; IMAGE_BYTES] {
        &self.image
    }

    /// Current `aw.b` icon index.
    #[must_use]
    pub const fn icon(&self) -> usize {
        self.icon
    }

    /// `aw.e` tile-grid edge.
    #[must_use]
    pub const fn tile_grid(&self) -> u32 {
        self.tiles
    }

    /// One `aw.a()V` frame. `random` replays the `java.util.Random` behind
    /// `Math.random()`; `hs` ignores it because its images come from the
    /// constructor's own `Random(100L)`.
    pub fn tick(&mut self, random: &mut JavaRandom) {
        match &mut self.state {
            FxState::Water(state) => state.tick(&mut self.image, self.fancy, random),
            FxState::WaterFlow(state) => state.tick(&mut self.image, self.fancy, random),
            FxState::Portal(state) => state.tick(&mut self.image, self.fancy),
            FxState::Flame(state) => state.tick(&mut self.image, self.fancy, random),
            FxState::Lava(state) => state.tick(&mut self.image, self.fancy, random),
            FxState::LavaFlow(state) => state.tick(&mut self.image, self.fancy, random),
        }
    }
}

/// Native `aw.a(ji)` mip-0 equivalent of one written tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasTile {
    pub x: u32,
    pub y: u32,
    pub image: [u8; IMAGE_BYTES],
}

/// The six animations of the client's terrain atlas plus the shared
/// `Math.random()`-equivalent generator.
pub struct TextureAnimations {
    animations: [TextureFx; 6],
    random: JavaRandom,
}

impl TextureAnimations {
    /// Builds the six computed terrain animations. The shared generator is a
    /// viewer determinism choice: in the native client the animations draw
    /// from the one unseeded `Math.random()` in registration order.
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self {
            animations: TextureFxKind::ALL.map(TextureFx::new),
            random: JavaRandom::new(seed),
        }
    }

    /// Ticks every animation once (one rendered frame), writes its tiles into
    /// `atlas` (256x256 RGBA) and returns the tiles to upload to mip 0.
    pub fn tick_frame(&mut self, atlas: &mut [u8]) -> Vec<AtlasTile> {
        assert_eq!(
            atlas.len(),
            ATLAS_BYTES,
            "terrain atlas must be 256x256 RGBA"
        );
        let mut tiles = Vec::with_capacity(MAX_FRAME_TILES);
        for animation in &mut self.animations {
            animation.tick(&mut self.random);
            let icon_x = (animation.icon() as u32 % 16) * TILE_SIZE;
            let icon_y = (animation.icon() as u32 / 16) * TILE_SIZE;
            for offset_y in 0..animation.tile_grid() {
                for offset_x in 0..animation.tile_grid() {
                    let x = icon_x + offset_x * TILE_SIZE;
                    let y = icon_y + offset_y * TILE_SIZE;
                    write_tile(atlas, x, y, animation.image());
                    tiles.push(AtlasTile {
                        x,
                        y,
                        image: *animation.image(),
                    });
                }
            }
        }
        tiles
    }
}

fn write_tile(atlas: &mut [u8], x: u32, y: u32, image: &[u8; IMAGE_BYTES]) {
    for row in 0..TILE_SIZE {
        let start = (((y + row) * ATLAS_SIZE + x) * 4) as usize;
        let source = (row * TILE_SIZE * 4) as usize;
        atlas[start..start + (TILE_SIZE * 4) as usize]
            .copy_from_slice(&image[source..source + (TILE_SIZE * 4) as usize]);
    }
}

/// `aw.a(ji)` fancy-graphics blend shared by every subclass (`kv.g`).
fn fancy_blend(rgb: &mut [i32; 3]) {
    let [red, green, blue] = *rgb;
    rgb[0] = (red * 30 + green * 59 + blue * 11) / 100;
    rgb[1] = (red * 30 + green * 70) / 100;
    rgb[2] = (red * 30 + blue * 70) / 100;
}

fn store_pixel(
    image: &mut [u8; IMAGE_BYTES],
    index: usize,
    red: i32,
    green: i32,
    blue: i32,
    alpha: i32,
) {
    image[index * 4] = red as u8;
    image[index * 4 + 1] = green as u8;
    image[index * 4 + 2] = blue as u8;
    image[index * 4 + 3] = alpha as u8;
}

fn clamp_unit(value: f32) -> f32 {
    // Native order is `if (f > 1) f = 1; if (f < 0) f = 0;`; clamp is equal
    // for every value that can occur here (it differs only for NaN bounds).
    value.clamp(0.0, 1.0)
}

impl Water {
    fn new() -> Self {
        Self {
            g: [0.0; 256],
            h: [0.0; 256],
            i: [0.0; 256],
            j: [0.0; 256],
        }
    }

    /// `cg.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool, random: &mut JavaRandom) {
        for x in 0..16i32 {
            for y in 0..16i32 {
                let mut sample = 0.0f32;
                let wave_y = (sin(y as f32 * PI * 2.0 / 16.0) * 1.2) as i32;
                let wave_x = (sin(x as f32 * PI * 2.0 / 16.0) * 1.2) as i32;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let index = ((x + dx + wave_y) & 15) + ((y + dy + wave_x) & 15) * 16;
                        sample += self.g[index as usize];
                    }
                }
                let index = (x + y * 16) as usize;
                self.h[index] = sample / 10.0
                    + (self.i[(x & 15) as usize + (y & 15) as usize * 16]
                        + self.i[((x + 1) & 15) as usize + (y & 15) as usize * 16]
                        + self.i[((x + 1) & 15) as usize + ((y + 1) & 15) as usize * 16]
                        + self.i[(x & 15) as usize + ((y + 1) & 15) as usize * 16])
                        / 4.0
                        * 0.8;
                self.i[index] += self.j[index] * 0.01;
                if self.i[index] < 0.0 {
                    self.i[index] = 0.0;
                }
                self.j[index] -= 0.06;
                if random.next_double() < 0.005 {
                    self.j[index] = 1.5;
                }
            }
        }
        std::mem::swap(&mut self.g, &mut self.h);
        for index in 0..256 {
            let f = clamp_unit(self.g[index] * 2.0);
            let mut rgb = [
                (f * 100.0 + 155.0) as i32,
                (f * f * 255.0) as i32,
                (f * f * f * f * 128.0) as i32,
            ];
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index, rgb[0], rgb[1], rgb[2], 255);
        }
    }
}

impl WaterFlow {
    /// `if.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool, random: &mut JavaRandom) {
        self.k = self.k.wrapping_add(1);
        for x in 0..16i32 {
            for y in 0..16i32 {
                let mut sample = 0.0f32;
                let wave_y = (sin(y as f32 * PI * 2.0 / 16.0) * 1.2) as i32;
                let wave_x = (sin(x as f32 * PI * 2.0 / 16.0) * 1.2) as i32;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let index = ((x + dx + wave_y) & 15) + ((y + dy + wave_x) & 15) * 16;
                        sample += self.g[index as usize];
                    }
                }
                let index = (x + y * 16) as usize;
                self.h[index] = sample / 10.0
                    + (self.i[(x & 15) as usize + (y & 15) as usize * 16]
                        + self.i[((x + 1) & 15) as usize + (y & 15) as usize * 16]
                        + self.i[((x + 1) & 15) as usize + ((y + 1) & 15) as usize * 16]
                        + self.i[(x & 15) as usize + ((y + 1) & 15) as usize * 16])
                        / 4.0
                        * 0.8;
                self.i[index] += self.j[index] * 0.01;
                if self.i[index] < 0.0 {
                    self.i[index] = 0.0;
                }
                self.j[index] -= 0.06;
                if random.next_double() < 0.005 {
                    self.j[index] = 1.5;
                }
            }
        }
        std::mem::swap(&mut self.g, &mut self.h);
        for index in 0..256i32 {
            let shift = (self.k / 3).wrapping_mul(16);
            let source = (index.wrapping_sub(shift) & 255) as usize;
            let f = clamp_unit(self.g[source] * 2.0);
            let mut rgb = [
                (f * 100.0 + 155.0) as i32,
                (f * f * 255.0) as i32,
                (f * f * f * f * 128.0) as i32,
            ];
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index as usize, rgb[0], rgb[1], rgb[2], 255);
        }
    }
}

impl Lava {
    /// `vs.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool, random: &mut JavaRandom) {
        for x in 0..16i32 {
            for y in 0..16i32 {
                let mut sample = 0.0f32;
                let mut dx = x - 1;
                while dx <= x + 1 {
                    sample += self.g[((dx & 15) + (y & 15) * 16) as usize];
                    dx += 1;
                }
                let index = (x + y * 16) as usize;
                self.h[index] = sample / 3.3 + self.i[index] * 0.8;
            }
        }
        for x in 0..16i32 {
            for y in 0..16i32 {
                let index = (x + y * 16) as usize;
                self.i[index] += self.j[index] * 0.05;
                if self.i[index] < 0.0 {
                    self.i[index] = 0.0;
                }
                self.j[index] -= 0.1;
                if random.next_double() < 0.05 {
                    self.j[index] = 0.5;
                }
            }
        }
        std::mem::swap(&mut self.g, &mut self.h);
        for index in 0..256 {
            let f = clamp_unit(self.g[index]);
            let square = f * f;
            let mut rgb = [
                (32.0 + square * 32.0) as i32,
                (50.0 + square * 64.0) as i32,
                255,
            ];
            let alpha = (146.0 + square * 50.0) as i32;
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index, rgb[0], rgb[1], rgb[2], alpha);
        }
    }
}

impl LavaFlow {
    /// `oh.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool, random: &mut JavaRandom) {
        self.k = self.k.wrapping_add(1);
        for x in 0..16i32 {
            for y in 0..16i32 {
                let mut sample = 0.0f32;
                let mut dy = y - 2;
                while dy <= y {
                    sample += self.g[((x & 15) + (dy & 15) * 16) as usize];
                    dy += 1;
                }
                let index = (x + y * 16) as usize;
                self.h[index] = sample / 3.2 + self.i[index] * 0.8;
            }
        }
        for x in 0..16i32 {
            for y in 0..16i32 {
                let index = (x + y * 16) as usize;
                self.i[index] += self.j[index] * 0.05;
                if self.i[index] < 0.0 {
                    self.i[index] = 0.0;
                }
                self.j[index] -= 0.3;
                if random.next_double() < 0.2 {
                    self.j[index] = 0.5;
                }
            }
        }
        std::mem::swap(&mut self.g, &mut self.h);
        for index in 0..256i32 {
            let source = (index.wrapping_sub(self.k.wrapping_mul(16)) & 255) as usize;
            let f = clamp_unit(self.g[source]);
            let square = f * f;
            let mut rgb = [
                (32.0 + square * 32.0) as i32,
                (50.0 + square * 64.0) as i32,
                255,
            ];
            let alpha = (146.0 + square * 50.0) as i32;
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index as usize, rgb[0], rgb[1], rgb[2], alpha);
        }
    }
}

impl Flame {
    fn new() -> Self {
        Self {
            g: [0.0; 320],
            h: [0.0; 320],
        }
    }

    /// `sd.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool, random: &mut JavaRandom) {
        for x in 0..16i32 {
            for y in 0..20i32 {
                let mut count = 18i32;
                let mut sample = self.g[(x + (y + 1) % 20 * 16) as usize] * count as f32;
                for dx in x - 1..=x + 1 {
                    for dy in y..=y + 1 {
                        if dx >= 0 && dy >= 0 && dx < 16 && dy < 20 {
                            sample += self.g[(dx + dy * 16) as usize];
                        }
                        count += 1;
                    }
                }
                let index = (x + y * 16) as usize;
                self.h[index] = sample / (count as f32 * 1.06);
                if y >= 19 {
                    self.h[index] =
                        (random.next_double() * random.next_double() * random.next_double() * 4.0
                            + random.next_double() * 0.1
                            + 0.2) as f32;
                }
            }
        }
        std::mem::swap(&mut self.g, &mut self.h);
        for index in 0..256 {
            let f = clamp_unit(self.g[index] * 1.8);
            let mut rgb = [
                (f * 155.0 + 100.0) as i32,
                (f * f * 255.0) as i32,
                (f * f * f * f * f * f * f * f * f * f * 255.0) as i32,
            ];
            let alpha = if f < 0.5 { 0 } else { 255 };
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index, rgb[0], rgb[1], rgb[2], alpha);
        }
    }
}

impl Portal {
    /// `hs.<init>()V`: builds the 32 frame images with the class's own
    /// `new java.util.Random(100L)`.
    fn new() -> Self {
        let mut random = JavaRandom::new(100);
        let mut h = [[0u8; IMAGE_BYTES]; 32];
        for frame in 0..32i32 {
            let image = &mut h[frame as usize];
            for x in 0..16i32 {
                for y in 0..16i32 {
                    let mut sample = 0.0f32;
                    for ring in 0..2i32 {
                        let offset = (ring * 8) as f32;
                        let mut px = (x as f32 - offset) / 16.0 * 2.0;
                        let mut py = (y as f32 - offset) / 16.0 * 2.0;
                        if px < -1.0 {
                            px += 2.0;
                        }
                        if px >= 1.0 {
                            px -= 2.0;
                        }
                        if py < -1.0 {
                            py += 2.0;
                        }
                        if py >= 1.0 {
                            py -= 2.0;
                        }
                        let radius = px * px + py * py;
                        let mut wave = (f64::from(py)).atan2(f64::from(px)) as f32
                            + (frame as f32 / 32.0 * PI * 2.0 - radius * 10.0 + (ring * 2) as f32)
                                * ((ring * 2 - 1) as f32);
                        wave = (sin(wave) + 1.0) / 2.0;
                        wave /= radius + 1.0;
                        sample += wave * 0.5;
                    }
                    sample += random.next_float() * 0.1;
                    let red = (sample * 100.0 + 155.0) as i32;
                    let green = (sample * sample * 200.0 + 55.0) as i32;
                    let blue = (sample * sample * sample * sample * 255.0) as i32;
                    let alpha = (sample * 100.0 + 155.0) as i32;
                    let pixel = (y * 16 + x) as usize;
                    image[pixel * 4] = green as u8;
                    image[pixel * 4 + 1] = blue as u8;
                    image[pixel * 4 + 2] = red as u8;
                    image[pixel * 4 + 3] = alpha as u8;
                }
            }
        }
        Self { g: 0, h }
    }

    /// `hs.a()V`.
    fn tick(&mut self, image: &mut [u8; IMAGE_BYTES], fancy: bool) {
        self.g = self.g.wrapping_add(1);
        let source = self.h[(self.g & 31) as usize];
        for index in 0..256 {
            let mut rgb = [
                i32::from(source[index * 4]),
                i32::from(source[index * 4 + 1]),
                i32::from(source[index * 4 + 2]),
            ];
            let alpha = i32::from(source[index * 4 + 3]);
            if fancy {
                fancy_blend(&mut rgb);
            }
            store_pixel(image, index, rgb[0], rgb[1], rgb[2], alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;

    const NATIVE: &str = include_str!("../../../tests/fixtures/texture_animation/native.tsv");
    const FRAMES: &str = include_str!("../../../tests/fixtures/texture_animation/frames.tsv");
    const SEEDS: [i64; 3] = [0, 1, 1234];
    const FRAME_COUNT: usize = 64;

    type Key = (TextureFxKind, i64, usize);
    type Images = BTreeMap<Key, [u8; IMAGE_BYTES]>;

    fn replay_all() -> Images {
        let mut images = BTreeMap::new();
        for kind in TextureFxKind::ALL {
            for seed in SEEDS {
                let mut animation = TextureFx::new(kind);
                let mut random = JavaRandom::new(seed);
                for frame in 0..FRAME_COUNT {
                    animation.tick(&mut random);
                    images.insert((kind, seed, frame), *animation.image());
                }
            }
        }
        images
    }

    fn sha256(image: &[u8; IMAGE_BYTES]) -> String {
        let digest = Sha256::digest(image);
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn parse_native() -> Vec<(Key, usize, String)> {
        NATIVE
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 5, "{line}");
                let key = (
                    TextureFxKind::from_native_name(fields[0]).expect("known type"),
                    fields[1].parse().expect("seed"),
                    fields[2].parse().expect("frame"),
                );
                (key, fields[3].parse().expect("icon"), fields[4].to_owned())
            })
            .collect()
    }

    fn parse_frames() -> Vec<(Key, String)> {
        FRAMES
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 4, "{line}");
                (
                    (
                        TextureFxKind::from_native_name(fields[0]).expect("known type"),
                        fields[1].parse().expect("seed"),
                        fields[2].parse().expect("frame"),
                    ),
                    fields[3].to_owned(),
                )
            })
            .collect()
    }

    fn check(
        images: &Images,
        native: &[(Key, usize, String)],
        frames: &[(Key, String)],
    ) -> Result<(), String> {
        for (key, icon, digest) in native {
            let image = images.get(key).ok_or_else(|| format!("missing {key:?}"))?;
            if *icon != key.0.pinned_icon() {
                return Err(format!("icon mismatch for {key:?}"));
            }
            let actual = sha256(image);
            if actual != *digest {
                return Err(format!(
                    "frame hash mismatch for {key:?}: {actual} != {digest}"
                ));
            }
        }
        for (key, hex) in frames {
            let image = images.get(key).ok_or_else(|| format!("missing {key:?}"))?;
            let expected: Vec<u8> = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("hex"))
                .collect();
            if expected.as_slice() != image.as_slice() {
                return Err(format!("full frame mismatch for {key:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn replays_every_native_frame_hash() {
        let images = replay_all();
        let native = parse_native();
        assert_eq!(native.len(), 1152);
        assert_eq!(check(&images, &native, &parse_frames()), Ok(()));
    }

    #[test]
    fn pinned_full_frames_match() {
        let images = replay_all();
        let frames = parse_frames();
        assert_eq!(frames.len(), 10);
        for (key, hex) in frames {
            let expected: Vec<u8> = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("hex"))
                .collect();
            assert_eq!(expected.as_slice(), images[&key].as_slice(), "{key:?}");
        }
    }

    #[test]
    fn portal_is_seed_independent() {
        let images = replay_all();
        for frame in 0..FRAME_COUNT {
            let first = images[&(TextureFxKind::Hs, 0, frame)];
            for seed in SEEDS {
                assert_eq!(images[&(TextureFxKind::Hs, seed, frame)], first);
            }
        }
    }

    #[test]
    fn rejects_wrong_seed_type_or_frame() {
        let base = replay_all();
        let native = parse_native();
        let frames = parse_frames();
        for wrong in [
            (TextureFxKind::Cg, 1, 7),
            (TextureFxKind::Hs, 0, 31),
            (TextureFxKind::Sd, 1234, 63),
        ] {
            let mut images = base.clone();
            images.remove(&wrong);
            assert!(check(&images, &native, &frames).is_err(), "{wrong:?}");
        }
        let (right, wrong) = ((TextureFxKind::Vs, 0, 63), (TextureFxKind::Vs, 0, 0));
        assert_ne!(base[&right], base[&wrong]);
        let mut images = base.clone();
        images.insert(right, base[&wrong]);
        assert!(check(&images, &native, &frames).is_err());
    }

    #[test]
    fn atlas_update_touches_only_animated_tiles() {
        let mut atlas = vec![0u8; ATLAS_BYTES];
        for (index, byte) in atlas.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        let before = atlas.clone();
        let mut animations = TextureAnimations::new(1234);
        let tiles = animations.tick_frame(&mut atlas);

        // One tile per animation plus the extra 2x2 block of `if` and `oh`.
        let expected: std::collections::BTreeSet<(u32, u32)> = TextureFxKind::ALL
            .into_iter()
            .flat_map(|kind| {
                let icon = kind.pinned_icon() as u32;
                let (base_x, base_y) = ((icon % 16) * 16, (icon / 16) * 16);
                (0..kind.tile_grid()).flat_map(move |offset_y| {
                    (0..kind.tile_grid())
                        .map(move |offset_x| (base_x + offset_x * 16, base_y + offset_y * 16))
                })
            })
            .collect();
        assert_eq!(tiles.len(), MAX_FRAME_TILES);
        let touched: std::collections::BTreeSet<(u32, u32)> =
            tiles.iter().map(|tile| (tile.x, tile.y)).collect();
        assert_eq!(touched, expected);

        for y in (0..ATLAS_SIZE).step_by(TILE_SIZE as usize) {
            for x in (0..ATLAS_SIZE).step_by(TILE_SIZE as usize) {
                let start = ((y * ATLAS_SIZE + x) * 4) as usize;
                let animated = tiles.iter().find(|tile| (tile.x, tile.y) == (x, y));
                for row in 0..TILE_SIZE as usize {
                    let row_start = start + row * ATLAS_SIZE as usize * 4;
                    let span = row_start..row_start + 64;
                    if let Some(tile) = animated {
                        let source = row * 64;
                        assert_eq!(
                            &atlas[span.clone()],
                            &tile.image[source..source + 64],
                            "animated tile ({x},{y}) row {row}"
                        );
                    } else {
                        // Non-animated tiles stay byte-identical.
                        assert_eq!(
                            &atlas[span.clone()],
                            &before[span],
                            "static tile ({x},{y}) row {row}"
                        );
                    }
                }
            }
        }
    }
}
