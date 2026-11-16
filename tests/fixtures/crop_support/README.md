The fixture is captured by `tools/oracle/src/CropSupportOracle.java` using the
pinned Beta 1.7.3 client. It records 384 combinations of crop metadata, changed
support and world RNG seed; two native captures were byte-identical. It uses a
synthetic loaded, lit world and does not cover arbitrary world state, weather,
unloaded neighbors or non-player edits.
