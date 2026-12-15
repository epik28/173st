import java.io.BufferedReader;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.FileReader;
import java.io.FileWriter;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Captures the native Beta 1.7.3 options, world-creation and window facts.
 *
 * <p>Only real classes from the pinned client JAR run. {@code co}/{@code nj}/
 * {@code up}/{@code oz} are constructed and their {@code b()} initGui is
 * executed over a real {@code kv} (no Minecraft instance is needed for the
 * widget layout); {@code fj} runs with an {@code Unsafe}-allocated
 * {@code Minecraft} whose screen/session entry points are the only overrides.
 * {@code kv} parses and serializes a synthetic options.txt through its real
 * {@code a()}/{@code b()}. The folder sanitizer is the real
 * {@code fj.k()} loop and the real {@code fj.a(nl,String)} collision loop.
 * {@code ei}/{@code mx}/{@code fm} write a real level.dat into a disposable
 * directory, which is read back with the real NBT reader.
 *
 * <p>Java 8 syntax; no window, GL context or world is created. LWJGL is
 * absent from the pinned JAR, so {@code org.lwjgl.input.Keyboard} is a local
 * no-op stub: only the controls-screen key names use it, and those rows are
 * marked {@code stub_lwjgl}.
 */
public final class ClientUiOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final long JAR_SIZE = 1465375L;

    /** name, JAR entry and pinned SHA-256 of every class the audit relies on. */
    private static final String[][] CLASSES = {
        {"Minecraft", "net/minecraft/client/Minecraft.class",
         "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3"},
        {"co", "co.class", "fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf"},
        {"kv", "kv.class", "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102"},
        {"ht", "ht.class", "9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d"},
        {"fj", "fj.class", "08f5fdc97bd5ea61ad89e7c4555f84ef2e65f51e974300a870bada283b99b4e7"},
        {"ro", "ro.class", "a2116d3ef14a01fe4c8f0244906e191419b4d526bd99cdb41afb005c463dbe67"},
        {"ke", "ke.class", "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9"},
        {"ab", "ab.class", "b4b91aad80872be436a356cd57d7254bea9250349e53bb16fd14a3623eab7ced"},
        {"vz", "vz.class", "52eb7589330ff6cd492f16df54054201971e866e1033ccba63e3f634e1c72f6b"},
        {"da", "da.class", "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890"},
        {"oz", "oz.class", "cc8f7789e10db045a9760df75705b342f5c52dc93c30b82d8734da3b8b67ca7e"},
        {"nj", "nj.class", "5ce441179afad9c700c9be8d86028434137c4412abc66f4492874b9a9fb76bf1"},
        {"up", "up.class", "481e40e519915877fc4c085579b0aa82a0201ce795faefb475f1b72ff3293b2d"},
        {"hi", "hi.class", "f4a89d4268ba827357b151cc73c404be042d76132090224a3834a4ef2b5f43cf"},
        {"mx", "mx.class", "a0b3d564fd55705c52fc2fca350afcad516b224d03ca21ea9485908764f85417"},
        {"fm", "fm.class", "82f848599887eaf5cd033d6886db167a3abdf1680151ac9e61fd4ca71a22b529"},
        {"ei", "ei.class", "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef"},
        {"fd", "fd.class", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100"},
        {"fp", "fp.class", "3749b3ed11fd0ab6fd46c68645a897d6132350aa87346c745c220ce42f696e77"},
        {"nl", "nl.class", "80b95efa75075475687b8f121adb0df4f551f9d2a1d09fb27997eaad48ab6815"},
        {"nh", "nh.class", "31a2a0650ae239f216faf7c26b45c94b3db07964b453a40baea6ee408ed3e9a4"},
        {"in", "in.class", "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63"},
        {"do", "do.class", "c361dd8c809f5986c6d70a45c8e47a823d559316e5cc44228d4b9ee16f81bb41"},
        {"qb", "qb.class", "4c1524aeb93b82f91517c5ed5a3dcce02c1b110a9d65b3db7089cfc8a37cd7aa"},
        {"fq", "fq.class", "3f7aa8b27bb2075fd9e9a1414d5664248072a9c894a2a214cd55c6a795bbc40a"},
        {"nu", "nu.class", "a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a"},
        {"as", "as.class", "c840daad77df4a1ad92367abce5b3d2035362bc2b010df1ff7b4faee3bbfb652"},
        {"ij", "ij.class", "9db862e2ee83e95a2db7a8495594d2c0e0bbe904d96c3f09f167f2b47b72b8d0"},
        {"kq", "kq.class", "8ad0e039fb5636595214188cd83ac15a9cafad775802e788ccb2559ee9d4c6e5"},
        {"os", "os.class", "d53eb2ca4c005c2dbc2fbdb752611f33615ebf403d031109b901482814238b1f"},
    };

    private static final int[][] VIEWPORTS = {{320, 240}, {854, 480}, {1024, 768}};

    private static final String[] OPTIONS_INPUT = {
        "music:0.5",
        "sound:true",
        "mouseSensitivity:0.25",
        "invertYMouse:true",
        "viewDistance:3",
        "guiScale:2",
        "bobView:false",
        "anaglyph3d:true",
        "advancedOpengl:false",
        "fpsLimit:0",
        "difficulty:3",
        "fancyGraphics:false",
        "ao:true",
        "skin:test/skin.png",
        "lastServer:example.com:25565",
        "key_forward:17",
        "key_left:30",
        "key_back:31",
        "key_right:32",
        "key_jump:57",
        "key_sneak:42",
        "key_drop:16",
        "key_inventory:18",
        "key_chat:20",
        "key_fog:33",
        "unknownKey:42",
        "music:0.75",
        "viewDistance:abc",
        "music",
        "sound:",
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

    /** Minecraft is abstract and its constructor starts LWJGL, so only the
     *  entry points used by fj.b()/fj.a(ke) are overridden on an Unsafe
     *  instance. */
    static final class StubMinecraft extends net.minecraft.client.Minecraft {
        boolean integratedServer;
        nl session;
        long lastSeed;
        String lastFolder;
        String lastName;
        da lastScreen;

        StubMinecraft() {
            super(null, null, null, 0, 0, false);
        }

        public boolean l() {
            return integratedServer;
        }

        public nl c() {
            return session;
        }

        public void a(da screen) {
            lastScreen = screen;
        }

        public void a(String folder, String name, long seed) {
            lastFolder = folder;
            lastName = name;
            lastSeed = seed;
        }

        public void a(mh screen) {
        }
    }

    /** Real {@code nl} interface, backed by a folder set instead of disk. */
    static final class StubSession implements nl {
        final Set<String> folders = new TreeSet<>();

        public String a() {
            return "Player";
        }

        public wt a(String name, boolean flag) {
            throw new UnsupportedOperationException("stub session");
        }

        public List b() {
            return new ArrayList();
        }

        public void c() {
        }

        public ei b(String name) {
            return folders.contains(name) ? new ei(0L, name) : null;
        }

        public void c(String name) {
        }

        public void a(String first, String second) {
        }

        public boolean a(String name) {
            return false;
        }

        public boolean a(String name, yb handler) {
            return false;
        }
    }

    private ClientUiOracle() {
    }

    // ------------------------------------------------------------- helpers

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

    private static byte[] readAll(InputStream stream) throws Exception {
        ByteArrayOutputStream data = new ByteArrayOutputStream();
        byte[] buffer = new byte[8192];
        int count;
        while ((count = stream.read(buffer)) >= 0) {
            data.write(buffer, 0, count);
        }
        return data.toByteArray();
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
                InputStream stream = zip.getInputStream(entry);
                try {
                    if (!sha256(readAll(stream)).equals(record[2])) {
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

    private static Field field(Class<?> type, String name) {
        for (Class<?> current = type; current != null; current = current.getSuperclass()) {
            try {
                Field field = current.getDeclaredField(name);
                field.setAccessible(true);
                return field;
            } catch (NoSuchFieldException absent) {
                // keep walking the hierarchy
            }
        }
        throw new IllegalStateException("missing field " + name);
    }

    private static int integer(Object target, Class<?> type, String name) throws Exception {
        return ((Integer) field(type, name).get(target)).intValue();
    }

    private static boolean flag(Object target, Class<?> type, String name) throws Exception {
        return ((Boolean) field(type, name).get(target)).booleanValue();
    }

    private static String bits(float value) {
        return String.format("%08x", Integer.valueOf(Float.floatToIntBits(value)));
    }

    private static String viewport(int[] size) {
        return size[0] + "x" + size[1];
    }

    private static String escape(int code) {
        switch (code) {
            case 0: return "\\0";
            case 9: return "\\t";
            case 10: return "\\n";
            case 12: return "\\f";
            case 13: return "\\r";
            case 32: return "space";
            case 92: return "\\\\";
            default: return Character.toString((char) code);
        }
    }

    private static StubMinecraft stubMinecraft() throws Exception {
        StubMinecraft stub = (StubMinecraft) UNSAFE.allocateInstance(StubMinecraft.class);
        stub.session = new StubSession();
        return stub;
    }

    private static File tempDirectory(String prefix) throws Exception {
        return Files.createTempDirectory(prefix).toFile();
    }

    private static void deleteTree(File file) {
        if (file == null || !file.exists()) {
            return;
        }
        File[] children = file.listFiles();
        if (children != null) {
            for (File child : children) {
                deleteTree(child);
            }
        }
        file.delete();
    }

    // ------------------------------------------------------- widget capture

    private static String widgetKind(ke widget) {
        if (widget instanceof vz) {
            return "slider";
        }
        if (widget instanceof ab) {
            return "button";
        }
        return "plain";
    }

    private static ht widgetSetting(ke widget) throws Exception {
        if (widget instanceof ab) {
            return ((ab) widget).a();
        }
        if (widget instanceof vz) {
            return (ht) field(vz.class, "l").get(widget);
        }
        return null;
    }

    private static void dumpWidgets(String screen, int[] size, List widgets,
                                    boolean keyNames) throws Exception {
        int index = 0;
        for (Object entry : widgets) {
            ke widget = (ke) entry;
            ht setting = widgetSetting(widget);
            String value = widget instanceof vz ? bits(((vz) widget).i) : "-";
            StringBuilder row = new StringBuilder();
            row.append(screen).append('\t').append(viewport(size)).append('\t').append(index)
                .append('\t').append(widgetKind(widget))
                .append('\t').append(widget.f)
                .append('\t').append(widget.c)
                .append('\t').append(widget.d)
                .append('\t').append(widget.a)
                .append('\t').append(widget.b)
                .append('\t').append(setting == null ? "-" : setting.name())
                .append('\t').append(setting == null ? "-" : Integer.toString(setting.ordinal()))
                .append('\t').append(value)
                .append('\t').append(widget.e)
                .append('\t').append(keyNames && widget instanceof ab ? "stub_lwjgl" : "native");
            System.out.println(row);
            index++;
        }
    }

    private static void dumpTitle(String screen, int[] size, String text, int x, int y,
                                  String source) {
        System.out.println(screen + "_title\t" + viewport(size) + "\t" + text + "\t" + x + "\t" + y
                + "\t" + source);
    }

    // ------------------------------------------------------------- options

    private static void optionsLayout(da parent, kv settings, int[] size) throws Exception {
        co screen = new co(parent, settings);
        screen.c = size[0];
        screen.d = size[1];
        screen.b();
        List widgets = (List) field(da.class, "e").get(screen);
        dumpWidgets("options", size, widgets, false);
        String title = (String) field(co.class, "a").get(screen);
        dumpTitle("options", size, title, size[0] / 2, 20, "bytecode_anchor");
    }

    private static void videoLayout(da parent, kv settings, int[] size) throws Exception {
        nj screen = new nj(parent, settings);
        screen.c = size[0];
        screen.d = size[1];
        screen.b();
        List widgets = (List) field(da.class, "e").get(screen);
        dumpWidgets("video", size, widgets, false);
        String title = (String) field(nj.class, "a").get(screen);
        dumpTitle("video", size, title, size[0] / 2, 20, "bytecode_anchor");
    }

    private static void controlsLayout(da parent, kv settings, int[] size) throws Exception {
        up screen = new up(parent, settings);
        screen.c = size[0];
        screen.d = size[1];
        screen.b();
        List widgets = (List) field(da.class, "e").get(screen);
        dumpWidgets("controls", size, widgets, true);
        String title = (String) field(up.class, "a").get(screen);
        dumpTitle("controls", size, title, size[0] / 2, 20, "bytecode_anchor");
    }

    private static void pauseLayout(StubMinecraft minecraft, int[] size) throws Exception {
        oz screen = new oz();
        screen.c = size[0];
        screen.d = size[1];
        field(da.class, "b").set(screen, minecraft);
        minecraft.integratedServer = false;
        screen.b();
        List widgets = (List) field(da.class, "e").get(screen);
        dumpWidgets("pause", size, widgets, false);
        minecraft.integratedServer = true;
        screen.b();
        ke first = (ke) ((List) field(da.class, "e").get(screen)).get(0);
        System.out.println("pause_label\t" + viewport(size) + "\t1\t" + first.e);
        minecraft.integratedServer = false;
    }

    // --------------------------------------------------------- world create

    private static fj createWorldScreen(da parent, StubMinecraft minecraft,
                                        int[] size) throws Exception {
        fj screen = new fj(parent);
        screen.c = size[0];
        screen.d = size[1];
        field(da.class, "b").set(screen, minecraft);
        screen.b();
        return screen;
    }

    private static void worldCreateLayout(da parent, StubMinecraft minecraft,
                                          int[] size) throws Exception {
        fj screen = createWorldScreen(parent, minecraft, size);
        List widgets = (List) field(da.class, "e").get(screen);
        dumpWidgets("world_create", size, widgets, false);
        String[][] fields = {{"name", "i"}, {"seed", "j"}};
        for (String[] record : fields) {
            ro text = (ro) field(fj.class, record[1]).get(screen);
            System.out.println("world_create_field\t" + viewport(size) + "\t" + record[0]
                    + "\t" + integer(text, ro.class, "d")
                    + "\t" + integer(text, ro.class, "e")
                    + "\t" + integer(text, ro.class, "f")
                    + "\t" + integer(text, ro.class, "g")
                    + "\t" + integer(text, ro.class, "i")
                    + "\t" + text.a() + "\tnative");
        }
        String[][] texts = {
            {"title", "selectWorld.create"},
            {"name_label", "selectWorld.enterName"},
            {"folder_prefix", "selectWorld.resultFolder"},
            {"seed_label", "selectWorld.enterSeed"},
            {"seed_info", "selectWorld.seedInfo"},
        };
        for (String[] record : texts) {
            System.out.println("world_create_text\t" + viewport(size) + "\t" + record[0]
                    + "\t" + record[1] + "\t" + nh.a().a(record[1]));
        }
        System.out.println("world_create_text\t" + viewport(size) + "\t" + "folder_value"
                + "\t" + "-" + "\t" + field(fj.class, "l").get(screen));
        String[][] anchors = {
            {"title", "" + (size[0] / 2), "" + (size[1] / 4 - 40)},
            {"name_label", "" + (size[0] / 2 - 100), "47"},
            {"folder_label", "" + (size[0] / 2 - 100), "85"},
            {"seed_label", "" + (size[0] / 2 - 100), "104"},
            {"seed_info", "" + (size[0] / 2 - 100), "140"},
        };
        for (String[] anchor : anchors) {
            System.out.println("world_create_anchor\t" + viewport(size) + "\t" + anchor[0]
                    + "\t" + anchor[1] + "\t" + anchor[2]);
        }
    }

    private static void folderFacts(da parent, StubMinecraft minecraft) throws Exception {
        fj screen = createWorldScreen(parent, minecraft, new int[] {320, 240});
        ro name = (ro) field(fj.class, "i").get(screen);
        java.lang.reflect.Method sanitize = fj.class.getDeclaredMethod("k");
        sanitize.setAccessible(true);
        StubSession session = (StubSession) minecraft.session;
        session.folders.clear();
        for (int index = 0; index < fp.b.length; index++) {
            char value = fp.b[index];
            name.a("a" + value + "b");
            sanitize.invoke(screen);
            System.out.println("fp_char\t" + index + "\t" + ((int) value) + "\t" + escape(value)
                    + "\t" + field(fj.class, "l").get(screen));
        }
        StringBuilder combined = new StringBuilder("a");
        for (char value : fp.b) {
            combined.append(value);
        }
        combined.append("b");
        name.a(combined.toString());
        sanitize.invoke(screen);
        System.out.println("fp_combined\t" + combined.length() + "\t"
                + field(fj.class, "l").get(screen));
        name.a("   ");
        sanitize.invoke(screen);
        System.out.println("fp_blank\tWorld\t" + field(fj.class, "l").get(screen));
        String[][] collisions = {{""}, {"World"}, {"World", "World-"}, {"a_b"}};
        for (String[] existing : collisions) {
            session.folders.clear();
            session.folders.addAll(Arrays.asList(existing));
            if (existing.length == 1 && existing[0].isEmpty()) {
                session.folders.clear();
            }
            String leaf = existing.length == 1 && existing[0].equals("a_b") ? "a_b" : "World";
            String result = fj.a(session, leaf);
            System.out.println("folder_collision\t" + (session.folders.isEmpty()
                    ? "-" : join(session.folders)) + "\t" + leaf + "\t" + result);
        }
    }

    private static String join(Set<String> values) {
        StringBuilder text = new StringBuilder();
        for (String value : values) {
            if (text.length() > 0) {
                text.append(',');
            }
            text.append(value);
        }
        return text.toString();
    }

    private static void seedFacts(da parent, StubMinecraft minecraft) throws Exception {
        String[] inputs = {"", "0", "123", "-42", "abc", " 123 ", "0x10"};
        for (String input : inputs) {
            long first = runSeed(parent, minecraft, input);
            long second = runSeed(parent, minecraft, input);
            String resolved = first == second ? Long.toString(first) : "random";
            System.out.println("seed\t" + visible(input) + "\t" + resolved);
        }
    }

    private static String visible(String input) {
        return input.isEmpty() ? "(empty)" : "'" + input + "'";
    }

    private static long runSeed(da parent, StubMinecraft minecraft, String input) throws Exception {
        fj screen = createWorldScreen(parent, minecraft, new int[] {320, 240});
        ro seed = (ro) field(fj.class, "j").get(screen);
        seed.a(input);
        List widgets = (List) field(da.class, "e").get(screen);
        ke create = (ke) widgets.get(0);
        minecraft.lastSeed = 0L;
        java.lang.reflect.Method click = fj.class.getDeclaredMethod("a", ke.class);
        click.setAccessible(true);
        click.invoke(screen, create);
        return minecraft.lastSeed;
    }

    // ------------------------------------------------------------ level.dat

    private static String tagType(int type) {
        switch (type) {
            case 0: return "end";
            case 1: return "byte";
            case 2: return "short";
            case 3: return "int";
            case 4: return "long";
            case 5: return "float";
            case 6: return "double";
            case 7: return "byte_array";
            case 8: return "string";
            case 9: return "list";
            case 10: return "compound";
            case 11: return "int_array";
            default: return "type" + type;
        }
    }

    private static String tagValue(ij tag) throws Exception {
        int type = tag.a();
        if (type == 1) {
            return Byte.toString(((qp) tag).a);
        }
        if (type == 2) {
            return Short.toString(((ul) tag).a);
        }
        if (type == 3) {
            return Integer.toString(((pp) tag).a);
        }
        if (type == 4) {
            return Long.toString(((mi) tag).a);
        }
        if (type == 5) {
            return bits(((p) tag).a);
        }
        if (type == 6) {
            return String.format("%016x", Long.valueOf(Double.doubleToLongBits(((sz) tag).a)));
        }
        if (type == 7) {
            byte[] data = ((hn) tag).a;
            return Integer.toString(data.length) + ":" + sha256(data);
        }
        if (type == 8) {
            return ((xb) tag).a;
        }
        if (type == 9) {
            return "size=" + ((sp) tag).c();
        }
        if (type == 10) {
            return "size=" + ((nu) tag).c().size();
        }
        return tag.toString();
    }

    private static void levelDat(File temp) throws Exception {
        File saves = new File(temp, "saves");
        hi handler = new hi(saves);
        wt world = handler.a("World", false);
        ei level = new ei(1234L, "Test World");
        level.a(10, 64, -3);
        level.a(6000L);
        level.b(4096L);
        level.f(100);
        level.e(200);
        level.b(true);
        level.a(false);
        File levelFile = new File(saves, "World/level.dat");
        FileWriter sentinel = new FileWriter(levelFile);
        sentinel.write("OLD");
        sentinel.close();
        world.a(level, new ArrayList());

        File folder = new File(saves, "World");
        String[] names = folder.list();
        Arrays.sort(names);
        for (String name : names) {
            File child = new File(folder, name);
            String kind = child.isDirectory() ? "dir" : "file";
            String detail = child.isDirectory() ? Integer.toString(child.list().length)
                    : name.equals("level.dat") ? "gzip" : Long.toString(child.length());
            System.out.println("level_dat_file\t" + name + "\t" + kind + "\t" + detail);
        }
        File old = new File(folder, "level.dat_old");
        System.out.println("level_dat_file\tlevel.dat_old\tcontent\t"
                + (old.isFile() ? readText(old) : "absent"));
        System.out.println("level_dat_file\tlevel.dat_new\texists\t"
                + Boolean.toString(new File(folder, "level.dat_new").exists()));
        byte[] header = new byte[2];
        FileInputStream raw = new FileInputStream(levelFile);
        try {
            raw.read(header);
        } finally {
            raw.close();
        }
        System.out.println("level_dat_file\tlevel.dat\tmagic\t" + hex(header));

        nu root = as.a(new FileInputStream(levelFile));
        TreeSet<String> rootFields = new TreeSet<>();
        nu data = null;
        for (Object value : root.c()) {
            ij tag = (ij) value;
            rootFields.add(tag.b());
            if (tag.b().equals("Data")) {
                data = (nu) tag;
            }
        }
        System.out.println("level_dat_root\t" + join(rootFields));
        TreeMap<String, String> fields = new TreeMap<>();
        for (Object value : data.c()) {
            ij tag = (ij) value;
            String text = tag.b().equals("LastPlayed") ? "now" : tagValue(tag);
            fields.put(tag.b(), tag.a() + "\t" + tagType(tag.a()) + "\t" + text);
        }
        for (Map.Entry<String, String> entry : fields.entrySet()) {
            System.out.println("level_dat\t" + entry.getKey() + "\t" + entry.getValue());
        }

        ei readback = ((fm) world).c();
        System.out.println("level_dat_readback\tRandomSeed\t" + readback.b());
        System.out.println("level_dat_readback\tSpawnX\t" + readback.c());
        System.out.println("level_dat_readback\tSpawnY\t" + readback.d());
        System.out.println("level_dat_readback\tSpawnZ\t" + readback.e());
        System.out.println("level_dat_readback\tTime\t" + readback.f());
        System.out.println("level_dat_readback\tSizeOnDisk\t" + readback.g());
        System.out.println("level_dat_readback\tLevelName\t" + readback.j());
        System.out.println("level_dat_readback\tversion\t" + readback.k());
        System.out.println("level_dat_readback\tthundering\t" + readback.m());
        System.out.println("level_dat_readback\tthunderTime\t" + readback.n());
        System.out.println("level_dat_readback\training\t" + readback.o());
        System.out.println("level_dat_readback\trainTime\t" + readback.p());
    }

    private static String readText(File file) throws Exception {
        BufferedReader reader = new BufferedReader(new FileReader(file));
        try {
            StringBuilder text = new StringBuilder();
            String line;
            while ((line = reader.readLine()) != null) {
                text.append(line);
            }
            return text.toString();
        } finally {
            reader.close();
        }
    }

    // ----------------------------------------------------------- options.txt

    private static final String[] FIELD_NAMES = {
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "C", "I", "y",
    };

    private static String fieldValue(kv settings, String name) throws Exception {
        Object value;
        if (name.length() == 1) {
            value = field(kv.class, name).get(settings);
        } else {
            value = field(kv.class, name).get(settings);
        }
        if (value instanceof Float) {
            return "float\t" + bits(((Float) value).floatValue());
        }
        if (value instanceof Boolean) {
            return "bool\t" + (((Boolean) value).booleanValue() ? "1" : "0");
        }
        if (value instanceof Integer) {
            return "int\t" + value;
        }
        return "string\t" + value;
    }

    private static void dumpSettingsFields(kv settings, String section, kv other) throws Exception {
        for (String name : FIELD_NAMES) {
            String first = fieldValue(settings, name);
            if (other == null) {
                System.out.println(section + "\t" + name + "\t" + first);
            } else {
                String second = fieldValue(other, name);
                System.out.println(section + "\t" + name + "\t" + first + "\t"
                        + (first.equals(second) ? "1" : "0"));
            }
        }
        for (int index = 0; index < settings.w.length; index++) {
            String key = "key_" + settings.w[index].a.substring(4);
            String first = "int\t" + settings.w[index].b;
            if (other == null) {
                System.out.println(section + "\t" + key + "\t" + first);
            } else {
                String second = "int\t" + other.w[index].b;
                System.out.println(section + "\t" + key + "\t" + first + "\t"
                        + (first.equals(second) ? "1" : "0"));
            }
        }
    }

    private static File writeLines(File file, String[] lines) throws Exception {
        PrintWriter writer = new PrintWriter(new FileWriter(file));
        try {
            for (String line : lines) {
                writer.println(line);
            }
        } finally {
            writer.close();
        }
        return file;
    }

    private static String[] readLines(File file) throws Exception {
        List<String> lines = new ArrayList<>();
        BufferedReader reader = new BufferedReader(new FileReader(file));
        try {
            String line;
            while ((line = reader.readLine()) != null) {
                lines.add(line);
            }
        } finally {
            reader.close();
        }
        return lines.toArray(new String[0]);
    }

    private static void settingsFacts(File temp) throws Exception {
        ht[] values = ht.values();
        for (ht value : values) {
            System.out.println("ht\t" + value.ordinal() + "\t" + value.name() + "\t"
                    + (value.a() ? "1" : "0") + "\t" + (value.b() ? "1" : "0") + "\t"
                    + value.d());
        }

        kv labels = new kv();
        for (ht value : values) {
            System.out.println("label\t" + value.name() + "\tdefault\t-\t" + labels.c(value));
        }
        Object[][] variants = {
            {ht.a, "a", Float.valueOf(0.0F)},
            {ht.b, "b", Float.valueOf(0.5F)},
            {ht.d, "c", Float.valueOf(0.0F)},
            {ht.d, "c", Float.valueOf(1.0F)},
            {ht.c, "d", Boolean.TRUE},
            {ht.f, "f", Boolean.FALSE},
            {ht.g, "g", Boolean.TRUE},
            {ht.h, "h", Boolean.TRUE},
            {ht.k, "j", Boolean.FALSE},
            {ht.l, "k", Boolean.FALSE},
            {ht.e, "e", Integer.valueOf(2)},
            {ht.j, "y", Integer.valueOf(3)},
            {ht.m, "I", Integer.valueOf(3)},
            {ht.i, "i", Integer.valueOf(0)},
        };
        for (Object[] variant : variants) {
            ht setting = (ht) variant[0];
            String name = (String) variant[1];
            Object raw = variant[2];
            String rawText;
            if (raw instanceof Float) {
                rawText = "bits:" + bits(((Float) raw).floatValue());
            } else if (raw instanceof Boolean) {
                rawText = "int:" + (((Boolean) raw).booleanValue() ? "1" : "0");
            } else {
                rawText = "int:" + raw;
            }
            field(kv.class, name).set(labels, raw);
            System.out.println("label\t" + setting.name() + "\tvariant_" + name + "\t"
                    + rawText + "\t" + labels.c(setting));
        }

        kv defaults = new kv();
        File defaultFile = new File(temp, "default-options.txt");
        field(kv.class, "N").set(defaults, defaultFile);
        defaults.b();
        String[] defaultLines = readLines(defaultFile);
        for (int index = 0; index < defaultLines.length; index++) {
            System.out.println("options_default\t" + index + "\t" + defaultLines[index]);
        }

        kv loaded = new kv();
        File inputFile = writeLines(new File(temp, "input-options.txt"), OPTIONS_INPUT);
        field(kv.class, "N").set(loaded, inputFile);
        PrintStream original = System.out;
        ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        System.setOut(new PrintStream(buffer, true, "UTF-8"));
        try {
            loaded.a();
        } finally {
            System.setOut(original);
        }
        String[] skipped = buffer.toString("UTF-8").split("\n");
        for (String line : skipped) {
            if (!line.isEmpty()) {
                System.out.println("options_skipped\t" + line);
            }
        }
        for (int index = 0; index < OPTIONS_INPUT.length; index++) {
            System.out.println("options_input\t" + index + "\t" + OPTIONS_INPUT[index]);
        }
        dumpSettingsFields(loaded, "options_field", null);
        File savedFile = new File(temp, "saved-options.txt");
        field(kv.class, "N").set(loaded, savedFile);
        loaded.b();
        String[] savedLines = readLines(savedFile);
        for (int index = 0; index < savedLines.length; index++) {
            System.out.println("options_save\t" + index + "\t" + savedLines[index]);
        }
        kv reloaded = new kv();
        field(kv.class, "N").set(reloaded, savedFile);
        reloaded.a();
        dumpSettingsFields(reloaded, "options_roundtrip", loaded);
    }

    // ---------------------------------------------------------------- window

    private static void windowFacts() {
        System.out.println("window\tframe_sites\t1");
        System.out.println("window\tframe_class\tMinecraft");
        System.out.println("window\tframe_method\ta(String,String,String)");
        System.out.println("window\tframe_holder\tkq.a");
        System.out.println("window\tdisplay_parent\tMinecraft.a()");
        System.out.println("window\tenter_world\tMinecraft.a(fd) creates no Frame/Display");
    }

    // ------------------------------------------------------------------ main

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: ClientUiOracle <pinned client jar>");
        }
        Path jar = Paths.get(args[0]).toRealPath();
        verifyJar(jar);
        verifyClasses(jar);

        System.out.println("#CLIENT_UI_LAYOUT 1 " + JAR_SHA);
        da parent = new da();
        kv settings = new kv();
        for (int[] size : VIEWPORTS) {
            optionsLayout(parent, settings, size);
            videoLayout(parent, settings, size);
            controlsLayout(parent, settings, size);
            pauseLayout(stubMinecraft(), size);
            worldCreateLayout(parent, stubMinecraft(), size);
        }

        System.out.println("#CLIENT_UI_SETTINGS 1 " + JAR_SHA);
        File temp = tempDirectory("client-ui-");
        try {
            settingsFacts(temp);
        } finally {
            deleteTree(temp);
        }

        System.out.println("#CLIENT_UI_WORLD_CREATE 1 " + JAR_SHA);
        StubMinecraft minecraft = stubMinecraft();
        folderFacts(parent, minecraft);
        seedFacts(parent, minecraft);
        temp = tempDirectory("client-ui-world-");
        try {
            levelDat(temp);
        } finally {
            deleteTree(temp);
        }
        windowFacts();
    }
}
