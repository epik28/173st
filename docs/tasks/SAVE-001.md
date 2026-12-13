# SAVE-001 — сохранение одноразовой копии мира и продолжение сессии

Статус: **DRAFT**, контракт не принят. JAR и классы закреплены ниже; точный
TSV-протокол, набор cases и порог сравнения finalize в C01 до открытия A01.
Поведение оригинального Beta 1.7.3 client JAR `af1fa04b...db4c` является
эталоном.

## Цель

Первый gameplay milestone сохранения: на одноразовой hash-pinned копии
настоящего Beta 1.7.3 мира применить ограниченный набор правок блоков и
состояние игрока (`Pos`, `Health`, `Air`, `Fire`, `Inventory`), сохранить копию
оригинальным native save handler, перезагрузить её и доказать, что pinned
original client classes и Rust viewer продолжают одну и ту же сессию.
Исходный мир пользователя не открывается на запись ни одним участником.

## Область

- Один target chunk в одном существующем region-файле; `xPos/zPos`, `Blocks`,
  `Data`, `BlockLight`, `SkyLight`, `HeightMap`, `LastUpdate`, `TerrainPopulated`
  проходят полный native round-trip.
- Один player compound: позиция (exact saved `Pos`), `Health`, `Air`, `Fire` и
  main inventory slots 0–35; armor entries входят в native `Inventory`, Rust
  сохраняет их opaque, а незнакомые player fields — только если native writer
  их сохраняет (native `gs.d` теряет, например, `Score`).
- `level.dat` пишется native `mx/fm -> ei.a(List) -> gs.d(nu)` и читается
  обратно native `fm.c()`; region пишется native `ld.a(fd,lm) -> rj.d ->
  qj.b -> hz -> qj.a(...)` и читается обратно native `qj.a(int,int)`.
- Обе стороны (native oracle и Rust probe) обязаны прочитать записанную копию
  заново и продолжить сессию: player и target chunk загружаются штатными
  read-path, вторая ограниченная правка применяется и сохраняется повторно.
- Сравнение: exact uncompressed NBT bytes для target chunk; canonical NBT для
  `level.dat`/player; logical per-slot records для region. Compressed zlib/gzip
  bytes не сравниваются (Java Deflater != miniz_oxide).

## Вне области

Полное сохранение мира, все чанки, streaming, entities/item entities, tile
entities, новые region files, удаление чанков, DIM-1, произвольные правки с
изменением opacity/emission (без light reconciliation), полный light engine,
armor/Score/XP/Dimension/Sleeping/Spawn изменения, Anvil и NBT типы поздних
версий, GUI title menu/save-select parity, production overwrite пользовательского
сохранения, crash-consistency beyond `save_publish`.

## Read-only boundary

Источник: `<prism_instance>/minecraft/saves/New World` из `config/local.toml`.
Локальный ignored manifest `artifacts/user-world-postplay.sha256` фиксирует
`level.dat`, `level.dat_old` и четыре `r.*.*.mcr`; на 2026-12-13 все шесть
хешей совпадают. Правила:

1. Source path можно только `stat/read/hash/copy`. Никакой native save class не
   получает source path: `fm/mx(File,...)` конструктор сразу пишет
   `session.lock`, а `qj(File)` открывает `RandomAccessFile` в режиме `"rw"` и
   при файле <4096 bytes пишет header.
2. Манифест сверяется до и после запуска. Mismatch = error; не обновлять
   манифест автоматически, это отдельное явное действие координатора/пользователя.
3. Runner делает две независимые pristine input copies (Java и Rust) только из
   `level.dat` + четырёх regions, с before/after hashes и marker
   `.save-input-copy` = `SAVE-001 copied inputs\n`.
4. Каждый case получает отдельную disposable working copy под
   `artifacts/parity/save/run-*/`; pristine input copy после run хешируется снова.
5. Все outputs остаются в `artifacts/`; `artifacts/user-world-postplay.sha256`
   и source world не коммитятся и не перезаписываются.

## Native reference

JAR SHA-256:
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

Ключевые классы (C01 фиксирует полный набор используемых хешей в audit):

