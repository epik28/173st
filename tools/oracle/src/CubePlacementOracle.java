import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Disposable native placement sweep for candidate full-block ItemBlocks. */
public final class CubePlacementOracle {
  static final int[] IDS={20,24,41,42,45,48,49,56,57,80,82,87,88,89};
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    String hash=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!hash.equals(PlacementVariantOracle.JAR_SHA) || !jar.equals(Path.of(uu.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath())) throw new IllegalArgumentException("wrong pinned client");
    var previous=System.out; System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm");
    var rows=new ArrayList<String>();
    for(int id:IDS) for(int side=0;side<6;side++) rows.add(PlacementVariantOracle.capture("block_"+id+"_side_"+side,id,0,side));
    System.setOut(previous);
    System.out.println("#FULL_BLOCK_PLACE_NATIVE\t1\t"+hash);
    System.out.println("#case\titem_id\titem_damage\tside\taction\ttarget_after\tadjacent_after\tcount_before\tcount_after\tdamage_before\tdamage_after");
    rows.forEach(System.out::println);
    for (int id : IDS) System.out.println("#max_stack\t"+id+"\t"+new iz(id,1,0).c());
  }
}
