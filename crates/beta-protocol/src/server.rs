//! Server-side connection core for Minecraft Beta 1.7.3 (NET-002-A01).
//!
//! Beta 1.7.3 has no dedicated server classes in the pinned client JAR, so the
//! native reference is the client transport `pf` (NetworkManager) plus the
//! packet contract (`ki`/`ti`) and the client join handlers (`nb`, `mm`,
//! `uv`, `fd`, `lm`, `gg`). This module keeps that shape on the server side:
//!
//! - [`Server`] owns a `TcpListener` and bounds the number of live
//!   connections ([`ServerConfig::max_connections`]).
//! - [`ServerConnection`] runs one bounded reader thread (decoding with
//!   [`Side::Serverbound`]) and one bounded writer thread (encoding through
//!   [`encode_packet`]), mirroring the native `xj`/`xl` threads over `pf`'s
//!   queues. Both queues are bounded, so a slow peer applies backpressure
//!   instead of growing memory.
//! - [`ServerConnection::tick`] drains at most 100 packets (native `pf.b`),
//!   drives `Handshaking -> LoggingIn -> Playing -> Closed`, times out after
//!   1200 ticks without incoming packets and drains the bounded join queue
//!   only as far as the outgoing queue allows.
//!
//! The socket read timeout is the native 30 s (`Socket.setSoTimeout(30000)`);
//! a partial packet may occupy at most 1 MiB (native `pf.b` disconnects above
//! `x > 1048576`).
//!
//! # Documented adaptations (not native parity)
//!
//! - There is no server JAR and no `NetServerHandler`: the join content is
//!   derived from the client contract (`nb.a(nz)` plus the chunk handlers),
//!   not from an original server.
//! - Online-mode authentication does not exist here: `mp` is always answered
//!   with `mp("-")`.
//! - A registered packet that is on the wrong side, unknown, or outside the
//!   21-packet codec scope is answered with a bounded `0xFF yr` reason (when
//!   the outgoing queue allows) and the connection is closed. The native
//!   client instead disconnects itself after an `IOException("Bad packet
//!   id N")`; the reason text mirrors that message.
//! - The native traffic class (`setTrafficClass(24)`) is not applied: the
//!   standard library exposes no portable traffic-class option.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::codec::{CodecError, Reader, decode_next, encode_packet};
use crate::packet::{JavaString, Packet};
use crate::registry::Side;

pub use crate::connection::PlayerState;

/// Native socket read timeout (`Socket.setSoTimeout(30000)`).
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum bytes a partially decoded packet may occupy (native `pf.b`
/// disconnects above 1 MiB of queued packet bytes).
pub const MAX_READ_BUFFER: usize = 1024 * 1024;

/// Native `pf.b` dispatches at most 100 incoming packets per game tick.
pub const MAX_DISPATCHES_PER_TICK: usize = 100;

/// Native idle limit: 1200 ticks without incoming packets.
pub const IDLE_TIMEOUT_TICKS: u32 = 1200;

/// Default capacity of the reader -> game-loop packet queue.
pub const DEFAULT_INCOMING_CAPACITY: usize = 256;

/// Default capacity of the game-loop -> writer packet queue.
pub const DEFAULT_OUTGOING_CAPACITY: usize = 64;

/// Default number of simultaneously live connections accepted by [`Server`].
pub const DEFAULT_MAX_CONNECTIONS: usize = 32;

/// Default chunk radius sent on join.
pub const DEFAULT_VIEW_RADIUS: i32 = 10;

/// Upper bound on [`ServerConfig::view_radius`] to keep the join bounded.
pub const MAX_VIEW_RADIUS: i32 = 32;

/// Default capacity of the join packet queue.
pub const DEFAULT_JOIN_QUEUE_CAPACITY: usize = 2048;

/// Poll interval of the blocking [`Server::accept`] loop.
pub const ACCEPT_POLL: Duration = Duration::from_millis(10);

/// Width of one chunk column in blocks.
pub const CHUNK_WIDTH: usize = 16;

/// Height of one chunk column in blocks.
pub const CHUNK_HEIGHT: usize = 128;

/// Depth of one chunk column in blocks.
pub const CHUNK_DEPTH: usize = 16;

/// Number of blocks in one column (32768).
pub const CHUNK_BLOCKS: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;

/// Length of one nibble array of a column (16384).
pub const CHUNK_NIBBLES: usize = CHUNK_BLOCKS / 2;

/// Length of the native `ef` payload of a full column (81920).
pub const CHUNK_PAYLOAD: usize = CHUNK_BLOCKS + 3 * CHUNK_NIBBLES;

/// Height of one chunk section (16).
pub const SECTION_HEIGHT: usize = 16;

/// Number of sections in one column (8).
pub const SECTION_COUNT: usize = CHUNK_HEIGHT / SECTION_HEIGHT;

/// Number of blocks in one section (4096).
pub const SECTION_BLOCKS: usize = SECTION_HEIGHT * SECTION_HEIGHT * SECTION_HEIGHT;

/// Length of one nibble array of a section (2048).
pub const SECTION_NIBBLES: usize = SECTION_BLOCKS / 2;

/// Length of the native `ef` payload of one section (10240).
pub const SECTION_PAYLOAD: usize = SECTION_BLOCKS + 3 * SECTION_NIBBLES;

/// Health sent in the join `eu` packet (full vanilla health).
pub const JOIN_HEALTH: i32 = 20;

/// Spawn/time packets sent on join: `hg` time value.
pub const JOIN_TIME: i64 = 0;

/// Server connection states, in protocol order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    /// Waiting for the client's `mp` pre-login packet.
    Handshaking,
    /// `mp` answered; waiting for the client's `nz` login packet.
    LoggingIn,
    /// `nz` answered and the join queue is being delivered.
    Playing,
    /// The connection was closed locally or by the peer.
    Closed,
}

/// One decoded server-side event.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerEvent {
    /// A serverbound packet was dispatched in wire order. `0x00 lz` is
    /// consumed without an event, exactly like native `lz.a(ti)` (a no-op).
    Packet(Packet),
    /// The peer sent `0xFF yr`; the connection is closed afterwards.
    Disconnect { reason: JavaString },
    /// The peer closed the stream.
    EndOfStream,
}

