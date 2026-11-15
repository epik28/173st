import java.nio.file.*;
import java.security.*;
import java.util.HexFormat;

/** Capture native item icons and block-face textures for saplings/leaves. */
public final class LeafInventoryIconOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  public static void main(String[] args) throws Exception {
    Path jar = Path.of(args[0]).toRealPath();
    String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if (!hash.equals(JAR_SHA)) throw new IllegalStateException("wrong client JAR");
    var out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");
    System.setOut(out);
    System.out.println("# jar_sha256\t" + JAR_SHA);
    System.out.println("# id\tmetadata\titem_icon\tface0\tface1\tface2\tface3\tface4\tface5");
    for (int id : new int[] {6, 18}) for (int metadata = 0; metadata < 4; metadata++) {
      iz stack = new iz(id, 1, metadata);
      int[] tiles = new int[6];
      for (int face = 0; face < 6; face++) tiles[face] = uu.m[id].a(face, metadata);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d%n", id, metadata, stack.b(),
          tiles[0], tiles[1], tiles[2], tiles[3], tiles[4], tiles[5]);
    }
  }
}
