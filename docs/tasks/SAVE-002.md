# SAVE-002 — полное сохранение загруженного мира и продолжение сессии

Статус: **DRAFT**, контракт не принят. JAR и классы закреплены ниже; точный
TSV/JSON-протокол, набор cases и порог сравнения C01 финализирует до открытия
A01. Поведение оригинального Beta 1.7.3 client JAR `af1fa04b...db4c`
является эталоном.

## Цель

Расширить принятый bounded SAVE-001 до полного сохранения **загруженного**
мира: 25 чанков фиксированной сцены 5×5 вокруг spawn из четырёх region-файлов,
полного player-состояния и полного `level.dat`, затем перезагрузка и
продолжение той же сессии после перезапуска. Оригинальный native client
открывает Rust-сохранение, а Rust viewer открывает native-сохранение; обе
стороны делают вторую правку, сохраняют и перечитывают результат.

Пользовательский рубеж: играть, править блоки, нажать F6, выйти, запустить
viewer снова и продолжить с тем же player-состоянием (position, health,
inventory) и теми же блоками. Исходный мир пользователя не открывается на
запись ни одним участником. Ничего не публикуется в Prism-инстанс
пользователя: все сохранения остаются новыми каталогами под `artifacts/`.

## Область

- Ровно 25 чанков spawn-centered сцены 5×5 (fixed viewer scene), overworld.
  В закреплённом мире это 4 region-файла: `r.-1.-1.mcr` (9 чанков),
  `r.0.-1.mcr` (6), `r.-1.0.mcr` (6), `r.0.0.mcr` (4). Набор чанков и регионов
  вычисляется из spawn, а не хардкодится по именам.
- Полный chunk NBT из живого состояния: `xPos`, `zPos`, `LastUpdate`,
  `Blocks`, `Data`, `SkyLight`, `BlockLight`, `HeightMap`,
  `TerrainPopulated`, `Entities`, `TileEntities` (`to.a(lm, fd, nu)`).
- `Entities`/`TileEntities` сохраняются **opaquely** из source NBT чанка;
  runtime-сущности и runtime tile entities в этот контракт не входят.
- Полный player compound из native `gs.d` цепочки: `Pos`, `Motion`,
  `Rotation`, `FallDistance`, `Fire`, `Air`, `OnGround`, `Health`, `HurtTime`,
  `DeathTime`, `AttackTime`, `Inventory` (main 0–35 + armor 100–103),
  `Dimension`, `Sleeping`, `SleepTimer`, `SpawnX/Y/Z` (если есть).
- Полный `Data`-compound уровня из native `ei.a(List)`: `RandomSeed`,
  `SpawnX/Y/Z`, `Time`, `SizeOnDisk`, `LastPlayed`, `LevelName`, `version`,
  `rainTime`, `raining`, `thunderTime`, `thundering`, `Player`.
- Настоящий quit-path `fd.a(int)` в цикле (`while (!world.a(i++)) {}`):
  первый вызов пишет `level.dat` (`D()`), затем `kx.a(false, null)` сохраняет
  не более двух dirty чанков за вызов.
- Многослотовые записи в существующие region-файлы, создание **новых**
  region-файлов, native-ротация `level.dat -> level.dat_old -> level.dat_new`.
- Reload native/Rust, вторая правка+сохранение+reload, повторное открытие
  опубликованной копии viewer'ом и native client smoke.

## Вне области

- Runtime entities: мобы, dropped items, falling blocks, стрелы и любые
  изменения entity-списков относительно source. Разрешено только opaque
  сохранение уже лежащих в source чанке `Entities`.
- Runtime tile entities: содержимое сундуков/печей, созданные или изменённые
  tile entities. Разрешено только opaque сохранение source `TileEntities`.
- Streaming: загрузка/выгрузка чанков во время сохранения, миры больше
  загруженной сцены, eviction chunk cache.