/// Typed failures of the server connection loop.
#[derive(Debug)]
pub enum ServerError {
    /// Socket I/O failure, including the 30 s read timeout.
    Io(io::Error),
    /// Malformed packet from the peer.
    Codec(CodecError),
    /// The world source failed while building the join sequence.
    World(WorldSourceError),
    /// The peer sent an unregistered packet id.
    UnknownPacketId(u8),
    /// The peer sent a registered packet on the serverbound side.
    WrongSide { packet_id: u8, side: Side },
    /// The peer sent a registered packet outside the 21-packet codec.
    UnsupportedPacketId(u8),
    /// The packet is valid but not accepted in the current state.
    UnexpectedPacket { state: ServerState, packet_id: u8 },
    /// The bounded outgoing packet queue is full.
    OutgoingBufferFull,
    /// The bounded join queue is full.
    JoinQueueFull { capacity: usize },
    /// The compressed chunk packet does not fit the native `int` length.
    ChunkTooLarge { length: usize },
    /// A partial packet grew beyond the configured read buffer.
    ReadBufferOverflow { limit: usize },
    /// The socket read timed out (native `SocketTimeoutException`).
    ReadTimeout,
    /// No incoming packet arrived within the configured tick budget.
    IdleTimeout { ticks: u32 },
    /// [`ServerConfig::max_connections`] is reached.
    ConnectionLimit { max: usize },
    /// The connection is already closed.
    Closed,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "socket error: {error}"),
            Self::Codec(error) => write!(f, "protocol error: {error}"),
            Self::World(error) => write!(f, "world source error: {error}"),
            Self::UnknownPacketId(id) => write!(f, "unknown packet id {id}"),
            Self::WrongSide { packet_id, side } => {
                write!(f, "packet {packet_id} is not allowed on the {side} side")
            }
            Self::UnsupportedPacketId(id) => {
                write!(f, "packet id {id:#04x} is registered but unsupported")
            }
            Self::UnexpectedPacket { state, packet_id } => {
                write!(f, "unexpected packet {packet_id:#04x} in state {state:?}")
            }
            Self::OutgoingBufferFull => f.write_str("outgoing packet buffer is full"),
            Self::JoinQueueFull { capacity } => {
                write!(f, "join packet queue is full ({capacity} packets)")
            }
            Self::ChunkTooLarge { length } => {
                write!(f, "compressed chunk payload is too large ({length} bytes)")
            }
            Self::ReadBufferOverflow { limit } => {
                write!(f, "incoming packet exceeds the {limit}-byte read buffer")
            }
            Self::ReadTimeout => f.write_str("socket read timed out"),
            Self::IdleTimeout { ticks } => {
                write!(f, "no incoming packet for {ticks} ticks")
            }
            Self::ConnectionLimit { max } => {
                write!(f, "connection limit reached ({max})")
            }
            Self::Closed => f.write_str("connection is closed"),
        }
    }
}

impl std::error::Error for ServerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Codec(error) => Some(error),
            Self::World(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ServerError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<CodecError> for ServerError {
    fn from(error: CodecError) -> Self {
        Self::Codec(error)
    }
}

impl From<WorldSourceError> for ServerError {
    fn from(error: WorldSourceError) -> Self {
        Self::World(error)
    }
}

impl ServerError {
    /// Native key the client applies to an `IOException` disconnect
    /// (`pf.a(new IOException("Bad packet id N"))`).
    pub const DISCONNECT_KEY: &'static str = "disconnect.genericReason";

    /// The bounded `0xFF yr` reason sent for this error, if any.
    ///
    /// Only protocol violations get a reason; transport and capacity errors
    /// close the connection silently.
    #[must_use]
    pub fn disconnect_reason(&self) -> Option<JavaString> {
        let packet_id = match self {
            Self::UnknownPacketId(id)
            | Self::UnsupportedPacketId(id)
            | Self::WrongSide { packet_id: id, .. }
            | Self::UnexpectedPacket { packet_id: id, .. } => *id,
            _ => return None,
        };
        // Well below the 100-code-unit `yr` maximum for every u8 id.
        Some(JavaString::from(format!(
            "Internal exception: java.io.IOException: Bad packet id {packet_id}"
        )))
    }
}

/// Typed failures of a [`WorldSource`] or of chunk data construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldSourceError {
    /// The world provider failed (I/O, parse, missing data, ...).
    Source(String),
    /// One of the four native arrays has the wrong length.
    InvalidLength { expected: usize, actual: usize },
    /// A local coordinate is outside the chunk bounds.
    InvalidCoordinate,
    /// A nibble value exceeds 15.
    InvalidNibble { value: u8 },
    /// A region description is invalid (negative or outside the column).
    InvalidRegion,
    /// The `ef` payload length does not match its dimensions.
    InvalidPayload { expected: usize, actual: usize },
}

impl fmt::Display for WorldSourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(message) => f.write_str(message),
            Self::InvalidLength { expected, actual } => {
                write!(
                    f,
                    "invalid chunk array length {actual}, expected {expected}"
                )
            }
            Self::InvalidCoordinate => f.write_str("chunk coordinate out of bounds"),
            Self::InvalidNibble { value } => write!(f, "nibble value {value} exceeds 15"),
            Self::InvalidRegion => f.write_str("invalid chunk region"),
            Self::InvalidPayload { expected, actual } => {
                write!(
                    f,
                    "invalid chunk payload length {actual}, expected {expected}"
                )
            }
        }
    }
}

impl std::error::Error for WorldSourceError {}

impl WorldSourceError {
    /// Wraps a provider-specific message.
    #[must_use]
    pub fn source(message: impl Into<String>) -> Self {
        Self::Source(message.into())
    }
}

/// Supplies chunk columns to a [`Server`].
///
/// Implementations must be thread-safe: one connection ticks the join
/// sequence while others may still be accepted. Missing chunks return
/// `Ok(None)` and are skipped in the join sequence; provider failures are
/// typed and close only the connection that hit them.
pub trait WorldSource: Send + Sync {
    /// Returns the column at chunk coordinates `(chunk_x, chunk_z)`.
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError>;
}

/// The four native arrays of one 16x128x16 chunk column (`lm`).
///
/// Indexing follows the native layout: blocks use
/// `x * 2048 + z * 128 + y`; the metadata, block-light and sky-light nibble
/// arrays use the same element index with the nibble stored in the low half
/// for even `y` and the high half for odd `y` (`x * 1024 + z * 64 + y / 2`
/// bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkColumn {
    blocks: Vec<u8>,
    metadata: Vec<u8>,
    block_light: Vec<u8>,
    sky_light: Vec<u8>,
}

impl Default for ChunkColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkColumn {
    /// Creates a zero-initialised column.
    ///
    /// The native client's freshly registered `uv` chunk starts with sky
    /// light `0xFF`; this container is zero-initialised like the beta-core
    /// chunk storage, so world providers set their own light values.
    #[must_use]
    pub fn new() -> Self {
        Self {
            blocks: vec![0; CHUNK_BLOCKS],
            metadata: vec![0; CHUNK_NIBBLES],
            block_light: vec![0; CHUNK_NIBBLES],
            sky_light: vec![0; CHUNK_NIBBLES],
        }
    }

    /// Builds a column from the four native arrays.
    pub fn from_native_arrays(
        blocks: Vec<u8>,
        metadata: Vec<u8>,
        block_light: Vec<u8>,
        sky_light: Vec<u8>,
    ) -> Result<Self, WorldSourceError> {
        validate_arrays(&blocks, &metadata, &block_light, &sky_light)?;
        Ok(Self {
            blocks,
            metadata,
            block_light,
            sky_light,
        })
    }

    /// The four native arrays as `(blocks, metadata, block_light, sky_light)`.
    #[must_use]
    pub fn native_arrays(&self) -> (&[u8], &[u8], &[u8], &[u8]) {
        (
            &self.blocks,
            &self.metadata,
            &self.block_light,
            &self.sky_light,
        )
    }

    /// Block id at local coordinates.
    pub fn block(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(self.blocks[column_block_index(x, y, z)?])
    }

