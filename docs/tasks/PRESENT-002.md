# PRESENT-002 — particles (Beta 1.7.3)

## Goal

Open the next bounded presentation package after PRESENT-001 (texture
animation, accepted): native-pinned particle state and physics for a small set
of `EntityFX` classes plus the block-destroy spawn, and a viewer billboard mesh
builder for those particles.

Only the P2 slice is accepted by this card: four pinned particle types, the
`dn.a(IIIII)` spawn, and the billboard geometry. Pixel-level rendering parity,
gameplay spawn wiring, sound and every other `EntityFX` subclass are explicitly
outside this card.

## Sources and scope

- Reference client: `../.local/minecraft/client-b1.7.3.jar`, read-only,
  SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375. No server JAR is used.
- Obfuscated class names and bytecode are authoritative. MCP-style names in
  this card (`EntityFX`, `EffectRenderer`) are provisional descriptions and
  must be confirmed by behavior in C01, as PRESENT-001 did for `aw`/`ji`.
- Parent card: `docs/tasks/PRESENT-001.md`, follow-up section
  `PRESENT-002 — particles (xw, dn, EntityFX subclasses)`.
- Parent assumptions corrected by the pinned JAR (all verified with `javap`
  for this draft):
  - The particle random is **`sn.bs`**, a `protected java.util.Random`
    *instance* field initialized in `sn.<init>`; there is no static
    `xw.s` Random and no Random field on `xw` at all.
  - `smoke` spawns `xn`, not `mu`; `mu` is the `snowshovel` particle.
  - `dn.a(sn,F)V` and `dn.b(sn,F)V` are render methods, not spawn methods.
  - `sy` (splash) extends `xd extends xw`; the 15 classes below are the direct
    subclasses, not every particle class.
- Do not copy JAR entries, PNG assets, decompiled sources or the user's world
  into Git. Fixtures contain hashes and numeric traces only.

## Current Rust support (inventory for this card)

| Area | Present today | Absent |
| --- | --- | --- |
| Particle simulation | event tokens only: `beta-core/src/entities.rs` emits `particle:smoke/flame/explode` strings (lines 959, 987-991); `fire_block.rs` emits `largesmoke` (529-530); `redstone.rs` emits `smoke` (1491); `dimensions.rs` has `TransportEvent::Particle`; `death.rs` has `WorldParticles`/`WorldParticle`; `drowning.rs` counts bubbles | `EntityFX`-equivalent state (position/motion/age/max-age/texture/scale/rgb), per-tick physics, `EffectRenderer` equivalent |
| Particle rendering | none | billboard mesh, particle atlas sampling, draw integration |
| Particle assets | none | `/particles.png` or `gui/items.png` loaded by the viewer |

No Rust type named `Particle`, `EntityFx`, `EffectRenderer` or `ParticleSystem`
exists in `crates/` today.

## Native symbols (pinned JAR)

### `xw` — EntityFX base

```text
public class xw extends sn
  protected int b;        // texture index: u = (b%16)/16, v = (b/16)/16
  protected float c;      // constructor Random-derived (not used by w_)
  protected float d;      // constructor Random-derived (not used by w_)
  protected int e;        // age
  protected int f;        // max age
  protected float g;      // size (render scale = 0.1*g)
  protected float h;      // gravity
  protected float i;      // red
  protected float j;      // green
  protected float k;      // blue
  public static double l, m, n;   // render offsets set by dn.a(sn,F)

  public xw(fd, double, double, double, double, double, double); // (Lfd;DDDDDD)V
  public xw c(float);                                            // (F)Lxw;
  public xw d(float);                                            // (F)Lxw;
  protected boolean n();                                         // ()Z
  protected void b();                                            // ()V
  public void w_();                                              // ()V
  public void a(nw, float, float, float, float, float, float);    // (Lnw;FFFFFF)V
  public int c_();                                               // ()I
  public void b(nu);                                             // (Lnu;)V read NBT
  public void a(nu);                                             // (Lnu;)V write NBT
```

`w_()V` (verbatim order): copy position to `aJ/aK/aL`; `e++`; if `e >= f`
then `K()` (sets `be = true`, but the method continues); `aQ -= 0.04*h`;
`b(DDD)` move; multiply `aP/aQ/aR` by `0.98`; if `aX` (on ground) multiply
`aP/aR` by `0.7`.

### `dn` — EffectRenderer