- DIM-1/Nether и перенос между измерениями; `Player.Dimension` обязан быть 0,
  DIM-1-каталоги не читаются и не пишутся.
- Удаление чанков или region-файлов: native save его не делает.
- Map storage (`data/*.dat`), `players/*.dat`, multiplayer.
- Anvil и NBT-типы поздних версий; только Beta McRegion и NBT 0–11.
- Перезапись пользовательского сохранения и production save UI.
- Полный light engine и native-точность для произвольных light-changing
  правок: C01 классифицирует такие cases после пробы; если Rust light
  расходится с native, case не принимается молча.
- Crash consistency сверх гарантий `save_publish`.

## Read-only boundary

Источник: `<prism_instance>/minecraft/saves/New World` из `config/local.toml`.
Локальный ignored manifest `artifacts/user-world-postplay.sha256` фиксирует
`level.dat`, `level.dat_old` и четыре `r.*.*.mcr`; при отсутствии manifest
runner возвращает error, а не skip. Правила те же, что в SAVE-001:

1. Source path можно только `stat/read/hash/copy`. Никакой native save class не
   получает source path: `mx/fm(File,...)` сразу пишет `session.lock`, а
   `qj(File)` открывает `RandomAccessFile` в режиме `"rw"` и при файле
   < 4096 bytes пишет header.
2. Манифест сверяется до и после каждого case/run. Mismatch = error; не
   обновлять манифест автоматически.
3. Runner делает независимые pristine input copies (Java и Rust) только из
   `level.dat` + четырёх regions, с before/after hashes и marker
   `.save-input-copy` = `SAVE-002 copied inputs\n`.
4. Каждый case получает отдельную disposable working copy под
   `artifacts/parity/save-full/run-*/`; pristine copy после run хешируется снова.
5. Все outputs остаются в `artifacts/`; source world и manifest не коммитятся
   и не перезаписываются.

## Native reference

JAR SHA-256:
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

Общие с SAVE-001 классы (`mx`, `fm`, `ld`, `to`, `qj`, `rj`, `hz`, `as`,
`ij`, `nu`, `ei`, `sn`, `ls`, `gs`, `lm`, `fd`, `xa`, `uu`) сохраняют хеши из
`docs/tasks/SAVE-001.md` / `tests/fixtures/save/audit.json`. Новые и
дополнительно вызываемые классы:

| class | роль | SHA-256 |
| --- | --- | --- |
| `kx` | chunk provider/save loop | `14940267ce471ac818469f02ba01630af969718a44e162c41b2b23c4b0afc087` |
| `cl` | chunk provider interface | `084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343` |
| `bf` | save handler interface | `91ea8f33aeab62056fe9f2f9435ceba79138ce4421a92baf87bf9a3d93adf979` |
| `ow` | tile entity base | `b3d2c691cab2c8f78ba810a214e235b80f42c549a32453ada6b3b563c0b189cf` |
| `ix` | player inventory container | `03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009` |
| `iz` | item stack | `3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6` |
| `hc` | map storage | `d6885902c84fe2cf2602d6259a5b2862d0402439529e13ca75a7a5951bfe1385` |
| `yb` | save progress callback | `3695b9f6455ab8f9683dbacd064f6febcc34f691f20035fc3e9a5e0fe2c0f32d` |
| `sp` | NBT list | `13321d5389bea2e16c35fe29c39676bc921f4e3b29b2114f5a0d2c880856eacd` |
| `xp` | world block interface | `ea45eba1b7c4b08e8d8ad61c61d58b21b214b946d68e3a8c3cb6bcd08ef333d9` |

C01 пиннит полный набор фактически вызванных классов и каждый
`CodeSource` в audit; неверный JAR/класс = отказ.

### Exact javap signatures

Общие сигнатуры SAVE-001 остаются в силе. Новые/ключевые для полного save:

```text
# world save entry points (fd)
public void a(boolean, yb);                    descriptor: (ZLyb;)V   # save level + chunks
private void D();                             descriptor: ()V        # level.dat + map storage
public boolean a(int);                        descriptor: (I)Z       # quit loop: i==0 writes level, then <=2 chunks
public void r();                              descriptor: ()V        # save handler session-lock check
public long t();                              descriptor: ()J        # level Time
public ei x();                                descriptor: ()Lei;

# chunk provider / save loop (cl, kx)
public abstract boolean a(boolean, yb);        descriptor: (ZLyb;)Z
public abstract boolean a();                  descriptor: ()Z
public abstract boolean b();                  descriptor: ()Z
public boolean a(boolean, yb);                 descriptor: (ZLyb;)Z
private void a(lm);                           descriptor: (Llm;)V    # bf.b(fd,lm)
private void b(lm);                           descriptor: (Llm;)V    # lm.r=fd.t(); bf.a(fd,lm)
private lm f(int, int);                       descriptor: (II)Llm;

# save handler (bf, ld)
public abstract lm a(fd, int, int);            descriptor: (Lfd;II)Llm;
public abstract void a(fd, lm);                descriptor: (Lfd;Llm;)V
public abstract void b(fd, lm);                descriptor: (Lfd;Llm;)V
public abstract void a();                     descriptor: ()V
public abstract void b();                     descriptor: ()V
public ld(java.io.File);                      descriptor: (Ljava/io/File;)V
public lm a(fd, int, int);                     descriptor: (Lfd;II)Llm;
public void a(fd, lm);                         descriptor: (Lfd;Llm;)V
public void b(fd, lm);                         descriptor: (Lfd;Llm;)V   # no-op
public void a();                              descriptor: ()V
public void b();                              descriptor: ()V

# chunk serialization (to, lm)
public static void a(lm, fd, nu);              descriptor: (Llm;Lfd;Lnu;)V
public static lm a(fd, nu);                    descriptor: (Lfd;Lnu;)Llm;
public boolean a(boolean);                    descriptor: (Z)Z
public boolean a(int, int, int, int, int);     descriptor: (IIIII)Z
public int a(int, int, int);                   descriptor: (III)I
public int b(int, int, int);                   descriptor: (III)I
# lm fields used by the save: b:[B e/f/g:wi h:[B l:Map m:List[] n:Z o:Z p:Z q:Z r:J

# region (qj, rj, hz)
public qj(java.io.File);                      descriptor: (Ljava/io/File;)V
public synchronized int a();                  descriptor: ()I
public synchronized java.io.DataInputStream a(int, int); descriptor: (II)Ljava/io/DataInputStream;
public java.io.DataOutputStream b(int, int);   descriptor: (II)Ljava/io/DataOutputStream;
protected synchronized void a(int, int, byte[], int); descriptor: (II[BI)V
public void b();                              descriptor: ()V
public static synchronized qj a(java.io.File, int, int); descriptor: (Ljava/io/File;II)Lqj;
public static synchronized void a();          descriptor: ()V
public static int b(java.io.File, int, int);   descriptor: (Ljava/io/File;II)I
public static java.io.DataInputStream c(java.io.File, int, int); descriptor: (Ljava/io/File;II)Ljava/io/DataInputStream;
public static java.io.DataOutputStream d(java.io.File, int, int); descriptor: (Ljava/io/File;II)Ljava/io/DataOutputStream;
public hz(qj, int, int);                       descriptor: (Lqj;II)V
public void close();                          descriptor: ()V

# level/player NBT
public mx(java.io.File, java.lang.String, boolean); descriptor: (Ljava/io/File;Ljava/lang/String;Z)V
public bf a(xa);                              descriptor: (Lxa;)Lbf;
public void a(ei, java.util.List);             descriptor: (Lei;Ljava/util/List;)V
# fm
public void b();                              descriptor: ()V
public ei c();                                descriptor: ()Lei;
public void a(ei);                            descriptor: (Lei;)V
# ei
public nu a(java.util.List);                   descriptor: (Ljava/util/List;)Lnu;
public nu a();                                descriptor: ()Lnu;
public nu h();                                descriptor: ()Lnu;
# gs / ls / sn
public void a(nu);                            descriptor: (Lnu;)V   # gs: read player
public void b(nu);                            descriptor: (Lnu;)V   # gs: write player
public void a(nu);                            descriptor: (Lnu;)V   # ls: read living
public void b(nu);                            descriptor: (Lnu;)V   # ls: write living
public boolean c(nu);                         descriptor: (Lnu;)Z   # sn: serialize entity
public void d(nu);                            descriptor: (Lnu;)V   # sn: write common entity
public void e(nu);                            descriptor: (Lnu;)V   # sn: read common entity
# ow / ix / iz
public static ow c(nu);                       descriptor: (Lnu;)Low;
public void b(nu);                            descriptor: (Lnu;)V   # ow: write tile entity
public sp a(sp);                              descriptor: (Lsp;)Lsp; # ix: write inventory list
public nu a(nu);                              descriptor: (Lnu;)Lnu; # iz: write item stack
```

