# SAVE-001 native save/reload reference

C01 fixes the native Beta 1.7.3 save-write + reload expectation before any Rust
implementation. The user's Prism world is only stat/read/hash/copied; native
save classes (`mx/fm/ld/qj`) run exclusively on marked disposable copies below
`artifacts/`.

## Pinned inputs

- Client JAR SHA-256:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- Source world: `<prism_instance>/minecraft/saves/New World`, pinned by the
  local ignored manifest `artifacts/user-world-postplay.sha256` (the manifest is
  never refreshed automatically; a mismatch is an error):

| file | size | SHA-256 |
| --- | ---: | --- |
| `level.dat` | 411 | `8c243f2e32d9147995e10e43adb0c4592e44871ee67aa691e1764bcb94ca8139` |
| `level.dat_old` | 410 | `082f3cb1ce182c39466fff0fa633ab46789d386979c50737a7d721966002e8a3` |
| `region/r.-1.-1.mcr` | 851968 | `8671b7d88e2ddf74bfa6d11f315733ae4f01346fe1707dc18c331dab4073e714` |
| `region/r.-1.0.mcr` | 843776 | `ffbf3720e547aed1f121af927778573ab0a85580a57723bb39e2c93503c3bf3d` |
| `region/r.0.-1.mcr` | 1060864 | `953007924891856823cb51d89ecaa8f0f763cc975c8e0d5d09665c4170ca0ae7` |
| `region/r.0.0.mcr` | 995328 | `f48c1f9016a841bd3b1b7bd9e086fa577305800757e63d1a2584d68ec8d208d9` |

## Invoked native classes

Every class is pinned by SHA-256 of its `.class` bytes and by
`getProtectionDomain().getCodeSource()`; `SaveOracle` refuses to run if any class
does not come from the supplied JAR.

| class | SHA-256 |
| --- | --- |
| `as` | `c840daad77df4a1ad92367abce5b3d2035362bc2b010df1ff7b4faee3bbfb652` |
| `ei` | `5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef` |
| `fd` | `b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100` |
| `fm` | `82f848599887eaf5cd033d6886db167a3abdf1680151ac9e61fd4ca71a22b529` |
| `gs` | `52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202` |
| `hz` | `f70573e57ade462c6550d5e6d8a16382e5aee8d96d48b13733c0fe356e9420cd` |
| `ij` | `9db862e2ee83e95a2db7a8495594d2c0e0bbe904d96c3f09f167f2b47b72b8d0` |
| `ld` | `014da1a3310123f9b5a0f5320866b7ebbfd2d67d4ffbcc64e91ac40eaa41e1f4` |
| `lm` | `ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2` |
| `ls` | `b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078` |
| `mx` | `a0b3d564fd55705c52fc2fca350afcad516b224d03ca21ea9485908764f85417` |
| `nu` | `a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a` |
| `qj` | `6c75a123b63d555caa98e1a2619aa2483e405566de9e356585b1dc682a7da4a6` |
| `rj` | `67a53d7ce669738d8d56a77e986cb0abe6af78acfb00f3255a7c6eef36fb267b` |
| `sn` | `b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be` |
| `to` | `004eb0e6395fc9c764a7b5e91929ec007112c4d175b1f9384333d94ed2f30d72` |
| `uu` | `caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845` |
| `xa` | `8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa` |

Native methods actually invoked (signatures re-verified with `javap -p -c`):
`mx(File,String,boolean)`, `mx.a(ei,List)`, `fm.c()`, `fm.b()`,
`ld(File)`, `ld.a(fd,int,int)`, `ld.a(fd,lm)`, `to.a(lm,fd,nu)` (via `ld`),
`qj(File)`, `qj.a(int,int)`, `qj.b(int,int)`, `qj.b()`, `qj.a()`,
`rj.a(File,int,int)`, `rj.a()`, `rj.b(File,int,int)`, `rj.d(File,int,int)`,
`as.a(DataInput)`, `as.a(nu,DataOutput)`, `ij.b(DataInput)`, `ij.a(ij,DataOutput)`,
`nu` accessors, `ei(nu)`, `ei.a(List)`, `ei.h()`, `ei.a(nu)`, `ei.b(long)`,
`ei.g()`, `ei.l()`, `ei.f()`, `sn.e(nu)`, `sn.d(nu)`, `ls.b(nu)`, `gs.a(nu)`,
`gs.b(nu)`, `gs(fd)`, `lm.a(int,int,int)`, `lm.b(int,int,int)`,
`lm.a(int,int,int,int,int)`, `fd.r()`, `fd.x()`, `xa.a(int)`, `xa.e()`.

