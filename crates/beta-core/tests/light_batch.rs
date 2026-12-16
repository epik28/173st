//! Equivalence and atomicity tests for `BlockScene::apply_edits_and_relight`
//! (LIGHT-BATCH-001).
//!
//! The reference path is always the accepted sequential one: for each edit,
//! `apply_block_states` with the single cell followed by `relight` on that
//! cell. A batch must produce the same final block/light cells, the same net
//! light updates (final scene against the pre-packet scene), and the same
//! union of dirty chunks as that sequence. The scene revision is the one
//! deliberate difference: the sequential path advances it once per effective
//! edit, the batch once per packet.

use beta_core::{
    block::{
        BlockError, BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS, RelightError,
    },
    chunk::{BlockData, ChunkData},
    light::{emission_level, opacity_level},
};
use std::{
    collections::{BTreeSet, HashMap},
    hint::black_box,
    time::Instant,
};

type Edit = ((i32, i32, i32), u8, u8);
type MaterialFn = fn(u8, u8) -> (u8, u8);

fn opaque_material(id: u8, _metadata: u8) -> (u8, u8) {
    (if id == 0 { 0 } else { 255 }, 0)
}

fn registry_material(id: u8, _metadata: u8) -> (u8, u8) {
    (opacity_level(id), emission_level(id))
}

fn build_scene<F: Fn(i32, i32, i32) -> BlockData>(
    bounds: BlockSceneBounds,
    coords: &[(i32, i32)],
    fill: F,
) -> BlockScene {
    let mut chunks = Vec::new();
    for &(cx, cz) in coords {
        let mut data = ChunkData::new();
        for lx in 0..16u8 {
            for lz in 0..16u8 {
                for y in 0..128u8 {
                    let x = cx * 16 + i32::from(lx);
                    let z = cz * 16 + i32::from(lz);
                    data.set(lx, y, lz, fill(x, i32::from(y), z)).unwrap();
                }
            }
        }
        chunks.push(BlockSceneChunk { x: cx, z: cz, data });
    }
    BlockScene::new(bounds, chunks).unwrap()
}

fn chunk_coords(min: i32, max: i32) -> Vec<(i32, i32)> {
    let mut coords = Vec::new();
    for cx in min..=max {
        for cz in min..=max {
            coords.push((cx, cz));
        }
    }
    coords
}

fn settled_air(_x: i32, y: i32, _z: i32) -> BlockData {
    BlockData {
        id: 0,
        metadata: 0,
        block_light: 0,
        sky_light: if y == 0 { 0 } else { 15 },
    }
}

/// Accepted `light_update` fixture scene (`tests/fixtures/light_update/
/// native.tsv`) in its pre-edit state for one named case.
fn fixture_scene(name: &str) -> (BlockScene, (i32, i32, i32), u8) {
    let text = include_str!("../../../tests/fixtures/light_update/native.tsv");
    let mut native: HashMap<(i32, i32, i32), BlockData> = HashMap::new();
    let mut active = false;
    for line in text.lines() {
        let p: Vec<_> = line.split('\t').collect();
        if p.first() == Some(&"case") {
            active = p.get(1) == Some(&name);
            continue;
        }
        if active && p.len() >= 9 && p[0] == "state" && p[1] == name {
            native.insert(
                (
                    p[2].parse().unwrap(),
                    p[3].parse().unwrap(),
                    p[4].parse().unwrap(),
                ),
                BlockData {
                    id: p[5].parse().unwrap(),
                    metadata: p[6].parse().unwrap(),
                    block_light: p[7].parse().unwrap(),
                    sky_light: p[8].parse().unwrap(),
                },
            );
        }
        if p.first() == Some(&"final") {
            active = false;
        }
    }
    let (target, old_id, new_id): ((i32, i32, i32), u8, u8) = match name {
        "remove" => ((8, 64, 8), 1, 0),
        "place" => ((8, 64, 8), 0, 1),
        "roof" => ((8, 127, 8), 0, 1),
        "edge" => ((15, 64, 8), 0, 1),
        "edge-x31" => ((31, 64, 8), 0, 1),
        other => panic!("unknown light fixture case {other}"),
    };
    let mut scene = build_scene(
        BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
        &chunk_coords(-1, 1),
        |x, y, z| {
            native
                .get(&(x, y, z))
                .copied()
                .unwrap_or(settled_air(x, y, z))
        },
    );
    let current = scene.block(target.0, target.1, target.2).unwrap().unwrap();
    let mut value = current;
    value.id = old_id;
    scene.apply_block_states(&[(target, value)]).unwrap();
    assert_eq!(
        scene
            .block(target.0, target.1, target.2)
            .unwrap()
            .unwrap()
            .id,
        old_id
    );
    (scene, target, new_id)
}

