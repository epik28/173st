# PRESENT-004 — HUD details: vignette and pumpkin blur (Beta 1.7.3)

## Goal

Open the next bounded presentation package after PRESENT-001 (texture
animation, accepted): pin the native full-screen HUD overlays that are
resource- and geometry-driven, model their layout/state in Rust, and draw
them in the viewer.

Only the P4a slice is accepted by this card: the `uq.a(FZII)V` facts for
`/misc/vignette.png` and `/misc/pumpkinblur.png`, the vignette brightness
state, the full-screen quad geometry and the draw gates. Chat, debug, record,
portal, damage-tint and item-name overlays are follow-up slices; no
full-screen pixel parity is claimed.

## Sources and scope

- Reference client: `../.local/minecraft/client-b1.7.3.jar`, read-only,
  SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375. No server JAR is used.
- Parent card: `docs/tasks/PRESENT-001.md`, follow-up section
  `PRESENT-004 — HUD details (uq)`.
- Obfuscated class names and bytecode are authoritative. MCP-style names in
  this card (`GuiIngame`, `Gui`, `ScaledResolution`, `GameSettings`,
  `EntityRenderer`, `Tessellator`) are provisional descriptions and must be
  confirmed by the pinned bytecode in C01.
- Parent assumptions corrected by the pinned JAR (all verified with `javap`
  for this draft):
  - `uq.a(FZII)V` contains every HUD overlay: vignette, pumpkin blur, portal,
    hotbar/crosshair, hearts/armor/air, item name, damage tint, debug,
    record and chat. There is no achievement overlay in the HUD:
    `oz extends da` is the achievements screen, `ep`/`ny` the achievement
    list/entry, and `uq` draws no achievement toast.
  - Pumpkin blur is gated by the **helmet** slot (`ix.d(3)`), not by the held
    item. The compared item id is `uu.bb.bn` (runtime value 86;
    `fc extends uu`). `!kv.A` (hide-GUI) is checked first.
  - Vignette is gated by `Minecraft.u()`, which reads `kv.j:Z` (fancy
    graphics; native default `true`), and uses the multiply-style blend
    `glBlendFunc(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)` = `(0, 769)`, not alpha
    blending.
  - The vignette state `uq.c:F` is updated once per rendered frame, not per
    game tick, so the native ramp is frame-rate dependent.
  - `hud::gui_scale` (`crates/beta-viewer/src/hud.rs:515`) caps the scale at
    4, while native `qq` has no such cap (the automatic setting is 1000).
    This is an existing divergence discovered while preparing this card;
    A02 corrects it against the native formula.
- Do not copy JAR entries, PNG assets, decompiled sources or the user's world
  into Git. Fixtures contain hashes and numeric traces only.

## Current Rust support (inventory for this card)

| Area | Present today | Absent |
| --- | --- | --- |
| HUD base | hotbar frame/selection, hearts + hurt flash/low-health jitter, armor icons, air bubbles, crosshair, hotbar item stacks/counts/durability, GUI/icon/font atlases (`hud.rs`, `heart_animation.rs`, `armor_hud.rs`; draw path `main.rs` 6309-6358 and 6904-6940) | vignette, pumpkin blur, portal overlay, chat overlay, debug overlay, record overlay, item-name popup, damage tint |
| Overlay resources | `gui/gui.png`, `gui/icons.png`, `font/default.png`, inventory/items/crafting/furnace atlases | `misc/vignette.png`, `misc/pumpkinblur.png` |
| Overlay state | heart animation tick state (`HeartAnimation`) | vignette brightness `uq.c`, chat line ages, record countdown, debug line state |

No Rust symbol named `Vignette`, `PumpkinBlur`, `ChatOverlay` or `DebugOverlay`
exists in `crates/` today.

Related accepted work that this card must not reopen: HUD-001 (hotbar,
hearts, crosshair audit), HOTBAR-ITEMS-001, HEALTH-001 (heart animation),
MENU-PARITY-001 (`qq`/`ub`/`kv`/`sj` pins). The fixtures
`tests/fixtures/hud/audit.json`, `tests/fixtures/heart_hud/math.tsv`,
`tests/fixtures/hotbar/audit.json`, `tools/oracle/hud_audit.py` and
`tests/python/test_hud_audit.py` are read-only for this card.

## Native symbols (pinned JAR)

### `uq` (GuiIngame), `public class uq extends ub`

