//! Integration test for the NET-001-A02 client connection loop.
//!
//! A local scripted server (`std::net` only, no test framework beyond the
//! standard harness) replays frozen native stream bytes from
//! `tests/fixtures/network/native.tsv` and asserts that the client puts the
//! byte-identical native `mp`, `nz` and `lz` packets on the wire. The native
//! client is not executed; the handshake order is bytecode-confirmed
//! (`wz.run` -> `mp`; `nb.a(mp)` -> `nz(username, 14)`; `gg.a()` -> `lz`
//! every 20 ticks).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use beta_protocol::connection::{
    ClientConnection, ClientEvent, ConnectionConfig, ConnectionError, ConnectionState, PlayerState,
};
use beta_protocol::packet::{JavaString, Packet};

/// Decodes the lowercase hex used by the frozen native TSV capture.
fn native(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "odd hex length: {hex}");
    (0..hex.len() / 2)
        .map(|index| u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).expect("hex"))
        .collect()
}

// tests/fixtures/network/native.tsv, one entry per line, unchanged bytes.
const NATIVE_MP_PLAYER1: &str = "0200070050006c00610079006500720031"; // mp-prelogin
const NATIVE_NZ_SERVER: &str = "010001e240000500530074006500760065ffffffffffffffd6ff"; // nz-login
const NATIVE_STREAM_CLIENTBOUND: &str =
    "040000011f71fb04cb060000006400000040ffffff383200000005fffffff901"; // stream-clientbound
const NATIVE_AF: &str = "0b40592000000000004050000000000000405067ae147ae148c03e40000000000001"; // af-player-position
const NATIVE_VH: &str = "0c42b40000c236000000"; // vh-player-rotation
const NATIVE_EV: &str =
    "0d3ff80000000000004004000000000000400c0000000000004012000000000000433400003f00000001"; // ev-player-posrot
const NATIVE_IG: &str = "0a01"; // ig-player-movement
const NATIVE_EF_TINY: &str = "33000000000000000000000000000000000a78da6364020000060004"; // ef-chunk-tiny
const NATIVE_S_EQUIPMENT: &str = "050000002affff01030000"; // s-equipment
const NATIVE_MN: &str = "6500"; // mn-close-container
const NATIVE_DISCONNECT: &str = "ff000c0044006900730063006f006e006e00650063007400650064"; // yr-disconnect ("Disconnected")

/// `mp` response for offline mode: string "-" (`nb.a(mp)` compares with
/// `"-"`). Derived from the native string encoding, not from a corpus case.
const NATIVE_MP_OFFLINE: &str = "020001002d";

/// `nz(username, 14)` as queued by `nb.a(mp)` on the native client:
/// id 01, entity id 14, str16 "Player1", seed 0, dimension 0.
const NATIVE_NZ_CLIENT_PLAYER1: &str =
    "010000000e00070050006c00610079006500720031000000000000000000";

fn read_native(socket: &mut TcpStream, hex: &str) {
    let expected = native(hex);
    let mut actual = vec![0_u8; expected.len()];
    socket
        .read_exact(&mut actual)
        .unwrap_or_else(|error| panic!("server read of {} bytes: {error}", expected.len()));
    assert_eq!(actual, expected, "client bytes differ from native {hex}");
}

fn spawn_scripted_server(listener: TcpListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("accept");
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .expect("write timeout");

        // wz.run: mp(username) is the first packet.
        read_native(&mut socket, NATIVE_MP_PLAYER1);
        // nb.a(mp): offline-mode hash.
        socket
            .write_all(&native(NATIVE_MP_OFFLINE))
            .expect("write mp");
        // nb.a(mp) with "-": nz(username, 14).
        read_native(&mut socket, NATIVE_NZ_CLIENT_PLAYER1);
        // nb.a(nz) plus the rest of the frozen clientbound stream.
        let mut stream = native(NATIVE_NZ_SERVER);
        stream.extend(native(NATIVE_STREAM_CLIENTBOUND));
        stream.extend(native(NATIVE_AF));
        stream.extend(native(NATIVE_VH));
        stream.extend(native(NATIVE_EV));
        stream.extend(native(NATIVE_IG));
        stream.extend(native(NATIVE_EF_TINY));
        stream.extend(native(NATIVE_S_EQUIPMENT));
        stream.extend(native(NATIVE_MN));
        socket.write_all(&stream).expect("write stream");
        // gg.a(): one lz keep-alive after 20 ticks.
        read_native(&mut socket, "00");
        socket
            .write_all(&native(NATIVE_DISCONNECT))
            .expect("write disconnect");
    })
}

fn tick_until_state(client: &mut ClientConnection, state: ConnectionState) -> Vec<ClientEvent> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while client.state() != state {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {state:?}, still {:?}",
            client.state()
        );
        events.extend(client.tick().expect("tick"));
        thread::sleep(Duration::from_millis(1));
    }
    events
}

