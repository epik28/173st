# Texture-animation native frame fixture (PRESENT-001-C01)

Native capture of the original Beta 1.7.3 client classes `aw` (TextureFX base)
and its six subclasses `cg`, `if`, `hs`, `sd`, `vs`, `oh`, driven by
`tools/oracle/src/TextureAnimationOracle.java`. The oracle calls the real
`aw.a()V` frame math through reflection; no animation formula is re-implemented.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).

## Capture protocol

- One fresh instance per (type, seed), `sd(0)` for the flame.
- 64 `aw.a()` calls per instance; SHA-256 of the 1024-byte `aw.a` image after each call.
- Seeds for the `java.util.Random` behind `Math.random()`: 0, 1, 1234.
- `hs` owns `new java.util.Random(100L)` in its constructor and is seed-independent.
- `--add-opens java.base/java.lang=ALL-UNNAMED` and
  `--add-opens java.base/java.util=ALL-UNNAMED` are required for the seeding protocol.

## Row order

`native.tsv`: type order cg, if, hs, sd, vs, oh, then seed order 0, 1, 1234, then frame 0..63.

`frames.tsv`: full 1024-byte images for these (type, seed, frame) rows, in native row order:

- `cg	1234	0`
- `cg	1234	63`
- `if	1234	0`
- `hs	1234	0`
- `hs	1234	31`
- `sd	1234	0`
- `sd	1234	63`
- `vs	1234	0`
- `vs	1234	63`
- `oh	1234	0`

## Pinned icons

```text
cg 237
if 238
hs 14
sd 31
vs 205
oh 206
```

## Provenance hashes

```text
jar                 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
oracle source       17d71ea2d53acc6bce69fc267797af8f27db6bfdcd5c429e1dc990eff85bd5ac
native.tsv          c752a143eb2f7efb1bc6a2dd76bb184a1d0afcd87d7ea471d44f92c471a4c058
frames.tsv          19720acdb2ec2a0680512262bf3922ffbde7a12654f35e15ba1d4c3ef2759bea
oracle stdout       5a7ee32f0d68952d5873959c43d379f28ac41e6397b62bf3e592d7a9c92e7f0f
audit line          e7af90d367f993135835de24b676d2bb6a874427c080db5d919f501938c23fdd
```

## Limits

- Only the six pinned animated-texture classes are covered; no renderer, atlas
  upload, visual or audio parity is claimed.
- The seeded replay is an oracle protocol, not the game's unseeded random order.
- The client JAR is read-only; no world or save is read or written.
