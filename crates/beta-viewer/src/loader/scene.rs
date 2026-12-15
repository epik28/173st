use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use beta_core::{
    nbt::Limits,
    region::{RegionFile, RegionLimits, local_coord, region_coord},
    world::{WorldLimits, WorldMetadata, load_chunk_nbt, load_level_gzip},
};
use beta_view::{BlockMapping, Scene, SceneBounds, SceneChunk};

use super::{
    LoadedSceneInputs, ParsedScene, ProbeError, read_regular, registry::mapping_registry,
    sha256_hex, strict::validate_copy,
};

pub const TERRAIN_SHA256: &str = "9e32336c83732193a20d0f942ae8aa1186ae01231245b5e83659ce6e9d3511cf";

pub(super) fn validate_terrain(path: &Path) -> Result<(), ProbeError> {
    let bytes = read_regular(path, "terrain atlas")?;
    if sha256_hex(&bytes) != TERRAIN_SHA256 {
        return Err(ProbeError::InvalidInput(
            "terrain.png SHA-256 mismatch".into(),
        ));
    }
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| ProbeError::Image(e.to_string()))?;
    if image.width() != 256 || image.height() != 256 {
        return Err(ProbeError::Image(
            "expected 256x256 original terrain atlas".into(),
        ));
    }
    Ok(())
}

pub(super) fn parse_scene(path: &Path, spawn: [i32; 3]) -> Result<ParsedScene, ProbeError> {
    let raw = read_regular(path, "scene TSV")?;
    if raw.len() > 4096 {
        return Err(ProbeError::InvalidInput("scene TSV exceeds 4 KiB".into()));
    }
    let text = std::str::from_utf8(&raw)
        .map_err(|_| ProbeError::InvalidInput("scene TSV is not UTF-8".into()))?;
    let mut chunks = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let x = fields
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or_else(|| {
                ProbeError::InvalidInput(format!("bad scene x at line {}", line_no + 1))
            })?;
        let z = fields
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or_else(|| {
                ProbeError::InvalidInput(format!("bad scene z at line {}", line_no + 1))
            })?;
        if fields.next().is_some() {
            return Err(ProbeError::InvalidInput(format!(
                "extra scene field at line {}",
                line_no + 1
            )));
        }
        chunks.push((x, z));
    }
    let unique: BTreeSet<_> = chunks.iter().copied().collect();
    if unique.len() != chunks.len() {
        return Err(ProbeError::InvalidInput(
            "scene contains duplicate chunk coordinates".into(),
        ));
    }
    chunks.sort_unstable_by_key(|&(x, z)| (z, x));
    if chunks.len() != 25 {
        return Err(ProbeError::InvalidInput(format!(
            "scene must contain exactly 25 distinct chunks, got {}",
            chunks.len()
        )));
    }
    let min_x = spawn[0] >> 4;
    let min_z = spawn[2] >> 4;
    let expected: BTreeSet<_> = (-2..=2)
        .flat_map(|dz| (-2..=2).map(move |dx| (min_x + dx, min_z + dz)))
        .collect();
    let actual: BTreeSet<_> = chunks.iter().copied().collect();
    if actual != expected {
        return Err(ProbeError::InvalidInput(
            "scene is not the fixed spawn-centered 5x5 chunk rectangle".into(),
        ));
    }
    Ok(ParsedScene {
        chunks,
        min_x: min_x - 2,
        min_z: min_z - 2,
    })
}

