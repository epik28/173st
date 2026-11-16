import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Complete native tall-grass block harvest, including chance and spawn draws. */
public final class TallGrassHarvestOracle {
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");
  out.println("metadata\tseed\tcount\titem\tdamage\tnext_long");
  LightUpdateOracle.W world=LightUpdateOracle.world();world.b=new ArrayList<>();
  for(int meta=0;meta<3;meta++)for(long sample=0;sample<128;sample++){
   long seed=sample*9973;world.b.clear();world.r=new Random(seed);uu.m[31].g(world,8,64,8,meta);
   if(world.b.size()>1)throw new AssertionError();int count=world.b.size();int item=-1,damage=0;
   if(count!=0){hl entity=(hl)world.b.get(0);item=entity.a.c;damage=entity.a.h();}
   out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%d\t%d%n",meta,seed,count,item,damage,world.r.nextLong());
  }
 }
}
