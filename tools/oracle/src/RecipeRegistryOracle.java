import java.io.IOException;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;
import java.util.zip.ZipFile;

/** Native reflective recipe registry oracle for the pinned Beta 1.7.3 client.
 *
 * Java 8 compatible source. Every recipe is read from the original obfuscated
 * classes through reflection; no recipe formula is reimplemented here. */
public final class RecipeRegistryOracle {
    private static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
    private static final String SCHEMA = "1";
    private static final String[] CLASS_NAMES = {"hk", "is", "tt", "dt", "ky", "mq", "iz", "aa", "wl", "uu"};

    private static final class Discard extends OutputStream {
        public void write(int value) { /* suppress bootstrap / hk.<clinit> stdout */ }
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

    private static byte[] readEntry(ZipFile archive, String name) throws Exception {
        java.util.zip.ZipEntry entry = archive.getEntry(name);
        if (entry == null) throw new IOException("missing pinned class entry: " + name);
        java.io.InputStream stream = archive.getInputStream(entry);
        try {
            java.io.ByteArrayOutputStream buffer = new java.io.ByteArrayOutputStream();
            byte[] chunk = new byte[8192];
            int read;
            while ((read = stream.read(chunk)) != -1) buffer.write(chunk, 0, read);
            return buffer.toByteArray();
        } finally {
            stream.close();
        }
    }

    private static int fieldInt(Field field, Object owner) throws Exception {
        Object value = field.get(owner);
        if (!(value instanceof Integer)) throw new IllegalStateException("native int field is not an int: " + field.getName());
        return ((Integer) value).intValue();
    }

    private static String stack(Object value, Field idField, Field countField, Method damageMethod) throws Exception {
        if (value == null) return "-";
        return fieldInt(idField, value) + ":" + fieldInt(countField, value) + ":"
                + ((Integer) damageMethod.invoke(value)).intValue();
    }

    private static String[] splitStack(String encoded, String context) {
        String[] parts = encoded.split(":", -1);
        if (parts.length != 3) throw new IllegalStateException("malformed native stack at " + context);
        return parts;
    }

