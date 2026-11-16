import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native player shears leaf harvest, including world-RNG after spawn. */
public final class ShearedLeafHarvestOracle {
 static final class Player extends gs {
  iz held;Player(){super(null);}public iz G(){return held;}public void v(){}public void a(vr sound,int count){}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");
  out.println("metadata\tseed\titem\tdamage\tnext_long");
  LightUpdateOracle.W world=LightUpdateOracle.world();world.b=new ArrayList<>();
  Player player=(Player)LightUpdateOracle.U.allocateInstance(Player.class);player.held=new iz(gm.bc.bf,1,0);
  for(int meta=0;meta<16;meta++)for(long sample=0;sample<16;sample++){
   long seed=sample*9973;world.b.clear();world.r=new Random(seed);((bk)uu.m[18]).a(world,player,8,64,8,meta);
   if(world.b.size()!=1)throw new AssertionError();hl item=(hl)world.b.get(0);
   out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%d%n",meta,seed,item.a.c,item.a.h(),world.r.nextLong());
  }
 }
}
