//! Load the native-written post-edit replay world through the production Rust
//! selected-world loader and report the state at the recorded edit cells.
//!
//! This verifies that a world written by the pinned original client's own
//! serializers is consumable by the Rust viewer path and carries the expected
//! post-edit blocks and light. No screenshot, GPU frame or user save is used.
//!
//! `--surface X Z` additionally prints, for one column, the highest non-air
//! block (`top`), its id and the eye height `top + 1.62` used by the paired-pose
//! experiment. It is a diagnostic read of the same loaded scene only.

use beta_viewer::loader::{PreviewSourcePin, load_scene_for_selected_world_with_edit_data};
use std::{fs, path::Path, process::ExitCode};

fn usage() -> ExitCode {
    eprintln!("usage: light_replay_world_probe WORLD_DIR TERRAIN_PNG [--surface X Z]...");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut positional = Vec::new();
    let mut surfaces = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--surface" {
            let parsed = args
                .next()
                .and_then(|value| value.parse::<i32>().ok())
                .zip(args.next().and_then(|value| value.parse::<i32>().ok()));
            match parsed {
                Some(cell) => surfaces.push(cell),
                None => return usage(),
            }
        } else if arg.starts_with("--") {
            return usage();
        } else {
            positional.push(arg);
        }
    }
    if positional.len() != 2 {
        return usage();
    }
    let input = Path::new(&positional[0]);
    let terrain = Path::new(&positional[1]);
    let manifest = match fs::read_to_string(input.join(".preview-source-hashes.tsv")) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("light_replay_world_probe: {error}");
            return ExitCode::from(2);
        }
    };
    let mut pins = Vec::new();
    for line in manifest.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 3 {
            eprintln!("light_replay_world_probe: malformed preview pin: {line}");
            return ExitCode::from(2);
        }
        let size = match fields[1].parse() {
            Ok(value) => value,
            Err(_) => {
                eprintln!("light_replay_world_probe: invalid pin size");
                return ExitCode::from(2);
            }
        };
        pins.push(PreviewSourcePin {
            name: fields[0].to_owned(),
            size,
            sha256: fields[2].to_owned(),
        });
    }
    match load_scene_for_selected_world_with_edit_data(input, terrain, &pins) {
        Ok((scene, metadata, chunks, mappings)) => {
            println!(
                "scene: chunks={} mappings={} spawn={:?}",
                chunks.len(),
                mappings.len(),
                metadata.spawn
            );
            for (x, y, z) in [
                (-9, 66, -3),
                (-4, 67, 4),
                (0, 68, 0),
                (0, 69, 0),
                (0, 70, 0),
            ] {
                match scene.block_at(x, y, z) {
                    Ok(block) => println!(
                        "cell ({x},{y},{z}): id={} meta={} block={} sky={}",
                        block.id, block.metadata, block.block_light, block.sky_light
                    ),
                    Err(error) => {
                        eprintln!("light_replay_world_probe: cell ({x},{y},{z}): {error}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            for (x, z) in surfaces {
                let mut top: Option<(i32, u8)> = None;
                for y in (0..128).rev() {
                    match scene.block_at(x, y, z) {
                        Ok(block) if block.id != 0 => {
                            top = Some((y, block.id));
                            break;
                        }
                        Ok(_) => {}
                        Err(error) => {
                            eprintln!("light_replay_world_probe: surface ({x},{z}): {error}");
                            return ExitCode::FAILURE;
                        }
                    }
                }
                let (top_y, id) = top.unwrap_or((-1, 0));
                println!(
                    "surface ({x},{z}): top={top_y} id={id} eye_y={:.2}",
                    f64::from(top_y) + 1.62
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("light_replay_world_probe: {error}");
            ExitCode::FAILURE
        }
    }
}
