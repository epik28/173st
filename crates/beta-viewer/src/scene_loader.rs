use crate::atlas::{NativeAtlasMips, PaddedAtlas};
// Submodule of this file: `#[path]` keeps the file at `src/chunk_window.rs`
// instead of `src/scene_loader/chunk_window.rs`.
#[path = "chunk_window.rs"]
pub(crate) mod chunk_window;
use crate::mesh_cache::{
    ChunkFluidMeshCache, SectionMeshCache, SectionMeshReplacements, build_portal_mesh_cache,
    join_fluid_cache, join_portal_cache, section_mesh_stats, section_mesh_vertex_count,
    validate_section_mesh_limits,
};
use crate::{
    App, BTreeMap, BlockScene, BlockSceneBounds, BlockSceneChunk, Camera, Climate, ClimateSampler,
    Controls, FluidRuntime, HashMap, Instant, LightDimension, MotionController, MotionState,
    MouseDeltaAccumulator, PhysicalSize, Scene, TERRAIN_HASH, armor_runtime, chest_screen,
    crafting_table_screen, debug_inventory, dispenser_screen, fire_runtime, foliage_color, fs,
    furnace_runtime, furnace_screen, grass_color, hotbar_input, hud, hud_overlay, inventory_screen,
    loader, log_debug, log_info, log_warn, mining_runtime, mob_combat_runtime, mob_runtime,
    portal_runtime, redstone_runtime, saved_player, settings, sky_subtraction, texture_animation,
    tick_runtime, weather_runtime, world_create,
};
pub(crate) fn prism_instance_path() -> Result<String, Box<dyn std::error::Error>> {
    let config = fs::read_to_string("config/local.toml")?;
    let mut in_paths = false;
    let mut prism = None;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_paths = line == "[paths]";
            continue;
        }
        if in_paths
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "prism_instance"
        {
            prism = Some(value.trim().trim_matches('"').to_owned());
            break;
        }
    }
    prism.ok_or_else(|| "config requires paths.prism_instance".into())
}
#[allow(clippy::too_many_arguments)] // every launch input is passed explicitly
pub(crate) fn load_world_app(
    client_jar: &std::path::Path,
    input: &std::path::Path,
    source_pins: &[loader::PreviewSourcePin],
    difficulty: u8,
    source_world: std::path::PathBuf,
    settings: settings::GameSettings,
    gui_scale_setting: u32,
    origin: world_create::WorldOrigin,
) -> Result<App, Box<dyn std::error::Error>> {
    let terrain_path = terrain_path()?;
    let bytes = fs::read(&terrain_path)?;
    use sha2::Digest;
    let hash = format!("{:x}", sha2::Sha256::digest(&bytes));
    if hash != TERRAIN_HASH {
        return Err(format!(
            "terrain PNG hash mismatch at {}: {hash}",
            terrain_path.display()
        )
        .into());
    }
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.to_rgba8();
    if image.dimensions() != (256, 256) {
        return Err("terrain.png must be 256x256".into());
    }
    let (gui_atlas, icons_atlas) = hud::load_atlases(client_jar)?;
    let (vignette_atlas, pumpkinblur_atlas) = hud::load_overlay_atlases(client_jar)?;
    let (inventory_atlas, items_atlas) = hud::load_inventory_atlases(client_jar)?;
    let crafting_atlas = hud::load_crafting_atlas(client_jar)?;
    let furnace_atlas = hud::load_furnace_atlas(client_jar)?;
    let container_atlas = hud::load_container_atlas(client_jar)?;
    let trap_atlas = hud::load_trap_atlas(client_jar)?;
    let font_atlas = hud::load_font_atlas(client_jar)?;
    let mob_textures = hud::load_mob_textures(client_jar)?;
    let (mut scene, metadata, scene_chunks, mappings) =
        loader::load_scene_for_selected_world_with_edit_data(input, &terrain_path, source_pins)?;
    let palette_dir = terrain_path
        .parent()
        .ok_or("terrain atlas path has no parent for color palettes")?;
    let color_maps = beta_viewer::colors::load_color_maps(
        &palette_dir.join("grasscolor.png"),
        &palette_dir.join("foliagecolor.png"),
    )?;
    scene.enable_fancy_leaves();
    let mut climate_cache = ClimateTintCache::new(metadata.seed);
    let (section_meshes, chunk_fluid_meshes) =
        build_section_mesh_cache(&scene, &color_maps, &mut climate_cache)?;
    let (visible_faces, unsupported_blocks) = section_mesh_stats(&section_meshes);
    let fluid_mesh = join_fluid_cache(&chunk_fluid_meshes);
    let light_dimension = match metadata.dimension {
        0 => LightDimension::Overworld,
        -1 => LightDimension::Nether,
        dimension => return Err(format!("unsupported saved light dimension {dimension}").into()),
    };
    let sky_subtraction = sky_subtraction(metadata.time, 1.0, light_dimension)?;
    let chunk_portal_meshes = build_portal_mesh_cache(&scene)?;
    let portal_vertices =
        join_portal_cache(&chunk_portal_meshes, sky_subtraction, light_dimension)?;
    let scene_bounds = scene.bounds();
    let interaction = BlockScene::new(
        BlockSceneBounds::new(
            scene_bounds.min_chunk_x,
            scene_bounds.min_chunk_z,
            scene_bounds.width,
            scene_bounds.depth,
        )?,
        scene_chunks
            .iter()
            .map(|chunk| BlockSceneChunk {
                x: chunk.x,
                z: chunk.z,
                data: chunk.data.clone(),
            })
            .collect(),
    )?;
    let spawn = metadata.spawn;
    let safe_spawn = scene.safe_spawn_near(spawn)?;
    let start_position = saved_player::position_from_player(
        metadata.player.as_ref(),
        |x, z| {
            scene_chunks
                .iter()
                .any(|chunk| chunk.x == x && chunk.z == z)
        },
        |x, y, z| {
            // Native collision, not `id == 0`: non-solid blocks (tall grass)
            // do not block the saved pose. `true` means the cell has a shape.
            scene
                .colliders_in(beta_core::geometry::Aabb::new(
                    [x as f64, y as f64, z as f64],
                    [x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0],
                ))
                .map_or(true, |colliders| !colliders.is_empty())
        },
    )
    .unwrap_or(safe_spawn);
    // WORLD-STREAMING-001-A01: the window follows the player's chunk. It is
    // installed once per App; the source reads the disposable snapshot
    // read-only and falls back to Overworld worldgen only for absent regions.
    let window_edge = chunk_window::window_edge_from_env()?;
    let streaming_source = chunk_window::SnapshotChunkSource::new(
        input.to_path_buf(),
        source_pins.to_vec(),
        metadata.seed,
        metadata.dimension,
    );
    chunk_window::install(chunk_window::ChunkWindow::new(
        window_edge,
        Box::new(streaming_source),
        chunk_window::DEFAULT_EDIT_CACHE_CHUNKS,
    )?);
    // Exactly one synthetic mob of each in-scope type around the start; the
    // loaded-chunk floor search skips a mob instead of panicking.
    let mut mobs = mob_runtime::MobEntities::new(metadata.seed);
    let spawned_mobs = {
        let world = mob_runtime::ViewerWorld {
            scene: &scene,
            blocks: &interaction,
        };
        mobs.spawn(&world, start_position, safe_spawn)
    };
    log_info!(
        "viewer.mob",
        "synthetic mobs spawned={spawned_mobs}/4 start_position={start_position:?} safe_spawn={safe_spawn:?}"
    );
    // ENTITIES-003: bounded combat entries mirror the synthetic mobs by kind.
    // Drops use an explicit deterministic RNG stream; nothing is saved.
    let mut mob_combat = mob_combat_runtime::MobCombatRuntime::new(metadata.seed.wrapping_add(3));
    for mob in mobs.mobs() {
        if let Err(error) = mob_combat.register(
            mob_combat_runtime::MobPose {
                kind: mob.kind,
                position: mob.motion.position,
                bbox: mob.motion.bbox,
            },
            mob_combat_runtime::VIEWER_MOB_MAX_HEALTH,
        ) {
            log_warn!("viewer.mob", "mob combat registration rejected: {error}");
        }
    }
    let saved_inventory = saved_player::inventory_from_player(metadata.player.as_ref());
    let health_nbt =
        beta_viewer::player_health_nbt::read(metadata.player.as_ref()).unwrap_or_else(|| {
            log_warn!(
                "viewer.saved",
                "invalid saved health fields; starting with 20 health"
            );
            beta_viewer::player_health_nbt::read(None).expect("new player health defaults")
        });
    let saved_health = health_nbt.health.clamp(0, 20) as i16;
    let saved_air =
        beta_viewer::player_air::saved_air(metadata.player.as_ref()).unwrap_or_else(|| {
            log_warn!(
                "viewer.saved",
                "invalid saved Air field; starting with 300 air"
            );
            300
        });
    let saved_fire = fire_runtime::saved_fire(metadata.player.as_ref()).unwrap_or_else(|| {
        log_warn!(
            "viewer.saved",
            "invalid saved Fire field; starting without fire"
        );
        0
    });
    let fall_health = armor_runtime::read_armor(metadata.player.as_ref()).map(|slots| {
        armor_runtime::ArmorRuntime {
            health: health_nbt.damage_state(),
            slots,
            remainder: 0,
        }
    });
    if fall_health.is_none() && !saved_player::has_no_saved_armor(metadata.player.as_ref()) {
        log_warn!(
            "viewer.saved",
            "unsupported saved armor disables health damage"
        );
    }
    if saved_inventory.unsupported_stacks > 0 {
        log_warn!(
            "viewer.saved",
            "skipped {} unsupported saved inventory stack(s)",
            saved_inventory.unsupported_stacks
        );
    }
    let loaded_chunks = scene.loaded_chunks();
    log_info!(
        "viewer.scene",
        "chunks={loaded_chunks} opaque_vertices={} water_vertices={} portal_vertices={}",
        section_mesh_vertex_count(&section_meshes),
        fluid_mesh.vertices.len(),
        portal_vertices.len()
    );
    // REDSTONE-001-A03: the separate redstone runtime keeps its own
    // queue/time; the adapter's normal-cube table is built from the
    // same verified mappings the tick adapter reads per cell.
    let redstone_mapped: std::collections::BTreeSet<(u8, u8)> = mappings
        .iter()
        .map(|mapping| (mapping.key.id, mapping.key.metadata))
        .collect();
    let redstone_full_cubes: std::collections::BTreeSet<(u8, u8)> = mappings
        .iter()
        .filter(|mapping| mapping.full_cube)
        .map(|mapping| (mapping.key.id, mapping.key.metadata))
        .collect();
    // DIMENSIONS-003-A02: the loaded scene becomes the active dimension
    // slot in memory; the Nether slot is generated on first travel.
    let dimension_runtime = crate::dimension_runtime::DimensionRuntime::new(
        metadata.seed,
        crate::dimension_runtime::DimensionSlot::new(
            metadata.dimension,
            scene_chunks.clone(),
            interaction.clone(),
        )?,
    )?;
    let mut app = App {
        visible_faces,
        unsupported_blocks,
        fluid_mesh,
        portal_vertices,
        chunk_portal_meshes,
        section_meshes,
        chunk_fluid_meshes,
        weather_runtime: weather_runtime::WeatherRuntime::from_level_data(
            metadata.seed,
            metadata.time,
            metadata.rain_time,
            metadata.raining,
            metadata.thunder_time,
            metadata.thundering,
            metadata.dimension,
        ),
        portal_runtime: portal_runtime::PortalRuntime::new(),
        portal_overlay: hud_overlay::PortalOverlay::new(),
        dimension_runtime,
        light_dimension,
        sky_subtraction,
        loaded_chunks,
        scene_chunks,
        mappings,
        block_scene: interaction,
        color_maps,
        climate_cache,
        aimed_hit: None,
        mining: mining_runtime::MiningRuntime::default(),
        mining_held: false,
        target_status: "no target".to_owned(),
        atlas_mips: NativeAtlasMips::from_base(&image),
        terrain_atlas: PaddedAtlas::from_native(&image),
        atlas: image,
        gui_atlas,
        icons_atlas,
        vignette_atlas,
        pumpkinblur_atlas,
        vignette: hud_overlay::Vignette::new(),
        inventory_atlas,
        crafting_atlas,
        furnace_atlas,
        container_atlas,
        trap_atlas,
        items_atlas,
        font_atlas,
        window: None,
        gpu: None,
        camera: Camera::new(
            glam::Vec3::new(
                start_position[0] as f32,
                start_position[1] as f32 + 1.62,
                start_position[2] as f32,
            ),
            0.0,
            0.0,
            70.0,
            0.05,
            128.0,
        )?,
        scene,
        controller: MotionController::new(MotionState::new(start_position)),
        fluid_runtime: FluidRuntime::default(),
        tick_runtime: tick_runtime::TickRuntime::new(metadata.seed),
        redstone_runtime: redstone_runtime::ViewerRedstoneRuntime::with_normal_cubes(
            metadata.seed,
            redstone_mapped,
            redstone_full_cubes,
        ),
        tick_random_skip_logged: false,
        safe_spawn,
        controls: Controls::default(),
        dropped_items: beta_core::item_entities::ItemEntities::default(),
        mobs,
        mob_combat,
        mob_textures,
        drop_rng: beta_core::java_random::JavaRandom::new(metadata.seed),
        drop_visual_rng: beta_core::java_random::JavaRandom::new(metadata.seed.wrapping_add(1)),
        texture_animation: texture_animation::TextureAnimations::new(metadata.seed.wrapping_add(2)),
        inventory: debug_inventory::choose(
            saved_inventory.inventory,
            std::env::var_os("BETA_DEBUG_INVENTORY").is_some_and(|value| value == "1"),
        ),
        saved_health,
        fall_health,
        difficulty,
        mouse_sensitivity: settings.sensitivity,
        invert_mouse: settings.invert_mouse,
        gui_scale_setting,
        entity_ticks: 0,
        air: saved_air,
        fire: saved_fire,
        sleep_timer: hud_overlay::saved_sleep_timer(metadata.player.as_ref()).unwrap_or(0),
        hud_tick: 0,
        hotbar_popup: hud_overlay::HotbarPopup::new(),
        wheel_input: hotbar_input::WheelAccumulator::default(),
        native_pitch_degrees: 0.0,
        mouse_delta: MouseDeltaAccumulator::default(),
        last: Instant::now(),
        captured: false,
        focused: true,
        inventory_screen: inventory_screen::InventoryScreen::default(),
        crafting_table: crafting_table_screen::CraftingTableScreen::default(),
        furnace_screen: furnace_screen::FurnaceScreen::new(),
        furnace_runtime: furnace_runtime::FurnaceRuntime::default(),
        chest_screen: chest_screen::ChestScreen::new(),
        chest_runtime: beta_viewer::chest_runtime::ChestRuntime::default(),
        dispenser_screen: dispenser_screen::DispenserScreen::new(),
        inventory_resume_capture: false,
        cursor_position: None,
        save_source_world: source_world,
        save_copy_root: input.to_path_buf(),
        save_pins: source_pins.to_vec(),
        save_origin: origin,
        save_counter: 0,
    };
    // Restore the saved view direction alongside the saved position. Native
    // Beta stores Player.Rotation and reapplies it when the world is opened;
    // ignoring it left every loaded world facing yaw/pitch zero.
    log_info!(
        "viewer.start",
        "position={start_position:?} saved_player={} saved_rotation={:?}",
        metadata.player.is_some(),
        saved_player::rotation_from_player(metadata.player.as_ref())
    );
    if let Some([yaw, pitch]) = saved_player::rotation_from_player(metadata.player.as_ref()) {
        app.controller.state.yaw_degrees = yaw;
        app.native_pitch_degrees = pitch;
        app.camera.yaw = -yaw.to_radians();
        app.camera.pitch = -pitch.to_radians();
    }
    log_debug!(
        "viewer.start",
        "camera_yaw_degrees={} camera_pitch_degrees={} forward={:?}",
        app.camera.yaw.to_degrees(),
        app.camera.pitch.to_degrees(),
        app.camera.forward().to_array()
    );
    // Align the streaming window with the saved player chunk (it may differ
    // from the spawn-centered window the snapshot loader opened). At this
    // point there is no GPU yet, so only CPU meshes are rebuilt.
    if let Err(error) = app.stream_chunk_window() {
        log_warn!(
            "viewer.streaming",
            "initial chunk window recenter rejected; keeping the loaded spawn window: {error}"
        );
    }
    Ok(app)
}
fn terrain_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let text = fs::read_to_string("config/local.toml")?;
    let mut in_paths = false;
    let mut reference = None;
    let mut is_directory = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_paths = l == "[paths]";
            continue;
        }
        if in_paths
            && let Some((k, v)) = l.split_once('=')
            && (k.trim() == "terrain_png" || k.trim() == "minecraft_reference")
        {
            reference = Some(v.trim().trim_matches('"').to_owned());
            if k.trim() == "terrain_png" {
                is_directory = false;
                break;
            }
            is_directory = true;
        }
    }
    let value =
        reference.ok_or("config requires paths.terrain_png or paths.minecraft_reference")?;
    let path = std::path::PathBuf::from(value);
    let path = if path.is_absolute() {
        path
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join(path)
    };
    Ok(if is_directory {
        path.join("terrain.png")
    } else {
        path
    })
}
pub(crate) fn client_jar_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let text = fs::read_to_string("config/local.toml")?;
    let mut in_paths = false;
    let mut client_jar = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_paths = line == "[paths]";
            continue;
        }
        if in_paths
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "client_jar"
        {
            client_jar = Some(value.trim().trim_matches('"').to_owned());
            break;
        }
    }
    let value = client_jar.ok_or("config requires paths.client_jar for pinned GUI atlases")?;
    let path = std::path::PathBuf::from(value);
    let root = if path.is_absolute() {
        path
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join(path)
    };
    Ok(root)
}
/// Climate is a pure function of seed and coordinates. Keep it across chunk
/// rebuilds so repeated edits do not recompute the same biome noise.
///
/// Streaming follows the player indefinitely, so the cache is capped: once it
/// is full it is cleared (values are pure and cheap to recompute) instead of
/// growing without bound.
pub(crate) struct ClimateTintCache {
    sampler: ClimateSampler,
    pub(crate) cells: HashMap<(i32, i32), Climate>,
}

