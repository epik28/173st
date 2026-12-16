use crate::create_world_screen;
use beta_viewer::settings::GameSettings;

use super::assets::*;
use super::draw::*;
use super::format::*;
use super::layout::*;
use super::primitives::*;
use super::splash::*;
use super::text::*;
use super::*;

#[allow(clippy::too_many_arguments)]
fn menu_vertices(
    size: (u32, u32),
    layout: Layout,
    assets: &MenuAssets,
    entries: &[beta_viewer::world_select::WorldEntry],
    selected: Option<usize>,
    scroll: f32,
    page: Page,
    cursor: (f32, f32),
) -> Vec<Vertex> {
    let create = create_world_screen::CreateWorldState::new();
    vertices(
        size,
        layout,
        assets,
        entries,
        selected,
        scroll,
        page,
        cursor,
        &GameSettings::default(),
        CreateWorldView {
            state: &create,
            folder: "New World",
        },
        "",
    )
}

#[test]
fn splash_resource_matches_java_trim_filter_and_order() {
    let parsed = parse_splashes("  first\r\n\t\r\nsecond  \n third\n");
    assert_eq!(parsed, ["first", "second", "third"]);
    assert_eq!(
        parse_splashes("\u{00a0}kept\u{00a0}\n"),
        ["\u{00a0}kept\u{00a0}"]
    );
    assert_eq!(choose_splash(&[], 42), "missingno");
    // Every seed still selects an in-range line through nextInt.
    for seed in 0..32 {
        assert!(parsed.contains(&choose_splash(&parsed, seed)));
    }
}

#[test]
fn splash_date_overrides_use_native_month_day_contract() {
    assert_eq!(date_override(11, 9), Some("Happy birthday, ez!"));
    assert_eq!(date_override(6, 1), Some("Happy birthday, Notch!"));
    assert_eq!(date_override(12, 24), Some("Merry X-mas!"));
    assert_eq!(date_override(1, 1), Some("Happy new year!"));
    assert_eq!(splash_for_date("random".into(), 2, 29), "random");
}

#[test]
fn local_calendar_output_accepts_only_valid_month_and_day_fields() {
    assert_eq!(parse_month_day("11 09\n"), Some((11, 9)));
    assert_eq!(parse_month_day("6 1"), Some((6, 1)));
    assert_eq!(parse_month_day("13 1"), None);
    assert_eq!(parse_month_day("12 32"), None);
    assert_eq!(parse_month_day("12 24 extra"), None);
    assert_eq!(parse_month_day("not a date"), None);
}

#[test]
fn splash_transform_has_native_anchor_and_bounded_wave() {
    let (anchor, scale) = splash_transform(427, 100, 0);
    // 427 / 2 = 213 with Java int division, then + 90.
    assert_eq!(anchor, [303.0, 70.0]);
    assert!((scale - 1.363_636_4).abs() < 1e-6);
    let (_, peak) = splash_transform(427, 100, 250);
    assert!(peak < scale);
    assert!((splash_scale(100, 750) - peak).abs() < 1e-6);
}

#[test]
fn splash_rotation_uses_native_angle_around_logical_anchor() {
    let mut vertex = Vertex {
        position: [1.0, 0.0],
        uv: [0.0; 2],
        color: [1.0; 4],
    };
    rotate_vertices(
        std::slice::from_mut(&mut vertex),
        (100, 100),
        1.0,
        [50.0, 50.0],
        -std::f32::consts::FRAC_PI_2,
    );
    assert!(vertex.position[0].abs() < 1e-6);
    assert!((vertex.position[1] + 1.0).abs() < 1e-6);
}

#[test]
fn splash_rotation_preserves_pixel_distance_on_widescreen() {
    let mut vertex = Vertex {
        position: [0.25, 0.0],
        uv: [0.0; 2],
        color: [1.0; 4],
    };
    rotate_vertices(
        std::slice::from_mut(&mut vertex),
        (800, 400),
        1.0,
        [400.0, 200.0],
        std::f32::consts::FRAC_PI_2,
    );
    assert!(vertex.position[0].abs() < 1e-6);
    assert!((vertex.position[1] - 0.5).abs() < 1e-6);
}

#[test]
fn narrow_buttons_crop_texture_from_both_ends() {
    let mut vertices = Vec::new();
    draw_button(&mut vertices, (400, 200), 1.0, [10.0, 20.0, 70.0, 20.0], 1);
    assert_eq!(vertices[0].uv[0], 0.0);
    assert_eq!(vertices[1].uv[0], 35.0 / 512.0);
    assert_eq!(vertices[6].uv[0], 165.0 / 512.0);
    assert_eq!(vertices[7].uv[0], 200.0 / 512.0);
}

#[test]
fn main_menu_draws_splash_after_both_native_logo_quads() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(854, 480, 1);
    let vertices = menu_vertices(
        (854, 480),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::MainMenu,
        (0.0, 0.0),
    );
    let first_yellow = vertices
        .iter()
        .position(|vertex| vertex.color == [1.0, 1.0, 0.0, 1.0])
        .expect("synthetic splash emits yellow glyphs");
    assert!(first_yellow >= 24, "both logo quads precede the splash");
}

