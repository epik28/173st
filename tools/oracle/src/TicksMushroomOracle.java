import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Bounded native mushroom oracle (TICKS-001-C02) for the pinned Beta 1.7.3 client.
 * Java 8 language/runtime compatible. Drives the real tl.a(fd,III,Random) for
 * ids 39/40 on a synthetic Unsafe-allocated fd subclass whose allowlisted fd
 * methods (block query, air check, saved-light query fd.m, set-block fd.f) are
 * intercepted and applied to in-memory byte-array lm chunks. Saved light is an
 * explicit per-case constant. No save, disk world, generator, network or GL
 * access occurs. Neighbor/light cascades of a real edit are outside the
 * allowlist and are not simulated; the lm same-id acceptance rule is reproduced.
 */
public final class TicksMushroomOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"fd", "uu", "tl", "lm"};
  static final int MAX_EDITS = 16;
  static final int MAX_DRAWS = 256;

  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final List<String> EVENTS = new ArrayList<String>();
  static final Map<String, Integer> TOTALS = new TreeMap<String, Integer>();
  static TrackedRandom RANDOM;
  static TrackedWorld WORLD;
  static int SAVELIGHT;
  static int EDITS;
  static int START_DRAWS;

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }
  static String cell(int x, int y, int z) { return x + "," + y + "," + z; }

  static final class Provider implements cl {
    public boolean a(int x, int z) { return CHUNKS.containsKey(key(x, z)); }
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

  static final class TrackedWorld extends fd {
    TrackedWorld() { super((wt) null, "synthetic-memory", (xa) null, 0L); }
    @Override public int a(int x, int y, int z) {
      int value = rawBlock(x, y, z);
      EVENTS.add("q\tblock\t" + x + "\t" + y + "\t" + z + "\t" + value);
      count("q_block");
      return value;
    }
    @Override public boolean d(int x, int y, int z) {
      boolean value = rawBlock(x, y, z) == 0;
      EVENTS.add("q\tair\t" + x + "\t" + y + "\t" + z + "\t" + (value ? 1 : 0));
      count("q_air");
      return value;
    }
    @Override public int m(int x, int y, int z) {
      int value = SAVELIGHT;
      EVENTS.add("q\tlight\t" + x + "\t" + y + "\t" + z + "\t" + value);
      count("q_light");
      return value;
    }
    @Override public boolean f(int x, int y, int z, int id) {
      boolean ok = inStorage(x, y, z) && rawBlock(x, y, z) != id;
      EDITS++;
      if (EDITS > MAX_EDITS) throw new AssertionError("edit limit exceeded");
      if (ok) { rawSetBlock(x, y, z, id); rawSetMeta(x, y, z, 0); }
      EVENTS.add("edit\tf\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + (ok ? 1 : 0));
      count("edit_f");
      return ok;
    }
  }

  static final class Scene {
    final String name;
    final long seed;
    final int savelight;
    final int[] target;
    final List<int[]> blocks = new ArrayList<int[]>();
    Scene(String name, long seed, int savelight, int tx, int ty, int tz) {
      this.name = name; this.seed = seed; this.savelight = savelight;
      this.target = new int[]{tx, ty, tz};
    }
    Scene put(int x, int y, int z, int id, int meta) { blocks.add(new int[]{x, y, z, id, meta}); return this; }
    Scene floorExcept(int skipX, int skipZ) {
      for (int x = -2; x <= 2; x++) for (int z = -2; z <= 2; z++) {
        if (x == skipX && z == skipZ) continue;
        put(x, 63, z, 1, 0);
      }
      return this;
    }
  }

  static List<Scene> scenes() {
    List<Scene> all = new ArrayList<Scene>();
    Scene s;
    s = new Scene("mushroom-spread-39", 18L, 0, 0, 64, 0);
    s.put(0, 64, 0, 39, 0).floorExcept(999, 999); all.add(s);
    s = new Scene("mushroom-spread-40", 465L, 0, 0, 64, 0);
    s.put(0, 64, 0, 40, 0).floorExcept(999, 999); all.add(s);
    s = new Scene("mushroom-noop", 7L, 0, 0, 64, 0);
    s.put(0, 64, 0, 39, 0).floorExcept(999, 999); all.add(s);
    s = new Scene("mushroom-light-ban", 18L, 13, 0, 64, 0);
    s.put(0, 64, 0, 39, 0).floorExcept(999, 999); all.add(s);
    s = new Scene("mushroom-opacity-ban", 18L, 0, 0, 64, 0);
    s.put(0, 64, 0, 39, 0).floorExcept(1, 1); all.add(s);
    s = new Scene("mushroom-target-occupied", 894L, 0, 0, 64, 0);
    s.put(0, 64, 0, 39, 0).put(1, 64, 0, 39, 0).floorExcept(999, 999); all.add(s);
    s = new Scene("mushroom-y-boundary", 180L, 0, 0, 127, 0);
    s.put(0, 127, 0, 39, 0).put(0, 126, 0, 1, 0); all.add(s);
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

  static TrackedWorld world(Scene scene) throws Exception {
    CHUNKS.clear();
    EVENTS.clear();
    EDITS = 0;
    SAVELIGHT = scene.savelight;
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
    info.a(0L);
    field(world, fd.class, "x", info);
    RANDOM = new TrackedRandom(scene.seed);
    START_DRAWS = 0;
    field(world, fd.class, "r", RANDOM);
    field(world, fd.class, "g", Integer.valueOf(0));
    for (int cx = -1; cx <= 1; cx++) for (int cz = -1; cz <= 1; cz++) {
      CHUNKS.put(key(cx, cz), new lm(world, new byte[32768], cx, cz));
    }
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

  static byte[] capture(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    try {
      Class.forName("uu");
      Class.forName("tl");
      TOTALS.clear();
      StringBuilder hashes = new StringBuilder();
      for (String name : CLASSES) {
        if (hashes.length() > 0) hashes.append('\t');
        hashes.append(name).append('=').append(classSha(name));
      }
      for (String name : CLASSES) fromJar(Class.forName(name), jar);
      ByteArrayOutputStream buffer = new ByteArrayOutputStream();
      PrintStream out = new PrintStream(buffer, true, "US-ASCII");
      out.println("#TICKS_MUSHROOM_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes);
      out.println("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; explicit saved-light constant; no save/provider reads");
      out.println("#methods\ttl.a(fd,III,Random) via uu.m[39]/uu.m[40]; fd.a/d/m/f intercepts; Random.nextInt");
      out.println("#bounds\tstorage chunks cx,cz=-1..1; edits<=16 draws<=256 per case");
      for (Scene scene : scenes()) {
        TrackedWorld world = world(scene);
        for (int[] block : scene.blocks) {
          rawSetBlock(block[0], block[1], block[2], block[3]);
          rawSetMeta(block[0], block[1], block[2], block[4]);
        }
        int id = rawBlock(scene.target[0], scene.target[1], scene.target[2]);
        if (id != 39 && id != 40) throw new AssertionError("mushroom target id not 39/40: " + scene.name);
        out.println("case\t" + scene.name + "\tseed=" + scene.seed + "\tsavelight=" + scene.savelight
            + "\ttarget=" + cell(scene.target[0], scene.target[1], scene.target[2]));
        out.println("chunks\t-1,-1;-1,0;-1,1;0,-1;0,0;0,1;1,-1;1,0;1,1");
        for (int[] block : scene.blocks) {
          out.println("block\t" + block[0] + "\t" + block[1] + "\t" + block[2] + "\t" + block[3] + "\t" + block[4]);
        }
        START_DRAWS = RANDOM.draws;
        EVENTS.clear();
        EDITS = 0;
        count("case_starts");
        uu.m[id].a(world, scene.target[0], scene.target[1], scene.target[2], RANDOM);
        for (String event : EVENTS) out.println(event);
        out.println("state\t" + stateLine());
        out.println("queue\t-");
        out.println("summary\tdraws=" + (RANDOM.draws - START_DRAWS) + "\tedits=" + EDITS
            + "\tqueue_size=0\tqy_f=0");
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
    if (args.length != 1) throw new IllegalArgumentException("TicksMushroomOracle CLIENT_JAR");
    Path jar = Paths.get(args[0]).toRealPath();
    byte[] first = capture(jar);
    byte[] second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native mushroom captures differ");
    System.out.write(first);
  }
}