Synthetic world: `W extends fd` allocated with `sun.misc.Unsafe` (reached by
reflection so the source compiles with `--release 8`); final fields are set with
`Unsafe.putObject`: `fd.w = mx`, `fd.x = ei`, `fd.t = xa.a(0)` after
`xa.a(0).e()`, `fd.v = fake cl`, and fresh `ArrayList` instances for the
scheduled-update/entity lists. `Class.forName("uu")` runs before any `gs`
construction (otherwise circular static initialization fails). `gs` is
abstract, so a minimal subclass implements `v()`; chunk and player edits go
through `lm.a(...)`, `ld.a(...)`, `gs.e(nu)` and `mx.a(ei,List)` only.

## Protocol

`tests/fixtures/save/live.tsv` (input corpus, tab-separated, `#` comments):

```text
# edit:   case_id        kind    chunk_x chunk_z x  y   z  old_id new_id
save-block-01	edit	0	0	3	10	4	1	3
# player: case_id        kind    pos_x pos_y              pos_z health air fire inventory(slot:id:count:damage;...)
save-player-01	player	-9.0	66.62000000476837	-5.0	17	321	-80	0:1:5:0;35:17:2:3
# both: обе строки под одним case_id
save-both-01	edit	0	0	3	10	4	1	3
save-both-01	player	-9.0	66.62000000476837	-5.0	17	321	-80	0:1:5:0;35:17:2:3
```

`66.62000000476837` is `65.0 + (double) 1.62f`: the exact saved `Pos` (eye
point) for a feet column at `y=65.0`. The spawn column `(-9, -5)` in chunk
`(-1,-1)` is sand up to y=64 and air from y=65, so the column is standable. The
target chunk `(0,0)` has empty `Entities`/`TileEntities`; block `(3,10,4)` is
`1` (stone) with metadata 0 and `1 -> 3` keeps the same native
opacity/emission. Positions are written as exact saved NBT units: the oracle
sets `aN = pos_y` and `bo = 0`, so the written `Pos` bits equal the corpus bits.

`SaveOracle` stdout row (one per case, corpus order):

```text
case_id  last_played  source_size_on_disk  written_size_on_disk  allocation_delta
         reload_native  chunk_level_nbt  first_save_level.dat  first_save_r.0.0.mcr
```

`chunk_level_nbt` is the Level compound re-serialized by the native
`to.a(lm,fd,nu)` after the native reload; `first_save_*` are frozen immediately
after the first save+reload, before the continuation edits.

Canonical comparison row (`tests/fixtures/save/native.tsv`, 10 fields):

```text
case_id  level_known_sha256  player_supported_sha256  chunk_nbt_sha256
         region_target_nbt_sha256  region_other_slots_sha256
         last_played_status  size_on_disk_status  reload_native  reload_rust
```

- `level_known_sha256`: canonical typed projection of `Data` excluding
  `Player`, `LastPlayed` and `SizeOnDisk` (canonical NBT keeps tag types, raw
  IEEE bits, list element types, sorted compound keys).
- `player_supported_sha256`: `Pos` raw f64 bits, `Health`/`Air`/`Fire`, and main
  inventory slots 0-35 canonical by `Slot` with `id/Count/Damage`; armor slots
  (36-39) are opaque and excluded.
- `chunk_nbt_sha256`: SHA-256 of the exact Level tag bytes inside the
  decompressed target region record.
