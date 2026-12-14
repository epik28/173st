# PRESENT-001 — remaining presentation-layer parity (Beta 1.7.3)

## Goal

Close the remaining presentation-layer gaps of the Beta 1.7.3 client without
guessing native behavior: menu/settings screens, HUD details, container
screens, sound/music, particles and animated textures.

This card is bounded to one first slice with a native oracle: **terrain texture
animation** (water, water flow, lava, lava flow, portal, flame). The other
areas are specified as follow-up packages with their own file ownership and
their own cards; they are not accepted by this card.

## Sources and scope

- Reference client: `../.local/minecraft/client-b1.7.3.jar`, read-only,
  SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375. No server JAR is used.
- Obfuscated class names and bytecode are authoritative. MCP-style names in
  this card are provisional descriptions and must be confirmed by behavior in
  C01, as the HUD audit did for `uq`/`GuiIngame`.
- Sound assets are **not** in the pinned client JAR; they live in the user's
  Prism resources directory. Playback/mixing/positional audio is therefore out
  of scope and cannot be claimed by any package here.
- Do not copy JAR entries, PNG assets, decompiled sources or the user's world
  into Git. Fixtures contain hashes and numeric traces only.

## Current Rust support (inventory for this card)

| Area | Present today | Absent |
| --- | --- | --- |
| HUD | hotbar frame/selection, hearts + hurt animation, armor icons, air bubbles, crosshair, hotbar item stacks, GUI/icon/font atlases (`crates/beta-viewer/src/hud.rs`, `heart_animation.rs`, `armor_hud.rs`) | vignette, pumpkin blur, chat overlay, debug overlay, record/achievement overlay |
| Menus | main menu and world list (`menu.rs` `Page::{MainMenu,WorldList}`), world select (`world_select.rs`) | options/video/controls/sound, in-game pause, texture packs, create/rename/delete world screens |
| Containers | inventory (`inventory_screen.rs`), crafting table (`crafting_table_screen.rs`), furnace (`furnace_screen.rs`) | dispenser GUI (`gq`); chest GUI exists only as an unintegrated, unit-tested module (`chest_view.rs`, not declared in `main.rs`/`lib.rs`) |
| Sound | event tokens only in `beta-core` (`entities.rs`, `fire_block.rs`, `random_tick.rs`, `death.rs`) | sound manager, sound pool, music, audio device |
| Particles | event tokens only in `beta-core` (`particle:smoke/flame/explode`, drowning bubble requests) | `EntityFX` state/physics, `EffectRenderer`, billboard rendering |
| Texture animation | none; `terrain.png` is uploaded once in `main.rs` (`Beta terrain.png` texture) | `TextureFX` frame math, per-frame atlas updates |

Related accepted work: HUD-001, HOTBAR-ITEMS-001, INVENTORY-UI-001,
INVENTORY-INTERACTION-001, MENU-PARITY-001, HEALTH-001.

## Contract (first slice)

- The native oracle calls the original `aw.a()V` methods on the original
  classes from the pinned JAR. No animation formula is rewritten in Java.
- Frame replay is deterministic and documented: the oracle first
  force-initializes `uu`, `in` and all six animation classes (static
  initializers may print to stdout and are discarded), then for every
  (type, seed) it seeds the `java.util.Random` behind `Math.random()` through
  reflection, constructs a fresh instance and calls `aw.a()` 64 times. Seeding
  requires `--add-opens java.base/java.lang=ALL-UNNAMED
  --add-opens java.base/java.util=ALL-UNNAMED`. This controls the replay only;
  it does not claim the game's unseeded random order. `hs` uses its own
  `new java.util.Random(100L)` and is unaffected by the seed.
- The Rust implementation follows the original bytecode operation order using
  `beta_core::math` (MathHelper) and `beta_core::java_random::JavaRandom`
  (nextDouble for `Math.random()`), and is checked against every native frame.
- The renderer updates only the terrain-atlas tiles named by the native icon
  indices. Updates happen at most once per rendered frame, matching the
  `ji.a()V` call site in the client render loop. Only mip 0 is written because
  the viewer sampler clamps LOD to 0.
- Unit comparison is exact: SHA-256 of the 1024-byte `aw.a` image per frame,
  plus full image bytes for pinned frames. Float tolerance is not allowed.
