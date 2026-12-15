//! Strict server-side probe for the frozen NET-002-C01 corpus.
//!
//! Usage: `server_probe [loopback|chunk]` (no argument: both documents in
//! order). Every document is staged in memory and printed only when the whole
//! run succeeded, so a late failure never leaks partial stdout.
//!
//! - `loopback` starts a real [`Server`] on 127.0.0.1, drives it with the
//!   NET-001 [`ClientConnection`] through the native sequence
//!   `mp,nz,pe,ox,ig,af,vh,ev,jv,ho,mn,lz` and finally sends the clientbound-only
//!   `hg`, then renders the dispatch order and the disconnect exactly like
//!   `loopback.tsv`. The native oracle records the *client's* disconnect after
//!   it reads `hg`; here the *server* rejects the packet and answers with a
//!   bounded `0xFF yr`, and the probe records the native generic key plus the
//!   reason text actually put on the wire. This direction swap is the
//!   documented adaptation of NET-002-A01, not native parity.
//! - `chunk` rebuilds the pinned `chunk_apply.tsv` rows: it generates the
//!   native coordinate pattern, lays it out with [`ChunkColumn`] /
//!   [`ChunkSection`], hashes the payload with the SHA-256 below, applies the
//!   payload through the native layout and reads the pinned coordinates back.
//!   The no-`se` control is not registered in the chunk map, so its data is
//!   lost and every readback is the native dummy `li` value 0.
//!
//! The header JAR SHA is the pin of the native origin, not a claim that this
//! process read the JAR.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use beta_protocol::connection::{ClientConnection, ClientEvent};
use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::server::{
    ChunkColumn, Server, ServerConfig, ServerError, ServerEvent, ServerState, WorldSource,
    WorldSourceError,
};

/// SHA-256 of the pinned `client-b1.7.3.jar` (`provenance.json`).
const JAR_SHA256: &str = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

/// The fixed native serverbound sequence of `loopback.tsv`.
const LOOPBACK_SEQUENCE: [u8; 12] = [
    0x02, 0x01, 0x03, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x10, 0x65, 0x00,
];

/// The clientbound-only packet sent after the sequence to trigger the
/// disconnect (native `hg`, Bad packet id 4).
const LOOPBACK_BAD_ID: u8 = 0x04;

const LOOPBACK_COLUMNS: &str = "kind\tid\thandler\targ_class";
const CHUNK_COLUMNS: &str = "case\tse\torigin\tdim\th\tpayload_sha256\tchunk\treadback\tpinned";

const TICK: Duration = Duration::from_millis(1);
const DEADLINE: Duration = Duration::from_secs(10);

/// Native coordinate pattern pinned by the chunk oracle.
fn pattern(x: i32, y: i32, z: i32) -> (u8, u8, u8, u8) {
    (
        ((x * 17 + y * 5 + z * 11) & 255) as u8,
        ((x + y * 3 + z * 7) & 15) as u8,
        ((x * 3 + y + z * 5) & 15) as u8,
        ((x * 7 + y * 13 + z) & 15) as u8,
    )
}

/// A full 16x128x16 column filled with the pattern, anchored at chunk
/// `(chunk_x, chunk_z)` (local coordinates map to absolute block positions).
fn pattern_column(chunk_x: i32, chunk_z: i32) -> Result<ChunkColumn, WorldSourceError> {
    let mut column = ChunkColumn::new();
    for local_x in 0..16_u8 {
        for y in 0..128_u8 {
            for local_z in 0..16_u8 {
                let x = chunk_x * 16 + i32::from(local_x);
                let z = chunk_z * 16 + i32::from(local_z);
                let (block, metadata, block_light, sky_light) = pattern(x, i32::from(y), z);
                column.set_block_data(
                    local_x,
                    y,
                    local_z,
                    block,
                    metadata,
                    block_light,
                    sky_light,
                )?;
            }
        }
    }
    Ok(column)
}

/// World source backed by an in-memory chunk map.
struct ProbeWorld {
    chunks: BTreeMap<(i32, i32), ChunkColumn>,
}

impl WorldSource for ProbeWorld {
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError> {
        Ok(self.chunks.get(&(chunk_x, chunk_z)).cloned())
    }
}

