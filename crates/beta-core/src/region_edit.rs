//! In-memory, append-only McRegion updates. This does not write files or NBT.
//!
//! The caller owns persistence, crash safety and validation of chunk payloads.
//! Old sectors are retained so unrelated records are copied byte for byte.

use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};

use crate::region::{RegionError, RegionFile, RegionLimits};

const SECTOR: usize = 4096;

/// McRegion sector size used by the native `qj` allocator.
pub const REGION_SECTOR_BYTES: usize = SECTOR;

/// How the native `qj.a(int, int, byte[], int)` allocator placed a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeAllocation {
    /// The previous slot already had exactly the needed sector count, so the
    /// record was rewritten in place at its old offset.
    Rewrite,
    /// The old sectors were freed and the record reused the first free run of
    /// sectors that was large enough.
    Reuse,
    /// No free run was large enough; the file grew by the needed sectors.
    Grow,
}

/// Result of [`replace_native`]: the new region bytes plus the native
/// allocation facts a caller needs for the `SizeOnDisk` policy. Offsets and
/// timestamps are reported for audit but are not part of canonical payload
/// comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRegionWrite {
    pub bytes: Vec<u8>,
    pub allocation: NativeAllocation,
    pub offset_sectors: u32,
    pub sector_count: u32,
    pub previous_offset_sectors: u32,
    pub previous_sector_count: u32,
    /// Bytes the region file grew by (`qj.g`): non-zero only for `Grow`.
    pub allocation_delta_bytes: u64,
    pub timestamp: u32,
}

/// Native sector-count formula from `qj.a`: `(compressed_len + 5) / 4096 + 1`
/// with integer division. Returns `None` when the result is 256 or more,
/// where native code silently refuses the write; callers here get an error
/// instead of a silent no-op.
#[must_use]
pub fn native_sector_count(compressed_len: usize) -> Option<usize> {
    let sectors = compressed_len.checked_add(5)? / SECTOR + 1;
    (sectors < 256).then_some(sectors)
}

/// Native timestamp truncation from `qj.a`: `(int)(currentTimeMillis / 1000)`.
#[must_use]
pub fn native_timestamp(now_ms: i64) -> u32 {
    (now_ms / 1000) as u32
}

fn compress_zlib(nbt: &[u8], limits: RegionLimits) -> Result<Vec<u8>, RegionError> {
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
    Ok(compressed)
}

