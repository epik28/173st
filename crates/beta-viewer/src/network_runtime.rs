//! Viewer network runtime for the accepted NET-001/NET-002 stack (NET-003-A01).
//!
//! Drives one [`ClientConnection`] from the 20 Hz game loop and turns the
//! accepted clientbound packet subset into bounded viewer state:
//!
//! - `0x32 se` (chunk visibility) is recorded before any `0x33 ef` may touch
//!   that chunk; an `ef` without a prior `se` for the same chunk is a typed
//!   error that closes the connection.
//! - `0x33 ef` is decoded into a [`ChunkData`] column and published into the
//!   bounded [`BlockScene`] plus the `SceneChunk` mirror in one step. Every
//!   failure path leaves both untouched (the candidate is built first).
//! - `0x35 tv` and `0x34 wu` edits are applied with the native masks
//!   (`id as u8`, `metadata & 15`) and published atomically.
//! - Player pose changes are sent as at most one `0x0D ev` / `0x0B af` /
//!   `0x0C vh` / `0x0A ig` packet per tick, selected exactly like native
//!   `tk.am()` (EntityPlayerSP): `ev` when both moved and rotated, `af` when
//!   only moved, `vh` when only rotated, `ig` when only on-ground changed.
//!   The pose fields are the native packet fields: `y` is the bounding-box
//!   minimum, `stance` is the player position y, rotations are `f32`.
//! - Chat, health, container close, disconnect and end-of-stream are surfaced
//!   as bounded events; any connection/protocol/scene error moves the runtime
//!   to an explicit [`NetworkState::Closed`] with a stored reason and never
//!   panics.
//!
//! The scene window is the 5x5 maximum the viewer renderer and `BlockScene`
//! support ([`MAX_SCENE_EDGE`]); it is centred on the spawn chunk (or the
//! first announced chunk) and stays fixed for the session. Chunks the server
//! announces outside that window are decoded and validated but not kept, so a
//! default 21x21 join stays bounded.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::net::ToSocketAddrs;
use std::time::{Duration, Instant};

use beta_core::block::{BlockError, BlockScene, BlockSceneBounds, BlockSceneChunk};
use beta_core::chunk::{BlockData, ChunkData, ChunkError, split_block_coord};
use beta_protocol::connection::{
    ClientConnection, ClientEvent, ConnectionConfig, ConnectionError, LoginInfo, PlayerState,
};
use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::server::{CHUNK_BLOCKS, CHUNK_NIBBLES, ChunkColumn, WorldSourceError};
use beta_view::SceneChunk;

/// Native game-loop rate (`fd` ticks): 20 ticks per second.
pub const TICKS_PER_SECOND: u64 = 20;

/// Wall-clock budget of one game tick (50 ms).
pub const TICK_DURATION: Duration = Duration::from_millis(1000 / TICKS_PER_SECOND);

/// Largest scene edge the renderer and `BlockScene` accept (5x5 chunks).
pub const MAX_SCENE_EDGE: u8 = 5;

/// Default bound on chunks announced by `se` but not yet unloaded.
pub const MAX_ANNOUNCED_CHUNKS: usize = 4096;

/// Default bound on queued runtime events between ticks.
pub const MAX_EVENTS: usize = 256;

/// Default bound on retained chat lines.
pub const MAX_CHAT_LINES: usize = 64;

/// Runtime states of the viewer-side connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkState {
    /// No connection was opened yet.
    Disconnected,
    /// TCP is up; handshake/login (`mp -> nz`) is in progress.
    Connecting,
    /// The server's `nz` was applied; the game stream is running.
    Playing,
    /// The session ended: clean disconnect, end of stream or a typed error.
    Closed,
}

/// One player pose in the native movement-packet field layout.
///
/// `y` is the bounding-box minimum (`af.b` / `ev.b`), `stance` is the player
/// position y (`af.d` / `ev.d`), and the rotations are the native `f32`
/// degrees. [`Self::from_motion`] builds it the way native `tk.am()` reads
/// `EntityPlayerSP`: `y` from the collision box, `stance` from the position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerPose {
    pub x: f64,
    pub y: f64,
    pub stance: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl PlayerPose {
    /// Builds a pose from the viewer motion state: position is feet-centre,
    /// `bbox_min_y` is the collision-box bottom, rotations are native degrees.
    #[must_use]
    pub fn from_motion(
        position: [f64; 3],
        bbox_min_y: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    ) -> Self {
        Self {
            x: position[0],
            y: bbox_min_y,
            stance: position[1],
            z: position[2],
            yaw,
            pitch,
            on_ground,
        }
    }

    /// Rebuilds a pose from a server-reported [`PlayerState`] (the join `ev`
    /// echo already carries the native packet fields).
    #[must_use]
    pub fn from_player(state: &PlayerState) -> Self {
        Self {
            x: state.x,
            y: state.y,
            stance: state.stance,
            z: state.z,
            yaw: state.yaw,
            pitch: state.pitch,
            on_ground: state.on_ground,
        }
    }
}

/// Native `tk.am()` packet choice: at most one movement packet per tick.
///
/// `last` is the pose of the previous send (`None` before the first one). The
/// payload keeps the native `f64` position bits and `f32` rotation bits; no
/// extra rounding is applied here.
#[must_use]
pub fn native_move_packet(current: PlayerPose, last: Option<PlayerPose>) -> Option<Packet> {
    let Some(last) = last else {
        return Some(Packet::PlayerPositionAndRotation {
            x: current.x,
            y: current.y,
            stance: current.stance,
            z: current.z,
            yaw: current.yaw,
            pitch: current.pitch,
            on_ground: current.on_ground,
        });
    };
    let moved = current.x != last.x
        || current.y != last.y
        || current.stance != last.stance
        || current.z != last.z;
    let rotated = current.yaw != last.yaw || current.pitch != last.pitch;
    if moved && rotated {
        Some(Packet::PlayerPositionAndRotation {
            x: current.x,
            y: current.y,
            stance: current.stance,
            z: current.z,
            yaw: current.yaw,
            pitch: current.pitch,
            on_ground: current.on_ground,
        })
    } else if moved {
        Some(Packet::PlayerPosition {
            x: current.x,
            y: current.y,
            stance: current.stance,
            z: current.z,
            on_ground: current.on_ground,
        })
    } else if rotated {
        Some(Packet::PlayerRotation {
            yaw: current.yaw,
            pitch: current.pitch,
            on_ground: current.on_ground,
        })
    } else if current.on_ground != last.on_ground {
        Some(Packet::PlayerMovement {
            on_ground: current.on_ground,
        })
    } else {
        None
    }
}

