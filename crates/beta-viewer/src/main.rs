#![forbid(unsafe_code)]

//! Read-only winit/wgpu rendering shell with fixed-step walking and debug flight.
//! The scene is prepared once; edited 16³ sections replace only their GPU meshes.

mod armor_runtime;
mod atlas;
mod backend;
mod block_wear_runtime;
mod bonemeal_crop_runtime;
// The chat module is a self-contained P4b model; its full surface is
// exercised by unit tests while the viewer wires only part of it.
#[allow(dead_code)]
mod chat;
mod chest_screen;
mod client;
mod crafting_table_screen;
mod create_world_screen;
#[allow(dead_code)]
mod crop_runtime;
mod crop_support;
mod debug_inventory;
mod debug_overlay;
mod dimension_runtime;
mod dispenser_screen;
mod door_runtime;
mod drop_runtime;
#[allow(dead_code)]
mod dropped_item_mesh;
mod drowning_runtime;
mod edit_support;
mod entities;
mod farmland_cover_runtime;
mod fire_runtime;
mod food_runtime;
mod frame;
mod furnace_screen;
mod gpu;
#[allow(dead_code)]
mod grass_runtime;
mod hoe_runtime;
mod hotbar_input;
mod hud;
mod init;
mod input;
mod interact;
#[allow(dead_code)]
mod inventory_cube;
mod inventory_screen;
#[allow(dead_code)]
mod leaf_runtime;
mod log_runtime;
mod logging;
mod menu;
mod mesh_cache;
mod meshing;
mod mining_overlay;
mod mining_runtime;
mod mob_combat_runtime;
mod mob_render;
mod mob_runtime;
// The runtime is a self-contained module also compiled by its integration
// test; each build uses a different subset of its public surface.
#[allow(dead_code)]
mod network_runtime;
mod placement_runtime;
mod portal_runtime;
#[allow(dead_code)]
mod redstone_runtime;
mod render;
mod save_ui;
mod saved_player;
mod scene_loader;
mod seed_runtime;
mod texture_animation;
mod tick;
#[allow(dead_code)]
mod tick_runtime;
mod tick_world;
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

use atlas::{
    ATLAS_MIP_LEVELS, NATIVE_TILE_SIZE, NativeAtlasMips, PADDED_ATLAS_DIMENSION, PaddedAtlas,
    terrain_mipmapped, upload_atlas_subregion,
};
use beta_viewer::hud_overlay;
use beta_viewer::loader;
use beta_viewer::{options_screen, settings};
use client::{ChooserLayout, Client, Screen};
use edit_support::{
    captured_horizontal_water_edit, captured_seed_action_for_edit, crops_losing_support,
    dirty_chunk_union, fluid_seed_action, interaction_shape, saplings_losing_support,
    scene_area_loaded, sync_edited_blocks,
};
use gpu::{Gpu, GpuCore};
use mesh_cache::{
    ChunkFluidMeshCache, PreparedPortal, SectionMeshCache, SectionMeshReplacements,
    dirty_sections_between, fluid_cache_changed, fluid_frame_upload_bytes,
    join_fluid_cache_with_updates, join_portal_cache, prepare_fluid_gpu_buffers,
    prepare_portal_gpu_buffer, section_mesh_stats, section_mesh_vertex_count_for_chunks,
    sort_fluid_quad_indices, validate_section_mesh_limits,
};
use render::{
    create_gpu_section_mesh, depth, drop_item_is_renderable, dropped_sprite_tile,
    dropped_sprite_uses_terrain, furnace_should_tick, is_furnace_block, overlay_clip_vertices,
    preferred_surface_format, pumpkin_blur_visible, sky_clear_color,
};
use scene_loader::{
    ClimateTintCache, chooser_window_size, client_jar_path, configured_gui_scale,
    prism_instance_path,
};
use tick_world::ViewerTickWorld;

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
    // NET-003-A01: `--connect ADDR` (or BETA_SERVER) runs the headless network
    // session instead of the GUI. Networking is off by default.
    if let Some(address) = network_runtime::connect_address(
        std::env::args().skip(1),
        std::env::var("BETA_SERVER").ok(),
    )? {
        return network_runtime::run_headless(&address);
    }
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
    /// Native `dc.timeInPortal` contact timer; logs portal sounds and,
    /// via `dimension_runtime`, switches dimension on crossing.
    portal_runtime: portal_runtime::PortalRuntime,
    /// Native `dc.C`/`dc.B` pair for the portal-wash interpolation; observed
    /// after every `portal_runtime` tick so `partial` fades smoothly.
    portal_overlay: hud_overlay::PortalOverlay,
    /// DIMENSIONS-003-A02 dimension slots: the active Overworld slot and
    /// the generated Nether window stay in memory (never re-read from
    /// disk); at most 25 chunks per slot.
    dimension_runtime: dimension_runtime::DimensionRuntime,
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
    /// `/gui/container.png` for the chest screen.
    container_atlas: image::RgbaImage,
    /// `/gui/trap.png` for the dispenser screen.
    trap_atlas: image::RgbaImage,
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
    /// `kv.A` guiScale option (0 = Auto), read once at startup. HUD and
    /// container screens select their integer scale with it through
    /// `hud::gui_scale_with_setting`.
    gui_scale_setting: u32,
    entity_ticks: i32,
    air: i32,
    fire: i32,
    /// Native `dc.P()` (`gs.a`, the NBT `SleepTimer`) from the saved player;
    /// drives the sleep-tint overlay.
    sleep_timer: i32,
    hud_tick: i32,
    /// Native `iz.b` hotbar popup animation counter, ticked with the selected
    /// slot.
    hotbar_popup: hud_overlay::HotbarPopup,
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
    chest_screen: chest_screen::ChestScreen,
    chest_runtime: beta_viewer::chest_runtime::ChestRuntime,
    dispenser_screen: dispenser_screen::DispenserScreen,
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
