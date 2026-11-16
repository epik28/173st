import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Full native Block.dropBlockAsItem harvest with synthetic world and seed. */
public final class GenericHarvestOracle {
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");
  out.println("block\tmetadata\tseed\tdrops\tnext_long");
  LightUpdateOracle.W world=LightUpdateOracle.world();world.b=new ArrayList<>();
  for(int id:new int[]{1,2,3,4,5,6,12,13,14,15,16,17,18,31,35,50,56,58,60,82})for(int meta:new int[]{0,1,2,3})for(long sample=0;sample<32;sample++){
   long seed=sample*9973;world.b.clear();world.r=new Random(seed);uu.m[id].g(world,8,64,8,meta);
   List<String> drops=new ArrayList<>();for(Object o:world.b){hl entity=(hl)o;drops.add(entity.a.c+":"+entity.a.a+":"+entity.a.h());}
   out.printf(Locale.ROOT,"%d\t%d\t%d\t%s\t%d%n",id,meta,seed,drops.isEmpty()?"-":String.join(",",drops),world.r.nextLong());
  }
 }
}
