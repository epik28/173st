//! Client connection loop (NET-001-A02).
//!
//! The native client (`pf` = NetworkManager, `nb` = NetClientHandler) runs a
//! read thread and a write thread over the socket, with a 30 s read timeout
//! (`Socket.setSoTimeout(30000)`), a 5120-byte buffered output stream and
//! packet queues. This module keeps that shape but bounds every queue: a
//! reader thread decodes the byte stream with the NET-001-A01 codec
//! ([`crate::codec::decode_next`] — one id byte plus payload, no length
//! prefix) into a bounded incoming channel, and a writer thread drains a
//! bounded outgoing channel. [`ClientConnection::tick`] drains at most 100
//! packets per call (the native `pf.b` limit) and drives the login state
//! machine `Connecting -> Handshaking -> LoggingIn -> Playing`.
//!
//! Handshake order is bytecode-confirmed with `javap -c` against the pinned
//! `client-b1.7.3.jar` (the native client is not executed):
//!
//! 1. `wz.run` connects and queues `new mp(username)`.
//! 2. `nb.a(mp)` compares the server hash with `"-"`: on a match it queues
//!    `new nz(username, 14)`, so the outgoing packet carries entity id 14,
//!    seed 0 and dimension 0; any other hash starts online-mode session
//!    authentication, which is out of scope here
//!    ([`ConnectionError::OnlineModeUnsupported`]).
//! 3. `nb.a(nz)` applies the server's entity id (`nz.a`), seed (`nz.c`) and
//!    dimension (`nz.d`).
//! 4. `gg.a()` queues `new lz()` every 20 ticks while the terrain-download
//!    screen is active; [`ClientConnection::tick`] mirrors that with
//!    [`KEEPALIVE_INTERVAL_TICKS`] while [`ClientConnection::terrain_loading`]
//!    is set.
//!
//! [`ClientConnection::connect`] performs the Connecting phase (the TCP
//! handshake) and returns in Handshaking, after queueing `mp`.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::codec::{CodecError, Reader, decode_next, encode_packet};
use crate::packet::{JavaString, Packet};
use crate::registry::Side;

/// Socket read timeout, matching native `Socket.setSoTimeout(30000)`.
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum number of decoded packets buffered between the reader thread and
/// the game loop when no explicit capacity is configured.
pub const DEFAULT_INCOMING_CAPACITY: usize = 256;

/// Maximum number of encoded packets buffered between the game loop and the
/// writer thread when no explicit capacity is configured.
pub const DEFAULT_OUTGOING_CAPACITY: usize = 64;

/// Maximum bytes a partially decoded packet may occupy in the reader buffer.
/// The native queue guard disconnects above 1 MiB of queued packet bytes
/// (`pf.b`: `x > 1048576`), so a packet beyond this size could not be
/// delivered by the native client either.
pub const DEFAULT_MAX_READ_BUFFER: usize = 1024 * 1024;

/// Native `pf.b` dispatches at most 100 incoming packets per game tick.
pub const MAX_PACKETS_PER_TICK: usize = 100;

/// Native `gg.a` sends one `lz` keep-alive every 20 ticks while terrain
/// downloads (`i % 20 == 0`).
pub const KEEPALIVE_INTERVAL_TICKS: u32 = 20;

/// Entity id the native client puts into its outgoing `nz`:
/// `new nz(username, 14)` in `nb.a(mp)` (the server's `nz` response replaces
/// it). Bytecode-confirmed, not a guess.
pub const LOGIN_ENTITY_ID: i32 = 14;

/// Client connection states, in native order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// Opening the TCP socket (native `new Socket(host, port)`).
    Connecting,
    /// Socket is up and `mp(username)` was queued.
    Handshaking,
    /// The server answered `mp` with `"-"` and `nz(username, 14)` was queued.
    LoggingIn,
    /// The server's `nz` response was applied; the game stream is running.
    Playing,
    /// The connection was closed locally or by the peer.
    Closed,
}

