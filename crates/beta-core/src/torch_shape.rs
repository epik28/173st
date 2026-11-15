//! Native Beta 1.7.3 torch ray-selection bounds for block ID 50.
//!
//! These boxes are used by the block's ray intersection path. Native torches
//! return no physical collision box, so these bounds must not be used as entity
//! collision geometry.

use crate::geometry::Aabb;

/// Return native torch selection bounds for metadata 0 through 15.
///
/// The original `vm.a(fd, x, y, z, start, end)` masks metadata with `7` before
/// selecting the shape. The block is at the local origin; callers can translate
/// the result to world coordinates with [`Aabb::offset`]. Metadata 5 through 7
/// and all values with the same low three bits use the upright torch bounds.
#[must_use]
pub fn raycast_bounds(metadata: u8) -> Aabb {
    let f = f64::from;
    match metadata & 7 {
        1 => Aabb::new(
            [f(0.0_f32), f(0.2_f32), f(0.35_f32)],
            [f(0.3_f32), f(0.8_f32), f(0.65_f32)],
        ),
        2 => Aabb::new(
            [f(0.7_f32), f(0.2_f32), f(0.35_f32)],
            [f(1.0_f32), f(0.8_f32), f(0.65_f32)],
        ),
        3 => Aabb::new(
            [f(0.35_f32), f(0.2_f32), f(0.0_f32)],
            [f(0.65_f32), f(0.8_f32), f(0.3_f32)],
        ),
        4 => Aabb::new(
            [f(0.35_f32), f(0.2_f32), f(0.7_f32)],
            [f(0.65_f32), f(0.8_f32), f(1.0_f32)],
        ),
        _ => Aabb::new(
            [f(0.4_f32), f(0.0_f32), f(0.4_f32)],
            [f(0.6_f32), f(0.6_f32), f(0.6_f32)],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_native_metadata_boxes_match_pinned_ray_fixture() {
        let mut rows = include_str!("../../../tests/fixtures/torch_ray_shape/native.tsv").lines();
        assert_eq!(
            rows.next(),
            Some(
                "#TORCH_RAY_SHAPE_NATIVE\t1\taf1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
            )
        );
        assert_eq!(
            rows.next(),
            Some(
                "#metadata\tmin_x_f32\tmin_y_f32\tmin_z_f32\tmax_x_f32\tmax_y_f32\tmax_z_f32\tcenter_probe\tphysical_collision_box\t+x\t-x\t+y\t-y\t+z\t-z"
            )
        );
        let mut count = 0;
        for (metadata, row) in rows.enumerate() {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 15, "{row}");
            assert_eq!(fields[0].parse::<usize>().unwrap(), metadata, "{row}");
            assert_eq!(fields[8], "none", "native torch physical collision box");
            let bounds = raycast_bounds(metadata as u8);
            let words = [
                bounds.min[0],
                bounds.min[1],
                bounds.min[2],
                bounds.max[0],
                bounds.max[1],
                bounds.max[2],
            ];
            for (actual, expected) in words.into_iter().zip(&fields[1..7]) {
                assert_eq!(
                    format!("{:08x}", (actual as f32).to_bits()),
                    *expected,
                    "metadata {metadata}"
                );
            }
            for (ray, expected_side) in fields[9..].iter().zip([4, 5, 0, 1, 2, 3]) {
                let parts: Vec<_> = ray.split(',').collect();
                assert_eq!(parts.len(), 4, "metadata {metadata}: {ray}");
                assert_eq!(parts[0].parse::<i32>().unwrap(), expected_side);
                assert!(
                    parts[1..]
                        .iter()
                        .all(|word| u64::from_str_radix(word, 16).is_ok())
                );
            }
            count += 1;
        }
        assert_eq!(count, 16);
    }

    #[test]
    fn metadata_uses_the_native_low_three_bits() {
        for metadata in 0_u8..=u8::MAX {
            assert_eq!(raycast_bounds(metadata), raycast_bounds(metadata & 7));
        }
    }
}
