import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Random;

/** Invokes the real sapling generator in an isolated, height-limited world. */
public final class SaplingGeneratorOracle {
  static final class World extends fd {
    int metadata, id, writes;
    World(){super((wt)null,"unused",0L);}
    @Override public int e(int x,int y,int z){return metadata;}
    @Override public int a(int x,int y,int z){return x==0 && y==127 && z==0 ? id : 0;}
    @Override public boolean c(int x,int y,int z,int id){this.id=id;writes++;return true;}
    @Override public boolean a(int x,int y,int z,int id,int metadata){this.id=id;this.metadata=metadata;writes++;return true;}
  }
  static final class Traced extends Random {
    String generator="unknown";
    int selection=-1;
    Traced(long seed){super(seed);}
    void note(){for(StackTraceElement e:Thread.currentThread().getStackTrace())if(e.getClassName().equals("yh")||e.getClassName().equals("ws")||e.getClassName().equals("k")||e.getClassName().equals("ih")){generator=e.getClassName();break;}}
    @Override public int nextInt(int n){int v=super.nextInt(n); note();if(n==10&&generator.equals("unknown")) selection=v;return v;}
    @Override public long nextLong(){note();return super.nextLong();}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1||!PlacementOracle.sha(Files.readAllBytes(Path.of(args[0]))).equals(FoodOracle.SHA))throw new IllegalArgumentException("wrong client JAR");
    java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); World w=(World)PlacementOracle.alloc(World.class); he sapling=(he)uu.m[6]; System.setOut(out);
    System.out.println("metadata\tseed\tselection\tgenerator\tfinal_id\tfinal_metadata\twrites");
    for(int metadata=0;metadata<16;metadata++)for(int seed=0;seed<64;seed++){
      w.id=6;w.metadata=metadata;w.writes=0;Traced rng=new Traced(seed);sapling.c(w,0,127,0,rng);
      System.out.printf("%d\t%d\t%d\t%s\t%d\t%d\t%d%n",metadata,seed,rng.selection,rng.generator,w.id,w.metadata,w.writes);
    }
  }
}
