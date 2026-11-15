//! CPU mesh for the native full-cube branch of `bb.a(hl,...)`.
//! Uses the `cv` cube quads checked against the inventory-cube native fixture;
//! GL lighting and camera interpolation are supplied by the caller.
use beta_core::{java_random::JavaRandom, math};

/// Position, terrain-atlas UV and color, ready for the terrain pipeline.
pub type Vertex = [f32; 8];

/// Native `bb.a(hl, ...)` flat item sprite, sampled from the 256x256 GUI/items
/// atlas and rendered through the same world-space terrain shader.
pub fn sprite(
    tile: u16,
    position: [f32; 3],
    camera_yaw: f32,
    age: i32,
    partial: f32,
    phase: f32,
    brightness: f32,
) -> Option<Vec<Vertex>> {
    if tile >= 256 {
        return None;
    }
    let (u0, v0) = ((tile % 16) as f32 / 16.0, (tile / 16) as f32 / 16.0);
    let u1 = u0 + 1.0 / 16.0;
    let v1 = v0 + 1.0 / 16.0;
    let age = age as f32 + partial;
    let bob = beta_core::math::sin(age / 10.0 + phase) * 0.1 + 0.1;
    // Native sprite entities rotate to face the camera. The native quad spans
    // local y=-0.25..0.75 before its 0.5 scale.
    // Camera::yaw is the negated native player yaw (see main.rs input
    // updates). Native uses 180° - playerYaw, equivalent to 180° + camera_yaw.
    let yaw = std::f32::consts::PI + camera_yaw;
    let (sin, cos) = yaw.sin_cos();
    let corners = [
        (-0.25, -0.125, u0, v1),
        (0.25, -0.125, u1, v1),
        (0.25, 0.375, u1, v0),
        (-0.25, 0.375, u0, v0),
    ];
    let mut out = Vec::with_capacity(6);
    for i in [0, 1, 2, 0, 2, 3] {
        let (x, y, u, v) = corners[i];
        out.push([
            position[0] + x * cos,
            position[1] + bob + y,
            position[2] - x * sin,
            u,
            v,
            brightness,
            brightness,
            brightness,
        ]);
    }
    Some(out)
}

