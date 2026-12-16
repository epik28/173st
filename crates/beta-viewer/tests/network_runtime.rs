//! NET-003-A01 end-to-end tests: the viewer network runtime against an
//! in-process `beta-server` (and the protocol server core for the player
//! pose, which `ServerRuntime` does not expose).

// The module is shared with the binary target; this test uses a subset.
#[allow(dead_code)]
#[path = "../src/network_runtime.rs"]
mod network_runtime;

use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::server::{Server, ServerConfig, ServerEvent, WorldSource};
use beta_server::{DEFAULT_MAX_EDITS, GeneratedWorldSource, RuntimeEvent, ServerRuntime};
use network_runtime::{NetworkConfig, NetworkRuntime, NetworkState, PlayerPose};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(20);

fn deadline() -> Instant {
    Instant::now() + DEADLINE
}

#[test]
fn viewer_joins_a_beta_server_receives_chunks_chats_and_disconnects() {
    let seed = 42;
    let view_radius = 2;
    let mut server = ServerRuntime::bind(
        "127.0.0.1:0",
        ServerConfig {
            view_radius,
            seed,
            spawn_x: 8,
            spawn_y: 64,
            spawn_z: 8,
            ..ServerConfig::default()
        },
        Arc::new(GeneratedWorldSource::new(seed, view_radius)),
        DEFAULT_MAX_EDITS,
    )
    .unwrap();
    let address = server.local_addr().unwrap();

    let mut client = NetworkRuntime::new(NetworkConfig::new("Tester"));
    client.connect(address).unwrap();
    assert_eq!(client.state(), NetworkState::Connecting);

    let mut accepted = false;
    let stop = deadline();
    while Instant::now() < stop
        && !(client.state() == NetworkState::Playing && client.loaded_chunks() == 25)
    {
        for event in server.tick().unwrap() {
            if matches!(event, RuntimeEvent::Accepted { .. }) {
                accepted = true;
            }
        }
        client.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(accepted, "server never accepted the viewer");
    assert_eq!(
        client.state(),
        NetworkState::Playing,
        "last error: {:?}",
        client.last_error()
    );
    assert_eq!(client.loaded_chunks(), 25, "expected the 5x5 join window");
    assert_eq!(client.login().unwrap().username, JavaString::from("Tester"));

    // Every published column is the server's own column for that chunk.
    let source = GeneratedWorldSource::new(seed, view_radius);
    for (chunk_x, chunk_z) in [(-2, -2), (0, 0), (2, 2)] {
        let expected = source.chunk(chunk_x, chunk_z).unwrap().unwrap();
        let actual = client.chunk(chunk_x, chunk_z).expect("chunk published");
        assert_eq!(
            actual.raw_arrays(),
            expected.native_arrays(),
            "chunk ({chunk_x}, {chunk_z})"
        );
    }
    let expected_block = source.chunk(0, 0).unwrap().unwrap().block(0, 0, 0).unwrap();
    assert_eq!(client.block(0, 0, 0).unwrap().id, expected_block);
    assert!(client.block_scene().is_some());

    // Chat reaches the server's rebroadcast path.
    client.send_chat("hello from the viewer").unwrap();
    let mut seen = None;
    let stop = deadline();
    while Instant::now() < stop && seen.is_none() {
        for event in server.tick().unwrap() {
            if let RuntimeEvent::ChatBroadcast { message, .. } = event {
                seen = Some(message);
            }
        }
        client.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(seen.unwrap(), JavaString::from("hello from the viewer"));

    // Disconnect drops the server-side connection.
    client.disconnect(JavaString::from("bye"));
    let stop = deadline();
    while Instant::now() < stop && server.connection_count() != 0 {
        server.tick().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(server.connection_count(), 0);
    assert_eq!(client.state(), NetworkState::Closed);
}

#[test]
fn position_and_rotation_are_coalesced_to_one_packet_per_tick() {
    let world: Arc<dyn WorldSource> = Arc::new(GeneratedWorldSource::new(7, 0));
    let server = Server::bind(
        "127.0.0.1:0",
        ServerConfig {
            view_radius: 0,
            spawn_x: 8,
            spawn_y: 64,
            spawn_z: 8,
            ..ServerConfig::default()
        },
        world,
    )
    .unwrap();
    let address = server.local_addr().unwrap();
    let mut client = NetworkRuntime::new(NetworkConfig::new("Poser"));
    client.connect(address).unwrap();
    let mut connection = server.accept().unwrap();

    let stop = deadline();
    while Instant::now() < stop && client.state() != NetworkState::Playing {
        let _ = connection.tick();
        client.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(client.state(), NetworkState::Playing);
    // Let the join sequence drain fully so only movement packets remain.
    let stop = deadline();
    while Instant::now() < stop && connection.join_pending() != 0 {
        let _ = connection.tick();
        client.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    let _ = connection.tick();

    let pose = PlayerPose {
        x: 8.5,
        y: 64.0,
        stance: 65.62,
        z: -3.25,
        yaw: 90.0,
        pitch: -12.5,
        on_ground: true,
    };
    client.set_player_pose(pose);
    // A second pose before the tick replaces the first: one packet per tick.
    client.set_player_pose(PlayerPose { x: 8.75, ..pose });
    client.tick();

    let mut movement = Vec::new();
    let stop = deadline();
    while Instant::now() < stop && movement.is_empty() {
        for event in connection.tick().unwrap() {
            if let ServerEvent::Packet(
                packet @ (Packet::PlayerPosition { .. }
                | Packet::PlayerRotation { .. }
                | Packet::PlayerMovement { .. }
                | Packet::PlayerPositionAndRotation { .. }),
            ) = event
            {
                movement.push(packet);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(movement.len(), 1, "expected exactly one movement packet");
    match &movement[0] {
        Packet::PlayerPositionAndRotation {
            x,
            y,
            stance,
            z,
            yaw,
            pitch,
            on_ground,
        } => {
            assert_eq!((*x, *y, *stance, *z), (8.75, 64.0, 65.62, -3.25));
            assert_eq!(
                (yaw.to_bits(), pitch.to_bits()),
                (90.0_f32.to_bits(), (-12.5_f32).to_bits())
            );
            assert!(*on_ground);
        }
        other => panic!("expected ev, got {other:?}"),
    }
    let player = connection.player().unwrap();
    assert_eq!(
        (player.x, player.y, player.stance, player.z),
        (8.75, 64.0, 65.62, -3.25)
    );
    assert_eq!((player.yaw, player.pitch), (90.0, -12.5));
    assert!(player.on_ground);

    // No pose change: the next ticks send no movement packet.
    for _ in 0..3 {
        client.tick();
    }
    let mut extra = 0;
    for _ in 0..5 {
        for event in connection.tick().unwrap() {
            if let ServerEvent::Packet(
                Packet::PlayerPosition { .. }
                | Packet::PlayerRotation { .. }
                | Packet::PlayerMovement { .. }
                | Packet::PlayerPositionAndRotation { .. },
            ) = event
            {
                extra += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(extra, 0);
}
