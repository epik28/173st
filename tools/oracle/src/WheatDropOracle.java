import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Capture native block 59 harvests, spawned stacks and subsequent world RNG. */
public final class WheatDropOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  public static void main(String[] args) throws Exception {
    if (args.length != 1) throw new IllegalArgumentException("expected client JAR");
    Path jar = Path.of(args[0]).toRealPath();
    String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if (!JAR_SHA.equals(hash) || !Path.of(uu.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar)) throw new IllegalStateException("wrong client JAR");
    var out = System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    try { Class.forName("uu"); Class.forName("gm"); }
    finally { System.setOut(out); }
    System.out.println("#WHEAT_DROP_NATIVE\t1\t" + JAR_SHA);
    System.out.println("#metadata\tseed\titems_id:count:damage\tnext_world_int");
    for (int meta=0; meta<16; meta++) for (long seed=0; seed<128; seed++) {
      LightUpdateOracle.W world = LightUpdateOracle.world();
      world.b = new ArrayList<>(); world.r = new Random(seed); world.B = false;
      uu.m[59].a(world, 8, 10, 8, meta, 1.0f);
      StringJoiner items = new StringJoiner(",");
      for (Object value : world.b) {
        if (!(value instanceof hl entity)) throw new IllegalStateException("non-item drop");
        items.add(entity.a.c + ":" + entity.a.a + ":" + entity.a.h());
      }
      System.out.printf("%d\t%d\t%s\t%d%n", meta, seed, items.length() == 0 ? "-" : items, world.r.nextInt());
    }
  }
}
