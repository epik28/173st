# FLUIDS-001 — физика жидкостей Beta 1.7.3: вода и лава

## Цель и границы

Добавить в Rust-переализацию проверенную физику блоков жидкостей Beta 1.7.3
для воды (ID 8/9) и лавы (ID 10/11): направленное распространение,
flow decay, source formation, отложенные тики и поведение на границе
загруженных чанков. Эталон — pinned client JAR
`/home/andrew/173st/.local/minecraft/client-b1.7.3.jar` с SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Каждый эталонный результат получается вызовом оригинальных Java-классов
из этого JAR на синтетической in-memory сцене; переписывать ожидаемые
формулировки в Java или Rust запрещено.

Карточка ограничена блоковыми тиками жидкостей. Статическая геометрия
FLUID-001, сортировка индексов FLUID-RENDER-001 и движение игрока
WATER-MOVE-001 остаются отдельными контрактами.

## Что уже принято и НЕ переоткрывается

Следующее зафиксировано в `WATER-SIM-001-C01/C02` и `WATER-SIM-001-A01` и не
подлежит изменению без отдельного решения Codex:

- 9 базовых водных сцен `tests/fixtures/water_tick/`, 4 сцены
  `water_tick_sources/` и 3 сцены `water_tick_schedule/`.
- Нативный транскрипт: упорядоченные события `edit`/`schedule`/`neighbor`,
  полное состояние ID/metadata, очередь `qy`, два байт-идентичных JVM capture.
- Rust API `beta_core::water::{transition_water_ticks, WaterTickInput,
  WaterTickResult, WaterEvent, WaterError}` и его атомарные проверки; лимиты
  `MAX_WATER_CELLS=256`, `MAX_WATER_TICKS=64`, delay 5, fixed-step 20 Hz viewer
  runtime, три зафиксированных seed-операции.
- Все ограничения WATER-SIM-001: только вода ID 8/9, только полностью
  загруженные синтетические чанки, только явные `fd.i`-уведомления, только
  зафиксированные source-контроли, отсутствие универсального порога source.

FLUIDS-001 добавляет новые сцены и обобщение API только вперёд, не перезаписывая
эти фикстуры и не ослабляя существующие strict-сравнения. Запрещено менять
`tests/fixtures/water_tick*/**`, `tools/oracle/src/WaterTickOracle.java`,
`tools/oracle/water_tick_corpus.py`, `tools/oracle/water_schedule_corpus.py`
и результаты runner `water-tick`/`water-schedule`.

## C01 — нативный оракул и эталон (Codex)

Эталонные классы и методы, найденные в JAR (javap, точные сигнатуры):

```
om.a(fd,int,int,int,java.util.Random)      // scheduled tick flowing fluid (8/10)
om.f(fd,int,int,int,int)                   // flow distance; transient счётчик источников
om.c(fd,int,int,int)                       // neighbor callback path
nx.b(fd,int,int,int,int)                   // neighbor update still fluid (9/11)
nx.a(fd,int,int,int,java.util.Random)      // random tick, только still lava (11)
fd.a(int,int,int,int,int) / fd.c(IIII)      // raw block/metadata запись в lm
fd.c(int,int,int,int,int)                  // schedule qy(x,y,z,id,delay)
fd.i(int,int,int,int)                      // 6 neighbor notifications
fd.a(boolean)                              // pump отложенных тиков (<=1000)
fd.n()                                     // random block tick loop
fd.E: TreeSet<qy>, fd.F: Set<qy>, qy{a,b,c,d,e}
rp.e()                                     // 5 (water material), 30 (lava material)
uu.m[], uu.n[]                             // registry и randomTickable флаги
ln.g (water), ln.h (lava), lm.b (chunk bytes), wt/bf (provider/generator)
```

Требования к адаптеру `tools/oracle/src/FluidsTickOracle.java`:

1. Синтетический `wt`/`bf` provider создаёт только byte-array `lm` chunks;
   никаких чтений сохранения, диска, генератора, сети или GL.
2. Проверка JAR SHA и class SHA `uu,om,nx,rp,fd,qy,lm` в header. Вызовы только
   перечисленных native-методов.
3. Перехват в `TrackedWorld` (subclass `fd`) всех записей, schedule, neighbor,
   световых/random-tick запросов; прямой доступ к `fd.E` и `fd.r/fd.g` только
   через reflection с фиксированным seed.
4. Bounded сцены, не более 25 чанков и 256 клеток на сцену; каждая сцена
   фиксирует: имя, fluid ID/meta, dimension, seed, все входные блоки, список
   загруженных/незагруженных чанков, world time, ожидаемое число тиков.
5. Минимальная матрица сцен:
   - вода: still source, flowing meta 0/1/4/8, decay meta 2/3/7/9/15,
     downward column, basin, ties/downhill, supported two-source formation,
     controls (one source / unsupported / source below), two-tick spread;
   - лава: still source 11, flowing 10 meta 0/1/4/8, decay, downward,
     slower overworld spread, still-lava random-tick seeding, two-tick spread;
   - очереди: direct fluid placement, adjacent solid placement и support
     removal, duplicate requests, earlier/later/same due time, due batch order;
   - границы: один unloaded neighbor, поток в unloaded chunk, chunk-load
     notification, отрицательные координаты и отклонение y-limit.
6. На каждом шаге записать полное состояние: все изменённые ID/metadata,
   добавленные/удалённые `qy` с delay и absolute due time, neighbor callbacks,
   random seed/g после шага, loaded-chunk requests и summary `fd.a(false)`.
