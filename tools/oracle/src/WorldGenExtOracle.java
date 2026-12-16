import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

/**
 * WORLDGEN-EXT-001 native oracle: LargeBiomes (xa.a(1) -> ay -> jd) capture and
 * the Flat determination. Every terrain/climate call is made on classes loaded
 * from the pinned Beta 1.7.3 client JAR through reflection; no noise formula is
 * ported here. WorldGenOracle.java is reused unchanged (its source SHA is pinned
 * by the WORLDGEN-001 fixture). Java 8 source/API level only.
 */
public final class WorldGenExtOracle {
  static final String JAR_SHA = WorldGenOracle.JAR_SHA;
  static final String INPUT_HEADER = "WORLDGEN_EXT_INPUT\t1\tlarge";
  static final String NATIVE_HEADER_PREFIX = "WORLDGEN_EXT_NATIVE\t1\t" + JAR_SHA + "\tlarge\tay\tjd";
  static final String AUDIT_HEADER = "WORLDGEN_EXT_AUDIT\t1";
  static final String FLAT_LINE = "WORLDGEN_EXT_FLAT\t1\t" + JAR_SHA
      + "\tsupported=false\tworld_types=-1:wd,0:rh,1:ay,2:absent"
      + "\tflat_provider=none\tnether_provider=qn\tdimension=-1";

  static int xaTypeCalls, ayConstructors, jdConstructors, xvConstructors;
  static int chunkSeedResets, climateBiomeCalls, climateNoiseCalls;
  static int terrainPasses, surfacePasses, caveCalls, heightmapCalls;

  static List<WorldGenOracle.Input> parseExt(byte[] bytes) throws Exception {
    if (bytes.length == 0 || bytes[bytes.length - 1] != '\n')
      throw new IOException("ext input must be nonempty and LF terminated");
    for (byte value : bytes) {
      if ((value & 0x80) != 0 || value == '\r')
        throw new IOException("ext input must be ASCII with LF endings");
    }
    String text = new String(bytes, StandardCharsets.US_ASCII);
    int newline = text.indexOf('\n');
    if (newline < 0 || !text.substring(0, newline).equals(INPUT_HEADER))
      throw new IOException("ext input header must be exactly: " + INPUT_HEADER);
    return WorldGenOracle.parse(text.substring(newline + 1).getBytes(StandardCharsets.US_ASCII));
  }

  static WorldGenOracle.Capture captureLarge(WorldGenOracle.Input item) throws Exception {
    WorldGenOracle.World world = (WorldGenOracle.World) WorldGenOracle.syntheticWorld();
    world.selectedSeed = item.seed;
    WorldGenOracle.prepareWorld(world);

    Class<?> xaClass = Class.forName("xa");
    Object largeType = WorldGenOracle.call(xaClass, null, "a", new Class<?>[]{int.class},
        Integer.valueOf(1));
    if (!largeType.getClass().getName().equals("ay"))
      throw new IOException("xa.a(1) did not return the LargeBiomes type ay");
    xaTypeCalls++;
    ayConstructors++;
    WorldGenOracle.set(world, "t", largeType);
    WorldGenOracle.set(largeType, "a", world);

    WorldGenOracle.Stub stub = new WorldGenOracle.Stub();
    stub.world = world;
    WorldGenOracle.set(world, "v", stub);

    Class<?> xvClass = Class.forName("xv");
    Object manager = WorldGenOracle.construct(xvClass, new Class<?>[]{fd.class}, world);
    xvConstructors++;
    world.managerOverride = (xv) manager;
    WorldGenOracle.set(largeType, "b", manager);

    Object provider = WorldGenOracle.call(largeType.getClass(), largeType, "b", new Class<?>[]{});
    jdConstructors++;
    if (!provider.getClass().getName().equals("jd"))
      throw new IOException("ay.b() did not return the overworld provider jd");
    Class<?> providerClass = provider.getClass();

    int blockX = item.cx * 16;
    int blockZ = item.cz * 16;
    Class<?> kdClass = Class.forName("kd");
    Class<?> kdArrayClass = java.lang.reflect.Array.newInstance(kdClass, 0).getClass();
    Object biomes = java.lang.reflect.Array.newInstance(kdClass, 256);
    WorldGenOracle.call(xvClass, manager, "a",
        new Class<?>[]{kdArrayClass, int.class, int.class, int.class, int.class},
        biomes, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16),
        Integer.valueOf(16));
    climateBiomeCalls++;
    double[] climate = (double[]) WorldGenOracle.call(xvClass, manager, "a",
        new Class<?>[]{double[].class, int.class, int.class, int.class, int.class},
        null, Integer.valueOf(blockX), Integer.valueOf(blockZ), Integer.valueOf(16),
        Integer.valueOf(16));
    climateNoiseCalls++;

