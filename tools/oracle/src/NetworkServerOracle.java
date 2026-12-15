import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.security.CodeSource;
import java.security.MessageDigest;
import java.util.*;
import java.util.zip.*;

/**
 * Native server-side protocol oracle (NET-002-C01) for the pinned Beta 1.7.3
 * client. Java 8 language compatible. It executes the real client classes of
 * the pinned JAR only; nothing is re-implemented:
 *
 * <ul>
 * <li>{@code dispatch}: every registered packet from {@code ki.a(id)} is handed
 * to a recording {@code ti} stub, and the invoked handler method plus the
 * runtime argument class are printed for all 57 ids.</li>
 * <li>{@code loopback}: two real {@code pf} instances over 127.0.0.1, the
 * server side with {@code c() == true}; the fixed serverbound sequence is sent
 * through the real queues and read thread, then {@code hg} (clientbound-only)
 * must make the connection disconnect.</li>
 * <li>{@code chunk}: {@code nb} allocated with {@code Unsafe} and a real
 * {@code mm}; a coordinate-function pattern is packed into the native
 * {@code ef.g} layout, applied with the real {@code nb.a(ef)} and read back
 * through the real {@code lm}/{@code uv}/{@code fd}.</li>
 * </ul>
 *
 * Native stdout from static initializers is suppressed for the whole run and
 * the TSV document is written to the saved real stdout at the end. The client
 * JAR SHA-256 and the SHA-256 of every guard class are checked before use.
 */
