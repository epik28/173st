# PRESENT-005 — container screens: chest (`hp`) (Beta 1.7.3)

## Goal

Open the next bounded presentation package after PRESENT-004 (HUD overlays):
pin the native container-screen geometry shared by `id`/`da`, and integrate the
already isolated chest adapter (`hp`) into the viewer.

Only the chest slice is accepted by this card: the native container audit, the
chest layout/runtime correction, the chest screen vertices and the viewer
routing. The dispenser GUI (`gq`) and the pause/options screens (`oz`, `co`)
are follow-up packages with their own cards and worktrees; their native facts
are recorded here only so the next audit does not repeat them.

## Sources and scope

- Reference client: `../.local/minecraft/client-b1.7.3.jar`, read-only,
  SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375. No server JAR is used.
- Parent card: `docs/tasks/PRESENT-001.md`, follow-up section
  `PRESENT-005 — container screens`.
- Obfuscated class names and bytecode are authoritative. MCP-style names in
  this card (`GuiContainer`, `GuiChest`, `GuiDispenser`, `ContainerChest`,
  `GuiScreen`, `GuiIngameMenu`, `GuiOptions`, `GuiButton`) are provisional
  descriptions and must be confirmed by the pinned bytecode in C01.
- Chest contents are handled **in memory only**. The viewer chunk model keeps
  blocks/data/light/height-map and discards chunk `TileEntities`; only
  `level.dat` `TileEntities` are loaded by `beta_core::world`. This card does
  not change world loading, saving or the source world.
- Do not copy JAR entries, PNG assets, decompiled sources or the user's world
  into Git. Fixtures contain hashes and numeric traces only.

## Current Rust support (inventory for this card)

| Area | Present today | Absent |
| --- | --- | --- |
| Shared container host | inventory (`inventory_screen.rs`), crafting table (`crafting_table_screen.rs`), furnace (`furnace_screen.rs`) routed through `main.rs`; player-slot click helper `click_inventory_slot` | a container-neutral screen host; all three screens are hard-coded in `main.rs` |
| Chest | `chest_view.rs` (layout, `ChestView` over `chest_nbt`/`chest_session`/`chest_transfer`), unit-tested through `crates/beta-viewer/tests/chest_view.rs` | not declared in `main.rs`/`lib.rs`; no runtime, no rendering, no input routing, no cursor-return/close policy |
| Chest native oracles | `chest_nbt_native_check.py`, `chest_session_native_check.py`, `chest_transfer_native_check.py` (single chest, accepted) | a fixture pinning `hp`/`cd`/`lw` GUI geometry and `/gui/container.png` |
| Dispenser | `beta_core::redstone_dispenser` and the redstone runtime keep a 9-slot `dispenser_items` side table; `dispenser_activate` reports handled | `dispenser_screen.rs`, `/gui/trap.png` atlas, GUI routing; the redstone click path does not open a screen |
| Pause/options | main menu and world list (`menu.rs` `Page::{MainMenu,WorldList}`) | in-game pause (`oz`), options (`co`), settings buttons; Escape currently releases capture instead of opening pause |
| Container text/overlay | item icons, counts and durability in the player inventory | container titles, hover highlight, tooltips, dark gradient behind container panels |

Native container screens are `id` subclasses. The existing `inventory_screen.rs`
layout is pinned by INVENTORY-UI-001; `furnace_screen.rs` and
`crafting_table_screen.rs` are present in the viewer, but their panel classes
(`ov`, `oo`) do not appear in a committed native fixture. This card must not
reopen those.

Related work: INVENTORY-UI-001, INVENTORY-INTERACTION-001, MENU-PARITY-001,
HUD-001, SURVIVAL-001 (furnace), CRAFTS-001. Fixtures
`tests/fixtures/inventory_ui/**`, `inventory_interaction/**`,
`menu_parity/**`, `furnace/**`, `hud/**` are read-only for this card.

