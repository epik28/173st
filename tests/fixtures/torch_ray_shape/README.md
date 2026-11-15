# Native torch ray-selection shape

`native.tsv` records selection-box bounds and six real axis-ray intersections
for block ID 50 for metadata values 0 through 15. It was captured from pinned
Beta 1.7.3 client JAR SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

`TorchRayShapeOracle` invokes the native `vm.a(fd,III,bt,bt)` ray path on a
synthetic metadata-only `fd` subclass allocated without running the world
constructor. It reads the six bounds that the method sets, then casts six
axis-aligned rays through the captured box center. It separately queries the
native physical collision-box method, which returns `null` for the torch. The
fixture therefore covers ray selection geometry, not entity collision.

The native `vm` code masks metadata with `7`, uses the attached side to select
one of four wall shapes, and uses the upright shape for the remaining states.
The Rust fixture test compares all six bounds as raw f32 words and checks the
native ray face IDs for all 16 metadata values.

Regenerate and verify with:

```sh
python3 tools/oracle/torch_ray_shape_check.py --write
python3 tools/oracle/torch_ray_shape_check.py
cargo test --locked --offline -p beta-core torch_shape
```

The audit JSON records the pinned JAR, oracle source, output hashes, repeat
capture result, and synthetic-world isolation checks.
