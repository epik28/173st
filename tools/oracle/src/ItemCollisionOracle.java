import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.*;
import sun.misc.Unsafe;

/** Real native entity collision against controlled AABBs in an empty world. */
public final class ItemCollisionOracle {
 static String bits(double v){return Long.toHexString(Double.doubleToRawLongBits(v));}
 static final class World extends fd {
   List<eq> obstacles;
   World(){super((wt)null,"unused",0L);}
   @Override public List a(sn entity, eq box){return obstacles;}
   @Override public int a(int x,int y,int z){return 0;}
   @Override public ln f(int x,int y,int z){return ln.a;}
   @Override public boolean a(int a,int b,int c,int d,int e,int f){return false;}
   @Override public boolean c(eq box){return false;}
 }
 static final class Item extends hl {
   Item(World w,double x,double y,double z){super(w,x,y,z,new iz(1,1,0));}
   @Override public void U(){}
   @Override protected boolean c(double x,double y,double z){return false;}
 }
 public static void main(String[] args)throws Exception {
   if(args.length!=1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA))throw new IllegalArgumentException("expected pinned client JAR");
   Field f=Unsafe.class.getDeclaredField("theUnsafe"); f.setAccessible(true); World world=(World)((Unsafe)f.get(null)).allocateInstance(World.class);
   java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("ln");System.setOut(out);
   System.out.println("scene\tx\ty\tz\tvx\tvy\tvz\tout_x\tout_y\tout_z\tout_vx\tout_vy\tout_vz\tground\tminx\tminy\tminz\tmaxx\tmaxy\tmaxz");
   for(String scene:new String[]{"air","floor","wall","corner"}) {
     world.obstacles=new ArrayList<>();
     if(scene.equals("floor")||scene.equals("corner"))world.obstacles.add(eq.b(-4,0,-4,4,1,4));
     if(scene.equals("wall")||scene.equals("corner"))world.obstacles.add(eq.b(1,0,-4,2,4,4));
     for(double x:new double[]{0.5,0.8})for(double y:new double[]{1.125,2.125})for(double vx:new double[]{0.0,0.4}) {
       double z=0.5, vy=-0.12, vz=0.1;
       Item item=new Item(world,x,y,z);item.aP=vx;item.aQ=vy;item.aR=vz;item.w_();
       System.out.printf("%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%b\t%s\t%s\t%s\t%s\t%s\t%s%n", scene,bits(x),bits(y),bits(z),bits(vx),bits(vy),bits(vz),bits(item.aM),bits(item.aN),bits(item.aO),bits(item.aP),bits(item.aQ),bits(item.aR),item.aX,bits(item.aW.a),bits(item.aW.b),bits(item.aW.c),bits(item.aW.d),bits(item.aW.e),bits(item.aW.f));
     }
   }
 }
}
