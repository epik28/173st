import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native sapling neighbour callback in a fully lit synthetic world. */
public final class SaplingSupportOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String run(int metadata, int support) throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world();
    w.e=new ArrayList<>(); w.b=new ArrayList<>(); w.r=new Random(0L);
    LightUpdateOracle.obj(w,fd.class,"F",new HashSet<>());
    LightUpdateOracle.obj(w,fd.class,"E",new TreeSet<>());
    int x=8,y=10,z=8;
    w.a(x,y-1,z,3,0); LightUpdateOracle.settle(w,x,y-1,z);
    w.a(x,y,z,6,metadata); LightUpdateOracle.settle(w,x,y,z);
    w.a(x,y-1,z,support,0); LightUpdateOracle.settle(w,x,y-1,z);
    ((he)uu.m[6]).b(w,x,y,z,support); LightUpdateOracle.settle(w,x,y,z);
    int state=w.a(x,y,z)*16+LightUpdateOracle.meta(w.c(x>>4,z>>4),x,y,z);
    String drop="-";
    if(w.b.size()>1) throw new Error("unexpected native drop count");
    if(w.b.size()==1){
      if(!(w.b.get(0) instanceof hl entity))throw new Error("unexpected entity");
      drop=entity.a.c+":"+entity.a.a+":"+entity.a.h();
    }
    return metadata+"\t"+support+"\t"+state+"\t"+drop;
  }
  public static void main(String[] args)throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!sha.equals(JAR_SHA))throw new Error("pinned jar mismatch");
    java.io.PrintStream previous=System.out;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm"); System.setOut(previous);
    System.out.println("#SAPLING_SUPPORT_NATIVE\t1\t"+JAR_SHA);
    System.out.println("#metadata\tsupport_id\tstate_id_times_16_plus_meta\tdrop_item_count_damage");
    for(int metadata=0;metadata<16;metadata++)for(int support:new int[]{0,1,2,3,12,60})System.out.println(run(metadata,support));
  }
}
