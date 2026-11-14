import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;
import sun.misc.Unsafe;

/** Native item tick in an instrumented empty world with controlled movement. */
public final class ItemTickOracle {
  static String bits(double value) { return Long.toHexString(Double.doubleToRawLongBits(value)); }
  static final class World extends fd {
    int floorId;
    World() { super((wt)null, "unused", 0L); }
    @Override public ln f(int x, int y, int z) { return ln.a; }
    @Override public int a(int x, int y, int z) { return floorId; }
  }
  static final class Item extends hl {
    boolean landed;
    double dx, dy, dz;
    Item(World w) { super(w, 0, 10, 0, new iz(1, 1, 0)); }
    @Override public void U() {} // isolate item-specific motion from generic entity effects
    @Override protected boolean c(double x, double y, double z) { return false; }
    @Override public void b(double x, double y, double z) {
      dx = x; dy = y; dz = z;
      aX = landed;
      if (landed) aQ = 0; // controlled collision with a horizontal floor
    }
  }
  public static void main(String[] args) throws Exception {
    if (args.length != 1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA)) throw new IllegalArgumentException("expected pinned client JAR");
    Field f = Unsafe.class.getDeclaredField("theUnsafe"); f.setAccessible(true);
    World world = (World)((Unsafe)f.get(null)).allocateInstance(World.class);
    java.io.PrintStream out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("ln");
    System.setOut(out);
    System.out.println("age\tdelay\tground\tfloor\tvx\tvy\tvz\tdx\tdy\tdz\tout_vx\tout_vy\tout_vz\tout_age\tout_delay\tremoved");
    for(int age : new int[]{0, 5998, 5999, 6000})
      for(int delay : new int[]{-1, 0, 1, 10})
        for(boolean ground : new boolean[]{false, true})
          for(int floor : new int[]{0, 1, 79}) {
            Item item = new Item(world); item.b = age; item.c = delay; item.landed = ground;
            item.aP = 0.31; item.aQ = -0.12; item.aR = -0.27; world.floorId = floor;
            item.w_();
            System.out.printf("%d\t%d\t%b\t%d\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%d\t%d\t%b%n", age, delay, ground, floor,
              bits(0.31), bits(-0.12), bits(-0.27),
              bits(item.dx), bits(item.dy), bits(item.dz),
              bits(item.aP), bits(item.aQ), bits(item.aR), item.b, item.c, item.be);
          }
  }
}
