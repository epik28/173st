//! Packet definitions for the 21 in-scope Beta 1.7.3 packets (NET-001-A01).
//!
//! Field types mirror the native Java field types, not just the wire types:
//! fields the client stores as Java `int` but writes truncated (`writeShort`,
//! `writeByte`, or `DataOutputStream.write(int)`) stay `i32` here, so the
//! pre-truncation value is preserved at construction and the codec performs
//! the exact native truncation/extension (`0x12345 -> 0x2345`,
//! `65535 -> -1`). Fields the client stores as Java `byte` are `i8`.
//! Floats are stored as Rust `f32`/`f64` values but are only ever compared
//! and rendered through their raw bits.

/// A Java `String` as written by `DataOutputStream.writeChars`: a sequence of
/// UTF-16 code units. Surrogate pairs and lone surrogates are preserved
/// verbatim; no scalar-value validation is performed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JavaString {
    units: Vec<u16>,
}

impl JavaString {
    /// Creates a Java string from raw UTF-16 code units.
    #[must_use]
    pub fn new(units: Vec<u16>) -> Self {
        Self { units }
    }

    /// The raw UTF-16 code units, in wire order.
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    /// Number of UTF-16 code units (the native `String.length()`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.units.len()
    }

    /// Whether there are no code units.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// Appends one UTF-16 code unit (which may be a lone surrogate).
    pub fn push(&mut self, unit: u16) {
        self.units.push(unit);
    }
}

impl From<&str> for JavaString {
    fn from(value: &str) -> Self {
        Self {
            units: value.encode_utf16().collect(),
        }
    }
}

impl From<String> for JavaString {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<Vec<u16>> for JavaString {
    fn from(units: Vec<u16>) -> Self {
        Self::new(units)
    }
}

/// One of the 21 in-scope packets. The remaining 36 registered packets have
/// no representation here; decoding one is a typed
/// [`crate::codec::CodecError::UnsupportedPacketId`], never a panic.
#[derive(Debug, Clone, PartialEq)]
pub enum Packet {
    /// `0x00 lz` Keep Alive (bidirectional, empty payload).
    KeepAlive,
    /// `0x01 nz` Login. `dimension` is a Java `byte`.
    Login {
        entity_id: i32,
        username: JavaString,
        seed: i64,
        dimension: i8,
    },
    /// `0x02 mp` Pre-Login.
    PreLogin { username: JavaString },
    /// `0x03 pe` Chat.
    Chat { message: JavaString },
    /// `0x04 hg` Set Time.
    SetTime { time: i64 },
    /// `0x05 s` Set Equipment. `slot`, `item_id` and `damage` are Java
    /// `int` fields written with `writeShort`, so they truncate on the wire.
    SetEquipment {
        entity_id: i32,
        slot: i32,
        item_id: i32,
        damage: i32,
    },
    /// `0x06 rc` Spawn Position.
    SpawnPosition { x: i32, y: i32, z: i32 },
    /// `0x08 eu` Set Health. The Java field is an `int` written with
    /// `writeShort` and read with `readShort` (pinned bytecode; the card
    /// table's `i32` listing is superseded by `provenance.json`).
    SetHealth { health: i32 },
    /// `0x09 ox` Respawn. `dimension` is a Java `byte`.
    Respawn { dimension: i8 },
    /// `0x0A ig` Player Movement. Only `g` is on the wire.
    PlayerMovement { on_ground: bool },
    /// `0x0B af` Player Position. Wire order is `a, b, d, c, g`
    /// (x, y, stance, z, on_ground).
    PlayerPosition {
        x: f64,
        y: f64,
        stance: f64,
        z: f64,
        on_ground: bool,
    },
    /// `0x0C vh` Player Rotation.
    PlayerRotation {
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x0D ev` Player Position and Rotation. Wire order is
    /// `a, b, d, c, e, f, g`.
    PlayerPositionAndRotation {
        x: f64,
        y: f64,
        stance: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x0E jv` Mine Block. Wire order is `e, a, b, c, d`; the `u8` fields
    /// are Java `int` fields written with `write(int)` (low byte) and read
    /// as unsigned bytes.
    MineBlock {
        status: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
    },
    /// `0x10 ho` Set Hotbar Slot. Java `int` written with `writeShort`.
    SetHotbarSlot { slot: i32 },
    /// `0x32 se` Set Chunk Visibility.
    SetChunkVisibility {
        chunk_x: i32,
        chunk_z: i32,
        visible: bool,
    },
    /// `0x33 ef` Chunk. `size_x/size_y/size_z` are the native `d/e/f`
    /// fields (written as `value - 1` unsigned bytes, read back `+ 1`).
    /// `compressed_length` is the private native `h`: on write the codec
    /// emits `compressed_data[0..h]` exactly like the client, so a packet
    /// decoded from the wire (where `compressed_data` holds the inflated,
    /// zero-padded bytes) re-encodes only when `h <= compressed_data.len()`
    /// and is a typed error otherwise. Compression is never performed:
    /// `compressed_data` stays opaque on write.
    Chunk {
        x: i32,
        y: i32,
        z: i32,
        size_x: i32,
        size_y: i32,
        size_z: i32,
        compressed_length: i32,
        compressed_data: Vec<u8>,
    },
    /// `0x34 wu` Set Multiple Blocks. `count` is the native `f` (Java
    /// `int`, written with `writeShort`, read as `readShort() & 0xffff`).
    /// On write only the first `count` entries of `positions` are emitted,
    /// while `block_ids` and `metadata` are written whole, exactly like
    /// the native `wu.a(DataOutputStream)`.
    SetMultipleBlocks {
        x: i32,
        y: i32,
        count: i32,
        positions: Vec<i16>,
        block_ids: Vec<u8>,
        metadata: Vec<u8>,
    },
    /// `0x35 tv` Set Block. The `u8` fields are Java `int` fields written
    /// with `write(int)` and read as unsigned bytes.
    SetBlock {
        x: i32,
        y: i32,
        z: i32,
        block_id: i32,
        metadata: i32,
    },
    /// `0x65 mn` Close Container. Java `int` written with `writeByte`,
    /// read with `readByte` (sign-extended back into the `int` field).
    CloseContainer { window_id: i32 },
    /// `0xFF yr` Disconnect.
    Disconnect { reason: JavaString },
}

impl Packet {
    /// The one-byte packet id (`ki.c()` in the client).
    #[must_use]
    pub const fn id(&self) -> u8 {
        match self {
            Self::KeepAlive => 0x00,
            Self::Login { .. } => 0x01,
            Self::PreLogin { .. } => 0x02,
            Self::Chat { .. } => 0x03,
            Self::SetTime { .. } => 0x04,
            Self::SetEquipment { .. } => 0x05,
            Self::SpawnPosition { .. } => 0x06,
            Self::SetHealth { .. } => 0x08,
            Self::Respawn { .. } => 0x09,
            Self::PlayerMovement { .. } => 0x0A,
            Self::PlayerPosition { .. } => 0x0B,
            Self::PlayerRotation { .. } => 0x0C,
            Self::PlayerPositionAndRotation { .. } => 0x0D,
            Self::MineBlock { .. } => 0x0E,
            Self::SetHotbarSlot { .. } => 0x10,
            Self::SetChunkVisibility { .. } => 0x32,
            Self::Chunk { .. } => 0x33,
            Self::SetMultipleBlocks { .. } => 0x34,
            Self::SetBlock { .. } => 0x35,
            Self::CloseContainer { .. } => 0x65,
            Self::Disconnect { .. } => 0xFF,
        }
    }

