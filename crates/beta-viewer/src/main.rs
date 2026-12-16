#![forbid(unsafe_code)]

//! Read-only winit/wgpu rendering shell with fixed-step walking and debug flight.
//! The scene is prepared once; edited 16³ sections replace only their GPU meshes.

mod armor_runtime;
mod atlas;
mod backend;
mod block_wear_runtime;
mod bonemeal_crop_runtime;
mod client;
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

/// Test-only re-exports keep the byte-identical `mod tests`/`viewer_save_tests`
/// bodies compiling while their subjects live in the new modules.
#[cfg(test)]
#[allow(unused_imports)]
use crate::{
    atlas::{PADDED_TILE_GUTTER, PADDED_TILE_PITCH, build_atlas_mips, downsample_half},
    mesh_cache::{fluid_gpu_layout, join_fluid_cache, section_mesh_vertex_count},
    render::{native_packed_vertex_color, saved_vertex_brightness, srgb_to_linear},
    save_ui::{parse_region_coords, verify_source_pins, viewer_player_save_state},
    scene_loader::local_world_manifest_path,
};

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
