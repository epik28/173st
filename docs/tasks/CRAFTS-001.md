# CRAFTS-001 — полный реестр рецептов Beta 1.7.3

## Goal and scope

Implement **all crafting recipes registered by the pinned Beta 1.7.3 client** for
both the 2×2 inventory grid and the 3×3 workbench: shaped and shapeless tools,
armor, blocks, food, redstone, stairs/slabs, dyes, and miscellaneous items.
Native observation on 2026-11-22 found **151 recipes** (120 shaped `is`,
31 shapeless `tt`, 143 distinct item IDs). The source of truth is the native
registry, not a wiki or a later Minecraft version. Do not add recipes from
releases after Beta 1.7.3.

This card covers **recipe lookup, result computation, and the existing crafting
screens**. It does not cover smelting/furnace, fuel, tool durability, hunger,
item use, drop/consumption timing beyond the current screen behavior, or
GUI pixel parity. Survival/furnace belongs to SURVIVAL-001; block/item registry
foundations come from ITEMS-001.

## Relationship to existing work

- ITEMS-001 established the bounded `ItemStack`/inventory model and verified
  stack limits. This card extends the verified ID set with the 26 recipe IDs
  currently missing (`23,25,27,28,29,33,37,38,39,40,44,46,51,53,65,66,67,69,
  70,76,77,84,85,86,91,96`) using native `--limits` evidence; never guess limits.
- The existing bounded oracles and fixtures for torches, tools, armor, dyes,
  shears and block packing stay frozen and must keep passing unchanged.
- The current `basic_crafting.rs`/`table_crafting.rs` hardcode 96/151 recipes
  and reject valid wildcard metadata; they are the starting point, not the
  acceptance criterion.

## C01 — native reflective registry oracle (Codex)

Inspect `/home/andrew/173st/.local/minecraft/client-b1.7.3.jar` (SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`). Use only
`javap`/reflection; do not decompile or commit Java sources, JARs or class files.

Required native symbols (exact obfuscated names):
`hk.a()` singleton, `hk.b()` registry `List`, `hk.b` field, `is` (shaped:
fields `b` width, `c` height, `d` `iz[]` ingredients, `e` result), `tt`
(shapeless: fields `a` result, `b` `List`), `dt` (IRecipe), `ky` (RecipeSorter),
`mq` (InventoryCrafting), `iz` (`c` id, `a` count, `i()` damage, `-1` wildcard),
`aa`, `wl`, and `Class.forName("uu")` bootstrap. Guard JAR hash and every class
code source. Suppress `hk.<clinit>` stdout.

Add one adapter `tools/oracle/src/RecipeRegistryOracle.java` plus
`tools/oracle/crafting_registry_check.py`, fixture directory
`tests/fixtures/crafting_registry/` (`native.tsv`, `audit.json`,
`provenance.md`) and a `--limits` output for all recipe IDs. Emit ASCII TSV:

```
#CRAFTING_REGISTRY_NATIVE 1 <jar_sha256>
#class_sha256 <class> <sha256>          (hk,is,tt,dt,ky,mq,iz,aa,wl,uu)
#case index kind width height ingredients result_id result_count result_damage
0  is  3  3  5:1:-1,5:1:-1,5:1:-1,-,280:1:0,...  270  1  0
...
```

Rules: `kind` is `is` or `tt`; `width`/`height` are `0` for shapeless;
ingredients are row-major CSV `id:count:damage`, `-` for empty cells; keep
`-1` wildcard and ingredient counts verbatim; preserve `ky` order (shaped
first, then descending `dt.a()`); do not substitute a Rust or hand-copied
formula. Two independent native runs must be byte-identical; record both
hashes, class hashes, code sources, recipe count and class counts in the audit.
The Python checker fails on wrong JAR, changed class hash, missing/extra/
reordered rows, malformed fields or any fixture mutation; `--write` requires an
explicit flag and recaptures from Java only. No Rust edits in C01.

## A01 — Rust implementation (Rust executor)

Add a single table-driven registry in `crates/beta-core/src/` (new
`crafting.rs` or refactored `basic_crafting.rs`/`table_crafting.rs`) preserving
public `Stack`, `basic_crafting::result` and `table_crafting::result`
signatures. Match native semantics exactly: registry order and first match,
translation + horizontal mirror for shaped, shapeless multiset consumption,
`damage == -1` wildcard, ignore ingredient `count` when matching, exact result
`id/count/damage`. Extend `items.rs` only with the IDs and stack limits proved
by C01 `--limits`. Keep all existing unit tests and fixtures green.

## A02 — probe and viewer integration (Rust executor)

Add a deterministic probe `crates/beta-core/examples/crafting_registry_probe.rs`
reading the C01 TSV inputs and printing exact typed results for all 151
positive recipes plus near-misses (extra item, wrong metadata, wrong position).
Wire the unified matcher into `crates/beta-viewer/src/inventory_screen.rs` and
`crates/beta-viewer/src/crafting_table_screen.rs` so every produced output is a
constructible `ItemStack`; retain current result-click/return semantics.

## C02 — acceptance (Codex)

After C01 and A01/A02 are committed, review exact SHAs and run:

```
python3 tools/oracle/crafting_registry_check.py
python3 tools/parity/run.py crafting --strict
cargo test --locked --offline -p beta-core
cargo run --locked --offline -p beta-core --example crafting_registry_probe \
  < tests/fixtures/crafting_registry/input.tsv
python3 tools/check.py
```

`crafting --strict` reports `pass` only when both Java and Rust ran, all 151
rows match byte-for-byte, two native captures are identical, and the report
records jar/class/probe/fixture hashes. `fail/error/not_implemented` are kept
distinct; never weaken a comparison to obtain `pass`. Check that no user save
or Prism instance was read/written. Record exact commands, results, SHAs and
limits in the handoff; update progress/estimate only after accepted integration
into `main`.

## File ownership (separate worktrees)

- Coordinator only: this card, `docs/tasks/queue.json`,
  `docs/coordination/FUNCTIONAL-GAPS.md`, `docs/tasks/status/*`, all merges to
  `main`.
- C01 worktree (Codex): `tools/oracle/src/RecipeRegistryOracle.java`,
  `tools/oracle/crafting_registry_check.py`, `tools/oracle/README.md`,
  `tests/fixtures/crafting_registry/*`, `docs/handoffs/codex.md`. No `crates/*`.
- C02 worktree (Codex, after C01+A02): `tools/parity/crafting_run.py`,
  `tools/parity/crafting_review.py`, `tools/parity/run.py`,
  `docs/parity-testing.md`, `docs/handoffs/codex.md`.
- A01 worktree (Rust executor): `crates/beta-core/src/crafting.rs`,
  `basic_crafting.rs`, `table_crafting.rs`, `items.rs`, `lib.rs`,
  `docs/handoffs/agy.md`. No `tools/*`, no fixtures.
- A02 worktree (Rust executor): `crates/beta-core/examples/crafting_registry_probe.rs`,
  `crates/beta-viewer/src/inventory_screen.rs`,
  `crates/beta-viewer/src/crafting_table_screen.rs`, `docs/handoffs/agy.md`.

Common TSV contract and fixture SHA must be fixed by C01 before A01/A02 start;
changes to it require coordinator agreement and a new source revision for both
sides.

## Limitations

No smelting/furnace recipes or fuel (SURVIVAL-001), no tool durability/hunger/
item-use behavior, no recipes added after Beta 1.7.3, no GUI pixel parity, no
world/save writes, no decompiled source or original assets in Git. A passing
oracle proves recipe-table parity only, not complete survival gameplay.
