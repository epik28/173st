import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Capture shapeless dye recipes over every slot pair in the native 3x3 grid. */
public final class TableDyeOracle {
  static final String SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  public static void main(String[] args) throws Exception {
    Path jar = Path.of(args[0]).toRealPath();
    if (!SHA.equals(HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)))) ||
        !jar.equals(Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath())) throw new IllegalArgumentException("wrong JAR");
    var out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    try { Class.forName("uu"); hk.a(); } finally { System.setOut(out); }
    System.out.println("first_id\tfirst_damage\tsecond_damage\tfirst_slot\tsecond_slot\tresult");
    for (int firstId : new int[]{35,351}) for (int a=0; a<16; a++) for (int b=0; b<16; b++)
      for (int first=0; first<9; first++) for (int second=0; second<9; second++) {
        if (first == second) continue;
        mq grid = new mq(new aa(new ix(null), true), 3, 3);
        grid.a(first, new iz(firstId, 1, a)); grid.a(second, new iz(351, 1, b));
        iz result = hk.a().a(grid);
        System.out.printf("%d\t%d\t%d\t%d\t%d\t%s%n", firstId, a, b, first, second,
          result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
      }
  }
}
