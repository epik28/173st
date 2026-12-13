# TICKS-001: общие scheduled/random block ticks Beta 1.7.3

Статус: **DRAFT** (подготовлен для координатора; не назначен исполнителям).
Этап: 5.3. Эталон: pinned client JAR
`/home/andrew/173st/.local/minecraft/client-b1.7.3.jar`,
SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Серверный JAR в `.local/` отсутствует; все эталоны снимаются с клиентского JAR,
включая базовый `fd` с `a=false` (путь с очередью; в клиентском мире `a=true`).

## Цель и границы

Добавить в Rust-переализацию общий планировщик блоковых тиков и random-tick
цикл Beta 1.7.3, подключить к ним уже проверенные callbacks (песок/гравий,
рост, огонь) и определить сохраняемый снимок очереди. Эталонные ожидания
получаются вызовом настоящих классов JAR на синтетической in-memory сцене;
переписывать формулы на Java или Rust запрещено.

В границах карточки:

- `fd.c(IIIII)` — постановка в очередь, `fd.E`/`fd.F`/`qy`, `fd.a(Z)` — выборка
  и исполнение очереди, лимит 1000, порядок due/sequence, дедупликация;
- `fd.n()` — 80 random-tick выборок на активный чанк, общий LCG `fd.g`,
  общий `fd.r`, ветки cave/weather, `uu.n[]`-фильтр и вызов callbacks;
- границы загруженных чанков: `fd.a(IIIIII)` для очереди (±8), песок/гравий
  (±32), набор активных чанков вокруг игрока (±9 чанков);
- random-tick callbacks: трава (2), саженец (6), листва (18), грибы (39/40),
  огонь (51), пшеница (59), грядка (60), кактус (81), тростник (83);
- песок/гравий (12/13) только как потребители очереди: сам callback и падающая
  сущность уже приняты и не меняются;
- Rust-снимок очереди и RNG для продолжения после восстановления; файловую
  запись и NBT-размещение снимка владеет SAVE-001.

Вне границ: полная симуляция мира и потоковая загрузка чанков, все остальные
random-tickable ID (28, 31, 32, 37, 38, 50, 70, 72, 74–80, 86, 91, 92, 95),
redstone, entities/mobs, генерация деревьев, drops, урон/горение сущностей,
пиксельный паритет, FPS, multiplayer.

## Нативные факты из pinned client JAR

Все сигнатуры ниже получены `javap -p`/`javap -c -p` на классах JAR; поведение
выведено из байткода и будет зафиксировано oracle-сценами.

### `fd` (World)

```
private java.util.TreeSet E;                 // отложенные тики, порядок compareTo
private java.util.Set F;                     // дедупликация по equals
private java.util.Set P;                     // активные чанки: yy вокруг игроков
private int Q;                              // cooldown cave-ambience
protected int g;                            // int LCG random-tick состояния
public java.util.Random r;                   // world Random для callbacks
public boolean a;                           // isRemote: true = немедленный путь
private java.util.List d;                   // игроки
protected int m;                            // счётчик lightning-события

public void c(int,int,int,int,int)          // scheduleBlockUpdate(x,y,z,id,delay)
public boolean a(boolean)                   // tickUpdates: arg=true игнорирует due
protected void n()                         // random block ticks
public boolean a(int,int,int,int,int,int)   // isAreaLoaded(x0,y0,z0,x1,y1,z1)
public boolean f(int,int,int,int)           // setBlock(x,y,z,id)
public boolean b(int,int,int,int,int)       // setBlockAndMetadata(x,y,z,id,meta)
public int a(int,int,int)                   // getBlockId
public int e(int,int,int)                   // getBlockLightValue
public boolean e(int,int,int,int)           // updateLightByType
public boolean h(int,int,int)               // isBlockNormalCube
public boolean t(int,int,int)                // canLightningStrikeAt
public boolean C()                         // isRaining
public boolean B()                         // isThundering
public int m(int,int,int)                   // saved light value (lm.c(...,0))
public int a(enum eb,int,int,int)           // getSavedLightValue
public int e(int,int)                       // height value
public void a(double,double,double,String,float,float) // playSound
```

`fd.a(IIIIII)` сначала требует `y1 < 128` и `y2 >= 0`, затем для каждого
чанка `x1>>4..x2>>4`, `z1>>4..z2>>4` проверяет `cl.a(cx,cz)`. `fd.c` проверяет
область `(x-8,y-8,z-8)..(x+8,y+8,z+8)`; песок/гравий — `(x-32,...)..(x+32,...)`.
Из этого следует: по y планировщик принимает `-8..=135`, но `fd.a(III)`
(чтение блока) возвращает 0 вне `0..=127`, поэтому события с y вне `0..127`
навсегда удаляются при выборке без callback. Это должен зафиксировать C01.

