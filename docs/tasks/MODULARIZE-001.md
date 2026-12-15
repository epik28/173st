# MODULARIZE-001 — модуляризация `beta-viewer/main.rs` и `beta-core/block.rs`

Статус: DRAFT, контракт не принят. Чисто механическая реорганизация
исходников: поведение, рендер, физика, сохранения и публичные API не меняются.

## Цель

Разбить два самых больших «монолита с активной работой» на файлы с явным
владением, чтобы несколько агентов могли работать параллельно и не
конфликтовать в одном файле:

- `crates/beta-viewer/src/main.rs` — 10 340 строк: `App` (78 полей),
  `Gpu` (58 полей), `Client` (21 поле), 52 теста, 4 больших `impl`-блока.
- `crates/beta-core/src/block.rs` — 3 493 строки, из них 1 883 (54 %) тесты;
  31 тест, `BlockScene` + `RelightEngine` + ray-edge helpers.

## Вне области

- Любое изменение наблюдаемого поведения, геометрии, UV, освещения, тиков,
  сохранений, GUI, форматов фикстур и публичных имён.
- Новые фичи, переименования типов/методов, «заодно»-исправления.
- Оптимизация производительности или перестройка wgpu-пайплайнов.
- `crates/beta-protocol/**` (владелец NET-002-A01) и
  `crates/beta-core/src/worldgen.rs` (владелец DIMENSIONS-003-A01).
- `tools/oracle/**` и `tools/parity/run.py` (владелец SAVE-002-C01).

## Инвентаризация `crates/**`

`find crates -name '*.rs' | xargs wc -l`: всего 131 972 строки. Верх таблицы:

| файл | строк |
| --- | ---: |
| `beta-viewer/src/main.rs` | 10 340 |
| `beta-view/src/mob.rs` | 4 158 |
| `beta-view/src/lib.rs` | 3 524 |
| `beta-core/src/block.rs` | 3 493 |
| `beta-viewer/src/loader.rs` | 3 140 |
| `beta-core/src/crafting.rs` | 2 576 |
| `beta-viewer/src/menu.rs` | 2 533 |
| `beta-viewer/src/inventory_screen.rs` | 2 351 |
| `beta-core/src/redstone.rs` | 2 347 |
| `beta-core/src/dimensions.rs` | 2 228 |
| `beta-viewer/src/player_inventory_save.rs` | 1 531 |
| `beta-core/src/death.rs` | 1 518 |
| `beta-core/src/entities.rs` | 1 214 |
| `beta-viewer/src/save_compositor.rs` | 1 206 |
| `beta-viewer/src/hud.rs` | 1 147 |
| `beta-core/src/fluids.rs` | 1 097 |
| `beta-core/src/save.rs` | 1 093 |
| `beta-viewer/src/controller.rs` | 1 084 |
| `beta-core/src/items.rs` | 1 052 |
| `beta-core/src/motion.rs` | 1 028 |
| `beta-core/src/worldgen.rs` | 974 |
| `beta-core/src/entities_combat.rs` | 929 |
| `beta-core/src/tick_queue.rs` | 893 |
| `beta-core/src/nbt.rs` | 865 |

`main.rs` — самый большой Rust-файл репозитория; `block.rs` — крупнейший
файл `beta-core` с исполняемым кодом.

## Занятые файлы: не пересекаться

| файл / каталог | текущий владелец | следствие для плана |
| --- | --- | --- |
| `crates/beta-viewer/src/main.rs` | CLIENT-UI-001-A02 | все шаги viewer-дорожки начинаются только после merge A02 |
| `tools/oracle/**`, `tools/parity/run.py` | SAVE-002-C01 | не трогать; полный `tools/check.py` может быть нестабилен до merge C01 |
| `crates/beta-core/src/worldgen.rs` | DIMENSIONS-003-A01 (NETHER-A01) | core-дорожка работает только в `block.rs`/`block/` |
| `crates/beta-protocol/**` | NET-002-A01 | вне области |