    /// The native (obfuscated) class name for this packet's id.
    #[must_use]
    pub const fn class_name(&self) -> &'static str {
        match self {
            Self::KeepAlive => "lz",
            Self::Login { .. } => "nz",
            Self::PreLogin { .. } => "mp",
            Self::Chat { .. } => "pe",
            Self::SetTime { .. } => "hg",
            Self::SetEquipment { .. } => "s",
            Self::SpawnPosition { .. } => "rc",
            Self::SetHealth { .. } => "eu",
            Self::Respawn { .. } => "ox",
            Self::PlayerMovement { .. } => "ig",
            Self::PlayerPosition { .. } => "af",
            Self::PlayerRotation { .. } => "vh",
            Self::PlayerPositionAndRotation { .. } => "ev",
            Self::MineBlock { .. } => "jv",
            Self::SetHotbarSlot { .. } => "ho",
            Self::SetChunkVisibility { .. } => "se",
            Self::Chunk { .. } => "ef",
            Self::SetMultipleBlocks { .. } => "wu",
            Self::SetBlock { .. } => "tv",
            Self::CloseContainer { .. } => "mn",
            Self::Disconnect { .. } => "yr",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{JavaString, Packet};

    #[test]
    fn java_string_keeps_utf16_code_units_verbatim() {
        // 'A', surrogate pair U+1F600, lone high surrogate, 'B'.
        let value = JavaString::new(vec![0x0041, 0xD83D, 0xDE00, 0xD800, 0x0042]);
        assert_eq!(value.len(), 5);
        assert!(!value.is_empty());
        assert_eq!(value.units(), &[0x0041, 0xD83D, 0xDE00, 0xD800, 0x0042]);
        assert_eq!(
            JavaString::from("Steve").units(),
            &[0x53, 0x74, 0x65, 0x76, 0x65]
        );
        assert!(JavaString::default().is_empty());
    }

    #[test]
    fn packet_ids_and_class_names_match_the_registry_scope() {
        let packets: [(Packet, u8, &str); 5] = [
            (
                Packet::Login {
                    entity_id: 1,
                    username: JavaString::from("Steve"),
                    seed: -42,
                    dimension: -1,
                },
                0x01,
                "nz",
            ),
            (Packet::KeepAlive, 0x00, "lz"),
            (
                Packet::Chunk {
                    x: 0,
                    y: 0,
                    z: 0,
                    size_x: 1,
                    size_y: 1,
                    size_z: 1,
                    compressed_length: 0,
                    compressed_data: Vec::new(),
                },
                0x33,
                "ef",
            ),
            (
                Packet::SetMultipleBlocks {
                    x: 0,
                    y: 0,
                    count: 0,
                    positions: Vec::new(),
                    block_ids: Vec::new(),
                    metadata: Vec::new(),
                },
                0x34,
                "wu",
            ),
            (
                Packet::Disconnect {
                    reason: JavaString::default(),
                },
                0xFF,
                "yr",
            ),
        ];
        for (packet, id, class) in packets {
            assert_eq!(packet.id(), id);
            assert_eq!(packet.class_name(), class);
        }
    }
}
