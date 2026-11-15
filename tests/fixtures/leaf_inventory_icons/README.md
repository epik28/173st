# Sapling and leaves inventory icons

`native.tsv` was queried from the pinned Beta 1.7.3 client JAR using
`tools/oracle/src/LeafInventoryIconOracle.java`. The oracle verifies the JAR
SHA-256, constructs native item stacks for IDs 6 and 18, captures each stack's
icon index, and records all six native block face texture indices for species
metadata 0 through 3. In this fixture all six faces and the item icon agree;
the viewer uses that native terrain-atlas tile for its sprite icon.

Repeat with `javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp/leaf-icon-classes tools/oracle/src/LeafInventoryIconOracle.java`
and `java -cp /tmp/leaf-icon-classes:../.local/minecraft/client-b1.7.3.jar LeafInventoryIconOracle ../.local/minecraft/client-b1.7.3.jar`.
