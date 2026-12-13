# REDSTONE-001-C01 provenance (extended suite)

Same pinned client JAR, adapter (`tools/oracle/src/RedstoneOracle.java`)
and TSV protocol as the core suite in `tests/fixtures/redstone/` —
see that `provenance.md` for the full format, event inventory and
snapshot definitions. This directory freezes the 13 extended cases
with its own `input.tsv`/`native.tsv`/`audit.json` (same header pins).

Extended-specific frozen facts:

- `x-torch-burnout`: 16 half-cycles of the torch-inversion circuit.
  The 8th off-transition (t=30) still switches the torch off but adds
  the `random.fizz` sound and 5 smoke `fx` rows; the following
  turn-on attempt (t=32) is refused while 8 entries for the torch
  position are inside the 100-tick window, so the torch stays `75`
  with the power lever off.
- `x-repeater-locked`: with a side lever on, the repeater still turns
  on/off on its back input — Beta 1.7.3 has no repeater locking.
- `x-piston-*`: snapshots are post-`blockEvent` transients. Extend
  leaves `36` at the head cell (`uk` blockId 34) and `36` at each
  pushed destination (`uk` describing the pushed block); retract
  turns the piston cell itself into `36`+`uk` (blockId 33/29) until
  a tile tick (not driven here) would restore it. `x-piston-limit13`
  proves the 12-block limit (13 stones: no `blockevent`, piston stays
  meta 5; after removing the 13th, 12 push successfully).
  `x-piston-obsidian` proves obsidian refuses the push the same way.
  `x-piston-sticky-pull` starts from a manually extended setup
  (`tileinv uk` row for the head tile) and freezes the pull:
  destination cleared, `36`+`uk`(stone) at the front cell.
- `x-dispenser-empty` fires `blockfx 1001` with no spawn;
  `x-dispenser-arrow` consumes one arrow (slot count 2 -> 1) and
  records one `sl` spawn east of the dispenser (meta 5).

Reproduce with `python3 tools/oracle/redstone_corpus.py --live --write`,
verify with `python3 tools/oracle/redstone_corpus.py` (both suites).
