import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native farmland neighbor callback with isolated material above. */
public final class FarmlandCoverOracle {
 static final class W extends fd {
  int above;boolean setCalled;
  W(){super((wt)null,"",(xa)null,0L);}
  public ln f(int x,int y,int z){return above==0?ln.a:uu.m[above].bA;}
  public boolean f(int x,int y,int z,int id){if(id!=3||x!=0||y!=64||z!=0)throw new AssertionError();setCalled=true;return true;}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");out.println("above_id\tneighbor_id\tremote\tturns_to_dirt");
  for(int id=0;id<256;id++)if(id==0||uu.m[id]!=null)for(int neighbor:new int[]{0,1,59})for(boolean remote:new boolean[]{false,true}){
   W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.above=id;w.B=remote;
   ((vl)uu.m[60]).b(w,0,64,0,neighbor);
   out.printf(Locale.ROOT,"%d\t%d\t%b\t%b%n",id,neighbor,remote,w.setCalled);
  }
 }
}