pub(crate) const MAX_CLIMATE_CELLS: usize = 65_536;

impl ClimateTintCache {
    pub(crate) fn new(seed: i64) -> Self {
        Self {
            sampler: ClimateSampler::new(seed),
            cells: HashMap::new(),
        }
    }

    pub(crate) fn tint(
        &mut self,
        maps: &beta_viewer::colors::ColorMaps,
        id: u8,
        metadata: u8,
        x: i32,
        z: i32,
    ) -> u32 {
        if !matches!(id, 2 | 18 | 31) {
            return 0x00ff_ffff;
        }
        let climate = self.climate(x, z);
        match id {
            2 | 31 => grass_color(&maps.grass, climate).expect("valid climate"),
            18 => foliage_color(&maps.foliage, climate, metadata).expect("valid climate"),
            _ => unreachable!(),
        }
    }

    /// Cached climate sample; clears the whole map at the cap because values
    /// are pure and cheap to recompute.
    fn climate(&mut self, x: i32, z: i32) -> Climate {
        if self.cells.len() >= MAX_CLIMATE_CELLS && !self.cells.contains_key(&(x, z)) {
            self.cells.clear();
        }
        *self
            .cells
            .entry((x, z))
            .or_insert_with(|| self.sampler.sample(x, z))
    }
}
pub(crate) fn build_section_mesh_cache(
    scene: &Scene,
    color_maps: &beta_viewer::colors::ColorMaps,
    climate_cache: &mut ClimateTintCache,
) -> Result<(SectionMeshCache, ChunkFluidMeshCache), Box<dyn std::error::Error>> {
    let mut sections = BTreeMap::new();
    let mut fluids = BTreeMap::new();
    // `Scene` exposes its bounded rectangle and its selected mesh methods skip
    // unloaded positions, so cache only non-empty geometry.
    let bounds = scene.bounds();
    for z in bounds.min_chunk_z..bounds.min_chunk_z + i32::from(bounds.depth) {
        for x in bounds.min_chunk_x..bounds.min_chunk_x + i32::from(bounds.width) {
            let selected = [(x, z)];
            for section_y in 0..8_u8 {
                let mesh = scene.mesh_section_with_tint_and_emission(
                    beta_view::MeshLimits::default(),
                    (x, z),
                    section_y,
                    |id, metadata, block_x, block_z| {
                        climate_cache.tint(color_maps, id, metadata, block_x, block_z)
                    },
                    beta_core::light::emission_level,
                )?;
                if !mesh.vertices.is_empty() || mesh.unsupported_blocks != 0 {
                    sections.insert((x, z, section_y), mesh);
                }
            }
            let fluid = scene.fluid_mesh_chunks(beta_view::MeshLimits::default(), &selected)?;
            if !fluid.vertices.is_empty() {
                fluids.insert((x, z), fluid);
            }
        }
    }
    let chunk_keys: std::collections::BTreeSet<_> = (bounds.min_chunk_z
        ..bounds.min_chunk_z + i32::from(bounds.depth))
        .flat_map(|z| {
            (bounds.min_chunk_x..bounds.min_chunk_x + i32::from(bounds.width)).map(move |x| (x, z))
        })
        .collect();
    validate_section_mesh_limits(
        &sections,
        &SectionMeshReplacements::new(),
        &chunk_keys,
        beta_view::MeshLimits::default(),
    )?;
    Ok((sections, fluids))
}
pub(crate) fn configured_gui_scale(
    prism_instance: &str,
) -> Result<u32, Box<dyn std::error::Error>> {
    if let Ok(value) = std::env::var("BETA_MENU_GUI_SCALE") {
        let setting: u32 = value
            .parse()
            .map_err(|_| "BETA_MENU_GUI_SCALE must be an integer from 0 through 3")?;
        if setting > 3 {
            return Err("BETA_MENU_GUI_SCALE must be an integer from 0 through 3".into());
        }
        return Ok(setting);
    }
    let options = std::path::Path::new(prism_instance)
        .join("minecraft")
        .join("options.txt");
    let contents = match fs::read_to_string(&options) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let Some(value) = contents
        .lines()
        .find_map(|line| line.strip_prefix("guiScale:"))
    else {
        return Ok(0);
    };
    let setting: u32 = value
        .parse()
        .map_err(|_| format!("invalid guiScale in {}", options.display()))?;
    if setting > 3 {
        return Err(format!("unsupported guiScale {setting} in {}", options.display()).into());
    }
    Ok(setting)
}
pub(crate) fn chooser_window_size() -> Result<PhysicalSize<u32>, Box<dyn std::error::Error>> {
    let Some(value) = std::env::var_os("BETA_MENU_WINDOW_SIZE") else {
        return Ok(PhysicalSize::new(854, 480));
    };
    let value = value.to_string_lossy();
    let (width, height) = value
        .split_once('x')
        .ok_or("BETA_MENU_WINDOW_SIZE must be WIDTHxHEIGHT")?;
    let width: u32 = width.parse().map_err(|_| "invalid menu window width")?;
    let height: u32 = height.parse().map_err(|_| "invalid menu window height")?;
    if width == 0 || height == 0 {
        return Err("menu window dimensions must be nonzero".into());
    }
    Ok(PhysicalSize::new(width, height))
}
/// Keep the user-owned world pin outside individual Git worktrees so `main`,
/// `codex`, and `agy` can all launch the same local preview configuration.
#[cfg(test)]
pub(crate) fn local_world_manifest_path(
    repository_root: &std::path::Path,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let repository_root = repository_root.canonicalize()?;
    let workspace_root = repository_root
        .parent()
        .ok_or("repository worktree has no shared workspace parent")?;
    Ok(workspace_root
        .join("artifacts")
        .join("user-world-postplay.sha256"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climate_cache_clears_at_the_bound() {
        let mut cache = super::ClimateTintCache::new(42);
        cache.cells = (0..MAX_CLIMATE_CELLS as i32)
            .map(|index| {
                (
                    (index, -index),
                    Climate {
                        temperature: 0.5,
                        rainfall: 0.5,
                    },
                )
            })
            .collect();
        assert_eq!(cache.cells.len(), MAX_CLIMATE_CELLS);
        let fresh_key = (MAX_CLIMATE_CELLS as i32 + 7, 3);
        let fresh = cache.sampler.sample(fresh_key.0, fresh_key.1);
        assert_eq!(cache.climate(fresh_key.0, fresh_key.1), fresh);
        assert_eq!(cache.cells.len(), 1);
        // An existing coordinate is served without clearing or growing.
        let existing = cache.climate(fresh_key.0, fresh_key.1);
        assert_eq!(existing, fresh);
        assert_eq!(cache.cells.len(), 1);
    }

    #[test]
    fn cached_climate_tints_match_fresh_sampling_and_reuse_coordinates() {
        let colors = beta_viewer::colors::ColorMaps {
            grass: (0..65_536_u32)
                .collect::<Vec<_>>()
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            foliage: (0..65_536_u32)
                .map(|v| v ^ 0x1234)
                .collect::<Vec<_>>()
                .into_boxed_slice()
                .try_into()
                .unwrap(),
        };
        let mut cache = super::ClimateTintCache::new(42);
        assert_eq!(cache.tint(&colors, 1, 0, 7, -9), 0x00ff_ffff);
        assert!(cache.cells.is_empty());
        for (x, z) in [(7, -9), (-100, 100), (7, -9)] {
            let mut fresh = beta_core::biome::ClimateSampler::new(42);
            let climate = fresh.sample(x, z);
            assert_eq!(
                cache.tint(&colors, 2, 0, x, z),
                beta_core::biome::grass_color(&colors.grass, climate).unwrap()
            );
            assert_eq!(
                cache.tint(&colors, 18, 0, x, z),
                beta_core::biome::foliage_color(&colors.foliage, climate, 0).unwrap()
            );
        }
        assert_eq!(cache.cells.len(), 2);
    }

    #[test]
    #[ignore = "manual release-mode climate cache benchmark"]
    fn benchmark_climate_cache_on_repeated_chunk_rebuild() {
        use std::{hint::black_box, time::Instant};
        let colors = beta_viewer::colors::ColorMaps {
            grass: (0..65_536_u32)
                .collect::<Vec<_>>()
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            foliage: (0..65_536_u32)
                .map(|v| v ^ 0x1234)
                .collect::<Vec<_>>()
                .into_boxed_slice()
                .try_into()
                .unwrap(),
        };
        let rounds = 60;
        let mut warm = super::ClimateTintCache::new(42);
        for x in 0..16 {
            for z in 0..16 {
                black_box(warm.tint(&colors, 2, 0, x, z));
            }
        }
        let start = Instant::now();
        let mut old_sum = 0_u64;
        for _ in 0..rounds {
            let mut cold = super::ClimateTintCache::new(42);
            for x in 0..16 {
                for z in 0..16 {
                    old_sum =
                        old_sum.wrapping_add(u64::from(black_box(cold.tint(&colors, 2, 0, x, z))));
                }
            }
        }
        let cold = start.elapsed();
        let start = Instant::now();
        let mut new_sum = 0_u64;
        for _ in 0..rounds {
            for x in 0..16 {
                for z in 0..16 {
                    new_sum =
                        new_sum.wrapping_add(u64::from(black_box(warm.tint(&colors, 2, 0, x, z))));
                }
            }
        }
        let cached = start.elapsed();
        assert_eq!(old_sum, new_sum);
        eprintln!(
            "climate cache benchmark: rounds={rounds} cold_ms={:.3} cached_ms={:.3}",
            cold.as_secs_f64() * 1_000.0,
            cached.as_secs_f64() * 1_000.0
        );
    }

    #[test]
    fn local_world_manifest_is_shared_by_sibling_worktrees() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../");
        let canonical_root = root.canonicalize().unwrap();
        assert_eq!(
            local_world_manifest_path(&root).unwrap(),
            canonical_root
                .parent()
                .unwrap()
                .join("artifacts/user-world-postplay.sha256")
        );
    }
}