/// Solid ground below y=60, a dark cavity at y=60..70, and a roof layer at
/// y=70 with two holes at z=8 plus one solid cell at (20, 70, 8) that a
/// packet can reopen. The shallow cavity keeps the reopening flood inside
/// the per-call visited budget of a single sequential relight.
fn roof_scene() -> BlockScene {
    build_scene(
        BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
        &chunk_coords(-1, 1),
        |x, y, z| {
            if y < 60 {
                BlockData {
                    id: 1,
                    sky_light: 0,
                    ..settled_air(x, y, z)
                }
            } else if y < 70 {
                BlockData {
                    sky_light: 0,
                    ..settled_air(x, y, z)
                }
            } else if y == 70 && !((x == 8 || x == 9) && z == 8) {
                BlockData {
                    id: 1,
                    sky_light: 0,
                    ..settled_air(x, y, z)
                }
            } else if y == 70 {
                BlockData {
                    sky_light: 0,
                    ..settled_air(x, y, z)
                }
            } else {
                settled_air(x, y, z)
            }
        },
    )
}

fn scene_cells(scene: &BlockScene) -> Vec<((i32, i32, i32), BlockData)> {
    let bounds = scene.bounds();
    let mut cells = Vec::new();
    for cx in bounds.min_chunk_x..bounds.min_chunk_x + i32::from(bounds.width) {
        for cz in bounds.min_chunk_z..bounds.min_chunk_z + i32::from(bounds.depth) {
            for x in cx * 16..cx * 16 + 16 {
                for z in cz * 16..cz * 16 + 16 {
                    for y in 0..128 {
                        if let Some(block) = scene.block(x, y, z).unwrap() {
                            cells.push(((x, y, z), block));
                        }
                    }
                }
            }
        }
    }
    cells
}

fn net_light_updates(before: &BlockScene, after: &BlockScene) -> Vec<((i32, i32, i32), u8, u8)> {
    let mut updates = Vec::new();
    for (position, block) in scene_cells(after) {
        let prior = before
            .block(position.0, position.1, position.2)
            .unwrap()
            .unwrap();
        if (prior.block_light, prior.sky_light) != (block.block_light, block.sky_light) {
            updates.push((position, block.block_light, block.sky_light));
        }
    }
    updates.sort_unstable();
    updates
}

struct SequentialOutcome {
    scene: BlockScene,
    dirty_chunks: Vec<(i32, i32)>,
    unloaded_neighbors: Vec<(i32, i32, i32)>,
}

fn sequential(initial: &BlockScene, edits: &[Edit], material: MaterialFn) -> SequentialOutcome {
    let mut scene = initial.clone();
    let mut dirty = BTreeSet::new();
    let mut unloaded = BTreeSet::new();
    for &((x, y, z), id, metadata) in edits {
        let mut value = scene.block(x, y, z).unwrap().unwrap();
        value.id = id;
        value.metadata = metadata;
        scene.apply_block_states(&[((x, y, z), value)]).unwrap();
        let result = scene
            .relight((x, y, z), MAX_RELIGHT_CELLS, material)
            .unwrap();
        dirty.extend(result.dirty_chunks);
        unloaded.extend(result.unloaded_neighbors);
    }
    SequentialOutcome {
        scene,
        dirty_chunks: dirty.into_iter().collect(),
        unloaded_neighbors: unloaded.into_iter().collect(),
    }
}

fn assert_batch_matches_sequential(initial: &BlockScene, edits: &[Edit], material: MaterialFn) {
    let sequential = sequential(initial, edits, material);
    let mut batch_scene = initial.clone();
    let result = batch_scene
        .apply_edits_and_relight(edits, MAX_RELIGHT_CELLS, material)
        .expect("batched relight must succeed");
    assert_eq!(
        scene_cells(&batch_scene),
        scene_cells(&sequential.scene),
        "final block/light cells diverge"
    );
    assert_eq!(
        result.light_updates,
        net_light_updates(initial, &sequential.scene),
        "net light updates diverge"
    );
    assert_eq!(
        result.dirty_chunks, sequential.dirty_chunks,
        "dirty-union diverges"
    );
    assert_eq!(
        result.unloaded_neighbors, sequential.unloaded_neighbors,
        "unloaded-neighbour union diverges"
    );
    assert_eq!(result.changed, edits[0].0);
}

