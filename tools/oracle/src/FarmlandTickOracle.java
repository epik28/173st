import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Random;

/** Native farmland random-tick transitions with controlled neighbors and RNG. */
public final class FarmlandTickOracle {
  static final class World extends fd {
    int moisture, id, waterX, waterY, waterZ; boolean water, rain, crop;
    World(){super((wt)null,"unused",0L);}
    @Override public ln f(int x,int y,int z){return water && x==waterX && y==waterY && z==waterZ ? ln.g : ln.a;}
    @Override public boolean t(int x,int y,int z){return rain;}
    @Override public int a(int x,int y,int z){return y==11 && x==0 && z==0 && crop ? 59 : 0;}
    @Override public int e(int x,int y,int z){return moisture;}
    @Override public void d(int x,int y,int z,int value){moisture=value;}
    @Override public boolean f(int x,int y,int z,int block){id=block; return true;}
  }
  static final class Controlled extends Random {
    final boolean selected; int calls=0, bound=-1;
    Controlled(boolean selected){this.selected=selected;}
    @Override public int nextInt(int n){calls++;bound=n;return selected?0:1;}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");uu farmland=uu.m[60];System.setOut(out);
    World world=(World)PlacementOracle.alloc(World.class);
    System.out.println("moisture\twater_case\train\tcrop\tselected\tid_after\tmoisture_after\tdraws\tbound");
    for(int moisture=0;moisture<8;moisture++)for(int water=0;water<7;water++)for(int rain=0;rain<2;rain++)for(int crop=0;crop<2;crop++)for(int selected=0;selected<2;selected++){
      world.moisture=moisture;world.id=60;world.water=water!=0;world.waterX=water==1?0:water==2?4:water==3?-4:water==4?5:0;world.waterY=water==5?12:water==6?11:10;world.waterZ=0;world.rain=rain!=0;world.crop=crop!=0;
      Controlled random=new Controlled(selected!=0);farmland.a(world,0,10,0,random);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d%n",moisture,water,rain,crop,selected,world.id,world.moisture,random.calls,random.bound);
    }
  }
}
