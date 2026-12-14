import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.InaccessibleObjectException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.Base64;
import java.util.Locale;
import java.util.Random;
import java.util.TreeMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * PRESENT-001-C01 native texture-animation frame oracle for the pinned Beta 1.7.3 client.
 *
 * <p>The six original {@code aw} subclasses ({@code cg, if, hs, sd, vs, oh}) are driven
 * through reflection only: a fresh instance per (type, seed) scenario, 64 calls to the
 * original {@code aw.a()V} per instance, and SHA-256 of the 1024-byte {@code aw.a} image
 * after every call. No animation formula is rewritten here and no {@code ji} renderer is
 * constructed: {@code aw.a(Lji;)V} needs LWJGL/OpenGL, so only the pure frame math is run.
 *
 * <p>{@code hs} keeps its own {@code new java.util.Random(100L)} created in its constructor
 * and is unaffected by the {@code Math.random()} seed; every other class consumes
 * {@code Math.random()}. The replay seeds the {@code java.util.Random} behind
 * {@code Math.random()} in {@code java.lang.Math$RandomNumberGeneratorHolder} through
 * reflection, then verifies the resulting internal state against a fresh
 * {@code new Random(seed)}. That protocol needs both
 * {@code --add-opens java.base/java.lang=ALL-UNNAMED} and
 * {@code --add-opens java.base/java.util=ALL-UNNAMED}; it controls the replay only and
 * does not claim the game's unseeded random order.
 *
 * <p>Java 17 source; the original client classes are Beta 1.7.3 (Java 5/6-era) APIs only.
 * Compiled from this machine's JDK against the pinned JAR; the JAR itself is read-only.
 */
public final class TextureAnimationOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[][] CLASSES = {
    {"aw", "695f1e3fd4c330e301ea8033311c66996848b7d6276abf5227c2a56357d6ca84"},
    {"cg", "262fd80785fa6215833924be4c8026fd57d2b27e71453313d17071f5fb015e53"},
    {"hs", "3fb413cf0292fda5629a87d905febf94de807dbca6af1bd69b724e571159ced1"},
    {"if", "b8aafc7fda23eebc659cde0555aa1affcaf5e9de6986b1ae6ef83da38400f193"},
    {"oh", "4a1bb3476c9c5b35ea123938bbaf3df78df22ecb1a87a1fefb2ea668900d5efc"},
    {"sd", "6fe0556978168ab5c5a17269177cdec6dd8d13c527bdaf630e87eb7b47a32f22"},
    {"vs", "6c4a7bdd32bac90ebb0d0a2d6934258ef3e54ca2fd162986d79d98ee03c71343"},
    {"ji", "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a"},
    {"in", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"}
  };
  /** Card order: one fresh instance per type/seed. */
  static final String[] TYPES = {"cg", "if", "hs", "sd", "vs", "oh"};
  static final int[] SEEDS = {0, 1, 1234};
  static final int FRAMES = 64;
  static final int SD_ICON_ARGUMENT = 0;
  static final int HS_RANDOM_SEED = 100;
  /** Full 1024-byte images retained by frames.tsv, in native row order. */
  static final String[][] PINNED_FRAMES = {
    {"cg", "1234", "0"},
    {"cg", "1234", "63"},
    {"if", "1234", "0"},
    {"hs", "1234", "0"},
    {"hs", "1234", "31"},
    {"sd", "1234", "0"},
    {"sd", "1234", "63"},
    {"vs", "1234", "0"},
    {"vs", "1234", "63"},
    {"oh", "1234", "0"}
  };
  static final String DESCRIPTORS =
      "aw.<init>(int)V;aw.a()V;aw.a(ji)V;ji.a()V;ji.a(aw)V;in.a(F)F;in.b(F)F;"
      + "hs.<init>()V;sd.<init>(int)V";
  static final String ADD_OPENS =
      "texture animation oracle requires --add-opens java.base/java.lang=ALL-UNNAMED "
      + "--add-opens java.base/java.util=ALL-UNNAMED";

