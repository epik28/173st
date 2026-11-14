import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Native leaf support propagation, with drops suppressed and all chunks loaded. */
public final class LeafDecayOracle {
  static final class World extends fd {
    Map<String,Integer> blocks=new HashMap<>(); int meta, changed, removed;
    World(){super((wt)null,"unused",0L);}
    static String key(int x,int y,int z){return x+","+y+","+z;}
    void put(int x,int y,int z,int id){blocks.put(key(x,y,z),id);}
    @Override public int a(int x,int y,int z){return blocks.getOrDefault(key(x,y,z),0);}
    @Override public boolean a(int x0,int y0,int z0,int x1,int y1,int z1){return true;}
    @Override public int e(int x,int y,int z){return meta;}
    @Override public boolean e(int x,int y,int z,int m){meta=m;changed++;return true;}
    @Override public boolean f(int x,int y,int z,int id){removed++;return true;}
  }
  static final class Leaves extends bk {
    Leaves(){super(200,52);}
    @Override public void a(fd w,int x,int y,int z,int meta,float chance){}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");Leaves leaf=new Leaves();System.setOut(out);
    World w=(World)PlacementOracle.alloc(World.class);w.blocks=new HashMap<>();
    System.out.println("pattern\tmeta\tmeta_after\tchanged\tremoved");
    for(int pattern=0;pattern<10;pattern++)for(int meta=0;meta<16;meta++){
      w.blocks.clear();w.meta=meta;w.changed=0;w.removed=0;w.put(0,0,0,18);
      if(pattern>=1 && pattern<=5){for(int i=1;i<pattern;i++)w.put(i,0,0,18);w.put(pattern,0,0,17);}
      if(pattern==6){w.put(1,0,0,17);w.put(0,1,0,1);}
      if(pattern==7){w.put(1,0,0,18);w.put(1,1,0,17);}
      if(pattern==8){w.put(1,1,0,17);}
      if(pattern==9){w.put(1,0,0,18);w.put(2,0,0,1);w.put(3,0,0,17);}
      leaf.a(w,0,0,0,new Random(1));System.out.printf("%d\t%d\t%d\t%d\t%d%n",pattern,meta,w.meta,w.changed,w.removed);
    }
  }
}
