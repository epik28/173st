# REDSTONE-001: redstone Beta 1.7.3 в ограниченных цепях

Статус: DRAFT, подготовлен для координатора. Эталон: pinned client JAR
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Серверный JAR отсутствует; эталоны — клиентский JAR с `fd.a=false`.

## Цель и границы

Точное поведение подмножества redstone на фиксированных малых цепях: провод (55),
красный факел (75/76), повторитель (93/94), поршень обычный/липкий (33/29),
кнопка (77), рычаг (69), плиты (70/72), двери (64/71), диспенсер (23) и порядок
обновлений через принятую очередь TICKS-001 (`fd.c`/`fd.a(Z)`/`qy`) и
соседские `fd.i`.

В границах:
- power-запросы `fd.j/k/r/s(III[,side])` и callbacks `uu.c(xp,IIII)Z`,
  `uu.d(fd,IIII)Z`;
- установка блоков по образцу `lm.a(IIIII)`: onRemoved → id → meta → onAdded →
  `fd.g` → `fd.i` в порядке `−x,+x,−y,+y,−z,+z`, каждый с `uu.b(fd,IIII)`;
- scheduled `updateTick` `uu.a(fd,III,Random)` поверх существующего
  `beta_core::tick_queue::TickQueue` без изменения контракта;
- blockEvent `fd.d(IIIII)` → `uu.a(fd,IIIII)`; минимальные tile `uk` (поршень)
  и `az` (диспенсер) как данные;
- burnout факела: список `(x,y,z,worldTime)`, порог 8, окно 100;
- клики `uu.a(fd,III,gs)`: рычаг, кнопка, деревянная дверь; железная — no-op.

Вне границ: полный redstone-паритет, размещение redstone-блоков игроком,
entity-физика плит, механики позже 1.7.3, multiplayer, серверный JAR.

## Нативные факты (javap, pinned JAR)

ID→класс в `uu.m`: 55=`sm`, 75/76=`db extends vm`, 93/94=`wo`, 69=`xr`,
77=`oi`, 70/72=`bv`, 64/71=`le`, 33/29=`jq`, 34=`h`, 36=`ut extends rw`,
23=`xq extends rw` (TE `az`). 84=`fo` — джукбокс, не диспенсер.

`uu` (Block): `a(fd,III,Random)` единый updateTick; `b(fd,IIII)` neighbor change;
`c(fd,III)` onAdded; `b(fd,III)` onRemoved; `a(fd,III,gs)` активация;
`a(fd,IIIII)` blockEvent; `c(xp,IIII)Z`/`d(fd,IIII)Z` питание; `e()` tickRate.
**Int power-on-side в 1.7.3 нет** — сила провода это его мета.

`fd` (World): `c(IIIII)` schedule; `a(Z)` pump; `d(IIIII)` blockEvent;
`d(IIII)` setMeta+notify; `e(IIII)` setMeta raw; `e(III)` getMeta;
`f(IIII)`/`b(IIIII)` setBlock; `g(IIII)` light+`i(IIII)`; `i` порядок соседей
выше; `j` direct `uu.d`; `r` any `j`; `k` normalCube? `r` : `uu.c(xp)`;
`s` any `k`; `b(sn)` spawn; `b(sn,eq)`/`a(Class,eq)`; `a(III,ow)`/`b(III)`/`p(III)`.

Задержки (подтверждены байткодом): `db.e()=2`; `wo`: `b[]={1,2,3,4}`,
delay=`b[meta>>2&3]*2` ∈ {2,4,6,8}, dir=`meta&3`, выход по `c(xp)`:
dir→side {0:3,1:4,2:2,3:5}; `oi.e()=20`, бит нажатия 8, пол мета 0;
`bv.e()=20`, мета 1 = нажата; `xr`: тоггл бита 8, пол мета `5+nextInt(2)`;
`le`: открытый бит 4, верх = низ+8; `jq`: dir=`meta&7`, extended=`meta&8`,
лимит 12, extend→`fd.d(…,0,dir)`, retract→`fd.d(…,1,dir)`; `xq.e()=4`,
условие `fd.s(self)||fd.s(above)` и `uu.m[changedId].f()`.

Провод пишет мету сырым `fd.e`, уведомления — итерация `HashSet<wf>` в
`sm.h(fd,III)V`, `wf.hashCode=x*8976890+y*981131+z`. Rust обязан воспроизвести
JDK17 HashMap bucket-order для этого хэша (таблица 16 при ≤12 элементах),
сортировка «для красоты» запрещена.

Уже принято и не переоткрывается: `tick_queue.rs` и фикстуры `ticks_queue`;
рендер факелов 50/75/76, дверей 64/71, плит 70/72; факел 50; клик-двери 64;
emission 76=7, 94=9 в `light.rs`.

## C01 — native oracle и фикстуры (Codex)

