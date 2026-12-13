import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Locale;
import java.util.Random;
import java.util.TreeSet;

/**
 * DIMENSIONS-001-C01 native transport oracle for the pinned Beta 1.7.3 client.
 * Real fz/yl methods run on a synthetic one-chunk fd subclass;
 * no Minecraft.m(), no save, no chunk generation beyond the provider stub, no GUI.
 * Java 8 source/API only (compiled with --release 8 on the local JDK).
 */
public final class DimensionsTransportOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[][] CLASSES = {
    {"xa", "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa"},
    {"rh", "b29262494d6c942c3f2484eccfeb3db6e5703c348bb999b6fb8b0667fa56cbda"},
    {"wd", "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651"},
    {"ay", "07b496f27b0231b2aeca007c4574b39e7351e6d4b3c505126265aa78b9eed832"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
    {"ei", "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef"},
    {"sn", "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be"},
    {"ls", "b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078"},
    {"gs", "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202"},
    {"dc", "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493"},
    {"ak", "8e393149f4893f19e06508be0a54761538b267f1c4ec5364b02589175b42df62"},
    {"jp", "f4806b9b574a1d6302d8a15d2a4a8a456985696a4cc8f73369b09731102f14b2"},
    {"yq", "f50b918dc91679185ed42e84ef5e16262ec9f69ab3c84fb9cd083db3ceda79c6"},
    {"ye", "c2b8b1a3b04e577928d52784949d650a3ffeb7febc790398e223bb82ce0d6f26"},
    {"ur", "30be0f464733c50f744fb8a0dd7fcd7b37350fe1639538402601d19c2ef3c136"},
    {"fz", "f1a2e8afeb5edf3dacbeb8c36a1c5ad2d33b7954120a2c98d13a4dbf3225a48d"},
    {"yl", "44e61245ccb4ef2d60c9d6a939c7dcdd51d92ee842b8e7d6e216ba8082ef3702"},
    {"pc", "470aed07685d5fd4a53bec9e39b9aa190b8f507a9ae4e3f1e2ab31e8bd9efe7d"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"gm", "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7"},
    {"rl", "0fde13e2e152fe7bd32f30586a49799286e0679c865ef714bc901062ff2b93c7"},
    {"vd", "3d1b3135c75626f8a7ff71c9d10db731a7a079c595d72ffd61f10ee788353c39"},
    {"qn", "aeb19db6852f0c77ce3593242ca056296350bc0949aeee8450de389a295202fc"},
    {"lm", "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2"},
    {"hd", "e9afaa1a42a6717bb4d401bb8c9ed1f4b620e8d784f65548ed412f4cc8981d90"},
    {"kd", "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f"},
    {"xv", "2d6974e40ffc09c47b58ae1149dd9587513aa97dd89f569640b13603836901ee"},
    {"iz", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
    {"hl", "403c67f6e31523ad11931b707effdaedf34a49154b9e1138b7d55ef5b3b1f665"},
    {"in", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"},
    {"eq", "81a4cf4a682b2c830e78160d944aa71342e2f6b6d415863c9f18600b08cd191f"},
    {"wi", "ef5df5cdcd5ba63d8802f5bc539c8e164681eb173ef74586c369ae483415bb50"},
    {"ln", "2fc4925a07555360820ccc20648a7026ac13e5acafc643b3e0b039051c555d24"},
    {"cl", "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343"},
    {"wt", "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9"},
    {"bf", "91ea8f33aeab62056fe9f2f9435ceba79138ce4421a92baf87bf9a3d93adf979"},
    {"qy", "500a13a82592d4aa09a9b36de409138962f7a43e31f5bd6906976d4d01630c83"},
    {"ud", "c8f7c75b4ed4938efaa958e809c0a615cf8902ded88a87e1d3b98e3221d337a8"},
    {"net.minecraft.client.Minecraft", "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3"}
  };
  static final String DESCRIPTORS =
      "fd.<init>(fd,xa):void;fd.a(III)I;fd.c(II)lm;fd.b(eq,ln)Z;fd.f(IIII)Z;fz.<init>(fd,DDD)void;fz.w_()V;"
      + "fz.a(sn,int)Z;fz.a(gs)Z;yl.<init>(fd,DDDI)void;yl.w_()V;yl.a(gs)Z;sn.b(DDD)V;pc.h(fd,III)Z;pc.d(int)Z";

  static Object unsafe;
  static Method allocateInstance, putObject, objectFieldOffset;
  static int fdCopyConstructors, syntheticAllocations, akACalls, akBCalls, akContactCalls, yeCalls,
      urACalls, urBCalls, urCCalls, setCalls, soundCalls, particleCalls, playerAllocations, guardClassCount,
      boatTicks, cartTicks, boatDamageCalls, cartInteractCalls, boatMountCalls, dropCount;

  static {
    try {
      Class<?> uc = Class.forName("sun.misc.Unsafe");
      Field f = uc.getDeclaredField("theUnsafe");
      f.setAccessible(true);
      unsafe = f.get(null);
      allocateInstance = uc.getMethod("allocateInstance", Class.class);
      putObject = uc.getMethod("putObject", Object.class, long.class, Object.class);
      objectFieldOffset = uc.getMethod("objectFieldOffset", Field.class);
    } catch (Exception e) { throw new Error(e); }
  }
  static Object alloc(Class<?> c) throws Exception { return allocateInstance.invoke(unsafe, c); }
  static void putField(Object o, Class<?> c, String n, Object v) throws Exception {
    Field f = c.getDeclaredField(n);
    putObject.invoke(unsafe, o, objectFieldOffset.invoke(unsafe, f), v);
  }
  static void setField(Object o, Class<?> c, String n, Object v) throws Exception {
    Field f = c.getDeclaredField(n); f.setAccessible(true);
    if (Modifier.isFinal(f.getModifiers())) putField(o, c, n, v); else f.set(o, v);
  }
  static Object getField(Object o, Class<?> c, String n) throws Exception {
    Field f = c.getDeclaredField(n); f.setAccessible(true); return f.get(o);
  }
  static int getInt(Object o, Class<?> c, String n) throws Exception {
    Field f = c.getDeclaredField(n); f.setAccessible(true); return f.getInt(o);
  }
  static boolean getBool(Object o, Class<?> c, String n) throws Exception {
    Field f = c.getDeclaredField(n); f.setAccessible(true); return f.getBoolean(o);
  }
  static String hex(byte[] data) throws Exception {
    byte[] d = MessageDigest.getInstance("SHA-256").digest(data);
    StringBuilder s = new StringBuilder();
    for (byte b : d) s.append(String.format(Locale.ROOT, "%02x", b & 255));
    return s.toString();
  }
  static String f64(double v) { return String.format(Locale.ROOT, "%016x", Double.doubleToRawLongBits(v)); }
  static String f32(float v) { return String.format(Locale.ROOT, "%08x", Float.floatToRawIntBits(v)); }
  static String bool(boolean v) { return v ? "true" : "false"; }
  static byte[] readAll(InputStream in) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream(); byte[] buf = new byte[8192]; int n;
    while ((n = in.read(buf)) != -1) out.write(buf, 0, n);
    return out.toByteArray();
  }
  static void guard(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0], false, DimensionsTransportOracle.class.getClassLoader());
      Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if (!source.equals(jar)) throw new IOException("class not loaded from pinned JAR: " + item[0]);
      InputStream in = type.getResourceAsStream("/" + item[0].replace('.', '/') + ".class");
      if (in == null) throw new IOException("missing native class bytes: " + item[0]);
      byte[] bytes;
      try { bytes = readAll(in); } finally { in.close(); }
      if (!hex(bytes).equals(item[1])) throw new IOException("native class SHA differs: " + item[0]);
      guardClassCount++;
    }
  }

  /** Synthetic world provider: chunk storage lives in the single lm of each W. */
  static final class Provider implements wt {
    public ei c() { return null; }
    public void b() { }
    public bf a(xa dim) {
      return new bf() {
        public lm a(fd w, int x, int z) { return new lm(w, new byte[32768], x, z); }
        public void a(fd w, lm c) { }
        public void b(fd w, lm c) { }
        public void a() { }
        public void b() { }
      };
    }
    public void a(ei i, List l) { }
    public void a(ei i) { }
    public File a(String n) { return null; }
  }

  /** LightUpdateOracle.W precedent, one real lm chunk, B=false. */
  static final class W extends fd {
    lm chunk;
    final List<String> events = new ArrayList<String>();
    boolean record;
    W(fd seed, xa provider) { super(seed, provider); fdCopyConstructors++; }
    @Override public lm c(int cx, int cz) { return chunk; }
    @Override public int a(int x, int y, int z) {
      if (x < -32000000 || x >= 32000000 || z < -32000000 || z >= 32000000 || y < 0 || y >= 128) return 0;
      return chunk == null ? 0 : chunk.a(x & 15, y, z & 15);
    }
    @Override public boolean b(eq box, ln mat) {
      int minX = in.b(box.a), maxX = in.b(box.d + 1);
      int minY = in.b(box.b), maxY = in.b(box.e + 1);
      int minZ = in.b(box.c), maxZ = in.b(box.f + 1);
      for (int x = minX; x < maxX; x++) for (int y = minY; y < maxY; y++) for (int z = minZ; z < maxZ; z++) {
        int id = a(x, y, z);
        if (id <= 0 || id >= uu.m.length || uu.m[id] == null) continue;
        if (uu.m[id].bA != mat) continue;
        int meta = e(x, y, z);
        double top = y + 1;
        if (meta < 8) top = (y + 1) - meta / 8.0;
        if (top >= box.b) return true;
      }
      return false;
    }
    @Override public boolean f(int x, int y, int z, int id) {
      if (x < -32000000 || x >= 32000000 || z < -32000000 || z >= 32000000 || y < 0 || y >= 128) return false;
      setCalls++;
      if (record) events.add("set(" + x + ";" + y + ";" + z + ";" + id + ";o=" + bool(o) + ")");
      lm c = chunk; int lx = x & 15, lz = z & 15;
      int old = c.a(lx, y, lz);
      if (old == id && old != 0) return false;
      c.b[(lx << 11) | (lz << 7) | y] = (byte) id;
      c.e.a(lx, y, lz, 0);
      if (old != 0 && old < uu.m.length && uu.m[old] != null) {
        if (record) events.add("onRemoved(" + x + ";" + y + ";" + z + ";" + old + ")");
        uu.m[old].b(this, x, y, z);
      }
      if (id != 0 && !B) {
        if (record) events.add("onAdded(" + x + ";" + y + ";" + z + ";" + id + ")");
        uu.m[id].c(this, x, y, z);
      }
      return true;
    }
    @Override public void a(double x, double y, double z, String s, float v, float p) {
      soundCalls++;
      if (record) events.add("sound(" + s + ";" + f64(x) + ";" + f64(y) + ";" + f64(z) + ";" + f32(v) + ";" + f32(p) + ")");
    }
    @Override public void a(sn e, String s, float v, float p) {
      soundCalls++;
      if (record) events.add("soundEntity(" + s + ";" + e.getClass().getName() + ";" + f32(v) + ";" + f32(p) + ")");
    }
    @Override public void a(String s, double a, double b, double c, double d, double e, double f) {
      particleCalls++;
      if (record) events.add("particle(" + s + ";" + f64(a) + ";" + f64(b) + ";" + f64(c) + ";" + f64(d) + ";" + f64(e) + ";" + f64(f) + ")");
    }
  }

  static final class ChunkStub implements cl {
    final W w; ChunkStub(W w) { this.w = w; }
    public boolean a(int x, int z) { return x == 0 && z == 0; }
    public lm b(int x, int z) { return w.chunk; }
    public lm c(int x, int z) { return w.chunk; }
    public void a(cl c, int x, int z) { }
    public boolean a(boolean b, yb y) { return false; }
    public boolean a() { return false; }
    public boolean b() { return false; }
    public String c() { return "synthetic-dimensions"; }
  }

  static W world(int dim, long seed) throws Exception {
    xa provider = xa.a(dim); provider.e();
    fd seedWorld = (fd) alloc(fd.class); syntheticAllocations++;
    setField(seedWorld, fd.class, "w", new Provider());
    setField(seedWorld, fd.class, "t", provider);
    setField(seedWorld, fd.class, "x", new ei(0L, "dimensions-" + dim));
    W w = new W(seedWorld, provider);
    lm c = new lm(w, 0, 0);
    c.b = new byte[32768]; c.f = new wi(32768); c.g = new wi(32768); c.e = new wi(32768);
    w.chunk = c;
    c.c();
    setField(w, fd.class, "v", new ChunkStub(w));
    setField(w, fd.class, "r", new Random(seed));
    w.B = false;
    return w;
  }
  static W worldFrom(W src, int dim, long seed) throws Exception {
    xa provider = xa.a(dim); provider.e();
    W w = new W(src, provider);
    lm c = new lm(w, 0, 0);
    c.b = new byte[32768]; c.f = new wi(32768); c.g = new wi(32768); c.e = new wi(32768);
    w.chunk = c;
    c.c();
    setField(w, fd.class, "v", new ChunkStub(w));
    setField(w, fd.class, "r", new Random(seed));
    w.B = false;
    return w;
  }
  static void raw(W w, int x, int y, int z, int id, int meta) {
    lm c = w.chunk;
    c.b[((x & 15) << 11) | ((z & 15) << 7) | y] = (byte) id;
    if (meta >= 0) c.e.a(x & 15, y, z & 15, meta);
  }
  static void frame(W w, int x0, int y0, int z0, boolean alongX) {
    for (int dy = 0; dy < 5; dy++) for (int dw = 0; dw < 4; dw++) {
      boolean border = dy == 0 || dy == 4 || dw == 0 || dw == 3;
      if (!border) continue;
      raw(w, alongX ? x0 + dw : x0, y0 + dy, alongX ? z0 : z0 + dw, uu.aq.bn, 0);
    }
  }
  static int portalCell(W w, int x0, int y0, int z0, boolean alongX, int i, int j) {
    return alongX ? w.a(x0 + 1 + i, y0 + 1 + j, z0) : w.a(x0, y0 + 1 + j, z0 + 1 + i);
  }
  static String cells(W w, int x0, int y0, int z0, int dx, int dy, int dz) {
    StringBuilder s = new StringBuilder();
    for (int y = y0; y < y0 + dy; y++) for (int z = z0; z < z0 + dz; z++) for (int x = x0; x < x0 + dx; x++) {
      if (s.length() > 0) s.append(';');
      s.append(x).append(',').append(y).append(',').append(z).append('=').append(w.a(x, y, z));
    }
    return s.toString();
  }
  static String queue(W w) throws Exception {
    Field f = fd.class.getDeclaredField("E"); f.setAccessible(true);
    TreeSet<?> set = (TreeSet<?>) f.get(w);
    StringBuilder s = new StringBuilder();
    for (Object q : set) {
      if (s.length() > 0) s.append(';');
      s.append(getInt(q, q.getClass(), "a")).append(',').append(getInt(q, q.getClass(), "b")).append(',')
       .append(getInt(q, q.getClass(), "c")).append(',').append(getInt(q, q.getClass(), "d")).append(',')
       .append(getField(q, q.getClass(), "e"));
    }
    return s.length() == 0 ? "-" : s.toString();
  }
  static String eventsText(W w) {
    return w.events.isEmpty() ? "-" : join(w.events, ",");
  }
  static String join(List<String> values, String sep) {
    StringBuilder s = new StringBuilder();
    for (String v : values) { if (s.length() > 0) s.append(sep); s.append(v); }
    return s.toString();
  }

  static final class StubPlayer extends gs {
    StubPlayer() { super(null); }
    public void v() { }
  }
  static StubPlayer player(W w, long seed) throws Exception {
    StubPlayer p = (StubPlayer) alloc(StubPlayer.class); playerAllocations++;
    setField(p, sn.class, "aW", eq.b(-0.3, 0.0, -0.3, 0.3, 1.8, 0.3));
    setField(p, sn.class, "aI", w);
    ud watcher = new ud(); watcher.a(0, Byte.valueOf((byte) 0)); watcher.a(2, Byte.valueOf((byte) 0));
    setField(p, sn.class, "bD", watcher);
    setField(p, sn.class, "bs", new Random(seed));
    p.bf = 1.8f; p.bg = 0.6f; p.bh = 1.8f; p.bo = 0.0f;
    return p;
  }

  static void seedGmB(long seed) throws Exception {
    Field f = gm.class.getDeclaredField("b"); f.setAccessible(true); f.set(null, new Random(seed));
  }

  static int seq;
  static void row(StringBuilder out, String caseId, String kind, String payload) {
    out.append(caseId).append('\t').append(seq++).append('\t').append(kind).append('\t').append(payload).append('\n');
  }
  static void beginCase(StringBuilder out, String id, String payload) { seq = 0; row(out, id, "case_begin", payload); }

  static String riderText(StubPlayer rider) {
    return rider == null ? "-" : f64(rider.aP) + "," + f64(rider.aQ) + "," + f64(rider.aR);
  }

  static void boatCase(StringBuilder out, String id, String water, boolean riderOn, long seed) throws Exception {
    W w = world(0, seed);
    double y0;
    if (water.equals("dry")) {
      for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) raw(w, x, 63, z, 1, 0);
      y0 = 64.3;
    } else if (water.equals("partial")) {
      for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) { raw(w, x, 62, z, 1, 0); raw(w, x, 63, z, 9, 0); }
      y0 = 64.0;
    } else {
      for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) { raw(w, x, 62, z, 1, 0); raw(w, x, 63, z, 9, 0); raw(w, x, 64, z, 9, 0); }
      y0 = 64.5;
    }
    fz boat = new fz(w, 8.5, y0, 8.5);
    setField(boat, sn.class, "bs", new Random(seed + 11));
    boat.aP = 0.1; boat.aQ = 0.0; boat.aR = 0.0; boat.aS = 0.0f; boat.aT = 0.0f;
    StubPlayer rider = null;
    boolean mounted = false;
    if (riderOn) {
      rider = player(w, seed + 12);
      rider.aM = 8.5; rider.aN = y0; rider.aO = 8.5;
      rider.aP = 0.25; rider.aQ = 0.0; rider.aR = -0.1;
      mounted = boat.a(rider); boatMountCalls++;
    }
    beginCase(out, id,
        "scenario=boat;water=" + water + ";rider=" + bool(riderOn) + ";mounted=" + bool(mounted)
        + ";seed=" + seed + ";ticks=5;pos=" + f64(8.5) + "," + f64(y0) + "," + f64(8.5)
        + ";motion=" + f64(0.1) + "," + f64(0.0) + "," + f64(0.0) + ";yaw=" + f32(0.0f)
        + ";rider_motion=" + riderText(rider));
    for (int t = 1; t <= 5; t++) {
      w.events.clear(); w.record = true;
      boat.w_(); boatTicks++;
      w.record = false;
      row(out, id, "tick",
          "tick=" + t + ";pos_x=" + f64(boat.aM) + ";pos_y=" + f64(boat.aN) + ";pos_z=" + f64(boat.aO)
          + ";motion_x=" + f64(boat.aP) + ";motion_y=" + f64(boat.aQ) + ";motion_z=" + f64(boat.aR)
          + ";yaw=" + f32(boat.aS) + ";pitch=" + f32(boat.aT) + ";on_ground=" + bool(boat.aX)
          + ";in_water=" + bool(boat.aW != null && w.b(boat.aW, ln.g)) + ";events=" + eventsText(w));
    }
    row(out, id, "state",
        "pos_x=" + f64(boat.aM) + ";pos_y=" + f64(boat.aN) + ";pos_z=" + f64(boat.aO)
        + ";motion_x=" + f64(boat.aP) + ";motion_y=" + f64(boat.aQ) + ";motion_z=" + f64(boat.aR)
        + ";bbox=" + f64(boat.aW.a) + "," + f64(boat.aW.b) + "," + f64(boat.aW.c) + "," + f64(boat.aW.d) + "," + f64(boat.aW.e) + "," + f64(boat.aW.f)
        + ";damage=" + getInt(boat, fz.class, "a") + ";dead=" + bool(boat.be)
        + ";rider_present=" + bool(boat.aG != null) + ";rider_motion=" + riderText(rider));
  }

  static void boatDamage(StringBuilder out, String id, long seed) throws Exception {
    W w = world(0, seed);
    for (int x = 0; x < 16; x++) for (int z = 0; z < 16; z++) raw(w, x, 63, z, 1, 0);
    fz boat = new fz(w, 8.5, 64.3, 8.5);
    setField(boat, sn.class, "bs", new Random(seed + 11));
    StubPlayer rider = player(w, seed + 12);
    rider.aM = 8.5; rider.aN = 64.3; rider.aO = 8.5;
    boolean mounted = boat.a(rider); boatMountCalls++;
    beginCase(out, id,
        "scenario=boat-damage;seed=" + seed + ";ticks=0;amount=5;mounted=" + bool(mounted)
        + ";pos=" + f64(8.5) + "," + f64(64.3) + "," + f64(8.5));
    int before = w.b.size();
    w.events.clear(); w.record = true;
    sn attacker = rider;
    boolean result = boat.a(attacker, 5); boatDamageCalls++;
    w.record = false;
    row(out, id, "events", "events=" + eventsText(w));
    int drops = 0;
    for (int i = before; i < w.b.size(); i++) {
      Object ent = w.b.get(i);
      if (ent instanceof hl) {
        iz stack = ((hl) ent).a;
        row(out, id, "drop", "idx=" + (drops++) + ";item_id=" + stack.c + ";count=" + stack.a
            + ";damage=" + getInt(stack, iz.class, "d") + ";class=" + ent.getClass().getName());
        dropCount++;
      }
    }
    row(out, id, "state",
        "result=" + bool(result) + ";damage=" + getInt(boat, fz.class, "a") + ";timer_b=" + getInt(boat, fz.class, "b")
        + ";timer_c=" + getInt(boat, fz.class, "c") + ";dead=" + bool(boat.be)
        + ";rider_present=" + bool(boat.aG != null) + ";rider_riding=" + bool(rider.aH != null) + ";drops=" + drops);
  }

  static void minecartStraight(StringBuilder out, String id, long seed) throws Exception {
    W w = world(0, seed);
    for (int x = 0; x < 16; x++) { raw(w, x, 63, 8, 1, 0); raw(w, x, 64, 8, uu.aH.bn, 1); }
    yl cart = new yl(w, 8.5, 65.0, 8.5, 0);
    setField(cart, sn.class, "bs", new Random(seed + 21));
    cart.aP = 0.1; cart.aQ = 0.0; cart.aR = 0.0; cart.aS = 0.0f; cart.aT = 0.0f;
    beginCase(out, id,
        "scenario=minecart;rail=66;meta=1;axis=x;seed=" + seed + ";ticks=3;type=0"
        + ";pos=" + f64(8.5) + "," + f64(65.0) + "," + f64(8.5) + ";motion=" + f64(0.1) + "," + f64(0.0) + "," + f64(0.0));
    for (int t = 1; t <= 3; t++) {
      w.events.clear(); w.record = true;
      cart.w_(); cartTicks++;
      w.record = false;
      int bx = in.b(cart.aM), by = in.b(cart.aN), bz = in.b(cart.aO);
      row(out, id, "tick",
          "tick=" + t + ";pos_x=" + f64(cart.aM) + ";pos_y=" + f64(cart.aN) + ";pos_z=" + f64(cart.aO)
          + ";motion_x=" + f64(cart.aP) + ";motion_y=" + f64(cart.aQ) + ";motion_z=" + f64(cart.aR)
          + ";yaw=" + f32(cart.aS) + ";pitch=" + f32(cart.aT) + ";block=" + bx + "," + by + "," + bz
          + ";rail_id=" + w.a(bx, by, bz) + ";rail_meta=" + w.e(bx, by, bz) + ";events=" + eventsText(w));
    }
    row(out, id, "state",
        "pos_x=" + f64(cart.aM) + ";pos_y=" + f64(cart.aN) + ";pos_z=" + f64(cart.aO)
        + ";motion_x=" + f64(cart.aP) + ";motion_y=" + f64(cart.aQ) + ";motion_z=" + f64(cart.aR)
        + ";type=" + getInt(cart, yl.class, "d") + ";damage=" + getInt(cart, yl.class, "a")
        + ";rider_present=" + bool(cart.aG != null));
  }

  static void minecartMount(StringBuilder out, String id, long seed) throws Exception {
    W w = world(0, seed);
    for (int x = 0; x < 16; x++) { raw(w, x, 63, 8, 1, 0); raw(w, x, 64, 8, uu.aH.bn, 1); }
    yl cart = new yl(w, 8.5, 65.0, 8.5, 0);
    setField(cart, sn.class, "bs", new Random(seed + 21));
    StubPlayer rider = player(w, seed + 22);
    rider.aM = 8.5; rider.aN = 65.0; rider.aO = 8.5; rider.aS = 20.0f; rider.aT = 5.0f;
    rider.e(8.5, 65.0, 8.5);
    beginCase(out, id,
        "scenario=minecart-mount;seed=" + seed + ";ticks=0;type=0;pos=" + f64(8.5) + "," + f64(65.0) + "," + f64(8.5));
    w.events.clear(); w.record = true;
    boolean result = cart.a(rider); cartInteractCalls++;
    w.record = false;
    row(out, id, "events", "events=" + eventsText(w));
    row(out, id, "state",
        "result=" + bool(result) + ";rider_present=" + bool(cart.aG != null) + ";rider_riding=" + bool(rider.aH != null)
        + ";rider_class=" + (rider.aH == null ? "-" : rider.aH.getClass().getName())
        + ";rider_pos=" + f64(rider.aM) + "," + f64(rider.aN) + "," + f64(rider.aO)
        + ";cart_pos=" + f64(cart.aM) + "," + f64(cart.aN) + "," + f64(cart.aO));
  }

  static String capture(Path jar) throws Exception {
    StringBuilder out = new StringBuilder();
    out.append("#DIMENSIONS_TRANSPORT_NATIVE\t1\tjar=").append(JAR_SHA)
       .append("\trail=").append(uu.aH.bn).append("\twood=").append(uu.y.bn).append("\tstick=").append(gm.B.bf).append('\n');
    out.append("case\tseq\tkind\tpayload\n");
    boatCase(out, "boat-dry-norider", "dry", false, 42);
    boatCase(out, "boat-dry-rider", "dry", true, 42);
    boatCase(out, "boat-partial-norider", "partial", false, 42);
    boatCase(out, "boat-partial-rider", "partial", true, 42);
    boatCase(out, "boat-full-norider", "full", false, 42);
    boatCase(out, "boat-full-rider", "full", true, 42);
    boatDamage(out, "boat-damage-drop", 42);
    minecartStraight(out, "minecart-straight-x", 42);
    minecartMount(out, "minecart-mount-type0", 42);
    return out.toString();
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 1) throw new IllegalArgumentException("DimensionsTransportOracle CLIENT_JAR");
      Path jar = Paths.get(args[0]).toRealPath();
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      Class.forName("uu");
      Class.forName("gm");
      guard(jar);
      Class.forName("fz");
      Class.forName("yl");
      Class.forName("pc");
      String output = capture(jar);
      System.setOut(originalOut);
      byte[] bytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output); originalOut.flush();
      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("fz", false, DimensionsTransportOracle.class.getClassLoader())
          .getProtectionDomain().getCodeSource().getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append("DIMENSIONS_TRANSPORT_NATIVE_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tcode_source=").append(codeSource);
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/').append(System.getProperty("os.arch"));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tfd_copy_constructors=").append(fdCopyConstructors);
      audit.append("\tsynthetic_fd_allocations=").append(syntheticAllocations);
      audit.append("\tsynthetic_fd_ctor_calls=0");
      audit.append("\tsave_access=false\tsave_api_calls=0");
      audit.append("\tboat_ticks=").append(boatTicks).append("\tcart_ticks=").append(cartTicks)
          .append("\tboat_damage_calls=").append(boatDamageCalls).append("\tcart_interact_calls=").append(cartInteractCalls)
          .append("\tboat_mount_calls=").append(boatMountCalls).append("\tdrop_count=").append(dropCount)
          .append("\tset_calls=").append(setCalls).append("\tsound_calls=").append(soundCalls)
          .append("\tparticle_calls=").append(particleCalls).append("\tplayer_allocations=").append(playerAllocations)
          .append("\tguard_classes=").append(guardClassCount);
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(hex(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      audit.append("\toutput_sha256=").append(hex(bytes));
      if (Files.readAllBytes(jar).length == 0) throw new IOException("jar vanished");
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("client JAR changed during capture");
      System.err.println(audit.toString()); System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