#[test]
fn auto_scaled_resolution_matches_pinned_native_profiles_and_resize() {
    for (width, height, scale, logical) in [
        (854, 480, 2, (427, 240)),
        (1280, 720, 3, (427, 240)),
        (1280, 800, 3, (427, 267)),
    ] {
        let layout = Layout::with_gui_scale(width, height, 0);
        assert_eq!(layout.scale, scale);
        assert_eq!((layout.width, layout.height), logical);
    }
    // Native da.f: 640 * 427 / 1280 = 213 (int), and the bottom-left
    // LWJGL mouse y converts back to 120.
    assert_eq!(
        Layout::with_gui_scale(1280, 720, 0).point((640.0, 360.0)),
        (213.0, 120.0)
    );
    for (width, height, setting, scale) in [(854, 480, 1, 1), (1280, 720, 3, 3)] {
        assert_eq!(Layout::with_gui_scale(width, height, setting).scale, scale);
    }
    // Pinned native.tsv row: a fixed Large setting still stops at 2 for
    // 854x480 because scale 3 would be below 320x240.
    let bounded = Layout::with_gui_scale(854, 480, 3);
    assert_eq!(
        (bounded.scale, bounded.width, bounded.height),
        (2, 427, 240)
    );
}

#[test]
fn native_menu_buttons_use_scaled_geometry_and_hover_state() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(1280, 720, 0);
    assert!(layout.singleplayer(640.0 / 3.0, 120.0));
    assert!(!layout.singleplayer(10.0, 10.0));
    assert!(layout.quit(
        layout.width as f32 / 2.0 + 50.0,
        layout.height as f32 / 4.0 + 140.0
    ));
    let vertices = menu_vertices(
        (1280, 720),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::MainMenu,
        (layout.width as f32 / 2.0, 110.0),
    );
    assert!(vertices.len() > 1000);
    // Positions may lie past NDC [-1, 1] (right-edge dirt tile, final
    // copyright glyph); the GPU clips them like native GL instead of
    // the vertices being clamped, which would rescale UVs.
    assert!(
        vertices
            .iter()
            .all(|v| v.position.iter().all(|p| p.is_finite()))
    );
    // The native GUI button texture is sampled in its atlas region.
    assert!(
        vertices
            .iter()
            .any(|v| v.uv[0] >= GUI_ORIGIN.0 as f32 / 512.0
                && v.uv[1] >= (GUI_ORIGIN.1 + 46) as f32 / 512.0)
    );
}

#[test]
fn native_tiled_menu_background_uses_the_original_tessellator_tint() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(854, 480, 1);
    let vertices = menu_vertices(
        (854, 480),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::MainMenu,
        (0.0, 0.0),
    );
    let expected = [64.0 / 255.0, 64.0 / 255.0, 64.0 / 255.0, 1.0];
    assert!(vertices[..6].iter().all(|vertex| vertex.color == expected));
}

#[test]
fn native_font_draws_full_cell_while_advancing_by_scanned_metrics() {
    let mut assets = MenuAssets::synthetic();
    assets.glyphs[b'A' as usize].width = 5;
    assets.glyphs[b'B' as usize].width = 3;
    let layout = Layout {
        width: 100,
        height: 100,
        scale: 1,
        display_width: 100,
        display_height: 100,
    };
    let mut vertices = Vec::new();
    draw_text(
        &mut vertices,
        (100, 100),
        layout,
        &assets,
        10.0,
        20.0,
        "AB",
        [1.0; 4],
    );
    assert_eq!(vertices.len(), 12);

    let ndc_x = |x: f32| 2.0 * x / 100.0 - 1.0;
    let ndc_y = |y: f32| 1.0 - 2.0 * y / 100.0;
    assert_eq!(vertices[0].position, [ndc_x(10.0), ndc_y(20.0)]);
    assert_eq!(vertices[1].position[0], ndc_x(10.0 + FONT_GLYPH_DRAW_WIDTH));
    assert_eq!(vertices[6].position, [ndc_x(15.0), ndc_y(20.0)]);
    assert_eq!(vertices[7].position[0], ndc_x(15.0 + FONT_GLYPH_DRAW_WIDTH));
    assert_eq!(vertices[0].uv, [264.0 / 512.0, 288.0 / 512.0]);
    assert_eq!(vertices[6].uv, [272.0 / 512.0, 288.0 / 512.0]);
}

#[test]
fn native_centered_text_uses_integer_half_width_for_odd_labels() {
    let mut assets = MenuAssets::synthetic();
    // Reproduce the pinned font metric width that makes the Mods label odd.
    let text = "Mods and Texture Packs";
    assets.glyphs.fill(Glyph { width: 4 });
    assert_eq!(text_width(&assets, text), 88);
    assets.glyphs[b'M' as usize].width = 5;
    assert_eq!(text_width(&assets, text), 89);

    let mut vertices = Vec::new();
    let layout = Layout {
        width: 854,
        height: 480,
        scale: 1,
        display_width: 854,
        display_height: 480,
    };
    draw_centered_text(
        &mut vertices,
        (854, 480),
        layout,
        &assets,
        427.0,
        100.0,
        text,
        [1.0; 4],
        false,
    );
    let expected_x = 427.0 - (89 / 2) as f32;
    let actual_x = (vertices[0].position[0] + 1.0) * 854.0 / 2.0;
    assert_eq!(actual_x, expected_x);
    assert_eq!(expected_x, 383.0);
}

