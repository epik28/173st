# MENU-PARITY-001-CLOSE — закрытие C01/C02 (DRAFT)

Статус: черновик амендмента к `docs/tasks/MENU-PARITY-001.md`. Не коммитить в
`codex/verification` без отдельного worktree и решения координатора.
Владельцы: Codex — C01/C02, `tools/oracle/`, `tests/python/`, fixtures;
agy (A01-followup) — `crates/beta-viewer/src/`.
Дата черновика: 2026-12-13.

## 1. Почему C01 открыт, а C02 pending

Доказанная база:

- `python3 tools/oracle/menu_parity_audit.py` → PASS: закреплены JAR
  `af1fa04b…db4c`, 13 классов, ресурсы, 9 native scaled-resolution кейсов,
  256 derived glyph metrics.
- `tools/oracle/menu_save_list_audit.py` → PASS: native `hi`/`vb` список
  синтетических metadata-only миров: conversion flag, fallback,
  отбрасывание невалидного каталога.
- Native GUI-кадры main menu и пустого Select World сняты для
  854×480/GUI 1 и 1280×720/GUI 3 и визуально подтверждены координатором.
- Rust уже рисует native tiled background с tint `0x404040`, оба logo quad,
  splash (с date override), кнопки, версию/копирайт, 36-px строки, selection
  outline и button grid.

Свежая paired-проверка, выполненная при подготовке этого черновика
(`xvfb-run`, пустой disposable Prism-инстанс, `BETA_MENU_WINDOW_SIZE=854x480`,
`BETA_MENU_GUI_SCALE=1`, splash маскируется):

| Пара | Результат |
| --- | --- |
| main menu, 854×480/GUI 1 | 99,9995 % пикселей точно равны; MAE 0,0002; всего 2 отличающихся пикселя — (851,476) и (851,477), delta 33–48, тень копирайта |
| empty world list, 854×480/GUI 1 | заголовок и 4 из 5 кнопок точно равны; список темнее в native из-за overlay `0x202020`; кнопка Create в native enabled, в Rust disabled |

При 1280×720/GUI 3 обнаружена конкретная причина крупного расхождения:
Rust использует `f32`-половины (`width as f32 / 2.0`), а native Java режет int
(`c / 2`). Для 427×240 это даёт сдвиг 0,5 logical = 1,5 physical px: левая
граница кнопки Singleplayer в native начинается с x=339 (3 чёрных px), в Rust
с x≈340 (4 чёрных px). Это не GPU-шум, а арифметика координат.

Дополнительно `tools/viewer_smoke.py` на 1280×720/GUI 3 сохранил как
`world-list.png` кадр, побайтно равный main menu вне splash: readiness
проверяет только «не чёрный кадр», а не смену страницы. То есть текущий
smoke-PASS не доказывает захват списка на этом профиле.

## 2. Что осталось до закрытия

### 2.1 Codex (M1–M5 — C01; M6–M9 — C02 после Rust-фиксов)

