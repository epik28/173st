import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Query fixed 3x3 recipe inputs from the original Beta recipe manager. */
public final class TableCombatCraftingOracle {
    private static final String SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";

    private static void emit(String name, int[] ids) {
        emit(name, ids, new int[9]);
    }
    private static void emit(String name, int[] ids, int[] metadata) {
        mq grid = new mq(new aa(new ix(null), true), 3, 3);
        for (int i = 0; i < ids.length; i++) {
            if (ids[i] != 0) grid.a(i, new iz(ids[i], 1, metadata[i]));
        }
        iz result = hk.a().a(grid);
        StringBuilder cells = new StringBuilder();
        for (int i = 0; i < ids.length; i++) {
            if (i > 0) cells.append(',');
            cells.append(ids[i]);
        }
        System.out.printf("%s\t%s\t%s%n", name, cells,
                result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("expected client JAR path");
        Path jar = Path.of(args[0]).toRealPath();
        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!hash.equals(SHA) || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalStateException("wrong client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        try { Class.forName("uu"); hk.a(); } finally { System.setOut(out); }
        System.out.println("case\tgrid_ids\tresult_id:count:damage");
        emit("arrow_left", new int[]{318,0,0,280,0,0,288,0,0});
        emit("arrow_middle", new int[]{0,318,0,0,280,0,0,288,0});
        emit("arrow_right", new int[]{0,0,318,0,0,280,0,0,288});
        emit("arrow_backwards", new int[]{288,0,0,280,0,0,318,0,0});
        emit("arrow_extra", new int[]{318,1,0,280,0,0,288,0,0});
        emit("fishing_rod", new int[]{0,0,280,0,280,287,280,0,287});
        emit("fishing_rod_mirrored", new int[]{280,0,0,287,280,0,287,0,280});
        emit("fishing_rod_missing", new int[]{0,0,280,0,280,287,280,0,0});
        emit("fishing_rod_extra", new int[]{1,0,280,0,280,287,280,0,287});
    }
}
