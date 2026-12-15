# DIMENSIONS-003 — генерация Незера и реальный переход измерений в viewer

## Цель и границы

Первый срез после принятых DIMENSIONS-001 (портал/переход/транспорт/погода в
core, байт-в-байт с нативным оракулом) и DIMENSIONS-002 (рендер блока портала 90
и погода/время в viewer): воспроизвести базовую генерацию чанка Незера
(`qn` за provider `wd`) в чистом Rust и подключить настоящий переключатель
Overworld (0) ↔ Nether (-1) в viewer на ограниченном окне 5×5 чанков.

Эталон — закреплённый клиент `client-b1.7.3.jar` (SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
Server JAR отсутствует и не требуется.

В границах:
- `qn` как `cl`: `b(II)` (getChunk), `a(II[B)` (terrain), `b(II[B)`
  (колонки: bedrock/lava/soul sand/gravel), `fv.a(cl,fd,II[B)` через
  `pk` (Hell caves) — БЕЗ `qn.a(cl,II)` populate;
- `wd` (WorldProviderHell): dimension `-1`, biome manager `hd(kd.l,1,0)`,
  fog `b(FF)`, sun brightness `a(JF)=0.5f`, `f()=false`, `b()` → `qn`;
- `WorldType::Hell` в `beta_core::worldgen` поверх `noise.rs`/`java_random`;
- viewer: смена активной сцены по нативному контакту с порталом через уже
  принятые `dimensions::travel::{scale_travel,find_portal,make_portal,
  travel_via_portal}`, два слота 5×5 в памяти, генерация окна Незера из
  `WorldMetadata.seed`.

Вне границ:
- populate Незера (`qn.a(cl,II)`: lava springs `qc`, fire `xs`, glowstone
  `gd`/`sf`, mushrooms `be`) и любые структуры;
- загрузка `DIM-1/region/*.mcr` (в срезе нет; см. «Ограничения»);
- потоковая загрузка, чанки дальше окна 5×5, произвольный radius 128 за
  пределами окна;
- multiplayer, серверный JAR, `dc/xz` MP-пути;
- сохранение перехода: запись в `DIM-1`, в `level.dat` или в overworld
  region при активном Незере;
- мобы Незера, спавн портала, распространение огня, полный AI;
- пиксельный паритет неба/тумана/частиц Незера;
- flat/large-biomes/Sky (`ay`), полный `Minecraft.m()` (требует GUI).

## Что НЕ переоткрывается

- `crates/beta-core/src/dimensions.rs` и `tests/fixtures/dimensions/*`
  (DIMENSIONS-001): портал, travel, транспорт, weather sequence. Только
  использование принятого API.
- `crates/beta-core/src/weather.rs`, `light.rs`, `world.rs`, `motion.rs` и их
  фикстуры: контракты не меняются.
- `WorldType::Normal` и `tests/fixtures/worldgen/*` (WORLDGEN-001): формат
  input TSV (4 колонки), `worldgen_probe`, `generate_chunk_detail` и
  `NativeNoise` для Normal заморожены; Hell добавляется аддитивно.
- DIMENSIONS-002: `portal.rs`, `portal_runtime.rs`, `weather_runtime.rs`
  (семантика `timeInPortal`, события `portal.trigger`/`portal.travel`,
  скалярное небо). A02 расширяет их, не меняя принятые значения.
- `world_select`/`loader` для Overworld: путь `level.dat` + корневые
  `r.x.z.mcr`, окно 5×5 вокруг spawn и фиксированные сцены не
  переписываются.

## Нативные факты для C01 (проверять javap по закреплённому JAR)

`qn implements cl` (класс чанк-провайдера Незера):
```
public qn(fd, long);                       descriptor: (Lfd;J)V
public void a(int, int, byte[]);           descriptor: (II[B)V   // terrain
public void b(int, int, byte[]);           descriptor: (II[B)V   // колонки
public lm c(int, int);                    descriptor: (II)Llm;  // = b(II)
public lm b(int, int);                    descriptor: (II)Llm;  // getChunk
private double[] a(double[], int, int, int, int, int, int);  // density
public boolean a(int, int);               descriptor: (II)Z     // true
public void a(cl, int, int);              descriptor: (Lcl;II)V // populate
public boolean a(boolean, yb);            descriptor: (ZLyb;)Z   // true
public boolean a();                      descriptor: ()Z       // false
public boolean b();                      descriptor: ()Z       // true
public String c();                        // "HellRandomLevelSource"
```

`wd extends xa` (WorldProviderHell):
```
public wd();
public void a();                          // hd(kd.l,1.0,0.0); c=d=e=true; g=-1
public bt b(float, float);                 // fog (0.2, 0.03, 0.03)
protected void e();                       // fog density 0.1f вместо 0.05f
public cl b();                            // new qn(this.a, this.a.s())
public boolean a(int, int);
public float a(long, float);               // 0.5f
public boolean f();                       // false: нет неба
```
`xa.a(int)`: `-1 → new wd()`, `0 → new rh()`, `1 → new ay()`, иначе null.
`hd extends xv`: `public hd(kd, double, double)`; `kd.l` — биом "Hell".
`fv` (MapGenBase): `public void a(cl, fd, int, int, byte[])`;
`protected void a(fd, int, int, int, int, byte[])`.
`pk extends fv` (Hell caves): `public pk()`,
`protected void a(int,int,byte[],double,double,double)`,
`protected void a(int,int,byte[],double,double,double,float,float,float,int,int,double)`,
`protected void a(fd,int,int,int,int,byte[])`.
Populate-классы (вне среза): `qc(int)`, `xs()`, `gd()`, `sf()`,
`be(int)`; все имеют `public boolean a(fd, Random, int, int, int)`.

Путь `qn.b(II)` (getChunk):
1. `h.setSeed(cx*341873128712L + cz*132897987541L)`;
2. `byte[32768]`; `a(II[B)` — terrain:
   - плотностной куб 5×17×5 (`private a`), интерполяция 4×8×4;
   - `y < 32` и плотность ≤ 0 → lava (uu.E, id 11);
   - плотность > 0 → hellrock (uu.bc, id 87);
3. `b(II[B)` — колонки:
   - bedrock (uu.A, id 7) при `y >= 127 - rand(5)` и `y <= rand(5)`;
   - около y=64: hellsand (uu.bd, id 88) / gravel (uu.G, id 13) / lava;
4. `s.a(this, world, cx, cz, blocks)` — `pk` (Hell caves) вырезает в
   воздух только hellrock (87), dirt (3) и grass (2); lava не трогает;
5. `new lm(world, blocks, cx, cz)`; metadata не пишется (нули), height map
   считает `lm`.

Конструктор `qn`: один `new Random(seed)`, затем `uf` в порядке
`16,16,8,4,4,10,16` — те же первые семь шумов, что у `yf`, но БЕЗ
завершающего 8-октавного (`yf` создаёт его восьмым). Плотность Незера:
`684.412`, `2053.236`, делители `80/60/80`, `Math.cos(y)`-форма, иной
height offset; у `yf` — климат/биомы и surface pass, у `qn` их нет.

Предварительный сэмпл scratch-пробы (не fixture; C01 фиксирует своё):
seed 0, chunk 0,0, полный getChunk — histogram
`{0:5317, 7:1548, 13:3, 87:25900}`; seed 0, chunk -3,2 —
`{0:10063, 7:1532, 11:738, 13:20, 87:20385, 88:30}`. Glowstone (89) в
базовой генерации отсутствует — только populate.

## C01 — независимый native oracle (Codex)

Владеет: `tools/oracle/src/DimensionsNetherOracle.java`,
`tools/oracle/nether_corpus.py`, `tests/fixtures/dimensions_nether/*`,
`tools/parity/nether_run.py`, `tools/parity/nether_review.py`,
`tools/parity/run.py` (группа `nether`),
`tests/python/test_dimensions_nether_corpus.py`, своим status/handoff.

Обязательно:
1. Проверить SHA JAR до и после; зафиксировать хеши `.class` и точные
   javap-сигнатуры в `provenance.json`: `xa wd hd kd qn fd lm uu cl fv pk uf
   wt` (и `in`, если stub его использует; уже закреплённые в
   `tests/fixtures/dimensions/provenance.json` значения переиспользовать,
   новые посчитать заново). Populate-классы `qc/xs/gd/sf/be/pg` в срез не
   входят.
2. Синтетический `fd`-подкласс (прецедент `LightUpdateOracle.W` /
   `DimensionsPortalOracle.W`), настоящий `xa.a(-1)`, `provider.e()`,
   настоящий `qn(fd,long)`, `qn.b(II)`, `qn.a(II[B)`, `qn.b(II[B)`,
   `lm` поля `b`/`e`/`h`. Stub `cl`/`wt`: без конструктора мира и без доступа
   к сохранению (`world_constructors=0`, `save_access=false`).
3. Seeds/чанки: тот же канонический набор, что WORLDGEN-001:
   seeds `0,1,-1,-(1<<63),(1<<63)-1,12345`; chunks
   `(0,0),(-1,0),(0,-1),(-1,-1),(7,-3)`.
4. На чанк захватить: `block_ids_hex` (`lm.b`), `metadata_hex`
   (`lm.e.a`, 16384 nibble; обязан быть нулевым, но захватывается),
   `height_hex` (`lm.h`), histogram по id, raw f64 `density_hex` (425
   значений `qn.o` после getChunk). Никаких переписанных формул шума в
   Java.
5. Строка фактов `wd`: `g` (dimension), класс `b()` (`qn`), класс
   менеджера биомов (`hd`) и имя `kd.l`, `f()`, `a(JF)` f32 bits,
   `b(FF)` три f64 bits, `e()` массив `f[16]` f32 bits, `c()`.
6. TSV: f64 raw bits hex16, f32 raw bits hex8, bool `true/false`, два
   независимых JVM-прогона побайтово равны. Нет JAR/оракула →
   `error`/`not_implemented`, никогда `pass`.
7. Лимиты: ≤25 строк чанков, ≤8 MiB, полный разбор до выдачи stdout.

## A01 — Rust Hell worldgen в beta-core (Rust executor)

Владеет только: `crates/beta-core/src/worldgen.rs` (аддитивно:
`WorldType::Hell`), `crates/beta-core/examples/worldgen_nether_probe.rs`
(новый), `crates/beta-core/tests/worldgen_hell.rs` (новый), своим
status/handoff. Не трогать fixtures, `worldgen_probe`, Normal-контракт,
viewer.

Требования:
- `generate_chunk(seed, cx, cz, WorldType::Hell)` возвращает
  `GeneratedChunk`: `blocks` 32768, `metadata` нули, `height_map` по
  тому же правилу, что `lm`; `biomes/temperature/rainfall/mixing` —
  документированные нулевые sentinels (в Незере нет климата/биомов),
  это явно записано в doc-комментарии.
- Hell-генератор внутри `worldgen.rs`: порядок инициализации шумов
  `16,16,8,4,4,10,16` (без восьмого), `JavaRandom` из seed; плотность с
  нативными константами и порядком f64-операций; интерполяция 4×8×4;
  lava при y<32; колоночный проход (bedrock floor/ceiling, lava, soul
  sand, gravel); Hell caves `pk` с тем же скелетом random walk, что
  принятый `carve_caves`, но с нативными проверками блоков (вырезаются
  только hellrock/dirt/grass) без refill лавы.
- `generate_hell_chunk_detail` (новый тип, аддитивно) отдаёт density
  `[f64;425]` и p/q/r `[f64;256]` для probe; `NativeNoise`/Normal API не
  меняются.
- Populate Незера не реализуется.
- Probe читает тот же строгий 4-колоночный TSV, но вызывает Hell;
  ошибки/лимиты/duplicate id/финальный LF разбираются до вывода.
- Unit-тесты не считаются доказательством нативного паритета; паритет
  доказывает C01-фикстура.

## A02 — viewer: переключение измерения (Rust executor)

Владеет: `crates/beta-viewer/src/dimension_runtime.rs` (новый),
`crates/beta-viewer/src/portal_runtime.rs` (аддитивно),
`crates/beta-viewer/src/weather_runtime.rs` (setter dimension),
`crates/beta-viewer/src/main.rs`, `crates/beta-viewer/src/loader.rs`
(только если нужен хелпер для ChunkData из генератора), тестами в них,
своим status/handoff. Зависит от принятого A01.

Требования:
- `dimension_runtime`: два слота `DimensionSlot { dimension,
  scene_chunks: Vec<SceneChunk>, block_scene: BlockScene }`; активный
  слот один, неактивный хранится в памяти и НИКОГДА не перечитывается с
  диска. Память ограничена: ≤25 чанков × 2 слота.
- По событию `PortalEvent::Travel` (один раз за пересечение):
  `scale_travel(position, from, to)`; окно 5×5 Незера генерируется из
  `WorldMetadata.seed` через A01 вокруг `floor(scaled/16)`; собрать
  `SceneChunk`/`BlockScene`; построить `Grid` (только ненулевые клетки,
  ≤819200) и вызвать принятые `find_portal`/`make_portal`/
  `travel_via_portal` с детерминированно засеянным `JavaRandom`
  (нативный `ur` сида не принимает; политика детерминизма viewer
  записывается явно); применить `TravelOutcome.writes` к целевому
  `BlockScene` атомарно через `apply_block_states` (неподдерживаемый id
  откатывает весь переход); применить позицию к контроллеру с явной
  конверсией feet ↔ `sn.aM/aN/aO` и тестом round-trip, yaw сохранить,
  pitch = 0.
- Контакт и cooldown: использовать принятую модель `portal_contact`
  (`gs.S()`: при `z > 0` → `z = 10`, иначе `inPortal = true`) вместе с
  f32 `timeInPortal`; после перехода `z = 10`, поэтому нативный
  ping-pong невозможен, пока игрок стоит в портале. Принятая f32
  семантика `PortalRuntime` не меняется, cooldown добавляется аддитивно.
- Переключить `weather_runtime` dimension, `light_dimension` и небо
  (`sky_subtraction` для Незера = 11); f32 `PortalRuntime` не сбрасывать
  (нативно таймер остаётся 1.0 и обязан спадать 0.05/тик вне контакта).
- Чанки Незера: `ChunkData::from_raw` с metadata из A01, `sky_light = 0`,
  `block_light`: только эмиттеры (лава 10/11, glowstone 89) = 15 по
  принятой таблице `emission_level`; распространение света в этом
  срезе не реализуется (ограничение). Добавить mapping для hellsand 88,
  если его нет.
- Возврат: восстановить Overworld-слот из памяти, найти в нём портал,
  применить обратный масштаб.
- Save guard: пока активный dimension != 0, `save_disposable_copy_inner`
  обязан вернуть ошибку; Незер не пишется ни в `DIM-1`, ни в overworld
  region, ни в `level.dat`.
- Не менять принятую семантику `timeInPortal`; юнит-тесты покрывают
  слоты/масштаб/поиск-создание портала на малой сетке/save guard, но не
  заменяют C02 Xvfb smoke.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/nether_corpus.py --live --write
python3 tools/oracle/nether_corpus.py
python3 tools/parity/run.py nether --strict
python3 tools/parity/verify_report.py artifacts/parity/nether/run-*/report.json --protocol
cargo test -p beta-core --locked --offline worldgen_hell
cargo test -p beta-viewer --locked --offline dimension
python3 tools/check.py
cargo build --workspace --all-targets --locked --offline
```
Плюс Xvfb smoke viewer (не pixel parity). Сверить SHA исполнителя из
очереди, diff, чистоту worktree, неизменность JAR и исходного мира; audit
native-вызовов и хеши классов. Статусы `pass/fail/skip/error/
not_implemented` разделять; при расхождении — `blocked` с
input/expected/actual и SHA, фикстуру не ослаблять.

## Ограничения

- Нет полного мира Незера: только окно 5×5 вокруг точки перехода, без
  потоковой загрузки; за его пределами чанки не существуют.
- Нет populate Незера: в сгенерированном окне не будет glowstone, огня,
  грибов и lava springs; только terrain + caves + lava sea + bedrock.
- Нет загрузки `DIM-1`: `world_select` копирует только `level.dat` и
  корневые `r.*.mcr`, `loader` принимает только корневые region-файлы;
  disposable-сохранение содержит только Overworld-регионы. Оракул и
  Rust генерируют Незер из seed, а не читают сохранение.
- Нет сохранения перехода: `DIM-1` не создаётся, `level.dat`/region не
  меняются, при активном Незере сохранение запрещено.
- Нет multiplayer и серверного JAR.
- Нет мобов Незера, спавна портала, распространения огня, тумана/неба
  пиксельно, динамического света (только эмиттеры), звука сверх
  принятых событий.
- Нативный `Minecraft.m()` не исполняется (GUI); переключение в viewer
  собрано из принятых `scale_travel`/`ur`-модели и явно помечено как
  viewer-адаптация.
- Процент готовности меняется только после принятой интеграции в main.
