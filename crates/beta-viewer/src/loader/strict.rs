use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use beta_view::MeshLimits;

use super::{
    FILES, ProbeError, REGION_MARKER, WORLD_MARKER, read_regular,
    registry::{mapping_for_state, observed_rows, visibility},
    scene::load_scene_from_files,
    sha256_hex,
};

pub(super) fn validate_copy(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, ProbeError> {
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(ProbeError::InvalidInput(
            "input copy must be a real directory".into(),
        ));
    }
    let marker_world = read_regular(&dir.join(".world-input-copy"), "world marker")?;
    let marker_region = read_regular(&dir.join(".region-input-copy"), "region marker")?;
    if marker_world != WORLD_MARKER.as_bytes() || marker_region != REGION_MARKER.as_bytes() {
        return Err(ProbeError::InvalidInput(
            "input marker content mismatch".into(),
        ));
    }
    let mut allowed: BTreeSet<String> = [".world-input-copy", ".region-input-copy"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut files = BTreeMap::new();
    for (name, size, hash) in FILES {
        allowed.insert(name.into());
        let path = dir.join(name);
        let bytes = read_regular(&path, name)?;
        if bytes.len() != size || sha256_hex(&bytes) != hash {
            return Err(ProbeError::InvalidInput(format!(
                "copied {name} size/hash mismatch"
            )));
        }
        files.insert(name.to_owned(), bytes);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| ProbeError::InvalidInput("non-UTF8 path in input copy".into()))?;
        if !allowed.contains(&name) {
            return Err(ProbeError::InvalidInput(format!(
                "unexpected input-copy entry {name}"
            )));
        }
        let ty = entry.file_type()?;
        if ty.is_symlink()
            || (!ty.is_file() && name != ".world-input-copy" && name != ".region-input-copy")
        {
            return Err(ProbeError::InvalidInput(format!(
                "unsafe input-copy entry {name}"
            )));
        }
    }
    Ok(files)
}

fn probe(input: &Path, terrain: &Path, scene_file: &Path) -> Result<String, ProbeError> {
    let files = validate_copy(input)?;
    probe_with_files(files, terrain, scene_file)
}

pub(super) fn probe_with_files(
    files: BTreeMap<String, Vec<u8>>,
    terrain: &Path,
    scene_file: &Path,
) -> Result<String, ProbeError> {
    let (scene, metadata, scene_data, parsed, _) =
        load_scene_from_files(files, terrain, scene_file)?;
    let (states, neighbors) = observed_rows(&scene_data, parsed.min_x, parsed.min_z)?;
    // CPU mesh construction validates that the same loaded scene can feed the renderer.
    let mesh = scene
        .mesh(MeshLimits::default())
        .map_err(|e| ProbeError::Core(e.to_string()))?;
    let mut output = format!(
        "#VIEW_NATIVE\t1\t{}\t{}\t{}\t{}\t{}\n#states\n",
        metadata.spawn[0], metadata.spawn[1], metadata.spawn[2], parsed.min_x, parsed.min_z
    );
    for state in states {
        let mapping = mapping_for_state(state)
            .ok_or_else(|| ProbeError::UnsupportedCase(format!("state {state:?}")))?;
        output.push_str(&format!(
            "state\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            state.id,
            state.meta,
            state.above,
            mapping.render_type,
            u8::from(mapping.opaque),
            u8::from(mapping.full_cube),
            mapping
                .alpha_opaque_faces
                .iter()
                .map(|v| if *v { '1' } else { '0' })
                .collect::<String>(),
            mapping
                .tiles
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(","),
            u8::from(mapping.supported)
        ));
    }
    output.push_str("#neighbors\n");
    for row in neighbors {
        output.push_str(&format!(
            "neighbor\t{}\t{}\t{}\t{}\t{}\t{}\n",
            row.id,
            row.meta,
            row.face,
            row.other,
            row.other_meta,
            visibility(row)?
        ));
    }
    // Keep an explicit no-op use so clippy does not encourage bypassing Scene::mesh.
    let _mesh_counts = (mesh.visible_faces, mesh.unsupported_blocks);
    Ok(output)
}

pub fn run_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<String, ProbeError> {
    let args: Vec<_> = args.into_iter().collect();
    if args.len() != 3 {
        return Err(ProbeError::InvalidArguments);
    }
    let input = PathBuf::from(&args[0]);
    let terrain = PathBuf::from(&args[1]);
    let scene = PathBuf::from(&args[2]);
    probe(&input, &terrain, &scene)
}
