# POPULATE-001 native provenance

Reference: original Beta 1.7.3 client JAR
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
(`.local/minecraft/client-b1.7.3.jar`). No JAR, decompiled source, or game
resource is stored in Git. Java source/API level is 8 (`javac --release 8` on the
available JDK 17); the original bytecode runs unmodified on the available JVM.

## What is called

`PopulateOracle` invokes the real `yf.a(cl,int,int)` (normal) and
`jd.a(cl,int,int)` (hell) from the pinned JAR by reflection. Before any call it
verifies the JAR SHA-256, the SHA-256 of every native `.class` used, and each
class code source. The world is an `Unsafe.allocateInstance` subclass of `fd`
(never the `fd` constructor, never a saved world); `cl` is a stub. The block
registry `uu`, `lm`, `kd`, `fv`, `xv`, `xa` and the feature classes are the real
JAR classes.

The base chunk for each case is generated natively first (terrain pass, surface
pass, cave pass, `lm.c()`), exactly like the accepted WORLDGEN-001 oracle, and
is embedded in `input.tsv`. The full run regenerates it and refuses to continue
unless blocks, metadata, height, biome IDs and raw climate bits match the input.
Neighbors are empty `lm` chunks: `(cx+1,cz)` and `(cx,cz+1)` are pre-loaded
before population and every other requested chunk is materialized empty on
demand and cached. Population is a single `a(cl,int,int)` call with a traced
`java.util.Random` installed in the provider's `j` field.

## Feature interception

`yf`/`jd` are defined by a child-first loader from the verified JAR bytes, so
their `new dj(...)`, `new er()`, ... resolve to shadow classes of the same names.
Each shadow is a small `pg` subclass that records the constructor arguments,
delegates `a(fd,Random,int,int,int)` to a real JAR feature instance loaded by a
second loader, and records the boolean result. The native feature logic is not
copied or modified. `shadow_classes` in the audit lists the eleven intercepted
classes: `dj er ms fl ap kt be ir wx fx xo`.

## World stub

The stub records every `cl.b(int,int)`/`cl.c(int,int)` request. `neighbor` rows
give, in first-access order, the chunk offset `(dx,dz)` from the center, the
origin (`center`, `loaded` for the two pre-loaded neighbors, `created` for
chunks materialized empty on demand), and the total access count for that
chunk. The order is fixed by the native call sequence, never by hash order.

## Output format (`native.tsv`)

First row: `populate-tsv\t1`. Then, per input case in input order:

```
case        <id> <seed> <cx> <cz> <kind>
base        <id> <blocks_sha> <metadata_sha> <height_sha>
neighbor    <id> <seq> <dx> <dz> <center|loaded|created> <access_count>
feature     <id> <seq> <class> <ctor-args> <x> <y> <z> <0|1>
callers     <id> <count> <caller-class>...
rng         <id> <first-index> <rec>...                    (up to 16)
cell        <id> <first-seq> <x,y,z,before_id:before_meta,after_id:after_meta>...  (up to 8)
marker      <id> <seq> <entity|tile> <class> <coords...>
chunk_sha256 <id> <blocks_sha> <metadata_sha> <height_sha> <combined_sha>
```

`rng` records have the form `<kind>:<bound>:<value>:<caller-index>`; kind is
`I` nextInt, `B` nextInt(bound), `L` nextLong, `D` nextDouble, `F` nextFloat,
`Z` nextBoolean; bound is `-` when absent; int/long/boolean values are canonical
decimals and double/float values are raw IEEE-754 bits in lowercase hex. The
`callers` table is per case and interns the class that made each draw (the first
frame outside `java.util.Random`/the oracle), so `A01` must attribute draws to
the same native feature identifiers. `cell` rows are in native write order
(overridden `fd.c(int,int,int,int)` and `fd.a(int,int,int,int,int)`), including
writes into neighbor chunks. `marker` records new tile entities (integer
coordinates) and entities (raw f64 bit coordinates); the corpus contains none
because no dungeon succeeds with empty neighbors (see limitations). Groups keep
`first-index`/`first-seq` so a missing, extra, or reordered row is detectable.
`chunk_sha256` is over the center chunk: blocks, metadata, height, and their
concatenation.

## Audit (`native.audit`, stderr)

One `POPULATE_NATIVE_AUDIT\t1` line with JAR SHA, code source, all class SHAs,
shadow class list, `world_constructors=0`, `synthetic_fd_ctor_calls=0`,
`save_access=false`, `save_api_calls=0`, invocation counts (chunk/block reads,
writes, feature attempts/successes per class, RNG draws, cells, markers,
constructors, base pipeline, population), the suppressed bootstrap bytes/hash,
and the output SHA-256. `code_source` is normalized to
`<configured-original-jar>` in the saved audit so the fixture is path
independent; the live check still requires the configured JAR.

## Limits

- Only the center chunk is pre-generated; neighbors are empty. No dungeon can
  find a natural cave opening in this setup, so no chest/spawner marker appears
  in this corpus. The marker format and parser are implemented and guarded.
- One population call per case on a synthetic single-chunk neighborhood; no
  world save, streaming, mob spawning, ticking, lighting pass, or NBT payload.
- The `callers` labels are Java class names from the native stack; they are part
  of the frozen protocol, not an implementation detail.
