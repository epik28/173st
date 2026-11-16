import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native item-block placement for raw iron and gold ore. */
public final class OrePlacementOracle {
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    String hash=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!hash.equals(PlacementVariantOracle.JAR_SHA) || !jar.equals(Path.of(uu.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath())) throw new IllegalArgumentException("wrong pinned client");
    var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");Class.forName("gm");
    var rows=new ArrayList<String>();
    for(int id:new int[]{14,15}) for(int side=0;side<6;side++) rows.add(PlacementVariantOracle.capture("ore_"+id+"_"+side,id,0,side));
    System.setOut(out);
    System.out.println("#ORE_PLACE_NATIVE\t1\t"+hash);
    System.out.println("#case\titem_id\titem_damage\tside\taction\ttarget_after\tadjacent_after\tcount_before\tcount_after\tdamage_before\tdamage_after");
    rows.forEach(System.out::println);
  }
}