| class | роль | SHA-256 |
| --- | --- | --- |
| `mx` | server save handler; extends `fm` | `a0b3d564fd55705c52fc2fca350afcad516b224d03ca21ea9485908764f85417` |
| `fm` | `level.dat` read/write, session.lock | `82f848599887eaf5cd033d6886db167a3abdf1680151ac9e61fd4ca71a22b529` |
| `ld` | McRegion chunk loader/writer | `014da1a3310123f9b5a0f5320866b7ebbfd2d67d4ffbcc64e91ac40eaa41e1f4` |
| `to` | chunk NBT serializer `a(lm,fd,nu)` | `004eb0e6395fc9c764a7b5e91929ec007112c4d175b1f9384333d94ed2f30d72` |
| `qj` | region file reader/writer | `6c75a123b63d555caa98e1a2619aa2483e405566de9e356585b1dc682a7da4a6` |
| `hz` | chunk buffer -> `qj.a(...)` | `f70573e57ade462c6550d5e6d8a16382e5aee8d96d48b13733c0fe356e9420cd` |
| `rj` | region cache `c/d` stream methods | `67a53d7ce669738d8d56a77e986cb0abe6af78acfb00f3255a7c6eef36fb267b` |
| `as` | gzip/raw NBT read/write | `c840daad77df4a1ad92367abce5b3d2035362bc2b010df1ff7b4faee3bbfb652` |
| `ij` | NBT wire reader/writer | `9db862e2ee83e95a2db7a8495594d2c0e0bbe904d96c3f09f167f2b47b72b8d0` |
| `nu` | NBT compound | `a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a` |
| `ei` | world metadata/player container | `5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef` |
| `sn` | entity NBT common fields | `b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be` |
| `ls` | living entity NBT | `b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078` |
| `gs` | player NBT | `52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202` |
| `lm` | chunk | `ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2` |
| `fd` | world | `b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100` |

`tq` (`339175cb...72c8`) implements `nl` save-format listing and `hi` extends it;
`hi` is read-only listing and is not a write authority. C01 pins every class it
actually invokes.

### Exact javap signatures