```text
public void a(float, boolean, int, int);      (FZII)V   HUD render
private void a(int, int);                     (II)V     pumpkin blur
private void a(float, int, int);              (FII)V    vignette
private void b(float, int, int);              (FII)V    portal overlay
private void a(int, int, int, float);         (IIIF)V   hotbar item name
public void a();                             ()V       HUD tick (message ages, countdowns)
public void b();                             ()V       clear chat messages
public void a(java.lang.String);              (Ljava/lang/String;)V  add chat message
public void b(java.lang.String);              (Ljava/lang/String;)V  record "Now playing"
public void c(java.lang.String);              (Ljava/lang/String;)V  localized chat
public float b;   float c;   private int h;   private int j;   private boolean l;
public java.lang.String a;   private java.lang.String i;
private java.util.List e;     private java.util.Random f;
```

Draw order inside `a(FZII)V` (bytecode offsets):

```text
 69.. 91  if Minecraft.u() (= kv.j) -> vignette a(FII)
110..147  if !kv.A && ix.d(3) != null && iz.c == uu.bb.bn -> pumpkin a(II)
150..200  portal overlay b(FII) when interpolated dc.B/dc.C > 0
210..302  hotbar frame and selection
305..359  crosshair
368..943  hearts, armor, air bubbles
954..1021 item-name popup per hotbar slot a(IIIF)
1032..1132 damage/sleep tint
1135..1645 debug overlay (kv.B)
1648..1791 record overlay (j > 0)
1794..2083 chat overlay
```

### `ub` (Gui helpers)

```text
protected void a(int, int, int, int);          (IIII)V   horizontal line
protected void b(int, int, int, int);          (IIII)V   vertical line
protected void a(int, int, int, int, int);     (IIIII)V  filled rect with color
protected void a(int, int, int, int, int, int);(IIIIII)V textured rect
public void a(sj, java.lang.String, int, int, int); (Lsj;Ljava/lang/String;III)V
public void b(sj, java.lang.String, int, int, int); (Lsj;Ljava/lang/String;III)V
public void b(int, int, int, int, int, int);   (IIIIII)V
```

`sj.a(String,III)` draws the +1,+1 shadow first and then delegates to
`sj.b(String,III)`; the debug overlay calls `ub.b(sj,...)` which delegates to
`sj.a`. The chat overlay calls `sj.a` directly; the record overlay calls
`sj.b` directly.

### `qq`, `kv`, `sn`, `px`

```text
qq: public qq(kv, int, int);  (Lkv;II)V
    public double a, b;  public int c;
    public int a();  public int b();
    scale loop: c=1; while (c < i && d/(c+1) >= 320 && e/(c+1) >= 240) c++;
                i = kv.I or 1000 when kv.I == 0; d/e = display width/height
                a = d/c (double); b = e/c (double); then d = ceil(a); e = ceil(b)

kv: public boolean j;  // fancy graphics, native default true
    public boolean A;  // hide GUI, native default false
    public boolean B;  // debug overlay, native default false

sn: public float a(float);  (F)F  // Entity brightness used by dc.a(F)F at the HUD call site

px: public void a(float, long);  (FJ)V
    506: invokevirtual #376  // Method uq.a:(FZII)V
```

### Resources

```text
misc/vignette.png
  sha256 528f3ccada4e3f79a6d1517778f18cf3028b6368ff81c4f51c1596b52058db71
  24157 bytes, 256x256, bit depth 8, color type 6 (RGBA)
  zip: deflated, 23133 compressed bytes, CRC-32 3b1bd1fe

misc/pumpkinblur.png
  sha256 621a23795ed4749886bf74f7b5a6cd63a7a8911bad9db72f267ca011e116ce0c
  42123 bytes, 256x256, bit depth 8, color type 6 (RGBA)
  zip: deflated, 40940 compressed bytes, CRC-32 71dd2f56
```

Both are requested as `%blur%/misc/...png`: `ji.b(String)` reaches the loader
that recognizes the `%blur%` prefix, strips its 6 chars, loads `/misc/...png`,
sets `ji.k = true` while loading and therefore selects `GL_LINEAR` min/mag
filtering (`9729`) instead of the GUI nearest filter. They are not mipmapped.

### Pinned class SHA-256 (P4a required set)

```text
uq        b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12
ub        b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670
qq        10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1
kv        fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102
Minecraft db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3
px        18055a199b913c956e5f816be5195fd86814927a93299b3ca1b913d6070c90fa
sn        b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be
nw        2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33
uu        caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845
ix        03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009
iz        3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6
```

Follow-up slices additionally need:

