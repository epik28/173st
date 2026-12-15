//! Runnable dedicated server for Minecraft Beta 1.7.3 (NET-002-A02).
//!
//! ```text
//! usage: beta-server [--bind ADDR] [--seed N] [--save DIR] [--view-radius N]
//! ```
//!
//! Without `--save` the world is generated deterministically from `--seed`
//! (`beta_core::worldgen`). With `--save` chunks come from the save's
//! `region/r.X.Z.mcr` files through `beta-core`; `level.dat` is only read (for
//! the seed and spawn) and the save is never written. The loop runs at
//! [`TICKS_PER_SECOND`] ticks per second until the process is terminated;
//! chat and block edits are broadcast in memory and are not persisted.

use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use beta_protocol::server::{
    ChunkColumn, DEFAULT_VIEW_RADIUS, MAX_VIEW_RADIUS, ServerConfig, WorldSource,
};
use beta_server::{
    DEFAULT_MAX_EDITS, GeneratedWorldSource, RuntimeEvent, SaveWorldSource, ServerRuntime,
    TICK_DURATION,
};

const DEFAULT_BIND: &str = "0.0.0.0:25565";

const USAGE: &str = "usage: beta-server [--bind ADDR] [--seed N] [--save DIR] [--view-radius N]";

struct Args {
    bind: String,
    seed: Option<i64>,
    save: Option<PathBuf>,
    view_radius: Option<i32>,
}

impl Args {
    fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            bind: DEFAULT_BIND.to_owned(),
            seed: None,
            save: None,
            view_radius: None,
        };
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--bind" => parsed.bind = next_value(&mut arguments, "--bind")?,
                "--seed" => {
                    let value = next_value(&mut arguments, "--seed")?;
                    parsed.seed =
                        Some(value.parse().map_err(|_| {
                            format!("--seed expects a 64-bit integer, got {value:?}")
                        })?);
                }
                "--save" => {
                    parsed.save = Some(PathBuf::from(next_value(&mut arguments, "--save")?))
                }
                "--view-radius" => {
                    let value = next_value(&mut arguments, "--view-radius")?;
                    let radius: i32 = value
                        .parse()
                        .map_err(|_| format!("--view-radius expects an integer, got {value:?}"))?;
                    if !(0..=MAX_VIEW_RADIUS).contains(&radius) {
                        return Err(format!(
                            "--view-radius must be 0..={MAX_VIEW_RADIUS}, got {radius}"
                        ));
                    }
                    parsed.view_radius = Some(radius);
                }
                other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
            }
        }
        Ok(parsed)
    }
}

fn next_value(arguments: &mut impl Iterator<Item = String>, name: &str) -> Result<String, String> {
    arguments
        .next()
        .ok_or_else(|| format!("{name} requires a value"))
}

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("beta-server: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: impl Iterator<Item = String>) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = arguments.collect();
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!("{USAGE}");
        return Ok(());
    }
    let args = Args::parse(arguments.into_iter())?;
    let view_radius = args.view_radius.unwrap_or(DEFAULT_VIEW_RADIUS);

    let world: Arc<dyn WorldSource>;
    let seed: i64;
    let spawn: [i32; 3];
    if let Some(directory) = &args.save {
        let source = SaveWorldSource::new(directory, view_radius);
        let level = source.level()?;
        seed = match (args.seed, &level) {
            (Some(seed), _) => seed,
            (None, Some(level)) => level.seed,
            (None, None) => 0,
        };
        spawn = match &level {
            Some(level) if chunk_in_view(level.spawn[0], level.spawn[2], view_radius) => {
                level.spawn
            }
            _ => match source.chunk(0, 0)? {
                Some(column) => [8, surface_y(&column, 8, 8), 8],
                None => [8, 64, 8],
            },
        };
        world = Arc::new(source);
    } else {
        seed = args.seed.unwrap_or(0);
        let source = GeneratedWorldSource::new(seed, view_radius);
        // The join loop serves chunks around chunk (0,0): spawn at the local
        // surface of that chunk so the player does not start inside terrain.
        spawn = match source.chunk(0, 0)? {
            Some(column) => [8, surface_y(&column, 8, 8), 8],
            None => [8, 64, 8],
        };
        world = Arc::new(source);
    }

    let config = ServerConfig {
        view_radius,
        seed,
        spawn_x: spawn[0],
        spawn_y: spawn[1],
        spawn_z: spawn[2],
        ..ServerConfig::default()
    };
    let mut runtime = ServerRuntime::bind(args.bind.as_str(), config, world, DEFAULT_MAX_EDITS)?;
    println!(
        "beta-server listening on {} (view radius {view_radius}, seed {seed}, spawn {spawn:?})",
        runtime.local_addr()?
    );

    // 20 TPS pacing: sleep to the next deadline; a late tick resynchronises
    // instead of replaying missed ticks (no catch-up spiral).
    let mut next_tick = Instant::now();
    loop {
        for event in runtime.tick()? {
            log_event(event);
        }
        next_tick += TICK_DURATION;
        let now = Instant::now();
        if next_tick > now {
            thread::sleep(next_tick - now);
        } else {
            next_tick = now;
        }
    }
}

