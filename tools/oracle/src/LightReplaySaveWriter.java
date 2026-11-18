import java.io.*;
import java.nio.file.*;
import java.util.*;

/** Apply the pinned 2026-11-11 edit list to disposable region copies and write
 *  the native post-edit chunks back with the original qj/NBT serializers.
 *
 *  The input directory must be a disposable copy under artifacts; the user's
 *  Prism save is never opened. Written regions stay under artifacts. */
public final class LightReplaySaveWriter {
  static final class Expected {
    final byte[] blocks, data, sky, block, height;
    Expected(lm c) {
      blocks = c.b.clone(); data = c.e.a.clone(); sky = c.f.a.clone();
      block = c.g.a.clone(); height = c.h.clone();
    }
  }

  static void check(byte[] actual, byte[] expected, String what, String where) throws IOException {
    if (!Arrays.equals(actual, expected)) throw new IOException(where + ": " + what + " changed after write");
  }

  public static void main(String[] args) throws Exception {
    if (args.length != 3) throw new IOException("usage: CLIENT_JAR REGION_DIR EDITS_TSV");
    Path jar = Path.of(args[0]).toRealPath(), dir = Path.of(args[1]).toRealPath(), edits = Path.of(args[2]).toRealPath();
    if (!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IOException("wrong client JAR");
    if (!dir.toString().contains("/artifacts/") || !edits.toString().contains("/artifacts/"))
      throw new IOException("region dir and edits must be disposable artifacts paths");
    for (Class<?> c : List.of(fd.class, lm.class, wi.class, uu.class, eb.class, st.class, ij.class, nu.class, qj.class))
      if (!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
        throw new IOException("native class outside pinned JAR: " + c);
    List<LightSavedWorldReplayOracle.Step> steps = LightSavedWorldReplayOracle.readSteps(edits);

    LightUpdateOracle.W world = LightUpdateOracle.world();
    Map<String, ij> roots = new LinkedHashMap<>();
    Map<String, nu> levels = new LinkedHashMap<>();
    Map<String, int[]> coords = new LinkedHashMap<>();
    Map<String, lm> chunks = new LinkedHashMap<>();
    Map<String, Expected> expected = new LinkedHashMap<>();
    Map<String, qj> readers = new LinkedHashMap<>();
    try {
      for (int cx = -1; cx <= 1; cx++) for (int cz = -1; cz <= 1; cz++) {
        String name = "r." + Math.floorDiv(cx, 32) + "." + Math.floorDiv(cz, 32) + ".mcr";
        Path path = dir.resolve(name);
        if (Files.isSymbolicLink(path) || !Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS)
            || !path.toRealPath().getParent().equals(dir)) throw new IOException("unsafe region: " + name);
        qj region = readers.get(name);
        if (region == null) { region = new qj(path.toFile()); readers.put(name, region); }
        String key = name + "@" + cx + "," + cz;
        try (DataInputStream in = region.a(Math.floorMod(cx, 32), Math.floorMod(cz, 32))) {
          if (in == null) throw new IOException("missing chunk " + cx + "," + cz);
          ij raw = ij.b(in);
          if (!(raw instanceof nu)) throw new IOException("invalid root for " + key);
          nu level = ((nu) raw).k("Level");
          if (level.e("xPos") != cx || level.e("zPos") != cz) throw new IOException("wrong chunk coordinate " + key);
          byte[] blocks = level.j("Blocks"), meta = level.j("Data"), sky = level.j("SkyLight"),
              light = level.j("BlockLight"), height = level.j("HeightMap");
          if (blocks.length != 32768 || meta.length != 16384 || sky.length != 16384
              || light.length != 16384 || height.length != 256) throw new IOException("bad array length " + key);
          lm c = world.c(cx, cz);
          c.b = blocks; c.e = new wi(meta); c.f = new wi(sky); c.g = new wi(light); c.h = height;
          roots.put(key, raw); levels.put(key, level); coords.put(key, new int[]{cx, cz}); chunks.put(key, c);
        }
      }
      for (LightSavedWorldReplayOracle.Step s : steps) {
        if (world.a(s.x, s.y, s.z) != s.beforeId)
          throw new IOException("precondition mismatch at " + s.x + "," + s.y + "," + s.z);
        LightMaterialEditV2Oracle.put(world,
            new LightMaterialEditV2Oracle.Cell(s.x, s.y, s.z, s.afterId, s.afterMeta));
      }
      for (Map.Entry<String, lm> entry : chunks.entrySet())
        expected.put(entry.getKey(), new Expected(entry.getValue()));
    } finally {
      for (qj r : readers.values()) r.b();
    }

    Map<String, qj> writers = new LinkedHashMap<>();
    try {
      for (Map.Entry<String, ij> entry : roots.entrySet()) {
        String key = entry.getKey(), name = key.substring(0, key.indexOf('@'));
        int[] c = coords.get(key);
        qj region = writers.get(name);
        if (region == null) { region = new qj(dir.resolve(name).toFile()); writers.put(name, region); }
        nu level = levels.get(key); lm chunk = chunks.get(key);
        level.a("Blocks", chunk.b); level.a("Data", chunk.e.a); level.a("SkyLight", chunk.f.a);
        level.a("BlockLight", chunk.g.a); level.a("HeightMap", chunk.h);
        try (DataOutputStream out = region.b(Math.floorMod(c[0], 32), Math.floorMod(c[1], 32))) {
          ij.a(entry.getValue(), out);
        }
      }
    } finally {
      for (qj r : writers.values()) r.b();
    }

    Map<String, qj> verify = new LinkedHashMap<>();
    try {
      for (Map.Entry<String, Expected> entry : expected.entrySet()) {
        String key = entry.getKey(), name = key.substring(0, key.indexOf('@'));
        int[] c = coords.get(key);
        qj region = verify.get(name);
        if (region == null) { region = new qj(dir.resolve(name).toFile()); verify.put(name, region); }
        try (DataInputStream in = region.a(Math.floorMod(c[0], 32), Math.floorMod(c[1], 32))) {
          if (in == null) throw new IOException("written chunk missing " + key);
          ij raw = ij.b(in);
          if (!(raw instanceof nu)) throw new IOException("invalid written root " + key);
          nu level = ((nu) raw).k("Level");
          Expected e = entry.getValue();
          check(level.j("Blocks"), e.blocks, "Blocks", key);
          check(level.j("Data"), e.data, "Data", key);
          check(level.j("SkyLight"), e.sky, "SkyLight", key);
          check(level.j("BlockLight"), e.block, "BlockLight", key);
          check(level.j("HeightMap"), e.height, "HeightMap", key);
        }
      }
    } finally {
      for (qj r : verify.values()) r.b();
    }
    System.out.println("PASS: wrote " + steps.size() + " native edits into " + expected.size()
        + " chunks and verified every block/light/height array after reload");
  }
}
