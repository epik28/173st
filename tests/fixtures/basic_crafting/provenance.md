# Basic inventory crafting oracle

`native.tsv` is the output of `tools/oracle/src/BasicCraftingOracle.java` against
the pinned Beta 1.7.3 client JAR (SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
It queries the original inventory container and recipe manager in memory, without
opening or modifying a world. Reproduce with:

```sh
javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp tools/oracle/src/BasicCraftingOracle.java
java -cp /tmp:../.local/minecraft/client-b1.7.3.jar BasicCraftingOracle ../.local/minecraft/client-b1.7.3.jar
```

This corpus only observes the listed 2×2 results. It does not cover taking
the output, consuming ingredients, shift-clicking, closing the screen, the
complete recipe registry, or the 3×3 crafting table.

`torch_native.tsv` contains the first seven cases captured by
`tools/oracle/src/BasicCraftingExtensionOracle.java` against the same pinned JAR.
It records the four coal/charcoal-above-stick placements, reversed/horizontal
near misses, and an extra-item near miss. Coal item damage 0 and charcoal damage
1 both yield four torches (item 50); reversing the vertical order, placing the
ingredients horizontally, or adding an unmatched item yields no result. The
native ItemStack reports a stack limit of 64 for item 50.

Reproduce the combined extension and stack-limit output with:

```sh
javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp tools/oracle/src/BasicCraftingExtensionOracle.java
java -cp /tmp:../.local/minecraft/client-b1.7.3.jar BasicCraftingExtensionOracle ../.local/minecraft/client-b1.7.3.jar
java -cp /tmp:../.local/minecraft/client-b1.7.3.jar BasicCraftingExtensionOracle ../.local/minecraft/client-b1.7.3.jar --limits
```

The combined output matches `utility_native.tsv`; its first seven data rows
match `torch_native.tsv`. The `--limits` output matches `torch_stack_limit.tsv`.

`utility_native.tsv` extends the same live oracle with 2x2 recipes for sticks
from vertically aligned planks, and crafting tables from four planks. It tests
all four plank metadata values, mixed plank metadata, horizontal stick layouts,
an extra ingredient, and mixed metadata within the stick recipe. The pinned
client accepts all these plank variants and produces item 280 ×4 or item 58 ×1;
the tested horizontal stick layout and extra-item layout have no result. These
are only the listed placements, not a claim of complete recipe coverage.
Reproduce with the same compile/run commands above; the oracle emits the
combined torch and utility extension fixture.
