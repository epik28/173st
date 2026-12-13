import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Bounded native redstone oracle for the pinned Beta 1.7.3 client (Java 8).
 * Drives real fd/uu block logic on synthetic in-memory lm chunks; no save,
 * disk world, generator, network or GL access. TrackedWorld records exactly
 * the fd side-effect methods named in REDSTONE-001-C01, in native order.
 */
public final class RedstoneOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] CLASSES = {"fd", "lm", "uu", "sm", "db", "wo", "jq", "xr", "oi", "bv", "le", "xq", "az", "uk", "ut", "h"};
  static final String SETUP_LINE = "#setup\tUnsafe TrackedWorld extends fd; synthetic cl provider; lm(fd,cx,cz) chunks x,z=-1..1 init via lm.c()+fd.j() drain; watched cells from place/tileinv/setblock/tileset plus non-air in x,z=-7..7 y=60..68; db.b and sm.b cleared per case; az.b=world Random; no save/disk/gl";
  static final String METHODS_LINE = "#methods\tfd.c(IIIII); fd.f/b setblock-on-change; fd.d(IIII) setmeta; fd.e(IIII) rawmeta; fd.i(IIII) notify; fd.d(IIIII) blockevent; fd.a(gs,IIIII) playevent; fd.e(IIIII) blockfx; fd.a(DDDStringFF) sound; fd.a(String,DDDDDD) fx; fd.b(sn) spawn-record; fd.a(III,ow)/fd.p(III) tileset/removetile; fd.b(sn,eq)/fd.a(Class,eq) entityquery; uu.a activate/tickblock; fd.a(Z) pump; TrackedRandom.next(bits)";
  static final String BOUNDS_LINE = "#bounds\tplace<=64 steps<=40 events/step<=512 queue<=1005 chunks=-1..1 cells x,z=-7..7 y=60..68";

  static final Map<Long, lm> CHUNKS = new HashMap<Long, lm>();
  static final List<String> EVENTS = new ArrayList<String>();
  static final Map<String, Integer> TOTALS = new TreeMap<String, Integer>();
  static final TreeSet<Cell> WATCHED = new TreeSet<Cell>();
  static final TreeMap<Cell, ow> TILES = new TreeMap<Cell, ow>();
  static TrackedRandom RANDOM;
  static TrackedWorld WORLD;
  static DummyPlayer PLAYER;
  static DummyEntity SENTINEL;
  static boolean RECORDING;
  static String TOKEN = "none";

  static long key(int x, int z) { return ((long) x << 32) ^ (z & 0xffffffffL); }

  static final class Cell implements Comparable<Cell> {
    final int x, y, z;
    Cell(int x, int y, int z) { this.x = x; this.y = y; this.z = z; }
    public int compareTo(Cell o) {
      if (x != o.x) return x < o.x ? -1 : 1;
      if (y != o.y) return y < o.y ? -1 : 1;
      if (z != o.z) return z < o.z ? -1 : 1;
      return 0;
    }
    public boolean equals(Object o) { return o instanceof Cell && compareTo((Cell) o) == 0; }
    public int hashCode() { return (x * 31 + y) * 31 + z; }
    public String toString() { return x + "," + y + "," + z; }
  }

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

  /** Every java.util.Random entry point funnels here; records raw next(bits). */
  static final class TrackedRandom extends Random {
    private static final long serialVersionUID = 1L;
    int draws;
    TrackedRandom(long seed) { super(seed); }
    @Override protected int next(int bits) {
      int value = super.next(bits);
      draws++;
      if (RECORDING) {
        EVENTS.add("event\tdraw\t" + bits + "\t" + value);
        count("draw");
      }
      return value;
    }
  }

  static final class DummyPlayer extends gs {
    DummyPlayer() { super(null); }
    public void v() {}
    public void a(vr sound, int count) {}
  }

  static final class DummyEntity extends sn {
    DummyEntity() { super(null); }
    protected void b() {}
    protected void a(nu nbt) {}
    protected void b(nu nbt) {}
  }

  static void count(String name) {
    Integer p = TOTALS.get(name);
    TOTALS.put(name, Integer.valueOf(p == null ? 1 : p.intValue() + 1));
  }

  static void record(String kind, String row) {
    if (!RECORDING) return;
    EVENTS.add(row);
    count(kind);
  }

  static String hex32(int v) {
    char[] t = "0123456789abcdef".toCharArray();
    char[] o = new char[8];
    for (int i = 7; i >= 0; i--) { o[i] = t[v & 15]; v >>>= 4; }
    return new String(o);
  }

  static String hex64(long v) {
    char[] t = "0123456789abcdef".toCharArray();
    char[] o = new char[16];
    for (int i = 15; i >= 0; i--) { o[i] = t[(int) (v & 15)]; v >>>= 4; }
    return new String(o);
  }

  static String slotsOf(az tile) {
    StringBuilder b = new StringBuilder();
    for (int i = 0; i < 9; i++) {
      if (i > 0) b.append(',');
      iz s = tile.f_(i);
      if (s == null) b.append('-');
      else b.append(s.c).append(':').append(s.a).append(':').append(s.i());
    }
    return b.toString();
  }

  static String tilePayload(ow tile) throws Exception {
    if (tile instanceof uk) {
      uk u = (uk) tile;
      Field kf = uk.class.getDeclaredField("k"); kf.setAccessible(true);
      Field lf = uk.class.getDeclaredField("l"); lf.setAccessible(true);
      return u.a() + "\t" + u.e() + "\t" + u.d() + "\t" + (u.b() ? 1 : 0) + "\t" + (u.k() ? 1 : 0)
          + "\t" + hex32(Float.floatToRawIntBits(kf.getFloat(u)))
          + "\t" + hex32(Float.floatToRawIntBits(lf.getFloat(u)));
    }
    if (tile instanceof az) return slotsOf((az) tile);
    return "-";
  }

  static String tilePayloadColon(ow tile) throws Exception {
    if (tile instanceof uk) {
      uk u = (uk) tile;
      Field kf = uk.class.getDeclaredField("k"); kf.setAccessible(true);
      Field lf = uk.class.getDeclaredField("l"); lf.setAccessible(true);
      return u.a() + ":" + u.e() + ":" + u.d() + ":" + (u.b() ? 1 : 0) + ":" + (u.k() ? 1 : 0)
          + ":" + hex32(Float.floatToRawIntBits(kf.getFloat(u)))
          + ":" + hex32(Float.floatToRawIntBits(lf.getFloat(u)));
    }
    if (tile instanceof az) return slotsOf((az) tile);
    return "-";
  }

  static boolean tokenPresent(String query) {
    if ("none".equals(TOKEN)) return false;
    if ("any".equals(TOKEN)) return true;
    if ("mob".equals(TOKEN)) return ("b".equals(query) || "ls".equals(query));
    if ("player".equals(TOKEN)) return ("b".equals(query) || "gs".equals(query));
    return false;
  }

  static String eqBits(eq box) {
    return hex64(Double.doubleToRawLongBits(box.a)) + "\t" + hex64(Double.doubleToRawLongBits(box.b))
        + "\t" + hex64(Double.doubleToRawLongBits(box.c)) + "\t" + hex64(Double.doubleToRawLongBits(box.d))
        + "\t" + hex64(Double.doubleToRawLongBits(box.e)) + "\t" + hex64(Double.doubleToRawLongBits(box.f));
  }

  static List<Object> scripted(String query) {
    List<Object> out = new ArrayList<Object>();
    if (tokenPresent(query)) out.add(SENTINEL);
    return out;
  }

  /** Records exactly the fd methods listed in REDSTONE-001-C01. */
  static final class TrackedWorld extends fd {
    TrackedWorld() { super((wt) null, "synthetic-memory", (xa) null, 0L); }

    @Override public void c(int x, int y, int z, int id, int delay) {
      record("schedule", "event\tschedule\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + delay);
      super.c(x, y, z, id, delay);
    }
    @Override public boolean f(int x, int y, int z, int id) {
      if (super.a(x, y, z) != id) {
        record("setblock", "event\tsetblock\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t0");
        if (RECORDING) WATCHED.add(new Cell(x, y, z));
      }
      return super.f(x, y, z, id);
    }
    @Override public boolean b(int x, int y, int z, int id, int meta) {
      if (super.a(x, y, z) != id || super.e(x, y, z) != meta) {
        record("setblock", "event\tsetblock\t" + x + "\t" + y + "\t" + z + "\t" + id + "\t" + meta);
        if (RECORDING) WATCHED.add(new Cell(x, y, z));
      }
      return super.b(x, y, z, id, meta);
    }
    @Override public void d(int x, int y, int z, int meta) {
      record("setmeta", "event\tsetmeta\t" + x + "\t" + y + "\t" + z + "\t" + meta);
      super.d(x, y, z, meta);
    }
    @Override public boolean e(int x, int y, int z, int meta) {
      record("rawmeta", "event\trawmeta\t" + x + "\t" + y + "\t" + z + "\t" + meta);
      return super.e(x, y, z, meta);
    }
    @Override public void i(int x, int y, int z, int id) {
      record("notify", "event\tnotify\t" + x + "\t" + y + "\t" + z + "\t" + id);
      super.i(x, y, z, id);
    }
    @Override public void d(int x, int y, int z, int a, int b) {
      record("blockevent", "event\tblockevent\t" + x + "\t" + y + "\t" + z + "\t" + a + "\t" + b);
      super.d(x, y, z, a, b);
    }
    @Override public void a(gs player, int id, int x, int y, int z, int param) {
      record("playevent", "event\tplayevent\t" + (player == null ? "null" : player.getClass().getSimpleName())
          + "\t" + id + "\t" + x + "\t" + y + "\t" + z + "\t" + param);
      super.a(player, id, x, y, z, param);
    }
    @Override public void e(int id, int x, int y, int z, int param) {
      record("blockfx", "event\tblockfx\t" + id + "\t" + x + "\t" + y + "\t" + z + "\t" + param);
      super.e(id, x, y, z, param);
    }
    @Override public void a(double x, double y, double z, String name, float vol, float pitch) {
      record("sound", "event\tsound\t" + name + "\t" + hex64(Double.doubleToRawLongBits(x))
          + "\t" + hex64(Double.doubleToRawLongBits(y)) + "\t" + hex64(Double.doubleToRawLongBits(z))
          + "\t" + hex32(Float.floatToRawIntBits(vol)) + "\t" + hex32(Float.floatToRawIntBits(pitch)));
      super.a(x, y, z, name, vol, pitch);
    }
    @Override public void a(String name, double a1, double a2, double a3, double a4, double a5, double a6) {
      record("fx", "event\tfx\t" + name + "\t" + hex64(Double.doubleToRawLongBits(a1))
          + "\t" + hex64(Double.doubleToRawLongBits(a2)) + "\t" + hex64(Double.doubleToRawLongBits(a3))
          + "\t" + hex64(Double.doubleToRawLongBits(a4)) + "\t" + hex64(Double.doubleToRawLongBits(a5))
          + "\t" + hex64(Double.doubleToRawLongBits(a6)));
      super.a(name, a1, a2, a3, a4, a5, a6);
    }
    @Override public boolean b(sn entity) {
      String row = "event\tspawn\t" + entity.getClass().getSimpleName()
          + "\t" + hex64(Double.doubleToRawLongBits(entity.aM))
          + "\t" + hex64(Double.doubleToRawLongBits(entity.aN))
          + "\t" + hex64(Double.doubleToRawLongBits(entity.aO));
      if (entity instanceof hl) {
        iz stack = ((hl) entity).a;
        row += "\t" + stack.c + "\t" + stack.a + "\t" + stack.i();
      }
      record("spawn", row);
      return true;
    }
    @Override public void a(int x, int y, int z, ow tile) {
      try {
        record("tileset", "event\ttileset\t" + x + "\t" + y + "\t" + z + "\t" + tile.getClass().getSimpleName() + "\t" + tilePayload(tile));
      } catch (Exception error) { throw new RuntimeException(error); }
      Cell cell = new Cell(x, y, z);
      TILES.put(cell, tile);
      WATCHED.add(cell);
      super.a(x, y, z, tile);
    }
    @Override public void p(int x, int y, int z) {
      Cell cell = new Cell(x, y, z);
      ow old = TILES.get(cell);
      record("removetile", "event\tremovetile\t" + x + "\t" + y + "\t" + z + "\t" + (old == null ? "none" : old.getClass().getSimpleName()));
      TILES.remove(cell);
      super.p(x, y, z);
    }
    @Override public List b(sn entity, eq box) {
      String arg = entity == null ? "null" : entity.getClass().getSimpleName();
      List<Object> result = scripted("b");
      record("entityquery", "event\tentityquery\tb\t" + arg + "\t" + TOKEN + "\t" + result.size() + "\t" + eqBits(box));
      return result;
    }
    @Override public List a(Class clazz, eq box) {
      String arg = clazz.getSimpleName();
      List<Object> result = scripted(arg);
      record("entityquery", "event\tentityquery\ta\t" + arg + "\t" + TOKEN + "\t" + result.size() + "\t" + eqBits(box));
      return result;
    }
  }

  static final class Act {
    final String kind; final int x, y, z, a, b; final String token;
    Act(String kind, int x, int y, int z, int a, int b, String token) {
      this.kind = kind; this.x = x; this.y = y; this.z = z; this.a = a; this.b = b; this.token = token;
    }
    String row() {
      if ("activate".equals(kind) || "tickblock".equals(kind)) return "act\t" + kind + "\t" + x + "\t" + y + "\t" + z;
      if ("setblock".equals(kind)) return "act\tsetblock\t" + x + "\t" + y + "\t" + z + "\t" + a + "\t" + b;
      if ("setmeta".equals(kind)) return "act\tsetmeta\t" + x + "\t" + y + "\t" + z + "\t" + a;
      if ("entity".equals(kind)) return "act\tentity\t" + x + "\t" + y + "\t" + z + "\t" + token;
      return "act\t" + kind;
    }
  }

  static Act activate(int x, int y, int z) { return new Act("activate", x, y, z, 0, 0, null); }
  static Act tickblock(int x, int y, int z) { return new Act("tickblock", x, y, z, 0, 0, null); }
  static Act setblock(int x, int y, int z, int id, int meta) { return new Act("setblock", x, y, z, id, meta, null); }
  static Act setmeta(int x, int y, int z, int meta) { return new Act("setmeta", x, y, z, meta, 0, null); }
  static Act entity(int x, int y, int z, String token) { return new Act("entity", x, y, z, 0, 0, token); }
  static Act pump() { return new Act("pump", 0, 0, 0, 0, 0, null); }

  static final class Step {
    final String label; final long time; final List<Act> acts = new ArrayList<Act>();
    Step(String label, long time, Act... acts) {
      this.label = label; this.time = time; this.acts.addAll(Arrays.asList(acts));
    }
  }

  static final class TileInv {
    final int x, y, z, slot, id, count, dmg;
    TileInv(int x, int y, int z, int slot, int id, int count, int dmg) {
      this.x = x; this.y = y; this.z = z; this.slot = slot; this.id = id; this.count = count; this.dmg = dmg;
    }
  }

  static final class Scene {
    final String suite; final String name; long seed;
    final List<int[]> places = new ArrayList<int[]>();
    final List<TileInv> tileinvs = new ArrayList<TileInv>();
    final List<int[]> tileuks = new ArrayList<int[]>();
    final List<Step> steps = new ArrayList<Step>();
    Scene(String suite, String name) { this.suite = suite; this.name = name; }
  }

  static Scene scene(String suite, String name) { return new Scene(suite, name); }
  static void pl(Scene s, int x, int y, int z, int id, int meta) { s.places.add(new int[]{x, y, z, id, meta}); }
  static void fl(Scene s, int y, int x1, int x2, int z) { for (int x = x1; x <= x2; x++) pl(s, x, y, z, 1, 0); }
  static Step st(Scene s, String label, long time, Act... acts) {
    Step step = new Step(label, time, acts); s.steps.add(step); return step;
  }
  static void ti(Scene s, int x, int y, int z, int slot, int id, int count, int dmg) {
    s.tileinvs.add(new TileInv(x, y, z, slot, id, count, dmg));
  }
  static void tuk(Scene s, int x, int y, int z, int blockId, int blockMeta, int dir, int extending, int sticky) {
    s.tileuks.add(new int[]{x, y, z, blockId, blockMeta, dir, extending, sticky});
  }

  // Block ids
  static final int STONE = 1, OBSIDIAN = 49, WIRE = 55, LEVER = 69, PLATE_WOOD = 72, PLATE_STONE = 70;
  static final int TORCH_OFF = 75, TORCH_ON = 76, BUTTON = 77, DOOR_WOOD = 64, DOOR_IRON = 71;
  static final int REP_OFF = 93, REP_ON = 94, PISTON = 33, STICKY = 29, DISPENSER = 23, HEAD = 36, MOVING = 34;

  static List<Scene> scenes() {
    List<Scene> all = new ArrayList<Scene>();

    Scene s;
    // ---- core ----
    s = scene("core", "wire-line-lever");
    fl(s, 63, -2, 1, 0);
    pl(s, -2, 64, 0, LEVER, 5); pl(s, -1, 64, 0, WIRE, 0); pl(s, 0, 64, 0, WIRE, 0); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "on", 0, activate(-2, 64, 0));
    st(s, "off", 0, activate(-2, 64, 0));
    all.add(s);

    s = scene("core", "wire-weak-through-stone");
    fl(s, 63, -2, 2, 0);
    pl(s, -2, 64, 0, LEVER, 5); pl(s, -1, 64, 0, WIRE, 0); pl(s, 0, 64, 0, STONE, 0);
    pl(s, 1, 64, 0, WIRE, 0); pl(s, 2, 64, 0, DOOR_WOOD, 0); pl(s, 2, 65, 0, DOOR_WOOD, 8);
    st(s, "on", 0, activate(-2, 64, 0));
    st(s, "off", 0, activate(-2, 64, 0));
    all.add(s);

    s = scene("core", "torch-inversion");
    pl(s, 0, 64, 0, STONE, 0); pl(s, 1, 64, 0, TORCH_ON, 1);
    pl(s, 0, 64, -1, LEVER, 4); pl(s, 2, 64, 0, LEVER, 5); pl(s, 2, 63, 0, STONE, 0);
    st(s, "power-on", 0, activate(0, 64, -1), activate(2, 64, 0));
    st(s, "pump1", 1, pump());
    st(s, "pump2", 2, pump());
    st(s, "power-off", 2, activate(0, 64, -1), activate(2, 64, 0));
    st(s, "pump3", 3, pump());
    st(s, "pump4", 4, pump());
    st(s, "pump6", 6, pump());
    all.add(s);

    s = scene("core", "repeater-delay-2-4-8");
    fl(s, 63, 0, 0, -1); pl(s, 0, 63, 0, STONE, 0); pl(s, 0, 63, 1, STONE, 0);
    pl(s, 0, 63, 2, STONE, 0); pl(s, 0, 63, 3, STONE, 0);
    pl(s, 0, 64, 0, REP_OFF, 0); pl(s, 0, 64, 1, WIRE, 0); pl(s, 0, 64, 2, WIRE, 0);
    pl(s, 0, 64, 3, LEVER, 5); pl(s, 0, 64, -1, WIRE, 0);
    st(s, "in-on", 0, activate(0, 64, 3));
    st(s, "pump1", 1, pump());
    st(s, "pump2", 2, pump());
    st(s, "in-off", 2, activate(0, 64, 3));
    st(s, "pump4", 4, pump());
    st(s, "cycle4", 4, activate(0, 64, 0));
    st(s, "in-on4", 4, activate(0, 64, 3));
    st(s, "pump7", 7, pump());
    st(s, "pump8", 8, pump());
    st(s, "in-off8", 8, activate(0, 64, 3));
    st(s, "pump12", 12, pump());
    st(s, "cycle6", 12, activate(0, 64, 0));
    st(s, "cycle8", 12, activate(0, 64, 0));
    st(s, "in-on8", 12, activate(0, 64, 3));
    st(s, "pump19", 19, pump());
    st(s, "pump20", 20, pump());
    st(s, "in-off20", 20, activate(0, 64, 3));
    st(s, "pump24", 24, pump());
    st(s, "pump28", 28, pump());
    all.add(s);

    s = scene("core", "button-pulse");
    pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0); pl(s, -1, 64, 0, STONE, 0);
    pl(s, 0, 64, 0, BUTTON, 1); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "press", 0, activate(0, 64, 0));
    st(s, "pump19", 19, pump());
    st(s, "pump20", 20, pump());
    st(s, "press2", 20, activate(0, 64, 0));
    st(s, "pump40", 40, pump());
    all.add(s);

    s = scene("core", "plate-wood-player");
    pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, PLATE_WOOD, 0); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "press", 0, entity(0, 64, 0, "player"));
    st(s, "release", 20, entity(0, 64, 0, "none"), tickblock(0, 64, 0));
    st(s, "drain", 20, pump());
    all.add(s);

    s = scene("core", "plate-stone-mob");
    pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, PLATE_STONE, 0); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "press", 0, entity(0, 64, 0, "mob"));
    st(s, "release", 20, entity(0, 64, 0, "none"), tickblock(0, 64, 0));
    st(s, "drain", 20, pump());
    all.add(s);

    s = scene("core", "plate-stone-player-rejected");
    pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, PLATE_STONE, 0); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "player-try", 0, entity(0, 64, 0, "player"));
    st(s, "mob-press", 0, entity(0, 64, 0, "mob"));
    st(s, "player-release", 20, entity(0, 64, 0, "player"), tickblock(0, 64, 0));
    st(s, "drain", 20, pump());
    all.add(s);

    s = scene("core", "lever-direct-power");
    pl(s, -1, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, -1, 64, 0, LEVER, 2); pl(s, 0, 64, 0, STONE, 0); pl(s, 1, 64, 0, WIRE, 0);
    st(s, "on", 0, activate(-1, 64, 0));
    st(s, "off", 0, activate(-1, 64, 0));
    all.add(s);

    // ---- extended ----
    s = scene("extended", "x-torch-burnout");
    pl(s, 0, 64, 0, STONE, 0); pl(s, 1, 64, 0, TORCH_ON, 1);
    pl(s, 0, 64, -1, LEVER, 4); pl(s, 2, 64, 0, LEVER, 5); pl(s, 2, 63, 0, STONE, 0);
    for (int i = 0; i < 16; i++) {
      long t = (long) i * 4 - (i == 0 ? 0 : 0);
      long start = (long) i * 2;
      st(s, "hc" + i + "a", start * 2L, activate(0, 64, -1), activate(2, 64, 0));
      st(s, "hc" + i + "b", start * 2L + 2, pump());
    }
    all.add(s);

    s = scene("extended", "x-repeater-locked");
    fl(s, 63, 0, 0, -1); pl(s, 0, 63, 0, STONE, 0); pl(s, 0, 63, 1, STONE, 0);
    pl(s, 0, 63, 2, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, REP_OFF, 0); pl(s, 0, 64, 1, WIRE, 0); pl(s, 0, 64, 2, LEVER, 5);
    pl(s, 0, 64, -1, WIRE, 0); pl(s, 1, 64, 0, LEVER, 5);
    st(s, "side-on", 0, activate(1, 64, 0));
    st(s, "in-on", 0, activate(0, 64, 2));
    st(s, "pump2", 2, pump());
    st(s, "in-off", 2, activate(0, 64, 2));
    st(s, "pump4", 4, pump());
    st(s, "side-off", 4, activate(1, 64, 0));
    all.add(s);

    s = scene("extended", "x-door-iron-power");
    pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, DOOR_IRON, 0); pl(s, 0, 65, 0, DOOR_IRON, 8); pl(s, 1, 64, 0, LEVER, 5);
    st(s, "on", 0, activate(1, 64, 0));
    st(s, "off", 0, activate(1, 64, 0));
    all.add(s);

    s = scene("extended", "x-door-wood-click");
    pl(s, 0, 63, 0, STONE, 0);
    pl(s, 0, 64, 0, DOOR_WOOD, 0); pl(s, 0, 65, 0, DOOR_WOOD, 8);
    st(s, "click-bottom", 0, activate(0, 64, 0));
    st(s, "click-top", 0, activate(0, 65, 0));
    st(s, "click-bottom2", 0, activate(0, 64, 0));
    all.add(s);

    s = scene("extended", "x-piston-push");
    fl(s, 63, -1, 2, 0);
    pl(s, 0, 64, 0, PISTON, 5); pl(s, 1, 64, 0, STONE, 0); pl(s, -1, 64, 0, LEVER, 5);
    st(s, "extend", 0, activate(-1, 64, 0));
    st(s, "retract", 0, activate(-1, 64, 0));
    all.add(s);

    s = scene("extended", "x-piston-sticky-pull");
    fl(s, 63, -1, 2, 0);
    pl(s, 0, 64, 0, STICKY, 13); pl(s, 1, 64, 0, HEAD, 5); pl(s, 2, 64, 0, STONE, 0); pl(s, -1, 64, 0, LEVER, 13);
    tuk(s, 1, 64, 0, MOVING, 5, 5, 1, 0);
    st(s, "snapshot", 0, pump());
    st(s, "retract", 0, activate(-1, 64, 0));
    all.add(s);

    s = scene("extended", "x-piston-limit13");
    fl(s, 63, -7, 7, 0);
    pl(s, -6, 64, 0, PISTON, 5); pl(s, -7, 64, 0, LEVER, 5);
    for (int x = -5; x <= 7; x++) pl(s, x, 64, 0, STONE, 0);
    st(s, "blocked13", 0, activate(-7, 64, 0));
    st(s, "off13", 0, activate(-7, 64, 0));
    st(s, "remove13th", 0, setblock(7, 64, 0, 0, 0));
    st(s, "push12", 0, activate(-7, 64, 0));
    st(s, "retract12", 0, activate(-7, 64, 0));
    all.add(s);

    s = scene("extended", "x-piston-obsidian");
    fl(s, 63, -1, 2, 0);
    pl(s, 0, 64, 0, PISTON, 5); pl(s, 1, 64, 0, OBSIDIAN, 0); pl(s, -1, 64, 0, LEVER, 5);
    st(s, "blocked", 0, activate(-1, 64, 0));
    st(s, "off", 0, activate(-1, 64, 0));
    st(s, "swap-stone", 0, setblock(1, 64, 0, STONE, 0));
    st(s, "push", 0, activate(-1, 64, 0));
    st(s, "retract", 0, activate(-1, 64, 0));
    all.add(s);

    s = scene("extended", "x-dispenser-empty");
    pl(s, 0, 64, 0, DISPENSER, 5); pl(s, 0, 63, 0, STONE, 0);
    pl(s, 0, 64, 1, LEVER, 5); pl(s, 0, 63, 1, STONE, 0);
    st(s, "on", 0, activate(0, 64, 1));
    st(s, "pump3", 3, pump());
    st(s, "pump4", 4, pump());
    st(s, "off", 4, activate(0, 64, 1));
    all.add(s);

    s = scene("extended", "x-dispenser-arrow");
    pl(s, 0, 64, 0, DISPENSER, 5); pl(s, 0, 63, 0, STONE, 0);
    pl(s, 0, 64, 1, LEVER, 5); pl(s, 0, 63, 1, STONE, 0);
    ti(s, 0, 64, 0, 0, 262, 2, 0);
    st(s, "on", 0, activate(0, 64, 1));
    st(s, "pump3", 3, pump());
    st(s, "pump4", 4, pump());
    st(s, "off", 4, activate(0, 64, 1));
    all.add(s);

    s = scene("extended", "x-wire-slope");
    pl(s, -1, 63, 0, STONE, 0); pl(s, 0, 63, 0, STONE, 0); pl(s, 1, 64, 0, STONE, 0);
    pl(s, -1, 64, 0, LEVER, 5); pl(s, 0, 64, 0, WIRE, 0); pl(s, 1, 65, 0, WIRE, 0);
    st(s, "on", 0, activate(-1, 64, 0));
    st(s, "off", 0, activate(-1, 64, 0));
    all.add(s);

    s = scene("extended", "x-wire-support-lost");
    pl(s, -1, 63, 0, STONE, 0); pl(s, 0, 63, 0, STONE, 0);
    pl(s, -1, 64, 0, LEVER, 5); pl(s, 0, 64, 0, WIRE, 0);
    st(s, "on", 0, activate(-1, 64, 0));
    st(s, "remove-support", 0, setblock(0, 63, 0, 0, 0));
    all.add(s);

    s = scene("extended", "x-button-wall");
    pl(s, 0, 64, 0, STONE, 0); pl(s, 2, 63, 0, STONE, 0);
    pl(s, 1, 64, 0, BUTTON, 1); pl(s, 2, 64, 0, WIRE, 0);
    st(s, "press", 0, activate(1, 64, 0));
    st(s, "pump19", 19, pump());
    st(s, "pump20", 20, pump());
    all.add(s);

    for (int i = 0; i < all.size(); i++) all.get(i).seed = 4242L + (long) i * 97L;
    return all;
  }

  static Object alloc(Class<?> type) throws Exception {
    Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
    Field field = unsafeClass.getDeclaredField("theUnsafe");
    field.setAccessible(true);
    Object unsafe = field.get(null);
    return unsafeClass.getMethod("allocateInstance", Class.class).invoke(unsafe, type);
  }

  static void setField(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.set(target, value);
  }

  static Object getField(Object target, Class<?> owner, String name) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    return target == null ? field.get(null) : field.get(target);
  }

  static void setStaticField(Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.set(null, value);
  }

  static void resetStatics() throws Exception {
    Field qf = qy.class.getDeclaredField("f");
    qf.setAccessible(true);
    qf.setLong(null, 0L);
    ((List<?>) getField(null, db.class, "b")).clear();
    Object wire = uu.m[WIRE];
    setField(wire, sm.class, "b", new HashSet<Object>());
    setField(wire, sm.class, "a", Boolean.TRUE);
    ((List<?>) getField(null, uk.class, "m")).clear();
    Field af = fd.class.getDeclaredField("A");
    af.setAccessible(true);
    af.setInt(null, 0);
  }

  static void drainLight() throws Exception {
    int guard = 0;
    while (WORLD.j()) { if (++guard > 1000) throw new IOException("native light queue did not settle"); }
  }

  static TrackedWorld makeWorld(Scene scene) throws Exception {
    resetStatics();
    CHUNKS.clear();
    EVENTS.clear();
    WATCHED.clear();
    TILES.clear();
    RECORDING = false;
    TOKEN = "none";
    TrackedWorld world = (TrackedWorld) alloc(TrackedWorld.class);
    for (String name : new String[]{"C", "b", "D", "c", "G", "d", "e", "K", "R", "u"}) {
      try { setField(world, fd.class, name, new ArrayList<Object>()); } catch (NoSuchFieldException ignored) {}
    }
    setField(world, fd.class, "E", new TreeSet<Object>());
    setField(world, fd.class, "F", new HashSet<Object>());
    setField(world, fd.class, "P", new HashSet<Object>());
    setField(world, fd.class, "Q", Integer.valueOf(0));
    setField(world, fd.class, "o", Boolean.FALSE);
    setField(world, fd.class, "B", Boolean.FALSE);
    setField(world, fd.class, "a", Boolean.FALSE);
    setField(world, fd.class, "v", new Provider());
    xa providerType = xa.a(0);
    providerType.e();
    setField(world, fd.class, "t", providerType);
    ei info = new ei(0L, "synthetic-memory");
    info.a(0L);
    setField(world, fd.class, "x", info);
    RANDOM = new TrackedRandom(scene.seed);
    setField(world, fd.class, "r", RANDOM);
    setField(world, fd.class, "g", Integer.valueOf(0));
    setField(world, fd.class, "f", Integer.valueOf(0));
    WORLD = world;
    for (int cx = -1; cx <= 1; cx++) {
      for (int cz = -1; cz <= 1; cz++) {
        lm chunk = new lm(world, cx, cz);
        chunk.b = new byte[32768];
        chunk.e = new wi(32768);
        chunk.f = new wi(32768);
        chunk.g = new wi(32768);
        CHUNKS.put(key(cx, cz), chunk);
      }
    }
    for (int cx = -1; cx <= 1; cx++) {
      for (int cz = -1; cz <= 1; cz++) CHUNKS.get(key(cx, cz)).c();
    }
    drainLight();
    PLAYER = (DummyPlayer) alloc(DummyPlayer.class);
    FIELD_AW.set(PLAYER, eq.b(0, 0, 0, 0, 0, 0));
    SENTINEL = (DummyEntity) alloc(DummyEntity.class);
    FIELD_AW.set(SENTINEL, eq.b(0, 0, 0, 0, 0, 0));
    return world;
  }

  static final Field FIELD_AW = initAw();
  static Field initAw() {
    try {
      Field f = sn.class.getField("aW");
      f.setAccessible(true);
      return f;
    } catch (Exception e) { throw new Error(e); }
  }

  static void rawPlace(int x, int y, int z, int id, int meta) {
    lm chunk = CHUNKS.get(key(x >> 4, z >> 4));
    if (chunk == null) throw new IllegalArgumentException("place outside loaded chunks");
    chunk.b[((x & 15) << 11) | ((z & 15) << 7) | y] = (byte) id;
    chunk.e.a(x & 15, y, z & 15, meta);
  }

  static String queueText() throws Exception {
    TreeSet<?> set = (TreeSet<?>) getField(WORLD, fd.class, "E");
    StringBuilder b = new StringBuilder();
    for (Object tick : set) {
      if (b.length() > 0) b.append(',');
      Class<?> type = tick.getClass();
      String[] names = {"a", "b", "c", "d", "e", "g"};
      for (int i = 0; i < names.length; i++) {
        if (i > 0) b.append(':');
        Field f = type.getDeclaredField(names[i]);
        f.setAccessible(true);
        b.append(f.get(tick));
      }
    }
    return b.toString();
  }

  static String identitiesText() throws Exception {
    Set<?> set = (Set<?>) getField(WORLD, fd.class, "F");
    List<int[]> rows = new ArrayList<int[]>();
    for (Object tick : set) {
      Class<?> type = tick.getClass();
      int[] v = new int[4];
      String[] names = {"a", "b", "c", "d"};
      for (int i = 0; i < 4; i++) {
        Field f = type.getDeclaredField(names[i]);
        f.setAccessible(true);
        v[i] = f.getInt(tick);
      }
      rows.add(v);
    }
    Collections.sort(rows, new Comparator<int[]>() {
      public int compare(int[] a, int[] b) {
        for (int i = 0; i < 4; i++) if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
        return 0;
      }
    });
    StringBuilder b = new StringBuilder();
    for (int[] v : rows) {
      if (b.length() > 0) b.append(';');
      b.append(v[0]).append(':').append(v[1]).append(':').append(v[2]).append(':').append(v[3]);
    }
    return b.toString();
  }

  static TreeSet<Cell> snapshotCells() {
    TreeSet<Cell> cells = new TreeSet<Cell>(WATCHED);
    for (int x = -7; x <= 7; x++) {
      for (int y = 60; y <= 68; y++) {
        for (int z = -7; z <= 7; z++) {
          if (WORLD.a(x, y, z) != 0) cells.add(new Cell(x, y, z));
        }
      }
    }
    return cells;
  }

  static void execAct(Act act) throws Exception {
    if ("activate".equals(act.kind)) {
      count("activate_calls");
      int id = WORLD.a(act.x, act.y, act.z);
      if (id <= 0 || uu.m[id] == null) throw new IllegalArgumentException("activate on empty cell "+act.x+","+act.y+","+act.z+" id="+id);
      uu.m[id].a(WORLD, act.x, act.y, act.z, PLAYER);
    } else if ("tickblock".equals(act.kind)) {
      count("tickblock_calls");
      int id = WORLD.a(act.x, act.y, act.z);
      if (id <= 0 || uu.m[id] == null) throw new IllegalArgumentException("tickblock on empty cell");
      uu.m[id].a(WORLD, act.x, act.y, act.z, RANDOM);
    } else if ("setblock".equals(act.kind)) {
      WATCHED.add(new Cell(act.x, act.y, act.z));
      WORLD.b(act.x, act.y, act.z, act.a, act.b);
    } else if ("setmeta".equals(act.kind)) {
      WORLD.d(act.x, act.y, act.z, act.a);
    } else if ("entity".equals(act.kind)) {
      TOKEN = act.token;
      count("entity_calls");
      int id = WORLD.a(act.x, act.y, act.z);
      if (id <= 0 || uu.m[id] == null) throw new IllegalArgumentException("entity on empty cell");
      uu.m[id].a(WORLD, act.x, act.y, act.z, SENTINEL);
    } else if ("pump".equals(act.kind)) {
      count("pump_calls");
      WORLD.a(false);
    } else if ("pump_force".equals(act.kind)) {
      count("pump_calls");
      WORLD.a(true);
    } else {
      throw new IllegalArgumentException("unknown act " + act.kind);
    }
  }

  static String hex(byte[] data) throws Exception {
    byte[] hash = MessageDigest.getInstance("SHA-256").digest(data);
    StringBuilder b = new StringBuilder(hash.length * 2);
    char[] t = "0123456789abcdef".toCharArray();
    for (byte v : hash) b.append(t[(v >> 4) & 15]).append(t[v & 15]);
    return b.toString();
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

  static byte[] capture(Path jar, String suite) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR SHA");
    PrintStream report = System.out;
    System.setOut(new PrintStream(new OutputStream() { public void write(int b) {} }));
    try {
      Class.forName("uu");
      Class.forName("fd");
      TOTALS.clear();
      StringBuilder hashes = new StringBuilder();
      for (String name : CLASSES) {
        if (hashes.length() > 0) hashes.append('\t');
        hashes.append(name).append('=').append(classSha(name));
      }
      for (String name : CLASSES) fromJar(Class.forName(name), jar);
      ByteArrayOutputStream buffer = new ByteArrayOutputStream();
      PrintStream out = new PrintStream(buffer, true, "US-ASCII");
      out.println("#REDSTONE_NATIVE\t1\tjar=" + JAR_SHA + "\t" + hashes);
      out.println(SETUP_LINE);
      out.println(METHODS_LINE);
      out.println(BOUNDS_LINE);

      for (Scene scene : scenes()) {
        if (!scene.suite.equals(suite)) continue;
        if (scene.places.size() > 64) throw new IOException("too many places in " + scene.name);
        if (scene.steps.size() > 40) throw new IOException("too many steps in " + scene.name);
        TrackedWorld world = makeWorld(scene);
        RECORDING = false;
        out.println("case\t" + scene.name + "\tseed=" + scene.seed);
        for (int[] p : scene.places) {
          out.println("place\t" + p[0] + "\t" + p[1] + "\t" + p[2] + "\t" + p[3] + "\t" + p[4]);
          rawPlace(p[0], p[1], p[2], p[3], p[4]);
          WATCHED.add(new Cell(p[0], p[1], p[2]));
        }
        // Create dispenser tiles at setup so tileinv slots and az.b are stable.
        for (int[] p : scene.places) {
          if (p[3] == DISPENSER) {
            az tile = new az();
            Field bf = az.class.getDeclaredField("b");
            bf.setAccessible(true);
            bf.set(tile, RANDOM);
            world.a(p[0], p[1], p[2], tile);
          }
        }
        for (int[] u : scene.tileuks) {
          out.println("tileinv\t" + u[0] + "\t" + u[1] + "\t" + u[2] + "\tuk\t" + u[3] + "\t" + u[4] + "\t" + u[5] + "\t" + u[6] + "\t" + u[7]);
          world.a(u[0], u[1], u[2], new uk(u[3], u[4], u[5], u[6] != 0, u[7] != 0));
          WATCHED.add(new Cell(u[0], u[1], u[2]));
        }
        for (TileInv inv : scene.tileinvs) {
          out.println("tileinv\t" + inv.x + "\t" + inv.y + "\t" + inv.z + "\t" + inv.slot + "\t" + inv.id + "\t" + inv.count + "\t" + inv.dmg);
          ow tile = TILES.get(new Cell(inv.x, inv.y, inv.z));
          if (!(tile instanceof az)) throw new IOException("tileinv without dispenser tile");
          ((az) tile).a(inv.slot, new iz(inv.id, inv.count, inv.dmg));
        }
        EVENTS.clear();
        drainLight();
        for (Step step : scene.steps) {
          ((ei) getField(world, fd.class, "x")).a(step.time);
          EVENTS.clear();
          int startDraws = RANDOM.draws;
          out.println("step\t" + step.label + "\ttime=" + step.time);
          for (Act act : step.acts) out.println(act.row());
          RECORDING = true;
          for (Act act : step.acts) execAct(act);
          RECORDING = false;
          if (EVENTS.size() > 512) throw new IOException("too many events in " + scene.name + "/" + step.label);
          for (String event : EVENTS) out.println(event);
          TreeSet<Cell> cells = snapshotCells();
          StringBuilder power = new StringBuilder();
          StringBuilder state = new StringBuilder();
          for (Cell cell : cells) {
            if (power.length() > 0) power.append(';');
            power.append(cell).append('=').append(world.s(cell.x, cell.y, cell.z) ? 1 : 0)
                .append(':').append(world.r(cell.x, cell.y, cell.z) ? 1 : 0);
            if (state.length() > 0) state.append(';');
            state.append(cell).append('=').append(world.a(cell.x, cell.y, cell.z))
                .append(':').append(world.e(cell.x, cell.y, cell.z));
          }
          out.println("power\t" + power);
          out.println("state\t" + state);
          StringBuilder tiles = new StringBuilder();
          for (Map.Entry<Cell, ow> e : TILES.entrySet()) {
            if (tiles.length() > 0) tiles.append(';');
            tiles.append(e.getKey()).append(':').append(e.getValue().getClass().getSimpleName())
                .append(':').append(tilePayloadColon(e.getValue()));
          }
          out.println("tiles\t" + tiles);
          String queue = queueText();
          out.println("queue\t" + queue);
          out.println("identities\t" + identitiesText());
          TreeSet<?> eset = (TreeSet<?>) getField(world, fd.class, "E");
          Set<?> fset = (Set<?>) getField(world, fd.class, "F");
          if (eset.size() > 1005) throw new IOException("queue exceeds 1005");
          out.println("summary\ttime=" + step.time
              + "\tremaining=" + (eset.isEmpty() ? 0 : 1)
              + "\tqy_f=" + getField(null, qy.class, "f")
              + "\te_size=" + eset.size()
              + "\tf_size=" + fset.size()
              + "\tdraws=" + (RANDOM.draws - startDraws)
              + "\ttoken=" + TOKEN);
          drainLight();
        }
        out.println("#case_end\t" + scene.name);
      }
      StringBuilder totals = new StringBuilder();
      for (Map.Entry<String, Integer> e : TOTALS.entrySet()) {
        if (totals.length() > 0) totals.append(';');
        totals.append(e.getKey()).append('=').append(e.getValue());
      }
      out.println("#totals\t" + totals);
      out.flush();
      return buffer.toByteArray();
    } finally {
      System.setOut(report);
    }
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 2) throw new IllegalArgumentException("RedstoneOracle CLIENT_JAR core|extended");
    Path jar = Paths.get(args[0]).toRealPath();
    String suite = args[1];
    if (!"core".equals(suite) && !"extended".equals(suite)) throw new IllegalArgumentException("suite must be core|extended");
    byte[] first = capture(jar, suite);
    byte[] second = capture(jar, suite);
    if (!Arrays.equals(first, second)) throw new AssertionError("native redstone captures differ");
    System.out.write(first);
  }
}
