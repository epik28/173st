import java.nio.file.*;
/** Native fd.n light query for half blocks whose own stored light may be zero. */
public final class SpecialLightOracle {
  static class World extends fd {
    lm chunk;
    int id;
    World(){super((wt)null,"",(xa)null,0L);}
    @Override public int a(int x,int y,int z){return x==8 && y==64 && z==8 ? id : 0;}
    @Override public lm c(int x,int z){return chunk;}
  }
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    if(!LightOracle.sha(jar).equals(LightOracle.JAR_SHA))throw new IllegalArgumentException("wrong jar");
    if(!Path.of(fd.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IllegalArgumentException("wrong origin");
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream())); int init=uu.al.bn;
    World w=(World)LightOracle.U.allocateInstance(World.class);
    lm c=new lm(w,0,0);c.f=new wi(32768);c.g=new wi(32768);w.chunk=c;
    System.setOut(new java.io.PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out)));
    System.out.println("# id sky_subtraction native_combined_light; center=0; above sky=15; east block=10");
    c.f.a(8,65,8,15); c.g.a(9,64,8,10);
    for(int id:new int[]{0,2,44,53,60,67}) for(int sub:new int[]{0,5,15}){
      w.id=id;LightOracle.setInt(w,fd.class,"f",sub);
      System.out.println(id+"\t"+sub+"\t"+w.n(8,64,8));
    }
  }
}
