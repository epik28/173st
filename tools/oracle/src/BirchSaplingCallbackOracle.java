import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Capture actual he.c sapling-to-birch world API requests, without world side effects. */
public final class BirchSaplingCallbackOracle {
  static final class World extends fd {
    Map<String,Integer> blocks, metadata;
    List<String> writes;
    int baseY, scene;
    World(){super((wt)null,"unused",0L);}
    String key(int x,int y,int z){return x+","+y+","+z;}
    @Override public int a(int x,int y,int z){
      Integer value=blocks.get(key(x,y,z));if(value!=null)return value;
      if(x==0&&y==baseY-1&&z==0)return scene==3?1:2;
      if(scene==1&&x==1&&y==baseY+3&&z==0)return 1;
      if(scene==2&&x==1&&y==baseY+3&&z==0)return 18;
      return 0;
    }
    @Override public int e(int x,int y,int z){return metadata.getOrDefault(key(x,y,z),0);}
    boolean write(String method,int x,int y,int z,int id,int data){
      blocks.put(key(x,y,z),id);metadata.put(key(x,y,z),data);
      writes.add(method+","+x+","+y+","+z+","+id+","+data);return true;
    }
    @Override public boolean c(int x,int y,int z,int id){return write("c",x,y,z,id,0);}
    @Override public boolean a(int x,int y,int z,int id,int data){return write("a",x,y,z,id,data);}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1||!PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");World w=(World)PlacementOracle.alloc(World.class);he sapling=(he)uu.m[6];System.setOut(out);
    System.out.println("seed\ty\tscene\tmetadata\tnext_long\tfinal_id\tfinal_metadata\twrites");
    for(int seed=0;seed<8;seed++)for(int y:new int[]{64,122,127})for(int scene=0;scene<4;scene++)for(int meta:new int[]{2,10}){
      w.blocks=new HashMap<>();w.metadata=new HashMap<>();w.writes=new ArrayList<>();w.baseY=y;w.scene=scene;
      w.blocks.put(w.key(0,y,0),6);w.metadata.put(w.key(0,y,0),meta);
      Random rng=new Random(seed);sapling.c(w,0,y,0,rng);long next=rng.nextLong();
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%s%n",seed,y,scene,meta,next,w.a(0,y,0),w.e(0,y,0),String.join(";",w.writes));
    }
  }
}
