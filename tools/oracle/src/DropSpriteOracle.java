import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Calls original bb dropped-item entity renderer and records the native sprite branch. */
public final class DropSpriteOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String sha(byte[] data) throws Exception {
    return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(data));
  }
  static String classSha(Class<?> type) throws Exception {
    try (InputStream in = type.getResourceAsStream("/" + type.getName() + ".class")) {
      return sha(in.readAllBytes());
    }
  }
  static void requireJar(Class<?> type, Path jar) throws Exception {
    Path source = Path.of(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if (!source.equals(jar)) throw new IOException("class not loaded from pinned JAR: " + type.getName());
  }
  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("usage: DropSpriteOracle pinned-client.jar");
    Path jar = Path.of(args[0]).toRealPath();
    if (!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong client JAR");
    for (Class<?> type : new Class<?>[]{bb.class, hl.class, sn.class}) requireJar(type, jar);

    th camera = new th();
    camera.e = new ji();
    camera.i = 37.5f;
    bb renderer = new bb();
    Field cameraField = bw.class.getDeclaredField("b");
    cameraField.setAccessible(true);
    cameraField.set(renderer, camera);
    // Disable world-dependent vertex coloring; the sprite path still calls the
    // original renderer, atlas selection, GL transforms, and tessellator geometry.
    renderer.a = false;
    hl entity = new hl(null, 0.0, 0.0, 0.0, new iz(318, 1, 6));
    entity.b = 37;
    entity.d = 0.625f;

    System.out.println("# jar_sha256\t" + JAR_SHA);
    for (Class<?> type : new Class<?>[]{bb.class, hl.class, sn.class})
      System.out.println("# class_sha256\t" + type.getName() + "\t" + classSha(type));
    System.out.println("# case\titem_id\tmetadata\tage\tphase\tx\ty\tz\tpartial\tcamera_yaw");
    System.out.printf("case\t318\t0\t37\t%a\t%a\t%a\t%a\t%a\t%a%n", entity.d, 2.25f, 3.0f, -1.5f, 0.25f, camera.i);
    renderer.a(entity, 2.25, 3.0, -1.5, 0.0f, 0.25f);
  }
}
