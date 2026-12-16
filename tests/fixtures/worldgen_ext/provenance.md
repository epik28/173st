# WORLDGEN-EXT-001 native fixture provenance

Reference: unmodified `client-b1.7.3.jar`, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
No JAR, decompilation, saved world or native resource is stored in Git. Both
oracle sources are Java 8 source/API level and call only classes loaded from
that JAR (reflection for every native call). Noise formulas are not ported to
Java; no `fd` constructor and no save/NBT API is used. The synthetic `fd`
subclass is Unsafe-allocated and overrides `s()` and `a()`; `fd.v` holds a `cl`
stub, never the native chunk generator, so `lm.c()` cannot recurse into chunk
generation.

## Sources

- `tools/oracle/src/WorldGenOracle.java` is reused **unchanged**. Its SHA-256 is
  pinned by the WORLDGEN-001 fixture, and this task requires the old fixtures
  and the `worldgen` group to stay unchanged, so extending that file would
  invalidate the accepted pin.
- `tools/oracle/src/WorldGenExtOracle.java` (new) contains the LargeBiomes
  capture and the Flat determination. It reuses the WORLDGEN-001 helper classes
  (`World`, `Stub`, strict input parser, reflection helpers and digest
  functions) from the same default package.

## LargeBiomes pipeline (per case)

1. `xa.a(1)` -> `ay` LargeBiomes world type; set on synthetic `fd.t`.
2. `ei(0,"memory")` in-memory save handler (no disk access).
3. `xv(fd)` climate manager; reads `fd.s()` for the seeded `ug` octaves.
4. `ay.b()` -> `jd(world, world.s())` overworld chunk provider and its `uf`
   octaves / `sq` cave generator. `jd` is the native provider reached through
   the LargeBiomes world type, not a port.
5. `xv.a(kd[],sx,sz,16,16)` and `xv.a(double[],sx,sz,16,16)`, `sx=16*cx`,
   `sz=16*cz`.
6. `Random j.setSeed(cx*341873128712 + cz*132897987541)` (what `jd.b` does).
7. `jd.a(cx,cz,byte[32768],kd[],double[])` terrain, then
   `jd.a(cx,cz,byte[32768],kd[])` surface.
8. `fv.a(cl,fd,cx,cz,byte[])` through the real `sq` instance from `jd.u`.
9. `new lm(fd,byte[],cx,cz)` + `lm.c()` height map and column bookkeeping.

Native `jd` samples a 3x3 horizontal grid for `g/h` and 3x33x3 for `d/e/f`
(the pinned JAR's LargeBiomes provider), hence the ext field widths 144 and
4752 hex characters; this is captured, not assumed.

## Flat determination (javap on the pinned JAR)

`javap -p -c -cp client-b1.7.3.jar xa` shows `xa.a(int)`:

- `-1` -> `new wd`, `0` -> `new rh`, `1` -> `new ay`, any other value ->
  `aconst_null`/`areturn` (so `xa.a(2)` is absent).

`javap -p -c ... wd` shows `wd.b()` -> `new qn`, and `qn` is
`HellRandomLevelSource`; `wd` is the dimension `-1` (Nether) world type.
`javap -p -c ... ay` -> `jd` (`RandomLevelSource`) and
`javap -p -c ... xa` -> `yf` (`RandomLevelSource`) for `rh`.

Conclusion: **Beta 1.7.3 has no Flat world type or flat chunk provider.** The
`qn`/`wd` pair mentioned in earlier recon is the Nether, not Flat. The create
world menu exposes no world-type selector and `en_US.lang` contains no flat /
large-biomes / world-type entry. `flat.tsv` records this determination and the
`qn` class pin; `WorldGenExtOracle ... flat` re-verifies the world-type mapping
at runtime and exits 3 with the same unsupported declaration (no stdout).

## TSV framing

All documents are LF-terminated ASCII, at most 8 MiB and 100000 rows; case IDs
are `[A-Za-z0-9_.:-]{1,96}` and unique. Native rows are emitted only after the
complete input has been parsed; any malformed, extra, reordered or mutated row
aborts before stdout.

`input.tsv`:

```text
WORLDGEN_EXT_INPUT<TAB>1<TAB>large
id<TAB>seed<TAB>cx<TAB>cz
```

Same IDs, seeds and chunks as WORLDGEN-001. Canonical signed decimals.

`native.tsv`:

```text
WORLDGEN_EXT_NATIVE<TAB>1<TAB><JAR SHA><TAB>large<TAB>ay<TAB>jd<TAB>cases=30<TAB>rows=180
```

followed by exactly six ordered rows per case, in the WORLDGEN-001 column
format:

1. `id<TAB>seed<TAB>cx<TAB>cz<TAB>block_ids<TAB>metadata<TAB>height<TAB>biome_ids<TAB>temp<TAB>rain<TAB>mix<TAB>sha256`
2.-6. `id<TAB>noise<TAB>label<TAB>raw_bits<TAB>sha256`, labels `g,h,d,e,f`.

Hex is lowercase. `blocks` is `lm.b` (32768 bytes), `metadata` is the packed
`wi.a` nibble array (`lm.e.a`, 16384 bytes), `height` is `lm.h` (256 bytes),
`biome_ids` is `kd.r` per column `z*16+x`; `kd.n` names are in the native
audit. Climate arrays are raw big-endian IEEE-754 bits of `xv.a/b/c`. Noise
arrays are the native `jd.g/jd.h` and `jd.d/jd.e/jd.f`.

`sha256` on the chunk row is over the concatenation of blocks, metadata,
height, biome IDs, temperature bits, rainfall bits, mixing bits, `g`, `h`,
`d`, `e`, `f` (each f64 big-endian). The audit on stderr carries
`WORLDGEN_ARRAY_SHA` rows for all 12 arrays and `WORLDGEN_BIOME_NAMES` rows.

`flat.tsv`:

```text
WORLDGEN_EXT_FLAT<TAB>1<TAB><JAR SHA><TAB>supported=false
WORLD_TYPE<TAB>-1<TAB>wd<TAB>xa.a(-1)<TAB>nether
WORLD_TYPE<TAB>0<TAB>rh<TAB>xa.a(0)<TAB>normal
WORLD_TYPE<TAB>1<TAB>ay<TAB>xa.a(1)<TAB>large_biomes
WORLD_TYPE<TAB>2<TAB>-<TAB>xa.a(2)<TAB>absent
PROVIDER<TAB>-1<TAB>wd<TAB>qn<TAB>wd.b()
PROVIDER<TAB>0<TAB>rh<TAB>yf<TAB>xa.b()
PROVIDER<TAB>1<TAB>ay<TAB>jd<TAB>ay.b()
CLASS_SHA256<TAB>qn<TAB><sha256>
```

## Case set and pins

Seeds `0, 1, -1, -(1<<63), (1<<63)-1, 12345`; chunks
`(0,0), (-1,0), (0,-1), (-1,-1), (7,-3)` - 30 cases, 180 native rows.
`summary.json` pins the JAR, both oracle sources, class SHA-256 values,
input/native/repeat/audit hashes, invocation-count constants and the capture
preimage order.

`python3 tools/oracle/worldgen_corpus.py --ext --write` was used once with the
pinned JAR; two independent JVM runs were byte-identical before the fixture was
written. `python3 tools/oracle/worldgen_corpus.py --ext` rechecks the corpus
offline; `--ext --live` repeats the native capture and the Flat determination.
