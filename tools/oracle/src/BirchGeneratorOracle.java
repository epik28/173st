import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Execute Beta birch worldgen in a synthetic world; record ordered writes and RNG. */
public final class BirchGeneratorOracle {
  static final class World extends fd {
    Map<String,Integer> blocks;
    List<String> writes;
    int soil, baseY, scene;
    World(){super((wt)null,"unused",0L);}
    String key(int x,int y,int z){return x+","+y+","+z;}
    @Override public int a(int x,int y,int z){
      Integer value=blocks.get(key(x,y,z));if(value!=null)return value;
      if(x==0&&y==baseY-1&&z==0)return soil;
      if(scene==1&&x==1&&y==baseY+3&&z==0)return 1;
      if(scene==2&&x==1&&y==baseY+3&&z==0)return 18;
      return 0;
    }
    boolean write(int x,int y,int z,int id,int data){
      blocks.put(key(x,y,z),id);writes.add(x+","+y+","+z+","+id+","+data);return true;
    }
    @Override public boolean c(int x,int y,int z,int id){return write(x,y,z,id,0);}
    @Override public boolean a(int x,int y,int z,int id,int data){return write(x,y,z,id,data);}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1||!PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");World w=(World)PlacementOracle.alloc(World.class);k generator=new k();System.setOut(out);
    System.out.println("seed\ty\tscene\tsuccess\tnext_long\twrites");
    for(int seed=0;seed<32;seed++)for(int y:new int[]{64,0,122})for(int scene=0;scene<4;scene++){
      w.blocks=new HashMap<>();w.writes=new ArrayList<>();w.baseY=y;w.scene=scene;w.soil=scene==3?1:2;
      Random rng=new Random(seed);boolean ok=generator.a(w,rng,0,y,0);long next=rng.nextLong();
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%s%n",seed,y,scene,ok?1:0,next,String.join(";",w.writes));
    }
  }
}
