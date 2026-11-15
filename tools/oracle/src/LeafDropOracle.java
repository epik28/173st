import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native leaf drop callbacks and the explicit shears harvest branch. */
public final class LeafDropOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final class Player extends gs {
    iz held; Player(){super(null);}
    public iz G(){return held;} public void v(){} public void a(vr sound,int count){}
  }
  static String sha(Path p)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(p)));}
  static String callback(bk leaves,int meta,long seed){
    Random random=new Random(seed); int count=leaves.a(random); int item=leaves.a(meta,random); int damage=leaves.b_(meta);
    return "callback\t"+meta+"\t"+seed+"\t0\t"+count+"\t"+item+"\t"+damage;
  }
  static String shears(bk leaves,int meta)throws Exception{
    LightUpdateOracle.W world=LightUpdateOracle.world(); world.b=new ArrayList<>(); world.r=new Random(773L);
    Player player=(Player)LightUpdateOracle.U.allocateInstance(Player.class);
    java.lang.reflect.Field held=Player.class.getDeclaredField("held");
    LightUpdateOracle.U.putObject(player,LightUpdateOracle.U.objectFieldOffset(held),new iz(gm.bc.bf,1,0));
    leaves.a(world,player,8,10,8,meta);
    if(world.b.size()!=1 || !(world.b.get(0) instanceof hl entity))throw new Error("native shears did not spawn one item for metadata "+meta);
    return "shears\t"+meta+"\t-\t"+gm.bc.bf+"\t"+entity.a.a+"\t"+entity.a.c+"\t"+entity.a.h();
  }
  public static void main(String[] args)throws Exception{
    Path jar=Path.of(args[0]).toRealPath(); if(!sha(jar).equals(JAR_SHA))throw new Error("pinned client JAR mismatch");
    java.io.PrintStream previous=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu");Class.forName("gm");System.setOut(previous);
    bk leaves=(bk)uu.m[18];
    System.out.println("#LEAF_DROP_NATIVE\t1\t"+JAR_SHA);
    System.out.println("#route\tmetadata\tseed\ttool_id\tcount\titem_id\tdamage");
    for(int metadata=0;metadata<16;metadata++)for(long seed:new long[]{0,1,2,3,17,42,100,1000})System.out.println(callback(leaves,metadata,seed));
    for(int metadata=0;metadata<16;metadata++)System.out.println(shears(leaves,metadata));
  }
}
