//! In-memory update of the supported Beta player inventory NBT fields.
//!
//! This module does not perform native Beta serialization parity, filesystem I/O,
//! or integration with the game loop. It preserves every unrelated NBT field and
//! rejects input that cannot be represented without losing information.

use beta_core::{
    items::{Inventory, ItemStack, MAIN_SLOT_COUNT},
    nbt::{Tag, TagType},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventorySaveError {
    InvalidPlayer,
    DuplicatePlayerField(&'static str),
    InvalidInventoryType,
    InvalidStack,
    InvalidStackField(&'static str),
    DuplicateStackField(&'static str),
    InvalidSlot(i8),
    DuplicateSlot(usize),
    UnknownFieldsWouldBeLost(usize),
    UnsupportedStack,
    MissingInventoryForNonempty,
}

impl std::fmt::Display for InventorySaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPlayer => f.write_str("player data must be an NBT compound"),
            Self::DuplicatePlayerField(name) => write!(f, "duplicate player field {name}"),
            Self::InvalidInventoryType => f.write_str("Player.Inventory must be a compound list"),
            Self::InvalidStack => f.write_str("inventory entry must be an NBT compound"),
            Self::InvalidStackField(name) => write!(f, "invalid inventory stack field {name}"),
            Self::DuplicateStackField(name) => write!(f, "duplicate inventory stack field {name}"),
            Self::InvalidSlot(slot) => write!(f, "inventory slot {slot} is outside 0..36"),
            Self::DuplicateSlot(slot) => write!(f, "duplicate inventory slot {slot}"),
            Self::UnknownFieldsWouldBeLost(slot) => {
                write!(
                    f,
                    "cannot change item identity or remove slot {slot} with unknown fields"
                )
            }
            Self::UnsupportedStack => {
                f.write_str("inventory contains a stack unsupported by the item model")
            }
            Self::MissingInventoryForNonempty => {
                f.write_str("cannot add stacks when Player.Inventory is absent")
            }
        }
    }
}

impl std::error::Error for InventorySaveError {}

/// Return a copied Player compound with only its supported main inventory updated.
///
/// Existing stack compounds are validated before replacement, so unsupported
/// entries, armor, malformed data, duplicate slots, or unknown inventory tags
/// cannot be silently discarded. The input is borrowed and remains unchanged.
pub fn with_inventory(player: &Tag, inventory: &Inventory) -> Result<Tag, InventorySaveError> {
    let Tag::Compound(fields) = player else {
        return Err(InventorySaveError::InvalidPlayer);
    };

    let mut inventory_index = None;
    for (index, (name, _)) in fields.iter().enumerate() {
        if name == "Inventory" && inventory_index.replace(index).is_some() {
            return Err(InventorySaveError::DuplicatePlayerField("Inventory"));
        }
    }

    match inventory_index {
        Some(index) => {
            validate_inventory(&fields[index].1)?;
            let mut updated = fields.clone();
            updated[index].1 = encode_inventory(&fields[index].1, inventory)?;
            Ok(Tag::Compound(updated))
        }
        None if is_empty(inventory) => Ok(player.clone()),
        None => Err(InventorySaveError::MissingInventoryForNonempty),
    }
}

fn validate_inventory(value: &Tag) -> Result<(), InventorySaveError> {
    let Tag::List {
        element_type: TagType::Compound,
        values,
    } = value
    else {
        return Err(InventorySaveError::InvalidInventoryType);
    };
    let mut seen = [false; MAIN_SLOT_COUNT + 4];
    for value in values {
        let Tag::Compound(fields) = value else {
            return Err(InventorySaveError::InvalidStack);
        };
        let slot = unique_field(fields, "Slot")?
            .and_then(|value| match value {
                Tag::Byte(slot) => usize::try_from(*slot).ok(),
                _ => None,
            })
            .ok_or(InventorySaveError::InvalidStackField("Slot"))?;
        let slot_index = match slot {
            0..MAIN_SLOT_COUNT => slot,
            100..=103 => MAIN_SLOT_COUNT + slot - 100,
            _ => return Err(InventorySaveError::InvalidSlot(slot as i8)),
        };
        if slot < MAIN_SLOT_COUNT && std::mem::replace(&mut seen[slot_index], true) {
            return Err(InventorySaveError::DuplicateSlot(slot));
        }
        if slot >= MAIN_SLOT_COUNT && std::mem::replace(&mut seen[slot_index], true) {
            return Err(InventorySaveError::DuplicateSlot(slot));
        }
        if slot >= MAIN_SLOT_COUNT {
            // Armor entries are outside the editable Inventory model. They remain
            // opaque and byte-for-byte identical in the copied NBT tree.
            continue;
        }

        let id = match unique_field(fields, "id")? {
            Some(Tag::Short(id)) => u16::try_from(*id).ok(),
            _ => None,
        }
        .ok_or(InventorySaveError::InvalidStackField("id"))?;
        let count = match unique_field(fields, "Count")? {
            Some(Tag::Byte(count)) => u8::try_from(*count).ok(),
            _ => None,
        }
        .ok_or(InventorySaveError::InvalidStackField("Count"))?;
        let damage = match unique_field(fields, "Damage")? {
            Some(Tag::Short(damage)) => u16::try_from(*damage).ok(),
            _ => None,
        }
        .ok_or(InventorySaveError::InvalidStackField("Damage"))?;
        ItemStack::new(id, count, damage).map_err(|_| InventorySaveError::UnsupportedStack)?;
    }
    Ok(())
}

fn unique_field<'a>(
    fields: &'a [(String, Tag)],
    name: &'static str,
) -> Result<Option<&'a Tag>, InventorySaveError> {
    let mut found = None;
    for (key, value) in fields {
        if key == name {
            if found.is_some() {
                return Err(InventorySaveError::DuplicateStackField(name));
            }
            found = Some(value);
        }
    }
    Ok(found)
}