/// Emit the block-cube branch only. Non-cube items need the separate billboard
/// renderer and must not be passed here.
pub fn cube(
    tiles: [u16; 6],
    position: [f32; 3],
    age: i32,
    partial: f32,
    phase: f32,
    count: u8,
    brightness: f32,
) -> Option<Vec<Vertex>> {
    let quads = crate::inventory_cube::model_quads(tiles)?;
    let mut rng = JavaRandom::new(187);
    let copies = if count > 20 {
        4
    } else if count > 5 {
        3
    } else if count > 1 {
        2
    } else {
        1
    };
    let age = age as f32 + partial;
    let bob = math::sin(age / 10.0 + phase) * 0.1 + 0.1;
    let angle = (age / 20.0 + phase) * 57.295776_f32;
    let (sin, cos) = angle.to_radians().sin_cos();
    let mut vertices = Vec::with_capacity(copies * 36);
    for copy in 0..copies {
        let offset = if copy == 0 {
            [0.0; 3]
        } else {
            std::array::from_fn(|_| (rng.next_float() * 2.0 - 1.0) * 0.2 / 0.25)
        };
        for face in quads {
            for i in [0, 1, 2, 0, 2, 3] {
                let vertex = face[i];
                let x = (vertex.position[0] as f32 - 0.5 + offset[0]) * 0.25;
                let y = (vertex.position[1] as f32 - 0.5 + offset[1]) * 0.25;
                let z = (vertex.position[2] as f32 - 0.5 + offset[2]) * 0.25;
                vertices.push([
                    position[0] + x * cos + z * sin,
                    position[1] + bob + y,
                    position[2] - x * sin + z * cos,
                    vertex.uv[0] as f32,
                    vertex.uv[1] as f32,
                    brightness,
                    brightness,
                    brightness,
                ]);
            }
        }
    }
    Some(vertices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_float(word: &str) -> f32 {
        let (negative, value) = word.strip_prefix('-').map_or((false, word), |v| (true, v));
        let value = value.strip_prefix("0x").expect("hex float prefix");
        let (mantissa, exponent) = value.split_once('p').expect("hex float exponent");
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let whole = u64::from_str_radix(whole, 16).expect("hex integer mantissa") as f64;
        let fraction = if fraction.is_empty() {
            0.0
        } else {
            u64::from_str_radix(fraction, 16).expect("hex fraction") as f64
                / 16_f64.powi(fraction.len() as i32)
        };
        let sign = if negative { -1.0 } else { 1.0 };
        (sign * (whole + fraction) * 2_f64.powi(exponent.parse().expect("binary exponent"))) as f32
    }

    fn near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() <= 2.0e-6,
            "{actual:?} differs from native {expected:?}"
        );
    }

    #[test]
    fn cube_copy_thresholds_and_atlas_bounds() {
        for (count, copies) in [(1, 1), (2, 2), (5, 2), (6, 3), (20, 3), (21, 4)] {
            let vertices = cube([1; 6], [1.0, 2.0, 3.0], 0, 0.0, 0.0, count, 1.0).unwrap();
            assert_eq!(vertices.len(), copies * 36);
            for v in vertices {
                assert!(v[3] >= 1.0 / 16.0 && v[3] < 2.0 / 16.0 && v[4] < 1.0 / 16.0);
            }
        }
        assert!(cube([256; 6], [0.0; 3], 0, 0.0, 0.0, 1, 1.0).is_none());
    }

    #[test]
    fn flint_sprite_is_six_vertex_items_atlas_billboard_with_native_bob() {
        let v = sprite(6, [2.0, 3.0, 4.0], 0.0, 0, 0.0, 0.0, 0.5).unwrap();
        assert_eq!(v.len(), 6);
        assert_eq!(&v[0][3..5], &[6.0 / 16.0, 1.0 / 16.0]);
        assert_eq!(&v[1][3..5], &[7.0 / 16.0, 1.0 / 16.0]);
        assert!((v[0][1] - 2.975).abs() < 1e-6);
        assert!((v[2][1] - 3.475).abs() < 1e-6);
        assert_eq!(v[0][5..], [0.5, 0.5, 0.5]);
        let turned = sprite(6, [0.0; 3], std::f32::consts::FRAC_PI_2, 0, 0.0, 0.0, 1.0).unwrap();
        assert!((turned[0][0]).abs() < 1e-6);
        assert!((turned[0][2] + 0.25).abs() < 1e-6);
        let yaw = 0.73_f32;
        let face = sprite(6, [0.0; 3], yaw, 0, 0.0, 0.0, 1.0).unwrap();
        let axis = glam::Vec3::new(
            face[1][0] - face[0][0],
            face[1][1] - face[0][1],
            face[1][2] - face[0][2],
        );
        let vertical = glam::Vec3::new(
            face[2][0] - face[1][0],
            face[2][1] - face[1][1],
            face[2][2] - face[1][2],
        );
        let normal = axis.cross(vertical).normalize();
        let forward = beta_view::Camera::new(glam::Vec3::ZERO, yaw, 0.0, 70.0, 0.05, 128.0)
            .unwrap()
            .forward();
        assert!((normal + forward).length() < 1e-6);
        assert!(sprite(256, [0.0; 3], 0.0, 0, 0.0, 0.0, 1.0).is_none());
    }

    #[test]
    fn flint_sprite_matches_pinned_native_vertices_uv_transform_and_bob() {
        let fixture = include_str!("../../../tests/fixtures/dropped_item_sprite/native.tsv");
        let lines = fixture.lines().collect::<Vec<_>>();
        let case = lines
            .iter()
            .find(|line| line.starts_with("case\t318\t0\t"))
            .expect("native flint case")
            .split('\t')
            .collect::<Vec<_>>();
        let age: i32 = case[3].parse().unwrap();
        let phase = fixture_float(case[4]);
        let position = [
            fixture_float(case[5]),
            fixture_float(case[6]),
            fixture_float(case[7]),
        ];
        let partial = fixture_float(case[8]);
        let native_camera_yaw = fixture_float(case[9]);

        let translation = lines
            .iter()
            .find(|line| line.starts_with("translate\t"))
            .expect("native entity translation")
            .split('\t')
            .skip(1)
            .map(fixture_float)
            .collect::<Vec<_>>();
        let scale = lines
            .iter()
            .find(|line| line.starts_with("scale\t"))
            .expect("native sprite scale")
            .split('\t')
            .skip(1)
            .map(fixture_float)
            .collect::<Vec<_>>();
        let rotate = lines
            .iter()
            .find(|line| line.starts_with("rotate\t"))
            .expect("native billboard rotation")
            .split('\t')
            .skip(1)
            .map(fixture_float)
            .collect::<Vec<_>>();
        assert_eq!(
            lines.iter().find(|line| line.starts_with("texture\t")),
            Some(&"texture\t/gui/items.png")
        );
        near(translation[0], position[0]);
        near(translation[2], position[2]);
        near(scale[0], 0.5);
        near(scale[1], 0.5);
        near(scale[2], 0.5);
        near(rotate[0], 180.0 - native_camera_yaw);
        near(rotate[1], 0.0);
        near(rotate[2], 1.0);
        near(rotate[3], 0.0);

        let native_vertices = lines
            .iter()
            .filter(|line| line.starts_with("vertex\t"))
            .map(|line| {
                line.split('\t')
                    .skip(1)
                    .map(fixture_float)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(native_vertices.len(), 4);
        let bob = translation[1] - position[1];
        near(
            bob,
            beta_core::math::sin((age as f32 + partial) / 10.0 + phase) * 0.1 + 0.1,
        );

        let mesh = sprite(
            6,
            position,
            -native_camera_yaw.to_radians(),
            age,
            partial,
            phase,
            1.0,
        )
        .expect("native flint tile");
        let (sin, cos) = rotate[0].to_radians().sin_cos();
        for (mesh_index, native_index) in [0, 1, 2, 0, 2, 3].into_iter().enumerate() {
            let native = &native_vertices[native_index];
            let local_x = native[0] * scale[0];
            let local_y = native[1] * scale[1];
            let local_z = native[2] * scale[2];
            let expected = [
                translation[0] + local_x * cos + local_z * sin,
                translation[1] + local_y,
                translation[2] - local_x * sin + local_z * cos,
            ];
            for (axis, coordinate) in expected.into_iter().enumerate() {
                near(mesh[mesh_index][axis], coordinate);
            }
            near(mesh[mesh_index][3], native[3]);
            near(mesh[mesh_index][4], native[4]);
        }
    }
}
