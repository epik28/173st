//! Bounded WORLDGEN-EXT-001 LargeBiomes regression tests. The parity runner
//! comparing the probe with the pinned native TSV is the acceptance proof;
//! these tests replay every captured array of the frozen corpus directly.
//!
//! Flat is a recorded negative case, not a missing implementation: Beta 1.7.3
//! has no Flat world type (`xa.a(int)` maps -1/0/1 and returns null otherwise),
//! so no Flat generator is invented here.

use beta_core::worldgen::{WorldType, generate_chunk, generate_large_biomes_chunk_detail};
use std::collections::BTreeMap;

const NATIVE: &str = include_str!("../../../tests/fixtures/worldgen_ext/native.tsv");
const INPUT: &str = include_str!("../../../tests/fixtures/worldgen_ext/input.tsv");
const FLAT: &str = include_str!("../../../tests/fixtures/worldgen_ext/flat.tsv");
const NATIVE_HEADER: &str = concat!(
    "WORLDGEN_EXT_NATIVE\t1\t",
    "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c",
    "\tlarge\tay\tjd\tcases=30\trows=180"
);

fn cases() -> Vec<(&'static str, i64, i32, i32)> {
    INPUT
        .lines()
        .skip(1)
        .map(|row| {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 4, "input row {row}");
            (
                fields[0],
                fields[1].parse().unwrap(),
                fields[2].parse().unwrap(),
                fields[3].parse().unwrap(),
            )
        })
        .collect()
}

/// Six ordered native rows per case: one chunk row plus five noise rows.
fn native_rows() -> BTreeMap<&'static str, Vec<Vec<&'static str>>> {
    let mut rows: BTreeMap<&str, Vec<Vec<&str>>> = BTreeMap::new();
    for line in NATIVE.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        rows.entry(fields[0]).or_default().push(fields);
    }
    rows
}

fn hex_bits(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "odd hex length");
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

fn assert_f64_array(expected_hex: &str, actual: &[f64], label: &str) {
    let expected = hex_bits(expected_hex);
    assert_eq!(expected.len(), actual.len() * 8, "{label}: length");
    for (index, &value) in actual.iter().enumerate() {
        assert_eq!(
            value.to_bits().to_be_bytes(),
            expected[index * 8..index * 8 + 8],
            "{label}: word {index}"
        );
    }
}

#[test]
fn native_ext_header_and_row_count_are_pinned() {
    assert_eq!(NATIVE.lines().next().unwrap(), NATIVE_HEADER);
    assert_eq!(NATIVE.lines().count(), 1 + 180);
    assert_eq!(cases().len(), 30);
}

#[test]
fn every_native_large_biomes_array_is_reproduced() {
    let rows = native_rows();
    for (id, seed, cx, cz) in cases() {
        let native = &rows[id];
        assert_eq!(native.len(), 6, "{id}");
        let row = &native[0];
        assert_eq!(
            (row[1], row[2], row[3]),
            (
                seed.to_string().as_str(),
                cx.to_string().as_str(),
                cz.to_string().as_str()
            ),
            "{id}: input coordinates"
        );

        let detail = generate_large_biomes_chunk_detail(seed, cx, cz);
        let chunk = &detail.chunk;
        assert_eq!(&hex_bits(row[4]), &chunk.blocks[..], "{id}: blocks");
        assert_eq!(&hex_bits(row[5]), &chunk.metadata[..], "{id}: metadata");
        assert_eq!(&hex_bits(row[6]), &chunk.height_map[..], "{id}: height");
        assert_eq!(&hex_bits(row[7]), &chunk.biomes[..], "{id}: biomes");
        assert_f64_array(row[8], &chunk.temperature, &format!("{id}: temperature"));
        assert_f64_array(row[9], &chunk.rainfall, &format!("{id}: rainfall"));
        assert_f64_array(row[10], &chunk.mixing, &format!("{id}: mixing"));

        let noise = [
            ("g", &detail.noise.g[..]),
            ("h", &detail.noise.h[..]),
            ("d", &detail.noise.d[..]),
            ("e", &detail.noise.e[..]),
            ("f", &detail.noise.f[..]),
        ];
        for (label, array) in noise {
            let expected_row = native
                .iter()
                .find(|fields| fields[1] == "noise" && fields[2] == label)
                .unwrap();
            assert_f64_array(expected_row[3], array, &format!("{id}: noise {label}"));
        }

        // The plain entry point returns exactly the same chunk.
        let plain = generate_chunk(seed, cx, cz, WorldType::LargeBiomes).unwrap();
        assert_eq!(plain.blocks, chunk.blocks, "{id}");
        assert_eq!(plain.height_map, chunk.height_map, "{id}");
    }
}

#[test]
fn flat_world_type_is_a_recorded_negative_case() {
    // `xa.a(2)` is absent in the pinned JAR: no flat provider or layers exist,
    // so the ext document records the determination instead of a corpus.
    assert!(FLAT.starts_with("WORLDGEN_EXT_FLAT\t1\t"));
    assert!(FLAT.lines().next().unwrap().ends_with("\tsupported=false"));
    assert!(
        FLAT.lines()
            .any(|line| line == "WORLD_TYPE\t2\t-\txa.a(2)\tabsent")
    );
    assert!(
        FLAT.lines()
            .any(|line| line == "WORLD_TYPE\t1\tay\txa.a(1)\tlarge_biomes")
    );
    // Every `WorldType` variant that exists generates; there is no Flat mode.
    for kind in [WorldType::Normal, WorldType::Hell, WorldType::LargeBiomes] {
        assert!(generate_chunk(0, 0, 0, kind).is_ok(), "{kind:?}");
    }
}