fn encode_inventory(original: &Tag, inventory: &Inventory) -> Result<Tag, InventorySaveError> {
    let Tag::List { values, .. } = original else {
        unreachable!("validated inventory list")
    };
    let mut entries = Vec::with_capacity(values.len());
    for value in values {
        let Tag::Compound(fields) = value else {
            unreachable!("validated stack compound")
        };
        let slot = match unique_field(fields, "Slot") {
            Ok(Some(Tag::Byte(slot))) => *slot as usize,
            _ => unreachable!("validated stack slot"),
        };
        if slot >= MAIN_SLOT_COUNT {
            entries.push(value.clone());
            continue;
        }
        match inventory.stack_at(slot).ok().flatten() {
            Some(stack) => {
                let old_id = match unique_field(fields, "id")? {
                    Some(Tag::Short(id)) => *id as u16,
                    _ => unreachable!("validated stack id"),
                };
                let old_damage = match unique_field(fields, "Damage")? {
                    Some(Tag::Short(damage)) => *damage as u16,
                    _ => unreachable!("validated stack damage"),
                };
                if has_extra_fields(fields)
                    && (stack.id() != old_id || stack.damage() != old_damage)
                {
                    return Err(InventorySaveError::UnknownFieldsWouldBeLost(slot));
                }
                entries.push(update_stack(fields, slot, stack));
            }
            None if has_extra_fields(fields) => {
                return Err(InventorySaveError::UnknownFieldsWouldBeLost(slot));
            }
            None => {}
        }
    }

    let present = values.iter().filter_map(|value| match value {
        Tag::Compound(fields) => match unique_field(fields, "Slot") {
            Ok(Some(Tag::Byte(slot))) => Some(*slot as usize),
            _ => None,
        },
        _ => None,
    });
    let mut seen = [false; MAIN_SLOT_COUNT];
    for slot in present {
        if slot < MAIN_SLOT_COUNT {
            seen[slot] = true;
        }
    }
    for (slot, is_present) in seen.into_iter().enumerate() {
        if !is_present && let Some(stack) = inventory.stack_at(slot).ok().flatten() {
            entries.push(new_stack(slot, stack));
        }
    }
    let Tag::List { element_type, .. } = original else {
        unreachable!()
    };
    Ok(Tag::List {
        element_type: *element_type,
        values: entries,
    })
}

fn has_extra_fields(fields: &[(String, Tag)]) -> bool {
    fields
        .iter()
        .any(|(name, _)| !matches!(name.as_str(), "Slot" | "id" | "Count" | "Damage"))
}

fn update_stack(fields: &[(String, Tag)], slot: usize, stack: ItemStack) -> Tag {
    let mut updated = fields.to_vec();
    set_field(&mut updated, "Slot", Tag::Byte(slot as i8));
    set_field(&mut updated, "id", Tag::Short(stack.id() as i16));
    set_field(&mut updated, "Count", Tag::Byte(stack.count() as i8));
    set_field(&mut updated, "Damage", Tag::Short(stack.damage() as i16));
    Tag::Compound(updated)
}

fn new_stack(slot: usize, stack: ItemStack) -> Tag {
    Tag::Compound(vec![
        ("Slot".into(), Tag::Byte(slot as i8)),
        ("id".into(), Tag::Short(stack.id() as i16)),
        ("Count".into(), Tag::Byte(stack.count() as i8)),
        ("Damage".into(), Tag::Short(stack.damage() as i16)),
    ])
}

fn set_field(fields: &mut [(String, Tag)], name: &str, value: Tag) {
    let Some((_, existing)) = fields.iter_mut().find(|(key, _)| key == name) else {
        unreachable!("validated stack field")
    };
    *existing = value;
}

