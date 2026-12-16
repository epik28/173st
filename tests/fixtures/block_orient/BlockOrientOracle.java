import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/**
 * Native special-block placement probe against disposable byte-array chunks only.
 *
 * For every case the controller path {@code ob.a(gs, fd, iz, x, y, z, side)} is
 * executed once, and a second fresh world replays the metadata pipeline the
 * controller uses ({@code world.b} + {@code Block.e(onBlockPlaced)} +
 * {@code Block.a(onBlockAdded)}) so the pure orientation rule is visible
 * separately from later neighbour side effects. No world is constructed from
 * disk and nothing is written outside the in-memory chunk arrays.
 */
public final class BlockOrientOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

  static final class DummyPlayer extends gs {
    DummyPlayer() { super(null); }
    public void v() {}
    public void a(vr sound, int count) {}
  }

  static Object alloc(Class<?> c) throws Exception {
    Field f = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
    f.setAccessible(true);
    return ((sun.misc.Unsafe) f.get(null)).allocateInstance(c);
  }

  static final class Provider implements wt {
    final Map<Long, lm> chunks = new HashMap<>();
    static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }
    public ei c() { return null; }
    public void b() {}
    public bf a(xa d) {
      return new bf() {
        public lm a(fd w, int x, int z) {
          return chunks.computeIfAbsent(key(x, z), k -> new lm(w, new byte[32768], x, z));
        }
        public void a(fd w, lm c) { chunks.put(key(c.j, c.k), c); }
        public void b(fd w, lm c) { chunks.put(key(c.j, c.k), c); }
        public void a() {}
        public void b() {}
      };
    }
    public void a(ei d, List l) {}
    public void a(ei d) {}
    public File a(String s) { return null; }
  }

  static fd world(Provider p) throws Exception {
    fd seed = (fd) alloc(fd.class);
    Field f = fd.class.getDeclaredField("w"); f.setAccessible(true); f.set(seed, p);
    f = fd.class.getDeclaredField("t"); f.setAccessible(true); f.set(seed, xa.a(0));
    f = fd.class.getDeclaredField("x"); f.setAccessible(true); f.set(seed, new ei(0L, "memory"));
    return fd.class.getConstructor(fd.class, xa.class).newInstance(seed, xa.a(0));
  }

  static void put(fd w, int x, int y, int z, int id, int meta) {
    if (y < 0 || y > 127) throw new IllegalArgumentException("setup y out of range");
    lm c = w.b(x >> 4, z >> 4);
    if (c.a(x & 15, y, z & 15) == id && c.b(x & 15, y, z & 15) == meta) return;
    if (!c.a(x & 15, y, z & 15, id, meta))
      throw new IllegalStateException("native setup rejected block at " + x + "," + y + "," + z + " id=" + id);
  }

  static String state(Provider p, int x, int y, int z) {
    lm c = p.chunks.get(Provider.key(x >> 4, z >> 4));
    return c == null ? "unloaded" : c.a(x & 15, y, z & 15) + ":" + c.b(x & 15, y, z & 15);
  }

  static final int[][] CROSS = {{0,0,0},{1,0,0},{-1,0,0},{0,1,0},{0,-1,0},{0,0,1},{0,0,-1}};

  static String cross(Provider p, int x, int y, int z) {
    StringJoiner j = new StringJoiner(",");
    for (int[] o : CROSS) j.add(o[0] + ":" + o[1] + ":" + o[2] + "=" + state(p, x + o[0], y + o[1], z + o[2]));
    return j.toString();
  }

  static final int[] IDS = {27,28,36,44,50,53,54,59,60,64,65,66,67,70,71,72,75,76,78,81,85,90};
  static final int[] SIDES = {0,1,2,3,4,5};
  static final int[] YAWS = {0,90,180,270};
  static final int[] PITCHES = {-90,0,90};
  static final String[] NEIGHBORS = {"air","solid_below","sand_below","same_target"};

  static int[] damages(int id) { return id == 44 ? new int[]{0,1,2} : new int[]{0}; }

  record Case(String id, int item, int damage, int side, int yaw, int pitch, String neighbor) {}

  static List<Case> cases() {
    List<Case> out = new ArrayList<>();
    for (int item : IDS) for (int damage : damages(item)) for (int side : SIDES)
      for (int yaw : YAWS) for (int pitch : PITCHES)
        out.add(new Case("b"+item+"_d"+damage+"_s"+side+"_y"+yaw+"_p"+pitch+"_nair",
                         item, damage, side, yaw, pitch, "air"));
    for (int item : IDS) for (int damage : damages(item)) for (int side : SIDES)
      for (String neighbor : NEIGHBORS) {
        if (neighbor.equals("air")) continue;
        // side 1 places into the cell above the clicked stone: a "below" variant
        // would overwrite the aimed block, so those combinations are not generated.
        if (side == 1 && (neighbor.equals("solid_below") || neighbor.equals("sand_below"))) continue;
        out.add(new Case("b"+item+"_d"+damage+"_s"+side+"_y0_p0_n"+neighbor,
                         item, damage, side, 0, 0, neighbor));
      }
    return out;
  }

  static int[] adjacent(int side, int x, int y, int z) {
    return switch (side) {
      case 0 -> new int[]{x, y-1, z};
      case 1 -> new int[]{x, y+1, z};
      case 2 -> new int[]{x, y, z-1};
      case 3 -> new int[]{x, y, z+1};
      case 4 -> new int[]{x-1, y, z};
      case 5 -> new int[]{x+1, y, z};
      default -> throw new IllegalArgumentException();
    };
  }

  static void neighbor(fd w, int[] t, Case c) {
    switch (c.neighbor) {
      case "air" -> {}
      case "solid_below" -> put(w, t[0], t[1]-1, t[2], 1, 0);
      case "sand_below" -> put(w, t[0], t[1]-1, t[2], 12, 0);
      case "same_target" -> put(w, t[0], t[1], t[2], c.item, 0);
      default -> throw new IllegalArgumentException("unknown neighbour " + c.neighbor);
    }
  }

  static DummyPlayer player(int yaw, int pitch) throws Exception {
    DummyPlayer player = (DummyPlayer) alloc(DummyPlayer.class);
    sn.class.getField("aS").setFloat(player, yaw);
    sn.class.getField("aT").setFloat(player, pitch);
    return player;
  }

  static void checkFace(fd w, Case c, int cx, int cy, int cz) {
    double sx = cx + .5, sy = cy + .5, sz = cz + .5;
    switch (c.side) {
      case 0 -> sy = cy - 2; case 1 -> sy = cy + 2; case 2 -> sz = cz - 2;
      case 3 -> sz = cz + 2; case 4 -> sx = cx - 2; case 5 -> sx = cx + 2;
      default -> throw new IllegalArgumentException();
    }
    vf hit = w.a(bt.a(sx, sy, sz), bt.a(cx + .5, cy + .5, cz + .5), false, false);
    if (hit == null || hit.b != cx || hit.c != cy || hit.d != cz || hit.e != c.side)
      throw new IllegalStateException("raycast does not return the requested full-cube face for " + c.id);
  }

  static String row(Case c) throws Exception {
    int cx = 8, cy = 10, cz = 8;
    int[] t = adjacent(c.side, cx, cy, cz);

    // 1. The real controller action.
    Provider p = new Provider();
    fd w = world(p);
    put(w, cx, cy, cz, 1, 0);
    DummyPlayer player = player(c.yaw, c.pitch);
    checkFace(w, c, cx, cy, cz);
    neighbor(w, t, c);
    iz stack = new iz(uu.m[c.item], 1);
    Field damageField = iz.class.getDeclaredField("d");
    damageField.setAccessible(true);
    damageField.setInt(stack, c.damage);
    ob controller = (ob) alloc(ob.class);
    String before = cross(p, t[0], t[1], t[2]);
    String clickedBefore = state(p, cx, cy, cz);
    int countBefore = stack.a, damageBefore = stack.i();
    boolean accepted = controller.a(player, w, stack, cx, cy, cz, c.side);
    String after = cross(p, t[0], t[1], t[2]);

    // 2. The metadata pipeline alone on a fresh world.
    Provider q = new Provider();
    fd v = world(q);
    put(v, cx, cy, cz, 1, 0);
    neighbor(v, t, c);
    DummyPlayer probePlayer = player(c.yaw, c.pitch);
    gm item = stack.a();
    int placedMeta = ((ck) item).b(c.damage);
    v.b(t[0], t[1], t[2], c.item, placedMeta);
    uu.m[c.item].e(v, t[0], t[1], t[2], c.side);
    String metaPlaced = state(q, t[0], t[1], t[2]);
    uu.m[c.item].a(v, t[0], t[1], t[2], probePlayer);
    String metaAdded = state(q, t[0], t[1], t[2]);
    String upperAdded = state(q, t[0], t[1] + 1, t[2]);

    return String.join("\t", c.id, Integer.toString(c.item), Integer.toString(c.damage),
      Integer.toString(c.side), Integer.toString(c.yaw), Integer.toString(c.pitch), c.neighbor,
      clickedBefore, Boolean.toString(accepted),
      state(p, t[0], t[1], t[2]), state(p, t[0], t[1] + 1, t[2]), state(p, t[0], t[1] - 1, t[2]),
      Integer.toString(countBefore), Integer.toString(stack.a),
      Integer.toString(damageBefore), Integer.toString(stack.i()),
      metaPlaced, metaAdded, upperAdded, before, after);
  }

  static byte[] capture(Path jar) throws Exception {
    if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("pinned client JAR mismatch");
    PrintStream report = System.out;
    System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu");
    Class.forName("gm");
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    PrintStream out = new PrintStream(bytes, true, "US-ASCII");
    out.println("#BLOCK_ORIENT_NATIVE\t1\t" + JAR_SHA);
    out.println("#id\titem\tdamage\tside\tyaw\tpitch\tneighbor\tclicked_before\taccepted\ttarget_after\tabove_after\tbelow_after\tstack_before\tstack_after\tdamage_before\tdamage_after\tmeta_placed\tmeta_added\tupper_added\tbefore\tafter");
    for (Case c : cases()) out.println(row(c));
    out.flush();
    System.setOut(report);
    return bytes.toByteArray();
  }

  static String sha(byte[] data) throws Exception {
    return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(data));
  }

  static String classSha(Class<?> c) throws Exception {
    try (InputStream in = c.getResourceAsStream("/" + c.getName().replace('.', '/') + ".class")) {
      return sha(in.readAllBytes());
    }
  }

  static Map<String, String> classHashes(Path jar) throws Exception {
    Map<String, String> classes = new LinkedHashMap<>();
    for (Class<?> c : new Class<?>[]{fd.class, lm.class, uu.class, gm.class, ck.class, en.class,
                                    iz.class, ob.class, gs.class, sn.class}) {
      Path source = Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if (!source.equals(jar)) throw new IOException("native class not loaded from pinned JAR: " + c.getName());
      classes.put(c.getName(), classSha(c));
    }
    return classes;
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("BlockOrientOracle CLIENT_JAR");
    Path jar = Path.of(args[0]).toRealPath();
    byte[] first = capture(jar), second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native placement capture is not repeatable");
    System.out.write(first);
    Map<String, String> classes = classHashes(jar);
    System.err.println("{\"jar_sha256\":\"" + JAR_SHA + "\",\"classes\":" + json(classes) +
      ",\"native_cases\":" + cases().size() + ",\"captures\":2,\"repeat_identical\":true," +
      "\"world_constructors\":0,\"save_access\":false," +
      "\"rotation_fields\":{\"yaw\":\"sn.aS\",\"pitch\":\"sn.aT\"}," +
      "\"controller\":\"native ob.a(gs,fd,iz,x,y,z,side); dummy gs overrides sound only\"," +
      "\"notes\":\"disposable byte-array chunks only; no source world, save or Prism instance is touched\"}");
  }

  static String json(Map<String, String> m) {
    StringJoiner j = new StringJoiner(",", "{", "}");
    m.forEach((k, v) -> j.add("\"" + k + "\":\"" + v + "\""));
    return j.toString();
  }
}