#[test]
fn blank_font_cells_keep_the_native_one_pixel_advance() {
    let blank = image::RgbaImage::new(128, 128);
    assert_eq!(glyph(&blank, b'A').width, 1);
    assert_eq!(glyph(&blank, b' ').width, 4);
}

#[test]
fn main_menu_includes_pinned_version_and_copyright_decorations() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(854, 480, 1);
    let vertices = menu_vertices(
        (854, 480),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::MainMenu,
        (0.0, 0.0),
    );
    let at = |x: f32, y: f32, color: [f32; 4]| {
        let position = [2.0 * x / 854.0 - 1.0, 1.0 - 2.0 * y / 480.0];
        vertices
            .iter()
            .any(|vertex| vertex.position == position && vertex.color == color)
    };
    assert!(at(
        2.0,
        2.0,
        [80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 1.0]
    ));
    assert!(at(
        3.0,
        3.0,
        [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0]
    ));
    let footer_x =
        854.0 - text_width(&assets, "Copyright Mojang AB. Do not distribute.") as f32 - 2.0;
    assert!(at(footer_x, 470.0, [1.0; 4]));
    assert!(at(
        footer_x + 1.0,
        471.0,
        [63.0 / 255.0, 63.0 / 255.0, 63.0 / 255.0, 1.0]
    ));
}

#[test]
fn splash_selection_uses_java_util_random_next_int() {
    // Sequences captured from java.util.Random on the pinned Java 8 JVM.
    let mut random = JavaRandom::new(42);
    let values: Vec<i32> = (0..8).map(|_| random.next_int(100)).collect();
    assert_eq!(values, [30, 63, 48, 84, 70, 25, 5, 18]);
    let mut random = JavaRandom::new(123_456_789);
    let values: Vec<i32> = (0..8).map(|_| random.next_int(37)).collect();
    assert_eq!(values, [33, 6, 21, 35, 32, 9, 0, 10]);
    // Power-of-two and rejection paths stay in range.
    let mut random = JavaRandom::new(7);
    for bound in [1, 2, 4, 8, 16, 3, 37, 226] {
        for _ in 0..64 {
            let value = random.next_int(bound);
            assert!((0..bound).contains(&value));
        }
    }
    let lines: Vec<String> = (0..37).map(|index| format!("line {index}")).collect();
    assert_eq!(choose_splash(&lines, 123_456_789), "line 33");
}

#[test]
fn native_world_rows_format_java_date_and_float_size() {
    // new SimpleDateFormat() with en_US data on Java 8, TZ=UTC.
    assert_eq!(format_last_played(0), "1/1/70 12:00 AM");
    assert_eq!(format_last_played(86_400_000), "1/2/70 12:00 AM");
    assert_eq!(format_last_played(1_292_345_678_000), "12/14/10 4:54 PM");
    assert_eq!(format_last_played(1_700_000_400_000), "11/14/23 10:20 PM");
    assert_eq!(format_last_played(1_700_000_399_000), "11/14/23 10:19 PM");
    // Float.toString((SizeOnDisk / 1024 * 100 / 1024) / 100.0f).
    assert_eq!(format_size_mb(0), "0.0");
    assert_eq!(format_size_mb(1_024), "0.0");
    assert_eq!(format_size_mb(1_048_576), "1.0");
    assert_eq!(format_size_mb(1_536_000), "1.46");
    assert_eq!(format_size_mb(234_567), "0.22");
    assert_eq!(format_size_mb(67_108_864), "64.0");
    assert_eq!(format_size_mb(51_200), "0.04");
    let entry = entry("MenuCurrent", 1_700_000_300_000, 1_536_000, 19132);
    assert_eq!(
        world_summary(&entry),
        "MenuCurrent (11/14/23 10:18 PM, 1.46 MB)"
    );
}

fn entry(
    folder: &str,
    last_played: i64,
    size_on_disk: i64,
    version: i32,
) -> beta_viewer::world_select::WorldEntry {
    beta_viewer::world_select::WorldEntry {
        folder: folder.into(),
        display_name: folder.into(),
        last_played,
        size_on_disk,
        version,
        spawn: [0, 64, 0],
        regions: vec![],
        launch_reason: None,
        native_visible: true,
        pins: vec![],
    }
}

#[test]
fn world_list_rows_and_native_button_grid_fit_resized_scaled_viewport() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(854, 480, 0);
    let entry = entry("world-a", 4, 0, 19132);
    let scroll = layout.clamp_scroll(0.0, 1);
    assert_eq!(layout.row_at(213.0, 100.0, 1, scroll), Some(0));
    assert_eq!(layout.row_at(31.0, 100.0, 1, scroll), None);
    assert!(layout.select_world(100.0, layout.height as f32 - 48.0));
    assert!(layout.cancel(220.0, layout.height as f32 - 20.0));
    let vertices = menu_vertices(
        (854, 480),
        layout,
        &assets,
        &[entry],
        Some(0),
        scroll,
        Page::WorldList,
        (0.0, 0.0),
    );
    assert!(vertices.len() > 200);
    assert!(vertices.iter().all(|v| {
        v.position
            .iter()
            .all(|p| p.is_finite() && (-1.0..=1.0).contains(p))
    }));
}