- `region_target_nbt_sha256`: SHA-256 of the whole decompressed target record.
- `region_other_slots_sha256`: SHA-256 of sorted `slot:payload_sha256` for all
  other occupied slots; offset, sector count and timestamps are excluded.
- `last_played_status`: `updated` for a player case (native now, checked within
  the run window), `unchanged` for a block-only case.
- `size_on_disk_status`: `source_plus_alloc` when the written value equals
  source `SizeOnDisk` plus the native `qj.a()` allocation delta, `unchanged`
  when no level write occurred.
- `reload_native`: native read of the written copy plus a second bounded
  edit+save+reload. `reload_rust`: only the Rust side emits it (`-` in the
  native fixture).

Compressed zlib/gzip bytes, region timestamps, `LastPlayed`'s numeric value,
`SizeOnDisk`'s compressed-size-dependent number, and level.dat file ordering are
never compared. `level.dat` and region payloads are compared through the
canonical projections above.

Rust probe contract (for A01/A02; not implemented in C01):
`cargo run --locked --offline -p beta-viewer --example save_probe -- --pristine
DIR --work-root DIR --retained DIR --now-ms MS` with `live.tsv` on stdin. It
must create `case-<id>-rust/world/` copies with `.save-case-copy`, leave the
first save at `first-save/{level.dat,r.0.0.mcr}` and the native Level NBT at
`retained/<id>-chunk-level.nbt`, and print the same 9-field row (column 6 is
`reload_rust`). It performs its own reload and continuation. `--now-ms` is the
native `LastPlayed` value, so `last_played_status=updated` is comparable.
`SaveVerify.java` independently reads the Rust-written first save through the
native `fm.c/ld.a/gs.e` paths and performs a second bounded save+reload.

## Commands and pinned results

```bash
python3 tools/oracle/save_corpus.py --live --write   # once; two independent native runs must agree
python3 tools/oracle/save_corpus.py                  # static pin check
python3 tools/parity/run.py save --strict            # not_implemented without save_probe, exit 1
python3 tools/parity/verify_report.py artifacts/parity/save/run-*/report.json --protocol
python3 -m unittest tests.python.test_save_runner -v
```

Pinned fixture hashes:

- `tests/fixtures/save/live.tsv` (corpus):
  `f412509128357001c5411b96494533e81d11a12f4a5d75e0379f8c28a3ef5b78`
- `tests/fixtures/save/native.tsv` (canonical native rows):
  `6fcbfca9b4b46ed8ad6516031795f797a1cb46197d7656c4a5e591e140196f84`
- `tools/oracle/src/SaveOracle.java`:
  `92ade11c4c43bc3594975cec253026c9142e91ec825716fac31be7a117a6d2d2`
- `tools/oracle/src/SaveVerify.java`:
  `121b8e57d642c10edb032f61e00338283f4a891e70db3374a8dcb4aee1701201`

## What C01 proves

The real pinned save handler writes and reloads a bounded chunk+player session
on disposable copies: `mx.a(ei,List)` updates `version`, `LastPlayed` and
`SizeOnDisk` and writes `level.dat` through the native rotation; `ld.a(fd,lm)`
writes the target chunk through `to/qj/hz`; native `ld.a`/`gs.e` read both back;
a second edit+save+reload succeeds. Native `gs.d` drops `Score` (recorded fact,
not parity). Two independent native runs produce identical canonical rows. No
native write touches the source world or the pristine copies.

## Limitations

Only one target chunk in one existing region and one player compound; no
entities, tile entities, DIM-1, new regions, streaming or production overwrite.
Light reconciliation for opacity-changing edits, full height rebuild, armor
changes, Dimension/Sleeping/Spawn and Rust continuation are out of scope.
Compressed region/gzip bytes and timestamps inherently differ between Java and
Rust, so only decompressed payloads and logical slots are compared. The Rust
probe does not exist yet: the strict group honestly returns `not_implemented`
with a nonzero exit code.