- No visual-parity claim beyond the captured frames; no audio claim.

## Work cards

### PRESENT-001-C01 — native texture-animation frame oracle (Codex)

Scope: pinned-JAR audit plus a deterministic native capture of the original
texture-animation frame math.

Native classes (all `public` in the pinned JAR):

- `aw` — TextureFX base: `public byte[] a; public int b; public boolean c;
  public int d,e,f; public void a(); public void a(ji);`
- `ji` — RenderEngine driver: `public void a();` (call site:
  `net/minecraft/client/Minecraft.k()V`, once per rendered frame),
  `public void a(aw);` (register), and it sets `aw.c = kv.g` before
  `aw.a()`.
- `in` — MathHelper (`a(F)F` sin, `b(F)F` cos).
- `uu` — Block statics read by the animated-texture constructors.
- Animation classes: `cg`, `if` (water family), `vs`, `oh` (lava family),
  `hs` (portal, `byte[][]` state, own `new java.util.Random(100L)`),
  `sd` (flame, `sd(int)` icon argument; icon = `yq.bm + 16*arg`).

Pinned class SHA-256 (from the pinned JAR; re-verified by C01):

```text
aw 695f1e3fd4c330e301ea8033311c66996848b7d6276abf5227c2a56357d6ca84
cg 262fd80785fa6215833924be4c8026fd57d2b27e71453313d17071f5fb015e53
hs 3fb413cf0292fda5629a87d905febf94de807dbca6af1bd69b724e571159ced1
if b8aafc7fda23eebc659cde0555aa1affcaf5e9de6986b1ae6ef83da38400f193
oh 4a1bb3476c9c5b35ea123938bbaf3df78df22ecb1a87a1fefb2ea668900d5efc
sd 6fe0556978168ab5c5a17269177cdec6dd8d13c527bdaf630e87eb7b47a32f22
vs 6c4a7bdd32bac90ebb0d0a2d6934258ef3e54ca2fd162986d79d98ee03c71343
ji 12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a
in 8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63
uu caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845
```

Scenarios (all mandatory):

- types: `cg`, `if`, `hs`, `sd`, `vs`, `oh` (one fresh instance per type/seed);
- seeds for the `Math.random` replay: `0`, `1`, `1234`;
- frames: `0..63` (64 calls to `aw.a()` per instance; covers the 32-frame
  portal period twice);
- `sd` icon argument: `0` (expected icon 31 from the pinned Block registry).

Expected 1152 rows = 6 types × 3 seeds × 64 frames. Expected icon per type is
constant and pinned in the fixture: `cg 237`, `if 238`, `vs 205`, `oh 206`,
`hs 14`, `sd 31`.

Capture format (`tests/fixtures/texture_animation/`):

```text
native.tsv
#TEXTURE_ANIMATION_NATIVE 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#row type seed frame icon image_sha256
cg	0	0	237	f6b6dd2cf25dad3f5c6f2b41d93c5b60f448799449fa879dabde1450d5f0c65f
...

frames.tsv
#TEXTURE_ANIMATION_FRAMES 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#row type seed frame image_hex
cg	1234	0	<2048 lowercase hex chars>
```

`frames.tsv` pins full 1024-byte images for: frame 0 of every type at seed
1234, frame 63 of `cg`/`vs`/`sd` at seed 1234, frame 31 of `hs` at seed 1234
(10 rows).

`audit.json`: schema version, JAR SHA/size/source, class hashes above,
`SourceFile` attribute, driver facts (`ji.a()V` per rendered frame,
`aw.c = kv.g`, `aw.a()V`, `aw.a(Lji;)V`), scenario lists, Java runtime,
`--add-opens` flags, the Math.random seeding recipe, row counts, capture
command and provenance hashes.

Oracle/verifier files (Codex ownership):

- `tools/oracle/src/TextureAnimationOracle.java` (Java 17; reflection only;
  suppresses the Block/Item static-init stdout before emitting TSV);
- `tools/oracle/texture_animation_audit.py`;
- `tests/python/test_texture_animation_audit.py`;
- `tests/fixtures/texture_animation/{native.tsv,frames.tsv,audit.json,provenance.md}`;
- `docs/tasks/status/codex.json`, `docs/handoffs/codex.md` only for role status.

