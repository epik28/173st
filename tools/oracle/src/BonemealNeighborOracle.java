import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
import java.util.zip.*;

/** Direct Beta 1.7.3 bone-meal use with six ordered wheat neighbor callbacks. */
public final class BonemealNeighborOracle {
  static final String JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int X=8,Y=64,Z=8;
  static String sha(byte[] bytes) throws Exception { return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes)); }
  static String classSha(Path jar,String name)throws Exception { try(ZipFile zip=new ZipFile(jar.toFile())) { return sha(zip.getInputStream(zip.getEntry(name+".class")).readAllBytes()); } }
  static void raw(LightUpdateOracle.W w,int x,int y,int z,int id,int metadata) {
    lm c=w.c(x>>4,z>>4); int lx=x&15,lz=z&15; c.b[(lx<<11)|(lz<<7)|y]=(byte)id; c.e.a(lx,y,lz,metadata);
  }
  static String cell(LightUpdateOracle.W w,int x,int y,int z) {
    lm c=w.c(x>>4,z>>4); return w.a(x,y,z)+":"+LightUpdateOracle.meta(c,x,y,z);
  }
  static String drops(List<?> entities) {
    List<String> out=new ArrayList<>();
    for(Object object:entities) {
      if(!(object instanceof hl item)) throw new Error("unexpected drop entity: "+object);
      out.add(item.a.c+":"+item.a.a+":"+item.a.h());
    }
    return out.isEmpty()?"-":String.join(",",out);
  }
  static String lightSha(LightUpdateOracle.W w,boolean sky)throws Exception {
    MessageDigest digest=MessageDigest.getInstance("SHA-256");
    List<lm> chunks=new ArrayList<>(w.chunks.values());
    chunks.sort(Comparator.comparingInt((lm c)->c.j).thenComparingInt(c->c.k));
    for(lm chunk:chunks) digest.update(sky?chunk.f.a:chunk.g.a);
    return HexFormat.of().formatHex(digest.digest());
  }
  static String run(long seed)throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world();
    w.b=new ArrayList<>(); w.r=new Random(seed);
    LightUpdateOracle.obj(w,fd.class,"F",new HashSet<>());
    LightUpdateOracle.obj(w,fd.class,"E",new TreeSet<>());
    // Native callback order is -X,+X,-Y,+Y,-Z,+Z. The target itself is valid.
    raw(w,X,Y-1,Z,60,7); raw(w,X,Y,Z,59,2);
    raw(w,X-1,Y-1,Z,1,0);  raw(w,X-1,Y,Z,59,0); // invalid, immature
    raw(w,X+1,Y-1,Z,60,7); raw(w,X+1,Y,Z,59,7); // valid, mature
    raw(w,X,Y+1,Z,59,2);                         // invalid: target wheat below
    raw(w,X,Y-1,Z-1,1,0);  raw(w,X,Y,Z-1,59,7); // invalid, mature
    raw(w,X,Y-1,Z+1,12,0); raw(w,X,Y,Z+1,59,3); // invalid, immature
    byte[] blockBefore=w.c(0,0).g.a.clone(), skyBefore=w.c(0,0).f.a.clone();
    iz stack=new iz(351,2,15);
    if(!gm.aU.a(stack,null,w,X,Y,Z,1)) throw new Error("native did not handle bone meal");
    LightUpdateOracle.settle(w,X,Y,Z);
    String neighbors=String.join(";",
      cell(w,X-1,Y,Z),cell(w,X+1,Y,Z),cell(w,X,Y-1,Z),cell(w,X,Y+1,Z),cell(w,X,Y,Z-1),cell(w,X,Y,Z+1));
    return seed+"\t"+cell(w,X,Y,Z)+"\t"+neighbors+"\t"+stack.a+"\t"+drops(w.b)+"\t"+w.r.nextInt()+"\t"+
      Arrays.equals(blockBefore,w.c(0,0).g.a)+"\t"+Arrays.equals(skyBefore,w.c(0,0).f.a)+"\t"+lightSha(w,false)+"\t"+lightSha(w,true);
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1) throw new IOException("usage: JAR");
    Path jar=Path.of(args[0]).toRealPath();
    if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA)) throw new IOException("wrong pinned client JAR");
    if(!Path.of(gm.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar)) throw new IOException("gm not loaded from pinned client JAR");
    String[] classes={"km","fd","lm","wb","ni","uu","gm"};
    var out=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    try { Class.forName("uu"); Class.forName("gm"); } finally { System.setOut(out); }
    StringJoiner hashes=new StringJoiner(","); for(String name:classes) hashes.add(name+"="+classSha(jar,name));
    out.println("#BONEMEAL_NEIGHBOR_NATIVE\t1\tjar="+JAR_SHA+"\tclasses="+hashes+"\tinput=center=8,64,8;target=59:2;support=60:7;neighbors=-X:59:0@1,+X:59:7@60,-Y:60:7,+Y:59:2@59,-Z:59:7@1,+Z:59:3@12;order=-X,+X,-Y,+Y,-Z,+Z");
    out.println("#seed\tcenter_after\tordered_neighbor_states\theld_count\tordered_drops(id:count:damage)\tnext_world_int\tblock_light_unchanged\tsky_light_unchanged\tblock_light_sha256\tsky_light_sha256");
    for(long seed:new long[]{0,1,17,42}) out.println(run(seed));
  }
}
