//! Packet payload encoding/decoding (NET-001-A01).
//!
//! Wire format: one packet-id byte followed by the payload, all big-endian
//! (native `DataInputStream` / `DataOutputStream`), with no length prefix.
//! Strings are a signed `i16` code-unit count followed by UTF-16BE units
//! (`writeShort` + `writeChars`); a negative count or a count above the
//! per-packet maximum is a typed error. `bool8` writes `0`/`1` and reads any
//! nonzero byte as `true`. Floats are written from their raw bits with the
//! native NaN canonicalisation of `writeFloat`/`writeDouble`
//! (`Float.floatToIntBits` / `Double.doubleToLongBits`).
//!
//! Decoding mirrors native `ki.a(DataInputStream, boolean)`: an unknown id
//! or a packet on the wrong side is an error (`Bad packet id N` upstream),
//! while end-of-stream — including a truncated payload — yields `None`
//! instead of an error.

use std::fmt;

use flate2::{Decompress, FlushDecompress, Status};

use crate::packet::{JavaString, Packet};
use crate::registry::{self, RegistryError, Side};

/// Per-packet string maxima in UTF-16 code units (native
/// `ki.a(DataInputStream, max)` call sites).
const LOGIN_USERNAME_MAX: usize = 16;
const PRELOGIN_USERNAME_MAX: usize = 32;
const CHAT_MESSAGE_MAX: usize = 119;
const DISCONNECT_REASON_MAX: usize = 100;

/// Errors from encoding and decoding packets. Every failure path is a typed
/// error; the codec never panics on malformed wire data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    /// The packet id is not in the 57-packet registry.
    UnknownPacketId(u8),
    /// The packet id is registered but not allowed on this side.
    WrongSide { packet_id: u8, side: Side },
    /// The packet id is registered but outside the 21-packet codec scope.
    UnsupportedPacketId(u8),
    /// The input ended before a complete field could be read. At the
    /// stream level this is the native end-of-stream case (`None`).
    Truncated { needed: usize, remaining: usize },
    /// A string length prefix was negative.
    NegativeStringLength { length: i16 },
    /// A string exceeded its per-packet maximum (in code units).
    StringTooLong { length: usize, max: usize },
    /// Chunk compressed length `h` was negative on read (the native code
    /// would allocate `new byte[h]`), or negative on write.
    InvalidChunkLength { length: i32 },
    /// Chunk write with `h > g.len()`: the native `write(g, 0, h)` would
    /// throw `IndexOutOfBoundsException`. This is the preserved native
    /// `h`/`g` inconsistency of packet `0x33`.
    ChunkLengthExceedsData { declared: i32, available: usize },
    /// Multiple-blocks write whose `count` exceeds the positions supplied:
    /// the native loop would index past the array.
    MultipleBlockCountMismatch { count: i32, positions: usize },
    /// The chunk payload is not valid zlib data.
    InflateFailed,
    /// A single-packet decode left trailing bytes unconsumed.
    TrailingBytes { remaining: usize },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnknownPacketId(id) | Self::WrongSide { packet_id: id, .. } => {
                write!(f, "Bad packet id {id}")
            }
            Self::UnsupportedPacketId(id) => {
                write!(
                    f,
                    "packet id {id:#04x} is registered but outside the codec scope"
                )
            }
            Self::Truncated { needed, remaining } => {
                write!(
                    f,
                    "unexpected end of stream: needed {needed} bytes, {remaining} left"
                )
            }
            Self::NegativeStringLength { length } => {
                write!(f, "string length is less than zero: {length}")
            }
            Self::StringTooLong { length, max } => {
                write!(f, "string length {length} exceeds maximum {max}")
            }
            Self::InvalidChunkLength { length } => {
                write!(f, "invalid chunk compressed length {length}")
            }
            Self::ChunkLengthExceedsData {
                declared,
                available,
            } => write!(
                f,
                "chunk compressed length {declared} exceeds available data {available}"
            ),
            Self::MultipleBlockCountMismatch { count, positions } => write!(
                f,
                "multiple-blocks count {count} exceeds {positions} positions"
            ),
            Self::InflateFailed => f.write_str("Bad compressed data format"),
            Self::TrailingBytes { remaining } => {
                write!(f, "{remaining} trailing bytes after packet")
            }
        }
    }
}

impl std::error::Error for CodecError {}

impl From<RegistryError> for CodecError {
    fn from(error: RegistryError) -> Self {
        match error {
            RegistryError::UnknownPacketId(id) => Self::UnknownPacketId(id),
            RegistryError::WrongSide { packet_id, side } => Self::WrongSide { packet_id, side },
        }
    }
}