```text
sj        c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3
gc        35d5e39395ad3da748c32df4a14c90705bebcb105ca9541b4bfad9258ed508b6
sw        d1bb3334dacb8b64498b70eb48ed03b4d755b6c0119de957f6da125f475cd5fd
dc        87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493
```

## Contract

- The native source of truth is the pinned `uq` bytecode. No overlay formula
  is rewritten in Java.
- Both overlays bind their texture and emit one Tessellator quad at `z=-90`
  in logical GUI coordinates, in this exact order:
  `(0,height,u0,v1)`, `(width,height,u1,v1)`, `(width,0,u1,v0)`,
  `(0,0,u0,v0)` with `(u0,v0,u1,v1) = (0,0,1,1)`. The quad is drawn under the
  GUI scale and clipped to the viewport, so the visible extent is the whole
  viewport for every tested resolution.
- Pumpkin blur: blend `(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA)` = `(770,771)`,
  color `(1,1,1,1)`, depth test off, depth mask off.
- Vignette: blend `(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)` = `(0,769)`, color
  `(c,c,c,1)`, depth test off, depth mask off.
- Vignette state, exactly one update per rendered frame:
  `target = 1.0 - brightness` in f32; `if target < 0 target = 0`;
  `if target > 1 target = 1`; `diff = target - c` in **f32**;
  `c = (f32)((double)c + (double)diff * 0.01d)`. NaN brightness propagates
  (both native comparisons are false for NaN); the Rust model must not add a
  clamp the native code does not perform.
- Rust geometry is expressed in the existing 28-byte HUD-cube vertex layout
  (`position: Float32x2`, `uv: Float32x2`, `tint: Float32x3`) so A02 can draw
  through the existing shader entries without changing `shader.wgsl`.
- No full-screen pixel parity is claimed. The only native comparison for
  layout is the bytecode-derived viewport table; the vignette ramp is a
  bytecode-derived arithmetic pin, not a native execution.

## Work cards

### PRESENT-004-C01 — native HUD overlay audit and fixtures (Codex)

Scope: pinned-JAR audit of the two full-screen overlays and of their resources;
no Rust files.

Oracle/verifier files (Codex ownership):

- `tools/oracle/hud_overlay_audit.py` (new);
- `tests/python/test_hud_overlay_audit.py` (new);
- `tests/fixtures/hud_overlay/{audit.json,layout.tsv,vignette.tsv,provenance.md}`;
- `docs/tasks/status/codex.json`, `docs/handoffs/codex.md` only for role status.

Scenarios (all mandatory):

- Resources: both PNGs verified for SHA-256, byte length, 256x256 dimensions,
  bit depth 8, color type 6, zip method 8, compressed size and CRC-32.
- Classes: every P4a class hash above, plus `SourceFile` attributes and the
  `uq extends ub` header.
- Bytecode evidence: the `uq` render method descriptor `(FZII)V`; the two
  private method headers/descriptors; the `/misc/vignette.png` and
  `/misc/pumpkinblur.png` string loads; the f32/f64 vignette instruction order
  (`fsub`, `fcmpg`/`fcmpl` clamps, `f2d`, `fsub`, `f2d`, `0.01d`, `dmul`,
  `dadd`, `d2f`); the `(0,769)` and `(770,771)` blend calls; the four quad
  corners with `-90.0d`; the `kv.A`/`ix.d(3)`/`iz.c`/`uu.bb.bn` pumpkin gate;
  the `Minecraft.u()` -> `kv.j` vignette gate; the `px.a(FJ)V` offset-506 call
  site; the `qq` 320x240 scale loop.
- Layout table: `layout.tsv`, viewports
  `(320,240) (854,480) (1280,720) (1281,721) (1920,1080) (2560,1440)`,
  overlays `pumpkin_blur` and `vignette`, four native corners each:
  6 x 2 x 4 = 48 rows. The verifier recomputes the `qq` scale and the logical
  dimensions from the pinned loop and rejects any row that differs.
- Vignette table: `vignette.tsv`, initial state plus 20 ticks with brightness
  sequence `0.0 x8, 0.5 x4, 1.0 x4, 0.25 x4`, f32 values written as 8
  lowercase hex digits of raw bits: 21 rows.

Capture formats (`tests/fixtures/hud_overlay/`):

