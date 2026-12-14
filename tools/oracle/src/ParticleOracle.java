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
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Locale;
import java.util.Random;
import java.util.TreeMap;
import java.util.concurrent.atomic.AtomicLong;

import sun.misc.Unsafe;

/**
 * PRESENT-002-C01 native particle oracle for the pinned Beta 1.7.3 client.
 *
 * <p>Drives the original {@code xw} (EntityFX base) and three of its direct subclasses
 * ({@code xn}, {@code qu}, {@code gy}) plus {@code qm} (block-destroy) through their real
 * constructors and {@code xw.w_()} ticks. No particle formula is rewritten in Java: the
 * {@code StubWorld} is an all-air {@code fd} allocated with {@link Unsafe} that overrides
 * exactly the eight world methods reached by construction and 100 ticks, and the probe
 * subclasses only seed {@code sn.bs} through the already-empty native hook {@code xw.b()V}.
 *
 * <p>Two independent native RNG streams are replayed: the {@code java.util.Random} behind
 * {@code Math.random()} (seeded by reflection in {@code Math$RandomNumberGeneratorHolder})
 * and {@code sn.bs} (seeded by the probe hook right after {@code sn.<init>} creates it).
 * {@code dn.d} is seeded by reflection for the block-destroy spawn. Both
 * {@code --add-opens java.base/java.lang=ALL-UNNAMED} and
 * {@code --add-opens java.base/java.util=ALL-UNNAMED} are required; this controls the
 * replay only and makes no claim about gameplay randomness.
 *
 * <p>Java 17 source; the original client classes are Beta 1.7.3 (Java 5/6-era) APIs only.
 * Compiled from this machine's JDK against the pinned JAR; the JAR itself is read-only.
 */