/// A big-endian cursor over a byte slice, standing in for the native
/// `DataInputStream` in the decoder.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    #[must_use]
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    #[must_use]
    pub fn remaining(&self) -> &'a [u8] {
        &self.data[self.position..]
    }

    #[must_use]
    pub fn remaining_len(&self) -> usize {
        self.data.len() - self.position
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.position >= self.data.len()
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], CodecError> {
        let remaining = self.remaining_len();
        let end = self
            .position
            .checked_add(count)
            .ok_or(CodecError::Truncated {
                needed: count,
                remaining,
            })?;
        if end > self.data.len() {
            return Err(CodecError::Truncated {
                needed: count,
                remaining,
            });
        }
        let slice = &self.data[self.position..end];
        self.position = end;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8, CodecError> {
        Ok(self.read_u8()? as i8)
    }

    /// Reads `count` raw bytes (native `readFully`).
    pub fn read_bytes(&mut self, count: usize) -> Result<&'a [u8], CodecError> {
        self.take(count)
    }

    /// Native `read() != 0`: any nonzero byte is `true`.
    pub fn read_bool8(&mut self) -> Result<bool, CodecError> {
        Ok(self.read_u8()? != 0)
    }

    pub fn read_i16_be(&mut self) -> Result<i16, CodecError> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_u16_be(&mut self) -> Result<u16, CodecError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_i32_be(&mut self) -> Result<i32, CodecError> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn read_i64_be(&mut self) -> Result<i64, CodecError> {
        let bytes = self.take(8)?;
        Ok(i64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    pub fn read_f32_be(&mut self) -> Result<f32, CodecError> {
        Ok(f32::from_bits(self.read_u32_be()?))
    }

    pub fn read_f64_be(&mut self) -> Result<f64, CodecError> {
        Ok(f64::from_bits(self.read_u64_be()?))
    }

    fn read_u32_be(&mut self) -> Result<u32, CodecError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u64_be(&mut self) -> Result<u64, CodecError> {
        let bytes = self.take(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }
}

fn put_i16_be(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Native `writeShort(int)`: only the low 16 bits reach the wire.
fn put_i16_trunc(out: &mut Vec<u8>, value: i32) {
    put_i16_be(out, value as i16);
}

fn put_u16_be(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_i32_be(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_i64_be(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Native `write(int)` / `writeByte(int)`: only the low 8 bits reach the wire.
fn put_u8_trunc(out: &mut Vec<u8>, value: i32) {
    out.push(value as u8);
}

fn put_bool8(out: &mut Vec<u8>, value: bool) {
    out.push(u8::from(value));
}

/// Native `writeFloat`: NaN payloads canonicalise to `0x7fc00000`.
fn put_f32_be(out: &mut Vec<u8>, value: f32) {
    let bits = if value.is_nan() {
        0x7FC0_0000
    } else {
        value.to_bits()
    };
    out.extend_from_slice(&bits.to_be_bytes());
}

/// Native `writeDouble`: NaN payloads canonicalise to `0x7ff8000000000000`.
fn put_f64_be(out: &mut Vec<u8>, value: f64) {
    let bits = if value.is_nan() {
        0x7FF8_0000_0000_0000
    } else {
        value.to_bits()
    };
    out.extend_from_slice(&bits.to_be_bytes());
}

/// Writes a Java string: `writeShort` code-unit count plus UTF-16BE units.
/// The per-packet maximum applies on write as well as on read.
fn write_java_string(out: &mut Vec<u8>, value: &JavaString, max: usize) -> Result<(), CodecError> {
    let length = value.len();
    if length > max {
        return Err(CodecError::StringTooLong { length, max });
    }
    // `max` for every in-scope packet is far below i16::MAX; the cast is
    // exact for every call site in this module.
    put_i16_be(out, length as i16);
    for unit in value.units() {
        put_u16_be(out, *unit);
    }
    Ok(())
}

/// Reads a Java string, rejecting negative lengths and lengths above the
/// per-packet maximum before any code unit is consumed (native order).
fn read_java_string(reader: &mut Reader<'_>, max: usize) -> Result<JavaString, CodecError> {
    let length = reader.read_i16_be()?;
    if length < 0 {
        return Err(CodecError::NegativeStringLength { length });
    }
    let length = usize::try_from(length)
        .map_err(|_| CodecError::NegativeStringLength { length: i16::MIN })?;
    if length > max {
        return Err(CodecError::StringTooLong { length, max });
    }
    let mut units = Vec::with_capacity(length);
    for _ in 0..length {
        units.push(reader.read_u16_be()?);
    }
    Ok(JavaString::new(units))
}

/// Encodes one packet as `id byte + payload`, exactly like native
/// `ki.a(ki, DataOutputStream)`.
pub fn encode_packet(packet: &Packet) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    out.push(packet.id());
    match packet {
        Packet::KeepAlive => {}
        Packet::Login {
            entity_id,
            username,
            seed,
            dimension,
        } => {
            put_i32_be(&mut out, *entity_id);
            write_java_string(&mut out, username, LOGIN_USERNAME_MAX)?;
            put_i64_be(&mut out, *seed);
            out.push(*dimension as u8);
        }
        Packet::PreLogin { username } => {
            write_java_string(&mut out, username, PRELOGIN_USERNAME_MAX)?;
        }
        Packet::Chat { message } => {
            write_java_string(&mut out, message, CHAT_MESSAGE_MAX)?;
        }
        Packet::SetTime { time } => {
            put_i64_be(&mut out, *time);
        }
        Packet::SetEquipment {
            entity_id,
            slot,
            item_id,
            damage,
        } => {
            put_i32_be(&mut out, *entity_id);
            put_i16_trunc(&mut out, *slot);
            put_i16_trunc(&mut out, *item_id);
            put_i16_trunc(&mut out, *damage);
        }
        Packet::SpawnPosition { x, y, z } => {
            put_i32_be(&mut out, *x);
            put_i32_be(&mut out, *y);
            put_i32_be(&mut out, *z);
        }
        Packet::SetHealth { health } => {
            put_i16_trunc(&mut out, *health);
        }
        Packet::Respawn { dimension } => {
            out.push(*dimension as u8);
        }
        Packet::PlayerMovement { on_ground } => {
            put_bool8(&mut out, *on_ground);
        }
        Packet::PlayerPosition {
            x,
            y,
            stance,
            z,
            on_ground,
        } => {
            put_f64_be(&mut out, *x);
            put_f64_be(&mut out, *y);
            put_f64_be(&mut out, *stance);
            put_f64_be(&mut out, *z);
            put_bool8(&mut out, *on_ground);
        }
        Packet::PlayerRotation {
            yaw,
            pitch,
            on_ground,
        } => {
            put_f32_be(&mut out, *yaw);
            put_f32_be(&mut out, *pitch);
            put_bool8(&mut out, *on_ground);
        }
        Packet::PlayerPositionAndRotation {
            x,
            y,
            stance,
            z,
            yaw,
            pitch,
            on_ground,
        } => {
            put_f64_be(&mut out, *x);
            put_f64_be(&mut out, *y);
            put_f64_be(&mut out, *stance);
            put_f64_be(&mut out, *z);
            put_f32_be(&mut out, *yaw);
            put_f32_be(&mut out, *pitch);
            put_bool8(&mut out, *on_ground);
        }
        Packet::MineBlock {
            status,
            x,
            y,
            z,
            face,
        } => {
            put_u8_trunc(&mut out, *status);
            put_i32_be(&mut out, *x);
            put_u8_trunc(&mut out, *y);
            put_i32_be(&mut out, *z);
            put_u8_trunc(&mut out, *face);
        }
        Packet::SetHotbarSlot { slot } => {
            put_i16_trunc(&mut out, *slot);
        }
        Packet::SetChunkVisibility {
            chunk_x,
            chunk_z,
            visible,
        } => {
            put_i32_be(&mut out, *chunk_x);
            put_i32_be(&mut out, *chunk_z);
            put_bool8(&mut out, *visible);
        }
        Packet::Chunk {
            x,
            y,
            z,
            size_x,
            size_y,
            size_z,
            compressed_length,
            compressed_data,
        } => {
            if *compressed_length < 0 {
                return Err(CodecError::InvalidChunkLength {
                    length: *compressed_length,
                });
            }
            let declared = usize::try_from(*compressed_length).map_err(|_| {
                CodecError::InvalidChunkLength {
                    length: *compressed_length,
                }
            })?;
            if declared > compressed_data.len() {
                return Err(CodecError::ChunkLengthExceedsData {
                    declared: *compressed_length,
                    available: compressed_data.len(),
                });
            }
            put_i32_be(&mut out, *x);
            put_i16_trunc(&mut out, *y);
            put_i32_be(&mut out, *z);
            put_u8_trunc(&mut out, size_x.wrapping_sub(1));
            put_u8_trunc(&mut out, size_y.wrapping_sub(1));
            put_u8_trunc(&mut out, size_z.wrapping_sub(1));
            put_i32_be(&mut out, *compressed_length);
            out.extend_from_slice(&compressed_data[..declared]);
        }
        Packet::SetMultipleBlocks {
            x,
            y,
            count,
            positions,
            block_ids,
            metadata,
        } => {
            put_i32_be(&mut out, *x);
            put_i32_be(&mut out, *y);
            put_i16_trunc(&mut out, *count);
            if *count > 0 {
                let wanted = usize::try_from(*count).map_err(|_| {
                    CodecError::MultipleBlockCountMismatch {
                        count: *count,
                        positions: positions.len(),
                    }
                })?;
                if wanted > positions.len() {
                    return Err(CodecError::MultipleBlockCountMismatch {
                        count: *count,
                        positions: positions.len(),
                    });
                }
                for position in positions.iter().take(wanted) {
                    put_i16_be(&mut out, *position);
                }
            }
            // Native `wu` writes both byte arrays whole, not limited to `f`.
            out.extend_from_slice(block_ids);
            out.extend_from_slice(metadata);
        }
        Packet::SetBlock {
            x,
            y,
            z,
            block_id,
            metadata,
        } => {
            put_i32_be(&mut out, *x);
            put_u8_trunc(&mut out, *y);
            put_i32_be(&mut out, *z);
            put_u8_trunc(&mut out, *block_id);
            put_u8_trunc(&mut out, *metadata);
        }
        Packet::CloseContainer { window_id } => {
            put_u8_trunc(&mut out, *window_id);
        }
        Packet::Disconnect { reason } => {
            write_java_string(&mut out, reason, DISCONNECT_REASON_MAX)?;
        }
    }
    Ok(out)
}

/// Inflates `compressed` into a preallocated, zero-filled buffer of
/// `capacity` bytes, mirroring the single native `Inflater.inflate(g)`
/// call: output stops at `capacity`, an incomplete stream yields the bytes
/// produced so far (zero-padded), and corrupt data is the only error.
fn inflate_chunk(compressed: &[u8], capacity: usize) -> Result<Vec<u8>, CodecError> {
    let mut out = vec![0_u8; capacity];
    if capacity == 0 {
        return Ok(out);
    }
    let mut decoder = Decompress::new(true);
    let mut input_offset = 0_usize;
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let out_start = usize::try_from(before_out).map_err(|_| CodecError::InflateFailed)?;
        if out_start >= out.len() {
            break;
        }
        let status = decoder
            .decompress(
                &compressed[input_offset..],
                &mut out[out_start..],
                FlushDecompress::None,
            )
            .map_err(|_| CodecError::InflateFailed)?;
        let consumed =
            usize::try_from(decoder.total_in()).map_err(|_| CodecError::InflateFailed)?;
        if consumed < input_offset || consumed > compressed.len() {
            return Err(CodecError::InflateFailed);
        }
        input_offset = consumed;
        if status == Status::StreamEnd {
            break;
        }
        let progressed = decoder.total_in() != before_in || decoder.total_out() != before_out;
        if !progressed {
            // Needs more input than was supplied (or no input at all):
            // the native call simply returns the partial, zero-padded array.
            break;
        }
        if usize::try_from(decoder.total_out()).unwrap_or(usize::MAX) >= out.len() {
            break;
        }
    }
    Ok(out)
}

fn chunk_capacity(size_x: i32, size_y: i32, size_z: i32) -> Result<usize, CodecError> {
    // Native arithmetic: `new byte[d * e * f * 5 / 2]` on Java ints. Sizes
    // read from the wire are in 1..=256, so this cannot overflow there;
    // checked arithmetic keeps the helper total regardless.
    let mut capacity = 1_usize;
    for size in [size_x, size_y, size_z] {
        let dim =
            usize::try_from(size).map_err(|_| CodecError::InvalidChunkLength { length: size })?;
        capacity = capacity
            .checked_mul(dim)
            .ok_or(CodecError::InvalidChunkLength { length: size })?;
    }
    capacity
        .checked_mul(5)
        .map(|value| value / 2)
        .ok_or(CodecError::InvalidChunkLength { length: size_x })
}

fn decode_payload(reader: &mut Reader<'_>, id: u8) -> Result<Packet, CodecError> {
    let packet = match id {
        0x00 => Packet::KeepAlive,
        0x01 => Packet::Login {
            entity_id: reader.read_i32_be()?,
            username: read_java_string(reader, LOGIN_USERNAME_MAX)?,
            seed: reader.read_i64_be()?,
            dimension: reader.read_i8()?,
        },
        0x02 => Packet::PreLogin {
            username: read_java_string(reader, PRELOGIN_USERNAME_MAX)?,
        },
        0x03 => Packet::Chat {
            message: read_java_string(reader, CHAT_MESSAGE_MAX)?,
        },
        0x04 => Packet::SetTime {
            time: reader.read_i64_be()?,
        },
        0x05 => Packet::SetEquipment {
            entity_id: reader.read_i32_be()?,
            slot: i32::from(reader.read_i16_be()?),
            item_id: i32::from(reader.read_i16_be()?),
            damage: i32::from(reader.read_i16_be()?),
        },
        0x06 => Packet::SpawnPosition {
            x: reader.read_i32_be()?,
            y: reader.read_i32_be()?,
            z: reader.read_i32_be()?,
        },
        0x08 => Packet::SetHealth {
            health: i32::from(reader.read_i16_be()?),
        },
        0x09 => Packet::Respawn {
            dimension: reader.read_i8()?,
        },
        0x0A => Packet::PlayerMovement {
            on_ground: reader.read_bool8()?,
        },
        0x0B => Packet::PlayerPosition {
            x: reader.read_f64_be()?,
            y: reader.read_f64_be()?,
            stance: reader.read_f64_be()?,
            z: reader.read_f64_be()?,
            on_ground: reader.read_bool8()?,
        },
        0x0C => Packet::PlayerRotation {
            yaw: reader.read_f32_be()?,
            pitch: reader.read_f32_be()?,
            on_ground: reader.read_bool8()?,
        },
        0x0D => Packet::PlayerPositionAndRotation {
            x: reader.read_f64_be()?,
            y: reader.read_f64_be()?,
            stance: reader.read_f64_be()?,
            z: reader.read_f64_be()?,
            yaw: reader.read_f32_be()?,
            pitch: reader.read_f32_be()?,
            on_ground: reader.read_bool8()?,
        },
        0x0E => Packet::MineBlock {
            status: i32::from(reader.read_u8()?),
            x: reader.read_i32_be()?,
            y: i32::from(reader.read_u8()?),
            z: reader.read_i32_be()?,
            face: i32::from(reader.read_u8()?),
        },
        0x10 => Packet::SetHotbarSlot {
            slot: i32::from(reader.read_i16_be()?),
        },
        0x32 => Packet::SetChunkVisibility {
            chunk_x: reader.read_i32_be()?,
            chunk_z: reader.read_i32_be()?,
            visible: reader.read_bool8()?,
        },
        0x33 => {
            let x = reader.read_i32_be()?;
            let y = i32::from(reader.read_i16_be()?);
            let z = reader.read_i32_be()?;
            let size_x = i32::from(reader.read_u8()?) + 1;
            let size_y = i32::from(reader.read_u8()?) + 1;
            let size_z = i32::from(reader.read_u8()?) + 1;
            let compressed_length = reader.read_i32_be()?;
            if compressed_length < 0 {
                return Err(CodecError::InvalidChunkLength {
                    length: compressed_length,
                });
            }
            let declared =
                usize::try_from(compressed_length).map_err(|_| CodecError::InvalidChunkLength {
                    length: compressed_length,
                })?;
            let compressed = reader.read_bytes(declared)?.to_vec();
            let capacity = chunk_capacity(size_x, size_y, size_z)?;
            let inflated = inflate_chunk(&compressed, capacity)?;
            Packet::Chunk {
                x,
                y,
                z,
                size_x,
                size_y,
                size_z,
                compressed_length,
                compressed_data: inflated,
            }
        }
        0x34 => {
            let x = reader.read_i32_be()?;
            let y = reader.read_i32_be()?;
            let count = i32::from(reader.read_u16_be()?);
            let amount =
                usize::try_from(count).map_err(|_| CodecError::MultipleBlockCountMismatch {
                    count,
                    positions: 0,
                })?;
            let mut positions = Vec::with_capacity(amount);
            for _ in 0..amount {
                positions.push(reader.read_i16_be()?);
            }
            let block_ids = reader.read_bytes(amount)?.to_vec();
            let metadata = reader.read_bytes(amount)?.to_vec();
            Packet::SetMultipleBlocks {
                x,
                y,
                count,
                positions,
                block_ids,
                metadata,
            }
        }
        0x35 => Packet::SetBlock {
            x: reader.read_i32_be()?,
            y: i32::from(reader.read_u8()?),
            z: reader.read_i32_be()?,
            block_id: i32::from(reader.read_u8()?),
            metadata: i32::from(reader.read_u8()?),
        },
        0x65 => Packet::CloseContainer {
            window_id: i32::from(reader.read_i8()?),
        },
        0xFF => Packet::Disconnect {
            reason: read_java_string(reader, DISCONNECT_REASON_MAX)?,
        },
        other => return Err(CodecError::UnsupportedPacketId(other)),
    };
    Ok(packet)
}

/// Decodes the next packet from `reader`, mirroring native
/// `ki.a(DataInputStream, boolean)`:
///
/// - at end of stream (or with a truncated payload) returns `Ok(None)`;
/// - an unknown id or a packet on the wrong side is a typed error;
/// - a registered id outside the 21-packet scope is
///   [`CodecError::UnsupportedPacketId`].
///
/// On the truncated (`None`) outcome the reader position is restored to
/// the start of the incomplete packet.
pub fn decode_next(reader: &mut Reader<'_>, side: Side) -> Result<Option<Packet>, CodecError> {
    if reader.is_empty() {
        return Ok(None);
    }
    let start = reader.position();
    let id = reader.read_u8()?;
    match registry::validate(id, side) {
        Ok(_) => {}
        Err(error) => return Err(CodecError::from(error)),
    }
    match decode_payload(reader, id) {
        Ok(packet) => Ok(Some(packet)),
        Err(CodecError::Truncated { .. }) => {
            reader.position = start;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Decodes exactly one packet from a complete byte slice. Returns `None`
/// for empty or truncated input; trailing bytes after the packet are an
/// error so callers cannot silently desynchronise a stream.
pub fn decode_packet(data: &[u8], side: Side) -> Result<Option<Packet>, CodecError> {
    let mut reader = Reader::new(data);
    match decode_next(&mut reader, side)? {
        Some(packet) => {
            if reader.is_empty() {
                Ok(Some(packet))
            } else {
                Err(CodecError::TrailingBytes {
                    remaining: reader.remaining_len(),
                })
            }
        }
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{CodecError, Reader, decode_next, decode_packet, encode_packet};
    use crate::packet::{JavaString, Packet};
    use crate::registry::Side;
    use std::io::Write;

    fn zlib_compress(data: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn decode_one(bytes: &[u8], side: Side) -> Packet {
        decode_packet(bytes, side)
            .unwrap()
            .expect("complete packet")
    }

    #[test]
    fn int_truncations_match_native_write_short_and_read_short() {
        // 0x12345 -> 0x2345, 65535 -> -1, -32769 -> 32767.
        let packet = Packet::SetEquipment {
            entity_id: -1,
            slot: 0x12345,
            item_id: 65535,
            damage: -32769,
        };
        let bytes = encode_packet(&packet).unwrap();
        assert_eq!(bytes[0], 0x05);
        assert_eq!(&bytes[5..7], &[0x23, 0x45]);
        assert_eq!(&bytes[7..9], &[0xFF, 0xFF]);
        assert_eq!(&bytes[9..11], &[0x7F, 0xFF]);
        assert_eq!(
            decode_one(&bytes, Side::Clientbound),
            Packet::SetEquipment {
                entity_id: -1,
                slot: 0x2345,
                item_id: -1,
                damage: 32767,
            }
        );

        let health = encode_packet(&Packet::SetHealth { health: 65535 }).unwrap();
        assert_eq!(health, vec![0x08, 0xFF, 0xFF]);
        assert_eq!(
            decode_one(&health, Side::Clientbound),
            Packet::SetHealth { health: -1 }
        );

        let hotbar = encode_packet(&Packet::SetHotbarSlot { slot: 65535 }).unwrap();
        assert_eq!(
            decode_one(&hotbar, Side::Serverbound),
            Packet::SetHotbarSlot { slot: -1 }
        );
    }

    #[test]
    fn byte_truncations_match_native_write_int_and_read_byte() {
        // u8 wire fields: 511 -> 255, 256 -> 0, -1 -> 255, read back unsigned.
        let packet = Packet::MineBlock {
            status: 511,
            x: -100,
            y: 256,
            z: 200,
            face: -1,
        };
        let bytes = encode_packet(&packet).unwrap();
        assert_eq!(bytes[1], 0xFF);
        assert_eq!(bytes[6], 0x00);
        assert_eq!(bytes[bytes.len() - 1], 0xFF);
        assert_eq!(
            decode_one(&bytes, Side::Serverbound),
            Packet::MineBlock {
                status: 255,
                x: -100,
                y: 0,
                z: 200,
                face: 255,
            }
        );

        let set_block = Packet::SetBlock {
            x: -1,
            y: 511,
            z: -64,
            block_id: 256,
            metadata: -1,
        };
        let bytes = encode_packet(&set_block).unwrap();
        assert_eq!(
            decode_one(&bytes, Side::Clientbound),
            Packet::SetBlock {
                x: -1,
                y: 255,
                z: -64,
                block_id: 0,
                metadata: 255,
            }
        );

        // mn.a is a Java int written with writeByte and read sign-extended.
        let close = encode_packet(&Packet::CloseContainer { window_id: 300 }).unwrap();
        assert_eq!(close, vec![0x65, 44]);
        assert_eq!(
            decode_one(&close, Side::Clientbound),
            Packet::CloseContainer { window_id: 44 }
        );
        let close_neg = encode_packet(&Packet::CloseContainer { window_id: -1 }).unwrap();
        assert_eq!(
            decode_one(&close_neg, Side::Clientbound),
            Packet::CloseContainer { window_id: -1 }
        );
    }

    #[test]
    fn bool8_writes_zero_or_one_and_reads_nonzero_as_true() {
        assert_eq!(
            encode_packet(&Packet::PlayerMovement { on_ground: true }).unwrap(),
            vec![0x0A, 0x01]
        );
        assert_eq!(
            encode_packet(&Packet::PlayerMovement { on_ground: false }).unwrap(),
            vec![0x0A, 0x00]
        );
        assert_eq!(
            decode_one(&[0x0A, 0x07], Side::Serverbound),
            Packet::PlayerMovement { on_ground: true }
        );
        assert_eq!(
            decode_one(&[0x0A, 0x00], Side::Serverbound),
            Packet::PlayerMovement { on_ground: false }
        );
    }

    #[test]
    fn floats_use_raw_bits_with_native_nan_canonicalisation() {
        let packet = Packet::PlayerRotation {
            yaw: f32::from_bits(0x7FC0_0001),
            pitch: f32::from_bits(0x8000_0000),
            on_ground: true,
        };
        let bytes = encode_packet(&packet).unwrap();
        // Non-canonical NaN payload canonicalises on write; -0.0 is preserved.
        assert_eq!(&bytes[1..5], &[0x7F, 0xC0, 0x00, 0x00]);
        assert_eq!(&bytes[5..9], &[0x80, 0x00, 0x00, 0x00]);
        let decoded = decode_one(&bytes, Side::Serverbound);
        let Packet::PlayerRotation { yaw, pitch, .. } = decoded else {
            panic!("expected rotation");
        };
        assert_eq!(yaw.to_bits(), 0x7FC0_0000);
        assert_eq!(pitch.to_bits(), 0x8000_0000);

        let pos = Packet::PlayerPosition {
            x: f64::from_bits(0x7FF0_0000_0000_0001),
            y: 64.0,
            stance: 65.62,
            z: -30.25,
            on_ground: true,
        };
        let bytes = encode_packet(&pos).unwrap();
        assert_eq!(&bytes[1..9], &[0x7F, 0xF8, 0, 0, 0, 0, 0, 0]);
        let decoded = decode_one(&bytes, Side::Serverbound);
        let Packet::PlayerPosition { x, .. } = decoded else {
            panic!("expected position");
        };
        assert_eq!(x.to_bits(), 0x7FF8_0000_0000_0000);
    }

    #[test]
    fn strings_keep_surrogates_and_enforce_max_and_negative_length() {
        let units = vec![0x0041_u16, 0xD83D, 0xDE00, 0xD800, 0x0042];
        let packet = Packet::Chat {
            message: JavaString::new(units.clone()),
        };
        let bytes = encode_packet(&packet).unwrap();
        assert_eq!(&bytes[0..3], &[0x03, 0x00, 0x05]);
        assert_eq!(
            decode_one(&bytes, Side::Clientbound),
            Packet::Chat {
                message: JavaString::new(units),
            }
        );

        // 17 code units exceed the login maximum of 16 on write.
        let long_login = Packet::Login {
            entity_id: 0,
            username: JavaString::new(vec![0x61; 17]),
            seed: 0,
            dimension: 0,
        };
        assert_eq!(
            encode_packet(&long_login).unwrap_err(),
            CodecError::StringTooLong {
                length: 17,
                max: 16
            }
        );

        // Negative length prefix on read.
        assert_eq!(
            decode_packet(&[0x03, 0xFF, 0xFF], Side::Clientbound).unwrap_err(),
            CodecError::NegativeStringLength { length: -1 }
        );
        // Length above the chat maximum of 119 is rejected before reading chars.
        assert_eq!(
            decode_packet(&[0x03, 0x00, 0x78], Side::Clientbound).unwrap_err(),
            CodecError::StringTooLong {
                length: 120,
                max: 119
            }
        );
        // Empty string round-trips through the "-" corpus spelling.
        let empty = encode_packet(&Packet::PreLogin {
            username: JavaString::default(),
        })
        .unwrap();
        assert_eq!(empty, vec![0x02, 0x00, 0x00]);
        assert_eq!(
            decode_one(&empty, Side::Serverbound),
            Packet::PreLogin {
                username: JavaString::default(),
            }
        );
    }

    #[test]
    fn unknown_wrong_side_and_unsupported_ids_are_typed_errors() {
        assert_eq!(
            decode_packet(&[0x1A], Side::Clientbound).unwrap_err(),
            CodecError::UnknownPacketId(0x1A)
        );
        // 0x04 hg is clientbound-only.
        let hg = encode_packet(&Packet::SetTime { time: 1 }).unwrap();
        assert_eq!(
            decode_packet(&hg, Side::Serverbound).unwrap_err(),
            CodecError::WrongSide {
                packet_id: 0x04,
                side: Side::Serverbound
            }
        );
        // 0x07 is registered (serverbound-only) but outside the codec scope.
        assert_eq!(
            decode_packet(&[0x07], Side::Serverbound).unwrap_err(),
            CodecError::UnsupportedPacketId(0x07)
        );
    }

    #[test]
    fn truncated_and_empty_inputs_decode_to_none() {
        assert_eq!(decode_packet(&[], Side::Clientbound).unwrap(), None);
        // Chat announces 5 chars, only 1 present.
        assert_eq!(
            decode_packet(&[0x03, 0x00, 0x05, 0x00, 0x41], Side::Clientbound).unwrap(),
            None
        );
        // Truncated fixed-width payload.
        assert_eq!(
            decode_packet(&[0x04, 0x00, 0x01], Side::Clientbound).unwrap(),
            None
        );

        // Stream decoding stops at the incomplete packet and reports None.
        let mut joined = encode_packet(&Packet::SetTime { time: 7 }).unwrap();
        joined.push(0x03);
        joined.extend_from_slice(&[0x00, 0x05, 0x00]);
        let mut reader = Reader::new(&joined);
        assert_eq!(
            decode_next(&mut reader, Side::Clientbound).unwrap(),
            Some(Packet::SetTime { time: 7 })
        );
        assert_eq!(decode_next(&mut reader, Side::Clientbound).unwrap(), None);
    }

    #[test]
    fn stream_decoding_reads_concatenated_packets_until_none() {
        let mut joined = encode_packet(&Packet::SetTime { time: 1 }).unwrap();
        joined.extend_from_slice(
            &encode_packet(&Packet::SpawnPosition { x: 1, y: 2, z: 3 }).unwrap(),
        );
        let mut reader = Reader::new(&joined);
        assert_eq!(
            decode_next(&mut reader, Side::Clientbound).unwrap(),
            Some(Packet::SetTime { time: 1 })
        );
        assert_eq!(
            decode_next(&mut reader, Side::Clientbound).unwrap(),
            Some(Packet::SpawnPosition { x: 1, y: 2, z: 3 })
        );
        assert_eq!(decode_next(&mut reader, Side::Clientbound).unwrap(), None);
    }

    #[test]
    fn multiple_blocks_write_count_positions_and_whole_byte_arrays() {
        let packet = Packet::SetMultipleBlocks {
            x: 10,
            y: 64,
            count: 3,
            positions: vec![1, -2, 300],
            block_ids: vec![1, 2, 3],
            metadata: vec![0xFF, 0x00, 0x80],
        };
        let bytes = encode_packet(&packet).unwrap();
        assert_eq!(decode_one(&bytes, Side::Clientbound), packet);

        // Only the first `count` positions are written; d/e go out whole.
        // (Corpus inputs keep |c| = |d| = |e| = f, but the codec follows
        // the native loops either way.)
        let wider = Packet::SetMultipleBlocks {
            x: 0,
            y: 0,
            count: 1,
            positions: vec![7, 8, 9],
            block_ids: vec![10, 11],
            metadata: vec![20, 21],
        };
        let bytes = encode_packet(&wider).unwrap();
        // Decoding reads only `count` entries from each array in stream
        // order, so it consumes 10 (d[0]) and 11 (d[1], read as e[0]) and
        // leaves the real e bytes in the stream for the next packet.
        let mut reader = Reader::new(&bytes);
        assert_eq!(
            decode_next(&mut reader, Side::Clientbound).unwrap(),
            Some(Packet::SetMultipleBlocks {
                x: 0,
                y: 0,
                count: 1,
                positions: vec![7],
                block_ids: vec![10],
                metadata: vec![11],
            })
        );
        assert_eq!(reader.remaining(), &[20_u8, 21_u8][..]);

        // count beyond the positions supplied is a typed error, not a panic.
        let short = Packet::SetMultipleBlocks {
            x: 0,
            y: 0,
            count: 5,
            positions: vec![1, 2, 3],
            block_ids: Vec::new(),
            metadata: Vec::new(),
        };
        assert_eq!(
            encode_packet(&short).unwrap_err(),
            CodecError::MultipleBlockCountMismatch {
                count: 5,
                positions: 3
            }
        );
    }

    #[test]
    fn chunk_inflate_zero_pads_to_capacity_and_preserves_h_g_inconsistency() {
        // zlib("hello"), capacity 2*2*2*5/2 = 20.
        let compressed = zlib_compress(b"hello");
        let packet = Packet::Chunk {
            x: 1,
            y: 0x12345,
            z: 2,
            size_x: 2,
            size_y: 2,
            size_z: 2,
            compressed_length: compressed.len() as i32,
            compressed_data: compressed.clone(),
        };
        let bytes = encode_packet(&packet).unwrap();
        // y truncates through writeShort.
        assert_eq!(&bytes[5..7], &[0x23, 0x45]);
        let decoded = decode_one(&bytes, Side::Clientbound);
        let Packet::Chunk {
            y,
            compressed_length,
            compressed_data,
            ..
        } = &decoded
        else {
            panic!("expected chunk");
        };
        assert_eq!(*y, 0x2345);
        assert_eq!(*compressed_length, compressed.len() as i32);
        assert_eq!(compressed_data.len(), 20);
        assert_eq!(&compressed_data[..5], b"hello");
        assert!(compressed_data[5..].iter().all(|&byte| byte == 0));

        // Writing the decoded packet emits g[0..h]: with h <= capacity this
        // succeeds but writes inflated bytes in place of the original
        // compressed stream (the native non-round-trip behaviour).
        let reencoded = encode_packet(&decoded).unwrap();
        assert_eq!(&reencoded[18..23], b"hello");

        // When h > inflated capacity, re-encoding the decoded packet is a
        // typed error, never a panic (sizes 1x1x1 -> capacity 2, h = 10).
        let tiny_hex = "78da6364020000060004";
        let tiny_compressed: Vec<u8> = (0..tiny_hex.len() / 2)
            .map(|i| u8::from_str_radix(&tiny_hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let tiny = Packet::Chunk {
            x: 0,
            y: 0,
            z: 0,
            size_x: 1,
            size_y: 1,
            size_z: 1,
            compressed_length: tiny_compressed.len() as i32,
            compressed_data: tiny_compressed,
        };
        let bytes = encode_packet(&tiny).unwrap();
        let decoded_tiny = decode_one(&bytes, Side::Clientbound);
        let Packet::Chunk {
            compressed_length,
            compressed_data,
            ..
        } = &decoded_tiny
        else {
            panic!("expected chunk");
        };
        assert_eq!(*compressed_length, 10);
        assert_eq!(compressed_data.as_slice(), &[1, 2]);
        assert_eq!(
            encode_packet(&decoded_tiny).unwrap_err(),
            CodecError::ChunkLengthExceedsData {
                declared: 10,
                available: 2
            }
        );

        // Direct construction with h > g.len() errors the same way.
        let bad = Packet::Chunk {
            x: 0,
            y: 0,
            z: 0,
            size_x: 1,
            size_y: 1,
            size_z: 1,
            compressed_length: 10,
            compressed_data: vec![1, 2, 3],
        };
        assert_eq!(
            encode_packet(&bad).unwrap_err(),
            CodecError::ChunkLengthExceedsData {
                declared: 10,
                available: 3
            }
        );
    }

    #[test]
    fn chunk_bad_zlib_and_negative_length_are_typed_errors() {
        // id, x=0, y=64, z=0, sizes 1/1/1 (bytes 0,0,0), h=4, deadbeef.
        let mut raw = vec![0x33_u8];
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&64_i16.to_be_bytes());
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&[0, 0, 0]);
        raw.extend_from_slice(&4_i32.to_be_bytes());
        raw.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(
            decode_packet(&raw, Side::Clientbound).unwrap_err(),
            CodecError::InflateFailed
        );

        // Negative h.
        let mut raw = vec![0x33_u8];
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&0_i16.to_be_bytes());
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&[0, 0, 0]);
        raw.extend_from_slice(&(-1_i32).to_be_bytes());
        assert_eq!(
            decode_packet(&raw, Side::Clientbound).unwrap_err(),
            CodecError::InvalidChunkLength { length: -1 }
        );

        // Truncated compressed payload is end-of-stream, not an error.
        let mut raw = vec![0x33_u8];
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&0_i16.to_be_bytes());
        raw.extend_from_slice(&0_i32.to_be_bytes());
        raw.extend_from_slice(&[0, 0, 0]);
        raw.extend_from_slice(&4_i32.to_be_bytes());
        raw.extend_from_slice(&[0x78]);
        assert_eq!(decode_packet(&raw, Side::Clientbound).unwrap(), None);
    }

    #[test]
    fn chunk_truncated_zlib_stream_yields_partial_inflate_like_native() {
        // Valid zlib prefix with the Adler-32 trailer cut off: the native
        // single inflate() call returns the bytes produced so far.
        let mut compressed = zlib_compress(b"hello");
        compressed.truncate(compressed.len() - 2);
        let packet = Packet::Chunk {
            x: 0,
            y: 0,
            z: 0,
            size_x: 2,
            size_y: 2,
            size_z: 2,
            compressed_length: compressed.len() as i32,
            compressed_data: compressed,
        };
        let bytes = encode_packet(&packet).unwrap();
        let decoded = decode_one(&bytes, Side::Clientbound);
        let Packet::Chunk {
            compressed_data, ..
        } = decoded
        else {
            panic!("expected chunk");
        };
        assert_eq!(&compressed_data[..5], b"hello");
        assert!(compressed_data[5..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn every_in_scope_packet_round_trips_through_its_own_side() {
        let cases: Vec<(Packet, Side)> = vec![
            (Packet::KeepAlive, Side::Clientbound),
            (
                Packet::Login {
                    entity_id: 123456,
                    username: JavaString::from("Steve"),
                    seed: -42,
                    dimension: -1,
                },
                Side::Clientbound,
            ),
            (
                Packet::PreLogin {
                    username: JavaString::from("Player1"),
                },
                Side::Serverbound,
            ),
            (
                Packet::Chat {
                    message: JavaString::from("Hello, Beta!"),
                },
                Side::Clientbound,
            ),
            (
                Packet::SetTime {
                    time: 1234567890123,
                },
                Side::Clientbound,
            ),
            (
                Packet::SpawnPosition {
                    x: 100,
                    y: 64,
                    z: -200,
                },
                Side::Clientbound,
            ),
            (Packet::Respawn { dimension: -1 }, Side::Clientbound),
            (
                Packet::PlayerMovement { on_ground: true },
                Side::Serverbound,
            ),
            (
                Packet::SetChunkVisibility {
                    chunk_x: 5,
                    chunk_z: -7,
                    visible: true,
                },
                Side::Clientbound,
            ),
            (
                Packet::Disconnect {
                    reason: JavaString::from("Disconnected"),
                },
                Side::Clientbound,
            ),
        ];
        for (packet, side) in cases {
            let bytes = encode_packet(&packet).unwrap();
            assert_eq!(bytes[0], packet.id());
            assert_eq!(decode_one(&bytes, side), packet);
        }
    }
}
