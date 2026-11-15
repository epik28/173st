import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import sun.misc.Unsafe;

/** Calls native game-over button construction and Respawn dispatch without rendering. */
public final class GameOverButtonsOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

  static final class SpyMinecraft extends net.minecraft.client.Minecraft {
    List<String> calls;

    SpyMinecraft() { super(null, null, null, 0, 0, false); }

    @Override public void a(mh screen) { }
    @Override public void a(boolean keepBed, int dimension) {
      calls.add("respawn\t" + keepBed + "\t" + dimension);
    }
    @Override public void a(da screen) {
      calls.add("screen\t" + (screen == null ? "null" : screen.getClass().getName()));
    }
    @Override public void a(fd world) { calls.add("world\t" + (world == null ? "null" : "non-null")); }
  }

  static Unsafe unsafe() throws Exception {
    Field field = Unsafe.class.getDeclaredField("theUnsafe");
    field.setAccessible(true);
    return (Unsafe) field.get(null);
  }

  static void set(Class<?> owner, Object target, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.set(target, value);
  }

  static void setInt(Class<?> owner, Object target, String name, int value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    field.setInt(target, value);
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256")
        .digest(Files.readAllBytes(Path.of(args[0])))).equals(JAR_SHA)) {
      throw new IllegalArgumentException("expected pinned Beta 1.7.3 client JAR");
    }

    Unsafe unsafe = unsafe();
    SpyMinecraft minecraft = (SpyMinecraft) unsafe.allocateInstance(SpyMinecraft.class);
    minecraft.calls = new ArrayList<>();
    set(net.minecraft.client.Minecraft.class, minecraft, "k", null);
    dc player = (dc) unsafe.allocateInstance(dc.class);
    set(dc.class, player, "b", minecraft);
    minecraft.h = player;

    ch screen = (ch) unsafe.allocateInstance(ch.class);
    set(da.class, screen, "b", minecraft);
    setInt(da.class, screen, "c", 854);
    setInt(da.class, screen, "d", 480);
    set(da.class, screen, "e", new ArrayList<>());
    screen.b();

    System.out.println("type\tid\tx\ty\twidth\theight\tlabel\tenabled");
    for (Object item : screen.e) {
      ke button = (ke) item;
      System.out.printf("button\t%d\t%d\t%d\t%d\t%d\t%s\t%b%n",
          button.f, button.c, button.d, 200, 20, button.e, button.g);
    }

    Method click = ch.class.getDeclaredMethod("a", ke.class);
    click.setAccessible(true);
    ke respawn = (ke) screen.e.get(0);
    click.invoke(screen, respawn);
    for (String call : minecraft.calls) System.out.println(call);
  }
}
