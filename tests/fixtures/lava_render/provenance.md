# LAVA-RENDER-001 C01 native source and geometry corpus

`native.tsv` was captured twice by `LavaOracle` against the pinned Beta 1.7.3
client JAR (`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`). The adapter directly calls
`cv.b(uu,int,int,int)` for 44 isolated synthetic lava scenes and
records the actual eight integer words written per vertex in original `nw.g`.
These rows are native output, not values computed by a Java reimplementation.

The primary matrix is the accepted water corpus shape with water IDs 8/9
replaced by lava 10/11: metadata 0..15 for both IDs plus 12
neighbour arrangements (cardinal source/flow/solid, diagonal lava, four sources,
lava above, and a falling column), for 1242 submitted vertices.
4 additional Nether-context scenes are recorded with dimension -1
(Nether lava sea at y=32, falling lava, ceiling at y=126/127, world bottom at
y=0) for 54 more vertices; `xp` exposes no dimension
accessor, so these rows pin the dimension and Nether coordinates rather than
dimension-dependent branching, which does not exist in `cv.b`. Both independent
JVM executions matched byte-for-byte; the output SHA-256 is recorded in
`audit.json`.

The synthetic `xp` proxy provides a tiny block/material/light environment. It
does not instantiate a native World or Chunk. The adapter does not call GL draw
or flush; it resets only the original Tessellator's private batch counters
between direct renderer calls so the native vertex words can be read without
submitting a frame. This corpus establishes renderer geometry and vertex
attributes only. It does not establish GPU blending, full-scene lava parity,
fluid simulation, lava movement, or light/particle behaviour.
