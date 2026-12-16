use crate::{App, world_create};
use beta_core::items::Inventory;
use beta_viewer::loader;
use std::{collections::BTreeMap, fs};
/// Build the bounded player save state from live viewer state. The
/// controller position is the feet point; the saved `Pos` is the eye point
/// (`feet.y + (double) 1.62f`, exactly as native `sn.d` writes it).
pub(crate) fn viewer_player_save_state(
    feet: [f64; 3],
    health: i16,
    air: i32,
    fire: i32,
    inventory: &Inventory,
) -> beta_viewer::player_inventory_save::PlayerSaveState {
    let clamp = |value: i32| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    beta_viewer::player_inventory_save::PlayerSaveState {
        position: beta_viewer::player_inventory_save::saved_eye_position(feet),
        health,
        air: clamp(air),
        fire: clamp(fire),
        inventory: inventory.clone(),
    }
}
/// Re-hash the source world files (a Prism save or a viewer-created world)
/// against the pins taken when the snapshot was made. Read-only: any mismatch
/// aborts the save before a single byte is written anywhere.
pub(crate) fn verify_source_pins(
    source_world: &std::path::Path,
    pins: &[loader::PreviewSourcePin],
) -> Result<(), String> {
    use sha2::Digest as _;
    if pins.is_empty() {
        return Err("no source pins recorded for this world".to_owned());
    }
    for pin in pins {
        if pin.name.is_empty() || pin.name.contains('/') || pin.name.contains('\\') {
            return Err(format!("unsafe source pin name {:?}", pin.name));
        }
        let path = if pin.name == "level.dat" {
            source_world.join(&pin.name)
        } else {
            source_world.join("region").join(&pin.name)
        };
        let bytes =
            fs::read(&path).map_err(|error| format!("read source {}: {error}", path.display()))?;
        let digest = format!("{:x}", sha2::Sha256::digest(&bytes));
        if bytes.len() != pin.size || digest != pin.sha256 {
            return Err(format!(
                "source world changed since snapshot ({}); refusing to save",
                pin.name
            ));
        }
    }
    Ok(())
}
/// Parse a snapshot region file name (`r.<x>.<z>.mcr`) into region coords.
pub(crate) fn parse_region_coords(name: &str) -> Option<(i32, i32)> {
    let body = name.strip_prefix("r.")?.strip_suffix(".mcr")?;
    let (x, z) = body.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}
fn save_level_long(root: &beta_core::nbt::NamedTag, name: &'static str) -> Result<i64, String> {
    let fields = beta_core::save::level_data_fields(root).map_err(|error| error.to_string())?;
    match beta_core::save::compound_field(fields, name).map_err(|error| error.to_string())? {
        beta_core::nbt::Tag::Long(value) => Ok(*value),
        _ => Err(format!("Data.{name} is not a Long")),
    }
}

impl App {
    /// Bounded viewer save (F6): publish the current player state and any
    /// block-ID edits diffed against the loaded snapshot into a NEW sibling
    /// directory under `artifacts/viewer/` via the staged NOREPLACE
    /// publisher. The source world (Prism save or viewer-created world) is
    /// only re-hashed against its pins (read-only) and the loaded snapshot
    /// copy is never written, so repeated saves publish `world-save-0`,
    /// `world-save-1`, ... from the same immutable snapshot. Entities, dropped
    /// items, mobs, furnace tile state and metadata/light changes are not
    /// persisted; edits that would need them fail the whole save atomically.
    pub(crate) fn save_disposable_copy(&mut self) {
        match self.save_disposable_copy_inner() {
            Ok(dest) => {
                self.save_counter += 1;
                self.target_status = format!("saved disposable copy {}", dest.display());
                eprintln!("viewer: save published to {}", dest.display());
            }
            Err(error) => {
                self.target_status = format!("save failed: {error}");
                eprintln!("viewer: save failed: {error}");
            }
        }
    }

