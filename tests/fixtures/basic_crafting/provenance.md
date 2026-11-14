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
