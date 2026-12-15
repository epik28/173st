# UI-PIXEL-PARITY-001 — пиксельный паритет инвентаря (E) поверх MENU-PARITY v1

Статус: DRAFT, не в очереди. Политика v2 фиксируется ДО первого парного прогона.
Дата черновика: 2026-12-15.
Владельцы: Codex — C01/C02, `tools/oracle/`, `tests/python/`, fixtures;
Rust executor — A01, `crates/beta-viewer/src/`.

## 1. Цель

MENU-PARITY-001 закрепил pixel policy v1 только для главного меню и списка
миров. Эта карточка расширяет pixel parity на первый игровой экран UI:
инвентарь игрока (E), открытый поверх одного и того же disposable мира в
оригинальном клиенте и в Rust viewer. HUD, пауза, options, crafting table,
furnace и chest в эту карточку не входят (§10).

Политика v1 и её fixture не меняются: v2 — отдельный immutable файл.

## 2. Область

- Профили: `1280x720/GUI3` (обязательный) и `854x480/GUI1` (обязательный
  после A01; без A01 — BLOCKED, см. §4).
- Пары: `inventory_frame` (native) ↔ `inventory.png` (Rust smoke).
- Один disposable мир из нового fixture `tests/fixtures/ui_parity/ui_saves.json`:
  5×5 spawn-центрированных чанков, каменная площадка под spawn, закреплённый
  Player NBT (Pos, Rotation 0/0, Health 20, четыре count=1 стека).
- Сравниваются только закреплённые UI-регионы панели инвентаря; мир вокруг
  панели, модель игрока и надпись «Crafting» в области сравнения не входят.

## 3. Native reference

Закреплённый клиент: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

Экран инвентаря: `ue` (GuiInventory) extends `id` (GuiContainer).

- `id.a(IIF)` вызывает `da.i()` → `da.a(0)`: при существующем мире тёмный
  градиент `0xC0101010..0xD0101010` на весь экран, затем панель
  `((c-a)/2, (d-i)/2)`; `a=176`, `i=166` (Java int division).
- `ue.a(F)` рисует `/gui/inventory.png` 176×166 в origin, затем модель
  игрока: `glTranslatef(x+51, y+75, 50)`, `glScalef(-30,-30,-30)`,
  `glRotatef(180, 0, 1, 0)` и наклон по курсору.
- `ue.k()` рисует «Crafting» в `(86, 16)` цветом `4210752`.
- Слоты панели (от origin; main/hotbar — fixture
  `tests/fixtures/inventory_ui/audit.json`, armor/crafting — native-derived
  layout в `inventory_screen.rs`): armor `(8, 8+18*i)` 16×16, i=0..3;
  crafting grid `(88,26) (106,26) (88,44) (106,44)`; result `(144,36)`;
  main 3×9 `(8+18*c, 84+18*r)`; hotbar `(8+18*c, 142)`.
- Клавиша E — default `key.inventory`; Escape закрывает (`da.a(char,int)`),
  E не закрывает (`tests/fixtures/inventory_ui/audit.json` behavior).

Модель игрока и «Crafting» не реализованы в Rust. Поэтому они не маскируются
эвристикой, а просто не попадают ни в один регион сравнения (§5).

## 4. Предусловия и текущие блокеры

1. **GUI scale в игре.** Rust рисует HUD/инвентарь с `hud::gui_scale(w,h)`
   (auto), настройка `guiScale` из options.txt в игре игнорируется
   (`crates/beta-viewer/src/hud.rs:595`, вызовы в `main.rs`). Auto-масштаб:
   854×480 → 2 (native GUI1 = 1), 1280×720 → 3 (native GUI3 = 3),
   1024×768 → 3 (native GUI2 = 2). То есть сегодня парным является только
   1280×720/GUI3. A01 добавляет `hud::gui_scale_with_setting` и прокидывает
   закреплённую настройку в `App`.
2. **Размер игрового окна.** `App::init` создаёт окно 1280×720 жёстко
   (`main.rs:5597`). C01 в `viewer_smoke.py` ресайзит игровое окно до профиля
   через XMoveResizeWindow (как native harness), без изменения Rust default.
3. **Мир для входа.** Нужен launchable мир: 25 spawn-центрированных чанков и
   Player NBT, который читают оба клиента (`world_select::snapshot`,
   `saved_player`). Fixture генерируется в C01; SHA `level.dat` и регионов
   пинятся до запуска.
