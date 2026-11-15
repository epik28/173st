use beta_core::{
    block::{BlockHit, BlockHitKind, BlockScene, BlockSceneBounds, BlockSceneChunk},
    chunk::{BlockData, ChunkData},
    geometry::Vec3,
};

#[test]
fn native_item_block_variants_preserve_metadata_when_placed() {
    let fixture = include_str!("../../../tests/fixtures/block-placement/variants-native.tsv");
    let mut rows = 0;
    for line in fixture.lines().filter(|line| !line.starts_with('#')) {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 11);
        let item_id: u8 = row[1].parse().unwrap();
        let metadata: u8 = row[2].parse().unwrap();
        let side: u8 = row[3].parse().unwrap();
        assert_eq!(row[4], "true", "{}", row[0]);
        assert_eq!(row[5], "1:0", "{}", row[0]);
        let mut scene = scene();
        let hit = BlockHit {
            x: 0,
            y: 10,
            z: 0,
            face: side,
            position: Vec3::new(0.5, 10.5, 0.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        let edit = scene
            .place_block(hit, item_id, metadata, &|id, data| {
                id == 1 && data == 0 || id == 17 && data <= 3 || id == 35 && data <= 15
            })
            .unwrap_or_else(|error| panic!("{}: {error}", row[0]));
        let (x, y, z) = edit.changed;
        let placed = scene.block(x, y, z).unwrap().unwrap();
        assert_eq!(
            (placed.id, placed.metadata),
            (item_id, metadata),
            "{}",
            row[0]
        );
        assert_eq!(
            row[6],
            format!("{}:{}", placed.id, placed.metadata),
            "{}",
            row[0]
        );
        assert_eq!(row[7], "4", "{}", row[0]);
        assert_eq!(row[8], "3", "{}", row[0]);
        assert_eq!(row[9], row[10], "{}", row[0]);
        rows += 1;
    }
    assert_eq!(rows, 3);
}

fn scene() -> BlockScene {
    let chunks = (-1..=1)
        .flat_map(|x| {
            (-1..=1).map(move |z| {
                let mut data = ChunkData::new();
                if (x, z) == (0, 0) {
                    data.set(
                        0,
                        10,
                        0,
                        BlockData {
                            id: 1,
                            ..BlockData::default()
                        },
                    )
                    .unwrap();
                }
                BlockSceneChunk { x, z, data }
            })
        })
        .collect();
    BlockScene::new(BlockSceneBounds::new(-1, -1, 3, 3).unwrap(), chunks).unwrap()
}
