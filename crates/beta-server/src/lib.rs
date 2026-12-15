//! Dedicated server for Minecraft Beta 1.7.3 (NET-002-A02).
//!
//! This crate sits on the accepted NET-002-A01 server core
//! (`beta_protocol::server`) and NET-002-C01 native fixtures:
//!
//! - [`world`] provides the two [`WorldSource`] implementations
//!   ([`SaveWorldSource`], [`GeneratedWorldSource`]) with bounded caches.
//! - [`EditOverlay`] is the in-memory block-edit overlay with a hard limit;
//!   [`OverlayWorldSource`] applies it to every column served (including to
//!   later joins). Nothing is ever written back to a save.
//! - [`ServerRuntime`] is the per-tick driver the binary uses and the join
//!   tests exercise: it accepts connections, ticks them, rebroadcasts chat
//!   (`pe`) to the other clients, turns a finished dig (`jv` status 2) into an
//!   overlay edit plus a `tv` block change to every client, and drops closed
//!   connections.
//!
//! The binary (`main.rs`) parses `--bind`, `--seed`, `--save` and
//! `--view-radius`, and runs [`ServerRuntime`] at 20 ticks per second
//! ([`TICK_DURATION`]).
//!
//! # Documented adaptations (not native parity)
//!
//! - Chat is rebroadcast to the other clients but not echoed to the sender,
//!   because the native client already adds its own message locally.
//! - Only `jv` status 2 is treated as a finished block break; the overlay
//!   stores the resulting air block and no mining-time or tool checks are
//!   simulated. Light is not recomputed.
//! - Broadcasts are best effort: when a client's bounded outgoing queue is
//!   full the packet is dropped for that client instead of growing memory.

pub mod world;

use std::collections::BTreeMap;
use std::fmt;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::server::{
    ChunkColumn, Server, ServerConfig, ServerConnection, ServerError, ServerEvent, ServerState,
    WorldSource, WorldSourceError,
};

pub use world::{GeneratedWorldError, GeneratedWorldSource, SaveWorldError, SaveWorldSource};

/// Native game-loop rate of the Beta 1.7.3 client/server (`fd` ticks).
pub const TICKS_PER_SECOND: u64 = 20;

/// Wall-clock budget of one game tick at [`TICKS_PER_SECOND`] (50 ms).
pub const TICK_DURATION: Duration = Duration::from_millis(1000 / TICKS_PER_SECOND);

/// Default hard limit of overlay edits ([`EditOverlay::with_default_limit`]).
///
/// One edit costs a coordinate key plus two bytes; 4096 edits stay a few
/// hundred KiB while covering the 33x33 chunk join square many times over.
pub const DEFAULT_MAX_EDITS: usize = 4096;

/// One block edit: absolute coordinates plus the replacement id/metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockEdit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block_id: u8,
    pub metadata: u8,
}

/// Typed rejections of [`EditOverlay::set`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The overlay already holds the hard limit of entries.
    LimitReached { max: usize },
    /// `y` is outside the 128-block column height.
    InvalidY { y: i32 },
    /// Metadata is a nibble (`0..=15`).
    InvalidMetadata { value: u8 },
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimitReached { max } => write!(f, "edit overlay limit reached ({max} edits)"),
            Self::InvalidY { y } => write!(f, "invalid y {y} (expected 0..128)"),
            Self::InvalidMetadata { value } => {
                write!(f, "invalid metadata {value} (expected 0..15)")
            }
        }
    }
}

impl std::error::Error for EditError {}

/// Stored overlay entries: absolute block coordinates to id/metadata.
type EditMap = BTreeMap<(i32, i32, i32), (u8, u8)>;

/// In-memory block-edit overlay with a hard entry limit.
///
/// Shared by the runtime and the world source (`Arc<EditOverlay>`), so an
/// edit is both kept for later joins and visible immediately through `tv`
/// broadcasts. There is deliberately no persistence: dropping the overlay
/// forgets every edit.
#[derive(Debug)]
pub struct EditOverlay {
    max: usize,
    edits: Mutex<EditMap>,
}