    /// Metadata nibble at local coordinates.
    pub fn metadata(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.metadata, column_block_index(x, y, z)?))
    }

    /// Block-light nibble at local coordinates.
    pub fn block_light(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.block_light, column_block_index(x, y, z)?))
    }

    /// Sky-light nibble at local coordinates.
    pub fn sky_light(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.sky_light, column_block_index(x, y, z)?))
    }

    /// Sets the block id at local coordinates.
    pub fn set_block(&mut self, x: u8, y: u8, z: u8, value: u8) -> Result<(), WorldSourceError> {
        self.blocks[column_block_index(x, y, z)?] = value;
        Ok(())
    }

    /// Sets the metadata nibble at local coordinates.
    pub fn set_metadata(&mut self, x: u8, y: u8, z: u8, value: u8) -> Result<(), WorldSourceError> {
        validate_nibble(value)?;
        nibble_set(&mut self.metadata, column_block_index(x, y, z)?, value);
        Ok(())
    }

    /// Sets the block-light nibble at local coordinates.
    pub fn set_block_light(
        &mut self,
        x: u8,
        y: u8,
        z: u8,
        value: u8,
    ) -> Result<(), WorldSourceError> {
        validate_nibble(value)?;
        nibble_set(&mut self.block_light, column_block_index(x, y, z)?, value);
        Ok(())
    }

    /// Sets the sky-light nibble at local coordinates.
    pub fn set_sky_light(
        &mut self,
        x: u8,
        y: u8,
        z: u8,
        value: u8,
    ) -> Result<(), WorldSourceError> {
        validate_nibble(value)?;
        nibble_set(&mut self.sky_light, column_block_index(x, y, z)?, value);
        Ok(())
    }

    /// Sets all four values at local coordinates atomically.
    // The seven parameters are one coordinate plus the four native arrays.
    #[allow(clippy::too_many_arguments)]
    pub fn set_block_data(
        &mut self,
        x: u8,
        y: u8,
        z: u8,
        block: u8,
        metadata: u8,
        block_light: u8,
        sky_light: u8,
    ) -> Result<(), WorldSourceError> {
        let index = column_block_index(x, y, z)?;
        for value in [metadata, block_light, sky_light] {
            if value > 15 {
                return Err(WorldSourceError::InvalidNibble { value });
            }
        }
        self.blocks[index] = block;
        nibble_set(&mut self.metadata, index, metadata);
        nibble_set(&mut self.block_light, index, block_light);
        nibble_set(&mut self.sky_light, index, sky_light);
        Ok(())
    }

    /// Copies one 16-block section out of the column.
    #[must_use]
    pub fn section(&self, section_y: usize) -> Option<ChunkSection> {
        ChunkSection::from_column(self, section_y)
    }

    /// Writes a section back into the column at its own `section_y`.
    pub fn set_section(&mut self, section: &ChunkSection) -> Result<(), WorldSourceError> {
        let base_y = section
            .section_y
            .checked_mul(SECTION_HEIGHT)
            .ok_or(WorldSourceError::InvalidRegion)?;
        for x in 0..16_u8 {
            for y in 0..16_u8 {
                for z in 0..16_u8 {
                    let absolute_y = u8::try_from(base_y + usize::from(y))
                        .map_err(|_| WorldSourceError::InvalidRegion)?;
                    let index = column_block_index(x, absolute_y, z)?;
                    self.blocks[index] = section.blocks[section_block_index(x, y, z)?];
                    nibble_set(
                        &mut self.metadata,
                        index,
                        nibble_get(&section.metadata, section_block_index(x, y, z)?),
                    );
                    nibble_set(
                        &mut self.block_light,
                        index,
                        nibble_get(&section.block_light, section_block_index(x, y, z)?),
                    );
                    nibble_set(
                        &mut self.sky_light,
                        index,
                        nibble_get(&section.sky_light, section_block_index(x, y, z)?),
                    );
                }
            }
        }
        Ok(())
    }

    /// The native `ef` payload of the full column: blocks, metadata,
    /// block light, sky light, each in `x, z, y` order.
    #[must_use]
    pub fn layout_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CHUNK_PAYLOAD);
        for x in 0..CHUNK_WIDTH {
            for z in 0..CHUNK_DEPTH {
                for y in 0..CHUNK_HEIGHT {
                    out.push(
                        self.blocks
                            [column_block_index(x as u8, y as u8, z as u8).expect("in bounds")],
                    );
                }
            }
        }
        for data in [&self.metadata, &self.block_light, &self.sky_light] {
            for x in 0..CHUNK_WIDTH {
                for z in 0..CHUNK_DEPTH {
                    for y in (0..CHUNK_HEIGHT).step_by(2) {
                        out.push(
                            data[column_block_index(x as u8, y as u8, z as u8).expect("in bounds")
                                >> 1],
                        );
                    }
                }
            }
        }
        out
    }

    /// Applies one native `ef` payload (`fd.a(x, y, z, sx, sy, sz, data)` /
    /// `lm.a`) to this column.
    ///
    /// `origin` is in absolute block coordinates and `dims` is
    /// `(size_x, size_y, size_z)`. The origin must be even in `y` and the
    /// height even, so every nibble pair is fully covered by the payload
    /// (the native loop writes both halves of each byte).
    pub fn apply_payload(
        &mut self,
        origin: (i32, i32, i32),
        dims: (i32, i32, i32),
        payload: &[u8],
    ) -> Result<(), WorldSourceError> {
        let (origin_x, origin_y, origin_z) = origin;
        let (size_x, size_y, size_z) = dims;
        if size_x <= 0 || size_y <= 0 || size_z <= 0 || origin_y < 0 {
            return Err(WorldSourceError::InvalidRegion);
        }
        if origin_y % 2 != 0 || size_y % 2 != 0 {
            return Err(WorldSourceError::InvalidRegion);
        }
        let local_x = origin_x.rem_euclid(16) as usize;
        let local_z = origin_z.rem_euclid(16) as usize;
        let (size_x, size_y, size_z) = (
            usize::try_from(size_x).map_err(|_| WorldSourceError::InvalidRegion)?,
            usize::try_from(size_y).map_err(|_| WorldSourceError::InvalidRegion)?,
            usize::try_from(size_z).map_err(|_| WorldSourceError::InvalidRegion)?,
        );
        let y_end = (origin_y as usize)
            .checked_add(size_y)
            .ok_or(WorldSourceError::InvalidRegion)?;
        if local_x + size_x > CHUNK_WIDTH || local_z + size_z > CHUNK_DEPTH || y_end > CHUNK_HEIGHT
        {
            return Err(WorldSourceError::InvalidRegion);
        }
        let expected = size_x
            .checked_mul(size_y)
            .and_then(|value| value.checked_mul(size_z))
            .and_then(|value| value.checked_mul(5))
            .map(|value| value / 2)
            .ok_or(WorldSourceError::InvalidRegion)?;
        if payload.len() != expected {
            return Err(WorldSourceError::InvalidPayload {
                expected,
                actual: payload.len(),
            });
        }

        let mut offset = 0;
        for x in 0..size_x {
            for z in 0..size_z {
                for y in 0..size_y {
                    let index = column_block_index(
                        (local_x + x) as u8,
                        (origin_y as usize + y) as u8,
                        (local_z + z) as u8,
                    )?;
                    self.blocks[index] = payload[offset];
                    offset += 1;
                }
            }
        }
        for data in [
            &mut self.metadata,
            &mut self.block_light,
            &mut self.sky_light,
        ] {
            for x in 0..size_x {
                for z in 0..size_z {
                    for y in (0..size_y).step_by(2) {
                        let index = column_block_index(
                            (local_x + x) as u8,
                            (origin_y as usize + y) as u8,
                            (local_z + z) as u8,
                        )?;
                        data[index >> 1] = payload[offset];
                        offset += 1;
                    }
                }
            }
        }
        Ok(())
    }
}

/// One 16x16x16 section of a chunk column, in the native section layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSection {
    section_y: usize,
    blocks: Vec<u8>,
    metadata: Vec<u8>,
    block_light: Vec<u8>,
    sky_light: Vec<u8>,
}

