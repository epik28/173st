# Native leaf drops

`native.tsv` is captured from the pinned Beta 1.7.3 client JAR. The ordinary
route calls the native leaf block's `a(Random)`, `a(metadata, Random)`, and
`b_(metadata)` callbacks for all 16 metadata values and eight fixed seeds.
The shears route invokes the native `bk.a(fd, gs, x, y, z, metadata)` harvest
method with item 359 equipped and records the actual dropped `hl` stack.

The ordinary callback consumes one `nextInt(20)` draw, returns sapling item 6
only when that draw is zero, and maps leaf species with `metadata & 3`. Native
shears harvest instead drops one leaf item 18 with the same species damage and
does not invoke the sapling callback.

Run `python3 tools/oracle/leaf_drop_check.py` to rebuild and repeat the oracle
against the pinned client JAR, then compare the complete output with the
retained fixture.