## Native symbols (pinned JAR)

### `id` (GuiContainer), `public abstract class id extends da`

```text
public abstract class id extends da
public id(dw);                       (Ldw;)V
public void b();                     ()V
public void a(int, int, float);       (IIF)V
protected abstract void a(float);     (F)V
private void a(gp);                  (Lgp;)V
private gp a(int, int);              (II)Lgp;
private boolean a(gp, int, int);      (Lgp;II)Z
protected void a(int, int, int);      (III)V
protected void b(int, int, int);      (III)V
protected void a(char, int);          (CI)V
public void h();                     ()V
public boolean c();                  ()Z    // false: containers do not pause
public void a();                     ()V
protected int a;                     // xSize
protected int i;                     // ySize
public dw j;                         // container
```

Bytecode facts:

- constructor sets `a = 176`, `i = 166`.
- `a(IIF)` computes `x = (c - a) / 2`, `y = (d - i) / 2` with Java integer
  division, calls `i()` (background), then `a(F)` (panel).
- `a(gp,II)` hitbox is `[slot.b - 1, slot.b + 17) x [slot.c - 1, slot.c + 17)`,
  i.e. 18x18 at a `-1` offset, not the 16x16 slot rect.
- the hovered slot is filled with `0x80FFFFFF`.
- `a(III)` dispatches `ob.a(windowId, slot, button, shift, player)`; a click
  outside the panel becomes slot `-999`; no slot is `-1`; shift is
  `Keyboard.isKeyDown(42) || Keyboard.isKeyDown(54)`.
- `a(CI)` closes the container on key `1` (Escape) or `kv.r.b` (inventory key)
  through `dc.r()`.

### `hp` (GuiChest) and `cd` (ContainerChest)

```text
public class hp extends id
public hp(lw, lw);                   (Llw;Llw;)V
protected void k();                  ()V
protected void a(float);             (F)V
private lw l;                        // first arg: player inventory
private lw m;                        // second arg: chest
private int n;                       // rows = chest.a() / 9

public class cd extends dw
public cd(lw, lw);                   (Llw;Llw;)V
public boolean b(gs);                (Lgs;)Z
public iz a(int);                    (I)Liz;
```

Bytecode facts:

- `n = chest.a() / 9`; `i = (222 - 108) + n*18 = 114 + n*18`; `xSize` stays
  176; `f` (allowUserInput) is set false.
- for a 27-slot single chest `n = 3`, `ySize = 168`.
- `a(F)` blits `/gui/container.png` twice:
  `b(x, y, 0, 0, 176, n*18+17)` and
  `b(x, y+n*18+17, 0, 126, 176, 96)`.
  For `n=3`: upper `(0,0,176,71)`, lower `(0,126,176,96)` at `(x,y+71)`.
  The drawn height is 167 while centering uses `ySize = 168` (native quirk).
- `k()` draws the chest title (`m.c()`, native `Chest`) at `(8,6)` and the
  player title (`l.c()`, native `Inventory`) at `(8, ySize-96+2)`; for `n=3`
  the second anchor is `(8,74)`.
- `cd` adds chest slots `0..26` at `(8+18*col, 18+18*row)`, player main slots
  `27..53` at `(8+18*col, 85+18*row)` and hotbar slots `54..62` at
  `(8+18*col, 143)`; slot indices equal container indices.

### `gq` (GuiDispenser) and `sh` (ContainerDispenser) — follow-up F01

```text
public class gq extends id
public gq(ix, az);                   (Lix;Laz;)V
protected void k();                  ()V
protected void a(float);             (F)V

public class sh extends dw
public sh(lw, az);                   (Llw;Laz;)V
public boolean b(gs);                (Lgs;)Z
```

