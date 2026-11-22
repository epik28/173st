import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.TreeSet;

/**
 * WORLDGEN-001 native oracle. Every terrain/climate call is made on classes loaded
 * from the pinned Beta 1.7.3 client JAR, through reflection. No noise formula is
 * ported here and no saved world is read. Java 8 source/API level only.
 */
public final class WorldGenOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_ROWS = 100000;

  /** Class bytes pinned from the original JAR (superset of the card's required list). */
  static final String[][] CLASSES = {
    {"cl", "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343"},
    {"xa", "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa"},
    {"rh", "b29262494d6c942c3f2484eccfeb3db6e5703c348bb999b6fb8b0667fa56cbda"},
    {"ay", "07b496f27b0231b2aeca007c4574b39e7351e6d4b3c505126265aa78b9eed832"},
    {"wd", "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651"},
    {"xv", "2d6974e40ffc09c47b58ae1149dd9587513aa97dd89f569640b13603836901ee"},
    {"uf", "d7080a62cd84667b9e28144358610e1b52b7b711d8882bd2f0ec2cf56b741120"},
    {"ug", "adab55a06a568cceb557065fc17be32b785905802efcd7017315b432b4c78a67"},
    {"am", "598c2c0bf2d65819654027ca86b47e767fb670b355ae289fee870626c5eee3b3"},
    {"cc", "4afe34917c5eaca33e8bd27fecf5c038d648b24557218f9393de620973d9fc6e"},
    {"kd", "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f"},
    {"fv", "5e46a619ad7f9d97c12872f30b2276cc7318b3b1ef5ef96104e5de504b3495e7"},
    {"sq", "62ffa8522908e946945b49bed4a24cd303536164422f2fc5e1fcc89b298b2fff"},
    {"lm", "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2"},
    {"yf", "ede41bec219b91a4b06e8e8e5243f31a828abadf51ea7fc3ff32d20aecc527b7"},
    {"jd", "99bbb2da44c6be8671b980e4cd52ae641a0bed85b92efa5b5872c60adb6a340b"},
    {"ei", "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef"},
    {"wi", "ef5df5cdcd5ba63d8802f5bc539c8e164681eb173ef74586c369ae483415bb50"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"in", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"},
    {"eb", "da8164fc071e412e751668ffa0f79a42bcbb24d2c475e9cf34a7c7f4bae04176"},
    {"wt", "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9"}
  };

  static int worldConstructors, syntheticFdCtorCalls, saveApiCalls;
  static int seedReads, worldACalls, managerConstructors, providerConstructors;
  static int chunkSeedResets, climateBiomeCalls, climateNoiseCalls;
  static int terrainPasses, surfacePasses, caveCalls, heightmapCalls;
  static int stubChunkReads, stubChunkCreates, stubOtherCalls, reflectiveNativeCalls;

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
  }

  /** Minimal cl stub. Never the yf generator: that would recurse through lm.c(). */
  public static final class Stub implements cl {
    World world;
    final Map<Long, lm> chunks = new HashMap<Long, lm>();

    static long key(int x, int z) {
      return (((long) x) << 32) ^ (z & 0xffffffffL);
    }

    public boolean a(int x, int z) {
      stubChunkReads++;
      return chunks.containsKey(key(x, z));
    }

    public lm b(int x, int z) {
      stubChunkReads++;
      return create(x, z);
    }

    public lm c(int x, int z) {
      stubChunkReads++;
      return create(x, z);
    }

    private lm create(int x, int z) {
      long id = key(x, z);
      lm found = chunks.get(id);
      if (found != null) return found;
      try {
        Constructor<?> ctor = lm.class.getConstructor(fd.class, byte[].class, int.class, int.class);
        lm made = (lm) ctor.newInstance(world, new byte[32768], Integer.valueOf(x), Integer.valueOf(z));
        reflectiveNativeCalls++;
        stubChunkCreates++;
        chunks.put(id, made);
        return made;
      } catch (Exception error) {
        throw new IllegalStateException("cannot create stub chunk", error);
      }
    }

    public void a(cl provider, int x, int z) {
      stubOtherCalls++;
    }

    public boolean a(boolean flag, yb progress) {
      stubOtherCalls++;
      return false;
    }

    public boolean a() {
      stubOtherCalls++;
      return false;
    }

    public boolean b() {
      stubOtherCalls++;
      return false;
    }

    public String c() {
      stubOtherCalls++;
      return "worldgen-stub";
    }
  }

  static final class Input {
    final String id;
    final long seed;
    final int cx;
    final int cz;

    Input(String id, long seed, int cx, int cz) {
      this.id = id;
      this.seed = seed;
      this.cx = cx;
      this.cz = cz;
    }
  }

  static final class Capture {
    final String id;
    final String[] names;
    final String[][] values;
    final byte[][] raw;
    final String[] biomeNames;
    final String sha;

    Capture(String id, String[] names, String[][] values, byte[][] raw, String[] biomeNames, String sha) {
      this.id = id;
      this.names = names;
      this.values = values;
      this.raw = raw;
      this.biomeNames = biomeNames;
      this.sha = sha;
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

  static byte[] bitsBytes(double[] values) {
    byte[] out = new byte[values.length * 8];
    for (int i = 0; i < values.length; i++) {
      long bits = Double.doubleToRawLongBits(values[i]);
      for (int shift = 56; shift >= 0; shift -= 8) out[i * 8 + (56 - shift) / 8] = (byte) (bits >>> shift);
    }
    return out;
  }

  static String bitsHexOnly(double[] values) {
    StringBuilder text = new StringBuilder(values.length * 16);
    char[] digits = "0123456789abcdef".toCharArray();
    for (double value : values) {
      long bits = Double.doubleToRawLongBits(value);
      for (int shift = 56; shift >= 0; shift -= 8) {
        int b = (int) ((bits >>> shift) & 255L);
        text.append(digits[b >>> 4]).append(digits[b & 15]);
      }
    }
    return text.toString();
  }

  static Path realPath(String value) throws Exception {
    return Paths.get(value).toRealPath();
  }

  static void requireJar(Class<?> type, Path jar) throws Exception {
    Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned client JAR: " + type.getName());
  }

  static void guard(Path jar) throws Exception {
    if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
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
      if (!Class.forName(item[0]).getProtectionDomain().getCodeSource().getLocation().toURI()
          .equals(Class.forName("xv").getProtectionDomain().getCodeSource().getLocation().toURI()))
        throw new IOException("native classes do not share one code source: " + item[0]);
    }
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
      if (parts.length != 4 || parts[0].length() == 0 || parts[0].length() > 96
          || !parts[0].matches("[A-Za-z0-9_.:-]{1,96}") || !ids.add(parts[0]))
        throw new IOException("line " + (i + 1) + ": invalid/duplicate id or wrong column count");
      cases.add(new Input(parts[0], signed(parts[1], Long.MIN_VALUE, Long.MAX_VALUE),
          (int) signed(parts[2], Integer.MIN_VALUE, Integer.MAX_VALUE),
          (int) signed(parts[3], Integer.MIN_VALUE, Integer.MAX_VALUE)));
    }
    return cases;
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

  static void prepareWorld(World world) throws Exception {
    Class<?> xaClass = Class.forName("xa");
    Object normal = call(xaClass, null, "a", new Class<?>[]{int.class}, Integer.valueOf(0));
    if (normal.getClass().getName().equals("ay") || normal.getClass().getName().equals("wd"))
      throw new IOException("xa.a(0) did not return the normal world type");
    set(world, "t", normal);
    set(normal, "a", world);
    set(world, "x", construct(Class.forName("ei"), new Class<?>[]{long.class, String.class},
        Long.valueOf(0L), "memory"));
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

  static Capture capture(Input item) throws Exception {
    World world = (World) syntheticWorld();
    prepareWorld(world);
    world.selectedSeed = item.seed;

    Class<?> xvClass = Class.forName("xv");
    Class<?> yfClass = Class.forName("yf");
    Class<?> kdClass = Class.forName("kd");
    Class<?> kdArrayClass = java.lang.reflect.Array.newInstance(kdClass, 0).getClass();
    Class<?> lmClass = Class.forName("lm");
    Class<?> fvClass = Class.forName("fv");

    Stub stub = new Stub();
    stub.world = world;
    set(world, "v", stub);

    xv manager = (xv) construct(xvClass, new Class<?>[]{fd.class}, world);
    managerConstructors++;
    world.managerOverride = manager;
    Object worldType = get(world, "t");
    set(worldType, "b", manager);

    yf provider = (yf) construct(yfClass, new Class<?>[]{fd.class, long.class}, world, Long.valueOf(item.seed));
    providerConstructors++;

    int blockX = item.cx * 16;
    int blockZ = item.cz * 16;
    Object biomes = java.lang.reflect.Array.newInstance(kdClass, 256);
    call(xvClass, manager, "a", new Class<?>[]{kdArrayClass, int.class, int.class, int.class, int.class},
        biomes, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16), Integer.valueOf(16));
    climateBiomeCalls++;
    double[] climate = (double[]) call(xvClass, manager, "a",
        new Class<?>[]{double[].class, int.class, int.class, int.class, int.class},
        null, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16), Integer.valueOf(16));
    climateNoiseCalls++;

    Random random = (Random) get(provider, "j");
    random.setSeed(item.cx * 341873128712L + item.cz * 132897987541L);
    chunkSeedResets++;

    byte[] blocks = new byte[32768];
    call(yfClass, provider, "a", new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass, double[].class},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes, climate);
    terrainPasses++;
    call(yfClass, provider, "a", new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes);
    surfacePasses++;

    Object caves = get(provider, "u");
    call(fvClass, caves, "a", new Class<?>[]{Class.forName("cl"), fd.class, int.class, int.class, byte[].class},
        stub, world, Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks);
    caveCalls++;

    lm chunk = (lm) construct(lmClass, new Class<?>[]{fd.class, byte[].class, int.class, int.class},
        world, blocks, Integer.valueOf(item.cx), Integer.valueOf(item.cz));
    call(lmClass, chunk, "c", new Class<?>[]{});
    heightmapCalls++;

    if (get(world, "v") != stub) throw new IOException("fd.v was replaced by the generator");
    if (worldConstructors != 0 || syntheticFdCtorCalls != 0 || saveApiCalls != 0)
      throw new IOException("forbidden native constructor or save access");

    byte[] metadata = (byte[]) get(get(chunk, "e"), "a");
    byte[] height = (byte[]) get(chunk, "h");
    byte[] biomeIds = new byte[256];
    String[] biomeNames = new String[256];
    for (int i = 0; i < 256; i++) {
      Object column = java.lang.reflect.Array.get(biomes, i);
      Object id = field(kdClass, "r").get(column);
      biomeIds[i] = ((Integer) id).byteValue();
      biomeNames[i] = (String) field(kdClass, "n").get(column);
    }

    double[] temperature = (double[]) get(manager, "a");
    double[] rainfall = (double[]) get(manager, "b");
    double[] mixing = (double[]) get(manager, "c");
    double[] g = (double[]) get(provider, "g");
    double[] h = (double[]) get(provider, "h");
    double[] d = (double[]) get(provider, "d");
    double[] e = (double[]) get(provider, "e");
    double[] f = (double[]) get(provider, "f");
    if (blocks.length != 32768 || metadata.length != 16384 || height.length != 256
        || temperature.length != 256 || rainfall.length != 256 || mixing.length != 256
        || g.length != 25 || h.length != 25 || d.length != 425 || e.length != 425 || f.length != 425)
      throw new IOException("unexpected native array length: blocks=" + blocks.length
          + " metadata=" + metadata.length + " height=" + height.length
          + " temp=" + temperature.length + " rain=" + rainfall.length + " mix=" + mixing.length
          + " g=" + g.length + " h=" + h.length + " d=" + d.length + " e=" + e.length + " f=" + f.length);

    String[] names = {"block_ids", "metadata", "height", "biome_ids", "temperature", "rainfall", "mixing",
                      "noise_g", "noise_h", "noise_d", "noise_e", "noise_f"};
    String[][] values = new String[names.length][];
    byte[][] raw = new byte[names.length][];
    raw[0] = blocks; values[0] = new String[]{hex(blocks)};
    raw[1] = metadata; values[1] = new String[]{hex(metadata)};
    raw[2] = height; values[2] = new String[]{hex(height)};
    raw[3] = biomeIds; values[3] = new String[]{hex(biomeIds)};
    raw[4] = bitsBytes(temperature); values[4] = new String[]{bitsHexOnly(temperature)};
    raw[5] = bitsBytes(rainfall); values[5] = new String[]{bitsHexOnly(rainfall)};
    raw[6] = bitsBytes(mixing); values[6] = new String[]{bitsHexOnly(mixing)};
    raw[7] = bitsBytes(g); values[7] = new String[]{bitsHexOnly(g)};
    raw[8] = bitsBytes(h); values[8] = new String[]{bitsHexOnly(h)};
    raw[9] = bitsBytes(d); values[9] = new String[]{bitsHexOnly(d)};
    raw[10] = bitsBytes(e); values[10] = new String[]{bitsHexOnly(e)};
    raw[11] = bitsBytes(f); values[11] = new String[]{bitsHexOnly(f)};

    ByteArrayOutputStream all = new ByteArrayOutputStream();
    for (byte[] array : raw) all.write(array);
    return new Capture(item.id, names, values, raw, biomeNames, sha(all.toByteArray()));
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      if (args.length != 1) throw new IllegalArgumentException("WorldGenOracle CLIENT_JAR");
      Path jar = realPath(args[0]);
      byte[] inputBytes = readAll(System.in);
      List<Input> cases = parse(inputBytes);
      System.setOut(quiet);
      guard(jar);
      // Touch the original block registry while stdout is suppressed: its static
      // initializer prints achievements/recipes on the original JVM.
      Class.forName("uu");
      List<Capture> captures = new ArrayList<Capture>(cases.size());
      for (Input item : cases) captures.add(capture(item));
      System.setOut(originalOut);

      StringBuilder output = new StringBuilder();
      StringBuilder arraySha = new StringBuilder();
      for (Capture capture : captures) {
        Input item = null;
        for (Input candidate : cases) if (candidate.id.equals(capture.id)) { item = candidate; break; }
        output.append(capture.id).append('\t').append(item.seed)
            .append('\t').append(item.cx).append('\t').append(item.cz)
            .append('\t').append(capture.values[0][0])
            .append('\t').append(capture.values[1][0])
            .append('\t').append(capture.values[2][0])
            .append('\t').append(capture.values[3][0])
            .append('\t').append(capture.values[4][0])
            .append('\t').append(capture.values[5][0])
            .append('\t').append(capture.values[6][0])
            .append('\t').append(capture.sha).append('\n');
        for (int i = 7; i < capture.names.length; i++) {
          output.append(capture.id).append("\tnoise\t").append(capture.names[i].substring(6))
              .append('\t').append(capture.values[i][0])
              .append('\t').append(sha(capture.raw[i])).append('\n');
        }
        for (int i = 0; i < capture.names.length; i++) {
          arraySha.append("WORLDGEN_ARRAY_SHA\t").append(capture.id).append('\t')
              .append(capture.names[i]).append('\t').append(sha(capture.raw[i])).append('\n');
        }
        arraySha.append("WORLDGEN_BIOME_NAMES\t").append(capture.id);
        for (String name : capture.biomeNames) arraySha.append('\t').append(name);
        arraySha.append('\n');
      }
      byte[] outputBytes = output.toString().getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output.toString());
      originalOut.flush();

      StringBuilder hashes = new StringBuilder();
      for (String[] item : CLASSES) hashes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("xv").getProtectionDomain().getCodeSource().getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append("WORLDGEN_NATIVE_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tcode_source=").append(codeSource);
      audit.append("\tclasses=").append(hashes);
      audit.append("\tworld_type=xa.a(0):rh\tworld_constructors=").append(worldConstructors);
      audit.append("\tsynthetic_fd_ctor_calls=").append(syntheticFdCtorCalls);
      audit.append("\tsave_access=false\tsave_api_calls=").append(saveApiCalls);
      audit.append("\tcase_count=").append(cases.size());
      audit.append("\tchunk_seed_resets=").append(chunkSeedResets);
      audit.append("\txv_constructors=").append(managerConstructors);
      audit.append("\tyf_constructors=").append(providerConstructors);
      audit.append("\tfd_s_reads=").append(seedReads);
      audit.append("\tfd_a_reads=").append(worldACalls);
      audit.append("\txv_biome_calls=").append(climateBiomeCalls);
      audit.append("\txv_climate_calls=").append(climateNoiseCalls);
      audit.append("\tyf_terrain_calls=").append(terrainPasses);
      audit.append("\tyf_surface_calls=").append(surfacePasses);
      audit.append("\tcave_calls=").append(caveCalls);
      audit.append("\theightmap_calls=").append(heightmapCalls);
      audit.append("\tstub_chunk_reads=").append(stubChunkReads);
      audit.append("\tstub_chunk_creates=").append(stubChunkCreates);
      audit.append("\tstub_other_calls=").append(stubOtherCalls);
      audit.append("\treflective_native_calls=").append(reflectiveNativeCalls);
      audit.append("\tper_array_sha_rows=").append(captures.size() * namesLength());
      audit.append("\tbiome_name_rows=").append(captures.size());
      audit.append("\toutput_sha256=").append(sha(outputBytes));
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(sha(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      System.err.print(arraySha.toString());
      System.err.println(audit.toString());
      System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }

  static int namesLength() {
    return 12;
  }
}