public final class ParticleOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  /**
   * Every class this oracle loads, with its pinned SHA-256. The first fourteen are the
   * drivers and the registered direct subclasses used by the captures; the rest complete
   * the direct-subclass inventory of {@code xw} plus the indirect splash class {@code sy}.
   */
  static final String[][] CLASSES = {
    {"xw", "7e9afa52cea67da5e456e68e36df4a1ad674ab2da53e9208accb921c7df9bf44"},
    {"dn", "a4992db8f7765066458ef19fd471933a0ac5af61257bd1dbe08f67a5be69b57d"},
    {"qm", "eb4efb99661c8dc4aa057b80ca2115c209298233d71f67b934d37f84c6d4a4c3"},
    {"xn", "e6cd80511288e1c0273075c17eb90d034476ef671c0118ce9d101097853c586e"},
    {"qu", "4f576bb3060bf81a93f372cd8322edad1b4a6c4f77f8a699de3807f19868baad"},
    {"gy", "6b6ce8d23dcd625b3fa604a1ac8ff8b086e627f71192960bbc910438c42bd570"},
    {"sn", "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be"},
    {"fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
    {"uu", "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845"},
    {"nw", "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33"},
    {"in", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"},
    {"ji", "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a"},
    {"pm", "5447b004c64a52011e825ef19046a149b543c95d53984b864dbb12abb09785a1"},
    {"n", "d3f85a1136da30d4590b16f7bd5db44d0db3e73f6d42e1f0b018426542da0c16"},
    // Direct subclasses of xw not driven here (inventory pinned by hash only).
    {"ae", "76bccc9d8b1c2d197c3871410b12f9f4a7e5275b86b962b201c3e989ae1c3f4e"},
    {"cr", "5cfe32eed7b1ffe5d021a0701c18c6a5405a68f5eaf27ea317bc852136d37a6b"},
    {"em", "8d371ce4895cd4ac78246dc35292abc00e660a4293afa5115956af72320a82bb"},
    {"fg", "78bd263ec9e975d472a207dd248764afe041deed96fd43f5835a0663ab0b7f26"},
    {"gl", "caca6e6898d3f4b0f503ca50ba63e3661457f934aea3c9f3416f652648c4d8d7"},
    {"im", "4f1463ce1390b1f73718b6d5a4624b6bde1135ba6d91c1cba45faa41c721da96"},
    {"kc", "569f7d8594f5d96e1b18cc45a5e9cb58faaa5d0cc91bf2cf3272a5df7fb0c9aa"},
    {"mu", "71b70b3229d0e7f88159e9d1b14f5be5737e23f98f3d761d6b8edab3e41729fd"},
    {"op", "56f2f796a3c4349d49a96d21e4093a166ccbbcf7dc277f41e8e127bdbc2d3217"},
    {"pb", "93e109f5f58b65d1484f9490502bf5428a2b46f852df95a28e2c3e53e6202e86"},
    {"xd", "f37eb5b4e26694efdf33235b68578a0da8040afdb56870888875e5f1e47dc2af"},
    {"sy", "a4a35a5a0674bb9d3b5840dea96414f6a73b217d832735bff26fd2baf0dae464"}
  };
  static final String[] TYPES = {"xn", "qu", "gy", "qm"};
  static final int[] SEEDS = {0, 1234};
  static final int TICKS = 100;
  static final int[] SPAWN_BLOCKS = {1, 4, 79};
  static final int SPAWN_X = 4;
  static final int SPAWN_Y = 64;
  static final int SPAWN_Z = 4;
  static final int SPAWN_PER_BLOCK = 64;
  static final int SPAWN_LAYER = 1;
  static final int[] RENDER_TICKS = {0, 5};
  static final float RENDER_PARTIAL = 0.5f;
  static final float[] RENDER_ROTATIONS = {0.25f, 0.5f, 0.75f, 0.5f, 0.25f};
  static final double RENDER_L = 12.5;
  static final double RENDER_M = 65.25;
  static final double RENDER_N = -3.75;
  static final double PIN_X = 0.5;
  static final double PIN_Y = 64.5;
  static final double PIN_Z = 0.5;
  static final double PIN_VX = 0.1;
  static final double PIN_VY = 0.2;
  static final double PIN_VZ = 0.3;
  static final int QM_TEXTURE = 0;
  static final int QM_META = 0;
  static final String ADD_OPENS =
      "particle oracle requires --add-opens java.base/java.lang=ALL-UNNAMED "
      + "--add-opens java.base/java.util=ALL-UNNAMED";

  static final Unsafe UNSAFE;

  static {
    try {
      Field field = Unsafe.class.getDeclaredField("theUnsafe");
      field.setAccessible(true);
      UNSAFE = (Unsafe) field.get(null);
    } catch (ReflectiveOperationException failure) {
      throw new ExceptionInInitializerError(failure);
    }
  }

  /** Seed handed to the probe {@code b()} hook before each particle construction. */
  static long pendingSeed;
  /** Last {@code sn.bs} created by the hook, to prove the hook really ran. */
  static Random lastSeeded;
  /** Initial {@code Random.seed} state observed inside the hook, per seed. */
  static final TreeMap<String, String> hookStates = new TreeMap<String, String>();

  static int guardClasses;
  static int seededParticles;
  static int executedTicks;
  static int renderTicksExecuted;
  static final TreeMap<String, String> mathStates = new TreeMap<String, String>();

  // ---------------------------------------------------------------- native classes

  /**
   * All-air world stub, allocated without running {@code fd}'s constructor. The eight
   * overrides are exactly the {@code fd} methods reached by particle construction and
   * 100 ticks; they never touch inherited fields.
   */
  static class StubWorld extends fd {
    /** Never executed: instances come from {@link Unsafe#allocateInstance}. */
    private StubWorld() {
      super(null, null, 0L);
    }

    @Override
    public List a(sn entity, eq box) {
      return new ArrayList();
    }

    @Override
    public int a(int x, int y, int z) {
      return 0;
    }

    @Override
    public ln f(int x, int y, int z) {
      return ln.a;
    }

    @Override
    public int e(int x, int y, int z) {
      return 0;
    }

    @Override
    public boolean a(int x1, int y1, int z1, int x2, int y2, int z2) {
      return true;
    }

    @Override
    public boolean i(int x, int y, int z) {
      return true;
    }

    @Override
    public float c(int x, int y, int z) {
      return 1.0f;
    }

    @Override
    public float a(int x, int y, int z, int meta) {
      return 1.0f;
    }
  }

  /** {@code xn} probe: only the native empty hook is overridden, to seed {@code sn.bs}. */
  static class ProbeXn extends xn {
    ProbeXn(fd world, double x, double y, double z, double vx, double vy, double vz) {
      super(world, x, y, z, vx, vy, vz);
    }

    @Override
    protected void b() {
      seedParticleRandom(this);
    }
  }

  /** {@code qu} probe: seeds {@code sn.bs} through the native empty hook. */
  static class ProbeQu extends qu {
    ProbeQu(fd world, double x, double y, double z, double vx, double vy, double vz) {
      super(world, x, y, z, vx, vy, vz);
    }

    @Override
    protected void b() {
      seedParticleRandom(this);
    }
  }

  /** {@code gy} probe: seeds {@code sn.bs} through the native empty hook. */
  static class ProbeGy extends gy {
    ProbeGy(fd world, double x, double y, double z, double vx, double vy, double vz) {
      super(world, x, y, z, vx, vy, vz);
    }

    @Override
    protected void b() {
      seedParticleRandom(this);
    }
  }

  /** {@code qm} probe with the pinned block/texture/metadata constructor arguments. */
  static class ProbeQm extends qm {
    ProbeQm(fd world, double x, double y, double z, double vx, double vy, double vz,
        uu block, int texture, int meta) {
      super(world, x, y, z, vx, vy, vz, block, texture, meta);
    }

    @Override
    protected void b() {
      seedParticleRandom(this);
    }
  }

  // ---------------------------------------------------------------- formatting

  static String hex(byte[] data) throws Exception {
    byte[] digest = MessageDigest.getInstance("SHA-256").digest(data);
    StringBuilder text = new StringBuilder();
    for (byte value : digest) text.append(String.format(Locale.ROOT, "%02x", value & 255));
    return text.toString();
  }

  static String f64(double value) {
    return String.format(Locale.ROOT, "%016x", Double.doubleToRawLongBits(value));
  }

  static String f32(float value) {
    return String.format(Locale.ROOT, "%08x", Float.floatToRawIntBits(value));
  }

  static String i32(int value) {
    return Integer.toString(value);
  }

  static String bool(boolean value) {
    return value ? "1" : "0";
  }

  static byte[] readAll(InputStream in) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[8192];
    int count;
    while ((count = in.read(buffer)) != -1) out.write(buffer, 0, count);
    return out.toByteArray();
  }

  // ---------------------------------------------------------------- JAR guard

  /** JAR SHA plus CodeSource and SHA-256 of every pinned original class. */
  static void guard(Path jar) throws Exception {
    if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    for (String[] item : CLASSES) {
      Class<?> type = Class.forName(item[0], false, ParticleOracle.class.getClassLoader());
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

  // ---------------------------------------------------------------- RNG seeding

  static Field randomSeedField;
  static Field randomGaussianField;

  /**
   * Seed the {@code java.util.Random} behind {@code Math.random()} and prove the internal
   * state equals a fresh {@code new Random(seed)}.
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
    if (randomSeedField == null) {
      try {
        randomSeedField = Random.class.getDeclaredField("seed");
        randomSeedField.setAccessible(true);
        randomGaussianField = Random.class.getDeclaredField("haveNextNextGaussian");
        randomGaussianField.setAccessible(true);
      } catch (InaccessibleObjectException failure) {
        throw new IllegalStateException(ADD_OPENS, failure);
      }
    }
    Random reference = new Random(seed);
    long state = ((AtomicLong) randomSeedField.get(random)).get();
    long expected = ((AtomicLong) randomSeedField.get(reference)).get();
    boolean gaussian = randomGaussianField.getBoolean(random);
    if (state != expected || gaussian || randomGaussianField.getBoolean(reference)) {
      throw new IllegalStateException("Math.random seeding state differs from new Random(" + seed + ")");
    }
    mathStates.put(Long.toString(seed), String.format(Locale.ROOT, "%012x", state));
  }

  /**
   * Called from the probe {@code b()} hook while {@code sn.<init>} runs: replace the just
   * created {@code sn.bs} with a seeded {@code Random} and record its initial state.
   */
  static void seedParticleRandom(sn particle) {
    lastSeeded = new Random(pendingSeed);
    particle.bs = lastSeeded;
    try {
      long state = ((AtomicLong) randomSeedField.get(lastSeeded)).get();
      hookStates.put(Long.toString(pendingSeed), String.format(Locale.ROOT, "%012x", state));
    } catch (ReflectiveOperationException failure) {
      throw new IllegalStateException(ADD_OPENS, failure);
    }
  }

  /**
   * Prove that the probe hook really seeded {@code sn.bs}: the instance field must be the
   * exact {@code Random} created inside the hook and its recorded initial state must equal
   * a fresh {@code new Random(pendingSeed)}; the field descriptor is pinned too.
   */
  static void verifyParticleRandom(sn particle) throws Exception {
    Field field = sn.class.getDeclaredField("bs");
    if (field.getType() != Random.class) throw new IllegalStateException("sn.bs is not java.util.Random");
    field.setAccessible(true);
    Random seeded = (Random) field.get(particle);
    if (seeded != lastSeeded) throw new IllegalStateException("sn.bs was not replaced by the probe hook");
    Random reference = new Random(pendingSeed);
    long state = ((AtomicLong) randomSeedField.get(reference)).get();
    String expected = String.format(Locale.ROOT, "%012x", state);
    if (!expected.equals(hookStates.get(Long.toString(pendingSeed)))) {
      throw new IllegalStateException("sn.bs was not seeded to pendingSeed");
    }
    seededParticles++;
  }

  // ---------------------------------------------------------------- fields

  static final class Fields {
    final Field posX;
    final Field posY;
    final Field posZ;
    final Field motionX;
    final Field motionY;
    final Field motionZ;
    final Field prevX;
    final Field prevY;
    final Field prevZ;
    final Field onGround;
    final Field dead;
    final Field tex;
    final Field age;
    final Field maxAge;
    final Field c;
    final Field d;
    final Field g;
    final Field h;
    final Field i;
    final Field j;
    final Field k;

    Fields() throws Exception {
      posX = field(sn.class, "aM");
      posY = field(sn.class, "aN");
      posZ = field(sn.class, "aO");
      motionX = field(sn.class, "aP");
      motionY = field(sn.class, "aQ");
      motionZ = field(sn.class, "aR");
      prevX = field(sn.class, "aJ");
      prevY = field(sn.class, "aK");
      prevZ = field(sn.class, "aL");
      onGround = field(sn.class, "aX");
      dead = field(sn.class, "be");
      tex = field(xw.class, "b");
      age = field(xw.class, "e");
      maxAge = field(xw.class, "f");
      c = field(xw.class, "c");
      d = field(xw.class, "d");
      g = field(xw.class, "g");
      h = field(xw.class, "h");
      i = field(xw.class, "i");
      j = field(xw.class, "j");
      k = field(xw.class, "k");
    }

    static Field field(Class<?> owner, String name) throws Exception {
      Field field = owner.getDeclaredField(name);
      field.setAccessible(true);
      return field;
    }
  }

  // ---------------------------------------------------------------- capture

  static Object construct(String type, fd world) throws Exception {
    switch (type) {
      case "xn":
        return new ProbeXn(world, PIN_X, PIN_Y, PIN_Z, PIN_VX, PIN_VY, PIN_VZ);
      case "qu":
        return new ProbeQu(world, PIN_X, PIN_Y, PIN_Z, PIN_VX, PIN_VY, PIN_VZ);
      case "gy":
        return new ProbeGy(world, PIN_X, PIN_Y, PIN_Z, PIN_VX, PIN_VY, PIN_VZ);
      case "qm":
        return new ProbeQm(world, PIN_X, PIN_Y, PIN_Z, PIN_VX, PIN_VY, PIN_VZ,
            uu.m[1], QM_TEXTURE, QM_META);
      default:
        throw new IllegalArgumentException("unknown particle type " + type);
    }
  }

  static String stateRow(String type, int seed, int tick, Object particle, Fields fields) throws Exception {
    StringBuilder row = new StringBuilder();
    row.append(type).append('\t').append(seed).append('\t').append(tick);
    row.append('\t').append(f64(fields.posX.getDouble(particle)));
    row.append('\t').append(f64(fields.posY.getDouble(particle)));
    row.append('\t').append(f64(fields.posZ.getDouble(particle)));
    row.append('\t').append(f64(fields.motionX.getDouble(particle)));
    row.append('\t').append(f64(fields.motionY.getDouble(particle)));
    row.append('\t').append(f64(fields.motionZ.getDouble(particle)));
    row.append('\t').append(f64(fields.prevX.getDouble(particle)));
    row.append('\t').append(f64(fields.prevY.getDouble(particle)));
    row.append('\t').append(f64(fields.prevZ.getDouble(particle)));
    row.append('\t').append(bool(fields.onGround.getBoolean(particle)));
    row.append('\t').append(bool(fields.dead.getBoolean(particle)));
    row.append('\t').append(i32(fields.tex.getInt(particle)));
    row.append('\t').append(i32(fields.age.getInt(particle)));
    row.append('\t').append(i32(fields.maxAge.getInt(particle)));
    row.append('\t').append(f32(fields.c.getFloat(particle)));
    row.append('\t').append(f32(fields.d.getFloat(particle)));
    row.append('\t').append(f32(fields.g.getFloat(particle)));
    row.append('\t').append(f32(fields.h.getFloat(particle)));
    row.append('\t').append(f32(fields.i.getFloat(particle)));
    row.append('\t').append(f32(fields.j.getFloat(particle)));
    row.append('\t').append(f32(fields.k.getFloat(particle)));
    return row.toString();
  }

  static String captureNative(StubWorld world, Fields fields) throws Exception {
    Method tick = xw.class.getMethod("w_");
    StringBuilder out = new StringBuilder();
    StringBuilder scenario = new StringBuilder();
    StringBuilder rows = new StringBuilder();
    for (String type : TYPES) {
      for (int seed : SEEDS) {
        seedMathRandom(seed);
        pendingSeed = seed;
        Object particle = construct(type, world);
        verifyParticleRandom((sn) particle);
        String gravity = type.equals("qm") ? f32(uu.m[1].bz) : f32(0.0f);
        int texture = type.equals("qm") ? QM_TEXTURE : 0;
        scenario.append(type).append('\t').append(seed)
            .append('\t').append(f64(PIN_X)).append('\t').append(f64(PIN_Y)).append('\t').append(f64(PIN_Z))
            .append('\t').append(f64(PIN_VX)).append('\t').append(f64(PIN_VY)).append('\t').append(f64(PIN_VZ))
            .append('\t').append(i32(texture)).append('\t').append(gravity).append('\n');
        rows.append(stateRow(type, seed, 0, particle, fields)).append('\n');
        for (int tickIndex = 1; tickIndex <= TICKS; tickIndex++) {
          tick.invoke(particle);
          executedTicks++;
          rows.append(stateRow(type, seed, tickIndex, particle, fields)).append('\n');
        }
      }
    }
    out.append("#PARTICLES_NATIVE 1 ").append(JAR_SHA).append('\n');
    out.append("#scenario type seed posx posy posz velx vely velz block_texture block_gravity\n");
    out.append(scenario);
    out.append("#row type seed tick posx posy posz velx vely velz prevx prevy prevz on_ground dead tex age max_age c d g h i j k\n");
    out.append(rows);
    return out.toString();
  }

  static String captureSpawn(StubWorld world, Fields fields) throws Exception {
    Field layersField = Fields.field(dn.class, "b");
    Field randomField = Fields.field(dn.class, "d");
    StringBuilder out = new StringBuilder();
    out.append("#PARTICLES_SPAWN 1 ").append(JAR_SHA).append('\n');
    out.append("#excluded max_age,c,d,g (sn.bs-derived; covered by the direct qm replay)\n");
    out.append("#row block meta index layer posx posy posz velx vely velz tex gravity red green blue age\n");
    for (int block : SPAWN_BLOCKS) {
      seedMathRandom(0);
      dn effects = new dn(world, null);
      randomField.set(effects, new Random(0));
      effects.a(SPAWN_X, SPAWN_Y, SPAWN_Z, block, 0);
      List[] layers = (List[]) layersField.get(effects);
      if (layers.length != 4) throw new IllegalStateException("dn does not have four layers");
      List layer = layers[SPAWN_LAYER];
      if (layer.size() != SPAWN_PER_BLOCK) {
        throw new IllegalStateException("block " + block + " spawned " + layer.size() + " particles");
      }
      for (int index = 0; index < layer.size(); index++) {
        Object particle = layer.get(index);
        int actualLayer = ((xw) particle).c_();
        if (actualLayer != SPAWN_LAYER) throw new IllegalStateException("qm layer is not 1");
        StringBuilder row = new StringBuilder();
        row.append(block).append('\t').append(QM_META).append('\t').append(index)
            .append('\t').append(actualLayer);
        row.append('\t').append(f64(fields.posX.getDouble(particle)));
        row.append('\t').append(f64(fields.posY.getDouble(particle)));
        row.append('\t').append(f64(fields.posZ.getDouble(particle)));
        row.append('\t').append(f64(fields.motionX.getDouble(particle)));
        row.append('\t').append(f64(fields.motionY.getDouble(particle)));
        row.append('\t').append(f64(fields.motionZ.getDouble(particle)));
        row.append('\t').append(i32(fields.tex.getInt(particle)));
        row.append('\t').append(f32(fields.h.getFloat(particle)));
        row.append('\t').append(f32(fields.i.getFloat(particle)));
        row.append('\t').append(f32(fields.j.getFloat(particle)));
        row.append('\t').append(f32(fields.k.getFloat(particle)));
        row.append('\t').append(i32(fields.age.getInt(particle)));
        out.append(row).append('\n');
      }
    }
    return out.toString();
  }

  static String captureRender(StubWorld world, Fields fields) throws Exception {
    Method tick = xw.class.getMethod("w_");
    Method start = nw.class.getMethod("b");
    Method render = xw.class.getMethod("a", nw.class, float.class, float.class, float.class,
        float.class, float.class, float.class);
    Field countField = Fields.field(nw.class, "o");
    Field bufferField = Fields.field(nw.class, "g");
    Field inProgressField = Fields.field(nw.class, "w");
    nw tessellator = nw.a;
    StringBuilder out = new StringBuilder();
    int renderTicks = 0;
    out.append("#PARTICLES_RENDER 1 ").append(JAR_SHA).append('\n');
    out.append("#setup partial=").append(Float.toString(RENDER_PARTIAL))
        .append(" rotations=").append(Float.toString(RENDER_ROTATIONS[0]));
    for (int index = 1; index < RENDER_ROTATIONS.length; index++) {
      out.append(',').append(Float.toString(RENDER_ROTATIONS[index]));
    }
    out.append(" l=").append(Double.toString(RENDER_L)).append(" m=").append(Double.toString(RENDER_M))
        .append(" n=").append(Double.toString(RENDER_N)).append(" brightness=").append(Float.toString(1.0f)).append('\n');
    out.append("#row type tick int_count ints_hex\n");
    for (String type : TYPES) {
      for (int ticks : RENDER_TICKS) {
        seedMathRandom(0);
        pendingSeed = 0;
        Object particle = construct(type, world);
        verifyParticleRandom((sn) particle);
        for (int index = 0; index < ticks; index++) {
          tick.invoke(particle);
          renderTicks++;
        }
        xw.l = RENDER_L;
        xw.m = RENDER_M;
        xw.n = RENDER_N;
        inProgressField.setBoolean(tessellator, false);
        start.invoke(tessellator);
        render.invoke(particle, tessellator, RENDER_PARTIAL, RENDER_ROTATIONS[0], RENDER_ROTATIONS[1],
            RENDER_ROTATIONS[2], RENDER_ROTATIONS[3], RENDER_ROTATIONS[4]);
        int count = countField.getInt(tessellator);
        int[] buffer = (int[]) bufferField.get(tessellator);
        if (count <= 0 || count > buffer.length) throw new IllegalStateException("bad nw.o");
        StringBuilder ints = new StringBuilder();
        for (int index = 0; index < count; index++) {
          ints.append(String.format(Locale.ROOT, "%08x", buffer[index]));
        }
        out.append(type).append('\t').append(ticks).append('\t').append(count)
            .append('\t').append(ints).append('\n');
      }
    }
    renderTicksExecuted = renderTicks;
    return out.toString();
  }

  // ---------------------------------------------------------------- audit line

  static String classesText() {
    StringBuilder text = new StringBuilder();
    for (String[] item : CLASSES) text.append(item[0]).append(':').append(item[1]).append(',');
    return text.toString();
  }

  static String mapText(TreeMap<String, String> map) {
    StringBuilder text = new StringBuilder();
    for (String key : map.keySet()) {
      if (text.length() > 0) text.append(',');
      text.append(key).append(':').append(map.get(key));
    }
    return text.toString();
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 1) throw new IllegalArgumentException("ParticleOracle CLIENT_JAR");
      Path jar = Paths.get(args[0]).toRealPath();
      if (!hex(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
      guard(jar);

      // Static initializers of uu/ln and the tessellator may print; discard.
      PrintStream quiet = new PrintStream(bootstrap, true, "UTF-8");
      System.setOut(quiet);
      try {
        Class.forName("uu");
        Class.forName("ln");
        Class.forName("fd");
        Class.forName("nw");
      } finally {
        System.setOut(originalOut);
      }

      if (StubWorld.class.getDeclaredMethods().length != 8) {
        throw new IllegalStateException("StubWorld must override exactly eight fd methods");
      }
      StubWorld world = (StubWorld) UNSAFE.allocateInstance(StubWorld.class);
      Fields fields = new Fields();
      String nativeTsv = captureNative(world, fields);
      String spawnTsv = captureSpawn(world, fields);
      String renderTsv = captureRender(world, fields);
      String output = nativeTsv + spawnTsv + renderTsv;
      byte[] bytes = output.getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output);
      originalOut.flush();

      StringBuilder audit = new StringBuilder();
      audit.append("PARTICLES_AUDIT\t1");
      audit.append("\tjar=").append(JAR_SHA).append("\tjar_size=").append(Files.size(jar));
      audit.append("\tclasses=").append(classesText());
      audit.append("\tguard_classes=").append(guardClasses);
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(hex(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=").append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      audit.append("\ttypes=").append(String.join(",", TYPES));
      audit.append("\tseeds=0,1234");
      audit.append("\tticks_per_instance=").append(TICKS);
      audit.append("\tseeded_particles=").append(seededParticles);
      audit.append("\tnative_ticks=").append(executedTicks);
      audit.append("\trender_ticks_executed=").append(renderTicksExecuted);
      audit.append("\tstub_declared_methods=").append(StubWorld.class.getDeclaredMethods().length);
      audit.append("\tspawn_blocks=1,4,79");
      audit.append("\tspawn_per_block=").append(SPAWN_PER_BLOCK);
      audit.append("\trender_ticks=0,5");
      audit.append("\tmath_states=").append(mapText(mathStates));
      audit.append("\tbs_states=").append(mapText(hookStates));
      audit.append("\tstub_overrides=")
          .append("a(sn,eq):List;a(III)I;f(III):ln;e(III)I;a(IIIIII):Z;i(III):Z;c(III):F;a(IIII):F");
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