/// Replace one local slot following the native `qj` allocation policy
/// exactly, on an in-memory copy of `source`:
///
/// * the needed sector count is [`native_sector_count`] of the zlib payload
///   (Rust flate2 bytes, so sector counts can differ from Java only when a
///   compressed length falls exactly on a sector boundary);
/// * if the slot already occupies that many sectors, the record is rewritten
///   in place (Rewrite);
/// * otherwise the old sectors are freed, the first free run of at least the
///   needed size is reused (Reuse), or the file grows by zero-filled sectors
///   at the end (Grow) and `allocation_delta_bytes` reports the growth;
/// * the slot timestamp is always set to the caller-supplied `timestamp`
///   (see [`native_timestamp`]), matching native `currentTimeMillis()/1000`.
///
/// Freed sector bytes are retained in the output, as native code leaves them.
/// Unlike native code, malformed sources and over-limit records are errors
/// and no output is produced.
pub fn replace_native(
    source: &[u8],
    x: u8,
    z: u8,
    nbt: &[u8],
    timestamp: u32,
    limits: RegionLimits,
) -> Result<NativeRegionWrite, RegionError> {
    RegionFile::open(source, limits)?;
    if x >= 32 || z >= 32 {
        return Err(RegionError::InvalidLocation);
    }
    let compressed = compress_zlib(nbt, limits)?;
    let needed = native_sector_count(compressed.len()).ok_or(RegionError::LimitExceeded)?;
    let file_sectors = source.len() / SECTOR;

    // Sector-used table exactly as the qj constructor builds it: every sector
    // starts free, the two header sectors are marked used, and each occupied
    // slot whose recorded range fits in the file marks its sectors used.
    let mut used = vec![true; file_sectors];
    used[0] = false;
    used[1] = false;
    let mut locations = [0u32; 1024];
    for (slot, location) in locations.iter_mut().enumerate() {
        let at = slot * 4;
        let packed = u32::from_be_bytes(source[at..at + 4].try_into().expect("four bytes"));
        *location = packed;
        if packed == 0 {
            continue;
        }
        let offset = (packed >> 8) as usize;
        let count = (packed & 0xff) as usize;
        if offset
            .checked_add(count)
            .is_some_and(|end| end <= file_sectors)
        {
            for sector in &mut used[offset..offset + count] {
                *sector = false;
            }
        }
    }

    let slot = usize::from(x) + usize::from(z) * 32;
    let previous = locations[slot];
    let previous_offset = (previous >> 8) as usize;
    let previous_count = (previous & 0xff) as usize;

    let write_record = |output: &mut [u8], offset: usize| {
        let start = offset * SECTOR;
        output[start..start + 4].copy_from_slice(&((compressed.len() + 1) as u32).to_be_bytes());
        output[start + 4] = 2;
        output[start + 5..start + 5 + compressed.len()].copy_from_slice(&compressed);
    };

    let (mut output, allocation, offset, allocation_delta_bytes): (
        Vec<u8>,
        NativeAllocation,
        usize,
        u64,
    );
    if previous_offset != 0 && previous_count == needed {
        output = source.to_vec();
        write_record(&mut output, previous_offset);
        allocation = NativeAllocation::Rewrite;
        offset = previous_offset;
        allocation_delta_bytes = 0;
    } else {
        // Free the slot's previous sectors before searching, as native code does.
        for sector in used.iter_mut().skip(previous_offset).take(previous_count) {
            *sector = true;
        }
        let mut run_start: Option<usize> = None;
        let mut run_len = 0usize;
        let mut found: Option<usize> = None;
        for (index, &is_free) in used.iter().enumerate() {
            if is_free {
                if run_start.is_none() {
                    run_start = Some(index);
                }
                run_len += 1;
                if run_len >= needed {
                    found = run_start;
                    break;
                }
            } else {
                run_start = None;
                run_len = 0;
            }
        }
        match found {
            Some(reuse_offset) => {
                output = source.to_vec();
                offset = reuse_offset;
                allocation = NativeAllocation::Reuse;
                allocation_delta_bytes = 0;
            }
            None => {
                offset = file_sectors;
                let grown_len = source
                    .len()
                    .checked_add(needed * SECTOR)
                    .ok_or(RegionError::LimitExceeded)?;
                if grown_len > limits.max_input_bytes {
                    return Err(RegionError::LimitExceeded);
                }
                output = source.to_vec();
                output.resize(grown_len, 0);
                allocation = NativeAllocation::Grow;
                allocation_delta_bytes = (needed * SECTOR) as u64;
            }
        }
        write_record(&mut output, offset);
    }

    let location = ((offset as u32) << 8) | needed as u32;
    output[slot * 4..slot * 4 + 4].copy_from_slice(&location.to_be_bytes());
    let stamp = SECTOR + slot * 4;
    output[stamp..stamp + 4].copy_from_slice(&timestamp.to_be_bytes());

    // The composed file must pass the same strict reader as every other path.
    RegionFile::open(&output, limits)?;
    Ok(NativeRegionWrite {
        bytes: output,
        allocation,
        offset_sectors: offset as u32,
        sector_count: needed as u32,
        previous_offset_sectors: previous_offset as u32,
        previous_sector_count: previous_count as u32,
        allocation_delta_bytes,
        timestamp,
    })
}

/// Result of one native region slot write inside a [`NativeRegionTransaction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeRegionSlotWrite {
    pub allocation: NativeAllocation,
    pub offset_sectors: u32,
    pub sector_count: u32,
    pub previous_offset_sectors: u32,
    pub previous_sector_count: u32,
    /// Bytes this region file grew by for this write, including the 8192-byte
    /// header when the file was created by this write (`qj.g`).
    pub allocation_delta_bytes: u64,
    pub timestamp: u32,
}

/// In-memory region file whose free-sector state persists across writes, like
/// one cached native `qj` object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRegionState {
    bytes: Vec<u8>,
    pending_header_delta: u64,
}