### Native full-save sequence (C01 подтверждает байткодом)

```text
fd.a(int i):
  if (!v.b()) return true;                 // kx.b() == true
  if (i == 0) D();
  return v.a(false, null);                 // kx.a

D():
  r();                                    // w.b(): session.lock check
  w.a(x, d);                              // mx.a(ei, List) -> level.dat
  z.a();                                  // hc.a(): dirty map data only

mx.a(ei, List):
  ei.d(19132);                            // version
  fm.a(ei, List);

fm.a(ei, List):
  nu data = ei.a(List);
  as.a({Data: data}, new FileOutputStream(level.dat_new));
  delete level.dat_old; level.dat -> level.dat_old;
  delete level.dat; level.dat_new -> level.dat;

ei.a(List):
  if (list.size() > 0) { gs p = list.get(0); nu n = new nu; p.d(n); }
  private a(data, player):
    RandomSeed, SpawnX, SpawnY, SpawnZ, Time, SizeOnDisk,
    LastPlayed = currentTimeMillis(), LevelName, version,
    rainTime, raining, thunderTime, thundering, Player (if player != null)

kx.a(boolean all, yb progress):
  if (progress != null) count chunks where f[slot].a(all) for the progress percentage;
  for (slot = 0; slot < f.length; slot++):
    if (f[slot] == null) continue;
    if (all && !f[slot].p) bf.b(fd, f[slot]);      // ld.b is a no-op
    if (!f[slot].a(all)) continue;
    f[slot].r = fd.t();
    bf.a(fd, f[slot]);                            // ld.a
    f[slot].o = false;
    saved++;
    if (!all && saved == 2) return false;
    progress every 10;
  if (all) bf.b();
  return true;

lm.a(boolean all):
  if (p) return false;
  if (all) { if (q && fd.t() != r) return true; }
  else     { if (q && fd.t() >= r + 600) return true; }
  return o;

ld.a(fd, lm):
  fd.r();
  out = rj.d(worldDir, lm.j, lm.k);               // may create region file
  root = {}; level = {}; root.a("Level", level);
  to.a(lm, fd, level);
  as.a(root, out);
  out.close();                                   // hz.close -> qj.a(x,z,buf,len)
  ei = fd.x();
  ei.b(ei.g() + rj.b(worldDir, lm.j, lm.k));      // qj.a() delta

to.a(lm, fd, nu):
  fd.r();
  xPos, zPos, LastUpdate = fd.t(),
  Blocks=lm.b, Data=lm.e.a, SkyLight=lm.f.a, BlockLight=lm.g.a, HeightMap=lm.h,
  TerrainPopulated = lm.n;
  lm.q = false;
  Entities: for each lm.m list, for each entity: lm.q = true; if (sn.c(nu)) add;
  TileEntities: for each lm.l value: ow.b(nu);
```