The verifier must: verify JAR and class hashes; compile the oracle in a
temporary directory against the pinned JAR; run each JVM with a bounded
timeout (60 s) twice and require byte-identical output; parse strictly
(header, column count, canonical integers, 64-hex SHA, duplicate-key
rejection, exact type/seed/frame set, pinned icon per type); compare
`native.tsv`/`frames.tsv`/`audit.json` and reject malformed/mutated fixtures;
never read or write the user's world.

Runner group: **none** for C01 (oracle verifier only). A `tools/parity/run.py`
group is not added until a Rust probe exists; see C02.

Acceptance commands:

```text
python3 tools/oracle/texture_animation_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_texture_animation_audit -v
```

Capture (C01 author only, after two identical live runs):

```text
python3 tools/oracle/texture_animation_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write
```

Mutation tests required: wrong JAR hash/size; wrong class hash; missing oracle
source; malformed header; missing/extra/duplicate row; bad SHA/hex; unknown
type; seed/frame outside the audit scenario; icon mismatch; non-deterministic
second run (mocked); missing `--add-opens` (documented error, not a false
pass).

### PRESENT-001-A01 — Rust texture-animation math and atlas update (agy)

Files owned: `crates/beta-viewer/src/texture_animation.rs` (new),
`crates/beta-viewer/src/main.rs` (module declaration, atlas-update hook and
per-frame call), own status/handoff. The existing viewer keeps `hud` and the
other presentation modules binary-local, so no `lib.rs` change is expected.

Requirements:

- `TextureFxKind` for the six native classes keyed by the pinned obfuscated
  names; per-kind state matching the original fields; `tick(&mut JavaRandom)`
  updating `[u8; 1024]` image data and icon index.
- Reuse `beta_core::math::{sin,cos}` and `beta_core::java_random::JavaRandom`;
  do not re-derive MathHelper tables. `hs` keeps its own fixed-seed
  `JavaRandom`, read from the original bytecode and pinned by C01.
- Tests read `tests/fixtures/texture_animation/native.tsv` and `frames.tsv`
  with `include_str!`, replay each type/seed for 64 frames and compare every
  SHA-256 (via the existing `sha2` dependency) and every pinned full frame.
  A deliberately wrong seed/type/frame must fail.
- Atlas update: keep the loaded 256×256 terrain image, tick animations once per
  rendered frame, write each 16×16 tile at the pinned icon index, and upload
  mip 0 through `queue.write_texture`. Non-animated tiles must stay byte
  identical (tested on a synthetic atlas). No change to world/save handling.
- Do not edit oracle, fixtures, Python tests, queue, shared docs or native
  assets. No new dependency version.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
