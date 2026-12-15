//! Read-only loader and strict protocol implementation for fixed scenes and
//! bounded spawn-centered previews.
//!
//! The probe trusts neither paths nor archive contents. It accepts only the marked,
//! hash-pinned five-file copy produced by the repository snapshot tool.

mod preview;
mod registry;
mod scene;
mod selected_world;
mod strict;

pub use preview::{load_scene_for_preview_with_edit_data, run_preview_args};
pub use scene::{
    TERRAIN_SHA256, load_scene_for_viewer, load_scene_for_viewer_with_edit_data,
    load_scene_for_viewer_with_metadata, load_scene_for_viewer_with_seed,
};
pub use selected_world::load_scene_for_selected_world_with_edit_data;
pub use strict::run_args;

use std::{error::Error, fmt, fs, path::Path};

use beta_core::world::WorldMetadata;
use beta_view::{BlockMapping, Scene, SceneChunk};
use sha2::{Digest, Sha256};

const WORLD_MARKER: &str = "WORLD-LOAD-001 copied inputs\n";
const REGION_MARKER: &str = "REGION-001 copied inputs\n";
const FILES: [(&str, usize, &str); 5] = [
    (
        "level.dat",
        411,
        "2711d16242afd13909575955d4a34502da01f6f666ee79341fe1c1ba96c8a960",
    ),
    (
        "r.-1.-1.mcr",
        761856,
        "b41220e2e389bf303984fa7211192debc7e1db3e49b89c168101a3ed748c435f",
    ),
    (
        "r.-1.0.mcr",
        843776,
        "e189d75077763fd00813f5929a14a9de85704b55ef8042afb8fd2fb2f5801004",
    ),
    (
        "r.0.-1.mcr",
        1019904,
        "59ce84edc6afcec1f962e0d88f519e359137c7245b688a58ab340414b12eb0ba",
    ),
    (
        "r.0.0.mcr",
        782336,
        "67f39f4c77538f178fa7acb155030908f84c079b70f27d44d85f4a20fe965b7a",
    ),
];

/// A local-only source pin supplied by the viewer's ignored post-play manifest.
/// Strict parity probes continue using the historical constants above.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSourcePin {
    pub name: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Debug)]
pub enum ProbeError {
    InvalidArguments,
    InvalidInput(String),
    Io(std::io::Error),
    Core(String),
    Image(String),
    UnsupportedCase(String),
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArguments => {
                write!(f, "usage: view_probe INPUT_COPY_DIR TERRAIN_PNG SCENE_TSV")
            }
            Self::InvalidInput(s) => write!(f, "invalid input: {s}"),
            Self::Io(e) => write!(f, "I/O: {e}"),
            Self::Core(s) => write!(f, "world load: {s}"),
            Self::Image(s) => write!(f, "terrain image: {s}"),
            Self::UnsupportedCase(s) => {
                write!(f, "scene contains an unregistered native case: {s}")
            }
        }
    }
}
impl Error for ProbeError {}
impl From<std::io::Error> for ProbeError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Debug)]
struct ParsedScene {
    chunks: Vec<(i32, i32)>,
    min_x: i32,
    min_z: i32,
}

type LoadedSceneInputs = (
    Scene,
    WorldMetadata,
    Vec<SceneChunk>,
    ParsedScene,
    Vec<BlockMapping>,
);

fn read_regular(path: &Path, label: &str) -> Result<Vec<u8>, ProbeError> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(ProbeError::InvalidInput(format!(
            "{label} is not a regular non-symlink file"
        )));
    }
    Ok(fs::read(path)?)
}

fn sha256_hex(input: &[u8]) -> String {
    format!("{:x}", Sha256::digest(input))
}

#[cfg(test)]
mod tests;
