//! In-memory update of the supported Beta player inventory NBT fields.
//!
//! This module does not perform native Beta serialization parity, filesystem I/O,
//! or integration with the game loop. It preserves every unrelated NBT field and
//! rejects input that cannot be represented without losing information.

use beta_core::{
    items::{Inventory, ItemStack, MAIN_SLOT_COUNT},
    nbt::{self, NamedTag, Tag, TagType},
    save::{SaveError as CoreSaveError, SupportedInventoryEntry, SupportedPlayerFields},
};

#[derive(Debug, Clone, PartialEq)]
pub enum InventorySaveError {
    InvalidRoot,
    DuplicateRootField(&'static str),
    InvalidData,
    DuplicateDataField(&'static str),
    MissingPlayer,
    Nbt(nbt::NbtError),
    InvalidPlayer,
    DuplicatePlayerField(&'static str),
    InvalidPlayerFieldType(&'static str),
    InvalidPosition,
    NonFinitePosition(usize),
    InvalidInventoryType,
    InvalidStack,
    InvalidStackField(&'static str),
    DuplicateStackField(&'static str),
    InvalidSlot(i8),
    DuplicateSlot(usize),
    UnknownFieldsWouldBeLost(usize),
    UnsupportedStack,
    MissingInventoryForNonempty,
    CoreSave(CoreSaveError),
}

impl std::fmt::Display for InventorySaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRoot => f.write_str("level.dat root must be an NBT compound"),
            Self::DuplicateRootField(name) => write!(f, "duplicate root field {name}"),
            Self::InvalidData => f.write_str("level.dat Data must be an NBT compound"),
            Self::DuplicateDataField(name) => write!(f, "duplicate Data field {name}"),
            Self::MissingPlayer => f.write_str("level.dat Data.Player is missing"),
            Self::Nbt(error) => write!(f, "NBT round trip: {error}"),
            Self::InvalidPlayer => f.write_str("player data must be an NBT compound"),
            Self::DuplicatePlayerField(name) => write!(f, "duplicate player field {name}"),
            Self::InvalidPlayerFieldType(name) => {
                write!(f, "Player.{name} has an unexpected NBT type")
            }
            Self::InvalidPosition => {
                f.write_str("Player.Pos must be a three-element list of NBT doubles")
            }
            Self::NonFinitePosition(axis) => {
                write!(f, "player position axis {axis} is not finite")
            }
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
            Self::CoreSave(error) => write!(f, "core save primitive: {error}"),
        }
    }
}

impl std::error::Error for InventorySaveError {}

impl From<nbt::NbtError> for InventorySaveError {
    fn from(value: nbt::NbtError) -> Self {
        Self::Nbt(value)
    }
}

/// Supported in-memory values for the native Beta player save fields handled
/// here. `inventory` represents the 36 main slots; existing armor slots and
/// all item/player extensions are retained opaquely by the NBT updater.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSaveState {
    pub position: [f64; 3],
    pub health: i16,
    pub air: i16,
    pub fire: i16,
    pub inventory: Inventory,
}

/// Return an in-memory copy of a `level.dat` root with `Data.Player.Inventory`
/// updated. The root name, every unrelated tag, and the input tree are retained.
/// Ambiguous or malformed root/Data/Player paths are rejected. The encoded NBT
/// round trip validates that the result can be represented by the existing
/// writer and reader; this does not write a file or provide full world saving.
pub fn with_level_inventory(
    root: &NamedTag,
    inventory: &Inventory,
) -> Result<NamedTag, InventorySaveError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(InventorySaveError::InvalidRoot);
    };
    let data_index = unique_index(root_fields, "Data")?.ok_or(InventorySaveError::InvalidData)?;
    let Tag::Compound(data_fields) = &root_fields[data_index].1 else {
        return Err(InventorySaveError::InvalidData);
    };
    let player_index =
        unique_index(data_fields, "Player")?.ok_or(InventorySaveError::MissingPlayer)?;

    let updated_player = with_inventory(&data_fields[player_index].1, inventory)?;
    let mut updated_data = data_fields.clone();
    updated_data[player_index].1 = updated_player;
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[data_index].1 = Tag::Compound(updated_data);

    let bytes = nbt::write_named(&updated_root, nbt::Limits::default())?;
    let (round_tripped, _) = nbt::read_named(&bytes, nbt::Limits::default())?;
    Ok(round_tripped)
}

/// Return an in-memory copy of a `level.dat` root with native player position,
/// health, air, fire, and main inventory values updated. Existing unknown
/// fields, entity state not modeled by this type, and armor inventory entries
/// are retained; compound field order may be canonicalized by the NBT round trip.
/// A write/read pass validates NBT representability;
/// this function does not access or write a file and is not a complete world
/// save implementation.
pub fn with_level_player_state(
    root: &NamedTag,
    state: &PlayerSaveState,
) -> Result<NamedTag, InventorySaveError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(InventorySaveError::InvalidRoot);
    };
    let data_index = unique_index(root_fields, "Data")?.ok_or(InventorySaveError::InvalidData)?;
    let Tag::Compound(data_fields) = &root_fields[data_index].1 else {
        return Err(InventorySaveError::InvalidData);
    };
    let player_index =
        unique_index(data_fields, "Player")?.ok_or(InventorySaveError::MissingPlayer)?;
    let updated_player = with_player_save_state(&data_fields[player_index].1, state)?;

    let mut updated_data = data_fields.clone();
    updated_data[player_index].1 = updated_player;
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[data_index].1 = Tag::Compound(updated_data);

    let bytes = nbt::write_named(&updated_root, nbt::Limits::default())?;
    let (round_tripped, consumed) = nbt::read_named(&bytes, nbt::Limits::default())?;
    debug_assert_eq!(consumed, bytes.len());
    Ok(round_tripped)
}

