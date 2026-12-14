//! Minimal client probe for the NET-001-A02 connection loop.
//!
//! Usage: `client_probe <host:port> [username] [max-ticks]`
//!
//! Connects, performs the native `mp`/`nz` handshake, ticks the connection at
//! 20 TPS (50 ms) and prints one line per event. Exits when the connection
//! closes or the tick budget (default 200, `0` = unlimited) is exhausted.

use std::env;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use beta_protocol::connection::{ClientConnection, ClientEvent, ConnectionState};

const TICK: Duration = Duration::from_millis(50);

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(address) = args.next() else {
        eprintln!("usage: client_probe <host:port> [username] [max-ticks]");
        return ExitCode::from(2);
    };
    let username = args.next().unwrap_or_else(|| "Player".to_owned());
    let max_ticks: u32 = match args.next() {
        Some(text) => match text.parse() {
            Ok(value) => value,
            Err(error) => {
                eprintln!("invalid max-ticks {text:?}: {error}");
                return ExitCode::from(2);
            }
        },
        None => 200,
    };

    let mut client = match ClientConnection::connect(address.as_str(), username.as_str()) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("connect failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("connected to {address} as {username}");

    let mut ticks = 0_u32;
    loop {
        match client.tick() {
            Ok(events) => {
                for event in events {
                    match event {
                        ClientEvent::LoggedIn(info) => println!(
                            "logged in: entity={} seed={} dimension={} username={:?}",
                            info.entity_id, info.seed, info.dimension, info.username
                        ),
                        other => println!("{other:?}"),
                    }
                }
            }
            Err(error) => {
                eprintln!("connection error: {error}");
                return ExitCode::FAILURE;
            }
        }
        if client.state() == ConnectionState::Closed {
            println!("connection closed");
            return ExitCode::SUCCESS;
        }
        ticks = ticks.saturating_add(1);
        if max_ticks != 0 && ticks >= max_ticks {
            println!("tick budget reached");
            return ExitCode::SUCCESS;
        }
        thread::sleep(TICK);
    }
}
