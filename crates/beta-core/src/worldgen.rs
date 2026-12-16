//! Deterministic terrain generation for Minecraft Beta 1.7.3.
//!
//! `WorldType::Normal` is the native `xa.a(0)` / `yf` pipeline: climate and
//! biome arrays, the 5×17×5 terrain density cube, the surface pass, cave
//! carving and the chunk height map. `WorldType::Hell` is the native
//! `xa.a(-1)` / `wd` / `qn` pipeline: seven Perlin octave generators, the
//! Nether density cube, the bedrock/lava/soul-sand/gravel column pass and Hell
//! caves (`pk`). `WorldType::LargeBiomes` is the native `xa.a(1)` / `ay` /
//! `jd` pipeline: the same climate manager (`xv`) and cave generator (`sq`),
//! but a 3×33×3 density cube sampled on a horizontally stretched noise grid
//! and a simpler terrain/surface pass. Beta 1.7.3 has no Flat world type
//! (`xa.a(int)` maps -1/0/1 and returns null otherwise; `docs/tasks` and the
//! WORLDGEN-EXT-001 fixture record that as an unsupported determination), so
//! no Flat generator exists here. Population, ores, structures and persistence
//! are out of scope. Floating-point operation order and `java.util.Random`
//! consumption follow the pinned client so that the observable arrays match
//! bit for bit.

use crate::{
    java_random::JavaRandom,
    light::opacity_level,
    noise::{PerlinOctaveNoise, WeirdOctaveNoise},
};
use std::{error::Error, fmt};

const AIR: u8 = 0;
const STONE: u8 = 1;
const GRASS: u8 = 2;
const DIRT: u8 = 3;
const BEDROCK: u8 = 7;
const WATER_MOVING: u8 = 8;
const WATER: u8 = 9;
const SAND: u8 = 12;
const GRAVEL: u8 = 13;
const SANDSTONE: u8 = 24;
const LAVA_MOVING: u8 = 10;
const ICE: u8 = 79;
/// Native `uu.bc`: Netherrack.
const HELL_ROCK: u8 = 87;
/// Native `uu.bd`: soul sand (the client's "Hell sand").
const HELL_SAND: u8 = 88;
/// Native `uu.E` (id 11), the lava block `qn` places in the Nether.
const HELL_LAVA: u8 = 11;

const NOISE_WIDTH: usize = 5;
const NOISE_HEIGHT: usize = 17;

/// World kinds supported by the generator: `Normal` (`rh`/`yf`),
/// `Hell` (`wd`/`qn`, the Nether) and `LargeBiomes` (`ay`/`jd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldType {
    Normal,
    Hell,
    LargeBiomes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldGenError {
    UnsupportedWorldType,
}

impl fmt::Display for WorldGenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedWorldType => f.write_str("only the normal world type is supported"),
        }
    }
}

impl Error for WorldGenError {}

/// Complete native chunk capture in the frozen A01 contract.
#[derive(Clone, Debug)]
pub struct GeneratedChunk {
    pub blocks: Box<[u8; 32_768]>,
    pub metadata: Box<[u8; 16_384]>,
    pub height_map: [u8; 256],
    pub biomes: [u8; 256],
    pub temperature: [f64; 256],
    pub rainfall: [f64; 256],
    pub mixing: [f64; 256],
}

/// Raw native octave arrays `yf.d/e/f/g/h`, captured after the terrain pass.
#[derive(Clone, Debug)]
pub struct NativeNoise {
    pub g: [f64; 25],
    pub h: [f64; 25],
    pub d: [f64; 425],
    pub e: [f64; 425],
    pub f: [f64; 425],
}

/// `generate_chunk` plus the native noise arrays required by the probe.
#[derive(Clone, Debug)]
pub struct GeneratedChunkDetail {
    pub chunk: GeneratedChunk,
    pub noise: NativeNoise,
}

/// Native `qn` arrays required by the DIMENSIONS-003 probe: the 425-value
/// density cube (`qn.o`) and the three 256-value column-noise arrays
/// (`qn.p/q/r`) captured after `getChunk`.
#[derive(Clone, Debug)]
pub struct HellNoise {
    pub density: [f64; 425],
    pub p: [f64; 256],
    pub q: [f64; 256],
    pub r: [f64; 256],
}

/// `generate_hell_chunk_detail` result: the chunk plus the native arrays the
/// Nether probe prints.
#[derive(Clone, Debug)]
pub struct GeneratedHellChunkDetail {
    pub chunk: GeneratedChunk,
    pub noise: HellNoise,
}

/// Raw native octave arrays `jd.g/e/f/h/d` for LargeBiomes: `g`/`h` are the
/// 3×3 horizontal samples and `d`/`e`/`f` the 3×33×3 density samples.
#[derive(Clone, Debug)]
pub struct LargeBiomesNoise {
    pub g: [f64; 9],
    pub h: [f64; 9],
    pub d: [f64; 297],
    pub e: [f64; 297],
    pub f: [f64; 297],
}

/// `generate_large_biomes_chunk_detail` result: the chunk plus the native
/// arrays the WORLDGEN-EXT probe prints.
#[derive(Clone, Debug)]
pub struct GeneratedLargeBiomesChunkDetail {
    pub chunk: GeneratedChunk,
    pub noise: LargeBiomesNoise,
}

/// Generates one chunk for `kind`.
///
/// `WorldType::Hell` uses the Nether generator (`qn`): the returned
/// `GeneratedChunk` has 32768 block ids, all-zero metadata and the native `lm`
/// height map. The Nether has no climate or biome selection, so `biomes`,
/// `temperature`, `rainfall` and `mixing` are documented zero sentinels (the
/// native `hd` biome manager reports `kd.l`/Hell for every position and `qn`
/// never fills climate arrays); the probe does not print them.
pub fn generate_chunk(
    seed: i64,
    cx: i32,
    cz: i32,
    kind: WorldType,
) -> Result<GeneratedChunk, WorldGenError> {
    match kind {
        WorldType::Normal => generate_chunk_detail(seed, cx, cz, kind).map(|detail| detail.chunk),
        WorldType::Hell => Ok(generate_hell_chunk_detail(seed, cx, cz).chunk),
        WorldType::LargeBiomes => Ok(generate_large_biomes_chunk_detail(seed, cx, cz).chunk),
    }
}

/// Generates one chunk together with the captured octave arrays.
///
/// This is the `Normal`-specific detail API (`NativeNoise`); `WorldType::Hell`
/// is rejected here and served by [`generate_hell_chunk_detail`] instead.
pub fn generate_chunk_detail(
    seed: i64,
    cx: i32,
    cz: i32,
    kind: WorldType,
) -> Result<GeneratedChunkDetail, WorldGenError> {
    if kind != WorldType::Normal {
        return Err(WorldGenError::UnsupportedWorldType);
    }
    Ok(Generator::new(seed).generate(cx, cz))
}

/// Generates one Nether chunk with the native `qn` density and column arrays.
pub fn generate_hell_chunk_detail(seed: i64, cx: i32, cz: i32) -> GeneratedHellChunkDetail {
    HellGenerator::new(seed).generate(cx, cz)
}

/// Generates one LargeBiomes chunk (`xa.a(1)` → `ay.b()` → `jd`) with the
/// native `jd.g/h/d/e/f` octave arrays.
pub fn generate_large_biomes_chunk_detail(
    seed: i64,
    cx: i32,
    cz: i32,
) -> GeneratedLargeBiomesChunkDetail {
    LargeBiomesGenerator::new(seed).generate(cx, cz)
}

struct Generator {
    temperature: WeirdOctaveNoise,
    rainfall: WeirdOctaveNoise,
    mixing: WeirdOctaveNoise,
    terrain_0: PerlinOctaveNoise,
    terrain_1: PerlinOctaveNoise,
    terrain_2: PerlinOctaveNoise,
    sand_gravel: PerlinOctaveNoise,
    thickness: PerlinOctaveNoise,
    terrain_3: PerlinOctaveNoise,
    terrain_4: PerlinOctaveNoise,
    seed: i64,
    biome_ids: [u8; 13],
    climate_temperature: [f64; 256],
    climate_rainfall: [f64; 256],
    climate_mixing: [f64; 256],
    noise_g: [f64; 25],
    noise_h: [f64; 25],
    noise_d: [f64; 425],
    noise_e: [f64; 425],
    noise_f: [f64; 425],
}

