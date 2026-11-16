//! Experimental metadata-only in-memory region composition.
//! No game integration; metadata changes limited to logs and wool. Block IDs,
//! light and height are preserved exactly. Rejects nonempty entity lists.
use beta_core::{
    chunk::{BLOCKS_LEN, ChunkData, NIBBLES_LEN},
    chunk_edit,
    nbt::{self, Tag, TagType},
    region::{self, RegionFile, RegionLimits},
    region_edit,
};
use std::{error::Error, fmt};
#[derive(Debug)]
pub struct MetadataSaveError(pub String);
impl fmt::Display for MetadataSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl Error for MetadataSaveError {}
fn invalid(reason: &str) -> MetadataSaveError {
    MetadataSaveError(reason.to_owned())
}
fn one<'a>(fields: &'a [(String, Tag)], name: &str) -> Result<&'a Tag, MetadataSaveError> {
    let mut values = fields.iter().filter(|(key, _)| key == name);
    let value = &values.next().ok_or_else(|| invalid("missing field"))?.1;
    if values.next().is_some() {
        return Err(invalid("duplicate field"));
    }
    Ok(value)
}
fn array<'a>(
    fields: &'a [(String, Tag)],
    name: &str,
    len: usize,
) -> Result<&'a [i8], MetadataSaveError> {
    match one(fields, name)? {
        Tag::ByteArray(v) if v.len() == len => Ok(v),
        _ => Err(invalid("invalid array")),
    }
}
fn empty(fields: &[(String, Tag)], name: &str) -> Result<(), MetadataSaveError> {
    match one(fields, name)? {
        Tag::List {
            element_type: TagType::Compound,
            values,
        } if values.is_empty() => Ok(()),
        _ => Err(invalid("entities not empty compound list")),
    }
}
pub fn compose(
    source_region: &[u8],
    coords: (i32, i32),
    source_nbt: &[u8],
    old: &ChunkData,
    new: &ChunkData,
    timestamp: u32,
) -> Result<Vec<u8>, MetadataSaveError> {
    let err = |e: Box<dyn Error>| MetadataSaveError(e.to_string());
    let limits = RegionLimits::default();
    let original = RegionFile::open(source_region, limits).map_err(|e| err(Box::new(e)))?;
    let target = (region::local_coord(coords.0), region::local_coord(coords.1));
    let record = original
        .read_local(target.0, target.1)
        .map_err(|e| err(Box::new(e)))?
        .ok_or_else(|| invalid("missing slot"))?;
    if record.nbt != source_nbt {
        return Err(invalid("stale NBT"));
    }
    let (root, used) =
        nbt::read_named(source_nbt, nbt::Limits::default()).map_err(|e| err(Box::new(e)))?;
    if used != source_nbt.len() {
        return Err(invalid("trailing bytes"));
    }
    let Tag::Compound(root_fields) = &root.value else {
        return Err(invalid("invalid root"));
    };
    let Tag::Compound(fields) = one(root_fields, "Level")? else {
        return Err(invalid("invalid level"));
    };
    if !matches!(one(fields,"xPos")?,Tag::Int(x) if *x==coords.0)
        || !matches!(one(fields,"zPos")?,Tag::Int(z) if *z==coords.1)
    {
        return Err(invalid("wrong coordinates"));
    }
    empty(fields, "Entities")?;
    empty(fields, "TileEntities")?;
    let (blocks, data, block_light, sky_light) = old.raw_arrays();
    let (new_blocks, new_data, new_block_light, new_sky_light) = new.raw_arrays();
    for (name, expected, len) in [
        ("Blocks", blocks, BLOCKS_LEN),
        ("Data", data, NIBBLES_LEN),
        ("BlockLight", block_light, NIBBLES_LEN),
        ("SkyLight", sky_light, NIBBLES_LEN),
    ] {
        if !array(fields, name, len)?
            .iter()
            .zip(expected)
            .all(|(a, b)| *a as u8 == *b)
        {
            return Err(invalid("stale chunk arrays"));
        }
    }
    array(fields, "HeightMap", 256)?;
    if blocks != new_blocks || block_light != new_block_light || sky_light != new_sky_light {
        return Err(invalid("unsupported block or light changes"));
    }
    let mut changed = false;
    for (index, id) in blocks.iter().enumerate() {
        let shift = (index & 1) * 4;
        let a = (data[index >> 1] >> shift) & 15;
        let b = (new_data[index >> 1] >> shift) & 15;
        if a != b {
            changed = true;
            if !(*id == 35 || (*id == 17 && a <= 3 && b <= 3)) {
                return Err(invalid("unsupported metadata change"));
            }
        }
    }
    if !changed {
        return Err(invalid("no metadata changes"));
    }
    let updated = chunk_edit::with_chunk_data(&root, new).map_err(|e| err(Box::new(e)))?;
    let payload =
        nbt::write_named(&updated, nbt::Limits::default()).map_err(|e| err(Box::new(e)))?;
    let result = region_edit::replace_local(
        source_region,
        target.0,
        target.1,
        &payload,
        timestamp,
        limits,
    )
    .map_err(|e| err(Box::new(e)))?;
    let after = RegionFile::open(&result, limits).map_err(|e| err(Box::new(e)))?;
    for z in 0..32 {
        for x in 0..32 {
            let before = original.read_local(x, z).map_err(|e| err(Box::new(e)))?;
            let now = after.read_local(x, z).map_err(|e| err(Box::new(e)))?;
            if (x, z) == target {
                if now.is_none_or(|v| v.nbt != payload || v.timestamp != timestamp) {
                    return Err(invalid("target mismatch"));
                }
            } else if before != now {
                return Err(invalid("neighbor changed"));
            }
        }
    }
    Ok(result)
}
