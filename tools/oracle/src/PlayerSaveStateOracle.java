import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;
import java.util.Map;
import sun.misc.Unsafe;

/** Captures native player serialization into in-memory level.dat Player NBT. */
public final class PlayerSaveStateOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

  static final class World extends fd {
    World() { super((wt) null, "unused", 0L); throw new AssertionError(); }
  }

  static final class Player extends gs {
    Player(fd world) { super(world); }
    @Override public void v() { }
  }

  static ij tag(nu compound, String name) throws Exception {
    Field field = nu.class.getDeclaredField("a");
    field.setAccessible(true);
    return (ij) ((Map<?, ?>) field.get(compound)).get(name);
  }

  static String bits(double value) {
    return String.format("%016x", Double.doubleToRawLongBits(value));
  }

  static int listElementType(sp list) throws Exception {
    Field field = sp.class.getDeclaredField("b");
    field.setAccessible(true);
    return field.getByte(list) & 255;
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("PlayerSaveStateOracle CLIENT_JAR");
    Path jar = Path.of(args[0]).toRealPath();
    String hash = HexFormat.of().formatHex(
        MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if (!hash.equals(JAR_SHA)) throw new IllegalArgumentException("wrong pinned client JAR");
    for (Class<?> type : new Class<?>[] {sn.class, ls.class, gs.class, fd.class, ei.class,
        nu.class, sp.class, sz.class, iz.class}) {
      if (!Path.of(type.getProtectionDomain().getCodeSource().getLocation().toURI())
          .toRealPath().equals(jar)) {
        throw new IllegalStateException("native class loaded outside pinned JAR: " + type.getName());
      }
    }

    PrintStream realOut = System.out;
    System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu");
    System.setOut(realOut);

    Field unsafeField = Unsafe.class.getDeclaredField("theUnsafe");
    unsafeField.setAccessible(true);
    Unsafe unsafe = (Unsafe) unsafeField.get(null);
    fd world = (fd) unsafe.allocateInstance(World.class);
    world.x = new ei(0L, "player-save-state-oracle");
    Player player = new Player(world);
    player.e(-0.1, 65.0, 16.1);
    player.Y = 17;
    player.bz = 321;
    player.bv = -80;
    player.c.a(0, new iz(1, 5, 0));
    player.c.a(35, new iz(17, 2, 3));
    player.c.b[0] = new iz(298, 1, 7);

    nu saved = new nu();
    player.d(saved);
    System.out.println("# native player saver: sn.d -> ls.b -> gs.b; memory-only synthetic player");
    sp position = saved.l("Pos");
    System.out.println("list\tPos\t" + listElementType(position) + "\t" + position.c());
    for (int index = 0; index < position.c(); index++) {
      sz coordinate = (sz) position.a(index);
      System.out.println("pos\t" + index + "\t" + (coordinate.a() & 255) + "\t" + bits(coordinate.a));
    }
    for (String name : new String[] {"Health", "Air", "Fire"}) {
      System.out.println("short\t" + name + "\t" + (tag(saved, name).a() & 255) + "\t" + saved.d(name));
    }
    sp inventory = saved.l("Inventory");
    System.out.println("list\tInventory\t" + listElementType(inventory) + "\t" + inventory.c());
    for (int index = 0; index < inventory.c(); index++) {
      nu stack = (nu) inventory.a(index);
      String[] fields = {"Slot", "id", "Count", "Damage"};
      StringBuilder row = new StringBuilder("item");
      for (String field : fields) {
        row.append('\t').append((tag(stack, field).a() & 255)).append('\t');
        row.append(switch (field) {
          case "Slot", "Count" -> stack.c(field);
          case "id", "Damage" -> stack.d(field);
          default -> throw new AssertionError(field);
        });
      }
      System.out.println(row);
    }
  }
}
