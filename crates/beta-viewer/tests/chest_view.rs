use beta_core::{
    items::{Inventory, ItemStack},
    nbt::{Tag, TagType},
};
use beta_viewer::chest_view::{
    self, ChestLayout, ChestView, ChestViewError, LOWER_UV, UPPER_UV, hit_test, layout,
};

const SLOTS_TSV: &str = include_str!("../../../tests/fixtures/container_ui/slots.tsv");
const LAYOUT_TSV: &str = include_str!("../../../tests/fixtures/container_ui/layout.tsv");

#[derive(Debug, Clone, Copy)]
struct ScreenRow {
    xsize: u32,
    ysize: u32,
    rows: u32,
    allow_user_input: u32,
}

#[derive(Debug, Clone, Copy)]
struct DrawRow {
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    dx: i32,
    dy: i32,
}

fn chest_slot_rows() -> Vec<(usize, i32, i32)> {
    let mut chest = Vec::new();
    let mut dispenser = 0;
    for line in SLOTS_TSV.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 4, "bad slots row {line}");
        let slot: usize = fields[1].parse().unwrap();
        let x: i32 = fields[2].parse().unwrap();
        let y: i32 = fields[3].parse().unwrap();
        match fields[0] {
            "chest" => chest.push((slot, x, y)),
            "dispenser" => dispenser += 1,
            other => panic!("unknown container {other}"),
        }
    }
    assert_eq!(chest.len(), 63);
    assert_eq!(dispenser, 45);
    for (index, &(slot, _, _)) in chest.iter().enumerate() {
        assert_eq!(slot, index, "chest rows must be ordered 0..62");
    }
    chest
}

fn hp_screen_row() -> ScreenRow {
    let mut found = None;
    for line in LAYOUT_TSV.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields[0] == "screen" && fields[1] == "hp" {
            assert_eq!(fields.len(), 6, "bad screen row {line}");
            found = Some(ScreenRow {
                xsize: fields[2].parse().unwrap(),
                ysize: fields[3].parse().unwrap(),
                rows: fields[4].parse().unwrap(),
                allow_user_input: fields[5].parse().unwrap(),
            });
        }
    }
    found.expect("hp screen row")
}

fn hp_draw_rows() -> Vec<DrawRow> {
    let mut rows = Vec::new();
    for line in LAYOUT_TSV.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields[0] == "draw" && fields[1] == "hp" {
            assert_eq!(fields.len(), 9, "bad draw row {line}");
            assert_eq!(fields[2], "gui/container.png");
            rows.push(DrawRow {
                u: fields[3].parse().unwrap(),
                v: fields[4].parse().unwrap(),
                w: fields[5].parse().unwrap(),
                h: fields[6].parse().unwrap(),
                dx: fields[7].parse().unwrap(),
                dy: fields[8].parse().unwrap(),
            });
        }
    }
    assert_eq!(rows.len(), 2);
    rows
}

/// First chest slot whose rectangle disagrees with the frozen native rows.
fn first_bad_slot(layout: &ChestLayout) -> Option<usize> {
    let scale = layout.scale as f32;
    for (slot, x, y) in chest_slot_rows() {
        let rect = layout.slots[slot];
        if rect.x != layout.panel.x + x as f32 * scale
            || rect.y != layout.panel.y + y as f32 * scale
            || rect.width != 16.0 * scale
            || rect.height != 16.0 * scale
        {
            return Some(slot);
        }
    }
    None
}

/// First mismatching hp layout fact (screen size or either background blit).
fn first_bad_hp_layout(layout: &ChestLayout) -> Option<&'static str> {
    let scale = layout.scale as f32;
    let screen = hp_screen_row();
    if layout.panel.width != screen.xsize as f32 * scale {
        return Some("screen width");
    }
    if layout.panel.height != screen.ysize as f32 * scale {
        return Some("screen height");
    }
    let draws = hp_draw_rows();
    let upper = draws[0];
    if (upper.u, upper.v) != UPPER_UV
        || layout.upper.x != layout.panel.x + upper.dx as f32 * scale
        || layout.upper.y != layout.panel.y + upper.dy as f32 * scale
        || layout.upper.width != upper.w as f32 * scale
        || layout.upper.height != upper.h as f32 * scale
    {
        return Some("upper blit");
    }
    let lower = draws[1];
    if (lower.u, lower.v) != LOWER_UV
        || layout.lower.x != layout.panel.x + lower.dx as f32 * scale
        || layout.lower.y != layout.panel.y + lower.dy as f32 * scale
        || layout.lower.width != lower.w as f32 * scale
        || layout.lower.height != lower.h as f32 * scale
    {
        return Some("lower blit");
    }
    None
}

