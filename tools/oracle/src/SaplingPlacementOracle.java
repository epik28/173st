import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native in-memory ItemBlock sapling placement, no save access. */
public final class SaplingPlacementOracle {
  static String capture(int clicked, int side, int support, int dest, int damage) throws Exception {
    PlacementVariantOracle.Provider p = new PlacementVariantOracle.Provider();
    fd w = PlacementVariantOracle.world(p);
    int x=side==4?-1:side==5?1:0, y=side==0?9:side==1?11:10, z=side==2?-1:side==3?1:0;
    if (side != 1 && support != 0) PlacementVariantOracle.put(w,x,y-1,z,support,0);
    PlacementVariantOracle.put(w,0,10,0,clicked,0);
    if (dest != 0) PlacementVariantOracle.put(w,x,y,z,dest,0);
    PlacementVariantOracle.DummyPlayer player=(PlacementVariantOracle.DummyPlayer)PlacementVariantOracle.alloc(PlacementVariantOracle.DummyPlayer.class);
    ob controller=(ob)PlacementVariantOracle.alloc(ob.class);
    iz stack=new iz(uu.m[6],4,damage);
    boolean action=controller.a(player,w,stack,0,10,0,side);
    return String.join("\t",Integer.toString(clicked),Integer.toString(side),Integer.toString(support),Integer.toString(dest),Integer.toString(damage),Boolean.toString(action),PlacementVariantOracle.state(p,x,y,z),Integer.toString(stack.a),Integer.toString(stack.h()));
  }
  static byte[] run() throws Exception {
    PrintStream previous=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm");
    ByteArrayOutputStream bytes=new ByteArrayOutputStream(); PrintStream out=new PrintStream(bytes,true,"US-ASCII");
    out.println("#clicked\tside\tsupport\tdest\tdamage\taction\tplaced\tcount\tdamage_after");
    for(int clicked:new int[]{1,2,3,12,60}) for(int side=0;side<6;side++)
      for(int support:new int[]{0,2,3,12,60}) for(int dest:new int[]{0,1,31}) for(int damage:new int[]{0,1,2,3})
        out.println(capture(clicked,side,support,dest,damage));
    out.flush(); System.setOut(previous); return bytes.toByteArray();
  }
  public static void main(String[] args)throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!sha.equals(PlacementVariantOracle.JAR_SHA)) throw new IOException("pinned jar mismatch");
    byte[] first=run(), second=run(); if(!Arrays.equals(first,second))throw new AssertionError("capture mismatch");
    System.out.write(first);
    Map<String,String> classes=new TreeMap<>();
    for (Class<?> c : new Class<?>[]{fd.class,lm.class,uu.class,gm.class,ck.class,iz.class,ob.class,gs.class}) {
      if (!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar)) throw new IOException("class source mismatch: "+c.getName());
      try (InputStream in=c.getResourceAsStream("/"+c.getName().replace('.','/')+".class")) {
        classes.put(c.getName(),HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(in.readAllBytes())));
      }
    }
    StringJoiner j=new StringJoiner(",","{","}"); classes.forEach((k,v)->j.add("\""+k+"\":\""+v+"\""));
    System.err.println("{\"jar_sha256\":\""+sha+"\",\"classes\":"+j+",\"native_cases\":1800,\"repeat_identical\":true,\"save_access\":false}");
  }
}
