import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.CodeSource;
import java.security.MessageDigest;
import java.util.*;
import java.util.zip.*;

/**
 * Native packet registry/codec oracle (NET-001-C01) for the pinned Beta 1.7.3 client.
 * Java 8 language compatible. Instances are created only through ki.a(int); fields
 * are set/read by reflection; serialization is ki.a(ki, DataOutputStream) and
 * deserialization is ki.a(DataInputStream, boolean). Directions are read by
 * reflection from the private static ki.c (clientbound) and ki.d (serverbound)
 * sets, never hardcoded. Native System.out output (for example the end-of-stream
 * notice from a truncated payload) is suppressed for the whole run so it can
 * never leak into the TSV written to the saved real stdout at the end.
 */
public final class NetworkCodecOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String INPUT_HEADER = "case\tpacket\tkind\tside\tfields";
  static final String[] GUARD_CLASSES = {
      "ki", "ti", "pf", "nb", "wz", "gg",
      "lz", "nz", "mp", "pe", "hg", "s", "rc", "eu", "ox", "ig", "af", "vh", "ev",
      "jv", "ho", "se", "ef", "wu", "tv", "mn", "yr"};
  static final Map<String, String> CLASS_HASHES = new TreeMap<String, String>();
  static final Map<Integer, Spec> SCHEMAS = new TreeMap<Integer, Spec>();

  static final class Spec {
    final int id;
    final String cls;
    final String[] names;
    final String[] tags;
    Spec(int id, String cls, String[] names, String[] tags) {
      this.id = id; this.cls = cls; this.names = names; this.tags = tags;
    }
  }

  static void reg(int id, String cls, String[] names, String[] tags) {
    SCHEMAS.put(Integer.valueOf(id), new Spec(id, cls, names, tags));
  }

  static {
    CLASS_HASHES.put("ki", "d9ed169665f320c80476174e0eeeb0716b837abb9b991d651e7508393256254e");
    CLASS_HASHES.put("ti", "b133579bbcc7401d4ee57a39815ed49f54edb983db1d56944e5e372f16a7bffd");
    CLASS_HASHES.put("pf", "92e1a3ca0fdd12ddcf9af6af39b471c64e6095454f6eda63ecb41cfbf3e86777");
    CLASS_HASHES.put("nb", "a59eba8a414d18b1d04bb38a808f130e5065a55cfd4e72095189a251b066a495");
    CLASS_HASHES.put("wz", "8fafc52b51dffb9425e37e43e7ac0f214738f117564033b76c52977894fff8a6");
    CLASS_HASHES.put("gg", "0532d74501e68d703b34fa5c43e681ef909e2ced8dfa8ee73a7d8ff36118f2f7");
    CLASS_HASHES.put("lz", "33e9554325de78a7eca607f9b5f9fd304223121b1dbf8f3662a4d04a647f477e");
    CLASS_HASHES.put("nz", "53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e");
    CLASS_HASHES.put("mp", "386d7e1ea2f551938f09123954b99aa745154d7edb1aab8924dc009f0bc45316");
    CLASS_HASHES.put("pe", "57df1832c38c86c3c45f377650dfb5e41675cf34d3e349bdc05fbec0424d7389");
    CLASS_HASHES.put("hg", "a75afb47df8da907b31f2132d11573f55e013f495219111ac9f2308303fbe5a6");
    CLASS_HASHES.put("s", "a6a494d28312585aa3385fcd878c990bf88c5941ea637901dd92e5f0e64520bb");
    CLASS_HASHES.put("rc", "9d2156472f5d8dd776685d3bcb401abe6f4943213bbb7c48491ab0f0a0c2599a");
    CLASS_HASHES.put("eu", "f3cee97dee4cce9c16265c4f2a00063880a0da90647f79972e76ded160549946");
    CLASS_HASHES.put("ox", "b4787ca990f4867da724051c1661599748bd21726e01cd60f35493caedf94827");
    CLASS_HASHES.put("ig", "5b729af8e0aea5d7bb167bad9915c755ea94851ad812f3adffb04388d0e9db74");
    CLASS_HASHES.put("af", "9a6fc3d6cd548739677e18a6e6f62eb598922cd042783636807c15d84e41237b");
    CLASS_HASHES.put("vh", "880ecd59a3832772bf83888546dccada6422049fc025d83f677947434143fd95");
    CLASS_HASHES.put("ev", "8c3625149f994b23fa089e996713259cbc5647156f083daca8d77f68ae10c43f");
    CLASS_HASHES.put("jv", "66ca0f5f59205f992f95089da167f06659d9e991b93a7e68203e615c2bbf5986");
    CLASS_HASHES.put("ho", "aa51f12cfd03805e7a0f7b2ff8f7c821866fe50222acdd0c7b703abaf03d0fbe");
    CLASS_HASHES.put("se", "3c7dfa555b113ceb7c96b884b1d362e7ffe8339ecb593816ef0c54540ae8cd0a");
    CLASS_HASHES.put("ef", "3bdcfb9e93b5ad39f161bf396ccde9baa1fc363a1e2eadc1ae66480ba5bb9b6f");
    CLASS_HASHES.put("wu", "6c0f36357cfdbe90f1ada0d281505b5db5bf53dbd2328635060486e5bb758a8d");
    CLASS_HASHES.put("tv", "77605c0417b931f633365ae9ddecb9051230e7723ed9d316e89da91c2c7e878a");
    CLASS_HASHES.put("mn", "dca5bcf9c8b46cfe7e691a4a1405e9b414c9c40b5af8e0ba935834f20fe74358");
    CLASS_HASHES.put("yr", "adce00d44955b89819b0382b1bfc013880ccb90b29a784a2082a12d7c74af924");

    reg(0x00, "lz", new String[]{}, new String[]{});
    reg(0x01, "nz", new String[]{"a", "b", "c", "d"}, new String[]{"i32", "str16", "i64", "i8"});
    reg(0x02, "mp", new String[]{"a"}, new String[]{"str16"});
    reg(0x03, "pe", new String[]{"a"}, new String[]{"str16"});
    reg(0x04, "hg", new String[]{"a"}, new String[]{"i64"});
    reg(0x05, "s", new String[]{"a", "b", "c", "d"}, new String[]{"i32", "i16", "i16", "i16"});
    reg(0x06, "rc", new String[]{"a", "b", "c"}, new String[]{"i32", "i32", "i32"});
    // eu (0x08) is i16 on the wire (readShort/writeShort in bytecode), not i32.
    reg(0x08, "eu", new String[]{"a"}, new String[]{"i16"});
    reg(0x09, "ox", new String[]{"a"}, new String[]{"i8"});
    reg(0x0a, "ig", new String[]{"g"}, new String[]{"bool8"});
    reg(0x0b, "af", new String[]{"a", "b", "d", "c", "g"},
        new String[]{"f64", "f64", "f64", "f64", "bool8"});
    reg(0x0c, "vh", new String[]{"e", "f", "g"}, new String[]{"f32", "f32", "bool8"});
    reg(0x0d, "ev", new String[]{"a", "b", "d", "c", "e", "f", "g"},
        new String[]{"f64", "f64", "f64", "f64", "f32", "f32", "bool8"});
    reg(0x0e, "jv", new String[]{"e", "a", "b", "c", "d"},
        new String[]{"u8", "i32", "u8", "i32", "u8"});
    reg(0x10, "ho", new String[]{"a"}, new String[]{"i16"});
    reg(0x32, "se", new String[]{"a", "b", "c"}, new String[]{"i32", "i32", "bool8"});
    reg(0x33, "ef", new String[]{"a", "b", "c", "d", "e", "f", "h", "g"},
        new String[]{"i32", "i16", "i32", "u8", "u8", "u8", "i32", "bytes"});
    reg(0x34, "wu", new String[]{"a", "b", "f", "c", "d", "e"},
        new String[]{"i32", "i32", "u16", "i16s", "bytes", "bytes"});
    reg(0x35, "tv", new String[]{"a", "b", "c", "d", "e"},
        new String[]{"i32", "u8", "i32", "u8", "u8"});
    reg(0x65, "mn", new String[]{"a"}, new String[]{"i8"});
    reg(0xff, "yr", new String[]{"a"}, new String[]{"str16"});
  }

  static String hexId(int id) {
    String h = Integer.toHexString(id & 255);
    return h.length() == 1 ? "0" + h : h;
  }

  static String hexBytes(byte[] data) {
    if (data.length == 0) return "-";
    StringBuilder out = new StringBuilder(data.length * 2);
    for (int i = 0; i < data.length; i++) {
      int v = data[i] & 255;
      out.append(Character.forDigit(v >>> 4, 16));
      out.append(Character.forDigit(v & 15, 16));
    }
    return out.toString();
  }

  static String hexRaw(byte[] data) {
    if (data.length == 0) return "-";
    return hexBytes(data);
  }

  static byte[] unhex(String text) {
    if ("-".equals(text)) return new byte[0];
    if (text.length() % 2 != 0) throw new AssertionError("odd hex length");
    byte[] out = new byte[text.length() / 2];
    for (int i = 0; i < out.length; i++) {
      out[i] = (byte) Integer.parseInt(text.substring(i * 2, i * 2 + 2), 16);
    }
    return out;
  }

  static String hex32(int value) {
    String h = Integer.toHexString(value);
    StringBuilder out = new StringBuilder(8);
    for (int i = h.length(); i < 8; i++) out.append('0');
    out.append(h);
    return out.toString();
  }

  static String hex64(long value) {
    String h = Long.toHexString(value);
    StringBuilder out = new StringBuilder(16);
    for (int i = h.length(); i < 16; i++) out.append('0');
    out.append(h);
    return out.toString();
  }

  static String sha256(byte[] data) {
    try {
      MessageDigest digest = MessageDigest.getInstance("SHA-256");
      byte[] hash = digest.digest(data);
      StringBuilder out = new StringBuilder(64);
      for (int i = 0; i < hash.length; i++) {
        int v = hash[i] & 255;
        out.append(Character.forDigit(v >>> 4, 16));
        out.append(Character.forDigit(v & 15, 16));
      }
      return out.toString();
    } catch (Exception e) {
      throw new AssertionError(e);
    }
  }

  static void verifyGuards(File jarFile) throws Exception {
    File jar = jarFile.getCanonicalFile();
    InputStream in = new FileInputStream(jar);
    ByteArrayOutputStream all = new ByteArrayOutputStream();
    byte[] buf = new byte[8192];
    int n;
    while ((n = in.read(buf)) >= 0) all.write(buf, 0, n);
    in.close();
    if (!JAR_SHA.equals(sha256(all.toByteArray()))) {
      throw new AssertionError("client JAR SHA-256 mismatch");
    }
    ZipFile zip = new ZipFile(jar);
    try {
      for (int i = 0; i < GUARD_CLASSES.length; i++) {
        String name = GUARD_CLASSES[i];
        ZipEntry entry = zip.getEntry(name + ".class");
        if (entry == null) throw new AssertionError("missing class entry " + name);
        InputStream ein = zip.getInputStream(entry);
        ByteArrayOutputStream data = new ByteArrayOutputStream();
        while ((n = ein.read(buf)) >= 0) data.write(buf, 0, n);
        ein.close();
        String expected = CLASS_HASHES.get(name);
        if (expected == null || !expected.equals(sha256(data.toByteArray()))) {
          throw new AssertionError("class SHA-256 mismatch for " + name);
        }
        Class<?> loaded = Class.forName(name, false, NetworkCodecOracle.class.getClassLoader());
        CodeSource source = loaded.getProtectionDomain().getCodeSource();
        if (source == null || source.getLocation() == null) {
          throw new AssertionError("missing CodeSource for " + name);
        }
        File location = new File(source.getLocation().toURI()).getCanonicalFile();
        if (!jar.equals(location)) {
          throw new AssertionError("CodeSource mismatch for " + name + ": " + location);
        }
      }
    } finally {
      zip.close();
    }
  }

  static Field findField(Class<?> type, String name) throws Exception {
    for (Class<?> cursor = type; cursor != null; cursor = cursor.getSuperclass()) {
      try {
        Field field = cursor.getDeclaredField(name);
        field.setAccessible(true);
        return field;
      } catch (NoSuchFieldException e) {
        // look in the next superclass
      }
    }
    throw new AssertionError("no field " + name + " on " + type.getName());
  }

  static final class ParsedField {
    final String name;
    final String tag;
    final String value;
    ParsedField(String name, String tag, String value) {
      this.name = name; this.tag = tag; this.value = value;
    }
  }

  static List<ParsedField> parseFields(String text) {
    List<ParsedField> out = new ArrayList<ParsedField>();
    if ("-".equals(text)) return out;
    String[] items = text.split(";", -1);
    for (int i = 0; i < items.length; i++) {
      int eq = items[i].indexOf('=');
      int colon = items[i].indexOf(':', eq + 1);
      if (eq < 0 || colon < 0) throw new AssertionError("malformed field " + items[i]);
      out.add(new ParsedField(items[i].substring(0, eq),
          items[i].substring(eq + 1, colon), items[i].substring(colon + 1)));
    }
    return out;
  }

  static void setField(ki packet, String name, String tag, String value) throws Exception {
    Field field = findField(packet.getClass(), name);
    if ("i32".equals(tag) || "i16".equals(tag) || "u16".equals(tag) || "u8".equals(tag)) {
      field.setInt(packet, Integer.parseInt(value));
    } else if ("i64".equals(tag)) {
      field.setLong(packet, Long.parseLong(value));
    } else if ("i8".equals(tag)) {
      int v = Integer.parseInt(value);
      if (field.getType() == byte.class) {
        if (v < -128 || v > 127) throw new AssertionError("i8 byte field out of range: " + value);
        field.setByte(packet, (byte) v);
      } else {
        field.setInt(packet, v);
      }
    } else if ("bool8".equals(tag)) {
      if (!"0".equals(value) && !"1".equals(value)) throw new AssertionError("bad bool8 " + value);
      field.setBoolean(packet, "1".equals(value));
    } else if ("f32".equals(tag)) {
      field.setFloat(packet, Float.intBitsToFloat((int) Long.parseLong(value, 16)));
    } else if ("f64".equals(tag)) {
      field.setDouble(packet, Double.longBitsToDouble(Long.parseUnsignedLong(value, 16)));
    } else if ("str16".equals(tag)) {
      if ("-".equals(value)) {
        field.set(packet, "");
      } else {
        if (value.length() % 4 != 0) throw new AssertionError("bad str16 length");
        char[] chars = new char[value.length() / 4];
        for (int i = 0; i < chars.length; i++) {
          chars[i] = (char) Integer.parseInt(value.substring(i * 4, i * 4 + 4), 16);
        }
        field.set(packet, new String(chars));
      }
    } else if ("bytes".equals(tag)) {
      field.set(packet, unhex(value));
    } else if ("i16s".equals(tag)) {
      if ("-".equals(value)) {
        field.set(packet, new short[0]);
      } else {
        String[] parts = value.split(",", -1);
        short[] values = new short[parts.length];
        for (int i = 0; i < parts.length; i++) values[i] = Short.parseShort(parts[i]);
        field.set(packet, values);
      }
    } else {
      throw new AssertionError("unknown tag " + tag);
    }
  }

  static String formatField(ki packet, String name, String tag) throws Exception {
    Field field = findField(packet.getClass(), name);
    if ("i32".equals(tag) || "i16".equals(tag) || "u16".equals(tag) || "u8".equals(tag)) {
      return Integer.toString(field.getInt(packet));
    } else if ("i64".equals(tag)) {
      return Long.toString(field.getLong(packet));
    } else if ("i8".equals(tag)) {
      if (field.getType() == byte.class) return Integer.toString(field.getByte(packet));
      return Integer.toString(field.getInt(packet));
    } else if ("bool8".equals(tag)) {
      return field.getBoolean(packet) ? "1" : "0";
    } else if ("f32".equals(tag)) {
      return hex32(Float.floatToRawIntBits(field.getFloat(packet)));
    } else if ("f64".equals(tag)) {
      return hex64(Double.doubleToRawLongBits(field.getDouble(packet)));
    } else if ("str16".equals(tag)) {
      String value = (String) field.get(packet);
      if (value == null || value.length() == 0) return "-";
      StringBuilder out = new StringBuilder(value.length() * 4);
      for (int i = 0; i < value.length(); i++) {
        out.append(hex32(value.charAt(i)).substring(4));
      }
      return out.toString();
    } else if ("bytes".equals(tag)) {
      return hexBytes((byte[]) field.get(packet));
    } else if ("i16s".equals(tag)) {
      short[] values = (short[]) field.get(packet);
      if (values.length == 0) return "-";
      StringBuilder out = new StringBuilder();
      for (int i = 0; i < values.length; i++) {
        if (i > 0) out.append(',');
        out.append(Integer.toString(values[i]));
      }
      return out.toString();
    }
    throw new AssertionError("unknown tag " + tag);
  }

  static Spec specForId(int id) {
    Spec spec = SCHEMAS.get(Integer.valueOf(id));
    if (spec == null) throw new AssertionError("packet id outside codec scope: " + id);
    return spec;
  }

  static String formatFields(ki packet) throws Exception {
    Spec spec = specForId(packet.c());
    if (!packet.getClass().getSimpleName().equals(spec.cls)) {
      throw new AssertionError("class mismatch for id " + packet.c());
    }
    if (spec.names.length == 0) return "-";
    StringBuilder out = new StringBuilder();
    for (int i = 0; i < spec.names.length; i++) {
      if (i > 0) out.append(';');
      out.append(spec.names[i]).append('=').append(spec.tags[i]).append(':');
      out.append(formatField(packet, spec.names[i], spec.tags[i]));
    }
    return out.toString();
  }

  static byte[] serialize(ki packet) throws Exception {
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    DataOutputStream out = new DataOutputStream(bytes);
    ki.a(packet, out);
    out.flush();
    return bytes.toByteArray();
  }

  static ki construct(int id, String fieldsText) throws Exception {
    Spec spec = specForId(id);
    ki packet = ki.a(id);
    if (packet == null) throw new AssertionError("ki.a returned null for id " + id);
    if (packet.c() != id) throw new AssertionError("ki.a id mismatch for " + id);
    if (!packet.getClass().getSimpleName().equals(spec.cls)) {
      throw new AssertionError("class mismatch constructing id " + id);
    }
    List<ParsedField> fields = parseFields(fieldsText);
    if (fields.size() != spec.names.length) {
      throw new AssertionError("field count mismatch for id " + id);
    }
    for (int i = 0; i < fields.size(); i++) {
      ParsedField field = fields.get(i);
      if (!field.name.equals(spec.names[i]) || !field.tag.equals(spec.tags[i])) {
        throw new AssertionError("field schema mismatch for id " + id + " at " + field.name);
      }
      setField(packet, field.name, field.tag, field.value);
    }
    return packet;
  }

  static boolean sideBoolean(String side) {
    if ("serverbound".equals(side)) return true;
    if ("clientbound".equals(side)) return false;
    throw new AssertionError("bad side " + side);
  }

  static String[] splitRow(String line) {
    String[] parts = line.split("\t", -1);
    if (parts.length != 5) throw new AssertionError("input row needs 5 columns: " + line);
    return parts;
  }

  static String runRegistry() throws Exception {
    Field clientField = ki.class.getDeclaredField("c");
    clientField.setAccessible(true);
    @SuppressWarnings("unchecked")
    Set<Integer> clientbound = (Set<Integer>) clientField.get(null);
    Field serverField = ki.class.getDeclaredField("d");
    serverField.setAccessible(true);
    @SuppressWarnings("unchecked")
    Set<Integer> serverbound = (Set<Integer>) serverField.get(null);
    StringBuilder out = new StringBuilder();
    for (int id = 0; id < 256; id++) {
      ki packet = ki.a(id);
      if (packet == null) continue;
      if (packet.c() != id) throw new AssertionError("registry id mismatch " + id);
      Integer key = Integer.valueOf(id);
      out.append(hexId(id)).append('\t');
      out.append(packet.getClass().getSimpleName()).append('\t');
      out.append(clientbound.contains(key) ? '1' : '0').append('\t');
      out.append(serverbound.contains(key) ? '1' : '0').append('\n');
    }
    return out.toString();
  }

  static String runCodec(List<String[]> rows) throws Exception {
    StringBuilder out = new StringBuilder();
    for (int r = 0; r < rows.size(); r++) {
      String[] row = rows.get(r);
      if (!"codec".equals(row[2])) continue;
      int id = Integer.parseInt(row[1], 16);
      ki packet = construct(id, row[4]);
      byte[] bytes = serialize(packet);
      DataInputStream in = new DataInputStream(new ByteArrayInputStream(bytes));
      ki decoded = ki.a(in, sideBoolean(row[3]));
      if (decoded == null) throw new AssertionError("codec decode returned null for " + row[0]);
      if (decoded.c() != id) throw new AssertionError("codec decode id mismatch for " + row[0]);
      if (in.available() != 0) throw new AssertionError("codec decode left bytes for " + row[0]);
      out.append(row[0]).append('\t').append("ok").append('\t');
      out.append(hexId(id)).append('\t').append(row[3]).append('\t');
      out.append(hexRaw(bytes)).append('\t');
      out.append(row[4]).append('\t').append(formatFields(decoded)).append('\n');
    }
    return out.toString();
  }

  static String runStream(List<String[]> rows) throws Exception {
    Map<String, String[]> codecByCase = new HashMap<String, String[]>();
    for (int r = 0; r < rows.size(); r++) {
      if ("codec".equals(rows.get(r)[2])) codecByCase.put(rows.get(r)[0], rows.get(r));
    }
    StringBuilder out = new StringBuilder();
    for (int r = 0; r < rows.size(); r++) {
      String[] row = rows.get(r);
      if (!"stream".equals(row[2])) continue;
      List<ParsedField> fields = parseFields(row[4]);
      if (fields.size() != 1 || !"cases".equals(fields.get(0).name)
          || !"refs".equals(fields.get(0).tag)) {
        throw new AssertionError("bad stream fields for " + row[0]);
      }
      String[] refs = fields.get(0).value.split(",", -1);
      ByteArrayOutputStream joined = new ByteArrayOutputStream();
      StringBuilder ids = new StringBuilder();
      StringBuilder fieldsIn = new StringBuilder();
      for (int i = 0; i < refs.length; i++) {
        String[] ref = codecByCase.get(refs[i]);
        if (ref == null) throw new AssertionError("unknown stream ref " + refs[i]);
        int id = Integer.parseInt(ref[1], 16);
        ki packet = construct(id, ref[4]);
        byte[] bytes = serialize(packet);
        joined.write(bytes);
        if (i > 0) { ids.append('|'); fieldsIn.append('|'); }
        ids.append(hexId(id));
        fieldsIn.append(hexId(id)).append(':').append(ref[4]);
      }
      byte[] streamBytes = joined.toByteArray();
      DataInputStream in = new DataInputStream(new ByteArrayInputStream(streamBytes));
      StringBuilder fieldsOut = new StringBuilder();
      int count = 0;
      while (true) {
        ki decoded = ki.a(in, sideBoolean(row[3]));
        if (decoded == null) break;
        if (count > 0) fieldsOut.append('|');
        fieldsOut.append(hexId(decoded.c())).append(':').append(formatFields(decoded));
        count++;
        if (count > refs.length) throw new AssertionError("stream produced extra packets");
      }
      if (count != refs.length) throw new AssertionError("stream packet count mismatch");
      out.append(row[0]).append('\t').append("ok").append('\t');
      out.append(ids.toString()).append('\t').append(row[3]).append('\t');
      out.append(hexRaw(streamBytes)).append('\t');
      out.append(fieldsIn.toString()).append('\t').append(fieldsOut.toString()).append('\n');
    }
    return out.toString();
  }

  static String runReject(List<String[]> rows) throws Exception {
    StringBuilder out = new StringBuilder();
    for (int r = 0; r < rows.size(); r++) {
      String[] row = rows.get(r);
      if (!"reject".equals(row[2]) && !"truncated".equals(row[2])) continue;
      List<ParsedField> fields = parseFields(row[4]);
      if (fields.size() != 1 || !"raw".equals(fields.get(0).name)
          || !"bytes".equals(fields.get(0).tag)) {
        throw new AssertionError("bad reject fields for " + row[0]);
      }
      byte[] raw = unhex(fields.get(0).value);
      String status;
      try {
        DataInputStream in = new DataInputStream(new ByteArrayInputStream(raw));
        ki decoded = ki.a(in, sideBoolean(row[3]));
        status = decoded == null ? "ok:null" : "ok";
      } catch (Exception e) {
        status = "error:" + e.getClass().getSimpleName();
      }
      out.append(row[0]).append('\t').append(status).append('\t');
      out.append(row[1]).append('\t').append(row[3]).append('\t');
      out.append(hexRaw(raw)).append('\t');
      out.append(row[4]).append('\t').append('-').append('\n');
    }
    return out.toString();
  }

  public static void main(String[] args) throws Exception {
    PrintStream realOut = System.out;
    System.setOut(new PrintStream(new ByteArrayOutputStream()));
    String output = null;
    try {
      if (args.length != 2) throw new AssertionError("usage: NetworkCodecOracle <mode> <jar>");
      String mode = args[0];
      verifyGuards(new File(args[1]));
      if ("registry".equals(mode)) {
        output = runRegistry();
      } else if ("codec".equals(mode) || "stream".equals(mode) || "reject".equals(mode)) {
        List<String[]> rows = new ArrayList<String[]>();
        BufferedReader reader = new BufferedReader(
            new InputStreamReader(System.in, StandardCharsets.UTF_8));
        String line;
        while ((line = reader.readLine()) != null) {
          if (line.length() == 0 || INPUT_HEADER.equals(line)) continue;
          rows.add(splitRow(line));
        }
        if ("codec".equals(mode)) output = runCodec(rows);
        else if ("stream".equals(mode)) output = runStream(rows);
        else output = runReject(rows);
      } else {
        throw new AssertionError("unknown mode " + mode);
      }
    } catch (Throwable t) {
      System.setOut(realOut);
      t.printStackTrace();
      System.exit(1);
      return;
    }
    System.setOut(realOut);
    realOut.print(output);
    realOut.flush();
  }
}