`fd.c` по байткоду:

1. Всегда создаёт `new qy(...)`, то есть **расходует `qy.f` даже при отказе**
   (дедупликация, незагруженная область, remote-путь).
2. Если `a` (remote) и область загружена и блок в мире совпадает по id и `>0` —
   сразу вызывает `uu.a(fd,x,y,z,r)` и не трогает очередь.
3. Иначе, если область загружена: при `delay > 0` ставит `due = worldTime + delay`;
   при `delay <= 0` оставляет `due = 0`; затем добавляет в `F` и `E` только если
   равного элемента нет в `F`.

`fd.a(Z)`:

1. `E.size()` обязан быть равен `F.size()`, иначе
   `IllegalStateException("TickNextTick list out of synch")`.
2. Обрабатывает не более `min(E.size(),1000)` записей.
3. При `arg=false` останавливается на первой записи с `due > worldTime`;
   при `arg=true` время не проверяется.
4. Удаляет запись из `E` и `F` **до** проверки области и вызова callback.
5. Если область `±8` не загружена или id блока не совпал или `id <= 0` —
   callback не вызывается, запись потеряна.
6. Возвращает `!E.isEmpty()`.

Порядок мира-тика `fd.l()`: `...; a(false); n();` — очередь исполняется
**до** random ticks, поэтому правки очереди влияют на random-tick выборки.

### `qy` и `yy`

```
public class qy implements Comparable {
  private static long f;                    // глобальный счётчик последовательности
  public int a,b,c,d;                        // x,y,z,blockId
  public long e;                            // absolute due time
  private long g;                           // sequence
  public qy(int,int,int,int)
  public boolean equals(Object)             // (x,y,z,id), due/sequence игнорируются
  public int hashCode()                     // (((x*128*1024) + z*128) + y)*256 + id (int overflow)
  public qy a(long)                         // установить due
  public int a(qy)                          // compare due, затем sequence
  public int compareTo(Object)
}
```

`qy` в `TreeSet E` упорядочен парой `(due, sequence)`: равные due дают FIFO.
`F` — `HashSet`, поэтому порядок `F` не контрактный; fixture печатает `F`
отсортированным по identity.

```
public class yy {                          // ChunkCoordIntPair
  public final int a,b;
  public yy(int,int)
  public static int a(int,int)              // (x<0?MIN:0)|((x&32767)<<16)|(z<0?0x8000:0)|(z&32767)
  public int hashCode()
  public boolean equals(Object)
}
```

`fd.n()` строит `P` заново каждый тик: для каждого игрока из `d` добавляет
все `yy` в радиусе 9 чанков (19×19). Итерация `HashSet` зависит от JVM;
проект уже решил не объявлять её переносимым контрактом. Для точного C01
используется ровно один активный чанк; multi-chunk порядок остаётся
ограничением (см. ниже).

### `fd.n()` (random block ticks), точная структура

```
for each chunk (cx,cz) in P (HashSet order):
    lm chunk = c(cx,cz)
    if Q == 0:
        g = g*3 + 1013904223; bits = g>>2
        lx=bits&15; lz=(bits>>8)&15; ly=(bits>>16)&127
        if chunk.block(lx,ly,lz)==0
           && m(cx*16+lx,ly,cz*16+lz) <= r.nextInt(8)
           && a(eb.a,cx*16+lx,ly,cz*16+lz) <= 0:
              player = nearest player within 8 of center
              if player != null && distance(player, center) > 4:
                  playSound(center,"ambient.cave.cave",0.7f+r.nextFloat()*0.2f,0.8f)
                  Q = r.nextInt(12000) + 6000
    if r.nextInt(100000) == 0 && C() && B():
        g = g*3 + 1013904223; bits = g>>2
        x=cx*16+(bits&15); z=cz*16+((bits>>8)&15); y=e(x,z)
        if t(x,y,z): spawn lightning entity c; m = 2
    if r.nextInt(16) == 0:
        g = g*3 + 1013904223; bits = g>>2
        x=cx*16+(bits&15); z=cz*16+((bits>>8)&15); y=e(x,z)
        ... rain/snow branch (chunk light, block below, metadata, snow id) ...
    for i in 0..80:
        g = g*3 + 1013904223; bits = g>>2
        lx=bits&15; lz=(bits>>8)&15; ly=(bits>>16)&127
        id = chunk.blocks[(lx<<11)|(lz<<7)|ly] & 255
        if uu.n[id]: uu.m[id].a(fd, cx*16+lx, ly, cz*16+lz, r)
```

