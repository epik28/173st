use beta_core::chunk::{BlockData, ChunkData};

use crate::*;

mod atlas;
mod camera;
mod mesh;
mod registry;
mod scene;
mod vertex;

fn mapping(id: u8) -> BlockMapping {
    BlockMapping {
        key: BlockStateKey {
            id,
            metadata: 0,
            above_id: None,
        },
        render_type: 0,
        opaque: true,
        full_cube: true,
        alpha_opaque_faces: [true; 6],
        tiles: [1; 6],
        supported: true,
    }
}
fn one_block_scene(neighbor: bool) -> Scene {
    let mut data = ChunkData::new();
    data.set(
        0,
        1,
        0,
        beta_core::chunk::BlockData {
            id: 1,
            metadata: 0,
            block_light: 3,
            sky_light: 14,
        },
    )
    .unwrap();
    if neighbor {
        data.set(
            1,
            1,
            0,
            beta_core::chunk::BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let bounds = SceneBounds::new(0, 0, 1, 1).unwrap();
    Scene::new(
        bounds,
        vec![SceneChunk { x: 0, z: 0, data }],
        vec![mapping(1)],
    )
    .unwrap()
}

fn blocks_scene(blocks: &[(u8, u8, u8, u8, u8)], mappings: Vec<BlockMapping>) -> Scene {
    let mut data = ChunkData::new();
    for &(x, y, z, id, metadata) in blocks {
        data.set(
            x,
            y,
            z,
            beta_core::chunk::BlockData {
                id,
                metadata,
                ..Default::default()
            },
        )
        .unwrap();
    }
    Scene::new(
        SceneBounds::new(0, 0, 1, 1).unwrap(),
        vec![SceneChunk { x: 0, z: 0, data }],
        mappings,
    )
    .unwrap()
}
