import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Captures the native Beta 1.7.3 container-screen facts without a window, GL
 * context or world. Only real classes from the pinned client JAR run:
 * {@code cd}/{@code hp} over a real player inventory and chest tile entity,
 * and {@code sh}/{@code gq} over an {@code Unsafe}-allocated dispenser.
 *
 * <p>Java 8 syntax; no GL class is touched. Output is two TSV documents:
 * the 63+45 reflected slot rows and the two reflected screen records.
 */
public final class ContainerUiOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final long JAR_SIZE = 1465375L;

    /** name, JAR entry and pinned SHA-256 of every class the audit relies on. */
    private static final String[][] CLASSES = {
        {"id", "id.class", "934c3e5664d2113ab02b57ff73560bac66ff65fd5620f3754db69cffbe72792c"},
        {"da", "da.class", "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890"},
        {"hp", "hp.class", "173c1dbaeca5f3dde05d3faa50777aa9b3dfb81995b03a65270729bdf588773d"},
        {"gq", "gq.class", "29ab76f63967d6bc841a2cdc300d89ce1d30e5f9f8a2d0c4b2609623b7dddf64"},
        {"cd", "cd.class", "099532f1c3e400537e2207712db1d68ca7491af28fe5ec99882b4db9f1cbe610"},
        {"sh", "sh.class", "47d00202581e8c7754d79c201e9ef4c364ff2a9bc3f067d1b2902d697b987489"},
        {"lw", "lw.class", "ef9be2c86ddf931dfe3754f25178902588513688442605b6a178418e8fd10a11"},
        {"dw", "dw.class", "6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47"},
        {"gp", "gp.class", "1c5ab56b12dc83efc81c2fb058bc28bff1b10e64e4435ba1a31f3e3ce756d7c3"},
        {"js", "js.class", "e824c6eb1748ec11aca5cd5db7f252b847c504fd68495b7b47100454cf5b1353"},
        {"az", "az.class", "9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5"},
        {"ix", "ix.class", "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009"},
        {"gs", "gs.class", "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202"},
        {"ke", "ke.class", "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9"},
        {"ht", "ht.class", "9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d"},
        {"oz", "oz.class", "cc8f7789e10db045a9760df75705b342f5c52dc93c30b82d8734da3b8b67ca7e"},
        {"co", "co.class", "fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf"},
        {"ub", "ub.class", "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670"},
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

    /** Minimal player: the accepted chest oracles use the same stub shape. */
    static final class Player extends gs {
        Player() {
            super(null);
        }

        public void v() {
        }
    }

    private ContainerUiOracle() {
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

    private static void dumpSlots(String containerName, dw container) throws Exception {
        Field list = dw.class.getField("e");
        List slots = (List) list.get(container);
        for (int index = 0; index < slots.size(); index++) {
            gp slot = (gp) slots.get(index);
            System.out.println(containerName + "\t" + slot.a + "\t" + slot.b + "\t" + slot.c);
        }
    }

    private static void dumpScreen(String screenName, id screen) throws Exception {
        int xsize = ((Integer) findField(id.class, "a").get(screen)).intValue();
        int ysize = ((Integer) findField(id.class, "i").get(screen)).intValue();
        Field rowsField = findField(screen.getClass(), "n");
        int rows = rowsField == null ? 0 : ((Integer) rowsField.get(screen)).intValue();
        boolean allowUserInput = ((Boolean) findField(da.class, "f").get(screen)).booleanValue();
        System.out.println("screen\t" + screenName + "\t" + xsize + "\t" + ysize + "\t" + rows
                + "\t" + (allowUserInput ? 1 : 0));
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: ContainerUiOracle <pinned client jar>");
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
        js chest = new js();

        System.out.println("#CONTAINER_UI_SLOTS 1 " + JAR_SHA);
        System.out.println("#row container slot x y");
        cd chestContainer = new cd(inventory, chest);
        dumpSlots("chest", chestContainer);
        az dispenser = (az) UNSAFE.allocateInstance(az.class);
        sh dispenserContainer = new sh(inventory, dispenser);
        dumpSlots("dispenser", dispenserContainer);

        System.out.println("#CONTAINER_UI_SCREEN 1 " + JAR_SHA);
        System.out.println("#row screen xsize ysize rows allow_user_input");
        hp chestScreen = new hp(inventory, chest);
        dumpScreen("hp", chestScreen);
        gq dispenserScreen = new gq(inventory, dispenser);
        dumpScreen("gq", dispenserScreen);
    }
}
