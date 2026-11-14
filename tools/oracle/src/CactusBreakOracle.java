import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.security.*;import java.util.*;import sun.misc.Unsafe;
/** Synthetic native cactus neighbor notifications, no world files or drops. */
public final class CactusBreakOracle {
 static final class World extends fd {
  int[] blocks=new int[5]; World(){super((wt)null,"unused",0L);}
  @Override public int a(int x,int y,int z){return x==0&&z==0&&y>=0&&y<5?blocks[y]:0;}
  @Override public int e(int x,int y,int z){return 0;}
  @Override public ln f(int x,int y,int z){int id=a(x,y,z);return id==0?ln.a:uu.m[id].bA;}
  @Override public boolean f(int x,int y,int z,int value){int old=a(x,y,z);if(x==0&&z==0&&y>=0&&y<5)blocks[y]=value;int above=a(x,y+1,z);if(above==81)uu.m[81].b(this,x,y+1,z,old);return true;}
  @Override public boolean a(sn e){return true;}
 }
 public static void main(String[] args)throws Exception {
  Path jar=Path.of(args[0]).toRealPath();if(!HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar))).equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
  Field f=Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);World w=(World)((Unsafe)f.get(null)).allocateInstance(World.class);
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);
  for(int height=1;height<=3;height++)for(int target=1;target<=height;target++){
   w.blocks=new int[5];w.blocks[0]=12;for(int y=1;y<=height;y++)w.blocks[y]=81;w.B=true;w.r=new Random(0);
   w.f(0,target,0,0);out.printf("%d\t%d\t%d\t%d\t%d%n",height,target,w.blocks[1],w.blocks[2],w.blocks[3]);
  }
 }
}
