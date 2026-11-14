import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.security.*;import java.util.*;import sun.misc.Unsafe;
/** Native stair ray casts; physical collision boxes are deliberately separate. */
public final class StairsRayOracle {
 static final class World extends fd {int meta;World(){super((wt)null,"unused",0L);} @Override public int e(int x,int y,int z){return meta;}}
 public static void main(String[] args)throws Exception {
  Path jar=Path.of(args[0]).toRealPath();if(!HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar))).equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
  Field uf=Unsafe.class.getDeclaredField("theUnsafe");uf.setAccessible(true);World w=(World)((Unsafe)uf.get(null)).allocateInstance(World.class);
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));uu[] blocks={uu.m[53],uu.m[67]};System.setOut(out);
  double[][] rays={{-1,.75,.25,2,.75,.25},{-1,.25,.25,2,.25,.25},{.25,2,.25,.25,-1,.25},{.75,.75,-1,.75,.75,2},{.5,.5,.5,2,.5,.5}};
  for(uu block:blocks)for(w.meta=0;w.meta<4;w.meta++)for(int i=0;i<rays.length;i++){
   double[] a=rays[i];vf hit=block.a(w,0,0,0,bt.b(a[0],a[1],a[2]),bt.b(a[3],a[4],a[5]));
   if(hit==null)out.printf("%d\t%d\t%d\tmiss%n",block.bn,w.meta,i);
   else out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%.4f\t%.4f\t%.4f%n",block.bn,w.meta,i,hit.e,hit.f.a,hit.f.b,hit.f.c);
  }
 }
}