/// Login data from the server's `0x01 nz` response, applied on receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginInfo {
    pub entity_id: i32,
    pub username: JavaString,
    pub seed: i64,
    pub dimension: i8,
}

/// Player pose applied from `0x0A`-`0x0D` packets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerState {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub stance: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

/// One decoded event from [`ClientConnection::tick`].
///
/// | wire packet | event |
/// | --- | --- |
/// | `0x01 nz` | [`ClientEvent::LoggedIn`] |
/// | `0xFF yr` | [`ClientEvent::Disconnect`] |
/// | `0x32 se`, `0x33 ef`, `0x34 wu`, `0x35 tv`, `0x05 s`, `0x65 mn` | [`ClientEvent::Packet`] |
/// | `0x0A`-`0x0D` | [`ClientEvent::Packet`], pose already applied |
/// | `0x00 lz` | [`ClientEvent::Packet`] |
///
/// `0x33 ef` yields only the inflated block bytes (no world or render
/// integration).
#[derive(Debug, Clone, PartialEq)]
pub enum ClientEvent {
    /// The server's `0x01 nz` response was applied to the client state.
    LoggedIn(LoginInfo),
    /// A decoded packet. `0x33 ef` carries only the inflated block bytes in
    /// [`Packet::Chunk::compressed_data`] (no world or render integration);
    /// `0x0A`-`0x0D` have already been applied to
    /// [`ClientConnection::player`].
    Packet(Packet),
    /// `0xFF yr` was received; the connection is closed afterwards.
    Disconnect(JavaString),
    /// The peer closed the stream (native `disconnect.endOfStream`).
    EndOfStream,
    /// An `lz` keep-alive was queued by the 20-tick terrain-download timer.
    KeepAliveSent,
}

/// Typed failures of the connection loop.
#[derive(Debug)]
pub enum ConnectionError {
    /// Socket I/O failure, including the 30 s read timeout.
    Io(io::Error),
    /// Malformed or out-of-scope packet from the server.
    Codec(CodecError),
    /// The server asked for online-mode session authentication (`mp` hash
    /// other than `"-"`), which this client does not implement.
    OnlineModeUnsupported { hash: JavaString },
    /// A packet arrived that the current state does not accept.
    UnexpectedPacket {
        state: ConnectionState,
        packet_id: u8,
    },
    /// The bounded outgoing channel is full.
    OutgoingBufferFull,
    /// A partial packet grew beyond the configured read buffer.
    ReadBufferOverflow { limit: usize },
    /// The socket read timed out (native `SocketTimeoutException`).
    ReadTimeout,
    /// The connection is already closed.
    Closed,
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "socket error: {error}"),
            Self::Codec(error) => write!(f, "protocol error: {error}"),
            Self::OnlineModeUnsupported { .. } => {
                f.write_str("online-mode session authentication is not supported")
            }
            Self::UnexpectedPacket { state, packet_id } => {
                write!(f, "unexpected packet {packet_id:#04x} in state {state:?}")
            }
            Self::OutgoingBufferFull => f.write_str("outgoing packet buffer is full"),
            Self::ReadBufferOverflow { limit } => {
                write!(f, "incoming packet exceeds the {limit}-byte read buffer")
            }
            Self::ReadTimeout => f.write_str("socket read timed out"),
            Self::Closed => f.write_str("connection is closed"),
        }
    }
}

