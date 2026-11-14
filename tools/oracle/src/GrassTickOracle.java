import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Native grass random tick, including the following world RNG value. */
public final class GrassTickOracle {
  static final class World extends fd {
    Map<String,Integer> blocks=new HashMap<>(); int sourceLight,targetLight,tx,ty,tz,edited,ex,ey,ez;
    World(){super((wt)null,"unused",0L);}
    static String key(int x,int y,int z){return x+","+y+","+z;}
    void put(int x,int y,int z,int id){blocks.put(key(x,y,z),id);}
    @Override public int a(int x,int y,int z){return blocks.getOrDefault(key(x,y,z),0);}
    @Override public int n(int x,int y,int z){return x==0 && y==11 && z==0 ? sourceLight : targetLight;}
    @Override public boolean f(int x,int y,int z,int id){edited=id;ex=x;ey=y;ez=z;return true;}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");uu grass=uu.m[2];System.setOut(out);
    World w=(World)PlacementOracle.alloc(World.class);w.blocks=new HashMap<>();
    System.out.println("seed\tsource_light\ttarget_light\tsource_above\ttarget_block\ttarget_above\ttx\tty\ttz\tchanged\tex\tey\tez\tnext_rng");
    for(int seed:new int[]{0,1,2,3,99,12345})for(int sl:new int[]{0,3,4,8,9,15})for(int above:new int[]{0,1})for(int tl:new int[]{3,4,15})for(int dirt:new int[]{0,1})for(int ta:new int[]{0,1}){
      Random coord=new Random(seed);int tx=coord.nextInt(3)-1,ty=10+coord.nextInt(5)-3,tz=coord.nextInt(3)-1;
      w.blocks.clear();w.put(0,10,0,2);w.put(0,11,0,above);String target=World.key(tx,ty,tz),top=World.key(tx,ty+1,tz);
      if(!w.blocks.containsKey(target))w.put(tx,ty,tz,dirt!=0?3:0);
      if(!w.blocks.containsKey(top))w.put(tx,ty+1,tz,ta);
      w.tx=tx;w.ty=ty;w.tz=tz;w.sourceLight=sl;w.targetLight=tl;w.edited=0;w.ex=0;w.ey=0;w.ez=0;Random random=new Random(seed);
      grass.a(w,0,10,0,random);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d%n",seed,sl,tl,w.a(0,11,0),w.a(tx,ty,tz),w.a(tx,ty+1,tz),tx,ty,tz,w.edited,w.ex,w.ey,w.ez,random.nextInt());
    }
  }
}
