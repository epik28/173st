import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;
import sun.misc.Unsafe;

/** Constructor properties and sampled random bounds of native item entities. */
public final class ItemSpawnOracle {
  static String bits(double d) { return Long.toHexString(Double.doubleToRawLongBits(d)); }
  public static void main(String[] args) throws Exception {
    if (args.length != 1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA)) throw new IllegalArgumentException("expected pinned client JAR");
    Field f = Unsafe.class.getDeclaredField("theUnsafe"); f.setAccessible(true);
    fd world = (fd)((Unsafe)f.get(null)).allocateInstance(fd.class);
    java.io.PrintStream out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream())); Class.forName("uu"); System.setOut(out);
    System.out.println("x\ty\tz\tminx\tminy\tminz\tmaxx\tmaxy\tmaxz\ty_velocity\tage\tdelay\trandom_in_bounds");
    for (double x : new double[]{0.0, -17.25}) {
      double y = 20.0, z = 2.0;
      boolean bounded = true;
      hl first = null;
      for (int i = 0; i < 1024; i++) {
        hl item = new hl(world, x, y, z, new iz(1, 1, 0));
        if (first == null) first = item;
        bounded &= item.aP >= -0.100000002 && item.aP <= 0.100000002 && item.aR >= -0.100000002 && item.aR <= 0.100000002 && item.aS >= 0.0f && item.aS <= 360.0f && item.d >= 0.0f && item.d <= 6.283186f;
      }
      System.out.printf("%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%d\t%d\t%b%n", bits(x), bits(y), bits(z), bits(first.aW.a), bits(first.aW.b), bits(first.aW.c), bits(first.aW.d), bits(first.aW.e), bits(first.aW.f), bits(first.aQ), first.b, first.c, bounded);
    }
  }
}