impl std::error::Error for ConnectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Codec(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ConnectionError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<CodecError> for ConnectionError {
    fn from(error: CodecError) -> Self {
        Self::Codec(error)
    }
}

/// Tunables for one connection. The defaults mirror the native client
/// (30 s read timeout) and bound both packet queues.
#[derive(Debug, Clone)]
pub struct ConnectionConfig {
    /// Player name sent in `mp` and `nz`.
    pub username: JavaString,
    /// Socket read timeout (`setSoTimeout`), 30 s in the native client.
    pub read_timeout: Duration,
    /// Capacity of the reader -> game-loop packet queue.
    pub incoming_capacity: usize,
    /// Capacity of the game-loop -> writer packet queue.
    pub outgoing_capacity: usize,
    /// Maximum bytes buffered for one partially decoded packet.
    pub max_read_buffer: usize,
}

impl ConnectionConfig {
    #[must_use]
    pub fn new(username: impl Into<JavaString>) -> Self {
        Self {
            username: username.into(),
            read_timeout: READ_TIMEOUT,
            incoming_capacity: DEFAULT_INCOMING_CAPACITY,
            outgoing_capacity: DEFAULT_OUTGOING_CAPACITY,
            max_read_buffer: DEFAULT_MAX_READ_BUFFER,
        }
    }
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self::new(JavaString::default())
    }
}

/// Message from the reader thread to the game loop.
enum Incoming {
    Packet(Packet),
    Failed(ConnectionError),
    EndOfStream,
}

/// A TCP client connection speaking the Beta 1.7.3 packet stream.
///
/// The socket is served by a reader and a writer thread (native `pf` read and
/// write threads); both queues are bounded, so a slow peer or a stalled game
/// loop applies backpressure instead of growing memory without limit.
pub struct ClientConnection {
    state: ConnectionState,
    username: JavaString,
    stream: TcpStream,
    outgoing: Option<SyncSender<Vec<u8>>>,
    incoming: Option<Receiver<Incoming>>,
    shutdown: Arc<AtomicBool>,
    writer_error: Arc<Mutex<Option<io::Error>>>,
    reader: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
    login: Option<LoginInfo>,
    player: PlayerState,
    keepalive_ticks: u32,
    terrain_loading: bool,
    disconnect_reason: Option<JavaString>,
}

impl ClientConnection {
    /// Opens the TCP connection (Connecting) and queues the native pre-login
    /// packet (Handshaking), mirroring `wz.run`.
    pub fn connect(
        addr: impl ToSocketAddrs,
        username: impl Into<JavaString>,
    ) -> Result<Self, ConnectionError> {
        Self::connect_with(addr, ConnectionConfig::new(username))
    }

    /// Same as [`Self::connect`] with explicit timeouts and queue bounds.
    pub fn connect_with(
        addr: impl ToSocketAddrs,
        config: ConnectionConfig,
    ) -> Result<Self, ConnectionError> {
        let state = ConnectionState::Connecting;
        let stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(Some(config.read_timeout))?;
        let read_stream = stream.try_clone()?;
        let write_stream = stream.try_clone()?;

        let (incoming_sender, incoming_receiver) = mpsc::sync_channel(config.incoming_capacity);
        let (outgoing_sender, outgoing_receiver) = mpsc::sync_channel(config.outgoing_capacity);

        let shutdown = Arc::new(AtomicBool::new(false));
        let writer_error = Arc::new(Mutex::new(None));

        let reader_shutdown = Arc::clone(&shutdown);
        let max_read_buffer = config.max_read_buffer;
        let reader = thread::Builder::new()
            .name("beta-protocol reader".to_owned())
            .spawn(move || {
                reader_loop(
                    read_stream,
                    &incoming_sender,
                    &reader_shutdown,
                    max_read_buffer,
                );
            })?;

        let writer_shutdown = Arc::clone(&shutdown);
        let writer_slot = Arc::clone(&writer_error);
        let writer = thread::Builder::new()
            .name("beta-protocol writer".to_owned())
            .spawn(move || {
                writer_loop(
                    write_stream,
                    &outgoing_receiver,
                    &writer_shutdown,
                    &writer_slot,
                )
            })?;

        let mut connection = Self {
            state,
            username: config.username.clone(),
            stream,
            outgoing: Some(outgoing_sender),
            incoming: Some(incoming_receiver),
            shutdown,
            writer_error,
            reader: Some(reader),
            writer: Some(writer),
            login: None,
            player: PlayerState::default(),
            keepalive_ticks: 0,
            terrain_loading: false,
            disconnect_reason: None,
        };
        // wz.run: the pre-login packet is the first thing on the wire.
        connection.send(&Packet::PreLogin {
            username: config.username,
        })?;
        connection.state = ConnectionState::Handshaking;
        Ok(connection)
    }