```text
public class dn
  protected fd a;
  private java.util.List[] b;   // four layers
  private ji c;
  private java.util.Random d;   // used by block-destroy/hit only

  public dn(fd, ji);                       // (Lfd;Lji;)V
  public void a(xw);                       // (Lxw;)V add; 4000 cap per layer, drops index 0
  public void a();                         // ()V tick every layer, remove dead after tick
  public void a(sn, float);                 // (Lsn;F)V render layers 0..2
  public void b(sn, float);                 // (Lsn;F)V render layer 3
  public void a(fd);                       // (Lfd;)V clear all layers
  public void a(int, int, int, int, int);   // (IIIII)V block destroy
  public void a(int, int, int, int);        // (IIII)V block hit
  public java.lang.String b();              // ()Ljava/lang/String;
```

Layer mapping from `dn.a(sn,F)`: layer 0 = `/particles.png`, layer 1 =
`/terrain.png`, layer 2 = `/gui/items.png`, layer 3 = rendered by `b(sn,F)`
with no texture bind. `dn.a(IIIII)` spawns into layer 1
(`qm.c_() == 1`).

### Direct subclasses of `xw` (15, exact constructors)

```text
ae  (Lfd;DDDDDD)V        (Lfd;DDDDDDF)V
cr  (Lfd;DDDDDD)V
em  (Lfd;Lsn;Lsn;F)V
fg  (Lfd;DDD)V
gl  (Lji;Lfd;DDD)V
gy  (Lfd;DDDDDD)V
im  (Lfd;DDDFFF)V        (Lfd;DDDFFFF)V
kc  (Lfd;DDDDDD)V        (Lfd;DDDDDDF)V
mu  (Lfd;DDDDDD)V        (Lfd;DDDDDDF)V
op  (Lfd;DDDDDD)V
pb  (Lfd;DDDLgm;)V
qm  (Lfd;DDDDDDLuu;II)V
qu  (Lfd;DDDDDD)V
xd  (Lfd;DDD)V
xn  (Lfd;DDDDDD)V        (Lfd;DDDDDDF)V
sy  extends xd, (Lfd;DDDDDD)V  // indirect subclass (splash)
```

Every direct subclass overrides `a(Lnw;FFFFFF)V`; `em`, `gl`, `pb`, `qm`
override `c_()I`; `pb` and `qm` do not override `w_()V`; `qu`, `op`, `fg`
add `a(F)F`.

### Spawn mapping (`n.a(String,DDDDDD)V`, the `pm` world-access implementation)

```text
bubble        -> cr
smoke         -> xn
note          -> ae
portal        -> op
explode       -> gy
flame         -> qu
lava          -> fg
footstep      -> gl
splash        -> sy
largesmoke    -> xn (8-arg constructor, scale 2.5)
reddust       -> im
snowballpoof  -> pb
snowshovel    -> mu
slime         -> pb
heart         -> kc
block destroy -> qm (dn.a(IIIII), 64 particles)
block hit     -> qm (dn.a(IIII), 1 particle)
```

`dn.a(IIIII)` loops 4x4x4: position `x + (i+0.5)/4` etc., motion
`position - block - 0.5`, block from `uu.m[id]`, texture variation
`d.nextInt(6)` into `qm.o`, metadata into `uu.a(0, meta)`; `qm.a(III)`
multiplies rgb by `uu.b(xp,x,y,z)` (constant `16777215` in this version).
`dn.a(IIII)` spawns one `qm` with zero motion, `xw.c(0.2)` and `xw.d(0.6)`.

### Pinned class SHA-256

```text
xw 7e9afa52cea67da5e456e68e36df4a1ad674ab2da53e9208accb921c7df9bf44
dn a4992db8f7765066458ef19fd471933a0ac5af61257bd1dbe08f67a5be69b57d
qm eb4efb99661c8dc4aa057b80ca2115c209298233d71f67b934d37f84c6d4a4c3
xn e6cd80511288e1c0273075c17eb90d034476ef671c0118ce9d101097853c586e
qu 4f576bb3060bf81a93f372cd8322edad1b4a6c4f77f8a699de3807f19868baad
gy 6b6ce8d23dcd625b3fa604a1ac8ff8b086e627f71192960bbc910438c42bd570
sn b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be
fd b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100
uu caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845
nw 2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33
in 8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63
ji 12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a
pm 5447b004c64a52011e825ef19046a149b543c95d53984b864dbb12abb09785a1
n  d3f85a1136da30d4590b16f7bd5db44d0db3e73f6d42e1f0b018426542da0c16
sy a4a35a5a0674bb9d3b5840dea96414f6a73b217d832735bff26fd2baf0dae464
```

`audit.json` also records the SHA-256 of the remaining direct subclasses
(`ae`, `cr`, `em`, `fg`, `gl`, `im`, `kc`, `mu`, `op`, `pb`, `xd`).