| ID | Работа | Приоритет |
| --- | --- | --- |
| M1 | Исправить `EXPECTED_LAYOUT` в `tools/oracle/menu_parity_audit.py` на фактический bytecode: `da.b` рисует ОДИН quad с UV `width/32,height/32` и GL repeat, а не «32-px плитки»; `lg` рисует overlay списка с tint `0x202020` и UV `x/32,(y+scroll)/32`; позиции — Java int division; `mg` рисует текст слева `c/2-106` в строках `y+1/y+12/y+22`; Create всегда enabled; row hitbox `c/2±110` с учётом scroll. Добавить `mg` snippets в `EVIDENCE` и mutation-тесты. | P0 |
| M2 | Новый fixture `tests/fixtures/menu_parity/parity_saves.json` + генератор регионов: те же 4 metadata-кейса, но у каждого мира есть валидный `region/r.0.0.mcr` с 25 spawn-центрированными чанками (spawn в (8,64,8)), чтобы Rust считал мир launchable. `synthetic_saves.json` не менять. | P0 |
| M3 | Native capture с `--save-set parity`: initial list, hover, selected row, Return (no-op), Cancel, Escape, double-click/Play (отдельный bounded сценарий с timeout), resize-профиль 1024×768/GUI 2. Зафиксировать `TZ=UTC` и JVM locale `-Duser.language=en -Duser.country=US`; указатель в (0,0) перед main. Требовать все ожидаемые строки и отсутствие `Bad file descriptor` в логе; иначе кадр rejected и перезапуск. | P0 |
| M4 | Scale-3 conversion row: закрыть как интермиттирующий native/JVM-сбой чтения metadata (EBADF), а не правило GUI scale; точная причина EBADF (вероятно double-close/fd reuse) может остаться native-ограничением. Доказательство: старые кадры 745d/9f85 содержат 2 строки (нет MenuConvert), новые 7811/1949 — 3 строки при тех же 5 SHA-256 файлов; в старом `1280x720-gui3.log` есть `java.io.IOException: Bad file descriptor` в стеке `as.a → tq.b → hi.b → rq.l → rq.b → da.a → Minecraft.a → fu.a → da.a → da.f → da.e → Minecraft.k → Minecraft.run`. Правило: эталоном считается захват со всеми 3 строками и без EBADF; 2-row кадр — rejected. Сделать 3 чистых повтора и записать hash. Если EBADF повторится, фиксировать число fd через `/proc/<pid>/fd` и проверить варианты (заранее созданный `resources/`, другой `ulimit -n`) как эксперимент, не меняя pinned fixture. | P0 |
| M5 | Недоступные сохранения: native UI-эквивалента нет (`hi.b` отбрасывает невалидные каталоги). Явно зафиксировать в audit/manifest как limitation; проверять Rust safety-state отдельным Rust-тестом, не выдавать за native parity. | P0 |
| M6 | Ввести `tests/fixtures/menu_parity/pixel_policy.json` (раздел 3) и unittest, который отвергает изменение политики без новой версии. | P0 |
| M7 | Новый `tools/oracle/menu_pixel_parity.py`: вход native manifest + Rust report + policy; проверка размеров, масок, global/region метрик, residual pixels; JSON report с `policy_sha256` и verdict; negative-control тест на сдвиг/перекраску кадра. | P0 |
| M8 | `tools/viewer_smoke.py`: readiness после перехода — кадр должен отличаться от предыдущего и быть стабильным (два одинаковых capture подряд для неанимированного списка); сейчас scale-3 список не снят. | P0 |
| M9 | (Опционально) `native_menu_capture.py --verify` автоматически проверяет число строк по пиксельным band’ам и grep EBADF, чтобы не хранить вручную «2-row» кадры. | P1 |

### 2.2 Rust / A01-followup

| ID | Работа | Файлы/символы | Приоритет |
| --- | --- | --- | --- |
| R1 | Native int-арифметика: `center = (layout.width / 2) as f32`, `height/4`, все `x/2` для logo, splash anchor, кнопок, title, строк, outline, footer. `Layout::point` — целочисленное `mouseX*c/d`, как `da.f`, а не `physical/scale`. | `menu.rs`: `draw_main_menu`, `draw_splash`, `draw_world_list`, `Layout` | P0 |
| R2 | Overlay списка: quad `x=0..w, y=32..h-64` с tint `0x202020`, UV `x/32,(y+scroll)/32`, до строк. | `draw_world_list` | P0 |
| R3 | Short-list centering и row origin: `max_scroll = content-(viewport_h-4)`; если `<0`, Java `/=2` (trunc); `scroll = clamp(0..max, max)`; `row_top = 32+4-scroll`. Хранить scroll как float (native `m`), а не только `first_visible`. Использовать для draw и hit-test; row hitbox `x∈[w/2-110,w/2+110]`, `y = (mouse_y - 32 - scroll + 4) / 36`. | `Layout::row_at`, `draw_world_list`, `main.rs` scroll | P0 |
| R4 | Native row text: слева `w/2-106`; name white `y+1` (fallback `World N`); summary gray `y+12` = `folder (date, X MB)` с Java int-формулой размера и en_US MEDIUM датой в закреплённой TZ; conversion line gray `y+22` = `Must be converted! ` при version != 19132. Добавить в `WorldEntry` `size_on_disk`, `version` (conversion). | `world_select.rs`: `WorldEntry`, `discover`; `menu.rs`: `draw_world_list` | P0 |
| R4b | Fallback `level.dat_old`, как в native `tq.b`: если primary `level.dat` не читается/не парсится, читать `level.dat_old`; пинить фактически использованный файл. Сейчас Rust показывает `Malformed world` для MenuFallback, native — валидную строку Backup. | `world_select.rs`: `discover` | P0 |
| R5 | Состояния кнопок: Create всегда enabled; Rename/Delete enabled при валидном выборе. Действия не реализовывать под видом parity: либо отдельные задачи, либо явное отклонение. | `draw_world_list` | P0 |
| R6 | Клавиатура: native main menu обрабатывает только мышь; Enter/стрелки ничего не делают, Escape вызывает `Minecraft.a(null)` → та же fu, без выхода. Native `rq` не обрабатывает Enter/ArrowUp/Down, Escape возвращает в main. Rust: Enter открывает список/активирует мир, стрелки меняют выбор, Escape на main завершает приложение. Решить: убрать для строгого parity (переписать `viewer_smoke` на XTest-мышь для Singleplayer/Play/Cancel/Quit) или оставить как явно документированные отклонения с согласия пользователя. | `main.rs`: `Chooser::window_event` | P0 |
| R7 | Window title: native статичен `Minecraft Minecraft Beta 1.7.3`; Rust меняет на `Beta 1.7.3 — Select World` и обратно. Решить: привести к native и перейти на content-based readiness, либо документировать отклонение. | `main.rs`: `show_world_list`, `show_main_menu` | P1 |
| R8 | Scrollbar для переполнения списка (track/thumb по `lg`), верхний/нижний 4-px fade и native wheel-scroll. | `menu.rs`, `main.rs` | P1 |
| R9 | Splash: заменить `epoch_millis % len` на алгоритм `java.util.Random.nextInt` (seed от времени) для distribution parity. Точный splash всё равно недетерминирован и маскируется. | `menu.rs`: `choose_splash` | P2 |

