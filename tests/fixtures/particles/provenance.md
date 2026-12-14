# Particle native fixtures (PRESENT-002-C01)

Native capture of the original Beta 1.7.3 client classes `xw` (EntityFX base)
and the direct subclasses `xn`, `qu`, `gy`, `qm`, plus the `dn` EffectRenderer
block-destroy spawn and the `nw` tessellator billboard buffers, driven by
`tools/oracle/src/ParticleOracle.java`. The oracle calls the real constructors,
`xw.w_()`, `dn.a(IIIII)` and `xw.a(nw,...)`; no particle formula is re-implemented.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).

## Capture protocol

- `StubWorld extends fd` is allocated with `Unsafe.allocateInstance` and overrides
  exactly eight world methods (all air, full brightness); no native world
  constructor is called.
- Two independent native RNG streams: the `java.util.Random` behind
  `Math.random()` seeded by reflection, and `sn.bs` seeded by the probe override
  of the already-empty native hook `xw.b()V`.
- Seeds for both streams: 0, 1234 (per scenario). `dn.d` is `new Random(0)` per block-destroy scenario and `Math.random()` is seeded 0 there too.
- Requires `--add-opens java.base/java.lang=ALL-UNNAMED` and
  `--add-opens java.base/java.util=ALL-UNNAMED`; replay control only.

## Row order and pins

`native.tsv`: type order xn, qu, gy, qm, then seed order 0, 1234, then tick 0..100
(initial state plus 100 `w_()` calls, always even after `be` turns true).
Constructor pin: position (0.5, 64.5, 0.5), motion (0.1, 0.2, 0.3); `qm` uses
`uu.m[1]`, texture 0, metadata 0.

`spawn.tsv`: fresh `dn` per block id 1, 4, 79, `dn.d = new Random(0)`,
`dn.a(4, 64, 4, id, 0)`; 64 `qm` rows per id, all in layer 1.
Excluded `sn.bs`-derived columns: max_age, c, d, g (covered by the direct `qm` replay).

`render.tsv`: `nw.a.b()` then `xw.a(nw.a, ...)` for types xn, qu, gy, qm at ticks 0, 5,
partial 0.5, rotations (0.25, 0.5, 0.75, 0.5, 0.25), `xw.l/m/n` = 12.5/65.25/-3.75.
Each row pins the vertex int count and the full int buffer as lowercase hex words
(6 vertices x 8 words). The private `nw.w` in-progress flag is cleared between
rows; `nw.a()` (the GL draw) is never called.

All floating values are raw bits (f64 16 hex digits, f32 8 hex digits); ints are
canonical decimal and booleans are `0`/`1`.

## Provenance hashes

```text
jar                 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
oracle source       37d12dbf4742b4258ec3ccc63d418544c298cc095d8f26d4886ad354615e68e2
native.tsv          636d1627a6a13b67523e249e2b0e07c1d1a803df6697202469037cd4254056e5
spawn.tsv           80c9ab6934b610927e9934fb147186fd90d4f50754f8707d85a1bfafdde67243
render.tsv          b89e72e8e2878f38b320a2a8fa917418b6860f0b4d77bdf6cfb4549f87041310
oracle stdout       6fb0d49ff0ceffe576bd5ab1b988019350c4201ab5d480402f142cbff1be3519
audit line          b2905ceebad7fcd587e362e73d7cd5ddc1f04edf99fe60a4e9f3607e08508f9e
bootstrap stdout    0b280c253ec80f2690447bfc42cadac3ed78f1d388bdbe2d10b340c76daacc4e
```

## Limits

- Four `EntityFX` types and one constructor variant each; the other direct
  subclasses and `sy` are audited by class hash only.
- The world stub is all air: no collision, liquid, fire or light scenarios.
- Block-destroy particles cannot have `sn.bs` seeded inside `dn`; `max_age`, `c`,
  `d`, `g` are excluded there and covered only by the direct `qm` replay.
- Geometry only, not pixel parity: no atlas sampling, blend order, fog, depth or
  lighting; no audio claim of any kind.
- The oracle protocol uses `Unsafe`, a subclass seeding hook and reflection; it is
  not a claim about native gameplay randomness.
