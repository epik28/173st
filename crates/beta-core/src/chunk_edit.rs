//! In-memory replacement of the four modeled raw arrays in a chunk NBT root.
//!
//! This module does not write chunk or region files. It updates only
//! `Level.Blocks`, `Level.Data`, `Level.BlockLight`, and `Level.SkyLight`, and
//! rejects ambiguous or malformed paths before returning a copied tree.
//! `HeightMap` and block entities are retained unchanged even when `Blocks`
//! changes. The returned tree is therefore not ready to persist as a world
//! chunk until those derived data and objects have been updated consistently.

use crate::{
    chunk::{BLOCKS_LEN, ChunkData, NIBBLES_LEN},
    nbt::{NamedTag, Tag},
};
use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkEditError {
    InvalidRoot,
    DuplicateRootField(&'static str),
    InvalidLevel,
    DuplicateLevelField(&'static str),
    MissingLevelField(&'static str),
    InvalidArrayType(&'static str),
    InvalidArrayLength {
        field: &'static str,
        actual: usize,
        expected: usize,
    },
}

impl fmt::Display for ChunkEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot => f.write_str("chunk root must be an NBT compound"),
            Self::DuplicateRootField(name) => write!(f, "duplicate root field {name}"),
            Self::InvalidLevel => f.write_str("chunk root Level must be an NBT compound"),
            Self::DuplicateLevelField(name) => write!(f, "duplicate Level field {name}"),
            Self::MissingLevelField(name) => write!(f, "missing Level field {name}"),
            Self::InvalidArrayType(name) => write!(f, "Level.{name} must be a byte array"),
            Self::InvalidArrayLength {
                field,
                actual,
                expected,
            } => write!(f, "Level.{field} has {actual} bytes; expected {expected}"),
        }
    }
}

impl Error for ChunkEditError {}

/// Return a copied chunk NBT root with its four raw `ChunkData` arrays applied.
///
/// The root name and all tags outside those arrays are copied unchanged. Every
/// target field must occur exactly once with the correct NBT type and length;
/// this avoids silently repairing or discarding malformed chunk data. The
/// borrowed input is never modified and no filesystem access occurs.
///
/// # Persistence limitation
///
/// This function does not recompute `HeightMap` or reconcile block entities
/// with changed block IDs. Its output must not be treated as a world-save-ready
/// chunk until those derived data and objects have been updated.
pub fn with_chunk_data(root: &NamedTag, chunk: &ChunkData) -> Result<NamedTag, ChunkEditError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(ChunkEditError::InvalidRoot);
    };
    let level_index =
        unique_index(root_fields, "Level", true)?.ok_or(ChunkEditError::InvalidLevel)?;
    let Tag::Compound(level_fields) = &root_fields[level_index].1 else {
        return Err(ChunkEditError::InvalidLevel);
    };

    let mut target_indices = [0; 4];
    let names = ["Blocks", "Data", "BlockLight", "SkyLight"];
    let expected_lengths = [BLOCKS_LEN, NIBBLES_LEN, NIBBLES_LEN, NIBBLES_LEN];
    for (i, (name, expected)) in names.into_iter().zip(expected_lengths).enumerate() {
        let index = unique_index(level_fields, name, false)?
            .ok_or(ChunkEditError::MissingLevelField(name))?;
        let Tag::ByteArray(bytes) = &level_fields[index].1 else {
            return Err(ChunkEditError::InvalidArrayType(name));
        };
        if bytes.len() != expected {
            return Err(ChunkEditError::InvalidArrayLength {
                field: name,
                actual: bytes.len(),
                expected,
            });
        }
        target_indices[i] = index;
    }

    let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
    let replacements = [blocks, data, block_light, sky_light];
    let mut updated_level = level_fields.to_vec();
    for ((index, raw), name) in target_indices.into_iter().zip(replacements).zip(names) {
        updated_level[index].1 = Tag::ByteArray(raw.iter().map(|byte| *byte as i8).collect());
        debug_assert_eq!(name, updated_level[index].0);
    }

    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[level_index].1 = Tag::Compound(updated_level);
    Ok(updated_root)
}

/// Return a copied chunk NBT root with its `Level.HeightMap` byte array
/// replaced. The field must occur exactly once as a 256-byte byte array;
/// all other tags are copied unchanged and the input is never modified.
pub fn with_height_map(root: &NamedTag, height_map: [u8; 256]) -> Result<NamedTag, ChunkEditError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(ChunkEditError::InvalidRoot);
    };
    let level_index =
        unique_index(root_fields, "Level", true)?.ok_or(ChunkEditError::InvalidLevel)?;
    let Tag::Compound(level_fields) = &root_fields[level_index].1 else {
        return Err(ChunkEditError::InvalidLevel);
    };
    let height_index = unique_index(level_fields, "HeightMap", false)?
        .ok_or(ChunkEditError::MissingLevelField("HeightMap"))?;
    let Tag::ByteArray(bytes) = &level_fields[height_index].1 else {
        return Err(ChunkEditError::InvalidArrayType("HeightMap"));
    };
    if bytes.len() != 256 {
        return Err(ChunkEditError::InvalidArrayLength {
            field: "HeightMap",
            actual: bytes.len(),
            expected: 256,
        });
    }

    let mut updated_level = level_fields.to_vec();
    updated_level[height_index].1 =
        Tag::ByteArray(height_map.iter().map(|byte| *byte as i8).collect());
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[level_index].1 = Tag::Compound(updated_level);
    Ok(updated_root)
}