Ключевые native-факты, которые C01 обязан закрепить:

- `lm.n` — это `TerrainPopulated`; `lm.p` не записывается ни одним классом
  client JAR и в этом JAR всегда `false`.
- `lm.o` ставится block/light edits и сбрасывается после сохранения;
  `lm.q` ставится добавлением entity и заново выставляется `to.a`, если в чанке
  есть entities; `lm.r` = world Time на момент загрузки/сохранения.
- `SizeOnDisk` пишется в `level.dat` **до** сохранения чанков: первый полный
  save пишет исходное значение, а накопленный `qj.a()` delta остаётся только
  в памяти до следующего save. Это отличается от bounded SAVE-001, где
  oracle сохранял chunk раньше level; SAVE-002 фиксирует реальный quit-path.
- Player compound собирается в native insertion order `gs.d`:
  `Pos, Motion, Rotation, FallDistance, Fire, Air, OnGround, Health, HurtTime,
  DeathTime, AttackTime, Inventory, Dimension, Sleeping, SleepTimer,
  SpawnX/Y/Z`. `Inventory` идёт main slots 0–35, затем armor slots 100–103;
  каждый stack пишет `Slot, id, Count, Damage` (narrowing casts i32->i16/i8
  воспроизводятся бит-в-бит). `Pos` в corpus задаётся в exact saved NBT units
  (eye point); viewer переводит feet->eye как `y + (double) 1.62f`.
- `qj(File)` создаёт отсутствующий region-файл, пишет header 8192 bytes и
  учитывает их в `qj.a()` delta; затем аллокация sector count
  `(compressed_len + 5) / 4096 + 1`, rewrite/reuse/grow, timestamp
  `currentTimeMillis()/1000`. При sector count >= 256 запись молча
  пропускается.
- `rj.a(File,x,z)` создаёт `region/` при необходимости, кеширует до 256
  открытых `qj`, `rj.a()` закрывает кеш. `qj.b()` закрывает файл.
- Native save не удаляет чанки и region-файлы. Удаление — вне области.

## Bounded contract

C01 финализирует точный протокол до A01. Предлагаемая форма:

`tests/fixtures/save-full/full.tsv` — contiguous case blocks, строки:

```text
# edit:  case_id  edit   chunk_x chunk_z x y z old_id new_id [old_meta new_meta]
# player: case_id player pos_x pos_y pos_z yaw pitch motion_x motion_y motion_z
#                  fall fire air on_ground health hurt death attack dimension
#                  sleeping sleep_timer spawn_x|spawn_y|spawn_z|-
#                  inventory(slot:id:count:damage;...)
# clock:  case_id  time   <level Time>
# weather: case_id weather rain_time raining thunder_time thundering
# setup:  case_id  drop-region   region_x region_z
# setup:  case_id  inject-tile-entity chunk_x chunk_z <fixture_id>
```

Обязательные case-классы:

1. `all25` — по одной brightness-preserving правке (например stone -> dirt)
   в каждом из 25 чанков; все 4 региона, все 25 слотов.
2. `cross-region` — по одной правке в чанках из каждого региона (4 чанка),
   включая пару соседних чанков на границе регионов.
3. `entity` — правка в чанке `(0,-3)` с реальной Sheep entity; проверяется
   opaque preservation и canonical multiset после native round-trip.
4. `player` — без chunk edits; полный player row со всеми 18 native fields,
   main+armor inventory, варианты с `SpawnX/Y/Z` и без; `Score` в source
   обязан исчезнуть у обеих сторон.
5. `both` — несколько правок + полный player + изменённые `Time`/weather.
6. `no-edit` — ни правок, ни player; level.dat переписан (`LastPlayed`),
   region-файлы byte-identical.
7. `metadata` — metadata-only правка (log orientation или wool color) без
   изменения opacity/emission.