/// Deliberately wrong 16x16 hitbox used only to prove the native 18x18 box.
fn hit_test_16(layout: &ChestLayout, x: f32, y: f32) -> Option<usize> {
    layout
        .slots
        .iter()
        .position(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
}

fn stack(id: u16, count: u8) -> ItemStack {
    ItemStack::new(id, count, 0).unwrap()
}

fn item_tag(slot: usize, id: i16, count: i8, extra: bool) -> Tag {
    let mut fields = vec![
        ("Slot".into(), Tag::Byte(slot as i8)),
        ("id".into(), Tag::Short(id)),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(0)),
    ];
    if extra {
        fields.push(("FutureItem".into(), Tag::String("untouched".into())));
    }
    Tag::Compound(fields)
}

fn chest_tag(pos: [i32; 3], items: Vec<Tag>) -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(pos[0])),
        ("y".into(), Tag::Int(pos[1])),
        ("z".into(), Tag::Int(pos[2])),
        (
            "Items".into(),
            Tag::List {
                element_type: if items.is_empty() {
                    TagType::End
                } else {
                    TagType::Compound
                },
                values: items,
            },
        ),
    ])
}

fn chest_with(slot: usize, id: i16, count: i8) -> Tag {
    chest_tag([1, 64, 2], vec![item_tag(slot, id, count, false)])
}

#[test]
fn every_chest_slot_row_matches_the_native_fixture_at_scales_1_2_3() {
    for (width, height, scale) in [(854, 480, 1), (1280, 720, 2), (1920, 1080, 3)] {
        let layout = chest_view::layout(width, height, scale);
        assert_eq!(layout.scale, scale);
        assert_eq!(first_bad_slot(&layout), None, "scale {scale}");
    }
}

#[test]
fn hp_screen_and_draw_rows_match_the_native_fixture_at_scales_1_2_3() {
    let screen = hp_screen_row();
    // Runtime-reflected facts: three chest rows and no user input.
    assert_eq!((screen.rows, screen.allow_user_input), (3, 0));
    for scale in [1, 2, 3] {
        let layout = layout(854, 480, scale);
        assert_eq!(first_bad_hp_layout(&layout), None, "scale {scale}");
    }
}

#[test]
fn panel_is_centered_with_native_integer_division() {
    let layout = chest_view::layout(854, 480, 1);
    assert_eq!((layout.panel.x, layout.panel.y), (339.0, 156.0));
    let layout = chest_view::layout(854, 480, 2);
    assert_eq!((layout.panel.x, layout.panel.y), (250.0, 72.0));
    // 803/2 = 401 and 603/2 = 301: the logical size is floored before centering.
    let layout = chest_view::layout(803, 603, 2);
    assert_eq!((layout.panel.x, layout.panel.y), (224.0, 132.0));
    // Scale zero is clamped to one, like the native minimum GUI scale.
    let layout = chest_view::layout(320, 240, 0);
    assert_eq!(layout.scale, 1);
    assert_eq!((layout.panel.x, layout.panel.y), (72.0, 36.0));
}

#[test]
fn hit_test_uses_the_native_18x18_box_not_the_16x16_slot() {
    let layout = chest_view::layout(854, 480, 1);
    let first = layout.slots[0];
    let center_y = first.y + 8.0;
    assert_eq!(hit_test(&layout, first.x - 1.0, center_y), Some(0));
    assert_eq!(hit_test(&layout, first.x + 16.5, center_y), Some(0));
    // A 16x16 box misses both native edges.
    assert_eq!(hit_test_16(&layout, first.x - 1.0, center_y), None);
    assert_eq!(hit_test_16(&layout, first.x + 16.5, center_y), None);
    // Adjacent 18-wide boxes tile exactly: x+17 belongs to the next slot.
    assert_eq!(hit_test(&layout, first.x + 17.0, center_y), Some(1));
    // The last column has no neighbour, so x+17 is outside.
    let last_column = layout.slots[8];
    assert_eq!(
        hit_test(&layout, last_column.x + 17.0, last_column.y + 8.0),
        None
    );
    // Vertical edges: the hotbar is the last row.
    let hotbar = layout.slots[62];
    assert_eq!(hit_test(&layout, hotbar.x + 8.0, hotbar.y - 1.0), Some(62));
    assert_eq!(hit_test(&layout, hotbar.x + 8.0, hotbar.y + 17.0), None);
    // The margin is one GUI pixel, i.e. `scale` physical pixels.
    let scaled = chest_view::layout(1280, 720, 2);
    let first = scaled.slots[0];
    assert_eq!(hit_test(&scaled, first.x - 2.0, first.y + 8.0), Some(0));
    assert_eq!(hit_test(&scaled, first.x - 2.5, first.y + 8.0), None);
    assert_eq!(hit_test(&scaled, first.x + 33.5, first.y + 8.0), Some(0));
    assert_eq!(hit_test(&scaled, first.x + 34.0, first.y + 8.0), Some(1));
}