fn chunk_in_view(block_x: i32, block_z: i32, view_radius: i32) -> bool {
    block_x.div_euclid(16).unsigned_abs() <= view_radius.unsigned_abs()
        && block_z.div_euclid(16).unsigned_abs() <= view_radius.unsigned_abs()
}

fn surface_y(column: &ChunkColumn, x: u8, z: u8) -> i32 {
    for y in (0..128_u8).rev() {
        if column.block(x, y, z).map(|id| id != 0).unwrap_or(false) {
            return i32::from(y) + 1;
        }
    }
    64
}

fn log_event(event: RuntimeEvent) {
    match event {
        RuntimeEvent::Accepted { peer } => println!("accepted {peer}"),
        RuntimeEvent::Closed { peer, error } => match error {
            Some(error) => println!("closed {peer}: {error}"),
            None => println!("closed {peer}"),
        },
        RuntimeEvent::ChatBroadcast {
            from,
            message,
            recipients,
        } => println!(
            "chat from {from} to {recipients}: {}",
            String::from_utf16_lossy(message.units())
        ),
        RuntimeEvent::BlockBroadcast {
            from,
            edit,
            recipients,
        } => println!(
            "block edit from {from} at ({}, {}, {}) -> {}:{} to {recipients}",
            edit.x, edit.y, edit.z, edit.block_id, edit.metadata
        ),
        RuntimeEvent::EditRejected { from, edit, error } => println!(
            "block edit from {from} at ({}, {}, {}) rejected: {error}",
            edit.x, edit.y, edit.z
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Args, String> {
        Args::parse(arguments.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn arguments_default_and_parse_all_four_options() {
        let defaults = parse(&[]).unwrap();
        assert_eq!(defaults.bind, DEFAULT_BIND);
        assert_eq!(defaults.seed, None);
        assert_eq!(defaults.save, None);
        assert_eq!(defaults.view_radius, None);

        let parsed = parse(&[
            "--bind",
            "127.0.0.1:1234",
            "--seed",
            "-42",
            "--save",
            "/tmp/world",
            "--view-radius",
            "4",
        ])
        .unwrap();
        assert_eq!(parsed.bind, "127.0.0.1:1234");
        assert_eq!(parsed.seed, Some(-42));
        assert_eq!(parsed.save, Some(PathBuf::from("/tmp/world")));
        assert_eq!(parsed.view_radius, Some(4));
    }

    #[test]
    fn arguments_reject_missing_invalid_and_unknown_values() {
        assert!(parse(&["--seed"]).is_err());
        assert!(parse(&["--seed", "abc"]).is_err());
        assert!(parse(&["--view-radius", "33"]).is_err());
        assert!(parse(&["--view-radius", "-1"]).is_err());
        assert!(parse(&["--nope"]).is_err());
    }

    #[test]
    fn chunk_in_view_uses_floor_division() {
        assert!(chunk_in_view(0, 0, 0));
        assert!(chunk_in_view(15, -16, 1));
        assert!(!chunk_in_view(16, 0, 0));
        assert!(!chunk_in_view(-17, 0, 1));
    }
}
