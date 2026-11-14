import java.lang.reflect.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import sun.misc.Unsafe;

/** Native Block.dropBlockAsItem_do with seeded world RNG and captured spawns. */
public final class BlockDropSpawnOracle {
 static final class World extends fd {
   hl spawned;
   World(){super((wt)null,"unused",0L);}
   @Override public boolean b(sn entity){spawned=(hl)entity;return true;}
 }
 static String bits(double v){return Long.toHexString(Double.doubleToRawLongBits(v));}
 public static void main(String[] args)throws Exception {
   if(args.length!=1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA))throw new IllegalArgumentException("expected pinned client JAR");
   Field f=Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);World world=(World)((Unsafe)f.get(null)).allocateInstance(World.class);
   java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);
   Method method=uu.class.getDeclaredMethod("a",fd.class,int.class,int.class,int.class,iz.class);method.setAccessible(true);
   System.out.println("seed\tx\ty\tz\tpx\tpy\tpz\tdelay\titem\tcount\tdamage\tnext_rng");
   for(long seed:new long[]{0,1,42,-1,Long.MAX_VALUE})for(int x:new int[]{0,-16,31})for(int y:new int[]{0,63,127}) {
     int z=-19;world.r=new Random(seed);world.B=false;world.spawned=null;
     method.invoke(uu.m[3],world,x,y,z,new iz(3,1,0));hl e=world.spawned;
     System.out.printf("%d\t%d\t%d\t%d\t%s\t%s\t%s\t%d\t%d\t%d\t%d\t%d%n",seed,x,y,z,bits(e.aM),bits(e.aN),bits(e.aO),e.c,e.a.c,e.a.a,e.a.i(),world.r.nextInt());
   }
 }
}
