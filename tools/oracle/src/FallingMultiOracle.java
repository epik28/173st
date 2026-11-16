import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native multi-tick falling sand with sn's real AABB collision resolver. */
public final class FallingMultiOracle {
 static final class W extends fd {
  Map<Integer,Integer> blocks;
  W(){super((wt)null,"",(xa)null,0L);}
  public List a(sn e,eq box){List<eq> cubes=new ArrayList<>();for(var entry:blocks.entrySet())if(entry.getValue()!=0)cubes.add(eq.b(8,entry.getKey(),8,9,entry.getKey()+1,9));return cubes;}
  public int a(int x,int y,int z){return x==8&&z==8?blocks.getOrDefault(y,0):0;}
  public boolean f(int x,int y,int z,int id){if(x==8&&z==8)blocks.put(y,id);return true;}
  public boolean a(int id,int x,int y,int z,boolean ignore,int side){return a(x,y,z)==0;}
  public boolean a(int x0,int y0,int z0,int x1,int y1,int z1){return false;}
  public boolean c(eq box){return false;}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");
  out.println("scenario\ttick\tinitial_y\tposition_y_bits\tvelocity_y_bits\ton_ground\tdead\tblock64\tblock66\tage");
  for(boolean floor:new boolean[]{true,false}){
   W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.blocks=new HashMap<>();w.blocks.put(66,12);if(floor)w.blocks.put(63,1);
   ju e=new ju(w,8.5,66.5,8.5,12);
   for(int t=1;t<=25&&!e.be;t++){
    e.w_();out.printf(Locale.ROOT,"%s\t%d\t66.5\t%016x\t%016x\t%b\t%b\t%d\t%d\t%d%n",floor?"floor":"air",t,Double.doubleToRawLongBits(e.aN),Double.doubleToRawLongBits(e.aQ),e.aX,e.be,w.a(8,64,8),w.a(8,66,8),e.b);
   }
  }
 }
}
