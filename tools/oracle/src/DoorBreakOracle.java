import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.security.*;import java.util.*;import sun.misc.Unsafe;
/** Synthetic neighbor notification for destroying one door half. No world files loaded. */
public final class DoorBreakOracle {
 static final class World extends fd {
  int id,lower,upper,lmeta,umeta;
  World(){super((wt)null,"unused",0L);}
  @Override public int a(int x,int y,int z){return y==0?lower:y==1?upper:0;}
  @Override public int e(int x,int y,int z){return y==0?lmeta:umeta;}
  @Override public boolean h(int x,int y,int z){return y==-1;}
  @Override public boolean f(int x,int y,int z,int value){
   int old=a(x,y,z);if(y==0)lower=value;else if(y==1)upper=value;
   for(int n:new int[]{y-1,y+1}){int neighbor=a(x,n,z);if(neighbor==id)uu.m[neighbor].b(this,x,n,z,old);}
   return true;
  }
  @Override public boolean s(int x,int y,int z){return false;}
  @Override public boolean a(sn entity){return true;}
 }
 public static void main(String[] args)throws Exception {
  Path jar=Path.of(args[0]).toRealPath();if(!HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar))).equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
  Field uf=Unsafe.class.getDeclaredField("theUnsafe");uf.setAccessible(true);World w=(World)((Unsafe)uf.get(null)).allocateInstance(World.class);
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));uu[] blocks={uu.m[64],uu.m[71]};System.setOut(out);
  for(uu door:blocks)for(int meta=0;meta<8;meta++)for(int top=0;top<2;top++)for(int pair=0;pair<2;pair++){
   w.id=door.bn;w.lmeta=meta;w.umeta=meta+8;w.lower=top==0||pair!=0?w.id:0;w.upper=top==1||pair!=0?w.id:0;w.B=true;
   w.f(0,top,0,0);
   out.printf("%d\t%d\t%d\t%d\t%d\t%d%n",w.id,meta,top,pair,w.lower,w.upper);
  }
 }
}
