import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * SAVE-001 native verifier of a written world copy (normally Rust output).
 *
 * It reads the copy only through the original fm.c/ld.a/gs.e paths, checks the
 * bounded case state, then performs a second bounded edit+save+reload to prove
 * the original session can continue. It never touches the user's world.
 */
public final class SaveVerify {
  static final String VERIFY_MARKER = "SAVE-001 verify copy\n";

  public static void main(String[] args) throws Exception {
    final PrintStream originalOut = System.out;
    final ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    System.setOut(new PrintStream(bootstrap, true, "UTF-8"));
    try {
      if (args.length != 5) throw new IOException("SaveVerify JAR WORLD_DIR CORPUS_FILE CASE_ID AUDIT_JSON");
      Path jar = Paths.get(args[0]).toRealPath();
      Path worldDir = Paths.get(args[1]).toRealPath();
      Path corpus = Paths.get(args[2]).toRealPath();
      String caseId = args[3];
      Path auditPath = Paths.get(args[4]).toAbsolutePath().normalize();
      if (!SaveOracle.sha(jar).equals(SaveOracle.JAR_SHA)) throw new IOException("wrong original JAR SHA-256");
      if (!worldDir.toString().contains("/artifacts/"))
        throw new IOException("world directory must be a disposable artifacts path");
      if (Files.isSymbolicLink(worldDir.resolve(".save-verify-copy"))
          || !SaveOracle.readUtf8(worldDir.resolve(".save-verify-copy")).equals(VERIFY_MARKER))
        throw new IOException("verification copy marker is missing or invalid");
      if (auditPath.startsWith(worldDir)) throw new IOException("audit path overlaps the verified copy");

      Map<String, String> codeSources = new TreeMap<>();
      Map<String, String> classHashes = new TreeMap<>();
      for (String name : SaveOracle.CLASS_NAMES) {
        Class<?> type = Class.forName(name);
        Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
        if (!source.equals(jar)) throw new IOException("native class not loaded from supplied JAR: " + name);
        codeSources.put(name, source.toString());
        try (InputStream bytes = type.getResourceAsStream("/" + name + ".class")) {
          if (bytes == null) throw new IOException("missing class bytes: " + name);
          classHashes.put(name, SaveOracle.sha(SaveOracle.readAll(bytes)));
        }
      }

      SaveOracle.Case[] cases = SaveOracle.parseCorpus(Files.readAllBytes(corpus));
      SaveOracle.Case item = null;
      for (SaveOracle.Case candidate : cases) if (candidate.id.equals(caseId)) item = candidate;
      if (item == null) throw new IOException("case not present in corpus: " + caseId);

      Map<String, String> inputBefore = new TreeMap<>();
      for (String name : SaveOracle.INPUT_FILES) inputBefore.put(name, SaveOracle.sha(worldDir.resolve(name)));
      Map<String, Object> audit = new LinkedHashMap<>();
      audit.put("case_id", caseId);
      audit.put("jar_sha256", SaveOracle.JAR_SHA);
      audit.put("class_sha256", classHashes);
      audit.put("code_sources", codeSources);
      audit.put("input_hashes_before", inputBefore);
      long started = System.currentTimeMillis();

      SaveOracle.W world = (SaveOracle.W) SaveOracle.allocate(SaveOracle.W.class);
      mx handler = new mx(worldDir.toFile(), "", false);
      ei meta = handler.c();
      if (meta == null) throw new IOException("native level.dat read returned null");
      SaveOracle.FakeCL manager = new SaveOracle.FakeCL();
      xa provider = xa.a(0);
      provider.e();
      SaveOracle.put(world, fd.class, "w", handler);
      SaveOracle.put(world, fd.class, "x", meta);
      SaveOracle.put(world, fd.class, "v", manager);
      SaveOracle.put(world, fd.class, "t", provider);
      SaveOracle.put(world, fd.class, "C", new ArrayList());
      SaveOracle.put(world, fd.class, "d", new ArrayList());
      ld loader = new ld(worldDir.toFile());

      SaveOracle.P player = null;
      if (item.player != null) {
        player = SaveOracle.loadPlayer(world, meta);
        SaveOracle.checkPlayer(player, item, caseId + " cross-load player");
        audit.put("cross_load_player", "ok");
      }
      lm chunk = loader.a(world, SaveOracle.CHUNK_X, SaveOracle.CHUNK_Z);
      if (chunk == null) throw new IOException("cross-load target chunk absent");
      manager.chunk = chunk;
      if (item.edit != null) {
        if (chunk.a(SaveOracle.EDIT_X, SaveOracle.EDIT_Y, SaveOracle.EDIT_Z) != item.edit[6]
            || chunk.b(SaveOracle.EDIT_X, SaveOracle.EDIT_Y, SaveOracle.EDIT_Z) != 0)
          throw new IOException("cross-load edited block differs");
        audit.put("cross_load_chunk", "ok");
      }

      // Continue the session: second bounded edit, save, reload through native paths.
      if (chunk.a(SaveOracle.SECOND_X, SaveOracle.SECOND_Y, SaveOracle.SECOND_Z) == 1) {
        if (!chunk.a(SaveOracle.SECOND_X, SaveOracle.SECOND_Y, SaveOracle.SECOND_Z, 3, 0))
          throw new IOException("second native block edit failed");
        loader.a(world, chunk);
        audit.put("second_edit", "applied");
      } else {
        audit.put("second_edit", "skipped_source_not_stone");
      }
      if (player != null) {
        player.Y = 18;
        handler.a(meta, Collections.singletonList(player));
      }
      ei meta2 = handler.c();
      if (meta2 == null) throw new IOException("continuation level.dat read returned null");
      SaveOracle.put(world, fd.class, "x", meta2);
      if (player != null) {
        SaveOracle.P reloaded = new SaveOracle.P(world);
        nu written = meta2.h();
        if (written == null) throw new IOException("continuation Player is absent");
        reloaded.e(written);
        if (reloaded.Y != 18) throw new IOException("continuation player edit missing");
      }
      lm chunk2 = loader.a(world, SaveOracle.CHUNK_X, SaveOracle.CHUNK_Z);
      manager.chunk = chunk2;
      if (chunk2 == null) throw new IOException("continuation target chunk absent");
      if (item.edit != null && chunk2.a(SaveOracle.EDIT_X, SaveOracle.EDIT_Y, SaveOracle.EDIT_Z) != item.edit[6])
        throw new IOException("first edit lost in continuation");
      if ("applied".equals(audit.get("second_edit"))
          && chunk2.a(SaveOracle.SECOND_X, SaveOracle.SECOND_Y, SaveOracle.SECOND_Z) != 3)
        throw new IOException("second edit missing in continuation");
      audit.put("reload_native_cross", "ok");
      audit.put("finished_at", System.currentTimeMillis());
      audit.put("elapsed_ms", System.currentTimeMillis() - started);
      Map<String, String> inputAfter = new TreeMap<>();
      for (String name : inputBefore.keySet()) inputAfter.put(name, SaveOracle.sha(worldDir.resolve(name)));
      audit.put("input_hashes_after", inputAfter);
      audit.put("working_copy_mutated", !inputAfter.equals(inputBefore));
      Files.write(auditPath, (SaveOracle.json(audit) + "\n").getBytes(StandardCharsets.UTF_8),
                  StandardOpenOption.CREATE_NEW);
      System.setOut(originalOut);
      originalOut.print(caseId + "\tok\n");
    } catch (Throwable error) {
      System.setOut(originalOut);
      error.printStackTrace();
      System.exit(1);
    }
  }
}