impl ChunkSection {
    /// Creates a zero-initialised section at `section_y` (`0..8`).
    pub fn new(section_y: usize) -> Result<Self, WorldSourceError> {
        if section_y >= SECTION_COUNT {
            return Err(WorldSourceError::InvalidRegion);
        }
        Ok(Self {
            section_y,
            blocks: vec![0; SECTION_BLOCKS],
            metadata: vec![0; SECTION_NIBBLES],
            block_light: vec![0; SECTION_NIBBLES],
            sky_light: vec![0; SECTION_NIBBLES],
        })
    }

    /// Copies section `section_y` out of a column.
    #[must_use]
    pub fn from_column(column: &ChunkColumn, section_y: usize) -> Option<Self> {
        if section_y >= SECTION_COUNT {
            return None;
        }
        let mut section = Self::new(section_y).ok()?;
        let base_y = section_y * SECTION_HEIGHT;
        for x in 0..16_u8 {
            for y in 0..16_u8 {
                for z in 0..16_u8 {
                    let column_index =
                        column_block_index(x, base_y as u8 + y, z).expect("in bounds");
                    let section_index = section_block_index(x, y, z).expect("in bounds");
                    section.blocks[section_index] = column.blocks[column_index];
                    let metadata = nibble_get(&column.metadata, column_index);
                    let block_light = nibble_get(&column.block_light, column_index);
                    let sky_light = nibble_get(&column.sky_light, column_index);
                    nibble_set(&mut section.metadata, section_index, metadata);
                    nibble_set(&mut section.block_light, section_index, block_light);
                    nibble_set(&mut section.sky_light, section_index, sky_light);
                }
            }
        }
        Some(section)
    }

    /// Index of this section inside its column (`0..8`).
    #[must_use]
    pub fn section_y(&self) -> usize {
        self.section_y
    }

    /// Block id at section-local coordinates.
    pub fn block(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(self.blocks[section_block_index(x, y, z)?])
    }

