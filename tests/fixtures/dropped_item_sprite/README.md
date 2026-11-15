# Native dropped-item sprite geometry

`native.tsv` records the original pinned Beta 1.7.3 `bb.a(hl,...)` rendering
method for flint item 318. The renderer, dropped-item entity, and superclass
come from the pinned client JAR. Recording stubs replace OpenGL/tessellator,
camera holder `th`, texture manager `ji`, and input stack `iz`; the stack stub
supplies the already-established native GUI/items tile 6. The oracle records
the original renderer's atlas bind, GL calls, ordered positions/UVs and draw
boundary. It does not rasterize, apply the GL matrix stack, or sample texture
pixels.

The camera holder field names/types and renderer behavior are checked against
the pinned classes; the native `th` constructor is deliberately not run because
it bootstraps the entire block registry and fails without a live game world.
The fixture is reproduced twice with
`python3 tools/oracle/drop_sprite_corpus.py`; `--write` refreshes it after both
captures match. `tools/oracle/src/DropSpriteOracle.java` records class hashes
for original classes and rejects a different client JAR.