8. `new-region` (synthetic) — загрузить все 25 чанков, закрыть `rj` cache,
   удалить `r.0.0.mcr` на disposable копии, править чанк из него и сохранить:
   файл создан заново, header 8192 + sectors, delta учитывает header. Для
   этого case publish source — та же урезанная disposable копия, а не
   закреплённый snapshot; потеря остальных чанков региона документируется и
   не считается продолжением мира.
9. `tile-entity` (synthetic) — в disposable копию одного чанка внедрён
   закреплённый Chest `TileEntities` compound и соответствующий блок; обе
   стороны сохраняют его canonical. Publish source и здесь — мутированная
   disposable копия; мутация закреплена hash'ем в fixture.
10. `second-save` — два save в одной сессии без перечитывания `ei` между
    ними: `SizeOnDisk` во втором `level.dat` равен source + delta первого
    save (native accumulation). Отдельно reload-проверка использует свежий
    `ei` из `mx.c()` и не смешивается с этим счётчиком.

Каждый case исполняется на отдельной disposable copy. Native oracle:

- `W extends fd`, real `mx(worldDir,"",false)`, `ei = mx.c()`,
  real `kx` с `e = new ld(worldDir)`, `g = W`, `f = new lm[1024]`,
  `z = new hc(mx)`, `t = xa.a(0)` после `xa.a(0).e()`, `d = new ArrayList()`,
  один `P extends gs` в `d`;
- 25 чанков загружаются `ld.a(W,cx,cz)` и кладутся в `f[(cx&31)+32*(cz&31)]`,
  `lm.r = W.t()`;
- правки применяются по порядку `lm.a(x,y,z,id,meta)`;
- player поля выставляются на `P`, inventory через `ix`, затем `W.a(i)` loop;
- reload: `mx.c()`, `ld.a` всех затронутых чанков, `gs.e` player, проверка;
- вторая правка+save+reload.

Каноническая строка (детали в audit JSON; C01 финализирует точные поля):

```text
case_id  level_known_sha256  player_nbt_sha256  chunks_sha256  regions_sha256
         last_played_status  size_on_disk_status  level_dat_old_status
         new_region_status   reload_native  reload_rust
```

- `level_known_sha256`: canonical typed `Data` без `Player`/`LastPlayed`/`SizeOnDisk`.
- `player_nbt_sha256`: exact decompressed `Data.Player` NBT bytes (native
  HashMap order); fallback canonical только если C01 докажет, что порядок
  нативного writer'а не воспроизводим, но тогда это отдельное поле.
- `chunks_sha256`: SHA-256 отсортированного `cx,cz:level_canon` для всех 25
  чанков. `level_canon` = exact Level tag bytes, а для чанков с entities —
  Level с нормализованными пустыми `Entities`/`TileEntities` плюс отдельные
  canonical multisets.
- `regions_sha256`: SHA-256 отсортированного `rx,rz:slot:payload_sha256;...`
  для всех занятых слотов всех четырёх регионов; offsets, sector counts и
  timestamps исключены.
- `size_on_disk_status`: `first_save_unchanged`, `second_save_accumulated`
  или `violated`, вычисляется по delta **каждой стороны отдельно**.
- `new_region_status`: `created`, `absent` или `violated`.
- `reload_native`/`reload_rust`: `ok` только после фактической загрузки
  player и всех затронутых чанков и второй правки+save+reload.

Сжатые zlib/gzip bytes, region offsets/sector counts, timestamps и числовые
`LastPlayed`/`SizeOnDisk` между сторонами не сравниваются; allocation policy
проверяется отдельно по каждой стороне. Два независимых native запуска
сравниваются canonical. `session.lock`, пустые каталоги `data/`/`players/`,
права и mtime файлов не сравниваются; native client создаёт lock при
открытии мира.

## Rust gap (для A01/A02)