Важно: LCG `g` продвигается на каждой из 80 выборок независимо от `uu.n[]`;
`r` расходуется ветками и callbacks. `Q` уменьшается на 1 за тик, если `Q>0`. Callback
читает chunk заново на каждой выборке, поэтому правки предыдущего callback
видны следующей выборке.

### Блоки, участвующие в тиках

`uu.n[id]` (random tickable) истинно ровно для 32 ID:
`2, 6, 8, 10, 11, 18, 28, 31, 32, 37, 38, 39, 40, 50, 51, 59, 60, 70, 72,
74, 75, 76, 77, 78, 79, 80, 81, 83, 86, 91, 92, 95`.

Покрываемые этой карточкой callbacks:

| ID | класс | randomTickable | `uu.a(fd,III,Random)` | Прочее |
| --- | --- | --- | --- | --- |
| 2 | `wp` grass | да | `public void wp.a(fd,int,int,int,java.util.Random)` | уже принят |
| 6 | `he` sapling | да | `public void he.a(fd,int,int,int,java.util.Random)` + `he.c(...)` | уже принят |
| 12 | `gk` sand | нет | `public void gk.a(fd,int,int,int,java.util.Random)` (из pump) | `public int gk.e()` = 3; `public void gk.c(fd,int,int,int)`, `public void gk.b(fd,int,int,int,int)`; `public static boolean gk.c_(fd,int,int,int)`; `public static boolean gk.a` |
| 13 | `ne` gravel extends gk | нет | наследует | `public int ne.a(int,java.util.Random)` |
| 18 | `bk` leaves | да | `public void bk.a(fd,int,int,int,java.util.Random)` | уже принят |
| 39/40 | `tl` mushroom | да | `public void tl.a(fd,int,int,int,java.util.Random)` + `public boolean tl.g(fd,int,int,int)` | нет в Rust |
| 51 | `yq` fire | да | `public void yq.a(fd,int,int,int,java.util.Random)` + `public void yq.b(fd,int,int,int,java.util.Random)` | `public int yq.e()` = 40 |
| 59 | `ni` crops | да | `public void ni.a(fd,int,int,int,java.util.Random)` | уже принят |
| 60 | `vl` farmland | да | `public void vl.a(fd,int,int,int,java.util.Random)` | уже принят |
| 81 | `or` cactus | да | `public void or.a(fd,int,int,int,java.util.Random)` | уже принят |
| 83 | `ri` reed | да | `public void ri.a(fd,int,int,int,java.util.Random)` | уже принят |

`yq` (fire) в `fd.n()` и в `fd.a(Z)` вызывается одним и тем же `a(...)`;
`yq.a` сам переставляет себя в очередь через `fd.c(x,y,z,51,40)`.
`gk` и `ne` **не** участвуют в random ticks (`uu.n[12]=false`, `uu.n[13]=false`):
они попадают в очередь только из `gk.c`/`gk.b` (соседские callbacks и установка).

`xp`/`fd.a`-варианты для fire, которые надо перехватывать в oracle:
`fd.a(III)`, `fd.b(IIIII)`, `fd.c(IIIII)`, `fd.d(III)`, `fd.e(III)`,
`fd.e(IIII)`, `fd.f(IIII)`, `fd.h(III)`, `fd.t(III)`, `fd.C()`,
`fd.a(DDDLjava/lang/String;FF)`, `fd.a(Ljava/lang/String;DDDDDD)`,
`java.util.Random.nextInt(int)`, `java.util.Random.nextFloat()`.

## Что уже принято и НЕ переоткрывается

- FLUIDS-001: `tests/fixtures/fluids_tick/**`, `FluidsTickOracle.java`,
  `fluids_tick_corpus.py`, `tools/parity/fluids_tick_*`, группа `fluids-tick`,
  все water/lava transitions, `crates/beta-core/src/fluids.rs` и
  `crates/beta-viewer/src/fluid_runtime.rs`.
- WATER-SIM-001 / WATER-MOVE-001: `tests/fixtures/water_tick/**`,
  `water_tick_sources/**`, `water_tick_schedule/**`,
  `water_tick_schedule_extended/**`, `WaterTickOracle.java`,
  `WaterScheduleOracle.java`, `water_*_corpus.py`, группы `water-tick`,
  `water-schedule` и `beta_core::water` API.
