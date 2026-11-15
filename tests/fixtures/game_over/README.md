# Game-over button and Respawn dispatch capture

`native.tsv` comes from the real Beta 1.7.3 `ch.b()` button builder and
`ch.a(ke)` button dispatch, with the real `dc.p_()` method between the button
and the respawn request. The pinned client JAR SHA-256 is
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

The oracle uses `Unsafe` only to allocate inert client/player/screen instances.
It supplies a synthetic 854×480 screen size and empty button list, then calls
native screen methods directly. An overridden `Minecraft` subclass records
the calls made by the real player and button methods. The capture does not
render, initialize a window, simulate health loss, enter the screen through
`Minecraft.a(da)`, or execute world respawning. The respawn row means the native
button path requested `(keepBed=false, dimension=0)`; it does not claim that a
replacement player was created.

The sole LWJGL stub is linkage-only for an unused `Minecraft` method signature.
No stub replaces a captured native method.

```sh
javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp/game-over-classes tools/oracle/game_over_stub/org/lwjgl/LWJGLException.java tools/oracle/src/GameOverButtonsOracle.java
java -cp /tmp/game-over-classes:../.local/minecraft/client-b1.7.3.jar GameOverButtonsOracle ../.local/minecraft/client-b1.7.3.jar > /tmp/game-over.tsv
diff -u tests/fixtures/game_over/native.tsv /tmp/game-over.tsv
python3 -m unittest tests.python.test_game_over_oracle
```
