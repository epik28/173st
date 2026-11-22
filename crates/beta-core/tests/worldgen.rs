//! Bounded WORLDGEN-001 regression tests. The parity runner comparing the
//! probe with the native TSV is the acceptance proof; these tests pin the
//! generator's boundaries and a few native arrays directly.

use beta_core::worldgen::{WorldType, generate_chunk, generate_chunk_detail};

const FIXTURE: &str = include_str!("../../../tests/fixtures/worldgen/native.tsv");

fn chunk_rows() -> Vec<Vec<&'static str>> {
    FIXTURE
        .lines()
        .filter(|row| row.split('\t').nth(1) != Some("noise"))
        .map(|row| row.split('\t').collect())
        .collect()
}

fn hex_bits(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect()
}

#[test]
fn bounded_native_corpus_matches_every_captured_array() {
    for row in chunk_rows() {
        let seed: i64 = row[1].parse().unwrap();
        let cx: i32 = row[2].parse().unwrap();
        let cz: i32 = row[3].parse().unwrap();
        let detail = generate_chunk_detail(seed, cx, cz, WorldType::Normal).unwrap();
        let chunk = &detail.chunk;
        assert_eq!(&hex_bits(row[4]), &chunk.blocks[..], "blocks {}", row[0]);
        assert_eq!(
            &hex_bits(row[5]),
            &chunk.metadata[..],
            "metadata {}",
            row[0]
        );
        assert_eq!(
            &hex_bits(row[6]),
            &chunk.height_map[..],
            "height {}",
            row[0]
        );
        assert_eq!(&hex_bits(row[7]), &chunk.biomes[..], "biomes {}", row[0]);
        let arrays = [
            (hex_bits(row[8]), chunk.temperature.as_slice()),
            (hex_bits(row[9]), chunk.rainfall.as_slice()),
            (hex_bits(row[10]), chunk.mixing.as_slice()),
        ];
        for (expected, actual_f64) in &arrays {
            assert_eq!(expected.len(), actual_f64.len() * 8);
            for (index, &value) in actual_f64.iter().enumerate() {
                let bits = &expected[index * 8..index * 8 + 8];
                assert_eq!(
                    value.to_bits().to_be_bytes(),
                    bits,
                    "{} field {}",
                    row[0],
                    index
                );
            }
        }
        let noise = [
            detail.noise.g.as_slice(),
            detail.noise.h.as_slice(),
            detail.noise.d.as_slice(),
            detail.noise.e.as_slice(),
            detail.noise.f.as_slice(),
        ];
        for (label, array) in [
            ("g", noise[0]),
            ("h", noise[1]),
            ("d", noise[2]),
            ("e", noise[3]),
            ("f", noise[4]),
        ] {
            let fixture_row = FIXTURE
                .lines()
                .find(|line| {
                    let fields: Vec<&str> = line.split('\t').collect();
                    fields.len() == 5 && fields[0] == row[0] && fields[2] == label
                })
                .unwrap();
            let expected = hex_bits(fixture_row.split('\t').nth(3).unwrap());
            assert_eq!(expected.len(), array.len() * 8, "noise {label} {}", row[0]);
            for (index, &value) in array.iter().enumerate() {
                assert_eq!(
                    value.to_bits().to_be_bytes(),
                    expected[index * 8..index * 8 + 8],
                    "noise {} {} field {index}",
                    row[0],
                    label
                );
            }
        }
    }
}

#[test]
fn extreme_seeds_and_chunk_coordinates_do_not_panic_or_alias() {
    for seed in [i64::MIN, i64::MAX, 0, -1] {
        for (cx, cz) in [
            (i32::MIN, i32::MAX),
            (i32::MAX, i32::MIN),
            (-1, -1),
            (7, -3),
        ] {
            let first = generate_chunk(seed, cx, cz, WorldType::Normal).unwrap();
            let second = generate_chunk(seed, cx, cz, WorldType::Normal).unwrap();
            assert_eq!(first.blocks, second.blocks);
            assert_eq!(first.height_map, second.height_map);
            assert!(first.blocks.iter().any(|&id| id != 0));
            assert!(first.metadata.iter().all(|&value| value == 0));
        }
    }
}

#[test]
fn generated_chunks_have_native_array_shapes() {
    let chunk = generate_chunk(12345, 7, -3, WorldType::Normal).unwrap();
    assert_eq!(chunk.blocks.len(), 32_768);
    assert_eq!(chunk.metadata.len(), 16_384);
    assert_eq!(chunk.height_map.len(), 256);
    assert_eq!(chunk.biomes.len(), chunk.temperature.len());
    assert_eq!(chunk.rainfall.len(), 256);
    assert_eq!(chunk.mixing.len(), 256);
    assert!(chunk.biomes.iter().all(|&byte| byte != 0));
}
