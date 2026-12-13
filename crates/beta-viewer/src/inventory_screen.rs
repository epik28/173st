//! Focused inventory-screen state and keyboard transition rules.

use super::hud::{Rect, quad_vertices};
use beta_core::items::{Inventory, ItemStack};

pub const PANEL_WIDTH: f32 = 176.0;
pub const PANEL_HEIGHT: f32 = 166.0;
pub const MAIN_SLOT_COUNT: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InventoryLayout {
    pub panel: Rect,
    pub slots: [Rect; MAIN_SLOT_COUNT],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CraftingLayout {
    pub slots: [Rect; 4],
    pub result: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingHit {
    Grid(usize),
    Result,
}

pub struct InventoryVertices {
    pub panel: Vec<[f32; 4]>,
    /// Perspective-free projection of the native full-cube item branch.  The
    /// final three values are directional lighting baked per face.
    pub terrain_cubes: Vec<[f32; 7]>,
    pub terrain_items: Vec<[f32; 4]>,
    pub items: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAtlas {
    Terrain,
    Items,
}

/// One solid-color native durability overlay rectangle, in GUI pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DurabilityQuad {
    pub rect: Rect,
    pub rgb: [u8; 3],
}

/// Emit the native three layers in draw order at the icon's physical origin.
/// A zero-width final layer is retained, matching the native tessellator calls.
pub fn durability_quads(stack: ItemStack, x: f32, y: f32, scale: u32) -> Vec<DurabilityQuad> {
    let damage = stack.damage();
    let max = beta_core::items::ItemKind::from_native_id(stack.id())
        .unwrap()
        .max_damage();
    if damage == 0 || max == 0 || item_icon_uv(stack.id(), damage).is_err() {
        return Vec::new();
    }
    let damage = f64::from(damage);
    let max = f64::from(max);
    let width = (13.0 - damage * 13.0 / max).round() as u32;
    let green = (255.0 - damage * 255.0 / max).round() as u8;
    let red = 255 - green;
    let s = scale.max(1) as f32;
    let rect = |width: u32, height: u32| Rect {
        x: x + 2.0 * s,
        y: y + 13.0 * s,
        width: width as f32 * s,
        height: height as f32 * s,
    };
    vec![
        DurabilityQuad {
            rect: rect(13, 2),
            rgb: [0, 0, 0],
        },
        DurabilityQuad {
            rect: rect(12, 1),
            rgb: [red / 4, 63, 0],
        },
        DurabilityQuad {
            rect: rect(width, 1),
            rgb: [red, green, 0],
        },
    ]
}

/// Build ordered colored vertices for the visible inventory or hotbar overlays.
pub fn durability_vertices(
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
    hotbar: bool,
) -> Vec<[f32; 5]> {
    let s = scale.max(1) as f32;
    let layout = super::hud::layout_with_selection(width, height, scale, 0);
    let slots = native_layout(width, height, scale);
    let mut result = Vec::new();
    for slot in 0..if hotbar { 9 } else { MAIN_SLOT_COUNT } {
        if let Ok(Some(stack)) = inventory.stack_at(slot) {
            let (x, y) = if hotbar {
                (
                    layout.hotbar.x + (3 + slot * 20) as f32 * s,
                    layout.hotbar.y + 3.0 * s,
                )
            } else {
                (slots.slots[slot].x, slots.slots[slot].y)
            };
            append_durability_vertices(&mut result, stack, x, y, scale, (width, height));
        }
    }
    result
}

pub fn append_durability_vertices(
    result: &mut Vec<[f32; 5]>,
    stack: ItemStack,
    x: f32,
    y: f32,
    scale: u32,
    viewport: (u32, u32),
) {
    for quad in durability_quads(stack, x, y, scale) {
        let color = quad.rgb.map(|v| f32::from(v) / 255.0);
        for vertex in quad_vertices(
            quad.rect,
            Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            viewport,
        ) {
            result.push([vertex[0], vertex[1], color[0], color[1], color[2]]);
        }
    }
}

pub struct CountVertices {
    pub shadow: Vec<[f32; 4]>,
    pub foreground: Vec<[f32; 4]>,
}

// Native sj indexes the font mapping with an additional 32-cell offset.
const DIGIT_WIDTHS: [u32; 10] = [6; 10];

fn count_width(count: u8) -> u32 {
    count
        .to_string()
        .bytes()
        .map(|digit| DIGIT_WIDTHS[(digit - b'0') as usize])
        .sum()
}

fn count_quads(count: u8, x: f32, y: f32, scale: f32, viewport: (u32, u32)) -> CountVertices {
    let text = count.to_string();
    let width = count_width(count) as f32;
    let start_x = x + (17.0 - width) * scale;
    let mut shadow = Vec::new();
    let mut foreground = Vec::new();
    let mut cursor = start_x;
    for byte in text.bytes() {
        let digit = (byte - b'0') as f32;
        // `quad_vertices` normalizes against the 256-unit HUD convention;
        // double the native 128x128 font pixel coordinates here.
        let uv = Rect {
            x: digit * 16.0,
            y: 48.0,
            width: 16.0,
            height: 16.0,
        };
        let rect = Rect {
            x: cursor,
            y: y + 9.0 * scale,
            width: 8.0 * scale,
            height: 8.0 * scale,
        };
        shadow.extend(quad_vertices(
            Rect {
                x: rect.x + scale,
                y: rect.y + scale,
                ..rect
            },
            uv,
            viewport,
        ));
        foreground.extend(quad_vertices(rect, uv, viewport));
        cursor += DIGIT_WIDTHS[(byte - b'0') as usize] as f32 * scale;
    }
    CountVertices { shadow, foreground }
}

pub fn count_vertices(
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
    hotbar: bool,
) -> CountVertices {
    let s = scale.max(1) as f32;
    let mut result = CountVertices {
        shadow: Vec::new(),
        foreground: Vec::new(),
    };
    let layout = super::hud::layout_with_selection(width, height, scale, 0);
    let slots = if hotbar { 9 } else { MAIN_SLOT_COUNT };
    for slot in 0..slots {
        let Ok(Some(stack)) = inventory.stack_at(slot) else {
            continue;
        };
        if stack.count() <= 1 || item_icon_uv(stack.id(), stack.damage()).is_err() {
            continue;
        }
        let (x, y) = if hotbar {
            (
                layout.hotbar.x + (3 + slot * 20) as f32 * s,
                layout.hotbar.y + 3.0 * s,
            )
        } else {
            let slot_rect = native_layout(width, height, scale).slots[slot];
            (slot_rect.x, slot_rect.y)
        };
        let glyphs = count_quads(stack.count(), x, y, s, (width, height));
        result.shadow.extend(glyphs.shadow);
        result.foreground.extend(glyphs.foreground);
    }
    result
}

/// Native centered inventory panel and 36 main slot positions, scaled in
/// integer GUI pixels and emitted in physical viewport pixels.
pub fn native_layout(width: u32, height: u32, scale: u32) -> InventoryLayout {
    let scale = scale.max(1);
    let logical_width = width.div_ceil(scale);
    let logical_height = height.div_ceil(scale);
    let origin_x = (logical_width as i32 / 2 - 88) as f32 * scale as f32;
    let origin_y = (logical_height as i32 / 2 - 83) as f32 * scale as f32;
    let panel = Rect {
        x: origin_x,
        y: origin_y,
        width: PANEL_WIDTH * scale as f32,
        height: PANEL_HEIGHT * scale as f32,
    };
    let slots = std::array::from_fn(|slot| {
        let column = slot % 9;
        let relative_y = if slot < 9 {
            142.0
        } else {
            84.0 + ((slot - 9) / 9 * 18) as f32
        };
        Rect {
            x: origin_x + (8 + column * 18) as f32 * scale as f32,
            y: origin_y + relative_y * scale as f32,
            width: 16.0 * scale as f32,
            height: 16.0 * scale as f32,
        }
    });
    InventoryLayout { panel, slots }
}

/// Native armor icon rectangles in visual order: helmet, chestplate, legs, boots.
pub fn armor_layout(width: u32, height: u32, scale: u32) -> [Rect; 4] {
    let panel = native_layout(width, height, scale).panel;
    let s = scale.max(1) as f32;
    std::array::from_fn(|row| Rect {
        x: panel.x + 8.0 * s,
        y: panel.y + (8 + row * 18) as f32 * s,
        width: 16.0 * s,
        height: 16.0 * s,
    })
}

/// Convert a supported worn armor value to the equivalent UI stack.
pub fn armor_piece_stack(piece: beta_core::armor_equipment::ArmorPiece) -> Option<ItemStack> {
    ItemStack::new(piece.id, 1, piece.damage).ok()
}

/// Convert a single supported armor stack to its in-memory worn value.
pub fn armor_stack_piece(stack: ItemStack) -> Option<beta_core::armor_equipment::ArmorPiece> {
    (stack.count() == 1)
        .then(|| beta_core::armor_equipment::ArmorPiece::new(stack.id(), stack.damage()))
        .flatten()
}

/// Native 2×2 player crafting grid and output slot, in physical viewport pixels.
pub fn crafting_layout(width: u32, height: u32, scale: u32) -> CraftingLayout {
    let panel = native_layout(width, height, scale).panel;
    let s = scale.max(1) as f32;
    let at = |x: f32, y: f32| Rect {
        x: panel.x + x * s,
        y: panel.y + y * s,
        width: 16.0 * s,
        height: 16.0 * s,
    };
    CraftingLayout {
        slots: [
            at(88.0, 26.0),
            at(106.0, 26.0),
            at(88.0, 44.0),
            at(106.0, 44.0),
        ],
        result: at(144.0, 36.0),
    }
}

pub type CraftingVertices = (Vec<[f32; 7]>, Vec<[f32; 4]>, Vec<[f32; 4]>, CountVertices);

/// Render the four stored ingredients and current recipe result in slot order.
pub fn crafting_vertices(
    screen: &InventoryScreen,
    width: u32,
    height: u32,
    scale: u32,
) -> CraftingVertices {
    let layout = crafting_layout(width, height, scale);
    let (grid, output) = screen.crafting_stacks();
    let stacks = grid
        .into_iter()
        .chain([output])
        .enumerate()
        .filter_map(|(slot, stack)| {
            stack.map(|stack| {
                let rect = if slot < 4 {
                    layout.slots[slot]
                } else {
                    layout.result
                };
                (rect, stack)
            })
        });
    stack_vertices(stacks, width, height, scale)
}

/// Build icon and count vertices for stacks at arbitrary screen-space slots.
pub fn stack_vertices(
    stacks: impl IntoIterator<Item = (Rect, ItemStack)>,
    width: u32,
    height: u32,
    scale: u32,
) -> CraftingVertices {
    let mut cubes = Vec::new();
    let mut terrain = Vec::new();
    let mut items = Vec::new();
    let mut counts = CountVertices {
        shadow: Vec::new(),
        foreground: Vec::new(),
    };
    for (rect, stack) in stacks {
        match item_atlas(stack.id()) {
            Ok(ItemAtlas::Terrain) => {
                if let Some(vertices) = cube_vertices(stack, rect, scale, (width, height)) {
                    cubes.extend(vertices);
                } else if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                    terrain.extend(quad_vertices(rect, uv, (width, height)));
                }
            }
            Ok(ItemAtlas::Items) => {
                if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                    items.extend(quad_vertices(rect, uv, (width, height)));
                }
            }
            Err(_) => continue,
        }
        if stack.count() > 1 {
            let glyphs = count_quads(
                stack.count(),
                rect.x,
                rect.y,
                scale.max(1) as f32,
                (width, height),
            );
            counts.shadow.extend(glyphs.shadow);
            counts.foreground.extend(glyphs.foreground);
        }
    }
    (cubes, terrain, items, counts)
}