/// Native handler for a packet class (`dispatch.tsv`; af/vh/ev inherit
/// `ig.a(ti)`, sv/sb/pz inherit `uh.a(ti)`, lz invokes nothing).
fn handler_name(class: &str) -> String {
    match class {
        "lz" => "-".to_string(),
        "af" | "vh" | "ev" => "a(ig)".to_string(),
        "sv" | "sb" | "pz" => "a(uh)".to_string(),
        other => format!("a({other})"),
    }
}

fn java_text(value: &JavaString) -> Result<String, String> {
    String::from_utf16(value.units()).map_err(|_| "string is not valid UTF-16".to_string())
}

/// One dispatch row of `loopback.tsv`.
struct DispatchRow {
    id: u8,
    handler: String,
    arg_class: String,
}

/// Everything the loopback probe asserts on the client side.
struct LoopbackClient {
    join_ids: Vec<u8>,
    disconnect_reason: JavaString,
}

fn loopback_document() -> Result<String, String> {
    let column = pattern_column(0, 0).map_err(|error| error.to_string())?;
    let world = Arc::new(ProbeWorld {
        chunks: BTreeMap::from([((0, 0), column.clone())]),
    });
    let config = ServerConfig {
        view_radius: 0,
        seed: 0,
        dimension: 0,
        spawn_x: 0,
        spawn_y: 64,
        spawn_z: 0,
        max_dispatches_per_tick: 1,
        read_timeout: Duration::from_secs(5),
        idle_timeout_ticks: 1000,
        ..ServerConfig::default()
    };
    let server = Server::bind("127.0.0.1:0", config, world).map_err(|error| error.to_string())?;
    let address = server.local_addr().map_err(|error| error.to_string())?;

    let handle = thread::spawn(
        move || -> Result<(Vec<ServerEvent>, Option<ServerError>), String> {
            let mut connection = server.accept().map_err(|error| error.to_string())?;
            let mut events = Vec::new();
            let deadline = Instant::now() + DEADLINE;
            loop {
                match connection.tick() {
                    Ok(mut ticked) => events.append(&mut ticked),
                    Err(error) => return Ok((events, Some(error))),
                }
                if connection.state() == ServerState::Closed {
                    return Ok((events, None));
                }
                if Instant::now() >= deadline {
                    return Err("loopback server timed out".to_string());
                }
                thread::sleep(TICK);
            }
        },
    );

    let client = drive_loopback_client(address, &column);
    let server = handle
        .join()
        .map_err(|_| "loopback server thread panicked".to_string())?;
    let client = client?;
    let (events, error) = server?;
    let error = error.ok_or("loopback server closed without a protocol error")?;
    render_loopback(&events, &error, &client)
}

