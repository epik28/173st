#![forbid(unsafe_code)]

//! Read-only winit/wgpu rendering shell with fixed-step walking and debug flight.
//! The scene is prepared once; edited 16³ sections replace only their GPU meshes.

mod armor_runtime;
mod backend;
mod block_wear_runtime;
mod bonemeal_crop_runtime;
mod crafting_table_screen;
mod create_world_screen;
#[allow(dead_code)]
mod crop_runtime;
mod crop_support;
mod debug_inventory;
mod door_runtime;
mod drop_runtime;
#[allow(dead_code)]
mod dropped_item_mesh;
mod drowning_runtime;
mod farmland_cover_runtime;
mod fire_runtime;
mod food_runtime;
mod furnace_screen;
#[allow(dead_code)]
mod grass_runtime;
mod hoe_runtime;
mod hotbar_input;
mod hud;
#[allow(dead_code)]
mod inventory_cube;
mod inventory_screen;
#[allow(dead_code)]
mod leaf_runtime;
mod log_runtime;
mod logging;
mod menu;
mod mining_overlay;
mod mining_runtime;
mod mob_combat_runtime;
mod mob_render;
mod mob_runtime;
mod placement_runtime;
mod portal_runtime;
#[allow(dead_code)]
mod redstone_runtime;
mod saved_player;
mod seed_runtime;
mod texture_animation;
#[allow(dead_code)]
mod tick_runtime;
mod weather_runtime;
mod world_create;

use beta_core::{
    biome::{Climate, ClimateSampler, foliage_color, grass_color},
    block::{
        BlockEdit, BlockHit, BlockScene, BlockSceneBounds, BlockSceneChunk, RayResult, RayShape,
    },
    chunk::{BlockData, split_block_coord},
    fluids::{FluidBlock, FluidCell, FluidPos, FluidTickResult, changed_positions},
    items::Inventory,
    light::{LightDimension, sample_brightness, sky_subtraction},
    motion::MotionState,
};
use beta_view::{BlockMapping, Camera, Mesh, Scene, SceneChunk, Vertex, fluid::Mesh as FluidMesh};
use beta_viewer::controller::{
    Controls, MotionController, MouseDeltaAccumulator, apply_native_mouse_delta,
    controls_for_health, controls_for_inventory,
};
use beta_viewer::fluid_runtime::{CapturedFluidSeedAction, FluidRuntime};
use beta_viewer::furnace_runtime;
use beta_viewer::water_runtime::CapturedSeedAction;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    sync::Arc,
    time::Instant,
};
use wgpu::util::DeviceExt;
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

use beta_viewer::hud_overlay;
use beta_viewer::loader;
use beta_viewer::{options_screen, settings};

const TERRAIN_HASH: &str = "9e32336c83732193a20d0f942ae8aa1186ae01231245b5e83659ce6e9d3511cf";
const HUD_NOTICE: &str = "HUD: saved items, limited fall health; no death or respawn";
/// Sprite shader for the native menu atlas, shared by the menu swapchain and
/// the in-game pause/options overlay.
const MENU_SHADER: &str = r#"
struct VertexIn { @location(0) position: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32> };
struct VertexOut { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) color: vec4<f32> };
@group(0) @binding(0) var menu_texture: texture_2d<f32>;
@group(0) @binding(1) var menu_sampler: sampler;
@vertex fn vs_main(input: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(input.position, 0.0, 1.0);
    out.uv = input.uv;
    out.color = input.color;
    return out;
}
@fragment fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(menu_texture, menu_sampler, input.uv) * input.color;
}
"#;
fn main() {
    logging::init();
    log_info!("viewer.main", "starting beta-viewer");
    if let Err(e) = run() {
        log_error!("viewer.main", "fatal: {e}");
        std::process::exit(1)
    }
    log_info!("viewer.main", "exiting cleanly");
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut event = EventLoop::new()?;
    let client_jar = client_jar_path()?;
    let menu_assets = menu::MenuAssets::load(&client_jar)?;
    let prism = prism_instance_path()?;
    let gui_scale_setting = configured_gui_scale(&prism)?;
    let initial_size = chooser_window_size()?;
    let saves_root = std::path::PathBuf::from(&prism).join("minecraft/saves");
    // Native `hi.b` discards directories whose metadata does not parse. The
    // chooser only ever sees the rows native would show; loading stays gated
    // per entry in `activate`/`snapshot`.
    let catalog: Vec<_> = beta_viewer::world_select::discover(&saves_root)?
        .into_iter()
        .filter(|entry| entry.native_visible)
        .collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../");
    let artifacts = root.join("artifacts");
    // The viewer reads the Prism options.txt only as a seed. Every write goes
    // to the viewer-owned file below (or BETA_OPTIONS_FILE).
    let options_path = settings::resolve_options_path(
        std::env::var_os("BETA_OPTIONS_FILE").as_deref(),
        &artifacts,
    );
    settings::check_not_prism(&options_path, std::path::Path::new(&prism))?;
    let options = settings::Options::load_seeded(
        &options_path,
        &std::path::Path::new(&prism).join("minecraft/options.txt"),
    )?;
    let mut client = Client {
        window: None,
        core: None,
        menu_gpu: None,
        assets: menu_assets,
        client_jar,
        entries: catalog,
        state: Default::default(),
        screen: Screen::MainMenu,
        create: create_world_screen::CreateWorldState::new(),
        cursor: (0.0, 0.0),
        layout: ChooserLayout::with_gui_scale(
            initial_size.width,
            initial_size.height,
            gui_scale_setting,
        ),
        scroll: 0.0,
        last_row_click: None,
        gui_scale_setting,
        initial_size,
        app: None,
        options,
        options_path,
        prism_instance: std::path::PathBuf::from(&prism),
        artifacts,
        status: String::new(),
        options_dirty: false,
    };
    // ONE run loop and ONE OS window for menu, pause and world.
    event.run_app_on_demand(&mut client)?;
    Ok(())
}