Перед каждым шагом агент обязан сверить `docs/tasks/queue.json`,
`docs/tasks/status/*.json` и `git worktree list`; занятый файл не трогается.

## `beta-viewer/src/main.rs`: карта секций

| строки | секция | ≈ строк | ключевое состояние |
| --- | --- | ---: | --- |
| 1–112 | заголовок, `mod`, `MENU_SHADER` | 112 | — |
| 113–202 | `main`, `run`, `prism_instance_path` | 90 | `EventLoop`, `Client` |
| 203–518 | `load_world_app` | 316 | создаёт `App`, читает ассеты, строит mesh caches |
| 519–587 | `terrain_path`, `client_jar_path` | 69 | конфиг |
| 589–897 | section/fluid/portal cache helpers, `dirty_sections_between` | 309 | чистые функции |
| 898–980 | `ClimateTintCache`, `build_section_mesh_cache` | 83 | `ClimateSampler` |
| 982–1032 | `configured_gui_scale`, `chooser_window_size` | 51 | конфиг |
| 1034–1080 | `GpuCore` | 47 | instance/adapter/device/queue |
| 1081–1300 | `ChooserGpu` | 220 | собственные surface/device/queue меню |
| 1301–1345 | `OptionsReturn`, `Screen`, `Client` | 45 | 21 поле |
| 1346–1447 | `ApplicationHandler for Client` | 102 | окно, `Screen` |
| 1448–1877 | `impl Client` (menu flow) | 430 | навигация, options, enter/quit world |
| 1878–1890 | `local_world_manifest_path` | 13 | конфиг |
| 1891–2317 | атласы, `PaddedAtlas`, `NativeAtlasMips`, fluid GPU upload | 427 | изображения + wgpu |
| 2318–2425 | `struct App` | 108 | 78 полей |
| 2426–2512 | `struct Gpu`, `GpuChunkMesh` | 87 | 58 полей |
| 2513–2950 | render/edit helpers | 438 | чистые + `BlockScene`/`Scene` |
| 2951–3443 | `ViewerTickWorld` + 4 trait impl | 493 | `BlockScene`, `Scene`, `mappings`, `tick_runtime` |
| 3443–3471 | `srgb_to_linear`, `depth` | 29 | wgpu |
| 3472–3537 | save helpers (`viewer_player_save_state`, pins) | 66 | save-поля + player snapshot |
| 3538–3585 | `mod viewer_save_tests` | 48 | 2 теста |
| 3586–8071 | `impl App` №1 | 4 486 | см. ниже |
| 8072–8115 | drop/furnace helpers | 44 | `mappings`, `BlockData` |
| 8116–8601 | `impl App` №2 (ввод) | 486 | 24 поля |
| 8602–10340 | `mod tests` | 1 739 | 50 тестов |

`impl App` №1 по методам (границы непрерывны):

| строки | метод(ы) | ≈ строк | полей `App` |
| --- | --- | ---: | ---: |
| 3596–3833 | `save_disposable_copy`, `_inner` | 238 | 15 |
| 3834–3895 | `note_random_report`, `schedule_sand_after_edit` | 62 | 3 |
| 3896–4570 | ticks: `tick_weather`, `tick_portal_contact`, `tick_world`, `publish_natural_block`, `tick_redstone`, `publish_redstone_outcome`, `redstone_click_edit`, fluid cells, `tick_fluid`, `publish_fluid_result` | 675 | 13 |
| 4571–4624 | `update_aimed_target` | 54 | 5 |
| 4625–4853 | `rebuild_dirty_chunks`, portal prepare/publish, `upload_dirty_meshes` | 229 | 12 |
| 4854–5559 | `mining_increment`, `interact` | 706 | 10 |
| 5560–5694 | drop spawn/tick/vertices | 135 | 11 |
| 5695–5912 | mobs/combat/attack | 218 | 13 |
| 5913–6899 | `init` | 987 | 22 |
| 6900–6966 | `render_menu_overlay` | 67 | 2 |
| 6967–8071 | `frame` | 1 105 | 37 |

