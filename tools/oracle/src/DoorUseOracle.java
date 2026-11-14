import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.security.*;import java.util.*;import sun.misc.Unsafe;
/** Native door activation in a synthetic two-block world. */
public final class DoorUseOracle {
 static final class World extends fd {
  int id,lower,upper; boolean hasLower,hasUpper;
  World(){super((wt)null,"unused",0L);}
  @Override public int a(int x,int y,int z){return y==0&&hasLower||y==1&&hasUpper?id:0;}
  @Override public int e(int x,int y,int z){return y==0?lower:upper;}
  @Override public void d(int x,int y,int z,int meta){if(y==0)lower=meta;else if(y==1)upper=meta;}
  @Override public void b(int a,int b,int c,int d,int e,int f){}
  @Override public void a(gs p,int event,int x,int y,int z,int value){}
 }
 public static void main(String[] args)throws Exception {
  Path jar=Path.of(args[0]).toRealPath();if(!HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar))).equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
  Field uf=Unsafe.class.getDeclaredField("theUnsafe");uf.setAccessible(true);World w=(World)((Unsafe)uf.get(null)).allocateInstance(World.class);
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));uu[] blocks={uu.m[64],uu.m[71]};System.setOut(out);
  for(uu door:blocks)for(int lower=0;lower<8;lower++)for(int top=0;top<2;top++)for(int pair=0;pair<2;pair++){
   w.id=door.bn;w.lower=lower;w.upper=lower+8;w.hasLower=top==0||pair!=0;w.hasUpper=top==1||pair!=0;
   boolean result=door.a(w,0,top,0,(gs)null);
   out.printf("%d\t%d\t%d\t%d\t%b\t%d\t%d%n",w.id,lower,top,pair,result,w.lower,w.upper);
  }
 }
}
