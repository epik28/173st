import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Active-chunk HashSet order on the current JVM; hashCode is from original yy. */
public final class ActiveChunkSetOracle {
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    int[][][] phases={{{0,0}},{{-20,19},{-10,20}},{{12,-30}},{{32767,-32768},{32768,32767}}, {}, {{-1,-1},{-1,-1}}};
    Set<yy> active=new HashSet<>();
    System.out.println("phase\tindex\tx\tz");
    for(int phase=0;phase<phases.length;phase++){
      active.clear();
      for(int[] player:phases[phase])for(int dx=-9;dx<=9;dx++)for(int dz=-9;dz<=9;dz++)active.add(new yy(player[0]+dx,player[1]+dz));
      int i=0;for(yy chunk:active)System.out.printf("%d\t%d\t%d\t%d%n",phase,i++,chunk.a,chunk.b);
    }
  }
}
