import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native 2x2/3x3 compression and unpacking recipes for selected block items. */
public final class RecipeBlockPackOracle {
  static final String SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  record Recipe(String name,int input,int output,int inputCount,int outputCount) {}
  static final Recipe[] FOUR={
    new Recipe("brick",336,45,4,1), new Recipe("snow",332,80,4,1),
    new Recipe("clay",337,82,4,1), new Recipe("glowstone",348,89,4,1)
  };
  static final Recipe[] NINE={
    new Recipe("iron",265,42,9,1), new Recipe("gold",266,41,9,1),
    new Recipe("diamond",264,57,9,1)
  };
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String source(Class<?> c)throws Exception{return Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().toString();}
  static String hashClass(Class<?> c)throws Exception{try(var in=c.getResourceAsStream("/"+c.getName().replace('.','/')+".class")){return sha(in.readAllBytes());}}
  static String[] result(iz r){return r==null?new String[]{"-","-","-"}:new String[]{Integer.toString(r.c),Integer.toString(r.a),Integer.toString(r.i())};}
  static String slots(int[] ids){StringJoiner j=new StringJoiner(",");for(int id:ids)j.add(id==0?"-":id+":1:0");return j.toString();}
  static void row(String name,String path,int[] ids,iz result){String[] r=result(result);System.out.printf("%s\t%s\t%s\t%s\t%s\t%s%n",name,path,slots(ids),r[0],r[1],r[2]);}
  static int[] make(int w,int h,int x,int y,int id,int n){int[] a=new int[w*h];for(int dy=0;dy<n;dy++)for(int dx=0;dx<n;dx++)a[(y+dy)*w+x+dx]=id;return a;}
  static int[] one(int w,int h,int x,int y,int id){int[] a=new int[w*h];a[y*w+x]=id;return a;}
  static iz queryTable(int[] ids)throws Exception{mq g=new mq(new aa(new ix(null),true),3,3);for(int i=0;i<9;i++)if(ids[i]!=0)g.a(i,new iz(ids[i],1,0));return hk.a().a(g);}
  static iz queryInventory(aa c,int[] ids){for(int i=0;i<4;i++)c.a.a(i,ids[i]==0?null:new iz(ids[i],1,0));return c.b.f_(0);}
  static byte[] run(Path jar)throws Exception{
    ByteArrayOutputStream b=new ByteArrayOutputStream();PrintStream actual=System.out;System.setOut(new PrintStream(b,true,"US-ASCII"));
    try {
      System.out.println("#BLOCK_PACK_RECIPE_NATIVE\t1\t"+SHA);
      for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class})System.out.println("#class_sha256\t"+c.getName()+"\t"+hashClass(c));
      System.out.println("#case\tgrid\tslots_id:count:damage\tresult_id\tresult_count\tresult_damage");
      Class.forName("uu");hk.a();aa inv=new aa(new ix(null),true);
      for(Recipe r:FOUR){
        int[] ids=make(2,2,0,0,r.input,2);row(r.name+"_compress", "inventory2x2", ids,queryInventory(inv,ids));
        for(int y=0;y<2;y++)for(int x=0;x<2;x++){ids=make(3,3,x,y,r.input,2);row(r.name+"_compress_x"+x+"_y"+y,"table3x3",ids,queryTable(ids));}
      }
      for(Recipe r:NINE){int[] ids=make(3,3,0,0,r.input,3);row(r.name+"_compress","table3x3",ids,queryTable(ids));}
      Recipe[] all={FOUR[0],FOUR[1],FOUR[2],FOUR[3],NINE[0],NINE[1],NINE[2]};
      for(Recipe r:all){
        for(int slot=0;slot<4;slot++){int[] ids=new int[4];ids[slot]=r.output;row(r.name+"_unpack_inventory2x2_slot"+slot,"inventory2x2",ids,queryInventory(inv,ids));}
        for(int y=0;y<3;y++)for(int x=0;x<3;x++){int[] ids=one(3,3,x,y,r.output);row(r.name+"_unpack_x"+x+"_y"+y,"table3x3",ids,queryTable(ids));}
      }
    } finally {System.setOut(actual);}
    return b.toByteArray();
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("RecipeBlockPackOracle CLIENT_JAR");
    Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(SHA))throw new IOException("wrong pinned JAR");
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class,uu.class})if(!Path.of(source(c)).equals(jar))throw new IOException("native class outside pinned JAR: "+c.getName());
    PrintStream real=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));try{Class.forName("uu");hk.a();new aa(new ix(null),true);}finally{System.setOut(real);}byte[] x=run(jar),y=run(jar);if(!Arrays.equals(x,y))throw new AssertionError("repeat native run differs");System.out.write(x);
    System.err.println("repeat_identical=true; native_cases="+(new String(x,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-6)+"; output_sha256="+sha(x));
  }
}