impl EditOverlay {
    /// Creates an overlay with a hard limit of `max` entries (at least 1).
    #[must_use]
    pub fn new(max: usize) -> Self {
        Self {
            max: max.max(1),
            edits: Mutex::new(BTreeMap::new()),
        }
    }

    /// Creates an overlay with the [`DEFAULT_MAX_EDITS`] limit.
    #[must_use]
    pub fn with_default_limit() -> Self {
        Self::new(DEFAULT_MAX_EDITS)
    }

    /// The hard entry limit.
    #[must_use]
    pub fn max(&self) -> usize {
        self.max
    }

    /// Number of stored edits.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether no edit is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Stored `(block_id, metadata)` at absolute coordinates.
    #[must_use]
    pub fn get(&self, x: i32, y: i32, z: i32) -> Option<(u8, u8)> {
        self.lock().get(&(x, y, z)).copied()
    }

    /// Stores one edit. Updating an existing coordinate never counts against
    /// the limit; a new coordinate is rejected once `max` entries exist.
    pub fn set(&self, x: i32, y: i32, z: i32, block_id: u8, metadata: u8) -> Result<(), EditError> {
        if !(0..128).contains(&y) {
            return Err(EditError::InvalidY { y });
        }
        if metadata > 15 {
            return Err(EditError::InvalidMetadata { value: metadata });
        }
        let mut edits = self.lock();
        let key = (x, y, z);
        if !edits.contains_key(&key) && edits.len() >= self.max {
            return Err(EditError::LimitReached { max: self.max });
        }
        edits.insert(key, (block_id, metadata));
        Ok(())
    }

    /// Forgets every edit.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Applies the edits of chunk `(chunk_x, chunk_z)` to `column`, keeping
    /// the column's light nibbles. Returns the number of applied edits.
    pub fn apply(&self, chunk_x: i32, chunk_z: i32, column: &mut ChunkColumn) -> usize {
        let edits = self.lock();
        let mut applied = 0;
        for (&(x, y, z), &(block_id, metadata)) in edits.iter() {
            if x.div_euclid(16) != chunk_x || z.div_euclid(16) != chunk_z {
                continue;
            }
            let local_x = x.rem_euclid(16) as u8;
            let local_z = z.rem_euclid(16) as u8;
            let local_y = y as u8;
            let block_light = column.block_light(local_x, local_y, local_z).unwrap_or(0);
            let sky_light = column.sky_light(local_x, local_y, local_z).unwrap_or(0);
            if column
                .set_block_data(
                    local_x,
                    local_y,
                    local_z,
                    block_id,
                    metadata,
                    block_light,
                    sky_light,
                )
                .is_ok()
            {
                applied += 1;
            }
        }
        applied
    }

