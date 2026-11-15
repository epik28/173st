import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Calls the native torch neighbor callback after removing each oriented support. */
public final class TorchSupportOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final class DummyPlayer extends gs { DummyPlayer(){super(null);} public void v(){} public void a(vr sound,int count){} }
  static final int[][] CASES={{1,-1,0,0,1},{2,1,0,0,1},{3,0,0,-1,1},{4,0,0,1,1},{5,0,-1,0,1},{5,0,-1,0,85}};
  static String sha(Path p)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(p)));}
  static int state(LightUpdateOracle.W w,int x,int y,int z){return w.a(x,y,z)*16+LightUpdateOracle.meta(w.c(x>>4,z>>4),x,y,z);}
  static String run(int[] c)throws Exception{
    LightUpdateOracle.W w=LightUpdateOracle.world(); w.e=new ArrayList<>(); w.b=new ArrayList<>(); w.r=new Random(0L);
    int tx=8,ty=10,tz=8,md=c[0];
    int sx=tx+c[1],sy=ty+c[2],sz=tz+c[3];
    if(md==3){sx=tx;sy=ty;sz=tz-1;} if(md==4){sx=tx;sy=ty;sz=tz+1;} if(md==5){sx=tx;sy=ty-1;sz=tz;}
    w.a(sx,sy,sz,c[4],0); LightUpdateOracle.settle(w,sx,sy,sz);
    int side=switch(md){case 1->5;case 2->4;case 3->3;case 4->2;case 5->1;default->throw new Error("bad metadata");};
    DummyPlayer player=(DummyPlayer)LightUpdateOracle.U.allocateInstance(DummyPlayer.class);
    ob controller=(ob)LightUpdateOracle.U.allocateInstance(ob.class);
    boolean placed=controller.a(player,w,new iz(uu.m[50],4),sx,sy,sz,side);
    if(!placed)throw new Error("native placement rejected for metadata "+md);
    LightUpdateOracle.settle(w,tx,ty,tz);
    if(w.a(tx,ty,tz)!=50||LightUpdateOracle.meta(w.c(tx>>4,tz>>4),tx,ty,tz)!=md)throw new Error("native placement mismatch for metadata "+md);
    w.a(sx,sy,sz,0,0); LightUpdateOracle.settle(w,sx,sy,sz);
    ((vm)uu.m[50]).c(w,tx,ty,tz); LightUpdateOracle.settle(w,tx,ty,tz);
    int[] dx={0,-1,1,0,0,0,0},dy={0,0,0,-1,1,0,0},dz={0,0,0,0,0,-1,1};
    StringBuilder lights=new StringBuilder();
    for(int i=0;i<dx.length;i++){if(i>0)lights.append(',');lights.append(LightUpdateOracle.block(w.c((tx+dx[i])>>4,(tz+dz[i])>>4),tx+dx[i],ty+dy[i],tz+dz[i]));}
    return md+"\t"+c[4]+"\t"+state(w,tx,ty,tz)+"\t"+lights+"\t"+w.b.size();
  }
  public static void main(String[] args)throws Exception{
    Path jar=Path.of(args[0]).toRealPath(); if(!sha(jar).equals(JAR_SHA))throw new Error("pinned jar mismatch");
    java.io.PrintStream previous=System.out; System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm"); System.setOut(previous);
    System.out.println("#TORCH_SUPPORT_NATIVE\t1\t"+JAR_SHA); System.out.println("#metadata\tsupport_id\tstate_id_times_16_plus_meta\tblock_light_center_w_e_d_u_n_s\tdropped_entity_count");
    for(int[] c:CASES)System.out.println(run(c));
  }
}
