import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Original recipe results for armor, including empty slots and bad inputs. */
public final class TableArmorCraftingOracle {
    public static void main(String[] args) throws Exception {
        Path jar = Path.of(args[0]).toRealPath();
        String digest = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!digest.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
                || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalStateException("wrong client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        try { Class.forName("uu"); hk.a(); } finally { System.setOut(out); }
        System.out.println("material\tshape\tx\ty\textra\tresult");
        String[][] patterns = {{"###", "# #"}, {"# #", "###", "###"}, {"###", "# #", "# #"}, {"# #", "# #"}};
        for (int material : new int[]{334, 265, 264, 266}) for (int shape = 0; shape < patterns.length; shape++) {
            String[] pattern = patterns[shape];
            for (int y = 0; y <= 3 - pattern.length; y++) for (int extra = 0; extra <= 1; extra++) {
                mq grid = new mq(new aa(new ix(null), true), 3, 3);
                for (int dy = 0; dy < pattern.length; dy++) for (int x = 0; x < 3; x++)
                    if (pattern[dy].charAt(x) == '#') grid.a((y + dy) * 3 + x, new iz(material, 1, 0));
                if (extra == 1) {
                    for (int i = 0; i < 9; i++) if (grid.a(i % 3, i / 3) == null) { grid.a(i, new iz(1, 1, 0)); break; }
                }
                iz result = hk.a().a(grid);
                System.out.printf("%d\t%d\t0\t%d\t%d\t%s%n", material, shape, y, extra,
                    result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
            }
        }
    }
}
