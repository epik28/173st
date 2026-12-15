//! Integration tests for the NET-002-A01 server connection core.
//!
//! A real [`Server`] on 127.0.0.1 is driven by the scripted
//! [`ClientConnection`] from NET-001 and by raw `std::net` peers. Everything
//! is bounded by socket timeouts and a test deadline; no external test
//! framework or crate is used.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use beta_protocol::codec::{Reader, decode_next, encode_packet};
use beta_protocol::connection::{ClientConnection, ClientEvent, PlayerState};
use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::registry::Side;
use beta_protocol::server::{
    ChunkColumn, Server, ServerConfig, ServerConnection, ServerError, ServerEvent, ServerState,
    WorldSource, WorldSourceError,
};

/// In-memory world source.
#[derive(Default)]
struct MemoryWorld {
    chunks: BTreeMap<(i32, i32), ChunkColumn>,
}

impl WorldSource for MemoryWorld {
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError> {
        Ok(self.chunks.get(&(chunk_x, chunk_z)).cloned())
    }
}

fn world(chunks: &[((i32, i32), ChunkColumn)]) -> Arc<dyn WorldSource> {
    let mut memory = MemoryWorld::default();
    for ((x, z), column) in chunks {
        memory.chunks.insert((*x, *z), column.clone());
    }
    Arc::new(memory)
}

fn empty_world() -> Arc<dyn WorldSource> {
    Arc::new(MemoryWorld::default())
}

/// A column whose four arrays depend on every coordinate, so a layout swap
/// cannot go unnoticed.
fn sample_column(salt: u8) -> ChunkColumn {
    let mut column = ChunkColumn::new();
    for x in 0..16_u8 {
        for y in 0..128_u8 {
            for z in 0..16_u8 {
                let wide =
                    u16::from(x) * 17 + u16::from(y) * 5 + u16::from(z) * 11 + u16::from(salt);
                let block = (wide & 255) as u8;
                let metadata =
                    ((u16::from(x) + u16::from(y) * 3 + u16::from(z) * 7 + u16::from(salt)) & 15)
                        as u8;
                let block_light = ((u16::from(x) * 3 + u16::from(y) + u16::from(z) * 5) & 15) as u8;
                let sky_light =
                    ((u16::from(x) * 7 + u16::from(y) * 13 + u16::from(z) + u16::from(salt)) & 15)
                        as u8;
                column
                    .set_block_data(x, y, z, block, metadata, block_light, sky_light)
                    .expect("in bounds");
            }
        }
    }
    column
}

fn test_config() -> ServerConfig {
    ServerConfig {
        view_radius: 0,
        read_timeout: Duration::from_secs(5),
        idle_timeout_ticks: 1000,
        ..ServerConfig::default()
    }
}

/// State captured from the server side of one connection.
struct Outcome {
    events: Vec<ServerEvent>,
    error: Option<ServerError>,
    state: ServerState,
    username: Option<JavaString>,
    entity_id: Option<i32>,
    player: Option<PlayerState>,
    join_pending: usize,
}

/// Binds a server, accepts the first connection in a thread and ticks it
/// until it closes or fails.
fn spawn_server(
    config: ServerConfig,
    world: Arc<dyn WorldSource>,
) -> (SocketAddr, JoinHandle<Outcome>) {
    let server = Server::bind("127.0.0.1:0", config, world).expect("bind");
    let address = server.local_addr().expect("local address");
    let handle = thread::spawn(move || {
        let mut connection = server.accept().expect("accept");
        let mut events = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut error = None;
        loop {
            match connection.tick() {
                Ok(mut ticked) => events.append(&mut ticked),
                Err(failure) => {
                    error = Some(failure);
                    break;
                }
            }
            if connection.state() == ServerState::Closed {
                break;
            }
            assert!(Instant::now() < deadline, "server tick deadline");
            thread::sleep(Duration::from_millis(1));
        }
        Outcome {
            events,
            error,
            state: connection.state(),
            username: connection.username().cloned(),
            entity_id: connection.entity_id(),
            player: connection.player().cloned(),
            join_pending: connection.join_pending(),
        }
    });
    (address, handle)
}

/// Raw scripted peer speaking the wire format directly.
struct Peer {
    stream: TcpStream,
    buffer: Vec<u8>,
}