  static int guardClasses;
  static int seededInstances;
  static int executedTicks;
  static final TreeMap<String, String> seedStates = new TreeMap<String, String>();
  static final TreeMap<String, Integer> observedIcons = new TreeMap<String, Integer>();

  static String hex(byte[] data) throws Exception {
    byte[] digest = MessageDigest.getInstance("SHA-256").digest(data);
    StringBuilder text = new StringBuilder();
    for (byte value : digest) text.append(String.format(Locale.ROOT, "%02x", value & 255));
    return text.toString();
  }

  static String hexBytes(byte[] data) {
    StringBuilder text = new StringBuilder();
    for (byte value : data) text.append(String.format(Locale.ROOT, "%02x", value & 255));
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
      Class<?> type = Class.forName(item[0], false, TextureAnimationOracle.class.getClassLoader());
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

  /**
   * Seed the {@code java.util.Random} behind {@code Math.random()} and prove the internal
   * state equals a fresh {@code new Random(seed)}. The holder field lives in
   * {@code java.lang} (first --add-opens); Random's private seed/gaussian fields live in
   * {@code java.util} (second --add-opens).
   */
  static void seedMathRandom(long seed) throws Exception {
    Field generator;
    Random random;
    try {
      Class<?> holder = Class.forName("java.lang.Math$RandomNumberGeneratorHolder");
      generator = holder.getDeclaredField("randomNumberGenerator");
      generator.setAccessible(true);
      random = (Random) generator.get(null);
    } catch (InaccessibleObjectException failure) {
      throw new IllegalStateException(ADD_OPENS, failure);
    }
    random.setSeed(seed);
    Field seedField;
    Field gaussianField;
    try {
      seedField = Random.class.getDeclaredField("seed");
      seedField.setAccessible(true);
      gaussianField = Random.class.getDeclaredField("haveNextNextGaussian");
      gaussianField.setAccessible(true);
    } catch (InaccessibleObjectException failure) {
      throw new IllegalStateException(ADD_OPENS, failure);
    }
    Random reference = new Random(seed);
    long state = ((AtomicLong) seedField.get(random)).get();
    long expected = ((AtomicLong) seedField.get(reference)).get();
    boolean gaussian = gaussianField.getBoolean(random);
    if (state != expected || gaussian || gaussianField.getBoolean(reference)) {
      throw new IllegalStateException("Math.random seeding state differs from new Random(" + seed + ")");
    }
    seedStates.put(Long.toString(seed), String.format(Locale.ROOT, "%012x", state));
  }

  static Object construct(String type) throws Exception {
    Class<?> animation = Class.forName(type);
    if (type.equals("sd")) return animation.getConstructor(int.class).newInstance(SD_ICON_ARGUMENT);
    return animation.getConstructor().newInstance();
  }

  static String capture() throws Exception {
    Class<?> base = Class.forName("aw");
    Method tick = base.getMethod("a");
    Field imageField = base.getField("a");
    Field iconField = base.getField("b");

    TreeMap<String, String> pinnedImages = new TreeMap<String, String>();
    for (String[] pin : PINNED_FRAMES) pinnedImages.put(pin[0] + "\t" + pin[1] + "\t" + pin[2], null);

    StringBuilder nativeRows = new StringBuilder();
    nativeRows.append("#TEXTURE_ANIMATION_NATIVE 1 ").append(JAR_SHA).append('\n');
    nativeRows.append("#row type seed frame icon image_sha256\n");
    for (String type : TYPES) {
      for (int seed : SEEDS) {
        seedMathRandom(seed);
        Object animation = construct(type);
        int icon = iconField.getInt(animation);
        Integer previous = observedIcons.put(type, icon);
        if (previous != null && previous.intValue() != icon) {
          throw new IllegalStateException("icon changed within scenario for " + type);
        }
        if (type.equals("sd") && icon != 31) {
          throw new IllegalStateException("sd(" + SD_ICON_ARGUMENT + ") icon is not 31: " + icon);
        }
        for (int frame = 0; frame < FRAMES; frame++) {
          tick.invoke(animation);
          byte[] data = (byte[]) imageField.get(animation);
          if (data.length != 1024) throw new IllegalStateException("aw.a image is not 1024 bytes");
          String sha = hex(data);
          nativeRows.append(type).append('\t').append(seed).append('\t').append(frame)
              .append('\t').append(icon).append('\t').append(sha).append('\n');
          String key = type + "\t" + seed + "\t" + frame;
          if (pinnedImages.containsKey(key)) pinnedImages.put(key, hexBytes(data));
          executedTicks++;
        }
        seededInstances++;
      }
    }

    StringBuilder frameRows = new StringBuilder();
    frameRows.append("#TEXTURE_ANIMATION_FRAMES 1 ").append(JAR_SHA).append('\n');
    frameRows.append("#row type seed frame image_hex\n");
    for (String[] pin : PINNED_FRAMES) {
      String image = pinnedImages.get(pin[0] + "\t" + pin[1] + "\t" + pin[2]);
      if (image == null) throw new IllegalStateException("pinned frame was not captured: " + pin[0] + "/" + pin[1] + "/" + pin[2]);
      frameRows.append(pin[0]).append('\t').append(pin[1]).append('\t').append(pin[2])
          .append('\t').append(image).append('\n');
    }
    return nativeRows.append(frameRows).toString();
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 1) throw new IllegalArgumentException("TextureAnimationOracle CLIENT_JAR");
      Path jar = Paths.get(args[0]).toRealPath();
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
      guard(jar);

      // Static initializers of uu/in and the six animation classes may print; discard.
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      try {
        Class.forName("uu");
        Class.forName("in");
        for (String type : TYPES) Class.forName(type);
      } finally {
        System.setOut(originalOut);
      }

      String output = capture();
      byte[] bytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder classes = new StringBuilder();
      for (String[] item : CLASSES) classes.append(item[0]).append(':').append(item[1]).append(',');
      StringBuilder icons = new StringBuilder();
      for (String type : TYPES) {
        if (icons.length() > 0) icons.append(',');
        icons.append(type).append(':').append(observedIcons.get(type));
      }
      StringBuilder states = new StringBuilder();
      for (String seed : seedStates.keySet()) {
        if (states.length() > 0) states.append(',');
        states.append(seed).append(':').append(seedStates.get(seed));
      }
      StringBuilder audit = new StringBuilder();
      audit.append("TEXTURE_ANIMATION_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tclasses=").append(classes);
      audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
      audit.append("\tguard_classes=").append(guardClasses);
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(hex(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      audit.append("\ttypes=").append(String.join(",", TYPES));
      audit.append("\tseeds=0,1,1234");
      audit.append("\tframes_per_instance=").append(FRAMES);
      audit.append("\tinstances=").append(seededInstances);
      audit.append("\tticks=").append(executedTicks);
      audit.append("\tsd_icon_argument=").append(SD_ICON_ARGUMENT);
      audit.append("\ths_random_seed=").append(HS_RANDOM_SEED);
      audit.append("\ticons=").append(icons);
      audit.append("\tseed_states=").append(states);
      audit.append("\tseed_state_verified=").append(seedStates.size() * TYPES.length);
      audit.append("\toutput_sha256=").append(hex(bytes));
      audit.append("\tjava_runtime=").append(System.getProperty("java.version"));
      audit.append("\tjava_vendor=").append(System.getProperty("java.vendor"));
      audit.append("\tjava_vm=").append(System.getProperty("java.vm.name"));
      audit.append("\tplatform=").append(System.getProperty("os.name")).append('/').append(System.getProperty("os.arch"));
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("client JAR changed during capture");
      System.err.println(audit); System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
