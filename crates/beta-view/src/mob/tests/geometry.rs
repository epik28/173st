use beta_core::entities::registry::MobKind;

use super::fixture_parts;
use crate::mob::geometry::{posed_position, rotate_axis};
use crate::mob::{
    CORNERS_PER_QUAD, MAX_POSED_VERTICES, MobError, MobPart, MobQuad, MobVertex, POSE_SCALE,
    QUADS_PER_PART, append_posed_vertices,
};

#[test]
fn posed_vertex_count_is_600() {
    let mut out = Vec::new();
    for kind in MobKind::ALL {
        let before = out.len();
        append_posed_vertices(kind, [0.0; 3], 0.0, &mut out).unwrap();
        let expected = if kind == MobKind::Zombie { 168 } else { 144 };
        assert_eq!(out.len() - before, expected, "{}", kind.as_str());
    }
    assert_eq!(out.len(), MAX_POSED_VERTICES);
    let full = out.clone();
    assert_eq!(
        append_posed_vertices(MobKind::Creeper, [0.0; 3], 0.0, &mut out),
        Err(MobError::VertexLimitExceeded {
            requested: 744,
            limit: 600
        })
    );
    assert_eq!(out, full);
    assert_eq!(
        append_posed_vertices(MobKind::Zombie, [f32::NAN, 0.0, 0.0], 0.0, &mut out),
        Err(MobError::NonFinitePose)
    );
    assert_eq!(out, full);
}

#[test]
fn zero_angles_match_scale_formula_exactly() {
    let mut checked = 0;
    for (_, part) in fixture_parts() {
        if part.angles != [0.0; 3] {
            continue;
        }
        for quad in part.quads {
            for vertex in quad.corners {
                let posed = posed_position(part, vertex.position, [0.0; 3], 0.0);
                let expected = [0, 1, 2].map(|axis| {
                    part.rotation_point[axis] * POSE_SCALE + vertex.position[axis] * POSE_SCALE
                });
                assert_eq!(
                    posed.map(f32::to_bits),
                    expected.map(f32::to_bits),
                    "{}",
                    part.field
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

fn synthetic_part(rotation_point: [f32; 3], angles: [f32; 3]) -> MobPart {
    let vertex = MobVertex {
        position: [0.0; 3],
        uv: [0.0; 2],
    };
    MobPart {
        field: "test.part",
        rotation_point,
        angles,
        mirror: false,
        show: true,
        hidden: false,
        rendered: true,
        quads: [MobQuad {
            corners: [vertex; CORNERS_PER_QUAD],
        }; QUADS_PER_PART],
    }
}

#[test]
fn quarter_turn_z_maps_x_to_y() {
    let rotated = rotate_axis([1.0, 0.0, 0.0], 2, std::f32::consts::FRAC_PI_2);
    assert!(rotated[0].abs() <= 1e-6, "{rotated:?}");
    assert!((rotated[1] - 1.0).abs() <= 1e-6, "{rotated:?}");
    assert!(rotated[2].abs() <= 1e-6, "{rotated:?}");
    let part = synthetic_part([0.0; 3], [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
    let posed = posed_position(&part, [16.0, 0.0, 0.0], [0.0; 3], 0.0);
    assert!(posed[0].abs() <= 1e-6, "{posed:?}");
    assert!((posed[1] - 1.0).abs() <= 1e-6, "{posed:?}");
}

#[test]
fn rotation_point_is_translated_after_rotation() {
    let part = synthetic_part([1.0, 0.0, 0.0], [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
    let posed = posed_position(&part, [0.0; 3], [0.0; 3], 0.0);
    // Post-multiplied translate-then-rotate puts the rotation point at +X*scale;
    // a pre-multiplied rotation would put it at +Y*scale instead.
    assert!((posed[0] - POSE_SCALE).abs() <= 1e-6, "{posed:?}");
    assert!(posed[1].abs() <= 1e-6, "{posed:?}");
    assert!(posed[2].abs() <= 1e-6, "{posed:?}");
}

#[test]
fn yaw_rotates_the_whole_part_around_the_entity_origin() {
    let part = synthetic_part([0.0; 3], [0.0; 3]);
    let posed = posed_position(
        &part,
        [16.0, 0.0, 0.0],
        [0.0; 3],
        std::f32::consts::FRAC_PI_2,
    );
    // v * 0.0625 = (1, 0, 0); Ry(90 degrees) maps +X to -Z.
    assert!(posed[0].abs() <= 1e-6, "{posed:?}");
    assert!(posed[1].abs() <= 1e-6, "{posed:?}");
    assert!((posed[2] + 1.0).abs() <= 1e-6, "{posed:?}");
}

#[test]
fn posed_vertices_are_finite_and_bounded() {
    let mut out = Vec::new();
    for kind in MobKind::ALL {
        append_posed_vertices(kind, [0.0; 3], 0.0, &mut out).unwrap();
    }
    for vertex in &out {
        for value in vertex.position.into_iter().chain(vertex.uv) {
            assert!(value.is_finite(), "{value}");
            assert!(value.abs() <= 4.0, "{value}");
        }
    }
    let mut extreme = Vec::new();
    append_posed_vertices(
        MobKind::Zombie,
        [1.0e6, -1.0e6, 1.0e6],
        123.456,
        &mut extreme,
    )
    .unwrap();
    assert_eq!(extreme.len(), 168);
    assert!(
        extreme
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
    );
}

#[test]
fn not_rendered_mobs_return_a_typed_error_and_append_nothing() {
    let mut out = Vec::new();
    for kind in MobKind::V2_CORPUS {
        assert_eq!(
            append_posed_vertices(kind, [0.0; 3], 0.0, &mut out),
            Err(MobError::NotRendered(kind)),
            "{}",
            kind.as_str()
        );
        assert!(out.is_empty(), "{} appended vertices", kind.as_str());
    }
}