fn drive_loopback_client(
    address: SocketAddr,
    column: &ChunkColumn,
) -> Result<LoopbackClient, String> {
    let deadline = Instant::now() + DEADLINE;
    let mut client =
        ClientConnection::connect(address, "Probe").map_err(|error| error.to_string())?;

    // The tick that logs in may already deliver join packets, so collect
    // events during the state wait instead of discarding them.
    let mut logged_in = false;
    let mut join = Vec::new();
    while !logged_in || join.last().map(Packet::id) != Some(0x0D) {
        if Instant::now() >= deadline {
            return Err("client login/join timed out".to_string());
        }
        for event in client.tick().map_err(|error| error.to_string())? {
            match event {
                ClientEvent::LoggedIn(_) => logged_in = true,
                ClientEvent::Packet(packet) if logged_in => join.push(packet),
                _ => {}
            }
        }
        if logged_in && client.terrain_loading() {
            client.finish_terrain_loading();
        }
        thread::sleep(TICK);
    }

    // Join sequence: rc, hg, se/ef per chunk, eu, s, ev.
    let join_ids: Vec<u8> = join.iter().map(Packet::id).collect();
    let expected_join = [0x06, 0x04, 0x32, 0x33, 0x08, 0x05, 0x0D];
    if join_ids != expected_join {
        return Err(format!(
            "join order {join_ids:02x?} differs from native {expected_join:02x?}"
        ));
    }
    match &join[2] {
        Packet::SetChunkVisibility {
            chunk_x,
            chunk_z,
            visible,
        } => {
            if (*chunk_x, *chunk_z, *visible) != (0, 0, true) {
                return Err("join se does not register chunk (0,0)".to_string());
            }
        }
        other => return Err(format!("join packet 3 is not se: {other:?}")),
    }
    match &join[3] {
        Packet::Chunk {
            x,
            y,
            z,
            size_x,
            size_y,
            size_z,
            compressed_data,
            ..
        } => {
            if (*x, *y, *z, *size_x, *size_y, *size_z) != (0, 0, 0, 16, 128, 16) {
                return Err("join ef header differs from a full column".to_string());
            }
            if *compressed_data != column.layout_bytes() {
                return Err("join ef payload differs from the world column".to_string());
            }
        }
        other => return Err(format!("join packet 4 is not ef: {other:?}")),
    }

    // The fixed sequence; the first two ids were already sent by the client
    // handshake, the last one is a keep-alive that must stay silent.
    let sequence = [
        Packet::Chat {
            message: JavaString::from("probe"),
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
    ];
    let mut sent = vec![0x02, 0x01];
    for packet in &sequence {
        client.send(packet).map_err(|error| error.to_string())?;
        sent.push(packet.id());
    }
    if sent != LOOPBACK_SEQUENCE {
        return Err(format!(
            "probe sequence {sent:02x?} differs from the fixture sequence"
        ));
    }
    // Clientbound-only `hg`: the server must reject it.
    client
        .send(&Packet::SetTime { time: 0 })
        .map_err(|error| error.to_string())?;

    let mut disconnect_reason = None;
    while disconnect_reason.is_none() {
        if Instant::now() >= deadline {
            return Err("disconnect timed out".to_string());
        }
        for event in client.tick().map_err(|error| error.to_string())? {
            if let ClientEvent::Disconnect(reason) = event {
                disconnect_reason = Some(reason);
            }
        }
        thread::sleep(TICK);
    }
    Ok(LoopbackClient {
        join_ids,
        disconnect_reason: disconnect_reason.expect("checked above"),
    })
}

fn render_loopback(
    events: &[ServerEvent],
    error: &ServerError,
    client: &LoopbackClient,
) -> Result<String, String> {
    let rows: Vec<DispatchRow> = events
        .iter()
        .map(|event| match event {
            ServerEvent::Packet(packet) => Ok(DispatchRow {
                id: packet.id(),
                handler: handler_name(packet.class_name()),
                arg_class: packet.class_name().to_string(),
            }),
            other => Err(format!("unexpected loopback event {other:?}")),
        })
        .collect::<Result<_, _>>()?;
    let expected: Vec<u8> = LOOPBACK_SEQUENCE
        .iter()
        .copied()
        .filter(|id| *id != 0x00)
        .collect();
    let ids: Vec<u8> = rows.iter().map(|row| row.id).collect();
    if ids != expected {
        return Err(format!(
            "server dispatched {ids:02x?}, expected {expected:02x?}"
        ));
    }

    let reason = error
        .disconnect_reason()
        .ok_or("protocol error has no disconnect reason")?;
    let packet_id = match error {
        ServerError::WrongSide { packet_id, .. } => *packet_id,
        other => return Err(format!("expected a wrong-side error, got {other:?}")),
    };
    if packet_id != LOOPBACK_BAD_ID {
        return Err(format!(
            "disconnect names packet {packet_id:#04x}, expected {LOOPBACK_BAD_ID:#04x}"
        ));
    }
    if client.disconnect_reason != reason {
        return Err("client and server disconnect reasons differ".to_string());
    }

    let mut out = String::new();
    writeln!(out, "#LOOPBACK 1 {JAR_SHA256}").expect("string write");
    let sequence = LOOPBACK_SEQUENCE
        .iter()
        .map(|id| format!("{id:02x}"))
        .collect::<Vec<_>>()
        .join(",");
    writeln!(out, "seq\t{sequence}").expect("string write");
    writeln!(out, "{LOOPBACK_COLUMNS}").expect("string write");
    for row in &rows {
        writeln!(
            out,
            "dispatch\t{:02x}\t{}\t{}",
            row.id, row.handler, row.arg_class
        )
        .expect("string write");
    }
    writeln!(
        out,
        "disconnect\t{packet_id:02x}\t{}\t{}",
        ServerError::DISCONNECT_KEY,
        java_text(&reason)?
    )
    .expect("string write");
    // The join ids are part of the probe's self-check, not of the document.
    if client.join_ids.last() != Some(&0x0D) {
        return Err("join sequence has no final ev".to_string());
    }
    Ok(out)
}

/// One chunk case pinned by `chunk_apply.tsv`.
struct ChunkCase {
    name: &'static str,
    se: bool,
    x: i32,
    y: i32,
    z: i32,
    d: i32,
    e: i32,
    f: i32,
    pinned: [(i32, i32, i32); 4],
}

const CHUNK_CASES: [ChunkCase; 3] = [
    ChunkCase {
        name: "full-column",
        se: true,
        x: 0,
        y: 0,
        z: 0,
        d: 16,
        e: 128,
        f: 16,
        pinned: [(0, 0, 0), (1, 2, 3), (5, 64, 7), (15, 127, 15)],
    },
    ChunkCase {
        name: "section-y32",
        se: true,
        x: 0,
        y: 32,
        z: 0,
        d: 16,
        e: 16,
        f: 16,
        pinned: [(0, 32, 0), (3, 35, 4), (5, 37, 6), (15, 47, 15)],
    },
    ChunkCase {
        name: "no-se",
        se: false,
        x: 16,
        y: 0,
        z: 0,
        d: 16,
        e: 16,
        f: 16,
        pinned: [(16, 0, 0), (17, 1, 1), (31, 15, 15), (20, 7, 9)],
    },
];

fn chunk_document() -> Result<String, String> {
    let mut out = String::new();
    writeln!(out, "#CHUNK_APPLY 1 {JAR_SHA256}").expect("string write");
    writeln!(out, "{CHUNK_COLUMNS}").expect("string write");
    for case in CHUNK_CASES {
        let chunk_x = case.x >> 4;
        let chunk_z = case.z >> 4;
        let pattern = pattern_column(chunk_x, chunk_z).map_err(|error| error.to_string())?;
        let origin = (case.x, case.y, case.z);
        let dims = (case.d, case.e, case.f);
        let payload = if case.e == 128 {
            pattern.layout_bytes()
        } else {
            let section_y = usize::try_from(case.y / 16).expect("non-negative section index");
            pattern
                .section(section_y)
                .ok_or("section outside the column")?
                .layout_bytes()
        };
        let digest = sha256_hex(&payload);

        // 0x32 se registers the chunk; 0x33 ef applies the payload to it.
        let mut world: BTreeMap<(i32, i32), ChunkColumn> = BTreeMap::new();
        if case.se {
            world.insert((chunk_x, chunk_z), ChunkColumn::new());
        }
        let (chunk_label, readback, pinned_values) =
            if let Some(column) = world.get_mut(&(chunk_x, chunk_z)) {
                column
                    .apply_payload(origin, dims, &payload)
                    .map_err(|error| error.to_string())?;
                verify_region(column, &case)?;
                ("lm", "match", pinned_values(column, &case)?)
            } else {
                // Native dummy `li`: every accessor returns 0.
                ("li", "lost", vec![(0, 0, 0, 0); 4])
            };
        let pinned = case
            .pinned
            .iter()
            .zip(pinned_values.iter())
            .map(|((x, y, z), (block, metadata, block_light, sky_light))| {
                format!("{x},{y},{z}:{block},{metadata},{block_light},{sky_light}")
            })
            .collect::<Vec<_>>()
            .join(";");
        writeln!(
            out,
            "{}\t{}\t{},{},{}\t{},{},{}\t{}\t{}\t{}\t{}\t{}",
            case.name,
            u8::from(case.se),
            case.x,
            case.y,
            case.z,
            case.d,
            case.e,
            case.f,
            payload.len(),
            digest,
            chunk_label,
            readback,
            pinned
        )
        .expect("string write");
    }
    Ok(out)
}

/// Checks every cell of the applied region against the native pattern.
fn verify_region(column: &ChunkColumn, case: &ChunkCase) -> Result<(), String> {
    let chunk_x = case.x >> 4;
    let chunk_z = case.z >> 4;
    for x in case.x..case.x + case.d {
        for y in case.y..case.y + case.e {
            for z in case.z..case.z + case.f {
                let local_x = u8::try_from(x - chunk_x * 16).expect("local x");
                let local_y = u8::try_from(y).expect("local y");
                let local_z = u8::try_from(z - chunk_z * 16).expect("local z");
                let actual = (
                    column
                        .block(local_x, local_y, local_z)
                        .map_err(|e| e.to_string())?,
                    column
                        .metadata(local_x, local_y, local_z)
                        .map_err(|e| e.to_string())?,
                    column
                        .block_light(local_x, local_y, local_z)
                        .map_err(|e| e.to_string())?,
                    column
                        .sky_light(local_x, local_y, local_z)
                        .map_err(|e| e.to_string())?,
                );
                let expected = pattern(x, y, z);
                if actual != expected {
                    return Err(format!(
                        "readback mismatch at {x},{y},{z}: {actual:?} != {expected:?}"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn pinned_values(column: &ChunkColumn, case: &ChunkCase) -> Result<Vec<(u8, u8, u8, u8)>, String> {
    let chunk_x = case.x >> 4;
    let chunk_z = case.z >> 4;
    case.pinned
        .iter()
        .map(|(x, y, z)| {
            let local_x = u8::try_from(x - chunk_x * 16).map_err(|e| e.to_string())?;
            let local_y = u8::try_from(*y).map_err(|e| e.to_string())?;
            let local_z = u8::try_from(z - chunk_z * 16).map_err(|e| e.to_string())?;
            Ok((
                column
                    .block(local_x, local_y, local_z)
                    .map_err(|e| e.to_string())?,
                column
                    .metadata(local_x, local_y, local_z)
                    .map_err(|e| e.to_string())?,
                column
                    .block_light(local_x, local_y, local_z)
                    .map_err(|e| e.to_string())?,
                column
                    .sky_light(local_x, local_y, local_z)
                    .map_err(|e| e.to_string())?,
            ))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// SHA-256 (the probe cannot take a new dependency for one hash).
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut schedule = [0_u32; 64];
        for (index, word) in block.chunks_exact(4).enumerate() {
            schedule[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let s0 = schedule[index - 15].rotate_right(7)
                ^ schedule[index - 15].rotate_right(18)
                ^ (schedule[index - 15] >> 3);
            let s1 = schedule[index - 2].rotate_right(17)
                ^ schedule[index - 2].rotate_right(19)
                ^ (schedule[index - 2] >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[index])
                .wrapping_add(schedule[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut out = [0_u8; 32];
    for (index, value) in state.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    sha256(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => {
            loopback_document().and_then(|loopback| chunk_document().map(|chunk| loopback + &chunk))
        }
        [mode] if mode == "loopback" => loopback_document(),
        [mode] if mode == "chunk" => chunk_document(),
        _ => {
            eprintln!("usage: server_probe [loopback|chunk]");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(document) => match io::stdout().lock().write_all(document.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("server_probe: failed to write stdout: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("server_probe: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{handler_name, pattern, sha256_hex};

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
    }

    #[test]
    fn native_handler_table_is_pinned() {
        assert_eq!(handler_name("lz"), "-");
        assert_eq!(handler_name("af"), "a(ig)");
        assert_eq!(handler_name("vh"), "a(ig)");
        assert_eq!(handler_name("ev"), "a(ig)");
        assert_eq!(handler_name("sv"), "a(uh)");
        assert_eq!(handler_name("mp"), "a(mp)");
    }

    #[test]
    fn pattern_matches_the_pinned_chunk_rows() {
        assert_eq!(pattern(1, 2, 3), (60, 12, 4, 4));
        assert_eq!(pattern(5, 64, 7), (226, 6, 2, 10));
        assert_eq!(pattern(15, 127, 15), (31, 5, 7, 11));
        assert_eq!(pattern(3, 35, 4), (14, 8, 0, 0));
    }
}
