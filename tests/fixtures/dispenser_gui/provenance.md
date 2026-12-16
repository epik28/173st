# Dispenser GUI native fixtures (PRESENT-010-C01)

Native capture of the original Beta 1.7.3 dispenser screen `gq` and
container `sh`, driven by `tools/oracle/src/DispenserGuiOracle.java`.
The oracle constructs the real `sh` over a real `ix` player inventory and
a real `az` dispenser tile, the real `gq` over the same objects, and runs
the real `dw.a(IIZLgs)` click and `dw.a(Lgs)` close bytecode. The player is
an `Unsafe`-allocated `gs` stub whose drop callback is recorded; no window,
GL context, `Minecraft` instance or world is created.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).
No server JAR, world or save is read or written.

## slots.tsv

45 rows from the reflected `dw.e` list of the real `sh` container
(`gp.a` index, `gp.b` x, `gp.c` y): 9 dispenser slots at `(62+18c,17+18r)`,
27 player main slots at `(8+18c,84+18r)` and 9 hotbar slots at
`(8+18c,142)`. The verifier recomputes every row from the pinned
constructor constants and rejects any row that differs from either the
live oracle or that formula.

## layout.tsv

Screen row is a reflected runtime value: `gq 176x166 allow_user_input=0`
(`gq` inherits the `da` default `f`). Draw and title rows are
bytecode-derived, not executed: `gq` blits `gui/trap.png` at
`(0,0,176,166)`; titles `Dispenser` `(60,6)` (constant) and `Inventory`
`(8,72)` (`i - 96 + 2` from `ix.c()`). Nothing is drawn: there is no
container text renderer in the viewer.

## behavior.tsv

Ten scenarios over the real container and inventory. Each row records
the cursor (`ix.i()`), the 9 dispenser stacks, the 36 player stacks and
the recorded `gs.a(iz)` drops. `close_drop` proves the native close
policy: `dw.a(gs)` drops the cursor into the world and clears it. The
viewer replaces that with a no-loss return to the inventory.

## Provenance hashes

```text
jar                       af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
oracle source             1f1493a73b5b3746ca627f77ec6d3849851393ac2d5e776d7b40cba6eb1c7e62
oracle stdout             3a7651bf7a104321c85db05dd231e372e7d8249c6b98b59edfc724e441fc948a
slots document            cf23b8314b035ef1dae51eb936ee961b9252e73e0cc00148fabfe45648c9acf5
layout document           e543b67c0371ffc42f87d18acc70a7673e819ba1c8f95c06ad91eac1ab07aad2
behavior document         425d34b2b6f6290387faf6a12b59c71f505a8b9948e68ebe79c15732eb38bc75
```

## Resources

```text
gui/trap.png  sha256 077b435683913d75da8e9df777b3ac7b007509b61155f6789d57f229b25bf64a  2121 bytes  256x256  bit_depth 8  color_type 3
```

## Not claimed

- No pixel parity: texture content, blending and the hover highlight are not
  compared. Titles are pinned anchors only and are not rendered.
- No dispenser firing parity and no world tile entity: the 9 slots are the
  in-memory `dispenser_items` side table of the redstone runtime.
- `sh.b(gs)` is pinned by bytecode only: the real distance check needs a
  world, which this headless oracle does not create.
- Only the pinned client JAR is used; no server JAR and no sound assets.
