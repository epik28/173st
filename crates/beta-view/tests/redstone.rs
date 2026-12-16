//! Bit-exact reproduction of the frozen REDSTONE-RENDER-001-C01 corpus.
//!
//! Every `case`/`vertex` record in
//! `tests/fixtures/redstone_render/native.tsv` is rendered through
//! `beta_view::redstone` at the pinned origin `(0, 64, 0)` and compared word
//! for word. The fixture is read-only and never regenerated here.

use std::path::PathBuf;

use beta_view::redstone::{self, RedstoneError, WireConnections};

const ORIGIN: [i32; 3] = [0, 64, 0];

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/redstone_render/native.tsv")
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

fn connections(name: &str) -> WireConnections {
    let Some(side) = name
        .strip_prefix("wire-")
        .and_then(|rest| rest.split_once('-'))
        .map(|(_, side)| side)
    else {
        return WireConnections::NONE;
    };
    let mut connections = WireConnections::NONE;
    match side {
        "isolated" => {}
        "north" => connections.north = true,
        "east" => connections.east = true,
        "south" => connections.south = true,
        "west" => connections.west = true,
        "cross-wire" | "cross-solid" => {
            connections = WireConnections {
                north: true,
                east: true,
                south: true,
                west: true,
            };
        }
        other => panic!("unexpected wire side {other}"),
    }
    connections
}

fn render_words(block: u8, metadata: u8, connections: WireConnections) -> (bool, Vec<[String; 8]>) {
    let mesh = redstone::render_at(block, metadata, connections, ORIGIN)
        .unwrap_or_else(|error| panic!("block {block} meta {metadata}: {error}"));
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
    let raw = std::fs::read_to_string(fixture_path()).expect("redstone fixture");
    let records = parse_fixture(&raw);
    assert_eq!(records.len(), 188, "pinned case count");
    let mut total = 0;
    for record in &records {
        let (rendered, words) =
            render_words(record.block, record.metadata, connections(&record.name));
        assert_eq!(
            u8::from(rendered),
            record.rendered,
            "{} rendered flag",
            record.name
        );
        assert_eq!(words.len(), record.count, "{} vertex count", record.name);
        assert_eq!(
            words, record.vertices,
            "{} vertices differ from the frozen corpus",
            record.name
        );
        total += words.len();
    }
    assert_eq!(total, 4362, "pinned vertex count");
}

#[test]
fn wrong_meta_or_neighbour_is_rejected_instead_of_invented() {
    assert_eq!(
        redstone::render(75, 0, WireConnections::NONE),
        Err(RedstoneError::InvalidMetadata {
            block: 75,
            metadata: 0
        })
    );
    let diagonal = WireConnections {
        north: true,
        east: true,
        ..WireConnections::NONE
    };
    assert_eq!(
        redstone::render(55, 0, diagonal),
        Err(RedstoneError::UnsupportedWireConnections(0b0011))
    );
    assert_eq!(
        redstone::render(50, 0, WireConnections::NONE),
        Err(RedstoneError::UnsupportedBlock(50))
    );
}

#[test]
fn deliberately_wrong_meta_does_not_match_the_corpus() {
    let raw = std::fs::read_to_string(fixture_path()).expect("redstone fixture");
    let records = parse_fixture(&raw);
    let lever_two = records
        .iter()
        .find(|record| record.name == "lever-2")
        .expect("lever-2 in corpus");
    let (_, wrong_meta) = render_words(69, 1, WireConnections::NONE);
    assert_ne!(wrong_meta, lever_two.vertices);
}