    java.util.Random random = (java.util.Random) WorldGenOracle.get(provider, "j");
    random.setSeed(item.cx * 341873128712L + item.cz * 132897987541L);
    chunkSeedResets++;

    byte[] blocks = new byte[32768];
    WorldGenOracle.call(providerClass, provider, "a",
        new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass, double[].class},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes, climate);
    terrainPasses++;
    WorldGenOracle.call(providerClass, provider, "a",
        new Class<?>[]{int.class, int.class, byte[].class, kdArrayClass},
        Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks, biomes);
    surfacePasses++;

    Class<?> fvClass = Class.forName("fv");
    Object caves = WorldGenOracle.get(provider, "u");
    WorldGenOracle.call(fvClass, caves, "a",
        new Class<?>[]{Class.forName("cl"), fd.class, int.class, int.class, byte[].class},
        stub, world, Integer.valueOf(item.cx), Integer.valueOf(item.cz), blocks);
    caveCalls++;

    Class<?> lmClass = Class.forName("lm");
    Object chunk = WorldGenOracle.construct(lmClass,
        new Class<?>[]{fd.class, byte[].class, int.class, int.class},
        world, blocks, Integer.valueOf(item.cx), Integer.valueOf(item.cz));
    WorldGenOracle.call(lmClass, chunk, "c", new Class<?>[]{});
    heightmapCalls++;

    if (WorldGenOracle.get(world, "v") != stub)
      throw new IOException("fd.v was replaced by the generator");
    if (WorldGenOracle.worldConstructors != 0 || WorldGenOracle.syntheticFdCtorCalls != 0
        || WorldGenOracle.saveApiCalls != 0)
      throw new IOException("forbidden native constructor or save access");

    byte[] metadata = (byte[]) WorldGenOracle.get(WorldGenOracle.get(chunk, "e"), "a");
    byte[] height = (byte[]) WorldGenOracle.get(chunk, "h");
    byte[] biomeIds = new byte[256];
    String[] biomeNames = new String[256];
    for (int i = 0; i < 256; i++) {
      Object column = java.lang.reflect.Array.get(biomes, i);
      Object id = WorldGenOracle.field(kdClass, "r").get(column);
      biomeIds[i] = ((Integer) id).byteValue();
      biomeNames[i] = (String) WorldGenOracle.field(kdClass, "n").get(column);
    }

    double[] temperature = (double[]) WorldGenOracle.get(manager, "a");
    double[] rainfall = (double[]) WorldGenOracle.get(manager, "b");
    double[] mixing = (double[]) WorldGenOracle.get(manager, "c");
    double[] g = (double[]) WorldGenOracle.get(provider, "g");
    double[] h = (double[]) WorldGenOracle.get(provider, "h");
    double[] d = (double[]) WorldGenOracle.get(provider, "d");
    double[] e = (double[]) WorldGenOracle.get(provider, "e");
    double[] f = (double[]) WorldGenOracle.get(provider, "f");
    if (blocks.length != 32768 || metadata.length != 16384 || height.length != 256
        || temperature.length != 256 || rainfall.length != 256 || mixing.length != 256
        || g.length == 0 || g.length != h.length
        || d.length != e.length || e.length != f.length
        || d.length % g.length != 0)
      throw new IOException("unexpected native array length: blocks=" + blocks.length
          + " metadata=" + metadata.length + " height=" + height.length
          + " temp=" + temperature.length + " rain=" + rainfall.length
          + " mix=" + mixing.length + " g=" + g.length + " h=" + h.length
          + " d=" + d.length + " e=" + e.length + " f=" + f.length);

    String[] names = {"block_ids", "metadata", "height", "biome_ids", "temperature",
                      "rainfall", "mixing", "noise_g", "noise_h", "noise_d", "noise_e",
                      "noise_f"};
    String[][] values = new String[names.length][];
    byte[][] raw = new byte[names.length][];
    raw[0] = blocks; values[0] = new String[]{WorldGenOracle.hex(blocks)};
    raw[1] = metadata; values[1] = new String[]{WorldGenOracle.hex(metadata)};
    raw[2] = height; values[2] = new String[]{WorldGenOracle.hex(height)};
    raw[3] = biomeIds; values[3] = new String[]{WorldGenOracle.hex(biomeIds)};
    raw[4] = WorldGenOracle.bitsBytes(temperature); values[4] = new String[]{WorldGenOracle.bitsHexOnly(temperature)};
    raw[5] = WorldGenOracle.bitsBytes(rainfall); values[5] = new String[]{WorldGenOracle.bitsHexOnly(rainfall)};
    raw[6] = WorldGenOracle.bitsBytes(mixing); values[6] = new String[]{WorldGenOracle.bitsHexOnly(mixing)};
    raw[7] = WorldGenOracle.bitsBytes(g); values[7] = new String[]{WorldGenOracle.bitsHexOnly(g)};
    raw[8] = WorldGenOracle.bitsBytes(h); values[8] = new String[]{WorldGenOracle.bitsHexOnly(h)};
    raw[9] = WorldGenOracle.bitsBytes(d); values[9] = new String[]{WorldGenOracle.bitsHexOnly(d)};
    raw[10] = WorldGenOracle.bitsBytes(e); values[10] = new String[]{WorldGenOracle.bitsHexOnly(e)};
    raw[11] = WorldGenOracle.bitsBytes(f); values[11] = new String[]{WorldGenOracle.bitsHexOnly(f)};

    ByteArrayOutputStream all = new ByteArrayOutputStream();
    for (byte[] array : raw) all.write(array);
    return new WorldGenOracle.Capture(item.id, names, values, raw, biomeNames,
        WorldGenOracle.sha(all.toByteArray()));
  }

  static void flat() throws Exception {
    Class<?> xaClass = Class.forName("xa");
    Object minusOne = WorldGenOracle.call(xaClass, null, "a", new Class<?>[]{int.class},
        Integer.valueOf(-1));
    Object zero = WorldGenOracle.call(xaClass, null, "a", new Class<?>[]{int.class},
        Integer.valueOf(0));
    Object one = WorldGenOracle.call(xaClass, null, "a", new Class<?>[]{int.class},
        Integer.valueOf(1));
    Object two = WorldGenOracle.call(xaClass, null, "a", new Class<?>[]{int.class},
        Integer.valueOf(2));
    if (!minusOne.getClass().getName().equals("wd")
        || !zero.getClass().getName().equals("rh")
        || !one.getClass().getName().equals("ay")
        || two != null)
      throw new IOException("xa.a(int) world-type mapping differs from javap evidence");
    System.err.print(FLAT_LINE + "\n");
    System.err.flush();
    System.exit(3);
  }

  public static void main(String[] args) {
    PrintStream originalOut = System.out;
    ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    try {
      if (args.length != 2)
        throw new IllegalArgumentException("WorldGenExtOracle CLIENT_JAR large|flat");
      Path jar = WorldGenOracle.realPath(args[0]);
      String mode = args[1];
      if (!mode.equals("large") && !mode.equals("flat"))
        throw new IllegalArgumentException("mode must be large or flat");
      System.setOut(new PrintStream(bootstrap, true, "UTF-8"));
      WorldGenOracle.guard(jar);
      // Touch the original block registry while stdout is suppressed: its static
      // initializer prints achievements/recipes on the original JVM.
      Class.forName("uu");
      if (mode.equals("flat")) {
        System.setOut(originalOut);
        flat();
        return;
      }
      byte[] inputBytes = WorldGenOracle.readAll(System.in);
      List<WorldGenOracle.Input> cases = parseExt(inputBytes);
      List<WorldGenOracle.Capture> captures = new ArrayList<WorldGenOracle.Capture>(cases.size());
      for (WorldGenOracle.Input item : cases) captures.add(captureLarge(item));
      System.setOut(originalOut);

      StringBuilder output = new StringBuilder();
      output.append(NATIVE_HEADER_PREFIX).append("\tcases=").append(cases.size())
          .append("\trows=").append(cases.size() * 6).append('\n');
      StringBuilder arraySha = new StringBuilder();
      for (WorldGenOracle.Capture capture : captures) {
        WorldGenOracle.Input item = null;
        for (WorldGenOracle.Input candidate : cases)
          if (candidate.id.equals(capture.id)) { item = candidate; break; }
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
              .append('\t').append(WorldGenOracle.sha(capture.raw[i])).append('\n');
        }
        for (int i = 0; i < capture.names.length; i++) {
          arraySha.append("WORLDGEN_ARRAY_SHA\t").append(capture.id).append('\t')
              .append(capture.names[i]).append('\t')
              .append(WorldGenOracle.sha(capture.raw[i])).append('\n');
        }
        arraySha.append("WORLDGEN_BIOME_NAMES\t").append(capture.id);
        for (String name : capture.biomeNames) arraySha.append('\t').append(name);
        arraySha.append('\n');
      }
      byte[] outputBytes = output.toString().getBytes(StandardCharsets.US_ASCII);
      originalOut.print(output.toString());
      originalOut.flush();

      StringBuilder hashes = new StringBuilder();
      for (String[] item : WorldGenOracle.CLASSES)
        hashes.append(item[0]).append(':').append(item[1]).append(',');
      String codeSource = Class.forName("xv").getProtectionDomain().getCodeSource()
          .getLocation().toURI().toASCIIString();
      StringBuilder audit = new StringBuilder();
      audit.append(AUDIT_HEADER);
      audit.append("\tjar=").append(JAR_SHA).append("\tcode_source=").append(codeSource);
      audit.append("\tclasses=").append(hashes);
      audit.append("\tworld_type=xa.a(1):ay\tprovider=ay.b():jd");
      audit.append("\tworld_constructors=").append(WorldGenOracle.worldConstructors);
      audit.append("\tsynthetic_fd_ctor_calls=").append(WorldGenOracle.syntheticFdCtorCalls);
      audit.append("\tsave_access=false\tsave_api_calls=").append(WorldGenOracle.saveApiCalls);
      audit.append("\tcase_count=").append(cases.size());
      audit.append("\txa_type_calls=").append(xaTypeCalls);
      audit.append("\tay_constructors=").append(ayConstructors);
      audit.append("\tjd_constructors=").append(jdConstructors);
      audit.append("\txv_constructors=").append(xvConstructors);
      audit.append("\tchunk_seed_resets=").append(chunkSeedResets);
      audit.append("\txv_biome_calls=").append(climateBiomeCalls);
      audit.append("\txv_climate_calls=").append(climateNoiseCalls);
      audit.append("\tjd_terrain_calls=").append(terrainPasses);
      audit.append("\tjd_surface_calls=").append(surfacePasses);
      audit.append("\tcave_calls=").append(caveCalls);
      audit.append("\theightmap_calls=").append(heightmapCalls);
      audit.append("\tfd_s_reads=").append(WorldGenOracle.seedReads);
      audit.append("\tfd_a_reads=").append(WorldGenOracle.worldACalls);
      audit.append("\tstub_chunk_reads=").append(WorldGenOracle.stubChunkReads);
      audit.append("\tstub_chunk_creates=").append(WorldGenOracle.stubChunkCreates);
      audit.append("\tstub_other_calls=").append(WorldGenOracle.stubOtherCalls);
      audit.append("\treflective_native_calls=").append(WorldGenOracle.reflectiveNativeCalls);
      audit.append("\tper_array_sha_rows=").append(captures.size() * 12);
      audit.append("\tbiome_name_rows=").append(captures.size());
      audit.append("\toutput_sha256=").append(WorldGenOracle.sha(outputBytes));
      audit.append("\tbootstrap_bytes=").append(bootstrap.size());
      audit.append("\tbootstrap_sha=").append(WorldGenOracle.sha(bootstrap.toByteArray()));
      audit.append("\tbootstrap_base64=")
          .append(Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      System.err.print(arraySha.toString());
      System.err.println(audit.toString());
      System.err.flush();
    } catch (Throwable failure) {
      System.setOut(originalOut);
      failure.printStackTrace(System.err);
      System.exit(1);
    }
  }
}
