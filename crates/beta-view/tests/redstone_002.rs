//! Bit-exact reproduction of the frozen REDSTONE-RENDER-002-C01 corpus.
//!
//! `tests/fixtures/redstone_render_002/input.tsv` is the authoritative scene
//! list (rendered block/metadata plus explicit neighbour cells) and
//! `native.tsv` the original Tessellator capture. Every case is rendered
//! through `beta_view::redstone::render_with_neighbors` at the pinned origin
//! `(0, 64, 0)` and compared word for word. Fixtures are read-only here.

use std::path::PathBuf;

use beta_view::redstone::{self, NeighborBlock, RedstoneError, RedstoneNeighbors};

const ORIGIN: [i32; 3] = [0, 64, 0];
const EXPECTED_CASES: usize = 232;
const EXPECTED_VERTICES: usize = 10_212;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/redstone_render_002")
        .join(name)
}

#[derive(Debug)]
struct Scene {
    name: String,
    block: u8,
    metadata: u8,
    neighbors: RedstoneNeighbors,
}

#[derive(Debug)]
struct Record {
    name: String,
    block: u8,
    metadata: u8,
    rendered: u8,
    count: usize,
    vertices: Vec<[String; 8]>,
}

fn parse_scenes(raw: &str) -> Vec<Scene> {
    let mut scenes = Vec::new();
    for line in raw.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 4, "scene row width: {line}");
        let mut neighbors = RedstoneNeighbors::EMPTY;
        if !fields[3].is_empty() {
            for part in fields[3].split(',') {
                let (side, cell) = part.split_once('=').expect("side=id:meta");
                let (id, metadata) = cell.split_once(':').expect("id:meta");
                let id: u8 = id.parse().expect("neighbour id");
                let metadata: u8 = metadata.parse().expect("neighbour metadata");
                // The corpus only uses air, stone, glass, wire and repeaters;
                // the pinned proxy answers `xp.h` true only for stone.
                assert!(
                    matches!(id, 0 | 1 | 20 | 55 | 93 | 94),
                    "unexpected corpus neighbour id {id}"
                );
                let block = NeighborBlock {
                    id,
                    metadata,
                    opaque: id == 1,
                };
                match side {
                    "N" => neighbors.north = block,
                    "E" => neighbors.east = block,
                    "S" => neighbors.south = block,
                    "W" => neighbors.west = block,
                    "U" => neighbors.up = block,
                    "D" => neighbors.down = block,
                    other => panic!("unexpected side {other}"),
                }
            }
        }
        scenes.push(Scene {
            name: fields[0].to_owned(),
            block: fields[1].parse().expect("scene block"),
            metadata: fields[2].parse().expect("scene metadata"),
            neighbors,
        });
    }
    scenes
}

fn parse_fixture(raw: &str) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    for line in raw.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        match fields[0] {
            "case" => {
                assert_eq!(fields.len(), 6, "case record width");
                records.push(Record {
                    name: fields[1].to_owned(),
                    block: fields[2].parse().expect("case block id"),
                    metadata: fields[3].parse().expect("case metadata"),
                    rendered: fields[4].parse().expect("case rendered flag"),
                    count: fields[5].parse().expect("case vertex count"),
                    vertices: Vec::new(),
                });
            }
            "vertex" => {
                assert_eq!(fields.len(), 11, "vertex record width");
                let record = records.last_mut().expect("vertex before case");
                assert_eq!(fields[1], record.name, "vertex bound to its case");
                assert_eq!(
                    fields[2].parse::<usize>().expect("vertex index"),
                    record.vertices.len(),
                    "vertex indices are sequential"
                );
                let mut words: [String; 8] = Default::default();
                for (word, field) in words.iter_mut().zip(&fields[3..]) {
                    *word = (*field).to_owned();
                }
                record.vertices.push(words);
            }
            _ => {}
        }
    }
    records
}

fn render_words(scene: &Scene) -> (bool, Vec<[String; 8]>) {
    let mesh =
        redstone::render_with_neighbors(scene.block, scene.metadata, &scene.neighbors, ORIGIN)
            .unwrap_or_else(|error| {
                panic!("block {} meta {}: {error}", scene.block, scene.metadata)
            });
    let words = mesh
        .vertices
        .iter()
        .map(|vertex| {
            [
                format!("{:08x}", vertex.position[0].to_bits()),
                format!("{:08x}", vertex.position[1].to_bits()),
                format!("{:08x}", vertex.position[2].to_bits()),
                format!("{:08x}", vertex.uv[0].to_bits()),
                format!("{:08x}", vertex.uv[1].to_bits()),
                format!("{:08x}", vertex.color),
                "00000000".to_owned(),
                "00000000".to_owned(),
            ]
        })
        .collect();
    (mesh.rendered, words)
}