```text
# save handler / level.dat
public class mx extends fm
  public mx(java.io.File, java.lang.String, boolean);      descriptor: (Ljava/io/File;Ljava/lang/String;Z)V
  public bf a(xa);                                          descriptor: (Lxa;)Lbf;
  public void a(ei, java.util.List);                         descriptor: (Lei;Ljava/util/List;)V
public class fm implements wt
  public fm(java.io.File, java.lang.String, boolean);      descriptor: (Ljava/io/File;Ljava/lang/String;Z)V
  public void b();                                          descriptor: ()V   # session.lock check
  public bf a(xa);                                          descriptor: (Lxa;)Lbf;
  public ei c();                                            descriptor: ()Lei;
  public void a(ei);                                        descriptor: (Lei;)V
  public void a(ei, java.util.List);                         descriptor: (Lei;Ljava/util/List;)V
  public java.io.File a(java.lang.String);                  descriptor: (Ljava/lang/String;)Ljava/io/File;

# metadata + player serialization
public class ei
  public ei(nu);                                            descriptor: (Lnu;)V
  public nu a();                                            descriptor: ()Lnu;   # LastPlayed = now
  public nu a(java.util.List);                              descriptor: (Ljava/util/List;)Lnu;
  public nu h();                                            descriptor: ()Lnu;   # source Player
public class gs extends ls
  public void a(nu);                                        descriptor: (Lnu;)V   # read player
  public void b(nu);                                        descriptor: (Lnu;)V   # write player
public class ls extends sn
  public void a(nu);                                        descriptor: (Lnu;)V
  public void b(nu);                                        descriptor: (Lnu;)V
public class sn
  public boolean c(nu);                                     descriptor: (Lnu;)Z
  public void d(nu);                                        descriptor: (Lnu;)V   # common fields then b(nu)
  public void e(nu);                                        descriptor: (Lnu;)V

# chunk / region
public class ld implements bf
  public ld(java.io.File);                                  descriptor: (Ljava/io/File;)V
  public lm a(fd, int, int);                                 descriptor: (Lfd;II)Llm;
  public void a(fd, lm);                                    descriptor: (Lfd;Llm;)V
  public void b(fd, lm);                                    descriptor: (Lfd;Llm;)V
public class to implements bf
  public static void a(lm, fd, nu);                         descriptor: (Llm;Lfd;Lnu;)V
public class qj
  public qj(java.io.File);                                  descriptor: (Ljava/io/File;)V
  public synchronized java.io.DataInputStream a(int, int);  descriptor: (II)Ljava/io/DataInputStream;
  public java.io.DataOutputStream b(int, int);              descriptor: (II)Ljava/io/DataOutputStream;
  protected synchronized void a(int, int, byte[], int);     descriptor: (II[BI)V
  public void b();                                          descriptor: ()V
public class hz extends java.io.ByteArrayOutputStream
  public hz(qj, int, int);                                   descriptor: (Lqj;II)V
  public void close();                                      descriptor: ()V
public class rj
  public static synchronized qj a(java.io.File, int, int);  descriptor: (Ljava/io/File;II)Lqj;
  public static synchronized void a();                      descriptor: ()V
  public static int b(java.io.File, int, int);              descriptor: (Ljava/io/File;II)I
  public static java.io.DataInputStream c(java.io.File, int, int);  descriptor: (Ljava/io/File;II)Ljava/io/DataInputStream;
  public static java.io.DataOutputStream d(java.io.File, int, int); descriptor: (Ljava/io/File;II)Ljava/io/DataOutputStream;

# NBT wire
public class as
  public static nu a(java.io.InputStream);                  descriptor: (Ljava/io/InputStream;)Lnu;
  public static void a(nu, java.io.OutputStream);            descriptor: (Lnu;Ljava/io/OutputStream;)V
  public static nu a(java.io.DataInput);                     descriptor: (Ljava/io/DataInput;)Lnu;
  public static void a(nu, java.io.DataOutput);              descriptor: (Lnu;Ljava/io/DataOutput;)V
public abstract class ij
  public static ij b(java.io.DataInput);                     descriptor: (Ljava/io/DataInput;)Lij;
  public static void a(ij, java.io.DataOutput);              descriptor: (Lij;Ljava/io/DataOutput;)V
public class nu extends ij
  public void a(java.lang.String, ij);                       descriptor: (Ljava/lang/String;Lij;)V
  public void a(java.lang.String, byte);                     descriptor: (Ljava/lang/String;B)V
  public void a(java.lang.String, short);                    descriptor: (Ljava/lang/String;S)V
  public void a(java.lang.String, int);                      descriptor: (Ljava/lang/String;I)V
  public void a(java.lang.String, long);                     descriptor: (Ljava/lang/String;J)V
  public void a(java.lang.String, float);                    descriptor: (Ljava/lang/String;F)V
  public void a(java.lang.String, double);                   descriptor: (Ljava/lang/String;D)V
  public void a(java.lang.String, java.lang.String);         descriptor: (Ljava/lang/String;Ljava/lang/String;)V
  public void a(java.lang.String, byte[]);                   descriptor: (Ljava/lang/String;[B)V
  public void a(java.lang.String, nu);                       descriptor: (Ljava/lang/String;Lnu;)V
  public void a(java.lang.String, boolean);                  descriptor: (Ljava/lang/String;Z)V
  public byte c(java.lang.String);                          descriptor: (Ljava/lang/String;)B
  public short d(java.lang.String);                         descriptor: (Ljava/lang/String;)S
  public int e(java.lang.String);                           descriptor: (Ljava/lang/String;)I
  public long f(java.lang.String);                          descriptor: (Ljava/lang/String;)J
  public byte[] j(java.lang.String);                        descriptor: (Ljava/lang/String;)[B
  public nu k(java.lang.String);                            descriptor: (Ljava/lang/String;)Lnu
  public sp l(java.lang.String);                            descriptor: (Ljava/lang/String;)Lsp

# world save entry points
public class fd
  public void r();                                          descriptor: ()V        # saveHandler.b() session lock
  public long t();                                          descriptor: ()J
  public ei x();                                            descriptor: ()Lei;
  public void a(gs);                                        descriptor: (Lgs;)V     # load player NBT
  public void a(boolean, yb);                               descriptor: (ZLyb;)V   # save level + chunks
  public boolean a(int);                                    descriptor: (I)Z
```

C01 подтверждает байткодом: `mx.a(ei,List)` вызывает `ei.d(19132)` (version) и
`fm.a(ei,List)`; `fm.a(ei,List)` = `{"Data": ei.a(List)}` + `as.a(nu,OutputStream)`
в `level.dat_new`, затем rotation `level.dat -> level.dat_old -> level.dat_new`;
`ei.a(List)` = `gs.d(nu)` для первого player + metadata; `ld.a(fd,lm)` =
`fd.r()`, `rj.d`, `{"Level": ...}`, `to.a(lm,fd,nu)`, `as.a(nu,DataOutput)`,
close, `ei.b(ei.g() + rj.b(...))`; `qj.a(...)` пишет length+1, compression 2,
timestamp `currentTimeMillis()/1000` и allocation rewrite/reuse/grow.

