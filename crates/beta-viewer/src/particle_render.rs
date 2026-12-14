//! Native `xw.a(nw, ...)` particle billboards for Beta 1.7.3.
//!
//! Every pinned `EntityFX` emits one camera-facing quad into the `nw`
//! tessellator. This module reproduces the native float arithmetic exactly:
//! `xw.a` for `xn`/`gy`, the `qu` scale shrink, and the `qm` block-atlas UV
//! override, followed by the tessellator's quad-to-two-triangles expansion.
//!
//! No particle atlas is loaded here. Layer 0 (`/particles.png`), layer 1
//! (`/terrain.png`) and layer 2 (`/gui/items.png`) all use the same native
//! 16x16 tile arithmetic; this module only builds the CPU mesh, it never
//! samples or uploads a texture.

use beta_core::particles::{ParticleKind, ParticleState};

/// View floats per vertex: position (3), UV (2), RGB color (3).
pub type Vertex = [f32; 8];

/// Native `nw` quad expansion: triangles `(0, 1, 2)` and `(0, 2, 3)`.
const QUAD_TRIANGLES: [usize; 6] = [0, 1, 2, 0, 2, 3];

/// Builds the native billboard of one particle as six triangle vertices.
///
/// `partial` is the render partial tick, `rotations` are the five arguments of
/// `xw.a(nw, ...)` in call order (`rotationX`, `rotationZ`, `rotationYZ`,
/// `rotationXY`, `rotationXZ`), `origin` is the native `xw.l/m/n` render offset
/// and `brightness` is the scalar returned by `xw.a(partial)`. The vertices are
/// already in the native six-vertex triangle order and carry the final color
/// (`xw.i/j/k * brightness`).
///
/// Returns `None` when any emitted component is not finite: the native
/// tessellator would store NaN/Inf bits, which the viewer refuses to upload.
#[must_use]
pub fn vertices(
    state: &ParticleState,
    partial: f32,
    rotations: [f32; 5],
    origin: [f64; 3],
    brightness: f32,
) -> Option<Vec<Vertex>> {
    let [
        rotation_x,
        rotation_z,
        rotation_yz,
        rotation_xy,
        rotation_xz,
    ] = rotations;

    // xw.g, after the subclass overrides of the render method.
    let size = match state.kind {
        // qu.a(nw,...): g = a * (1 - t * t * 0.5), t = (e + partial) / f.
        // `a` is the private field set to the constructor's g; A01 never
        // mutates size, so the captured size is that constant.
        ParticleKind::Qu => {
            let progress = (state.age as f32 + partial) / state.max_age as f32;
            state.size * (1.0 - progress * progress * 0.5)
        }
        ParticleKind::Xn | ParticleKind::Gy | ParticleKind::Qm => state.size,
    };
    let scale = 0.1 * size;

    let position = [
        interpolate(
            state.previous_position[0],
            state.position[0],
            partial,
            origin[0],
        ),
        interpolate(
            state.previous_position[1],
            state.position[1],
            partial,
            origin[1],
        ),
        interpolate(
            state.previous_position[2],
            state.position[2],
            partial,
            origin[2],
        ),
    ];

    // Texture corners in native emission order (quad corners 0..3).
    let uv = match state.kind {
        // qm.a(nw,...): block atlas tile plus the constructor c/d sub-tile
        // offsets; corner order is (u,v2), (u,v), (u2,v), (u2,v2).
        ParticleKind::Qm => {
            let u = ((state.texture % 16) as f32 + state.c / 4.0) / 16.0;
            let v = ((state.texture / 16) as f32 + state.d / 4.0) / 16.0;
            let u2 = u + 0.015_609_375;
            let v2 = v + 0.015_609_375;
            [[u, v2], [u, v], [u2, v], [u2, v2]]
        }
        // xw.a(nw,...): plain tile; corner order is (u2,v2), (u2,v),
        // (u,v), (u,v2).
        ParticleKind::Xn | ParticleKind::Qu | ParticleKind::Gy => {
            let u = (state.texture % 16) as f32 / 16.0;
            let v = (state.texture / 16) as f32 / 16.0;
            let u2 = u + 0.062_437_5;
            let v2 = v + 0.062_437_5;
            [[u2, v2], [u2, v], [u, v], [u, v2]]
        }
    };

    let color = [
        state.rgb[0] * brightness,
        state.rgb[1] * brightness,
        state.rgb[2] * brightness,
    ];

    let [x, y, z] = position;
    let offset_x = rotation_x * scale;
    let offset_y = rotation_z * scale;
    let offset_z = rotation_yz * scale;
    let offset_xy = rotation_xy * scale;
    let offset_xz = rotation_xz * scale;
    let quad = [
        [
            x - offset_x - offset_xy,
            y - offset_y,
            z - offset_z - offset_xz,
        ],
        [
            x - offset_x + offset_xy,
            y + offset_y,
            z - offset_z + offset_xz,
        ],
        [
            x + offset_x + offset_xy,
            y + offset_y,
            z + offset_z + offset_xz,
        ],
        [
            x + offset_x - offset_xy,
            y - offset_y,
            z + offset_z - offset_xz,
        ],
    ];

    let mut out = Vec::with_capacity(QUAD_TRIANGLES.len());
    for corner in QUAD_TRIANGLES {
        let vertex = [
            quad[corner][0],
            quad[corner][1],
            quad[corner][2],
            uv[corner][0],
            uv[corner][1],
            color[0],
            color[1],
            color[2],
        ];
        if !vertex.iter().all(|value| value.is_finite()) {
            return None;
        }
        out.push(vertex);
    }
    Some(out)
}

