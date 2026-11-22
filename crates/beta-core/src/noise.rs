//! Native Beta 1.7.3 noise generators used by terrain and climate generation.
//!
//! The operation order, permutation construction and RNG consumption mirror the
//! pinned client classes: `am` (improved Perlin), `uf`/`ug` (octave wrappers) and
//! `cc` (the two-dimensional simplex-like generator).  All coordinates are
//! accepted as native `i32`/`f64` values and every result is accumulated into a
//! flat cube exactly like the Java `double[]` output.

use crate::java_random::JavaRandom;

/// Improved Perlin noise (`am` in the pinned client).
#[derive(Clone, Debug)]
struct PerlinNoise {
    offsets: [f64; 3],
    permutation: [i32; 512],
}

impl PerlinNoise {
    fn new(random: &mut JavaRandom) -> Self {
        let offsets = [
            random.next_double() * 256.0,
            random.next_double() * 256.0,
            random.next_double() * 256.0,
        ];
        let mut permutation = [0_i32; 512];
        for (index, entry) in permutation.iter_mut().enumerate().take(256) {
            *entry = index as i32;
        }
        for index in 0..256 {
            let swap = index + random.next_int_bound((256 - index) as i32).unwrap() as usize;
            permutation.swap(index, swap);
            permutation[index + 256] = permutation[index];
        }
        Self {
            offsets,
            permutation,
        }
    }
}

/// Octave wrapper (`uf`) for improved Perlin noise.
#[derive(Clone, Debug)]
pub struct PerlinOctaveNoise {
    octaves: Vec<PerlinNoise>,
}

impl PerlinOctaveNoise {
    /// Consumes `count` native noise generators from `random`.
    #[must_use]
    pub fn new(random: &mut JavaRandom, count: usize) -> Self {
        Self {
            octaves: (0..count).map(|_| PerlinNoise::new(random)).collect(),
        }
    }

    /// Native three-dimensional `uf.a(double[], double, double, double, …)`.
    /// The first octave has frequency one; higher octaves halve frequency and
    /// double weight, which is the native `1.0 / amplitude` convention.
    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    pub fn gen_3d(
        &self,
        cube: &mut [f64],
        x: i32,
        y: i32,
        z: i32,
        size_x: usize,
        size_y: usize,
        size_z: usize,
        scale_x: f64,
        scale_y: f64,
        scale_z: f64,
    ) {
        cube.fill(0.0);
        let mut frequency = 1.0_f64;
        for octave in &self.octaves {
            octave.gen_3d(
                cube,
                x,
                y,
                z,
                size_x,
                size_y,
                size_z,
                scale_x * frequency,
                scale_y * frequency,
                scale_z * frequency,
                1.0 / frequency,
            );
            frequency *= 0.5;
        }
    }

    /// Native two-dimensional `uf.a(double[], int, int, int, int, …)`.
    /// The client calls this overload with amplitude `0.5`, hence the first
    /// frequency is `0.5` and the first weight is `2.0`.
    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    pub fn gen_2d(
        &self,
        cube: &mut [f64],
        x: i32,
        z: i32,
        size_x: usize,
        size_z: usize,
        scale_x: f64,
        scale_z: f64,
    ) {
        cube.fill(0.0);
        // The native two-dimensional overload keeps the first frequency at one;
        // its nominal amplitude argument is not forwarded to the Perlin generator.
        let mut frequency = 1.0_f64;
        for octave in &self.octaves {
            octave.gen_2d(
                cube,
                x,
                z,
                size_x,
                size_z,
                scale_x * frequency,
                scale_z * frequency,
                1.0 / frequency,
            );
            frequency *= 0.5;
        }
    }
}