4. **Один и тот же мир.** Native и Rust получают два disposable Prism-дома,
   сгенерированных из одного fixture; SHA до запуска равны. Native может
   переписать мир, Rust-дом после прогона обязан остаться байт-идентичным.

## 5. Pixel policy v2 (фиксируется ДО оценки)

v1 (`tests/fixtures/menu_parity/pixel_policy.json`, SHA-256
`4a3f42602966f5171b2017ce2fb12acef4f5a0ef0ed8224907c26d89f6b020de`) остаётся
меню-политикой и не редактируется. v2 добавляет:

- `evaluation_area.mode = "region_union"`: global metrics считаются только по
  объединению регионов экрана; всё остальное — `excluded`, с явным счётчиком.
  Это сохраняет v1-метрики (exact_fraction, MAE, p99, residual, components)
  без изменения их формул.
- `screens.<name>`: native frame key, rust capture stem, список регионов,
  маски.
- Маски v2 типизированы: `explicit_logical_rect` (сейчас не нужна) и
  `atlas_alpha_zero` (для HUD, следующая карточка; маска строится offline из
  закреплённого атласа в pinned fixture).

Регионы инвентаря (panel-relative logical, 176×166):

| регион | rect | что доказывает |
| --- | --- | --- |
| `inventory.chrome.top` | `[2,0,171,8]` | origin/scale панели |
| `inventory.chrome.bottom` | `[2,160,171,4]` | нижняя граница |
| `inventory.chrome.left` | `[0,8,8,152]` | левая рамка/armor-колонка |
| `inventory.chrome.right` | `[168,8,8,152]` | правая рамка |
| `inventory.armor` | `[8,8,16,70]` | 4 armor-слота |
| `inventory.crafting_grid` | `[88,26,36,36]` | 2×2 сетка |
| `inventory.crafting_result` | `[144,36,16,16]` | result-слот |
| `inventory.main_slots` | `[8,84,162,76]` | 27 main + 9 hotbar, item icons |

`inventory.png` непрозрачна в панели, кроме 18 texel на скруглённых углах
(`(0..1,0..1)`, `(173..175,0..2)`, `(0..2,163..165)`, `(174..175,163..165)`);
поэтому chrome-регионы начинаются с x=2 / заканчиваются y=163 и не включают
углы. Union = 19 468 logical px (175 212 physical при GUI3, 19 468 при GUI1).
Исключены: модель игрока (`x≈26..76, y≈8..80`), «Crafting» (`86,16`), тёмный
фон вокруг панели. `min_compared_pixels = 15000`.

Проект policy v2 (финальный SHA пинится в C01):

```json
{
  "schema_version": 2,
  "scope": "in-game inventory screen (E) at pinned profiles; MENU-PARITY pixel policy v1 remains the menu/world-list policy",
  "extends_v1": {
    "path": "tests/fixtures/menu_parity/pixel_policy.json",
    "sha256": "4a3f42602966f5171b2017ce2fb12acef4f5a0ef0ed8224907c26d89f6b020de"
  },
  "capture_constraints": {
    "locale": "en_US",
    "timezone": "UTC",
    "pointer": [0, 0],
    "same_pinned_jar_sha256": "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c",
    "save_fixture": "tests/fixtures/ui_parity/ui_saves.json",
    "save_fixture_sha256": "<PINNED_IN_C01>",
    "profiles": [[1280, 720, 3], [854, 480, 1]],
    "window_position": [0, 0],
    "ingame_gui_scale": "native qq(kv guiScale, display) must equal profile gui_scale"
  },
  "evaluation_area": {
    "mode": "region_union",
    "note": "global metrics count only pixels inside the named screen regions; excluded pixels are reported per frame",
    "min_compared_pixels": 15000
  },
  "masks": {
    "detected": [],
    "explicit": [],
    "future_types": ["explicit_logical_rect", "atlas_alpha_zero"]
  },
  "screens": {
    "inventory": {
      "native_frame": "inventory_frame",
      "rust_capture": "inventory",
      "regions": [
        "inventory.chrome.top", "inventory.chrome.bottom",
        "inventory.chrome.left", "inventory.chrome.right",
        "inventory.armor", "inventory.crafting_grid",
        "inventory.crafting_result", "inventory.main_slots"
      ],
      "masks": [],
      "stability": "two consecutive captures byte-identical inside the region union; full-frame equality is not required because the world behind the panel may animate"
    }
  },
  "structural": {
    "logical_rects": "must equal native fixture exactly (0 px)",
    "text_baselines": "not evaluated in this version (no font text in the compared regions)",
    "source": "Rust vertex dump + inventory_ui/client_ui fixtures, not pixels"
  },
  "global": {
    "dimensions": "exact",
    "exact_fraction_min": 0.999,
    "mean_absolute_error_max": 0.05,
    "p99_channel_delta_max": 8,
    "max_channel_delta": 64,
    "pixels_over_delta_8_max": 8,
    "component_over_delta_8_max_px": 2
  },
  "regions": {
    "exact_fraction_min": 0.99,
    "centroid_shift_px_max": 0.25,
    "named": [
      "inventory.chrome.top", "inventory.chrome.bottom",
      "inventory.chrome.left", "inventory.chrome.right",
      "inventory.armor", "inventory.crafting_grid",
      "inventory.crafting_result", "inventory.main_slots"
    ]
  },
  "report_required": ["policy_sha256", "jar_sha256", "frame_sha256",
    "save_fixture_sha256", "staged_level_dat_sha256", "mask_bboxes",
    "global_metrics", "region_metrics", "residual_pixels", "verdict"],
  "immutability": "policy hash recorded before evaluation; any change, including adding a screen, requires a new policy version and a fresh full run"
}
```

