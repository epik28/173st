import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native wheat neighbour callback after changing farmland in a synthetic world. */
public final class CropSupportOracle {
  static final String SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String run(int metadata,int support,long seed) throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world();
    w.e=new ArrayList<>(); w.b=new ArrayList<>(); w.r=new Random(seed);
    LightUpdateOracle.obj(w,fd.class,"F",new HashSet<>());
    LightUpdateOracle.obj(w,fd.class,"E",new TreeSet<>());
    int x=8,y=10,z=8;
    w.a(x,y-1,z,60,0); LightUpdateOracle.settle(w,x,y-1,z);
    w.a(x,y,z,59,metadata); LightUpdateOracle.settle(w,x,y,z);
    w.b.clear(); w.r=new Random(seed);
    w.a(x,y-1,z,support,0); LightUpdateOracle.settle(w,x,y-1,z);
    uu.m[59].b(w,x,y,z,support); LightUpdateOracle.settle(w,x,y,z);
    int state=w.a(x,y,z)*16+LightUpdateOracle.meta(w.c(x>>4,z>>4),x,y,z);
    StringJoiner items=new StringJoiner(",");
    for(Object object:w.b) {
      if(!(object instanceof hl item)) throw new Error("unexpected entity");
      items.add(item.a.c+":"+item.a.a+":"+item.a.h());
    }
    return metadata+"\t"+support+"\t"+seed+"\t"+state+"\t"+(items.length()==0?"-":items)+"\t"+w.r.nextInt();
  }
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!sha.equals(SHA)||!jar.equals(Path.of(uu.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath())) throw new Error("wrong original jar");
    var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    try {Class.forName("uu");Class.forName("gm");} finally {System.setOut(out);}
    System.out.println("#CROP_SUPPORT_NATIVE\t1\t"+SHA);
    System.out.println("#metadata\tsupport\tseed\tstate\tdrops\tnext_rng");
    for(int meta=0;meta<16;meta++) for(int support:new int[]{0,1,2,3,12,60}) for(long seed:new long[]{0,1,17,42}) System.out.println(run(meta,support,seed));
  }
}