## Contract

- The native oracle calls the original constructors, `xw.w_()` and
  `xw.a(nw,...)` on the original classes from the pinned JAR. No particle
  formula is rewritten in Java.
- Seeding protocol (two independent native RNG streams):
  - `Math.random()`: read `java.lang.Math$RandomNumberGeneratorHolder.
    randomNumberGenerator` by reflection, `setSeed(seed)`, then prove
    `Random.seed` equals `new Random(seed)`.
  - `sn.bs`: the probe subclass overrides the native empty hook `xw.b()V`,
    which `sn.<init>` invokes after creating `bs` and before `xw.<init>`
    consumes it, and assigns `bs = new java.util.Random(seed)`. This is a
    seeding hook, not a behavior rewrite: `xw.b()` is already an empty native
    method. (Reflection cannot seed `bs` before the constructor draws;
    post-construction canonicalization is rejected.)
  - `dn.d`: private field seeded with `new java.util.Random(0)` by reflection.
  - Requires `--add-opens java.base/java.lang=ALL-UNNAMED
    --add-opens java.base/java.util=ALL-UNNAMED`. This controls replay only;
    it does not claim gameplay randomness.
- World stub: `StubWorld extends fd`, allocated with `Unsafe.allocateInstance`,
  with exactly these overrides (verified to be sufficient for construction and
  100 ticks of `xn`/`qu`/`gy`/`qm`):
  `List a(sn, eq)` -> empty list; `int a(int,int,int)` -> 0;
  `ln f(int,int,int)` -> `ln.a`; `int e(int,int,int)` -> 0;
  `boolean a(int,int,int,int,int,int)` -> true; `boolean i(int,int,int)` -> true;
  `float c(int,int,int)` -> 1.0; `float a(int,int,int,int)` -> 1.0.
  No native world constructor is called.
- Capture raw bits, never formatted decimals: doubles as 16 lowercase hex
  digits of `Double.doubleToRawLongBits`, floats as 8 lowercase hex digits of
  `Float.floatToRawIntBits`, ints canonical decimal, booleans `0`/`1`.
- Rust replay uses `beta_core::java_random::JavaRandom` for both native RNG
  streams and `beta_core::math` for MathHelper operations. Comparison is
  exact; float tolerance is not allowed.
- Block-destroy capture excludes `xw.c`, `xw.d`, `xw.g` and `xw.f`: they are
  drawn from the per-instance `sn.bs`, which cannot be seeded for particles
  constructed inside `dn.a(IIIII)`. They are covered by the direct `qm`
  constructor replay instead. The checker rejects them if present in
  `spawn.tsv`.
- Render capture calls `nw.a.b()` (start), then `xw.a(nw.a, ...)` (adds
  vertices), then reads `nw.o` and `nw.g[0..o)` by reflection. `nw.a()` (the GL
  draw) is never called, so the private `nw.w` in-progress flag is cleared by
  reflection between rows; the layout is pinned by C01. This is geometry, not
  pixel parity.
- No audio claim of any kind.

## Work cards

### PRESENT-002-C01 — native particle oracle (Codex)

Scope: pinned-JAR audit plus deterministic native captures of particle state,
block-destroy spawn and billboard vertex buffers.

Oracle/verifier files (Codex ownership):

- `tools/oracle/src/ParticleOracle.java` (Java 17, default package;
  reflection plus `Unsafe`; suppresses `uu`/`ln` static-init stdout before
  emitting TSV);
- `tools/oracle/particles_audit.py`;
- `tests/python/test_particles_audit.py`;
- `tests/fixtures/particles/{native.tsv,spawn.tsv,render.tsv,audit.json,provenance.md}`;
- `docs/tasks/status/codex.json`, `docs/handoffs/codex.md` only for role
  status.

Scenarios (all mandatory):

- Tick traces (`native.tsv`): types `xn`, `qu`, `gy`, `qm`; seeds `0`,
  `1234`; 100 `w_()` calls per instance, always, even after `be` turns true
  (native `w_` does not return after `K()`; `dn.a()` removes dead particles
  after the tick). Constructor arguments are pinned per scenario row:
  position `(0.5, 64.5, 0.5)`, motion `(0.1, 0.2, 0.3)`; `qm` uses
  `uu.m[1]`, texture index `0`, metadata `0` via the `ProbeQm` constructor.
  Expected 808 state rows = 4 types x 2 seeds x 101 (initial + 100 ticks).