#[test]
fn native_layout_uses_java_integer_halves_for_odd_widths() {
    // 427 logical pixels is odd: 427/2 = 213, never 213.5.
    let layout = Layout::with_gui_scale(427, 240, 1);
    assert_eq!(layout.width, 427);
    assert!(layout.singleplayer(213.0, 118.0));
    assert!(layout.singleplayer(113.0, 118.0));
    assert!(!layout.singleplayer(112.0, 118.0));
    // Button hit tests use half-open [x, x+width) ranges.
    assert!(!layout.singleplayer(313.0, 118.0));
    // height / 4 = 60, so the Options/Quit row starts at 192.
    assert!(layout.quit(215.0, 192.0));
    assert!(!layout.quit(215.0, 191.0));
}

#[test]
fn native_mouse_mapping_uses_integer_da_f_arithmetic() {
    let layout = Layout::with_gui_scale(1280, 720, 0);
    assert_eq!(layout.scale, 3);
    // x = mouseX * 427 / 1280; y converts the bottom-left LWJGL mouse.
    assert_eq!(layout.point((640.0, 360.0)), (213.0, 120.0));
    assert_eq!(layout.point((0.0, 0.0)), (0.0, 0.0));
    assert_eq!(layout.point((1279.0, 719.0)), (426.0, 239.0));
    // Not physical / scale: 100 / 3 = 33.33 truncates to 33.
    assert_eq!(layout.point((100.0, 100.0)), (33.0, 33.0));
}

#[test]
fn native_short_list_centers_with_java_truncation_and_clamps_scroll() {
    let layout = Layout::with_gui_scale(427, 240, 1);
    // content 3*36 = 108, viewport 144-4 = 140 -> max = -32 -> /2 = -16.
    assert_eq!(layout.max_scroll(3), -16.0);
    assert_eq!(layout.clamp_scroll(0.0, 3), -16.0);
    // Odd negative maximum truncates toward zero: 36-(145-4) = -105 -> -52.
    let odd = Layout::with_gui_scale(427, 241, 1);
    assert_eq!(odd.max_scroll(1), -52.0);
    // Overflow clamps into [0, max].
    assert_eq!(layout.max_scroll(10), 220.0);
    assert_eq!(layout.clamp_scroll(-5.0, 10), 0.0);
    assert_eq!(layout.clamp_scroll(1000.0, 10), 220.0);
}

#[test]
fn native_row_hitbox_uses_scroll_and_inclusive_horizontal_bounds() {
    let layout = Layout::with_gui_scale(427, 240, 1);
    let scroll = layout.clamp_scroll(0.0, 3); // -16, first row top = 52
    assert_eq!(layout.row_at(213.0, 52.0, 3, scroll), Some(0));
    assert_eq!(layout.row_at(213.0, 87.0, 3, scroll), Some(0));
    assert_eq!(layout.row_at(213.0, 88.0, 3, scroll), Some(1));
    assert_eq!(layout.row_at(103.0, 52.0, 3, scroll), Some(0));
    assert_eq!(layout.row_at(323.0, 52.0, 3, scroll), Some(0));
    assert_eq!(layout.row_at(102.0, 52.0, 3, scroll), None);
    assert_eq!(layout.row_at(324.0, 52.0, 3, scroll), None);
    assert_eq!(layout.row_at(213.0, 31.0, 3, scroll), None);
    assert_eq!(layout.row_at(213.0, 177.0, 3, scroll), None);
    assert_eq!(layout.row_at(213.0, 124.0, 2, scroll), None);
}

#[test]
fn native_list_overlay_tiles_dirt_with_scroll_phase() {
    let mut vertices = Vec::new();
    draw_list_overlay(&mut vertices, (427, 240), 1.0, 100, 32, 100, 5);
    // First texel row is ((32 + 5) mod 32) / 2 = 2.5.
    assert_eq!(vertices[0].uv[1] * 512.0, 2.5);
    assert_eq!(
        vertices[0].color,
        [32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0, 1.0]
    );
    // The 16-texel atlas tile is never sampled outside its own region.
    assert!(
        vertices
            .iter()
            .all(|v| (0.0..=16.0).contains(&(v.uv[1] * 512.0)))
    );

    // A phase near the wrap boundary splits one 32-pixel tile.
    let mut wrapped = Vec::new();
    draw_list_overlay(&mut wrapped, (427, 240), 1.0, 32, 32, 64, 30);
    // v starts at 15 and wraps through 16 -> 0.
    assert!(wrapped.iter().any(|v| v.uv[1] * 512.0 == 15.0));
    assert!(wrapped.iter().any(|v| v.uv[1] * 512.0 == 0.0));
    assert!(
        wrapped
            .iter()
            .all(|v| (0.0..=16.0).contains(&(v.uv[1] * 512.0)))
    );
}

