import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Random;

/** Native sapling tick up to the tree generator call, intercepted by a subclass. */
public final class SaplingTickOracle {
  static final class Sapling extends he {
    boolean treeRequested;
    Sapling(){super(250,15);}
    @Override public void c(fd w,int x,int y,int z,Random r){treeRequested=true;}
  }
  static final class World extends fd {
    int metadata,lightAbove;
    World(){super((wt)null,"unused",0L);}
    @Override public int a(int x,int y,int z){return y==9 ? 3 : 6;}
    @Override public int e(int x,int y,int z){return metadata;}
    @Override public int m(int x,int y,int z){return 15;}
    @Override public int n(int x,int y,int z){return lightAbove;}
    @Override public void d(int x,int y,int z,int value){metadata=value;}
  }
  static final class Controlled extends Random {
    int result,bound=-1;
    @Override public int nextInt(int b){bound=b;return result;}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");Sapling s=(Sapling)PlacementOracle.alloc(Sapling.class); World w=(World)PlacementOracle.alloc(World.class);
    System.setOut(out);
    System.out.println("remote\tmetadata\tlight_above\trandom_result\trng_bound\tmetadata_after\ttree_requested");
    for(int remote=0;remote<2;remote++)for(int metadata=0;metadata<16;metadata++)for(int light:new int[]{0,8,9,15})for(int result:new int[]{0,1,29}){
      w.B=remote!=0;w.metadata=metadata;w.lightAbove=light;s.treeRequested=false;Controlled r=new Controlled();r.result=result;
      s.a(w,0,10,0,r);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d%n",remote,metadata,light,result,r.bound,w.metadata,s.treeRequested?1:0);
    }
  }
}