Обоснование допусков: те же пороги, что v1, потому что панель и иконки
рисуются из тех же атласов теми же целочисленными координатами; ослаблять
их заранее нельзя. Если первый прогон даст систематические residuals, это
FAIL и Rust-follow-up, а не правка политики.

## 6. Fixture мира

`tests/fixtures/ui_parity/ui_saves.json` (schema 1, все поля целые числа):

```json
{
  "schema_version": 1,
  "world": {
    "directory": "ui-parity",
    "level_name": "UI Parity",
    "version": 19132,
    "random_seed": 1234567,
    "last_played": 0,
    "size_on_disk": 0,
    "spawn": [8, 65, 8],
    "player": {
      "Pos": [8.5, 66.62, 8.5],
      "Rotation": [0.0, 0.0],
      "Health": 20,
      "Inventory": [
        {"Slot": 1,  "id": 280, "Count": 1, "Damage": 0},
        {"Slot": 9,  "id": 260, "Count": 1, "Damage": 0},
        {"Slot": 20, "id": 263, "Count": 1, "Damage": 0},
        {"Slot": 35, "id": 265, "Count": 1, "Damage": 0}
      ]
    },
    "platform": {"block_id": 1, "y": 64, "min_local": [3, 3], "max_local": [13, 13]}
  },
  "region_generation": {"chunks": "5x5 spawn-centered", "terrain_populated": true}
}
```

- `Pos.y = feet 65.0 + 1.62` (native `sn.d(nu)` пишет ySize; Rust
  `position_from_player` вычитает 1.62).
- Площадка: камень в чанке (0,0), beta index `x*2048 + z*128 + y`.
- Стеки count=1: текст количества не рисуется ни native, ни Rust; damage 0 —
  нет полоски прочности. Это откладывает font-count parity.
- Selected hotbar slot 0 пуст: модель игрока не держит предмет (held item
  выходит за bbox руки и мог бы задеть регионы). Стек в слоте 1 всё равно
  покрывает hotbar-ряд панели.
- level.dat пишется тем же минимальным NBT-набором, что parity fixture
  MENU-PARITY, плюс compound Player; итоговый SHA пинится в C01.

## 7. Capture protocol

Общие требования: `TZ=UTC`, JVM `-Duser.language=en -Duser.country=US`,
окно в (0,0) точного размера профиля, указатель в (0,0) перед каждым кадром,
никаких EBADF в логе, два одинаковых кадра в region union. Оба клиента
читают один и тот же fixture-мир (одинаковые SHA `level.dat`/регионов) и
один и тот же `guiScale` профиля; это проверяется в manifest/report, а не
предполагается.

Native (`native_world_frame_capture.py`, расширенный):

1. Сгенерировать disposable runtime из fixture, записать `guiScale:<profile>`;
   тем же генератором (`--emit-prism`) собрать `rust-prism` с теми же
   `saves`/`options.txt` и записать SHA обоих домов.