#[test]
fn native_row_text_starts_at_integer_left_edge() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(427, 240, 1);
    let scroll = layout.clamp_scroll(0.0, 1); // -52, row top = 88
    let vertices = menu_vertices(
        (427, 240),
        layout,
        &assets,
        &[entry("World", 0, 0, 19132)],
        None,
        scroll,
        Page::WorldList,
        (0.0, 0.0),
    );
    let ndc = |x: f32, y: f32| [2.0 * x / 427.0 - 1.0, 1.0 - 2.0 * y / 240.0];
    // width/2 - 106 = 107 for the main text, +1 for the native shadow.
    assert!(vertices.iter().any(|v| v.position == ndc(107.0, 89.0)));
    assert!(vertices.iter().any(|v| v.position == ndc(108.0, 90.0)));
    // Summary line is 11 pixels lower.
    assert!(vertices.iter().any(|v| v.position == ndc(107.0, 100.0)));
}

#[test]
fn native_conversion_line_is_drawn_only_for_non_current_versions() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(427, 240, 1);
    let scroll = layout.clamp_scroll(0.0, 1);
    let count = |version: i32| {
        menu_vertices(
            (427, 240),
            layout,
            &assets,
            &[entry("World", 0, 0, version)],
            None,
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        )
        .len()
    };
    // "Must be converted! " is 16 letters + 3 spaces = 19 glyphs, drawn
    // as a shadow pass plus the main pass.
    assert_eq!(count(0) - count(19132), 19 * 6 * 2);
}

#[test]
fn native_selection_outline_is_gray_outer_and_black_inner() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(427, 240, 1);
    let scroll = layout.clamp_scroll(0.0, 1);
    let vertices = menu_vertices(
        (427, 240),
        layout,
        &assets,
        &[entry("World", 0, 0, 19132)],
        Some(0),
        scroll,
        Page::WorldList,
        (0.0, 0.0),
    );
    let ndc_x = |x: f32| 2.0 * x / 427.0 - 1.0;
    let ndc_y = |y: f32| 1.0 - 2.0 * y / 240.0;
    // Row top is 88: outer border spans y 86..122, inner 87..121.
    assert!(vertices.iter().any(
        |v| v.color == [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]
            && v.position == [ndc_x(103.0), ndc_y(86.0)]
    ));
    assert!(
        vertices
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position == [ndc_x(104.0), ndc_y(87.0)])
    );
}

#[test]
fn native_scrollbar_and_edge_fades_follow_lg_geometry() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(427, 240, 1);
    let entries: Vec<_> = (0..10)
        .map(|index| entry(&format!("w{index}"), index, 0, 19132))
        .collect();
    let scroll = layout.clamp_scroll(0.0, entries.len());
    let frame = menu_vertices(
        (427, 240),
        layout,
        &assets,
        &entries,
        None,
        scroll,
        Page::WorldList,
        (0.0, 0.0),
    );
    let ndc_x = |x: f32| 2.0 * x / 427.0 - 1.0;
    let ndc_y = |y: f32| 1.0 - 2.0 * y / 240.0;
    // Track: black, x = width/2 + 124 = 337, full viewport 32..176.
    assert!(
        frame
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position == [ndc_x(337.0), ndc_y(32.0)])
    );
    // Thumb: gray 0x808080 and light 0xC0C0C0 highlight.
    assert!(frame.iter().any(
        |v| v.color == [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]
            && v.position[0] == ndc_x(337.0)
    ));
    assert!(frame.iter().any(
        |v| v.color == [192.0 / 255.0, 192.0 / 255.0, 192.0 / 255.0, 1.0]
            && v.position[0] == ndc_x(337.0)
    ));
    // Top fade: opaque black at y=32, transparent at y=36.
    assert!(
        frame
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 0.0] && v.position[1] == ndc_y(36.0))
    );
    assert!(
        frame
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 0.0] && v.position[1] == ndc_y(172.0))
    );

    // A short list has no scrollbar.
    let short = menu_vertices(
        (427, 240),
        layout,
        &assets,
        &[entry("only", 0, 0, 19132)],
        None,
        layout.clamp_scroll(0.0, 1),
        Page::WorldList,
        (0.0, 0.0),
    );
    assert!(
        !short
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position[0] == ndc_x(337.0))
    );
}