/// Return a copied Player compound with the supported native save fields
/// updated. Existing fields must have their native types and unique names;
/// missing supported fields are appended. Unmodeled Player and stack fields
/// remain untouched.
pub fn with_player_save_state(
    player: &Tag,
    state: &PlayerSaveState,
) -> Result<Tag, InventorySaveError> {
    let Tag::Compound(fields) = player else {
        return Err(InventorySaveError::InvalidPlayer);
    };
    for (axis, value) in state.position.iter().enumerate() {
        if !value.is_finite() {
            return Err(InventorySaveError::NonFinitePosition(axis));
        }
    }

    let names = ["Pos", "Health", "Air", "Fire", "Inventory"];
    let mut indices = [None; 5];
    for (slot, name) in names.into_iter().enumerate() {
        let mut found = None;
        for (index, (field, _)) in fields.iter().enumerate() {
            if field == name && found.replace(index).is_some() {
                return Err(InventorySaveError::DuplicatePlayerField(name));
            }
        }
        indices[slot] = found;
    }

    if let Some(index) = indices[0]
        && !valid_position_tag(&fields[index].1)
    {
        return Err(InventorySaveError::InvalidPosition);
    }
    for (index, name) in [(1, "Health"), (2, "Air"), (3, "Fire")] {
        if let Some(field_index) = indices[index]
            && !matches!(&fields[field_index].1, Tag::Short(_))
        {
            return Err(InventorySaveError::InvalidPlayerFieldType(name));
        }
    }

    let empty_inventory = Tag::List {
        element_type: TagType::Compound,
        values: Vec::new(),
    };
    let inventory_source = indices[4]
        .map(|index| fields[index].1.clone())
        .unwrap_or(empty_inventory);
    validate_inventory(&inventory_source)?;
    let encoded_inventory = encode_inventory(&inventory_source, &state.inventory)?;

    let values = [
        Tag::List {
            element_type: TagType::Double,
            values: state.position.into_iter().map(Tag::Double).collect(),
        },
        Tag::Short(state.health),
        Tag::Short(state.air),
        Tag::Short(state.fire),
        encoded_inventory,
    ];
    let mut updated = fields.clone();
    for ((name, value), index) in names.into_iter().zip(values).zip(indices) {
        if let Some(index) = index {
            updated[index].1 = value;
        } else {
            updated.push((name.into(), value));
        }
    }
    Ok(Tag::Compound(updated))
}

fn valid_position_tag(value: &Tag) -> bool {
    matches!(
        value,
        Tag::List {
            element_type: TagType::Double,
            values
        } if values.len() == 3 && values.iter().all(|value| matches!(value, Tag::Double(_)))
    )
}

/// Read native player armor in NBT order: boots, legs, chestplate, helmet.
/// Ambiguous slots and unsupported armor stacks are rejected; unrelated player
/// and item fields remain untouched. This is an in-memory parser only.
pub fn read_level_armor(
    root: &NamedTag,
) -> Result<[Option<beta_core::armor_equipment::ArmorPiece>; 4], InventorySaveError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(InventorySaveError::InvalidRoot);
    };
    let data = unique_index(root_fields, "Data")?.ok_or(InventorySaveError::InvalidData)?;
    let Tag::Compound(data_fields) = &root_fields[data].1 else {
        return Err(InventorySaveError::InvalidData);
    };
    let player = unique_index(data_fields, "Player")?.ok_or(InventorySaveError::MissingPlayer)?;
    let Tag::Compound(player_fields) = &data_fields[player].1 else {
        return Err(InventorySaveError::InvalidPlayer);
    };
    let mut found = None;
    for (index, (key, _)) in player_fields.iter().enumerate() {
        if key == "Inventory" && found.replace(index).is_some() {
            return Err(InventorySaveError::DuplicatePlayerField("Inventory"));
        }
    }
    let Some(index) = found else {
        return Ok([None; 4]);
    };
    let inventory = &player_fields[index].1;
    validate_inventory(inventory)?;
    let Tag::List { values, .. } = inventory else {
        unreachable!()
    };
    let mut armor = [None; 4];
    for entry in values {
        let Tag::Compound(fields) = entry else {
            unreachable!()
        };
        let slot = match unique_field(fields, "Slot")? {
            Some(Tag::Byte(slot @ 100..=103)) => *slot as usize,
            _ => continue,
        };
        let (id, damage) = match (
            unique_field(fields, "id")?,
            unique_field(fields, "Damage")?,
            unique_field(fields, "Count")?,
        ) {
            (Some(Tag::Short(id)), Some(Tag::Short(damage)), Some(Tag::Byte(1))) => (*id, *damage),
            _ => return Err(InventorySaveError::UnsupportedStack),
        };
        armor[slot - 100] = Some(
            beta_core::armor_equipment::ArmorPiece::new(
                u16::try_from(id).map_err(|_| InventorySaveError::UnsupportedStack)?,
                u16::try_from(damage).map_err(|_| InventorySaveError::UnsupportedStack)?,
            )
            .ok_or(InventorySaveError::UnsupportedStack)?,
        );
    }
    Ok(armor)
}