impl NativeRegionState {
    /// Wrap an existing region file image after validating it.
    pub fn from_existing(bytes: Vec<u8>, limits: RegionLimits) -> Result<Self, RegionError> {
        RegionFile::open(&bytes, limits)?;
        Ok(Self {
            bytes,
            pending_header_delta: 0,
        })
    }

    /// The state native `qj` starts with for a missing file: an 8192-byte zero
    /// header whose size is charged to the next write's allocation delta.
    #[must_use]
    pub fn create_missing() -> Self {
        Self {
            bytes: vec![0; SECTOR * 2],
            pending_header_delta: (SECTOR * 2) as u64,
        }
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Header bytes still waiting to be charged to the next write.
    #[must_use]
    pub fn pending_header_delta(&self) -> u64 {
        self.pending_header_delta
    }

    /// Write one local slot with native `qj.a(int, int, byte[], int)` policy.
    pub fn write(
        &mut self,
        x: u8,
        z: u8,
        nbt: &[u8],
        timestamp: u32,
        limits: RegionLimits,
    ) -> Result<NativeRegionSlotWrite, RegionError> {
        let written = replace_native(&self.bytes, x, z, nbt, timestamp, limits)?;
        let allocation_delta_bytes =
            written.allocation_delta_bytes + std::mem::take(&mut self.pending_header_delta);
        self.bytes = written.bytes;
        Ok(NativeRegionSlotWrite {
            allocation: written.allocation,
            offset_sectors: written.offset_sectors,
            sector_count: written.sector_count,
            previous_offset_sectors: written.previous_offset_sectors,
            previous_sector_count: written.previous_sector_count,
            allocation_delta_bytes,
            timestamp: written.timestamp,
        })
    }
}

/// Multi-slot, multi-region in-memory native save transaction.
///
/// Chunks are written in the caller's order (the native quit loop uses local
/// slot order) and each region file keeps its allocation state, so a later
/// write can reuse sectors freed by an earlier one. A region that is absent
/// from the transaction is created on its first write with the native 8192-byte
/// header charged to that write's delta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeRegionTransaction {
    regions: std::collections::BTreeMap<(i32, i32), NativeRegionState>,
}

impl NativeRegionTransaction {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(
        &mut self,
        rx: i32,
        rz: i32,
        state: NativeRegionState,
    ) -> Option<NativeRegionState> {
        self.regions.insert((rx, rz), state)
    }

    pub fn remove(&mut self, rx: i32, rz: i32) -> Option<NativeRegionState> {
        self.regions.remove(&(rx, rz))
    }

    #[must_use]
    pub fn get(&self, rx: i32, rz: i32) -> Option<&NativeRegionState> {
        self.regions.get(&(rx, rz))
    }

    pub fn get_mut(&mut self, rx: i32, rz: i32) -> Option<&mut NativeRegionState> {
        self.regions.get_mut(&(rx, rz))
    }

    pub fn region_keys(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.regions.keys().copied()
    }