2. Запустить pinned Java 8/JAR/LWJGL, дождаться окна, выставить размер.
3. Pointer (0,0); дождаться готового меню (mean < 0.5).
4. Singleplayer → строка мира → Play (координаты из `gui_to_physical`, не
   хардкод 854×480).
5. Ждать HUD: регион hotbar совпадает с texels `gui.png` ≥95 % непрозрачных
   texel-позиций; кадр `hud.png` сохраняется как readiness evidence (не пара).
6. Pointer (0,0); нажать E; ждать, пока chrome-регионы совпадут с
   `inventory.png`; сохранить `inventory-1.png`, через 0.5 s
   `inventory-2.png`; проверить равенство в region union.
7. Escape; проверить, что hotbar снова виден и панель исчезла.
8. Терминировать клиент, проверить лог на EBADF, записать manifest.

Rust (`viewer_smoke.py`, расширенный `--in-game-screen inventory`):

1. Тот же Prism fixture; `BETA_MENU_WINDOW_SIZE`/`BETA_MENU_GUI_SCALE` профиля.
2. Main menu → Singleplayer → строка → Play (`--enter-world` flow).
3. Дождаться игрового окна, ресайз до профиля, pointer (0,0).
4. Ждать стабильный HUD: два кадра равны в hotbar-регионе (hotbar-frame
   непрозрачен); hearts/crosshair в readiness не входят; `hud.png`.
5. Нажать E; ждать стабильную панель (chrome-регионы); `inventory.png` дважды.
6. Записать `game_window_size`, `ingame_gui_scale`, `logical_size`,
   `captures`, `actions`, `environment`; завершить процесс.

`viewer_smoke` получает XTest key press и `--client-jar` (default
`../.local/minecraft/client-b1.7.3.jar`) для atlas-readiness.

## 8. Work packages

| id | owner | files | result |
| --- | --- | --- | --- |
| `UI-PIXEL-PARITY-001-C01` | Codex | `tools/oracle/menu_pixel_parity.py`, `tools/oracle/native_world_frame_capture.py`, `tools/viewer_smoke.py`, `tests/fixtures/ui_parity/{pixel_policy_v2.json,ui_saves.json}`, `tests/python/test_menu_pixel_parity.py`, `test_viewer_smoke.py`, `test_native_ui_capture.py` | v2 validator + region_union + inventory regions; native/Rust inventory capture; fixture; unit и negative-control тесты; два одинаковых native/Rust прогона |
| `UI-PIXEL-PARITY-001-A01` | Rust executor | `crates/beta-viewer/src/hud.rs`, `main.rs`, unit-тесты | in-game GUI scale из закреплённой настройки (`gui_scale_with_setting`), настройка прокинута в `App`; auto-поведение сохранено |
| `UI-PIXEL-PARITY-001-C02` | Codex | `docs/handoffs/codex.md`, `docs/tasks/status/codex.json`, artifacts | paired run GUI3 (+GUI1 после A01), pixel report, verdict, handoff |

Зависимости: C01 → C02 для GUI3; A01 → C02 для GUI1. Без A01 C02 закрывает
только GUI3 и явно фиксирует GUI1 как BLOCKED с auto=2.

## 9. Команды

```sh
# native, GUI3
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py \
  --profile 1280x720-gui3 \
  --save-fixture tests/fixtures/ui_parity/ui_saves.json \
  --screen inventory \
  --runtime artifacts/ui-pixel-parity/gui3/native-runtime \
  --output artifacts/ui-pixel-parity/gui3/native

# Rust, GUI3
mkdir -p artifacts/ui-pixel-parity/work/gui3/config
cat > artifacts/ui-pixel-parity/work/gui3/config/local.toml <<'EOF'
[paths]
client_jar = "/home/andrew/173st/.local/minecraft/client-b1.7.3.jar"
prism_instance = "/home/andrew/173st/codex/artifacts/ui-pixel-parity/gui3/rust-prism"
EOF
cd artifacts/ui-pixel-parity/work/gui3
env -u WAYLAND_DISPLAY BETA_MENU_WINDOW_SIZE=1280x720 BETA_MENU_GUI_SCALE=3 \
  xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 /home/andrew/173st/codex/tools/viewer_smoke.py \
  --binary /home/andrew/173st/codex/target/debug/beta-viewer \
  --in-game-screen inventory --output rust

# paired
python3 tools/oracle/menu_pixel_parity.py \
  --native artifacts/ui-pixel-parity/gui3/native/manifest.json \
  --rust artifacts/ui-pixel-parity/work/gui3/rust/report.json \
  --policy tests/fixtures/ui_parity/pixel_policy_v2.json \
  --screen inventory \
  --report artifacts/ui-pixel-parity/gui3/pixel-report.json

# GUI1 после A01: те же команды с 854x480-gui1 / BETA_MENU_GUI_SCALE=1
```

