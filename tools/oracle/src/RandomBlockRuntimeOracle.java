import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Sequential native block callbacks sharing one java.util.Random. */
public final class RandomBlockRuntimeOracle {
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");System.setOut(out);
    System.out.println("seed\tgrass_change\tgrass_x\tgrass_y\tgrass_z\tmoisture\tfarmland_id\tcane_age\tcane_placed\tnext_rng");
    for(int seed=0;seed<128;seed++){
      Random calc=new Random(seed);int x=calc.nextInt(3)-1,y=10+calc.nextInt(5)-3,z=calc.nextInt(3)-1;
      GrassTickOracle.World g=(GrassTickOracle.World)PlacementOracle.alloc(GrassTickOracle.World.class);g.blocks=new HashMap<>();g.put(0,10,0,2);g.put(0,11,0,0);if(!g.blocks.containsKey(GrassTickOracle.World.key(x,y,z)))g.put(x,y,z,3);if(!g.blocks.containsKey(GrassTickOracle.World.key(x,y+1,z)))g.put(x,y+1,z,0);g.sourceLight=15;g.targetLight=15;
      FarmlandTickOracle.World f=(FarmlandTickOracle.World)PlacementOracle.alloc(FarmlandTickOracle.World.class);f.moisture=2;f.id=60;
      ColumnGrowthOracle.World c=(ColumnGrowthOracle.World)PlacementOracle.alloc(ColumnGrowthOracle.World.class);c.block=83;c.height=2;c.age=15;c.air=true;c.succeed=true;
      Random random=new Random(seed);uu.m[2].a(g,0,10,0,random);uu.m[60].a(f,0,10,0,random);uu.m[83].a(c,0,10,0,random);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d%n",seed,g.edited,g.ex,g.ey,g.ez,f.moisture,f.id,c.age,c.placed,random.nextInt());
    }
  }
}
