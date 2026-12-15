use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use beta_core::world::{WorldLimits, WorldMetadata, load_level_gzip};
use beta_view::{BlockMapping, Scene, SceneChunk};

use super::{
    LoadedSceneInputs, ParsedScene, PreviewSourcePin, ProbeError, REGION_MARKER, WORLD_MARKER,
    read_regular,
    scene::{load_scene, validate_terrain},
    sha256_hex,
};

/// Validate a disposable snapshot produced by the local world chooser. Unlike
/// the historical preview protocol above, this accepts a dynamic set of region
/// files; strict parity tools remain pinned to `FILES`.
pub(super) fn validate_selected_world_copy(
    dir: &Path,
    pins: &[PreviewSourcePin],
) -> Result<BTreeMap<String, Vec<u8>>, ProbeError> {
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(ProbeError::InvalidInput(
            "selected-world snapshot must be a real directory".into(),
        ));
    }
    let mut by_name = BTreeMap::new();
    for pin in pins {
        let valid_name = pin.name == "level.dat" || valid_region_filename(&pin.name);
        let valid_hash = pin.sha256.len() == 64
            && pin
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
        if !valid_name
            || pin.size == 0
            || pin.size
                > if pin.name == "level.dat" {
                    16 * 1024 * 1024
                } else {
                    64 * 1024 * 1024
                }
            || !valid_hash
            || by_name.insert(pin.name.as_str(), pin).is_some()
        {
            return Err(ProbeError::InvalidInput(
                "selected-world source pin set is invalid".into(),
            ));
        }
    }
    if !by_name.contains_key("level.dat") || by_name.len() < 2 {
        return Err(ProbeError::InvalidInput(
            "selected-world snapshot requires level.dat and region files".into(),
        ));
    }
    let marker_world = read_regular(&dir.join(".world-input-copy"), "world marker")?;
    let marker_region = read_regular(&dir.join(".region-input-copy"), "region marker")?;
    let marker_sources = read_regular(
        &dir.join(".preview-source-hashes.tsv"),
        "preview source pins",
    )?;
    if marker_world != WORLD_MARKER.as_bytes() || marker_region != REGION_MARKER.as_bytes() {
        return Err(ProbeError::InvalidInput(
            "selected-world marker content mismatch".into(),
        ));
    }
    let manifest = pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    if marker_sources != manifest.as_bytes() {
        return Err(ProbeError::InvalidInput(
            "selected-world source manifest differs from requested pins".into(),
        ));
    }
    let mut allowed: BTreeSet<String> = [
        ".world-input-copy".to_owned(),
        ".region-input-copy".to_owned(),
        ".preview-source-hashes.tsv".to_owned(),
    ]
    .into_iter()
    .collect();
    let mut files = BTreeMap::new();
    for (name, pin) in by_name {
        allowed.insert(name.to_owned());
        let data = read_regular(&dir.join(name), name)?;
        if data.len() != pin.size || sha256_hex(&data) != pin.sha256 {
            return Err(ProbeError::InvalidInput(format!(
                "selected-world snapshot {name} size/hash mismatch"
            )));
        }
        files.insert(name.to_owned(), data);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| ProbeError::InvalidInput("non-UTF8 selected-world path".into()))?;
        let ty = entry.file_type()?;
        if !allowed.contains(&name) || ty.is_symlink() || !ty.is_file() {
            return Err(ProbeError::InvalidInput(format!(
                "unsafe or unexpected selected-world entry {name}"
            )));
        }
    }
    Ok(files)
}

pub(super) fn valid_region_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".mcr") else {
        return false;
    };
    let mut parts = stem.split('.');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("r"), Some(x), Some(z), None, None)
            if x.parse::<i32>().is_ok() && z.parse::<i32>().is_ok()
    )
}

pub(super) fn parse_spawn_window(spawn: [i32; 3]) -> Result<ParsedScene, ProbeError> {
    let cx = spawn[0].div_euclid(16);
    let cz = spawn[2].div_euclid(16);
    let min_x = cx.checked_sub(2).ok_or_else(|| {
        ProbeError::InvalidInput("spawn chunk window exceeds coordinate range".into())
    })?;
    let min_z = cz.checked_sub(2).ok_or_else(|| {
        ProbeError::InvalidInput("spawn chunk window exceeds coordinate range".into())
    })?;
    min_x.checked_add(4).ok_or_else(|| {
        ProbeError::InvalidInput("spawn chunk window exceeds coordinate range".into())
    })?;
    min_z.checked_add(4).ok_or_else(|| {
        ProbeError::InvalidInput("spawn chunk window exceeds coordinate range".into())
    })?;
    let chunks = (-2..=2)
        .flat_map(|dz| (-2..=2).map(move |dx| (cx + dx, cz + dz)))
        .collect();
    Ok(ParsedScene {
        chunks,
        min_x,
        min_z,
    })
}

fn load_scene_from_selected_files(
    files: BTreeMap<String, Vec<u8>>,
    terrain: &Path,
) -> Result<LoadedSceneInputs, ProbeError> {
    validate_terrain(terrain)?;
    let metadata = load_level_gzip(&files["level.dat"], WorldLimits::default())
        .map_err(|e| ProbeError::Core(e.to_string()))?;
    let parsed = parse_spawn_window(metadata.spawn)?;
    let (scene, metadata, scene_data, mappings) = load_scene(&files, &parsed, metadata)?;
    Ok((scene, metadata, scene_data, parsed, mappings))
}

/// Load a hash-pinned selected-world snapshot without consulting the historical
/// fixed-scene TSV. The returned scene always contains the spawn-centered 5x5.
pub fn load_scene_for_selected_world_with_edit_data(
    input: &Path,
    terrain: &Path,
    pins: &[PreviewSourcePin],
) -> Result<(Scene, WorldMetadata, Vec<SceneChunk>, Vec<BlockMapping>), ProbeError> {
    let files = validate_selected_world_copy(input, pins)?;
    let (scene, metadata, chunks, _, mappings) = load_scene_from_selected_files(files, terrain)?;
    Ok((scene, metadata, chunks, mappings))
}