impl Generator {
    fn new(seed: i64) -> Self {
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(9_871));
        let temperature = WeirdOctaveNoise::new(&mut climate_random, 4);
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(39_811));
        let rainfall = WeirdOctaveNoise::new(&mut climate_random, 4);
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(543_321));
        let mixing = WeirdOctaveNoise::new(&mut climate_random, 2);

        let mut random = JavaRandom::new(seed);
        let terrain_0 = PerlinOctaveNoise::new(&mut random, 16);
        let terrain_1 = PerlinOctaveNoise::new(&mut random, 16);
        let terrain_2 = PerlinOctaveNoise::new(&mut random, 8);
        let sand_gravel = PerlinOctaveNoise::new(&mut random, 4);
        let thickness = PerlinOctaveNoise::new(&mut random, 4);
        let terrain_3 = PerlinOctaveNoise::new(&mut random, 10);
        let terrain_4 = PerlinOctaveNoise::new(&mut random, 16);
        // The native provider consumes one more eight-octave generator after
        // the captured ones; it is unused by terrain-only generation but its
        // RNG consumption is part of the native constructor.
        let _feature_noise = PerlinOctaveNoise::new(&mut random, 8);

        Self {
            // `kd.r` is the biome's grass colour; the oracle records its low byte.
            biome_ids: [88, 72, 49, 49, 49, 49, 49, 49, 49, 49, 57, 57, 49],
            seed,
            temperature,
            rainfall,
            mixing,
            terrain_0,
            terrain_1,
            terrain_2,
            sand_gravel,
            thickness,
            terrain_3,
            terrain_4,
            climate_temperature: [0.0; 256],
            climate_rainfall: [0.0; 256],
            climate_mixing: [0.0; 256],
            noise_g: [0.0; 25],
            noise_h: [0.0; 25],
            noise_d: [0.0; 425],
            noise_e: [0.0; 425],
            noise_f: [0.0; 425],
        }
    }

    fn generate(mut self, cx: i32, cz: i32) -> GeneratedChunkDetail {
        let block_x = cx.wrapping_mul(16);
        let block_z = cz.wrapping_mul(16);

        let biomes = self.fill_biomes(block_x, block_z);
        self.fill_climate(block_x, block_z);

        let mut random = JavaRandom::new(
            (i64::from(cx).wrapping_mul(341_873_128_712))
                .wrapping_add(i64::from(cz).wrapping_mul(132_897_987_541)),
        );

        let mut blocks = Box::new([0_u8; 32_768]);
        self.fill_terrain(cx, cz, &mut blocks);
        self.fill_surface(cx, cz, &mut blocks, &mut random, &biomes);
        carve_caves(cx, cz, &mut blocks, self.seed);

        let height_map = recompute_height_map(&blocks);
        let mut native_biomes = [0_u8; 256];
        for (index, biome) in biomes.iter().enumerate() {
            native_biomes[index] = self.biome_ids[*biome as usize];
        }
        let noise = NativeNoise {
            g: self.noise_g,
            h: self.noise_h,
            d: self.noise_d,
            e: self.noise_e,
            f: self.noise_f,
        };
        GeneratedChunkDetail {
            chunk: GeneratedChunk {
                blocks,
                // Terrain-only generation never writes metadata nibbles.
                metadata: Box::new([0_u8; 16_384]),
                height_map,
                biomes: native_biomes,
                temperature: self.climate_temperature,
                rainfall: self.climate_rainfall,
                mixing: self.climate_mixing,
            },
            noise,
        }
    }

    /// `xv.a(kd[], sx, sz, 16, 16)`: raw climate octaves plus biome lookup.
    fn fill_biomes(&mut self, block_x: i32, block_z: i32) -> [u8; 256] {
        let mut temperature = [0.0_f64; 256];
        let mut rainfall = [0.0_f64; 256];
        let mut mixing = [0.0_f64; 256];
        self.temperature.gen_2d(
            &mut temperature,
            block_x,
            block_z,
            16,
            16,
            0.025_000_000_372_529_03,
            0.025_000_000_372_529_03,
            0.25,
        );
        self.rainfall.gen_2d(
            &mut rainfall,
            block_x,
            block_z,
            16,
            16,
            0.050_000_000_745_058_06,
            0.050_000_000_745_058_06,
            1.0 / 3.0,
        );
        self.mixing.gen_2d(
            &mut mixing,
            block_x,
            block_z,
            16,
            16,
            0.25,
            0.25,
            0.588_235_294_117_647_1,
        );

        let mut biomes = [0_u8; 256];
        for index in 0..256 {
            let wetness = mixing[index] * 1.1 + 0.5;
            let mut temp = (temperature[index] * 0.15 + 0.7) * (1.0 - 0.01) + wetness * 0.01;
            temp = 1.0 - (1.0 - temp) * (1.0 - temp);
            temp = temp.clamp(0.0, 1.0);
            let mut rain = (rainfall[index] * 0.15 + 0.5) * (1.0 - 0.002) + wetness * 0.002;
            rain = rain.clamp(0.0, 1.0);
            let biome = biome_index(temp, rain);
            biomes[index] = biome as u8;
            self.climate_rainfall[index] = rain;
        }
        biomes
    }

    /// `xv.a(double[], sx, sz, 16, 16)`: recomputes temperature and mixing.
    fn fill_climate(&mut self, block_x: i32, block_z: i32) {
        let mut temperature = [0.0_f64; 256];
        let mut mixing = [0.0_f64; 256];
        self.temperature.gen_2d(
            &mut temperature,
            block_x,
            block_z,
            16,
            16,
            0.025_000_000_372_529_03,
            0.025_000_000_372_529_03,
            0.25,
        );
        self.mixing.gen_2d(
            &mut mixing,
            block_x,
            block_z,
            16,
            16,
            0.25,
            0.25,
            0.588_235_294_117_647_1,
        );
        for index in 0..256 {
            let wetness = mixing[index] * 1.1 + 0.5;
            let mut temp = (temperature[index] * 0.15 + 0.7) * (1.0 - 0.01) + wetness * 0.01;
            temp = 1.0 - (1.0 - temp) * (1.0 - temp);
            self.climate_temperature[index] = temp.clamp(0.0, 1.0);
            self.climate_mixing[index] = mixing[index];
        }
    }

    /// `yf.a(cx, cz, blocks, biomes, climate)` density and primitive terrain.
    fn fill_terrain(&mut self, cx: i32, cz: i32, blocks: &mut [u8; 32_768]) {
        let base_x = cx.wrapping_mul(4);
        let base_z = cz.wrapping_mul(4);
        self.terrain_3.gen_2d(
            &mut self.noise_g,
            base_x,
            base_z,
            NOISE_WIDTH,
            NOISE_WIDTH,
            1.121,
            1.121,
        );
        self.terrain_4.gen_2d(
            &mut self.noise_h,
            base_x,
            base_z,
            NOISE_WIDTH,
            NOISE_WIDTH,
            200.0,
            200.0,
        );
        self.terrain_2.gen_3d(
            &mut self.noise_d,
            base_x,
            0,
            base_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412 / 80.0,
            684.412 / 160.0,
            684.412 / 80.0,
        );
        self.terrain_0.gen_3d(
            &mut self.noise_e,
            base_x,
            0,
            base_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412,
            684.412,
            684.412,
        );
        self.terrain_1.gen_3d(
            &mut self.noise_f,
            base_x,
            0,
            base_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412,
            684.412,
            684.412,
        );

        let mut density = [0.0_f64; NOISE_WIDTH * NOISE_HEIGHT * NOISE_WIDTH];
        let stride = 16 / NOISE_WIDTH;
        for x in 0..NOISE_WIDTH {
            let block_x = x * stride + stride / 2;
            for z in 0..NOISE_WIDTH {
                let block_z = z * stride + stride / 2;
                let climate_index = block_x * 16 + block_z;
                let temperature = self.climate_temperature[climate_index];
                let humidity = self.climate_rainfall[climate_index] * temperature;
                let mut modification = (1.0 - humidity) * (1.0 - humidity);
                modification *= modification;
                let mut continental =
                    (self.noise_g[x * NOISE_WIDTH + z] + 256.0) / 512.0 * (1.0 - modification);
                if continental > 1.0 {
                    continental = 1.0;
                }
                let mut erosion = self.noise_h[x * NOISE_WIDTH + z] / 8000.0;
                if erosion < 0.0 {
                    erosion = -erosion * 0.3;
                }
                erosion = erosion * 3.0 - 2.0;
                if erosion < 0.0 {
                    erosion /= 2.0;
                    if erosion < -1.0 {
                        erosion = -1.0;
                    }
                    erosion /= 1.4;
                    erosion /= 2.0;
                    continental = 0.0;
                } else {
                    if erosion > 1.0 {
                        erosion = 1.0;
                    }
                    erosion /= 8.0;
                }
                if continental < 0.0 {
                    continental = 0.0;
                }
                continental += 0.5;
                erosion = erosion * NOISE_HEIGHT as f64 / 16.0;
                let height_offset = NOISE_HEIGHT as f64 / 2.0 + erosion * 4.0;

                for y in 0..NOISE_HEIGHT {
                    let mut vertical = (y as f64 - height_offset) * 12.0 / continental;
                    if vertical < 0.0 {
                        vertical *= 4.0;
                    }
                    let index = (x * NOISE_WIDTH + z) * NOISE_HEIGHT + y;
                    let lower = self.noise_e[index] / 512.0;
                    let upper = self.noise_f[index] / 512.0;
                    let blend = (self.noise_d[index] / 10.0 + 1.0) / 2.0;
                    let mut value = if blend < 0.0 {
                        lower
                    } else if blend > 1.0 {
                        upper
                    } else {
                        lower + (upper - lower) * blend
                    };
                    value -= vertical;
                    if y > NOISE_HEIGHT - 4 {
                        let factor = (y - (NOISE_HEIGHT - 4)) as f32 / 3.0;
                        let factor = f64::from(factor);
                        value = value * (1.0 - factor) + (-10.0 * factor);
                    }
                    density[index] = value;
                }
            }
        }

        let real_width = NOISE_WIDTH - 1;
        let real_height = NOISE_HEIGHT - 1;
        let width_stride = 16 / real_width;
        let height_stride = 128 / real_height;
        for nx in 0..real_width {
            for nz in 0..real_width {
                for ny in 0..real_height {
                    let mut a = density[noise_index(nx, ny, nz)];
                    let mut b = density[noise_index(nx, ny, nz + 1)];
                    let mut c = density[noise_index(nx + 1, ny, nz)];
                    let mut d = density[noise_index(nx + 1, ny, nz + 1)];
                    let step_a = (density[noise_index(nx, ny + 1, nz)] - a) * 0.125;
                    let step_b = (density[noise_index(nx, ny + 1, nz + 1)] - b) * 0.125;
                    let step_c = (density[noise_index(nx + 1, ny + 1, nz)] - c) * 0.125;
                    let step_d = (density[noise_index(nx + 1, ny + 1, nz + 1)] - d) * 0.125;

                    for y_index in 0..height_stride {
                        let y = ny * height_stride + y_index;
                        let x_step = (c - a) * 0.25;
                        let z_step = (d - b) * 0.25;
                        let mut a0 = a;
                        let mut b0 = b;
                        for x_index in 0..width_stride {
                            let x = nx * width_stride + x_index;
                            let a0_step = (b0 - a0) * 0.25;
                            let mut a00 = a0;
                            for z_index in 0..width_stride {
                                let z = nz * width_stride + z_index;
                                let climate_index = x * 16 + z;
                                let temperature = self.climate_temperature[climate_index];
                                let mut id = AIR;
                                if y < 64 {
                                    id = if temperature < 0.5 && y == 63 {
                                        ICE
                                    } else {
                                        WATER
                                    };
                                }
                                if a00 > 0.0 {
                                    id = STONE;
                                }
                                if id != AIR {
                                    let block_index = (x << 11) | (z << 7) | y;
                                    blocks[block_index] = id;
                                }
                                a00 += a0_step;
                            }
                            a0 += x_step;
                            b0 += z_step;
                        }
                        a += step_a;
                        b += step_b;
                        c += step_c;
                        d += step_d;
                    }
                }
            }
        }
    }

    /// The native second terrain pass (`yf.a(cx, cz, blocks, biomes)`).
    fn fill_surface(
        &self,
        cx: i32,
        cz: i32,
        blocks: &mut [u8; 32_768],
        random: &mut JavaRandom,
        biomes: &[u8; 256],
    ) {
        let mut sand = [0.0_f64; 256];
        let mut gravel = [0.0_f64; 256];
        let mut thickness = [0.0_f64; 256];
        let block_x = cx.wrapping_mul(16);
        let block_z = cz.wrapping_mul(16);
        let scale = 1.0 / 32.0;
        self.sand_gravel
            .gen_3d(&mut sand, block_x, 0, block_z, 16, 16, 1, scale, scale, 1.0);
        // The native two-dimensional overload ignores the y argument.
        self.sand_gravel
            .gen_2d(&mut gravel, block_x, block_z, 16, 16, scale, scale);
        // The native thickness call passes `cz*16` as its y argument and zero
        // as its z argument; the result is indexed as x*16 + z.
        self.thickness.gen_3d(
            &mut thickness,
            block_x,
            block_z,
            0,
            16,
            16,
            1,
            scale * 2.0,
            scale * 2.0,
            scale * 2.0,
        );

        for z in 0..16_usize {
            for x in 0..16_usize {
                let climate_index = x * 16 + z;
                let have_sand = sand[climate_index] + random.next_double() * 0.2 > 0.0;
                let have_gravel = gravel[climate_index] + random.next_double() * 0.2 > 3.0;
                let top_thickness =
                    (thickness[climate_index] / 3.0 + 3.0 + random.next_double() * 0.25) as i32;
                let biome = biomes[climate_index];
                let (biome_top, biome_filler) = if biome == 8 || biome == 10 {
                    (SAND, SAND)
                } else {
                    (GRASS, DIRT)
                };
                let mut top = biome_top;
                let mut filler = biome_filler;
                let mut remaining = -1_i32;
                for y in (0..128).rev() {
                    let base = (x << 11) | (z << 7);
                    let index = base | y;
                    if y <= random.next_int_bound(5).unwrap() as usize {
                        blocks[index] = BEDROCK;
                        continue;
                    }
                    match blocks[index] {
                        AIR => remaining = -1,
                        STONE => {
                            if remaining == -1 {
                                if top_thickness <= 0 {
                                    top = AIR;
                                    filler = STONE;
                                } else if (60..=65).contains(&y) {
                                    top = biome_top;
                                    filler = biome_filler;
                                    if have_sand {
                                        top = SAND;
                                        filler = SAND;
                                    } else if have_gravel {
                                        top = AIR;
                                        filler = GRAVEL;
                                    }
                                }
                                if y < 64 && top == AIR {
                                    top = WATER;
                                }
                                remaining = top_thickness;
                                blocks[index] = if y >= 63 { top } else { filler };
                            } else if remaining > 0 {
                                blocks[index] = filler;
                                remaining -= 1;
                                if remaining == 0 && filler == SAND {
                                    remaining = random.next_int_bound(4).unwrap();
                                    filler = SANDSTONE;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

fn noise_index(x: usize, y: usize, z: usize) -> usize {
    (x * NOISE_WIDTH + z) * NOISE_HEIGHT + y
}

/// Native LargeBiomes density grid: `jd` samples 3×33×3 values.
const LARGE_BIOMES_WIDTH: usize = 3;
const LARGE_BIOMES_HEIGHT: usize = 33;

fn large_biomes_index(x: usize, y: usize, z: usize) -> usize {
    (x * LARGE_BIOMES_WIDTH + z) * LARGE_BIOMES_HEIGHT + y
}

/// Native `jd` (the LargeBiomes chunk provider reached through `ay.b()`).
///
/// `jd` builds the same eight Perlin octave generators in the same RNG order
/// as `yf`, but:
/// - the density cube is 3×33×3 sampled at 2-block horizontal resolution with
///   the horizontal noise scale doubled (`684.412 * 2`) while the vertical
///   scale stays `684.412`;
/// - the density formula discards its erosion term and its vertical term, so
///   the density is `blend(d,e,f) - 8.0` with the native top/bottom flattening;
/// - the terrain pass writes only stone/air (no water or ice);
/// - the surface pass has no bedrock and no water fill and takes `kd.p/q`;
/// - caves are the shared `sq` generator, and the height map is `lm.c()`.
///
/// The climate manager is the plain `xv` (the oracle constructs it directly,
/// exactly as `xa` does for the normal world type), so climate and biome arrays
/// are identical to `WorldType::Normal` for the same seed/chunk.
struct LargeBiomesGenerator {
    temperature: WeirdOctaveNoise,
    rainfall: WeirdOctaveNoise,
    mixing: WeirdOctaveNoise,
    terrain_0: PerlinOctaveNoise,
    terrain_1: PerlinOctaveNoise,
    terrain_2: PerlinOctaveNoise,
    thickness: PerlinOctaveNoise,
    terrain_3: PerlinOctaveNoise,
    terrain_4: PerlinOctaveNoise,
    seed: i64,
    biome_ids: [u8; 13],
    climate_temperature: [f64; 256],
    climate_rainfall: [f64; 256],
    climate_mixing: [f64; 256],
    noise_g: [f64; 9],
    noise_h: [f64; 9],
    noise_d: [f64; 297],
    noise_e: [f64; 297],
    noise_f: [f64; 297],
    density: [f64; 297],
}

impl LargeBiomesGenerator {
    /// Native `jd(fd, long)` constructor: same `Random(seed)` octave order as
    /// `yf` (16, 16, 8, 4, 4, 10, 16, 8).
    fn new(seed: i64) -> Self {
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(9_871));
        let temperature = WeirdOctaveNoise::new(&mut climate_random, 4);
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(39_811));
        let rainfall = WeirdOctaveNoise::new(&mut climate_random, 4);
        let mut climate_random = JavaRandom::new(seed.wrapping_mul(543_321));
        let mixing = WeirdOctaveNoise::new(&mut climate_random, 2);

        let mut random = JavaRandom::new(seed);
        let terrain_0 = PerlinOctaveNoise::new(&mut random, 16);
        let terrain_1 = PerlinOctaveNoise::new(&mut random, 16);
        let terrain_2 = PerlinOctaveNoise::new(&mut random, 8);
        // Native `jd` also builds the 4-octave `n` generator here and samples it
        // for sand/gravel arrays the surface pass never reads; constructing it
        // keeps the native RNG consumption, and it is otherwise discarded.
        let _sand_gravel = PerlinOctaveNoise::new(&mut random, 4);
        let thickness = PerlinOctaveNoise::new(&mut random, 4);
        let terrain_3 = PerlinOctaveNoise::new(&mut random, 10);
        let terrain_4 = PerlinOctaveNoise::new(&mut random, 16);
        let _feature_noise = PerlinOctaveNoise::new(&mut random, 8);

        Self {
            biome_ids: [88, 72, 49, 49, 49, 49, 49, 49, 49, 49, 57, 57, 49],
            seed,
            temperature,
            rainfall,
            mixing,
            terrain_0,
            terrain_1,
            terrain_2,
            thickness,
            terrain_3,
            terrain_4,
            climate_temperature: [0.0; 256],
            climate_rainfall: [0.0; 256],
            climate_mixing: [0.0; 256],
            noise_g: [0.0; 9],
            noise_h: [0.0; 9],
            noise_d: [0.0; 297],
            noise_e: [0.0; 297],
            noise_f: [0.0; 297],
            density: [0.0; 297],
        }
    }

    /// Native `jd.b(int,int)` terrain-only path: climate, terrain, surface,
    /// caves and the `lm.c()` height map. Population is out of scope.
    fn generate(mut self, cx: i32, cz: i32) -> GeneratedLargeBiomesChunkDetail {
        let block_x = cx.wrapping_mul(16);
        let block_z = cz.wrapping_mul(16);

        let biomes = self.fill_biomes(block_x, block_z);
        self.fill_climate(block_x, block_z);

        let mut random = JavaRandom::new(
            (i64::from(cx).wrapping_mul(341_873_128_712))
                .wrapping_add(i64::from(cz).wrapping_mul(132_897_987_541)),
        );

        let mut blocks = Box::new([0_u8; 32_768]);
        self.fill_terrain(cx, cz, &mut blocks);
        self.fill_surface(cx, cz, &mut blocks, &mut random, &biomes);
        carve_caves(cx, cz, &mut blocks, self.seed);

        let height_map = recompute_height_map(&blocks);
        let mut native_biomes = [0_u8; 256];
        for (index, biome) in biomes.iter().enumerate() {
            native_biomes[index] = self.biome_ids[*biome as usize];
        }
        let noise = LargeBiomesNoise {
            g: self.noise_g,
            h: self.noise_h,
            d: self.noise_d,
            e: self.noise_e,
            f: self.noise_f,
        };
        GeneratedLargeBiomesChunkDetail {
            chunk: GeneratedChunk {
                blocks,
                // Terrain-only generation never writes metadata nibbles.
                metadata: Box::new([0_u8; 16_384]),
                height_map,
                biomes: native_biomes,
                temperature: self.climate_temperature,
                rainfall: self.climate_rainfall,
                mixing: self.climate_mixing,
            },
            noise,
        }
    }

    /// `xv.a(kd[], sx, sz, 16, 16)`: raw climate octaves plus biome lookup.
    fn fill_biomes(&mut self, block_x: i32, block_z: i32) -> [u8; 256] {
        let mut temperature = [0.0_f64; 256];
        let mut rainfall = [0.0_f64; 256];
        let mut mixing = [0.0_f64; 256];
        self.temperature.gen_2d(
            &mut temperature,
            block_x,
            block_z,
            16,
            16,
            0.025_000_000_372_529_03,
            0.025_000_000_372_529_03,
            0.25,
        );
        self.rainfall.gen_2d(
            &mut rainfall,
            block_x,
            block_z,
            16,
            16,
            0.050_000_000_745_058_06,
            0.050_000_000_745_058_06,
            1.0 / 3.0,
        );
        self.mixing.gen_2d(
            &mut mixing,
            block_x,
            block_z,
            16,
            16,
            0.25,
            0.25,
            0.588_235_294_117_647_1,
        );

        let mut biomes = [0_u8; 256];
        for index in 0..256 {
            let wetness = mixing[index] * 1.1 + 0.5;
            let mut temp = (temperature[index] * 0.15 + 0.7) * (1.0 - 0.01) + wetness * 0.01;
            temp = 1.0 - (1.0 - temp) * (1.0 - temp);
            temp = temp.clamp(0.0, 1.0);
            let mut rain = (rainfall[index] * 0.15 + 0.5) * (1.0 - 0.002) + wetness * 0.002;
            rain = rain.clamp(0.0, 1.0);
            let biome = biome_index(temp, rain);
            biomes[index] = biome as u8;
            self.climate_rainfall[index] = rain;
        }
        biomes
    }

    /// `xv.a(double[], sx, sz, 16, 16)`: recomputes temperature and mixing.
    fn fill_climate(&mut self, block_x: i32, block_z: i32) {
        let mut temperature = [0.0_f64; 256];
        let mut mixing = [0.0_f64; 256];
        self.temperature.gen_2d(
            &mut temperature,
            block_x,
            block_z,
            16,
            16,
            0.025_000_000_372_529_03,
            0.025_000_000_372_529_03,
            0.25,
        );
        self.mixing.gen_2d(
            &mut mixing,
            block_x,
            block_z,
            16,
            16,
            0.25,
            0.25,
            0.588_235_294_117_647_1,
        );
        for index in 0..256 {
            let wetness = mixing[index] * 1.1 + 0.5;
            let mut temp = (temperature[index] * 0.15 + 0.7) * (1.0 - 0.01) + wetness * 0.01;
            temp = 1.0 - (1.0 - temp) * (1.0 - temp);
            self.climate_temperature[index] = temp.clamp(0.0, 1.0);
            self.climate_mixing[index] = mixing[index];
        }
    }

    /// Native `jd.a(double[], int, int, int, int, int, int)`: fills the
    /// 3×33×3 density cube. The native erosion and vertical terms are computed
    /// but discarded (`erosion` is overwritten with zero and the vertical value
    /// is never read), so only the observable formula is reproduced.
    fn fill_density(&mut self, cx: i32, cz: i32) {
        let origin_x = cx.wrapping_mul(2);
        let origin_z = cz.wrapping_mul(2);
        self.terrain_3.gen_2d(
            &mut self.noise_g,
            origin_x,
            origin_z,
            LARGE_BIOMES_WIDTH,
            LARGE_BIOMES_WIDTH,
            1.121,
            1.121,
        );
        self.terrain_4.gen_2d(
            &mut self.noise_h,
            origin_x,
            origin_z,
            LARGE_BIOMES_WIDTH,
            LARGE_BIOMES_WIDTH,
            200.0,
            200.0,
        );
        let horizontal = 684.412 * 2.0;
        self.terrain_2.gen_3d(
            &mut self.noise_d,
            origin_x,
            0,
            origin_z,
            LARGE_BIOMES_WIDTH,
            LARGE_BIOMES_HEIGHT,
            LARGE_BIOMES_WIDTH,
            horizontal / 80.0,
            684.412 / 160.0,
            horizontal / 80.0,
        );
        self.terrain_0.gen_3d(
            &mut self.noise_e,
            origin_x,
            0,
            origin_z,
            LARGE_BIOMES_WIDTH,
            LARGE_BIOMES_HEIGHT,
            LARGE_BIOMES_WIDTH,
            horizontal,
            684.412,
            horizontal,
        );
        self.terrain_1.gen_3d(
            &mut self.noise_f,
            origin_x,
            0,
            origin_z,
            LARGE_BIOMES_WIDTH,
            LARGE_BIOMES_HEIGHT,
            LARGE_BIOMES_WIDTH,
            horizontal,
            684.412,
            horizontal,
        );

        let mut index = 0;
        for _ in 0..LARGE_BIOMES_WIDTH {
            for _ in 0..LARGE_BIOMES_WIDTH {
                // Native `jd` reads the climate arrays here to derive a
                // continental/erosion pair and a vertical term from it, but
                // discards the erosion (sets it to zero) and never reads the
                // vertical value; none of that arithmetic can reach the chunk,
                // so it is not reproduced. The climate arrays themselves are
                // captured for the probe.
                for y in 0..LARGE_BIOMES_HEIGHT {
                    let lower = self.noise_e[index] / 512.0;
                    let upper = self.noise_f[index] / 512.0;
                    let blend = (self.noise_d[index] / 10.0 + 1.0) / 2.0;
                    let mut value = if blend < 0.0 {
                        lower
                    } else if blend > 1.0 {
                        upper
                    } else {
                        lower + (upper - lower) * blend
                    };
                    value -= 8.0;
                    let mut cap = 32_usize;
                    if y > LARGE_BIOMES_HEIGHT - cap {
                        let factor = (y - (LARGE_BIOMES_HEIGHT - cap)) as f32 / (cap - 1) as f32;
                        let factor = f64::from(factor);
                        value = value * (1.0 - factor) + (-30.0 * factor);
                    }
                    cap = 8;
                    if y < cap {
                        let factor = (cap - y) as f32 / (cap - 1) as f32;
                        let factor = f64::from(factor);
                        value = value * (1.0 - factor) + (-30.0 * factor);
                    }
                    self.density[index] = value;
                    index += 1;
                }
            }
        }
    }

    /// Native `jd.a(int, int, byte[], kd[], double[])`: interpolates the
    /// density cube 8×4×8 per cell (2×2×32 cells) and writes stone above zero.
    fn fill_terrain(&mut self, cx: i32, cz: i32, blocks: &mut [u8; 32_768]) {
        self.fill_density(cx, cz);
        for x in 0..2 {
            for z in 0..2 {
                for y in 0..32 {
                    let mut corner_00 = self.density[large_biomes_index(x, y, z)];
                    let mut corner_01 = self.density[large_biomes_index(x, y, z + 1)];
                    let mut corner_10 = self.density[large_biomes_index(x + 1, y, z)];
                    let mut corner_11 = self.density[large_biomes_index(x + 1, y, z + 1)];
                    let y_step_00 =
                        (self.density[large_biomes_index(x, y + 1, z)] - corner_00) * 0.25;
                    let y_step_01 =
                        (self.density[large_biomes_index(x, y + 1, z + 1)] - corner_01) * 0.25;
                    let y_step_10 =
                        (self.density[large_biomes_index(x + 1, y + 1, z)] - corner_10) * 0.25;
                    let y_step_11 =
                        (self.density[large_biomes_index(x + 1, y + 1, z + 1)] - corner_11) * 0.25;
                    for sub_y in 0..4 {
                        let mut level_00 = corner_00;
                        let mut level_01 = corner_01;
                        let x_step_00 = (corner_10 - corner_00) * 0.125;
                        let x_step_01 = (corner_11 - corner_01) * 0.125;
                        for sub_x in 0..8 {
                            let mut block_index =
                                ((sub_x + x * 8) << 11) | ((z * 8) << 7) | (y * 4 + sub_y);
                            let mut value = level_00;
                            let z_step = (level_01 - level_00) * 0.125;
                            for _ in 0..8 {
                                blocks[block_index] = if value > 0.0 { STONE } else { AIR };
                                block_index += 128;
                                value += z_step;
                            }
                            level_00 += x_step_00;
                            level_01 += x_step_01;
                        }
                        corner_00 += y_step_00;
                        corner_01 += y_step_01;
                        corner_10 += y_step_10;
                        corner_11 += y_step_11;
                    }
                }
            }
        }
    }

    /// Native `jd.a(int, int, byte[], kd[])`: column pass without bedrock or
    /// water. The native method also samples the 4-octave `n` generator twice
    /// for unused sand/gravel arrays; those samples have no side effects and are
    /// not read by this pass, so they are omitted.
    fn fill_surface(
        &self,
        cx: i32,
        cz: i32,
        blocks: &mut [u8; 32_768],
        random: &mut JavaRandom,
        biomes: &[u8; 256],
    ) {
        let mut thickness = [0.0_f64; 256];
        let block_x = cx.wrapping_mul(16);
        let block_z = cz.wrapping_mul(16);
        let scale = 1.0 / 32.0;
        self.thickness.gen_3d(
            &mut thickness,
            block_x,
            block_z,
            0,
            16,
            16,
            1,
            scale * 2.0,
            scale * 2.0,
            scale * 2.0,
        );

        for z in 0..16_usize {
            for x in 0..16_usize {
                let column = x * 16 + z;
                let top_thickness =
                    (thickness[column] / 3.0 + 3.0 + random.next_double() * 0.25) as i32;
                let mut remaining = -1_i32;
                let biome = biomes[column];
                // Native `kd.p/q`: 12/12 for Desert and Ice Desert, 2/3 for
                // every other biome in the pinned JAR.
                let (mut top, mut filler) = if biome == 8 || biome == 10 {
                    (SAND, SAND)
                } else {
                    (GRASS, DIRT)
                };
                for y in (0..128_usize).rev() {
                    let index = (x << 11) | (z << 7) | y;
                    match blocks[index] {
                        AIR => remaining = -1,
                        STONE => {
                            if remaining == -1 {
                                if top_thickness <= 0 {
                                    top = AIR;
                                    filler = STONE;
                                }
                                remaining = top_thickness;
                                blocks[index] = top;
                            } else if remaining > 0 {
                                remaining -= 1;
                                blocks[index] = filler;
                                if remaining == 0 && filler == SAND {
                                    remaining = random.next_int_bound(4).unwrap();
                                    filler = SANDSTONE;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Native `kd.a(double, double)` biome table, built with the native f32 lookup.
fn biome_index(temperature: f64, rainfall: f64) -> usize {
    let low = (temperature * 63.0) as i32;
    let high = (rainfall * 63.0) as i32;
    let t = low as f32 / 63.0_f32;
    let h = high as f32 / 63.0_f32;
    let humidity = h * t;
    if t < 0.1 {
        11 // Tundra
    } else if humidity < 0.2 {
        if t < 0.5 {
            11 // Tundra
        } else if t < 0.95 {
            5 // Savanna
        } else {
            8 // Desert
        }
    } else if humidity > 0.5 && t < 0.7 {
        2 // Swampland
    } else if t < 0.5 {
        7 // Taiga
    } else if t < 0.97 {
        if humidity < 0.35 {
            6 // Shrubland
        } else {
            4 // Forest
        }
    } else if humidity < 0.45 {
        9 // Plains
    } else if humidity < 0.9 {
        3 // Seasonal Forest
    } else {
        1 // Rainforest
    }
}

fn recompute_height_map(blocks: &[u8; 32_768]) -> [u8; 256] {
    let mut height_map = [0_u8; 256];
    for x in 0..16_usize {
        for z in 0..16_usize {
            let base = (x << 11) | (z << 7);
            let mut y = 127_usize;
            while y > 0 && opacity_level(blocks[base | (y - 1)]) == 0 {
                y -= 1;
            }
            height_map[z * 16 + x] = y as u8;
        }
    }
    height_map
}

const CAVE_RADIUS: i32 = 8;

fn carve_caves(cx: i32, cz: i32, blocks: &mut [u8; 32_768], seed: i64) {
    let mut random = JavaRandom::new(seed);
    let x_mul = random
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    let z_mul = random
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    for from_cx in cx.wrapping_sub(CAVE_RADIUS)..=cx.wrapping_add(CAVE_RADIUS) {
        for from_cz in cz.wrapping_sub(CAVE_RADIUS)..=cz.wrapping_add(CAVE_RADIUS) {
            let chunk_seed = (i64::from(from_cx).wrapping_mul(x_mul))
                .wrapping_add(i64::from(from_cz).wrapping_mul(z_mul))
                ^ seed;
            random.set_seed(chunk_seed);
            cave_from(from_cx, from_cz, cx, cz, blocks, &mut random);
        }
    }
}

fn cave_from(
    from_cx: i32,
    from_cz: i32,
    cx: i32,
    cz: i32,
    blocks: &mut [u8; 32_768],
    random: &mut JavaRandom,
) {
    let first = random.next_int_bound(40).unwrap();
    let second = random.next_int_bound(first + 1).unwrap();
    let count = random.next_int_bound(second + 1).unwrap();
    if random.next_int_bound(15).unwrap() != 0 {
        return;
    }
    for _ in 0..count {
        let start_x = from_cx
            .wrapping_mul(16)
            .wrapping_add(random.next_int_bound(16).unwrap());
        let low_y = random.next_int_bound(120).unwrap();
        let start_y = random.next_int_bound(low_y + 8).unwrap();
        let start_z = from_cz
            .wrapping_mul(16)
            .wrapping_add(random.next_int_bound(16).unwrap());
        let start = [f64::from(start_x), f64::from(start_y), f64::from(start_z)];
        let mut normal_count = 1;
        if random.next_int_bound(4).unwrap() == 0 {
            let width = random.next_float() * 6.0 + 1.0;
            cave_node(cx, cz, blocks, random, start, width, 0.0, 0.0, -1, -1, 0.5);
            normal_count += random.next_int_bound(4).unwrap();
        }
        for _ in 0..normal_count {
            let yaw = random.next_float() * java_pi_f32() * 2.0;
            let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
            let width = random.next_float() * 2.0 + random.next_float();
            cave_node(cx, cz, blocks, random, start, width, yaw, pitch, 0, 0, 1.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cave_node(
    cx: i32,
    cz: i32,
    blocks: &mut [u8; 32_768],
    chunk_random: &mut JavaRandom,
    mut position: [f64; 3],
    start_width: f32,
    mut yaw: f32,
    mut pitch: f32,
    mut offset: i32,
    mut length: i32,
    height_scale: f64,
) {
    let center_x = f64::from(cx.wrapping_mul(16).wrapping_add(8));
    let center_z = f64::from(cz.wrapping_mul(16).wrapping_add(8));
    let mut random = JavaRandom::new(chunk_random.next_long());

    if length <= 0 {
        let max_length = CAVE_RADIUS * 16 - 16;
        length = max_length - random.next_int_bound(max_length / 4).unwrap();
    }
    let mut auto_offset = false;
    if offset == -1 {
        offset = length / 2;
        auto_offset = true;
    }
    let new_nodes_offset = random.next_int_bound(length / 2).unwrap() + length / 4;
    let stable_pitch = random.next_int_bound(6).unwrap() == 0;
    let mut pitch_scale = 0.0_f32;
    let mut yaw_scale = 0.0_f32;

    for step in offset..length {
        let width =
            1.5 + f64::from(java_sin(step as f32 * java_pi_f32() / length as f32) * start_width);
        let height = width * height_scale;
        let (pitch_sin, pitch_cos) = java_sin_cos(pitch);
        let (yaw_sin, yaw_cos) = java_sin_cos(yaw);
        position[0] += f64::from(yaw_cos * pitch_cos);
        position[1] += f64::from(pitch_sin);
        position[2] += f64::from(yaw_sin * pitch_cos);
        if stable_pitch {
            pitch *= 0.92;
        } else {
            pitch *= 0.7;
        }
        pitch += pitch_scale * 0.1;
        yaw += yaw_scale * 0.1;
        pitch_scale *= 0.9;
        yaw_scale *= 12.0 / 16.0;
        pitch_scale += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
        yaw_scale += (random.next_float() - random.next_float()) * random.next_float() * 4.0;

        if !auto_offset && step == new_nodes_offset && start_width > 1.0 {
            cave_node(
                cx,
                cz,
                blocks,
                chunk_random,
                position,
                random.next_float() * 0.5 + 0.5,
                yaw - java_pi_f32() * 0.5,
                pitch / 3.0,
                step,
                length,
                1.0,
            );
            cave_node(
                cx,
                cz,
                blocks,
                chunk_random,
                position,
                random.next_float() * 0.5 + 0.5,
                yaw + java_pi_f32() * 0.5,
                pitch / 3.0,
                step,
                length,
                1.0,
            );
            return;
        }
        if !auto_offset && random.next_int_bound(4).unwrap() == 0 {
            continue;
        }

        let dx = position[0] - center_x;
        let dz = position[2] - center_z;
        let remaining = f64::from(length - step);
        let cutoff = f64::from(start_width + 2.0 + 16.0);
        if dx * dx + dz * dz - remaining * remaining > cutoff * cutoff {
            return;
        }
        if position[0] < center_x - 16.0 - width * 2.0
            || position[2] < center_z - 16.0 - width * 2.0
            || position[0] > center_x + 16.0 + width * 2.0
            || position[2] > center_z + 16.0 + width * 2.0
        {
            continue;
        }

        let start_x =
            native_floor(position[0] - width).wrapping_sub(cx.wrapping_mul(16).wrapping_add(1));
        let start_y = native_floor(position[1] - height) - 1;
        let start_z =
            native_floor(position[2] - width).wrapping_sub(cz.wrapping_mul(16).wrapping_add(1));
        let end_x =
            native_floor(position[0] + width).wrapping_sub(cx.wrapping_mul(16).wrapping_sub(1));
        let end_y = native_floor(position[1] + height) + 1;
        let end_z =
            native_floor(position[2] + width).wrapping_sub(cz.wrapping_mul(16).wrapping_sub(1));
        let start_x = start_x.max(0) as usize;
        let start_y = start_y.max(1) as usize;
        let start_z = start_z.max(0) as usize;
        let end_x = end_x.clamp(0, 16) as usize;
        let end_y = end_y.clamp(1, 120) as usize;
        let end_z = end_z.clamp(0, 16) as usize;

        let mut skip_node = false;
        'water: for x in start_x..end_x {
            for z in start_z..end_z {
                let mut y = end_y as i32 + 1;
                while y >= start_y as i32 - 1 {
                    if (0..128).contains(&y) {
                        let index = (x << 11) | (z << 7) | (y as usize);
                        let id = blocks[index];
                        if id == WATER || id == WATER_MOVING {
                            skip_node = true;
                            break 'water;
                        }
                        if y != start_y as i32 - 1
                            && x != start_x
                            && x != end_x - 1
                            && z != start_z
                            && z != end_z - 1
                        {
                            y = start_y as i32;
                        }
                    }
                    y -= 1;
                }
            }
        }
        if skip_node {
            continue;
        }

        for x in start_x..end_x {
            let dx = (f64::from((x as i32).wrapping_add(cx.wrapping_mul(16))) + 0.5 - position[0])
                / width;
            for z in start_z..end_z {
                let dz = (f64::from((z as i32).wrapping_add(cz.wrapping_mul(16))) + 0.5
                    - position[2])
                    / width;
                let distance = dx * dx + dz * dz;
                if distance >= 1.0 {
                    continue;
                }
                let mut carving_surface = false;
                for y in (start_y..end_y).rev() {
                    let dy = (f64::from(y as i32) + 0.5 - position[1]) / height;
                    if dy <= -0.7 || distance + dy * dy >= 1.0 {
                        continue;
                    }
                    let index = (x << 11) | (z << 7) | (y + 1);
                    let previous = blocks[index];
                    if previous == GRASS {
                        carving_surface = true;
                    }
                    if previous == STONE || previous == DIRT || previous == GRASS {
                        blocks[index] = if y < 10 { LAVA_MOVING } else { AIR };
                        if carving_surface {
                            let below = (x << 11) | (z << 7) | y;
                            if blocks[below] == DIRT {
                                blocks[below] = GRASS;
                            }
                        }
                    }
                }
            }
        }
        if auto_offset {
            break;
        }
    }
}

fn native_floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) {
        truncated.wrapping_sub(1)
    } else {
        truncated
    }
}

// Mirrors the native `3.1415927F` constant, not the f64 PI.
#[allow(clippy::approx_constant)]
fn java_pi_f32() -> f32 {
    3.141_592_7_f32
}

fn java_sin(value: f32) -> f32 {
    let index = (value * 10_430.378_f32) as i32 as u16;
    java_sin_table(index)
}

fn java_cos(value: f32) -> f32 {
    let index = (value * 10_430.378_f32 + 16_384.0_f32) as i32 as u16;
    java_sin_table(index)
}

fn java_sin_cos(value: f32) -> (f32, f32) {
    (java_sin(value), java_cos(value))
}

fn java_sin_table(index: u16) -> f32 {
    (f64::from(index) * std::f64::consts::PI * 2.0 / 65_536.0).sin() as f32
}

/// Native `qn` (HellRandomLevelSource) terrain-only generator.
///
/// `qn` initialises seven Perlin octave generators in the order
/// `16,16,8,4,4,10,16` (no eighth generator, unlike `yf`). The density cube is
/// the native 5×17×5 grid with the Nether constants `684.412`/`2053.236`,
/// `80/60/80` divisors and the `Math.cos` vertical shape; the terrain pass
/// interpolates it 4×8×4 and writes lava below y=32 when density is not
/// positive, otherwise Netherrack. The column pass adds the bedrock
/// floor/ceiling, the lava sea, soul sand and gravel, then `pk` carves Hell
/// caves. Population (`qn.a(cl,II)`) is not implemented.
struct HellGenerator {
    /// `qn.i` (16 octaves), used for the `qn.d` samples.
    noise_i: PerlinOctaveNoise,
    /// `qn.j` (16 octaves), used for the `qn.e` samples.
    noise_j: PerlinOctaveNoise,
    /// `qn.k` (8 octaves), used for the `qn.c` samples.
    noise_k: PerlinOctaveNoise,
    /// `qn.l` (4 octaves), shared by the `qn.p` and `qn.q` column passes.
    noise_l: PerlinOctaveNoise,
    /// `qn.m` (4 octaves), used for the `qn.r` column pass.
    noise_m: PerlinOctaveNoise,
    /// `qn.a` (10 octaves), used for the `qn.f` samples.
    noise_a: PerlinOctaveNoise,
    /// `qn.b` (16 octaves), used for the `qn.g` samples.
    noise_b: PerlinOctaveNoise,
    seed: i64,
    noise_f: [f64; 25],
    noise_g: [f64; 25],
    noise_c: [f64; 425],
    noise_d: [f64; 425],
    noise_e: [f64; 425],
    density: [f64; 425],
    column_p: [f64; 256],
    column_q: [f64; 256],
    column_r: [f64; 256],
}

impl HellGenerator {
    /// Native `qn(fd, long)` constructor: one `Random(seed)` feeds the seven
    /// octave generators in the native declaration order.
    fn new(seed: i64) -> Self {
        let mut random = JavaRandom::new(seed);
        let noise_i = PerlinOctaveNoise::new(&mut random, 16);
        let noise_j = PerlinOctaveNoise::new(&mut random, 16);
        let noise_k = PerlinOctaveNoise::new(&mut random, 8);
        let noise_l = PerlinOctaveNoise::new(&mut random, 4);
        let noise_m = PerlinOctaveNoise::new(&mut random, 4);
        let noise_a = PerlinOctaveNoise::new(&mut random, 10);
        let noise_b = PerlinOctaveNoise::new(&mut random, 16);
        Self {
            noise_i,
            noise_j,
            noise_k,
            noise_l,
            noise_m,
            noise_a,
            noise_b,
            seed,
            noise_f: [0.0; 25],
            noise_g: [0.0; 25],
            noise_c: [0.0; 425],
            noise_d: [0.0; 425],
            noise_e: [0.0; 425],
            density: [0.0; 425],
            column_p: [0.0; 256],
            column_q: [0.0; 256],
            column_r: [0.0; 256],
        }
    }

    /// Native `qn.b(II)Llm;` getChunk: terrain, columns, Hell caves, height map.
    fn generate(mut self, cx: i32, cz: i32) -> GeneratedHellChunkDetail {
        let mut random = JavaRandom::new(
            (i64::from(cx).wrapping_mul(341_873_128_712))
                .wrapping_add(i64::from(cz).wrapping_mul(132_897_987_541)),
        );
        let mut blocks = Box::new([0_u8; 32_768]);
        self.fill_terrain(cx, cz, &mut blocks);
        self.fill_columns(cx, cz, &mut blocks, &mut random);
        carve_hell_caves(cx, cz, &mut blocks, self.seed);
        let height_map = recompute_height_map(&blocks);
        GeneratedHellChunkDetail {
            chunk: GeneratedChunk {
                blocks,
                metadata: Box::new([0_u8; 16_384]),
                height_map,
                // The Nether has no climate or biome selection: `hd` reports
                // `kd.l`/Hell everywhere and `qn` never fills these arrays.
                biomes: [0_u8; 256],
                temperature: [0.0; 256],
                rainfall: [0.0; 256],
                mixing: [0.0; 256],
            },
            noise: HellNoise {
                density: self.density,
                p: self.column_p,
                q: self.column_q,
                r: self.column_r,
            },
        }
    }

    /// Native `qn.a(int, int, byte[])`: density cube, 4×8×4 interpolation and
    /// primitive Netherrack/lava terrain.
    fn fill_terrain(&mut self, cx: i32, cz: i32, blocks: &mut [u8; 32_768]) {
        self.fill_density(cx, cz);
        for x in 0..4 {
            for z in 0..4 {
                for y in 0..16 {
                    // Native locals d14/d16/d18/d20 are the four y-plane
                    // corners; d22..d28 are their steps towards y+1.
                    let mut corner_00 = self.density[noise_index(x, y, z)];
                    let mut corner_01 = self.density[noise_index(x, y, z + 1)];
                    let mut corner_10 = self.density[noise_index(x + 1, y, z)];
                    let mut corner_11 = self.density[noise_index(x + 1, y, z + 1)];
                    let y_step_00 = (self.density[noise_index(x, y + 1, z)] - corner_00) * 0.125;
                    let y_step_01 =
                        (self.density[noise_index(x, y + 1, z + 1)] - corner_01) * 0.125;
                    let y_step_10 =
                        (self.density[noise_index(x + 1, y + 1, z)] - corner_10) * 0.125;
                    let y_step_11 =
                        (self.density[noise_index(x + 1, y + 1, z + 1)] - corner_11) * 0.125;
                    for sub_y in 0..8 {
                        let mut level_00 = corner_00;
                        let mut level_01 = corner_01;
                        let x_step_00 = (corner_10 - corner_00) * 0.25;
                        let x_step_01 = (corner_11 - corner_01) * 0.25;
                        for sub_x in 0..4 {
                            let mut value = level_00;
                            let z_step = (level_01 - level_00) * 0.25;
                            let mut block_index =
                                ((x * 4 + sub_x) << 11) | ((z * 4) << 7) | (y * 8 + sub_y);
                            for _ in 0..4 {
                                let mut id = AIR;
                                if y * 8 + sub_y < 32 {
                                    id = HELL_LAVA;
                                }
                                if value > 0.0 {
                                    id = HELL_ROCK;
                                }
                                blocks[block_index] = id;
                                block_index += 128;
                                value += z_step;
                            }
                            level_00 += x_step_00;
                            level_01 += x_step_01;
                        }
                        corner_00 += y_step_00;
                        corner_01 += y_step_01;
                        corner_10 += y_step_10;
                        corner_11 += y_step_11;
                    }
                }
            }
        }
    }

    /// Native `qn.a(double[], int, int, int, int, int, int)`: evaluates the
    /// 5×17×5 density cube (`qn.o`) from the Nether octave noises.
    fn fill_density(&mut self, cx: i32, cz: i32) {
        let origin_x = cx.wrapping_mul(4);
        let origin_z = cz.wrapping_mul(4);
        self.noise_a.gen_3d(
            &mut self.noise_f,
            origin_x,
            0,
            origin_z,
            NOISE_WIDTH,
            1,
            NOISE_WIDTH,
            1.0,
            0.0,
            1.0,
        );
        self.noise_b.gen_3d(
            &mut self.noise_g,
            origin_x,
            0,
            origin_z,
            NOISE_WIDTH,
            1,
            NOISE_WIDTH,
            100.0,
            0.0,
            100.0,
        );
        self.noise_k.gen_3d(
            &mut self.noise_c,
            origin_x,
            0,
            origin_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412 / 80.0,
            2053.236 / 60.0,
            684.412 / 80.0,
        );
        self.noise_i.gen_3d(
            &mut self.noise_d,
            origin_x,
            0,
            origin_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412,
            2053.236,
            684.412,
        );
        self.noise_j.gen_3d(
            &mut self.noise_e,
            origin_x,
            0,
            origin_z,
            NOISE_WIDTH,
            NOISE_HEIGHT,
            NOISE_WIDTH,
            684.412,
            2053.236,
            684.412,
        );

        // Native vertical shape: `cos(y*PI*6/height)*2`, flattened at both
        // ends by `10*(4-distance)^3` for the outer four rows.
        let mut cosine = [0.0_f64; NOISE_HEIGHT];
        for (y, value) in cosine.iter_mut().enumerate() {
            *value = (y as f64 * std::f64::consts::PI * 6.0 / NOISE_HEIGHT as f64).cos() * 2.0;
            let mut offset = y as f64;
            if y > NOISE_HEIGHT / 2 {
                offset = (NOISE_HEIGHT - 1 - y) as f64;
            }
            if offset < 4.0 {
                offset = 4.0 - offset;
                *value -= offset * offset * offset * 10.0;
            }
        }

        let mut column = 0_usize;
        let mut index = 0_usize;
        for _ in 0..NOISE_WIDTH {
            for _ in 0..NOISE_WIDTH {
                let mut continental = (self.noise_f[column] + 256.0) / 512.0;
                if continental > 1.0 {
                    continental = 1.0;
                }
                let height_offset = 0.0_f64;
                let mut erosion = self.noise_g[column] / 8000.0;
                if erosion < 0.0 {
                    erosion = -erosion;
                }
                erosion = erosion * 3.0 - 3.0;
                if erosion < 0.0 {
                    erosion /= 2.0;
                    if erosion < -1.0 {
                        erosion = -1.0;
                    }
                    erosion /= 1.4;
                    erosion /= 2.0;
                    continental = 0.0;
                } else {
                    if erosion > 1.0 {
                        erosion = 1.0;
                    }
                    erosion /= 6.0;
                }
                continental += 0.5;
                erosion = erosion * NOISE_HEIGHT as f64 / 16.0;
                // `qn` keeps the height-offset slot at zero and never reads the
                // continental/erosion results; the native arithmetic is
                // reproduced and consumed here so the operations stay visible.
                let _ = (continental, erosion);
                column += 1;
                for (y, &vertical) in cosine.iter().enumerate() {
                    let lower = self.noise_d[index] / 512.0;
                    let upper = self.noise_e[index] / 512.0;
                    let blend = (self.noise_c[index] / 10.0 + 1.0) / 2.0;
                    let mut value = if blend < 0.0 {
                        lower
                    } else if blend > 1.0 {
                        upper
                    } else {
                        lower + (upper - lower) * blend
                    };
                    value -= vertical;
                    if y > NOISE_HEIGHT - 4 {
                        let factor = (y - (NOISE_HEIGHT - 4)) as f32 / 3.0;
                        let factor = f64::from(factor);
                        value = value * (1.0 - factor) + (-10.0 * factor);
                    }
                    if (y as f64) < height_offset {
                        let factor = ((height_offset - y as f64) / 4.0).clamp(0.0, 1.0);
                        value = value * (1.0 - factor) + (-10.0 * factor);
                    }
                    self.density[index] = value;
                    index += 1;
                }
            }
        }
    }

    /// Native `qn.b(int, int, byte[])`: column pass (bedrock floor/ceiling,
    /// lava sea, soul sand and gravel) over the terrain blocks.
    fn fill_columns(
        &mut self,
        cx: i32,
        cz: i32,
        blocks: &mut [u8; 32_768],
        random: &mut JavaRandom,
    ) {
        let block_x = cx.wrapping_mul(16);
        let block_z = cz.wrapping_mul(16);
        let scale = 0.03125;
        self.noise_l.gen_3d(
            &mut self.column_p,
            block_x,
            block_z,
            0,
            16,
            16,
            1,
            scale,
            scale,
            1.0,
        );
        // Native `qn.b` calls `uf.a(q, cx*16, 109.0134, cz*16, 16, 1, 16,
        // 0.03125, 1.0, 0.03125)`. `am.a` has a dedicated `sy == 1` path that
        // ignores the y origin and scale completely (it evaluates the 2D
        // Perlin value), so the fractional 109.0134 origin is unobservable and
        // the accepted two-dimensional generator reproduces it exactly.
        self.noise_l
            .gen_2d(&mut self.column_q, block_x, block_z, 16, 16, scale, scale);
        self.noise_m.gen_3d(
            &mut self.column_r,
            block_x,
            block_z,
            0,
            16,
            16,
            1,
            scale * 2.0,
            scale * 2.0,
            scale * 2.0,
        );

        for x in 0..16 {
            for z in 0..16 {
                let index = x + z * 16;
                // Native order: p sample, q sample, r sample.
                let have_sand = self.column_p[index] + random.next_double() * 0.2 > 0.0;
                let have_gravel = self.column_q[index] + random.next_double() * 0.2 > 0.0;
                let top_thickness =
                    (self.column_r[index] / 3.0 + 3.0 + random.next_double() * 0.25) as i32;
                let mut remaining = -1_i32;
                let mut top = HELL_ROCK;
                let mut filler = HELL_ROCK;
                for y in (0..128_usize).rev() {
                    let block_index = (z * 16 + x) * 128 + y;
                    if y >= 127 - random.next_int_bound(5).unwrap() as usize {
                        blocks[block_index] = BEDROCK;
                        continue;
                    }
                    if y <= random.next_int_bound(5).unwrap() as usize {
                        blocks[block_index] = BEDROCK;
                        continue;
                    }
                    let id = blocks[block_index];
                    if id == AIR {
                        remaining = -1;
                    } else if id == HELL_ROCK {
                        if remaining == -1 {
                            if top_thickness <= 0 {
                                top = AIR;
                                filler = HELL_ROCK;
                            } else if (60..=65).contains(&y) {
                                top = HELL_ROCK;
                                filler = HELL_ROCK;
                                if have_gravel {
                                    top = GRAVEL;
                                }
                                if have_gravel {
                                    filler = HELL_ROCK;
                                }
                                if have_sand {
                                    top = HELL_SAND;
                                }
                                if have_sand {
                                    filler = HELL_SAND;
                                }
                            }
                            if y < 64 && top == AIR {
                                top = HELL_LAVA;
                            }
                            remaining = top_thickness;
                            blocks[block_index] = if y >= 63 { top } else { filler };
                        } else if remaining > 0 {
                            remaining -= 1;
                            blocks[block_index] = filler;
                        }
                    }
                }
            }
        }
    }
}

fn carve_hell_caves(cx: i32, cz: i32, blocks: &mut [u8; 32_768], seed: i64) {
    let mut random = JavaRandom::new(seed);
    let x_mul = random
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    let z_mul = random
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    for from_cx in cx.wrapping_sub(CAVE_RADIUS)..=cx.wrapping_add(CAVE_RADIUS) {
        for from_cz in cz.wrapping_sub(CAVE_RADIUS)..=cz.wrapping_add(CAVE_RADIUS) {
            let chunk_seed = (i64::from(from_cx).wrapping_mul(x_mul))
                .wrapping_add(i64::from(from_cz).wrapping_mul(z_mul))
                ^ seed;
            random.set_seed(chunk_seed);
            hell_cave_from(from_cx, from_cz, cx, cz, blocks, &mut random);
        }
    }
}

/// Native `pk.a(fd, int, int, int, int, byte[])` tunnel root.
fn hell_cave_from(
    from_cx: i32,
    from_cz: i32,
    cx: i32,
    cz: i32,
    blocks: &mut [u8; 32_768],
    random: &mut JavaRandom,
) {
    let first = random.next_int_bound(10).unwrap();
    let second = random.next_int_bound(first + 1).unwrap();
    let count = random.next_int_bound(second + 1).unwrap();
    if random.next_int_bound(5).unwrap() != 0 {
        return;
    }
    for _ in 0..count {
        let start_x = from_cx
            .wrapping_mul(16)
            .wrapping_add(random.next_int_bound(16).unwrap());
        let start_y = random.next_int_bound(128).unwrap();
        let start_z = from_cz
            .wrapping_mul(16)
            .wrapping_add(random.next_int_bound(16).unwrap());
        let start = [f64::from(start_x), f64::from(start_y), f64::from(start_z)];
        let mut tunnels = 1;
        if random.next_int_bound(4).unwrap() == 0 {
            let width = random.next_float() * 6.0 + 1.0;
            hell_cave_node(cx, cz, blocks, random, start, width, 0.0, 0.0, -1, -1, 0.5);
            tunnels += random.next_int_bound(4).unwrap();
        }
        for _ in 0..tunnels {
            let yaw = random.next_float() * java_pi_f32() * 2.0;
            let pitch = (random.next_float() - 0.5) * 2.0 / 8.0;
            let width = random.next_float() * 2.0 + random.next_float();
            hell_cave_node(
                cx,
                cz,
                blocks,
                random,
                start,
                width * 2.0,
                yaw,
                pitch,
                0,
                0,
                0.5,
            );
        }
    }
}

/// Native `pk.a(int, int, byte[], double, double, double, float, float, float,
/// int, int, double)`: one Hell cave tunnel. The random-walk skeleton is the
/// same as the accepted `carve_caves`, but only Netherrack, dirt and grass are
/// carved to air (no lava refill), and lava aborts a node instead of water.
#[allow(clippy::too_many_arguments)]
fn hell_cave_node(
    cx: i32,
    cz: i32,
    blocks: &mut [u8; 32_768],
    chunk_random: &mut JavaRandom,
    mut position: [f64; 3],
    start_width: f32,
    mut yaw: f32,
    mut pitch: f32,
    mut offset: i32,
    mut length: i32,
    height_scale: f64,
) {
    let center_x = f64::from(cx.wrapping_mul(16).wrapping_add(8));
    let center_z = f64::from(cz.wrapping_mul(16).wrapping_add(8));
    let mut random = JavaRandom::new(chunk_random.next_long());

    if length <= 0 {
        let max_length = CAVE_RADIUS * 16 - 16;
        length = max_length - random.next_int_bound(max_length / 4).unwrap();
    }
    let mut auto_offset = false;
    if offset == -1 {
        offset = length / 2;
        auto_offset = true;
    }
    let new_nodes_offset = random.next_int_bound(length / 2).unwrap() + length / 4;
    let stable_pitch = random.next_int_bound(6).unwrap() == 0;
    let mut pitch_scale = 0.0_f32;
    let mut yaw_scale = 0.0_f32;

    for step in offset..length {
        let width =
            1.5 + f64::from(java_sin(step as f32 * java_pi_f32() / length as f32) * start_width);
        let height = width * height_scale;
        let (pitch_sin, pitch_cos) = java_sin_cos(pitch);
        let (yaw_sin, yaw_cos) = java_sin_cos(yaw);
        position[0] += f64::from(yaw_cos * pitch_cos);
        position[1] += f64::from(pitch_sin);
        position[2] += f64::from(yaw_sin * pitch_cos);
        if stable_pitch {
            pitch *= 0.92;
        } else {
            pitch *= 0.7;
        }
        pitch += pitch_scale * 0.1;
        yaw += yaw_scale * 0.1;
        pitch_scale *= 0.9;
        yaw_scale *= 12.0 / 16.0;
        pitch_scale += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
        yaw_scale += (random.next_float() - random.next_float()) * random.next_float() * 4.0;

        if !auto_offset && step == new_nodes_offset && start_width > 1.0 {
            hell_cave_node(
                cx,
                cz,
                blocks,
                chunk_random,
                position,
                random.next_float() * 0.5 + 0.5,
                yaw - java_pi_f32() * 0.5,
                pitch / 3.0,
                step,
                length,
                1.0,
            );
            hell_cave_node(
                cx,
                cz,
                blocks,
                chunk_random,
                position,
                random.next_float() * 0.5 + 0.5,
                yaw + java_pi_f32() * 0.5,
                pitch / 3.0,
                step,
                length,
                1.0,
            );
            return;
        }
        if !auto_offset && random.next_int_bound(4).unwrap() == 0 {
            continue;
        }

        let dx = position[0] - center_x;
        let dz = position[2] - center_z;
        let remaining = f64::from(length - step);
        let cutoff = f64::from(start_width + 2.0 + 16.0);
        if dx * dx + dz * dz - remaining * remaining > cutoff * cutoff {
            return;
        }
        if position[0] < center_x - 16.0 - width * 2.0
            || position[2] < center_z - 16.0 - width * 2.0
            || position[0] > center_x + 16.0 + width * 2.0
            || position[2] > center_z + 16.0 + width * 2.0
        {
            continue;
        }

        let start_x =
            native_floor(position[0] - width).wrapping_sub(cx.wrapping_mul(16).wrapping_add(1));
        let start_y = native_floor(position[1] - height) - 1;
        let start_z =
            native_floor(position[2] - width).wrapping_sub(cz.wrapping_mul(16).wrapping_add(1));
        let end_x =
            native_floor(position[0] + width).wrapping_sub(cx.wrapping_mul(16).wrapping_sub(1));
        let end_y = native_floor(position[1] + height) + 1;
        let end_z =
            native_floor(position[2] + width).wrapping_sub(cz.wrapping_mul(16).wrapping_sub(1));
        let start_x = start_x.max(0) as usize;
        let start_y = start_y.max(1) as usize;
        let start_z = start_z.max(0) as usize;
        // Native clamps only the upper bounds for x/z (and y above 120); the
        // lower clamps keep the same empty ranges for negative ends.
        let end_x = end_x.clamp(0, 16) as usize;
        let end_y = end_y.clamp(1, 120) as usize;
        let end_z = end_z.clamp(0, 16) as usize;

        let mut skip_node = false;
        'scan: for x in start_x..end_x {
            for z in start_z..end_z {
                let mut y = end_y as i32 + 1;
                while y >= start_y as i32 - 1 {
                    if (0..128).contains(&y) {
                        let index = (x << 11) | (z << 7) | (y as usize);
                        let id = blocks[index];
                        // Native checks `uu.D`/`uu.E`: both lava blocks.
                        if id == LAVA_MOVING || id == HELL_LAVA {
                            skip_node = true;
                            break 'scan;
                        }
                        if y != start_y as i32 - 1
                            && x != start_x
                            && x != end_x - 1
                            && z != start_z
                            && z != end_z - 1
                        {
                            y = start_y as i32;
                        }
                    }
                    y -= 1;
                }
            }
        }
        if skip_node {
            continue;
        }

        for x in start_x..end_x {
            let dx = (f64::from((x as i32).wrapping_add(cx.wrapping_mul(16))) + 0.5 - position[0])
                / width;
            for z in start_z..end_z {
                let dz = (f64::from((z as i32).wrapping_add(cz.wrapping_mul(16))) + 0.5
                    - position[2])
                    / width;
                let distance = dx * dx + dz * dz;
                if distance >= 1.0 {
                    continue;
                }
                for y in (start_y..end_y).rev() {
                    let dy = (f64::from(y as i32) + 0.5 - position[1]) / height;
                    if dy > -0.7 && distance + dy * dy < 1.0 {
                        let index = (x << 11) | (z << 7) | (y + 1);
                        let id = blocks[index];
                        if id == HELL_ROCK || id == DIRT || id == GRASS {
                            blocks[index] = AIR;
                        }
                    }
                }
            }
        }
        if auto_offset {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_chunk_has_native_shape() {
        let chunk = generate_chunk(0, 0, 0, WorldType::Normal).unwrap();
        assert_eq!(chunk.blocks.len(), 32_768);
        assert_eq!(chunk.metadata.len(), 16_384);
        assert!(chunk.metadata.iter().all(|&value| value == 0));
        assert!(chunk.blocks.contains(&STONE));
        assert!(chunk.blocks.contains(&AIR));
        assert_eq!(chunk.biomes[0], chunk.biomes[255]);
        assert!(
            chunk
                .temperature
                .iter()
                .all(|value| (0.0..=1.0).contains(value))
        );
        assert!(
            chunk
                .rainfall
                .iter()
                .all(|value| (0.0..=1.0).contains(value))
        );
    }

    #[test]
    fn negative_and_positive_chunks_are_distinct_and_repeatable() {
        for seed in [0_i64, 1, -1, i64::MIN, i64::MAX] {
            let left = generate_chunk(seed, -1, -1, WorldType::Normal).unwrap();
            let right = generate_chunk(seed, -1, -1, WorldType::Normal).unwrap();
            assert_eq!(left.blocks, right.blocks);
            assert_eq!(left.height_map, right.height_map);
            let other = generate_chunk(seed, 7, -3, WorldType::Normal).unwrap();
            assert_ne!(left.blocks, other.blocks);
        }
    }

    #[test]
    fn every_world_type_is_supported() {
        for kind in [WorldType::Normal, WorldType::Hell, WorldType::LargeBiomes] {
            assert!(generate_chunk(0, 0, 0, kind).is_ok(), "{kind:?}");
        }
        // The detail API stays Normal-only; the other providers have their own
        // detail entry points.
        assert!(generate_chunk_detail(0, 0, 0, WorldType::Hell).is_err());
        assert!(generate_chunk_detail(0, 0, 0, WorldType::LargeBiomes).is_err());
    }
}