#[test]
fn native_create_is_always_enabled_and_row_buttons_follow_selection() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(427, 240, 1);
    let scroll = layout.clamp_scroll(0.0, 1);
    let half = (layout.width / 2) as f32;
    // Native button texture state rows: 46 (disabled), 66 (normal).
    let state_of = |selected: Option<usize>, x: f32, y: f32| -> u32 {
        let vertices = menu_vertices(
            (427, 240),
            layout,
            &assets,
            &[entry("World", 0, 0, 19132)],
            selected,
            scroll,
            Page::WorldList,
            (0.0, 0.0),
        );
        let ndc = [2.0 * x / 427.0 - 1.0, 1.0 - 2.0 * y / 240.0];
        let vertex = vertices
            .iter()
            .find(|v| v.position == ndc && v.uv[0] == 0.0 && v.uv[1] >= GUI_ORIGIN.1 as f32 / 512.0)
            .expect("button quad vertex");
        ((vertex.uv[1] * 512.0 - GUI_ORIGIN.1 as f32 - 46.0) / 20.0) as u32
    };
    let top = 240.0 - 52.0;
    let bottom = 240.0 - 28.0;
    assert_eq!(state_of(None, half - 154.0, top), 0); // Play
    assert_eq!(state_of(None, half - 154.0, bottom), 0); // Rename
    assert_eq!(state_of(None, half - 74.0, bottom), 0); // Delete
    assert_eq!(state_of(None, half + 4.0, top), 1); // Create
    assert_eq!(state_of(None, half + 4.0, bottom), 1); // Cancel
    for (x, y) in [
        (half - 154.0, top),
        (half - 154.0, bottom),
        (half - 74.0, bottom),
        (half + 4.0, top),
        (half + 4.0, bottom),
    ] {
        assert_eq!(state_of(Some(0), x, y), 1);
    }
}

#[test]
fn right_edge_quads_keep_unclamped_uv_gradient_for_dirt_and_final_period() {
    // GUI3 last partial dirt tile: logical x 416, width 11 on a
    // 427x240 scaled surface shown at 1280x720 (427*3 = 1281 > 1280).
    // Clamping the right vertex to NDC 1.0 compressed its 5.5-texel UV
    // span and flipped texels at physical x=1265/1271/1277.
    let mut tile = Vec::new();
    quad(
        &mut tile,
        (1280, 720),
        3.0,
        [416.0, 0.0, 11.0, 32.0],
        [0.0, 0.0, 5.5, 16.0],
        [1.0; 4],
    );
    let expected_right = 2.0 * 427.0 * 3.0 / 1280.0 - 1.0;
    assert!(expected_right > 1.0);
    assert!((tile[1].position[0] - expected_right).abs() < 1e-6);
    assert_eq!(tile[1].uv[0] - tile[0].uv[0], 5.5 / 512.0);

    // Copyright final '.' (glyph width 2 from the pinned font): its
    // 7.99-wide quad starts 2 logical px before the right edge and
    // extends past it at GUI2/GUI3. Unclamped, screen-space
    // interpolation still lands physical pixels 1270/1271 (GUI3) and
    // 1016/1017 (GUI2) inside ink texel 0.
    let assets = MenuAssets::synthetic();
    for (size, scale, glyph_x, ink_pixels) in [
        ((1280_u32, 720_u32), 3.0_f32, 423.0_f32, [1270.0, 1271.0]),
        ((1024_u32, 768_u32), 2.0_f32, 508.0_f32, [1016.0, 1017.0]),
    ] {
        let layout = Layout {
            width: (size.0 as f32 / scale) as u32,
            height: (size.1 as f32 / scale) as u32,
            scale: scale as u32,
            display_width: size.0,
            display_height: size.1,
        };
        let mut glyph = Vec::new();
        draw_text(
            &mut glyph, size, layout, &assets, glyph_x, 0.0, ".", [1.0; 4],
        );
        let expected = 2.0 * (glyph_x + FONT_GLYPH_DRAW_WIDTH) * scale / size.0 as f32 - 1.0;
        assert!(expected > 1.0, "period quad extends past the edge");
        assert!((glyph[1].position[0] - expected).abs() < 1e-6);
        assert!((glyph[1].uv[0] - glyph[0].uv[0] - FONT_GLYPH_DRAW_WIDTH / 512.0).abs() < 1e-7);
        for pixel in ink_pixels {
            let fraction = (pixel + 0.5 - glyph_x * scale) / (FONT_GLYPH_DRAW_WIDTH * scale);
            assert!(
                fraction * FONT_GLYPH_DRAW_WIDTH < 1.0,
                "pixel {pixel} must sample ink texel 0"
            );
        }
    }
}