fn is_empty(inventory: &Inventory) -> bool {
    (0..MAIN_SLOT_COUNT).all(|slot| inventory.stack_at(slot).ok().flatten().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::items::ItemStack;

    fn stack(slot: usize, id: u16, count: u8, damage: u16) -> Tag {
        Tag::Compound(vec![
            ("Slot".into(), Tag::Byte(slot as i8)),
            ("id".into(), Tag::Short(id as i16)),
            ("Count".into(), Tag::Byte(count as i8)),
            ("Damage".into(), Tag::Short(damage as i16)),
            ("FutureStackField".into(), Tag::String("preserve".into())),
        ])
    }

    fn player(values: Vec<Tag>) -> Tag {
        Tag::Compound(vec![
            ("CustomName".into(), Tag::String("preserve me".into())),
            (
                "Inventory".into(),
                Tag::List {
                    element_type: TagType::Compound,
                    values,
                },
            ),
            ("UnknownPlayerField".into(), Tag::Long(1234)),
        ])
    }

    fn set(inventory: &mut Inventory, slot: usize, item: ItemStack) {
        inventory.set_slot(slot, Some(item)).unwrap();
    }

    #[test]
    fn inventory_round_trip_preserves_unrelated_data_and_input() {
        let input = player(vec![stack(0, 1, 32, 0), stack(9, 17, 2, 1)]);
        let before = input.clone();
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 32, 0).unwrap());
        set(&mut inventory, 9, ItemStack::new(17, 2, 1).unwrap());
        let output = with_inventory(&input, &inventory).unwrap();
        assert_eq!(output, input);
        assert_eq!(input, before);
    }

    #[test]
    fn update_keeps_unknown_player_and_stack_fields_and_changes_only_inventory() {
        let input = player(vec![stack(0, 1, 3, 0)]);
        let before = input.clone();
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 7, 0).unwrap());
        set(&mut inventory, 1, ItemStack::new(5, 2, 0).unwrap());
        let output = with_inventory(&input, &inventory).unwrap();
        assert_eq!(input, before);
        let Tag::Compound(fields) = output else {
            panic!("compound")
        };
        assert_eq!(
            fields[0],
            ("CustomName".into(), Tag::String("preserve me".into()))
        );
        assert_eq!(fields[2], ("UnknownPlayerField".into(), Tag::Long(1234)));
        let Tag::List { values, .. } = &fields[1].1 else {
            panic!("list")
        };
        assert_eq!(values.len(), 2);
        let Tag::Compound(first) = &values[0] else {
            panic!("stack")
        };
        assert!(first.contains(&("FutureStackField".into(), Tag::String("preserve".into()))));
        assert!(first.contains(&("Count".into(), Tag::Byte(7))));
    }

    #[test]
    fn unknown_stack_fields_allow_count_change_but_reject_removal_or_identity_change() {
        let input = player(vec![stack(0, 1, 3, 0)]);
        let mut count_change = Inventory::new();
        set(&mut count_change, 0, ItemStack::new(1, 7, 0).unwrap());
        assert!(with_inventory(&input, &count_change).is_ok());

        let removed = Inventory::new();
        assert_eq!(
            with_inventory(&input, &removed),
            Err(InventorySaveError::UnknownFieldsWouldBeLost(0))
        );

        let mut changed_id = Inventory::new();
        set(&mut changed_id, 0, ItemStack::new(5, 3, 0).unwrap());
        assert_eq!(
            with_inventory(&input, &changed_id),
            Err(InventorySaveError::UnknownFieldsWouldBeLost(0))
        );

        let damage_source = player(vec![stack(0, 17, 3, 0)]);
        let mut changed_damage = Inventory::new();
        set(&mut changed_damage, 0, ItemStack::new(17, 3, 1).unwrap());
        assert_eq!(
            with_inventory(&damage_source, &changed_damage),
            Err(InventorySaveError::UnknownFieldsWouldBeLost(0))
        );
    }

    #[test]
    fn armor_entries_are_opaque_and_preserved_while_main_inventory_is_empty() {
        let armor = Tag::Compound(vec![
            ("Slot".into(), Tag::Byte(100)),
            ("id".into(), Tag::Short(298)),
            ("Count".into(), Tag::Byte(1)),
            ("Damage".into(), Tag::Short(7)),
            ("FutureArmorField".into(), Tag::Int(42)),
        ]);
        let input = player(vec![armor.clone()]);
        let output = with_inventory(&input, &Inventory::new()).unwrap();
        let Tag::Compound(fields) = output else {
            panic!("compound")
        };
        let Tag::List { values, .. } = &fields[1].1 else {
            panic!("list")
        };
        assert_eq!(values, &[armor]);
        assert_eq!(input, player(values.clone()));
    }

    #[test]
    fn invalid_and_duplicate_slots_are_rejected() {
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 1, 0).unwrap());
        assert!(matches!(
            with_inventory(&player(vec![stack(36, 1, 1, 0)]), &inventory),
            Err(InventorySaveError::InvalidSlot(_))
        ));
        assert_eq!(
            with_inventory(
                &player(vec![stack(0, 1, 1, 0), stack(0, 1, 1, 0)]),
                &inventory
            ),
            Err(InventorySaveError::DuplicateSlot(0))
        );
    }

    #[test]
    fn malformed_or_unsupported_entries_fail_without_mutating_player() {
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 1, 0).unwrap());
        for bad in [
            Tag::String("not a stack".into()),
            stack(0, 999, 1, 0),
            stack(0, 1, 0, 0),
            Tag::Compound(vec![("Slot".into(), Tag::Int(0))]),
        ] {
            let source = player(vec![bad]);
            let original = source.clone();
            assert!(with_inventory(&source, &inventory).is_err());
            assert_eq!(source, original);
        }
    }
}
