import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native Beta tall-grass drop callbacks and subsequent RNG state. */
public final class TallGrassDropOracle {
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");
  out.println("metadata\tseed\tcount\titem\tdamage\tnext_long");
  var damage=uu.class.getDeclaredMethod("b_",int.class);damage.setAccessible(true);
  for(int meta=0;meta<16;meta++)for(long sample=0;sample<128;sample++){
    long seed=sample*9973;
    Random rng=new Random(seed);uu block=uu.m[31];int count=block.a(rng),item=block.a(meta,rng),data=(int)damage.invoke(block,meta);
    out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%d\t%d%n",meta,seed,count,item,data,rng.nextLong());
  }
 }
}
