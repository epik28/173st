import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;

/** Query fixed 3x3 recipe inputs from the original Beta recipe manager. */
public final class TableCraftingOracle {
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
        emit("wood_pickaxe", new int[]{5,5,5,0,280,0,0,280,0});
        emit("wood_pickaxe_mixed", new int[]{5,5,5,0,280,0,0,280,0}, new int[]{0,1,2,0,0,0,0,0,0});
        emit("stone_pickaxe", new int[]{4,4,4,0,280,0,0,280,0});
        emit("stone_sword", new int[]{4,0,0,4,0,0,280,0,0});
        emit("stone_shovel", new int[]{0,4,0,0,280,0,0,280,0});
        emit("stone_axe", new int[]{4,4,0,4,280,0,0,280,0});
        emit("stone_hoe", new int[]{4,4,0,0,280,0,0,280,0});
        emit("wood_sword_left", new int[]{5,0,0,5,0,0,280,0,0});
        emit("wood_sword_right", new int[]{0,0,5,0,0,5,0,0,280});
        emit("wood_shovel", new int[]{0,5,0,0,280,0,0,280,0});
        emit("wood_axe_left", new int[]{5,5,0,5,280,0,0,280,0});
        emit("wood_axe_right", new int[]{0,5,5,0,280,5,0,280,0});
        emit("wood_hoe_left", new int[]{5,5,0,0,280,0,0,280,0});
        emit("wood_hoe_right", new int[]{0,5,5,0,280,0,0,280,0});
        emit("pickaxe_extra", new int[]{5,5,5,3,280,0,0,280,0});
        emit("pickaxe_broken", new int[]{5,5,5,0,280,0,0,0,0});
        emit("log_bottom_right", new int[]{0,0,0,0,0,0,0,0,17});
        emit("torch_bottom_right", new int[]{0,0,0,0,0,263,0,0,280});
        emit("torch_charcoal_right", new int[]{0,0,0,0,0,263,0,0,280}, new int[]{0,0,0,0,0,1,0,0,0});
        emit("sticks_extra", new int[]{5,0,0,5,0,0,0,0,3});
        // Additional recipes selected because both their ingredients and output
        // are represented by beta-core's supported ItemStack registry.
        emit("iron_pickaxe", new int[]{265,265,265,0,280,0,0,280,0});
        emit("iron_sword", new int[]{0,265,0,0,265,0,0,280,0});
        emit("iron_shovel", new int[]{0,265,0,0,280,0,0,280,0});
        emit("iron_axe", new int[]{265,265,0,265,280,0,0,280,0});
        emit("iron_hoe", new int[]{265,265,0,0,280,0,0,280,0});
        emit("bread", new int[]{296,296,296,0,0,0,0,0,0});
        emit("paper", new int[]{338,338,338,0,0,0,0,0,0});
        emit("bow", new int[]{0,280,287,280,0,287,0,280,287});
        emit("iron_pickaxe_extra", new int[]{265,265,265,1,280,0,0,280,0});
        emit("bread_extra", new int[]{296,296,296,1,0,0,0,0,0});
        emit("paper_vertical", new int[]{338,0,0,338,0,0,338,0,0});
        emit("bow_missing_string", new int[]{0,280,287,280,0,287,0,280,0});
        // Additional common recipes with currently supported item IDs.
        emit("diamond_pickaxe", new int[]{264,264,264,0,280,0,0,280,0});
        emit("diamond_sword", new int[]{0,264,0,0,264,0,0,280,0});
        emit("diamond_shovel", new int[]{0,264,0,0,280,0,0,280,0});
        emit("diamond_axe", new int[]{264,264,0,264,280,0,0,280,0});
        emit("diamond_hoe", new int[]{264,264,0,0,280,0,0,280,0});
        emit("gold_pickaxe", new int[]{266,266,266,0,280,0,0,280,0});
        emit("gold_sword", new int[]{0,266,0,0,266,0,0,280,0});
        emit("gold_shovel", new int[]{0,266,0,0,280,0,0,280,0});
        emit("gold_axe", new int[]{266,266,0,266,280,0,0,280,0});
        emit("gold_hoe", new int[]{266,266,0,0,280,0,0,280,0});
        emit("wooden_bowl", new int[]{5,0,5,0,5,0,0,0,0});
        emit("wooden_bowl_mirrored", new int[]{0,5,0,5,0,5,0,0,0});
        emit("wooden_bowl_translation", new int[]{0,0,0,5,0,5,0,5,0});
        emit("wooden_bowl_bad", new int[]{5,0,5,5,0,0,0,0,0});
        emit("chest", new int[]{5,5,5,5,0,5,5,5,5});
        emit("furnace", new int[]{4,4,4,4,0,4,4,4,4});
        emit("wooden_pickaxe_plank_meta4", new int[]{5,5,5,0,280,0,0,280,0}, new int[]{4,0,0,0,0,0,0,0,0});
        emit("wooden_pickaxe_stick_meta_bad", new int[]{5,5,5,0,280,0,0,280,0}, new int[]{0,0,0,0,1,0,0,0,0});
        emit("stone_pickaxe_ore_meta_bad", new int[]{4,4,4,0,280,0,0,280,0}, new int[]{1,0,0,0,0,0,0,0,0});
        emit("iron_pickaxe_ore_meta_bad", new int[]{265,265,265,0,280,0,0,280,0}, new int[]{1,0,0,0,0,0,0,0,0});
        emit("diamond_pickaxe_ore_meta_bad", new int[]{264,264,264,0,280,0,0,280,0}, new int[]{1,0,0,0,0,0,0,0,0});
        emit("gold_pickaxe_ore_meta_bad", new int[]{266,266,266,0,280,0,0,280,0}, new int[]{1,0,0,0,0,0,0,0,0});
        emit("bow_stick_meta_bad", new int[]{0,280,287,280,0,287,0,280,287}, new int[]{0,4,0,0,0,0,0,0,0});
        emit("bow_string_meta_bad", new int[]{0,280,287,280,0,287,0,280,287}, new int[]{0,0,0,0,0,0,0,0,1});
        emit("torch_coal_meta2", new int[]{0,0,0,0,0,263,0,0,280}, new int[]{0,0,0,0,0,4,0,0,0});
        emit("2x2_sticks", new int[]{5,0,0,5,0,0,0,0,0});
        emit("2x2_sticks_plank_meta4", new int[]{5,0,0,5,0,0,0,0,0}, new int[]{4,0,0,4,0,0,0,0,0});
        emit("2x2_torch_charcoal", new int[]{263,0,0,280,0,0,0,0,0}, new int[]{1,0,0,0,0,0,0,0,0});
        emit("2x2_torch_coal_meta2", new int[]{263,0,0,280,0,0,0,0,0}, new int[]{2,0,0,0,0,0,0,0,0});
    }
}
