//! Emit a synthetic region using region_edit::replace_local for the native qj check.

use beta_core::region::{RegionLimits, region_coord};
use beta_core::{nbt, region_edit};
use std::io::{self, Write};

fn payloads() -> Result<(Vec<u8>, Vec<u8>), Box<dyn std::error::Error>> {
    let mut rows = include_str!("../../../tests/fixtures/region_edit/payloads.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut result = Vec::new();
    for expected_id in ["neighbor", "replacement"] {
        let row = rows.next().ok_or("missing payload fixture row")?;
        let (id, hex) = row.split_once('\t').ok_or("invalid payload fixture row")?;
        if id != expected_id || hex.len() % 2 != 0 {
            return Err("unexpected payload fixture row".into());
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16))
            .collect::<Result<Vec<_>, _>>()?;
        let (root, consumed) = nbt::read_named(&bytes, nbt::Limits::default())?;
        if consumed != bytes.len() || root.name != "root" {
            return Err("fixture is not a complete named NBT root".into());
        }
        result.push(bytes);
    }
    if rows.next().is_some() {
        return Err("unexpected extra payload fixture row".into());
    }
    Ok((result.remove(0), result.remove(0)))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (neighbor, replacement) = payloads()?;
    let limits = RegionLimits::default();
    let empty = vec![0; 8192];
    let source = region_edit::replace_local(&empty, 1, 0, &neighbor, 0x1234_5678, limits)?;
    let updated = region_edit::replace_local(&source, 0, 0, &replacement, 0x8765_4321, limits)?;
    // Keep an explicit coordinate assertion in the fixture driver so accidental
    // changes to the local slots are caught before the native oracle runs.
    if region_coord(1) != 0 {
        return Err("unexpected synthetic region coordinate".into());
    }
    io::stdout().write_all(&updated)?;
    Ok(())
}