## 10. Acceptance criteria

1. v1 policy SHA и v1 unit-тесты не изменились; v2 fixture SHA запинен в
   `test_menu_pixel_parity`; любая мутация v2 отвергается.
2. Negative control: сдвиг инвентаря на 1 logical px внутри региона → FAIL;
   изменение мира вне region union → PASS.
3. Native manifest GUI3/GUI1: `actual_viewport_window` равен профилю, нет
   EBADF, два inventory-кадра равны в region union, HUD readiness записан,
   `level.dat`/region SHA до запуска записаны.
4. Rust report GUI3/GUI1: `game_window_size` равен профилю,
   `ingame_gui_scale` равен профилю (GUI1 — после A01), два кадра стабильны,
   Rust Prism-дом после прогона байт-идентичен.
5. Paired v2 report: `verdict == PASS` на GUI3; на GUI1 после A01. Residual
   pixels перечислены; маски и excluded pixels записаны.
6. `python3 -m unittest tests.python.test_menu_pixel_parity
   tests.python.test_viewer_smoke tests.python.test_native_ui_capture -v`,
   `cargo test --locked --offline -p beta-viewer --all-targets`,
   `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`,
   `cargo fmt --all -- --check`, `python3 tools/check.py`, `git diff --check` → PASS.

## 11. Ограничения

- Сравнивается только инвентарь; HUD, пауза, options, crafting table,
  furnace и chest не заявляются.
- Модель игрока и надпись «Crafting» не сравниваются: Rust их не рисует.
- Font text (counts >1, title, tooltip) не сравнивается: стеков count=1 в fixture.
- Стеки только flat item sprites; block cube lighting parity откладывается.
- Мир за панелью намеренно исключён из region union: рендер мира не является
  предметом этой карточки.
- GUI1 парный только после A01; без A01 auto=2 против native GUI1.
- Покрыты только en_US, закреплённые профили и один fixture-мир.

## 12. Владение и пересечения

| карточка | пересечение | разделение |
| --- | --- | --- |
| `MENU-PARITY-001` | `menu_pixel_parity.py`, v1 policy | v1 fixture/константы не трогать; v2 — отдельный файл; правки tool последовательные |
| `CLIENT-UI-001` | in-game guiScale, pause/options | A01 берёт только scale; pause/options остаются CLIENT-UI-001 |
| `HUD-001` | hotbar/hearts/crosshair layout | HUD parity — отдельная `UI-PIXEL-PARITY-002` с alpha-mask |
| `INVENTORY-UI-001` | panel/slots | переиспользовать fixture как structural source |
| `PRESENT-005` | chest/furnace/crafting screens | не входят; chest Rust не подключён |

## 13. Per-screen feasibility (для планирования следующих карточек)

| экран | native drive | Rust drive | сравнение | вердикт | оценка |
| --- | --- | --- | --- | --- | --- |
| main menu | готово | готово | v1 | DONE | — |
| world list | готово | готово | v1 | DONE | — |
| inventory (E) | enter world → E | `--enter-world` → E | region union панели | ЭТА КАРТОЧКА, exact ожидается | M |
| HUD | in world | `--enter-world` | hotbar-frame непрозрачен; selection frame, hearts и crosshair требуют atlas-alpha mask | feasible после v2.1 | S–M |
| pause (Esc) | in world → Esc (`oz`) | Rust pause отсутствует | кнопки `oz` + text | BLOCKED на Rust | M после |
| options | main menu → Options (`co`) | Rust options отсутствует | dirt + widgets + text | BLOCKED на Rust; потом tolerance | M–L |
| crafting table | block под spawn → pitch 90 → RMB | то же | панель + title text | feasible | M–L |
| furnace | то же, пустая печь | то же | панель + статичные индикаторы + text | feasible | L |
| chest | chest tile entity в save → RMB | chest UI не подключён в main | панель + title | BLOCKED | XL |
| chat/debug/tooltip | world-dependent | world-dependent | — | BLOCKED | — |
