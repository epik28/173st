# Crafting table recipe corpus

`native.tsv` comes from `tools/oracle/src/TableCraftingOracle.java`, run against
the pinned Beta 1.7.3 client (SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
The oracle creates an in-memory 3×3 grid and queries the original recipe
manager, without opening or modifying a world. Reproduce the output with:

```sh
javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp tools/oracle/src/TableCraftingOracle.java
java -cp /tmp:../.local/minecraft/client-b1.7.3.jar TableCraftingOracle ../.local/minecraft/client-b1.7.3.jar
```

The corpus includes the initial tool/utility subset and additional recipes
whose input and output IDs are already supported by `beta-core`: iron, gold, and
diamond tools, bread, paper, bow, bowls, chests, and furnaces. Negative examples
cover extra ingredients, wrong bowl shapes, a wrong paper orientation, and a
missing bow string. Metadata cases establish wildcard damage for planks and
cobblestone, exact-zero damage for tools/strings, charcoal metadata 1 acceptance,
and coal metadata 2 rejection. GUI layout, clicking, consumption,
container items and other recipes are not covered.
For `wood_pickaxe_mixed`, the three plank metadata values are 0, 1 and 2;
for `torch_charcoal_right` the coal has metadata 1. All other entries have
metadata zero.
