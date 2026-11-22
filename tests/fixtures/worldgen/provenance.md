# WORLDGEN-001 native fixture provenance

Reference: unmodified `client-b1.7.3.jar`, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
No JAR, decompilation, saved world or native resource is stored in Git. The
adapter `tools/oracle/src/WorldGenOracle.java` is Java 8 source/API level and
calls only classes loaded from that JAR (reflection for every native call).
Noise formulas are not ported to Java; no `fd` constructor and no save/NBT API
is used. The synthetic `fd` subclass is Unsafe-allocated and overrides `s()`
and `a()`; `fd.v` holds a `cl` stub, never the `yf` generator, so `lm.c()`
cannot recurse into chunk generation.

## Canonical pipeline (per case)

1. `xa.a(0)` → `rh` normal world type; set on synthetic `fd.t`.
2. `ei(0,"memory")` in-memory save handler (no disk access).
3. `xv(fd)` — climate manager; reads `fd.s()` three times for the seeded
   `ug` octaves (`seed*9871`, `seed*39811`, `seed*543321`; sizes 4/4/2).
4. `yf(fd,seed)` — chunk provider and its `uf` octaves / `sq` cave generator.
5. `xv.a(kd[],sx,sz,16,16)` and `xv.a(double[],sx,sz,16,16)`, where
   `sx=16*cx`, `sz=16*cz`.
6. `Random j.setSeed(cx*341873128712 + cz*132897987541)` (exactly what
   `yf.b(int,int)` does before generating a chunk).
7. `yf.a(cx,cz,byte[32768],kd[],double[])` — terrain pass.
8. `yf.a(cx,cz,byte[32768],kd[])` — surface pass.
9. `fv.a(cl,fd,cx,cz,byte[])` via the real `sq` instance from `yf.u`.
10. `new lm(fd,byte[],cx,cz)` + `lm.c()` — height map and column bookkeeping.

`lm.c()` runs before the stub stores the chunk, matching native `yf.b()`.

## TSV framing

All files are LF-terminated ASCII, at most 8 MiB and 100000 rows; case IDs are
`[A-Za-z0-9_.:-]{1,96}` and unique. Rows are emitted only after the complete
input has been parsed; any malformed, extra, reordered or mutated row aborts
before stdout.

`input.tsv`: `id<TAB>seed<TAB>cx<TAB>cz` — canonical signed decimals.

`native.tsv`: exactly six ordered rows per case:

1. `id<TAB>seed<TAB>cx<TAB>cz<TAB>block_ids_hex<TAB>metadata_hex<TAB>height_hex<TAB>biome_ids_hex<TAB>temp_hex<TAB>rain_hex<TAB>mix_hex<TAB>sha256`
2.–6. `id<TAB>noise<TAB>label<TAB>raw_bits_hex<TAB>sha256`, labels `g,h,d,e,f`.

Hex is lowercase. `blocks` is `lm.b` (32768 bytes → 65536 hex chars).
`metadata` is the packed `wi.a` nibble array `lm.e.a` (16384 bytes → 32768
hex chars; two 4-bit values per byte, even block index uses the low nibble).
`height` is `lm.h` (256 bytes). `biome_ids` is `kd.r` per column indexed
`z*16+x` (256 bytes); `kd.n` names are recorded in the native audit.
`temp/rain/mix` are raw big-endian IEEE-754 bits of `xv.a/b/c` (256 f64 each).
Noise arrays are the native `yf.g/yf.h` (25 f64 each) and `yf.d/yf.e/yf.f`
(425 f64 each) written by the real `uf` octaves.

`sha256` on the chunk row is computed over the concatenation of raw bytes in
this exact order: blocks, metadata, height, biome IDs, temperature bits,
rainfall bits, mixing bits, `g`, `h`, `d`, `e`, `f` (each f64 big-endian).
Each noise row carries the SHA-256 of its own raw array bytes. The audit on
stderr additionally carries `WORLDGEN_ARRAY_SHA` rows for all 12 arrays and
`WORLDGEN_BIOME_NAMES` rows with all 256 `kd.n` values per case.

## Case set

Seeds `0, 1, -1, -(1<<63), (1<<63)-1, 12345`, chunks
`(0,0), (-1,0), (0,-1), (-1,-1), (7,-3)` — 30 cases, 180 output rows.
`summary.json` pins the JAR, oracle source, class SHA-256 values, input/output
and audit hashes, invocation-count constants, and capture preimage order.

`python3 tools/oracle/worldgen_corpus.py --write` was used once with the pinned
JAR; two independent JVM runs were byte-identical before the fixture was
written. `python3 tools/oracle/worldgen_corpus.py` rechecks the pinned corpus
offline; `--live` repeats the native capture and compares it to the fixture.
