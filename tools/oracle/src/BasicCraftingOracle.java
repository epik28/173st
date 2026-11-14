import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Query a small 2x2 crafting corpus from the pinned client recipe manager. */
public final class BasicCraftingOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

    private static void emit(String name, aa container, int[] ids, int[] damage) {
        for (int i = 0; i < 4; i++) {
            container.a.a(i, ids[i] == 0 ? null : new iz(ids[i], 1, damage[i]));
        }
        iz result = container.b.f_(0);
        System.out.printf("%s\t%s%n", name, result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("expected client JAR path");
        Path jar = Path.of(args[0]).toRealPath();
        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!hash.equals(JAR_SHA) || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalStateException("wrong client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        try {
            Class.forName("uu");
            aa container = new aa(new ix(null), true);
            hk.a();
            System.setOut(out);
            System.out.println("case\tresult_id:count:damage");
            for (int damage = 0; damage < 4; damage++) {
                for (int slot = 0; slot < 4; slot++) {
                    int[] ids = new int[4], data = new int[4];
                    ids[slot] = 17; data[slot] = damage;
                    emit("log_" + damage + "_slot_" + slot, container, ids, data);
                }
            }
            emit("sticks_left", container, new int[]{5, 0, 5, 0}, new int[4]);
            emit("sticks_right", container, new int[]{0, 5, 0, 5}, new int[4]);
            emit("horizontal_planks", container, new int[]{5, 5, 0, 0}, new int[4]);
            emit("horizontal_planks_bottom", container, new int[]{0, 0, 5, 5}, new int[4]);
            emit("crafting_table", container, new int[]{5, 5, 5, 5}, new int[4]);
            emit("extra_item", container, new int[]{5, 3, 5, 0}, new int[4]);
        } finally { System.setOut(out); }
    }
}
