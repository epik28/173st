# DIMENSIONS-003-C01 native Nether corpus provenance

- Reference: pinned Beta 1.7.3 client `client-b1.7.3.jar`, SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375 bytes. No server JAR, world or save is read or written.
- Oracle: `tools/oracle/src/DimensionsNetherOracle.java` (Java 8 source level),
  running the real `wd` (WorldProviderHell), `hd`/`kd` biome manager and `qn`
  (HellRandomLevelSource) on a synthetic `fd` subclass allocated with Unsafe:
  no fd constructor runs, the `wt` save stub is never touched.
- Matrix: 6 seeds `0, 1, -1, -9223372036854775808, 9223372036854775807, 12345` x
  5 chunks `(0,0), (-1,0), (0,-1), (-1,-1), (7,-3)` =
  30 chunk rows. The oracle accepts at most 25 chunk rows
  per JVM invocation, so the capture is batched as 25 + 5 plus one `wd` facts
  document. Every document runs twice; the two JVM outputs must be byte-identical.
- Per chunk: `lm.b` block ids, `lm.e.a` metadata (nibbles; must be zero),
  `lm.h` height, id histogram and raw f64 bits of `qn.o` (425), `qn.p/q/r` (256).
- Height: `qn.b(II)` itself leaves `lm.h` zero (bytecode fact, pinned as
  `height_getchunk` SHA); the oracle then calls the native `lm.b()` heightmap pass
  and captures the resulting `lm.h` as `height`. No formula is rewritten.
- The `wd` document pins dimension `g`, `wd.b()` -> `qn`, biome manager `hd`,
  `kd.l` name, `f()`, `a(JF)` f32 bits, `b(FF)` fog f64 bits, `e()` colors and `c()`.
- Encoding: f64 as 16 lowercase hex digits of raw bits, f32 as 8, booleans as
  `true`/`false`; ASCII TSV with LF and a final LF.
- Documents: [{"kind": "chunks", "rows": 25}, {"kind": "chunks", "rows": 5}, {"kind": "wd", "rows": 0}]
  pinned in `summary.json` together with every file SHA-256.
