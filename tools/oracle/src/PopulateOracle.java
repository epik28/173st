import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.CodeSource;
import java.security.MessageDigest;
import java.security.ProtectionDomain;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.TreeSet;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;

/**
 * POPULATE-001 native oracle. The real yf/jd population routines from the pinned
 * Beta 1.7.3 client JAR run against an Unsafe-allocated fd subclass and a cl stub.
 * Native feature classes are intercepted by a child-first loader that shadows
 * only the pg subclasses instantiated by population; each shadow delegates to
 * the untouched JAR bytecode through reflection. No population formula is ported
 * here and no saved world is read. Java 8 source/API level only.
 */
public final class PopulateOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_ROWS = 100000;

  /** Native classes whose JAR bytes are pinned and hashed before any call. */
  static final String[][] CLASSES = {
    {"cl", "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343"},
    {"xa", "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa"},
    {"xv", "2d6974e40ffc09c47b58ae1149dd9587513aa97dd89f569640b13603836901ee"},
    {"yf", "ede41bec219b91a4b06e8e8e5243f31a828abadf51ea7fc3ff32d20aecc527b7"},
    {"jd", "99bbb2da44c6be8671b980e4cd52ae641a0bed85b92efa5b5872c60adb6a340b"},
    {"lm", "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"kd", "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f"},
    {"fv", "5e46a619ad7f9d97c12872f30b2276cc7318b3b1ef5ef96104e5de504b3495e7"},
    {"rh", "b29262494d6c942c3f2484eccfeb3db6e5703c348bb999b6fb8b0667fa56cbda"},
    {"ay", "07b496f27b0231b2aeca007c4574b39e7351e6d4b3c505126265aa78b9eed832"},
    {"wd", "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651"},
    {"wi", "ef5df5cdcd5ba63d8802f5bc539c8e164681eb173ef74586c369ae483415bb50"},
    {"eb", "da8164fc071e412e751668ffa0f79a42bcbb24d2c475e9cf34a7c7f4bae04176"},
    {"ln", "2fc4925a07555360820ccc20648a7026ac13e5acafc643b3e0b039051c555d24"},
    {"wb", "c843c6873acbc51586f64468ab2635341caf44109f7ae4ec410a414dca3543da"},
    {"ow", "b3d2c691cab2c8f78ba810a214e235b80f42c549a32453ada6b3b563c0b189cf"},
    {"sn", "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be"},
    {"iz", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
    {"gk", "37e191ced3871708dc7b7d886419f29efd32d3fdd6a820b387538dff1b93ed57"},
    {"wt", "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9"},
    {"dj", "29df1978973effb3fa12e433963c23840b80a542fb381b8e44c3159536093da1"},
    {"er", "ac3622cf00dca0bd3b7b2f44fc9f702f613a38b116ddedacd9512ee73bebb66a"},
    {"ms", "74b80f807714f821ee45bd06491cb0923116d3867ee9d30b1f6fe6f7f875a786"},
    {"fl", "a500a81358831d428b0b691cadb3fb5ef8838eeed578182ca59a021631e075d6"},
    {"ap", "95564b6ac735ba14cc2d59b73ea397c08bda5f5adbb1cdb80b672de82d65929a"},
    {"kt", "d71e474f891d952697780d6049bfd7bbebecb304f2efc7b78642dfe290b2bcd9"},
    {"be", "8ead27a3562baf651e9a7d3253cfef3b5dc1230115f2f2ac6b62c0decd91cd40"},
    {"ir", "a97b44eb25b31bd37d8775608ac4ab0c9f04189dbf988e3639774086cea8a992"},
    {"wx", "7235960edf235cd17b660270f7485abc97cb8508c0d245b8e6215ce99bb3082a"},
    {"fx", "67f94b18fcf1aa3f09d8b240266ce83f02fdf0a6b342b8c05e1c69af743171fb"},
    {"xo", "78ae2636f5cc4d5d7fae5e21f5a140fe1893030a86bfae1821d0ea70a1b02ad1"}
  };

  /** pg subclasses instantiated by yf.a(cl,int,int) and jd.a(cl,int,int). */
  static final String[] FEATURES = {"dj", "er", "ms", "fl", "ap", "kt", "be", "ir", "wx", "fx", "xo"};
  static final Set<String> SHADOW = new HashSet<String>(java.util.Arrays.asList(FEATURES));
  static final Set<String> PROVIDERS = new HashSet<String>(java.util.Arrays.asList("yf", "jd"));

  static int worldConstructors, syntheticFdCtorCalls, saveApiCalls;
  static int seedReads, worldACalls, managerConstructors;
  static int chunkReads, chunkCreates, chunkPreloaded, blockReads, writeCalls;
  static int baseTerrainCalls, baseSurfaceCalls, baseCaveCalls, baseHeightmapCalls, populationCalls;
  static int yfConstructors, jdConstructors, reflectiveNativeCalls;
  static int featureAttempts, featureSuccesses, rngDraws, cellCount, markerCount;
  static final Map<String, Integer> featureCounts = new LinkedHashMap<String, Integer>();

  static Path jarPath;
  static ShadowLoader shadowLoader;
  static RealLoader realLoader;
  static Traced traced;
  static List<String> rngRows = new ArrayList<String>();
  static LinkedHashMap<String, Integer> callerIds = new LinkedHashMap<String, Integer>();
  static List<String> cellRows = new ArrayList<String>();
  static List<String> featureRows = new ArrayList<String>();
  static StringBuilder ctorArgs;
  static String pendingClass;
  static int pendingX, pendingY, pendingZ;
  static int featureSeq, rngIndex, cellSeq;

  /** Unsafe-allocated fd subclass: no fd constructor and no save handler use. */
  public static final class World extends fd {
    long selectedSeed;
    xv managerOverride;

    public World() {
      super((wt) null, "", 0L);
      syntheticFdCtorCalls++;
    }

    @Override public long s() {
      seedReads++;
      return selectedSeed;
    }

    @Override public xv a() {
      worldACalls++;
      return managerOverride;
    }

    @Override public int a(int x, int y, int z) {
      blockReads++;
      return super.a(x, y, z);
    }

    @Override public boolean d(int x, int y, int z) {
      blockReads++;
      return super.d(x, y, z);
    }

    @Override public ln f(int x, int y, int z) {
      blockReads++;
      return super.f(x, y, z);
    }

    @Override public ow b(int x, int y, int z) {
      blockReads++;
      return super.b(x, y, z);
    }

    @Override public int e(int x, int z) {
      blockReads++;
      return super.e(x, z);
    }

    @Override public int d(int x, int z) {
      blockReads++;
      return super.d(x, z);
    }

    @Override public int a(eb sky, int x, int y, int z) {
      blockReads++;
      return super.a(sky, x, y, z);
    }

    @Override public boolean c(int x, int y, int z, int id) {
      return write(x, y, z, id, 0, false);
    }

    @Override public boolean a(int x, int y, int z, int id, int meta) {
      return write(x, y, z, id, meta, true);
    }

    private boolean write(int x, int y, int z, int id, int meta, boolean hasMeta) {
      if (y < 0 || y >= 128 || x < -32000000 || x >= 32000000 || z < -32000000 || z > 32000000)
        return hasMeta ? super.a(x, y, z, id, meta) : super.c(x, y, z, id);
      lm chunk = c(x >> 4, z >> 4);
      int lx = x & 15;
      int lz = z & 15;
      int beforeId = chunk.a(lx, y, lz);
      int beforeMeta = chunk.b(lx, y, lz);
      boolean changed = hasMeta ? super.a(x, y, z, id, meta) : super.c(x, y, z, id);
      int afterId = chunk.a(lx, y, lz);
      int afterMeta = chunk.b(lx, y, lz);
      writeCalls++;
      if (beforeId != afterId || beforeMeta != afterMeta) {
        cellRows.add(x + "," + y + "," + z + "," + beforeId + ":" + beforeMeta + "," + afterId + ":" + afterMeta);
        cellCount++;
      }
      return changed;
    }
  }

  /** Minimal cl stub: only pre-created chunks and empty lm chunks, fixed order. */
  public static final class Stub implements cl {
    World world;
    final LinkedHashMap<Long, lm> chunks = new LinkedHashMap<Long, lm>();
    final LinkedHashMap<Long, Integer> counts = new LinkedHashMap<Long, Integer>();
    final List<String> order = new ArrayList<String>();
    final Map<Long, String> origin = new HashMap<Long, String>();

    static long key(int x, int z) {
      return (((long) x) << 32) ^ (z & 0xffffffffL);
    }

    void preload(int x, int z, lm chunk, String kind) {
      long id = key(x, z);
      if (!chunks.containsKey(id)) {
        chunks.put(id, chunk);
        chunkPreloaded++;
      }
      origin.put(id, kind);
    }

    void resetAccess() {
      order.clear();
      counts.clear();
      for (Long id : chunks.keySet()) {
        if (!"center".equals(origin.get(id))) origin.put(id, "loaded");
      }
    }

    private lm access(int x, int z) {
      chunkReads++;
      long id = key(x, z);
      Integer count = counts.get(id);
      if (count == null) {
        order.add(x + "," + z + "," + (origin.containsKey(id) ? origin.get(id) : "created"));
        counts.put(id, Integer.valueOf(1));
      } else {
        counts.put(id, Integer.valueOf(count.intValue() + 1));
      }
      lm found = chunks.get(id);
      if (found != null) return found;
      found = empty(x, z);
      chunks.put(id, found);
      origin.put(id, "created");
      return found;
    }

    private lm empty(int x, int z) {
      try {
        Constructor<?> ctor = lm.class.getConstructor(fd.class, byte[].class, int.class, int.class);
        lm made = (lm) ctor.newInstance(world, new byte[32768], Integer.valueOf(x), Integer.valueOf(z));
        reflectiveNativeCalls++;
        chunkCreates++;
        return made;
      } catch (Exception error) {
        throw new IllegalStateException("cannot create stub chunk", error);
      }
    }

    public boolean a(int x, int z) {
      access(x, z);
      return chunks.containsKey(key(x, z));
    }

    public lm b(int x, int z) {
      return access(x, z);
    }

    public lm c(int x, int z) {
      return access(x, z);
    }

    public void a(cl provider, int x, int z) {
      throw new IllegalStateException("stub population callback must not be used");
    }

    public boolean a(boolean flag, yb progress) {
      return false;
    }

    public boolean a() {
      return false;
    }

    public boolean b() {
      return false;
    }

    public String c() {
      return "populate-stub";
    }
  }

  static final class Input {
    final String id;
    final long seed;
    final int cx;
    final int cz;
    final String kind;
    final byte[] blocks;
    final byte[] metadata;
    final byte[] height;
    final byte[] biomes;
    final double[] temperature;
    final double[] rainfall;
    final double[] mixing;

    Input(String id, long seed, int cx, int cz, String kind, byte[] blocks, byte[] metadata,
          byte[] height, byte[] biomes, double[] temperature, double[] rainfall, double[] mixing) {
      this.id = id;
      this.seed = seed;
      this.cx = cx;
      this.cz = cz;
      this.kind = kind;
      this.blocks = blocks;
      this.metadata = metadata;
      this.height = height;
      this.biomes = biomes;
      this.temperature = temperature;
      this.rainfall = rainfall;
      this.mixing = mixing;
    }
  }

  static String sha(byte[] value) throws Exception {
    return hex(MessageDigest.getInstance("SHA-256").digest(value));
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

  static byte[] unhex(String value) throws IOException {
    if ((value.length() & 1) != 0) throw new IOException("odd hex length");
    byte[] out = new byte[value.length() / 2];
    for (int i = 0; i < out.length; i++) {
      int high = Character.digit(value.charAt(i * 2), 16);
      int low = Character.digit(value.charAt(i * 2 + 1), 16);
      if (high < 0 || low < 0) throw new IOException("non-lowercase hex");
      out[i] = (byte) ((high << 4) | low);
    }
    return out;
  }

  static double[] doubles(String value) throws IOException {
    byte[] raw = unhex(value);
    if (raw.length % 8 != 0) throw new IOException("raw f64 array length");
    double[] out = new double[raw.length / 8];
    for (int i = 0; i < out.length; i++) {
      long bits = 0;
      for (int j = 0; j < 8; j++) bits = (bits << 8) | (raw[i * 8 + j] & 255L);
      out[i] = Double.longBitsToDouble(bits);
    }
    return out;
  }

  static String bits(double value) {
    return String.format("%016x", Long.valueOf(Double.doubleToRawLongBits(value)));
  }

  static String bits(float value) {
    return String.format("%08x", Integer.valueOf(Float.floatToRawIntBits(value)));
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

  static byte[] jarEntry(String name) throws IOException {
    JarFile jar = new JarFile(jarPath.toFile());
    try {
      JarEntry entry = jar.getJarEntry(name + ".class");
      if (entry == null) throw new IOException("missing native class: " + name);
      InputStream stream = jar.getInputStream(entry);
      try {
        return readAll(stream);
      } finally {
        stream.close();
      }
    } finally {
      jar.close();
    }
  }

  static ProtectionDomain jarDomain(ClassLoader loader) throws Exception {
    CodeSource source = new CodeSource(jarPath.toUri().toURL(), (java.security.cert.Certificate[]) null);
    return new ProtectionDomain(source, null, loader, null);
  }

  static boolean isShadow(String name) {
    return SHADOW.contains(name);
  }

  static boolean isProvider(String name) {
    return PROVIDERS.contains(name);
  }

  /** Child-first loader: shadow pg subclasses and define yf/jd from verified JAR bytes. */
  static final class ShadowLoader extends ClassLoader {
    ShadowLoader(ClassLoader parent) {
      super(parent);
    }

    @Override protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
      synchronized (getClassLoadingLock(name)) {
        Class<?> found = findLoadedClass(name);
        if (found == null && isShadow(name)) {
          InputStream stream = PopulateOracle.class.getResourceAsStream("/" + name + ".class");
          if (stream == null) throw new ClassNotFoundException("shadow class bytes missing: " + name);
          try {
            byte[] bytes = readAll(stream);
            found = defineClass(name, bytes, 0, bytes.length);
          } catch (IOException error) {
            throw new ClassNotFoundException("shadow class unreadable: " + name, error);
          } finally {
            try {
              stream.close();
            } catch (IOException ignored) {
              // nothing to do
            }
          }
        } else if (found == null && isProvider(name)) {
          try {
            byte[] bytes = jarEntry(name);
            found = defineClass(name, bytes, 0, bytes.length, jarDomain(this));
          } catch (Exception error) {
            throw new ClassNotFoundException("cannot define native provider: " + name, error);
          }
        }
        if (found != null) {
          if (resolve) resolveClass(found);
          return found;
        }
        return super.loadClass(name, resolve);
      }
    }
  }

  /** Defines the untouched native feature classes from JAR bytes with a JAR code source. */
  static final class RealLoader extends ClassLoader {
    RealLoader(ClassLoader parent) {
      super(parent);
    }

    @Override protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
      synchronized (getClassLoadingLock(name)) {
        Class<?> found = findLoadedClass(name);
        if (found == null && isShadow(name)) {
          try {
            byte[] bytes = jarEntry(name);
            found = defineClass(name, bytes, 0, bytes.length, jarDomain(this));
          } catch (Exception error) {
            throw new ClassNotFoundException("cannot define native feature: " + name, error);
          }
        }
        if (found != null) {
          if (resolve) resolveClass(found);
          return found;
        }
        return super.loadClass(name, resolve);
      }
    }
  }

  static void guard() throws Exception {
    if (!sha(Files.readAllBytes(jarPath)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    URL jarUrl = jarPath.toUri().toURL();
    for (String[] item : CLASSES) {
      String name = item[0];
      byte[] bytes = jarEntry(name);
      if (!sha(bytes).equals(item[1])) throw new IOException("native class SHA differs: " + name);
      Class<?> type;
      if (isProvider(name)) type = shadowLoader.loadClass(name);
      else if (isShadow(name)) type = realLoader.loadClass(name);
      else type = Class.forName(name);
      URL source = type.getProtectionDomain().getCodeSource().getLocation();
      if (!source.toURI().equals(jarUrl.toURI()))
        throw new IOException("class not loaded from pinned client JAR: " + name);
    }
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

  static Object construct(Class<?> type, Class<?>[] params, Object... args) throws Exception {
    Constructor<?> ctor = type.getConstructor(params);
    reflectiveNativeCalls++;
    return ctor.newInstance(args);
  }

  static Object call(Class<?> type, Object target, String name, Class<?>[] params, Object... args) throws Exception {
    Method method = type.getMethod(name, params);
    if (method.getDeclaringClass() != type) throw new IOException("unexpected declaring class for " + name);
    reflectiveNativeCalls++;
    return method.invoke(target, args);
  }

  static List<Input> parse(byte[] bytes) throws Exception {
    if (bytes.length == 0 || bytes.length > MAX_INPUT || bytes[bytes.length - 1] != '\n')
      throw new IOException("input must be nonempty, <=8MiB and LF terminated");
    for (byte value : bytes) {
      if ((value & 0x80) != 0 || value == '\r') throw new IOException("input must be ASCII with LF endings");
    }
    String text = new String(bytes, StandardCharsets.US_ASCII);
    String[] lines = text.substring(0, text.length() - 1).split("\\n", -1);
    if (lines.length > MAX_ROWS) throw new IOException("row limit 100000 exceeded");
    List<Input> cases = new ArrayList<Input>(lines.length);
    Set<String> ids = new HashSet<String>();
    for (int i = 0; i < lines.length; i++) {
      String[] parts = lines[i].split("\\t", -1);
      if (parts.length != 12 || parts[0].length() == 0 || parts[0].length() > 96
          || !parts[0].matches("[A-Za-z0-9_.:-]{1,96}") || !ids.add(parts[0]))
        throw new IOException("line " + (i + 1) + ": invalid/duplicate id or wrong column count");
      if (!parts[4].equals("normal") && !parts[4].equals("hell"))
        throw new IOException("line " + (i + 1) + ": kind must be normal or hell");
      byte[] blocks = unhex(parts[5]);
      byte[] metadata = unhex(parts[6]);
      byte[] height = unhex(parts[7]);
      byte[] biomes = unhex(parts[8]);
      if (blocks.length != 32768 || metadata.length != 16384 || height.length != 256 || biomes.length != 256)
        throw new IOException("line " + (i + 1) + ": base chunk array length");
      double[] temperature = doubles(parts[9]);
      double[] rainfall = doubles(parts[10]);
      double[] mixing = doubles(parts[11]);
      if (temperature.length != 256 || rainfall.length != 256 || mixing.length != 256)
        throw new IOException("line " + (i + 1) + ": climate array length");
      cases.add(new Input(parts[0], signed(parts[1], Long.MIN_VALUE, Long.MAX_VALUE),
          (int) signed(parts[2], Integer.MIN_VALUE, Integer.MAX_VALUE),
          (int) signed(parts[3], Integer.MIN_VALUE, Integer.MAX_VALUE), parts[4],
          blocks, metadata, height, biomes, temperature, rainfall, mixing));
    }
    return cases;
  }

  static List<Input> parseBase(byte[] bytes) throws Exception {
    if (bytes.length == 0 || bytes.length > MAX_INPUT || bytes[bytes.length - 1] != '\n')
      throw new IOException("base input must be nonempty, <=8MiB and LF terminated");
    for (byte value : bytes) {
      if ((value & 0x80) != 0 || value == '\r') throw new IOException("base input must be ASCII with LF endings");
    }
    String text = new String(bytes, StandardCharsets.US_ASCII);
    String[] lines = text.substring(0, text.length() - 1).split("\\n", -1);
    if (lines.length > MAX_ROWS) throw new IOException("row limit 100000 exceeded");
    List<Input> cases = new ArrayList<Input>(lines.length);
    Set<String> ids = new HashSet<String>();
    for (int i = 0; i < lines.length; i++) {
      String[] parts = lines[i].split("\t", -1);
      if (parts.length != 5 || parts[0].length() == 0 || parts[0].length() > 96
          || !parts[0].matches("[A-Za-z0-9_.:-]{1,96}") || !ids.add(parts[0]))
        throw new IOException("line " + (i + 1) + ": invalid/duplicate id or wrong column count");
      if (!parts[4].equals("normal") && !parts[4].equals("hell"))
        throw new IOException("line " + (i + 1) + ": kind must be normal or hell");
      cases.add(new Input(parts[0], signed(parts[1], Long.MIN_VALUE, Long.MAX_VALUE),
          (int) signed(parts[2], Integer.MIN_VALUE, Integer.MAX_VALUE),
          (int) signed(parts[3], Integer.MIN_VALUE, Integer.MAX_VALUE), parts[4],
          null, null, null, null, null, null, null));
    }
    return cases;
  }

  static String baseRow(Input item) throws Exception {
    Base base = computeBase(item);
    StringBuilder out = new StringBuilder();
    out.append(item.id).append('\t').append(item.seed).append('\t').append(item.cx)
        .append('\t').append(item.cz).append('\t').append(item.kind)
        .append('\t').append(hex(base.blocks))
        .append('\t').append(hex(base.metadata))
        .append('\t').append(hex(base.height))
        .append('\t').append(hex(base.biomes)).append('\t');
    for (double[] values : new double[][]{base.temperature, base.rainfall, base.mixing}) {
      for (double value : values) out.append(bits(value));
      out.append('\t');
    }
    out.setLength(out.length() - 1);
    return out.append('\n').toString();
  }

  static long signed(String value, long min, long max) throws IOException {
    if (!value.matches("0|-?[1-9][0-9]*")) throw new IOException("noncanonical signed decimal: " + value);
    try {
      long result = Long.parseLong(value);
      if (result < min || result > max) throw new IOException("integer outside allowed range: " + value);
      return result;
    } catch (NumberFormatException failure) {
      throw new IOException("integer outside allowed range: " + value, failure);
    }
  }

  static Object syntheticWorld() throws Exception {
    Field unsafeField = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
    unsafeField.setAccessible(true);
    Object unsafe = unsafeField.get(null);
    Method allocate = unsafe.getClass().getMethod("allocateInstance", Class.class);
    return allocate.invoke(unsafe, World.class);
  }

  static void prepareWorld(World world, long seed) throws Exception {
    world.selectedSeed = seed;
    Class<?> xaClass = Class.forName("xa");
    int dimension = 0;
    Object provider = call(xaClass, null, "a", new Class<?>[]{int.class}, Integer.valueOf(dimension));
    if (!provider.getClass().getName().equals("rh"))
      throw new IOException("xa.a(0) did not return the overworld provider");
    set(world, "t", provider);
    set(provider, "a", world);
    set(world, "x", construct(Class.forName("ei"), new Class<?>[]{long.class, String.class},
        Long.valueOf(seed), "memory"));
    Field[] fields = fd.class.getDeclaredFields();
    for (Field source : fields) {
      Class<?> type = source.getType();
      Object value = null;
      if (type == List.class || type == ArrayList.class) value = new ArrayList<Object>();
      else if (type == Set.class || type == HashSet.class) value = new HashSet<Object>();
      else if (type == TreeSet.class) value = new TreeSet<Object>();
      else if (type == Map.class || type == HashMap.class) value = new HashMap<Object, Object>();
      else if (type == Random.class) value = new Random(42L);
      if (value != null) set(world, source.getName(), value);
    }
  }

  static void prepareHellWorld(World world, long seed) throws Exception {
    prepareWorld(world, seed);
    Class<?> xaClass = Class.forName("xa");
    Object provider = call(xaClass, null, "a", new Class<?>[]{int.class}, Integer.valueOf(-1));
    if (!provider.getClass().getName().equals("wd"))
      throw new IOException("xa.a(-1) did not return the hell provider");
    set(world, "t", provider);
    set(provider, "a", world);
  }

  static int[] biomeIds(Object biomes, Class<?> kdClass) throws Exception {
    int[] out = new int[256];
    Field id = field(kdClass, "r");
    for (int i = 0; i < 256; i++) out[i] = ((Integer) id.get(Array.get(biomes, i))).intValue();
    return out;
  }

  static void requireEqual(byte[] expected, byte[] actual, String label) throws IOException {
    if (!java.util.Arrays.equals(expected, actual)) throw new IOException("input base " + label + " differs from native generation");
  }

  static void requireEqual(double[] expected, double[] actual, String label) throws IOException {
    boolean same = expected.length == actual.length;
    for (int i = 0; same && i < expected.length; i++)
      same = Double.doubleToRawLongBits(expected[i]) == Double.doubleToRawLongBits(actual[i]);
    if (!same) throw new IOException("input base " + label + " differs from native generation");
  }

  static final class Base {
    World world;
    Object provider;
    xv manager;
    Stub stub;
    lm chunk;
    Class<?> providerClass;
    String providerName;
    byte[] blocks;
    byte[] metadata;
    byte[] height;
    byte[] biomes;
    double[] temperature;
    double[] rainfall;
    double[] mixing;
  }

  static Base computeBase(Input item) throws Exception {
    Base base = new Base();
    World world = (World) syntheticWorld();
    if (item.kind.equals("normal")) prepareWorld(world, item.seed);
    else prepareHellWorld(world, item.seed);
    base.world = world;

    Class<?> xvClass = Class.forName("xv");
    Class<?> kdClass = Class.forName("kd");
    Class<?> kdArrayClass = Array.newInstance(kdClass, 0).getClass();
    Class<?> lmClass = Class.forName("lm");
    Class<?> fvClass = Class.forName("fv");
    Class<?> clClass = Class.forName("cl");
    String providerName = item.kind.equals("normal") ? "yf" : "jd";
    Class<?> providerClass = shadowLoader.loadClass(providerName);
    base.providerName = providerName;
    base.providerClass = providerClass;

    Stub stub = new Stub();
    stub.world = world;
    base.stub = stub;
    set(world, "v", stub);

    xv manager = (xv) construct(xvClass, new Class<?>[]{fd.class}, world);
    managerConstructors++;
    base.manager = manager;
    world.managerOverride = manager;
    Object worldType = get(world, "t");
    set(worldType, "b", manager);

    Object provider = construct(providerClass, new Class<?>[]{fd.class, long.class},
        world, Long.valueOf(item.seed));
    base.provider = provider;
    if (providerName.equals("yf")) yfConstructors++;
    else jdConstructors++;

    int blockX = item.cx * 16;
    int blockZ = item.cz * 16;
    Object biomes = Array.newInstance(kdClass, 256);
    call(xvClass, manager, "a", new Class<?>[]{kdArrayClass, int.class, int.class, int.class, int.class},
        biomes, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16), Integer.valueOf(16));
    double[] climate = (double[]) call(xvClass, manager, "a",
        new Class<?>[]{double[].class, int.class, int.class, int.class, int.class},
        null, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16), Integer.valueOf(16));

    Random providerRandom = (Random) get(provider, "j");
    providerRandom.setSeed(item.cx * 341873128712L + item.cz * 132897987541L);

    byte[] blocks = new byte[32768];
    call(providerClass, provider, "a",
        new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass, double[].class},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes, climate);
    baseTerrainCalls++;
    call(providerClass, provider, "a", new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes);
    baseSurfaceCalls++;
    Object caves = get(provider, "u");
    call(fvClass, caves, "a", new Class<?>[]{clClass, fd.class, int.class, int.class, byte[].class},
        stub, world, Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks);
    baseCaveCalls++;

    lm chunk = (lm) construct(lmClass, new Class<?>[]{fd.class, byte[].class, int.class, int.class},
        world, blocks, Integer.valueOf(item.cx), Integer.valueOf(item.cz));
    stub.preload(item.cx, item.cz, chunk, "center");
    call(lmClass, chunk, "c", new Class<?>[]{});
    baseHeightmapCalls++;
    base.chunk = chunk;
    base.blocks = chunk.b;
    base.metadata = (byte[]) get(get(chunk, "e"), "a");
    base.height = (byte[]) get(chunk, "h");
    int[] baseBiomes = biomeIds(biomes, kdClass);
    byte[] biomeBytes = new byte[256];
    for (int i = 0; i < 256; i++) biomeBytes[i] = (byte) baseBiomes[i];
    base.biomes = biomeBytes;
    base.temperature = (double[]) get(manager, "a");
    base.rainfall = (double[]) get(manager, "b");
    base.mixing = (double[]) get(manager, "c");
    return base;
  }

  static void requireBaseMatches(Input item, Base base) throws IOException {
    requireEqual(item.blocks, base.blocks, "blocks");
    requireEqual(item.metadata, base.metadata, "metadata");
    requireEqual(item.height, base.height, "height");
    requireEqual(item.biomes, base.biomes, "biomes");
    requireEqual(item.temperature, base.temperature, "temperature");
    requireEqual(item.rainfall, base.rainfall, "rainfall");
    requireEqual(item.mixing, base.mixing, "mixing");
  }

  static String capture(Input item) throws Exception {
    Base generated = computeBase(item);
    requireBaseMatches(item, generated);
    World world = generated.world;
    Stub stub = generated.stub;
    lm base = generated.chunk;
    byte[] baseBlocks = generated.blocks;
    byte[] baseMetadata = generated.metadata;
    byte[] baseHeight = generated.height;
    String baseBlocksSha = sha(baseBlocks);
    String baseMetadataSha = sha(baseMetadata);
    String baseHeightSha = sha(baseHeight);

    stub.preload(item.cx + 1, item.cz, emptyChunk(world, item.cx + 1, item.cz), "loaded");
    stub.preload(item.cx, item.cz + 1, emptyChunk(world, item.cx, item.cz + 1), "loaded");
    stub.resetAccess();
    Object provider = generated.provider;
    Class<?> providerClass = generated.providerClass;
    Class<?> clClass = Class.forName("cl");

    featureSeq = 0;
    rngIndex = 0;
    cellSeq = 0;
    rngRows = new ArrayList<String>();
    callerIds = new LinkedHashMap<String, Integer>();
    cellRows = new ArrayList<String>();
    featureRows = new ArrayList<String>();
    pendingClass = null;
    traced = new Traced();
    set(provider, "j", traced);

    Map<Long, List<String>> markersBefore = markers(stub);
    call(providerClass, provider, "a", new Class<?>[]{clClass, int.class, int.class},
        stub, Integer.valueOf(item.cx), Integer.valueOf(item.cz));
    populationCalls++;
    Map<Long, List<String>> markersAfter = markers(stub);

    if (get(world, "v") != stub) throw new IOException("fd.v was replaced during population");
    if (worldConstructors != 0 || syntheticFdCtorCalls != 0 || saveApiCalls != 0)
      throw new IOException("forbidden native constructor or save access");

    StringBuilder out = new StringBuilder();
    out.append("case\t").append(item.id).append('\t').append(item.seed)
        .append('\t').append(item.cx).append('\t').append(item.cz)
        .append('\t').append(item.kind).append('\n');
    out.append("base\t").append(item.id)
        .append('\t').append(baseBlocksSha)
        .append('\t').append(baseMetadataSha)
        .append('\t').append(baseHeightSha).append('\n');
    long seq = 0;
    for (String row : stub.order) {
      String[] parts = row.split(",");
      long id = Stub.key(Integer.parseInt(parts[0]), Integer.parseInt(parts[1]));
      out.append("neighbor\t").append(item.id).append('\t').append(seq++)
          .append('\t').append(Integer.parseInt(parts[0]) - item.cx)
          .append('\t').append(Integer.parseInt(parts[1]) - item.cz)
          .append('\t').append(parts[2]).append('\t').append(stub.counts.get(Long.valueOf(id))).append('\n');
    }
    for (String row : featureRows) out.append("feature\t").append(item.id).append('\t').append(row).append('\n');
    out.append("callers\t").append(item.id).append('\t').append(callerIds.size());
    for (String name : callerIds.keySet()) out.append('\t').append(name);
    out.append('\n');
    appendGrouped(out, "rng", item.id, rngRows, 16);
    appendGrouped(out, "cell", item.id, cellRows, 8);
    markerCount += appendMarkers(out, item.id, markersBefore, markersAfter);
    byte[] finalBlocks = base.b;
    byte[] finalMetadata = (byte[]) get(get(base, "e"), "a");
    byte[] finalHeight = (byte[]) get(base, "h");
    ByteArrayOutputStream combined = new ByteArrayOutputStream();
    combined.write(finalBlocks);
    combined.write(finalMetadata);
    combined.write(finalHeight);
    out.append("chunk_sha256\t").append(item.id)
        .append('\t').append(sha(finalBlocks))
        .append('\t').append(sha(finalMetadata))
        .append('\t').append(sha(finalHeight))
        .append('\t').append(sha(combined.toByteArray())).append('\n');
    return out.toString();
  }

  static lm emptyChunk(World world, int x, int z) throws Exception {
    Class<?> lmClass = Class.forName("lm");
    lm made = (lm) construct(lmClass, new Class<?>[]{fd.class, byte[].class, int.class, int.class},
        world, new byte[32768], Integer.valueOf(x), Integer.valueOf(z));
    chunkCreates++;
    return made;
  }

  static Map<Long, List<String>> markers(Stub stub) throws Exception {
    Map<Long, List<String>> out = new LinkedHashMap<Long, List<String>>();
    for (Map.Entry<Long, lm> entry : stub.chunks.entrySet()) {
      List<String> found = new ArrayList<String>();
      lm chunk = entry.getValue();
      Object tiles = get(chunk, "l");
      if (tiles instanceof Map) {
        for (Object value : ((Map<?, ?>) tiles).values()) {
          if (value == null) continue;
          int x = ((Integer) get(value, "e")).intValue();
          int y = ((Integer) get(value, "f")).intValue();
          int z = ((Integer) get(value, "g")).intValue();
          found.add("tile\t" + value.getClass().getName() + "\t" + x + "\t" + y + "\t" + z);
        }
      }
      Object[] lists = (Object[]) get(chunk, "m");
      if (lists != null) {
        for (Object list : lists) {
          if (!(list instanceof List)) continue;
          for (Object entity : (List<?>) list) {
            if (entity == null) continue;
            double x = ((Double) get(entity, "aJ")).doubleValue();
            double y = ((Double) get(entity, "aK")).doubleValue();
            double z = ((Double) get(entity, "aL")).doubleValue();
            found.add("entity\t" + entity.getClass().getName() + "\t" + bits(x) + "\t" + bits(y) + "\t" + bits(z));
          }
        }
      }
      java.util.Collections.sort(found);
      out.put(entry.getKey(), found);
    }
    return out;
  }

  static int appendMarkers(StringBuilder out, String id, Map<Long, List<String>> before,
                           Map<Long, List<String>> after) {
    List<String> added = new ArrayList<String>();
    for (Map.Entry<Long, List<String>> entry : after.entrySet()) {
      List<String> old = before.get(entry.getKey());
      for (String marker : entry.getValue()) {
        if (old == null || !old.contains(marker)) added.add(marker);
      }
    }
    java.util.Collections.sort(added);
    int seq = 0;
    for (String marker : added) out.append("marker\t").append(id).append('\t').append(seq++).append('\t').append(marker).append('\n');
    return added.size();
  }

  static void appendGrouped(StringBuilder out, String label, String id, List<String> rows, int group) {
    for (int start = 0; start < rows.size(); start += group) {
      out.append(label).append('\t').append(id).append('\t').append(start);
      int end = Math.min(rows.size(), start + group);
      for (int i = start; i < end; i++) out.append('\t').append(rows.get(i));
      out.append('\n');
    }
  }

  // ---- feature interception hooks (called from shadow pg subclasses) ----

  public static Object newReal(String name, Class<?>[] params, Object... args) {
    try {
      Class<?> type = realLoader.loadClass(name);
      Constructor<?> ctor = type.getConstructor(params);
      reflectiveNativeCalls++;
      return ctor.newInstance(args);
    } catch (Exception error) {
      throw new IllegalStateException("cannot construct native feature " + name, error);
    }
  }

  public static void featureConstruct(String name, Object... args) {
    pendingClass = name;
    ctorArgs = new StringBuilder();
    for (int i = 0; i < args.length; i++) {
      if (i > 0) ctorArgs.append(',');
      ctorArgs.append(args[i]);
    }
  }

  public static void featureAttempt(String name, int x, int y, int z) {
    if (pendingClass == null || !pendingClass.equals(name))
      throw new IllegalStateException("feature attempt without matching constructor: " + name);
    pendingX = x;
    pendingY = y;
    pendingZ = z;
  }

  public static boolean callReal(Object real, fd world, Random random, int x, int y, int z) {
    try {
      Method method = real.getClass().getMethod("a", fd.class, Random.class, int.class, int.class, int.class);
      reflectiveNativeCalls++;
      return ((Boolean) method.invoke(real, world, random, Integer.valueOf(x), Integer.valueOf(y), Integer.valueOf(z))).booleanValue();
    } catch (Exception error) {
      throw new IllegalStateException("native feature call failed", error);
    }
  }

  public static void featureResult(boolean success) {
    String name = pendingClass;
    featureAttempts++;
    if (success) featureSuccesses++;
    Integer count = featureCounts.get(name);
    featureCounts.put(name, Integer.valueOf(count == null ? 1 : count.intValue() + 1));
    featureRows.add(featureSeq++ + "\t" + name + "\t" + ctorArgs + "\t" + pendingX + "\t" + pendingY
        + "\t" + pendingZ + "\t" + (success ? "1" : "0"));
    pendingClass = null;
    ctorArgs = null;
  }

  /** Traced java.util.Random: every public draw with caller and running index. */
  public static final class Traced extends Random {
    private static final long serialVersionUID = 1L;

    static String caller() {
      for (StackTraceElement element : new Throwable().getStackTrace()) {
        String name = element.getClassName();
        if (name.equals("java.util.Random") || name.startsWith("PopulateOracle")
            || name.equals("java.lang.Thread")) continue;
        return name;
      }
      return "?";
    }

    void record(String kind, int bound, String value) {
      String name = caller();
      Integer index = callerIds.get(name);
      if (index == null) {
        index = Integer.valueOf(callerIds.size());
        callerIds.put(name, index);
      }
      rngRows.add(kind + ":" + (bound < 0 ? "-" : Integer.toString(bound)) + ":" + value + ":" + index);
      rngIndex++;
      rngDraws++;
    }

    @Override public int nextInt() {
      int value = super.nextInt();
      record("I", -1, Integer.toString(value));
      return value;
    }

    @Override public int nextInt(int bound) {
      int value = super.nextInt(bound);
      record("B", bound, Integer.toString(value));
      return value;
    }

    @Override public long nextLong() {
      long value = super.nextLong();
      record("L", -1, Long.toString(value));
      return value;
    }

    @Override public double nextDouble() {
      double value = super.nextDouble();
      record("D", -1, bits(value));
      return value;
    }

    @Override public float nextFloat() {
      float value = super.nextFloat();
      record("F", -1, bits(value));
      return value;
    }

    @Override public boolean nextBoolean() {
      boolean value = super.nextBoolean();
      record("Z", -1, value ? "1" : "0");
      return value;
    }
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      boolean baseMode = args.length == 2 && args[0].equals("--base");
      if (!baseMode && args.length != 1) throw new IllegalArgumentException("PopulateOracle [--base] CLIENT_JAR");
      jarPath = realPath(args[baseMode ? 1 : 0]);
      byte[] inputBytes = readAll(System.in);
      List<Input> cases = baseMode ? parseBase(inputBytes) : parse(inputBytes);
      System.setOut(quiet);
      shadowLoader = new ShadowLoader(PopulateOracle.class.getClassLoader());
      realLoader = new RealLoader(PopulateOracle.class.getClassLoader());
      guard();
      Class.forName("uu");
      Class.forName("gk");
      StringBuilder output = new StringBuilder();
      if (baseMode) {
        for (Input item : cases) output.append(baseRow(item));
      } else {
        for (Input item : cases) output.append(capture(item));
      }
      System.setOut(originalOut);

      String text = baseMode ? output.toString() : "populate-tsv\t1\n" + output.toString();
      byte[] outputBytes = text.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(text);
      originalOut.flush();
      if (baseMode) {
        String codeSource = Class.forName("xv").getProtectionDomain().getCodeSource().getLocation().toURI().toASCIIString();
        System.err.println("POPULATE_BASE_AUDIT\t1\tjar=" + JAR_SHA + "\tcode_source=" + codeSource
            + "\tworld_constructors=" + worldConstructors + "\tsave_access=false\tcase_count=" + cases.size()
            + "\toutput_sha256=" + sha(outputBytes));
        System.err.flush();
        return;
      }

      StringBuilder hashes = new StringBuilder();
      for (String[] item : CLASSES) hashes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("xv").getProtectionDomain().getCodeSource().getLocation().toURI().toASCIIString();
      StringBuilder counts = new StringBuilder();
      for (Map.Entry<String, Integer> entry : featureCounts.entrySet())
        counts.append(entry.getKey()).append(':').append(entry.getValue()).append(',');
      StringBuilder audit = new StringBuilder();
      audit.append("POPULATE_NATIVE_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tcode_source=").append(codeSource);
      audit.append("\tclasses=").append(hashes);
      audit.append("\tshadow_classes=");
      for (String name : FEATURES) audit.append(name).append(',');
      audit.append("\tworld_constructors=").append(worldConstructors);
      audit.append("\tsynthetic_fd_ctor_calls=").append(syntheticFdCtorCalls);
      audit.append("\tsave_access=false\tsave_api_calls=").append(saveApiCalls);
      audit.append("\tcase_count=").append(cases.size());
      audit.append("\tchunk_reads=").append(chunkReads);
      audit.append("\tchunk_creates=").append(chunkCreates);
      audit.append("\tchunk_preloaded=").append(chunkPreloaded);
      audit.append("\tblock_reads=").append(blockReads);
      audit.append("\twrite_calls=").append(writeCalls);
      audit.append("\tfeature_attempts=").append(featureAttempts);
      audit.append("\tfeature_successes=").append(featureSuccesses);
      audit.append("\tfeature_counts=").append(counts);
      audit.append("\trng_draws=").append(rngDraws);
      audit.append("\tcells=").append(cellCount);
      audit.append("\tmarkers=").append(markerCount);
      audit.append("\tyf_constructors=").append(yfConstructors);
      audit.append("\tjd_constructors=").append(jdConstructors);
      audit.append("\txv_constructors=").append(managerConstructors);
      audit.append("\tseed_reads=").append(seedReads);
      audit.append("\tfd_a_reads=").append(worldACalls);
      audit.append("\tbase_terrain_calls=").append(baseTerrainCalls);
      audit.append("\tbase_surface_calls=").append(baseSurfaceCalls);
      audit.append("\tbase_cave_calls=").append(baseCaveCalls);
      audit.append("\tbase_heightmap_calls=").append(baseHeightmapCalls);
      audit.append("\tpopulation_calls=").append(populationCalls);
      audit.append("\treflective_native_calls=").append(reflectiveNativeCalls);
      audit.append("\toutput_sha256=").append(sha(outputBytes));
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(sha(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      System.err.println(audit.toString());
      System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