#[test]
fn deliberately_wrong_geometry_is_rejected_by_the_fixture_checks() {
    // Wrong panel height (167 drawn pixels instead of the native 168).
    let mut wrong = chest_view::layout(854, 480, 1);
    wrong.panel.height = 167.0;
    assert_eq!(first_bad_hp_layout(&wrong), Some("screen height"));
    // One-pixel slot pitch error.
    let mut wrong = chest_view::layout(854, 480, 1);
    wrong.slots[9].y += 1.0;
    assert_eq!(first_bad_slot(&wrong), Some(9));
    // Wrong lower blit offset.
    let mut wrong = chest_view::layout(854, 480, 1);
    wrong.lower.y += 1.0;
    assert_eq!(first_bad_hp_layout(&wrong), Some("lower blit"));
}

#[test]
fn container_indexes_map_to_player_main_and_hotbar_slots() {
    for index in 27..63usize {
        let player_slot = if index < 54 { index - 18 } else { index - 54 };
        let mut view = ChestView::open(&chest_tag([0, 64, 0], vec![])).unwrap();
        let mut inventory = Inventory::new();
        inventory.set_slot(player_slot, Some(stack(1, 1))).unwrap();
        assert!(view.click(&mut inventory, index, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(1, 1)), "container index {index}");
        assert_eq!(inventory.stack_at(player_slot).unwrap(), None);
    }
}

#[test]
fn return_cursor_inserts_and_clears_only_on_success() {
    let mut view = ChestView::open(&chest_with(0, 1, 5)).unwrap();
    let mut inventory = Inventory::new();
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    assert_eq!(view.cursor(), Some(stack(1, 5)));
    assert!(view.return_cursor(&mut inventory));
    assert_eq!(view.cursor(), None);
    assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(1, 5)));
    // No cursor is already a success.
    assert!(view.return_cursor(&mut inventory));

    // A partial compatible stack is merged.
    let mut view = ChestView::open(&chest_with(0, 1, 4)).unwrap();
    let mut inventory = Inventory::new();
    inventory.set_slot(3, Some(stack(1, 60))).unwrap();
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    assert!(view.return_cursor(&mut inventory));
    assert_eq!(inventory.stack_at(3).unwrap(), Some(stack(1, 64)));
    assert_eq!(inventory.stack_at(0).unwrap(), None);

    // A full inventory keeps the cursor and the view unchanged.
    let mut view = ChestView::open(&chest_with(0, 3, 7)).unwrap();
    let mut full = Inventory::new();
    for slot in 0..36 {
        full.set_slot(slot, Some(stack(1, 64))).unwrap();
    }
    assert!(view.click(&mut full, 0, false, false).unwrap());
    let before = full.clone();
    assert!(!view.return_cursor(&mut full));
    assert_eq!(view.cursor(), Some(stack(3, 7)));
    assert_eq!(full, before);
    assert!(matches!(view.close(), Err(ChestViewError::CursorHeld)));
}

#[test]
fn focus_loss_returns_the_cursor_and_closes() {
    let mut view = ChestView::open(&chest_with(0, 1, 3)).unwrap();
    let mut inventory = Inventory::new();
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    assert!(view.focus_lost(&mut inventory));
    assert_eq!(view.cursor(), None);
    assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(1, 3)));
    // Closed views ignore further clicks and stay closed.
    assert!(!view.click(&mut inventory, 0, false, false).unwrap());
    assert!(view.focus_lost(&mut inventory));
    assert!(view.close().is_ok());

    // Failed return keeps the view open with the cursor intact.
    let mut view = ChestView::open(&chest_with(0, 3, 2)).unwrap();
    let mut full = Inventory::new();
    for slot in 0..36 {
        full.set_slot(slot, Some(stack(1, 64))).unwrap();
    }
    assert!(view.click(&mut full, 0, false, false).unwrap());
    assert!(!view.focus_lost(&mut full));
    assert_eq!(view.cursor(), Some(stack(3, 2)));
    assert!(view.click(&mut full, 54, false, false).unwrap());
}
