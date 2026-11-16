//! Conservative in-memory Beta chest tile-entity inventory codec.
//! Only the native 27-slot single chest is supported. Unknown tile fields and
//! same-identity item extensions are retained; unsupported or ambiguous input
//! is rejected. This module does not attach a chest to a world or write files.
use crate::{
    items::ItemStack,
    nbt::{Tag, TagType},
};
use std::fmt;
pub const CHEST_SLOTS: usize = 27;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestError(pub &'static str);
impl fmt::Display for ChestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for ChestError {}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chest {
    pub pos: [i32; 3],
    pub slots: [Option<ItemStack>; CHEST_SLOTS],
}
fn field<'a>(fields: &'a [(String, Tag)], key: &str) -> Result<&'a Tag, ChestError> {
    let mut iter = fields.iter().filter(|(k, _)| k == key);
    let value = &iter.next().ok_or(ChestError("missing field"))?.1;
    if iter.next().is_some() {
        return Err(ChestError("duplicate field"));
    }
    Ok(value)
}
fn compound(tag: &Tag) -> Result<&[(String, Tag)], ChestError> {
    match tag {
        Tag::Compound(fields) => Ok(fields),
        _ => Err(ChestError("expected compound")),
    }
}
fn items(fields: &[(String, Tag)]) -> Result<&[Tag], ChestError> {
    match field(fields, "Items")? {
        Tag::List {
            element_type: TagType::Compound,
            values,
        } => Ok(values),
        Tag::List {
            element_type: TagType::End,
            values,
        } if values.is_empty() => Ok(values),
        _ => Err(ChestError("invalid Items list")),
    }
}
fn parse_stack(tag: &Tag) -> Result<(usize, ItemStack), ChestError> {
    let fields = compound(tag)?;
    let slot = match field(fields, "Slot")? {
        Tag::Byte(v) if *v >= 0 && (*v as usize) < CHEST_SLOTS => *v as usize,
        _ => return Err(ChestError("invalid slot")),
    };
    let id = match field(fields, "id")? {
        Tag::Short(v) if *v > 0 => *v as u16,
        _ => return Err(ChestError("invalid item id")),
    };
    let count = match field(fields, "Count")? {
        Tag::Byte(v) if *v > 0 => *v as u8,
        _ => return Err(ChestError("invalid count")),
    };
    let damage = match field(fields, "Damage")? {
        Tag::Short(v) if *v >= 0 => *v as u16,
        _ => return Err(ChestError("invalid damage")),
    };
    let stack =
        ItemStack::new(id, count, damage).map_err(|_| ChestError("unsupported item stack"))?;
    Ok((slot, stack))
}
pub fn read(tag: &Tag) -> Result<Chest, ChestError> {
    let fields = compound(tag)?;
    if !matches!(field(fields,"id")?,Tag::String(v) if v=="Chest") {
        return Err(ChestError("not Chest"));
    }
    let mut pos = [0; 3];
    for (i, k) in ["x", "y", "z"].into_iter().enumerate() {
        pos[i] = match field(fields, k)? {
            Tag::Int(v) => *v,
            _ => return Err(ChestError("invalid coordinates")),
        };
    }
    let mut slots = [None; CHEST_SLOTS];
    for item in items(fields)? {
        let (slot, stack) = parse_stack(item)?;
        if slots[slot].replace(stack).is_some() {
            return Err(ChestError("duplicate slot"));
        }
    }
    Ok(Chest { pos, slots })
}
/// Copy the tile compound and update its Items. Item extension fields are
/// retained only while item ID and damage remain unchanged. Moving, replacing
/// or deleting an item with extension fields is refused to avoid data loss.
pub fn with_items(source: &Tag, new: &Chest) -> Result<Tag, ChestError> {
    let old = read(source)?;
    if old.pos != new.pos {
        return Err(ChestError("changing coordinates unsupported"));
    }
    let fields = compound(source)?;
    let source_items = items(fields)?;
    let mut original: [Option<&Tag>; CHEST_SLOTS] = [None; CHEST_SLOTS];
    for tag in source_items {
        let (slot, _) = parse_stack(tag)?;
        original[slot] = Some(tag)
    }
    let mut entries = Vec::new();
    for (slot, &replacement) in new.slots.iter().enumerate() {
        let prior = original[slot];
        if let Some(prior) = prior {
            let fields = compound(prior)?;
            let extended = fields
                .iter()
                .any(|(k, _)| !matches!(k.as_str(), "Slot" | "id" | "Count" | "Damage"));
            if extended
                && replacement.is_none_or(|n| {
                    old.slots[slot].is_none_or(|o| o.id() != n.id() || o.damage() != n.damage())
                })
            {
                return Err(ChestError("item extension would be lost"));
            }
        }
        if let Some(stack) = replacement {
            let mut fields = prior.map(compound).transpose()?.unwrap_or(&[]).to_vec();
            for (key, value) in [
                ("Slot", Tag::Byte(slot as i8)),
                ("id", Tag::Short(stack.id() as i16)),
                ("Count", Tag::Byte(stack.count() as i8)),
                ("Damage", Tag::Short(stack.damage() as i16)),
            ] {
                if let Some((_, existing)) = fields.iter_mut().find(|(k, _)| k == key) {
                    *existing = value
                } else {
                    fields.push((key.into(), value))
                }
            }
            entries.push(Tag::Compound(fields))
        }
    }
    let mut out = fields.to_vec();
    let (_, value) = out
        .iter_mut()
        .find(|(k, _)| k == "Items")
        .expect("validated Items");
    *value = Tag::List {
        element_type: if entries.is_empty() {
            TagType::End
        } else {
            TagType::Compound
        },
        values: entries,
    };
    Ok(Tag::Compound(out))
}
