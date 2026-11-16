import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Exhaustive two-dye combinations and positions in the native player grid. */
public final class DyeMixOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("expected client JAR path");
        Path jar = Path.of(args[0]).toRealPath();
        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!hash.equals(JAR_SHA) || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalStateException("wrong client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        aa container;
        try { Class.forName("uu"); container = new aa(new ix(null), true); hk.a(); }
        finally { System.setOut(out); }
        System.out.println("first_damage\tsecond_damage\tfirst_slot\tsecond_slot\tresult_id:count:damage");
        for (int first = 0; first < 16; first++) for (int second = 0; second < 16; second++)
            for (int a = 0; a < 4; a++) for (int b = 0; b < 4; b++) {
                if (a == b) continue;
                for (int i = 0; i < 4; i++) container.a.a(i, null);
                container.a.a(a, new iz(351, 1, first));
                container.a.a(b, new iz(351, 1, second));
                iz result = container.b.f_(0);
                System.out.printf("%d\t%d\t%d\t%d\t%s%n", first, second, a, b,
                    result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
            }
    }
}