/// Prepare a copied level root with the supported player and armor state.
/// Unknown armor item fields are retained only if both ID and damage remain
/// identical; deletion or change with such fields is rejected. No disk I/O,
/// filesystem transaction, entity update, or complete world save is performed.
pub fn with_level_player_state_and_armor(
    root: &NamedTag,
    state: &PlayerSaveState,
    armor: &[Option<beta_core::armor_equipment::ArmorPiece>; 4],
) -> Result<NamedTag, InventorySaveError> {
    let previous = read_level_armor(root)?;
    for piece in armor.iter().flatten() {
        if beta_core::armor_equipment::ArmorPiece::new(piece.id, piece.damage).is_none() {
            return Err(InventorySaveError::UnsupportedStack);
        }
    }
    let mut output = with_level_player_state(root, state)?;
    let Tag::Compound(root_fields) = &mut output.value else {
        unreachable!()
    };
    let data_index = unique_index(root_fields, "Data")?.ok_or(InventorySaveError::InvalidData)?;
    let Tag::Compound(data_fields) = &mut root_fields[data_index].1 else {
        unreachable!()
    };
    let player_index =
        unique_index(data_fields, "Player")?.ok_or(InventorySaveError::MissingPlayer)?;
    let Tag::Compound(player_fields) = &mut data_fields[player_index].1 else {
        unreachable!()
    };
    let inventory_index = player_fields
        .iter()
        .position(|(name, _)| name == "Inventory")
        .ok_or(InventorySaveError::InvalidInventoryType)?;
    let Tag::List { values, .. } = &player_fields[inventory_index].1 else {
        unreachable!()
    };
    let mut entries = Vec::with_capacity(values.len() + 4);
    let mut seen = [false; 4];
    for entry in values {
        let Tag::Compound(fields) = entry else {
            unreachable!()
        };
        let slot = match unique_field(fields, "Slot")? {
            Some(Tag::Byte(slot @ 100..=103)) => *slot as usize,
            _ => {
                entries.push(entry.clone());
                continue;
            }
        };
        let index = slot - 100;
        seen[index] = true;
        if has_extra_fields(fields) && previous[index] != armor[index] {
            return Err(InventorySaveError::UnknownFieldsWouldBeLost(slot));
        }
        if let Some(piece) = armor[index] {
            let stack = ItemStack::new(piece.id, 1, piece.damage)
                .map_err(|_| InventorySaveError::UnsupportedStack)?;
            entries.push(update_stack(fields, slot, stack));
        }
    }
    for (index, piece) in armor.iter().enumerate() {
        if !seen[index]
            && let Some(piece) = piece
        {
            let stack = ItemStack::new(piece.id, 1, piece.damage)
                .map_err(|_| InventorySaveError::UnsupportedStack)?;
            entries.push(new_stack(100 + index, stack));
        }
    }
    player_fields[inventory_index].1 = Tag::List {
        element_type: TagType::Compound,
        values: entries,
    };
    let bytes = nbt::write_named(&output, nbt::Limits::default())?;
    let (roundtrip, consumed) = nbt::read_named(&bytes, nbt::Limits::default())?;
    debug_assert_eq!(consumed, bytes.len());
    Ok(roundtrip)
}

/// Native eye height (`sn.bo` = 1.62f) added to the feet position when the
/// native player writer stores `Pos` (`sn.d`: entity y + `(double) bo`).
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

/// Convert a viewer feet position into the saved `Pos` eye point, using the
/// exact f32-to-f64 widening of the native writer.
#[must_use]
pub fn saved_eye_position(feet: [f64; 3]) -> [f64; 3] {
    [feet[0], feet[1] + f64::from(PLAYER_EYE_HEIGHT), feet[2]]
}

/// Player fields written by the native `gs.d` chain (`sn.e` + `ls.b` +
/// `gs.b`). Unknown player fields outside this set (for example `Score`,
/// which native `gs.d` drops) are not retained by the native writer below;
/// the generic [`with_level_player_state`] updater remains available for
/// callers that deliberately preserve every unknown field.
pub const NATIVE_PLAYER_FIELDS: [&str; 18] = [
    "Pos",
    "Motion",
    "Rotation",
    "FallDistance",
    "Air",
    "Fire",
    "OnGround",
    "Health",
    "HurtTime",
    "DeathTime",
    "AttackTime",
    "Inventory",
    "Dimension",
    "Sleeping",
    "SleepTimer",
    "SpawnX",
    "SpawnY",
    "SpawnZ",
];

