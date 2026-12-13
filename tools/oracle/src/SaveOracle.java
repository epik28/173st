import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * SAVE-001 native write+reload oracle.
 *
 * The user's world is never opened: the caller passes a pristine input copy and
 * the oracle works only on marked per-case copies below an artifacts work root.
 * Native Beta 1.7.3 classes perform the actual save (mx/fm for level.dat,
 * ld/to/qj for the target chunk, gs for the player) and the actual reload.
 * This class only supplies the synthetic world object, the TSV protocol and
 * independent hashes/audit.
 */
public final class SaveOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String INPUT_MARKER = "SAVE-001 copied inputs\n";
  static final String CASE_MARKER = "SAVE-001 case copy\n";
  static final String[] CLASS_NAMES = {"mx","fm","ld","to","qj","hz","rj","as","ij","nu","ei","sn","ls","gs","lm","fd","xa","uu"};
  static final String[] INPUT_FILES = {"level.dat","region/r.-1.-1.mcr","region/r.-1.0.mcr","region/r.0.-1.mcr","region/r.0.0.mcr"};
  static final int CHUNK_X = 0, CHUNK_Z = 0;
  static final int EDIT_X = 3, EDIT_Y = 10, EDIT_Z = 4;
  static final int SECOND_X = 4, SECOND_Y = 10, SECOND_Z = 4;

  static String hex(byte[] bytes) {
    StringBuilder out = new StringBuilder(bytes.length * 2);
    for (byte value : bytes) out.append(String.format(Locale.ROOT, "%02x", value & 255));
    return out.toString();
  }
  static String sha(byte[] bytes) throws Exception {
    return hex(MessageDigest.getInstance("SHA-256").digest(bytes));
  }
  static String sha(Path path) throws Exception { return sha(Files.readAllBytes(path)); }
  static String readUtf8(Path path) throws IOException {
    return new String(Files.readAllBytes(path), StandardCharsets.UTF_8);
  }
  static String json(Object value) {
    if (value == null) return "null";
    if (value instanceof Number || value instanceof Boolean) return value.toString();
    if (value instanceof Map<?, ?>) {
      StringJoiner out = new StringJoiner(",", "{", "}");
      for (Map.Entry<?, ?> entry : ((Map<?, ?>) value).entrySet())
        out.add(json(entry.getKey().toString()) + ":" + json(entry.getValue()));
      return out.toString();
    }
    if (value instanceof Collection<?>) {
      StringJoiner out = new StringJoiner(",", "[", "]");
      for (Object item : (Collection<?>) value) out.add(json(item));
      return out.toString();
    }
    String text = value.toString();
    StringBuilder out = new StringBuilder("\"");
    for (char c : text.toCharArray()) {
      switch (c) {
        case '"': out.append("\\\""); break;
        case '\\': out.append("\\\\"); break;
        case '\n': out.append("\\n"); break;
        case '\r': out.append("\\r"); break;
        case '\t': out.append("\\t"); break;
        default:
          if (c < 32) out.append(String.format(Locale.ROOT, "\\u%04x", (int) c));
          else out.append(c);
      }
    }
    return out.append('"').toString();
  }

  /** Unsafe is reached reflectively so the source still compiles with --release 8. */
  static final Object UNSAFE;
  static final Method ALLOCATE_INSTANCE, OBJECT_FIELD_OFFSET, PUT_OBJECT;
  static {
    try {
      Class<?> type = Class.forName("sun.misc.Unsafe");
      Field field = type.getDeclaredField("theUnsafe");
      field.setAccessible(true);
      UNSAFE = field.get(null);
      ALLOCATE_INSTANCE = type.getMethod("allocateInstance", Class.class);
      OBJECT_FIELD_OFFSET = type.getMethod("objectFieldOffset", Field.class);
      PUT_OBJECT = type.getMethod("putObject", Object.class, long.class, Object.class);
    } catch (Exception error) {
      throw new ExceptionInInitializerError(error);
    }
  }
  static Object allocate(Class<?> type) throws Exception { return ALLOCATE_INSTANCE.invoke(UNSAFE, type); }
  static void put(Object target, Class<?> owner, String name, Object value) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    PUT_OBJECT.invoke(UNSAFE, target, (Long) OBJECT_FIELD_OFFSET.invoke(UNSAFE, field), value);
  }
  static Object get(Object target, Class<?> owner, String name) throws Exception {
    Field field = owner.getDeclaredField(name);
    field.setAccessible(true);
    return field.get(target);
  }

  /** fd subclass instantiated without its constructor; only the fields the native paths need are set. */
  static final class W extends fd {
    W() { super(null, null, null, 0L); }
  }
  /** gs is abstract; v() is the only abstract method and is irrelevant to NBT read/write. */
  static final class P extends gs {
    P(fd world) { super(world); }
    public void v() { }
  }
  static final class FakeCL implements cl {
    lm chunk;
    public boolean a(int x, int z) { return true; }
    public lm b(int x, int z) { return chunk; }
    public lm c(int x, int z) { return chunk; }
    public void a(cl other, int x, int z) { throw new UnsupportedOperationException("cl.a"); }
    public boolean a(boolean save, yb progress) { throw new UnsupportedOperationException("cl.a(boolean)"); }
    public boolean a() { return true; }
    public boolean b() { return true; }
    public String c() { return "SAVE-001 synthetic"; }
  }

  static final class Case {
    final String id;
    int[] edit;       // chunk_x chunk_z x y z old_id new_id
    Object[] player;  // pos_x pos_y pos_z health air fire inventory string
    Case(String id) { this.id = id; }
  }

  static Case[] parseCorpus(byte[] data) throws IOException {
    LinkedHashMap<String, Case> cases = new LinkedHashMap<>();
    Set<String> closed = new HashSet<>();
    String current = null;
    String[] lines = new String(data, StandardCharsets.UTF_8).split("\n", -1);
    for (int number = 1; number <= lines.length; number++) {
      String line = lines[number - 1];
      if (line.isEmpty() || line.startsWith("#")) continue;
      String[] f = line.split("\t", -1);
      if (f.length < 2 || !f[0].matches("[A-Za-z0-9_-]+"))
        throw new IOException("corpus line " + number + ": invalid case id");
      String id = f[0];
      if (!id.equals(current)) {
        if (current != null) closed.add(current);
        if (closed.contains(id)) throw new IOException("corpus line " + number + ": case rows are not contiguous");
        current = id;
      }
      Case item = cases.get(id);
      if (item == null) { item = new Case(id); cases.put(id, item); }
      if (f[1].equals("edit")) {
        if (f.length != 9 || item.edit != null) throw new IOException("corpus line " + number + ": invalid/duplicate edit row");
        int[] values = new int[7];
        for (int i = 0; i < 7; i++) {
          if (!f[i + 2].matches("-?(0|[1-9][0-9]*)")) throw new IOException("corpus line " + number + ": non-canonical integer");
          values[i] = Integer.parseInt(f[i + 2]);
        }
        if (values[0] != CHUNK_X || values[1] != CHUNK_Z || values[2] != EDIT_X || values[3] != EDIT_Y
            || values[4] != EDIT_Z || values[5] != 1 || values[6] != 3)
          throw new IOException("corpus line " + number + ": edit outside the bounded C01 contract");
        item.edit = values;
      } else if (f[1].equals("player")) {
        if (f.length != 9 || item.player != null) throw new IOException("corpus line " + number + ": invalid/duplicate player row");
        if (!f[2].matches("-?(0|[1-9][0-9]*)\\.[0-9]+") || !f[3].matches("-?(0|[1-9][0-9]*)\\.[0-9]+")
            || !f[4].matches("-?(0|[1-9][0-9]*)\\.[0-9]+"))
          throw new IOException("corpus line " + number + ": invalid position");
        int health, air, fire;
        try { health = Integer.parseInt(f[5]); air = Integer.parseInt(f[6]); fire = Integer.parseInt(f[7]); }
        catch (NumberFormatException error) { throw new IOException("corpus line " + number + ": invalid player scalar"); }
        if (health < 0 || health > 32767 || Math.abs(air) > 32767 || Math.abs(fire) > 32767)
          throw new IOException("corpus line " + number + ": player scalar outside i16");
        item.player = new Object[]{Double.parseDouble(f[2]), Double.parseDouble(f[3]), Double.parseDouble(f[4]),
                                   health, air, fire, f[8]};
      } else {
        throw new IOException("corpus line " + number + ": unknown kind");
      }
    }
    if (cases.isEmpty() || cases.size() > 1000) throw new IOException("corpus case count");
    boolean block = false, player = false;
    for (Case item : cases.values()) { block |= item.edit != null; player |= item.player != null; }
    if (!block || !player) throw new IOException("corpus must contain an edit and a player case");
    return cases.values().toArray(new Case[0]);
  }

  static int[] inventory(String text) throws IOException {
    int[] slots = new int[36];
    Arrays.fill(slots, -1);
    if (text.isEmpty()) return slots;
    for (String token : text.split(";", -1)) {
      String[] f = token.split(":", -1);
      if (f.length != 4) throw new IOException("invalid inventory token");
      int slot, id, count, damage;
      try { slot = Integer.parseInt(f[0]); id = Integer.parseInt(f[1]); count = Integer.parseInt(f[2]); damage = Integer.parseInt(f[3]); }
      catch (NumberFormatException error) { throw new IOException("invalid inventory number"); }
      if (slot < 0 || slot > 35 || id < 0 || id > 65535 || count < 1 || count > 127 || damage < 0 || damage > 255
          || slots[slot] != -1)
        throw new IOException("inventory slot/id/count/damage outside contract or duplicate");
      slots[slot] = (id << 16) | (count << 8) | damage;
    }
    return slots;
  }

  static P loadPlayer(W world, ei meta) throws Exception {
    nu playerNbt = meta.h();
    if (playerNbt == null) throw new IOException("source Data.Player is absent");
    P player = new P(world);
    player.e(playerNbt);
    return player;
  }

  static void applyPlayer(P player, Case item) throws IOException {
    player.aM = (Double) item.player[0];
    player.aN = (Double) item.player[1];
    player.aO = (Double) item.player[2];
    player.bo = 0.0f;
    player.Y = (Integer) item.player[3];
    player.bz = (Integer) item.player[4];
    player.bv = (Integer) item.player[5];
    int[] slots = inventory((String) item.player[6]);
    for (int slot = 0; slot < 36; slot++) {
      int packed = slots[slot];
      player.c.a[slot] = packed < 0 ? null : new iz((packed >> 16) & 0xffff, (packed >> 8) & 255, packed & 255);
    }
  }

  static void checkPlayer(P player, Case item, String where) throws IOException {
    if (Double.doubleToRawLongBits(player.aM) != Double.doubleToRawLongBits((Double) item.player[0])
        || Double.doubleToRawLongBits(player.aN) != Double.doubleToRawLongBits((Double) item.player[1])
        || Double.doubleToRawLongBits(player.aO) != Double.doubleToRawLongBits((Double) item.player[2]))
      throw new IOException(where + ": reloaded Pos differs");
    if (player.Y != (Integer) item.player[3] || player.bz != (Integer) item.player[4]
        || player.bv != (Integer) item.player[5])
      throw new IOException(where + ": reloaded Health/Air/Fire differs");
    int[] slots = inventory((String) item.player[6]);
    for (int slot = 0; slot < 36; slot++) {
      iz actual = player.c.a[slot];
      int packed = slots[slot];
      iz expected = packed < 0 ? null : new iz((packed >> 16) & 0xffff, (packed >> 8) & 255, packed & 255);
      if (actual == null ? expected != null : (expected == null || actual.a != expected.a
          || actual.b != expected.b || actual.c != expected.c))
        throw new IOException(where + ": reloaded inventory slot " + slot + " differs");
    }
  }

  static byte[] serializeLevel(lm chunk, W world) throws Exception {
    nu level = new nu();
    to.a(chunk, world, level);
    nu root = new nu();
    root.a("Level", level);
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    DataOutputStream out = new DataOutputStream(bytes);
    as.a(root, (DataOutput) out);
    out.close();
    return bytes.toByteArray();
  }

  static Map<String, Object> regionAudit(qj region, Path regionPath, int targetSlot) throws Exception {
    Field locations = qj.class.getDeclaredField("d");
    Field timestamps = qj.class.getDeclaredField("e");
    locations.setAccessible(true);
    timestamps.setAccessible(true);
    int[] location = ((int[]) locations.get(region)).clone();
    int[] timestamp = ((int[]) timestamps.get(region)).clone();
    List<String> occupied = new ArrayList<>();
    int targetOffset = location[targetSlot] >>> 8, targetSectors = location[targetSlot] & 255;
    int targetTimestamp = timestamp[targetSlot];
    location[targetSlot] = 0;
    timestamp[targetSlot] = 0;
    for (int slot = 0; slot < 1024; slot++)
      if (location[slot] != 0 || timestamp[slot] != 0)
        occupied.add(slot + ":" + (location[slot] >>> 8) + ":" + (location[slot] & 255) + ":" + timestamp[slot]);
    Map<String, Object> result = new LinkedHashMap<>();
    result.put("target_slot", targetSlot);
    result.put("target_offset_sectors", targetOffset);
    result.put("target_sector_count", targetSectors);
    result.put("target_timestamp", Integer.toUnsignedLong(targetTimestamp));
    result.put("other_header_entries", occupied);
    result.put("file_length", Files.size(regionPath));
    return result;
  }

  public static void main(String[] args) throws Exception {
    final PrintStream originalOut = System.out;
    final ByteArrayOutputStream bootstrap = new ByteArrayOutputStream();
    System.setOut(new PrintStream(bootstrap, true, "UTF-8"));
    try {
      if (args.length != 5) throw new IOException("SaveOracle JAR PRISTINE_DIR WORK_ROOT RETAINED_DIR AUDIT_JSON");
      Path jar = Paths.get(args[0]).toRealPath();
      Path pristine = Paths.get(args[1]).toRealPath();
      Path work = Paths.get(args[2]).toRealPath();
      Path retained = Paths.get(args[3]).toAbsolutePath().normalize();
      Path auditPath = Paths.get(args[4]).toAbsolutePath().normalize();
      if (!sha(jar).equals(JAR_SHA)) throw new IOException("wrong original JAR SHA-256");
      if (!pristine.toString().contains("/artifacts/") || !work.toString().contains("/artifacts/"))
        throw new IOException("pristine/work directories must be disposable artifacts paths");
      if (Files.isSymbolicLink(pristine.resolve(".save-input-copy"))
          || !readUtf8(pristine.resolve(".save-input-copy")).equals(INPUT_MARKER))
        throw new IOException("pristine input copy marker is missing or invalid");
      for (String name : INPUT_FILES)
        if (Files.isSymbolicLink(pristine.resolve(name)) || !Files.isRegularFile(pristine.resolve(name)))
          throw new IOException("pristine input is missing/unsafe: " + name);
      if (retained.startsWith(pristine) || pristine.startsWith(retained) || auditPath.startsWith(pristine)
          || retained.startsWith(work) || work.startsWith(retained))
        throw new IOException("output and input directories overlap");
      Files.createDirectories(retained);

      // Pin every class that participates and prove it comes from the supplied JAR.
      Map<String, String> codeSources = new TreeMap<>();
      Map<String, String> classHashes = new TreeMap<>();
      for (String name : CLASS_NAMES) {
        Class<?> type = Class.forName(name);
        Path source = Paths.get(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
        if (!source.equals(jar)) throw new IOException("native class not loaded from supplied JAR: " + name);
        codeSources.put(name, source.toString());
        try (InputStream bytes = type.getResourceAsStream("/" + name + ".class")) {
          if (bytes == null) throw new IOException("missing class bytes: " + name);
          classHashes.put(name, sha(readAll(bytes)));
        }
      }

      byte[] corpusBytes = readAll(System.in);
      Files.write(retained.resolve("corpus.tsv"), corpusBytes, StandardOpenOption.CREATE_NEW);
      Case[] cases = parseCorpus(corpusBytes);
      Map<String, Map<String, Object>> audits = new LinkedHashMap<>();
      StringBuilder rows = new StringBuilder();
      Map<String, String> pristineBefore = new TreeMap<>();
      for (String name : INPUT_FILES) pristineBefore.put(name, sha(pristine.resolve(name)));

      for (Case item : cases) {
        Path caseRoot = work.resolve("case-" + item.id + "-java");
        Path worldDir = caseRoot.resolve("world");
        if (!worldDir.toRealPath().startsWith(work) || Files.isSymbolicLink(worldDir)
            || !readUtf8(worldDir.resolve(".save-case-copy")).equals(CASE_MARKER))
          throw new IOException(item.id + ": per-case copy marker is missing or invalid");
        Map<String, String> inputBefore = new TreeMap<>();
        for (String name : INPUT_FILES) inputBefore.put(name, sha(worldDir.resolve(name)));

        Map<String, Object> audit = new LinkedHashMap<>();
        audit.put("case_id", item.id);
        audit.put("jar_sha256", JAR_SHA);
        audit.put("class_sha256", classHashes);
        audit.put("code_sources", codeSources);
        audit.put("input_hashes_before", inputBefore);
        long started = System.currentTimeMillis();

        W world = (W) allocate(W.class);
        mx handler = new mx(worldDir.toFile(), "", false);
        ei meta = handler.c();
        if (meta == null) throw new IOException(item.id + ": native level.dat read returned null");
        FakeCL manager = new FakeCL();
        xa provider = xa.a(0);
        provider.e();
        put(world, fd.class, "w", handler);
        put(world, fd.class, "x", meta);
        put(world, fd.class, "v", manager);
        put(world, fd.class, "t", provider);
        put(world, fd.class, "C", new ArrayList());
        put(world, fd.class, "d", new ArrayList());
        ld loader = new ld(worldDir.toFile());
        Path regionPath = worldDir.resolve("region/r.0.0.mcr");
        qj regionReader = rj.a(worldDir.toFile(), CHUNK_X, CHUNK_Z);
        audit.put("region_before", regionAudit(regionReader, regionPath, 0));

        long sourceLastPlayed = meta.l();
        long sourceSizeOnDisk = meta.g();
        audit.put("source_last_played", sourceLastPlayed);
        audit.put("source_size_on_disk", sourceSizeOnDisk);

        P player = null;
        nu sourcePlayerNbt = null;
        if (item.player != null) {
          sourcePlayerNbt = meta.h();
          player = loadPlayer(world, meta);
          meta.a((nu) null);
          applyPlayer(player, item);
        }
        long allocationDelta = 0;
        if (item.edit != null) {
          lm chunk = loader.a(world, CHUNK_X, CHUNK_Z);
          if (chunk == null) throw new IOException(item.id + ": target chunk absent");
          manager.chunk = chunk;
          if (chunk.a(EDIT_X, EDIT_Y, EDIT_Z) != item.edit[5])
            throw new IOException(item.id + ": source block differs from old_id");
          if (!chunk.a(EDIT_X, EDIT_Y, EDIT_Z, item.edit[6], chunk.b(EDIT_X, EDIT_Y, EDIT_Z)))
            throw new IOException(item.id + ": native block edit failed");
          long before = meta.g();
          loader.a(world, chunk);
          allocationDelta = meta.g() - before;
        }
        if (player != null) handler.a(meta, Collections.singletonList(player));
        audit.put("first_chunk_allocation_delta", allocationDelta);
        audit.put("source_last_played", sourceLastPlayed);
        audit.put("source_size_on_disk", sourceSizeOnDisk);
        regionReader = rj.a(worldDir.toFile(), CHUNK_X, CHUNK_Z);
        audit.put("region_after_first", regionAudit(regionReader, regionPath, 0));

        // Reload through the original read path and verify the whole bounded state.
        ei meta2 = handler.c();
        if (meta2 == null) throw new IOException(item.id + ": reloaded level.dat is absent");
        audit.put("written_last_played", meta2.l());
        audit.put("written_size_on_disk", meta2.g());
        audit.put("last_played_updated", meta2.l() >= started && meta2.l() != sourceLastPlayed);
        audit.put("size_on_disk_policy",
            meta2.g() == sourceSizeOnDisk + allocationDelta ? "source_plus_alloc"
            : (meta2.g() == sourceSizeOnDisk ? "unchanged" : "violated"));
        put(world, fd.class, "x", meta2);
        P player2 = null;
        if (item.player != null) {
          player2 = new P(world);
          nu written = meta2.h();
          if (written == null) throw new IOException(item.id + ": written Player is absent");
          player2.e(written);
          checkPlayer(player2, item, item.id + " first reload");
          audit.put("native_dropped_player_fields", nativeDroppedFields(sourcePlayerNbt, written));
        }
        lm chunk2 = loader.a(world, CHUNK_X, CHUNK_Z);
        if (chunk2 == null) throw new IOException(item.id + ": reloaded target chunk absent");
        manager.chunk = chunk2;
        if (item.edit != null && (chunk2.a(EDIT_X, EDIT_Y, EDIT_Z) != item.edit[6]
            || chunk2.b(EDIT_X, EDIT_Y, EDIT_Z) != 0))
          throw new IOException(item.id + ": first edit missing after reload");
        byte[] levelBytes = serializeLevel(chunk2, world);
        Path levelPath = retained.resolve(item.id + "-chunk-level.nbt");
        Files.write(levelPath, levelBytes, StandardOpenOption.CREATE_NEW);
        audit.put("chunk_level_nbt_sha256", sha(levelBytes));
        audit.put("chunk_level_nbt_length", levelBytes.length);
        Path firstSave = caseRoot.resolve("first-save");
        Files.createDirectories(firstSave);
        Path firstLevel = firstSave.resolve("level.dat");
        Path firstRegion = firstSave.resolve("r.0.0.mcr");
        Files.copy(worldDir.resolve("level.dat"), firstLevel, StandardCopyOption.COPY_ATTRIBUTES);
        Files.copy(regionPath, firstRegion, StandardCopyOption.COPY_ATTRIBUTES);
        audit.put("first_save_level_sha256", sha(firstLevel));
        audit.put("first_save_region_sha256", sha(firstRegion));

        // Second bounded edit/save/reload: the session really continues.
        if (chunk2.a(SECOND_X, SECOND_Y, SECOND_Z) != 1) {
          audit.put("second_edit", "skipped_source_not_stone");
        } else {
          if (!chunk2.a(SECOND_X, SECOND_Y, SECOND_Z, 3, 0))
            throw new IOException(item.id + ": second native block edit failed");
          loader.a(world, chunk2);
          audit.put("second_edit", "applied");
        }
        if (player2 != null) {
          player2.Y = 18;
          handler.a(meta2, Collections.singletonList(player2));
        }
        ei meta3 = handler.c();
        if (meta3 == null) throw new IOException(item.id + ": second reloaded level.dat is absent");
        put(world, fd.class, "x", meta3);
        if (player2 != null) {
          P player3 = new P(world);
          nu written = meta3.h();
          if (written == null) throw new IOException(item.id + ": second written Player is absent");
          player3.e(written);
          if (player3.Y != 18) throw new IOException(item.id + ": second player edit missing after reload");
        }
        lm chunk3 = loader.a(world, CHUNK_X, CHUNK_Z);
        manager.chunk = chunk3;
        if (chunk3 == null || (item.edit != null && chunk3.a(EDIT_X, EDIT_Y, EDIT_Z) != item.edit[6]))
          throw new IOException(item.id + ": first edit lost after second save");
        if ("applied".equals(audit.get("second_edit")) && chunk3.a(SECOND_X, SECOND_Y, SECOND_Z) != 3)
          throw new IOException(item.id + ": second edit missing after reload");
        audit.put("region_after_second", regionAudit(regionReader, regionPath, 0));
        audit.put("reload_native", "ok");
        audit.put("finished_at", System.currentTimeMillis());
        Map<String, String> inputAfter = new TreeMap<>();
        for (String name : inputBefore.keySet()) inputAfter.put(name, sha(worldDir.resolve(name)));
        audit.put("input_hashes_after", inputAfter);
        audit.put("working_copy_mutated", !inputAfter.equals(inputBefore));
        audits.put(item.id, audit);
        rows.append(item.id).append('\t')
            .append(meta2.l()).append('\t')
            .append(sourceSizeOnDisk).append('\t')
            .append(meta2.g()).append('\t')
            .append(meta2.g() - sourceSizeOnDisk).append('\t')
            .append("ok").append('\t')
            .append(levelPath).append('\t')
            .append(firstLevel).append('\t')
            .append(firstRegion).append('\n');
        regionReader.b();
        rj.a();
      }
      Map<String, String> pristineAfter = new TreeMap<>();
      for (String name : pristineBefore.keySet()) pristineAfter.put(name, sha(pristine.resolve(name)));
      if (!pristineAfter.equals(pristineBefore)) throw new IOException("pristine input copy changed during native run");
      Map<String, Object> root = new LinkedHashMap<>();
      root.put("jar_sha256", JAR_SHA);
      root.put("class_sha256", classHashes);
      root.put("code_sources", codeSources);
      root.put("pristine_hashes_before", pristineBefore);
      root.put("pristine_hashes_after", pristineAfter);
      root.put("bootstrap_stdout_length", bootstrap.size());
      root.put("native_classes_initialized", CLASS_NAMES);
      root.put("cases", audits);
      Files.write(auditPath, (json(root) + "\n").getBytes(StandardCharsets.UTF_8), StandardOpenOption.CREATE_NEW);
      System.setOut(originalOut);
      originalOut.print(rows);
      originalOut.flush();
      System.err.print("SAVE_ORACLE_OK cases=" + cases.length + " classes=" + CLASS_NAMES.length + "\n");
    } catch (Throwable error) {
      System.setOut(originalOut);
      error.printStackTrace();
      System.exit(1);
    }
  }

  /** Player keys present in the source compound but absent from the native written compound. */
  static String nativeDroppedFields(nu source, nu written) throws Exception {
    Map<String, ij> left = nbtMap(source), right = nbtMap(written);
    List<String> dropped = new ArrayList<>();
    for (String key : left.keySet()) if (!right.containsKey(key)) dropped.add(key);
    Collections.sort(dropped);
    return dropped.isEmpty() ? "-" : String.join(",", dropped);
  }
  static Map<String, ij> nbtMap(nu compound) throws Exception {
    Field field = nu.class.getDeclaredField("a");
    field.setAccessible(true);
    return (Map<String, ij>) field.get(compound);
  }
  static byte[] readAll(InputStream input) throws IOException {
    ByteArrayOutputStream out = new ByteArrayOutputStream();
    byte[] buffer = new byte[8192];
    int count;
    while ((count = input.read(buffer)) != -1) out.write(buffer, 0, count);
    return out.toByteArray();
  }
}
