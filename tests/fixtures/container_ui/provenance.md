# Container UI native fixtures (PRESENT-005-C01)

Native capture of the original Beta 1.7.3 client container classes
`cd` (ContainerChest), `hp` (GuiChest), `sh` (ContainerDispenser) and
`gq` (GuiDispenser), driven by `tools/oracle/src/ContainerUiOracle.java`.
The oracle constructs the real `cd` over a real `ix` player inventory and a
real `js` chest tile entity, the real `hp` over the same objects, and the
real `sh`/`gq` over an `Unsafe`-allocated `az` dispenser; no slot formula is
re-implemented in Java. No window, GL context, `Minecraft` instance or world
is created.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).
No server JAR, world or save is read or written.

## slots.tsv

108 rows from the reflected `dw.e` list of the two real containers
(`gp.a` index, `gp.b` x, `gp.c` y): 63 chest rows and 45 dispenser rows.
Chest: 27 chest slots, 27 player main slots and 9 hotbar slots; the
constructor offset is `(rows-4)*18` with `rows=chest.a()/9=3`.
Dispenser: 9 dispenser slots, 27 player main slots and 9 hotbar slots.
The verifier recomputes every row from the pinned constructor constants and
rejects any row that disagrees with either the live oracle or that formula.

## layout.tsv

Screen rows are reflected runtime values: `hp 176x168 rows=3` and
`gq 176x166 rows=0` (gq has no chest-row field), both with
`allow_user_input=0` (`hp` sets `f=false`; `gq` inherits the `da` default).
Draw and title rows are bytecode-derived, not executed: `hp` blits
`gui/container.png` at `(0,0,176,71)` and `(0,126,176,96)` at `y=71`;
`gq` blits `gui/trap.png` at `(0,0,176,166)`. Titles: chest `Chest` `(8,6)`
from `js.c()`, `Inventory` `(8,74)` from `ix.c()`; dispenser `Dispenser`
`(60,6)` constant and `Inventory` `(8,72)` from `ix.c()`. Nothing is drawn:
there is no container text renderer in the viewer.

## Provenance hashes

```text
jar                       af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
oracle source             89d3a9cf4d2c26037d052987ad4e94ddfd9f36b088aa68abf6aeaf35cc50cad9
oracle stdout             1e2551b32413e67d4e30f2dd2ce561c0d18be49456e2c52145dc436c5a963477
slots document            d0cb838af25efe9aebc057d5e4e28ccf72ffa589867b7dee735cc8f0d8b5e88f
screen document           f40756c1ab7a900961372ffcc98a6aebb17b62aad9feb1bd51bf6d19c5aaed38
```

## Resources

```text
gui/container.png  sha256 8840838eec59d15bf96a7b26f77e07dc865ca4b392a68c391e7c95ed45cb060a  2795 bytes  256x256  bit_depth 8  color_type 6
gui/trap.png  sha256 077b435683913d75da8e9df777b3ac7b007509b61155f6789d57f229b25bf64a  2121 bytes  256x256  bit_depth 8  color_type 3
```

## Not claimed

- No pixel parity: texture content, blending and the hover highlight are not
  compared. Titles are pinned anchors only and are not rendered.
- Only a single 27-slot chest; double/large chests are out of scope.
- Chest contents are in memory only: the viewer discards chunk TileEntities.
- The dispenser rows are pinned for the F01 follow-up; no dispenser screen is
  implemented here.
- Pause/options screens (`oz`, `co`) are only pinned by class hash for F02.
- Only the pinned client JAR is used; no server JAR and no sound assets.
