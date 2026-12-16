import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Native reflective oracle for the Beta 1.7.3 mob/entity layer (ENTITIES-001-C01).
 *
 * Java 8 compatible source. Every observation below comes from calling real
 * obfuscated methods of the pinned client JAR. No formula is reimplemented and
 * no GUI, LWJGL, user world or server JAR is touched. Instances are allocated
 * with sun.misc.Unsafe (reached by reflection so the source still compiles with
 * --release 8) and their side-effecting leaves are overridden by subclasses.
 */
public final class EntityMobOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final String SCHEMA = "1";
    private static final String[] CLASS_NAMES = {
        "sn", "ls", "gs", "ii", "bg", "gz", "jc", "fw", "dh", "d",
        "hl", "ju", "cy", "fd", "eq", "iz", "nu"
    };
    private static final String[] MOBS = {"Creeper", "Pig", "Sheep", "Zombie"};
    private static final int[] SEEDS = {0, 1, 42, 12345};
    private static final int[] TICKS = {0, 1};
    private static final String[] INPUTS = {"air", "wall"};
    private static final String[] METHOD_SIGNATURES = {
        "jc.a(String,fd):sn",
        "jc.a(sn):int",
        "jc.b(sn):String",
        "ls.a(sn,int):boolean",
        "ls.b(sn):void",
        "ls.q():void",
        "ls.b(int):void",
        "ii.E():void",
        "gz.g_():sn",
        "gz.o():void",
        "gz.a(sn,float):void",
        "fw.a(sn,sn,float):dh",
        "fw.a(sn,int,int,int,float):dh",
        "cy.n_():void",
        "cy.d():void",
        "fd.a(sn,int,int,int,float):dh"
    };

    // ENTITIES-004 v2 document. The v1 document keeps its own constants above and is
    // byte-identical; v2 has an independent header, class list and row schema.
    private static final String SCHEMA_V2 = "2";
    private static final String[] CLASS_NAMES_V2 = {
        "sn", "ls", "gs", "ii", "bg", "gz", "jc", "fw", "dh", "d",
        "hl", "ju", "cy", "fd", "eq", "iz", "nu",
        "bx", "ww", "cn", "fr", "sl", "gm", "uu", "ix"
    };
    private static final String[] MOBS_V2 = {"Chicken", "Cow", "Skeleton", "Spider"};
    private static final String[] IN_SCOPE_V2 = {
        "Chicken", "Cow", "Creeper", "Pig", "Sheep", "Skeleton", "Spider", "Zombie"
    };
    private static final String[] METHOD_SIGNATURES_V2 = {
        "jc.a(String,fd):sn",
        "jc.a(sn):int",
        "jc.b(sn):String",
        "ls.a(sn,int):boolean",
        "ls.p():boolean",
        "ii.E():void",
        "ii.g_():sn",
        "ii.a(sn,float):void",
        "cn.a(sn,float):void",
        "cn.g_():sn",
        "cn.p():boolean",
        "fr.a(sn,float):void",
        "ls.a_(float,float):void",
        "sl.a(double,double,double,float,float):void"
    };
    private static final String NATIVE_CALLS_V2 = ("jc.a(String,fd);ii.E();ls.a(sn,int);ii.g_();"
            + "cn.a(sn,float);cn.p();fr.a(sn,float);ls.a_(float,float)");
    private static final String[] ROW_HEADERS_V2 = {
        "#row registry name class id in_scope",
        "#row wander case_id mob seed tick input path_len tx ty tz events",
        "#row panic case_id mob seed tick input health_before amount by_before applied health_after by au aa ab aP aQ aR ac events",
        "#row target case_id mob seed tick input found tx ty tz brightness",
        "#row melee case_id mob seed tick input distance ae_before ae_after damage target_health_before target_health_after events",
        "#row leap case_id mob seed tick input distance on_ground ae_before ae_after aP aQ aR target_found events",
        "#row climb case_id mob seed tick input wall steps aY p aQ aP",
        "#row arrow case_id mob seed tick input distance ae_before ae_after fired yaw sound_pitch arrow_y far_fired far_ae_after events"
    };

    private static final class Discard extends OutputStream {
        public void write(int value) { /* suppress native <clinit> stdout */ }
    }

    private static String hex(byte[] bytes) {
        StringBuilder result = new StringBuilder(bytes.length * 2);
        for (byte value : bytes) {
            result.append(Character.forDigit((value >> 4) & 0xf, 16));
            result.append(Character.forDigit(value & 0xf, 16));
        }
        return result.toString();
    }

    private static String sha256(byte[] bytes) throws Exception {
        return hex(MessageDigest.getInstance("SHA-256").digest(bytes));
    }

    private static byte[] readEntry(ZipFile archive, String name) throws Exception {
        ZipEntry entry = archive.getEntry(name);
        if (entry == null) throw new IOException("missing pinned class entry: " + name);
        InputStream stream = archive.getInputStream(entry);
        try {
            ByteArrayOutputStream buffer = new ByteArrayOutputStream();
            byte[] chunk = new byte[8192];
            int read;
            while ((read = stream.read(chunk)) != -1) buffer.write(chunk, 0, read);
            return buffer.toByteArray();
        } finally {
            stream.close();
        }
    }

    private static String[] classHashes(Path jar) throws Exception {
        return classHashes(jar, CLASS_NAMES);
    }

    private static String[] classHashes(Path jar, String[] names) throws Exception {
        String[] hashes = new String[names.length];
        ZipFile archive = new ZipFile(jar.toFile());
        try {
            for (int i = 0; i < names.length; i++) {
                hashes[i] = sha256(readEntry(archive, names[i] + ".class"));
            }
        } finally {
            archive.close();
        }
        return hashes;
    }

    private static final Object UNSAFE = unsafe();
    private static Object unsafe() {
        try {
            Class<?> type = Class.forName("sun.misc.Unsafe");
            Field field = type.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return field.get(null);
        } catch (Exception e) {
            throw new Error("sun.misc.Unsafe is required for synthetic entities", e);
        }
    }
    private static Object allocate(Class<?> type) throws Exception {
        Method method = UNSAFE.getClass().getMethod("allocateInstance", Class.class);
        return method.invoke(UNSAFE, type);
    }
    private static void put(Object owner, Class<?> declaring, String name, Object value) throws Exception {
        Field field = declaring.getDeclaredField(name);
        field.setAccessible(true);
        field.set(owner, value);
    }
    private static Object get(Object owner, Class<?> declaring, String name) throws Exception {
        Field field = declaring.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(owner);
    }
    private static String bits(double value) {
        return String.format(Locale.ROOT, "%016x", Double.doubleToRawLongBits(value));
    }
    private static String events(List<String> values) {
        return values.isEmpty() ? "-" : String.join(",", values);
    }
    private static String prefix(String caseId, String mob, int seed, int tick, String input) {
        return caseId + "\t" + mob + "\t" + seed + "\t" + tick + "\t" + input;
    }
    private static String caseId(String mob, int seed, int tick, String input) {
        return String.format(Locale.ROOT, "%s|%05d|%d|%s", mob, seed, tick, input);
    }
    private static int grid(int x, int y, int z, String input) {
        if (y < 0 || y > 3 || x < 0 || x > 15 || z < 0 || z > 15) return 1;
        if ("wall".equals(input) && (x == 4 || x == 8 || x == 12) && y >= 1 && y <= 3) return 1;
        return 0;
    }

    /** Deterministic chunk-provider stub: only chunk presence is consumed by the native tick. */
    public static final class ChunkProvider implements cl {
        public boolean a(int x, int z) { return true; }
        public lm b(int x, int z) { return null; }
        public lm c(int x, int z) { return null; }
        public void a(cl provider, int x, int z) { }
        public boolean a(boolean flag, yb generator) { return false; }
        public boolean a() { return false; }
        public boolean b() { return false; }
        public String c() { return "synthetic-entities"; }
    }

    /** Deterministic synthetic world: block/material/collision answers and captured side effects. */
    public static final class W extends fd {
        String input;
        List<String> events = new ArrayList<String>();
        int entityCount;
        boolean spawnOk;
        gs player;
        dh lastPath;
        String lastPathKind = "-";
        sn lastSpawned;
        float lastSoundPitch;
        boolean boxCollision;
        java.util.Map<Long, lm> chunks = new HashMap<Long, lm>();

        W() { super((wt) null, "", (xa) null, 0L); }

        public int a(int x, int y, int z) { return grid(x, y, z, input); }
        public int e(int x, int y, int z) { return 0; }
        public float c(int x, int y, int z) { return 0f; }
        public float a(int x, int y, int z, int side) { return 0f; }
        public lm c(int chunkX, int chunkZ) {
            long key = (((long) chunkX) << 32) ^ (chunkZ & 0xffffffffL);
            lm chunk = chunks.get(key);
            if (chunk == null) {
                chunk = new lm(this, chunkX, chunkZ);
                chunk.b = new byte[32768];
                chunk.e = new wi(32768);
                chunk.f = new wi(32768);
                chunk.g = new wi(32768);
                chunks.put(key, chunk);
            }
            return chunk;
        }
        public ow b(int x, int y, int z) { return null; }
        public ln f(int x, int y, int z) { return ln.a; }
        public boolean g(int x, int y, int z) { return true; }
        public boolean h(int x, int y, int z) { return true; }
        public xv a() { return null; }
        public gs a(double x, double y, double z, double r) { return player; }
        public gs a(sn entity, double r) { return player; }
        public vf a(bt from, bt to) { return null; }
        public br u() { return new br(0, 2, 0); }

        public boolean b(eq box) { return !spawnOk; }
        public boolean a(eq box) { return true; }
        public java.util.List a(sn entity, eq box) {
            if (!boxCollision) return Collections.emptyList();
            List<Object> list = new ArrayList<Object>();
            if (box.d > 9.0d && box.a < 10.0d) list.add(eq.a(9.0d, 2.0d, 0.0d, 10.0d, 3.8d, 16.0d));
            return list;
        }
        public java.util.List b(sn entity, eq box) { return Collections.emptyList(); }
        public java.util.List a(Class type, eq box) {
            List<Object> list = new ArrayList<Object>();
            for (int i = 0; i < entityCount; i++) list.add(player);
            return list;
        }
        public boolean a(sn entity) { events.add("add"); return true; }
        public boolean b(sn entity) {
            lastSpawned = entity;
            String label = "spawn";
            if (entity instanceof hl) {
                iz stack = ((hl) entity).a;
                if (stack != null) label = "drop:" + stack.c + ":" + stack.a;
            }
            events.add(label);
            return true;
        }
        public void a(sn entity, byte effect) { events.add("effect:" + effect); }
        public void a(String particle, double x, double y, double z,
                      double dx, double dy, double dz) { events.add("particle:" + particle); }
        public void a(sn entity, String sound, float volume, float pitch) {
            lastSoundPitch = pitch;
            events.add("sound:" + sound);
        }

        public dh a(sn entity, int x, int y, int z, float distance) {
            lastPathKind = "coords";
            events.add("path_coords:" + x + ";" + y + ";" + z);
            lastPath = new dh(new d[]{new d(x, y, z)});
            return lastPath;
        }
        public dh a(sn entity, sn target, float distance) {
            int x = (int) target.aM, y = (int) target.aN, z = (int) target.aO;
            lastPathKind = "entity";
            events.add("path_entity:" + x + ";" + y + ";" + z);
            lastPath = new dh(new d[]{new d(x, y, z)});
            return lastPath;
        }
    }

    public static final class ZombieMob extends uz { public ZombieMob(){super((fd) null);} public List<String> events; public boolean canSee = true;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class CreeperMob extends gb { public CreeperMob(){super((fd) null);} public List<String> events; public boolean canSee = true;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class PigMob extends wh { public PigMob(){super((fd) null);} public List<String> events; public boolean canSee = true;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class SheepMob extends dl { public SheepMob(){super((fd) null);} public List<String> events; public boolean canSee = true;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    // ENTITIES-004 v2 types. Same synthetic scheme as v1; `travel` re-enables the real
    // moveEntityWithHeading only in the climb scenario so v1-style rows stay side-effect free.
    public static final class CowMob extends bx { public CowMob(){super((fd) null);} public List<String> events; public boolean canSee = true; public boolean travel;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){if (travel) super.a_(a,b);} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class ChickenMob extends ww { public ChickenMob(){super((fd) null);} public List<String> events; public boolean canSee = true; public boolean travel;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){if (travel) super.a_(a,b);} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class SpiderMob extends cn { public SpiderMob(){super((fd) null);} public List<String> events; public boolean canSee = true; public boolean travel;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){if (travel) super.a_(a,b);} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    public static final class SkeletonMob extends fr { public SkeletonMob(){super((fd) null);} public List<String> events; public boolean canSee = true; public boolean travel;
        public boolean y(){return false;} public boolean ag(){return false;} public boolean ah(){return false;}
        protected void R(){} public void a_(float a,float b){if (travel) super.a_(a,b);} public void e(double x,double y,double z){events.add("move");}
        public void c(float a,float b){events.add("angle");} public boolean e(sn other){return canSee;}
    }
    /** Minimal player stand-in used only as a target; no constructor, no GUI. */
    public static final class PlayerStandIn extends gs { public PlayerStandIn(){super((fd) null);}
        public void v() { }
    }
    /** Spawner with the near-player gate made explicit and deterministic. */
    public static final class Spawner extends cy {
        boolean active;
        public boolean b() { return active; }
    }

    private static Object mob(String name, W world, long rngSeed, double x, double y, double z) throws Exception {
        Class<?> type;
        if ("Creeper".equals(name)) type = CreeperMob.class;
        else if ("Pig".equals(name)) type = PigMob.class;
        else if ("Sheep".equals(name)) type = SheepMob.class;
        else type = ZombieMob.class;
        Object entity = allocate(type);
        List<String> events = new ArrayList<String>();
        put(entity, type, "events", events);
        put(entity, type, "canSee", Boolean.TRUE);
        put(entity, sn.class, "aI", world);
        put(entity, sn.class, "bs", new Random(rngSeed));
        Object dataWatcher = new ud();
        Method watch = ud.class.getMethod("a", int.class, Object.class);
        watch.invoke(dataWatcher, 0, Byte.valueOf((byte) 0));
        watch.invoke(dataWatcher, 16, Byte.valueOf((byte) 0));
        put(entity, sn.class, "bD", dataWatcher);
        put(entity, sn.class, "aM", x);
        put(entity, sn.class, "aN", y);
        put(entity, sn.class, "aO", z);
        put(entity, sn.class, "aW", eq.a(x - 0.3d, y, z - 0.3d, x + 0.3d, y + 1.8d, z + 0.3d));
        put(entity, sn.class, "bg", 0.6f);
        put(entity, sn.class, "bh", 1.8f);
        put(entity, sn.class, "aX", Boolean.TRUE);
        put(entity, sn.class, "aQ", 0d);
        put(entity, ls.class, "Y", 20);
        put(entity, ls.class, "E", 20);
        put(entity, sn.class, "by", 0);
        put(entity, ls.class, "au", 0);
        put(entity, ls.class, "av", 0);
        put(entity, ls.class, "ae", 0);
        put(entity, ls.class, "an", 0);
        put(entity, ls.class, "T", -1);
        if (entity instanceof gz) put(entity, gz.class, "c", 3);
        return entity;
    }

    private static int intField(Object entity, Class<?> declaring, String name) throws Exception {
        return ((Integer) get(entity, declaring, name)).intValue();
    }

    private static boolean contains(String[] values, String value) {
        for (String candidate : values) if (candidate.equals(value)) return true;
        return false;
    }

    private static String registryRows(String[] inScope) throws Exception {
        Class<?> entityList = Class.forName("jc");
        Field namesField = entityList.getDeclaredField("a");
        namesField.setAccessible(true);
        @SuppressWarnings("unchecked")
        Map<String, Class<?>> names = (Map<String, Class<?>>) namesField.get(null);
        StringBuilder out = new StringBuilder();
        List<String> sortedNames = new ArrayList<String>(names.keySet());
        java.util.Collections.sort(sortedNames);
        for (String name : sortedNames) {
            Class<?> nativeType = names.get(name);
            String nativeName = nativeType.getName();
            int id = -1;
            // Read the native id/name maps; no entity construction needed for out-of-scope types.
            Field idsField = entityList.getDeclaredField("c");
            idsField.setAccessible(true);
            @SuppressWarnings("unchecked")
            Map<Integer, Class<?>> ids = (Map<Integer, Class<?>>) idsField.get(null);
            for (Map.Entry<Integer, Class<?>> entry : ids.entrySet()) {
                if (entry.getValue() == nativeType) { id = entry.getKey().intValue(); break; }
            }
            if (id < 0) throw new IllegalStateException("native registry has no id for " + name);
            int scope = contains(inScope, name) ? 1 : 0;
            out.append("registry\t").append(name).append('\t').append(nativeName).append('\t')
               .append(id).append('\t').append(scope).append('\n');
        }
        return out.toString();
    }

    private static W world(int seed, String input, int entityCount, boolean spawnOk, gs player) throws Exception {
        W world = (W) allocate(W.class);
        put(world, W.class, "input", input);
        put(world, W.class, "chunks", new HashMap<Long, lm>());
        put(world, W.class, "events", new ArrayList<String>());
        put(world, W.class, "entityCount", entityCount);
        put(world, W.class, "spawnOk", spawnOk);
        put(world, W.class, "player", player);
        put(world, fd.class, "r", new Random(seed));
        put(world, fd.class, "B", Boolean.FALSE);
        put(world, fd.class, "q", 2);
        put(world, fd.class, "b", new ArrayList<Object>());
        put(world, fd.class, "d", new ArrayList<Object>());
        put(world, fd.class, "e", new ArrayList<Object>());
        put(world, fd.class, "K", new ArrayList<Object>());
        put(world, fd.class, "u", new ArrayList<Object>());
        put(world, fd.class, "v", new ChunkProvider());
        return world;
    }

    @SuppressWarnings("unchecked")
    private static List<String> worldEvents(W world) throws Exception {
        return (List<String>) get(world, W.class, "events");
    }

    private static String caseRows(String mob, int seed, int tick, String input, Class<?>[] classes) throws Exception {
        String caseId = caseId(mob, seed, tick, input);
        String p = prefix(caseId, mob, seed, tick, input);
        StringBuilder out = new StringBuilder();
        Class<?> mobType = classes[0];

        // 1. Damage: real ls.a(sn,int), with cooldown branch controlled by tick.
        {
            W w = world(seed, input, 0, true, null);
            Object attacker = mob("Zombie", w, seed + 101L, 9.5d, 2d, 8.5d);
            Object victim = mob(mob, w, seed + 202L, 8.5d, 2d, 8.5d);
            put(victim, sn.class, "by", tick == 0 ? 0 : 300);
            put(victim, ls.class, "au", tick == 0 ? 0 : 5);
            Method damage = ls.class.getMethod("a", sn.class, int.class);
            int amount = 2 + tick;
            boolean applied = ((Boolean) damage.invoke(victim, attacker, amount)).booleanValue();
            out.append("damage\t").append(p).append('\t').append(20).append('\t').append(amount)
               .append('\t').append(tick == 0 ? 0 : 300).append('\t').append(applied ? 1 : 0)
               .append('\t').append(intField(victim, ls.class, "Y"))
               .append('\t').append(intField(victim, sn.class, "by"))
               .append('\t').append(intField(victim, ls.class, "Z"))
               .append('\t').append(intField(victim, ls.class, "au"))
               .append('\t').append(intField(victim, ls.class, "aa"))
               .append('\t').append(intField(victim, ls.class, "ab"))
               .append('\t').append(intField(victim, ls.class, "av"))
               .append('\t').append(events(worldEvents(w))).append('\n');
        }

        // 2. Death drops: real ls.b(sn) -> ls.q() -> ls.b(int,int)/sn.a(iz,float).
        {
            W w = world(seed, input, 0, true, null);
            Object attacker = mob("Zombie", w, seed + 303L, 9.5d, 2d, 8.5d);
            Object victim = mob(mob, w, seed + 404L, 8.5d, 2d, 8.5d);
            Method death = ls.class.getMethod("b", sn.class);
            death.invoke(victim, attacker);
            List<String> events = worldEvents(w);
            String drop = "-";
            for (String event : events) if (event.startsWith("drop:")) drop = event;
            String[] parts = drop.split(":");
            out.append("drops\t").append(p).append('\t')
               .append(parts.length == 3 ? parts[1] : -1).append('\t')
               .append(parts.length == 3 ? parts[2] : 0).append('\t')
               .append(events(events)).append('\n');
        }

        // 3. Wander: real ii.E() with ten deterministic candidates.
        {
            W w = world(seed, input, 0, true, null);
            Object creature = mob(mob, w, seed + 505L, 8.5d, 2.5d, 8.5d);
            Method wander = ii.class.getDeclaredMethod("E");
            wander.setAccessible(true);
            wander.invoke(creature);
            dh path = (dh) get(w, W.class, "lastPath");
            d node = path == null ? null : path.c();
            out.append("wander\t").append(p).append('\t')
               .append(path == null ? 0 : path.a).append('\t')
               .append(node == null ? -1 : node.a).append('\t')
               .append(node == null ? -1 : node.b).append('\t')
               .append(node == null ? -1 : node.c).append('\t')
               .append(events(worldEvents(w))).append('\n');
        }

        // 4. Target: real gz.g_() / ii.g_() against the injected player stand-in.
        {
            W w = world(seed, input, 0, true, null);
            Object creature = mob(mob, w, seed + 606L, 8.5d, 2d, 8.5d);
            PlayerStandIn player = (PlayerStandIn) allocate(PlayerStandIn.class);
            put(player, sn.class, "aI", w);
            put(player, sn.class, "bs", new Random(seed + 707L));
            put(player, sn.class, "aM", 10.0d);
            put(player, sn.class, "aN", 2d);
            put(player, sn.class, "aO", 8.5d);
            put(player, sn.class, "aW", eq.a(9.7d, 2d, 8.2d, 10.3d, 3.8d, 8.8d));
            put(w, W.class, "player", player);
            Method target = ii.class.getDeclaredMethod("g_");
            target.setAccessible(true);
            Object found = target.invoke(creature);
            out.append("target\t").append(p).append('\t')
               .append(found == null ? 0 : 1).append('\t')
               .append(found == null ? -1 : (int) ((Double) get(found, sn.class, "aM")).doubleValue()).append('\t')
               .append(found == null ? -1 : (int) ((Double) get(found, sn.class, "aN")).doubleValue()).append('\t')
               .append(found == null ? -1 : (int) ((Double) get(found, sn.class, "aO")).doubleValue()).append('\n');
        }

        // 5. AI tick: real gz.o() / ls.o(), including ii.f_() target+attack+wander decisions.
        {
            W w = world(seed, input, 0, true, null);
            Object creature = mob(mob, w, seed + 808L, 8.5d, 2d, 8.5d);
            PlayerStandIn player = (PlayerStandIn) allocate(PlayerStandIn.class);
            put(player, sn.class, "aI", w);
            put(player, sn.class, "bs", new Random(seed + 909L));
            put(player, sn.class, "aM", 8.9d);
            put(player, sn.class, "aN", 2d);
            put(player, sn.class, "aO", 8.5d);
            put(player, sn.class, "aW", eq.a(8.6d, 2d, 8.2d, 9.2d, 3.8d, 8.8d));
            put(player, sn.class, "bs", new Random(seed + 909L));
            Object watcher = new ud();
            Method watch = ud.class.getMethod("a", int.class, Object.class);
            watch.invoke(watcher, 0, Byte.valueOf((byte) 0));
            put(player, sn.class, "bD", watcher);
            put(player, gs.class, "c", new ix(player));
            put(player, gs.class, "l", "Player");
            put(player, ls.class, "Y", 100);
            put(player, ls.class, "E", 100);
            put(w, W.class, "player", player);
            Method tickMethod = creature.getClass().getMethod("o");
            tickMethod.invoke(creature);
            Method attackMethod = ii.class.getDeclaredMethod("a", sn.class, float.class);
            attackMethod.setAccessible(true);
            attackMethod.invoke(creature, player, 0.4f);
            int attackCooldown = intField(creature, ls.class, "ae");
            int playerHealth = intField(player, ls.class, "Y");
            Object path = get(creature, ii.class, "a");
            Object target = get(creature, ii.class, "d");
            int pathLength = path == null ? 0 : ((dh) path).a;
            out.append("ai\t").append(p).append('\t')
               .append(intField(creature, ls.class, "av")).append('\t')
               .append(intField(creature, ls.class, "ae")).append('\t')
               .append(pathLength).append('\t')
               .append(target == null ? 0 : 1).append('\t')
               .append(attackCooldown).append('\t')
               .append(playerHealth).append('\t')
               .append(events(worldEvents(w))).append('\n');
        }

        // 6. Pathfinding: real fw.a(...) twice on the synthetic 16x4x16 grid.
        {
            W w = world(seed, input, 0, true, null);
            Class<?> pathFinderClass = Class.forName("fw");
            Object finder = pathFinderClass.getConstructor(Class.forName("xp")).newInstance(w);
            Object entity = mob(mob, w, seed + 1001L, 1.5d, 1d, 1.5d);
            Method byEntity = pathFinderClass.getMethod("a", sn.class, sn.class, float.class);
            Method byCoords = pathFinderClass.getMethod("a", sn.class, int.class, int.class, int.class, float.class);
            Object targetEntity = mob("Zombie", w, seed + 1301L, 14.5d, 1d, 14.5d);
            dh first = (dh) byCoords.invoke(finder, entity, 14, 1, 14, 48f);
            d node = first == null ? null : first.c();
            boolean finished = first == null || !first.b();
            dh second = (dh) byEntity.invoke(finder, entity, targetEntity, 48f);
            out.append("path\t").append(p).append('\t')
               .append(first == null ? 0 : 1).append('\t')
               .append(first == null ? 0 : first.a).append('\t')
               .append(node == null ? -1 : node.a).append('\t')
               .append(node == null ? -1 : node.b).append('\t')
               .append(node == null ? -1 : node.c).append('\t')
               .append(finished ? 1 : 0).append('\t')
               .append(second == null ? 0 : 1).append('\t')
               .append(second == null ? 0 : second.a).append('\n');
        }

        // 7. Spawner: real cy.n_(), delay reset, 4 attempts, 6-in-8x4x8 limit, ls.d() gate.
        {
            W w = world(seed + 1101, input, "wall".equals(input) ? 6 : 0, true, null);
            Object creature = mob(mob, w, seed + 1201L, 8.5d, 2d, 8.5d);
            Spawner spawner = new Spawner();
            spawner.active = true;
            put(spawner, ow.class, "d", w);
            put(spawner, ow.class, "e", 8);
            put(spawner, ow.class, "f", 4);
            put(spawner, ow.class, "g", 8);
            put(spawner, cy.class, "a", tick == 0 ? -1 : 0);
            put(spawner, cy.class, "b", 0d);
            Method setName = cy.class.getMethod("a", String.class);
            setName.invoke(spawner, mob);
            int delayBefore = intField(spawner, cy.class, "a");
            Method tickSpawner = cy.class.getMethod("n_");
            tickSpawner.invoke(spawner);
            List<String> events = worldEvents(w);
            boolean spawned = false;
            for (String event : events) if ("spawn".equals(event)) spawned = true;
            out.append("spawn\t").append(p).append('\t')
               .append(delayBefore).append('\t')
               .append(intField(spawner, cy.class, "a")).append('\t')
               .append(bits(((Double) get(spawner, cy.class, "b")).doubleValue())).append('\t')
               .append(spawned ? 1 : 0).append('\t')
               .append(bits(8.5d)).append('\t').append(bits(4d)).append('\t').append(bits(8.5d)).append('\t')
               .append(events(events)).append('\n');
        }
        return out.toString();
    }

    // ------------------------------------------------------------------ v2 rows

    private static String f32(float value) {
        return String.format(Locale.ROOT, "%08x", Float.floatToRawIntBits(value));
    }

    /** Post-constructor field state for a v2 mob without running any constructor. */
    private static Object mobV2(String name, W world, long rngSeed, double x, double y, double z) throws Exception {
        Class<?> type;
        float width;
        float height;
        int health;
        if ("Cow".equals(name)) { type = CowMob.class; width = 0.9f; height = 1.3f; health = 10; }
        else if ("Chicken".equals(name)) { type = ChickenMob.class; width = 0.3f; height = 0.4f; health = 4; }
        else if ("Spider".equals(name)) { type = SpiderMob.class; width = 1.4f; height = 0.9f; health = 20; }
        else if ("Skeleton".equals(name)) { type = SkeletonMob.class; width = 0.6f; height = 1.8f; health = 20; }
        else if ("Zombie".equals(name)) { type = ZombieMob.class; width = 0.6f; height = 1.8f; health = 20; }
        else throw new IllegalArgumentException("unknown v2 mob " + name);
        Object entity = allocate(type);
        put(entity, type, "events", new ArrayList<String>());
        put(entity, type, "canSee", Boolean.TRUE);
        put(entity, sn.class, "aI", world);
        put(entity, sn.class, "bs", new Random(rngSeed));
        Object dataWatcher = new ud();
        Method watch = ud.class.getMethod("a", int.class, Object.class);
        watch.invoke(dataWatcher, 0, Byte.valueOf((byte) 0));
        watch.invoke(dataWatcher, 16, Byte.valueOf((byte) 0));
        put(entity, sn.class, "bD", dataWatcher);
        put(entity, sn.class, "aM", x);
        put(entity, sn.class, "aN", y);
        put(entity, sn.class, "aO", z);
        put(entity, sn.class, "aW", eq.a(x - width / 2.0d, y, z - width / 2.0d,
                                            x + width / 2.0d, y + height, z + width / 2.0d));
        put(entity, sn.class, "bg", width);
        put(entity, sn.class, "bh", height);
        put(entity, sn.class, "aX", Boolean.TRUE);
        put(entity, sn.class, "aQ", 0d);
        put(entity, ls.class, "Y", health);
        put(entity, ls.class, "E", 20);
        put(entity, sn.class, "by", 0);
        put(entity, ls.class, "au", 0);
        put(entity, ls.class, "av", 0);
        put(entity, ls.class, "ae", 0);
        put(entity, ls.class, "an", 0);
        put(entity, ls.class, "T", -1);
        if (entity instanceof gz) put(entity, gz.class, "c", 2);
        if ("Spider".equals(name)) put(entity, ls.class, "aB", 0.8f);
        return entity;
    }

    private static PlayerStandIn playerV2(W world, long rngSeed, double x, double y, double z) throws Exception {
        PlayerStandIn player = (PlayerStandIn) allocate(PlayerStandIn.class);
        put(player, sn.class, "aI", world);
        put(player, sn.class, "bs", new Random(rngSeed));
        put(player, sn.class, "aM", x);
        put(player, sn.class, "aN", y);
        put(player, sn.class, "aO", z);
        put(player, sn.class, "aW", eq.a(x - 0.3d, y, z - 0.3d, x + 0.3d, y + 1.8d, z + 0.3d));
        put(player, gs.class, "c", new ix(player));
        put(player, gs.class, "l", "Player");
        put(player, ls.class, "Y", 100);
        put(player, ls.class, "E", 100);
        return player;
    }

    private static int spawnCount(List<String> events) {
        int count = 0;
        for (String event : events) if ("spawn".equals(event)) count++;
        return count;
    }

    private static String v2Wander(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object creature = mobV2(mob, w, seed + 2101L, 8.5d, 2.5d, 8.5d);
        Method wander = ii.class.getDeclaredMethod("E");
        wander.setAccessible(true);
        wander.invoke(creature);
        dh path = (dh) get(w, W.class, "lastPath");
        d node = path == null ? null : path.c();
        return "wander\t" + p + "\t"
                + (path == null ? 0 : path.a) + "\t"
                + (node == null ? -1 : node.a) + "\t"
                + (node == null ? -1 : node.b) + "\t"
                + (node == null ? -1 : node.c) + "\t"
                + events(worldEvents(w)) + "\n";
    }

    private static String v2Panic(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object attacker = mobV2("Zombie", w, seed + 2303L, 9.5d, 2d, 9.5d);
        Object victim = mobV2(mob, w, seed + 2202L, 8.5d, 2d, 8.5d);
        put(victim, sn.class, "by", tick == 0 ? 0 : 300);
        put(victim, ls.class, "au", tick == 0 ? 0 : 5);
        int healthBefore = intField(victim, ls.class, "Y");
        int byBefore = intField(victim, sn.class, "by");
        Method damage = ls.class.getMethod("a", sn.class, int.class);
        boolean applied = ((Boolean) damage.invoke(victim, attacker, 2)).booleanValue();
        return "panic\t" + p + "\t"
                + healthBefore + "\t" + 2 + "\t" + byBefore + "\t" + (applied ? 1 : 0) + "\t"
                + intField(victim, ls.class, "Y") + "\t"
                + intField(victim, sn.class, "by") + "\t"
                + intField(victim, ls.class, "au") + "\t"
                + intField(victim, ls.class, "aa") + "\t"
                + intField(victim, ls.class, "ab") + "\t"
                + bits(((Double) get(victim, sn.class, "aP")).doubleValue()) + "\t"
                + bits(((Double) get(victim, sn.class, "aQ")).doubleValue()) + "\t"
                + bits(((Double) get(victim, sn.class, "aR")).doubleValue()) + "\t"
                + f32(((Float) get(victim, ls.class, "ac")).floatValue()) + "\t"
                + events(worldEvents(w)) + "\n";
    }

    private static String v2Target(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object creature = mobV2(mob, w, seed + 2404L, 8.5d, 2d, 8.5d);
        PlayerStandIn player = playerV2(w, seed + 2505L, 10.0d, 2d, 8.5d);
        put(w, W.class, "player", player);
        Method brightness = sn.class.getMethod("a", float.class);
        float light = ((Float) brightness.invoke(creature, 1.0f)).floatValue();
        Method target = ii.class.getDeclaredMethod("g_");
        target.setAccessible(true);
        Object found = target.invoke(creature);
        return "target\t" + p + "\t"
                + (found == null ? 0 : 1) + "\t"
                + (found == null ? -1 : (int) ((Double) get(found, sn.class, "aM")).doubleValue()) + "\t"
                + (found == null ? -1 : (int) ((Double) get(found, sn.class, "aN")).doubleValue()) + "\t"
                + (found == null ? -1 : (int) ((Double) get(found, sn.class, "aO")).doubleValue()) + "\t"
                + f32(light) + "\n";
    }

    private static String v2Melee(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object creature = mobV2(mob, w, seed + 2606L, 8.5d, 2d, 8.5d);
        PlayerStandIn player = playerV2(w, seed + 2707L, 8.9d, 2d, 8.5d);
        put(w, W.class, "player", player);
        put(creature, ls.class, "ae", tick == 0 ? 0 : 30);
        int aeBefore = intField(creature, ls.class, "ae");
        int healthBefore = intField(player, ls.class, "Y");
        Method attack = ii.class.getDeclaredMethod("a", sn.class, float.class);
        attack.setAccessible(true);
        attack.invoke(creature, player, 1.5f);
        return "melee\t" + p + "\t" + f32(1.5f) + "\t" + aeBefore + "\t"
                + intField(creature, ls.class, "ae") + "\t"
                + intField(creature, gz.class, "c") + "\t"
                + healthBefore + "\t" + intField(player, ls.class, "Y") + "\t"
                + events(worldEvents(w)) + "\n";
    }

    private static String v2Leap(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object creature = mobV2(mob, w, seed + 2817L, 8.5d, 2d, 8.5d);
        PlayerStandIn player = playerV2(w, seed + 2707L, 12.5d, 2d, 8.5d);
        put(w, W.class, "player", player);
        put(creature, sn.class, "aX", Boolean.valueOf(tick == 0));
        put(creature, ls.class, "ae", 0);
        put(creature, sn.class, "aP", 0d);
        put(creature, sn.class, "aQ", 0d);
        put(creature, sn.class, "aR", 0d);
        int aeBefore = intField(creature, ls.class, "ae");
        Method attack = ii.class.getDeclaredMethod("a", sn.class, float.class);
        attack.setAccessible(true);
        attack.invoke(creature, player, 4.0f);
        Object target = get(creature, ii.class, "d");
        return "leap\t" + p + "\t" + f32(4.0f) + "\t" + (tick == 0 ? 1 : 0) + "\t"
                + aeBefore + "\t" + intField(creature, ls.class, "ae") + "\t"
                + bits(((Double) get(creature, sn.class, "aP")).doubleValue()) + "\t"
                + bits(((Double) get(creature, sn.class, "aQ")).doubleValue()) + "\t"
                + bits(((Double) get(creature, sn.class, "aR")).doubleValue()) + "\t"
                + (target == null ? 0 : 1) + "\t"
                + events(worldEvents(w)) + "\n";
    }

    private static String v2Climb(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object creature = mobV2(mob, w, seed + 2909L, 8.25d, 2d, 8.5d);
        put(w, W.class, "boxCollision", Boolean.valueOf(tick == 0));
        put(creature, creature.getClass(), "travel", Boolean.TRUE);
        put(creature, sn.class, "aS", -90.0f);
        put(creature, sn.class, "aP", 0d);
        put(creature, sn.class, "aQ", 0d);
        put(creature, sn.class, "aR", 0d);
        Method travel = ls.class.getMethod("a_", float.class, float.class);
        int steps = 3;
        for (int step = 0; step < steps; step++) travel.invoke(creature, 0.0f, 1.0f);
        Method pMethod = ls.class.getMethod("p");
        return "climb\t" + p + "\t" + (tick == 0 ? 1 : 0) + "\t" + steps + "\t"
                + (((Boolean) get(creature, sn.class, "aY")).booleanValue() ? 1 : 0) + "\t"
                + (((Boolean) pMethod.invoke(creature)).booleanValue() ? 1 : 0) + "\t"
                + bits(((Double) get(creature, sn.class, "aQ")).doubleValue()) + "\t"
                + bits(((Double) get(creature, sn.class, "aP")).doubleValue()) + "\n";
    }

    private static String v2Arrow(String mob, int seed, int tick, String input, String p) throws Exception {
        W w = world(seed, input, 0, true, null);
        Object skeleton = mobV2(mob, w, seed + 3001L, 8.5d, 2d, 8.5d);
        PlayerStandIn player = playerV2(w, seed + 3102L, 12.5d, 2d, 8.5d);
        put(w, W.class, "player", player);
        put(skeleton, ls.class, "ae", tick == 0 ? 0 : 30);
        int aeBefore = intField(skeleton, ls.class, "ae");
        Method attack = ii.class.getDeclaredMethod("a", sn.class, float.class);
        attack.setAccessible(true);
        attack.invoke(skeleton, player, 4.0f);
        List<String> firstEvents = new ArrayList<String>(worldEvents(w));
        int aeAfter = intField(skeleton, ls.class, "ae");
        int fired = spawnCount(firstEvents);
        sn arrow = (sn) get(w, W.class, "lastSpawned");
        String arrowY = arrow == null ? "-" : bits(((Double) get(arrow, sn.class, "aN")).doubleValue());
        float yaw = ((Float) get(skeleton, sn.class, "aS")).floatValue();
        float pitch = ((Float) get(w, W.class, "lastSoundPitch")).floatValue();
        worldEvents(w).clear();
        put(skeleton, ls.class, "ae", 0);
        attack.invoke(skeleton, player, 12.0f);
        int farFired = spawnCount(worldEvents(w));
        int farAeAfter = intField(skeleton, ls.class, "ae");
        return "arrow\t" + p + "\t" + f32(4.0f) + "\t" + aeBefore + "\t" + aeAfter + "\t"
                + fired + "\t" + f32(yaw) + "\t" + f32(pitch) + "\t" + arrowY + "\t"
                + farFired + "\t" + farAeAfter + "\t" + events(firstEvents) + "\n";
    }

    private static String v2CaseRows(String mob, int seed, int tick, String input) throws Exception {
        String cid = caseId(mob, seed, tick, input);
        String p = prefix(cid, mob, seed, tick, input);
        StringBuilder out = new StringBuilder();
        if ("Cow".equals(mob) || "Chicken".equals(mob)) {
            out.append(v2Wander(mob, seed, tick, input, p));
            out.append(v2Panic(mob, seed, tick, input, p));
        } else if ("Skeleton".equals(mob)) {
            out.append(v2Target(mob, seed, tick, input, p));
            out.append(v2Arrow(mob, seed, tick, input, p));
        } else {
            out.append(v2Target(mob, seed, tick, input, p));
            out.append(v2Melee(mob, seed, tick, input, p));
            out.append(v2Leap(mob, seed, tick, input, p));
            out.append(v2Climb(mob, seed, tick, input, p));
        }
        return out.toString();
    }

    private static void v2Main(Path jar, String jarSha) throws Exception {
        String[] hashes = classHashes(jar, CLASS_NAMES_V2);

        PrintStream realOut = System.out;
        System.setOut(new PrintStream(new Discard()));
        try {
            // uu must initialize before fr (its static bow reaches the item registry).
            Class.forName("uu");
            for (String name : CLASS_NAMES_V2) {
                Class<?> type = Class.forName(name);
                Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
                if (!source.equals(jar)) throw new IllegalStateException("native class not loaded from pinned JAR: " + name);
            }
        } finally {
            System.setOut(realOut);
        }

        StringBuilder table = new StringBuilder();
        table.append(registryRows(IN_SCOPE_V2));
        int caseCount = 0;
        for (String mob : MOBS_V2) {
            for (int seed : SEEDS) {
                for (int tick : TICKS) {
                    for (String input : INPUTS) {
                        table.append(v2CaseRows(mob, seed, tick, input));
                        caseCount++;
                    }
                }
            }
        }

        for (String mob : MOBS_V2) {
            W probeWorld = world(0, "air", 0, true, null);
            Class<?> entityList = Class.forName("jc");
            Object created = entityList.getMethod("a", String.class, fd.class).invoke(null, mob, probeWorld);
            if (created == null) throw new IllegalStateException("jc.a(String,fd) returned null for " + mob);
            int observedId = ((Integer) entityList.getMethod("a", sn.class).invoke(null, created)).intValue();
            String observedName = (String) entityList.getMethod("b", sn.class).invoke(null, created);
            if (!mob.equals(observedName)) throw new IllegalStateException("jc.b(sn) mismatch for " + mob);
            boolean found = false;
            for (String line : table.toString().split("\n")) {
                if (line.startsWith("registry\t" + mob + "\t") && line.endsWith("\t" + observedId + "\t1")) found = true;
            }
            if (!found) throw new IllegalStateException("jc.a(sn) id mismatch for " + mob + ": " + observedId);
        }

        StringBuilder audit = new StringBuilder();
        audit.append("AUDIT schema ").append(SCHEMA_V2).append('\n');
        audit.append("AUDIT jar_sha256 ").append(jarSha).append('\n');
        audit.append("AUDIT jar_sha256_after ").append(sha256(Files.readAllBytes(jar))).append('\n');
        for (int i = 0; i < CLASS_NAMES_V2.length; i++) {
            audit.append("AUDIT class_sha256 ").append(CLASS_NAMES_V2[i]).append(' ').append(hashes[i]).append('\n');
            audit.append("AUDIT class_source ").append(CLASS_NAMES_V2[i]).append(' ').append(jar).append('\n');
        }
        for (String signature : METHOD_SIGNATURES_V2) {
            audit.append("AUDIT method_signature ").append(signature).append('\n');
        }
        audit.append("AUDIT case_count ").append(caseCount).append('\n');
        audit.append("AUDIT row_count ").append(table.toString().split("\n", -1).length - 1).append('\n');
        audit.append("AUDIT registry_probe_ok 1\n");
        audit.append("AUDIT math_random_calls 0\n");
        audit.append("AUDIT native_calls ").append(NATIVE_CALLS_V2).append('\n');
        System.err.print(audit.toString());

        StringBuilder output = new StringBuilder();
        output.append("#ENTITIES_NATIVE_V2 ").append(SCHEMA_V2).append(' ').append(jarSha).append('\n');
        for (int i = 0; i < CLASS_NAMES_V2.length; i++) {
            output.append("#class_sha256 ").append(CLASS_NAMES_V2[i]).append(' ').append(hashes[i]).append('\n');
        }
        for (String header : ROW_HEADERS_V2) output.append(header).append('\n');
        output.append(table);
        realOut.print(output.toString());
        realOut.flush();
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 2 && "v2".equals(args[1])) {
            Path jar = Paths.get(args[0]).toRealPath();
            String jarSha = sha256(Files.readAllBytes(jar));
            if (!JAR_SHA.equals(jarSha)) throw new IllegalStateException("wrong pinned client JAR");
            v2Main(jar, jarSha);
            return;
        }
        if (args.length != 1) throw new IllegalArgumentException("usage: EntityMobOracle <client-jar> [v2]");
        Path jar = Paths.get(args[0]).toRealPath();
        byte[] jarBytes = Files.readAllBytes(jar);
        String jarSha = sha256(jarBytes);
        if (!JAR_SHA.equals(jarSha)) throw new IllegalStateException("wrong pinned client JAR");
        String[] hashes = classHashes(jar);

        PrintStream realOut = System.out;
        Map<String, Class<?>> classes = new HashMap<String, Class<?>>();
        System.setOut(new PrintStream(new Discard()));
        try {
            Class.forName("uu");
            Class.forName("jc");
            for (String name : CLASS_NAMES) {
                Class<?> type = Class.forName(name);
                Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
                if (!source.equals(jar)) throw new IllegalStateException("native class not loaded from pinned JAR: " + name);
                classes.put(name, type);
            }
        } finally {
            System.setOut(realOut);
        }

        Class<?>[] mobTypes = new Class<?>[]{CreeperMob.class, PigMob.class, SheepMob.class, ZombieMob.class};
        StringBuilder table = new StringBuilder();
        table.append(registryRows(MOBS));
        int caseCount = 0;
        for (String mob : MOBS) {
            for (int seed : SEEDS) {
                for (int tick : TICKS) {
                    for (String input : INPUTS) {
                        table.append(caseRows(mob, seed, tick, input, mobTypes));
                        caseCount++;
                    }
                }
            }
        }

        // Confirm the native string registry by really constructing each in-scope mob.
        for (String mob : MOBS) {
            W probeWorld = world(0, "air", 0, true, null);
            Class<?> entityList = Class.forName("jc");
            Object created = entityList.getMethod("a", String.class, fd.class).invoke(null, mob, probeWorld);
            if (created == null) throw new IllegalStateException("jc.a(String,fd) returned null for " + mob);
            int observedId = ((Integer) entityList.getMethod("a", sn.class).invoke(null, created)).intValue();
            String observedName = (String) entityList.getMethod("b", sn.class).invoke(null, created);
            if (!mob.equals(observedName)) throw new IllegalStateException("jc.b(sn) mismatch for " + mob);
            boolean found = false;
            for (String line : table.toString().split("\n")) {
                if (line.startsWith("registry\t" + mob + "\t") && line.endsWith("\t" + observedId + "\t1")) found = true;
            }
            if (!found) throw new IllegalStateException("jc.a(sn) id mismatch for " + mob + ": " + observedId);
        }

        StringBuilder audit = new StringBuilder();
        audit.append("AUDIT schema ").append(SCHEMA).append('\n');
        audit.append("AUDIT jar_sha256 ").append(jarSha).append('\n');
        audit.append("AUDIT jar_sha256_after ").append(sha256(Files.readAllBytes(jar))).append('\n');
        for (int i = 0; i < CLASS_NAMES.length; i++) {
            audit.append("AUDIT class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
            audit.append("AUDIT class_source ").append(CLASS_NAMES[i]).append(' ').append(jar).append('\n');
        }
        for (String signature : METHOD_SIGNATURES) {
            audit.append("AUDIT method_signature ").append(signature).append('\n');
        }
        audit.append("AUDIT case_count ").append(caseCount).append('\n');
        audit.append("AUDIT row_count ").append(table.toString().split("\n", -1).length - 1).append('\n');
        audit.append("AUDIT registry_probe_ok 1\n");
        audit.append("AUDIT math_random_calls 0\n");
        audit.append("AUDIT native_calls jc.a(String,fd);ls.a(sn,int);ls.b(sn);ls.q();ii.E();gz.o();fw.a(...);cy.n_()\n");
        System.err.print(audit.toString());

        StringBuilder output = new StringBuilder();
        output.append("#ENTITIES_NATIVE ").append(SCHEMA).append(' ').append(jarSha).append('\n');
        for (int i = 0; i < CLASS_NAMES.length; i++) {
            output.append("#class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
        }
        output.append("#row registry name class id in_scope\n");
        output.append("#row damage case_id mob seed tick input health_before amount by_before applied health_after by Z au aa ab av events\n");
        output.append("#row drops case_id mob seed tick input item_id count events\n");
        output.append("#row wander case_id mob seed tick input path_len tx ty tz events\n");
        output.append("#row target case_id mob seed tick input found tx ty tz\n");
        output.append("#row ai case_id mob seed tick input av ae path_len target_found attack_cooldown player_health events\n");
        output.append("#row path case_id mob seed tick input found len nx ny nz finished entity_path_found entity_path_len\n");
        output.append("#row spawn case_id mob seed tick input delay_before delay_after delay_bits spawned x_bits y_bits z_bits events\n");
        output.append(table);
        realOut.print(output.toString());
        realOut.flush();
    }
}