- ENTITIES-001: `FallingEntityOracle`, `FallingCollisionOracle`,
  `FallingMotionWorldOracle`, `FallingMultiOracle` и модули
  `falling_entity_tick.rs` / `sand_fall.rs` — использовать как есть, не менять
  их контракты и фикстуры.
- `fire_tick.rs` (entity fire countdown), `fire_move`, `fire_contact` и прочие
  модели урона/горения сущностей из ENTITIES-001.
- RNG-001/RNG-002: существующий API `beta_core::java_random::JavaRandom` и
  группы `rng`, `rng-extended`. Аддитивные `state()/from_state()` допустимы
  только в A01 и не меняют существующие методы и фикстуры.
- `sand_schedule_world/native.tsv` и `crates/beta-viewer/tests/sand_scheduler_runtime.rs`
  сохраняются как регрессия; новый C01 не перезаписывает этот fixture.

## C01 — native oracle: очередь и random-tick выборки (Codex)

Владеет: `tools/oracle/src/TicksQueueOracle.java`,
`tools/oracle/src/TicksRandomOracle.java`,
`tools/oracle/ticks_queue_corpus.py`, `tools/oracle/ticks_random_corpus.py`,
`tests/fixtures/ticks_queue/**`, `tests/fixtures/ticks_random/**`,
`tests/python/test_ticks_queue_corpus.py`,
`tests/python/test_ticks_random_corpus.py`,
`tools/parity/ticks_queue_{run,review}.py`,
`tools/parity/ticks_random_{run,review}.py`.

Общие требования:

1. Проверить SHA-256 JAR до и после запуска; в заголовке фикстуры записать
   хеши классов `fd, qy, yy, uu, gk, ne, lm, ei` (для random дополнительно
   `wp, he, ni, vl, or, ri, tl, yq, bk`).
2. Синтетический `wt`/`bf` отдаёт только byte-array `lm`; никаких чтений
   сохранения, диска, генератора, сети или GL.
3. Каждый case стартует с `qy.f = 0` (reflection), явных `g`, `r`, `Q`,
   `worldTime`, `gk.a`, `a` (remote) и явного набора загруженных чанков.
4. Два независимых JVM run дают байт-идентичный stdout. Шум, отсутствие
   JAR/class provenance или расхождение — `error`.
5. Python checker проверяет header/hashes, input hash, точный набор и порядок
   строк, отсутствие лишних строк и audit. Strict runner сравнивает Rust probe
   с frozen native построчно.

### C01-Q: очередь `fd.c` / `fd.a(Z)` / `qy`

Формат `tests/fixtures/ticks_queue/{input.tsv,native.tsv,audit.json}`.
`input.tsv` содержит только setup-строки каждого case (`case`/`step`/`schedule`/
`pump`/`loaded`/`seed`); `native.tsv` добавляет `event`/`queue`/`identities`/
`state`/`summary`; checker требует совпадения setup-префиксов.
Заголовок: `#TICKS_QUEUE_NATIVE 1 jar=... fd=... qy=... yy=... uu=... gk=... ne=... lm=...`.
Сцена ограничена `loaded chunks x,z=-2..2`, `y=0..127` (плюс явные y-границы),
не более 1005 записей в очереди.

Каждый case фиксирует шаги и полное состояние после шага:

```
case <name> seed=<i64> gk_fall_instantly=<bool> remote=<bool> loaded=<x,z;...>
step <label> time=<i64>
schedule <x> <y> <z> <id> <delay>
pump <arg>
event <kind> <args...>          # callback:<id>:<x>:<y>:<z>:<draws> | spawn:<id>:<x>:<y>:<z> | set:<x>:<y>:<z>:<id> | schedule:<x>:<y>:<z>:<id>:<delay>
queue <x:y:z:id:due:seq;...>    # порядок TreeSet
identities <x:y:z:id;...>       # F, отсортирован по identity
state <x,y,z=id;...>            # только затронутые callback-ами клетки
summary pump=<bool> remaining=<bool> qy_f=<long> e_size=<n> f_size=<n> draws=<n>
#case_end
```

Обязательные сценарии:

1. `dedup-due-preserved` — повторный `fd.c` той же тройки (x,y,z,id) не меняет due.
2. `dedup-sequence-consumed` — повторный вызов расходует `qy.f`/`g`, порядок
   следующих равных due сохраняется.
