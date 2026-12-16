//! Full live-state player conversion for the SAVE-002 full save.
//!
//! The bounded [`crate::player_inventory_save`] writer edits five fields of an
//! existing `Player` compound and prunes everything outside the native
//! `gs.d` set. This module instead builds the complete native player state
//! ([`beta_core::save::NativePlayerState`]) from live viewer state — eye
//! position, motion, rotation, fall distance, on-ground, health timers,
//! main inventory plus armor slots 100-103, dimension, sleeping and spawn —
//! so the accepted beta-core writer emits a fresh compound in native
//! insertion/`HashMap` order exactly like `sn.d`/`ls.b`/`gs.b`. Unknown
//! source player fields (for example `Score`) are dropped, matching native.
//!
//! Fields the viewer does not simulate live (sleeping, the death/attack
//! timers) are carried over from the source `Player` compound through
//! [`preserved_unmodeled`]; armor the viewer cannot model is carried over
//! raw through [`preserved_armor_stacks`]. Nothing here touches the
//! filesystem.

use beta_core::{
    armor_equipment::ArmorPiece,
    items::{Inventory, ItemError, MAIN_SLOT_COUNT},
    nbt::Tag,
    save::{NativeInventoryStack, NativePlayerState, SaveError as CoreSaveError},
};
use std::{error::Error, fmt};

#[derive(Debug, Clone, PartialEq)]
pub enum FullPlayerError {
    NonFinite(&'static str),
    Dimension(i32),
    Item(ItemError),
    CoreSave(CoreSaveError),
    InvalidPlayer(&'static str),
    DuplicateField(&'static str),
    InvalidFieldType(&'static str),
    PartialSpawn,
}

impl fmt::Display for FullPlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(name) => write!(f, "player {name} is not finite"),
            Self::Dimension(value) => {
                write!(
                    f,
                    "player Dimension {value} is outside the overworld-only contract"
                )
            }
            Self::Item(error) => write!(f, "inventory: {error}"),
            Self::CoreSave(error) => write!(f, "core save primitive: {error}"),
            Self::InvalidPlayer(reason) => write!(f, "source Player: {reason}"),
            Self::DuplicateField(name) => write!(f, "duplicate source Player field {name}"),
            Self::InvalidFieldType(name) => {
                write!(f, "source Player.{name} has an unexpected NBT type")
            }
            Self::PartialSpawn => {
                f.write_str("source Player spawn fields are only partially present")
            }
        }
    }
}
impl Error for FullPlayerError {}
impl From<ItemError> for FullPlayerError {
    fn from(value: ItemError) -> Self {
        Self::Item(value)
    }
}
impl From<CoreSaveError> for FullPlayerError {
    fn from(value: CoreSaveError) -> Self {
        Self::CoreSave(value)
    }
}

/// Live viewer player state for a full save.
///
/// `saved_pos` is the exact saved NBT eye point (`feet.y + (double) 1.62f`;
/// see [`crate::player_inventory_save::saved_eye_position`]), because native
/// `sn.d` writes the entity position plus its eye offset. `armor_stacks`
/// holds raw slots 100-103 (usually built from the live armor pieces with
/// [`armor_stacks_from_pieces`], or preserved opaquely from the source when
/// the viewer cannot model an armor stack).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewerLivePlayer {
    pub saved_pos: [f64; 3],
    pub motion: [f64; 3],
    pub rotation: [f32; 2],
    pub fall_distance: f32,
    pub fire: i32,
    pub air: i32,
    pub on_ground: bool,
    pub health: i32,
    pub hurt_time: i32,
    pub death_time: i32,
    pub attack_time: i32,
    pub inventory: Inventory,
    pub armor_stacks: Vec<NativeInventoryStack>,
    pub dimension: i32,
    pub sleeping: bool,
    pub sleep_timer: i32,
    pub spawn: Option<[i32; 3]>,
}

/// Convert the four modeled armor pieces (boots, legs, chestplate, helmet)
/// into raw native inventory stacks for slots 100-103, count 1.
#[must_use]
pub fn armor_stacks_from_pieces(armor: &[Option<ArmorPiece>; 4]) -> Vec<NativeInventoryStack> {
    armor
        .iter()
        .enumerate()
        .filter_map(|(index, piece)| {
            piece.map(|piece| NativeInventoryStack {
                slot: 100 + index as i32,
                id: i32::from(piece.id),
                count: 1,
                damage: i32::from(piece.damage),
            })
        })
        .collect()
}

