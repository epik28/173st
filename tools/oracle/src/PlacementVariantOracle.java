import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Captures one metadata-bearing ItemBlock placement in disposable memory chunks. */
public final class PlacementVariantOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final class DummyPlayer extends gs {
    DummyPlayer(){super(null);} public void v(){} public void a(vr sound,int count){}
  }
  static Object alloc(Class<?> c)throws Exception{
    Field f=Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");f.setAccessible(true);
    return ((sun.misc.Unsafe)f.get(null)).allocateInstance(c);
  }
  static final class Provider implements wt {
    final Map<Long,lm> chunks=new HashMap<>();
    static long key(int x,int z){return ((long)x<<32)^(z&0xffffffffL);}
    public ei c(){return null;} public void b(){}
    public bf a(xa d){return new bf(){
      public lm a(fd w,int x,int z){return chunks.computeIfAbsent(key(x,z),k->new lm(w,new byte[32768],x,z));}
      public void a(fd w,lm c){chunks.put(key(c.j,c.k),c);} public void b(fd w,lm c){chunks.put(key(c.j,c.k),c);}
      public void a(){} public void b(){}
    };}
    public void a(ei d,List l){} public void a(ei d){} public File a(String s){return null;}
  }
  static fd world(Provider p)throws Exception{
    fd seed=(fd)alloc(fd.class);Field f=fd.class.getDeclaredField("w");f.setAccessible(true);f.set(seed,p);
    f=fd.class.getDeclaredField("t");f.setAccessible(true);f.set(seed,xa.a(0));
    f=fd.class.getDeclaredField("x");f.setAccessible(true);f.set(seed,new ei(0L,"memory"));
    return fd.class.getConstructor(fd.class,xa.class).newInstance(seed,xa.a(0));
  }
  static void put(fd w,int x,int y,int z,int id,int meta){
    lm c=w.b(x>>4,z>>4);if(!c.a(x&15,y,z&15,id,meta))throw new IllegalStateException("native setup rejected block");
  }
  static String state(Provider p,int x,int y,int z){lm c=p.chunks.get(Provider.key(x>>4,z>>4));return c==null?"0:0":c.a(x&15,y,z&15)+":"+c.b(x&15,y,z&15);}
  static String capture(String id,int block,int damage,int side)throws Exception{
    Provider p=new Provider();fd w=world(p);put(w,0,10,0,1,0);
    int x=switch(side){case 4->-1;case 5->1;default->0;};
    int y=switch(side){case 0->9;case 1->11;default->10;};
    int z=switch(side){case 2->-1;case 3->1;default->0;};
    DummyPlayer player=(DummyPlayer)alloc(DummyPlayer.class);ob controller=(ob)alloc(ob.class);
    iz stack=new iz(uu.m[block],4,damage);
    boolean action=controller.a(player,w,stack,0,10,0,side);
    return String.join("\t",id,Integer.toString(block),Integer.toString(damage),Integer.toString(side),
      Boolean.toString(action),state(p,0,10,0),state(p,x,y,z),"4",Integer.toString(stack.a),
      Integer.toString(damage),Integer.toString(stack.h()));
  }
  static byte[] run()throws Exception{
    PrintStream previous=System.out;
    System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu");Class.forName("gm");
    ByteArrayOutputStream bytes=new ByteArrayOutputStream();PrintStream out=new PrintStream(bytes,true,"US-ASCII");
    out.println("#BLOCK_PLACE_VARIANT_NATIVE\t1\t"+JAR_SHA);
    out.println("#case\titem_id\titem_damage\tside\taction\ttarget_after\tadjacent_after\tcount_before\tcount_after\tdamage_before\tdamage_after");
    out.println(capture("log_meta2_top",17,2,1));
    out.println(capture("log_meta3_south",17,3,3));
    out.println(capture("wool_meta14_east",35,14,5));out.flush();System.setOut(previous);return bytes.toByteArray();
  }
  static String sha(byte[] data)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(data));}
  static String classSha(Class<?> c)throws Exception{try(InputStream in=c.getResourceAsStream("/"+c.getName().replace('.','/')+".class")){return sha(in.readAllBytes());}}
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("PlacementVariantOracle CLIENT_JAR");
    Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("pinned client JAR mismatch");
    byte[] first=run(),second=run();if(!Arrays.equals(first,second))throw new AssertionError("native variant placement differs on repeat");
    System.out.write(first);
    Map<String,String> classes=new LinkedHashMap<>();
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,uu.class,gm.class,ck.class,iz.class,ob.class,gs.class}){
      Path source=Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
      if(!source.equals(jar))throw new IOException("native class not loaded from pinned JAR: "+c.getName());
      classes.put(c.getName(),classSha(c));
    }
    System.err.println("{\"jar_sha256\":\""+JAR_SHA+"\",\"classes\":"+json(classes)+",\"native_cases\":3,\"captures\":2,\"repeat_identical\":true,\"world_constructors\":0,\"save_access\":false,\"method\":\"ob.a(gs,fd,iz,x,y,z,side)\"}");
  }
  static String json(Map<String,String> m){StringJoiner j=new StringJoiner(",","{","}");m.forEach((k,v)->j.add("\""+k+"\":\""+v+"\""));return j.toString();}
}