public final class NetworkServerOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String[] GUARD_CLASSES = {
      "a",
      "af",
      "ai",
      "ca",
      "di",
      "eb",
      "ef",
      "eu",
      "ev",
      "fa",
      "fd",
      "fn",
      "gg",
      "gj",
      "gx",
      "hg",
      "ho",
      "hq",
      "ig",
      "iw",
      "jf",
      "jm",
      "jv",
      "jz",
      "kb",
      "ki",
      "lm",
      "lz",
      "mf",
      "mm",
      "mn",
      "mp",
      "mv",
      "nb",
      "nd",
      "nm",
      "ns",
      "nz",
      "ob",
      "of",
      "oj",
      "os",
      "ox",
      "pe",
      "pf",
      "pz",
      "ql",
      "qs",
      "rc",
      "rg",
      "rm",
      "rv",
      "s",
      "sb",
      "se",
      "so",
      "sv",
      "ti",
      "ts",
      "tv",
      "uh",
      "ui",
      "uv",
      "ux",
      "vh",
      "vt",
      "vw",
      "wu",
      "wz",
      "xj",
      "xk",
      "xl",
      "yr"};
  static final Map<String, String> CLASS_HASHES = new TreeMap<String, String>();

  static {
    CLASS_HASHES.put("a", "976818928013e248d3a8365cf8abe5500b9ec0a8cbed9de9354527a99c84bce8");
    CLASS_HASHES.put("af", "9a6fc3d6cd548739677e18a6e6f62eb598922cd042783636807c15d84e41237b");
    CLASS_HASHES.put("ai", "bc45ff41b4bef4b64e3284b7ad22af917db010909f5c6052b459475bc62d8e82");
    CLASS_HASHES.put("ca", "9f625749c6b22c53fe67bc847210bd3579801a6a70252710f4e3e29a96bb8ed2");
    CLASS_HASHES.put("di", "8a9ea23ddcee94fe7710f1fadd20407f1abc6f5879c0542f06608d29f63631bc");
    CLASS_HASHES.put("eb", "da8164fc071e412e751668ffa0f79a42bcbb24d2c475e9cf34a7c7f4bae04176");
    CLASS_HASHES.put("ef", "3bdcfb9e93b5ad39f161bf396ccde9baa1fc363a1e2eadc1ae66480ba5bb9b6f");
    CLASS_HASHES.put("eu", "f3cee97dee4cce9c16265c4f2a00063880a0da90647f79972e76ded160549946");
    CLASS_HASHES.put("ev", "8c3625149f994b23fa089e996713259cbc5647156f083daca8d77f68ae10c43f");
    CLASS_HASHES.put("fa", "65e21c5b93079a7657c4ac3fb7765248e1882565a2707b49a1d468768d159b22");
    CLASS_HASHES.put("fd", "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100");
    CLASS_HASHES.put("fn", "562c2908a93cbcf7e7681623d1e683cd90328a3554fdcdcc1a31d19c1b41a0f4");
    CLASS_HASHES.put("gg", "0532d74501e68d703b34fa5c43e681ef909e2ced8dfa8ee73a7d8ff36118f2f7");
    CLASS_HASHES.put("gj", "2bb5da7a76d89e8fe72135bb606557c3bf3890694e6f74ea83401d5779d4f5a2");
    CLASS_HASHES.put("gx", "4323f625d9233282d1d9b542352319d056e10495c79d64aa174e64f4a10ec657");
    CLASS_HASHES.put("hg", "a75afb47df8da907b31f2132d11573f55e013f495219111ac9f2308303fbe5a6");
    CLASS_HASHES.put("ho", "aa51f12cfd03805e7a0f7b2ff8f7c821866fe50222acdd0c7b703abaf03d0fbe");
    CLASS_HASHES.put("hq", "ad7c1d401ff0ca173701569b270cdd8bfc80c8542296ae065b5d214adf10102d");
    CLASS_HASHES.put("ig", "5b729af8e0aea5d7bb167bad9915c755ea94851ad812f3adffb04388d0e9db74");
    CLASS_HASHES.put("iw", "6bff8ac711e4d08901ef9b428438fd8941f616528ed06c17c149edc62a751eb8");
    CLASS_HASHES.put("jf", "2309016a58eca5779f4f5da319acaeaffd257f09d110fac5d3f47b10ab11d341");
    CLASS_HASHES.put("jm", "c4f19f9cfcabc56905505849325f65af58c506428795f74dd2b43b57b1eb727e");
    CLASS_HASHES.put("jv", "66ca0f5f59205f992f95089da167f06659d9e991b93a7e68203e615c2bbf5986");
    CLASS_HASHES.put("jz", "00565b7a1677d05dec26046a8fb80d73b0112dca90f9230b9679ab14a6d5a845");
    CLASS_HASHES.put("kb", "13a717834cc2a18a41782b9f5b54699cb1a5f126a53dc902fcf14786575df055");
    CLASS_HASHES.put("ki", "d9ed169665f320c80476174e0eeeb0716b837abb9b991d651e7508393256254e");
    CLASS_HASHES.put("lm", "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2");
    CLASS_HASHES.put("lz", "33e9554325de78a7eca607f9b5f9fd304223121b1dbf8f3662a4d04a647f477e");
    CLASS_HASHES.put("mf", "adf51afc8ef69820bb9317cfa57420257e9598e3f040a0439327b1f13f0f629d");
    CLASS_HASHES.put("mm", "f339e3a1b4a6efa9c61e176641285b6146373e531d265ebf5e097c8480afab8a");
    CLASS_HASHES.put("mn", "dca5bcf9c8b46cfe7e691a4a1405e9b414c9c40b5af8e0ba935834f20fe74358");
    CLASS_HASHES.put("mp", "386d7e1ea2f551938f09123954b99aa745154d7edb1aab8924dc009f0bc45316");
    CLASS_HASHES.put("mv", "bb48287f72d4d96a7ee071de82d0c0429973b36f5aaaa8c130641d23a1cf7dc3");
    CLASS_HASHES.put("nb", "a59eba8a414d18b1d04bb38a808f130e5065a55cfd4e72095189a251b066a495");
    CLASS_HASHES.put("nd", "4c7071bac8dea8fbbe23a6a9995148bc24e5013da829a13e0d2dfb7120b1dcf6");
    CLASS_HASHES.put("nm", "5d83dd64aada1556e0324b6de23a571928a26d6f4ab089343c48e2e3fa84b968");
    CLASS_HASHES.put("ns", "4272769c1071be377355d5ec70fdd935b7016d1156e770b44427d3ef7f1c1f70");
    CLASS_HASHES.put("nz", "53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e");
    CLASS_HASHES.put("ob", "c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147");
    CLASS_HASHES.put("of", "e223a32f974b077ca82a86437afc34a55f0ca3cd7d786a2b09416af76b5e8ece");
    CLASS_HASHES.put("oj", "3aa5aa135f6dd1681fe90e4445f452d6cbcc7af504a2f85cf72c854ca31c0161");
    CLASS_HASHES.put("os", "d53eb2ca4c005c2dbc2fbdb752611f33615ebf403d031109b901482814238b1f");
    CLASS_HASHES.put("ox", "b4787ca990f4867da724051c1661599748bd21726e01cd60f35493caedf94827");
    CLASS_HASHES.put("pe", "57df1832c38c86c3c45f377650dfb5e41675cf34d3e349bdc05fbec0424d7389");
    CLASS_HASHES.put("pf", "92e1a3ca0fdd12ddcf9af6af39b471c64e6095454f6eda63ecb41cfbf3e86777");
    CLASS_HASHES.put("pz", "854deefbf25543902edf99041254cd78b01d56f43de4504e4e93cc2b6551652f");
    CLASS_HASHES.put("ql", "7bbe1b872c510c0caa14eb5626650756f1a2b26717fb2b9f7b8d3f97a3717e35");
    CLASS_HASHES.put("qs", "f9fd2c2eb726b5a8509b97b23479c5e03d19547332266242e964770e428b2d99");
    CLASS_HASHES.put("rc", "9d2156472f5d8dd776685d3bcb401abe6f4943213bbb7c48491ab0f0a0c2599a");
    CLASS_HASHES.put("rg", "899a98bb10759e0b3c208b897216867d5721991292297dec4a93b6d7d40a5fe8");
    CLASS_HASHES.put("rm", "03ff227a575d441f92c3932e0b68ac3e42964f2eff08381c46fbe79d35f27a15");
    CLASS_HASHES.put("rv", "6c847942f83a24ead22e9c8b7847bc4cbef5a191d28c3133a267ffbeae43a1b2");
    CLASS_HASHES.put("s", "a6a494d28312585aa3385fcd878c990bf88c5941ea637901dd92e5f0e64520bb");
    CLASS_HASHES.put("sb", "e99ce8c302bfa320850efb167ea1ede9f3a5373a9defdbe1601ee2e773499e4e");
    CLASS_HASHES.put("se", "3c7dfa555b113ceb7c96b884b1d362e7ffe8339ecb593816ef0c54540ae8cd0a");
    CLASS_HASHES.put("so", "7958663dbd93bac1f8246d6893f64b1657cc856fc368f1a285ad65f8a2abf4f8");
    CLASS_HASHES.put("sv", "b411baa1addc6ef7ffcf40f8a456dc27142c3d115a6cdb987b3f97fd5b8941bb");
    CLASS_HASHES.put("ti", "b133579bbcc7401d4ee57a39815ed49f54edb983db1d56944e5e372f16a7bffd");
    CLASS_HASHES.put("ts", "d58b6381d8372d16a59e34814981d1cbf880e53daf0a8b048413c87d6352ec97");
    CLASS_HASHES.put("tv", "77605c0417b931f633365ae9ddecb9051230e7723ed9d316e89da91c2c7e878a");
    CLASS_HASHES.put("uh", "1f35fdc5fd107fd8760d8d2d8c5d76ff1ca0a1df2b9588d32e2de2e883f6c912");
    CLASS_HASHES.put("ui", "ef2bbaedd2c63a6974e57d09e06eba8087d98cd5990c293de93d61e9f7f5e63f");
    CLASS_HASHES.put("uv", "86816003c2f21587f0f38af38ee87d539ec37e71da1d87fd01b48aba95d01caf");
    CLASS_HASHES.put("ux", "447084ed97e566139f997fc83a4d3bf230cc5ec02db2bbc455a5e6bd7b17ff1a");
    CLASS_HASHES.put("vh", "880ecd59a3832772bf83888546dccada6422049fc025d83f677947434143fd95");
    CLASS_HASHES.put("vt", "34c8664c5048188cd6f5046c3ea7c43791deb4c8774920894f2242feb8db57ca");
    CLASS_HASHES.put("vw", "e3a14d8b20d7a9a2aab1efb02d1e2cb091165c77fce93360a0eabc8bb0f109ce");
    CLASS_HASHES.put("wu", "6c0f36357cfdbe90f1ada0d281505b5db5bf53dbd2328635060486e5bb758a8d");
    CLASS_HASHES.put("wz", "8fafc52b51dffb9425e37e43e7ac0f214738f117564033b76c52977894fff8a6");
    CLASS_HASHES.put("xj", "b263c6515eb06bd3189060bf718d2c89e63eb31102ee5cda3a838c8dc9e688da");
    CLASS_HASHES.put("xk", "48ca82f780852b0d397d6148cc532075a7d198c106b55340ab7f6b835907d6c0");
    CLASS_HASHES.put("xl", "86c5f1056f02f2e7fe8b51c176084ebcd72268d1f85a584b90b170aaf8b0e5d1");
    CLASS_HASHES.put("yr", "adce00d44955b89819b0382b1bfc013880ccb90b29a784a2082a12d7c74af924");
  }

  static final int[] LOOPBACK_IDS = {
      0x02, 0x01, 0x03, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x10, 0x65, 0x00};
  static final int LOOPBACK_BAD_ID = 0x04;
  static final String DISCONNECT_KEY = "disconnect.genericReason";
  static final String DISCONNECT_ARG =
      "Internal exception: java.io.IOException: Bad packet id 4";
  static final long LOOPBACK_TIMEOUT_MS = 15000L;

  static final class ChunkCase {
    final String name;
    final boolean se;
    final int x, y, z, d, e, f;
    final int[][] pinned;
    ChunkCase(String name, boolean se, int x, int y, int z, int d, int e, int f,
        int[][] pinned) {
      this.name = name;
      this.se = se;
      this.x = x; this.y = y; this.z = z;
      this.d = d; this.e = e; this.f = f;
      this.pinned = pinned;
    }
  }

  static final ChunkCase[] CHUNK_CASES = {
      new ChunkCase("full-column", true, 0, 0, 0, 16, 128, 16,
          new int[][]{{0, 0, 0}, {1, 2, 3}, {5, 64, 7}, {15, 127, 15}}),
      new ChunkCase("section-y32", true, 0, 32, 0, 16, 16, 16,
          new int[][]{{0, 32, 0}, {3, 35, 4}, {5, 37, 6}, {15, 47, 15}}),
      new ChunkCase("no-se", false, 16, 0, 0, 16, 16, 16,
          new int[][]{{16, 0, 0}, {17, 1, 1}, {31, 15, 15}, {20, 7, 9}}),
  };

  static int block(int x, int y, int z) {
    return (x * 17 + y * 5 + z * 11) & 255;
  }

  static int meta(int x, int y, int z) {
    return (x + y * 3 + z * 7) & 15;
  }

  static int blockLight(int x, int y, int z) {
    return (x * 3 + y + z * 5) & 15;
  }

  static int skyLight(int x, int y, int z) {
    return (x * 7 + y * 13 + z) & 15;
  }

  /** Native layout: blocks, metadata, blockLight, skyLight; column-major x,z,y. */
  static byte[] payload(ChunkCase cc) {
    byte[] data = new byte[cc.d * cc.e * cc.f * 5 / 2];
    int offset = 0;
    for (int x = cc.x; x < cc.x + cc.d; x++)
      for (int z = cc.z; z < cc.z + cc.f; z++)
        for (int y = cc.y; y < cc.y + cc.e; y++)
          data[offset++] = (byte) block(x, y, z);
    for (int x = cc.x; x < cc.x + cc.d; x++)
      for (int z = cc.z; z < cc.z + cc.f; z++)
        for (int y = cc.y; y < cc.y + cc.e; y += 2)
          data[offset++] = (byte) ((meta(x, y, z) & 15) | ((meta(x, y + 1, z) & 15) << 4));
    for (int x = cc.x; x < cc.x + cc.d; x++)
      for (int z = cc.z; z < cc.z + cc.f; z++)
        for (int y = cc.y; y < cc.y + cc.e; y += 2)
          data[offset++] = (byte) ((blockLight(x, y, z) & 15)
              | ((blockLight(x, y + 1, z) & 15) << 4));
    for (int x = cc.x; x < cc.x + cc.d; x++)
      for (int z = cc.z; z < cc.z + cc.f; z++)
        for (int y = cc.y; y < cc.y + cc.e; y += 2)
          data[offset++] = (byte) ((skyLight(x, y, z) & 15)
              | ((skyLight(x, y + 1, z) & 15) << 4));
    if (offset != data.length) throw new AssertionError("payload length " + offset);
    return data;
  }

  static String hexId(int id) {
    String text = Integer.toHexString(id & 255);
    return text.length() == 1 ? "0" + text : text;
  }

  static String sha256(byte[] data) {
    try {
      byte[] hash = MessageDigest.getInstance("SHA-256").digest(data);
      StringBuilder out = new StringBuilder(64);
      for (int i = 0; i < hash.length; i++) {
        int value = hash[i] & 255;
        out.append(Character.forDigit(value >>> 4, 16));
        out.append(Character.forDigit(value & 15, 16));
      }
      return out.toString();
    } catch (Exception error) {
      throw new AssertionError(error);
    }
  }

  static byte[] readAll(File file) throws IOException {
    InputStream in = new FileInputStream(file);
    try {
      ByteArrayOutputStream out = new ByteArrayOutputStream();
      byte[] buffer = new byte[8192];
      int count;
      while ((count = in.read(buffer)) >= 0) out.write(buffer, 0, count);
      return out.toByteArray();
    } finally {
      in.close();
    }
  }

  static void verifyGuards(File jarFile) throws Exception {
    File jar = jarFile.getCanonicalFile();
    if (!JAR_SHA.equals(sha256(readAll(jar)))) {
      throw new AssertionError("client JAR SHA-256 mismatch");
    }
    ZipFile zip = new ZipFile(jar);
    try {
      byte[] buffer = new byte[8192];
      for (int i = 0; i < GUARD_CLASSES.length; i++) {
        String name = GUARD_CLASSES[i];
        java.util.zip.ZipEntry entry = zip.getEntry(name + ".class");
        if (entry == null) throw new AssertionError("missing class entry " + name);
        InputStream in = zip.getInputStream(entry);
        ByteArrayOutputStream data = new ByteArrayOutputStream();
        int count;
        while ((count = in.read(buffer)) >= 0) data.write(buffer, 0, count);
        in.close();
        String expected = CLASS_HASHES.get(name);
        if (expected == null || !expected.equals(sha256(data.toByteArray()))) {
          throw new AssertionError("class SHA-256 mismatch for " + name);
        }
        Class<?> loaded = Class.forName(name, false, NetworkServerOracle.class.getClassLoader());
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

  /** Records the handler method and the runtime argument class. */
  static final class Recorder extends ti {
    final boolean serverbound;
    final List<String> records = Collections.synchronizedList(new ArrayList<String>());

    Recorder(boolean serverbound) {
      this.serverbound = serverbound;
    }

    @Override public boolean c() {
      return serverbound;
    }

    void hit(String declared, Object argument) {
      records.add("H\t" + declared + "\t"
          + (argument == null ? "-" : argument.getClass().getSimpleName()));
    }

    @Override public void a(String key, Object... args) {
      StringBuilder text = new StringBuilder("S\t").append(key).append('\t');
      if (args == null) {
        text.append('-');
      } else {
        for (int i = 0; i < args.length; i++) {
          if (i > 0) text.append('|');
          text.append(args[i]);
        }
      }
      records.add(text.toString());
    }

    @Override public void a(ef p) { hit("a(ef)", p); }
    @Override public void a(yr p) { hit("a(yr)", p); }
    @Override public void a(nz p) { hit("a(nz)", p); }
    @Override public void a(ig p) { hit("a(ig)", p); }
    @Override public void a(wu p) { hit("a(wu)", p); }
    @Override public void a(jv p) { hit("a(jv)", p); }
    @Override public void a(tv p) { hit("a(tv)", p); }
    @Override public void a(se p) { hit("a(se)", p); }
    @Override public void a(mf p) { hit("a(mf)", p); }
    @Override public void a(uh p) { hit("a(uh)", p); }
    @Override public void a(rg p) { hit("a(rg)", p); }
    @Override public void a(gx p) { hit("a(gx)", p); }
    @Override public void a(ho p) { hit("a(ho)", p); }
    @Override public void a(rv p) { hit("a(rv)", p); }
    @Override public void a(nd p) { hit("a(nd)", p); }
    @Override public void a(di p) { hit("a(di)", p); }
    @Override public void a(pe p) { hit("a(pe)", p); }
    @Override public void a(so p) { hit("a(so)", p); }
    @Override public void a(nm p) { hit("a(nm)", p); }
    @Override public void a(ts p) { hit("a(ts)", p); }
    @Override public void a(mp p) { hit("a(mp)", p); }
    @Override public void a(jm p) { hit("a(jm)", p); }
    @Override public void a(hg p) { hit("a(hg)", p); }
    @Override public void a(rc p) { hit("a(rc)", p); }
    @Override public void a(gj p) { hit("a(gj)", p); }
    @Override public void a(ux p) { hit("a(ux)", p); }
    @Override public void a(ns p) { hit("a(ns)", p); }
    @Override public void a(a p) { hit("a(a)", p); }
    @Override public void a(jf p) { hit("a(jf)", p); }
    @Override public void a(eu p) { hit("a(eu)", p); }
    @Override public void a(ox p) { hit("a(ox)", p); }
    @Override public void a(rm p) { hit("a(rm)", p); }
    @Override public void a(iw p) { hit("a(iw)", p); }
    @Override public void a(mn p) { hit("a(mn)", p); }
    @Override public void a(qs p) { hit("a(qs)", p); }
    @Override public void a(hq p) { hit("a(hq)", p); }
    @Override public void a(kb p) { hit("a(kb)", p); }
    @Override public void a(ui p) { hit("a(ui)", p); }
    @Override public void a(mv p) { hit("a(mv)", p); }
    @Override public void a(s p) { hit("a(s)", p); }
    @Override public void a(oj p) { hit("a(oj)", p); }
    @Override public void a(vt p) { hit("a(vt)", p); }
    @Override public void a(vw p) { hit("a(vw)", p); }
    @Override public void a(of p) { hit("a(of)", p); }
    @Override public void a(jz p) { hit("a(jz)", p); }
    @Override public void a(ql p) { hit("a(ql)", p); }
    @Override public void a(ca p) { hit("a(ca)", p); }
    @Override public void a(fa p) { hit("a(fa)", p); }
    @Override public void a(ai p) { hit("a(ai)", p); }
    @Override public void a(fn p) { hit("a(fn)", p); }
  }

  /** Declared handler for a packet class, pinned from the native ti methods. */
  static String expectedHandler(String cls) {
    if ("lz".equals(cls)) return "-";
    if ("af".equals(cls) || "vh".equals(cls) || "ev".equals(cls)) return "a(ig)";
    if ("sv".equals(cls) || "sb".equals(cls) || "pz".equals(cls)) return "a(uh)";
    return "a(" + cls + ")";
  }

  static ki newPacket(int id) throws Exception {
    ki packet = ki.a(id);
    if (packet == null) throw new AssertionError("no registered packet for id " + id);
    Field[] fields = packet.getClass().getFields();
    for (int i = 0; i < fields.length; i++) {
      Field field = fields[i];
      if (field.getType() == String.class && field.get(packet) == null) {
        field.set(packet, "");
      }
    }
    return packet;
  }

  static String runDispatch() throws Exception {
    Recorder recorder = new Recorder(false);
    StringBuilder body = new StringBuilder();
    Map<String, String[]> byClass = new TreeMap<String, String[]>();
    int count = 0;
    for (int id = 0; id < 256; id++) {
      ki packet = ki.a(id);
      if (packet == null) continue;
      count++;
      recorder.records.clear();
      packet.a(recorder);
      String handler = null;
      String argument = null;
      List<String> records = new ArrayList<String>(recorder.records);
      for (int i = 0; i < records.size(); i++) {
        String[] parts = records.get(i).split("\t", -1);
        if (!"H".equals(parts[0])) {
          throw new AssertionError("non-handler dispatch record for id " + id);
        }
        if (handler != null) throw new AssertionError("multiple handler calls for id " + id);
        handler = parts[1];
        argument = parts[2];
      }
      String cls = packet.getClass().getSimpleName();
      if (handler == null) { handler = "-"; argument = "-"; }
      if (!expectedHandler(cls).equals(handler)) {
        throw new AssertionError("handler mismatch for " + cls + ": " + handler);
      }
      if (!"-".equals(handler) && !cls.equals(argument)) {
        throw new AssertionError("runtime argument class mismatch for " + cls + ": " + argument);
      }
      byClass.put(cls, new String[]{handler, argument});
      body.append(hexId(id)).append('\t').append(cls).append('\t')
          .append(handler).append('\t').append(argument).append('\n');
    }
    if (count != 57) throw new AssertionError("registered packet count is not 57: " + count);
    String[] keepalive = byClass.get("lz");
    if (keepalive == null || !"-\t-".equals(keepalive[0] + "\t" + keepalive[1])) {
      throw new AssertionError("lz must not invoke a handler");
    }
    String[] families = {"af", "vh", "ev"};
    for (int i = 0; i < families.length; i++) {
      String[] row = byClass.get(families[i]);
      if (row == null || !"a(ig)".equals(row[0]) || !families[i].equals(row[1])) {
        throw new AssertionError(families[i] + " must dispatch a(ig) with its runtime class");
      }
    }
    String[] inheritUh = {"sv", "sb", "pz"};
    for (int i = 0; i < inheritUh.length; i++) {
      String[] row = byClass.get(inheritUh[i]);
      if (row == null || !"a(uh)".equals(row[0]) || !inheritUh[i].equals(row[1])) {
        throw new AssertionError(inheritUh[i] + " must dispatch a(uh)");
      }
    }
    return "#DISPATCH 1 " + JAR_SHA + "\nid\tclass\thandler\targ_class\n" + body;
  }

  static String runLoopback() throws Exception {
    final ServerSocket listener = new ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"));
    listener.setSoTimeout(5000);
    StringBuilder output = new StringBuilder();
    try {
      final Socket[] accepted = new Socket[1];
      Thread acceptor = new Thread(new Runnable() {
        public void run() {
          try {
            accepted[0] = listener.accept();
          } catch (IOException ignored) {
            // the main thread reports the timeout
          }
        }
      });
      acceptor.start();
      Socket clientSocket = new Socket();
      try {
        clientSocket.connect(new InetSocketAddress("127.0.0.1", listener.getLocalPort()), 5000);
        acceptor.join(5000);
        if (accepted[0] == null) throw new AssertionError("loopback accept timed out");
        Socket serverSocket = accepted[0];
        Recorder serverRecords = new Recorder(true);
        Recorder clientRecords = new Recorder(false);
        pf server = new pf(serverSocket, "Server", serverRecords);
        pf client = new pf(clientSocket, "Client", clientRecords);
        try {
          for (int i = 0; i < LOOPBACK_IDS.length; i++) {
            client.a(newPacket(LOOPBACK_IDS[i]));
          }
          client.a(newPacket(LOOPBACK_BAD_ID));
          Field tField = pf.class.getDeclaredField("t");
          tField.setAccessible(true);
          long deadline = System.currentTimeMillis() + LOOPBACK_TIMEOUT_MS;
          while (!Boolean.TRUE.equals(tField.get(server))) {
            if (System.currentTimeMillis() > deadline) {
              throw new AssertionError("loopback did not disconnect after hg");
            }
            Thread.sleep(5);
          }
          // One tick drains the 12 queued packets (100 per call) and then
          // reports the recorded disconnect reason to the handler.
          server.b();
          List<String> expected = new ArrayList<String>();
          StringBuilder ids = new StringBuilder();
          for (int i = 0; i < LOOPBACK_IDS.length; i++) {
            if (i > 0) ids.append(',');
            ids.append(hexId(LOOPBACK_IDS[i]));
            String cls = ki.a(LOOPBACK_IDS[i]).getClass().getSimpleName();
            if ("lz".equals(cls)) continue;
            expected.add("H\t" + expectedHandler(cls) + "\t" + cls);
          }
          expected.add("S\t" + DISCONNECT_KEY + "\t" + DISCONNECT_ARG);
          List<String> actual = new ArrayList<String>(serverRecords.records);
          if (!expected.equals(actual)) {
            throw new AssertionError("loopback records differ\nexpected=" + expected
                + "\nactual=" + actual);
          }
          output.append("#LOOPBACK 1 ").append(JAR_SHA).append('\n');
          output.append("seq\t").append(ids).append('\n');
          output.append("kind\tid\thandler\targ_class\n");
          for (int i = 0; i < LOOPBACK_IDS.length; i++) {
            String cls = ki.a(LOOPBACK_IDS[i]).getClass().getSimpleName();
            if ("lz".equals(cls)) continue;
            output.append("dispatch\t").append(hexId(LOOPBACK_IDS[i])).append('\t')
                .append(expectedHandler(cls)).append('\t').append(cls).append('\n');
          }
          output.append("disconnect\t").append(hexId(LOOPBACK_BAD_ID)).append('\t')
              .append(DISCONNECT_KEY).append('\t').append(DISCONNECT_ARG).append('\n');
        } finally {
          server.a();
          client.a();
          serverSocket.close();
          clientSocket.close();
        }
      } finally {
        clientSocket.close();
      }
    } finally {
      listener.close();
    }
    return output.toString();
  }

  static String runChunk() throws Exception {
    Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
    Field theUnsafe = unsafeClass.getDeclaredField("theUnsafe");
    theUnsafe.setAccessible(true);
    Object unsafe = theUnsafe.get(null);
    Method allocate = unsafeClass.getMethod("allocateInstance", Class.class);
    nb handler = (nb) allocate.invoke(unsafe, nb.class);
    mm world = new mm(handler, 0L, 0);
    Field worldField = nb.class.getDeclaredField("g");
    worldField.setAccessible(true);
    worldField.set(handler, world);
    Field hField = ef.class.getDeclaredField("h");
    hField.setAccessible(true);

    StringBuilder out = new StringBuilder();
    out.append("#CHUNK_APPLY 1 ").append(JAR_SHA).append('\n');
    out.append("case\tse\torigin\tdim\th\tpayload_sha256\tchunk\treadback\tpinned\n");
    for (int caseIndex = 0; caseIndex < CHUNK_CASES.length; caseIndex++) {
      ChunkCase cc = CHUNK_CASES[caseIndex];
      if (cc.se) world.a(cc.x >> 4, cc.z >> 4, true);
      byte[] data = payload(cc);
      ef packet = new ef();
      packet.a = cc.x;
      packet.b = (short) cc.y;
      packet.c = cc.z;
      packet.d = cc.d;
      packet.e = cc.e;
      packet.f = cc.f;
      packet.g = data;
      hField.setInt(packet, data.length);
      handler.a(packet);

      lm chunk = world.c(cc.x >> 4, cc.z >> 4);
      String chunkClass = chunk.getClass().getSimpleName();
      boolean retained = "lm".equals(chunkClass);
      int mismatches = 0;
      int lostDifferences = 0;
      for (int x = cc.x; x < cc.x + cc.d; x++) {
        for (int y = cc.y; y < cc.y + cc.e; y++) {
          for (int z = cc.z; z < cc.z + cc.f; z++) {
            int lx = x & 15;
            int lz = z & 15;
            int rb = chunk.a(lx, y, lz);
            int rm = chunk.b(lx, y, lz);
            int rbl = chunk.a(eb.b, lx, y, lz);
            int rsl = chunk.a(eb.a, lx, y, lz);
            int pb = block(x, y, z);
            int pm = meta(x, y, z);
            int pbl = blockLight(x, y, z);
            int psl = skyLight(x, y, z);
            int wantB = cc.se ? pb : 0;
            int wantM = cc.se ? pm : 0;
            int wantBl = cc.se ? pbl : 0;
            int wantSl = cc.se ? psl : 0;
            if (rb != wantB || rm != wantM || rbl != wantBl || rsl != wantSl) mismatches++;
            if (rb != pb || rm != pm || rbl != pbl || rsl != psl) lostDifferences++;
          }
        }
      }
      if (cc.se) {
        if (!retained) throw new AssertionError("se case lost its chunk: " + cc.name);
        if (mismatches != 0) {
          throw new AssertionError("readback mismatch in " + cc.name + ": " + mismatches);
        }
      } else {
        if (retained) throw new AssertionError("no-se case kept a real chunk: " + cc.name);
        if (mismatches != 0) {
          throw new AssertionError("dummy chunk kept data in " + cc.name + ": " + mismatches);
        }
        if (lostDifferences == 0) {
          throw new AssertionError("no-se case has no lost data to show: " + cc.name);
        }
      }
      StringBuilder pinned = new StringBuilder();
      for (int i = 0; i < cc.pinned.length; i++) {
        int[] point = cc.pinned[i];
        int lx = point[0] & 15;
        int lz = point[2] & 15;
        int rb = chunk.a(lx, point[1], lz);
        int rm = chunk.b(lx, point[1], lz);
        int rbl = chunk.a(eb.b, lx, point[1], lz);
        int rsl = chunk.a(eb.a, lx, point[1], lz);
        int wantB = cc.se ? block(point[0], point[1], point[2]) : 0;
        int wantM = cc.se ? meta(point[0], point[1], point[2]) : 0;
        int wantBl = cc.se ? blockLight(point[0], point[1], point[2]) : 0;
        int wantSl = cc.se ? skyLight(point[0], point[1], point[2]) : 0;
        if (rb != wantB || rm != wantM || rbl != wantBl || rsl != wantSl) {
          throw new AssertionError("pinned readback mismatch in " + cc.name);
        }
        if (i > 0) pinned.append(';');
        pinned.append(point[0]).append(',').append(point[1]).append(',').append(point[2])
            .append(':').append(rb).append(',').append(rm).append(',')
            .append(rbl).append(',').append(rsl);
      }
      out.append(cc.name).append('\t').append(cc.se ? '1' : '0').append('\t')
          .append(cc.x).append(',').append(cc.y).append(',').append(cc.z).append('\t')
          .append(cc.d).append(',').append(cc.e).append(',').append(cc.f).append('\t')
          .append(data.length).append('\t').append(sha256(data)).append('\t')
          .append(chunkClass).append('\t').append(cc.se ? "match" : "lost").append('\t')
          .append(pinned).append('\n');
    }
    return out.toString();
  }

  public static void main(String[] args) throws Exception {
    PrintStream realOut = System.out;
    PrintStream realErr = System.err;
    System.setOut(new PrintStream(new ByteArrayOutputStream()));
    System.setErr(new PrintStream(new ByteArrayOutputStream()));
    String output = null;
    String mode = null;
    try {
      if (args.length != 2) {
        throw new AssertionError("usage: NetworkServerOracle <dispatch|loopback|chunk> <jar>");
      }
      mode = args[0];
      verifyGuards(new File(args[1]));
      if ("dispatch".equals(mode)) output = runDispatch();
      else if ("loopback".equals(mode)) output = runLoopback();
      else if ("chunk".equals(mode)) output = runChunk();
      else throw new AssertionError("unknown mode " + mode);
    } catch (Throwable error) {
      System.setOut(realOut);
      System.setErr(realErr);
      error.printStackTrace();
      System.exit(1);
      return;
    }
    System.setOut(realOut);
    System.setErr(realErr);
    realOut.print(output);
    realOut.flush();
    if ("loopback".equals(mode)) System.exit(0);
  }
}