### 2.3 Отдельные задачи (не входят в C02 без явного решения пользователя)

- `MENU-ACTIONS-001`: Options (`co`), Multiplayer (`lq`), Mods (`ft`) — кнопки
  сейчас presentation-only.
- `WORLD-ACTIONS-001`: Create/Rename/Delete миров (`fj`/`jk`/`qt`).
- Полный title panorama не требуется: Beta 1.7.3 main menu использует dirt
  background, что уже закреплено.

Если пользователь требует «полностью как оригинал» без исключений, C02
нельзя закрывать до реализации этих экранов; если достаточно presentation
parity main menu + world list, нужен явный амендмент с этими отклонениями.

## 3. Pixel policy v1 (фиксируется ДО оценки)

Политика — отдельный immutable fixture; её SHA-256 попадает в отчёт. Менять
её после первого прогона можно только новой версией и полным перезапуском.

```json
{
  "schema_version": 1,
  "scope": "menu/world-list client area only",
  "capture_constraints": {
    "locale": "en_US",
    "timezone": "UTC",
    "pointer": [0, 0],
    "same_pinned_jar_sha256": "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c",
    "profiles": [[854, 480, 1], [1280, 720, 3], [1024, 768, 2]]
  },
  "masks": {
    "splash": {
      "detect_rgb": {"r_min": 180, "g_min": 180, "b_max": 80},
      "rule": "union of per-frame yellow-text bboxes, expanded 6 px; bbox recorded"
    },
    "hover": "only explicitly named hover cases; exact button rect"
  },
  "structural": {
    "logical_rects": "must equal native fixture exactly (0 px)",
    "text_baselines": "exact",
    "source": "Rust vertex dump + menu_parity_audit fixture, not pixels"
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
    "named": ["title", "logo", "footer", "button.menu.singleplayer",
      "button.menu.multiplayer", "button.menu.mods", "button.menu.options",
      "button.menu.quit", "button.list.select", "button.list.rename",
      "button.list.delete", "button.list.create", "button.list.cancel",
      "row.<index>"]
  },
  "report_required": ["policy_sha256", "jar_sha256", "frame_sha256",
    "mask_bboxes", "global_metrics", "region_metrics", "residual_pixels",
    "verdict"],
  "immutability": "policy hash recorded before evaluation; change requires a new policy version and a fresh full run"
}
```

Обоснование: на 854×480/GUI 1 уже наблюдается 99,9995 % exact и MAE 0,0002,
поэтому допуски не ослабляют результат, а покрывают только краевую
растеризацию GPU (изолированные пиксели на границе quad). Splash исключён,
потому что native и Rust выбирают случайную строку и фазу независимо;
его anchor/rotation/scale/date проверяются unit-тестами, не пикселями.

## 4. Native oracle/capture

Существующие команды (проверены ранее, требуют X11 escalation и локального
Prism Java 8/LWJGL). Для воспроизводимости оба клиента запускаются с
`TZ=UTC`, а указатель перед main-кадром явно переводится в (0,0) (иначе
date override и row date зависят от хоста, а hover — от позиции курсора):

```sh
# empty list
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_menu_capture.py \
  --runtime artifacts/menu-parity-close/native-runtime \
  --output artifacts/menu-parity-close/native-frames

# synthetic metadata-only list
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_menu_capture.py \
  --runtime artifacts/menu-parity-close/synthetic-runtime \
  --output artifacts/menu-parity-close/synthetic-frames --save-set synthetic

# новый parity list (M2): миры с валидными регионами
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_menu_capture.py \
  --runtime artifacts/menu-parity-close/parity-runtime \
  --output artifacts/menu-parity-close/parity-frames --save-set parity
```

Требования к manifest: `actual_viewport_window` равен профилю; все ожидаемые
строки присутствуют (проверка по band’ам, M9); в логе нет
`Bad file descriptor`; кадры с разными SHA записаны; Play не нажимается,
кроме отдельного сценария M3.

Rust-кадры (проверено; пустой disposable Prism):