    #[must_use]
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    #[must_use]
    pub fn login(&self) -> Option<&LoginInfo> {
        self.login.as_ref()
    }

    #[must_use]
    pub fn player(&self) -> &PlayerState {
        &self.player
    }

    #[must_use]
    pub fn disconnect_reason(&self) -> Option<&JavaString> {
        self.disconnect_reason.as_ref()
    }

    /// Whether the terrain-download keep-alive timer is running.
    #[must_use]
    pub fn terrain_loading(&self) -> bool {
        self.terrain_loading
    }

    /// Ticks counted for the keep-alive timer (resets on login).
    #[must_use]
    pub fn keepalive_ticks(&self) -> u32 {
        self.keepalive_ticks
    }

    /// Stops sending `lz` keep-alives, like closing the native
    /// terrain-download screen once the world is loaded.
    pub fn finish_terrain_loading(&mut self) {
        self.terrain_loading = false;
    }

    /// Queues one packet for the writer thread. Fails with
    /// [`ConnectionError::OutgoingBufferFull`] instead of growing the queue.
    pub fn send(&mut self, packet: &Packet) -> Result<(), ConnectionError> {
        if self.state == ConnectionState::Closed {
            return Err(ConnectionError::Closed);
        }
        let bytes = encode_packet(packet)?;
        let sender = self.outgoing.as_ref().ok_or(ConnectionError::Closed)?;
        enqueue(sender, bytes)
    }

    /// Advances the state machine by one game tick (call at 20 TPS).
    ///
    /// Drains up to [`MAX_PACKETS_PER_TICK`] incoming packets, applies
    /// handshake/login/pose packets, and queues an `lz` keep-alive every
    /// [`KEEPALIVE_INTERVAL_TICKS`] ticks while terrain is loading. On a
    /// terminal error the connection is closed and the error is returned.
    pub fn tick(&mut self) -> Result<Vec<ClientEvent>, ConnectionError> {
        if self.state == ConnectionState::Closed {
            return Ok(Vec::new());
        }
        if let Some(error) = self.take_writer_error() {
            self.state = ConnectionState::Closed;
            self.shutdown_io();
            return Err(ConnectionError::Io(error));
        }

        let playing_at_start = self.state == ConnectionState::Playing;
        let mut events = Vec::new();
        for _ in 0..MAX_PACKETS_PER_TICK {
            let message = match self.incoming.as_ref() {
                Some(receiver) => receiver.try_recv(),
                None => break,
            };
            match message {
                Ok(Incoming::Packet(packet)) => {
                    if let Err(error) = self.handle_packet(packet, &mut events) {
                        self.state = ConnectionState::Closed;
                        self.shutdown_io();
                        return Err(error);
                    }
                }
                Ok(Incoming::Failed(error)) => {
                    self.state = ConnectionState::Closed;
                    self.shutdown_io();
                    return Err(error);
                }
                Ok(Incoming::EndOfStream) => {
                    self.state = ConnectionState::Closed;
                    self.shutdown_io();
                    events.push(ClientEvent::EndOfStream);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !self.shutdown.load(Ordering::SeqCst) {
                        self.state = ConnectionState::Closed;
                        events.push(ClientEvent::EndOfStream);
                    }
                    break;
                }
            }
            if self.state == ConnectionState::Closed {
                break;
            }
        }

        // gg.a(): one keep-alive every 20 ticks while terrain downloads.
        if playing_at_start && self.state == ConnectionState::Playing && self.terrain_loading {
            self.keepalive_ticks = self.keepalive_ticks.wrapping_add(1);
            if self
                .keepalive_ticks
                .is_multiple_of(KEEPALIVE_INTERVAL_TICKS)
            {
                if let Err(error) = self.send(&Packet::KeepAlive) {
                    self.state = ConnectionState::Closed;
                    self.shutdown_io();
                    return Err(error);
                }
                events.push(ClientEvent::KeepAliveSent);
            }
        }
        Ok(events)
    }