/// `(float)(previous + (current - previous) * (double)partial - origin)`.
///
/// The interpolation is double precision in the native code; only the final
/// result is narrowed to `float`.
fn interpolate(previous: f64, current: f64, partial: f32, origin: f64) -> f32 {
    (previous + (current - previous) * f64::from(partial) - origin) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::particles::{ParticleBlock, spawn};

    const FIXTURE: &str = include_str!("../../../tests/fixtures/particles/render.tsv");
    const PIN_SEED: i64 = 0;
    const PIN_POSITION: [f64; 3] = [0.5, 64.5, 0.5];
    const PIN_MOTION: [f64; 3] = [0.1, 0.2, 0.3];
    /// `uu.m[1]` (stone): `xw.b = uu.a(0, metadata) = 1`, `xw.h = uu.bz = 1.0`.
    const PIN_BLOCK: ParticleBlock = ParticleBlock {
        texture: 1,
        gravity: 1.0,
    };

    struct Setup {
        partial: f32,
        rotations: [f32; 5],
        origin: [f64; 3],
        brightness: f32,
    }

    struct Row {
        kind: ParticleKind,
        tick: i32,
        int_count: usize,
        words: Vec<u32>,
    }

    fn parse_fixture() -> (Setup, Vec<Row>) {
        assert!(
            FIXTURE
                .lines()
                .next()
                .is_some_and(|line| line.starts_with("#PARTICLES_RENDER 1 ")),
            "render fixture magic"
        );
        let mut partial = None;
        let mut rotations = None;
        let mut origin = [0.0; 3];
        let mut brightness = None;
        let mut rows = Vec::new();
        for line in FIXTURE.lines() {
            if let Some(rest) = line.strip_prefix("#setup ") {
                for field in rest.split_whitespace() {
                    let (key, value) = field.split_once('=').expect("setup key=value");
                    match key {
                        "partial" => partial = Some(value.parse().expect("partial")),
                        "rotations" => {
                            let values: Vec<f32> = value
                                .split(',')
                                .map(|item| item.parse().expect("rotation"))
                                .collect();
                            rotations = Some(<[f32; 5]>::try_from(values).expect("five rotations"));
                        }
                        "l" => origin[0] = value.parse().expect("l"),
                        "m" => origin[1] = value.parse().expect("m"),
                        "n" => origin[2] = value.parse().expect("n"),
                        "brightness" => brightness = Some(value.parse().expect("brightness")),
                        other => panic!("unknown setup field {other}"),
                    }
                }
            } else if !line.starts_with('#') && !line.is_empty() {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 4, "render row columns");
                let int_count: usize = fields[2].parse().expect("int count");
                assert_eq!(fields[3].len(), int_count * 8, "hex word count");
                let words = fields[3]
                    .as_bytes()
                    .chunks_exact(8)
                    .map(|chunk| {
                        u32::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16)
                            .expect("hex word")
                    })
                    .collect();
                rows.push(Row {
                    kind: ParticleKind::from_native_name(fields[0]).expect("pinned type"),
                    tick: fields[1].parse().expect("tick"),
                    int_count,
                    words,
                });
            }
        }
        (
            Setup {
                partial: partial.expect("partial"),
                rotations: rotations.expect("rotations"),
                origin,
                brightness: brightness.expect("brightness"),
            },
            rows,
        )
    }

    /// Replays the pinned particle through A01 up to `tick`.
    fn replayed(kind: ParticleKind, tick: i32) -> ParticleState {
        let mut state = spawn(kind, PIN_SEED, PIN_POSITION, PIN_MOTION, PIN_BLOCK);
        for _ in 0..tick {
            state.tick(&[]);
        }
        state
    }

    /// Packs `[x, y, z, u, v, r, g, b]` into the native int buffer words:
    /// three position floats, two UV floats, the color word (little-endian
    /// ARGB from `nw.a(FFF)`), then the disabled normal and padding words.
    fn native_words(vertices: &[Vertex]) -> Vec<u32> {
        let mut words = Vec::with_capacity(vertices.len() * 8);
        for vertex in vertices {
            words.extend([
                vertex[0].to_bits(),
                vertex[1].to_bits(),
                vertex[2].to_bits(),
                vertex[3].to_bits(),
                vertex[4].to_bits(),
                native_color(vertex),
                0,
                0,
            ]);
        }
        words
    }

    /// `nw.a(FFF)` -> `nw.a(IIII)`: `(int)(channel * 255.0f)`, clamped to a
    /// byte, packed `alpha << 24 | blue << 16 | green << 8 | red`.
    fn native_color(vertex: &Vertex) -> u32 {
        let channel = |value: f32| ((value * 255.0) as i32).clamp(0, 255) as u32;
        let red = channel(vertex[5]);
        let green = channel(vertex[6]);
        let blue = channel(vertex[7]);
        (255 << 24) | (blue << 16) | (green << 8) | red
    }

    #[test]
    fn native_billboard_buffers_replay_every_vertex_word() {
        let (setup, rows) = parse_fixture();
        assert_eq!(rows.len(), 8);
        let mut checked = 0;
        for row in &rows {
            let state = replayed(row.kind, row.tick);
            let mesh = vertices(
                &state,
                setup.partial,
                setup.rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite native inputs");
            assert_eq!(
                mesh.len() * 8,
                row.int_count,
                "{} tick {}",
                row.kind.native_name(),
                row.tick
            );
            assert_eq!(
                native_words(&mesh),
                row.words,
                "{} tick {}",
                row.kind.native_name(),
                row.tick
            );
            checked += 1;
        }
        assert_eq!(checked, 8);
    }

    #[test]
    fn mutated_rotation_partial_tile_or_color_is_rejected() {
        let (setup, rows) = parse_fixture();
        for row in &rows {
            let state = replayed(row.kind, row.tick);
            let base = vertices(
                &state,
                setup.partial,
                setup.rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite native inputs");
            assert_eq!(native_words(&base), row.words);

            let mut rotations = setup.rotations;
            rotations[2] += 0.25;
            let mutated = vertices(
                &state,
                setup.partial,
                rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite");
            assert_ne!(native_words(&mutated), row.words, "rotation");

            let mutated = vertices(
                &state,
                setup.partial + 0.25,
                setup.rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite");
            assert_ne!(native_words(&mutated), row.words, "partial");

            let mut tile = state.clone();
            tile.texture += 1;
            let mutated = vertices(
                &tile,
                setup.partial,
                setup.rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite");
            assert_ne!(native_words(&mutated), row.words, "tile");

            let mut color = state.clone();
            color.rgb[0] = if color.rgb[0] == 0.0 { 1.0 } else { 0.0 };
            let mutated = vertices(
                &color,
                setup.partial,
                setup.rotations,
                setup.origin,
                setup.brightness,
            )
            .expect("finite");
            assert_ne!(native_words(&mutated), row.words, "color");
        }
    }

    #[test]
    fn quad_expands_to_the_native_triangle_order() {
        let state = replayed(ParticleKind::Qm, 0);
        let mesh = vertices(&state, 0.5, [0.25, 0.5, 0.75, 0.5, 0.25], [0.0; 3], 1.0).unwrap();
        assert_eq!(mesh.len(), 6);
        // nw copies corner 0 and corner 2 when it turns the quad into two
        // triangles, so the buffer order is 0, 1, 2, 0, 2, 3.
        assert_eq!(mesh[3][..5], mesh[0][..5]);
        assert_eq!(mesh[4][..5], mesh[2][..5]);
        assert_ne!(mesh[5][..3], mesh[1][..3]);
    }

    #[test]
    fn uv_tiles_are_computed_for_every_layer_without_an_atlas() {
        // The viewer loads no particle atlas: layer 0 (/particles.png) and
        // layer 2 (/gui/items.png) are computed numerically and never
        // sampled. The UV formula reads the tile index (and c/d for qm), never
        // the layer.
        let mut state = spawn(ParticleKind::Xn, 0, PIN_POSITION, PIN_MOTION, PIN_BLOCK);
        state.texture = 37; // tile (5, 2)
        let mut meshes = Vec::new();
        for layer in 0..=2 {
            state.layer = layer;
            meshes
                .push(vertices(&state, 0.5, [0.25, 0.5, 0.75, 0.5, 0.25], [0.0; 3], 1.0).unwrap());
        }
        assert_eq!(meshes[0], meshes[1]);
        assert_eq!(meshes[1], meshes[2]);
        // Corner 2 is (u, v); corner 0 is (u2, v2).
        assert_eq!([meshes[0][2][3], meshes[0][2][4]], [5.0 / 16.0, 2.0 / 16.0]);
        assert_eq!(meshes[0][0][3], 5.0 / 16.0 + 0.062_437_5);
        assert_eq!(meshes[0][0][4], 2.0 / 16.0 + 0.062_437_5);

        // qm is the only pinned type in layer 1 and uses the block sub-tile.
        let qm = replayed(ParticleKind::Qm, 0);
        assert_eq!(qm.layer, 1);
        let mesh = vertices(&qm, 0.5, [0.25, 0.5, 0.75, 0.5, 0.25], [0.0; 3], 1.0).unwrap();
        let u = ((qm.texture % 16) as f32 + qm.c / 4.0) / 16.0;
        let v = ((qm.texture / 16) as f32 + qm.d / 4.0) / 16.0;
        assert_eq!([mesh[0][3], mesh[0][4]], [u, v + 0.015_609_375]);
    }

    #[test]
    fn brightness_scales_color_but_not_geometry() {
        let state = replayed(ParticleKind::Xn, 0);
        let rotations = [0.25, 0.5, 0.75, 0.5, 0.25];
        let full = vertices(&state, 0.5, rotations, [0.0; 3], 1.0).unwrap();
        let half = vertices(&state, 0.5, rotations, [0.0; 3], 0.5).unwrap();
        for (full, half) in full.iter().zip(&half) {
            assert_eq!(full[..5], half[..5]);
        }
        let expected = ((state.rgb[0] * 0.5 * 255.0) as i32).clamp(0, 255) as u32;
        assert_eq!(native_color(&half[0]) & 0xff, expected);
    }

    #[test]
    fn non_finite_billboards_are_rejected() {
        let state = replayed(ParticleKind::Xn, 0);
        let rotations = [0.25, 0.5, 0.75, 0.5, 0.25];
        assert!(vertices(&state, 0.5, rotations, [0.0; 3], 1.0).is_some());
        assert!(vertices(&state, f32::NAN, rotations, [0.0; 3], 1.0).is_none());
        assert!(vertices(&state, 0.5, [f32::NAN, 0.5, 0.75, 0.5, 0.25], [0.0; 3], 1.0).is_none());
        assert!(vertices(&state, 0.5, rotations, [f64::INFINITY, 0.0, 0.0], 1.0).is_none());
        assert!(vertices(&state, 0.5, rotations, [0.0; 3], f32::NAN).is_none());
    }
}