Владеет: `tools/oracle/src/RedstoneOracle.java`, `tools/oracle/redstone_corpus.py`,
`tests/fixtures/redstone/*`, `tests/fixtures/redstone_extended/*`,
`tests/python/test_redstone_corpus.py`. `run.py` не трогает (регистрация в C03).

Сцена: чанки/свет как `LightUpdateOracle.W` (`lm(fd,cx,cz)`, `lm.c()`, drain
`fd.j()`), поля мира/очередь как `TicksQueueOracle` (`E/F/P`, `Q=0`, `o=false`,
`B=false`, `a=false`, `v`=stub `cl`, `t=xa.a(0)`, `x=ei`, `r`=TrackedRandom,
`g=0`, `qy.f=0` перед кейсом). Чанки `x,z∈{-1,0,1}`; клетки `x,z∈[-7,7]`,
`y∈[60,68]`. `db.b` burnout-список очищается reflection. `TrackedWorld`
записывает: `c(IIIII)` schedule, `f/b` setblock только при изменении,
`d(IIII)` setmeta, `e(IIII)` rawmeta, `i(IIII)` notify, `d(IIIII)` blockevent
(super!), `a(gs,IIIII)` playevent, `e(IIIII)` blockfx, `a(DDDStringFF)` sound,
`a(String,DDDDDD)` fx, `b(sn)` spawn (класс+позиция, без добавления в мир),
`a(III,ow)`/`p(III)` tileset/removetile, `b(sn,eq)`/`a(Class,eq)` entityquery
со скриптованным токеном. `TrackedRandom` пишет raw bits. Активации через
Unsafe `DummyPlayer extends gs`.

Формат `input.tsv`: `case`, `place`, `tileinv`, `step`, `act activate|setblock|
setmeta|entity none|mob|player|any|tickblock|pump|pump_force`, `#case_end`.
`native.tsv`: setup-префиксы + `event/power/state/tiles/queue/identities/summary`
после каждого шага. Заголовок пинит JAR и хэши классов
(`fd,lm,uu,sm,db,wo,jq,xr,oi,bv,le,xq` + сущности `az,uk,ut,h`).
Лимиты: ≤64 `place`, ≤40 шагов, ≤512 событий на шаг, очередь ≤1005.
Два независимых JVM-прогона байт-идентичны; SHA до/после обязательны.

Обязательные core-кейсы: wire-line-lever; wire-weak-through-stone;
torch-inversion (задержка ровно 2); repeater-delay-2-4-8 и циклирование delay;
button-pulse (20 тиков); plate-wood-player; plate-stone-mob и
plate-stone-player-rejected; lever-direct-power.
Extended: x-torch-burnout; x-repeater-locked; x-door-iron-power и
x-door-wood-click; x-piston-push и x-piston-sticky-pull; x-piston-limit13 и
x-piston-obsidian; x-dispenser-empty и x-dispenser-arrow; x-wire-slope и
x-wire-support-lost; x-button-wall.
Перед заморозкой каждый кейс обязан показать ненулевой эффект в `power/state`.

## A01 — Rust core: сигналы (Rust executor)

Владеет: `crates/beta-core/src/redstone.rs`, `examples/redstone_probe.rs`,
`tests/redstone_fixture.rs`, только регистрация в `lib.rs`, handoff/status.

Трейт (фиксируется для параллельного A02):

```rust
pub trait RedstoneWorld {
    type Error;
    fn block_id(&self, x:i32,y:i32,z:i32) -> Result<u8,Self::Error>;
    fn block_meta(&self, x:i32,y:i32,z:i32) -> Result<u8,Self::Error>;
    fn write_id(&mut self, x:i32,y:i32,z:i32,id:u8) -> Result<(),Self::Error>;
    fn write_meta_raw(&mut self, x:i32,y:i32,z:i32,meta:u8) -> Result<(),Self::Error>;
    fn area_loaded(&self, x:i32,y:i32,z:i32,radius:i32) -> Result<bool,Self::Error>;
    fn is_normal_cube(&self, x:i32,y:i32,z:i32) -> Result<bool,Self::Error>;
    fn notify_light(&mut self, x:i32,y:i32,z:i32) -> Result<(),Self::Error>;
    fn entity_present(&self, kind: PlateKind, x:i32,y:i32,z:i32) -> Result<bool,Self::Error>;
    fn record_spawn(&mut self, rec:&SpawnRecord) -> Result<(),Self::Error>;
    fn record_sound(&mut self, name:&str, volume:f32, pitch_bits:u32, pos:(f64,f64,f64)) -> Result<(),Self::Error>;
    fn record_fx(&mut self, name:&str, args:[f64;6]) -> Result<(),Self::Error>;
    fn record_area_update(&mut self, x0:i32,y0:i32,z0:i32,x1:i32,y1:i32,z1:i32) -> Result<(),Self::Error>;
    fn piston_tile(&self, x:i32,y:i32,z:i32) -> Result<Option<PistonTile>,Self::Error>;
    fn set_piston_tile(&mut self, x:i32,y:i32,z:i32,t:Option<PistonTile>) -> Result<(),Self::Error>;
    fn dispenser_items(&self, x:i32,y:i32,z:i32) -> Result<[Option<ItemStackCore>;9],Self::Error>;
    fn set_dispenser_items(&mut self, x:i32,y:i32,z:i32,items:[Option<ItemStackCore>;9]) -> Result<(),Self::Error>;
}
pub struct RedstoneRuntime<W: RedstoneWorld> { /* world, TickQueue, time:i64, suppress_callbacks:bool, burnout */ }
```

