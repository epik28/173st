import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/** Native world random-tick dispatch through mixed active/inert block IDs. */
public final class RandomTickDispatchOracle {
  static final class World extends fd {
    lm chunk;
    World(){super((wt)null,"unused",0L);}
    @Override public lm c(int x,int z){return chunk;}
    void run(){n();} void state(int s){g=s;} int state(){return g;}
  }
  static final class TickBlock extends uu {
    static ArrayList<String> calls;
    TickBlock(int id,boolean active){super(id,ln.a);b(active);}
    @Override public void a(fd w,int x,int y,int z,Random r){calls.add(x+"\t"+y+"\t"+z+"\t"+r.nextInt(37));}
  }
  static final class RandomControl extends Random {
    int count;
    @Override public int nextInt(int n){if(n==37)return (count++ * 7)%37; return 1;}
  }
  static final class FixedSet extends AbstractSet<yy> {
    final yy value=new yy(-2,3);
    @Override public Iterator<yy> iterator(){return List.of(value).iterator();}
    @Override public int size(){return 1;}
    @Override public void clear(){} @Override public boolean add(yy y){return false;}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");new TickBlock(200,true);new TickBlock(201,false);System.setOut(out);
    java.lang.reflect.Field active=fd.class.getDeclaredField("P"),cave=fd.class.getDeclaredField("Q");active.setAccessible(true);cave.setAccessible(true);
    System.out.println("state_before\tindex\tx\ty\tz\trandom_value\tstate_after\tdraws");
    for(int state:new int[]{0,1,-1,123456789,Integer.MIN_VALUE,Integer.MAX_VALUE}){
      World w=(World)PlacementOracle.alloc(World.class);w.d=new ArrayList<>();RandomControl r=new RandomControl();w.r=r;w.state(state);active.set(w,new FixedSet());cave.setInt(w,2);
      byte[] bytes=new byte[32768];for(int x=0;x<16;x++)for(int z=0;z<16;z++)for(int y=0;y<128;y++)bytes[(x<<11)|(z<<7)|y]=(byte)((x%3==0)?200:((x%3==1)?201:0));
      w.chunk=new lm(w,bytes,-2,3);TickBlock.calls=new ArrayList<>();w.run();
      for(int i=0;i<TickBlock.calls.size();i++)System.out.printf("%d\t%d\t%s\t%d\t%d%n",state,i,TickBlock.calls.get(i),w.state(),r.count);
    }
  }
}
