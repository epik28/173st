import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * SAVE-002 native verifier of a written full-world copy (normally Rust output).
 *
 * It reads the copy only through the original fm.c/ld.a/gs.e paths, checks all
 * corpus edits and the player state, then performs a second edit+save+reload
 * through the real quit path to prove the original session can continue.
 * It never touches the user's world.
 */
public final class SaveFullVerify {
  static final String VERIFY_MARKER = "SAVE-002 verify copy\n";

  public static void main(String[] args) throws Exception {
    final PrintStream originalOut = System.out;
    final ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    System.setOut(new PrintStream(bootstrap, true, "UTF-8"));
    try {
      if (args.length != 5) throw new IOException("SaveFullVerify JAR WORLD_DIR CORPUS_FILE CASE_ID AUDIT_JSON");
      Path jar = Paths.get(args[0]).toRealPath();
      Path worldDir = Paths.get(args[1]).toRealPath();
      Path corpus = Paths.get(args[2]).toRealPath();
      String caseId = args[3];
      Path auditPath = Paths.get(args[4]).toAbsolutePath().normalize();
      if (!SaveFullOracle.sha(jar).equals(SaveFullOracle.JAR_SHA)) throw new IOException("wrong original JAR SHA-256");
      if (!worldDir.toString().contains("/artifacts/"))
        throw new IOException("world directory must be a disposable artifacts path");
      if (Files.isSymbolicLink(worldDir.resolve(".save-verify-copy"))
          || !SaveFullOracle.readUtf8(worldDir.resolve(".save-verify-copy")).equals(VERIFY_MARKER))
        throw new IOException("verification copy marker is missing or invalid");
      if (auditPath.startsWith(worldDir)) throw new IOException("audit path overlaps the verified copy");

      Map<String, String> codeSources = new TreeMap<>();
      Map<String, String> classHashes = new TreeMap<>();
      for (String name : SaveFullOracle.CLASS_NAMES) {
        Class<?> type = Class.forName(name);
        Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
        if (!source.equals(jar)) throw new IOException("native class not loaded from supplied JAR: " + name);
        codeSources.put(name, source.toString());
        try (InputStream bytes = type.getResourceAsStream("/" + name + ".class")) {
          if (bytes == null) throw new IOException("missing class bytes: " + name);
          classHashes.put(name, SaveFullOracle.sha(SaveFullOracle.readAll(bytes)));
        }
      }

      SaveFullOracle.Case[] cases = SaveFullOracle.parseCorpus(Files.readAllBytes(corpus));
      SaveFullOracle.Case item = null;
      for (SaveFullOracle.Case candidate : cases) if (candidate.id.equals(caseId)) item = candidate;
      if (item == null) throw new IOException("case not present in corpus: " + caseId);

      Map<String, String> inputBefore = new TreeMap<>();
      for (String name : SaveFullOracle.INPUT_FILES) inputBefore.put(name, SaveFullOracle.sha(worldDir.resolve(name)));
      Map<String, Object> audit = new LinkedHashMap<>();
      audit.put("case_id", caseId);
      audit.put("jar_sha256", SaveFullOracle.JAR_SHA);
      audit.put("class_sha256", classHashes);
      audit.put("code_sources", codeSources);
      audit.put("input_hashes_before", inputBefore);
      long started = System.currentTimeMillis();

      SaveFullOracle.W world = (SaveFullOracle.W) SaveFullOracle.allocate(SaveFullOracle.W.class);
      mx handler = new mx(worldDir.toFile(), "", false);
      ei meta = handler.c();
      if (meta == null) throw new IOException("native level.dat read returned null");
      kx provider = (kx) SaveFullOracle.allocate(kx.class);
      ld loader = new ld(worldDir.toFile());
      hc mapStorage = new hc(handler);
      xa dimension = xa.a(0);
      dimension.e();
      SaveFullOracle.put(world, fd.class, "w", handler);
      SaveFullOracle.put(world, fd.class, "t", dimension);
      world.x = meta;
      world.v = provider;
      world.z = mapStorage;
      world.d = new ArrayList();
      SaveFullOracle.put(world, fd.class, "C", new ArrayList());
      SaveFullOracle.setField(provider, kx.class, "d", new SaveFullOracle.StubCL());
      SaveFullOracle.setField(provider, kx.class, "e", loader);
      SaveFullOracle.setField(provider, kx.class, "g", world);
      lm[] chunks = new lm[1024];
      SaveFullOracle.setField(provider, kx.class, "f", chunks);

      Set<String> affected = new LinkedHashSet<>();
      for (SaveFullOracle.Edit edit : item.edits) affected.add(edit.cx + "," + edit.cz);
      int missing = 0;
      for (int cz = SaveFullOracle.SCENE_MIN; cz <= SaveFullOracle.SCENE_MAX; cz++) {
        for (int cx = SaveFullOracle.SCENE_MIN; cx <= SaveFullOracle.SCENE_MAX; cx++) {
          lm chunk = loader.a(world, cx, cz);
          if (chunk == null) {
            if (item.dropRegion == null || affected.contains(cx + "," + cz))
              throw new IOException("cross-load chunk absent: " + cx + "," + cz);
            missing++; // documented loss of the recreated region
            continue;
          }
          chunks[SaveFullOracle.slot(cx, cz)] = chunk;
        }
      }
      audit.put("missing_chunks", missing);

      for (SaveFullOracle.Edit edit : item.edits) {
        lm chunk = chunks[SaveFullOracle.slot(edit.cx, edit.cz)];
        if (chunk == null) throw new IOException("cross-load edited chunk absent");
        if (chunk.a(edit.x, edit.y, edit.z) != edit.newId || chunk.b(edit.x, edit.y, edit.z) != edit.newMeta)
          throw new IOException("cross-load edited block differs at " + edit.cx + "," + edit.cz + " "
              + edit.x + "," + edit.y + "," + edit.z);
      }
      audit.put("cross_load_chunks", "ok");

      SaveFullOracle.P player = null;
      if (item.player != null) {
        nu written = meta.h();
        if (written == null) throw new IOException("cross-load Player is absent");
        player = new SaveFullOracle.P(world);
        player.e(written);
        SaveFullOracle.checkPlayer(player, item.player, caseId + " cross-load player");
        player.bo = 0.0f;
        world.d.add(player);
        audit.put("cross_load_player", "ok");
      }

      // Continue the session: one more edit, save through the real quit path, reload.
      lm continuation = loader.a(world, 0, 0);
      if (continuation == null) throw new IOException("continuation chunk absent");
      chunks[SaveFullOracle.slot(0, 0)] = continuation;
      int[] target = SaveFullOracle.findStone(continuation, item);
      if (target == null) throw new IOException("no continuation stone");
      if (!continuation.a(target[0], target[1], target[2], 3, 0))
        throw new IOException("continuation block edit failed");
      if (player != null) player.Y -= 1;
      int index = 0;
      while (!world.a(index++)) { }
      ei meta2 = handler.c();
      if (meta2 == null) throw new IOException("continuation level.dat read returned null");
      world.x = meta2;
      if (player != null) {
        SaveFullOracle.P reloaded = new SaveFullOracle.P(world);
        nu written = meta2.h();
        if (written == null) throw new IOException("continuation Player is absent");
        reloaded.e(written);
        if (reloaded.Y != player.Y) throw new IOException("continuation player edit missing");
      }
      lm chunk2 = loader.a(world, 0, 0);
      if (chunk2 == null || chunk2.a(target[0], target[1], target[2]) != 3)
        throw new IOException("continuation edit missing after reload");
      audit.put("second_edit", target[0] + "," + target[1] + "," + target[2]);
      audit.put("reload_native_cross", "ok");
      audit.put("finished_ms", System.currentTimeMillis());
      audit.put("elapsed_ms", System.currentTimeMillis() - started);
      Map<String, String> inputAfter = new TreeMap<>();
      for (String name : inputBefore.keySet()) inputAfter.put(name, SaveFullOracle.sha(worldDir.resolve(name)));
      audit.put("input_hashes_after", inputAfter);
      audit.put("working_copy_mutated", !inputAfter.equals(inputBefore));
      Files.write(auditPath, (SaveFullOracle.json(audit) + "\n").getBytes(StandardCharsets.UTF_8),
                  StandardOpenOption.CREATE_NEW);
      System.setOut(originalOut);
      originalOut.print(caseId + "\tok\n");
      rj.a();
    } catch (Throwable error) {
      System.setOut(originalOut);
      error.printStackTrace();
      System.exit(1);
    }
  }
}
