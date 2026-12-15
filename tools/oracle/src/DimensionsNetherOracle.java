import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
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
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.TreeMap;

/**
 * DIMENSIONS-003-C01 native Nether terrain oracle for the pinned Beta 1.7.3 client.
 * Real wd (WorldProviderHell), hd/kd biome manager and qn (HellRandomLevelSource)
 * run on a synthetic fd subclass; no Minecraft.m(), no world constructor, no save
 * access and no viewer. Every noise formula stays in the original JAR: this class
 * only invokes public/private native entry points and reads their fields.
 * Java 8 source/API only (compiled with --release 8).
 */
public final class DimensionsNetherOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int MAX_INPUT = 8 * 1024 * 1024;
  static final int MAX_OUTPUT = 8 * 1024 * 1024;
  static final int MAX_CHUNK_ROWS = 25;

  /** Class bytes pinned from the original JAR: the card list plus in (used by pk math). */
  static final String[][] CLASSES = {
    {"xa", "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa"},
    {"wd", "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651"},
    {"hd", "e9afaa1a42a6717bb4d401bb8c9ed1f4b620e8d784f65548ed412f4cc8981d90"},
    {"kd", "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f"},
    {"qn", "aeb19db6852f0c77ce3593242ca056296350bc0949aeee8450de389a295202fc"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
    {"lm", "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"cl", "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343"},
    {"fv", "5e46a619ad7f9d97c12872f30b2276cc7318b3b1ef5ef96104e5de504b3495e7"},
    {"pk", "580b07ad1f131dc1c09f471ae69fa974f0d47861372ab21e24ec8d63de9f8af3"},
    {"uf", "d7080a62cd84667b9e28144358610e1b52b7b711d8882bd2f0ec2cf56b741120"},
    {"wt", "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9"},
    {"in", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"}
  };

  /** javap -p -s signatures executed or read by this oracle. */
  static final String DESCRIPTORS =
      "xa.a(I)Lxa;;xa.a(Lfd;)V;xa.e()V;xa.b()Lcl;;xa.c()Z;"
      + "wd.<init>()V;wd.a()V;wd.e()V;wd.b()Lcl;;wd.b(FF)Lbt;;wd.a(JF)F;wd.f()Z;"
      + "hd.<init>(Lkd;DD)V;hd.e:Lkd;;kd.l:Lkd;;kd.n:Ljava/lang/String;;"
      + "qn.<init>(Lfd;J)V;qn.b(II)Llm;;qn.c(II)Llm;;qn.a(II[B)V;qn.b(II[B)V;"
      + "qn.h:Ljava/util/Random;;qn.o:[D;qn.p:[D;qn.q:[D;qn.r:[D;qn.s:Lfv;;"
      + "fd.s()J;fd.x:Lei;;fd.v:Lcl;;fd.w:Lwt;;"
      + "lm.<init>(Lfd;[BII)V;lm.b()V;lm.b:[B;lm.e:Lwi;;lm.h:[B;wi.a:[B;"
      + "fv.a(Lcl;Lfd;II[B)V;pk.<init>()V;"
      + "uf.<init>(Ljava/util/Random;I)V;uf.a([DDDDIIIDDD)[D;"
      + "wt.c()Lei;;wt.b()V;wt.a(Lxa)Lbf;;wt.a(Lei,Ljava/util/List;)V;wt.a(Lei)V;wt.a(Ljava/lang/String;)Ljava/io/File;;"
      + "bt.b(DDD)Lbt;;bt.a:D;bt.b:D;bt.c:D;in.a(F)F;in.b(F)F";

  static Object unsafe;
  static Method allocateInstance, putObject, objectFieldOffset;

  static int fdConstructorCalls, syntheticFdAllocations, stubChunkReads, stubSaveCalls;
  static int qnConstructors, getChunkCalls, terrainCalls, columnCalls, caveCalls, heightmapCalls;
  static int replayEqual, metadataNonzeroTotal, heightGetChunkNonzeroTotal;
  static int netherProviders, providerACalls, providerECalls, chunkProviderCalls, fogCalls,
      sunCalls, fCalls, cCalls;

  static {
    try {
      Class<?> type = Class.forName("sun.misc.Unsafe");
      Field field = type.getDeclaredField("theUnsafe");
      field.setAccessible(true);
      unsafe = field.get(null);
      allocateInstance = type.getMethod("allocateInstance", Class.class);
      putObject = type.getMethod("putObject", Object.class, long.class, Object.class);
      objectFieldOffset = type.getMethod("objectFieldOffset", Field.class);
    } catch (Exception error) {
      throw new Error(error);
    }
  }

  /**
   * Synthetic world: allocated with Unsafe, so no fd constructor ever runs.
   * Chunk mode only needs fd.x (seed); the facts mode also binds the real wd.
   */
  public static final class W extends fd {
    W() {
      super((wt) null, "synthetic-nether", 0L);
      fdConstructorCalls++;
    }
  }

  /** cl stub: any native chunk access would mean the capture escaped its contract. */
  static final class ChunkStub implements cl {
    public boolean a(int x, int z) { stubChunkReads++; throw new IllegalStateException("chunk stub a"); }
    public lm b(int x, int z) { stubChunkReads++; throw new IllegalStateException("chunk stub b"); }
    public lm c(int x, int z) { stubChunkReads++; throw new IllegalStateException("chunk stub c"); }
    public void a(cl provider, int x, int z) { stubChunkReads++; throw new IllegalStateException("chunk stub populate"); }
    public boolean a(boolean flag, yb progress) { stubChunkReads++; throw new IllegalStateException("chunk stub save"); }
    public boolean a() { stubChunkReads++; throw new IllegalStateException("chunk stub canSave"); }
    public boolean b() { stubChunkReads++; throw new IllegalStateException("chunk stub isChunkLoaded"); }
    public String c() { stubChunkReads++; throw new IllegalStateException("chunk stub name"); }
  }

  /** wt stub: any save-handler access is a contract violation and fails the run. */
  static final class SaveStub implements wt {
    public ei c() { stubSaveCalls++; throw new IllegalStateException("save stub level"); }
    public void b() { stubSaveCalls++; throw new IllegalStateException("save stub flush"); }
    public bf a(xa dimension) { stubSaveCalls++; throw new IllegalStateException("save stub storage"); }
    @SuppressWarnings("rawtypes")
    public void a(ei level, List players) { stubSaveCalls++; throw new IllegalStateException("save stub write level"); }
    public void a(ei level) { stubSaveCalls++; throw new IllegalStateException("save stub write level"); }
    public File a(String name) { stubSaveCalls++; throw new IllegalStateException("save stub dir"); }
  }

  static final class Input {
    final String id;
    final long seed;
    final int cx;
    final int cz;
    Input(String id, long seed, int cx, int cz) { this.id = id; this.seed = seed; this.cx = cx; this.cz = cz; }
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

  static String sha(byte[] value) throws Exception {
    return hex(MessageDigest.getInstance("SHA-256").digest(value));
  }

  static String f64(double value) {
    return String.format(Locale.ROOT, "%016x", Long.valueOf(Double.doubleToRawLongBits(value)));
  }

  static String f32(float value) {
    return String.format(Locale.ROOT, "%08x", Integer.valueOf(Float.floatToRawIntBits(value)));
  }

  static String bool(boolean value) { return value ? "true" : "false"; }

  static byte[] bits(double[] values) {
    byte[] out = new byte[values.length * 8];
    for (int i = 0; i < values.length; i++) {
      long bits = Double.doubleToRawLongBits(values[i]);
      for (int shift = 56; shift >= 0; shift -= 8) out[i * 8 + (56 - shift) / 8] = (byte) (bits >>> shift);
    }
    return out;
  }

  static String bitsHex(double[] values) {
    StringBuilder text = new StringBuilder(values.length * 16);
    for (int i = 0; i < values.length; i++) text.append(f64(values[i]));
    return text.toString();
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
    Field found = field(target.getClass(), name);
    putObject.invoke(unsafe, target, objectFieldOffset.invoke(unsafe, found), value);
  }

  static Object alloc(Class<?> type) throws Exception {
    syntheticFdAllocations++;
    return allocateInstance.invoke(unsafe, type);
  }

  static W world(long seed, xa provider) throws Exception {
    W world = (W) alloc(W.class);
    set(world, "x", new ei(seed, "dimensions-nether"));
    set(world, "v", new ChunkStub());
    set(world, "w", new SaveStub());
    if (provider != null) set(world, "t", provider);
    return world;
  }

  static void guard(Path jar) throws Exception {
    if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0], false, DimensionsNetherOracle.class.getClassLoader());
      Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if (!source.equals(jar)) throw new IOException("class not loaded from pinned JAR: " + item[0]);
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

  static List<Input> parse(byte[] bytes) throws IOException {
    if (bytes.length == 0 || bytes.length > MAX_INPUT || bytes[bytes.length - 1] != '\n')
      throw new IOException("input must be nonempty, <=8MiB and LF terminated");
    for (byte value : bytes) {
      if ((value & 0x80) != 0 || value == '\r') throw new IOException("input must be ASCII with LF endings");
    }
    String text = new String(bytes, StandardCharsets.US_ASCII);
    String[] lines = text.substring(0, text.length() - 1).split("\\n", -1);
    if (lines.length > MAX_CHUNK_ROWS) throw new IOException("chunk row limit " + MAX_CHUNK_ROWS + " exceeded");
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

  static String histogram(byte[] blocks) {
    TreeMap<Integer, Integer> counts = new TreeMap<Integer, Integer>();
    for (byte block : blocks) {
      int id = block & 255;
      Integer previous = counts.get(Integer.valueOf(id));
      counts.put(Integer.valueOf(id), Integer.valueOf(previous == null ? 1 : previous.intValue() + 1));
    }
    StringBuilder text = new StringBuilder();
    for (Map.Entry<Integer, Integer> entry : counts.entrySet()) {
      if (text.length() > 0) text.append(',');
      text.append(entry.getKey()).append(':').append(entry.getValue());
    }
    return text.toString();
  }

  static int nonzero(byte[] values) {
    int count = 0;
    for (byte value : values) if (value != 0) count++;
    return count;
  }

  static void arraySha(StringBuilder audit, String id, String name, byte[] raw) throws Exception {
    audit.append("NETHER_ARRAY_SHA\t").append(id).append('\t').append(name).append('\t').append(sha(raw)).append('\n');
  }

  static void captureChunk(StringBuilder output, Input item, StringBuilder arrayRows) throws Exception {
    W world = world(item.seed, null);
    qn generator = new qn(world, item.seed);
    qnConstructors++;
    Random random = (Random) get(generator, "h");
    random.setSeed(item.cx * 341873128712L + item.cz * 132897987541L);
    byte[] replay = new byte[32768];
    generator.a(item.cx, item.cz, replay);
    terrainCalls++;
    generator.b(item.cx, item.cz, replay);
    columnCalls++;
    fv caves = (fv) get(generator, "s");
    caves.a(generator, world, item.cx, item.cz, replay);
    caveCalls++;
    lm chunk = generator.b(item.cx, item.cz);
    getChunkCalls++;
    if (!Arrays.equals(replay, chunk.b)) throw new IOException("explicit a+b+caves differs from getChunk: " + item.id);
    replayEqual++;

    byte[] heightGetChunk = chunk.h.clone();
    if (nonzero(heightGetChunk) != 0) throw new IOException("lm.h is not zero right after getChunk: " + item.id);
    heightGetChunkNonzeroTotal += nonzero(heightGetChunk);
    chunk.b();
    heightmapCalls++;
    byte[] height = chunk.h.clone();
    byte[] metadata = chunk.e.a;
    metadataNonzeroTotal += nonzero(metadata);
    double[] density = ((double[]) get(generator, "o")).clone();
    double[] p = ((double[]) get(generator, "p")).clone();
    double[] q = ((double[]) get(generator, "q")).clone();
    double[] r = ((double[]) get(generator, "r")).clone();
    if (density.length != 425 || p.length != 256 || q.length != 256 || r.length != 256)
      throw new IOException("unexpected native density/noise array length: " + item.id);

    output.append("chunk\t").append(item.id).append('\t').append(item.seed)
        .append('\t').append(item.cx).append('\t').append(item.cz)
        .append('\t').append(hex(chunk.b))
        .append('\t').append(hex(metadata))
        .append('\t').append(hex(height))
        .append('\t').append(bitsHex(density))
        .append('\t').append(bitsHex(p))
        .append('\t').append(bitsHex(q))
        .append('\t').append(bitsHex(r))
        .append('\t').append(histogram(chunk.b)).append('\n');
    arraySha(arrayRows, item.id, "block_ids", chunk.b);
    arraySha(arrayRows, item.id, "metadata", metadata);
    arraySha(arrayRows, item.id, "height_getchunk", heightGetChunk);
    arraySha(arrayRows, item.id, "height", height);
    arraySha(arrayRows, item.id, "density", bits(density));
    arraySha(arrayRows, item.id, "p", bits(p));
    arraySha(arrayRows, item.id, "q", bits(q));
    arraySha(arrayRows, item.id, "r", bits(r));
  }

  static String captureChunks(List<Input> cases) throws Exception {
    StringBuilder output = new StringBuilder();
    StringBuilder arrayRows = new StringBuilder();
    output.append("#DIMENSIONS_NETHER_CHUNKS\t1\tjar=").append(JAR_SHA)
        .append("\trows=").append(cases.size()).append('\n');
    for (Input item : cases) captureChunk(output, item, arrayRows);
    arrayAudit = arrayRows.toString();
    return output.toString();
  }

  static String arrayAudit = "";

  static String captureWd() throws Exception {
    xa provider = xa.a(-1);
    netherProviders++;
    if (!provider.getClass().getName().equals("wd")) throw new IOException("xa.a(-1) is not wd");
    W world = world(0L, provider);
    provider.a(world);
    providerACalls++;
    provider.e();
    providerECalls++;

    cl chunkProvider = provider.b();
    chunkProviderCalls++;
    qnConstructors++;
    xv manager = provider.b;
    Object biome = get(manager, "e");
    String biomeName = (String) get(biome, "n");
    boolean hasSky = provider.f();
    fCalls++;
    float sun = provider.a(0L, 0.0f);
    sunCalls++;
    bt fog = provider.b(1.0f, 1.0f);
    fogCalls++;
    boolean celestial = provider.c();
    cCalls++;
    float[] colors = provider.f;
    if (colors.length != 16) throw new IOException("provider fog array is not 16");

    StringBuilder output = new StringBuilder();
    output.append("#DIMENSIONS_NETHER_WD\t1\tjar=").append(JAR_SHA).append('\n');
    output.append("wd\twd-facts\t").append(provider.g)
        .append('\t').append(provider.getClass().getName())
        .append('\t').append(chunkProvider.getClass().getName())
        .append('\t').append(manager.getClass().getName())
        .append('\t').append(biomeName)
        .append('\t').append(bool(hasSky))
        .append('\t').append(f32(sun))
        .append('\t').append(f64(fog.a))
        .append('\t').append(f64(fog.b))
        .append('\t').append(f64(fog.c));
    StringBuilder colorText = new StringBuilder();
    for (int i = 0; i < colors.length; i++) {
      if (i > 0) colorText.append(',');
      colorText.append(f32(colors[i]));
    }
    output.append('\t').append(colorText)
        .append('\t').append(bool(celestial)).append('\n');
    return output.toString();
  }

  static String document = "chunks";
  static int rows;

  static String auditLine(Path jar, byte[] output, ByteArrayOutputStream bootstrap) throws Exception {
    StringBuilder hashes = new StringBuilder();
    for (String[] item : CLASSES) hashes.append(item[0]).append(':').append(item[1]).append(',');
    String codeSource = Class.forName("xa", false, DimensionsNetherOracle.class.getClassLoader())
        .getProtectionDomain().getCodeSource().getLocation().toURI().toASCIIString();
    StringBuilder audit = new StringBuilder();
    audit.append("DIMENSIONS_NETHER_NATIVE_AUDIT\t1");
    audit.append("\tdocument=").append(document).append("\trows=").append(rows);
    audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
    audit.append("\tcode_source=").append(codeSource);
    audit.append("\tclasses=").append(hashes);
    audit.append("\tmethod_descriptors=").append(DESCRIPTORS);
    audit.append("\tworld_constructors=0");
    audit.append("\tsynthetic_fd_allocations=").append(syntheticFdAllocations);
    audit.append("\tfd_constructor_calls=").append(fdConstructorCalls);
    audit.append("\tsave_access=false\tsave_api_calls=").append(stubSaveCalls);
    audit.append("\tstub_chunk_reads=").append(stubChunkReads);
    audit.append("\tqn_constructors=").append(qnConstructors);
    audit.append("\tgetchunk_calls=").append(getChunkCalls);
    audit.append("\tterrain_calls=").append(terrainCalls);
    audit.append("\tcolumn_calls=").append(columnCalls);
    audit.append("\tcave_calls=").append(caveCalls);
    audit.append("\theightmap_calls=").append(heightmapCalls);
    audit.append("\treplay_equal=").append(replayEqual);
    audit.append("\tmetadata_nonzero_total=").append(metadataNonzeroTotal);
    audit.append("\theight_getchunk_nonzero_total=").append(heightGetChunkNonzeroTotal);
    audit.append("\tnether_providers=").append(netherProviders);
    audit.append("\tprovider_a_calls=").append(providerACalls);
    audit.append("\tprovider_e_calls=").append(providerECalls);
    audit.append("\tchunk_provider_calls=").append(chunkProviderCalls);
    audit.append("\tfog_calls=").append(fogCalls);
    audit.append("\tsun_calls=").append(sunCalls);
    audit.append("\tf_calls=").append(fCalls);
    audit.append("\tc_calls=").append(cCalls);
    audit.append("\toutput_sha256=").append(sha(output));
    audit.append("\tbootstrap_bytes=").append(bootstrap.size());
    audit.append("\tbootstrap_sha=").append(sha(bootstrap.toByteArray()));
    audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
    return audit.toString();
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      boolean wdMode = args.length == 2 && args[1].equals("wd");
      if (args.length != 1 && !wdMode) throw new IllegalArgumentException("DimensionsNetherOracle CLIENT_JAR [wd]");
      Path jar = Paths.get(args[0]).toRealPath();
      byte[] input = readAll(System.in);
      List<Input> cases = null;
      if (wdMode) {
        if (input.length != 0) throw new IOException("wd mode takes no stdin");
      } else {
        cases = parse(input);
      }
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      guard(jar);
      // Touch the block registry while stdout is suppressed: its static initializer
      // prints achievements/recipes on the original JVM.
      Class.forName("uu");
      String output;
      if (wdMode) {
        document = "wd";
        rows = 0;
        output = captureWd();
      } else {
        document = "chunks";
        rows = cases.size();
        output = captureChunks(cases);
      }
      byte[] outputBytes = output.getBytes(StandardCharsets.US_ASCII);
      if (outputBytes.length > MAX_OUTPUT) throw new IOException("output exceeds 8MiB");
      String audit = auditLine(jar, outputBytes, bootstrap);
      System.setOut(originalOut);
      originalOut.print(output);
      originalOut.flush();
      if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("client JAR changed during capture");
      System.err.print(arrayAudit);
      System.err.println(audit);
      System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
