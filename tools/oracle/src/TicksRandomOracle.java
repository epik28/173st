import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Bounded native random-block-tick oracle for the pinned Beta 1.7.3 client.
 * Java 8 language/runtime compatible: no records, no List.of, no HexFormat.
 * Drives the real fd.n() on exactly one active yy chunk (P replaced by a fixed
 * AbstractSet), with synthetic in-memory byte-array lm chunks and no save,
 * disk, generator, network or GL access. Synthetic uu IDs 200 (tickable) and
 * 201 (inert) are registered before the world is created; every selection is
 * observed by temporarily routing the chunk's own IDs through a recorder,
 * and the original registry is restored after each case.
 */
public final class TicksRandomOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"fd", "qy", "yy", "uu", "gk", "ne", "lm", "ei",
                                   "wp", "he", "ni", "vl", "or", "ri", "tl", "yq", "bk"};

  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final int[] ORIGINAL_N = new int[256];
  static final uu[] ORIGINAL_M = new uu[256];
  static final List<String> DRAWS = new ArrayList<String>();
  static final List<int[]> SELECTIONS = new ArrayList<int[]>();
  static final List<String> CALLBACKS = new ArrayList<String>();
  static final List<String> EDITS = new ArrayList<String>();
  static final List<String> QUERIES = new ArrayList<String>();
  static final List<String> SPAWNS = new ArrayList<String>();

  static TrackedWorld WORLD;
  static lm CHUNK;
  static TrackedRandom RANDOM;
  static SelectionRecorder RECORDER;
  static int LAST_BRANCH_G;
  static int SELECTION_INDEX;
  static int CALLBACK_INDEX = -1;
  static boolean PREPASS;
  static boolean MUTATION_ARMED;
  static int[] MUTATION_TARGET;
  static int[] LAST_CAVE_POS;

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }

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

  static final class FixedSet extends AbstractSet<yy> {
    final yy value;
    FixedSet(int x, int z) { value = new yy(x, z); }
    public Iterator<yy> iterator() { return Collections.singleton(value).iterator(); }
    public int size() { return 1; }
    public void clear() {}
    public boolean add(yy chunk) { return false; }
  }

  static final class TrackedRandom extends Random {
    private static final long serialVersionUID = 1L;
    int draws;
    TrackedRandom(long seed) { super(seed); }
    @Override public int nextInt(int bound) {
      int value = super.nextInt(bound);
      draws++;
      String scope = bound == 8 || bound == 12000 ? "cave"
          : bound == 100000 ? "lightning"
          : bound == 16 ? "rain"
          : bound == 37 ? "callback:" + CALLBACK_INDEX : "other";
      DRAWS.add("draw\t" + scope + "\tnextInt\t" + bound + "\t" + value);
      return value;
    }
    @Override public float nextFloat() {
      float value = super.nextFloat();
      draws++;
      DRAWS.add("draw\tcave\tnextFloat\t-\t" + hex32(Float.floatToRawIntBits(value)));
      return value;
    }
  }

  static final class StubProvider extends xv {
    StubProvider() { super(); }
    @Override public kd a(int x, int z) {
      QUERIES.add("query\tbiome\t" + x + "\t" + z + "\t" + (WORLD.biomeSnow ? 1 : 0) + "\tg=" + WORLD.lcg());
      LAST_BRANCH_G = WORLD.lcg();
      return new StubBiome(WORLD.biomeSnow);
    }
  }

  static final class StubBiome extends kd {
    final boolean snow;
    StubBiome(boolean snow) { super(); this.snow = snow; }
    @Override public boolean c() { return snow; }
  }

  static final class StubPlayer extends gs {
    StubPlayer() { super((fd) null); }
    public void v() {}
  }

  static final class TrackedWorld extends fd {
    int height;
    boolean rain, thunder, lightningHit, biomeSnow;
    int caveLight;
    static final StubProvider PROVIDER = new StubProvider();
    TrackedWorld() { super((wt) null, "synthetic-memory", (xa) null, 0L); }
    int lcg() { return g; }
    void lcg(int value) { g = value; }
    @Override public xv a() { return PROVIDER; }
    @Override public boolean C() { return rain; }
    @Override public boolean B() { return thunder; }
    @Override public int e(int x, int z) {
      QUERIES.add("query\theight\t" + x + "\t" + z + "\t" + height + "\tg=" + g);
      LAST_BRANCH_G = g;
      return height;
    }
    @Override public boolean t(int x, int y, int z) {
      QUERIES.add("query\tlightning\t" + x + "\t" + y + "\t" + z + "\t" + (lightningHit ? 1 : 0) + "\tg=" + g);
      LAST_BRANCH_G = g;
      return lightningHit;
    }
    @Override public int m(int x, int y, int z) {
      QUERIES.add("query\tcave-saved\t" + x + "\t" + y + "\t" + z + "\t" + caveLight + "\tg=" + g);
      LAST_CAVE_POS = new int[]{x, y, z};
      LAST_BRANCH_G = g;
      return caveLight;
    }
    @Override public int a(eb type, int x, int y, int z) {
      QUERIES.add("query\tcave-light\t" + x + "\t" + y + "\t" + z + "\t0\tg=" + g);
      LAST_BRANCH_G = g;
      return 0;
    }
    @Override public gs a(double x, double y, double z, double radius) {
      gs player = super.a(x, y, z, radius);
      QUERIES.add("query\tplayer\t" + (int) x + "\t" + (int) y + "\t" + (int) z + "\t"
          + (player == null ? "none" : "hit") + "\tg=" + g);
      LAST_BRANCH_G = g;
      return player;
    }
    @Override public void a(double x, double y, double z, String sound, float volume, float pitch) {
      QUERIES.add("query\tsound\t" + sound + "\t" + hex32(Float.floatToRawIntBits(volume))
          + "\t" + hex32(Float.floatToRawIntBits(pitch)) + "\tg=" + g);
    }
    @Override public boolean f(int x, int y, int z, int id) {
      if (y < 0 || y > 127 || x >> 4 != CHUNK.j || z >> 4 != CHUNK.k) return false;
      int index = ((x & 15) << 11) | ((z & 15) << 7) | y;
      int before = CHUNK.b[index] & 255;
      CHUNK.b[index] = (byte) id;
      EDITS.add("edit\t" + x + "\t" + y + "\t" + z + "\t" + before + "\t" + id);
      return true;
    }
    @Override public boolean a(sn entity) {
      SPAWNS.add("spawn\tlightning\t" + floor(entity.aM) + "\t" + floor(entity.aN)
          + "\t" + floor(entity.aO));
      return true;
    }
  }

  /** Observes every fd.n selection while reproducing the original registry's RNG consumption. */
  static final class SelectionRecorder extends uu {
    SelectionRecorder() { super(0, ln.a); }
    @Override public void a(fd world, int x, int y, int z, Random random) {
      int index = SELECTION_INDEX++;
      int lx = x & 15, lz = z & 15;
      int id = CHUNK.b[(lx << 11) | (lz << 7) | y] & 255;
      int tickable = ORIGINAL_N[id] != 0 ? 1 : 0;
      int callback = tickable == 1 && ORIGINAL_M[id] != null ? 1 : 0;
      int before = RANDOM.draws;
      CALLBACK_INDEX = index;
      if (callback == 1 && (id == 200 || id == 202)) random.nextInt(37);
      if (!PREPASS && MUTATION_ARMED && index == 0 && MUTATION_TARGET != null) {
        int tx = MUTATION_TARGET[0], ty = MUTATION_TARGET[1], tz = MUTATION_TARGET[2];
        if (tx >> 4 == CHUNK.j && tz >> 4 == CHUNK.k && ty >= 0 && ty <= 127) {
          int offset = ((tx & 15) << 11) | ((tz & 15) << 7) | ty;
          int previous = CHUNK.b[offset] & 255;
          CHUNK.b[offset] = (byte) 0;
          EDITS.add("edit\t" + tx + "\t" + ty + "\t" + tz + "\t" + previous + "\t0");
        }
      }
      int after = RANDOM.draws;
      int gAfter = ((TrackedWorld) world).lcg();
      int gBefore = index == 0 ? LAST_BRANCH_G : SELECTIONS.get(index - 1)[1];
      SELECTIONS.add(new int[]{gBefore, gAfter, x, y, z, id, tickable, callback});
      if (callback == 1) CALLBACKS.add(index + "\t" + id + "\t" + x + "\t" + y + "\t" + z
          + "\t" + before + "\t" + after);
    }
  }

  static final class TickBlock extends uu {
    TickBlock(int id, boolean tickable) { super(id, ln.a); b(tickable); }
    @Override public void a(fd world, int x, int y, int z, Random random) {}
  }

  static final class Case {
    final String name;
    final int cx, cz, g0, q, height, caveLight;
    final long seed, time;
    boolean rain, thunder, lightningHit, biomeSnow;
    final List<int[]> players = new ArrayList<int[]>();
    final List<int[]> blocks = new ArrayList<int[]>();
    final List<int[]> layers = new ArrayList<int[]>();
    int[] pattern = {0};
    Case(String name, int cx, int cz, int g0, long seed, int q, long time,
         int height, boolean rain, boolean thunder, boolean lightningHit,
         boolean biomeSnow, int caveLight) {
      this.name = name; this.cx = cx; this.cz = cz; this.g0 = g0; this.seed = seed;
      this.q = q; this.time = time; this.height = height; this.rain = rain;
      this.thunder = thunder; this.lightningHit = lightningHit;
      this.biomeSnow = biomeSnow; this.caveLight = caveLight;
    }
  }

  static Case base(String name, int g0, long seed) {
    return new Case(name, 0, 0, g0, seed, 2, 0L, 64, false, false, false, false, 15);
  }

  static List<Case> cases() {
    List<Case> all = new ArrayList<Case>();
    Case air = base("air-only", 0, 0L);
    all.add(air);

    Case allTick = base("all-tickable", 1, 1L);
    allTick.pattern = new int[]{200};
    all.add(allTick);

    Case mixed = base("mixed-gate", 12345, 2L);
    mixed.pattern = new int[]{200, 201, 0};
    all.add(mixed);

    Case shared = base("shared-rng", 7, 12L);
    shared.pattern = new int[]{200};
    all.add(shared);

    Case mutate = base("callback-mutates-later", 99, 3L);
    mutate.pattern = new int[]{200};
    mutate.blocks.add(new int[]{0, 0, 0, 0});
    all.add(mutate);

    Case negative = new Case("negative-chunk", -2, 3, -987654321, 4L, 2, 0L,
        64, false, false, false, false, 15);
    negative.pattern = new int[]{200, 201, 0};
    all.add(negative);

    int[] extremes = {Integer.MIN_VALUE, Integer.MAX_VALUE, 0, -1};
    String[] labels = {"min", "max", "zero", "neg1"};
    for (int i = 0; i < extremes.length; i++) {
      Case extreme = base("lcg-extremes-" + labels[i], extremes[i], 5L + i);
      extreme.pattern = new int[]{200, 201, 0};
      all.add(extreme);
    }

    Case cave = new Case("cave-sound-trigger", 0, 0, 424242, 6L, 0, 0L,
        64, false, false, false, false, 0);
    cave.pattern = new int[]{0};
    all.add(cave);

    Case miss = new Case("cave-sound-miss", 0, 0, 424243, 7L, 0, 0L,
        64, false, false, false, false, 0);
    miss.pattern = new int[]{0};
    miss.players.add(new int[]{100, 64, 0});
    all.add(miss);

    Case none = base("weather-no-trigger", 555, 0L);
    none.pattern = new int[]{0};
    all.add(none);

    Case rain = base("rain-branch", 777, 12L);
    rain.pattern = new int[]{0};
    rain.rain = true;
    rain.biomeSnow = true;
    rain.layers.add(new int[]{63, 201});
    rain.blocks.add(new int[]{0, 0, 0, 78});
    all.add(rain);

    Case lightning = base("lightning-branch", 888, 49501L);
    lightning.pattern = new int[]{0};
    lightning.rain = true;
    lightning.thunder = true;
    lightning.lightningHit = true;
    all.add(lightning);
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

  static void register() throws Exception {
    if (REGISTERED) return;
    REGISTERED = true;
    uu.m[200] = new TickBlock(200, true);
    uu.n[200] = true;
    uu.m[201] = new TickBlock(201, false);
    uu.n[201] = false;
    for (int id = 0; id < 256; id++) {
      ORIGINAL_N[id] = uu.n[id] ? 1 : 0;
      ORIGINAL_M[id] = uu.m[id];
    }
    RECORDER = (SelectionRecorder) alloc(SelectionRecorder.class);
    field(RECORDER, uu.class, "bA", ln.n);
    field(RECORDER, uu.class, "bn", Integer.valueOf(0));
  }

  static TrackedWorld world(Case test) throws Exception {
    CHUNKS.clear();
    TrackedWorld world = (TrackedWorld) alloc(TrackedWorld.class);
    for (String name : new String[]{"C", "b", "D", "c", "G", "d", "e", "K", "R", "u"}) {
      try { field(world, fd.class, name, new ArrayList<Object>()); } catch (NoSuchFieldException ignored) {}
    }
    field(world, fd.class, "E", new TreeSet<Object>());
    field(world, fd.class, "F", new HashSet<Object>());
    field(world, fd.class, "P", new FixedSet(test.cx, test.cz));
    field(world, fd.class, "Q", Integer.valueOf(test.q));
    field(world, fd.class, "m", Integer.valueOf(0));
    field(world, fd.class, "o", Boolean.FALSE);
    field(world, fd.class, "B", Boolean.FALSE);
    field(world, fd.class, "a", Boolean.FALSE);
    field(world, fd.class, "q", Integer.valueOf(0));
    field(world, fd.class, "v", new Provider());
    field(world, fd.class, "t", xa.a(0));
    ei info = new ei(0L, "synthetic-memory");
    info.a(test.time);
    field(world, fd.class, "x", info);
    world.height = test.height;
    world.rain = test.rain;
    world.thunder = test.thunder;
    world.lightningHit = test.lightningHit;
    world.biomeSnow = test.biomeSnow;
    world.caveLight = test.caveLight;
    List<Object> players = new ArrayList<Object>();
    for (int[] position : test.players) {
      StubPlayer player = (StubPlayer) alloc(StubPlayer.class);
      player.aM = position[0] + 0.5;
      player.aN = position[1] + 0.5;
      player.aO = position[2] + 0.5;
      players.add(player);
    }
    field(world, fd.class, "d", players);
    for (int dx = -1; dx <= 1; dx++) for (int dz = -1; dz <= 1; dz++) {
      CHUNKS.put(key(test.cx + dx, test.cz + dz), new lm(world, new byte[32768], test.cx + dx, test.cz + dz));
    }
    CHUNK = CHUNKS.get(key(test.cx, test.cz));
    for (int index = 0; index < CHUNK.b.length; index++) {
      int lx = index >> 11, lz = (index >> 7) & 15, ly = index & 127;
      int id = test.pattern[(lx + ly + lz) % test.pattern.length];
      CHUNK.b[index] = (byte) id;
    }
    for (int[] layer : test.layers) {
      int y = layer[0], id = layer[1];
      for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) {
        CHUNK.b[(x << 11) | (z << 7) | y] = (byte) id;
      }
    }
    for (int[] block : test.blocks) {
      int x = block[0], y = block[1], z = block[2], id = block[3];
      if (x >> 4 != test.cx || z >> 4 != test.cz || y < 0 || y > 127) {
        throw new IllegalArgumentException("block outside active chunk");
      }
      CHUNK.b[((x & 15) << 11) | ((z & 15) << 7) | y] = (byte) id;
    }
    RANDOM = new TrackedRandom(test.seed);
    field(world, fd.class, "r", RANDOM);
    world.lcg(test.g0);
    WORLD = world;
    return world;
  }

  static Map<Integer, Object[]> tamper() {
    Map<Integer, Object[]> saved = new TreeMap<Integer, Object[]>();
    Set<Integer> present = new TreeSet<Integer>();
    for (byte value : CHUNK.b) present.add(Integer.valueOf(value & 255));
    for (Integer id : present) {
      saved.put(id, new Object[]{Boolean.valueOf(uu.n[id.intValue()]), uu.m[id.intValue()]});
      uu.n[id.intValue()] = true;
      uu.m[id.intValue()] = RECORDER;
    }
    return saved;
  }

  static void restore(Map<Integer, Object[]> saved) {
    for (Map.Entry<Integer, Object[]> entry : saved.entrySet()) {
      uu.n[entry.getKey().intValue()] = ((Boolean) entry.getValue()[0]).booleanValue();
      uu.m[entry.getKey().intValue()] = (uu) entry.getValue()[1];
    }
  }

  static void resetRun(Case test) throws Exception {
    for (int index = 0; index < CHUNK.b.length; index++) {
      int lx = index >> 11, lz = (index >> 7) & 15, ly = index & 127;
      CHUNK.b[index] = (byte) test.pattern[(lx + ly + lz) % test.pattern.length];
    }
    for (int[] layer : test.layers) {
      for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) {
        CHUNK.b[(x << 11) | (z << 7) | layer[0]] = (byte) layer[1];
      }
    }
    for (int[] block : test.blocks) {
      CHUNK.b[((block[0] & 15) << 11) | ((block[2] & 15) << 7) | block[1]] = (byte) block[3];
    }
    RANDOM = new TrackedRandom(test.seed);
    field(WORLD, fd.class, "r", RANDOM);
    WORLD.lcg(test.g0);
    field(WORLD, fd.class, "Q", Integer.valueOf(test.q));
    DRAWS.clear();
    SELECTIONS.clear();
    CALLBACKS.clear();
    EDITS.clear();
    QUERIES.clear();
    SPAWNS.clear();
    SELECTION_INDEX = 0;
    CALLBACK_INDEX = -1;
    LAST_BRANCH_G = test.g0;
  }

  static List<Object> playerList(List<int[]> positions) throws Exception {
    List<Object> players = new ArrayList<Object>();
    for (int[] position : positions) {
      StubPlayer player = (StubPlayer) alloc(StubPlayer.class);
      player.aM = position[0] + 0.5;
      player.aN = position[1] + 0.5;
      player.aO = position[2] + 0.5;
      players.add(player);
    }
    return players;
  }

  static void runCase(Case test, PrintStream out) throws Exception {
    TrackedWorld world = world(test);
    if (test.name.equals("cave-sound-trigger")) {
      field(world, fd.class, "d", new ArrayList<Object>());
      PREPASS = true;
      resetRun(test);
      world.n();
      int[] cave = LAST_CAVE_POS.clone();
      test.players.add(new int[]{cave[0] + 6, cave[1], cave[2]});
      field(world, fd.class, "d", playerList(test.players));
      resetRun(test);
      PREPASS = false;
    }
    out.println("case\t" + test.name + "\tchunk=" + test.cx + "," + test.cz
        + "\tg0=" + test.g0 + "\tseed=" + test.seed + "\tq=" + test.q + "\ttime=" + test.time
        + "\tplayers=" + playersText(test) + "\theight=" + test.height
        + "\train=" + (test.rain ? 1 : 0) + "\tthunder=" + (test.thunder ? 1 : 0)
        + "\tlightning=" + (test.lightningHit ? 1 : 0)
        + "\tbiome_snow=" + (test.biomeSnow ? 1 : 0) + "\tcave_light=" + test.caveLight);
    out.println("pattern\t" + patternText(test.pattern));
    for (int[] layer : test.layers) out.println("layer\t" + layer[0] + "\t" + layer[1]);
    for (int[] block : test.blocks) out.println("block\t" + block[0] + "\t" + block[1] + "\t" + block[2] + "\t" + block[3]);
    out.println("chunk_sha256\t" + hex(CHUNK.b));

    Map<Integer, Object[]> saved = tamper();
    try {
      PREPASS = false;
      MUTATION_ARMED = false;
      MUTATION_TARGET = null;
      resetRun(test);
      if (test.name.equals("callback-mutates-later")) {
        PREPASS = true;
        MUTATION_ARMED = false;
        world.n();
        int[] target = null;
        for (int i = 1; i < SELECTIONS.size(); i++) {
          if (SELECTIONS.get(i)[5] == 200) { target = SELECTIONS.get(i); break; }
        }
        if (target == null) throw new IllegalStateException("no later sand selection to mutate");
        MUTATION_TARGET = new int[]{target[2], target[3], target[4]};
        resetRun(test);
        PREPASS = false;
        MUTATION_ARMED = true;
      }
      world.n();
    } finally {
      restore(saved);
    }

    for (int i = 0; i < SELECTIONS.size(); i++) {
      int[] selection = SELECTIONS.get(i);
      out.println("selection\t" + i + "\t" + selection[0] + "\t" + selection[1]
          + "\t" + selection[2] + "\t" + selection[3] + "\t" + selection[4] + "\t" + selection[5]
          + "\t" + selection[6] + "\t" + selection[7]);
    }
    for (String draw : DRAWS) out.println(draw);
    for (String callback : CALLBACKS) out.println("callback\t" + callback);
    for (String edit : EDITS) out.println(edit);
    for (String query : QUERIES) out.println(query);
    for (String spawn : SPAWNS) out.println(spawn);
    out.println("state\tg=" + world.lcg() + "\tq=" + read(world, fd.class, "Q")
        + "\tdraws=" + RANDOM.draws + "\tchunk_sha256=" + hex(CHUNK.b));
  }

  static String playersText(Case test) {
    StringBuilder builder = new StringBuilder();
    for (int[] player : test.players) {
      if (builder.length() > 0) builder.append(';');
      builder.append(player[0]).append(',').append(player[1]).append(',').append(player[2]);
    }
    return builder.toString();
  }

  static String patternText(int[] pattern) {
    StringBuilder builder = new StringBuilder();
    for (int i = 0; i < pattern.length; i++) { if (i > 0) builder.append(','); builder.append(pattern[i]); }
    return builder.toString();
  }

  static byte[] capture(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    try {
      Class.forName("uu");
      Class.forName("jl");
      register();
      StringBuilder hashes = new StringBuilder();
      for (String name : CLASSES) {
        if (hashes.length() > 0) hashes.append('\t');
        hashes.append(name).append('=').append(classSha(name));
      }
      for (String name : CLASSES) fromJar(Class.forName(name), jar);
      ByteArrayOutputStream buffer = new ByteArrayOutputStream();
      PrintStream out = new PrintStream(buffer, true, "US-ASCII");
      out.println("#TICKS_RANDOM_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes);
      out.println("#setup\tUnsafe fd with synthetic cl; byte-array lm chunks; P replaced by one-element AbstractSet; r is a recording java.util.Random; no save/provider reads");
      out.println("#methods\tfd.n(); lm.a(III)/b(III)/a(eb,III); fd.e(II)/m(III)/a(eb,III)/a(DDDD)/t(III)/C()/B()/a(sn)/f(IIII); uu.a(fd,III,Random)");
      out.println("#observation\tevery selection is routed through a recorder that reproduces the original uu.n/uu.m RNG consumption; the registry is restored after each case");
      for (Case test : cases()) runCase(test, out);
      out.flush();
      return buffer.toByteArray();
    } finally {
      System.setOut(report);
    }
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("TicksRandomOracle CLIENT_JAR");
    Path jar = Paths.get(args[0]).toRealPath();
    byte[] first = capture(jar);
    byte[] second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native random captures differ");
    System.out.write(first);
  }
}
