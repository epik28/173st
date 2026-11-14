import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Random;

/** Isolated original wheat growth and survival, with controlled random outcome. */
public final class CropGrowthOracle {
  static final class World extends fd {
    int[] soil, neighbors; int age, light, sky, growLight;
    World(){super((wt)null,"unused",0L);}
    @Override public int a(int x,int y,int z) {
      if(y==9 && x>=-1 && x<=1 && z>=-1 && z<=1)return soil[(x+1)*3+z+1] < 0 ? 3 : 60;
      if(y==10 && x>=-1 && x<=1 && z>=-1 && z<=1)return x==0&&z==0 ? 59 : neighbors[(x+1)*3+z+1];
      return 0;
    }
    @Override public int e(int x,int y,int z) {
      if(y==9 && x>=-1 && x<=1 && z>=-1 && z<=1)return Math.max(0,soil[(x+1)*3+z+1]);
      return age;
    }
    @Override public int m(int x,int y,int z){return light;}
    @Override public boolean l(int x,int y,int z){return sky!=0;}
    @Override public int n(int x,int y,int z){return growLight;}
    @Override public void d(int x,int y,int z,int metadata){age=metadata;}
  }
  static final class Controlled extends Random {
    int bound=-1; boolean success;
    @Override public int nextInt(int bound){this.bound=bound;return success?0:bound-1;}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");ni crop=(ni)uu.m[59];System.setOut(out);
    World w=(World)PlacementOracle.alloc(World.class);w.soil=new int[9];w.neighbors=new int[9];
    Method score=ni.class.getDeclaredMethod("i",fd.class,int.class,int.class,int.class);score.setAccessible(true);
    System.out.println("soil_pattern\tneighbor_pattern\tage\tlight\tsky\tgrow_light\tsuccess\tsurvives\tscore_bits\tbound\tage_after");
    for(int soil=0;soil<5;soil++)for(int neighbor=0;neighbor<4;neighbor++)for(int age:new int[]{0,6,7})for(int light:new int[]{0,7,8,15})for(int sky:new int[]{0,1})for(int grow:new int[]{8,9,15})for(int success=0;success<2;success++){
      java.util.Arrays.fill(w.soil,-1); java.util.Arrays.fill(w.neighbors,0);
      w.soil[4]=soil==0?-1:(soil==1?0:1);
      if(soil>=3)java.util.Arrays.fill(w.soil,soil==3?0:7);
      if(neighbor==1)w.neighbors[1]=59; if(neighbor==2){w.neighbors[1]=59;w.neighbors[3]=59;} if(neighbor==3)w.neighbors[0]=59;
      w.age=age;w.light=light;w.sky=sky;w.growLight=grow;
      boolean survives=crop.g(w,0,10,0);
      int bits=Float.floatToRawIntBits((Float)score.invoke(crop,w,0,10,0));
      Controlled random=new Controlled();random.success=success!=0;
      if(survives)crop.a(w,0,10,0,random);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%08x\t%d\t%d%n",soil,neighbor,age,light,sky,grow,success,survives?1:0,bits,random.bound,w.age);
    }
  }
}
