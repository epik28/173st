import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Capture additional bounded 2x2 recipes from the pinned Beta 1.7.3 client. */
public final class BasicCraftingExtensionOracle {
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
        // Keep the initialized native container while hiding only its bootstrap output.
        System.out.println("case\tslots_id:count:damage\tresult_id:count:damage");
        // The recipe manager belongs to the container; route all emitted cases through it.
        emit("torch_coal_left", new int[]{263, 0, 280, 0}, noDamage());
        emit("torch_coal_right", new int[]{0, 263, 0, 280}, noDamage());
        emit("torch_charcoal_left", new int[]{263, 0, 280, 0}, new int[]{1, 0, 0, 0});
        emit("torch_charcoal_right", new int[]{0, 263, 0, 280}, new int[]{0, 1, 0, 0});
        emit("torch_reversed", new int[]{280, 0, 263, 0}, noDamage());
        emit("torch_horizontal", new int[]{263, 280, 0, 0}, noDamage());
        emit("torch_extra", new int[]{263, 0, 280, 5}, noDamage());
        // Common utility recipes whose complete 2x2 arrangement fits the inventory grid.
        emit("planks_to_sticks_left", new int[]{5, 0, 5, 0}, noDamage());
        emit("planks_to_sticks_right", new int[]{0, 5, 0, 5}, noDamage());
        emit("planks_to_sticks_horizontal", new int[]{5, 5, 0, 0}, noDamage());
        emit("planks_to_sticks_bottom", new int[]{0, 0, 5, 5}, noDamage());
        emit("planks_to_sticks_extra", new int[]{5, 0, 5, 5}, noDamage());
        emit("planks_to_sticks_mixed_damage", new int[]{5, 0, 5, 0}, new int[]{0, 0, 1, 0});
        emit("planks_to_sticks_meta0", new int[]{5, 0, 5, 0}, noDamage());
        emit("planks_to_sticks_meta1", new int[]{5, 0, 5, 0}, new int[]{1, 0, 1, 0});
        emit("planks_to_sticks_meta2", new int[]{5, 0, 5, 0}, new int[]{2, 0, 2, 0});
        emit("planks_to_sticks_meta3", new int[]{5, 0, 5, 0}, new int[]{3, 0, 3, 0});
        emit("crafting_table_meta0", new int[]{5, 5, 5, 5}, noDamage());
        emit("crafting_table_meta1", new int[]{5, 5, 5, 5}, new int[]{1, 1, 1, 1});
        emit("crafting_table_meta2", new int[]{5, 5, 5, 5}, new int[]{2, 2, 2, 2});
        emit("crafting_table_meta3", new int[]{5, 5, 5, 5}, new int[]{3, 3, 3, 3});
        emit("crafting_table_mixed", new int[]{5, 5, 5, 5}, new int[]{0, 1, 2, 3});
        emit("planks_to_sticks_meta4", new int[]{5, 0, 5, 0}, new int[]{4, 0, 4, 0});
        emit("torch_charcoal_meta1", new int[]{263, 0, 280, 0}, new int[]{1, 0, 0, 0});
        emit("torch_coal_meta2", new int[]{263, 0, 280, 0}, new int[]{2, 0, 0, 0});
    }

}