    /// Closes the connection (native `nb.b` + `pf.a()`); the I/O threads are
    /// joined when the value is dropped.
    pub fn close(&mut self) {
        self.state = ConnectionState::Closed;
        self.shutdown_io();
    }

    fn handle_packet(
        &mut self,
        packet: Packet,
        events: &mut Vec<ClientEvent>,
    ) -> Result<(), ConnectionError> {
        // 0xFF is accepted in every state: native `nb.a(yr)` disconnects.
        if let Packet::Disconnect { reason } = packet {
            self.disconnect_reason = Some(reason.clone());
            self.state = ConnectionState::Closed;
            events.push(ClientEvent::Disconnect(reason));
            return Ok(());
        }

        match self.state {
            ConnectionState::Handshaking => match packet {
                Packet::PreLogin { username } => {
                    if username.units() == [u16::from(b'-')] {
                        // nb.a(mp): offline mode -> new nz(username, 14).
                        self.send(&Packet::Login {
                            entity_id: LOGIN_ENTITY_ID,
                            username: self.username.clone(),
                            seed: 0,
                            dimension: 0,
                        })?;
                        self.state = ConnectionState::LoggingIn;
                    } else {
                        return Err(ConnectionError::OnlineModeUnsupported { hash: username });
                    }
                }
                other => return Err(self.unexpected(&other)),
            },
            ConnectionState::LoggingIn => match packet {
                Packet::Login {
                    entity_id,
                    username,
                    seed,
                    dimension,
                } => {
                    let info = LoginInfo {
                        entity_id,
                        username,
                        seed,
                        dimension,
                    };
                    self.login = Some(info.clone());
                    self.player = PlayerState::default();
                    self.keepalive_ticks = 0;
                    // The native client switches to the terrain-download
                    // screen here, which starts the 20-tick lz timer.
                    self.terrain_loading = true;
                    self.state = ConnectionState::Playing;
                    events.push(ClientEvent::LoggedIn(info));
                }
                other => return Err(self.unexpected(&other)),
            },
            ConnectionState::Playing => {
                match &packet {
                    Packet::PlayerMovement { on_ground } => {
                        self.player.on_ground = *on_ground;
                    }
                    Packet::PlayerPosition {
                        x,
                        y,
                        stance,
                        z,
                        on_ground,
                    } => {
                        self.player.x = *x;
                        self.player.y = *y;
                        self.player.stance = *stance;
                        self.player.z = *z;
                        self.player.on_ground = *on_ground;
                    }
                    Packet::PlayerRotation {
                        yaw,
                        pitch,
                        on_ground,
                    } => {
                        self.player.yaw = *yaw;
                        self.player.pitch = *pitch;
                        self.player.on_ground = *on_ground;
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
                        self.player.x = *x;
                        self.player.y = *y;
                        self.player.stance = *stance;
                        self.player.z = *z;
                        self.player.yaw = *yaw;
                        self.player.pitch = *pitch;
                        self.player.on_ground = *on_ground;
                    }
                    _ => {}
                }
                events.push(ClientEvent::Packet(packet));
            }
            ConnectionState::Connecting | ConnectionState::Closed => {
                return Err(self.unexpected(&packet));
            }
        }
        Ok(())
    }

    fn unexpected(&self, packet: &Packet) -> ConnectionError {
        ConnectionError::UnexpectedPacket {
            state: self.state,
            packet_id: packet.id(),
        }
    }