3. `same-pos-different-id` — 12 и 13 на одной позиции сосуществуют.
4. `due-then-sequence-order` — порядок `(due, sequence)`, не порядок вызовов.
5. `pump-limit-1000` — 1001 запись: первый pump обрабатывает 1000 и возвращает
   `true`, второй — 1 и `false`; fixture хранит count/first/last, не 1001 строку.
6. `time-gate` — `due=3` и `due=5`, pump при `t=4` и `t=5`.
7. `pump-forced` — `fd.a(true)` обрабатывает всё независимо от due.
8. `stale-block-id` — блок заменён до due: запись удалена, callback не вызван.
9. `unloaded-at-schedule` — область ±8 не загружена: записи нет.
10. `unloaded-at-pump` — запись была поставлена, чанк выгружен: удалена без callback
    и без повторной попытки.
11. `y-boundary` — y ∈ {-9,-8,0,127,135,136}: фиксировать постановку и судьбу
    при pump (вне `0..127` — удаление без callback).
12. `delay-zero-negative` — delay 0 и -5 дают `due=0` и исполняются на ближайшем pump.
13. `remote-immediate` — `fd.a=true`: callback сразу, очередь пуста; при несовпадении
    id — ничего; `qy.f` расходуется.
14. `block-id-zero` — id 0 ставится в очередь, при pump удаляется без callback.
15. `reschedule-after-commit` — после pump та же тройка ставится снова с новым due/seq.
16. `nested-schedule-on-instant-fall` — колонна из двух песков, `gk.a=true`:
    падение нижнего через `fd.f` порождает вложенные `fd.c` для верхнего; фиксируется
    точный порядок callback-ов и новых записей внутри одного pump.
17. `rng-shared-across-callbacks` — синтетический `uu` ID 202 с
    `nextInt(37)` в callback: три записи в очереди делят `fd.r`, fixture хранит
    значения выборок по порядку.
18. `due-overflow-wrap` — `worldTime = i64::MAX - 1`, delay 3: due заворачивается
    как Java long; запись фиксируется с отрицательным due и исполняется по
    правилу `due <= worldTime`.

### C01-R: `fd.n()` random-tick цикл

Формат `tests/fixtures/ticks_random/{input.tsv,native.tsv,audit.json}`.
`input.tsv` содержит setup каждого case; `native.tsv` — записанные выборки,
draws, callbacks и финальное состояние. Float-значения печатаются как
hex raw bits (`Float.floatToRawIntBits`), не как десятичная дробь.
Заголовок: `#TICKS_RANDOM_NATIVE 1 jar=... fd=... lm=... uu=... yy=...`.
`P` подменяется на `AbstractSet` ровно с одним `yy(cx,cz)` через reflection:
порядок `HashSet` не объявляется контрактом; membership уже покрыт
`active_chunk_set/native_jdk17.tsv`. Синтетические `uu` ID 200 (tickable) и
201 (inert) регистрируются до создания мира; это проверяет только `fd.n`,
не поведение реальных блоков. `r` — реальный `java.util.Random`, обёрнутый
в записывающий subclass.

Запись:

```
case <name> chunk=<cx,cz> g0=<i32> seed=<i64> q=<i32> time=<i64> players=<x,y,z;...>
chunk_sha256 <hex>
selection <i> <g_before> <g_after> <x> <y> <z> <id> <tickable> <callback>
draw <scope> <kind> <arg> <value>        # scope=cave|lightning|rain|callback:<i>
callback <i> <id> <x> <y> <z> <draws_before> <draws_after>
edit <x> <y> <z> <before> <after>
state g=<i32> q=<i32> draws=<n> chunk_sha256=<hex>
```

Обязательные сценарии:

1. `air-only` — 80 продвижений LCG, два weather-дро, нет callbacks.
2. `all-tickable` — 80 callbacks, каждый тянет `nextInt(37)`.
3. `mixed-gate` — tickable/inert/air по шаблону; LCG продвигается всегда.
4. `shared-rng` — callbacks и weather делят `r`, порядок дро зафиксирован.
5. `callback-mutates-later` — callback меняет блок, который будет выбран позже;
   следующая выборка видит новое значение.
6. `negative-chunk` — `cx=-2, cz=3`, отрицательные мировые координаты.
7. `lcg-extremes` — `g = i32::MIN`, `i32::MAX`, `0`, `-1`; арифметический `>>`.
8. `cave-sound-trigger` — `Q=0`, условия ветки принудительно истинны; фиксируются
    дополнительное продвижение `g`, `nextFloat`, `nextInt(12000)`, новый `Q`.