#[test]
fn every_native_corpus_vertex_is_reproduced() {
    let scenes = parse_scenes(&std::fs::read_to_string(fixture_path("input.tsv")).expect("scenes"));
    let records =
        parse_fixture(&std::fs::read_to_string(fixture_path("native.tsv")).expect("fixture"));
    assert_eq!(records.len(), EXPECTED_CASES, "pinned case count");
    assert_eq!(scenes.len(), records.len(), "scenes and cases");
    let mut total = 0;
    for (scene, record) in scenes.iter().zip(&records) {
        assert_eq!(scene.name, record.name, "scene order matches the corpus");
        assert_eq!(scene.block, record.block, "{} block", scene.name);
        assert_eq!(scene.metadata, record.metadata, "{} metadata", scene.name);
        let (rendered, words) = render_words(scene);
        assert_eq!(
            u8::from(rendered),
            record.rendered,
            "{} rendered flag",
            scene.name
        );
        assert_eq!(words.len(), record.count, "{} vertex count", scene.name);
        assert_eq!(
            words, record.vertices,
            "{} vertices differ from the frozen corpus",
            scene.name
        );
        total += words.len();
    }
    assert_eq!(total, EXPECTED_VERTICES, "pinned vertex count");
}

#[test]
fn wire_mask_is_computed_from_neighbours() {
    let wire = NeighborBlock {
        id: 55,
        metadata: 0,
        opaque: false,
    };
    let stone = NeighborBlock {
        id: 1,
        metadata: 0,
        opaque: true,
    };
    let repeater = |metadata| NeighborBlock {
        id: 93,
        metadata,
        opaque: false,
    };
    // Repeater metadata 0 faces north, 1 east, 2 south, 3 west (jj.b = 2,3,0,1).
    let facing_north = RedstoneNeighbors {
        north: repeater(0),
        ..RedstoneNeighbors::EMPTY
    };
    assert_eq!(
        redstone::wire_connections(&facing_north),
        redstone::WireConnections {
            north: true,
            ..redstone::WireConnections::NONE
        }
    );
    let facing_away = RedstoneNeighbors {
        north: repeater(2),
        ..RedstoneNeighbors::EMPTY
    };
    assert_eq!(
        redstone::wire_connections(&facing_away),
        redstone::WireConnections::NONE
    );
    let mixed = RedstoneNeighbors {
        north: wire,
        east: stone,
        south: repeater(1),
        west: repeater(3),
        ..RedstoneNeighbors::EMPTY
    };
    assert_eq!(
        redstone::wire_connections(&mixed),
        redstone::WireConnections {
            north: true,
            east: true,
            south: false,
            west: true,
        }
    );
}

#[test]
fn incomplete_context_is_air_and_never_panics() {
    // Only the north cell is known; every other axis stays air.
    let partial = RedstoneNeighbors {
        north: NeighborBlock {
            id: 55,
            metadata: 0,
            opaque: false,
        },
        ..RedstoneNeighbors::EMPTY
    };
    let mesh = redstone::render_with_neighbors(55, 0, &partial, ORIGIN).expect("wire");
    assert!(mesh.rendered);
    assert_eq!(mesh.vertices.len(), 12);
    // The same context expressed as an explicit air neighbour is identical.
    let explicit = RedstoneNeighbors {
        north: partial.north,
        east: NeighborBlock::AIR,
        south: NeighborBlock::AIR,
        west: NeighborBlock::AIR,
        up: NeighborBlock::AIR,
        down: NeighborBlock::AIR,
    };
    assert_eq!(
        redstone::render_with_neighbors(55, 0, &explicit, ORIGIN),
        Ok(mesh)
    );
}

#[test]
fn invalid_metadata_and_blocks_are_rejected_atomically() {
    assert_eq!(
        redstone::render_with_neighbors(69, 7, &RedstoneNeighbors::EMPTY, ORIGIN),
        Err(RedstoneError::InvalidMetadata {
            block: 69,
            metadata: 7
        })
    );
    assert_eq!(
        redstone::render_with_neighbors(33, 6, &RedstoneNeighbors::EMPTY, ORIGIN),
        Err(RedstoneError::InvalidMetadata {
            block: 33,
            metadata: 6
        })
    );
    assert_eq!(
        redstone::render_with_neighbors(50, 0, &RedstoneNeighbors::EMPTY, ORIGIN),
        Err(RedstoneError::UnsupportedBlock(50))
    );
}
