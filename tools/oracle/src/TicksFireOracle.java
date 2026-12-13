import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Bounded native fire-block oracle (TICKS-001-C02) for the pinned Beta 1.7.3 client.
 * Java 8 language/runtime compatible. Drives the real yq.a(fd,III,Random) tick and
 * yq.b(fd,III,Random) animate on a synthetic Unsafe-allocated fd subclass whose
 * allowlisted fd methods (block/meta queries, air/normal-cube, raining/strike,
 * edits, scheduling, sound and particles) are intercepted and applied to
 * in-memory byte-array lm chunks. The scheduling call delegates to the real
 * fd.c/qy queue. No save, disk world, generator, network or GL access occurs.
 * The synthetic strike predicate is raining && explicit exposed-cell set; the
 * real fd.t weather/height/biome pipeline is outside this bounded scene.
 * Neighbor/light cascades of a real edit are outside the allowlist and are not
 * simulated; the lm same-id acceptance rules are reproduced.
 */
public final class TicksFireOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"fd", "uu", "yq", "lm"};
  static final int MAX_EDITS = 256;
  static final int MAX_DRAWS = 4096;

  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final Set<Long> LOADED = new HashSet<Long>();
  static final Set<String> EXPOSED = new HashSet<String>();
  static final List<String> EVENTS = new ArrayList<String>();
  static final Map<String, Integer> TOTALS = new TreeMap<String, Integer>();
  static TrackedRandom RANDOM;
  static TrackedWorld WORLD;
  static boolean RAINING;
  static int EDITS;
  static int START_DRAWS;

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }
  static String cell(int x, int y, int z) { return x + "," + y + "," + z; }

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

  static final class TrackedRandom extends Random {
    private static final long serialVersionUID = 1L;
    int draws;
    TrackedRandom(long seed) { super(seed); }
    @Override public int nextInt(int bound) {
      int value = super.nextInt(bound);
      draws++;
      if (draws - START_DRAWS > MAX_DRAWS) throw new AssertionError("draw limit exceeded");
      EVENTS.add("draw\tnextInt\t" + bound + "\t" + value);
      return value;
    }
    @Override public float nextFloat() {
      float value = super.nextFloat();
      draws++;
      if (draws - START_DRAWS > MAX_DRAWS) throw new AssertionError("draw limit exceeded");
      EVENTS.add("draw\tnextFloat\t" + hex32(Float.floatToRawIntBits(value)));
      return value;
    }
  }

  static int rawBlock(int x, int y, int z) {
    if (y < 0 || y > 127) return 0;
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    if (chunk == null) throw new AssertionError("block query outside storage chunks: " + cell(x, y, z));
    return chunk.b[((x & 15) << 11) | ((z & 15) << 7) | y] & 255;
  }

  static int rawMeta(int x, int y, int z) {
    if (y < 0 || y > 127) return 0;
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    if (chunk == null) throw new AssertionError("meta query outside storage chunks: " + cell(x, y, z));
    return chunk.b(x & 15, y, z & 15);
  }

  static void rawSetBlock(int x, int y, int z, int id) {
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    chunk.b[((x & 15) << 11) | ((z & 15) << 7) | y] = (byte) id;
  }

  static void rawSetMeta(int x, int y, int z, int meta) {
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    chunk.b(x & 15, y, z & 15, meta & 15);
  }

  static boolean inStorage(int x, int y, int z) {
    return y >= 0 && y <= 127 && CHUNKS.containsKey(key(x >> 4, z >> 4));
  }

  static void editCount() {
    EDITS++;
    if (EDITS > MAX_EDITS) throw new AssertionError("edit limit exceeded");
  }

  static final class TrackedWorld extends fd {
    TrackedWorld() { super((wt) null, "synthetic-memory", (xa) null, 0L); }
    @Override public int a(int x, int y, int z) {
      int value = rawBlock(x, y, z);
      EVENTS.add("q\tblock\t" + x + "\t" + y + "\t" + z + "\t" + value);
      count("q_block");
      return value;
    }
    @Override public int e(int x, int y, int z) {
      int value = rawMeta(x, y, z);
      EVENTS.add("q\tmeta\t" + x + "\t" + y + "\t" + z + "\t" + value);
      count("q_meta");
      return value;
    }
    @Override public boolean d(int x, int y, int z) {
      boolean value = rawBlock(x, y, z) == 0;
      EVENTS.add("q\tair\t" + x + "\t" + y + "\t" + z + "\t" + (value ? 1 : 0));
      count("q_air");
      return value;
    }
    @Override public boolean h(int x, int y, int z) {
      int id = rawBlock(x, y, z);
      boolean value = false;
      if (id != 0 && uu.m[id] != null) value = uu.m[id].bA.h() && uu.m[id].d();
      EVENTS.add("q\tnormal\t" + x + "\t" + y + "\t" + z + "\t" + (value ? 1 : 0));
      count("q_normal");
      return value;
    }
    @Override public boolean C() {
      EVENTS.add("q\training\t" + (RAINING ? 1 : 0));
      count("q_raining");
      return RAINING;
    }
    @Override public boolean t(int x, int y, int z) {
      boolean value = RAINING && EXPOSED.contains(cell(x, y, z));
      EVENTS.add("q\tstrike\t" + x + "\t" + y + "\t" + z + "\t" + (value ? 1 : 0));
      count("q_strike");
      return value;
    }
    @Override public boolean e(int x, int y, int z, int meta) {
      boolean ok = inStorage(x, y, z);
      editCount();
      if (ok) rawSetMeta(x, y, z, meta);
      EVENTS.add("edit\tmeta\t" + x + "\t" + y + "\t" + z + "\t" + meta + "\t" + (ok ? 1 : 0));
      count("edit_meta");
      return ok;
    }
    @Override public boolean f(int x, int y, int z, int id) {
      boolean ok = inStorage(x, y, z) && rawBlock(x, y, z) != id;
      editCount();
      if (ok) { rawSetBlock(x, y, z, id); rawSetMeta(x, y, z, 0); }
      EVENTS.add("edit\tf\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + (ok ? 1 : 0));
      count("edit_f");
      return ok;
    }
    @Override public boolean b(int x, int y, int z, int id, int meta) {
      boolean ok = inStorage(x, y, z)
          && !(rawBlock(x, y, z) == id && rawMeta(x, y, z) == (meta & 15));
      editCount();
      if (ok) { rawSetBlock(x, y, z, id); rawSetMeta(x, y, z, meta); }
      EVENTS.add("edit\tb\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + meta + "\t" + (ok ? 1 : 0));
      count("edit_b");
      return ok;
    }
    @Override public void c(int x, int y, int z, int id, int delay) {
      EVENTS.add("schedule\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + delay);
      count("schedule_calls");
      super.c(x, y, z, id, delay);
    }
    @Override public void a(double x, double y, double z, String name, float volume, float pitch) {
      EVENTS.add("sound\t" + name + "\t" + hex64(Double.doubleToRawLongBits(x)) + "\t"
          + hex64(Double.doubleToRawLongBits(y)) + "\t" + hex64(Double.doubleToRawLongBits(z))
          + "\t" + hex32(Float.floatToRawIntBits(volume)) + "\t" + hex32(Float.floatToRawIntBits(pitch)));
      count("sound_calls");
    }
    @Override public void a(String name, double a, double b, double c, double d, double e, double f) {
      EVENTS.add("particle\t" + name + "\t" + hex64(Double.doubleToRawLongBits(a)) + "\t"
          + hex64(Double.doubleToRawLongBits(b)) + "\t" + hex64(Double.doubleToRawLongBits(c)) + "\t"
          + hex64(Double.doubleToRawLongBits(d)) + "\t" + hex64(Double.doubleToRawLongBits(e)) + "\t"
          + hex64(Double.doubleToRawLongBits(f)));
      count("particle_calls");
    }
  }

  static final class Scene {
    final String name;
    final long seed;
    final long time;
    final boolean raining;
    final String action;
    final int[] target;
    final List<int[]> chunks = new ArrayList<int[]>();
    final List<int[]> loaded = new ArrayList<int[]>();
    final List<int[]> blocks = new ArrayList<int[]>();
    final List<int[]> exposed = new ArrayList<int[]>();
    Scene(String name, long seed, long time, boolean raining, String action, int tx, int ty, int tz) {
      this.name = name; this.seed = seed; this.time = time; this.raining = raining;
      this.action = action; this.target = new int[]{tx, ty, tz};
    }
    Scene put(int x, int y, int z, int id, int meta) { blocks.add(new int[]{x, y, z, id, meta}); return this; }
    Scene expose(int x, int y, int z) { exposed.add(new int[]{x, y, z}); return this; }
  }

  static Scene withChunks(Scene s) {
    for (int x = -1; x <= 1; x++) for (int z = -1; z <= 1; z++) { s.chunks.add(new int[]{x, z}); s.loaded.add(new int[]{x, z}); }
    return s;
  }

  static List<Scene> scenes() {
    List<Scene> all = new ArrayList<Scene>();
    Scene s;
    s = withChunks(new Scene("idle-meta0", 101L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 0).put(0, 63, 0, 1, 0); all.add(s);
    s = withChunks(new Scene("idle-meta15", 102L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 15).put(0, 63, 0, 1, 0); all.add(s);
    s = withChunks(new Scene("burnable-wood-meta7", 631L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 7).put(0, 63, 0, 1, 0).put(1, 64, 0, 5, 0); all.add(s);
    s = withChunks(new Scene("burnable-leaves-meta15", 401L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 15).put(0, 63, 0, 1, 0).put(0, 64, 1, 18, 0).put(0, 64, -1, 18, 0); all.add(s);
    s = withChunks(new Scene("no-support", 105L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 7); all.add(s);
    s = withChunks(new Scene("rain-exposed", 106L, 1000L, true, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 7).put(0, 63, 0, 1, 0).expose(0, 64, 0); all.add(s);
    s = withChunks(new Scene("rain-sheltered", 509L, 1000L, true, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 7).put(0, 63, 0, 1, 0).put(1, 64, 0, 5, 0); all.add(s);
    s = withChunks(new Scene("spread-into-air", 300L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 0).put(0, 63, 0, 1, 0).put(1, 64, 0, 18, 0).put(0, 65, 0, 18, 0); all.add(s);
    s = withChunks(new Scene("fire-neighbors", 109L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 15).put(0, 63, 0, 1, 0).put(-1, 64, 0, 5, 0).put(1, 64, 0, 17, 0)
        .put(0, 64, -1, 18, 0).put(0, 64, 1, 35, 0); all.add(s);
    s = withChunks(new Scene("y-zero", 110L, 1000L, false, "tick", 0, 0, 0));
    s.put(0, 0, 0, 51, 7).put(1, 0, 0, 5, 0); all.add(s);
    s = withChunks(new Scene("loaded-edge", 111L, 1000L, false, "tick", 15, 64, 0));
    s.loaded.clear();
    s.loaded.add(new int[]{-1, -1}); s.loaded.add(new int[]{-1, 0});
    s.loaded.add(new int[]{-1, 1}); s.loaded.add(new int[]{0, -1});
    s.loaded.add(new int[]{0, 0}); s.loaded.add(new int[]{0, 1});
    s.put(15, 64, 0, 51, 7).put(15, 63, 0, 1, 0).put(16, 64, 0, 5, 0); all.add(s);
    s = withChunks(new Scene("infinite-burn-netherrack", 112L, 1000L, true, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 0).put(0, 63, 0, 87, 0).expose(0, 64, 0); all.add(s);
    s = withChunks(new Scene("non-burnable-surround", 113L, 1000L, false, "tick", 0, 64, 0));
    s.put(0, 64, 0, 51, 7).put(0, 63, 0, 1, 0).put(1, 64, 0, 1, 0).put(-1, 64, 0, 1, 0)
        .put(0, 64, 1, 1, 0).put(0, 64, -1, 1, 0); all.add(s);
    s = withChunks(new Scene("animate-support-smoke", 201L, 1000L, false, "animate", 0, 64, 0));
    s.put(0, 64, 0, 51, 0).put(0, 63, 0, 1, 0); all.add(s);
    s = withChunks(new Scene("animate-free-particles", 202L, 1000L, false, "animate", 0, 64, 0));
    s.put(0, 64, 0, 51, 0).put(-1, 64, 0, 18, 0).put(0, 64, -1, 18, 0); all.add(s);
    s = withChunks(new Scene("animate-free-sound", 114L, 1000L, false, "animate", 0, 64, 0));
    s.put(0, 64, 0, 51, 0); all.add(s);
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
    Field f = owner.getDeclaredField(name);
    f.setAccessible(true);
    f.set(target, value);
  }

  static Object read(Object target, Class<?> owner, String name) throws Exception {
    Field f = owner.getDeclaredField(name);
    f.setAccessible(true);
    return f.get(target);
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

  static String hex32(int value) {
    char[] table = "0123456789abcdef".toCharArray();
    char[] out = new char[8];
    for (int i = 7; i >= 0; i--) { out[i] = table[value & 15]; value >>>= 4; }
    return new String(out);
  }

  static String hex64(long value) {
    char[] table = "0123456789abcdef".toCharArray();
    char[] out = new char[16];
    for (int i = 15; i >= 0; i--) { out[i] = table[(int) (value & 15)]; value >>>= 4; }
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
    int n;
    while ((n = in.read(buffer)) > 0) out.write(buffer, 0, n);
    in.close();
    return hex(out.toByteArray());
  }

  static void fromJar(Class<?> type, Path jar) throws Exception {
    Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned jar: " + type.getName());
  }

  static String joinCells(List<int[]> cells) {
    List<int[]> sorted = new ArrayList<int[]>(cells);
    Collections.sort(sorted, new Comparator<int[]>() {
      public int compare(int[] a, int[] b) {
        for (int i = 0; i < 2; i++) if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
        return a[2] < b[2] ? -1 : (a[2] == b[2] ? 0 : 1);
      }
    });
    if (sorted.isEmpty()) return "-";
    StringBuilder builder = new StringBuilder();
    for (int[] c : sorted) {
      if (builder.length() > 0) builder.append(';');
      builder.append(c[0]).append(',').append(c[1]).append(',').append(c[2]);
    }
    return builder.toString();
  }

  static String joinChunks(List<int[]> cells) {
    List<int[]> sorted = new ArrayList<int[]>(cells);
    Collections.sort(sorted, new Comparator<int[]>() {
      public int compare(int[] a, int[] b) {
        if (a[0] != b[0]) return a[0] < b[0] ? -1 : 1;
        return a[1] < b[1] ? -1 : (a[1] == b[1] ? 0 : 1);
      }
    });
    StringBuilder builder = new StringBuilder();
    for (int[] c : sorted) {
      if (builder.length() > 0) builder.append(';');
      builder.append(c[0]).append(',').append(c[1]);
    }
    return builder.toString();
  }

  static TrackedWorld world(Scene scene) throws Exception {
    resetSequence();
    CHUNKS.clear();
    LOADED.clear();
    EXPOSED.clear();
    EVENTS.clear();
    EDITS = 0;
    RAINING = scene.raining;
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
    field(world, fd.class, "a", Boolean.FALSE);
    field(world, fd.class, "v", new Provider());
    field(world, fd.class, "t", xa.a(0));
    ei info = new ei(0L, "synthetic-memory");
    info.a(scene.time);
    field(world, fd.class, "x", info);
    RANDOM = new TrackedRandom(scene.seed);
    START_DRAWS = 0;
    field(world, fd.class, "r", RANDOM);
    field(world, fd.class, "g", Integer.valueOf(0));
    for (int[] chunk : scene.chunks) {
      CHUNKS.put(key(chunk[0], chunk[1]), new lm(world, new byte[32768], chunk[0], chunk[1]));
    }
    for (int[] chunk : scene.loaded) LOADED.add(key(chunk[0], chunk[1]));
    for (int[] cell : scene.exposed) EXPOSED.add(cell(cell[0], cell[1], cell[2]));
    WORLD = world;
    return world;
  }

  static String stateLine() {
    StringBuilder builder = new StringBuilder();
    List<int[]> cells = new ArrayList<int[]>();
    for (int x = -16; x <= 31; x++) for (int z = -16; z <= 31; z++) {
      if (!CHUNKS.containsKey(key(x >> 4, z >> 4))) continue;
      for (int y = 0; y <= 127; y++) {
        int id = rawBlock(x, y, z);
        if (id != 0) cells.add(new int[]{x, y, z, id, rawMeta(x, y, z)});
      }
    }
    Collections.sort(cells, new Comparator<int[]>() {
      public int compare(int[] a, int[] b) {
        for (int i = 0; i < 3; i++) if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
        return 0;
      }
    });
    for (int[] c : cells) {
      if (builder.length() > 0) builder.append(';');
      builder.append(cell(c[0], c[1], c[2]));
      builder.append('=').append(c[3]).append(':').append(c[4]);
    }
    return builder.length() == 0 ? "-" : builder.toString();
  }

  static String queueLine() throws Exception {
    TreeSet<?> set = (TreeSet<?>) read(WORLD, fd.class, "E");
    if (set.isEmpty()) return "-";
    StringBuilder builder = new StringBuilder();
    for (Object tick : set) {
      if (builder.length() > 0) builder.append(';');
      Class<?> type = tick.getClass();
      String[] names = {"a", "b", "c", "d", "e", "g"};
      for (int i = 0; i < names.length; i++) {
        if (i > 0) builder.append(':');
        Field f = type.getDeclaredField(names[i]);
        f.setAccessible(true);
        builder.append(f.get(tick));
      }
    }
    return builder.toString();
  }

  static byte[] capture(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    try {
      Class.forName("uu");
      Class.forName("yq");
      TOTALS.clear();
      StringBuilder hashes = new StringBuilder();
      for (String name : CLASSES) {
        if (hashes.length() > 0) hashes.append('\t');
        hashes.append(name).append('=').append(classSha(name));
      }
      for (String name : CLASSES) fromJar(Class.forName(name), jar);
      ByteArrayOutputStream buffer = new ByteArrayOutputStream();
      PrintStream out = new PrintStream(buffer, true, "US-ASCII");
      out.println("#TICKS_FIRE_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes);
      out.println("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; explicit storage/loaded chunk sets; no save/provider reads");
      out.println("#methods\tuu.as.a(fd,III,Random) yq.a; uu.as.b(fd,III,Random) yq.b; fd.a/e/d/h/C/t/f/b/c intercepts; Random.nextInt/nextFloat");
      out.println("#bounds\tstorage chunks cx,cz=-1..1 unless listed; loaded subset for fd.c area; edits<=256 draws<=4096 per case; no TNT id 46 in scenes");
      for (Scene scene : scenes()) {
        TrackedWorld world = world(scene);
        for (int[] block : scene.blocks) {
          rawSetBlock(block[0], block[1], block[2], block[3]);
          rawSetMeta(block[0], block[1], block[2], block[4]);
        }
        out.println("case\t" + scene.name + "\tseed=" + scene.seed + "\ttime=" + scene.time
            + "\training=" + (scene.raining ? 1 : 0) + "\taction=" + scene.action
            + "\ttarget=" + cell(scene.target[0], scene.target[1], scene.target[2]));
        out.println("chunks\t" + joinChunks(scene.chunks));
        out.println("loaded\t" + joinChunks(scene.loaded));
        for (int[] block : scene.blocks) {
          out.println("block\t" + block[0] + "\t" + block[1] + "\t" + block[2] + "\t" + block[3] + "\t" + block[4]);
        }
        out.println("exposed\t" + joinCells(scene.exposed));
        START_DRAWS = RANDOM.draws;
        EVENTS.clear();
        EDITS = 0;
        count("case_starts");
        if (scene.action.equals("animate")) {
          uu.as.b(world, scene.target[0], scene.target[1], scene.target[2], RANDOM);
        } else {
          uu.as.a(world, scene.target[0], scene.target[1], scene.target[2], RANDOM);
        }
        for (String event : EVENTS) out.println(event);
        out.println("state\t" + stateLine());
        out.println("queue\t" + queueLine());
        TreeSet<?> set = (TreeSet<?>) read(world, fd.class, "E");
        out.println("summary\tdraws=" + (RANDOM.draws - START_DRAWS) + "\tedits=" + EDITS
            + "\tqueue_size=" + set.size() + "\tqy_f=" + read(null, qy.class, "f"));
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

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("TicksFireOracle CLIENT_JAR");
    Path jar = Paths.get(args[0]).toRealPath();
    byte[] first = capture(jar);
    byte[] second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native fire captures differ");
    System.out.write(first);
  }
}