## Bounded C01 contract

Один corpus `tests/fixtures/save/live.tsv`, один target chunk, три case:

```text
# edit:   case_id        kind    chunk_x chunk_z x  y   z  old_id new_id
save-block-01            edit    0       0       3  10  4  1      3
# player: case_id        kind    pos_x pos_y              pos_z health air fire inventory(slot:id:count:damage;...)
save-player-01           player  -9.0  66.62000000476837  -5.0  17     321 -80  0:1:5:0;35:17:2:3
# both: обе строки под одним case_id
save-both-01             edit    0       0       3  10  4  1      3
save-both-01             player  -9.0  66.62000000476837  -5.0  17     321 -80  0:1:5:0;35:17:2:3
```

`66.62000000476837` = `65.0 + (double) 1.62f`; это exact saved `Pos` (eye
point) для feet-колонки y=65.0 в air-столбце spawn chunk. C01 проверяет column
на air/standable и raw bits; если source изменился, координаты уточняются
общим изменением контракта до A01.

Точные координаты/значения проверяются C01 на source chunk и могут быть
уточнены до A01 только общим изменением этого контракта. `old_id` обязан
совпасть с source block; `1 -> 3` имеет одинаковые native opacity/emission.
Chunk обязан иметь пустые `Entities` и `TileEntities`; иначе case отклоняется.
Player берётся из source `Data.Player` через `gs.e(nu)`, затем меняются только
указанные поля; `Pos` задаётся в exact saved NBT units (eye point для реального
player). Source player unknown fields сохраняются только там, где их сохраняет
native `gs.d`; `Score` native теряет (зафиксированный native fact, не parity).

Каждый case исполняется на отдельной disposable copy и даёт canonical row:

```text
case_id  level_known_sha256  player_supported_sha256  chunk_nbt_sha256
         region_target_nbt_sha256  region_other_slots_sha256
         last_played_status  size_on_disk_status  reload_native  reload_rust
```

- `level_known_sha256`: canonical typed Data fields кроме `LastPlayed`/`SizeOnDisk`.
- `player_supported_sha256`: `Pos` raw f64 bits, `Health/Air/Fire`, inventory
  entries canonical by `Slot` с `id/Count/Damage`.
- `chunk_nbt_sha256`: SHA-256 exact decompressed target `Level` NBT bytes.
- `region_target_nbt_sha256`/`region_other_slots_sha256`: decompressed records;
  offset/sector allocation, timestamp и compressed bytes не сравниваются.
- `last_played_status`: `updated` (native now) и Rust получает то же значение
  явным `--now-ms`; `size_on_disk_status`: exact native policy из C01.
- `reload_native`/`reload_rust`: `ok` только после фактической загрузки player и
  chunk и второй bounded edit+save.

C01 обязан записать в audit: source hashes, JAR/class hashes, native calls,
region slot offsets/counts before/after, target timestamp, LastPlayed,
SizeOnDisk, compressed/decompressed lengths и output hashes. Два независимых
native запуска сравниваются canonical, не по timestamp/compressed bytes.

Native oracle notes (проверено в scratch на копии): используется
`W extends fd` через `Unsafe.allocateInstance`, `fd.w=mx`, `fd.x=ei`,
`fd.t=xa.a(0)` после `xa.a(0).e()`, `fd.v=fake cl`; перед созданием `gs`
нужен `Class.forName("uu")`, иначе circular static init падает. Chunk
загружается `ld.a(w, cx, cz)`, правится `lm.a(x,y,z,id,meta)`, пишется
`ld.a(w, chunk)`. Player читается `gs.e(nu)` и пишется `mx.a(ei,List)`.

## Rust gap (для A01/A02)

Уже есть: `beta_core::chunk_edit::with_chunk_data` (четыре raw array),
`region_edit::replace_local` (append-only zlib record), `height_map::
height_after_block_edit`, `beta_core::world` read loader, `beta-viewer::
player_inventory_save` (Pos/Health/Air/Fire/36 main slots, armor opaque),
`save_compositor` (один block-ID edit, empty tile entities, safe-ID allowlist),
`save_transaction` (multi-region batching + player), `save_snapshot` full-tree
copy, `save_publish` staged fsync + NOREPLACE rename (Linux-only, не экспортирован
в `lib.rs`), native save examples/checks.
`save_compositor.rs` и `save_transaction.rs` находятся в `crates/beta-viewer/src/`,
не в `beta-core`.