    fn save_disposable_copy_inner(&self) -> Result<std::path::PathBuf, String> {
        // DIMENSIONS-003-A02 save guard: while a non-Overworld dimension
        // is active the Nether is never written anywhere (no DIM-1, no
        // Overworld region, no level.dat).
        crate::dimension_runtime::ensure_save_allowed(self.dimension_runtime.active_dimension())?;
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self;
            Err("staged publish is supported on Linux only".to_owned())
        }
        #[cfg(target_os = "linux")]
        {
            use beta_core::{
                nbt::Limits,
                region::{RegionFile, RegionLimits},
                region_edit::native_timestamp,
                save::read_level_root,
                world::load_chunk_nbt,
            };
            use beta_viewer::{
                save_compositor::{BlockIdEdit, diff_block_edits},
                save_publish::{SaveBaseline, publish_copy},
                save_transaction::{
                    NativeChunkChange, NativeRegionChanges, NativeSaveMetadata, prepare_native,
                },
            };
            use std::ffi::OsStr;

            if self.inventory_screen.is_open()
                || self.crafting_table.is_open()
                || self.furnace_screen.is_open()
            {
                return Err("close inventory/crafting/furnace screens before saving".to_owned());
            }
            verify_source_pins(&self.save_source_world, &self.save_pins)?;

            let copy_root = fs::canonicalize(&self.save_copy_root)
                .map_err(|error| format!("canonicalize snapshot copy: {error}"))?;
            let source_world = fs::canonicalize(&self.save_source_world)
                .map_err(|error| format!("canonicalize source world: {error}"))?;
            if copy_root == source_world
                || copy_root.starts_with(&source_world)
                || source_world.starts_with(&copy_root)
            {
                return Err("snapshot copy overlaps the source world; refusing to save".to_owned());
            }
            let copy_name = copy_root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !self.save_origin.accepts_snapshot(&copy_name) {
                return Err(format!(
                    "save copy is not a {:?}-origin viewer snapshot directory",
                    self.save_origin
                ));
            }
            let parent_dir = copy_root
                .parent()
                .ok_or("snapshot copy has no parent directory")?
                .to_path_buf();

            // Normalize the snapshot (bare `r.*.mcr` files next to
            // `level.dat`) into the native `region/` layout the staged
            // publisher snapshots. This normalized tree is a fresh
            // disposable directory under artifacts/viewer; the snapshot
            // itself is never written.
            let counter = self.save_counter;
            let normalized = parent_dir.join(format!("save-source-{counter}"));
            if normalized.exists() {
                return Err(format!(
                    "normalized save source already exists: {}",
                    normalized.display()
                ));
            }
            fs::create_dir(&normalized).map_err(|error| format!("create save source: {error}"))?;
            fs::create_dir(normalized.join("region"))
                .map_err(|error| format!("create save source region: {error}"))?;
            let level_bytes = fs::read(copy_root.join("level.dat"))
                .map_err(|error| format!("read snapshot level.dat: {error}"))?;
            fs::write(normalized.join("level.dat"), &level_bytes)
                .map_err(|error| format!("write normalized level.dat: {error}"))?;
            let mut region_bytes_by_coords: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
            for pin in &self.save_pins {
                if pin.name == "level.dat" {
                    continue;
                }
                let bytes = fs::read(copy_root.join(&pin.name))
                    .map_err(|error| format!("read snapshot {}: {error}", pin.name))?;
                if bytes.len() != pin.size {
                    return Err(format!("snapshot file {} changed size", pin.name));
                }
                fs::write(normalized.join("region").join(&pin.name), &bytes)
                    .map_err(|error| format!("write normalized {}: {error}", pin.name))?;
                if let Some((rx, rz)) = parse_region_coords(&pin.name) {
                    region_bytes_by_coords.insert((rx, rz), bytes);
                }
            }

            let root = read_level_root(&level_bytes).map_err(|error| error.to_string())?;
            // Native `gs.d` writes a fresh Player compound; the accepted
            // bounded writer edits an existing one. A created world's
            // level.dat has no player NBT, so the Created origin supplies the
            // empty compound the writer fills in.
            let root = if self.save_origin == world_create::WorldOrigin::Created {
                world_create::ensure_player_compound(&root).map_err(|error| error.to_string())?
            } else {
                root
            };
            let source_size_on_disk = save_level_long(&root, "SizeOnDisk")?;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| "clock error".to_owned())?
                .as_millis()
                .try_into()
                .map_err(|_| "clock error".to_owned())?;
            let timestamp = native_timestamp(now_ms);