Bytecode facts: panel stays `176x166`; `a(F)` blits `/gui/trap.png` at
`(x,y)` with UV `(0,0,176,166)`; `k()` draws `"Dispenser"` at `(60,6)` and
`"Inventory"` at `(8,72)`; `sh` has 45 slots: dispenser `0..8` at
`(62+18*col, 17+18*row)`, player main `9..35` at `(8+18*col, 84+18*row)`,
hotbar `36..44` at `(8+18*col, 142)`.

### `da` (GuiScreen), `oz` (pause), `co` (options) — follow-up F02

```text
public class da extends ub
public da();
public void a(int, int, float);       (IIF)V
protected void a(char, int);          (CI)V
protected void a(int, int, int);      (III)V
protected void b(int, int, int);      (III)V
public void a(net.minecraft.client.Minecraft, int, int);
public void a(int);                  (I)V
public void b(int);                  (I)V
public boolean c();                  ()Z    // true: pause game
public int c;  public int d;  protected java.util.List e;  public boolean f;

public class oz extends da
public oz();
public void b();                     ()V
protected void a(ke);                (Lke;)V
public void a();                     ()V
public void a(int, int, float);       (IIF)V

public class co extends da
public co(da, kv);                   (Lda;Lkv;)V
public void b();                     ()V
protected void a(ke);                (Lke;)V
public void a(int, int, float);       (IIF)V
```

Bytecode facts (provisional for F02, not accepted here):

- `Minecraft.k()` on Escape with no screen calls `Minecraft.i()`, which opens
  `oz` (`new oz; Minecraft.a(Lda;)`).
- `da.a(int)` with a loaded world fills the screen with a vertical gradient
  `0xC0101010` -> `0xD0101010`; without a world it tiles
  `/gui/background.png` in 32-px quads with color `0x404040`.
- `oz.b()` buttons (200x20 unless noted), for logical width `w` and height `h`:
  id 1 `"Save and quit to title"` at `(w/2-100, h/4+104)`;
  id 4 `"Back to game"` at `(w/2-100, h/4+8)`;
  id 0 `"Options..."` at `(w/2-100, h/4+80)`;
  id 5 achievements 98x20 at `(w/2-100, h/4+32)`;
  id 6 stats 98x20 at `(w/2+2, h/4+32)`.
  In multiplayer id 1 is `"Disconnect"`. The list is drawn in that order.
- `oz.a(IIF)` increments a render counter, draws `"Game menu"` centered at
  `(w/2, 40)` in white, and draws `"Saving level.."` at `(8, h-16)` when
  `!world.a(counter) || counter < 20` (exact `fd.a(I)Z` bytecode condition at
  `fd` offset 896), with
  `fade = sin((counter%10 + partial)/10 * 2π)*0.2 + 0.8` and
  `channel = (int)(255*fade)`.
- `co.b()` places five setting buttons (`MUSIC`, `SOUND`, `INVERT_MOUSE`,
  `SENSITIVITY`, `DIFFICULTY`; ids are `ht` ordinals 0,1,2,3,9) 150x20 at
  `(w/2-155+(k%2)*160, h/6+24*(k>>1))`, then `"Video Settings..."` id 101 at
  `(w/2-100, h/6+108)`, `"Controls..."` id 100 at `(w/2-100, h/6+132)` and
  `"Done"` id 200 at `(w/2-100, h/6+168)`. `co.a(IIF)` draws `"Options"`
  centered at `(w/2,20)`.

### Resources

```text
gui/container.png  sha256 8840838eec59d15bf96a7b26f77e07dc865ca4b392a68c391e7c95ed45cb060a
                   2795 bytes, 256x256
gui/trap.png       sha256 077b435683913d75da8e9df777b3ac7b007509b61155f6789d57f229b25bf64a
                   2121 bytes, 256x256
gui/background.png already pinned by MENU-PARITY-001 (416becee..., 1011 bytes, 16x16)
gui/gui.png        already pinned by MENU-PARITY-001 (e223bea0..., 14210 bytes, 256x256)
gui/inventory.png  already pinned by INVENTORY-UI-001 (53dd5bde..., 2761 bytes, 256x256)
gui/items.png      already pinned by INVENTORY-UI-001 (545699e0..., 21381 bytes, 256x256)
```