#[test]
fn handshake_stream_and_keepalive_match_native_bytes() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let server = spawn_scripted_server(listener);

    let mut client = ClientConnection::connect(address, "Player1").expect("connect");
    assert_eq!(client.state(), ConnectionState::Handshaking);
    let mut events = tick_until_state(&mut client, ConnectionState::Playing);

    assert_eq!(
        client.login(),
        Some(&beta_protocol::connection::LoginInfo {
            entity_id: 123456,
            username: JavaString::from("Steve"),
            seed: -42,
            dimension: -1,
        })
    );

    // The login tick itself is not a Playing tick; the next 20 ticks are,
    // and the 20th queues exactly one lz.
    for tick in 1..=19 {
        let ticked = client.tick().expect("tick");
        assert!(
            !ticked
                .iter()
                .any(|event| matches!(event, ClientEvent::KeepAliveSent)),
            "keep-alive sent at Playing tick {tick}"
        );
        events.extend(ticked);
    }
    let ticked = client.tick().expect("tick");
    assert!(
        ticked
            .iter()
            .any(|event| matches!(event, ClientEvent::KeepAliveSent)),
        "no keep-alive at Playing tick 20"
    );
    events.extend(ticked);

    // Pose packets were applied in stream order; ev/ig are last.
    assert_eq!(
        client.player(),
        &PlayerState {
            x: 1.5,
            y: 2.5,
            z: 4.5,
            stance: 3.5,
            yaw: 180.0,
            pitch: 0.5,
            on_ground: true,
        }
    );

    let packets: Vec<&Packet> = events
        .iter()
        .filter_map(|event| match event {
            ClientEvent::Packet(packet) => Some(packet),
            _ => None,
        })
        .collect();
    assert!(packets.contains(&&Packet::SetTime {
        time: 1_234_567_890_123
    }));
    assert!(packets.contains(&&Packet::SpawnPosition {
        x: 100,
        y: 64,
        z: -200
    }));
    assert!(packets.contains(&&Packet::SetChunkVisibility {
        chunk_x: 5,
        chunk_z: -7,
        visible: true
    }));
    assert!(packets.contains(&&Packet::SetEquipment {
        entity_id: 42,
        slot: -1,
        item_id: 259,
        damage: 0
    }));
    assert!(packets.contains(&&Packet::CloseContainer { window_id: 0 }));
    // 0x33 yields inflated bytes only: zlib("0102") inflates to the two
    // block bytes 01 02, zero-padded to capacity 2.
    let chunk = packets
        .iter()
        .find_map(|packet| match packet {
            Packet::Chunk {
                compressed_data, ..
            } => Some(compressed_data),
            _ => None,
        })
        .expect("chunk event");
    assert_eq!(chunk.as_slice(), &[1, 2]);

    // The scripted server sends 0xFF once it has seen the keep-alive.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut disconnect = None;
    while disconnect.is_none() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for disconnect, state {:?}",
            client.state()
        );
        for event in client.tick().expect("tick") {
            if let ClientEvent::Disconnect(reason) = event {
                disconnect = Some(reason);
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(disconnect, Some(JavaString::from("Disconnected")));
    assert_eq!(client.state(), ConnectionState::Closed);
    assert_eq!(
        client.disconnect_reason(),
        Some(&JavaString::from("Disconnected"))
    );

    server.join().expect("server thread");
}

#[test]
fn online_mode_hash_is_rejected() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("accept");
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        read_native(&mut socket, NATIVE_MP_PLAYER1);
        // Any hash other than "-" asks for session auth (out of scope).
        socket
            .write_all(&native(NATIVE_MP_PLAYER1))
            .expect("write hash");
        thread::sleep(Duration::from_millis(50));
    });

    let mut client = ClientConnection::connect(address, "Player1").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut failure = None;
    while failure.is_none() {
        assert!(Instant::now() < deadline, "no online-mode rejection");
        match client.tick() {
            Ok(_) => thread::sleep(Duration::from_millis(1)),
            Err(error) => failure = Some(error),
        }
    }
    assert!(matches!(
        failure,
        Some(ConnectionError::OnlineModeUnsupported { .. })
    ));
    assert_eq!(client.state(), ConnectionState::Closed);
    server.join().expect("server thread");
}

#[test]
fn read_timeout_disconnects() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let (_socket, _) = listener.accept().expect("accept");
        // Hold the connection open without sending anything.
        thread::sleep(Duration::from_millis(500));
    });

    let config = ConnectionConfig {
        read_timeout: Duration::from_millis(50),
        ..ConnectionConfig::new("Player1")
    };
    let mut client = ClientConnection::connect_with(address, config).expect("connect");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut failure = None;
    while failure.is_none() {
        assert!(Instant::now() < deadline, "no read timeout reported");
        match client.tick() {
            Ok(_) => thread::sleep(Duration::from_millis(5)),
            Err(error) => failure = Some(error),
        }
    }
    assert!(matches!(failure, Some(ConnectionError::ReadTimeout)));
    assert_eq!(client.state(), ConnectionState::Closed);
    server.join().expect("server thread");
}

#[test]
fn read_buffer_overflow_disconnects() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("accept");
        // 0x03 pe with a 119-unit string length but only 60 bytes of chars:
        // the decoder needs more input forever, so the partial packet grows.
        let mut bytes = vec![0x03, 0x00, 0x77];
        bytes.extend(std::iter::repeat_n(0_u8, 60));
        socket.write_all(&bytes).expect("write partial packet");
        thread::sleep(Duration::from_millis(500));
    });

    let config = ConnectionConfig {
        max_read_buffer: 16,
        ..ConnectionConfig::new("Player1")
    };
    let mut client = ClientConnection::connect_with(address, config).expect("connect");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut failure = None;
    while failure.is_none() {
        assert!(Instant::now() < deadline, "no overflow reported");
        match client.tick() {
            Ok(_) => thread::sleep(Duration::from_millis(5)),
            Err(error) => failure = Some(error),
        }
    }
    assert!(matches!(
        failure,
        Some(ConnectionError::ReadBufferOverflow { limit: 16 })
    ));
    assert_eq!(client.state(), ConnectionState::Closed);
    server.join().expect("server thread");
}
