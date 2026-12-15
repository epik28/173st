import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * SAVE-002 native full loaded-world save oracle.
 *
 * The user's world is never opened: the caller passes a pristine input copy and
 * the oracle works only on marked per-case copies below an artifacts work root.
 * The pinned Beta 1.7.3 classes perform the whole quit save
 * (fd.a(int) -> D()/mx/fm for level.dat and kx for the dirty chunks) and the
 * reload. Only the synthetic world object, the TSV protocol and independent
 * hashes/audit live in this class.
 */
public final class SaveFullOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String INPUT_MARKER = "SAVE-002 copied inputs\n";
  static final String CASE_MARKER = "SAVE-002 case copy\n";
  static final String VERIFY_MARKER = "SAVE-002 verify copy\n";
  static final String[] CLASS_NAMES = {
      "mx", "fm", "ld", "to", "qj", "hz", "rj", "as", "ij", "nu", "ei", "sn", "ls", "gs",
      "lm", "fd", "xa", "uu", "kx", "cl", "bf", "ow", "ix", "iz", "hc", "yb", "sp", "xp",
      "rh", "vi", "gm", "jc", "wi", "dl", "js", "p", "sz", "eb", "in"};
  static final String[] INPUT_FILES = {
      "level.dat", "region/r.-1.-1.mcr", "region/r.-1.0.mcr", "region/r.0.-1.mcr", "region/r.0.0.mcr"};
  static final int SPAWN_X = -1, SPAWN_Z = -1;
  static final int SCENE_MIN = -3, SCENE_MAX = 1;
  static final String[] MANDATORY = {
      "all25", "cross-region", "entity", "player", "both", "no-edit", "metadata",
      "new-region", "tile-entity", "second-save"};

  static String hex(byte[] bytes) {
    StringBuilder out = new StringBuilder(bytes.length * 2);
    for (byte value : bytes) out.append(String.format(Locale.ROOT, "%02x", value & 255));
    return out.toString();
  }
  static String sha(byte[] bytes) throws Exception {
    return hex(MessageDigest.getInstance("SHA-256").digest(bytes));
  }
  static String sha(Path path) throws Exception { return sha(Files.readAllBytes(path)); }
  static String readUtf8(Path path) throws IOException {
    return new String(Files.readAllBytes(path), StandardCharsets.UTF_8);
  }
  static String json(Object value) {
    if (value == null) return "null";
    if (value instanceof Number || value instanceof Boolean) return value.toString();
    if (value instanceof Map<?, ?>) {
      StringJoiner out = new StringJoiner(",", "{", "}");
      for (Map.Entry<?, ?> entry : ((Map<?, ?>) value).entrySet())
        out.add(json(entry.getKey().toString()) + ":" + json(entry.getValue()));
      return out.toString();
    }
    if (value instanceof Collection<?>) {
      StringJoiner out = new StringJoiner(",", "[", "]");
      for (Object item : (Collection<?>) value) out.add(json(item));
      return out.toString();
    }
    String text = value.toString();
    StringBuilder out = new StringBuilder("\"");
    for (char c : text.toCharArray()) {
      switch (c) {
        case '"': out.append("\\\""); break;
        case '\\': out.append("\\\\"); break;
        case '\n': out.append("\\n"); break;
        case '\r': out.append("\\r"); break;
        case '\t': out.append("\\t"); break;
        default:
          if (c < 32) out.append(String.format(Locale.ROOT, "\\u%04x", (int) c));
          else out.append(c);
      }
    }
    return out.append('"').toString();
  }

  /** Unsafe is reached reflectively so the source still compiles with --release 8. */
  static final Object UNSAFE;
  static final Method ALLOCATE_INSTANCE, OBJECT_FIELD_OFFSET, PUT_OBJECT;
  static {
    try {
      Class<?> type = Class.forName("sun.misc.Unsafe");
      Field field = type.getDeclaredField("theUnsafe");
      field.setAccessible(true);
      UNSAFE = field.get(null);
      ALLOCATE_INSTANCE = type.getMethod("allocateInstance", Class.class);
      OBJECT_FIELD_OFFSET = type.getMethod("objectFieldOffset", Field.class);
      PUT_OBJECT = type.getMethod("putObject", Object.class, long.class, Object.class);
    } catch (Exception error) {
      throw new ExceptionInInitializerError(error);
    }
  }
  static Object allocate(Class<?> type) throws Exception { return ALLOCATE_INSTANCE.invoke(UNSAFE, type); }
  static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    PUT_OBJECT.invoke(UNSAFE, target, (Long) OBJECT_FIELD_OFFSET.invoke(UNSAFE, field), value);
  }
  static Object get(Object target, Class<?> owner, String name) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    return field.get(target);
  }
  static void setField(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.set(target, value);
  }
  static void setInt(Object target, Class<?> owner, String name, int value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.setInt(target, value);
  }
  static int getInt(Object target, Class<?> owner, String name) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    return field.getInt(target);
  }
  static long doubleBits(double value) { return Double.doubleToRawLongBits(value); }
  static int floatBits(float value) { return Float.floatToRawIntBits(value); }

  /** fd subclass instantiated without its constructor; only fields the native paths need are set. */
  static final class W extends fd {
    W() { super(null, null, null, 0L); }
  }
  /** gs is abstract; v() is the only abstract method and is irrelevant to NBT read/write. */
  static final class P extends gs {
    P(fd world) { super(world); }
    public void v() { }
  }
  /** kx.d is a cl delegate; the quit path never consults it, so any use is a contract violation. */
  static final class StubCL implements cl {
    public boolean a(int x, int z) { throw new UnsupportedOperationException("cl.a"); }
    public lm b(int x, int z) { throw new UnsupportedOperationException("cl.b"); }
    public lm c(int x, int z) { throw new UnsupportedOperationException("cl.c"); }
    public void a(cl other, int x, int z) { throw new UnsupportedOperationException("cl.a(cl)"); }
    public boolean a(boolean save, yb progress) { throw new UnsupportedOperationException("cl.a(Z)"); }
    public boolean a() { throw new UnsupportedOperationException("cl.a()"); }
    public boolean b() { return true; }
    public String c() { return "SAVE-002 synthetic"; }
  }

  static int slot(int cx, int cz) { return (cx & 31) + 32 * (cz & 31); }
  static int regionOf(int chunk) { return chunk >> 5; }
  static String regionName(int cx, int cz) {
    return "region/r." + regionOf(cx) + "." + regionOf(cz) + ".mcr";
  }

  static final class Edit {
    int cx, cz, x, y, z, oldId, newId, oldMeta, newMeta;
  }
  static final class PlayerSpec {
    double[] pos = new double[3];
    float yaw, pitch;
    double[] motion = new double[3];
    float fall;
    int fire, air;
    boolean onGround;
    int health, hurt, death, attack, dimension;
    boolean sleeping;
    int sleepTimer;
    int[] spawn; // null when the row has "-"
    List<int[]> inventory = new ArrayList<>();
  }
  static final class Case {
    String id;
    List<Edit> edits = new ArrayList<>();
    PlayerSpec player;
    Long clock;
    int[] weather; // rainTime raining thunderTime thundering
    int[] dropRegion;
    String injectFixture;
    int injectCx, injectCz;
  }

  static final java.util.regex.Pattern ID = java.util.regex.Pattern.compile("[A-Za-z0-9_-]+");
  static final java.util.regex.Pattern INT = java.util.regex.Pattern.compile("-?(0|[1-9][0-9]*)");
  static final java.util.regex.Pattern HEX64 = java.util.regex.Pattern.compile("[0-9a-f]{16}");
  static final java.util.regex.Pattern HEX32 = java.util.regex.Pattern.compile("[0-9a-f]{8}");

  static int canonicalInt(String text, int line) throws IOException {
    if (!INT.matcher(text).matches()) throw new IOException("corpus line " + line + ": non-canonical integer");
    try { return Integer.parseInt(text); }
    catch (NumberFormatException error) { throw new IOException("corpus line " + line + ": integer overflow"); }
  }
  static long canonicalLong(String text, int line) throws IOException {
    if (!INT.matcher(text).matches()) throw new IOException("corpus line " + line + ": non-canonical integer");
    try { return Long.parseLong(text); }
    catch (NumberFormatException error) { throw new IOException("corpus line " + line + ": integer overflow"); }
  }
  static double hexDouble(String text, int line) throws IOException {
    if (!HEX64.matcher(text).matches()) throw new IOException("corpus line " + line + ": invalid f64 bits");
    return Double.longBitsToDouble(Long.parseUnsignedLong(text, 16));
  }
  static float hexFloat(String text, int line) throws IOException {
    if (!HEX32.matcher(text).matches()) throw new IOException("corpus line " + line + ": invalid f32 bits");
    return Float.intBitsToFloat((int) Long.parseLong(text, 16));
  }

  static Case[] parseCorpus(byte[] data) throws IOException {
    LinkedHashMap<String, Case> cases = new LinkedHashMap<>();
    Set<String> closed = new HashSet<>();
    String current = null;
    String[] lines = new String(data, StandardCharsets.UTF_8).split("\n", -1);
    for (int number = 1; number <= lines.length; number++) {
      String line = lines[number - 1];
      if (line.isEmpty() || line.startsWith("#")) continue;
      String[] f = line.split("\t", -1);
      if (f.length < 2 || !ID.matcher(f[0]).matches())
        throw new IOException("corpus line " + number + ": invalid case id");
      String id = f[0];
      if (!id.equals(current)) {
        if (current != null) closed.add(current);
        if (closed.contains(id)) throw new IOException("corpus line " + number + ": case rows are not contiguous");
        current = id;
      }
      Case item = cases.get(id);
      if (item == null) { item = new Case(); item.id = id; cases.put(id, item); }
      String kind = f[1];
      if (kind.equals("edit")) {
        if (f.length != 9 && f.length != 11) throw new IOException("corpus line " + number + ": invalid edit row");
        Edit edit = new Edit();
        edit.cx = canonicalInt(f[2], number); edit.cz = canonicalInt(f[3], number);
        edit.x = canonicalInt(f[4], number); edit.y = canonicalInt(f[5], number); edit.z = canonicalInt(f[6], number);
        edit.oldId = canonicalInt(f[7], number); edit.newId = canonicalInt(f[8], number);
        edit.oldMeta = f.length == 11 ? canonicalInt(f[9], number) : 0;
        edit.newMeta = f.length == 11 ? canonicalInt(f[10], number) : 0;
        if (edit.cx < SCENE_MIN || edit.cx > SCENE_MAX || edit.cz < SCENE_MIN || edit.cz > SCENE_MAX
            || edit.x < 0 || edit.x > 15 || edit.y < 0 || edit.y > 127 || edit.z < 0 || edit.z > 15
            || edit.oldId < 0 || edit.oldId > 255 || edit.newId < 0 || edit.newId > 255
            || edit.oldMeta < 0 || edit.oldMeta > 15 || edit.newMeta < 0 || edit.newMeta > 15)
          throw new IOException("corpus line " + number + ": edit outside the 5x5 scene contract");
        item.edits.add(edit);
      } else if (kind.equals("player")) {
        if (item.player != null) throw new IOException("corpus line " + number + ": duplicate player row");
        PlayerSpec spec = new PlayerSpec();
        int index = 2;
        for (int i = 0; i < 3; i++) spec.pos[i] = hexDouble(f[index++], number);
        spec.yaw = hexFloat(f[index++], number);
        spec.pitch = hexFloat(f[index++], number);
        for (int i = 0; i < 3; i++) spec.motion[i] = hexDouble(f[index++], number);
        spec.fall = hexFloat(f[index++], number);
        spec.fire = canonicalInt(f[index++], number);
        spec.air = canonicalInt(f[index++], number);
        int onGround = canonicalInt(f[index++], number);
        spec.health = canonicalInt(f[index++], number);
        spec.hurt = canonicalInt(f[index++], number);
        spec.death = canonicalInt(f[index++], number);
        spec.attack = canonicalInt(f[index++], number);
        spec.dimension = canonicalInt(f[index++], number);
        int sleeping = canonicalInt(f[index++], number);
        spec.sleepTimer = canonicalInt(f[index++], number);
        if (f[index].equals("-")) { spec.spawn = null; index++; }
        else {
          spec.spawn = new int[]{canonicalInt(f[index], number), canonicalInt(f[index + 1], number),
                                 canonicalInt(f[index + 2], number)};
          index += 3;
        }
        if (index != f.length - 1) throw new IOException("corpus line " + number + ": invalid player row width");
        spec.onGround = onGround != 0;
        spec.sleeping = sleeping != 0;
        if (onGround < 0 || onGround > 1 || sleeping < 0 || sleeping > 1 || spec.dimension != 0
            || spec.health < 0 || spec.health > 32767 || Math.abs(spec.fire) > 32767 || Math.abs(spec.air) > 32767
            || Math.abs(spec.hurt) > 32767 || Math.abs(spec.death) > 32767 || Math.abs(spec.attack) > 32767
            || Math.abs(spec.sleepTimer) > 32767)
          throw new IOException("corpus line " + number + ": player scalar outside contract");
        for (int i = index; i < f.length; i++) {
          if (f[i].isEmpty()) continue;
          for (String raw : f[i].split(";", -1)) {
            String[] token = raw.split(":", -1);
            if (token.length != 4) throw new IOException("corpus line " + number + ": invalid inventory token");
            int[] entry = new int[4];
            for (int j = 0; j < 4; j++) entry[j] = canonicalInt(token[j], number);
            if (!((entry[0] >= 0 && entry[0] <= 35) || (entry[0] >= 100 && entry[0] <= 103))
                || entry[1] < 0 || entry[1] > 65535 || entry[2] < 1 || entry[2] > 127
                || entry[3] < 0 || entry[3] > 255)
              throw new IOException("corpus line " + number + ": inventory outside contract");
            for (int[] other : spec.inventory)
              if (other[0] == entry[0]) throw new IOException("corpus line " + number + ": duplicate inventory slot");
            spec.inventory.add(entry);
          }
        }
        item.player = spec;
      } else if (kind.equals("clock")) {
        if (f.length != 3 || item.clock != null) throw new IOException("corpus line " + number + ": invalid/duplicate clock row");
        item.clock = canonicalLong(f[2], number);
      } else if (kind.equals("weather")) {
        if (f.length != 6 || item.weather != null) throw new IOException("corpus line " + number + ": invalid/duplicate weather row");
        item.weather = new int[4];
        for (int i = 0; i < 4; i++) item.weather[i] = canonicalInt(f[i + 2], number);
        if (item.weather[1] < 0 || item.weather[1] > 1 || item.weather[3] < 0 || item.weather[3] > 1)
          throw new IOException("corpus line " + number + ": weather flag outside contract");
      } else if (kind.equals("setup")) {
        if (f.length == 5 && f[2].equals("drop-region")) {
          if (item.dropRegion != null) throw new IOException("corpus line " + number + ": duplicate drop-region");
          item.dropRegion = new int[]{canonicalInt(f[3], number), canonicalInt(f[4], number)};
        } else if (f.length == 6 && f[2].equals("inject-tile-entity")) {
          if (item.injectFixture != null) throw new IOException("corpus line " + number + ": duplicate inject-tile-entity");
          item.injectCx = canonicalInt(f[3], number);
          item.injectCz = canonicalInt(f[4], number);
          item.injectFixture = f[5];
          if (!ID.matcher(item.injectFixture).matches())
            throw new IOException("corpus line " + number + ": invalid fixture id");
          if (item.injectCx < SCENE_MIN || item.injectCx > SCENE_MAX || item.injectCz < SCENE_MIN || item.injectCz > SCENE_MAX)
            throw new IOException("corpus line " + number + ": injected chunk outside the scene");
        } else {
          throw new IOException("corpus line " + number + ": invalid setup row");
        }
      } else if (kind.equals("case")) {
        if (f.length != 2) throw new IOException("corpus line " + number + ": invalid case row");
      } else {
        throw new IOException("corpus line " + number + ": unknown kind " + kind);
      }
    }
    validateCases(cases);
    return cases.values().toArray(new Case[0]);
  }

  static void validateCases(LinkedHashMap<String, Case> cases) throws IOException {
    if (cases.size() != MANDATORY.length)
      throw new IOException("corpus must contain exactly " + MANDATORY.length + " cases");
    int index = 0;
    for (Map.Entry<String, Case> entry : cases.entrySet()) {
      String expected = MANDATORY[index++];
      if (!entry.getKey().equals(expected))
        throw new IOException("corpus case order must be " + String.join(",", MANDATORY));
      Case item = entry.getValue();
      if (item.id.equals("all25")) {
        require(item.edits.size() == 25, "all25 must edit all 25 chunks");
        Set<String> seen = new HashSet<>();
        for (Edit edit : item.edits) seen.add(edit.cx + "," + edit.cz);
        require(seen.size() == 25, "all25 must edit each chunk exactly once");
      } else if (item.id.equals("cross-region")) {
        require(item.edits.size() == 4, "cross-region must edit four chunks");
        Set<String> seen = new HashSet<>();
        for (Edit edit : item.edits) seen.add(edit.cx + "," + edit.cz);
        require(seen.equals(new HashSet<>(Arrays.asList("-1,-1", "0,-1", "-1,0", "0,0"))),
                "cross-region chunks");
      } else if (item.id.equals("entity")) {
        require(item.edits.size() == 1 && item.edits.get(0).cx == 0 && item.edits.get(0).cz == -3,
                "entity must edit chunk (0,-3)");
        require(item.player == null, "entity case has no player row");
      } else if (item.id.equals("player")) {
        require(item.edits.isEmpty() && item.player != null, "player case");
        require(item.clock == null && item.weather == null && item.dropRegion == null && item.injectFixture == null,
                "player case has no setup rows");
      } else if (item.id.equals("both")) {
        require(item.edits.size() >= 2 && item.player != null && item.clock != null && item.weather != null,
                "both case");
      } else if (item.id.equals("no-edit")) {
        require(item.edits.isEmpty() && item.player == null && item.clock == null && item.weather == null
                && item.dropRegion == null && item.injectFixture == null, "no-edit case");
      } else if (item.id.equals("metadata")) {
        require(item.edits.size() == 1, "metadata case");
        Edit edit = item.edits.get(0);
        require(edit.oldId == edit.newId && edit.oldMeta != edit.newMeta, "metadata edit must be metadata-only");
      } else if (item.id.equals("new-region")) {
        require(item.dropRegion != null && item.dropRegion[0] == 0 && item.dropRegion[1] == 0,
                "new-region must drop region 0,0");
        boolean inside = false;
        for (Edit edit : item.edits) inside |= regionOf(edit.cx) == 0 && regionOf(edit.cz) == 0;
        require(inside, "new-region must edit a chunk of region 0,0");
      } else if (item.id.equals("tile-entity")) {
        require(item.injectFixture != null && item.injectCx == 1 && item.injectCz == 1,
                "tile-entity injection");
        boolean inside = false;
        for (Edit edit : item.edits) inside |= edit.cx == 1 && edit.cz == 1;
        require(inside, "tile-entity must edit the injected chunk");
      } else if (item.id.equals("second-save")) {
        require(item.edits.size() == 2, "second-save needs two edits");
        Edit a = item.edits.get(0), b = item.edits.get(1);
        require(a.cx == b.cx && a.cz == b.cz && (a.x != b.x || a.y != b.y || a.z != b.z),
                "second-save edits must differ");
      }
    }
  }
  static void require(boolean condition, String message) throws IOException {
    if (!condition) throw new IOException("corpus contract: " + message);
  }

  static Map<String, ij> nbtMap(nu compound) throws Exception {
    Field field = nu.class.getDeclaredField("a");
    field.setAccessible(true);
    return (Map<String, ij>) field.get(compound);
  }
  static List<String> sortedKeys(nu compound) throws Exception {
    List<String> keys = new ArrayList<>();
    for (String key : nbtMap(compound).keySet()) keys.add(key);
    Collections.sort(keys);
    return keys;
  }
  /** Read one long Data field without constructing an ei (used to observe the quit-path order). */
  static long levelLong(Path levelDat, String name) throws Exception {
    try (InputStream in = Files.newInputStream(levelDat)) {
      nu root = as.a(in);
      return root.k("Data").f(name);
    }
  }
  static byte[] readAll(InputStream input) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[8192];
    int count;
    while ((count = input.read(buffer)) != -1) out.write(buffer, 0, count);
    return out.toByteArray();
  }

  static void applyPlayer(P player, PlayerSpec spec) throws Exception {
    player.bo = 0.0f; // bo is added to Pos.y by sn.d; the corpus stores the exact saved NBT unit
    player.aM = spec.pos[0]; player.aN = spec.pos[1]; player.aO = spec.pos[2];
    player.aS = spec.yaw; player.aT = spec.pitch;
    player.aP = spec.motion[0]; player.aQ = spec.motion[1]; player.aR = spec.motion[2];
    player.bk = spec.fall;
    player.bv = spec.fire;
    player.bz = spec.air;
    player.aX = spec.onGround;
    player.Y = spec.health;
    player.aa = spec.hurt;
    player.ad = spec.death;
    player.ae = spec.attack;
    player.m = spec.dimension;
    player.u = spec.sleeping;
    setInt(player, gs.class, "a", spec.sleepTimer);
    setField(player, gs.class, "b", spec.spawn == null ? null : new br(spec.spawn[0], spec.spawn[1], spec.spawn[2]));
    Arrays.fill(player.c.a, null);
    Arrays.fill(player.c.b, null);
    for (int[] entry : spec.inventory) {
      iz stack = new iz(entry[1], entry[2], entry[3]);
      if (entry[0] < 36) player.c.a[entry[0]] = stack;
      else player.c.b[entry[0] - 100] = stack;
    }
  }

  static void checkPlayer(P player, PlayerSpec spec, String where) throws Exception {
    checkBits(doubleBits(player.aM), doubleBits(spec.pos[0]), where + ": Pos.x");
    checkBits(doubleBits(player.aN), doubleBits(spec.pos[1]), where + ": Pos.y");
    checkBits(doubleBits(player.aO), doubleBits(spec.pos[2]), where + ": Pos.z");
    checkBits(floatBits(player.aS), floatBits(spec.yaw), where + ": Rotation.yaw");
    checkBits(floatBits(player.aT), floatBits(spec.pitch), where + ": Rotation.pitch");
    checkBits(doubleBits(player.aP), doubleBits(spec.motion[0]), where + ": Motion.x");
    checkBits(doubleBits(player.aQ), doubleBits(spec.motion[1]), where + ": Motion.y");
    checkBits(doubleBits(player.aR), doubleBits(spec.motion[2]), where + ": Motion.z");
    checkBits(floatBits(player.bk), floatBits(spec.fall), where + ": FallDistance");
    if (player.bv != spec.fire) throw new IOException(where + ": Fire differs");
    if (player.bz != spec.air) throw new IOException(where + ": Air differs");
    if (player.aX != spec.onGround) throw new IOException(where + ": OnGround differs");
    if (player.Y != spec.health) throw new IOException(where + ": Health differs");
    if (player.aa != spec.hurt) throw new IOException(where + ": HurtTime differs");
    if (player.ad != spec.death) throw new IOException(where + ": DeathTime differs");
    if (player.ae != spec.attack) throw new IOException(where + ": AttackTime differs");
    if (player.m != spec.dimension) throw new IOException(where + ": Dimension differs");
    if (spec.sleeping) {
      // gs.a(nu) wakes a sleeping player (a(true,true,false)); the exact written
      // Sleeping/SleepTimer bytes are pinned by the canonical player_nbt_sha256.
      if (player.u) throw new IOException(where + ": native read did not wake the sleeping player");
    } else {
      if (player.u) throw new IOException(where + ": Sleeping differs");
      if (getInt(player, gs.class, "a") != spec.sleepTimer) throw new IOException(where + ": SleepTimer differs");
    }
    br spawn = (br) get(player, gs.class, "b");
    if (spec.spawn == null) {
      if (spawn != null) throw new IOException(where + ": SpawnXYZ must be absent");
    } else if (spawn == null || spawn.a != spec.spawn[0] || spawn.b != spec.spawn[1] || spawn.c != spec.spawn[2]) {
      throw new IOException(where + ": SpawnXYZ differs");
    }
    boolean[] seen = new boolean[104];
    for (int[] entry : spec.inventory) {
      seen[entry[0]] = true;
      iz actual = entry[0] < 36 ? player.c.a[entry[0]] : player.c.b[entry[0] - 100];
      if (actual == null || actual.c != entry[1] || actual.a != entry[2] || getInt(actual, iz.class, "d") != entry[3])
        throw new IOException(where + ": inventory slot " + entry[0] + " differs");
    }
    for (int inventorySlot = 0; inventorySlot < 36; inventorySlot++)
      if (!seen[inventorySlot] && player.c.a[inventorySlot] != null)
        throw new IOException(where + ": unexpected main inventory slot " + inventorySlot);
    for (int armorSlot = 0; armorSlot < 4; armorSlot++)
      if (!seen[armorSlot + 100] && player.c.b[armorSlot] != null)
        throw new IOException(where + ": unexpected armor slot " + (armorSlot + 100));
  }
  static void checkBits(long actual, long expected, String where) throws IOException {
    if (actual != expected)
      throw new IOException(where + " differs: " + Long.toHexString(actual) + " != " + Long.toHexString(expected));
  }
  static void checkBits(int actual, int expected, String where) throws IOException {
    if (actual != expected)
      throw new IOException(where + " differs: " + Integer.toHexString(actual) + " != " + Integer.toHexString(expected));
  }

  static Map<String, Object> regionAudit(qj region, Path path) throws Exception {
    Field locations = qj.class.getDeclaredField("d");
    Field timestamps = qj.class.getDeclaredField("e");
    locations.setAccessible(true);
    timestamps.setAccessible(true);
    int[] location = ((int[]) locations.get(region)).clone();
    int[] timestamp = ((int[]) timestamps.get(region)).clone();
    List<String> occupied = new ArrayList<>();
    for (int slot = 0; slot < 1024; slot++)
      if (location[slot] != 0 || timestamp[slot] != 0)
        occupied.add(slot + ":" + (location[slot] >>> 8) + ":" + (location[slot] & 255) + ":" + Integer.toUnsignedLong(timestamp[slot]));
    Map<String, Object> result = new LinkedHashMap<>();
    result.put("occupied", occupied);
    result.put("file_length", Files.size(path));
    return result;
  }

  static final class RegionState {
    int[] locations, timestamps;
    long fileLength;
  }

  /** Header/timestamp snapshot of every existing region file (opened through rj). */
  static Map<String, RegionState> snapshotRegions(Path worldDir) throws Exception {
    Map<String, RegionState> result = new TreeMap<>();
    Field locations = qj.class.getDeclaredField("d");
    Field timestamps = qj.class.getDeclaredField("e");
    locations.setAccessible(true);
    timestamps.setAccessible(true);
    for (String name : regionFiles(worldDir)) {
      String[] parts = name.split("\\.");
      int rx = Integer.parseInt(parts[1]), rz = Integer.parseInt(parts[2]);
      qj region = rj.a(worldDir.toFile(), rx, rz);
      RegionState state = new RegionState();
      state.locations = ((int[]) locations.get(region)).clone();
      state.timestamps = ((int[]) timestamps.get(region)).clone();
      state.fileLength = Files.size(worldDir.resolve("region").resolve(name));
      result.put(name, state);
    }
    return result;
  }

  static Map<String, Object> headerAudit(Map<String, RegionState> before, Map<String, RegionState> after) {
    Map<String, Object> result = new TreeMap<>();
    Set<String> names = new TreeSet<>(before.keySet());
    names.addAll(after.keySet());
    for (String name : names) {
      RegionState first = before.get(name), second = after.get(name);
      Map<String, Object> entry = new LinkedHashMap<>();
      List<String> occupied = new ArrayList<>();
      List<String> timestampChanged = new ArrayList<>();
      if (second != null) {
        for (int slot = 0; slot < 1024; slot++) {
          int location = second.locations[slot];
          if (location == 0 && second.timestamps[slot] == 0) continue;
          occupied.add(slot + ":" + (location >>> 8) + ":" + (location & 255));
          int old = first == null ? 0 : first.timestamps[slot];
          if (old != second.timestamps[slot]) timestampChanged.add(Integer.toString(slot));
        }
      }
      entry.put("file_length_before", first == null ? null : first.fileLength);
      entry.put("file_length_after", second == null ? null : second.fileLength);
      entry.put("occupied", occupied);
      entry.put("timestamp_changed_slots", timestampChanged);
      result.put(name, entry);
    }
    return result;
  }

  static Map<String, String> fileHashes(Path worldDir) throws Exception {
    Map<String, String> result = new TreeMap<>();
    for (String name : INPUT_FILES) result.put(name, sha(worldDir.resolve(name)));
    return result;
  }

  static List<String> regionFiles(Path worldDir) throws IOException {
    List<String> names = new ArrayList<>();
    Path region = worldDir.resolve("region");
    if (Files.isDirectory(region)) {
      DirectoryStream<Path> stream = Files.newDirectoryStream(region, "r.*.*.mcr");
      for (Path path : stream) names.add(path.getFileName().toString());
      stream.close();
    }
    Collections.sort(names);
    return names;
  }

  static void copySave(Path worldDir, Path target) throws IOException {
    Files.createDirectories(target.resolve("region"));
    Files.copy(worldDir.resolve("level.dat"), target.resolve("level.dat"));
    if (Files.isRegularFile(worldDir.resolve("level.dat_old")))
      Files.copy(worldDir.resolve("level.dat_old"), target.resolve("level.dat_old"));
    for (String name : regionFiles(worldDir))
      Files.copy(worldDir.resolve("region").resolve(name), target.resolve("region").resolve(name));
  }

  static String oldStatus(Path worldDir, String sourceLevelSha, String firstLevelSha, String point) throws Exception {
    Path old = worldDir.resolve("level.dat_old");
    if (!Files.isRegularFile(old)) return "absent";
    String value = sha(old);
    if (point.equals("first")) return value.equals(sourceLevelSha) ? "source" : "violated";
    return value.equals(firstLevelSha) ? "first-save" : "violated";
  }

  static final class Capture {
    String point;
    long sourceLastPlayed, sourceSizeOnDisk;
    String sourceLevelSha;
    long firstLastPlayed, firstSizeOnDisk, firstDelta;
    long secondLastPlayed = -1, secondSizeOnDisk = -1, secondDelta = -1;
    String firstLevelSha, firstLevelOldSha, firstLevelOldStatus;
    String secondLevelSha, secondLevelOldSha, secondLevelOldStatus;
    String pointLevelOldStatus, newRegionStatus;
    long pointLastPlayed, pointSizeOnDisk;
    Map<String, String> edits = new LinkedHashMap<>();
    Map<String, Object> secondEdit;
    Map<String, String> pointHashes;
    List<String> sourcePlayerKeys = new ArrayList<>(), writtenPlayerKeys;
    String droppedPlayerFields;
    int sourceEntities = -1, reloadEntities = -1, sourceTiles = -1, reloadTiles = -1;
  }

  public static void main(String[] args) throws Exception {
    final PrintStream originalOut = System.out;
    final ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    System.setOut(new PrintStream(bootstrap, true, "UTF-8"));
    try {
      if (args.length != 5) throw new IOException("SaveFullOracle JAR PRISTINE_DIR WORK_ROOT RETAINED_DIR AUDIT_JSON");
      Path jar = Paths.get(args[0]).toRealPath();
      Path pristine = Paths.get(args[1]).toRealPath();
      Path work = Paths.get(args[2]).toRealPath();
      Path retained = Paths.get(args[3]).toAbsolutePath().normalize();
      Path auditPath = Paths.get(args[4]).toAbsolutePath().normalize();
      if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong original JAR SHA-256");
      if (!pristine.toString().contains("/artifacts/") || !work.toString().contains("/artifacts/"))
        throw new IOException("pristine/work directories must be disposable artifacts paths");
      if (Files.isSymbolicLink(pristine.resolve(".save-input-copy"))
          || !readUtf8(pristine.resolve(".save-input-copy")).equals(INPUT_MARKER))
        throw new IOException("pristine input copy marker is missing or invalid");
      for (String name : INPUT_FILES)
        if (Files.isSymbolicLink(pristine.resolve(name)) || !Files.isRegularFile(pristine.resolve(name)))
          throw new IOException("pristine input is missing/unsafe: " + name);
      if (retained.startsWith(pristine) || pristine.startsWith(retained) || auditPath.startsWith(pristine)
          || retained.startsWith(work) || work.startsWith(retained) || auditPath.startsWith(work))
        throw new IOException("output and input directories overlap");
      Files.createDirectories(retained);

      Map<String, String> codeSources = new TreeMap<>();
      Map<String, String> classHashes = new TreeMap<>();
      for (String name : CLASS_NAMES) {
        Class<?> type = Class.forName(name);
        if (type.getProtectionDomain().getCodeSource() == null)
          throw new IOException("native class has no CodeSource: " + name);
        Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
        if (!source.equals(jar)) throw new IOException("native class not loaded from supplied JAR: " + name);
        codeSources.put(name, source.toString());
        try (InputStream bytes = type.getResourceAsStream("/" + name + ".class")) {
          if (bytes == null) throw new IOException("missing class bytes: " + name);
          classHashes.put(name, sha(readAll(bytes)));
        }
      }

      byte[] corpusBytes = readAll(System.in);
      Files.write(retained.resolve("corpus.tsv"), corpusBytes, StandardOpenOption.CREATE_NEW);
      Case[] cases = parseCorpus(corpusBytes);
      Map<String, Object> audits = new LinkedHashMap<>();
      StringBuilder rows = new StringBuilder();
      Map<String, String> pristineBefore = new TreeMap<>();
      for (String name : INPUT_FILES) pristineBefore.put(name, sha(pristine.resolve(name)));

      for (Case item : cases) {
        Path caseRoot = work.resolve("case-" + item.id + "-java");
        Path worldDir = caseRoot.resolve("world");
        if (!worldDir.toRealPath().startsWith(work) || Files.isSymbolicLink(worldDir)
            || !readUtf8(worldDir.resolve(".save-case-copy")).equals(CASE_MARKER))
          throw new IOException(item.id + ": per-case copy marker is missing or invalid");
        Map<String, String> inputBefore = new TreeMap<>();
        for (String name : INPUT_FILES) inputBefore.put(name, sha(worldDir.resolve(name)));
        Path retainedCase = retained.resolve(item.id);
        if (Files.exists(retainedCase)) throw new IOException(item.id + ": retained directory already exists");
        Files.createDirectories(retainedCase);

        Map<String, Object> audit = new LinkedHashMap<>();
        audit.put("case_id", item.id);
        audit.put("jar_sha256", JAR_SHA);
        audit.put("class_sha256", classHashes);
        audit.put("code_sources", codeSources);
        audit.put("input_hashes_before", inputBefore);
        audit.put("region_files_before", regionFiles(worldDir));
        long started = System.currentTimeMillis();
        Capture capture = new Capture();

        W world = (W) allocate(W.class);
        mx handler = new mx(worldDir.toFile(), "", false);
        ei meta = handler.c();
        if (meta == null) throw new IOException(item.id + ": native level.dat read returned null");
        kx provider = (kx) allocate(kx.class); // kx has no constructor in the shipped class file
        ld loader = new ld(worldDir.toFile());
        hc mapStorage = new hc(handler);
        xa dimension = xa.a(0);
        dimension.e();
        put(world, fd.class, "w", handler);
        put(world, fd.class, "t", dimension);
        world.x = meta;
        world.v = provider;
        world.z = mapStorage;
        world.d = new ArrayList();
        put(world, fd.class, "C", new ArrayList());
        setField(provider, kx.class, "d", new StubCL());
        setField(provider, kx.class, "e", loader);
        setField(provider, kx.class, "g", world);
        lm[] chunks = new lm[1024];
        setField(provider, kx.class, "f", chunks);

        capture.sourceLastPlayed = meta.l();
        capture.sourceSizeOnDisk = meta.g();
        capture.sourceLevelSha = inputBefore.get("level.dat");
        if (item.clock != null) meta.a((long) item.clock);
        if (item.weather != null) {
          meta.f(item.weather[0]);
          meta.b(item.weather[1] != 0);
          meta.e(item.weather[2]);
          meta.a(item.weather[3] != 0);
        }

        Map<String, RegionState> regionsBefore = snapshotRegions(worldDir);
        for (int cz = SCENE_MIN; cz <= SCENE_MAX; cz++) {
          for (int cx = SCENE_MIN; cx <= SCENE_MAX; cx++) {
            lm chunk = loader.a(world, cx, cz);
            if (chunk == null) throw new IOException(item.id + ": source chunk absent " + cx + "," + cz);
            chunks[slot(cx, cz)] = chunk;
            chunk.r = world.t();
          }
        }
        if (item.id.equals("entity")) capture.sourceEntities = countEntities(chunks[slot(0, -3)]);
        if (item.injectFixture != null) capture.sourceTiles = chunks[slot(item.injectCx, item.injectCz)].l.size();

        if (item.dropRegion != null) {
          rj.a();
          Path regionPath = worldDir.resolve(regionName(item.dropRegion[0] << 5, item.dropRegion[1] << 5));
          if (!Files.isRegularFile(regionPath)) throw new IOException(item.id + ": drop-region target is absent");
          Files.delete(regionPath);
        }

        int firstPass = item.id.equals("second-save") ? item.edits.size() - 1 : item.edits.size();
        for (int editIndex = 0; editIndex < firstPass; editIndex++) {
          Edit edit = item.edits.get(editIndex);
          lm chunk = chunks[slot(edit.cx, edit.cz)];
          if (chunk == null) throw new IOException(item.id + ": edited chunk was not loaded");
          int id = chunk.a(edit.x, edit.y, edit.z);
          int metadata = chunk.b(edit.x, edit.y, edit.z);
          if (id != edit.oldId || metadata != edit.oldMeta)
            throw new IOException(item.id + ": source block differs at " + edit.cx + "," + edit.cz + " "
                + edit.x + "," + edit.y + "," + edit.z + ": " + id + "/" + metadata);
          if (!chunk.a(edit.x, edit.y, edit.z, edit.newId, edit.newMeta))
            throw new IOException(item.id + ": native block edit failed");
          capture.edits.put(edit.cx + "," + edit.cz + ":" + edit.x + "," + edit.y + "," + edit.z,
                            id + "/" + metadata + "->" + edit.newId + "/" + edit.newMeta);
        }

        P player = null;
        if (item.player != null) {
          nu source = meta.h();
          if (source == null) throw new IOException(item.id + ": source Data.Player is absent");
          capture.sourcePlayerKeys = sortedKeys(source);
          player = new P(world);
          player.e(source);
          meta.a((nu) null);
          applyPlayer(player, item.player);
          world.d.add(player);
        } else {
          capture.sourcePlayerKeys = new ArrayList<>();
        }

        capture.firstDelta = runQuitLoop(world, capture.sourceSizeOnDisk);
        copySave(worldDir, retainedCase.resolve("first"));
        capture.firstLevelSha = sha(worldDir.resolve("level.dat"));
        capture.firstLevelOldSha = Files.isRegularFile(worldDir.resolve("level.dat_old"))
            ? sha(worldDir.resolve("level.dat_old")) : "-";
        capture.firstLevelOldStatus = oldStatus(worldDir, capture.sourceLevelSha, capture.firstLevelSha, "first");
        capture.firstLastPlayed = levelLong(worldDir.resolve("level.dat"), "LastPlayed");
        capture.firstSizeOnDisk = levelLong(worldDir.resolve("level.dat"), "SizeOnDisk");
        Map<String, RegionState> regionsAfter = snapshotRegions(worldDir);
        capture.pointHashes = fileHashes(worldDir);

        if (item.id.equals("second-save")) {
          // No mx.c() between the saves: second D() must write source + delta(first).
          for (int index = item.edits.size() - 1; index < item.edits.size(); index++) {
            Edit edit = item.edits.get(index);
            lm chunk = chunks[slot(edit.cx, edit.cz)];
              if (chunk.a(edit.x, edit.y, edit.z) != edit.oldId || chunk.b(edit.x, edit.y, edit.z) != edit.oldMeta)
              throw new IOException(item.id + ": second source block differs at " + edit.x + "," + edit.y + "," + edit.z
                  + ": " + chunk.a(edit.x, edit.y, edit.z) + "/" + chunk.b(edit.x, edit.y, edit.z));
            if (!chunk.a(edit.x, edit.y, edit.z, edit.newId, edit.newMeta))
              throw new IOException(item.id + ": second native block edit failed");
            capture.secondEdit = new LinkedHashMap<>();
            capture.secondEdit.put("chunk", edit.cx + "," + edit.cz);
            capture.secondEdit.put("block", edit.x + "," + edit.y + "," + edit.z);
          }
          if (player != null) player.Y -= 1;
          long accumulated = capture.sourceSizeOnDisk + capture.firstDelta;
          capture.secondDelta = runQuitLoop(world, accumulated);
          copySave(worldDir, retainedCase.resolve("second"));
          capture.secondLevelSha = sha(worldDir.resolve("level.dat"));
          capture.secondLevelOldSha = Files.isRegularFile(worldDir.resolve("level.dat_old"))
              ? sha(worldDir.resolve("level.dat_old")) : "-";
          capture.secondLevelOldStatus = oldStatus(worldDir, capture.sourceLevelSha, capture.firstLevelSha, "second");
          capture.secondLastPlayed = levelLong(worldDir.resolve("level.dat"), "LastPlayed");
          capture.secondSizeOnDisk = levelLong(worldDir.resolve("level.dat"), "SizeOnDisk");
          regionsAfter = snapshotRegions(worldDir);
          capture.pointHashes = fileHashes(worldDir);
          capture.point = "second";
        } else {
          capture.point = "first";
        }

        Path pointDir = retainedCase.resolve(capture.point);
        ei pointMeta = handler.c();
        if (pointMeta == null) throw new IOException(item.id + ": row-point level.dat is absent");
        capture.pointLastPlayed = pointMeta.l();
        capture.pointSizeOnDisk = pointMeta.g();
        if (capture.point.equals("first")) {
          if (capture.pointLastPlayed != capture.firstLastPlayed || capture.pointSizeOnDisk != capture.firstSizeOnDisk
              || !sha(pointDir.resolve("level.dat")).equals(capture.firstLevelSha))
            throw new IOException(item.id + ": row-point level.dat changed after capture");
          capture.pointLevelOldStatus = capture.firstLevelOldStatus;
        } else {
          if (capture.pointLastPlayed != capture.secondLastPlayed || capture.pointSizeOnDisk != capture.secondSizeOnDisk
              || !sha(pointDir.resolve("level.dat")).equals(capture.secondLevelSha))
            throw new IOException(item.id + ": second level.dat changed after capture");
          capture.pointLevelOldStatus = capture.secondLevelOldStatus;
        }
        world.x = pointMeta;

        String dropped = "-";
        if (player != null) {
          nu written = pointMeta.h();
          if (written == null) throw new IOException(item.id + ": written Player is absent");
          capture.writtenPlayerKeys = sortedKeys(written);
          P reloaded = new P(world);
          reloaded.e(written);
          checkPlayer(reloaded, item.player, item.id + " " + capture.point + " reload");
          List<String> gone = new ArrayList<>();
          for (String key : capture.sourcePlayerKeys)
            if (!capture.writtenPlayerKeys.contains(key)) gone.add(key);
          Collections.sort(gone);
          dropped = gone.isEmpty() ? "-" : String.join(",", gone);
        }
        capture.droppedPlayerFields = dropped;

        // Reload every affected chunk through the original read path.
        Set<String> affected = new LinkedHashSet<>();
        for (Edit edit : item.edits) affected.add(edit.cx + "," + edit.cz);
        for (String key : affected) {
          String[] pair = key.split(",");
          int cx = Integer.parseInt(pair[0]), cz = Integer.parseInt(pair[1]);
          lm chunk = loader.a(world, cx, cz);
          if (chunk == null) throw new IOException(item.id + ": reloaded chunk absent " + key);
          chunks[slot(cx, cz)] = chunk;
          for (Edit edit : item.edits) {
            if (edit.cx != cx || edit.cz != cz) continue;
            if (chunk.a(edit.x, edit.y, edit.z) != edit.newId || chunk.b(edit.x, edit.y, edit.z) != edit.newMeta)
              throw new IOException(item.id + ": edit missing after reload at " + key);
          }
        }
        if (item.injectFixture != null) {
          lm chunk = loader.a(world, item.injectCx, item.injectCz);
          if (chunk == null) throw new IOException(item.id + ": injected chunk absent after reload");
          if (chunk.l.isEmpty()) throw new IOException(item.id + ": injected tile entity did not survive");
          capture.reloadTiles = chunk.l.size();
        }
        if (item.id.equals("entity")) capture.reloadEntities = countEntities(loader.a(world, 0, -3));

        if (!capture.point.equals("second")) {
          // Continue the session: second edit + save + reload through native paths.
          lm chunk = loader.a(world, 0, 0);
          if (chunk == null) throw new IOException(item.id + ": continuation chunk absent");
          chunks[slot(0, 0)] = chunk;
          int[] target = findStone(chunk, item);
          if (target == null) throw new IOException(item.id + ": no continuation stone");
          if (!chunk.a(target[0], target[1], target[2], 3, 0))
            throw new IOException(item.id + ": continuation edit failed");
          if (player != null) {
            player.bo = 0.0f;
            player.Y -= 1;
          }
          runQuitLoop(world, -1);
          ei meta3 = handler.c();
          if (meta3 == null) throw new IOException(item.id + ": continuation level.dat absent");
          world.x = meta3;
          if (player != null) {
            nu written = meta3.h();
            if (written == null) throw new IOException(item.id + ": continuation Player absent");
            P reloaded = new P(world);
            reloaded.e(written);
            if (reloaded.Y != player.Y) throw new IOException(item.id + ": continuation player edit missing");
          }
          lm chunk2 = loader.a(world, 0, 0);
          if (chunk2 == null || chunk2.a(target[0], target[1], target[2]) != 3)
            throw new IOException(item.id + ": continuation edit missing after reload");
          capture.secondEdit = new LinkedHashMap<>();
          capture.secondEdit.put("chunk", "0,0");
          capture.secondEdit.put("block", target[0] + "," + target[1] + "," + target[2]);
        }

        List<String> afterFiles = regionFiles(worldDir);
        if (item.dropRegion != null) {
          Path regionPath = worldDir.resolve(regionName(item.dropRegion[0] << 5, item.dropRegion[1] << 5));
          capture.newRegionStatus = Files.isRegularFile(regionPath) ? "created" : "violated";
        } else {
          capture.newRegionStatus = afterFiles.equals((List<String>) audit.get("region_files_before"))
              ? "absent" : "violated";
        }
        audit.put("row_point", capture.point);
        audit.put("source_last_played", capture.sourceLastPlayed);
        audit.put("source_size_on_disk", capture.sourceSizeOnDisk);
        audit.put("source_level_sha256", capture.sourceLevelSha);
        audit.put("started_ms", started);
        audit.put("first_written_last_played", capture.firstLastPlayed);
        audit.put("first_written_size_on_disk", capture.firstSizeOnDisk);
        audit.put("first_alloc_delta", capture.firstDelta);
        audit.put("first_level_sha256", capture.firstLevelSha);
        audit.put("first_level_old_sha256", capture.firstLevelOldSha);
        audit.put("first_level_old_status", capture.firstLevelOldStatus);
        audit.put("second_written_last_played", capture.secondLastPlayed);
        audit.put("second_written_size_on_disk", capture.secondSizeOnDisk);
        audit.put("second_alloc_delta", capture.secondDelta);
        audit.put("second_level_sha256", capture.secondLevelSha);
        audit.put("second_level_old_sha256", capture.secondLevelOldSha);
        audit.put("second_level_old_status", capture.secondLevelOldStatus);
        audit.put("point_level_old_status", capture.pointLevelOldStatus);
        audit.put("new_region_status", capture.newRegionStatus);
        audit.put("region_files_after", afterFiles);
        audit.put("region_headers", headerAudit(regionsBefore, regionsAfter));
        audit.put("edits", capture.edits);
        audit.put("second_edit", capture.secondEdit);
        audit.put("source_player_keys", capture.sourcePlayerKeys);
        audit.put("written_player_keys", capture.writtenPlayerKeys);
        audit.put("native_dropped_player_fields", capture.droppedPlayerFields);
        audit.put("source_entities", capture.sourceEntities);
        audit.put("reload_entities", capture.reloadEntities);
        audit.put("source_tiles", capture.sourceTiles);
        audit.put("reload_tiles", capture.reloadTiles);
        audit.put("reload_native", "ok");
        audit.put("finished_ms", System.currentTimeMillis());
        audit.put("elapsed_ms", System.currentTimeMillis() - started);
        Map<String, String> inputAfter = new TreeMap<>();
        for (String name : inputBefore.keySet()) inputAfter.put(name, sha(worldDir.resolve(name)));
        audit.put("input_hashes_after", inputAfter);
        boolean regionsSame = true;
        for (String name : INPUT_FILES)
          if (!name.equals("level.dat")) regionsSame &= capture.pointHashes.get(name).equals(inputBefore.get(name));
        audit.put("regions_byte_identical", regionsSame);
        audit.put("working_copy_mutated", !inputAfter.equals(inputBefore));
        audits.put(item.id, audit);
        rows.append(item.id).append('\t')
            .append(capture.point).append('\t')
            .append(capture.pointLastPlayed).append('\t')
            .append(capture.pointSizeOnDisk).append('\t')
            .append(capture.firstDelta).append('\t')
            .append(capture.secondDelta).append('\t')
            .append(capture.pointLevelOldStatus).append('\t')
            .append(capture.newRegionStatus).append('\t')
            .append("ok").append('\t')
            .append(retainedCase.toString()).append('\n');
        rj.a();
      }

      Map<String, String> pristineAfter = new TreeMap<>();
      for (String name : pristineBefore.keySet()) pristineAfter.put(name, sha(pristine.resolve(name)));
      if (!pristineAfter.equals(pristineBefore)) throw new IOException("pristine input copy changed during native run");
      Map<String, Object> root = new LinkedHashMap<>();
      root.put("jar_sha256", JAR_SHA);
      root.put("class_sha256", classHashes);
      root.put("code_sources", codeSources);
      root.put("pristine_hashes_before", pristineBefore);
      root.put("pristine_hashes_after", pristineAfter);
      root.put("bootstrap_stdout_length", bootstrap.size());
      root.put("native_classes_initialized", CLASS_NAMES);
      root.put("scene", sceneList());
      root.put("cases", audits);
      Files.write(auditPath, (json(root) + "\n").getBytes(StandardCharsets.UTF_8), StandardOpenOption.CREATE_NEW);
      System.setOut(originalOut);
      originalOut.print(rows);
      originalOut.flush();
      System.err.print("SAVE_FULL_ORACLE_OK cases=" + cases.length + " classes=" + CLASS_NAMES.length + "\n");
    } catch (Throwable error) {
      System.setOut(originalOut);
      error.printStackTrace();
      System.exit(1);
    }
  }

  static List<String> sceneList() {
    List<String> scene = new ArrayList<>();
    for (int cz = SCENE_MIN; cz <= SCENE_MAX; cz++)
      for (int cx = SCENE_MIN; cx <= SCENE_MAX; cx++) scene.add(cx + "," + cz);
    return scene;
  }

  /** Runs the real quit loop and returns the allocation delta accumulated in the in-memory ei. */
  static long runQuitLoop(W world, long baseSizeOnDisk) throws Exception {
    long before = world.x.g();
    if (baseSizeOnDisk >= 0 && before != baseSizeOnDisk)
      throw new IOException("in-memory SizeOnDisk does not match the expected accumulation");
    int index = 0;
    while (!world.a(index++)) { }
    long after = world.x.g();
    if (after < before) throw new IOException("SizeOnDisk delta became negative");
    return after - before;
  }

  static int countEntities(lm chunk) {
    int count = 0;
    for (List list : chunk.m) if (list != null) count += list.size();
    return count;
  }

  /** A stone block not touched by the corpus in this chunk, for the continuation save. */
  static int[] findStone(lm chunk, Case item) {
    Set<String> excluded = new HashSet<>();
    for (Edit edit : item.edits)
      if (edit.cx == chunk.j && edit.cz == chunk.k) excluded.add(edit.x + "," + edit.y + "," + edit.z);
    for (int y = 0; y < 128; y++)
      for (int z = 0; z < 16; z++)
        for (int x = 0; x < 16; x++)
          if (chunk.a(x, y, z) == 1 && !excluded.contains(x + "," + y + "," + z))
            return new int[]{x, y, z};
    return null;
  }
}
