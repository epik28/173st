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
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * SURVIVAL-001-C01 native durability oracle. Every damage/break transition is
 * produced by the original Beta 1.7.3 iz/gm/gs/jl classes loaded from the pinned
 * client JAR, through reflection. No durability formula is ported here. Java 8
 * source/API level only.
 */
public final class DurabilityOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_ROWS = 100000;
  static final String SCHEMA = "durability-v1";

  /** Required native classes and their pinned SHA-256 from the client JAR. */
  static final String[][] CLASSES = {
    {"iz", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
    {"gm", "f9d971a83efa0c6399f1fc4bc0bc06c6a6249908afc6b46f5889a49365c190c7"},
    {"gs", "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202"}
  };

  static final String[] INPUT_KEYS = {
    "schema", "jar_sha256", "ids", "counts", "damages", "amounts", "holders", "repeat_until_break"
  };
  static final String NATIVE_HEADER =
      "case\tid\tevent\tcount_before\tdamage_before\tcount_after\tdamage_after"
      + "\tmax_damage\tdamageable\tstat_event";
  static final String DESCRIPTORS =
      "iz.<init>(int,int,int):void;iz.a(int,sn):void;iz.h():int;iz.i():int;iz.j():int;iz.e():boolean;"
      + "iz.g():boolean;iz.c():int;iz.b(int):void;gm.c:gm[];gm.f():int;gs.a(vr,int):void;jl.F:vr[]";

  static int worldConstructors, syntheticGsCtorCalls, saveApiCalls, holderAllocations;
  static int damageCalls, statCalls, repeatSteps, matrixRows;

  /** Unsafe-allocated gs subclass that records native stat calls. */
  public static final class HolderPlayer extends gs {
    int currentItem = -1;
    int statIndex = -1;

    public HolderPlayer() {
      super((fd) null);
      syntheticGsCtorCalls++;
    }

    @Override public void a(vr stat, int amount) {
      statCalls++;
      int index = -1;
      vr[] stats = jl.F;
      for (int i = 0; i < stats.length; i++) {
        if (stats[i] == stat) {
          index = i;
          break;
        }
      }
      if (index < 0 || index != currentItem || amount != 1)
        throw new IllegalStateException("unexpected stat event: index=" + index
            + " item=" + currentItem + " amount=" + amount);
      statIndex = index;
    }

    @Override public void v() {
      // never called: the holder only receives stat notifications
    }
  }

  static final class Config {
    final List<Integer> ids = new ArrayList<Integer>();
    final List<Integer> counts = new ArrayList<Integer>();
    final List<String> damages = new ArrayList<String>();
    final List<String> amounts = new ArrayList<String>();
    final List<String> holders = new ArrayList<String>();
    int repeatStart;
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

  static void requireJar(Class<?> type, Path jar) throws Exception {
    Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned client JAR: " + type.getName());
  }

  static void guard(Path jar) throws Exception {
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

  static List<String> list(String value, String label) throws IOException {
    if (value.isEmpty()) throw new IOException(label + " list is empty");
    List<String> result = new ArrayList<String>();
    for (String part : value.split(",", -1)) {
      if (part.isEmpty()) throw new IOException(label + " list has an empty element");
      result.add(part);
    }
    return result;
  }

  static Config parse(byte[] data) throws IOException {
    if (data.length == 0 || data.length > MAX_INPUT || data[data.length - 1] != '\n')
      throw new IOException("input must be nonempty, <=8MiB and LF terminated");
    for (byte value : data) {
      if ((value & 0x80) != 0 || value == '\r') throw new IOException("input must be ASCII with LF endings");
    }
    String[] rows = new String(data, StandardCharsets.US_ASCII).substring(0, data.length - 1).split("\\n", -1);
    if (rows.length > MAX_ROWS) throw new IOException("row limit exceeded");
    if (rows.length != INPUT_KEYS.length) throw new IOException("durability input must have exactly "
        + INPUT_KEYS.length + " rows");
    Map<String, String> values = new LinkedHashMap<String, String>();
    for (int i = 0; i < rows.length; i++) {
      String[] parts = rows[i].split("\t", -1);
      if (parts.length != 2 || !parts[0].equals(INPUT_KEYS[i]))
        throw new IOException("line " + (i + 1) + ": expected key " + INPUT_KEYS[i]);
      values.put(parts[0], parts[1]);
    }
    if (!values.get("schema").equals(SCHEMA)) throw new IOException("unsupported durability schema");
    if (!values.get("jar_sha256").equals(JAR_SHA)) throw new IOException("input JAR hash mismatch");
    Config config = new Config();
    int previous = -1;
    for (String part : list(values.get("ids"), "ids")) {
      int id = signed(part, 0, 31999);
      if (id <= previous) throw new IOException("ids must be strictly increasing");
      previous = id;
      config.ids.add(Integer.valueOf(id));
    }
    for (String part : list(values.get("counts"), "counts")) {
      config.counts.add(Integer.valueOf(signed(part, 1, 64)));
    }
    config.damages.addAll(list(values.get("damages"), "damages"));
    config.amounts.addAll(list(values.get("amounts"), "amounts"));
    for (String part : list(values.get("holders"), "holders")) {
      if (!part.equals("none") && !part.equals("player"))
        throw new IOException("unknown holder: " + part);
      if (config.holders.contains(part)) throw new IOException("duplicate holder: " + part);
      config.holders.add(part);
    }
    config.repeatStart = signed(values.get("repeat_until_break"), 0, 64);
    return config;
  }

  static int value(String token, int max, String label) throws IOException {
    if (token.equals("max")) return max;
    if (token.equals("max-1")) return max - 1;
    if (token.equals("max+1")) return max + 1;
    return signed(token, Integer.MIN_VALUE, Integer.MAX_VALUE);
  }

  // ------------------------------------------------------------------ capture

  static String caseId(int id, int count, int damage, int amount, String holder) {
    return "i" + id + "_c" + count + "_d" + damage + "_a" + amount + "_h" + holder;
  }

  static String run(Path jar, byte[] input) throws Exception {
    Class<?> izClass = Class.forName("iz");
    Class<?> gmClass = Class.forName("gm");
    Object items = gmClass.getField("c").get(null);
    Method maxDamage = method(gmClass, "f");
    Method stackMax = method(izClass, "j");
    Method damage = method(izClass, "h");
    Method damageable = method(izClass, "e");
    Method damaged = method(izClass, "g");
    Method maxStack = method(izClass, "c");
    Method apply = method(izClass, "a", int.class, Class.forName("sn"));
    Constructor<?> stackCtor = izClass.getConstructor(int.class, int.class, int.class);
    Config config = parse(input);

    HolderPlayer player = (HolderPlayer) allocate(HolderPlayer.class);
    holderAllocations++;

    StringBuilder output = new StringBuilder();
    output.append(NATIVE_HEADER).append('\n');
    int rows = 0;
    for (Integer boxedId : config.ids) {
      int id = boxedId.intValue();
      Object item = Array.get(items, id);
      if (item == null) throw new IOException("unknown native item ID: " + id);
      int max = (Integer) call(maxDamage, item);
      if (max <= 0) throw new IOException("durability id is not damageable: " + id);
      for (Integer boxedCount : config.counts) {
        int count = boxedCount.intValue();
        for (String damageToken : config.damages) {
          int startDamage = value(damageToken, max, "damage");
          if (startDamage < 0 || startDamage > max) throw new IOException("damage outside 0..max");
          for (String amountToken : config.amounts) {
            int amount = value(amountToken, max, "amount");
            for (String holderName : config.holders) {
              Object stack = stackCtor.newInstance(id, count, startDamage);
              Object holder = holderName.equals("player") ? player : null;
              int beforeCount = field(izClass, "a").getInt(stack);
              int beforeDamage = (Integer) call(damage, stack);
              int maxNative = (Integer) call(stackMax, stack);
              int isDamageable = ((Boolean) call(damageable, stack)).booleanValue() ? 1 : 0;
              if (maxNative != max) throw new IOException("iz.j() differs from gm.f()");
              player.currentItem = id;
              player.statIndex = -1;
              call(apply, stack, Integer.valueOf(amount), holder);
              damageCalls++;
              int afterCount = field(izClass, "a").getInt(stack);
              int afterDamage = (Integer) call(damage, stack);
              int event = ((Boolean) call(damaged, stack)).booleanValue() ? 1 : 0;
              String stat = holderName.equals("player") && player.statIndex >= 0
                  ? String.valueOf(player.statIndex) : "-";
              output.append(caseId(id, count, startDamage, amount, holderName))
                  .append('\t').append(id).append('\t').append(event)
                  .append('\t').append(beforeCount).append('\t').append(beforeDamage)
                  .append('\t').append(afterCount).append('\t').append(afterDamage)
                  .append('\t').append(maxNative).append('\t').append(isDamageable)
                  .append('\t').append(stat).append('\n');
              rows++;
              matrixRows++;
            }
          }
        }
      }
    }
    if (config.repeatStart > 0) {
      for (Integer boxedId : config.ids) {
        int id = boxedId.intValue();
        Object item = Array.get(items, id);
        if (item == null) throw new IOException("unknown native item ID: " + id);
        int max = (Integer) call(maxDamage, item);
        Object stack = stackCtor.newInstance(id, config.repeatStart, 0);
        int step = 0;
        int limit = config.repeatStart * (max + 2);
        while (field(izClass, "a").getInt(stack) > 0) {
          if (step >= limit) throw new IOException("repeat_until_break exceeded bounded limit");
          step++;
          int beforeCount = field(izClass, "a").getInt(stack);
          int beforeDamage = (Integer) call(damage, stack);
          int maxNative = (Integer) call(stackMax, stack);
          int isDamageable = ((Boolean) call(damageable, stack)).booleanValue() ? 1 : 0;
          player.currentItem = id;
          player.statIndex = -1;
          call(apply, stack, Integer.valueOf(1), player);
          damageCalls++;
          repeatSteps++;
          int afterCount = field(izClass, "a").getInt(stack);
          int afterDamage = (Integer) call(damage, stack);
          int event = ((Boolean) call(damaged, stack)).booleanValue() ? 1 : 0;
          String stat = player.statIndex >= 0 ? String.valueOf(player.statIndex) : "-";
          output.append("i").append(id).append("_repeat_s").append(step)
              .append('\t').append(id).append('\t').append(event)
              .append('\t').append(beforeCount).append('\t').append(beforeDamage)
              .append('\t').append(afterCount).append('\t').append(afterDamage)
              .append('\t').append(maxNative).append('\t').append(isDamageable)
              .append('\t').append(stat).append('\n');
          rows++;
        }
        if (field(izClass, "a").getInt(stack) != 0 || (Integer) call(damage, stack) != 0)
          throw new IOException("repeat_until_break did not finish at count 0 damage 0");
      }
    }
    if (worldConstructors != 0 || syntheticGsCtorCalls != 0 || saveApiCalls != 0)
      throw new IOException("forbidden native constructor or save access");
    if (rows != matrixRows + repeatSteps) throw new IOException("row count mismatch");
    return output.toString();
  }

  // ------------------------------------------------------------------ main

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 1) throw new IllegalArgumentException("DurabilityOracle CLIENT_JAR");
      Path jar = realPath(args[0]);
      byte[] input = readAll(System.in);
      if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      // The original item registry must be initialized before gm; its static
      // initializers print on the original JVM, so stdout stays suppressed.
      Class.forName("uu");
      guard(jar);
      Class.forName("gm");
      Class.forName("jl");
      String output = run(jar, input);
      System.setOut(originalOut);

      byte[] outputBytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("iz").getProtectionDomain().getCodeSource()
          .getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append("DURABILITY_NATIVE_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tcode_source=").append(codeSource);
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/')
          .append(System.getProperty("os.arch"));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tholder_allocations=").append(holderAllocations);
      audit.append("\tnative_world_constructors=").append(worldConstructors);
      audit.append("\tsynthetic_gs_ctor_calls=").append(syntheticGsCtorCalls);
      audit.append("\tsave_access=false\tsave_api_calls=").append(saveApiCalls);
      audit.append("\tdamage_calls=").append(damageCalls);
      audit.append("\tstat_calls=").append(statCalls);
      audit.append("\tmatrix_rows=").append(matrixRows);
      audit.append("\trepeat_steps=").append(repeatSteps);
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
