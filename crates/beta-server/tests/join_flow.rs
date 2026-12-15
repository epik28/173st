//! Join/chat/edit flows of the NET-002-A02 server, driven by the scripted
//! NET-001 [`ClientConnection`] against a real local [`ServerRuntime`].
//!
//! Everything is bounded by socket timeouts and a test deadline; the save
//! case uses a synthetic region file in a temporary directory, never an
//! original world.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use beta_core::nbt::{self, NamedTag, Tag};
use beta_core::region::{RegionLimits, local_coord, region_coord};
use beta_core::region_edit::{REGION_SECTOR_BYTES, replace_native};
use beta_core::worldgen::{WorldType, generate_chunk};
use beta_protocol::connection::{ClientConnection, ClientEvent};
use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::server::{CHUNK_NIBBLES, ChunkColumn, ServerConfig, WorldSource};
use beta_server::{EditError, GeneratedWorldSource, RuntimeEvent, SaveWorldSource, ServerRuntime};

fn test_config(view_radius: i32) -> ServerConfig {
    ServerConfig {
        view_radius,
        read_timeout: Duration::from_secs(5),
        idle_timeout_ticks: 1000,
        ..ServerConfig::default()
    }
}

fn runtime(world: Arc<dyn WorldSource>, view_radius: i32) -> ServerRuntime {
    ServerRuntime::bind(
        "127.0.0.1:0",
        test_config(view_radius),
        world,
        beta_server::DEFAULT_MAX_EDITS,
    )
    .expect("bind")
}

/// Alternates one runtime tick and one client tick until `done` holds.
fn drive(
    runtime: &mut ServerRuntime,
    clients: &mut [&mut ClientConnection],
    deadline: Instant,
    mut done: impl FnMut(&[Vec<ClientEvent>]) -> bool,
) -> Vec<Vec<ClientEvent>> {
    let mut collected: Vec<Vec<ClientEvent>> = clients.iter().map(|_| Vec::new()).collect();
    while !done(&collected) {
        assert!(
            Instant::now() < deadline,
            "deadline while driving the server"
        );
        runtime.tick().expect("server tick");
        for (index, client) in clients.iter_mut().enumerate() {
            match client.tick() {
                Ok(events) => collected[index].extend(events),
                Err(error) => panic!("client {index}: {error}"),
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    collected
}

fn packets(events: &[ClientEvent]) -> Vec<&Packet> {
    events
        .iter()
        .filter_map(|event| match event {
            ClientEvent::Packet(packet) => Some(packet),
            _ => None,
        })
        .collect()
}

/// The join sequence is complete once the final `ev` pose arrived.
fn joined(events: &[ClientEvent]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            ClientEvent::Packet(Packet::PlayerPositionAndRotation { .. })
        )
    })
}

#[test]
fn generated_world_join_sends_se_before_ef_and_matches_worldgen() {
    const SEED: i64 = 0x0123_4567_89AB_CDEF;
    let mut runtime = runtime(Arc::new(GeneratedWorldSource::new(SEED, 1)), 1);
    let address = runtime.local_addr().expect("address");
    let mut client = ClientConnection::connect(address, "Steve").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(120);
    let events = drive(&mut runtime, &mut [&mut client], deadline, |all| {
        joined(&all[0])
    });

    let join = packets(&events[0]);
    let ids: Vec<u8> = join.iter().map(|packet| packet.id()).collect();
    assert_eq!(ids.first(), Some(&0x06), "join starts with rc");
    assert_eq!(ids.last(), Some(&0x0D), "join ends with ev");

    let mut pending_se: Option<(i32, i32)> = None;
    let mut chunks = 0;
    for packet in &join {
        match packet {
            Packet::SetChunkVisibility {
                chunk_x,
                chunk_z,
                visible,
            } => {
                assert!(*visible);
                assert!(pending_se.is_none(), "se without a preceding ef");
                pending_se = Some((*chunk_x, *chunk_z));
            }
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
                let (chunk_x, chunk_z) = pending_se.take().expect("ef without se");
                assert_eq!((*x, *y, *z), (chunk_x * 16, 0, chunk_z * 16));
                assert_eq!((*size_x, *size_y, *size_z), (16, 128, 16));

                let mut column = ChunkColumn::new();
                column
                    .apply_payload((0, 0, 0), (16, 128, 16), compressed_data)
                    .expect("native payload");
                let generated =
                    generate_chunk(SEED, chunk_x, chunk_z, WorldType::Normal).expect("worldgen");
                let expected = ChunkColumn::from_native_arrays(
                    generated.blocks.to_vec(),
                    generated.metadata.to_vec(),
                    vec![0; CHUNK_NIBBLES],
                    vec![0xFF; CHUNK_NIBBLES],
                )
                .expect("expected column");
                assert_eq!(column, expected, "column ({chunk_x},{chunk_z})");
                for section_y in 0..8 {
                    assert_eq!(
                        column.section(section_y),
                        expected.section(section_y),
                        "section {section_y} of ({chunk_x},{chunk_z})"
                    );
                }
                chunks += 1;
            }
            _ => {}
        }
    }
    assert!(pending_se.is_none(), "se without ef");
    assert_eq!(chunks, 9, "radius 1 serves 3x3 chunks");
}