/// Convert the viewer [`PlayerSaveState`] into the bounded raw fields of the
/// accepted `beta_core::save` primitive. `position` is the saved eye point
/// (see [`saved_eye_position`]); stacks that cannot be represented in the
/// native signed fields are rejected without producing a partial result.
pub fn supported_fields_from_state(
    state: &PlayerSaveState,
) -> Result<SupportedPlayerFields, InventorySaveError> {
    for (axis, value) in state.position.iter().enumerate() {
        if !value.is_finite() {
            return Err(InventorySaveError::NonFinitePosition(axis));
        }
    }
    let mut inventory = Vec::new();
    for slot in 0..MAIN_SLOT_COUNT {
        let Some(stack) = state
            .inventory
            .stack_at(slot)
            .map_err(|_| InventorySaveError::UnsupportedStack)?
        else {
            continue;
        };
        let count =
            i8::try_from(stack.count()).map_err(|_| InventorySaveError::UnsupportedStack)?;
        let damage = i16::try_from(stack.signed_damage())
            .map_err(|_| InventorySaveError::UnsupportedStack)?;
        inventory.push(SupportedInventoryEntry {
            slot: slot as i8,
            id: stack.id(),
            count,
            damage,
        });
    }
    Ok(SupportedPlayerFields {
        pos: state.position,
        health: state.health,
        air: state.air,
        fire: state.fire,
        inventory,
    })
}

/// Bounded native player writer for the viewer save path: applies the
/// supported `Pos`/`Health`/`Air`/`Fire`/main-inventory fields through the
/// accepted `beta_core::save` primitive (armor and other-slot entries stay
/// opaque), then retains only the fields the native `gs.d` chain writes.
/// The supplied `state.position` must already be the saved eye point.
pub fn with_level_player_state_native(
    root: &NamedTag,
    state: &PlayerSaveState,
) -> Result<NamedTag, InventorySaveError> {
    let fields = supported_fields_from_state(state)?;
    let updated = beta_core::save::with_supported_player_fields(root, &fields)
        .map_err(InventorySaveError::CoreSave)?;
    let pruned = prune_player_to_native_fields(&updated)?;
    let bytes = nbt::write_named(&pruned, nbt::Limits::default())?;
    let (round_tripped, consumed) = nbt::read_named(&bytes, nbt::Limits::default())?;
    if consumed != bytes.len() {
        return Err(InventorySaveError::CoreSave(CoreSaveError::InvalidRoot));
    }
    Ok(round_tripped)
}

fn prune_player_to_native_fields(root: &NamedTag) -> Result<NamedTag, InventorySaveError> {
    let Tag::Compound(root_fields) = &root.value else {
        return Err(InventorySaveError::InvalidRoot);
    };
    let data_index = unique_index(root_fields, "Data")?.ok_or(InventorySaveError::InvalidData)?;
    let Tag::Compound(data_fields) = &root_fields[data_index].1 else {
        return Err(InventorySaveError::InvalidData);
    };
    let player_index =
        unique_index(data_fields, "Player")?.ok_or(InventorySaveError::MissingPlayer)?;
    let Tag::Compound(player_fields) = &data_fields[player_index].1 else {
        return Err(InventorySaveError::InvalidPlayer);
    };
    let kept: Vec<(String, Tag)> = player_fields
        .iter()
        .filter(|(name, _)| NATIVE_PLAYER_FIELDS.contains(&name.as_str()))
        .cloned()
        .collect();
    if !kept.iter().any(|(name, _)| name == "Pos") {
        return Err(InventorySaveError::InvalidPosition);
    }
    let mut updated_data = data_fields.clone();
    updated_data[player_index].1 = Tag::Compound(kept);
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[data_index].1 = Tag::Compound(updated_data);
    Ok(updated_root)
}