```text
layout.tsv
#HUD_OVERLAY_LAYOUT 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#qq_scale: c=1; while c<1000 and w/(c+1)>=320 and h/(c+1)>=240: c++
#row viewport_w viewport_h scale overlay corner lx ly u v px py
854	480	2	pumpkin_blur	0	0	240	0	1	0	480
854	480	2	pumpkin_blur	1	427	240	1	1	854	480
854	480	2	pumpkin_blur	2	427	0	1	0	854	0
854	480	2	pumpkin_blur	3	0	0	0	0	0	0
...

vignette.tsv
#HUD_VIGNETTE 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#provenance bytecode-derived from uq.a(FII)V instruction order (fsub, fcmpg/fcmpl clamps,
#  f2d/fsub/f2d/dmul/dadd/d2f with 0.01d); NOT a native execution
#row tick brightness_bits c_bits
0	00000000	00000000
1	00000000	3c23d70a
...
```

`audit.json`: schema version; JAR SHA/size/source; class hashes above with
`SourceFile`; resource records; call site; overlay records (method, descriptor,
resource string, stripped path, gate, clamp, smoothing, blend, color, quad
corners); draw-order offsets; scenario lists; row counts; verifier command.
No JVM execution is part of C01: there is no GL-free entry point for the
private overlay methods, so no native numeric overlay capture exists.

The verifier must: verify JAR/class/resource hashes; run `javap -p -s -c` with a
bounded timeout and require the exact evidence snippets; parse `layout.tsv`
and `vignette.tsv` strictly (header magic/version, column count, canonical
ints, 8-hex raw bits, duplicate-key rejection, exact viewport/overlay/corner
sets); recompute `qq` scale/logical size, corners and UVs; recompute the
vignette ramp from the pinned instruction order; compare `audit.json`; reject
malformed or mutated fixtures; never read or write the user's world.

Runner group: **none**. No live Java/Rust parity group is added: the private
native methods call `GL11` and the render engine, and the parent card excludes
full-screen pixel parity. The Rust/native comparison for this slice is the
bytecode audit plus the derived layout table.

Acceptance commands:

```text
python3 tools/oracle/hud_overlay_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_hud_overlay_audit -v
```

Mutation tests required: wrong JAR hash/size; altered vignette or pumpkin
resource hash/bytes/dimensions/bit depth/color type/CRC; wrong class hash;
missing class or member; altered bytecode evidence; malformed TSV header;
missing/extra/duplicate corner row; wrong scale or logical size; wrong UV;
wrong corner order; mutated vignette raw bits; non-canonical integer/hex;
fixture schema mismatch.

### PRESENT-004-A01 — Rust overlay geometry and vignette state (Rust executor)

Files owned: `crates/beta-viewer/src/hud_overlay.rs` (new),
`crates/beta-viewer/src/lib.rs` (one `pub mod hud_overlay;` line), own
status/handoff. `hud.rs`, `main.rs` and every accepted module stay untouched.

Requirements:

- `#[repr(C)] pub struct OverlayVertex { position: [f32;2], uv: [f32;2],
  tint: [f32;3] }` with `bytemuck::Pod`/`Zeroable`; size 28, offsets 0/8/16
  (test with `std::mem::size_of`/`offset_of`).
- `pub struct Vignette { level: f32 }` with `new()`/`level()`;
  `tick(&mut self, brightness: f32) -> f32` implementing the exact f32/f64
  order from the contract; `tint() -> [f32;3]`.
- `Vignette::vertices(width, height) -> [OverlayVertex; 6]` and
  `pumpkin_blur_vertices(width, height) -> [OverlayVertex; 6]`: full-viewport
  clip quad `(-1,1)..(1,-1)` with UV `(0,0)` top-left, `(1,1)` bottom-right,
  tint `(c,c,c)` / `(1,1,1)`. Zero viewport sizes are accepted and produce
  finite vertices.
- `pumpkin_blur_visible(hide_gui: bool, helmet_item: Option<u16>,
  pumpkin_item: u16) -> bool` mirroring the native gate.
