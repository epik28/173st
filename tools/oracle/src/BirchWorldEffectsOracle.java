import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native birch sapling callback against loaded lm chunks and real fd setters. */
public final class BirchWorldEffectsOracle {
 public static void main(String[] args)throws Exception {
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");
  var w=LightUpdateOracle.world();LightUpdateOracle.obj(w,fd.class,"F",new HashSet<>());LightUpdateOracle.obj(w,fd.class,"E",new TreeSet<>());w.r=new Random(42);
  w.a(8,63,8,2,0);w.a(8,64,8,6,10);LightUpdateOracle.settle(w,8,64,8);
  Random rng=new Random(0);((he)uu.m[6]).c(w,8,64,8,rng);
  int passes=0;while(w.j())if(++passes>10000)throw new IOException("light queue did not settle");
  out.println("# scenario=seed0_8_64_8 chunks=-1..1 default=air soil=grass tree=birch light=settled");
  out.println("# next_long="+rng.nextLong()+" drain_passes="+passes);
  out.println("x\ty\tz\tid\tmetadata\tsky_light\tblock_light");
  for(int y=62;y<76;y++)for(int x=5;x<12;x++)for(int z=5;z<12;z++)out.println(x+"\t"+y+"\t"+z+"\t"+w.a(x,y,z)+"\t"+w.e(x,y,z)+"\t"+LightUpdateOracle.sky(w.c(0,0),x,y,z)+"\t"+LightUpdateOracle.block(w.c(0,0),x,y,z));
 }
}