#[test]
fn chat_reaches_the_second_client() {
    let mut runtime = runtime(Arc::new(GeneratedWorldSource::new(0, 0)), 0);
    let address = runtime.local_addr().expect("address");
    let mut first = ClientConnection::connect(address, "Alice").expect("connect first");
    let mut second = ClientConnection::connect(address, "Bob").expect("connect second");
    let deadline = Instant::now() + Duration::from_secs(120);
    drive(
        &mut runtime,
        &mut [&mut first, &mut second],
        deadline,
        |all| joined(&all[0]) && joined(&all[1]),
    );

    first
        .send(&Packet::Chat {
            message: JavaString::from("hello"),
        })
        .expect("send chat");
    let deadline = Instant::now() + Duration::from_secs(30);
    let events = drive(
        &mut runtime,
        &mut [&mut first, &mut second],
        deadline,
        |all| {
            all[1]
                .iter()
                .any(|event| matches!(event, ClientEvent::Packet(Packet::Chat { .. })))
        },
    );
    let received: Vec<&JavaString> = events[1]
        .iter()
        .filter_map(|event| match event {
            ClientEvent::Packet(Packet::Chat { message }) => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(received, vec![&JavaString::from("hello")]);
    assert!(
        !events[0]
            .iter()
            .any(|event| matches!(event, ClientEvent::Packet(Packet::Chat { .. }))),
        "the sender does not receive its own chat back"
    );
}

#[test]
fn mine_block_broadcasts_set_block_and_the_overlay_reaches_later_joins() {
    const SEED: i64 = 7;
    let mut runtime = runtime(Arc::new(GeneratedWorldSource::new(SEED, 0)), 0);
    let address = runtime.local_addr().expect("address");
    let mut first = ClientConnection::connect(address, "Alice").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(120);
    drive(&mut runtime, &mut [&mut first], deadline, |all| {
        joined(&all[0])
    });

    let generated = generate_chunk(SEED, 0, 0, WorldType::Normal).expect("worldgen");
    let base = ChunkColumn::from_native_arrays(
        generated.blocks.to_vec(),
        generated.metadata.to_vec(),
        vec![0; CHUNK_NIBBLES],
        vec![0xFF; CHUNK_NIBBLES],
    )
    .expect("base column");
    let (edit_x, edit_z) = (3_u8, 5_u8);
    let edit_y = (0..128_u8)
        .rev()
        .find(|y| base.block(edit_x, *y, edit_z).unwrap() != 0)
        .expect("a solid block exists");

    first
        .send(&Packet::MineBlock {
            status: 2,
            x: i32::from(edit_x),
            y: i32::from(edit_y),
            z: i32::from(edit_z),
            face: 1,
        })
        .expect("send dig");
    let deadline = Instant::now() + Duration::from_secs(30);
    let events = drive(&mut runtime, &mut [&mut first], deadline, |all| {
        all[0]
            .iter()
            .any(|event| matches!(event, ClientEvent::Packet(Packet::SetBlock { .. })))
    });
    let set_block = events[0].iter().find_map(|event| match event {
        ClientEvent::Packet(Packet::SetBlock {
            x,
            y,
            z,
            block_id,
            metadata,
        }) => Some((*x, *y, *z, *block_id, *metadata)),
        _ => None,
    });
    assert_eq!(
        set_block,
        Some((
            i32::from(edit_x),
            i32::from(edit_y),
            i32::from(edit_z),
            0,
            0
        ))
    );
    assert_eq!(
        runtime
            .overlay()
            .get(i32::from(edit_x), i32::from(edit_y), i32::from(edit_z)),
        Some((0, 0))
    );

    // A later join receives the edited column.
    let mut second = ClientConnection::connect(address, "Bob").expect("connect second");
    let deadline = Instant::now() + Duration::from_secs(120);
    let events = drive(&mut runtime, &mut [&mut second], deadline, |all| {
        joined(&all[0])
    });
    let payload = packets(&events[0])
        .into_iter()
        .find_map(|packet| match packet {
            Packet::Chunk {
                compressed_data, ..
            } => Some(compressed_data.clone()),
            _ => None,
        })
        .expect("ef for the second join");
    let mut served = ChunkColumn::new();
    served
        .apply_payload((0, 0, 0), (16, 128, 16), &payload)
        .expect("native payload");
    let mut expected = base;
    expected
        .set_block(edit_x, edit_y, edit_z, 0)
        .expect("in bounds");
    expected
        .set_metadata(edit_x, edit_y, edit_z, 0)
        .expect("in bounds");
    assert_eq!(served, expected);
}

#[test]
fn edit_overlay_limit_is_enforced_end_to_end() {
    let mut runtime = ServerRuntime::bind(
        "127.0.0.1:0",
        test_config(0),
        Arc::new(GeneratedWorldSource::new(0, 0)),
        2,
    )
    .expect("bind");
    let address = runtime.local_addr().expect("address");
    let mut client = ClientConnection::connect(address, "Steve").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(120);
    drive(&mut runtime, &mut [&mut client], deadline, |all| {
        joined(&all[0])
    });

    for x in 0..3 {
        client
            .send(&Packet::MineBlock {
                status: 2,
                x,
                y: 64,
                z: 0,
                face: 0,
            })
            .expect("send dig");
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut set_blocks = 0;
    let mut rejected = 0;
    let mut quiet_ticks = 0;
    while rejected == 0 || quiet_ticks < 5 {
        assert!(Instant::now() < deadline, "edit limit deadline");
        for event in runtime.tick().expect("server tick") {
            if let RuntimeEvent::EditRejected { error, .. } = event {
                assert_eq!(error, EditError::LimitReached { max: 2 });
                rejected += 1;
            }
        }
        let mut received = false;
        for event in client.tick().expect("client tick") {
            if matches!(event, ClientEvent::Packet(Packet::SetBlock { .. })) {
                set_blocks += 1;
                received = true;
            }
        }
        if rejected > 0 && !received {
            quiet_ticks += 1;
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(rejected, 1);
    assert_eq!(set_blocks, 2, "only the two accepted edits are broadcast");
    assert_eq!(runtime.overlay().len(), 2);
    assert_eq!(
        runtime.overlay().set(9, 64, 9, 0, 0),
        Err(EditError::LimitReached { max: 2 })
    );
}

// ---------------------------------------------------------------------------
// Synthetic save (no original world is read or written)
// ---------------------------------------------------------------------------

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let unique = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "beta-server-join-flow-{label}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pattern(x: u8, y: u8, z: u8) -> (u8, u8, u8, u8) {
    (
        (u16::from(x) * 17 + u16::from(y) * 5 + u16::from(z) * 11) as u8,
        ((u16::from(x) + u16::from(y) * 3 + u16::from(z) * 7) & 15) as u8,
        ((u16::from(x) * 3 + u16::from(y) + u16::from(z) * 5) & 15) as u8,
        ((u16::from(x) * 7 + u16::from(y) * 13 + u16::from(z)) & 15) as u8,
    )
}

fn pattern_arrays() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut blocks = vec![0_u8; beta_core::chunk::BLOCKS_LEN];
    let mut data = vec![0_u8; beta_core::chunk::NIBBLES_LEN];
    let mut block_light = vec![0_u8; beta_core::chunk::NIBBLES_LEN];
    let mut sky_light = vec![0_u8; beta_core::chunk::NIBBLES_LEN];
    for x in 0..16_u8 {
        for y in 0..128_u8 {
            for z in 0..16_u8 {
                let index = beta_core::chunk::block_index(x, y, z).expect("in bounds");
                let (block, metadata, block_light_value, sky_light_value) = pattern(x, y, z);
                blocks[index] = block;
                for (array, value) in [
                    (&mut data, metadata),
                    (&mut block_light, block_light_value),
                    (&mut sky_light, sky_light_value),
                ] {
                    let byte = index >> 1;
                    if index & 1 == 0 {
                        array[byte] = (array[byte] & 0xF0) | value;
                    } else {
                        array[byte] = (array[byte] & 0x0F) | (value << 4);
                    }
                }
            }
        }
    }
    (blocks, data, block_light, sky_light)
}

fn synthetic_chunk_nbt(chunk_x: i32, chunk_z: i32) -> Vec<u8> {
    let (blocks, data, block_light, sky_light) = pattern_arrays();
    let byte_array = |bytes: &[u8]| Tag::ByteArray(bytes.iter().map(|byte| *byte as i8).collect());
    let level = Tag::Compound(vec![
        ("xPos".into(), Tag::Int(chunk_x)),
        ("zPos".into(), Tag::Int(chunk_z)),
        ("Blocks".into(), byte_array(&blocks)),
        ("Data".into(), byte_array(&data)),
        ("BlockLight".into(), byte_array(&block_light)),
        ("SkyLight".into(), byte_array(&sky_light)),
        ("HeightMap".into(), Tag::ByteArray(vec![64; 256])),
    ]);
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![("Level".into(), level)]),
    };
    nbt::write_named(&root, nbt::Limits::default()).expect("chunk NBT")
}

/// Writes one synthetic region file and returns the column it should serve.
fn write_synthetic_region(directory: &Path, chunk_x: i32, chunk_z: i32) -> ChunkColumn {
    let nbt = synthetic_chunk_nbt(chunk_x, chunk_z);
    let empty = vec![0_u8; REGION_SECTOR_BYTES * 2];
    let written = replace_native(
        &empty,
        local_coord(chunk_x),
        local_coord(chunk_z),
        &nbt,
        0,
        RegionLimits::default(),
    )
    .expect("region write");
    std::fs::create_dir_all(directory.join("region")).expect("region dir");
    std::fs::write(
        directory.join("region").join(format!(
            "r.{}.{}.mcr",
            region_coord(chunk_x),
            region_coord(chunk_z)
        )),
        written.bytes,
    )
    .expect("region file");
    let (blocks, data, block_light, sky_light) = pattern_arrays();
    ChunkColumn::from_native_arrays(blocks, data, block_light, sky_light).expect("expected column")
}

#[test]
fn save_backed_join_serves_a_synthetic_region() {
    let directory = TempDir::new("save");
    let expected = write_synthetic_region(directory.path(), 0, 0);
    let source: Arc<dyn WorldSource> = Arc::new(SaveWorldSource::new(directory.path(), 0));
    let mut runtime = runtime(source, 0);
    let address: SocketAddr = runtime.local_addr().expect("address");
    let mut client = ClientConnection::connect(address, "Steve").expect("connect");
    let deadline = Instant::now() + Duration::from_secs(120);
    let events = drive(&mut runtime, &mut [&mut client], deadline, |all| {
        joined(&all[0])
    });

    let join = packets(&events[0]);
    assert_eq!(
        join.iter().filter(|packet| packet.id() == 0x32).count(),
        1,
        "one saved chunk in radius 0"
    );
    let payload = join
        .into_iter()
        .find_map(|packet| match packet {
            Packet::Chunk {
                compressed_data, ..
            } => Some(compressed_data.clone()),
            _ => None,
        })
        .expect("ef");
    let mut served = ChunkColumn::new();
    served
        .apply_payload((0, 0, 0), (16, 128, 16), &payload)
        .expect("native payload");
    assert_eq!(served, expected);
}