fn unique_index(
    fields: &[(String, Tag)],
    name: &'static str,
) -> Result<Option<usize>, InventorySaveError> {
    let mut found = None;
    for (index, (key, _)) in fields.iter().enumerate() {
        if key == name && found.replace(index).is_some() {
            return Err(if name == "Data" {
                InventorySaveError::DuplicateRootField(name)
            } else {
                InventorySaveError::DuplicateDataField(name)
            });
        }
    }
    Ok(found)
}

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
    use beta_core::{items::ItemStack, nbt::NamedTag};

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

    fn level(player: Tag) -> NamedTag {
        NamedTag {
            name: "level-root".into(),
            value: Tag::Compound(vec![
                (
                    "Data".into(),
                    Tag::Compound(vec![
                        ("RandomSeed".into(), Tag::Long(-123456789)),
                        ("Player".into(), player),
                        ("FutureLevelField".into(), Tag::ByteArray(vec![0, -1, 42])),
                    ]),
                ),
                ("FutureRootField".into(), Tag::String("kept".into())),
            ]),
        }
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

    #[test]
    fn level_inventory_transform_round_trips_and_preserves_unknown_tree() {
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 7, 0).unwrap());
        set(&mut inventory, 9, ItemStack::new(17, 1, 3).unwrap());
        set(&mut inventory, 35, ItemStack::new(17, 2, 3).unwrap());
        let mut player_tag = player(vec![stack(0, 1, 3, 0), stack(9, 17, 1, 3)]);
        let Tag::Compound(player_fields) = &mut player_tag else {
            unreachable!()
        };
        player_fields.push((
            "Pos".into(),
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(-0.1), Tag::Double(65.0), Tag::Double(16.1)],
            },
        ));
        player_fields.push(("Health".into(), Tag::Short(17)));
        let input = level(player_tag);
        let before = input.clone();

        let output = with_level_inventory(&input, &inventory).unwrap();

        assert_eq!(input, before);
        assert_eq!(output.name, "level-root");
        let encoded = nbt::write_named(&output, nbt::Limits::default()).unwrap();
        let (decoded, consumed) = nbt::read_named(&encoded, nbt::Limits::default()).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, output);
        let Tag::Compound(root_fields) = decoded.value else {
            panic!("root compound")
        };
        assert!(root_fields.contains(&("FutureRootField".into(), Tag::String("kept".into()))));
        let Tag::Compound(data) = &root_fields
            .iter()
            .find(|(name, _)| name == "Data")
            .unwrap()
            .1
        else {
            panic!("Data compound")
        };
        assert!(data.contains(&("RandomSeed".into(), Tag::Long(-123456789))));
        assert!(data.contains(&("FutureLevelField".into(), Tag::ByteArray(vec![0, -1, 42]))));
        let Tag::Compound(player) = &data.iter().find(|(name, _)| name == "Player").unwrap().1
        else {
            panic!("Player compound")
        };
        assert!(player.contains(&("UnknownPlayerField".into(), Tag::Long(1234))));
        assert!(player.contains(&("Health".into(), Tag::Short(17))));
        assert!(player.contains(&(
            "Pos".into(),
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(-0.1), Tag::Double(65.0), Tag::Double(16.1),],
            }
        )));
        let Tag::List { values, .. } = &player
            .iter()
            .find(|(name, _)| name == "Inventory")
            .unwrap()
            .1
        else {
            panic!("Inventory list")
        };
        assert_eq!(values.len(), 3);
        let Tag::Compound(changed) = &values[0] else {
            panic!("stack")
        };
        assert!(changed.contains(&("Count".into(), Tag::Byte(7))));
        let Tag::Compound(preserved) = &values[1] else {
            panic!("preserved stack")
        };
        for (name, value) in [
            ("Slot", Tag::Byte(9)),
            ("id", Tag::Short(17)),
            ("Count", Tag::Byte(1)),
            ("Damage", Tag::Short(3)),
            ("FutureStackField", Tag::String("preserve".into())),
        ] {
            assert!(preserved.contains(&(name.into(), value)));
        }
        let Tag::Compound(added) = &values[2] else {
            panic!("new stack")
        };
        assert!(added.contains(&("Slot".into(), Tag::Byte(35))));
    }

    #[test]
    fn level_inventory_transform_rejects_ambiguous_or_malformed_path() {
        let inventory = Inventory::new();
        let player_tag = player(vec![]);
        for root in [
            NamedTag {
                name: "".into(),
                value: Tag::String("bad root".into()),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![
                    ("Data".into(), Tag::Compound(vec![])),
                    ("Data".into(), Tag::Compound(vec![])),
                ]),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![("Data".into(), Tag::String("bad Data".into()))]),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![("Data".into(), Tag::Compound(vec![]))]),
            },
            NamedTag {
                name: "".into(),
                value: Tag::Compound(vec![(
                    "Data".into(),
                    Tag::Compound(vec![
                        ("Player".into(), player_tag.clone()),
                        ("Player".into(), player_tag.clone()),
                    ]),
                )]),
            },
        ] {
            assert!(with_level_inventory(&root, &inventory).is_err());
        }
    }

    #[test]
    fn level_inventory_transform_does_not_add_missing_player_or_inventory() {
        let mut inventory = Inventory::new();
        set(&mut inventory, 2, ItemStack::new(1, 1, 0).unwrap());
        let no_player = NamedTag {
            name: "".into(),
            value: Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![("Time".into(), Tag::Long(9))]),
            )]),
        };
        assert_eq!(
            with_level_inventory(&no_player, &inventory),
            Err(InventorySaveError::MissingPlayer)
        );

        let no_inventory = level(Tag::Compound(vec![("Custom".into(), Tag::Int(1))]));
        assert_eq!(
            with_level_inventory(&no_inventory, &inventory),
            Err(InventorySaveError::MissingInventoryForNonempty)
        );
    }

    fn native_state() -> PlayerSaveState {
        let mut inventory = Inventory::new();
        set(&mut inventory, 0, ItemStack::new(1, 5, 0).unwrap());
        set(&mut inventory, 35, ItemStack::new(17, 2, 3).unwrap());
        PlayerSaveState {
            position: [-0.1, 65.0, 16.1],
            health: 17,
            air: 321,
            fire: -80,
            inventory,
        }
    }

    fn find_field<'a>(fields: &'a [(String, Tag)], name: &str) -> &'a Tag {
        &fields.iter().find(|(field, _)| field == name).unwrap().1
    }

    fn native_projection(player: &Tag) -> Vec<String> {
        let Tag::Compound(fields) = player else {
            panic!("player compound")
        };
        let mut rows = Vec::new();
        let Tag::List {
            element_type,
            values: positions,
        } = find_field(fields, "Pos")
        else {
            panic!("Pos list")
        };
        rows.push(format!(
            "list\tPos\t{}\t{}",
            *element_type as u8,
            positions.len()
        ));
        for (index, position) in positions.iter().enumerate() {
            let Tag::Double(value) = position else {
                panic!("Pos double")
            };
            rows.push(format!(
                "pos\t{index}\t{}\t{:016x}",
                TagType::Double as u8,
                value.to_bits()
            ));
        }
        for name in ["Health", "Air", "Fire"] {
            let Tag::Short(value) = find_field(fields, name) else {
                panic!("{name} short")
            };
            rows.push(format!("short\t{name}\t{}\t{value}", TagType::Short as u8));
        }
        let Tag::List {
            element_type,
            values: stacks,
        } = find_field(fields, "Inventory")
        else {
            panic!("Inventory list")
        };
        rows.push(format!(
            "list\tInventory\t{}\t{}",
            *element_type as u8,
            stacks.len()
        ));
        for stack in stacks {
            let Tag::Compound(stack_fields) = stack else {
                panic!("stack compound")
            };
            let mut row = String::from("item");
            for (name, tag_type) in [
                ("Slot", TagType::Byte),
                ("id", TagType::Short),
                ("Count", TagType::Byte),
                ("Damage", TagType::Short),
            ] {
                let value = find_field(stack_fields, name);
                row.push_str(&format!("\t{}\t", tag_type as u8));
                match value {
                    Tag::Byte(value) => row.push_str(&value.to_string()),
                    Tag::Short(value) => row.push_str(&value.to_string()),
                    _ => panic!("{name} native tag type"),
                }
            }
            rows.push(row);
        }
        rows
    }

    #[test]
    fn armor_and_player_state_round_trip_matches_native_and_preserves_extensions() {
        use beta_core::armor_equipment::ArmorPiece;
        let source = level(player(vec![stack(0, 1, 3, 0)]));
        let original = source.clone();
        let armor = [
            ArmorPiece::new(301, 1),
            ArmorPiece::new(300, 2),
            ArmorPiece::new(299, 3),
            ArmorPiece::new(298, 4),
        ];
        let updated = with_level_player_state_and_armor(&source, &native_state(), &armor).unwrap();
        assert_eq!(source, original);
        assert_eq!(read_level_armor(&updated).unwrap(), armor);
        let Tag::Compound(root) = &updated.value else {
            panic!()
        };
        let Tag::Compound(data) = find_field(root, "Data") else {
            panic!()
        };
        let Tag::Compound(player) = find_field(data, "Player") else {
            panic!()
        };
        assert_eq!(
            find_field(data, "FutureLevelField"),
            &Tag::ByteArray(vec![0, -1, 42])
        );
        assert_eq!(find_field(player, "UnknownPlayerField"), &Tag::Long(1234));
        let Tag::List { values, .. } = find_field(player, "Inventory") else {
            panic!()
        };
        let mut projection = Vec::new();
        for entry in values {
            let Tag::Compound(fields) = entry else {
                panic!()
            };
            let Tag::Byte(slot) = find_field(fields, "Slot") else {
                panic!()
            };
            if (100..=103).contains(slot) {
                let Tag::Short(id) = find_field(fields, "id") else {
                    panic!()
                };
                let Tag::Byte(count) = find_field(fields, "Count") else {
                    panic!()
                };
                let Tag::Short(damage) = find_field(fields, "Damage") else {
                    panic!()
                };
                projection.push(format!("{slot}\t{id}\t{count}\t{damage}"));
            }
        }
        assert_eq!(
            projection.join("\n"),
            include_str!("../../../tests/fixtures/armor_save/native.tsv").trim()
        );
    }

    #[test]
    fn unknown_armor_extension_rejects_removal_or_change_atomically() {
        use beta_core::armor_equipment::ArmorPiece;
        let armor_entry = stack(100, 301, 1, 1);
        let source = level(player(vec![armor_entry]));
        let original = source.clone();
        let mut armor = read_level_armor(&source).unwrap();
        let state = PlayerSaveState {
            position: [0.0; 3],
            health: 20,
            air: 300,
            fire: 0,
            inventory: Inventory::new(),
        };
        let unchanged = with_level_player_state_and_armor(&source, &state, &armor).unwrap();
        assert_eq!(read_level_armor(&unchanged).unwrap(), armor);
        for piece in [None, ArmorPiece::new(301, 2), ArmorPiece::new(305, 1)] {
            armor[0] = piece;
            assert_eq!(
                with_level_player_state_and_armor(&source, &state, &armor),
                Err(InventorySaveError::UnknownFieldsWouldBeLost(100))
            );
            assert_eq!(source, original);
        }
    }

    #[test]
    fn armor_parser_refuses_malformed_duplicate_and_non_armor_entries() {
        let invalid = [
            vec![stack(100, 1, 1, 0)],
            vec![stack(100, 301, 1, 1), stack(100, 301, 1, 1)],
            vec![stack(100, 301, 2, 1)],
            vec![stack(100, 301, 1, 999)],
        ];
        for entries in invalid {
            assert!(read_level_armor(&level(player(entries))).is_err());
        }
    }

    #[test]
    fn native_player_state_fields_match_oracle_and_round_trip_without_losing_unknown_tags() {
        let armor = Tag::Compound(vec![
            ("Slot".into(), Tag::Byte(100)),
            ("id".into(), Tag::Short(298)),
            ("Count".into(), Tag::Byte(1)),
            ("Damage".into(), Tag::Short(7)),
            ("FutureArmorField".into(), Tag::Int(987)),
        ]);
        let mut input_player = player(vec![stack(0, 1, 3, 0), stack(35, 17, 2, 3), armor.clone()]);
        let Tag::Compound(fields) = &mut input_player else {
            unreachable!()
        };
        fields.extend([
            (
                "Pos".into(),
                Tag::List {
                    element_type: TagType::Double,
                    values: vec![Tag::Double(1.0), Tag::Double(2.0), Tag::Double(3.0)],
                },
            ),
            ("Health".into(), Tag::Short(10)),
            ("Air".into(), Tag::Short(300)),
            ("Fire".into(), Tag::Short(0)),
            (
                "FuturePlayerExtension".into(),
                Tag::ByteArray(vec![1, -1, 42]),
            ),
        ]);
        let input = level(input_player);
        let before = input.clone();

        let output = with_level_player_state(&input, &native_state()).unwrap();

        assert_eq!(input, before);
        let encoded = nbt::write_named(&output, nbt::Limits::default()).unwrap();
        let (decoded, consumed) = nbt::read_named(&encoded, nbt::Limits::default()).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, output);
        let Tag::Compound(root_fields) = &decoded.value else {
            panic!("root compound")
        };
        let Tag::Compound(data_fields) = find_field(root_fields, "Data") else {
            panic!("Data compound")
        };
        let output_player = find_field(data_fields, "Player");
        let projection = native_projection(output_player);
        let expected: Vec<_> = include_str!("../../../tests/fixtures/player_save_state/native.tsv")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
        assert_eq!(projection, expected);

        let Tag::Compound(player_fields) = output_player else {
            panic!("player compound")
        };
        assert!(player_fields.contains(&("UnknownPlayerField".into(), Tag::Long(1234))));
        assert!(player_fields.contains(&(
            "FuturePlayerExtension".into(),
            Tag::ByteArray(vec![1, -1, 42])
        )));
        let Tag::List { values, .. } = find_field(player_fields, "Inventory") else {
            panic!("Inventory list")
        };
        let saved_armor = values
            .iter()
            .find(|stack| matches!(stack, Tag::Compound(stack_fields) if matches!(unique_field(stack_fields, "Slot"), Ok(Some(Tag::Byte(100))))) )
            .unwrap();
        let Tag::Compound(saved_armor_fields) = saved_armor else {
            panic!("armor compound")
        };
        assert_eq!(
            find_field(saved_armor_fields, "FutureArmorField"),
            &Tag::Int(987)
        );
        let Tag::Compound(first_stack) = &values[0] else {
            panic!("main stack")
        };
        assert!(first_stack.contains(&("FutureStackField".into(), Tag::String("preserve".into()))));
    }

    #[test]
    fn full_player_state_adds_absent_native_fields_and_an_empty_inventory_list() {
        let input = level(Tag::Compound(vec![(
            "Unknown".into(),
            Tag::String("keep".into()),
        )]));
        let output = with_level_player_state(&input, &native_state()).unwrap();
        let Tag::Compound(root_fields) = output.value else {
            panic!("root")
        };
        let Tag::Compound(data_fields) = find_field(&root_fields, "Data") else {
            panic!("Data")
        };
        let Tag::Compound(player_fields) = find_field(data_fields, "Player") else {
            panic!("Player")
        };
        assert!(
            matches!(find_field(player_fields, "Pos"), Tag::List { element_type: TagType::Double, values } if values.len() == 3)
        );
        assert!(matches!(
            find_field(player_fields, "Health"),
            Tag::Short(17)
        ));
        assert!(matches!(find_field(player_fields, "Air"), Tag::Short(321)));
        assert!(matches!(find_field(player_fields, "Fire"), Tag::Short(-80)));
        assert!(
            matches!(find_field(player_fields, "Inventory"), Tag::List { element_type: TagType::Compound, values } if values.len() == 2)
        );
    }

    #[test]
    fn full_player_state_refuses_ambiguous_or_malformed_supported_fields() {
        let state = native_state();
        let valid_pos = Tag::List {
            element_type: TagType::Double,
            values: vec![Tag::Double(0.0), Tag::Double(0.0), Tag::Double(0.0)],
        };
        for malformed in [
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(0.0), Tag::Double(0.0)],
            },
            Tag::List {
                element_type: TagType::Float,
                values: vec![Tag::Float(0.0), Tag::Float(0.0), Tag::Float(0.0)],
            },
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(0.0), Tag::Int(0), Tag::Double(0.0)],
            },
        ] {
            let source = Tag::Compound(vec![("Pos".into(), malformed)]);
            assert_eq!(
                with_player_save_state(&source, &state),
                Err(InventorySaveError::InvalidPosition)
            );
        }
        for name in ["Health", "Air", "Fire", "Inventory"] {
            let mut fields = vec![("Pos".into(), valid_pos.clone())];
            fields.push((
                name.into(),
                if name == "Inventory" {
                    Tag::List {
                        element_type: TagType::Byte,
                        values: vec![Tag::Byte(1)],
                    }
                } else {
                    Tag::Int(1)
                },
            ));
            assert!(
                with_player_save_state(&Tag::Compound(fields), &state).is_err(),
                "{name}"
            );
        }
        let duplicate_pos = Tag::Compound(vec![
            ("Pos".into(), valid_pos.clone()),
            ("Pos".into(), valid_pos),
        ]);
        assert_eq!(
            with_player_save_state(&duplicate_pos, &state),
            Err(InventorySaveError::DuplicatePlayerField("Pos"))
        );
        let mut non_finite = state.clone();
        non_finite.position[1] = f64::NAN;
        assert_eq!(
            with_player_save_state(&Tag::Compound(vec![]), &non_finite),
            Err(InventorySaveError::NonFinitePosition(1))
        );
    }

    #[test]
    fn saved_eye_position_uses_exact_native_f32_widening() {
        let eye = saved_eye_position([-9.0, 65.0, -5.0]);
        assert_eq!(eye[1].to_bits(), 0x4050_a7ae_1480_0000);
        assert_eq!(eye, [-9.0, 66.62000000476837, -5.0]);
    }

    #[test]
    fn native_player_writer_drops_score_and_unknowns_but_keeps_native_fields_and_armor() {
        let armor = Tag::Compound(vec![
            ("Slot".into(), Tag::Byte(100)),
            ("id".into(), Tag::Short(298)),
            ("Count".into(), Tag::Byte(1)),
            ("Damage".into(), Tag::Short(7)),
            ("FutureArmorField".into(), Tag::Int(987)),
        ]);
        let mut fields = vec![
            (
                "Pos".into(),
                Tag::List {
                    element_type: TagType::Double,
                    values: vec![Tag::Double(0.0), Tag::Double(1.0), Tag::Double(2.0)],
                },
            ),
            ("Health".into(), Tag::Short(10)),
            ("Air".into(), Tag::Short(300)),
            ("Fire".into(), Tag::Short(0)),
            ("Score".into(), Tag::Int(4242)),
            ("FallDistance".into(), Tag::Float(2.5)),
            (
                "Motion".into(),
                Tag::List {
                    element_type: TagType::Double,
                    values: vec![Tag::Double(0.0), Tag::Double(-0.08), Tag::Double(0.0)],
                },
            ),
        ];
        let mut player_tag = player(vec![stack(0, 1, 3, 0), armor.clone()]);
        let Tag::Compound(player_fields) = &mut player_tag else {
            unreachable!()
        };
        player_fields.append(&mut fields);
        let input = level(player_tag);
        let before = input.clone();

        let output = with_level_player_state_native(&input, &native_state()).unwrap();

        assert_eq!(input, before);
        let Tag::Compound(root_fields) = &output.value else {
            panic!("root")
        };
        let Tag::Compound(data_fields) = find_field(root_fields, "Data") else {
            panic!("Data")
        };
        assert_eq!(
            find_field(data_fields, "FutureLevelField"),
            &Tag::ByteArray(vec![0, -1, 42])
        );
        let Tag::Compound(player_fields) = find_field(data_fields, "Player") else {
            panic!("Player")
        };
        for dropped in ["Score", "CustomName", "UnknownPlayerField"] {
            assert!(
                !player_fields.iter().any(|(name, _)| name == dropped),
                "{dropped} must be dropped by the native player writer"
            );
        }
        assert_eq!(find_field(player_fields, "FallDistance"), &Tag::Float(2.5));
        assert!(player_fields.iter().any(|(name, _)| name == "Motion"));
        let Tag::List { values, .. } = find_field(player_fields, "Inventory") else {
            panic!("Inventory list")
        };
        // Field order inside the entry is canonicalized by the NBT writer;
        // the armor fields themselves stay opaque and intact.
        let saved_armor = values
            .iter()
            .find(|entry| matches!(entry, Tag::Compound(fields) if fields.contains(&("Slot".into(), Tag::Byte(100)))))
            .expect("armor entry preserved");
        let Tag::Compound(armor_fields) = saved_armor else {
            panic!("armor compound")
        };
        for expected in [
            ("id".into(), Tag::Short(298)),
            ("Count".into(), Tag::Byte(1)),
            ("Damage".into(), Tag::Short(7)),
            ("FutureArmorField".into(), Tag::Int(987)),
        ] {
            assert!(armor_fields.contains(&expected), "armor field {expected:?}");
        }
        let _ = &armor;
        // Supported projection values are the corpus/native ones.
        let Tag::List { values: pos, .. } = find_field(player_fields, "Pos") else {
            panic!("Pos list")
        };
        assert_eq!(
            pos,
            &[Tag::Double(-0.1), Tag::Double(65.0), Tag::Double(16.1)]
        );
        assert_eq!(find_field(player_fields, "Health"), &Tag::Short(17));
    }

    #[test]
    fn supported_conversion_rejects_unrepresentable_count() {
        let mut state = native_state();
        let big = ItemStack::from_native_fields(1, 200, 0).unwrap();
        state.inventory.set_slot(0, Some(big)).unwrap();
        assert_eq!(
            supported_fields_from_state(&state),
            Err(InventorySaveError::UnsupportedStack)
        );
    }
}