    /// Metadata nibble at section-local coordinates.
    pub fn metadata(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.metadata, section_block_index(x, y, z)?))
    }

    /// Block-light nibble at section-local coordinates.
    pub fn block_light(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.block_light, section_block_index(x, y, z)?))
    }

    /// Sky-light nibble at section-local coordinates.
    pub fn sky_light(&self, x: u8, y: u8, z: u8) -> Result<u8, WorldSourceError> {
        Ok(nibble_get(&self.sky_light, section_block_index(x, y, z)?))
    }

    /// The native `ef` payload of the section: blocks, metadata, block
    /// light, sky light, each in `x, z, y` order.
    #[must_use]
    pub fn layout_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(SECTION_PAYLOAD);
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..16 {
                    out.push(
                        self.blocks
                            [section_block_index(x as u8, y as u8, z as u8).expect("in bounds")],
                    );
                }
            }
        }
        for data in [&self.metadata, &self.block_light, &self.sky_light] {
            for x in 0..16 {
                for z in 0..16 {
                    for y in (0..16).step_by(2) {
                        out.push(
                            data[section_block_index(x as u8, y as u8, z as u8)
                                .expect("in bounds")
                                >> 1],
                        );
                    }
                }
            }
        }
        out
    }

    /// Applies one native section `ef` payload (10240 bytes).
    pub fn apply_payload(&mut self, payload: &[u8]) -> Result<(), WorldSourceError> {
        if payload.len() != SECTION_PAYLOAD {
            return Err(WorldSourceError::InvalidPayload {
                expected: SECTION_PAYLOAD,
                actual: payload.len(),
            });
        }
        let mut offset = 0;
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in 0..16_u8 {
                    self.blocks[section_block_index(x, y, z)?] = payload[offset];
                    offset += 1;
                }
            }
        }
        for data in [
            &mut self.metadata,
            &mut self.block_light,
            &mut self.sky_light,
        ] {
            for x in 0..16_u8 {
                for z in 0..16_u8 {
                    for y in (0..16_u8).step_by(2) {
                        data[section_block_index(x, y, z)? >> 1] = payload[offset];
                        offset += 1;
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_nibble(value: u8) -> Result<(), WorldSourceError> {
    if value > 15 {
        return Err(WorldSourceError::InvalidNibble { value });
    }
    Ok(())
}

fn validate_arrays(
    blocks: &[u8],
    metadata: &[u8],
    block_light: &[u8],
    sky_light: &[u8],
) -> Result<(), WorldSourceError> {
    for (expected, actual) in [
        (CHUNK_BLOCKS, blocks.len()),
        (CHUNK_NIBBLES, metadata.len()),
        (CHUNK_NIBBLES, block_light.len()),
        (CHUNK_NIBBLES, sky_light.len()),
    ] {
        if expected != actual {
            return Err(WorldSourceError::InvalidLength { expected, actual });
        }
    }
    Ok(())
}

fn column_block_index(x: u8, y: u8, z: u8) -> Result<usize, WorldSourceError> {
    if usize::from(x) >= CHUNK_WIDTH
        || usize::from(y) >= CHUNK_HEIGHT
        || usize::from(z) >= CHUNK_DEPTH
    {
        return Err(WorldSourceError::InvalidCoordinate);
    }
    Ok(usize::from(x) * 2048 + usize::from(z) * 128 + usize::from(y))
}

fn section_block_index(x: u8, y: u8, z: u8) -> Result<usize, WorldSourceError> {
    if x >= 16 || y >= 16 || z >= 16 {
        return Err(WorldSourceError::InvalidCoordinate);
    }
    Ok(usize::from(x) * 256 + usize::from(z) * 16 + usize::from(y))
}

/// Reads a nibble by its element index (the block index in the same array
/// geometry): low half for even indices, high half for odd ones.
fn nibble_get(data: &[u8], index: usize) -> u8 {
    let byte = data[index >> 1];
    if index & 1 == 0 {
        byte & 0x0F
    } else {
        byte >> 4
    }
}

/// Writes a nibble by element index, keeping the other half.
fn nibble_set(data: &mut [u8], index: usize, value: u8) {
    debug_assert!(value <= 15);
    let byte = &mut data[index >> 1];
    if index & 1 == 0 {
        *byte = (*byte & 0xF0) | (value & 0x0F);
    } else {
        *byte = (*byte & 0x0F) | (value << 4);
    }
}

/// Tunables for [`Server`] and its connections.
///
/// Defaults mirror the native limits: 30 s read timeout, 100 dispatches per
/// tick, 1200 idle ticks, 1 MiB read buffer. Values are clamped by
/// [`Server::bind`] to their valid ranges.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Chunk radius sent on join (clamped to `0..=32`).
    pub view_radius: i32,
    /// World seed echoed in `nz`.
    pub seed: i64,
    /// Dimension echoed in `nz`.
    pub dimension: i8,
    /// Spawn block x used by `rc` and the final `ev`.
    pub spawn_x: i32,
    /// Spawn block y used by `rc` and the final `ev`.
    pub spawn_y: i32,
    /// Spawn block z used by `rc` and the final `ev`.
    pub spawn_z: i32,
    /// World time sent by `hg` on join (the native join sends 0).
    pub time: i64,
    /// Socket read/write timeout.
    pub read_timeout: Duration,
    /// Ticks without incoming packets before the connection times out.
    pub idle_timeout_ticks: u32,
    /// Packets dispatched per tick (clamped to `1..=100`).
    pub max_dispatches_per_tick: usize,
    /// Maximum bytes of one partially decoded packet.
    pub max_read_buffer: usize,
    /// Capacity of the reader -> game-loop queue.
    pub incoming_capacity: usize,
    /// Capacity of the game-loop -> writer queue.
    pub outgoing_capacity: usize,
    /// Capacity of the join packet queue.
    pub join_queue_capacity: usize,
    /// Maximum number of live connections.
    pub max_connections: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            view_radius: DEFAULT_VIEW_RADIUS,
            seed: 0,
            dimension: 0,
            spawn_x: 0,
            spawn_y: 64,
            spawn_z: 0,
            time: JOIN_TIME,
            read_timeout: READ_TIMEOUT,
            idle_timeout_ticks: IDLE_TIMEOUT_TICKS,
            max_dispatches_per_tick: MAX_DISPATCHES_PER_TICK,
            max_read_buffer: MAX_READ_BUFFER,
            incoming_capacity: DEFAULT_INCOMING_CAPACITY,
            outgoing_capacity: DEFAULT_OUTGOING_CAPACITY,
            join_queue_capacity: DEFAULT_JOIN_QUEUE_CAPACITY,
            max_connections: DEFAULT_MAX_CONNECTIONS,
        }
    }
}

impl ServerConfig {
    /// Default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clamps every tunable into its valid range.
    fn normalize(&mut self) {
        self.view_radius = self.view_radius.clamp(0, MAX_VIEW_RADIUS);
        self.max_dispatches_per_tick = self
            .max_dispatches_per_tick
            .clamp(1, MAX_DISPATCHES_PER_TICK);
        self.idle_timeout_ticks = self.idle_timeout_ticks.max(1);
        self.max_read_buffer = self.max_read_buffer.max(1);
        self.incoming_capacity = self.incoming_capacity.max(1);
        self.outgoing_capacity = self.outgoing_capacity.max(1);
        self.join_queue_capacity = self.join_queue_capacity.max(1);
        self.max_connections = self.max_connections.max(1);
    }
}

/// A listening server socket with bounded connection accounting.
pub struct Server {
    listener: TcpListener,
    config: Arc<ServerConfig>,
    world: Arc<dyn WorldSource>,
    connections: Arc<AtomicUsize>,
    next_entity_id: Arc<AtomicI32>,
}

impl Server {
    /// Binds `addr` and starts accepting connections.
    pub fn bind(
        addr: impl ToSocketAddrs,
        config: ServerConfig,
        world: Arc<dyn WorldSource>,
    ) -> Result<Self, ServerError> {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let mut config = config;
        config.normalize();
        Ok(Self {
            listener,
            config: Arc::new(config),
            world,
            connections: Arc::new(AtomicUsize::new(0)),
            next_entity_id: Arc::new(AtomicI32::new(1)),
        })
    }

    /// The bound local address.
    pub fn local_addr(&self) -> Result<SocketAddr, ServerError> {
        Ok(self.listener.local_addr()?)
    }

    /// Accepts one connection, blocking until one is available.
    ///
    /// Returns [`ServerError::ConnectionLimit`] immediately when the
    /// configured maximum is already reached.
    pub fn accept(&self) -> Result<ServerConnection, ServerError> {
        loop {
            match self.try_accept()? {
                Some(connection) => return Ok(connection),
                None => thread::sleep(ACCEPT_POLL),
            }
        }
    }

    /// Accepts one pending connection, or returns `None` when none is
    /// waiting. Returns [`ServerError::ConnectionLimit`] when the configured
    /// maximum is reached.
    pub fn try_accept(&self) -> Result<Option<ServerConnection>, ServerError> {
        if self.connections.load(Ordering::SeqCst) >= self.config.max_connections {
            return Err(ServerError::ConnectionLimit {
                max: self.config.max_connections,
            });
        }
        let (stream, peer_addr) = match self.listener.accept() {
            Ok(accepted) => accepted,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(ServerError::Io(error)),
        };
        if !reserve_slot(&self.connections, self.config.max_connections) {
            drop(stream);
            return Err(ServerError::ConnectionLimit {
                max: self.config.max_connections,
            });
        }
        let slot = Slot {
            connections: Arc::clone(&self.connections),
        };
        match ServerConnection::new(
            stream,
            peer_addr,
            Arc::clone(&self.config),
            Arc::clone(&self.world),
            Arc::clone(&self.next_entity_id),
            slot,
        ) {
            Ok(connection) => Ok(Some(connection)),
            Err(error) => Err(error),
        }
    }
}

/// Reserves one connection slot without exceeding `max`.
fn reserve_slot(counter: &AtomicUsize, max: usize) -> bool {
    let mut current = counter.load(Ordering::SeqCst);
    loop {
        if current >= max {
            return false;
        }
        match counter.compare_exchange_weak(
            current,
            current + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => return true,
            Err(actual) => current = actual,
        }
    }
}

/// Releases the connection slot on drop.
struct Slot {
    connections: Arc<AtomicUsize>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Message from the reader thread to the game loop.
enum Incoming {
    Packet(Packet),
    Failed(ServerError),
    EndOfStream,
}

/// One accepted server-side connection.
///
/// The socket is served by a reader and a writer thread (native `xj`/`xl`);
/// both queues are bounded. Dropping the value closes the connection and
/// releases its [`Server`] slot.
pub struct ServerConnection {
    state: ServerState,
    username: Option<JavaString>,
    entity_id: Option<i32>,
    player: Option<PlayerState>,
    config: Arc<ServerConfig>,
    world: Arc<dyn WorldSource>,
    next_entity_id: Arc<AtomicI32>,
    stream: TcpStream,
    peer_addr: SocketAddr,
    outgoing: Option<SyncSender<Vec<u8>>>,
    incoming: Option<Receiver<Incoming>>,
    writer_error: Arc<Mutex<Option<io::Error>>>,
    reader: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
    join_queue: VecDeque<Packet>,
    ticks_since_incoming: u32,
    _slot: Slot,
}

impl ServerConnection {
    fn new(
        stream: TcpStream,
        peer_addr: SocketAddr,
        config: Arc<ServerConfig>,
        world: Arc<dyn WorldSource>,
        next_entity_id: Arc<AtomicI32>,
        slot: Slot,
    ) -> Result<Self, ServerError> {
        stream.set_read_timeout(Some(config.read_timeout))?;
        // The native client only sets a read timeout; the write side uses the
        // same bound so a stalled writer thread can never block forever.
        stream.set_write_timeout(Some(config.read_timeout))?;
        let read_stream = stream.try_clone()?;
        let write_stream = stream.try_clone()?;
        let (incoming_sender, incoming_receiver) = mpsc::sync_channel(config.incoming_capacity);
        let (outgoing_sender, outgoing_receiver) = mpsc::sync_channel(config.outgoing_capacity);
        let writer_error = Arc::new(Mutex::new(None));

        let max_read_buffer = config.max_read_buffer;
        let reader = thread::Builder::new()
            .name(format!("beta-protocol server reader {peer_addr}"))
            .spawn(move || reader_loop(read_stream, &incoming_sender, max_read_buffer))?;

        let writer_slot = Arc::clone(&writer_error);
        let writer = thread::Builder::new()
            .name(format!("beta-protocol server writer {peer_addr}"))
            .spawn(move || writer_loop(write_stream, &outgoing_receiver, &writer_slot))?;

        Ok(Self {
            state: ServerState::Handshaking,
            username: None,
            entity_id: None,
            player: None,
            config,
            world,
            next_entity_id,
            stream,
            peer_addr,
            outgoing: Some(outgoing_sender),
            incoming: Some(incoming_receiver),
            writer_error,
            reader: Some(reader),
            writer: Some(writer),
            join_queue: VecDeque::new(),
            ticks_since_incoming: 0,
            _slot: slot,
        })
    }

    /// Current protocol state.
    #[must_use]
    pub fn state(&self) -> ServerState {
        self.state
    }

    /// Name supplied by the client (`mp` / `nz`), once seen.
    #[must_use]
    pub fn username(&self) -> Option<&JavaString> {
        self.username.as_ref()
    }

    /// Entity id assigned by the server at login.
    #[must_use]
    pub fn entity_id(&self) -> Option<i32> {
        self.entity_id
    }

    /// Player pose applied from `ig`/`af`/`vh`/`ev`, once logged in.
    #[must_use]
    pub fn player(&self) -> Option<&PlayerState> {
        self.player.as_ref()
    }

    /// Peer socket address.
    #[must_use]
    pub fn peer_addr(&self) -> SocketAddr {
        self.peer_addr
    }

    /// Packets still waiting in the join queue.
    #[must_use]
    pub fn join_pending(&self) -> usize {
        self.join_queue.len()
    }

    /// Queues one packet for the writer thread. Fails with
    /// [`ServerError::OutgoingBufferFull`] instead of growing the queue.
    pub fn send(&mut self, packet: &Packet) -> Result<(), ServerError> {
        if self.state == ServerState::Closed {
            return Err(ServerError::Closed);
        }
        let bytes = encode_packet(packet)?;
        let sender = self.outgoing.as_ref().ok_or(ServerError::Closed)?;
        match sender.try_send(bytes) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(ServerError::OutgoingBufferFull),
            Err(TrySendError::Disconnected(_)) => Err(ServerError::Closed),
        }
    }

    /// Advances the connection by one game tick (call at 20 TPS).
    ///
    /// Drains at most [`ServerConfig::max_dispatches_per_tick`] incoming
    /// packets, applies the login state machine, enforces the idle timeout
    /// and drains the join queue as far as the outgoing queue allows.
    pub fn tick(&mut self) -> Result<Vec<ServerEvent>, ServerError> {
        if self.state == ServerState::Closed {
            return Ok(Vec::new());
        }
        if let Some(error) = self.take_writer_error() {
            self.close();
            return Err(ServerError::Io(error));
        }

        let limit = self.config.max_dispatches_per_tick;
        let mut events = Vec::new();
        let mut dispatched = 0_usize;
        let mut received = false;
        while dispatched < limit {
            let message = match self.incoming.as_ref() {
                Some(receiver) => receiver.try_recv(),
                None => break,
            };
            match message {
                Ok(Incoming::Packet(packet)) => {
                    received = true;
                    dispatched += 1;
                    if let Err(error) = self.handle_packet(packet, &mut events) {
                        return Err(self.fail(error));
                    }
                }
                Ok(Incoming::Failed(error)) => return Err(self.fail(error)),
                Ok(Incoming::EndOfStream) => {
                    events.push(ServerEvent::EndOfStream);
                    self.close();
                    return Ok(events);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
            if self.state == ServerState::Closed {
                break;
            }
        }

        if received {
            self.ticks_since_incoming = 0;
        } else {
            self.ticks_since_incoming = self.ticks_since_incoming.saturating_add(1);
        }
        if self.state != ServerState::Closed
            && self.ticks_since_incoming >= self.config.idle_timeout_ticks
        {
            let ticks = self.ticks_since_incoming;
            self.close();
            return Err(ServerError::IdleTimeout { ticks });
        }

        if let Err(error) = self.drain_join_queue() {
            return Err(self.fail(error));
        }
        Ok(events)
    }

    /// Closes the connection, first letting the writer drain already queued
    /// packets (so a final `0xFF` reaches the peer) and then shutting the
    /// socket down.
    pub fn close(&mut self) {
        self.state = ServerState::Closed;
        self.join_queue.clear();
        // Unblock a reader waiting on the incoming queue or the socket.
        self.incoming = None;
        let _ = self.stream.shutdown(Shutdown::Read);
        // Dropping the sender lets the writer finish the queued bytes.
        self.outgoing = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }

    fn handle_packet(
        &mut self,
        packet: Packet,
        events: &mut Vec<ServerEvent>,
    ) -> Result<(), ServerError> {
        if let Packet::Disconnect { reason } = &packet {
            events.push(ServerEvent::Disconnect {
                reason: reason.clone(),
            });
            self.close();
            return Ok(());
        }
        // Native `lz.a(ti)` is a no-op in every state: no event, no state
        // change.
        if matches!(packet, Packet::KeepAlive) {
            return Ok(());
        }
        match self.state {
            ServerState::Handshaking => match &packet {
                Packet::PreLogin { username } => {
                    self.username = Some(username.clone());
                    self.send(&Packet::PreLogin {
                        username: JavaString::from("-"),
                    })?;
                    self.state = ServerState::LoggingIn;
                }
                other => {
                    return Err(ServerError::UnexpectedPacket {
                        state: self.state,
                        packet_id: other.id(),
                    });
                }
            },
            ServerState::LoggingIn => match &packet {
                Packet::Login { username, .. } => {
                    let entity_id = self.next_entity_id.fetch_add(1, Ordering::SeqCst);
                    self.entity_id = Some(entity_id);
                    self.username = Some(username.clone());
                    self.player = Some(PlayerState::default());
                    self.enqueue_join(entity_id, username.clone())?;
                    self.state = ServerState::Playing;
                }
                other => {
                    return Err(ServerError::UnexpectedPacket {
                        state: self.state,
                        packet_id: other.id(),
                    });
                }
            },
            ServerState::Playing => match &packet {
                Packet::PlayerMovement { on_ground } => {
                    if let Some(player) = &mut self.player {
                        player.on_ground = *on_ground;
                    }
                }
                Packet::PlayerPosition {
                    x,
                    y,
                    stance,
                    z,
                    on_ground,
                } => {
                    if let Some(player) = &mut self.player {
                        player.x = *x;
                        player.y = *y;
                        player.stance = *stance;
                        player.z = *z;
                        player.on_ground = *on_ground;
                    }
                }
                Packet::PlayerRotation {
                    yaw,
                    pitch,
                    on_ground,
                } => {
                    if let Some(player) = &mut self.player {
                        player.yaw = *yaw;
                        player.pitch = *pitch;
                        player.on_ground = *on_ground;
                    }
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
                    if let Some(player) = &mut self.player {
                        player.x = *x;
                        player.y = *y;
                        player.stance = *stance;
                        player.z = *z;
                        player.yaw = *yaw;
                        player.pitch = *pitch;
                        player.on_ground = *on_ground;
                    }
                }
                Packet::PreLogin { .. } | Packet::Login { .. } => {
                    return Err(ServerError::UnexpectedPacket {
                        state: self.state,
                        packet_id: packet.id(),
                    });
                }
                _ => {}
            },
            ServerState::Closed => return Err(ServerError::Closed),
        }
        events.push(ServerEvent::Packet(packet));
        Ok(())
    }

    fn enqueue_join(&mut self, entity_id: i32, username: JavaString) -> Result<(), ServerError> {
        let config = Arc::clone(&self.config);
        let spawn = (config.spawn_x, config.spawn_y, config.spawn_z);
        self.push_join(Packet::Login {
            entity_id,
            username,
            seed: config.seed,
            dimension: config.dimension,
        })?;
        self.push_join(Packet::SpawnPosition {
            x: spawn.0,
            y: spawn.1,
            z: spawn.2,
        })?;
        self.push_join(Packet::SetTime { time: config.time })?;
        let radius = config.view_radius;
        for chunk_x in -radius..=radius {
            for chunk_z in -radius..=radius {
                let Some(column) = self
                    .world
                    .chunk(chunk_x, chunk_z)
                    .map_err(ServerError::World)?
                else {
                    continue;
                };
                self.push_join(Packet::SetChunkVisibility {
                    chunk_x,
                    chunk_z,
                    visible: true,
                })?;
                let compressed = compress_chunk(&column.layout_bytes())?;
                self.push_join(Packet::Chunk {
                    x: chunk_x.wrapping_mul(16),
                    y: 0,
                    z: chunk_z.wrapping_mul(16),
                    size_x: 16,
                    size_y: 128,
                    size_z: 16,
                    compressed_length: i32::try_from(compressed.len()).map_err(|_| {
                        ServerError::ChunkTooLarge {
                            length: compressed.len(),
                        }
                    })?,
                    compressed_data: compressed,
                })?;
            }
        }
        self.push_join(Packet::SetHealth {
            health: JOIN_HEALTH,
        })?;
        self.push_join(Packet::SetEquipment {
            entity_id,
            slot: 0,
            item_id: 0,
            damage: 0,
        })?;
        let x = f64::from(spawn.0) + 0.5;
        let y = f64::from(spawn.1);
        let z = f64::from(spawn.2) + 0.5;
        self.push_join(Packet::PlayerPositionAndRotation {
            x,
            y,
            stance: y + 1.62,
            z,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        })?;
        Ok(())
    }

    fn push_join(&mut self, packet: Packet) -> Result<(), ServerError> {
        if self.join_queue.len() >= self.config.join_queue_capacity {
            return Err(ServerError::JoinQueueFull {
                capacity: self.config.join_queue_capacity,
            });
        }
        self.join_queue.push_back(packet);
        Ok(())
    }

    fn drain_join_queue(&mut self) -> Result<(), ServerError> {
        while let Some(packet) = self.join_queue.front() {
            let bytes = encode_packet(packet)?;
            let sender = self.outgoing.as_ref().ok_or(ServerError::Closed)?;
            match sender.try_send(bytes) {
                Ok(()) => {
                    self.join_queue.pop_front();
                }
                Err(TrySendError::Full(_)) => break,
                Err(TrySendError::Disconnected(_)) => return Err(ServerError::Closed),
            }
        }
        Ok(())
    }

    /// Handles a fatal error: sends the bounded `0xFF` reason when the error
    /// has one and the queue allows, then closes.
    fn fail(&mut self, error: ServerError) -> ServerError {
        if self.state != ServerState::Closed
            && let Some(reason) = error.disconnect_reason()
        {
            let _ = self.send(&Packet::Disconnect { reason });
        }
        self.close();
        error
    }

    fn take_writer_error(&self) -> Option<io::Error> {
        match self.writer_error.lock() {
            Ok(mut slot) => slot.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }
}

impl Drop for ServerConnection {
    fn drop(&mut self) {
        self.close();
    }
}

/// Compresses a chunk payload exactly like native `ef.a(DataOutputStream)`
/// (`Deflater` of the inflated bytes).
fn compress_chunk(payload: &[u8]) -> Result<Vec<u8>, ServerError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(payload)?;
    Ok(encoder.finish()?)
}

/// Maps a codec failure to the server-side policy error.
fn map_codec_error(error: CodecError) -> ServerError {
    match error {
        CodecError::UnknownPacketId(id) => ServerError::UnknownPacketId(id),
        CodecError::WrongSide { packet_id, side } => ServerError::WrongSide { packet_id, side },
        CodecError::UnsupportedPacketId(id) => ServerError::UnsupportedPacketId(id),
        other => ServerError::Codec(other),
    }
}

/// Reader thread: native `xj` over `pf.e()`. Decodes serverbound packets
/// until the peer closes, a packet is malformed, the read times out, or the
/// buffer bound is exceeded.
fn reader_loop(mut stream: TcpStream, sender: &SyncSender<Incoming>, max_read_buffer: usize) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                let _ = sender.send(Incoming::EndOfStream);
                return;
            }
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                loop {
                    let mut reader = Reader::new(&buffer);
                    match decode_next(&mut reader, Side::Serverbound) {
                        Ok(Some(packet)) => {
                            let consumed = reader.position();
                            buffer.drain(..consumed);
                            if sender.send(Incoming::Packet(packet)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(error) => {
                            let _ = sender.send(Incoming::Failed(map_codec_error(error)));
                            return;
                        }
                    }
                }
                if buffer.len() > max_read_buffer {
                    let _ = sender.send(Incoming::Failed(ServerError::ReadBufferOverflow {
                        limit: max_read_buffer,
                    }));
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                let _ = sender.send(Incoming::Failed(ServerError::ReadTimeout));
                return;
            }
            Err(error) => {
                let _ = sender.send(Incoming::Failed(ServerError::Io(error)));
                return;
            }
        }
    }
}

/// Writer thread: native `xl` over `pf.d()`. Drains the bounded outgoing
/// queue; after the sender is dropped it finishes the queued bytes first.
fn writer_loop(
    mut stream: TcpStream,
    receiver: &Receiver<Vec<u8>>,
    error_slot: &Mutex<Option<io::Error>>,
) {
    while let Ok(bytes) = receiver.recv() {
        if let Err(error) = stream.write_all(&bytes).and_then(|()| stream.flush()) {
            if let Ok(mut slot) = error_slot.lock() {
                *slot = Some(error);
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CHUNK_HEIGHT, CHUNK_NIBBLES, CHUNK_WIDTH, ChunkColumn, ChunkSection, SECTION_PAYLOAD,
        WorldSourceError, column_block_index, nibble_get, section_block_index,
    };
    use crate::registry;

    /// Pattern used by the pinned native chunk oracle.
    fn pattern(x: i32, y: i32, z: i32) -> (u8, u8, u8, u8) {
        (
            ((x * 17 + y * 5 + z * 11) & 255) as u8,
            ((x + y * 3 + z * 7) & 15) as u8,
            ((x * 3 + y + z * 5) & 15) as u8,
            ((x * 7 + y * 13 + z) & 15) as u8,
        )
    }

    #[test]
    fn nibble_index_is_the_block_index_of_the_same_geometry() {
        // Native `wi` indexes nibbles by the block index and halves it for
        // the byte: x*2048+z*128+y for a column, x*256+z*16+y for a section.
        for x in 0..16_u8 {
            for y in 0..128_u8 {
                for z in 0..16_u8 {
                    let index = column_block_index(x, y, z).unwrap();
                    assert_eq!(
                        index,
                        usize::from(x) * 2048 + usize::from(z) * 128 + usize::from(y)
                    );
                    assert_eq!(
                        index >> 1,
                        usize::from(x) * 1024 + usize::from(z) * 64 + usize::from(y) / 2
                    );
                }
            }
        }
        assert_eq!(section_block_index(3, 5, 7).unwrap(), 3 * 256 + 7 * 16 + 5);
    }

    #[test]
    fn column_layout_round_trips_through_apply_payload() {
        let mut column = ChunkColumn::new();
        for x in 0..CHUNK_WIDTH as u8 {
            for y in 0..CHUNK_HEIGHT as u8 {
                for z in 0..16_u8 {
                    let (block, metadata, block_light, sky_light) =
                        pattern(i32::from(x), i32::from(y), i32::from(z));
                    column
                        .set_block_data(x, y, z, block, metadata, block_light, sky_light)
                        .unwrap();
                }
            }
        }
        let payload = column.layout_bytes();
        assert_eq!(payload.len(), super::CHUNK_PAYLOAD);
        let mut applied = ChunkColumn::new();
        applied
            .apply_payload((0, 0, 0), (16, 128, 16), &payload)
            .unwrap();
        assert_eq!(applied, column);
        assert_eq!(applied.layout_bytes(), payload);
    }

    #[test]
    fn section_layout_round_trips_at_an_offset() {
        let mut column = ChunkColumn::new();
        for x in 0..16_u8 {
            for y in 0..128_u8 {
                for z in 0..16_u8 {
                    let (block, metadata, block_light, sky_light) =
                        pattern(i32::from(x), i32::from(y), i32::from(z));
                    column
                        .set_block_data(x, y, z, block, metadata, block_light, sky_light)
                        .unwrap();
                }
            }
        }
        let section = column.section(2).expect("section y=32");
        assert_eq!(section.section_y(), 2);
        let payload = section.layout_bytes();
        assert_eq!(payload.len(), SECTION_PAYLOAD);

        let mut applied = ChunkColumn::new();
        applied
            .apply_payload((0, 32, 0), (16, 16, 16), &payload)
            .unwrap();
        for x in 0..16_u8 {
            for y in 32..48_u8 {
                for z in 0..16_u8 {
                    assert_eq!(
                        applied.block(x, y, z).unwrap(),
                        column.block(x, y, z).unwrap()
                    );
                    assert_eq!(
                        applied.metadata(x, y, z).unwrap(),
                        column.metadata(x, y, z).unwrap()
                    );
                    assert_eq!(
                        applied.block_light(x, y, z).unwrap(),
                        column.block_light(x, y, z).unwrap()
                    );
                    assert_eq!(
                        applied.sky_light(x, y, z).unwrap(),
                        column.sky_light(x, y, z).unwrap()
                    );
                }
            }
        }
        // Outside the applied section nothing changed.
        assert_eq!(applied.block(0, 0, 0).unwrap(), 0);
        assert_eq!(applied.sky_light(0, 64, 0).unwrap(), 0);

        let mut restored = ChunkSection::new(2).unwrap();
        restored.apply_payload(&payload).unwrap();
        assert_eq!(restored, section);
        let mut target = ChunkColumn::new();
        target.set_section(&restored).unwrap();
        for x in 0..16_u8 {
            for y in 32..48_u8 {
                for z in 0..16_u8 {
                    assert_eq!(
                        target.block(x, y, z).unwrap(),
                        column.block(x, y, z).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn payload_and_array_lengths_are_validated() {
        let mut column = ChunkColumn::new();
        assert_eq!(
            column.apply_payload((0, 0, 0), (16, 128, 16), &[0; 10]),
            Err(WorldSourceError::InvalidPayload {
                expected: 81920,
                actual: 10
            })
        );
        assert_eq!(
            column.apply_payload((0, 0, 0), (16, 127, 16), &[0; 1]),
            Err(WorldSourceError::InvalidRegion)
        );
        assert_eq!(
            column.apply_payload((0, 1, 0), (16, 16, 16), &[0; 10240]),
            Err(WorldSourceError::InvalidRegion)
        );
        assert_eq!(
            column.set_metadata(0, 0, 0, 16),
            Err(WorldSourceError::InvalidNibble { value: 16 })
        );
        assert_eq!(
            ChunkColumn::from_native_arrays(
                vec![0; 1],
                vec![0; CHUNK_NIBBLES],
                vec![0; CHUNK_NIBBLES],
                vec![0; CHUNK_NIBBLES]
            ),
            Err(WorldSourceError::InvalidLength {
                expected: super::CHUNK_BLOCKS,
                actual: 1
            })
        );
        assert_eq!(
            column.block(16, 0, 0),
            Err(WorldSourceError::InvalidCoordinate)
        );
    }

    #[test]
    fn dispatch_fixture_matches_registry_and_the_21_in_scope_ids() {
        let fixture = include_str!("../../../tests/fixtures/network_server/dispatch.tsv");
        let mut lines = fixture.lines();
        assert!(lines.next().expect("magic").starts_with("#DISPATCH 1 "));
        assert_eq!(lines.next(), Some("id\tclass\thandler\targ_class"));
        let rows: Vec<&str> = lines.collect();
        assert_eq!(rows.len(), 57);

        // Every row is the registry's id -> class mapping.
        for row in &rows {
            let parts: Vec<&str> = row.split('\t').collect();
            assert_eq!(parts.len(), 4, "row {row:?}");
            let id = u8::from_str_radix(parts[0], 16).expect("hex id");
            assert_eq!(parts[0].len(), 2);
            assert_eq!(registry::lookup(id).expect("registered").class, parts[1]);
        }

        // The 21 ids the beta-protocol codec covers, and the native handler
        // each one dispatches to (af/vh/ev inherit ig.a(ti)).
        const IN_SCOPE: [(u8, &str, &str); 21] = [
            (0x00, "lz", "-"),
            (0x01, "nz", "a(nz)"),
            (0x02, "mp", "a(mp)"),
            (0x03, "pe", "a(pe)"),
            (0x04, "hg", "a(hg)"),
            (0x05, "s", "a(s)"),
            (0x06, "rc", "a(rc)"),
            (0x08, "eu", "a(eu)"),
            (0x09, "ox", "a(ox)"),
            (0x0A, "ig", "a(ig)"),
            (0x0B, "af", "a(ig)"),
            (0x0C, "vh", "a(ig)"),
            (0x0D, "ev", "a(ig)"),
            (0x0E, "jv", "a(jv)"),
            (0x10, "ho", "a(ho)"),
            (0x32, "se", "a(se)"),
            (0x33, "ef", "a(ef)"),
            (0x34, "wu", "a(wu)"),
            (0x35, "tv", "a(tv)"),
            (0x65, "mn", "a(mn)"),
            (0xFF, "yr", "a(yr)"),
        ];
        for (id, class, handler) in IN_SCOPE {
            let row = rows
                .iter()
                .find(|row| row.starts_with(&format!("{id:02x}\t")))
                .expect("in-scope row");
            let parts: Vec<&str> = row.split('\t').collect();
            assert_eq!(parts[1], class, "id {id:02x}");
            assert_eq!(parts[2], handler, "id {id:02x}");
            let expected_arg = if handler == "-" { "-" } else { class };
            assert_eq!(parts[3], expected_arg, "id {id:02x}");
        }
    }

    #[test]
    fn nibble_helpers_keep_the_other_half() {
        let mut data = [0_u8; 4];
        super::nibble_set(&mut data, 0, 0xA);
        super::nibble_set(&mut data, 1, 0x5);
        assert_eq!(data[0], 0x5A);
        assert_eq!(nibble_get(&data, 0), 0xA);
        assert_eq!(nibble_get(&data, 1), 0x5);
        super::nibble_set(&mut data, 0, 0x1);
        assert_eq!(data[0], 0x51);
    }
}