            // Diff live scene chunks against the snapshot chunks, grouped
            // by region. Any unsupported change fails the whole save here,
            // before publishing anything.
            type RegionWork = (
                Vec<u8>,
                Vec<(beta_core::world::LoadedChunk, Vec<BlockIdEdit>)>,
            );
            let mut work: BTreeMap<(i32, i32), RegionWork> = BTreeMap::new();
            for chunk in &self.scene_chunks {
                let region_coords = (chunk.x.div_euclid(32), chunk.z.div_euclid(32));
                let entry = work.entry(region_coords).or_insert_with(|| {
                    (
                        region_bytes_by_coords
                            .get(&region_coords)
                            .cloned()
                            .unwrap_or_default(),
                        Vec::new(),
                    )
                });
                if entry.0.is_empty() {
                    return Err(format!(
                        "snapshot has no region file for chunk ({}, {})",
                        chunk.x, chunk.z
                    ));
                }
                let region = RegionFile::open(&entry.0, RegionLimits::default())
                    .map_err(|error| error.to_string())?;
                let local = (chunk.x.rem_euclid(32) as u8, chunk.z.rem_euclid(32) as u8);
                let record = region
                    .read_local(local.0, local.1)
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| {
                        format!("snapshot chunk ({}, {}) is absent", chunk.x, chunk.z)
                    })?;
                let loaded = load_chunk_nbt(record.nbt, (chunk.x, chunk.z), Limits::default())
                    .map_err(|error| error.to_string())?;
                let edits = diff_block_edits(&loaded.data, &chunk.data)
                    .map_err(|error| error.to_string())?;
                if !edits.is_empty() {
                    entry.1.push((loaded, edits));
                }
            }

            // Per-region change vectors are built in BTreeMap key order;
            // the batches below (borrowing from `work` and these vectors,
            // which outlive the prepare call) zip in the same order.
            let mut chunk_changes: Vec<Vec<NativeChunkChange<'_>>> = Vec::new();
            for (_region_bytes, changes) in work.values() {
                if changes.is_empty() {
                    continue;
                }
                chunk_changes.push(
                    changes
                        .iter()
                        .map(|(loaded, edits)| NativeChunkChange {
                            coords: (loaded.x, loaded.z),
                            source_nbt: &loaded.raw_nbt,
                            loaded,
                            edits,
                            timestamp,
                        })
                        .collect(),
                );
            }
            let batches: Vec<NativeRegionChanges<'_>> = work
                .iter()
                .filter(|(_coords, (_bytes, changes))| !changes.is_empty())
                .zip(chunk_changes.iter())
                .map(
                    |(((rx, rz), (region_bytes, _changes)), natives)| NativeRegionChanges {
                        region_coords: (*rx, *rz),
                        source: region_bytes,
                        chunks: natives,
                    },
                )
                .collect();

            let player_state = viewer_player_save_state(
                self.controller.state.position,
                self.saved_health,
                self.air,
                self.fire,
                &self.inventory,
            );
            let prepared = prepare_native(
                &root,
                Some(&player_state),
                &batches,
                Some(NativeSaveMetadata {
                    now_ms,
                    source_size_on_disk,
                }),
            )
            .map_err(|error| error.to_string())?;

            let mut baseline_regions: BTreeMap<(i32, i32), &[u8]> = BTreeMap::new();
            for coords in prepared.candidate.regions.keys() {
                let bytes = work
                    .get(coords)
                    .map(|(bytes, _)| bytes.as_slice())
                    .ok_or("candidate region missing from normalized source")?;
                baseline_regions.insert(*coords, bytes);
            }
            let stage_name = format!(".save-stage-{counter}");
            let dest_name = format!("world-save-{counter}");
            publish_copy(
                &normalized,
                &parent_dir,
                OsStr::new(&stage_name),
                OsStr::new(&dest_name),
                &SaveBaseline {
                    level_gzip: &level_bytes,
                    regions: baseline_regions,
                },
                &prepared.candidate,
            )
            .map_err(|error| error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_state_uses_saved_eye_point_and_clamps_scalars() {
        let state =
            viewer_player_save_state([-9.0, 65.0, -5.0], 17, 40_000, -40_000, &Inventory::new());
        assert_eq!(state.position[1].to_bits(), 0x4050_a7ae_1480_0000);
        assert_eq!(state.position[0], -9.0);
        assert_eq!(state.health, 17);
        assert_eq!(state.air, i16::MAX);
        assert_eq!(state.fire, i16::MIN);
    }

    #[test]
    fn verify_source_pins_accepts_matching_world_and_rejects_changes() {
        use sha2::Digest as _;
        let root = std::env::temp_dir().join(format!(
            "beta-viewer-save-pins-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let region_dir = root.join("region");
        fs::create_dir_all(&region_dir).unwrap();
        let level = b"level-bytes".to_vec();
        let region = b"region-bytes".to_vec();
        fs::write(root.join("level.dat"), &level).unwrap();
        fs::write(region_dir.join("r.0.0.mcr"), &region).unwrap();
        let pin = |name: &str, bytes: &[u8]| loader::PreviewSourcePin {
            name: name.to_owned(),
            size: bytes.len(),
            sha256: format!("{:x}", sha2::Sha256::digest(bytes)),
        };
        let pins = vec![pin("level.dat", &level), pin("r.0.0.mcr", &region)];
        assert_eq!(parse_region_coords("r.-1.0.mcr"), Some((-1, 0)));
        assert_eq!(parse_region_coords("r.0.0.mcr"), Some((0, 0)));
        assert_eq!(parse_region_coords("level.dat"), None);
        assert!(verify_source_pins(&root, &pins).is_ok());
        fs::write(region_dir.join("r.0.0.mcr"), b"tampered-region").unwrap();
        assert!(verify_source_pins(&root, &pins).is_err());
        let _ = fs::remove_dir_all(&root);
        assert!(verify_source_pins(&root, &pins).is_err());
    }
}