pub(super) fn load_scene(
    files: &BTreeMap<String, Vec<u8>>,
    coords: &ParsedScene,
    level: WorldMetadata,
) -> Result<(Scene, WorldMetadata, Vec<SceneChunk>, Vec<BlockMapping>), ProbeError> {
    let mut regions: BTreeMap<(i32, i32), RegionFile<'_>> = BTreeMap::new();
    // Keep borrowed bytes in `files`; region values only borrow that stable map.
    for (rx, rz) in required_region_coords(coords) {
        let name = format!("r.{rx}.{rz}.mcr");
        let bytes = files
            .get(&name)
            .ok_or_else(|| ProbeError::InvalidInput(format!("missing fixed region {name}")))?;
        let region = RegionFile::open(bytes, RegionLimits::default())
            .map_err(|e| ProbeError::Core(e.to_string()))?;
        regions.insert((rx, rz), region);
    }
    let mut chunks = Vec::with_capacity(25);
    for &(cx, cz) in &coords.chunks {
        let rcoord = (region_coord(cx), region_coord(cz));
        let region = regions.get(&rcoord).ok_or_else(|| {
            ProbeError::InvalidInput("scene references an unpinned region".into())
        })?;
        let record = region
            .read_local(local_coord(cx), local_coord(cz))
            .map_err(|e| ProbeError::Core(e.to_string()))?
            .ok_or_else(|| {
                ProbeError::InvalidInput(format!("scene chunk ({cx},{cz}) is absent"))
            })?;
        let loaded = load_chunk_nbt(record.nbt, (cx, cz), Limits::default())
            .map_err(|e| ProbeError::Core(e.to_string()))?;
        chunks.push(SceneChunk {
            x: cx,
            z: cz,
            data: loaded.data,
        });
    }
    // Registry is native-confirmed and deliberately limited to observed full-cube and
    // known unsupported states in this fixed scene. Other IDs are omitted by scope.
    let mappings = mapping_registry();
    let bounds = SceneBounds::new(coords.min_x, coords.min_z, 5, 5)
        .map_err(|e| ProbeError::Core(e.to_string()))?;
    let analysis_chunks = chunks.clone();
    let scene = Scene::new(bounds, chunks, mappings.clone())
        .map_err(|e| ProbeError::Core(e.to_string()))?;
    Ok((scene, level, analysis_chunks, mappings))
}

pub(super) fn required_region_coords(coords: &ParsedScene) -> BTreeSet<(i32, i32)> {
    coords
        .chunks
        .iter()
        .map(|&(x, z)| (region_coord(x), region_coord(z)))
        .collect()
}

fn load_scene_inputs(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
) -> Result<LoadedSceneInputs, ProbeError> {
    let files = validate_copy(input)?;
    load_scene_from_files(files, terrain, scene_file)
}

pub(super) fn load_scene_from_files(
    files: BTreeMap<String, Vec<u8>>,
    terrain: &Path,
    scene_file: &Path,
) -> Result<LoadedSceneInputs, ProbeError> {
    validate_terrain(terrain)?;
    let metadata = load_level_gzip(&files["level.dat"], WorldLimits::default())
        .map_err(|e| ProbeError::Core(e.to_string()))?;
    let parsed = parse_scene(scene_file, metadata.spawn)?;
    let (scene, metadata, scene_data, mappings) = load_scene(&files, &parsed, metadata)?;
    Ok((scene, metadata, scene_data, parsed, mappings))
}

/// Load and validate the fixed scene for a graphical viewer.
pub fn load_scene_for_viewer(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
) -> Result<(Scene, [i32; 3]), ProbeError> {
    let (scene, metadata, _, _, _) = load_scene_inputs(input, terrain, scene_file)?;
    Ok((scene, metadata.spawn))
}

/// Load the fixed viewer scene and return the saved level seed for native biome tint.
pub fn load_scene_for_viewer_with_seed(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
) -> Result<(Scene, [i32; 3], i64), ProbeError> {
    let (scene, metadata, _, _, _) = load_scene_inputs(input, terrain, scene_file)?;
    Ok((scene, metadata.spawn, metadata.seed))
}

/// Load the fixed viewer scene and return complete saved metadata for static lighting.
pub fn load_scene_for_viewer_with_metadata(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
) -> Result<(Scene, WorldMetadata), ProbeError> {
    let (scene, metadata, _, _, _) = load_scene_inputs(input, terrain, scene_file)?;
    light_dimension(metadata.dimension)?;
    Ok((scene, metadata))
}

/// Loads a read-only source snapshot and returns clones of the bounded chunks
/// and native mappings for a caller-owned disposable interaction sandbox.
pub fn load_scene_for_viewer_with_edit_data(
    input: &Path,
    terrain: &Path,
    scene_file: &Path,
) -> Result<(Scene, WorldMetadata, Vec<SceneChunk>, Vec<BlockMapping>), ProbeError> {
    let (scene, metadata, chunks, _, mappings) = load_scene_inputs(input, terrain, scene_file)?;
    Ok((scene, metadata, chunks, mappings))
}

pub(super) fn light_dimension(
    dimension: i32,
) -> Result<beta_core::light::LightDimension, ProbeError> {
    match dimension {
        0 => Ok(beta_core::light::LightDimension::Overworld),
        -1 => Ok(beta_core::light::LightDimension::Nether),
        other => Err(ProbeError::InvalidInput(format!(
            "viewer lighting does not support saved dimension {other}; supported dimensions are 0 and -1"
        ))),
    }
}
