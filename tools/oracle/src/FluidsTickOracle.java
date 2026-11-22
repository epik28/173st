import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Bounded native fluid-block-tick probe for the pinned Beta 1.7.3 client.
 * Java 8 language/runtime compatible: no records, no List.of, no HexFormat.
 * Creates only in-memory byte-array lm chunks through a synthetic wt/bf
 * provider; no save, disk, generator, network or GL access is performed.
 */
public final class FluidsTickOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"uu", "om", "nx", "rp", "fd", "qy", "lm"};
  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final Set<Long> PRELOADED = new HashSet<Long>();
  static final List<String> EVENTS = new ArrayList<String>();
  static String PREFIX = "setup_";

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }

  /** Synthetic in-memory provider; every chunk is a plain byte-array lm chunk. */
  static final class Provider implements wt {
    public ei c() { return null; }
    public void b() {}
    public bf a(xa dimension) {
      return new bf() {
        public lm a(fd world, int x, int z) {
          long k = key(x, z);
          if (!CHUNKS.containsKey(k)) {
            if (!PRELOADED.isEmpty() && !PRELOADED.contains(k)) {
              EVENTS.add(PREFIX + "load\t" + x + "\t" + z);
            }
            CHUNKS.put(k, new lm(world, new byte[32768], x, z));
          }
          return CHUNKS.get(k);
        }
        public void a(fd world, lm chunk) { CHUNKS.put(key(chunk.j, chunk.k), chunk); }
        public void b(fd world, lm chunk) { CHUNKS.put(key(chunk.j, chunk.k), chunk); }
        public void a() {}
        public void b() {}
      };
    }
    public void a(ei info, List list) {}
    public void a(ei info) {}
    public File a(String name) { return null; }
  }

  /** Random whose every underlying draw is observed for a deterministic rng summary. */
  static final class TrackedRandom extends Random {
    private static final long serialVersionUID = 1L;
    final List<Integer> draws = new ArrayList<Integer>();
    TrackedRandom(long seed) { super(seed); }
    @Override protected int next(int bits) {
      int value = super.next(bits);
      if (draws.size() < 128) draws.add(Integer.valueOf(value));
      return value;
    }
    String summary() {
      StringBuilder b = new StringBuilder();
      for (int i = 0; i < draws.size(); i++) {
        if (i > 0) b.append(';');
        b.append(draws.get(i).intValue());
      }
      return draws.size() + "\t" + b.toString();
    }
    void clear() { draws.clear(); }
  }

  /** Intercepts writes, schedules, neighbor callbacks, light and random-tick requests. */
  static final class TrackedWorld extends fd {
    int dimension;
    TrackedWorld(fd seed, int dimension) {
      super(seed, xa.a(dimension));
      this.dimension = dimension;
    }
    @Override public boolean a(int x, int y, int z, int id, int meta) {
      int oldId = a(x, y, z), oldMeta = e(x, y, z);
      boolean changed = super.a(x, y, z, id, meta);
      if (changed) {
        EVENTS.add(PREFIX + "edit\t" + x + "\t" + y + "\t" + z + "\t"
            + oldId + "\t" + oldMeta + "\t" + id + "\t" + meta);
      }
      return changed;
    }
    @Override public void c(int x, int y, int z, int id, int delay) {
      EVENTS.add(PREFIX + "schedule\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + delay);
      super.c(x, y, z, id, delay);
    }
    @Override public void i(int x, int y, int z, int id) {
      EVENTS.add(PREFIX + "neighbor\t" + x + "\t" + y + "\t" + z + "\t" + id);
      super.i(x, y, z, id);
    }
    @Override public void j(int x, int y, int z) {
      EVENTS.add(PREFIX + "light\t" + x + "\t" + y + "\t" + z);
      super.j(x, y, z);
    }
    @Override public void b(int x, int y, int z, int a, int b, int c) {
      EVENTS.add(PREFIX + "lightupdate\t" + x + "\t" + y + "\t" + z + "\t" + a + "\t" + b + "\t" + c);
      super.b(x, y, z, a, b, c);
    }
  }

  /** Bounded scene descriptor (Java 8 compatible, no records). */
  static final class Scene {
    final String name, group, trigger, action;
    final int id, meta, dim, cx, cy, cz, ticks, radius;
    final long seed;
    final int[][] setup;
    Scene(String name, String group, String trigger, String action,
          int id, int meta, long seed, int cx, int cy, int cz, int dim,
          int ticks, int radius, int[][] setup) {
      this.name = name; this.group = group; this.trigger = trigger; this.action = action;
      this.id = id; this.meta = meta; this.seed = seed;
      this.cx = cx; this.cy = cy; this.cz = cz; this.dim = dim;
      this.ticks = ticks; this.radius = radius; this.setup = setup;
    }
  }

  static int[][] cells(int[][] values) { return values; }

  static List<Scene> scenes() {
    List<Scene> s = new ArrayList<Scene>();
    int[][] floor9 = {{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},
                      {-1,63,0,1,0},{1,63,0,1,0},
                      {-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}};
    int[][] blocked = {{0,63,0,1,0},{-1,64,0,1,0},{1,64,0,1,0},{0,64,-1,1,0},{0,64,1,1,0}};
    // ---- water: still source, flowing metadata, decay, geometry, sources ----
    s.add(new Scene("water-still-source","water","pump","",9,0,17301,0,64,0,0,1,1,
        cells(new int[][]{{0,64,0,9,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-flow-meta0","water","pump","",8,0,17302,0,64,0,0,1,1,
        cells(new int[][]{{0,64,0,8,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-flow-meta1","water","pump","",8,1,17303,0,64,0,0,1,1,
        cells(new int[][]{{0,64,0,8,1},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-flow-meta4","water","pump","",8,4,17304,0,64,0,0,1,1,
        cells(new int[][]{{0,64,0,8,4},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-flow-meta8","water","pump","",8,8,17305,0,64,0,0,1,1,
        cells(new int[][]{{0,64,0,8,8},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-decay-meta2","water","pump","",8,2,17306,0,64,0,0,1,1,blocked));
    s.add(new Scene("water-decay-meta3","water","pump","",8,3,17307,0,64,0,0,1,1,blocked));
    s.add(new Scene("water-decay-meta7","water","pump","",8,7,17308,0,64,0,0,1,1,blocked));
    s.add(new Scene("water-decay-meta9","water","pump","",8,9,17309,0,64,0,0,1,1,blocked));
    s.add(new Scene("water-decay-meta15","water","pump","",8,15,17310,0,64,0,0,1,1,blocked));
    s.add(new Scene("water-downward-column","water","pump","",8,4,17311,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,4}})));
    s.add(new Scene("water-basin","water","pump","",8,0,17312,0,64,0,0,2,1,cells(new int[][]{{0,64,0,8,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("water-ties-downhill","water","pump","",8,0,17313,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,0},{-1,64,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0},{0,63,0,1,0}})));
    s.add(new Scene("water-two-source-supported","water","pump","",8,1,17314,0,64,0,0,2,1,cells(new int[][]{{0,64,0,8,1},{-1,64,0,9,0},{1,64,0,9,0},{0,63,0,1,0},{0,64,-1,1,0},{0,64,1,1,0}})));
    s.add(new Scene("water-control-one-source","water","pump","",8,1,17315,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,1},{-1,64,0,9,0},{1,64,0,1,0},{0,63,0,1,0},{0,64,-1,1,0},{0,64,1,1,0}})));
    s.add(new Scene("water-control-unsupported","water","pump","",8,1,17316,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,1},{-1,64,0,9,0},{1,64,0,9,0},{0,64,-1,1,0},{0,64,1,1,0}})));
    s.add(new Scene("water-control-source-below","water","pump","",8,1,17317,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,1},{-1,64,0,9,0},{1,64,0,9,0},{0,63,0,9,0},{0,64,-1,1,0},{0,64,1,1,0}})));
    s.add(new Scene("water-two-tick-spread","water","pump","",8,0,17318,0,64,0,0,2,1,cells(new int[][]{{0,64,0,8,0},{-1,63,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("water-direct-flow","water","flow-tick","",8,0,17319,0,64,0,0,1,1,cells(new int[][]{{0,64,0,8,0},{-1,63,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("water-direct-still-neighbor","water","still-neighbor","",9,0,17320,0,64,0,0,1,1,cells(new int[][]{{0,64,0,9,0},{1,64,0,8,2},{-1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    // ---- lava: still source, flowing metadata, decay, downward, spread, random tick ----
    s.add(new Scene("lava-still-source","lava","pump","",11,0,17401,0,64,0,0,1,1,cells(new int[][]{{0,64,0,11,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("lava-flow-meta0","lava","pump","",10,0,17402,0,64,0,0,1,1,cells(new int[][]{{0,64,0,10,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("lava-flow-meta1","lava","pump","",10,1,17403,0,64,0,0,1,1,cells(new int[][]{{0,64,0,10,1},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("lava-flow-meta4","lava","pump","",10,4,17404,0,64,0,0,1,1,cells(new int[][]{{0,64,0,10,4},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("lava-flow-meta8","lava","pump","",10,8,17405,0,64,0,0,1,1,cells(new int[][]{{0,64,0,10,8},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    s.add(new Scene("lava-decay-meta3","lava","pump","",10,3,17406,0,64,0,0,1,1,blocked));
    s.add(new Scene("lava-downward","lava","pump","",10,4,17407,0,64,0,0,1,1,cells(new int[][]{{0,64,0,10,4}})));
    s.add(new Scene("lava-slower-overworld","lava","pump","",10,0,17408,0,64,0,0,2,1,cells(new int[][]{{0,64,0,10,0},{-1,63,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("lava-fast-nether","lava","pump","",10,0,17409,0,64,0,-1,2,1,cells(new int[][]{{0,64,0,10,0},{-1,63,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("lava-two-tick-spread","lava","pump","",10,0,17410,0,64,0,0,2,1,cells(new int[][]{{0,64,0,10,0},{-1,63,0,1,0},{1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("lava-direct-still-neighbor","lava","still-neighbor","",11,0,17411,0,64,0,0,1,1,cells(new int[][]{{0,64,0,11,0},{1,64,0,10,2},{-1,63,0,1,0},{0,63,-1,1,0},{0,63,1,1,0}})));
    s.add(new Scene("lava-random-tick","lava","random-tick","",11,0,17412,0,64,0,0,1,1,cells(new int[][]{{0,64,0,11,0},{-1,63,-1,1,0},{0,63,-1,1,0},{1,63,-1,1,0},{-1,63,0,1,0},{1,63,0,1,0},{-1,63,1,1,0},{0,63,1,1,0},{1,63,1,1,0}})));
    // ---- queues: placement, neighbor seeding, duplicates, due ordering ----
    s.add(new Scene("queue-direct-placement","queue","actions","place-flow",8,0,17501,0,64,0,0,1,1,cells(new int[][]{{0,63,0,1,0}})));
    s.add(new Scene("queue-adjacent-solid","queue","actions","place-solid",9,0,17502,0,64,0,0,0,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,9,0}})));
    s.add(new Scene("queue-support-removal","queue","actions","remove-support",9,0,17503,0,64,0,0,0,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,9,0}})));
    s.add(new Scene("queue-duplicate-requests","queue","actions","duplicate",9,0,17504,0,64,0,0,0,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,9,0}})));
    s.add(new Scene("queue-earlier-due","queue","actions","schedule-earlier",8,0,17505,0,64,0,0,1,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,8,0}})));
    s.add(new Scene("queue-later-due","queue","actions","schedule-later",8,0,17506,0,64,0,0,1,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,8,0}})));
    s.add(new Scene("queue-same-due","queue","actions","schedule-same",8,0,17507,0,64,0,0,1,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,8,0}})));
    s.add(new Scene("queue-batch-order","queue","actions","batch",8,0,17508,0,64,0,0,1,1,cells(new int[][]{{0,63,0,1,0},{0,64,0,8,0}})));
    // ---- boundaries: unloaded neighbor, edge flow, load notification, negative coords, y limit ----
    s.add(new Scene("boundary-one-unloaded-neighbor","boundary","pump","",8,0,17601,0,64,0,0,1,0,cells(new int[][]{{0,64,0,8,0},{0,63,0,1,0}})));
    s.add(new Scene("boundary-flow-into-unloaded","boundary","pump","",8,4,17602,15,64,0,0,1,0,cells(new int[][]{{15,64,0,8,4},{15,63,0,1,0}})));
    s.add(new Scene("boundary-chunk-load-notification","boundary","actions","force-load",8,0,17603,0,64,0,0,1,0,cells(new int[][]{{0,64,0,8,0},{0,63,0,1,0}})));
    s.add(new Scene("boundary-negative-coordinates","boundary","pump","",8,0,17604,-17,64,-33,0,1,1,cells(new int[][]{{-17,64,-33,8,0},{-17,63,-33,1,0}})));
    s.add(new Scene("boundary-y-limit","boundary","pump","",8,0,17605,0,64,0,0,0,1,cells(new int[][]{{0,64,0,8,0},{0,128,0,1,0},{0,-1,0,1,0},{0,63,0,1,0}})));
    return s;
  }

  static Object alloc(Class<?> c) throws Exception {
    // Reached reflectively so the source compiles against the documented Java 8 API.
    Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
    Field f = unsafeClass.getDeclaredField("theUnsafe");
    f.setAccessible(true);
    Object unsafe = f.get(null);
    Method allocate = unsafeClass.getMethod("allocateInstance", Class.class);
    return allocate.invoke(unsafe, c);
  }

  static void field(Object target, String name, Object value) throws Exception {
    Field f = fd.class.getDeclaredField(name);
    f.setAccessible(true);
    f.set(target, value);
  }

  static TrackedWorld world(Scene scene) throws Exception {
    CHUNKS.clear(); PRELOADED.clear(); EVENTS.clear(); PREFIX = "setup_";
    fd seed = (fd) alloc(fd.class);
    field(seed, "w", new Provider());
    field(seed, "t", xa.a(scene.dim));
    field(seed, "x", new ei(0L, "synthetic-memory"));
    TrackedWorld world = new TrackedWorld(seed, scene.dim);
    int baseX = scene.cx >> 4, baseZ = scene.cz >> 4;
    int radius = scene.radius;
    for (int dz = -radius; dz <= radius; dz++) {
      for (int dx = -radius; dx <= radius; dx++) {
        PRELOADED.add(key(baseX + dx, baseZ + dz));
      }
    }
    for (int dz = -radius; dz <= radius; dz++) {
      for (int dx = -radius; dx <= radius; dx++) {
        world.b((baseX + dx) << 4, (baseZ + dz) << 4);
      }
    }
    field(world, "r", new TrackedRandom(scene.seed));
    field(world, "g", (int) (scene.seed & 0x7fffffffL));
    world.x.a(0L);
    return world;
  }

  static void putAttempt(TrackedWorld w, int[] cell) {
    boolean accepted = w.a(cell[0], cell[1], cell[2], cell[3], cell[4]);
    EVENTS.add("setup_write\t" + cell[0] + "\t" + cell[1] + "\t" + cell[2] + "\t"
        + cell[3] + "\t" + cell[4] + "\t" + (accepted ? 1 : 0));
  }

  static String state(TrackedWorld w, Scene s) {
    StringBuilder b = new StringBuilder();
    for (int y = s.cy + 1; y >= s.cy - 2; y--) {
      for (int z = s.cz - 2; z <= s.cz + 2; z++) {
        for (int x = s.cx - 2; x <= s.cx + 2; x++) {
          if (b.length() > 0) b.append(';');
          b.append(x).append(',').append(y).append(',').append(z).append('=')
           .append(w.a(x, y, z)).append(':').append(w.e(x, y, z));
        }
      }
    }
    return b.toString();
  }

  static String queue(TrackedWorld world) throws Exception {
    Field f = fd.class.getDeclaredField("E");
    f.setAccessible(true);
    TreeSet<?> set = (TreeSet<?>) f.get(world);
    StringBuilder rows = new StringBuilder();
    for (Object event : set) {
      if (rows.length() > 0) rows.append(',');
      Class<?> c = event.getClass();
      for (int i = 0; i < 5; i++) {
        if (i > 0) rows.append(':');
        String name = i == 0 ? "a" : i == 1 ? "b" : i == 2 ? "c" : i == 3 ? "d" : "e";
        Field p = c.getDeclaredField(name);
        p.setAccessible(true);
        rows.append(String.valueOf(p.get(event)));
      }
    }
    return rows.toString();
  }

  static String hex(byte[] data) throws Exception {
    MessageDigest digest = MessageDigest.getInstance("SHA-256");
    byte[] hash = digest.digest(data);
    char[] table = "0123456789abcdef".toCharArray();
    StringBuilder b = new StringBuilder(hash.length * 2);
    for (byte value : hash) {
      b.append(table[(value >> 4) & 0xf]).append(table[value & 0xf]);
    }
    return b.toString();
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

  static void fromJar(Class<?> c, Path jar) throws Exception {
    Path source = Paths.get(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned jar: " + c.getName());
  }

  static byte[] capture(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    Class.forName("uu"); Class.forName("om"); Class.forName("nx");
    StringBuilder hashes = new StringBuilder();
    for (String name : CLASSES) {
      if (hashes.length() > 0) hashes.append('\t');
      hashes.append(name).append('=').append(classSha(name));
    }
    for (String name : CLASSES) fromJar(Class.forName(name), jar);
    ByteArrayOutputStream buffer = new ByteArrayOutputStream();
    PrintStream out = new PrintStream(buffer, true, "US-ASCII");
    out.println("#FLUIDS_TICK_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes.toString());
    out.println("#setup\tfd copy-constructor over Unsafe seed; synthetic wt/bf with byte-array lm chunks only; explicitly preloaded chunk set; no save/provider reads");
    out.println("#methods\tom.a(fd,int,int,int,Random); nx.b(fd,int,int,int,int); nx.a(fd,int,int,int,Random); fd.c(int,int,int,int,int); fd.i(int,int,int,int); fd.a(boolean); fd.a(int,int,int,int,int)/fd.c(IIII) raw writes");
    out.println("#bounds\tstate snapshot x,z=center+-2 y=centerY+1..centerY-2 (100 cells); at most 25 chunks and 100 state cells per scene; synthetic chunks only");
    StringBuilder registry = new StringBuilder();
    int[] ids = {8, 9, 10, 11};
    String[] labels = {"water_flow", "water_still", "lava_flow", "lava_still"};
    for (int i = 0; i < ids.length; i++) {
      if (i > 0) registry.append(';');
      registry.append(labels[i]).append('=').append(uu.m[ids[i]].getClass().getName());
      registry.append("@").append(ids[i]);
    }
    for (int i = 0; i < ids.length; i++) {
      registry.append(";rp_e[").append(ids[i]).append("]=").append(((rp) uu.m[ids[i]]).e());
      registry.append(";uu_n[").append(ids[i]).append("]=").append(uu.n[ids[i]] ? 1 : 0);
    }
    registry.append(";ln_g_water=").append(uu.m[8].bA == ln.g ? 1 : 0);
    registry.append(";ln_h_lava=").append(uu.m[10].bA == ln.h ? 1 : 0);
    out.println("#registry\t" + registry.toString());

    List<Scene> all = scenes();
    for (Scene s : all) {
      TrackedWorld w = world(s);
      Field randomField = fd.class.getDeclaredField("r");
      randomField.setAccessible(true);
      TrackedRandom random = (TrackedRandom) randomField.get(w);
      for (int[] cell : s.setup) putAttempt(w, cell);
      StringBuilder loaded = new StringBuilder();
      int baseX = s.cx >> 4, baseZ = s.cz >> 4;
      List<Long> sorted = new ArrayList<Long>(PRELOADED);
      Collections.sort(sorted);
      for (Long k : sorted) {
        if (loaded.length() > 0) loaded.append(';');
        loaded.append((int) (k >> 32)).append(',').append((int) (k & 0xffffffffL));
      }
      out.println("case\t" + s.name + "\tgroup=" + s.group + "\tid=" + s.id + "\tmeta=" + s.meta
          + "\tseed=" + s.seed + "\tcx=" + s.cx + "\tcy=" + s.cy + "\tcz=" + s.cz
          + "\tdim=" + s.dim + "\tticks=" + s.ticks + "\ttrigger=" + s.trigger + "\taction=" + (s.action.isEmpty() ? "none" : s.action));
      for (int[] cell : s.setup) {
        out.println("input\t" + cell[0] + "\t" + cell[1] + "\t" + cell[2] + "\t" + cell[3] + "\t" + cell[4]);
      }
      out.println("loaded\t" + loaded.toString());
      out.println("setup_queue\t" + queue(w));
      for (String event : EVENTS) out.println(event);

      EVENTS.clear(); random.clear(); PREFIX = "";
      int steps = s.ticks;
      if ("actions".equals(s.trigger)) {
        applyAction(w, s, out, random);
        for (String event : EVENTS) out.println("action_" + event);
        EVENTS.clear(); random.clear();
      } else if ("pump".equals(s.trigger)) {
        w.c(s.cx, s.cy, s.cz, s.id, 0);
        EVENTS.clear(); random.clear();
      } else {
        steps = 1;
      }

      for (int tick = 0; tick < steps; tick++) {
        String before = queue(w);
        long worldTime = w.x.f();
        if (!before.isEmpty()) {
          long due = Long.MAX_VALUE;
          for (String row : before.split(",")) {
            long value = Long.parseLong(row.split(":")[4]);
            if (value < due) due = value;
          }
          worldTime = due + 1L;
          w.x.a(worldTime);
        }
        out.println("queue_before\t" + before + "\tworld_time=" + worldTime);
        EVENTS.clear(); random.clear(); PREFIX = "";
        boolean pending;
        if ("pump".equals(s.trigger)) {
          pending = w.a(false);
        } else if ("flow-tick".equals(s.trigger)) {
          out.println("direct\tflow-tick\t" + s.cx + "\t" + s.cy + "\t" + s.cz + "\t" + s.id);
          ((om) uu.m[s.id]).a(w, s.cx, s.cy, s.cz, random);
          pending = false;
        } else if ("still-neighbor".equals(s.trigger)) {
          out.println("direct\tstill-neighbor\t" + s.cx + "\t" + s.cy + "\t" + s.cz + "\t" + s.id);
          ((nx) uu.m[s.id]).b(w, s.cx, s.cy, s.cz, 1);
          pending = false;
        } else if ("random-tick".equals(s.trigger)) {
          out.println("direct\trandom-tick\t" + s.cx + "\t" + s.cy + "\t" + s.cz + "\t11");
          ((nx) uu.m[11]).a(w, s.cx, s.cy, s.cz, random);
          pending = false;
        } else {
          pending = false;
        }
        out.println("step\t" + tick + "\tpending=" + (pending ? 1 : 0) + "\tqueue_after=" + queue(w));
        out.println("state\t" + state(w, s));
        for (String event : EVENTS) out.println(event);
        out.println("rng_after\t" + random.summary());
      }
      out.println("#case_end\t" + s.name);
    }
    out.flush();
    System.setOut(report);
    return buffer.toByteArray();
  }

  static void applyAction(TrackedWorld w, Scene s, PrintStream out, TrackedRandom random) {
    String action = s.action;
    if ("place-flow".equals(action)) {
      out.println("action\tplace-flow\t" + s.cx + "\t" + s.cy + "\t" + s.cz + "\t8\t0");
      w.a(s.cx, s.cy, s.cz, 8, 0);
    } else if ("place-solid".equals(action)) {
      out.println("action\tplace-solid-and-notify\t1\t64\t0\t1\t0");
      w.a(1, 64, 0, 1, 0); w.i(1, 64, 0, 1);
    } else if ("remove-support".equals(action)) {
      out.println("action\tremove-support-and-notify\t0\t63\t0\t0\t0");
      w.a(0, 63, 0, 0, 0); w.i(0, 63, 0, 0);
    } else if ("duplicate".equals(action)) {
      out.println("action\tduplicate-solid-and-notify\t1\t64\t0\t1\t0");
      w.a(1, 64, 0, 1, 0); w.i(1, 64, 0, 1);
      w.i(1, 64, 0, 1);
    } else if ("schedule-earlier".equals(action)) {
      out.println("action\tschedule\t0\t64\t0\t8\t2");
      w.c(0, 64, 0, 8, 2);
    } else if ("schedule-later".equals(action)) {
      out.println("action\tschedule\t0\t64\t0\t8\t9");
      w.c(0, 64, 0, 8, 9);
    } else if ("schedule-same".equals(action)) {
      out.println("action\tschedule\t0\t64\t0\t8\t5");
      w.c(0, 64, 0, 8, 5);
    } else if ("batch".equals(action)) {
      out.println("action\tbatch-schedule\t0\t64\t0\t8\t2,9,5");
      w.c(0, 64, 0, 8, 5); w.c(1, 64, 0, 8, 2); w.c(-1, 64, 0, 8, 9);
    } else if ("force-load".equals(action)) {
      out.println("action\tforce-load\t1\t64\t0");
      w.b(16, 0);
    }
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("FluidsTickOracle CLIENT_JAR");
    Path jar = Paths.get(args[0]).toRealPath();
    byte[] first = capture(jar), second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native fluid captures differ");
    System.out.write(first);
  }
}
