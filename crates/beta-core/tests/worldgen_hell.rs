//! Bounded DIMENSIONS-003-A01 Hell generator regression tests. The frozen C01
//! native corpus is the parity proof; these tests replay every captured array
//! directly and pin the `GeneratedChunk` contract for `WorldType::Hell`.

use beta_core::worldgen::{
    WorldType, generate_chunk, generate_chunk_detail, generate_hell_chunk_detail,
};

const NATIVE: &str = include_str!("../../../tests/fixtures/dimensions_nether/native.tsv");
const INPUT: &str = include_str!("../../../tests/fixtures/dimensions_nether/input.tsv");

fn chunk_rows() -> Vec<Vec<&'static str>> {
    NATIVE
        .lines()
        .filter(|row| row.starts_with("chunk\t"))
        .map(|row| row.split('\t').collect())
        .collect()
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

fn histogram(blocks: &[u8]) -> String {
    let mut counts = [0_u32; 256];
    for &id in blocks {
        counts[id as usize] += 1;
    }
    let mut out = Vec::new();
    for (id, &count) in counts.iter().enumerate() {
        if count > 0 {
            out.push(format!("{id}:{count}"));
        }
    }
    out.join(",")
}

#[test]
fn frozen_native_corpus_matches_every_captured_array() {
    let rows = chunk_rows();
    assert_eq!(rows.len(), 30);
    for row in rows {
        let seed: i64 = row[2].parse().unwrap();
        let cx: i32 = row[3].parse().unwrap();
        let cz: i32 = row[4].parse().unwrap();
        let detail = generate_hell_chunk_detail(seed, cx, cz);
        let chunk = &detail.chunk;
        assert_eq!(&hex_bits(row[5]), &chunk.blocks[..], "blocks {}", row[1]);
        assert_eq!(
            &hex_bits(row[6]),
            &chunk.metadata[..],
            "metadata {}",
            row[1]
        );
        assert_eq!(
            &hex_bits(row[7]),
            &chunk.height_map[..],
            "height {}",
            row[1]
        );
        assert_f64_array(
            row[8],
            &detail.noise.density,
            &format!("density {}", row[1]),
        );
        assert_f64_array(row[9], &detail.noise.p, &format!("p {}", row[1]));
        assert_f64_array(row[10], &detail.noise.q, &format!("q {}", row[1]));
        assert_f64_array(row[11], &detail.noise.r, &format!("r {}", row[1]));
        assert_eq!(
            histogram(&chunk.blocks[..]),
            row[12],
            "histogram {}",
            row[1]
        );
    }
}

#[test]
fn hell_chunk_contract_and_zero_sentinels() {
    let chunk = generate_chunk(0, 0, 0, WorldType::Hell).unwrap();
    assert_eq!(chunk.blocks.len(), 32_768);
    assert_eq!(chunk.metadata.len(), 16_384);
    assert!(chunk.metadata.iter().all(|&value| value == 0));
    assert_eq!(chunk.height_map.len(), 256);
    assert!(chunk.height_map.iter().all(|&value| value <= 127));
    // No climate or biome selection exists in the Nether.
    assert_eq!(chunk.biomes, [0_u8; 256]);
    assert!(chunk.temperature.iter().all(|&value| value == 0.0));
    assert!(chunk.rainfall.iter().all(|&value| value == 0.0));
    assert!(chunk.mixing.iter().all(|&value| value == 0.0));
    assert!(chunk.blocks.contains(&87));
    assert!(chunk.blocks.contains(&0));
}

#[test]
fn hell_chunk_is_repeatable_and_coordinate_dependent() {
    let left = generate_chunk(12345, -1, -1, WorldType::Hell).unwrap();
    let right = generate_chunk(12345, -1, -1, WorldType::Hell).unwrap();
    assert_eq!(left.blocks, right.blocks);
    assert_eq!(left.height_map, right.height_map);
    let other = generate_chunk(12345, 7, -3, WorldType::Hell).unwrap();
    assert_ne!(left.blocks, other.blocks);
}

#[test]
fn generate_chunk_equals_hell_detail_chunk() {
    let detail = generate_hell_chunk_detail(0, 7, -3);
    let chunk = generate_chunk(0, 7, -3, WorldType::Hell).unwrap();
    assert_eq!(detail.chunk.blocks, chunk.blocks);
    assert_eq!(detail.chunk.metadata, chunk.metadata);
    assert_eq!(detail.chunk.height_map, chunk.height_map);
    assert_eq!(detail.noise.density.len(), 425);
    assert_eq!(detail.noise.p.len(), 256);
    assert_eq!(detail.noise.q.len(), 256);
    assert_eq!(detail.noise.r.len(), 256);
}

#[test]
fn normal_detail_api_rejects_hell() {
    assert!(generate_chunk_detail(0, 0, 0, WorldType::Hell).is_err());
}

#[test]
fn input_matrix_matches_the_native_rows() {
    let input: Vec<Vec<&str>> = INPUT.lines().map(|row| row.split('\t').collect()).collect();
    assert_eq!(input.len(), 30);
    for (case, row) in input.iter().zip(chunk_rows()) {
        assert_eq!(case.len(), 4);
        assert_eq!(case[0], row[1]);
        assert_eq!(case[1], row[2]);
        assert_eq!(case[2], row[3]);
        assert_eq!(case[3], row[4]);
    }
}