### Pinned class SHA-256

```text
id    934c3e5664d2113ab02b57ff73560bac66ff65fd5620f3754db69cffbe72792c
da    55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890
hp    173c1dbaeca5f3dde05d3faa50777aa9b3dfb81995b03a65270729bdf588773d
gq    29ab76f63967d6bc841a2cdc300d89ce1d30e5f9f8a2d0c4b2609623b7dddf64
cd    099532f1c3e400537e2207712db1d68ca7491af28fe5ec99882b4db9f1cbe610
sh    47d00202581e8c7754d79c201e9ef4c364ff2a9bc3f067d1b2902d697b987489
lw    ef9be2c86ddf931dfe3754f25178902588513688442605b6a178418e8fd10a11
dw    6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47
gp    1c5ab56b12dc83efc81c2fb058bc28bff1b10e64e4435ba1a31f3e3ce756d7c3
js    e824c6eb1748ec11aca5cd5db7f252b847c504fd68495b7b47100454cf5b1353
az    9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5
ix    03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009
gs    52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202
ke    579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9
ht    9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d
oz    cc8f7789e10db045a9760df75705b342f5c52dc93c30b82d8734da3b8b67ca7e
co    fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf
ub    b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670
Minecraft db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3
```

## Contract (first slice)

- The native oracle constructs the original `cd`, `sh`, `hp` and `gq`
  objects from the pinned JAR by reflection and reads their fields/slot list.
  No native formula is rewritten in Java.
- Slots are exact: chest container 63 rows, dispenser container 45 rows,
  including the player main/hotbar rows at their container-specific y offsets.
  Screen dimensions are exact: `hp 176x168` for 3 rows, `gq 176x166`.
- `layout.tsv` records only bytecode-derived facts (panel UVs, title anchors);
  `slots.tsv` records only runtime-reflected facts. They are separate files so
  a derivation cannot be mistaken for a native execution.
- The Rust chest layout must match every `slots.tsv` chest row at scale 1 and
  the `layout.tsv` draw/title rows. Hit testing is the native 18x18 box
  (`[-1,+17)` GUI pixels), scaled by the integer GUI scale.
- The viewer draws only the 27 chest slots plus the 36 player slots (63
  bounded slots), with the existing supported item IDs. No double chest, no
  large chest, no item extensions beyond what `chest_nbt` preserves.
- Chest state is in memory: an empty chest compound is created per position,
  edited through the accepted `ChestView` adapters, and retained in a bounded
  runtime. Nothing is read from or written to the world/save.
- Closing with a cursor follows the viewer no-loss policy: return the cursor
  to the player inventory; if that fails, keep the chest open and the cursor
  intact. Native drops the cursor into the world; that is explicitly not
  claimed.
- No native claim for titles rendered on screen, hover highlight, tooltips,
  outside-panel drop, or pixel parity. Titles are pinned as anchors but not
  drawn (no container text renderer exists).
- Opening a chest block in the pinned scene is not claimed: block 54 has no
  viewer mapping in the pinned registry, so a chest cannot be targeted or
  rendered today. The routing is implemented and tested at module level only;
  the handoff must state this dormancy.

## Work cards

### PRESENT-005-C01 — native container-screen audit and fixtures (Codex)

Scope: pinned-JAR audit of `hp`/`cd`/`lw` plus the shared `id`/`da` geometry;
pin the `gq`/`sh`/`trap.png` facts for F01. No Rust files.

Oracle/verifier files (Codex ownership):

