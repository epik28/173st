import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Captures wool-and-dye pairs from the original player crafting container. */
public final class WoolDyeOracle {
    private static final String SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

    public static void main(String[] args) throws Exception {
        Path jar = Path.of(args[0]).toRealPath();
        String sha = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!SHA.equals(sha) || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalArgumentException("wrong original client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        aa container;
        try { Class.forName("uu"); container = new aa(new ix(null), true); hk.a(); }
        finally { System.setOut(out); }
        System.out.println("wool_meta\tdye_meta\twool_slot\tdye_slot\tresult");
        for (int wool = 0; wool < 16; wool++) for (int dye = 0; dye < 16; dye++)
            for (int w = 0; w < 4; w++) for (int d = 0; d < 4; d++) {
                if (w == d) continue;
                for (int slot = 0; slot < 4; slot++) container.a.a(slot, null);
                container.a.a(w, new iz(35, 1, wool));
                container.a.a(d, new iz(351, 1, dye));
                iz result = container.b.f_(0);
                System.out.printf("%d\t%d\t%d\t%d\t%s%n", wool, dye, w, d,
                        result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
            }
    }
}