/// Return the audited 16x16 item-atlas tile for a supported stack identity.
pub fn item_icon_uv(id: u16, damage: u16) -> Result<Rect, &'static str> {
    let stack = ItemStack::new(id, 1, damage)
        .map_err(|_| "unsupported inventory item identity or damage")?;
    // Registry indices queried through iz.b() in the pinned Beta 1.7.3 client.
    // The array covers item IDs 256 through 359, at damage zero.
    const ITEM_TILES: [u8; 104] = [
        82, 98, 114, 5, 10, 21, 37, 7, 55, 23, 39, 66, 64, 80, 96, 112, 65, 81, 97, 113, 67, 83,
        99, 115, 53, 71, 72, 68, 84, 100, 116, 8, 24, 40, 128, 129, 130, 131, 132, 9, 25, 41, 0,
        16, 32, 48, 1, 17, 33, 49, 2, 18, 34, 50, 3, 19, 35, 51, 4, 20, 36, 52, 6, 87, 88, 26, 11,
        42, 43, 74, 75, 76, 135, 104, 44, 56, 14, 136, 103, 77, 22, 57, 27, 58, 59, 30, 151, 167,
        12, 54, 69, 70, 73, 89, 90, 78, 28, 13, 29, 45, 86, 92, 60, 93,
    ];
    let tile = match id {
        1 => 1,
        3 => 2,
        4 => 16,
        12 => 18,
        13 => 19,
        14 => 32,
        15 => 33,
        22 => 144,
        24 => 192,
        41 => 23,
        42 => 22,
        45 => 7,
        47 => 35,
        48 => 36,
        49 => 37,
        56 => 50,
        57 => 24,
        80 => 66,
        82 => 72,
        87 => 103,
        89 => 105,
        6 => [15, 63, 79, 15][usize::from(stack.damage())],
        18 => [52, 132, 52, 52][usize::from(stack.damage() & 3)],
        // Temporary flat sprites for planks, crafting table, and pressure plate.
        5 => 4,
        50 => 80,
        54 => 25,
        58 => 43,
        61 => 62,
        72 => 4,
        // Current block icons are flat; use the verified side texture until
        // the native three-dimensional item rendering path is available.
        17 | 35 => stack.variant_block_face_tiles().unwrap()[2] as u8,
        // Compass and clock textures depend on world state.
        345 | 347 => return Err("contextual inventory icon"),
        351 => (78 + (damage % 8) * 16 + damage / 8) as u8,
        256..=359 => ITEM_TILES[usize::from(id - 256)],
        _ => return Err("unsupported inventory item ID"),
    };
    let x = f32::from(tile % 16) * 16.0;
    let y = f32::from(tile / 16) * 16.0;
    Ok(Rect {
        x,
        y,
        width: 16.0,
        height: 16.0,
    })
}

pub fn item_atlas(id: u16) -> Result<ItemAtlas, &'static str> {
    match id {
        1
        | 3
        | 4
        | 5
        | 6
        | 12..=15
        | 17
        | 18
        | 22
        | 24
        | 35
        | 41
        | 42
        | 45
        | 47
        | 48..=50
        | 54
        | 56..=58
        | 61
        | 72
        | 80
        | 82
        | 87
        | 89 => Ok(ItemAtlas::Terrain),
        345 | 347 => Err("contextual inventory icon"),
        256..=359 => Ok(ItemAtlas::Items),
        _ => Err("unsupported inventory item ID"),
    }
}

/// The native GUI item renderer takes the full-cube branch for the supported
/// block IDs.  Its model vertices and rotations are captured by
/// `inventory_cube`; this produces its ordered screen-space triangles.  We
/// retain a separate stream because normal HUD sprites have no per-face light.
///
/// This is deliberately only used for full cube items. Tools, food and other
/// sprite items stay on their native items-atlas path.
fn cube_vertices(
    stack: ItemStack,
    slot: Rect,
    scale: u32,
    viewport: (u32, u32),
) -> Option<Vec<[f32; 7]>> {
    let tiles = match stack.id() {
        1 => [1; 6],
        3 => [2; 6],
        4 => [16; 6],
        5 => [4; 6],
        12 => [18; 6],
        13 => [19; 6],
        14 => [32; 6],
        15 => [33; 6],
        22 => [144; 6],
        24 => [208, 176, 192, 192, 192, 192],
        41 => [23; 6],
        42 => [22; 6],
        45 => [7; 6],
        47 => [4, 4, 35, 35, 35, 35],
        48 => [36; 6],
        49 => [37; 6],
        56 => [50; 6],
        57 => [24; 6],
        80 => [66; 6],
        82 => [72; 6],
        87 => [103; 6],
        89 => [105; 6],
        54 => [25, 25, 26, 27, 26, 26],
        58 => [4, 43, 60, 59, 60, 59],
        61 => [62, 62, 45, 44, 45, 45],
        17 | 35 => stack.variant_block_face_tiles()?,
        _ => return None,
    };
    let s = f64::from(scale.max(1));
    let origin = [f64::from(slot.x) / s, f64::from(slot.y) / s];
    let mut faces: Vec<_> = crate::inventory_cube::gui_quads(tiles, origin)?
        .into_iter()
        .enumerate()
        .collect();
    // The legacy pass had a depth buffer. The HUD pass intentionally does not,
    // so submit the far faces first. In eye space, more negative Z is farther.
    // `transform_position`'s Z is sufficient for this convex cube.
    faces.sort_by(|(_, a), (_, b)| {
        let az = a.iter().map(|v| v.position[2]).sum::<f64>();
        let bz = b.iter().map(|v| v.position[2]).sum::<f64>();
        az.total_cmp(&bz)
    });
    let shade = |face: usize| match face {
        1 => [1.0, 1.0, 1.0], // upper face
        3 | 5 => [0.8, 0.8, 0.8],
        _ => [0.6, 0.6, 0.6],
    };
    let width = viewport.0 as f32;
    let height = viewport.1 as f32;
    let mut result = Vec::with_capacity(36);
    for (face, quad) in faces {
        let color = shade(face);
        for corner in [0, 1, 2, 0, 2, 3] {
            let v = quad[corner];
            let x = (v.position[0] * s) as f32;
            let y = (v.position[1] * s) as f32;
            result.push([
                x / width * 2.0 - 1.0,
                1.0 - y / height * 2.0,
                v.uv[0] as f32,
                v.uv[1] as f32,
                color[0],
                color[1],
                color[2],
            ]);
        }
    }
    Some(result)
}

/// Build the background quad and icon quads for the current inventory. Empty
/// and unsupported slots never receive a fabricated replacement icon.
pub fn native_vertices(
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<InventoryVertices, &'static str> {
    let layout = native_layout(width, height, scale);
    let panel = quad_vertices(
        layout.panel,
        Rect {
            x: 0.0,
            y: 0.0,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
        },
        (width, height),
    );
    let mut terrain_cubes = Vec::with_capacity(MAIN_SLOT_COUNT * 36);
    let mut terrain_items = Vec::with_capacity(MAIN_SLOT_COUNT * 6);
    let mut items = Vec::with_capacity(MAIN_SLOT_COUNT * 6);
    for slot in 0..MAIN_SLOT_COUNT {
        if let Some(stack) = inventory
            .stack_at(slot)
            .map_err(|_| "invalid inventory slot")?
        {
            match item_atlas(stack.id()) {
                Ok(ItemAtlas::Terrain) => {
                    if let Some(cube) =
                        cube_vertices(stack, layout.slots[slot], scale, (width, height))
                    {
                        terrain_cubes.extend(cube);
                    } else if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                        terrain_items.extend(quad_vertices(
                            layout.slots[slot],
                            uv,
                            (width, height),
                        ));
                    }
                }
                Ok(ItemAtlas::Items) => {
                    if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                        items.extend(quad_vertices(layout.slots[slot], uv, (width, height)));
                    }
                }
                Err(_) => continue,
            }
        }
    }
    Ok(InventoryVertices {
        panel: panel.to_vec(),
        terrain_cubes,
        terrain_items,
        items,
    })
}