impl ViewerLivePlayer {
    /// Build the native player state, validating finiteness and the
    /// overworld-only dimension rule. Stack fields stay `i32` here; the
    /// beta-core writer reproduces the native narrowing casts bit-exactly,
    /// and rejects duplicate/out-of-range inventory slots.
    pub fn native_state(&self) -> Result<NativePlayerState, FullPlayerError> {
        for (axis, value) in self.saved_pos.iter().enumerate() {
            if !value.is_finite() {
                let _ = axis;
                return Err(FullPlayerError::NonFinite("Pos"));
            }
        }
        if self.motion.iter().any(|value| !value.is_finite()) {
            return Err(FullPlayerError::NonFinite("Motion"));
        }
        if self.rotation.iter().any(|value| !value.is_finite()) || !self.fall_distance.is_finite() {
            return Err(FullPlayerError::NonFinite("Rotation/FallDistance"));
        }
        if self.dimension != 0 {
            return Err(FullPlayerError::Dimension(self.dimension));
        }
        let mut inventory = Vec::new();
        for slot in 0..MAIN_SLOT_COUNT {
            if let Some(stack) = self.inventory.stack_at(slot)? {
                inventory.push(NativeInventoryStack {
                    slot: slot as i32,
                    id: i32::from(stack.id()),
                    count: i32::from(stack.count()),
                    damage: stack.signed_damage(),
                });
            }
        }
        inventory.extend(self.armor_stacks.iter().copied());
        Ok(NativePlayerState {
            pos: self.saved_pos,
            motion: self.motion,
            rotation: self.rotation,
            fall_distance: self.fall_distance,
            fire: self.fire,
            air: self.air,
            on_ground: self.on_ground,
            health: self.health,
            hurt_time: self.hurt_time,
            death_time: self.death_time,
            attack_time: self.attack_time,
            inventory,
            dimension: self.dimension,
            sleeping: self.sleeping,
            sleep_timer: self.sleep_timer,
            spawn: self.spawn,
        })
    }
}

/// Source-player fields the viewer does not simulate, carried over so a
/// full save does not silently reset them to defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreservedPlayerFields {
    pub hurt_time: i32,
    pub death_time: i32,
    pub attack_time: i32,
    pub dimension: i32,
    pub sleeping: bool,
    pub sleep_timer: i32,
    pub spawn: Option<[i32; 3]>,
}

fn unique_field<'a>(
    fields: &'a [(String, Tag)],
    name: &'static str,
) -> Result<Option<&'a Tag>, FullPlayerError> {
    let mut found = None;
    for (key, value) in fields {
        if key == name {
            if found.is_some() {
                return Err(FullPlayerError::DuplicateField(name));
            }
            found = Some(value);
        }
    }
    Ok(found)
}

fn player_fields(player: Option<&Tag>) -> Result<Option<&[(String, Tag)]>, FullPlayerError> {
    match player {
        None => Ok(None),
        Some(Tag::Compound(fields)) => Ok(Some(fields)),
        Some(_) => Err(FullPlayerError::InvalidPlayer("not a compound")),
    }
}

fn short_field(fields: &[(String, Tag)], name: &'static str) -> Result<i32, FullPlayerError> {
    match unique_field(fields, name)? {
        None => Ok(0),
        Some(Tag::Short(value)) => Ok(i32::from(*value)),
        Some(_) => Err(FullPlayerError::InvalidFieldType(name)),
    }
}

fn int_field(fields: &[(String, Tag)], name: &'static str) -> Result<Option<i32>, FullPlayerError> {
    match unique_field(fields, name)? {
        None => Ok(None),
        Some(Tag::Int(value)) => Ok(Some(*value)),
        Some(_) => Err(FullPlayerError::InvalidFieldType(name)),
    }
}

fn byte_bool_field(fields: &[(String, Tag)], name: &'static str) -> Result<bool, FullPlayerError> {
    match unique_field(fields, name)? {
        None => Ok(false),
        Some(Tag::Byte(value)) => Ok(*value != 0),
        Some(_) => Err(FullPlayerError::InvalidFieldType(name)),
    }
}

/// Read the unmodeled native player fields from a source `Player` compound.
/// Missing fields get the native reader defaults; a present field of the
/// wrong type, a duplicate, or a partial `SpawnX/Y/Z` triple is an error.
pub fn preserved_unmodeled(player: Option<&Tag>) -> Result<PreservedPlayerFields, FullPlayerError> {
    let Some(fields) = player_fields(player)? else {
        return Ok(PreservedPlayerFields::default());
    };
    let spawn_x = int_field(fields, "SpawnX")?;
    let spawn_y = int_field(fields, "SpawnY")?;
    let spawn_z = int_field(fields, "SpawnZ")?;
    let spawn = match (spawn_x, spawn_y, spawn_z) {
        (None, None, None) => None,
        (Some(x), Some(y), Some(z)) => Some([x, y, z]),
        _ => return Err(FullPlayerError::PartialSpawn),
    };
    Ok(PreservedPlayerFields {
        hurt_time: short_field(fields, "HurtTime")?,
        death_time: short_field(fields, "DeathTime")?,
        attack_time: short_field(fields, "AttackTime")?,
        dimension: int_field(fields, "Dimension")?.unwrap_or_default(),
        sleeping: byte_bool_field(fields, "Sleeping")?,
        sleep_timer: short_field(fields, "SleepTimer")?,
        spawn,
    })
}