impl Peer {
    fn connect(address: SocketAddr) -> Self {
        let stream = TcpStream::connect(address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .expect("write timeout");
        Self {
            stream,
            buffer: Vec::new(),
        }
    }

    fn send(&mut self, packet: &Packet) {
        self.send_raw(&encode_packet(packet).expect("encode"));
    }

    fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).expect("write");
        self.stream.flush().expect("flush");
    }

    fn recv(&mut self) -> Packet {
        loop {
            let mut reader = Reader::new(&self.buffer);
            match decode_next(&mut reader, Side::Clientbound).expect("decode") {
                Some(packet) => {
                    let consumed = reader.position();
                    self.buffer.drain(..consumed);
                    return packet;
                }
                None => {
                    let mut chunk = [0_u8; 4096];
                    let read = self.stream.read(&mut chunk).expect("read");
                    assert!(read > 0, "peer closed while waiting for a packet");
                    self.buffer.extend_from_slice(&chunk[..read]);
                }
            }
        }
    }

    /// `mp` -> `mp("-")`, `nz` -> join queue up to the final `ev`.
    fn login(&mut self, username: &str) {
        self.send(&Packet::PreLogin {
            username: JavaString::from(username),
        });
        assert_eq!(
            self.recv(),
            Packet::PreLogin {
                username: JavaString::from("-")
            }
        );
        self.send(&Packet::Login {
            entity_id: 14,
            username: JavaString::from(username),
            seed: 0,
            dimension: 0,
        });
        loop {
            if self.recv().id() == 0x0D {
                break;
            }
        }
    }
}

fn join_events(events: &[ServerEvent]) -> Vec<&Packet> {
    events
        .iter()
        .filter_map(|event| match event {
            ServerEvent::Packet(packet) => Some(packet),
            _ => None,
        })
        .collect()
}

#[test]
fn login_join_sends_se_before_ef_for_every_chunk() {
    let chunks = [
        ((-1, -1), sample_column(1)),
        ((0, 0), sample_column(2)),
        ((0, 1), sample_column(3)),
        ((1, 0), sample_column(4)),
    ];
    let mut config = test_config();
    config.view_radius = 1;
    config.seed = 0x0123_4567_89AB_CDEF;
    config.spawn_x = 8;
    config.spawn_y = 64;
    config.spawn_z = 8;
    let (address, handle) = spawn_server(config, world(&chunks));

    let mut client = ClientConnection::connect(address, "Steve").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut login = None;
    let mut join = Vec::new();
    while join.last().map(Packet::id) != Some(0x0D) {
        assert!(Instant::now() < deadline, "join timed out");
        for event in client.tick().expect("tick") {
            match event {
                ClientEvent::LoggedIn(info) => login = Some(info),
                ClientEvent::Packet(packet) => join.push(packet),
                _ => {}
            }
        }
        if client.terrain_loading() {
            client.finish_terrain_loading();
        }
        thread::sleep(Duration::from_millis(1));
    }

    let login = login.expect("login event");
    assert_eq!(login.entity_id, 1);
    assert_eq!(login.username, JavaString::from("Steve"));
    assert_eq!(login.seed, 0x0123_4567_89AB_CDEF);
    assert_eq!(login.dimension, 0);

    let ids: Vec<u8> = join.iter().map(Packet::id).collect();
    assert_eq!(ids[0], 0x06, "first join packet is rc");
    assert_eq!(ids[1], 0x04, "second join packet is hg");
    assert_eq!(ids[ids.len() - 3], 0x08, "eu before s/ev");
    assert_eq!(ids[ids.len() - 2], 0x05, "s before ev");
    assert_eq!(ids[ids.len() - 1], 0x0D, "ev is last");
    let pairs = &join[2..join.len() - 3];
    assert_eq!(pairs.len(), chunks.len() * 2);
    let mut seen: Vec<(i32, i32)> = Vec::new();
    for pair in pairs.chunks(2) {
        let Packet::SetChunkVisibility {
            chunk_x,
            chunk_z,
            visible,
        } = &pair[0]
        else {
            panic!("expected se, got {:?}", pair[0]);
        };
        assert!(*visible);
        let Packet::Chunk {
            x,
            y,
            z,
            size_x,
            size_y,
            size_z,
            compressed_data,
            ..
        } = &pair[1]
        else {
            panic!("expected ef, got {:?}", pair[1]);
        };
        assert_eq!((*x, *y, *z), (*chunk_x * 16, 0, *chunk_z * 16));
        assert_eq!((*size_x, *size_y, *size_z), (16, 128, 16));
        let column = chunks
            .iter()
            .find(|((cx, cz), _)| cx == chunk_x && cz == chunk_z)
            .map(|(_, column)| column)
            .expect("chunk came from the world source");
        assert_eq!(compressed_data, &column.layout_bytes());
        seen.push((*chunk_x, *chunk_z));
    }
    seen.sort_unstable();
    let mut expected: Vec<(i32, i32)> = chunks.iter().map(|(position, _)| *position).collect();
    expected.sort_unstable();
    assert_eq!(seen, expected);

    let health = join
        .iter()
        .find_map(|packet| match packet {
            Packet::SetHealth { health } => Some(*health),
            _ => None,
        })
        .expect("eu packet");
    assert_eq!(health, 20);
    let pose = join
        .iter()
        .find_map(|packet| match packet {
            Packet::PlayerPositionAndRotation {
                x,
                y,
                stance,
                z,
                yaw,
                pitch,
                on_ground,
            } => Some((*x, *y, *stance, *z, *yaw, *pitch, *on_ground)),
            _ => None,
        })
        .expect("ev packet");
    assert_eq!(pose, (8.5, 64.0, 65.62, 8.5, 0.0, 0.0, true));

    drop(client);
    let outcome = handle.join().expect("server thread");
    assert_eq!(outcome.state, ServerState::Closed);
    assert!(
        outcome.error.is_none(),
        "unexpected error: {:?}",
        outcome.error
    );
    assert_eq!(outcome.join_pending, 0);
}