`impl App` №2: `handle_window_event` (445 строк, 24 поля),
`handle_device_event` (22), `about_to_wait` (8), `screen_open` (9).

## Связность (кто кого зовёт и что трогает)

- **`frame` — главный хаб.** Трогает 37 полей `App` и 56 из 58 полей `Gpu`,
  вызывает `interact`, все `tick_*`, `mining_increment`, `update_aimed_target`,
  `mob_vertices`, `dropped_item_vertices`. Внутри уже видны естественные
  полосы: 6973–7230 тик/обновление, 7231–7333 world vertices + upload,
  7333–7436 HUD, 7436–7826 GUI-экраны, 7826–8071 draw passes.
- **`interact` — второй хаб.** 10 полей, вызывает `fluid_seed_cells`,
  `publish_redstone_outcome`, `rebuild_dirty_chunks`, `redstone_click_edit`,
  `schedule_sand_after_edit`, `spawn_supported_drop*`, `update_aimed_target`.
- **`tick_world`** зовёт `rebuild_dirty_chunks` и drop-spawn, то есть
  tick-секция зависит от meshing и entities.
- **`handle_window_event`** пересекается с `frame` по ~21 полю
  (`aimed_hit`, `camera`, `captured`, `controller`, `controls`, `crafting_table`,
  `cursor_position`, `fall_health`, `focused`, `furnace_runtime`, `furnace_screen`,
  `gpu`, `inventory`, `inventory_resume_capture`, `inventory_screen`, `last`,
  `mining`, `mining_held`, `mouse_delta`, `saved_health`, `target_status`,
  `wheel_input`, `window`) и вызывает `frame`, `interact`, `mining_increment`,
  `publish_natural_block`, `save_disposable_copy`, `try_attack_mob`,
  `update_aimed_target`.
- **`init`** собирает `Gpu` (все 58 полей) из 22 полей `App`; 922 из 987
  строк — создание wgpu-ресурсов, последние ~65 строк — сборка `Gpu` и
  `window`.
- **`save_disposable_copy_inner`** изолирован: 4 save-поля + чтение
  `inventory`, экранов, health/air/fire, `controller`, `scene_chunks`.
- **`ViewerTickWorld`** зависит только от `BlockScene`, `Scene`, `mappings`,
  `sky_subtraction`, `player_position`; `tick_world` передаёт ещё
  `tick_runtime`.
- **Тесты не конструируют `App`.** 52 теста в `main.rs` проверяют свободные
  функции/типы (`PaddedAtlas`, mesh caches, fluid sort, ray/shape helpers,
  save pins) и разъезжаются по модулям вместе с ними. Это сильно снижает
  стоимость разреза: фиктивного `App` в тестах нет.

## Целевая раскладка `beta-viewer`

Плоские модули верхнего уровня; `App` живёт в `app.rs`, его методы — в
отдельных модулях через `impl App`. На время перехода поля `App`/`Gpu` получают
`pub(crate)` (внутреннее для бинарного крейта, внешнего API нет); альтернатива —
вложенный `app/`-каталог без смены видимости, но тогда `load_world_app` тоже
переезжает под `app/`.