/// Read raw armor stacks (slots 100-103) from a source `Player` compound,
/// preserving ids/counts/damages the viewer armor model cannot represent.
/// Main-inventory entries are ignored; malformed armor entries, duplicate
/// fields and duplicate armor slots are errors.
pub fn preserved_armor_stacks(
    player: Option<&Tag>,
) -> Result<Vec<NativeInventoryStack>, FullPlayerError> {
    let Some(fields) = player_fields(player)? else {
        return Ok(Vec::new());
    };
    let Some(inventory) = unique_field(fields, "Inventory")? else {
        return Ok(Vec::new());
    };
    let Tag::List { values, .. } = inventory else {
        return Err(FullPlayerError::InvalidFieldType("Inventory"));
    };
    let mut stacks = Vec::new();
    let mut seen = [false; 4];
    for entry in values {
        let Tag::Compound(stack_fields) = entry else {
            continue;
        };
        let slot = match unique_field(stack_fields, "Slot") {
            Ok(Some(Tag::Byte(slot @ 100..=103))) => *slot,
            _ => continue,
        };
        let index = usize::try_from(slot - 100)
            .map_err(|_| FullPlayerError::InvalidPlayer("armor slot"))?;
        if seen[index] {
            return Err(FullPlayerError::DuplicateField("Inventory"));
        }
        seen[index] = true;
        let get = |name: &'static str| -> Result<i32, FullPlayerError> {
            match unique_field(stack_fields, name)? {
                Some(Tag::Short(value)) => Ok(i32::from(*value)),
                Some(Tag::Byte(value)) => Ok(i32::from(*value)),
                _ => Err(FullPlayerError::InvalidPlayer("armor stack field")),
            }
        };
        stacks.push(NativeInventoryStack {
            slot: i32::from(slot),
            id: get("id")?,
            count: get("Count")?,
            damage: get("Damage")?,
        });
    }
    Ok(stacks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        items::ItemStack,
        save::{named_tag_sha256, native_player_tag},
    };

    fn live_player() -> ViewerLivePlayer {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(1, 5, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(35, Some(ItemStack::new(17, 2, 3).unwrap()))
            .unwrap();
        ViewerLivePlayer {
            saved_pos: [-9.0, 66.62000000476837, -5.0],
            motion: [0.0, 0.0, 0.0],
            rotation: [45.0, -20.0],
            fall_distance: 0.0,
            fire: -80,
            air: 321,
            on_ground: true,
            health: 17,
            hurt_time: 3,
            death_time: 0,
            attack_time: 2,
            inventory,
            armor_stacks: armor_stacks_from_pieces(&[
                ArmorPiece::new(298, 7),
                None,
                None,
                ArmorPiece::new(314, 0),
            ]),
            dimension: 0,
            sleeping: false,
            sleep_timer: 0,
            spawn: Some([10, 65, 20]),
        }
    }

    #[test]
    fn live_state_builds_native_player_with_armor_after_main() {
        let state = live_player().native_state().unwrap();
        let tag = native_player_tag(&state).unwrap();
        let Tag::Compound(fields) = &tag else {
            panic!("player compound");
        };
        let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
        // Fresh insertion order is the native gs.d order; the HashMap-order
        // writer only affects encoded bytes, not this tree.
        assert_eq!(
            names,
            [
                "Pos",
                "Motion",
                "Rotation",
                "FallDistance",
                "Fire",
                "Air",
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
            ]
        );
        let Tag::List { values, .. } = &fields[11].1 else {
            panic!("Inventory list");
        };
        let slots: Vec<i8> = values
            .iter()
            .map(|stack| {
                let Tag::Compound(stack_fields) = stack else {
                    panic!("stack");
                };
                match stack_fields.iter().find(|(n, _)| n == "Slot").unwrap().1 {
                    Tag::Byte(slot) => slot,
                    _ => panic!("Slot byte"),
                }
            })
            .collect();
        assert_eq!(slots, vec![0, 35, 100, 103]);
    }

    #[test]
    fn corpus_player_state_matches_pinned_native_bytes() {
        // The SAVE-002 `player` corpus row through the live-state converter.
        let mut live = live_player();
        live.saved_pos = [
            f64::from_bits(0xc022_0000_0000_0000),
            f64::from_bits(0x4050_a7ae_1480_0000),
            f64::from_bits(0xc014_0000_0000_0000),
        ];
        live.rotation = [f32::from_bits(0x4236_0000), f32::from_bits(0xc144_0000)];
        live.motion = [
            f64::from_bits(0xbfc0_0000_0000_0000),
            f64::from_bits(0xbfd0_0000_0000_0000),
            f64::from_bits(0x3fb0_0000_0000_0000),
        ];
        live.fall_distance = f32::from_bits(0x3fc0_0000);
        live.hurt_time = 3;
        live.death_time = 0;
        live.attack_time = 2;
        live.armor_stacks = vec![
            NativeInventoryStack {
                slot: 100,
                id: 298,
                count: 1,
                damage: 7,
            },
            NativeInventoryStack {
                slot: 103,
                id: 314,
                count: 1,
                damage: 0,
            },
        ];
        let state = live.native_state().unwrap();
        assert_eq!(
            named_tag_sha256("Player", &native_player_tag(&state).unwrap()).unwrap(),
            "5bb27ead395e9863ecbf3fafff819d81503913b092584de9d61f21f26e3394a2"
        );
    }

    #[test]
    fn dimension_must_be_overworld_and_values_must_be_finite() {
        let mut live = live_player();
        live.dimension = -1;
        assert!(matches!(
            live.native_state(),
            Err(FullPlayerError::Dimension(-1))
        ));
        let mut live = live_player();
        live.saved_pos[1] = f64::NAN;
        assert!(live.native_state().is_err());
        let mut live = live_player();
        live.motion[0] = f64::INFINITY;
        assert!(live.native_state().is_err());
    }

    #[test]
    fn preserved_fields_and_armor_parse_source_player() {
        let player = Tag::Compound(vec![
            ("HurtTime".into(), Tag::Short(4)),
            ("DeathTime".into(), Tag::Short(5)),
            ("AttackTime".into(), Tag::Short(6)),
            ("Dimension".into(), Tag::Int(0)),
            ("Sleeping".into(), Tag::Byte(1)),
            ("SleepTimer".into(), Tag::Short(42)),
            ("SpawnX".into(), Tag::Int(1)),
            ("SpawnY".into(), Tag::Int(2)),
            ("SpawnZ".into(), Tag::Int(3)),
            ("Score".into(), Tag::Int(99)),
            (
                "Inventory".into(),
                Tag::List {
                    element_type: beta_core::nbt::TagType::Compound,
                    values: vec![
                        Tag::Compound(vec![
                            ("Slot".into(), Tag::Byte(0)),
                            ("id".into(), Tag::Short(1)),
                            ("Count".into(), Tag::Byte(2)),
                            ("Damage".into(), Tag::Short(0)),
                        ]),
                        Tag::Compound(vec![
                            ("Slot".into(), Tag::Byte(102)),
                            ("id".into(), Tag::Short(999)),
                            ("Count".into(), Tag::Byte(1)),
                            ("Damage".into(), Tag::Short(123)),
                        ]),
                    ],
                },
            ),
        ]);
        let preserved = preserved_unmodeled(Some(&player)).unwrap();
        assert_eq!(preserved.hurt_time, 4);
        assert_eq!(preserved.death_time, 5);
        assert_eq!(preserved.attack_time, 6);
        assert!(preserved.sleeping);
        assert_eq!(preserved.sleep_timer, 42);
        assert_eq!(preserved.spawn, Some([1, 2, 3]));
        assert_eq!(
            preserved_armor_stacks(Some(&player)).unwrap(),
            vec![NativeInventoryStack {
                slot: 102,
                id: 999,
                count: 1,
                damage: 123,
            }]
        );
        assert_eq!(
            preserved_unmodeled(None).unwrap(),
            PreservedPlayerFields::default()
        );
        assert!(preserved_armor_stacks(None).unwrap().is_empty());
    }

    #[test]
    fn partial_spawn_and_wrong_types_are_rejected() {
        let partial = Tag::Compound(vec![("SpawnX".into(), Tag::Int(1))]);
        assert!(matches!(
            preserved_unmodeled(Some(&partial)),
            Err(FullPlayerError::PartialSpawn)
        ));
        let wrong = Tag::Compound(vec![("HurtTime".into(), Tag::Int(1))]);
        assert!(preserved_unmodeled(Some(&wrong)).is_err());
        let dup = Tag::Compound(vec![
            ("SleepTimer".into(), Tag::Short(1)),
            ("SleepTimer".into(), Tag::Short(2)),
        ]);
        assert!(preserved_unmodeled(Some(&dup)).is_err());
    }
}
