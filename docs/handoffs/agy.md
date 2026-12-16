# Отчёт Gemini / agy

## REDSTONE-RENDER-002-A01 (C01+A01) — neighbour-корпус redstone и проводка в реестр (эта сессия)

- Задача: `REDSTONE-RENDER-002` целиком (C01 oracle + A01 Rust; C02 не выполнялся).
  Worktree `/home/andrew/173st/redstone-render-a02`, ветка
  `agents/redstone-render-a02`, база `0529a9d`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не менялся (вне владения). `config/local.toml`
  присутствует; JAR только читался.
- **SHA коммита с кодом/тестами: `698f6057445a97f6b5190adc9ccba0e9d16aa941`**
  (`REDSTONE-RENDER-002: neighbour-rich corpus and redstone registry routes`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/REDSTONE-RENDER-002.md`,
  `docs/tasks/REDSTONE-RENDER-001.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/parity-testing.md`, `docs/handoffs/agy.md`.

### Файлы

- `tools/oracle/src/RedstoneRender002Oracle.java` (новый) — v2-захват
  `cv.b(uu,int,int,int)` на synthetic `xp`-proxy; сцены читаются из
  `input.tsv`; полные raw `nw.g` записи.
- `tests/fixtures/redstone_render_002/{input.tsv,native.tsv,audit.json,provenance.md}`
  — 232 сцены, 10212 вершин, два идентичных JVM-прогона в audit.
- `tools/oracle/redstone_render_corpus.py` (новый) — offline-проверка v1
  (через замороженный `tests/python/test_redstone_render_corpus.py`) и v2
  (`--v2`), live-захват `--v2 --live --write` с обязательным совпадением
  двух прогонов.
- `tests/python/test_redstone_render_002_corpus.py` (новый) — 14 тестов:
  строгий разбор, pins, мутации, live-тест под env.
- `crates/beta-view/src/redstone.rs` (аддитивно) — `NeighborBlock`,
  `RedstoneNeighbors`, `wire_connections`, `render_with_neighbors`,
  `WIRE_SOFT[16]`, delay-сдвиг повторителя, culling граничных квадов.
- `crates/beta-view/src/view/block_registry.rs` — metadata-домены/маршруты
  Redstone для 29/33/34/36/54/55/69/77/93/94; `MetadataDomain::from_mask`/
  `union`.
- `crates/beta-view/src/view/scene.rs` — только построение 6-осевого контекста
  соседей для Redstone-модели и вызов `render_with_neighbors`.
- `crates/beta-view/src/view/tests/registry.rs` —
  обновлённые домены + scene-тест контекста провода.
- `crates/beta-view/tests/redstone_002.rs` (новый) — побитовое воспроизведение
  всего v2-корпуса, mask-логика, неполный контекст, атомарные отказы.

### Отступление о владении (RedstoneRenderOracle.java)

`RedstoneRenderOracle.java` **не изменён**: принятый корпус
`redstone_render` пинит SHA этого исходника в `audit.json`
(`oracle_source_sha256`), поэтому любая правка файла нарушила бы требование
«accepted corpus must not change». v2-захват вынесен в отдельный
`RedstoneRender002Oracle.java` с тем же механизмом; v1-корпус и его оракул
побайтово прежние (проверено `git status`/`git diff`).

### Что сделано (C01)

- `input.tsv` — авторитетный список сцен: `name`, block, metadata и явные
  клетки соседей `SIDE=id:meta` (`N,E,S,W,U,D`; отсутствующая сторона = воздух;
  пол всегда задан явно `D=1:0`). Покрыто: провод 55 (все 16 soft-масок, все
  16 масок непрозрачных соседей, смешанные, повторители по/против направления,
  стекло, цвета по мете); lever 69 и button 77 (meta 0..6 и по одному
  непрозрачному соседу на каждую из 6 сторон для 1..6); повторители 93/94
  (meta 0..15 — направление и задержка, плюс непрозрачные соседи); поршни
  33/29 (0..5,8..13 и culling на все стороны для трёх ориентаций), головы
  34/36, сундук 54 (0..3, изоляция).
- Два независимых JVM-прогона совпали побайтово; JAR/19 классов закреплены
  SHA-256 в заголовке и audit.
- Провод: геометрия зависит только от soft-маски (сосед-провод или
  повторитель, смотрящий в эту сторону); непрозрачные соединения меняют
  только логическую маску `sm.e`, но не вершины. Это доказано всеми 16×2
  сценами и смешанными.

### Что сделано (A01)

- Маска провода вычисляется детерминированно: север/восток/юг/запад, для
  каждой стороны — провод 55, непрозрачный куб или повторитель 93/94 с
  `jj.b[meta & 3] == side` (нативные номера сторон: south 0, west 1, north 2,
  east 3).
- `render_with_neighbors` воспроизводит корпус: провод по `WIRE_SOFT[16]`
  с цветом `WIRE_COLORS[meta]` и белым overlay; повторители 93/94 по
  направлению `meta & 3` с delay-сдвигом `meta >> 2` (квады 4..8, 0.125 на
  шаг) и v-сдвигом для 94; culling граничных квадов против непрозрачного
  соседа для lever/button/piston/head (сундук, повторитель, провод и пустой
  moving piston 36 сохраняют снятую геометрию).
- `Scene::mesh` собирает контекст из загруженных чанков; незагруженный сосед
  = воздух (`Scene::block` уже так делает), паники нет.
- Реестр: 55/93/94 — `ALL`, 69/77 — `0..=6`, 34/36 — `0..=5`, 29/33 — `0..5 ∪
  8..13`, 54 остаётся `0..3`. Вне домена блок атомарно `Unsupported`
  (существующий guard до модели). Сундук 54 и moving piston 36 остаются
  подключёнными.

### Команды и результаты (все в `/home/andrew/173st/redstone-render-a02`)

```text
python3 tools/oracle/redstone_render_corpus.py --v2
  → PASS: 232 cases, 10212 vertices, native_sha256 7f027bbd…f06a8f2e
python3 tools/oracle/redstone_render_corpus.py        # v1 не изменился
  → PASS: 188 cases, 4362 vertices, native_sha256 de3ce33a…f5c76ecc
python3 -m unittest tests.python.test_redstone_render_002_corpus -v
  → OK (14 tests, 1 skipped: live-тест под env)
cargo test --locked --offline -p beta-view -p beta-viewer --all-targets
  → PASS, exit 0 (все targets ok, 0 failed; tests/redstone_002.rs 4 passed;
    tests/redstone.rs 3 passed; lib beta-view 101 passed; beta-viewer 366 passed
    / 3 ignored)
cargo clippy --locked --offline -p beta-view -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
## PRESENT-010 (C01 + A01) — dispenser GUI (`gq`/`sh`) audit и экран (эта сессия)

- Задача: `PRESENT-010`, назначение объединяет `PRESENT-010-C01` (native audit) и
  `PRESENT-010-A01` (Rust). C02 не выполнялся; Xvfb/GPU smoke не запускался.
  Worktree `/home/andrew/173st/present010-a01`, ветка `agents/present010-a01`,
  база `89fc711`. Модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся.
  `config/local.toml` присутствует; JAR только читался.
- Прочитаны целиком: `docs/tasks/PRESENT-010.md`, `docs/tasks/PRESENT-005.md`,
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/agy.md`; байткод `gq/sh/az/id/da/dw/gp/lw/ix/gs/iz/ob/dc/
  Minecraft/xq/sj/ji/ub` сверялся `javap -p -s -c` из закреплённого JAR.
- **SHA коммита с кодом/тестами/фикстурами: `db40ca0`**
  (`PRESENT-010: dispenser GUI native audit and screen`). Этот handoff
  фиксируется следующим коммитом; его SHA выводится из HEAD.
- Исходный мир/сохранение пользователя не открывались и не менялись: читался
  только client JAR; никакой записи в мир не было.

### Отступление о владении

Карточка/назначение называет `main.rs` «hotspot маршрутизации», `redstone_runtime.rs`
и «items atlas path». В этом дереве `main.rs` содержит только объявления модулей и
структуру `App`, а реальная проводка контейнерных экранов живёт в
`frame.rs`/`input.rs`/`interact.rs`/`scene_loader.rs`, атласы грузятся в
`hud.rs` и биндятся в `init.rs`/`gpu.rs`. Поэтому минимальные правки сделаны в
этих файлах-эквивалентах, по образцу уже принятого chest-пути; `redstone_runtime.rs`
менять не понадобилось — он уже публикует `dispenser_items`/`set_dispenser_items`.
`main.rs` изменён минимально: `mod dispenser_screen;`, поле `trap_atlas` и поле
`dispenser_screen`.

### Файлы

- `tools/oracle/src/DispenserGuiOracle.java` (новый) — headless-оракул: настоящие
  `sh`/`gq` над настоящими `az`/`ix`, реальные `dw.a(IIZLgs)` клики и
  `dw.a(Lgs)` закрытие; player-stub `gs` (Unsafe) записывает вызов `gs.a(iz)`.
- `tools/oracle/dispenser_gui_audit.py` (новый) — строгий verifier: JAR/class/
  resource-хеши, `javap` evidence и дескрипторы, два побайтово одинаковых JVM-прогона,
  строгий разбор `slots.tsv`/`layout.tsv`/`behavior.tsv`, пересчёт 45 слотов из
  байткода, сверка `audit.json`/`provenance.md`, `--write` только после двух
  идентичных прогонов.
- `tests/fixtures/dispenser_gui/{slots.tsv,layout.tsv,behavior.tsv,audit.json,
  provenance.md}` (новые) — только числовые/хешевые факты, без PNG/JAR.
- `tests/python/test_dispenser_gui_audit.py` (новый) — 36 тестов: пины, строгий
  парсинг и mutation-guards (заголовки, лишние/дублирующиеся/переставленные строки,
  неверные координаты/UV/якоря/стеки/сценарии, мутации audit.json и provenance,
  недетерминированный второй прогон, live round-trip).
- `crates/beta-viewer/src/dispenser_screen.rs` (новый) — layout 176x166,
  45 слотов, `DispenserView` (9 слотов + cursor, обычные/shift-клики, атомарные
  отказы), `DispenserScreen` (open/close/key/focus), вершины панели/предметов/
  прочности/cursor и 16 unit-тестов, включая replay `behavior.tsv`.
- `crates/beta-viewer/src/hud.rs` — `TRAP_SIZE`/`TRAP_SHA256`,
  `load_trap_atlas` и resource-тест (аддитивно).
- `crates/beta-viewer/src/main.rs` — `mod dispenser_screen;`, поля
  `trap_atlas` и `dispenser_screen` (минимум).
- `crates/beta-viewer/src/scene_loader.rs` — загрузка `trap_atlas` и инициализация
  поля (3 строки).
- `crates/beta-viewer/src/gpu.rs`, `init.rs` — новый `trap_bind` для
  `/gui/trap.png` (аддитивно, рядом с chest).
- `crates/beta-viewer/src/frame.rs` — отрисовка панели/предметов/cursor/
  прочности dispenser-экрана, guard'ы HUD/mining/controls (минимальные ветки).
- `crates/beta-viewer/src/input.rs` — mouse/key/scroll/focus-ветки и guard'ы
  (по образцу chest).
- `crates/beta-viewer/src/interact.rs` — открытие экрана из
  dispenser right-click/redstone-click (`dispenser_open_target`, release capture).
- этот handoff.

### C01 — что доказано нативной фикстурой

- `gq`/`sh`/`az` классы и `/gui/trap.png` (sha256 `077b4356…bf64a`, 2121 байт,
  256x256) закреплены хешами; JAR `af1fa04b…db4c`, размер 1465375.
- Панель: `gq` blit `/gui/trap.png` `(0,0,176,166)`; `xSize=176`, `iSize=166`,
  `allow_user_input=0`; заголовки `Dispenser` `(60,6)` (константа) и
  `Inventory` `(8,72)` (`i-96+2`, из `ix.c()`).
- Слоты `sh` (45): dispenser `0..8` `(62+18c,17+18r)`, player main `9..35`
  `(8+18c,84+18r)`, hotbar `36..44` `(8+18c,142)`; hitbox `id.a(gp,II)Z` —
  `[slot-1,slot+17)` 18x18.
- Поведение: `xq.a(...)` → `gs.a(az)` → `dc.a(az)` → `new gq(inventory,tile)` →
  `Minecraft.a(screen)`; close: `id.a(CI)` (Escape/инвентарь) → `dc.r()` →
  `gs.r()` + `Minecraft.a(null)` → `id.h()` → `ob.a(windowId,player)` →
  `dw.a(gs)`: cursor через `ix.i()`, вызов `gs.a(iz)` (нативный drop в мир) и
  `ix.b(null)`.
- `az.c()` = `Trap` (имя тайла), `az.a()` = 9; `sh.b(gs)` = `az.a_(gs)`
  (пин байткодом: distance-проверке нужен мир).
- 10 behavior-сценариев нативно исполнены: left/right move, split, merge до 64,
  swap, full stack, tool damage, slot mapping `9→9`/`36→0`, outside `-999`
  drop, close drop.

### A01 — что сделано

- Экран реализован по принятому container-паттерну: layout/слоты из C01,
  panel-V вершины одним blit'ом `/gui/trap.png`, иконки/счётчики/прочность/cursor
  через существующие `inventory_screen` helpers; неподдержанные identity не
  подменяются.
- 9 слотов диспенсера живут в in-memory side table redstone-runtime
  (`dispenser_items`), открытие читает её, закрытие/focus-loss коммитит обратно.
- Клики: обычные (left/right, split, merge, swap) и shift-transfer между
  инвентарём игрока и 9 слотами. Невалидный индекс/стек отклоняется атомарно:
  состояние view и инвентаря не меняется.
- Закрытие: cursor возвращается в инвентарь через `Inventory::insert`;
  при полном инвентаре экран остаётся открытым с cursor (no-loss policy;
  нативный drop в мир явно не заявляется).
- Открытие: right-click по блоку 23 через принятый redstone-click path
  (`outcome.handled`), с release capture; закрытие по E/Escape возвращает
  capture как chest-путь.

### Команды и результаты (все в `/home/andrew/173st/present010-a01`)

```text
python3 tools/oracle/dispenser_gui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS, exit 0 (45 slots, 4 layout rows, 10 behavior scenarios, два
    идентичных JVM-прогона; slots.tsv cf23b831…9acf5, layout.tsv e543b67c…07aad2,
    behavior.tsv 425d34b2…38bc75, audit.json e6e0af94…7ff2)
python3 -m unittest tests.python.test_dispenser_gui_audit -v
  → PASS: Ran 36 tests … OK
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (lib 210 passed / 0 failed; bin 384 passed / 0 failed /
    3 ignored, включая 16 dispenser_screen тестов; все integration/example
    targets ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
python3 tools/check.py
  → PASS, exit 0 («Workspace checks passed»; python discover 938 tests,
    OK (skipped=62); workspace check/clippy/test/doc все ok)
git diff --check
  → PASS, exit 0
```

`python3 tools/check.py` запускался до коммита: единственная ошибка
`test_crafting_runner…` — «comparison is not bound to a clean committed Rust
revision» из-за грязного дерева; после коммита повторён на чистом дереве (см.
итог ниже).

### Что доказано

- Все 232 сцены v2 воспроизводятся Rust-моделью побитово (позиции, UV,
  цвет): 10212 вершин, 0 расхождений.
- v1-корпус не изменился и по-прежнему проходит.
- Маска провода и culling проверены сценами с реальными соседями, а не только
  изолированным блоком.
- Metadata-домены реестра совпадают с доказанными состояниями; вне домена —
  атомарно `Unsupported`.

### Ограничения

- Только геометрия/атрибуты вершин: без GPU/pixel parity, redstone-динамики,
  питания, звука и item-иконок.
- Сцены v2 — один блок в origin с явными соседями; произвольные комбинации вне
  корпуса не заявлены (недоказанные состояния остаются `Unsupported`).
- Culling сундука против непрозрачных соседей не моделируется: нативный
  chest-renderer при отсечении фронтальной/боковых граней сдвигает UV
  остальных, корпус это не пинит; сундук остаётся на принятой изоляции.
- Один origin, fixed brightness 1.0, Linux/amd64, JDK 17.

### Следующий шаг

C02: принять `698f6057445a97f6b5190adc9ccba0e9d16aa941` и этот handoff,
повторить `--v2`, unittest, `cargo test -p beta-view -p beta-viewer
--all-targets`, clippy, fmt, `python3 tools/check.py`, `git diff --check` на
чистом дереве и сверить неизменность v1-корпуса.
### Ограничения

- Нет GPU/pixel proof: dispenser-экран не снимался под Xvfb; проверены unit-тесты,
  отрисовка вершин и компиляция. Численная проверка layout/состояний, не пиксельная.
- Нет world tile entity: 9 слотов диспенсера живут только в памяти redstone-runtime
  и теряются при выходе; сохранение мира не меняется.
- Нативный close дропает cursor в мир; viewer возвращает его в инвентарь или
  оставляет экран открытым при полном инвентаре. Это принятая no-loss policy,
  а не нативное поведение.
- Заголовки `Dispenser`/`Inventory`, hover-highlight, tooltips и тёмный градиент
  не рисуются (нет container-текст-рендерера).
- Shift-transfer порядок упрощён до «merge, затем первый пустой» (main 9..35,
  затем hotbar 0..8); точный нативный двухпроходный порядок с main/hotbar swap
  не заявляется. Shift с cursor отклоняется.
- `sh.b(gs)` закреплён только байткодом: distance-проверка требует мир, который
  headless-оракул не создаёт.
- Проверялся только закреплённый client JAR, Linux/amd64, JDK 17.
- `docs/tasks/status/agy.json` не обновлялся: файл вне владения A01.

### Следующий шаг

C02 (координатор): принять `db40ca0` и этот handoff, повторить
`python3 tools/oracle/dispenser_gui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`,
`python3 -m unittest tests.python.test_dispenser_gui_audit -v`,
`cargo test --locked --offline -p beta-viewer --all-targets`,
`cargo clippy … -D warnings`, `cargo fmt --all -- --check`,
`python3 tools/check.py`, `git diff --check`; при наличии мира с диспенсером и
Xvfb — smoke: открыть экран right-click'ом, перенести стек, закрыть с cursor.

## WORLDGEN-EXT-001-A01 — LargeBiomes (`ay`/`jd`) в beta-core и ext-режим probe (эта сессия)

- Задача: `WORLDGEN-EXT-001-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/worldgen-ext-a02`, ветка `agents/worldgen-ext-a02`.
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `WORLDGEN-EXT-001-C01` принята и не переоткрывалась: корпус
  `tests/fixtures/worldgen_ext/` не изменялся (`native.tsv` SHA-256
  `2653265e6d24d42df32d2cf4bbd4069d5eb850d249ebbc4f1cc59ff5be39df32`,
  30 кейсов). Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не менялся (вне владения). `config/local.toml`
  присутствует; JAR только читался (`javap`/`unzip` во временный каталог).
- **SHA коммита с кодом/тестами: `4c81424b2533e22b0ebc7d58b767413a73d23df9`**
  (`WORLDGEN-EXT-001-A01: LargeBiomes jd generator and ext probe mode`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны: `docs/tasks/WORLDGEN-EXT-001.md` целиком, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, релевантные записи
  `docs/handoffs/agy.md` (включая `WORLDGEN-001-A01`) и handoff
  `WORLDGEN-EXT-001-C01` в `docs/handoffs/codex.md`; нативная семантика
  дополнительно сверена по байткоду закреплённого JAR (`jd`, `ay`, `xv`, `xa`,
  `hd`, `kd`, `uu`).

### Файлы

- `crates/beta-core/src/worldgen.rs` (аддитивно) — `WorldType::LargeBiomes`,
  `LargeBiomesNoise` (g/h 3×3, d/e/f 3×33×3), `GeneratedLargeBiomesChunkDetail`,
  `generate_large_biomes_chunk_detail`, `LargeBiomesGenerator`; существующие
  `generate_chunk`/`Generator`/`HellGenerator` не переписаны (только новая
  ветка match и обновлённый enum-тест).
- `crates/beta-core/examples/worldgen_probe.rs` (аддитивно) — режим
  `WORLDGEN_EXT_INPUT	1	large`: печатает `WORLDGEN_EXT_NATIVE` header с
  пинами JAR/large/ay/jd и те же 6 строк на кейс; обычный вход без header
  работает как раньше.
- `crates/beta-core/tests/worldgen_ext.rs` (новый) — 3 теста: пины header/
  строк, побайтовое воспроизведение всех массивов 30 кейсов, negative-case
  Flat.
- этот handoff.

Фикстуры, `tools/`, `Cargo.toml`/lockfile, `docs/tasks/status/*` и чужие
worktree не изменялись.

### Что сделано (семантика `jd`)

- `xa.a(1)` → `ay`; `ay.b()` → `jd(world, world.s())`. Климат — тот же `xv`
  (оракул C01 конструирует его напрямую, как `xa` для normal), поэтому
  temperature/rainfall/mixing и biome IDs побитово совпадают с Normal для тех
  же seed/чанка; это зафиксировано фикстурой, а не предположено.
- `jd` строит те же восемь `uf` в том же порядке RNG (16,16,8,4,4,10,16,8),
  но сетка плотности 3×33×3 при шаге 2 блока: горизонтальный масштаб шума
  удвоен (`684.412*2`), вертикальный остаётся `684.412`; интерполяция
  2×2×32 ячеек по 8×4×8.
- По байткоду: erosion обнуляется, а vertical-член не читается, поэтому
  плотность — `blend(d,e,f) - 8.0` с нативным сглаживанием сверху/снизу;
  terrain пишет только stone/air (без воды/льда), surface не ставит bedrock и
  воду и берёт `kd.p/q` (12/12 у Desert/Ice Desert, 2/3 иначе); пещеры — общий
  `sq`, height map — `lm.c()`.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (все targets ok, 0 failed; tests/worldgen_ext.rs 3 passed;
    tests/worldgen.rs и tests/worldgen_hell.rs не регрессировали)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
python3 tools/parity/run.py worldgen --strict --timeout 300
  → pass: all native chunk fields match exactly; exit 0
    (report artifacts/parity/worldgen/run-nhe12atx/report.json,
     case_count=30, mismatch_count=0)
python3 tools/parity/worldgen_run.py --ext --strict --timeout 300
  → pass: all native LargeBiomes chunk fields match exactly; exit 0
    (report artifacts/parity/worldgen-ext/run-musjs7i8/report.json,
     case_count=30, mismatch_count=0,
     reference/rust output SHA-256 = 2653265e...39df32)
## PRESENT-009-A01 — per-vertex alpha HUD pipeline и проводка P4d состояния (эта сессия)

- Задача: `PRESENT-009-A01` только (C02 не выполнялся; Xvfb/GPU smoke не запускался).
  Worktree `/home/andrew/173st/present009-a01`, ветка `agents/present009-a01`,
  база `51fe78d`. Модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся.
  `config/local.toml` присутствует; JAR только читался.
- Предпосылки `PRESENT-006-C01` и `PRESENT-006-A01` приняты и не переоткрывались.
  Фикстуры не изменялись, SHA-256 до и после работы:
  `portal.tsv 60c41aa4d7016fd529999b147e33dffb0a3f71a7331b8e59c9c796db103ce5e8`,
  `damage.tsv 3929e67f5f63d10e566338da476ffe90d25652e43ee46d9bd25e42d5e0069bb7`,
  `item_name.tsv 8a7aa1ebf37d7a6d22cbb99ab477b8184891c03132a21fda49f27a7aed956b0a`,
  `audit.json 1b1850cc2966865c43a4e6e3d7b3118461942b4dc0807ed7ad8c1060e257de7c`,
  `provenance.md b35a12d8bf9a7ebe995eb37547f98174eaa7e7c1191bfd997132fe2c6eb019a2`.
- **SHA коммита с кодом/тестами: `79e63a2c95fa3ccba1825a19af5c58acb1592d11`**
  (`PRESENT-009-A01: per-vertex alpha HUD pipeline and P4d state wiring`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/PRESENT-009.md`, `docs/tasks/PRESENT-006.md`,
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/agy.md` (запись PRESENT-006-A01), handoff PRESENT-006-C01 в
  `docs/handoffs/codex.md`, `tools/oracle/hud_p4d_audit.py`,
  `crates/beta-viewer/src/{hud_overlay,frame,main,init,gpu,scene_loader,portal_runtime,
  inventory_screen,saved_player}.rs`, `shader.wgsl`; байткод `uq` сверялся
  `javap -p -s -c` из закреплённого JAR.

### Файлы

- `crates/beta-viewer/src/hud_overlay.rs` (аддитивно) — `P4D_SHADER` (`vs_p4d`,
  `fs_p4d`, `fs_p4d_solid`), `P4dFrame` с диапазонами draw в нативном порядке,
  `P4D_VERTEX_BYTES`/`P4D_VERTEX_CAPACITY`, `PortalOverlay::observe` (`dc.C`),
  `ItemNamePopup::{clip_anchor,transform_clip}`, `saved_sleep_timer` (`gs.a`),
  прайминг `HotbarPopup`, `HudOverlayError::CapacityExceeded`, новые raw-bits тесты.
- `crates/beta-viewer/src/init.rs` — `p4d_pipeline` (RGBA-вершина 32 байта,
  нативный blend (770,771), texture*color с alpha), `p4d_solid_pipeline`
  (без текстуры, для `ub.a(IIIII)`), `p4d_vertex`.
- `crates/beta-viewer/src/gpu.rs` — поля `p4d_pipeline`, `p4d_solid_pipeline`,
  `p4d_vertex`.
- `crates/beta-viewer/src/frame.rs` (минимально) — наблюдение `dc.C` после
  каждого тика портала, тик `HotbarPopup`, сборка `P4dFrame` с `partial`,
  draw портала/попапа/оттенка сна на нативных местах, `popup_icon_vertices`,
  обновлённые тесты.
- `crates/beta-viewer/src/main.rs` — только поля `App`: `portal_overlay`,
  `sleep_timer`, `hotbar_popup` рядом с родственными.
- `crates/beta-viewer/src/scene_loader.rs` — три строки инициализации этих полей.
- этот handoff.

### Отступление о владении

`App` объявлен в `main.rs`, но единственный литерал `App { ... }` живёт в
`scene_loader.rs` (`load_world_app`). Карточка разрешает поля `App` «и их
инициализацию», поэтому добавлены ровно три строки в литерал рядом с
родственными (`portal_runtime`, `fire`, `hud_tick`); других изменений в
`scene_loader.rs` нет. `SleepTimer` читается из реального сохранённого NBT
игрока (`metadata.player`), а не из выдуманного значения.

### Что сделано

- Новый аддитивный P4d-пайплайн загружает на GPU точный 32-байтный
  `P4dVertex` (position vec2, uv vec2, RGBA color vec4). `fs_p4d` повторяет
  фиксированный modulate `texture * color` вместе с alpha; `fs_p4d_solid` —
  вариант без текстуры для сплошного `ub.a(IIIII)` прямоугольника.
  Существующие HUD-пайплайны не изменялись.
- `P4dFrame` копит вершины в порядке нативного вызова (портал `<` popup `<`
  оттенок сна), хранит диапазоны для отдельных draw и отдаёт точные байты для
  `write_buffer`. Логические GUI-координаты переводятся в clip тем же
  порядком операций, что `hud::quad_vertices` (деление с floor 1).
- Портальная проводка: `App::portal_overlay` хранит пару `dc.C`/`dc.B`.
  После каждого `tick_portal_contact()` значение `dc.B` наблюдается
  (`observe`: при изменении `previous = current`), поэтому при нескольких
  тиках за кадр каждый промежуточный `B` учтён. В кадре
  `f = C + (B - C) * partial` (`partial = controller.interpolation()`), гейт
  `f > 0`, alpha-формула `uq.b(FII)V`; рисуется плавное появление/затухание,
  а не только `alpha == 1.0`.
- `App::sleep_timer` = `gs.a` из сохранённого игрока (`saved_sleep_timer`
  принимает только достижимые `0..=110`). Оттенок сна рисуется
  `p4d_solid_pipeline` после hotbar и popup, как в `uq.a(FZII)V` 1032..1132.
- `App::hotbar_popup` моделирует `iz.b`: первый тик только запоминает текущий
  слот (загрузка мира не проигрывает анимацию), смена слота даёт 40, затем −1
  за тик. В кадре `uq.a(IIIF)V` рисуется масштабированная иконка выбранного
  стека (`transform_clip` вокруг `clip_anchor`) до count/durability overlay.

### Сравнение с C01-таблицами (raw bits, без допусков)

- `portal.tsv`: 6/6 строк, `f`/`alpha_bits`/`z_bits`; дополнительно каждая
  вершина загружаемого quad несёт ровно `alpha_bits` из таблицы (для `f` в
  достижимом `(0,1]`).
- `damage.tsv`: 111/111 строк `0..=110`, `factor_bits`/`alpha`/`color_bits`;
  дополнительно канал-разбиение `ub.a` каждой вершины сверено с `color_bits`.
- `item_name.tsv`: 5/5 строк, `partial_bits`/`anim_bits`/`pushed`/scale bits/
  anchor bits; дополнительно `clip_anchor` сверен с закреплёнными anchor bits.
- `P4dFrame`: диапазоны draw идут в нативном порядке, байты загрузки равны
  32-байтным вершинам; переполнение фиксированного буфера отклоняется
  атомарно (состояние не меняется). Фикстуры не ослаблялись.

### Команды и результаты (все в `/home/andrew/173st/present009-a01`)

```text
python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS, exit 0 (pinned client JAR, 8 P4d + 3 supporting class hashes,
    uq/ub/uu/ak/ix/iz/gs/dc/Minecraft/bb/sj bytecode evidence and instruction
    order, 6 portal rows, 111 sleep-tint rows and 5 item-name rows)
python3 -m unittest tests.python.test_hud_p4d_audit -v
  → PASS: Ran 36 tests in 28.136s ... OK
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (lib 210 passed / 0 failed; bin 350 passed / 0 failed /
    3 ignored; все integration/example targets ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Прямое сравнение probe с фикстурами (до коммита):

```text
./target/debug/examples/worldgen_probe < tests/fixtures/worldgen_ext/input.tsv | cmp - tests/fixtures/worldgen_ext/native.tsv
  → байт-в-байт (SHA-256 2653265e...39df32)
./target/debug/examples/worldgen_probe < tests/fixtures/worldgen/input.tsv | cmp - tests/fixtures/worldgen/native.tsv
  → байт-в-байт (SHA-256 a6a58269...25c0)
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Что доказано

- 30/30 кейсов C01 воспроизводятся побайтово: block IDs, packed metadata,
  height map, biome IDs, raw IEEE-754 биты climate и все октавные массивы
  `jd.g/h/d/e/f`; strict runner сравнивает native и Rust поле в поле
  (mismatch_count=0), а не только визуально.
- Группа `worldgen` (Normal) не регрессировала: прежний native-корпус снова
  проходит strict-runner.
- Flat — отрицательный кейс: в Beta 1.7.3 нет flat-провайдера
  (`xa.a(2)` отсутствует), поэтому реализация не выдумывалась; `flat.tsv`
  (`supported=false`) закреплён тестом.

### Ограничения

- Только terrain-only, как в C01: без populate, руд, структур, сущностей и
  сохранения.
- `jd` в этой задаче работает через обычный `xv` (так его строит C01-оракул),
  поэтому climate/biome совпадают с Normal; «большие биомы» здесь не
  масштабируют климат через `hd`.
- Мёртвые вычисления нативного `jd` (erosion/vertical) не воспроизведены: они
  не могут повлиять на выход; sand/gravel-массивы тоже не читаются, но генератор
  `n` всё равно создаётся (RNG-порядок сохранён).
- Проверялся только закреплённый client JAR, Linux/amd64, JDK 17.
- `docs/tasks/status/agy.json` не обновлялся: файл вне владения A01.

### Следующий шаг

C02: принять `4c81424b2533e22b0ebc7d58b767413a73d23df9` и этот handoff,
повторить `cargo test -p beta-core --all-targets`, clippy `-D warnings`,
`cargo fmt --check`, `python3 tools/parity/run.py worldgen --strict`,
`python3 tools/parity/worldgen_run.py --ext --strict` и `git diff --check`;
при желании зарегистрировать группу `worldgen-ext` в `tools/parity/run.py`
(владение координатора).
Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- GPU-кадр не снимался: Xvfb smoke с порталом/popup/сном не запускался.
  Пайплайны проверены компиляцией и созданием wgpu-объектов при старте, но не
  пиксельно; таблицы bytecode-derived, не native-замер.
- Popup рисуется аддитивно поверх обычной hotbar-иконки: нативный цикл
  `uq.a(IIIF)V` для анимированного стека не рисует базовую иконку отдельно.
  Подавление потребовало бы менять общий hotbar-путь `inventory_screen.rs` вне
  владения A01.
- Моделируется `iz.b` только выбранного слота (`HotbarPopup`), а не отдельный
  счётчик каждого из девяти стеков; шрифт/имя предмета не рисуются (вне границ,
  и сам `uq.a(IIIF)V` текста не содержит — только `bb.a` + `bb.b`).
- `SleepTimer` читается один раз из сохранённого NBT при загрузке: живой
  симуляции сна в viewer нет. `dc.C` хранится как последняя наблюдённая пара
  `B`; при `partial` используется интерполяция controller.
- Нет pixel parity: текстуры, blend-результат и glyph'ы не сравнивались.
  Только закреплённый client JAR, Linux/amd64, JDK 17.

### Следующий шаг

C02: принять `79e63a2c95fa3ccba1825a19af5c58acb1592d11` и этот handoff, прогнать
audit verifier, `python3 -m unittest tests.python.test_hud_p4d_audit -v`,
`cargo test --locked --offline -p beta-viewer --all-targets`, clippy
`-D warnings`, `cargo fmt --all -- --check`, `git diff --check` и, при
возможности, Xvfb smoke с порталом, сменой hotbar-слота и сохранённым
`SleepTimer`.

## WORLD-STREAMING-001-A01 — динамическое окно чанков вокруг игрока (эта сессия)

- Задача: `WORLD-STREAMING-001-A01` (C02 не выполнялся; Xvfb smoke не запускался).
  Worktree `/home/andrew/173st/world-streaming-a01`, ветка
  `agents/world-streaming-a01`, база `2696a0e`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не менялся. `config/local.toml` присутствует.
  Карточка `docs/tasks/WORLD-STREAMING-001.md` в этой ветке отсутствует, поэтому
  прочитана целиком из общего ref без изменений: `git show
  30d8e3b:docs/tasks/WORLD-STREAMING-001.md`. Также прочитаны `AGENTS.md`,
  `docs/workflow.md`, `docs/tasks/AGY.md`, начала `docs/handoffs/agy.md`/
  `codex.md` и найденные по поиску места про streaming/окна.
- **SHA коммита с кодом/тестами: `687ad7d12790e06fe9d1fe1bef0fd268284d7b2f`**
  (`WORLD-STREAMING-001-A01: player-centered streaming chunk window`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.

### Файлы

- `crates/beta-viewer/src/chunk_window.rs` (новый) — `ChunkWindow`,
  `RecenterPlan`, `WindowMetrics`, `CommitReport`, bounded `EditCache`,
  `ChunkSource`/`SnapshotChunkSource`, `RegionCache`, `ChunkWindowError`,
  thread-local install, `App::stream_chunk_window`, 8 unit-тестов.
- `crates/beta-viewer/src/scene_loader.rs` — `#[path = "chunk_window.rs"]
  pub(crate) mod chunk_window;` (файл остаётся в `src/`), установка окна в
  `load_world_app` после выбора `start_position`, стартовый recenter после
  сборки `App`, и потолок `ClimateTintCache` (`MAX_CLIMATE_CELLS = 65_536`)
  с тестом.
- `crates/beta-viewer/src/frame.rs` — один вызов `self.stream_chunk_window()`
  за кадр после движения/интерполяции, ошибка только логируется (окно
  остаётся прежним).
- этот handoff.

`main.rs`, `tick.rs`, `mesh_cache.rs`, `dimension_runtime.rs`, `beta-view`/
`beta-core` и сохранение не менялись.

### Отступление о владении

`App` и список модулей объявлены в `main.rs`, который не входит во владение
A01. Поэтому `chunk_window` объявлен подмодулем своего `scene_loader.rs` через
`#[path]`, а состояние окна живёт в thread-local слоте (`chunk_window::install`/
`with_window`): событийный цикл viewer'а однопоточный. Это позволяет не менять
чужой `main.rs`. `tick.rs` не понадобился: единственного вызова в `frame.rs`
достаточно; окно само делает дешёвый short-circuit, пока центр не сменился.

### Что сделано

- Окно N×N (нечётное, 1..=5, по умолчанию 5; `BETA_CHUNK_WINDOW_EDGE`) с
  центром на текущем чанке игрока. При пересечении границы новое кольцо
  ставится в `RecenterPlan::prepare`, дальнее кольцо выгружается. Ход
  публикуется только `commit` после успешной сборки мешей; ошибка чтения
  региона не меняет ни окно, ни `scene_chunks`, ни кэш.
- Источник чанков (`SnapshotChunkSource`): disposable snapshot читается
  только на чтение, каждый регион до первого использования сверяется по
  размеру и SHA-256 с `PreviewSourcePin` (bounded region-cache 16 MiB LRU).
  Если файла региона нет или в регионе нет записи чанка, Overworld
  (dimension 0) генерирует `worldgen::generate_chunk(seed, x, z,
  WorldType::Normal)`. Сгенерированные чанки живут только в памяти и не
  пишутся в исходный snapshot; их sky light — та же ограниченная колоночная
  подсветка, что в create-world (не нативный light engine). Существующий, но
  битый регион — ошибка, а не fallback. Для не-Overworld отсутствующий
  регион — явная ошибка.
- Правки в выгружаемых чанках попадают в bounded LRU (`DEFAULT_EDIT_CACHE_CHUNKS
  = 32`); при переполнении самый старый чанк честно отбрасывается с
  `WARN viewer.streaming: chunk edit cache full ... dropped cached chunk (x, z)`.
  Повторная загрузка берёт правленый чанк из кэша, а не из источника.
- Меши обновляются инкрементально: dirty = симметрическая разница старого/
  нового окна + чанки с изменившимися данными + их 8-соседи. Для dirty-чанков
  пересобираются только их секции (0..8), fluid- и portal-кэши, затем
  заменяются GPU-буферы существующим `upload_dirty_meshes`; записи исчезнувших
  чанков удаляются. Размер окна ≤25 чанков, кэши и регион-кэш ограничены;
  `ClimateTintCache` теперь тоже ограничен.
- Сохранение не менялось: `save_ui` по-прежнему читает `App::scene_chunks`,
  то есть F6 пишет только загруженную сессию (текущее окно).
- `aimed_hit`/прогресс mining сбрасываются, если целевой чанк исчез или
  перезагрузился.

### Команды и результаты (все в `/home/andrew/173st/world-streaming-a01`)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (bin 347 passed / 0 failed / 3 ignored; lib 182 passed;
    chunk_window unit-тесты 8 passed; climate_cache_clears_at_the_bound passed;
    все target'ы ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).
Xvfb smoke с движением игрока и проверкой выгрузки старых чанков — это C02.

### Unit-тесты (все в `chunk_window.rs`)

- `boundary_crossing_loads_the_new_ring_and_unloads_the_far_one` — сдвиг на
  один чанк: 5 загружено, 5 выгружено, центр и счётчики обновлены.
- `negative_coordinates_use_euclidean_chunk_math` — окно вокруг (-2,-1),
  координаты (-4,-3); `region_coord(-1) = -1`, `local_coord(-1) = 31`.
- `unload_then_reload_keeps_edits_from_the_bounded_cache` — правка в
  выгруженном чанке возвращается из LRU, источник повторно не читается.
- `edit_cache_is_bounded_and_reports_evictions` — ёмкость 2, 25 выгрузок →
  23 eviction'а, в кэше ровно 2.
- `source_error_leaves_the_window_intact` и `corrupt_region_is_an_atomic_error`
  — ошибка staged-загрузки (фейковый источник и реальный битый `r.0.0.mcr`)
  не меняет чанки, центр, метрики и кэш.
- `missing_region_generates_overworld_and_refuses_other_dimensions` и
  `window_edge_is_odd_and_at_most_five`.

### Ограничения

- Окно ограничено 5×5 принятыми лимитами `Scene`/`BlockScene`; это не полная
  нативная семантика `ChunkProviderClient` (сеть, тики чанков, entities).
- Нет GPU/pixel proof: меши и кэши проверены unit-тестами и компиляцией; окно
  под Xvfb с реальным движением игрока не снималось (C02).
- Потоковая загрузка приостановлена, пока активная размерность отличается от
  размерности установленного источника (например, в Незере). Слоты
  `dimension_runtime` не обновляются на каждом шаге: при переходе туда/обратно
  окно перецентрируется на первом кадре после возврата.
- Сущности (`mobs`, dropped items), очереди fluid/tick и прочие runtime'ы не
  знают о выгрузке; в выгруженных чанках они видят отсутствующие блоки, как и
  раньше за границей фиксированного окна.
- Сгенерированные Overworld-чанки при F6 попадут в сохраняемую сессию как
  обычные загруженные чанки; механизм сохранения не менялся.
- Проверялся только закреплённый client JAR и Linux/amd64.

### Следующий шаг

C02: принять `687ad7d12790e06fe9d1fe1bef0fd268284d7b2f` и этот handoff,
прогнать `cargo test --locked --offline -p beta-viewer --all-targets`,
`cargo clippy ... -D warnings`, `cargo fmt --all -- --check`, `git diff --check`,
`python3 tools/check.py` и Xvfb smoke с движением игрока (окно следует за
игроком, старые чанки выгружены). Возможная отдельная карточка: перенести
состояние окна из thread-local в поле `App` (нужен `main.rs`).

## LAVA-RENDER-001-A01 — нативная геометрия лавы в beta-view (эта сессия)

- Задача: `LAVA-RENDER-001-A01` только (C02 не выполнялся; группа `lava` в
  parity runner не регистрировалась). Worktree `/home/andrew/173st/lava-render-a01`,
  ветка `agents/lava-render-a01`, база `7995b2a`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Предпосылка `LAVA-RENDER-001-C01`
  (handoff `fc7fd7ae…`, `native.tsv` SHA-256
  `cf8fe02bc872ce8848456d63877e2527561a7b52d887f5470032c0656ee1f3d2`,
  44 основных кейса / 1242 вершины + 4 Nether кейса / 54 вершины) принята и не
  переоткрывалась; фикстуры не изменялись. Чужие worktree/refs/status не
  трогались; `docs/tasks/status/agy.json` не менялся. `config/local.toml`
  присутствует.
- **SHA коммита с кодом/тестами: `3dc488829ab9ecb39612d8dd06c9185586d6bbf6`**
  (`LAVA-RENDER-001-A01: native lava fluid geometry in beta-view`). Этот
  handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/LAVA-RENDER-001.md` (A01), handoff
  `LAVA-RENDER-001-C01` в `docs/handoffs/codex.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`,
  `tests/fixtures/lava_render/{provenance.md,input.tsv}`, `native.tsv`,
  `tools/oracle/lava_render_corpus.py`, нативный `LavaOracle.java`.

### Файлы

- `crates/beta-view/src/fluid.rs` (единственный изменённый файл) — аддитивный
  нативный путь лавы ID 10/11 и тест, воспроизводящий весь `native.tsv`.
- этот handoff.

`crates/beta-view/src/lib.rs`, `crates/beta-view/src/view/scene.rs`, фикстуры и
`tools/parity/run.py` не менялись: `fluid` уже объявлен в `lib.rs`, а scene и
parity runner вне владения A01.

### Что сделано

- `mesh` теперь диспетчеризует по ID: 8/9 → прежний water-путь (его тело не
  менялось, только вынесено в `water_mesh`), 10/11 → новый `lava_mesh`,
  любой другой ID → `ViewError::UnsupportedFluid(id)`. Metadata > 15 для лавы →
  `ViewError::InvalidMetadata(metadata)` (как и раньше через рекурсию).
- `lava_corner` повторяет нативный `cv.l`: высоты углов интерполируются только
  по лаве (10/11); water-сосед ведёт себя как воздух (прибавляет 1.0), solid —
  не прибавляет ничего, lava сверху даёт 1.0.
- `lava_face_visible`: lava-сосед скрывает грань, water-сосед не скрывает;
  прочие непустые блоки считаются непрозрачным кубом (в bounded neighborhood
  нет таблицы материалов). Тот же предикат для нижней грани.
- `lava_flow_angle` — нативный наклон по lava-соседям.
- `push_lava_bottom` — нативная нижняя грань: позиции `(x,y,z+1)`, `(x,y,z)`,
  `(x+1,y,z)`, `(x+1,y,z+1)`, порядок индексов `0,1,2,0,2,3`, цвет
  `0xff7f7f7f`, UV-окно still-lava с `TILE_INSET` на максимальных краях.
- Все V верхней и боковых граней сдвигаются на `0.125` (32/256, два tile-ряда
  ниже воды) — это нативный lava-сдвиг; порядок вершин: top, bottom, затем
  north/south/west/east.
- Тест `lava_native_fixture_all_vertices` переписан: читает `input.tsv`
  (точное равенство замороженной `LAVA_SUITE`), строго парсит `native.tsv`
  (счётчики кейсов, привязка вершин, 8 слов), собирает все 48 сцен (44
  основных из water-корпуса с lava-ID и каменным полом как в oracle +
  flow-column с lava снизу; 4 Nether сцены с netherrack-полом, кроме дна мира
  y=0) и сравнивает вершины по порядку. Ошибки копятся и выводятся одним
  итоговым assert'ом (без частичного вывода до конца).

### Команды и результаты (все в `/home/andrew/173st/lava-render-a01`)

```text
cargo test --locked --offline -p beta-view --all-targets
  → PASS, exit 0 (lib 83 passed / 0 failed; mob_model_probe 3 passed;
    остальные targets 0 passed; fluid-тесты: 5 passed, включая
    lava_native_fixture_all_vertices)
## REDSTONE-RENDER-001-A01 — геометрия redstone-блоков в beta-view и probe корпуса (эта сессия)

- Задача: `REDSTONE-RENDER-001-A01` только (C02 и регистрация parity-группы не
  выполнялись; A02-проводка в viewer не делалась). Worktree
  `/home/andrew/173st/redstone-render-a01`, ветка `agents/redstone-render-a01`.
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся.
  `config/local.toml` присутствует, JAR только читался через `javap`/`unzip`
  во временный каталог.
- Предпосылка `REDSTONE-RENDER-001-C01` принята и не переоткрывалась: handoff
  Codex `c30fa16603afadfac54500931de709be5c9107b1`. Фикстуры не изменялись:
  `native.tsv` `de3ce33a655164b58c55cce55e802f23e68c616255d465e876204a07e5c76ecc`,
  `audit.json` `819d1f3b...`, `input.tsv` `c8656252...`; все три совпали с
  пинами C01 до и после работы.
- **SHA коммита с кодом/тестами: `d45862fcf48dc02ed1205f2f500e105fe87de619`**
  (`REDSTONE-RENDER-001-A01: native redstone geometry module and corpus probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.

### Файлы

- `crates/beta-view/src/redstone.rs` (новый) — публичный `redstone`-модуль:
  `render`/`render_at` (origin), `RedstoneMesh { rendered, vertices }`,
  `RedstoneVertex`, `WireConnections`, `RedstoneError`.
- `crates/beta-view/src/lib.rs` — ровно одна строка `pub mod redstone;`.
- `crates/beta-view/examples/redstone_render_probe.rs` (новый) — probe:
  читает `input.tsv` (тот же suite-протокол, что у C01-oracle'а), печатает
  `case`/`vertex` записи в формате `native.tsv`.
- `crates/beta-view/tests/redstone.rs` (новый) — побитовая сверка всех 188
  кейсов с фрозен-фикстурой + negative-тесты.
- этот handoff.

### Что сделано

- Модель каждого состояния — список native-квадов `A,B,C,D` (4 угла + UV на
  угол + ARGB), которые native Tessellator разворачивает в 6 вершин
  `A,B,C,A,C,D`. Все 727 квадов корпуса имеют ровно эту структуру (проверено
  по всем 4362 вершинам), а последние два слова каждой вершины в корпусе
  нулевые, поэтому probe печатает их как `00000000`.
- Таблицы квадов взяты из замороженного C01-захвата и зафиксированы как
  исходные 32-битные слова (`f32::from_bits`), без десятичных литералов:
  wire 55 (формула: фиксированные углы, UV по маске соединений, 16 native
  цветов по мете), torch 75/76 (76 = 75 со сдвигом v на одну текстурную
  строку), lever 69 (meta 1..6), button 77 (1..6), repeater 93/94 (94 =
  сдвиг v на строках факелов), piston 33/29 (meta 0..5,8..13), piston head
  34 (0..5), dispenser 23 (0..5), chest 54 (0..3). Позиции хранятся
  относительно origin блока.
- `head-36-*`: native render type -1, `cv.b` возвращает `false` и не рисует
  ни одной вершины; модуль возвращает `rendered: false` и пустой список для
  meta 0..5, как закреплено в фикстуре.
- Неподдержанное состояние — явная ошибка, не выдуманный куб:
  `UnsupportedBlock(id)`, `InvalidMetadata { block, metadata }`,
  `UnsupportedWireConnections(mask)`. Для wire поддержаны только
  закреплённые маски `0, N, E, S, W, all` (0,1,2,4,8,15).
- Probe парсит suite-строку (`ids=`, `wire=`, `torch=`, `lever=`, `button=`,
  `repeater=`, `piston=`, `head=`, `dispenser=`, `chest=`) и генерирует кейсы
  в том же порядке, что C01-oracle. Вывод буферизуется целиком: при поздней
  ошибке stdout пуст, exit 2.

### Команды и результаты (все в `/home/andrew/173st/redstone-render-a01`)

```text
cargo test --locked --offline -p beta-view --all-targets
  → PASS, exit 0 (lib 89 passed; tests/redstone.rs 3 passed;
    examples/mob_model_probe 3 passed; все targets ok, 0 failed)
cargo clippy --locked --offline -p beta-view --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
python3 tools/oracle/lava_render_corpus.py
  → PASS (offline strict parse + audit); native_sha256
    cf8fe02bc872ce8848456d63877e2527561a7b52d887f5470032c0656ee1f3d2
```

Полный `python3 tools/check.py` намеренно не запускался.

### Побайтовое сравнение

`lava_native_fixture_all_vertices` разбирает `native.tsv` целиком: 48 кейсов,
1296 вершин (1242 основных + 54 Nether), по 8 raw-слов на вершину. Шесть
моделируемых слов (`x,y,z,u,v,color`) сравниваются побитово и по порядку: **0
расхождений**. Слова 6/7 (normal/light) `fluid::Vertex` не моделирует; тест
требует, чтобы в фикстуре они были нулевыми, и это выполнено для всех 1296
вершин. Фикстура не ослаблялась: сравнение идёт с неизменённым `native.tsv`
(SHA-256 выше), а `input.tsv` проверяется на точное совпадение.

### Ограничения

- Только геометрия и атрибуты вершин: без GPU/pixel parity, симуляции потока,
  движения лавы, света и частиц.
- Nether-строки — это координаты и окружение (y=32/126/0): `FluidNeighborhood`
  не несёт dimension, а `xp`/`cv.b` не имеют dimension accessor, поэтому
  dimension -1 не наблюдается и не влияет на геометрию.
- Непрозрачность соседей приближена как «любой непустой не-жидкостный ID»
  (как в принятом water-пути): стекло и другие прозрачные блоки скроют грань,
  хотя нативно не скрывают; таблицы материалов в bounded neighborhood нет.
- Нижняя грань реализована только в lava-пути, чтобы не менять принятое
  поведение FLUID-001 воды; нативный `cv.l` рисует её и для воды при
  неполной опоре снизу, но water-фикстура такого кейса не содержит.
- Смешанные water/lava соседи реализованы по нативным пробам (вода не скрывает
  lava-грань, corner учитывает её как воздух), но закреплённая фикстура таких
  сцен не содержит, поэтому это не часть побайтового доказательства.
- Подключение к `mesh_cache.rs`/scene не менялось (вне владения): lava уже
  попадает в opaque pass существующим `liquid_at`, а `fluid_mesh` по-прежнему
  обходит только water-ID 8/9.

### Следующий шаг

C02 (координатор): принять `3dc488829ab9ecb39612d8dd06c9185586d6bbf6` и этот
handoff, зарегистрировать группу `lava` в parity runner, прогнать
`cargo test --locked --offline -p beta-view -p beta-viewer --all-targets`,
`python3 tools/check.py` и light/lava-регрессии. При необходимости подключить
lava к `fluid_mesh` в `view/scene.rs` отдельной карточкой.
cargo run --quiet --locked --offline -p beta-view --example redstone_render_probe -- \
  tests/fixtures/redstone_render/input.tsv
  → exit 0; 188 cases, 4362 vertices, 4550 case/vertex строк
grep -v '^#' probe.tsv | cmp - <(grep -v '^#' native.tsv)
  → RECORDS BYTE-IDENTICAL (4550/4550 строк, case и vertex вместе)
```

### Побайтовое сравнение

- Все `case` и `vertex` строки probe'а побайтово равны строкам `native.tsv`:
  188 заголовков кейсов (id, meta, rendered, count) и 4362 вершины по 8 слов.
  Это же проверяет интеграционный тест `every_native_corpus_vertex_is_reproduced`
  (плюс счётчики 188/4362).
- Полный файл probe'а не равен `native.tsv` и не заявляется равным: probe не
  печатает native header с пинами классов, `#bootstrap` и `#world_call`
  счётчики прокси-мира (их Rust не исполняет и не должен выдумывать);
  вместо `#native_calls` он печатает честный `#probe_calls
  redstone::render_at=188 gl_draw=0 gl_flush=0 world_native_loads=0`.
  Различаются только эти строки, начинающиеся с `#`.

### Ограничения

- Это native-captured таблицы закреплённого рендерера, а не независимая
  реконструкция `RenderBlocks`; доказательство корректности — корпус C01 и
  побитовый тест, а не понимание всех ветвей renderer'а.
- Сцена корпуса: один блок, воздух вокруг, каменный пол снизу. Поэтому
  neighbor-dependent culling стандартного куба (сундук, кнопка, диспенсер,
  поршень, голова) зафиксирован только для этой сцены; в реальном мире
  соседние сплошные блоки могут отсекать грани иначе. Wire-соединения
  поддержаны только для закреплённых масок.
- Яркость фиксирована значением корпуса (1.0); world-light/погода и
  redstone-динамика не моделируются.
- Модуль не подключён к `render.rs`/block-mapping viewer'а и не заменяет
  существующую ветку `torch::append` для 75/76 в `scene.rs` — это A02.
- Проверялся только закреплённый client JAR и Linux/amd64, JDK 17.

### Следующий шаг

A02: подключить `redstone` к `crates/beta-viewer/src/render.rs` и
block-mapping только для доказанных состояний, при необходимости расширить
набор соседних конфигураций новым C01-корпусом. C02: принять
`d45862fcf48dc02ed1205f2f500e105fe87de619` и этот handoff, прогнать
`cargo test --locked --offline -p beta-view -p beta-viewer --all-targets`,
clippy `-D warnings`, `cargo fmt --check`, `git diff --check` и
`python3 -m unittest tests.python.test_redstone_render_corpus -v`;
координатор регистрирует parity-группу.

## NET-003-A01 — viewer network runtime (эта сессия)

- Задача: `NET-003-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/net003-a01`, ветка `agents/net003-a01`, база `6b90bb3`.
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки
  `NET-001` (client codec + `ClientConnection`) и `NET-002` (server core +
  `beta-server`) приняты и не переоткрывались: `connection.rs`, `codec.rs`,
  `server.rs` и `beta-server` не менялись. Чужие worktree/refs/status не
  трогались; `docs/tasks/status/agy.json` не менялся (записи NET-003 в очереди
  этого worktree нет). `config/local.toml` присутствует.
- **SHA коммита с кодом/тестами: `120bab5a055c24d329c7adfdaa90d6446905422d`**
  (`NET-003-A01: viewer network runtime with bounded scene and beta-server e2e`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/NET-003.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`, `docs/handoffs/codex.md`
  (NET-001/NET-002 записи), принятые `beta-protocol/{connection,codec,packet,
  registry,server}.rs`, `beta-server/{lib,main,world}.rs`, `beta-viewer`
  `main.rs`, `lib.rs`, `client.rs`, `scene_loader.rs`, `tick.rs`, `frame.rs`,
  `beta-core` `chunk.rs`/`block/*`, `beta-view` `scene.rs`.

### Файлы

- `crates/beta-viewer/src/network_runtime.rs` (новый) — `NetworkRuntime`,
  `NetworkState`, `NetworkConfig`, `NetworkEvent`, `NetworkError`,
  `PlayerPose`, `native_move_packet`, `connect_address`, `run_headless`,
  unit-тесты.
- `crates/beta-viewer/src/main.rs` — `mod network_runtime;` и минимальная
  проводка в `run()`: `--connect ADDR`/`--connect=ADDR` или env `BETA_SERVER`
  запускают headless-сессию; без них GUI стартует как раньше.
- `crates/beta-viewer/tests/network_runtime.rs` (новый) — end-to-end тесты с
  `beta-server` в процессе и с `beta_protocol::server::Server`.
- `crates/beta-viewer/Cargo.toml`, `Cargo.lock` — dependency wiring (см.
  «Отступление о владении»).
- этот handoff.

### Отступление о владении (Cargo.toml/Cargo.lock)

В этом дереве `beta-viewer` не зависел ни от `beta-protocol`, ни от
`beta-server`, а `network_runtime.rs` по карточке обязан использовать принятый
`ClientConnection` и e2e с `beta-server`. Поэтому в `[dependencies]` добавлен
`beta-protocol`, в `[dev-dependencies]` — `beta-server`; `Cargo.lock` обновлён
resolver'ом (запись `beta-viewer` получила оба path-пакета). Все прогоны шли с
`--locked --offline` и прошли, то есть lockfile согласован. Других изменений в
зависимостях нет. `network_runtime.rs` — модуль бинарного crate (объявлен в
`main.rs`); integration-тест подключает его через `#[path]`, как это уже
делают `tests/save_publish.rs` и др., поэтому `lib.rs` не менялся.

### Что сделано

- Состояния `Disconnected → Connecting → Playing → Closed`:
  `NetworkRuntime::new` даёт Disconnected, `connect` открывает TCP (Connecting),
  `ClientEvent::LoggedIn` из принятого `nz` даёт Playing, любая ошибка,
  `0xFF` или end-of-stream дают Closed. `tick()` вызывает не более одного
  `ClientConnection::tick` (нативный лимит 100 пакетов) и возвращает
  ограниченную очередь событий.
- Bounded-состояние: очереди incoming/outgoing — принятые каналы
  `ConnectionConfig`; сверху свои лимиты `max_announced_chunks` (4096),
  `max_events` (256), `max_chat_lines` (64), поле `scene_edge` (≤5×5) и
  `ReadBufferOverflow`/`ReadTimeout` из принятого connection loop.
- `0x32 se` строго раньше `0x33 ef`: `se visible=true` регистрирует чанк,
  `ef` без `se` для того же чанка → `ChunkWithoutVisibility` и Closed;
  `se visible=false` выгружает опубликованный чанк.
- `0x33 ef` декодируется в `ChunkColumn` (принятый `apply_payload`, точные
  x/z/y origin и размеры), затем в `ChunkData`; публикация атомарна: кандидат
  `BlockScene` строится на клоне карты до подмены, при ошибке не меняются ни
  карта чанков, ни `BlockScene`, ни `scene_revision`.
- `0x35 tv`/`0x34 wu` применяются с нативными масками (`id as u8`,
  `metadata & 15`; для `wu` — упаковка short `dx=>>12`, `dz=>>8`, `dy=&255`);
  атомарность та же.
- `0x08 eu` → health, `0x65 mn` → событие, `0x03 pe` → bounded chat,
  `0x00 lz` → keep-alive каждые 20 тиков (принятый таймер), `0xFF` → явное
  Disconnected.
- Отправка позы: `set_player_pose` + не более одного `ev/af/vh/ig` за тик,
  выбор варианта как в нативном `tk.am()`: `ev` при движении+повороте, `af`
  только движение, `vh` только поворот, `ig` при смене on-ground. Поля — как
  в нативном пакете: `y` = bbox minimum, `stance` = position y, повороты f32;
  `PlayerPose::from_motion` строит их из motion state, `from_player` — из
  серверного echo. Лишнего округления нет: f64/f32 биты уходят как есть.
- Ошибки не паникуют: `fail` ставит Closed, пишет причину в stderr и хранит
  её в `last_error()`.

### Тесты

- Unit в модуле (исполняются и в bin, и в integration target): переход
  состояний через реальный loopback-сокет; `ef` до `se`; атомарность
  (неудачный `ef` не меняет опубликованный чанк); bounded announced/chat/read
  buffer; read timeout; `se(false)` unload; нативная упаковка `wu`; выбор
  `ev/af/vh/ig` с точными битами; парсинг `--connect`/`BETA_SERVER`.
- E2E с `beta_server::ServerRuntime` (in-process, loopback, `view_radius=2`):
  join (`Accepted`), 25 чанков 5×5 побайтово равны `GeneratedWorldSource`,
  chat доходит до `ChatBroadcast`, disconnect доводит `connection_count` до 0.
- E2E с `beta_protocol::server::Server` (тот же `GeneratedWorldSource`):
  две позы до тика схлопываются в один `ev`, поля и `connection.player()`
  совпадают, повторные тики без изменений не шлют movement-пакетов.

### Команды и результаты (все в `/home/andrew/173st/net003-a01`)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (bin 333 passed / 0 failed / 3 ignored; lib 182 passed;
    tests/network_runtime.rs 15 passed; все остальные targets ok, 0 failed)
cargo test --locked --offline -p beta-server -p beta-protocol
  → PASS, exit 0 (57 passed, 0 failed во всех targets)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check → PASS, exit 0
git diff --check → PASS, exit 0
```

Ручной headless smoke (после `cargo build ... -p beta-viewer -p beta-server`):

```text
target/debug/beta-server --bind 127.0.0.1:0 --seed 42 --view-radius 2   # фон
target/debug/beta-viewer --connect 127.0.0.1:42613
  → network: connected; logged in entity=1 user=Player seed=42 dimension=0;
    25 × «chunk (x, z) loaded» (5×5); 7 keep-alive за 8 c (каждые 20 тиков);
    процесс остановлен timeout, сессия держалась открытой, паник нет
target/debug/beta-viewer --connect 127.0.0.1:1
  → «beta-viewer network closed: socket error: Connection refused» + ERROR
    «fatal: …», exit 1: явный Closed с логом, без паники
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Что viewer умеет теперь

- `beta-viewer --connect ADDR` (или `BETA_SERVER=ADDR`) подключается к Beta
  серверу, проходит `mp → nz → Playing`, принимает join-чанки в bounded
  `BlockScene` (5×5), печатает chat/health/disconnect, отправляет позу не чаще
  раза за тик и держит `lz` keep-alive. Без аргумента поведение GUI прежнее.
- API runtime (`block_scene()`, `chunks()`, `scene_chunks()`,
  `set_player_pose`) готов для подключения к GUI-циклу.

### Ограничения

- GUI-режим: `--connect` сейчас headless и не рисует сетевой мир в окне.
  Подключение `NetworkRuntime` к `App` требует поля в `App`, тика в
  `frame.rs`/`tick.rs` и инициализации в `scene_loader.rs` — эти файлы вне
  владения A01. Runtime отдаёт готовые `BlockScene`/`SceneChunk` для этого шага.
- Сцена ограничена фиксированным окном 5×5 вокруг spawn: чанки вне окна
  декодируются и проверяются, но не хранятся (`skipped_chunks`); правки вне
  окна пропускаются (`skipped_edits`). При view radius 10 сервер шлёт 441
  чанк, в сцене остаются 25.
- Частичные `ef` с нечётным origin/size_y отклоняются (принятый `beta-server`
  шлёт только чётные секции; нативный клиент такие пакеты применил бы).
- Свежий чанк до первого `ef` стартует с нулевым sky light (нативный `uv` —
  `0xFF`); полный join-пакет перезаписывает все массивы.
- Нет online-mode/auth/шифрования, сущностей, других игроков и полной
  симуляции; покрыто 21 из 57 пакетов.
- Headless-сессия не имеет локального ввода: отправляется серверная join-поза;
  чат только принимается/печатается. `lz` keep-alive продолжается, потому что
  `finish_terrain_loading` не вызывается (соответствует требованию карточки).

### Следующий шаг

C02: принять `120bab5a055c24d329c7adfdaa90d6446905422d` и этот handoff,
прогнать `cargo test --locked --offline -p beta-viewer --all-targets`,
`cargo test --locked --offline -p beta-server -p beta-protocol`,
`cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`,
`cargo fmt --all -- --check`, `git diff --check` и проверить чистоту worktree.
Отдельная следующая карточка: встроить `NetworkRuntime` в `App` (окно,
рендер сетевого мира, поза из `MotionController`, chat input) — нужны
`scene_loader.rs`/`frame.rs`/`tick.rs`, вне владения A01.

## PRESENT-005-A02 — chest screen и viewer routing (эта сессия)

- Задача: `PRESENT-005-A02` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/present005-a02`, ветка `agents/present005-a02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки
  `PRESENT-005-C01` и `PRESENT-005-A01` приняты и не переоткрывались: в этом
  worktree они интегрированы cherry-pick-коммитами `ed945c3`/`475b986`
  (исходные SHA `3fa815039f65037061a124c544ddde5b3da67929` /
  `aaf7e5d2b890301e9bc2b17166b6e55cd32ab381`). Fixtures не изменялись:
  `slots.tsv` SHA-256
  `d0cb838af25efe9aebc057d5e4e28ccf72ffa589867b7dee735cc8f0d8b5e88f`,
  `layout.tsv` `3ffbbff8b1f87db286d92e64ea4ce707ac8c4c4e80ab6b87f74dbb4d66e0a700`.
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  менялся (записи PRESENT-005 в очереди этого worktree нет). `config/local.toml`
  присутствует; JAR только читался.
- **SHA коммита с кодом/тестами: `5674dde0e804d36dc9a7202c2d0aaf427f3689ba`**
  (`PRESENT-005-A02: chest screen and viewer routing`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/PRESENT-005.md` (раздел A02), handoff
  PRESENT-005-C01 в `docs/handoffs/codex.md`, handoff PRESENT-005-A01 в
  `docs/handoffs/agy.md`, `AGENTS.md`, `docs/workflow.md`, принятые
  `chest_view.rs`/`chest_runtime.rs`, `inventory_screen.rs`, `furnace_screen.rs`,
  `hud.rs`, `frame.rs`, `input.rs`, `init.rs`, `gpu.rs`, `scene_loader.rs`.

### Файлы

- `crates/beta-viewer/src/chest_screen.rs` (новый) — экран сундука: состояние,
  hit-test, клики, close/focus-loss политика, вершины панели, предметов,
  прочности и курсора, unit-тесты.
- `crates/beta-viewer/src/hud.rs` — `CONTAINER_SIZE = 2795`,
  `CONTAINER_SHA256`, `load_container_atlas`, JAR-тест.
- `crates/beta-viewer/src/main.rs` — `mod chest_screen;` и поля `App`
  (`container_atlas`, `chest_screen`, `chest_runtime`).
- `crates/beta-viewer/tests/chest_screen.rs` (новый) — replay `hp`
  layout/draw и `slots.tsv`, 63-slot mapping, close/commit/no-loss политика.
- `crates/beta-viewer/src/{frame.rs,input.rs,init.rs,gpu.rs,scene_loader.rs}` —
  см. «Отступление о владении».
- этот handoff.

### Отступление о владении

Карточка написана до `MODULARIZE-001`: в текущем дереве `main.rs` — только
crate root (351 строка), а event loop, HUD/container draw path, App-поля и GPU
инициализация живут в `input.rs`, `frame.rs`, `scene_loader.rs`, `init.rs`,
`gpu.rs`. Поэтому routing/fields/draw path/screen guard физически невозможно
реализовать только в `chest_screen.rs`/`hud.rs`/`main.rs`: без этих пяти
файлов chest не был бы ни открыт, ни нарисован, а `App` не собрался бы (новые
поля инициализируются в `scene_loader.rs`, bind group — в `init.rs`/`gpu.rs`).
Расширение списка зафиксировано здесь явно, как в SAVE-002-A02 (`save_ui.rs`).
Правки в них минимальные и аддитивные: один `chest_bind` в GPU, chest-ветки
guard'ов и draw, один атлас в `scene_loader`. Если координатор сочтёт
расширение недопустимым, модульная часть (`chest_screen.rs`, `hud.rs`,
`tests/chest_screen.rs`) сохраняется, а интеграционные строки откатываются.

### Что сделано

- `hud.rs`: `load_container_atlas(&Path)` читает закреплённый JAR,
  проверяет его SHA, извлекает `gui/container.png` в память существующим
  `extract_zip_resource`, требует точный размер 2795 байт, SHA-256
  `8840838e…060a` и 256x256 через `decode_atlas`. Неверный JAR/ресурс/размер/
  размерность — ошибка; на диск ничего не пишется. `gui/trap.png` не
  добавлялся (остаётся F01).
- `chest_screen.rs`: `ChestScreen` (`open`, `view`, `cursor_stack`, `hit_at`,
  `click`, `close`, `key_event`, `focus_lost`). Панель — две hp-полосы:
  upper `176x71` UV `(0,0)`, lower `176x96` UV `(0,126)` при `y+71`. 63 слота
  рисуются через `inventory_screen::stack_vertices`: 27 из `ChestView::chest()`
  и 36 из player inventory в container-порядке (`27..53` → player `9..35`,
  `54..62` → `0..8`; эта же формула даёт `player_inventory_slot`). Counts
  входят в `stack_vertices`, durability и cursor идут через
  `append_durability_vertices`/`cursor_vertices`. Неподдержанные identity
  пропускаются (счётчик `unsupported_chest` только для гарантированно
  пропускаемых), замены нет. Заголовки, hover-подсветка и tooltips не
  реализованы.
- Close-политика: сначала `ChestView::return_cursor` в player inventory; при
  полном инвентаре экран остаётся открытым с курсором, `commit` не вызывается.
  Только после успешного возврата tile коммитится в `ChestRuntime`.
  `focus_lost` делает то же через `ChestView::focus_lost`.
- Routing: `chest_open_target(aimed_hit)` открывает только block id 54;
  right-click (когда блок станет targetable) освобождает capture, сохраняет
  shift-состояние, открывает `ChestRuntime::ensure/open` и ставит
  `inventory_resume_capture`. Левая/правая кнопки идут
  `hit_at -> ChestView::click(..., shift = sneak)`; Shift отслеживается и
  пока экран открыт. Escape/E закрывают с возвратом курсора, коммитом и
  восстановлением capture; focus loss возвращает курсор, коммитит и
  закрывает. Chest включён в `inventory_open`/`show_hud`/gameplay-input
  guard'ы, `screen_open()` (Escape не открывает pause) и в
  `controls_for_inventory`. Модель/реестр блока сундука не добавлялись.
- Буферы GPU увеличены под 63 слота + курсор (иконки/кубы/прочность/counts);
  размеры посчитаны точно: 64 стека × 3 quad × 6 = 1152 вершины прочности,
  64 × 12 вершин counts.

### Команды и результаты (все в `/home/andrew/173st/present005-a02`)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (bin 320 passed / 0 failed / 3 ignored; lib 182 passed;
    chest_screen integration 5 passed; hud 24 passed, включая container-атлас;
    все остальные targets ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Guarded Xvfb smoke

Pinned-world integrity guard разрешил: манифест
`../artifacts/user-world-postplay.sha256` сверен для
`.../saves/New World` до и после прогона — совпал (8 записей, OK). Команда:

```text
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x720x24" \
  python3 tools/viewer_smoke.py --enter-world --binary target/debug/beta-viewer \
  --output /tmp/opencode/present005-a02-smoke
  → result "opened disposable world preview in the same window";
    same_window=true, single_window=true, window 854x480, gui_scale_setting=0
```

Снимки (854x480; mean = средняя Rec.601-яркость RGBA-пикселей в 0..1):

```text
main-menu.png     mean 0.182020  sha256 0d91aaa900a8dd4811c098d922bc0240ee5c8f7feb1f276648aee85771190350
world-list.png    mean 0.096100  sha256 2f374de2ef7265f5b947dd38035dc819743560bda8754603f404248daa7b0e37
world-preview.png mean 0.110217  sha256 cfda1fda575992b46ab6d49ca903f9e9d7cb18621bf64e35108b53beb56bbf1e
```

Визуально кадр мира отрендерился без ошибок/паник wgpu; container-атлас
загрузился (иначе `load_world_app` завершился бы ошибкой). Это проверка Rust UI
flow, не pixel parity.

### Что viewer умеет теперь

- `hud::load_container_atlas` даёт проверенный in-memory `/gui/container.png`.
- `ChestScreen` рисует нативную hp-панель и все 63 слота с counts,
  durability и курсором; клики маршрутизируются через принятый
  `ChestView` (включая shift-click), закрытие возвращает курсор и коммитит
  tile в bounded `ChestRuntime`.
- Открытие по блоку сундука реализовано, но **дормантно**: block 54 не
  отображён в viewer-реестре, поэтому `aimed_hit` не может его нести.
  Guard проверен unit-тестом (`chest_open_target` для 54/53/55/None), а не
  playthrough.

### Ограничения

- Дормантный routing: сундук нельзя увидеть, нацелить или открыть в
  закреплённой сцене; в smoke панель сундука не снималась. Для реального
  открытия нужна будущая карточка с mapping блока 54 (и его модели).
- Нет pixel parity: заголовки (`Chest`/`Inventory`), hover fill, tooltips и
  тёмный градиент не реализованы; сравнение только числовое по fixtures.
- Только один 27-slot chest; double/large chest вне scope. Мир/save не
  читаются и не пишутся: содержимое живёт в памяти и теряется при выходе;
  chunk TileEntities viewer не хранит.
- Shift-click с занятым курсором отклоняется принятым `ChestView`; нативный
  drop-on-close/outside-panel заменён no-loss политикой (вернуть в inventory
  или оставить экран открытым).
- Right Shift учитывается в input, но `controls.sneak` привязан к
  ShiftLeft в обычном gameplay; пока экран открыт, обе клавиши обновляют sneak.
- Counts/durability/cursor для chest проверены unit-тестами в бинарном модуле,
  потому что `tests/chest_screen.rs` не может импортировать binary-модуль;
  integration-файл пиннит layout/draw, 63-slot order и close/no-loss политику
  через library adapters.
- Только закреплённый client JAR; JAR/PNG в Git не добавлены.

### Следующий шаг

C02: принять `5674dde0e804d36dc9a7202c2d0aaf427f3689ba` и этот handoff,
прогнать `cargo test -p beta-core -p beta-viewer --all-targets`, clippy
`-D warnings`, `cargo fmt --check`, `git diff --check`, native container audit
и `python3 tools/check.py`; подтвердить неизменность C01/A01 фикстур и
контрактов. Отдельной будущей карточке — mapping блока 54, чтобы routing
перестал быть дормантным.

## UI-PIXEL-PARITY-001-A01 (2026-12-16)

- Задача: `UI-PIXEL-PARITY-001-A01` (in-game GUI scale из закреплённой
  настройки). Worktree `/home/andrew/173st/ui-pixel-a01`, ветка
  `agents/ui-pixel-a01`, база `7b361546a7faac4355776c738d88f0ae7fb6602f`.
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `config/local.toml` присутствует.
- **SHA коммита с кодом/тестами: `0f40618c7cbff6859c2eba5d750c9a5e641a9c6c`**
  (`UI-PIXEL-PARITY-001-A01: in-game GUI scale from the pinned setting`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/UI-PIXEL-PARITY-001.md` (секция A01),
  handoff `UI-PIXEL-PARITY-001-C01` (`git show d98277f:docs/handoffs/codex.md`,
  т.к. C01-коммит `5c9360b`/handoff `d98277f` живут на ветке
  `agents/ui-pixel-parity-c01`, а handoff-коммит не входит в базу этого
  worktree), `AGENTS.md`, `docs/workflow.md`.

### Файлы

- `crates/beta-viewer/src/hud.rs` — `gui_scale_with_setting` + unit-тесты.
- `crates/beta-viewer/src/main.rs` — поле `App::gui_scale_setting`.
- `crates/beta-viewer/src/scene_loader.rs` — параметр `load_world_app` и
  инициализация поля.
- `crates/beta-viewer/src/client.rs` — передача `Client::gui_scale_setting`
  в оба вызова `load_world_app` (selected/create world).
- `crates/beta-viewer/src/frame.rs` — все 20 HUD/container call sites scale.
- `crates/beta-viewer/src/input.rs` — один click-hit-test call site.
- этот handoff.

### Почему файлов больше, чем в карточке

Карточка §8 называет `hud.rs`, `main.rs`, unit-тесты; это состояние до
`MODULARIZE-001`. В текущем дереве `main.rs` — только crate root (347 строк):
`App` определён там, но кадр/HUD и экраны контейнеров живут в `frame.rs`,
ввод — в `input.rs`, `App` создаётся в `scene_loader.rs`, а `Client` (который
уже читает `guiScale` из options.txt/`BETA_MENU_GUI_SCALE`) вызывает loader в
`client.rs`. Все изменения остались внутри `crates/beta-viewer/src/`
(владелец A01 по шапке карточки, строка 6); поведение вне GUI scale не
менялось.

### Что сделано

- `hud::gui_scale_with_setting(width, height, setting)` повторяет native `qq`
  точно: при `setting == 0` — прежнее auto-поведение (`gui_scale`, цикл с
  потолком 1000); иначе цикл `while scale < setting && width/(scale+1) >= 320
  && height/(scale+1) >= 240`, то есть fixed setting является верхней границей
  и урезается тем же циклом, а не форсируется. `gui_scale(w,h)` не изменился
  для существующих callers (auto).
- `kv.A guiScale` уже читается в `main.rs` (`configured_gui_scale`:
  `BETA_MENU_GUI_SCALE` либо `guiScale:` из options.txt, 0..3) и хранится в
  `Client::gui_scale_setting`; теперь он передаётся в `load_world_app` и лежит
  в `App::gui_scale_setting`. HUD, hotbar, hearts/bubbles/armor, inventory,
  crafting table, furnace, cursor, durability, counts и click-hit-test берут
  scale через `gui_scale_with_setting` вместо auto. При setting 0 результат
  побитово прежний.
- 5 новых unit-тестов: закреплённые профили `854x480/GUI1 → 1`,
  `1280x720/GUI3 → 3`, `1024x768/GUI2 → 2` и cap `854x480/GUI3 → 2`; auto
  (`setting 0`) равен `gui_scale` на матрице размеров, включая 0 и huge;
  `setting 1..=3` равен `min(auto, setting)` на матрице; zero/huge viewport;
  cross-check `client_ui/layout.tsv`: `options_title` x совпадает с
  `(width.div_ceil(scale)/2)*scale` для 854x480/GUI1 и 1024x768/GUI2
  (у 1024x768 auto дал бы title x=513, фикстура пинит 512 — значит в layout
  попадает именно setting 2).

### Команды и результаты (все в `/home/andrew/173st/ui-pixel-a01`)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (608 passed, 0 failed; hud::tests включают 8 gui_scale-тестов)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `tools/check.py` по карточке намеренно не запускался. Парный GUI1
прогон не выполнялся: это C02.

### Ограничения

- Это unit/integration-уровень Rust: пиксельный паритет не заявляется, GUI1-пара
  854x480 native/Rust ещё не снималась (C02).
- `tools/viewer_smoke.py` пока сам считает `ingame_gui_scale` как auto
  (`ingame_gui_scale_source` явно это пишет); его переключение на закреплённую
  настройку — файл C02/Codex, не A01. Rust-сторона теперь использует setting.
- Покрыты только en_US и закреплённые профили; поведение при guiScale > 3 не
  заявлено (kv допускает только 0..3).
- `load_world_app` получил 8-й аргумент и `#[allow(clippy::too_many_arguments)]`
  (в кодовой базе такой allow уже используется в других модулях).

### Следующий шаг

C02: обновить `viewer_smoke.py` на закреплённый `ingame_gui_scale` из
`BETA_MENU_GUI_SCALE`, снять пару 854x480/GUI1 и 1280x720/GUI3, прогнать v2
comparator и записать pixel report/verdict. Координатору: принять
`0f40618c7cbff6859c2eba5d750c9a5e641a9c6c` и этот handoff.

## LIGHT-BATCH-001 (2026-12-16)

- Задача: LIGHT-BATCH-001 (аддитивный пакетный relight без полного клона
  на каждую правку), исполнитель A01. Worktree
  `/home/andrew/173st/light-batch-a01`, ветка `agents/light-batch-a01`, база
  `538f305412ee4fa8492cf8c6b130b81aa1431a22`. Модель Muse Ember 1.1 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует.
- **SHA коммита с кодом: `a9a8e7f84bb4fa8e192981ce86c7d91829cec6ac`**
  (`LIGHT-BATCH-001: additive batched relight API in beta-core`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-core/src/block/relight.rs` (аддитивно) и
  новый `crates/beta-core/tests/light_batch.rs`, плюс эта запись. В текущем
  дереве `src/block.rs` не существует (модуль разбит на
  `block/{mod,scene,types,edit,raycast,relight}.rs`), поэтому метод добавлен
  в разрешённый `block/relight.rs` как второй `impl BlockScene`;
  `block/{mod,scene,types}.rs`, существующие `relight`,
  `apply_block_states` и `RelightResult` не изменялись, принятые фикстуры
  не трогались.

### Что сделано

- Новый аддитивный API:
  `apply_edits_and_relight(&mut self, edits: &[((i32,i32,i32),u8,u8)],
  max_visited_cells: usize, material: F)
  -> Result<RelightResult, RelightError>` где `F: Fn(u8,u8)->(u8,u8)`.
  Каждая правка — `(pos, id, metadata)`; сохранённые в клетке light-нибблы
  сохраняются (как значение, выведенное из текущей клетки для
  `apply_block_states`). Все правки валидируются по pre-packet сцене
  (дубликат координаты отклоняется с `DuplicateBlockUpdate`, как в
  `apply_block_states`; незагруженная клетка — `TargetUnloaded`; пустой
  пакет — `InvalidCoordinate`), применяются к единственному клону-кандидату
  через существующий `set_block`, очередь света сидируется от каждой клетки
  в порядке входа и дренируется **один раз**, кандидат публикуется только
  при успехе. `self` служит pre-packet снапшотом для net-диффа, второго
  клона не делается. Любая ошибка (InvalidQueueLimit при лимите вне
  `1..=MAX_RELIGHT_CELLS`, QueueLimitExceeded по бюджету/очереди,
  InvalidMaterial, Scene(BlockError)) оставляет сцену и revision без
  изменений.
- Движок обобщён минимально: `changed` заменено на
  `changed_cells: BTreeSet` (для одного `relight` — синглтон, поведение не
  меняется), `submit_edit` разбит на `submit_base` + `submit_edit_rest`.
  В batch широкий base-sweep 3×N×3N подаётся только для ещё не покрытых
  колонок footprint (fresh-колонки группируются в построчные runs;
  run со средней колонкой в незагруженном чанке откатывается к полному
  per-edit base, чья середина — загруженная клетка правки). Union
  sweep-колонок не меняется; per-edit height/point/3×3×3 не дедуплицируются.
  Height-кэш движка общий на весь пакет.
- Семантика результата: `changed` — первая правка пакета (для одного
  элемента пакет побайтово равен `apply+relight`); `light_updates` —
  net-изменения света против pre-packet сцены (сортировка по клетке);
  `dirty_chunks` — edited-чанки ∪ чанки, сэмплирующие net-изменённые клетки
  (обобщение формулы одиночного `relight`). Revision: +1 за пакет с хотя бы
  одной эффективной правкой; пакет уже-актуальных состояний только
  переосвещает без движения revision (как `apply_block_states`+`relight`).
  У sequential-пути revision растёт на +1 за эффективную правку — это
  осознанное и задокументированное различие, не свет.

### Доказательство эквивалентности (`tests/light_batch.rs`, 8 тестов)

Общий helper сравнивает batch с последовательным
`apply_block_states`+`relight` по каждой правке: финальные клетки
(id/metadata/block_light/sky_light всех загруженных клеток), net
`light_updates` (финал против исходной сцены), объединение `dirty_chunks`
и `unloaded_neighbors` последовательных шагов, а также `changed`.
Сценарии: (1) каждое принятое дело фикстуры `light_update` по отдельности
(remove/place/roof@127/edge/edge-x31, включая unloaded-соседей x=32);
(2) комбинированный пакет из 5 правок на той же фикстуре (центр, край,
крыша y=127, x=31, угол чанка); (3) synthetic roof: закрытие западной
шахты, открытие двух клеток и no-op правка на полости над полом y<60;
(4) sparse: один чанк с нулевым сохранённым светом (принятый sparse-
профиль колонок); (5) шов чанков с glowstone и факелом на registry-
материале (`opacity_level`/`emission_level`); (6) 25 разнесённых правок
settled-air (камень + один glowstone в центре).
Отдельно: revision +1 на эффективный пакет и без движения на no-op пакете;
атомарность при QueueLimitExceeded{limit:1}, InvalidQueueLimit (0 и
MAX+1), пустом пакете, дубликате, незагруженной координате, metadata>15
(Scene(Chunk)) и InvalidMaterial (emission=16) — клетки и revision
неизменны.

### Бенчмарк (ignored-тест, release)

`cargo test --locked --offline --release -p beta-core --test light_batch
-- --ignored --nocapture batch_benchmark_100_edits_median_vs_sequential`:
пакет из 100 правок (локальная плита 10×10, y=64, в области одного чанка
сцены 5×5 settled-air), 9 сэмплов, медианы batch против суммы 100
одиночных `apply_block_states`+`relight`, подготовка клона вне тайминга.
Три прогона подряд: **batch 50422/50396/49034 µs против sequential
69917/71078/66558 µs (1.39x/1.41x/1.36x)**. Раз exploratory-прогоны на
разнесённой сетке с шагом 5 (непокрывающиеся footprint) дали ~0.88x до
дедупликации: выигрыш даёт перекрытие footprint/общий height-кэш/один
клон, а не сама смена API.

### Команды и результаты (все в `/home/andrew/173st/light-batch-a01`)

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (lib 295 passed; light_batch 8 passed, 1 ignored
    (benchmark); все targets ok, 0 failed)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0 (один ptr_arg lint в helper'е теста исправлен:
    &mut Vec<u128> → &mut [u128])
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
python3 tools/oracle/light_roof_hole_check.py
  → PASS, exit 0 (два native-захвата совпадают с фикстурой; Rust совпал
    с native по обеим правкам, 294912 клеток, 0 mismatches)
python3 tools/oracle/light_sparse_check.py
  → PASS, exit 0 (native/rust sky_sha256 и счётчики равны)
python3 tools/oracle/light_replay_check.py
  → FAIL (exit 1) в этом worktree ДО запуска Rust/native:
    FileNotFoundError на resolve(strict=True) для artifacts/... —
    в свежем worktree нет artifacts/ с копией мира
    (artifacts/viewer/world-select-…); требуется прогон там, где artifacts
    существуют (приёмка C02). К коду отношения не имеет.
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён
назначением; приёмка C02 за координатором).

### Ограничения

- `max_visited_cells` — бюджет **всего пакета** в диапазоне
  `1..=MAX_RELIGHT_CELLS`, как у одиночного `relight`; тяжёлые большие
  пакеты могут превысить бюджет и получить атомарный
  `QueueLimitExceeded` — вызывающий делит пакет на подпакеты.
- `dirty_chunks` считается по net-изменениям: чанк, которого коснулось
  только транзиентное промежуточное изменение sequential-пути с откатом
  в ноль (наблюдалось в exploratory synthetic-roof пакете «закрыть обе
  шахты»: финал и net-updates равны, dirty отличался одним чанком
  (-1,0)), в batch не появляется. Для финального меша это не требуется:
  сэмплируемые net-клетки покрыты формулой.
- Дубликаты координат и пустой пакет отклоняются; `changed` — только
  первая клетка пакета (`RelightResult` не расширялся).
- Скорость зависит от локальности пакета (см. бенчмарк выше); нативная
  точность очереди не заявляется — только эквивалентность принятым
  сценариям и скорость.

### Следующий шаг

Координатору (C02): принять коммит кода
`a9a8e7f84bb4fa8e192981ce86c7d91829cec6ac` и этот handoff, прогнать
`cargo test -p beta-core --all-targets`, clippy `-D warnings`,
`cargo fmt --check`, полный `python3 tools/check.py` и light-регрессии
(roof/sparse/replay — последний там, где есть artifacts с копией мира).
После приёмки **POPULATE возобновляется** отдельным исполнителем:
использовать `apply_edits_and_relight` пакетами на чанк (с делением по
бюджету `MAX_RELIGHT_CELLS`) вместо сотен одиночных
`apply_block_states`+`relight`.
## SAVE-002-A02 — full 25-chunk session save from live viewer state, publish + reopen/continue, save_full_probe (эта сессия)

- Задача: `SAVE-002-A02` только (C02 acceptance не выполнялась). Worktree
  `/home/andrew/173st/save-full-a02`, ветка `agents/save-full-a02`; модель
  Muse Ember 1.1 Free (opencode), без делегирования. Предпосылки
  `SAVE-002-C01` (`7ca92399…`) и `SAVE-002-A01` (`578dfb92…`: full
  player/level writers, height scan, multi-slot/new-region transaction,
  quit-loop, `save_full_core_probe`) приняты и не переоткрывались: fixtures
  `tests/fixtures/save-full/` и контракты C01/A01 не изменялись. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся
  (вне владения). `config/local.toml` присутствует; пользовательский мир
  только читался/хешировался/копировался runner'ом в disposable copies,
  манифест в отчётах (до == после) совпадает.
- **SHA коммита с кодом/тестами: `8650e9334f1e65c2e2f4ce97ddc39b5b3a8b06e8`**
  (`SAVE-002-A02: full 25-chunk viewer session save, publish and probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Файлы: `crates/beta-viewer/src/player_full_save.rs` (новый),
  `save_compositor.rs`, `save_transaction.rs`, `save_publish.rs`, `lib.rs`,
  `save_ui.rs` (F6; см. «Отступление о владении» ниже),
  `examples/save_full_probe.rs` (новый),
  `tests/save_full_publish.rs` (новый), `tests/save_full_restart.rs` (новый),
  этот handoff. `main.rs` не менялся (только объявляет модули).
  `save_snapshot.rs` не менялся: существующий fd-safe snapshot уже даёт
  нужные гарантии, publish переиспользует его как есть.

### Отступление о владении (save_ui.rs)

Карточка/назначение называют `main.rs`, но фактическая реализация F6
(`App::save_disposable_copy_inner`) живёт в `crates/beta-viewer/src/save_ui.rs`
(binary-модуль, объявленный в `main.rs:60`); в самом `main.rs` её нет.
Полный F6 без правки этого файла невозможен (bounded `PlayerSaveState`
не несёт motion/rotation/armor и прочие поля). Поэтому F6 переписан
в `save_ui.rs`; это единственное расширение списка файлов, оно зафиксировано
здесь явно. `client.rs`, `world_create.rs`, `loader/*`, `world_select.rs`
не тронуты.

### Что сделано

- `player_full_save.rs` (новый lib-модуль): `ViewerLivePlayer` (saved eye
  `Pos`, `Motion`, `Rotation`, `FallDistance`, `Fire`/`Air`, `OnGround`,
  `Health`, `Hurt/Death/AttackTime`, main inventory + armor 100–103,
  `Dimension`, `Sleeping`/`SleepTimer`, `SpawnX/Y/Z`) → полный
  `NativePlayerState` (18 native `gs.d` полей, armor после main, armor из
  `ArmorPiece` или opaque raw stacks). `preserved_unmodeled` /
  `preserved_armor_stacks` переносят из source `Player` поля, которые
  viewer не моделирует живо (sleep/death/attack/spawn, немоделируемая
  броня). Dimension != 0 и неконечные векторы — ошибка.
- `save_compositor.rs`: `compose_full_chunk_save` + `diff_full_edits` —
  свежий native `to.a` tree (11 полей, unknown Level tags отбрасываются
  как native), live block IDs **и metadata**, source
  `Entities`/`TileEntities` сохраняются opaque, `HeightMap` продвигается
  по журналу incremental-правилом `lm.a` от source карты. Metadata-only
  правки приняты; light diff и opacity/emission-переходы отклоняются
  целиком (граница SAVE-002 corpus).
- `save_transaction.rs`: `prepare_full` — настоящий quit-loop
  `while (!fd.a(i++)) {}`: level пишется первым (`SizeOnDisk` как передан:
  source на первом save, source+delta1 на втором без перечитывания `ei`),
  затем ≤2 dirty чанка за вызов в native local-slot порядке через один
  `NativeRegionTransaction` (мультислот, создание отсутствующего региона
  с header 8192 в delta, неписанные регионы сохраняют source bytes).
  Level — свежий typed `Data` из `NativeLevelState` (`Player` только при
  `Some`, unknown Data поля источника отброшены как native).
- `save_publish.rs`: `publish_full_copy` — candidate regions могут быть
  superset baseline (новые регионы без baseline-записи создаются),
  baseline-файлы сверяются побайтово, ротация `level.dat_new ->
  level.dat_old <- level.dat` в stage, staged fsync + NOREPLACE rename
  (как `publish_copy`, который не тронут ради SAVE-001 регрессии).
  `prepare_reopen_snapshot` — loader-compatible снапшот опубликованного
  мира: bare `level.dat` + `r.*.mcr`, маркеры, `.preview-source-hashes.tsv`
  с пинами (level первым), директория `<world-select-|world-create-><stamp>`
  (префиксы `WorldOrigin::accepts_snapshot`), без `level.dat_old`/`region/`.
  На новых пунктах стоят `#[allow(dead_code)]`: существующие тесты
  `save_publish*.rs` инклюдят этот файл как приватный модуль через
  `#[path]`, и без allow clippy `-D warnings` падает в тех таргетах.
- F6 (`save_ui.rs`): полный сэйв живой сессии — `ViewerLivePlayer` из
  controller (feet→eye `+1.62f`, velocity, yaw/pitch, fall, on-ground),
  `saved_health`/`air`/`fire`, inventory, armor из `fall_health` либо
  opaque source; level из typed source полей + live
  `weather_runtime` (время/погода); все загруженные scene-чанки diff'ятся
  к snapshot (`diff_full_edits`), публикуется полный кандидат, затем
  готовится reopen-snapshot с origin-префиксом исходного мира. Source мир
  только рехешируется по пинам; snapshot-копия не пишется.
- `save_full_probe.rs` (новый): строгий парсер frozen `full.tsv` (10
  обязательных cases, canonical integers/hex bits, contiguity), сессия на
  disposable case-копии через viewer pipeline (`prepare_full` +
  `publish_full_copy` в retained `<case>/first|second`), reload-проверка,
  continuation edit+save+reload (для `second-save` — второй quit save без
  перечитывания `ei` с накопленным `SizeOnDisk`), pristine copy
  перехешируется в конце. Stdout — только после всех cases; любая поздняя
  ошибка → пустой stdout, stderr, exit 2.
- Тесты: unit в `player_full_save` (pinned native hash `5bb27ead…` для
  corpus player row через live-конвертер, порядок полей, armor после
  main, preserved parse, partial spawn reject), `save_compositor`
  (entity/tile preservation, metadata-only, light/opacity reject, height
  replay), `save_transaction` (`prepare_full`: slot order, 2-чанковые
  порции, new-region delta ≥ 12288, first-save SizeOnDisk, second-save
  policy, no-edit); integration `save_full_publish` (rotation, superset
  baseline, stale baseline отказ, NOREPLACE race, reopen snapshot
  структура/маркеры/манифест, continue из reopen); `save_full_restart`
  (publish → reopen → continue → reload в свежем процессе).

### Команды и результаты (чистый `8650e933`, если не указано иное)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (все таргеты ok, 0 failed; lib 182 passed;
    save_full_* и save_full_probe unit-тесты проходят)
cargo test --locked --offline -p beta-core
  → PASS, exit 0 (все 33 test-target summary ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check → PASS, exit 0
git diff --check → PASS, exit 0
python3 tools/parity/run.py save-full --strict --timeout 600
  → pass: all canonical full-save rows match
    report: artifacts/parity/save-full/run-60mqhtk2/report.json
    (status=pass, mismatch_count=0, cases=10, rust_dirty=false,
     source manifest до == после, cross_verify ok по всем 10 cases:
     native SaveFullVerify принял Rust-копии и вторую правку+save)
python3 tools/parity/verify_report.py artifacts/parity/save-full/run-60mqhtk2/report.json --protocol
  → PASS: mutations rejected=15 ignored=1;
    PASS: saved save-full evidence: cases=10 status=pass
python3 tools/parity/run.py save --strict --timeout 600   # SAVE-001 regression
  → pass: all canonical save rows match (на грязном дереве перед коммитом)
```

Манифест: в этом worktree `artifacts/user-world-postplay.sha256` отсутствовал;
создан ignored-симлинк на общий workspace-манифест
`../artifacts/user-world-postplay.sha256` (тот же приём, что A01), runner
сверил его до/после (`source_manifest == source_manifest_after` в отчёте).
Симлинк не коммитится (`artifacts/` в .gitignore). Пропущенный запуск
parity не маскировался под pass.

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Что viewer умеет теперь

- F6 сохраняет полную disposable сессию: все загруженные чанки сцены с
  opaque source entities/tile entities, полный player (18 полей + броня),
  полный level (live время/погода), с native ротацией `level.dat_old`.
- После выхода сохранённый мир можно переоткрыть: рядом с `world-save-<n>`
  лежит loader-compatible reopen-snapshot с origin-префиксом; сессия
  продолжается второй правкой+сохранением (доказано `save_full_restart`
  в свежем процессе и continuation-шагом probe по всем 10 cases).
- `save_full_probe` воспроизводит native canonical rows всех 10 cases
  C01 (level known, exact player bytes, chunks, regions, статусы
  SizeOnDisk/level.dat_old/new-region) — strict runner `pass`.

### Ограничения

- Меню/каталог (`client.rs`, вне владения A02) по-прежнему не показывает
  `artifacts/viewer/world-save-*`/`world-select-*`: reopen работает через
  подготовленный снапшот + loader (probe/tests), а не кликом в меню.
  Попадание в меню — решение координатора/C02, не A02.
- Runtime-сущности (синтетические мобы viewer, dropped items) и содержимое
  печей/сундуков не сохраняются: только opaque source списки чанков.
  Sleep/DeathTime/AttackTime переносятся из source (живой модели сна нет);
  Motion/FallDistance/OnGround пишутся в NBT, но loader viewer их в
  controller не восстанавливает (как в карточке).
- Light-changing и opacity/emission-changing правки отклоняют весь save
  (corpus классифицирует только brightness-preserving и metadata);
  столкновения с этим в живой игре печатаются в статус F6.
- Fixture `save_ui.rs` — см. выше; если координатор сочтёт расширение
  владения недопустимым, F6-часть переносится в `main.rs` механически
  (lib-часть и probe от этого не зависят).
- `prepare_reopen_snapshot` пишет plain fs-операциями в родительском
  artifacts-каталоге (требуется стабильный приватный родитель, как у
  `publish_copy`); fd-relative строгость `save_snapshot` к нему не применена.
- Headless GUI smoke (Xvfb F6+relaunch, native open кадра) не запускался:
  это приёмка C02 по карточке; A02 доказан pipeline-тестами и strict
  parity runner'ом с native cross-verify.

### Следующий шаг

C02: принять `8650e9334f1e65c2e2f4ce97ddc39b5b3a8b06e8` + этот handoff,
перепроверить `python3 tools/parity/run.py save-full --strict` на чистом
слиянии, `verify_report.py … --protocol`, SAVE-001 регрессию, source
manifest до/после, F6+relaunch smoke (Xvfb) и native open smoke на
disposable копии; решить судьбу меню-доступа к reopen-snapshot.
Координатору: принять `8650e9334f1e65c2e2f4ce97ddc39b5b3a8b06e8`.

## MODULARIZE-001-A16 (2026-12-16)

- Задача: MODULARIZE-001-A16 (финальное распределение остатка тестов
  `beta-viewer/main.rs` по модулям), исполнитель A16. Worktree
  `/home/andrew/173st/modularize-a16`, ветка `agents/modularize-a16`, база
  `2675a9a` (после всех M1/M1b/M2-разрезов). Модель Muse Ember 1.1 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует. Прочитаны полностью
  `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`, `docs/workflow.md`.
- **SHA коммита с кодом: `d8d9210b34f5af1ee8119992569094709764ce50`**
  (`MODULARIZE-001-A16: distribute main.rs tests into module test blocks`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/**` плюс эта запись. Файлы:
  `main.rs`, `atlas.rs`, `client.rs`, `edit_support.rs`, `interact.rs`,
  `mesh_cache.rs`, `meshing.rs`, `render.rs`, `save_ui.rs`,
  `scene_loader.rs` (10 файлов, +1839/−1802).
- Что сделано (move-only; логика, имена и утверждения тестов не менялись):
  все 52 теста из `main.rs` (50 в `mod tests` + 2 в `mod viewer_save_tests`)
  распределены в `#[cfg(test)] mod tests` модуля, определяющего первичную
  тестируемую функцию/тип: `render.rs` — 14, `mesh_cache.rs` — 13,
  `edit_support.rs` — 11, `atlas.rs` — 6, `scene_loader.rs` — 3,
  `save_ui.rs` — 2, `client.rs` — 1, `meshing.rs` — 1, `interact.rs` — 1.
  В `tick.rs`/`entities.rs`/`frame.rs`/`init.rs`/`input.rs`/`tick_world.rs`/
  `gpu.rs` тестов не ушло: ни один тест не конструирует `App` и не имеет
  первичной темы в этих модулях. Из `main.rs` удалены также test-only
  re-exports (строки 139–149 исходника), ставшие ненужными: импорты теперь
  прямые в тестовых модулях назначения. В `main.rs` не осталось ни одного
  `#[test]`/`mod tests` (проверено grep): остались только объявления
  модулей, `main`/`run`, константы и `struct App`.
  - Тела тестов перенесены дословно: сверка скриптом с исходным `HEAD`
    показала байт-идентичность всех 52 тестов и 4 test-helper'ов после
    только префиксных замен путей `super::` → `crate::` для
    `drop_runtime`/`dropped_item_mesh` и `crate::render::…` в
    `edit_support` (разрешённое изменение `use`-путей; ни одно утверждение
    не тронуто). Единственное дублирование: helper `block_scene_with`
    дословно продублирован в `interact.rs` (второй пользователь —
    `ore_blocks_place_on_all_native_supported_faces`), первый экземпляр в
    `edit_support.rs`; остальные helper'ы (`scene_chunks_at`,
    `vertex_for_benchmark`, `native_test_atlas`) в единственном экземпляре.
  - Смешанные тесты ушли в доминантный модуль (первичная функция):
    drop-гейты с вторичным `drop_runtime::spawn` — в `render.rs`
    (`torch_drop_…`, `native_leaf_drops_…`, `gravel_flint_…`,
    `mined_coal_and_diamonds_…`); selection/support с вторичным
    drop-гейтом — в `edit_support.rs` (`farmland_…`, `sapling_selection_…`,
    `wheat_selection_…`, `leaves_can_be_targeted_…`); `furnace_tick_gate_…` —
    в `render.rs` (функция `furnace_should_tick` определена там; вызов из
    `tick.rs` вторичен). Три теста без viewer-функции: `options_…` — в
    `client.rs` (владелец options-flow и поля `settings::Options`;
    тестируется lib-парсер), `benchmark_full_chunk_and_single_section_…` —
    в `meshing.rs` (production-потребитель обоих замеряемых методов —
    `rebuild_dirty_chunks`), `ore_blocks_place_…` — в `interact.rs`
    (placement — `interact`, вызов `place_block` там); `section_gpu_key_…`
    — в `mesh_cache.rs` (тип ключей `SectionMeshCache`/`SectionMeshKey`
    определён там, тест проверяет порядок ключей BTreeMap).
- Строки `main.rs`: **2144 → 342** (`wc -l`, до/после).
- Точные команды и результаты (все в `/home/andrew/173st/modularize-a16`):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (exit 0): binary `292 passed; 0 failed; 3 ignored` (ignored — три
    benchmark-теста), остальные targets ok, суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0; промежуточно один раз
    применён `cargo fmt --all` для нормализации добавленных заголовков,
    baseline до перемещения также был fmt-чист);
  - `git diff --check` → **PASS** (exit 0);
  - список тестов: до `cargo test --locked --offline -p beta-viewer -- --list
    2>/dev/null | grep ': test$' | sort` → 567 строк; после точной командой
    `cargo test -p beta-viewer -- --list 2>/dev/null | grep ': test$' | sort`
    → 567 строк; **leaf-name diff пустой** (`diff` отсортированных листьев
    без префиксов модулей — пустой вывод): ни одного переименования,
    удаления или добавления; полные пути выросли сегментами по модулям
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: move-only, наблюдаемое поведение не менялось; полные пути
  тестов сменились с `tests::…`/`viewer_save_tests::…` на
  `<module>::tests::…` (ожидаемо, проверено leaf-diff). Три benchmark-теста
  по-прежнему `#[ignore]`. Дублирование helper'а `block_scene_with`
  (edit_support + interact) — осознанное следствие move-only без общих
  test-утилит; при желании выносится отдельным шагом.
- Следующий шаг: координатору проверить и принять коммит кода
  `d8d9210b34f5af1ee8119992569094709764ce50` и этот handoff; далее
  итоговая приёмка MODULARIZE-001 координатором (включая полный
  `tools/check.py` после merge SAVE-002-C01).

## MODULARIZE-001-M2-save (2026-12-16)

- Задача: MODULARIZE-001-M2-save (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `save_ui.rs`. Worktree
  `/home/andrew/173st/m2-save`, ветка `agents/m2-save`, база `04b7431`
  (`codex/verification` после M1/M1b-разреза). Модель Muse Ember 1.1 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует. Прочитаны полностью
  `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`, `docs/workflow.md`.
- **SHA коммита с кодом: `9540df8cc467890d12f31855ccbb7ba280526c1a`**
  (`MODULARIZE-001-M2-save: explicit imports and minimal visibility in save_ui.rs`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/save_ui.rs` плюс эта запись.
  `main.rs`, другие модули, фикстуры и docs не менялись.
- Что изменено (move-only, поведение не менялось; diff 6+/6− в одном файле):
  - `use crate::*;` заменён явными импортами ровно того, что модуль
    использует: `crate::{App, world_create}`,
    `beta_core::items::Inventory`, `beta_viewer::loader`,
    `std::{collections::BTreeMap, fs}`. Остальные пути уже были полными
    (`beta_viewer::player_inventory_save::…`, `std::path::…`,
    `std::time::…`, локальные `use` внутри linux-блока). Прямые импорты
    clippy `-D warnings` не сломали: импорты `main.rs` не осиротели
    (`Inventory`/`BTreeMap`/`loader`/`world_create` там ещё используются,
    а `fs` — остальными wildcard-модулями и тестами).
  - Видимость сужена в 2 местах: `save_level_long` и
    `App::save_disposable_copy_inner`: `pub(crate)` → private (rustfmt
    после сужения свёл сигнатуру `save_level_long` в одну строку).
    Остальные 4 `pub(crate)`-элемента проверены по одному
    временно-приватной пробой с
    `cargo check --locked --offline -p beta-viewer --all-targets`,
    файл после каждой пробы восстанавливался побайтово: `viewer_player_save_state`,
    `verify_source_pins`, `parse_region_coords` дали exit 101 (E0603,
    потребитель — test re-export в `main.rs` и `viewer_save_tests`),
    `save_disposable_copy` — exit 101 (E0624, потребитель — `input.rs`);
    пробы `save_level_long`/`save_disposable_copy_inner` дали exit 0.
  - Мёртвых импортов нет (clippy чист); байт-идентичных дубликатов
    локальных helpers нет (`grep` по именам четырёх функций вне
    `save_ui.rs` находит только тест в `main.rs`), поэтому удалять нечего.
  - Тесты остаются в `mod viewer_save_tests` `main.rs` без переименования:
    `player_state_uses_saved_eye_point_and_clamps_scalars`,
    `verify_source_pins_accepts_matching_world_and_rejects_changes`
    (второй также проверяет `parse_region_coords`). Их перенос в
    собственный `#[cfg(test)]`-блок этого модуля требует удаления из
    `main.rs`, который вне владения M2-save (тот же приём, что в принятых
    M2-atlas/M2-render/M2-tickworld); своего тестового блока не добавлялось.
  - Логика не менялась.
- Точные команды и результаты (все в `/home/andrew/173st/m2-save`):
## MODULARIZE-001-M2-edit (2026-12-16)

- Задача: MODULARIZE-001-M2-edit (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `edit_support.rs`. Worktree
  `/home/andrew/173st/m2-edit`, ветка `agents/m2-edit`, база `04b7431`
  (после M1/M1b-разрезов и принятых M2 handoff). Модель Muse Ember 1.1 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует. Прочитаны полностью
  `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`, `docs/workflow.md`.
- **SHA коммита с кодом: `67484c36f16b76ab4b65017b10fb61bcb8629332`**
  (`MODULARIZE-001-M2-edit: explicit imports in edit_support.rs`). Этот
  handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/edit_support.rs` плюс эта запись.
  `main.rs`, другие модули, фикстуры и docs не менялись.
- Что изменено (move-only, поведение не менялось; diff только import-блок
  и одна строка видимости, +8/−2 строки):
  - `use crate::*;` заменён явными импортами ровно того, что модуль
    использует: `crate::{CapturedSeedAction, RayShape, crop_support}`,
    `beta_core::block::{BlockEdit, BlockScene}`,
    `beta_core::chunk::{BlockData, split_block_coord}`,
    `beta_core::fluids::FluidPos`, `beta_view::{BlockMapping, SceneChunk}`,
    `beta_viewer::fluid_runtime::CapturedFluidSeedAction`,
    `std::collections::BTreeMap`. Остальные пути уже были полными
    (`beta_viewer::sapling_support::support_loss_drop`,
    `beta_core::fluids::WATER_FLOW`) и не менялись. Прямой импорт
    `RayShape` из `beta_core::block` и `CapturedSeedAction` из
    `beta_viewer::water_runtime` проверялся первым: он дал ровно два
    `unused_imports` warning в `main.rs:74` и `main.rs:89` (non-test код
    `main.rs` эти имена не использует, они нужны только wildcard-импорту
    этого модуля; тот же приём, что `Vertex` в принятом M2-render), поэтому
    эти два имени идут через корень крейта. Остальные прямые импорты
    импортов `main.rs` не осиротили (их wildcard-потребители в
    `tick.rs`/`interact.rs` остались; проверено clippy).
  - Видимость: все 10 `pub(crate)` элементов проверены по одному
    временно-приватной пробой (`cargo check --locked --offline
    -p beta-viewer --all-targets`, файл после каждой пробы
    восстанавливался побайтово, сверено по sha256). 9 функций
    (`saplings_losing_support`, `crops_losing_support`, `interaction_shape`,
    `dirty_chunk_union`, `fluid_seed_action`,
    `captured_seed_action_for_edit`, `captured_horizontal_water_edit`,
    `sync_edited_blocks`, `scene_area_loaded`) каждая дали exit 101
    (E0603; у `scene_area_loaded` — 2 ошибки: `tick.rs` и
    `tick_world.rs`). Потребители: non-test `interact.rs` (все, кроме
    `sync_edited_blocks`/`scene_area_loaded`), `tick.rs`
    (`sync_edited_blocks`, `scene_area_loaded`), `tick_world.rs`
    (`scene_area_loaded` напрямую через `crate::edit_support::`), плюс
    тесты `main.rs`. Единственное сужение: тип-алиас `PlantSupportDrop`
    `pub(crate)` → private — проба дала exit 0 и на `cargo check`, и на
    `cargo clippy … -- -D warnings` (alias на кортеж примитивов,
    потребители имя типа не используют, `private_interfaces` не
    срабатывает).
  - Мёртвых импортов после замены нет (clippy `-D warnings` чист).
    Дублирующихся локальных helpers нет: каждая `fn` определена в этом
    модуле ровно один раз во всём кройте (grep по `crates/**`);
    тела `saplings_losing_support`/`crops_losing_support` близки, но не
    байт-идентичны (id 6 против 59 и разные предикаты
    `sapling_support::support_loss_drop(...).is_some()` /
    `crop_support::loses_support`), поэтому оставлены как есть.
  - Тесты, явно относящиеся к edit support, остаются в `mod tests`
    `main.rs` без переименования — их перенос в `#[cfg(test)]` этого
    модуля требует правки `main.rs`, который вне владения M2-edit
    (тот же приём, что в принятых M2-render/M2-atlas): чистые
    `sapling_support_loss_only_uses_observed_loaded_transitions`,
    `wheat_support_loss_requires_observed_loaded_transition`,
    `horizontal_water_edit_finds_one_supported_source_in_each_direction`,
    `edited_block_sync_copies_primary_and_additional_cells_to_render_scene`,
    `dirty_chunk_union_keeps_edit_corner_and_relight_neighbors`,
    `targeting_uses_only_verified_full_cubes_slab_liquid_and_unknown_is_explicit`;
    смешанные (edit support + break/drop/water runtime) целиком не
    переносились: `farmland_can_be_broken_and_wheat_support_loss_is_detected`,
    `sapling_selection_and_drop_are_connected_to_viewer_paths`,
    `wheat_selection_and_drops_use_viewer_paths`,
    `leaves_can_be_targeted_and_broken_despite_transparency`,
    `block_edit_seed_hook_runs_only_the_two_captured_neighbor_orientations`.
    Своего `#[cfg(test)]`-блока не добавлялось; прямых тестов на
    `fluid_seed_action`/`scene_area_loaded` в `main.rs` нет (grep по
    `crates/beta-viewer/src`).
  - Логика не менялась; rustfmt переформатирования не потребовал.
- Точные команды и результаты (все в `/home/andrew/173st/m2-edit`):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (exit 0): lib `173 passed`, binary `292 passed; 0 failed; 3 ignored`,
    остальные targets ok, суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0);
  - `git diff --check` → **PASS** (exit 0);
  - промежуточно: 6 проб сужения видимости → exit 101 ×4, exit 0 ×2
    (см. выше); `cargo check --locked --offline -p beta-viewer --all-targets`
    на baseline и на финальном import-блоке → PASS;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: достигнут минимально возможный при текущем расположении
  тестов уровень видимости. После распределения тестов (шаг A16)
  кандидатны на сужение до private — `viewer_player_save_state`,
  `verify_source_pins`, `parse_region_coords` (сейчас нужны
  `viewer_save_tests` в `main.rs` через test re-export); `save_disposable_copy`
  останется `pub(crate)` из-за `input.rs`. В этой сессии тесты не двигались
  по владению, см. выше.
- Следующий шаг: координатору принять `9540df8cc467890d12f31855ccbb7ba280526c1a`
  и этот handoff; далее M2-cleanup остальных модулей своими исполнителями,
  а перенос save-тестов — в последовательном шаге распределения тестов.
  - промежуточно: `cargo check --locked --offline -p beta-viewer --all-targets`
    на пробах сужения → exit 101 (E0603) для 9 функций, exit 0 для
    `PlantSupportDrop` (повторно подтверждён clippy `-D warnings` exit 0);
    на прямом импорте `RayShape`/`CapturedSeedAction` — 2 `unused_imports`
    warning в `main.rs`;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: достигнут минимально возможный при текущем расположении
  уровень видимости. 9 функций обязаны остаться `pub(crate)` из-за
  non-test потребителей в `interact.rs`/`tick.rs`/`tick_world.rs` (не
  только из-за тестов), поэтому перенос тестов их не сузит. После
  чистки импортов `main.rs` (шаг A16) `RayShape` и `CapturedSeedAction`
  можно будет импортировать напрямую из `beta_core::block` /
  `beta_viewer::water_runtime` и убрать их импорты из `main.rs`;
  одновременно чистые edit-support тесты уедут в собственный
  `#[cfg(test)]` этого модуля. В этой сессии тесты не двигались по
  владению, см. выше.
- Следующий шаг: координатору принять `67484c36f16b76ab4b65017b10fb61bcb8629332`
  и этот handoff; далее M2-cleanup остальных модулей своими исполнителями,
  а перенос edit-support тестов — в последовательном шаге распределения
  тестов.

## MODULARIZE-001-M2-render (2026-12-16)

- Задача: MODULARIZE-001-M2-render (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `render.rs`. Worktree
  `/home/andrew/173st/m2-render`, ветка `agents/m2-render`, база `55375bb`
  (после M1-разреза). Модель Muse Ember 1.1 Free (opencode), без
  делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует. Прочитаны полностью
  `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`, `docs/workflow.md`.
- **SHA коммита с кодом: `b8975408efa518853308eb2eb16409266055bd4d`**
  (`MODULARIZE-001-M2-render: explicit imports in render.rs`). Этот
  handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/render.rs` плюс эта запись.
  `main.rs`, другие модули, фикстуры и docs не менялись.
- Что изменено (move-only, поведение не менялось; diff только import-блок,
  +7/−1 строк):
  - `use crate::*;` заменён явными импортами ровно того, что модуль
    использует: `crate::gpu::GpuChunkMesh` (как было),
    `crate::{Vertex, inventory_screen, weather_runtime}`,
    `beta_core::chunk::BlockData`,
    `beta_core::light::{LightDimension, sample_brightness}`,
    `beta_view::{BlockMapping, Mesh}`,
    `beta_viewer::{furnace_runtime, hud_overlay}`,
    `wgpu::util::DeviceExt` (нужен трейтом для `create_buffer_init`),
    `winit::dpi::PhysicalSize`. Остальные пути уже были полными
    (`wgpu::…`, `beta_view::padded_terrain_uv`,
    `beta_core::light::LightError`, `beta_core::armor_equipment::…`).
    `Vertex` идёт через корень крейта, а не напрямую из `beta_view`:
    прямой импорт дал `unused_import` в `main.rs` (его импорт `Vertex`
    в non-test коде нужен только этому модулю через wildcard), а
    `main.rs` вне владения M2-render (тот же приём, что в принятых
    M2-scene/M2-client). Остальные прямые импорты импортов `main.rs`
    не осиротили (проверено clippy).
  - Видимость не сужена: все 14 `pub(crate)` функций (`sky_clear_color`,
    `pumpkin_blur_visible`, `overlay_clip_vertices`,
    `preferred_surface_format`, `saved_vertex_brightness`,
    `native_packed_vertex_color`, `create_gpu_section_mesh`,
    `srgb_to_linear`, `depth`, `drop_item_is_renderable`,
    `dropped_sprite_uses_terrain`, `dropped_sprite_tile`,
    `is_furnace_block`, `furnace_should_tick`) проверены по одной
    временно-приватной пробой: каждая дала
    `cargo check --locked --offline -p beta-viewer --all-targets`
    exit 101 (E0603), файл после каждой пробы восстанавливался
    побайтово. Потребители: non-test код `main.rs` (все, кроме
    `saved_vertex_brightness`/`native_packed_vertex_color` — их ещё
    читает `mesh_cache.rs`, а `preferred_surface_format` — `gpu.rs`),
    плюс тесты `main.rs`. Уже приватные `PUMPKIN_ITEM_ID` и
    `pack_opaque_mesh` не трогались.
  - Мёртвых импортов после замены нет (clippy `-D warnings` чист);
    байт-идентичных дубликатов локальных helpers нет:
    одноимённый `hud_overlay::pumpkin_blur_visible` в lib имеет другую
    сигнатуру (`hide_gui, Option<u16>, pumpkin_item`), render-обёртка
    принимает `ArmorPiece`, поэтому оставлена как есть.
  - Тесты, явно относящиеся к render helpers, остаются в `mod tests`
    `main.rs` без переименования — их перенос в `#[cfg(test)]` этого
    модуля требует правки `main.rs`, который вне владения M2-render
    (тот же приём, что в принятых M2-atlas/M2-mesh/M2-scene):
    `overlay_quad_maps_logical_gui_corners_to_clip_space`,
    `pumpkin_blur_gate_reads_armor_slot_three_and_is_dormant_for_real_armor`,
    `furnace_interaction_gate_accepts_unlit_and_lit_blocks_only`,
    `furnace_tick_gate_uses_open_screen_and_nearby_furnace_block`,
    `gravel_flint_passes_the_production_drop_renderability_gate`,
    `snowballs_and_glowstone_dust_pass_drop_renderability_gate`,
    `torch_drop_passes_the_production_sprite_gate`,
    `native_leaf_drops_pass_the_production_gate_and_use_terrain_tiles`,
    `surface_format_prefers_native_numeric_unorm_with_srgb_fallback`,
    `inverse_srgb_attachment_conversion_matches_known_channels`,
    `sky_clear_color_darkens_monotonically_with_sky_subtraction`,
    `saved_time_brightness_applies_dimension_subtraction_and_emission_minimum`,
    `packed_vertex_colors_match_direct_native_capture`. Своего
    `#[cfg(test)]`-блока в модуле не добавлялось; смешанные тесты
    drops/sapling/wheat с замыканием `drop_item_is_renderable`
    целиком не render-only и тоже не переносились.
  - Логика не менялась; rustfmt переформатирования не потребовал.
- Точные команды и результаты (все в `/home/andrew/173st/m2-render`):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (exit 0): lib `173 passed`, binary `292 passed; 0 failed; 3 ignored`,
    остальные targets ok, суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0);
  - `git diff --check` → **PASS** (exit 0);
  - промежуточно: `cargo check --locked --offline -p beta-viewer --all-targets`
    → PASS на финальном import-блоке; 14 проб сужения видимости → exit 101
    каждая (E0603);
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: достигнут минимально возможный при текущем расположении
  тестов уровень видимости — сузить ничего нельзя без правки `main.rs`
  или переноса его тестов. После распределения тестов (шаг A16)
  кандидат на сужение до private — test-only `srgb_to_linear`;
  одновременно `Vertex` можно будет импортировать напрямую из
  `beta_view` и убрать его импорт из `main.rs`. В этой сессии тесты
  не двигались по владению, см. выше.
- Следующий шаг: координатору принять `b8975408efa518853308eb2eb16409266055bd4d`
  и этот handoff; далее M2-cleanup остальных модулей своими исполнителями,
  а перенос render-тестов — в последовательном шаге распределения тестов.

## MODULARIZE-001-M2-atlas (2026-12-16)

- Задача: MODULARIZE-001-M2-atlas (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `atlas.rs`. Worktree
  `/home/andrew/173st/m2-atlas`, ветка `agents/m2-atlas`, база `86b14bb`
  (после M2-scene). Предыдущий запуск прервался на WIP-коммите `bcf5d98`;
  работа продолжена с него без рестарта: та же единственная дифф-строка
  перезаписана amend'ом в итоговый коммит (WIP-сообщение убрано после
  верификации). Модель Muse Ember 1.1 Free (opencode), без делегирования.
  Чужие worktree/refs/status не трогались; `config/local.toml` присутствует.
  Прочитаны полностью `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`,
  `docs/workflow.md`.
- **SHA коммита с кодом: `ffe901a0fb4c75b6f6122359d2e644ab394586f5`**
  (`MODULARIZE-001-M2-atlas: minimal visibility in atlas.rs`; тот же diff,
  что в WIP `bcf5d98`). Этот handoff зафиксирован следующим коммитом; его
  SHA выводится Git.
- Владение: только `crates/beta-viewer/src/atlas.rs` плюс эта запись.
  `main.rs`, другие модули, фикстуры и docs не менялись.
- Что изменено (move-only, поведение не менялось; diff 1 строка):
  - `NATIVE_ATLAS_DIMENSION`: `pub(crate)` → private. Это единственное
    сужение видимости: константа используется только внутри `atlas.rs`
    (`PaddedAtlas::from_native`). Шаг 1: `git show bcf5d98` показал ровно
    эту строку; `cargo check --locked --offline -p beta-viewer
    --all-targets` на WIP-дереве → PASS.
  - Остальные 22 элемента `pub(crate)` проверены по одному: каждый
    временно делался приватным, после чего запускался
    `cargo check --locked --offline -p beta-viewer --all-targets`; все 22
    дали exit 101 (E0603/E0616/E0624, для `MipWrite` — также
    private-interfaces warnings), файл после каждой пробы восстанавливался
    побайтово. Оставлены `pub(crate)`: константы `NATIVE_TILE_SIZE`,
    `PADDED_ATLAS_DIMENSION`, `PADDED_TILE_PITCH`, `PADDED_TILE_GUTTER`,
    `ATLAS_MIP_LEVELS`; функции `terrain_mipmapped`, `downsample_half`,
    `upload_atlas_subregion`, `build_atlas_mips`; `MipWrite` и все 4 поля;
    `PaddedAtlas` (+`levels`, `from_native`, `update_tile`);
    `NativeAtlasMips` (+`levels`, `from_base`, `update_tile`).
    Потребители — `main.rs` (non-test и тесты), `scene_loader.rs`
    (`from_native`/`from_base`).
  - Wildcard-импортов в `atlas.rs` нет и не было: модуль не содержит ни
    одного `use`, все пути полные (`image::…`, `wgpu::…`,
    `beta_view::TERRAIN_MIP_LEVELS`). Менять нечего; мёртвых импортов нет.
  - Тесты: явно атласные тесты остаются в `mod tests` `main.rs` без
    переименования — `atlas_mips_preserve_tile_colors_without_neighbor_bleed`,
    `padded_atlas_geometry_matches_beta_view_constants`,
    `padded_atlas_centers_are_native_tiles_and_gutters_clone_edges`,
    `padded_atlas_mips_never_mix_neighbouring_tiles`,
    `padded_atlas_animation_rebuilds_one_cell_and_leaves_others_identical`,
    `native_atlas_animation_rebuilds_one_tile_and_leaves_others_identical`
    (плюс helper `native_test_atlas`). Их перенос в `#[cfg(test)]` этого
    модуля требует правки `main.rs`, который вне владения M2-atlas
    (тот же приём, что в принятых M2-mesh/M2-scene).
  - Логика не менялась; rustfmt переформатирования не потребовал.
- Точные команды и результаты (все в `/home/andrew/173st/m2-atlas`):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (exit 0): lib `173 passed`, binary `292 passed; 0 failed; 3 ignored`,
    остальные targets ok, суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0);
  - `git diff --check` → **PASS** (exit 0);
  - промежуточно: `cargo check --locked --offline -p beta-viewer --all-targets`
    → PASS на WIP-дереве; 22 пробы сужения видимости → exit 101 каждая;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: достигнут минимально возможный при текущем расположении
  тестов уровень видимости. После распределения тестов (шаг A16)
  кандидатны на сужение до private (внешнее использование только тестами
  `main.rs`): `PADDED_TILE_PITCH`, `PADDED_TILE_GUTTER`, `downsample_half`,
  `build_atlas_mips`, поля `MipWrite::{x,y,size}` (non-test `main.rs`
  читает только `level`); одновременно уйдут test-only re-exports в
  `main.rs`. В этой сессии тесты не двигались по владению, см. выше.
- Следующий шаг: координатору принять `ffe901a0fb4c75b6f6122359d2e644ab394586f5`
  и этот handoff; далее M2-cleanup остальных модулей своими исполнителями,
  а перенос атласных тестов — в последовательном шаге распределения тестов.
## MODULARIZE-001-M2-gpu (2026-12-16)

- Задача: MODULARIZE-001-M2-gpu (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `crates/beta-viewer/src/gpu.rs`. Worktree
  `/home/andrew/173st/m2-gpu`, ветка `agents/m2-gpu`. Предыдущий запуск
  прервался на WIP-коммите `db55a0b`; WIP заменён итоговым коммитом
  (WIP-сообщение убрано после верификации, тот же приём, что в M2-atlas).
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `config/local.toml` присутствует.
  Прочитаны полностью `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`,
  `docs/workflow.md`.
- **SHA коммита с кодом: `0ff197de6cabb0ad1a1307720c5c736450f43a21`**
  (`MODULARIZE-001-M2-gpu: explicit imports in gpu`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/gpu.rs` (финальное состояние
  относительно WIP) и эта запись. `main.rs`, другие модули, тесты,
  fixtures и docs не менялись.
- Что изменено (diff относительно базового `86b14bb` — только import-блок,
  +4/−1 строк; единственное сужение из WIP откатано):
  - Wildcard `use crate::*;` заменён явными импортами ровно
    используемых имён: `use crate::{MENU_SHADER, backend, menu};`,
    `use std::{collections::BTreeMap, sync::Arc};`,
    `use wgpu::util::DeviceExt;` (трейт для `create_buffer_init`),
    `use winit::{event_loop::ActiveEventLoop, window::Window};`.
    Остальные импорты (`crate::mesh_cache::SectionMeshKey`,
    `crate::render::preferred_surface_format`) уже были полными и не менялись.
  - Видимость: каждый из 73 `pub(crate)` элементов проверен отдельно
    (временно убрать `pub(crate) ` → `cargo check --locked --offline
    -p beta-viewer --all-targets`): все они требуют `pub(crate)` —
    4 struct (`GpuCore`, `ChooserGpu`, `Gpu`, `GpuChunkMesh`),
    поля `GpuCore` (instance, adapter, device, queue), все поля
    `Gpu` (58), поля `GpuChunkMesh` (vertex, index, index_count) и
    методы (`GpuCore::new`, `ChooserGpu::new`, `ChooserGpu::resize`,
    `ChooserGpu::render_vertices`). Единственное сужение из WIP
    откатано: `portal_vertex` снова `pub(crate)`, т.к. `main.rs`
    использует его в struct-литерале `Gpu { … portal_vertex, … }`
    (main.rs:3659) и в обращениях (`gpu.portal_vertex = vertex;` в
    main.rs:1625, `g.portal_vertex.slice(..)` в main.rs:4744). Без
    правки `main.rs` сузить нельзя.
  - Мёртвых импортов нет: удаление любого из 10 импортируемых имён
    (SectionMeshKey, preferred_surface_format, MENU_SHADER, backend,
    menu, BTreeMap, Arc, DeviceExt, ActiveEventLoop, Window) даёт
    exit 101 → каждый импорт обязателен.
  - Тесты: явно gpu-тестов нет (grep по `GpuCore|ChooserGpu|Gpu\b|
    GpuChunkMesh` в коде тестов `main.rs`, `client.rs`, `render.rs`
    находит только не-тестовое использование). Перенос тестов из
    `mod tests` `main.rs` в `#[cfg(test)]` gpu.rs требует правки
    `main.rs`, что вне владения M2-gpu (тот же приём, что в M2-mesh,
    M2-scene, M2-atlas, M2-render); имена тестов не менялись, перенос
    не выполнялся.
- Точные команды и результаты (все в `/home/andrew/173st/m2-gpu`):
  - `git show db55a0b` → диф WIP: замена wildcard-импорта и
    ошибочное сужение `portal_vertex` до private;
  - `cargo check --locked --offline -p beta-viewer --all-targets`
    на WIP-дереве → **FAIL** (exit 101): E0616 `field
    'portal_vertex' of struct 'Gpu' is private` (main.rs:1625,
    main.rs:4744);
  - после восстановления `pub(crate) portal_vertex`:
    `cargo check --locked --offline -p beta-viewer --all-targets` →
    **PASS** (exit 0);
  - 73 пробы сужения видимости (каждая: удалить `pub(crate)` у одного
    элемента, затем `cargo check --locked --offline -p beta-viewer
    --all-targets`) → все 73 дают exit 101 (элемент требует
    `pub(crate)`);
  - 10 проб удаления импортов → все дают exit 101 (импорты обязательны);
  - `cargo test --locked --offline -p beta-viewer --all-targets` →
    **PASS** (exit 0): lib `173 passed; 0 failed`, binary
    `292 passed; 0 failed; 3 ignored`, остальные targets ok,
    суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets
    -- -D warnings` → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0);
  - `git diff --check` → **PASS** (exit 0);
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: минимальная видимость gpu.rs достигнута при текущем
  расположении потребителей (`main.rs`, `client.rs`, `render.rs`);
  без правки этих файлов сузить нельзя. Тесты не двигались (перенос
  требует правки `main.rs`); после распределения тестов (шаг A16)
  часть `pub(crate)` может стать private (test-only).
- Следующий шаг: координатору принять
  `0ff197de6cabb0ad1a1307720c5c736450f43a21` и этот handoff; далее
  M2-cleanup остальных модулей своими исполнителями, а перенос тестов
  — в последовательном шаге распределения тестов.

## MODULARIZE-001-M2-tickworld (2026-12-16)

- Задача: MODULARIZE-001-M2-tickworld (M2-cleanup волны MODULARIZE-001),
  исполнитель M2 только для `tick_world.rs`. Worktree
  `/home/andrew/173st/m2-tickworld`, ветка `agents/m2-tickworld`, база
  `ca9fa89` (`codex/verification` после M1). Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `config/local.toml` присутствует. Прочитаны полностью
  `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`, `docs/workflow.md`.
- **SHA коммита с кодом: `afe94dc50bef49497539f0bee66af8fdc21640bb`**
  (`MODULARIZE-001-M2-tickworld: explicit imports in tick_world.rs`). Этот
  handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Владение: только `crates/beta-viewer/src/tick_world.rs` плюс эта запись.
  `main.rs`, другие модули, фикстуры и docs не менялись.
- Что изменено (move-only, поведение не менялось):
  - `use crate::*;` заменён явными импортами ровно того, что модуль
    использует: `crate::edit_support::scene_area_loaded`,
    `crate::tick_runtime`, `beta_core::block::BlockScene`,
    `beta_core::chunk::{BlockData, split_block_coord}`,
    `beta_view::{BlockMapping, Scene}`, `std::collections::BTreeSet`.
    Остальные пути (`beta_core::light::…`, трейты `grass_tick`,
    `random_block_runtime`, `random_tick`, `farmland_tick`, `crop_growth`,
    `geometry`, `java_random`) уже были полными и не менялись.
  - `pub(crate)` не сужался: все 13 полей `ViewerTickWorld` конструируются
    struct-литералом в `main.rs`, а `cell` вызывается из `main.rs`, поэтому
    минимальная рабочая видимость уже `pub(crate)`; `read_cell`, `set_cell`,
    `set_block_id`, `set_meta`, `light_at`, `loaded_chunk`, `solid_id`
    приватные.
  - Мёртвых импортов после замены нет; дублирующихся локальных helpers нет.
  - Тестов, относящихся к tick world traits, нет ни в `main.rs`, ни в других
    модулях viewer (`grep` по `ViewerTickWorld|GrassWorld|RandomTickWorld|
    RandomBlockWorld|TickWorld` вне `tick_world.rs` находит только
    использование в `main.rs` и generic `World` внутри `grass_runtime.rs`),
    поэтому `#[cfg(test)] mod tests` не добавлялся и ни один тест не
    перемещён и не переименован.
  - Логика не менялась; rustfmt переформатирования не потребовал.
- Точные команды и результаты (все в `/home/andrew/173st/m2-tickworld`):
  - до правки, база: `cargo test --locked --offline -p beta-viewer --all-targets`
    → PASS (exit 0, все targets ok);
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (exit 0): binary `292 passed; 0 failed; 3 ignored`, lib
    `173 passed; 0 failed`, остальные targets ok, суммарно 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (exit 0, 0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS** (exit 0);
  - `git diff --check` → **PASS** (exit 0);
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением).
- Ограничения: сузить видимость нельзя без правки `main.rs` (struct-литерал и
  вызов `cell`), поэтому `ViewerTickWorld` и его поля остаются `pub(crate)`.
  Соседний `redstone_runtime.rs` имеет собственные `read_cell`/`loaded_chunk`,
  но с другими сигнатурами и контекстом — не byte-identical, не трогался.
- Следующий шаг: координатор сливает этот коммит в `codex/verification`;
  далее остальные M2-cleanup модули viewer по волнам.
## MODULARIZE-001-C4 — `loader.rs` → `loader/` module tree (эта сессия)

- Задача: `MODULARIZE-001` работа C4 только. Worktree
  `/home/andrew/173st/modularize-c04`, ветка `agents/modularize-c04`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/agy.json` не изменялся. `config/local.toml`
  присутствует.
- **SHA коммита с кодом: `09dda817dba1678b7d75edc64f30667430fb95e6`**
  (`MODULARIZE-001-C4: split loader.rs into loader/ module tree`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`,
  `docs/workflow.md`.

### Инвентаризация до (3140 строк)

| строки | элемент |
| --- | --- |
| 1–5 | module docs |
| 7–21 | `use std`, `use beta_core`, `use beta_view`, `use sha2` |
| 23–52 | `TERRAIN_SHA256`, `WORLD_MARKER`, `REGION_MARKER`, `FILES` |
| 54–61 | `PreviewSourcePin` |
| 63–94 | `ProbeError` + `Display`/`Error`/`From<io::Error>` |
| 96–109 | `State`, `Neighbor` |
| 111–124 | `ParsedScene`, `LoadedSceneInputs` |
| 126–134 | `read_regular` |
| 136–187 | `validate_copy` |
| 189–282 | `validate_preview_copy` |
| 284–378 | `validate_selected_world_copy` |
| 380–390 | `valid_region_filename` |
| 392–407 | `validate_terrain` |
| 409–471 | `parse_scene` |
| 473–496 | `parse_spawn_window` |
| 498–543 | `load_scene` |
| 545–551 | `required_region_coords` |
| 553–563 | `load_scene_from_selected_files` |
| 565–568 | `probe` |
| 570–626 | `probe_with_files` |
| 628–635 | `load_scene_inputs` |
| 637–648 | `load_scene_from_files` |
| 650–674 | `load_scene_for_preview_with_edit_data`, `load_scene_for_selected_world_with_edit_data` |
| 676–716 | четыре `load_scene_for_viewer*` |
| 718–726 | `light_dimension` |
| 728–955 | `observed_rows`, `visibility`, `mapping_for_state`, `mapping_registry`, `native_registry` |
| 957–966 | `run_args` |
| 968–1002 | `run_preview_args` |
| 1004–1006 | `sha256_hex` |
| 1008–2677 | `NATIVE_REGISTRY` (raw string, 1670 строк) |
| 2679–3140 | `mod tests`: 14 тестов |

### Раскладка после

- `loader/mod.rs` (129): docs, `mod`, `pub use` публичного API (пути
  `loader::X` сохранены), общие `WORLD_MARKER`/`REGION_MARKER`/`FILES`,
  `PreviewSourcePin`, `ProbeError` + impls, `ParsedScene`, `LoadedSceneInputs`,
  `read_regular`, `sha256_hex`, `#[cfg(test)] mod tests`.
- `loader/strict.rs` (141): исторический strict-протокол — `validate_copy`,
  `probe`, `probe_with_files`, `run_args`.
- `loader/preview.rs` (158): `validate_preview_copy`,
  `load_scene_for_preview_with_edit_data`, `run_preview_args`.
- `loader/selected_world.rs` (172): `validate_selected_world_copy`,
  `valid_region_filename`, `parse_spawn_window`,
  `load_scene_from_selected_files`,
  `load_scene_for_selected_world_with_edit_data`.
- `loader/scene.rs` (230): `TERRAIN_SHA256`, `validate_terrain`, `parse_scene`,
  `load_scene`, `required_region_coords`, `load_scene_inputs`,
  `load_scene_from_files`, четыре `load_scene_for_viewer*`, `light_dimension`.
- `loader/registry.rs` (1924): `State`, `Neighbor`, `observed_rows`,
  `visibility`, `mapping_for_state`, `mapping_registry`, `native_registry`,
  `NATIVE_REGISTRY`.
- `loader/tests/{mod,preview,selected_world,scene,registry}.rs`: 14 тестов
  по доменам (2 + 2 + 3 + 2 + 5).

Видимость: элементы подмодулей, нужные соседним модулям или тестам, помечены
`pub(super)`; поля `State`/`Neighbor` тоже `pub(super)` (тесты конструируют их
литералами). Общие элементы `mod.rs` остаются приватными — дочерние модули их
видят. Публичный API не менялся: `pub use` в `mod.rs` сохраняет все прежние
пути `loader::X`.

### Строки по файлам

| файл | до | после |
| --- | ---: | ---: |
| `loader.rs` | 3140 | — (удалён) |
| `loader/mod.rs` | — | 129 |
| `loader/strict.rs` | — | 141 |
| `loader/preview.rs` | — | 158 |
| `loader/selected_world.rs` | — | 172 |
| `loader/scene.rs` | — | 230 |
| `loader/registry.rs` | — | 1924 |
| `loader/tests/mod.rs` | — | 26 |
| `loader/tests/preview.rs` | — | 62 |
| `loader/tests/selected_world.rs` | — | 89 |
| `loader/tests/scene.rs` | — | 31 |
| `loader/tests/registry.rs` | — | 286 |
| итого | 3140 | 3248 |

### Тесты

- `loader`: 14 тестов до и 14 после, имена функций не менялись; полные пути
  теперь `loader::tests::<домен>::<имя>`.
- Весь `beta-viewer --all-targets`: 574 passed, 0 failed, 3 ignored до и после.

### Команды и результаты (финальное дерево)

```bash
cargo test --locked --offline -p beta-viewer --all-targets
# все наборы ok; 574 passed, 0 failed, 3 ignored; loader 14/14

cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
# Finished `dev` profile ... без предупреждений

cargo fmt --all -- --check
# exit 0

git diff --check
# exit 0
```

### Ограничения

- `loader/registry.rs` остался крупным (1924 строки): `NATIVE_REGISTRY` —
  единый raw-string const на 1670 строк; его дробление меняло бы данные/код.
- Полные пути тестов получили префикс домена; имена тестовых функций и их
  количество не менялись.
- В двух тестах `include_str!` путь к фикстурам удлинён на два уровня
  (`../../../../../tests/fixtures/view/...`), иначе после переезда в
  `src/loader/tests/` путь не разрешается.
- Добавлены только `use`/`mod`/`pub use` и `pub(super)`-видимость; rustfmt
  переформатировал пару сигнатур после добавления `pub(super)`. Логика не
  менялась; каждый перемещённый блок сверен как точная подстрока в файле
  назначения, оставшиеся отличия — только перечисленные выше.
- Полный `tools/check.py` не запускался по указанию задачи.

### Следующий шаг

Координатор проверяет коммит `09dda81` и сливает `agents/modularize-c04` в
main. Других работ MODULARIZE-001 эта сессия не выполняла.
## MODULARIZE-001-M2-client — очистка импортов и видимости `beta-viewer/src/client.rs` (эта сессия)

- Задача: `MODULARIZE-001-M2-client` только (M2-волна, очистка `client.rs`).
  Worktree `/home/andrew/173st/m2-client`, ветка `agents/m2-client`, база —
  `codex/verification` после M1-разреза; модель SubQ Savant 1.4 Free (opencode),
  без делегирования. Прочитаны полностью `docs/tasks/MODULARIZE-001.md`
  (правила M2-волны), `AGENTS.md`, `docs/workflow.md`; `config/local.toml`
  присутствует. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `10f0fe0b8fc90316ab8a4492aefdf2f48ae8e1a8`**
  (`MODULARIZE-001-M2: replace client.rs wildcard import with explicit imports`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы: `crates/beta-viewer/src/client.rs` (только import-блок), этот handoff.
  `main.rs`, другие модули, тесты, фикстуры и docs не менялись.

### Что сделано

- `use crate::*;` заменён на явные импорты ровно того, что использует файл:
  - sibling-модули: `crate::gpu::{ChooserGpu, GpuCore}`,
    `crate::scene_loader::load_world_app` (как было);
  - корень крейта: `App, Controls, create_world_screen, loader, log_info,
    menu, options_screen, settings, world_create` (+ `ApplicationHandler`,
    `WindowId` — см. ограничения);
  - напрямую из внешних крейтов: `std::{sync::Arc, time::Instant}` и
    `winit::{dpi::PhysicalSize, event::{DeviceEvent, ElementState,
    MouseButton, WindowEvent}, event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey}, window::{CursorGrabMode, Window}}`.
- Мёртвых импортов не осталось; дублированных локальных helper'ов в
  `client.rs` нет (все функции — методы `Client`), поэтому удалять нечего.
- Сужение видимости: `type ChooserPage` уже private; `OptionsReturn` при
  попытке сделать private даёт `private_interfaces` (вариант
  `Screen::Options` доступен через `pub(crate) Screen`), а с `-D warnings`
  это ошибка; поля `Client` инициализируются struct-литералом в `main.rs`,
  поэтому все 21 обязаны остаться `pub(crate)`; `ChooserLayout`, `Screen`,
  `Client` используются `main.rs`. Итог: минимум видимости уже достигнут,
  код не менялся.
- Тесты: в `client.rs` тестов нет; в `main.rs` (`mod tests`,
  `viewer_save_tests`) нет тестов, относящихся к `Client`/`Screen`
  (проверено grep'ом по `Client`/`Screen` и списку имён тестов), поэтому
  переносить в `#[cfg(test)] mod tests` нечего; тесты не переименовывались.
- Логика не менялась: diff — только import-блок (+15/−1 строк).

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (все target'ы ok, 0 failed; beta-viewer bin: 292 passed,
    3 ignored)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- `ApplicationHandler` и `WindowId` импортируются из корня крейта
  (`crate::{…}`), потому что `main.rs` до сих пор их ре-импортирует, а эта
  задача не владеет `main.rs`: при прямом импорте из `winit` `clippy
  -D warnings` падает на `unused_imports` в `main.rs`. После отдельной чистки
  `main.rs` эти два имени можно перевести на прямые пути `winit`.
- Дальнейшее сужение видимости невозможно без изменения `main.rs`
  (struct-литерал `Client`) или формы `Screen` (private-тип в варианте).
- Ветка локальная, не влита; приёмка и интеграция — за координатором.

### Следующий шаг

Координатору: принять `10f0fe0b8fc90316ab8a4492aefdf2f48ae8e1a8` и этот
handoff. При чистовой уборке `main.rs` (A16) можно удалить его ре-импорты
`ApplicationHandler`/`WindowId`, если `client.rs` перевести на прямые пути
`winit`.

## MODULARIZE-001-C2 — `mob.rs` → `mob/` module tree (эта сессия)

- Задача: `MODULARIZE-001` работа C2 только. Worktree
  `/home/andrew/173st/modularize-c02`, ветка `agents/modularize-c02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/agy.json` не изменялся (владение этой сессии
  его не включает). `config/local.toml` присутствует.
- **SHA коммита с кодом: `2d1ca9eb6c5b0966ea249c2bf4651714274687d0`**
  (`MODULARIZE-001-C2: split mob.rs into mob/ module tree`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`,
  `docs/workflow.md`.
- Файлы: `crates/beta-view/src/mob.rs` → `crates/beta-view/src/mob/mod.rs`,
  новые `crates/beta-view/src/mob/{model,geometry}.rs` и
  `crates/beta-view/src/mob/tests/{mod,model,geometry}.rs`, этот handoff.
  Другие крейты/файлы не менялись; `beta-viewer` только проверен тестами.

### Инвентаризация до (4158 строк)

| строки | элемент |
| --- | --- |
| 1–14 | module docs + `use` |
| 16–23 | `POSE_SCALE`, `CORNERS_PER_QUAD`, `QUADS_PER_PART`, `MAX_POSED_VERTICES` |
| 25–63 | `MobVertex`, `MobQuad`, `MobPart`, `MobModel` |
| 65–88 | `MobError` + `Display` + `Error` |
| 90–99 | `model(kind)` |
| 101–134 | `append_posed_vertices` |
| 136–156 | `posed_position` |
| 158–182 | `rotate_axis` |
| 184–1106 | `CREEPER_PARTS` + `CREEPER_MODEL` |
| 1108–1899 | `PIG_PARTS` + `PIG_MODEL` |
| 1901–2692 | `SHEEP_PARTS` + `SHEEP_MODEL` |
| 2694–3878 | `ZOMBIE_PARTS` + `ZOMBIE_MODEL` |
| 3880–4158 | `mod tests`: 9 тестов |

### Раскладка после

- `mob/mod.rs` (18): docs, `mod geometry; mod model; #[cfg(test)] mod tests;`
  и `pub use` всех 11 публичных имён: `MobVertex`, `MobQuad`, `MobPart`,
  `MobModel`, `MobError`, `model`, `append_posed_vertices`, `POSE_SCALE`,
  `CORNERS_PER_QUAD`, `QUADS_PER_PART`, `MAX_POSED_VERTICES`. Публичные пути
  `beta_view::mob::X` сохранены (проверено сборкой examples и beta-viewer).
- `mob/model.rs` (3753): константы формы таблиц, типы `Mob*`, `MobError` нет
  (в geometry), `model()` и все четыре таблицы частей/квадов с `MobModel`.
- `mob/geometry.rs` (125): `POSE_SCALE`, `MAX_POSED_VERTICES`, `MobError`
  (+`Display`/`Error`), `append_posed_vertices`, `posed_position`,
  `rotate_axis`. Две последние функции — `pub(super)` ради тестов
  (внутренняя видимость, не публичный API).
- `mob/tests/mod.rs` (27): общие helpers `FIXTURE`, `fixture_parts`,
  `native_parts`, `hex`, `bits`; `mob/tests/model.rs` (121) — 3 теста таблиц;
  `mob/tests/geometry.rs` (145) — 6 тестов позы + `synthetic_part`.

### Строки по файлам

| файл | до | после |
| --- | ---: | ---: |
| `mob.rs` / `mob/mod.rs` | 4158 | 18 |
| `mob/model.rs` | — | 3753 |
| `mob/geometry.rs` | — | 125 |
| `mob/tests/mod.rs` | — | 27 |
| `mob/tests/model.rs` | — | 121 |
| `mob/tests/geometry.rs` | — | 145 |
| итого | 4158 | 4189 (+31) |

`+31` — заголовки/импорты новых файлов, объявления `mod` и реэкспорты; весь
код перенесён без потерь. `git diff -M` видит `mob.rs → mob/model.rs` как
rename на 89 % с чистыми удалениями (−405 строк, 0 добавлений), остальные
файлы — additions. Перенесённые диапазоны сверены скриптом побайтово; отличия
только там, где это механически необходимо:
`pub(super)` + rustfmt-перенос сигнатур `posed_position`/`rotate_axis`,
dedent тестов из `mod tests` на один уровень, путь `include_str!`
(`../../../tests/…` → `../../../../../tests/…`, файл стал глубже на два
каталога) и переписанные `use`.

### Тесты до/после

- `beta-view` lib: 83 → 83, `failed=0`.
- `mob`: 9 → 9, имена функций не менялись; полный путь получил сегмент
  группы: `mob::tests::model::*` (3), `mob::tests::geometry::*` (6) — тот же
  приём, что в B06.
- `beta-viewer`: 574 → 574 passed, `failed=0` (все target'ы).
## MODULARIZE-001-C1 — split `beta-view/src/lib.rs` в `view/` module tree (эта сессия)

- Задача: `MODULARIZE-001-C1` (серия C, исполнитель C1) только. Worktree
  `/home/andrew/173st/modularize-c01`, ветка `agents/modularize-c01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Полностью прочитаны
  `docs/tasks/MODULARIZE-001.md` (включая пример `block.rs`), `AGENTS.md`,
  `docs/workflow.md`; инвентарь `/tmp/opencode/inventory_view.tsv` сверен с
  файлом построчно перед переносом. `config/local.toml` присутствует. Чужие
  worktree/refs/status не трогались; полный `tools/check.py` не запускался.
- **SHA коммита с кодом: `7f8d4cd79223739a1474b7d56d759a74d8f32bfb`**
  (`MODULARIZE-001-C1: split beta-view lib.rs into view module tree`). Этот
  handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы (13): `crates/beta-view/src/lib.rs` (3524 → 96 строк), новые
  `crates/beta-view/src/view/{mod,error,mapping,scene,vertex,camera}.rs` и
  `crates/beta-view/src/view/tests/{mod,scene,mesh,vertex,camera,atlas}.rs`,
  этот handoff. Публичные пути `beta_view::X` сохранены: `lib.rs` содержит
  `mod view; pub use view::*;`, а `view/mod.rs` — `pub use` всех подмодулей.

### Что сделано

- `view/mapping.rs` ← lib.rs 104–136: `BlockStateKey`, `BlockMapping`,
  `impl BlockMapping::is_renderable_cube`.
- `view/error.rs` ← 201–277: `ViewError`, `Display`, `Error`,
  `From<ChunkError>`.
- `view/scene.rs` ← 138–199 (`SceneChunk`, `SceneBounds` + impl), 279–1550
  (`Scene` + весь `impl Scene`: mesh/fluid/portal, collision/motion/spawn,
  `render_light`, `mapping_for`), 1865–1918 (`door_collision`,
  `thin_block_collision`, `partial_block_collision`).
- `view/vertex.rs` ← 1552–1590 (`MeshLimits` + `Default`, `Vertex`, `Mesh`),
  1592–1736 (`glass_face_visible`, `face_delta`, `face_shade`,
  `append_face` (`#[cfg(test)]`), `color_tint`, `append_face_tinted`).
- `view/camera.rs` ← 1738–1863: `Camera` + `impl Camera`.
- `view/tests/*` ← 1604 строки `mod tests` (1921–3524), по домену:
  `mod.rs` — общие helper'ы (`mapping`, `one_block_scene`, `blocks_scene`);
  `scene.rs` — 15 тестов; `mesh.rs` — 16; `vertex.rs` — 1; `camera.rs` — 1;
  `atlas.rs` — 2. Имена тестов и ассерты не менялись, изменились только
  `use`-пути и модуль.
- `lib.rs` сохранил docs, `mod`-декларации, `pub use`, константы 40–102 и
  функции `terrain_tile_uv`/`padded_terrain_uv`.
- Механические правки только трёх видов: (1) `use`/`mod`-обвязка; (2)
  видимость `pub(crate)` у внутренних helper'ов, к которым теперь обращаются
  sibling-тесты: `Scene::render_light`, `door_collision`,
  `thin_block_collision`, `partial_block_collision`, `glass_face_visible`,
  `color_tint`, `append_face_tinted`, `append_face`; (3) `include_str!` пути
  `../../../tests/…` → `../../../../../tests/…` (на один уровень глубже из-за
  переноса в `view/tests/`; файлы существуют). Логика не менялась.
- Проверка переноса: независимый скрипт сравнил поток символов каждого
  нового файла с соответствующими диапазонами `HEAD:lib.rs` (без пробелов,
  после удаления import-заголовков, добавленных `pub(crate)` и нормализации
  `include_str!`-путей) — все 12 групп совпали.

Таблица строк:

| файл | до (lib.rs) | после |
| --- | ---: | ---: |
| `lib.rs` | 3524 | 96 |
| `view/mod.rs` | — | 19 |
| `view/error.rs` | 201–277 | 86 |
| `view/mapping.rs` | 104–136 | 33 |
| `view/scene.rs` | 138–199, 279–1550, 1865–1918 | 1412 |
| `view/vertex.rs` | 1552–1590, 1592–1736 | 187 |
| `view/camera.rs` | 1738–1863 | 130 |
| `view/tests/mod.rs` | 2018–2089 | 82 |
| `view/tests/scene.rs` | 15 тестов | 359 |
| `view/tests/mesh.rs` | 16 тестов | 949 |
| `view/tests/vertex.rs` | 1 тест | 73 |
| `view/tests/camera.rs` | 1 тест | 63 |
| `view/tests/atlas.rs` | 2 теста | 95 |

Тесты: до — 35 в `lib.rs` (всего 86 leaf-имён по `beta-view` targets), после
— те же 35 (86 leaf-имён, diff пустой); изменились только полные пути, e.g.
`tests::mesh::…`.
## MODULARIZE-001-C3 — разрез `beta-viewer/src/menu.rs` на `menu/` (эта сессия)

- Задача: `MODULARIZE-001-C3`; worktree `/home/andrew/173st/modularize-c03`,
  ветка `agents/modularize-c03`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Чужие worktree/refs/status не трогались; `config/local.toml`
  присутствует, игровые файлы не использовались.
- **SHA коммита с кодом: `c60b6923218b0d5aa143d3e514809700e5d4bc3a`**
  (`MODULARIZE-001-C3: split beta-viewer menu.rs into menu/ module tree`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы: удалён `crates/beta-viewer/src/menu.rs` (2766 строк), добавлены
  `crates/beta-viewer/src/menu/{mod,assets,splash,format,layout,primitives,text,draw,tests}.rs`
  (2839 строк суммарно), этот handoff.

### Раскладка

| файл | строк | содержимое |
| --- | ---: | --- |
| `menu/mod.rs` | 53 | docs, `mod`, `pub use`-реэкспорты, `OptionsParent`, `Page`, `CreateWorldView` |
| `menu/assets.rs` | 125 | атлас-константы, `MenuAssets`, `Glyph`, `load/synthetic/label`, `blit`, `glyph` |
| `menu/splash.rs` | 144 | `JavaRandom`, splash-строки/даты, `splash_scale/transform`, `system_epoch_millis` |
| `menu/format.rs` | 70 | `format_last_played`, `civil_from_days`, `format_size_mb`, `world_summary` |
| `menu/layout.rs` | 224 | `Layout` + hit-test/scroll, `PAUSE_*`, `pause_widgets` |
| `menu/primitives.rs` | 127 | `Vertex`, `inside`, `solid_quad`, `draw_button`, `quad`, `quad_gradient` |
| `menu/text.rs` | 135 | `FONT_GLYPH_DRAW_WIDTH`, метрики и отрисовка текста |
| `menu/draw.rs` | 907 | `vertices`, страницы меню, splash-отрисовка, world list |
| `menu/tests.rs` | 1054 | все 36 тестов одним модулем `menu::tests` |

`menu::X` сохранён для всех потребителей (`main.rs`: `MenuAssets`, `Vertex`,
`Layout`, `Page`, `OptionsParent`, `CreateWorldView`, `vertices`, `PAUSE_*`;
`hud.rs`: `Layout`) через `pub use` в `menu/mod.rs`; остальные ранее `pub`
элементы тоже реэкспортированы с `#[allow(unused_imports)]`. Внутри дерева
добавлен только `pub(super)` там, где элемент нужен соседнему модулю или
тестам; `super::hud` заменён на `crate::hud` (менее глубокая вложенность).
Тесты оставлены одним файлом `menu/tests.rs` намеренно: разбиение на
`tests/{layout,draw,...}` изменило бы полные имена тестов, а контракт требует
тот же набор имён.

### Команды и результаты

```text
cargo test --locked --offline -p beta-view --all-targets
  → PASS, exit 0 (lib 83 passed; mob 9/9; examples 3 passed; 0 failed)
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (574 passed, 0 failed)
  → PASS, exit 0 (lib: 83 passed, 0 failed; examples: 0/0/3/0 passed)
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (все unit/example бинари ok, 0 failed)
cargo clippy --locked --offline -p beta-view --all-targets -- -D warnings
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (574 passed, 0 failed, 3 ignored; 36 menu-тестов,
    имена совпадают с baseline)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
git diff --cached --check (перед коммитом)
  → PASS, exit 0
cargo doc --locked --offline -p beta-view --no-deps
  → PASS, без warning'ов
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Полные пути тестов изменились на один сегмент группы; имена функций и тела
  тестов — нет.
- `model.rs` остаётся крупным (3753): это замороженные таблицы native-корпуса;
  дальнейшее дробление по мобам возможно отдельной карточкой, здесь не делалось.
- `posed_position`/`rotate_axis` теперь `pub(super)` внутри `mob`; снаружи
  крейта они недоступны, публичный API не расширялся.
- Путь `include_str!` привязан к глубине файла; при следующей реорганизации
  тестов его снова нужно будет править.

### Следующий шаг

Координатору: принять `2d1ca9eb6c5b0966ea249c2bf4651714274687d0` и этот
handoff. Продолжение серии C по назначению координатора (другие крупные файлы
`crates/**`).
```

### Ограничения

- Раскладка тестов скорректирована по инвентарю: вместо предложенных
  `{mod,scene,camera,vertex}` использованы
  `{mod,scene,mesh,vertex,camera,atlas}`, потому что mesh-тестов 16, а
  atlas/UV-тестов 2. Смешанный тест
  `scene_bounds_duplicate_and_camera_validation` (bounds + duplicate +
  camera) положен в `tests/camera.rs`.
- `include_str!`-пути и `pub(crate)`-видимость — неизбежные механические
  правки при переносе; других отличий от исходного кода нет.
- Ветка локальная, не влита; приёмка и интеграция — за координатором.

### Следующий шаг

Дальше по серии C: разбор следующих крупных файлов `beta-viewer` —
`menu.rs`, `loader.rs`, `inventory_screen.rs` (после merge текущей ветки).
```

До разреза: `menu.rs` 2766 строк, 574 passed / 0 failed / 3 ignored.
После: 9 файлов, 2839 строк (+73: заголовки модулей, импорты, `mod`/`pub use`),
те же 574/0/3 и те же 577 имён тестов.

### Ограничения

- `menu/tests.rs` и сигнатура `draw_button` переформатированы rustfmt после
  снятия одного уровня отступа: изменены только отступы, переносы, скобки
  вокруг двух closure и висячая запятая; токены сверены скриптом, логика не
  менялась.
- `tools/check.py` не запускался по указанию координатора.
- `docs/tasks/status/agy.json` не изменялся: вне владения этой сессии.

### Следующий шаг

Координатор сверяет SHA `c60b692…`, diff `-M` (переносы без правок логики) и
принимает работу; при желании тесты можно разбить отдельной задачей, приняв
смену полных имён.

## SAVE-002-A01 — full save primitives в beta-core и core probe (эта сессия)

- Задача: `SAVE-002-A01` только (A02 viewer и C02 не выполнялись). Worktree
  `/home/andrew/173st/save-full-a01`, ветка `agents/save-full-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка `SAVE-002-C01`
  (коммит `7ca92399bc146111b88c90dfc151beb0318011ee` в codex/verification)
  принята и не переоткрывалась: fixtures `tests/fixtures/save-full/` не
  изменялись (`full.tsv` `7e68d969…fc87`, `native.tsv` `37610e92…a319`),
  `provenance.md` и `tools/parity/save_full_run.py` прочитаны. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не изменялся
  (владение этой сессии его не включает). `config/local.toml` присутствует;
  пользовательский мир только читался/хешировался/копировался в `artifacts/`.
- **SHA коммита с кодом: `578dfb9248c9a41935dd7d99e930033843dd370d`**
  (`SAVE-002-A01: full save primitives and core probe`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы: `crates/beta-core/src/save.rs` (+630),
  `crates/beta-core/src/height_map.rs` (+32),
  `crates/beta-core/src/region_edit.rs` (+140),
  `crates/beta-core/examples/save_full_core_probe.rs` (новый, 1984),
  `crates/beta-core/tests/save_full_core.rs` (новый, 836), этот handoff.
  `crates/beta-core/src/lib.rs` не менялся: новые модули не добавлялись.
  SAVE-001 функции не переписаны: `native_level_tag`, `native_chunk_nbt`,
  `with_native_chunk_fields`, `with_level_metadata`,
  `with_supported_player_fields`, `replace_native`, `replace_local`,
  `height_after_block_edit`/`apply_height_after_block_edit` и их тесты не
  изменялись, только дополнены.

### Что сделано

- `save.rs`:
  - `NativePlayerState` + `NativeInventoryStack` и `native_player_tag`:
    свежий compound в native insertion order `sn.d`/`ls.b`/`gs.b`
    (`Pos eye point, Motion, Rotation, FallDistance, Fire, Air, OnGround,
    Health, HurtTime, DeathTime, AttackTime, Inventory, Dimension, Sleeping,
    SleepTimer, SpawnX/Y/Z`); `SpawnX/Y/Z` только при `spawn=Some`. Inventory
    main 0–35 по возрастанию, затем armor 100–103; stack пишется как
    `Slot,id,Count,Damage` с бит-точными сужениями `i32->i16` (id, Damage) и
    `i32->i8` (Count). `native_player_nbt`, `named_tag_sha256`,
    `player_nbt_sha256` дают точные байты `Data.Player`.
  - `NativeLevelState` + `from_data_fields` (типы `ei`; отсутствие поля даёт
    native default, неверный тип — ошибку), `data_tag`/`root`/`native_level_gzip`:
    поле-набор `ei.a(nu,nu)` (`RandomSeed, SpawnX/Y/Z, Time, SizeOnDisk,
    LastPlayed, LevelName, version, rainTime, raining, thunderTime,
    thundering, Player?`) в native insertion order; `version` штампуется
    `mx` как `19132`.
  - `NativeChunkSaveState`, `native_chunk_needs_save` (`lm.a(Z)`: `p`, затем
    `q && (all ? time != r : time >= r+600)`, затем `o`) и
    `native_quit_plan`: точная симуляция `while (!fd.a(i++)) {}` — первый
    вызов пишет `level.dat`, `kx.a(false,null)` сохраняет не более двух
    dirty чанков в native local-slot порядке, пустой лишний вызов после
    ровно двух сохранённых.
  - Канонические проекции всего сохранения: `chunk_projection`
    (`exact:<sha Level bytes>` либо
    `normalized:<sha>:e=<multiset>:t=<multiset>`),
    `chunks_projection` (25 строк в порядке Python `cz,cx`, absent),
    `regions_projection` (sorted `rx,rz:slot:payload_sha256;...`),
    `last_played_status`, `size_on_disk_status`, `level_dat_old_status`,
    `new_region_status`.
- `height_map.rs`: `scan_chunk_height_map` — точный `lm.b()`/`lm.c()` скан
  (`blocks[base + y - 1]`, старт y=127, map `(z<<4)|x`, минимум `lm.i`).
- `region_edit.rs`: `NativeRegionState` (persistent free-sector state одного
  `qj`, `create_missing` = header 8192, pending header delta) и
  `NativeRegionTransaction` (мультирегион/мультислот, `save_chunk(cx,cz,…)`,
  создание отсутствующего региона, накопление delta). `replace_native`
  переиспользуется без изменений.
- `save_full_core_probe.rs`: строгий парсер `full.tsv` (зеркало
  Java/Python: canonical integers, hex f32/f64 bits, контракты всех 10
  cases), сессия на `--work-root/case-<id>-rust/world`: загрузка 25 чанков и
  `level.dat`, clock/weather, block edits с replay HeightMap, полный player,
  quit-path (`D()` → двухчанковые порции → multi-region transaction),
  rotation `level.dat -> level.dat_old -> level.dat_new`, reload через
  исходный read path, continuation edit+save+reload, `second-save` без
  перечитывания `ei`. Stdout — raw rows протокола `save_full_run.py`;
  `--audit` JSON содержит canonical 11-колоночную строку каждого case и все
  поля, которые читает `save_full_corpus.canonical_row`. Любая поздняя
  ошибка → пустой stdout, exit 2 (rows печатаются только после всех cases).
- `tests/save_full_core.rs` (13 тестов): pinned native `5bb27ead…`/`ef5aba…`
  для player bytes, pinned `level_known` `3438031c…`/`2aa9bb8c…`, round-trip
  level/player/chunk, unknown tags (fresh tree vs preserved), opaque
  entity/tile preservation, HashMap field order, narrowing casts, height
  scan vs replay, quit plan 2-чанковые порции и `p/q/r`, new-region header,
  second-save accumulation, chunk/region projections и статусы.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core
  → PASS, exit 0 (lib 295; все integration-бинари ok, включая новый
    save_full_core 13 passed; 0 failed)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
python3 tools/parity/run.py save --strict --timeout 600   # SAVE-001 regression
  → pass: all canonical save rows match; exit 0
```

Канонический прогон core probe на pristine copy закреплённого мира
(`artifacts/core-a01/run-20261215-223806`, `--now-ms` не задан):

```text
save_full_core_probe --pristine … --work-root … --retained … --audit …
  → exit 0; canonical rows:
    все 10 cases: поля 0–8 (level_known, player bytes, chunks, regions,
    last_played, size_on_disk, level.dat_old, new_region) совпадают с
    tests/fixtures/save-full/native.tsv побайтово/по значению
    (index 9/10 — reload_native/reload_rust — заполняются сторонами по
    протоколу: native `ok/-`, rust `-/ok`)
  → audit: height_scan_mismatches=0 во всех cases;
    new-region first_alloc_delta=12288 (header 8192 + 1 sector);
    second-save point=second, SizeOnDisk source+first delta,
    level.dat_old=first-save; player case dropped field Score
```

Native cross-load написанных core probe копий (`SaveFullVerify` из
закреплённого JAR, по всем 10 cases):

```text
java … SaveFullVerify <JAR> <verify-world> full.tsv <case_id> audit.json
  → all25 ok, cross-region ok, entity ok, player ok, both ok, no-edit ok,
    metadata ok, new-region ok (3 отсутствующих чанка r.0.0 документированы),
    tile-entity ok, second-save ok; exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Core probe не зарегистрирован в `save_full_run.py`: там `PROBE` —
  viewer-путь A02 (`crates/beta-viewer/examples/save_full_probe.rs`). Мои row
  fields/audit совместимы с `parse_oracle_rows`/`canonical_row`, но
  `--canonical` файла нет: canonical строки лежат в audit.
- В `save_full_run.compare_canonical` сравниваются и колонки reload: на
  стадии core probe index 9 = `-`, index 10 = `ok`; runner добивает index 9
  после native cross-verify. Без cross-verify все 10 rows отличаются только
  этими двумя колонками.
- `new-region` теряет 3 незагруженных чанка r.0.0 (native поведение,
  документировано C01); это не продолжение всего мира.
- Численный SizeOnDisk second-save delta в этом мире равен 0 (переиспользование
  секторов); ненулевой delta проверяется формулой/мутациями C01, не этим
  прогоном. `first_alloc_delta=12288` продемонстрирован на new-region.
- HeightMap: map в этом corpus совпадает с полным сканом (0 mismatches), но
  native скан не видит блок на y=127 (`blocks[y-1]`); для правок используется
  принятое SAVE-001 incremental правило, полный скан добавлен отдельно.
- Entities/tile entities сохраняются opaque; runtime-сущности и содержимое
  сундуков/печей вне области. `session.lock` и map storage не моделируются
  (исключены протоколом; `data/` в копиях нет); DIM-1/Nether не читается.
- Unit-тесты и core probe не являются приёмкой; native cross-load подтверждает
  только один 25-чанковый сценарий и один player.

### Следующий шаг

A02: `save_full_probe` в beta-viewer поверх viewer save pipeline (F6 +
reopen/continue) с тем же raw-row/audit контрактом и `save_full_run.py`;
затем C02: `python3 tools/parity/run.py save-full --strict`,
`verify_report.py … --protocol`. Координатору: принять
`578dfb9248c9a41935dd7d99e930033843dd370d` и этот handoff.

## MODULARIZE-001-B06 — тесты → `block/tests/{mod,scene,raycast,edit,relight}.rs` (эта сессия)

- Задача: `MODULARIZE-001-B06` только. Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. B05 принят координатором;
  чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `32df47f5defde9e91889d4cda7813e41e09dc737`**
  (`MODULARIZE-001-B06: split block tests into block/tests by domain`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны: `docs/tasks/MODULARIZE-001.md` (B06 и разбор `block.rs`),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md`;
  `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block/mod.rs`,
  `crates/beta-core/src/block/tests/{mod,scene,raycast,edit,relight}.rs`, этот
  handoff. Другие крейты/файлы не менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- Все **31 тест** перенесены из `block/mod.rs` без переименований, слияний и
  удалений; тела и assert'ы не изменялись (проверено скриптом: для каждого теста
  текст после dedent совпадает с исходным, кроме путей `include_str!`).
- Группировка по модулю, который тест проверяет:
  - `tests/raycast.rs` — 12: `cactus_ray_and_neighbor_break_match_native`,
    `stairs_native_ray_and_break_use_full_selection_cube`,
    `door_ray_bounds_match_native_fixture_and_raycast`,
    `ray_hits_all_six_faces_and_reports_the_exact_full_cube_cell`,
    `native_c01_segments_match_faces_ties_open_endpoints_and_unsupported_slab`,
    `segment_rejects_a_voxel_path_that_exceeds_the_cell_visit_budget`,
    `ray_supports_negative_world_coordinates_and_rejects_unknown_shapes_explicitly`,
    `ray_enforces_five_block_reach_ties_misses_and_unloaded_cells`,
    `sapling_raycast_matches_native_axis_probes`,
    `wheat_raycast_matches_native_axis_probes`,
    `torch_raycast_matches_native_axis_probes_and_break_clears_emitted_light`,
    `construction_and_rays_reject_invalid_bounds_and_nonfinite_vectors`;
  - `tests/edit.rs` — 12: `places_supported_inventory_block_variants`,
    `torch_placement_matches_native_client_fixture`,
    `breaking_sapling_requires_matching_current_state`,
    `breaking_wheat_requires_matching_current_state`,
    `edits_are_atomic_validated_and_report_chunks_to_rebuild`,
    `tallgrass_break_removes_supported_variants_and_rejects_stale_hits`,
    `tallgrass_placement_matches_every_captured_action_row`,
    `tallgrass_placement_keeps_target_when_adjacent_cell_is_occupied`,
    `corner_edits_mark_diagonal_chunk_dirty_for_neighbor_sampling`,
    `three_sequential_breaks_keep_each_in_memory_edit_and_advance_revision`,
    `placement_rejects_unloaded_and_stale_hits_without_partial_mutation`,
    `placement_at_native_build_height_limit_is_rejected_atomically`;
  - `tests/scene.rs` — 4:
    `torch_neighbors_are_removed_only_when_loaded_support_is_lost`,
    `torch_support_removal_matches_native_world_light_and_drop_fixture`,
    `runtime_block_state_batches_are_atomic_and_advance_one_revision`,
    `scene_keeps_original_height_snapshot_through_atomic_block_edit`;
  - `tests/relight.rs` — 3:
    `relight_queue_limit_is_atomic_and_reports_sorted_dirty_state`,
    `relight_marks_loaded_neighbor_whose_mesh_samples_changed_light`,
    `relight_does_not_schedule_unloaded_neighbor_meshes`.
- Смешанные тесты отнесены по доминирующей функции: cactus/stairs/torch_raycast
  (ray + break/relight) → raycast; torch support (torches_losing_support +
  apply/set/relight) → scene; `construction_and_rays...` → raycast (2 из 3
  проверок — raycast, 1 — `BlockSceneBounds::new`).
- `tests/mod.rs` содержит общие импорты `use crate::block::*;`,
  `use crate::chunk::{BlockData, ChunkData};`, `use crate::geometry::Vec3;`,
  объявления `mod edit; mod raycast; mod relight; mod scene;` и общие helpers
  `CUBES`, `scene`, `chunk_with`, `ray`. Каждый файл начинается с
  `use super::*;` и только необходимых ему импортов
  (`raycast.rs`: `BlockData`, `split_block_coord`, `Aabb`; `edit.rs`:
  `face_offset`, `BlockData`, `split_block_coord`; `scene.rs`: `BlockData`).
- `block/mod.rs` теперь 23 строки: docs + `BLOCK_REACH`/`MAX_SCENE_CHUNKS`/
  `MAX_RAY_STEPS`/`MAX_RELIGHT_CELLS` + `mod types; pub(crate) mod …` +
  `pub use scene::BlockScene; pub use types::*;` + `#[cfg(test)] mod tests;`.
- Механическая правка путей: `include_str!("../../../../tests/…")` →
  `"../../../../../tests/…"` (12 мест: 3 edit, 8 raycast, 1 scene), т.к. файлы
  стали на каталог глубже.

### Строки по файлам

| файл | до | после |
| --- | ---: | ---: |
| `block/mod.rs` | 1911 | 23 |
| `block/tests/mod.rs` | — | 45 |
| `block/tests/raycast.rs` | — | 957 |
| `block/tests/edit.rs` | — | 586 |
| `block/tests/scene.rs` | — | 233 |
| `block/tests/relight.rs` | — | 78 |
| `block/types.rs` | 284 | 284 |
| `block/scene.rs` | 172 | 172 |
| `block/edit.rs` | 281 | 281 |
| `block/raycast.rs` | 305 | 305 |
| `block/relight.rs` | 592 | 592 |

Итого по `block/`: 3545 → 3556 (+11: заголовки/импорты пяти новых файлов минус
каркас mod.rs).

### 31/31 тестов

`cargo test -p beta-core --lib -- --list` до и после: 31 тест `block::tests::*`.
Имена функций (последний сегмент) совпадают 31/31, без переименований; полный
путь получает сегмент группы (`block::tests::raycast::…`, `edit`, `scene`,
`relight`) — это следствие раскладки по файлам, предусмотренной планом B06.
Распределение: raycast 12, edit 12, scene 4, relight 3. Lib-тесты: 295 passed.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; lib 295 passed;
    block::tests 31/31)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat --summary (до коммита)
  → mod.rs −1890, пять новых tests/*.rs (+1899); rename нет
    (разрез одного файла на пять), тела тестов сверены скриптом
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Полные пути тестов изменились на один сегмент группы; имена функций и
  содержимое тестов — нет.
- `tests/mod.rs` использует glob `use crate::block::*`, поэтому тесты видят весь
  публичный API `block`; это осознанно (как в примере назначения).
- Пути `include_str!` привязаны к глубине файлов; при следующей реорганизации
  тестов их снова нужно будет править.
- `block/mod.rs` больше не содержит кода: только документация, константы,
  объявления и реэкспорты.

### Следующий шаг

Серия B завершена (B01–B06). Следующее по плану — серия A viewer: A01
(`app.rs`, `save_ui.rs`) после merge `CLIENT-UI-001-A02`, затем волна 1
(A02–A07) и последующие волны. Координатору: принять
`32df47f5defde9e91889d4cda7813e41e09dc737` и этот handoff.

## MODULARIZE-001-B05 — `BlockScene` и его состояние → `block/scene.rs` (эта сессия)

- Задача: `MODULARIZE-001-B05` только (B06 не выполнялся). Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. B04 принят координатором;
  чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `5d6576d55088bdac9af977dd9a78d7c903b4b054`**
  (`MODULARIZE-001-B05: move BlockScene into block/scene.rs`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны: `docs/tasks/MODULARIZE-001.md` (B05 и разбор `block.rs`),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md`;
  `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block/mod.rs`,
  `crates/beta-core/src/block/scene.rs`, этот handoff. Другие крейты/файлы не
  менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- Из `block/mod.rs` в `block/scene.rs` перенесены **байт-в-байт** (сверено
  `diff`, пустой) строки 25–188: `struct BlockScene` и `impl BlockScene` с
  `new`, `bounds`, `revision`, `source_height_map`, `block`,
  `apply_block_states`, `torches_losing_support` — 164 строки.
- Единственные правки перенесённого кода: поля `BlockScene` (`bounds`,
  `chunks`, `revision`) стали `pub(super)` — к ним обращаются sibling-модули
  `raycast` (`bounds`), `edit` и `relight` (`chunks`, `revision`), а раньше они
  были приватны в одном файле. Это внутренняя видимость `block`, публичный API
  не менялся: поля остаются скрытыми снаружи.
- `mod.rs` теперь содержит docs, константы, объявления модулей, реэкспорты и
  тесты: добавлен `pub use scene::BlockScene;` (путь `beta_core::block::BlockScene`
  сохранён), удалены ставшие ненужными импорты `std::collections` и
  `crate::chunk` (в тестовый модуль добавлен
  `use crate::chunk::{BlockData, ChunkData, split_block_coord};`).
- `scene.rs` импортирует `BTreeMap`/`BTreeSet`, `BlockData`/`ChunkData`/
  `split_block_coord` и `super::{BlockEdit, BlockError, BlockSceneBounds,
  BlockSceneChunk, FullCubeStates}`.
- Тесты не редактировались, кроме одного `use`; 31 тест остаётся в `mod.rs`.

### Строки

- До: `mod.rs` 2078 + `scene.rs` 1 + `edit.rs` 281 + `raycast.rs` 305 +
  `relight.rs` 592 = 3257.
- После: `mod.rs` 1911 + `scene.rs` 172 + `edit.rs` 281 + `raycast.rs` 305 +
  `relight.rs` 592 = 3261 (+4: 164 строки перенесены, остальное — заголовок
  scene.rs и правки импортов/реэкспорта в mod.rs). В `mod.rs` осталось ~24
  строки каркаса модуля, остальное (>1880) — тестовый модуль до B06.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; block::tests 31/31,
    имена совпадают с baseline)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat --summary (до коммита)
  → scene.rs +171, mod.rs −171 минус правки импортов; rename нет
    (mod.rs остаётся), перенос подтверждён побайтовым diff диапазона 25–188
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- 31 тест ещё в `mod.rs`; их разнесение по `block/tests/**` — B06.
- При частичном переносе git не показывает rename; доказательство перемещения —
  побайтовое сравнение диапазона.
- Поля `BlockScene` теперь `pub(super)` внутри `block` (внутренняя видимость,
  не публичный API).

### Следующий шаг

B06: тесты `block/mod.rs` → `block/tests/{scene,raycast,edit,relight}.rs` с
общим `block/tests/mod.rs` (перенести и их `use`-импорты: `geometry::{Aabb,
Vec3}`, `chunk::{BlockData, ChunkData, split_block_coord}`,
`super::raycast::face_offset`); после этого `mod.rs` станет только docs +
константы + объявления + реэкспорты. Координатору: принять
`5d6576d55088bdac9af977dd9a78d7c903b4b054` и этот handoff.

## MODULARIZE-001-B04 — break/place/set_block → `block/edit.rs` (эта сессия)

- Задача: `MODULARIZE-001-B04` только (B05–B06 не выполнялись). Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. B03 принят координатором;
  чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `12e5d43fdbe470b0b30c113b082df59710bf02f9`**
  (`MODULARIZE-001-B04: move break/place/set_block edits into block/edit.rs`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны: `docs/tasks/MODULARIZE-001.md` (B04 и разбор `block.rs`),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md`;
  `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block/mod.rs`,
  `crates/beta-core/src/block/edit.rs`, этот handoff. Другие крейты/файлы не
  менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- Из `block/mod.rs` в `block/edit.rs` перенесены **байт-в-байт** (сверено
  `diff`, пустой) строки 191–462: `break_block`, `place_block`,
  `place_torch_from_hit`, `place_from_tallgrass_hit`, `set_block` — 272 строки,
  теперь в отдельном `impl BlockScene`.
- Единственная правка в перенесённом коде: `set_block` стал `pub(super)` —
  его вызывают `apply_block_states` (остаётся в `mod.rs`) и тесты; внутри
  `block`, не публичный API.
- Необходимые `use`-правки: `edit.rs` импортирует
  `crate::chunk::{BlockData, split_block_coord}`,
  `super::raycast::{chunk_neighbor_offsets, face_offset}` и
  `super::{BlockEdit, BlockError, BlockHit, BlockHitKind, BlockScene, FullCubeStates}`;
  из `mod.rs` удалён импорт `self::raycast::{chunk_neighbor_offsets, face_offset}`,
  в тестовый модуль добавлен `use super::raycast::face_offset;` (3 использования).
- Приватные поля `BlockScene` (`chunks`, `revision`) доступны `edit.rs` как
  дочернему модулю `block` без смены видимости.
- Тесты не редактировались, кроме одного `use`; 31 тест остаётся в `mod.rs`.

### Строки

- До: `mod.rs` 2352 + `edit.rs` 1 + `raycast.rs` 305 + `relight.rs` 592 = 3250.
- После: `mod.rs` 2078 + `edit.rs` 281 + `raycast.rs` 305 + `relight.rs` 592 =
  3256 (+6: перенесены 272 строки, остальное — заголовок/импорты/обёртка `impl`
  в edit.rs, −3 строки импорта в mod.rs, +1 импорт в тестах).

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; block::tests 31/31,
    имена совпадают с baseline)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0 (после rustfmt-порядка use в mod.rs)
git diff --check
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat --summary (до коммита)
  → edit.rs +280, mod.rs −276; rename нет (mod.rs остаётся), перенос
    подтверждён побайтовым diff диапазона 191–462
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Сделана только edit-полоса; `BlockScene`/`new`/`block`/`apply_block_states`/
  `torches_losing_support` и тесты остаются в `mod.rs` до B05–B06.
- При частичном переносе git не показывает rename; доказательство перемещения —
  побайтовое сравнение диапазона.
- `set_block` теперь `pub(super)` внутри `block` (видимость расширена ради
  вызова из `apply_block_states` и тестов, публичный API не менялся).

### Следующий шаг

B05: `BlockScene`, `new`, accessors (`bounds`, `revision`, `source_height_map`),
`block`, `apply_block_states`, `torches_losing_support` → `block/scene.rs`
(вызов `set_block` из edit останется через `pub(super)`); далее B06 tests.
Координатору: принять `12e5d43fdbe470b0b30c113b082df59710bf02f9` и этот handoff.

## MODULARIZE-001-B03 — raycast/shapes и ray-edge helpers → `block/raycast.rs` (эта сессия)

- Задача: `MODULARIZE-001-B03` только (B04–B06 не выполнялись). Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. B02 принят координатором;
  чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `883b823e32a06cd311a650728bd382ab2e3bcede`**
  (`MODULARIZE-001-B03: move raycast and ray-edge helpers into block/raycast.rs`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны: `docs/tasks/MODULARIZE-001.md` (B03 и разбор `block.rs`),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md`;
  `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block/mod.rs`,
  `crates/beta-core/src/block/raycast.rs`,
  `crates/beta-core/src/block/relight.rs` (только `use`), этот handoff.
  Другие крейты/файлы не менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- Из `block/mod.rs` в `block/raycast.rs` перенесены **байт-в-байт** (сверено
  `diff`, пустой):
  - `raycast`, `raycast_segment`, `raycast_segment_with_shapes` с doc-комментариями
    в `impl BlockScene` — 191 строка (исходно 192–382);
  - ray-edge helpers `finite`, `floor_i32`, `sign`, `delta_t`, `axis_crossings`,
    `first_t`, `min_axis`, `face_offset`, `chunk_neighbor_offsets`,
    `cell_intersects_xz_bounds` — 99 строк (исходно 658–756).
- **`chunk_neighbor_offsets` имеет одно определение** в `raycast.rs`; видимость
  `pub(super)` (внутри `block`, не публичный API). `mod.rs` использует его через
  `use self::raycast::{chunk_neighbor_offsets, face_offset};`, `relight.rs` —
  через `use super::raycast::chunk_neighbor_offsets;`. `face_offset` тоже
  `pub(super)`, потому что им ещё пользуются edit-методы в `mod.rs` и тесты.
- Необходимые `use`-правки: в `mod.rs` убран импорт `geometry::{Aabb, Vec3}`
  (в тестовом модуле добавлен `use crate::geometry::{Aabb, Vec3};`, иначе 118
  использований `Vec3` и один `Aabb` не компилируются) и добавлен импорт из
  `raycast`; в `relight.rs` один импорт разделён на два. Тела функций и тестов
  не редактировались.

### Строки

- До: `mod.rs` 2644 + `raycast.rs` 1 + `relight.rs` 591 = 3236.
- После: `mod.rs` 2352 + `raycast.rs` 305 + `relight.rs` 592 = 3249 (+13:
  290 строк кода перенесены, остальное — заголовок/импорты/обёртка `impl` в
  raycast.rs, −2 пустые строки в mod.rs, +1 строка импорта в relight.rs).

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; block::tests 31/31,
    имена совпадают с baseline)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0 (после rustfmt-сортировки use в raycast.rs)
git diff --check
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat --summary (до коммита)
  → mod.rs −300, raycast.rs +304, relight.rs +3/−1; rename нет
    (mod.rs остаётся), перенос подтверждён побайтовым diff диапазонов
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Сделана только raycast-полоса; edit/scene и тесты остаются в `mod.rs` до
  B04–B06.
- При частичном переносе git не может показать rename: `mod.rs` остаётся на
  месте; доказательство перемещения — побайтовое сравнение диапазонов.
- `face_offset`/`chunk_neighbor_offsets` теперь `pub(super)` внутри `block`:
  это не публичный API, но видимость расширена относительно прежней приватности
  в одном файле.

### Следующий шаг

B04: `break_block`, `place_block`, `place_torch_from_hit`,
`place_from_tallgrass_hit`, `set_block` → `block/edit.rs` (импортировать
`super::raycast::{face_offset, chunk_neighbor_offsets}`); далее B05 scene,
B06 tests. Координатору: принять
`883b823e32a06cd311a650728bd382ab2e3bcede` и этот handoff.

## MODULARIZE-001-B02 — `RelightEngine` и `relight` → `block/relight.rs` (эта сессия)

- Задача: `MODULARIZE-001-B02` только (B03–B06 не выполнялись). Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. B01 принят координатором;
  чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `8e083f7336514b667ea4f652dadd2dd14565dcd1`**
  (`MODULARIZE-001-B02: move relight engine into block/relight.rs`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны: `docs/tasks/MODULARIZE-001.md` (B02 и разбор `block.rs`),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md`;
  `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block/mod.rs`,
  `crates/beta-core/src/block/relight.rs`, этот handoff. Другие крейты/файлы
  не менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- Из `block/mod.rs` в `block/relight.rs` перенесены **байт-в-байт** (сверено
  `diff`, пустой):
  - `impl BlockScene::relight` с doc-комментарием — 82 строки (исходно 87–168);
  - native-константы `NATIVE_QUEUE_LIMIT`, `NATIVE_REGIONS_PER_CALL`,
    `NATIVE_MAX_REGION_VOLUME`, `NEIGHBORS`, `struct RelightEngine` и весь
    `impl<F> RelightEngine` — 495 строк (исходно 742–1236).
- В `mod.rs` только `use`-правка: удалён ставший неиспользуемым импорт
  `light_queue_model::{Queue, Region}`. `pub(crate) mod relight;` уже объявлен
  в B01, новых объявлений нет.
- `relight.rs` получил заголовок документации и импорты (`BTreeSet`,
  `split_block_coord`, `Queue`, `Region`,
  `super::{BlockScene, MAX_RELIGHT_CELLS, RelightError, RelightResult,
  chunk_neighbor_offsets}`); `MAX_RELIGHT_CELLS` остаётся публичной константой
  в `mod.rs`.
- Публичные пути не менялись: `relight` — inherent-метод `BlockScene`;
  `RelightResult`/`RelightError` по-прежнему доступны как
  `beta_core::block::*` через `pub use types::*`; `RelightEngine` и
  native-константы остаются приватными внутри `block::relight`.
- Тесты не трогались: 31 тест остаётся в `mod.rs` до B06, имена совпадают.

### Строки

- До: `block/mod.rs` 3224 + `block/relight.rs` 1 = 3225.
- После: `block/mod.rs` 2644 + `block/relight.rs` 591 = 3235 (+10: перенесены
  577 строк кода, остальное — заголовок/импорты и обёртка `impl BlockScene` в
  relight.rs минус удалённый импорт в mod.rs).

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; block::tests 31/31,
    имена совпадают с baseline)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0 (после rustfmt-сортировки одного use в relight.rs)
git diff --check
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat --summary (до коммита)
  → block/mod.rs −580, block/relight.rs +590; rename нет (mod.rs остаётся),
    перенос подтверждён побайтовым diff перемещённых диапазонов
## NET-002-A02 — world sync (save/worldgen) и запускаемый beta-server (эта сессия)

- Задача: `NET-002-A02` только (C02/C03 не выполнялись). Worktree
  `/home/andrew/173st/net002-a02`, ветка `agents/net002-a02`; модель SubQ
  Savant 1.4 Free (opencode), без делегирования. Предпосылки `NET-002-C01`
  (native fixtures) и `NET-002-A01` (server core в
  `crates/beta-protocol/src/server.rs`) приняты и не переоткрывались:
  `beta-protocol`, `beta-core`, `Cargo.toml` и `Cargo.lock` не изменялись
  (`git diff` по ним пуст). Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает). `config/local.toml` присутствует; JAR, мир и save пользователя
  не читались и не писались.
- **SHA коммита с кодом: `22c9fe3abf272213a0c5f859528a9d7f5ce3de05`**
  (`NET-002-A02: world sources, edit overlay and runnable beta-server`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/NET-002.md` (раздел A02), handoff
  NET-002-C01 в `docs/handoffs/codex.md`, handoff NET-002-A01 в
  `docs/handoffs/agy.md`, `AGENTS.md`, `docs/workflow.md`, принятый
  `crates/beta-protocol/src/server.rs`, `packet.rs`/`connection.rs`,
  `crates/beta-protocol/tests/server_loop.rs` и релевантные API
  `crates/beta-core/src/{world,region,chunk,worldgen,save,region_edit}.rs`.
- Файлы: `crates/beta-server/src/lib.rs` (runtime), `src/world.rs` (новый),
  `src/main.rs` (новый), `tests/join_flow.rs` (новый), этот handoff.

### Что сделано

- `world.rs`:
  - `SaveWorldSource::new(save_dir, view_radius)`: читает `region/r.X.Z.mcr`
    через `beta_core::region::RegionFile`, чанк — через
    `beta_core::world::load_chunk_nbt`; четыре нативных массива
    (`Blocks/Data/BlockLight/SkyLight`) переносятся в `ChunkColumn` как есть,
    свет сохранённого чанка не меняется. Только чанки `|cx|,|cz| <= radius`
    (join-цикл A01 центрирован на чанк `(0,0)`); отсутствующий регион/слот —
    `Ok(None)`. Region-байты кешируются LRU
    (`DEFAULT_REGION_CACHE = 8`), отрицательные результаты тоже; кеш
    ограничен. `level()` читает `level.dat` (только чтение) через
    `load_level_gzip`.
  - `GeneratedWorldSource::new(seed, view_radius)`:
    `worldgen::generate_chunk(seed, cx, cz, WorldType::Normal)`; bounded
    LRU-кеш колонок (`DEFAULT_GENERATED_CACHE = 128`). Свет: blockLight 0,
    skyLight `0xFF` (`GENERATED_SKY_LIGHT`) — клиентский дефолт свежего
    `uv`-чанка, документированное приближение (worldgen свет не считает).
  - Типизированные ошибки `SaveWorldError { Io, Region, World, Column }` и
    `GeneratedWorldError { WorldGen, Column }`; на границе `WorldSource`
    они конвертируются в `WorldSourceError::Source` (тип ошибки фиксирован
    в `beta-protocol`). Размер region-файла проверяется до чтения.
- `lib.rs`:
  - `EditOverlay`: `BTreeMap<(x,y,z),(id,meta)>` под `Mutex`, жёсткий лимит
    `DEFAULT_MAX_EDITS = 4096`; новая координата сверх лимита —
    `EditError::LimitReached`, обновление существующей разрешено; `y`
    валидируется 0..128, metadata 0..15. `apply(cx,cz,&mut column)`
    применяет только правки своего чанка и сохраняет свет колонки.
  - `OverlayWorldSource` — декоратор `WorldSource`, применяющий overlay к
    каждой отдаваемой колонке (включая поздние join); отсутствующий чанк не
    создаётся.
  - `ServerRuntime::bind/local_addr/overlay/connection_count/tick`: за тик
    принимает соединения до лимита `ServerConfig::max_connections` (32 по
    умолчанию), тикает каждое, чат (`pe`) пересылает остальным клиентам,
    завершённый dig (`jv` status 2) кладёт в overlay и рассылает `tv`
    (`block_id 0, metadata 0`), отклонённую правку отдаёт событием
    `EditRejected`, закрытые соединения удаляет. Broadcast best effort: при
    заполненной ограниченной outgoing-очереди пакет для этого клиента
    теряется, память не растёт.
- `main.rs`: `--bind` (default `0.0.0.0:25565`), `--seed`, `--save`,
  `--view-radius` (0..=32); без `--save` — generated world по seed, с
  `--save` — сохранённый мир (seed/spawn из `level.dat`, только чтение);
  спавн — поверхность чанка `(0,0)`, если сохранённый spawn вне радиуса
  обзора. Цикл 20 TPS (`TICK_DURATION = 50 ms`), поздние тики не
  догоняются. Персистентности нет: чат и правки живут только в памяти
  процесса.

### Команды и результаты (на чистом `22c9fe3`)

```text
cargo test --locked --offline -p beta-server
  → PASS: lib 9, bin 3, join_flow 5, doc 0; 0 failed
cargo test --locked --offline -p beta-protocol
  → PASS: lib 27, connection_loop 4, server_loop 9, doc 0; 0 failed
cargo clippy --locked --offline -p beta-server --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
cargo run --quiet --locked --offline -p beta-server -- --help
  → usage: beta-server [--bind ADDR] [--seed N] [--save DIR] [--view-radius N]
timeout 3 cargo run … -- --bind 127.0.0.1:0 --view-radius 0 --seed 5
  → «beta-server listening on 127.0.0.1:… (view radius 0, seed 5,
    spawn [8, 64, 8])», затем exit 124 (сервер работает до завершения процесса)
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Сделана только relight-полоса; raycast/edit/scene и тесты остаются в
  `mod.rs` до B03–B06.
- При частичном переносе git не может показать rename: `mod.rs` остаётся на
  месте; доказательство перемещения — побайтовое сравнение диапазонов.

### Следующий шаг

B03: raycast/segment/shapes и ray-edge helpers (`finite`, `floor_i32`, `sign`,
`delta_t`, `axis_crossings`, `first_t`, `min_axis`, `face_offset`,
`chunk_neighbor_offsets`, `cell_intersects_xz_bounds`) → `block/raycast.rs`;
далее B04 edit, B05 scene, B06 tests. Учесть: `chunk_neighbor_offsets` теперь
используется и из `relight.rs` через `super`, после переезда в raycast нужен
путь `super::raycast::chunk_neighbor_offsets` (модуль `pub(crate)`).
Координатору: принять `8e083f7336514b667ea4f652dadd2dd14565dcd1` и этот handoff.

## MODULARIZE-001-B01 — каркас `block/` и вынос типов (эта сессия)

- Задача: `MODULARIZE-001-B01` только (B02–B06 не выполнялись). Worktree
  `/home/andrew/173st/modularize-b01`, ветка `agents/modularize-b01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/agy.json` не изменялся (владение этой сессии
  его не включает).
- **SHA коммита с кодом: `de7fd7f31c363eb153ff440946815212ebf20115`**
  (`MODULARIZE-001-B01: split block into block/ module skeleton and types`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/MODULARIZE-001.md` (вся карточка, включая
  серию B и разбор `block.rs`), `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/agy.md`; `config/local.toml` присутствует.
- Файлы: `crates/beta-core/src/block.rs` → `crates/beta-core/src/block/mod.rs`
  (переименование; git -M видит 92 % сходства), новый
  `crates/beta-core/src/block/types.rs`, пустые каркасы
  `block/{edit,raycast,relight,scene}.rs`, этот handoff. Другие крейты и файлы
  не менялись; `beta-viewer` только проверен сборкой.

### Что сделано

- `block.rs` (3493 строки) переименован в `block/mod.rs`: docs, публичные
  константы `BLOCK_REACH`/`MAX_SCENE_CHUNKS`/`MAX_RAY_STEPS`/`MAX_RELIGHT_CELLS`
  и весь оставшийся код остались там.
- В `block/types.rs` перенесены исходные строки 24–298: `FullCubeStates`,
  `RayShape`, `door_bounds`, `RayShapes` + blanket impl, `BlockSceneChunk`,
  `BlockSceneBounds` (+ `new`), `BlockError`, `BlockHitKind`, `BlockHit`,
  `UnsupportedBlock`, `RayResult`, `BlockEdit`, `RelightResult`, `RelightError`.
  Публичные пути `beta_core::block::*` сохранены через
  `mod types; pub use types::*;`.
- Единственные правки перенесённого кода: `BlockSceneBounds::contains` стал
  `pub(super)` (вызывается из `BlockScene` в родительском `mod.rs`). В `mod.rs`
  убраны ставшие ненужными импорты `Error`, `fmt`, `ChunkError`; 12 путей
  `include_str!("../../../tests/…")` заменены на `../../../../tests/…`
  (файл стал на каталог глубже), после чего rustfmt перенёс две длинные строки.
  Логика не менялась.
- Объявлены `pub(crate) mod edit; raycast; relight; scene;` с одной doc-строкой
  в каждом файле; проверено, что они компилируются и проходят clippy без
  предупреждений. `mod tests` не объявлялся: 31 тест остаётся в `mod.rs` до B06.
- Байтовая сверка: тело `types.rs` совпадает с исходными строками 24–298
  (кроме `pub(super)`), остаток `mod.rs` — со строками 299–3493 (кроме путей
  `include_str!` и двух rustfmt-переносов).

### Строки

- До: `block.rs` 3493.
- После: `block/mod.rs` 3224, `block/types.rs` 284,
  `block/{edit,raycast,relight,scene}.rs` по 1; итого 3512 (+19: заголовок
  импортов types.rs +9, четыре файла-каркаса +4, объявления `mod`/`pub use`
  и rustfmt-переносы в mod.rs +6). Ожидаемые планом ~120 строк mod.rs и ~330
  types.rs относятся к концу серии B; сейчас в mod.rs остаются relight,
  raycast, edit, scene и тесты до B02–B06.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core --all-targets
  → PASS, exit 0 (78 test-target summary, все ok; lib 295 passed;
    block::tests 31/31, имена совпадают с baseline до правки)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check (и git diff --cached --check до коммита)
  → PASS, exit 0
cargo check --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (публичные пути beta_core::block::* сохранены)
git diff -M --stat (до коммита)
  → rename block.rs => block/mod.rs (92%), add block/types.rs и 4 каркаса
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- Сделана только первая полоса: типы. `RelightEngine`, raycast/edit/scene-код
  и тесты остаются в `mod.rs` до B02–B06.
- При разрезе одного файла на два git помечает rename только для одного
  приёмника (`mod.rs`, 92 %), `types.rs` показан как новый файл.
- Файлы `block/{edit,raycast,relight,scene}.rs` пока пустые (только doc-строка).

### Следующий шаг

B02: `RelightEngine`, `relight`, native-константы и `NEIGHBORS` →
`block/relight.rs`; далее B03 raycast, B04 edit, B05 scene, B06 тесты.
Координатору: принять `de7fd7f31c363eb153ff440946815212ebf20115` и этот
handoff.
### Что доказано (integration, не native-паритет)

- `join_flow`: join к generated world radius 1 (9 чанков) — на каждый `ef`
  ровно один предшествующий `se(true)`, порядок `rc … ev`; декодированная
  колонка и все 8 секций побайтово равны `generate_chunk` с blockLight 0 /
  skyLight 0xFF.
- Чат от первого scripted клиента доходит до второго; отправителю не
  возвращается.
- `jv` status 2 даёт broadcast `tv` и запись в overlay; повторный join
  получает уже отредактированную колонку (правка применена, свет сохранён).
- Save-backed join на синтетическом регионе (собран
  `region_edit::replace_native` из NBT во временном каталоге, без
  оригинальных миров): отданный `ef` побайтово равен ожидаемой колонке.
- Overlay-лимит end-to-end: при `max_edits = 2` третий dig даёт
  `EditRejected(LimitReached)`, разосланы ровно два `tv`, `len() == 2`.
- Unit: кеши ограничены, чанки вне радиуса — `None`, отсутствующие регионы —
  `None`, битый регион — типизированная ошибка, свет generated-колонок.

### Ограничения

- Unit/integration тесты не являются приёмкой; нативного серверного эталона
  нет (server JAR отсутствует), паритет серверной стороны не заявляется.
- Мир не симулируется: нет сущностей, мобов, физики, тиков мира и
  персистентности; dig принимается только по `jv` status 2 без проверки
  времени/инструмента/расстояния, правка всегда air, свет не пересчитывается.
- Overlay не переживает перезапуск; лимит 4096; правки в незагруженные чанки
  хранятся, но применяются только при появлении чанка.
- Join-радиус A01 центрирован на чанк `(0,0)`: сохранённый spawn
  используется только если его чанк в радиусе, иначе спавн — поверхность
  чанка `(0,0)`; стриминга чанков при движении нет.
- Генерация чанков синхронна в тике join: radius 10 — это 441 чанк (~10 s на
  этой машине); для отладки есть `--view-radius`.
- Чат не эхом возвращается отправителю (клиент показывает своё сообщение
  сам); при заполненной очереди broadcast теряется для медленного клиента.
- Генерированный свет — приближение (block 0, sky 0xFF), не native lighting.
- `--save` читает `level.dat` и region только на чтение; ничего не пишется.

### Следующий шаг

Координатору принять `22c9fe3abf272213a0c5f859528a9d7f5ce3de05` и этот
handoff; C02/C03 выполняют приёмку (`cargo test -p beta-protocol -p
beta-server`, `python3 tools/check.py`, clippy, fmt) и проверяют неизменность
`beta-protocol`/`beta-core`/lockfile. Если понадобится стриминг чанков при
движении, это отдельная карточка на `beta-protocol` server core.

## DIMENSIONS-003-A01 — Rust Hell worldgen в beta-core и Nether probe (эта сессия)

- Задача: `DIMENSIONS-003-A01` только (A02 viewer и C02 не выполнялись). Worktree
  `/home/andrew/173st/nether-a01`, ветка `agents/nether-a01`; модель SubQ Savant
  1.4 Free (opencode), без делегирования. Предпосылка `DIMENSIONS-003-C01`
  принята и не переоткрывалась: fixtures не изменялись (`input.tsv` SHA-256
  `4de7362f783e46784d133458b46fa085dee8caca4674bd86a7fe5762f631cdc1`,
  `native.tsv` `66fc34e005d3c97194d9c7ab49abf9de30c0fd1aa75110cc260bcc5e6da6c9a3`,
  `summary.json` `a6818326…1419`, `provenance.json` `85069357…84f4`,
  `provenance.md` `634b6899…51d7` — совпадают с пинами C01);
  `provenance.md/json` и `tools/parity/nether_run.py` прочитаны. JAR только
  читался (`javap`), не изменялся. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом/тестом/probe: `2eef6bf58caa0ca0a77939820f50a1bc0d3c9f15`**
  (`DIMENSIONS-003-A01: Rust Hell worldgen in beta-core with Nether probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы: `crates/beta-core/src/worldgen.rs` (аддитивно: `WorldType::Hell`,
  `HellGenerator`, `HellNoise`, `GeneratedHellChunkDetail`,
  `generate_hell_chunk_detail`; Normal-путь `generate_chunk_detail`/
  `NativeNoise` не менялся), `crates/beta-core/examples/worldgen_nether_probe.rs`
  (новый), `crates/beta-core/tests/worldgen_hell.rs` (новый), этот handoff.
  Fixtures, `worldgen_probe.rs`, viewer, `Cargo.toml`/`Cargo.lock` не менялись.

### Что сделано

- `WorldType::Hell` аддитивно добавлен; `generate_chunk(seed,cx,cz,Hell)`
  диспатчится в Hell-генератор, `generate_chunk_detail` остаётся
  Normal-специфичным (`NativeNoise` не менялся) и для Hell возвращает
  `UnsupportedWorldType`.
- `HellGenerator` (внутри `worldgen.rs`) повторяет нативный `qn`:
  - конструктор: один `JavaRandom(seed)`, затем семь `uf` в порядке
    `16,16,8,4,4,10,16` (восьмого 8-октавного шума нет);
  - плотность 5×17×5 с константами `684.412`/`2053.236`, делителями
    `80/60/80` и `Math.cos`-формой; интерполяция 4×8×4 в нативном порядке
    (y-подшаг, затем x, затем z); при `y < 32` и плотности `<= 0` — lava
    (`uu.E`, id 11), иначе при плотности `> 0` — hellrock (87);
  - колоночный проход: bedrock floor/ceiling (`127 - rand(5)`, `rand(5)`),
    полоса `y=60..=65` с gravel (13)/hellsand (88), lava sea ниже 64 при
    воздушной вершине, top/filler;
  - Hell caves `pk`: `nextInt(10)`-распределение туннелей и 1/5 gate,
    `y=nextInt(128)`, `start_width*2`, `height_scale=0.5`, тот же random-walk
    скелет, что принятый `carve_caves`, но вырезаются в воздух только
    hellrock/dirt/grass, lava (`uu.D`/`uu.E`) прерывает узел, refill лавы нет.
- `GeneratedChunk` для Hell: blocks 32768, metadata нули (16384 nibble),
  height_map по правилу нативного `lm.b()`, `biomes/temperature/rainfall/
  mixing` — документированные нулевые sentinels (в Незере нет климата/биомов;
  `hd` всегда отдаёт `kd.l`/Hell, `qn` эти массивы не заполняет).
- Найден нативный нюанс: у `am.a` есть отдельная ветка `sy == 1`, которая
  полностью игнорирует y-координату и scale (проверено по байткоду). Поэтому
  `qn.q` (вызов с `109.0134`, `sy=1`) — чисто 2D-шум, и он воспроизводится
  принятым `gen_2d`, а не 3D-вызовом с дробным origin; это записано в
  комментарии. `qn.p` и `qn.r` — 3D-вызовы с `sz=1` (16×16×1).
- Id-факты блоков сверены исполнением закреплённого JAR одноразовой пробой вне
  репозитория: `uu.E=11`, `uu.D=10`, `uu.bc=87`, `uu.bd=88`, `uu.w=3`,
  `uu.v=2`, `uu.G=13`, `uu.A=7`.
- Probe `worldgen_nether_probe.rs`: тот же строгий 4-колоночный TSV-парсер
  (ASCII/LF, финальный LF, ≤8 MiB, ≤100000 строк, канонические десятичные,
  уникальный id); весь ввод разбирается до вывода. Печатает ровно
  13-колоночную `chunk`-строку фикстуры (block ids, metadata, height,
  density f64 bits, p/q/r f64 bits, histogram по возрастанию id).
## NET-002-A01 — Rust server core, server_probe и server_loop tests (эта сессия)

- Задача: `NET-002-A01` только (A02 world sync / `beta-server` binary не
  выполнялся). Worktree `/home/andrew/173st/net002-a01`, ветка
  `agents/net002-a01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Предпосылка `NET-002-C01` принята и не переоткрывалась:
  fixtures не изменялись — `dispatch.tsv` SHA-256
  `d77de3fa2eab8464868c38ef9432d28fd714aafa2643d32a562b5c02671121c7`,
  `loopback.tsv` `d7090bb3e4878da604ef98909781c71d18b2045c18602296d531c8ea9a7a6719`,
  `chunk_apply.tsv` `b2bc861f2c8fe7c790b3d12b4378adb166c1d2c7354837b0d438cf1cdab2e7fb`,
  `provenance.json` `d7007fd6a2306b019404776ceebedb18c1a8e8eda426fd9072763ab6ce415cee`,
  `audit.json` `218cba5dcb173a3a80c9f0c5740e97ca71eeb1d9a0639ebb0496e5e2d2a05aba`.
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json` не
  изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `af5a57b212e1de7515259f0a8ecc5ca35910dd23`**
  (`NET-002-A01: Rust server core, probe and loop tests`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/NET-002.md` (раздел A01), handoff
  `NET-002-C01` в `docs/handoffs/codex.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/agy.md`, `tests/fixtures/network_server/{dispatch,loopback,chunk_apply}.tsv`,
  `provenance.json`, `audit.json`, `tools/oracle/network_server_corpus.py`,
  `crates/beta-protocol/src/{connection,codec,packet,registry}.rs`,
  `crates/beta-protocol/tests/connection_loop.rs`. `config/local.toml`
  присутствует; JAR в Rust-проверках не нужен.

### Файлы

- `crates/beta-protocol/src/server.rs` — заглушка C01 заменена ядром.
- `crates/beta-protocol/examples/server_probe.rs` (новый).
- `crates/beta-protocol/tests/server_loop.rs` (новый).
- этот handoff.

`connection.rs`, `codec.rs`, `packet.rs`, `registry.rs`, `lib.rs`,
`Cargo.toml`, `Cargo.lock` и fixtures не менялись.

### Что сделано

- Публичный API в `server.rs`: `Server`, `ServerConnection`, `ServerConfig`,
  `ServerState`, `ServerEvent`, `ServerError`, `WorldSource`, `ChunkColumn`,
  `WorldSourceError`, `ChunkSection` (плюс `PlayerState` re-export из NET-001);
  `unsafe` нет (workspace `unsafe_code = "forbid"`).
- `Server::bind(addr, ServerConfig, Arc<dyn WorldSource>)`, `local_addr`,
  `accept`, `try_accept`: nonblocking `TcpListener`; слоты соединений
  учитываются CAS-счётчиком, освобождаются в `Drop`; `max_connections`
  превышать нельзя (`ConnectionLimit`). `accept` опрашивает 10 мс.
- `ServerConnection`: bounded reader/writer threads (чтение через
  `decode_next(..., Side::Serverbound)`, запись через `encode_packet`),
  bounded incoming/outgoing `sync_channel`, `tick()`, `send()`, `state()`,
  `username()`, `entity_id()`, `player()`, `peer_addr()`, `join_pending()`,
  `close()`. `close` сначала даёт writer'у дописать очередь (финальный
  `0xFF`), затем закрывает сокет и join'ит потоки.
- Состояния `Handshaking -> LoggingIn -> Playing -> Closed`: `mp` ->
  `mp("-")`; `nz` -> `nz(entity_id, username, seed, dimension)` и join-очередь
  `rc, hg, для каждого чанка радиуса se(true) строго перед ef, eu(20), s,
  последним 0x0D ev`; entity id выдаётся сервером. В `Playing`:
  `ig/af/vh/ev` применяют позу (`PlayerState`) и дают событие, `pe, jv, ho,
  mn, ox, yr` — события (`yr` закрывает), `lz` потребляется без события,
  повторные `mp/nz` -> `UnexpectedPacket`.
- Лимиты: 30 s read timeout, 1 MiB read buffer, ≤100 диспатчей/тик,
  1200-тиковый idle timeout, bounded incoming/outgoing и join-очередь
  (дренится по тикам только в пределах outgoing capacity).
- Политика неподдержанных serverbound пакетов: `UnknownPacketId` /
  `WrongSide` / `UnsupportedPacketId` (и `UnexpectedPacket`) -> `0xFF` с
  ограниченной причиной
  `Internal exception: java.io.IOException: Bad packet id N` (если очередь
  позволяет) и закрытие. Это документированная адаптация: нативный клиент
  отключается сам после `IOException`, серверного эталона нет.
- `WorldSource::chunk(cx, cz) -> Result<Option<ChunkColumn>, WorldSourceError>`;
  `ChunkColumn` хранит четыре нативных массива (blocks 32768, meta/blockLight/
  skyLight по 16384) с индексацией `x*2048+z*128+y` (`nibble index == block
  index`, byte `x*1024+z*64+y/2`), `layout_bytes()` и
  `apply_payload(origin, dims, payload)`; `ChunkSection` — секция 16³ с
  `layout_bytes()`/`apply_payload` (индекс `x*128+z*8+y/2`).
- `server_probe [loopback|chunk]` (без аргумента — оба документа подряд;
  вывод staged, при ошибке stdout пуст): `loopback` поднимает настоящий
  `Server`, ведёт его scripted `ClientConnection` из NET-001 по
  последовательности `mp,nz,pe,ox,ig,af,vh,ev,jv,ho,mn,lz`, затем шлёт
  clientbound-only `hg`; `chunk` строит pattern по функциям координат,
  раскладывает payload нативным layout'ом, хеширует встроенным SHA-256
  (проверен на векторах), применяет и сверяет весь readback; no-`se` control
  не регистрируется и теряется (`li`, значения 0).
## CLIENT-UI-001-A02 — Create World, одноразовый мир и вход через loader с origin Created (эта сессия)

- Задача: `CLIENT-UI-001-A02` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/client-ui-a02`, ветка `agents/client-ui-a02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки
  `CLIENT-UI-001-C01` и `CLIENT-UI-001-A01` приняты и не переоткрывались:
  fixtures не изменялись (`world_create.tsv` SHA-256
  `3e68e70b2d236484744d910cb315144ddf002ade0a9e3f7cf3ad8983f845a075`,
  `layout.tsv` `9e6de6db…57ad`, `settings.tsv` `884ed228…1f1a` — совпадают с
  пинами C01); их контракты не менялись. Чужие worktree/refs/status не
  трогались; `docs/tasks/status/agy.json` не изменялся (владение этой сессии
  его не включает). `config/local.toml` присутствует.
- **SHA коммита с кодом/тестами: `459493d545c83dcb0d0df711f829d4b4c552c68d`**
  (`CLIENT-UI-001-A02: create world page, disposable world staging and
  created-origin entry`). Этот handoff зафиксирован следующим коммитом; его
  SHA выводится Git.
- Прочитаны полностью: `docs/tasks/CLIENT-UI-001.md` (раздел A02), handoff
  `CLIENT-UI-001-C01` в `docs/handoffs/codex.md`, handoff
  `CLIENT-UI-001-A01` в `docs/handoffs/agy.md`, `AGENTS.md`,
  `docs/workflow.md`, `tests/fixtures/client_ui/{world_create.tsv,layout.tsv,provenance.md}`.

### Файлы

- `crates/beta-viewer/src/world_create.rs` (новый) — `fp.b`-санитизация,
  seed-политика, создание мира, snapshot, `WorldOrigin`, `ensure_player_compound`.
- `crates/beta-viewer/src/create_world_screen.rs` (новый) — геометрия `fj`,
  состояние полей name/seed, клики и переходы страницы.
- `crates/beta-viewer/src/menu.rs` — `Page::CreateWorld`, отрисовка страницы,
  `Layout::world_list_create`, hit-test Create в списке миров.
- `crates/beta-viewer/src/main.rs` — `Screen::CreateWorld`, ввод текста,
  создание/вход в мир, `save_origin` в App и проверка префикса snapshot при
  сохранении.
- `crates/beta-viewer/tests/world_create.rs` (новый) — 15 тестов по fixtures.
- `lib.rs`, `Cargo.toml`, `Cargo.lock` и fixtures не менялись: новые модули
  объявлены в бинарном crate, интеграционный тест подключает их через
  `#[path]`.

### Что сделано

- **Create World page.** `Page::CreateWorld` открывается кнопкой Create в
  списке миров (`Layout::world_list_create` = нативный прямоугольник
  `w/2+4, h-52, 150x20`). Геометрия ровно из `layout.tsv`: title
  `(w/2, h/4-40)`, name field `(w/2-100, 60, 200, 20)` max 32, seed field
  `(w/2-100, 116, 200, 20)` без лимита, подписи на `47/85/104/140`, Create id 0
  `(w/2-100, h/4+108)` и Cancel id 1 `(w/2-100, h/4+132)`, обе `200x20`.
  Текст поля рисуется у `(x+4, y+6)`, у фокусированного поля курсор 1x8,
  длинный текст сдвигается влево.
- **Ввод.** Native `ro` Beta 1.7.3 не имеет курсора: символы добавляются в
  конец, backspace удаляет последний; name ограничен 32 UTF-16 units, seed
  без лимита. Tab переключает поля — явно документированное расширение
  viewer (в native экране нет focus walk). Escape = Cancel → список миров;
  `transition(Action::Cancel)` закреплён тестом как `BackToWorldList`.
- **Папка.** `resolve_folder`: native trim (только code units `<= U+0020`),
  15 символов `fp.b` → `_`, пусто → `World`, затем `-` пока папка существует
  (проверяются и Prism `saves/`, и `artifacts/viewer/created`, только чтение).
  Дополнительно Rust отвергает `.`, `..`, пустое имя и >64 UTF-16 units
  (`validate_folder`), чтобы collision-loop не вышел из каталога.
- **Seed.** `resolve_seed`: пусто → `JavaRandom::next_long`, `0` → random,
  число → как есть, иначе `(long) String.hashCode()`; без trim, как native
  `Long.parseLong` (fixture `' 123 '` → 31062094, `'0x10'` → 1546855).
- **Создание мира.** Только под `artifacts/viewer/created/<folder>`.
  `create_world` пишет `data/`, `session.lock` (8 байт), 25 чанков
  spawn-центрированного окна 5x5 через `worldgen::generate_chunk` и
  `level.dat`. Level Data: `RandomSeed, SpawnX/Y/Z, Time=0, LevelName,
  rainTime/raining/thunderTime/thundering`, а `SizeOnDisk/LastPlayed/version
  =19132` добавляет принятый `beta_core::save::with_level_metadata`; gzip
  через `gzip_nbt`, атомарно `level.dat_new` → `level.dat` (при наличии
  старого — через `level.dat_old`). Player NBT не пишется. Чанки собраны
  `NativeChunkState`/`native_chunk_nbt` (TerrainPopulated=false, пустые
  Entities/TileEntities), region-файлы — `region_edit::replace_native` от
  пустого заголовка. Spawn — ограниченный скан одной колонки (0,0) сверху
  вниз, явно не native spawn search. Освещение — ограниченный колоночный
  проход: sky 15 до первого светонепроницаемого блока, ниже 0; block light 0;
  явно не native light engine.
- **Snapshot и вход.** `snapshot_created_world` копирует только `level.dat` и
  region-файлы в `world-create-<stamp>` с маркерами
  `.world-input-copy`/`.region-input-copy` и манифестом
  `.preview-source-hashes.tsv`; каждый файл хешируется до/после копирования,
  symlink/спецфайлы и лишние записи отвергаются. Вход идёт через существующий
  `load_world_app`/`load_scene_for_selected_world_with_edit_data`; safety
  проверки `world_select` не ослаблены (новый путь их не обходит).
- **Save origin.** `WorldOrigin::{Selected, Created}`; App хранит
  `save_origin`, сохранение принимает snapshot только своего префикса
  (`world-select-` / `world-create-`). Для Created origin при сохранении
  пустой `Data.Player` добавляется перед принятым bounded writer'ом
  (native `gs.d` пишет Player с нуля, Rust-writer редактирует существующий);
  иначе сохранение из созданного snapshot падало бы на `MissingField`.

### Команды и результаты

```text
cargo test --locked --offline -p beta-core
  → PASS: 429 passed, 0 failed (все цели, включая doc-tests)
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
  → PASS, exit 0
cargo test --locked --offline -p beta-protocol
  → PASS: lib 27, connection_loop 4, server_loop 9, doc 0; 0 failed
cargo clippy --locked --offline -p beta-protocol --all-targets -- -D warnings
  → PASS, exit 0 (без предупреждений)
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS: 33 test target, 0 failed
    (bin beta-viewer: 292 passed, 0 failed, 3 ignored;
     tests/world_create.rs: 15 passed; lib и examples без падений)
cargo test --locked --offline -p beta-viewer --test world_create
  → PASS: 15 passed, 0 failed
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
cargo test --locked --offline -p beta-protocol --all-targets
  → PASS: дополнительно server_probe 3 unit-теста (SHA-256 vectors,
    handler table, pattern) и network_probe 9
cargo build --locked --offline -p beta-protocol --examples
  → PASS
./target/debug/examples/server_probe loopback | cmp - tests/fixtures/network_server/loopback.tsv
  → byte-identical; 5 повторных прогонов дали один SHA-256 d7090bb3…6719
./target/debug/examples/server_probe chunk | cmp - tests/fixtures/network_server/chunk_apply.tsv
  → byte-identical; SHA-256 b2bc861f…e7fb
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением A01).

### Сравнение с native fixture

```text
head -25 tests/fixtures/dimensions_nether/input.tsv | worldgen_nether_probe > rust_25.tsv
tail -5  tests/fixtures/dimensions_nether/input.tsv | worldgen_nether_probe > rust_5.tsv
cat rust_25.tsv rust_5.tsv | cmp - <(grep '^chunk' tests/fixtures/dimensions_nether/native.tsv)
```

- **PASS: побайтово равны**, ровно те же батчи 25+5, что у `nether_run.py`
  (`chunk_rows_bytes`). SHA-256 обеих сторон:
  `993ba871975d5c6a5357608559701bdbcea5a21009f425caf90426f655b9146f`.
  Полный `native.tsv` (`66fc34e0…c9a3`) дополнительно содержит заголовки
  документов и `wd`-строку; они сравниваются отдельно C02 и в A01 не
  генерируются.
- `crates/beta-core/tests/worldgen_hell.rs` дополнительно реплеит все 30 строк
  фикстуры (каждый массив, включая density/p/q/r по raw bits, height,
  metadata и histogram) и контрактные sentinels; **6/6 тестов PASS**.

### Ограничения

- Unit-тесты не заменяют native-паритет: доказательство — C01-фикстура (30/30
  строк совпали), но это один закреплённый срез.
- Populate Незера не реализован: в сгенерированных чанках нет glowstone, огня,
  грибов и lava springs.
- Нет viewer-переключения измерения (A02), нет загрузки/сохранения `DIM-1`,
  region и `level.dat`.
- `height_map` вычисляется правилом `lm.b()`, но сам `qn.b(II)` нативно `lm.b()`
  не вызывает (height после getChunk нулевой); как и в фикстуре, он посчитан
  явно.
- Metadata всегда нулевая: `qn` не пишет nibble-массив.
- `biomes/temperature/rainfall/mixing` — нулевые sentinels, а не климатические
  значения; probe их не печатает.
- Только закреплённый client JAR; server JAR, мир и save не читались.
  Платформа: Linux/amd64, JDK 17.

### Следующий шаг

C02: `python3 tools/parity/run.py nether --strict` (probe теперь существует,
ожидается `pass` вместо `not_implemented`) и
`python3 tools/parity/verify_report.py artifacts/parity/nether/run-*/report.json
--protocol`; затем A02 (viewer dimension switch) и `python3 tools/check.py`.
Координатору: принять `2eef6bf58caa0ca0a77939820f50a1bc0d3c9f15` и этот handoff.
### Сравнение с fixtures

- `loopback.tsv`: весь документ (header с JAR SHA, `seq`, 11 dispatch-строк без
  `lz` и `disconnect 04 disconnect.genericReason Internal exception:
  java.io.IOException: Bad packet id 4`) совпал побайтово; порядок событий
  сервера `02,01,03,09,0a,0b,0c,0d,0e,10,65` закреплён, `lz` не дал события.
- `chunk_apply.tsv`: все 3 строки совпали побайтово; payload SHA-256
  `9773f29a…27ac` (81920 B), `a70809f8…a1ec` (10240 B) и `1556a12e…e39`
  (10240 B) вычислены из построенного payload, а не взяты из фикстуры;
  pinned значения прочитаны из применённой колонки; no-se — `li`/`lost`.
- `dispatch.tsv`: unit-тест сверяет все 57 строк с `registry` и ровно 21
  in-scope id с их handler'ами (`lz` -> `-`, `af/vh/ev` -> `a(ig)`) и
  arg_class.

### Ограничения

- Server JAR отсутствует; loopback-сценарий адаптирован по направлению:
  сервер отвечает `0xFF`, нативный клиент отключался сам. Это не нативный
  паритет серверной стороны, а проверка принятого клиентского контракта.
- Нет online-mode/session auth (всегда `mp("-")`), шифрования и stream-
  сжатия; zlib только внутри `0x33`.
- Нет симуляции мира: `pe/jv/ho/mn/ox` только событиями, block edits не
  применяются, нет сущностей/мобов/тиков мира/персистентности.
- `s` уходит с пустой рукой (slot 0, item 0), `ev` — спавн-поза
  (`x+0.5, y, y+1.62, z+0.5`); нативного серверного эталона этих значений нет.
- Traffic class 24 нативно не применяется: в std нет портируемой опции;
  write timeout использует то же 30 s значение, чтобы writer был ограничен.
- A02 не выполнялся: `beta-server` binary и world sources отсутствуют;
  сгенерированные чанки должны сами выставлять skyLight `0xFF` (наш
  `ChunkColumn::new` нулевой, как beta-core chunk storage).

### Следующий шаг

A02: `SaveWorldSource`/`GeneratedWorldSource`, `beta-server` main (20 TPS,
broadcast чата и правок) и `join_flow.rs` поверх этого API. Координатору:
принять `af5a57b212e1de7515259f0a8ecc5ca35910dd23` и этот handoff.
```

Xvfb smoke (окружение с Xvfb):

```text
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 tools/viewer_smoke.py --binary target/debug/beta-viewer \
  --enter-world --single-window --output artifacts/viewer-smoke-a02
  → PASS: window_switch before=[4194306] after=[4194306], same_window=true,
    single_window=true, 854x480 до и после; выбранный мир открылся
```

Дополнительно (незакоммиченный throwaway-скрипт в `/tmp`, не часть
приёмки): клики Singleplayer → Create New World → Create в Xvfb реально
создали мир и вошли в него; окно то же (`same_window=true`), лог содержит
`viewer.create … folder=New World- … seed=6676283647665755433 spawn=[0, 64, 0]
size_on_disk=135168 chunks=25` и `viewer.start … saved_player=false`, scene
`chunks=25`. Папка получила `-`, потому что `New World` уже есть в Prism
(чтение, не запись).

### Ограничения

- Генерация ограничена terrain-проходом: без population, структур, руд,
  деревьев, entities, tile entities и player NBT; spawn и освещение явно не
  native parity. Полный light engine, пещерное освещение и погодные значения
  не моделируются (`rainTime=0`, без дождя).
- Созданный мир не попадает в список миров и живёт только в
  `artifacts/viewer/created`; после перезапуска его можно открыть только
  повторным Create с тем же именем (папка получит `-`). Сохранение в Prism
  `saves/` не делается.
- Юнит- и интеграционные тесты не являются приёмкой: native pixel parity для
  Create World нет, страница Create World не покрыта закреплённым Xvfb
  smoke-инструментом (в нём нет соответствующего сценария); вход в созданный
  мир проверен loader-тестом и дополнительным throwaway smoke.
- Save origin проверен на уровне принятых примитивов (`ensure_player_compound`
  + `prepare_native`), а не полным F6-сохранением из созданного мира под GPU.
- `LastPlayed`/timestamps регионов берутся от часов; тесты передают
  фиксированное время.

### Следующий шаг

C02: принять `459493d545c83dcb0d0df711f829d4b4c552c68d` и этот handoff,
повторить acceptance-прогон (`cargo test -p beta-viewer --all-targets`,
`world_create`, clippy, fmt, smoke) и сверить созданный snapshot с loader.
Координатору: интегрировать SHA в `main` после проверки.

## CLIENT-UI-001-A01 — одно окно, Options из меню и pause, подключение invert/difficulty/sensitivity (эта сессия)

- Задача: `CLIENT-UI-001-A01` только (A02 Create World и C02 не выполнялись).
  Worktree `/home/andrew/173st/client-ui-a01`, ветка `agents/client-ui-a01`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `CLIENT-UI-001-C01` принята и не переоткрывалась: fixtures не изменялись
  (`layout.tsv` 156 строк, `settings.tsv` 173, `world_create.tsv` 67);
  `provenance.md` прочитан. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом/тестами/инструментами: `e8508c379ead58065edc4cacab9998ba5eb531d2`**
  (`CLIENT-UI-001-A01: single window, options screen and native mouse settings`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/CLIENT-UI-001.md` (раздел A01),
  handoff `CLIENT-UI-001-C01` в `docs/handoffs/codex.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`,
  `tests/fixtures/client_ui/provenance.md`; `config/local.toml` присутствует.

### Файлы

- `crates/beta-viewer/src/settings.rs` (новый) — kv-эквивалент настроек.
- `crates/beta-viewer/src/options_screen.rs` (новый) — геометрия/действия `co`.
- `crates/beta-viewer/src/menu.rs` — страницы Options и Pause, hit-test
  Options-кнопки главного меню, slider-knob, статусная строка.
- `crates/beta-viewer/src/controller.rs` — `native_mouse_scale`/`px.b(F)`,
  invert dy, удалён захардкоженный `0.15`.
- `crates/beta-viewer/src/main.rs` — `Screen`/`Client`, одно окно и один
  `run_app_on_demand`, pause, overlay Options через мировой surface.
- `crates/beta-viewer/src/lib.rs` — `pub mod settings; pub mod options_screen;`.
- `crates/beta-viewer/tests/client_ui_options.rs` (новый) — пины по fixtures.
- `tools/viewer_smoke.py` — `--single-window`, `--options`, `--pause-options`,
  `--pause-quit`, клавиши через XTest, проверка id/количества окон и размера.
- `hud.rs` не менялся: guiScale в игре по-прежнему auto-scale (ограничение карточки).

### Что сделано

- **Одно окно.** `enum Screen { MainMenu, WorldList, Options(OptionsReturn),
  Pause, InGame }` и `struct Client`, реализующий `ApplicationHandler`.
  `resumed` один раз создаёт окно и меню-GPU; `run()` заканчивается одним
  `event.run_app_on_demand(&mut client)`. При Play загрузка выполняется
  синхронно (перед ней рисуется кадр меню), `App` создаётся с тем же
  `Arc<Window>`, размер окна не меняется. `App` больше не
  `ApplicationHandler`: `Client` вызывает `handle_window_event`,
  `handle_device_event`, `about_to_wait`, `frame`.
- **GPU.** `GpuCore` создаётся один раз: один `wgpu::Instance`, adapter,
  device и queue на всю сессию; `ChooserGpu` и `Gpu` создают только свой
  `Surface`+config. На одном окне одновременно существуют ровно один surface:
  при входе в мир меню-surface освобождается, при выходе в title создаётся
  заново (device не пересоздаётся вообще). Эксперимент с двумя surface на
  одном окне дал `Surface::configure: Invalid surface`, поэтому pause/Options
  рисуются через мировой surface (`App::render_menu_overlay`), как в плане
  карточки.
- **Pause.** Escape в игре (когда не открыт inventory/crafting/furnace)
  открывает `oz`-экран: кнопки 4 Back to game, 0 Options..., 1 Save and quit
  to title, 5 Achievements, 6 Statistics по native-координатам; Back/Options/
  Save работают, achievements/statistics дают явный статус.
- **Options.** Пять виджетов `150x20` с id `ht` ordinal (MUSIC 0, SOUND 1,
  INVERT_MOUSE 2, SENSITIVITY 3, DIFFICULTY 9; исправление C01: 4 — индекс
  цикла, не id), Video 101 / Controls 100 / Done 200 `200x20`. Slider:
  `clamp((mouseX-(x+4))/(width-8),0,1)`. Done 200 сохраняет и возвращает к
  родителю (главное меню или pause); Video/Controls рисуются, но клик даёт
  «not implemented» статус. Подписи совпадают со всеми 11 pinned `kv.c(ht)`
  строками (`Music: OFF`, `Sensitivity: *yawn*`, `HYPERSPEED!!!`,
  `Difficulty: Peaceful/Easy/Normal/Hard`, …).
- **settings.rs.** `GameSettings { music, sound, invert_mouse, sensitivity,
  difficulty }` и `Options`, сохраняющий все непромоделированные строки
  verbatim в исходном порядке; дубликат modeled-ключа оставляет последнее
  значение; malformed modeled-строка сохраняется, а не теряется; недостающие
  modeled-ключи дописываются при сериализации. Чтение Prism `options.txt`
  только как seed (`load_seeded`), запись только в
  `artifacts/viewer/options.txt` или `BETA_OPTIONS_FILE`;
  `check_not_prism` отказывает пути внутри Prism.
- **Подключение.** `invertYMouse` инвертирует знак dy перед камерой;
  `difficulty` идёт в существующее поле `App::difficulty` и меняется на лету;
  `sensitivity` идёт в `apply_native_mouse_delta` через закреплённую
  `px.b(F)`: `f=0.6*s+0.2; scale=f*f*f*8`, вместо `0.15`.

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS: 548 passed, 0 failed (32 test targets)
cargo test --locked --offline -p beta-viewer --test client_ui_options
  → PASS: 5 passed, 0 failed
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS (no warnings)
cargo fmt --all -- --check
  → PASS
git diff --check
  → PASS
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 tools/viewer_smoke.py --binary target/debug/beta-viewer \
  --enter-world --single-window --output artifacts/viewer-smoke-client-ui
  → PASS: window_switch before=[4194306] after=[4194306],
    same_window=true, single_window=true,
    window_size=854x480, window_size_after=854x480
```

Дополнительно (не входит в обязательную команду): тот же smoke с
`--options --pause-options` прошёл переходы options/options-done, pause,
pause-options, pause-again, world-resumed; с `--pause-quit` — title-again
(меню-surface создан заново после удаления мирового), во всех прогонах одно
окно id `4194306`.

Prism `options.txt` до/после: `8af778cdbaa31ff9a2c45fadb3c997a7a1687e8e8a4bea22e3783080cf15af01`
(sha256sum -c OK); viewer писал только в `artifacts/viewer/options.txt`.

Полный `python3 tools/check.py` намеренно не запускался (запрещено карточкой).

### Ограничения

- Pause/Options overlay рисует native dirt-background экрана на очищенном
  surface, а не замороженный мир под полупрозрачным градиентом; pixel parity нет.
- Нет аудиомикшера: music/sound только сохраняются. guiScale в игре не
  применяется (HUD auto-scale), `hud.rs` не менялся.
- Video Settings (`nj`) и Controls (`up`) не реализованы: только кнопки и
  явный статус. Create World (`fj`) и варианты `Screen::CreateWorld/Loading`
  относятся к A02.
- `lastServer:example.com:25565` сохраняется целиком как неизвестная строка,
  тогда как native `kv` теряет порт; это следствие требования «сохранять
  неизвестные ключи», а не паритета с `kv`.
- Очень маленькие f32 сериализуются как Rust `Display` (`0.000001`), а не
  Java `Float.toString` (`1.0E-6`); значения слайдеров в [0,1] это не задевает.
- Pause останавливает тики мира (как singleplayer native); сетевые экраны,
  stats и achievements вне scope.
- Чувствительность проверена формулой и scale-bits, но не native-исполнением
  `px.b(F)` (C01 закрепил байткодом, не JVM-прогоном).

### Следующий шаг

A02: `create_world_screen.rs`/`world_create.rs` по `world_create.tsv` и
`layout.tsv`, staging `level.dat` + 5×5 spawn-chunks, вход через loader и
origin `Created`; затем C02: повторный прогон acceptance и сверка с native.
Координатору: принять `e8508c379ead58065edc4cacab9998ba5eb531d2` и этот handoff.

## PRESENT-005-A01 — chest layout и bounded runtime в beta-viewer lib (эта сессия)

- Задача: `PRESENT-005-A01` только (A02 и C02 не выполнялись). Worktree
  `/home/andrew/173st/present005-a01`, ветка `agents/present005-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `PRESENT-005-C01` принята и не переоткрывалась: fixtures не изменялись
  (`slots.tsv` SHA-256
  `d0cb838af25efe9aebc057d5e4e28ccf72ffa589867b7dee735cc8f0d8b5e88f`,
  `layout.tsv` `3ffbbff8b1f87db286d92e64ea4ce707ac8c4c4e80ab6b87f74dbb4d66e0a700`
  — совпадают с пинами C01). Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом: `aaf7e5d2b890301e9bc2b17166b6e55cd32ab381`**
  (`PRESENT-005-A01: chest layout and bounded runtime`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-005.md` (раздел A01), handoff
  PRESENT-005-C01 в `docs/handoffs/codex.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/agy.md`, `tests/fixtures/container_ui/{slots.tsv,layout.tsv,provenance.md}`,
  `chest_view.rs`, `chest_nbt.rs`, `chest_session.rs`, `chest_transfer.rs`,
  `items.rs`, `furnace_runtime.rs` (образец bounded runtime). `config/local.toml`
  присутствует; JAR в Rust-тестах не нужен.
- Файлы: `crates/beta-viewer/src/chest_view.rs`,
  `crates/beta-viewer/src/chest_runtime.rs` (новый), две строки
  `pub mod chest_runtime;`/`pub mod chest_view;` в
  `crates/beta-viewer/src/lib.rs`, `crates/beta-viewer/tests/chest_view.rs`,
  `crates/beta-viewer/tests/chest_runtime.rs` (новый), этот handoff.
  `main.rs`, `hud.rs`, `Cargo.toml`, `Cargo.lock` и остальные модули не
  менялись. `main.rs` не объявляет `mod chest_view`.

### Что сделано

- `chest_view` теперь модуль библиотеки `beta_viewer` (зависит только от
  `beta_core`); integration-тест использует `beta_viewer::chest_view`, а не
  `#[path]`.
- `ChestLayout` получил `scale: u32`; `layout(width,height,scale)` центрирует
  панель по нативному целочисленному делению logical size
  (`width/scale`, `height/scale`), панель `176x168`, upper `176x71`, lower
  `176x96` со сдвигом `y+71`, 63 слота 16x16 в нативных координатах
  `cd`/`lw`. Публичные `UPPER_UV=(0,0)` и `LOWER_UV=(0,126)` пиннят UV
  `/gui/container.png`.
- `hit_test` использует нативную рамку `[slot-1, slot+17)` GUI-пикселей:
  16x16-ячейка плюс `scale`-пиксельный margin со всех сторон. Соседние рамки
  точно стыкуются без перекрытий.
- `ChestView::return_cursor(&mut Inventory) -> bool`: атомарно вставляет
  курсор через `Inventory::insert`, очищает его только при полном успехе; при
  полном инвентаре курсор и view не меняются. `focus_lost` делает то же и
  закрывает view (закрытый view игнорирует клики); при неудаче view остаётся
  открытым с курсором.
- `chest_runtime`: `BTreeMap<ChestPos, Tag>`, не более `MAX_CHESTS=8`.
  `empty_chest(pos)` — валидный пустой `Chest` compound (`id/x/y/z/Items`).
  `ensure` создаёт только отсутствующий; при заполнении вытесняет один
  pristine (все 27 слотов пусты), иначе атомарный `Capacity`. `open` строит
  view из клона, `commit` заменяет tile (отказ при курсоре или чужой позиции),
  `len`/`is_empty`/`new`/`Default`.
- `commit` при удержанном курсоре возвращает
  `InvalidSource(ChestError("cursor held"))`: отдельного варианта ошибки
  карточка не задаёт.
## TEXTURE-GRID-001-A01 — padded terrain atlas и per-tile mip-обновление (эта сессия)

- Задача: `TEXTURE-GRID-001-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/texture-grid-a01`, ветка `agents/texture-grid-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/agy.json` не изменялся (владение этой сессии
  его не включает).
- **SHA коммита с кодом: `c7dfc823f4a864a57dbb69b2064d15315e4f3719`**
  (`TEXTURE-GRID-001-A01: padded terrain atlas with per-tile mip updates`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/TEXTURE-GRID-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`, `config/local.toml`.
- Файлы: `crates/beta-view/src/lib.rs` (padded-константы и UV-помощники,
  аддитивные тесты), `crates/beta-viewer/src/main.rs` (padded атлас, мипы,
  sampler, анимация, переключение bind-группы, тесты), этот handoff.
  `tests/fixtures`, `shader.wgsl`, `texture_animation.rs`, `Cargo.toml`,
  `Cargo.lock` и зависимости не менялись.

### Что сделано

- **Padded-атлас 512×512**: каждый нативный 16×16 тайл скопирован в центр
  ячейки 32×32; гуттер 8 px по всем сторонам клонирует края тайла
  (`PaddedAtlas::from_native`). Индекс тайла не менялся: тайл `t` → ячейка
  `(t%16, t/16)`.
- **Мипы**: цепочка 0..=4 (512…32) строится box-усреднением 2×2 по padded
  атласу; границы ячеек чётные на каждом уровне, поэтому усреднение никогда не
  пересекает границу ячейки (`downsample_half`, тест на однотонных тайлах).
  Уровень 4 — последний: ячейка 2×2, дальше тайлы слились бы.
- **UV-помощники в beta-view**: `terrain_tile_uv(tile)` даёт
  `u0=(tx*32+8)/512`, `u1=u0+(16−0.01)/512` (и v аналогично);
  `padded_terrain_uv(native)` переводит любой нативный UV в padded-схему
  (`tile=floor(u*16)`, offset сохраняется, вычисление в f64, чтобы границы
  текселей не переползали в соседний тайл). Тест проверяет, что на всех
  границах текселей и на углах тайла nearest выбирает тот же content-тексель,
  а bilinear-выборка на каждом LOD остаётся внутри своей ячейки.
- **Один точка конверсии для section mesh**: все UV-продюсеры beta-view
  (кубы, fluid, portal, торч, растения, ступени, …) по-прежнему выдают
  нативные UV, пиннутые native-fixtures; `pack_opaque_mesh` в `main.rs`
  применяет `padded_terrain_uv` только при `BETA_TEXTURE_MIPMAPS=1`. Поэтому
  все прежние fixture-тесты остались зелёными без ослабления сравнений.
- **Две копии атласа**: нативный 256×256 атлас остаётся для HUD-иконок, воды,
  портала, дропов и оверлея разрушения (их UV нативные); padded 512×512
  биндится только opaque terrain draw через отдельную bind-группу.
- **Анимация**: на каждый тик обе цепочки (нативная tile-isolated и padded)
  перестраивают все уровни только у анимированных тайлов
  (`NativeAtlasMips::update_tile`, `PaddedAtlas::update_tile`,
  `rebuild_mip_region`); остальные тайлы побайтово не меняются, инкрементальный
  результат равен полному пересчёту (тесты).
- **Sampler**: address mode `Repeat` для u/v (нативно GL_REPEAT; wgpu дефолт
  ClampToEdge). Замер показал, что на кадр это не влияет. Mip-фильтр Linear и
  `lod_max_clamp=4` только в opt-in режиме; дефолт остаётся nearest/LOD 0.

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --test chest_view
  → PASS: 8 passed, 0 failed
cargo test --locked --offline -p beta-viewer --test chest_runtime
  → PASS: 11 passed, 0 failed
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo test --locked --offline --workspace --all-targets
  → PASS (все цели, 0 failed) после
    cargo build --locked --offline -p beta-protocol --examples:
    в свежем target пример network_probe тест ожидает уже собранный бинарь
    (существующая особенность порядка сборки, не связана с правкой)
cargo clippy --locked --offline --workspace --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением A01).

### Сравнение с fixtures

- `slots.tsv`: все **63/63 chest-строки** совпали при scale 1, 2 и 3:
  `slot.x = panel.x + x*scale`, `slot.y = panel.y + y*scale`, размер 16x16 в
  масштабе. 45 dispenser-строк только валидированы по формату (F01).
- `layout.tsv` hp: screen-строка (176x168, rows=3, allow=0) и обе draw-строки
  (upper `(0,0,176,71)@(0,0)`, lower `(0,126,176,96)@(0,71)`) совпали при
  scale 1/2/3.
- Hitbox: `x-1` попадает в слот, `x+16.5` попадает (16x16 бы промахнулся),
  `x+17` у последней колонки уже вне, `y+17` у hotbar вне; margin растёт с
  scale. Мутационные проверки: неверный ySize (167), сдвиг pitch на 1 px и
  неверный lower offset отвергаются fixture-проверкой.

### Ограничения

- Только unit/integration-тесты компонентов: рендера, заголовков, hover,
  tooltips и тёмного градиента нет; это не приёмка A02.
- Только один 27-slot chest; double/large chest вне scope. Мир и save не
  читаются и не пишутся: chest state существует в памяти.
- `return_cursor` использует in-memory `Inventory::insert`, а не нативный
  drop в мир; при полном инвентаре экран остаётся открытым.
- Вытеснение pristine chest детерминировано порядком `BTreeMap`
  (лексикографически первый); это политика viewer, нативного порядка нет.
- `ChestRuntime` не хранит selected slot/историю; `commit` требует, чтобы tile
  view принадлежал той же позиции.
- Dispenser (`gq`/`sh`) и pause/options не реализованы (F01/F02).

### Следующий шаг

A02: `chest_screen.rs` (вершины двух hp-blit'ов, 63 слота), `hud.rs`
(container.png), `main.rs` (routing, Escape/E, cursor return, commit on close)
против этого API. Координатору: принять
`aaf7e5d2b890301e9bc2b17166b6e55cd32ab381` и этот handoff.
Парный захват (Xvfb 1400×900, окно игры 1280×720, `viewer_smoke.py
--enter-world`): disposable-копия мира в
`artifacts/texture-grid/prism/minecraft/saves/New World`, в её `level.dat`
Rotation = (-449.39984, **-20.0**) (только копия; игнорируемый
`config/local.toml` временно указывал `prism_instance` на неё и восстановлен).
Метрика та же, что в диагнозе: яркость Rec.601, 4-соседний Laplacian RMS и HF
RMS (изображение минус биномиальное 3×3 размытие) в полосе y200–260, отношение
on/off.

| Прогон | OFF PNG | ON PNG | far Laplacian | far HF | full Laplacian |
|---|---|---|---|---|---|
| baseline (старые мипы без гуттеров) | `5b19792d…` | `4a510a1a…` | **0.8937** | 0.9169 | 0.9608 |
| padded atlas (эта работа) | `5b19792d…` | `2683046a…` | **0.8957** | 0.9185 | 0.9549 |

- OFF-кадр побайтово равен baseline (`5b19792d6c26…`): дефолтный путь не
  изменился. Цель far-band Laplacian **< 0.5 не достигнута**; padding в пределах
  шума (~0.2%) не улучшает дальнюю полосу.
- Контрольные опыты (временные, не закоммичены): однотонный серый атлас даёт
  far-band Lap RMS 0.049 (пол геометрии/света); принудительный LOD 2 —
  отношение **0.3901**, LOD 4 — **0.3731**. То есть остаток сетки — это детали
  базового уровня текстуры при LOD 0–1 на гранях, а не протекание между
  тайлами: гуттеры не являются узким местом, а LOD bias (через
  `textureSampleBias` в `shader.wgsl`) достигает цели.
- Дополнительно сохранённая поза (pitch −64.35): full Laplacian 0.9797
  (в карточке 0.980), far 0.9915 (в карточке 0.986) — метод совпадает с
  диагностикой.

### Ограничения

- Padding сам по себе не устраняет сетку; оптимизация остаётся opt-in
  (`BETA_TEXTURE_MIPMAPS=1`), дефолт не менялся.
- Padded-путь применяется только к opaque terrain draw; HUD, вода, портал,
  дропы и оверлей разрушения остаются на нативном атласе, потому что их
  UV-продюсеры пиннят нативные fixtures.
- LOD bias не реализован: нужен `shader.wgsl` (вне владения A01).
- Метрика — прокси (Laplacian/HF), не семантический детектор линий; измерена
  одна поза.
- Doc-комментарий `texture_animation.rs` про «только mip 0» устарел (файл вне
  владения), поведение мипов теперь в `main.rs`.
- Mip-фильтр Linear в ON-режиме — намеренное отклонение от нативного nearest.

### Следующий шаг

Координатору: по измерению дефолт менять не следует; при желании закрыть сетку
нужна отдельная карточка на LOD bias в шейдере (контроль 0.39 при LOD 2) с
повторным парным захватом. C02: принять `c7dfc82` и этот handoff, прогнать
`python3 tools/check.py` и повторный парный захват.

## PRESENT-004-A02 — viewer overlay resources и draw path (эта сессия)

- Задача: `PRESENT-004-A02` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/present004-a02`, ветка `agents/present004-a02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки
  `PRESENT-004-C01` (audit/fixtures) и `PRESENT-004-A01`
  (`crates/beta-viewer/src/hud_overlay.rs`, 21/21 и 48/48 bit-exact)
  приняты и не переоткрывались: их контракты и fixtures не изменялись
  (`layout.tsv` SHA-256
  `967f87a9bafda7555e1c4dd14cb969b93ed2577222169d1daddfa3a16f852f98`,
  `vignette.tsv` `b420f2612c0e6173178871fdb719f31d6d2cc6c097e33eceb90bbdace991f587`,
  `audit.json` `020e698c5ec866a92d7123c4f6b4f3f8985951e8392c5d332731ae4c427cd9d9`,
  `provenance.md` `91f573edb33fe7f805a01d924d944daef08ff0a196e763b16ae39cbb0fff2187`
  — совпадают с пинами C01). Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом: `f06f93b8cd32b95c4654e43be07fe98779f9f9f3`**
  (`PRESENT-004-A02: viewer overlay resources and draw path`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-004.md` (раздел A02), `AGENTS.md`,
  `docs/workflow.md`, handoff C01 в `docs/handoffs/codex.md`, handoff A01 в
  `docs/handoffs/agy.md`, `config/local.toml`, `hud.rs`, `hud_overlay.rs`,
  HUD/GPU-части `main.rs`, `menu.rs` (`Layout::with_gui_scale`),
  `shader.wgsl` и `tests/fixtures/hud_overlay/*` (только чтение).
- Файлы: `crates/beta-viewer/src/hud.rs`, `crates/beta-viewer/src/main.rs`,
  этот handoff. Зависимости, `Cargo.toml`, `Cargo.lock`, `shader.wgsl`,
  fixtures и принятые модули не менялись.

### Что сделано

`hud.rs`:

- `OVERLAY_TEXTURE_DIMENSIONS = (256, 256)`, `VIGNETTE_SHA256 =
  528f3cca…db71`, `PUMPKINBLUR_SHA256 = 621a2379…ce0c`.
- `load_overlay_atlases(&Path) -> Result<(RgbaImage, RgbaImage)>`: читает
  закреплённый JAR, проверяет его SHA, извлекает `misc/vignette.png` и
  `misc/pumpkinblur.png` в память существующим `extract_zip_resource`,
  проверяет SHA каждого PNG и 256x256 через `decode_atlas_sized`. Неверный
  JAR, отсутствующий/изменённый ресурс или размер — ошибка; на диск ничего
  не пишется.
- `gui_scale`: снят cap `scale < 4`; остался целочисленный цикл
  `width/(scale+1) >= 320 && height/(scale+1) >= 240` с нативным пределом
  `scale < 1000` (`qq` auto = 1000). Существующие HUD-001 assertions не
  менялись.
- Новые тесты: матрица `(320,240)=1 (854,480)=2 (1280,720)=3 (1281,721)=3
  (1920,1080)=4 (2560,1440)=6 (3840,2160)=9 (320000,240000)=1000` с
  cross-check `crate::menu::Layout::with_gui_scale(w,h,0)`; cross-check
  каждого из 6 viewport `layout.tsv`; загрузка обоих overlay-атласов из JAR
  (skip без JAR) с проверкой отказа на изменённые байты и ненативный размер.

`main.rs`:

- Оба атласа загружаются на старте и хранятся в `App` (`vignette_atlas`,
  `pumpkinblur_atlas`), добавлено поле `vignette: hud_overlay::Vignette`.
- Linear sampler (`mag/min = Linear`, без мипмапов, wrap REPEAT как дефолт
  GL; native `ji.k = true` выбирает `GL_LINEAR`) и отдельные bind groups для
  обеих текстур.
- `vignette_pipeline`: существующие `vs_hud_cube`/`fs_hud_cube`, blend
  color `{Zero, OneMinusSrc, Add}`, alpha `{Zero, One, Add}` (native
  `glBlendFunc(0, 769)`); pumpkin blur рисуется через существующий
  `hud_cube_pipeline` (`ALPHA_BLENDING`). `shader.wgsl` не менялся.
- Один 12-вершинный `overlay_vertex` буфер (28-байтный `OverlayVertex`):
  виньетка 0..6, pumpkin blur 6..12.
- В `show_hud` перед hotbar в нативном порядке: виньетка всегда (native
  `kv.j` default true), затем pumpkin blur при gate. Hide-GUI фиксирован
  false; настройки fancy graphics нет.
- Состояние: `Vignette::tick(brightness)` ровно один раз за отрендеренный
  кадр и только когда HUD рисуется; brightness =
  `sample_brightness(block_light, sky_light, sky_subtraction, 0,
  light_dimension)` блока камеры. Это ограниченная аппроксимация
  `sn.a(F)F`: интерполяция по глазам, bounding-box правило и нативный
  минимум яркости не заявляются.
- Pumpkin gate: helmet из `fall_health.slots[3].id`, `PUMPKIN_ITEM_ID = 86`
  (`uu.bb.bn`). `ArmorPiece` принимает только 298..=317, поэтому pumpkin
  helmet сегодня непредставим: ветка реализована и покрыта unit-тестом, но
  не может сработать до будущей карточки armor model.
- Новые тесты: logical→clip преобразование quad (углы, UV, tint, нулевой
  viewport) и gate по `slots[3]` (None, 298 → false; литерал 86 → true;
  87 → false).

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS: lib 160 passed, bin 273 passed (3 ignored), все integration/
    example targets без падений, 0 failed
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0 (после cargo fmt --all)
git diff --check
  → PASS, exit 0
python3 tools/check.py        (на чистом f06f93b8)
  → PASS, exit 0: Python 638 tests OK (55 skipped); cargo fmt/check/clippy/
    test --workspace --all-targets и --doc без ошибок
```

Guarded smoke (pinned-world guard пропустил, окно поднялось):

```text
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x720x24" \
  python3 tools/viewer_smoke.py --enter-world --binary target/debug/beta-viewer
  → result "opened disposable world preview"; chooser 854x480
    (logical 427x240), игровое окно 1280x720 (gui scale 3, logical 427x240)
```

```text
artifacts/viewer-smoke/main-menu.png     854x480  mean 0.180083  sha256 8dd67594de829414153d8096afdbe26d68795ca343856fbcb689feddf5c52ef0
artifacts/viewer-smoke/world-list.png    854x480  mean 0.0941326 sha256 2f374de2ef7265f5b947dd38035dc819743560bda8754603f404248daa7b0e37
artifacts/viewer-smoke/world-preview.png 1280x720 mean 0.306118  sha256 3a2fce834067d385f0a30df434700302c998f26c9e6bda8598df53cc68a9fc8c
```

Viewer log содержит только известный WARN про unsupported saved armor;
ошибок/паник wgpu нет. Это не pixel parity.

### Что доказано

- Оба оверлей-атласа загружаются из закреплённого JAR с проверкой SHA и
  размера и отклоняют изменённые данные.
- `gui_scale` совпадает с нативным `qq`-циклом и с `Layout::with_gui_scale`
  для всех viewport `layout.tsv`, включая (1920,1080)=4, (2560,1440)=6,
  (3840,2160)=9; cap 4 больше не ограничивает.
- Draw path реально исполняется под Xvfb без ошибок валидации: виньетка
  отдельным pipeline с нативным multiply-blend, pumpkin blur через
  существующий alpha-pipeline, в нативном порядке до hotbar.

### Ограничения

- Нет pixel parity: содержимое текстур, фильтрация, порядок blend в
  linear/sRGB output и depth не сравнивались попиксельно.
- Brightness — приближение по блоку камеры, не `sn.a(F)F`.
- Pumpkin blur не может сработать: armor model принимает только 298..=317.
- `Vignette::new()` A01 = `0.0f` (старт ramp-фикстуры), тогда как нативный
  конструктор `uq` ставит `1.0f`; ramp сходится к тому же target, но первые
  кадры отличаются.
- Оверлеи рисуются только при видимом HUD (не поверх inventory/crafting/
  furnace); hide-GUI фиксирован false.
- Wrap REPEAT выбран как GL-дефолт; карточка пиннит только `GL_LINEAR`.
- Chat/debug/record/portal/damage-tint/item-name оверлеи и achievements
  экран вне scope; единственный native вход — закреплённый JAR.

### Следующий шаг

C02: принять `f06f93b8cd32b95c4654e43be07fe98779f9f9f3` и этот handoff,
прогнать audit verifier, Rust-тесты, `python3 tools/check.py` и guarded
smoke, подтвердить неизменность fixtures и принятых HUD-модулей кроме
bounded `gui_scale` fix.

## PRESENT-004-A01 — Rust overlay geometry и vignette state (эта сессия)

- Задача: `PRESENT-004-A01` только (A02 и C02 не выполнялись). Worktree
  `/home/andrew/173st/present004-a01`, ветка `agents/present004-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `PRESENT-004-C01` принята и не переоткрывалась: fixtures не изменялись
  (`layout.tsv` SHA-256
  `967f87a9bafda7555e1c4dd14cb969b93ed2577222169d1daddfa3a16f852f98`,
  `vignette.tsv` `b420f2612c0e6173178871fdb719f31d6d2cc6c097e33eceb90bbdace991f587`
  — совпадают с пинами C01; `audit.json`/`provenance.md` не трогались). Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не изменялся
  (владение этой сессии его не включает).
- **SHA коммита с кодом: `136f4543646dbc32edc1385c4dddfcfe0b703dae`**
  (`PRESENT-004-A01: Rust overlay geometry and vignette state`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-004.md` (раздел A01), `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md` (отчёт PRESENT-004-C01),
  `docs/handoffs/agy.md`,
  `tests/fixtures/hud_overlay/{layout.tsv,vignette.tsv,provenance.md}`.
- Файлы: новый `crates/beta-viewer/src/hud_overlay.rs`, одна строка
  `pub mod hud_overlay;` в `crates/beta-viewer/src/lib.rs`, этот handoff.
  Новых зависимостей нет: bytemuck уже workspace-зависимость (`=1.25.2`);
  `Cargo.toml`, `Cargo.lock` и fixtures не менялись.

### Что сделано

- `OverlayVertex` (`#[repr(C)]`, `bytemuck::Pod`/`Zeroable`):
  `position [f32;2]`, `uv [f32;2]`, `tint [f32;3]`; тест фиксирует size 28,
  align 4, offsets 0/8/16, bytes-round-trip и zeroed.
- `Vignette { level }` с `new()` (пин-старт `0.0f`, как в `vignette.tsv`;
  нативный конструктор `uq` ставит `1.0f`), `level()`, `tick(brightness)`,
  `tint()`, `vertices(width, height)`.
- `tick` повторяет точный порядок `uq.a(FII)V`: `target = 1.0f - brightness`
  в f32, кламп сравнениями (эквивалентно `f32::clamp`, который, как и native
  `fcmpg`/`fcmpl`, возвращает NaN для NaN), `diff = target - level` в f32,
  затем `level = (f32)((f64)level + (f64)diff * 0.01d)`.
- `quad_vertices`: native corner order
  `(0,h,u0,v1) (w,h,u1,v1) (w,0,u1,v0) (0,0,u0,v0)` и expansion в два
  треугольника `(0,1,2)`, `(0,2,3)`; `pumpkin_blur_vertices` с tint
  `(1,1,1)`; `pumpkin_blur_visible(hide_gui, helmet_item, pumpkin_item)` =
  `!hide_gui && helmet_item == Some(pumpkin_item)` (native:
  `!kv.A && ix.d(3) != null && iz.c == uu.bb.bn`).
- Нулевой viewport допустим: деления нет, все компоненты конечны.
- Замечание к черновику карточки: фраза A01-карточки «full-viewport clip quad
  `(-1,1)..(1,-1)` with UV `(0,0)` top-left» противоречит закреплённым
  `layout.tsv`/`provenance.md` и отчёту C01: native corners заданы в logical
  GUI координатах, начиная с `(0,h)` и `v=1`. `(-1,1)..(1,-1)` — это уже
  clip-space преобразование, которое делает A02. Реализовано по fixture как
  по источнику истины.

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --lib hud_overlay
  → PASS: 10 passed, 0 failed (150 filtered out)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён
назначением A01).

### Сравнение с fixture

- `vignette.tsv`: все **21/21 строк** совпали по raw bits (`to_bits`),
  включая initial row 0. Mutation-тест переворачивает младший бит каждой
  строки по очереди и требует первого расхождения именно в этой строке.
- Variant «diff остаётся в f64» (double subtraction без обратного приведения
  к f32) расходится с пином начиная с tick 6 (тест требует `Some(6)`), т.е.
  требование карточки «must fail at least one pinned row» выполнено.
- `layout.tsv`: все **48/48 строк** (6 viewport x 2 overlay x 4 corner)
  совпали: corner positions `(lx,ly)` и UV `(u,v)` равны как f32; также
  проверены `px = lx*scale`, `py = ly*scale` и уникальность ключей. Geometry
  matched bit-exactly.
- Clamp: `tick(-1.0)` == `tick(0.0)` и `tick(2.0)` == `tick(1.0)` из
  одинакового состояния; NaN документирован и asserted (sticky, tint NaN).
- Gate truth table: hide_gui перекрывает pumpkin helmet; None, чужой item id
  или чужой `pumpkin_item` дают false.

### Ограничения

- Unit-тесты компонента не являются приёмкой; A02 (ресурсы, sampler, draw
  path, brightness от камеры) не выполнялся, видимого оверлея ещё нет.
- `Vignette::new()` = `0.0f` соответствует ramp-пину, а не нативному
  конструктору (`1.0f`); оба значения зафиксированы в provenance C01.
- Geometry дана в logical GUI coordinates; clip-space преобразование и GUI
  scale остаются за A02.
- NaN-входы позиции/размера не моделируются; зафиксировано только требование
  конечности для нулевого viewport.

### Следующий шаг

A02: подключить `misc/vignette.png`/`misc/pumpkinblur.png` (linear sampler),
нарисовать оверлеи в `show_hud` перед hotbar, тикать `Vignette` раз в кадр от
`sample_brightness` камеры и убрать `scale < 4` cap в `gui_scale`.
Координатору: принять `136f4543646dbc32edc1385c4dddfcfe0b703dae` и этот
handoff.

## PRESENT-003-A01 — Rust sound pool: нормализация, выбор записи и события (эта сессия)

- Задача: `PRESENT-003-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/present003-a01`, ветка `agents/present003-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `PRESENT-003-C01` принята и не переоткрывалась: fixtures не изменялись
  (`native.tsv` SHA-256 после работы
  `36a144d54c05a5805b55e1a7864e4a4d0e5a17c46afe77a4847d2b15a8f3d7c4`,
  `audit.json` `682b9ed0ca7176d9be79859bf54e28bf953186e6769b87cbdb6f673b35dab627`,
  `provenance.md` `d6a623077c2377cc689c61d89b8ed904085a56cd62c5034abe3026ff941fca2d`
  — совпадают с пинами C01). Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом: `e954b5c8bf44ea8c5df8d808c469b3e9e9a3165b`**
  (`PRESENT-003-A01: Rust sound pool normalization, selection and events`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-003.md` (раздел A01), `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md` (отчёт PRESENT-003-C01),
  `docs/handoffs/agy.md`,
  `tests/fixtures/sound_pool/{native.tsv,audit.json,provenance.md}`,
  `tools/oracle/sound_pool_corpus.py`, `tools/oracle/src/SoundPoolOracle.java`.
  Байткод `hr`, `bh`, `yo`, `kv` сверен `javap -p -c -constants` по
  закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение; JAR не изменялся).
- Файлы: новый `crates/beta-viewer/src/sound_events.rs`, одна строка
  `pub mod sound_events;` в `crates/beta-viewer/src/lib.rs`, этот handoff.
  Новых зависимостей нет; `Cargo.toml`, `Cargo.lock` и fixtures не менялись.

### Что сделано

- `normalize_name(name, strip_digits)` повторяет `hr.a(String,File)` на
  UTF-16 code units, как Java `String.charAt`: срез по первому `.`; при
  `hr.b=true` цикл срезает последний code unit, который принимает
  `Character.isDigit(char)` (таблица BMP-диапазонов `Nd` Java 17), а пустой
  префикс даёт `InvalidName` (native бросает
  `StringIndexOutOfBoundsException`); затем `/` → `.`; регистр сохраняется.
  При `b=false` цифры сохраняются (`say9`, `123.ogg` → `123`, `.ogg` → `""`).
- `SoundPool` хранит записи `SoundEntry { name, key, ordinal }`, map
  `key -> ordinals в порядке регистрации` (коллизии say1/say2/say3/say12
  лежат в одной группе по порядку), общий список и собственный `JavaRandom`
  (`hr.c`). `register` атомарен: невалидное имя не меняет ни списки, ни
  счётчик, ни RNG.
- `select(key)`/`select_any()` повторяют `hr.a(String)`/`hr.a()`:
  отсутствующий ключ/пустой пул возвращают `None` без вызова `nextInt`;
  иначе `nextInt(size)` и элемент списка.
- `SoundEvent { name, volume, pitch }` и `ResolvedSound { name, volume, pitch }`;
  `SoundPool::resolve` валидирует событие до случайного выбора (атомарный
  отказ), затем выбирает запись, при `volume <= 0` возвращает `Ok(None)`
  (порядок native: выбор раньше проверки громкости) и клампит громкость до
  `1.0` как native-источник. Микшера, аудиовыхода и затухания нет.

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --lib sound
  → PASS: 11 passed, 0 failed (139 filtered out)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён
назначением A01; его выполняет C02).

### Сравнение с native

`native.tsv` читается через `include_str!` и воспроизводится целиком:
**все 69/69 строк совпали** — 14 norm, 3 reject, 1 no-strip, 3 probe,
24 select, 24 global. Для каждой строки сверены вход, выход,
нормализованное имя и ordinal, а также точная последовательность сценария;
все **48/48 seeded-выборов** (24 select + 24 global) повторены
`JavaRandom` с нативным seed и порядком. Допусков нет. Mutation-тесты
доказывают, что неверный seed, ключ, порядок регистрации, флаг срезания
цифр или порядок списка map/global отвергаются fixtures.

### Ограничения

- Unit-тесты компонента сами по себе не являются приёмкой; native-паритет
  доказан только по `native.tsv`.
- Только модель: нет аудиовыхода, микшера, streaming, затухания по
  расстоянию и музыки. Позиция события, SoundSystem и мастер-громкость
  настроек не моделируются.
- Валидация громкости/питча (`finite`, `volume >= 0`, `pitch > 0`) и пустого
  имени события — политика Rust-слоя: native `yo` эти значения не проверяет
  (громкость проверяется после выбора).
- Seeded replay — протокол oracle, а не порядок случайности в игре; порядок
  итерации `HashMap` не воспроизводится (для выбора он не нужен: native берёт
  элемент из `ArrayList`).
- Моделируются только пулы звукового пути `yo.b`/`hr.b` (15 записей,
  12 ключей); `yo.c`/`yo.d` (музыка/streaming) не входят в карточку.
- `Character.isDigit` воспроизведён для BMP code units; supplementary
  цифры `charAt` видит как surrogate и не срезает, как в native.

### Следующий шаг

Координатору принять `e954b5c8bf44ea8c5df8d808c469b3e9e9a3165b` и этот
handoff; C02 выполняет приёмку (`cargo test -p beta-viewer --all-targets`,
`python3 tools/check.py`, clippy, fmt) и проверяет SHA, diff и чистоту
worktree.

## PRESENT-002-A02 — viewer particle billboard mesh builder (эта сессия)

- Задача: `PRESENT-002-A02` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/present002-a02`, ветка `agents/present002-a02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки
  `PRESENT-002-C01` (native particle oracle) и `PRESENT-002-A01`
  (`crates/beta-core/src/particles.rs`, 808/808 строк) приняты и не
  переоткрывались: их контракты и fixtures не изменялись. `render.tsv`
  SHA-256 после работы
  `b89e72e8e2878f38b320a2a8fa917418b6860f0b4d77bdf6cfb4549f87041310` —
  совпадает с пином C01; `native.tsv`/`spawn.tsv`/`audit.json` также
  побитово те же. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом: `36beb2b80a7eef5263c843516d68a616d2bd1bdb`**
  (`PRESENT-002-A02: viewer particle billboard mesh builder`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью раздел A02 `docs/tasks/PRESENT-002.md`, `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки, `config/local.toml`,
  `tests/fixtures/particles/{render.tsv,provenance.md}`,
  `tools/oracle/src/ParticleOracle.java` и принятый
  `crates/beta-core/src/particles.rs`. Байткод `xw.a(nw,FFFFFF)V`,
  `nw.a(DDD)V`/`nw.a(DDDDD)V`/`nw.a(FFF)V`/`nw.a(IIII)V`, `sn.a(F)F`,
  `dn.a(sn,F)V`, `qu.a(nw,...)`, `qm.a(nw,...)` сверен
  `javap -p -c -constants` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение; JAR не изменялся).
- Файлы: новый `crates/beta-viewer/src/particle_render.rs`, одна строка
  `pub mod particle_render;` в `crates/beta-viewer/src/lib.rs`, этот
  handoff. `main.rs`, принятые viewer-модули, fixtures, зависимости и
  lockfile не изменялись; новых зависимостей нет.
- Что сделано:
  - `pub type Vertex = [f32; 8]` (position 3, uv 2, rgb 3) и
    `pub fn vertices(state: &ParticleState, partial: f32, rotations: [f32; 5],
    origin: [f64; 3], brightness: f32) -> Option<Vec<Vertex>>`; `origin` —
    нативные `xw.l/m/n`, `rotations` — пять аргументов `xw.a(nw,...)` в
    порядке вызова (`rotationX, rotationZ, rotationYZ, rotationXY,
    rotationXZ`).
  - Позиция: `(float)(aJ + (aM - aJ) * (double)partial - l)` и аналогично
    для y/z: интерполяция в f64, сужение в f32 только в конце, затем
    вычитание origin (как в байткоде).
  - Масштаб `0.1f * g`. Для `qu` воспроизведён его override:
    `g = a * (1 - t*t*0.5)`, `t = (e + partial) / f`; приватное
    `qu.a` равно `g` на момент конструктора, а A01 `size` никогда не
    мутирует, поэтому берётся `state.size`.
  - UV: для `xn/qu/gy` — `xw.a`: `u = (b%16)/16`, `v = (b/16)/16`,
    `u2 = u + 0.0624375f`, `v2 = v + 0.0624375f`, порядок углов
    `(u2,v2), (u2,v), (u,v), (u,v2)`. Для `qm` — его override:
    `u = ((b%16) + c/4)/16`, `v = ((b/16) + d/4)/16`,
    `+0.015609375f`, порядок углов `(u,v2), (u,v), (u2,v), (u2,v2)`.
    Цвет: `i/j/k * brightness` (f32), упаковка как `nw.a(FFF)` →
    `nw.a(IIII)`: `(int)(канал*255.0f)` (f2i), clamp 0..255, alpha 255,
    little-endian `A<<24|B<<16|G<<8|R`.
  - Геометрия quad: четыре угла с точным порядком f32-операций
    `xw.a` (`(x - r3*s) - r6*s` и т.д.), затем нативное разворачивание
    `nw` quad→triangles: `[0,1,2,0,2,3]` (6 вершин; при 4-й вершине `nw`
    копирует 0-ю и 2-ю, что подтверждено байткодом и fixture).
  - `None` возвращается, если любой компонент итоговой вершины не
    конечен (NaN/Inf); native записал бы такие биты, но viewer отказывается
    строить такой mesh. Для конечных native-входов всегда `Some`.
  - Слои: UV-формула не читает layer. Layer 0 (`/particles.png`) и layer 2
    (`/gui/items.png`) вычисляются и тестируются, но не загружаются; атласа
    частиц в viewer нет. `qm` (layer 1) использует тот же числовой путь.
- Точные команды и результаты на чистом `36beb2b`:
  - `cargo test --locked --offline -p beta-viewer --lib particle` →
    **PASS: 6 passed, 0 failed** (133 filtered out);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets --
    -D warnings` → PASS, exit 0;
  - `cargo fmt --all -- --check` → PASS, exit 0 (после `cargo fmt --all`);
  - `git diff --check` → PASS, exit 0;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет C02).
- Сравнение с native: **все 8/8 строк `render.tsv` совпали побитово**
  (4 типа × tick 0/5). Каждая строка pin'ит 48 int-слов (6 вершин × 8):
  сравнивались все 384 int-слова: 3 f32 позиции, 2 f32 UV и упакованный
  цвет на вершину, плюс два отключённых native-слова (normal/padding = 0).
  Никаких допусков нет. Мутационный тест на каждой из 8 строк доказывает,
  что изменённые rotation, partial tick, texture tile или цвет не
  совпадают с native-буфером.
- Ограничения: это только CPU-mesh; атлас частиц не загружается, draw-цикла
  и источника спавна частиц нет (вне карточки). `xw.a(F)F` (native brightness
  из мира) не портирован: brightness передаёт вызывающий. Для `qu`
  предполагается `qu.a == state.size` (верно, пока size не мутируется).
  Поведение `None` для не-конечных значений — выбор viewer, не native.
  Только 4 типа `EntityFX`; остальные subclasses и `sy` по-прежнему
  `not_implemented`. Pixel parity (blend/fog/depth/lighting/атлас) и audio не
  заявляются. Unit-тесты компонента сами по себе не являются приёмкой.
- Следующий шаг: координатору принять `36beb2b…` и этот handoff; C02
  выполняет `python3 tools/check.py` и guarded viewer smoke, затем решает
  вопрос будущей draw-интеграции и атласа частиц отдельной карточкой.

## PRESENT-002-A01 — Rust particle state и физика xn/qu/gy/qm (эта сессия)

- Задача: `PRESENT-002-A01` только (A02 billboard renderer и C02 не
  выполнялись). Worktree `/home/andrew/173st/present002-a01`, ветка
  `agents/present002-a01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Предпосылка `PRESENT-002-C01` принята и не
  переоткрывалась: fixtures не изменялись (`native.tsv` SHA-256 после
  работы `636d1627a6a13b67523e249e2b0e07c1d1a803df6697202469037cd4254056e5`
  — совпадает с пином C01; `spawn.tsv`/`render.tsv` не читались).
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json`
  не изменялся (владение этой сессии его не включает).
- **SHA коммита с кодом: `dc222d444cdb1d8d7b7e524c0ebd82cb8c29cc48`**
  (`PRESENT-002-A01: Rust particle state and physics for xn/qu/gy/qm`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-002.md` (раздел A01),
  `AGENTS.md`, `docs/workflow.md`, обе handoff-цепочки,
  `tests/fixtures/particles/provenance.md`,
  `tools/oracle/particles_audit.py`, `tools/oracle/src/ParticleOracle.java`.
  Байткод `xw`, `xn`, `qu`, `gy`, `qm`, `sn`, `dn`, `in` сверен
  `javap -p -c -constants` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение; JAR не изменялся).
- Файлы: новый `crates/beta-core/src/particles.rs`, одна строка
  `pub mod particles;` в `crates/beta-core/src/lib.rs`, этот handoff.
  Другие файлы не изменялись; новых зависимостей нет.
- Что сделано:
  - `ParticleKind` ровно для четырёх pinned native имён (`Xn/Qu/Gy/Qm`);
    `from_native_name` возвращает `None` для остальных direct subclasses
    и `sy` (`not_implemented`, без приближения); `layer()` повторяет
    `xw.c_()` (0 для xn/qu/gy, 1 для qm).
  - `ParticleState` с pin-полями: position, previous_position, motion,
    age, max_age, texture, size, rgb, gravity, c, d, on_ground, dead,
    layer. Движение идёт через `motion::MotionState`/`move_entity`
    (порт `sn.b(DDD)`); bbox частицы 0.2 x 0.2, `y_offset=0.1f`,
    step height 0, `allow_slide=true`; `qu` ставит `no_clip=true`
    (`bq=true` в native конструкторе).
  - `spawn(kind, seed, position, motion, block)` повторяет native
    конструкторы в порядке байткода с двумя независимыми
    `JavaRandom`, засеянными одним `seed`: поток `Math.random()` и
    `sn.bs`. `ParticleBlock { texture, gravity }` подаёт `xw.b =
    uu.a(0, metadata)` и `xw.h = uu.bz` для qm (constructor variation
    `qm.o` в состояние не входит).
  - `tick(&mut self, colliders)` повторяет `xw.w_()` плюс override
    подкласса в точном порядке. Существенные native-детали, снятые с
    байткода: сравнение смерти это `if (e++ >= f)`, т.е. по возрасту до
    инкремента (K() только ставит `be`, исполнение продолжается);
    `xn.<init>` передаёт в `xw.<init>` нулевое движение и добавляет
    настоящее уже после `*0.1`; `qu` вычисляет и отбрасывает jitter
    позиции, но всё равно потребляет шесть `sn.bs` float; `qu`
    no-clip; `qm` не переопределяет `w_`.
  - `ParticleSystem`: четыре слоя, `add` кладёт по `layer`, при
    заполнении (>= 4000) удаляет индекс 0, затем добавляет; `tick`
    тикает каждый элемент по порядку и сразу удаляет мёртвых
    (`dn.a()V`), `clear` повторяет `dn.a(fd)`.
- Точные команды и результаты на чистом `dc222d4`:
  - `cargo test --locked --offline -p beta-core particles` → **PASS**:
    `5 passed, 0 failed` (replay 808 строк, wrong seed/type/tick,
    not_implemented, слои/лимит 4000, post-death continuation);
  - `cargo test --locked --offline -p beta-core --lib` → **PASS**:
    `295 passed, 0 failed`;
  - `cargo test --locked --offline -p beta-core` → все цели PASS,
    0 failed;
  - `cargo clippy --locked --offline -p beta-core --all-targets --
    -D warnings` → PASS, exit 0;
  - `cargo fmt --all -- --check` → PASS, exit 0;
  - `git diff --check` → PASS, exit 0;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением A01; его выполняет C02).
- Сравнение с native: **все 808/808 строк `native.tsv` совпали
  побитово** (8 сценариев x 101 состояние: initial + 100 тиков, включая
  тики после смерти). Сравнивались все 24 колонки каждой строки:
  9 f64 raw bits (позиция, скорость, prev), 2 boolean, 3 int (tex, age,
  max_age), 7 f32 raw bits (c, d, g, h, i, j, k). Никаких допусков нет;
  мутационный тест доказывает, что неверный seed, тип или tick
  отвергаются.
- Ограничения: только 4 типа `EntityFX` и по одному варианту
  конструктора; остальные subclasses и `sy` — `not_implemented`.
  Collision-запросы мира моделируются только переданным списком
  `Aabb` (fixture — all-air stub, поэтому replay идёт с пустым
  списком); block-based запросы `fd` вне `move_entity` не
  воспроизводятся. `spawn.tsv`/`render.tsv` не читаются, block-destroy
  spawn и billboard geometry остаются A02/C02. `qm.o` (texture
  variation) и `qm.a(III)` (rgb от block) в состояние не входят.
  Unit-тесты компонента сами по себе не являются приёмкой.
- Следующий шаг: координатору принять `dc222d4…` и этот handoff;
  A02 реализует billboard mesh против `render.tsv` поверх этого
  `ParticleState`, затем C02 выполняет `python3 tools/check.py`.

## LIGHT-UPDATE-002-A01 — native light queue в production relight (эта сессия)

- Задача: `LIGHT-UPDATE-002-A01` по приложению «контракт LIGHT-UPDATE-002-A01»
  из `docs/tasks/LIGHT-UPDATE-002-C01-EXT.md`. C01-EXT (парные кадры) и C02
  не выполнялись. Worktree `/home/andrew/173st/light-a01`, ветка
  `agents/light-a01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (владение этой сессии его не
  включает).
- **SHA коммита с кодом: `015c07fbbd0e7484f0b07eff35e37c9d948b3963`**
  (`LIGHT-UPDATE-002-A01: port the native light queue into relight`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/LIGHT-UPDATE-002.md`,
  `docs/tasks/LIGHT-UPDATE-002-C01-EXT.md`, `AGENTS.md`, `docs/tasks/AGY.md`,
  `docs/workflow.md`, обе handoff-цепочки, `crates/beta-core/src/block.rs`
  (relight и вызовы), `light.rs`, `chunk.rs`, `light_queue_model.rs`, probes
  `light_snapshot_probe`/`light_sparse_probe`/`light_saved_sequence_probe`/
  `light_replay_sample_probe`/`light_replay_dirty_probe`/`relight_bench`,
  fixtures `light_material`, `light_update`, `light_roof_hole`,
  `light_sparse`, `light_replay`, `light_queue_model`, `light_queue_trace`,
  и oracle-скрипты приёмки. Байткод сверен `javap -p -c -constants` по
  закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение): `st.a(fd)`/`st.a(IIIIII)`, `fd.a(eb,...)`/`fd.a(eb,x,y,z,level)`/
  `fd.j`/`fd.b(eb,...)`/`fd.a(eb,x,y,z)`/`fd.o`/`fd.i`/`fd.d`, `lm.a(IIIII)`,
  `lm.g`, `lm.c(II)`/`lm.c(III)`, `lm.h`, `eb.c`.
- Файлы: `crates/beta-core/src/block.rs` (только `BlockScene::relight` и новый
  внутренний `RelightEngine`), `crates/beta-core/src/light_queue_model.rs`
  (test-only модель стала общей: `Region`/`Queue` с прежним native fixture
  тестом и новыми unit-тестами merge), `crates/beta-core/src/lib.rs`
  (одна строка: снят `#[cfg(test)]` с `mod light_queue_model;` — необходимое
  условие промоушена), этот handoff. Fixtures, tools, viewer, `fluids.rs`,
  `water.rs`, `entities.rs` и прочие принятые модули не изменялись.
- Семантика очереди, реализованная в `relight`:
  - `Queue` = `fd.C`: LIFO (`pop` с конца), `fd.j` обрабатывает 499 регионов
    за вызов (`NATIVE_REGIONS_PER_CALL`), `drain` повторяет вызовы до пустой
    очереди.
  - `fd.a(eb,bounds,merge)`: слияние с пятью последними регионами того же
    типа по `st.a(IIIIII)` — containment без изменения границ, иначе union
    в пределах ±1 по каждой оси и рост difference-volume <= 2; все объёмы и
    координаты — wrapping `i32`, как Java.
  - Перед колонкой `st.a` проверяет `fd.b(x,0,z,1)` (все чанки footprint
    x-1..x+1, z-1..z+1). При отказе колонка целиком пропускается: ни одна
    клетка не читается и не перезаписывается (прежний код обнулял свет).
  - Для клетки: opacity (`max(1)`), emission, direct-sky через height map,
    максимум шести соседей минус attenuation с клампом в 0; запись и
    follow-up точечные регионы `fd.a(eb,x,y,z,level)` только при отличии
    ожидаемого значения от сохранённого: −x, −y, −z всегда, +x/+y/+z только
    на дальней границе региона. Sky и block идут одной очередью, но в
    раздельных nibble-полях; размер региона > 32768 пропускается, y
    клампится 0..127, чтение света тоже клампит y; незагруженный чанк/сосед
    читается как 0.
  - Height-map эквивалент (`lm.h`) поддерживается по opacity блоков;
    воспроизведены `lm.g` (прямая перезапись колонки для edited-колонки,
    регион колонки и 3x3-регион), `lm.c` для четырёх соседних колонок и
    settle-регион 3x3x3 драйвера захвата.
  - `RelightResult.light_updates` содержит каждую изменённую клетку (включая
    прямые записи `lm.g`), отсортированную; dirty-чанки выводятся из него,
    `unloaded_neighbors` сохраняется.
  - Атомарность: работа идёт на клоне `BlockScene`; `QueueLimitExceeded`,
    `InvalidMaterial` и `Scene` возвращаются до публикации, view-store/GPU
    получают новое состояние только после успеха.
- Точные команды и результаты на чистом `015c07f`:
  - `python3 tools/oracle/light_queue_model_check.py` → **PASS**: 1500
    native queue operations reproduce fixture in two JVMs, exit 0;
  - `python3 tools/oracle/light_queue_trace_check.py` → **PASS**: native
    queue traces and final states match for roof and sparse (two runs each),
    exit 0;
  - `python3 tools/oracle/light_roof_hole_check.py` → **PASS**, обе фазы:
    close-hole 294912 клеток, light/id/metadata mismatches 0/0/0; reopen-hole
    0/0/0; exit 0 (было 2405 и 2145 light mismatches);
  - `python3 tools/oracle/light_sparse_check.py` → **PASS**, exit 0:
    sky_sha256 native=rust=`23a86a48e9413e0293566a449dccec287cf82e5c05898057b6de2473e6f39e21`,
    negative_nonzero 26880/26880, nonnegative_nonzero 26880/26880,
    minus1_64_5 15/15, zero_64_5 15/15 (было 1152/0);
  - `python3 tools/oracle/light_roof_integrated_check.py` → **PASS**, обе
    фазы `queue_match=true`, operations 3408/534, sky/block/id/metadata/
    height mismatches 0;
  - `python3 tools/oracle/light_replay_check.py` → **PASS**: production Rust
    block/sky-light и block IDs совпадают с native после всех 23 правок
    (native capture SHA-256 `8c2422d8dd16eb05967800b337df4eb56e70b56199e7c5e5828b08d97d2e0da5`);
    известное отличие metadata на edit 22 (101 клетка, native leaf bit8
    lifecycle вне light-only контракта); exit 0;
  - `python3 tools/oracle/light_replay_sample_check.py` → **PASS**: Rust
    sampled light/ID совпали со всеми 5750 native samples на 23 правках;
    известное metadata-отличие edit 22; exit 0;
  - `python3 tools/oracle/light_replay_dirty_check.py` → **PASS**: Rust dirty
    set покрывает все native light-changed чанки, 0 пропущенных на 23
    правках; exit 0;
  - `cargo run --locked --offline -p beta-core --example light_snapshot_probe
    < tests/fixtures/light_material/native_edits_settled_v1.tsv` → все 8
    строк по 294912 клеток с **0 light mismatches**; 12 metadata mismatches в
    `canopy-log-sequence/after-remove` (известный leaf bit8 lifecycle), probe
    завершается exit 1 из-за metadata-счётчика;
  - `cargo test --locked --offline -p beta-core` → **PASS**: 31 target,
    418 passed, 0 failed (lib 290, включая queue-model fixture и merge-тесты);
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    30 targets, 473 passed, 0 failed (3 ignored в bin);
  - `cargo clippy --locked --offline -p beta-core -p beta-viewer
    --all-targets -- -D warnings` → PASS, exit 0;
  - `cargo fmt --all -- --check` → PASS, exit 0;
  - `cargo run --locked --offline --release -p beta-core --example relight_bench`
    → PASS (все 19 material и 63 update native samples), exit 0.
  - Дополнительно: `light_grass_row_check.py`, `light_grass_check.py`,
    `light_grass_stone_check.py` → PASS; `light_update_fixture` (5 тестов,
    включая полный glowstone edge place/remove и skip диагонального
    footprint) и `light_material_fixture` → PASS.
- Производительность (`relight_bench`, release, эта машина): **до** (старая
  реализация из HEAD в временной копии) p50 280–289 µs на material-сценарии,
  p90 289–454 µs, max 674 µs; **после** p50 160–168 µs, p90 170–247 µs,
  max 450 µs по всем 7 повторам. Контракт предлагает p50 <= 4 ms и
  p99 <= 10 ms (база ~0.64 ms с другой машины; здесь база ~0.28 ms). Bench
  печатает p50/p90/min/max, не p99; max (верхняя граница p99) < 1 ms.
  Полный rebuild не использовался.
- Ограничения: edit-путь реконструируется по пост-edit сцене, поэтому старый
  блок/высота выводятся косвенно. Для opaque replacement, где колонка
  заканчивалась на этой клетке, native не вызывает `lm.g`, а порт может
  выполнить перезапись колонки; ни одна текущая fixture такого случая не
  содержит. Начальный height-scan `lm.c` в native не смотрит y=127, поэтому
  pre-existing блок на y=127 мог бы дать иной height-map; фикстурами не
  покрыто. 499-регионовый вызов и лимит очереди 1e6 внутренние: при
  превышении возвращается `QueueLimitExceeded`, а не native silent clear.
  Известные metadata bit8-отличия листвы остаются (12 клеток settled corpus,
  101 клетка edit 22 replay) — вне light-only контракта. Артефакты для
  replay-проверок (`artifacts/light-replay/native.tsv` 447558497 байт и копия
  мира) взяты из ignored `artifacts` main worktree; fixture-пины (capture
  SHA-256) их проверили. Полный `python3 tools/check.py` намеренно не
  запускался (запрещён назначением A01; его выполняет C02). GPU/визуальная
  приёмка и парные кадры C01-EXT не выполнялись.
- Следующий шаг: координатору принять `015c07f…` и этот handoff; C02
  выполняет полный `tools/check.py`, визуальную приёмку и парные кадры. Если
  неоднозначность opaque replacement важна для реального мира, C01 должен
  добавить fixture с заменой блока на вершине колонки.

## ENTITIES-003-A01/A02 — бой мобов, смерть и дропы в viewer (эта сессия)

- Задача: `ENTITIES-003` A01+A02 только (C02 acceptance не выполнялся).
  Worktree `/home/andrew/173st/entities-003`, ветка `agents/entities-003`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Предпосылки приняты и не переоткрывались: ENTITIES-001 core
  (`crates/beta-core/src/entities.rs`), ENTITIES-002 viewer mob runtime/render
  (`crates/beta-viewer/src/mob_runtime.rs`, `mob_render.rs`), SURVIVAL-001
  health/damage/death (`death.rs`, `fall_damage.rs`, `armor_runtime.rs`).
  Их контракты и фикстуры не менялись: в коммите только 5 файлов, `git diff`
  по перечисленным принятым файлам и `tests/fixtures` пуст. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не изменялся
  (владение этой сессии его не включает).
- **SHA коммита с кодом: `0a76e5b60da95490e577e1cf4da4922895d4088f`**
  (`ENTITIES-003-A01/A02: deterministic mob combat model and viewer integration`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/ENTITIES-003.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`/`codex.md`,
  `docs/tasks/ENTITIES-001.md`, `docs/tasks/ENTITIES-002.md`, принятые
  `entities.rs`, `item_entities.rs`, `item_tick.rs`, `attack_item.rs`,
  `death.rs`, `fall_damage.rs`, `armor_runtime.rs`, `drop_runtime.rs`,
  `mob_runtime.rs`, `mob_render.rs` и место вызова в `main.rs`.
  Байткод сверен `javap -p -c -constants` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение): `px.a(float)` (reach), `ls.a(DF)` (сегмент),
  `fw.a(sn,sn,float)`/`fw.a(sn,dddf)`, `eq.a(bt,bt)`/`eq.a(bt)`,
  `bt.a/b/c/d`, `ob.b()`=5.0f, `sn.m_()`=0.1f/`sn.h_()`, `gz.a(sn,float)`,
  `gz.<init>` (`c=2`), `uz.<init>` (`c=5`), `ls.b(sn)`/`ls.q()`/`ls.j()`,
  `hl.<init>` (4× Math.random, `c=10`), `gs.a(sn,int)`/`gs.d(sn)`,
  `ii.f_` (line-of-sight 16.0f).
- Файлы: новый `crates/beta-core/src/entities_combat.rs` (модель + 8 unit
  тестов), одна строка `pub mod entities_combat;` в
  `crates/beta-core/src/lib.rs`, новый
  `crates/beta-viewer/src/mob_combat_runtime.rs`, минимальные вызовы в
  `crates/beta-viewer/src/main.rs` (`mod`, поле `App.mob_combat`, init,
  фильтр мёртвых в `mob_vertices`, `tick_mob_combat`, LMB-attack до mining),
  новый `crates/beta-viewer/tests/mob_combat_runtime.rs` (4 теста), этот
  handoff.
- Что сделано:
  - **Reach из байткода, не угадан.** `entity_reach(block_reach,
    block_hit_distance, creative)` повторяет `px.a(float)`: старт 5.0f
    (`ob.b()`), при попадании блока reach = расстояние до hit-вектора,
    иначе кламп 3.0f; creative-ветка `pj` даёт 32.0f. Для сущностей в
    survival эффективный reach ≤ 3.0f (карточка упоминает 5.0 как
    block reach — это подтверждено байткодом, не «5.0 для моба»).
  - **MobCombatState** (`beta-core`): стабильный список `CombatMob` с
    health/max_health/hurt_cooldown/recent_damage/attack_cooldown/age/dead,
    позицией и AABB, плюс `ItemEntities` для дропов. `tick` уменьшает
    таймеры; `player_attack` выбирает ближайшего моба вдоль луча ровно как
    `px` (box расширен на 0.1, `eq`-пересечение через принятый
    `Aabb::ray_intersect`, eye-inside = 0, строгий `<` сохраняет раннего),
    применяет принятый `entities::entity::apply_damage` с уроном из
    `attack_item` (+1 при падении, как `gs.d`), а при health ≤ 0 вызывает
    принятый `mob_drop::death_drops` и спавнит item-сущности через
    `item_entities::DroppedItem::spawn` (позиция = моб, pickup delay 10,
    4 явных double на дроп в порядке native конструктора `hl`).
  - **mob_tick_attack**: радиальный gate 16 блоков (как принятый
    mob_runtime; `mob::target` расстояния не проверяет), `< 2.0`,
    принятый `mob::ai_tick`; zombie наносит 5 (`uz.c`), creeper только
    fuse, passive не атакуют; после принятого решения cooldown 20;
    повреждение игрока runtime отдаёт наружу.
  - **Viewer**: LMB сначала пробует атаку моба в пределах reach и только
    при промахе начинает mining; каждый 20 Hz тик `MobCombatRuntime`
    синхронизирует позы принятого `MobEntities`, тикает бой и суммирует
    урон; `main.rs` применяет его через принятый survival-путь
    `ArmorRuntime::apply_damage` (cooldown/armor/wear) без ослабления:
    при отключённом пути (неподдержанная броня) урон логируется, а не
    тихо отбрасывается. Смерть и дропы публикуются одной коммитацией
    чистой модели; viewer переносит дропы в существующий
    `dropped_items` (рендер/тик/pickup принятого runtime), а мёртвый моб
    скрывается из mob-рендера.
  - Только in-memory disposable состояние: сохранение не пишется
    (save-путь не менялся).
- Точные команды и результаты на чистой `0a76e5b`:
  - `cargo test --locked --offline -p beta-viewer --all-targets` →
    **PASS**: bin `266 passed, 0 failed, 3 ignored`, lib `133 passed`,
    новый `tests/mob_combat_runtime` `4 passed`, остальные цели без
    падений;
  - `cargo test --locked --offline -p beta-core` → **PASS**: lib
    `287 passed, 0 failed` (включая 8 новых `entities_combat`), все
    integration-цели без падений;
  - `cargo clippy --locked --offline -p beta-viewer -p beta-core
    --all-targets -- -D warnings` → **PASS**, exit 0;
  - `cargo fmt --all -- --check` → **PASS**; `git diff --check` → **PASS**;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет C02).
- Что доказано (unit-тесты интеграции, не native-паритет композиции):
  hit/miss и выбор ближайшего при обратном порядке вставки; промах не
  меняет состояние и не тратит RNG; hurt cooldown блокирует повтор до
  нативного порога `by > E/2`, chip-урон сильнее `au` проходит; смерть
  ровно на 0 и дроп всех четырёх native ID (289/319/35/288) с ровно 4
  double на дроп; повторная смерть отклоняется; радиус 16 / `< 2.0` /
  cooldown 20 / zombie 5 / creeper без урона; вне радиуса урона нет;
  невалидные reach/held item/ray/box/health/index отклоняются атомарно
  без изменения состояния и RNG; viewer: cooldown, атомарный отказ,
  публикация смерти+дропа вместе, перенос дропа в принятый runtime,
  retirement без дропа.
- Ограничения: нового нативного оракула для композиции нет и не
  создавалось; каждая составляющая нативно проверена ранее, но именно
  композиция бой/viewer доказывается unit-тестами. Мёртвый моб остаётся в
  принятом `MobEntities` (у него нет API удаления) и только скрывается из
  рендера; его движение/AI-события продолжаются, но урон идёт лишь через
  боевую модель. Reach для сокращения по блоку берёт unit-AABB
  `aimed_hit` (для неполных форм приближение; creative-контроллера в
  viewer нет). Line-of-sight `fw` и вертикальное перекрытие `gz.a` не
  моделируются (радиальный gate как в принятом mob_runtime). Износ
  held item при атаке, knockback сверх нативного, hurt-анимация, звук,
  частицы и XP не заявляются. Экран смерти не подключён: здоровье может
  дойти до 0 существующим survival-путём. Случайность дропа — явный
  `JavaRandom` (seed мира + 3), детерминированный replay, а не native
  `Math.random` порядок. Max health 20 единообразно (как принятый
  MobState); per-type native Y не заявлялся. Рендер дропа зависит от
  существующих dropped-item mappings (неотображаемый предмет логируется).
- Следующий шаг: координатору принять `0a76e5b…` и handoff-коммит; C02
  выполняет приёмку (`cargo test -p beta-viewer --all-targets`,
  `cargo test -p beta-core`, clippy, fmt, `python3 tools/check.py`) и
  регрессии `entities --strict` / `death-respawn --strict` (их контракты
  не менялись). Viewer smoke с реальным окном остаётся опциональным и не
  доказывает пиксельный паритет.

## DIMENSIONS-002-A01 — погода/время и портал в viewer (эта сессия)

- Задача: `DIMENSIONS-002-A01` только (C02 acceptance не выполнялся).
  Worktree `/home/andrew/173st/dimensions-a02`, ветка `agents/dimensions-a02`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования. Исходная
  ревизия `96ff4b3`. Предпосылка `DIMENSIONS-001` (core portal/travel/
  transport/weather + Rust core) принята и не переоткрывалась: принятые
  `crates/beta-core/src/weather.rs`, `light.rs`, `world.rs`, `motion.rs`,
  `dimensions.rs` и их fixtures не изменялись (`git diff` по ним пуст).
  Чужие worktree/refs/status не трогались; `docs/tasks/status/agy.json`
  не изменялся (владение карточки не включает его в этой сессии).
- **SHA коммита с кодом: `417e5e13933b65020335a6da12f098d354439147`**
  (`DIMENSIONS-002-A01: viewer weather clock and translucent portal pass`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/DIMENSIONS-002.md`, `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки, `docs/tasks/DIMENSIONS-001.md`,
  принятые `weather.rs`/`light.rs`/`dimensions.rs`, `tests/fixtures/dimensions/
  provenance.json`; байткод `ak`, `jp`, `uu`, `cv`, `dc`, `fd` сверен
  `javap -p -c -constants` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (только чтение; JAR не изменялся).
- Файлы: новые `crates/beta-view/src/portal.rs`,
  `crates/beta-viewer/src/portal_runtime.rs`,
  `crates/beta-viewer/src/weather_runtime.rs`; правки
  `crates/beta-view/src/lib.rs` (аддитивно: `pub mod portal`,
  `ViewError::UnsupportedPortal`, `Scene::portal_mesh_chunks`, пропуск id 90
  в opaque-меше, один scene-тест) и `crates/beta-viewer/src/main.rs`
  (регистрация модулей, поля `App`/`Gpu`, тики, отдельный portal draw,
  clear color, тест); этот handoff.
- Что сделано:
  - **Погода/время.** `WeatherRuntime` строит принятый
    `WeatherState::from_level_data(rain_time, raining, thunder_time,
    thundering)` из `WorldMetadata` и тикает его в том же 20 Hz цикле
    controller’а (без второго аккумулятора). За игровой тик:
    `state.tick(weather_enabled, &mut rng)` (Nether-провайдер выходит до
    таймеров/RNG), затем `world_time = wrapping_add(1)` — порядок как в
    `fd.l()` (`m()`, затем `ei.f()+1`). Нативный `fd.r` — незасеянный
    `Random`, поэтому viewer пинит его seed’ом мира ради
    детерминированного replay. Смена rain/thunder пишется в лог.
  - **Небо.** Каждый кадр `celestial_angle(world_time, partial, dim)` +
    `sky_subtraction(...)` (принятый `light.rs`) дают `SkySample`;
    clear color масштабируется `daylight_factor = 1 - sub/11` с полом
    0.15. Это скалярное затемнение фона, не рендер неба.
  - **Портал (блок 90).** `portal::mesh` строит плиту по нативным
    `ak.a(xp,III)` границам: при портале в X±1 — тонкая по Z
    `0.375..=0.625`, иначе тонкая по X `0.375..=0.625`. Карточка говорит
    «0.125..0.875», но байткод закреплённого JAR однозначен:
    `f5=0.5, f6=0.125`, границы `0.5-f5 .. 0.5+f5` и `0.5-f6 .. 0.5+f6`;
    реализована нативная истина, расхождение карточки отмечено здесь.
    Шесть граней с нативным face-shade, светом из прилегающей клетки,
    minimum-light 11 (`uu` emission) и тайлом 14 (тот же `hs`-аниматор,
    что уже принят PRESENT-001). UV: `u/v` берутся из границ плиты с
    нативным инсетом 0.01; у больших граней обе оси 0..1, поэтому UV
    точно равен полному тайлу в принятой full-cube разметке, у тонких
    торцов — поддиапазон тайла по той же формуле. Рендер идёт отдельной
    blended-отрисовкой (`fs_fluid`, depth write off, LessEqual) сразу
    после воды и до HUD, со своим pipeline и буфером. Геометрия
    кешируется по чанкам и пересканируется только для dirty-чанков.
  - **Контакт.** `PortalRuntime` повторяет нативный `dc`: при контакте
    `timeInPortal += 0.0125`, кламп 1.0, событие `portal.trigger` при
    старте с нуля, `portal.travel` при пересечении 1.0 (логируется один
    раз за пересечение — нативный переход измерения не выполняется);
    без контакта `-= 0.05`, кламп 0. Контакт = пересечение AABB игрока с
    единичным кубом клетки 90 через `BlockScene`. Ошибка запроса блока
    отбрасывает весь результат (`PortalContactError`), без частичного
    списка.
  - Только in-memory disposable состояние: в сохранение ничего не
    пишется (save-путь не менялся).
- Точные команды и результаты на чистой `417e5e1`:
  - `cargo test --locked --offline -p beta-viewer --all-targets` →
    **PASS: 469 passed, 0 failed, 3 ignored** по всем целям; новые:
    6 `portal_runtime`, 7 `weather_runtime`, 1 `sky_clear_color`;
  - `cargo test --locked --offline -p beta-view` → **PASS: 80 passed,
    0 failed** (включая 8 новых portal-тестов);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets --
    -D warnings` → PASS, exit 0; `cargo clippy ... -p beta-view --all-targets
    -- -D warnings` → PASS;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет C02); Xvfb smoke не выполнялся (C02).
- Что доказано: unit-тесты компонента — не приёмка. Покрыты: wiring
  погоды побайтово повторяет принятую модель `WeatherState` на 2000 тиков,
  детерминированный pin на 24000 тиков, Nether не двигает таймеры и не
  тратит world RNG, wrap `i64`; скаляр неба монотонен и 0/11 в полдень/
  полночь, NaN partial отклоняется без изменения состояния; границы
  портала по обеим осям, полный тайл у больших граней, culling,
  minimum-light 11, атомарные ошибки лимитов/неверного блока; контакт
  накапливается/спадает/клампится, trigger/travel однократны, bbox-скан и
  атомарная ошибка. Визуальный паритет не доказан.
- Ограничения: нет перехода между измерениями (только события в лог);
  нет пиксельного паритета неба (clear color — скалярная аппроксимация с
  полом, без дождя/облаков/частиц); статичные terrain-меши сохраняют
  загрузочный `sky_subtraction` (динамического relight нет); UV торцов
  выведен из той же байткодной формулы, но C01 portal-render oracle
  отсутствует, поэтому UV не оракульно проверен; геометрия портала
  статична (портал нельзя ставить/ломать в viewer), правки соседнего
  чанка на границе не пересобираются (недостижимо); block light 11 как
  динамическое обновление не заявляется; зеркальность/порядок полупрозрачных
  граней не сортируется по глубине.
- Следующий шаг: координатору принять
  `417e5e13933b65020335a6da12f098d354439147` и handoff-коммит; C02
  выполняет приёмку (`cargo test -p beta-viewer --all-targets`,
  `cargo test -p beta-view`, `python3 tools/check.py`, clippy, Xvfb smoke).
  Если нужен точный нативный UV портала — C01 portal-render oracle
  остаётся за Codex.

## PRESENT-001-A01 — Rust texture-animation math и mip-0 atlas update в viewer (эта сессия)

- Задача: `PRESENT-001-A01` только (C02 acceptance не выполнялся).
  Worktree `/home/andrew/173st/present-a01`, ветка `agents/present-a01`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылка
  `PRESENT-001-C01` принята и не переоткрывалась: fixtures не изменялись
  (SHA-256 после работы: `native.tsv`
  `c752a143eb2f7efb1bc6a2dd76bb184a1d0afcd87d7ea471d44f92c471a4c058`,
  `frames.tsv` `19720acdb2ec2a0680512262bf3922ffbde7a12654f35e15ba1d4c3ef2759bea`,
  `audit.json` `1616a80969aa526d201499ad6f4464532bd382817b9309e041a7ff5b76cece27`
  — совпадают с пинами C01). Чужие worktree/refs не трогались.
- **SHA коммита с кодом: `369db21e4ab92370fcf1bb836f55e42fe3a90f80`**
  (`PRESENT-001-A01: Rust texture animation math and mip-0 atlas update`).
  Этот handoff и status-запись зафиксированы следующим коммитом; его SHA
  выводится Git.
- Прочитаны полностью раздел A01 `docs/tasks/PRESENT-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`/`codex.md`,
  `tests/fixtures/texture_animation/provenance.md`,
  `tools/oracle/texture_animation_audit.py`,
  `tools/oracle/src/TextureAnimationOracle.java`; байткод `aw, ji, in, uu,
  cg, if, hs, sd, vs, oh` сверен `javap -p -c -constants` по закреплённому
  JAR (SHA `af1fa04b…db4c`, только чтение).
- Файлы: новый `crates/beta-viewer/src/texture_animation.rs`; в
  `crates/beta-viewer/src/main.rs` только `mod texture_animation;`, поле
  `App.texture_animation`, инициализация от world seed, поле
  `Gpu.terrain_texture` и per-frame хук с `queue.write_texture`; этот
  handoff, `docs/tasks/status/agy.json`. `lib.rs`, фикстуры, oracle,
  Python-тесты, очередь, `Cargo.toml`/`Cargo.lock` и native assets не
  изменялись.
- Что сделано:
  - `TextureFxKind` для шести классов с pinned обфусцированными именами
    (`native_name`/`from_native_name`), pinned icon (237/238/14/31/205/206)
    и `aw.e` tile-grid (1, кроме `if`/`oh` — 2).
  - `TextureFx` хранит поля `aw` (`image: [u8;1024]`, `icon`, `tiles`,
    `fancy = aw.c`) и per-kind state ровно по полям оригинала:
    `cg/if/vs/oh` — `g,h,i,j: [f32;256]` (у `if`/`oh` ещё счётчик `k`);
    `hs` — `g: i32` + `h: [[u8;1024];32]`; `sd` — `g,h: [f32;320]`.
  - `tick(&mut JavaRandom)` воспроизводит `aw.a()V` каждого класса в
    порядке операций байткода: f32-арифметика как в Java (IEEE
    round-to-nearest, `f2i` = Rust `as i32`), `Math.random()` =
    `nextDouble`, `in.a` = `beta_core::math::sin`; `hs` игнорирует
    переданный генератор, его `new Random(100L)` строит 32 кадра в
    конструкторе (локальная переменная, как в оригинале).
  - Atlas: `TextureAnimations::tick_frame(&mut atlas) -> Vec<AtlasTile>`
    тикает все шесть анимаций один раз, пишет `e x e` плиток 16x16 по
    pinned icon index в сохранённый 256x256 RGBA terrain image и отдаёт
    плитки для upload. В `frame()` viewer хук стоит после получения `Gpu`
    (один раз за отрисованный кадр, вне `focused`-ветки) и пишет каждую
    плитку в mip 0 через `queue.write_texture`; mip’ы не перегенерируются,
    потому что sampler зажимает LOD в 0. `aw.c` остаётся false — в viewer
    нет настройки fancy graphics.
- Точные команды и результаты на чистой `369db21`:
  - `cargo test --locked --offline -p beta-viewer --all-targets` →
    **PASS**: bin `252 passed, 0 failed, 3 ignored` (включая 5 новых
    `texture_animation` тестов), lib `133`, loader `14`, остальные цели
    без падений;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets --
    -D warnings` → PASS (exit 0);
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор в C02).
- Что доказано: все **1152/1152** строки `native.tsv` (6 types × 3 seeds ×
  64 frames; SHA-256 каждого 1024-байтного `aw.a`) и все **10/10**
  pinned full frames из `frames.tsv` совпали побайтово: `cg/if/vs/oh`
  повторяют последовательность `Math.random()` (256 nextDouble за кадр,
  у `sd` 64), `hs` не зависит от seed и совпал на обоих краях 32-кадрового
  периода (кадр 0 и 31). Тест-мутация отвергает неверный seed/type/frame и
  подменённый кадр. Atlas-тест: ровно 12 плиток (1+4+1+1+1+4) записаны по
  pinned icon positions, остальные плитки synthetic-атласа byte-identical.
  Unit-тесты компонента сами по себе приёмкой не являются — C02 проверяет
  интеграцию.
- Ограничения: число кадров зависит от render rate (native тикает раз за
  отрисованный кадр; фикстура пинит кадры, а не время). Визуальный паритет
  не заявлен: сравнение идёт по 1024-байтным изображениям и SHA-256, а не
  по пикселям на экране; fancy-graphics ветка (`aw.c = true`) реализована
  по байткоду, но фикстурой не покрыта (oracle не исполняет
  `aw.a(ji)V`); совместная последовательность RNG шести анимаций в viewer
  детерминирована seed’ом мира и не претендует на native unseeded порядок;
  atlas upload проверен unit-тестом на CPU и компиляцией хука, живой
  GPU-прогон — только C02 smoke. Мир/сохранения не изменяются.
- Следующий шаг: координатору принять `369db21…` и handoff-коммит; C02
  выполняет интеграцию и приёмку (viewer smoke при разрешении guard’а,
  сверка call site раз в кадр, изменение только шести анимированных
  плиток).

## NET-001-A02 — клиентский connection loop: TCP, mp/nz handshake, 20-тиковый lz (эта сессия)

- Задача: `NET-001-A02` только (C02 strict runner не выполнялся). Worktree
  `/home/andrew/173st/net-a02`, ветка `agents/net-a02`; модель SubQ Savant
  1.4 Free (opencode), без делегирования. Предпосылка `NET-001-A01`
  принята и не переоткрывалась: `packet.rs`, `registry.rs`, `codec.rs`,
  `network_probe.rs`, `Cargo.toml`, `lib.rs` и fixtures не изменялись
  (`git diff` по ним пуст; SHA-256 fixtures после работы совпадают с
  пинами C01: input `d04580fc…751a`, native `c744230b…88e`, registry
  `ed098325…68ed`, provenance `01aefeb9…f151`, audit `c66ed709…1d85`).
  Чужие worktree/refs не трогались; в `docs/tasks/status/agy.json`
  записи `NET` нет, и она не выдумывалась.
- **SHA коммита с кодом: `0264ae67706ea823122d534985d6dee126d6a959`**
  (`NET-001-A02: client connection loop with native mp/nz/lz handshake`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью раздел A02 `docs/tasks/NET-001.md`, `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки; байткод `wz.run`, `nb`, `nz`,
  `gg.a`, `pf`, `xj`, `xl` сверен `javap -p -c` по закреплённому JAR
  (SHA `af1fa04b…db4c`; native клиент не исполнялся).
- Файлы: `crates/beta-protocol/src/connection.rs` (заполнена заглушка),
  новый `crates/beta-protocol/examples/client_probe.rs`, новый
  `crates/beta-protocol/tests/connection_loop.rs`, этот handoff.
- Что сделано:
  - `connection.rs`: `ConnectionState::{Connecting,Handshaking,LoggingIn,
    Playing,Closed}`. `connect` открывает TCP (Connecting), ставит
    `set_read_timeout(30 s)` (native `setSoTimeout(30000)`), запускает
    reader/writer потоки (native `pf` read/write threads) и ставит в
    очередь `mp(username)` → Handshaking. Ответ `mp` ровно `"-"` (один
    code unit `0x2d`) → очередь `nz(username, 14)` → LoggingIn; иначе
    `OnlineModeUnsupported`. Ответ `nz` сохраняет entity id, seed,
    dimension, сбрасывает позу и счётчик keepalive, включает
    `terrain_loading` → Playing. `0xFF` принимается в любом состоянии.
  - Reader декодирует поток A01-кодеком `decode_next(Side::Clientbound)`
    (id + payload, без length-prefix) из буфера накопления с лимитом
    (default 1 MiB, аналог native overflow-порога `x > 1048576`) в
    **bounded** `sync_channel(incoming_capacity)`: при заполнении очереди
    reader блокируется (backpressure), а не растит память. SO_TIMEOUT
    (`WouldBlock`/`TimedOut`) → `ReadTimeout` (native read thread
    отключается по `SocketTimeoutException`), EOF → `EndOfStream`,
    кодек-ошибка → типизированный `Codec`.
  - Writer дренит **bounded** `sync_channel(outgoing_capacity)`; публичный
    `send` использует `try_send` → `OutgoingBufferFull` при заполнении,
    очередь не растёт безгранично. `tick()` разбирает ≤100 пакетов за тик
    (native `pf.b`), применяет `0x0A–0x0D` к `PlayerState` (позиция/
    rotation/on_ground), `0x01` к login, `0xFF` к disconnect, и отдаёт
    `ClientEvent::{LoggedIn, Packet, Disconnect, EndOfStream,
    KeepAliveSent}`; 0x32–0x35/0x05/0x65 приходят `Packet`-событиями, `0x33`
    несёт только распакованные bytes в `Packet::Chunk` (без мира/рендера).
  - `gg.a()`-таймер: каждые 20 тиков, пока `terrain_loading`, `tick()`
    ставит в очередь `lz` и отдаёт `KeepAliveSent`;
    `finish_terrain_loading()` останавливает таймер (в native экран
    загрузки закрывается после скачивания мира).
  - `client_probe.rs`: CLI `<host:port> [username] [max-ticks]`, тикает
    подключение с 50 мс и печатает события.
- Точные команды и результаты на чистой `0264ae6`:
  - `cargo test --locked --offline -p beta-protocol` → **PASS: 21 lib
    тест + 4 integration (`connection_loop`) + 0 doc, 0 failed**;
  - `cargo test --locked --offline -p beta-protocol --all-targets` →
    **PASS** (21 lib, 4 connection_loop, 9 network_probe example,
    0 client_probe);
  - `cargo clippy --locked --offline -p beta-protocol --all-targets --
    -D warnings` → PASS (после замены `% 20 == 0` на
    `is_multiple_of(20)` по `manual_is_multiple_of`);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - A01-регрессия: `cargo run --quiet --locked --offline -p beta-protocol
    --example network_probe < tests/fixtures/network/input.tsv >
    /tmp/opencode/network-rust-a02.tsv` + `cmp … tests/fixtures/network/
    native.tsv` → **PASS: байтово идентично**, SHA-256 обеих сторон
    `c744230b…88e`;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор в C03).
- Что доказывает `connection_loop.rs` (локальный scripted server,
  только `std::net`): сервер принимает `mp` и сверяет его с native
  `mp-prelogin` (`0200070050006c00610079006500720031`), отвечает `"-"`,
  принимает `nz` и сверяет с native `nz(username,14)` по байткоду
  (`010000000e0007…0000…00`), затем отдаёт native-поток из C01
  (`nz-login`, `stream-clientbound`, `af`, `vh`, `ev`, `ig`,
  `ef-chunk-tiny`, `s-equipment`, `mn`) и `yr-disconnect`; клиент обязан
  отдать `lz` (`00`) ровно на 20-м Playing-тике (19 тиков — ни одного
  `KeepAliveSent`). Тест также проверяет применённую позу (`ev`/`ig`),
  login (entity 123456, seed −42, dimension −1), inflate 0x33
  (`g = 01 02`), события `hg/rc/se/s/mn` и disconnect. Отдельные тесты:
  hash ≠ `"-"` → `OnlineModeUnsupported`; read timeout 50 мс (default
  30 с) → `ReadTimeout`; лимит буфера 16 байт → `ReadBufferOverflow`;
  unit: bounded outgoing-канал отклоняет третий пакет при capacity 2,
  закрытый канал → `Closed`.
- Ограничения: серверной стороны нет (Server JAR отсутствует),
  online-mode/session auth не реализованы (явная ошибка), шифрования в
  Beta 1.7.3 нет. Codec покрывает 21 из 57 пакетов: зарегистрированный
  вне-scope пакет от сервера обрывает соединение `UnsupportedPacketId`
  (пропустить его без length-prefix нельзя). Мир и рендер не
  интегрированы: 0x33 отдаёт только bytes, 0x32–0x35/0x05/0x65 только
  события; `0x03/0x04/0x06/0x08/0x09` тоже приходят `Packet`-событиями,
  но в игровое состояние не применяются (применяются только login и
  поза 0x0A–0x0D). `terrain_loading` очищает вызывающий код, а не
  автоматический счётчик чанков world downloader. Тики 20 TPS должен
  вызывать вызывающий `tick()`; пример подключается только к реальному
  серверу. Unit/integration тесты сами по себе не являются приёмкой;
  native клиент не исполнялся, порядок handshake подтверждён байткодом.
- Следующий шаг: координатору принять `0264ae6…` и этот handoff-коммит;
  C02 создаёт strict network runner (`tools/parity/network_run.py`) по
  замороженному C01-корпусу (probe A01 байт-идентичен), viewer-интеграция
  соединения (мир/рендер) остаётся отдельной задачей.

## NET-001-A01 — Rust реестр пакетов, codec и network_probe (эта сессия)

- Задача: `NET-001-A01` только (A02 connection loop и C02 runner не
  выполнялись). Worktree `/home/andrew/173st/net-a01`, ветка
  `agents/net-a01`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. Предпосылка `NET-001-C01` принята и не переоткрывалась:
  ancestor `28e318f` (fixtures + скелет крейта) + handoff `95a6ecb`;
  замороженные фикстуры не изменялись (SHA-256 сверены после работы:
  input `d04580fc…751a`, native `c744230b…88e`, registry
  `ed098325…68ed`, provenance `01aefeb9…f151`, audit `c66ed709…1d85` —
  совпадают с пинами C01), `Cargo.toml`/`lib.rs`/`connection.rs` не
  трогались. Чужие worktree/refs не трогались; в
  `docs/tasks/status/agy.json` записи `NET` нет, и она не выдумывалась.
- **SHA коммита с кодом: `b3ab599ce10ff6746863f61386900147ab6d145f`**
  (`NET-001-A01: Rust packet registry, codec and network probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git
  и сообщён координатору в отчёте.
- Прочитаны полностью раздел A01 `docs/tasks/NET-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md`/`agy.md`,
  `tests/fixtures/network/{input.tsv,registry.tsv,provenance.json}`,
  `tools/oracle/network_codec_corpus.py` и
  `tools/oracle/src/NetworkCodecOracle.java`. `native.tsv` при реализации
  не читался (probe его тоже не читает); сравнение выполнено внешним
  `cmp` после реализации. Семантика сверена javap-байткодом `ki`
  (сторона/`Bad packet id`/EOF→null, строка), `ef` (dims `read()+1`,
  capacity `d*e*f*5/2`, один `Inflater.inflate`, `write(g,0,h)`),
  `wu` (цикл по `f`, массивы целиком), `ig/eu/mn/jv/af/vh` (типы
  чтения/записи) закреплённого JAR (только чтение).
- Файлы: `crates/beta-protocol/src/packet.rs`, `registry.rs`,
  `codec.rs`, новый `crates/beta-protocol/examples/network_probe.rs`,
  этот handoff. `connection.rs`, `Cargo.toml`, `lib.rs`, fixtures и
  tools не изменялись (`git status` по ним пуст).
- Что сделано:
  - `packet.rs`: `Packet` для 21 пакета; поля хранят нативные Java-типы
    (`i32` там, где клиент пишет `writeShort`/`writeByte`/`write(int)` —
    `0x05/0x08(eu i16 по байткоду)/0x10/0x0E/0x35/0x65`, `i8` для
    byte-полей `nz.d`/`ox.a`); `JavaString` — `Vec<u16>` UTF-16 code
    units без валидации surrogate (пары и одиночные сохраняются).
  - `registry.rs`: все 57 записей с направлениями; `render_tsv_line`
    побайтово равен строкам `registry.tsv` (unit-тест сверяет весь файл
    `include_str!`); `lookup`/`validate` возвращают типизированные
    `UnknownPacketId`/`WrongSide`, не паники.
  - `codec.rs`: big-endian примитивы через `Reader`, `bool8`
    (запись 0/1, чтение «ненулевой = true»), raw-bit `f32`/`f64` с
    native NaN-канонизацией при записи (`0x7fc00000`/`0x7ff8…`),
    `JavaString` с per-packet max (16/32/119/100) и отказом при
    отрицательной длине до чтения данных, точные усечения
    (`0x12345 -> 0x2345`, `65535 -> -1`, `300 -> 44` для `0x65`),
    `0x34` — `f` как i16, пишется только первые `f` позиций, массивы
    `d`/`e` целиком, читается `f = readShort() & 0xffff`,
    `0x33` — zlib inflate через `flate2::Decompress` в предвыделенный
    буфер capacity `d*e*f*5/2` с zero-pad (один вызов как native
    `Inflater.inflate`; обрезанный stream даёт частичный результат,
    битый — `InflateFailed`), сохранение несогласованности `h`/`g`:
    запись пишет `g[0..h]`, при `h > g.len()` — типизированная
    `ChunkLengthExceedsData`, при `h < 0` — `InvalidChunkLength`.
    `decode_next` повторяет `ki.a(dis, side)`: конец потока и обрезанный
    payload → `None`, неизвестный id/неверная сторона — ошибка,
    зарегистрированный вне-scope id — `UnsupportedPacketId`.
  - `network_probe.rs`: строгая валидация входа (ASCII/LF/финальный LF,
    канонические десятичные, hex только lowercase, диапазоны по тегам,
    byte-i8 только `-128..127`, строки ≤ max пакета, лимиты корпуса
    `ef` dims 1..16/`h` ≤ 4096/`h == |g|`, `wu f` ≤ 8 с
    `|c|=|d|=|e|=f`, ≤2 stream, ≤8 reject+truncated, стороны по
    реестру, stream-refs только codec-кейсы), вывод группируется как
    native capture (codec → stream → reject/truncated), весь вывод
    собирается в памяти — поздняя ошибка даёт пустой stdout, stderr и
    exit 2 (проверено подпроцессом).
- Точные команды и результаты на чистой `b3ab599`:
  - `cargo run --quiet --locked --offline -p beta-protocol --example
    network_probe < tests/fixtures/network/input.tsv >
    /tmp/opencode/network-rust.tsv` + `cmp
    /tmp/opencode/network-rust.tsv tests/fixtures/network/native.tsv`
    → **PASS: байтово идентично**, exit 0, 28259 байт, SHA-256 обеих
    сторон `c744230b1c5f2067e155e31ff41b831f5faf59f4cd9fd28ab1c872efa50aa88e`;
    первого расхождения нет; 42 кейса (33 codec, 2 stream, 6 reject,
    1 truncated);
  - `cargo test --locked --offline -p beta-protocol` → **PASS: 18 lib
    тестов, 0 failed** (реестр побайтово по фикстуре, усечения,
    surrogate-строки, NaN/`-0.0`, `bool8`, stream-до-None, `0x34`
    whole-arrays, `0x33` inflate/h-g/bad-zlib/отрицательный h,
    неизвестный id/сторона/unsupported без паник);
  - `cargo test --locked --offline -p beta-protocol --example
    network_probe` → **PASS: 9 тестов** (точные строки keepalive/
    truncate/stream/reject/truncated/bad-zlib, строгая валидация
    ×14, подпроцесс: валидный вход → точный stdout, поздняя ошибка →
    exit ≠ 0 и пустой stdout); `--all-targets` → те же 18 + 9;
  - `cargo clippy --locked --offline -p beta-protocol --all-targets --
    -D warnings` → PASS (после фикса `manual_is_multiple_of` ×3 и
    `collapsible_if`); `cargo fmt --all -- --check` → PASS;
    `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался
    (запрещён назначением; его выполняет координатор в C03).
- Что доказано: все 42 frozen-кейса воспроизводятся настоящим
  probe-выводом побайтово, включая усечения `0x05/0x08/0x0E/0x10/0x35/
  0x65`, канонизацию NaN при записи (`7fc00001 -> 7fc00000`),
  surrogate-строку `pe`, stream без length-prefix, reject-строки
  (`error:IOException` для wrong-side/unknown/over-max/negative/
  bad-zlib) и `ok:null` для обрезанного payload. Реестр из 57 записей
  побайтово равен `registry.tsv` уже в unit-тесте. Unit-тесты сами по
  себе приёмкой не являются — доказательство выше именно byte-comparison.
- Ограничения: codec покрывает только 21 из 57 пакетов (остальные при
  декодировании — `UnsupportedPacketId`; reject-строка с таким id даёт
  ошибку probe вместо native-статуса, в корпусе таких кейсов нет).
  Сжатие `0x33` при записи не выполняется (compressed bytes opaque,
  как в карточке); обрезанный посредине `ig` payload даёт `None`,
  хотя native `read()` вернул бы `-1` → `true` (в корпусе не пинится).
  Probe зеркалит лимиты корпуса C01 для входа (≤2 stream, ≤8 reject,
  `ef`/`wu` границы) и не требует полного покрытия 21 пакета.
  Connection loop (A02), strict runner (C02) и серверная сторона
  отсутствуют (Server JAR нет).
- Следующий шаг: координатору принять `b3ab599…`; C02 создаёт strict
  runner `tools/parity/network_run.py` (probe уже байт-идентичен),
  A02 реализует `connection.rs` поверх `Packet`/`decode_next`/
  `encode_packet` этого коммита.

## REDSTONE-001-A03 — viewer runtime: отдельная redstone-очередь, клики и публикация (эта сессия)

- Задача: `REDSTONE-001-A03` только (C02 strict runner и C03 не
  выполнялись). Worktree `/home/andrew/173st/redstone-a03`, ветка
  `agents/redstone-a03`; модель MiMo-V2.6-Flash Free (opencode), без
  делегирования. Предпосылки приняты и не переоткрывались:
  `REDSTONE-001-C01` (oracle + core/extended фикстуры), A01
  (`crates/beta-core/src/redstone.rs`, трейт `RedstoneWorld` /
  `RedstoneRuntime`, core fixture байт-идентична), A02
  (`redstone_piston.rs` / `redstone_dispenser.rs`, extended fixture
  байт-идентична) — их контракты и фикстуры не менялись: `git diff`
  по `crates/beta-core`, `tests/fixtures/redstone*`, `tools/oracle`
  пуст. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не изменялся (записи `REDSTONE` там
  нет, она не выдумывалась); отметка `agent_session.py start agy`
  не ставилась (ветка `agents/redstone-a03` ≠ `agy/development`).
- **SHA коммита с кодом: `2a50ebd16d4ce77b0d4e51b8b82afba8e279b206`**
  (`REDSTONE-001-A03: viewer redstone runtime in the frame loop and
  click path`), родитель `eef02f598e35135f43df63ac47952a344e3d71af`.
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git
  и сообщён координатору в отчёте.
- Прочитаны полностью раздел A03 `docs/tasks/REDSTONE-001.md`,
  `AGENTS.md`, `docs/workflow.md`, обе handoff-цепочки, принятые
  `crates/beta-core/src/redstone.rs` (трейт, `pump`, `activate`,
  `notify_neighbors`, `stepped_on`), `redstone_piston.rs` /
  `redstone_dispenser.rs`, `tick_queue.rs`, существующие viewer
  runtime (`tick_runtime`, `fluid_runtime`, `grass_runtime`,
  `door_runtime`, `placement_runtime`) и путь публикации правок в
  `main.rs` (`interact` → relight → `rebuild_dirty_chunks`,
  `publish_natural_block`, `tick_world`).
- Файлы: новый `crates/beta-viewer/src/redstone_runtime.rs`, новый
  `crates/beta-viewer/tests/redstone_runtime.rs`, правки
  `crates/beta-viewer/src/main.rs`, этот handoff.
  `crates/beta-viewer/src/door_runtime.rs`, `placement_runtime.rs`,
  `beta-core` и все fixtures не изменялись (`git diff` по ним пуст).
  Два untracked отладочных скретча этой же задачи
  (`tests/zz_scratch.rs`, `tests/zz_scratch2.rs`) удалены до коммита и
  в него не входили.
- Что сделано:
  - `redstone_runtime.rs`: адаптер `BlockSceneAdapter` поверх клона
    `BlockScene` — чтение вне `0..128` как native `fd.a` (воздух при
    загруженном чанке, ошибка при выгруженном), запись id/meta через
    `apply_block_states` с записью changed-клеток, normal-cube по
    таблице маппингов viewer с fallback на `opacity_level`, плиты/
    поршень-тайл/диспенсер-слоты как side-таблицы, `record_*` в
    side-списки. `ViewerRedstoneRuntime` = принятый
    `beta_core::redstone::RedstoneRuntime<BlockSceneAdapter>` со
    **своей** очередью `TickQueue` и **своим** `world_time` плюс
    50 мс аккумулятор (`REDSTONE_TICK`) и транзакционный слой: клон
    сцены → операция → публикация `RedstoneOutcome` при успехе, при
    ошибке — восстановление из снапшота (время, очередь с due,
    сцена, tile-таблицы; burnout/tracked-RNG не восстанавливаются —
    пересид, задокументировано в модуле). `tick` = `pump(false)` →
    `stepped_on` для плит под AABB игрока → `time+1`.
  - `main.rs`, поле `App.redstone_runtime` (`with_normal_cubes` по
    маппингам и seed мира); в `frame()` **после** fluid-цикла и
    **до** controller-цикла с `tick_world`: `accumulate(dt)` +
    `while ticks_due() > 0 { tick_redstone() }`; порядок
    «redstone после fluid, до grass» задокументирован комментариями
    в обоих местах (красная строка в `frame` и в цикле
    controller'а), очереди три, раздельные по дизайну карточки.
  - `publish_redstone_outcome`: `outcome.scene` → published
    `BlockScene`, `sync_edited_blocks`, relight **всех клеток с
    изменившимся id** (факел 75↔76 emission 0↔7, повторитель
    93↔94 emission 0↔9 — обязательный relight для 76 из карточки),
    патч light в `scene_chunks`, `rebuild_dirty_chunks` (существующий
    dirty/mesh путь); без changed-клеток публикации нет.
  - Клик в `interact()`: RMB по `64|71|69|77|93|94|23` →
    `redstone_runtime.activate(...)`; при `handled` —
    `redstone_click_edit` (публикация + `BlockEdit`). Железная дверь —
    handled no-op **без** Err (старая ошибка
    «iron door requires redstone» удалена); деревянная дверь идёт через
    runtime (`core le.a`), питание приоритетнее клика при следующем
    neighbour-change. При `handled=false` работает прежний локальный
    путь (`door_runtime::activate` как fallback, иначе placement),
    поэтому `door_runtime.rs` не менялся. Уведомление после каждой
    опубликованной игроком правки: primary-клетка →
    `notify_neighbors` (как `fd.i` после `lm.a`) — дверь под питанием
    переоткрывается, провод теряет опору; вторичные клетки той же
    правки (leaf marks, farmland cover, drops) не уведомляют.
  - Плиты: токен `player` = AABB игрока (`controller.state.bbox`) ∩
    `plate_box` (бокс `bv.h` в той же f32-арифметике), опрос каждый
    тик; каменная плита (запрос мобов `a(ls)`) игроком не нажимается —
    mob/any в viewer недоступны, честное ограничение, не подмена
    none-токеном. `placement_runtime` не менялся: размещение
    redstone-блоков игроком не добавлялось.
- Точные команды и результаты на чистой `2a50ebd` (рабочее дерево
  чистое, все пять прогонов на одном дереве):
  - `cargo test --locked --offline -p beta-viewer --all-targets` →
    **PASS: 446 passed, 0 failed, 3 ignored** по всем целям, включая
    новые `tests/redstone_runtime` **12 тестов**: порядок 50 мс
    (49 мс не даёт тика, click не расходует часы, pump в t=20 до
    `time++`), рычаг вкл/выкл с затуханием провода и пульс кнопки 20
    тиков, инверсия факела с задержкой ровно 2 и попадание смены
    id 76→75 в `changed` для relight, повторитель delay 2 и цикл
    клика 2→4, деревянная плита press/scheduled release + каменная
    плита отклоняет игрока, двери (питание важнее клика при следующем
    notify / железная — handled no-op), piston blockEvent extend и
    retract с `uk`-таблицей, dispenser spawn стрелы на t=4
    (позиция, blockfx 1002, слот 2→1), атомарный отказ (время и
    очередь восстановлены, сцена не тронута, runtime работоспособен),
    `plate_box` против строгого native-теста;
  - `cargo test --locked --offline -p beta-core` → **PASS: 407
    passed, 0 failed**;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets --
    -D warnings` → PASS (первый прогон поймал `clippy::map_identity`
    в `notify_neighbors` адаптера, исправлено, повторный exit 0);
  - `cargo fmt --all -- --check` → PASS (после `cargo fmt --all`,
    затронуты только файлы этой задачи); `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался
    (запрещён назначением; его выполняет координатор в C03).
- Что доказано: юнит-тесты компонента — **не приёмка** (байт-паритет
  остаётся за фикстурами C01 и probe A01/A02). Доказано, что рантайм
  отделён от fluid/grass очередей и качается строго по 50 мс, что все
  перечисленные в карточке сценарии идут через адаптер с атомарной
  публикацией и relight смены id, и что отказ записи ничего не
  публикует и восстанавливает runtime.
- Ограничения: рендер и прицеливание провода, рычага, кнопки,
  повторителя, поршня и диспенсера не входят в A03 (по карточке),
  поэтому в игре сегодня реально кликабельны в первую очередь двери
  64/71 (`RayShape::Door`); клики 69/77/93/94/23 маршрутизируются и
  покрыты тестами, но прицелом станут доступны после рендера этих
  блоков. Звук/частицы/спавны (`click_sound`, playevent 1003, fizz,
  spawn стрелы) только записываются в outcome и логируются, не
  воспроизводятся; spawn-записи диспенсера сущностями не становятся.
  Изменения мира от fluid/tick рантаймов redstone-очередь не
  уведомляют — уведомление даётся только для primary-клетки правки
  игрока. Клик или notify у самой границы окна 5×5 чанков может
  вернуть unloaded-cell ошибку трейта A01 и быть отклонён (окно не
  расширялось). Очередь, burnout и tracked-RNG в сохранение не
  пишутся; восстановление после ошибочной транзакции пересидит RNG и
  начинает с пустого burnout-списка (успешные операции этим путём не
  идут). Клик при `handled=false` уходит на прежний локальный путь.
  Каменная плита всегда unpressed (нет мобов). Размещение
  redstone-блоков игроком не добавлялось, рендер `uk`-анимации не
  подключён.
- Следующий шаг: координатору принять
  `2a50ebd16d4ce77b0d4e51b8b82afba8e279b206` (и этот
  handoff-коммит); C02 создаёт строгий runner
  `tools/parity/redstone_run.py` по двум фикстурам C01 (probe
  байт-идентичен в обеих), C03 регистрирует группу `redstone`,
  прогоняет `beta-viewer --all-targets` и общую приёмку.

## REDSTONE-001-A02 — Rust поршень и диспенсер в ядре, байт-паритет с C01 extended (эта сессия)

- Задача: `REDSTONE-001-A02` только (A03 viewer, C02 runner и C03 не
  выполнялись). Worktree `/home/andrew/173st/redstone-a02`, ветка
  `agents/redstone-a02`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. Предпосылки `REDSTONE-001-C01` (core+extended
  fixtures) и A01 (`crates/beta-core/src/redstone.rs`, трейт
  `RedstoneWorld` и `RedstoneRuntime`; core probe байт-идентичен)
  приняты и не переоткрывались: трейт и замороженные фикстуры не
  изменялись (SHA-256 после работы: core input `9f14213e…4880`,
  core native `271ef0d2…faef7`, extended input `d6d29847…cab5`,
  extended native `a69a567c…5a5e10` — совпадают с пинами C01),
  чужие worktree/refs/status не трогались.
- **SHA коммита с кодом: `57f0254696f7ff7393bf4688507d0c679207a218`**
  (`REDSTONE-001-A02: piston and dispenser in Rust core, extended
  fixture byte parity`). Этот handoff зафиксирован следующим
  коммитом; его SHA выводится Git и сообщён координатору в отчёте.
- Прочитаны полностью `docs/tasks/REDSTONE-001.md` (A02),
  `AGENTS.md`, `docs/workflow.md`, обе handoff-цепочки,
  `tests/fixtures/redstone_extended/{input.tsv,native.tsv,provenance.md}`,
  `tools/oracle/src/RedstoneOracle.java`; байткод
  `jq, h, ut, uk, xq, az, rw, fd, lm, ow, wj` сверен `javap -p -c`
  по закреплённому JAR (SHA `af1fa04b…db4c`), таблицы `uu.h()`
  (material `ln.j()`), `uu.m()` (hardness `bo`), `uu.o`, `uu.f()` и
  `wj.a/b/c/d` получены reflection-пробой из JAR.
- Файлы: новый `crates/beta-core/src/redstone_piston.rs`, новый
  `crates/beta-core/src/redstone_dispenser.rs`, минимальная
  регистрация в `crates/beta-core/src/redstone.rs` (`#[path]`-модули
  под `redstone`, константы 34/36/49, busy-флаги `jq.b` по типам
  33/29 и gaussian-spare в runtime, диспатч neighbor/blockEvent/
  activate/updateTick/onAdded/onRemoved), новые
  `crates/beta-core/tests/redstone_piston_fixture.rs` (5 тестов) и
  `crates/beta-core/tests/redstone_dispenser_fixture.rs` (4 теста),
  этот handoff. `examples/redstone_probe.rs` не изменялся: он уже
  разбирал extended-протокол (tileinv `uk`/`az`, tiles-снапшоты) —
  после диспатча A02 тот же probe читает extended-вход и печатает
  точный протокол без правок, строгая staged-выдача сохранена
  (проверено подпроцессом: неизвестный ID 200 и лишний аргумент →
  exit 2, stdout 0 байт).
- Поршень (`redstone_piston.rs`): `jq.h` (gate: `meta==7` выход,
  powered+не-extended → rawmeta `dir|8` + blockEvent 0, иначе
  rawmeta `dir` + blockEvent 1), `jq.f` байт-в-байт (исключённое
  направление взгляда + шесть безусловных проб), статический
  `jq.a(id,fd,III,flag)` (обсидиан 49 отказ; extended поршень
  отказ; не-extended поршень — только tile-проверка; иначе
  `m()==-1` (7/36/90) и `h()==2` отказ, `h()==1` отказ только при
  `flag=false`, tile (`uk`/`az`/rw-блоки 23/25/52/54/61/62/63/68/84)
  отказ), статический `jq.h(fd,III,dir)` и `jq.i` (скан ≤13,
  отказ на 12-м pushable при `count==12`, air/`h==1` — успех без
  счёта), `jq.a(type 0/1)`: extend переписывает цепь назад как
  `36`+`uk` (голова `uk(34, dir|sticky8, dir, 1, 0)`, блоки
  `uk(id, meta, dir, 1, 0)`) нетрекаемым `fd.a(IIIII)` без
  setblock/notify, затем setmeta+звук `tile.piston.out`
  (draw `nextFloat*0.25+0.6`); retract: `uk.l()` головы
  (removetile uk → setblock восстановленного → removetile none →
  notify), клетка поршня `36`+`uk(this, dir, dir, 0, 1)`, липкий
  pull кандидата `a(...,false)` с `h==0`/поршнем (голова →
  `36`+`uk(id, meta, dir, 0, 0)`, звук на клетке головы) либо
  `pulled` через `uk.l()` второй клетки, иначе очистка головы;
  звук `tile.piston.in` (`nextFloat*0.15+0.6`). Плюс `h.b`
  neighbor/onRemoved (orphan-очистка, дроп extended поршня позади),
  `ut.b` onRemoved/`ut.c` no-op/`ut.a` activate без tile, поля `uk`
  (`a/b/c/i/j/k/l`) аксессорами `uk_progress_at`/`uk_offset`.
- Диспенсер (`redstone_dispenser.rs`): `xq.b` rising-edge
  (`changed>0 && uu.f() && (fd.s(self)||fd.s(above))` → schedule
  delay 4; дубли потребляют sequence как в A01), updateTick
  повторная проверка `fd.s`, `az.b()` reservoir-выбор слота
  (`nextInt(1)`, `nextInt(2)`, … только по непустым слотам) и
  `az.a(slot,1)` (count−1, слот пуст при count≤1), spawn-записи
  `sl` (262) / `vv` (344) / `by` (332) на
  `(x+dx*0.6+0.5, y+0.5, z+dz*0.6+0.5)` и `hl` для прочих
  (`y−0.3`, со стеком; motion-draws `nextDouble`+3×`nextGaussian`
  потребляются до spawn), blockfx/playevent `1002`→`2000`
  (param `(dx+1)+(dz+1)*3`) для снарядов, `1000`→`2000` для `hl`,
  пустой путь — только `1001` без RNG и без `2000`; onAdded:
  tileset пустого `az` + ориентация `xq.h` по opaque-соседям;
  activate — handled без событий (GUI вне протокола).
- Точные команды и результаты на чистой `57f0254`:
  - probe extended: `cargo run --quiet --locked --offline -p
    beta-core --example redstone_probe <
    tests/fixtures/redstone_extended/input.tsv >
    /tmp/opencode/redstone-extended-rust.tsv` + `cmp …
    tests/fixtures/redstone_extended/native.tsv` → **PASS:
    байтово идентично**, 58371 байт, SHA-256 обеих сторон
    `a69a567c52c1aba06d46e65cbb39dd2b12c4b33e2404e993901ebe93e35a5e10`;
    core-регрессия тем же probe → **PASS** (`271ef0d2…faef7`);
  - `cargo test --locked --offline -p beta-core` → **PASS: 407
    тестов, 0 failed** по всем таргетам (31 таргет; включая новые
    `redstone_piston_fixture` 5 и `redstone_dispenser_fixture` 4 и
    принятый `redstone_fixture` 7);
  - `cargo clippy --locked --offline -p beta-core --all-targets --
    -D warnings` → PASS; `cargo fmt --all -- --check` → PASS;
    `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался
    (запрещён назначением; его выполняет координатор в C03).
- Что доказано: все 4 кейса поршней и оба диспенсера C01 extended
  (и весь extended-набор из 13 кейсов / 921 события целиком)
  воспроизводятся побайтово настоящим probe-выводом, включая
  пост-`blockEvent` транзиенты `36`+`uk`, лимит 12 (13 камней и
  обсидиан — без blockEvent), липкий pull, дубли schedule
  диспенсера (2 вызова — 1 запись, `qy_f` расходуется), ровно один
  draw `nextInt(1)` стрелы, пустой диспенсер без RNG и декремент
  слота 262:2→1. Тесты-сегменты сравнивают кейсы с замороженным
  native побайтово; unit-утверждения сами по себе приёмкой не
  являются.
- Ограничения: `uk.n_()` tile-тик (прогресс-анимация и entity-push
  `uk.a(FF)`) не драйвится — как в oracle C01, снапшоты являются
  пост-`blockEvent` транзиентами, поля прогресса остаются как
  выставлены (интерполяция дана чистыми хелперами); полёт снарядов
  диспенсера не моделируется (только `SpawnRecord`, значения
  motion отбрасываются); разлив при разрушении диспенсера
  (`xq.b` onRemoved) рисует из tracked-RNG runtime, тогда как
  native берёт отдельный нетрекаемый `Random` экземпляра `xq` —
  замороженными кейсами не пинится и помечено в коде; плита
  размещения `jq.a(fd,III,ls)` (steppedOn по позе игрока) не
  реализована — трейт не несёт позицию игрока; tile-проверка в
  `jq.a` для `az` опирается на rw-id и `uk` через трейт (трейт не
  различает пустой `az` от отсутствующего), ориентация диспенсера
  использует trait-normal-cube как прокси `uu.o` (точно для
  замороженного набора блоков). В `docs/tasks/status/agy.json`
  записи `REDSTONE` нет, и она не выдумывалась; отметка
  `agent_session.py start agy` не ставилась (ветка
  `agents/redstone-a02`).
- Следующий шаг: координатору принять `57f0254…`; A03 подключает
  `RedstoneRuntime` к viewer поверх этого трейта, C02 создаёт
  строгий runner `tools/parity/redstone_run.py` по тем же двумя
  фикстурам (core+extended probe теперь байт-идентичен в обеих).
## MENU-PARITY-001 residual follow-up (C02 residuals) — парное сравнение PASS по всем трём профилям (эта сессия)

- Задача: Rust-follow-up из C02-handoff (`docs/handoffs/codex.md`, секция
  MENU-PARITY-001-C02): убрать три residual-расхождения честного FAIL
  `16693ad…`, не меняя pixel policy v1. Ветка `agents/menu-parity-residuals`,
  worktree `/home/andrew/173st/menu-parity-residuals`; модель Muse Ember 1.1
  Free (opencode), без делегирования. Прочитаны полностью
  `docs/tasks/MENU-PARITY-001.md`, `docs/tasks/MENU-PARITY-001-CLOSE.md`
  (§2.1 M6–M9, §2.2 R1–R9, §3, §4), секция C02 `docs/handoffs/codex.md`,
  `AGENTS.md`, `docs/workflow.md`. Чужие worktree/refs/status не трогались;
  `tools/oracle/`, `tools/viewer_smoke.py`, fixtures и policy не изменялись.
- **SHA коммита с кодом: `ccca952e678b5190473d1aa332a9a906601677fa`**
  (`MENU-PARITY-001 follow-up: native world-list rows and right-edge quad
  clipping`) — `crates/beta-viewer/src/{menu.rs,world_select.rs,main.rs}`.
  Этот коммит (следующий после `ccca952`) добавляет усиленный unit-тест
  фона и этот handoff; его SHA выводится из HEAD.
- Файлы (только разрешённое владение): `crates/beta-viewer/src/menu.rs`,
  `crates/beta-viewer/src/world_select.rs`, `crates/beta-viewer/src/main.rs`,
  этот handoff. `crates/beta-viewer/tests/menu_parity_saves.rs` не менялся.
- **Residual 1 — список миров (все профили).** В `WorldEntry` добавлен
  `native_visible`: `discover` помечает `false` только каталоги, которые
  отбрасывает native `hi.b` (ни `level.dat`, ни `level.dat_old` не парсится),
  и оставляет их в safety-каталоге; `draw_world_list` и `main.rs`
  (chooser) рисуют/хиттестят только `native_visible`-строки, поэтому
  центрирование, scroll, фаза overlay и scrollbar совпадают с native (3
  строки вместо 4). Safety-гейт загрузки (`launch_reason`) сохранён, но
  перестал быть видимым состоянием UI: строка рисуется native white-именем
  и native summary, как `mg`. Fallback `level.dat_old` (`tq.b`) даёт
  `Native Backup` валидной строкой с summary
  `MenuFallback (11/14/23 10:16 PM, 0.32 MB)`. Thumb не рисуется, пока
  content помещается в `viewport - 4` (как `lg.a`).
- **Residual 2 — dirt у правого края GUI3.** `quad_gradient` больше не
  зажимает вершины в NDC [-1,1]: последняя неполная плитка (logical
  416..427, UV 5.5 px) и глиф `.` уходят за край, и GPU клиппит их так же,
  как native GL. Квад-градиент и UV больше не сжимаются, поэтому колонки
  x=1265/1271/1277 больше не перекрашены.
- **Residual 3 — финальная точка копирайта (GUI2/GUI3).** Тот же unclamped
  правый вершина: квад глифа `.` шириной `FONT_GLYPH_DRAW_WIDTH` (7.99)
  уходит за правый край и клипится, поэтому последняя колонка ink
  (native 1270–1271 при GUI3, 1017 при GUI2) снова рисуется.
- Unit-тесты (все в этих файлах):
  `world_list_hides_native_discarded_rows_and_draws_backup_summary_natively`
  (лишняя строка не даёт ни одной вершины кадра и не сдвигает центрирование/
  scrollbar; gated backup рисуется как launchable; для 2 строк thumb нет),
  `background_tiles_match_one_repeat_quad_at_the_partial_right_tile`
  (texel последней плитки считается из фактических UV вершин и равен
  native `floor(logical/2)` для всех колонок 1248..1279, включая
  1265/1271/1277),
  `right_edge_quads_keep_unclamped_uv_gradient_for_dirt_and_final_period`
  (правый вершина плитки и глифа `.` вне NDC, UV-размах не сжат, ink-пиксели
  1270/1271 и 1016/1017 попадают в texel 0),
  `discovery_marks_only_parseable_metadata_native_visible`
  (`world_select.rs`). Мутационная проверка: возврат `.clamp(-1.0,1.0)` в
  `quad_gradient` валит оба right-edge теста (426.66666 != 427.0), удаление
  фильтра `native_visible` в `draw_world_list` валит world-list тест
  (4164 != 3624 вершин) — тесты ловят именно эти баги.
- **Команды и результаты проверок:**
  - `cargo test --locked --offline -p beta-viewer --all-targets` → PASS:
    **438 passed, 0 failed**;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → PASS (exit 0);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `python3 tools/oracle/menu_parity_audit.py` → PASS (JAR `af1fa04b…db4c`,
    9 scaled-resolution, 256 glyph metrics);
    `python3 tools/oracle/menu_save_list_audit.py` → PASS;
  - `python3 -m unittest tests.python.test_menu_pixel_parity
    tests.python.test_viewer_smoke tests.python.test_menu_parity_audit
    tests.python.test_menu_save_list_audit` → **OK** (exit 0; строка
    `VERDICT: FAIL` в выводе — ожидаемый negative control);
  - полный `tools/check.py` не запускался по указанию.
- **Paired native capture (те же команды C02, `--save-set parity`,
  профили последовательно):**
  `env -u WAYLAND_DISPLAY TZ=UTC LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  xvfb-run -a -s '-screen 0 1400x900x24' python3
  tools/oracle/native_menu_capture.py --runtime
  artifacts/menu-parity-close/native-runtime --output
  artifacts/menu-parity-close/native-run/gui{1,3,2} --save-set parity
  --profile <854x480-gui1|1280x720-gui3|1024x768-gui2>` → все три
  `capture_complete=true`, `rejected_attempts=[]`, `bad_file_descriptor_in_log=false`,
  viewport ровно профиль, `pointer_before_main=[0,0]`, проверенные строки
  GUI1 `[183,149,153]`, GUI3 `[1647,1341,1377]`, GUI2 `[732,596,612]`
  (совпадают с принятыми C02). SHA native main/list/cancel:
  GUI1 `7095e2db…/87d0e589…/c64f0273…`, GUI3 `c54ca08b…/05cfde8b…/f933fd95…`,
  GUI2 `3cb9879b…/aac49be6…/89fd33d9…` (list-SHA побайтно равны кадрам C02,
  main отличаются только splash).
  **Хрупкость инструмента (доказана повторами, не предположением):**
  для GUI3 под `xvfb-run` 3 попытки из 4 падали одной и той же ошибкой
  `ImageMagick import failed … missing an image filename` (import.c:1304 —
  это generic-сообщение, когда `XImportImage` вернул NULL без X-ошибки;
  в `MagickCore/xwindow.c:4104` NULL возвращается молча, когда окно
  существует, но `map_state != IsViewable`). Дерево окон при этом содержит
  несколько кандидатов с "Minecraft" в строке, включая не-map-нутое окно
  `1x1+1+1 "net-minecraft-client-Minecraft"`, а `window_candidates()`
  берёт окно с максимальной площадью среди них на первом опросе; какое
  именно окно взяла упавшая попытка, инструмент не логирует (ограничение).
  4-я попытка теми же командами прошла; отдельная проверка на ручном
  `Xvfb :77` (тот же скрипт/профиль/окружение) тоже прошла с теми же
  verified rows — то есть
  это артефакт захвата, а не кадра. Дополнительно одна попытка на ручном
  `Xvfb :78` упала иначе (`expected world row 0 has no text pixels` — клик
  не открыл список); в сравнение вошли только кадры из полностью
  верифицированных манифестов.
- **Paired Rust capture (та же команда C02, staging cwd
  `artifacts/menu-parity-close/rust-cwd`, `prism_instance` →
  `native-runtime/home`, симлинк `home/minecraft -> .minecraft`
  сохранён), последовательно:**
  `env -u WAYLAND_DISPLAY TZ=UTC LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  BETA_MENU_WINDOW_SIZE=<854x480|1280x720|1024x768>
  BETA_MENU_GUI_SCALE=<1|3|2> xvfb-run -a -s '-screen 0 1400x900x24'
  python3 …/tools/viewer_smoke.py --binary …/target/debug/beta-viewer
  --output …/rust-run/gui{1,3,2}` → все три `result = "list cancel and menu
  quit passed"`, world-list `stable=true, attempts=2` (включая GUI3),
  `pointer_before_main=[0,0]`. Перед прогоном сейвы перегенерированы
  pristine `--prepare-only` в `reprepare2` (21 файл), после всех трёх
  прогонов SHA всех 21 файла не изменились.
- **Paired pixel comparison (политика v1 без изменений):**
  `python3 tools/oracle/menu_pixel_parity.py --native
  artifacts/menu-parity-close/native-run/gui1/manifest.json --native
  …/native-run/gui3/manifest.json --native …/native-run/gui2/manifest.json
  --rust …/rust-run/gui1/report.json --rust …/rust-run/gui3/report.json
  --rust …/rust-run/gui2/report.json --policy
  tests/fixtures/menu_parity/pixel_policy.json --report
  artifacts/menu-parity-close/pixel-report-rerun.json` → **exit 0, VERDICT
  PASS**, `policy_sha256=4a3f42602966f5171b2017ce2fb12acef4f5a0ef0ed8224907c26d89f6b020de`,
  `jar_sha256=af1fa04b…db4c`, отчёт SHA-256
  `754cb6ab3a09b520c73d8ea37a27fcd1219f6147abe451216ad4c491319ee61b`.
  Независимая перепроверка вне компаратора (numpy/PIL по исходным PNG с
  масками из отчёта): все 9 пар вне splash-маски **побайтно идентичны**
  (0 отличающихся пикселей), внутри маски различается только случайный
  splash.
- **Вердикт по профилям (main / world-list / cancel):**
  - **854×480/GUI1: PASS** — main exact 1.000000, world-list 1.000000,
    cancel 1.000000; MAE 0, p99 0, max 0, pixels>8 = 0, residual = 0,
    все регионы exact 1.0 и centroid shift 0.
  - **1280×720/GUI3: PASS** — то же самое по всем трём парам (включая
    бывшие 621 px в dirt-колонках x=1265/1271/1277 и отсутствующую
    колонку точки копирайта).
  - **1024×768/GUI2: PASS** — то же самое (бывшие 8 px финальной точки).
  - Маски: только splash (bbox записаны в отчёте), hover-маска не
    применялась; структурные проверки (`logical_rects`/`text_baselines`) —
    `not_evaluated_by_pixel_tool` со ссылкой на vertex dump + audit
    fixture принятых C01/A01.
- **Остаточные расхождения:** в рамках девяти пар политики v1 — нет
  (residual_pixels пуст во всех парах). Вне scope остались прежние
  ограничения §7 карточки: splash случаен и маскируется, hover/selected/
  enter/escape native-кадры в парное сравнение не входили,
  Options/Multiplayer/Mods и Create/Rename/Delete — presentation-only,
  safety-гейт Rust (`launch_reason`) по-прежнему есть, но не виден в UI.
- **Ограничения этого прогона:** только en_US, TZ=UTC и три закреплённых
  профиля; native capture tool детерминированно-хрупок (см. выше), поэтому
  упавшие попытки не считаются результатом; `window_candidates()` не
  логирует выбранный id в manifest, прямого лога упавшей попытки нет;
  structural parity пикселями не проверялась.
- Следующий шаг: координатору/C02 принять этот прогон как закрытие
  residual-различий `16693ad…` и повторить/подтвердить отчёт на своей
  стороне (статус `MENU-PARITY-001-C02` заполняет только Codex), затем
  решать амендмент scope по §2.3/§7.

## REDSTONE-001-A01 — Rust сигнальное ядро redstone (провод/факел/повторитель/рычаг/кнопка/плиты/двери), probe и байт-паритет с C01 core (эта сессия)

- Задача: `REDSTONE-001-A01` (только A01: сигнальное ядро + probe + fixture-тест;
  A02 поршень/диспенсер, A03 viewer, C02 runner и C03 не выполнялись).
  Worktree `/home/andrew/173st/redstone-a01`, ветка `agents/redstone-a01`;
  модель Muse Ember 1.1 Free (opencode), без делегирования.
  Предпосылка `REDSTONE-001-C01` (`4b1c0b5…`, core+extended fixtures)
  принята и не переоткрывалась; замороженные фикстуры не изменялись,
  чужие worktree/refs/status не трогались.
- **SHA коммита с кодом: `6d8053ac2be2803d55cbc6ef27637f99448adcb0`**
  (`REDSTONE-001-A01: Rust redstone signal core, probe and core fixture
  byte parity`). Этот handoff зафиксирован следующим коммитом; его SHA
  выводится Git и сообщён координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/REDSTONE-001.md` (A01 и трейт
  `RedstoneWorld`), `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`/`agy.md`,
  `tests/fixtures/redstone/{provenance.md,input.tsv,native.tsv}`,
  `tools/oracle/redstone_corpus.py` и `tools/oracle/src/RedstoneOracle.java`;
  байткод `fd, lm, uu, sm, db, vm, wo, xr, oi, bv, le, wf, jj` сверен
  `javap -p -c` по закреплённому JAR (SHA до/после не менялся:
  `af1fa04b…db4c`), таблицы `uu.t/f/e`, `db.a`, `wo.c`, `bv.a`, `le`
  материал получены reflection-пробой из JAR.
- Файлы: новый `crates/beta-core/src/redstone.rs` (трейт `RedstoneWorld`
  дословно по карточке + `RedstoneRuntime<W>`, типы `PlateKind`,
  `SpawnRecord`, `PistonTile`, `ItemStackCore`, `RedstoneEvent`,
  `WireNotifySet`), одна строка `pub mod redstone;` в
  `crates/beta-core/src/lib.rs`, новый
  `crates/beta-core/examples/redstone_probe.rs`, новый
  `crates/beta-core/tests/redstone_fixture.rs`, этот handoff.
  `tick_queue.rs` и его фикстуры, `tests/fixtures/redstone*`,
  oracle и runner не изменялись.
- Реализация `redstone.rs`: методы зеркалят native —
  `set_block` (`fd.b`→`lm.a`: запись id → `onRemoved` со старой метой →
  запись меты → `onAdded` → `notify_light` → `notify_neighbors`;
  событие `setblock` пишется до записи, только при изменении),
  `set_meta_notify` (`fd.d`: событие `setmeta` → raw-запись → световой
  `notify_light` при `uu.t[id]` → `notify_neighbors`),
  `set_meta_raw` (`fd.e`), `notify_neighbors` (`fd.i`, порядок
  `-x,+x,-y,+y,-z,+z`, события `notify` перед колбэками, подавление
  колбэков при `fd.o`), `schedule` через существующий
  `beta_core::tick_queue::TickQueue` (`ScheduleContext{time,
  area_loaded(radius 8), remote:false, world_block}`, событие
  `schedule` до постановки, дубликаты тоже потребляют sequence),
  `pump(force)` (лимит `min(pending,1000)` взят один раз, записи сняты
  до колбэка, гейты area/id как в `fd.a(Z)`), `activate`,
  `stepped_on`, `tick_block`, `block_event`, запросы
  `direct_power_to_world`=`fd.j`, `powering_access`=`fd.k`,
  `any_direct_power`=`fd.r`, `any_access_power`=`fd.s`.
  Runtime также ведёт симулированный `TrackedRandom` (`fd.r`):
  каждый `next(bits)` пишется событием `draw`; сид выставляется probe
  из `seed=` кейса. Все native-события собираются в упорядоченный лог
  runtime (`take_events`), а trait-`record_*` — побочные эффекты мира
  (probe их не дублирует в вывод; токен плит probe подставляет при
  форматировании `entityquery` из своего скриптованного состояния).
- Провод: полная трансляция `sm.a/h/i/f/e` и `sm.c` (access с
  west/east/north/south булевыми и slope-поправками), флаг `sm.a`
  только на время `fd.s(self)`, рекурсия с origin-исключением,
  HashSet-уведомления 7 клеток при переходе через 0. Порядок флаша —
  точная симуляция JDK17 `HashMap` для `wf` (`hash=x*8976890+y*981131+z`,
  spread `h^(h>>>16)`, таблица 16, рост ×2 при >3/4, вставка в хвост
  бакета, `clear` сохраняет таблицу) в `WireNotifySet`; юнит-тест
  сверяет флашь сегмента `button-pulse` из C01-фикстуры побайтово.
- Факел: задержка ровно 2, инверсия через очередь, burnout как поле
  runtime (список `(x,y,z,time)`, порог 8, окно строго `time−100>100`
  с чисткой только головы), fizz+5 smoke с теми же Random-расходами.
  Повторитель: задержки 2/4/6/8 из бит меты ×2, цикл кликом,
  вход `wo.f`, выход `wo.c` (`dir→side {0:3,1:4,2:2,3:5}`), updateTick
  в обе стороны, лока в 1.7.3 нет. Рычаг: тоггл бита 8, звук
  `0.3/0.6|0.5`, нотифай себя и support-клетки. Кнопка: бит 8, 20 тиков,
  повторный клик во время нажатия — no-op. Плиты: запросы `b(null)`
  (дерево) и `a(ls)` (камень) с box
  `(x+0.125, y, z+0.125, x+1−0.125, y+0.25, z+1−0.125)` в float-арифметике,
  мета 1 = нажата, повторное расписание 20. Двери: открытый бит 4,
  верх = низ+8, клик только по дереву (верх делегирует вниз), сила
  приоритетна в neighbor-change, железная дверь клик-no-op, потеря
  опоры/верха снимает половины по байткоду `le.b` (третья ветка только
  при потере опоры). Поддержка-потеря (провод/факел/рычаг/кнопка/
  повторитель/плита/дверь) — drop-путь `uu.g` с `hl` spawn-записью.
- Probe: строгий разбор frozen `input.tsv` (ASCII/LF/финальный LF,
  канонические десятичные, домен `x,z∈[-7,7] y∈[60,68]`, ≤64 place,
  ≤40 шагов, уникальные кейсы/метки, монотонное время, известные ID;
  неизвестный ID и незагруженная клетка — ошибка), печатает заголовок и
  строки `case/place/tileinv/step/act` затем `event/power/state/tiles/
  queue/identities/summary` в native-порядке, все `act`-строки шага
  до его событий; весь вывод собирается в строку — поздняя ошибка даёт
  пустой stdout, stderr и exit 2 (проверено подпроцессом: неизвестный
  ID 200 и лишний аргумент → exit 2, stdout 0 байт).
- Точные команды и результаты на чистой `6d8053a`:
  - `cargo run --quiet --locked --offline -p beta-core --example
    redstone_probe < tests/fixtures/redstone/input.tsv >
    /tmp/opencode/redstone-rust.tsv` + `cmp /tmp/opencode/redstone-rust.tsv
    tests/fixtures/redstone/native.tsv` → **PASS: байтово идентично**,
    exit 0, SHA-256 обеих сторон
    `271ef0d2138161b928a19dfea4a7c24d4aa0d414e7f3beb0b7170802192faef7`
    (input `9f14213e…4880` без изменений); секции: 9 кейсов / 47 шагов /
    56 place / 52 act / **653 события** / 47×(power,state,tiles,queue,
    identities,summary) / 1113 строк файла, несовпадений 0;
  - `cargo test --locked --offline -p beta-core` → **PASS: 382 теста,
    0 failed** по всем таргетам (lib 279, включая новые redstone unit:
    bucket-order по фикстуре, tracked RNG против `JavaRandom`,
    lever→wire через камень, задержка факела 2, строгое истечение
    burnout; `redstone_fixture` 7 тестов, включая полный replay);
  - `cargo clippy --locked --offline -p beta-core --all-targets --
    -D warnings` → PASS; `cargo fmt --all -- --check` → PASS;
    `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор в C03).
- Диагностика вне приёмки (не заявляется как паритет): probe на
  extended-сигналах по одному кейсу совпал байтово в
  `x-torch-burnout`, `x-repeater-locked`, `x-door-iron-power`,
  `x-door-wood-click`, `x-wire-slope`, `x-wire-support-lost`,
  `x-button-wall`; кейсы поршней/диспенсера честно падают с
  `unsupported in A01: A02 piston/dispenser` и пустым stdout.
- Что доказано: все 9 core-кейсов C01 (653 события) воспроизводятся
  побайтово настоящим probe-выводом, включая порядок `fd.i`/`sm.h`
  флашей, sequence-расход дублирующихся schedule, слабую силу через
  камень в `power` при нулевой мете дальнего провода, задержку
  факела ровно 2 и повторителя 2/4/6/8, пульс кнопки 20 и скриптованные
  токены плит. Юнит-тесты сами по себе не являются приёмкой —
  доказательство выше именно byte-comparison.
- Ограничения: поршень/диспенсер (`jq/h/ut/uk/xq/az`) — A02; в A01 их
  neighbor/update/blockEvent/onAdded/onRemoved возвращают явную ошибку
  `Unsupported`, activate диспенсера тоже. Нет viewer-интеграции (A03),
  рандом-тик пути вне scheduled/`tickblock`, placement рычага/кнопки/
  повторителя/поршня игроком (только raw place/setblock/setmeta из
  фикстуры), физики плит сверх скриптованного токена, сохранения
  очереди/burnout. `WireNotifySet` не treeify-ит бакеты ≥8 при
  таблице ≥64 (в core-кейсах не наступает; рост таблицы и
  bucket-order при ≤1005 клетках сохранены). В
  `docs/tasks/status/agy.json` записи `REDSTONE` нет, и она не
  выдумывалась. Отметка `agent_session.py start agy` не ставилась
  (ветка `agents/redstone-a01`).
- Следующий шаг: координатору принять `6d8053ac…`; A02 реализует
  поршень и диспенсер поверх этого трейта/runtime (`block_event`,
  `piston_tile`/`dispenser_items`, spawn-записи), затем C02 создаёт
  строгий runner `tools/parity/redstone_run.py` и C03 регистрирует
  группу `redstone`.
## DIMENSIONS-001-A01 — Rust portal/travel/transport/weather-sequence core и strict probe (эта сессия)

- Задача: `DIMENSIONS-001-A01` только; worktree `/home/andrew/173st/dimensions-a01`,
  ветка `agents/dimensions-a01`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. Родительская ревизия `7a92b3f8275ec4062e07e614dbcdd736bdcc8238`
  (на принятом `DIMENSIONS-001-C01` `f4bf591` + его handoff `2324de3`).
  C02 не выполнялся, viewer не тронут, чужие worktree/refs не трогались.
  Замороженные fixtures не изменялись (SHA-256 сверены после работы:
  `input.tsv 716a5918…d03`, `portal-native.tsv 51d51ab2…599`,
  `transport-native.tsv 2f0bf8d0…f88`, `weather-multi-native.tsv 9e666a23…ab6f` —
  совпадают с пинами C01).
- **SHA коммита с кодом: `0489245ca0dfd6140acd58ed140d186a8d0aef6e`**
  (`DIMENSIONS-001-A01: native portal/travel/transport core and strict probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/DIMENSIONS-001.md` (A01), `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки, `tests/fixtures/dimensions/provenance.json`,
  `tools/parity/dimensions_run.py`, замороженные `input.tsv` и три native-секции,
  а также oracle-исходники C01. Порядок вызовов и формулы сверены по байткоду
  `javap -p -c` закреплённого JAR (только чтение) для
  `ak, ye, yq, ur, fz, yl, pc, sn, eq, fd.h` и материалов `ln/sg/lu/aq`.
- Файлы: новый `crates/beta-core/src/dimensions.rs` (подмодули `portal`,
  `travel`, `transport`, `weather`), одна строка `pub mod dimensions;` в
  `crates/beta-core/src/lib.rs`, новый `crates/beta-core/examples/dimensions_probe.rs`,
  новый `crates/beta-core/tests/dimensions_fixture.rs`, этот handoff.
  `weather.rs`, `light.rs`, `world.rs`, `motion.rs`, `tools/`, fixtures,
  queue и viewer не изменялись (git diff по ним пуст).
- Реализация:
  - `portal`: рекордер в стиле синтетического `fd.f` (`set` с флагом `o`,
    `onRemoved`, `onAdded`, записи с мета 0); `try_activate_portal` повторяет
    скан `ak.a_` точно, включая пропуск четырёх геометрических углов
    (missing-geometric-corner активируется, как запинено в C01);
    `ignite_with_flint` повторяет `ye.a` (side-анализ цели, звук
    `fire.ignite` с pitch из `Random(seed+1000)`, урон огниву на стороне
    probe) и фолбэк `yq.c` (активация / расписание без записи в очередь
    одночанкового мира / удаление неподдержанного огня);
    `portal_neighbor_changed` повторяет `ak.b` (низ/высота/соседство);
    `portal_contact` повторяет `ak.a -> gs.S` (`z>0 -> 10`, иначе флаг).
    Невалидный центр/сторона отклоняется до любой записи.
  - `travel`: `scale_travel` — байткодное деление/умножение x/z на 8
    (`Minecraft.m` не исполняется, как в C01); `find_portal`/
    `teleport_to_portal` повторяют `ur.b` (кандидаты — низ каждого
    непрерывного портального отрезка, порядок x/z/сегментов сверху вниз,
    строгое `<`, центр-сдвиги к соседним порталам, `sn.c` с eye height
    1.8, yaw сохранён, pitch 0, motion 0); `make_portal` повторяет `ur.c`
    (фаза A из 4 ориентаций, фаза B из 2, аборт кандидата при первой
    невалидной ориентации, очистка+кламп y 70..118 без сайта, четыре
    прохода сборки с `o=true`); `travel_via_portal` повторяет `ur.a`.
  - `transport`: `boat_tick` повторяет подключённый путь `fz.w_` при
    `fd.B=false` (плотность воды по 5 срезам, подъём/гравитация, доводка
    ездоком ×0.2 и кламп ±0.4, движение `sn.b` с клиппингом по полным
    кубам, splash-частицы с дро `nextFloat/nextInt(2)/nextBoolean` из
    RNG лодки `seed+11`, трение 0.99/0.95, разворот yaw с клампом ±20);
    `boat_damage` повторяет `fz.a` (урон ×10, таймеры, выброс ездока,
    ровно 3×wood(5) + 2×stick(280) при damage>40); `minecart_tick`
    повторяет `yl.w_` для прямого рельса 66 meta 0/1 и off-rail ветки
    (проекция на ось рельса, `yl.i`-точка, трение 0.96, motionY −0.0,
    yaw-флип при ±170). Склоны/кривые и powered/detector рельсы
    отклоняются атомарно до мутации; лавовые сцены лодки тоже.
  - `weather`: только обёртка последовательности поверх существующего
    `WeatherState::tick` на одном `JavaRandom(seed)`; `weather.rs` не менялся.
  - `dimensions_probe`: читает frozen `input.tsv` со stdin (ASCII/LF,
    финальный LF, лимиты 8 MiB/100000 строк/4096 кейсов, точный header,
    канонические десятичные и float-токены, уникальные case ID,
    точные ключи/порядок params и кросс-правила сценариев), печатает
    конкатенацию portal + transport + weather в порядке
    `dimensions_run.py`. Весь вывод собирается в строку до успеха:
    поздняя ошибка даёт пустой stdout, диагностику в stderr и exit 2
    (проверено вручную: мутация seed последнего кейса `42 -> 042` —
    exit 2, stdout 0 байт, `input row 29: noncanonical decimal "042"`).
- Точные команды и результаты на чистой ревизии `0489245`:
  - `cargo test --locked --offline -p beta-core` → **PASS: 386 тестов,
    0 failed** (все бинари/примеры/fixtures, включая новые
    `dimensions_fixture` 13 тестов и 3 probe-теста);
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `cargo build --locked --offline -p beta-core --example dimensions_probe`
    + `dimensions_probe < tests/fixtures/dimensions/input.tsv` →
    **byte-comparison PASS по каждой секции отдельно**:
    portal 13846 байт (`51d51ab2…599`), transport 42468 байт
    (`2f0bf8d0…f88`), weather-multi 1883 байта (`9e666a23…ab6f`);
    суммарный выход 58197 байт / 121 строка, SHA-256
    `054a82991b3e454a9e05aec9dcec98f4afc0db243afe26fc5cacb43d6ce25caf`,
    stderr пуст, exit 0. Первый mismatch отсутствует.
  - полный `python3 tools/check.py` и `tools/parity/run.py dimensions
    --strict` намеренно не запускались: запрещены назначением A01,
    их выполняет координатор в C02.
- Что доказано: все 28 кейсов C01 (15 portal/travel + 9 transport +
  4 weather-multi) воспроизводятся побайтово из frozen-входа —
  порядок событий активации/разрушения/контакта, создание портала
  `ur.c` (80 set-вызовов), телепорты в обе стороны с raw bits,
  5 тиков лодки в трёх водных сценах с ездоком/без (включая splash-
  частицы), урон/дропы лодки, 3 тика вагонетки на прямом рельсе,
  mount типа 0 и 3-тиковая погода на одном RNG. Unit-тесты сами по
  себе приёмкой не являются — доказательство выше именно
  byte-comparison probe-вывода с каждой native-секцией.
- Ограничения: только зафиксированные сцены C01 — один чанк на мир,
  ≤5 тиков; склоны/кривые/powered/detector рельсы, типы вагонеток
  1/2, посадка с физикой сверх записанных mount-вызовов, лавовые
  сцены лодки и `sn.U` splash-частицы при входе в воду вне scope и
  отклоняются явно. Предикат нормального куба для `yq.c`-фолбэка
  ограничен непрозрачными полными кубами сцен; коллизии транспорта —
  только полные кубы (жидкости/рельсы/огонь/портал не коллидируют).
  Направление `travel-create` ограничено записанным 0 -> -1;
  destination-поле для него строится прямоугольником, покрывающим
  все координаты, достижимые поиском `ur.c`, что эквивалентно
  полностью заполненному чанку C01 с modulo-16 адресацией.
  Масштаб 8:1 — байткодный (`Minecraft.m` не исполнялся, как в C01).
  Нет генерации Незера, сохранений перехода, рендера и подключения
  к viewer. В `docs/tasks/status/agy.json` записи `DIMENSIONS-001`
  нет, и она не выдумывалась; отметка `agent_session.py start agy`
  не ставилась (ветка `agents/dimensions-a01`).
- Следующий шаг: координатору принять `0489245ca0dfd6140acd58ed140d186a8d0aef6e`
  (и этот handoff-коммит) и выполнить C02:
  `python3 tools/parity/run.py dimensions --strict`, затем общую
  приёмку по карточке DIMENSIONS-001.
## TICKS-001-A03 — viewer tick runtime: очередь, falling-сущности, random pass (эта сессия)

- Задача: `TICKS-001-A03` только (C03 не выполнялась); worktree
  `/home/andrew/173st/ticks-a03`, ветка `agents/ticks-a03`; модель Muse
  Ember 1.1 Free (opencode), без делегирования. Предпосылки приняты:
  TICKS-001-C01, A01 (`tick_queue.rs`, `random_tick.rs`,
  `random_block_runtime.rs`), C02/A02 (`fire_block.rs`, `mushroom_tick.rs`);
  их контракты и фикстуры не менялись. Замороженные `fluids.rs`, `water.rs`,
  `falling_entity_tick.rs`, `sand_fall.rs`, `fire_tick.rs`, fluid/water
  runtime viewer и принятые tick-фикстуры не тронуты (`git diff` по ним
  пуст). Чужие worktree/refs/status не трогались; `beta-core` не менялся.
- **SHA коммита с кодом: `2e070ddd721e69b46a9e850b1b2110fa3efb4492`**
  (`TICKS-001-A03: unified scheduled/random tick runtime in viewer loop`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью раздел A03 в `docs/tasks/TICKS-001.md`, `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки, принятые `tick_queue.rs`,
  `random_tick.rs`, `random_block_runtime.rs`, `sand_fall.rs`,
  `falling_entity_tick.rs` и существующие viewer runtime
  (`grass_runtime`, `sand_scheduler_runtime`, `falling_runtime`,
  `fluid_runtime`, `main.rs` tick-пути).
- Файлы: новый `crates/beta-viewer/src/tick_runtime.rs`, новый
  `crates/beta-viewer/tests/ticks_runtime.rs`; правки
  `crates/beta-viewer/src/main.rs`, `grass_runtime.rs`,
  `sand_scheduler_runtime.rs`, `falling_runtime.rs`; этот handoff.
  `lib.rs` не менялся: `tick_runtime` подключён как `mod` в `main.rs`
  (как `grass_runtime`), тест включает его и `grass_runtime` через
  `#[path]`; `falling_runtime` взят из lib `beta_viewer`.
- Что сделано:
  - `TickRuntime` держит `world_time`, общую принятую `TickQueue` и
    `GrassRuntime` (общий `RandomTickState`: `g`/`Q`/`fd.r`) и bounded
    `FallingEntities`. Порядок одного тика = `fd.l()`: pump очереди
    (ядро: не более 1000, удаление записи до callback), flush buffered
    расписаний, falling-сущности, flush, random pass, flush, затем
    `world_time+1`. Тик исполняется на клоне и коммитится только при
    успехе: ошибка мира оставляет время/очередь/random/falling прежними.
  - Pump: запись с `id==0`, незагруженной областью ±8 или чужим текущим
    блоком удаляется без callback (native). Песок/гравий (12/13) идут
    через принятый `sand_fall::scheduled_tick`: `SpawnFallingEntity`
    создаёт сущность (отказы сверх 64 считаются в отчёте, pump не
    останавливается), `InstantFall` переносит блок и ставит в очередь
    блок сверху, `Unchanged` — ничего. Прочие ID диспатчатся через
    принятый `random_block_runtime::tick_selected` (огонь 51 — с
    перепланированием на 40 через buffered schedule; грибы 39/40, трава,
    саженец, листва, пшеница, грядка, кактус, тростник — там же);
    fluid ID в pump только считаются (`pump_fluid_skipped`), переходы
    остаются в нетронутом FLUIDS runtime/его очереди.
  - Falling: `falling_runtime` дополнен `MAX_FALLING_ENTITIES = 64`,
    `FallingEntities::spawn` (валидация + `TooManyEntities`) и
    `tick_all` (plan через неизменённый `plan_tick`; все планы считаются
    до коммита коллекции, мёртвые удаляются только при успехе).
    `plan_tick` и его фикстура не менялись. Действия применяются к миру:
    `RemoveSource`, `PlaceBlock` (+расписание блока сверху), `DropItem`
    записывается в отчёт для drop-пути viewer.
  - Random pass запускается только если каждый чанк явного активного
    списка загружен; иначе проход пропускается целиком без продвижения
    `g`/`r` (счётчик пропусков в runtime; в main — warn-лог один раз на
    серию пропусков). Main подаёт список `active_chunk_candidates`
    (игрок ±9 чанков) в детерминированном порядке вызывающего; порядок
    JVM `HashSet` не заявлен. Частичный проход запрещён кодом проверки.
  - `GrassRuntime` больше не владеет собственным `RandomChunkTicks`:
    он обёртка над общим `RandomTickState` (LCG seeded `seed as i32`,
    `java.util.Random` seeded `seed`), выборки и cave/weather ветки
    выполняет принятый `tick_chunk`. Самодельный `tick_grass` (только
    одна публикация за тик) удалён; вместо него весь проход исполняется
    dispatch-реестром, правки публикуются пакетно один раз за тик.
  - `sand_scheduler_runtime` стал тонким адаптером над `TickQueue`
    (хранение/порядок/дедупликация — ядро, sequence расходуется на
    каждый вызов) с сохранением транзакционного `ready`/`commit`
    контракта; тест `sand_schedule_world` зелён без изменений. Потолок
    теперь ядерный `MAX_PENDING = 1005`; overflow-ошибка due сохранена
    на sand-поверхности адаптера.
  - Main: `ViewerTickWorld` поверх клона disposable `BlockScene`
    реализует `GrassWorld`/`RandomBlockWorld`/`RandomTickWorld`/
    `TickWorld` (чтение вне высоты = воздух при загруженном чанке, как
    native `fd.a`, записи вне высоты отклоняются; высота колонки,
    normal-cube по mappings, colliders из pre-tick `Scene::colliders_in`
    маленьким запросом вокруг сущности). `tick_world` публикует правки
    пакетно (leaf-marks, relight изменённых id, sync сцены, один
    rebuild), спавнит дропы распавшейся листвы/пшеницы и falling-дропов;
    после игроковой правки `schedule_sand_after_edit` ставит в очередь
    изменённый песок/гравий и блок над изменённой клеткой (delay 3).
    Порядок в кадре задокументирован в коде: нетронутый fluid-цикл,
    затем (будущий redstone-слот), затем `tick_world` в controller-цикле.
    Старые `crop_runtime`/`leaf_runtime` остались со своими unit-тестами
    (`#[allow(dead_code)]` на объявлениях модулей в main).
- Точные команды и результаты:
  - `cargo test --locked --offline -p beta-viewer --test ticks_runtime --test sand_scheduler_runtime`
    → **PASS: 14 + 4 теста, 0 failed** (`ticks_runtime` включает 3 unit-теста
    `grass_runtime` через `#[path]`);
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    132 lib, 244 bin passed (3 ignored), все integration/example цели,
    0 failed;
  - `cargo test --locked --offline -p beta-core` → **PASS**: 274 lib +
    все integration/doc цели, 0 failed;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (первый прогон поймал `derivable_impls` у `RandomReport`,
    исправлено derive+`#[default]`, повторный exit 0);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор в C03).
- Фокусные тесты (не являются приёмкой; native-паритет остаётся за
  C01/C02-фикстурами core): pump раньше random (schedule-событие огня до
  первого dispatch в общем логе мира); due-then-sequence и time-gate;
  лимит pump 1000 + остаток; отказ schedule в незагруженной области с
  расходом sequence и удаление pump-записи после выгрузки чанка без
  callback; пропуск random целиком без продвижения RNG при живом pump;
  bound 64 + 6 counted refusals на 70 песках; instant-fall при
  незагруженном радиусе 32 с перепланированием блока сверху (due+3);
  landing сущности (блок на месте, источник пуст, сущность удалена);
  fire/mushroom через реестр (`Handled`, fire перепланирует себя на 40);
  атомарность runtime при injected ошибке dispatch; unit-тесты
  `FallingEntities` (bound 64, atomic tick_all) и `GrassRuntime`
  (80 selections, unloaded = ошибка без продвижения).
- Ограничения: нет persistence (очередь/RNG в сохранение не пишутся,
  снимок для SAVE-001 не подключён); нет полного `fd.n()` в реальной
  сцене viewer (сцена максимум 5×5 чанков против активного набора ±9,
  поэтому random pass в обычной игре целиком пропускается по требованию
  карточки — проход доказан синтетическими тестами с полностью
  загруженным набором); нет визуального паритета (falling-сущности не
  рендерятся, звук/частицы приземления не воспроизводятся); погода,
  молния, cave-звук, генерация деревьев и priming TNT в адаптере —
  явные bounded-счётчики/`false`, а не мировая симуляция; colliders
  берутся из pre-tick снимка сцены; hook расписания после правок
  покрывает primary edit + `additional_changed`, не все вторичные
  fluid-seed пути. Записи `TICKS-001` в `docs/tasks/status/agy.json` и
  в `queue.json` этого worktree нет, она не выдумывалась. Отметка
  `agent_session.py start agy` не ставилась: ветка `agents/ticks-a03`
  не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять `2e070ddd…` и выполнить C03
  (регистрация strict-группы `ticks`, `python3 tools/check.py`,
  регрессии `ticks-queue/ticks-random/ticks-fire/ticks-mushroom`,
  `water-tick/water-schedule/fluids-tick`, `sand_scheduler_runtime`);
  redstone-шаг позже встанет между fluid-циклом и `tick_world`.

## TICKS-001-A02 (+C02) — огонь и грибы: native oracle, корпуса и Rust-паритет (эта сессия)

- Задачи: `TICKS-001-C02` и `TICKS-001-A02`; worktree `/home/andrew/173st/ticks-a02`,
  ветка `agents/ticks-a02`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. C02 ещё не выполнялся, поэтому в этой worktree выполнены обе
  части по порядку: сначала native oracle, затем Rust. Предпосылки C01/A01
  приняты; замороженные модули `fluids.rs`, `water.rs`, `falling_entity_tick.rs`,
  `sand_fall.rs`, `fire_tick.rs` и фикстуры `ticks_queue`/`ticks_random` не
  изменялись (git diff по ним пуст). Чужие worktree/refs/status не трогались.
- **SHA коммита с кодом: `67534f110e88e04e7d70ec94772967d9095e7d59`**
  (`TICKS-001-C02/A02: native fire/mushroom oracles, corpora and Rust parity`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/TICKS-001.md` (C02/A02), `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки; байткод `yq.a/b`, `tl.a/g`, `fd.*`,
  `lm.a`, `qy` перепроверен `javap -p -c` по закреплённому JAR (read-only),
  таблицы `yq.a[]/b[]` и `uu.o[]` получены reflection-пробой из JAR.
- Файлы C02: `tools/oracle/src/TicksFireOracle.java`,
  `tools/oracle/src/TicksMushroomOracle.java`,
  `tools/oracle/ticks_fire_corpus.py`, `tools/oracle/ticks_mushroom_corpus.py`,
  `tests/fixtures/ticks_fire/{input.tsv,native.tsv,audit.json}`,
  `tests/fixtures/ticks_mushroom/{input.tsv,native.tsv,audit.json}`,
  `tests/python/test_ticks_fire_corpus.py`,
  `tests/python/test_ticks_mushroom_corpus.py`,
  `tools/parity/ticks_fire_{run,review}.py`,
  `tools/parity/ticks_mushroom_{run,review}.py`, аддитивные группы
  `ticks-fire`/`ticks-mushroom` в `tools/parity/run.py`.
  Файлы A02: `crates/beta-core/src/fire_block.rs`,
  `crates/beta-core/src/mushroom_tick.rs`, по одной строке `pub mod` в `lib.rs`,
  `crates/beta-core/examples/ticks_fire_probe.rs`,
  `crates/beta-core/examples/ticks_mushroom_probe.rs`,
  `crates/beta-core/tests/ticks_fire_fixture.rs`,
  `crates/beta-core/tests/ticks_mushroom_fixture.rs`, dispatch 39/40/51 в
  `random_block_runtime.rs` (адаптеры к принятым трейтам + новые world-методы).
- Oracle: настоящие `yq.a`/`yq.b` и `tl.a` (39/40) вызываются на
  `Unsafe.allocateInstance`-подклассе `fd`; конструктор `fd` не исполняется.
  Перехватываются allowlist-вызовы `fd.a/e/d/h/C/t/m/f/b/c`, звук/частицы и все
  RNG-дро; правки применяются к byte-array `lm` с нативными lm-правилами
  принятия (тот же id/[meta] → false), расписание делегируется настоящему
  `fd.c`/`qy`. JAR SHA и SHA классов `fd,uu,yq,lm` / `fd,uu,tl,lm` проверяются
  до вызовов, CodeSource — из JAR; два независимых JVM-прогона байт-идентичны.
  Синтетический `t()` = raining && явное множество exposed-клеток сцены
  (погодный/высотный пайплайн `fd.t` вне bounded-сцены).
- Корпусы: fire **16 кейсов** (13 карточки + 3 animate `yq.b`), 3041 query,
  127 draw, 18 edit (9 meta, 5 `f`, 4 `b`), 12 schedule, 1 sound, 7 particles;
  mushroom **7 кейсов**, 19 query, 35 draw, 2 edit. SHA-256: fire `input.tsv`
  `80b763cc…5d2b`, `native.tsv` `f2905b80…2bad`, `audit.json` `616e58e6…fc1d9`;
  mushroom `input.tsv` `f024667f…86d0`, `native.tsv` `dbba7825…5842`,
  `audit.json` `aaeebb72…d7f4`; источники `TicksFireOracle.java` `379c33bf…776`,
  `TicksMushroomOracle.java` `324b90a2…7d13`.
- Rust: `fire_block::tick` повторяет `yq.a` точно (порядок соседей
  `+x,-x,-y,+y,-z,+z`, rain-ветка centre/west/east/north/south без низа,
  burnout-условие `!normal_below || meta>3`, шесть spread-попыток
  300/300/250/250/300/300, тройной цикл x/z/y[-1..y+4] с native-квirk'ом
  западного rain-запроса по центральному z); `animate` повторяет `yq.b`.
  `mushroom_tick::tick` повторяет `tl.a` включая мёртвые перевычисления x/z.
  Оба модуля возвращают упорядоченные события (`FireEvent`/`MushroomEvent`);
  unsupported query чанка — ошибка трейта, не воздух (высота вне 0..127
  читается как 0 по native `fd.a/e`). Dispatch 39/40/51 маршрутизируется в
  новые модули; прежний тест «unsupported без дро» заменён handled-тестами.
- Точные команды и результаты на чистой `67534f1`:
  - `cargo test --locked --offline -p beta-core` → **PASS: 370 тестов, 0 failed**
    (включая новые `ticks_fire_fixture` 7 и `ticks_mushroom_fixture` 5);
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `python3 tools/oracle/ticks_fire_corpus.py --live --write` (один раз) → PASS,
    повторно `--live` → PASS; `python3 tools/oracle/ticks_mushroom_corpus.py
    --live --write` → PASS, повторно `--live` → PASS;
  - `python3 -m unittest tests.python.test_ticks_fire_corpus
    tests.python.test_ticks_mushroom_corpus` → **22 PASS** (пины/формы,
    неверный JAR/class hash, пропущенные/лишние/переставленные строки,
    одиночные мутации, drift входа/источника, `not_implemented` без зонда);
  - `python3 tools/parity/run.py ticks-fire --strict` → **pass**, mismatch 0,
    16 кейсов, отчёт `artifacts/parity/ticks-fire/run-i8r8zz_p/report.json`;
    `ticks-mushroom --strict` → **pass**, mismatch 0, 7 кейсов, отчёт
    `artifacts/parity/ticks-mushroom/run-t1crwdkc/report.json`
    (`rust_dirty=false` в обоих);
  - `python3 tools/parity/ticks_fire_review.py <report>` → PASS;
    `ticks_mushroom_review.py <report>` → PASS;
  - байт-сравнение вручную: probe-вывод == native record-строки побайтово —
    fire **3254 строки**, SHA обеих сторон
    `de98a9438559abe3b6c3f053bf3a10b72f06d1ffd1ebb35afa28d2a5ba08c9f4`;
    mushroom **77 строк**, SHA обеих сторон
    `56298fcb4708f4fda5a5c5cb17088087fdd91a490293b42a22ca8ec6f3e21b41`;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор).
- Что доказано: настоящие `yq.a/b` и `tl.a` закреплённого клиента на
  синтетических чанках воспроизводятся Rust побайтово по всем записанным
  запросам/draws/правкам/очереди/финальному состоянию, включая idle meta0/15,
  burnout низа, netherrack без rain-запроса, rain exposed/sheltered,
  directional и triple-loop spread (edit `b` в воздух и на дерево/листву),
  loaded-edge отказ расписания с расходом sequence, y=0 границы,
  animate-звук/частицы и обе грибные раскладки с мёртвыми дро.
- Ограничения: bounded synthetic `fd` — neighbor/light-каскады настоящих правок
  и высота/биом `fd.t` вне allowlist не моделируются; TNT (id 46) в сценах нет
  (ветка priming покрыта только trait + unit-тестом). Для грибов честный
  `fd.f=false` после обеих проверок недостижим по байткоду (проверки
  гарантируют воздух и границы), поэтому сценарии неудачной установки —
  занятая клетка (`q air … 0`); возврат false трейта покрыт unit-тестом.
  Подключение огня/грибов к viewer-циклу — A03, здесь не делалось.
  JDK локально 17, компиляция `--release 8`. Записи `TICKS-001` в
  `docs/tasks/status/agy.json` нет, и она не выдумывалась; отметка
  `agent_session.py start agy` не ставилась (ветка `agents/ticks-a02`).
- Следующий шаг: координатору принять `67534f1…`, выполнить C03-приёмку
  (`python3 tools/parity/run.py ticks-fire --strict`,
  `ticks-mushroom --strict`, `python3 tools/check.py`, регрессии замороженных
  групп), затем A03 подключает очередь/random к viewer.

## MENU-PARITY-001-A01 (R1–R9) — native-паритет меню и списка миров (эта сессия)

- Задача: `MENU-PARITY-001-A01` follow-up, пункты R1–R9 из
  `docs/tasks/MENU-PARITY-001-CLOSE.md` §2.2; ветка `agents/menu-parity-rust`,
  worktree `/home/andrew/173st/menu-parity-rust`; модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Предпосылка `MENU-PARITY-001-C01` (M1–M5)
  принята. `tools/oracle` и `tests/fixtures` не изменялись; чужие worktree,
  refs и status-JSON не трогались.
- **SHA коммита с кодом и тестами: `5fc535abb066b447169e205415e7ece3e5c5074b`**
  (`MENU-PARITY-001-A01: native menu/list parity R1-R9`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/MENU-PARITY-001.md`,
  `docs/tasks/MENU-PARITY-001-CLOSE.md` (§2.2 R1–R9 и §3 pixel policy),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/codex.md`; байткод
  `Minecraft, fu, rq, mg, lg, ke, hi, tq, qq, vb, nw, ub, sj` перепроверен
  `javap -p -c` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  Формат даты и `Float.toString` проверены запуском закреплённой Java 8
  (`PrismLauncher/java/jre-legacy`, только чтение) с `en_US`/`TZ=UTC`.
- Файлы: `crates/beta-viewer/src/menu.rs`, `main.rs`, `world_select.rs` и их
  unit-тесты; `tools/viewer_smoke.py`; этот handoff. Cargo/lockfile, fixtures,
  oracle, loader и чужие файлы не менялись.
- **R1 done.** Все экранные координаты считаются от Java int-полей:
  `center = width/2 as f32`, `height/4`, логотип `width/2-137`, splash-anchor
  `width/2+90`, кнопки `width/2±…`, заголовок списка `width/2`, строки,
  outline и футер. `Layout::point` теперь воспроизводит `da.f` целочисленно:
  `x = mouseX*width/displayWidth`, `y = height - (displayHeight-mouseY-1)*height/displayHeight - 1`,
  а не `physical/scale`. Дополнительно `with_gui_scale` повторяет `qq`:
  настройка — верхняя граница (auto=1000), scale растёт только пока следующий
  логический размер ≥ 320×240, поэтому 854×480/Large даёт 2, как в
  закреплённом `native.tsv`.
- **R2 done.** Overlay списка рисуется до строк: quad `x=0..width`,
  `y=32..height-64`, tint `0x202020`, UV `x/32,(y+(int)scroll)/32` с эмуляцией
  GL_REPEAT: атлас хранит одну 16×16 dirt-плитку, поэтому 32-px плитки
  разбиваются на границе wrap. Проверено пиксельно на живом кадре: область
  списка темнее фона (15,11,7 против 30,21,15 при GUI 1).
- **R3 done.** `max_scroll = content-(viewport-4)`; отрицательный максимум
  делится на 2 с Java-усечением; clamp сначала `>=0`, затем `<=max` (итог
  может быть отрицательным). Scroll хранится как `f32` в `Chooser` и
  используется и для рисования, и для hit-test: `row_top = 32+4-(int)scroll`,
  hitbox `x∈[width/2-110, width/2+110]` включительно,
  `y5 = mouse_y-32+(int)scroll-4`, `row = y5/36` при `y5>=0 && row<count`.
  Для 3 строк pinned значения совпадают с handoff C01: row_top 172 (854×480)
  и 52 (427×240).
- **R4 done.** Текст строки слева `width/2-106`: имя белое `y+1` (fallback
  `World N`), summary серым `y+12` = `folder (date, X MB)`, conversion-строка
  серым `y+22` = `Must be converted! ` при `version != 19132`. В `WorldEntry`
  и `discover` добавлены `size_on_disk` и `version`; MB считается Java-формулой
  `(size/1024*100/1024)/100.0f` с Java-подобным `Float.toString`, дата —
  en_US-формат закреплённой Java 8 в UTC. Пустой `LevelName` заменяется именем
  папки, как в `hi.b`.
- **R4b done.** `discover` читает `level.dat`, при ошибке (missing,
  unreadable, changed, malformed) читает `level.dat_old` и пинит именно
  использованный файл (`level.dat_old`); `snapshot` принимает такой pin.
  Такой мир остаётся видимым с native-текстом, но получает launch reason:
  preview loader требует `level.dat`, и запуск без него не поддерживается.
- **R5 done.** Create всегда enabled; Rename/Delete enabled при валидном выборе;
  их действия не изображаются (WORLD-ACTIONS-001). Play остаётся с Rust
  safety-проверкой launchable.
- **R6 done (native-строго).** Main menu: только мышь; `fu.a(char,int)`
  переопределён как no-op, поэтому Enter/стрелки/Escape ничего не делают.
  World list: Escape возвращает в main (как `da` → `Minecraft.a(null)`),
  Enter/стрелки ничего не делают, выбор и double-click только мышью.
  `tools/viewer_smoke.py` переписан на XTest-мышь; клавиши больше не
  используются.
- **R7 done.** Заголовок окна статичен `Minecraft Minecraft Beta 1.7.3`
  (`Display.setTitle` в `Minecraft`); смена заголовков страниц удалена.
  Readiness в smoke теперь по изменившемуся кадру (32×32 grayscale-подпись),
  а не по title.
- **R8 done, кроме drag.** Track (`0x000000`), thumb (`0x808080`) с highlight
  (`0xC0C0C0`), верхний/нижний 4-px чёрные alpha-градиенты и wheel-scroll,
  общий с native scroll-state. Перетаскивание thumb (`lg.r`) не реализовано.
  Wheel — документированное отклонение: native `rq` не обрабатывает колесо
  (Minecraft маршрутизирует его только в hotbar).
- **R9 done.** Splash выбирается `java.util.Random`-совместимым 48-bit LCG
  (`nextInt` с power-of-two и rejection ветками) от time-based seed, а не
  `epoch_millis % len`; последовательности `nextInt` совпадают с Java 8.
- Точные команды и результаты (все exit 0):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    117 library + 228 binary (3 ignored) + все integration/example targets;
    28 focused `menu::tests`, 16 `world_select::tests`.
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - `python3 -m unittest tests.python.test_viewer_smoke -v` → 2 PASS.
  - `MENU_PARITY_SAVES=artifacts/menu-parity-rust-check/runtime/home/.minecraft/saves
    cargo test --locked --offline -p beta-viewer --test menu_parity_saves`
    → **2 PASS** на реальных parity-сохранениях (level.dat_old fallback,
    порядок каталогов, region-пины); runtime подготовлен только чтением
    `native_menu_capture.py --prepare-only`.
  - `python3 tools/oracle/menu_parity_audit.py` → PASS; `python3
    tools/oracle/menu_save_list_audit.py --save-set parity` → PASS (oracle
    только запускался, не изменялся).
  - Xvfb smoke на одноразовом конфиге `/tmp/opencode/menu-parity-smoke`
    (client JAR только читается, пустой или синтетический saves, без запуска мира):
    `env -u WAYLAND_DISPLAY BETA_MENU_WINDOW_SIZE=854x480 BETA_MENU_GUI_SCALE=1
    xvfb-run -a -s '-screen 0 1400x900x24' python3 tools/viewer_smoke.py
    --binary target/debug/beta-viewer --output <out>` → **PASS**
    (main menu → list → cancel → quit, main-menu readiness 3 capture);
    тот же прогон для `1280x720`/GUI 3 → **PASS** (clicks
    641,355 / 878,667 / 794,607; main-menu readiness 2);
    профиль с 13 мирами → scrollbar виден: track (0,0,0), thumb (128,128,128)
    с highlight (192,192,192), fade темнее фона.
  - `python3 tools/check.py` **не запускался** (запрещён задачей; его выполняет
    координатор при приёмке).
- Ограничения: paired native/Rust pixel-сравнение не выполнялось; pixel
  parity требует C02 pixel policy и native-кадров. Splash остаётся случайным и
  анимированным (маскируется политикой). Дата форматируется в UTC, как
  закреплённый capture; на хосте с другим TZ native показал бы локальное время.
  Задача R4 говорит «MEDIUM date», но закреплённый байткод использует
  `new SimpleDateFormat()`, что на Java 8/en_US даёт SHORT
  `M/d/yy h:mm a` — реализовано фактическое поведение. Заголовок окна по
  байткоду `Minecraft Minecraft Beta 1.7.3`, хотя в тексте задачи сокращён до
  `Minecraft Beta 1.7.3`. В замороженном `audit.json` inner outline указан
  белым (`16777215`), но `lg` после серого `0x808080` вызывает `nw.b(0)`,
  т.е. рисует чёрный внутренний контур — реализовано по байткоду; fixture не
  менялся. Wheel-scroll и отсутствие scrollbar-drag перечислены выше.
  Rename/Delete/Create и Options/Multiplayer/Mods остаются presentation-only
  до WORLD-ACTIONS-001/MENU-ACTIONS-001. Недоступные сохранения сохраняют
  Rust safety-текст причины вместо native summary (M5).
- Следующий шаг: координатору принять `5fc535a…`; C02 (M6–M8) выполняет
  pixel-policy, paired native/Rust отчёт и закрывает расхождения по
  зафиксированным кадрам.
## SURVIVAL-001-A03 — death/respawn core, strict probe и byte-parity с C02 (эта сессия)

- Задача: `SURVIVAL-001-A03`; worktree `/home/andrew/173st/survival-a03`, ветка
  `agents/survival-a03`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. Родительская ревизия `6782305` (приняты SURVIVAL-001-C01,
  A01 furnace, A02 items durability и C02 death/respawn oracle на 30 кейсов /
  579 строк); их контракты и fixtures не переоткрывались, viewer не менялся.
  Чужие worktree, refs и статусы не трогались.
- **SHA коммита с кодом: `1c40c1c4ff658420531b4cc3e8a71b24306973eb`**
  (`SURVIVAL-001-A03: native death/respawn state machine and strict probe`).
  Этот handoff записан следующим коммитом; его точный SHA выводится Git и
  сообщён координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/SURVIVAL-001.md` (разделы A03 и C02),
  `AGENTS.md`, `docs/workflow.md`, обе handoff-цепочки,
  `tools/parity/death_respawn_run.py`,
  `tests/fixtures/death_respawn/provenance.md`, а также замороженные
  `input.tsv`/`native.tsv`, `tools/oracle/src/DeathRespawnOracle.java` и
  корпус `death_respawn_corpus.py`. Порядок вызовов сверен по bytecode
  `javap -p -c` закреплённого JAR (read-only) для `ls`, `gs`, `sn`, `ix`,
  `dw`, `dc`, `ch`, `ve`, `jl` и `net.minecraft.client.Minecraft`.
- Файлы: новый `crates/beta-core/src/death.rs`, аддитивная строка
  `pub mod death;` в `crates/beta-core/src/lib.rs`, новый
  `crates/beta-core/examples/death_probe.rs`, новый
  `crates/beta-core/tests/death_fixture.rs`, этот handoff. Замороженные
  `tests/fixtures/death_respawn/*` не изменялись: `input.tsv`
  `b3fdfe3c…fd50`, `native.tsv` `8d2b774e…c996`.
- Реализация `death.rs`:
  - урон строго в нативном порядке `gs.a(sn,int)` (пропуск при
    `health <= 0` или `amount == 0`, stat `jl.x`=2021) -> `ls.a(sn,int)`
    (cooldown `by > E/2`: отклонение при `amount <= au`, иначе только
    разница `amount-au` без сброса `Z/by/aa/ab`; свежий удар ставит
    `Z=Y`, `by=E`, `aa=ab=10`) -> `gs.b(int)` -> `ls.b(int)`;
  - броня: очки `ix.f()` через принятый `armor_equipment::properties`
    (projection/max по 20 нативным ID), `weighted = amount*(25-points)+bO`,
    Java-семантика деления/остатка (включая отрицательный amount),
    износ `ix.e(int)` через принятый `items::ItemStack::apply_damage`
    со stat `jl.F[id]=16973824+id` при поломке и опустошением слота;
    частицы типа 2 и звук `random.hurt` (volume 1.0, pitch из двух
    `nextFloat`) только на свежем ударе;
  - смерть `ls.b(sn)`/`gs.b(sn)`: credit атакующему (`jl.A`=2024 только
    игроку), `ah=true`, частицы типа 3, размеры 0.2x0.2, дропы главного
    инвентаря 0..35 затем брони 0..3 через `world.b(hl)` (spawn + stat
    `jl.v`=2011 на стек, IDs/count/damage сохранены), курсор не дропается,
    `bf=0.1`, stat `jl.y`=2022. Прямой `drop`-сценарий вызывает тот же путь;
  - таймеры `ls.U()`: `ae/aa/by` уменьшаются только если положительны,
    при `health <= 0` растёт `ad`, при `ad > 20` на каждом тике -
    `aa()` (пустой для игрока) + `K()` + 20 частиц `explode`;
    `gs.K()` ставит `be=true` и дропает только курсор последовательно
    через контейнеры `d`, затем `e` (spawn и stat drop). Случайный расход
    воспроизведён точно: `nextInt(1000)` на каждый тик, звук - 2 float,
    thrown-дроп - 2 float, placed-дроп - 4 float, частицы - полярный
    `nextGaussian` (спареное значение кэшируется в состоянии игрока);
  - `Random.nextGaussian` использует `StrictMath.log`, поэтому в Rust
    реализован fdlibm `e_log.c` с константами из битовых паттернов:
    `f64::ln` glibc расходится с Java на 1 ulp для части `s` и ломал бы
    биты частиц. `sqrt` - IEEE-точный, деление/умножение полярного метода
    идут в Java-порядке. Сид игрока - `0xC02` как у oracle;
  - respawn `Minecraft.a(boolean,int)`: `bed_query` только при
    `!keep_bed`, четыре `chunk_load` вокруг кровати, `gs.a(fd,br)`
    (`ve.f` при валидном блоке кровати; иначе `tile.bed.notValid`),
    fallback на spawn `(0,64,0)`, provider, `d/v`, удаление старого,
    создание нового (шаблон скаляров из oracle-конструкции), `t_()`
    (`Y=20`, `ad=0`), при кровати `bed_set`+`pos_set` (X/Z `+0.5`, Y `+0.1`,
    итоговая позиция Y с прибавлением eye height 1.62), controller/world
    add, `player_v`, загрузочный цикл (`Respawning`/`Building terrain`/
    провайдер/spawn/`Simulating world for a bit`/`p`), закрытие экрана
    `ch` через `Minecraft.a(null)`. Кнопка `ch.a(ke f=1)` идёт через
    `dc.p_()` (`keep_bed=false`, dimension 0) и только потом второй
    `Minecraft.a(null)`;
  - экран `Minecraft.a(da)`: `screen_before`, `stats c`, при null-аргументе
    `ch` только если текущий `Y <= 0` (кнопки `1:Respawn:true|2:Title menu:false`),
    иначе фокус; явный `SpyScreen` даёт `screen_init 854x480`;
  - вход только через валидирующие конструкторы: домены полей как у
    замороженного парсера (health -100..100, таймеры 0..1000, deathTime
    0..10000, amount -100..100, ticks 0..200, dimension -1..1, координаты
    кровати в пределах корпуса), стеки - принятый
    `items::ItemStack::from_native_fields`. Любая ошибка - до мутации;
    частично построенного состояния нет.
- Probe читает ровно frozen input: ASCII/LF/финальный LF, лимиты
  8 MiB / 100000 строк / 4096 кейсов, точный header, канонические decimal,
  уникальные case ID, кросс-правила сценариев (amount только damage,
  ticks только damage/timers, bed-поля только respawn/button и т.д.).
  Весь вывод собирается в `String` до успеха: поздняя ошибка даёт
  пустой stdout, диагностику в stderr и exit 2.
- Точные команды и результаты на `1c40c1c`:
  - `cargo test --locked --offline -p beta-core` -> **PASS**: 244 lib-теста
    (включая 7 новых death unit-тестов), `death_fixture` 11, все прочие
    integration/doc-таргеты, 0 failed;
  - `cargo test --locked --offline -p beta-core --example death_probe`
    -> **PASS: 3 теста** (полный frozen replay, поздние ошибки, каноника);
  - `cargo test --locked --offline -p beta-core --test death_fixture`
    -> **PASS: 11 тестов** (включая тот же frozen replay через probe-модуль);
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    -> PASS; `cargo fmt --all -- --check` -> PASS; `git diff --check` -> PASS;
  - `cargo build --locked --offline -p beta-core --example death_probe` +
    `./target/debug/examples/death_probe < tests/fixtures/death_respawn/input.tsv
    > /tmp/opencode/death-rust2.tsv` + `cmp /tmp/opencode/death-rust2.tsv
    tests/fixtures/death_respawn/native.tsv` -> **PASS: байтово идентично**,
    exit 0, stderr пуст, 53129 байт / 581 строка (префикс+header+579 строк
    данных); SHA-256 обеих сторон
    `8d2b774e9173f30a337eb70bfd9f7bb065e0da93d9ab9174f58f3a6c4384c996`;
  - дублирование первой строки кейса в конец копии входа ->
    exit 2, stdout 0 байт, stderr
    `death_probe: input row 32: invalid or duplicate case ID`;
  - полный `python3 tools/check.py` и `tools/parity/run.py death-respawn
    --strict` намеренно не запускались: запрещены/не входят в назначение
    этой карточки, их выполняет координатор на приёмке.
- Что доказано: все 30 кейсов / 579 строк C02 воспроизводятся байтово -
  порядок armor -> health -> death, cooldown и отрицательный урон,
  поломка брони, дропы inventory/armor/cursor с ID/count/damage,
  таймеры `ad/ae/aa/by/ah/be`, частицы и звуки с точными float-битами,
  переходы respawn/button/screen во всех записанных ветках кровати,
  spawn и dimension. Unit-тесты сами по себе не являются приёмкой -
  доказательство выше именно byte-comparison probe-вывода.
- Ограничения: только синтетическое окружение oracle (spawn `(0,64,0)`,
  difficulty 3, игрок `(0.5,64,0.5)`, атакующий-игрок `(5,64,0)`, сид
  `0xC02`, spy-провайдер/контроллер/контейнеры); нет viewer-интеграции,
  рендера/GUI-пикселей, сохранений/NBT, сети и полного игрового цикла.
  Ветви воды/утопления/bubble/splash в `ls.U()`/`sn.U()` синтетическим
  миром не берутся (запросы материала/solid дают false вне клетки кровати)
  и потому не моделируются как события - расход Random при этом нулевой,
  что подтверждено fixture. Атакующий не-игрок (difficulty-коррекция
  `gz/sl`, revenge-ветки) и совпадающий с жертвой по XZ атакующий
  (`Math.random` в knockback) вне домена модели: второй отклоняется
  атомарно. Движение отброса и полёт сущностей дропа вычисляются только
  внутренне ради расхода Random; физика мира/сущностей не заявляется.
  Ветка провайдера Nether (`kx`), enchantment/protection путь брони и
  лут мобов не покрыты (как и в C02). Домен стеков ограничен принятым
  реестром `items` (неподдержанные ID и damage выше `max_stack_data`
  отклоняются); fixture использует только поддержанные стеки.
  В `docs/tasks/status/agy.json` записи `SURVIVAL-001` нет, и она не
  выдумывалась. Отметка `agent_session.py start agy` не ставилась:
  ветка `agents/survival-a03` не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять
  `1c40c1c4ff658420531b4cc3e8a71b24306973eb` (и этот handoff-коммит) и
  выполнить приёмку C03: `python3 tools/parity/run.py death-respawn
  --strict`, при необходимости `death_respawn_review.py --protocol`,
  `python3 tools/check.py`, затем общую приёмку SURVIVAL-001.

## ENTITIES-002-A02 — viewer mob runtime и текстурированный рендер (эта сессия)

- Задача: `ENTITIES-002-A02`; ветка `agents/entities-render-a02`, worktree
  `/home/andrew/173st/entities-render-a02`; модель SubQ Savant 1.4 Free (opencode),
  без делегирования; чужие worktree, refs, fixtures и статусы не трогались.
  Родительская ревизия `20dbdc5` (handoff ENTITIES-002-A01).
- **SHA коммита с кодом: `9bec02868eb8a588568538167c7814e31b0074e9`**
  (`ENTITIES-002-A02: viewer mob runtime and textured opaque rendering`).
  Этот handoff зафиксирован следующим коммитом; его точный SHA выводится Git.
- Прочитаны полностью `docs/tasks/ENTITIES-002.md` (раздел A02 и границы),
  `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/agy.md` (A01 и ENTITIES-001-A01),
  `docs/handoffs/codex.md` (C01), `crates/beta-core/src/entities.rs`,
  `crates/beta-view/src/mob.rs`, `crates/beta-viewer/src/main.rs`, `hud.rs` и
  существующие runtime-модули viewer.
- Файлы: новые `crates/beta-viewer/src/mob_runtime.rs` (trait/world/runtime,
  9 тестов) и `crates/beta-viewer/src/mob_render.rs` (vertices, 3 теста);
  `crates/beta-viewer/src/hud.rs` (константы и `load_mob_textures` + тест);
  `crates/beta-viewer/src/main.rs` (`mod`, поля `App`/`Gpu`, spawn, tick,
  `mob_vertices`, bind groups, buffer, draw); этот handoff. Cargo/lockfile,
  ENTITIES-001 контракты, fixtures, JAR, сохранение и чужие статусы не менялись.
- Что сделано:
  - `MobWorld` trait: `colliders(Aabb) -> Option<Vec<Aabb>>`,
    `block(x,y,z) -> Option<BlockData>` (`None` = незагруженный чанк или высота
    вне мира, никогда не air), `in_bounds(x,z)`. `ViewerWorld<'_> { scene:
    &Scene, blocks: &BlockScene }` реализует его в viewer; bounds берутся из
    `BlockScene::bounds()`.
  - `MobState`: `kind`, `motion: MotionState`, `health`, `hurt_cooldown`,
    `attack_cooldown`, `ai_timer`, `yaw`, `age` и `target`. Размеры из native
    конструкторов: Creeper/Zombie 0.6×1.8, Pig 0.9×0.9, Sheep 0.9×1.3; bbox
    строится из них. `health` в этом bounded runtime не уменьшается.
  - Спавн: ровно один моб каждого типа, детерминированные offset-ы
    `(+2,0), (-2,0), (0,+2), (0,-2)` в порядке `MobKind::ALL`; якорь
    `start_position`, при неудаче `safe_spawn`; поиск пола от `anchor.y+3` вниз
    через `BlockScene` (твёрдый блок под, воздух на `ceil(height)` клеток,
    только загруженные чанки). Вне scene bounds не спавнит; при неудаче моб
    пропускается, без panic.
  - Тик 20 Гц в существующем `while self.controller.ticks_due() > 0`:
    гравитация `-0.08`, `motion::move_entity` по colliders из
    `scene.colliders_in`, обнуление вертикальной скорости на земле, drag
    `0.98`. Горизонтальное движение ограничено `0.02` блока/тик в направлении
    цели (не native-паритет скорости).
  - AI только через принятые решения ENTITIES-001: passive раз в 40 тиков
    `mob::wander(kind, seed, x, y, z)` (seed = мировой seed + age + ordinal
    вида), поворот на цель; monster - `mob::target` вызывается только после
    runtime-гейта расстояния `<= 16` (native radius; сам `target` его не
    проверяет), поворот на игрока; при `< 2.0` и `attack_cooldown == 0` -
    `mob::ai_tick(...)`, счётчик событий, cooldown 20 (единое bounded-правило,
    включая крипера). Урон игроку не применяется (в `ai_tick` передаётся 0,
    результат `player_health` игнорируется), смерть моба и дропы не вызываются.
    События только считаются (`MobEntities::event_count`, `last_events`) и
    логируются через `log_debug!`.
  - Удаление моба, если `floor(position)` вне bounds или `block()` вернул
    `None` (незагруженный чанк / вне высоты).
  - Рендер: `mob_render::vertices(kind, position, yaw, brightness) ->
    Vec<[f32;8]>` поверх A01 `append_posed_vertices` (только rendered-части,
    лимит 600); каждый native квад раскрывается в два треугольника
    `[0,1,2] + [0,2,3]` (viewer рисует triangle list без индексов), цвет =
    brightness во всех трёх каналах. Итог: 216/216/216/252 = 900 вершин.
    В main один vertex buffer на 900 вершин и четыре bind group из
    `/mob/{creeper,pig,sheep,zombie}.png` (64×32, SHA-256 проверяется в
    `load_mob_textures`, nearest/clamp через существующий sampler).
    Рисуется существующим opaque pipeline (`fs_main` с alpha discard, blend
    `REPLACE`) после terrain и до dropped items; UV не переворачиваются.
- Точные команды и результаты в этой worktree на `9bec028`:
  - `cargo test --locked --offline -p beta-viewer mob` → **PASS: 13 тестов**
    (9 `mob_runtime`, 3 `mob_render`, 1 `hud::resource_tests`), 0 failed.
  - `cargo check --locked --offline -p beta-viewer` → **PASS**.
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    113 lib-тестов, 216 viewer binary (3 ignored), все example/integration
    targets, 0 failed.
  - `cargo test --locked --offline -p beta-view` → **PASS**: 70 lib-тестов,
    0 failed.
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS**; `cargo fmt --all -- --check` → **PASS**;
    `git diff --check` → **PASS**.
  - SHA-256 закреплённого JAR до и после: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
    (не изменён).
  - Xvfb smoke `tools/viewer_smoke.py --enter-world` не запускался: он
    опционален и не является pixel-parity доказательством.
- Покрытие тестами: падение/приземление/стабилизация на полу; 4 моба на
  детерминированных offset-ах; skip без пола; bounds-инвариант и удаление;
  100 тиков детерминированы (полное состояние); passive retarget ровно раз в
  40 тиков; monster-гейт ровно 16 блоков; cooldown 20 после атаки; события
  считаются; счётчики вершин 216/216/216/252 (900), UV ∈ [0,1], конечность,
  brightness в color; загрузчик текстур проверяет SHA и 64×32 на закреплённом
  JAR (skip без локального JAR) и отвергает неверный размер и испорченные байты.
- Что доказано: компоненты runtime и рендера проходят unit-тесты, а mob-текстуры
  действительно читаются из закреплённого JAR с проверкой SHA и размеров.
  Юнит-тест компонента не доказывает игровую интеграцию или визуальный паритет.
- Ограничения: нет pixel parity и native frame capture мобов; нет боя, смерти,
  дропов, звука, частиц и анимации конечностей; урон игроку не применяется;
  нет природного спавна и path following (моб идёт напрямую к цели и может
  застрять у стены); скорость 0.02 не native; yaw — конвенция viewer (радианы,
  0 = +Z), а не native render yaw; `health`/`hurt_cooldown` переносятся, но
  боевыми моделями не используются. В `docs/tasks/status/agy.json` записи
  `ENTITIES-002` нет (и в `queue.json` этого worktree её нет), поэтому она не
  выдумывалась. Отметка `agent_session.py start agy` не ставилась: ветка
  `agents/entities-render-a02` не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять `9bec02868eb8a588568538167c7814e31b0074e9`
  и выполнить C02: `cargo test -p beta-viewer mob`, общий набор карточки
  (`cargo test --locked --offline -p beta-view` для A01 уже зелёный),
  `python3 tools/check.py` и
  `cargo build --workspace --all-targets --locked --offline`, затем сверить
  SHA/diff/чистоту worktree и неизменность JAR.
## SURVIVAL-001-A04 — viewer furnace container/GUI и bounded in-memory runtime (эта сессия)

- Задача: `SURVIVAL-001-A04`; worktree `/home/andrew/173st/survival-a04`, ветка
  `agents/survival-a04`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Родительская ревизия `501c8cb` (приняты SURVIVAL-001-C01, A01
  `ad1f4a1` и A02 `192e4f9`; их fixtures/contracts не переоткрывались). Чужие
  worktree, refs, queue/status и сохранения не трогались.
- **SHA коммита с кодом: `697bf854c341b75643f923f5360cd7ad40d0f34f`**
  (`SURVIVAL-001-A04: viewer furnace container screen and bounded in-memory
  runtime`). Этот handoff записан следующим коммитом; его точный SHA выводится
  Git и сообщён координатору в итоговом отчёте.
- Нативный эталон прочитан `javap -p -c` по закреплённому JAR (read-only):
  `bm.<init>` задаёт слоты input (56,17), fuel (56,53), output (116,35), 3×9
  player main (8+col*18, 84+row*18) и hotbar (8+col*18, 142); `ov.a(float)`
  рисует панель 176×166 из `/gui/furnace.png`, flame `u=176,v=12-c(12),
  w=14,h=c(12)+2` в `(56, 48-c(12))` и стрелку `u=176,v=14,w=b(24)+1,h=16`
  в `(79,34)`; `sk.b(i)=cook*i/200`, `sk.c(i)=burn*i/b` (при `b==0` нативно
  записывается 200). Текст `Furnace`/`Inventory` в GUI не реализован.
- Файлы: новый `crates/beta-viewer/src/furnace_screen.rs` (layout/hit-test,
  screen state, slot clicks, GUI-вершины, 12 тестов), новый
  `crates/beta-viewer/src/furnace_runtime.rs` (bounded map, 20 Hz clock,
  activation predicate, 7 тестов) и `pub mod furnace_runtime;` в
  `crates/beta-viewer/src/lib.rs`; точечные правки
  `crates/beta-viewer/src/main.rs` (поля App/Gpu, загрузка
  атласа, 20 Hz тик, открытие по блоку 61/62, клики/Escape/focus loss, render),
  `crates/beta-viewer/src/hud.rs` (`load_furnace_atlas`, SHA и size),
  `crates/beta-viewer/src/inventory_screen.rs` (общий
  `click_inventory_slot`, поведение прежних кликов не изменено), этот handoff.
  `beta-core`, `tools/*`, fixtures, Cargo/lockfile и чужие статусы не менялись.
- Что делает viewer теперь:
  - правый клик по furnace-блоку (61 unlit или 62 lit) открывает экран
    закреплённой печи; `Escape` атомарно закрывает его, возвращает cursor в
    inventory и восстанавливает mouse capture; потеря фокуса закрывает экран;
  - экран показывает нативную панель 176×166 из `gui/furnace.png` (SHA-256
    `0b067a1e…ba4bc`, ровно 3153 байта, 256×256; ресурс проверяется при
    загрузке и никогда не коммитится), 3 furnace-слота, flame/progress и 36
    player-слотов; иконки предметов идут существующим путём `item_icon_uv` /
    `stack_vertices`, а непредставимые нативные варианты (например `265,1,1`
    или charcoal damage 1) не рисуются и не подменяются;
  - input/fuel принимают предметы теми же click/merge/swap правилами, что и
    player inventory (общий helper); output — take-only (в него нельзя
    положить), правый клик делит стек как в принятой модели;
  - `FurnaceRuntime` держит не более 8 состояний, тикает принятый
    `beta_core::furnace::tick` фиксированными шагами 50 ms (максимум 4 шага за
    update, лишнее время отбрасывается), только для открытой печи или печи в
    радиусе 8 блоков, которая всё ещё является furnace-блоком; при заполнении
    вытесняется только пустая холодная печь, иначе запрос отклоняется
    атомарно. Это bounded viewer-адаптация: нативно тикают все загруженные
    tile entity;
  - всё in-memory: нет записи сохранения, нет NBT persistence, нет XP,
    нет изменений мира/block-state при прогорании (события `Lit`/`MarkDirty`
    доступны в runtime, но не публикуются в сцену).
- Точные команды и результаты на `697bf85`:
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    119 lib-тестов (включая 6 `furnace_runtime`) и 215 binary-тестов
    (3 ignored; включая 12 `furnace_screen`, в том числе интеграцию
    screen→runtime→core), все остальные targets, 0 failures;
  - `cargo test --locked --offline -p beta-core` → **PASS**: 297 тестов,
    0 failed (237 lib + integration/doc);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `sha256sum /home/andrew/173st/.local/minecraft/client-b1.7.3.jar` до/после →
    `af1fa04b…db4c` без изменений;
  - полный `python3 tools/check.py` намеренно не запускался (запрещён задачей;
    его выполняет координатор), `tools/parity/*` не запускались: A04 не меняет
    native oracle/fixtures.
- Фокусные тесты покрывают: открытие/закрытие/focus loss и Escape-переходы;
  hit-test всех 3 furnace и 36 player-слотов; маршрутизацию input/fuel/output с
  take-only output; атомарный отказ закрытия при полном inventory; отклонение
  непредставимого нативного стека без мутации; масштабирование flame/arrow по
  `sk.c`/`sk.b` (включая `b==0 → 200` без мутации core-state); 20 Hz шаг,
  гейт активности, bounded catch-up, ёмкость/вытеснение; интеграцию
  screen-слотов с `FurnaceRuntime` и принятой машиной состояний (coal+iron →
  burn 1600, cook 200 → output 265).
- Ограничения: GUI текст и pixel parity не заявляются; нет NBT
  persistence/SAVE, XP, shift-click quick transfer, рецептов вне принятого
  `beta_core::furnace`, синхронизации lit-state блока или событий в мир;
  нативные варианты без поддержки в `items::ItemStack` нельзя взять в cursor;
  proximity-гейт и лимит 8 печей — bounded-адаптация viewer, а не нативная
  механика; юнит-тесты не доказывают реальный визуальный паритет или игру.
  Отметка `agent_session.py start agy` не ставилась: ветка `agents/survival-a04`
  не совпадает с ожидаемой `agy/development`; записи `SURVIVAL` в
  `docs/tasks/status/agy.json` нет, и она не выдумывалась.
- Следующий шаг: координатору принять `697bf854c341b75643f923f5360cd7ad40d0f34f`
  (и следующий handoff-коммит), проверить на интеграционной ревизии
  `cargo test --locked --offline -p beta-viewer --all-targets`,
  `cargo test --locked --offline -p beta-core`,
  `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`,
  `cargo fmt --all -- --check`, `git diff --check`; затем C03 — общая приёмка
  SURVIVAL-001 вместе с A03 после его отдельного принятия.
## TICKS-001-A01 — очередь тиков, random-tick driver и strict probes (эта сессия)

- Задача: `TICKS-001-A01`; worktree `/home/andrew/173st/ticks-a01`, ветка
  `agents/ticks-a01`; модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Родительская ревизия `847533b` (принятый TICKS-001-C01). Чужие worktree, refs,
  фикстуры и статусы не трогались.
- **SHA коммита с кодом: `5bae144bc659aaefbca5d4eb64ef91defcf42c97`**
  (`TICKS-001-A01: scheduled-tick queue, random-tick driver and strict probes`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git и
  сообщается координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/TICKS-001.md` (раздел A01), `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/agy.md`, `docs/handoffs/codex.md`,
  `tools/parity/ticks_queue_run.py`, `tools/parity/ticks_random_run.py`,
  `tools/oracle/{ticks_queue,ticks_random}_corpus.py`,
  `tools/oracle/src/TicksQueueOracle.java`, `TicksRandomOracle.java` и оба
  замороженных `native.tsv`/`input.tsv`; нативные семантики `fd.c`, `fd.a(Z)`,
  `fd.n`, `qy`, `gk`, `lm.a` перепроверены `javap -p -c` по закреплённому JAR
  (read-only, JAR не изменялся).
- Файлы: новые `crates/beta-core/src/tick_queue.rs`,
  `crates/beta-core/src/random_tick.rs`,
  `crates/beta-core/examples/ticks_queue_probe.rs`,
  `crates/beta-core/examples/ticks_random_probe.rs`,
  `crates/beta-core/tests/ticks_queue_fixture.rs`,
  `crates/beta-core/tests/ticks_random_fixture.rs`; аддитивно
  `crates/beta-core/src/java_random.rs` (`state()`/`from_state()`),
  `crates/beta-core/src/lib.rs` (две строки `pub mod`),
  `crates/beta-core/src/random_block_runtime.rs` (единый dispatch); этот
  handoff. `Cargo.toml`/`Cargo.lock` не менялись. Замороженные
  `fluids.rs`, `water.rs`, `falling_entity_tick.rs`, `sand_fall.rs`,
  `fire_tick.rs` не изменялись.
- Реализация:
  - `tick_queue.rs`: `TickQueue` точно моделирует `fd.c(IIIII)`/`fd.a(Z)`/`qy`:
    sequence расходуется на каждый вызов (включая dedup/unloaded/remote),
    дедупликация по `(x,y,z,id)`, порядок `(due,sequence)`, due =
    `worldTime + delay` только при `id > 0` (wrapping i64), лимит прохода
    `min(E.size(),1000)`, удаление из `E` и `F` до callback, `force`-режим,
    remote-путь возвращает `Callback`/`RemoteSkipped` без очереди, invariant
    `E.size()==F.size()`. `MAX_PENDING = 1005` документирован; переполнение —
    `QueueError::Full`, не потеря. `QueueSnapshot`/`TickSnapshot`
    (`world_time,next_sequence,lcg,cave_cooldown,java_random_state,entries`)
    версионированы, encode/decode строгие, restore валидирует лимит, порядок,
    уникальность sequence и identity и `next_sequence > max(sequence)`.
  - `random_tick.rs`: `RandomTickState { lcg, cave_cooldown, rng }`, trait
    `RandomTickWorld` с явными `ChunkState::Loaded/Unloaded` (незагруженный чанк
    даёт ошибку, не воздух), полная структура `fd.n()` для одного активного
    чанка: декремент `Q`, cave-ветка (`nextInt(8)`, `nextFloat`, `nextInt(12000)`,
    `Q`), lightning-ветка, rain/snow-ветка (`height/biome/block light`, снег 78,
    лёд 79 над водой 9) и 80 выборок общего LCG с вызовом callback. Список
    мульти-чанков остаётся явным входом вызывающего; порядок HashSet не
    заявлен.
  - `random_block_runtime.rs`: `route(id)` для 2/6/8–11/18/39/40/51/59/60/81/83;
    2/6/18/59/60/81/83 исполняются принятыми модулями без копирования формул,
    8–11 возвращают `Dispatch::Fluid(id)` (их исполняет FLUIDS runtime),
    39/40/51 честно `Unsupported` до A02 без расхода RNG.
  - `java_random.rs`: только аддитивные `const fn state()`/`from_state()`;
    `from_state` не перемешивает seed и хранит 48 бит. Существующие методы и
    RNG-фикстуры не менялись.
  - Probe-бинари читают замороженный `input.tsv` из stdin, строго проверяют
    ASCII/LF/финальный LF, канонические числа, домены и порядок строк; вывод
    накапливается целиком и печатается только после успеха (поздняя ошибка →
    пустой stdout, stderr, exit 2). Сравнение с native выполняется по
    record-строкам протокола runner’ов.
- Замороженные фикстуры не изменялись; SHA-256 после всех прогонов прежние:
  `ticks_queue/input.tsv b7f31ce0…6efa7c`, `native.tsv 7ef3553f…273090`,
  `audit.json 065affe6…a8092a`; `ticks_random/input.tsv 373daa02…f39a68a`,
  `native.tsv e89c5819…cd1f9e`, `audit.json 02919d65…03ae585`.
- Точные команды и результаты в этом worktree на `5bae144`:
  - `cargo test --locked --offline -p beta-core` → **PASS**: 321 тест в 23
    target’ах, 0 failed (252 lib, `ticks_queue_fixture` 5,
    `ticks_random_fixture` 4 и все прочие integration/doc-таргеты).
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - `cargo run --locked --offline -q -p beta-core --example ticks_queue_probe
    < tests/fixtures/ticks_queue/input.tsv` → exit 0, stderr пуст; сравнение с
    отфильтрованными native record-строками → **PASS: байтово идентично**,
    210 строк, 5818 байт.
  - `cargo run --locked --offline -q -p beta-core --example ticks_random_probe
    < tests/fixtures/ticks_random/input.tsv` → exit 0, stderr пуст; сравнение с
    native record-строками → **PASS: байтово идентично**, 2041 строка,
    86 245 байт.
  - `python3 tools/parity/run.py ticks-queue --strict` → **pass**,
    `mismatch_count=0`, `first_mismatch=None`, 18 cases,
    `rust_revision=5bae144…`, `rust_dirty=false`,
    `reference_output_sha256 == rust_output_sha256 ==
    581645b3c112ef78a69bd57c5d85306e2dc7b8559b38f9f22c459f4149c0302e`,
    отчёт `artifacts/parity/ticks-queue/run-abze73v8/report.json`.
  - `python3 tools/parity/run.py ticks-random --strict` → **pass**,
    `mismatch_count=0`, `first_mismatch=None`, 15 cases,
    `rust_dirty=false`, `reference_output_sha256 == rust_output_sha256 ==
    f192916a1463244925ea9f734e108aefc00556d313291963e63aa82e743cf453`,
    отчёт `artifacts/parity/ticks-random/run-8_iqlabh/report.json`.
  - Полный `python3 tools/check.py` намеренно не запускался (запрещён задачей;
    его выполняет координатор).
- Что доказано: оба замороженных C01-корпуса воспроизводятся байтово
  (`ticks_queue` 210 и `ticks_random` 2041 record-строка), а strict parity
  подтвердил `mismatch_count=0` на чистой закоммиченной ревизии. Покрыты
  дедупликация с сохранением due и расходом sequence, `(due,sequence)`-порядок,
  лимит 1000, time-gate/force, удаление до callback, unloaded при постановке и
  pump, y-границы -8..135 с исполнением только 0..127, delay 0/-5, remote,
  id 0, reschedule, вложенные schedule при мгновенном падении песка, общий RNG,
  переполнение long; для random — 1200 выборок, общий LCG, arithmetic shift,
  cave/weather/rain/lightning ветки, мутация блока, общий `r` и снимок RNG.
- Ограничения: реальные callbacks 39/40 (грибы) и 51 (огонь) остаются
  `Unsupported` до TICKS-001-A02; dispatch 2/6/18/59/60/81/83 реализован, но
  замороженный random-корпус реальных блоков не выбирает (в нём только id
  0/200/201), а random probe исполняет только синтетические 200/202 и инертные
  201/203 — выбор реального tickable id был бы явной ошибкой, а не тихим no-op.
  Позиционные проверки ограничены одним активным чанком; мульти-чанковый порядок
  не заявлен. Счётчик `m` lightning-entity, тики сущностей, light/tile updates и
  drops не моделируются. Снимок очереди/RNG — формат проекта для SAVE-001, не
  нативный save. `docs/tasks/status/agy.json` не содержит записи `TICKS-001`,
  поэтому она не выдумывалась. Отметка `agent_session.py start agy` не
  ставилась: ветка `agents/ticks-a01` не совпадает с ожидаемой
  `agy/development`.
- Следующий шаг: координатору принять
  `5bae144bc659aaefbca5d4eb64ef91defcf42c97`; TICKS-001-A02 добавит fire/
  mushroom callbacks, A03 подключит очередь и random pass к viewer-циклу, затем
  C03 выполнит полную приёмку (`python3 tools/parity/run.py ticks --strict`,
  `python3 tools/check.py` и регрессии замороженных групп).
- Повторная независимая проверка этой же ветки на ревизии
  `38ff8c2c8a17a3862f3a4b5797fdaf0e66f4bc60` (код не менялся; SHA кода по-прежнему
  `5bae144…`): `cargo test --locked --offline -p beta-core` → PASS (321 тест,
  0 failed); `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
  → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  Ручное сравнение: `ticks_queue_probe` на frozen `input.tsv` → exit 0, stderr
  пуст, 210 строк / 5818 байт, `cmp` с отфильтрованными native record-строками →
  PASS (`581645b3…0302e`); `ticks_random_probe` → exit 0, stderr пуст,
  2041 строка / 86245 байт, `cmp` → PASS (`f192916a…53453`). SHA замороженных
  фикстур прежние; `git diff 847533b HEAD --` по frozen модулям
  (`fluids.rs`, `water.rs`, `falling_entity_tick.rs`, `sand_fall.rs`,
  `fire_tick.rs`) и `tests/fixtures/ticks_{queue,random}` пуст. Полный
  `python3 tools/check.py` не запускался (запрещён назначением; его выполняет
  координатор). Этот абзац — единственное изменение повторной сессии.

## ENTITIES-002-A01 — Rust-геометрия моделей мобов и strict probe (эта сессия)

- Задача: `ENTITIES-002-A01`; ветка `agents/entities-render-a01`, worktree
  `/home/andrew/173st/entities-render-a01`; модель SubQ Savant 1.4 Free (opencode),
  без делегирования; чужие worktree, refs, фикстуры и статусы не трогались.
- **SHA коммита с кодом: `29e566ee561fbcdcf8ed79c8c99ca3d495e075ed`**
  (`ENTITIES-002-A01: hardcoded native mob model geometry and strict probe`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/ENTITIES-002.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md` (раздел ENTITIES-002-C01),
  `docs/handoffs/agy.md`, `tests/fixtures/entities_render/provenance.md`,
  `tools/parity/entities_render_run.py`, а также замороженный
  `tests/fixtures/entities_render/native.tsv`.
- Файлы: новый `crates/beta-view/src/mob.rs`, аддитивная строка `pub mod mob;`
  в `crates/beta-view/src/lib.rs`, новый
  `crates/beta-view/examples/mob_model_probe.rs`, этот handoff. `beta-viewer`,
  `beta-core`, `tools/*`, Cargo/lockfile, фикстуры и чужие статусы не менялись.
  Фикстуры после всех прогонов имеют прежние SHA: `native.tsv 2aa5bfc4…8c9e`,
  `audit.json 867d2778…998d`, `provenance.md fe9c758a…806e`.
- Что сделано:
  - `MobKind` берётся из `beta_core::entities::registry`; собственного списка
    имён мобов нет. Публичные типы `MobVertex`, `MobQuad`, `MobPart`, `MobModel`,
    `MobError` и `model(kind) -> &'static MobModel` соответствуют карточке.
  - Таблица 28 частей / 168 квадов / 672 вершин жёстко закодирована в Rust
    (static-массивы; decimal-литералы с точным round-trip до исходных f32-битов,
    включая восемь `-0.0`); в runtime фикстура не читается.
  - `append_posed_vertices` рисует только `rendered`-части в фиксированном
    порядке, проверяет конечность position/yaw, атомарен и ограничен 600
    вершинами. Поза: `p = position + Ry(yaw)*(rp*0.0625 + Rz*Ry*Rx*(v*0.0625))`;
    нулевые повороты/переносы — точные тождества, сохраняющие биты.
  - `mob_model_probe` читает ровно 4 строки `<Mob>\t<native_model_class>`,
    проверяет порядок Creeper,Pig,Sheep,Zombie и класс каждой модели, затем
    выдаёт полный native.tsv-совместимый TSV (header constants из C01: 4 case +
    28 part + 672 vertex). Любая ошибка — пустой stdout, диагностика в stderr,
    exit 2; вывод накапливается до успеха.
- Точные команды и результаты в этой worktree на `29e566e`:
  - `cargo test --locked --offline -p beta-view mob` → PASS: 9 тестов
    (`raw_table_matches_native_fixture_bit_for_bit`, `negative_zero_is_preserved`,
    `rendered_mask_matches_native_counts`, `posed_vertex_count_is_600`,
    `zero_angles_match_scale_formula_exactly`, `quarter_turn_z_maps_x_to_y`,
    `rotation_point_is_translated_after_rotation`,
    `yaw_rotates_the_whole_part_around_the_entity_origin`,
    `posed_vertices_are_finite_and_bounded`), 0 failed.
  - `cargo test --locked --offline -p beta-view --all-targets` → PASS: 70 lib
    (9 новых) + 3 теста probe-примерa, 0 failed.
  - `printf 'Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej\n' | cargo run --locked --offline -q -p beta-view --example mob_model_probe > /tmp/opencode/mob-probe-final.tsv`
    → exit 0; `cmp /tmp/opencode/mob-probe-final.tsv tests/fixtures/entities_render/native.tsv`
    → **PASS: байтово идентично**, 49 921 байт, 722 строки; SHA-256 обеих сторон
    `2aa5bfc45b52c1cd0ceb3931499fa526df107afef385558ca202215437ae8c9e`.
  - `cargo clippy --locked --offline -p beta-view --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - Полный `python3 tools/check.py` намеренно не запускался (запрещён задачей;
    его выполняет координатор). `tools/parity/run.py entities-render --strict`
    не запускался: это приёмка C02.
- Что доказано: Rust-таблица побитово равна замороженному native-корпусу
  (включая `-0.0` и маску rendered 6/6/6/7), probe на закреплённом входе
  выдаёт байтово идентичный native.tsv, posed-вершины всех четырёх моделей
  дают ровно 600 вершин и конечные ограниченные координаты. Это model-space
  CPU-геометрия, а не отрисовка и не пиксельный паритет.
- Ограничения: нет viewer-runtime, текстур, opaque-пасса и A02; нет анимации
  конечностей, saddle/fur/armor passes, сущностей/мира в probe. UV не
  переворачиваются. `p` не заявлен native-пикселем: C01 фиксирует только
  raw-геометрию; преобразование реализовано по формуле карточки.
  В `docs/tasks/status/agy.json` записи `ENTITIES-002` нет, поэтому она не
  выдумывалась. Отметка `agent_session.py start agy` не ставилась: ветка
  `agents/entities-render-a01` не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять `29e566e…`; A02 подключает
  `append_posed_vertices` к viewer runtime/рендеру, затем C02 выполнит
  `python3 tools/parity/run.py entities-render --strict`,
  `python3 tools/parity/verify_report.py artifacts/parity/entities-render/run-*/report.json --protocol`
  и общую приёмку.
## SURVIVAL-001-A02 — generic item durability state machine и strict probe (эта сессия)

- Задача: `SURVIVAL-001-A02`; worktree `/home/andrew/173st/survival-a02`, ветка
  `agents/survival-a02`; модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Родительская ревизия `4449d28` (SURVIVAL-001-C01 принят). Чужие worktree, refs,
  fixtures, oracle/runner и статусы не трогались.
- **SHA коммита с кодом: `192e4f925e22ff98da26c32a327816b158d8c212`**
  (`SURVIVAL-001-A02: generic native item durability state machine and strict probe`).
  Этот handoff записан следующим коммитом; его SHA выводится Git и сообщён
  координатору в итоговом отчёте.
- Файлы: `crates/beta-core/src/items.rs` (аддитивное расширение),
  новый `crates/beta-core/examples/durability_probe.rs`, новый
  `crates/beta-core/tests/durability_fixture.rs`, этот handoff. `lib.rs` не менялся
  (модуль `items` уже экспортирован; `lib.rs` в этой сессии принадлежит
  параллельному A01). Замороженные `tests/fixtures/durability/*` не изменялись:
  `input.tsv` `bd64fdc7…25df`, `native.tsv` `e4cd8492…78cc`,
  `audit.json` `bdfbc313…1447`, `provenance.md` `06ecba9e…0138`.
- Реализация: `ItemStack::apply_damage(amount: i32, holder: DamageHolder) ->
  DamageOutcome` повторяет нативный `iz.a(int,sn)`: non-damageable — полный
  no-op; иначе `damage += amount` без clamp (signed i32, wrapping как Java
  int); при `damage > max` — stat `jl.F[id]` только для player, `count--` ровно
  на ОДИН предмет (с saturating до 0), `damage = 0`, стек никогда не становится
  null. `DamageOutcome { broke_item, stat_item }`. Добавлены `damageable()`,
  `damaged()`, `max_damage()`, `signed_damage()`; существующий `damage() -> u16`
  сохранён (отрицательное нативное значение насыщается в 0, точное доступно
  через `signed_damage()`).
  `ItemStack::from_native_fields` воспроизводит нативный конструктор
  `iz(id,count,damage)` и намеренно не навязывает stack limit, потому что oracle
  наблюдает count 2 у инструмента с max_stack 1; обычные inventory-пути
  по-прежнему отвергают такие стеки. Все прежние stack-limit/max-damage API и
  тесты не изменены и проходят.
- Probe: читает ровно `durability-v1` вход (8 строк в фиксированном порядке
  ключей), строго проверяет ASCII/LF/final LF, канонические decimal, домены
  `ids` 0..31999 strictly increasing, `counts` 1..64, `holders` unique
  none/player, `repeat_until_break` 0..64 и 64-lowercase-hex JAR. Строит матрицу
  `ids × counts × damages × amounts × holders`, затем `repeat_until_break` по
  каждому ID (count=repeat, damage 0, amount 1, player). Выдаёт только точный
  native record format
  (`case id event count_before damage_before count_after damage_after max_damage
  damageable stat_event`). Весь вывод накапливается в `String` до успеха:
  поздняя ошибка → пустой stdout, диагностика в stderr, exit 2.
- Точные команды и результаты в этой worktree:
  - `cargo test --locked --offline -p beta-core` → **PASS**: 237 lib-тестов,
    9 durability integration-тестов, все прочие integration/doc-таргеты,
    0 failures;
  - `cargo test --locked --offline -p beta-core --test durability_fixture -- --nocapture`
    → **9 PASS**;
  - `cargo test --locked --offline -p beta-core --example durability_probe`
    → **3 PASS**;
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `./target/debug/examples/durability_probe < tests/fixtures/durability/input.tsv
    > /tmp/opencode/durability-rust.tsv` + `cmp ... tests/fixtures/durability/native.tsv`
    → **PASS: byte-identical**; оба файла SHA-256
    `e4cd8492b467b757ff7b4e5217532f4f0fbf26415e9e44e93a756c26fd0f78cc`,
    2591 строка данных + header;
  - `python3 tools/parity/run.py durability --strict` → **pass**,
    `mismatch_count=0`, `first_mismatch=None`, `case_count=288`, `row_count=2591`,
    `rust_dirty=false`, `rust_revision=192e4f925e22ff98da26c32a327816b158d8c212`,
    `reference_output_sha256 == rust_output_sha256 == e4cd8492…78cc`, отчёт
    `artifacts/parity/durability/run-zldg056a/report.json`;
  - `python3 tools/parity/durability_review.py
    artifacts/parity/durability/run-zldg056a/report.json --protocol` → **PASS**:
    status pass, 288 cases, 2591 rows, reference SHA `e4cd8492…78cc`,
    8 verified processes; protocol-мутации (неверный JAR, изменённый class,
    5 мутаций fixture) отклонены;
  - полный `python3 tools/check.py` намеренно не запускался: его выполняет
    координатор на приёмке.
- Что доказано: все 2591 нативных строки (288 matrix + 2303 repeat)
  воспроизводятся байтово, и это независимо подтверждено strict
  parity-runner'ом. Fixture-тесты покрывают рёбра amount -1/0/1/max/max+1,
  count 1/2, damage 0/max-1/max, holders none/player, repeat_until_break до
  count 0 и non-damageable: отрицательный damage без clamp, ровно один расход
  предмета на break, stat только для player.
- Ограничения: только generic damage/break state machine одного стека; нет
  caller-логики удаления пустого слота из inventory, attack/block/armor call
  sites, NBT persistence, GUI durability overlay, viewer-интеграции (A04) и
  death/respawn (C02/A03). `damage()` скрывает отрицательное нативное значение
  (возвращает 0), точное значение доступно через `signed_damage()`.
  `from_native_fields` разрешает count выше stack limit намеренно ради нативной
  матрицы, это не валидный inventory-стек. В `docs/tasks/status/agy.json` записи
  `SURVIVAL` нет, и она не выдумывалась. Отметка `agent_session.py start agy` не
  ставилась: ветка `agents/survival-a02` не совпадает с ожидаемой
  `agy/development`.
- Следующий шаг: координатору принять `192e4f925e22ff98da26c32a327816b158d8c212`
  и выполнить приёмку карточки; после A01/A02 возможна viewer-интеграция A04 и C03.
## SURVIVAL-001-A01 — чистая машина состояний печи и strict native-corpus probe (эта сессия)

- Задача: `SURVIVAL-001-A01`; worktree `/home/andrew/173st/survival-a01`, ветка
  `agents/survival-a01`; модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Родительская ревизия `4449d28` (принятый SURVIVAL-001-C01). **SHA коммита с кодом:
  `ad1f4a160dbaa6e5864c3f6dabd279f4ca5c0725`**
  (`SURVIVAL-001-A01: pure furnace state machine and strict native-corpus probe`).
  Этот handoff записан следующим коммитом; его точный SHA выводится Git и сообщён
  координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/SURVIVAL-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md` (раздел SURVIVAL-001-C01),
  `docs/handoffs/agy.md`, `tests/fixtures/furnace/provenance.md` и
  `tools/parity/furnace_run.py`; байткод `sk.n_/l/k/a(iz)/d/b` сверен
  `javap -p -c` по закреплённому JAR (read-only, JAR не изменялся).
- Файлы: новый `crates/beta-core/src/furnace.rs`, аддитивная строка
  `pub mod furnace;` в `crates/beta-core/src/lib.rs`, новый
  `crates/beta-core/examples/furnace_probe.rs` (+4 теста), новый
  `crates/beta-core/tests/furnace_fixture.rs` (10 тестов), этот handoff.
  `crates/beta-core/src/items.rs` (владелец A02), `tools/*`, fixtures, queue/status
  и чужие worktree/refs не изменялись.
- Реализация `furnace.rs`: точный порядок `sk.n_()` (wasBurning → decrement →
  локальная часть только при `!world.remote` → refuel при `burn == 0 && canSmelt`
  → cook/сброс → Lit при смене состояния → mark_dirty при любом changed);
  `can_smelt` повторяет `sk.l()` (рецепт по ID входа, совпадение ID+damage выхода,
  лимит выхода `sk.d()=64`, max stack и count рецепта); `smelt_item` повторяет
  `sk.k()` (повторная проверка, deposit/count++, расход входа, null при count<=0);
  `fuel_ticks`/`smelting_result` — ровно 19 fuel / 10 recipe строк `registry.tsv`.
  События упорядочены `Lit(bool)` → `MarkDirty`.
- Модель стека: слоты используют furnace-local `FurnaceStack` (id/count/damage),
  потому что замороженный вход содержит `265,1,1`, который `items::ItemStack`
  отвергает (у слитка нет durability), а `registry.tsv` содержит ID 20 (glass) и
  81 (cactus), отсутствующие в `items::ItemKind`. Домен ID = ID реестра items ∪
  ID замороженного furnace registry; лимит count берётся из ItemKind, иначе 64
  (native максимум); damage ограничен `i16::MAX`, потому что NBT Damage — short.
  Таймеры: `0..=i16::MAX` (NBT Short), cook на входе `0..=199` (после тика всегда
  0..=199). Значения вне домена отклоняются конструктором без частичного состояния.
- Зонд читает ровно `input.tsv`, строго проверяет ASCII/LF/финальный LF, точный
  header, 9 полей, канонические десятичные числа, домен case-имени, уникальность
  case и лимиты 1 MiB / 1024 case / 100000 тиков на case и всего. Любая ошибка,
  включая позднюю, даёт exit 1 с диагностикой в stderr и 0 байт stdout: вывод
  накапливается целиком до успешного завершения.
- Точные команды и результаты в этой worktree:
  - `cargo test --locked --offline -p beta-core` → **PASS**: 237 lib-тестов,
    `furnace_fixture` 10 PASS, все integration targets и doc-тесты, 0 failures;
  - `cargo test --locked --offline -p beta-core --test furnace_fixture`
    → **PASS: 10 тестов** (полный replay 17 кейсов / 3938 строк, registry,
    лимиты, remote, refuel, cook completion, capacity, fuel без входа);
  - `cargo test --locked --offline -p beta-core --example furnace_probe`
    → **PASS: 4 теста** (формат записи, remote, поздняя ошибка без вывода,
    malformed/LF/limits);
  - `cargo run --quiet --locked --offline -p beta-core --example furnace_probe
    < tests/fixtures/furnace/input.tsv > /tmp/opencode/furnace-rust.tsv` +
    `cmp /tmp/opencode/furnace-rust.tsv tests/fixtures/furnace/native.tsv` →
    **PASS: байтово идентично**, 286105 байт, SHA-256 обоих файлов
    `a86487c461154a74d881b6741da50d386460072a9c3fcc99f94a7bbfa2818820`;
    exit 0, stderr пуст;
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `python3 tools/check.py` намеренно НЕ запускался (запрещён задачей; полную
    приёмку выполняет координатор).
- Что доказано: все **17 кейсов / 3938 тиков** совпадают с нативным эталоном
  байтово, включая before/after burn/cook/current, слоты, `canSmelt` до/после и
  упорядоченные события (`set_block=61|62;set_meta=2;set_te;mark_dirty`);
  реестр рецептов и топлива совпадает с `registry.tsv` полностью. Фикстуры не
  изменялись: input `3f55cc58…60e6`, native `a86487c4…8820`, registry
  `31065cdd…a116`, audit `c3c4f72e…373b2`, provenance `eae10407…8b32`.
- Ограничения: только чистая модель печи из синтетического tracked world; нет
  GUI/container (A04), NBT persistence, durability (A02), viewer-интеграции и
  полного игрового цикла. `python3 tools/parity/run.py furnace --strict` и
  `furnace_review.py` не запускались в A01 (это шаг C02), поэтому строгая
  parity-приёмка по отчёту ещё не заявлена. GUI-прогресс `sk.b(int)`/`sk.c(int)`
  не реализован (A04). `docs/tasks/status/agy.json` не содержит записи
  `SURVIVAL-001`; она не выдумывалась. Отметка `agent_session.py start` не
  ставилась: ветка `agents/survival-a01` не совпадает с `agy/development`.
- Следующий шаг: координатору принять `ad1f4a160dbaa6e5864c3f6dabd279f4ca5c0725`
  и передать C02: `python3 tools/parity/run.py furnace --strict`,
  `python3 tools/parity/furnace_review.py artifacts/parity/furnace/run-*/report.json`
  (при необходимости с `--protocol`), затем `python3 tools/check.py`.

## ENTITIES-001-A01 — нативные decision-модели сущностей и strict-зонд (эта сессия)

- Задача: `ENTITIES-001-A01`; worktree `/home/andrew/173st/entities-a01`, ветка
  `agents/entities-a01`; модель Hy4 flash Free (opencode), без делегирования.
  Родительская ревизия `f06e240fee8bd161caa89818d36f37920875347c`.
  **SHA коммита с кодом: `152d4e587f6e5eff14dc19516a669fc5cd276cc4`**
  (`ENTITIES-001-A01: native-matched mob/entity decision models and strict probe`).
  Этот handoff записан следующим коммитом; его точный SHA выводится Git и
  сообщается координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/ENTITIES-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md` (раздел ENTITIES-001-C01),
  `tools/oracle/entities_corpus.py`, `tools/oracle/src/EntityMobOracle.java`,
  `tools/parity/entities_run.py`, а также замороженные
  `tests/fixtures/entities/{native.tsv,audit.json,provenance.md}`. Для вывода
  точных алгоритмов использован read-only `javap -c -p` по закреплённому JAR
  (`ii.E()`, `ii.f_()`, `gz.o()`, `gz.a(sn,float)`, `ls.a(sn,int)`, `ls.d()`,
  `ls.V()`, `fw.a(...)`, `cy.n_()`, `d`, `dh`, `lf`, `in`); исходник и JAR не
  изменялись.
- Файлы: новый `crates/beta-core/src/entities.rs` с подмодулями `registry`,
  `entity`, `mob_drop`, `mob`, `path`, `spawn` (+ 6 focused unit-тестов),
  аддитивная строка `pub mod entities;` в `crates/beta-core/src/lib.rs`, новый
  `crates/beta-core/examples/entities_probe.rs` (+ 3 теста), этот handoff.
  Не трогались `tools/*`, fixtures, queue, viewer, item/fall/health/motion и
  чужие worktree/refs. Фикстуры после всех прогонов имеют те же SHA:
  `native.tsv 7ef554a840e1a014b9ad82ac94f9c8fdb6c350a075a94f7de427554616afa47a`,
  `audit.json ce52d6640168ebabc9b12bdae37a0467259922dc081956dcb12978302b31a025`,
  `provenance.md f58db8d556620121b9e1c32687b5dc7abea243c58d408433406beaeb015971fb`.
  Новых зависимостей и изменений `Cargo.lock` нет.
- Реализованные решения (все детерминированы, RNG — существующий
  `beta_core::java_random::JavaRandom`, порядок entity/event фиксирован):
  реестр 24 строк с 4 in-scope типами; `ls.a(sn,int)` с гейтом `by > E/2`,
 атомарное отклонение при `amount <= au`, полями `Y,Z,au,aa,ab,av` и звуками;
  дробы `ls.q()` (Creeper 289, Pig 319, Sheep 35, Zombie 288) и порядок
  `drop:id:count,effect:3`; `ii.E()` — 10 кандидатов
  `floor(pos + nextInt(13|7|13) - 6|3|6)` со строгим `>`; `gz.g_()` — цель
  только для `gz`-мобов; `ii.f_()` — `path_entity`, урон зомби 3 и cooldown 20,
  fuse-звук крипера, `av += 1` для пассивных; A* `fw.a(...)` на сетке 16×4×16
  с инъецированной проходимостью (5 соседей, step-up, падение, бинарная куча
  `lf`, strict-`<`, native-нюанс `y<=0` в цикле падения); `cy.n_()` — задержка
  `200 + nextInt(600)`, 4 попытки, лимит 6 в 8×4×8, гейт `ls.d()`, raw-биты
  `cy.b` через f32-арифметику. Raw f64-биты (delay/x/y/z) сохраняются как
  16 lowercase hex.
- Зонд читает ровно те 64 строки `case_input()`, что и runner, строго
  проверяет ASCII/LF/финальный LF, 5 полей, канонические integer, домен
  (mob/seed/tick/input), `case_id` и лексикографический порядок 64 кейсов,
  лимит 64 KiB. Любая ошибка (включая позднюю) — exit 2, диагностика только в
  stderr, stdout пуст: весь вывод накапливается до успешного завершения.
  Шапка/17 class-hash/8 `#row` — константы закреплённого протокола C01;
  все 472 строки данных вычисляются моделями, а не копируются из фикстуры.
- Точные команды и результаты в этой worktree:
  - `cargo test --locked --offline -p beta-core` → **PASS**: 232 lib-теста
    (6 новых `entities::tests`), 4 + 3 + 3 прочих target-теста, doc-тесты;
  - `cargo test --locked --offline -p beta-core --example entities_probe`
    → **PASS: 3 теста** (498 строк, отказ при поздней ошибке, порядок/домен);
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `./target/debug/examples/entities_probe < /tmp/entities-input.tsv >
    /tmp/entities-rust.tsv`, где вход сгенерирован формулой `case_input()`
    из `entities_run.py`, затем `cmp /tmp/entities-rust.tsv
    tests/fixtures/entities/native.tsv` → **PASS: байтово идентично**;
    exit 0, stderr пуст, 498 строк;
  - `python3 tools/parity/run.py entities --strict` → **pass**,
    `mismatch_count=0`, `case_count=64`, `row_count=472`,
    `rust_output_sha256 == reference_output_sha256 ==
    7ef554a840e1a014b9ad82ac94f9c8fdb6c350a075a94f7de427554616afa47a`,
    отчёт `artifacts/parity/entities/run-gn4j7hoj/report.json`,
    `rust_revision=152d4e587f6e5eff14dc19516a669fc5cd276cc4`, `rust_dirty=false`;
  - `python3 tools/parity/verify_report.py
    artifacts/parity/entities/run-gn4j7hoj/report.json --protocol` → **PASS**:
    `status=pass`, 8 верифицированных процессов, 64 кейса, 472 строки,
    `--protocol` (живые guard-проверки) пройдены;
  - `python3 tools/oracle/entities_corpus.py` → PASS (аудит сохранённой
    фикстуры, 64 кейса / 472 строки).
  - Полный `python3 tools/check.py` намеренно НЕ запускался: его выполняет
    координатор на приёмке C02.
- Что доказано: все **64 кейса / 472 строки** совпадают с нативным эталоном
  байтово (включая 24 registry-строки, raw double-биты, 246-токенные event-цепочки
  спавнера и длины A*-путей 27/16); строгий parity на чистой закоммиченной
  ревизии дал `mismatch_count=0`, а протокольный review подтвердил подлинность
  отчёта. Расхождений с фикстурой нет.
- Ограничения: только синтетическая сетка 16×4×16, 4 типа и узкий набор
  операций из карточки; нет viewer-интеграции (ENTITIES-002), полного игрового
  цикла, natural spawning чанк-провайдером, генераторов данжей, размножения,
  GoalSelector, owner/leash/variants, горения/воды/лавы, звука/частиц в рендере,
  серверного JAR. Спавн-гейт для пассивных мобов и «finished=1» для свежего
  пути зафиксированы как наблюдаемые нативные исходы этой синтетической
  матрицы, а не как общая мировая механика. Строгий `--protocol` review требует
  чистой закоммиченной ревизии: до коммита он честно возвращал ошибку
  `completed comparison is not bound to a clean committed Rust revision`.
  В `docs/tasks/status/agy.json` записи `ENTITIES` нет — она не выдумывалась.
  Отметка `agent_session.py start agy` не ставилась: ветка
  `agents/entities-a01` не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять этот SHA и выполнить C02:
  `python3 tools/oracle/entities_corpus.py --live --write`,
  `python3 tools/oracle/entities_corpus.py`,
  `python3 tools/parity/run.py entities --strict`,
  `python3 tools/parity/verify_report.py artifacts/parity/entities/run-*/report.json --protocol`,
  `python3 tools/check.py` и `cargo build --workspace --all-targets --locked --offline`.
## FLUIDS-001-A02 — bounded fluid runtime и подключение к viewer (эта сессия)

- Задача: `FLUIDS-001-A02`. Worktree `/home/andrew/173st/fluids-a02`, ветка
  `agents/fluids-a02`, модель Hy4 flash Free (opencode), без делегирования.
  Родительская ревизия `02c5583` (FLUIDS-001-C01 и A01 приняты в
  `codex/verification`). Чужие worktree, refs, fixtures, oracle/runner и
  статусы не трогались.
- SHA коммита с кодом: `ae3bc0a89727de5961410632e1bc79db749f5089`
  (`FLUIDS-001-A02: bounded water/lava fluid runtime in viewer game loop`).
  Этот handoff с точным SHA записан следующим коммитом.
- Файлы: новый `crates/beta-viewer/src/fluid_runtime.rs` (типы
  `FluidRuntime`, `CapturedFluidSeedAction`, `FluidSeedResult`, 8 тестов),
  регистрация модуля в `crates/beta-viewer/src/lib.rs`, точечные правки
  `crates/beta-viewer/src/main.rs` (поле `App::fluid_runtime`, хелперы
  `fluid_step_cells` / `fluid_seed_cells` / `tick_fluid` / `publish_fluid_result`,
  конвертер принятого `CapturedSeedAction` в-fluid, 20 Hz цикл `frame`).
  Принятый `water_runtime.rs`, `water_schedule_probe.rs`, все водные/fluid
  фикстуры и тесты этого worktree не изменялись.
- Что делает viewer теперь: игровой цикл вызывает `FluidRuntime::step`, который
  передаёт снимок клеток и упорядоченную очередь в
  `beta_core::fluids::transition_fluid_ticks`; все правила перехода живут в
  чистом API, во вьюере их нет. Сохранены 20 Hz fixed step (`FLUID_TICK = 50
  ms`), три зафиксированные seed-операции (теперь с water id 8 и lava id 10,
  унаследованным от still-блока 9/11); вьюер не создаёт очередь по
  произвольному правилу.
  Задержки берутся из `beta_core::fluids::tick_delay`: 5 для воды, 30 для
  лавы; дубли запросов дают событие `Schedule`, но одну запись в очереди.
  Очередь поддерживается отсортированной по due time стабильной сортировкой и
  пересортировывается после шага, если обработанный пакет поставил более
  ранний due (иначе следующий вызов чистого API отверг бы очередь).
  `FluidCell::Unloaded` — явное состояние: seed-операции на нём дают
  `FluidError::UnloadedCell`, шаг не превращает его в редактируемую ячейку.
  Любая ошибка оставляет часы, очередь и события прежними; в кадре
  публикуются только изменённые клетки, а dirty-множество состоит из
  затронутых чанков (плюс соседние по краю для корректного fluid mesh, как в
  принятом water-пути). Изменяется только in-memory disposable scene; записи в
  сохранение или Prism-инстанс нет.
- Точные команды и результаты в этой worktree:
  - `cargo test --locked --offline -p beta-viewer --all-targets` → PASS:
    113 lib (из них 8 новых `fluid_runtime::tests`), 201 viewer binary
    (3 ignored) и все example-таргеты, 0 failures; прежние water-тесты
    (`native_flow_tick_changes_only_the_fluid_mesh_in_its_touched_chunk`,
    `extended_schedule_fixture_matches_complete_native_transcripts`,
    `captured_horizontal_edits_and_existing_due_times_match_native`,
    `block_edit_seed_hook_runs_only_the_two_captured_neighbor_orientations`)
    прошли без изменений.
  - `cargo test --locked --offline -p beta-core` → PASS: 226 lib-тестов,
    `fluids_tick_fixture` 6 PASS, `water_tick_fixture` 3 PASS, все
    integration/doc-тесты.
  - `python3 tools/parity/run.py water-tick --strict` → `pass`; отчёт
    `artifacts/parity/water-tick/run-bck02gmm/report.json`.
  - `python3 tools/parity/run.py water-schedule --strict` → `pass`; отчёт
    `artifacts/parity/water-schedule/run-mn57pwhu/report.json`.
  - `python3 tools/parity/run.py fluids-tick --strict` → `pass`; отчёт
    `artifacts/parity/fluids-tick/run-cnm2o2bb/report.json`.
  - `cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets
    -- -D warnings` → PASS, exit 0.
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - `python3 tools/check.py` намеренно не запускался: полную приёмку делает
    Codex в C02.
- Фокусные тесты viewer: lava delay 30 против water delay 5 и event-пары
  `Schedule`; порядок due и стабильный порядок равных due; consumption всего
  due-пакета и восстановление порядка после более раннего reschedule;
  явный `Unloaded` и атомарность seed; dirty-scope через
  `Scene::fluid_mesh_chunks` — текучий блок меняет меш только в чанке (0,0),
  меш чанка (1,0) побайтно неизменён. Юнит-тесты не являются доказательством
  игровой интеграции или визуального паритета.
- Ограничения: нет persistence отложенных тиков и world data (TICKS-001 /
  SAVE-001), нет записи в исходное сохранение или Prism. Нет никакого
  visual/GPU-утверждения: card не проверяла пиксели, буферы и FPS; лава не
  имеет принятой геометрии/drip, fluid mesh в `beta-view` по-прежнему строится
  только для id 8/9. Нет general neighbor seeding: три seed-операции и
  горизонтальный water-edit хук остаются теми же зафиксированными C01-случаями,
  произвольные соседи и мировая загрузка не выводятся. RNG во вьюере —
  фиксированный синтетический seed 0, не мировой random tick. Снимок клеток
  вокруг due-пакета ограничен 5×4×5, как в принятом water-пути. Отметка
  `agent_session.py start` не ставилась: ветка `agents/fluids-a02` не совпадает
  с ожидаемой `agy/development`. Записи `FLUIDS-001` в
  `docs/tasks/status/agy.json` нет и не выдумывалась.
- Следующий шаг: Codex C02 принять `ae3bc0a89727de5961410632e1bc79db749f5089`,
  выполнить полный набор приёмки карточки (saved/live corpus, unit-тесты,
  `fluids --strict`, `water-tick`, `water-schedule`, `fluids-tick`, clippy, fmt,
  `tools/check.py`), подтвердить на интеграционной ревизии, что текучий блок
  меняет fluid mesh только в затронутом чанке, затем перенести в main.

## CRAFTS-001-A01 — полный реестр рецептов и интеграция (эта сессия)

- Задача: `CRAFTS-001-A01` (по назначению координатора в этом worktree входит
  также объём карточки A02: зонд и подключение к экранам). Worktree
  `/home/andrew/173st/crafts-a01`, ветка `agents/crafts-a01`, модель Hy4 flash
  Free (opencode), без делегирования. Итоговая ревизия — коммит с этим разделом;
  точный SHA выводится Git после коммита и сообщается координатору в отчёте.
  Родительский рубеж — `8a499b9` (CRAFTS-001-C01, принятый нативный oracle).
- Прочитаны полностью `docs/tasks/CRAFTS-001.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`, затем `tests/fixtures/crafting_registry/provenance.md`,
  `audit.json`, `tools/oracle/crafting_registry_check.py` и оба замороженных TSV.
  Фикстуры `native.tsv` (SHA `fd43f114…c47c49`) и `limits.tsv`
  (SHA `8af15e37…c09c3b63`) не изменялись.
- Файлы: новый `crates/beta-core/src/crafting.rs` (таблица на 151 рецепт,
  compiled-in из C01 TSV, unified matcher), новые unit-тесты в нём же;
  `crates/beta-core/src/basic_crafting.rs` и `table_crafting.rs` сохраняют
  публичные `Stack`/`result` и делегируют unified matcher; `items.rs`
  дополнен 26 ID из `limits.tsv` (23,25,27,28,29,33,37,38,39,40,44,46,51,53,
  65,66,67,69,70,76,77,84,85,86,91,96; все count limit 64, damage limit 0),
  плюс `44 => 3` в `max_stack_data` — это не догадка, а нативный результат
  `4:1:-1 ×3 → 44:3:3` из закреплённого реестра; `lib.rs` регистрирует модуль.
  Новый детерминированный зонд `crates/beta-core/examples/crafting_registry_probe.rs`.
  `inventory_screen.rs` и `crafting_table_screen.rs` теперь получают результат
  из unified matcher; semantics result-click и return_cursor сохранены.
  Раздел в этом handoff. Ни `tools/*`, ни fixtures, ни чужие worktree не тронуты.
- Нативная семантика: порядок реестра и FIRST match (120 shaped, затем 31
  shapeless); для shaped — все трансляции в сетке 2×2/3×3 и горизонтальное
  зеркало, пустые ячейки шаблона требуют пустых слотов, лишний предмет ломает
  совпадение; для shapeless — мультимножество с равным числом элементов;
  `damage == -1` — wildcard; `count` ингредиента при совпадении игнорируется;
  результат — точные `id/count/damage`. Встроенная таблица проверяется
  unit-тестом построчно против `include_str!` C01 TSV (151/120/31, 642
  ингредиента, 204 wildcard, 143 ID).
- Покрытие: **151 рецепт** вместо прежних 96, то есть **+55 ранее непокрытых**;
  каждый из 151 рецептов имеет положительный case в зонде и номерной тест.
- Зонд читает тот же C01 TSV со stdin (в `C02` следует подавать байтовую копию
  `native.tsv` как `input.tsv`, SHA `fd43f114…c47c49`), строго проверяет header,
  JAR hash, все 10 class-hash строк, 151 row, канонические поля и summary
  (151/120/31/642/204/143), а при любой ошибке ничего не пишет в stdout
  (exit 2, диагностика в stderr). Вывод самописывающий: шапка
  `#CRAFTING_REGISTRY_PROBE\t1\t<native sha>\t<case count>`, строка заголовка
  `#case\tvariant\twidth\theight\tcells\tresult_id\tresult_count\tresult_damage`
  и 683 строки вида `<index>\t<variant>\t<w>\t<h>\t<id:count:damage,...|->\t<id|->\t<count|->\t<damage|->`.
  Варианты: `positive` 151, `count_one` 151, `wildcard_alt` 56, `extra_item` 129,
  `wrong_metadata` 122, `wrong_position` 74; 300 near-miss строки дают `-`.
  Каждая строка содержит точную сетку, чтобы Java-эталон C02 мог воспроизвести
  тот же `InventoryCrafting`.
- Точные команды и результаты в этом worktree:
  - `cargo test --locked --offline -p beta-core` → PASS: 226 lib-тестов,
    0 failures; все замороженные crafting-фикстуры (basic/table/armor/dye/wool/
    block_pack/shears/lapis) зелёны без изменений; 5 unit-тестов зонда PASS;
    integration/doc тесты PASS.
  - `cargo test --locked --offline -p beta-viewer --all-targets` → PASS:
    105 lib + 201 viewer (3 ignored) + все target-бинарники, 0 failures.
  - `cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings` → PASS.
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - `cargo run --locked --offline -q -p beta-core --example crafting_registry_probe < tests/fixtures/crafting_registry/native.tsv` →
    PASS: 683 детерминированные строки, шапка с SHA `fd43f114…c47c49`.
  - `python3 tools/check.py` намеренно НЕ запускался: полную приёмку делает
    координатор в C02.
- Что доказано: таблица Rust байтово-эквивалентна закреплённому нативному
  реестру (построчная сверка в тесте), unified matcher воспроизводит все 151
  положительных рецепта в 2×2 и где применимо в 3×3, wildcard и игнорирование
  count подтверждены отдельными тестами и вариантами зонда, а все прежние
  нативные фикстуры остались зелёными. Все 26 новых ID и их лимиты взяты
  только из `limits.tsv`; каждый из 151 результатов теперь строится как
  `ItemStack` (отдельный тест).
- Ограничения: это таблица рецептов и её lookup, а не полная механика крафта:
  нет плавки/топлива, прочности инструментов, голода, timing потребления,
  world/save записи и GUI pixel parity. Новые блочные ID (<256) имеют
  подтверждённые stack/damage limits, но не имеют верифицированных atlas tile
  в доступных фикстурах, поэтому их иконки по-прежнему не рисуются (stack
  существует и выдаётся корректно). Зонд проверен на Rust и на строгом парсинге;
  сравнение с Java ещё не выполнялось — C02 обязателен. В
  `docs/tasks/status/agy.json` записи `CRAFTS-001` нет; она не выдумывалась.
  Отметка `agent_session.py start agy` не ставилась: ветка `agents/crafts-a01`
  не совпадает с ожидаемой `agy/development`, чужую отметку не трогал.
- Следующий шаг: координатору принять этот SHA и выполнить C02:
  `python3 tools/oracle/crafting_registry_check.py`,
  `python3 tools/parity/run.py crafting --strict`,
  `cargo test --locked --offline -p beta-core`,
  `cargo run --locked --offline -p beta-core --example crafting_registry_probe < tests/fixtures/crafting_registry/input.tsv`
  (input.tsv = байтовая копия native.tsv) и `python3 tools/check.py`.

## FLUIDS-001-A01 — чистый fluid-переход и probe (эта сессия)

- Задача: `FLUIDS-001-A01`; ветка `agents/fluids-a01`, worktree
  `/home/andrew/173st/fluids-a01`. Модель Hy4 flash Free (opencode), без
  делегирования; чужие worktree и refs не трогались. Родительская ревизия
  `d176967` (FLUIDS-001-C01 уже принят в `codex/verification`).
- SHA коммита с кодом: `6cd38ff8767f0868acaac96f3a812477f9d331d6`
  (`FLUIDS-001-A01: pure water/lava fluid transition and strict native-corpus
  probe`). Текущий handoff с точным SHA зафиксирован следующим коммитом.
- Файлы: `crates/beta-core/src/fluids.rs` (новый публичный API и чистый
  переход), `crates/beta-core/src/lib.rs` (только `pub mod fluids;`),
  `crates/beta-core/examples/fluids_tick_probe.rs`,
  `crates/beta-core/tests/fluids_tick_fixture.rs`, этот handoff. Существующий
  `water.rs`, все `tests/fixtures/water_tick*/**`, `WaterTickOracle`,
  C01-оракул/фикстуры/runner, Cargo/lockfile и чужие статусы не менялись.
- Протокол: вход `case / meta(id,meta,dim,trigger,action) / seed / 100 cell /
  queue* / run / optional direct`; выход `result / events / queue_after /
  100 state / rng`. Probe читает только stdin, строго проверяет arity и
  decimal-форму, не печатает ничего до полного успеха (ошибка → stderr и
  exit 1). События `edit`, `schedule`, `neighbor`, `light`, `lightupdate`,
  `load` выводятся в точном нативном порядке; state — y descending, z/x
  ascending; rq-записи — по (due, sequence).
- Переход портирован с нативного байткода `om.a/c/f/h/j/k/l/m/b`, `nx.a/b/j`,
  `rp.h/c/e`, `fd.a/b/c/d/e/f/g/i/j/h`, `qy` и `lm.a/g`: направленные
  spread, decay, source formation (2 still + 2 stone), задержки `rp.e()`
  5 (вода) / 30 (лава), nether-ветвь, синхронизированная очередь с dedup по
  (x,y,z,id), lightupdate-пересчёт по высоте колонки, random-tick still-lava
  через Java LCG. Все правила выведены из замороженного C01-корпуса; новой
  формулы «от себя» не добавлено.
- Точные команды и результаты в этой worktree:
  - `python3 /tmp/opencode/compare_fluids.py` (сравнение каждого из 47
    step-входов с `_expected_bytes` из `fluids_tick_run.py`) →
    **47/47 byte-identical**, first mismatch `None`;
  - `python3 tools/parity/fluids_tick_run.py --timeout 180` → **pass**:
    `tick_count=47`, `mismatch_count=0`, `case_count=45`, source hashes до/после
    совпали, отчёт `artifacts/parity/fluids-tick/run-lzr0zzfw/report.json`;
  - `python3 tools/parity/run.py fluids-tick --strict` → **pass**, exit 0,
    47 тиков, 0 расхождений, отчёт
    `artifacts/parity/fluids-tick/run-uy0aq6ti/report.json`;
  - `cargo test --locked --offline -p beta-core --test fluids_tick_fixture -- --nocapture`
    → **6 PASS** (atomicity, negative coords, duplicate requests, unloaded,
    invalid limit/order, cell limit);
  - `cargo test --locked --offline -p beta-core` → **PASS**, включая
    `water_tick_fixture` 3 PASS, `water_flow_guard`, `water_movement_fixture`;
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - регрессия прежних контрактов: `python3 tools/parity/run.py water-tick
    --strict` → pass; `python3 tools/parity/run.py water-schedule --strict` →
    pass. Полный `tools/check.py` намеренно не запускался (его делает
    координатор на приёмке).
- Хеши замороженных фикстур после всех прогонов неизменны: `input.tsv`
  `098336336113c6ae584f82344a02671315566db4b5d08157aef9fce7574905f2`,
  `native.tsv` `0e20ae5f01a35b9e6cb3033e9674ba44b2c7b8180680d9db2368ad78e05f0165`,
  `audit.json` `9b331cfcfc371496def13f38db695aa9134d49eb243d00d64efde7278e3cecce`.
- Что совпало: 45 сцен / 47 шагов / все 1196 упорядоченных событий,
  полное состояние 100 клеток на шаг, очередь с due time, RNG-draws
  (lava-still-source 5 draws, lava-random-tick 3 draws), pending и
  boundary-load-события. Ни одна фикстура не ослаблена.
- Ограничения: переход описывает только замороженную bounded-сцену
  (<=256 клеток, <=64 тиков, 100-клеточный снимок, dimension 0/-1, id 8–11).
  Набор загруженных чанков в probe выводится из имени сцены (radius 0 только
  для трёх boundary-сцен), так как протокол входа не несёт явного loaded-set;
  это происхождение фикстуры, а не-general мир. Lightupdate-пересчёт
  калиброван по нативным `fd.h`-записям и не является полным световым
  движком. Persistent scheduled ticks, генерация/загрузка чанков, полный
  `fd.n()`, lava geometry/drop, viewer, GUI/pixel и multiplayer вне карточки.
  Юнит-тесты не являются доказательством игровой интеграции; приёмку делает
  Codex по конкретному SHA.
- `docs/tasks/status/agy.json`: записи `FLUIDS-001` нет, новая не выдумывалась.
- Следующий шаг: Codex C02 принять этот SHA и выполнить полный набор
  приёмки карточки; A02 в отдельном worktree обобщает
  `crates/beta-viewer/src/water_runtime.rs` в bounded fluid runtime с delay
  5/30 и 20 Hz.
## WORLDGEN-001-A01 — чистый Rust-генератор террейна и strict probe (эта сессия)

- Задача: `WORLDGEN-001-A01`; ветка `agents/worldgen-a01`, worktree `/home/andrew/173st/worldgen-a01`. Родительская ревизия `d1769677f8d32000a33da1fb22852956d8a0c094`. Коммит с кодом: `702dc21b51b91e65c66d4a895503b7d062aa41f1` (этот handoff записан следующим коммитом). Модель Hy4 flash Free (opencode), без делегирования и внешней помощи.
- Прочитаны полностью `docs/tasks/WORLDGEN-001.md`, `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/codex.md`, `docs/agent-readme.md`, `tests/fixtures/worldgen/provenance.md`, `tools/oracle/worldgen_corpus.py`, `tools/oracle/src/WorldGenOracle.java`, `tools/parity/worldgen_run.py`, `tests/fixtures/worldgen/summary.json`.
- Изменены только `crates/beta-core/src/noise.rs` (новый), `crates/beta-core/src/worldgen.rs` (новый), `crates/beta-core/src/lib.rs` (два `pub mod`), `crates/beta-core/examples/worldgen_probe.rs` (новый), `crates/beta-core/tests/worldgen.rs` (новый) и этот handoff. Оракул, fixtures, parity runner, viewer, `Cargo.toml`/lockfile, статусы и чужие worktree не трогались. `docs/tasks/status/agy.json` не обновлялся: записи `WORLDGEN` там нет, выдумывать её нельзя.
- Замороженный API: `WorldType::Normal`, `GeneratedChunk { blocks, metadata, height_map, biomes, temperature, rainfall, mixing }`, `generate_chunk(seed,cx,cz,kind) -> Result<GeneratedChunk,WorldGenError>`. Добавлен аддитивный `generate_chunk_detail`/`NativeNoise` для raw октав `yf.d/e/f/g/h`, нужных probe; подпись `generate_chunk` не изменена.
- Воспроизведены нативные семантики: Java RNG и порядок draw, wrapping i64 seed multiplication (9871/39811/543321), точный порядок f64-операций, удвоенные перестановки `am`/`cc`, **кэширование интерполяций по y-срезу в `am.a`** и необычный 2D-overload `uf.a` (амплитуда 0.5 не передаётся), chunk-seed `cx*341873128712 + cz*132897987541`, проходы terrain/surface/`sq` caves/`lm.c`, отрицательные и экстремальные координаты (вся арифметика i32 wrapping).
- Точные команды и результаты в этой worktree:
  - `cargo test --locked --offline -p beta-core` → **PASS**, 0 failed (в том числе `tests/worldgen.rs`: 3 PASS — все 30 native cases по всем массивам, экстремальные seed/координаты, form-factors);
  - `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings` → **PASS**;
  - `cargo fmt --all -- --check` → **PASS**;
  - `git diff --check` → **PASS**;
  - `./target/debug/examples/worldgen_probe < tests/fixtures/worldgen/input.tsv > /tmp/opencode/worldgen-rust.tsv` + `cmp /tmp/opencode/worldgen-rust.tsv tests/fixtures/worldgen/native.tsv` → **PASS, байт-в-байт**, 3 999 420 байт, 180 строк; SHA-256 обоих файлов `a6a5826901f3223e01b2ff3daabdc13151394bb7c7487595c7ad25bb291625c0`;
  - `python3 tools/parity/worldgen_run.py --input tests/fixtures/worldgen/input.tsv --strict` → **pass**, `mismatch_count=0`, `case_count=30`, отчёт `artifacts/parity/worldgen/run-ptf_c_8l/report.json` (дополнительная проверка совместимости с C02; `source_hashes_after == source_hashes`);
  - шесть отрицательных входов probe (нет финального LF, дубликат ID, неверная arity, запрещённый символ ID, неканоническое число, ошибка в последней строке) → exit 1, `stdout` 0 байт, диагностика только в stderr.
  - `python3 tools/check.py` **не запускался** по прямому указанию задачи; полную приёмку выполняет координатор.
- Что доказано: 30/30 кейсов замороженного корпуса (6 seed × 5 чанков) дают побайтово идентичный вывод probe — ID блоков, упакованные metadata, height map, `kd.r`-байты биомов, raw IEEE-754 биты temp/rain/mix и все октавные массивы. Strict runner C02 тоже сообщает `pass` с нулём расхождений. Это доказательство посредством зафиксированного нативного кадра, а не unit-тестов.
- Ограничения: только normal world (`rh`/`yf`) и только earthquake terrain/Surface/caves/height-map; нет population, руд, деревьев, структур, сущностей, сохранения, потоковой загрузки, Nether/flat/large biomes, динамического света и viewer-интеграции. Поле `biomes` — низкий байт нативного `kd.r` (grass color); в этом корпусе он равен 49 для всех встреченных биомов, семантические ID биомов не выводятся. Поведение вне 30 зафиксированных кейсов (особенно генерация пещер на произвольных seed) нативом не проверялось. Отметка сессии `agent_session.py start agy` отклонена как не соответствующая роли для назначенной ветки `agents/worldgen-a01`; чужие отметки не трогались.
- Следующий шаг: Codex C02/C03 взять точный SHA `702dc21b51b91e65c66d4a895503b7d062aa41f1` (implementation) или HEAD с этим handoff, повторить strict-команды карточки и интегрировать; POPULATE-001 начинать только после принятого WORLDGEN-001-C03.

# Отчёт Gemini / agy

## FLUID-001-A01 — follow-up required

Codex review found that the initial implementation does not match the C01 fixture: water-above has native side-only geometry (24 vertices), solid cardinal neighbors hide their shared face, and the emitted UV words differ from native. A01 remains pending. The repair must compare every ordered vertex and all eight native words across all 44 rows in `tests/fixtures/fluid/` before acceptance. A02 has not started.

### GAME-ORACLE-001-A01 follow-up — ray near-tie squared distance

- Codex review report `artifacts/parity/geometry/run-346l03ct/report.json` identified a concrete mismatch from custom input `/tmp/173st-ray-neartie.tsv`: for a box with X extent `[0, 1e-6]` and a reversed ray from X=`1e6` to `-1e6`, Rust selected face 4 / X=0 while native selected face 5 / X=`3eb0c70000000000`. The bytecode path is `eq.a(bt,bt)` → `bt.d(bt)`, which compares squared distance; the prior `start.length_to(position)` performed an extra MathHelper f32-narrowed square root, collapsing distinct distances into a false tie.
- Fixed `Aabb::ray_intersect` to compare `Vec3::distance_squared` and retain strict `<` update. Added a regression test for this reversed ray on thin boxes along X, Y, and Z (expected faces 5, 1, 3).
- Verification: `cargo test --locked --offline -p beta-core geometry::tests::` → 5 PASS; custom probe output exactly matches report native row; full 6278-row fixture is byte-identical; workspace clippy `-D warnings`, all-target tests, fmt and `git diff --check` pass.
- Only `geometry.rs`, this handoff and own agy status changed. Native oracle/fixtures and shared runner were not modified.

## GAME-ORACLE-001-A02 — strict geometry_probe

- Добавлен `crates/beta-core/examples/geometry_probe.rs` как thin adapter ко всем 22 операциям замороженного протокола: 6-аргументный box/vector формы, clip по трём осям, ray, distance и intermediate методы. Float параметры принимаются как ровно 16 lowercase hex digits и проверяются на finite и абсолютный диапазон `<= 30,000,000`; ID, exact arity, уникальность, ASCII, обязательный final LF, отсутствие blank rows и лимиты `100000` rows / `32 MiB` строгие. Результаты накапливаются до полного успешного разбора, ошибки идут только в stderr с ненулевым exit.
- Unit tests byte-for-byte сверяют все 6278 строк C01 `input.tsv`/`reference.tsv`; остальные cases проверяют все shapes/raw-bit output, malformed и позднюю ошибку без partial stdout, nonfinite/uppercase/out-of-range args, duplicates, final LF, IDs, row/byte limits. Native corpus не выявил расхождений в `geometry.rs`; его не менял.
- Изменены только `crates/beta-core/examples/geometry_probe.rs`, собственные `docs/tasks/status/agy.json` и этот handoff. C01 oracle/fixtures/audit, shared contract, runner, зависимости и соседний worktree не менялись.
- Проверки: `cargo test --locked --offline -p beta-core --example geometry_probe` → 4 PASS; `cargo run --quiet --locked --offline -p beta-core --example geometry_probe < tests/fixtures/geometry/input.tsv > /tmp/agy-geometry-probe.tsv` + `cmp ... tests/fixtures/geometry/reference.tsv` → exact byte match; invalid late-error subprocess → failure/empty stdout/stderr diagnostic; `python3 -m unittest tests.python.test_geometry_corpus -v` → 2 PASS; workspace `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`, `cargo test --all-targets --locked --offline`, fmt, JSON parse and `git diff --check` → PASS.
- C01 confirms native method parity only for this geometry corpus/JAR; this is not player simulation, loaded-world parity, or full game behavior. Next step: Codex C02 runner and saved-review integration.
- Model ID: **gpt-6-luna low** по назначению задачи; дополнительных агентов, ручных заимствований и зависимостей нет; token/cost telemetry недоступна.

## GAME-ORACLE-001-A01 — beta_core::geometry

- Реализован `crates/beta-core/src/geometry.rs` с `Axis`, `Vec3`, `Aabb` и `RayHit`, модуль экспортирован в `lib.rs`. API повторяет зафиксированные методы `eq`, `bt` и `vf`; новых dependencies и заимствованного кода нет.
- Сохранены детали bytecode: AABB factory хранит min/max как передано, а `Vec3::new` канонизирует `-0.0` в `+0.0`; pooled vector arithmetic сохраняет сырые знаки нуля. Length, distance и normalize используют `sqrt_f64_to_f32` и возвращают narrowed значение обратно как f64; normalize threshold — `1e-4`. Intermediate checks axis delta squared `< 1.0000000116860974E-7`, принимает fraction `[0,1]`. AABB clip использует строгий overlap на двух остальных осях, touching на axis разрешён. Raycast проверяет faces в порядке `4,5,0,1,2,3`, применяет strict closest-distance update, что сохраняет native tie face.
- Unit tests покрывают signed zero constructors, vector operations and sqrt narrowing, normalize/intermediate threshold neighbors, box sweep/expand/offset/clip/contact/intersection/containment/average, все шесть ray faces, edge tie, start-inside и miss.
- Изменены только `crates/beta-core/src/geometry.rs`, регистрация в `crates/beta-core/src/lib.rs`, собственные `docs/tasks/status/agy.json` и этот handoff. Общий API/protocol, C01 oracle/fixture, A02 probe, runner, зависимости и соседний worktree не менялись.
- Проверки: `cargo test --locked --offline -p beta-core geometry::tests::` → 4 PASS; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` → PASS; `cargo test --all-targets --locked --offline` → PASS (51 core library, 35 examples, 5 beta-view, 5 beta-viewer loader, 1 viewer binary); `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
- Ограничение: C01 fixture и probe runner ещё не доступны, поэтому native differential parity не заявляется. Следующий шаг — после C01 fixture реализовать GAME-ORACLE-001-A02 в отдельном разрешённом файле `geometry_probe.rs`.
- Model ID: **gpt-6-luna low** по назначению задачи; дополнительных агентов, ручных заимствований и внешних зависимостей нет; token/cost telemetry недоступна.

## WORLD-LOAD-001-A01 — typed read-only loader

- Добавлен `beta_core::world` с `WorldLimits`, `WorldMetadata`, `LoadedChunk`, `WorldError`, `load_level_gzip` и `load_chunk_nbt`. Для level gzip повторно используется bounded `region::decompress(1, ...)`; эффективный decoded cap — минимум `max_level_decompressed_bytes` и `nbt.max_total_payload`, compressed cap проверяется до декодирования.
- Metadata читает только точные native scalar-типы; absent scalar defaults — 0/false/empty string, `Player` сохраняется полным `Tag::Compound`, dimension берётся из `Player.Dimension` с default 0. Boolean соответствует native policy `TAG_Byte != 0`. Ошибки malformed gzip/NBT, missing/wrong type, лимитов, chunk coordinates и массива явные.
- Chunk требует `Level`, `xPos/zPos` и все пять массивов контрактных размеров; signed NBT bytes преобразуются побитово в `u8` представление массива. Optional `LastUpdate/TerrainPopulated` используют defaults; absent lists становятся пустыми, nonempty lists требуют compounds. И root `NamedTag`, и точные decompressed/input NBT bytes остаются в результатах; unknown поля и list declarations сохраняются без записи обратно. Core не обращается к FS и не создаёт игровых объектов.
- Изменены: `crates/beta-core/src/world.rs`, экспорт в `lib.rs`, видимость существующего decoder как `pub(crate)` в `region.rs`, собственный `docs/tasks/status/agy.json` и этот handoff. Новых dependencies нет.
- Проверки: `cargo test --locked --offline -p beta-core world::tests::` → 4 PASS (metadata defaults/types, signed byte conversion, все пять lengths, coordinates, lists/unknown fields/raw player retention, gzip corruption/truncation и compressed/decompressed/NBT caps); `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` → PASS; `python3 tools/check.py` → 64 Python tests и fmt/check/clippy, 40 library + 22 example tests, doc tests PASS; `git diff --check` → PASS.
- Model ID: **gpt-6-luna low**. Заимствований, ручной помощи, новых зависимостей и изменений oracle/runner/контракта нет; стоимость/токены недоступны. Live world parity не запускался (A02 ещё не реализован).

## WORLD-LOAD-001-A02 — headless world probe

- Добавлен `crates/beta-core/examples/world_probe.rs`. CLI принимает только `INPUT_COPY_DIR RETAINED_DIR`, проверяет обе точные markers, ровно пять обычных файлов snapshot, размерные границы, канонический output parent и непересечение каталогов до создания retained directory. Region basename вычисляется через floor division; ID, дубликаты, пять TSV полей и координатная грамматика проверяются строго. Symlink и существующий output/payload отвергаются.
- Level gzip и каждый slot обрабатываются по очереди; region bytes кешируются по basename, LoadedChunk не накапливаются. Выдаются поля в порядке контракта (21 для level, 17 для chunk); absent сохраняет координаты и имеет ровно 12 `-` полей. Хеши массивов берутся из typed `ChunkData`, unknown names сортируются после UTF-8 hex-кодирования, empty name кодируется `~`, пустой набор `-`. Сохраняются точные decompressed original NBT bytes в `<id>.nbt` через `create_new`; для absent payload не создаётся.
- Изменены только `crates/beta-core/examples/world_probe.rs`, `docs/tasks/status/agy.json`, этот handoff. Cargo dependencies, oracle, runner и общий contract не менялись.
- Проверки: `cargo test --locked --offline -p beta-core --example world_probe` → 4 synthetic tests PASS; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` → PASS; `python3 tools/check.py` → 64 Python tests, fmt/check/clippy, 40 library + 26 example tests, doc tests PASS; `git diff --check` → PASS.
- CLI subprocess обработал C01 `live.tsv`: 749 rows, 704 present и 44 absent; каждый output row имел ожидаемое число полей. Полный stdout byte-identical к сохранённому C01 `native.stdout.tsv`. Отдельная ошибка basename вернула exit 1, пустой stdout и stderr diagnostic. Это прямая сверка с C01 native output; `python3 tools/parity/run.py world --strict` и C03 report review остаются приёмкой Codex.
- Model ID: **gpt-6-luna low**. Сессия A02 завершена; следующая работа — Codex C02 runner/review и C03 full package acceptance.

## REGION-001-A01 — read-only Rust McRegion reader

- Реализован borrowed `beta_core::region::RegionFile`: проверяет выравнивание и заголовок, все location records, длины, границы и перекрытия до выдачи reader. Добавлены metadata записей, ошибки для локальных x/z вне диапазона, `region_coord/local_coord` для отрицательных координат и границ i32.
- Реализована bounded распаковка gzip (несколько members и допустимый trailing garbage по C01) и zlib. Ограничен суммарный распакованный output; ошибки потоков и неподдерживаемые compression IDs различаются. Регион не копируется целиком и входные bytes не изменяются.
- Синтетические тесты покрывают zlib NBT payload/metadata, gzip multiple members + trailing bytes, malformed header/location/length, overlap, unsupported compression, decompression failure, output cap и координатные границы. Prism save, JAR и внешние artifacts не открывались и не менялись; live parity не заявляется.
- Изменены: `crates/beta-core/src/region.rs`, `crates/beta-core/src/lib.rs`, `docs/tasks/status/agy.json`, этот handoff.
- Проверки: `cargo test --all-targets --locked --offline` → 30 library + 18 example tests PASS; `python3 tools/check.py` → 51 Python tests, fmt/check/clippy/workspace tests/doc tests PASS; `git diff --check` → PASS.
- Model ID: **gpt-6-luna low**. Заимствований нет; контракт C01 использован как входные требования. Стоимость/токены недоступны.

### A01 follow-up — stream completion regressions

- Follow-up проверка воспроизвела: flate2 read zlib decoder принимал пустой input как пустой успешный output. Zlib reader заменён на bounded `Decompress` loop, который требует `Status::StreamEnd`; incomplete/truncated streams и checksum errors дают `Decompression`, bytes после полного stream остаются допустимы по C01.
- Gzip member detection исправлена для случая, когда первый byte следующего `1f 8b` magic остаётся последним byte внутреннего 8192-byte BufReader buffer: теперь проверяется следующий byte и reader восстанавливается на точном начале member.
- Regression test перебирает все усечения валидных gzip/zlib streams (включая удаление 1–4 последних trailer bytes), повреждает каждый байт gzip (CRC32 + ISIZE) и zlib (Adler32) trailers, проверяет пустые inputs, допустимый zlib trailing garbage и concatenated gzip member с границей ровно 8191 bytes.
- Проверки: `cargo test --locked --offline -p beta-core region::tests::` → 8 PASS; `python3 tools/check.py` → 51 Python tests, fmt/check/clippy, 33 library + 22 example tests и doc tests PASS; `git diff --check` → PASS.
- Внешние файлы, сохранение Prism, JAR, oracle/runner и общий контракт не трогались. Model ID: **gpt-6-luna low**; заимствований нет, стоимость/токены недоступны.

### A01 follow-up — repeated gzip boundaries and large zlib output

- Удалён промежуточный `BufReader` и пересчёт относительных Cursor offsets: `Cursor<&[u8]>` напрямую реализует `BufRead`, поэтому каждый concatenated gzip member читается с текущего абсолютного offset, включая trailing garbage policy.
- Zlib low-level loop использует `FlushDecompress::None` с bounded output chunks и завершается только на `Status::StreamEnd`; no-progress/error отвергает незавершённый stream. Это поддерживает valid output больше 8192 байт.
- Добавлены regression cases: три gzip members, первые два encoded ровно в 8191 byte; 25,000-byte zlib output с точным output limit и limit+1; trailing gzip `0x1f` (garbage accepted) и incomplete magic `0x1f 0x8b` (decompression error). Ранее добавленные exhaustive truncation/checksum случаи остаются включены.
- Проверки: `cargo test --locked --offline -p beta-core region::tests::` → 10 PASS; `python3 tools/check.py` → 51 Python tests, fmt/check/clippy, 35 library + 22 example tests, doc tests PASS; `git diff --check` → PASS.
- Изменены только `region.rs`, собственный agy status и handoff. Model ID: **gpt-6-luna low**; зависимости, oracle, runner, общий контракт, save/JAR не изменялись.

### A01 follow-up — native gzip partial-header behavior

- Учтено фактическое наблюдение Codex original `qj`: после успешного member trailing `0x1f 0x8b` без полного header также игнорируется; полный следующий header с truncation/corrupt body или trailer остаётся ошибкой.
- `GzDecoder::new` eagerly парсит header. Когда `header()` отсутствует, первый member даёт `Decompression`, а после валидного member хвост трактуется как garbage; при полном header `read_bounded` читает body/trailer и сохраняет отказ при checksum/EOF errors.
- Добавлены tests на empty/invalid/partial first headers, trailing partial magic после valid member, full-header truncated и corrupt second-member trailer; все прежние gzip/zlib regression cases остаются.
- Проверки: `cargo test --locked --offline -p beta-core region::tests::` → 11 PASS; `cargo fmt --all -- --check` → PASS; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` → PASS; `cargo test --all-targets --locked --offline` → 36 library + 22 example tests PASS.
- Model ID: **gpt-6-luna low**. Только `region.rs` и собственные status/handoff; dependency/oracle/runner/contract/save/JAR не менялись.

## REGION-001-A02 — Rust region probe

- Добавлен `crates/beta-core/examples/region_probe.rs`. CLI принимает только `INPUT_COPY_DIR PAYLOAD_DIR`, требует обычный `.region-input-copy` marker, разделяет input/payload каталоги и читает только regular region files непосредственно в canonical input directory. TSV проверяет число полей, уникальный ASCII case ID, координаты i32 и точное имя региона `r.<floor(x/32)>.<floor(z/32)>.mcr`; запрещает абсолютные/traversal пути и symlink region files.
- Для каждой строки сохраняется порядок и печатается `present|absent` с timestamp/compression/length/SHA-256; каждый present NBT payload создаётся через `create_new`, absent файл не создаёт. Диагностика CLI идёт только в stderr с ненулевым кодом.
- Тесты probe покрывают правильный TSV, present/absent, payload hash/bytes, bad IDs/paths/coordinate syntax/range, duplicate ID, marker/dir guards, запрет перезаписи и повторяемость на неизменном синтетическом input. Live save/JAR parity не запускались; Codex C02 runner ещё не интегрирован. Все тесты выполнялись на созданных временных копиях.
- Изменены: `crates/beta-core/examples/region_probe.rs`, `docs/tasks/status/agy.json`, этот handoff.
- Проверки: `cargo test --locked --offline -p beta-core --example region_probe` → 4 PASS; `cargo test --all-targets --locked --offline` → 30 library + 22 example tests PASS; `python3 tools/check.py` → 51 Python tests и fmt/check/clippy/workspace/doc PASS.
- CLI smoke на синтетической copied input: валидный present/absent stdin → exit 0, точные 2 строки TSV в порядке входа, stderr пуст; неправильное имя/путь → exit 1, stdout пуст, diagnostics stderr. Повторный запуск с отдельной payload directory дал тот же stdout и байты payload; input не изменился.
- Model ID: **gpt-6-luna low**. Заимствований нет. Сохранение Prism, JAR и C02/C03 ветка не трогались. Стоимость/токены недоступны.

## NBT-001 — приёмка в main и завершение очереди agy

- Прочитаны закоммиченные контракт, статус C03 и handoff Codex. Приёмка находится
  в `main`: `2930029a3603632673586c90c653d4a1e370f1dc`; исправление NBT verifier
  включено отдельным коммитом `93ed4fe8356d9c30cfa9013bca111d61e75f0ebf`.
- `python3 tools/agent_session.py start agy` → сессия занята в `agy/development`.
- `git merge-base --is-ancestor HEAD main` → exit 0 перед синхронизацией.
  `git merge --ff-only main` → успешно, `541d719..2930029`.
- `git diff --exit-code main HEAD` → exit 0 после fast-forward;
  `git status --short --branch` → чистая `agy/development`.
- `python3 tools/tasks.py next agy` и `python3 tools/tasks.py next codex`
  → обе очереди `complete`, exit 3; оба snapshot равны `2930029`.
- По независимому handoff Codex: NBT 5250/5250, 86 protocol/wire/safety executions,
  пять synthetic mutations и прежние группы прошли на чистой ревизии `93ed4fe`.
  Тестовые наборы в этой сессии синхронизации повторно не запускались.
  Ранее записанное ниже ограничение NBT `verify_report.py --protocol` устранено.
- Область приёмки и отдельные проверки IntArray/native differences закреплены
  в `docs/tasks/NBT-001.md`. Карточек REGION-001 в `docs/tasks/queue.json` нет;
  следующий шаг — новый контракт и карточки от интегратора.
- Единственный собственный изменённый файл — `docs/handoffs/agy.md`; итоговый
  коммит содержит этот раздел. `git diff --check` → PASS.
- Исполнитель синхронизации — Codex в роли agy; точный model ID и метрики затрат
  недоступны. Пользователь сообщил SHA приёмки, проверенный через Git.
  Дополнительные агенты, заимствования и изменения Rust отсутствуют.

## NBT-001-A01 — Rust reader/writer

### Результат
- Реализован `beta_core::nbt` в `crates/beta-core/src/nbt.rs`, экспортирован из `lib.rs`.
- Поддержаны все wire-типы 0–11, именованный корень, big-endian числа, вложенные списки и compound, массивы, сохранение IEEE-754 битов и детерминированная запись.
- Modified UTF-8 кодирует NUL как `C0 80`, кодирует supplementary code points через UTF-16 surrogate pair и принимает также однобайтовый NUL, который допускает `DataInput.readUTF`. Одиночный surrogate отклоняется, так как `String` Rust не может его представить.
- Лимиты по умолчанию: глубина 512, строка 65535 encoded bytes, суммарно 2 000 000 элементов, полный payload 64 MiB. Проверки размера payload выполняются до накопления writer output; длина строки проверяется до временного выделения encoded буфера; reader проверяет длины до выделения коллекций.
- NBT C03 live-run 5200 cases выявил несоответствие в compound writer: оригинальный `nu` использует `java.util.HashMap` и пишет элементы в порядке `values()` iterator. Reader Rust ранее отвергал duplicate names.
- `javap -private -c ... nu` подтвердил HashMap storage/iteration; прямой вызов NbtOracle на duplicate-name compound показал `HashMap.put` semantics: duplicate принимается, последнее значение заменяет предыдущее.
- Reader теперь применяет last-value-wins, writer моделирует Java `String.hashCode`, HashMap capacity/resize, bucket iteration order и дубли. Изменение остаётся внутри NBT-001-A01.
- `Tag::Float/Double` при чтении сохраняют raw bits; writer повторяет `DataOutput.writeFloat/writeDouble` и canonicalizes noncanonical NaN payload в Java quiet-NaN bit pattern.

### Изменённые файлы
- `crates/beta-core/src/nbt.rs`
- `crates/beta-core/src/lib.rs`
- `docs/tasks/status/agy.json`
- `docs/handoffs/agy.md`

### Проверки
- `cargo test --all-targets --locked --offline` → 38 тестов пройдены (24 library, 5 `chunk_probe`, 5 `rng_extended_probe`, 4 `rng_probe`).
- `python3 tools/check.py` → 37 Python tests; fmt, cargo check, clippy `-D warnings`, workspace tests и doc tests прошли.
- `git diff --check` → без ошибок.
- Первое live-сравнение после получения Codex C01/C02 запущено на чистом SHA `9db415e` (merge snapshot C02 + agy `c325bff`): `python3 tools/parity/run.py nbt --strict` → FAIL, 5200/5200 mismatches; отчёт `artifacts/parity/nbt/run-znl4a74r/report.json`. Сырые Java/Rust выходы и первый mismatch сохранены; comparator/oracle не менялись.
- После HashMap исправления на `e8cc558` parity ещё FAIL: 473/5200; первый mismatch — noncanonical NaN payload. После Java DataOutput NaN normalization final live run на чистом SHA `099f3e5` прошёл: `python3 tools/parity/run.py nbt --strict` → PASS, 5200/5200, mismatch 0, `rust_dirty=false`; отчёт `artifacts/parity/nbt/run-9pmeibzy/report.json`.
- `cargo test --all-targets --locked --offline` → 43 tests PASS; `python3 tools/check.py` → 37 Python tests и все Rust quality checks PASS.
- `python3 tools/parity/run.py rng --strict` → PASS; `python3 tools/parity/run.py rng-extended --strict` → PASS; `python3 tools/parity/run.py chunk --strict` → PASS.
- Четыре записи `tests/fixtures/nbt/invalid.tsv` запускались отдельно против Rust `nbt_probe` и original `NbtOracle`: оба процесса отвергли все четыре; stdout Rust пустой, ошибки в stderr.
- `compare_outputs` обнаружил 5 синтетических изменений скопированного Rust output: endian, length, tag type, modified UTF-8 и payload. Сводка: `artifacts/parity/nbt/run-9pmeibzy/synthetic-mutations.json`; это sensitivity check, не дополнительный live parity.
- `python3 tools/parity/verify_report.py artifacts/parity/nbt/run-9pmeibzy/report.json --protocol` не поддерживает NBT: пытается разбирать NBT fixture как RNG и завершается `RunError: fixture line 1: invalid fields/ID`. Invalid checks выше выполнены отдельным subprocess driver. Codex C03 должен добавить/выполнить NBT protocol verification; его файлы здесь не менялись.

### Следующий шаг
- A01 исправлен и возвращён в `done`; Rust-side карточки NBT-001 роли agy завершены. Следующий шаг — Codex C03 на зафиксированном snapshot этой ветки.

## NBT-001-A02 — Rust NBT probe

### Результат
- Добавлен `crates/beta-core/examples/nbt_probe.rs` по уже закоммиченному C02 runner protocol: input `case_id<TAB>hex_bytes`; output `case_id<TAB>0<TAB>round_trip_hex<TAB>consumed_bytes`.
- Probe разбирает named root библиотечным reader, повторно записывает дерево writer-ом и выдаёт точные байты плюс consumed length. `encode:` не добавлен: этот режим не нужен C02 и его контракт требовал согласования с C01.
- Проверяются формат TSV/hex, уникальные ASCII ID, пустые/комментарии, ограничения на число случаев и объём входных payload; ошибки завершают CLI с кодом 1 и диагностикой только в stderr.

### Изменённые файлы
- `crates/beta-core/examples/nbt_probe.rs`
- `docs/tasks/status/agy.json`
- `docs/handoffs/agy.md`

### Проверки
- `cargo test --all-targets --locked --offline` до исправления A01 → 42 теста пройдены; после исправления → 43 PASS (25 library, 5 `chunk_probe`, 4 `nbt_probe`, 5 `rng_extended_probe`, 4 `rng_probe`).
- `python3 tools/check.py` → 37 Python tests; fmt, cargo check, clippy `-D warnings`, workspace tests и doc tests прошли.
- `python3 -c '…subprocess…'` запускал `cargo run --quiet --locked --offline -p beta-core --example nbt_probe`: валидный root дал точный stdout `smoke<TAB>0<TAB>0a000000<TAB>4<LF>`; неверный root завершился кодом 1 с пустым stdout и ошибкой в stderr.
- `git diff --check` → без ошибок.
- C01/C02 snapshot `07726cfa3913a4a565d8a47623f59b34bb17ae5d` получен обычным merge. Первые parity mismatches обнаружили A01 расхождения в HashMap ordering и NaN normalization; обе поправки включены в чистую ревизию `099f3e5`, на которой 5200/5200 совпали.

### Следующий шаг
- Статусы обеих agy карточек NBT-001 выставлены `done`; следующую задачу выбирает очередь. Для NBT parity нужен закоммиченный Codex C01/C02 и интеграция обеих сторон.

## Метаданные
- **Model ID:** Gemini 3.8 Flash (High) via Antigravity
- **Заимствования:** Нет (реализация контейнера чанка и probe по контракту CHUNK-001)
- **Ручная помощь:** Нет
- **Внешние зависимости:** Не добавлялись

---

## Задачи RNG-001 и RNG-002
- **RNG-001-A01, RNG-001-A02:** Выполнены (`done`), приняты в `main`.
- **RNG-002-A01, RNG-002-A02:** Выполнены (`done`), приняты в `main`.

---

## Задача: CHUNK-001-A01 — Rust API данных чанка

### Статус
Выполнена (`done`).

### Изменённые файлы
- `crates/beta-core/src/chunk.rs`:
  - `BlockData { id, metadata, block_light, sky_light }` (Clone/Copy/Debug/PartialEq/Eq/Default);
  - `ChunkError { InvalidCoordinate, InvalidNibble, InvalidLength }` (Display/Error);
  - `split_block_coord(value: i32) -> (i32, u8)` — арифметика floor(value / 16) и remainder 0..=15, проверены граничные значения включая `i32::MIN` и `i32::MAX`;
  - `block_index(x: u8, y: u8, z: u8) -> Result<usize, ChunkError>` — формула `y + z * 128 + x * 2048`, строгая проверка диапазонов x < 16, y < 128, z < 16;
  - `ChunkData`:
    - `new()` — нулевая инициализация 4 массивов (`blocks` 32768 байт, `data`, `block_light`, `sky_light` по 16384 байта);
    - `Default` — через `new()`;
    - `from_raw(...)` — валидация точных длин всех 4 массивов;
    - `get(x, y, z)` — чтение блоков и упаковка nibble (чётный индекс — младшие 4 бита, нечётный — старшие 4 бита);
    - `set(x, y, z, value)` — атомарная запись: проверка координат первично, проверка nibble `<= 15` вторично; при любой ошибке ни один байт не изменяется;
    - `raw_arrays()` — доступ к сырым срезам байтов.
  - Написаны модульные тесты: `test_split_block_coord_standard_and_bounds`, `test_block_index_computation`, `test_chunk_new_and_raw_arrays`, `test_from_raw_lengths`, `test_nibble_packing_and_neighbor_isolation` (сверка сырого байта 0xC3 / 195 с Java-эталоном), `test_set_atomic_on_error`.
- `crates/beta-core/src/lib.rs` — экспорт `pub mod chunk;`.
- `docs/tasks/status/agy.json` — отметка `CHUNK-001-A01` в состоянии `done`.

### Проверки
- `cargo test --all-targets --locked --offline` → 26 тестов Rust пройдены успешно (17 в `lib.rs`, 5 в `rng_extended_probe`, 4 в `rng_probe`).
- `python3 tools/check.py` → 32 Python-теста, `cargo fmt`, `cargo clippy -D warnings`, doc-тесты PASS.
- `python3 tools/parity/run.py rng --strict` → 96 записей совпадают с Java-эталоном.
- `python3 tools/parity/run.py rng-extended --strict` → 13227 записей совпадают с Java-эталоном.

---

## Задача: CHUNK-001-A02 — Rust probe данных чанка

### Статус
Выполнена (`done`).

### Изменённые файлы
- `crates/beta-core/examples/chunk_probe.rs`:
  - Реализован CLI probe по контракту `CHUNK-001`.
  - Читает TSV stdin (`case_id<TAB>operations`), где `operations` — список операций через `;`:
    - `coord:V`: `split_block_coord(V)` -> `chunk,local`;
    - `index:X:Y:Z`: вычисленный индекс `y + z*128 + x*2048` или `invalid_coordinate`;
    - `get:X:Y:Z`: `id,metadata,block_light,sky_light` или `invalid_coordinate`;
    - `set:X:Y:Z:ID:M:B:S`: `ok`, `invalid_coordinate` или `invalid_nibble` (проверка координат первична);
    - `byte:ARRAY:INDEX`: значение байта (0..255) из указанного массива (`blocks`, `data`, `block_light`, `sky_light`); индекс вне диапазона даёт ошибку протокола.
  - Строгая валидация протокола:
    - Пропуск строго пустых строк и комментариев (`#`);
    - Запрет пробелов внутри `operations`;
    - Запрет пустых операций (висячие или повторяющиеся `;`);
    - Уникальность `case_id` внутри входного потока;
    - Суммарный лимит не более 100 000 операций;
    - Диагностика ошибок пишется в stderr с кодом возврата 1.
  - Написаны unit-тесты внутри probe: валидный поток операций, пропуск комментариев/пустых строк, отклонение пробелов, дубликатов case_id, синтаксических ошибок.
- `docs/tasks/status/agy.json` — отметка `CHUNK-001-A02` в состоянии `done`.

### Проверки
- `cargo test --example chunk_probe --locked --offline` → 5 тестов пройдены успешно.
- `cargo test --all-targets --locked --offline` → 31 тест пройден (17 lib.rs, 5 chunk_probe, 5 rng_extended_probe, 4 rng_probe).
- `python3 tools/check.py` → 32 Python-теста, `cargo fmt`, `cargo check`, `cargo clippy -D warnings`, `cargo test` PASS.
- `python3 tools/parity/run.py rng --strict` → PASS (96 записей совпадают).
- `python3 tools/parity/run.py rng-extended --strict` → PASS (13227 записей совпадают).

### Следующий шаг
- Задачи роли `agy` для пакета CHUNK-001 выполнены. Снапшот готов для интеграции и завершения приёмки `CHUNK-001-C03` ролью `codex`.

## VIEW-001-A01 — CPU scene, camera and mesh

- Реализован чистый `beta-view` API без filesystem/window/GPU кода: `SceneBounds` проверяет только конечные block coordinates внутри максимум 5×5 chunks; `Scene` хранит неизменяемые загруженные `ChunkData` и native mappings. Отсутствующие slots/neighbors считаются воздухом.
- Mesher читает только block states с точным `(id, metadata, above_id)` native mapping (для статических блоков используется `above_id=None`). Поддерживаются только C01-подтверждённые render-type-0 opaque full cubes с шестью alpha-opaque faces; unsupported states опускаются и учитываются. Грань убирается только если сосед тоже имеет подтверждённый поддержанный mapping такого куба.
- Геометрия и UV следуют default-rotation flat `cv.b` bytecode emitters `a..f`, faces 0..5: сохранён native порядок четырёх position/UV corners по каждой стороне, lower UV границы начинаются ровно на tile origin, high edges — на `+15.99` pixels. Directional shades: bottom .5, top 1, Z .8, X .6. Для каждой грани сохраняются sky/block nibbles соседнего sample position. Packed `uu.d` brightness conversion, lighting gamma и AO corner samples не реализованы; это raw lighting input, не native brightness parity.
- Добавлены hard caps scene size (25 chunks / 819200 blocks) и mesh output (5,000,000 vertices / 7,500,000 indices); callers могут выставить меньшие limits. Camera API задаёт перспективу 70°/near .05/far 128, фиксированную стартовую позицию по spawn, полёт/поворот, вертикальный look clamp и WGPU right-handed zero-to-one projection.
- Tests проверяют все 24 position/UV pairs по native emitter table, outward face winding, tile-origin/high-edge UV values, source neighbor nibbles/shade, grass above-ID context, culling двух подтверждённых кубов, unsupported block counts, limits, malformed chunk arrays, bounds/duplicates/coordinates и camera.
- Изменены `crates/beta-view/src/lib.rs`, `docs/tasks/status/agy.json` и этот handoff. Другие worktrees/branch, shared oracle, runner и contract не менялись; новых dependencies нет.
- Проверки: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`, `cargo test --workspace --all-targets --locked --offline` (40 beta-core + 5 beta-view + 26 example tests), `cargo test --workspace --doc --locked --offline`, `python3 tools/check.py` (81 Python tests и все Rust checks) и `git diff --check` → PASS.
- После C02 commit `ef16cf31ce89152478e04fa4efa2866ad43bbc33` выполнен `python3 tools/parity/run.py view --strict`: ожидаемый `not_implemented`, поскольку A02 `view_probe` пока отсутствует; Java oracle выполнил два native runs. CPU/native mapping parity и пиксельный parity не заявляются в A01.
- A01 завершена; A02 остаётся следующей задачей роли `agy` после C02.

## VIEW-001-A02 — viewer и native mapping probe

- Интегрирован `view_probe`/`loader`: headless probe читает только marked copy фиксированного мира и локальный pinned atlas; строгий формат TSV сравнивает native render types, opaque/full classification, alpha masks, face tiles и visibility для 50 mapping cases и 1,617 neighbor tuples. Probe slice — commit `1101886`, интегрирован в `agy/development` коммитом `45bd46d`.
- `beta-viewer` копирует pinned level/region исходники в уникальный ignored `artifacts/viewer/run-*/input`, проверяя SHA-256 до загрузки, а затем вызывает `load_scene_for_viewer`; исходное сохранение не изменяется. Camera берёт spawn из копии, scene — только 25 координат из fixture.
- Winit/wgpu binary загружает оригинальный 256×256 atlas с закреплённым hash, строит static GPU buffers из CPU mesh, использует nearest sampling и depth buffer, поддерживает resize, surface lost/outdated/error handling и WASD/Space/Ctrl/Shift/mouse-look/Esc. Заголовок окна показывает loaded chunks, faces и unsupported blocks. Saved block/sky nibbles подаются в shader как видимая bounded lighting approximation; это не native packed `uu.d`/AO parity.
- Локальный GUI smoke под Xvfb запустил окно и отрисовал текстурированный фиксированный ландшафт (деревья, трава, земля и камень); кадр сохранён вне Git в `/tmp/beta-viewer-smoke.png`. Software Mesa сообщила DRI3 fallback warning; окно/кадр отработали без wgpu validation error.
- После code commit `f6c2315` выполнен чистый `python3 tools/parity/run.py view --strict` → PASS, все 50 mapping cases и 1,617 neighbor tuples совпали; report `artifacts/parity/view/run-p96kzl8b/report.json`. `python3 tools/parity/verify_report.py ... --protocol` и `python3 tools/parity/view_review.py ...` → PASS; проверены scene/JAR/atlas/source/copy/output hashes, native audit и protocol rejection.
- `python3 tools/check.py`, `cargo test --all-targets --locked --offline`, `cargo check --locked --offline -p beta-viewer`, `cargo clippy --locked --offline -p beta-viewer -- -D warnings`, viewer unit tests (5 loader tests), `git diff --check` → PASS.
- A02 выполнена и закоммичена; A02 runner/mapping parity проверены, но визуальный вывод остаётся smoke-tested, без pixel-parity claims. Codex может начинать VIEW-001-C03.

### Texture minification follow-up — c98e227

- По присланному скриншоту добавлены четыре tile-isolated mip levels для terrain atlas с linear mip-level blending. Каждый mip строится независимо внутри исходных 16×16 atlas tiles, чтобы уменьшить minification aliasing без протекания цветов соседних плиток; nearest sampling внутри уровня оставляет крупные текстуры резкими.
- Добавлен unit test, который проверяет пять размеров mip chain и гарантирует, что все 256 одноцветных тестовых плиток не смешиваются между уровнями.
- `cargo test --locked --offline -p beta-viewer`, `cargo clippy --locked --offline -p beta-viewer -- -D warnings`, `cargo fmt --all -- --check`, `python3 tools/check.py` → PASS. Окно запускалось под Xvfb до таймаута с software Mesa warning; на момент повторного smoke Xvfb не смог стартовать из-за владельца `/tmp/.X11-unix`, поэтому новый screenshot после mipmap правки не сохранён.
- `python3 tools/parity/run.py view --strict` → PASS 50/50 mappings + 1617/1617 neighbor tuples; clean report `artifacts/parity/view/run-bfyl2hef/report.json`; saved protocol verification и `view_review.py` → PASS. Mapping/scene output не изменён.

## MATH-001-A01 — beta_core::math

- Добавлен чистый `beta_core::math` API: `sin`, `cos`, `sqrt_f32`, `sqrt_f64_to_f32`, `floor_f32`, `floor_f64`, `abs_f32`, `abs_max_f64`, `floor_div_i32` и `is_null_or_empty`; модуль экспортирован из `lib.rs`. Новых dependencies и probe-кода нет.
- Trig использует вычисляемую 65536-элементную таблицу и точный native LUT index/offset: sine `f2i(x * 10430.378f)`, cosine `f2i(x * 10430.378f + 16384f)`. Значения таблицы строятся по native double operation order до cast в `f32`; сравнение C01 reference прошло для каждого LUT index обоих методов.
- Floor сохраняет Java float-to-int saturation, сравнение с усечённым значением и переполнение `i32` при корректировке отрицательного результата. `abs_f32` и `abs_max_f64` повторяют разные bytecode comparison paths, включая NaN payload/sign и signed zero. `floor_div_i32` реализует bytecode формулу `x < 0 ? -((-x - 1) / y) - 1 : x / y` с wrapping промежуточными `i32`; делитель 0 возвращает `MathError::DivisionByZero`.
- Unit tests прогоняют все 131408 строк committed original corpus (`sin`/`cos` по 65536 каждое, float/double edges, abs, 169 floor-div cases и строки) и сравнивают raw bits. Отдельно проверяются деление на ноль, signed quotient behavior, negative floor, NaN/infinity cast boundaries и Unicode/empty/null strings.
- Изменены `crates/beta-core/src/math.rs`, `crates/beta-core/src/lib.rs`, `docs/tasks/status/agy.json` и этот handoff. C01 fixtures/oracle, queue, статусы Codex и shared contract не менялись в agy worktree.
- Проверки: `cargo test --locked --offline -p beta-core math::tests::` → 4 PASS; `cargo test --all-targets --locked --offline` → 81 PASS по workspace; `cargo test --doc --locked --offline` → PASS; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` → PASS; `python3 tools/check.py` → 85 Python tests и все workspace checks PASS.
- Ограничение: таблица вычисляется средствами платформенного Rust `f64::sin`; точное совпадение доказано для pinned Linux/JDK reference corpus и текущего toolchain, переносимость raw LUT bits на другие math library/platform не проверялась. Probe/live parity остаются задачей A02/C02/C03.
- Следующий шаг: выполнить MATH-001-A02 после коммита A01.

## MATH-001-A02 — math_probe

- Добавлен `crates/beta-core/examples/math_probe.rs`, thin stdin/stdout adapter к `beta_core::math` для `sin`, `cos`, обоих sqrt, обоих floor, `abs_f32`, `abs_max_f64`, `floor_div_i32` и `null_or_empty`.
- Формат на строку: `case_id<TAB>operation<TAB>arguments...` → `case_id<TAB>raw_result`. Float аргументы — ровно 8 hex digits, double — 16; результаты lowercase raw bits. Строка передаётся как hex UTF-8, `null` — отдельный токен. Деление на ноль возвращает `error_arithmetic`, `i32::MIN / -1` — `2147483646` по оригинальному bytecode.
- Parser проверяет UTF-8, arity, точные bit widths, десятичные `i32` границы, hex/UTF-8 string arguments, IDs, дубликаты, неизвестные операции; ограничивает stdin 64 MiB и 200000 cases (C01 corpus — 131408). Результат сначала накапливается в памяти и пишется в stdout только после полного успешного разбора; invalid input даёт exit failure и только stderr diagnostics.
- Regression tests включают полный committed C01 input/reference corpus и протокольные synthetic cases, позднюю ошибку после валидной строки (пустой stdout), дубликаты, unknown op, переполнение raw/integer диапазона, неверные arity, malformed UTF-8/hex, comments/blanks и оба лимита.
- Изменены только `crates/beta-core/examples/math_probe.rs`, `docs/tasks/status/agy.json` и этот handoff. Oracle, fixture, runner, общий контракт, зависимости и другие статусы не изменялись.
- Проверки: `cargo test --locked --offline -p beta-core --example math_probe` → 5 PASS; `cargo clippy --locked --offline -p beta-core --example math_probe -- -D warnings` → PASS; полный `python3 tools/check.py` → 85 Python tests и workspace fmt/check/clippy/all-target/doc PASS; `git diff --check` → PASS.
- Subprocess C01: `cargo run --quiet --locked --offline -p beta-core --example math_probe < tests/fixtures/math/input.tsv` вывел ровно 131408 LF строк и byte-identical output с committed reference. Отдельно собран committed `MathOracle.java` и запущен против закреплённого клиентского JAR; Java и Rust TSV прошли `cmp`, SHA-256 обоих outputs `feddfb35ebc8b36f1403d16ffe6f7d3190036af721d0bad840bbabe6f9ec9f3f`. Пять invalid real subprocess inputs дали ненулевой exit, пустой stdout и диагностику stderr.
- Native parity здесь ограничена именно набором C01 MathHelper-вызовов и закреплённым локальным клиентом/JDK. Это не доказывает подключение функций к игровому циклу; live saved-report review выполняет C03.

## JAVA-001-A01 — beta_core::java_compat

- Добавлен чистый `beta_core::java_compat`: `f32_to_i32`, `f64_to_i32`, `f32_to_i64`, `f64_to_i64`, `string_hash_code`; `java_compat` экспортирован из `lib.rs`. Новых зависимостей, I/O и probe-кода нет.
- Float casts используют Rust's defined float-to-integer cast semantics, которые совпадают с Java: NaN → 0, infinities/out-of-range clamp к границе target integer, конечные значения truncate toward zero. String hash проходит UTF-16 code units через `hash = hash * 31 + unit` с wrapping `i32`, включая supplementary code points.
- Unit test читает committed `tests/fixtures/java/input.tsv` и `reference.tsv`, декодирует raw float/double bits и UTF-8 hex, затем сравнивает каждую операцию по ID и decimal result. Проверены все 18493 строки (4109 на каждую из четырёх conversion operations и 2057 strings). Дополнительные assertions покрывают NaN, ±infinity, truncation, ASCII, BMP, non-BMP и Java hash value overflow.
- Изменены только `crates/beta-core/src/java_compat.rs`, `crates/beta-core/src/lib.rs`, `docs/tasks/status/agy.json` и этот handoff. Fixture, oracle, probe/runner, общий контракт, зависимости и соседний worktree не менялись.
- Проверки: `cargo test --locked --offline -p beta-core java_compat::tests::` → 3 PASS; `python3 tools/check.py` → PASS (workspace fmt/check/clippy/all-target/doc plus Python tests); `git diff --check` → PASS.
- Ограничение: подтверждено поведение для committed fixture, созданной текущей JVM; прямой probe subprocess и live parity относятся к A02/C02/C03.
- Следующий шаг: JAVA-001-A02 — TSV probe; текущий A01 commit содержит только библиотечный модуль, unit tests и собственные status/handoff.

## JAVA-001-A02 — java_compat_probe

- Добавлен `crates/beta-core/examples/java_compat_probe.rs`, thin stdin/stdout adapter к `beta_core::java_compat` для всех пяти contract operations. Строгий вход: ровно `case_id<TAB>operation<TAB>argument`; conversion arguments имеют точную ширину lowercase raw hex (8 для f32, 16 для f64), строки — lowercase hex UTF-8 (empty разрешён). Выход `case_id<TAB>decimal_result` с LF.
- Проверяются ASCII stdin с обязательным final LF, exact field count, ID `[A-Za-z0-9_.:-]{1,96}`, unique IDs, operation name, raw-bit width/characters, decoded UTF-8 validity, row limit 100000 и input limit 16 MiB. Результаты накапливаются до полного successful parse, поэтому invalid protocol не оставляет partial stdout; ошибки и неожиданные CLI arguments дают failure code и stderr diagnostics.
- Example regression tests сверяют все 18493 committed C01 rows с `reference.tsv` побайтно, проверяют все пять operations и LF/decimal formatting, wrong arity, duplicate ID, unknown operation, wrong/uppercase raw bits, malformed/odd/invalid-UTF8 string hex, blank/comment rows, missing final LF, CRLF, позднюю ошибку с empty stdout и оба лимита.
- Изменены только `crates/beta-core/examples/java_compat_probe.rs`, `docs/tasks/status/agy.json` и этот handoff. Java oracle, fixture, parity runner, shared contract, API и зависимости не менялись.
- Проверки: `cargo test --locked --offline -p beta-core --example java_compat_probe` → 4 PASS; `python3 tools/check.py` → PASS (workspace formatting/check/clippy/all-target/doc and Python checks); `git diff --check` → PASS.
- Subprocess C01: Rust probe выдал 18493 строки и byte-identical committed reference, SHA-256 `397c7c50db72608ccb863d2f00c331da8982dee4cb31cc702ddb158003ab99e8`. Java `JavaCompatOracle` был отдельно скомпилирован и запущен на тех же входах; `cmp` Java/Rust outputs прошёл с тем же SHA. Восемь malformed subprocess streams и unexpected command-line arg завершились ненулевым кодом с пустым stdout и диагностикой в stderr.
- Native parity подтверждена на 18493 conversion/hash fixture rows для pinned oracle/runtime; подключение в игровую логику и интеграционный saved-report review находятся вне A02.
# MOVE-001-A01 — native movement resolver and dry travel

Implemented `beta_core::motion` in `crates/beta-core/src/motion.rs` and exported
it from `lib.rs`. `MotionState::new` creates the frozen 0.6f32 × 1.8f32 player
box and default step height. `move_entity` follows pinned `sn.b(DDD)` ordering
(Y→X→Z), filters caller-provided ordered candidates by each native query AABB,
and handles no-clip, web scaling, two independent sneak support loops,
allow-slide delta clearing, step retry with BASE winning exact ties, position and
collision flags, velocity clipping, y-size smoothing, and fall distance.
`dry_travel` follows `ls.a_(FF)`, inherited `sn.a(FFF)`, and `ls.R()` for the
frozen dry environment: native f32 heading/acceleration, yaw, jump, collision,
gravity, and air/stone/ice friction.

Verification: `cargo test --locked --offline -p beta-core motion::tests::` passed
6 synthetic tests; `cargo clippy --workspace --all-targets --locked --offline --
-D warnings`, `cargo test --all-targets --locked --offline` (58 beta-core library,
39 examples, 11 beta-view/viewer tests), and `cargo fmt --all -- --check` passed.
These are unit/workspace checks only; no native movement parity claim until C01
fixture and A02 probe are available. No external dependencies or oracle/fixture
changes.

Scope: only `motion.rs`, `lib.rs`, `docs/tasks/status/agy.json`, and this handoff.
Next: wait for accepted C01 snapshot before MOVE-001-A02.

### MOVE-001-A01 follow-up — step descent and grounded friction defaults

Bytecode review of `sn.b(DDD)` showed that a step retry clips and offsets the
box downward by `-stepHeight` using the same step candidate list before comparing
horizontal paths. Implemented this descent, including `allow_slide=false` checks
against the original movement Y (the native comparisons at the up/down retry
boundaries), and retained BASE on equal horizontal distance. Fractional y-size
smoothing now groups `fractionalY + 0.01` before adding old `y_size`, as in the
native double-expression order.

Review of `ls.a_(FF)` showed two friction lookups: each starts at `0.91f`, or
`0.54600006f` when grounded, then replaces it with block slipperiness × `0.91f`
only when a non-air block is found. Both lookups occur before `sn.b(DDD)`; the
first controls acceleration and the second controls post-movement horizontal
drag. A02's exact corpus test caught the previous post-movement lookup order.
Regression tests cover grounded Air with no supporting voxel, partial-height
step landing, and the allow-slide-disabled step retry/base restoration.

Verification: `cargo test --locked --offline -p beta-core motion::tests::` → 6
PASS; `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`,
`cargo test --all-targets --locked --offline` (58 beta-core library, 39 examples,
16 view/viewer tests), workspace doc tests, fmt, JSON validation and `git diff
--check` all pass. At the A01 stage, native parity remained pending C01/A02.

## MOVE-001-A02 — strict movement probe and native parity

Added `crates/beta-core/examples/movement_probe.rs` implementing the frozen
six-field MOVE-001 TSV protocol. It validates each full state, ordered collider,
surface and mode-specific frame before simulating any row; IDs and all resource
limits are checked, and output is buffered until all scenarios pass. The output
serializes 18 state components as raw float bits plus decimal flags. Regression
tests cover the complete native fixture, malformed input after valid rows with
empty stdout, scenario/step/byte/frame/collider limits, and protocol bounds.

The first comparison exposed a concrete `dry_travel` issue: `ls.a_(FF)` performs
both ground-friction lookups before invoking `sn.b(DDD)`. The prior implementation
looked up horizontal drag after movement, where contact flags/support could have
changed. Against the unchanged native fixture, that order produced 5376/8213
state mismatches. First repro: `travel-000-stone`, frame 0, reference Z velocity
`3fa65d39973abc40`, post-move-lookup result `3fb2a305380d1b60`. Moving the drag
lookup before `move_entity` restored exact parity. The grounded Air regression
also now asserts the native fallback drag `0.54600006f` when no support voxel is
found.

Verification: `cargo test --locked --offline -p beta-core --example
movement_probe` → 4 PASS; `cargo test --locked --offline -p beta-core --lib
motion::tests` → 6 PASS; direct probe output compares byte-for-byte with all 8213
native reference states (SHA-256
`80e3faef85ac842d756c0ac85731208db583d009ecd884627ff33e94dbc91bbd`). Full
`cargo test --all-targets --locked --offline` (58 library, 39 examples, 16
view/viewer tests), workspace clippy, and fmt passed. Oracle and fixtures were
not changed.

## UV-001-A01 — cube face UV association

Consumed C01 observations from `tests/fixtures/uv/cases.tsv` and `native.tsv`
after fast-forwarding `a936ffe`. The provenance header identifies pinned client
JAR SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, native
`cv.a-f(uu,DDD,I) -> nw.a(DDDDD)`, and packed float32 Tessellator vertex values.
The corpus has 84 direct-face observations; each submits six triangle vertices
with four unique xyz corners.

Added a fixture-driven regression in `crates/beta-view/src/lib.rs`. It maps
native UV bits by case ID and xyz instead of assuming submission order, checks
duplicate triangle vertices have equal UV, and compares all 336 unique Rust
corners by raw f32 bits. Against the unchanged renderer this test first failed
with 112 mismatches: 56 on face 1 (top) and 56 on face 3 (+Z), across
asymmetric tiles and positive/negative origins. Faces 0, 2, 4, and 5 already
matched. Example: `f1-t0-p0` at xyz `[40400000,40800000,40a00000]` had native
UV `[3d7fd70a,3d7fd70a]` while Rust produced `[3d7fd70a,00000000]`.

Corrected only the UV association arrays for faces 1 and 3 and updated the
existing six-face UV expectation. Vertex positions, outward winding, indices,
tile selection, shade, light, and collision code are unchanged. The C01 oracle
and fixtures were not modified.

Verification: pre-fix fixture test failed as expected with the mismatch set
above; after the change `cargo test --locked --offline -p beta-view` passed (8
unit tests and doc tests), including all 84 observations / 336 unique corners.
`cargo clippy --locked --offline -p beta-view --all-targets -- -D warnings`,
`cargo fmt --all -- --check`, and `git diff --check` passed. Broader viewer
integration and screenshot acceptance remain C02 scope. No other agents were
used.

## COLOR-001-A01 — seeded biome climate and color palettes

Implemented the frozen `beta_core::biome` API in commit `9dfc4f2`: seeded scalar
climate sampling follows the native `xv.a(x,z,1,1)` path, including Java RNG
consumption, wrapped seed multipliers, simplex floor behavior, octave arithmetic
order, palette index conversion and metadata precedence. Added
`beta_viewer::colors` in commit `212c79e`: it loads the original grass/foliage
PNGs only after checking their pinned SHA-256 and exact 256×256 dimensions, then
stores row-major ARGB values. The `color_probe` example implements the frozen
ASCII TSV protocol with duplicate-ID detection, canonical numeric parsing,
4 MiB/4096-row limits and buffered all-or-nothing stdout.

After consuming C01 snapshot `6eb78c6` with a regular merge, added a core
regression that compares raw `f64` bits for every one of the 1280 native climate
rows. The full probe was run with the locally prepared original palette assets:
all 1600 output rows matched `tests/fixtures/color/native.tsv` byte-for-byte;
both files have SHA-256
`09301df08d99dfbe094b348d3e6127479090f614e2cbd9542ea1aa284d385944`. No native
oracle or fixture files were changed. The loader verifies the palette hashes
`d9b2d9073f06013b9f36b1c61a91678be478760abff31fae942ee52ad898ca1b` (grass)
and `644a527dd7daea5a195bbed056a6a41e295b6043a05621f4c5c263a25fb171cc`
(foliage).

Verification: `cargo test --locked --offline --all-targets`, workspace clippy
with `-D warnings`, `cargo fmt --all -- --check`, and `git diff --check` passed.
Probe tests cover both output shapes, late invalid rows after valid rows, duplicate
IDs, strict lowercase raw hex, missing final LF, non-ASCII input, CRLF and limits.
The fixture run uses the original local PNG assets and is recorded here; those
assets are not embedded or committed. No external dependencies were added.

## LIGHT-001-A01 — saved light and clear-weather sky arithmetic

Added `beta_core::light` and its public export in `e195649`. `brightness`
preserves provider f32 table construction for Overworld (.05) and Nether (.1);
`combined_light` implements original saved nibble subtraction and block comparison;
`sample_brightness` applies the native minimum before table lookup. The sky API
implements Java signed remainder/time normalization, provider-specific celestial
angle (Overworld smoothed with f64 `Math.cos`, Nether fixed at .5), and clear-weather
subtraction using the existing native cosine LUT. `emission_level` reflects the
original registry’s nonzero IDs, including glowstone 89 and jack-o-lantern 91 at
15. These are scalar APIs only; special neighbor-sampling block IDs, AO, weather
updates, propagation, fluids, Skylands, and rendering integration remain excluded.

Added strict bounded `light_probe` in `3e5dde0` with the frozen sample/time/
emission row shapes, canonical decimal and lowercase raw-f32 parsing, ASCII/LF
validation, unique IDs, no CLI arguments, 100,000-row/16 MiB limits, and buffered
atomic stdout. After consuming the early C01 snapshot `c610b1a`, added a dynamic
fixture test in `1da36ad`: it asserts matching input/reference line counts and a
minimum of 50,000 rows, then compares every integer and f32 raw bit. Final C01
snapshot `8c8c6d1` was merged as `c46b436`; all 72,928 rows passed. The fixtures
are from the pinned client JAR SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`; native
provenance, class hashes, bootstrap, calls and corpus scope are recorded in
`tests/fixtures/light/provenance.md` and `audit.json`. No oracle or fixture files
were changed by A01.

Verification: `cargo test --locked --offline -p beta-core
light::tests::all_native_light_fixture_rows_match_raw_values` passed for all
72,928 rows. Running `light_probe` on the complete input and comparing with the
native reference via `cmp` passed; both output files have SHA-256
`44072d43233b6265ebd5246bfe096c88bea5e35c6b2db1c52113bdf1f0fdd2f3`. Probe
protocol tests, `cargo test --locked --offline --all-targets`, doc tests, workspace
clippy with `-D warnings`, fmt, and `git diff --check` passed. No dependencies
were added. Next: Codex C02 strict runner/review and independent live verification.
## FLUID-001-A01 — complete

Pure `beta_view::fluid` geometry for water IDs 8/9 now matches all 44 committed native C01 scenes vertex-by-vertex and raw-word-by-raw-word. Coverage includes shared water material corner averaging, water above, cardinal/diagonal neighbors, solid-face visibility, native N/S/W/E order, face colors, metadata-dependent side UVs, and flow-angle top UV rotation. A01 is accepted locally; A02 remains next for bounded probe and transparent viewer integration.

Checks: `cargo test -p beta-view` PASS (17 tests, including all 44 native scenes), `cargo clippy -p beta-view --all-targets -- -D warnings` PASS, `cargo fmt --all -- --check` PASS, and `git diff --check` PASS. No oracle, fixture, runner, or viewer files changed.

## FLUID-001-A02 — probe and transparent scene integration

Added `crates/beta-viewer/examples/fluid_probe.rs`. It accepts only the bounded,
frozen one-line C01 suite on stdin, rejects arguments or any input mutation, and
buffers all output before writing. Output is exactly the 44 ordered case rows and
1,242 vertices with eight lowercase raw-u32 words per native vertex. Its corpus
regression compares the entire generated output to `native.tsv`.

Added bounded `Scene::fluid_mesh`, which scans loaded chunks for IDs 8/9, builds
the native-compatible per-cell neighborhoods, and routes resulting vertices to
a separate viewer vertex buffer. Water no longer contributes to the opaque mesh
or its unsupported-block count. The original opaque/cutout shader and pipeline
are unchanged. A second pipeline preserves sampled atlas alpha, uses alpha
blending and depth testing with depth writes disabled, and draws after opaque
geometry. C01 did not exercise native GPU state; blend/depth behavior is a viewer
choice, with no claim of pixel parity, sorted transparent overlap, lava, fluid
simulation, or FPS improvement.

The fixed local scene smoke rendered 25 chunks, 334,776 opaque vertices, and
9,768 water vertices. Screenshot: ignored local artifact
`artifacts/fluid-viewer.png` (640×480, SHA-256
`67f69d0afed0bbb3f44be16e0e074a7461c808199946340c21aaaffdb17e1009`). The five
pinned source-save hashes (`level.dat` and four region files) matched before and
after the viewer run.

Verification: `cargo test --locked --offline -p beta-view -p beta-viewer
--all-targets` → PASS (18 beta-view, 13 viewer library, 5 viewer binary, all
examples); `cargo clippy --locked --offline -p beta-view -p beta-viewer
--all-targets -- -D warnings` → PASS; `cargo fmt --all -- --check` and
`git diff --check` → PASS. `python3 tools/parity/run.py fluid --strict` → PASS:
all 44 cases / 1,242 native vertices exact. The retained report must be rerun
after the A02 commit so its Rust-revision binding is clean. No dependencies,
oracle, fixtures, runner, queue, or Codex status were changed.

## BLOCK-001-A01 — bounded block targeting and edits

Added `beta_core::block` over an owned bounded set of loaded `ChunkData`. The API
traces a five-block normalized ray using `geometry::Aabb`, reports hit/miss,
unsupported state, or an unloaded cell explicitly, and accepts the caller's
native-confirmed full-cube state predicate. Break/place validate the selected
state, metadata, occupancy, and loaded target before mutation. Successful edits
increment the scene revision and return sorted loaded chunk coordinates whose
meshes may need rebuilding. No persistence or file access was added.

Seven block unit tests and all 76 beta-core tests pass. C01-derived regressions
cover six faces, the negative-coordinate voxel, corner tie, miss, both open
endpoints, the 5.0/5.001 reach edge, and unsupported slab classification. Hit
positions are compared by raw f64 words. `cargo clippy
--locked --offline -p beta-core --all-targets -- -D warnings`, `cargo fmt --all
-- --check`, and `git diff --check` pass. C01 has no verified break or place
actions, so those operations are unit-tested only and no action parity is
claimed. Native full-cube state mapping remains supplied by the caller. No
fixture, oracle, runner, queue, shared contract, or viewer files changed.

Follow-up review correction: `raycast_segment` now counts the voxel cells the
open segment can visit before entering the DDA loop and rejects a segment whose
cell count exceeds `MAX_RAY_STEPS`. The diagonal `(0.999,0.999,0.999)` to
`(11.5,11.5,11.5)` case now returns `RayStepLimit` instead of silently missing a
block after step exhaustion. The C01 5.001 hit also asserts the native raw point
words `4014000000000000,3fe0000000000000,3fe0000000000000`.

Follow-up verification: `cargo test --locked --offline -p beta-core` → PASS
(77 library tests); `cargo clippy --locked --offline -p beta-core --all-targets
-- -D warnings`, `cargo fmt --all -- --check`, and `git diff --check` → PASS.

## BLOCK-001-A02 — fixture probe and disposable viewer interaction

- Added `crates/beta-core/examples/block_probe.rs`. It parses the bounded C02
  input rows and derives each result from the supplied segment, stop-on-liquid
  flag, and block state. It has no case-ID result branches. The output preserves
  face, coordinates, decimal point values and all three raw binary64 words. Its
  dynamic example test reads `tests/fixtures/block/input.tsv` and
  `native.tsv` and compares all 17 rows in order. Protocol tests cover malformed
  input, duplicate IDs, unsupported states and the input byte limit atomically.
- Extended the core ray API with caller-selected verified shapes and the native
  `stop_on_liquid` option. The exact C01-backed `(44,0)` lower slab returns a
  non-editable `LowerSlab` hit; `(8,0)` source water is skipped when false and
  returns a non-editable `Liquid` hit when true. Unknown states remain explicit
  `Unsupported`, and only `FullCube` hits pass break/place validation. Hit
  coordinates/faces/raw points for slab and water are unit-tested, along with
  non-editability and unchanged revision on rejection.
- The viewer now receives owned copies of the loaded 5x5 `ChunkData` plus native
  mappings. It constructs a separate `BlockScene`, displays the aimed block and
  side in the window title, and accepts left-click break/right-click place only
  while captured. Placement uses local test state `1:0`. After a successful edit,
  the changed cell is copied into the viewer-owned chunks; the full bounded scene
  and both opaque/fluid meshes are rebuilt, and the GPU buffers are replaced.
  Edits never reach the loaded source save. C01 action captures do not exist, so
  this is local sandbox behavior only; no native break/place parity is claimed.
- Checks: `cargo test --locked --offline -p beta-core --all-targets` → PASS
  (77 library tests, 3 block probe tests and existing example tests);
  `cargo test --locked --offline -p beta-viewer --all-targets` → PASS (13 library,
  6 binary, 4 example tests); `cargo clippy --locked --offline -p beta-core
  -p beta-viewer --all-targets -- -D warnings`, `cargo fmt --all -- --check`,
  and `git diff --check` → PASS.
- `python3 tools/parity/run.py block --strict` → PASS on clean code revision
  `7b8ae7170b1ba3c5c166026fc0821016645dbe1b`: all 17 native ray rows match
  exactly, zero mismatches; strict report has `action_status=not_implemented`
  and `actions_compared=false`, and before/after source hashes match. The runner
  supplies its pinned 17-case order; the probe accepts any bounded valid rows and
  computes from those row values.
- `env -u WAYLAND_DISPLAY xvfb-run -a timeout 10s cargo run --locked --offline
  -p beta-viewer` → scene loaded and rendered under Xvfb (25 chunks, 334,776
  opaque vertices, 9,768 water vertices). The controlled timeout ended the smoke
  after startup; this environment did not automate mouse clicks, so viewer
  interaction was not manually exercised here. No oracle, fixture, runner, queue,
  shared contract or dependency files changed.

## FLIGHT-SMOOTH-001-A01 — debug-flight render interpolation

Kept debug-flight movement on fixed 50 ms ticks and added a separate previous/current
flight camera position to `MotionController`. Each simulation tick starts from the
last fixed position, advances with the existing camera movement and speed, and stores
the new fixed state. Rendering interpolates those positions with the existing
accumulator fraction. This prevents interpolation from feeding back into movement;
yaw and pitch still update immediately from mouse events. Entering/leaving flight,
reset, and focus loss synchronize the render history to the current camera.

Added controller tests that simulate one second split into 20, 30, 60, and 144 Hz
frames, assert the same fixed state and monotonic samples, and cover enter, land,
reset, and focus-loss synchronization. Changed only
`crates/beta-viewer/src/controller.rs`, `crates/beta-viewer/src/main.rs`, this
handoff, and `docs/tasks/status/agy.json`.

Verification: `cargo test --locked --offline -p beta-viewer` passed (15 library and
6 binary tests); `cargo check --workspace --locked --offline` and
`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` passed.
`python3 tools/check.py` passed all 180 Python tests (18 opt-in skips), workspace
format/check/clippy/all-target tests and doc tests. The requested Xvfb smoke was
attempted with `env -u WAYLAND_DISPLAY xvfb-run -a timeout 10s cargo run --locked
--offline -p beta-viewer`, but the viewer exited before rendering because the local
`level.dat` does not match its pinned source hash. No movement, physics, fixture,
oracle, queue, or shared contract was changed. No other agents were used.

## ITEMS-001-A01 — pure bounded stack and main inventory

Imported the committed C01 snapshot from `codex/verification` (`e2cdc49`;
current shared snapshot `e9190e8`) with a fast-forward. Added
`beta_core::items` with 36 main slots, selected hotbar index 0..8, stack
identity/count/damage/verified limit, split, remove-one-by-ID, slot replacement,
compatible merge/spill, insertion, item selection, and native-direction hotbar
cycling. The supported registry is deliberately limited to native-captured IDs:
stone/dirt 1/3 (64), snowball 332 (16), and iron sword 267 (1). Nonzero damage
and other IDs fail explicitly. No GUI, armor, crafting, arbitrary NBT, I/O, or
save writes were added.

Six fixture-driven tests compare all 21 C01 states, including the ordered
contents of all 36 slots, limits, selection and native scroll results. They also
check invalid mutation atomicity. The captured fully occupied insertion failure
preserves inventory and incoming stack; behavior for unobserved partial-capacity
failure shapes is not claimed as native parity. The code does not compare item
display names because they are outside the core state model.

Verification: `cargo test --locked --offline -p beta-core --all-targets` passed
(83 library tests and all beta-core example tests);
`cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`,
`cargo fmt --all -- --check`, and `git diff --check` passed.
`python3 tools/check.py` passed all 182 Python tests (18 opt-in skips), workspace
format/check/clippy/all-target tests and doc tests. The native fixture's 21 state
rows were compared by the Rust unit tests; no separate ITEMS strict runner exists
in this card. Only `crates/beta-core/src/`, this handoff, and the agy status were
changed by A01. Next dependency is ITEMS-001-C02 before A02.

Follow-up review correction: the native rows with selected indices `-1` and `9`
were present in the fixture but were not yet exercised by `assert_native`. Added
read-only `Inventory::selected_stack_at(index)`, which returns `None` for those
raw native out-of-range lookups without permitting the safe inventory's stored
selection to leave 0..=8. The fixture test now compares both invalid-index rows,
their selected-stack results, and every ordered slot; the valid safe selection
invariant is also asserted. This closes the fixture coverage claim for all 21
rows without modeling an invalid stored selection.

Follow-up checks: `cargo test --locked --offline -p beta-core items:: -- --nocapture`
passed (6 tests); `cargo test --locked --offline -p beta-core --all-targets`
passed (83 library tests plus all beta-core example tests); beta-core clippy with
`-D warnings`, fmt check, and `git diff --check` passed. A02 was not started.

## ITEMS-001-A02 — bounded items probe and native parity

Merged the exact committed Codex C02 snapshot `9f069c081d23986bfa8cbcc1a789f2f8ec08d512`
into agy with merge commit `7bafedd`; branches had diverged after the A01 follow-up,
so fast-forward was not possible. Implemented
`crates/beta-core/examples/items_probe.rs` as a bounded, deterministic TSV adapter
over `beta_core::items`. It parses the full input before output, rejects malformed,
duplicate, unsupported, noncanonical, over-limit, or wrong-arity scenarios, stages
all result rows before writing stdout, and keeps diagnostics on stderr. It does
not consult answer rows by case ID: each scenario drives the stack/inventory API.

The probe emits the C02 six-column schema and ordered 36-slot values. Native item
display names are omitted as specified by C02. For hotbar observations `-1` and
`9`, output preserves the requested raw selection and emits `-` for the selected
stack while leaving the internal `Inventory` selected index valid and slots
unchanged. Unit tests compare every row and slot in the 21-row native fixture,
and cover late malformed input, duplicate scenarios, unsupported IDs, invalid
counts, wrong field counts, noncanonical values, and size/scenario limits with
empty output on parse failures.

Checks: `cargo test --locked --offline -p beta-core --example items_probe` → PASS
(4 tests); `cargo test --locked --offline -p beta-core --all-targets` → PASS
(83 library tests plus all examples); beta-core clippy with `-D warnings`, fmt
check and `git diff --check` → PASS. `python3 tools/check.py` → PASS (195 Python
tests, 18 opt-in skips; workspace format/check/clippy/all-target/doc checks).
`python3 tools/parity/run.py items --strict` → PASS: all 6 scenarios / 21 ordered
states match, zero mismatches, on clean probe revision
`77f968e8038c0a6c59bc4acc700e8553747a5389` (`rust_dirty=false`). Saved report
`artifacts/parity/items/run-j7vkxij2/report.json` passed
`python3 tools/parity/items_review.py`: 8 processes verified; native output SHA-256
`b4c6befa3deaa740f90eaef2e79c8a9a53f5b48eb76fe4cdbc21565604af4916`. No fixture,
oracle, runner, contract, dependency, viewer or save files changed. GUI, crafting,
armor, general item metadata, and persistence remain out of scope. A02 is complete;
do not start C03 from this worktree.

## HUD-001-A01 — screen-space native HUD rendering

Implementation and status commit: `a84a4c6cfc0ec4b49b94cdf91951566734fec449`.

Implemented the viewer-only overlay using the C01 native GUI facts. The GUI
atlas batch draws the 182x22 hotbar frame then the 24x22 selection frame at
index 0; the icons batch draws ten 9x9 background/full-heart pairs and the
16x16 crosshair. Positions follow the integer scaled viewport dimensions from
`qq`, including `ceil(display/scale)` and integer center/offset calculations.
The overlay is screen-space, pixel-aligned, nearest-sampled, alpha-blended, has
no depth state, and is submitted after opaque and water rendering. The title
identifies this as an empty hotbar and fixed 20/20 presentation with no
survival state. There are no item sprites, inventory controls, or health logic.

The viewer reads `paths.client_jar`, verifies the pinned full-client SHA-256,
extracts only exact `gui/gui.png` and `gui/icons.png` entries in memory using
the already locked `flate2` backend, then verifies each resource hash and
256x256 dimensions. No proprietary resource is written to disk. ZIP reading is
bounded to 1 MiB per atlas and supports only stored/deflate methods.

Checks: `cargo test --locked --offline -p beta-viewer --all-targets` passed
(15 library tests, 15 viewer tests, and 4 example tests). Added deterministic
tests for native layout at multiple viewports, odd logical-resolution pixel
anchoring, UV bounds and sprite counts, stored/deflated ZIP extraction,
missing/malformed/unsupported members, bad archive/resource hashes, and wrong
atlas dimensions. `cargo clippy --locked --offline -p beta-viewer --all-targets
-- -D warnings`, `cargo fmt --all -- --check`, and `git diff --check` passed.

`timeout 15s cargo run --locked --offline -p beta-viewer` validated both GUI
resources from the actual pinned JAR, then stopped at the pre-existing guard
with `pinned world source hash mismatch: level.dat`. No saved source was copied
or opened; visual GPU smoke therefore remains blocked until a valid pinned
fixture is available. Codex supplied the audited native layout/UV facts; no
other agent was used. HUD-001 C02 should perform integration review and may
update the shared contract to record that the locked `flate2` backend extracts
the two resources directly into memory.

## HOTBAR-INPUT-001-A01 — native hotbar selection controls

Implementation and status are in the following commit. Added physical
`Digit1`–`Digit9` selection through `beta_core::items::Inventory`, ignoring
release, repeat and unfocused input. Each rendered frame now places the native
selection frame at the selected index. Wheel events use `ix.b(I)V` semantics
confirmed by C01: positive is previous, negative is next, every nonzero native
event is one step regardless of magnitude, and indices wrap over 0..8. Winit
line and pixel event fractions accumulate independently; the viewer applies a
deterministic threshold of one line or 120 pixels and clears remainders on
focus loss. C01 did not verify conversion from pixel deltas to native events,
so the 120-pixel threshold is a viewer policy, not a native-parity claim.
Selection is transient and never saved.

Checks: `cargo test --locked --offline -p beta-viewer --all-targets` passed (15
library, 21 binary, and 4 example tests); viewer clippy `-D warnings`, fmt
check, and `git diff --check` passed. A guarded Xvfb startup validated the two
HUD resources from the pinned JAR then stopped at
`pinned world source hash mismatch: level.dat`; no save was opened or modified
and no visual smoke was possible. Codex's C01 audit supplied wheel sign,
magnitude clamp, and wrap behavior. C02 should review wheel unit conversion and
the selection-frame geometry against the native evidence.

## INVENTORY-UI-001-A01 — native inventory screen

Implemented the viewer-only inventory panel and transient screen state. Focused,
non-repeated E opens the screen; Escape closes it; repeated E is ignored while
open. Opening releases cursor capture and closing restores it only when the
viewer had captured the cursor before opening. Focus loss closes the panel,
clears held controls and wheel residuals, and releases capture. While open,
movement, flight, hotbar, wheel and block interaction input are suppressed and
the first-person HUD is hidden.

The renderer reads `gui/inventory.png` and `gui/items.png` from the pinned client
JAR in memory, verifying the archive and resource hashes plus 256x256 atlas
dimensions. It draws the audited centered 176x166 panel and all 36 main slots
at native positions, then overlays only current supported item stacks using
the audited 16x16 tiles for IDs 1, 3, 332 and 267. Item count labels and slot
interactions are excluded. The viewer's current inventory is empty, so startup
does not fabricate any item icons.

Checks: `cargo fmt --all -- --check`; `cargo test --locked --offline
-p beta-viewer --all-targets` passed (15 library, 29 viewer, 4 example tests);
`cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`;
and `git diff --check` passed. Tests cover E/Escape/repeat/focus transitions,
scaled native panel and slot geometry, UV bounds and mappings for all supported
IDs, empty inventory, and supported stack rendering.

Guarded smoke `env -u WAYLAND_DISPLAY xvfb-run -a timeout 10s cargo run
--locked --offline -p beta-viewer` validated the pinned HUD, inventory and item
resources in memory, then stopped at the existing `level.dat` source-hash guard.
No save was opened or modified; GPU visual smoke remains unavailable with this
local world. The layout, resource hashes and icon mapping came from committed
C01 audit `2428cfc` and fixture `tests/fixtures/inventory_ui/audit.json`.
Coordinator assistance provided that committed audit and synchronized main;
no code was borrowed, no native fixture/oracle was changed, and no cost
telemetry or provider model ID was exposed in this run. Counts, crafting,
armor, item movement/use and persistence remain outside A01.

## HOTBAR-ITEMS-001-A01 — saved stacks in first-person hotbar

Added pure `hotbar_vertices` generation for the nine native hotbar slots. It
uses only supported `Inventory` stacks and audited icon UVs; empty, unsupported
and nonzero-damage entries stay absent. Geometry is split into atlas batches:
IDs 1 and 3 bind the verified terrain atlas, while IDs 332 and 267 bind
verified `gui/items.png`. The same split is used by the inventory screen,
correcting its previous single `items.png` binding for block icons. Count labels
remain excluded because no audited font/count layout was available in this card.

Checks: `cargo fmt --all`; `cargo test --locked --offline -p beta-viewer`
passed with 17 library and 34 viewer tests plus doc tests. Viewer clippy with
`-D warnings` and `git diff --check` passed. Tests cover all nine hotbar
positions, viewport scaling, atlas batch selection, supported UVs, empty slots
and unsupported entries. No world, save parser, native fixture/oracle or
dependency was changed. Visual smoke was not claimed because the local pinned
world guard still blocks startup in the agent environment.

Follow-up: native C01 count evidence is now implemented. The viewer loads and
hash-checks `font/default.png` (128x128) from the pinned JAR in memory. Counts
are emitted only for stack size >1, using the audited digit widths
`[8,8,8,8,9,9,8,9,8,8]`, 8x8 atlas cells, `x+17-width,y+9` anchoring, a
`#3f3f3f` shadow at `+1,+1`, then white foreground glyphs. The same count
passes cover supported hotbar and inventory stacks, including two-digit values.
Tests cover omission at one, counts 2 and 16, glyph UV bounds, shadow offset,
inventory positions and viewport scaling. This is native-evidence-derived
geometry; no pixel parity or GUI smoke claim is made.

## INVENTORY-INTERACTION-001-A01 — in-memory cursor interactions

Added cursor state to `InventoryScreen` and wired focused mouse clicks while
the E-screen is open. The existing 36-slot indexing is preserved: 0..8 are the
hotbar and 9..35 are the upper inventory rows. Native 18x18 hitboxes map the
physical cursor to slots at the current GUI scale. Left click picks up, places,
merges or swaps whole supported stacks; right click takes the rounded-up half,
places one item, or merges one compatible item. Unsupported outside clicks are
no-ops and selected hotbar state is unchanged.

Closing and focus loss return the cursor stack through the existing native
insertion order, retaining it if insertion unexpectedly fails. No world drop,
save persistence, source-world write or unsupported stack synthesis was added.
Tests cover pickup, split/place/merge, hitbox boundaries, closed-screen gating,
cursor return and selected-hotbar preservation. `cargo fmt`, focused viewer
tests, clippy `-D warnings` and `git diff --check` pass; no GUI smoke or pixel
parity claim is made.

Review fix for INVENTORY-INTERACTION-001-A01: cursor restoration now requires
`Inventory::insert` to return `Ok(true)`. A full inventory leaves the cursor
stack intact and keeps the inventory screen reachable instead of discarding
the stack. Close and focus-loss paths use this guarded restoration. A
regression fills all 36 slots and verifies the held stack remains available.
The visible held cursor icon is deliberately deferred until C01 pins its exact
native mouse geometry and layering; no guessed rendering claim is made here.
At that snapshot `INVENTORY-INTERACTION-001-A01` remained pending until C01
evidence landed.

## HEALTH-001-A01

Implemented saved health display in the native HUD. `Player.Health` is read
from the already validated copied level metadata as a signed NBT Short;
missing, malformed, or wrong-type fields use 20, and values clamp to 0..20.
The app stores this value at startup, draws all ten native background heart
cells, and adds full `(52,0,9,9)` or half `(61,0,9,9)` overlays according to
half-heart units. Empty cells remain background only. `R` still resets only
the player to the saved safe spawn, so health is unchanged and no save/world
write or survival simulation was introduced.

Changed `crates/beta-viewer/src/saved_player.rs`, `hud.rs`, and `main.rs`, plus
the agy status. Tests cover missing/malformed values, signed Short clamping,
0/1/2/3/19/20, all GUI scales, and ordered raw UV vertices.

Checks: `cargo test --locked --offline -p beta-viewer` (17 library + 43 viewer
tests + doc tests) passed; `cargo fmt --all`, clippy with `-D warnings`, and
`git diff --check` passed. Model ID: gpt-5.6-luna low. No agents,
dependencies, fixtures, oracle, Python tests, or shared contracts changed.

C01 evidence has landed. The held cursor render is now implemented: the icon
is 16x16 at physical mouse position minus the inventory panel origin and
`(8,8)` native GUI pixels, with ID-based terrain/items atlas dispatch. Cursor
counts reuse the audited font widths, shadow and foreground passes and are
drawn after the cursor icon, following slot contents. Tests cover mouse
movement, both atlas groups, count visibility and UV/position geometry. The
card is complete at A01 scope; tooltip and outside-drop remain excluded.

## FLUID-RENDER-001-A01 — indexed transparent-water rendering

Replaced the per-frame sorted/repacked fluid vertex payload with a static
packed vertex buffer and a dynamic `u32` index buffer. Each frame sorts the
same six-vertex quad centers by descending squared distance and preserves the
previous submission-order tie break, then uploads contiguous six-index groups
in original triangle order. Scene fluid rebuilds still update the static
vertex buffer and ensure sufficient index capacity; scene edits remain
in-memory viewer state.

Added viewer tests for near/far ordering, complete six-index group order,
equal-depth submission ties, incomplete quad rejection, and byte accounting.
The frame path uses the tested accounting seam: unchanged geometry uploads zero
fluid vertex bytes and exactly 24 index bytes per quad. The prior observed
scene had 9,768 fluid vertices, yielding 39,072 index bytes/frame versus
312,576 bytes/frame for the former per-frame packed vertex payload (8x fewer
bytes by count). This is calculated transfer volume, not a new live capture.
No p50/p95/p99 or FPS claim is made because the local run did not provide
controlled frame-time instrumentation.

Checks: `cargo test --locked --offline -p beta-viewer` passed (17 library and
47 viewer tests plus doc tests); `cargo clippy --locked --offline -p
beta-viewer --all-targets -- -D warnings`, `cargo fmt --all -- --check`, and
`python3 tools/check.py` passed (214 Python tests, 18 opt-in skips, workspace
format/check/clippy/all-target/doc/all-target tests). The requested Xvfb
command `env -u WAYLAND_DISPLAY xvfb-run -a timeout 10s cargo run --locked
--offline -p beta-viewer` returned without a diagnostic; no screenshot,
controlled timing sample, or manual interaction evidence was collected. No
fluid geometry/material, transparency policy, movement, world, fixture, oracle,
queue, or shared behavior was changed; the FLUID-RENDER-001 transactionality boundary was clarified in its task contract.

### FLUID-RENDER-001-A01 follow-up review fixes (pending acceptance)

Amended the card's transactionality boundary to require coherent fluid CPU
mesh/cache and GPU buffer-pair publication. Edits now operate on candidate
BlockScene/SceneChunk state and cloned CPU mesh caches; dirty chunk GPU meshes
and both fluid GPU buffers are prepared before the candidate CPU/GPU state is
published. Opaque chunk GPU atomicity is outside the task guarantee, though
this path also stages those replacements before publishing them. `fluid_gpu_layout` now checks six-vertex quads, checked packed-vertex
and u32-index byte multiplication, the 128 MiB bounds, and conversion to the
u32 draw count before buffer preparation. Initial and rebuilt fluid buffers
share this validation path. Added a distinct overlapping-depth sorter test.

Follow-up checks: `cargo test --locked --offline -p beta-viewer` passed (17
library + 49 binary tests + doc tests); beta-viewer clippy `-D warnings`,
format check, and `git diff --check` passed. `python3 tools/check.py` passed
(214 Python tests, 18 opt-in skips, workspace formatting/check/clippy/all
unit/example/doc tests).

Smoke evidence is inconclusive. The agreed command
`env -u WAYLAND_DISPLAY xvfb-run -a timeout 10s cargo run --locked --offline
-p beta-viewer` ended with exit 124 because timeout stopped the still-running
process; its retained output contains only compile and launch messages. A
separate six-second Xvfb capture reported `capture=0`, `viewer_exit=143`, but
the captured root image is black and is not evidence of visible scene output.
Another Xvfb attempt retained server diagnostics: unable to bind listening
sockets and `/tmp/.X11-unix` ownership prevented server startup. Artifacts are
under `artifacts/fluid-render-smoke/`. No successful visual smoke or timing
percentiles are claimed. Status remains pending independent acceptance.

### LIGHT-UPDATE-001-A01

Implemented bounded in-memory relighting using the frozen API from Codex
commit `f29c2b4`: `relight(changed, max_visited_cells, material)`. Candidate
scene state is validated before publication; the result reports sorted light
updates, dirty chunks, and unloaded boundary cells. Viewer interaction now
relights the candidate before synchronizing scene chunks and rebuilding CPU
opaque/fluid meshes. Queue-limit failure is atomic.

Checks: `cargo fmt --all`; `cargo test --locked --offline -p beta-core --lib`
(86 passed); `cargo test --locked --offline -p beta-viewer --lib` (17 passed).
Native C01 fixture/oracle and world guards were unchanged. The package remains
pending acceptance: full five-case native fixture parity and bounded edge
propagation still need correction. Emissive transitions and persistence remain
outside this package. Follow-up fixed viewer synchronization so every relit
cell updates candidate `scene_chunks`, rather than only the edited cell.

### LIGHT-UPDATE-001-A01 — bounded C01 parity

Реализация доведена до bounded C01 parity. `BlockScene::relight` строит
candidate state и публикует его только после успешного обхода; queue-limit и
ошибки материала остаются atomic. Native availability проверяется по полному
footprint чанков, пересекающих `x-1..x+1,z-1..z+1`, включая диагональные
чанки. Это воспроизводит native пропуск целого `(x,z)` столбца при отсутствии
любого чанка footprint и исправляет `edge-x31`.

Проверки: `cargo test -p beta-core --test light_update_fixture -- --nocapture`
→ PASS, all five C01 scenarios across 4 test functions; `cargo test -p
beta-core --lib block::tests` → PASS, 11 tests; `cargo fmt` и `cargo clippy -p beta-core --all-targets --
-D warnings` → PASS; `python3 tools/check.py` → PASS. Source-world hashes,
native fixtures и oracle files не изменялись.

Ограничения: native LIFO/coalescing очереди регионов и общая height-map
propagation пока не реализованы полностью; parity заявлена только для
bounded C01 probes. Emissive transitions и persistence остаются вне этого
пакета.

### WORLD-SELECT-001-A01 — read-only world chooser

Добавлен `beta_viewer::world_select`: bounded discovery immediate Prism save
directories, level.dat parsing через `beta_core::world`, deterministic sorting,
disabled launch reasons, spawn-centered dynamic 5×5 chunk/region validation,
negative coordinates, Select/Activate/Cancel state и fresh artifact snapshots.
Snapshot verifies every regular non-symlink source pin before and after copying,
checks copied hashes, and writes the existing loader markers/manifest. Source
saves are never written.

Commit: see the A01 commit below. Checks: `cargo test --locked --offline -p
beta-viewer --lib` → 19 PASS; `cargo clippy --locked --offline -p beta-viewer
--all-targets -- -D warnings` → PASS; `cargo fmt --all`; `git diff --check` →
PASS. Limitations: the current graphical event loop remains on the historical
preview startup path; chooser APIs and snapshot boundary are implemented and
ready for Codex C02 integration review.

### WORLD-SELECT-001-A02 — visible chooser and selected-world startup

Completed the visible main-menu and rendered world-list flow before scene or
terrain mesh loading. Invalid rows remain visible with their launch reason and
cannot activate. Users navigate with arrows, select by pointer, activate with
Select/Enter/S, and cancel with Escape or the visible Cancel button. Normal
startup loads only the explicitly selected disposable snapshot through
`load_scene_for_selected_world_with_edit_data`; dynamic positive/negative
McRegion mapping is used and the historical `scene.tsv` is not read. There is
no automatic world launch or fixed-world fallback.

Hardened `snapshot` against caller-supplied traversal folder names. Added tests
for deterministic tie sorting with malformed saves, symlinked save exclusion,
changed-source rejection before copying, symlink and traversal snapshot
rejection, successful disposable output, and unchanged source bytes/entries.

Checks: `cargo fmt --all` → PASS; `cargo test --locked --offline -p beta-viewer`
→ PASS (31 library + 51 viewer tests + doc tests); `cargo clippy --locked
--offline -p beta-viewer --all-targets -- -D warnings` → PASS. Coordinator
provided isolated Xvfb guidance and verified main-menu → world-list → cancel/
quit plus explicit world selection → game preview; source hashes remained
unchanged. Follow-up safety review hardened public snapshot pin validation:
only `level.dat` and canonical `r.<i32>.<i32>.mcr` names are accepted, duplicate
pins are rejected before output creation, discovery refuses a symlinked region
root, and metadata/region bytes are checked against their pins before use.
Read failures disable the save. Regressions cover unsafe/duplicate pins,
symlinked region roots, and valid compressed metadata ordering by LastPlayed.
No native pixel-parity claim is made. Exact title panorama/menu presentation
remains outside A02.

## MENU-PARITY-001-A01 — native menu presentation

Replaced the temporary flat-color/pixel-font chooser presentation with the pinned Beta 1.7.3 menu assets. `gui/background.png`, `gui/gui.png`, `font/default.png`, `title/mclogo.png`, and `lang/en_US.lang` are loaded from the local pinned client JAR after checking its SHA-256; each menu resource is checked against the C01 resource hash and expected dimensions. The resources are combined into a transient in-memory atlas and uploaded to the GPU. No original assets are extracted to disk or committed. GUI scale comes from the pinned instance's `minecraft/options.txt` (`guiScale:0` means auto; 1–3 are fixed); the `BETA_MENU_GUI_SCALE` and `BETA_MENU_WINDOW_SIZE` environment overrides exist for controlled smoke profiles.

The main menu now uses the audited 32px tiled background, two native logo regions, native GUI button atlas rows and hover/normal/disabled states, localized labels, bitmap font alpha metrics and shadow passes. The world list uses native scaled coordinates, 36px rows, native selection outline and button grid. The chooser window is resizable; layout and physical-pointer hit testing follow the configured GUI scale and ceil-sized logical viewport. Singleplayer, Quit, row selection, Select, double-click activation, arrows, Cancel and Escape remain in-memory; Enter on the world list does not activate a save. The save catalog and explicit disposable-snapshot boundary are unchanged.

Checks: `cargo test --locked --offline -p beta-viewer --all-targets` → PASS (31 library, 53 binary, 4 example tests); `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`, `cargo fmt --all -- --check`, and `git diff --check` → PASS. `cargo build --locked --offline -p beta-viewer` → PASS. Matched-profile Xvfb smokes at 854×480/scale1 and 1280×720/scale3 both passed main menu → world list → Escape to menu → quit. Geometry was inspected against those native profiles. The labels still show visible glyph spacing/shape differences at scale1, and the logo birthday overlay plus title/version/footer decorations are not rendered. These are remaining A01 work; no native pixel-parity claim is made. Smoke images and logs remain ignored under `artifacts/`.

Known limits: pinned C01 records Beta 1.7.3's tiled `/gui/background.png`, not a panorama; the renderer follows that native evidence. A01 remains in progress. The unresolved GUI-scale-3 world conversion row remains open. Multiplayer, Mods, Options, and world rename/delete/create buttons are presented but their actions are not implemented; they require separate tasks.

### 2026-11-10 follow-up — confirmed native font and main-menu text

The coordinator reviewed and cherry-picked the isolated font/title/footer fix
as `706cef6` into `agy/development`. Pinned `sj` bytecode establishes that
glyph display lists draw a 7.99×7.99 quad from the complete 8×8 atlas cell and
advance independently by the alpha-scanned width; the Rust renderer had
compressed each image quad to the advance width. The correction separates
rendered cell size from advance and preserves the native one-pixel advance for
transparent glyph cells. Pinned `fu.a` bytecode confirms the shadowed
`Minecraft Beta 1.7.3` title at `(2,2)` in `0x505050`, and the white copyright
footer at `(scaledWidth-stringWidth-2, scaledHeight-10)`; both are now drawn.

On the equivalent isolated implementation commit `96c9f99`,
`cargo test --locked --offline -p beta-viewer --bin beta-viewer menu::tests`
passed all 6 menu tests, including exact glyph geometry/advance and
title/footer geometry/color checks. `cargo fmt --all -- --check`,
`cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`,
and `git diff --check` passed. The implementation in agy is commit `706cef6`.

Open limits: no paired native/Rust pixel capture was performed; the
date-dependent/random splash over the logo remains unimplemented; the
GUI-scale-3 conversion-world row is still an unresolved C01 observation and
is not treated as fixed. A01 is not done.

### 2026-11-10 follow-up — scale1 smoke capture readiness

The recorded all-black `artifacts/menu-parity-gui1/main-menu.png` was not
repeatable in six fresh scale1 viewer starts using the old 0.4-second
single-capture delay. With that delay removed, the readiness probe observed two
black X11 captures before the first rendered menu pixels appeared. The black
image SHA-256 is
`f2d381d012b13db621e6f207006257cd49c8b4670cb2d7785e3f24774eda351d` (mean
pixel intensity 0); the six fresh main-menu captures were byte-identical with
SHA-256 `f29dd7b160804e277998464f12e5de851a1e7aa51238e5633766785c257f8617`
(mean 0.388556). The profile was 854×480 physical/logical at GUI scale 1, so
the layout dimensions are valid. The smoke harness originally treated a window
title as readiness and captured once; it now retries until an X11 capture has
nonzero mean pixel intensity or fails after five seconds. The report records
capture attempts per page. Unit tests cover retry and persistent-black timeout.

Checks: `cargo test --locked --offline -p beta-viewer --bin beta-viewer
menu::tests` → 6 PASS; `cargo fmt --all -- --check` → PASS;
`cargo clippy --locked --offline -p beta-viewer --bin beta-viewer -- -D
warnings` → PASS; `cargo build --locked --offline -p beta-viewer --bin
beta-viewer` → PASS; `python3 -m unittest tests.python.test_viewer_smoke -v`
→ 2 PASS; `python3 -m py_compile tools/viewer_smoke.py
tests/python/test_viewer_smoke.py` → PASS; full viewer all-target tests → 31
library + 56 binary + 4 example tests PASS; scale1 Xvfb smoke → PASS for main
menu → world list → cancel → quit. With the readiness loop enabled, the main
menu required three captures before pixels appeared; world list and cancel
each rendered on the first capture.

This is treated as a capture-readiness race pending paired native/Rust frame
comparison; it does not establish whether an end user can observe a transient
black frame at startup. MENU-PARITY-001-A01 remains in progress: paired native
pixels are still missing, the date-dependent splash remains unimplemented, and
the scale3 conversion-world row remains unresolved. Other menu action buttons
remain presentation-only.

## WATER-MOVE-001-A01 — bounded water movement core

Added `beta_core::motion::water_travel` over a bounded caller-supplied map of
water cells (IDs 8/9) and solid collision boxes. The implementation preserves
the native query and travel order for the frozen synthetic corpus; the contact
box first contracts vertically by 0.4 through `eq.b(0,-0.4,0)`, then contracts
all six faces by 0.001 through `eq.e(0.001,...)`. No world reads or viewer
controller scheduling are included. Unsupported block IDs and over-limit input
are rejected before mutating the motion state.

Checks: `cargo test --locked --offline -p beta-core --test
water_movement_fixture -- --nocapture` → PASS (2 tests; all 72 ordered states
match every raw field, plus atomic rejection checks); `cargo test --locked
--offline -p beta-core --all-targets` → PASS; `cargo clippy --locked --offline
-p beta-core --all-targets -- -D warnings` → PASS; `cargo fmt --all -- --check`
and `git diff --check` → PASS. Scope remains the seven frozen synthetic water
scenes; this does not claim local-player/controller behavior, lava, drowning, or
arbitrary world/environment queries.

## SAVE-001-A02 — bounded viewer session save+reload через принятые beta-core примитивы (эта сессия)

- Задача: `SAVE-001-A02`; worktree `/home/andrew/173st/save-a02`, ветка
  `agents/save-a02`; модель Muse Ember 1.1 Free (opencode), без
  делегирования. Принятые предпосылки SAVE-001-C01 (native oracle/runner) и
  SAVE-001-A01 (`beta_core::save`, `region_edit::replace_native`,
  `save_core_probe`, коммит `23fb147`) не переоткрывались; C02 не выполнялась.
  Чужие worktree, refs и status-JSON не трогались.
- **SHA коммита с кодом: `1c8b845917d749507cee7dc3b5102683e1bd7ad7`**
  (`SAVE-001-A02: bounded viewer session save+reload via native primitives`).
  Этот handoff записан следующим коммитом; его SHA выводится Git.
- Прочитаны полностью `docs/tasks/SAVE-001.md` (раздел A02),
  `AGENTS.md`, `docs/workflow.md`, обе handoff-цепочки, `tools/parity/save_run.py`,
  `tools/oracle/save_corpus.py`, `SaveVerify.java`, `save_core_probe.rs` (A01)
  и существующие viewer save-модули/тесты. Набор полей native player writer
  сверен `javap -p -c` по `sn/ls/gs` закреплённого JAR (только чтение).
- Файлы (только разрешённые карточкой): `crates/beta-viewer/src/player_inventory_save.rs`,
  `save_compositor.rs`, `save_transaction.rs`, `save_publish.rs`,
  `crates/beta-viewer/src/lib.rs` (экспорт `save_publish`),
  `crates/beta-viewer/src/main.rs`, новые
  `crates/beta-viewer/examples/save_probe.rs`,
  `crates/beta-viewer/tests/save_viewer_session.rs`, этот handoff.
  `save_snapshot.rs`, `save_metadata.rs`, beta-core, tools/oracle/parity,
  fixtures и Cargo/lockfile не изменялись; существующие `save_*.rs` тесты
  не переписывались (адаптированы только unit-тесты внутри изменённых
  модулей, где прежние ожидания противоречили native-семантике).
- Что сделано:
  - `player_inventory_save`: новый bounded native writer
    (`with_level_player_state_native`) поверх `beta_core::save::with_supported_player_fields`:
    Pos — сохранённая eye point (`saved_eye_position`: `feet.y + f64::from(1.62f32)`),
    Health/Air/Fire/main inventory 0–35, armor и прочие слоты opaque; после
    записи Player прунится к 18 полям цепочки `gs.d` (`sn.e`+`ls.b`+`gs.b`),
    поэтому `Score` и прочие неподдерживаемые поля native writer теряет —
    как зафиксировано в C01. Generic `with_level_player_state` сохранён
    без изменений для существующих вызывающих и их тестов.
  - `save_compositor`: обе точки входа переведены на native-примитивы
    (`with_native_chunk_fields`, `replace_native` с native allocation
    policy и `allocation_delta_bytes` в результате). Allowlist block-ID и
    scan-проверка HeightMap сняты (native `to.a` пишет любые ID; height
    двигается инкрементально как в A01); пустые `TileEntities`/`Entities`
    принимаются в обоих native-представлениях (Byte list у native writer,
    Compound у старых синтетических). Добавлены строгий
    `compose_native_chunk_save` (пустые Entities/TileEntities, без
    неизвестных chunk-тегов, `LastUpdate` от уровня) и `diff_block_edits`.
  - `save_transaction`: новый `prepare_native` — chunk-правки через strict
    native compositor, player — через native writer, метаданные
    `version=19132`/`LastPlayed=now_ms`/`SizeOnDisk=source+delta`;
    block-only (`player=None, metadata=None`) уровень не переписывает.
    Старый `prepare` сохранён по сигнатуре, но тоже идёт через native
    player writer и native-backed compositor.
  - `save_publish` экспортирован из `lib.rs` и пишет `level.dat` через
    `beta_core::save::gzip_nbt`; staged snapshot → fsync дерева →
    renameat2 NOREPLACE → fsync родителя (как раньше, все publish-тесты зелёные).
  - `save_probe` (пример, строгий протокол `save_run.py`): frozen corpus со
    stdin, pristine/case markers и хеши до/после, первая правка через
    `prepare_native`+`publish_copy` в `published-1`, reload Rust-loader'ами,
    retained Level NBT + first-save файлы, вторая правка (block (4,10,4),
    Health 18) через второй publish из первой копии, reload снова; строки
    накапливаются в памяти — поздняя ошибка даёт пустой stdout, exit 2
    (проверено вручную: битый corpus → exit 2, stdout 0 байт).
  - Viewer save action в `main.rs` (F6): только при закрытых
    inventory/crafting/furnace экранах; сначала read-only сверка Prism
    источника с pins снимка, проверка, что копия — `world-select-*` снимок
    под `artifacts/viewer` и не пересекается с источником; снапшот
    нормализуется в `region/`-раскладку (`save-source-<n>`), живые чанки
    диффятся к снапшоту, всё публикуется новым sibling'ом
    `world-save-<n>`; источник и снапшот никогда не пишутся.
- Локальный манифест источника: в этой worktree `artifacts/` отсутствовал;
  `artifacts/user-world-postplay.sha256` (ignored, не коммитится) воссоздан
  из `source_manifest` в принятом `tests/fixtures/save/audit.json` после
  проверки, что все шесть файлов Prism-мира совпадают с ним по размеру и
  SHA-256. Runner фиксирует равенство манифеста before/after.
- Точные команды и результаты на чистой ревизии `1c8b845`:
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (все targets, 0 failed; lib 130, binary 242 passed/3 ignored, включая
    прежние `save_publish*`/`save_restart`/`save_metadata` и новый
    `save_viewer_session`: publish+reload+second save+restart-child,
    atomic failure, NOREPLACE-гонки, Score-prune, armor opaque);
  - `cargo test --locked --offline -p beta-core` → **PASS** (25 targets ok);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - `python3 tools/parity/run.py save --strict` → **pass, exit 0**:
    `mismatch_count=0`, 3 cases, `rust_dirty=false`, `rust_revision=1c8b845…`,
    `source_manifest == source_manifest_after`, cross-verify native
    `SaveVerify` по всем трём Rust first-save копиям — `ok` (player/chunk
    cross-load + вторая native правка), отчёт
    `artifacts/parity/save/run-f54wiiaf/report.json`;
  - `python3 tools/parity/verify_report.py <report> --protocol` → **PASS**
    (mutations rejected=9, ignored=1 — timestamp);
  - `python3 tools/oracle/save_compositor_native_check.py` и
    `save_transaction_native_check.py` → **PASS** (прежние примеры и их
    native-проверки через qj не сломаны рефакторингом);
  - полный `python3 tools/check.py` намеренно не запускался (запрещён
    назначением; его выполняет координатор/C02).
- Что доказано: strict save проходит с обеими сторонами на чистой ревизии:
  канонические строки Rust совпали с native.tsv по всем трём кейсам
  (exact Level hash, player projection, logical region slots), а pinned
  native classes перечитали и продолжили каждую Rust-записанную копию.
  Viewer-тесты доказывают sibling-publish без мутации источника/снапshot,
  retained-first-save после второй публикации и перезагрузку в свежем процессе.
- Ограничения: по-прежнему bounded — один chunk/сценарий корпуса и один
  player compound; только правки ID без metadata/light (opacity/emission)
  изменений, иначе весь save отказывает атомарно; strict native path
  требует пустых Entities/TileEntities и отсутствия неизвестных chunk-тегов
  (legacy compositor unknown-теги сохраняет). F6-save не пишет production
  overwrite и не персистит сущности/мобов/dropped items/furnace tile state;
  GUI save-меню/title parity нет. В generic player updater неизвестные поля
  по-прежнему сохраняются (задокументированное отклонение legacy API), в
  native writer — прунятся к набору `gs.d`. Сжатые gzip/zlib байты с Java
  не совпадают (сравниваются decompressed payload/проекции). Нормализация
  F6 оставляет disposable `save-source-<n>` под `artifacts/viewer`.
  В `docs/tasks/status/agy.json` записи `SAVE-001` нет, и она не
  выдумывалась. Отметка `agent_session.py start agy` не ставилась: ветка
  `agents/save-a02` не совпадает с ожидаемой `agy/development`.
- Следующий шаг: координатору принять `1c8b845917d749507cee7dc3b5102683e1bd7ad7`
  (и следующий handoff-коммит) и выполнить C02: проверку diff/команд,
  `python3 tools/parity/run.py save --strict` + `verify_report --protocol`
  на чистой merged-ревизии, мутации C02, `python3 tools/check.py`.

## MODULARIZE-001-M1 (2026-12-16)

- Задача: MODULARIZE-001-M1 (подшаг MODULARIZE-001), исполнитель M1,
  worktree `modularize-a01b`, ветка `agents/modularize-a01b`, база `88b9b39`.
- Результат: `crates/beta-viewer/src/main.rs` механически разрезан на 9
  модулей; логика не менялась. Перенос проверен нормализацией текста: отличия
  только добавленные `pub(crate)`, импорты и переносы rustfmt (висячие
  запятые). `mod tests` (1739 строк) и `mod viewer_save_tests` (47 строк)
  остались в main.rs и побайтово идентичны прежним.
- SHA результата: `92943144fbc1485fcdbb8d9594a3d2dddd498329` (коммит `MODULARIZE-001-M1: split viewer main.rs into modules`); это обновление handoff идёт отдельным коммитом поверх.
- Файлы и строки:
  - `main.rs` 10516 → 7120: остались `mod`-объявления, `TERRAIN_HASH`,
    `HUD_NOTICE`, `MENU_SHADER`, `main`, `run`, `struct App`, оба `impl App`,
    `mod viewer_save_tests`, `mod tests`;
  - новые: `atlas.rs` 328, `client.rs` 724, `edit_support.rs` 275,
    `gpu.rs` 352, `mesh_cache.rs` 419, `render.rs` 237, `save_ui.rs` 68,
    `scene_loader.rs` 560, `tick_world.rs` 500.
- Точные команды и результаты:
  - `cargo check --locked --offline -p beta-viewer --all-targets` → **PASS**
    (0 ошибок, 0 предупреждений);
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**
    (все targets ok, 0 failed; binary: 292 passed, 3 ignored);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS**;
  - `cargo fmt --all -- --check` → **PASS**;
  - `git diff --check` (и `--cached`) → **PASS**;
  - `python3 tools/check.py` намеренно не запускался (запрещён назначением).
- Что доказано: набор тестов не менялся (тестовый код не переносился и
  побайтово совпадает), компилятор и clippy чистые, форматирование rustfmt.
- Ограничения: в девяти новых модулях стоит минимальный `use crate::*;` плюс
  явные импорты соседних модулей; M2 заменит wildcard на явные списки. App и
  его методы, save-тесты и все тесты по условию остались в main.rs. Ни один
  целевой диапазон не пропущен и не оставлен из-за неоднозначности.
- Следующий шаг: M2 — per-file cleanup wave: явные импорты вместо
  `use crate::*`, чистка `pub(crate)` до фактически нужной видимости,
  разложение оставшихся тестов по модулям.

## MODULARIZE-001-M2-mesh (2026-12-16)

- Задача: MODULARIZE-001-M2-mesh (подшаг MODULARIZE-001, волна M2; только
  cleanup `mesh_cache.rs`, move-only). Worktree `m2-mesh`, ветка
  `agents/m2-mesh`, база `ca9fa89` (`codex/verification` после M1). Модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Владение: только
  `crates/beta-viewer/src/mesh_cache.rs` и эта запись; `main.rs`, другие
  модули, fixtures и docs не трогались. `config/local.toml` присутствует;
  полный `tools/check.py` намеренно не запускался.
- SHA результата: `76195e07041d8b4bbfef52930b1f5179aa7b1c25` (коммит
  `MODULARIZE-001-M2-mesh: explicit imports and minimal visibility in mesh_cache`);
  это обновление handoff идёт отдельным коммитом поверх.
- Файлы: `crates/beta-viewer/src/mesh_cache.rs` (+7/−2),
  `docs/handoffs/agy.md`.
- Что сделано:
  - `use crate::*;` заменён явными импортами ровно используемых имён:
    `std::collections::BTreeMap`;
    `beta_core::{chunk::split_block_coord, light::LightDimension}`;
    `beta_view::{Mesh, Scene, SceneChunk, fluid::Mesh as FluidMesh}`;
    `wgpu::util::DeviceExt`;
    `crate::render::{native_packed_vertex_color, saved_vertex_brightness}`.
  - Видимость: каждый `pub(crate)` элемент проверен по одному (временно
    приватный → `cargo check --all-targets`). Единственный сужаемый —
    `ChunkPortalMeshCache`: теперь приватный (имя используется только внутри
    модуля как тип поля `PreparedPortal::cache` и возврата
    `build_portal_mesh_cache`; снаружи не называется, clippy чистый).
    Остальные 21 функцию/тип/структуру и их поля оставить `pub(crate)`
    обязательно: потребители в `main.rs`, `scene_loader.rs`, `gpu.rs` и
    тестах `main.rs`.
  - Мёртвых импортов нет. Дублирующихся helper'ов с побайтово одинаковым
    поведением нет: `join_fluid_cache` и `join_fluid_cache_with_updates` не
    взаимозаменяемы без правки вызывающих в `scene_loader.rs`/`main.rs`,
    поэтому обе оставлены.
  - Тесты mesh-кэшей остаются в `mod tests` `main.rs`: их перенос в
    `#[cfg(test)]` этого модуля требует правки `main.rs`, который вне
    владения M2. Имена тестов не менялись.
- Точные команды и результаты:
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**,
    exit 0 (lib 173 passed; bin 292 passed, 3 ignored; все
    integration/example targets ok, 0 failed — те же числа, что до изменения);
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS**, exit 0;
  - `cargo fmt --all -- --check` → **PASS**, exit 0;
  - `git diff --check` → **PASS**, exit 0.
- Ограничения: сужена видимость только одного элемента; логика, порядок и
  тела функций не менялись. Тесты mesh-кэшей не перенесены в модуль
  (`main.rs` вне владения). `docs/tasks/status/agy.json` не изменялся.
- Следующий шаг: координатору принять `76195e07…` и handoff-коммит; M2
  продолжается для остальных модулей своими исполнителями.
## MODULARIZE-001-M2-scene (2026-12-16)

- Задача: MODULARIZE-001-M2-scene, исполнитель M2, worktree
  `/home/andrew/173st/m2-scene`, ветка `agents/m2-scene`, база `ca9fa89`
  (`codex/verification` после M1). Модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Владелец только `crates/beta-viewer/src/scene_loader.rs`;
  чужие worktree/refs, `main.rs`, другие модули, фикстуры и `docs/tasks/status`
  не трогались. `config/local.toml` присутствует.
- Результат: **PASS**. `use crate::*;` заменён явным списком; `pub(crate)`
  сужен до минимума, который компилируется с фактическими потребителями;
  поведение и набор тестов не менялись.
- **SHA коммита с кодом: `7e47c0b985f3fc283fe24fb22f4a83ca4a6bc0f8`**
  (`MODULARIZE-001-M2-scene: explicit imports and visibility cleanup in scene_loader`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Прочитаны полностью: `docs/tasks/MODULARIZE-001.md`, `AGENTS.md`,
  `docs/workflow.md`; просмотрены handoff M1 и `main.rs`/`client.rs` как
  потребители.
- Файлы: `crates/beta-viewer/src/scene_loader.rs` (только импорты и видимость,
  11 вставок / 2 удаления), этот handoff.
- Что изменено:
  - wildcard `use crate::*;` заменён на `use crate::{...}` с полным списком
    фактически используемых имён (типы, функции, модули и макросы
    `log_debug!`/`log_info!`/`log_warn!`); явные импорты `atlas` и `mesh_cache`
    сохранены. Список идёт через корень крейта (фасад `main.rs`), потому что
    импорт напрямую из модулей сделал бы часть импортов `main.rs` неиспользуемыми,
    а `main.rs` вне владения этой сессии.
  - `ClimateTintCache::sampler` сужен `pub(crate)` → private (используется только
    внутри модуля). Остальные `pub(crate)` оставлены, т.к. реально используются:
    `main.rs::run` (`prism_instance_path`, `client_jar_path`,
    `configured_gui_scale`, `chooser_window_size`), `client.rs` (`load_world_app`),
    поле `App::climate_cache` и тесты `main.rs` (`ClimateTintCache`, `new`,
    `tint`, `cells`, `local_world_manifest_path`).
  - Мёртвых импортов нет: `cargo check`/clippy без предупреждений. Байт-идентичных
    дубликатов локальных helper'ов не найдено: `terrain_path`/`client_jar_path`/
    `prism_instance_path` различаются по ключам и логике с `local_client_jar` в
    тестах `hud.rs` и `terrain_path` в `tests/world_create.rs`; оставлены как есть.
  - Тесты, относящиеся к scene loading (`cached_climate_tints_match_fresh_sampling_and_reuse_coordinates`,
    ignored `benchmark_climate_cache_on_repeated_chunk_rebuild`,
    `local_world_manifest_is_shared_by_sibling_worktrees`), остаются в `mod tests`
    файла `main.rs` без переименования: перенос требует правки `main.rs`, что
    запрещено владением M2-scene. Своего `#[cfg(test)]`-блока в модуле нет.
- Точные команды и результаты (на итоговом дереве):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**:
    все targets ok, 0 failed; lib `173 passed`, binary `292 passed; 3 ignored`,
    интеграционные/примеры тоже ok.
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS** (0 предупреждений).
  - `cargo fmt --all -- --check` → **PASS**.
  - `git diff --check` → **PASS** (exit 0).
  - промежуточно: `cargo check --locked --offline -p beta-viewer --all-targets`
    → PASS, 0 ошибок/предупреждений.
  - полный `tools/check.py` намеренно не запускался (запрещён назначением).
- Ограничения: сужение видимости ограничено тестами в `main.rs` — после
  переноса climate/manifest тестов в модуль `new`, `tint`, `cells` и
  `local_world_manifest_path` можно будет сделать приватными; сейчас это
  сломало бы сборку тестов. Импорт через корень крейта сохраняет зависимость
  модуля от фасада `main.rs`; канонические пути будут возможны после чистки
  импортов `main.rs`. Переносов тестов в этой сессии нет по той же причине.
- Следующий шаг: координатору принять `7e47c0b985f3fc283fe24fb22f4a83ca4a6bc0f8`
  (и handoff-коммит поверх), затем в последовательном шаге распределения тестов
  перенести scene-loading тесты в `scene_loader.rs`, сузить оставшиеся
  `pub(crate)`, убрать неиспользуемые импорты `main.rs` и перевести
  `scene_loader.rs` на канонические пути модулей.

## MODULARIZE-001-M1b (2026-12-16)

- Задача: MODULARIZE-001-M1b (возобновление прерванного прогона), исполнитель
  M1b, worktree `/home/andrew/173st/modularize-a01c`, ветка
  `agents/modularize-a01c`, база/возобновление с WIP `68c9a59`. Владелец:
  `crates/beta-viewer/src/{main,entities,frame,init,input,interact,tick,meshing,save_ui,client}.rs`
  и эта запись. Чужие worktree/refs, `docs/tasks/status`, тесты не трогались.
  Модель DeepSeek V4.1 Flash (opencode), без делегирования.
- Результат: **PASS**. Оставшиеся `impl App`-методы `main.rs` механически
  разложены по модулям; `main.rs` больше не содержит `impl App`. Перенос
  побайтовый: 39/39 методов из базы WIP найдены, тела совпадают с точностью до
  `pub(crate) `, отступов и переносов rustfmt (сверка нормализованным текстом);
  `mod tests` (1740 строк) и `mod viewer_save_tests` (48 строк) побайтово
  идентичны прежним. Логика не менялась.
- **SHA коммита с кодом: `1bcfde3411fca79e6253e80c14b2783cad769a97`**
  (`MODULARIZE-001-M1b: finish splitting remaining impl App into modules`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Шаг 1, оценка WIP `68c9a59`: `cargo check --locked --offline -p beta-viewer
  --all-targets` → **FAIL**: 38 × E0624 «method is private» (вызовы методов
  между одноуровневыми модулями: `frame`, `interact`, `mining_increment`,
  `update_aimed_target`, `tick_*`, `spawn_supported_drop*`, `handle_window_event`,
  `init`, `screen_open` и др.). Других ошибок не было. `cargo test` на WIP
  отдельно не запускался: та же цель не компилировалась, поэтому test упал бы
  на этой же сборке. Это чисто механическая поломка видимости; логика WIP не
  откатывалась: WIP-переносы 30 методов в `entities/frame/init/input/interact/tick`
  приняты после сверки с базой.
- Что сделано:
  - WIP-модули: всем `impl App`-методам добавлен `pub(crate)` (вызовы из
    соседних модулей и `client.rs`); поведение и тела не менялись.
  - `tick.rs`: перенесены `note_random_report`, `schedule_sand_after_edit`
    (план A08; вызываются из `tick.rs`/`interact.rs`).
  - `meshing.rs` (новый файл, план A09 `meshing.rs`): перенесены
    `rebuild_dirty_chunks`, `prepare_portal_meshes`, `publish_portal_meshes`,
    `upload_dirty_meshes`; добавлен `mod meshing;` в `main.rs`.
  - `save_ui.rs` (план, save-методы): перенесены `save_disposable_copy`,
    `save_disposable_copy_inner`; добавлен `impl App`.
  - `client.rs` (целевая раскладка): перенесён `render_menu_overlay`; добавлен
    `impl App` и импорт `depth` + `wgpu::util::DeviceExt`.
  - `main.rs`: импорты save-хелперов, нужные только тестам, перенесены в
    существующий `#[cfg(test)] use crate::{...}`; `save_level_long` из
    `main.rs` убран (в `main.rs` не использовался). `main.rs` оставлен с
    `mod`-объявлениями, импортами, константами, `main`, `run`, `struct App`,
    `mod viewer_save_tests`, `mod tests`. Тесты не переносились.
- Файлы и строки (итог):
  - `main.rs` 2762 → **2144** (до возобновления WIP; в базе WIP `68c9a59^`
    было 7120): 403 строки не-тестового кода + 1740 `mod tests` + 48
    `viewer_save_tests` (с учётом `#[cfg(test)]`/пустых строк);
  - `entities.rs` 353 (без изменений по строкам, только `pub(crate)`);
  - `frame.rs` 1106 (только `pub(crate)`);
  - `init.rs` 990 (только `pub(crate)`);
  - `input.rs` 485 (только `pub(crate)`);
  - `interact.rs` 762 → 765 (rustfmt-перенос сигнатуры `interact` из-за
    `pub(crate) `);
  - `tick.rs` 680 → 742 (+62: два метода и `pub(crate)`);
  - `meshing.rs` новый, 232;
  - `save_ui.rs` 68 → 326 (+258: два save-метода);
  - `client.rs` 724 → 810 (+86: `render_menu_overlay`, импорты; остальное —
    существовавший код M1).
- Точные команды и результаты (итоговое дерево):
  - `cargo test --locked --offline -p beta-viewer --all-targets` → **PASS**,
    exit 0: lib `173 passed`, binary `292 passed; 3 ignored`, все
    integration/example targets ok, 0 failed — те же числа, что в handoff M1/M2;
  - `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings`
    → **PASS**, exit 0 (0 предупреждений);
  - `cargo fmt --all -- --check` → **PASS**, exit 0;
  - `git diff --check` → **PASS**, exit 0;
  - промежуточно: `cargo check --locked --offline -p beta-viewer --all-targets`
    → PASS, 0 ошибок/предупреждений; полный `tools/check.py` намеренно не
    запускался (запрещён назначением).
- Что осталось в `main.rs` намеренно: только `mod tests` и
  `mod viewer_save_tests` (перенос тестов — отдельный шаг A16 по условию
  «Do not move the tests yet»). Диапазонов `impl App` в `main.rs` не осталось;
  неоднозначных диапазонов нет. `meshing.rs` создан сверх шести WIP-файлов,
  потому что план (A09, целевая раскладка) назначает эти четыре метода именно
  ему, а `main.rs` по условию не должен содержать `impl App`.
- Ограничения: во всех затронутых модулях по-прежнему `use crate::*;` (M2
  заменит на явные импорты); `pub(crate)` выставлен всем `impl App`-методам
  модулей, а не минимальному набору (минимизация — M2); `frame.rs` остаётся
  монолитным оркестратором (подшаги A12a–A12e не делались); `save_ui.rs`
  содержит save-методы, но не save-тесты; комментарий в `client.rs` о том,
  что «задача не владеет main.rs», оставлен как был (не часть переноса).
- Следующий шаг: координатору принять `1bcfde34…` и handoff-коммит; затем M2
  (явные импорты и минимальная видимость по модулям) и последовательные
  подшаги A12 (frame → world_render/hud_ui/inventory_ui/container_ui), A13
  (input по arms) и A16 (распределение тестов, чистка `main.rs` до ~200 строк).

## DIMENSIONS-003-A02 — viewer: переключение измерения Overworld <-> Nether (эта сессия)

- Задача: `DIMENSIONS-003-A02` только (C02 приёмка не выполнялась).
  Worktree `/home/andrew/173st/nether-a02`, ветка `agents/nether-a02`;
  модель Muse Ember 1.1 Free (opencode), без делегирования.
  Предпосылки приняты и не переоткрывались: `DIMENSIONS-003-C01`
  (native Nether corpus, 30 кейсов), `DIMENSIONS-003-A01`
  (`WorldType::Hell` в beta-core, 30/30 байт-в-байт) и accepted
  DIMENSIONS-002 (`portal.rs`/`portal_runtime.rs`/`weather_runtime.rs`:
  f32 `timeInPortal`, события `portal.trigger`/`portal.travel`).
  Прочитаны полностью раздел A02 в `docs/tasks/DIMENSIONS-003.md`,
  handoff-и C01 (`docs/handoffs/codex.md`) и A01 (`docs/handoffs/agy.md`),
  `AGENTS.md`, `docs/workflow.md`. `config/local.toml` присутствует.
  Чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/тестами:
  `4eb571050cf40e31b2f390b09871224ab9c038d0`**
  (`DIMENSIONS-003-A02: viewer dimension switching via generated Nether window`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится Git.
- Файлы: `crates/beta-viewer/src/dimension_runtime.rs` (новый),
  `portal_runtime.rs` (аддитивно: contact/cooldown), `weather_runtime.rs`
  (dimension getter/setter), `main.rs` (модуль + поле `App`),
  `loader/registry.rs` (mapping hellsand 88). Из-за modularize-разреза
  (impl App и `save_disposable_copy_inner` больше не в `main.rs`)
  минимальная проводка в трёх соседних модулях: `tick.rs`
  (`Travel` -> switch, ~30 строк), `save_ui.rs` (save guard, 4 строки в
  начале `save_disposable_copy_inner`) и `scene_loader.rs` (init поля
  слота в `load_world_app` + `pub(crate)` у `build_section_mesh_cache`).
  `loader.rs` не менялся: helper для `ChunkData` из генератора живёт в
  `dimension_runtime.rs`. Этот handoff.

### Что сделано

- `dimension_runtime`: два слота `DimensionSlot { dimension,
  scene_chunks, block_scene }` в `DimensionRuntime` (Overworld-слот
  всегда есть, Nether — после первой генерации) плюс `active`.
  Валидация: dimension только 0/-1, ≤25 чанков на слот, координаты в
  границах окна. Неактивный слот хранится в памяти и никогда не
  перечитывается с диска (для Незера диска в срезе нет вообще).
- По `PortalEvent::Travel` (один раз за пересечение):
  `feet_to_sn` (явная конверсия feet <-> `sn.aM/aN/aO`: sn.y = feet.y +
  (double)(f32)1.62, как принятые save/load-пути; round-trip тест
  точный по битам) -> принятый `scale_travel` -> окно Незера 5x5 из
  `WorldMetadata.seed` через A01 `generate_chunk(..., WorldType::Hell)`
  вокруг `floor(scaled/16)` (существующий Nether-слот переиспользуется,
  только если его центр совпадает) -> `Scene`/`BlockScene` -> `Grid`
  (только ненулевые клетки, ≤819200) -> принятые
  `find_portal`/`make_portal`/`travel_via_portal` через `TravelEntity`
  (eye 1.62, pitch 0) с детерминированным `JavaRandom`:
  политика viewer записана в коде — seed = mix(world seed, from/to,
  битов scaled sn), потому что нативный `ur` сида не принимает.
  `TravelOutcome.writes` применяются к клону целевой `BlockScene`
  атомарно `apply_travel_writes` -> `apply_block_states`: все writes
  валидируются до мутации (id поддержан mapping-ом/AIR/портальным
  pass-ом 90, клетка загружена), дубли схлопываются last-wins;
  неподдерживаемый id откатывает весь переход (тест на revision).
  Позиция применяется новым `MotionController` (MotionState::new +
  сохранённый yaw, pitch = 0 в controller/camera/App).
- Контакт/cooldown аддитивно в `PortalRuntime`: зеркальный
  `PortalContactEntity` (accepted `portal_contact`, gs.S(): z>0 ->
  z=10, иначе inPortal=true), `tick_contact_cell` подаёт его результат
  в неизменённый accepted f32 `tick()`; без контакта z спадает на
  1/тик. После успешного перехода `arm_travel_cooldown()` ставит
  z=10, f32 `timeInPortal` не сбрасывается (остаётся 1.0 и спадает
  0.05/тик), ping-pong стоя в портале невозможен. `PortalRuntime`
  целиком не сбрасывается.
- Переключение: `weather_runtime.set_dimension`, `light_dimension`,
  `sky_subtraction` (Незер = 11 через accepted `sky_subtraction`),
  полная пересборка scene/mesh-кэшей и GPU-буферов на клонах до
  публикации; при ошибке на любом fallible шаге активный dimension,
  сцена и позиция не меняются (лог warn в tick).
- Чанки Незера: `ChunkData::from_raw` с metadata из A01 (нули),
  `sky_light = 0`, `block_light` только эмиттеры лава 10/11 и
  glowstone 89 = `emission_level` (15); распространения света нет
  (ограничение среза). Добавлен mapping hellsand 88 -> tiles [104;6]:
  tile подтверждён байткодом JAR (`uu.bd = new oa(88, 104)`, между
  hellrock 103 и glowstone 105).
- Возврат: Overworld-слот восстанавливается из памяти, по его Grid
  ищется/создаётся портал принятым teleporter-ом, масштаб обратный.
- Save guard: `ensure_save_allowed(active)` в начале
  `save_disposable_copy_inner`: при active dimension != 0 возвращает
  ошибку; Незер не пишется ни в `DIM-1`, ни в overworld region, ни в
  `level.dat`. Переход не сохраняется вообще.
- Тесты (не приёмка): слоты/неактивный слот, save guard, chunk_coord,
  точный round-trip feet<->sn, grid только ненулевые, portal
  find/create на малой сетке (обе стороны, yaw сохранён),
  teleporter seed детерминирован, атомарный откат по unsupported id,
  генерация Nether-слота (25 чанков, metadata/sky нули, block_light
  только эмиттеры), cooldown блокирует ping-pong, weather setter
  (sky=11, часы не сброшены).

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --all-targets
  -> PASS, exit 0: 33 test-target ok (bin 305 passed, 3 ignored; lib 173)
cargo test --locked --offline -p beta-viewer dimension
  -> PASS: 15 dimension-тестов в bin + weather setter + 2 фильтра по имени
cargo test --locked --offline -p beta-core
  -> PASS, exit 0 (все цели ok)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  -> PASS, exit 0
cargo fmt --all -- --check -> PASS
git diff --check -> PASS
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 tools/viewer_smoke.py --binary target/debug/beta-viewer \
  --enter-world --single-window --output artifacts/viewer-smoke-nether-a02
  -> PASS: same_window=true, 854x480; реальный load_world_app с init слота работает
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён
назначением); C02 не выполнялся.

### Ограничения

- Нет populate Незера: в окне нет glowstone (кроме принятого
  emission-правила), огня, грибов, lava springs — только terrain +
  Hell caves + lava sea + bedrock из A01.
- Нет чтения `DIM-1`: Незер всегда генерируется из seed вокруг точки
  перехода; окно только 5x5, потоковой загрузки нет, за окном чанков
  не существует. При переходе в другую область Nether-окно
  перегенерируется вокруг новой точки (старые writes окна теряются).
- Нет сохранения перехода: `DIM-1` не создаётся, `level.dat`/region не
  меняются, при активном Незере save запрещён guard-ом.
- Нет распространения света: block_light только на самих эмиттерах;
  sky_light везде 0.
- Cooldown z спадает только в тиках без контакта (viewer-порядок
  поверх принятого `portal_contact`; сам decrement в принятом core
  отсутствует), f32-семантика `tick()` не менялась.
- Мобы/drops/туман/небо Незера пиксельно не моделируются; смена
  dimension собрана из принятых моделей и помечена viewer-адаптацией
  (`Minecraft.m()` не исполнялся).
- Юнит-тесты — не доказательство приёмки: нужен C02 (parity nether +
  Xvfb smoke с реальным переходом).

### Следующий шаг

C02: `python3 tools/oracle/nether_corpus.py --live --write`,
`python3 tools/parity/run.py nether --strict`,
`python3 tools/parity/verify_report.py artifacts/parity/nether/run-*/report.json --protocol`,
`cargo test -p beta-core --locked --offline worldgen_hell`,
`cargo test -p beta-viewer --locked --offline dimension`,
`python3 tools/check.py`, `cargo build --workspace --all-targets --locked --offline`
плюс Xvfb smoke viewer. Координатору: принять
`4eb571050cf40e31b2f390b09871224ab9c038d0` и этот handoff.

## PRESENT-006-A01 — нативные HUD P4d оверлеи: портал, оттенок сна, popup предмета (эта сессия)

- Задача: `PRESENT-006-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/present006-a01`, ветка `agents/present006-a01`, база
  `5659afe`. Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся.
  `config/local.toml` присутствует; JAR только читался.
- Предпосылка `PRESENT-006-C01` принята и не переоткрывалась: в этой ветке
  лежат `404418d` (audit/fixtures/guard-тесты) и `1dce303` (handoff). Фикстуры
  не изменялись, SHA-256 до и после работы:
  `portal.tsv 60c41aa4d7016fd529999b147e33dffb0a3f71a7331b8e59c9c796db103ce5e8`,
  `damage.tsv 3929e67f5f63d10e566338da476ffe90d25652e43ee46d9bd25e42d5e0069bb7`,
  `item_name.tsv 8a7aa1ebf37d7a6d22cbb99ab477b8184891c03132a21fda49f27a7aed956b0a`,
  `audit.json 1b1850cc2966865c43a4e6e3d7b3118461942b4dc0807ed7ad8c1060e257de7c`,
  `provenance.md b35a12d8bf9a7ebe995eb37547f98174eaa7e7c1191bfd997132fe2c6eb019a2`.
- **SHA коммита с кодом/тестами: `4e77eacae9af5e4c1c4843098a116c095e4878e6`**
  (`PRESENT-006-A01: native HUD P4d overlay state and portal draw wiring`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/PRESENT-006.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, handoff `PRESENT-006-C01` в
  `docs/handoffs/codex.md`, `tests/fixtures/hud_p4d/*`,
  `tools/oracle/hud_p4d_audit.py`, `tests/python/test_hud_p4d_audit.py`,
  `crates/beta-viewer/src/{hud_overlay,frame,main,init,gpu,render,hud,
  inventory_screen,portal_runtime,scene_loader,lib}.rs`,
  `crates/beta-view/src/portal.rs`; байткод `uq bb dc gs iz ix sn ls` сверялся
  `javap -p -s -c` из закреплённого JAR.

### Файлы

- `crates/beta-viewer/src/hud_overlay.rs` (аддитивно) — P4d-модель:
  `PortalOverlay`, `portal_alpha`, `TerrainUv`, `SleepTint`/`sleep_tint`,
  `ItemNamePopup`/`item_name_popup`/`item_name_anchor`, `HotbarPopup`,
  `P4dVertex`, `HudOverlayError` и raw-bits тесты против C01-таблиц.
- `crates/beta-viewer/src/frame.rs` (минимальная проводка) — `p4d_portal_vertices`
  и один draw портала в нативном порядке (после pumpkin blur, до hotbar);
  два теста helper'а.
- этот handoff. `main.rs` не изменялся (владелец другой пакет); `Cargo.toml`,
  `Cargo.lock`, `shader.wgsl`, фикстуры и Python-инструменты не трогались.

### Что сделано

- `portal_alpha`: точный порядок `uq.b(FII)V` 0..21 в f32
  (`f*=f; f*=f; f=f*0.8f+0.2f` при `f<1`, иначе `f`); константы 0.8f/0.2f
  заданы битами (`3f4ccccd`/`3e4ccccd`).
- `PortalOverlay { previous, current }` = `dc.C`/`dc.B`: `tick(in_portal)`
  повторяет `dc.o()V` (`C=B`, затем `+0.0125f` с капом 1 либо `-0.05f` с
  клампом 0), `interpolated_time(partial)` = `C+(B-C)*partial` в f32,
  `alpha(partial)` = гейт `f>0` плюс `portal_alpha`, `vertices(...)` даёт
  6 `P4dVertex` с цветом `(1,1,1,f)` и UV из `TerrainUv::from_tile`.
- `TerrainUv::from_tile`: `u0=(bm%16)/16.0f`, `v0=(bm/16)/16.0f`,
  `u1=(bm%16+1)/16.0f`, `v1=(bm/16+1)/16.0f`; тайл вне 16x16 отклоняется.
- `SleepTint`/`sleep_tint`: точный `uq.a(FZII)V` 1069..1109
  (`f=t/100.0f; if(f>1)f=1.0f-(t-100)/10.0f; alpha=(int)(220.0f*f);
  color=(alpha<<24)|1052704`), Java f2i = Rust `as i32` в проверенном
  диапазоне, `visible()` = нативный гейт `dc.P()>0`, `color_rgba()` = разбор
  `ub.a`. Таймер ограничен достижимыми `0..=110`; отрицательный или больший
  отклоняется до создания значения.
- `ItemNamePopup`/`item_name_popup`: точный `uq.a(IIIF)V`
  (`anim=(float)iz.b-partial`, `factor=1.0f+anim/5.0f`,
  `scale=(1.0f/factor,(factor+1.0f)/2.0f)`, якорь `(x+8,y+12)` при
  `x=width/2-90+20*slot+2`, `y=height-19`, целочисленное деление как в Java),
  `transform`/`icon_rect`; `HotbarPopup` моделирует `iz.b` (40 при смене слота,
  −1 за тик). `time` ограничен `0..=40`, partial — `[0,1]`, слот `0..=8`.
- `P4dVertex` (32 байта, RGBA) — точная CPU-модель нативной вершины;
  `OverlayVertex` (28 байт, RGB) не менялся.
- Проводка: `p4d_portal_vertices` берёт `PortalRuntime::time_in_portal()`
  (`dc.B`; `dc.C` runtime не хранит, поэтому `f=B`, то есть `partial=1`),
  считает нативную alpha и рисует quad только при `alpha == 1.0` через
  существующий `hud_cube_pipeline` + terrain bind. Это единственный
  бит-точный случай: 28-байтная HUD-вершина не несёт alpha.

### Сравнение с C01-таблицами (raw bits, без допусков)

- `portal.tsv`: **6/6 строк** — `f` (текст = `to_bits`), `alpha_bits`,
  `z_bits` (`PORTAL_QUAD_Z=-90.0d` = `c056800000000000`).
- `damage.tsv`: **111/111 строк** `0..=110` — `factor_bits`, `alpha`,
  `color_bits`; гейт `visible()` проверяется отдельно (строка 0 закрыта,
  110 открыта при alpha 0).
- `item_name.tsv`: **5/5 строк** — `partial_bits` (0), `anim_bits`, `pushed`,
  `factor/scale_x/scale_y` bits (`-` при pushed=0), `anchor_x/anchor_y` bits.
- Мутационный тест: младший бит каждой закреплённой alpha/scale должен
  расходиться с таблицей. Ни одно значение фикстуры не ослаблено.

### Команды и результаты (все в `/home/andrew/173st/present006-a01`)

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (lib 201 passed, 0 failed; bin 340 passed / 0 failed /
    3 ignored; все integration/example targets ok, 0 failed; в lib
    30 hud_overlay-тестов, из них 20 новых P4d)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
## BLOCK-REGISTRY-003-A01 (2026-12-16) — явный реестр блоков на 256 ID

- Задача: `BLOCK-REGISTRY-003-A01` только (C02 не выполнялся). Worktree
  `/home/andrew/173st/block-registry-a03`, ветка `agents/block-registry-a03`.
  Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся;
  push не делался. `config/local.toml` присутствует, JAR только читался.
- **SHA коммита с кодом/тестами: `3bddbfed155c370fa51d69d958300d55e2035757`**
  (`BLOCK-REGISTRY-003-A01: explicit 256-entry block render registry in beta-view`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/BLOCK-REGISTRY-003.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/agy.md`,
  `crates/beta-view/src/view/scene.rs`, модули beta-view и их фикстуры,
  `tests/fixtures/view/*`, `docs/tasks/LAVA-RENDER-001.md`,
  `docs/tasks/FLUID-001.md`, `docs/tasks/REDSTONE-RENDER-001.md`.

### Файлы

- `crates/beta-view/src/view/block_registry.rs` (новый) — `BlockRenderClass`
  (`Air`, `FullCube`, `Fluid(Water|Lava)`, `CrossPlant`, `Special(model,
  MetadataDomain)`, `Unsupported(reason)`), `BlockModel` (14 моделей),
  `MetadataDomain` (16-битная маска), `UnsupportedReason` с сообщениями,
  `REGISTRY: [..; 256]` и `classify(id)`.
- `crates/beta-view/src/view/scene.rs` — диспетчеризация `mesh()` и
  `fluid_mesh()` переведена на реестр; подключены chest 54 и lava 10/11 в
  fluid-меш.
- `crates/beta-view/src/view/tests/registry.rs` (новый) + `tests/mod.rs` —
  exhaustive-тесты реестра.
- `crates/beta-view/src/view/tests/mesh.rs` — обновлён один принятый тест
  (см. ниже).
- `crates/beta-view/src/view/mod.rs` — одна строка `pub mod block_registry;`
  и `pub use block_registry::*;`.
## PRESENT-008-C01/A01 — F3 debug overlay (эта сессия)

- Задача: `PRESENT-008` (C01 audit + A01 реализация; C02 не выполнялся). Worktree
  `/home/andrew/173st/present008-a01`, ветка `agents/present008-a01`, база
  `64a3aac`. Модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались; `docs/tasks/status/agy.json` не менялся.
  `config/local.toml` присутствует; JAR только читался (`javap`/`unzip` во
  временный каталог), ничего из него не скопировано в Git.
- **SHA коммита с кодом/тестами: `9e425816a540c6f00888f480a825efd7982ea78f`**
  (`PRESENT-008-C01/A01: F3 debug overlay audit and native render model`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны: `docs/tasks/PRESENT-008.md`, `docs/tasks/PRESENT-001.md` (P4c там
  нет), `docs/tasks/PRESENT-004.md` §P4c (факты на самом деле там),
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/agy.md`, `hud_overlay.rs`/`hud_p4d_audit.py` как образец
  oracle-стиля, `client_ui_audit.py`-конвенции не переоткрывались.

### Файлы

- `tools/oracle/f3_p4c_audit.py` (новый) — верификатор: JAR SHA/размер,
  15 class-хешей, 2 font-ресурса, точные javap-evidence и полный порядок 235
  инструкций блока `uq.a(FZII)V` offsets 1135..1645, строгий разбор таблиц,
  JVM-проба форматирования, PNG-декодер font/default.png, `--write`.
- `tests/fixtures/f3_p4c/{lines.tsv,values.tsv,facing.tsv,formats.tsv,font.tsv,audit.json,provenance.md}`
  (новые) — только хеши и числовые трассы.
- `tests/python/test_f3_p4c_audit.py` (новый) — 38 mutation/guard-тестов.
- `crates/beta-viewer/src/debug_overlay.rs` (новый) — модель нативного экрана,
  Java-форматирование, facing, font metrics, вершины текста, F3-состояние,
  19 unit-тестов.
- `crates/beta-viewer/src/main.rs` — одна строка `mod debug_overlay;`.
- `crates/beta-viewer/src/input.rs` — F3-toggle после экранных веток.
- `crates/beta-viewer/src/frame.rs` — минимальная проводка отрисовки.
- `crates/beta-viewer/src/gpu.rs`/`init.rs` — см. «Отступление о владении».
- этот handoff.

### Отступление о владении

`lib.rs` не менялся: там уже есть `pub use view::*`, поэтому реестр
экспортируется как `beta_view::block_registry` и через реэкспорт типов без
правки crate root. Объявить модуль может только родитель (`view/mod.rs`),
поэтому добавлена одна строка там — это минимально необходимое место, а не
расширение задачи.

### Что сделано

- Реестр классифицирует ровно 256 ID один раз. Для 0..=96 каждая запись
  назначена явно; `Unsupported(NotInBetaRegistry)` по умолчанию остаётся
  только у 97..=255 (в закреплённом клиенте `uu.m[id] == null`), тест падает,
  если хоть один ID < 97 остался на этом значении. Нет `_ => air` и нет
  default-куба: `mesh()` сначала берёт класс из реестра, `Unsupported`
  считается счётчиком, `Air` пропускается.
- `mesh()` теперь строится как `match` по классу: существующие ветки
  (cactus, crops, door, farmland, fence, ladder, plant/tall grass,
  pressure_plate, rail, slab, snow, stairs, torch, portal, cube/glass/fancy
  leaves, lava) перенесены с теми же телами и в том же порядке; их условия
  заменены вариантами реестра. Тест `native_render_types_agree_with_the_cube_classification`
  сверяет FullCube с `render_type == 0` из `view/block-registry-meta0.tsv`.
- Chest 54: `Special(Redstone, 0..=3)`; вызов принятого
  `redstone::render_at(54, meta, NONE, origin)` конвертируется в `Vertex`
  (`tint = color_tint(argb)`, `shade = 1.0`, свет — из блока). Тест
  побитово сверяет позиции/UV/tint всех 30 вершин каждого meta 0..=3 с
  `tests/fixtures/redstone_render/native.tsv` (`chest-0..3`).
- Lava 10/11: `fluid_mesh` сканирует через реестр `Fluid(Water|Lava)` и для
  каждой клетки вызывает принятый `fluid::mesh` (через `liquid_at`). Тест
  сверяет `Scene::fluid_mesh` с прямым `fluid::mesh` для ID 8/9/10/11.
  Opaque-путь лавы в `mesh()` сохранён без изменений (см. ограничения).
- Metadata domain: перед любой моделью проверяется `accepts_metadata`.
  Сужены только доказанные домены: stairs 53/67 `0..=3`, ladder 65 `2..=5`,
  chest 54 `0..=3`, moving piston 36 `0..=5`; остальные special-модели
  `ALL` (0..=15). Вне домена блок целиком считается unsupported: без
  вершин, без индексов, без паники (тест на всех special-ID × 0..=15).
- `UnsupportedReason`: `NotInBetaRegistry` (97..=255), `RenderTypeNotIntegrated`
  (26 bed, 51 fire, 63/68 sign), `PartialModelNotProven` (92 cake, 96 trapdoor),
  `NeighborContextRequired` (55 wire), `ModelNotIntegrated` (29/33 piston,
  34 head, 69 lever, 77 button, 93/94 repeater).
- Обновлён принятый тест `scene_sends_lava_to_depth_writing_opaque_pass_and_water_to_translucent`:
  opaque-инвариант (только lava, UV >= 0.875, `minimum_light == 15`) сохранён
  дословно; для fluid-меша вместо «только вода» теперь проверяется наличие и
  воды (UV < 0.875), и лавы (UV >= 0.875). Это следствие требования карточки
  подключить 10/11 к fluid-пути, а не ослабление native-фикстуры.

### Тесты

- `every_block_id_is_classified_exactly_once` — 256 записей, 0 = Air,
  97..=255 = NotInBetaRegistry, 0..=96 не на default.
- `native_render_types_agree_with_the_cube_classification` — сверка с native TSV.
- `narrowed_metadata_domains_are_pinned_to_the_proven_values` — точный список
  суженных доменов (`0x003f`, `0x000f`, `0x000f`, `0x003c`, `0x000f`).
- `no_accepted_render_module_is_dormant` — все 16 модулей (включая plant
  через CrossPlant и fluid) встречаются в реестре.
- `every_routed_id_has_a_native_fixture_proof` — для каждого routed ID есть
  `case`-запись в native-фикстуре модуля (`include_str!`, пропавшая фикстура
  = ошибка компиляции); 31 и 90 подтверждены не-ID-записями с явной причиной.
- `special_metadata_outside_its_domain_is_atomically_unsupported` — 22 special
  ID × 16 metadata.
- `no_non_air_id_is_silently_dropped` — ни один ID 1..=255 не исчезает без
  вершин и без счётчика (кроме явно пустых water/portal/36).
- `chest_54_reproduces_the_pinned_redstone_chest_model`,
  `lava_10_11_reach_the_fluid_mesh_through_the_accepted_path`.

### Команды и результаты (все в `/home/andrew/173st/block-registry-a03`)

```text
cargo test --locked --offline -p beta-view -p beta-viewer --all-targets
  → PASS на чистом коммите: beta-view lib 100 passed; redstone 3; mob probe 3;
    beta-viewer lib 182; bin 338 passed / 3 ignored; все integration targets ok,
    0 failed
cargo clippy --locked --offline -p beta-view -p beta-viewer --all-targets -- -D warnings
Карточка называет `main.rs`/`frame.rs`, но в текущем модульном дереве GPU-буферы
объявляются в `gpu.rs` и создаются в `init.rs`. Отрисовка текста требует своего
буфера: существующие `count_*` малы (768 вершин против до ~16K у debug), а
переиспользование чужих буферов после их draw в том же command encoder
повредило бы уже закодированные вызовы. Поэтому добавлен один буфер
`debug_text_vertex` (`MAX_VERTICES = 16384` × 28 байт): две аддитивные правки в
`gpu.rs`/`init.rs`. Всё остальное — только назначенные файлы.

Состояние F3 (включён/выключен, fps-счётчик) живёт в thread-local
`debug_overlay`, как принятое `chunk_window`: это однопоточный event loop, и
так не приходится добавлять поле в `App` и трогать `scene_loader.rs` (чужой).

### Что сделано (C01)

- `uq.a(FZII)V` подтверждён javap: gate `kv.B:Z`, `glPushMatrix`, ветка
  `Minecraft.H > 0 → glTranslatef(0,32,0)`, 11 строк, `glPopMatrix` на 1645.
  `Minecraft.H` в закреплённом JAR только инициализируется нулём.
- Таблицы: `lines.tsv` (порядок, колонка, y, x, цвет, shadow, шаблон),
  `values.tsv` (14 placeholder'ов с владельцем/выражением/типом),
  `facing.tsv` (18 yaw-битов), `formats.tsv` (40 строк int/long/double),
  `font.tsv` (256 нативных ширин + allowed).
- Точный порядок: белые строки `y=2,12,22,32,42` x=2; memory
  `y=2,12` x=`qq.a()-sj.a(text)-2`; `x/y/z/f` `y=64,72,80,88` x=2. Цвета
  `0xFFFFFF` и `0xE0E0E0`; shadow есть у всех строк (смещение +1,+1, цвет
  `(c&0xFF000000)|((c&0xFCFCFC)>>2)`).
- `f:` = `in.b((double)(yaw*4.0F/360.0F)+0.5D)&3` с f32-промежуточным; `d2i`
  сатурация, `i-1` с int-wrap: NaN→0, +Inf→3, -Inf→3.
- `K` = `fps + " fps, " + dk.b + " chunk updates"` (Minecraft.run, раз в 1000 мс);
  memory-арифметика `long` с точным порядком `used*100/max`,
  `used/1024/1024`, `max/1024/1024`, `total*100/max`, `total/1024/1024`.
- Ресурсы: `font/default.png` и `font.txt` с SHA-256/размерами; char widths
  выводятся из пикселей нативно.
- Guard-тесты: мутации каждой таблицы, class/evidence/instruction-order
  мутации, стабильность JVM-пробы.

### Что сделано (A01)

- `DebugState`/`DebugValue`: известное значение или явный `Unavailable`
  с причиной; рендерится как `?`, никогда не подменяется константой.
- `DebugOverlay`: по умолчанию выключен (`kv.B` стартует false), F3
  переключает; в `input.rs` toggle стоит после экранных веток, как нативно
  (`Minecraft.k()` при открытом экране не обрабатывает F-клавиши).
- Реальные значения в viewer: fps (счётчик раз в 1000 мс), `x/y/z` из
  `controller.state.position` через Java-совместимый `Double.toString`,
  `facing` из yaw, `ChunkCache:<loaded_chunks>`, memory из `/proc`
  (см. ограничения).
- Недоступные значения документированы: chunk updates, renderer-счётчики,
  profiler, entity count. Строк biome/light/time/chunk-координат в b1.7.3 нет
  вовсе (`audit.json` `absent_values`), поэтому они не выдуманы.
- Отрисовка: тень и текст на строку, 28-байтные вершины `vs_hud_cube`
  (position/uv/color) через `hud_cube_pipeline` + `font_bind`; цвет тени
  нативный; глифы 7.99×7.99 нативной display list, advance = char width.
- Невалидное состояние отклоняется до построения строк: пустая причина,
  `maxMemory() <= 0` (нативное деление на ноль), отрицательные total/free,
  `free > total`; при ошибке ничего не публикуется.

### Команды и результаты (все в `/home/andrew/173st/present008-a01`)

```text
python3 tools/oracle/f3_p4c_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS, exit 0 (15 class hashes, 2 font resources, debug evidence+order,
    11 lines, 14 values, 18 facing rows, 40 Java format rows, 256 font rows)
python3 -m unittest tests.python.test_f3_p4c_audit -v
  → PASS, exit 0 (Ran 38 tests, OK)
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (39 targets, 684 passed, 0 failed, 3 ignored benchmarks;
    debug_overlay: 19 тестов)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS, exit 0 (pinned JAR, 8 P4d + 3 supporting class hashes, bytecode
    evidence/instruction order, 6 portal + 111 sleep-tint + 5 item-name rows)
python3 -m unittest tests.python.test_hud_p4d_audit -v
  → PASS: Ran 36 tests ... OK
## PRESENT-007 (2026-12-16) — чат HUD P4b и строка ввода (C01 audit + A01)

- Задача: `PRESENT-007` (C01 bytecode-audit + A01 Rust в одном назначении; C02 не
  выполнялся). Worktree `/home/andrew/173st/present007-a01`, ветка
  `agents/present007-a01`, база `5659afe`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не менялся. `config/local.toml` присутствует;
  закреплённый JAR только читался (`javap`/`unzip` в память), в Git ничего из
  него не скопировано.
- **SHA коммита с кодом/тестами/фикстурами:
  `94bb155039672f44a18b40c435b7c367647ebf5b`**
  (`PRESENT-007: chat HUD audit and input line (C01+A01)`). Этот handoff
  зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/PRESENT-007.md`,
  `docs/tasks/PRESENT-001.md` (раздел P4b и контракт),
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/agy.md`, `tests/fixtures/hud_p4d/*`,
  `tools/oracle/hud_p4d_audit.py`, `tests/python/test_hud_p4d_audit.py`,
  `hud_overlay.rs`, `input.rs`, `frame.rs`, `main.rs`, `hud.rs`, `gpu.rs`,
  `init.rs`, `menu/text.rs`, `menu/assets.rs`.

### Файлы

- `tools/oracle/chat_p4b_audit.py` (новый) — C01-verifier: JAR/классы/ресурсы,
  точные javap-evidence и instruction-order окна, строгий разбор TSV,
  пересчёт всех таблиц из байткода и закреплённого font-атласа, сверка
  `audit.json`.
- `tests/fixtures/chat_p4b/{audit.json,fade.tsv,history_layout.tsv,input.tsv,colors.tsv,font.tsv,wrap.tsv,provenance.md}`
  (новые) — только хеши и числовые трассы.
- `tests/python/test_chat_p4b_audit.py` (новый) — 43 guard/mutation-теста.
- `crates/beta-viewer/src/chat.rs` (новый) — P4b-модель: `FontMetrics`,
  `ChatLog`/`ChatLine`, `ChatInput`, `ChatKey`/`ChatOutcome`, `ChatHud`,
  `ChatFrame`/`ChatGlyph`/`ChatRect`, `ChatVertex`/`glyph_vertices`,
  UI-thread синглтон `with_hud`, clipboard-мост, 18 unit-тестов на фикстурах.
- `crates/beta-viewer/src/main.rs` — `mod chat;` (+`allow(dead_code)`).
- `crates/beta-viewer/src/input.rs` — T открывает чат; пока чат открыт, клавиатура
  полностью принадлежит ему (Escape/Enter/Backspace/Delete/стрелки/Home/End,
  Ctrl+V paste, IME commit, текстовый ввод); ModifiersChanged хранит Ctrl;
  release/restore capture.
- `crates/beta-viewer/src/frame.rs` — тик чата в 20 Hz цикле; chat-вершины
  через существующий HUD-cube pipeline и font bind (минимум, изолированно от
  streaming-правок).
- этот handoff.

`scene_loader.rs` не менялся: `App` конструируется там, а это вне списка
владения, поэтому состояние чата — UI-thread синглтон (`with_hud`), как нативный
`uq` на один клиент. Новых зависимостей нет.

### Что доказано (C01)

- JAR SHA-256/размер совпадают с пином; 11 классов (`uq, sw, gc, da, ub, sj, fp,
  Minecraft, dc, kv, qb`) и 2 ресурса (`font/default.png`, `font.txt`) сверяются
  по SHA-256 каждый прогон. `uq extends ub`, `gc extends da`, `da extends ub`.
- javap-подтверждены и закреплены точным порядком инструкций:
  `uq.a(FZII)V` (чат-оверлей, offsets 1794..2101), `uq.a(String)` (перенос,
  0..132), `gc.a(CI)V` (ввод, 0..161), `gc.a(IIF)V` (отрисовка строки ввода,
  0..95), `sj.a(String)` (ширина шрифта, 0..73).
- Зафиксированы: перенос по ширине **320**, история **50** строк, вставка в
  индекс 0, обрезка с конца; строки на **y = height-48-9*i**, максимум **10**
  строк (20 при открытом `gc`); затухание — чистый `f64`:
  `d=(double)age/200.0d; d=1.0d-d; d*=10.0d; clamp 0..1; d*=d;
  alpha=(int)(255.0d*d)`, при открытом экране `alpha=255`; фон
  `(alpha/2)<<24`, текст `16777215+(alpha<<24)`, тень
  `((color&0xFF000000)|((color&0xFCFCFC)>>2))`; строки с `age>=200` скрыты, если
  чат закрыт.
- Ввод: поле 100 UTF-16 unit, Escape=1 закрывает, Enter=28 отправляет
  `trim()` и закрывает, Backspace=14 удаляет последний unit, допустимые
  символы из `fp.a`, мигающий курсор `(i/6)%2==0 ? "_" : ""`, прямоугольник
  `(2,h-14)-(w-2,h-2)` цвета `0x80000000`, текст `">"+message+blink` в
  `(4,h-12)` цвета `0xE0E0E0`.
- Команды не исполняются: `Minecraft.b(String)` всегда возвращает false
  (пустое тело ветки `/`), `dc.a(String)` пуст. Нативный paste-путь
  недостижим: `uq.a` инициализируется null и нигде не пишется.
- Цвета `§0..§f` пересчитаны из формулы конструктора `sj`
  (`base=(k>>3&1)*85` и т.д.), тень — канал/4. Таблица шрифта — точный скан
  атласа 128x128 по правилу `sj` (правый непрозрачный столбец + 2, пробел 4,
  пустая ячейка 1); `font.txt` проверяется структурно (144 символа, ASCII
  кроме backtick, identity `indexOf(c)+32==c`), без копирования ресурса.

### Что доказано (A01)

- `FontMetrics::from_atlas` побайтово совпадает со всеми 256 строками
  `font.tsv` (JAR-backed тест); `ChatLog` воспроизводит все 14 сегментов
  `wrap.tsv`, включая разрез между `§` и кодом и порядок «новое снизу»;
  fade/geometry/colors/blink сверяются со всеми строками фикстур.
- UTF-16 semantics: буфер ввода хранится как `Vec<u16>`; backspace на эмодзи
  оставляет lone high surrogate, как `substring(0,length-1)`; лимит 100 unit
  режет по unit; `java_trim` удаляет только unit `<= 0x20`.
- Кольцевой буфер ограничен 50, свежая строка спереди; при открытом чате
  показываются 20 строк и alpha принудительно 255; при закрытом — 10.
- Ввод: курсор/стрелки/Home/End/Delete/paste (расширения, в нативном `gc`
  курсора нет), Enter отправляет и закрывает, Escape закрывает без отправки;
  отправленная строка попадает в локальный лог как `<Player> ...`.

### Команды и результаты (все в `/home/andrew/173st/present007-a01`)

```text
python3 tools/oracle/chat_p4b_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS, exit 0: pinned client JAR, 11 class + 2 resource hashes,
    uq/gc/sw/sj bytecode evidence and instruction order, 211 fade rows,
    20 layout rows, 13 blink rows, 16 color rows, 256 font widths and
    14 wrap rows (bytecode/resource-derived, not native)
python3 -m unittest tests.python.test_chat_p4b_audit -v
  → PASS, exit 0: Ran 43 tests, OK
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0: 39 test-target summary, 0 failed (bin 354 passed /
    3 ignored; lib 182 passed; chat::tests 18 passed, включая JAR-backed font)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check (по staged diff)
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- GPU-проводка портала ограничена `alpha == 1.0`: фиксированные HUD-пайплайны
  не имеют per-vertex alpha, а `init.rs`/`gpu.rs` вне владения карточки.
  Плавное появление/затухание не рисуется (native рисует при `f>0`).
- Оттенок сна не проведён: в `App` нет `SleepTimer` (нет модели сна, а
  `main.rs` трогать запрещено), и нет solid-ARGB пайплайна с alpha-blend.
  Реализованы и побитово проверены только state/вершины.
- Popup предмета не проведён: у `Inventory`/`ItemStack` нет счётчика `iz.b`,
  а новое поле `App` в этой карточке невозможно. При `anim=0` нативный путь
  уже покрыт существующими hotbar icon/count/durability draw; `HotbarPopup`
  и масштабный transform готовы для будущей проводки.
- `dc.C` не хранится, поэтому интерполяция портала берётся при `partial=1`.
- `P4dVertex` (RGBA) никуда не загружается: это CPU-модель нативной вершины.
- Нет pixel parity: текстуры, blend-результат и глифы не сравнивались;
  таблицы bytecode-derived, не native-замер. Диапазон вне `0..=110` для сна и
  вне `0..=40` для popup отклоняется, а не воспроизводит Java overflow.
- Только закреплённый client JAR, Linux/amd64, JDK 17.

### Следующий шаг

C02: принять `4e77eacae9af5e4c1c4843098a116c095e4878e6` и этот handoff, прогнать
`cargo test --locked --offline -p beta-viewer --all-targets`, clippy
`-D warnings`, `cargo fmt --check`, `git diff --check`, audit verifier и
`python3 -m unittest tests.python.test_hud_p4d_audit -v`, подтвердить
неизменность фикстур. Отдельная будущая карточка — per-vertex-alpha HUD
пайплайн и поля `App` для SleepTimer/`iz.b`, после чего оттенок сна и popup
подключаются без изменения уже проверенной математики.
python3 tools/parity/run.py fluid --strict
  → pass: all captured native water vertices match exactly
python3 tools/check.py
  → FAIL: 1 pre-existing failure вне моих файлов:
    test_entities_corpus.EntitiesV2CorpusTests.test_v2_runner_never_passes_without_v2_probe_document
    (ожидает not_implemented от tools/parity/entities_run.py --v2, но probe v2 уже
    принят ENTITIES-004-A01; тест из ENTITIES-004-C01 устарел). Остальные
    python-тесты, fmt/check/clippy и cargo-тесты в этом прогоне не дошли до
    запуска из-за раннего exit 1; соответствующие cargo-команды выше прошли.
```

### Xvfb smoke

```text
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x720x24" \
  python3 tools/viewer_smoke.py --enter-world --binary target/debug/beta-viewer \
  --output /tmp/opencode/block-registry-smoke
  → result "opened disposable world preview in the same window";
    same_window=true, single_window=true, window 854x480, gui_scale_setting=0
```

Снимки в `/tmp/opencode/block-registry-smoke/` (main-menu, world-list,
world-preview). Это проверка запуска и рендера реальной сцены через новый
реестр, без паник wgpu; pixel parity не заявляется.

### Ограничения

- Lava теперь дважды: depth-writing opaque (как и было, ради порядка
  отрисовки) и в fluid-меше. Квады идентичны по геометрии, поэтому повторная
  отрисовка не меняет цвет, но это лишняя работа; убрать opaque-дубль нельзя
  без изменения принятого порядка прозрачности.
- Redstone-модель подключена только для chest 54 и moving piston 36. Wire 55
  (нужен neighbour-context соединений), lever 69, button 77, repeater 93/94,
  pistons 29/33, head 34, dispenser 23 остаются явными Unsupported с
  причинами: их scene-интеграция (culling против соседей, wire-маски) не
  доказана принятым корпусом. Dispenser 23 при этом идёт как FullCube через
  mapping-путь, как и все прочие render-type-0 полные кубы.
- Chest рисуется всеми 5 квадами корпуса независимо от соседей (корпус снят
  с воздухом вокруг и каменным полом); direction-dependent culling соседей не
  моделируется.
- `FullCube` без принятого mapping по-прежнему увеличивает
  `unsupported_blocks`: реестр фиксирует native-модель, а отсутствие
  mapping/atlas — состояние данных сцены; такие блоки не выдумываются.
- Metadata вне домена и Unsupported только считаются счётчиком; детального
  per-reason счётчика в `Mesh` нет (структура vertex.rs не входит во
  владение A01).
- Визуальный smoke со специальной сценой из special-блоков не снят: у viewer
  нет CLI загрузить произвольную сцену, а создавать мир в Prism-инстанции
  пользователя нельзя. Special-маршруты доказаны in-process тестами и сверкой
  с native-фикстурами, не скриншотом.
- Только закреплённый client JAR, Linux/amd64; JAR в Git не добавлен.

### Следующий шаг

C02: принять `3bddbfed155c370fa51d69d958300d55e2035757` и этот handoff,
прогнать точный набор карточки (`cargo test -p beta-view -p beta-viewer
--all-targets`, clippy `-D warnings`, `cargo fmt --check`, `python3
tools/check.py`, `git diff --check`) и подтвердить, что единственный сбой
`tools/check.py` — устаревший entities-тест, не связанный с этим коммитом.
Отдельная будущая карточка: wire-маски redstone 55 и culling соседей для
redstone-моделей, чтобы расширить домен без изменения принятых фикстур.
- Нет pixel parity. GPU-отрисовка использует существующий `hud_cube` pipeline:
  RGB на глиф, тень и alpha из font-атласа; per-line fade alpha и сплошные
  фоновые прямоугольники остаются в числовой модели, потому что новый
  pipeline/bind group требовал бы `init.rs`/`gpu.rs` вне владения карточки.
  Полностью погасшие строки не рисуются вообще (нативный gate).
- Моделируется только ASCII (`fp.a`); extended Latin-1 ячейки и backtick не
  рисуются (backtick нативно отсутствует). Не-ASCII не паникует и сохраняется
  в UTF-16.
- Paste: API + `Ime::Commit` + Ctrl+V через системные `wl-paste`/`xclip`/`xsel`
  (без новой зависимости); нативный paste-путь в JAR недостижим.
- Курсор и редактирование в середине строки — расширение viewer'а; нативный
  `gc` только дописывает в конец и удаляет последний unit.
- История чата — синглтон UI-потока, а не поле `App` (см. выше); сетевой чат
  в HUD не подключён.
### Что доказано и что нет

- Доказано из закреплённого JAR: хеши JAR/классов/ресурсов, дескрипторы и
  полный порядок инструкций debug-блока, тексты/шаблоны строк, позиции, цвета,
  shadow, выравнивание вправо, facing-выражение, memory-арифметика, обновление `K`.
- `lines.tsv`/`values.tsv`/`facing.tsv`/`formats.tsv`/`font.tsv` —
  bytecode-derived таблицы, **не** native numeric capture: блок рисует через
  font display lists и читает `Runtime`, GL-free точки входа нет. Единственный
  исполняемый эталон — закреплённый JDK для `javap` и формата чисел.
- Rust-тесты сверяют модель с фикстурами побитово (Java-строки, facing,
  шаблоны строк, x правой колонки по width, геометрию глифов).

### Ограничения

- Нет pixel parity и нет GPU-снимка debug-текста; проверка численная (state и
  text bits). Xvfb smoke не запускался (C02).
- JDK 17 `Double.toString` не всегда самый короткий (`4.9E-324`, часть
  больших magnitude): Rust-форматтер следует спецификации `Double.toString`,
  а закреплённый корпус избегает известных расходящихся значений. Позиции
  игрока никогда не субнормальны.
- Memory-строки: JVM heap-счётчиков в native-процессе не существует; viewer
  подставляет реальное состояние процесса (`MemTotal` как max, RSS как total,
  free=0) — это документированное отображение, а не JVM-семантика.
- Строки renderer/profiler/entity count/chunk updates показываются как `?`:
  viewer не моделирует эти подсистемы; биом/свет/время в b1.7.3 не выводятся.
- F3 игнорирует auto-repeat (в LWJGL 2 нативное удержание переключало бы
  многократно); при открытом экране F3 не переключает, как нативно.
- Debug-текст рисуется поверх экранов контейнеров (у viewer один HUD-pass;
  нативно экран рисуется позже). Только GUI scale из закреплённой настройки.
- Проверялся только закреплённый client JAR, Linux/amd64, JDK 17.

### Следующий шаг

C02 (координатор): принять `94bb155039672f44a18b40c435b7c367647ebf5b` и этот
handoff, прогнать обе Python-команды, `cargo test/clippy/fmt` и `git diff
--check`, сверить неизменность принятых HUD/menu/inventory фикстур. Отдельной
карточкой при желании: собственный chat-pipeline с RGBA-вершиной, чтобы
рисовать fade-alpha и фон; сейчас это только числовая модель.
C02: принять `9e425816a540c6f00888f480a825efd7982ea78f` и этот handoff,
прогнать `python3 tools/oracle/f3_p4c_audit.py --jar ...`,
`python3 -m unittest tests.python.test_f3_p4c_audit -v`,
`cargo test --locked --offline -p beta-viewer --all-targets`,
clippy `-D warnings`, `cargo fmt --check`, `git diff --check` и Xvfb smoke
с нажатием F3 (строки видны, F3 выключает). Возможная отдельная карточка:
вынести F3-состояние из thread-local в поле `App` и добавить недостающие
счётчики (chunk updates, entity count), чтобы убрать `?`-строки.

## PRESENT-011-A01 (2026-12-16)

- Задача: `PRESENT-011-A01` только (C02 не выполнялся; GPU/Xvfb smoke не
  запускался). Worktree `/home/andrew/173st/present011-a01`, ветка
  `agents/present011-a01`, база `6ecb018`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/agy.json` не менялся. `config/local.toml` присутствует;
  JAR в этой сессии не перечитывался.
- Предпосылки PRESENT-007 (численная модель чата) и PRESENT-009 (P4d
  RGBA-пайплайн) приняты и не переоткрывались: фикстуры
  `tests/fixtures/chat_p4b/` не изменялись (211 fade / 20 layout / 13 blink /
  16 color / 256 font / 14 wrap строк), порядок строк из PRESENT-007 сохранён.
- **SHA коммита с кодом/тестами: `20188b08c5590bc331250073b59433569c5d1db0`**
  (`PRESENT-011-A01: chat RGBA P4d pipeline with fade and background rects`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны только назначенные файлы: `docs/tasks/PRESENT-011.md`,
  `docs/tasks/PRESENT-007.md`, `crates/beta-viewer/src/chat.rs`, chat draw
  block в `frame.rs`, P4d-определения `hud_overlay.rs` и setup в
  `init.rs`/`gpu.rs`.

### Файлы

- `crates/beta-viewer/src/chat.rs` (аддитивно) — `ChatP4dVertex` (alias на
  принятый 32-байтный `hud_overlay::P4dVertex`), `ChatP4dFrame` с диапазонами
  solid/textured draw, `p4d_frame`, `color_alpha`/`argb_color`, `push_quad`;
  существующие `ChatFrame`, `ChatVertex`, `glyph_vertices` и все raw-bits
  тесты не изменены; 4 новых теста.
- `crates/beta-viewer/src/frame.rs` (минимально) — chat draw path заменён с
  `hud_cube_pipeline` (RGB) на `p4d_solid_pipeline` для прямоугольников и
  `p4d_pipeline` + `font_bind` для глифов; буфер чата по-прежнему per-frame.
- этот handoff.

`hud_overlay.rs`, `init.rs`, `gpu.rs`, фикстуры и `tools/` не изменялись:
P4d-пайплайн и 32-байтная вершина уже приняты в PRESENT-009.

### Что сделано

- `p4d_frame(&ChatFrame, viewport, gui_scale)` конвертирует принятую численную
  модель в P4d RGBA-вершины: сначала все `ub.a(IIIII)` прямоугольники в
  порядке модели (история сверху вниз, затем поле ввода), затем глифы в
  порядке модели (shadow pass, затем основной pass, построчно). Геометрия и
  RGB берутся из уже принятого `glyph_vertices` (побитово те же), alpha
  добавляется из ARGB-байта модели.
- Per-line fade alpha не пересчитывается: `hud.frame()` уже применяет
  `fade_alpha(age)` из таблицы; в вершину уходит ровно старший байт цвета
  (`alpha as f32 / 255.0`) без повышения яркости. Background rect остаётся
  `(alpha / 2) << 24`.
- Нулевой старший байт цвета трактуется как «alpha не задана» → непрозрачный
  (legacy-конвенция фиксированного пайплайна): `INPUT_TEXT_COLOR = 0x00E0E0E0`
  иначе был бы полностью прозрачным. Ненулевой байт используется как есть.
- Порядок draw: solid-диапазон, затем textured. Нативные прямоугольники не
  перекрывают текстовые quad'ы, поэтому это пиксельно эквивалентно нативному
  чередованию rect/shadow/text внутри строки; порядок внутри каждого класса
  точный (модель разделяет rects и glyphs).

### Тесты (chat.rs)

- `p4d_vertices_are_bit_identical_to_the_chat_model` — независимо
  пересчитывает ожидаемые вершины из `ChatFrame` (позиции, UV, RGBA) и
  сравнивает с GPU-путём побитово через `assert_eq!` на f32; проверяет размер
  upload (32 байта/вершина) и диапазоны draw. Закрытый чат с fade и открытый с
  вводом; viewport 640x480/scale 2 и вырожденный (1,1)/scale 1.
- `p4d_alpha_keeps_the_native_integer_path` — age 190 → alpha 63: background
  31/255, текст 63/255 (< 1.0, без глобального повышения), §-код даёт opaque
  1.0, открытый чат форсирует 255; `0x00E0E0E0` → alpha 1.0.
- `p4d_solid_pass_draws_model_rectangles_in_order` — история (127/255), затем
  поле ввода (128/255); углы quad'а `(x1,y2)(x2,y2)(x2,y1)(x1,y1)`.
- `p4d_path_does_not_panic_on_empty_long_or_non_ascii` — пустой кадр,
  `"W".repeat(4000)` (10 видимых строк), вырожденный viewport (0,0)/scale 0 и
  не-ASCII история+ввод; все координаты finite.

### Команды и результаты (все в `/home/andrew/173st/present011-a01`)

```text
python3 -m unittest tests.python.test_chat_p4b_audit -v
  → PASS: Ran 43 tests in 39.302s ... OK
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (bin 390 passed / 0 failed / 3 ignored; lib 210 passed;
    все integration/example targets ok, 0 failed)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
```

Полный `python3 tools/check.py` намеренно не запускался (запрещён назначением).

### Ограничения

- GPU-кадр не снимался: Xvfb/wgpu smoke не запускался; проверка численная
  (вершины), не пиксельная. P4d-пайплайны создавались при старте ещё в
  PRESENT-009, но чат под ними в реальном окне не наблюдался.
- `ChatFrame` хранит rects и glyphs раздельно, поэтому точное нативное
  чередование rect/text внутри строки из модели не восстанавливается;
  отрисовка двумя пассами эквивалентна, пока прямоугольники не перекрывают
  текст (для принятой геометрии это так).
- Нулевой alpha-байт → opaque: это интерпретация legacy-цвета
  `0x00E0E0E0`; нативная ветка glColor для нулевой alpha отдельным oracle не
  перепроверялась (вне границ карточки).
- Проверялся только Linux/amd64.

### Следующий шаг

C02: принять `20188b08c5590bc331250073b59433569c5d1db0` и этот handoff,
прогнать `python3 -m unittest tests.python.test_chat_p4b_audit -v`,
`cargo test --locked --offline -p beta-viewer --all-targets`, clippy
`-D warnings`, `cargo fmt --all -- --check`, `git diff --check` и, при
возможности, Xvfb smoke с открытым чатом и затухающими строками.

## PRESENT-012-A01 (C01+A01) — экраны Video Settings и Controls (эта сессия)

- Задача: `PRESENT-012` целиком (C01 oracle + A01 Rust; C02 не выполнялся).
  Worktree `/home/andrew/173st/present012-a01`, ветка `agents/present012-a01`,
  база `5aa9170`. Модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Чужие worktree/refs/status не трогались; `config/local.toml` присутствует;
  JAR только читался.
- **SHA коммита с кодом/тестами: `27220fb6e50742a357f2288a53beff84bac02187`**
  (`PRESENT-012: native video settings and controls audit and screens`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны: `docs/tasks/PRESENT-012.md`, `options_screen.rs`, `settings.rs`,
  `client.rs` (Screen::Options/Pause), `tools/oracle/client_ui_audit.py`.
  C01-фикстуры и аудит: `tools/oracle/video_controls_audit.py`,
  `tests/fixtures/video_controls/`, `tests/python/test_video_controls_audit.py`
  (подробности в секции C01 handoff `docs/handoffs/codex.md`).

### Файлы

- `crates/beta-viewer/src/settings.rs` (аддитивно): `VideoSetting` (8, порядок
  `nj.l`, id = ht-ординал, ключи options.txt), `KeyBinding` (10, порядок
  `kv.w`), `VideoValues`, `KeyBindings` (валидация 0..=255, reset),
  `GameSettings.video/keys`, модель options.txt расширена 23 подтверждёнными
  полями в нативном порядке `kv.b()`; `Options::set_video`/`reset_keys`.
  `skin`/`lastServer` остаются raw-строками.
- `crates/beta-viewer/src/video_settings_screen.rs` (новый): сетка 8 кнопок
  + Done по C01; `click` циклит значения формулами `kv`.
- `crates/beta-viewer/src/controls_screen.rs` (новый): 10 кнопок привязок
  70x20 + описания + Done; Reset Keys 201 в `(w/2-100, h/6+144)`.
- `crates/beta-viewer/src/menu/{mod.rs,draw.rs,tests.rs}` (аддитивно):
  `Page::VideoSettings`/`Page::Controls` и их отрисовка.
- `crates/beta-viewer/src/client.rs` (минимально): `Screen::VideoSettings/
  Controls(OptionsReturn)`, навигация Options → Video/Controls → Done →
  Options (Escape → Options), сохранение в нативных точках,
  `apply_video_setting` для GUI Scale. `main.rs` не менялся;
  `options_screen.rs` изменений не потребовал.

### Что применяется в runtime, а что stored-only

Применяется: GUI Scale (существующие `Client.gui_scale_setting` → menu layout
и `App.gui_scale_setting` → HUD); ранее существовавшие Difficulty, Sensitivity,
Invert Mouse.

Stored-only (читаются/пишутся в options.txt, runtime-поля нет): Music, Sound;
видео Graphics, Render Distance, Ambient Occlusion, Framerate Limit, Anaglyph,
View Bobbing, Advanced OpenGL (7 из 8); все 10 привязок клавиш (`input.rs`
жёстко сопоставляет winit KeyCode, binding-таблицы нет → remap не реализован).

### Команды и результаты

```text
cargo test --locked --offline -p beta-viewer --all-targets
  → PASS, exit 0 (750 passed, 0 failed, 3 ignored, 36 targets)
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check → PASS
git diff --check → PASS
python3 tools/check.py (на чистом коммите 27220fb)
  → PASS: 976 Python tests OK (63 skipped); workspace fmt/check/clippy;
    cargo tests 1485 passed / 0 failed / 4 ignored; doc tests OK
```

### Ограничения

- Reset Keys — расширение вьювера: в нативном `up` b1.7.3 Reset-виджета нет;
  он стоит в свободной строке `h/6+144` и не меняет нативные координаты.
- Remap не реализован: binding-таблицы нет, клик по привязке намеренно инертен.
- Имена клавиш не нативные (LWJGL отсутствует); неизвестный код → `KEY<code>`.
- GUI Scale применяется сразу (нативно `qq` пересчитывается на каждый клик);
  остальные значения только сохраняются.
- `skin`/`lastServer` не моделируются: сохраняются raw и не синтезируются при
  отсутствии (отличие от `kv.b()`, унаследованное от прежней модели).
- При загрузке видео-значения clamp'ятся к нативному диапазону; невалидные
  строки сохраняются raw рядом с добавленным дефолтом.
- Проверка численная (геометрия/вершины), не пиксельная; GPU/интеграционный
  тест новых экранов не запускался; только Linux/amd64.

### Следующий шаг

C02/интеграция: принять коммит, проверить в реальном окне переходы
Options → Video/Controls → Done → Options для main menu и pause;
при появлении binding-таблицы в `input` подключить remap.
## BLOCK-ORIENT-003-A01: нативная metadata special-блоков

**Задача:** `BLOCK-ORIENT-003-A01`. **Коммит:** `b7f4174`.
**Файлы:** `crates/beta-core/src/block/edit.rs`,
`crates/beta-core/src/block/tests/edit.rs`,
`crates/beta-viewer/src/placement_runtime.rs`,
`crates/beta-viewer/src/edit_support.rs`.
**C01-эталон:** `tests/fixtures/block_orient/native.tsv` (2 112 кейсов,
JAR SHA-256 `af1fa04b...db4c`), см. раздел C01 в `docs/handoffs/codex.md`.

### Что сделано

- В `beta-core` добавлено правило `special_placement`: ровно снятые нативные
  правила для 22 принятых Special-ID. Учитываются сторона клика, yaw, целевая
  клетка и семь соседей; pitch не входит, потому что корпус доказал его
  нулевое влияние для -90/0/90. Поддержка проверяется через тот же
  `FullCubeStates`, что передаёт `place_block`.
- `BlockScene::place_special_block` сначала читает все соседи (незагруженный
  сосед = `None`, без паники), а затем одной операцией меняет блок; отказ
  оставляет блок и revision нетронутыми. `place_block` маршрутизирует special-ID
  в это правило. Лестницы (53/67) явно отклоняются здесь: их ориентация
  зависит от yaw, которого в вызове `interact` нет.
- `placement_runtime::selected_block` теперь выбирает снятые special-предметы:
  slab 44 (damage 0..2), а также 27, 28, 54, 60, 64, 65, 66, 70, 71, 72, 75,
  76, 78, 81, 85, 90.
- Тест `special_placement_matches_every_native_block_orient_row` проходит все
  2 112 нативных строк через публичный API и сверяет accepted, итоговый
  ID+metadata и расход предмета. Дополнительно проверены атомарность отказа,
  stale hit, занятая цель, незагруженный сосед, маршрутизация `place_block`,
  домены metadata из `block_registry`, синхронизация в render-чанк и dirty
  chunks.

### Команды и результаты (в `/home/andrew/173st/block-orient-a01`)

```text
python3 tools/oracle/block_orient_corpus.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS: 2112 cases, sha256 2ebfd613..., repeat_identical true
python3 -m unittest tests.python.test_block_orient_corpus -v
  → PASS: Ran 8 tests ... OK
cargo test --locked --offline -p beta-core -p beta-viewer --all-targets
  → PASS, exit 0 (все target'ы, 0 failed; beta-core lib 299 passed,
    beta-viewer bin: включая 9 placement-тестов)
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
  → PASS, exit 0
cargo fmt --all -- --check
  → PASS, exit 0
git diff --check
  → PASS, exit 0
python3 tools/check.py
  → PASS, exit 0 («Workspace checks passed. Parity coverage must be checked separately.»)
```

### Что доказано

- Для всех снятых контекстов (2 112 строк) Rust-правило совпадает с нативным
  клиентом по accepted/rejected, итоговому ID+metadata и расходу предмета.
- Отказ атомарен: блок, соседи и revision не меняются.
- Незагруженный сосед не вызывает паники.
- Размещённое состояние входит в принятый metadata-домен `block_registry`,
  а изменённый чанк попадает в `dirty_chunks` и синхронизируется в render-сцену.

### Ограничения

- Полная интеграция в RMB-путь для лестниц (53/67) невозможна в границах
  владения: `interact.rs` не передаёт yaw. Правило и тест для yaw есть, но
  игровой путь эти ID явно отклоняет.
- Отдельный маршрут `ItemDoor` (предметы 324/330) не снят; корпус покрывает
  block-item `gm.c[64]`/`gm.c[71]`, который ставит одну нижнюю половину.
- `interaction_shape` по-прежнему не описывает ray-shape большинства special-
  блоков (лестница, рельсы, сундук, плита и т.д.): после установки они
  рендерятся, но прицеливание по ним ограничено существующим набором. Это
  не ослаблено и не расширено в этой карточке.
- Снежный no-op (`78` в `78:0` сверху) нативно accepted без расхода, но edit
  API не умеет «успех без изменения», поэтому этот кейс отклоняется с
  `TargetOccupied`; в чистом правиле он промоделирован.
- Инвентарь `beta-core` пока не знает часть special-ID (36, 59, 60, 64, 71,
  75, 78, 81, 90), поэтому игровой путь для них недоступен до расширения
  реестра предметов; правило при этом покрыто тестом через `BlockScene`.

### Следующий шаг

C02: принять коммит `b7f4174` (плюс коммит с этими handoff-записями),
перепроверить корпус и Rust-правило, прогнать полный `tools/check.py` и,
если нужно, расширить `interact.rs`/items-реестр отдельной карточкой для yaw-
зависимых лестниц и `ItemDoor`.