Уже есть: `beta_core::save::{native_level_tag,native_chunk_nbt,
with_native_chunk_fields,with_level_metadata,with_supported_player_fields,
tag_canon,level_known_sha256,player_supported_sha256,region_projection}`;
`chunk_edit::{with_chunk_data,with_height_map}`;
`height_map::height_after_block_edit`; `region_edit::replace_native`
(rewrite/reuse/grow, timestamp, sector formula); `beta_core::world` loader;
`beta-viewer::save_compositor` (single chunk), `save_transaction::prepare_native`
(multi-region batching + player), `save_snapshot`, `save_publish` (staged
fsync + NOREPLACE rename), `player_inventory_save` (bounded player + armor
helpers), viewer F6 (`save_disposable_copy`) и examples/checks.

Отсутствует:

- Полный native player writer: значения всех 18 полей из live state
  (`Motion`, `Rotation`, `FallDistance`, `OnGround`, `HurtTime`, `DeathTime`,
  `AttackTime`, `Dimension`, `Sleeping`, `SleepTimer`, `Spawn`), armor из
  runtime, свежая сборка compound в native insertion order вместо
  preserve+prune.
- Полный native level Data writer из typed metadata (`ei.a(List)` set), а не
  preserve+update трёх полей; live `Time`, weather, player.
- HeightMap для dirty чанков: exact `lm.c()` scan и/или replay журнала правок
  от source map; сейчас есть только incremental rule для одной правки.
- Dirty predicate `lm.a(Z)` (`o`, `q`, `r`, `p`) и quit-loop `fd.a(int)` с
  двухчанковой порцией; сейчас `prepare_native` сохраняет всё переданное.
- Полный chunk writer из live `ChunkData` + source entities/tile entities
  без требования пустых списков; `ChunkData` не хранит entities/tile entities,
  их нужно брать из source `LoadedChunk`.
- Регион-транзакция на несколько слотов в native local-slot порядке с
  накоплением delta и созданием нового региона (header 8192).
- `save_publish`: candidate regions должны быть superset baseline; создание
  отсутствующего region-файла; ротация `level.dat_old`; сейчас baseline keys
  обязаны совпадать, файлы должны существовать.
- Continue/reopen: меню не показывает `artifacts/viewer/world-save-*`;
  после F6 нельзя продолжить игру без перезапуска или нового пути загрузки.
- Viewer F6 сохраняет только отредактированные чанки и 5 player-полей;
  metadata/light-changing edits отклоняются; runtime entities/tile entities
  не сохраняются.
- Кросс-проверка native->Rust->native для полного мира.

`save_compositor.rs`, `save_transaction.rs`, `save_publish.rs`,
`save_snapshot.rs` и `player_inventory_save.rs` находятся в
`crates/beta-viewer/src/`, не в `beta-core`.

## Work packages

| id | owner | files | result |
| --- | --- | --- | --- |
| `SAVE-002-C01` | codex | `tools/oracle/src/SaveFullOracle.java` (new), `tools/oracle/src/SaveFullVerify.java` (new), `tools/oracle/save_full_corpus.py` (new), `tools/parity/save_full_run.py` (new), `tools/parity/run.py`, `tools/parity/verify_report.py`, `tools/oracle/native_world_frame_capture.py` (region-set extension), `tests/fixtures/save-full/`, `tests/python/test_save_full_runner.py` | pinned native full-save corpus, canonical protocol, strict runner, two independent native runs, cross-load probes |
| `SAVE-002-A01` | agy | `crates/beta-core/src/save.rs`, `height_map.rs`, `region_edit.rs`, `lib.rs`, new `crates/beta-core/examples/save_full_core_probe.rs` | full native player/level writers, height rebuild/replay, multi-slot + new-region transaction, full projections, unit tests |
| `SAVE-002-A02` | agy | `crates/beta-viewer/src/player_inventory_save.rs` (or new `player_full_save.rs`), `save_transaction.rs`, `save_compositor.rs`, `save_publish.rs`, `save_snapshot.rs`, `main.rs`, `lib.rs`, new `examples/save_full_probe.rs`, new `tests/save_full_*.rs` | full 25-chunk session save from live state, full player/level, publish with new regions, F6+reopen/continue, tests |
| `SAVE-002-C02` | codex | acceptance; `docs/progress.md`, `docs/completion-estimate.md`, `docs/handoffs/codex.md`, `docs/tasks/status/codex.json` | verify agy SHA(s), clean merged revision, source manifest before/after, report/protocol, mutations, cross-load, viewer/native smoke, accept or concrete repro |

