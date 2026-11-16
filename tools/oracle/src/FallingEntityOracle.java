import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native ju.w_ callback with injected movement collision and synthetic world. */
public final class FallingEntityOracle {
 static final class W extends fd {
  int current, below; boolean place, set; List<String> events;
  W(){super((wt)null,"",(xa)null,0L);}
  public int a(int x,int y,int z){return y<0?below:y==63?below:current;}
  public boolean f(int x,int y,int z,int id){events.add("set:"+id); return set;}
  public boolean a(int id,int x,int y,int z,boolean ignore,int side){events.add("canPlace"); return place;}
 }
 static final class E extends ju {
  boolean ground;
  E(fd w){super(w);}
  public void b(double dx,double dy,double dz){aM+=dx;aN+=dy;aO+=dz;aX=ground;if(ground)aQ=0;}
  public hl b(int id,int count){((W)aI).events.add("drop:"+id+":"+count);return null;}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
  Class.forName("uu");out.println("id\tage\tground\tcurrent\tbelow\tplace\tset\tremote\tvy_before\tvy_after_bits\tage_after\tdead\tevents");
  for(int id:new int[]{0,12,13})for(int age:new int[]{0,100})for(boolean ground:new boolean[]{false,true})for(int current:new int[]{0,12})for(int below:new int[]{0,1})for(boolean place:new boolean[]{false,true})for(boolean set:new boolean[]{false,true})for(boolean remote:new boolean[]{false,true}){
    W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.events=new ArrayList<>();w.current=current;w.below=below;w.place=place;w.set=set;w.B=remote;
    E e=(E)LightUpdateOracle.U.allocateInstance(E.class); e.aI=w;e.a=id;e.b=age;e.aM=0.5;e.aN=64.5;e.aO=0.5;e.aQ=0;e.ground=ground;e.w_();
    out.printf(Locale.ROOT,"%d\t%d\t%b\t%d\t%d\t%b\t%b\t%b\t0\t%016x\t%d\t%b\t%s%n",id,age,ground,current,below,place,set,remote,Double.doubleToRawLongBits(e.aQ),e.b,e.be,w.events.isEmpty()?"-":String.join(",",w.events));
  }
 }
}