#[test]
fn batch_matches_sequential_on_accepted_light_fixture_cases_individually() {
    for name in ["remove", "place", "roof", "edge", "edge-x31"] {
        let (scene, target, new_id) = fixture_scene(name);
        assert_batch_matches_sequential(&scene, &[(target, new_id, 0)], opaque_material);
    }
}

#[test]
fn batch_matches_sequential_on_combined_fixture_edits() {
    let (scene, _target, _new_id) = fixture_scene("place");
    let edits: [Edit; 5] = [
        ((8, 64, 8), 1, 0),
        ((15, 64, 8), 1, 0),
        ((8, 127, 8), 1, 0),
        ((31, 64, 8), 1, 0),
        ((-16, 64, -16), 1, 0),
    ];
    assert_batch_matches_sequential(&scene, &edits, opaque_material);
}

#[test]
fn batch_matches_sequential_on_synthetic_roof_hole_close_and_reopen() {
    let scene = roof_scene();
    // Close the western shaft (the eastern shaft at x=9 stays open, so the
    // cavity keeps a light source in both paths), reopen two solid cells,
    // and include an already-solid no-op edit that must still seed relight.
    let edits: [Edit; 4] = [
        ((8, 70, 8), 1, 0),
        ((20, 70, 8), 0, 0),
        ((-8, 70, -8), 0, 0),
        ((0, 70, 0), 1, 0),
    ];
    assert_batch_matches_sequential(&scene, &edits, opaque_material);
}

#[test]
fn batch_matches_sequential_on_sparse_single_chunk() {
    // One loaded chunk with fully dark (zero) stored light, as in the
    // accepted sparse probe: columns touching a missing neighbour chunk
    // are skipped by the native column-availability rule.
    let scene = build_scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        &[(0, 0)],
        |_, _, _| BlockData::default(),
    );
    let edits: [Edit; 4] = [
        ((1, 64, 1), 1, 0),
        ((8, 64, 8), 0, 0),
        ((15, 64, 15), 1, 0),
        ((8, 63, 8), 1, 0),
    ];
    assert_batch_matches_sequential(&scene, &edits, opaque_material);
}

#[test]
fn batch_matches_sequential_across_chunk_seam_with_emitting_blocks() {
    let scene = build_scene(
        BlockSceneBounds::new(-1, 0, 2, 1).unwrap(),
        &[(-1, 0), (0, 0)],
        settled_air,
    );
    let edits: [Edit; 4] = [
        ((-2, 64, 5), 1, 0),
        ((-1, 64, 5), 89, 0),
        ((0, 64, 5), 89, 0),
        ((1, 64, 5), 50, 5),
    ];
    assert_batch_matches_sequential(&scene, &edits, registry_material);
}

#[test]
fn batch_matches_sequential_for_spread_edits_in_settled_air() {
    let scene = build_scene(
        BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
        &chunk_coords(-1, 1),
        settled_air,
    );
    let mut edits = Vec::new();
    for ix in 0..5i32 {
        for iz in 0..5i32 {
            // One emitting centre cell; the rest are opaque stone, whose
            // sky-light shadow stays well inside the packet budget.
            let id = if ix == 2 && iz == 2 { 89 } else { 1 };
            edits.push(((-14 + ix * 7, 64, -14 + iz * 7), id, 0));
        }
    }
    assert_batch_matches_sequential(&scene, &edits, registry_material);
}

#[test]
fn batch_advances_revision_once_per_effective_packet() {
    let mut scene = build_scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        &[(0, 0)],
        settled_air,
    );
    assert_eq!(scene.revision(), 0);
    let edits: [Edit; 3] = [((2, 64, 2), 1, 0), ((8, 64, 8), 1, 0), ((13, 64, 13), 1, 0)];
    scene
        .apply_edits_and_relight(&edits, MAX_RELIGHT_CELLS, opaque_material)
        .unwrap();
    assert_eq!(scene.revision(), 1);
    // Re-applying the same packet is a relight without a block change, so
    // the revision must not advance again (as with apply+relight no-ops).
    scene
        .apply_edits_and_relight(&edits, MAX_RELIGHT_CELLS, opaque_material)
        .unwrap();
    assert_eq!(scene.revision(), 1);
}