Dependencies: `C01 -> A01 -> A02 -> C02`. A01 и A02 не редактируют одни файлы
(A01 — `beta-core/src/lib.rs`, A02 — `beta-viewer/src/lib.rs`). A02 начинает
только после merged A01 API. C01/C02 не меняют Rust source ради pass. Каждая
карточка меняет только свой status/handoff.

## Acceptance commands

```bash
python3 tools/check.py
cargo test --all-targets --locked --offline
cargo test -p beta-viewer --test save_full_restart --test save_full_publish --locked --offline
python3 tools/oracle/save_full_corpus.py                    # static pins
python3 tools/parity/run.py save --strict                   # SAVE-001 regression
python3 tools/parity/run.py save-full --strict
python3 tools/parity/verify_report.py artifacts/parity/save-full/run-*/report.json --protocol
python3 -m unittest tests.python.test_save_full_runner -v
# F6 + relaunch smoke (Xvfb), и native open smoke на disposable copy:
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 854x480x24' \
  python3 tools/viewer_smoke.py --binary target/debug/beta-viewer --enter-world ...
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py --world <published-copy> --output <artifacts>
```

C02 проверяет конкретный agy SHA, clean merged revision, source manifest
before/after, pristine input copies, report/protocol, mutation tests (подмена
одного scalar, array byte, player slot, entity multiset, timestamp class,
region neighbor, missing JAR/class/probe, timeout), обе cross-load стороны,
и что ни один native write не касался source. Отсутствие JAR/manifest/probe
= error, не pass.

## Limitations

- Не полное сохранение мира: только 25 загруженных чанков сцены 5×5 и один
  player. Нет streaming, произвольного мира и multiplayer.
- Entities/tile entities только opaque preservation из source. Runtime мобы,
  dropped items, falling blocks, содержимое сундуков/печей не сохраняются;
  чанк с изменённым runtime entity списком не может считаться продолженным.
- Только overworld/DIM-0. `Player.Dimension` обязан быть 0; DIM-1, Nether и
  переносы не читаются и не пишутся.
- Нет удаления чанков/регионов.
- Player writer покрывает native `gs.d` набор; `Score` и прочие поля вне
  набора native отбрасывает. Viewer при продолжении восстанавливает только
  поддерживаемые loader'ом поля: position, rotation, health, air, fire,
  inventory, armor; `Motion`/`FallDistance`/`OnGround`/`Sleeping` пишутся в
  NBT, но не восстанавливаются в controller.
- Light-changing edits и HeightMap-крайние случаи (например сохранённый
  height 128 или блок на y=127) принимаются только если C01 подтвердил
  native-точность. Иначе case отклоняется, а не проходит молча.
- Region/zlib/gzip compressed bytes, offsets, sector counts и timestamps не
  совпадают; проверяются decompressed payloads, logical slots и allocation
  policy отдельно по сторонам.
- `SizeOnDisk` в `level.dat` отстаёт от последнего chunk save на один save
  по нативному порядку `D()` -> chunks; это зафиксированный native fact.
- `save_publish` Linux-only; crash consistency ограничена его staged
  fsync/NOREPLACE гарантиями.
- Native client open проверяется smoke-кадром и headless cross-load, не
  полным GUI playthrough/pixel parity. Rust continue проверяется viewer loader
  и smoke, не полным интерактивным матчем.
- Только Beta 1.7.3 NBT/McRegion (типы 0–10; IntArray только как принято
  NBT-001); никаких Anvil/long array/later-version features.
