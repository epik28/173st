import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Drive the actual native World.n() with one synthetic active chunk. */
public final class RandomChunkTickOracle {
  static final class World extends fd {
    lm chunk;
    World(){super((wt)null,"unused",0L);}
    @Override public lm c(int x,int z){return chunk;}
    void run(){n();}
    void state(int n){g=n;}
    int state(){return g;}
  }
  static final class Probe extends uu {
    static List<String> calls;
    Probe(int id){super(id,ln.a);b(true);}
    @Override public void a(fd w,int x,int y,int z,Random random){calls.add(x+"\t"+y+"\t"+z);}
  }
  static final class Nonzero extends Random { @Override public int nextInt(int n){return n>1?1:0;} }
  static final class FixedSet extends AbstractSet<yy> {
    final yy value; FixedSet(int x,int z){value=new yy(x,z);}
    @Override public Iterator<yy> iterator(){return List.of(value).iterator();}
    @Override public int size(){return 1;}
    @Override public void clear(){}
    @Override public boolean add(yy y){return false;}
  }
  public static void main(String[] args)throws Exception{
    if((args.length!=1 && args.length!=2) || (args.length==2 && !args[1].equals("--cave")) || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR or arguments");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");new Probe(200);System.setOut(out);
    Field active=fd.class.getDeclaredField("P"), cave=fd.class.getDeclaredField("Q");active.setAccessible(true);cave.setAccessible(true);
    System.out.println("state_before\tchunk_x\tchunk_z\tindex\tx\ty\tz\tstate_after");
    for(int state:new int[]{0,1,-1,123456789,Integer.MIN_VALUE,Integer.MAX_VALUE})for(int[] pos:new int[][]{{0,0},{-2,3}}){
      World world=(World)PlacementOracle.alloc(World.class); world.d=new ArrayList<>(); world.r=new Nonzero(); world.state(state);
      active.set(world,new FixedSet(pos[0],pos[1]));cave.setInt(world,args.length==2?0:2);
      byte[] bytes=new byte[32768];Arrays.fill(bytes,(byte)200);world.chunk=new lm(world,bytes,pos[0],pos[1]);Probe.calls=new ArrayList<>();
      world.run(); if(Probe.calls.size()!=80)throw new AssertionError("expected 80 ticks, got "+Probe.calls.size());
      for(int i=0;i<80;i++)System.out.printf("%d\t%d\t%d\t%d\t%s\t%d%n",state,pos[0],pos[1],i,Probe.calls.get(i),world.state());
    }
  }
}
