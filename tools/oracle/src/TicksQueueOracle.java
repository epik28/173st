import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Bounded native scheduled-block-tick oracle for the pinned Beta 1.7.3 client.
 * Java 8 language/runtime compatible: no records, no List.of, no HexFormat.
 * Drives the real fd.c / fd.a(boolean) / qy / TreeSet / HashSet behaviour on
 * synthetic in-memory byte-array lm chunks; no save, disk, generator, network
 * or GL access is performed. Synthetic uu IDs 200/201/202/203 are registered
 * before the world is created; the real gk callback is used for sand.
 */
public final class TicksQueueOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"fd", "qy", "yy", "uu", "gk", "ne", "lm", "ei"};
  static final int[] SYNTHETIC_IDS = {200, 201, 202, 203};

  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final Set<Long> LOADED = new HashSet<Long>();
  static final List<String> EVENTS = new ArrayList<String>();
  static final Map<String, Integer> CHANGED = new LinkedHashMap<String, Integer>();
  static final Map<String, Integer> TOTALS = new TreeMap<String, Integer>();
  static TrackedRandom RANDOM;
  static TrackedWorld WORLD;
  static boolean IN_PUMP;
  static int CURRENT_ID;

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }

  /** Synthetic in-memory chunk provider; no save or generator is ever consulted. */
  static final class Provider implements cl {
    public boolean a(int x, int z) { return LOADED.contains(key(x, z)); }
    public lm b(int x, int z) { return CHUNKS.get(key(x, z)); }
    public lm c(int x, int z) { return CHUNKS.get(key(x, z)); }
    public void a(cl provider, int x, int z) {}
    public boolean a(boolean flag, yb world) { return true; }
    public boolean a() { return true; }
    public boolean b() { return true; }
    public String c() { return "synthetic-memory"; }
  }

  /** Random whose nextInt/nextFloat calls are recorded with the running callback id. */
  static final class TrackedRandom extends Random {
    private static final long serialVersionUID = 1L;
    int draws;
    TrackedRandom(long seed) { super(seed); }
    @Override public int nextInt(int bound) {
      int value = super.nextInt(bound);
      draws++;
      EVENTS.add("event\tdraw\t" + CURRENT_ID + "\tnextInt\t" + bound + "\t" + value);
      return value;
    }
    @Override public float nextFloat() {
      float value = super.nextFloat();
      draws++;
      EVENTS.add("event\tdraw\t" + CURRENT_ID + "\tnextFloat\t-\t"
          + hex32(Float.floatToRawIntBits(value)));
      return value;
    }
  }

  /** World facade that records only the operations reachable from fd.c/fd.a(Z)/gk. */
  static final class TrackedWorld extends fd {
    TrackedWorld() { super((wt) null, "synthetic-memory", (xa) null, 0L); }
    @Override public void c(int x, int y, int z, int id, int delay) {
      if (IN_PUMP) EVENTS.add("event\tschedule\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + delay);
      count("schedule_calls");
      super.c(x, y, z, id, delay);
    }
    @Override public boolean f(int x, int y, int z, int id) {
      if (IN_PUMP) {
        int before = super.a(x, y, z);
        if (before != id) {
          EVENTS.add("event\tset\t" + x + "\t" + y + "\t" + z + "\t" + id);
          CHANGED.put(x + "," + y + "," + z, Integer.valueOf(id));
        }
        count("set_calls");
      }
      return super.f(x, y, z, id);
    }
    @Override public boolean b(sn entity) {
      if (IN_PUMP) {
        EVENTS.add("event\tspawn\t12\t" + floor(entity.aM) + "\t" + floor(entity.aN)
            + "\t" + floor(entity.aO));
        count("spawn_calls");
      }
      return true;
    }
  }

  /** Records one callback event around the real native callback. */
  static class RecordingBlock extends uu {
    final int blockId;
    RecordingBlock(int id, ln material, boolean tickable) {
      super(id, material);
      this.blockId = id;
      b(tickable);
    }
    @Override public void a(fd world, int x, int y, int z, Random random) {
      CURRENT_ID = blockId;
      int before = RANDOM.draws;
      EVENTS.add("event\tcallback\t" + blockId + "\t" + x + "\t" + y + "\t" + z + "\t-");
      count("callback_calls");
      callback(world, x, y, z, random);
      int after = RANDOM.draws;
      int index = EVENTS.size() - 1;
      while (index >= 0 && !EVENTS.get(index).startsWith("event\tcallback\t" + blockId + "\t")) index--;
      if (index >= 0) {
        String row = EVENTS.get(index);
        EVENTS.set(index, row.substring(0, row.length() - 1) + (after - before));
      }
    }
    void callback(fd world, int x, int y, int z, Random random) {}
  }

  /** Real gk sand callback with only the outer event recorded. */
  static final class RecordingSand extends gk {
    RecordingSand() { super(12, 0); }
    @Override public void a(fd world, int x, int y, int z, Random random) {
      CURRENT_ID = 12;
      int before = RANDOM.draws;
      EVENTS.add("event\tcallback\t12\t" + x + "\t" + y + "\t" + z + "\t-");
      count("callback_calls");
      super.a(world, x, y, z, random);
      int after = RANDOM.draws;
      int index = EVENTS.size() - 1;
      while (index >= 0 && !EVENTS.get(index).startsWith("event\tcallback\t12\t")) index--;
      if (index >= 0) {
        String row = EVENTS.get(index);
        EVENTS.set(index, row.substring(0, row.length() - 1) + (after - before));
      }
    }
  }

  /** Synthetic RNG consumer used by the shared-random scenario. */
  static final class RngBlock extends RecordingBlock {
    RngBlock() { super(202, ln.a, true); }
    @Override void callback(fd world, int x, int y, int z, Random random) {
      random.nextInt(37);
    }
  }

  static final class SilentBlock extends uu {
    SilentBlock(int id) { super(id, ln.a); b(false); }
    @Override public void a(fd world, int x, int y, int z, Random random) {}
  }

  static final class Step {
    final String label;
    final long time;
    final List<int[]> places = new ArrayList<int[]>();
    final List<int[]> schedules = new ArrayList<int[]>();
    final List<int[]> unloads = new ArrayList<int[]>();
    int[] bulk;
    int pump = -1;
    Step(String label, long time) { this.label = label; this.time = time; }
  }

  static final class Scene {
    final String name;
    final long seed;
    final boolean gkFall;
    final boolean remote;
    final boolean summary;
    final List<int[]> loaded = new ArrayList<int[]>();
    final List<Step> steps = new ArrayList<Step>();
    Scene(String name, long seed, boolean gkFall, boolean remote, boolean summary) {
      this.name = name; this.seed = seed; this.gkFall = gkFall;
      this.remote = remote; this.summary = summary;
    }
  }

  static int[] row(int... values) { return values; }

  static Scene scene(String name, long seed, boolean gkFall, boolean remote, boolean summary) {
    return new Scene(name, seed, gkFall, remote, summary);
  }

  static Scene grid(Scene scene) {
    for (int x = -2; x <= 2; x++) for (int z = -2; z <= 2; z++) scene.loaded.add(row(x, z));
    return scene;
  }

  static Step step(Scene scene, String label, long time) {
    Step step = new Step(label, time);
    scene.steps.add(step);
    return step;
  }

  static List<Scene> scenes() {
    List<Scene> all = new ArrayList<Scene>();

    Scene s1 = grid(scene("dedup-due-preserved", 11L, false, false, false));
    Step s1a = step(s1, "schedule-twice", 0L);
    s1a.places.add(row(0, 64, 0, 201));
    s1a.schedules.add(row(0, 64, 0, 201, 5));
    s1a.schedules.add(row(0, 64, 0, 201, 9));
    step(s1, "pump-at-due", 5L).pump = 0;
    all.add(s1);

    Scene s2 = grid(scene("dedup-sequence-consumed", 12L, false, false, false));
    Step s2a = step(s2, "schedule", 0L);
    s2a.places.add(row(0, 64, 0, 201));
    s2a.places.add(row(1, 64, 0, 201));
    s2a.places.add(row(2, 64, 0, 201));
    s2a.schedules.add(row(0, 64, 0, 201, 5));
    s2a.schedules.add(row(1, 64, 0, 201, 5));
    s2a.schedules.add(row(0, 64, 0, 201, 1));
    s2a.schedules.add(row(2, 64, 0, 201, 5));
    step(s2, "pump", 5L).pump = 0;
    all.add(s2);

    Scene s3 = grid(scene("same-pos-different-id", 13L, false, false, false));
    Step s3a = step(s3, "schedule", 0L);
    s3a.places.add(row(0, 64, 0, 201));
    s3a.places.add(row(0, 64, 0, 202));
    s3a.schedules.add(row(0, 64, 0, 201, 3));
    s3a.schedules.add(row(0, 64, 0, 202, 3));
    step(s3, "pump", 3L).pump = 0;
    all.add(s3);

    Scene s4 = grid(scene("due-then-sequence-order", 14L, false, false, false));
    Step s4a = step(s4, "schedule", 0L);
    for (int x = 0; x < 3; x++) s4a.places.add(row(x, 64, 0, 201));
    s4a.schedules.add(row(0, 64, 0, 201, 5));
    s4a.schedules.add(row(1, 64, 0, 201, 1));
    s4a.schedules.add(row(2, 64, 0, 201, 3));
    step(s4, "pump", 10L).pump = 0;
    all.add(s4);

    Scene s5 = scene("pump-limit-1000", 15L, false, false, true);
    s5.loaded.add(row(-1, -1)); s5.loaded.add(row(-1, 0)); s5.loaded.add(row(-1, 1));
    s5.loaded.add(row(0, -1)); s5.loaded.add(row(0, 0)); s5.loaded.add(row(0, 1));
    s5.loaded.add(row(1, -1)); s5.loaded.add(row(1, 0)); s5.loaded.add(row(1, 1));
    Step s5a = step(s5, "bulk-1001", 0L);
    s5a.bulk = row(1001, 0, 64, 0, 203, 0);
    step(s5, "pump-1000", 0L).pump = 0;
    step(s5, "pump-1", 0L).pump = 0;
    all.add(s5);

    Scene s6 = grid(scene("time-gate", 16L, false, false, false));
    Step s6a = step(s6, "schedule", 0L);
    s6a.places.add(row(0, 64, 0, 201));
    s6a.places.add(row(1, 64, 0, 201));
    s6a.schedules.add(row(0, 64, 0, 201, 3));
    s6a.schedules.add(row(1, 64, 0, 201, 5));
    step(s6, "pump-t4", 4L).pump = 0;
    step(s6, "pump-t5", 5L).pump = 0;
    all.add(s6);

    Scene s7 = grid(scene("pump-forced", 17L, false, false, false));
    Step s7a = step(s7, "schedule", 0L);
    s7a.places.add(row(0, 64, 0, 201));
    s7a.schedules.add(row(0, 64, 0, 201, 10));
    step(s7, "pump-gated", 0L).pump = 0;
    step(s7, "pump-forced", 0L).pump = 1;
    all.add(s7);

    Scene s8 = grid(scene("stale-block-id", 18L, false, false, false));
    Step s8a = step(s8, "schedule", 0L);
    s8a.places.add(row(0, 64, 0, 201));
    s8a.schedules.add(row(0, 64, 0, 201, 2));
    s8a.places.add(row(0, 64, 0, 202));
    step(s8, "pump", 2L).pump = 0;
    all.add(s8);

    Scene s9 = scene("unloaded-at-schedule", 19L, false, false, false);
    for (int x = -1; x <= 1; x++) for (int z = -1; z <= 1; z++) s9.loaded.add(row(x, z));
    Step s9a = step(s9, "schedule", 0L);
    s9a.schedules.add(row(100, 64, 0, 201, 0));
    s9a.places.add(row(0, 64, 0, 201));
    s9a.schedules.add(row(0, 64, 0, 201, 0));
    step(s9, "pump", 0L).pump = 0;
    all.add(s9);

    Scene s10 = grid(scene("unloaded-at-pump", 20L, false, false, false));
    Step s10a = step(s10, "schedule", 0L);
    s10a.places.add(row(0, 64, 0, 201));
    s10a.schedules.add(row(0, 64, 0, 201, 0));
    s10a.unloads.add(row(0, 0));
    step(s10, "pump", 0L).pump = 0;
    all.add(s10);

    Scene s11 = grid(scene("y-boundary", 21L, false, false, false));
    Step s11a = step(s11, "schedule", 0L);
    s11a.places.add(row(0, 0, 0, 201));
    s11a.places.add(row(0, 127, 0, 201));
    for (int y : new int[]{-9, -8, 0, 127, 135, 136}) s11a.schedules.add(row(0, y, 0, 201, 0));
    step(s11, "pump", 0L).pump = 0;
    all.add(s11);

    Scene s12 = grid(scene("delay-zero-negative", 22L, false, false, false));
    Step s12a = step(s12, "schedule", 0L);
    s12a.places.add(row(0, 64, 0, 201));
    s12a.places.add(row(1, 64, 0, 201));
    s12a.schedules.add(row(0, 64, 0, 201, 0));
    s12a.schedules.add(row(1, 64, 0, 201, -5));
    step(s12, "pump", 0L).pump = 0;
    all.add(s12);

    Scene s13 = grid(scene("remote-immediate", 23L, false, true, false));
    Step s13a = step(s13, "remote-match", 0L);
    s13a.places.add(row(0, 64, 0, 201));
    s13a.schedules.add(row(0, 64, 0, 201, 5));
    Step s13b = step(s13, "remote-mismatch", 0L);
    s13b.places.add(row(1, 64, 0, 202));
    s13b.schedules.add(row(1, 64, 0, 201, 5));
    step(s13, "pump-empty", 0L).pump = 0;
    all.add(s13);

    Scene s14 = grid(scene("block-id-zero", 24L, false, false, false));
    step(s14, "schedule-air", 0L).schedules.add(row(0, 64, 0, 0, 0));
    step(s14, "pump", 0L).pump = 0;
    all.add(s14);

    Scene s15 = grid(scene("reschedule-after-commit", 25L, false, false, false));
    Step s15a = step(s15, "schedule", 0L);
    s15a.places.add(row(0, 64, 0, 201));
    s15a.schedules.add(row(0, 64, 0, 201, 2));
    step(s15, "pump-first", 2L).pump = 0;
    step(s15, "reschedule", 2L).schedules.add(row(0, 64, 0, 201, 7));
    step(s15, "pump-second", 9L).pump = 0;
    all.add(s15);

    Scene s16 = grid(scene("nested-schedule-on-instant-fall", 26L, true, false, false));
    Step s16a = step(s16, "schedule-lower-sand", 0L);
    s16a.places.add(row(0, 62, 0, 1));
    s16a.places.add(row(0, 64, 0, 12));
    s16a.places.add(row(0, 65, 0, 12));
    s16a.schedules.add(row(0, 64, 0, 12, 0));
    step(s16, "pump-lower", 0L).pump = 0;
    step(s16, "pump-upper", 3L).pump = 0;
    all.add(s16);

    Scene s17 = grid(scene("rng-shared-across-callbacks", 27L, false, false, false));
    Step s17a = step(s17, "schedule", 0L);
    for (int x = 0; x < 3; x++) {
      s17a.places.add(row(x, 64, 0, 202));
      s17a.schedules.add(row(x, 64, 0, 202, 0));
    }
    step(s17, "pump", 0L).pump = 0;
    all.add(s17);

    Scene s18 = grid(scene("due-overflow-wrap", 28L, false, false, false));
    Step s18a = step(s18, "schedule", Long.MAX_VALUE - 1L);
    s18a.places.add(row(0, 64, 0, 201));
    s18a.schedules.add(row(0, 64, 0, 201, 3));
    step(s18, "pump", Long.MAX_VALUE - 1L).pump = 0;
    all.add(s18);

    return all;
  }

  static Object alloc(Class<?> type) throws Exception {
    Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
    Field field = unsafeClass.getDeclaredField("theUnsafe");
    field.setAccessible(true);
    Object unsafe = field.get(null);
    Method allocate = unsafeClass.getMethod("allocateInstance", Class.class);
    return allocate.invoke(unsafe, type);
  }

  static void field(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.set(target, value);
  }

  static Object read(Object target, Class<?> owner, String name) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    return field.get(target);
  }

  static void resetSequence() throws Exception {
    Field field = qy.class.getDeclaredField("f");
    field.setAccessible(true);
    field.setLong(null, 0L);
  }

  static void count(String name) {
    Integer previous = TOTALS.get(name);
    TOTALS.put(name, Integer.valueOf(previous == null ? 1 : previous.intValue() + 1));
  }

  static int floor(double value) { return (int) Math.floor(value); }

  static String hex32(int value) {
    char[] table = "0123456789abcdef".toCharArray();
    char[] out = new char[8];
    for (int i = 7; i >= 0; i--) { out[i] = table[value & 15]; value >>>= 4; }
    return new String(out);
  }

  static String hex(byte[] data) throws Exception {
    byte[] hash = MessageDigest.getInstance("SHA-256").digest(data);
    char[] table = "0123456789abcdef".toCharArray();
    StringBuilder builder = new StringBuilder(hash.length * 2);
    for (byte value : hash) builder.append(table[(value >> 4) & 15]).append(table[value & 15]);
    return builder.toString();
  }

  static String classSha(String name) throws Exception {
    InputStream in = Class.forName(name).getResourceAsStream("/" + name + ".class");
    if (in == null) throw new IOException("class bytes unavailable: " + name);
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[4096];
    int count;
    while ((count = in.read(buffer)) > 0) out.write(buffer, 0, count);
    in.close();
    return hex(out.toByteArray());
  }

  static void fromJar(Class<?> type, Path jar) throws Exception {
    Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned jar: " + type.getName());
  }

  static boolean REGISTERED;

  static void registerSynthetic() {
    if (REGISTERED) return;
    REGISTERED = true;
    uu.m[12] = null;
    uu.m[12] = new RecordingSand();
    uu.m[200] = new RecordingBlock(200, ln.a, true);
    uu.m[201] = new RecordingBlock(201, ln.a, false);
    uu.m[202] = new RngBlock();
    uu.m[203] = new SilentBlock(203);
    uu.n[200] = true;
    uu.n[201] = false;
    uu.n[202] = true;
    uu.n[203] = false;
  }

  static TrackedWorld world(Scene scene) throws Exception {
    resetSequence();
    CHUNKS.clear();
    LOADED.clear();
    EVENTS.clear();
    CHANGED.clear();
    IN_PUMP = false;
    gk.a = scene.gkFall;
    TrackedWorld world = (TrackedWorld) alloc(TrackedWorld.class);
    for (String name : new String[]{"C", "b", "D", "c", "G", "d", "e", "K", "R", "u"}) {
      try { field(world, fd.class, name, new ArrayList<Object>()); } catch (NoSuchFieldException ignored) {}
    }
    field(world, fd.class, "E", new TreeSet<Object>());
    field(world, fd.class, "F", new HashSet<Object>());
    field(world, fd.class, "P", new HashSet<Object>());
    field(world, fd.class, "Q", Integer.valueOf(0));
    field(world, fd.class, "o", Boolean.FALSE);
    field(world, fd.class, "B", Boolean.FALSE);
    field(world, fd.class, "a", Boolean.valueOf(scene.remote));
    field(world, fd.class, "v", new Provider());
    field(world, fd.class, "t", xa.a(0));
    ei info = new ei(0L, "synthetic-memory");
    info.a(0L);
    field(world, fd.class, "x", info);
    RANDOM = new TrackedRandom(scene.seed);
    field(world, fd.class, "r", RANDOM);
    field(world, fd.class, "g", Integer.valueOf((int) scene.seed));
    for (int[] chunk : scene.loaded) {
      LOADED.add(key(chunk[0], chunk[1]));
      CHUNKS.put(key(chunk[0], chunk[1]), new lm(world, new byte[32768], chunk[0], chunk[1]));
    }
    WORLD = world;
    return world;
  }

  static String entry(Object tick) throws Exception {
    Class<?> type = tick.getClass();
    StringBuilder builder = new StringBuilder();
    String[] names = {"a", "b", "c", "d", "e", "g"};
    for (int i = 0; i < names.length; i++) {
      if (i > 0) builder.append(':');
      Field field = type.getDeclaredField(names[i]);
      field.setAccessible(true);
      builder.append(field.get(tick));
    }
    return builder.toString();
  }

  static String queue(boolean summary) throws Exception {
    TreeSet<?> set = (TreeSet<?>) read(WORLD, fd.class, "E");
    if (set.isEmpty()) return "";
    List<String> rows = new ArrayList<String>();
    for (Object tick : set) rows.add(entry(tick));
    if (summary && rows.size() > 8) {
      return "count=" + rows.size() + "\tfirst=" + rows.get(0) + "\tlast=" + rows.get(rows.size() - 1);
    }
    StringBuilder builder = new StringBuilder();
    for (String row : rows) { if (builder.length() > 0) builder.append(','); builder.append(row); }
    return builder.toString();
  }

  static List<String> identityRows() throws Exception {
    Set<?> set = (Set<?>) read(WORLD, fd.class, "F");
    List<Object> entries = new ArrayList<Object>(set);
    Collections.sort(entries, new Comparator<Object>() {
      public int compare(Object left, Object right) {
        try {
          int[] a = identity(left), b = identity(right);
          for (int i = 0; i < 4; i++) if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
          return 0;
        } catch (Exception error) { throw new RuntimeException(error); }
      }
    });
    List<String> rows = new ArrayList<String>();
    for (Object tick : entries) {
      int[] v = identity(tick);
      rows.add(v[0] + ":" + v[1] + ":" + v[2] + ":" + v[3]);
    }
    return rows;
  }

  static int[] identity(Object tick) throws Exception {
    Class<?> type = tick.getClass();
    int[] result = new int[4];
    String[] names = {"a", "b", "c", "d"};
    for (int i = 0; i < 4; i++) {
      Field field = type.getDeclaredField(names[i]);
      field.setAccessible(true);
      result[i] = field.getInt(tick);
    }
    return result;
  }

  static String identityLine(boolean summary) throws Exception {
    List<String> rows = identityRows();
    if (rows.isEmpty()) return "";
    if (summary && rows.size() > 8) {
      return "count=" + rows.size() + "\tfirst=" + rows.get(0) + "\tlast=" + rows.get(rows.size() - 1);
    }
    StringBuilder builder = new StringBuilder();
    for (String row : rows) { if (builder.length() > 0) builder.append(';'); builder.append(row); }
    return builder.toString();
  }

  static String stateLine() {
    List<String> keys = new ArrayList<String>(CHANGED.keySet());
    Collections.sort(keys, new Comparator<String>() {
      public int compare(String left, String right) {
        String[] a = left.split(","), b = right.split(",");
        for (int i = 0; i < 3; i++) {
          int x = Integer.parseInt(a[i]), y = Integer.parseInt(b[i]);
          if (x != y) return x < y ? -1 : 1;
        }
        return 0;
      }
    });
    StringBuilder builder = new StringBuilder();
    for (String key : keys) {
      if (builder.length() > 0) builder.append(';');
      builder.append(key).append('=').append(CHANGED.get(key));
    }
    return builder.toString();
  }

  static void place(int x, int y, int z, int id) {
    if (y < 0 || y > 127) throw new IllegalArgumentException("synthetic block outside 0..127");
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    if (chunk == null) throw new IllegalArgumentException("synthetic block outside loaded chunks");
    chunk.b[((x & 15) << 11) | ((z & 15) << 7) | y] = (byte) id;
  }

  static byte[] capture(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    try {
      Class.forName("uu");
      Class.forName("gk");
      registerSynthetic();
      TOTALS.clear();
      StringBuilder hashes = new StringBuilder();
      for (String name : CLASSES) {
        if (hashes.length() > 0) hashes.append('\t');
        hashes.append(name).append('=').append(classSha(name));
      }
      for (String name : CLASSES) fromJar(Class.forName(name), jar);
      ByteArrayOutputStream buffer = new ByteArrayOutputStream();
      PrintStream out = new PrintStream(buffer, true, "US-ASCII");
      out.println("#TICKS_QUEUE_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes);
      out.println("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; explicit loaded chunk set; no save/provider reads");
      out.println("#methods\tfd.c(IIIII); fd.a(Z); qy(int,int,int,int)/a(long)/a(qy); gk.a(fd,III,Random); uu.a(fd,III,Random)");
      out.println("#bounds\tloaded chunks x,z=-2..2 or an explicit subset; y=-8..135 scheduling plus 0..127 blocks; at most 1005 pending entries");

      for (Scene scene : scenes()) {
        TrackedWorld world = world(scene);
        out.println("case\t" + scene.name + "\tseed=" + scene.seed + "\tgk_fall_instantly="
            + (scene.gkFall ? 1 : 0) + "\tremote=" + (scene.remote ? 1 : 0) + "\tloaded="
            + loadedText(scene) + (scene.summary ? "\tqueue_summary=1" : ""));
        for (Step step : scene.steps) {
          ((ei) read(world, fd.class, "x")).a(step.time);
          EVENTS.clear();
          CHANGED.clear();
          int startDraws = RANDOM.draws;
          out.println("step\t" + step.label + "\ttime=" + step.time);
          for (int[] place : step.places) {
            out.println("place\t" + join(place));
            place(place[0], place[1], place[2], place[3]);
          }
          for (int[] schedule : step.schedules) {
            out.println("schedule\t" + join(schedule));
            IN_PUMP = false;
            world.c(schedule[0], schedule[1], schedule[2], schedule[3], schedule[4]);
          }
          for (int[] unload : step.unloads) {
            out.println("unload\t" + join(unload));
            LOADED.remove(key(unload[0], unload[1]));
          }
          if (step.bulk != null) {
            int[] bulk = step.bulk;
            out.println("bulk\t" + join(bulk));
            for (int i = 0; i < bulk[0]; i++) {
              int x = bulk[1] + (i & 15);
              int z = bulk[3] + ((i >> 4) & 15);
              int y = bulk[2] + (i >> 8);
              place(x, y, z, bulk[4]);
              IN_PUMP = false;
              world.c(x, y, z, bulk[4], bulk[5]);
            }
          }
          boolean pump = false;
          if (step.pump >= 0) {
            out.println("pump\t" + step.pump);
            IN_PUMP = true;
            pump = world.a(step.pump == 1);
            IN_PUMP = false;
            count("pump_calls");
          }
          for (String event : EVENTS) out.println(event);
          out.println("queue\t" + queue(scene.summary));
          out.println("identities\t" + identityLine(scene.summary));
          out.println("state\t" + stateLine());
          out.println("summary\tpump=" + (step.pump < 0 ? "none" : (pump ? "1" : "0"))
              + "\tremaining=" + (!((TreeSet<?>) read(world, fd.class, "E")).isEmpty() ? 1 : 0)
              + "\tqy_f=" + read(null, qy.class, "f")
              + "\te_size=" + ((TreeSet<?>) read(world, fd.class, "E")).size()
              + "\tf_size=" + ((Set<?>) read(world, fd.class, "F")).size()
              + "\tdraws=" + (RANDOM.draws - startDraws));
        }
        out.println("#case_end\t" + scene.name);
      }
      StringBuilder totals = new StringBuilder();
      for (Map.Entry<String, Integer> entry : TOTALS.entrySet()) {
        if (totals.length() > 0) totals.append(';');
        totals.append(entry.getKey()).append('=').append(entry.getValue());
      }
      out.println("#totals\t" + totals);
      out.flush();
      return buffer.toByteArray();
    } finally {
      System.setOut(report);
    }
  }

  static String join(int[] values) {
    StringBuilder builder = new StringBuilder();
    for (int i = 0; i < values.length; i++) { if (i > 0) builder.append('\t'); builder.append(values[i]); }
    return builder.toString();
  }

  static String loadedText(Scene scene) {
    List<int[]> chunks = new ArrayList<int[]>(scene.loaded);
    Collections.sort(chunks, new Comparator<int[]>() {
      public int compare(int[] left, int[] right) {
        if (left[0] != right[0]) return left[0] < right[0] ? -1 : 1;
        return left[1] < right[1] ? -1 : (left[1] == right[1] ? 0 : 1);
      }
    });
    StringBuilder builder = new StringBuilder();
    for (int[] chunk : chunks) {
      if (builder.length() > 0) builder.append(';');
      builder.append(chunk[0]).append(',').append(chunk[1]);
    }
    return builder.toString();
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("TicksQueueOracle CLIENT_JAR");
    Path jar = Paths.get(args[0]).toRealPath();
    byte[] first = capture(jar);
    byte[] second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native queue captures differ");
    System.out.write(first);
  }
}
