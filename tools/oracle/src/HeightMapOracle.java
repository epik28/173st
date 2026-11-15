import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;

/** Bounded in-memory capture of Beta 1.7.3 incremental HeightMap edits. */
public final class HeightMapOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

  static void emit(String name, LightUpdateOracle.W world, int x, int y, int z, int oldHeight,
      int id) {
    lm chunk = world.c(x >> 4, z >> 4);
    System.out.printf("edit\t%s\t%d\t%d\t%d\t%d\t%d\t%d%n", name, x & 15, y,
        z & 15, oldHeight, id, chunk.h[(z & 15) * 16 + (x & 15)] & 255);
  }

  static void put(String name, LightUpdateOracle.W world, int x, int y, int z, int id)
      throws Exception {
    lm chunk = world.c(x >> 4, z >> 4);
    int oldHeight = chunk.h[(z & 15) * 16 + (x & 15)] & 255;
    world.a(x, y, z, id, 0);
    LightUpdateOracle.settle(world, x, y, z);
    emit(name, world, x, y, z, oldHeight, id);
  }

  static String sha(byte[] bytes) throws Exception {
    return java.util.HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IOException("usage: HeightMapOracle CLIENT_JAR");
    Path jar = Path.of(args[0]).toRealPath();
    if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR SHA-256");
    Path loaded = Path.of(lm.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!loaded.equals(jar)) throw new IOException("native lm class is not loaded from pinned JAR");

    PrintStream real = System.out;
    ByteArrayOutputStream startup = new ByteArrayOutputStream();
    System.setOut(new PrintStream(startup, true, StandardCharsets.UTF_8));
    LightUpdateOracle.W world;
    try {
      world = LightUpdateOracle.world();
    } finally {
      System.setOut(real);
    }
    String bootstrap = startup.toString(StandardCharsets.UTF_8);
    if (!bootstrap.equals("16 achievements\n151 recipes\n")) {
      throw new IOException("unexpected native initialization output: " + bootstrap.replace('\n', '|'));
    }

    System.out.println("# jar_sha256=" + JAR_SHA);
    System.out.println("# source=lm.a block edit -> lm.g column recompute; synthetic LightUpdateOracle world; no file backend");
    put("insert_y0", world, 2, 0, 11, 1);
    put("insert_y127", world, 2, 127, 11, 1);
    put("remove_y127", world, 2, 127, 11, 0);
    put("remove_y0", world, 2, 0, 11, 0);
    put("insert_lower", world, 11, 63, 2, 1);
    put("transparent_at_height", world, 11, 64, 2, 20);
    put("transparent_above", world, 11, 65, 2, 20);
    put("insert_new_top", world, 11, 66, 2, 1);
    put("remove_top", world, 11, 66, 2, 0);
    put("insert_base", world, 8, 40, 8, 1);
    put("second_top", world, 8, 45, 8, 1);
    put("replace_top_with_glass", world, 8, 45, 8, 20);
    put("remove_transparent_top", world, 8, 45, 8, 0);
  }
}
