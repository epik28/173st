import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Captures native torch ItemBlock placement in disposable in-memory chunks. */
public final class TorchPlacementOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final class DummyPlayer extends gs {
    DummyPlayer(){super(null);} public void v(){} public void a(vr sound,int count){}
  }
  static Object alloc(Class<?> c)throws Exception{
    Field f=Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");f.setAccessible(true);
    return ((sun.misc.Unsafe)f.get(null)).allocateInstance(c);
  }
  record Case(String name,int support,int side){}
  static final List<Case> CASES=List.of(
    new Case("stone_down",1,0),new Case("stone_up",1,1),
    new Case("stone_north",1,2),new Case("stone_south",1,3),
    new Case("stone_west",1,4),new Case("stone_east",1,5),
    new Case("glass_down",20,0),new Case("glass_up",20,1),
    new Case("glass_north",20,2),new Case("glass_south",20,3),
    new Case("glass_west",20,4),new Case("glass_east",20,5),
    new Case("leaves_up",18,1),new Case("fence_up",85,1),
    new Case("slab_up",44,1),new Case("snow_up",78,1),
    new Case("air_up",0,1));
  static String state(LightUpdateOracle.W w,int x,int y,int z){lm c=w.c(x>>4,z>>4);return w.a(x,y,z)+":"+LightUpdateOracle.meta(c,x,y,z);}
  static int[] hit(Case c){return switch(c.side){case 0->new int[]{0,10,0};case 1->new int[]{0,10,0};case 2->new int[]{0,10,0};case 3->new int[]{0,10,0};case 4->new int[]{0,10,0};case 5->new int[]{0,10,0};default->throw new IllegalArgumentException();};}
  static int[] adjacent(int side){return switch(side){case 0->new int[]{0,9,0};case 1->new int[]{0,11,0};case 2->new int[]{0,10,-1};case 3->new int[]{0,10,1};case 4->new int[]{-1,10,0};case 5->new int[]{1,10,0};default->throw new IllegalArgumentException();};}
  static String row(Case c)throws Exception{
    LightUpdateOracle.W w=LightUpdateOracle.world();int[] t=hit(c),q=adjacent(c.side);
    if(c.support!=0){w.a(t[0],t[1],t[2],c.support,0);LightUpdateOracle.settle(w,t[0],t[1],t[2]);}
    DummyPlayer player=(DummyPlayer)alloc(DummyPlayer.class);ob controller=(ob)alloc(ob.class);
    iz stack=new iz(uu.m[50],4);boolean action=controller.a(player,w,stack,t[0],t[1],t[2],c.side);
    if(action)LightUpdateOracle.settle(w,q[0],q[1],q[2]);
    return String.join("\t",c.name,Integer.toString(c.support),Integer.toString(c.side),Boolean.toString(action),
      state(w,q[0],q[1],q[2]),Integer.toString(stack.a),
      light(w,q[0],q[1],q[2]),light(w,q[0]-1,q[1],q[2]),light(w,q[0]+1,q[1],q[2]),
      light(w,q[0],q[1]-1,q[2]),light(w,q[0],q[1]+1,q[2]),light(w,q[0],q[1],q[2]-1),
      light(w,q[0],q[1],q[2]+1));
  }
  static String light(LightUpdateOracle.W w,int x,int y,int z){lm c=w.c(x>>4,z>>4);return Integer.toString(c==null?0:LightUpdateOracle.block(c,x,y,z));}
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String classSha(Class<?> c)throws Exception{try(InputStream in=c.getResourceAsStream("/"+c.getName().replace('.','/')+".class")){return sha(in.readAllBytes());}}
  static Map<String,String> nativeClasses(Path jar)throws Exception{
    Map<String,String> hashes=new LinkedHashMap<>();
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,wi.class,uu.class,eb.class,st.class}){
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
        throw new IOException("native class not loaded from pinned JAR: "+c.getName());
      hashes.put(c.getName(),classSha(c));
    }
    return hashes;
  }
  static byte[] capture(Path jar)throws Exception{
    if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("pinned client JAR mismatch");
    PrintStream previous=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu");Class.forName("gm");ByteArrayOutputStream bytes=new ByteArrayOutputStream();
    PrintStream out=new PrintStream(bytes,true,"US-ASCII");
    out.println("#TORCH_PLACE_NATIVE\t1\t"+JAR_SHA);
    out.println("#case\tsupport_id\tside\taction\tplaced_state\tstack_after\tlight_source\tlight_west\tlight_east\tlight_down\tlight_up\tlight_north\tlight_south");
    for(Case c:CASES)out.println(row(c));out.flush();System.setOut(previous);return bytes.toByteArray();
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("TorchPlacementOracle CLIENT_JAR");Path jar=Path.of(args[0]).toRealPath();
    byte[] first=capture(jar),second=capture(jar);if(!Arrays.equals(first,second))throw new AssertionError("native torch capture differs on repeat");
    System.out.write(first);
    Map<String,String> classes=nativeClasses(jar);
    System.err.println("{\"jar_sha256\":\""+JAR_SHA+"\",\"classes\":"+json(classes)+",\"native_cases\":"+CASES.size()+",\"captures\":2,\"repeat_identical\":true,\"world_constructors\":0,\"save_access\":false,\"method\":\"ob.a(gs,fd,iz,x,y,z,side) with held block 50\",\"lighting\":\"LightUpdateOracle.world native lm.c baseline; fd.a(eb.a) settle after placement\"}");
  }
  static String json(Map<String,String> values){StringJoiner j=new StringJoiner(",","{","}");values.forEach((k,v)->j.add("\""+k+"\":\""+v+"\""));return j.toString();}
}