    public static void main(String[] args) throws Exception {
        boolean limits = false;
        Path jar;
        if (args.length == 1) {
            jar = Paths.get(args[0]).toRealPath();
        } else if (args.length == 2 && "--limits".equals(args[1])) {
            jar = Paths.get(args[0]).toRealPath();
            limits = true;
        } else {
            throw new IllegalArgumentException("expected <client-jar> [--limits]");
        }
        byte[] jarBytes = Files.readAllBytes(jar);
        String jarSha = sha256(jarBytes);
        if (!JAR_SHA.equals(jarSha)) throw new IllegalStateException("wrong pinned client JAR");
        String[] hashes = classHashes(jar);

        PrintStream realOut = System.out;
        Class<?>[] classes = new Class<?>[CLASS_NAMES.length];
        Object registry;
        List<?> recipes;
        System.setOut(new PrintStream(new Discard()));
        try {
            // Bootstrap the original item/block registry before touching recipes.
            Class.forName("uu");
            for (int i = 0; i < CLASS_NAMES.length; i++) {
                classes[i] = Class.forName(CLASS_NAMES[i]);
                Path source = Paths.get(classes[i].getProtectionDomain().getCodeSource()
                        .getLocation().toURI()).toRealPath();
                if (!source.equals(jar)) {
                    throw new IllegalStateException("native class not loaded from pinned JAR: " + CLASS_NAMES[i]);
                }
            }
            Class<?> hk = classes[0];
            registry = hk.getMethod("a").invoke(null);
            recipes = (List<?>) hk.getMethod("b").invoke(registry);
            Field registryField = hk.getDeclaredField("b");
            registryField.setAccessible(true);
            if (registryField.get(registry) != recipes) {
                throw new IllegalStateException("hk.b field does not match hk.b() list");
            }
        } finally {
            System.setOut(realOut);
        }

        Class<?> shaped = classes[1];    // is
        Class<?> shapeless = classes[2]; // tt
        Class<?> recipeInterface = classes[3]; // dt
        Class<?> sorter = classes[4];    // ky
        Class<?> stackClass = classes[6]; // iz

        Field widthField = shaped.getDeclaredField("b");
        Field heightField = shaped.getDeclaredField("c");
        Field ingredientsField = shaped.getDeclaredField("d");
        Field shapedResult = shaped.getDeclaredField("e");
        Field shapelessResult = shapeless.getDeclaredField("a");
        Field shapelessIngredients = shapeless.getDeclaredField("b");
        Field[] fields = {widthField, heightField, ingredientsField, shapedResult,
                shapelessResult, shapelessIngredients};
        for (Field field : fields) field.setAccessible(true);

        Field idField = stackClass.getDeclaredField("c");
        Field countField = stackClass.getDeclaredField("a");
        idField.setAccessible(true);
        countField.setAccessible(true);
        Method damageMethod = stackClass.getMethod("i");
        Method limitCountMethod = stackClass.getMethod("c");
        Method limitDamageMethod = stackClass.getMethod("j");

        // Verify the native registry is in ky order using the native comparator.
        Constructor<?> sorterCtor = sorter.getDeclaredConstructor(classes[0]);
        sorterCtor.setAccessible(true);
        Object comparator = sorterCtor.newInstance(registry);
        Method compare = sorter.getDeclaredMethod("a", recipeInterface, recipeInterface);
        compare.setAccessible(true);
        for (int i = 1; i < recipes.size(); i++) {
            int order = ((Integer) compare.invoke(comparator, recipes.get(i - 1), recipes.get(i))).intValue();
            if (order > 0) throw new IllegalStateException("native recipe list is not in ky order at index " + i);
        }

        int shapedCount = 0;
        int shapelessCount = 0;
        int ingredientCount = 0;
        int wildcardCount = 0;
        Set<Integer> itemIds = new TreeSet<Integer>();
        StringBuilder table = new StringBuilder();
        for (int index = 0; index < recipes.size(); index++) {
            Object recipe = recipes.get(index);
            String kind;
            int width;
            int height;
            StringBuilder ingredients = new StringBuilder();
            Object result;
            if (widthField.getDeclaringClass().isInstance(recipe)) {
                kind = "is";
                width = fieldInt(widthField, recipe);
                height = fieldInt(heightField, recipe);
                Object[] cells = (Object[]) ingredientsField.get(recipe);
                if (cells == null || cells.length != width * height) {
                    throw new IllegalStateException("shaped ingredient array does not match width*height at index " + index);
                }
                for (int cell = 0; cell < cells.length; cell++) {
                    if (cell != 0) ingredients.append(',');
                    String encoded = stack(cells[cell], idField, countField, damageMethod);
                    ingredients.append(encoded);
                    if (cells[cell] != null) {
                        ingredientCount++;
                        String[] parts = splitStack(encoded, "index " + index + " cell " + cell);
                        itemIds.add(Integer.valueOf(parts[0]));
                        if ("-1".equals(parts[2])) wildcardCount++;
                    }
                }
                result = shapedResult.get(recipe);
                shapedCount++;
            } else if (shapeless.isInstance(recipe)) {
                kind = "tt";
                width = 0;
                height = 0;
                List<?> entries = (List<?>) shapelessIngredients.get(recipe);
                if (entries == null) throw new IllegalStateException("null shapeless ingredient list at index " + index);
                for (int entry = 0; entry < entries.size(); entry++) {
                    if (entry != 0) ingredients.append(',');
                    Object element = entries.get(entry);
                    String encoded = stack(element, idField, countField, damageMethod);
                    ingredients.append(encoded);
                    if (element != null) {
                        ingredientCount++;
                        String[] parts = splitStack(encoded, "index " + index + " entry " + entry);
                        itemIds.add(Integer.valueOf(parts[0]));
                        if ("-1".equals(parts[2])) wildcardCount++;
                    }
                }
                result = shapelessResult.get(recipe);
                shapelessCount++;
            } else {
                throw new IllegalStateException("unknown native recipe class at index " + index + ": " + recipe.getClass().getName());
            }
            String encodedResult = stack(result, idField, countField, damageMethod);
            if ("-".equals(encodedResult)) throw new IllegalStateException("null recipe result at index " + index);
            String[] parts = splitStack(encodedResult, "index " + index + " result");
            itemIds.add(Integer.valueOf(parts[0]));
            table.append(index).append('\t').append(kind).append('\t').append(width).append('\t')
                    .append(height).append('\t').append(ingredients).append('\t')
                    .append(parts[0]).append('\t').append(parts[1]).append('\t').append(parts[2]).append('\n');
        }

        StringBuilder audit = new StringBuilder();
        audit.append("AUDIT schema ").append(SCHEMA).append('\n');
        audit.append("AUDIT jar_sha256 ").append(jarSha).append('\n');
        for (int i = 0; i < CLASS_NAMES.length; i++) {
            audit.append("AUDIT class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
            audit.append("AUDIT class_source ").append(CLASS_NAMES[i]).append(' ')
                    .append(Paths.get(classes[i].getProtectionDomain().getCodeSource().getLocation().toURI())
                            .toRealPath().toString()).append('\n');
        }
        audit.append("AUDIT recipe_count ").append(recipes.size()).append('\n');
        audit.append("AUDIT class_count is ").append(shapedCount).append('\n');
        audit.append("AUDIT class_count tt ").append(shapelessCount).append('\n');
        audit.append("AUDIT ingredient_count ").append(ingredientCount).append('\n');
        audit.append("AUDIT wildcard_count ").append(wildcardCount).append('\n');
        audit.append("AUDIT distinct_item_ids ").append(itemIds.size()).append('\n');
        audit.append("AUDIT ky_order_ok 1\n");
        System.err.print(audit.toString());

        StringBuilder output = new StringBuilder();
        if (limits) {
            output.append("#CRAFTING_REGISTRY_LIMITS ").append(SCHEMA).append(' ').append(jarSha).append('\n');
            for (int i = 0; i < CLASS_NAMES.length; i++) {
                output.append("#class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
            }
            output.append("item_id\tcount_limit\tdamage_limit\n");
            for (Integer id : itemIds) {
                Object stack = stackClass.getConstructor(int.class, int.class, int.class).newInstance(id, 1, 0);
                output.append(id).append('\t')
                        .append(((Integer) limitCountMethod.invoke(stack)).intValue()).append('\t')
                        .append(((Integer) limitDamageMethod.invoke(stack)).intValue()).append('\n');
            }
        } else {
            output.append("#CRAFTING_REGISTRY_NATIVE ").append(SCHEMA).append(' ').append(jarSha).append('\n');
            for (int i = 0; i < CLASS_NAMES.length; i++) {
                output.append("#class_sha256 ").append(CLASS_NAMES[i]).append(' ').append(hashes[i]).append('\n');
            }
            output.append("#case index kind width height ingredients result_id result_count result_damage\n");
            output.append(table);
        }
        realOut.print(output.toString());
        realOut.flush();
    }
}