- Block destroy (`spawn.tsv`): fresh `dn` per scenario (world stub,
  `ji = null`), `dn.d = new Random(0)`, call `dn.a(4,64,4,id,0)` for block ids
  `1`, `4`, `79`; expected 64 `qm` rows per id in layer 1, 192 rows total.
  Columns are the deterministic fields only: position, motion, `b`, `h`,
  `i`, `j`, `k`, `e`.
- Billboard vertices (`render.tsv`): types `xn`, `qu`, `gy`, `qm`; tick 0 and
  tick 5 replayed from seed `0`; partial tick `0.5`; rotations
  `(0.25, 0.5, 0.75, 0.5, 0.25)` (the five `a(nw,...)` rotation arguments);
  `xw.l/m/n = 12.5, 65.25, -3.75`. Expected 8 rows; each row pins the vertex
  int count and the full int buffer as lowercase hex words.

Capture formats (`tests/fixtures/particles/`):

```text
native.tsv
#PARTICLES_NATIVE 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#scenario type seed posx posy posz velx vely velz block_texture block_gravity
#row type seed tick posx posy posz velx vely velz prevx prevy prevz on_ground dead tex age max_age c d g h i j k
xn	0	3fe0000000000000	4050200000000000	...

spawn.tsv
#PARTICLES_SPAWN 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#excluded max_age,c,d,g (sn.bs-derived; covered by the direct qm replay)
#row block meta index layer posx posy posz velx vely velz tex gravity red green blue age
1	0	0	1	4010...

render.tsv
#PARTICLES_RENDER 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#setup partial=0.5 rotations=0.25,0.5,0.75,0.5,0.25 l=12.5 m=65.25 n=-3.75 brightness=1.0
#row type tick int_count ints_hex
xn	0	48	3e80...
```

`audit.json`: schema version; JAR SHA/size/source; class hashes above plus the
subclass inventory; `SourceFile` attributes; driver facts (`sn.bs` descriptor
and `<init>` offsets, the `b()V` call site offset, `dn` layer mapping, the
4x4x4 spawn loop, `nextInt(6)`, `c_()==1`, tick semantics); scenario lists;
Java runtime; `--add-opens` flags; the two-RNG seeding recipe; `Unsafe` stub
overrides; row counts; capture command; provenance hashes; the exclusion list
for `spawn.tsv`.

The verifier must: verify JAR and class hashes; compile the oracle in a
temporary directory against the pinned JAR; run each JVM with a bounded
timeout (60 s) twice and require byte-identical output; parse strictly
(header magic/version, column count, canonical ints, 16/8-hex raw bits,
duplicate-key rejection, exact type/seed/tick sets, exact 64-per-block spawn
counts and layer, render int counts); compare `native.tsv`/`spawn.tsv`/
`render.tsv`/`audit.json`; reject malformed or mutated fixtures; never read or
write the user's world.

Runner group: **none** for C01 (oracle verifier only).

Acceptance commands:

```text
python3 tools/oracle/particles_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_particles_audit -v
```

Capture (C01 author only, after two identical live runs):

```text
python3 tools/oracle/particles_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write
```

Mutation tests required: wrong JAR hash/size; wrong class hash; missing oracle
source; malformed header/magic/version; missing/extra/duplicate tick row;
bad hex width/case; non-canonical int; boolean not `0`/`1`; unknown type;
seed/tick outside the audit scenario; spawn count not 64, wrong layer, or an
excluded `sn.bs` column present; render int count mismatch; mutated render
buffer; non-deterministic second run (mocked); missing `--add-opens`
(documented error, not a false pass).

### PRESENT-002-A01 — Rust particle state and physics (agy)

Files owned: `crates/beta-core/src/particles.rs` (new),
`crates/beta-core/src/lib.rs` (one `pub mod particles;` line), own
status/handoff. No other shared file is touched.

Requirements:

- `ParticleKind` for exactly the four pinned native names (`xn`, `qu`, `gy`,
  `qm`); other subclasses are `not_implemented`, not silently approximated.
- `ParticleState`: position, previous position, motion, `age`, `max_age`,
  `texture`, `size`, `rgb`, `gravity`, `c`, `d`, `on_ground`, `dead`, layer.
  Reuse `beta_core::motion::MotionState` for the bounding box and movement
  (`move_entity`), setting the native particle box (0.2 x 0.2, y offset 0.1,
  step height 0) instead of the player box.
- `spawn(kind, seed, position, motion, block)` replays the native constructor
  with two `JavaRandom` streams (the `Math.random()` stream and the `sn.bs`
  stream), both seeded from `seed`; `block` supplies texture index and gravity
  for `qm`. `tick(&mut self, colliders: &[Aabb])` replays `xw.w_()` plus the
  subclass override in exact native order.
