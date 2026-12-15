use super::*;

use glam::Vec3;

#[test]
fn scene_bounds_duplicate_and_camera_validation() {
    assert!(SceneBounds::new(0, 0, 6, 1).is_err());
    assert!(SceneBounds::new(i32::MAX, 0, 2, 1).is_err());
    assert!(SceneBounds::new(i32::MAX / 16, 0, 2, 1).is_err());
    let bounds = SceneBounds::new(0, 0, 1, 1).unwrap();
    assert!(matches!(
        Scene::new(
            bounds,
            vec![
                SceneChunk {
                    x: 0,
                    z: 0,
                    data: ChunkData::new()
                },
                SceneChunk {
                    x: 0,
                    z: 0,
                    data: ChunkData::new()
                },
            ],
            vec![]
        ),
        Err(ViewError::DuplicateChunk { x: 0, z: 0 })
    ));
    assert!(matches!(
        Scene::new(
            bounds,
            vec![SceneChunk {
                x: 1,
                z: 0,
                data: ChunkData::new()
            }],
            vec![]
        ),
        Err(ViewError::ChunkOutsideScene { x: 1, z: 0 })
    ));
    assert!(ChunkData::from_raw(vec![], vec![], vec![], vec![]).is_err());
    assert!(matches!(
        Camera::new(Vec3::ZERO, 0.0, 0.0, 70.0, 0.05, 128.0)
            .unwrap()
            .view_projection(0.0),
        Err(ViewError::InvalidCamera)
    ));
    let mut camera = Camera::beta_start([-9, 64, -5]);
    assert!((camera.forward().length() - 1.0).abs() < f32::EPSILON);
    assert_eq!(camera.right(), Vec3::new(-1.0, 0.0, 0.0));
    let before_strafe = camera.position;
    camera.move_local(0.0, 1.0, 0.0, 1.0, 1.0).unwrap();
    assert!(camera.position.x < before_strafe.x);
    camera.pitch = std::f32::consts::FRAC_PI_2;
    assert!(camera.right().is_finite());
    assert!(camera.view_projection(16.0 / 9.0).unwrap().is_finite());
    assert!(camera.view_projection(16.0 / 9.0).unwrap().is_finite());
    camera.rotate(0.1, 20.0).unwrap();
    assert!(camera.pitch < 1.56 && camera.pitch > 1.55);
    camera.move_local(1.0, 0.0, 0.0, 4.0, 0.5).unwrap();
    assert!(camera.position.is_finite());
}