Отсутствует: exact native chunk NBT writer (полный `to.a` set), native region
allocation/timestamp policy, `level.dat` metadata policy (`LastPlayed`,
`SizeOnDisk`, `version`), полный player NBT writer (Motion/Rotation/FallDistance/
OnGround/Dimension/Sleeping/SleepTimer/Spawn/HurtTime/DeathTime/AttackTime),
feet<->eye `Pos` conversion на save (load уже вычитает 1.62), entity/tile-entity
write, light reconciliation для opacity-changing edits, full height rebuild,
game-loop save action, включение `save_publish` в viewer, cross-load native<->Rust.
`save_publish` gzip и region zlib bytes не могут совпасть с Java; canonical
comparison это учитывает.

## Work packages

| id | owner | files | result |
| --- | --- | --- | --- |
| `SAVE-001-C01` | codex | `tools/oracle/src/SaveOracle.java`, `tools/oracle/src/SaveVerify.java`, `tools/oracle/save_corpus.py`, `tools/parity/save_run.py`, `tools/parity/run.py`, `tests/fixtures/save/`, `tests/python/test_save_runner.py` | native symbols/hashes, source manifest+snapshot, corpus, oracle write+reload, strict runner/report |
| `SAVE-001-A01` | agy | `crates/beta-core/src/region_edit.rs`, `chunk_edit.rs`, `height_map.rs`, `lib.rs`, new `crates/beta-core/src/save.rs`, `crates/beta-core/examples/save_core_probe.rs` | exact chunk NBT writer, region policy, gzip/canonical helpers, unit tests |
| `SAVE-001-A02` | agy | `crates/beta-viewer/src/player_inventory_save.rs`, `save_compositor.rs`, `save_transaction.rs`, `save_publish.rs`, `save_snapshot.rs`, `crates/beta-viewer/src/lib.rs`, `crates/beta-viewer/src/main.rs`, `crates/beta-viewer/examples/save_probe.rs`, `crates/beta-viewer/tests/save_*.rs` | full bounded session save+reload, viewer continuation, cross-load |
| `SAVE-001-C02` | codex | review/acceptance; `docs/progress.md`, `docs/completion-estimate.md`, `docs/handoffs/codex.md`, own status | diff/commands/report verification, accept or concrete repro |

Dependencies: `C01 -> A01 -> A02 -> C02`. A01 и A02 не редактируют одни файлы (A01 — `beta-core/src/lib.rs`, A02 — `beta-viewer/src/lib.rs`);
A02 начинает только после merged A01 API. C01/C02 не меняют Rust source ради
pass. Каждая карточка меняет только свой status/handoff.

## Acceptance commands

```bash
python3 tools/check.py
cargo test --all-targets --locked --offline
cargo test -p beta-viewer --test save_restart --test save_publish --test save_publish_faults --test save_publish_path_races --locked --offline
python3 tools/parity/run.py save --strict
python3 tools/parity/verify_report.py artifacts/parity/save/run-*/report.json --protocol
python3 tools/parity/run.py nbt --strict
python3 tools/parity/run.py region --strict
python3 tools/parity/run.py chunk --strict
python3 tools/parity/run.py world --strict   # только если pinned world source доступен
```

C02 проверяет конкретный agy SHA, clean merged revision, source manifest
before/after, pristine input copies, report/protocol, mutation tests (подмена
одного scalar, array byte, player slot, timestamp class, region neighbor,
missing JAR/class/probe, timeout) и что ни один native write не касался source.

## Limitations

- Не полное сохранение мира: один chunk, один region, без streaming, entities
  и tile entities; не production save UI и не overwrite пользовательского мира.
- Только правки с неизменными opacity/emission; light propagation, full height
  rebuild и произвольные gameplay edits не входят.
- Player ограничен Pos/Health/Air/Fire/Inventory; Score/armor changes/Dimension/
  Sleeping/Spawn не моделируются. Rust сохраняет больше unknown полей, чем
  native player writer; это документируется, а не объявляется parity.
- Region/zlib/gzip compressed bytes не совпадают; проверяется decompressed
  payload и logical slots. Native allocation policy и timestamp проверяются
  отдельно, не байтами файла.
- Native continuation выполняется pinned classes headless через oracle, не
  полным GUI client playthrough. Rust continuation проверяется viewer loader
  (и, при наличии, smoke), не полным интерактивным матчем.
- Только Beta 1.7.3 NBT/McRegion (типы 0–10; IntArray только как принято
  NBT-001); никаких Anvil/long array/later-version features.