9. `cave-sound-miss` — `Q=0`, но игрок отсутствует/далеко: только продвижение `g`.
10. `weather-no-trigger` — seed, при котором оба погодных дро не входят в ветки.
11. `rain-branch` — seed с `nextInt(16)==0`, погодные запросы к chunk/world
    подменены и записаны.
12. `lightning-branch` — seed с `nextInt(100000)==0`, `C()/B()` истинны,
    `t(...)` истинен; spawn перехвачен, `m=2`.

## C02 — native oracle: огонь (Codex)

Владеет: `tools/oracle/src/TicksFireOracle.java`,
`tools/oracle/src/TicksMushroomOracle.java`,
`tools/oracle/ticks_fire_corpus.py`, `tests/fixtures/ticks_fire/**`, `tests/fixtures/ticks_mushroom/**`,
`tests/python/test_ticks_fire_corpus.py`,
`tests/python/test_ticks_mushroom_corpus.py`,
`tools/parity/ticks_fire_{run,review}.py`,
`tools/parity/ticks_mushroom_{run,review}.py`.

Формат `tests/fixtures/ticks_fire/{input.tsv,native.tsv,audit.json}`.
`input.tsv` содержит setup сцены; `native.tsv` — упорядоченные world-вызовы,
RNG-дро, очередь и финальные блоки.
Заголовок: `#TICKS_FIRE_NATIVE 1 jar=... fd=... uu=... yq=... lm=...`.
Сцена: полностью загруженная область `x,z=-4..4`, `y=60..70`, явные блоки и
metadata, `worldTime`, `raining`, `seed`. Oracle перехватывает все `fd`-вызовы
из allowlist выше и все RNG-дро; фиксирует порядок, финальные блоки и очередь.
Лимиты: 256 world-writes, 4096 RNG-draws на сцену; превышение — ошибка.

Сценарии: `idle-meta0`, `idle-meta15`, `burnable-wood-meta7`,
`burnable-leaves-meta15`, `no-support`, `rain-exposed`, `rain-sheltered`,
`spread-into-air`, `fire-neighbors`, `y-zero`, `loaded-edge`,
`infinite-burn-netherrack`, `non-burnable-surround`.

### C02-P: недостающие growth callbacks

Формат `tests/fixtures/ticks_mushroom/{input.tsv,native.tsv,audit.json}`.
Oracle `TicksMushroomOracle.java` вызывает настоящий `tl.a(fd,III,Random)` на
ограниченной сцене `x,z=-4..4`, `y=60..70`; фиксирует opacity/light запросы,
`fd.f` правки, RNG-дро и полное состояние. Сценарии: оба ID 39/40, no-op
(`nextInt(100)!=0`), валидный spread, запрет по opacity, запрет по light,
неудачная установка блока. Не более 16 правок и 256 дро на сцену.

## A01 — Rust: очередь, снимок, random driver, dispatch (Rust executor)

Владеет: `crates/beta-core/src/tick_queue.rs` (новый),
`crates/beta-core/src/random_tick.rs` (новый),
`crates/beta-core/src/random_block_runtime.rs`,
`crates/beta-core/src/java_random.rs` (только аддитивно),
`crates/beta-core/src/lib.rs`,
`crates/beta-core/examples/ticks_queue_probe.rs`,
`crates/beta-core/examples/ticks_random_probe.rs`,
`crates/beta-core/tests/ticks_queue_fixture.rs`,
`crates/beta-core/tests/ticks_random_fixture.rs`,
`docs/handoffs/agy.md`, `docs/tasks/status/agy.json`.

Требования:

1. `tick_queue.rs`: точная модель `fd.c`/`fd.a(Z)`/`qy`, включая расход
   sequence на каждый вызов, дедупликацию по identity, `(due,sequence)`-порядок,
   лимит 1000, `force`-режим, удаление до callback, проверку области при pump,
   invariant E/F. Публично минимум:
   `TickQueue::schedule`, `TickQueue::pop_due`, `TickQueue::snapshot`, `TickQueue::restore`,
   `TickQueue::encode`, `TickQueue::decode`, `ScheduledTick { due: i64, sequence: i64, ... }`, `ScheduleOutcome`,
   `QueueError`. `pop_due` удаляет записи до callback, как native. Лимит буфера
   документируется (`MAX_PENDING`), переполнение — ошибка, не молчаливая потеря.
