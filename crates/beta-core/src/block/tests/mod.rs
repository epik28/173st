use crate::block::*;
use crate::chunk::{BlockData, ChunkData};
use crate::geometry::Vec3;

mod edit;
mod raycast;
mod relight;
mod scene;

const CUBES: [bool; 256] = {
    let mut ids = [false; 256];
    ids[1] = true;
    ids[2] = true;
    ids[85] = true;
    ids
};

fn scene(bounds: BlockSceneBounds, chunks: Vec<BlockSceneChunk>) -> BlockScene {
    BlockScene::new(bounds, chunks).unwrap()
}

fn chunk_with(blocks: &[(u8, u8, u8, u8, u8)]) -> ChunkData {
    let mut data = ChunkData::new();
    for &(x, y, z, id, meta) in blocks {
        data.set(
            x,
            y,
            z,
            BlockData {
                id,
                metadata: meta,
                block_light: 4,
                sky_light: 7,
            },
        )
        .unwrap();
    }
    data
}

fn ray(start: Vec3, direction: Vec3, scene: &BlockScene) -> RayResult {
    scene
        .raycast(start, direction, &|id, _meta| CUBES[id as usize])
        .unwrap()
}