fn prism_instance_path() -> Result<String, Box<dyn std::error::Error>> {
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

fn load_world_app(
    client_jar: &std::path::Path,
    input: &std::path::Path,
    source_pins: &[loader::PreviewSourcePin],
    difficulty: u8,
    source_world: std::path::PathBuf,
    settings: settings::GameSettings,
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
        entity_ticks: 0,
        air: saved_air,
        fire: saved_fire,
        hud_tick: 0,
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

fn client_jar_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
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

fn section_mesh_stats(cache: &SectionMeshCache) -> (usize, usize) {
    cache.values().fold((0, 0), |(faces, unsupported), mesh| {
        (
            faces + mesh.visible_faces,
            unsupported + mesh.unsupported_blocks,
        )
    })
}

fn section_mesh_vertex_count(cache: &SectionMeshCache) -> usize {
    cache.values().map(|mesh| mesh.vertices.len()).sum()
}

fn section_mesh_vertex_count_for_chunks(cache: &SectionMeshCache, chunks: &[(i32, i32)]) -> usize {
    chunks
        .iter()
        .flat_map(|&(x, z)| (0..8_u8).map(move |section_y| (x, z, section_y)))
        .filter_map(|key| cache.get(&key))
        .map(|mesh| mesh.vertices.len())
        .sum()
}

fn join_fluid_cache(cache: &BTreeMap<(i32, i32), FluidMesh>) -> FluidMesh {
    FluidMesh {
        vertices: ordered_chunk_meshes(cache)
            .into_iter()
            .flat_map(|(_, chunk_mesh)| chunk_mesh.vertices.iter().copied())
            .collect(),
    }
}

/// Rebuilds the combined fluid mesh while borrowing unchanged chunk geometry.
/// The final vertex vector still has to be replaced for GPU upload, but this
/// avoids a temporary cloned fluid cache and preserves the established order.
fn join_fluid_cache_with_updates(
    cache: &ChunkFluidMeshCache,
    dirty: &[(i32, i32)],
    replacements: &[((i32, i32), Option<FluidMesh>)],
) -> FluidMesh {
    let mut keys: Vec<_> = cache.keys().copied().collect();
    for (key, mesh) in replacements {
        if mesh.is_some() && !cache.contains_key(key) {
            keys.push(*key);
        }
    }
    keys.sort_by_key(|(x, z)| (*z, *x));
    keys.dedup();
    let capacity = keys
        .iter()
        .map(|key| {
            if dirty.contains(key) {
                replacements
                    .iter()
                    .find(|(replacement_key, _)| replacement_key == key)
                    .and_then(|(_, mesh)| mesh.as_ref())
                    .map_or(0, |mesh| mesh.vertices.len())
            } else {
                cache.get(key).map_or(0, |mesh| mesh.vertices.len())
            }
        })
        .sum();
    let mut vertices = Vec::with_capacity(capacity);
    for key in keys {
        let mesh = if dirty.contains(&key) {
            replacements
                .iter()
                .find(|(replacement_key, _)| *replacement_key == key)
                .and_then(|(_, mesh)| mesh.as_ref())
        } else {
            cache.get(&key)
        };
        if let Some(mesh) = mesh {
            vertices.extend_from_slice(&mesh.vertices);
        }
    }
    FluidMesh { vertices }
}

/// Reuse the published fluid buffers only if every rebuilt fluid chunk is
/// byte-for-byte identical to its cached mesh, including vertex colors.
fn fluid_cache_changed(
    cache: &ChunkFluidMeshCache,
    replacements: &[((i32, i32), Option<FluidMesh>)],
) -> bool {
    replacements
        .iter()
        .any(|(key, mesh)| match (cache.get(key), mesh) {
            (None, None) => false,
            (Some(old), Some(new)) if old.vertices.len() == new.vertices.len() => {
                old.vertices.iter().zip(&new.vertices).any(|(a, b)| {
                    a.color != b.color
                        || a.position
                            .iter()
                            .zip(b.position)
                            .any(|(x, y)| x.to_bits() != y.to_bits())
                        || a.uv
                            .iter()
                            .zip(b.uv)
                            .any(|(x, y)| x.to_bits() != y.to_bits())
                })
            }
            _ => true,
        })
}

type ChunkPortalMeshCache = BTreeMap<(i32, i32), Mesh>;

/// Fully prepared portal pass state; published only after the edit succeeds.
struct PreparedPortal {
    cache: ChunkPortalMeshCache,
    vertices: Vec<[f32; 8]>,
    gpu: Option<(wgpu::Buffer, u32)>,
}

fn build_portal_mesh_cache(
    scene: &Scene,
) -> Result<ChunkPortalMeshCache, Box<dyn std::error::Error>> {
    let mut portals = BTreeMap::new();
    let bounds = scene.bounds();
    for z in bounds.min_chunk_z..bounds.min_chunk_z + i32::from(bounds.depth) {
        for x in bounds.min_chunk_x..bounds.min_chunk_x + i32::from(bounds.width) {
            let mesh = scene.portal_mesh_chunks(beta_view::MeshLimits::default(), &[(x, z)])?;
            if !mesh.vertices.is_empty() {
                portals.insert((x, z), mesh);
            }
        }
    }
    Ok(portals)
}

/// Expands the indexed portal quads into the water-compatible vertex layout
/// consumed by the blended `fs_fluid` pipeline.
fn pack_portal_mesh(
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    mesh.indices
        .iter()
        .map(|&index| {
            let vertex = mesh
                .vertices
                .get(index as usize)
                .ok_or("portal mesh index out of range")?;
            let brightness = saved_vertex_brightness(vertex, sky_subtraction, dimension)?;
            let color = native_packed_vertex_color(vertex, brightness);
            Ok([
                vertex.position[0],
                vertex.position[1],
                vertex.position[2],
                vertex.uv[0],
                vertex.uv[1],
                color[0],
                color[1],
                color[2],
            ])
        })
        .collect()
}

fn join_portal_cache(
    cache: &ChunkPortalMeshCache,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    let mut vertices = Vec::new();
    for (_, mesh) in ordered_chunk_meshes(cache) {
        vertices.extend(pack_portal_mesh(mesh, sky_subtraction, dimension)?);
    }
    Ok(vertices)
}

fn prepare_portal_gpu_buffer(
    device: &wgpu::Device,
    vertices: &[[f32; 8]],
) -> Result<(wgpu::Buffer, u32), Box<dyn std::error::Error>> {
    let vertex_bytes = vertices
        .len()
        .checked_mul(std::mem::size_of::<[f32; 8]>())
        .ok_or("portal vertex buffer size overflow")?;
    if vertex_bytes > 128 * 1024 * 1024 {
        return Err("portal GPU buffer exceeds viewer buffer limits".into());
    }
    let vertex_count =
        u32::try_from(vertices.len()).map_err(|_| "portal mesh exceeds u32 draw range")?;
    let contents = if vertices.is_empty() {
        bytemuck::cast_slice(&[[0.0_f32; 8]])
    } else {
        bytemuck::cast_slice(vertices)
    };
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("translucent portal vertices"),
        contents,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    Ok((vertex, vertex_count))
}

fn ordered_chunk_meshes<T>(cache: &BTreeMap<(i32, i32), T>) -> Vec<(&(i32, i32), &T)> {
    let mut chunks: Vec<_> = cache.iter().collect();
    chunks.sort_by_key(|((x, z), _)| (*z, *x));
    chunks
}

type ChunkFluidMeshCache = BTreeMap<(i32, i32), FluidMesh>;
type SectionMeshKey = (i32, i32, u8);
type SectionMeshCache = BTreeMap<SectionMeshKey, Mesh>;
type SectionMeshReplacements = BTreeMap<SectionMeshKey, Option<Mesh>>;

fn validate_section_mesh_limits(
    sections: &SectionMeshCache,
    replacements: &SectionMeshReplacements,
    chunks: &std::collections::BTreeSet<(i32, i32)>,
    limits: beta_view::MeshLimits,
) -> Result<(), Box<dyn std::error::Error>> {
    for &(x, z) in chunks {
        let mut vertex_count = 0_usize;
        let mut index_count = 0_usize;
        for section_y in 0..8_u8 {
            let key = (x, z, section_y);
            let section_mesh = match replacements.get(&key) {
                Some(mesh) => mesh.as_ref(),
                None => sections.get(&key),
            };
            if let Some(section_mesh) = section_mesh {
                vertex_count = vertex_count
                    .checked_add(section_mesh.vertices.len())
                    .ok_or("combined section vertex count overflow")?;
                index_count = index_count
                    .checked_add(section_mesh.indices.len())
                    .ok_or("combined section index count overflow")?;
            }
        }
        if vertex_count > limits.max_vertices || index_count > limits.max_indices {
            return Err("combined section mesh exceeds viewer mesh limits".into());
        }
    }
    Ok(())
}

fn dirty_sections_between(
    before: &[SceneChunk],
    after: &[SceneChunk],
) -> Result<std::collections::BTreeSet<SectionMeshKey>, Box<dyn std::error::Error>> {
    let mut chunk_keys = std::collections::BTreeSet::new();
    chunk_keys.extend(before.iter().map(|chunk| (chunk.x, chunk.z)));
    chunk_keys.extend(after.iter().map(|chunk| (chunk.x, chunk.z)));
    let after_keys: std::collections::BTreeSet<_> =
        after.iter().map(|chunk| (chunk.x, chunk.z)).collect();
    let mut dirty = std::collections::BTreeSet::new();
    for (chunk_x, chunk_z) in chunk_keys {
        let before_chunk = before
            .iter()
            .find(|chunk| (chunk.x, chunk.z) == (chunk_x, chunk_z));
        let after_chunk = after
            .iter()
            .find(|chunk| (chunk.x, chunk.z) == (chunk_x, chunk_z));
        if let (Some(old), Some(new)) = (before_chunk, after_chunk)
            && old.data == new.data
        {
            continue;
        }
        for local_x in 0..16_u8 {
            for local_z in 0..16_u8 {
                for y in 0..128_u8 {
                    let old = before_chunk
                        .map(|chunk| chunk.data.get(local_x, y, local_z))
                        .transpose()?
                        .unwrap_or_default();
                    let new = after_chunk
                        .map(|chunk| chunk.data.get(local_x, y, local_z))
                        .transpose()?
                        .unwrap_or_default();
                    if (old.id, old.metadata, old.block_light, old.sky_light)
                        == (new.id, new.metadata, new.block_light, new.sky_light)
                    {
                        continue;
                    }
                    let world_x = chunk_x
                        .checked_mul(16)
                        .and_then(|base| base.checked_add(i32::from(local_x)))
                        .ok_or("mesh diff world x coordinate overflow")?;
                    let world_z = chunk_z
                        .checked_mul(16)
                        .and_then(|base| base.checked_add(i32::from(local_z)))
                        .ok_or("mesh diff world z coordinate overflow")?;
                    // Face visibility samples neighbors and their above IDs.
                    // Keep a two-block vertical halo to cover that dependency.
                    for affected_y in (i32::from(y) - 2).max(0)..=(i32::from(y) + 2).min(127) {
                        for affected_z in world_z.saturating_sub(1)..=world_z.saturating_add(1) {
                            for affected_x in world_x.saturating_sub(1)..=world_x.saturating_add(1)
                            {
                                let (section_x, _) = split_block_coord(affected_x);
                                let (section_z, _) = split_block_coord(affected_z);
                                if after_keys.contains(&(section_x, section_z)) {
                                    dirty.insert((section_x, section_z, (affected_y / 16) as u8));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(dirty)
}

/// Climate is a pure function of seed and coordinates. Keep it across chunk
/// rebuilds so repeated edits do not recompute the same biome noise.
struct ClimateTintCache {
    sampler: ClimateSampler,
    cells: HashMap<(i32, i32), Climate>,
}

impl ClimateTintCache {
    fn new(seed: i64) -> Self {
        Self {
            sampler: ClimateSampler::new(seed),
            cells: HashMap::new(),
        }
    }

    fn tint(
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
        let climate = *self
            .cells
            .entry((x, z))
            .or_insert_with(|| self.sampler.sample(x, z));
        match id {
            2 | 31 => grass_color(&maps.grass, climate).expect("valid climate"),
            18 => foliage_color(&maps.foliage, climate, metadata).expect("valid climate"),
            _ => unreachable!(),
        }
    }
}

fn build_section_mesh_cache(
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

fn configured_gui_scale(prism_instance: &str) -> Result<u32, Box<dyn std::error::Error>> {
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

fn chooser_window_size() -> Result<PhysicalSize<u32>, Box<dyn std::error::Error>> {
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

/// GPU objects shared by the menu (and pause/options) surface and the world
/// surface: one `wgpu::Instance`, adapter, device and queue for the session.
#[derive(Clone)]
struct GpuCore {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl GpuCore {
    fn new(
        event: &ActiveEventLoop,
        window: &Arc<Window>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let backend_choice = backend::from_file(std::path::Path::new("config/local.toml"))?;
        let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event.owned_display_handle(),
        ));
        backend_choice.apply(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        // A surface is needed only to pick the adapter; the menu GPU creates
        // its own surface from the same instance below.
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| {
            format!("no compatible adapter for renderer.backend={backend_choice:?}: {error}")
        })?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("beta-viewer shared device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            }))?;
        drop(surface);
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }
}

struct ChooserGpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    menu_bind: wgpu::BindGroup,
}

impl ChooserGpu {
    fn new(
        core: &GpuCore,
        window: Arc<Window>,
        assets: &menu::MenuAssets,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let surface = core.instance.create_surface(window.clone())?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&core.adapter, size.width.max(1), size.height.max(1))
            .ok_or("chooser surface has no format")?;
        let capabilities = surface.get_capabilities(&core.adapter);
        config.format = preferred_surface_format(&capabilities.formats)
            .ok_or("chooser surface lacks supported 8-bit format")?;
        surface.configure(&core.device, &config);
        let device = &core.device;
        let queue = &core.queue;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native menu texture shader"),
            source: wgpu::ShaderSource::Wgsl(MENU_SHADER.into()),
        });
        let menu_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("native menu texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world chooser color layout"),
            bind_group_layouts: &[Some(&menu_bind_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world chooser UI pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<menu::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("verified native menu resource atlas"),
            size: wgpu::Extent3d {
                width: assets.atlas.width(),
                height: assets.atlas.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            assets.atlas.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(assets.atlas.width() * 4),
                rows_per_image: Some(assets.atlas.height()),
            },
            wgpu::Extent3d {
                width: assets.atlas.width(),
                height: assets.atlas.height(),
                depth_or_array_layers: 1,
            },
        );
        let atlas_view = atlas_texture.create_view(&Default::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native GUI nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let menu_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("native menu texture bind group"),
            layout: &menu_bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });
        config.width = window.inner_size().width.max(1);
        config.height = window.inner_size().height.max(1);
        Ok(Self {
            surface,
            device: core.device.clone(),
            queue: core.queue.clone(),
            config,
            pipeline,
            menu_bind,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_vertices(
        &mut self,
        window: &Window,
        vertices: Vec<menu::Vertex>,
    ) -> Result<(), wgpu::CurrentSurfaceTexture> {
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if self.config.width != size.width || self.config.height != size.height {
            self.resize(size.width, size.height);
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("native menu UI vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            error => return Err(error),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native menu frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("native menu pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.menu_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(())
    }
}

type ChooserLayout = menu::Layout;
type ChooserPage = menu::Page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OptionsReturn {
    MainMenu,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    MainMenu,
    WorldList,
    CreateWorld,
    Options(OptionsReturn),
    Pause,
    InGame,
}

/// One `ApplicationHandler` for the whole session. `resumed` creates the only
/// OS window; `Screen` decides whether menu, pause/options overlay or world
/// handles the events, and entering the world keeps the same `Arc<Window>`.
struct Client {
    window: Option<Arc<Window>>,
    core: Option<GpuCore>,
    menu_gpu: Option<ChooserGpu>,
    assets: menu::MenuAssets,
    client_jar: std::path::PathBuf,
    entries: Vec<beta_viewer::world_select::WorldEntry>,
    state: beta_viewer::world_select::ChooserState,
    screen: Screen,
    create: create_world_screen::CreateWorldState,
    cursor: (f32, f32),
    layout: ChooserLayout,
    scroll: f32,
    last_row_click: Option<(usize, Instant)>,
    gui_scale_setting: u32,
    initial_size: PhysicalSize<u32>,
    app: Option<App>,
    options: settings::Options,
    options_path: std::path::PathBuf,
    prism_instance: std::path::PathBuf,
    artifacts: std::path::PathBuf,
    status: String,
    options_dirty: bool,
}

impl ApplicationHandler for Client {
    fn resumed(&mut self, event: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Native `Minecraft` creates this title once and never changes it for
        // a screen; the world view below keeps the same window object.
        let attrs = Window::default_attributes()
            .with_title("Minecraft Minecraft Beta 1.7.3")
            .with_inner_size(self.initial_size)
            .with_resizable(true);
        let window = match event.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("beta-viewer window error: {error}");
                event.exit();
                return;
            }
        };
        let size = window.inner_size();
        self.layout =
            ChooserLayout::with_gui_scale(size.width, size.height, self.gui_scale_setting);
        self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
        let core = match GpuCore::new(event, &window) {
            Ok(core) => core,
            Err(error) => {
                eprintln!("beta-viewer graphics error: {error}");
                event.exit();
                return;
            }
        };
        let menu_gpu = match ChooserGpu::new(&core, window.clone(), &self.assets) {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("beta-viewer menu graphics error: {error}");
                event.exit();
                return;
            }
        };
        self.core = Some(core);
        self.menu_gpu = Some(menu_gpu);
        self.window = Some(window.clone());
        window.request_redraw();
    }

    fn window_event(&mut self, event: &ActiveEventLoop, _: WindowId, input: WindowEvent) {
        match input {
            WindowEvent::CloseRequested => {
                self.save_options();
                event.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                self.layout =
                    ChooserLayout::with_gui_scale(size.width, size.height, self.gui_scale_setting);
                self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                if let Some(gpu) = &mut self.menu_gpu {
                    gpu.resize(size.width, size.height);
                }
                if let Some(app) = &mut self.app {
                    app.handle_window_event(event, WindowEvent::Resized(size));
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(),
            input => {
                if self.screen == Screen::InGame {
                    if self.pause_on_escape(&input) {
                        return;
                    }
                    if let Some(app) = &mut self.app {
                        app.handle_window_event(event, input);
                    }
                } else {
                    self.menu_event(event, input);
                }
            }
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: DeviceEvent) {
        if self.screen == Screen::InGame
            && let Some(app) = &mut self.app
        {
            app.handle_device_event(event);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        match self.screen {
            Screen::InGame => {
                if let Some(app) = &mut self.app {
                    app.about_to_wait();
                }
            }
            _ => self.request_redraw(),
        }
    }
}

impl Client {
    /// Escape opens the pause menu only when no inventory-style screen owns
    /// the key; those screens keep their native close behavior.
    fn pause_on_escape(&mut self, input: &WindowEvent) -> bool {
        let WindowEvent::KeyboardInput { event, .. } = input else {
            return false;
        };
        if event.state != ElementState::Pressed
            || event.repeat
            || event.physical_key != PhysicalKey::Code(KeyCode::Escape)
        {
            return false;
        }
        if self.app.as_ref().is_none_or(App::screen_open) {
            return false;
        }
        self.open_pause();
        true
    }

    fn menu_page(&self) -> ChooserPage {
        match self.screen {
            Screen::MainMenu => ChooserPage::MainMenu,
            Screen::WorldList => ChooserPage::WorldList,
            Screen::CreateWorld => ChooserPage::CreateWorld,
            Screen::Options(OptionsReturn::MainMenu) => {
                ChooserPage::Options(menu::OptionsParent::MainMenu)
            }
            Screen::Options(OptionsReturn::Pause) => {
                ChooserPage::Options(menu::OptionsParent::Pause)
            }
            Screen::Pause => ChooserPage::Pause,
            Screen::InGame => ChooserPage::MainMenu,
        }
    }

    /// Native menu vertices for the current screen, used by both the menu
    /// swapchain and the in-game pause/options overlay.
    fn menu_vertices(&self) -> Vec<menu::Vertex> {
        let (width, height) = self
            .window
            .as_ref()
            .map(|window| {
                let size = window.inner_size();
                (size.width, size.height)
            })
            .unwrap_or((self.initial_size.width, self.initial_size.height));
        let folder = if self.screen == Screen::CreateWorld {
            let saves = self.prism_instance.join("minecraft/saves");
            let created = self.artifacts.join("viewer/created");
            world_create::resolve_folder(self.create.name.text(), |name| {
                saves.join(name).exists() || created.join(name).exists()
            })
            .unwrap_or_else(|_| self.create.name.text().to_owned())
        } else {
            String::new()
        };
        menu::vertices(
            (width, height),
            self.layout,
            &self.assets,
            &self.entries,
            self.state.selected,
            self.scroll,
            self.menu_page(),
            self.layout.point(self.cursor),
            &self.options.settings,
            menu::CreateWorldView {
                state: &self.create,
                folder: &folder,
            },
            &self.status,
        )
    }

    fn redraw(&mut self) {
        if self.screen == Screen::InGame {
            if let Some(app) = &mut self.app {
                app.frame();
            }
            return;
        }
        if self.app.is_some() {
            // Pause and pause-options draw through the world surface; the
            // menu surface does not exist while a world is loaded.
            let vertices = self.menu_vertices();
            if let Some(app) = &mut self.app {
                app.render_menu_overlay(&vertices);
            }
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        let vertices = self.menu_vertices();
        let Some(gpu) = &mut self.menu_gpu else {
            return;
        };
        if let Err(error) = gpu.render_vertices(&window, vertices) {
            match error {
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                    let size = window.inner_size();
                    gpu.resize(size.width, size.height);
                    window.request_redraw();
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    window.request_redraw()
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    eprintln!("beta-viewer menu surface error: {error:?}");
                }
                wgpu::CurrentSurfaceTexture::Success(_)
                | wgpu::CurrentSurfaceTexture::Suboptimal(_) => unreachable!(),
            }
        }
    }

    fn menu_event(&mut self, event: &ActiveEventLoop, input: WindowEvent) {
        match input {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } if self.screen == Screen::WorldList => {
                let amount = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                if amount.is_finite() && amount != 0.0 {
                    // Native `rq` ignores the wheel (Minecraft only routes it
                    // to the hotbar); scrolling the list is a documented
                    // usability extension sharing the native scroll state.
                    self.scroll += if amount > 0.0 { -36.0 } else { 36.0 };
                    self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                    self.last_row_click = None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.menu_click(event),
            WindowEvent::KeyboardInput {
                event:
                    key @ winit::event::KeyEvent {
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => self.menu_key(key),
            _ => {}
        }
    }

    fn menu_click(&mut self, event: &ActiveEventLoop) {
        let (x, y) = self.layout.point(self.cursor);
        match self.screen {
            Screen::MainMenu => {
                if self.layout.singleplayer(x, y) {
                    self.screen = Screen::WorldList;
                    self.state.selected = None;
                    self.last_row_click = None;
                    self.scroll = 0.0;
                    self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                    self.request_redraw();
                } else if self.layout.options(x, y) {
                    self.status.clear();
                    self.screen = Screen::Options(OptionsReturn::MainMenu);
                    self.request_redraw();
                } else if self.layout.quit(x, y) {
                    self.save_options();
                    event.exit();
                }
            }
            Screen::WorldList => {
                if let Some(index) = self.layout.row_at(x, y, self.entries.len(), self.scroll) {
                    let now = Instant::now();
                    let double_click = self.last_row_click.is_some_and(|(last, time)| {
                        last == index && now.duration_since(time).as_millis() <= 250
                    });
                    self.last_row_click = Some((index, now));
                    self.state.apply(
                        beta_viewer::world_select::ChooserAction::Select,
                        Some(index),
                        self.entries.len(),
                    );
                    if double_click {
                        self.enter_world(event);
                    } else {
                        self.request_redraw();
                    }
                } else if self.layout.select_world(x, y) {
                    self.enter_world(event);
                } else if self.layout.world_list_create(x, y) {
                    self.create = create_world_screen::CreateWorldState::new();
                    self.status.clear();
                    self.screen = Screen::CreateWorld;
                    self.request_redraw();
                } else if self.layout.cancel(x, y) {
                    self.last_row_click = None;
                    self.screen = Screen::MainMenu;
                    self.request_redraw();
                }
            }
            Screen::CreateWorld => {
                let action = create_world_screen::click(
                    &mut self.create,
                    self.layout.width,
                    self.layout.height,
                    x,
                    y,
                );
                match create_world_screen::transition(action) {
                    create_world_screen::PageTransition::Stay => self.request_redraw(),
                    create_world_screen::PageTransition::BackToWorldList => {
                        self.status.clear();
                        self.screen = Screen::WorldList;
                        self.request_redraw();
                    }
                    create_world_screen::PageTransition::StartWorld => self.create_world(event),
                }
            }
            Screen::Options(_) => {
                let width = self.layout.width;
                let height = self.layout.height;
                match options_screen::click(&mut self.options.settings, width, height, x, y) {
                    options_screen::Action::Changed(setting) => {
                        self.options_dirty = true;
                        self.apply_setting(setting);
                        self.status.clear();
                        self.request_redraw();
                    }
                    options_screen::Action::Video => {
                        self.status = "Video Settings is not implemented".to_owned();
                        self.request_redraw();
                    }
                    options_screen::Action::Controls => {
                        self.status = "Controls is not implemented".to_owned();
                        self.request_redraw();
                    }
                    options_screen::Action::Done => {
                        self.save_options();
                        self.screen = match self.screen {
                            Screen::Options(OptionsReturn::Pause) => Screen::Pause,
                            _ => Screen::MainMenu,
                        };
                        self.status.clear();
                        self.request_redraw();
                    }
                    options_screen::Action::None => {}
                }
            }
            Screen::Pause => {
                let action = self.layout.pause_button(x, y);
                match action {
                    Some(menu::PAUSE_BACK) => self.resume_game(),
                    Some(menu::PAUSE_OPTIONS) => {
                        self.status.clear();
                        self.screen = Screen::Options(OptionsReturn::Pause);
                        self.request_redraw();
                    }
                    Some(menu::PAUSE_QUIT) => {
                        self.save_options();
                        self.quit_to_title();
                    }
                    Some(menu::PAUSE_ACHIEVEMENTS) => {
                        self.status = "Achievements is not implemented".to_owned();
                        self.request_redraw();
                    }
                    Some(menu::PAUSE_STATISTICS) => {
                        self.status = "Statistics is not implemented".to_owned();
                        self.request_redraw();
                    }
                    _ => {}
                }
            }
            Screen::InGame => {}
        }
    }

    fn menu_key(&mut self, key: winit::event::KeyEvent) {
        if self.screen == Screen::CreateWorld {
            if key.state != ElementState::Pressed || key.repeat {
                return;
            }
            match key.physical_key {
                PhysicalKey::Code(KeyCode::Escape) => {
                    // Cancel: same destination as the Cancel button.
                    self.status.clear();
                    self.screen = Screen::WorldList;
                }
                // Viewer extension: Tab walks the two native fields.
                PhysicalKey::Code(KeyCode::Tab) => self.create.next_field(),
                PhysicalKey::Code(KeyCode::Backspace) => {
                    self.create.backspace();
                }
                _ => {
                    if let Some(text) = key.text {
                        for character in text.chars() {
                            self.create.type_char(character);
                        }
                    }
                }
            }
            self.request_redraw();
            return;
        }
        if key.physical_key != PhysicalKey::Code(KeyCode::Escape) || key.repeat {
            return;
        }
        match self.screen {
            Screen::WorldList => {
                self.last_row_click = None;
                self.screen = Screen::MainMenu;
                self.request_redraw();
            }
            Screen::Options(_) => {
                // Viewer extension: Escape behaves like Done so every Options
                // entry has a keyboard way back to its parent.
                self.save_options();
                self.screen = match self.screen {
                    Screen::Options(OptionsReturn::Pause) => Screen::Pause,
                    _ => Screen::MainMenu,
                };
                self.status.clear();
                self.request_redraw();
            }
            Screen::Pause => self.resume_game(),
            _ => {}
        }
    }

    fn apply_setting(&mut self, setting: settings::Setting) {
        let current = self.options.settings;
        if let Some(app) = &mut self.app {
            match setting {
                settings::Setting::Difficulty => app.difficulty = current.difficulty,
                settings::Setting::Sensitivity => app.mouse_sensitivity = current.sensitivity,
                settings::Setting::InvertMouse => app.invert_mouse = current.invert_mouse,
                settings::Setting::Music | settings::Setting::Sound => {}
            }
        }
    }

    fn save_options(&mut self) {
        if !self.options_dirty {
            return;
        }
        match self.options.save(&self.options_path) {
            Ok(()) => self.options_dirty = false,
            Err(error) => {
                eprintln!("beta-viewer could not save options: {error}");
                self.status = format!("options save failed: {error}");
            }
        }
    }

    fn open_pause(&mut self) {
        self.screen = Screen::Pause;
        self.status.clear();
        if let Some(app) = &mut self.app {
            app.captured = false;
            app.controls = Controls::default();
            app.mouse_delta.clear();
            app.mining_held = false;
            app.mining.reset();
        }
        if let Some(window) = &self.window {
            window.set_cursor_visible(true);
            let _ = window.set_cursor_grab(CursorGrabMode::None);
        }
        self.request_redraw();
    }

    fn resume_game(&mut self) {
        self.screen = Screen::InGame;
        self.status.clear();
        if let (Some(app), Some(window)) = (&mut self.app, &self.window) {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
                window.set_cursor_visible(false);
                app.captured = true;
            }
            app.last = Instant::now();
        }
        self.request_redraw();
    }

    fn quit_to_title(&mut self) {
        // Dropping the world GPU frees the only surface; the menu swapchain is
        // recreated on the same window and shared device.
        self.app = None;
        self.screen = Screen::MainMenu;
        self.state.selected = None;
        self.restore_menu_gpu();
        self.request_redraw();
    }

    fn restore_menu_gpu(&mut self) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let Some(window) = self.window.clone() else {
            return;
        };
        match ChooserGpu::new(&core, window, &self.assets) {
            Ok(gpu) => self.menu_gpu = Some(gpu),
            Err(error) => eprintln!("beta-viewer could not restore the menu surface: {error}"),
        }
    }

    fn enter_world(&mut self, _event: &ActiveEventLoop) {
        let Some(index) = self.state.activate(&self.entries) else {
            return;
        };
        // Present the menu once before the blocking world load.
        self.redraw();
        let selected = &self.entries[index];
        let saves_root = self.prism_instance.join("minecraft/saves");
        let loaded = (|| -> Result<App, Box<dyn std::error::Error>> {
            let snapshot = beta_viewer::world_select::snapshot(
                selected,
                &saves_root,
                &self.artifacts.join("viewer"),
            )?;
            let pins: Vec<_> = selected
                .pins
                .iter()
                .map(|pin| loader::PreviewSourcePin {
                    name: pin.name.clone(),
                    size: pin.size as usize,
                    sha256: pin.sha256.clone(),
                })
                .collect();
            let source_world = saves_root.join(&selected.folder);
            load_world_app(
                &self.client_jar,
                &snapshot,
                &pins,
                self.options.settings.difficulty,
                source_world,
                self.options.settings,
                world_create::WorldOrigin::Selected,
            )
        })();
        self.finish_world_load(loaded);
    }

    /// Create World: build a disposable world under `artifacts/viewer/created`,
    /// snapshot it with the markers the selected-world loader expects and enter
    /// it through the same loader flow with origin `Created`.
    fn create_world(&mut self, _event: &ActiveEventLoop) {
        let saves_root = self.prism_instance.join("minecraft/saves");
        let created_root = self.artifacts.join("viewer/created");
        if let Err(error) = settings::check_not_prism(&created_root, &self.prism_instance) {
            self.status = error;
            self.request_redraw();
            return;
        }
        let folder = match world_create::resolve_folder(self.create.name.text(), |name| {
            saves_root.join(name).exists() || created_root.join(name).exists()
        }) {
            Ok(folder) => folder,
            Err(error) => {
                self.status = format!("create failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let mut random =
            beta_core::java_random::JavaRandom::new(now_ms ^ i64::from(std::process::id()));
        let seed = world_create::resolve_seed(self.create.seed.text(), &mut random);
        let level_name = if self.create.name.text().is_empty() {
            folder.clone()
        } else {
            self.create.name.text().to_owned()
        };
        let created = match world_create::create_world(world_create::CreateWorldRequest {
            root: &created_root,
            folder: &folder,
            level_name: &level_name,
            seed,
            now_ms,
        }) {
            Ok(created) => created,
            Err(error) => {
                self.status = format!("create failed: {error}");
                self.request_redraw();
                return;
            }
        };
        log_info!(
            "viewer.create",
            "created disposable world folder={} name={} seed={} spawn={:?} size_on_disk={} chunks={}",
            created.folder,
            created.level_name,
            created.seed,
            created.spawn,
            created.size_on_disk,
            created.chunks.len()
        );
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let snapshot = match world_create::snapshot_created_world(&created, &created_root, stamp) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.status = format!("create snapshot failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let pins: Vec<_> = snapshot
            .pins
            .iter()
            .map(|pin| loader::PreviewSourcePin {
                name: pin.name.clone(),
                size: pin.size as usize,
                sha256: pin.sha256.clone(),
            })
            .collect();
        // Present the Create World page once before the blocking load.
        self.redraw();
        let loaded = load_world_app(
            &self.client_jar,
            &snapshot.directory,
            &pins,
            self.options.settings.difficulty,
            created.directory.clone(),
            self.options.settings,
            world_create::WorldOrigin::Created,
        );
        self.finish_world_load(loaded);
    }

    fn finish_world_load(&mut self, loaded: Result<App, Box<dyn std::error::Error>>) {
        let mut app = match loaded {
            Ok(app) => app,
            Err(error) => {
                eprintln!("beta-viewer world open failed: {error}");
                self.status = format!("world open failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        // One surface per window: release the menu swapchain before the world
        // creates its own on the very same Arc<Window>.
        self.menu_gpu = None;
        if let Err(error) = app.init(&core, window, &self.assets.atlas) {
            eprintln!("beta-viewer world graphics failed: {error}");
            self.status = format!("world graphics failed: {error}");
            self.restore_menu_gpu();
            self.request_redraw();
            return;
        }
        self.app = Some(app);
        self.screen = Screen::InGame;
        self.last_row_click = None;
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

/// Keep the user-owned world pin outside individual Git worktrees so `main`,
/// `codex`, and `agy` can all launch the same local preview configuration.
#[cfg(test)]
fn local_world_manifest_path(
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

/// Native terrain atlas edge in texels.
const NATIVE_ATLAS_DIMENSION: u32 = 256;
/// Native terrain tile edge in texels.
const NATIVE_TILE_SIZE: u32 = 16;
/// Padded terrain atlas edge in texels (16x16 cells of 32x32).
const PADDED_ATLAS_DIMENSION: u32 = 512;
/// One padded cell: a 16x16 native tile plus two 8 texel gutters.
const PADDED_TILE_PITCH: u32 = 32;
/// Gutter width around each native tile in the padded atlas.
const PADDED_TILE_GUTTER: u32 = 8;
/// Padded mip levels: 0..=4 (512 down to 32). Level 4 still has 2x2 cells.
const ATLAS_MIP_LEVELS: u32 = beta_view::TERRAIN_MIP_LEVELS;

/// `BETA_TEXTURE_MIPMAPS=1` opts into the padded, mipmapped terrain path.
/// Without it the viewer keeps the native nearest/LOD-0 sampling, native UVs
/// and the native 256x256 atlas bind byte-for-byte.
fn terrain_mipmapped() -> bool {
    std::env::var_os("BETA_TEXTURE_MIPMAPS").is_some_and(|value| value == "1")
}

fn average_rgba(samples: [image::Rgba<u8>; 4]) -> image::Rgba<u8> {
    let mut rgba = [0_u8; 4];
    for (channel, value) in rgba.iter_mut().enumerate() {
        let total: u16 = samples
            .iter()
            .map(|pixel| u16::from(pixel.0[channel]))
            .sum();
        *value = ((total + 2) / 4) as u8;
    }
    image::Rgba(rgba)
}

/// Halves an RGBA image with the same 2x2 box average used by the native atlas
/// mips. Cell boundaries are even at every kept level, so no average crosses a
/// padded cell boundary.
fn downsample_half(previous: &image::RgbaImage) -> image::RgbaImage {
    let (width, height) = previous.dimensions();
    let mut next = image::RgbaImage::new(width / 2, height / 2);
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            next.put_pixel(
                x,
                y,
                average_rgba([
                    *previous.get_pixel(x * 2, y * 2),
                    *previous.get_pixel(x * 2 + 1, y * 2),
                    *previous.get_pixel(x * 2, y * 2 + 1),
                    *previous.get_pixel(x * 2 + 1, y * 2 + 1),
                ]),
            );
        }
    }
    next
}

/// One sub-rectangle of one atlas mip level that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MipWrite {
    level: u32,
    x: u32,
    y: u32,
    size: u32,
}

/// Rebuilds one square region of `levels[level]` from the 2x2 box average of
/// the matching region at the previous level. `origin` and `size` are in the
/// target level's texels and `origin` is even-aligned in the previous level.
fn rebuild_mip_region(levels: &mut [image::RgbaImage], level: u32, origin: [u32; 2], size: u32) {
    let source = [origin[0] * 2, origin[1] * 2];
    let previous = &levels[level as usize - 1];
    let mut cell = image::RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            cell.put_pixel(
                x,
                y,
                average_rgba([
                    *previous.get_pixel(source[0] + x * 2, source[1] + y * 2),
                    *previous.get_pixel(source[0] + x * 2 + 1, source[1] + y * 2),
                    *previous.get_pixel(source[0] + x * 2, source[1] + y * 2 + 1),
                    *previous.get_pixel(source[0] + x * 2 + 1, source[1] + y * 2 + 1),
                ]),
            );
        }
    }
    for y in 0..size {
        for x in 0..size {
            levels[level as usize].put_pixel(origin[0] + x, origin[1] + y, *cell.get_pixel(x, y));
        }
    }
}

/// Uploads one changed mip sub-rectangle of an atlas texture.
fn upload_atlas_subregion(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip: &image::RgbaImage,
    write: MipWrite,
) {
    let full_width = mip.width();
    let offset = ((write.y * full_width + write.x) * 4) as usize;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: write.level,
            origin: wgpu::Origin3d {
                x: write.x,
                y: write.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &mip.as_raw()[offset..],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(full_width * 4),
            rows_per_image: Some(write.size),
        },
        wgpu::Extent3d {
            width: write.size,
            height: write.size,
            depth_or_array_layers: 1,
        },
    );
}

/// CPU copy of the padded terrain atlas and its mip chain.
///
/// Every native 16x16 tile lives in the center of a 32x32 cell of a 512x512
/// atlas; the 8 texel gutter repeats the tile edges. Mip level L keeps the
/// same layout at half scale, so a bilinear tap from tile content can never
/// reach a neighbouring tile. Only levels 0..=4 exist: at level 4 a cell is
/// 2x2 texels and the next level would merge different tiles.
struct PaddedAtlas {
    levels: Vec<image::RgbaImage>,
}

impl PaddedAtlas {
    fn from_native(native: &image::RgbaImage) -> Self {
        assert_eq!(
            native.dimensions(),
            (NATIVE_ATLAS_DIMENSION, NATIVE_ATLAS_DIMENSION),
            "native terrain atlas must be 256x256"
        );
        let mut base = image::RgbaImage::new(PADDED_ATLAS_DIMENSION, PADDED_ATLAS_DIMENSION);
        for tile_y in 0..16 {
            for tile_x in 0..16 {
                Self::write_cell(&mut base, tile_x, tile_y, |x, y| {
                    *native.get_pixel(tile_x * NATIVE_TILE_SIZE + x, tile_y * NATIVE_TILE_SIZE + y)
                });
            }
        }
        let mut levels = vec![base];
        for _ in 1..ATLAS_MIP_LEVELS {
            let next = downsample_half(levels.last().expect("previous mip level exists"));
            levels.push(next);
        }
        Self { levels }
    }

    /// Fills one 32x32 cell: the 16x16 source is centered and its edges are
    /// cloned into the 8 texel gutter on every side.
    fn write_cell(
        image: &mut image::RgbaImage,
        tile_x: u32,
        tile_y: u32,
        source: impl Fn(u32, u32) -> image::Rgba<u8>,
    ) {
        for y in 0..PADDED_TILE_PITCH {
            for x in 0..PADDED_TILE_PITCH {
                let sx = x
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let sy = y
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                image.put_pixel(
                    tile_x * PADDED_TILE_PITCH + x,
                    tile_y * PADDED_TILE_PITCH + y,
                    source(sx, sy),
                );
            }
        }
    }

    /// Writes one animated 16x16 tile into its cell of level 0 and rebuilds
    /// that cell at every mip level. Other cells are untouched, so their bytes
    /// stay identical.
    fn update_tile(&mut self, tile_x: u32, tile_y: u32, image: &[u8; 1024]) -> Vec<MipWrite> {
        Self::write_cell(&mut self.levels[0], tile_x, tile_y, |x, y| {
            let index = ((y * NATIVE_TILE_SIZE + x) * 4) as usize;
            image::Rgba([
                image[index],
                image[index + 1],
                image[index + 2],
                image[index + 3],
            ])
        });
        let mut writes = vec![MipWrite {
            level: 0,
            x: tile_x * PADDED_TILE_PITCH,
            y: tile_y * PADDED_TILE_PITCH,
            size: PADDED_TILE_PITCH,
        }];
        for level in 1..ATLAS_MIP_LEVELS {
            let size = PADDED_TILE_PITCH >> level;
            let origin = [tile_x * size, tile_y * size];
            rebuild_mip_region(&mut self.levels, level, origin, size);
            writes.push(MipWrite {
                level,
                x: origin[0],
                y: origin[1],
                size,
            });
        }
        writes
    }
}

/// Native tile-isolated mip chain kept in sync with the animated 256x256 atlas.
///
/// Unlike the padded chain this is the original layout: level L has one
/// `16 >> L` square per native tile and each level is averaged only inside its
/// tile, exactly like [`build_atlas_mips`].
struct NativeAtlasMips {
    levels: Vec<image::RgbaImage>,
}

impl NativeAtlasMips {
    fn from_base(base: &image::RgbaImage) -> Self {
        Self {
            levels: build_atlas_mips(base),
        }
    }

    /// Writes one animated 16x16 tile into level 0 and rebuilds its region at
    /// every mip level. Other tiles are untouched.
    fn update_tile(&mut self, tile_x: u32, tile_y: u32, image: &[u8; 1024]) -> Vec<MipWrite> {
        for y in 0..NATIVE_TILE_SIZE {
            for x in 0..NATIVE_TILE_SIZE {
                let index = ((y * NATIVE_TILE_SIZE + x) * 4) as usize;
                self.levels[0].put_pixel(
                    tile_x * NATIVE_TILE_SIZE + x,
                    tile_y * NATIVE_TILE_SIZE + y,
                    image::Rgba([
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3],
                    ]),
                );
            }
        }
        let mut writes = vec![MipWrite {
            level: 0,
            x: tile_x * NATIVE_TILE_SIZE,
            y: tile_y * NATIVE_TILE_SIZE,
            size: NATIVE_TILE_SIZE,
        }];
        for level in 1..ATLAS_MIP_LEVELS {
            let size = NATIVE_TILE_SIZE >> level;
            let origin = [tile_x * size, tile_y * size];
            rebuild_mip_region(&mut self.levels, level, origin, size);
            writes.push(MipWrite {
                level,
                x: origin[0],
                y: origin[1],
                size,
            });
        }
        writes
    }
}

/// Builds tile-isolated mip levels so minification does not alias and neighboring
/// terrain atlas tiles cannot bleed into one another at lower levels.
fn build_atlas_mips(base: &image::RgbaImage) -> Vec<image::RgbaImage> {
    debug_assert_eq!(base.dimensions(), (256, 256));
    let mut levels = vec![base.clone()];
    for level in 1..=4 {
        let previous = levels.last().expect("base atlas level exists");
        let tile_size = 16_u32 >> level;
        let source_tile_size = tile_size * 2;
        let dimension = 256_u32 >> level;
        let mut next = image::RgbaImage::new(dimension, dimension);
        for tile_y in 0..16 {
            for tile_x in 0..16 {
                for y in 0..tile_size {
                    for x in 0..tile_size {
                        let sx = tile_x * source_tile_size + x * 2;
                        let sy = tile_y * source_tile_size + y * 2;
                        let samples = [
                            previous.get_pixel(sx, sy),
                            previous.get_pixel(sx + 1, sy),
                            previous.get_pixel(sx, sy + 1),
                            previous.get_pixel(sx + 1, sy + 1),
                        ];
                        let mut rgba = [0_u8; 4];
                        for (channel, value) in rgba.iter_mut().enumerate() {
                            let total: u16 = samples
                                .iter()
                                .map(|pixel| u16::from(pixel.0[channel]))
                                .sum();
                            *value = ((total + 2) / 4) as u8;
                        }
                        next.put_pixel(
                            tile_x * tile_size + x,
                            tile_y * tile_size + y,
                            image::Rgba(rgba),
                        );
                    }
                }
            }
        }
        levels.push(next);
    }
    levels
}

/// Alpha-blended water must be submitted back-to-front. Geometry emits each
/// quad as two consecutive triangles, so sort whole six-vertex quads and keep
/// their native vertex order intact.
fn sort_fluid_quad_indices(
    vertices: &[beta_view::fluid::Vertex],
    camera: [f32; 3],
) -> Result<Vec<u32>, &'static str> {
    if !vertices.len().is_multiple_of(6) {
        return Err("fluid mesh vertex count is not a whole number of quads");
    }
    let quad_count = vertices.len() / 6;
    if vertices.len() > u32::MAX as usize {
        return Err("fluid mesh exceeds u32 index range");
    }
    let mut order: Vec<_> = vertices
        .chunks_exact(6)
        .enumerate()
        .map(|(index, quad)| {
            let center = std::array::from_fn::<_, 3, _>(|axis| {
                quad.iter().map(|vertex| vertex.position[axis]).sum::<f32>() / 6.0
            });
            let distance = (0..3)
                .map(|axis| (center[axis] - camera[axis]).powi(2))
                .sum::<f32>();
            (distance, index)
        })
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut sorted = Vec::with_capacity(vertices.len());
    for (_, index) in order {
        let base = u32::try_from(index.checked_mul(6).ok_or("fluid index overflow")?)
            .map_err(|_| "fluid mesh exceeds u32 index range")?;
        sorted.extend(base..base + 6);
    }
    debug_assert_eq!(sorted.len(), quad_count * 6);
    Ok(sorted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FluidFrameUploadBytes {
    vertex: usize,
    indices: usize,
}

fn fluid_frame_upload_bytes(index_count: usize) -> Option<FluidFrameUploadBytes> {
    Some(FluidFrameUploadBytes {
        vertex: 0,
        indices: index_count.checked_mul(std::mem::size_of::<u32>())?,
    })
}

fn fluid_gpu_layout(vertex_count: usize) -> Result<(usize, usize, u32), &'static str> {
    if !vertex_count.is_multiple_of(6) {
        return Err("fluid mesh vertex count is not a whole number of quads");
    }
    let vertex_bytes = vertex_count
        .checked_mul(std::mem::size_of::<[f32; 8]>())
        .ok_or("fluid vertex buffer size overflow")?;
    let index_bytes = vertex_count
        .checked_mul(std::mem::size_of::<u32>())
        .ok_or("fluid index buffer size overflow")?;
    let vertex_count_u32 =
        u32::try_from(vertex_count).map_err(|_| "fluid mesh exceeds u32 draw range")?;
    if vertex_bytes > 128 * 1024 * 1024 || index_bytes > 128 * 1024 * 1024 {
        return Err("fluid GPU buffers exceed viewer buffer limits");
    }
    Ok((vertex_bytes, index_bytes, vertex_count_u32))
}

fn prepare_fluid_gpu_buffers(
    device: &wgpu::Device,
    vertices: &[beta_view::fluid::Vertex],
) -> Result<(wgpu::Buffer, wgpu::Buffer, u32), Box<dyn std::error::Error>> {
    let (vertex_bytes, index_bytes, vertex_count) = fluid_gpu_layout(vertices.len())?;
    let packed: Vec<[f32; 8]> = vertices
        .iter()
        .map(|v| {
            [
                v.position[0],
                v.position[1],
                v.position[2],
                v.uv[0],
                v.uv[1],
                ((v.color >> 16) & 255) as f32 / 255.0,
                ((v.color >> 8) & 255) as f32 / 255.0,
                (v.color & 255) as f32 / 255.0,
            ]
        })
        .collect();
    debug_assert_eq!(packed.len() * std::mem::size_of::<[f32; 8]>(), vertex_bytes);
    let vertex_contents = if packed.is_empty() {
        bytemuck::cast_slice(&[[0.0_f32; 8]])
    } else {
        bytemuck::cast_slice(&packed)
    };
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("static transparent water vertices"),
        contents: vertex_contents,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sorted transparent water indices"),
        size: index_bytes.max(4) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    Ok((vertex_buffer, index_buffer, vertex_count))
}

struct App {
    visible_faces: usize,
    unsupported_blocks: usize,
    fluid_mesh: FluidMesh,
    /// Packed portal-block quads for the separate translucent pass after
    /// water. Kept per chunk so an edit only rescans dirty chunks.
    portal_vertices: Vec<[f32; 8]>,
    chunk_portal_meshes: BTreeMap<(i32, i32), Mesh>,
    section_meshes: SectionMeshCache,
    chunk_fluid_meshes: ChunkFluidMeshCache,
    /// 20 Hz world clock and Overworld weather, driven by the same game-tick
    /// loop as the controller.
    weather_runtime: weather_runtime::WeatherRuntime,
    /// Native `dc.timeInPortal` contact timer; logs portal sounds, never
    /// switches dimension.
    portal_runtime: portal_runtime::PortalRuntime,
    light_dimension: LightDimension,
    sky_subtraction: u8,
    scene: Scene,
    loaded_chunks: usize,
    scene_chunks: Vec<SceneChunk>,
    mappings: Vec<BlockMapping>,
    block_scene: BlockScene,
    color_maps: beta_viewer::colors::ColorMaps,
    climate_cache: ClimateTintCache,
    aimed_hit: Option<BlockHit>,
    mining: mining_runtime::MiningRuntime,
    mining_held: bool,
    target_status: String,
    atlas: image::RgbaImage,
    /// Tile-isolated mip chain of the native 256x256 `atlas`, kept in sync with
    /// animated tiles for every native-atlas consumer.
    atlas_mips: NativeAtlasMips,
    /// Padded 512x512 terrain atlas and mip chain used by the opaque terrain
    /// pass; the native 256x256 `atlas` above still feeds every other terrain
    /// consumer (HUD icons, water, portals, breaking overlay).
    terrain_atlas: PaddedAtlas,
    gui_atlas: image::RgbaImage,
    icons_atlas: image::RgbaImage,
    /// `misc/vignette.png` and `misc/pumpkinblur.png`, loaded in memory from
    /// the pinned JAR with linear filtering.
    vignette_atlas: image::RgbaImage,
    pumpkinblur_atlas: image::RgbaImage,
    /// Native `uq.c` vignette brightness, updated once per rendered frame
    /// while the HUD is drawn.
    vignette: hud_overlay::Vignette,
    inventory_atlas: image::RgbaImage,
    crafting_atlas: image::RgbaImage,
    furnace_atlas: image::RgbaImage,
    items_atlas: image::RgbaImage,
    font_atlas: image::RgbaImage,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    camera: Camera,
    controller: MotionController,
    fluid_runtime: FluidRuntime,
    tick_runtime: tick_runtime::TickRuntime,
    /// Separate REDSTONE-001-A03 runtime: its own `TickQueue` and
    /// `world_time`, pumped every 50 ms between the fluid steps and
    /// the unified grass/random tick.
    redstone_runtime: redstone_runtime::ViewerRedstoneRuntime,
    tick_random_skip_logged: bool,
    safe_spawn: [f64; 3],
    controls: Controls,
    inventory: Inventory,
    dropped_items: beta_core::item_entities::ItemEntities,
    mobs: mob_runtime::MobEntities,
    /// ENTITIES-003 combat entries for the synthetic mobs; deaths hide the mob
    /// and publish item drops into `dropped_items` atomically.
    mob_combat: mob_combat_runtime::MobCombatRuntime,
    mob_textures: [image::RgbaImage; 4],
    drop_rng: beta_core::java_random::JavaRandom,
    drop_visual_rng: beta_core::java_random::JavaRandom,
    /// Native `ji` animation list: one shared `Math.random()` sequence and
    /// six `aw` instances ticked once per rendered frame.
    texture_animation: texture_animation::TextureAnimations,
    saved_health: i16,
    fall_health: Option<armor_runtime::ArmorRuntime>,
    difficulty: u8,
    /// `kv.c`: drives `px.b(F)` for the mouse delta.
    mouse_sensitivity: f32,
    /// `kv.d`: flips the mouse dy sign.
    invert_mouse: bool,
    entity_ticks: i32,
    air: i32,
    fire: i32,
    hud_tick: i32,
    wheel_input: hotbar_input::WheelAccumulator,
    native_pitch_degrees: f32,
    mouse_delta: MouseDeltaAccumulator,
    last: Instant,
    captured: bool,
    focused: bool,
    inventory_screen: inventory_screen::InventoryScreen,
    crafting_table: crafting_table_screen::CraftingTableScreen,
    furnace_screen: furnace_screen::FurnaceScreen,
    furnace_runtime: furnace_runtime::FurnaceRuntime,
    inventory_resume_capture: bool,
    cursor_position: Option<(f32, f32)>,
    /// Original Prism world directory or viewer-created world directory. The
    /// save action only reads and re-hashes it against `save_pins`; it is
    /// never written.
    save_source_world: std::path::PathBuf,
    /// Disposable viewer snapshot (`artifacts/viewer/world-select-*` for a
    /// Prism world, `artifacts/viewer/created/world-create-*` for a created
    /// one) the scene was loaded from. Save publishes new siblings of this
    /// copy.
    save_copy_root: std::path::PathBuf,
    save_pins: Vec<loader::PreviewSourcePin>,
    /// Snapshot origin; selects the only snapshot directory prefix the save
    /// action accepts.
    save_origin: world_create::WorldOrigin,
    save_counter: u32,
}
struct Gpu {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    crack_pipeline: wgpu::RenderPipeline,
    crack_vertex: wgpu::Buffer,
    fluid_pipeline: wgpu::RenderPipeline,
    /// Same blended, depth-read-only state as water, submitted as its own
    /// portal draw pass immediately after the water draw.
    portal_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,
    hud_cube_pipeline: wgpu::RenderPipeline,
    /// Dedicated vignette pipeline: same shader entries as the HUD cube
    /// pipeline with the native multiply-style blend `(0, 769)`.
    vignette_pipeline: wgpu::RenderPipeline,
    hud_shadow_pipeline: wgpu::RenderPipeline,
    durability_pipeline: wgpu::RenderPipeline,
    // Keep one GPU mesh per 16³ section. BTreeMap's (x, z, y) ordering
    // preserves the previous opaque draw order: chunks by (x, z), then each
    // chunk's section meshes in ascending Y order.
    section_meshes: BTreeMap<SectionMeshKey, GpuChunkMesh>,
    fluid_vertex: wgpu::Buffer,
    fluid_vertex_count: u32,
    fluid_index: wgpu::Buffer,
    fluid_index_count: u32,
    portal_vertex: wgpu::Buffer,
    portal_vertex_count: u32,
    depth: wgpu::TextureView,
    bind: wgpu::BindGroup,
    /// Terrain atlas kept alive for the per-frame mip-0 animation writes.
    terrain_texture: wgpu::Texture,
    /// Padded 512x512 terrain atlas with its mip chain; only the opaque
    /// terrain draw binds it.
    padded_terrain_texture: wgpu::Texture,
    /// Padded terrain atlas, sampler and camera for the opaque terrain draw.
    terrain_bind: wgpu::BindGroup,
    /// Whether section meshes were packed with padded UVs and the terrain
    /// draw binds `terrain_bind` (`BETA_TEXTURE_MIPMAPS=1`).
    terrain_mipmapped: bool,
    mob_binds: [wgpu::BindGroup; 4],
    gui_bind: wgpu::BindGroup,
    icons_bind: wgpu::BindGroup,
    vignette_bind: wgpu::BindGroup,
    pumpkinblur_bind: wgpu::BindGroup,
    inventory_bind: wgpu::BindGroup,
    crafting_bind: wgpu::BindGroup,
    furnace_bind: wgpu::BindGroup,
    items_bind: wgpu::BindGroup,
    hud_gui_vertex: wgpu::Buffer,
    hud_icons_vertex: wgpu::Buffer,
    /// Both full-screen overlays share one 12-vertex buffer (28-byte
    /// `OverlayVertex`): six vignette vertices then six pumpkin blur ones.
    overlay_vertex: wgpu::Buffer,
    inventory_vertex: wgpu::Buffer,
    inventory_terrain_cubes_vertex: wgpu::Buffer,
    inventory_terrain_icons_vertex: wgpu::Buffer,
    inventory_icons_vertex: wgpu::Buffer,
    cursor_terrain_cubes_vertex: wgpu::Buffer,
    cursor_terrain_vertex: wgpu::Buffer,
    cursor_items_vertex: wgpu::Buffer,
    hotbar_terrain_vertex: wgpu::Buffer,
    hotbar_terrain_cubes_vertex: wgpu::Buffer,
    hotbar_items_vertex: wgpu::Buffer,
    durability_vertex: wgpu::Buffer,
    count_shadow_vertex: wgpu::Buffer,
    count_foreground_vertex: wgpu::Buffer,
    mob_vertex: wgpu::Buffer,
    font_bind: wgpu::BindGroup,
    camera_buffer: wgpu::Buffer,
    /// Native menu atlas pipeline for the in-game pause/options overlay.
    menu_pipeline: wgpu::RenderPipeline,
    menu_bind: wgpu::BindGroup,
}

struct GpuChunkMesh {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    index_count: u32,
}

/// Scalar day/night darkening of the clear color. This is deliberately not a
/// native sky renderer: it only scales the fixed blue background by the
/// accepted clear-weather sky subtraction, with a small floor so the world
/// stays visible at night. Rain particles and cloud layers are out of scope.
fn sky_clear_color(sky_subtraction: u8) -> wgpu::Color {
    let daylight = 0.15 + 0.85 * f64::from(weather_runtime::daylight_factor(sky_subtraction));
    wgpu::Color {
        r: 0.46 * daylight,
        g: 0.66 * daylight,
        b: 0.9 * daylight,
        a: 1.0,
    }
}

/// Native `uu.bb.bn` runtime value: the pumpkin item/block id.
const PUMPKIN_ITEM_ID: u16 = 86;

/// Native `uq.a(FZII)V` pumpkin gate for the viewer.
///
/// `hide_gui` is fixed to the native default `false` (the viewer has no
/// hide-GUI setting) and the helmet item comes from armor slot 3
/// (`fall_health.slots[3]`, native `ix.d(3)`). The armor model only accepts
/// ids 298..=317, so a pumpkin helmet is not representable today and this
/// branch is dormant; the gate itself is unit-tested.
fn pumpkin_blur_visible(helmet: Option<beta_core::armor_equipment::ArmorPiece>) -> bool {
    hud_overlay::pumpkin_blur_visible(false, helmet.map(|piece| piece.id), PUMPKIN_ITEM_ID)
}

/// Convert a logical GUI-space overlay quad to clip space.
///
/// The quad spans the whole viewport, so the GUI scale cancels out; UVs and
/// the vertex tint are preserved. The logical size is floored at one to keep
/// the transform finite for a degenerate window.
fn overlay_clip_vertices(
    vertices: [hud_overlay::OverlayVertex; 6],
    logical_width: f32,
    logical_height: f32,
) -> [hud_overlay::OverlayVertex; 6] {
    let width = logical_width.max(1.0);
    let height = logical_height.max(1.0);
    vertices.map(|mut vertex| {
        vertex.position = [
            vertex.position[0] / width * 2.0 - 1.0,
            1.0 - vertex.position[1] / height * 2.0,
        ];
        vertex
    })
}

fn preferred_surface_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ]
    .into_iter()
    .find(|format| formats.contains(format))
}

fn saved_vertex_brightness(
    vertex: &Vertex,
    sky_subtraction: u8,
    dimension: LightDimension,
) -> Result<f32, beta_core::light::LightError> {
    sample_brightness(
        vertex.block_light,
        vertex.sky_light,
        sky_subtraction,
        vertex.minimum_light,
        dimension,
    )
}

fn native_packed_vertex_color(vertex: &Vertex, brightness: f32) -> [f32; 3] {
    std::array::from_fn(|channel| {
        let shaded = if vertex.tint_after_light {
            vertex.shade * brightness
        } else {
            vertex.shade * vertex.tint[channel]
        };
        let encoded = if vertex.tint_after_light {
            shaded * vertex.tint[channel]
        } else {
            shaded * brightness
        };
        let packed = (encoded * 255.0).trunc().clamp(0.0, 255.0) as u8;
        f32::from(packed) / 255.0
    })
}

fn pack_opaque_mesh(
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
    padded: bool,
) -> Result<Vec<[f32; 8]>, Box<dyn std::error::Error>> {
    mesh.vertices
        .iter()
        .map(|vertex| {
            let brightness = saved_vertex_brightness(vertex, sky_subtraction, dimension)?;
            let color = native_packed_vertex_color(vertex, brightness);
            // beta-view keeps producing pinned native UVs. The padded terrain
            // atlas expects the same tile at its padded cell, so the opt-in
            // path converts here, the single conversion point for section
            // meshes; the native path keeps the pinned UV unchanged.
            let uv = if padded {
                beta_view::padded_terrain_uv(vertex.uv)
            } else {
                vertex.uv
            };
            Ok([
                vertex.position[0],
                vertex.position[1],
                vertex.position[2],
                uv[0],
                uv[1],
                color[0],
                color[1],
                color[2],
            ])
        })
        .collect()
}

fn create_gpu_section_mesh(
    device: &wgpu::Device,
    mesh: &Mesh,
    sky_subtraction: u8,
    dimension: LightDimension,
    padded: bool,
) -> Result<GpuChunkMesh, Box<dyn std::error::Error>> {
    let packed = pack_opaque_mesh(mesh, sky_subtraction, dimension, padded)?;
    let packed_bytes = packed.len() * std::mem::size_of::<[f32; 8]>();
    let index_bytes = mesh.indices.len() * std::mem::size_of::<u32>();
    if packed_bytes > 128 * 1024 * 1024 || index_bytes > 64 * 1024 * 1024 {
        return Err("section mesh exceeds viewer GPU buffer limits".into());
    }
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk opaque mesh vertices"),
        contents: if packed.is_empty() {
            bytemuck::cast_slice(&[[0.0_f32; 8]])
        } else {
            bytemuck::cast_slice(&packed)
        },
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    });
    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk opaque mesh indices"),
        contents: if mesh.indices.is_empty() {
            bytemuck::cast_slice(&[0_u32])
        } else {
            bytemuck::cast_slice(&mesh.indices)
        },
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
    });
    Ok(GpuChunkMesh {
        vertex,
        index,
        index_count: mesh.indices.len() as u32,
    })
}

type PlantSupportDrop = ((i32, i32, i32), u8);

fn saplings_losing_support(
    before: &BlockScene,
    after: &BlockScene,
    changed: &[(i32, i32, i32)],
) -> Result<Vec<PlantSupportDrop>, Box<dyn std::error::Error>> {
    let mut candidates = BTreeMap::new();
    for &(x, y, z) in changed {
        let Some(above_y) = y.checked_add(1).filter(|y| *y < 128) else {
            continue;
        };
        let (Some(old_support), Some(new_support), Some(old_sapling), Some(new_sapling)) = (
            before.block(x, y, z)?,
            after.block(x, y, z)?,
            before.block(x, above_y, z)?,
            after.block(x, above_y, z)?,
        ) else {
            continue;
        };
        if old_sapling.id == 6
            && old_sapling.id == new_sapling.id
            && old_sapling.metadata == new_sapling.metadata
            && beta_viewer::sapling_support::support_loss_drop(
                old_sapling.metadata,
                old_support.id,
                new_support.id,
            )
            .is_some()
        {
            candidates.insert((x, above_y, z), old_sapling.metadata);
        }
    }
    Ok(candidates.into_iter().collect())
}

fn crops_losing_support(
    before: &BlockScene,
    after: &BlockScene,
    changed: &[(i32, i32, i32)],
) -> Result<Vec<PlantSupportDrop>, Box<dyn std::error::Error>> {
    let mut candidates = BTreeMap::new();
    for &(x, y, z) in changed {
        let Some(above_y) = y.checked_add(1).filter(|y| *y < 128) else {
            continue;
        };
        let (Some(old_support), Some(new_support), Some(old_crop), Some(new_crop)) = (
            before.block(x, y, z)?,
            after.block(x, y, z)?,
            before.block(x, above_y, z)?,
            after.block(x, above_y, z)?,
        ) else {
            continue;
        };
        if old_crop.id == 59
            && old_crop.id == new_crop.id
            && old_crop.metadata == new_crop.metadata
            && crop_support::loses_support(old_support.id, new_support.id)
        {
            candidates.insert((x, above_y, z), old_crop.metadata);
        }
    }
    Ok(candidates.into_iter().collect())
}

fn interaction_shape(mappings: &[BlockMapping], id: u8, metadata: u8) -> RayShape {
    if id == 18 && metadata <= 15 {
        return RayShape::Leaves;
    }
    if id == 59 && metadata <= 15 {
        return RayShape::Wheat;
    }
    if id == 6 && metadata <= 15 {
        return RayShape::Sapling;
    }
    if id == 50 && metadata <= 15 {
        return RayShape::Torch;
    }
    if id == 81 {
        return RayShape::Cactus;
    }
    if matches!(id, 53 | 67) && metadata < 4 {
        return RayShape::Stairs;
    }
    if matches!(id, 64 | 71) && metadata <= 15 {
        return RayShape::Door;
    }
    if id == 60 && metadata <= 15 {
        return RayShape::Farmland;
    }
    if mappings.iter().any(|mapping| {
        mapping.key.id == id && mapping.key.metadata == metadata && mapping.is_renderable_cube()
    }) {
        RayShape::FullCube
    } else {
        match (id, metadata) {
            (44, 0) => RayShape::LowerSlab,
            (31, 0..=2) => RayShape::TallGrass,
            (8, 0) => RayShape::Liquid,
            _ => RayShape::Unsupported,
        }
    }
}

fn dirty_chunk_union(edit: &[(i32, i32)], relight: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut result = edit.to_vec();
    result.extend_from_slice(relight);
    result.sort_unstable();
    result.dedup();
    result
}

/// The accepted viewer edit hook still reports the original water-shaped
/// captured action; only the runtime it feeds is fluid-generalized.
fn fluid_seed_action(action: CapturedSeedAction) -> CapturedFluidSeedAction {
    match action {
        CapturedSeedAction::PlaceFlowing(position) => CapturedFluidSeedAction::PlaceFlowing {
            position,
            id: beta_core::fluids::WATER_FLOW,
        },
        CapturedSeedAction::PlaceAdjacentSolidAndNotify(position) => {
            CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify { position }
        }
        CapturedSeedAction::RemoveSourceSupportAndNotify(position) => {
            CapturedFluidSeedAction::RemoveSourceSupportAndNotify { position }
        }
    }
}

fn captured_seed_action_for_edit(
    before: &BlockScene,
    after: &BlockScene,
    breaking: bool,
    hit_id: u8,
    edit: &BlockEdit,
) -> Option<CapturedSeedAction> {
    if !edit.additional_changed.is_empty() {
        return None;
    }
    let (x, y, z) = edit.changed;
    if breaking
        && hit_id == 1
        && before
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|b| b.id == 1)
    {
        let water_y = y.checked_add(1)?;
        return before
            .block(x, water_y, z)
            .ok()
            .flatten()
            .filter(|water| water.id == 9 && water.metadata == 0)
            .map(|_| CapturedSeedAction::RemoveSourceSupportAndNotify(edit.changed));
    }
    if !breaking
        && before
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|block| block.id == 0)
        && after
            .block(x, y, z)
            .ok()
            .flatten()
            .is_some_and(|block| block.id == 1 && block.metadata == 0)
    {
        let water_x = x.checked_sub(1)?;
        let support_y = y.checked_sub(1)?;
        let water = before.block(water_x, y, z).ok().flatten()?;
        let support = before.block(water_x, support_y, z).ok().flatten()?;
        if water.id == 9 && water.metadata == 0 && support.id == 1 {
            return Some(CapturedSeedAction::PlaceAdjacentSolidAndNotify(
                edit.changed,
            ));
        }
    }
    None
}

fn captured_horizontal_water_edit(
    before: &BlockScene,
    after: &BlockScene,
    breaking: bool,
    edit: &BlockEdit,
) -> Option<FluidPos> {
    if !edit.additional_changed.is_empty() {
        return None;
    }
    let (x, y, z) = edit.changed;
    let old = before.block(x, y, z).ok().flatten()?;
    let new = after.block(x, y, z).ok().flatten()?;
    let expected = if breaking { (1, 0) } else { (0, 1) };
    if (old.id, new.id) != expected || old.metadata != 0 || new.metadata != 0 {
        return None;
    }
    let support_y = y.checked_sub(1)?;
    let mut candidates = Vec::new();
    for (dx, dz) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
        let (Some(wx), Some(wz)) = (x.checked_add(dx), z.checked_add(dz)) else {
            continue;
        };
        let water = before.block(wx, y, wz).ok().flatten();
        let support = before.block(wx, support_y, wz).ok().flatten();
        if water.is_some_and(|b| b.id == 9 && b.metadata == 0) && support.is_some_and(|b| b.id == 1)
        {
            candidates.push((wx, y, wz));
        }
    }
    (candidates.len() == 1).then(|| candidates[0])
}

fn sync_edited_blocks(
    block_scene: &BlockScene,
    scene_chunks: &mut [SceneChunk],
    changed: &[(i32, i32, i32)],
) -> Result<(), Box<dyn std::error::Error>> {
    for &(x, y, z) in changed {
        let value: BlockData = block_scene
            .block(x, y, z)?
            .ok_or("edited cell is no longer loaded")?;
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let chunk = scene_chunks
            .iter_mut()
            .find(|chunk| chunk.x == chunk_x && chunk.z == chunk_z)
            .ok_or("edited chunk is not in the disposable scene")?;
        chunk.data.set(local_x, y as u8, local_z, value)?;
    }
    Ok(())
}

/// Native `fd.a` area check over a loaded scene: the Y box must fit
/// `0..128` and every overlapping chunk must be present. Used for the
/// ±8 scheduling check after player edits (the tick adapter below uses
/// the same helper against its working scene).
fn scene_area_loaded(scene: &BlockScene, (x, y, z): (i32, i32, i32), radius: i32) -> bool {
    if radius < 0 {
        return false;
    }
    let (Some(x0), Some(x1), Some(y0), Some(y1), Some(z0), Some(z1)) = (
        x.checked_sub(radius),
        x.checked_add(radius),
        y.checked_sub(radius),
        y.checked_add(radius),
        z.checked_sub(radius),
        z.checked_add(radius),
    ) else {
        return false;
    };
    if y0 < 0 || y1 >= 128 {
        return false;
    }
    let (cx0, _) = split_block_coord(x0);
    let (cx1, _) = split_block_coord(x1);
    let (cz0, _) = split_block_coord(z0);
    let (cz1, _) = split_block_coord(z1);
    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let (Some(px), Some(pz)) = (cx.checked_mul(16), cz.checked_mul(16)) else {
                return false;
            };
            if !matches!(scene.block(px, 64, pz), Ok(Some(_))) {
                return false;
            }
        }
    }
    true
}

/// Mutable adapter from a working clone of the disposable viewer
/// `BlockScene` to the accepted tick worlds. Reads and writes hit only
/// the clone; changed positions are recorded for one batch publish, so a
/// failed tick discards every edit. Colliders come from the pre-tick
/// render `Scene` snapshot. Weather, lightning, cave sound, tree
/// generation and TNT priming have no viewer runtime: the adapter
/// supplies explicit `false`/counters for them (documented viewer
/// limitations) instead of inventing world data.
struct ViewerTickWorld<'a> {
    scene: &'a mut BlockScene,
    colliders: &'a Scene,
    mappings: &'a [BlockMapping],
    sky_subtraction: u8,
    player_position: [f64; 3],
    pending: Vec<tick_runtime::ScheduleRequest>,
    changed: BTreeSet<(i32, i32, i32)>,
    trees_requested: usize,
    tnt_primed: usize,
    lightning_spawned: usize,
    sounds_played: usize,
    fluid_selections: usize,
    unsupported_selections: usize,
}

impl ViewerTickWorld<'_> {
    fn cell(&self, position: (i32, i32, i32)) -> Result<BlockData, String> {
        self.scene
            .block(position.0, position.1, position.2)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("tick world read unloaded cell {position:?}"))
    }

    /// Read path matching native `fd.a(III)`: outside build height the
    /// block reads as air (0), but the owning chunk must still be loaded
    /// (checked explicitly). Writes keep using [`Self::cell`] and reject
    /// out-of-height targets.
    fn read_cell(&self, position: (i32, i32, i32)) -> Result<BlockData, String> {
        if !(0..128).contains(&position.1) {
            let (chunk_x, _) = split_block_coord(position.0);
            let (chunk_z, _) = split_block_coord(position.2);
            if !self.loaded_chunk(chunk_x, chunk_z) {
                return Err(format!("tick world read unloaded cell {position:?}"));
            }
            return Ok(BlockData::default());
        }
        self.cell(position)
    }

    fn set_cell(&mut self, position: (i32, i32, i32), value: BlockData) -> Result<bool, String> {
        match self
            .scene
            .apply_block_states(&[(position, value)])
            .map_err(|error| error.to_string())?
        {
            Some(_) => {
                self.changed.insert(position);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn set_block_id(&mut self, position: (i32, i32, i32), id: u8) -> Result<bool, String> {
        let mut value = self.cell(position)?;
        value.id = id;
        value.metadata = 0;
        self.set_cell(position, value)
    }

    fn set_meta(&mut self, position: (i32, i32, i32), metadata: u8) -> Result<(), String> {
        let mut value = self.cell(position)?;
        if value.metadata == metadata {
            return Ok(());
        }
        value.metadata = metadata;
        self.set_cell(position, value)?;
        Ok(())
    }

    fn light_at(&self, position: (i32, i32, i32)) -> Result<u8, String> {
        let block = self.read_cell(position)?;
        Ok(block
            .block_light
            .max(block.sky_light.saturating_sub(self.sky_subtraction)))
    }

    fn loaded_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        let (Some(x), Some(z)) = (chunk_x.checked_mul(16), chunk_z.checked_mul(16)) else {
            return false;
        };
        matches!(self.scene.block(x, 64, z), Ok(Some(_)))
    }

    fn solid_id(&self, id: u8) -> bool {
        if id == 0 {
            return false;
        }
        let mut seen = false;
        for mapping in self.mappings.iter().filter(|mapping| mapping.key.id == id) {
            seen = true;
            if mapping.opaque {
                return true;
            }
        }
        if seen {
            false
        } else {
            beta_core::light::opacity_level(id) > 0
        }
    }
}

impl beta_core::grass_tick::GrassWorld for ViewerTickWorld<'_> {
    type Error = String;

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.id)
    }

    fn light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.light_at((x, y, z))
    }

    fn opacity(&self, block: u8) -> u8 {
        beta_core::light::opacity_level(block)
    }
}

impl beta_core::random_block_runtime::RandomBlockWorld for ViewerTickWorld<'_> {
    fn farmland_environment(
        &self,
        (x, y, z): (i32, i32, i32),
    ) -> Result<beta_core::farmland_tick::FarmlandEnvironment, Self::Error> {
        let center = self.cell((x, y, z))?;
        let mut water_nearby = false;
        for dx in -4_i32..=4 {
            for dz in -4_i32..=4 {
                for py in [y, y + 1] {
                    let (Some(px), Some(pz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                        return Err("farmland water scan overflow".to_string());
                    };
                    if matches!(self.read_cell((px, py, pz))?.id, 8 | 9) {
                        water_nearby = true;
                    }
                }
            }
        }
        let above_y = y.checked_add(1).ok_or("farmland above overflow")?;
        Ok(beta_core::farmland_tick::FarmlandEnvironment {
            moisture: center.metadata,
            water_nearby,
            // The viewer has no weather runtime; rain is supplied as
            // absent rather than guessed from climate sampling.
            rain_above: false,
            wheat_above: self.read_cell((x, above_y, z))?.id == 59,
        })
    }

    fn column_height(&self, position: (i32, i32, i32), block: u8) -> Result<usize, Self::Error> {
        let mut height = 0;
        let mut y = position.1;
        while y >= 0 {
            if self.cell((position.0, y, position.2))?.id != block {
                break;
            }
            height += 1;
            y -= 1;
        }
        Ok(height)
    }

    fn metadata(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        Ok(self.read_cell(position)?.metadata)
    }

    fn set_metadata(&mut self, position: (i32, i32, i32), metadata: u8) -> Result<(), Self::Error> {
        self.set_meta(position, metadata)
    }

    fn set_block(&mut self, position: (i32, i32, i32), block: u8) -> Result<bool, Self::Error> {
        self.set_block_id(position, block)
    }

    fn remote(&self) -> bool {
        false
    }

    fn light_above(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        let above_y = position.1.checked_add(1).ok_or("light above overflow")?;
        self.light_at((position.0, above_y, position.2))
    }

    fn neighborhood_loaded(
        &self,
        position: (i32, i32, i32),
        radius: i32,
    ) -> Result<bool, Self::Error> {
        Ok(scene_area_loaded(self.scene, position, radius))
    }

    fn generate_tree(&mut self, _position: (i32, i32, i32)) -> Result<(), Self::Error> {
        // Bounded viewer limitation: no tree generator is wired into the
        // tick pass. The sapling's growth-stage metadata write (handled
        // by the dispatch before this call) still applies.
        self.trees_requested += 1;
        Ok(())
    }

    fn remove_leaves(&mut self, position: (i32, i32, i32)) -> Result<(), Self::Error> {
        self.set_block_id(position, 0)?;
        Ok(())
    }

    fn crop_environment(
        &self,
        (x, y, z): (i32, i32, i32),
    ) -> Result<beta_core::crop_growth::CropEnvironment, Self::Error> {
        let mut soil = [None; 9];
        let mut neighbors = [false; 9];
        for dx in -1_i32..=1 {
            for dz in -1_i32..=1 {
                let (Some(px), Some(pz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                    return Err("crop neighbourhood overflow".to_string());
                };
                let ground = self.read_cell((px, y - 1, pz))?;
                let crop = self.read_cell((px, y, pz))?;
                let index = ((dx + 1) * 3 + dz + 1) as usize;
                if ground.id == 60 {
                    soil[index] = Some(ground.metadata);
                }
                neighbors[index] = crop.id == 59;
            }
        }
        Ok(beta_core::crop_growth::CropEnvironment {
            soil,
            neighbors,
            light_at_crop: self.light_at((x, y, z))?,
            // Same bounded policy as the former crop adapter: no sky
            // raycast, survival rests on the light test alone.
            sees_sky: false,
            light_above: self.light_at((x, y + 1, z))?,
        })
    }

    fn crop_age(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        self.metadata(position)
    }

    fn remove_crop(&mut self, position: (i32, i32, i32)) -> Result<(), Self::Error> {
        self.set_block_id(position, 0)?;
        Ok(())
    }

    fn set_age(&mut self, position: (i32, i32, i32), age: u8) -> Result<(), Self::Error> {
        self.set_meta(position, age)
    }

    fn block_is_normal_cube(&self, position: (i32, i32, i32)) -> Result<bool, Self::Error> {
        let block = self.read_cell(position)?;
        if block.id == 0 {
            return Ok(false);
        }
        if let Some(mapping) = self
            .mappings
            .iter()
            .find(|mapping| mapping.key.id == block.id && mapping.key.metadata == block.metadata)
        {
            return Ok(mapping.full_cube);
        }
        // Fallback only for states with no verified mapping at all.
        Ok(beta_core::light::opacity_level(block.id) == 255)
    }

    fn fire_is_raining(&self) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn fire_can_lightning_strike_at(
        &self,
        _position: (i32, i32, i32),
    ) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn fire_schedule(
        &mut self,
        position: (i32, i32, i32),
        id: u8,
        delay: i32,
    ) -> Result<(), Self::Error> {
        self.pending.push(tick_runtime::ScheduleRequest {
            position,
            id,
            delay,
        });
        Ok(())
    }

    fn prime_tnt(&mut self, _position: (i32, i32, i32)) -> Result<(), Self::Error> {
        // Bounded viewer limitation: fire spread into TNT is counted but
        // no primed-TNT entity exists in this runtime.
        self.tnt_primed += 1;
        Ok(())
    }

    fn mushroom_saved_light(&self, position: (i32, i32, i32)) -> Result<u8, Self::Error> {
        self.light_at(position)
    }
}

impl beta_core::random_tick::RandomTickWorld for ViewerTickWorld<'_> {
    type Error = String;

    fn chunk_state(&self, chunk_x: i32, chunk_z: i32) -> beta_core::random_tick::ChunkState {
        if self.loaded_chunk(chunk_x, chunk_z) {
            beta_core::random_tick::ChunkState::Loaded
        } else {
            beta_core::random_tick::ChunkState::Unloaded
        }
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.id)
    }

    fn metadata(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        Ok(self.read_cell((x, y, z))?.metadata)
    }

    fn saved_light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.light_at((x, y, z))
    }

    fn light_value(
        &self,
        kind: beta_core::random_tick::LightKind,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<u8, Self::Error> {
        let block = self.read_cell((x, y, z))?;
        Ok(match kind {
            beta_core::random_tick::LightKind::Sky => {
                block.sky_light.saturating_sub(self.sky_subtraction)
            }
            beta_core::random_tick::LightKind::Block => block.block_light,
        })
    }

    fn chunk_light(
        &self,
        kind: beta_core::random_tick::LightKind,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<u8, Self::Error> {
        let block = self.read_cell((x, y, z))?;
        Ok(match kind {
            beta_core::random_tick::LightKind::Sky => block.sky_light,
            beta_core::random_tick::LightKind::Block => block.block_light,
        })
    }

    fn height(&self, x: i32, z: i32) -> Result<i32, Self::Error> {
        for y in (0..128).rev() {
            if beta_core::light::opacity_level(self.cell((x, y, z))?.id) > 0 {
                return Ok(y + 1);
            }
        }
        Ok(0)
    }

    fn biome_can_snow(&self, _x: i32, _z: i32) -> Result<bool, Self::Error> {
        // Bounded viewer limitation: the rain/snow branch never places
        // snow or ice in the disposable scene.
        Ok(false)
    }

    fn is_raining(&self) -> bool {
        false
    }

    fn is_thundering(&self) -> bool {
        false
    }

    fn can_lightning_strike_at(&self, _x: i32, _y: i32, _z: i32) -> Result<bool, Self::Error> {
        Ok(false)
    }

    fn nearest_player(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
    ) -> Result<Option<beta_core::random_tick::Player>, Self::Error> {
        let player = beta_core::random_tick::Player {
            position: self.player_position,
        };
        Ok((player.distance([x, y, z]) <= radius).then_some(player))
    }

    fn play_sound(
        &mut self,
        _x: f64,
        _y: f64,
        _z: f64,
        _sound: &str,
        _volume: f32,
        _pitch: f32,
    ) -> Result<(), Self::Error> {
        self.sounds_played += 1;
        Ok(())
    }

    fn snow_can_place_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error> {
        if self.cell((x, y, z))?.id != 0 {
            return Ok(false);
        }
        let below_y = y.checked_sub(1).ok_or("snow below overflow")?;
        Ok(beta_core::light::opacity_level(self.read_cell((x, below_y, z))?.id) > 0)
    }

    fn is_solid_block(&self, id: u8) -> bool {
        self.solid_id(id)
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), Self::Error> {
        self.set_block_id((x, y, z), id)?;
        Ok(())
    }

    fn spawn_lightning(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), Self::Error> {
        self.lightning_spawned += 1;
        Ok(())
    }

    fn is_random_tickable(&self, id: u8) -> bool {
        beta_core::random_block_runtime::is_native_random_tickable(id)
    }

    fn has_random_tick_callback(&self, id: u8) -> bool {
        !matches!(
            beta_core::random_block_runtime::route(id),
            beta_core::random_block_runtime::Route::Unsupported(_)
        )
    }

    fn dispatch_random_tick(
        &mut self,
        _id: u8,
        x: i32,
        y: i32,
        z: i32,
        _selection: usize,
        rng: &mut beta_core::java_random::JavaRandom,
    ) -> Result<(), Self::Error> {
        match beta_core::random_block_runtime::tick_selected(self, (x, y, z), rng)? {
            beta_core::random_block_runtime::Dispatch::Fluid(_) => {
                self.fluid_selections += 1;
            }
            beta_core::random_block_runtime::Dispatch::Unsupported(_) => {
                self.unsupported_selections += 1;
            }
            beta_core::random_block_runtime::Dispatch::Handled
            | beta_core::random_block_runtime::Dispatch::IncompleteNeighborhood => {}
        }
        Ok(())
    }
}

impl tick_runtime::TickWorld for ViewerTickWorld<'_> {
    fn area_loaded(&self, position: (i32, i32, i32), radius: i32) -> bool {
        scene_area_loaded(self.scene, position, radius)
    }

    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.loaded_chunk(chunk_x, chunk_z)
    }

    fn queue_schedule(&mut self, request: tick_runtime::ScheduleRequest) {
        self.pending.push(request);
    }

    fn take_pending_schedules(&mut self) -> Vec<tick_runtime::ScheduleRequest> {
        std::mem::take(&mut self.pending)
    }

    fn colliders_in(
        &self,
        area: beta_core::geometry::Aabb,
    ) -> Result<Vec<beta_core::geometry::Aabb>, String> {
        self.colliders
            .colliders_in(area)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn depth(device: &wgpu::Device, size: PhysicalSize<u32>) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth buffer"),
            size: wgpu::Extent3d {
                width: size.width.max(1),
                height: size.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
/// Build the bounded player save state from live viewer state. The
/// controller position is the feet point; the saved `Pos` is the eye point
/// (`feet.y + (double) 1.62f`, exactly as native `sn.d` writes it).
fn viewer_player_save_state(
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
fn verify_source_pins(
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
fn parse_region_coords(name: &str) -> Option<(i32, i32)> {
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

#[cfg(test)]
mod viewer_save_tests {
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
    fn save_disposable_copy(&mut self) {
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

    /// Log a skipped random pass once per skip streak (the 20 Hz loop
    /// would otherwise repeat the same warning every tick) and reset the
    /// streak when a full pass runs.
    fn note_random_report(&mut self, report: &tick_runtime::TickReport) {
        match report.random {
            tick_runtime::RandomReport::SkippedUnloaded { chunk_x, chunk_z }
                if !self.tick_random_skip_logged =>
            {
                log_warn!(
                    "viewer.ticks",
                    "random tick pass skipped: active chunk ({chunk_x},{chunk_z}) is not loaded; scheduled pump still ran"
                );
                self.tick_random_skip_logged = true;
            }
            tick_runtime::RandomReport::Completed { .. } => {
                self.tick_random_skip_logged = false;
            }
            _ => {}
        }
    }

    /// Native neighbour scheduling for sand/gravel after a player edit:
    /// schedule a changed sand/gravel cell itself and any sand/gravel
    /// directly above a changed cell (the cell whose support may have
    /// moved). Runs after the edit has been published; queue errors are
    /// logged and never fail the already-applied edit.
    fn schedule_sand_after_edit(&mut self, changed: &[(i32, i32, i32)]) {
        let delay = i32::from(beta_core::sand_fall::native_schedule_delay());
        let mut targets = BTreeSet::new();
        for &(x, y, z) in changed {
            if let Ok(Some(block)) = self.block_scene.block(x, y, z)
                && matches!(block.id, 12 | 13)
            {
                targets.insert(((x, y, z), block.id));
            }
            if let Some(above_y) = y.checked_add(1)
                && let Ok(Some(block)) = self.block_scene.block(x, above_y, z)
                && matches!(block.id, 12 | 13)
            {
                targets.insert(((x, above_y, z), block.id));
            }
        }
        for (position, id) in targets {
            let area_loaded = scene_area_loaded(&self.block_scene, position, 8);
            let world_block = self
                .block_scene
                .block(position.0, position.1, position.2)
                .ok()
                .flatten()
                .map_or(0, |block| block.id);
            if let Err(error) =
                self.tick_runtime
                    .schedule(position, id, delay, area_loaded, world_block)
            {
                log_warn!(
                    "viewer.ticks",
                    "sand schedule after edit at {position:?} rejected: {error}"
                );
            }
        }
    }

    /// One 20 Hz weather and world-clock tick. The accepted
    /// `WeatherState::tick` is driven from persisted level fields; a
    /// transition is logged once, and nothing is written to the save.
    fn tick_weather(&mut self) {
        let before = *self.weather_runtime.state();
        let after = self.weather_runtime.tick();
        let world_time = self.weather_runtime.world_time();
        if before.raining != after.weather.raining {
            log_info!(
                "viewer.weather",
                "rain {} at world_time={world_time}",
                if after.weather.raining {
                    "started"
                } else {
                    "stopped"
                }
            );
        }
        if before.thundering != after.weather.thundering {
            log_info!(
                "viewer.weather",
                "thunder {} at world_time={world_time}",
                if after.weather.thundering {
                    "started"
                } else {
                    "stopped"
                }
            );
        }
    }

    /// One client-player portal contact tick: native `timeInPortal`
    /// accumulation/decay, with `portal.trigger`/`portal.travel` logged as
    /// events. There is no dimension switch.
    fn tick_portal_contact(&mut self) {
        let bbox = self.controller.state.bbox;
        let contact = {
            let block_scene = &self.block_scene;
            portal_runtime::in_portal_contact(bbox, |x, y, z| {
                block_scene
                    .block(x, y, z)
                    .map(|block| block.map(|block| block.id))
            })
        };
        match contact {
            Ok(in_portal) => {
                let tick = self.portal_runtime.tick(in_portal);
                let time_in_portal = self.portal_runtime.time_in_portal();
                for event in tick.events {
                    log_info!(
                        "viewer.portal",
                        "{} time_in_portal={time_in_portal}",
                        event.native_name()
                    );
                }
            }
            Err(error) => log_warn!("viewer.portal", "contact query failed: {error:?}"),
        }
    }

    /// One viewer world tick through the unified runtime: scheduled pump,
    /// falling entities, then the random pass over the player's ±9 chunk
    /// neighbourhood (explicit caller order, not native HashSet order).
    /// The whole pass runs on cloned state and publishes one batch of
    /// edits; the untouched fluid loop keeps its earlier slot in the
    /// frame. A random pass whose active set is not fully loaded is
    /// skipped whole by the runtime and logged via `note_random_report`.
    fn tick_world(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let player_position = self.controller.state.position;
        let player_chunk = (
            split_block_coord(player_position[0].floor() as i32).0,
            split_block_coord(player_position[2].floor() as i32).0,
        );
        let active_chunks = beta_core::random_chunk_tick::active_chunk_candidates(&[player_chunk]);
        let mut next_runtime = self.tick_runtime.clone();
        let mut next_block_scene = self.block_scene.clone();
        let report;
        let changed: Vec<(i32, i32, i32)>;
        let mut decay_drops: Vec<((i32, i32, i32), BlockData)> = Vec::new();
        {
            let mut world = ViewerTickWorld {
                scene: &mut next_block_scene,
                colliders: &self.scene,
                mappings: &self.mappings,
                sky_subtraction: self.sky_subtraction,
                player_position,
                pending: Vec::new(),
                changed: BTreeSet::new(),
                trees_requested: 0,
                tnt_primed: 0,
                lightning_spawned: 0,
                sounds_played: 0,
                fluid_selections: 0,
                unsupported_selections: 0,
            };
            report = next_runtime
                .tick(&mut world, &active_chunks)
                .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
            changed = world.changed.iter().copied().collect();
            for &position in &changed {
                let before = self
                    .block_scene
                    .block(position.0, position.1, position.2)?
                    .ok_or("tick edit target became unloaded")?;
                let after = world
                    .cell(position)
                    .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
                if after.id == 0 && matches!(before.id, 18 | 59) {
                    decay_drops.push((position, before));
                }
            }
            if world.trees_requested > 0
                || world.tnt_primed > 0
                || world.lightning_spawned > 0
                || world.sounds_played > 0
                || world.fluid_selections > 0
                || world.unsupported_selections > 0
            {
                log_debug!(
                    "viewer.ticks",
                    "bounded viewer tick notes: tree_requests={} tnt_primed={} lightning={} cave_sounds={} fluid_selections_skipped={} unsupported_selections={}",
                    world.trees_requested,
                    world.tnt_primed,
                    world.lightning_spawned,
                    world.sounds_played,
                    world.fluid_selections,
                    world.unsupported_selections
                );
            }
        }
        if changed.is_empty() {
            self.tick_runtime = next_runtime;
            self.note_random_report(&report);
            return Ok(());
        }
        // Leaf check-bit marks for leaves removed by this tick, using the
        // same conservative adapter as single natural edits. A failed
        // neighbourhood plan is logged and skipped (the decay callback
        // will re-evaluate the leaf on a later selection) instead of
        // discarding the whole batch.
        let mut next_scene_chunks = self.scene_chunks.clone();
        let mut all_changed = changed.clone();
        for &position in &changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            if before.id == 18 && after.id != 18 {
                match beta_viewer::leaf_mark_runtime::mark_leaves(&next_block_scene, position) {
                    Some(marks) if !marks.is_empty() => {
                        if let Some(marked) = next_block_scene.apply_block_states(&marks)? {
                            all_changed.push(marked.changed);
                            all_changed.extend(marked.additional_changed);
                        }
                    }
                    Some(_) => {}
                    None => log_warn!(
                        "viewer.ticks",
                        "leaf marking skipped at {position:?}: neighbourhood unavailable"
                    ),
                }
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &all_changed)?;
        let mut dirty = BTreeSet::new();
        for &(x, _, z) in &all_changed {
            dirty.insert((split_block_coord(x).0, split_block_coord(z).0));
        }
        for &position in &all_changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            if before.id == after.id {
                continue;
            }
            let relight = next_block_scene.relight(
                position,
                beta_core::block::MAX_RELIGHT_CELLS,
                |block, _metadata| {
                    (
                        beta_core::light::opacity_level(block),
                        beta_core::light::emission_level(block),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("tick relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &all_changed)?;
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.tick_runtime = next_runtime;
        self.note_random_report(&report);
        for (position, before) in decay_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x: position.0,
                    y: position.1,
                    z: position.2,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(position.0) + 0.5,
                        f64::from(position.1) + 0.5,
                        f64::from(position.2) + 0.5,
                    ),
                    kind: if before.id == 59 {
                        beta_core::block::BlockHitKind::Wheat
                    } else {
                        beta_core::block::BlockHitKind::FullCube
                    },
                    id: before.id,
                    metadata: before.metadata,
                },
                None,
            );
        }
        for &(position, id) in &report.falling_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x: position.0,
                    y: position.1,
                    z: position.2,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(position.0) + 0.5,
                        f64::from(position.1) + 0.5,
                        f64::from(position.2) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::FullCube,
                    id,
                    metadata: 0,
                },
                None,
            );
        }
        self.aimed_hit = None;
        Ok(())
    }

    fn publish_natural_block(
        &mut self,
        position: (i32, i32, i32),
        id: u8,
        metadata: u8,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let current = self
            .block_scene
            .block(position.0, position.1, position.2)?
            .ok_or("natural tick targeted an unloaded cell")?;
        if current.id == id && current.metadata == metadata {
            return Ok(());
        }
        let mut next_block_scene = self.block_scene.clone();
        let mut next = current;
        next.id = id;
        next.metadata = metadata;
        let mut edit = next_block_scene
            .apply_block_states(&[(position, next)])?
            .ok_or("natural tick did not change its target")?;
        if current.id == 18 && id != 18 {
            let marks = beta_viewer::leaf_mark_runtime::mark_leaves(&next_block_scene, position)
                .ok_or("leaf-mark neighborhood could not be inspected")?;
            if let Some(marked) = next_block_scene.apply_block_states(&marks)? {
                edit.additional_changed.push(marked.changed);
                edit.additional_changed.extend(marked.additional_changed);
                edit.dirty_chunks.extend(marked.dirty_chunks);
            }
        }
        let mut next_scene_chunks = self.scene_chunks.clone();
        let changed: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let mut dirty = edit.dirty_chunks;
        for changed in changed
            .iter()
            .filter(|&&changed| current.id != id && changed == position)
        {
            let relight = next_block_scene.relight(
                *changed,
                beta_core::block::MAX_RELIGHT_CELLS,
                |block, _metadata| {
                    (
                        beta_core::light::opacity_level(block),
                        beta_core::light::emission_level(block),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("natural relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.aimed_hit = None;
        Ok(())
    }

    /// One 50 ms redstone step (REDSTONE-001-A03): pump the separate
    /// redstone queue at this runtime's own world time and poll the
    /// pressure plates under the player, then publish the outcome.
    /// Called from `frame` after the fluid steps and before the unified
    /// grass/random tick.
    fn tick_redstone(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let outcome = self
            .redstone_runtime
            .tick(&self.block_scene, Some(self.controller.state.bbox))
            .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
        if !outcome.spawns.is_empty()
            || !outcome.fx.is_empty()
            || !outcome.sounds.is_empty()
            || outcome.pump_processed > 0
        {
            // Side effects stay recorded, not played: the viewer has no
            // redstone sound/particle wiring yet (A03 limitation).
            log_debug!(
                "viewer.redstone",
                "pump processed={} remaining={} spawns={} fx={} sounds={} events={}",
                outcome.pump_processed,
                outcome.pump_remaining,
                outcome.spawns.len(),
                outcome.fx.len(),
                outcome.sounds.len(),
                outcome.events.len()
            );
        }
        self.publish_redstone_outcome(outcome)
    }

    /// Publish one redstone transaction atomically: the adapter's
    /// working clone (a clone of the published `BlockScene` plus this
    /// transaction's id/meta writes) becomes the published scene, its
    /// changed cells go through the existing dirty-chunk/mesh path, and
    /// every cell whose **id** changed is relit — that covers the
    /// required redstone torch 75<->76 toggle (emission 0 <-> 7) and
    /// repeater 93<->94 (emission 0 <-> 9). A transaction that changed
    /// no cell publishes nothing.
    fn publish_redstone_outcome(
        &mut self,
        outcome: redstone_runtime::RedstoneOutcome,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if outcome.changed.is_empty() {
            return Ok(());
        }
        let mut next_block_scene = outcome.scene;
        let changed = outcome.changed;
        let mut next_scene_chunks = self.scene_chunks.clone();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let mut dirty: std::collections::BTreeSet<(i32, i32)> = changed
            .iter()
            .map(|&(x, _, z)| (split_block_coord(x).0, split_block_coord(z).0))
            .collect();
        for &position in &changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("redstone edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("redstone edit target became unloaded")?;
            if before.id == after.id {
                continue;
            }
            let relight = next_block_scene.relight(
                position,
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("redstone relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)
    }

    /// Publish one handled activation click (lever/button/repeater/
    /// dispenser/door) as a `BlockEdit`. A click that changed no cell
    /// — the iron door no-op — reports handled without a rebuild.
    fn redstone_click_edit(
        &mut self,
        hit: BlockHit,
        outcome: redstone_runtime::RedstoneOutcome,
    ) -> Result<BlockEdit, Box<dyn std::error::Error>> {
        let position = (hit.x, hit.y, hit.z);
        let changed = outcome.changed.clone();
        if changed.is_empty() {
            self.target_status = format!(
                "redstone click at ({},{},{}) handled; nothing changed",
                hit.x, hit.y, hit.z
            );
            self.aimed_hit = None;
            return Ok(BlockEdit {
                changed: position,
                additional_changed: Vec::new(),
                dirty_chunks: Vec::new(),
                revision: 0,
            });
        }
        let dirty: std::collections::BTreeSet<(i32, i32)> = changed
            .iter()
            .map(|&(x, _, z)| (split_block_coord(x).0, split_block_coord(z).0))
            .collect();
        self.publish_redstone_outcome(outcome)?;
        let mut changed = changed.into_iter();
        let edit = BlockEdit {
            changed: changed.next().unwrap_or(position),
            additional_changed: changed.collect(),
            dirty_chunks: dirty.into_iter().collect(),
            revision: 0,
        };
        self.target_status = format!(
            "redstone click at ({},{},{}); {} cell(s) published",
            hit.x,
            hit.y,
            hit.z,
            1 + edit.additional_changed.len()
        );
        self.aimed_hit = None;
        Ok(edit)
    }

    fn fluid_step_cells(&self) -> BTreeMap<FluidPos, FluidCell> {
        let next_time = self.fluid_runtime.world_time().saturating_add(1);
        let mut positions = std::collections::BTreeSet::new();
        for tick in self.fluid_runtime.queue() {
            if tick.due_time > next_time {
                break;
            }
            for y in tick.position.1.saturating_sub(2)..=tick.position.1.saturating_add(1) {
                for z in tick.position.2.saturating_sub(2)..=tick.position.2.saturating_add(2) {
                    for x in tick.position.0.saturating_sub(2)..=tick.position.0.saturating_add(2) {
                        positions.insert((x, y, z));
                    }
                }
            }
        }
        positions
            .into_iter()
            .map(|position @ (x, y, z)| {
                let cell = match self.block_scene.block(x, y, z) {
                    Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                        id: block.id,
                        metadata: block.metadata,
                    }),
                    Ok(None) | Err(_) => FluidCell::Unloaded,
                };
                (position, cell)
            })
            .collect()
    }

    fn fluid_seed_cells(
        &self,
        action: CapturedFluidSeedAction,
    ) -> Result<BTreeMap<FluidPos, FluidCell>, beta_core::fluids::FluidError> {
        let positions = match action {
            CapturedFluidSeedAction::PlaceFlowing { position, .. } => vec![position],
            CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify { position } => {
                let source = (
                    position
                        .0
                        .checked_sub(1)
                        .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                    position.1,
                    position.2,
                );
                let support = (
                    source.0,
                    source
                        .1
                        .checked_sub(1)
                        .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                    source.2,
                );
                vec![position, source, support]
            }
            CapturedFluidSeedAction::RemoveSourceSupportAndNotify { position } => {
                vec![
                    position,
                    (
                        position.0,
                        position
                            .1
                            .checked_add(1)
                            .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                        position.2,
                    ),
                ]
            }
        };
        Ok(positions
            .into_iter()
            .map(|position @ (x, y, z)| {
                let cell = match self.block_scene.block(x, y, z) {
                    Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                        id: block.id,
                        metadata: block.metadata,
                    }),
                    Ok(None) | Err(_) => FluidCell::Unloaded,
                };
                (position, cell)
            })
            .collect())
    }

    fn tick_fluid(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let cells = self.fluid_step_cells();
        let mut next_runtime = self.fluid_runtime.clone();
        let result = next_runtime.step(cells.clone())?;
        let mut changed = changed_positions(&result.events);
        changed.extend(cells.iter().filter_map(|(position, before)| {
            (result.cells.get(position) != Some(before)).then_some(*position)
        }));
        if !changed.is_empty() {
            self.publish_fluid_result(&result, &changed)?;
        }
        self.fluid_runtime = next_runtime;
        Ok(())
    }

    fn publish_fluid_result(
        &mut self,
        result: &FluidTickResult,
        changed: &std::collections::BTreeSet<FluidPos>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut next_scene_chunks = self.scene_chunks.clone();
        for &(x, y, z) in changed {
            let FluidCell::Loaded(block) = result.cells[&(x, y, z)] else {
                return Err("fluid transition returned an unloaded edited cell".into());
            };
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            let chunk = next_scene_chunks
                .iter_mut()
                .find(|chunk| chunk.x == cx && chunk.z == cz)
                .ok_or("fluid edit targeted a chunk outside the loaded scene")?;
            let mut state = chunk.data.get(lx, y as u8, lz)?;
            state.id = block.id;
            state.metadata = block.metadata;
            chunk.data.set(lx, y as u8, lz, state)?;
        }
        let bounds = self.block_scene.bounds();
        let mut next_block_scene = BlockScene::new(
            BlockSceneBounds::new(
                bounds.min_chunk_x,
                bounds.min_chunk_z,
                bounds.width,
                bounds.depth,
            )?,
            next_scene_chunks
                .iter()
                .map(|chunk| BlockSceneChunk {
                    x: chunk.x,
                    z: chunk.z,
                    data: chunk.data.clone(),
                })
                .collect(),
        )?;
        let mut dirty = std::collections::BTreeSet::new();
        for &(x, y, z) in changed {
            let relight = next_block_scene.relight(
                (x, y, z),
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((lx_world, ly, lz_world), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(lx_world);
                let (cz, lz) = split_block_coord(lz_world);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|candidate| candidate.x == cx && candidate.z == cz)
                    .ok_or("fluid relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, ly as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, ly as u8, lz, state)?;
            }
            // Mesh fluid corners sample diagonal neighbors. Expand only at a
            // touched chunk edge, matching BlockScene edit dirty semantics.
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            dirty.insert((cx, cz));
            let dxs: &[i32] = match lx {
                0 => &[-1, 0],
                15 => &[0, 1],
                _ => &[0],
            };
            let dzs: &[i32] = match lz {
                0 => &[-1, 0],
                15 => &[0, 1],
                _ => &[0],
            };
            for dx in dxs {
                for dz in dzs {
                    if next_scene_chunks
                        .iter()
                        .any(|chunk| chunk.x == cx + dx && chunk.z == cz + dz)
                    {
                        dirty.insert((cx + dx, cz + dz));
                    }
                }
            }
        }
        // Relighting mutates candidate block-scene state; mirror it into view
        // chunks before preparing any replacement meshes or GPU buffers.
        for ((x, y, z), state) in changed.iter().filter_map(|&(x, y, z)| {
            next_block_scene
                .block(x, y, z)
                .ok()
                .flatten()
                .map(|state| ((x, y, z), state))
        }) {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            let chunk = next_scene_chunks
                .iter_mut()
                .find(|chunk| chunk.x == cx && chunk.z == cz)
                .ok_or("water result chunk disappeared")?;
            chunk.data.set(lx, y as u8, lz, state)?;
        }
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.aimed_hit = None;
        Ok(())
    }

    fn update_aimed_target(&mut self) {
        let direction = self.camera.forward();
        let origin = self.camera.position;
        let start = beta_core::geometry::Vec3::new(
            f64::from(origin.x),
            f64::from(origin.y),
            f64::from(origin.z),
        );
        let end = start.add_xyz(
            f64::from(direction.x) * beta_core::block::BLOCK_REACH,
            f64::from(direction.y) * beta_core::block::BLOCK_REACH,
            f64::from(direction.z) * beta_core::block::BLOCK_REACH,
        );
        let mappings = &self.mappings;
        let shapes = |id, metadata| interaction_shape(mappings, id, metadata);
        match self
            .block_scene
            .raycast_segment_with_shapes(start, end, false, &shapes)
        {
            Ok(RayResult::Hit(hit)) => {
                self.target_status = format!(
                    "target {} at ({},{},{}) face {}",
                    hit.id, hit.x, hit.y, hit.z, hit.face
                );
                self.aimed_hit = Some(hit);
            }
            Ok(RayResult::Unsupported(block)) => {
                self.target_status = format!(
                    "unsupported {} at ({},{},{})",
                    block.id, block.x, block.y, block.z
                );
                self.aimed_hit = None;
            }
            Ok(RayResult::Unloaded { x, y, z }) => {
                self.target_status = format!("unloaded target at ({x},{y},{z})");
                self.aimed_hit = None;
            }
            Ok(RayResult::Miss) => {
                self.target_status = "no target".to_owned();
                self.aimed_hit = None;
            }
            Err(error) => {
                self.target_status = format!("targeting error: {error}");
                self.aimed_hit = None;
            }
        }
        if let Some(window) = &self.window {
            window.set_title(&format!(
                "Beta 1.7.3 sandbox — LMB break / RMB place | {} | {}",
                self.target_status, HUD_NOTICE
            ));
        }
    }

    fn rebuild_dirty_chunks(
        &mut self,
        dirty: &[(i32, i32)],
        next_block_scene: BlockScene,
        next_scene_chunks: Vec<SceneChunk>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let trace = std::env::var_os("BETA_TRACE_EDIT_TIMING").is_some();
        let rebuild_start = trace.then(Instant::now);
        let dirty_start = trace.then(Instant::now);
        let dirty_sections = dirty_sections_between(&self.scene_chunks, &next_scene_chunks)?;
        let opaque_dirty_chunks: std::collections::BTreeSet<_> =
            dirty_sections.iter().map(|&(x, z, _)| (x, z)).collect();
        let dirty_diff_ms = dirty_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let mut next_scene = self.scene.clone();
        for chunk in &next_scene_chunks {
            let changed = self
                .scene_chunks
                .iter()
                .find(|before| before.x == chunk.x && before.z == chunk.z)
                .is_none_or(|before| before.data != chunk.data);
            if changed || dirty.contains(&(chunk.x, chunk.z)) {
                next_scene.replace_chunk(chunk.clone())?;
            }
        }
        let mut section_replacements = SectionMeshReplacements::new();
        let mut fluid_replacements = Vec::with_capacity(dirty.len());
        let scene = &next_scene;
        let mesh_start = trace.then(Instant::now);
        let mut opaque_mesh_ms = 0.0;
        let mut fluid_mesh_ms = 0.0;
        for &(x, z, section_y) in &dirty_sections {
            let opaque_start = trace.then(Instant::now);
            let mesh = scene.mesh_section_with_tint_and_emission(
                beta_view::MeshLimits::default(),
                (x, z),
                section_y,
                |id, metadata, block_x, block_z| {
                    self.climate_cache
                        .tint(&self.color_maps, id, metadata, block_x, block_z)
                },
                beta_core::light::emission_level,
            )?;
            if let Some(start) = opaque_start {
                opaque_mesh_ms += start.elapsed().as_secs_f64() * 1_000.0;
            }
            if mesh.vertices.is_empty() && mesh.unsupported_blocks == 0 {
                section_replacements.insert((x, z, section_y), None);
            } else {
                section_replacements.insert((x, z, section_y), Some(mesh));
            }
        }
        let validation_start = trace.then(Instant::now);
        validate_section_mesh_limits(
            &self.section_meshes,
            &section_replacements,
            &opaque_dirty_chunks,
            beta_view::MeshLimits::default(),
        )?;
        let section_validate_ms =
            validation_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        for &(x, z) in dirty {
            let selected = [(x, z)];
            let fluid_start = trace.then(Instant::now);
            let fluid = scene.fluid_mesh_chunks(beta_view::MeshLimits::default(), &selected)?;
            if let Some(start) = fluid_start {
                fluid_mesh_ms += start.elapsed().as_secs_f64() * 1_000.0;
            }
            let fluid = (!fluid.vertices.is_empty()).then_some(fluid);
            fluid_replacements.push(((x, z), fluid));
        }
        let fluid_changed = fluid_cache_changed(&self.chunk_fluid_meshes, &fluid_replacements);
        let next_fluid_mesh = fluid_changed.then(|| {
            join_fluid_cache_with_updates(&self.chunk_fluid_meshes, dirty, &fluid_replacements)
        });
        let mesh_ms = mesh_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let upload_start = trace.then(Instant::now);
        self.upload_dirty_meshes(&section_replacements, next_fluid_mesh.as_ref())?;
        let upload_ms = upload_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        for (key, mesh) in fluid_replacements {
            if let Some(mesh) = mesh {
                self.chunk_fluid_meshes.insert(key, mesh);
            } else {
                self.chunk_fluid_meshes.remove(&key);
            }
        }
        for (key, mesh) in section_replacements {
            if let Some(mesh) = mesh {
                self.section_meshes.insert(key, mesh);
            } else {
                self.section_meshes.remove(&key);
            }
        }
        // Prepare the portal pass from the next scene before publishing any
        // of the edit, so a failure leaves the current state untouched.
        let prepared_portal = self.prepare_portal_meshes(&next_scene, dirty)?;
        self.scene = next_scene;
        self.scene_chunks = next_scene_chunks;
        self.block_scene = next_block_scene;
        self.publish_portal_meshes(prepared_portal);
        (self.visible_faces, self.unsupported_blocks) = section_mesh_stats(&self.section_meshes);
        if let Some(mesh) = next_fluid_mesh {
            self.fluid_mesh = mesh;
        }
        if let (
            Some(start),
            Some(mesh_ms),
            Some(upload_ms),
            Some(dirty_diff_ms),
            Some(section_validate_ms),
        ) = (
            rebuild_start,
            mesh_ms,
            upload_ms,
            dirty_diff_ms,
            section_validate_ms,
        ) {
            log_debug!(
                "viewer.edit",
                "timing rebuild_ms={:.3} dirty_diff_ms={dirty_diff_ms:.3} section_validate_ms={section_validate_ms:.3} mesh_and_fluid_ms={mesh_ms:.3} opaque_section_mesh_ms={opaque_mesh_ms:.3} fluid_mesh_ms={fluid_mesh_ms:.3} gpu_prepare_ms={upload_ms:.3} dirty_chunks={} dirty_sections={}",
                start.elapsed().as_secs_f64() * 1_000.0,
                dirty.len(),
                dirty_sections.len()
            );
        }
        Ok(())
    }

    /// Rebuilds portal geometry only for dirty chunks. Portal blocks are
    /// static in this viewer (no placement/mining path), so cross-chunk
    /// neighbour edits are not a case that can occur here; the dirty chunk
    /// itself is rescanned. Returns `None` when nothing changed.
    fn prepare_portal_meshes(
        &self,
        scene: &Scene,
        dirty: &[(i32, i32)],
    ) -> Result<Option<PreparedPortal>, Box<dyn std::error::Error>> {
        let mut cache = self.chunk_portal_meshes.clone();
        let mut changed = false;
        for &(x, z) in dirty {
            let mesh = scene.portal_mesh_chunks(beta_view::MeshLimits::default(), &[(x, z)])?;
            let replacement = (!mesh.vertices.is_empty()).then_some(mesh);
            if cache.get(&(x, z)) != replacement.as_ref() {
                changed = true;
                if let Some(mesh) = replacement {
                    cache.insert((x, z), mesh);
                } else {
                    cache.remove(&(x, z));
                }
            }
        }
        if !changed {
            return Ok(None);
        }
        let vertices = join_portal_cache(&cache, self.sky_subtraction, self.light_dimension)?;
        let gpu = match self.gpu.as_ref() {
            Some(gpu) => Some(prepare_portal_gpu_buffer(&gpu.device, &vertices)?),
            None => None,
        };
        Ok(Some(PreparedPortal {
            cache,
            vertices,
            gpu,
        }))
    }

    fn publish_portal_meshes(&mut self, prepared: Option<PreparedPortal>) {
        let Some(prepared) = prepared else {
            return;
        };
        self.chunk_portal_meshes = prepared.cache;
        self.portal_vertices = prepared.vertices;
        if let Some((vertex, count)) = prepared.gpu {
            let gpu = self
                .gpu
                .as_mut()
                .expect("portal GPU prepared only when present");
            gpu.portal_vertex = vertex;
            gpu.portal_vertex_count = count;
        }
    }

    fn upload_dirty_meshes(
        &mut self,
        replacements: &SectionMeshReplacements,
        fluid_mesh: Option<&FluidMesh>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(());
        };
        // Prepare all replacement GPU data first. Any fallible mesh/layout
        // validation leaves the currently published GPU state untouched.
        let mut prepared_sections = Vec::with_capacity(replacements.len());
        for (key, mesh) in replacements {
            let prepared = if let Some(mesh) = mesh.as_ref().filter(|mesh| !mesh.indices.is_empty())
            {
                Some(create_gpu_section_mesh(
                    &gpu.device,
                    mesh,
                    self.sky_subtraction,
                    self.light_dimension,
                    gpu.terrain_mipmapped,
                )?)
            } else {
                None
            };
            prepared_sections.push((*key, prepared));
        }
        let fluid_buffers = fluid_mesh
            .map(|mesh| prepare_fluid_gpu_buffers(&gpu.device, &mesh.vertices))
            .transpose()?;

        for (key, mesh) in prepared_sections {
            if let Some(mesh) = mesh {
                gpu.section_meshes.insert(key, mesh);
            } else {
                gpu.section_meshes.remove(&key);
            }
        }
        // Assign the validated fluid buffers as one coherent set after both
        // replacements have been created successfully.
        if let Some((fluid_vertex, fluid_index, fluid_vertex_count)) = fluid_buffers {
            gpu.fluid_vertex = fluid_vertex;
            gpu.fluid_index = fluid_index;
            gpu.fluid_vertex_count = fluid_vertex_count;
            gpu.fluid_index_count = 0;
        }
        Ok(())
    }

    fn mining_increment(&self, hit: BlockHit) -> Option<f32> {
        let item = self.inventory.selected_stack().map(|stack| stack.id());
        let props = beta_core::mining::properties(hit.id, item)?;
        let submerged = !self.controller.debug_flight
            && drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                self.block_scene.block(x, y, z).ok().flatten()
            })
            .unwrap_or(false);
        let on_ground = self.controller.debug_flight || self.controller.state.on_ground;
        Some(beta_core::mining::progress_per_tick(
            props, submerged, on_ground,
        ))
    }

    fn interact(&mut self, breaking: bool) -> Result<BlockEdit, Box<dyn std::error::Error>> {
        let trace = std::env::var_os("BETA_TRACE_EDIT_TIMING").is_some();
        let edit_start = trace.then(Instant::now);
        self.update_aimed_target();
        let hit = self.aimed_hit.ok_or("aim at a supported full cube")?;
        // REDSTONE-001-A03: activation clicks (lever 69, button 77,
        // repeater 93/94, dispenser 23, wooden door 64, iron door 71)
        // go through the separate redstone runtime — native `uu.a` in
        // the accepted core — instead of item use or block placement.
        // The runtime owns the iron-door handled no-op (never an error)
        // and the wooden-door rule that power takes precedence over the
        // click at the next neighbour change. Only when it reports the
        // click as unhandled does the pre-existing local path below run.
        if !breaking && matches!(hit.id, 64 | 71 | 69 | 77 | 93 | 94 | 23) {
            let outcome = self
                .redstone_runtime
                .activate(
                    &self.block_scene,
                    (hit.x, hit.y, hit.z),
                    Some(self.controller.state.bbox),
                )
                .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
            if outcome.handled {
                return self.redstone_click_edit(hit, outcome);
            }
        }
        let mappings = &self.mappings;
        let supported = |id, metadata| {
            mappings.iter().any(|mapping| {
                mapping.key.id == id
                    && mapping.key.metadata == metadata
                    && mapping.is_renderable_cube()
            })
        };
        let mut next_block_scene = self.block_scene.clone();
        let door = !breaking && matches!(hit.id, 64 | 71);
        let hoe = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && (290..=294).contains(&stack.id())
        {
            let above = self
                .block_scene
                .block(hit.x, hit.y + 1, hit.z)?
                .ok_or("hoe target has no loaded block above")?;
            Some(
                hoe_runtime::hoe_result(stack, hit.id, above.id, hit.face)
                    .ok_or("hoe cannot till this block in the supported scene")?,
            )
        } else {
            None
        };
        let planting = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && stack.id() == 295
        {
            let above = self
                .block_scene
                .block(hit.x, hit.y + 1, hit.z)?
                .ok_or("seed target has no loaded block above")?;
            Some(
                seed_runtime::planting_result(stack, hit.id, above.id, hit.face)
                    .ok_or("seeds require the top of farmland with air above")?,
            )
        } else {
            None
        };
        let sapling = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && stack.id() == 6
        {
            let clicked = self
                .block_scene
                .block(hit.x, hit.y, hit.z)?
                .ok_or("sapling support click is outside the loaded scene")?;
            if clicked.id != hit.id || clicked.metadata != hit.metadata {
                return Err("sapling support click changed".into());
            }
            let (dx, dy, dz) = match hit.face {
                0 => (0, -1, 0),
                1 => (0, 1, 0),
                2 => (0, 0, -1),
                3 => (0, 0, 1),
                4 => (-1, 0, 0),
                5 => (1, 0, 0),
                _ => return Err("unsupported sapling placement face".into()),
            };
            let position = (
                hit.x.checked_add(dx).ok_or("sapling x overflow")?,
                hit.y.checked_add(dy).ok_or("sapling y overflow")?,
                hit.z.checked_add(dz).ok_or("sapling z overflow")?,
            );
            let target = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("sapling target is outside the loaded scene")?;
            let support_y = position
                .1
                .checked_sub(1)
                .ok_or("sapling support y overflow")?;
            let support = self
                .block_scene
                .block(position.0, support_y, position.2)?
                .ok_or("sapling support is outside the loaded scene")?;
            let (metadata, remaining) =
                beta_viewer::sapling_placement::placement_result(stack, target.id, support.id)
                    .ok_or("sapling requires air above grass, dirt or farmland")?;
            Some((position, metadata, remaining))
        } else {
            None
        };
        let torch = !breaking
            && !door
            && hoe.is_none()
            && planting.is_none()
            && sapling.is_none()
            && self
                .inventory
                .selected_stack()
                .is_some_and(|stack| stack.id() == 50);
        let placement = if !breaking
            && !door
            && !torch
            && hoe.is_none()
            && planting.is_none()
            && sapling.is_none()
        {
            Some(
                placement_runtime::selected_block(&self.inventory)
                    .ok_or("selected item is not a supported placeable block")?,
            )
        } else {
            None
        };
        let mut edit = if breaking && matches!(hit.id, 64 | 71) {
            let clicked_pos = (hit.x, hit.y, hit.z);
            let other_y = if hit.metadata & 8 != 0 {
                hit.y.checked_sub(1)
            } else {
                hit.y.checked_add(1)
            }
            .ok_or("door neighbor coordinate overflow")?;
            let other_pos = (hit.x, other_y, hit.z);
            let clicked = next_block_scene
                .block(clicked_pos.0, clicked_pos.1, clicked_pos.2)?
                .ok_or("door target is unloaded")?;
            if clicked.id != hit.id || clicked.metadata != hit.metadata {
                return Err("door target changed".into());
            }
            let other = next_block_scene
                .block(other_pos.0, other_pos.1, other_pos.2)?
                .ok_or("door neighbor is unloaded")?;
            let (air, adjacent) = door_runtime::destroy(clicked, Some(other));
            let mut updates = vec![(clicked_pos, air)];
            if let Some(state) = adjacent
                && state != other
            {
                updates.push((other_pos, state));
            }
            next_block_scene
                .apply_block_states(&updates)?
                .ok_or("door was not changed")?
        } else if breaking {
            next_block_scene.break_block(hit, &supported)?
        } else if door {
            let lower_y = if hit.metadata & 8 != 0 {
                hit.y
                    .checked_sub(1)
                    .ok_or("door lower coordinate overflow")?
            } else {
                hit.y
            };
            let upper_y = lower_y
                .checked_add(1)
                .ok_or("door upper coordinate overflow")?;
            let lower_pos = (hit.x, lower_y, hit.z);
            let upper_pos = (hit.x, upper_y, hit.z);
            let lower = next_block_scene
                .block(lower_pos.0, lower_pos.1, lower_pos.2)?
                .ok_or("door lower half is unloaded")?;
            let upper = next_block_scene
                .block(upper_pos.0, upper_pos.1, upper_pos.2)?
                .ok_or("door upper half is unloaded")?;
            let (new_lower, new_upper) =
                door_runtime::activate(hit.id, hit.metadata & 8 != 0, Some(lower), Some(upper));
            let mut updates = Vec::new();
            if let Some(block) = new_lower
                && block != lower
            {
                updates.push((lower_pos, block));
            }
            if let Some(block) = new_upper
                && block != upper
            {
                updates.push((upper_pos, block));
            }
            next_block_scene
                .apply_block_states(&updates)?
                .ok_or("door was not changed")?
        } else if let Some((position, metadata, _)) = sapling {
            let mut target = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("sapling target is outside the loaded scene")?;
            target.id = 6;
            target.metadata = metadata;
            next_block_scene
                .apply_block_states(&[(position, target)])?
                .ok_or("sapling target was not changed")?
        } else if planting.is_some() {
            let position = (hit.x, hit.y + 1, hit.z);
            let mut target = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("seed target is outside the loaded scene")?;
            target.id = 59;
            target.metadata = 0;
            next_block_scene
                .apply_block_states(&[(position, target)])?
                .ok_or("seed target was not changed")?
        } else if hoe.is_some() {
            let mut target = next_block_scene
                .block(hit.x, hit.y, hit.z)?
                .ok_or("hoe target is outside the loaded scene")?;
            target.id = 60;
            target.metadata = 0;
            next_block_scene
                .apply_block_states(&[((hit.x, hit.y, hit.z), target)])?
                .ok_or("hoe target was not changed")?
        } else if torch {
            next_block_scene.place_torch_from_hit(hit, &supported)?
        } else if hit.id == 31 && hit.metadata == 0 {
            let (id, metadata) = placement.ok_or("missing selected block")?;
            next_block_scene.place_from_tallgrass_hit(hit, id, metadata)?
        } else {
            let (id, metadata) = placement.ok_or("missing selected block")?;
            next_block_scene.place_block(hit, id, metadata, &supported)?
        };
        let leaf_marks = match (breaking, hit.id) {
            (true, 17) => log_runtime::mark_leaves(&next_block_scene, (hit.x, hit.y, hit.z))
                .ok_or("log leaf-mark neighborhood could not be inspected")?,
            (true, 18) => beta_viewer::leaf_mark_runtime::mark_leaves(
                &next_block_scene,
                (hit.x, hit.y, hit.z),
            )
            .ok_or("leaf-mark neighborhood could not be inspected")?,
            _ => Vec::new(),
        };
        let leaf_metadata_changes: std::collections::BTreeSet<_> =
            leaf_marks.iter().map(|(pos, _)| *pos).collect();
        if let Some(marked) = next_block_scene.apply_block_states(&leaf_marks)? {
            edit.additional_changed.push(marked.changed);
            edit.additional_changed.extend(marked.additional_changed);
            edit.dirty_chunks.extend(marked.dirty_chunks);
            edit.dirty_chunks.sort_unstable();
            edit.dirty_chunks.dedup();
        }
        // The original farmland neighbor callback checks the material directly
        // above it. Apply its observed conversion before plant-support checks.
        let mut covered = BTreeMap::new();
        for &(x, y, z) in std::iter::once(&edit.changed).chain(&edit.additional_changed) {
            if let Some(below_y) = y.checked_sub(1)
                && let Some(Some(state)) =
                    farmland_cover_runtime::cover_edit(&next_block_scene, (x, below_y, z))
            {
                covered.insert((x, below_y, z), state);
            }
        }
        let covered: Vec<_> = covered.into_iter().collect();
        if let Some(converted) = next_block_scene.apply_block_states(&covered)? {
            edit.additional_changed.push(converted.changed);
            edit.additional_changed.extend(converted.additional_changed);
            edit.dirty_chunks.extend(converted.dirty_chunks);
            edit.dirty_chunks.sort_unstable();
            edit.dirty_chunks.dedup();
        }
        let changed_for_neighbors: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        let support_sapling_drops =
            saplings_losing_support(&self.block_scene, &next_block_scene, &changed_for_neighbors)?;
        if !support_sapling_drops.is_empty() {
            let updates = support_sapling_drops
                .iter()
                .map(|&(position, _)| {
                    let mut air = next_block_scene
                        .block(position.0, position.1, position.2)?
                        .ok_or("sapling became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            if let Some(removed) = next_block_scene.apply_block_states(&updates)? {
                edit.additional_changed.push(removed.changed);
                edit.additional_changed.extend(removed.additional_changed);
                edit.dirty_chunks.extend(removed.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
            }
        }
        let support_crop_drops =
            crops_losing_support(&self.block_scene, &next_block_scene, &changed_for_neighbors)?;
        if !support_crop_drops.is_empty() {
            let updates = support_crop_drops
                .iter()
                .map(|&(position, _)| {
                    let mut air = next_block_scene
                        .block(position.0, position.1, position.2)?
                        .ok_or("crop became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            if let Some(removed) = next_block_scene.apply_block_states(&updates)? {
                edit.additional_changed.push(removed.changed);
                edit.additional_changed.extend(removed.additional_changed);
                edit.dirty_chunks.extend(removed.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
            }
        }
        let unsupported_torches = next_block_scene.torches_losing_support(
            &self.block_scene,
            &changed_for_neighbors,
            &supported,
        )?;
        let mut support_torch_drops = Vec::new();
        if !unsupported_torches.is_empty() {
            let torch_updates: Vec<_> = unsupported_torches
                .iter()
                .map(|&position @ (x, y, z)| {
                    let mut air = next_block_scene
                        .block(x, y, z)?
                        .ok_or("torch candidate became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<_, Box<dyn std::error::Error>>>()?;
            if let Some(torch_edit) = next_block_scene.apply_block_states(&torch_updates)? {
                edit.additional_changed.push(torch_edit.changed);
                edit.additional_changed
                    .extend(torch_edit.additional_changed);
                edit.dirty_chunks.extend(torch_edit.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
                support_torch_drops = unsupported_torches;
            }
        }
        let (x, y, z) = edit.changed;
        let before_changed = self.block_scene.block(x, y, z)?;
        let mut relight_dirty_chunks = Vec::new();
        let mut relight_updates = Vec::new();
        let relight_start = trace.then(Instant::now);
        for &changed in std::iter::once(&edit.changed).chain(&edit.additional_changed) {
            if leaf_metadata_changes.contains(&changed) {
                continue;
            }
            let relight = next_block_scene.relight(
                changed,
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    let emission = beta_core::light::emission_level(id);
                    (beta_core::light::opacity_level(id), emission)
                },
            )?;
            relight_dirty_chunks.extend(relight.dirty_chunks);
            relight_updates.extend(relight.light_updates);
        }
        let relight_ms = relight_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let mut dirty_chunks = dirty_chunk_union(&edit.dirty_chunks, &relight_dirty_chunks);
        let mut next_scene_chunks = self.scene_chunks.clone();
        let changed_cells: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed_cells)?;
        for &((lx_world, ly, lz_world), block_light, sky_light) in &relight_updates {
            let (cx, lx) = split_block_coord(lx_world);
            let (cz, lz) = split_block_coord(lz_world);
            let target = next_scene_chunks
                .iter_mut()
                .find(|candidate| candidate.x == cx && candidate.z == cz)
                .ok_or("relit cell is not in the disposable scene")?;
            let mut state = target.data.get(lx, ly as u8, lz)?;
            state.block_light = block_light;
            state.sky_light = sky_light;
            target.data.set(lx, ly as u8, lz, state)?;
        }
        let mut next_fluid_runtime = self.fluid_runtime.clone();
        let mut fluid_seed_event_count = 0;
        let seed_action = captured_seed_action_for_edit(
            &self.block_scene,
            &next_block_scene,
            breaking,
            hit.id,
            &edit,
        )
        .map(fluid_seed_action);
        let seed = if let Some(action) = seed_action {
            let seed_input = self.fluid_seed_cells(action)?;
            Some(next_fluid_runtime.apply_captured_seed(seed_input, action)?)
        } else if let Some(water) =
            captured_horizontal_water_edit(&self.block_scene, &next_block_scene, breaking, &edit)
        {
            let support = (water.0, water.1 - 1, water.2);
            let cells = [edit.changed, water, support]
                .into_iter()
                .map(|position @ (x, y, z)| {
                    let cell = match self.block_scene.block(x, y, z) {
                        Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                            id: block.id,
                            metadata: block.metadata,
                        }),
                        _ => FluidCell::Unloaded,
                    };
                    (position, cell)
                })
                .collect();
            Some(next_fluid_runtime.edit_horizontal_solid_and_notify(
                cells,
                edit.changed,
                water,
                !breaking,
            )?)
        } else {
            None
        };
        if let Some(seed) = seed {
            fluid_seed_event_count = seed.events.len();
            if !seed.events.is_empty() {
                log_debug!("viewer.fluid", "seed transcript: {:?}", seed.events);
            }
            let mut updates = Vec::new();
            for (position @ (sx, sy, sz), after) in &seed.cells {
                let FluidCell::Loaded(after) = after else {
                    continue;
                };
                let current = next_block_scene
                    .block(*sx, *sy, *sz)?
                    .ok_or("captured fluid edit targeted an unloaded cell")?;
                if (current.id, current.metadata) != (after.id, after.metadata) {
                    let mut state = current;
                    state.id = after.id;
                    state.metadata = after.metadata;
                    updates.push((*position, state));
                }
            }
            if let Some(seed_edit) = next_block_scene.apply_block_states(&updates)? {
                let seed_changed: Vec<_> = std::iter::once(seed_edit.changed)
                    .chain(seed_edit.additional_changed.iter().copied())
                    .collect();
                sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &seed_changed)?;
                let mut seed_relight_dirty = Vec::new();
                for &changed in &seed_changed {
                    let relight = next_block_scene.relight(
                        changed,
                        beta_core::block::MAX_RELIGHT_CELLS,
                        |id, _metadata| {
                            (
                                beta_core::light::opacity_level(id),
                                beta_core::light::emission_level(id),
                            )
                        },
                    )?;
                    seed_relight_dirty.extend(relight.dirty_chunks);
                    for &((wx, wy, wz), block_light, sky_light) in &relight.light_updates {
                        let (cx, lx) = split_block_coord(wx);
                        let (cz, lz) = split_block_coord(wz);
                        let target = next_scene_chunks
                            .iter_mut()
                            .find(|candidate| candidate.x == cx && candidate.z == cz)
                            .ok_or("fluid relight targeted a chunk outside the loaded scene")?;
                        let mut state = target.data.get(lx, wy as u8, lz)?;
                        state.block_light = block_light;
                        state.sky_light = sky_light;
                        target.data.set(lx, wy as u8, lz, state)?;
                    }
                }
                dirty_chunks.extend(seed_edit.dirty_chunks);
                dirty_chunks.extend(seed_relight_dirty);
                dirty_chunks.sort_unstable();
                dirty_chunks.dedup();
                // Relighting may alter the just-edited cells as well as their
                // neighbors; mirror candidate light values before meshing.
                sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &seed_changed)?;
            }
        }
        let rebuild_start = trace.then(Instant::now);
        self.rebuild_dirty_chunks(&dirty_chunks, next_block_scene, next_scene_chunks)?;
        let rebuild_ms = rebuild_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        // Schedule sand/gravel neighbour callbacks for the published edit
        // (itself plus the block above each changed cell) on the unified
        // TickQueue. Failures are logged inside; the edit stays applied.
        let mut sand_changed = vec![edit.changed];
        sand_changed.extend(edit.additional_changed.iter().copied());
        self.schedule_sand_after_edit(&sand_changed);
        // REDSTONE-001-A03: the published primary edit notifies the
        // separate redstone runtime once, the way `lm.a` calls `fd.i`
        // for the cell the player changed, so circuits react to player
        // edits — wooden-door power is re-asserted at the next
        // neighbour change, wires lose support, torches re-evaluate.
        // Side-effect cells of the same action (leaf marks, farmland
        // cover, sapling/crop drops) do not notify: bounded viewer
        // limitation. A failed notify never rolls the edit back.
        let notify_id = self
            .block_scene
            .block(edit.changed.0, edit.changed.1, edit.changed.2)?
            .ok_or("edited cell is no longer loaded")?
            .id;
        match self.redstone_runtime.notify_neighbors(
            &self.block_scene,
            edit.changed,
            notify_id,
            Some(self.controller.state.bbox),
        ) {
            Ok(outcome) => {
                if let Err(error) = self.publish_redstone_outcome(outcome) {
                    log_warn!(
                        "viewer.redstone",
                        "redstone publish after edit notify failed: {error}"
                    );
                }
            }
            Err(error) => {
                log_warn!(
                    "viewer.redstone",
                    "redstone notify after edit failed: {error}"
                );
            }
        }
        if let Some(replacement) = hoe {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if let Some(replacement) = planting {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if let Some((_, _, replacement)) = sapling {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if placement.is_some() || torch {
            placement_runtime::consume_selected(&mut self.inventory);
        }
        if breaking {
            self.spawn_supported_drop(hit);
            block_wear_runtime::wear_selected_tool(&mut self.inventory, hit.id.into());
        }
        for (x, y, z) in support_torch_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Torch,
                    id: 50,
                    metadata: 0,
                },
                None,
            );
        }
        for ((x, y, z), metadata) in support_sapling_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Sapling,
                    id: 6,
                    metadata,
                },
                None,
            );
        }
        for ((x, y, z), metadata) in support_crop_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Wheat,
                    id: 59,
                    metadata,
                },
                None,
            );
        }
        self.fluid_runtime = next_fluid_runtime;
        self.aimed_hit = None;
        if let (Some(start), Some(relight_ms), Some(rebuild_ms)) =
            (edit_start, relight_ms, rebuild_ms)
        {
            log_debug!(
                "viewer.edit",
                "timing op={} block={} total_ms={:.3} relight_ms={relight_ms:.3} rebuild_ms={rebuild_ms:.3} light_updates={} dirty_chunks={}",
                if breaking { "break" } else { "place" },
                hit.id,
                start.elapsed().as_secs_f64() * 1_000.0,
                relight_updates.len(),
                dirty_chunks.len()
            );
        }
        if std::env::var_os("BETA_TRACE_LIGHT_EDITS").is_some() {
            let after_changed = self.block_scene.block(x, y, z)?;
            let mesh_vertices =
                section_mesh_vertex_count_for_chunks(&self.section_meshes, &dirty_chunks);
            log_trace!(
                "viewer.light",
                "op={} hit={}/{}/face{} changed=({x},{y},{z}) before={before_changed:?} after={after_changed:?} relight_updates={} dirty={dirty_chunks:?} rebuilt_vertices={mesh_vertices}",
                if breaking { "break" } else { "place" },
                hit.id,
                hit.metadata,
                hit.face,
                relight_updates.len(),
            );
            for offset in -2_i32..=1 {
                let sample_y = y + offset;
                if !(0..128).contains(&sample_y) {
                    continue;
                }
                let core = self.block_scene.block(x, sample_y, z)?;
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let view = self
                    .scene_chunks
                    .iter()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .map(|chunk| chunk.data.get(lx, sample_y as u8, lz))
                    .transpose()?;
                log_trace!(
                    "viewer.light",
                    "cell=({x},{sample_y},{z}) core={core:?} view={view:?}"
                );
            }
            // Face shading reads the cell adjacent to each visible face, not
            // necessarily the edited column. Capture that neighborhood too.
            for sample_y in y.saturating_sub(1)..=y.saturating_add(1).min(127) {
                if !(0..128).contains(&sample_y) {
                    continue;
                }
                for dx in -1_i32..=1 {
                    for dz in -1_i32..=1 {
                        let (Some(sx), Some(sz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                            continue;
                        };
                        let core = self.block_scene.block(sx, sample_y, sz)?;
                        let (cx, lx) = split_block_coord(sx);
                        let (cz, lz) = split_block_coord(sz);
                        let view = self
                            .scene_chunks
                            .iter()
                            .find(|chunk| chunk.x == cx && chunk.z == cz)
                            .map(|chunk| chunk.data.get(lx, sample_y as u8, lz))
                            .transpose()?;
                        log_trace!(
                            "viewer.light",
                            "neighbor=({sx},{sample_y},{sz}) core={core:?} view={view:?}"
                        );
                    }
                }
            }
        }
        self.target_status = format!(
            "{} block at ({x},{y},{z}); rebuilt {} dirty chunks; fluid events {}",
            if breaking { "broke" } else { "placed" },
            dirty_chunks.len(),
            fluid_seed_event_count
        );
        Ok(edit)
    }

    fn spawn_supported_drop(&mut self, hit: BlockHit) {
        self.spawn_supported_drop_with_tool(
            hit,
            self.inventory.selected_stack().map(|stack| stack.id()),
        );
    }

    fn spawn_supported_drop_with_tool(&mut self, hit: BlockHit, tool: Option<u16>) {
        let mappings = &self.mappings;
        drop_runtime::spawn(
            &mut self.dropped_items,
            [hit.x, hit.y, hit.z],
            (hit.id, hit.metadata),
            tool,
            &mut self.drop_rng,
            &mut self.drop_visual_rng,
            |id, metadata| drop_item_is_renderable(mappings, id, metadata),
        );
    }

    fn tick_dropped_items(&mut self) {
        self.dropped_items.pickup(
            &mut self.inventory,
            self.controller.state.bbox,
            self.saved_health > 0,
        );
        let mut index = 0;
        while let Some(item) = self.dropped_items.items().get(index) {
            let motion = &item.entity.motion;
            let query = motion
                .bbox
                .swept(
                    motion.velocity[0],
                    motion.velocity[1] - 0.04,
                    motion.velocity[2],
                )
                .expanded(0.1, 0.1, 0.1);
            let Ok(colliders) = self.scene.colliders_in(query) else {
                index += 1;
                continue;
            };
            let [x, _, z] = motion.position;
            let bx = x.floor() as i32;
            let by = (motion.bbox.min[1].floor() as i32) - 1;
            let bz = z.floor() as i32;
            let surface = self
                .block_scene
                .block(bx, by, bz)
                .ok()
                .flatten()
                .and_then(|block| match block.id {
                    0 => None,
                    79 => Some(0.98),
                    _ => Some(0.6),
                });
            if self.dropped_items.tick_one(index, &colliders, surface) {
                index += 1;
            }
        }
    }

    fn dropped_item_vertices(
        &self,
    ) -> (
        Vec<dropped_item_mesh::Vertex>,
        Vec<dropped_item_mesh::Vertex>,
    ) {
        let mut vertices = Vec::new();
        let mut sprites = Vec::new();
        for item in self.dropped_items.items() {
            let pos = item.entity.motion.position;
            let light = self
                .block_scene
                .block(
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                )
                .ok()
                .flatten()
                .and_then(|s| {
                    sample_brightness(
                        s.block_light,
                        s.sky_light,
                        self.sky_subtraction,
                        0,
                        self.light_dimension,
                    )
                    .ok()
                })
                .unwrap_or(1.0);
            if let Some(tile) = dropped_sprite_tile(item.stack.id(), item.stack.damage()) {
                let sprite = dropped_item_mesh::sprite(
                    u16::from(tile),
                    pos.map(|v| v as f32),
                    self.camera.yaw,
                    item.entity.tick.age,
                    0.0,
                    item.entity.phase,
                    light,
                )
                .expect("known dropped-item sprite tile");
                if dropped_sprite_uses_terrain(item.stack.id()) {
                    vertices.extend(sprite);
                } else {
                    sprites.extend(sprite);
                }
            } else if let Some(mapping) = self.mappings.iter().find(|m| {
                u16::from(m.key.id) == item.stack.id()
                    && u16::from(m.key.metadata) == item.stack.damage()
                    && m.is_renderable_cube()
            }) {
                if let Some(cube) = dropped_item_mesh::cube(
                    mapping.tiles,
                    pos.map(|v| v as f32),
                    item.entity.tick.age,
                    0.0,
                    item.entity.phase,
                    item.stack.count(),
                    light,
                ) {
                    vertices.extend(cube);
                }
            } else {
                eprintln!(
                    "beta-viewer: dropped item {} has no world render mapping",
                    item.stack.id()
                );
            }
        }
        (vertices, sprites)
    }

    /// One 20 Hz tick of the bounded mob runtime. AI decisions are counted and
    /// logged only; they never damage the player or kill/drop mobs.
    fn tick_mobs(&mut self) {
        let (events, removed) = {
            let world = mob_runtime::ViewerWorld {
                scene: &self.scene,
                blocks: &self.block_scene,
            };
            let tick = self.mobs.tick(
                &world,
                self.controller.state.position,
                i32::from(self.saved_health),
            );
            (tick.events, tick.removed)
        };
        if removed > 0 {
            log_info!(
                "viewer.mob",
                "removed {removed} mob(s) outside bounds or in unloaded chunks"
            );
        }
        for event in events {
            log_debug!("viewer.mob", "AI event (counted only): {event}");
        }
        self.tick_mob_combat();
    }

    /// One 20 Hz combat tick over the accepted mob runtime poses. Mob melee
    /// damage goes through the accepted survival path; when that path is
    /// disabled (unsupported saved armor) the damage is logged, never
    /// silently weakened.
    fn tick_mob_combat(&mut self) {
        let poses: Vec<mob_combat_runtime::MobPose> = self
            .mobs
            .mobs()
            .iter()
            .map(|mob| mob_combat_runtime::MobPose {
                kind: mob.kind,
                position: mob.motion.position,
                bbox: mob.motion.bbox,
            })
            .collect();
        let tick = match self.mob_combat.tick(
            &poses,
            self.controller.state.position,
            i32::from(self.saved_health),
        ) {
            Ok(tick) => tick,
            Err(error) => {
                log_warn!("viewer.mob", "combat tick rejected: {error}");
                return;
            }
        };
        for event in &tick.events {
            log_debug!("viewer.mob", "combat event: {event}");
        }
        if tick.damage <= 0 {
            return;
        }
        let Some(health) = &mut self.fall_health else {
            log_warn!(
                "viewer.mob",
                "mob attack damage {} not applied: health damage disabled (unsupported saved armor)",
                tick.damage
            );
            return;
        };
        match health.apply_damage(tick.damage) {
            Some(applied) => {
                self.saved_health = health.health.health.clamp(0, 20) as i16;
                log_info!(
                    "viewer.mob",
                    "mob attack raw={} applied={applied} health={} attackers={}",
                    tick.damage,
                    self.saved_health,
                    tick.attackers
                );
            }
            None => log_warn!(
                "viewer.mob",
                "mob attack damage {} rejected by the survival path",
                tick.damage
            ),
        }
    }

    fn mob_brightness(&self, position: [f64; 3]) -> f32 {
        self.block_scene
            .block(
                position[0].floor() as i32,
                position[1].floor() as i32,
                position[2].floor() as i32,
            )
            .ok()
            .flatten()
            .and_then(|state| {
                sample_brightness(
                    state.block_light,
                    state.sky_light,
                    self.sky_subtraction,
                    0,
                    self.light_dimension,
                )
                .ok()
            })
            .unwrap_or(1.0)
    }

    /// Textured opaque mob vertices grouped in `MobKind::ALL` order.
    fn mob_vertices(&self) -> (Vec<[f32; 8]>, [u32; 4]) {
        let mut groups: [Vec<[f32; 8]>; 4] = std::array::from_fn(|_| Vec::new());
        for mob in self.mobs.mobs() {
            if self.mob_combat.is_dead(mob.kind) {
                continue;
            }
            let index = beta_core::entities::registry::MobKind::ALL
                .iter()
                .position(|kind| *kind == mob.kind)
                .unwrap_or(0);
            let position = mob.motion.position;
            groups[index].extend(mob_render::vertices(
                mob.kind,
                [position[0] as f32, position[1] as f32, position[2] as f32],
                mob.yaw,
                self.mob_brightness(position),
            ));
        }
        let counts = std::array::from_fn(|index| groups[index].len() as u32);
        (groups.into_iter().flatten().collect(), counts)
    }

    /// Native `px.a(float)` entity reach: block reach 5.0f shortened by the
    /// aimed block distance and capped at 3.0f (no creative controller here).
    fn entity_attack_reach(&self) -> f32 {
        let origin = self.camera.position;
        let direction = self.camera.forward();
        let start = beta_core::geometry::Vec3::new(
            f64::from(origin.x),
            f64::from(origin.y),
            f64::from(origin.z),
        );
        let end = start.add_xyz(
            f64::from(direction.x) * beta_core::block::BLOCK_REACH,
            f64::from(direction.y) * beta_core::block::BLOCK_REACH,
            f64::from(direction.z) * beta_core::block::BLOCK_REACH,
        );
        // The accepted block ray supplies the aimed cell; its unit box gives
        // the native block hit distance along the same eye ray.
        let block_hit_distance = self.aimed_hit.and_then(|hit| {
            beta_core::geometry::Aabb::new(
                [f64::from(hit.x), f64::from(hit.y), f64::from(hit.z)],
                [
                    f64::from(hit.x) + 1.0,
                    f64::from(hit.y) + 1.0,
                    f64::from(hit.z) + 1.0,
                ],
            )
            .ray_intersect(start, end)
            .map(|hit| start.distance(hit.position) as f32)
        });
        beta_core::entities_combat::entity_reach(
            beta_core::block::BLOCK_REACH as f32,
            block_hit_distance,
            false,
        )
        .unwrap_or(0.0)
    }

    /// Attacks the nearest mob under the crosshair within reach. Returns true
    /// when a mob was targeted (the click is consumed even if the native hurt
    /// cooldown blocks the damage).
    fn try_attack_mob(&mut self) -> bool {
        let origin = self.camera.position;
        let direction = self.camera.forward();
        let Ok(ray) = beta_core::entities_combat::AttackRay::new(
            [
                f64::from(origin.x),
                f64::from(origin.y),
                f64::from(origin.z),
            ],
            [
                f64::from(direction.x),
                f64::from(direction.y),
                f64::from(direction.z),
            ],
        ) else {
            return false;
        };
        let reach = self.entity_attack_reach();
        let held_item = self.inventory.selected_stack().map(|stack| stack.id());
        let falling = self.controller.state.velocity[1] < 0.0;
        match self.mob_combat.attack(ray, reach, held_item, falling) {
            Ok(outcome) if outcome.target.is_some() => {
                // The pure state committed the death and its drops together;
                // moving them into the accepted item runtime is infallible.
                for item in self.mob_combat.take_drops() {
                    self.dropped_items.spawn(item);
                }
                self.target_status = if outcome.died {
                    format!("mob killed; {} drop(s) published", outcome.drop_ids.len())
                } else if outcome.hit {
                    format!(
                        "mob hit for {} (health {})",
                        outcome.damage, outcome.health_after
                    )
                } else {
                    "mob attack blocked by hurt cooldown".to_owned()
                };
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.target_status = format!("mob attack rejected: {error}");
                false
            }
        }
    }

    /// Creates the world GPU on the window already owned by `Client`. The
    /// window size is never changed here: menu and world share one window.
    fn init(
        &mut self,
        core: &GpuCore,
        w: Arc<Window>,
        menu_atlas: &image::RgbaImage,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mipmapped = terrain_mipmapped();
        w.set_title(&format!(
            "Beta 1.7.3 sandbox — WASD/Space/Shift | F flight, R reset, Enter mouse | LMB break, RMB place | {} | chunks {}, faces {}, water vertices {}, unsupported {}",
            HUD_NOTICE,
            self.loaded_chunks, self.visible_faces, self.fluid_mesh.vertices.len(), self.unsupported_blocks
        ));
        let surface = core.instance.create_surface(w.clone())?;
        let size = w.inner_size();
        let mut config = surface
            .get_default_config(&core.adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface has no format")?;
        let capabilities = surface.get_capabilities(&core.adapter);
        config.format = preferred_surface_format(&capabilities.formats)
            .ok_or("surface supports no 8-bit RGBA/BGRA unorm or sRGB format")?;
        surface.configure(&core.device, &config);
        let device = core.device.clone();
        let queue = core.queue.clone();
        let atlas_mips = &self.atlas_mips.levels;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Beta terrain.png"),
            size: wgpu::Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
            mip_level_count: atlas_mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, mip) in atlas_mips.iter().enumerate() {
            let (width, height) = mip.dimensions();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                mip.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = tex.create_view(&Default::default());
        // Padded terrain atlas: the same native tiles, each centered in a
        // 32x32 cell with edge-cloned gutters, so minification filtering at a
        // face edge can only reach the tile's own gutter. The opaque terrain
        // draw binds this texture; every other terrain consumer keeps the
        // native 256x256 layout above.
        let padded_terrain_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Beta terrain.png (padded)"),
            size: wgpu::Extent3d {
                width: PADDED_ATLAS_DIMENSION,
                height: PADDED_ATLAS_DIMENSION,
                depth_or_array_layers: 1,
            },
            mip_level_count: ATLAS_MIP_LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, mip) in self.terrain_atlas.levels.iter().enumerate() {
            let (width, height) = mip.dimensions();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &padded_terrain_texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                mip.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let padded_view = padded_terrain_texture.create_view(&Default::default());
        // Native `ji.a` (the static flag that would select
        // GL_NEAREST_MIPMAP_LINEAR) is never set by the pinned client, so the
        // original always samples the base level with GL_NEAREST. That is the
        // default here. BETA_TEXTURE_MIPMAPS=1 opts into a smoother, mipmapped
        // minification using the tile-isolated atlas mips; it is a deliberate
        // quality deviation, not native parity.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: if mipmapped {
                wgpu::FilterMode::Linear
            } else {
                wgpu::FilterMode::Nearest
            },
            // Beta's default terrain filter uses only the base atlas. Sampling
            // averaged transparent texels darkens the grass side overlay.
            mipmap_filter: if mipmapped {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            // Native terrain textures use GL_REPEAT; wgpu defaults to
            // ClampToEdge.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            lod_min_clamp: 0.0,
            lod_max_clamp: if mipmapped { 4.0 } else { 0.0 },
            ..Default::default()
        });
        // Native `%blur%` textures (`ji.k = true`) select GL_LINEAR min/mag and
        // are not mipmapped; GL's default wrap mode is REPEAT.
        let overlay_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native overlay linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera matrix"),
            contents: bytemuck::cast_slice(
                &self
                    .camera
                    .view_projection(size.width as f32 / size.height as f32)?
                    .to_cols_array(),
            ),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas/camera layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });
        let terrain_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("padded terrain atlas bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&padded_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let output_srgb_constant = [(
            "OUTPUT_SRGB",
            if config.format.is_srgb() { 1.0 } else { 0.0 },
        )];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let crack_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("block breaking overlay"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_crack"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Dst,
                            dst_factor: wgpu::BlendFactor::Src,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: -3,
                    slope_scale: -3.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let crack_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("block breaking overlay vertices"),
            size: 36 * 32,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Water and portal share the blended, depth-read-only vertex format;
        // the portal keeps its own pipeline/draw so it is a distinct
        // translucent pass after water.
        let translucent_pipeline = |label: &'static str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 32,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_fluid"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &output_srgb_constant,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let fluid_pipeline = translucent_pipeline("transparent water pipeline");
        let portal_pipeline = translucent_pipeline("translucent portal pipeline");
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native HUD pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            // HUD is drawn in the same color pass as the world. Keep an
            // attachment-compatible depth state but bypass world occlusion.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let hud_cube_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native inventory cube pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud_cube"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_cube"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        // Native vignette: `glBlendFunc(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)`
        // = (0, 769) for color; alpha is pinned to (Zero, One, Add). The
        // shared `vs_hud_cube`/`fs_hud_cube` entries are used unchanged.
        let vignette_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native vignette pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud_cube"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_cube"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::OneMinusSrc,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let hud_shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native HUD count shadow pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_shadow"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let durability_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("native durability overlay pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_solid_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_solid_hud"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let create_hud_view = |label: &'static str, image: &image::RgbaImage| {
            let (width, height) = image.dimensions();
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                image.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            texture.create_view(&Default::default())
        };
        let gui_view = create_hud_view("Beta gui/gui.png", &self.gui_atlas);
        let icons_view = create_hud_view("Beta gui/icons.png", &self.icons_atlas);
        let inventory_view = create_hud_view("Beta gui/inventory.png", &self.inventory_atlas);
        let crafting_view = create_hud_view("Beta gui/crafting.png", &self.crafting_atlas);
        let furnace_view = create_hud_view("Beta gui/furnace.png", &self.furnace_atlas);
        let items_view = create_hud_view("Beta gui/items.png", &self.items_atlas);
        let font_view = create_hud_view("Beta font/default.png", &self.font_atlas);
        let make_hud_bind = |label, texture_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: camera_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        let gui_bind = make_hud_bind("native gui atlas bind", &gui_view);
        let icons_bind = make_hud_bind("native icons atlas bind", &icons_view);
        let inventory_bind = make_hud_bind("native inventory atlas bind", &inventory_view);
        let crafting_bind = make_hud_bind("native crafting atlas bind", &crafting_view);
        let furnace_bind = make_hud_bind("native furnace atlas bind", &furnace_view);
        let items_bind = make_hud_bind("native items atlas bind", &items_view);
        let font_bind = make_hud_bind("native font atlas bind", &font_view);
        let mob_views: [wgpu::TextureView; 4] = std::array::from_fn(|index| {
            create_hud_view(hud::MOB_TEXTURE_NAMES[index], &self.mob_textures[index])
        });
        let mob_binds: [wgpu::BindGroup; 4] = std::array::from_fn(|index| {
            make_hud_bind("native mob texture bind", &mob_views[index])
        });
        let vignette_view = create_hud_view("Beta misc/vignette.png", &self.vignette_atlas);
        let pumpkinblur_view =
            create_hud_view("Beta misc/pumpkinblur.png", &self.pumpkinblur_atlas);
        let make_overlay_bind = |label, texture_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&overlay_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: camera_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        let vignette_bind = make_overlay_bind("native vignette bind", &vignette_view);
        let pumpkinblur_bind = make_overlay_bind("native pumpkin blur bind", &pumpkinblur_view);
        let hud_gui_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar screen-space vertices"),
            size: 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hud_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hearts and crosshair screen-space vertices"),
            size: 306 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Six vignette vertices followed by six pumpkin blur ones.
        let overlay_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native overlay vertices"),
            size: 12 * std::mem::size_of::<hud_overlay::OverlayVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory panel screen-space vertices"),
            // Up to 18 vertices: panel plus furnace flame/progress indicators.
            size: 18 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory terrain cube vertices"),
            size: 46 * 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_terrain_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory terrain item vertices"),
            size: 46 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory item screen-space vertices"),
            size: 46 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_terrain_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor terrain vertices"),
            size: 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor terrain cube vertices"),
            size: 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_items_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor item vertices"),
            size: 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_terrain_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar terrain item vertices"),
            size: 9 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar terrain cube vertices"),
            size: 9 * 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_items_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar item vertices"),
            size: 9 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // 36 inventory stacks, four armor slots and the cursor.
        let durability_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native durability overlay vertices"),
            size: 41 * 3 * 6 * 20,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let count_shadow_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native item count shadow vertices"),
            size: 47 * 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let count_foreground_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native item count foreground vertices"),
            size: 47 * 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mob_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("textured mob vertices"),
            size: (mob_render::MAX_VIEWER_MOB_VERTICES
                * mob_render::VERTEX_FLOATS
                * std::mem::size_of::<f32>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut gpu_section_meshes = BTreeMap::new();
        for (&key, mesh) in &self.section_meshes {
            if !mesh.indices.is_empty() {
                gpu_section_meshes.insert(
                    key,
                    create_gpu_section_mesh(
                        &device,
                        mesh,
                        self.sky_subtraction,
                        self.light_dimension,
                        mipmapped,
                    )?,
                );
            }
        }
        let (fluid_vertex, fluid_index, fluid_vertex_count) =
            prepare_fluid_gpu_buffers(&device, &self.fluid_mesh.vertices)?;
        let (portal_vertex, portal_vertex_count) =
            prepare_portal_gpu_buffer(&device, &self.portal_vertices)?;
        // Native menu atlas for the pause/options overlay drawn through this
        // same surface: only one surface exists per window at a time.
        let menu_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native menu overlay shader"),
            source: wgpu::ShaderSource::Wgsl(MENU_SHADER.into()),
        });
        let menu_overlay_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("native menu overlay texture layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let menu_overlay_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("native menu overlay layout"),
                bind_group_layouts: &[Some(&menu_overlay_layout)],
                immediate_size: 0,
            });
        let menu_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("native menu overlay pipeline"),
            layout: Some(&menu_overlay_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &menu_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<menu::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &menu_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let menu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native menu overlay atlas"),
            size: wgpu::Extent3d {
                width: menu_atlas.width(),
                height: menu_atlas.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &menu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            menu_atlas.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(menu_atlas.width() * 4),
                rows_per_image: Some(menu_atlas.height()),
            },
            wgpu::Extent3d {
                width: menu_atlas.width(),
                height: menu_atlas.height(),
                depth_or_array_layers: 1,
            },
        );
        let menu_view = menu_texture.create_view(&Default::default());
        let menu_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native menu overlay nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let menu_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("native menu overlay bind group"),
            layout: &menu_overlay_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&menu_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&menu_sampler),
                },
            ],
        });
        let dep = depth(&device, w.inner_size());
        self.gpu = Some(Gpu {
            instance: core.instance.clone(),
            surface,
            device,
            queue,
            config,
            pipeline,
            crack_pipeline,
            crack_vertex,
            fluid_pipeline,
            portal_pipeline,
            hud_pipeline,
            hud_cube_pipeline,
            vignette_pipeline,
            hud_shadow_pipeline,
            durability_pipeline,
            section_meshes: gpu_section_meshes,
            fluid_vertex,
            fluid_vertex_count,
            fluid_index,
            fluid_index_count: 0,
            portal_vertex,
            portal_vertex_count,
            depth: dep,
            bind,
            terrain_texture: tex,
            padded_terrain_texture,
            terrain_bind,
            terrain_mipmapped: mipmapped,
            mob_binds,
            gui_bind,
            icons_bind,
            vignette_bind,
            pumpkinblur_bind,
            inventory_bind,
            crafting_bind,
            furnace_bind,
            items_bind,
            hud_gui_vertex,
            hud_icons_vertex,
            overlay_vertex,
            inventory_vertex,
            inventory_terrain_cubes_vertex,
            inventory_terrain_icons_vertex,
            inventory_icons_vertex,
            cursor_terrain_cubes_vertex,
            cursor_terrain_vertex,
            cursor_items_vertex,
            hotbar_terrain_vertex,
            hotbar_terrain_cubes_vertex,
            hotbar_items_vertex,
            durability_vertex,
            count_shadow_vertex,
            count_foreground_vertex,
            mob_vertex,
            font_bind,
            camera_buffer,
            menu_pipeline,
            menu_bind,
        });
        self.window = Some(w);
        Ok(())
    }
    /// Draws the menu/pause/options overlay through the world surface. The
    /// world is not ticked while a menu owns input.
    fn render_menu_overlay(&mut self, vertices: &[menu::Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(g) = &mut self.gpu else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if g.config.width != size.width || g.config.height != size.height {
            g.config.width = size.width;
            g.config.height = size.height;
            g.surface.configure(&g.device, &g.config);
            g.depth = depth(&g.device, size);
        }
        let buffer = g
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("native menu overlay vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            error => {
                eprintln!("beta-viewer menu overlay surface error: {error:?}");
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = g
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native menu overlay frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("native menu overlay pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&g.menu_pipeline);
            pass.set_bind_group(0, &g.menu_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        g.queue.submit([encoder.finish()]);
        g.queue.present(frame);
    }

    fn frame(&mut self) {
        let window = self.window.clone();
        self.update_aimed_target();
        let now = Instant::now();
        let dt = now.duration_since(self.last);
        self.last = now;
        if self.focused {
            let controls = controls_for_health(
                controls_for_inventory(
                    self.controls,
                    self.inventory_screen.is_open()
                        || self.crafting_table.is_open()
                        || self.furnace_screen.is_open(),
                ),
                i32::from(self.saved_health),
            );
            self.controller.accumulate(dt);
            self.fluid_runtime.accumulate(dt);
            while self.fluid_runtime.ticks_due() > 0 {
                if let Err(error) = self.tick_fluid() {
                    log_warn!(
                        "viewer.fluid",
                        "tick paused after unsupported bounded transition: {error}"
                    );
                    self.fluid_runtime.clear_clock();
                    break;
                }
            }
            // REDSTONE-001-A03 frame order: the untouched fluid steps
            // above, then this separate 50 ms redstone pump (own queue
            // and world time), then the unified grass/random
            // `tick_world` inside the controller loop below. The three
            // queues stay separate by design.
            self.redstone_runtime.accumulate(dt);
            while self.redstone_runtime.ticks_due() > 0 {
                if let Err(error) = self.tick_redstone() {
                    log_warn!("viewer.redstone", "redstone tick paused: {error}");
                    self.redstone_runtime.clear_clock();
                    break;
                }
            }
            let furnace_position = self.furnace_screen.position();
            let player_position = self.controller.state.position;
            let block_scene = &self.block_scene;
            self.furnace_runtime.advance(dt, |position| {
                furnace_should_tick(
                    position,
                    furnace_position,
                    player_position,
                    block_scene
                        .block(position[0], position[1], position[2])
                        .ok()
                        .flatten(),
                )
            });
            while self.controller.ticks_due() > 0 {
                self.entity_ticks = self.entity_ticks.wrapping_add(1);
                self.tick_weather();
                self.tick_dropped_items();
                self.tick_mobs();
                // World-tick order in this 20 Hz loop: the untouched fluid
                // steps above, then the separate redstone pump (its own
                // 50 ms clock, REDSTONE-001-A03), then this unified tick —
                // scheduled pump first, random pass second.
                if let Err(error) = self.tick_world() {
                    log_warn!("viewer.ticks", "world tick paused: {error}");
                }
                if self.mining_held
                    && self.captured
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open()
                {
                    self.update_aimed_target();
                    if let Some(hit) = self.aimed_hit
                        && let Some(increment) = self.mining_increment(hit)
                    {
                        if self.mining.tick((hit.x, hit.y, hit.z), increment)
                            && let Err(error) = self.interact(true)
                        {
                            self.target_status = format!("action rejected: {error}");
                        }
                    } else {
                        self.mining.reset();
                    }
                }
                let mut fire_wet = None;
                if !self.controller.debug_flight
                    && let Ok(cells) = self
                        .scene
                        .water_cells_in(self.controller.state.bbox.expanded(1.0, 1.0, 1.0))
                    && let Ok(wet) =
                        beta_core::motion::water_contact(&self.controller.state, &cells)
                    && let Some(lava) =
                        fire_runtime::lava_contact(&self.controller.state, |x, y, z| {
                            self.block_scene.block(x, y, z).ok().flatten()
                        })
                {
                    fire_wet = Some(wet);
                    let fire = beta_core::fire_tick::tick(self.fire, wet, lava, false, false);
                    self.fire = fire.fire;
                    for damage in fire.damage.into_iter().flatten() {
                        if let Some(health) = &mut self.fall_health
                            && health.apply_damage(i32::from(damage)).is_some()
                        {
                            self.saved_health = health.health.health.clamp(0, 20) as i16;
                        }
                    }
                }
                // Native living-entity tick checks solid eye samples before
                // drowning, sharing the same health-damage cooldown.
                if !self.controller.debug_flight
                    && self.saved_health > 0
                    && beta_viewer::suffocation_runtime::head_in_block(
                        &self.controller.state,
                        |x, y, z| self.block_scene.block(x, y, z).ok().flatten(),
                    ) == Some(true)
                    && let Some(health) = &mut self.fall_health
                    && health.apply_damage(1).is_some()
                {
                    self.saved_health = health.health.health.clamp(0, 20) as i16;
                }
                if !self.controller.debug_flight
                    && let Some(submerged) =
                        drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                            self.block_scene.block(x, y, z).ok().flatten()
                        })
                {
                    let alive = self.saved_health > 0;
                    let result =
                        beta_core::drowning::tick_air(self.air, 300, alive, submerged, false);
                    self.air = result.air;
                    if result.damage > 0 {
                        self.fire = 0;
                    }
                    if result.damage > 0
                        && let Some(health) = &mut self.fall_health
                        && health.apply_damage(i32::from(result.damage)).is_some()
                    {
                        self.saved_health = health.health.health.clamp(0, 20) as i16;
                    }
                }
                if let Some(health) = &mut self.fall_health {
                    health.health.tick_counters();
                    if let Some(regen) = beta_core::peaceful_regen::peaceful_tick(
                        self.difficulty,
                        self.entity_ticks,
                        health.health.health,
                        health.health.hurt_timer,
                        health.health.max_hurt_timer,
                    ) {
                        health.health.health = regen.health;
                        health.health.hurt_timer = regen.hurt_timer;
                        self.saved_health = regen.health as i16;
                    }
                }
                if self.controller.debug_flight {
                    self.camera.position =
                        glam::Vec3::from_array(self.controller.flight_position());
                    let _ = self.camera.move_local(
                        u8::from(controls.forward) as f32 - u8::from(controls.backward) as f32,
                        u8::from(controls.right) as f32 - u8::from(controls.left) as f32,
                        u8::from(controls.jump) as f32 - u8::from(controls.sneak) as f32,
                        8.0,
                        0.05,
                    );
                    self.controller.flight_tick(self.camera.position.to_array());
                } else {
                    match self.controller.tick(&self.scene, controls) {
                        Ok(tick) => {
                            if let (Some(health), Some(distance)) =
                                (&mut self.fall_health, tick.dry_landing_distance)
                                && let Some(damage) =
                                    beta_core::fall_damage::landing_damage(distance)
                                && health.apply_damage(damage).is_some()
                            {
                                self.saved_health = health.health.health.clamp(0, 20) as i16;
                            }
                            if let Some(contacts) = beta_viewer::cactus_runtime::cactus_contacts(
                                &tick.current,
                                |x, y, z| self.block_scene.block(x, y, z).ok().flatten(),
                            ) && let Some(health) = &mut self.fall_health
                            {
                                for _ in 0..contacts {
                                    if health.apply_damage(1).is_some() {
                                        self.saved_health =
                                            health.health.health.clamp(0, 20) as i16;
                                    }
                                }
                            }
                            if let Some(wet) = fire_wet
                                && let Some(hazard) =
                                    fire_runtime::fire_contact(&tick.current, |x, y, z| {
                                        self.block_scene.block(x, y, z).ok().flatten()
                                    })
                            {
                                let (fire, damage) = beta_core::fire_tick::movement_contact(
                                    self.fire, hazard, wet, false,
                                );
                                self.fire = fire;
                                if let Some(damage) = damage
                                    && let Some(health) = &mut self.fall_health
                                    && health.apply_damage(i32::from(damage)).is_some()
                                {
                                    self.saved_health = health.health.health.clamp(0, 20) as i16;
                                }
                            }
                        }
                        Err(error) => {
                            eprintln!("beta-viewer motion query failed: {error}");
                            self.controller.clear_clock();
                            break;
                        }
                    }
                }
                // Contact uses the post-movement player box of this tick.
                self.tick_portal_contact();
            }
            if self.controller.debug_flight {
                let p = self.controller.interpolated_flight_position();
                self.camera.position = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
            } else {
                let p = self.controller.interpolated_position();
                self.camera.position =
                    glam::Vec3::new(p[0] as f32, p[1] as f32 + 1.62, p[2] as f32);
                self.camera.yaw = -self.controller.state.yaw_degrees.to_radians();
            }
        }
        let crack_vertices = if self.mining_held
            && !self.inventory_screen.is_open()
            && !self.crafting_table.is_open()
            && !self.furnace_screen.is_open()
        {
            self.aimed_hit
                .filter(|hit| hit.kind == beta_core::block::BlockHitKind::FullCube)
                .and_then(|hit| {
                    self.mining
                        .progress_at((hit.x, hit.y, hit.z))
                        .map(|progress| {
                            let brightness = std::array::from_fn(|face| {
                                let (dx, dy, dz) =
                                    beta_view::face_delta(face as u8).expect("valid face");
                                self.block_scene
                                    .block(hit.x + dx, hit.y + dy, hit.z + dz)
                                    .ok()
                                    .flatten()
                                    .and_then(|state| {
                                        sample_brightness(
                                            state.block_light,
                                            state.sky_light,
                                            self.sky_subtraction,
                                            0,
                                            self.light_dimension,
                                        )
                                        .ok()
                                    })
                                    .unwrap_or(1.0)
                            });
                            mining_overlay::vertices([hit.x, hit.y, hit.z], progress, brightness)
                        })
                })
        } else {
            None
        };
        let (dropped_vertices, dropped_sprite_vertices) = self.dropped_item_vertices();
        let (mob_vertex_data, mob_counts) = self.mob_vertices();
        let mob_vertex_count: u32 = mob_counts.iter().sum();
        let mob_fits = mob_vertex_data.len() <= mob_render::MAX_VIEWER_MOB_VERTICES;
        if !mob_fits {
            log_warn!(
                "viewer.mob",
                "mob vertex overflow: {} > {}",
                mob_vertex_data.len(),
                mob_render::MAX_VIEWER_MOB_VERTICES
            );
        }
        // Native `ji.a()V` runs once per rendered frame: tick every `aw`,
        // then upload its tile block (`aw.a(ji)V`). Both atlas copies rebuild
        // the whole mip chain of each animated tile so no level keeps a stale
        // frame; `aw.c` stays false: the viewer has no fancy-graphics setting.
        let animated = self.texture_animation.tick_frame(&mut self.atlas);
        let mut native_writes = Vec::new();
        let mut padded_writes = Vec::new();
        for tile in &animated {
            let (tile_x, tile_y) = (tile.x / NATIVE_TILE_SIZE, tile.y / NATIVE_TILE_SIZE);
            native_writes.extend(self.atlas_mips.update_tile(tile_x, tile_y, &tile.image));
            padded_writes.extend(self.terrain_atlas.update_tile(tile_x, tile_y, &tile.image));
        }
        let Some(g) = self.gpu.as_mut() else { return };
        for write in native_writes {
            upload_atlas_subregion(
                &g.queue,
                &g.terrain_texture,
                &self.atlas_mips.levels[write.level as usize],
                write,
            );
        }
        for write in padded_writes {
            upload_atlas_subregion(
                &g.queue,
                &g.padded_terrain_texture,
                &self.terrain_atlas.levels[write.level as usize],
                write,
            );
        }
        let dropped_buffer = (!dropped_vertices.is_empty()).then(|| {
            g.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("temporary dropped-item vertices"),
                    contents: bytemuck::cast_slice(&dropped_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let dropped_sprite_buffer = (!dropped_sprite_vertices.is_empty()).then(|| {
            g.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("temporary dropped-item sprite vertices"),
                    contents: bytemuck::cast_slice(&dropped_sprite_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        if let Some(vertices) = &crack_vertices {
            g.queue
                .write_buffer(&g.crack_vertex, 0, bytemuck::cast_slice(vertices));
        }
        if mob_fits && mob_vertex_count > 0 {
            g.queue
                .write_buffer(&g.mob_vertex, 0, bytemuck::cast_slice(&mob_vertex_data));
        }
        let fluid_indices = match sort_fluid_quad_indices(
            &self.fluid_mesh.vertices,
            self.camera.position.to_array(),
        ) {
            Ok(indices) => indices,
            Err(error) => {
                eprintln!("beta-viewer fluid sort failed: {error}");
                Vec::new()
            }
        };
        if !fluid_indices.is_empty() {
            if let Some(upload_bytes) = fluid_frame_upload_bytes(fluid_indices.len()) {
                let contents = bytemuck::cast_slice(&fluid_indices);
                debug_assert_eq!(contents.len(), upload_bytes.indices);
                debug_assert_eq!(upload_bytes.vertex, 0);
                g.queue.write_buffer(&g.fluid_index, 0, contents);
            } else {
                eprintln!("beta-viewer fluid index upload size overflow");
            }
        }
        g.fluid_index_count = match u32::try_from(fluid_indices.len()) {
            Ok(count) => count,
            Err(_) => {
                eprintln!("beta-viewer fluid index count exceeds u32 draw range");
                0
            }
        };
        if let Ok(m) = self
            .camera
            .view_projection(g.config.width as f32 / g.config.height as f32)
        {
            g.queue.write_buffer(
                &g.camera_buffer,
                0,
                bytemuck::cast_slice(&m.to_cols_array()),
            )
        }
        let furnace_open = self.furnace_screen.is_open();
        let show_hud =
            !self.inventory_screen.is_open() && !self.crafting_table.is_open() && !furnace_open;
        // Native full-screen overlays: `uq.c` is updated once per rendered
        // frame (not per game tick) and only while the HUD is drawn. The
        // brightness input is a bounded approximation of `sn.a(F)F`: the
        // camera block's light sample with the accepted sky subtraction; eye
        // interpolation and the native minimum brightness are not claimed.
        let pumpkin_blur_drawn = if show_hud {
            let position = self.camera.position;
            let brightness = self
                .block_scene
                .block(
                    position.x.floor() as i32,
                    position.y.floor() as i32,
                    position.z.floor() as i32,
                )
                .ok()
                .flatten()
                .and_then(|state| {
                    sample_brightness(
                        state.block_light,
                        state.sky_light,
                        self.sky_subtraction,
                        0,
                        self.light_dimension,
                    )
                    .ok()
                })
                .unwrap_or(1.0);
            self.vignette.tick(brightness);
            let scale = hud::gui_scale(g.config.width, g.config.height);
            let logical_width = g.config.width.div_ceil(scale) as f32;
            let logical_height = g.config.height.div_ceil(scale) as f32;
            let mut vertices = overlay_clip_vertices(
                self.vignette.vertices(logical_width, logical_height),
                logical_width,
                logical_height,
            )
            .to_vec();
            let pumpkin =
                pumpkin_blur_visible(self.fall_health.as_ref().and_then(|armor| armor.slots[3]));
            if pumpkin {
                vertices.extend_from_slice(&overlay_clip_vertices(
                    hud_overlay::pumpkin_blur_vertices(logical_width, logical_height),
                    logical_width,
                    logical_height,
                ));
            }
            g.queue
                .write_buffer(&g.overlay_vertex, 0, bytemuck::cast_slice(&vertices));
            pumpkin
        } else {
            false
        };
        let heart_animation = self.fall_health.as_ref().map_or(
            hud::HeartAnimation {
                tick: self.hud_tick,
                health: i32::from(self.saved_health),
                previous_health: i32::from(self.saved_health),
                hurt_timer: 0,
            },
            |state| hud::HeartAnimation {
                tick: self.hud_tick,
                health: state.health.health,
                previous_health: state.health.previous_health,
                hurt_timer: state.health.hurt_timer,
            },
        );
        let (hud_gui, mut hud_icons) = hud::native_vertices_with_heart_animation(
            g.config.width,
            g.config.height,
            hud::gui_scale(g.config.width, g.config.height),
            self.inventory.selected_hotbar(),
            heart_animation,
        );
        let submerged = !self.controller.debug_flight
            && drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                self.block_scene.block(x, y, z).ok().flatten()
            })
            .unwrap_or(false);
        hud_icons.extend(hud::air_bubble_vertices(
            g.config.width,
            g.config.height,
            hud::gui_scale(g.config.width, g.config.height),
            self.air,
            submerged,
        ));
        if let Some(armor) = self.fall_health.as_ref()
            && let Some(score) = beta_core::armor_equipment::armor_score(&armor.slots)
        {
            hud_icons.extend(beta_viewer::armor_hud::armor_vertices(
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
                i32::from(score),
            ));
        }
        let hud_icon_count = hud_icons.len() as u32;
        g.queue
            .write_buffer(&g.hud_gui_vertex, 0, bytemuck::cast_slice(&hud_gui));
        g.queue
            .write_buffer(&g.hud_icons_vertex, 0, bytemuck::cast_slice(&hud_icons));
        let table_open = self.crafting_table.is_open();
        let inventory_open = self.inventory_screen.is_open() || table_open || furnace_open;
        let cursor_stack = if table_open {
            self.crafting_table.cursor_stack()
        } else if furnace_open {
            self.furnace_screen.cursor_stack()
        } else {
            self.inventory_screen.cursor_stack()
        };
        let (craft_cubes, craft_terrain, craft_items, craft_counts) = if table_open {
            let scale = hud::gui_scale(g.config.width, g.config.height);
            let layout =
                crafting_table_screen::native_layout(g.config.width, g.config.height, scale);
            let stacks = self
                .crafting_table
                .grid_stacks()
                .into_iter()
                .enumerate()
                .filter_map(|(index, stack)| stack.map(|stack| (layout.grid[index], stack)))
                .chain(
                    self.crafting_table
                        .result_stack()
                        .map(|stack| (layout.result, stack)),
                );
            inventory_screen::stack_vertices(stacks, g.config.width, g.config.height, scale)
        } else if self.inventory_screen.is_open() {
            inventory_screen::crafting_vertices(
                &self.inventory_screen,
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                inventory_screen::CountVertices {
                    shadow: Vec::new(),
                    foreground: Vec::new(),
                },
            )
        };
        let furnace_state = self
            .furnace_screen
            .position()
            .and_then(|position| self.furnace_runtime.state(position));
        let (furnace_cubes, furnace_terrain, furnace_items, furnace_counts) =
            if furnace_open && let Some(state) = furnace_state {
                let scale = hud::gui_scale(g.config.width, g.config.height);
                let items = furnace_screen::item_vertices(
                    state,
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    scale,
                );
                if items.unsupported_furnace > 0 {
                    log_warn!(
                        "viewer.furnace",
                        "{} native-only furnace stack(s) stay undrawn",
                        items.unsupported_furnace
                    );
                }
                (items.cubes, items.terrain, items.items, items.counts)
            } else {
                (
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    inventory_screen::CountVertices {
                        shadow: Vec::new(),
                        foreground: Vec::new(),
                    },
                )
            };
        let mut inventory_panel_count = 0_u32;
        let (inventory_cube_count, inventory_terrain_count, inventory_icon_count) =
            if inventory_open {
                match inventory_screen::native_vertices(
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    hud::gui_scale(g.config.width, g.config.height),
                ) {
                    Ok(mut vertices) => {
                        vertices.terrain_cubes.extend(craft_cubes);
                        vertices.terrain_items.extend(craft_terrain);
                        vertices.items.extend(craft_items);
                        vertices.terrain_cubes.extend(furnace_cubes);
                        vertices.terrain_items.extend(furnace_terrain);
                        vertices.items.extend(furnace_items);
                        if furnace_open && let Some(state) = furnace_state {
                            let gui = furnace_screen::gui_vertices(
                                state,
                                g.config.width,
                                g.config.height,
                                hud::gui_scale(g.config.width, g.config.height),
                            );
                            vertices.panel = gui.panel;
                            vertices.panel.extend(gui.indicators);
                        }
                        inventory_panel_count = vertices.panel.len() as u32;
                        if !table_open
                            && !furnace_open
                            && let Some(armor) = self.fall_health.as_ref()
                        {
                            let scale = hud::gui_scale(g.config.width, g.config.height);
                            let layout = inventory_screen::armor_layout(
                                g.config.width,
                                g.config.height,
                                scale,
                            );
                            let stacks =
                                armor
                                    .slots
                                    .iter()
                                    .rev()
                                    .enumerate()
                                    .filter_map(|(row, piece)| {
                                        let stack = inventory_screen::armor_piece_stack((*piece)?)?;
                                        Some((layout[row], stack))
                                    });
                            let (cubes, terrain, items, _) = inventory_screen::stack_vertices(
                                stacks,
                                g.config.width,
                                g.config.height,
                                scale,
                            );
                            vertices.terrain_cubes.extend(cubes);
                            vertices.terrain_items.extend(terrain);
                            vertices.items.extend(items);
                        }
                        g.queue.write_buffer(
                            &g.inventory_vertex,
                            0,
                            bytemuck::cast_slice(&vertices.panel),
                        );
                        if !vertices.terrain_cubes.is_empty() {
                            g.queue.write_buffer(
                                &g.inventory_terrain_cubes_vertex,
                                0,
                                bytemuck::cast_slice(&vertices.terrain_cubes),
                            );
                        }
                        if !vertices.items.is_empty() {
                            g.queue.write_buffer(
                                &g.inventory_icons_vertex,
                                0,
                                bytemuck::cast_slice(&vertices.items),
                            );
                        }
                        if !vertices.terrain_items.is_empty() {
                            g.queue.write_buffer(
                                &g.inventory_terrain_icons_vertex,
                                0,
                                bytemuck::cast_slice(&vertices.terrain_items),
                            );
                        }
                        (
                            vertices.terrain_cubes.len() as u32,
                            vertices.terrain_items.len() as u32,
                            vertices.items.len() as u32,
                        )
                    }
                    Err(error) => {
                        eprintln!("beta-viewer inventory render rejected: {error}");
                        (0, 0, 0)
                    }
                }
            } else {
                (0, 0, 0)
            };
        let (hotbar_cube_count, hotbar_terrain_count, hotbar_items_count) = if show_hud {
            let (terrain, items) = inventory_screen::hotbar_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
            );
            if !terrain.is_empty() {
                g.queue
                    .write_buffer(&g.hotbar_terrain_vertex, 0, bytemuck::cast_slice(&terrain));
            }
            if !items.is_empty() {
                g.queue
                    .write_buffer(&g.hotbar_items_vertex, 0, bytemuck::cast_slice(&items));
            }
            let cubes = inventory_screen::hotbar_cube_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
            );
            if !cubes.is_empty() {
                g.queue.write_buffer(
                    &g.hotbar_terrain_cubes_vertex,
                    0,
                    bytemuck::cast_slice(&cubes),
                );
            }
            (cubes.len() as u32, terrain.len() as u32, items.len() as u32)
        } else {
            (0, 0, 0)
        };
        let (cursor_cube_count, cursor_terrain_count, cursor_items_count, cursor_counts) =
            if inventory_open {
                if let Some(mouse) = self.cursor_position {
                    let layout = inventory_screen::native_layout(
                        g.config.width,
                        g.config.height,
                        hud::gui_scale(g.config.width, g.config.height),
                    );
                    let (terrain, items, counts) = inventory_screen::cursor_vertices(
                        cursor_stack,
                        g.config.width,
                        g.config.height,
                        hud::gui_scale(g.config.width, g.config.height),
                        mouse,
                        (layout.panel.x, layout.panel.y),
                    );
                    if !terrain.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_terrain_vertex,
                            0,
                            bytemuck::cast_slice(&terrain),
                        );
                    }
                    if !items.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_items_vertex,
                            0,
                            bytemuck::cast_slice(&items),
                        );
                    }
                    let cubes = inventory_screen::cursor_cube_vertices(
                        cursor_stack,
                        g.config.width,
                        g.config.height,
                        hud::gui_scale(g.config.width, g.config.height),
                        mouse,
                    );
                    if !cubes.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_terrain_cubes_vertex,
                            0,
                            bytemuck::cast_slice(&cubes),
                        );
                    }
                    (
                        cubes.len() as u32,
                        terrain.len() as u32,
                        items.len() as u32,
                        counts,
                    )
                } else {
                    (
                        0,
                        0,
                        0,
                        inventory_screen::CountVertices {
                            shadow: Vec::new(),
                            foreground: Vec::new(),
                        },
                    )
                }
            } else {
                (
                    0,
                    0,
                    0,
                    inventory_screen::CountVertices {
                        shadow: Vec::new(),
                        foreground: Vec::new(),
                    },
                )
            };
        let mut durability = if inventory_open || show_hud {
            inventory_screen::durability_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
                !inventory_open,
            )
        } else {
            Vec::new()
        };
        if self.inventory_screen.is_open()
            && let Some(armor) = self.fall_health.as_ref()
        {
            let scale = hud::gui_scale(g.config.width, g.config.height);
            let layout = inventory_screen::armor_layout(g.config.width, g.config.height, scale);
            for (row, piece) in armor.slots.iter().rev().enumerate() {
                if let Some(piece) = piece
                    && let Some(stack) = inventory_screen::armor_piece_stack(*piece)
                {
                    inventory_screen::append_durability_vertices(
                        &mut durability,
                        stack,
                        layout[row].x,
                        layout[row].y,
                        scale,
                        (g.config.width, g.config.height),
                    );
                }
            }
        }
        if furnace_open && let Some(state) = furnace_state {
            let scale = hud::gui_scale(g.config.width, g.config.height);
            let layout = furnace_screen::native_layout(g.config.width, g.config.height, scale);
            for slot in 0..furnace_screen::FURNACE_CONTAINER_SLOTS {
                if let Some(stack) = state.slot(slot).and_then(|stack| stack.to_item_stack()) {
                    inventory_screen::append_durability_vertices(
                        &mut durability,
                        stack,
                        layout.furnace[slot].x,
                        layout.furnace[slot].y,
                        scale,
                        (g.config.width, g.config.height),
                    );
                }
            }
        }
        let inventory_durability_count = durability.len() as u32;
        if inventory_open && let (Some(stack), Some(mouse)) = (cursor_stack, self.cursor_position) {
            let scale = hud::gui_scale(g.config.width, g.config.height);
            let s = scale.max(1) as f32;
            inventory_screen::append_durability_vertices(
                &mut durability,
                stack,
                mouse.0 - 8.0 * s,
                mouse.1 - 8.0 * s,
                scale,
                (g.config.width, g.config.height),
            );
        }
        let durability_count = durability.len() as u32;
        assert!(durability.len() <= 41 * 3 * 6);
        if !durability.is_empty() {
            g.queue
                .write_buffer(&g.durability_vertex, 0, bytemuck::cast_slice(&durability));
        }
        let count_pass = if inventory_open || show_hud {
            let counts = inventory_screen::count_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale(g.config.width, g.config.height),
                !inventory_open,
            );
            if !counts.shadow.is_empty() {
                g.queue.write_buffer(
                    &g.count_shadow_vertex,
                    0,
                    bytemuck::cast_slice(&counts.shadow),
                );
            }
            if !counts.foreground.is_empty() {
                g.queue.write_buffer(
                    &g.count_foreground_vertex,
                    0,
                    bytemuck::cast_slice(&counts.foreground),
                );
            }
            let mut counts = counts;
            counts.shadow.extend(craft_counts.shadow);
            counts.foreground.extend(craft_counts.foreground);
            counts.shadow.extend(furnace_counts.shadow);
            counts.foreground.extend(furnace_counts.foreground);
            counts.shadow.extend(cursor_counts.shadow);
            counts.foreground.extend(cursor_counts.foreground);
            if !counts.shadow.is_empty() {
                g.queue.write_buffer(
                    &g.count_shadow_vertex,
                    0,
                    bytemuck::cast_slice(&counts.shadow),
                );
            }
            if !counts.foreground.is_empty() {
                g.queue.write_buffer(
                    &g.count_foreground_vertex,
                    0,
                    bytemuck::cast_slice(&counts.foreground),
                );
            }
            (counts.shadow.len() as u32, counts.foreground.len() as u32)
        } else {
            (0, 0)
        };
        // The sky clear color follows the 20 Hz weather clock; static terrain
        // meshes keep their load-time saved-light subtraction.
        let current_sky_subtraction = self
            .weather_runtime
            .sky(self.controller.interpolation() as f32)
            .map_or(self.sky_subtraction, |sample| sample.subtraction);
        let clear_color = sky_clear_color(current_sky_subtraction);
        match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let mut e = g.device.create_command_encoder(&Default::default());
                {
                    let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Beta scene"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(clear_color),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &g.depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    p.set_pipeline(&g.pipeline);
                    // The opt-in mipmapped terrain path uses the padded atlas;
                    // every other draw keeps the native 256x256 atlas bind.
                    p.set_bind_group(
                        0,
                        if g.terrain_mipmapped {
                            &g.terrain_bind
                        } else {
                            &g.bind
                        },
                        &[],
                    );
                    for section in g.section_meshes.values() {
                        p.set_vertex_buffer(0, section.vertex.slice(..));
                        p.set_index_buffer(section.index.slice(..), wgpu::IndexFormat::Uint32);
                        p.draw_indexed(0..section.index_count, 0, 0..1);
                    }
                    p.set_bind_group(0, &g.bind, &[]);
                    // Textured mobs use the opaque terrain pipeline (alpha
                    // discard, no blend) after terrain and before dropped items.
                    if mob_fits && mob_vertex_count > 0 {
                        let mut first = 0;
                        for (kind, count) in mob_counts.iter().enumerate() {
                            if *count > 0 {
                                p.set_bind_group(0, &g.mob_binds[kind], &[]);
                                p.set_vertex_buffer(0, g.mob_vertex.slice(..));
                                p.draw(first..first + count, 0..1);
                            }
                            first += count;
                        }
                        p.set_bind_group(0, &g.bind, &[]);
                    }
                    if let Some(buffer) = &dropped_buffer {
                        p.set_vertex_buffer(0, buffer.slice(..));
                        p.draw(0..dropped_vertices.len() as u32, 0..1);
                    }
                    if let Some(buffer) = &dropped_sprite_buffer {
                        p.set_bind_group(0, &g.items_bind, &[]);
                        p.set_vertex_buffer(0, buffer.slice(..));
                        p.draw(0..dropped_sprite_vertices.len() as u32, 0..1);
                        p.set_bind_group(0, &g.bind, &[]);
                    }
                    if crack_vertices.is_some() {
                        p.set_pipeline(&g.crack_pipeline);
                        p.set_vertex_buffer(0, g.crack_vertex.slice(..));
                        p.draw(0..36, 0..1);
                    }
                    if g.fluid_vertex_count > 0 {
                        p.set_pipeline(&g.fluid_pipeline);
                        p.set_vertex_buffer(0, g.fluid_vertex.slice(..));
                        p.set_index_buffer(g.fluid_index.slice(..), wgpu::IndexFormat::Uint32);
                        p.draw_indexed(0..g.fluid_index_count, 0, 0..1);
                    }
                    // Separate translucent portal pass: own pipeline and
                    // buffer, submitted after water and before the HUD. Depth
                    // write stays disabled and the scene depth is only read.
                    if g.portal_vertex_count > 0 {
                        p.set_pipeline(&g.portal_pipeline);
                        p.set_vertex_buffer(0, g.portal_vertex.slice(..));
                        p.draw(0..g.portal_vertex_count, 0..1);
                    }
                    if inventory_open {
                        p.set_pipeline(&g.hud_pipeline);
                        p.set_bind_group(
                            0,
                            if table_open {
                                &g.crafting_bind
                            } else if furnace_open {
                                &g.furnace_bind
                            } else {
                                &g.inventory_bind
                            },
                            &[],
                        );
                        p.set_vertex_buffer(0, g.inventory_vertex.slice(..));
                        p.draw(0..inventory_panel_count, 0..1);
                        if inventory_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_terrain_cubes_vertex.slice(..));
                            p.draw(0..inventory_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if inventory_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_terrain_icons_vertex.slice(..));
                            p.draw(0..inventory_terrain_count, 0..1);
                        }
                        if inventory_icon_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_icons_vertex.slice(..));
                            p.draw(0..inventory_icon_count, 0..1);
                        }
                        if inventory_durability_count > 0 {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(0..inventory_durability_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if cursor_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_terrain_cubes_vertex.slice(..));
                            p.draw(0..cursor_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if cursor_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_terrain_vertex.slice(..));
                            p.draw(0..cursor_terrain_count, 0..1);
                        }
                        if cursor_items_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_items_vertex.slice(..));
                            p.draw(0..cursor_items_count, 0..1);
                        }
                        if durability_count > inventory_durability_count {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(inventory_durability_count..durability_count, 0..1);
                        }
                        if count_pass.0 > 0 {
                            p.set_pipeline(&g.hud_shadow_pipeline);
                            p.set_bind_group(0, &g.font_bind, &[]);
                            p.set_vertex_buffer(0, g.count_shadow_vertex.slice(..));
                            p.draw(0..count_pass.0, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                            p.set_vertex_buffer(0, g.count_foreground_vertex.slice(..));
                            p.draw(0..count_pass.1, 0..1);
                        }
                    } else if show_hud {
                        // Native overlay order inside `uq.a(FZII)V`: vignette
                        // first, then the pumpkin blur, both before the
                        // hotbar. The vignette has its own multiply-style
                        // blend; the pumpkin blur reuses the alpha-blended
                        // HUD cube pipeline.
                        p.set_pipeline(&g.vignette_pipeline);
                        p.set_bind_group(0, &g.vignette_bind, &[]);
                        p.set_vertex_buffer(0, g.overlay_vertex.slice(..));
                        p.draw(0..6, 0..1);
                        if pumpkin_blur_drawn {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.pumpkinblur_bind, &[]);
                            p.draw(6..12, 0..1);
                        }
                        p.set_pipeline(&g.hud_pipeline);
                        p.set_bind_group(0, &g.gui_bind, &[]);
                        p.set_vertex_buffer(0, g.hud_gui_vertex.slice(..));
                        p.draw(0..12, 0..1);
                        p.set_bind_group(0, &g.icons_bind, &[]);
                        p.set_vertex_buffer(0, g.hud_icons_vertex.slice(..));
                        p.draw(0..hud_icon_count, 0..1);
                        if hotbar_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_terrain_cubes_vertex.slice(..));
                            p.draw(0..hotbar_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if hotbar_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_terrain_vertex.slice(..));
                            p.draw(0..hotbar_terrain_count, 0..1);
                        }
                        if hotbar_items_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_items_vertex.slice(..));
                            p.draw(0..hotbar_items_count, 0..1);
                        }
                        if durability_count > 0 {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(0..durability_count, 0..1);
                        }
                        if count_pass.0 > 0 {
                            p.set_pipeline(&g.hud_shadow_pipeline);
                            p.set_bind_group(0, &g.font_bind, &[]);
                            p.set_vertex_buffer(0, g.count_shadow_vertex.slice(..));
                            p.draw(0..count_pass.0, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                            p.set_vertex_buffer(0, g.count_foreground_vertex.slice(..));
                            p.draw(0..count_pass.1, 0..1);
                        }
                    }
                }
                g.queue.submit([e.finish()]);
                g.queue.present(frame)
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Some(window) = window {
                    match g.instance.create_surface(window) {
                        Ok(surface) => {
                            surface.configure(&g.device, &g.config);
                            g.surface = surface;
                        }
                        Err(error) => {
                            eprintln!("beta-viewer could not recreate lost surface: {error}")
                        }
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Outdated => g.surface.configure(&g.device, &g.config),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            wgpu::CurrentSurfaceTexture::Validation => {
                eprintln!("beta-viewer surface validation failure")
            }
        }
    }
}