```

### PRESENT-001-C02 — integration and acceptance (Codex)

Review the exact C01 and A01 commits. Run the oracle verifier, the Rust
fixture tests, `python3 tools/check.py`, and a guarded viewer smoke (Xvfb) only
if the pinned-world integrity guard permits it. Check that only the six
animated tiles change and that the per-frame call site is once per rendered
frame. Record pass/fail/skip/error honestly, update progress/roadmap/estimate,
and state that no audio, particle, HUD-detail or container-screen parity is
claimed here.

If a live Rust↔Java parity group is required, C02 may add
`texture-animation` to `tools/parity/run.py` with
`tools/parity/texture_animation_run.py`, `texture_animation_review.py` and
`crates/beta-viewer/examples/texture_animation_probe.rs`; otherwise the Rust
fixture tests above are the accepted comparison and the card says so.

## Follow-up packages (separate cards/worktrees, not accepted here)

Each package must be opened as its own card with its own C/A/C split and its
own worktree; none may edit another package's files.

### PRESENT-002 — particles (`xw`, `dn`, EntityFX subclasses)

- Native: `xw` = EntityFX (`(Lfd;DDDDDD)V`, `w_()V`, `a(Lnw;FFFFFF)V`,
  `c()I`, fields `b..k` texture/age/scale/rgb), `dn` = EffectRenderer
  (`(Lfd;Lji;)V`, `a(Lxw;)V`, `a()V`, `a(Lsn;F)V`, `b(Lsn;F)V`,
  `a(IIIII)V` block-destroy spawn), 15 subclasses of `xw`.
- Oracle plan: `ParticleOracle.java` with a minimal `fd` world stub
  (Unsafe-allocated subclass returning air/no collisions, as in the worldgen
  oracle), seeded `xw.s` static Random injected by reflection, three pinned
  types (must include `qm` block-digging spawned by `dn.a(IIIII)`, plus two
  6-arg motion types such as `mu` smoke and one more). Capture raw float bits,
  age/max-age/texture index/scale/rgb per frame and the block-destroy spawn
  count/initial states.
- Rust: `crates/beta-core/src/particles.rs` (state/physics) and
  `crates/beta-viewer/src/particle_render.rs` (billboards).
- Limits: no pixel-level particle rendering parity; no particles beyond the
  pinned types.

### PRESENT-003 — sound/music event selection (`yo`, `hr`, `bh`, `kv`)

- Native: `yo` = SoundManager (`a(Lkv;)V`, `a(String,FFFFF)V` streaming,
  `b(String,FFFFF)V` sound, `a(Lls;F)V` listener, `a(String,File)V` family),
  `hr` = SoundPool (`bh a(String,File)`, `bh a(String)`, `bh a()`),
  `bh` = SoundPoolEntry (`a:String`, `b:URL`), `kv` = GameSettings
  (`a` music volume, `b` sound volume).
- Oracle plan: SoundPool name normalization (`sound/mob/pig/say1.ogg` →
  `sound.mob.pig.say`) and seeded entry selection; optional recording
  `SoundSystem` stub (Unsafe-allocated subclass) to capture
  `newSource/setPitch/setVolume/play` arguments. No audio device and no
  playback comparison.
- Rust: `crates/beta-viewer/src/sound_events.rs` (event → resolved name,
  volume, pitch, random selection); no mixer.
- Limits: sound files are outside the pinned JAR and not hash-pinned; actual
  audio output, mixing, streaming and distance attenuation are unverified.

### PRESENT-004 — HUD details (`uq`)

- Native: `uq` = GuiIngame, already audited for hotbar/hearts/crosshair;
  extend to vignette (`/misc/vignette.png`), pumpkin blur
  (`/misc/pumpkinblur.png`), chat overlay, debug overlay, record overlay.
- Rust: `crates/beta-viewer/src/hud.rs` additions.
- Oracle: resource hashes/dimensions plus bytecode-derived layout; geometry
  tests. No full-screen pixel parity.

### PRESENT-005 — container screens (`gq`, `hp`, plus pause/options)

- Native: `id` = GuiContainer (`(Ldw;)V`, `a(IIF)V`, `a(F)V`), `gq` =
  GuiDispenser (`(Lix;Laz;)V`, `gui/trap.png`), `hp` = GuiChest
  (`(Llw;Llw;)V`, `gui/container.png`), `ue`/`ov`/`oo` already covered by
  INVENTORY-UI-001 (class hashes pinned there).
- Rust: `crates/beta-viewer/src/dispenser_screen.rs`, integration of the
  existing `chest_view.rs`, and (as a separate card) pause/options screens.
- Oracle: inventory-ui-style class/resource bytecode audit + slot layout
  fixture. No click semantics beyond the supported core models.

## Acceptance boundaries

This card accepts only the P1 texture-animation slice: native frame oracle,
Rust frame math for the six pinned classes, and the mip-0 atlas update.
It does not accept particles, sound/music, HUD details, container screens,
menus/settings, chat, or any pixel-level visual parity. No source world or
save is modified.

## Limitations

- The Math.random replay requires reflection and `--add-opens`; it is an
  oracle protocol, not a claim about native gameplay randomness.
- Animated textures tick per rendered frame in the native client, so frame
  counts depend on render rate; the fixture pins frames, not wall time.
- Only the classes present in the pinned client JAR are covered; no server JAR
  and no sound assets are used.
- The viewer still supports a bounded set of blocks and item IDs; texture
  animation does not extend that set.
- Visual smoke may be blocked by the pinned-world integrity guard; that is a
  documented skip, not a pass.

## Queue note

`PRESENT-001` is not in `docs/tasks/queue.json` at the time of this draft. The
coordinator owns the queue and must add the card entry (and any package
entries) when committing it.