- `tools/oracle/src/ContainerUiOracle.java` (new; reflection only, no GL);
- `tools/oracle/container_ui_audit.py` (new);
- `tests/python/test_container_ui_audit.py` (new);
- `tests/fixtures/container_ui/{slots.tsv,layout.tsv,audit.json,provenance.md}`;
- `docs/tasks/status/codex.json`, `docs/handoffs/codex.md` only for role status.

Native oracle scenarios (all mandatory, two runs byte-identical):

- verify the pinned JAR SHA/size before loading classes;
- Player stub `extends gs` (as `ChestClickOracle` does), `ix inv = new ix(null)`,
  `player.c = inv`, `inv.d = player`, `js chest = new js()`;
- `cd container = new cd(inv, chest)`; reflect `dw.e` and dump every
  `gp.a/b/c` -> 63 rows;
- `hp screen = new hp(inv, chest)`; reflect `hp.a/i/n/f` ->
  `176,168,3,false`;
- `az dispenser` allocated with `Unsafe.allocateInstance`; `sh` ->
  45 rows; `gq` -> `176,166`;
- suppress `uu` static-init stdout as the accepted chest oracles do; any
  `Target`/`LWJGL` class path is absent by design (no `Minecraft` instance).

Capture formats (`tests/fixtures/container_ui/`):

```text
slots.tsv
#CONTAINER_UI_SLOTS 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#row container slot x y
chest	0	8	18
...
chest	62	152	143
dispenser	0	62	17
...
dispenser	44	152	142

layout.tsv
#CONTAINER_UI_LAYOUT 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
#row screen xsize ysize rows allow_user_input
screen	hp	176	168	3	0
screen	gq	176	166	0	0
#row draw screen texture u v w h dx dy
draw	hp	gui/container.png	0	0	176	71	0	0
draw	hp	gui/container.png	0	126	176	96	0	71
draw	gq	gui/trap.png	0	0	176	166	0	0
#row title screen text x y source
title	hp	Chest	8	6	tile_name
title	hp	Inventory	8	74	player_name
title	gq	Dispenser	60	6	constant
title	gq	Inventory	8	72	player_name
```

`audit.json`: schema version; JAR SHA/size/source; resource records for
`gui/container.png` and `gui/trap.png`; class hashes above (id/da/gp may repeat
the INVENTORY-UI-001 values but must not edit that fixture); native method
descriptors (`id.<init>:(Ldw;)V`, `id.a:(IIF)V`, `id.a:(F)V`,
`id.a:(Lgp;)V`, `id.a:(Lgp;II)Z`, `id.a:(III)V`, `id.a:(CI)V`,
`hp.<init>:(Llw;Llw;)V`, `hp.a:(F)V`, `hp.k:()V`,
`gq.<init>:(Lix;Laz;)V`, `gq.a:(F)V`, `gq.k:()V`,
`cd.<init>:(Llw;Llw;)V`, `sh.<init>:(Llw;Laz;)V`, `dw.a:(Lgp;)V`,
`lw.a:()I`, `lw.c:()Ljava/lang/String;`,
`ub.b:(IIIIII)V`); bytecode evidence keys; behavior records; runtime oracle
command/rows/output hash; verifier command.

The verifier must: verify JAR/class/resource hashes; run `javap -p -s -c` with a
bounded timeout and require every pinned evidence snippet; compile and run the
oracle twice with a 60 s timeout and require byte-identical TSV; parse
`slots.tsv` and `layout.tsv` strictly (header magic/version, per-prefix column
count, canonical integers, duplicate-key rejection, exact 63 chest + 45
dispenser slot set, exact screen/draw/title set); recompute the slot formulas
from the pinned bytecode loops and reject any row that differs from both the
oracle and the formula; compare `audit.json`; reject malformed or mutated
fixtures; never read or write the user's world.

Runner group: **none**. No live Java/Rust parity group is added in this card;
the committed native TSV replayed by the Rust tests is the comparison. A
`container-ui` group becomes useful only in F01 when `gq` has a Rust probe.

Acceptance commands:

```text
python3 tools/oracle/container_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_container_ui_audit -v
```

Capture (C01 author only, after two identical live runs):

```text
python3 tools/oracle/container_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write
```

Mutation tests required: wrong JAR hash/size; wrong class hash; wrong
resource hash/bytes/dimensions; malformed TSV header; missing/extra/duplicate
slot row; swapped chest/dispenser player rows; wrong screen xSize/ySize/rows;
wrong draw UV or offset; wrong title anchor; altered bytecode evidence;
non-deterministic second run (mocked); missing JVM/javac (documented error, not
a false pass).

### PRESENT-005-A01 — chest layout and bounded runtime (Rust executor)

Files owned: `crates/beta-viewer/src/chest_view.rs`,
`crates/beta-viewer/src/chest_runtime.rs` (new),
`crates/beta-viewer/src/lib.rs` (`pub mod chest_view;` and
`pub mod chest_runtime;`),
`crates/beta-viewer/tests/chest_view.rs`,
`crates/beta-viewer/tests/chest_runtime.rs` (new), own status/handoff.
`main.rs`, `hud.rs` and every other module stay untouched.

`chest_view` moves into the library (it depends only on `beta_core`) so that
`chest_runtime` can return and commit a `ChestView` without duplicating the
cursor rules. `main.rs` keeps no `mod chest_view`; A02 imports it from
`beta_viewer`.

Required public API (A02 codes against this):

```text
chest_view:
  pub struct ChestLayout { pub panel: Rect, pub upper: Rect, pub lower: Rect,
                           pub slots: [Rect; 63], pub scale: u32 }
  pub fn layout(width: u32, height: u32, scale: u32) -> ChestLayout
  pub fn hit_test(layout: &ChestLayout, x: f32, y: f32) -> Option<usize>
  impl ChestView {
      pub fn return_cursor(&mut self, player: &mut Inventory) -> bool
      pub fn focus_lost(&mut self, player: &mut Inventory) -> bool
  }

chest_runtime:
  pub type ChestPos = [i32; 3];
  pub const MAX_CHESTS: usize = 8;
  pub enum ChestRuntimeError { Capacity, NotRegistered, InvalidSource(chest_nbt::ChestError) }
  pub fn empty_chest(pos: ChestPos) -> Tag
  impl ChestRuntime {
      pub fn ensure(&mut self, pos: ChestPos) -> Result<(), ChestRuntimeError>;
      pub fn open(&mut self, pos: ChestPos) -> Result<ChestView, ChestRuntimeError>;
      /// Stores the view's current tile; refuses while the view holds a cursor.
      pub fn commit(&mut self, pos: ChestPos, view: &ChestView) -> Result<(), ChestRuntimeError>;
      pub fn len(&self) -> usize;
      pub fn is_empty(&self) -> bool;
  }
```

Requirements:

- `chest_view.rs` keeps the native panel `176x168`, upper `176x71` at
  `(0,0)` and lower `176x96` at `(0,126)` texture UV, and the 63 slot rows from
  `slots.tsv`. `hit_test` uses the native 18x18 box with a `scale`-pixel
  margin. A 16x16 hitbox must fail the fixture test.
- `return_cursor` inserts the cursor into the player inventory and clears it
  only on success; `focus_lost` returns the cursor the same way and closes.
- `chest_runtime.rs` stores at most 8 chest compounds keyed by position.
  `ensure` creates `empty_chest(pos)` only when absent; a pristine (all-empty)
  chest may be evicted at capacity, otherwise the request fails atomically.
  `open` builds the view from a clone; `commit` replaces the stored tag.
  Unknown tile fields and item extensions survive a round trip.
- Tests: every `slots.tsv` chest row and the `layout.tsv` hp `screen`/`draw`
  rows (title rows stay audit-only until a text renderer exists); scales
  1/2/3; hitbox edge cases at `x-1`/`x+17`; hotbar/main index mapping;
  runtime capacity/eviction/round trip; `return_cursor` success/full;
  focus loss. A deliberately wrong ySize, pitch or hitbox must fail.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --test chest_view
