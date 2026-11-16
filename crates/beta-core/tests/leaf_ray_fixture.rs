use beta_core::block::{
    BlockHitKind, BlockScene, BlockSceneBounds, BlockSceneChunk, RayResult, RayShape,
};
use beta_core::chunk::{BlockData, ChunkData};
use beta_core::geometry::Vec3;

#[test]
fn native_leaf_selection_all_metadata_and_six_faces_and_break() {
    let rays = [
        ([7.0, 64.5, 8.5], [10.0, 64.5, 8.5]),
        ([10.0, 64.5, 8.5], [7.0, 64.5, 8.5]),
        ([8.5, 63.0, 8.5], [8.5, 66.0, 8.5]),
        ([8.5, 66.0, 8.5], [8.5, 63.0, 8.5]),
        ([8.5, 64.5, 7.0], [8.5, 64.5, 10.0]),
        ([8.5, 64.5, 10.0], [8.5, 64.5, 7.0]),
    ];
    let mut cases = 0;
    for row in include_str!("../../../tests/fixtures/leaf_ray/native.tsv")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let f: Vec<_> = row.split('\t').collect();
        let meta = f[0].parse::<u8>().unwrap();
        assert_eq!(
            &f[1..7],
            &[
                "00000000", "00000000", "00000000", "3f800000", "3f800000", "3f800000"
            ]
        );
        let mut chunk = ChunkData::new();
        chunk
            .set(
                8,
                64,
                8,
                BlockData {
                    id: 18,
                    metadata: meta,
                    ..BlockData::default()
                },
            )
            .unwrap();
        let scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk,
            }],
        )
        .unwrap();
        let shapes = |id, md| {
            if id == 18 && md <= 15 {
                RayShape::Leaves
            } else {
                RayShape::Unsupported
            }
        };
        for (idx, (start, end)) in rays.iter().enumerate() {
            let v = |a: [f64; 3]| Vec3::new(a[0], a[1], a[2]);
            let RayResult::Hit(hit) = scene
                .raycast_segment_with_shapes(v(*start), v(*end), false, &shapes)
                .unwrap()
            else {
                panic!("miss {row}")
            };
            let expected: Vec<_> = f[9 + idx].split(',').collect();
            assert_eq!(hit.kind, BlockHitKind::Leaves);
            assert_eq!(hit.face, expected[0].parse::<u8>().unwrap());
            for (actual, e) in [
                hit.position.x - 8.0,
                hit.position.y - 64.0,
                hit.position.z - 8.0,
            ]
            .into_iter()
            .zip(&expected[1..])
            {
                assert_eq!(
                    actual.to_bits(),
                    u64::from_str_radix(e, 16).unwrap(),
                    "{row}"
                );
            }
            let mut copied = scene.clone();
            copied.break_block(hit, &|_, _| false).unwrap();
            assert_eq!(copied.block(8, 64, 8).unwrap().unwrap().id, 0);
            cases += 1;
        }
    }
    assert_eq!(cases, 96);
}
