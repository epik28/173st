import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

import org.lwjgl.opengl.GL11;

/**
 * Native reflective oracle for Beta 1.7.3 mob model geometry (ENTITIES-002-C01).
 *
 * Java 8 compatible source. Every number comes from constructing the real
 * obfuscated model classes and calling ko.a(0,0,0,0,0,0.0625) on them. No
 * formula is reimplemented, no entity is created and no world, GUI, LWJGL
 * native, GPU or OpenGL context is touched. org.lwjgl.opengl.GL11 is a no-op
 * stub that only counts glDrawArrays calls.
 *
 * Pose P0: ko.m = 0.0f, ko.n = false and all six render arguments are 0 except
 * the scale 0.0625f.
 */
public final class EntityRenderOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final String SCHEMA = "1";
    private static final String[] CLASS_NAMES = {
        "ko", "ps", "tz", "ib", "bt", "nw", "ge", "il", "eh", "nn", "mw", "ej", "fh", "in"
    };
    private static final String[] MOBS = {"Creeper", "Pig", "Sheep", "Zombie"};
    private static final String[] MODELS = {"il", "eh", "mw", "ej"};
    private static final float[] POSE = {0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0625f};
    private static final String[] METHOD_SIGNATURES = {
        "ko.a(FFFFFF)V",
        "ko.b(FFFFFF)V",
        "ps.a(F)V",
        "ps.a(FFF)V",
        "ps.a(FFFIIIF)V",
        "tz.a(Lnw;F)V",
        "tz.<init>([Lib;IIII)V",
        "ib.<init>(FFFFF)V",
        "nw.a()V",
        "nw.b()V",
        "nw.b(FFF)V",
        "nw.a(DDDDD)V",
        "ge.a(I)I",
        "in.a(F)F",
        "in.b(F)F",
        "il.<init>()V",
        "eh.<init>()V",
        "mw.<init>()V",
        "ej.<init>()V"
    };
    private static final String NATIVE_CALLS =
        "ko.a(FFFFFF);ko.b(FFFFFF);ps.a(F);tz.a(nw,F);nw.b();nw.b(FFF);nw.a(DDDDD);nw.a();ge.a(I);GL11.glDrawArrays";

    private static final class Discard extends OutputStream {
        public void write(int value) { /* suppress native <clinit> stdout */ }
    }

    private static final class Part {
        final Field field;
        final ps mesh;
        final String name;

        Part(Field field, ps mesh, String name) {
            this.field = field;
            this.mesh = mesh;
            this.name = name;
        }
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

    private static String bits(float value) {
        return String.format(Locale.ROOT, "%08x", Float.floatToRawIntBits(value));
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
        String[] hashes = new String[CLASS_NAMES.length];
        ZipFile archive = new ZipFile(jar.toFile());
        try {
            for (int i = 0; i < CLASS_NAMES.length; i++) {
                hashes[i] = sha256(readEntry(archive, CLASS_NAMES[i] + ".class"));
            }
        } finally {
            archive.close();
        }
        return hashes;
    }

    private static Object get(Object owner, Class<?> declaring, String name) throws Exception {
        Field field = declaring.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(owner);
    }

    private static void put(Object owner, Class<?> declaring, String name, Object value) throws Exception {
        Field field = declaring.getDeclaredField(name);
        field.setAccessible(true);
        field.set(owner, value);
    }

    private static float floatField(Object owner, Class<?> declaring, String name) throws Exception {
        return ((Float) get(owner, declaring, name)).floatValue();
    }

    private static boolean booleanField(Object owner, Class<?> declaring, String name) throws Exception {
        return ((Boolean) get(owner, declaring, name)).booleanValue();
    }

    private static Object newModel(Class<?> type) throws Exception {
        return type.getDeclaredConstructor().newInstance();
    }

    private static void render(Object model) throws Exception {
        put(model, Class.forName("ko"), "m", Float.valueOf(0.0f));
        put(model, Class.forName("ko"), "n", Boolean.FALSE);
        Method render = Class.forName("ko").getMethod("a",
            float.class, float.class, float.class, float.class, float.class, float.class);
        try {
            render.invoke(model, Float.valueOf(POSE[0]), Float.valueOf(POSE[1]), Float.valueOf(POSE[2]),
                Float.valueOf(POSE[3]), Float.valueOf(POSE[4]), Float.valueOf(POSE[5]));
        } catch (InvocationTargetException error) {
            Throwable cause = error.getCause();
            if (cause instanceof Exception) throw (Exception) cause;
            throw error;
        }
    }

    /** All ModelRenderer fields of the concrete model, ordered by declaring_class.field. */
    private static List<Part> parts(Object model) throws Exception {
        List<Part> result = new ArrayList<Part>();
        for (Class<?> type = model.getClass(); type != null && type != Object.class; type = type.getSuperclass()) {
            for (Field field : type.getDeclaredFields()) {
                if (field.getType() == Class.forName("ps")) {
                    field.setAccessible(true);
                    result.add(new Part(field, (ps) field.get(model),
                        type.getSimpleName() + "." + field.getName()));
                }
            }
        }
        Collections.sort(result, new Comparator<Part>() {
            public int compare(Part left, Part right) {
                return left.name.compareTo(right.name);
            }
        });
        return result;
    }

    /** Native rendered mask: hide every ps.i, show exactly one part, count glDrawArrays. */
    private static boolean rendered(Class<?> modelType, int target) throws Exception {
        Object model = newModel(modelType);
        List<Part> parts = parts(model);
        for (Part part : parts) part.mesh.i = true;
        parts.get(target).mesh.i = false;
        GL11.resetCounters();
        render(model);
        return GL11.drawArraysCalls() > 0;
    }

    private static String caseRow(String mob, String modelName, int partCount, int vertexCount) {
        StringBuilder row = new StringBuilder("case\t");
        row.append(mob).append('\t').append(modelName);
        for (float value : POSE) row.append('\t').append(bits(value));
        row.append('\t').append(partCount).append('\t').append(vertexCount).append('\n');
        return row.toString();
    }

    private static String partRow(String mob, String modelName, int index, Part part, boolean rendered) throws Exception {
        ps mesh = part.mesh;
        StringBuilder row = new StringBuilder("part\t");
        row.append(mob).append('\t').append(modelName).append('\t').append(index).append('\t').append(part.name);
        for (String field : new String[]{"a", "b", "c", "d", "e", "f"}) {
            row.append('\t').append(bits(floatField(mesh, Class.forName("ps"), field)));
        }
        row.append('\t').append(mesh.g ? 1 : 0);
        row.append('\t').append(mesh.h ? 1 : 0);
        row.append('\t').append(mesh.i ? 1 : 0);
        row.append('\t').append(rendered ? 1 : 0).append('\n');
        return row.toString();
    }

    private static String vertexRow(String mob, String modelName, int partIndex, int quadIndex, int corner,
                                    double x, double y, double z, float u, float v) throws Exception {
        StringBuilder row = new StringBuilder("vertex\t");
        row.append(mob).append('\t').append(modelName).append('\t').append(partIndex)
           .append('\t').append(quadIndex).append('\t').append(corner);
        for (double value : new double[]{x, y, z}) {
            float narrowed = (float) value;
            if (Double.isNaN(value) || Double.isInfinite(value) || (double) narrowed != value) {
                throw new IllegalStateException("vertex coordinate is not exactly float-representable: " + value);
            }
            row.append('\t').append(bits(narrowed));
        }
        row.append('\t').append(bits(u)).append('\t').append(bits(v)).append('\n');
        return row.toString();
    }

    private static void collectModel(Class<?> modelType, String mob, String modelName, int partBase,
                                     StringBuilder cases, StringBuilder partRows, StringBuilder vertexRows,
                                     List<String> renderedParts) throws Exception {
        Object model = newModel(modelType);
        render(model);
        List<Part> parts = parts(model);
        cases.append(caseRow(mob, modelName, parts.size(), parts.size() * 24));

        Field quadsField = Class.forName("ps").getDeclaredField("k");
        quadsField.setAccessible(true);
        Field flipField = Class.forName("tz").getDeclaredField("c");
        flipField.setAccessible(true);
        Class<?> tz = Class.forName("tz");
        Class<?> ib = Class.forName("ib");
        Class<?> bt = Class.forName("bt");
        Field verticesField = tz.getField("a");
        Field countField = tz.getField("b");
        Field positionField = ib.getField("a");
        Field uField = ib.getField("b");
        Field vField = ib.getField("c");
        Field xField = bt.getField("a");
        Field yField = bt.getField("b");
        Field zField = bt.getField("c");

        for (int index = 0; index < parts.size(); index++) {
            Part part = parts.get(index);
            boolean isRendered = rendered(modelType, index);
            if (isRendered) renderedParts.add(part.name);
            partRows.append(partRow(mob, modelName, partBase + index, part, isRendered));
            Object[] quads = (Object[]) quadsField.get(part.mesh);
            if (quads.length != 6) throw new IllegalStateException(part.name + ": expected 6 quads, got " + quads.length);
            for (int quadIndex = 0; quadIndex < quads.length; quadIndex++) {
                Object quad = quads[quadIndex];
                if (((Integer) countField.get(quad)).intValue() != 4) {
                    throw new IllegalStateException(part.name + " quad " + quadIndex + ": tz.b != 4");
                }
                if (((Boolean) flipField.get(quad)).booleanValue()) {
                    throw new IllegalStateException(part.name + " quad " + quadIndex + ": tz.c != false");
                }
                Object[] corners = (Object[]) verticesField.get(quad);
                if (corners.length != 4) {
                    throw new IllegalStateException(part.name + " quad " + quadIndex + ": expected 4 corners");
                }
                for (int corner = 0; corner < corners.length; corner++) {
                    Object vertex = corners[corner];
                    Object position = positionField.get(vertex);
                    vertexRows.append(vertexRow(mob, modelName, partBase + index, quadIndex, corner,
                        ((Double) xField.get(position)).doubleValue(),
                        ((Double) yField.get(position)).doubleValue(),
                        ((Double) zField.get(position)).doubleValue(),
                        ((Float) uField.get(vertex)).floatValue(),
                        ((Float) vField.get(vertex)).floatValue()));
                }
            }
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2) throw new IllegalArgumentException("usage: EntityRenderOracle <client-jar> <GL11-stub-source>");
        Path jar = Paths.get(args[0]).toRealPath();
        Path stub = Paths.get(args[1]).toRealPath();
        String jarSha = sha256(Files.readAllBytes(jar));
        if (!JAR_SHA.equals(jarSha)) throw new IllegalStateException("wrong pinned client JAR");
        String[] hashes = classHashes(jar);
        String stubSha = sha256(Files.readAllBytes(stub));

        PrintStream realOut = System.out;
        Map<String, Class<?>> classes = new HashMap<String, Class<?>>();
        System.setOut(new PrintStream(new Discard()));
        try {
            Class<?> gl = Class.forName("org.lwjgl.opengl.GL11");
            Path glSource = Paths.get(gl.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
            if (glSource.equals(jar)) throw new IllegalStateException("GL11 stub must not come from the client JAR");
            for (String name : CLASS_NAMES) {
                Class<?> type = Class.forName(name);
                Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
                if (!source.equals(jar)) throw new IllegalStateException("native class not loaded from pinned JAR: " + name);
                classes.put(name, type);
            }
        } finally {
            System.setOut(realOut);
        }

        StringBuilder cases = new StringBuilder();
        StringBuilder partRows = new StringBuilder();
        StringBuilder vertexRows = new StringBuilder();
        List<String> renderedParts = new ArrayList<String>();
        int partBase = 0;
        for (int index = 0; index < MOBS.length; index++) {
            Class<?> modelType = classes.get(MODELS[index]);
            collectModel(modelType, MOBS[index], MODELS[index], partBase, cases, partRows, vertexRows, renderedParts);
            partBase += parts(newModel(modelType)).size();
        }
        String table = cases.toString() + partRows.toString() + vertexRows.toString();
        int partCount = partRows.toString().split("\n", -1).length - 1;
        int vertexCount = vertexRows.toString().split("\n", -1).length - 1;
        int rowCount = table.split("\n", -1).length - 1;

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
        audit.append("AUDIT case_count ").append(MOBS.length).append('\n');
        audit.append("AUDIT part_count ").append(partCount).append('\n');
        audit.append("AUDIT vertex_count ").append(vertexCount).append('\n');
        audit.append("AUDIT row_count ").append(rowCount).append('\n');
        audit.append("AUDIT pose P0;m=").append(bits(0.0f))
            .append(";n=0;args=");
        for (int i = 0; i < POSE.length; i++) {
            if (i > 0) audit.append(',');
            audit.append(bits(POSE[i]));
        }
        audit.append('\n');
        audit.append("AUDIT gl_stub_sha256 ").append(stubSha).append('\n');
        audit.append("AUDIT gl_context false\n");
        audit.append("AUDIT world_instances 0\n");
        audit.append("AUDIT native_calls ").append(NATIVE_CALLS).append('\n');
        System.err.print(audit.toString());

        StringBuilder output = new StringBuilder();
        output.append("#ENTITIES_RENDER_NATIVE ").append(SCHEMA).append(' ').append(jarSha).append('\n');
        for (int i = 0; i < CLASS_NAMES.length; i++) {
            output.append("#class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
        }
        output.append("#row case mob model pose_limb_swing pose_limb_yaw pose_age pose_head_yaw pose_head_pitch pose_scale part_count vertex_count\n");
        output.append("#row part mob model part_index field_name rotation_x rotation_y rotation_z angle_x angle_y angle_z mirror show hidden rendered\n");
        output.append("#row vertex mob model part_index quad_index corner x y z u v\n");
        output.append(table);
        realOut.print(output.toString());
        realOut.flush();
    }
}
