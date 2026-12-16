# REDSTONE-RENDER-002-C01 provenance

Native Beta 1.7.3 Tessellator capture for redstone-related block states in
explicit neighbour scenes. Reference client JAR:
`client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
(only read; never copied into Git).

## Files

- `input.tsv` -- authoritative scene list: `name`, rendered block ID,
  metadata and the exact neighbour cells (`SIDE=id:metadata`, sides
  `N,E,S,W,U,D`; an omitted side is air). The rendered block sits at
  `(0, 64, 0)`; every scene states its floor explicitly (`D=1:0` = stone).
- `native.tsv` -- raw `nw.g` Tessellator words from
  `tools/oracle/src/RedstoneRender002Oracle.java`: a header with the pinned
  JAR and class SHA-256 values, the registry bootstrap payload, the input
  hash, the invocation path, one `case` record per scene and 8 hex words per
  vertex.
- `audit.json` -- machine-readable pins: schema, JAR/class hashes, input and
  native hashes, the two independent run hashes, counts, per-case vertex
  counts, world-call audit, oracle/stub source hashes, `repeatable`.

A separate source file from `RedstoneRenderOracle.java` is intentional: the
accepted REDSTONE-RENDER-001 corpus audit pins that file's SHA-256
(`oracle_source_sha256`), so editing it would change the accepted v1 fixture.
The v1 corpus and its oracle are untouched.

## Capture

```bash
python3 tools/oracle/redstone_render_corpus.py --v2 --live --write
```

The tool compiles the oracle against the pinned JAR, runs it twice in fresh
JVM processes (`-XX:-UsePerfData -Xmx512m`, OpenJDK 17) and writes the fixture
only when both runs are byte-identical. `python3
tools/oracle/redstone_render_corpus.py --v2` re-checks the committed files
offline.

## Coverage

- wire `55`: all 16 soft masks (wire neighbours), all 16 masks of opaque
  (stone) neighbours, mixed wire/stone masks, facing and non-facing repeaters,
  glass, and metadata colours;
- lever `69` and button `77`: metadata `0..6` plus one opaque neighbour on
  each of the six sides for `1..6`;
- repeater `93/94`: metadata `0..15` (direction and delay) plus opaque side
  neighbours;
- piston `33/29`: metadata `0..5,8..13` plus opaque neighbours on every side
  for three orientations; piston head `34/36` metadata `0..5` and head
  culling; chest `54` metadata `0..3` in isolation.

## Limitations

- Single block at one origin in a synthetic `xp` proxy; no native World or
  Chunk is loaded, no GL draw/flush happens.
- Brightness is the fixed proxy value `1.0`; world light, weather and
  redstone dynamics are not modelled.
- Chest culling against opaque neighbours is not pinned: the native chest
  renderer changes the UVs of the remaining faces when its front/side faces
  are culled, so chest stays at its accepted isolation model.
- Geometry and vertex attributes only; no GPU or pixel parity.
- Only the pinned client JAR, Linux/amd64 and JDK 17 were used.
