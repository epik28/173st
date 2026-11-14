import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.security.*;import java.util.*;import sun.misc.Unsafe;
/** Native staircase collision boxes for synthetic metadata. */
public final class StairsCollisionOracle {
 static final class World extends fd {int meta;World(){super((wt)null,"unused",0L);} @Override public int e(int x,int y,int z){return meta;}}
 public static void main(String[] args)throws Exception{
  Path jar=Path.of(args[0]).toRealPath();if(!HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar))).equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
  Field uf=Unsafe.class.getDeclaredField("theUnsafe");uf.setAccessible(true);World w=(World)((Unsafe)uf.get(null)).allocateInstance(World.class);
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));uu[] blocks={uu.m[53],uu.m[67]};System.setOut(out);
  for(uu block:blocks)for(w.meta=0;w.meta<16;w.meta++){
   ArrayList<eq> boxes=new ArrayList<>();block.a(w,0,0,0,eq.a(-1,-1,-1,2,2,2),boxes);
   for(eq b:boxes)out.printf(Locale.ROOT,"%d\t%d\t%.2f\t%.2f\t%.2f\t%.2f\t%.2f\t%.2f%n",block.bn,w.meta,b.a,b.b,b.c,b.d,b.e,b.f);
  }
 }
}
