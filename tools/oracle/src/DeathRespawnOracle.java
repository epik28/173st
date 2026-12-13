import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashSet;
import java.util.List;
import java.util.Random;
import java.util.Set;

/**
 * SURVIVAL-001-C02 native death/respawn oracle. Every damage, armor, health,
 * death, drop, timer, respawn and game-over transition is produced by the
 * original Beta 1.7.3 classes loaded from the pinned client JAR. No formula is
 * ported here. Java 8 source/API level only.
 */
public final class DeathRespawnOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_CASES = 4096;
  static final int MAX_TICKS = 200;
  static final int SEED = 0xC02;

  /** Required native classes and their pinned SHA-256 from the client JAR. */
  static final String[][] CLASSES = {
    {"ls", "b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078"},
    {"gs", "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202"},
    {"dc", "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493"},
    {"ch", "3a9f2d7c851ab129cc536494acc34cbee12952d472096ca2d89c49af7b6eebc7"},
    {"ke", "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9"},
    {"net.minecraft.client.Minecraft", "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
    {"sn", "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be"},
    {"ix", "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009"},
    {"iz", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
    {"gm", "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"jl", "6d2e9bd2062c7a8641e83ddd2ef1fe72a8a0efc5170c9856eaa4392436f65569"},
    {"hl", "403c67f6e31523ad11931b707effdaedf34a49154b9e1138b7d55ef5b3b1f665"},
    {"dw", "6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47"},
    {"br", "7630e1b689991315959aa54dfe3c91c3c5d01656d155fef35f3deb5e4d3a9296"},
    {"ud", "c8f7c75b4ed4938efaa958e809c0a615cf8902ded88a87e1d3b98e3221d337a8"},
    {"qq", "10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1"},
    {"du", "4f7a86fbc21cd08f52336e311ebc71652c383ebae0730798bccaf1322286ffd3"},
    {"xa", "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa"},
    {"cl", "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343"},
    {"eq", "81a4cf4a682b2c830e78160d944aa71342e2f6b6d415863c9f18600b08cd191f"},
    {"ob", "c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147"}
  };

  static final String INPUT_HEADER =
      "case\tscenario\thealth\tmax_health\thurt_resistant\tlast_damage\thurt_time\tattack_time"
      + "\tdeath_time\tamount\tarmor\tmain\tcursor\tticks\tkeep_bed\tdimension\tbed\tbed_block";
  static final String OUTPUT_HEADER = "case\tseq\tkind\tpayload";
  static final String OUTPUT_PREFIX = "#DEATH_RESPAWN_NATIVE 1 " + JAR_SHA;

  static final String DESCRIPTORS =
      "ls.a(sn,int):boolean;ls.b(int):void;ls.b(sn):void;ls.U():void;gs.a(sn,int):boolean;"
      + "gs.b(int):void;gs.b(sn):void;gs.K():void;gs.p_():void;gs.a(fd,br):br;sn.K():void;"
      + "ix.g():void;ix.e(int):void;ix.f():int;dw.a(gs):void;hl.<init>(fd,double,double,double,iz):void;"
      + "ch.<init>():void;ch.a(ke):void;ke.<init>(int,int,int,java.lang.String):void;"
      + "net.minecraft.client.Minecraft.a(boolean,int):void;net.minecraft.client.Minecraft.a(da):void;"
      + "dc.p_():void;ud.<init>():void";

  static final int DAMAGE = 0, TIMERS = 1, DROP = 2, EQUIPMENT = 3, RESPAWN = 4, SCREEN = 5,
      SCREEN_ARG = 6, BUTTON = 7;
  static final String[] SCENARIOS = {"damage", "timers", "drop", "equipment", "respawn", "screen",
      "screen_arg", "button"};

  // invocation counters (audited)
  static int damageCalls, armorCalls, deathCalls, tickCalls, equipmentCalls, respawnCalls;
  static int screenCalls, statCalls, progressCalls;
  static int worldParticles, worldSounds, worldParticleCalls, worldSpawns, worldAdds, worldRemoves;
  static int worldCallsD, worldCallsV, worldCallsP, worldCallsJ, worldPlayerAdds;
  static int blockQueries, metaQueries, solidQueries, airQueries, spawnPointCalls, providerCalls;
  static int chunkLoads, collisionQueries, entityQueries, classQueries, materialQueries;
  static int syntheticFdAllocations, syntheticFdCtorCalls, nativeWorldConstructors;
  static int syntheticPlayers, syntheticMinecrafts, syntheticControllers, containers;
  static int saveApiCalls;

  static int bedBlockId;
  static final List<String> EVENTS = new ArrayList<String>();
  static Object unsafe;
  static Method allocateInstance, objectFieldOffset, putObject;

  // ------------------------------------------------------------------ helpers

  static String sha(byte[] value) throws Exception {
    return hex(MessageDigest.getInstance("SHA-256").digest(value));
  }

  static String sha(Path path) throws Exception {
    return sha(Files.readAllBytes(path));
  }

  static String hex(byte[] value) {
    char[] digits = "0123456789abcdef".toCharArray();
    char[] out = new char[value.length * 2];
    for (int i = 0; i < value.length; i++) {
      int b = value[i] & 255;
      out[i * 2] = digits[b >>> 4];
      out[i * 2 + 1] = digits[b & 15];
    }
    return new String(out);
  }

  static String fhex(float value) {
    String text = Integer.toHexString(Float.floatToRawIntBits(value));
    while (text.length() < 8) text = "0" + text;
    return text;
  }

  static String dhex(double value) {
    String text = Long.toHexString(Double.doubleToRawLongBits(value));
    while (text.length() < 16) text = "0" + text;
    return text;
  }

  static String flag(boolean value) {
    return value ? "1" : "0";
  }

  static String simple(Object value) {
    if (value == null) return "null";
    return value.getClass().getSimpleName();
  }

  static String roleOf(Object entity) {
    if (entity instanceof SpyPlayer) return ((SpyPlayer) entity).role;
    return simple(entity);
  }

  static void event(String kind, String payload) {
    EVENTS.add(kind + "\t" + payload);
  }

  static Path realPath(String value) throws Exception {
    return Paths.get(value).toRealPath();
  }

  static byte[] readAll(InputStream stream) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[8192];
    int count;
    while ((count = stream.read(buffer)) != -1) out.write(buffer, 0, count);
    return out.toByteArray();
  }

  static Field field(Class<?> type, String name) throws Exception {
    for (Class<?> current = type; current != null; current = current.getSuperclass()) {
      try {
        Field found = current.getDeclaredField(name);
        found.setAccessible(true);
        return found;
      } catch (NoSuchFieldException ignored) {
        // keep walking up
      }
    }
    throw new NoSuchFieldException(name);
  }

  static Object get(Object target, String name) throws Exception {
    return field(target.getClass(), name).get(target);
  }

  static Object getIn(Class<?> owner, Object target, String name) throws Exception {
    Field found = owner.getDeclaredField(name);
    found.setAccessible(true);
    return found.get(target);
  }

  static int getIntIn(Class<?> owner, Object target, String name) throws Exception {
    Field found = owner.getDeclaredField(name);
    found.setAccessible(true);
    return found.getInt(target);
  }

  static void setIn(Class<?> owner, Object target, String name, Object value) throws Exception {
    Field found = owner.getDeclaredField(name);
    found.setAccessible(true);
    found.set(target, value);
  }

  static void setIntIn(Class<?> owner, Object target, String name, int value) throws Exception {
    Field found = owner.getDeclaredField(name);
    found.setAccessible(true);
    found.setInt(target, value);
  }

  static void setFinal(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field found = owner.getDeclaredField(name);
    found.setAccessible(true);
    long offset = ((Long) objectFieldOffset.invoke(unsafe, found)).longValue();
    putObject.invoke(unsafe, target, Long.valueOf(offset), value);
  }

  static Object allocate(Class<?> type) throws Exception {
    return allocateInstance.invoke(unsafe, type);
  }

  static void guard(Path jar) throws Exception {
    if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    ClassLoader loader = DeathRespawnOracle.class.getClassLoader();
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0], false, loader);
      Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI())
          .toRealPath();
      if (!source.equals(jar)) throw new IOException("class not loaded from pinned client JAR: " + item[0]);
      InputStream stream = type.getResourceAsStream("/" + item[0].replace('.', '/') + ".class");
      if (stream == null) throw new IOException("missing native class bytes: " + item[0]);
      byte[] bytes;
      try {
        bytes = readAll(stream);
      } finally {
        stream.close();
      }
      if (!sha(bytes).equals(item[1])) throw new IOException("native class SHA differs: " + item[0]);
    }
  }

  // ------------------------------------------------------------------ parsing

  static int signed(String value, int min, int max) throws IOException {
    if (!value.matches("0|-?[1-9][0-9]*")) throw new IOException("noncanonical signed decimal: " + value);
    try {
      int result = Integer.parseInt(value);
      if (result < min || result > max) throw new IOException("integer outside allowed range: " + value);
      return result;
    } catch (NumberFormatException failure) {
      throw new IOException("integer outside allowed range: " + value, failure);
    }
  }

  static String[] lines(byte[] data) throws IOException {
    if (data.length == 0 || data.length > MAX_INPUT || data[data.length - 1] != '\n')
      throw new IOException("input must be nonempty, <=8MiB and LF terminated");
    for (byte value : data) {
      if ((value & 0x80) != 0 || value == '\r') throw new IOException("input must be ASCII with LF endings");
    }
    return new String(data, StandardCharsets.US_ASCII).substring(0, data.length - 1).split("\\n", -1);
  }

  static int[] stack(String value, Object items) throws IOException {
    if (value.equals("-")) return null;
    String[] parts = value.split(",", -1);
    if (parts.length != 3) throw new IOException("stack must be '-' or id,count,damage: " + value);
    int id = signed(parts[0], 0, Array.getLength(items) - 1);
    if (Array.get(items, id) == null) throw new IOException("unknown native item ID: " + id);
    return new int[] {id, signed(parts[1], 1, 64), signed(parts[2], 0, Integer.MAX_VALUE)};
  }

  static int[][] armor(String value, Object items) throws IOException {
    int[][] slots = new int[4][];
    if (value.equals("-")) return slots;
    String[] parts = value.split(";", -1);
    if (parts.length != 4) throw new IOException("armor must be '-' or four ';' separated slots");
    for (int i = 0; i < 4; i++) slots[i] = stack(parts[i], items);
    return slots;
  }

  static List<int[]> main(String value, Object items) throws IOException {
    List<int[]> rows = new ArrayList<int[]>();
    if (value.equals("-")) return rows;
    Set<Integer> seen = new HashSet<Integer>();
    for (String part : value.split(";", -1)) {
      String[] fields = part.split(":", -1);
      if (fields.length != 4) throw new IOException("main entry must be slot:id:count:damage: " + part);
      int slot = signed(fields[0], 0, 35);
      if (!seen.add(Integer.valueOf(slot))) throw new IOException("duplicate main slot: " + slot);
      int[] item = stack(fields[1] + "," + fields[2] + "," + fields[3], items);
      rows.add(new int[] {slot, item[0], item[1], item[2]});
    }
    return rows;
  }

  static final class Case {
    String id;
    int scenario;
    int health, maxHealth, hurtResistant, lastDamage, hurtTime, attackTime, deathTime, amount;
    int ticks, keepBed, dimension, bedBlock;
    int[][] armor;
    List<int[]> main;
    int[] cursor;
    int[] bed;
  }

  static List<Case> parseInput(byte[] data) throws IOException {
    Object items = gm.c;
    String[] rows = lines(data);
    if (rows.length < 2 || !rows[0].equals(INPUT_HEADER)) throw new IOException("input header mismatch");
    if (rows.length - 1 > MAX_CASES) throw new IOException("case limit exceeded");
    List<Case> cases = new ArrayList<Case>();
    Set<String> ids = new HashSet<String>();
    for (int i = 1; i < rows.length; i++) {
      String[] parts = rows[i].split("\t", -1);
      if (parts.length != 18) throw new IOException("line " + (i + 1) + ": wrong column count");
      if (!parts[0].matches("[A-Za-z0-9_.:-]{1,96}") || !ids.add(parts[0]))
        throw new IOException("line " + (i + 1) + ": invalid/duplicate case ID");
      Case item = new Case();
      item.id = parts[0];
      item.scenario = -1;
      for (int s = 0; s < SCENARIOS.length; s++) if (SCENARIOS[s].equals(parts[1])) item.scenario = s;
      if (item.scenario < 0) throw new IOException("line " + (i + 1) + ": unknown scenario");
      item.health = signed(parts[2], -100, 100);
      item.maxHealth = signed(parts[3], 1, 100);
      item.hurtResistant = signed(parts[4], 0, 1000);
      item.lastDamage = signed(parts[5], -100, 100);
      item.hurtTime = signed(parts[6], 0, 1000);
      item.attackTime = signed(parts[7], 0, 1000);
      item.deathTime = signed(parts[8], 0, 10000);
      item.amount = signed(parts[9], -100, 100);
      item.armor = armor(parts[10], items);
      item.main = main(parts[11], items);
      item.cursor = stack(parts[12], items);
      item.ticks = signed(parts[13], 0, MAX_TICKS);
      item.keepBed = signed(parts[14], 0, 1);
      item.dimension = signed(parts[15], -1, 1);
      item.bed = null;
      if (!parts[16].equals("-")) {
        String[] coordinates = parts[16].split(",", -1);
        if (coordinates.length != 3) throw new IOException("bed must be '-' or x,y,z");
        item.bed = new int[] {signed(coordinates[0], -30000000, 30000000),
            signed(coordinates[1], 0, 255), signed(coordinates[2], -30000000, 30000000)};
      }
      item.bedBlock = signed(parts[17], 0, 1);
      if (item.health > item.maxHealth) throw new IOException("health exceeds max_health");
      if (item.scenario != RESPAWN && item.scenario != BUTTON) {
        if (item.keepBed != 0 || item.dimension != 0 || item.bed != null || item.bedBlock != 0)
          throw new IOException("bed respawn fields are only valid for respawn/button");
      }
      if (item.scenario == BUTTON && (item.keepBed != 0 || item.dimension != 0))
        throw new IOException("button respawn is fixed at keep_bed=0, dimension=0");
      if (item.scenario != DAMAGE) {
        if (item.amount != 0) throw new IOException("amount is only valid for damage");
      }
      if (item.scenario != DAMAGE && item.scenario != TIMERS) {
        if (item.ticks != 0) throw new IOException("ticks are only valid for damage/timers");
      }
      if (item.scenario == RESPAWN || item.scenario == SCREEN || item.scenario == SCREEN_ARG
          || item.scenario == BUTTON) {
        if (item.ticks != 0) throw new IOException("respawn/screen cases cannot tick");
      }
      cases.add(item);
    }
    if (cases.isEmpty()) throw new IOException("input contains no cases");
    return cases;
  }

  // ------------------------------------------------------------------ synthetic classes

  /** Synthetic world: every side effect is recorded, no save or chunk access happens. */
  static final class SpyWorld extends fd {
    int spawnX, spawnY, spawnZ;
    int bedX, bedY, bedZ, bedMeta;
    boolean bedConfigured, bedValid;
    cl provider;

    SpyWorld() { super((wt) null, "spy", 0L); }

    @Override public void a(sn entity, byte type) {
      worldParticles++;
      event("world_particles", "type=" + type);
    }

    @Override public void a(sn entity, String name, float volume, float pitch) {
      worldSounds++;
      event("world_sound", "name=" + name + ";volume=" + fhex(volume) + ";pitch=" + fhex(pitch));
    }

    @Override public void a(String name, double x, double y, double z, double dx, double dy, double dz) {
      worldParticleCalls++;
      event("world_particle", "name=" + name + ";x=" + dhex(x) + ";y=" + dhex(y) + ";z=" + dhex(z)
          + ";dx=" + dhex(dx) + ";dy=" + dhex(dy) + ";dz=" + dhex(dz));
    }

    @Override public boolean b(sn entity) {
      worldSpawns++;
      String item = "-";
      if (entity instanceof hl) item = stackText(((hl) entity).a);
      event("world_spawn", "class=" + simple(entity) + ";item=" + item);
      return true;
    }

    @Override public boolean a(sn entity) {
      worldAdds++;
      event("world_add", "class=" + simple(entity) + ";role=" + roleOf(entity));
      return true;
    }

    @Override public void e(sn entity) {
      worldRemoves++;
      event("world_remove", "class=" + simple(entity) + ";role=" + roleOf(entity));
    }

    @Override public void a(gs player) {
      worldPlayerAdds++;
      event("world_add_player", "role=" + roleOf(player));
    }

    @Override public void d() { worldCallsD++; event("world_call", "name=d"); }
    @Override public void v() { worldCallsV++; event("world_call", "name=v"); }
    @Override public void p() { worldCallsP++; event("world_call", "name=p"); }

    @Override public boolean j() { worldCallsJ++; return false; }

    @Override public int a(int x, int y, int z) {
      blockQueries++;
      if (bedConfigured && x == bedX && y == bedY && z == bedZ) return bedValid ? bedBlockId : 0;
      return 0;
    }

    @Override public int e(int x, int y, int z) {
      metaQueries++;
      if (bedConfigured && x == bedX && y == bedY && z == bedZ) return bedMeta;
      return 0;
    }

    @Override public boolean h(int x, int y, int z) {
      solidQueries++;
      return bedConfigured && bedValid && y < bedY;
    }

    @Override public boolean d(int x, int y, int z) {
      airQueries++;
      return a(x, y, z) == 0;
    }

    @Override public br u() {
      spawnPointCalls++;
      event("world_spawn_point", "x=" + spawnX + ";y=" + spawnY + ";z=" + spawnZ);
      return new br(spawnX, spawnY, spawnZ);
    }

    @Override public cl w() {
      providerCalls++;
      event("world_provider", "class=" + simple(provider));
      return provider;
    }

    @Override public List<?> a(sn entity, eq box) {
      collisionQueries++;
      return new ArrayList<Object>();
    }

    @Override public List<?> b(sn entity, eq box) {
      entityQueries++;
      return new ArrayList<Object>();
    }

    @Override public List<?> a(Class type, eq box) {
      classQueries++;
      return new ArrayList<Object>();
    }

    @Override public boolean a(eq box, ln material, sn entity) { materialQueries++; return false; }
    @Override public boolean a(eq box, ln material) { materialQueries++; return false; }
  }

  static final class SpyWorldProvider extends xa {
    SpyWorldProvider() { super(); }
    @Override public boolean f() { return true; }
  }

  static final class SpyChunkProvider implements cl {
    @Override public boolean a(int x, int z) { return true; }
    @Override public lm b(int x, int z) { return null; }
    @Override public lm c(int x, int z) {
      chunkLoads++;
      event("chunk_load", "x=" + x + ";z=" + z);
      return null;
    }
    @Override public void a(cl other, int x, int z) { }
    @Override public boolean a(boolean flag, yb listener) { return false; }
    @Override public boolean a() { return true; }
    @Override public boolean b() { return false; }
    @Override public String c() { return "SpyChunkProvider"; }
  }

  static final class SpyContainer extends dw {
    String name;
    SpyContainer() { super(); }
    @Override public void a(gs player) {
      containers++;
      String cursor = stackText(player.c.i());
      event("container_drop", "name=" + name + ";cursor=" + cursor);
      super.a(player);
    }
    @Override public boolean b(gs player) { return false; }
  }

  /**
   * Synthetic player. Real native methods run; overrides only observe their
   * entry/exit and isolate world/stat/network side effects.
   */
  static final class SpyPlayer extends dc {
    String role;

    SpyPlayer() { super(null, null, null, 0); }

    @Override public boolean a(sn source, int amount) {
      damageCalls++;
      event("damage_begin", "amount=" + amount + ";Y=" + Y + ";by=" + by + ";au=" + au
          + ";ad=" + ad + ";ah=" + flag(ah));
      boolean result = super.a(source, amount);
      event("damage_end", "result=" + flag(result) + ";Y=" + Y + ";by=" + by + ";au=" + au
          + ";ad=" + ad + ";ah=" + flag(ah) + ";be=" + flag(be) + ";Z=" + Z);
      return result;
    }

    @Override protected void b(int amount) {
      armorCalls++;
      try {
        event("armor_begin", "amount=" + amount + ";Y=" + Y + ";bO=" + getIntIn(gs.class, this, "bO")
            + ";points=" + c.f() + ";armor=" + armorDump(c));
        super.b(amount);
        event("armor_end", "Y=" + Y + ";bO=" + getIntIn(gs.class, this, "bO") + ";armor=" + armorDump(c));
      } catch (RuntimeException failure) {
        throw failure;
      } catch (Exception failure) {
        throw new RuntimeException(failure);
      }
    }

    @Override public void b(sn source) {
      deathCalls++;
      event("death_begin", "Y=" + Y + ";ad=" + ad + ";ah=" + flag(ah) + ";be=" + flag(be)
          + ";source=" + roleOf(source));
      super.b(source);
      event("death_end", "Y=" + Y + ";ad=" + ad + ";ah=" + flag(ah) + ";be=" + flag(be)
          + ";inv=" + mainDump(c) + ";armor=" + armorDump(c) + ";cursor=" + stackText(c.i()));
    }

    @Override public void K() {
      equipmentCalls++;
      event("equipment_begin", "cursor=" + stackText(c.i()) + ";be=" + flag(be));
      super.K();
      event("equipment_end", "cursor=" + stackText(c.i()) + ";be=" + flag(be));
    }

    @Override public void U() {
      tickCalls++;
      super.U();
    }

    @Override public void p_() {
      event("respawn_button_begin", "screen=" + simple(b == null ? null : b.r));
      super.p_();
      event("respawn_button_end", "screen=" + simple(b == null ? null : b.r));
    }

    @Override public void a(vr stat, int amount) {
      statCalls++;
      event("stat", "index=" + stat.e + ";amount=" + amount + ";role=" + role);
    }

    @Override public void c(sn target, int amount) {
      event("attacker_hurt", "amount=" + amount + ";target=" + roleOf(target));
      super.c(target, amount);
    }

    @Override public void a(ls target) {
      event("attacker_see", "target=" + roleOf(target));
      super.a(target);
    }

    @Override public br Q() {
      br bed = super.Q();
      event("bed_query", "bed=" + brText(bed));
      return bed;
    }

    @Override public void a(br bed) {
      event("bed_set", "bed=" + brText(bed));
      super.a(bed);
    }

    @Override public void c(double x, double y, double z, float yaw, float pitch) {
      event("pos_set", "x=" + dhex(x) + ";y=" + dhex(y) + ";z=" + dhex(z)
          + ";yaw=" + fhex(yaw) + ";pitch=" + fhex(pitch));
      super.c(x, y, z, yaw, pitch);
    }

    @Override public void t_() {
      int health = Y, death = ad;
      super.t_();
      event("player_tick", "Y_before=" + health + ";ad_before=" + death + ";Y_after=" + Y
          + ";ad_after=" + ad);
    }

    @Override public void v() {
      event("player_v", "-");
      super.v();
    }

    @Override public void b(String message) {
      event("player_message", "text=" + message);
    }
  }

  static final class SpyController extends ob {
    SpyPlayer next;
    SpyController() { super(null); }
    @Override public gs b(fd world) {
      event("controller_create", "world=" + simple(world));
      return next;
    }
    @Override public void a(gs player) {
      event("controller_player", "method=a;role=" + roleOf(player));
    }
    @Override public void b(gs player) {
      event("controller_player", "method=b;role=" + roleOf(player));
    }
  }

  static final class SpyLoadingScreen extends mk {
    SpyLoadingScreen() { super(null); }
    @Override public void a(String text) { event("loading_title", "text=" + text); }
    @Override public void d(String text) { event("loading_text", "text=" + text); }
    @Override public void a(int progress) { progressCalls++; }
  }

  static final class SpyStats extends xi {
    SpyStats() { super(null, null); }
    @Override public void c() { event("stats", "call=c"); }
    @Override public void b() { event("stats", "call=b"); }
  }

  static final class SpyScreen extends da {
    SpyScreen() { super(); }
    @Override public void a(net.minecraft.client.Minecraft minecraft, int width, int height) {
      event("screen_init", "width=" + width + ";height=" + height);
    }
  }

  static final class SpyMinecraft extends net.minecraft.client.Minecraft {
    SpyMinecraft() { super(null, null, null, 0, 0, false); }

    @Override public void a(mh screen) { }

    @Override public void a(boolean keepBed, int dimension) {
      respawnCalls++;
      event("respawn_request", "keep_bed=" + flag(keepBed) + ";dimension=" + dimension);
      super.a(keepBed, dimension);
      event("respawn_done", "h_role=" + roleOf(h) + ";Y=" + (h == null ? "-" : Integer.toString(h.Y))
          + ";screen=" + simple(r));
    }

    @Override public void g() {
      event("minecraft_focus", "-");
    }

    @Override public void a(da screen) {
      screenCalls++;
      event("screen_before", "arg=" + simple(screen) + ";current=" + simple(r));
      super.a(screen);
      String extra = ";buttons=" + (r instanceof ch ? buttons(r) : "-");
      event("screen_after", "current=" + simple(r) + extra);
    }
  }

  // ------------------------------------------------------------------ text helpers

  static String stackText(iz stack) {
    if (stack == null) return "-";
    return stack.c + "," + stack.a + "," + stack.h();
  }

  static String armorDump(ix inventory) {
    if (inventory == null) return "-;-;-;-";
    StringBuilder text = new StringBuilder();
    for (int slot = 0; slot < 4; slot++) {
      if (slot > 0) text.append('|');
      iz stack = inventory.b[slot];
      text.append(stack == null ? "-" : stack.c + ":" + stack.a + ":" + stack.h());
    }
    return text.toString();
  }

  static String mainDump(ix inventory) {
    if (inventory == null) return "-";
    StringBuilder text = new StringBuilder();
    for (int slot = 0; slot < inventory.a.length; slot++) {
      iz stack = inventory.a[slot];
      if (stack == null) continue;
      if (text.length() > 0) text.append('|');
      text.append(slot).append(':').append(stack.c).append(':').append(stack.a).append(':')
          .append(stack.h());
    }
    return text.length() == 0 ? "-" : text.toString();
  }

  static String brText(br value) {
    return value == null ? "-" : value.a + "," + value.b + "," + value.c;
  }

  static String buttons(Object screen) {
    List<?> list;
    try {
      list = (List<?>) get(screen, "e");
    } catch (Exception failure) {
      throw new RuntimeException(failure);
    }
    StringBuilder text = new StringBuilder();
    for (Object entry : list) {
      ke button = (ke) entry;
      if (text.length() > 0) text.append('|');
      text.append(button.f).append(':').append(button.e).append(':').append(button.g);
    }
    return text.length() == 0 ? "-" : text.toString();
  }

  // ------------------------------------------------------------------ construction

  static SpyWorld world(Case spec) throws Exception {
    SpyWorld world = (SpyWorld) allocate(SpyWorld.class);
    syntheticFdAllocations++;
    world.B = false;
    world.q = 3;
    world.spawnX = 0;
    world.spawnY = 64;
    world.spawnZ = 0;
    world.provider = new SpyChunkProvider();
    setFinal(world, fd.class, "t", allocate(SpyWorldProvider.class));
    if (spec.bed != null) {
      world.bedConfigured = true;
      world.bedX = spec.bed[0];
      world.bedY = spec.bed[1];
      world.bedZ = spec.bed[2];
      world.bedMeta = 0;
      world.bedValid = spec.bedBlock != 0;
    }
    return world;
  }

  static SpyPlayer player(Case spec, SpyWorld world, String role, boolean inventory) throws Exception {
    SpyPlayer player = (SpyPlayer) allocate(SpyPlayer.class);
    syntheticPlayers++;
    player.role = role;
    player.aI = world;
    player.aM = 0.5;
    player.aN = 64.0;
    player.aO = 0.5;
    player.aS = 0.0f;
    player.aT = 0.0f;
    player.aP = 0.0;
    player.aQ = 0.0;
    player.aR = 0.0;
    player.bg = 0.6f;
    player.bh = 1.8f;
    player.bf = 1.62f;
    setFinal(player, sn.class, "aW", eq.b(0.2, 64.0, 0.2, 0.8, 65.8, 0.8));
    setIn(sn.class, player, "bs", new Random(SEED));
    ud dataWatcher = new ud();
    dataWatcher.a(0, Byte.valueOf((byte) 0));
    dataWatcher.a(2, Byte.valueOf((byte) 0));
    setIn(sn.class, player, "bD", dataWatcher);
    setIntIn(sn.class, player, "aD", 0);
    player.bd = true;
    player.Y = spec.health;
    player.Z = spec.health;
    player.E = spec.maxHealth;
    player.by = spec.hurtResistant;
    player.au = spec.lastDamage;
    player.aa = spec.hurtTime;
    player.ab = spec.hurtTime;
    player.ae = spec.attackTime;
    player.ad = spec.deathTime;
    player.ah = false;
    player.be = false;
    player.T = 0;
    player.av = 0;
    player.bu = 1;
    player.bv = 0;
    player.bw = 300;
    player.bz = 300;
    player.bC = false;
    player.c = new ix(player);
    player.d = container("d");
    player.e = container("e");
    player.u = false;
    player.m = 0;
    player.l = "Player";
    player.z = 20;
    setIntIn(gs.class, player, "bO", 0);
    setIntIn(ls.class, player, "a", 0);
    setIn(gs.class, player, "b",
        inventory && spec.bed != null ? new br(spec.bed[0], spec.bed[1], spec.bed[2]) : null);
    if (inventory) {
      for (int slot = 0; slot < 4; slot++) {
        int[] item = spec.armor[slot];
        player.c.b[slot] = item == null ? null : new iz(item[0], item[1], item[2]);
      }
      for (int[] item : spec.main) player.c.a[item[0]] = new iz(item[1], item[2], item[3]);
      if (spec.cursor != null) player.c.b(new iz(spec.cursor[0], spec.cursor[1], spec.cursor[2]));
    }
    return player;
  }

  static SpyContainer container(String name) throws Exception {
    SpyContainer container = (SpyContainer) allocate(SpyContainer.class);
    container.name = name;
    return container;
  }

  static net.minecraft.client.Minecraft minecraft() throws Exception {
    SpyMinecraft minecraft = (SpyMinecraft) allocate(SpyMinecraft.class);
    syntheticMinecrafts++;
    return minecraft;
  }

  static SpyController controller() throws Exception {
    SpyController controller = (SpyController) allocate(SpyController.class);
    syntheticControllers++;
    return controller;
  }

  static kv settings() throws Exception {
    kv settings = (kv) allocate(kv.class);
    setIntIn(kv.class, settings, "I", 1);
    return settings;
  }

  static final class Context {
    Case spec;
    SpyWorld world;
    SpyPlayer player, attacker, newPlayer;
    SpyMinecraft minecraft;
    SpyController controller;
    SpyLoadingScreen loading;
    SpyStats stats;
    SpyScreen screen;
    ch gameOver;
    int result = -1;
  }

  // ------------------------------------------------------------------ execution

  static Context execute(Case spec) throws Exception {
    Context ctx = new Context();
    ctx.spec = spec;
    ctx.world = world(spec);
    ctx.minecraft = (SpyMinecraft) minecraft();
    ctx.controller = controller();
    ctx.loading = (SpyLoadingScreen) allocate(SpyLoadingScreen.class);
    ctx.stats = (SpyStats) allocate(SpyStats.class);
    ctx.player = player(spec, ctx.world, "old", true);
    ctx.attacker = player(spec, ctx.world, "attacker", false);
    ctx.attacker.aM = 5.0;
    ctx.attacker.aN = 64.0;
    ctx.attacker.aO = 0.0;
    setFinal(ctx.attacker, sn.class, "aW", eq.b(4.7, 64.0, -0.3, 5.3, 65.8, 0.3));
    ctx.attacker.Y = 20;
    ctx.attacker.E = 20;
    ctx.newPlayer = player(spec, ctx.world, "new", false);
    ctx.controller.next = ctx.newPlayer;

    ctx.minecraft.f = ctx.world;
    ctx.minecraft.h = ctx.player;
    ctx.minecraft.i = ctx.player;
    ctx.minecraft.c = ctx.controller;
    ctx.minecraft.s = ctx.loading;
    ctx.minecraft.I = ctx.stats;
    ctx.minecraft.z = settings();
    ctx.minecraft.d = 854;
    ctx.minecraft.e = 480;
    ctx.minecraft.N = false;
    ctx.minecraft.r = null;
    ctx.minecraft.q = null;
    ctx.minecraft.k = null;
    ctx.player.b = ctx.minecraft;

    switch (spec.scenario) {
      case DAMAGE:
        ctx.result = ctx.player.a(ctx.attacker, spec.amount) ? 1 : 0;
        tick(ctx, spec.ticks);
        break;
      case TIMERS:
        tick(ctx, spec.ticks);
        break;
      case DROP:
        ctx.player.b((sn) ctx.attacker);
        break;
      case EQUIPMENT:
        ctx.player.K();
        break;
      case RESPAWN:
        ctx.minecraft.a(spec.keepBed != 0, spec.dimension);
        break;
      case SCREEN:
        ctx.minecraft.a((da) null);
        break;
      case SCREEN_ARG:
        ctx.screen = (SpyScreen) allocate(SpyScreen.class);
        ctx.minecraft.a((da) ctx.screen);
        break;
      case BUTTON:
        ctx.gameOver = (ch) allocate(ch.class);
        setIn(da.class, ctx.gameOver, "b", ctx.minecraft);
        ctx.minecraft.r = ctx.gameOver;
        Method click = ch.class.getDeclaredMethod("a", ke.class);
        click.setAccessible(true);
        click.invoke(ctx.gameOver, new ke(1, 0, 0, "Respawn"));
        break;
      default:
        throw new IOException("unhandled scenario");
    }
    return ctx;
  }

  static void tick(Context ctx, int ticks) {
    for (int number = 1; number <= ticks; number++) {
      ctx.player.U();
      event("timer", "tick=" + number + ";Y=" + ctx.player.Y + ";ad=" + ctx.player.ad
          + ";ae=" + ctx.player.ae + ";aa=" + ctx.player.aa + ";by=" + ctx.player.by
          + ";ah=" + flag(ctx.player.ah) + ";be=" + flag(ctx.player.be));
    }
  }

  static String state(Context ctx) throws Exception {
    SpyPlayer player = (ctx.spec.scenario == RESPAWN || ctx.spec.scenario == BUTTON)
        ? (SpyPlayer) ctx.minecraft.h : ctx.player;
    StringBuilder text = new StringBuilder();
    text.append("result=").append(ctx.result == -1 ? "-" : Integer.toString(ctx.result));
    text.append(";Y=").append(player.Y);
    text.append(";Z=").append(player.Z);
    text.append(";E=").append(player.E);
    text.append(";by=").append(player.by);
    text.append(";aa=").append(player.aa);
    text.append(";ab=").append(player.ab);
    text.append(";ad=").append(player.ad);
    text.append(";ae=").append(player.ae);
    text.append(";au=").append(player.au);
    text.append(";ah=").append(flag(player.ah));
    text.append(";be=").append(flag(player.be));
    text.append(";bO=").append(getIntIn(gs.class, player, "bO"));
    text.append(";m=").append(player.m);
    text.append(";x=").append(dhex(player.aM));
    text.append(";y=").append(dhex(player.aN));
    text.append(";z=").append(dhex(player.aO));
    text.append(";bed=").append(brText((br) getIn(gs.class, player, "b")));
    text.append(";screen=").append(simple(ctx.minecraft.r));
    text.append(";h_role=").append(roleOf(ctx.minecraft.h));
    text.append(";inv=").append(mainDump(player.c));
    text.append(";armor=").append(armorDump(player.c));
    text.append(";cursor=").append(stackText(player.c.i()));
    return text.toString();
  }

  static String run(List<Case> cases) throws Exception {
    StringBuilder out = new StringBuilder();
    out.append(OUTPUT_PREFIX).append('\n');
    out.append(OUTPUT_HEADER).append('\n');
    for (Case spec : cases) {
      EVENTS.clear();
      Context ctx = execute(spec);
      for (int index = 0; index < EVENTS.size(); index++) {
        String entry = EVENTS.get(index);
        int split = entry.indexOf('\t');
        out.append(spec.id).append('\t').append(index).append('\t')
            .append(entry, 0, split).append('\t').append(entry.substring(split + 1)).append('\n');
      }
      out.append(spec.id).append('\t').append(EVENTS.size()).append("\tstate\t")
          .append(state(ctx)).append('\n');
    }
    return out.toString();
  }

  // ------------------------------------------------------------------ main

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 1) throw new IllegalArgumentException("DeathRespawnOracle CLIENT_JAR");
      Path jar = realPath(args[0]);
      byte[] input = readAll(System.in);
      if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");

      Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
      Field unsafeField = unsafeClass.getDeclaredField("theUnsafe");
      unsafeField.setAccessible(true);
      unsafe = unsafeField.get(null);
      allocateInstance = unsafeClass.getMethod("allocateInstance", Class.class);
      objectFieldOffset = unsafeClass.getMethod("objectFieldOffset", Field.class);
      putObject = unsafeClass.getMethod("putObject", Object.class, long.class, Object.class);

      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      // The original block/item/stat registries must be initialized before any
      // native class is used; their static initializers print on the original JVM.
      Class.forName("uu");
      guard(jar);
      Class.forName("gm");
      Class.forName("jl");
      Class.forName("ln");
      bedBlockId = uu.T.bn;
      List<Case> cases = parseInput(input);
      String output = run(cases);
      System.setOut(originalOut);

      byte[] outputBytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("ls").getProtectionDomain().getCodeSource()
          .getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append("DEATH_RESPAWN_NATIVE_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tcode_source=").append(codeSource);
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/')
          .append(System.getProperty("os.arch"));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tnative_world_constructors=").append(nativeWorldConstructors);
      audit.append("\tsynthetic_fd_allocations=").append(syntheticFdAllocations);
      audit.append("\tsynthetic_fd_ctor_calls=").append(syntheticFdCtorCalls);
      audit.append("\tsynthetic_players=").append(syntheticPlayers);
      audit.append("\tsynthetic_minecrafts=").append(syntheticMinecrafts);
      audit.append("\tsynthetic_controllers=").append(syntheticControllers);
      audit.append("\tsave_access=false\tsave_api_calls=").append(saveApiCalls);
      audit.append("\tdamage_calls=").append(damageCalls);
      audit.append("\tarmor_calls=").append(armorCalls);
      audit.append("\tdeath_calls=").append(deathCalls);
      audit.append("\ttick_calls=").append(tickCalls);
      audit.append("\tequipment_calls=").append(equipmentCalls);
      audit.append("\trespawn_calls=").append(respawnCalls);
      audit.append("\tscreen_calls=").append(screenCalls);
      audit.append("\tstat_calls=").append(statCalls);
      audit.append("\tprogress_calls=").append(progressCalls);
      audit.append("\tworld_particles=").append(worldParticles);
      audit.append("\tworld_sounds=").append(worldSounds);
      audit.append("\tworld_particle_calls=").append(worldParticleCalls);
      audit.append("\tworld_spawns=").append(worldSpawns);
      audit.append("\tworld_adds=").append(worldAdds);
      audit.append("\tworld_removes=").append(worldRemoves);
      audit.append("\tworld_player_adds=").append(worldPlayerAdds);
      audit.append("\tworld_calls_d=").append(worldCallsD);
      audit.append("\tworld_calls_v=").append(worldCallsV);
      audit.append("\tworld_calls_p=").append(worldCallsP);
      audit.append("\tworld_calls_j=").append(worldCallsJ);
      audit.append("\tblock_queries=").append(blockQueries);
      audit.append("\tmeta_queries=").append(metaQueries);
      audit.append("\tsolid_queries=").append(solidQueries);
      audit.append("\tair_queries=").append(airQueries);
      audit.append("\tspawn_point_calls=").append(spawnPointCalls);
      audit.append("\tprovider_calls=").append(providerCalls);
      audit.append("\tchunk_loads=").append(chunkLoads);
      audit.append("\tcollision_queries=").append(collisionQueries);
      audit.append("\tentity_queries=").append(entityQueries);
      audit.append("\tclass_queries=").append(classQueries);
      audit.append("\tmaterial_queries=").append(materialQueries);
      audit.append("\tcontainers=").append(containers);
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(sha(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      audit.append("\toutput_sha256=").append(sha(outputBytes));
      System.err.println(audit.toString());
      System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
