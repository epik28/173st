import java.io.*;
import java.nio.file.*;

/** Native NBT reader verification for synthetic transaction output. */
public final class SaveTransactionVerify {
  static void require(boolean ok, String message) { if (!ok) throw new AssertionError(message); }
  static nu read(Path p) throws Exception {
    try (DataInputStream stream = new DataInputStream(Files.newInputStream(p))) {
      ij root = ij.b(stream);
      require(root instanceof nu, "compound root " + p);
      require(stream.read() == -1, "trailing bytes " + p);
      return (nu)root;
    }
  }
  public static void main(String[] args) throws Exception {
    Path payload = Path.of(args[0]);
    for (String[] row : new String[][] {{"a", "-1", "1"}, {"b", "-2", "1"}, {"c", "32", "-1"}}) {
      nu level = read(payload.resolve(row[0] + ".nbt")).k("Level");
      require(level.e("xPos") == Integer.parseInt(row[1]) && level.e("zPos") == Integer.parseInt(row[2]), "coords");
      byte[] blocks = level.j("Blocks");
      require(blocks.length == 32768 && blocks[(3 << 11) | (4 << 7) | 10] == 3, "edited block");
      require(level.j("HeightMap")[(4 << 4) | 3] == 11, "height");
      require(level.f("Custom") == 123456, "unknown chunk tag");
      require(level.l("Entities").c() == 0 && level.l("TileEntities").c() == 0, "entity lists");
    }
    nu data = read(Path.of(args[1])).k("Data");
    require(data.e("CustomLevel") == 9876, "level unknown tag");
    nu player = data.k("Player");
    sp pos = player.l("Pos");
    require(pos.c() == 3 && ((sz)pos.a(0)).a == -0.1 && ((sz)pos.a(1)).a == 65.0 && ((sz)pos.a(2)).a == 16.1, "player position");
    require(player.d("Health") == 17 && player.d("Air") == 321 && player.d("Fire") == -80, "player health/air/fire");
    sp inv = player.l("Inventory");
    require(inv.c() == 2, "player inventory count");
    nu first=(nu)inv.a(0), second=(nu)inv.a(1);
    require(first.c("Slot") == 0 && first.d("id") == 1 && first.c("Count") == 5 && first.d("Damage") == 0, "first item");
    require(second.c("Slot") == 35 && second.d("id") == 17 && second.c("Count") == 2 && second.d("Damage") == 3, "second item");
    System.out.println("PASS: native NBT parsed three edited chunks and player state");
  }
}