#[test]
fn serverbound_events_keep_wire_order_and_lz_stays_silent() {
    let (address, handle) = spawn_server(test_config(), empty_world());
    let mut peer = Peer::connect(address);
    peer.login("Steve");

    let sequence = [
        Packet::Chat {
            message: JavaString::from("hello"),
        },
        Packet::Respawn { dimension: 0 },
        Packet::PlayerMovement { on_ground: true },
        Packet::PlayerPosition {
            x: 1.5,
            y: 2.5,
            stance: 3.5,
            z: 4.5,
            on_ground: true,
        },
        Packet::PlayerRotation {
            yaw: 90.0,
            pitch: 45.0,
            on_ground: false,
        },
        Packet::PlayerPositionAndRotation {
            x: 5.5,
            y: 6.5,
            stance: 7.5,
            z: 8.5,
            yaw: 180.0,
            pitch: 0.5,
            on_ground: true,
        },
        Packet::MineBlock {
            status: 0,
            x: 1,
            y: 2,
            z: 3,
            face: 1,
        },
        Packet::SetHotbarSlot { slot: 3 },
        Packet::CloseContainer { window_id: 0 },
        Packet::KeepAlive,
        // A trailing chat bounds the wait: its event proves the keep-alive
        // was consumed silently.
        Packet::Chat {
            message: JavaString::from("after"),
        },
    ];
    for packet in &sequence {
        peer.send(packet);
    }
    drop(peer);

    let outcome = handle.join().expect("server thread");
    let ids: Vec<u8> = join_events(&outcome.events)
        .iter()
        .map(|packet| packet.id())
        .collect();
    assert_eq!(
        ids,
        [
            0x02, 0x01, 0x03, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x10, 0x65, 0x03
        ]
    );
    assert!(!ids.contains(&0x00), "lz produced an event");
    assert_eq!(outcome.entity_id, Some(1));
    assert_eq!(outcome.username, Some(JavaString::from("Steve")));
    assert_eq!(
        outcome.player,
        Some(PlayerState {
            x: 5.5,
            y: 6.5,
            z: 8.5,
            stance: 7.5,
            yaw: 180.0,
            pitch: 0.5,
            on_ground: true,
        })
    );
    assert!(outcome.error.is_none());
}

fn expect_violation(
    send: impl FnOnce(&mut Peer),
    check: impl Fn(&ServerError) -> bool,
    packet_id: u8,
) {
    let (address, handle) = spawn_server(test_config(), empty_world());
    let mut peer = Peer::connect(address);
    peer.login("Steve");
    send(&mut peer);
    let reason = match peer.recv() {
        Packet::Disconnect { reason } => reason,
        other => panic!("expected 0xFF, got {other:?}"),
    };
    assert_eq!(
        reason,
        JavaString::from(format!(
            "Internal exception: java.io.IOException: Bad packet id {packet_id}"
        ))
    );
    let outcome = handle.join().expect("server thread");
    let error = outcome.error.expect("protocol error");
    assert!(check(&error), "unexpected error: {error}");
    assert_eq!(outcome.state, ServerState::Closed);
}

#[test]
fn wrong_side_unknown_and_unsupported_packets_disconnect() {
    expect_violation(
        |peer| peer.send(&Packet::SetTime { time: 5 }),
        |error| {
            matches!(
                error,
                ServerError::WrongSide {
                    packet_id: 0x04,
                    side: Side::Serverbound
                }
            )
        },
        0x04,
    );
    expect_violation(
        |peer| peer.send_raw(&[0x1A]),
        |error| matches!(error, ServerError::UnknownPacketId(0x1A)),
        0x1A,
    );
    expect_violation(
        |peer| peer.send_raw(&[0x07]),
        |error| matches!(error, ServerError::UnsupportedPacketId(0x07)),
        0x07,
    );
}

