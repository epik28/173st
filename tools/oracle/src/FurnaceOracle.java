import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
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
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;

/**
 * SURVIVAL-001-C01 native furnace oracle. Every recipe, fuel value, canSmelt result
 * and tick transition is produced by the original Beta 1.7.3 classes loaded from the
 * pinned client JAR, through reflection. No furnace formula is ported here. Java 8
 * source/API level only.
 */
public final class FurnaceOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_CASES = 4096;
  static final int MAX_TICKS = 20000;

  /** Required native classes and their pinned SHA-256 from the client JAR. */
  static final String[][] CLASSES = {
    {"sk", "c445dab114efdae829316fe31735122e28bbdffef579a6e28700b29fc10ab61d"},
    {"ow", "b3d2c691cab2c8f78ba810a214e235b80f42c549a32453ada6b3b563c0b189cf"},
    {"ey", "e9d2808172d084d16674eb95b8f86ca15fdf2d169c03801c991242295dc1591b"},
    {"iz", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
    {"gm", "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"tc", "95d1a4324f5a69967a20841d5a3fbdfd33985463aa1c763699e4c894b4d1b277"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"}
  };

  static final String TICKS_HEADER =
      "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks";
  static final String NATIVE_HEADER =
      "case\ttick\tburn_before\tburn_after\tcook_before\tcook_after\tcurrent_before\tcurrent_after"
      + "\tslot0_before\tslot0_after\tslot1_before\tslot1_after\tslot2_before\tslot2_after"
      + "\tcan_before\tcan_after\tevents";
  static final String REGISTRY_HEADER = "kind\tkey\tresult_id\tresult_count\tresult_damage\tticks";

  static final String DESCRIPTORS =
      "sk.<init>():void;sk.n_():void;sk.l():boolean;sk.k():void;sk.a(iz):int;sk.a(int,iz):void;"
      + "sk.f_(int):iz;sk.d():int;sk.b():boolean;ey.a():ey;ey.b():java.util.Map;ey.a(int):iz;"
      + "iz.<init>(int,int,int):void;iz.h():int;iz.e():boolean;iz.j():int;iz.g():boolean;"
      + "iz.c():int;gm.f():int;gm.c:gm[];fd.B:boolean;tc.a(boolean,fd,int,int,int):void";

  static int worldConstructors, syntheticFdCtorCalls, saveApiCalls, skConstructors, syntheticAllocations;
  static int tickCalls, canSmeltDirectCalls, smeltCalls, fuelTicksDirectCalls;
  static int eyACalls, eyAIntCalls, recipeMapEntries, fuelProbes, fuelRows, recipeRows;
  static int getMetaCalls, getTeCalls, setBlockCalls, setMetaCalls, setTeCalls, markDirtyCalls;

  /** Unsafe-allocated fd subclass: no fd constructor and no save handler use. */
  public static final class TrackedWorld extends fd {
    int metadata;
    ow tile;
    List<String> events;

    public TrackedWorld() {
      super((wt) null, "", 0L);
      syntheticFdCtorCalls++;
    }

    @Override public int e(int x, int y, int z) {
      getMetaCalls++;
      return metadata;
    }

    @Override public ow b(int x, int y, int z) {
      getTeCalls++;
      return tile;
    }

    @Override public boolean f(int x, int y, int z, int id) {
      setBlockCalls++;
      events.add("set_block=" + id);
      return true;
    }

    @Override public void d(int x, int y, int z, int meta) {
      setMetaCalls++;
      events.add("set_meta=" + meta);
    }

    @Override public void a(int x, int y, int z, ow entity) {
      setTeCalls++;
      events.add("set_te");
    }

    @Override public void b(int x, int y, int z, ow entity) {
      markDirtyCalls++;
      events.add("mark_dirty");
    }
  }

  /** Real sk subclass that only counts the native smeltItem calls. */
  public static final class TrackedFurnace extends sk {
    public TrackedFurnace() {
      super();
    }

    @Override public void k() {
      smeltCalls++;
      super.k();
    }
  }

  static final class Stack {
    final int id, count, damage;
    Stack(int id, int count, int damage) {
      this.id = id;
      this.count = count;
      this.damage = damage;
    }
  }

  static final class Case {
    final String id;
    final int burn, cook, currentBurn, remote, ticks;
    final Stack[] slots;

    Case(String id, int burn, int cook, int currentBurn, Stack[] slots, int remote, int ticks) {
      this.id = id;
      this.burn = burn;
      this.cook = cook;
      this.currentBurn = currentBurn;
      this.slots = slots;
      this.remote = remote;
      this.ticks = ticks;
    }
  }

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

  static void set(Object target, String name, Object value) throws Exception {
    field(target.getClass(), name).set(target, value);
  }

  static void requireJar(Class<?> type, Path jar) throws Exception {
    Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned client JAR: " + type.getName());
  }

  static void guard(Path jar) throws Exception {
    if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0]);
      requireJar(type, jar);
      InputStream stream = type.getResourceAsStream("/" + item[0] + ".class");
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

  static Object allocate(Class<?> type) throws Exception {
    Field unsafeField = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
    unsafeField.setAccessible(true);
    Object unsafe = unsafeField.get(null);
    Method allocateInstance = unsafe.getClass().getMethod("allocateInstance", Class.class);
    return allocateInstance.invoke(unsafe, type);
  }

  static Object call(Method method, Object target, Object... args) throws Exception {
    try {
      return method.invoke(target, args);
    } catch (InvocationTargetException error) {
      Throwable cause = error.getCause();
      if (cause instanceof Exception) throw (Exception) cause;
      if (cause instanceof Error) throw (Error) cause;
      throw error;
    }
  }

  static Method method(Class<?> type, String name, Class<?>... params) throws Exception {
    Method found = type.getMethod(name, params);
    return found;
  }

  static Method declared(Class<?> type, String name, Class<?>... params) throws Exception {
    Method found = type.getDeclaredMethod(name, params);
    found.setAccessible(true);
    return found;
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

  static Stack stack(String value, Object items) throws IOException {
    if (value.equals("-")) return null;
    String[] parts = value.split(",", -1);
    if (parts.length != 3) throw new IOException("stack must be '-' or id,count,damage: " + value);
    int id = signed(parts[0], 0, Array.getLength(items) - 1);
    if (Array.get(items, id) == null) throw new IOException("unknown native item ID: " + id);
    int count = signed(parts[1], 1, 64);
    int damage = signed(parts[2], 0, Integer.MAX_VALUE);
    return new Stack(id, count, damage);
  }

  static List<Case> parseInput(byte[] data, Object items) throws IOException {
    String[] rows = lines(data);
    if (rows.length < 2 || !rows[0].equals(TICKS_HEADER)) throw new IOException("ticks input header mismatch");
    if (rows.length - 1 > MAX_CASES) throw new IOException("case limit exceeded");
    List<Case> cases = new ArrayList<Case>();
    Set<String> ids = new HashSet<String>();
    for (int i = 1; i < rows.length; i++) {
      String[] parts = rows[i].split("\t", -1);
      if (parts.length != 9) throw new IOException("line " + (i + 1) + ": wrong column count");
      if (!parts[0].matches("[A-Za-z0-9_.:-]{1,96}") || !ids.add(parts[0]))
        throw new IOException("line " + (i + 1) + ": invalid/duplicate case ID");
      int remote = signed(parts[7], 0, 1);
      int ticks = signed(parts[8], 0, MAX_TICKS);
      Stack[] slots = new Stack[3];
      for (int slot = 0; slot < 3; slot++) slots[slot] = stack(parts[4 + slot], items);
      cases.add(new Case(parts[0], signed(parts[1], Integer.MIN_VALUE, Integer.MAX_VALUE),
          signed(parts[2], Integer.MIN_VALUE, Integer.MAX_VALUE),
          signed(parts[3], Integer.MIN_VALUE, Integer.MAX_VALUE), slots, remote, ticks));
    }
    return cases;
  }

  // ------------------------------------------------------------------ capture

  static String stackText(Object stack, Method damage) throws Exception {
    if (stack == null) return "-";
    int id = field(stack.getClass(), "c").getInt(stack);
    int count = field(stack.getClass(), "a").getInt(stack);
    int value = (Integer) call(damage, stack);
    return id + "," + count + "," + value;
  }

  static String events(List<String> values) {
    if (values.isEmpty()) return "-";
    StringBuilder text = new StringBuilder();
    for (String value : values) {
      if (text.length() > 0) text.append(';');
      text.append(value);
    }
    return text.toString();
  }

  static String ticks(Path jar, byte[] input) throws Exception {
    Class<?> izClass = Class.forName("iz");
    Class<?> gmClass = Class.forName("gm");
    Class<?> eyClass = Class.forName("ey");
    Object items = gmClass.getField("c").get(null);
    List<Case> cases = parseInput(input, items);

    Constructor<?> furnaceCtor = TrackedFurnace.class.getConstructor();
    Constructor<?> stackCtor = izClass.getConstructor(int.class, int.class, int.class);
    Method setSlot = method(Class.forName("sk"), "a", int.class, izClass);
    Method getSlot = method(Class.forName("sk"), "f_", int.class);
    Method damage = method(izClass, "h");
    Method tick = method(Class.forName("sk"), "n_");
    Method can = declared(Class.forName("sk"), "l");

    StringBuilder output = new StringBuilder();
    output.append(NATIVE_HEADER).append('\n');
    int rows = 0;
    for (Case item : cases) {
      TrackedFurnace furnace = (TrackedFurnace) furnaceCtor.newInstance();
      skConstructors++;
      TrackedWorld world = (TrackedWorld) allocate(TrackedWorld.class);
      syntheticAllocations++;
      world.events = new ArrayList<String>();
      world.metadata = 2;
      set(world, "B", Boolean.valueOf(item.remote != 0));
      world.tile = furnace;
      set(furnace, "d", world);
      set(furnace, "e", Integer.valueOf(10));
      set(furnace, "f", Integer.valueOf(64));
      set(furnace, "g", Integer.valueOf(10));
      set(furnace, "a", Integer.valueOf(item.burn));
      set(furnace, "b", Integer.valueOf(item.currentBurn));
      set(furnace, "c", Integer.valueOf(item.cook));
      for (int slot = 0; slot < 3; slot++) {
        Stack value = item.slots[slot];
        Object made = value == null ? null : stackCtor.newInstance(value.id, value.count, value.damage);
        call(setSlot, furnace, Integer.valueOf(slot), made);
      }
      for (int number = 1; number <= item.ticks; number++) {
        int burnBefore = (Integer) get(furnace, "a");
        int cookBefore = (Integer) get(furnace, "c");
        int currentBefore = (Integer) get(furnace, "b");
        String[] slotBefore = new String[3];
        for (int slot = 0; slot < 3; slot++) slotBefore[slot] = stackText(call(getSlot, furnace, Integer.valueOf(slot)), damage);
        int canBefore = ((Boolean) call(can, furnace)).booleanValue() ? 1 : 0;
        canSmeltDirectCalls++;
        world.events.clear();
        call(tick, furnace);
        tickCalls++;
        int burnAfter = (Integer) get(furnace, "a");
        int cookAfter = (Integer) get(furnace, "c");
        int currentAfter = (Integer) get(furnace, "b");
        String[] slotAfter = new String[3];
        for (int slot = 0; slot < 3; slot++) slotAfter[slot] = stackText(call(getSlot, furnace, Integer.valueOf(slot)), damage);
        int canAfter = ((Boolean) call(can, furnace)).booleanValue() ? 1 : 0;
        canSmeltDirectCalls++;
        output.append(item.id).append('\t').append(number)
            .append('\t').append(burnBefore).append('\t').append(burnAfter)
            .append('\t').append(cookBefore).append('\t').append(cookAfter)
            .append('\t').append(currentBefore).append('\t').append(currentAfter)
            .append('\t').append(slotBefore[0]).append('\t').append(slotAfter[0])
            .append('\t').append(slotBefore[1]).append('\t').append(slotAfter[1])
            .append('\t').append(slotBefore[2]).append('\t').append(slotAfter[2])
            .append('\t').append(canBefore).append('\t').append(canAfter)
            .append('\t').append(events(world.events)).append('\n');
        rows++;
      }
    }
    if (worldConstructors != 0 || syntheticFdCtorCalls != 0 || saveApiCalls != 0)
      throw new IOException("forbidden native world constructor or save access");
    if (rows != totalTicks(cases)) throw new IOException("tick row count mismatch");
    return output.toString();
  }

  static long totalTicks(List<Case> cases) {
    long total = 0;
    for (Case item : cases) total += item.ticks;
    return total;
  }

  static String registry(Path jar) throws Exception {
    Class<?> skClass = Class.forName("sk");
    Class<?> izClass = Class.forName("iz");
    Class<?> gmClass = Class.forName("gm");
    Class<?> eyClass = Class.forName("ey");
    Object items = gmClass.getField("c").get(null);
    Object blocks = Class.forName("uu").getField("m").get(null);

    Object furnace = skClass.getConstructor().newInstance();
    skConstructors++;
    Method fuel = declared(skClass, "a", izClass);
    Constructor<?> stackCtor = izClass.getConstructor(int.class, int.class, int.class);
    Method damage = method(izClass, "h");
    Method maxStack = method(izClass, "c");
    Method managerA = method(eyClass, "a");
    Method managerMap = method(eyClass, "b");
    Method managerGet = method(eyClass, "a", int.class);

    Object manager = call(managerA, null);
    eyACalls++;
    Map<?, ?> map = (Map<?, ?>) call(managerMap, manager);
    recipeMapEntries = map.size();
    TreeMap<Integer, Object> recipes = new TreeMap<Integer, Object>();
    for (Map.Entry<?, ?> entry : map.entrySet()) {
      if (!(entry.getKey() instanceof Integer)) throw new IOException("non-Integer smelting key");
      recipes.put((Integer) entry.getKey(), entry.getValue());
    }
    StringBuilder output = new StringBuilder();
    output.append(REGISTRY_HEADER).append('\n');
    for (Map.Entry<Integer, Object> entry : recipes.entrySet()) {
      Object result = call(managerGet, manager, entry.getKey());
      eyAIntCalls++;
      if (result == null) throw new IOException("smelting lookup returned null");
      int resultId = field(result.getClass(), "c").getInt(result);
      int resultCount = field(result.getClass(), "a").getInt(result);
      int resultDamage = (Integer) call(damage, result);
      if (resultCount <= 0 || resultCount > (Integer) call(maxStack, result))
        throw new IOException("smelting result count outside native stack limit");
      if (field(result.getClass(), "b").getInt(result) != 0)
        throw new IOException("smelting result has non-zero animation ticks");
      output.append("recipe\t").append(entry.getKey())
          .append('\t').append(resultId).append('\t').append(resultCount)
          .append('\t').append(resultDamage).append("\t-\n");
      recipeRows++;
    }
    for (int id = 0; id < Array.getLength(items); id++) {
      Object nativeItem = Array.get(items, id);
      if (nativeItem == null) continue;
      if (id < Array.getLength(blocks) && Array.get(blocks, id) == null)
        throw new IOException("item without block below 256: " + id);
      Object stack = stackCtor.newInstance(id, 1, 0);
      fuelProbes++;
      int value = (Integer) call(fuel, furnace, stack);
      fuelTicksDirectCalls++;
      if (value < 0) throw new IOException("negative fuel ticks");
      if (value > 0) {
        output.append("fuel\t").append(id).append("\t-\t-\t-\t").append(value).append('\n');
        fuelRows++;
      }
    }
    if (worldConstructors != 0 || syntheticFdCtorCalls != 0 || saveApiCalls != 0)
      throw new IOException("forbidden native world constructor or save access");
    return output.toString();
  }

  // ------------------------------------------------------------------ main

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 2 || !(args[1].equals("ticks") || args[1].equals("registry")))
        throw new IllegalArgumentException("FurnaceOracle CLIENT_JAR ticks|registry");
      Path jar = realPath(args[0]);
      byte[] input = args[1].equals("ticks") ? readAll(System.in) : new byte[0];
      if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      // The original block/item registry must be initialized before sk/ow/ey;
      // its static initializers print on the original JVM, so stdout is suppressed.
      Class.forName("uu");
      guard(jar);
      Class.forName("gm");
      Class.forName("jl");
      String output = args[1].equals("ticks") ? ticks(jar, input) : registry(jar);
      System.setOut(originalOut);

      byte[] outputBytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("sk").getProtectionDomain().getCodeSource()
          .getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append("FURNACE_NATIVE_AUDIT\t1");
      audit.append("\tmode=").append(args[1]);
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tcode_source=").append(codeSource);
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/')
          .append(System.getProperty("os.arch"));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tsk_constructors=").append(skConstructors);
      audit.append("\tnative_world_constructors=").append(worldConstructors);
      audit.append("\tsynthetic_fd_allocations=").append(syntheticAllocations);
      audit.append("\tsynthetic_fd_ctor_calls=").append(syntheticFdCtorCalls);
      audit.append("\tsave_access=false\tsave_api_calls=").append(saveApiCalls);
      audit.append("\tn_calls=").append(tickCalls);
      audit.append("\tl_direct_calls=").append(canSmeltDirectCalls);
      audit.append("\tk_calls=").append(smeltCalls);
      audit.append("\tfuel_ticks_calls=").append(fuelTicksDirectCalls);
      audit.append("\tey_a_calls=").append(eyACalls);
      audit.append("\tey_a_int_calls=").append(eyAIntCalls);
      audit.append("\trecipe_map_entries=").append(recipeMapEntries);
      audit.append("\tfuel_probes=").append(fuelProbes);
      audit.append("\tfuel_rows=").append(fuelRows);
      audit.append("\trecipe_rows=").append(recipeRows);
      audit.append("\tget_meta_calls=").append(getMetaCalls);
      audit.append("\tget_te_calls=").append(getTeCalls);
      audit.append("\tset_block_calls=").append(setBlockCalls);
      audit.append("\tset_meta_calls=").append(setMetaCalls);
      audit.append("\tset_te_calls=").append(setTeCalls);
      audit.append("\tmark_dirty_calls=").append(markDirtyCalls);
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