7. Два независимых JVM run обязаны дать байт-идентичный output. Любой шум в
   stdout/stderr, отсутствие JAR/class provenance или расхождение — `error`.

Формат: `tests/fixtures/fluids_tick/{input.tsv,native.tsv,audit.json}`.
Python checker `tools/oracle/fluids_tick_corpus.py` проверяет header/hashes,
input hash, точный набор и порядок scenario/case/state/event строк, raw int
значения, повторяемость, отсутствие лишних строк и audit. Live-захват:

```
MINECRAFT_BETA_173_JAR=/home/andrew/173st/.local/minecraft/client-b1.7.3.jar \
  python3 tools/oracle/fluids_tick_corpus.py --live --write
python3 tools/oracle/fluids_tick_corpus.py
python3 -m unittest tests.python.test_fluids_tick_corpus -v
```

Строгий сравнительный runner: `tools/parity/fluids_tick_run.py`,
`tools/parity/fluids_tick_review.py`, group `fluids-tick` в `tools/parity/run.py`.
Probe: `crates/beta-core/examples/fluids_tick_probe.rs`; stdin — замороженный
suite, stdout — только упорядоченные record-строки.

## A01 — чистый переход состояния (Rust executor)

Обобщить `beta_core::water` до fluid-перехода, сохранив существующий water API
и все принятые водные фикстуры без изменений. Вход: локальные cells
(`Loaded{id,metadata}` / `Unloaded`), metadata, tick kind (scheduled / neighbor /
random), id (8/9/10/11), `world_time`, полная упорядоченная очередь, RNG seed/g,
явное состояние loaded/unloaded. Выход: упорядоченные block/meta edits,
scheduled tick requests (с delay из `rp.e()`), neighbor/light events, новая
очередь и seed/g. Pure API не читает файлы, часы и глобальный мир; при ошибке
или превышении лимита не применяется ни одна часть кандидатного состояния.
Не выводить правила, которых нет в C01 fixture.

## A02 — runtime и viewer (Rust executor, отдельный worktree)

Generalize `crates/beta-viewer/src/water_runtime.rs` в bounded fluid runtime:
фиксированный 20 Hz tick, корректный порядок due-пакетов, delay 5 для воды и
30 для лавы, обработка `Unloaded` как явного состояния, обновление только
in-memory disposable snapshot и dirty chunk/mesh. Новые scheduled события
ставятся только по правилам C01. Никакой записи в исходное сохранение.

## C02 — приёмка (Codex)

Команды приёмки (все должны быть PASS; `not_implemented` до готовности probe —
честный статус, но не успех):

```
python3 tools/oracle/fluids_tick_corpus.py                 # saved fixture audit
python3 tools/oracle/fluids_tick_corpus.py --live          # 2 fresh captures
python3 -m unittest tests.python.test_fluids_tick_corpus -v
python3 tools/parity/run.py fluids --strict               # старая геометрия без регрессий
python3 tools/parity/run.py water-tick --strict
python3 tools/parity/run.py water-schedule --strict
python3 tools/parity/run.py fluids-tick --strict
cargo test --locked --offline -p beta-core --test fluids_tick_fixture -- --nocapture
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
python3 tools/check.py
```

Дополнительно: проверка неизменности source/JAR hashes до и после; mutation-тесты
(перестановка событий, изменённый metadata, удалённая строка очереди, неверный
delay, unloaded→loaded) обязаны проваливать сравнение; в viewer отдельно
подтвердить, что текучий блок меняет fluid mesh только в затронутом чанке.

## Владение файлами и worktrees

- `FLUIDS-001-C01` (Codex, `agents/fluids-c01`): `tools/oracle/**`,
  `tests/fixtures/fluids_tick/**`, `tests/python/test_fluids_tick_corpus.py`,
  `tools/parity/fluids_tick_*.py`, `tools/parity/run.py`.
- `FLUIDS-001-A01` (Rust executor, `agents/fluids-a01`):
  `crates/beta-core/src/fluids.rs` (или расширение `water.rs`),
  `crates/beta-core/examples/fluids_tick_probe.rs`,
  `crates/beta-core/tests/fluids_tick_fixture.rs`, `docs/handoffs/agy.md`,
  `docs/tasks/status/agy.json`.
- `FLUIDS-001-A02` (Rust executor, отдельный worktree по назначению Codex):
  `crates/beta-viewer/src/fluid_runtime.rs`, example probe, минимальные правки
  `main.rs`, `docs/handoffs/agy.md`.
- `FLUIDS-001-C02` (Codex): общая очередь, `docs/progress.md`,
  `docs/handoffs/codex.md`, `docs/tasks/status/codex.json`, интеграция в main.

Общие API, fixtures, Cargo/lockfile и контракты согласовываются Codex до начала
зависимой реализации. Приёмка только по конкретному SHA из queue.

## Явные ограничения

Карточка **не заявляет**: универсальный порог source formation, произвольную
геометрию и world-wide распределение, persistence scheduled ticks и world data
(это TICKS-001/SAVE-001), полный random-tick алгоритм `fd.n()`, потоковую
загрузку чанков и генерацию мира, вёдра/строительство/дропы, световые пакеты
кроме зафиксированных native callback, урон/горение/удушье, Entity/Mob/player
physics, pixel parity и FPS-улучшения, multiplayer и серверный JAR (в `.local/`
его нет; эталон — client-only). Lava-геометрия и lava movement имеют только
сырые `native.tsv` без принятого C01/C02 и в эту карточку не входят.
