import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.Base64;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.TreeMap;

/**
 * PRESENT-003-C01 native SoundPool oracle for the pinned Beta 1.7.3 client.
 *
 * <p>The original {@code hr} (SoundPool), {@code bh} (SoundPoolEntry) and {@code kv}
 * (GameSettings) classes are taken from the pinned JAR only: JAR SHA-256, class SHA-256
 * and CodeSource are guarded before anything runs. A real {@code hr} is constructed and
 * driven through its own {@code a(String,File)}, {@code a(String)} and {@code a()} methods
 * on a synthetic tree of dummy {@code .ogg} files; no normalization or selection formula
 * is rewritten here.
 *
 * <p>{@code hr} owns a private {@code java.util.Random}; it is seeded by reflection with
 * a fixed seed and every observed choice is cross-checked against a fresh
 * {@code new Random(seed)} advanced with the same bounds (the bounds are read from the
 * real native lists). That proves the seed reached the Random actually consumed by
 * {@code hr}; it is a replay protocol, not a claim about the game's unseeded order.
 *
 * <p>Java 8-compatible source. The client JAR is read-only; the only writes are dummy
 * files inside the disposable WORK_DIR passed by the caller (under artifacts/).
 */
public final class SoundPoolOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[][] CLASSES = {
    {"hr", "f87b416b2b4455bcf7afe3e8246ea73c3d51cc01a7fe4ce9f309ffe41b393f3d"},
    {"bh", "6e34bbd27375393016cd279f3ebc399d3465bc9778588f50a816e4cb614dfe2a"},
    {"kv", "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102"}
  };
  static final String DESCRIPTORS =
      "hr.<init>()V;hr.a(Ljava/lang/String;Ljava/io/File;)Lbh;;hr.a(Ljava/lang/String;)Lbh;;"
      + "hr.a()Lbh;;bh.<init>(Ljava/lang/String;Ljava/net/URL;)V";

  /** Registered in this exact order; every name is a real dummy file under WORK_DIR. */
  static final String[] FILES = {
    "sound/mob/pig/say1.ogg",
    "sound/mob/pig/say2.ogg",
    "sound/mob/pig/say3.ogg",
    "sound/mob/pig/death.ogg",
    "sound/random/click.ogg",
    "sound/ambient/cave/cave1.ogg",
    "sound/step/grass1.ogg",
    "sound/mob/pig/say1x.ogg",
    "sound/mob/pig/say12.ogg",
    "Sound/Mob/Pig/Say1.OGG",
    "foo.bar.ogg",
    "a/b/c/d/e.ogg",
    "sound//double.ogg",
    "sound/music/calm1.ogg"
  };
  /** Names whose normalization throws in the original hr; they must not register. */
  static final String[] REJECTS = {
    "sound/mob/pig/noext",
    "123.ogg",
    ".ogg"
  };
  /** One file registered after setting the public hr.b digit-stripping flag to false. */
  static final String NO_STRIP_FILE = "sound/mob/pig/say9.ogg";
  static final String SELECT_KEY = "sound.mob.pig.say";
  static final String ABSENT_KEY = "sound.mob.pig.absent";
  static final long[] SEEDS = {0L, 1L, 1234L};
  static final int CALLS = 8;

  static int guardClasses;
  static int registrations;
  static int selectCalls;
  static int globalCalls;
  static int nullResults;
  static int shadowVerified;
  static int nextIntCalls;
  static int rejectRows;
  static int noStripRows;
  static int probeRows;
  static final TreeMap<String, Integer> mapSizes = new TreeMap<String, Integer>();
  static final IdentityHashMap<Object, Integer> ordinals = new IdentityHashMap<Object, Integer>();

  static String hex(byte[] data) throws Exception {
    byte[] digest = MessageDigest.getInstance("SHA-256").digest(data);
    StringBuilder text = new StringBuilder();
    for (byte value : digest) text.append(String.format(Locale.ROOT, "%02x", value & 255));
    return text.toString();
  }

  static byte[] readAll(InputStream in) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[8192];
    int count;
    while ((count = in.read(buffer)) != -1) out.write(buffer, 0, count);
    return out.toByteArray();
  }

  /** JAR SHA plus CodeSource and SHA-256 of every pinned original class. */
  static void guard(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0], false, SoundPoolOracle.class.getClassLoader());
      Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if (!source.equals(jar)) throw new IOException("class not loaded from pinned JAR: " + item[0]);
      InputStream in = type.getResourceAsStream("/" + item[0].replace('.', '/') + ".class");
      if (in == null) throw new IOException("missing native class bytes: " + item[0]);
      byte[] bytes;
      try {
        bytes = readAll(in);
      } finally {
        in.close();
      }
      if (!hex(bytes).equals(item[1])) throw new IOException("native class SHA differs: " + item[0]);
      guardClasses++;
    }
  }

  static void createDummy(Path work, String name) throws IOException {
    Path file = work.resolve(name);
    if (file.getParent() != null) Files.createDirectories(file.getParent());
    Files.write(file, ("dummy ogg: " + name + "\n").getBytes(StandardCharsets.UTF_8));
  }

  static String entryName(Object entry, Class<?> bhClass) throws Exception {
    return (String) bhClass.getField("a").get(entry);
  }

  static String keyFor(Map<String, List<Object>> map, Object entry) {
    for (Map.Entry<String, List<Object>> item : map.entrySet()) {
      for (Object candidate : item.getValue()) {
        if (candidate == entry) return item.getKey();
      }
    }
    throw new IllegalStateException("registered entry is missing from the native map");
  }

  static int ordinal(Object entry) {
    Integer value = ordinals.get(entry);
    if (value == null) throw new IllegalStateException("entry has no registration ordinal");
    return value.intValue();
  }

  static void row(StringBuilder rows, String kind, String input, String seed, String call,
                  String output, String normalized, String ordinal) {
    rows.append(kind).append('\t').append(input).append('\t').append(seed).append('\t')
        .append(call).append('\t').append(output).append('\t').append(normalized)
        .append('\t').append(ordinal).append('\n');
  }

  @SuppressWarnings("unchecked")
  static String capture(Path jar, Path work) throws Exception {
    Class<?> hrClass = Class.forName("hr");
    Class<?> bhClass = Class.forName("bh");
    Object pool = hrClass.getConstructor().newInstance();

    Field randomField = hrClass.getDeclaredField("c");
    randomField.setAccessible(true);
    Random random = (Random) randomField.get(pool);
    Field mapField = hrClass.getDeclaredField("d");
    mapField.setAccessible(true);
    Map<String, List<Object>> map = (Map<String, List<Object>>) mapField.get(pool);
    Field listField = hrClass.getDeclaredField("e");
    listField.setAccessible(true);
    List<Object> all = (List<Object>) listField.get(pool);
    Field enabledField = hrClass.getDeclaredField("b");
    enabledField.setAccessible(true);
    Field countField = hrClass.getField("a");

    java.lang.reflect.Method add =
        hrClass.getMethod("a", String.class, File.class);
    java.lang.reflect.Method pick =
        hrClass.getMethod("a", String.class);
    java.lang.reflect.Method pickAny =
        hrClass.getMethod("a");

    StringBuilder rows = new StringBuilder();
    rows.append("#SOUND_POOL_NATIVE 1 ").append(JAR_SHA).append('\n');
    rows.append("#row kind input seed call output normalized ordinal\n");

    // Empty pool before any registration: both lookups return null.
    if (pickAny.invoke(pool) != null) throw new IllegalStateException("empty global pool is not null");
    row(rows, "probe_empty_global", "-", "-", "-", "null", "-", "-");
    if (pick.invoke(pool, SELECT_KEY) != null) throw new IllegalStateException("empty map lookup is not null");
    row(rows, "probe_empty_select", SELECT_KEY, "-", "-", "null", "-", "-");
    probeRows += 2;
    nullResults += 2;

    // Normalization through the real hr.a(String,File), in FILES order.
    for (String name : FILES) {
      createDummy(work, name);
      Object entry = add.invoke(pool, name, work.resolve(name).toFile());
      int registered = countField.getInt(pool);
      if (registered != registrations + 1) throw new IllegalStateException("hr.a registration count differs");
      ordinals.put(entry, Integer.valueOf(registrations));
      registrations++;
      String key = keyFor(map, entry);
      if (!map.get(key).contains(entry)) throw new IllegalStateException("entry missing from its map list");
      if (!all.contains(entry)) throw new IllegalStateException("entry missing from the global list");
      row(rows, "norm", name, "-", "-", "ok", key, "-");
    }

    // Rejected names: the original hr throws before changing any state.
    for (String name : REJECTS) {
      createDummy(work, name);
      String failure = "none";
      try {
        add.invoke(pool, name, work.resolve(name).toFile());
      } catch (java.lang.reflect.InvocationTargetException error) {
        failure = error.getCause().getClass().getName();
      }
      if (failure.equals("none")) throw new IllegalStateException("hr accepted a rejected name: " + name);
      if (countField.getInt(pool) != registrations) throw new IllegalStateException("rejected name changed hr.a");
      row(rows, "reject", name, "-", "-", failure, "-", "-");
      rejectRows++;
    }

    // Public flag b=false disables digit stripping; restore it afterwards.
    enabledField.setBoolean(pool, false);
    try {
      createDummy(work, NO_STRIP_FILE);
      Object entry = add.invoke(pool, NO_STRIP_FILE, work.resolve(NO_STRIP_FILE).toFile());
      ordinals.put(entry, Integer.valueOf(registrations));
      registrations++;
      row(rows, "norm_no_strip", NO_STRIP_FILE, "-", "-", "ok", keyFor(map, entry), "-");
      noStripRows++;
    } finally {
      enabledField.setBoolean(pool, true);
    }

    if (pick.invoke(pool, ABSENT_KEY) != null) throw new IllegalStateException("absent key is not null");
    row(rows, "probe_missing", ABSENT_KEY, "-", "-", "null", "-", "-");
    probeRows++;
    nullResults++;

    if (countField.getInt(pool) != registrations || all.size() != registrations) {
      throw new IllegalStateException("hr.a does not match the registered entries");
    }
    for (Map.Entry<String, List<Object>> item : map.entrySet()) mapSizes.put(item.getKey(), item.getValue().size());

    // Seeded selection sequences, re-seeded per block so each stream is independent.
    for (long seed : SEEDS) {
      random.setSeed(seed);
      Random shadow = new Random(seed);
      List<Object> list = map.get(SELECT_KEY);
      if (list == null) throw new IllegalStateException("selection key was not registered");
      for (int call = 0; call < CALLS; call++) {
        Object entry = pick.invoke(pool, SELECT_KEY);
        if (entry == null) throw new IllegalStateException("seeded map selection returned null");
        int expected = shadow.nextInt(list.size());
        nextIntCalls++;
        if (entry != list.get(expected)) throw new IllegalStateException("seeded map choice differs from shadow Random");
        shadowVerified++;
        selectCalls++;
        row(rows, "select", SELECT_KEY, Long.toString(seed), Integer.toString(call),
            entryName(entry, bhClass), "-", Integer.toString(ordinal(entry)));
      }
      random.setSeed(seed);
      shadow = new Random(seed);
      for (int call = 0; call < CALLS; call++) {
        Object entry = pickAny.invoke(pool);
        if (entry == null) throw new IllegalStateException("seeded global selection returned null");
        int expected = shadow.nextInt(all.size());
        nextIntCalls++;
        if (entry != all.get(expected)) throw new IllegalStateException("seeded global choice differs from shadow Random");
        shadowVerified++;
        globalCalls++;
        row(rows, "global", "-", Long.toString(seed), Integer.toString(call),
            entryName(entry, bhClass), "-", Integer.toString(ordinal(entry)));
      }
    }
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("client JAR changed during capture");
    return rows.toString();
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 2) throw new IllegalArgumentException("SoundPoolOracle CLIENT_JAR WORK_DIR");
      Path jar = Paths.get(args[0]).toRealPath();
      Path work = Paths.get(args[1]).toAbsolutePath();
      if (!Files.isDirectory(work)) Files.createDirectories(work);
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");

      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      String output;
      try {
        guard(jar);
        output = capture(jar, work);
      } finally {
        System.setOut(originalOut);
      }

      byte[] bytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      StringBuilder sizes = new StringBuilder();
      for (Map.Entry<String, Integer> item : mapSizes.entrySet()) {
        if (sizes.length() > 0) sizes.append(',');
        sizes.append(item.getKey()).append(':').append(item.getValue());
      }
      StringBuilder audit = new StringBuilder();
      audit.append("SOUND_POOL_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tguard_classes=").append(guardClasses);
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(hex(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      audit.append("\tfiles=").append(FILES.length);
      audit.append("\trejected_names=").append(REJECTS.length);
      audit.append("\tregistrations=").append(registrations);
      audit.append("\tmap_keys=").append(mapSizes.size());
      audit.append("\tmap_sizes=").append(sizes);
      audit.append("\tseeds=0,1,1234");
      audit.append("\tcalls_per_block=").append(CALLS);
      audit.append("\tselect_calls=").append(selectCalls);
      audit.append("\tglobal_calls=").append(globalCalls);
      audit.append("\tnext_int_calls=").append(nextIntCalls);
      audit.append("\tshadow_verified=").append(shadowVerified);
      audit.append("\tnull_results=").append(nullResults);
      audit.append("\tprobe_rows=").append(probeRows);
      audit.append("\treject_rows=").append(rejectRows);
      audit.append("\tno_strip_rows=").append(noStripRows);
      audit.append("\toutput_sha256=").append(hex(bytes));
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tjava_vm=").append(System.getProperty("java.vm.name"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/').append(System.getProperty("os.arch"));
      System.err.println(audit); System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
