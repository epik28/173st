import java.io.*;
import java.nio.file.*;
import java.util.*;

/** Native falling entity and actual native sn movement against a full-block floor. */
public final class FallingMotionWorldOracle {
 static class W extends fd {
  Map<Integer,Integer> blocks; List<String> events;
  W(){super((wt)null,"",(xa)null,0L);}
  public boolean a(int x1,int y1,int z1,int x2,int y2,int z2){return false;}
  public List a(sn entity,eq area){return List.of(eq.b(0,62,0,1,63,1));}
  public int a(int x,int y,int z){return x==0&&z==0?blocks.getOrDefault(y,0):0;}
  public boolean f(int x,int y,int z,int id){events.add("set:"+y+":"+id);blocks.put(y,id);return true;}
  public boolean a(int id,int x,int y,int z,boolean ignore,int side){events.add("canPlace:"+y);return true;}
 }
 public static void main(String[] args)throws Exception{
  Path jar=Path.of(args[0]).toRealPath();
  if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong JAR");
  for(Class<?> c:new Class<?>[]{fd.class,ju.class,sn.class,eq.class})
    if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("class outside pinned JAR");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
  try {
   out.println("id\tsource_y\ttick\ty_bits\tvy_bits\ton_ground\tdead\tevents");
   for(int id:new int[]{12,13})for(int source:new int[]{63,64,66}){
    W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.events=new ArrayList<>();w.blocks=new HashMap<>();w.blocks.put(62,1);w.blocks.put(source,id);
    ju e=new ju(w,0.5,source+0.5,0.5,id);
    for(int t=1;t<=101;t++){
     w.events.clear();e.w_();
     out.printf(Locale.ROOT,"%d\t%d\t%d\t%016x\t%016x\t%b\t%b\t%s%n",id,source,t,Double.doubleToRawLongBits(e.aN),Double.doubleToRawLongBits(e.aQ),e.aX,e.be,w.events.isEmpty()?"-":String.join(",",w.events));
     if(e.be)break;
    }
    if(!e.be)throw new IOException("fall did not end");
   }
  } finally {System.setOut(out);}
 }
}