/// Return a copied chunk root with the four raw arrays of [`with_chunk_data`]
/// and a validated `HeightMap` replacement applied atomically: either both
/// edits are present in the returned tree or an error is returned and the
/// borrowed input is unchanged.
pub fn with_chunk_data_and_height_map(
    root: &NamedTag,
    chunk: &ChunkData,
    height_map: [u8; 256],
) -> Result<NamedTag, ChunkEditError> {
    let updated = with_chunk_data(root, chunk)?;
    with_height_map(&updated, height_map)
}

fn unique_index(
    fields: &[(String, Tag)],
    name: &'static str,
    root: bool,
) -> Result<Option<usize>, ChunkEditError> {
    let mut found = None;
    for (index, (key, _)) in fields.iter().enumerate() {
        if key == name && found.replace(index).is_some() {
            return Err(if root {
                ChunkEditError::DuplicateRootField(name)
            } else {
                ChunkEditError::DuplicateLevelField(name)
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::{self, TagType};

    fn byte_array(len: usize, value: i8) -> Tag {
        Tag::ByteArray(vec![value; len])
    }

    fn valid_root() -> NamedTag {
        NamedTag {
            name: "chunk".into(),
            value: Tag::Compound(vec![
                (
                    "Level".into(),
                    Tag::Compound(vec![
                        ("xPos".into(), Tag::Int(-4)),
                        ("zPos".into(), Tag::Int(7)),
                        ("Blocks".into(), byte_array(BLOCKS_LEN, 1)),
                        ("Data".into(), byte_array(NIBBLES_LEN, 2)),
                        ("BlockLight".into(), byte_array(NIBBLES_LEN, 3)),
                        ("SkyLight".into(), byte_array(NIBBLES_LEN, 4)),
                        (
                            "HeightMap".into(),
                            Tag::ByteArray((0..256).map(|value| value as i8).collect()),
                        ),
                        (
                            "FutureList".into(),
                            Tag::List {
                                element_type: TagType::Long,
                                values: vec![Tag::Long(i64::MIN), Tag::Long(42)],
                            },
                        ),
                    ]),
                ),
                ("FutureRoot".into(), Tag::String("retained".into())),
            ]),
        }
    }

    fn chunk_with_pattern() -> ChunkData {
        ChunkData::from_raw(
            (0..BLOCKS_LEN).map(|value| value as u8).collect(),
            (0..NIBBLES_LEN)
                .map(|value| (value as u8).wrapping_mul(3))
                .collect(),
            (0..NIBBLES_LEN)
                .map(|value| (value as u8).wrapping_mul(5))
                .collect(),
            (0..NIBBLES_LEN)
                .map(|value| (value as u8).wrapping_mul(7))
                .collect(),
        )
        .unwrap()
    }

    fn named_field<'a>(fields: &'a [(String, Tag)], name: &str) -> &'a Tag {
        &fields.iter().find(|(key, _)| key == name).unwrap().1
    }

    #[test]
    fn replacement_preserves_other_fields_and_round_trips_through_nbt() {
        let root = valid_root();
        let original = root.clone();
        // A source snapshot is provenance only: it must not replace the
        // existing NBT HeightMap during block-array serialization.
        let chunk = chunk_with_pattern().with_source_height_map([42; 256]);
        let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
        let expected_arrays = [blocks, data, block_light, sky_light]
            .map(|array| array.iter().map(|byte| *byte as i8).collect::<Vec<_>>());

        let updated = with_chunk_data(&root, &chunk).unwrap();

        assert_eq!(root, original);
        assert_eq!(updated.name, "chunk");
        let bytes = nbt::write_named(&updated, nbt::Limits::default()).unwrap();
        let (decoded, consumed) = nbt::read_named(&bytes, nbt::Limits::default()).unwrap();
        assert_eq!(consumed, bytes.len());
        let Tag::Compound(root_fields) = decoded.value else {
            panic!("root compound")
        };
        assert_eq!(
            named_field(&root_fields, "FutureRoot"),
            &Tag::String("retained".into())
        );
        let Tag::Compound(level_fields) = named_field(&root_fields, "Level") else {
            panic!("Level compound")
        };
        assert_eq!(named_field(level_fields, "xPos"), &Tag::Int(-4));
        assert_eq!(named_field(level_fields, "zPos"), &Tag::Int(7));
        assert_eq!(
            named_field(level_fields, "HeightMap"),
            &Tag::ByteArray((0..256).map(|value| value as i8).collect())
        );
        assert_eq!(
            named_field(level_fields, "FutureList"),
            &Tag::List {
                element_type: TagType::Long,
                values: vec![Tag::Long(i64::MIN), Tag::Long(42)],
            }
        );
        for (name, expected) in ["Blocks", "Data", "BlockLight", "SkyLight"]
            .into_iter()
            .zip(expected_arrays)
        {
            assert_eq!(named_field(level_fields, name), &Tag::ByteArray(expected));
        }
    }

    #[test]
    fn malformed_or_ambiguous_paths_are_rejected() {
        let chunk = ChunkData::new();
        for root in [
            NamedTag {
                name: "".into(),
                value: Tag::String("wrong root".into()),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![
                    ("Level".into(), Tag::Compound(vec![])),
                    ("Level".into(), Tag::Compound(vec![])),
                ]),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![("Level".into(), Tag::String("wrong Level".into()))]),
            },
        ] {
            assert!(with_chunk_data(&root, &chunk).is_err());
        }

        let mut duplicate = valid_root();
        let Tag::Compound(root_fields) = &mut duplicate.value else {
            unreachable!()
        };
        let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
            unreachable!()
        };
        level_fields.push(("Blocks".into(), byte_array(BLOCKS_LEN, 0)));
        assert_eq!(
            with_chunk_data(&duplicate, &chunk),
            Err(ChunkEditError::DuplicateLevelField("Blocks"))
        );
    }

    #[test]
    fn every_target_array_must_have_its_exact_type_and_length() {
        let chunk = ChunkData::new();
        for (field, expected) in [
            ("Blocks", BLOCKS_LEN),
            ("Data", NIBBLES_LEN),
            ("BlockLight", NIBBLES_LEN),
            ("SkyLight", NIBBLES_LEN),
        ] {
            let mut wrong_type = valid_root();
            let Tag::Compound(root_fields) = &mut wrong_type.value else {
                unreachable!()
            };
            let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
                unreachable!()
            };
            let target = level_fields
                .iter_mut()
                .find(|(name, _)| name == field)
                .unwrap();
            target.1 = Tag::Int(5);
            assert_eq!(
                with_chunk_data(&wrong_type, &chunk),
                Err(ChunkEditError::InvalidArrayType(field))
            );

            let mut wrong_length = valid_root();
            let Tag::Compound(root_fields) = &mut wrong_length.value else {
                unreachable!()
            };
            let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
                unreachable!()
            };
            let target = level_fields
                .iter_mut()
                .find(|(name, _)| name == field)
                .unwrap();
            target.1 = byte_array(expected - 1, 0);
            assert_eq!(
                with_chunk_data(&wrong_length, &chunk),
                Err(ChunkEditError::InvalidArrayLength {
                    field,
                    actual: expected - 1,
                    expected,
                })
            );
        }
    }

    #[test]
    fn height_map_replacement_preserves_unknown_tags_and_is_atomic() {
        let root = valid_root();
        let original = root.clone();
        let updated = with_height_map(&root, [7; 256]).unwrap();
        assert_eq!(root, original);
        let Tag::Compound(updated_fields) = &updated.value else {
            unreachable!()
        };
        let Tag::Compound(level) = &updated_fields[0].1 else {
            unreachable!()
        };
        assert_eq!(
            named_field(level, "HeightMap"),
            &Tag::ByteArray(vec![7; 256])
        );
        assert_eq!(
            named_field(level, "FutureList"),
            &Tag::List {
                element_type: TagType::Long,
                values: vec![Tag::Long(i64::MIN), Tag::Long(42)],
            }
        );

        let chunk = chunk_with_pattern();
        let combined = with_chunk_data_and_height_map(&root, &chunk, [9; 256]).unwrap();
        let Tag::Compound(combined_fields) = &combined.value else {
            unreachable!()
        };
        let Tag::Compound(combined_level) = &combined_fields[0].1 else {
            unreachable!()
        };
        assert_eq!(
            named_field(combined_level, "HeightMap"),
            &Tag::ByteArray(vec![9; 256])
        );
        assert_eq!(root, original);

        let mut wrong_length = valid_root();
        let Tag::Compound(root_fields) = &mut wrong_length.value else {
            unreachable!()
        };
        let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
            unreachable!()
        };
        level_fields.retain(|(name, _)| name != "HeightMap");
        level_fields.push(("HeightMap".into(), byte_array(255, 0)));
        assert_eq!(
            with_chunk_data_and_height_map(&wrong_length, &chunk, [1; 256]),
            Err(ChunkEditError::InvalidArrayLength {
                field: "HeightMap",
                actual: 255,
                expected: 256,
            })
        );
        assert_eq!(
            with_height_map(&wrong_length, [1; 256]),
            Err(ChunkEditError::InvalidArrayLength {
                field: "HeightMap",
                actual: 255,
                expected: 256,
            })
        );
    }
}
