//! Diagnostic comparison with `tools/oracle/light_sparse_check.py`.
use beta_core::{
    block::{BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS},
    chunk::ChunkData,
};
use sha2::{Digest, Sha256};

fn main() {
    let mut world = BlockScene::new(
        BlockSceneBounds::new(-1, 0, 2, 1).unwrap(),
        vec![
            BlockSceneChunk {
                x: -1,
                z: 0,
                data: ChunkData::new(),
            },
            BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            },
        ],
    )
    .unwrap();
    world
        .relight((-2, 64, 5), MAX_RELIGHT_CELLS, |_, _| (0, 0))
        .unwrap();
    let mut sky = Vec::with_capacity(65536);
    let (mut negative, mut nonnegative) = (0, 0);
    for x in -16..16 {
        for y in 0..128 {
            for z in 0..16 {
                let value = world.block(x, y, z).unwrap().unwrap().sky_light;
                sky.push(value);
                if value != 0 {
                    if x < 0 {
                        negative += 1
                    } else {
                        nonnegative += 1
                    }
                }
            }
        }
    }
    println!("sky_sha256\t{:x}", Sha256::digest(&sky));
    println!("negative_nonzero\t{negative}");
    println!("nonnegative_nonzero\t{nonnegative}");
    println!(
        "minus1_64_5\t{}",
        world.block(-1, 64, 5).unwrap().unwrap().sky_light
    );
    println!(
        "zero_64_5\t{}",
        world.block(0, 64, 5).unwrap().unwrap().sky_light
    );
}
