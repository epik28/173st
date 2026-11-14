import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Random;

/** Isolated original random-tick growth of cactus and sugar cane. */
public final class ColumnGrowthOracle {
  static final class World extends fd {
    int block, height, age, placed; boolean air, succeed;
    World(){super((wt)null,"unused",0L);}
    @Override public boolean d(int x,int y,int z){return air;}
    @Override public int a(int x,int y,int z){return y<10 && y>10-height ? block : 0;}
    @Override public int e(int x,int y,int z){return age;}
    @Override public void d(int x,int y,int z,int value){age=value;}
    @Override public boolean f(int x,int y,int z,int value){if(succeed)placed=value; return succeed;}
  }
  static final class CountRandom extends Random {
    int calls;
    @Override protected int next(int bits){calls++;return 0;}
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1 || !PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("jl");System.setOut(out);
    World w=(World)PlacementOracle.alloc(World.class);
    System.out.println("block\theight\tage\tair\tplacement_succeeds\tage_after\tplaced\trng_draws");
    for(int block:new int[]{81,83})for(int height=1;height<=5;height++)for(int age=0;age<16;age++)for(int air=0;air<2;air++)for(int success=0;success<2;success++){
      w.block=block;w.height=height;w.age=age;w.air=air!=0;w.succeed=success!=0;w.placed=0;CountRandom random=new CountRandom();
      uu.m[block].a(w,0,10,0,random);
      System.out.printf("%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d%n",block,height,age,air,success,w.age,w.placed,random.calls);
    }
  }
}
