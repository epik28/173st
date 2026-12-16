import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Captures the native Beta 1.7.3 dispenser-screen facts without a window, GL
 * context or world. Only real classes from the pinned client JAR run:
 * {@code sh}/{@code gq} over a real {@code az} dispenser tile and a real
 * {@code ix} player inventory. The player is an {@code Unsafe}-allocated
 * {@code gs} stub whose item-drop callback is recorded, so the native
 * cursor-return-on-close path can be observed without a world.
 *
 * <p>Java 8 syntax; no GL class is touched. Output is three TSV documents:
 * 45 reflected slot rows, the reflected screen record, and click/close
 * scenarios over the real container.
 */
public final class DispenserGuiOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final long JAR_SIZE = 1465375L;

    /** name, JAR entry and pinned SHA-256 of every class the audit relies on. */
    private static final String[][] CLASSES = {
        {"gq", "gq.class", "29ab76f63967d6bc841a2cdc300d89ce1d30e5f9f8a2d0c4b2609623b7dddf64"},
        {"sh", "sh.class", "47d00202581e8c7754d79c201e9ef4c364ff2a9bc3f067d1b2902d697b987489"},
        {"id", "id.class", "934c3e5664d2113ab02b57ff73560bac66ff65fd5620f3754db69cffbe72792c"},
        {"da", "da.class", "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890"},
        {"dw", "dw.class", "6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47"},
        {"gp", "gp.class", "1c5ab56b12dc83efc81c2fb058bc28bff1b10e64e4435ba1a31f3e3ce756d7c3"},
        {"lw", "lw.class", "ef9be2c86ddf931dfe3754f25178902588513688442605b6a178418e8fd10a11"},
        {"ix", "ix.class", "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009"},
        {"az", "az.class", "9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5"},
        {"gs", "gs.class", "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202"},
        {"iz", "iz.class", "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6"},
        {"ob", "ob.class", "c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147"},
        {"dc", "dc.class", "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493"},
        {"sj", "sj.class", "c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3"},
        {"ji", "ji.class", "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a"},
        {"ub", "ub.class", "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670"},
        {"xq", "xq.class", "8b01667ccb849354193a77967360d08df120f79fed979dc23efdce6a98fc03cf"},
        {"Minecraft", "net/minecraft/client/Minecraft.class",
         "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3"},
    };

    private static final sun.misc.Unsafe UNSAFE;

    static {
        try {
            Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            UNSAFE = (sun.misc.Unsafe) field.get(null);
        } catch (Exception error) {
            throw new ExceptionInInitializerError(error);
        }
    }

    /**
     * Minimal player: the accepted container oracles use the same stub shape.
     * {@code a(iz)} is the native drop-item callback used when a container
     * closes with a carried cursor; it is recorded instead of touching a world.
     */
    static final class Player extends gs {
        iz dropped;
        int dropCalls;

        Player() {
            super(null);
        }

        public void v() {
        }

        public void a(iz stack) {
            dropped = stack;
            dropCalls++;
        }
    }

    private DispenserGuiOracle() {
    }

    private static String hex(byte[] data) {
        StringBuilder text = new StringBuilder(data.length * 2);
        for (byte value : data) {
            text.append(Character.forDigit((value >> 4) & 15, 16));
            text.append(Character.forDigit(value & 15, 16));
        }
        return text.toString();
    }

    private static String sha256(byte[] data) throws Exception {
        return hex(MessageDigest.getInstance("SHA-256").digest(data));
    }

    private static void verifyJar(Path jar) throws Exception {
        if (Files.size(jar) != JAR_SIZE) {
            throw new IllegalStateException("wrong pinned client JAR size");
        }
        if (!sha256(Files.readAllBytes(jar)).equals(JAR_SHA)) {
            throw new IllegalStateException("wrong pinned client JAR SHA-256");
        }
    }

    private static void verifyClasses(Path jar) throws Exception {
        ZipFile zip = new ZipFile(jar.toFile());
        try {
            for (String[] record : CLASSES) {
                ZipEntry entry = zip.getEntry(record[1]);
                if (entry == null) {
                    throw new IllegalStateException("missing pinned class " + record[0]);
                }
                java.io.InputStream stream = zip.getInputStream(entry);
                try {
                    byte[] data = readAll(stream);
                    if (!sha256(data).equals(record[2])) {
                        throw new IllegalStateException("wrong pinned class SHA-256 " + record[0]);
                    }
                } finally {
                    stream.close();
                }
            }
        } finally {
            zip.close();
        }
    }

    private static byte[] readAll(java.io.InputStream stream) throws Exception {
        java.io.ByteArrayOutputStream data = new java.io.ByteArrayOutputStream();
        byte[] buffer = new byte[8192];
        int count;
        while ((count = stream.read(buffer)) >= 0) {
            data.write(buffer, 0, count);
        }
        return data.toByteArray();
    }

    private static Field findField(Class<?> type, String name) {
        for (Class<?> current = type; current != null; current = current.getSuperclass()) {
            try {
                Field field = current.getDeclaredField(name);
                field.setAccessible(true);
                return field;
            } catch (NoSuchFieldException absent) {
                // keep walking the hierarchy
            }
        }
        return null;
    }

    private static String item(iz stack) {
        return stack == null ? "-" : stack.a + ":" + stack.i() + ":" + stack.c;
    }

    private static void dumpSlots(sh container) throws Exception {
        List slots = (List) dw.class.getField("e").get(container);
        for (int index = 0; index < slots.size(); index++) {
            gp slot = (gp) slots.get(index);
            System.out.println("dispenser\t" + slot.a + "\t" + slot.b + "\t" + slot.c);
        }
    }

    private static String inventory(ix inv) {
        StringBuilder text = new StringBuilder();
        for (int index = 0; index < 36; index++) {
            if (index > 0) {
                text.append(',');
            }
            text.append(item(inv.a[index]));
        }
        return text.toString();
    }

    private static String dispenser(az tile) {
        StringBuilder text = new StringBuilder();
        for (int index = 0; index < 9; index++) {
            if (index > 0) {
                text.append(',');
            }
            text.append(item(tile.f_(index)));
        }
        return text.toString();
    }

    private static void emit(String name, Player player, ix inv, az tile) {
        System.out.println(name + "\t" + item(inv.i()) + "\t" + dispenser(tile) + "\t"
                + inventory(inv) + "\t" + item(player.dropped) + "\t" + player.dropCalls);
    }

    private static void scenario(String name, int which) throws Exception {
        Player player = (Player) UNSAFE.allocateInstance(Player.class);
        ix inv = new ix(null);
        player.c = inv;
        inv.d = player;
        az tile = new az();
        sh container = new sh(inv, tile);
        player.e = container;
        switch (which) {
            case 0: // left click moves a dispenser stack into the player hotbar
                tile.a(0, new iz(1, 9, 0));
                container.a(0, 0, false, player);
                container.a(36, 0, false, player);
                break;
            case 1: // right click splits and places one
                tile.a(0, new iz(1, 9, 0));
                container.a(0, 1, false, player);
                container.a(36, 1, false, player);
                break;
            case 2: // merge up to the native max stack
                tile.a(0, new iz(1, 20, 0));
                inv.a[0] = new iz(1, 60, 0);
                container.a(0, 0, false, player);
                container.a(36, 0, false, player);
                break;
            case 3: // left swap
                tile.a(0, new iz(1, 20, 0));
                inv.a[0] = new iz(3, 4, 0);
                container.a(0, 0, false, player);
                container.a(36, 0, false, player);
                break;
            case 4: // right swap
                tile.a(0, new iz(1, 20, 0));
                inv.a[0] = new iz(3, 4, 0);
                container.a(0, 1, false, player);
                container.a(36, 1, false, player);
                break;
            case 5: // full target stack: right click places nothing
                tile.a(0, new iz(1, 20, 0));
                inv.a[0] = new iz(1, 64, 0);
                container.a(0, 0, false, player);
                container.a(36, 1, false, player);
                break;
            case 6: // tool keeps its damage through the container
                tile.a(0, new iz(267, 1, 3));
                container.a(0, 0, false, player);
                container.a(36, 0, false, player);
                break;
            case 7: // container slot 9 is player main slot 9
                inv.a[9] = new iz(3, 7, 0);
                container.a(9, 0, false, player);
                container.a(0, 0, false, player);
                break;
            case 8: // outside the panel: right drops one, left drops the rest
                inv.b(new iz(3, 3, 0));
                container.a(-999, 1, false, player);
                container.a(-999, 0, false, player);
                break;
            case 9: // closing with a cursor drops it and clears the cursor
                inv.b(new iz(264, 1, 0));
                container.a(player);
                break;
            default:
                throw new AssertionError("unknown scenario " + which);
        }
        emit(name, player, inv, tile);
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: DispenserGuiOracle <pinned client jar>");
        }
        Path jar = Paths.get(args[0]).toRealPath();
        verifyJar(jar);
        verifyClasses(jar);

        PrintStream out = System.out;
        System.setOut(new PrintStream(new OutputStream() {
            public void write(int value) {
            }
        }));
        try {
            Class.forName("uu");
        } finally {
            System.setOut(out);
        }

        Player player = (Player) UNSAFE.allocateInstance(Player.class);
        ix inventory = new ix(null);
        player.c = inventory;
        inventory.d = player;
        az dispenser = new az();
        sh container = new sh(inventory, dispenser);
        player.e = container;

        System.out.println("#DISPENSER_GUI_SLOTS 1 " + JAR_SHA);
        System.out.println("#row container slot x y");
        dumpSlots(container);

        System.out.println("#DISPENSER_GUI_LAYOUT 1 " + JAR_SHA);
        System.out.println("#row screen xsize ysize allow_user_input");
        gq screen = new gq(inventory, dispenser);
        int xsize = ((Integer) findField(id.class, "a").get(screen)).intValue();
        int ysize = ((Integer) findField(id.class, "i").get(screen)).intValue();
        boolean allowUserInput =
                ((Boolean) findField(da.class, "f").get(screen)).booleanValue();
        System.out.println("screen\t" + xsize + "\t" + ysize + "\t"
                + (allowUserInput ? 1 : 0));

        System.out.println("#DISPENSER_GUI_BEHAVIOR 1 " + JAR_SHA);
        System.out.println("#row scenario cursor dispenser player dropped drop_calls");
        String[] names = {"left_move", "right_split", "merge", "left_swap", "right_swap",
            "full_stack", "tool_move", "main_slot_mapping", "outside_drop", "close_drop"};
        for (int index = 0; index < names.length; index++) {
            scenario(names[index], index);
        }

        System.out.println("#DISPENSER_GUI_TILE 1 " + JAR_SHA);
        System.out.println("#row tile size title");
        System.out.println("az\t" + dispenser.a() + "\t" + dispenser.c());
    }
}