- Tests: `vignette.tsv` rows compared as raw bits (a mutated row must fail);
  an implementation using double subtraction for `diff` must fail at least
  one pinned row; clamp cases `brightness = -1.0`, `2.0`; NaN propagation is
  documented and asserted; corner/UV coverage and tint tests; gate truth
  table. No new dependency version.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --lib hud_overlay
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
```

### PRESENT-004-A02 — viewer overlay resources and draw path (Rust executor)

Files owned: `crates/beta-viewer/src/hud.rs`,
`crates/beta-viewer/src/main.rs`, own status/handoff. Depends on C01 (hashes)
and A01 (module).

Requirements:

- `hud.rs`: add `OVERLAY_TEXTURE_DIMENSIONS = (256,256)`,
  `VIGNETTE_SHA256`, `PUMPKINBLUR_SHA256` and
  `load_overlay_atlases(&Path) -> Result<(RgbaImage,RgbaImage)>`, reusing the
  existing verified in-memory JAR extraction; a wrong JAR/resource/dimension
  is an error. No resource bytes are written to disk.
- `hud.rs`: remove the `scale < 4` cap from `gui_scale` so it matches `qq`
  (auto = 1000); keep the integer 320x240 loop. Add a scale matrix test
  including `(1920,1080)=4`, `(2560,1440)=6`, `(3840,2160)=9` and a
  cross-check against `crate::menu::Layout::with_gui_scale(w,h,0)` for every
  layout.tsv viewport. Existing HUD-001 assertions must stay unchanged and
  its audit fixtures are not edited.
- `main.rs`: load the two textures at startup; create a linear-filtered
  sampler and bind groups (native blur textures are `GL_LINEAR`); draw the
  overlays inside the existing `show_hud` branch **before** the hotbar:
  vignette with a dedicated pipeline using the existing
  `vs_hud_cube`/`fs_hud_cube` entries and blend
  `color: {Zero, OneMinusSrc, Add}`, `alpha: {Zero, One, Add}`; pumpkin blur
  through the existing `hud_cube_pipeline` (`ALPHA_BLENDING`). No
  `shader.wgsl` change. One 12-vertex buffer is enough.
- State: `Vignette` field in the app, ticked once per rendered frame when the
  HUD is drawn, with brightness from `sample_brightness(block_light,
  sky_light, sky_subtraction, 0, light_dimension)` at the camera block. This
  is a bounded approximation of `sn.a(F)F` (eye interpolation and native
  world-light rules are not claimed); document it.
- Gates: vignette always on (native `kv.j` default is true; the viewer has no
  graphics setting). `hide_gui = false` (native default). Pumpkin helmet from
  `fall_health.slots[3]` item id. The viewer armor model only accepts armor
  ids 298..=317, so a pumpkin helmet is not representable today: the branch
  is implemented and unit-tested but cannot trigger until a later
  armor-model card. This must be stated in the handoff and not claimed as a
  visible capability.
- Guarded smoke only if the pinned-world integrity guard permits; record the
  screenshot mean/SHA and inspect it. Not a pixel-parity claim.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
python3 tools/check.py
```

### PRESENT-004-C02 — integration and acceptance (Codex)

Review the exact C01/A01/A02 commits, run the audit verifier, the Rust tests
and `python3 tools/check.py`, and a guarded Xvfb viewer smoke only if the
pinned-world integrity guard permits. Confirm that `hud_audit.py`,
`tests/fixtures/hud`, `tests/fixtures/heart_hud`, `tests/fixtures/hotbar` and
the accepted HUD modules' behavior are unchanged except the bounded
`gui_scale` cap fix, that no dependency version changed, and that no JAR
entry or PNG was committed. Record pass/fail/skip/error honestly, update
progress/roadmap/estimate only if the visible capability changed, and state
that no chat/debug/record/portal parity or pixel parity is claimed here.

Acceptance commands:

```text
python3 tools/oracle/hud_overlay_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_hud_overlay_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
python3 tools/check.py
git diff --check
```

## Ownership and worktrees

| Card | Role | Branch | Worktree | Depends on |
| --- | --- | --- | --- | --- |
| PRESENT-004-C01 | Codex | `agents/present004-c01` | `/home/andrew/173st/present004-c01` | PRESENT-001 accepted |
| PRESENT-004-A01 | Rust executor | `agents/present004-a01` | `/home/andrew/173st/present004-a01` | C01 |
| PRESENT-004-A02 | Rust executor | `agents/present004-a02` | `/home/andrew/173st/present004-a02` | C01, A01 |
| PRESENT-004-C02 | Codex | `codex/verification` | `/home/andrew/173st/codex` | A01, A02 |

Each role edits only its own worktree and its own status/handoff. No worktree
may edit another package's files; `hud.rs`/`main.rs` belong only to A02 and
`hud_overlay.rs`/`lib.rs` only to A01.

## Follow-up slices (not accepted here)

Each needs its own card and worktree; the native facts below are pinned now so
the next audit does not repeat them.

### P4b — chat and record overlays

- Chat state: `uq.e: List<sw>`, `sw.a: String`, `sw.b: int` (age);
  `uq.a()V` increments every age, `uq.b()V` clears, `uq.a(String)V` wraps at
  320 px and caps at 50 lines.
