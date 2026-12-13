# REDSTONE-001-C01 provenance (core suite)

Native reference: pinned Minecraft Beta 1.7.3 client JAR
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
(`client_jar` in `config/local.toml`, or `MINECRAFT_BETA_173_JAR`).
No server JAR exists for this task; the client JAR is driven in memory
with `fd.a=false` (remote off).

Adapter: `tools/oracle/src/RedstoneOracle.java` (Java 8 source, compiled
`javac --release 8`, run on the local JDK 17 JVM). It allocs a
`TrackedWorld extends fd` via `Unsafe` (the `fd` constructor never runs),
a synthetic `cl` provider, and nine `lm(fd,cx,cz)` chunks for
`x,z in {-1,0,1}` initialised exactly like `LightUpdateOracle.W`
(`lm.c()` then draining `fd.j()`), with the `TicksQueueOracle` queue
fields (`E/F/P`, `Q=0`, `o=false`, `B=false`, `a=false`, `v`=stub,
`t=xa.a(0)`, `x=ei`, `r`=TrackedRandom, `g=0`, `qy.f=0` before each case).
The static torch burnout list `db.b` and the wire notify set `sm.b`
(fresh `HashSet` per case, so JDK bucket order is history-independent)
are cleared by reflection before every case. Two independent JVM runs
(and two captures inside each JVM) are byte-identical.

Pinned class hashes (in the `native.tsv` header and `audit.json`):
`fd, lm, uu, sm, db, wo, jq, xr, oi, bv, le, xq, az, uk, ut, h`.
Every class CodeSource is checked against the pinned JAR before any
native call.

## Input protocol (`input.tsv`)

One case is `case` then any setup rows, then steps, then `#case_end`:

- `case<TAB><name><TAB>seed=<i64>`
- `place<TAB>x<TAB>y<TAB>z<TAB>id<TAB>meta` — raw chunk setup write
  (no callbacks); `x,z in [-7,7]`, `y in [60,68]`; at most 64 per case.
- `tileinv` — dispenser inventory (id,count,dmg per slot), or a piston
  `uk` tile setup `tileinv<TAB>x<TAB>y<TAB>z<TAB>uk<TAB>blockId<TAB>
  blockMeta<TAB>dir<TAB>extending<TAB>sticky`.
- `step<TAB><label><TAB>time=<i64>` — sets world time (`ei.a(time)`);
  labels unique per case, times non-decreasing; at most 40 steps.
- `act` rows inside a step, executed in order:
  - `act activate x y z` — `uu.m[id].a(world,x,y,z,DummyPlayer)`
  - `act setblock x y z id meta` — `fd.b(x,y,z,id,meta)`
  - `act setmeta x y z meta` — `fd.d(x,y,z,meta)`
  - `act entity x y z token` — sets the scripted presence token
    (`none|mob|player|any`), then `uu.m[id].a(world,x,y,z,SENTINEL)`
    (the `steppedOn` path pressure plates use)
  - `act tickblock x y z` — `uu.m[id].a(world,x,y,z,worldRandom)`
  - `act pump` / `act pump_force` — `fd.a(false|true)`

## Native protocol (`native.tsv`)

Header `#REDSTONE_NATIVE 1 jar=<sha> <class>=<sha>...` plus `#setup`,
`#methods`, `#bounds` lines. Per case: the setup rows, then per step the
`step`/`act` rows, ordered `event` rows (at most 512 per step), then
`power`, `state`, `tiles`, `queue`, `identities`, `summary`, and finally
`#case_end` and a `#totals` trailer.

`TrackedWorld` records exactly these `fd` methods, in native call order
(record-before-super, so nested effects follow their cause):

- `schedule` — `fd.c(x,y,z,id,delay)`
- `setblock` — `fd.f`/`fd.b`, only when id/meta really change
  (`f` records meta 0)
- `setmeta` — `fd.d(x,y,z,meta)`; `rawmeta` — `fd.e(x,y,z,meta)`
- `notify` — `fd.i(x,y,z,id)` (neighbour order -x,+x,-y,+y,-z,+z is
  inside `fd.i` itself)
- `blockevent` — `fd.d(x,y,z,a,b)` (super is called: piston logic runs)
- `playevent` — `fd.a(player,id,x,y,z,param)` (player `null` or
  `DummyPlayer`)
- `blockfx` — `fd.e(id,x,y,z,param)` (its super call re-enters the
  `playevent` recorder, so a `playevent null ...` row follows)
- `sound` — `fd.a(x,y,z,name,vol,pitch)` with raw IEEE bits;
  `fx` — `fd.a(name,6 doubles)` with raw bits
- `spawn` — `fd.b(sn)`: class simple name + position bits only
  (entity motion is deliberately not recorded; `hl` also carries item
  id/count/damage). The entity is **not** added to the world; returns true.
- `tileset`/`removetile` — `fd.a(x,y,z,ow)` / `fd.p(x,y,z)` with the
  `uk`/`az` payload described below
- `entityquery` — `fd.b(entity,eq)` / `fd.a(Class,eq)`: method, argument
  (`null`/`ls`/`gs`), current scripted token, result count (0/1), and
  the six `eq` bound doubles as raw bits. Presence semantics: `mob`
  satisfies `b` and `a(ls)`; `player` satisfies `b` and `a(gs)`;
  `any` satisfies all; `none` satisfies nothing.
- `draw` — `TrackedRandom.next(bits)` raw return value for every
  `java.util.Random` draw, bits in 1..32.

Snapshots after each step:

- `power` — per state cell `x,y,z=s:r` (`fd.s` any-access, `fd.r` any-direct)
- `state` — per cell `x,y,z=id:meta`; cells are the cumulative watched
  set (input place/tileinv/setblock cells plus `setblock`/`tileset`
  event cells) union non-air cells inside the domain
- `tiles` — sorted `uk` (blockId, blockMeta, dir, extending, sticky,
  progress-prev bits, progress bits) and `az` (9 slots) payloads
- `queue` — `x:y:z:id:due:seq` in `(due,seq)` order (at most 1005);
  `identities` — the matching `x:y:z:id` set, sorted
- `summary` — `time`, `remaining`, `qy_f`, `e_size`, `f_size`, per-step
  `draws`, current scripted `token`

Setup creates an `az` tile at every dispenser place cell and replaces
its private selection `Random` with the tracked world random, so
dispenser slot selection draws are recorded in the world sequence.
Piston `uk` tiles from `tileinv uk` rows are created with the native
`uk` constructor.

Known frozen native facts worth noting for A01/A02: a redstone torch
turns on/off through the scheduled queue with delay exactly 2, and the
burnout check fires sound/smoke on the 8th off-transition but the lock
itself manifests on the next turn-on attempt (torch stuck off while at
least 8 burnout entries for its position are inside the 100-tick
window); Beta 1.7.3 repeaters do not lock from the side; a wire behind a
solid block reads powered in `power` (weak through stone) while the
wire on the far side stays meta 0; piston `blockEvent` snapshots are
the post-event transient state (`36` head/moving cells with `uk`
tiles, piston cell itself becomes `36`+`uk` during retract) because
`uk.n_()` tile ticking is not driven here.

## Limits and verification

Cases are split into `tests/fixtures/redstone` (core, 9 cases) and
`tests/fixtures/redstone_extended` (extended, 13 cases). Reproduce with
`python3 tools/oracle/redstone_corpus.py --live --write` (two JVM runs,
byte-compared), then `python3 tools/oracle/redstone_corpus.py` for the
strict static checker. Guard tests:
`python3 -m unittest tests.python.test_redstone_corpus -v`.
