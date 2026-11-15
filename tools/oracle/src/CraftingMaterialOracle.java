import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Capture additional bounded 2x2 recipes from the pinned Beta 1.7.3 client. */
public final class CraftingMaterialOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static aa container;

    private static String slots(int[] ids, int[] damage) {
        StringBuilder value = new StringBuilder();
        for (int i = 0; i < 4; i++) {
            if (i != 0) value.append(',');
            if (ids[i] == 0) value.append('-');
            else value.append(ids[i]).append(":1:").append(damage[i]);
        }
        return value.toString();
    }

    private static void emit(String name, int[] ids, int[] damage) {
        for (int i = 0; i < 4; i++) {
            container.a.a(i, ids[i] == 0 ? null : new iz(ids[i], 1, damage[i]));
        }
        iz result = container.b.f_(0);
        System.out.printf("%s\t%s\t%s%n", name, slots(ids, damage),
                result == null ? "-" : result.c + ":" + result.a + ":" + result.i());
    }

    private static int[] noDamage() { return new int[4]; }

    public static void main(String[] args) throws Exception {
        if (args.length < 1 || args.length > 2 || (args.length == 2 && !args[1].equals("--limits")))
            throw new IllegalArgumentException("expected client JAR path [--limits]");
        Path jar = Path.of(args[0]).toRealPath();
        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
        if (!hash.equals(JAR_SHA) || !Path.of(aa.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
            throw new IllegalStateException("wrong client JAR or classpath");
        var out = System.out;
        System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
        try {
            Class.forName("uu");
            container = new aa(new ix(null), true);
            hk.a();
        } finally { System.setOut(out); }
        if (args.length == 2) {
            System.out.println("item_id\tmax_stack");
            System.out.printf("50\t%d%n", new iz(50, 1, 0).c());
            System.out.printf("280\t%d%n", new iz(280, 1, 0).c());
            return;
        }
        System.out.println("case\tslots_id:count:damage\tresult_id:count:damage");
        for (int slot = 0; slot < 4; slot++) {
            int[] ids = new int[4]; ids[slot] = 352;
            emit("bone_" + slot, ids, noDamage());
            ids[slot] = 351;
            int[] metadata = new int[4]; metadata[slot] = 15;
            emit("bone_meal_" + slot, ids, metadata);
        }
        emit("string_square", new int[]{287, 287, 287, 287}, noDamage());
        emit("string_missing", new int[]{287, 287, 287, 0}, noDamage());
        emit("string_bad_damage", new int[]{287, 287, 287, 287}, new int[]{0,0,0,1});
        emit("bone_extra", new int[]{352, 352, 0, 0}, noDamage());
        emit("bone_extra_other", new int[]{352, 0, 0, 287}, noDamage());
        emit("bone_bad_damage", new int[]{352, 0, 0, 0}, new int[]{1,0,0,0});
    }
}