#[test]
fn background_tiles_match_one_repeat_quad_at_the_partial_right_tile() {
    // Native one-quad mapping at 1280x720/GUI3: texel =
    // floor(logical_x / 2) mod 16, logical_x = (pixel + 0.5) / 3.
    // The Rust tiles split only at 32-logical repeat boundaries, so the
    // last partial tile (logical x 416, width 11) must carry the same
    // texels as the one quad — including columns 1265/1271/1277.
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(1280, 720, 3);
    let frame = menu_vertices(
        (1280, 720),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::MainMenu,
        (0.0, 0.0),
    );
    // 14 tiles per row (0, 32, ..., 416); the first row's last tile is
    // vertices 78..84, tinted with the native background tint.
    let tile = &frame[78..84];
    let logical_x = |ndc_x: f32| (ndc_x + 1.0) * 1280.0 / 6.0;
    assert_eq!(logical_x(tile[0].position[0]), 416.0);
    assert_eq!(logical_x(tile[1].position[0]), 427.0);
    assert_eq!(tile[0].uv[0], 0.0);
    assert_eq!(tile[1].uv[0] - tile[0].uv[0], 5.5 / 512.0);
    // Derive the sampled texel from the vertices the renderer will
    // actually interpolate, not from a re-derived formula: the GPU walks
    // the UV linearly, atlas px = u * SHEET_SIZE, and the dirt tile is
    // one atlas px per native texel (16 atlas px per 32 logical px), so
    // the native texel is floor(atlas px). It must equal native's
    // one-quad texel floor(logical / 2) — 208 texels (416 logical px)
    // into the row is a whole repeat, so the residues match.
    let u0 = tile[0].uv[0] as f64;
    let u1 = tile[1].uv[0] as f64;
    let sampled_texel = |pixel: u32| -> i64 {
        let logical = (2.0 * pixel as f64 + 1.0) / 6.0;
        let fraction = (logical - 416.0) / 11.0;
        ((u0 + fraction * (u1 - u0)) * SHEET_SIZE as f64).floor() as i64
    };
    for pixel in 1248..1280_u32 {
        assert_eq!(
            sampled_texel(pixel).rem_euclid(16),
            (((2 * pixel + 1) / 12) as i64).rem_euclid(16),
            "physical pixel {pixel}"
        );
    }
    // The three columns the C02 paired report flagged at GUI3: with the
    // old clamped right vertex these sampled a compressed UV and flipped
    // to the wrong texel (native ink was there, Rust drew dirt).
    for (pixel, expected) in [(1265_u32, 2_i64), (1271, 3), (1277, 4)] {
        assert_eq!(
            sampled_texel(pixel).rem_euclid(16),
            expected,
            "flagged dirt column {pixel}"
        );
    }
}

#[test]
fn world_list_hides_native_discarded_rows_and_draws_backup_summary_natively() {
    let assets = MenuAssets::synthetic();
    let layout = Layout::with_gui_scale(1280, 720, 3);

    let mut backup = entry("MenuFallback", 1_700_000_200_000, 345_678, 19132);
    backup.display_name = "Native Backup".into();
    // Internal launch gate only (metadata from level.dat_old).
    backup.launch_reason = Some("level.dat unavailable; metadata from level.dat_old".into());
    let current = entry("MenuCurrent", 1_700_000_300_000, 123_456, 19132);
    let mut invalid = entry("MenuInvalid", 0, 0, 19132);
    invalid.display_name = "Malformed world".into();
    invalid.native_visible = false;
    invalid.launch_reason = Some("neither level.dat nor level.dat_old parses".into());

    assert_eq!(
        world_summary(&backup),
        "MenuFallback (11/14/23 10:16 PM, 0.32 MB)"
    );

    let with_invalid = menu_vertices(
        (1280, 720),
        layout,
        &assets,
        &[current.clone(), backup.clone(), invalid],
        None,
        0.0,
        Page::WorldList,
        (0.0, 0.0),
    );
    let visible_only = menu_vertices(
        (1280, 720),
        layout,
        &assets,
        &[current.clone(), backup.clone()],
        None,
        0.0,
        Page::WorldList,
        (0.0, 0.0),
    );
    // The discarded directory adds no row and does not recenter the
    // listed rows, their overlay phase, or the scrollbar.
    assert_eq!(with_invalid.len(), visible_only.len());
    assert!(
        with_invalid
            .iter()
            .zip(&visible_only)
            .all(|(a, b)| a.position == b.position && a.uv == b.uv && a.color == b.color)
    );

    // A gated backup row draws exactly like a launchable row with the
    // same metadata: native white name + summary, no safety reason text.
    let mut launchable_backup = backup.clone();
    launchable_backup.launch_reason = None;
    let launchable = menu_vertices(
        (1280, 720),
        layout,
        &assets,
        &[current, launchable_backup],
        None,
        0.0,
        Page::WorldList,
        (0.0, 0.0),
    );
    assert_eq!(visible_only.len(), launchable.len());
    assert!(
        visible_only
            .iter()
            .zip(&launchable)
            .all(|(a, b)| a.position == b.position && a.color == b.color)
    );

    // Two rows fit the GUI3 viewport, so there is no scrollbar track
    // at x = width/2 + 124 (logical 337).
    let scrollbar_x = 2.0 * 337.0 * 3.0 / 1280.0 - 1.0;
    assert!(
        !visible_only
            .iter()
            .any(|v| v.color == [0.0, 0.0, 0.0, 1.0] && v.position[0] == scrollbar_x)
    );
}

#[test]
fn pause_buttons_match_the_pinned_oz_layout() {
    for (width, height) in [(320, 240), (854, 480)] {
        let layout = Layout {
            width,
            height,
            scale: 1,
            display_width: width,
            display_height: height,
        };
        let half = (width / 2) as f32;
        let quarter = (height / 4) as f32;
        for (id, rect, _) in pause_widgets(layout) {
            assert_eq!(
                layout.pause_button(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0),
                Some(id),
                "{width}x{height} button {id}"
            );
        }
        assert_eq!(layout.pause_button(half, quarter + 60.0), None);
    }
}