#[test]
fn batch_errors_leave_scene_and_revision_unchanged() {
    fn bad_emission_material(_id: u8, _metadata: u8) -> (u8, u8) {
        (0, 16)
    }

    let initial = build_scene(
        BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
        &[(0, 0)],
        settled_air,
    );
    let cells_before = scene_cells(&initial);
    let mut scene = initial.clone();
    let edits: [Edit; 2] = [((8, 64, 8), 1, 0), ((9, 64, 8), 1, 0)];

    assert_eq!(
        scene.apply_edits_and_relight(&edits, 1, opaque_material),
        Err(RelightError::QueueLimitExceeded { limit: 1 })
    );
    assert_eq!(
        scene.apply_edits_and_relight(&edits, 0, opaque_material),
        Err(RelightError::InvalidQueueLimit)
    );
    assert_eq!(
        scene.apply_edits_and_relight(&edits, MAX_RELIGHT_CELLS + 1, opaque_material),
        Err(RelightError::InvalidQueueLimit)
    );
    assert_eq!(
        scene.apply_edits_and_relight(&[], MAX_RELIGHT_CELLS, opaque_material),
        Err(RelightError::InvalidCoordinate)
    );
    assert_eq!(
        scene.apply_edits_and_relight(
            &[((8, 64, 8), 1, 0), ((8, 64, 8), 0, 0)],
            MAX_RELIGHT_CELLS,
            opaque_material,
        ),
        Err(RelightError::Scene(BlockError::DuplicateBlockUpdate {
            x: 8,
            y: 64,
            z: 8,
        }))
    );
    assert_eq!(
        scene.apply_edits_and_relight(
            &[((100, 64, 100), 1, 0)],
            MAX_RELIGHT_CELLS,
            opaque_material
        ),
        Err(RelightError::Scene(BlockError::TargetUnloaded {
            x: 100,
            y: 64,
            z: 100,
        }))
    );
    assert!(matches!(
        scene.apply_edits_and_relight(&[((8, 64, 8), 1, 16)], MAX_RELIGHT_CELLS, opaque_material),
        Err(RelightError::Scene(BlockError::Chunk(_)))
    ));
    assert_eq!(
        scene.apply_edits_and_relight(&edits, MAX_RELIGHT_CELLS, bad_emission_material),
        Err(RelightError::InvalidMaterial)
    );

    assert_eq!(scene_cells(&scene), cells_before);
    assert_eq!(scene.revision(), initial.revision());
}

fn benchmark_scene() -> BlockScene {
    build_scene(
        BlockSceneBounds::new(-2, -2, 5, 5).unwrap(),
        &chunk_coords(-2, 2),
        settled_air,
    )
}

fn benchmark_edits() -> Vec<Edit> {
    let mut edits = Vec::with_capacity(100);
    // One local 10x10 patch inside a single chunk area, the shape of a
    // population packet (a surface/feature layer written into one chunk).
    for ix in 0..10i32 {
        for iz in 0..10i32 {
            edits.push(((ix, 64, iz), 1, 0));
        }
    }
    edits
}

fn median_us(times: &mut [u128]) -> u128 {
    times.sort_unstable();
    times[times.len() / 2] / 1_000
}

/// Honest median benchmark: batch vs the sum of the 100 sequential
/// apply+relight calls, each sample starting from the same prepared clone
/// (clone preparation is outside both timings).
#[test]
#[ignore = "benchmark: run with cargo test --release -p beta-core --test light_batch -- --ignored --nocapture"]
fn batch_benchmark_100_edits_median_vs_sequential() {
    let initial = benchmark_scene();
    let edits = benchmark_edits();
    assert_eq!(edits.len(), 100);
    assert_batch_matches_sequential(&initial, &edits, opaque_material);

    const SAMPLES: usize = 9;
    let mut batch_times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let mut scene = initial.clone();
        let start = Instant::now();
        let result = scene
            .apply_edits_and_relight(&edits, MAX_RELIGHT_CELLS, opaque_material)
            .unwrap();
        batch_times.push(start.elapsed().as_nanos());
        black_box(&scene);
        black_box(&result);
    }
    let mut sequential_times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let mut scene = initial.clone();
        let start = Instant::now();
        for &((x, y, z), id, metadata) in &edits {
            let mut value = scene.block(x, y, z).unwrap().unwrap();
            value.id = id;
            value.metadata = metadata;
            scene.apply_block_states(&[((x, y, z), value)]).unwrap();
            let result = scene
                .relight((x, y, z), MAX_RELIGHT_CELLS, opaque_material)
                .unwrap();
            black_box(&result);
        }
        sequential_times.push(start.elapsed().as_nanos());
        black_box(&scene);
    }
    let batch_median_us = median_us(&mut batch_times);
    let sequential_median_us = median_us(&mut sequential_times);
    eprintln!(
        "LIGHT-BATCH-001 BENCH edits={} samples={SAMPLES} batch_median_us={batch_median_us} sequential_median_us={sequential_median_us} speedup={:.2}x",
        edits.len(),
        sequential_median_us as f64 / batch_median_us.max(1) as f64,
    );
}