- `ParticleSystem` with four layers: add is capped at 4000 per layer and drops
  index 0; tick calls `w_()` then removes dead, mirroring `dn.a()V` and
  `dn.a(xw)V`.
- Tests read `tests/fixtures/particles/native.tsv` with `include_str!`,
  replay every scenario for 100 ticks and compare every raw bit. A
  deliberately wrong seed/type/tick must fail. Spawn-count/layer and the
  post-death continuation are unit-tested. No new dependency version.
- `spawn.tsv` and `render.tsv` are not read by A01; `not_implemented` covers
  the other types.

Acceptance commands:

```text
cargo test --locked --offline -p beta-core particles
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
git diff --check
```

### PRESENT-002-A02 — viewer particle billboards (agy)

Files owned: `crates/beta-viewer/src/particle_render.rs` (new),
`crates/beta-viewer/src/lib.rs` (one `pub mod particle_render;` line), own
status/handoff. `main.rs` and every accepted viewer module stay untouched;
there is no draw-loop wiring and no spawn source in this card.

Requirements:

- `vertices(state: &beta_core::particles::ParticleState, partial: f32,
  rotations: [f32; 5], origin: [f64; 3], brightness: f32) ->
  Option<Vec<Vertex>>` with `Vertex = [f32; 8]` (position, uv, rgb), following
  `xw.a(nw,...)` for the four pinned types: interpolate `aJ/aK/aL` to
  `aM/aN/aO` by `partial`, subtract the origin, apply `g` scale, texture tile
  from `b`, rgb from `i/j/k`, and emit the native six-vertex triangle order.
- Tests read `tests/fixtures/particles/render.tsv`, replay the pinned state
  through A01, and compare every vertex position/uv/color raw bit with the
  native int buffer decoded by the pinned layout. A mutated rotation, partial
  tick, tile or color must fail.
- Layer 0 (`/particles.png`) and layer 2 (`/gui/items.png`) UVs are computed
  and tested but not uploaded: the viewer has no pinned particle atlas. Only
  layer 1 can ever reach terrain sampling in a later integration card.
- No new dependency version.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --lib particle
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
```

## Ownership and worktrees

| Card | Role | Branch | Worktree | Depends on |
| --- | --- | --- | --- | --- |
| PRESENT-002-C01 | Codex | `agents/present002-c01` | `/home/andrew/173st/present002-c01` | PRESENT-001 accepted |
| PRESENT-002-A01 | agy | `agents/present002-a01` | `/home/andrew/173st/present002-a01` | C01 |
| PRESENT-002-A02 | agy | `agents/present002-a02` | `/home/andrew/173st/present002-a02` | C01, A01 |

Each role edits only its own worktree and its own status/handoff. A C02
integration card is opened after A01 and A02 land; it runs `python3
tools/check.py` and a guarded viewer smoke, and records pass/fail/skip/error
honestly. No worktree may edit another package's files.

## Acceptance boundaries

This card accepts only the P2 particle slice: native state/spawn/vertex
oracle, Rust state and physics for the four pinned types, and the billboard
mesh builder. It does not accept gameplay particle spawning, draw-loop
integration, pixel-level particle rendering, sound/music, HUD details,
container screens, or menus/settings. No source world or save is modified.

## Limitations

- Only four `EntityFX` types and one constructor variant each are simulated;
  the other 11 direct subclasses and `sy` are audited by class hash only.
- The world stub is all air: no block collision, liquids, fire or light
  scenarios. `c(III)`/`a(IIII)` return 1.0, so lighting is not native-tested.
- Block-destroy spawn cannot seed `sn.bs` for particles created inside `dn`;
  `max_age`, `c`, `d`, `g` are excluded there and covered only by the direct
  `qm` replay.
- A02 is mesh-only: no particle atlas is loaded, no draw call, no spawn
  source; layer 0/2 UVs are tested numerically but never sampled.
- No pixel-level parity (blend order, fog, depth, lighting, texture content);
  no audio claim.
- The oracle protocol uses `Unsafe`, a subclass seeding hook and reflection;
  it is not a claim about native gameplay randomness.
- Only the pinned client JAR is used; no server JAR and no sound assets.

## Queue note

`PRESENT-002` is not in `docs/tasks/queue.json` at the time of this draft.
The coordinator owns the queue and must add the card entry and the three
package entries (`PRESENT-002-C01`, `PRESENT-002-A01`, `PRESENT-002-A02`)
when committing it.
