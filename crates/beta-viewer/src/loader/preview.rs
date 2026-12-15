use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use beta_core::world::WorldMetadata;
use beta_view::{BlockMapping, Scene, SceneChunk};

use super::{
    FILES, PreviewSourcePin, ProbeError, REGION_MARKER, WORLD_MARKER, read_regular,
    scene::load_scene_from_files, sha256_hex, strict::probe_with_files,
};

pub(super) fn validate_preview_copy(
    dir: &Path,
    pins: &[PreviewSourcePin],
) -> Result<BTreeMap<String, Vec<u8>>, ProbeError> {
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(ProbeError::InvalidInput(
            "preview input copy must be a real directory".into(),
        ));
    }
    let expected: BTreeMap<_, _> = FILES.iter().map(|(name, _, _)| (*name, ())).collect();
    if pins.len() != FILES.len()
        || pins.iter().any(|pin| {
            !expected.contains_key(pin.name.as_str())
                || pin.size == 0
                || pin.size
                    > if pin.name == "level.dat" {
                        16 * 1024 * 1024
                    } else {
                        64 * 1024 * 1024
                    }
                || pin.sha256.len() != 64
                || !pin
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        })
    {
        return Err(ProbeError::InvalidInput(
            "preview source pin set is invalid".into(),
        ));
    }
    let by_name: BTreeMap<_, _> = pins.iter().map(|pin| (pin.name.as_str(), pin)).collect();
    if by_name.len() != FILES.len() {
        return Err(ProbeError::InvalidInput(
            "preview source pins contain duplicates".into(),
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
            "preview copy marker content mismatch".into(),
        ));
    }
    let expected_manifest = pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    if marker_sources != expected_manifest.as_bytes() {
        return Err(ProbeError::InvalidInput(
            "preview source manifest differs from requested pins".into(),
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
    for name in expected.keys() {
        allowed.insert((*name).to_owned());
        let pin = by_name
            .get(name)
            .ok_or_else(|| ProbeError::InvalidInput(format!("missing preview pin for {name}")))?;
        let data = read_regular(&dir.join(name), name)?;
        if data.len() != pin.size || sha256_hex(&data) != pin.sha256 {
            return Err(ProbeError::InvalidInput(format!(
                "preview copy {name} size/hash mismatch"
            )));
        }
        files.insert((*name).to_owned(), data);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| ProbeError::InvalidInput("non-UTF8 preview path".into()))?;
        let ty = entry.file_type()?;
        if !allowed.contains(&name) || ty.is_symlink() || !ty.is_file() {
            return Err(ProbeError::InvalidInput(format!(
                "unsafe or unexpected preview input entry {name}"
            )));
        }
    }
    Ok(files)
}

/// Load a viewer-only local snapshot pinned by an ignored machine-local manifest.
/// This path is deliberately separate from `run_args`, whose historical source
/// hashes remain fixed for reproducible native parity tests.
pub fn load_scene_for_preview_with_edit_data(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
    pins: &[PreviewSourcePin],
) -> Result<(Scene, WorldMetadata, Vec<SceneChunk>, Vec<BlockMapping>), ProbeError> {
    let files = validate_preview_copy(input, pins)?;
    let (scene, metadata, chunks, _, mappings) = load_scene_from_files(files, terrain, scene_file)?;
    Ok((scene, metadata, chunks, mappings))
}

/// Compare a machine-local pinned preview copy against the native mapping registry.
/// This diagnostic path does not alter the historical strict `view_probe` inputs.
pub fn run_preview_args(
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> Result<String, ProbeError> {
    let args: Vec<_> = args.into_iter().collect();
    if args.len() != 3 {
        return Err(ProbeError::InvalidArguments);
    }
    let input = PathBuf::from(&args[0]);
    let terrain = PathBuf::from(&args[1]);
    let scene = PathBuf::from(&args[2]);
    let manifest = read_regular(&input.join(".preview-source-hashes.tsv"), "preview pins")?;
    let text = std::str::from_utf8(&manifest)
        .map_err(|_| ProbeError::InvalidInput("preview pins are not UTF-8".into()))?;
    let mut pins = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 3 {
            return Err(ProbeError::InvalidInput(format!(
                "malformed preview pin at line {}",
                line_no + 1
            )));
        }
        pins.push(PreviewSourcePin {
            name: fields[0].to_owned(),
            size: fields[1]
                .parse()
                .map_err(|_| ProbeError::InvalidInput("invalid preview pin size".into()))?,
            sha256: fields[2].to_owned(),
        });
    }
    let files = validate_preview_copy(&input, &pins)?;
    probe_with_files(files, &terrain, &scene)
}