/// Build the first-person hotbar icon passes. The frame and selection are
/// emitted by `hud`; this function only emits validated saved stacks.
pub fn hotbar_vertices(
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let layout = super::hud::layout_with_selection(width, height, scale, 0);
    let mut terrain = Vec::with_capacity(9 * 6);
    let mut items = Vec::with_capacity(9 * 6);
    for slot in 0..9 {
        let Ok(Some(stack)) = inventory.stack_at(slot) else {
            continue;
        };
        let rect = Rect {
            x: layout.hotbar.x + (3 + slot * 20) as f32 * layout.scale as f32,
            y: layout.hotbar.y + 3.0 * layout.scale as f32,
            width: 16.0 * layout.scale as f32,
            height: 16.0 * layout.scale as f32,
        };
        match item_atlas(stack.id()) {
            Ok(ItemAtlas::Terrain)
                if cube_vertices(stack, rect, scale, (width, height)).is_some() => {}
            Ok(ItemAtlas::Terrain) => {
                if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                    terrain.extend(quad_vertices(rect, uv, (width, height)));
                }
            }
            Ok(ItemAtlas::Items) => {
                if let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) {
                    items.extend(quad_vertices(rect, uv, (width, height)));
                }
            }
            Err(_) => {}
        }
    }
    (terrain, items)
}