```sh
mkdir -p /tmp/opencode/menu-parity-close/{config,prism/minecraft/saves,out-gui1,out-gui3}
cat > /tmp/opencode/menu-parity-close/config/local.toml <<'EOF'
[paths]
client_jar = "/home/andrew/173st/.local/minecraft/client-b1.7.3.jar"
prism_instance = "/tmp/opencode/menu-parity-close/prism"
EOF
printf 'guiScale:1\n' > /tmp/opencode/menu-parity-close/prism/minecraft/options.txt
cd /tmp/opencode/menu-parity-close
env -u WAYLAND_DISPLAY BETA_MENU_WINDOW_SIZE=854x480 BETA_MENU_GUI_SCALE=1 \
  xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 /home/andrew/173st/codex/tools/viewer_smoke.py \
  --binary /home/andrew/173st/codex/target/debug/beta-viewer --output out-gui1
```

Для paired parity `prism_instance` указывает на тот же disposable
`<native-runtime>/home/.minecraft`, чтобы список миров и `options.txt` были
идентичны; профили запускаются последовательно, не параллельно.

Paired-проверка (после M6/M7):

```sh
python3 tools/oracle/menu_pixel_parity.py \
  --native artifacts/menu-parity-close/native-frames/manifest.json \
  --rust artifacts/menu-parity-close/rust-gui1/report.json \
  --rust artifacts/menu-parity-close/rust-gui3/report.json \
  --policy tests/fixtures/menu_parity/pixel_policy.json \
  --report artifacts/menu-parity-close/pixel-report.json
```

## 5. Acceptance commands

```sh
python3 tools/oracle/menu_parity_audit.py
python3 tools/oracle/menu_save_list_audit.py
python3 -m unittest tests.python.test_menu_parity_audit \
  tests.python.test_menu_save_list_audit tests.python.test_viewer_smoke -v
cargo test --locked --offline -p beta-viewer --bin beta-viewer menu::tests
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

C02 закрывается только если: все M/R P0 закрыты или явно приняты; pixel
report PASS; negative control FAIL ожидаемо; в отчёте перечислены отклонения
(M5, R6/R7, отдельные задачи); пользователь/координатор подтвердил scope.
Запись `MENU-PARITY-001-C02` в `docs/tasks/status/codex.json` сейчас pending с
пустыми summary/checks; при приёмке она заполняется командами, SHA кадров,
policy hash и verdict, а `MENU-PARITY-001-C01` переводится в done только после
M1–M5.

## 6. File ownership для отдельного worktree

Codex worktree (`codex/menu-parity-close`):

- `tools/oracle/menu_parity_audit.py`, `tools/oracle/native_menu_capture.py`,
  `tools/oracle/menu_pixel_parity.py` (new), `tools/viewer_smoke.py`
- `tests/python/test_menu_parity_audit.py`,
  `tests/python/test_menu_save_list_audit.py`,
  `tests/python/test_viewer_smoke.py`
- `tests/fixtures/menu_parity/pixel_policy.json` (new),
  `tests/fixtures/menu_parity/parity_saves.json` (new)
- `docs/handoffs/codex.md`, `docs/tasks/status/codex.json`,
  `docs/tasks/MENU-PARITY-001.md` (по решению координатора)

Agy worktree (`agy/menu-parity-close`):

- `crates/beta-viewer/src/menu.rs`, `crates/beta-viewer/src/main.rs`,
  `crates/beta-viewer/src/world_select.rs` и unit-тесты в них.

Порядок: Codex C01 (M1–M5) → agy A01-followup (R1–R6) → Codex C02 (M6–M8,
paired run и report). Не редактировать чужие файлы и не переносить
незакоммиченные изменения между worktree.

## 7. Limitations / явные отклонения

- Splash случаен и анимирован; точное совпадение текста/фазы не заявляется,
  регион маскируется; поведение проверяется unit-тестами.
- Native не имеет unavailable-save UI; Rust safety-состояние (disabled rows,
  отказ от symlinked save dirs/region) — намеренное расширение, не native
  parity. Native `hi.b` следует за symlink и листит мир без проверки regions.
- Options/Multiplayer/Mods и Create/Rename/Delete миров не реализованы;
  без отдельных задач или амендмента полный parity невозможен.
- Если Enter оставлен (R6), это отклонение от native `rq`, а не parity.
- Если window title оставлен (R7), это отклонение.
- Applet-ветка `Minecraft.n=true` (одна Options-кнопка) не покрывается;
  нормальный standalone показывает Options+Quit.
- Покрыты только en_US и закреплённые профили; другие locale, fullscreen,
  звук и мир после Play вне pixel-сравнения.
- Допуски GPU фиксированы политикой; residual pixels обязаны быть перечислены
  в отчёте, а не скрыты маской.