fn drop_item_is_renderable(mappings: &[BlockMapping], id: u16, metadata: u8) -> bool {
    dropped_sprite_tile(id, u16::from(metadata)).is_some()
        || mappings.iter().any(|m| {
            u16::from(m.key.id) == id && m.key.metadata == metadata && m.is_renderable_cube()
        })
}

fn dropped_sprite_uses_terrain(id: u16) -> bool {
    matches!(id, 6 | 18 | 50)
}

fn dropped_sprite_tile(id: u16, damage: u16) -> Option<u8> {
    // Sapling and leaf drops use the native terrain icon as a visible fallback.
    // Leaf block faces are alpha-rendered (not eligible for the opaque cube path),
    // and this viewer has no native dropped-entity geometry capture for leaves.
    if !matches!(
        id,
        6 | 18 | 50 | 263 | 264 | 295 | 296 | 318 | 332 | 337 | 348
    ) {
        return None;
    }
    let rect = inventory_screen::item_icon_uv(id, damage).ok()?;
    Some((rect.y as u8 / 16) * 16 + (rect.x as u8 / 16))
}

/// Unlit (61) and lit (62) furnace blocks share the same container.
fn is_furnace_block(id: u8) -> bool {
    matches!(id, 61 | 62)
}

/// Furnace tick gate: the open furnace always ticks; other furnaces tick only
/// while they are near the player and still exist as a furnace block.
fn furnace_should_tick(
    position: [i32; 3],
    open: Option<[i32; 3]>,
    player: [f64; 3],
    block: Option<BlockData>,
) -> bool {
    if open == Some(position) {
        return true;
    }
    furnace_runtime::is_near(player, position, furnace_runtime::NEARBY_RADIUS)
        && block.is_some_and(|block| is_furnace_block(block.id))
}
impl App {
    /// Events are forwarded by `Client`; `App` is no longer an
    /// `ApplicationHandler` of its own.
    fn handle_window_event(&mut self, e: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                self.last = Instant::now();
                self.mouse_delta.clear();
                if !focused {
                    self.mining_held = false;
                    self.mining.reset();
                    let _ = self.inventory_screen.focus_lost(&mut self.inventory);
                    let _ = self.crafting_table.close(&mut self.inventory);
                    let _ = self.furnace_screen.focus_lost(&mut self.inventory);
                    self.controls = Controls::default();
                    self.wheel_input.clear();
                    self.controller.clear_clock();
                    self.controller
                        .sync_flight_position(self.camera.position.to_array());
                    self.captured = false;
                    if let Some(w) = &self.window {
                        w.set_cursor_visible(true);
                        let _ = w.set_cursor_grab(CursorGrabMode::None);
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(g) = self.gpu.as_mut()
                    && sz.width > 0
                    && sz.height > 0
                {
                    g.config.width = sz.width;
                    g.config.height = sz.height;
                    g.surface.configure(&g.device, &g.config);
                    g.depth = depth(&g.device, sz)
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_position = Some((position.x as f32, position.y as f32));
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.mining_held = false;
                self.mining.reset();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if self.focused
                && (self.inventory_screen.is_open()
                    || self.crafting_table.is_open()
                    || self.furnace_screen.is_open()) =>
            {
                let Some((x, y)) = self.cursor_position else {
                    return;
                };
                let Some(g) = self.gpu.as_ref() else {
                    return;
                };
                let right = match button {
                    MouseButton::Left => false,
                    MouseButton::Right => true,
                    _ => return,
                };
                let scale = hud::gui_scale(g.config.width, g.config.height);
                if self.furnace_screen.is_open() {
                    match self
                        .furnace_screen
                        .hit_at(g.config.width, g.config.height, scale, x, y)
                    {
                        Some(furnace_screen::FurnaceHit::Furnace(slot)) => {
                            if let Some(position) = self.furnace_screen.position()
                                && let Some(state) = self.furnace_runtime.state_mut(position)
                            {
                                self.furnace_screen.click_furnace(state, slot, right);
                            }
                        }
                        Some(furnace_screen::FurnaceHit::Player(slot)) => {
                            self.furnace_screen
                                .click_player(&mut self.inventory, slot, right);
                        }
                        None => {}
                    }
                    return;
                }
                if self.crafting_table.is_open() {
                    if let Some(hit) =
                        self.crafting_table
                            .slot_at(g.config.width, g.config.height, scale, x, y)
                    {
                        self.crafting_table.click_slot(hit, right);
                    } else {
                        let layout = crafting_table_screen::native_layout(
                            g.config.width,
                            g.config.height,
                            scale,
                        );
                        let margin = scale.max(1) as f32;
                        if let Some(slot) = layout.main_inventory.iter().position(|r| {
                            x >= r.x - margin
                                && x < r.x + r.width + margin
                                && y >= r.y - margin
                                && y < r.y + r.height + margin
                        }) {
                            self.crafting_table
                                .click_main(&mut self.inventory, slot, right);
                        }
                    }
                    return;
                }
                if let Some(slot) = self.inventory_screen.armor_slot_at(
                    g.config.width,
                    g.config.height,
                    scale,
                    x,
                    y,
                ) {
                    if let Some(armor) = self.fall_health.as_mut() {
                        self.inventory_screen.click_armor(&mut armor.slots, slot);
                    }
                } else if let Some(hit) = self.inventory_screen.crafting_slot_at(
                    g.config.width,
                    g.config.height,
                    scale,
                    x,
                    y,
                ) {
                    self.inventory_screen
                        .click_crafting(&mut self.inventory, hit, right);
                } else if let Some(slot) =
                    self.inventory_screen
                        .slot_at(g.config.width, g.config.height, scale, x, y)
                {
                    self.inventory_screen
                        .click(&mut self.inventory, slot, right);
                }
            }
            WindowEvent::MouseInput { state, button, .. }
                if state == ElementState::Pressed
                    && self.focused
                    && self.captured
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open() =>
            {
                let breaking = match button {
                    MouseButton::Left => true,
                    MouseButton::Right => false,
                    _ => return,
                };
                if !breaking {
                    self.update_aimed_target();
                    if let Some(hit) = self.aimed_hit.filter(|hit| is_furnace_block(hit.id)) {
                        let position = [hit.x, hit.y, hit.z];
                        if let Err(error) = self.furnace_runtime.ensure(position) {
                            self.target_status = format!("furnace rejected: {error}");
                            return;
                        }
                        self.furnace_screen.open_at(position);
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if let Some(window) = &self.window {
                            window.set_cursor_visible(true);
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if self.aimed_hit.is_some_and(|hit| hit.id == 58) {
                        self.crafting_table.open();
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if let Some(window) = &self.window {
                            window.set_cursor_visible(true);
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if let (Some(hit), Some(stack)) =
                        (self.aimed_hit, self.inventory.selected_stack())
                        && let Some(result) = bonemeal_crop_runtime::use_on_crop(
                            stack,
                            hit.id,
                            hit.metadata,
                            hit.face,
                            false,
                        )
                    {
                        let mut inventory = self.inventory.clone();
                        let slot = usize::from(inventory.selected_hotbar());
                        if inventory.set_slot(slot, result.held_after).is_err() {
                            self.target_status = "bone meal inventory update rejected".into();
                            return;
                        }
                        if let Some(age) = result.metadata_write
                            && let Err(error) =
                                self.publish_natural_block((hit.x, hit.y, hit.z), hit.id, age)
                        {
                            self.target_status = format!("bone meal update rejected: {error}");
                            return;
                        }
                        self.inventory = inventory;
                        return;
                    }
                }
                if breaking {
                    self.update_aimed_target();
                    // Native click priority: an entity under the crosshair is
                    // attacked before block mining starts.
                    if self.try_attack_mob() {
                        return;
                    }
                    self.mining_held = true;
                    if self
                        .aimed_hit
                        .and_then(|hit| self.mining_increment(hit))
                        .is_some_and(|value| value >= 1.0)
                        && let Err(error) = self.interact(true)
                    {
                        self.target_status = format!("action rejected: {error}");
                    }
                    return;
                }
                if !breaking {
                    self.update_aimed_target();
                    let target = if let Some(hit) = self.aimed_hit {
                        food_runtime::FoodTarget::Block {
                            id: hit.id,
                            metadata: hit.metadata,
                        }
                    } else if self.target_status == "no target" {
                        food_runtime::FoodTarget::Miss
                    } else {
                        food_runtime::FoodTarget::Unsupported
                    };
                    if let Some(health) = &mut self.fall_health
                        && food_runtime::use_selected_food_after_block(
                            &mut self.inventory,
                            &mut health.health,
                            target,
                        )
                    {
                        self.saved_health = health.health.health.clamp(0, 20) as i16;
                        return;
                    }
                }
                if let Err(error) = self.interact(breaking) {
                    self.target_status = format!("action rejected: {error}");
                    if let Some(window) = &self.window {
                        window.set_title(&format!(
                            "Beta 1.7.3 sandbox — LMB break / RMB place | {} | {}",
                            self.target_status, HUD_NOTICE
                        ));
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if self.focused
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open() =>
            {
                let step = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => {
                        self.wheel_input.line_event(f64::from(y))
                    }
                    winit::event::MouseScrollDelta::PixelDelta(position) => {
                        self.wheel_input.pixel_event(position.y)
                    }
                };
                if let Some(step) = step {
                    hotbar_input::wheel_step(&mut self.inventory, step);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if !self.focused {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    if self.furnace_screen.is_open() {
                        let transition = self.furnace_screen.escape(
                            &mut self.inventory,
                            pressed && code == KeyCode::Escape,
                            event.repeat,
                            self.focused,
                        );
                        if matches!(transition, furnace_screen::Transition::Closed) {
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            self.inventory_resume_capture = false;
                        }
                        return;
                    }
                    if self.crafting_table.is_open() {
                        if code == KeyCode::Escape && pressed && !event.repeat {
                            let returned = self.crafting_table.close(&mut self.inventory);
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if returned
                                && self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            if returned {
                                self.inventory_resume_capture = false;
                            }
                        }
                        return;
                    }
                    let transition = self.inventory_screen.key_event(
                        code == KeyCode::KeyE,
                        code == KeyCode::Escape,
                        pressed,
                        event.repeat,
                        self.focused,
                    );
                    if matches!(transition, inventory_screen::Transition::Opened) {
                        self.controls = Controls::default();
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.mouse_delta.clear();
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(true);
                            let _ = w.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if matches!(transition, inventory_screen::Transition::Closed) {
                        let cursor_returned =
                            self.inventory_screen.return_cursor(&mut self.inventory);
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if cursor_returned
                            && self.inventory_resume_capture
                            && let Some(w) = &self.window
                            && w.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                        {
                            w.set_cursor_visible(false);
                            self.captured = true;
                        }
                        self.inventory_resume_capture = false;
                        return;
                    }
                    if matches!(transition, inventory_screen::Transition::ReleasedCapture) {
                        self.mining_held = false;
                        self.mining.reset();
                        self.captured = false;
                        self.mouse_delta.clear();
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(true);
                            let _ = w.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if self.inventory_screen.is_open() {
                        return;
                    }
                    let number = match code {
                        KeyCode::Digit1 => Some(1),
                        KeyCode::Digit2 => Some(2),
                        KeyCode::Digit3 => Some(3),
                        KeyCode::Digit4 => Some(4),
                        KeyCode::Digit5 => Some(5),
                        KeyCode::Digit6 => Some(6),
                        KeyCode::Digit7 => Some(7),
                        KeyCode::Digit8 => Some(8),
                        KeyCode::Digit9 => Some(9),
                        _ => None,
                    };
                    if let Some(number) = number {
                        hotbar_input::number_key(
                            &mut self.inventory,
                            number,
                            pressed,
                            event.repeat,
                            self.focused,
                        );
                    }
                    match code {
                        KeyCode::KeyW => self.controls.forward = pressed,
                        KeyCode::KeyS => self.controls.backward = pressed,
                        KeyCode::KeyA => self.controls.left = pressed,
                        KeyCode::KeyD => self.controls.right = pressed,
                        KeyCode::Space => self.controls.jump = pressed,
                        KeyCode::ShiftLeft => self.controls.sneak = pressed,
                        _ => {}
                    }
                    if pressed && !event.repeat && code == KeyCode::KeyF {
                        if self.controller.debug_flight {
                            self.controller.debug_flight = false;
                            self.controller.land_from_flight(
                                self.camera.position.to_array(),
                                -self.camera.yaw.to_degrees(),
                            );
                        } else {
                            self.controller
                                .begin_flight(self.camera.position.to_array());
                        }
                    }
                    if pressed && !event.repeat && code == KeyCode::KeyR {
                        eprintln!("viewer: reset key R pressed; returning to safe spawn");
                        self.controller.debug_flight = false;
                        self.controller.reset(self.safe_spawn);
                        self.camera.position = glam::Vec3::new(
                            self.safe_spawn[0] as f32,
                            self.safe_spawn[1] as f32 + 1.62,
                            self.safe_spawn[2] as f32,
                        );
                        self.camera.yaw = -self.controller.state.yaw_degrees.to_radians();
                    }
                    if pressed && !event.repeat && code == KeyCode::F6 {
                        self.save_disposable_copy();
                    }
                    if event.state == ElementState::Pressed
                        && code == KeyCode::Enter
                        && let Some(w) = &self.window
                    {
                        self.mouse_delta.clear();
                        let _ = w.set_cursor_grab(CursorGrabMode::Locked);
                        w.set_cursor_visible(false);
                        self.captured = true
                    }
                }
            }
            _ => {}
        }
    }
    fn handle_device_event(&mut self, event: DeviceEvent) {
        if self.captured
            && let DeviceEvent::MouseMotion { delta } = event
        {
            let (dx, dy) = self.mouse_delta.take_integer_deltas(delta.0, delta.1);
            if dx == 0 && dy == 0 {
                return;
            }
            let (native_yaw, native_pitch) = apply_native_mouse_delta(
                self.controller.state.yaw_degrees,
                self.native_pitch_degrees,
                dx,
                dy,
                self.mouse_sensitivity,
                self.invert_mouse,
            );
            self.controller.state.yaw_degrees = native_yaw;
            self.native_pitch_degrees = native_pitch;
            self.camera.yaw = -native_yaw.to_radians();
            self.camera.pitch = -self.native_pitch_degrees.to_radians();
        }
    }
    fn about_to_wait(&mut self) {
        if self.focused
            && let Some(w) = &self.window
        {
            w.request_redraw()
        }
    }

    fn screen_open(&self) -> bool {
        self.inventory_screen.is_open()
            || self.crafting_table.is_open()
            || self.furnace_screen.is_open()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    #[test]
    fn overlay_quad_maps_logical_gui_corners_to_clip_space() {
        let vertices = super::overlay_clip_vertices(
            beta_viewer::hud_overlay::pumpkin_blur_vertices(640.0, 480.0),
            640.0,
            480.0,
        );
        // Native corners (0,h) (w,h) (w,0) (0,0), expanded as (0,1,2)(0,2,3).
        assert_eq!(vertices[0].position, [-1.0, -1.0]);
        assert_eq!(vertices[1].position, [1.0, -1.0]);
        assert_eq!(vertices[2].position, [1.0, 1.0]);
        assert_eq!(vertices[5].position, [-1.0, 1.0]);
        // UVs and the tint pass through unchanged.
        assert_eq!(vertices[0].uv, [0.0, 1.0]);
        assert_eq!(vertices[2].uv, [1.0, 0.0]);
        assert!(vertices.iter().all(|vertex| vertex.tint == [1.0; 3]));
        // A degenerate logical size stays finite.
        let zero = super::overlay_clip_vertices(
            beta_viewer::hud_overlay::pumpkin_blur_vertices(0.0, 0.0),
            0.0,
            0.0,
        );
        assert!(
            zero.iter()
                .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
        );
    }

    #[test]
    fn pumpkin_blur_gate_reads_armor_slot_three_and_is_dormant_for_real_armor() {
        use beta_core::armor_equipment::ArmorPiece;
        assert!(!super::pumpkin_blur_visible(None));
        assert!(!super::pumpkin_blur_visible(ArmorPiece::new(298, 0)));
        // `read_armor` only accepts 298..=317, so a pumpkin helmet cannot be
        // represented today; the native gate itself is proven with a literal.
        assert!(super::pumpkin_blur_visible(Some(ArmorPiece {
            id: 86,
            damage: 0
        })));
        assert!(!super::pumpkin_blur_visible(Some(ArmorPiece {
            id: 87,
            damage: 0
        })));
    }

    #[test]
    fn gravel_flint_passes_the_production_drop_renderability_gate() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 318, 0));
        assert!(!super::drop_item_is_renderable(&mappings, 318, 1));
        assert!(!super::drop_item_is_renderable(&mappings, 999, 0));
        let sprite = super::dropped_item_mesh::sprite(6, [0.0; 3], 0.0, 0, 0.0, 0.0, 1.0)
            .expect("production flint sprite tile");
        assert_eq!(sprite.len(), 6);
    }

    #[test]
    fn furnace_interaction_gate_accepts_unlit_and_lit_blocks_only() {
        assert!(super::is_furnace_block(61));
        assert!(super::is_furnace_block(62));
        for id in [0, 4, 58, 60, 63, 255] {
            assert!(!super::is_furnace_block(id), "block {id}");
        }
    }

    #[test]
    fn furnace_tick_gate_uses_open_screen_and_nearby_furnace_block() {
        let player = [10.0, 64.0, 10.0];
        let furnace = beta_core::chunk::BlockData {
            id: 61,
            ..Default::default()
        };
        let lit = beta_core::chunk::BlockData {
            id: 62,
            ..Default::default()
        };
        let stone = beta_core::chunk::BlockData {
            id: 1,
            ..Default::default()
        };
        // The open furnace ticks regardless of distance or block state.
        assert!(super::furnace_should_tick(
            [0, 64, 0],
            Some([0, 64, 0]),
            player,
            None
        ));
        // Nearby furnace blocks tick, lit or unlit.
        assert!(super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(furnace)
        ));
        assert!(super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(lit)
        ));
        // Too far, absent or non-furnace blocks do not.
        assert!(!super::furnace_should_tick(
            [10, 64, 19],
            None,
            player,
            Some(furnace)
        ));
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            None
        ));
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            None,
            player,
            Some(stone)
        ));
        // A different open furnace does not activate this one.
        assert!(!super::furnace_should_tick(
            [10, 64, 12],
            Some([1, 2, 3]),
            player,
            None
        ));
    }

    #[test]
    fn snowballs_and_glowstone_dust_pass_drop_renderability_gate() {
        let mappings = [];
        for id in [332, 348] {
            assert!(super::drop_item_is_renderable(&mappings, id, 0));
            assert!(!super::drop_item_is_renderable(&mappings, id, 1));
        }
    }

    #[test]
    fn torch_drop_passes_the_production_sprite_gate() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 50, 0));
        assert!(!super::drop_item_is_renderable(&mappings, 50, 1));
        let sprite = super::dropped_item_mesh::sprite(80, [0.0; 3], 0.0, 0, 0.0, 0.0, 1.0)
            .expect("production torch sprite tile");
        assert_eq!(sprite.len(), 6);
        assert!(super::dropped_sprite_uses_terrain(50));
        assert!(!super::dropped_sprite_uses_terrain(318));
        assert_eq!(super::dropped_sprite_tile(50, 0), Some(80));
        assert_eq!(super::dropped_sprite_tile(318, 0), Some(6));

        let mut entities = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(41),
            beta_core::java_random::JavaRandom::new(42),
        );
        super::drop_runtime::spawn(
            &mut entities,
            [8, 10, 8],
            (50, 5),
            None,
            &mut rng,
            &mut visual_rng,
            |id, metadata| super::drop_item_is_renderable(&mappings, id, metadata),
        );
        assert_eq!(entities.items().len(), 1);
        assert_eq!(entities.items()[0].stack.id(), 50);
    }

    #[test]
    fn native_leaf_drops_pass_the_production_gate_and_use_terrain_tiles() {
        let mappings = [];
        assert!(super::drop_item_is_renderable(&mappings, 6, 0));
        assert!(super::drop_item_is_renderable(&mappings, 6, 3));
        assert!(super::drop_item_is_renderable(&mappings, 18, 0));
        assert!(super::drop_item_is_renderable(&mappings, 18, 3));
        assert!(!super::drop_item_is_renderable(&mappings, 6, 4));
        assert_eq!(super::dropped_sprite_tile(6, 0), Some(15));
        assert_eq!(super::dropped_sprite_tile(6, 1), Some(63));
        assert_eq!(super::dropped_sprite_tile(6, 2), Some(79));
        assert_eq!(super::dropped_sprite_tile(6, 3), Some(15));
        assert_eq!(super::dropped_sprite_tile(18, 1), Some(132));
        assert_eq!(super::dropped_sprite_tile(18, 5), Some(132));
        assert!(super::dropped_sprite_uses_terrain(6));
        assert!(super::dropped_sprite_uses_terrain(18));

        let mut entities = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(42),
        );
        super::drop_runtime::spawn(
            &mut entities,
            [8, 10, 8],
            (18, 2),
            Some(359),
            &mut rng,
            &mut visual_rng,
            |id, metadata| super::drop_item_is_renderable(&mappings, id, metadata),
        );
        assert_eq!(entities.items().len(), 1);
        assert_eq!(
            entities.items()[0].stack,
            beta_core::items::ItemStack::new(18, 1, 2).unwrap()
        );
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
    fn fluid_upload_is_skipped_only_for_identical_chunk_meshes() {
        let vertex = beta_view::fluid::Vertex {
            position: [0.0, 1.0, 2.0],
            uv: [0.25, 0.5],
            color: 0x12345678,
        };
        let original = super::FluidMesh {
            vertices: vec![vertex],
        };
        let cache = BTreeMap::from([((0, 0), original.clone())]);
        assert!(!super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(original.clone())), ((1, 0), None)]
        ));
        assert!(super::fluid_cache_changed(&cache, &[((0, 0), None)]));
        let mut changed = original.clone();
        changed.vertices[0].color ^= 1;
        assert!(super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(changed))]
        ));
        let mut signed_zero = original;
        signed_zero.vertices[0].position[0] = -0.0;
        assert!(super::fluid_cache_changed(
            &cache,
            &[((0, 0), Some(signed_zero))]
        ));
    }

    #[test]
    fn options_select_native_default_and_peaceful_difficulty() {
        use beta_viewer::settings::Options;
        assert_eq!(Options::parse("music:1.0\n").settings.difficulty, 2);
        assert_eq!(Options::parse("difficulty:0\n").settings.difficulty, 0);
        assert_eq!(Options::parse("difficulty:3\n").settings.difficulty, 3);
        assert_eq!(Options::parse("difficulty:4\n").settings.difficulty, 3);
        assert_eq!(Options::parse("difficulty:bad\n").settings.difficulty, 2);
    }
    use super::{
        ATLAS_MIP_LEVELS, ChunkFluidMeshCache, FluidMesh, LightDimension, Mesh, NATIVE_TILE_SIZE,
        NativeAtlasMips, PADDED_ATLAS_DIMENSION, PADDED_TILE_GUTTER, PADDED_TILE_PITCH,
        PaddedAtlas, SectionMeshCache, Vertex, build_atlas_mips, captured_horizontal_water_edit,
        captured_seed_action_for_edit, downsample_half, fluid_frame_upload_bytes,
        interaction_shape, local_world_manifest_path, native_packed_vertex_color,
        preferred_surface_format, saved_vertex_brightness, sort_fluid_quad_indices, srgb_to_linear,
        sync_edited_blocks,
    };
    use beta_core::{
        block::{BlockEdit, BlockScene, BlockSceneBounds, BlockSceneChunk, RayShape},
        chunk::{BlockData, ChunkData},
    };
    use beta_view::{BlockMapping, BlockStateKey, SceneChunk};
    use beta_viewer::water_runtime::{CapturedSeedAction, WaterRuntime};

    fn scene_chunks_at(coords: &[(i32, i32)]) -> Vec<SceneChunk> {
        coords
            .iter()
            .map(|&(x, z)| SceneChunk {
                x,
                z,
                data: ChunkData::new(),
            })
            .collect()
    }

    #[test]
    fn section_dirty_diff_tracks_ids_metadata_and_both_light_nibbles() {
        for state in [
            BlockData {
                id: 1,
                ..Default::default()
            },
            BlockData {
                metadata: 1,
                ..Default::default()
            },
            BlockData {
                block_light: 1,
                ..Default::default()
            },
            BlockData {
                sky_light: 1,
                ..Default::default()
            },
        ] {
            let before = scene_chunks_at(&[(0, 0)]);
            let mut after = before.clone();
            after[0].data.set(5, 40, 7, state).unwrap();
            assert_eq!(
                super::dirty_sections_between(&before, &after).unwrap(),
                std::collections::BTreeSet::from([(0, 0, 2)])
            );
        }
    }

    #[test]
    fn section_dirty_diff_expands_across_all_chunk_faces_at_a_corner() {
        let keys = [(-1, 1), (-1, 2), (0, 1), (0, 2)];
        let before = scene_chunks_at(&keys);
        let mut after = before.clone();
        let edited_chunk = after
            .iter_mut()
            .find(|chunk| (chunk.x, chunk.z) == (-1, 1))
            .unwrap();
        edited_chunk
            .data
            .set(
                15,
                15,
                15,
                BlockData {
                    id: 1,
                    ..Default::default()
                },
            )
            .unwrap();
        let dirty = super::dirty_sections_between(&before, &after).unwrap();
        assert_eq!(dirty.len(), 8);
        for (x, z) in [(-1, 1), (-1, 2), (0, 1), (0, 2)] {
            assert!(dirty.contains(&(x, z, 0)));
            assert!(dirty.contains(&(x, z, 1)));
        }
    }

    #[test]
    fn section_cache_stats_and_limits_sum_without_joining_meshes() {
        let vertex = Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            block_light: 0,
            sky_light: 0,
            minimum_light: 0,
            shade: 1.0,
            tint: [1.0; 3],
            tint_after_light: false,
        };
        let section = Mesh {
            vertices: vec![vertex; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            visible_faces: 1,
            unsupported_blocks: 2,
        };
        let sections = SectionMeshCache::from([
            ((0, 0, 0), section.clone()),
            ((0, 0, 1), section.clone()),
            ((1, 0, 0), section),
        ]);
        assert_eq!(super::section_mesh_stats(&sections), (3, 6));
        assert_eq!(super::section_mesh_vertex_count(&sections), 12);
        assert_eq!(
            super::section_mesh_vertex_count_for_chunks(&sections, &[(0, 0)]),
            8
        );
        let chunks = std::collections::BTreeSet::from([(0, 0)]);
        let limits = beta_view::MeshLimits {
            max_vertices: 7,
            max_indices: 11,
        };
        assert!(
            super::validate_section_mesh_limits(
                &sections,
                &super::SectionMeshReplacements::new(),
                &chunks,
                limits,
            )
            .is_err()
        );
        assert!(
            super::validate_section_mesh_limits(
                &sections,
                &super::SectionMeshReplacements::from([((0, 0, 1), None)]),
                &chunks,
                limits,
            )
            .is_ok()
        );
    }

    #[test]
    fn section_gpu_key_order_matches_chunk_then_section_draw_order() {
        let sections = BTreeMap::from([
            ((1, -1, 2), ()),
            ((-2, 3, 4), ()),
            ((1, -1, 0), ()),
            ((-2, 3, 1), ()),
            ((1, 2, 0), ()),
        ]);
        assert_eq!(
            sections.keys().copied().collect::<Vec<_>>(),
            vec![(-2, 3, 1), (-2, 3, 4), (1, -1, 0), (1, -1, 2), (1, 2, 0)]
        );
    }

    #[test]
    #[ignore = "manual release-mode chunk versus section mesh benchmark"]
    fn benchmark_full_chunk_and_single_section_mesh_builds() {
        use std::{hint::black_box, time::Instant};

        let mut data = ChunkData::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in 0..128_u8 {
                    if (x + y + z) % 2 == 0 {
                        data.set(
                            x,
                            y,
                            z,
                            BlockData {
                                id: 1,
                                ..Default::default()
                            },
                        )
                        .unwrap();
                    }
                }
            }
        }
        let mapping = BlockMapping {
            key: BlockStateKey {
                id: 1,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [1; 6],
            supported: true,
        };
        let scene = beta_view::Scene::new(
            beta_view::SceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![SceneChunk { x: 0, z: 0, data }],
            vec![mapping],
        )
        .unwrap();
        let limits = beta_view::MeshLimits::default();
        let selected = [(0, 0)];
        for _ in 0..3 {
            black_box(
                scene
                    .mesh_chunks_with_tint_and_emission(
                        limits,
                        &selected,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            );
            black_box(
                scene
                    .mesh_section_with_tint_and_emission(
                        limits,
                        (0, 0),
                        4,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            );
        }
        let rounds = 40;
        let start = Instant::now();
        let mut full_vertices = 0_usize;
        for _ in 0..rounds {
            full_vertices += black_box(
                scene
                    .mesh_chunks_with_tint_and_emission(
                        limits,
                        &selected,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            )
            .vertices
            .len();
        }
        let full_time = start.elapsed();
        let start = Instant::now();
        let mut section_vertices = 0_usize;
        for _ in 0..rounds {
            section_vertices += black_box(
                scene
                    .mesh_section_with_tint_and_emission(
                        limits,
                        (0, 0),
                        4,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            )
            .vertices
            .len();
        }
        let section_time = start.elapsed();
        assert!(full_vertices > section_vertices);
        eprintln!(
            "section mesh benchmark: rounds={rounds} full_ms={:.3} single_section_ms={:.3} full_vertices={full_vertices} section_vertices={section_vertices}",
            full_time.as_secs_f64() * 1_000.0,
            section_time.as_secs_f64() * 1_000.0,
        );
    }

    #[test]
    fn fluid_cache_updates_match_full_join_order_and_removals() {
        let vertex = |x| beta_view::fluid::Vertex {
            position: [x, 0.0, 0.0],
            uv: [0.0, 0.0],
            color: 0,
        };
        let cache: ChunkFluidMeshCache = BTreeMap::from([
            (
                (0, 0),
                FluidMesh {
                    vertices: vec![vertex(1.0)],
                },
            ),
            (
                (1, 0),
                FluidMesh {
                    vertices: vec![vertex(2.0), vertex(3.0)],
                },
            ),
            (
                (0, 1),
                FluidMesh {
                    vertices: vec![vertex(4.0)],
                },
            ),
        ]);
        let replacements = [
            (
                (1, 0),
                Some(FluidMesh {
                    vertices: vec![vertex(5.0)],
                }),
            ),
            ((0, 1), None),
            (
                (2, 0),
                Some(FluidMesh {
                    vertices: vec![vertex(6.0)],
                }),
            ),
        ];
        let result =
            super::join_fluid_cache_with_updates(&cache, &[(1, 0), (0, 1), (2, 0)], &replacements);
        assert_eq!(
            result
                .vertices
                .iter()
                .map(|v| v.position[0])
                .collect::<Vec<_>>(),
            [1.0, 5.0, 6.0]
        );
        assert_eq!(
            super::join_fluid_cache(&cache)
                .vertices
                .iter()
                .map(|v| v.position[0])
                .collect::<Vec<_>>(),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    #[ignore = "manual CPU benchmark for fluid cache update strategy"]
    fn benchmark_fluid_cache_update_strategy() {
        use std::time::Instant;

        let vertices: Vec<_> = (0..8192)
            .map(|i| beta_view::fluid::Vertex {
                position: [i as f32, 0.0, 0.0],
                uv: [0.0, 0.0],
                color: 0,
            })
            .collect();
        let cache: ChunkFluidMeshCache = (0..25)
            .map(|i| {
                (
                    (i % 5, i / 5),
                    FluidMesh {
                        vertices: vertices.clone(),
                    },
                )
            })
            .collect();
        let replacement = vec![vertex_for_benchmark(9000.0); 8192];
        let updates = [(
            (2, 2),
            Some(FluidMesh {
                vertices: replacement,
            }),
        )];
        let dirty = [(2, 2)];
        let rounds = 100;
        let start = Instant::now();
        let mut baseline_count = 0;
        for _ in 0..rounds {
            let mut cloned = cache.clone();
            cloned.insert((2, 2), updates[0].1.as_ref().unwrap().clone());
            baseline_count += super::join_fluid_cache(&cloned).vertices.len();
        }
        let baseline = start.elapsed();
        let start = Instant::now();
        let mut updated_count = 0;
        for _ in 0..rounds {
            updated_count += super::join_fluid_cache_with_updates(&cache, &dirty, &updates)
                .vertices
                .len();
        }
        let optimized = start.elapsed();
        assert_eq!(baseline_count, updated_count);
        eprintln!(
            "fluid cache benchmark: baseline={baseline:?}, updated={optimized:?}, rounds={rounds}, vertices/round={}",
            baseline_count / rounds
        );
    }

    fn vertex_for_benchmark(x: f32) -> beta_view::fluid::Vertex {
        beta_view::fluid::Vertex {
            position: [x, 0.0, 0.0],
            uv: [0.0, 0.0],
            color: 0,
        }
    }

    fn block_scene_with(states: &[(i32, i32, i32, u8)]) -> BlockScene {
        let mut data = ChunkData::new();
        for &(x, y, z, id) in states {
            data.set(
                x as u8,
                y as u8,
                z as u8,
                BlockData {
                    id,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap()
    }

    #[test]
    fn sapling_support_loss_only_uses_observed_loaded_transitions() {
        let mut before = block_scene_with(&[(1, 63, 1, 3), (1, 64, 1, 6)]);
        let mut sapling = before.block(1, 64, 1).unwrap().unwrap();
        sapling.metadata = 10;
        before.apply_block_states(&[((1, 64, 1), sapling)]).unwrap();
        let mut after = before.clone();
        let mut support = after.block(1, 63, 1).unwrap().unwrap();
        support.id = 0;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert_eq!(
            super::saplings_losing_support(&before, &after, &[(1, 63, 1), (1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 10)]
        );
        support.id = 255;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert!(
            super::saplings_losing_support(&before, &after, &[(1, 63, 1)])
                .unwrap()
                .is_empty()
        );
        assert!(
            super::saplings_losing_support(&before, &after, &[(15, 63, 15)])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn wheat_support_loss_requires_observed_loaded_transition() {
        let mut before = block_scene_with(&[(1, 63, 1, 60), (1, 64, 1, 59)]);
        let mut crop = before.block(1, 64, 1).unwrap().unwrap();
        crop.metadata = 7;
        before.apply_block_states(&[((1, 64, 1), crop)]).unwrap();
        let mut after = before.clone();
        let mut support = after.block(1, 63, 1).unwrap().unwrap();
        support.id = 0;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert_eq!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1), (1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 7)]
        );
        support.id = 255;
        after.apply_block_states(&[((1, 63, 1), support)]).unwrap();
        assert!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1)])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn farmland_can_be_broken_and_wheat_support_loss_is_detected() {
        let before = block_scene_with(&[(1, 63, 1, 60), (1, 64, 1, 59)]);
        assert_eq!(interaction_shape(&[], 60, 0), RayShape::Farmland);
        let hit = beta_core::block::BlockHit {
            x: 1,
            y: 63,
            z: 1,
            face: 1,
            position: beta_core::geometry::Vec3::new(1.5, 63.9375, 1.5),
            kind: beta_core::block::BlockHitKind::Farmland,
            id: 60,
            metadata: 0,
        };
        let mut after = before.clone();
        after.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(
            super::crops_losing_support(&before, &after, &[(1, 63, 1)]).unwrap(),
            vec![((1, 64, 1), 0)]
        );
        let mut drops = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(1),
        );
        super::drop_runtime::spawn(
            &mut drops,
            [1, 63, 1],
            (60, 0),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| id == 3 && data == 0,
        );
        assert_eq!(
            drops.items()[0].stack,
            beta_core::items::ItemStack::new(3, 1, 0).unwrap()
        );
    }

    #[test]
    fn sapling_selection_and_drop_are_connected_to_viewer_paths() {
        assert_eq!(interaction_shape(&[], 6, 3), RayShape::Sapling);
        assert_eq!(interaction_shape(&[], 6, 16), RayShape::Unsupported);
        let (metadata, remaining) = beta_viewer::sapling_placement::placement_result(
            beta_core::items::ItemStack::new(6, 2, 3).unwrap(),
            0,
            2,
        )
        .unwrap();
        assert_eq!(metadata, 3);
        assert_eq!(remaining.unwrap().count(), 1);
        let mut scene = block_scene_with(&[(1, 63, 1, 2)]);
        let mut sapling = scene.block(1, 64, 1).unwrap().unwrap();
        sapling.id = 6;
        sapling.metadata = metadata;
        scene
            .apply_block_states(&[((1, 64, 1), sapling)])
            .unwrap()
            .unwrap();
        let hit = beta_core::block::BlockHit {
            x: 1,
            y: 64,
            z: 1,
            face: 1,
            position: beta_core::geometry::Vec3::new(1.5, 64.8, 1.5),
            kind: beta_core::block::BlockHitKind::Sapling,
            id: 6,
            metadata,
        };
        scene.break_block(hit, &|_, _| false).unwrap();
        let mut drops = beta_core::item_entities::ItemEntities::default();
        let (mut rng, mut visual_rng) = (
            beta_core::java_random::JavaRandom::new(0),
            beta_core::java_random::JavaRandom::new(1),
        );
        super::drop_runtime::spawn(
            &mut drops,
            [1, 64, 1],
            (6, metadata),
            None,
            &mut rng,
            &mut visual_rng,
            |id, data| super::drop_item_is_renderable(&[], id, data),
        );
        assert_eq!(
            drops.items()[0].stack,
            beta_core::items::ItemStack::new(6, 1, 3).unwrap()
        );
    }

    #[test]
    fn wheat_selection_and_drops_use_viewer_paths() {
        assert_eq!(interaction_shape(&[], 59, 7), RayShape::Wheat);
        assert_eq!(interaction_shape(&[], 59, 16), RayShape::Unsupported);
        for id in [295, 296] {
            assert!(super::drop_item_is_renderable(&[], id, 0));
            assert!(!super::dropped_sprite_uses_terrain(id));
        }
    }

    #[test]
    fn leaves_can_be_targeted_and_broken_despite_transparency() {
        assert_eq!(interaction_shape(&[], 18, 2), RayShape::Leaves);
        assert_eq!(interaction_shape(&[], 18, 16), RayShape::Unsupported);
        let mut scene = block_scene_with(&[(8, 64, 8, 18)]);
        let hit = beta_core::block::BlockHit {
            x: 8,
            y: 64,
            z: 8,
            face: 1,
            position: beta_core::geometry::Vec3::new(8.5, 65.0, 8.5),
            kind: beta_core::block::BlockHitKind::Leaves,
            id: 18,
            metadata: 0,
        };
        scene.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(scene.block(8, 64, 8).unwrap().unwrap().id, 0);
        assert!(super::drop_item_is_renderable(&[], 6, 0));
        assert!(super::drop_item_is_renderable(&[], 18, 0));
    }

    #[test]
    fn mined_coal_and_diamonds_have_renderable_item_sprites() {
        for id in [263, 264, 337] {
            assert!(super::drop_item_is_renderable(&[], id, 0));
            assert!(!super::dropped_sprite_uses_terrain(id));
        }
        assert!(!super::drop_item_is_renderable(&[], 264, 1));
    }

    #[test]
    fn ore_blocks_place_on_all_native_supported_faces() {
        let offsets = [
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
            (-1, 0, 0),
            (1, 0, 0),
        ];
        for id in [14, 15] {
            for (face, &(dx, dy, dz)) in offsets.iter().enumerate() {
                let mut scene = block_scene_with(&[(8, 64, 8, 1)]);
                let hit = beta_core::block::BlockHit {
                    x: 8,
                    y: 64,
                    z: 8,
                    face: face as u8,
                    position: beta_core::geometry::Vec3::new(8.5, 64.5, 8.5),
                    kind: beta_core::block::BlockHitKind::FullCube,
                    id: 1,
                    metadata: 0,
                };
                scene
                    .place_block(hit, id, 0, &|id, meta| {
                        matches!(id, 1 | 14 | 15) && meta == 0
                    })
                    .unwrap();
                let placed = scene.block(8 + dx, 64 + dy, 8 + dz).unwrap().unwrap();
                assert_eq!((placed.id, placed.metadata), (id, 0));
            }
        }
    }

    #[test]
    fn horizontal_water_edit_finds_one_supported_source_in_each_direction() {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            for breaking in [false, true] {
                let (wx, wz) = (8 + dx, 8 + dz);
                let before = block_scene_with(&[
                    (wx, 63, wz, 1),
                    (wx, 64, wz, 9),
                    (8, 64, 8, u8::from(breaking)),
                ]);
                let mut after = before.clone();
                let edit = after
                    .apply_block_states(&[(
                        (8, 64, 8),
                        BlockData {
                            id: u8::from(!breaking),
                            ..BlockData::default()
                        },
                    )])
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    captured_horizontal_water_edit(&before, &after, breaking, &edit),
                    Some((wx, 64, wz))
                );
            }
        }
    }

    #[test]
    fn block_edit_seed_hook_runs_only_the_two_captured_neighbor_orientations() {
        let before_place = block_scene_with(&[(0, 63, 0, 1), (0, 64, 0, 9)]);
        let mut after_place = before_place.clone();
        let place_edit = after_place
            .apply_block_states(&[(
                (1, 64, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        let action =
            captured_seed_action_for_edit(&before_place, &after_place, false, 1, &place_edit);
        assert_eq!(
            action,
            Some(CapturedSeedAction::PlaceAdjacentSolidAndNotify((1, 64, 0)))
        );
        let mut runtime = WaterRuntime::default();
        let seed = runtime
            .apply_captured_seed(
                std::collections::BTreeMap::from([
                    (
                        (1, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 0,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 9,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 63, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 1,
                            metadata: 0,
                        }),
                    ),
                ]),
                action.unwrap(),
            )
            .unwrap();
        assert_eq!(
            seed.cells[&(0, 64, 0)],
            beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                id: 8,
                metadata: 0
            })
        );
        assert_eq!(runtime.queue().len(), 1);

        // The opposite horizontal face is not in the frozen corpus and must
        // not be assigned the captured east-neighbor operation.
        let opposite = block_scene_with(&[(2, 63, 0, 1), (2, 64, 0, 9)]);
        let mut opposite_after = opposite.clone();
        let opposite_edit = opposite_after
            .apply_block_states(&[(
                (1, 64, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&opposite, &opposite_after, false, 1, &opposite_edit),
            None
        );

        let before_break = block_scene_with(&[(0, 63, 0, 1), (0, 64, 0, 9)]);
        let mut after_break = before_break.clone();
        let break_edit = after_break
            .apply_block_states(&[((0, 63, 0), BlockData::default())])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&before_break, &after_break, true, 1, &break_edit),
            Some(CapturedSeedAction::RemoveSourceSupportAndNotify((0, 63, 0)))
        );
        let mut break_runtime = WaterRuntime::default();
        let break_seed = break_runtime
            .apply_captured_seed(
                std::collections::BTreeMap::from([
                    (
                        (0, 63, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 1,
                            metadata: 0,
                        }),
                    ),
                    (
                        (0, 64, 0),
                        beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                            id: 9,
                            metadata: 0,
                        }),
                    ),
                ]),
                CapturedSeedAction::RemoveSourceSupportAndNotify((0, 63, 0)),
            )
            .unwrap();
        assert_eq!(
            break_seed.cells[&(0, 64, 0)],
            beta_core::water::WaterCell::Loaded(beta_core::water::WaterBlock {
                id: 8,
                metadata: 0
            })
        );
        assert_eq!(break_runtime.queue().len(), 1);

        let irrelevant = BlockEdit {
            changed: (0, 127, 0),
            additional_changed: Vec::new(),
            dirty_chunks: Vec::new(),
            revision: 1,
        };
        let top = block_scene_with(&[(0, 127, 0, 1)]);
        let mut top_after_break = top.clone();
        top_after_break
            .apply_block_states(&[((0, 127, 0), BlockData::default())])
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(&top, &top_after_break, true, 1, &irrelevant),
            None
        );
        assert_eq!(top_after_break.block(0, 127, 0).unwrap().unwrap().id, 0);

        let top_place_before = block_scene_with(&[(0, 126, 0, 1), (0, 127, 0, 0)]);
        let mut top_place_after = top_place_before.clone();
        let top_place_edit = top_place_after
            .apply_block_states(&[(
                (0, 127, 0),
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )])
            .unwrap()
            .unwrap();
        assert_eq!(
            captured_seed_action_for_edit(
                &top_place_before,
                &top_place_after,
                false,
                1,
                &top_place_edit,
            ),
            None
        );
        assert_eq!(top_place_after.block(0, 127, 0).unwrap().unwrap().id, 1);
    }

    #[test]
    fn edited_block_sync_copies_primary_and_additional_cells_to_render_scene() {
        let mut data = ChunkData::new();
        data.set(
            0,
            10,
            0,
            BlockData {
                id: 0,
                metadata: 0,
                block_light: 2,
                sky_light: 3,
            },
        )
        .unwrap();
        data.set(
            0,
            9,
            0,
            BlockData {
                id: 1,
                metadata: 0,
                block_light: 0,
                sky_light: 0,
            },
        )
        .unwrap();
        let block_scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        let mut stale_render_data = ChunkData::new();
        stale_render_data
            .set(
                0,
                10,
                0,
                BlockData {
                    id: 31,
                    ..BlockData::default()
                },
            )
            .unwrap();
        let mut scene_chunks = vec![SceneChunk {
            x: 0,
            z: 0,
            data: stale_render_data,
        }];

        sync_edited_blocks(&block_scene, &mut scene_chunks, &[(0, 9, 0), (0, 10, 0)]).unwrap();

        assert_eq!(scene_chunks[0].data.get(0, 9, 0).unwrap().id, 1);
        assert_eq!(scene_chunks[0].data.get(0, 10, 0).unwrap().id, 0);
        assert_eq!(scene_chunks[0].data.get(0, 10, 0).unwrap().sky_light, 3);
    }

    #[test]
    fn dirty_chunk_union_keeps_edit_corner_and_relight_neighbors() {
        assert_eq!(
            super::dirty_chunk_union(&[(1, 1), (0, 0), (1, 1)], &[(2, 1), (0, 0), (-1, 0)]),
            vec![(-1, 0), (0, 0), (1, 1), (2, 1)]
        );
    }

    #[test]
    fn transparent_water_quad_indices_sort_groups_without_reordering_triangles() {
        let quad = |x: f32| {
            let points = [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 1.0, 1.0], [x, 0.0, 1.0]];
            [0, 1, 2, 0, 2, 3].map(|index| beta_view::fluid::Vertex {
                position: points[index],
                uv: [index as f32, 0.0],
                color: index as u32,
            })
        };
        let mut submitted = Vec::new();
        submitted.extend(quad(1.0));
        submitted.extend(quad(2.0));
        submitted.extend(quad(3.0));
        let indices = sort_fluid_quad_indices(&submitted, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!(
            indices,
            (12..18).chain(6..12).chain(0..6).collect::<Vec<_>>()
        );
        assert_eq!(indices.len(), submitted.len());
        assert_eq!(
            indices.chunks_exact(6).next().unwrap(),
            &(12..18).collect::<Vec<_>>()
        );
        assert_eq!(submitted[indices[0] as usize].uv[0], 0.0);
        assert_eq!(submitted[indices[1] as usize].uv[0], 1.0);
        assert_eq!(submitted[indices[2] as usize].uv[0], 2.0);
    }

    #[test]
    fn transparent_water_index_order_preserves_equal_depth_submission_order() {
        let make_quad = |x: f32| {
            [0, 0, 0, 0, 0, 0].map(|_| beta_view::fluid::Vertex {
                position: [x, 0.0, 0.0],
                uv: [x, 0.0],
                color: 0,
            })
        };
        let submitted: Vec<_> = [make_quad(-2.0), make_quad(2.0), make_quad(1.0)]
            .into_iter()
            .flatten()
            .collect();
        let indices = sort_fluid_quad_indices(&submitted, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!(indices, (0..18).collect::<Vec<_>>());
    }

    #[test]
    fn transparent_water_overlapping_depths_keep_farther_quad_first() {
        let quad = |depths: [f32; 4]| {
            let points = [
                [0.0, 0.0, depths[0]],
                [0.0, 1.0, depths[1]],
                [1.0, 1.0, depths[2]],
                [1.0, 0.0, depths[3]],
            ];
            [0, 1, 2, 0, 2, 3].map(|corner| beta_view::fluid::Vertex {
                position: points[corner],
                uv: [corner as f32, depths[corner]],
                color: 0,
            })
        };
        // These quads cover the same projected square and their depth ranges
        // overlap ([4, 6] and [4.3, 5.3]). Their weighted six-vertex centers are
        // at z=5 and z=4.8, so the first quad is unambiguously farther away.
        let submitted: Vec<_> = [quad([4.0, 6.0, 6.0, 4.0]), quad([4.3, 5.3, 5.3, 4.3])]
            .into_iter()
            .flatten()
            .collect();
        let indices = sort_fluid_quad_indices(&submitted, [0.0; 3]).unwrap();
        assert_eq!(indices, (0..6).chain(6..12).collect::<Vec<_>>());
        assert_eq!(
            indices
                .iter()
                .map(|&index| submitted[index as usize].position)
                .collect::<Vec<_>>(),
            submitted
                .iter()
                .map(|vertex| vertex.position)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn fluid_frame_upload_accounting_excludes_static_vertices() {
        let bytes = fluid_frame_upload_bytes(6 * 257).unwrap();
        assert_eq!(bytes.vertex, 0);
        assert_eq!(bytes.indices, 6 * 257 * std::mem::size_of::<u32>());
        assert_eq!(bytes.indices, 6 * 257 * 4);
        assert!(fluid_frame_upload_bytes(usize::MAX).is_none());
    }

    #[test]
    fn fluid_index_sort_rejects_incomplete_quad() {
        let vertex = beta_view::fluid::Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            color: 0,
        };
        assert_eq!(
            sort_fluid_quad_indices(&[vertex], [0.0; 3]),
            Err("fluid mesh vertex count is not a whole number of quads")
        );
    }

    #[test]
    fn fluid_gpu_layout_checks_byte_sizes_and_draw_count() {
        assert_eq!(super::fluid_gpu_layout(12).unwrap(), (384, 48, 12));
        assert!(super::fluid_gpu_layout(1).is_err());
        let aligned_huge = usize::MAX - usize::MAX % 6;
        assert!(super::fluid_gpu_layout(aligned_huge).is_err());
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

    #[test]
    fn targeting_uses_only_verified_full_cubes_slab_liquid_and_unknown_is_explicit() {
        let mapping = BlockMapping {
            key: BlockStateKey {
                id: 1,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [1; 6],
            supported: true,
        };
        let mappings = [mapping];
        assert_eq!(interaction_shape(&mappings, 1, 0), RayShape::FullCube);
        assert_eq!(interaction_shape(&mappings, 44, 0), RayShape::LowerSlab);
        assert_eq!(interaction_shape(&mappings, 8, 0), RayShape::Liquid);
        assert_eq!(interaction_shape(&mappings, 31, 0), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 1), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 2), RayShape::TallGrass);
        assert_eq!(interaction_shape(&mappings, 31, 3), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 44, 1), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 3, 0), RayShape::Unsupported);
        assert_eq!(interaction_shape(&mappings, 50, 0), RayShape::Torch);
        assert_eq!(interaction_shape(&mappings, 50, 15), RayShape::Torch);
        assert_eq!(interaction_shape(&mappings, 50, 16), RayShape::Unsupported);
    }

    #[test]
    fn surface_format_prefers_native_numeric_unorm_with_srgb_fallback() {
        use wgpu::TextureFormat as F;

        assert_eq!(
            preferred_surface_format(&[F::Rgba8UnormSrgb, F::Rgba8Unorm, F::Bgra8Unorm]),
            Some(F::Bgra8Unorm)
        );
        assert_eq!(
            preferred_surface_format(&[F::Bgra8UnormSrgb, F::Rgba8UnormSrgb]),
            Some(F::Bgra8UnormSrgb)
        );
        assert_eq!(preferred_surface_format(&[F::Rgba16Float]), None);
    }

    #[test]
    fn inverse_srgb_attachment_conversion_matches_known_channels() {
        let byte_cases = [
            (0_u8, 0.0),
            (10, 0.003_035_27),
            (11, 0.003_346_536),
            (128, 0.215_860_5),
            (255, 1.0),
        ];
        for (encoded_byte, expected_linear) in byte_cases {
            let encoded = f32::from(encoded_byte) / 255.0;
            assert!((srgb_to_linear(encoded) - expected_linear).abs() < 1.0e-7);
        }
        assert!((srgb_to_linear(0.04045) - (0.04045 / 12.92)).abs() < 1.0e-7);
        assert!(include_str!("shader.wgsl").contains("override OUTPUT_SRGB: u32 = 0u;"));
        assert!(include_str!("shader.wgsl").contains("if OUTPUT_SRGB != 0u {"));
        assert!(include_str!("shader.wgsl").contains("srgb_to_linear(native_rgb)"));
    }

    #[test]
    fn sky_clear_color_darkens_monotonically_with_sky_subtraction() {
        let noon = super::sky_clear_color(0);
        assert_eq!((noon.r, noon.g, noon.b), (0.46, 0.66, 0.9));
        let mut previous = noon;
        for subtraction in 0..=15 {
            let color = super::sky_clear_color(subtraction);
            assert!(color.r <= previous.r && color.g <= previous.g && color.b <= previous.b);
            previous = color;
        }
        assert!(super::sky_clear_color(11).r < noon.r);
        assert_eq!(super::sky_clear_color(11), super::sky_clear_color(15));
    }

    #[test]
    fn saved_time_brightness_applies_dimension_subtraction_and_emission_minimum() {
        let vertex = Vertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            block_light: 0,
            sky_light: 15,
            minimum_light: 0,
            shade: 1.0,
            tint: [1.0; 3],
            tint_after_light: false,
        };
        let day_subtraction =
            beta_core::light::sky_subtraction(6_000, 1.0, LightDimension::Overworld).unwrap();
        let night_subtraction =
            beta_core::light::sky_subtraction(18_000, 1.0, LightDimension::Overworld).unwrap();
        assert_eq!(day_subtraction, 0);
        assert_eq!(night_subtraction, 11);
        assert_eq!(
            saved_vertex_brightness(&vertex, day_subtraction, LightDimension::Overworld),
            Ok(1.0)
        );
        assert_eq!(
            saved_vertex_brightness(&vertex, night_subtraction, LightDimension::Overworld),
            Ok(beta_core::light::brightness(4, LightDimension::Overworld).unwrap())
        );
        let dark_sample = Vertex {
            sky_light: 0,
            ..vertex
        };
        assert_eq!(
            saved_vertex_brightness(&dark_sample, 0, LightDimension::Overworld),
            Ok(0.05)
        );
        assert_eq!(
            saved_vertex_brightness(&dark_sample, 0, LightDimension::Nether),
            Ok(0.1)
        );
        let emitted = Vertex {
            minimum_light: 15,
            ..vertex
        };
        assert_eq!(
            saved_vertex_brightness(&emitted, night_subtraction, LightDimension::Overworld),
            Ok(1.0)
        );
    }

    #[test]
    fn packed_vertex_colors_match_direct_native_capture() {
        const FIXTURE: &str = include_str!("../../../tests/fixtures/light/vertex-color.tsv");
        let mut cases = 0;
        let mut vertices = 0;
        for line in FIXTURE.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            if fields[0] == "case" {
                assert_eq!(fields[4], "1", "native renderer should render this case");
                cases += 1;
            } else if fields[0] == "vertex" {
                let block_id = fields[1].parse::<u8>().unwrap();
                let brightness = f32::from_bits(u32::from_str_radix(fields[2], 16).unwrap());
                let face_shade = match fields[4] {
                    "down" => 0.5,
                    "up" => 1.0,
                    "north" | "south" => 0.8,
                    "west" | "east" => 0.6,
                    other => panic!("unknown native face {other}"),
                };
                let tint_after_light = fields[5] == "overlay";
                let mut tint = [0.0; 3];
                for (channel, bits) in tint.iter_mut().zip(&fields[7..10]) {
                    *channel = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
                }
                // Native grass base sides use white; the top and overlays use palette tint.
                if block_id == 2 && fields[5] == "base" && fields[4] != "up" {
                    tint = [1.0; 3];
                }
                let vertex = Vertex {
                    position: [0.0; 3],
                    uv: [0.0; 2],
                    block_light: 0,
                    sky_light: 0,
                    minimum_light: 0,
                    shade: face_shade,
                    tint,
                    tint_after_light,
                };
                let actual = native_packed_vertex_color(&vertex, brightness);
                let packed = u32::from_str_radix(fields[10], 16).unwrap();
                let expected = [packed & 0xff, (packed >> 8) & 0xff, (packed >> 16) & 0xff];
                for channel in 0..3 {
                    let actual = (actual[channel] * 255.0).round() as u32;
                    assert_eq!(actual, expected[channel], "native row: {line}");
                }
                vertices += 1;
            } else {
                panic!("unknown vertex-color fixture row: {line}");
            }
        }
        assert_eq!(cases, 12);
        assert_eq!(vertices, 504);
    }

    #[test]
    fn atlas_mips_preserve_tile_colors_without_neighbor_bleed() {
        let mut atlas = image::RgbaImage::new(256, 256);
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                let color = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                for y in tile_y * 16..tile_y * 16 + 16 {
                    for x in tile_x * 16..tile_x * 16 + 16 {
                        atlas.put_pixel(x, y, color);
                    }
                }
            }
        }

        let levels = build_atlas_mips(&atlas);
        assert_eq!(levels.len(), 5);
        for (level, mip) in levels.iter().enumerate() {
            let tile_size = 16_u32 >> level;
            assert_eq!(mip.dimensions(), (256 >> level, 256 >> level));
            for tile_y in 0..16_u32 {
                for tile_x in 0..16_u32 {
                    let expected = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                    for y in tile_y * tile_size..tile_y * tile_size + tile_size {
                        for x in tile_x * tile_size..tile_x * tile_size + tile_size {
                            assert_eq!(*mip.get_pixel(x, y), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_geometry_matches_beta_view_constants() {
        assert_eq!(PADDED_ATLAS_DIMENSION as f32, beta_view::TERRAIN_ATLAS_SIZE);
        assert_eq!(PADDED_TILE_PITCH as f32, beta_view::TERRAIN_TILE_PITCH);
        assert_eq!(PADDED_TILE_GUTTER as f32, beta_view::TERRAIN_TILE_GUTTER);
        assert_eq!(ATLAS_MIP_LEVELS, beta_view::TERRAIN_MIP_LEVELS);
        assert_eq!(PADDED_ATLAS_DIMENSION, 16 * PADDED_TILE_PITCH);
        assert_eq!(PADDED_TILE_PITCH, 16 + 2 * PADDED_TILE_GUTTER);
    }

    fn native_test_atlas() -> image::RgbaImage {
        let mut atlas = image::RgbaImage::new(256, 256);
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                let color = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                for y in 0..16 {
                    for x in 0..16 {
                        atlas.put_pixel(tile_x * 16 + x, tile_y * 16 + y, color);
                    }
                }
            }
        }
        atlas
    }

    #[test]
    fn padded_atlas_centers_are_native_tiles_and_gutters_clone_edges() {
        let native = native_test_atlas();
        let padded = PaddedAtlas::from_native(&native);
        let base = &padded.levels[0];
        assert_eq!(base.dimensions(), (512, 512));
        for tile_y in 0..16_u32 {
            for tile_x in 0..16_u32 {
                for y in 0..32_u32 {
                    for x in 0..32_u32 {
                        // The 16x16 native tile sits at local 8..24; every
                        // gutter texel repeats the nearest tile edge.
                        let sx = x.saturating_sub(8).min(NATIVE_TILE_SIZE - 1);
                        let sy = y.saturating_sub(8).min(NATIVE_TILE_SIZE - 1);
                        assert_eq!(
                            *base.get_pixel(tile_x * 32 + x, tile_y * 32 + y),
                            *native.get_pixel(tile_x * 16 + sx, tile_y * 16 + sy),
                            "cell ({tile_x},{tile_y}) local ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_mips_never_mix_neighbouring_tiles() {
        let padded = PaddedAtlas::from_native(&native_test_atlas());
        assert_eq!(padded.levels.len(), ATLAS_MIP_LEVELS as usize);
        for (level, mip) in padded.levels.iter().enumerate() {
            let pitch = PADDED_TILE_PITCH >> level as u32;
            assert_eq!(mip.dimensions(), (512 >> level, 512 >> level));
            for tile_y in 0..16_u32 {
                for tile_x in 0..16_u32 {
                    let expected = image::Rgba([(tile_x + tile_y * 16) as u8, 80, 160, 255]);
                    for y in 0..pitch {
                        for x in 0..pitch {
                            assert_eq!(
                                *mip.get_pixel(tile_x * pitch + x, tile_y * pitch + y),
                                expected,
                                "level {level} cell ({tile_x},{tile_y}) local ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn padded_atlas_animation_rebuilds_one_cell_and_leaves_others_identical() {
        let mut padded = PaddedAtlas::from_native(&native_test_atlas());
        let before = padded.levels.clone();
        let image: [u8; 1024] = std::array::from_fn(|index| (index % 251) as u8);
        let writes = padded.update_tile(3, 7, &image);
        assert_eq!(writes.len(), ATLAS_MIP_LEVELS as usize);
        for (level, write) in writes.iter().enumerate() {
            assert_eq!(write.level, level as u32);
            assert_eq!(write.x, 3 * (PADDED_TILE_PITCH >> level as u32));
            assert_eq!(write.y, 7 * (PADDED_TILE_PITCH >> level as u32));
            assert_eq!(write.size, PADDED_TILE_PITCH >> level as u32);
        }
        // The whole cell, gutters included, is the animated image.
        for y in 0..PADDED_TILE_PITCH {
            for x in 0..PADDED_TILE_PITCH {
                let sx = x
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let sy = y
                    .saturating_sub(PADDED_TILE_GUTTER)
                    .min(NATIVE_TILE_SIZE - 1);
                let index = ((sy * 16 + sx) * 4) as usize;
                assert_eq!(
                    padded.levels[0].get_pixel(3 * 32 + x, 7 * 32 + y).0,
                    [
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3]
                    ]
                );
            }
        }
        // Every level outside that cell is byte-identical after the tick.
        for (level, mip) in padded.levels.iter().enumerate() {
            let pitch = PADDED_TILE_PITCH >> level as u32;
            let (cell_x, cell_y) = (3 * pitch, 7 * pitch);
            for y in 0..mip.height() {
                for x in 0..mip.width() {
                    if (cell_x..cell_x + pitch).contains(&x)
                        && (cell_y..cell_y + pitch).contains(&y)
                    {
                        continue;
                    }
                    assert_eq!(
                        *mip.get_pixel(x, y),
                        *before[level].get_pixel(x, y),
                        "level {level} at ({x},{y})"
                    );
                }
            }
        }
        // Incremental updates equal a full rebuild from the updated base.
        let mut rebuilt = vec![padded.levels[0].clone()];
        for _ in 1..ATLAS_MIP_LEVELS {
            rebuilt.push(downsample_half(rebuilt.last().expect("previous level")));
        }
        assert_eq!(padded.levels, rebuilt);
    }

    #[test]
    fn native_atlas_animation_rebuilds_one_tile_and_leaves_others_identical() {
        let mut mips = NativeAtlasMips::from_base(&native_test_atlas());
        let before = mips.levels.clone();
        let image: [u8; 1024] = std::array::from_fn(|index| (index % 251) as u8);
        let writes = mips.update_tile(3, 7, &image);
        assert_eq!(writes.len(), 5);
        for (level, write) in writes.iter().enumerate() {
            let size = 16_u32 >> level as u32;
            assert_eq!(write.level, level as u32);
            assert_eq!((write.x, write.y, write.size), (3 * size, 7 * size, size));
        }
        for y in 0..16_u32 {
            for x in 0..16_u32 {
                let index = ((y * 16 + x) * 4) as usize;
                assert_eq!(
                    mips.levels[0].get_pixel(3 * 16 + x, 7 * 16 + y).0,
                    [
                        image[index],
                        image[index + 1],
                        image[index + 2],
                        image[index + 3]
                    ]
                );
            }
        }
        // Every level outside that tile is byte-identical after the tick.
        for (level, mip) in mips.levels.iter().enumerate() {
            let size = 16_u32 >> level as u32;
            let (tile_x, tile_y) = (3 * size, 7 * size);
            for y in 0..mip.height() {
                for x in 0..mip.width() {
                    if (tile_x..tile_x + size).contains(&x) && (tile_y..tile_y + size).contains(&y)
                    {
                        continue;
                    }
                    assert_eq!(
                        *mip.get_pixel(x, y),
                        *before[level].get_pixel(x, y),
                        "level {level} at ({x},{y})"
                    );
                }
            }
        }
        // Incremental updates equal a full tile-isolated rebuild.
        assert_eq!(mips.levels, build_atlas_mips(&mips.levels[0]));
    }
}