/// Full-cube hotbar icons, kept separate from flat terrain sprites so that the
/// caller can bind the per-face-lighting pipeline just for these vertices.
pub fn hotbar_cube_vertices(
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> Vec<[f32; 7]> {
    let layout = super::hud::layout_with_selection(width, height, scale, 0);
    let s = scale.max(1) as f32;
    let mut cubes = Vec::with_capacity(9 * 36);
    for slot in 0..9 {
        let Ok(Some(stack)) = inventory.stack_at(slot) else {
            continue;
        };
        let rect = Rect {
            x: layout.hotbar.x + (3 + slot * 20) as f32 * s,
            y: layout.hotbar.y + 3.0 * s,
            width: 16.0 * s,
            height: 16.0 * s,
        };
        if let Some(cube) = cube_vertices(stack, rect, scale, (width, height)) {
            cubes.extend(cube);
        }
    }
    cubes
}

pub fn cursor_vertices(
    cursor: Option<ItemStack>,
    width: u32,
    height: u32,
    scale: u32,
    mouse: (f32, f32),
    _inventory_origin: (f32, f32),
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, CountVertices) {
    let Some(stack) = cursor else {
        return (
            Vec::new(),
            Vec::new(),
            CountVertices {
                shadow: Vec::new(),
                foreground: Vec::new(),
            },
        );
    };
    let s = scale.max(1) as f32;
    let rect = Rect {
        x: mouse.0 - 8.0 * s,
        y: mouse.1 - 8.0 * s,
        width: 16.0 * s,
        height: 16.0 * s,
    };
    let Ok(uv) = item_icon_uv(stack.id(), stack.damage()) else {
        return (
            Vec::new(),
            Vec::new(),
            CountVertices {
                shadow: Vec::new(),
                foreground: Vec::new(),
            },
        );
    };
    let quad = quad_vertices(rect, uv, (width, height)).to_vec();
    let mut terrain = Vec::new();
    let mut items = Vec::new();
    match item_atlas(stack.id()) {
        Ok(ItemAtlas::Terrain) if cube_vertices(stack, rect, scale, (width, height)).is_some() => {}
        Ok(ItemAtlas::Terrain) => terrain.extend(quad),
        Ok(ItemAtlas::Items) => items.extend(quad),
        Err(_) => {}
    }
    let counts = if stack.count() > 1 {
        count_quads(stack.count(), rect.x, rect.y, s, (width, height))
    } else {
        CountVertices {
            shadow: Vec::new(),
            foreground: Vec::new(),
        }
    };
    (terrain, items, counts)
}

/// Full-cube projection for the item currently carried by the inventory cursor.
/// The matching count remains in `cursor_vertices`, so dragging a stack keeps
/// the normal native count overlay and hit-testing semantics.
pub fn cursor_cube_vertices(
    cursor: Option<ItemStack>,
    width: u32,
    height: u32,
    scale: u32,
    mouse: (f32, f32),
) -> Vec<[f32; 7]> {
    let Some(stack) = cursor else {
        return Vec::new();
    };
    let s = scale.max(1) as f32;
    cube_vertices(
        stack,
        Rect {
            x: mouse.0 - 8.0 * s,
            y: mouse.1 - 8.0 * s,
            width: 16.0 * s,
            height: 16.0 * s,
        },
        scale,
        (width, height),
    )
    .unwrap_or_default()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InventoryScreen {
    open: bool,
    cursor: Option<beta_core::items::ItemStack>,
    crafting: [Option<ItemStack>; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Unchanged,
    Opened,
    Closed,
    ReleasedCapture,
}

impl InventoryScreen {
    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) const fn cursor_stack(&self) -> Option<ItemStack> {
        self.cursor
    }

    pub fn crafting_stacks(&self) -> ([Option<ItemStack>; 4], Option<ItemStack>) {
        let stacks = self.crafting.map(|stack| {
            stack.map(|stack| beta_core::basic_crafting::Stack {
                id: stack.id(),
                count: stack.count(),
                damage: stack.damage(),
            })
        });
        // The full registry's every result ID is a constructible ItemStack;
        // the conversion is still fallible so an unsupported future result
        // cannot panic the screen.
        let output = beta_core::crafting::result_2x2(stacks)
            .and_then(|result| ItemStack::new(result.id, result.count, result.damage).ok());
        (self.crafting, output)
    }

    pub fn crafting_slot_at(
        &self,
        width: u32,
        height: u32,
        scale: u32,
        x: f32,
        y: f32,
    ) -> Option<CraftingHit> {
        if !self.open {
            return None;
        }
        let layout = crafting_layout(width, height, scale);
        let contains = |r: Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        layout
            .slots
            .iter()
            .position(|r| contains(*r))
            .map(CraftingHit::Grid)
            .or_else(|| contains(layout.result).then_some(CraftingHit::Result))
    }

    pub fn click_crafting(
        &mut self,
        _inventory: &mut Inventory,
        hit: CraftingHit,
        right: bool,
    ) -> bool {
        if !self.open {
            return false;
        }
        if hit == CraftingHit::Result {
            return self.take_crafting_result();
        }
        let CraftingHit::Grid(slot) = hit else {
            unreachable!()
        };
        if slot >= 4 {
            return false;
        }
        let target = self.crafting[slot];
        if right {
            if self.cursor.is_none() {
                let Some(mut held) = target else {
                    return false;
                };
                let amount = held.count().div_ceil(2);
                self.cursor = held.split(amount).ok();
                self.crafting[slot] = (held.count() > 0).then_some(held);
                return self.cursor.is_some();
            }
            let mut held = self.cursor.take().unwrap();
            match target {
                None => {
                    let placed = held.split(1).ok();
                    self.crafting[slot] = placed;
                }
                Some(target) if same_kind(target, held) && target.count() < target.max_stack() => {
                    let _ = held.split(1);
                    self.crafting[slot] =
                        ItemStack::new(target.id(), target.count() + 1, target.damage()).ok();
                }
                Some(_) => {}
            }
            if held.count() > 0 {
                self.cursor = Some(held);
            }
            return true;
        }
        let cursor = self.cursor.take();
        match (cursor, target) {
            (None, Some(stack)) => {
                self.crafting[slot] = None;
                self.cursor = Some(stack);
            }
            (Some(stack), None) => self.crafting[slot] = Some(stack),
            (Some(mut held), Some(target)) if same_kind(held, target) => {
                let moved = held
                    .max_stack()
                    .saturating_sub(target.count())
                    .min(held.count());
                if moved > 0 {
                    let _ = held.split(moved);
                    self.crafting[slot] =
                        ItemStack::new(target.id(), target.count() + moved, target.damage()).ok();
                }
                if held.count() > 0 {
                    self.cursor = Some(held);
                }
            }
            (Some(held), Some(target)) if held.count() <= target.max_stack() => {
                self.crafting[slot] = Some(held);
                self.cursor = Some(target);
            }
            (held, _) => self.cursor = held,
        }
        true
    }

    fn take_crafting_result(&mut self) -> bool {
        let Some(result) = self.crafting_stacks().1 else {
            return false;
        };
        // The compact core exposes recipes, not native mouse-button crafting
        // semantics. Always grant the full output to avoid losing ingredients.
        let amount = result.count();
        let held = match self.cursor {
            None => None,
            Some(stack)
                if same_kind(stack, result) && stack.count() + amount <= stack.max_stack() =>
            {
                Some(stack)
            }
            _ => return false,
        };
        let cursor = ItemStack::new(
            result.id(),
            held.map_or(amount, |s| s.count() + amount),
            result.damage(),
        )
        .ok();
        let Some(cursor) = cursor else {
            return false;
        };
        self.cursor = Some(cursor);
        for ingredient in &mut self.crafting {
            if let Some(stack) = ingredient.as_mut() {
                let _ = stack.split(1);
                if stack.count() == 0 {
                    *ingredient = None;
                }
            }
        }
        true
    }

    pub fn slot_at(&self, width: u32, height: u32, scale: u32, x: f32, y: f32) -> Option<usize> {
        if !self.open {
            return None;
        }
        native_layout(width, height, scale)
            .slots
            .iter()
            .position(|slot| {
                x >= slot.x - scale.max(1) as f32
                    && x < slot.x + slot.width + scale.max(1) as f32
                    && y >= slot.y - scale.max(1) as f32
                    && y < slot.y + slot.height + scale.max(1) as f32
            })
    }

    /// Return the visible armor slot under the pointer (helmet first).
    pub fn armor_slot_at(
        &self,
        width: u32,
        height: u32,
        scale: u32,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        if !self.open {
            return None;
        }
        armor_layout(width, height, scale).iter().position(|rect| {
            x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
        })
    }

    /// Edit the current damage model's armor slots (NBT order boots first).
    /// Both mouse buttons have the same armor-slot behavior in native Beta.
    /// This only updates in-memory state; saving armor NBT remains separate.
    pub fn click_armor(
        &mut self,
        slots: &mut [Option<beta_core::armor_equipment::ArmorPiece>; 4],
        display_slot: usize,
    ) -> bool {
        if !self.open || display_slot >= 4 {
            return false;
        }
        let slot = 3 - display_slot;
        let held = self.cursor;
        let worn = slots[slot];
        match held {
            None => {
                let Some(piece) = worn else { return false };
                let Some(stack) = armor_piece_stack(piece) else {
                    return false;
                };
                slots[slot] = None;
                self.cursor = Some(stack);
            }
            Some(stack) => {
                if !(298..=317).contains(&stack.id())
                    || usize::from((stack.id() - 298) % 4) != display_slot
                    || stack.count() != 1
                {
                    return false;
                }
                let Some(piece) = armor_stack_piece(stack) else {
                    return false;
                };
                let replacement = match worn {
                    Some(old) => {
                        let Some(stack) = armor_piece_stack(old) else {
                            return false;
                        };
                        Some(stack)
                    }
                    None => None,
                };
                slots[slot] = Some(piece);
                self.cursor = replacement;
            }
        }
        true
    }

    pub fn click(&mut self, inventory: &mut Inventory, slot: usize, right: bool) -> bool {
        if !self.open {
            return false;
        }
        click_inventory_slot(&mut self.cursor, inventory, slot, right)
    }

    pub fn return_cursor(&mut self, inventory: &mut Inventory) -> bool {
        for slot in 0..self.crafting.len() {
            if let Some(stack) = self.crafting[slot] {
                let mut incoming = Some(stack);
                if !matches!(inventory.insert(&mut incoming), Ok(true)) {
                    self.crafting[slot] = incoming;
                    self.open = true;
                    return false;
                }
                self.crafting[slot] = None;
            }
        }
        if let Some(cursor) = self.cursor.take() {
            let mut incoming = Some(cursor);
            if !matches!(inventory.insert(&mut incoming), Ok(true)) {
                self.cursor = incoming;
                self.open = true;
                return false;
            }
        }
        true
    }

    /// Apply a physical E/Escape key event. Only focused, non-repeated key
    /// presses change the panel state. E opens; Escape closes and otherwise
    /// retains its existing capture release behavior.
    pub fn key_event(
        &mut self,
        is_e: bool,
        is_escape: bool,
        pressed: bool,
        repeat: bool,
        focused: bool,
    ) -> Transition {
        if !focused || !pressed || repeat {
            return Transition::Unchanged;
        }
        if self.open && is_escape {
            self.open = false;
            return Transition::Closed;
        }
        if !self.open && is_e {
            self.open = true;
            return Transition::Opened;
        }
        if !self.open && is_escape {
            return Transition::ReleasedCapture;
        }
        Transition::Unchanged
    }

    pub fn focus_lost(&mut self, inventory: &mut Inventory) -> bool {
        let was_open = std::mem::replace(&mut self.open, false);
        self.return_cursor(inventory);
        was_open
    }
}

/// Native cursor pickup/place semantics for one player-inventory slot.
///
/// Shared by inventory-like screens (the player inventory and the furnace
/// container) so their click behavior cannot drift apart. Returns false only
/// when the slot is out of range or the inventory rejects it; an empty-to-empty
/// click is a handled no-op like the native container.
pub fn click_inventory_slot(
    cursor: &mut Option<ItemStack>,
    inventory: &mut Inventory,
    slot: usize,
    right: bool,
) -> bool {
    if slot >= MAIN_SLOT_COUNT {
        return false;
    }
    let Ok(target) = inventory.stack_at(slot) else {
        return false;
    };
    if right {
        if cursor.is_none() {
            let Some(stack) = target else {
                return false;
            };
            let amount = stack.count().div_ceil(2);
            *cursor = inventory.split_slot(slot, amount).ok();
            return cursor.is_some();
        }
        let mut held = cursor.take().unwrap();
        match target {
            None => {
                let placed = held.split(1).ok();
                let _ = inventory.set_slot(slot, placed);
            }
            Some(target)
                if target.id() == held.id()
                    && target.damage() == held.damage()
                    && target.count() < target.max_stack() =>
            {
                let _ = held.split(1);
                let _ = inventory.set_slot(
                    slot,
                    beta_core::items::ItemStack::new(
                        target.id(),
                        target.count() + 1,
                        target.damage(),
                    )
                    .ok(),
                );
            }
            Some(target) if target.id() != held.id() || target.damage() != held.damage() => {
                let _ = inventory.set_slot(slot, Some(held));
                *cursor = Some(target);
                return true;
            }
            Some(_) => {}
        }
        if held.count() > 0 {
            *cursor = Some(held);
        }
        return true;
    }
    let held = cursor.take();
    match (held, target) {
        (None, Some(_)) => *cursor = inventory.set_slot(slot, None).ok().flatten(),
        (Some(stack), None) => {
            let _ = inventory.set_slot(slot, Some(stack));
        }
        (Some(mut held), Some(target))
            if held.id() == target.id() && held.damage() == target.damage() =>
        {
            let free = target.max_stack().saturating_sub(target.count());
            let moved = free.min(held.count());
            if moved > 0 {
                let _ = held.split(moved);
                let _ = inventory.set_slot(
                    slot,
                    beta_core::items::ItemStack::new(
                        target.id(),
                        target.count() + moved,
                        target.damage(),
                    )
                    .ok(),
                );
            }
            if held.count() > 0 {
                *cursor = Some(held);
            }
        }
        (Some(held), Some(target)) if held.count() <= target.max_stack() => {
            let _ = inventory.set_slot(slot, Some(held));
            *cursor = Some(target);
        }
        (held, _) => *cursor = held,
    }
    true
}

fn same_kind(a: ItemStack, b: ItemStack) -> bool {
    a.id() == b.id() && a.damage() == b.damage()
}

#[cfg(test)]
mod tests {
    use super::{
        CraftingHit, ItemAtlas, MAIN_SLOT_COUNT, Rect, count_vertices, cursor_cube_vertices,
        cursor_vertices, hotbar_cube_vertices, hotbar_vertices, item_atlas, item_icon_uv,
        native_layout, native_vertices,
    };
    use super::{InventoryScreen, Transition};
    use beta_core::items::{Inventory, ItemStack};

    #[test]
    fn e_opens_and_escape_closes_only_on_focused_nonrepeat_press() {
        let mut screen = InventoryScreen::default();
        for event in [
            (true, false, true, true, true),
            (true, false, false, false, true),
            (true, false, true, false, false),
        ] {
            assert_eq!(
                screen.key_event(event.0, event.1, event.2, event.3, event.4),
                Transition::Unchanged
            );
            assert!(!screen.is_open());
        }
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.key_event(false, true, true, true, true),
            Transition::Unchanged
        );
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Unchanged
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.key_event(false, true, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
    }

    #[test]
    fn escape_when_closed_requests_existing_mouse_capture_release() {
        let mut screen = InventoryScreen::default();
        assert_eq!(
            screen.key_event(false, true, true, false, true),
            Transition::ReleasedCapture
        );
    }

    #[test]
    fn focus_loss_closes_open_panel_and_is_idempotent() {
        let mut screen = InventoryScreen::default();
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        assert!(screen.focus_lost(&mut Inventory::new()));
        assert!(!screen.is_open());
        assert!(!screen.focus_lost(&mut Inventory::new()));
    }

    #[test]
    fn gameplay_input_is_blocked_only_while_the_screen_is_open() {
        let mut screen = InventoryScreen::default();
        assert!(!screen.is_open());
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.key_event(false, true, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
    }

    #[test]
    fn inventory_panel_and_slots_scale_from_native_gui_coordinates() {
        for (width, height, scale) in [(1280, 720, 3), (1920, 1080, 4), (640, 480, 2)] {
            let layout = native_layout(width, height, scale);
            assert_eq!(layout.panel.width, 176.0 * scale as f32);
            assert_eq!(layout.panel.height, 166.0 * scale as f32);
            assert_eq!(
                layout.panel.x + layout.panel.width / 2.0,
                (width.div_ceil(scale) / 2) as f32 * scale as f32
            );
            assert_eq!(
                layout.panel.y + layout.panel.height / 2.0,
                (height.div_ceil(scale) / 2) as f32 * scale as f32
            );
            assert_eq!(layout.slots[0].x, layout.panel.x + 8.0 * scale as f32);
            assert_eq!(layout.slots[0].y, layout.panel.y + 142.0 * scale as f32);
            assert_eq!(
                layout.slots[8].x,
                layout.slots[0].x + 8.0 * 18.0 * scale as f32
            );
            assert_eq!(layout.slots[9].x, layout.slots[0].x);
            assert_eq!(layout.slots[9].y, layout.panel.y + 84.0 * scale as f32);
            assert_eq!(layout.slots[35].x, layout.slots[8].x);
            assert_eq!(layout.slots[35].y, layout.panel.y + 120.0 * scale as f32);
            assert_eq!(layout.slots[0].width, 16.0 * scale as f32);
            for column in 0..9 {
                assert_eq!(
                    layout.slots[column].x,
                    layout.panel.x + (8 + column * 18) as f32 * scale as f32
                );
                assert_eq!(
                    layout.slots[column].y,
                    layout.panel.y + 142.0 * scale as f32
                );
                for row in 0..3 {
                    let slot = 9 + row * 9 + column;
                    assert_eq!(
                        layout.slots[slot].x,
                        layout.panel.x + (8 + column * 18) as f32 * scale as f32
                    );
                    assert_eq!(
                        layout.slots[slot].y,
                        layout.panel.y + (84 + row * 18) as f32 * scale as f32
                    );
                }
            }
        }
    }

    #[test]
    fn item_tiles_are_bounded_and_unsupported_identity_or_damage_fails() {
        for (id, expected) in [
            (1, (16.0, 0.0)),
            (3, (32.0, 0.0)),
            (332, (224.0, 0.0)),
            (267, (32.0, 64.0)),
            (13, (48.0, 16.0)),
            (54, (144.0, 16.0)),
            (61, (224.0, 48.0)),
        ] {
            let uv = item_icon_uv(id, 0).unwrap();
            assert_eq!((uv.x, uv.y), expected);
            assert!(uv.x >= 0.0 && uv.y >= 0.0);
            assert!(uv.x + uv.width <= 256.0 && uv.y + uv.height <= 256.0);
        }
        assert!(item_icon_uv(999, 0).is_err());
        assert!(item_icon_uv(1, 1).is_err());
        assert_eq!(item_atlas(13).unwrap(), ItemAtlas::Terrain);
        for id in [17, 35] {
            for metadata in 0..=15 {
                let tile = ItemStack::new(id, 1, metadata)
                    .unwrap()
                    .variant_block_face_tiles()
                    .unwrap()[2];
                let uv = item_icon_uv(id, metadata).unwrap();
                assert_eq!(
                    (uv.x, uv.y),
                    ((tile % 16) as f32 * 16.0, (tile / 16) as f32 * 16.0)
                );
                assert_eq!(item_atlas(id).unwrap(), ItemAtlas::Terrain);
            }
        }
    }

    #[test]
    fn sapling_and_leaves_icons_match_pinned_native_face_and_item_tiles() {
        let mut rows = 0;
        for row in include_str!("../../../tests/fixtures/leaf_inventory_icons/native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            let (id, metadata, item_tile): (u16, u16, u16) = (
                f[0].parse().unwrap(),
                f[1].parse().unwrap(),
                f[2].parse().unwrap(),
            );
            let uv = item_icon_uv(id, metadata).unwrap();
            let icon_tile = ((uv.y / 16.0) as u16) * 16 + (uv.x / 16.0) as u16;
            assert_eq!(icon_tile, item_tile, "{row}");
            assert!(
                f[3..]
                    .iter()
                    .all(|face| face.parse::<u16>().unwrap() == item_tile)
            );
            assert_eq!(item_atlas(id).unwrap(), ItemAtlas::Terrain);
            rows += 1;
        }
        assert_eq!(rows, 8);
        for metadata in 0..=15 {
            let uv = item_icon_uv(18, metadata).unwrap();
            let expected = [52, 132, 52, 52][usize::from(metadata & 3)];
            assert_eq!(
                (uv.x, uv.y),
                ((expected % 16) as f32 * 16.0, (expected / 16) as f32 * 16.0)
            );
        }
        assert!(item_icon_uv(6, 4).is_err());
    }

    #[test]
    fn durability_quads_match_native_tessellator_capture() {
        for row in include_str!("../../../tests/fixtures/inventory_durability/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<&str> = row.split('\t').collect();
            let id = fields[0].parse().unwrap();
            let damage = fields[1].parse().unwrap();
            let quads =
                super::durability_quads(ItemStack::new(id, 1, damage).unwrap(), 10.0, 20.0, 1);
            assert_eq!(quads.len(), fields.len() - 2);
            for (quad, expected) in quads.iter().zip(&fields[2..]) {
                let parts: Vec<&str> = expected.split(',').collect();
                let coords: Vec<f32> = parts[..4].iter().map(|p| p.parse().unwrap()).collect();
                let color = u32::from_str_radix(parts[4], 16).unwrap();
                assert_eq!(
                    [quad.rect.x, quad.rect.y, quad.rect.width, quad.rect.height],
                    coords.as_slice()
                );
                assert_eq!(
                    quad.rgb,
                    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
                );
            }
        }
        let scaled = super::durability_quads(ItemStack::new(267, 1, 1).unwrap(), 10.0, 20.0, 3);
        assert_eq!(
            (
                scaled[0].rect.x,
                scaled[0].rect.y,
                scaled[0].rect.width,
                scaled[0].rect.height
            ),
            (16.0, 59.0, 39.0, 6.0)
        );
    }

    #[test]
    fn durable_item_icons_match_native_damage_range() {
        for row in include_str!("../../../tests/fixtures/inventory_damage/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<&str> = row.split('\t').collect();
            let id: u16 = fields[0].parse().unwrap();
            let max: u16 = fields[1].parse().unwrap();
            if max == 0 {
                continue;
            }
            assert_eq!(fields[3], "true");
            let base = item_icon_uv(id, 0).unwrap();
            for damage in 0..=max {
                assert_eq!(
                    item_icon_uv(id, damage).unwrap(),
                    base,
                    "ID {id} damage {damage}"
                );
            }
            assert!(item_icon_uv(id, max + 1).is_err());
        }
    }

    #[test]
    fn dye_icons_match_native_metadata() {
        for row in include_str!("../../../tests/fixtures/dye_inventory/native.tsv").lines() {
            let fields: Vec<_> = row.split('\t').collect();
            if fields[0] != "icon" {
                continue;
            }
            let data: u16 = fields[1].parse().unwrap();
            let tile: u16 = fields[3].parse().unwrap();
            let uv = item_icon_uv(351, data).unwrap();
            assert_eq!(
                (uv.x, uv.y),
                ((tile % 16) as f32 * 16.0, (tile / 16) as f32 * 16.0)
            );
        }
        assert!(item_icon_uv(351, 16).is_err());
    }

    #[test]
    fn item_tiles_match_native_registry_fixture() {
        let rows = include_str!("../../../tests/fixtures/inventory_registry/native.tsv");
        for row in rows.lines().skip(1) {
            let values: Vec<u16> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            let id = values[0];
            if [345, 347].contains(&id) {
                assert!(item_icon_uv(id, 0).is_err());
                continue;
            }
            let tile = values[1];
            let uv = item_icon_uv(id, 0).unwrap();
            assert_eq!(
                (uv.x, uv.y),
                (f32::from(tile % 16) * 16.0, f32::from(tile / 16) * 16.0),
                "ID {id}"
            );
        }
    }

    #[test]
    fn additional_native_items_render_in_inventory_hotbar_and_cursor() {
        let mut inventory = Inventory::new();
        for (slot, id) in [(0, 256), (1, 344), (2, 357), (3, 359)] {
            inventory
                .set_slot(slot, Some(ItemStack::new(id, 1, 0).unwrap()))
                .unwrap();
        }
        let vertices = native_vertices(&inventory, 320, 240, 1).unwrap();
        let (_, hotbar) = hotbar_vertices(&inventory, 320, 240, 1);
        for (quad, tile) in [82, 12, 92, 93].into_iter().enumerate() {
            let expected = [(tile % 16) as f32 / 16.0, (tile / 16) as f32 / 16.0];
            assert_eq!(&vertices.items[quad * 6][2..], &expected);
            assert_eq!(&hotbar[quad * 6][2..], &expected);
        }
        let (_, cursor, _) = cursor_vertices(
            Some(ItemStack::new(359, 1, 0).unwrap()),
            320,
            240,
            1,
            (10.0, 10.0),
            (0.0, 0.0),
        );
        assert_eq!(&cursor[0][2..], &[13.0 / 16.0, 5.0 / 16.0]);
    }

    #[test]
    fn carried_stack_and_count_follow_screen_mouse_with_centered_panel() {
        let mouse = (600.0, 350.0);
        let (terrain, _, counts) = cursor_vertices(
            Some(ItemStack::new(1, 64, 0).unwrap()),
            1280,
            720,
            3,
            mouse,
            (376.0, 111.0),
        );
        let cubes =
            cursor_cube_vertices(Some(ItemStack::new(1, 64, 0).unwrap()), 1280, 720, 3, mouse);
        let screen_x = |v: [f32; 4]| (v[0] + 1.0) * 1280.0 / 2.0;
        let screen_y = |v: [f32; 4]| (1.0 - v[1]) * 720.0 / 2.0;
        assert!(terrain.is_empty());
        assert_eq!(cubes.len(), 36);
        let cube_x: Vec<_> = cubes.iter().map(|v| (v[0] + 1.0) * 1280.0 / 2.0).collect();
        let cube_y: Vec<_> = cubes.iter().map(|v| (1.0 - v[1]) * 720.0 / 2.0).collect();
        assert!(cube_x.iter().copied().fold(f32::INFINITY, f32::min) >= mouse.0 - 24.1);
        assert!(cube_x.iter().copied().fold(f32::NEG_INFINITY, f32::max) <= mouse.0 + 24.1);
        assert!(cube_y.iter().copied().fold(f32::INFINITY, f32::min) >= mouse.1 - 24.1);
        assert!(cube_y.iter().copied().fold(f32::NEG_INFINITY, f32::max) <= mouse.1 + 24.1);
        assert!((screen_x(counts.foreground[0]) - (mouse.0 - 9.0)).abs() < 0.01);
        assert!((screen_y(counts.foreground[0]) - (mouse.1 + 3.0)).abs() < 0.01);
    }

    #[test]
    fn empty_inventory_draws_only_panel_and_supported_stack_draws_one_icon() {
        let mut inventory = Inventory::new();
        let vertices = native_vertices(&inventory, 1280, 720, 3).unwrap();
        assert_eq!(vertices.panel.len(), 6);
        assert!(vertices.items.is_empty());
        assert_eq!(&vertices.panel[0][2..], &[0.0, 0.0]);
        assert_eq!(&vertices.panel[2][2..], &[176.0 / 256.0, 166.0 / 256.0]);
        assert!(vertices.panel.iter().all(|vertex| {
            (0.0..=1.0).contains(&vertex[2]) && (0.0..=1.0).contains(&vertex[3])
        }));

        inventory
            .set_slot(17, Some(ItemStack::new(332, 4, 0).unwrap()))
            .unwrap();
        let vertices = native_vertices(&inventory, 1280, 720, 3).unwrap();
        assert_eq!(vertices.panel.len(), 6);
        assert_eq!(vertices.items.len(), 6);
        assert_eq!(vertices.items[0][2], 224.0 / 256.0);
        assert_eq!(vertices.items[0][3], 0.0);
        assert!(vertices.items.iter().all(|vertex| {
            (0.0..=1.0).contains(&vertex[2]) && (0.0..=1.0).contains(&vertex[3])
        }));
    }

    #[test]
    fn block_stacks_use_cube_geometry_while_items_keep_native_sprite_tiles() {
        let mut inventory = Inventory::new();
        for (slot, id, uv) in [
            (0, 1, (16.0, 0.0)),
            (9, 3, (32.0, 0.0)),
            (20, 332, (224.0, 0.0)),
            (35, 267, (32.0, 64.0)),
            (1, 54, (144.0, 16.0)),
            (2, 61, (224.0, 48.0)),
        ] {
            inventory
                .set_slot(slot, Some(ItemStack::new(id, 1, 0).unwrap()))
                .unwrap();
            assert_eq!(
                item_icon_uv(id, 0).unwrap(),
                Rect {
                    x: uv.0,
                    y: uv.1,
                    width: 16.0,
                    height: 16.0,
                }
            );
        }
        let vertices = native_vertices(&inventory, 1280, 720, 3).unwrap();
        assert!(vertices.terrain_items.is_empty());
        assert_eq!(vertices.terrain_cubes.len(), 4 * 36);
        assert_eq!(vertices.items.len(), 2 * 6);
        for (batch, expected) in [(&vertices.items, [(224.0, 0.0), (32.0, 64.0)])] {
            for (quad, expected) in expected.into_iter().enumerate() {
                assert_eq!(batch[quad * 6][2], expected.0 / 256.0);
                assert_eq!(batch[quad * 6][3], expected.1 / 256.0);
            }
        }
        assert!(vertices.terrain_cubes.iter().all(|vertex| {
            (-1.0..=1.0).contains(&vertex[0])
                && (-1.0..=1.0).contains(&vertex[1])
                && (0.0..=1.0).contains(&vertex[2])
                && (0.0..=1.0).contains(&vertex[3])
                && (0.6..=1.0).contains(&vertex[4])
                && (0.6..=1.0).contains(&vertex[5])
                && (0.6..=1.0).contains(&vertex[6])
        }));
        assert!(item_icon_uv(1, 1).is_err());
        assert!(native_vertices(&inventory, 1280, 720, 3).is_ok());
    }

    #[test]
    fn chest_and_furnace_inventory_icons_match_native_cube_capture() {
        let fixture = include_str!("../../../tests/fixtures/inventory_cube/chest_furnace.tsv");
        for (id, expected) in [
            (54, [25, 25, 26, 27, 26, 26]),
            (61, [62, 62, 45, 44, 45, 45]),
        ] {
            assert!(
                fixture
                    .lines()
                    .any(|line| line.starts_with(&format!("case\t{id}\t0\t")))
            );
            assert_eq!(item_atlas(id).unwrap(), ItemAtlas::Terrain);
            assert_eq!(
                item_icon_uv(id, 0).unwrap().x,
                f32::from(expected[0] % 16) * 16.0
            );
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(id, 1, 0).unwrap()))
                .unwrap();
            let vertices = native_vertices(&inventory, 320, 240, 1).unwrap();
            assert_eq!(vertices.terrain_cubes.len(), 36);
            assert!(vertices.terrain_items.is_empty());
            let generated: Vec<_> = vertices
                .terrain_cubes
                .chunks_exact(6)
                .map(|quad| {
                    let u = quad
                        .iter()
                        .map(|v| v[2] * 256.0)
                        .fold(f32::INFINITY, f32::min);
                    let v = quad
                        .iter()
                        .map(|v| v[3] * 256.0)
                        .fold(f32::INFINITY, f32::min);
                    (u / 16.0).floor() as u16 + 16 * (v / 16.0).floor() as u16
                })
                .collect();
            let mut actual = generated;
            let mut native = expected.to_vec();
            actual.sort_unstable();
            native.sort_unstable();
            assert_eq!(actual, native, "block ID {id}");
        }
    }

    #[test]
    fn gravel_inventory_icon_uses_native_cube_tile() {
        let fixture = include_str!("../../../tests/fixtures/inventory_cube/gravel.tsv");
        assert!(fixture.lines().any(|line| line == "case\t13\t0\t10\t20"));
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(13, 1, 0).unwrap()))
            .unwrap();
        let vertices = native_vertices(&inventory, 320, 240, 1).unwrap();
        assert_eq!(vertices.terrain_cubes.len(), 36);
        assert!(vertices.terrain_items.is_empty());
        assert!(vertices.items.is_empty());
        assert!(vertices.terrain_cubes.iter().all(|vertex| {
            (3.0 / 16.0..4.0 / 16.0).contains(&vertex[2])
                && (1.0 / 16.0..2.0 / 16.0).contains(&vertex[3])
        }));
    }

    #[test]
    fn sand_and_ore_inventory_cubes_use_native_registry_tiles() {
        for line in include_str!("../../../tests/fixtures/ore_item/native.tsv")
            .lines()
            .skip(1)
        {
            let values: Vec<u16> = line
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            let (id, tile) = (values[0], values[3]);
            assert_eq!(values[1], 64, "{line}");
            assert_eq!(values[2], 0, "{line}");
            assert!(values[3..].iter().all(|&face| face == tile), "{line}");
            let stack = ItemStack::new(id, 64, 0).unwrap();
            assert_eq!(item_atlas(id).unwrap(), ItemAtlas::Terrain);
            let uv = item_icon_uv(id, 0).unwrap();
            assert_eq!(
                (uv.x, uv.y),
                ((tile % 16) as f32 * 16.0, (tile / 16) as f32 * 16.0)
            );
            let mut inventory = Inventory::new();
            inventory.set_slot(0, Some(stack)).unwrap();
            let vertices = native_vertices(&inventory, 320, 240, 1).unwrap();
            assert_eq!(vertices.terrain_cubes.len(), 36, "{line}");
            assert!(vertices.terrain_items.is_empty(), "{line}");
            assert!(
                vertices.terrain_cubes.iter().all(|v| {
                    (f32::from(tile % 16) / 16.0..f32::from(tile % 16 + 1) / 16.0).contains(&v[2])
                        && (f32::from(tile / 16) / 16.0..f32::from(tile / 16 + 1) / 16.0)
                            .contains(&v[3])
                }),
                "{line}"
            );
        }
    }

    #[test]
    fn block_cube_top_face_projects_above_its_bottom_face() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(1, 1, 0).unwrap()))
            .unwrap();
        let vertices = native_vertices(&inventory, 1280, 720, 3).unwrap();
        let cubes = &vertices.terrain_cubes;
        assert_eq!(cubes.len(), 36);

        // Face lighting marks the native +Y face white. Its screen-space
        // centroid must be above the darkest (-Y) face after projection.
        let mean_y = |face: &[[f32; 7]]| {
            face.iter().map(|vertex| vertex[1]).sum::<f32>() / face.len() as f32
        };
        let mut top_y = Vec::new();
        let mut bottom_y = Vec::new();
        for face in cubes.chunks_exact(6) {
            if face.iter().all(|vertex| vertex[4..] == [1.0, 1.0, 1.0]) {
                top_y.extend_from_slice(face);
            } else if face.iter().all(|vertex| vertex[4..] == [0.6, 0.6, 0.6]) {
                bottom_y.extend_from_slice(face);
            }
        }
        assert_eq!(top_y.len(), 6);
        assert_eq!(bottom_y.len(), 18);
        // NDC Y grows upward, so the projected top has the larger value.
        assert!(mean_y(&top_y) > mean_y(&bottom_y));
        let painter_order: Vec<_> = cubes.chunks_exact(6).map(|face| face[0][4]).collect();
        assert_eq!(painter_order, [0.6, 0.6, 0.6, 1.0, 0.8, 0.8]);
    }

    #[test]
    fn hotbar_icons_use_native_slot_positions_and_atlas_batches() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(1, 1, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(4, Some(ItemStack::new(267, 1, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(8, Some(ItemStack::new(3, 1, 0).unwrap()))
            .unwrap();
        let (terrain, items) = hotbar_vertices(&inventory, 1280, 720, 3);
        let cubes = hotbar_cube_vertices(&inventory, 1280, 720, 3);
        assert!(terrain.is_empty());
        assert_eq!(cubes.len(), 2 * 36);
        assert_eq!(items.len(), 6);
        assert_eq!(items[0][2], 32.0 / 256.0);
        assert!(cubes[0][0] < cubes[36][0]);
    }

    #[test]
    fn native_counts_omit_one_and_draw_shadow_then_foreground_for_two_digits() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(1, 1, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(332, 2, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(2, Some(ItemStack::new(332, 16, 0).unwrap()))
            .unwrap();
        let counts = count_vertices(&inventory, 1280, 720, 3, true);
        assert_eq!(counts.shadow.len(), 3 * 6);
        assert_eq!(counts.foreground.len(), 3 * 6);
        assert_eq!(counts.foreground[0][3], 24.0 / 128.0);
        assert_eq!(counts.foreground[1][2], 24.0 / 128.0);
        assert_eq!(counts.foreground[2][3], 32.0 / 128.0);
        assert_eq!(counts.foreground[6][2], 8.0 / 128.0);
        assert_eq!(counts.foreground[12][2], 48.0 / 128.0);
        assert!(counts.shadow[0][0] > counts.foreground[0][0]);
        assert!(counts.shadow[0][1] < counts.foreground[0][1]);
    }

    #[test]
    fn two_digit_counts_use_native_six_pixel_advance_and_right_alignment() {
        let vertices = super::count_quads(64, 100.0, 50.0, 2.0, (640, 480)).foreground;
        let screen_x = |ndc_x: f32| (ndc_x + 1.0) * 320.0;
        assert!((screen_x(vertices[0][0]) - 110.0).abs() < 0.001);
        assert!((screen_x(vertices[6][0]) - 122.0).abs() < 0.001);
        assert_eq!(super::count_width(64), 12);
    }

    #[test]
    fn inventory_counts_scale_and_use_same_native_anchor() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(35, Some(ItemStack::new(332, 2, 0).unwrap()))
            .unwrap();
        let counts = count_vertices(&inventory, 640, 480, 2, false);
        assert_eq!(counts.foreground.len(), 6);
        assert_eq!(counts.foreground[0][2], 16.0 / 128.0);
        assert_eq!(counts.foreground[0][3], 24.0 / 128.0);
    }

    #[test]
    fn cursor_clicks_pickup_split_place_and_return_without_changing_selection() {
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(1, 5, 0).unwrap()))
            .unwrap();
        inventory.select_hotbar(4).unwrap();
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        assert!(screen.click(&mut inventory, 0, false));
        assert_eq!(screen.cursor.unwrap().count(), 5);
        assert!(screen.click(&mut inventory, 9, false));
        assert!(screen.click(&mut inventory, 9, true));
        assert_eq!(screen.cursor.unwrap().count(), 3);
        assert_eq!(inventory.stack_at(9).unwrap().unwrap().count(), 2);
        assert!(screen.click(&mut inventory, 9, false));
        assert_eq!(inventory.stack_at(9).unwrap().unwrap().count(), 5);
        screen.return_cursor(&mut inventory);
        assert!(screen.cursor.is_none());
        assert_eq!(inventory.selected_hotbar(), 4);
    }

    #[test]
    fn armor_clicks_match_all_native_fixture_rows() {
        use beta_core::armor_equipment::ArmorPiece;
        let stack_text = |stack: Option<ItemStack>| match stack {
            None => "-".to_owned(),
            Some(stack) => format!("{}:{}:{}", stack.id(), stack.count(), stack.damage()),
        };
        let mut count = 0;
        for line in include_str!("../../../tests/fixtures/armor_click/native.tsv").lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let kind = fields[0];
            let id: u16 = fields[1].parse().unwrap();
            let display: usize = fields[2].parse().unwrap();
            let mut screen = InventoryScreen::default();
            assert_eq!(
                screen.key_event(true, false, true, false, true),
                Transition::Opened
            );
            let mut armor = [None; 4];
            match kind {
                "equip" => screen.cursor = Some(ItemStack::new(id, 1, 0).unwrap()),
                "unequip" => armor[3 - display] = ArmorPiece::new(id, 2),
                "replace" => {
                    armor[3 - display] = ArmorPiece::new(298 + display as u16, 2);
                    screen.cursor = Some(ItemStack::new(id, 1, 3).unwrap());
                }
                _ => panic!("unknown fixture row"),
            }
            screen.click_armor(&mut armor, display);
            assert_eq!(stack_text(screen.cursor), fields[4], "{line}");
            assert_eq!(
                stack_text(armor[3 - display].and_then(super::armor_piece_stack)),
                fields[5],
                "{line}"
            );
            count += 1;
        }
        assert_eq!(count, 192);
    }

    #[test]
    fn armor_slot_hit_test_respects_visible_order_and_closed_state() {
        let mut screen = InventoryScreen::default();
        let layout = super::armor_layout(800, 600, 2);
        let first = layout[0];
        assert_eq!(
            screen.armor_slot_at(800, 600, 2, first.x + 1.0, first.y + 1.0),
            None
        );
        screen.key_event(true, false, true, false, true);
        for (index, rect) in layout.iter().enumerate() {
            assert_eq!(
                screen.armor_slot_at(800, 600, 2, rect.x + 1.0, rect.y + 1.0),
                Some(index)
            );
        }
    }

    #[test]
    fn equipped_chestplate_affects_damage_and_wears() {
        use crate::armor_runtime::ArmorRuntime;
        use beta_core::fall_damage::UnarmoredHealth;
        let mut screen = InventoryScreen::default();
        screen.key_event(true, false, true, false, true);
        screen.cursor = Some(ItemStack::new(307, 1, 0).unwrap());
        let mut armor = ArmorRuntime {
            health: UnarmoredHealth {
                health: 20,
                previous_health: 20,
                hurt_timer: 0,
                max_hurt_timer: 20,
                last_damage: 0,
                hurt_animation: 0,
            },
            slots: [None; 4],
            remainder: 0,
        };
        assert!(screen.click_armor(&mut armor.slots, 1));
        assert!(screen.cursor.is_none());
        let damage = armor.apply_damage(8).unwrap();
        assert!(damage < 8);
        let wear = armor.slots[2].unwrap().damage;
        assert!(wear > 0);
        assert!(screen.click_armor(&mut armor.slots, 1));
        assert_eq!(screen.cursor.unwrap().damage(), wear);
        assert!(armor.slots[2].is_none());
    }

    #[test]
    fn right_click_swaps_different_player_stacks_like_native() {
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(9, Some(ItemStack::new(1, 20, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(10, Some(ItemStack::new(3, 4, 0).unwrap()))
            .unwrap();
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        assert!(screen.click(&mut inventory, 9, false));
        assert!(screen.click(&mut inventory, 10, true));
        let describe = |stack: Option<ItemStack>| match stack {
            None => "-".to_owned(),
            Some(stack) => format!("{}:{}:{}", stack.id(), stack.count(), stack.damage()),
        };
        let row = format!(
            "right_swap\t{}\t{}\t{}",
            describe(screen.cursor),
            describe(inventory.stack_at(9).unwrap()),
            describe(inventory.stack_at(10).unwrap())
        );
        assert_eq!(
            row,
            include_str!("../../../tests/fixtures/player_right_swap/native.tsv").trim()
        );
    }

    #[test]
    fn basic_crafting_consumes_one_recipe_and_closes_without_losing_ingredients() {
        use super::{CraftingHit, crafting_layout, crafting_vertices};
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(17, 2, 0).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), false));
        let (grid, output) = screen.crafting_stacks();
        assert_eq!(grid[0].unwrap().count(), 2);
        assert_eq!(output.unwrap().id(), 5);
        assert_eq!(output.unwrap().count(), 4);
        let (cubes, terrain, items, counts) = crafting_vertices(&screen, 1280, 720, 3);
        assert_eq!(cubes.len(), 72);
        assert!(terrain.is_empty());
        assert!(items.is_empty());
        assert_eq!(counts.foreground.len(), 12);
        let layout = crafting_layout(1280, 720, 3);
        assert_eq!(
            screen.crafting_slot_at(1280, 720, 3, layout.slots[0].x, layout.slots[0].y),
            Some(CraftingHit::Grid(0))
        );
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, true));
        assert_eq!(screen.cursor_stack().unwrap().id(), 5);
        assert_eq!(screen.cursor_stack().unwrap().count(), 4);
        assert_eq!(screen.crafting_stacks().0[0].unwrap().count(), 1);
        assert!(screen.return_cursor(&mut inventory));
        assert_eq!(inventory.stack_at(0).unwrap().unwrap().id(), 17);
        assert_eq!(inventory.stack_at(0).unwrap().unwrap().count(), 1);
        assert_eq!(inventory.stack_at(1).unwrap().unwrap().id(), 5);
        assert_eq!(inventory.stack_at(1).unwrap().unwrap().count(), 4);
        assert!(screen.crafting_stacks().0.iter().all(Option::is_none));
    }

    #[test]
    fn mixed_planks_make_sticks_in_inventory() {
        use super::CraftingHit;
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(5, 1, 1).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(5, 1, 2).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), false));
        assert!(screen.click(&mut inventory, 1, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(2), false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(280, 4, 0).unwrap())
        );
    }

    #[test]
    fn white_wool_and_dye_craft_the_expected_colored_stack() {
        use super::CraftingHit;
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(35, 2, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(351, 2, 1).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), false));
        assert!(screen.click(&mut inventory, 1, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(3), false));
        assert_eq!(
            screen.crafting_stacks().1,
            Some(ItemStack::new(35, 1, 14).unwrap())
        );
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(35, 1, 14).unwrap())
        );
        assert_eq!(screen.crafting_stacks().0[0].unwrap().count(), 1);
        assert_eq!(screen.crafting_stacks().0[3].unwrap().count(), 1);
    }

    #[test]
    fn mixed_dyes_are_crafted_and_both_ingredients_consumed() {
        use super::CraftingHit;
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(351, 2, 1).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(351, 3, 15).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), false));
        assert!(screen.click(&mut inventory, 1, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(3), false));
        assert_eq!(
            screen.crafting_stacks().1,
            Some(ItemStack::new(351, 2, 9).unwrap())
        );
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(351, 2, 9).unwrap())
        );
        assert_eq!(screen.crafting_stacks().0[0].unwrap().count(), 1);
        assert_eq!(screen.crafting_stacks().0[3].unwrap().count(), 2);
    }

    #[test]
    fn crafting_coal_and_stick_displays_and_delivers_torches() {
        use super::{CraftingHit, crafting_vertices};
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(263, 1, 0).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(280, 1, 0).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), false));
        assert!(screen.click(&mut inventory, 1, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(2), false));
        let (_, terrain, items, _) = crafting_vertices(&screen, 1280, 720, 3);
        assert_eq!(terrain.len(), 6); // output icon
        assert_eq!(items.len(), 12); // both ingredients
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(50, 4, 0).unwrap())
        );
        assert!(screen.crafting_stacks().0.iter().all(Option::is_none));
    }

    #[test]
    fn two_diagonal_ingots_craft_shears_in_player_inventory() {
        use super::CraftingHit;
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(265, 2, 0).unwrap()))
            .unwrap();
        screen.key_event(true, false, true, false, true);
        assert!(screen.click(&mut inventory, 0, false));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(0), true));
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Grid(3), true));
        assert_eq!(
            screen.crafting_stacks().1,
            Some(ItemStack::new(359, 1, 0).unwrap())
        );
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(359, 1, 0).unwrap())
        );
        assert!(screen.crafting_stacks().0.iter().all(Option::is_none));
    }

    #[test]
    fn crafting_result_requires_cursor_capacity_and_close_retains_items_if_full() {
        use super::CraftingHit;
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(17, 1, 0).unwrap()))
            .unwrap();
        screen.open = true;
        screen.crafting[0] = Some(ItemStack::new(17, 1, 0).unwrap());
        screen.cursor = Some(ItemStack::new(4, 1, 0).unwrap());
        assert!(!screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(screen.crafting[0].unwrap().count(), 1);

        let mut full = Inventory::new();
        for slot in 0..MAIN_SLOT_COUNT {
            full.set_slot(slot, Some(ItemStack::new(3, 64, 0).unwrap()))
                .unwrap();
        }
        screen.cursor = None;
        assert!(!screen.return_cursor(&mut full));
        assert!(screen.is_open());
        assert_eq!(screen.crafting[0].unwrap().id(), 17);
    }

    #[test]
    fn hitboxes_are_native_eighteen_pixels_and_closed_screen_is_gated() {
        let mut screen = InventoryScreen::default();
        assert_eq!(screen.slot_at(1280, 720, 3, 640.0, 500.0), None);
        let mut inventory = Inventory::new();
        screen.key_event(true, false, true, false, true);
        let layout = native_layout(1280, 720, 3);
        assert_eq!(
            screen.slot_at(1280, 720, 3, layout.slots[0].x - 4.0, layout.slots[0].y),
            None
        );
        assert_eq!(
            screen.slot_at(1280, 720, 3, layout.slots[0].x - 3.0, layout.slots[0].y),
            Some(0)
        );
        assert!(!screen.click(&mut inventory, 36, false));
        assert!(screen.click(&mut inventory, 0, false));
    }

    #[test]
    fn full_inventory_keeps_cursor_and_reopens_screen_on_close() {
        let mut screen = InventoryScreen::default();
        let mut inventory = Inventory::new();
        let full = ItemStack::new(3, 64, 0).unwrap();
        for slot in 0..MAIN_SLOT_COUNT {
            inventory.set_slot(slot, Some(full)).unwrap();
        }
        screen.open = true;
        screen.cursor = Some(ItemStack::new(1, 5, 0).unwrap());
        assert!(!screen.return_cursor(&mut inventory));
        assert!(screen.is_open());
        assert_eq!(screen.cursor.unwrap().count(), 5);
    }

    #[test]
    fn cursor_render_uses_screen_mouse_position_and_correct_atlas_and_count_pass() {
        let (terrain, items, counts) = cursor_vertices(
            Some(ItemStack::new(1, 2, 0).unwrap()),
            1280,
            720,
            3,
            (700.0, 500.0),
            (600.0, 400.0),
        );
        let cubes = cursor_cube_vertices(
            Some(ItemStack::new(1, 2, 0).unwrap()),
            1280,
            720,
            3,
            (700.0, 500.0),
        );
        assert!(terrain.is_empty());
        assert_eq!(cubes.len(), 36);
        assert!(items.is_empty());
        assert!(cubes.iter().all(|vertex| {
            (16.0 / 256.0..32.0 / 256.0).contains(&vertex[2])
                && (0.0..16.0 / 256.0).contains(&vertex[3])
        }));
        assert_eq!(counts.shadow.len(), 6);
        assert_eq!(counts.foreground.len(), 6);
        let (_, items, counts) = cursor_vertices(
            Some(ItemStack::new(267, 1, 0).unwrap()),
            1280,
            720,
            3,
            (700.0, 500.0),
            (600.0, 400.0),
        );
        assert_eq!(items.len(), 6);
        assert_eq!(counts.foreground.len(), 0);
    }

    #[test]
    fn supported_click_sequences_match_every_native_fixture_state() {
        fn parse_stack(value: &str) -> Option<ItemStack> {
            if value == "-" {
                return None;
            }
            let mut parts = value.split(':');
            let id = parts.next().unwrap().parse::<u16>().unwrap();
            let count = parts.next().unwrap().parse::<u8>().unwrap();
            let damage = parts.next().unwrap().parse::<u16>().unwrap();
            assert!(parts.next().is_none());
            Some(ItemStack::new(id, count, damage).unwrap())
        }

        fn assert_state(row: &[&str], screen: &InventoryScreen, inventory: &Inventory) {
            assert_eq!(
                screen.cursor_stack(),
                parse_stack(row[3].strip_prefix("cursor=").unwrap()),
                "cursor mismatch in {} step {}",
                row[0],
                row[1]
            );
            let expected = row[4].strip_prefix("slots=").unwrap();
            let expected: Vec<_> = expected.split(',').map(parse_stack).collect();
            assert_eq!(expected.len(), MAIN_SLOT_COUNT);
            for (slot, stack) in expected.into_iter().enumerate() {
                assert_eq!(
                    inventory.stack_at(slot).unwrap(),
                    stack,
                    "slot {slot} mismatch in {} step {}",
                    row[0],
                    row[1]
                );
            }
        }

        let mut inventory = Inventory::new();
        let mut screen = InventoryScreen::default();
        let mut scenario = String::new();
        let mut compared = 0;
        for line in include_str!("../../../tests/fixtures/inventory_interaction/native.tsv")
            .lines()
            .skip(1)
        {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(row.len(), 5);
            let step = row[1].parse::<usize>().unwrap();
            if step == 0 {
                scenario.clear();
                scenario.push_str(row[0]);
                screen = InventoryScreen {
                    open: true,
                    cursor: None,
                    crafting: [None; 4],
                };
                inventory = Inventory::new();
                for (slot, value) in row[4]
                    .strip_prefix("slots=")
                    .unwrap()
                    .split(',')
                    .enumerate()
                {
                    inventory.set_slot(slot, parse_stack(value)).unwrap();
                }
                assert_state(&row, &screen, &inventory);
                continue;
            }

            assert_eq!(row[0], scenario);
            if let Some(args) = row[2].strip_prefix("click:") {
                let mut args = args.split(':');
                let container_slot = args.next().unwrap().parse::<usize>().unwrap();
                let button = args.next().unwrap().parse::<u8>().unwrap();
                assert!(args.next().unwrap().starts_with("shift="));
                assert!(args.next().is_none());
                let inventory_slot = match container_slot {
                    9..=35 => container_slot,
                    36..=44 => container_slot - 36,
                    _ => panic!("native fixture slot is outside the 36-slot scope"),
                };
                assert!(screen.click(&mut inventory, inventory_slot, button == 1));
                assert_state(&row, &screen, &inventory);
                compared += 1;
            } else {
                // Native close drops into the world. Viewer reinsertion is a
                // safe adaptation and is exercised separately above.
                assert!(row[2].starts_with("close:sink="));
            }
        }
        assert_eq!(
            compared, 14,
            "all in-scope native click rows must be checked"
        );
    }

    #[test]
    fn extended_registry_result_is_constructible_and_click_return_semantics_hold() {
        let mut screen = InventoryScreen::default();
        assert_eq!(
            screen.key_event(true, false, true, false, true),
            Transition::Opened
        );
        // Lever (native ID 69) was previously unsupported by the item registry.
        screen.crafting[0] = Some(ItemStack::new(280, 1, 0).unwrap());
        screen.crafting[2] = Some(ItemStack::new(4, 1, 0).unwrap());
        let (grid, output) = screen.crafting_stacks();
        assert_eq!(grid, screen.crafting);
        assert_eq!(output, Some(ItemStack::new(69, 1, 0).unwrap()));
        let mut inventory = Inventory::new();
        assert!(screen.click_crafting(&mut inventory, CraftingHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(69, 1, 0).unwrap())
        );
        assert!(screen.crafting.iter().all(Option::is_none));
        assert!(screen.return_cursor(&mut inventory));
        assert_eq!(
            inventory.stack_at(0).unwrap(),
            Some(ItemStack::new(69, 1, 0).unwrap())
        );
    }
}
