import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native ju + sn collision against an explicit synthetic stone cube. */
public final class FallingCollisionOracle {
 static final class W extends fd {
  boolean floor; int source;
  W(){super((wt)null,"",(xa)null,0L);}
  public List a(sn entity,eq box){return floor?List.of(eq.b(8,63,8,9,64,9)):List.of();}
  public int a(int x,int y,int z){return x==8&&z==8&&y==63&&floor?1:x==8&&z==8&&y==64?source:0;}
  public boolean f(int x,int y,int z,int id){if(x==8&&z==8&&y==64)source=id;return true;}
  public boolean a(int id,int x,int y,int z,boolean ignore,int side){return true;}
  public boolean a(int x0,int y0,int z0,int x1,int y1,int z1){return false;}
  public boolean c(eq box){return false;}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
  Class.forName("uu");out.println("floor\tinitial_y\tinitial_vy\tposition_y_bits\tvelocity_y_bits\ton_ground\tdead\tblock_at_64\tage");
  for(boolean floor:new boolean[]{false,true})for(double y:new double[]{64.5,64.49,65.5})for(double vy:new double[]{0.0,-0.5}){
   W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.floor=floor;w.source=12;
   ju e=new ju(w,8.5,y,8.5,12);e.aQ=vy;e.w_();
   out.printf(Locale.ROOT,"%b\t%s\t%s\t%016x\t%016x\t%b\t%b\t%d\t%d%n",floor,y,vy,Double.doubleToRawLongBits(e.aN),Double.doubleToRawLongBits(e.aQ),e.aX,e.be,w.source,e.b);
  }
 }
}