| модуль | ≈ строк | что переезжает | зависимости |
| --- | ---: | --- | --- |
| `main.rs` | ~200 | `mod`, `main`, `run`, `MENU_SHADER` | всё |
| `client.rs` | ~580 | `Screen`, `OptionsReturn`, `Client`, `ApplicationHandler`, menu flow | `menu`, `world_select`, `settings`, `App::{init,frame,render_menu_overlay,screen_open}` |
| `gpu.rs` | ~310 | `GpuCore`, `ChooserGpu`, `Gpu`, `GpuChunkMesh` | wgpu, `menu` |
| `atlas.rs` | ~330 | mip helpers, `PaddedAtlas`, `NativeAtlasMips`, `build_atlas_mips` | `beta_view` константы |
| `mesh_cache.rs` | ~310 | section/fluid/portal cache helpers, `dirty_sections_between` | `beta_view::{Mesh,fluid}`, `beta_core` |
| `render.rs` | ~250 | `sky_clear_color`, packed vertex colors, `pack_opaque_mesh`, `overlay_clip_vertices`, surface format, `depth`, `srgb_to_linear` | `beta_view` |
| `edit_support.rs` | ~190 | `interaction_shape`, support-loss, `dirty_chunk_union`, fluid seed/captured edit, `sync_edited_blocks`, `scene_area_loaded` | `beta_core::{block,fluids,sapling}`, `beta_view` |
| `scene_loader.rs` | ~470 | `load_world_app`, `terrain_path`, `client_jar_path`, `local_world_manifest_path`, `ClimateTintCache`, `build_section_mesh_cache` | `loader`, `hud`, `colors`, `settings`, `App` |
| `tick_world.rs` | ~495 | `ViewerTickWorld` + `GrassWorld`/`RandomBlockWorld`/`RandomTickWorld`/`TickWorld` | `beta_core` traits, `tick_runtime` |
| `app.rs` | ~110 | `struct App`; позже под-состояния | — |
| `save_ui.rs` | ~410 | save-методы, save helpers, save-тесты | `save_*`, `loader`, `player_inventory_save` |
| `tick.rs` | ~740 | все `tick_*`, `publish_*`, redstone/fluid/weather/portal | `meshing`, `entities`, `tick_runtime`, `redstone_runtime`, `fluid_runtime` |
| `meshing.rs` | ~280 | `update_aimed_target`, `rebuild_dirty_chunks`, portal meshes, `upload_dirty_meshes` | `gpu`, `mesh_cache`, `edit_support` |
| `interact.rs` | ~710 | `mining_increment`, `interact` | `tick`, `meshing`, `entities`, `edit_support`, все runtime-модули |
| `entities.rs` | ~380 | drops + mobs + combat + attack | `mob_*`, `drop_*`, `item_entities`, `Inventory` |
| `frame.rs` | ~280 | оркестрация кадра | `world_render`, `hud_ui`, `inventory_ui`, `container_ui` |
| `world_render.rs` | ~350 | world vertices/upload + draw passes | `gpu`, `mesh_cache` |
| `hud_ui.rs` | ~103 | HUD/overlay batches | `hud`, `hud_overlay` |
| `inventory_ui.rs` | ~250 | inventory panel batches + slot input | `inventory_screen`, `hud` |
| `container_ui.rs` | ~450 | crafting/furnace panel batches + slot input + cursor | `crafting_table_screen`, `furnace_screen`, `furnace_runtime` |
| `init.rs` | ~70 | runtime-часть `init` после GPU | `gpu`, экраны, runtime-объекты |
| `input.rs` | ~100 | window/device plumbing после выноса экранов и клавиатуры | winit, `frame` |

Итог: 10 340 строк остаются в бинарном крейте, но максимальный файл
(кроме `gpu`-подсистемы) ≈ 740 строк, типичный 250–450. `main.rs` ≈ 200 строк.

## Самые тяжёлые связки и порядок разрыва

1. **`struct App` (78 полей).** Сначала режем по методам, не по данным:
   файлы получают свои `impl App`, поля остаются в одном месте. Это даёт
   параллельное владение без массовых `self.x.y`.
2. **`struct Gpu` (58 полей).** `frame` использует 56 из 58. Разбирать
   `Gpu` раньше `frame` нельзя; после `frame` — опционально на
   `SurfaceCore` / `WorldGpu` / `UiGpu`.
3. **`handle_window_event`.** Резать по arms на методы (`container_mouse`,
   `container_keyboard`, `game_keyboard`, `game_mouse`) после того, как
   frame-GUI вынесен: иначе одни и те же экраны правятся в двух местах.
4. **`frame`.** Пять последовательных шагов, каждый — отдельный коммит:
   tick/update → world render/upload → HUD → GUI-экраны → draw.