    fn shutdown_io(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    fn take_writer_error(&self) -> Option<io::Error> {
        match self.writer_error.lock() {
            Ok(mut slot) => slot.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }
}

impl Drop for ClientConnection {
    fn drop(&mut self) {
        self.shutdown_io();
        // Unblock the reader if it is waiting on a full incoming queue and
        // the writer if it is waiting for work.
        self.incoming = None;
        self.outgoing = None;
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.writer.take() {
            let _ = handle.join();
        }
    }
}

/// Queues bytes without ever blocking or growing the channel past capacity.
fn enqueue(sender: &SyncSender<Vec<u8>>, bytes: Vec<u8>) -> Result<(), ConnectionError> {
    match sender.try_send(bytes) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_)) => Err(ConnectionError::OutgoingBufferFull),
        Err(TrySendError::Disconnected(_)) => Err(ConnectionError::Closed),
    }
}

/// Reader thread: native `xj` + `pf.e()`. Decodes packets until the peer
/// closes, a packet is malformed, the read times out, or the buffer bound is
/// exceeded.
fn reader_loop(
    mut stream: TcpStream,
    sender: &SyncSender<Incoming>,
    shutdown: &AtomicBool,
    max_read_buffer: usize,
) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        if shutdown.load(Ordering::SeqCst) {
            return;
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                let _ = sender.send(Incoming::EndOfStream);
                return;
            }
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                loop {
                    let mut reader = Reader::new(&buffer);
                    match decode_next(&mut reader, Side::Clientbound) {
                        Ok(Some(packet)) => {
                            let consumed = reader.position();
                            buffer.drain(..consumed);
                            if sender.send(Incoming::Packet(packet)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(error) => {
                            let _ = sender.send(Incoming::Failed(error.into()));
                            return;
                        }
                    }
                }
                if buffer.len() > max_read_buffer {
                    let _ = sender.send(Incoming::Failed(ConnectionError::ReadBufferOverflow {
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
                // SO_TIMEOUT expired: the native read thread disconnects.
                let _ = sender.send(Incoming::Failed(ConnectionError::ReadTimeout));
                return;
            }
            Err(error) => {
                let _ = sender.send(Incoming::Failed(ConnectionError::Io(error)));
                return;
            }
        }
    }
}

/// Writer thread: native `xl` + `pf.d()`. Drains the bounded outgoing queue.
fn writer_loop(
    mut stream: TcpStream,
    receiver: &Receiver<Vec<u8>>,
    shutdown: &AtomicBool,
    error_slot: &Mutex<Option<io::Error>>,
) {
    while let Ok(bytes) = receiver.recv() {
        if shutdown.load(Ordering::SeqCst) {
            return;
        }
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
    use super::{ConnectionError, KEEPALIVE_INTERVAL_TICKS, LOGIN_ENTITY_ID, enqueue};
    use std::sync::mpsc::sync_channel;

    #[test]
    fn outgoing_channel_is_bounded() {
        let (sender, _receiver) = sync_channel(2);
        assert!(enqueue(&sender, vec![1]).is_ok());
        assert!(enqueue(&sender, vec![2]).is_ok());
        assert!(matches!(
            enqueue(&sender, vec![3]),
            Err(ConnectionError::OutgoingBufferFull)
        ));
    }

    #[test]
    fn outgoing_channel_reports_closed() {
        let (sender, receiver) = sync_channel(1);
        drop(receiver);
        assert!(matches!(
            enqueue(&sender, vec![1]),
            Err(ConnectionError::Closed)
        ));
    }

    #[test]
    fn native_handshake_constants_are_pinned() {
        // gg.a: i % 20 == 0; nb.a(mp): new nz(username, 14).
        assert_eq!(KEEPALIVE_INTERVAL_TICKS, 20);
        assert_eq!(LOGIN_ENTITY_ID, 14);
    }
}
