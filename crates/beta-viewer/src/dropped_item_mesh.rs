//! CPU mesh for the native full-cube branch of `bb.a(hl,...)`.
//! Uses the `cv` cube quads checked against the inventory-cube native fixture;
//! GL lighting and camera interpolation are supplied by the caller.
use beta_core::{java_random::JavaRandom, math};

/// Position, terrain-atlas UV and color, ready for the terrain pipeline.
pub type Vertex = [f32; 8];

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
}
