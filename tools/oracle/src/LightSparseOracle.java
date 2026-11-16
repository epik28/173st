import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;

/** Native light region on the exact synthetic two-chunk relight unit-test prestate. */
public final class LightSparseOracle {
  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("usage: LightSparseOracle CLIENT_JAR");
    Path jar = Path.of(args[0]).toRealPath();
    if (!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IllegalArgumentException("wrong client JAR");
    for (Class<?> c : new Class<?>[]{fd.class, lm.class, wi.class, eb.class, st.class})
      if (!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
        throw new IllegalArgumentException("native class outside pinned JAR");
    PrintStream output = System.out;
    System.setOut(new PrintStream(new ByteArrayOutputStream(), true, StandardCharsets.UTF_8));
    try {
      LightUpdateOracle.W w = LightUpdateOracle.world();
      w.chunks.keySet().removeIf(k -> k != LightUpdateOracle.key(-1, 0) && k != LightUpdateOracle.key(0, 0));
      for (lm c : w.chunks.values()) c.f = new wi(32768);
      w.a(eb.a, -3, 0, 4, -1, 127, 6);
      int guard = 0;
      while (w.j()) if (++guard > 1000) throw new IllegalStateException("native light queue did not settle");
      byte[] sky = new byte[65536];
      int index = 0, negative = 0, nonnegative = 0;
      for (int x = -16; x < 16; x++) for (int y = 0; y < 128; y++) for (int z = 0; z < 16; z++) {
        int value = w.c(x >> 4, 0).f.a(x & 15, y, z);
        sky[index++] = (byte) value;
        if (value != 0) { if (x < 0) negative++; else nonnegative++; }
      }
      output.printf("sky_sha256\t%s\nnegative_nonzero\t%d\nnonnegative_nonzero\t%d\nminus1_64_5\t%d\nzero_64_5\t%d\n",
        LightUpdateOracle.shaBytes(sky), negative, nonnegative,
        w.c(-1, 0).f.a(15, 64, 5), w.c(0, 0).f.a(0, 64, 5));
    } finally { System.setOut(output); }
  }
}