    /// Snapshot of the edits inside chunk `(chunk_x, chunk_z)`.
    #[must_use]
    pub fn edits_in_chunk(&self, chunk_x: i32, chunk_z: i32) -> Vec<BlockEdit> {
        self.lock()
            .iter()
            .filter(|((x, _, z), _)| x.div_euclid(16) == chunk_x && z.div_euclid(16) == chunk_z)
            .map(|(&(x, y, z), &(block_id, metadata))| BlockEdit {
                x,
                y,
                z,
                block_id,
                metadata,
            })
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, EditMap> {
        match self.edits.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// [`WorldSource`] decorator that applies an [`EditOverlay`] to every column.
///
/// Edits for chunks that do not exist in the inner source never create a
/// chunk: the inner `Ok(None)` is returned unchanged.
pub struct OverlayWorldSource {
    inner: Arc<dyn WorldSource>,
    overlay: Arc<EditOverlay>,
}

impl OverlayWorldSource {
    /// Wraps `inner`, applying `overlay` to served columns.
    #[must_use]
    pub fn new(inner: Arc<dyn WorldSource>, overlay: Arc<EditOverlay>) -> Self {
        Self { inner, overlay }
    }
}

impl WorldSource for OverlayWorldSource {
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError> {
        let Some(mut column) = self.inner.chunk(chunk_x, chunk_z)? else {
            return Ok(None);
        };
        self.overlay.apply(chunk_x, chunk_z, &mut column);
        Ok(Some(column))
    }
}

/// One observable action of [`ServerRuntime::tick`].
#[derive(Debug)]
pub enum RuntimeEvent {
    /// A bounded connection slot was accepted.
    Accepted { peer: SocketAddr },
    /// A connection ended; `error` is set for timeout/protocol failures.
    Closed {
        peer: SocketAddr,
        error: Option<ServerError>,
    },
    /// A chat line was rebroadcast to the other clients.
    ChatBroadcast {
        from: SocketAddr,
        message: JavaString,
        recipients: usize,
    },
    /// A block edit was stored in the overlay and broadcast as `tv`.
    BlockBroadcast {
        from: SocketAddr,
        edit: BlockEdit,
        recipients: usize,
    },
    /// A block edit was rejected by the overlay (limit or bad value).
    EditRejected {
        from: SocketAddr,
        edit: BlockEdit,
        error: EditError,
    },
}

/// Per-tick driver over [`Server`] and its [`ServerConnection`]s.
///
/// The binary calls [`ServerRuntime::tick`] once every [`TICK_DURATION`];
/// tests drive it the same way with scripted clients.
pub struct ServerRuntime {
    server: Server,
    overlay: Arc<EditOverlay>,
    connections: Vec<ServerConnection>,
}

impl ServerRuntime {
    /// Binds `addr` with `config` over `world` and an overlay of `max_edits`.
    pub fn bind(
        addr: impl ToSocketAddrs,
        config: ServerConfig,
        world: Arc<dyn WorldSource>,
        max_edits: usize,
    ) -> Result<Self, ServerError> {
        let overlay = Arc::new(EditOverlay::new(max_edits));
        let world: Arc<dyn WorldSource> =
            Arc::new(OverlayWorldSource::new(world, Arc::clone(&overlay)));
        let server = Server::bind(addr, config, world)?;
        Ok(Self {
            server,
            overlay,
            connections: Vec::new(),
        })
    }

    /// The bound local address.
    pub fn local_addr(&self) -> Result<SocketAddr, ServerError> {
        self.server.local_addr()
    }

    /// The shared edit overlay.
    #[must_use]
    pub fn overlay(&self) -> &Arc<EditOverlay> {
        &self.overlay
    }

    /// Number of live connections.
    #[must_use]
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Advances the server by one tick: accepts pending connections, ticks
    /// every connection, applies chat/block-edit broadcasts and drops closed
    /// connections.
    pub fn tick(&mut self) -> Result<Vec<RuntimeEvent>, ServerError> {
        let mut events = Vec::new();
        loop {
            match self.server.try_accept() {
                Ok(Some(connection)) => {
                    events.push(RuntimeEvent::Accepted {
                        peer: connection.peer_addr(),
                    });
                    self.connections.push(connection);
                }
                Ok(None) => break,
                Err(ServerError::ConnectionLimit { .. }) => break,
                Err(error) => return Err(error),
            }
        }

        let mut chats: Vec<(usize, SocketAddr, JavaString)> = Vec::new();
        let mut edits: Vec<(SocketAddr, BlockEdit)> = Vec::new();
        for index in 0..self.connections.len() {
            let peer = self.connections[index].peer_addr();
            match self.connections[index].tick() {
                Ok(ticked) => {
                    for event in ticked {
                        match event {
                            ServerEvent::Packet(Packet::Chat { message }) => {
                                chats.push((index, peer, message));
                            }
                            ServerEvent::Packet(Packet::MineBlock {
                                status: 2, x, y, z, ..
                            }) => {
                                edits.push((
                                    peer,
                                    BlockEdit {
                                        x,
                                        y,
                                        z,
                                        block_id: 0,
                                        metadata: 0,
                                    },
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                Err(error) => events.push(RuntimeEvent::Closed {
                    peer,
                    error: Some(error),
                }),
            }
        }

        for (sender, from, message) in chats {
            let packet = Packet::Chat {
                message: message.clone(),
            };
            let recipients = self.broadcast(Some(sender), &packet);
            events.push(RuntimeEvent::ChatBroadcast {
                from,
                message,
                recipients,
            });
        }

        for (from, edit) in edits {
            match self
                .overlay
                .set(edit.x, edit.y, edit.z, edit.block_id, edit.metadata)
            {
                Ok(()) => {
                    let packet = Packet::SetBlock {
                        x: edit.x,
                        y: edit.y,
                        z: edit.z,
                        block_id: i32::from(edit.block_id),
                        metadata: i32::from(edit.metadata),
                    };
                    // The digging client already removed the block locally;
                    // the echo is harmless and keeps every client consistent.
                    let recipients = self.broadcast(None, &packet);
                    events.push(RuntimeEvent::BlockBroadcast {
                        from,
                        edit,
                        recipients,
                    });
                }
                Err(error) => events.push(RuntimeEvent::EditRejected { from, edit, error }),
            }
        }

        self.connections
            .retain(|connection| connection.state() != ServerState::Closed);
        Ok(events)
    }

    /// Sends `packet` to every connection except `exclude`; returns how many
    /// sends succeeded. A full outgoing queue drops the packet for that peer.
    fn broadcast(&mut self, exclude: Option<usize>, packet: &Packet) -> usize {
        let mut recipients = 0;
        for (index, connection) in self.connections.iter_mut().enumerate() {
            if Some(index) == exclude {
                continue;
            }
            if connection.send(packet).is_ok() {
                recipients += 1;
            }
        }
        recipients
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column_with_data() -> ChunkColumn {
        let mut column = ChunkColumn::new();
        column.set_block_data(1, 64, 2, 5, 1, 7, 9).unwrap();
        column
    }

    #[test]
    fn overlay_rejects_new_edits_at_the_limit_but_updates_existing_ones() {
        let overlay = EditOverlay::new(2);
        overlay.set(0, 64, 0, 1, 0).unwrap();
        overlay.set(1, 64, 0, 2, 0).unwrap();
        assert_eq!(
            overlay.set(2, 64, 0, 3, 0),
            Err(EditError::LimitReached { max: 2 })
        );
        assert_eq!(overlay.len(), 2);
        overlay.set(0, 64, 0, 3, 4).unwrap();
        assert_eq!(overlay.get(0, 64, 0), Some((3, 4)));
        assert_eq!(overlay.len(), 2);
    }

    #[test]
    fn overlay_validates_y_and_metadata_without_storing() {
        let overlay = EditOverlay::with_default_limit();
        assert_eq!(
            overlay.set(0, 128, 0, 1, 0),
            Err(EditError::InvalidY { y: 128 })
        );
        assert_eq!(
            overlay.set(0, -1, 0, 1, 0),
            Err(EditError::InvalidY { y: -1 })
        );
        assert_eq!(
            overlay.set(0, 64, 0, 1, 16),
            Err(EditError::InvalidMetadata { value: 16 })
        );
        assert!(overlay.is_empty());
    }

    #[test]
    fn overlay_applies_only_to_its_chunk_and_keeps_light() {
        let overlay = EditOverlay::new(8);
        overlay.set(1, 64, 2, 3, 4).unwrap();
        overlay.set(-1, 64, 2, 5, 6).unwrap();
        let mut column = column_with_data();
        assert_eq!(overlay.apply(0, 0, &mut column), 1);
        assert_eq!(column.block(1, 64, 2).unwrap(), 3);
        assert_eq!(column.metadata(1, 64, 2).unwrap(), 4);
        assert_eq!(column.block_light(1, 64, 2).unwrap(), 7);
        assert_eq!(column.sky_light(1, 64, 2).unwrap(), 9);
        assert_eq!(overlay.apply(-1, 0, &mut column), 1);
        assert_eq!(overlay.edits_in_chunk(0, 0).len(), 1);
        overlay.clear();
        assert!(overlay.is_empty());
    }
}
