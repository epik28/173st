import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
import sun.misc.Unsafe;

/** Captures the native Beta sapling ray selection box for each metadata value. */
public final class SaplingRayShapeOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

  static final class World extends fd {
    int metadata;
    World() { super((wt)null, "unused", 0L); }
    @Override public int e(int x, int y, int z) { return metadata; }
  }

  static Unsafe unsafe() throws Exception {
    Field field = Unsafe.class.getDeclaredField("theUnsafe");
    field.setAccessible(true);
    return (Unsafe) field.get(null);
  }

  static String f32(float value) {
    return String.format(Locale.ROOT, "%08x", Float.floatToRawIntBits(value));
  }

  static String f64(double value) {
    return String.format(Locale.ROOT, "%016x", Double.doubleToRawLongBits(value));
  }

  static String row(uu sapling, World world, int metadata, Field[] bounds) throws Exception {
    world.metadata = metadata;
    // This native overload prepares metadata-dependent bounds and performs the
    // block's real ray intersection. Coordinates are chosen from the box center
    // after the first invocation so each of the six probes crosses the box.
    vf initial = sapling.a(world, 0, 0, 0,
        bt.b(-1.0, 0.5, 0.5), bt.b(2.0, 0.5, 0.5));
    double[] box = new double[6];
    for (int i = 0; i < bounds.length; i++) box[i] = bounds[i].getDouble(sapling);
    double cx = (box[0] + box[3]) * 0.5;
    double cy = (box[1] + box[4]) * 0.5;
    double cz = (box[2] + box[5]) * 0.5;
    double[][] rays = {
      {box[0] - 1, cy, cz, box[3] + 1, cy, cz},
      {box[3] + 1, cy, cz, box[0] - 1, cy, cz},
      {cx, box[1] - 1, cz, cx, box[4] + 1, cz},
      {cx, box[4] + 1, cz, cx, box[1] - 1, cz},
      {cx, cy, box[2] - 1, cx, cy, box[5] + 1},
      {cx, cy, box[5] + 1, cx, cy, box[2] - 1},
    };
    StringJoiner output = new StringJoiner("\t");
    output.add(Integer.toString(metadata));
    for (double value : box) output.add(f32((float)value));
    output.add(initial == null ? "miss" : "hit");
    output.add(sapling.e(world, 0, 0, 0) == null ? "none" : "present");
    for (double[] ray : rays) {
      vf hit = sapling.a(world, 0, 0, 0,
          bt.b(ray[0], ray[1], ray[2]), bt.b(ray[3], ray[4], ray[5]));
      if (hit == null) output.add("miss");
      else output.add(hit.e + "," + f64(hit.f.a) + "," + f64(hit.f.b) + "," + f64(hit.f.c));
    }
    return output.toString();
  }

  static byte[] capture(Path jar) throws Exception {
    String hash = HexFormat.of().formatHex(
        MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if (!JAR_SHA.equals(hash)) throw new IllegalArgumentException("wrong pinned client JAR");
    for (Class<?> type : List.of(uu.class, fd.class, bt.class, vf.class)) {
      Path source = Path.of(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if (!source.equals(jar)) throw new IllegalStateException("wrong class source: " + type.getName());
    }
    Field[] bounds = new Field[6];
    String[] names = {"bs", "bt", "bu", "bv", "bw", "bx"};
    for (int i = 0; i < names.length; i++) {
      bounds[i] = uu.class.getDeclaredField(names[i]);
      bounds[i].setAccessible(true);
    }
    PrintStream previous = System.out;
    System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu");
    uu sapling = uu.m[6];
    System.setOut(previous);
    World world = (World) unsafe().allocateInstance(World.class);
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    try (PrintStream out = new PrintStream(bytes, true, "US-ASCII")) {
      out.println("#SAPLING_RAY_SHAPE_NATIVE\t1\t" + JAR_SHA);
      out.println("#metadata\tmin_x_f32\tmin_y_f32\tmin_z_f32\tmax_x_f32\tmax_y_f32\tmax_z_f32\tcenter_probe\tphysical_collision_box\t+x\t-x\t+y\t-y\t+z\t-z");
      for (int metadata = 0; metadata < 16; metadata++) {
        out.println(row(sapling, world, metadata, bounds));
      }
    }
    return bytes.toByteArray();
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("SaplingRayShapeOracle CLIENT_JAR");
    Path jar = Path.of(args[0]).toRealPath();
    byte[] first = capture(jar);
    byte[] second = capture(jar);
    if (!Arrays.equals(first, second)) throw new AssertionError("native captures differ");
    System.out.write(first);
    System.err.println("{\"jar_sha256\":\"" + JAR_SHA
        + "\",\"metadata_cases\":16,\"ray_probes\":6,\"captures\":2"
        + ",\"repeat_identical\":true,\"world_constructor_calls\":0"
        + ",\"save_access\":false,\"native_method\":\"uu.a(fd,III,bt,bt)\"}");
  }
}
