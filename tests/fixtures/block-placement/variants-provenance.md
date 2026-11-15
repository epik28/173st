# Native metadata-bearing ItemBlock placements

`variants-native.tsv` is captured by `python3 tools/oracle/placement_variant_corpus.py`.
The generator verifies the pinned Beta 1.7.3 client JAR and the native `fd`,
`lm`, `uu`, `gm`, `ck`, `iz`, `ob`, and `gs` class hashes. The Java adapter calls
the original `ob.a(gs,fd,iz,x,y,z,side)` method over newly allocated byte-array
chunks. Two captures per JVM and two independent JVM invocations must match.
The adapter does not construct a normal world, read a save, or write source data.

The three cases place log item ID 17 with damage 2 on the top face, log
metadata 3 on the south face, and wool item ID 35 with damage 14 on the east
face of a stone block. All native calls succeed, preserve the selected item's
metadata in the adjacent block, and decrement stack count from 4 to 3 while
leaving item damage unchanged. The metadata-3 result establishes support for
the bark-all-sides log variant. It does not establish orientation rules for
other log metadata, survival restrictions, or viewer integration.