#[test]
fn main_menu_options_button_matches_the_pinned_fu_rect() {
    let layout = Layout {
        width: 427,
        height: 240,
        scale: 2,
        display_width: 854,
        display_height: 480,
    };
    assert!(layout.options(213.0 - 51.0, 60.0 + 142.0));
    assert!(!layout.options(213.0 + 51.0, 60.0 + 142.0));
    assert!(layout.quit(213.0 + 51.0, 60.0 + 142.0));
}

#[test]
fn options_page_draws_labels_and_slider_knobs() {
    let assets = MenuAssets::synthetic();
    let layout = Layout {
        width: 427,
        height: 240,
        scale: 1,
        display_width: 427,
        display_height: 240,
    };
    let settings = GameSettings {
        music: 0.25,
        sensitivity: 0.5,
        ..GameSettings::default()
    };
    let vertices = vertices(
        (427, 240),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::Options(OptionsParent::MainMenu),
        (0.0, 0.0),
        &settings,
        CreateWorldView {
            state: &create_world_screen::CreateWorldState::new(),
            folder: "New World",
        },
        "Video Settings is not implemented",
    );
    assert!(!vertices.is_empty());
    // The music knob starts one quarter along the 142-pixel slider track.
    let knob_x = (427 / 2) as f32 - 155.0 + (142.0_f32 * 0.25) as i32 as f32;
    assert!(vertices.iter().any(|vertex| {
        vertex.uv[0] == 0.0
            && vertex.uv[1] == (32.0 + 66.0) / 512.0
            && (vertex.position[0] * 427.0 / 2.0 + 427.0 / 2.0 - knob_x).abs() < 0.01
    }));
}

#[test]
fn video_and_controls_pages_draw_every_native_widget() {
    let assets = MenuAssets::synthetic();
    let layout = Layout {
        width: 427,
        height: 240,
        scale: 1,
        display_width: 427,
        display_height: 240,
    };
    let settings = GameSettings::default();
    let state = create_world_screen::CreateWorldState::new();
    let create = CreateWorldView {
        state: &state,
        folder: "New World",
    };
    // Video: 8 settings + Done. Controls: 10 bindings + Done + Reset Keys.
    for (page, buttons) in [(Page::VideoSettings, 9), (Page::Controls, 12)] {
        let vertices = vertices(
            (427, 240),
            layout,
            &assets,
            &[],
            None,
            0.0,
            page,
            (0.0, 0.0),
            &settings,
            create,
            "",
        );
        assert!(!vertices.is_empty(), "{page:?}");
        // Two button quads per widget (six vertices each, three sharing the
        // top texture row) at the non-hover state.
        let button_vertices = vertices
            .iter()
            .filter(|vertex| (vertex.uv[1] - (32.0 + 66.0) / 512.0).abs() < 1e-6)
            .count();
        assert_eq!(button_vertices, buttons * 6, "{page:?}");
    }
}

#[test]
fn create_world_page_draws_pinned_widgets_and_field_text() {
    let assets = MenuAssets::synthetic();
    let layout = Layout {
        width: 427,
        height: 240,
        scale: 1,
        display_width: 427,
        display_height: 240,
    };
    let mut state = create_world_screen::CreateWorldState::new();
    state.name =
        create_world_screen::TextField::new("My World", create_world_screen::NAME_MAX_LENGTH);
    let vertices = vertices(
        (427, 240),
        layout,
        &assets,
        &[],
        None,
        0.0,
        Page::CreateWorld,
        (0.0, 0.0),
        &GameSettings::default(),
        CreateWorldView {
            state: &state,
            folder: "My World",
        },
        "",
    );
    assert!(!vertices.is_empty());
    // Buttons at the native world_create coordinates exist in the atlas
    // region used by `ke`, and the focused name field adds a cursor quad.
    let create = create_world_screen::buttons(427, 240)[0];
    assert!(vertices.iter().any(|v| v.uv[1] >= (32.0 + 46.0) / 512.0));
    assert!(create.contains(create.x + 2.0, create.y + 2.0));
    // The focused field draws the native 1x8 white cursor quad.
    assert!(vertices.chunks(6).any(|quad| {
        quad[0].uv == [511.0 / 512.0, 511.0 / 512.0]
            && ((quad[1].position[0] - quad[0].position[0]) - 2.0 / 427.0).abs() < 1e-6
            && ((quad[0].position[1] - quad[2].position[1]) - 16.0 / 240.0).abs() < 1e-6
    }));
}

#[test]
fn world_list_create_button_hit_test_matches_the_drawn_rect() {
    let layout = Layout {
        width: 427,
        height: 240,
        scale: 1,
        display_width: 427,
        display_height: 240,
    };
    assert!(layout.world_list_create(213.0 + 4.0, 240.0 - 52.0));
    assert!(layout.world_list_create(213.0 + 153.0, 240.0 - 33.0));
    assert!(!layout.world_list_create(213.0 + 3.0, 240.0 - 52.0));
    assert!(!layout.world_list_create(213.0 + 4.0, 240.0 - 53.0));
    // The Play button occupies the left half of the same row.
    assert!(layout.select_world(213.0 - 154.0, 240.0 - 52.0));
    assert!(!layout.world_list_create(213.0 - 154.0, 240.0 - 52.0));
}
