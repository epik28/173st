import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
import sun.misc.Unsafe;

/** Native mining harvest gates plus seeded Block.dropBlockAsItem callback for placeable cubes. */
public final class PlaceableHarvestOracle {
  static final String SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final int[] BLOCKS={24,41,42,45,48,49,56,57,80,82,87,89};
  static final int[] TOOLS={0,270,274,257,278,285,269,273,256,277,284,271,275,258,279,286};
  static final class Player extends gs {
    boolean submerged;
    Player(){super(null);}
    @Override public void v(){}
    @Override public boolean a(ln material){return submerged&&material==ln.g;}
  }
  static Unsafe unsafe()throws Exception{Field f=Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);return (Unsafe)f.get(null);}
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String classSha(Class<?> c)throws Exception{try(InputStream in=c.getResourceAsStream("/"+c.getName().replace('.','/')+".class")){return sha(in.readAllBytes());}}
  static void emitDrops(PrintStream out,LightUpdateOracle.W world,int id,int sample)throws Exception{
    long seed=(long)sample*9973;world.b.clear();world.r=new Random(seed);uu.m[id].g(world,8,64,8,0);
    List<String> drops=new ArrayList<>();for(Object o:world.b){if(!(o instanceof hl e))throw new IOException("unexpected drop entity");drops.add(e.a.c+":"+e.a.a+":"+e.a.h());}
    out.printf(Locale.ROOT,"drop\t%d\t0\t-\t%d\t-\t-\t-\t-\t-\t-\t-\t%s\t%d%n",id,seed,drops.isEmpty()?"-":String.join(",",drops),world.r.nextLong());
  }
  static byte[] capture()throws Exception{
    ByteArrayOutputStream bytes=new ByteArrayOutputStream();PrintStream out=new PrintStream(bytes,true,"US-ASCII");PrintStream previous=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    LightUpdateOracle.W world;Player p;int[] bits;
    try{Class.forName("uu");Class.forName("gm");world=LightUpdateOracle.world();world.b=new ArrayList<>();p=(Player)unsafe().allocateInstance(Player.class);p.c=new ix(p);Field hard=uu.class.getDeclaredField("bo");hard.setAccessible(true);bits=new int[]{0};System.setOut(out);
      out.println("#PLACEABLE_HARVEST_NATIVE\t1\t"+SHA);
      for(Class<?> c:new Class<?>[]{uu.class,gm.class,fd.class,hl.class,iz.class,gs.class})out.println("#class_sha256\t"+c.getName()+"\t"+classSha(c));
      out.println("#kind\tblock\tmetadata\titem\tseed\thardness_bits\tspeed_bits\tcan_harvest\tground_fraction_bits\tair_fraction_bits\twater_fraction_bits\twater_air_fraction_bits\tdrops\tnext_long");
      for(int id:BLOCKS){uu block=uu.m[id];if(block==null)throw new IOException("missing block "+id);for(int item:TOOLS){p.c.a[0]=item==0?null:new iz(item,1,0);p.aX=true;p.submerged=false;float speed=p.c.a(block);int harvest=p.c.b(block)?1:0;int ground=Float.floatToRawIntBits(block.a(p));p.aX=false;int air=Float.floatToRawIntBits(block.a(p));p.aX=true;p.submerged=true;int water=Float.floatToRawIntBits(block.a(p));p.aX=false;int waterAir=Float.floatToRawIntBits(block.a(p));out.printf(Locale.ROOT,"tool\t%d\t0\t%d\t-\t%08x\t%08x\t%d\t%08x\t%08x\t%08x\t%08x\t-\t-%n",id,item,Float.floatToRawIntBits(hard.getFloat(block)),Float.floatToRawIntBits(speed),harvest,ground,air,water,waterAir);}
        for(int sample=0;sample<256;sample++)emitDrops(out,world,id,sample);
      }
    }finally{System.setOut(previous);}
    return bytes.toByteArray();
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("PlaceableHarvestOracle CLIENT_JAR");Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(SHA))throw new IOException("wrong pinned client JAR");
    for(Class<?> c:new Class<?>[]{uu.class,gm.class,fd.class,hl.class,iz.class,gs.class})if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("native class outside pinned JAR: "+c.getName());
    byte[] a=capture(),b=capture();if(!Arrays.equals(a,b))throw new AssertionError("repeat native capture differs");System.out.write(a);System.err.println("repeat_identical=true; rows="+(new String(a,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-8)+"; output_sha256="+sha(a));
  }
}
