# Sand scheduler world fixture

`native.tsv` was captured by `SandScheduleWorldOracle` against the original
Minecraft Beta 1.7.3 client JAR (`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
The oracle calls the original `gk` scheduled block callbacks and `fd.a(false)`
world scheduler in an in-memory synthetic world. It covers delay, duplicate
requests, stale block IDs, equal-time FIFO order, distinct IDs at one position,
and an unavailable scheduled location; it does not exercise gameplay or a
persisted world.

From the repository root, compile and reproduce the transcript with:

```sh
mkdir -p /tmp/sand-scheduler-classes
javac -cp ../.local/minecraft/client-b1.7.3.jar -d /tmp/sand-scheduler-classes \
  tools/oracle/src/LightUpdateOracle.java \
  tools/oracle/src/SandScheduleWorldOracle.java
java -cp /tmp/sand-scheduler-classes:../.local/minecraft/client-b1.7.3.jar \
  SandScheduleWorldOracle ../.local/minecraft/client-b1.7.3.jar \
  > /tmp/sand-schedule-native.tsv
diff -u tests/fixtures/sand_schedule_world/native.tsv \
  /tmp/sand-schedule-native.tsv
```

The oracle checks the pinned JAR hash and verifies that each reflected game
class is loaded from that JAR. The fixture is a frozen native observation;
ordinary Rust tests consume it without requiring the local JAR or Java runtime.