    /// Write one chunk into its region, creating the region file if it is
    /// absent (native `rj.d`). `cx`/`cz` are chunk coordinates.
    pub fn save_chunk(
        &mut self,
        cx: i32,
        cz: i32,
        nbt: &[u8],
        timestamp: u32,
        limits: RegionLimits,
    ) -> Result<NativeRegionSlotWrite, RegionError> {
        let state = self
            .regions
            .entry((cx >> 5, cz >> 5))
            .or_insert_with(NativeRegionState::create_missing);
        state.write((cx & 31) as u8, (cz & 31) as u8, nbt, timestamp, limits)
    }
}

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
    let compressed = compress_zlib(nbt, limits)?;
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

    fn incompressible(len: usize, seed: u32) -> Vec<u8> {
        let mut state = seed | 1;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn native_sector_count_and_timestamp_match_qj_arithmetic() {
        assert_eq!(native_sector_count(0), Some(1));
        assert_eq!(native_sector_count(4090), Some(1));
        // (4091 + 5) / 4096 + 1 == 2: native over-allocates at the boundary.
        assert_eq!(native_sector_count(4091), Some(2));
        assert_eq!(native_sector_count(8186), Some(2));
        assert_eq!(native_sector_count(8187), Some(3));
        assert_eq!(native_sector_count(255 * SECTOR - 6), Some(255));
        assert_eq!(native_sector_count(255 * SECTOR - 5), None);
        assert_eq!(native_timestamp(1_794_161_159_999), 1_794_161_159);
        assert_eq!(native_timestamp(0), 0);
    }

    #[test]
    fn native_replace_grows_then_rewrites_in_place() {
        let limits = RegionLimits::default();
        let empty = vec![0; SECTOR * 2];
        let first = replace_native(&empty, 0, 0, b"small", 10, limits).unwrap();
        assert_eq!(first.allocation, NativeAllocation::Grow);
        assert_eq!(first.offset_sectors, 2);
        assert_eq!(first.sector_count, 1);
        assert_eq!(first.previous_offset_sectors, 0);
        assert_eq!(first.allocation_delta_bytes, SECTOR as u64);
        assert_eq!(first.bytes.len(), SECTOR * 3);

        let second = replace_native(&first.bytes, 0, 0, b"small-two", 11, limits).unwrap();
        assert_eq!(second.allocation, NativeAllocation::Rewrite);
        assert_eq!(second.offset_sectors, 2);
        assert_eq!(second.allocation_delta_bytes, 0);
        assert_eq!(second.bytes.len(), first.bytes.len());
        let record = RegionFile::open(&second.bytes, limits)
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        assert_eq!(
            (record.nbt.as_slice(), record.timestamp),
            (b"small-two".as_slice(), 11)
        );
    }

    #[test]
    fn native_replace_reuses_first_free_run_and_reports_growth() {
        let limits = RegionLimits::default();
        let empty = vec![0; SECTOR * 2];
        let a = replace_native(&empty, 0, 0, b"a", 1, limits).unwrap().bytes;
        let b = replace_native(&a, 1, 0, b"b", 2, limits).unwrap().bytes;
        let c = replace_native(&b, 2, 0, b"c", 3, limits).unwrap();
        assert_eq!(c.offset_sectors, 4);
        // Growing slot 1 to two sectors frees sector 3 but no run of two is
        // free yet, so the file grows at sector 5.
        let big_b = incompressible(6000, 7);
        let d = replace_native(&c.bytes, 1, 0, &big_b, 4, limits).unwrap();
        assert_eq!(d.allocation, NativeAllocation::Grow);
        assert_eq!(d.offset_sectors, 5);
        assert_eq!(d.sector_count, 2);
        assert_eq!(d.allocation_delta_bytes, (SECTOR * 2) as u64);
        // Growing slot 2 to two sectors now frees sector 4, completing the
        // free run 3..5, so native code reuses offset 3 with no file growth.
        let big_c = incompressible(6000, 9);
        let e = replace_native(&d.bytes, 2, 0, &big_c, 5, limits).unwrap();
        assert_eq!(e.allocation, NativeAllocation::Reuse);
        assert_eq!(e.offset_sectors, 3);
        assert_eq!(e.previous_offset_sectors, 4);
        assert_eq!(e.allocation_delta_bytes, 0);
        assert_eq!(e.bytes.len(), d.bytes.len());
        let region = RegionFile::open(&e.bytes, limits).unwrap();
        assert_eq!(region.read_local(0, 0).unwrap().unwrap().nbt, b"a");
        assert_eq!(region.read_local(1, 0).unwrap().unwrap().nbt, big_b);
        assert_eq!(region.read_local(2, 0).unwrap().unwrap().nbt, big_c);
    }

    #[test]
    fn native_replace_rejects_invalid_inputs_without_mutating_source() {
        let limits = RegionLimits::default();
        let source = vec![0; SECTOR * 2];
        let before = source.clone();
        assert_eq!(
            replace_native(&source, 32, 0, b"x", 0, limits).unwrap_err(),
            RegionError::InvalidLocation
        );
        assert_eq!(
            replace_native(&source[..10], 0, 0, b"x", 0, limits).unwrap_err(),
            RegionError::InvalidHeader
        );
        let tiny = RegionLimits {
            max_compressed_bytes: 1,
            ..limits
        };
        assert_eq!(
            replace_native(&source, 0, 0, b"new", 0, tiny).unwrap_err(),
            RegionError::LimitExceeded
        );
        assert_eq!(source, before);
    }
}