- Render (offsets 1794..2083): 10 lines, or 20 plus full alpha when
  `Minecraft.r instanceof gc`; `translate(0, height-48, 0)`; fade
  `alpha = clamp((1 - age/200) * 10, 0, 1)^2 * 255`; row `x=2`, `y=-9*i`;
  black background `(2, y-1, 2+320, y+8, (alpha/2)<<24)` via `ub.a(IIIII)`;
  text `sj.a(msg, 2, y, 0xFFFFFF | alpha<<24)` (shadow variant).
- Record (offsets 1648..1791): `uq.i: String`, `uq.j: int` countdown from 60,
  `uq.l: boolean` rainbow; `alpha = clamp((int)((j - partial) * 256 / 20),
  0, 255)`; centered `(width/2, height-48)`, `y=-4`; color
  `Color.HSBtoRGB(f/50, 0.7, 0.6) & 0xFFFFFF` or white; `sj.b` (no shadow).
- Files (future): `tools/oracle/chat_overlay_audit.py`,
  `tests/fixtures/chat_overlay/*`, `crates/beta-viewer/src/chat_overlay.rs`,
  later `main.rs` integration.

### P4c — debug (F3) overlay

- Gate `kv.B:Z`; offsets 1135..1645. Lines at x=2, y=2,12,22,32,42:
  `"Minecraft Beta 1.7.3 (" + Minecraft.K + ")"`, `Minecraft.o()`,
  `Minecraft.p()`, `Minecraft.r()`, `Minecraft.q()`; right-aligned memory
  lines at `y=2,12`; `x:/y:/z:/f:` at `y=64,72,80,88`; colors `0xFFFFFF` and
  `0xE0E0E0`; shadow variants.
- Files (future): `crates/beta-viewer/src/debug_overlay.rs` plus an audit
  extension; needs runtime values that the viewer does not all expose yet.

### P4d — portal, damage tint, item-name popup

- Portal `b(FII)V` (offsets 1293..1429): terrain texture of `uu.bf`,
  `f' = f<1 ? f*f*f*0.8+0.2 : f`, normal alpha blend, `dc.B/dc.C` interpolation.
- Damage/sleep tint (1032..1132): `dc.P() > 0`, `alpha = 220 * clamp(...)`,
  color `(alpha<<24) | 1052704`, full-screen rect.
- Item-name popup `a(IIIF)V` (1430..1521, call 1015): per hotbar slot,
  `RenderItem` (`bb`) draws the stack and its name with a scale animation.
- Files (future): `player_overlay.rs` or `hud_overlay.rs` extension; needs
  player state that the viewer models only partially.

### Not HUD

- Achievements are `oz extends da` (screen) with `ep`/`ny` (list/entry);
  they are not drawn by `uq` and need a separate GUI card.

## Acceptance boundaries

This card accepts only the P4a slice: the native overlay/resource audit, the
Rust overlay geometry and vignette state module, and the viewer draw path with
linear-filtered overlay textures. It does not accept chat, debug, record,
portal, damage-tint or item-name overlays, the achievements screen, or any
pixel-level visual parity. No source world or save is modified.

## Limitations

- No full-screen pixel parity: texture content, filtering, blend order in
  linear/sRGB output, and depth interactions are not compared pixel by pixel.
- The vignette ramp has no native numeric capture (the private method requires
  GL); `vignette.tsv` is bytecode-derived arithmetic, explicitly not an oracle
  execution.
- The brightness input is approximated by the camera block's existing light
  sample; native `sn.a(F)F` eye interpolation, bounding-box rule and minimum
  brightness are not claimed.
- Pumpkin blur cannot trigger today because the viewer armor model rejects
  non-armor helmet items; the path is tested but dormant.
- Vignette uses the native default fancy-graphics gate with no viewer setting;
  hide-GUI is fixed false.
- Chat/debug/record/portal overlays and the achievements screen are out of
  scope. Font and chat state remain bounded by a later card.
- Only the pinned client JAR is used; no server JAR and no sound assets.
- The viewer still supports a bounded set of blocks and item ids; this card
  does not extend it.

## Queue note

`PRESENT-004` is not in `docs/tasks/queue.json` at the time of this draft.
The coordinator owns the queue and must add the card entry and the four
package entries (`PRESENT-004-C01`, `PRESENT-004-A01`, `PRESENT-004-A02`,
`PRESENT-004-C02`) when committing it.
