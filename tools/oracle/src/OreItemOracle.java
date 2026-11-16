import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
/** Block-item properties and GUI face textures from the pinned client. */
public final class OreItemOracle {
  private static final String SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  public static void main(String[] args) throws Exception {
    if (args.length != 1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(SHA)) throw new IllegalArgumentException("expected pinned client JAR");
    var out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("iz");
    out.println("id\tstack_limit\tmax_durability\tface0\tface1\tface2\tface3\tface4\tface5");
    for (int id : new int[]{12, 14, 15}) {
      iz item = new iz(id, 1, 0);
      out.printf(Locale.ROOT, "%d\t%d\t%d", id, item.c(), item.j());
      for (int face = 0; face < 6; face++) out.printf(Locale.ROOT, "\t%d", uu.m[id].a(face, 0));
      out.println();
    }
  }
}