/// Tunables of one [`NetworkRuntime`]. The connection limits come from the
/// accepted [`ConnectionConfig`]; the scene bounds are the viewer's own.
#[derive(Debug, Clone)]
pub struct NetworkConfig {
    /// Login name, timeouts and packet-queue bounds of the connection.
    pub connection: ConnectionConfig,
    /// Bound on `se`-announced chunks (each entry is a coordinate pair).
    pub max_announced_chunks: usize,
    /// Bound on queued runtime events between ticks.
    pub max_events: usize,
    /// Bound on retained chat lines.
    pub max_chat_lines: usize,
    /// Scene window edge in chunks (`1..=5`).
    pub scene_edge: u8,
}

impl NetworkConfig {
    /// Defaults for `username`: native limits plus a 5x5 scene window.
    #[must_use]
    pub fn new(username: impl Into<JavaString>) -> Self {
        Self {
            connection: ConnectionConfig::new(username),
            max_announced_chunks: MAX_ANNOUNCED_CHUNKS,
            max_events: MAX_EVENTS,
            max_chat_lines: MAX_CHAT_LINES,
            scene_edge: MAX_SCENE_EDGE,
        }
    }
}

/// Typed failures of the viewer network runtime.
#[derive(Debug)]
pub enum NetworkError {
    /// The accepted connection loop failed (I/O, codec, wrong side, ...).
    Connection(ConnectionError),
    /// More chunks are announced than the configured bound allows.
    AnnouncedChunksOverflow { limit: usize },
    /// `ef` arrived for a chunk that no `se` announced first.
    ChunkWithoutVisibility { chunk_x: i32, chunk_z: i32 },
    /// The `ef` payload did not fit its column/region description.
    Column(WorldSourceError),
    /// The decoded column could not be stored as `ChunkData`.
    Chunk(ChunkError),
    /// The bounded block scene rejected the candidate.
    Block(BlockError),
    /// A block edit target is outside the 0..128 build height.
    InvalidBlockY { y: i32 },
    /// `wu` carried fewer positions/ids/metadata entries than its count.
    MultipleBlockCountMismatch {
        count: usize,
        positions: usize,
        ids: usize,
        metadata: usize,
    },
    /// A block edit targeted a chunk inside the window that is not loaded.
    SceneChunkUnloaded { chunk_x: i32, chunk_z: i32 },
    /// A connection was already opened on this runtime.
    AlreadyConnected,
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(error) => write!(f, "{error}"),
            Self::AnnouncedChunksOverflow { limit } => {
                write!(f, "more than {limit} chunks announced by se")
            }
            Self::ChunkWithoutVisibility { chunk_x, chunk_z } => write!(
                f,
                "ef for chunk ({chunk_x}, {chunk_z}) before its se visibility"
            ),
            Self::Column(error) => write!(f, "chunk column: {error}"),
            Self::Chunk(error) => write!(f, "chunk data: {error}"),
            Self::Block(error) => write!(f, "block scene: {error}"),
            Self::InvalidBlockY { y } => write!(f, "block edit y={y} outside 0..128"),
            Self::MultipleBlockCountMismatch {
                count,
                positions,
                ids,
                metadata,
            } => write!(
                f,
                "wu count {count} exceeds positions={positions} ids={ids} metadata={metadata}"
            ),
            Self::SceneChunkUnloaded { chunk_x, chunk_z } => {
                write!(f, "block edit for unloaded chunk ({chunk_x}, {chunk_z})")
            }
            Self::AlreadyConnected => f.write_str("a connection is already open"),
        }
    }
}