Методы зеркалят native: `set_block`, `set_meta_notify`, `set_meta_raw`,
`notify_neighbors` (порядок выше), `schedule` через `TickQueue::schedule`
(`ScheduleContext{time, area_loaded(radius 8), remote:false, world_block}`),
`pump(force)`, `activate`, `block_event`, `powering_to_world/access`,
`any_powering/providing`. Провод с JDK17 bucket-order helper + юнит-тест на
фикстуре; факел delay 2 и burnout как поле runtime; истечение строго `time−100`.
Probe: stdin `input.tsv`, только `event/power/state/tiles/queue/identities/summary`
в native-порядке; неизвестный ID/незагруженная клетка = ошибка с пустым stdout.

## A02 — Rust core: поршень и диспенсер

Владеет: `crates/beta-core/src/redstone_piston.rs`, `redstone_dispenser.rs`,
только регистрация диспатча в `redstone.rs`, `tests/redstone_piston_fixture.rs`,
`tests/redstone_dispenser_fixture.rs`, handoff/status.
Реализация `jq.h/f/a(int,fd,III,Z)/i`, `h`(34), `ut`(36)+`uk`, лимит 12,
отказы для 13/обсидиана/TE-блоков по native `uu.h()/uu.m()`. Диспенсер:
rising-edge `fd.s`, задержка 4, слот и spawn-записи; полёт снарядов только
`SpawnRecord`.

## A03 — viewer runtime (после A01+A02)

Владеет: `crates/beta-viewer/src/redstone_runtime.rs`, `main.rs`,
`door_runtime.rs` (только вызовы), `tests/redstone_runtime.rs`, handoff/status.
Отдельный `RedstoneRuntime<BlockSceneAdapter>` с собственной очередью и
`world_time`; pump каждый 50 мс (порядок: redstone **после** fluid, **до** grass).
Адаптер пишет в клонированную `BlockScene` и публикует атомарно; relight клеток 76
при тоггле обязателен. Клик: рычаг/кнопка → `activate`; железная дверь — no-op;
деревянная — питание приоритетнее клика. Плита: токен `player` = AABB ∩ box;
`mob/any` недоступны (нет мобов) — честное ограничение. Размещение redstone
в viewer не добавляется.

## C02 — strict runner (Codex)

Владеет: `tools/parity/redstone_run.py`, `redstone_review.py`,
`tests/python/test_redstone_runner.py`. Протокол как `ticks_queue_run.py`: вход
из фикстур, probe `examples/redstone_probe.rs`, ожидаемый поток байт-в-байт без
нормализации. Нет probe → `not_implemented`, strict ≠ 0. Мутации обязаны падать:
перестановка `notify`, due ±1, withheld schedule, мета провода ±1, burnout 8→7.

## C03 — приёмка и интеграция (Codex)

Владеет: `tools/parity/run.py` (группа `redstone`), `docs/progress.md`,
handoff/status, `queue.json`. Команды: corpus audit/live, unittests,
`run.py redstone --strict`, три fixture-теста, `beta-viewer --all-targets`,
fmt, clippy, `tools/check.py`, а также регрессии `ticks-queue` и `ticks-random`.

## Владение и worktrees

- C01: Codex, `agents/redstone-c01` — oracle+фикстуры.
- A01: Rust, `agents/redstone-a01` — сигналы.
- A02: Rust, `agents/redstone-a02` — поршень/диспенсер (после трейта A01).
- A03: Rust, `agents/redstone-a03` — viewer (после A01+A02).
- C02: Codex, `agents/redstone-c02` — runner.
- C03: Codex — регистрация группы, прогресс, интеграция в `main`.

## Явные ограничения

Не заявляется: полный redstone-паритет и цепи вне кейсов; entity-взаимодействия
(плиты — только скриптованный токен запросов; `steppedOn` не покрыт; диспенсер —
только spawn-запись; дропы — только факт spawn); placement поршня/повторителя
игроком; random-tick путь (только scheduled); механики позже Beta 1.7.3;
пересечения с жидкостями/песком/огнём/сущностями в общей очереди viewer (очереди
раздельные); рендер провода/рычага/кнопки/повторителя/поршня и анимация `uk`;
сохранение очереди/burnout (native её не сериализует); multiplayer и серверный JAR.