cargo test --locked --offline -p beta-viewer --test chest_runtime
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
```

### PRESENT-005-A02 — chest screen and viewer routing (Rust executor)

Files owned: `crates/beta-viewer/src/chest_screen.rs` (new),
`crates/beta-viewer/src/hud.rs`, `crates/beta-viewer/src/main.rs`, own
status/handoff. Depends on C01 (fixture) and A01 (API).

Requirements:

- `hud.rs`: add `CONTAINER_SIZE = 2795`, `CONTAINER_SHA256` and
  `load_container_atlas(&Path)` with the existing verified in-memory JAR
  extraction; a wrong JAR/resource/size/dimension is an error. No PNG is
  written to disk. `trap.png` stays for F01.
- `chest_screen.rs`: panel vertices for the two `hp` blits; 63 slot stacks
  (27 from `ChestView::chest()`, 36 from the player inventory in container
  order); counts, durability and cursor through the existing
  `inventory_screen` helpers; unsupported identities are skipped, never
  substituted. No titles, hover fill or tooltips.
- `main.rs`: declare `chest_screen`; own `ChestScreen`/`ChestRuntime` fields;
  on right-click of block 54 (when it is ever targetable) release capture and
  open; include chest in the `inventory_open`/`show_hud`/gameplay-input
  guards; route left/right clicks through `hit_test` -> `ChestView::click`
  with shift from the sneak control; Escape/E close with cursor return and
  capture restore; focus loss returns the cursor, commits and closes. Commit
  the tile on close. Do not add a chest block model or registry entry.
- Tests: layout/draw fixture replay; 63-slot mapping; open/close/focus loss;
  cursor return success and full-inventory retention; counts/durability;
  unsupported item skip; no gameplay input while open; chest block routing is
  dormant because block 54 is unmapped (assert the guard, not a playthrough).
- Guarded Xvfb smoke only if the pinned-world integrity guard permits; record
  the screenshot mean/SHA and inspect it. Not a pixel-parity claim.

Acceptance commands:

```text
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
git diff --check
```

### PRESENT-005-C02 — integration and acceptance (Codex)

Review the exact C01/A01/A02 commits. Run the native audit, the fixture tests,
the three accepted chest native checks, the viewer tests and
`python3 tools/check.py`, plus a guarded Xvfb smoke only if the pinned-world
integrity guard permits it. Confirm that INVENTORY-UI-001, MENU-PARITY-001,
SURVIVAL-001 and the chest NBT/session/transfer oracles are unchanged, that no
dependency version changed, and that no JAR entry or PNG was committed.
Record pass/fail/skip/error honestly. The chest block is not targetable in the
pinned scene, so do not claim a visible capability or raise the completion
estimate; update progress/roadmap only with the honest dormant status.

Acceptance commands:

```text
python3 tools/oracle/container_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_container_ui_audit -v
python3 tools/oracle/chest_nbt_native_check.py
python3 tools/oracle/chest_session_native_check.py
python3 tools/oracle/chest_transfer_native_check.py
cargo test --locked --offline -p beta-core -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
git diff --check
python3 tools/check.py
```

## Ownership and worktrees

| Card | Role | Branch | Worktree | Depends on |
| --- | --- | --- | --- | --- |
| PRESENT-005-C01 | Codex | `agents/present005-c01` | `/home/andrew/173st/present005-c01` | accepted container/menu baseline |
| PRESENT-005-A01 | Rust executor | `agents/present005-a01` | `/home/andrew/173st/present005-a01` | C01 (fixture); scaffold may start before |
| PRESENT-005-A02 | Rust executor | `agents/present005-a02` | `/home/andrew/173st/present005-a02` | C01, A01 |
| PRESENT-005-C02 | Codex | `codex/verification` | `/home/andrew/173st/codex` | A01, A02 |

Each role edits only its own worktree and its own status/handoff. No worktree
may edit another package's files; `chest_view.rs`, `chest_runtime.rs` and
`lib.rs` belong only to A01; `chest_screen.rs`, `hud.rs` and `main.rs` belong
only to A02.

## Follow-up packages (not accepted here)

Each needs its own card and worktree; the native facts below are recorded so the
next audit does not repeat them.

### F01 — dispenser GUI (`gq`)

- Native: `gq extends id`, `gq(ix,az)`, `sh(lw,az)`, `/gui/trap.png`
  176x166, 45 slots (9 at `(62+18c,17+18r)`, player main at 84, hotbar at 142),
  titles `"Dispenser"` `(60,6)` and `"Inventory"` `(8,72)`.
- Rust: `crates/beta-viewer/src/dispenser_screen.rs`, trap atlas in `hud.rs`,
  routing on block 23 in `main.rs`.
- The redstone runtime already owns the 9-slot dispenser side table
  (`dispenser_items`/`set_dispenser_items`) and `dispenser_activate` reports
  handled. F01 must open the GUI instead of the current no-change redstone
  status without regressing REDSTONE-001; coordinate with that card.
- Limits: no dispenser firing parity, no world tile entity, no pixel parity.

### F02 — pause and options screens (`oz`, `co`)

- Native: `oz` (pause) and `co` (options) as above; `ke` buttons use
  `/gui/gui.png` and are already pinned by MENU-PARITY-001; background uses
  `/gui/background.png` or the `0xC0101010`/`0xD0101010` gradient.
- Rust: a new `pause_menu.rs` or `menu.rs` pages (`Pause`, `Options`), Escape
  opens pause when in game instead of releasing capture, button layout and the
  five settings rows, `Done` returns to pause.
- Limits: no video/controls/achievements/stats screens, no key rebinding, no
  sound, no full options parity. MENU-PARITY-001 fixtures stay read-only.

## Acceptance boundaries

This card accepts only the chest slice: the native container audit for
`hp`/`cd`/`lw` (with `gq`/`sh` rows pinned for F01), the chest layout/runtime
correction, the chest screen vertices and the viewer routing. It does not
accept dispenser GUI, pause/options, container titles/tooltips/hover, double
chests, world tile-entity I/O, outside-panel drops or any pixel-level visual
parity. No source world or save is modified.

## Limitations

- No pixel parity and no screenshot comparison; only numeric layout/slot
  fixtures.
- Bounded slots: one 27-slot single chest plus the 36 player slots. Double and
  large chests are unsupported by `chest_nbt` and out of scope.
- Chest contents are in memory only and are lost on exit. Chunk `TileEntities`
  are not retained by the viewer, so a real chest cannot be read or written.
- Block 54 is not in the viewer registry; a chest cannot be targeted or seen
  in the pinned scene. The routing is dormant and must be reported as such.
- The native drop-on-close and outside-panel drop are replaced by a no-loss
  viewer policy (return to inventory or keep the screen open).
- Container titles are pinned as anchors but not rendered; hover highlight,
  tooltips and the dark gradient behind the panel are not implemented.
- Only item IDs/limits already supported by `ItemStack` and the existing icon
  path are drawn.
- Shift-click while holding a cursor is rejected by the accepted `ChestView`
  adapter; that limit is unchanged.
- Escape/E close policy is bounded to the container path; the accepted
  inventory screen behavior is not reopened.
- Only the pinned client JAR is used; no server JAR and no sound assets.

## Queue note

`PRESENT-005` is not in `docs/tasks/queue.json` at the time of this draft.
The coordinator owns the queue and must add the card entry and the four
package entries (`PRESENT-005-C01`, `PRESENT-005-A01`, `PRESENT-005-A02`,
`PRESENT-005-C02`) when committing it.