#[test]
fn idle_timeout_closes_after_the_configured_ticks() {
    let mut config = test_config();
    config.idle_timeout_ticks = 3;
    let server = Server::bind("127.0.0.1:0", config, empty_world()).expect("bind");
    let address = server.local_addr().expect("address");
    let _peer = TcpStream::connect(address).expect("peer");
    let mut connection = server.accept().expect("accept");
    assert!(connection.tick().expect("tick 1").is_empty());
    assert!(connection.tick().expect("tick 2").is_empty());
    match connection.tick() {
        Err(ServerError::IdleTimeout { ticks: 3 }) => {}
        other => panic!("expected idle timeout, got {other:?}"),
    }
    assert_eq!(connection.state(), ServerState::Closed);
}

#[test]
fn join_queue_is_bounded() {
    let mut config = test_config();
    config.join_queue_capacity = 3;
    let (address, handle) = spawn_server(config, world(&[((0, 0), sample_column(1))]));
    let mut peer = Peer::connect(address);
    peer.send(&Packet::PreLogin {
        username: JavaString::from("Steve"),
    });
    assert_eq!(
        peer.recv(),
        Packet::PreLogin {
            username: JavaString::from("-")
        }
    );
    peer.send(&Packet::Login {
        entity_id: 14,
        username: JavaString::from("Steve"),
        seed: 0,
        dimension: 0,
    });
    let outcome = handle.join().expect("server thread");
    assert!(matches!(
        outcome.error,
        Some(ServerError::JoinQueueFull { capacity: 3 })
    ));
    assert_eq!(outcome.state, ServerState::Closed);
}

#[test]
fn read_buffer_overflow_disconnects() {
    let mut config = test_config();
    config.max_read_buffer = 16;
    let (address, handle) = spawn_server(config, empty_world());
    let mut peer = Peer::connect(address);
    // 0x03 pe declaring a 119-unit string but sending only 60 payload bytes:
    // the decoder needs more input forever, so the partial packet grows.
    let mut bytes = vec![0x03, 0x00, 0x77];
    bytes.extend(std::iter::repeat_n(0_u8, 60));
    peer.send_raw(&bytes);
    let outcome = handle.join().expect("server thread");
    assert!(matches!(
        outcome.error,
        Some(ServerError::ReadBufferOverflow { limit: 16 })
    ));
    assert_eq!(outcome.state, ServerState::Closed);
}

#[test]
fn read_timeout_disconnects() {
    let mut config = test_config();
    config.read_timeout = Duration::from_millis(50);
    let (address, handle) = spawn_server(config, empty_world());
    let _peer = Peer::connect(address);
    let outcome = handle.join().expect("server thread");
    assert!(matches!(outcome.error, Some(ServerError::ReadTimeout)));
    assert_eq!(outcome.state, ServerState::Closed);
}

fn accept_ready(server: &Server) -> ServerConnection {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(connection) = server.try_accept().expect("try_accept") {
            return connection;
        }
        assert!(Instant::now() < deadline, "accept timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn connection_slots_are_bounded_and_released_on_drop() {
    let mut config = test_config();
    config.max_connections = 1;
    let server = Server::bind("127.0.0.1:0", config, empty_world()).expect("bind");
    let address = server.local_addr().expect("address");
    assert!(server.try_accept().expect("idle accept").is_none());

    let first_peer = TcpStream::connect(address).expect("first peer");
    let first = accept_ready(&server);
    let second_peer = TcpStream::connect(address).expect("second peer");
    match server.try_accept() {
        Err(ServerError::ConnectionLimit { max: 1 }) => {}
        Err(other) => panic!("expected connection limit, got {other:?}"),
        Ok(_) => panic!("expected connection limit, got a connection"),
    }

    drop(first);
    let second = accept_ready(&server);
    drop(second);
    drop((first_peer, second_peer));
}

#[test]
fn peer_disconnect_is_an_event_not_an_error() {
    let (address, handle) = spawn_server(test_config(), empty_world());
    let mut peer = Peer::connect(address);
    peer.send(&Packet::PreLogin {
        username: JavaString::from("Steve"),
    });
    assert_eq!(
        peer.recv(),
        Packet::PreLogin {
            username: JavaString::from("-")
        }
    );
    peer.send(&Packet::Disconnect {
        reason: JavaString::from("bye"),
    });
    let outcome = handle.join().expect("server thread");
    assert!(matches!(
        outcome.events.last(),
        Some(ServerEvent::Disconnect { reason }) if reason == &JavaString::from("bye")
    ));
    assert!(outcome.error.is_none());
    assert_eq!(outcome.state, ServerState::Closed);
}