impl PerlinNoise {
    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    fn gen_3d(
        &self,
        cube: &mut [f64],
        x0: i32,
        y0: i32,
        z0: i32,
        size_x: usize,
        size_y: usize,
        size_z: usize,
        scale_x: f64,
        scale_y: f64,
        scale_z: f64,
        amplitude: f64,
    ) {
        for ix in 0..size_x {
            let (x, x_factor, x_index) =
                calc_pos((f64::from(x0) + ix as f64) * scale_x + self.offsets[0]);
            for iz in 0..size_z {
                let (z, z_factor, z_index) =
                    calc_pos((f64::from(z0) + iz as f64) * scale_z + self.offsets[2]);
                // The native generator caches the four x-interpolated gradients
                // until the integer y coordinate changes.  This is observable
                // (not merely an optimization) and must be preserved exactly.
                let mut last_y_index = usize::MAX;
                let (mut x0, mut x1, mut x2, mut x3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
                for iy in 0..size_y {
                    let (y, y_factor, y_index) =
                        calc_pos((f64::from(y0) + iy as f64) * scale_y + self.offsets[1]);
                    if iy == 0 || y_index != last_y_index {
                        last_y_index = y_index;
                        let a = self.permutation[x_index] as usize + y_index;
                        let aa = self.permutation[a] as usize + z_index;
                        let ab = self.permutation[a + 1] as usize + z_index;
                        let b = self.permutation[x_index + 1] as usize + y_index;
                        let ba = self.permutation[b] as usize + z_index;
                        let bb = self.permutation[b + 1] as usize + z_index;
                        x0 = lerp(
                            x_factor,
                            grad_3d(self.permutation[aa], x, y, z),
                            grad_3d(self.permutation[ba], x - 1.0, y, z),
                        );
                        x1 = lerp(
                            x_factor,
                            grad_3d(self.permutation[ab], x, y - 1.0, z),
                            grad_3d(self.permutation[bb], x - 1.0, y - 1.0, z),
                        );
                        x2 = lerp(
                            x_factor,
                            grad_3d(self.permutation[aa + 1], x, y, z - 1.0),
                            grad_3d(self.permutation[ba + 1], x - 1.0, y, z - 1.0),
                        );
                        x3 = lerp(
                            x_factor,
                            grad_3d(self.permutation[ab + 1], x, y - 1.0, z - 1.0),
                            grad_3d(self.permutation[bb + 1], x - 1.0, y - 1.0, z - 1.0),
                        );
                    }
                    let noise = lerp(z_factor, lerp(y_factor, x0, x1), lerp(y_factor, x2, x3));
                    let index = (ix * size_z + iz) * size_y + iy;
                    cube[index] += noise * amplitude;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    fn gen_2d(
        &self,
        cube: &mut [f64],
        x0: i32,
        z0: i32,
        size_x: usize,
        size_z: usize,
        scale_x: f64,
        scale_z: f64,
        amplitude: f64,
    ) {
        for ix in 0..size_x {
            let (x, x_factor, x_index) =
                calc_pos((f64::from(x0) + ix as f64) * scale_x + self.offsets[0]);
            for iz in 0..size_z {
                let (z, z_factor, z_index) =
                    calc_pos((f64::from(z0) + iz as f64) * scale_z + self.offsets[2]);
                let noise = perlin_2d_value(
                    &self.permutation,
                    x_index,
                    z_index,
                    x_factor,
                    z_factor,
                    x,
                    z,
                );
                cube[ix * size_z + iz] += noise * amplitude;
            }
        }
    }
}

fn calc_pos(pos: f64) -> (f64, f64, usize) {
    let mut floor = pos as i32;
    if pos < f64::from(floor) {
        floor = floor.wrapping_sub(1);
    }
    let fraction = pos - f64::from(floor);
    let factor = fraction * fraction * fraction * (fraction * (fraction * 6.0 - 15.0) + 10.0);
    (fraction, factor, (floor & 255) as usize)
}

fn lerp(factor: f64, from: f64, to: f64) -> f64 {
    from + factor * (to - from)
}

fn grad_3d(hash: i32, x: f64, y: f64, z: f64) -> f64 {
    let value = hash & 15;
    let u = if value < 8 { x } else { y };
    let v = if value < 4 {
        y
    } else if value == 12 || value == 14 {
        x
    } else {
        z
    };
    (if value & 1 == 0 { u } else { -u }) + (if value & 2 == 0 { v } else { -v })
}

fn grad_2d(hash: i32, x: f64, z: f64) -> f64 {
    let value = hash & 15;
    let u = if value < 8 { x } else { 0.0 };
    let v = if value < 4 {
        0.0
    } else if value == 12 || value == 14 {
        x
    } else {
        z
    };
    (if value & 1 == 0 { u } else { -u }) + (if value & 2 == 0 { v } else { -v })
}

fn perlin_2d_value(
    permutation: &[i32; 512],
    x_index: usize,
    z_index: usize,
    x_factor: f64,
    z_factor: f64,
    x: f64,
    z: f64,
) -> f64 {
    let a = permutation[x_index] as usize;
    let aa = permutation[a] as usize + z_index;
    let b = permutation[x_index + 1] as usize;
    let ba = permutation[b] as usize + z_index;
    lerp(
        z_factor,
        lerp(
            x_factor,
            grad_2d(permutation[aa], x, z),
            grad_3d(permutation[ba], x - 1.0, 0.0, z),
        ),
        lerp(
            x_factor,
            grad_3d(permutation[aa + 1], x, 0.0, z - 1.0),
            grad_3d(permutation[ba + 1], x - 1.0, 0.0, z - 1.0),
        ),
    )
}

/// `0.5 * (Math.sqrt(3.0) - 1.0)` from the pinned `cc` static initializer.
const WEIRD_F2: f64 = 0.366_025_403_784_438_6;
/// `(3.0 - Math.sqrt(3.0)) / 6.0` from the pinned `cc` static initializer.
const WEIRD_G2: f64 = 0.211_324_865_405_187_13;

/// Two-dimensional simplex-like noise (`cc` in the pinned client).
#[derive(Clone, Debug)]
struct WeirdNoise {
    permutation: [i32; 512],
    offsets: [f64; 3],
}

impl WeirdNoise {
    fn new(random: &mut JavaRandom) -> Self {
        let offsets = [
            random.next_double() * 256.0,
            random.next_double() * 256.0,
            random.next_double() * 256.0,
        ];
        let mut permutation = [0_i32; 512];
        for (index, entry) in permutation.iter_mut().enumerate().take(256) {
            *entry = index as i32;
        }
        for index in 0..256 {
            let swap = index + random.next_int_bound((256 - index) as i32).unwrap() as usize;
            permutation.swap(index, swap);
            permutation[index + 256] = permutation[index];
        }
        Self {
            permutation,
            offsets,
        }
    }

    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    fn gen_2d(
        &self,
        cube: &mut [f64],
        x0: f64,
        z0: f64,
        size_x: usize,
        size_z: usize,
        scale_x: f64,
        scale_z: f64,
        amplitude: f64,
    ) {
        for ix in 0..size_x {
            let x = (x0 + ix as f64) * scale_x + self.offsets[0];
            for iz in 0..size_z {
                let z = (z0 + iz as f64) * scale_z + self.offsets[1];
                let skew = (x + z) * WEIRD_F2;
                let i = weird_floor(x + skew);
                let j = weird_floor(z + skew);
                let unskew = f64::from(i.wrapping_add(j)) * WEIRD_G2;
                let x_shifted = f64::from(i) - unskew;
                let z_shifted = f64::from(j) - unskew;
                let x0 = x - x_shifted;
                let z0 = z - z_shifted;
                let (i1, j1) = if x0 > z0 { (1, 0) } else { (0, 1) };
                let x1 = x0 - f64::from(i1) + WEIRD_G2;
                let z1 = z0 - f64::from(j1) + WEIRD_G2;
                let x2 = x0 - 1.0 + 2.0 * WEIRD_G2;
                let z2 = z0 - 1.0 + 2.0 * WEIRD_G2;
                let ii = (i & 255) as usize;
                let jj = (j & 255) as usize;
                let g0 = self.permutation[ii + self.permutation[jj] as usize] % 12;
                let g1 = self.permutation
                    [ii + i1 as usize + self.permutation[jj + j1 as usize] as usize]
                    % 12;
                let g2 = self.permutation[ii + 1 + self.permutation[jj + 1] as usize] % 12;
                let n0 = weird_corner(g0 as usize, x0, z0);
                let n1 = weird_corner(g1 as usize, x1, z1);
                let n2 = weird_corner(g2 as usize, x2, z2);
                cube[ix * size_z + iz] += 70.0 * (n0 + n1 + n2) * amplitude;
            }
        }
    }
}

/// Octave wrapper (`ug`) for the two-dimensional simplex-like generator.
#[derive(Clone, Debug)]
pub struct WeirdOctaveNoise {
    octaves: Vec<WeirdNoise>,
}

impl WeirdOctaveNoise {
    #[must_use]
    pub fn new(random: &mut JavaRandom, count: usize) -> Self {
        Self {
            octaves: (0..count).map(|_| WeirdNoise::new(random)).collect(),
        }
    }

    /// Native `ug.a(double[], double, double, int, int, double, double, double)`.
    /// Frequencies start at one and scale by `frequency_factor`; the `0.55`
    /// amplitude is divided by a divisor that starts at one and doubles.
    #[allow(clippy::too_many_arguments)] // mirrors the native double[] signature
    pub fn gen_2d(
        &self,
        cube: &mut [f64],
        x: i32,
        z: i32,
        size_x: usize,
        size_z: usize,
        scale_x: f64,
        scale_z: f64,
        frequency_factor: f64,
    ) {
        cube.fill(0.0);
        let scale_x = scale_x / 1.5;
        let scale_z = scale_z / 1.5;
        let mut frequency = 1.0_f64;
        let mut amplitude_divisor = 1.0_f64;
        for octave in &self.octaves {
            octave.gen_2d(
                cube,
                f64::from(x),
                f64::from(z),
                size_x,
                size_z,
                scale_x * frequency,
                scale_z * frequency,
                0.55 / amplitude_divisor,
            );
            frequency *= frequency_factor;
            amplitude_divisor *= 0.5;
        }
    }
}

/// Matches the pinned `cc.a(double)`: positive values truncate, non-positive
/// values truncate and subtract one (including an exact zero).
fn weird_floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value > 0.0 {
        truncated
    } else {
        truncated.wrapping_sub(1)
    }
}

fn weird_corner(index: usize, x: f64, z: f64) -> f64 {
    const GRADIENTS: [[f64; 2]; 12] = [
        [1.0, 1.0],
        [-1.0, 1.0],
        [1.0, -1.0],
        [-1.0, -1.0],
        [1.0, 0.0],
        [-1.0, 0.0],
        [1.0, 0.0],
        [-1.0, 0.0],
        [0.0, 1.0],
        [0.0, -1.0],
        [0.0, 1.0],
        [0.0, -1.0],
    ];
    let mut attenuation = 0.5 - x * x - z * z;
    if attenuation < 0.0 {
        return 0.0;
    }
    attenuation *= attenuation;
    attenuation *= attenuation;
    attenuation * (GRADIENTS[index][0] * x + GRADIENTS[index][1] * z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perlin_permutation_is_a_seeded_double_permutation() {
        let noise = PerlinNoise::new(&mut JavaRandom::new(0));
        let mut half = noise.permutation[..256].to_vec();
        half.sort_unstable();
        assert_eq!(half, (0..256).collect::<Vec<i32>>());
        assert_eq!(&noise.permutation[..256], &noise.permutation[256..]);
        assert_eq!(
            noise.permutation,
            PerlinNoise::new(&mut JavaRandom::new(0)).permutation
        );
        assert_ne!(
            noise.permutation,
            PerlinNoise::new(&mut JavaRandom::new(1)).permutation
        );
    }

    #[test]
    fn weird_noise_permutation_is_a_seeded_double_permutation() {
        let noise = WeirdNoise::new(&mut JavaRandom::new(42));
        let mut half = noise.permutation[..256].to_vec();
        half.sort_unstable();
        assert_eq!(half, (0..256).collect::<Vec<i32>>());
        assert_eq!(&noise.permutation[..256], &noise.permutation[256..]);
    }
}