2. `random_tick.rs`: `RandomTickState { lcg: i32, cave_cooldown: i32,
   rng: JavaRandom }`, trait мира/чанка с явными `Loaded`/`Unloaded` и ошибками,
   полная структура `fd.n()` для одного активного чанка, включая cave/weather
   ветки и 80-выборок. Мульти-chunk порядок принимается снаружи явным списком
   и не объявляется нативным. Отсутствующий чанк не превращается в воздух.
3. `random_block_runtime.rs`: единый dispatch по ID; существующие вызовы
   2/6/18/39/40/51/59/60/81/83 маршрутизируются в принятые модули (без
   копирования формул); 8/9/10/11 возвращаются как `Dispatch::Fluid(id)` и
   исполняются существующим FLUIDS runtime, не этим модулем; неизвестный ID
   даёт `Unsupported(id)` и останавливает проход без скрытого расхода RNG.
4. `java_random.rs`: аддитивно `pub const fn state(&self) -> u64` и
   `pub const fn from_state(state: u64) -> Self`; `from_state` не перемешивает
   seed и хранит только 48 бит. Существующие методы и фикстуры RNG не меняются.
5. Снимок: versioned запись `world_time`, `next_sequence: i64`, `lcg`, `cave_cooldown`,
   `java_random_state`, entries в порядке `(due,sequence)`; restore валидирует
   лимиты, уникальность sequence и identity, `next_sequence > max(sequence)`; due считается `wrapping_add`, как Java long,
   и переполнение фиксируется отдельным C01 case.
   Round-trip байт-идентичен; продолжение после restore совпадает с нативным
   полным прогоном C01 fixture.
6. Probe-бинари читают frozen suite из stdin и печатают только упорядоченные
   record-строки; никаких логов в stdout.

## A02 — Rust: огонь и грибы (Rust executor, после A01/C02)

Владеет: `crates/beta-core/src/fire_block.rs` (новый),
`crates/beta-core/src/mushroom_tick.rs` (новый),
`crates/beta-core/src/lib.rs` (только после A01),
`crates/beta-core/examples/ticks_fire_probe.rs`,
`crates/beta-core/tests/ticks_fire_fixture.rs`,
`crates/beta-core/tests/ticks_mushroom_fixture.rs`,
`docs/handoffs/agy.md`, `docs/tasks/status/agy.json`.

Требования: точная реализация `yq.a` в bounded-сцене C02 (spread, rain,
infinite-burn, support, schedule 40, порядок RNG) и `tl.a` для грибов; никаких
новых правил сверх C02 fixture. Unsupported world query → ошибка, не воздух.
Огонь проверяется в core; подключение огня к viewer-циклу отложено
(см. «Явные ограничения»).

## A03 — viewer runtime (Rust executor, после A01)

Владеет: `crates/beta-viewer/src/tick_runtime.rs` (новый),
`crates/beta-viewer/src/main.rs`,
`crates/beta-viewer/src/grass_runtime.rs`,
`crates/beta-viewer/src/sand_scheduler_runtime.rs`,
`crates/beta-viewer/src/falling_runtime.rs`,
`crates/beta-viewer/tests/sand_scheduler_runtime.rs`,
`crates/beta-viewer/tests/ticks_runtime.rs`,
`docs/handoffs/agy.md`, `docs/tasks/status/agy.json`.

Требования:

1. Один 20 Hz `tick_runtime` с `world_time`, общей `TickQueue` и
   `RandomTickState`; порядок тика как `fd.l()`: pump очереди, затем random.
2. Заменить самодельный `tick_grass` на dispatch A01; сохранить bounded
   «не более одной публикации за тик» только если это явно документировано как
   ограничение viewer, не как нативный контракт. Предпочтительно исполнять весь
   проход и публиковать правки пакетно.
3. `sand_scheduler_runtime` становится тонким адаптером над core-очередью;
   `sand_schedule_world` тест остаётся зелёным. Подключить очередь к
   установке/удалению/соседским изменениям поддержанных блоков.
4. `SpawnFallingEntity` создаёт bounded falling-block entity, тикает её через
   `falling_runtime::plan_tick` с `Scene::colliders_in`, ставит блок при landing
   и удаляет сущность; не более 64 сущностей.
5. Random pass запускается только если все чанки `P` (игрок ±9 чанков) входят
   в загруженную сцену; иначе проход пропускается целиком без продвижения
   `g`/`r` и с записью в лог. Частичный проход запрещён.