5. **`init`.** Один шаг «GPU-ресурсы → `gpu.rs`», второй «остаток → `init.rs`».
6. **Под-состояния.** После файлового разреза, по возрастанию радиуса:
   `SaveUiState` {`save_source_world`, `save_copy_root`, `save_pins`,
   `save_counter`} → `ScreenState` {`inventory_screen`, `crafting_table`,
   `furnace_screen`, `furnace_runtime`, `inventory_resume_capture`,
   `cursor_position`} → `TickState` → `WorldState` → `RenderState` → `PlayerState`.
   Каждый шаг механический, но трогает много файлов, поэтому только
   последовательно и без параллельных агентов.

## Последовательность (каждый шаг компилируется и держит тесты зелёными)

Волны: шаги одной волны выполняются в разных worktree параллельно и
сливаются координатором последовательно. Шаги вне волн последовательны.

### Волна 0 (после CLIENT-UI-001-A02)

- **A01.** Каркас viewer: `app.rs` с `struct App` (+`pub(crate)` полей),
  `mod app;`; перенос save-подсистемы в `save_ui.rs` вместе с 2 save-тестами.
  `main.rs` 10 340 → ≈ 9 920. Владелец: Rust-агент. Блокирует все A-шаги.
- **B01.** Каркас `block/`: `block.rs` → `block/mod.rs`, `block/types.rs`
  (типы, трейты, константы) и `pub use` для сохранения путей
  `beta_core::block::*`; сразу объявить пустые `mod relight; mod raycast;
  mod edit; mod scene; mod tests;`. `cargo test -p beta-core --all-targets`.
  Владелец: Rust-агент. Параллелен A01 (другой крейт).

### Волна 1 (параллельно, 6 агентов viewer + 4 core)

Viewer, непересекающиеся диапазоны `main.rs`:

- **A02.** 1301–1877 → `client.rs` (menu flow).
- **A03.** 589–897 → `mesh_cache.rs` (+ соответствующие тесты).
- **A04.** 1891–2317 → `atlas.rs` (+ тесты атласов и fluid sort).
- **A05.** 2513–2950 → `render.rs` и `edit_support.rs` (+ тесты).
- **A06.** 203–587, 898–980, 1878–1890 → `scene_loader.rs`.
- **A07.** 2951–3443 → `tick_world.rs`.

Core, параллельно после B01:

- **B02.** `RelightEngine`, `relight`, native-константы → `block/relight.rs`.
- **B03.** raycast/segment/shapes + ray-edge helpers → `block/raycast.rs`.
- **B04.** break/place/torch/tallgrass → `block/edit.rs`.
- **B05.** `BlockScene` new/accessors/apply states/torch support → `block/scene.rs`.

Правило: A-шаг удаляет только свой диапазон `main.rs`; новые `mod`-строки
уже добавлены в A01, поэтому конфликтов на объявлениях нет.

### Волна 2 (параллельно)

- **A08.** 3834–4570 → `tick.rs`.
- **A09.** 4571–4853 → `meshing.rs`.
- **A10.** 4854–5559 → `interact.rs`.
- **A11.** 5580–5912 + 8072–8115 → `entities.rs`.
- **B06.** (после B02–B05) тесты `block/mod.rs` → `block/tests/{scene,
  raycast,edit,relight}.rs` с общим `block/tests/mod.rs`.

### Волна 3 (последовательно, один агент на шаг)

- **A12.** `frame`: A12a tick/update → `frame.rs::frame_tick`; A12b world
  render/upload → `world_render.rs`; A12c HUD → `hud_ui.rs`; A12d GUI →
  `inventory_ui.rs` + `container_ui.rs`; A12e draw → `world_render.rs`;
  `frame.rs` остаётся оркестратором.
- **A13.** Ввод: A13a container mouse/keyboard arms → методы в
  `inventory_ui.rs`/`container_ui.rs`; A13b keyboard/game → `input.rs`;
  A13c device/window plumbing остаётся.
- **A14.** `init`: GPU-ресурсы → `gpu.rs`; остаток → `init.rs`.
- **A15.** Под-состояния по одному: `SaveUiState`, `ScreenState`, `TickState`
  (опционально далее `WorldState`, `RenderState`, `PlayerState`).
