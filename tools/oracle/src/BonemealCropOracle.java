import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native dye-item use on isolated wheat, with injected world setter. */
public final class BonemealCropOracle {
 static final class W extends fd {
  int id,meta; List<String> events;
  W(){super((wt)null,"",(xa)null,0L);}
  public int a(int x,int y,int z){return id;}
  public void d(int x,int y,int z,int data){meta=data;events.add("set:"+data);}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");
  out.println("target\tage\tdye\tcount\tside\tremote\thandled\tage_after\tcount_after\tevents\tnext_long");
  for(int target:new int[]{1,59,60})for(int age=0;age<8;age++)for(int dye:new int[]{0,14,15})for(int count:new int[]{1,4})for(int side=0;side<6;side++)for(boolean remote:new boolean[]{false,true}){
   W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.id=target;w.meta=age;w.B=remote;w.r=new Random(42);w.events=new ArrayList<>();iz stack=new iz(351,count,dye);
   boolean handled=gm.aU.a(stack,null,w,8,64,8,side);
   out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%d\t%b\t%b\t%d\t%d\t%s\t%d%n",target,age,dye,count,side,remote,handled,w.meta,stack.a,w.events.isEmpty()?"-":String.join(",",w.events),w.r.nextLong());
  }
 }
}
