use crate::{App, world_create};
#[cfg(test)]
use beta_core::items::Inventory;
use beta_viewer::loader;
use std::{collections::BTreeMap, fs};
/// Build the bounded player save state from live viewer state. The
/// controller position is the feet point; the saved `Pos` is the eye point
/// (`feet.y + (double) 1.62f`, exactly as native `sn.d` writes it). Retained
/// for the bounded writer's tests; the full F6 path builds the complete
/// native player through `player_full_save::ViewerLivePlayer`.
#[cfg(test)]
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
impl App {
    /// Full viewer save (F6): publish the complete live session — full
    /// native player compound (all 18 `gs.d` fields plus armor), full typed
    /// level `Data` (live time/weather), and every loaded scene chunk with
    /// its source entities/tile entities preserved opaquely — into a NEW
    /// sibling directory under `artifacts/viewer/` via the staged
    /// NOREPLACE publisher with native `level.dat_old` rotation. A
    /// loader-compatible reopen snapshot (`world-select-<stamp>` /
    /// `world-create-<stamp>`, matching this world's origin) is prepared
    /// next to it so the saved world can be reopened and continued after
    /// quitting. The source world (Prism save or viewer-created world) is
    /// only re-hashed against its pins (read-only) and the loaded snapshot
    /// copy is never written. Runtime mobs/dropped items and furnace tile
    /// state are not persisted (source entity/tile lists carry over
    /// opaquely); light-changing and opacity/emission-changing edits fail
    /// the whole save atomically.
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
                save::{NativeLevelState, read_level_root},
                world::load_chunk_nbt,
            };
            use beta_viewer::{
                player_full_save::{
                    ViewerLivePlayer, armor_stacks_from_pieces, preserved_armor_stacks,
                    preserved_unmodeled,
                },
                player_inventory_save::saved_eye_position,
                save_compositor::{FullBlockEdit, diff_full_edits},
                save_publish::{SaveBaseline, prepare_reopen_snapshot, publish_full_copy},
                save_transaction::{FullChunkWork, FullRegionSource, prepare_full},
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
            // A created world's level.dat has no Player compound; supply
            // the empty compound so preserved-field parsing sees the same
            // shape as a selected world (all other fields default).
            let root = if self.save_origin == world_create::WorldOrigin::Created {
                world_create::ensure_player_compound(&root).map_err(|error| error.to_string())?
            } else {
                root
            };
            let source_fields = beta_core::save::level_data_fields(&root)
                .map_err(|error| error.to_string())?
                .to_vec();
            let source_level = NativeLevelState::from_data_fields(&source_fields)
                .map_err(|error| error.to_string())?;
            let source_player_tag = source_fields
                .iter()
                .find(|(name, _)| name == "Player")
                .map(|(_, tag)| tag.clone());
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| "clock error".to_owned())?
                .as_millis()
                .try_into()
                .map_err(|_| "clock error".to_owned())?;
            let timestamp = native_timestamp(now_ms);

            // Full typed level from live viewer state: the world clock and
            // weather replace the snapshot values; seed/spawn/name carry
            // over from the typed source fields. SizeOnDisk stays at the
            // source value for this first-save write (the native D()-first
            // policy in prepare_full).
            let weather = self.weather_runtime.state();
            let mut live_level = source_level.clone();
            live_level.time = self.weather_runtime.world_time();
            live_level.rain_time = weather.rain_time;
            live_level.raining = weather.raining;
            live_level.thunder_time = weather.thunder_time;
            live_level.thundering = weather.thundering;

            // Full live player: modeled fields come from the controller,
            // health, air/fire and inventory; unmodeled fields (sleep
            // state, death/attack timers, spawn, dimension) carry over
            // from the source Player compound. Armor comes from the live
            // armor runtime when modeled, else opaquely from the source.
            let preserved = preserved_unmodeled(source_player_tag.as_ref())
                .map_err(|error| error.to_string())?;
            let armor_stacks = match &self.fall_health {
                Some(runtime) => armor_stacks_from_pieces(&runtime.slots),
                None => preserved_armor_stacks(source_player_tag.as_ref())
                    .map_err(|error| error.to_string())?,
            };
            let hurt_time = self
                .fall_health
                .as_ref()
                .map_or(preserved.hurt_time, |runtime| runtime.health.hurt_animation);
            let live_player = ViewerLivePlayer {
                saved_pos: saved_eye_position(self.controller.state.position),
                motion: self.controller.state.velocity,
                rotation: [self.controller.state.yaw_degrees, self.native_pitch_degrees],
                fall_distance: self.controller.state.fall_distance,
                fire: self.fire,
                air: self.air,
                on_ground: self.controller.state.on_ground,
                health: i32::from(self.saved_health),
                hurt_time,
                death_time: preserved.death_time,
                attack_time: preserved.attack_time,
                inventory: self.inventory.clone(),
                armor_stacks,
                dimension: preserved.dimension,
                sleeping: preserved.sleeping,
                sleep_timer: preserved.sleep_timer,
                spawn: preserved.spawn,
            };
            let player_native = live_player
                .native_state()
                .map_err(|error| error.to_string())?;

            // Diff every loaded scene chunk against its snapshot chunk.
            // Metadata edits are journaled; light changes fail the whole
            // save here, before anything is published.
            struct ChunkWorkData {
                loaded: beta_core::world::LoadedChunk,
                edits: Vec<FullBlockEdit>,
            }
            let mut work_data: Vec<ChunkWorkData> = Vec::new();
            for chunk in &self.scene_chunks {
                let region_coords = (chunk.x.div_euclid(32), chunk.z.div_euclid(32));
                let Some(region_bytes) = region_bytes_by_coords.get(&region_coords) else {
                    return Err(format!(
                        "snapshot has no region file for chunk ({}, {})",
                        chunk.x, chunk.z
                    ));
                };
                let region = RegionFile::open(region_bytes, RegionLimits::default())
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
                let edits = diff_full_edits(&loaded.data, &chunk.data)
                    .map_err(|error| error.to_string())?;
                work_data.push(ChunkWorkData { loaded, edits });
            }
            let works: Vec<FullChunkWork<'_>> = self
                .scene_chunks
                .iter()
                .zip(work_data.iter())
                .map(|(chunk, data)| FullChunkWork {
                    coords: (chunk.x, chunk.z),
                    source: &data.loaded,
                    live: &chunk.data,
                    edits: &data.edits,
                    save_state: beta_core::save::NativeChunkSaveState {
                        dirty: !data.edits.is_empty(),
                        entity_dirty: !data.loaded.entities.is_empty(),
                        last_save: source_level.time,
                        save_disabled: false,
                    },
                })
                .collect();
            let sources: Vec<FullRegionSource<'_>> = region_bytes_by_coords
                .iter()
                .map(|(coords, bytes)| (*coords, Some(bytes.as_slice())))
                .collect();

            let prepared = prepare_full(
                &live_level,
                Some(&player_native),
                &works,
                &sources,
                now_ms,
                timestamp,
            )
            .map_err(|error| error.to_string())?;

            let baseline_regions: BTreeMap<(i32, i32), &[u8]> = region_bytes_by_coords
                .iter()
                .map(|(coords, bytes)| (*coords, bytes.as_slice()))
                .collect();
            let stage_name = format!(".save-stage-{counter}");
            let dest_name = format!("world-save-{counter}");
            let published = publish_full_copy(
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
            .map_err(|error| error.to_string())?;

            // Reopen/continue: prepare the loader-compatible snapshot of
            // the published world under this origin's prefix, so the saved
            // session can be loaded again after quitting (the snapshot
            // carries fresh pins and passes accepts_snapshot).
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            prepare_reopen_snapshot(
                &published,
                &parent_dir,
                self.save_origin.snapshot_prefix(),
                stamp,
            )
            .map_err(|error| {
                format!(
                    "published {} but reopen snapshot failed: {error}",
                    published.display()
                )
            })?;
            Ok(published)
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
