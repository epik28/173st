//! Load the native-written post-edit replay world through the production Rust
//! selected-world loader and report the state at the recorded edit cells.
//!
//! This verifies that a world written by the pinned original client's own
//! serializers is consumable by the Rust viewer path and carries the expected
//! post-edit blocks and light. No screenshot, GPU frame or user save is used.

use beta_viewer::loader::{PreviewSourcePin, load_scene_for_selected_world_with_edit_data};
use std::{fs, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: light_replay_world_probe WORLD_DIR TERRAIN_PNG");
        return ExitCode::from(2);
    }
    let input = Path::new(&args[0]);
    let terrain = Path::new(&args[1]);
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
            let cells = [
                (-9, 66, -3),
                (-4, 67, 4),
                (0, 68, 0),
                (0, 69, 0),
                (0, 70, 0),
            ];
            for (x, y, z) in cells {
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
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("light_replay_world_probe: {error}");
            ExitCode::FAILURE
        }
    }
}