- **A16.** Финальный остаток тестов, чистка `main.rs` до ~200 строк,
  `cargo fmt`, итоговый `tools/check.py`.

## `beta-core/src/block.rs`

Состав (3 493 строки):

| строки | часть | ≈ строк |
| --- | --- | ---: |
| 18–301 | константы, трейты `FullCubeStates`/`RayShapes`, `RayShape`, `door_bounds`, типы ошибок/хитов/правок, `BlockSceneBounds` | 284 |
| 302–1015 | `impl BlockScene`: new/accessors, `relight`, block/apply states, torch support, raycast*, break/place/torch/tallgrass, `set_block` | 714 |
| 1016–1508 | native-константы, `RelightEngine` + queue/height/write/process | 493 |
| 1509–1609 | ray-edge helpers (`finite`, `delta_t`, `first_t`, `face_offset`, …) | 101 |
| 1610–3493 | `mod tests`: 31 тест | 1 884 |

Внешние зависимости: `crate::{chunk, geometry, light_queue_model}`;
потребители `crate::block::*` — `birch_scene.rs`, `sapling_birch_scene.rs`,
`beta-viewer` (`door_runtime`, `leaf_runtime`, `log_runtime`,
`leaf_mark_runtime`, `redstone_runtime`, `main`).

Да, файл разрезается на `block/` без изменения публичных путей:

| файл | ≈ строк | содержимое |
| --- | ---: | --- |
| `block/mod.rs` | ~120 | docs, `mod`, `pub use`, константы `BLOCK_REACH`/`MAX_*` |
| `block/types.rs` | ~330 | `RayShape`, `door_bounds`, трейты, `BlockSceneChunk/Bounds`, `BlockError`, `BlockHit*`, `RayResult`, `BlockEdit`, `Relight*` |
| `block/scene.rs` | ~250 | `BlockScene`, `new`, accessors, `block`, `apply_block_states`, torch support, `set_block` |
| `block/raycast.rs` | ~390 | `raycast*`, ray-edge helpers, `chunk_neighbor_offsets` |
| `block/edit.rs` | ~330 | `break_block`, `place_block`, torch/tallgrass placement |
| `block/relight.rs` | ~590 | `relight`, `RelightEngine`, native-константы, `NEIGHBORS` |
| `block/tests/mod.rs` + 4 файла | ~1 880 | 31 тест по доменам |

Приватные поля `BlockScene` (`bounds`, `chunks`, `revision`) доступны
дочерним модулям `block::*` без смены видимости; `tests` использует
`use super::*`, поэтому после разреза ему нужен `use crate::block::*`.

## Work packages

