//! In-memory, append-only McRegion updates. This does not write files or NBT.
//!
//! The caller owns persistence, crash safety and validation of chunk payloads.
//! Old sectors are retained so unrelated records are copied byte for byte.

use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};

use crate::region::{RegionError, RegionFile, RegionLimits};

const SECTOR: usize = 4096;

/// Returns a new region containing the given uncompressed chunk payload.
/// Only the target location and timestamp header entries are changed.
/// The old sector remains allocated in the returned bytes but becomes unused.
pub fn replace_local(
    source: &[u8],
    x: u8,
    z: u8,
    nbt: &[u8],
    timestamp: u32,
    limits: RegionLimits,
) -> Result<Vec<u8>, RegionError> {
    RegionFile::open(source, limits)?;
    if x >= 32 || z >= 32 {
        return Err(RegionError::InvalidLocation);
    }
    if nbt.len() > limits.max_decompressed_bytes {
        return Err(RegionError::LimitExceeded);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(nbt)
        .map_err(|_| RegionError::LimitExceeded)?;
    let compressed = encoder.finish().map_err(|_| RegionError::LimitExceeded)?;
    if compressed.len() > limits.max_compressed_bytes {
        return Err(RegionError::LimitExceeded);
    }
    let record_size = compressed
        .len()
        .checked_add(5)
        .ok_or(RegionError::LimitExceeded)?;
    let sectors = record_size.div_ceil(SECTOR);
    let offset = source.len() / SECTOR;
    if sectors > 255 || offset > 0x00ff_ffff {
        return Err(RegionError::LimitExceeded);
    }
    let out_len = source
        .len()
        .checked_add(sectors * SECTOR)
        .ok_or(RegionError::LimitExceeded)?;
    if out_len > limits.max_input_bytes {
        return Err(RegionError::LimitExceeded);
    }
    let mut output = source.to_vec();
    output.resize(out_len, 0);
    let slot = usize::from(x) + usize::from(z) * 32;
    let location = ((offset as u32) << 8) | sectors as u32;
    output[slot * 4..slot * 4 + 4].copy_from_slice(&location.to_be_bytes());
    let stamp = SECTOR + slot * 4;
    output[stamp..stamp + 4].copy_from_slice(&timestamp.to_be_bytes());
    let start = source.len();
    output[start..start + 4].copy_from_slice(&((compressed.len() + 1) as u32).to_be_bytes());
    output[start + 4] = 2;
    output[start + 5..start + 5 + compressed.len()].copy_from_slice(&compressed);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_keeps_other_chunk_and_input_unchanged() {
        let limits = RegionLimits::default();
        let empty = vec![0; SECTOR * 2];
        let first = replace_local(&empty, 31, 0, b"first", 123, limits).unwrap();
        let before = first.clone();
        let second = replace_local(&first, 0, 31, b"second", 456, limits).unwrap();
        let third = replace_local(&second, 31, 0, b"updated", 789, limits).unwrap();
        assert_eq!(first, before);
        let loaded = RegionFile::open(&third, limits).unwrap();
        let a = loaded.read_local(31, 0).unwrap().unwrap();
        let b = loaded.read_local(0, 31).unwrap().unwrap();
        assert_eq!(
            (a.nbt.as_slice(), a.timestamp, a.compression),
            (b"updated".as_slice(), 789, 2)
        );
        assert_eq!((b.nbt.as_slice(), b.timestamp), (b"second".as_slice(), 456));
        assert!(loaded.read_local(1, 0).unwrap().is_none());
        assert_eq!(&third[SECTOR * 2..second.len()], &second[SECTOR * 2..]);
    }

    #[test]
    fn invalid_inputs_and_limits_reject_without_mutation() {
        let source = vec![0; SECTOR * 2];
        let limits = RegionLimits::default();
        assert_eq!(
            replace_local(&source[..1], 0, 0, b"x", 0, limits),
            Err(RegionError::InvalidHeader)
        );
        assert_eq!(
            replace_local(&source, 32, 0, b"x", 0, limits),
            Err(RegionError::InvalidLocation)
        );
        let tiny = RegionLimits {
            max_decompressed_bytes: 1,
            ..limits
        };
        assert_eq!(
            replace_local(&source, 0, 0, b"xx", 0, tiny),
            Err(RegionError::LimitExceeded)
        );
        let tiny = RegionLimits {
            max_input_bytes: source.len(),
            ..limits
        };
        assert_eq!(
            replace_local(&source, 0, 0, b"x", 0, tiny),
            Err(RegionError::LimitExceeded)
        );
        assert_eq!(source, vec![0; SECTOR * 2]);
    }

    #[test]
    fn malformed_existing_region_and_compressed_limit_are_rejected() {
        let limits = RegionLimits::default();
        let source = vec![0; SECTOR * 2];
        let first = replace_local(&source, 0, 0, b"valid", 0, limits).unwrap();
        let mut overlapping = first.clone();
        overlapping[4..8].copy_from_slice(&first[..4]);
        assert_eq!(
            replace_local(&overlapping, 2, 0, b"new", 0, limits),
            Err(RegionError::OverlappingSectors)
        );
        let mut broken = first.clone();
        broken[SECTOR * 2..SECTOR * 2 + 4].copy_from_slice(&0_u32.to_be_bytes());
        assert_eq!(
            replace_local(&broken, 1, 0, b"new", 0, limits),
            Err(RegionError::InvalidLength)
        );
        let tiny = RegionLimits {
            max_compressed_bytes: 1,
            ..limits
        };
        assert_eq!(
            replace_local(&source, 0, 0, b"new", 0, tiny),
            Err(RegionError::LimitExceeded)
        );
        let empty = replace_local(&source, 0, 0, b"", 3, limits).unwrap();
        assert_eq!(
            RegionFile::open(&empty, limits)
                .unwrap()
                .read_local(0, 0)
                .unwrap()
                .unwrap()
                .nbt,
            b""
        );
    }
}