impl std::error::Error for NetworkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Connection(error) => Some(error),
            Self::Column(error) => Some(error),
            Self::Chunk(error) => Some(error),
            Self::Block(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ConnectionError> for NetworkError {
    fn from(error: ConnectionError) -> Self {
        Self::Connection(error)
    }
}

impl From<WorldSourceError> for NetworkError {
    fn from(error: WorldSourceError) -> Self {
        Self::Column(error)
    }
}

impl From<ChunkError> for NetworkError {
    fn from(error: ChunkError) -> Self {
        Self::Chunk(error)
    }
}

impl From<BlockError> for NetworkError {
    fn from(error: BlockError) -> Self {
        Self::Block(error)
    }
}

/// One observable outcome of [`NetworkRuntime::tick`].
#[derive(Debug, Clone, PartialEq)]
pub enum NetworkEvent {
    /// The TCP connection was opened.
    Connected,
    /// The server's `nz` login response was applied.
    LoggedIn {
        entity_id: i32,
        username: JavaString,
        seed: i64,
        dimension: i8,
    },
    /// A chunk column was published into the bounded scene.
    ChunkLoaded { chunk_x: i32, chunk_z: i32 },
    /// A chunk column was valid but outside the 5x5 scene window.
    ChunkSkipped { chunk_x: i32, chunk_z: i32 },
    /// A chunk left the scene on `se` visible=false.
    ChunkUnloaded { chunk_x: i32, chunk_z: i32 },
    /// A block edit was published.
    BlockChanged { x: i32, y: i32, z: i32 },
    /// A block edit targeted a chunk outside the scene window and was skipped.
    BlockEditSkipped { x: i32, y: i32, z: i32 },
    /// A chat line arrived (also retained in the bounded chat log).
    Chat { message: JavaString },
    /// The server set the player health.
    Health { health: i32 },
    /// The server closed a container window.
    CloseContainer { window_id: i32 },
    /// One movement packet was queued by the pose sender.
    PoseSent { packet_id: u8 },
    /// An `lz` keep-alive was queued by the 20-tick timer.
    KeepAlive,
    /// The server sent `0xFF yr`.
    Disconnected { reason: JavaString },
    /// The peer closed the stream.
    EndOfStream,
    /// The runtime is closed; `reason` is the stored error text when the
    /// close was caused by a failure.
    Closed { reason: String },
}

/// One viewer-side network session over the accepted [`ClientConnection`].
pub struct NetworkRuntime {
    config: NetworkConfig,
    state: NetworkState,
    connection: Option<ClientConnection>,
    login: Option<LoginInfo>,
    server_player: Option<PlayerState>,
    spawn: Option<(i32, i32, i32)>,
    scene_bounds: Option<BlockSceneBounds>,
    announced: BTreeSet<(i32, i32)>,
    chunks: BTreeMap<(i32, i32), ChunkData>,
    block_scene: Option<BlockScene>,
    scene_revision: u64,
    pending_pose: Option<PlayerPose>,
    last_sent_pose: Option<PlayerPose>,
    events: VecDeque<NetworkEvent>,
    chat: Vec<JavaString>,
    health: Option<i32>,
    last_error: Option<String>,
    ticks: u64,
    skipped_chunks: usize,
    skipped_edits: usize,
}

impl NetworkRuntime {
    /// Creates a [`NetworkState::Disconnected`] runtime; call [`Self::connect`].
    #[must_use]
    pub fn new(config: NetworkConfig) -> Self {
        Self {
            config,
            state: NetworkState::Disconnected,
            connection: None,
            login: None,
            server_player: None,
            spawn: None,
            scene_bounds: None,
            announced: BTreeSet::new(),
            chunks: BTreeMap::new(),
            block_scene: None,
            scene_revision: 0,
            pending_pose: None,
            last_sent_pose: None,
            events: VecDeque::new(),
            chat: Vec::new(),
            health: None,
            last_error: None,
            ticks: 0,
            skipped_chunks: 0,
            skipped_edits: 0,
        }
    }

    /// Opens the TCP connection and queues the native `mp` pre-login packet
    /// (`Disconnected -> Connecting`). On failure the runtime is `Closed`
    /// with the error stored and the error returned.
    pub fn connect(&mut self, addr: impl ToSocketAddrs) -> Result<(), NetworkError> {
        if self.connection.is_some() {
            return Err(NetworkError::AlreadyConnected);
        }
        self.state = NetworkState::Connecting;
        match ClientConnection::connect_with(addr, self.config.connection.clone()) {
            Ok(connection) => {
                self.connection = Some(connection);
                self.push_event(NetworkEvent::Connected);
                Ok(())
            }
            Err(error) => {
                let error = NetworkError::Connection(error);
                self.fail(&error);
                Err(error)
            }
        }
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> NetworkState {
        self.state
    }

    /// Whether the session has ended.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.state == NetworkState::Closed
    }

    /// Stored reason of the last failure, if the session ended with an error.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Login data applied from the server's `nz`, once in `Playing`.
    #[must_use]
    pub fn login(&self) -> Option<&LoginInfo> {
        self.login.as_ref()
    }

    /// Last player pose the server reported (`ev`/`af`/`vh`/`ig` join echo).
    #[must_use]
    pub fn server_player(&self) -> Option<&PlayerState> {
        self.server_player.as_ref()
    }

    /// Number of chunk columns currently published in the scene.
    #[must_use]
    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    /// Chunks announced by `se` but not unloaded.
    #[must_use]
    pub fn announced_chunks(&self) -> usize {
        self.announced.len()
    }

    /// Valid chunks outside the bounded window that were decoded and dropped.
    #[must_use]
    pub fn skipped_chunks(&self) -> usize {
        self.skipped_chunks
    }

    /// Block edits outside the bounded window that were skipped.
    #[must_use]
    pub fn skipped_edits(&self) -> usize {
        self.skipped_edits
    }

    /// Successful scene publications (monotonic).
    #[must_use]
    pub fn scene_revision(&self) -> u64 {
        self.scene_revision
    }

    /// Ticks driven so far.
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Retained chat lines (bounded by [`NetworkConfig::max_chat_lines`]).
    #[must_use]
    pub fn chat(&self) -> &[JavaString] {
        &self.chat
    }

    /// Last health sent by the server (`0x08 eu`).
    #[must_use]
    pub fn health(&self) -> Option<i32> {
        self.health
    }

    /// The published bounded block scene.
    #[must_use]
    pub fn block_scene(&self) -> Option<&BlockScene> {
        self.block_scene.as_ref()
    }

    /// One published chunk column.
    #[must_use]
    pub fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Option<&ChunkData> {
        self.chunks.get(&(chunk_x, chunk_z))
    }

    /// Published chunks in deterministic coordinate order.
    #[must_use]
    pub fn chunks(&self) -> &BTreeMap<(i32, i32), ChunkData> {
        &self.chunks
    }

    /// The `SceneChunk` mirror a viewer `Scene` can be built from.
    #[must_use]
    pub fn scene_chunks(&self) -> Vec<SceneChunk> {
        self.chunks
            .iter()
            .map(|(&(x, z), data)| SceneChunk {
                x,
                z,
                data: data.clone(),
            })
            .collect()
    }

    /// One block from the published scene, or `None` for an unloaded chunk
    /// or a y outside the build height.
    #[must_use]
    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockData> {
        let y = u8::try_from(y).ok()?;
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        self.chunks
            .get(&(chunk_x, chunk_z))?
            .get(local_x, y, local_z)
            .ok()
    }

    /// Records the next pose to send. Only the latest pose before a tick is
    /// kept, so at most one movement packet leaves per tick.
    pub fn set_player_pose(&mut self, pose: PlayerPose) {
        self.pending_pose = Some(pose);
    }

    /// Queues one chat line (`0x03 pe`).
    pub fn send_chat(&mut self, message: impl Into<JavaString>) -> Result<(), NetworkError> {
        self.send(&Packet::Chat {
            message: message.into(),
        })
    }

    /// Best-effort `0xFF` then closes the session.
    pub fn disconnect(&mut self, reason: impl Into<JavaString>) {
        if let Some(connection) = &mut self.connection {
            let _ = connection.send(&Packet::Disconnect {
                reason: reason.into(),
            });
        }
        self.close("client requested disconnect");
    }

    /// Closes the session (idempotent).
    pub fn close(&mut self, reason: &str) {
        if let Some(connection) = &mut self.connection {
            connection.close();
        }
        if self.state != NetworkState::Closed {
            self.state = NetworkState::Closed;
            self.push_event(NetworkEvent::Closed {
                reason: reason.to_owned(),
            });
        }
    }

    /// Advances the session by one 20 Hz tick and returns the drained events.
    ///
    /// Drains at most one `ClientConnection::tick` (the native 100-packet
    /// dispatch limit), applies every packet in wire order, then sends at
    /// most one movement packet for the latest pose. Errors close the
    /// runtime; they are never panics.
    pub fn tick(&mut self) -> Vec<NetworkEvent> {
        if !matches!(self.state, NetworkState::Connecting | NetworkState::Playing) {
            return self.take_events();
        }
        self.ticks = self.ticks.wrapping_add(1);
        let result = match self.connection.as_mut() {
            Some(connection) => connection.tick(),
            None => Err(ConnectionError::Closed),
        };
        match result {
            Ok(events) => {
                for event in events {
                    if let Err(error) = self.handle_client_event(event) {
                        self.fail(&error);
                        break;
                    }
                }
            }
            Err(error) => self.fail(&NetworkError::Connection(error)),
        }
        if self.state == NetworkState::Playing {
            self.send_pose_if_due();
        }
        self.take_events()
    }

    fn send_pose_if_due(&mut self) {
        let Some(pose) = self.pending_pose else {
            return;
        };
        if self.last_sent_pose == Some(pose) {
            return;
        }
        let Some(packet) = native_move_packet(pose, self.last_sent_pose) else {
            return;
        };
        let packet_id = packet.id();
        match self.send(&packet) {
            Ok(()) => {
                self.last_sent_pose = Some(pose);
                self.push_event(NetworkEvent::PoseSent { packet_id });
            }
            Err(error) => self.fail(&error),
        }
    }

    fn send(&mut self, packet: &Packet) -> Result<(), NetworkError> {
        match self.connection.as_mut() {
            Some(connection) => connection.send(packet).map_err(NetworkError::Connection),
            None => Err(NetworkError::Connection(ConnectionError::Closed)),
        }
    }

    fn handle_client_event(&mut self, event: ClientEvent) -> Result<(), NetworkError> {
        match event {
            ClientEvent::LoggedIn(info) => {
                self.state = NetworkState::Playing;
                self.login = Some(info.clone());
                self.push_event(NetworkEvent::LoggedIn {
                    entity_id: info.entity_id,
                    username: info.username,
                    seed: info.seed,
                    dimension: info.dimension,
                });
            }
            ClientEvent::Packet(packet) => self.handle_packet(packet)?,
            ClientEvent::Disconnect(reason) => {
                self.state = NetworkState::Closed;
                self.push_event(NetworkEvent::Disconnected { reason });
            }
            ClientEvent::EndOfStream => {
                self.state = NetworkState::Closed;
                self.push_event(NetworkEvent::EndOfStream);
            }
            ClientEvent::KeepAliveSent => self.push_event(NetworkEvent::KeepAlive),
        }
        Ok(())
    }

    fn handle_packet(&mut self, packet: Packet) -> Result<(), NetworkError> {
        match packet {
            Packet::SetChunkVisibility {
                chunk_x,
                chunk_z,
                visible,
            } => self.set_chunk_visibility(chunk_x, chunk_z, visible)?,
            Packet::Chunk {
                x,
                y,
                z,
                size_x,
                size_y,
                size_z,
                compressed_data,
                ..
            } => self.apply_chunk((x, y, z), (size_x, size_y, size_z), &compressed_data)?,
            Packet::SetBlock {
                x,
                y,
                z,
                block_id,
                metadata,
            } => self.apply_set_block(x, y, z, block_id, metadata)?,
            Packet::SetMultipleBlocks {
                x,
                y,
                count,
                positions,
                block_ids,
                metadata,
            } => self.apply_multiple_blocks(x, y, count, &positions, &block_ids, &metadata)?,
            Packet::Chat { message } => {
                if self.chat.len() >= self.config.max_chat_lines {
                    self.chat.remove(0);
                }
                self.chat.push(message.clone());
                self.push_event(NetworkEvent::Chat { message });
            }
            Packet::SetHealth { health } => {
                self.health = Some(health);
                self.push_event(NetworkEvent::Health { health });
            }
            Packet::CloseContainer { window_id } => {
                self.push_event(NetworkEvent::CloseContainer { window_id });
            }
            Packet::SpawnPosition { x, y, z } if self.spawn.is_none() => {
                self.spawn = Some((x, y, z));
                if self.scene_bounds.is_none() {
                    self.ensure_scene_origin((x.div_euclid(16), z.div_euclid(16)))?;
                }
            }
            Packet::SpawnPosition { .. } => {}
            Packet::PlayerPosition { .. }
            | Packet::PlayerRotation { .. }
            | Packet::PlayerPositionAndRotation { .. }
            | Packet::PlayerMovement { .. } => {
                if let Some(connection) = &self.connection {
                    self.server_player = Some(connection.player().clone());
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn set_chunk_visibility(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        visible: bool,
    ) -> Result<(), NetworkError> {
        if visible {
            if !self.announced.contains(&(chunk_x, chunk_z))
                && self.announced.len() >= self.config.max_announced_chunks
            {
                return Err(NetworkError::AnnouncedChunksOverflow {
                    limit: self.config.max_announced_chunks,
                });
            }
            self.announced.insert((chunk_x, chunk_z));
            if self.scene_bounds.is_none() {
                let center = self
                    .spawn
                    .map(|(x, _, z)| (x.div_euclid(16), z.div_euclid(16)))
                    .unwrap_or((chunk_x, chunk_z));
                self.ensure_scene_origin(center)?;
            }
        } else {
            if self.chunks.contains_key(&(chunk_x, chunk_z)) {
                let mut next = self.chunks.clone();
                next.remove(&(chunk_x, chunk_z));
                self.publish_chunks(next)?;
                self.push_event(NetworkEvent::ChunkUnloaded { chunk_x, chunk_z });
            }
            self.announced.remove(&(chunk_x, chunk_z));
        }
        Ok(())
    }

    fn ensure_scene_origin(&mut self, center: (i32, i32)) -> Result<(), NetworkError> {
        if self.scene_bounds.is_some() {
            return Ok(());
        }
        let edge = self.config.scene_edge.clamp(1, MAX_SCENE_EDGE);
        let half = i32::from(edge / 2);
        let min_x = center
            .0
            .checked_sub(half)
            .ok_or(BlockError::InvalidBounds)?;
        let min_z = center
            .1
            .checked_sub(half)
            .ok_or(BlockError::InvalidBounds)?;
        self.scene_bounds = Some(BlockSceneBounds::new(min_x, min_z, edge, edge)?);
        Ok(())
    }

    fn in_scene(&self, chunk_x: i32, chunk_z: i32) -> bool {
        let Some(bounds) = self.scene_bounds else {
            return false;
        };
        i64::from(chunk_x) >= i64::from(bounds.min_chunk_x)
            && i64::from(chunk_z) >= i64::from(bounds.min_chunk_z)
            && i64::from(chunk_x) < i64::from(bounds.min_chunk_x) + i64::from(bounds.width)
            && i64::from(chunk_z) < i64::from(bounds.min_chunk_z) + i64::from(bounds.depth)
    }

    /// Decodes one `ef` payload into a candidate column, then publishes it (or
    /// drops it outside the window) only after every step succeeded.
    fn apply_chunk(
        &mut self,
        origin: (i32, i32, i32),
        dims: (i32, i32, i32),
        payload: &[u8],
    ) -> Result<(), NetworkError> {
        let (x, _, z) = origin;
        let (chunk_x, chunk_z) = (x.div_euclid(16), z.div_euclid(16));
        if !self.announced.contains(&(chunk_x, chunk_z)) {
            return Err(NetworkError::ChunkWithoutVisibility { chunk_x, chunk_z });
        }
        let mut column = match self.chunks.get(&(chunk_x, chunk_z)) {
            Some(data) => {
                let (blocks, metadata, block_light, sky_light) = data.raw_arrays();
                ChunkColumn::from_native_arrays(
                    blocks.to_vec(),
                    metadata.to_vec(),
                    block_light.to_vec(),
                    sky_light.to_vec(),
                )?
            }
            None => ChunkColumn::from_native_arrays(
                vec![0; CHUNK_BLOCKS],
                vec![0; CHUNK_NIBBLES],
                vec![0; CHUNK_NIBBLES],
                vec![0; CHUNK_NIBBLES],
            )?,
        };
        column.apply_payload(origin, dims, payload)?;
        let data = {
            let (blocks, metadata, block_light, sky_light) = column.native_arrays();
            ChunkData::from_raw(
                blocks.to_vec(),
                metadata.to_vec(),
                block_light.to_vec(),
                sky_light.to_vec(),
            )?
        };
        if self.in_scene(chunk_x, chunk_z) {
            let mut next = self.chunks.clone();
            next.insert((chunk_x, chunk_z), data);
            self.publish_chunks(next)?;
            self.push_event(NetworkEvent::ChunkLoaded { chunk_x, chunk_z });
        } else {
            self.skipped_chunks += 1;
            self.push_event(NetworkEvent::ChunkSkipped { chunk_x, chunk_z });
        }
        Ok(())
    }

    fn apply_set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        block_id: i32,
        metadata: i32,
    ) -> Result<(), NetworkError> {
        if !(0..128).contains(&y) {
            return Err(NetworkError::InvalidBlockY { y });
        }
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        if !self.in_scene(chunk_x, chunk_z) {
            self.skipped_edits += 1;
            self.push_event(NetworkEvent::BlockEditSkipped { x, y, z });
            return Ok(());
        }
        if !self.chunks.contains_key(&(chunk_x, chunk_z)) {
            return Err(NetworkError::SceneChunkUnloaded { chunk_x, chunk_z });
        }
        let mut next = self.chunks.clone();
        {
            let chunk = next
                .get_mut(&(chunk_x, chunk_z))
                .ok_or(NetworkError::SceneChunkUnloaded { chunk_x, chunk_z })?;
            let current = chunk.get(local_x, y as u8, local_z)?;
            chunk.set(
                local_x,
                y as u8,
                local_z,
                BlockData {
                    // Native `lm.a`: the id is stored as a byte and the
                    // metadata nibble is masked with 15 (`wi.a`).
                    id: block_id as u8,
                    metadata: (metadata & 15) as u8,
                    block_light: current.block_light,
                    sky_light: current.sky_light,
                },
            )?;
        }
        self.publish_chunks(next)?;
        self.push_event(NetworkEvent::BlockChanged { x, y, z });
        Ok(())
    }

    fn apply_multiple_blocks(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
        count: i32,
        positions: &[i16],
        block_ids: &[u8],
        metadata: &[u8],
    ) -> Result<(), NetworkError> {
        let count = usize::try_from(count).unwrap_or(0);
        if positions.len() < count || block_ids.len() < count || metadata.len() < count {
            return Err(NetworkError::MultipleBlockCountMismatch {
                count,
                positions: positions.len(),
                ids: block_ids.len(),
                metadata: metadata.len(),
            });
        }
        if !self.in_scene(chunk_x, chunk_z) {
            self.skipped_edits += count;
            return Ok(());
        }
        if !self.chunks.contains_key(&(chunk_x, chunk_z)) {
            return Err(NetworkError::SceneChunkUnloaded { chunk_x, chunk_z });
        }
        let mut next = self.chunks.clone();
        {
            let chunk = next
                .get_mut(&(chunk_x, chunk_z))
                .ok_or(NetworkError::SceneChunkUnloaded { chunk_x, chunk_z })?;
            for index in 0..count {
                let packed = positions[index] as u16;
                // Native `nb.a(wu)`: dx = s >> 12 & 15, dz = s >> 8 & 15,
                // dy = s & 255; ids are bytes, metadata is masked by `wi`.
                let dx = ((packed >> 12) & 15) as u8;
                let dz = ((packed >> 8) & 15) as u8;
                let dy = (packed & 255) as u8;
                if u16::from(dy) >= 128 {
                    return Err(NetworkError::InvalidBlockY { y: i32::from(dy) });
                }
                let current = chunk.get(dx, dy, dz)?;
                chunk.set(
                    dx,
                    dy,
                    dz,
                    BlockData {
                        id: block_ids[index],
                        metadata: metadata[index] & 15,
                        block_light: current.block_light,
                        sky_light: current.sky_light,
                    },
                )?;
            }
        }
        self.publish_chunks(next)?;
        Ok(())
    }

    /// Builds the candidate `BlockScene` before swapping either field, so a
    /// rejection leaves the published map and scene unchanged.
    fn publish_chunks(
        &mut self,
        next: BTreeMap<(i32, i32), ChunkData>,
    ) -> Result<(), NetworkError> {
        let bounds = self.scene_bounds.ok_or(BlockError::InvalidBounds)?;
        let chunk_list: Vec<BlockSceneChunk> = next
            .iter()
            .map(|(&(x, z), data)| BlockSceneChunk {
                x,
                z,
                data: data.clone(),
            })
            .collect();
        let candidate = BlockScene::new(bounds, chunk_list)?;
        self.chunks = next;
        self.block_scene = Some(candidate);
        self.scene_revision = self.scene_revision.wrapping_add(1);
        Ok(())
    }

    fn fail(&mut self, error: &NetworkError) {
        let reason = error.to_string();
        if let Some(connection) = &mut self.connection {
            connection.close();
        }
        self.state = NetworkState::Closed;
        eprintln!("beta-viewer network closed: {reason}");
        self.last_error = Some(reason.clone());
        self.push_event(NetworkEvent::Closed { reason });
    }

    fn push_event(&mut self, event: NetworkEvent) {
        if self.events.len() >= self.config.max_events {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn take_events(&mut self) -> Vec<NetworkEvent> {
        self.events.drain(..).collect()
    }
}

impl fmt::Debug for NetworkRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetworkRuntime")
            .field("state", &self.state)
            .field("loaded_chunks", &self.chunks.len())
            .field("announced_chunks", &self.announced.len())
            .field("ticks", &self.ticks)
            .field("last_error", &self.last_error)
            .finish()
    }
}

/// Parses the viewer connection source from CLI arguments and the
/// `BETA_SERVER` environment value: `--connect ADDR`, `--connect=ADDR`, or
/// the env variable. `None` means the GUI starts with networking disabled.
pub fn connect_address(
    arguments: impl Iterator<Item = String>,
    environment: Option<String>,
) -> Result<Option<String>, String> {
    let mut address = environment.filter(|value| !value.is_empty());
    let mut arguments = arguments.peekable();
    while let Some(argument) = arguments.next() {
        if argument == "--connect" {
            address = Some(
                arguments
                    .next()
                    .ok_or_else(|| "--connect requires an address".to_owned())?,
            );
        } else if let Some(value) = argument.strip_prefix("--connect=") {
            if value.is_empty() {
                return Err("--connect requires an address".to_owned());
            }
            address = Some(value.to_owned());
        }
    }
    Ok(address)
}

/// Headless `--connect` session: drives [`NetworkRuntime`] at 20 Hz and
/// prints the events until the session closes. The GUI world handoff is not
/// part of A01, so this path opens no window.
pub fn run_headless(address: &str) -> Result<(), Box<dyn std::error::Error>> {
    let username = std::env::var("BETA_USERNAME").unwrap_or_else(|_| "Player".to_owned());
    let mut runtime = NetworkRuntime::new(NetworkConfig::new(username));
    runtime.connect(address)?;
    println!("beta-viewer network: connecting to {address}");
    let mut next_tick = Instant::now();
    loop {
        // No local player input exists in the headless session: report the
        // pose the server placed us at, once it differs from the last send.
        let pose = runtime.server_player().map(PlayerPose::from_player);
        if let Some(pose) = pose {
            runtime.set_player_pose(pose);
        }
        for event in runtime.tick() {
            print_event(&event);
        }
        if runtime.state() == NetworkState::Closed {
            break;
        }
        next_tick += TICK_DURATION;
        let now = Instant::now();
        if next_tick > now {
            std::thread::sleep(next_tick - now);
        } else {
            next_tick = now;
        }
    }
    match runtime.last_error() {
        Some(reason) => Err(reason.to_owned().into()),
        None => Ok(()),
    }
}

fn print_event(event: &NetworkEvent) {
    match event {
        NetworkEvent::Connected => println!("network: connected"),
        NetworkEvent::LoggedIn {
            entity_id,
            username,
            seed,
            dimension,
        } => println!(
            "network: logged in entity={entity_id} user={} seed={seed} dimension={dimension}",
            String::from_utf16_lossy(username.units())
        ),
        NetworkEvent::ChunkLoaded { chunk_x, chunk_z } => {
            println!("network: chunk ({chunk_x}, {chunk_z}) loaded")
        }
        NetworkEvent::ChunkSkipped { chunk_x, chunk_z } => {
            println!("network: chunk ({chunk_x}, {chunk_z}) outside the scene window")
        }
        NetworkEvent::ChunkUnloaded { chunk_x, chunk_z } => {
            println!("network: chunk ({chunk_x}, {chunk_z}) unloaded")
        }
        NetworkEvent::BlockChanged { x, y, z } => {
            println!("network: block changed at ({x}, {y}, {z})")
        }
        NetworkEvent::BlockEditSkipped { x, y, z } => {
            println!("network: block edit at ({x}, {y}, {z}) outside the scene window")
        }
        NetworkEvent::Chat { message } => {
            println!("chat: {}", String::from_utf16_lossy(message.units()))
        }
        NetworkEvent::Health { health } => println!("network: health {health}"),
        NetworkEvent::CloseContainer { window_id } => {
            println!("network: container {window_id} closed")
        }
        NetworkEvent::PoseSent { packet_id } => {
            println!("network: pose packet {packet_id:#04x} sent")
        }
        NetworkEvent::KeepAlive => println!("network: keep-alive sent"),
        NetworkEvent::Disconnected { reason } => println!(
            "network: disconnected: {}",
            String::from_utf16_lossy(reason.units())
        ),
        NetworkEvent::EndOfStream => println!("network: server closed the stream"),
        NetworkEvent::Closed { reason } => println!("network: closed ({reason})"),
    }
}

#[cfg(test)]
mod tests {
    use super::{NetworkConfig, NetworkRuntime, NetworkState, PlayerPose, native_move_packet};
    use beta_protocol::codec::encode_packet;
    use beta_protocol::packet::Packet;
    use beta_protocol::server::{CHUNK_BLOCKS, CHUNK_NIBBLES};
    use std::io::Write;
    use std::net::{SocketAddr, TcpListener};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    fn login_packets() -> Vec<u8> {
        let mut bytes = encode_packet(&Packet::PreLogin {
            username: beta_protocol::packet::JavaString::from("-"),
        })
        .unwrap();
        bytes.extend(
            encode_packet(&Packet::Login {
                entity_id: 7,
                username: beta_protocol::packet::JavaString::from("Tester"),
                seed: 42,
                dimension: 0,
            })
            .unwrap(),
        );
        bytes.extend(encode_packet(&Packet::SpawnPosition { x: 8, y: 64, z: 8 }).unwrap());
        bytes
    }

    /// Scripted server: writes everything the test sends over `sender` and
    /// keeps the socket open until the sender is dropped.
    fn controlled_server() -> (SocketAddr, Sender<Vec<u8>>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (sender, receiver): (Sender<Vec<u8>>, Receiver<Vec<u8>>) = channel();
        let handle = thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            while let Ok(bytes) = receiver.recv() {
                if stream.write_all(&bytes).is_err() {
                    return;
                }
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
        });
        (addr, sender, handle)
    }

    fn drive(
        runtime: &mut NetworkRuntime,
        mut done: impl FnMut(&NetworkRuntime) -> bool,
    ) -> Vec<super::NetworkEvent> {
        let mut events = Vec::new();
        for _ in 0..500 {
            events.extend(runtime.tick());
            if done(runtime) {
                return events;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "condition not reached: state={:?} error={:?}",
            runtime.state(),
            runtime.last_error()
        );
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn chunk_bytes(origin_y: i32, size_y: i32, payload: &[u8]) -> Vec<u8> {
        let compressed = zlib(payload);
        encode_packet(&Packet::Chunk {
            x: 0,
            y: origin_y,
            z: 0,
            size_x: 16,
            size_y,
            size_z: 16,
            compressed_length: compressed.len() as i32,
            compressed_data: compressed,
        })
        .unwrap()
    }

    fn full_payload(block: u8) -> Vec<u8> {
        let mut payload = vec![0; CHUNK_BLOCKS + 3 * CHUNK_NIBBLES];
        payload[0] = block;
        payload
    }

    #[test]
    fn login_moves_connecting_to_playing_and_disconnect_to_closed() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        assert_eq!(runtime.state(), NetworkState::Disconnected);
        runtime.connect(addr).unwrap();
        assert_eq!(runtime.state(), NetworkState::Connecting);
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        assert_eq!(runtime.login().unwrap().entity_id, 7);
        let mut disconnect = Vec::new();
        disconnect.extend(
            encode_packet(&Packet::Disconnect {
                reason: beta_protocol::packet::JavaString::from("bye"),
            })
            .unwrap(),
        );
        sender.send(disconnect).unwrap();
        let events = drive(&mut runtime, |runtime| runtime.is_closed());
        assert!(
            events
                .iter()
                .any(|event| matches!(event, super::NetworkEvent::Disconnected { .. }))
        );
        assert_eq!(runtime.last_error(), None);
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn ef_without_se_closes_and_keeps_the_scene_empty() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = chunk_bytes(0, 128, &full_payload(1));
        sender.send(std::mem::take(&mut bytes)).unwrap();
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert_eq!(runtime.loaded_chunks(), 0);
        assert!(runtime.block_scene().is_none());
        assert!(
            runtime
                .last_error()
                .unwrap()
                .contains("before its se visibility")
        );
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn failed_ef_application_leaves_the_published_chunk_unchanged() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = encode_packet(&Packet::SetChunkVisibility {
            chunk_x: 0,
            chunk_z: 0,
            visible: true,
        })
        .unwrap();
        bytes.extend(chunk_bytes(0, 128, &full_payload(1)));
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.loaded_chunks() == 1);
        let before = runtime.chunk(0, 0).unwrap().raw_arrays().0.to_vec();
        assert_eq!(runtime.block(0, 0, 0).unwrap().id, 1);

        // Odd origin y with an even payload is rejected by the column apply.
        let bad = chunk_bytes(1, 16, &[0; 16 * 16 * 16 * 5 / 2]);
        sender.send(bad).unwrap();
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert_eq!(runtime.chunk(0, 0).unwrap().raw_arrays().0, before);
        assert_eq!(runtime.block(0, 0, 0).unwrap().id, 1);
        assert!(
            runtime
                .last_error()
                .unwrap()
                .contains("invalid chunk region")
        );
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn announced_chunks_are_bounded() {
        let (addr, sender, handle) = controlled_server();
        let mut config = NetworkConfig::new("Tester");
        config.max_announced_chunks = 2;
        let mut runtime = NetworkRuntime::new(config);
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = Vec::new();
        for chunk in 0..3 {
            bytes.extend(
                encode_packet(&Packet::SetChunkVisibility {
                    chunk_x: chunk,
                    chunk_z: 0,
                    visible: true,
                })
                .unwrap(),
            );
        }
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert_eq!(runtime.announced_chunks(), 2);
        assert!(
            runtime
                .last_error()
                .unwrap()
                .contains("chunks announced by se")
        );
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn chunks_outside_the_window_are_decoded_and_skipped() {
        let (addr, sender, handle) = controlled_server();
        let mut config = NetworkConfig::new("Tester");
        config.scene_edge = 1;
        let mut runtime = NetworkRuntime::new(config);
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = encode_packet(&Packet::SetChunkVisibility {
            chunk_x: 5,
            chunk_z: 5,
            visible: true,
        })
        .unwrap();
        let compressed = zlib(&full_payload(1));
        bytes.extend(
            encode_packet(&Packet::Chunk {
                x: 5 * 16,
                y: 0,
                z: 5 * 16,
                size_x: 16,
                size_y: 128,
                size_z: 16,
                compressed_length: compressed.len() as i32,
                compressed_data: compressed,
            })
            .unwrap(),
        );
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.skipped_chunks() == 1);
        assert_eq!(runtime.loaded_chunks(), 0);
        assert_eq!(runtime.state(), NetworkState::Playing);
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn invisible_se_unloads_a_published_chunk() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = encode_packet(&Packet::SetChunkVisibility {
            chunk_x: 0,
            chunk_z: 0,
            visible: true,
        })
        .unwrap();
        bytes.extend(chunk_bytes(0, 128, &full_payload(1)));
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.loaded_chunks() == 1);
        sender
            .send(
                encode_packet(&Packet::SetChunkVisibility {
                    chunk_x: 0,
                    chunk_z: 0,
                    visible: false,
                })
                .unwrap(),
            )
            .unwrap();
        let events = drive(&mut runtime, |runtime| runtime.loaded_chunks() == 0);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, super::NetworkEvent::ChunkUnloaded { .. }))
        );
        assert_eq!(runtime.state(), NetworkState::Playing);
        assert_eq!(runtime.announced_chunks(), 0);
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn multiple_blocks_apply_the_native_short_packing() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = encode_packet(&Packet::SetChunkVisibility {
            chunk_x: 0,
            chunk_z: 0,
            visible: true,
        })
        .unwrap();
        bytes.extend(chunk_bytes(0, 128, &full_payload(0)));
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.loaded_chunks() == 1);
        // dx = 1 (bits 12..16), dz = 2 (bits 8..12), dy = 3 (low byte).
        let packed: i16 = ((1 << 12) | (2 << 8) | 3) as i16;
        sender
            .send(
                encode_packet(&Packet::SetMultipleBlocks {
                    x: 0,
                    y: 0,
                    count: 1,
                    positions: vec![packed],
                    block_ids: vec![5],
                    metadata: vec![0x1F],
                })
                .unwrap(),
            )
            .unwrap();
        drive(&mut runtime, |runtime| {
            runtime.block(1, 3, 2).is_some_and(|block| block.id == 5)
        });
        let block = runtime.block(1, 3, 2).unwrap();
        assert_eq!((block.id, block.metadata), (5, 15));
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn read_timeout_closes_with_a_stored_error() {
        let (addr, sender, handle) = controlled_server();
        let mut config = NetworkConfig::new("Tester");
        config.connection.read_timeout = Duration::from_millis(300);
        let mut runtime = NetworkRuntime::new(config);
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| runtime.login().is_some());
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert!(runtime.last_error().unwrap().contains("timed out"));
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn read_buffer_overflow_closes_with_a_stored_error() {
        let (addr, sender, handle) = controlled_server();
        let mut config = NetworkConfig::new("Tester");
        config.connection.max_read_buffer = 64;
        let mut runtime = NetworkRuntime::new(config);
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        // A partial 0x33 header/payload larger than the configured bound.
        sender.send(vec![0x33; 200]).unwrap();
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert!(runtime.last_error().unwrap().contains("read buffer"));
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn malformed_stream_closes_with_a_stored_error() {
        let (addr, sender, handle) = controlled_server();
        let mut runtime = NetworkRuntime::new(NetworkConfig::new("Tester"));
        runtime.connect(addr).unwrap();
        // A serverbound-only packet on the clientbound stream.
        sender
            .send(
                encode_packet(&Packet::MineBlock {
                    status: 0,
                    x: 0,
                    y: 0,
                    z: 0,
                    face: 0,
                })
                .unwrap(),
            )
            .unwrap();
        drive(&mut runtime, |runtime| runtime.is_closed());
        assert!(runtime.last_error().is_some());
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn chat_is_received_and_the_log_is_bounded() {
        let (addr, sender, handle) = controlled_server();
        let mut config = NetworkConfig::new("Tester");
        config.max_chat_lines = 2;
        let mut runtime = NetworkRuntime::new(config);
        runtime.connect(addr).unwrap();
        sender.send(login_packets()).unwrap();
        drive(&mut runtime, |runtime| {
            runtime.state() == NetworkState::Playing
        });
        let mut bytes = Vec::new();
        for line in ["one", "two", "three"] {
            bytes.extend(
                encode_packet(&Packet::Chat {
                    message: beta_protocol::packet::JavaString::from(line),
                })
                .unwrap(),
            );
        }
        sender.send(bytes).unwrap();
        drive(&mut runtime, |runtime| runtime.chat().len() == 2);
        assert_eq!(
            runtime.chat(),
            &[
                beta_protocol::packet::JavaString::from("two"),
                beta_protocol::packet::JavaString::from("three"),
            ]
        );
        drop(sender);
        handle.join().unwrap();
    }

    #[test]
    fn native_move_packet_selects_one_variant_with_exact_bits() {
        let start = PlayerPose {
            x: 1.25,
            y: 64.0,
            stance: 65.62,
            z: -3.5,
            yaw: 10.0,
            pitch: -5.0,
            on_ground: true,
        };
        match native_move_packet(start, None).unwrap() {
            Packet::PlayerPositionAndRotation {
                x,
                y,
                stance,
                z,
                yaw,
                pitch,
                on_ground,
            } => {
                assert_eq!((x, y, stance, z), (1.25, 64.0, 65.62, -3.5));
                assert_eq!(
                    (yaw.to_bits(), pitch.to_bits()),
                    (10.0_f32.to_bits(), (-5.0_f32).to_bits())
                );
                assert!(on_ground);
            }
            other => panic!("expected ev, got {other:?}"),
        }
        let moved = PlayerPose { x: 2.0, ..start };
        assert!(matches!(
            native_move_packet(moved, Some(start)),
            Some(Packet::PlayerPosition { .. })
        ));
        let rotated = PlayerPose { yaw: 11.0, ..start };
        assert!(matches!(
            native_move_packet(rotated, Some(start)),
            Some(Packet::PlayerRotation { .. })
        ));
        let both = PlayerPose {
            x: 2.0,
            yaw: 11.0,
            ..start
        };
        assert!(matches!(
            native_move_packet(both, Some(start)),
            Some(Packet::PlayerPositionAndRotation { .. })
        ));
        let grounded = PlayerPose {
            on_ground: false,
            ..start
        };
        assert!(matches!(
            native_move_packet(grounded, Some(start)),
            Some(Packet::PlayerMovement { on_ground: false })
        ));
        assert_eq!(native_move_packet(start, Some(start)), None);
    }

    fn args(values: &[&str]) -> std::vec::IntoIter<String> {
        values
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn connect_address_reads_flag_equals_form_and_environment() {
        assert_eq!(super::connect_address(args(&[]), None).unwrap(), None);
        assert_eq!(
            super::connect_address(args(&[]), Some("127.0.0.1:1".to_owned())).unwrap(),
            Some("127.0.0.1:1".to_owned())
        );
        assert_eq!(
            super::connect_address(args(&["--connect", "127.0.0.1:2"]), None).unwrap(),
            Some("127.0.0.1:2".to_owned())
        );
        assert_eq!(
            super::connect_address(args(&["--connect=127.0.0.1:3"]), None).unwrap(),
            Some("127.0.0.1:3".to_owned())
        );
        assert!(super::connect_address(args(&["--connect"]), None).is_err());
        assert_eq!(
            super::connect_address(args(&["--connect", "b:1"]), Some("a:1".to_owned())).unwrap(),
            Some("b:1".to_owned())
        );
    }
}