| id | владелец | файлы | волна | зависит от |
| --- | --- | --- | --- | --- |
| `MODULARIZE-001-C01` | Codex/координатор | этот документ | 0 | — |
| `MODULARIZE-001-A01` | Rust-агент | `main.rs`, `app.rs`, `save_ui.rs` | 0 | CLIENT-UI-001-A02 |
| `MODULARIZE-001-A02` | Rust-агент | `main.rs`, `client.rs` | 1 | A01 |
| `MODULARIZE-001-A03` | Rust-агент | `main.rs`, `mesh_cache.rs` | 1 | A01 |
| `MODULARIZE-001-A04` | Rust-агент | `main.rs`, `atlas.rs` | 1 | A01 |
| `MODULARIZE-001-A05` | Rust-агент | `main.rs`, `render.rs`, `edit_support.rs` | 1 | A01 |
| `MODULARIZE-001-A06` | Rust-агент | `main.rs`, `scene_loader.rs` | 1 | A01 |
| `MODULARIZE-001-A07` | Rust-агент | `main.rs`, `tick_world.rs` | 1 | A01 |
| `MODULARIZE-001-A08` | Rust-агент | `main.rs`, `tick.rs` | 2 | A01, A03–A07 merged |
| `MODULARIZE-001-A09` | Rust-агент | `main.rs`, `meshing.rs` | 2 | A01, A03–A07 merged |
| `MODULARIZE-001-A10` | Rust-агент | `main.rs`, `interact.rs` | 2 | A01, A08, A09 merged |
| `MODULARIZE-001-A11` | Rust-агент | `main.rs`, `entities.rs` | 2 | A01, A08 merged |
| `MODULARIZE-001-A12` | Rust-агент | `main.rs`, `frame.rs`, `world_render.rs`, `hud_ui.rs`, `inventory_ui.rs`, `container_ui.rs` | 3 (serial) | A08–A11 |
| `MODULARIZE-001-A13` | Rust-агент | `main.rs`, `input.rs`, `inventory_ui.rs`, `container_ui.rs` | 3 (serial) | A12 |
| `MODULARIZE-001-A14` | Rust-агент | `main.rs`, `gpu.rs`, `init.rs` | 3 (serial) | A12 |
| `MODULARIZE-001-A15` | Rust-агент | `app.rs` + затронутые модули | 3 (serial) | A13, A14 |
| `MODULARIZE-001-A16` | Codex/координатор | `main.rs`, распределение остатка тестов | 4 | A15 |
| `MODULARIZE-001-B01` | Rust-агент | `beta-core/src/block.rs` → `block/mod.rs`, `block/types.rs` | 0 | — |
| `MODULARIZE-001-B02` | Rust-агент | `block/relight.rs` | 1 | B01 |
| `MODULARIZE-001-B03` | Rust-агент | `block/raycast.rs` | 1 | B01 |
| `MODULARIZE-001-B04` | Rust-агент | `block/edit.rs` | 1 | B01 |
| `MODULARIZE-001-B05` | Rust-агент | `block/scene.rs` | 1 | B01 |
| `MODULARIZE-001-B06` | Rust-агент | `block/tests/**` | 2 | B02–B05 |

Один агент = один work package = один worktree. A- и B-дорожки не
пересекаются по файлам и могут идти одновременно.

## Acceptance commands

Базовый прогон до начала и после каждого шага:

```bash
cargo fmt --all -- --check
cargo test -p beta-viewer --all-targets --locked --offline
cargo test -p beta-core --all-targets --locked --offline
cargo clippy -p beta-viewer -p beta-core --all-targets --locked --offline -- -D warnings
git diff --check
```

Полная приёмка (после merge SAVE-002-C01, чтобы не ловить чужие правки
`tools/`):

```bash
python3 tools/check.py
git diff -M --stat HEAD~N..HEAD        # только перемещения: add/delete парные
git diff -M --summary HEAD~N..HEAD     # нет rename-free правок логики
```

Критерий «нет семантических изменений»: в каждом коммите diff состоит из
удалённого непрерывного блока и добавленного файла с тем же кодом; ревьюер
сверяет, что изменены только `mod`/`use`/видимость и нет правок выражений.
`cargo test` до/после шага должен давать одинаковый набор имён тестов.

## Риски и смягчение

- **CLIENT-UI-A02 сейчас правит `main.rs`.** Старт A01 только после merge;
  до этого B-дорожка может идти параллельно.
- **SAVE-002-C01 правит `tools/`.** Не запускать полный `tools/check.py`
  как единственный гейт в этом окне; использовать cargo-команды, полный
  check — после merge.
- **Массовые конфликты `main.rs` при параллельных волнах.** Волновые
  диапазоны непересекающиеся; каждый агент ребейзится и сливается по одному;
  `mod`-строки заранее в A01.
- **`frame`/`interact`/`init` — рискованные разрезы.** Только пошагово,
  после дешёвых секций; при первом расхождении тестов шаг откатывается,
  а не «исправляется».
- **Под-состояния `App`.** Каждое затрагивает все модули; только
  последовательно и после стабилизации файловой раскладки.
- **`Gpu` (58 полей).** Оставить одним типом до конца viewer-дорожки;
  разбиение `Gpu` — отдельная опциональная карточка.
- **`block.rs`.** 54 % файла — тесты; сначала код, тесты последними.
  Внешние пути `beta_core::block::*` сохраняются через `pub use`.
