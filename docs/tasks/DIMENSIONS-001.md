# DIMENSIONS-001 — Незер, порталы, погода/время, транспорт Beta 1.7.3

## Цель и границы

Первый native-проверенный срез измерений и транспорта: рамка и активация
портала, переход между Overworld (0) и Nether (-1) с масштабом координат 8:1.
Эталон — закреплённый клиент `client-b1.7.3.jar` (SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
Server JAR отсутствует и не требуется.

Scope C01/A01 намеренно узок:
- провайдеры: `xa.a(int)` → `rh` (0) / `wd` (-1); `ay` (1) только строка
  фабрики в provenance, travel его не использует;
- портал: `uu.aq` obsidian 49, `uu.as` fire 51, `uu.bf` = `ak` 90;
  активация `ye.a` → `yq.c` → `ak.a_(fd,III)Z`; разрушение `ak.b(fd,IIII)V`;
  контакт `ak.a(fd,III,sn)V` → `sn.S()`, реальный `gs.S()V`;
- travel: пара синтетических миров, настоящий конструктор `fd(fd,xa)`,
  настоящий телепортёр `ur.a/b/c(fd,sn)`; масштаб ×/÷8.0 и флип `gs.m`
  берутся из байткода `Minecraft.m()V`, который сам не исполняется
  (требует GUI) — это помечается в фикстуре явно;
- погода/время: существующие корпуса `weather_tick` не переоткрываются,
  добавляется только multi-tick последовательность на одном RNG и шаг
  времени из `fd.l` (полный `l()` не вызывается);
- транспорт: сущности `fz` (Boat, id 41) и `yl` (Minecart, id 40, только
  тип 0) на синтетических воде/рельсах; спавн предметами `rl/vd` — только
  конструкторы сущностей, вызовы предметов вне scope.

## Что НЕ переоткрывается

- `weather.rs::WeatherState` и фикстуры `tests/fixtures/weather_tick/*`
  (5185 + 3888 строк), `light.rs::LightDimension`, `world.rs` поля
  dimension/rain/thunder: зависимости, не менять контракты.
- `motion.rs` (игрок вода/лава), `entities.rs` реестр, `item_entities.rs`,
  рендер рельсов в `beta-view`: использовать как есть.
- Разрешённые новые API в `beta_core` — только аддитивные.

## C01 — независимый native oracle (Codex)

Владеет: `tools/oracle/src/DimensionsPortalOracle.java`,
`tools/oracle/src/DimensionsTransportOracle.java`,
`tools/oracle/dimensions_corpus.py`, `tests/fixtures/dimensions/*`,
`tools/parity/dimensions_run.py`, `tools/parity/dimensions_review.py`,
`tools/parity/run.py` (группа `dimensions`),
`tests/python/test_dimensions_corpus.py`, своим status/handoff;
расширение режима `WeatherNativeOracle` (multi-tick) — только additive.

Обязательно:
1. Проверить SHA JAR до и после; зафиксировать хеши `.class`
   `xa,rh,wd,ay,fd,ei,sn,ls,gs,dc,ak,jp,yq,ye,ur,fz,yl,pc,uu,gm,rl,vd,qn,lm,hd,kd,xv`
   и точные javap-сигнатуры в `provenance.json`.
2. Синтетический `fd`-подкласс (прецедент `LightUpdateOracle.W`):
   настоящий `lm`-чанк, сетка в одном чанке, `B=false`, переопределения
   только `a(III)I`, `c(II)Llm`, `b(eq,ln)Z`, `f(IIII)Z` (запись событий
   с флагом `fd.o`), звуков/частиц. Вызывать реальные методы, не формулы:
   `ak.a_`, `ak.b`, `ak.a(I)`, `yq.c`, `ye.a` (Unsafe-`gs` заглушка),
   `gs.S`, `fd(fd,xa)`, `ur.a/b/c`, `fd.m`, `fz.w_`, `yl.w_`, `fz.a(sn,int)`,
   `yl.a(gs)` (type 0).
3. RNG: `fd.r`, `sn.bs` — `new Random(seed)` рефлексией; `ur.a` заменяется
   на сидированный `Random` (конструктор `ur` сида не принимает);
   `Math.random()`-ветви недопустимы без явного audit.
4. Рамка портала: минимум 4×5, периметр obsidian, внутренность 2×3 —
   воздух или fire. Валидные кейсы по обеим осям; невалидные: нет углового
   obsidian, камень внутри, ширина 3, огонь не на obsidian. События в
   порядке: `setBlock(fire) → onAdded → portalCheck → o=true →
   6×set(90) (i=0..1 вне, j=0..2 внутри) → o=false → result`.
5. Travel: миры через `xa.a(0/-1)` + `e()`; `ei` копируется настоящим
   `new ei(ei)`/`fd(fd,xa)`. Кейсы: OH (80.5,64,-40.5) → Nether
   (10.0625,64,-5.0625) с существующим порталом и обратно ×8;
   `ur.b` радиус 128, `ur.c` радиус 16. Итог: pos bits, motion=0,
   yaw сохранён, pitch=0, провайдер dest-класса, поля `ei` равны.
6. Транспорт: лодка — суша/частичная/полная вода, с ездоком и без,
   5 тиков `fz.w_`; вагонетка — прямой рельс 66 по X, `aP=0.1`, 3 тика
   `yl.w_`. Склоны, кривые, powered-рейл, типы 1/2, инвентарь — вне scope.
7. TSV: f64 raw bits hex16, f32 raw bits hex8, bool `true/false`,
   события через запятую в нативном порядке. Два JVM-запуска побайтово
   равны; нет JAR — `error`/`not_implemented`, никогда `pass`.
   Лимиты: 1 чанк/мир, ≤5 тиков на кейс.

До готового C01 A01 не начинается.

## A01 — Rust-реализация (исполнитель Rust)

Владеет только новыми файлами:
`crates/beta-core/src/dimensions.rs` (подмодули `portal`, `travel`,
`transport`), `pub mod dimensions` в `crates/beta-core/src/lib.rs`,
`crates/beta-core/examples/dimensions_probe.rs`, своим handoff/status.
Не трогать `tools/`, fixtures, queue, viewer, существующие
`weather.rs/light.rs/world.rs/motion.rs`.

Требования:
- чистые bounded модели поверх `BTreeMap<(i32,i32,i32),(u8,u8)>` сетки
  одного чанка: `try_activate_portal(grid,x,y,z) -> PortalOutcome`
  (ordered events + writes), `portal_neighbor_changed(...)`,
  `portal_contact(...)`, `scale_travel(pos, from, to)`,
  `find_portal/make_portal` — только в объёме корпусов C01,
  `boat_tick/minecart_tick` для зафиксированных сцен;
- невалидные входы отклоняются атомарно (нет частичных writes);
- погода не переписывается: только обёртка последовательности поверх
  существующего `WeatherState::tick`;
- probe читает те же TSV, что и Java, и не эмулирует Java-результат;
- новые зависимости и Cargo.lock — только по согласованию;
- unit-тесты не считаются доказательством интеграции/рендера.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/dimensions_corpus.py --live --write
python3 tools/oracle/dimensions_corpus.py
python3 tools/parity/run.py dimensions --strict
python3 tools/parity/verify_report.py artifacts/parity/dimensions/run-*/report.json --protocol
cargo test -p beta-core --locked --offline dimensions
python3 tools/check.py
cargo build --workspace --all-targets --locked --offline
```

Сверить SHA исполнителя из очереди, diff, чистоту worktree, неизменность
JAR и исходного мира; audit native-вызовов и хеши классов. Статусы
`pass/fail/skip/error/not_implemented` разделять; при расхождении —
`blocked` с input/expected/actual и SHA, фикстуру не ослаблять.

## Явные ограничения

- Нет генерации мира Незера (`qn`), нет DIM-папки/сохранения перехода,
  нет создания мира из меню, нет multiplayer (`dc/xz` MP-пути).
- Нет исполнения `Minecraft.m()` и полного `fd.l()`: масштаб — из
  байткода, телепортёр и конструктор мира — реальные вызовы.
- Нет рендера портала/лодки/вагонетки и подключения к viewer-циклу —
  отдельный пакет DIMENSIONS-002 после C02.
- Нет полных транспорта и портала: powered/detector rail как движение,
  кривые/склоны, типы вагонеток 1/2, посадка с физикой маунта, сон и
  `cq.a` в погодном тике, звук/частицы сверх записанных событий.
- Процент готовности меняется только после принятой интеграции в main.