6. FLUIDS-001 A02 (fluid runtime) не трогается: `fluid_runtime.rs`,
   `water_runtime.rs` и water fixtures остаются как есть; жидкости в общей
   очереди только сохраняют порядок, переходы исполняет существующий runtime.

## C03 — приёмка и интеграция (Codex)

Владеет: `tools/parity/run.py` (регистрация группы `ticks`),
`tools/parity/ticks_run.py`, `tools/parity/ticks_review.py`,
`docs/progress.md`, `docs/handoffs/codex.md`, `docs/tasks/status/codex.json`,
`docs/tasks/queue.json`, интеграцией в `main`.

Команды приёмки (все должны быть PASS; `skip`/`not_implemented` не успех):

```
python3 tools/oracle/ticks_queue_corpus.py
python3 tools/oracle/ticks_queue_corpus.py --live
python3 tools/oracle/ticks_random_corpus.py
python3 tools/oracle/ticks_random_corpus.py --live
python3 tools/oracle/ticks_fire_corpus.py
python3 tools/oracle/ticks_fire_corpus.py --live
python3 tools/oracle/ticks_mushroom_corpus.py
python3 -m unittest tests.python.test_ticks_queue_corpus tests.python.test_ticks_random_corpus tests.python.test_ticks_fire_corpus tests.python.test_ticks_mushroom_corpus -v
python3 tools/parity/run.py ticks --strict
cargo test --locked --offline -p beta-core --test ticks_queue_fixture
cargo test --locked --offline -p beta-core --test ticks_random_fixture
cargo test --locked --offline -p beta-core --test ticks_fire_fixture
cargo test --locked --offline -p beta-core --test ticks_mushroom_fixture
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
python3 tools/check.py
# регрессии замороженных контрактов:
python3 tools/parity/run.py water-tick --strict
python3 tools/parity/run.py water-schedule --strict
python3 tools/parity/run.py fluids-tick --strict
cargo test --locked --offline -p beta-viewer --test sand_scheduler_runtime
```

Дополнительно: mutation-тесты (перестановка двух queue entries, изменение due,
изменение `g`, изменение seed, удалённая callback-строка, unloaded→loaded)
обязаны проваливать сравнение; source/JAR hashes до и после совпадают.

## Владение файлами и worktrees

- `TICKS-001-C01` (Codex, `agents/ticks-c01`): `tools/oracle/**`,
  `tests/fixtures/ticks_queue/**`, `tests/fixtures/ticks_random/**`,
  `tests/python/test_ticks_queue_corpus.py`,
  `tests/python/test_ticks_random_corpus.py`, `tools/parity/ticks_queue_*`,
  `tools/parity/ticks_random_*`.
- `TICKS-001-C02` (Codex, `agents/ticks-c02`): `tools/oracle/**`,
  `tests/fixtures/ticks_fire/**`, `tests/fixtures/ticks_mushroom/**`,
  `tests/python/test_ticks_fire_corpus.py`,
  `tests/python/test_ticks_mushroom_corpus.py`,
  `tools/parity/ticks_fire_*`, `tools/parity/ticks_mushroom_*`.
- `TICKS-001-A01` (Rust, `agents/ticks-a01`, зависит от C01): файлы A01 выше.
- `TICKS-001-A02` (Rust, `agents/ticks-a02`, зависит от C02 и A01): файлы A02.
- `TICKS-001-A03` (Rust, `agents/ticks-a03`, зависит от A01): файлы A03.
- `TICKS-001-C03` (Codex): общая очередь, `run.py`, прогресс, handoff/status,
  интеграция в `main`.

C01 и C02 не редактируют `tools/parity/run.py` параллельно; регистрацию
группы `ticks` делает C03 после слияния runner-модулей.

## Явные ограничения

Карточка **не заявляет**: переносимый порядок итерации `HashSet` активных
чанков (для точного паритета используется один чанк; multi-chunk порядок —
явный вход, не нативный контракт); нативное сохранение отложенных тиков
(в client JAR `fd.E/F` не сериализуются: единственные ссылки — конструктор,
`fd.c`, `fd.a(Z)`; в `lm`/`ei` нет полей очереди). Rust-снимок — формат проекта
для SAVE-001, а не native parity. Также не заявляются: потоковая загрузка
чанков и генерация мира, все random-tickable блоки, redstone, entities/mobs,
mob spawning, drops, урон и горение сущностей, полный fluid runtime,
multiplayer, серверный JAR, пиксельный паритет и FPS. Огонь и грибы
реализуются и проверяются в `beta-core`; их подключение к viewer-циклу и
визуализация остаются следующей волне.
