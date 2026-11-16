import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native survival shears recipe corpus: iron-ingot pairs and near misses. */
public final class ShearsRecipeOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String cls(Class<?> c)throws Exception{try(var in=c.getResourceAsStream("/"+c.getName()+".class")){return sha(in.readAllBytes());}}
  static String slots(int[] a){StringJoiner j=new StringJoiner(",");for(int id:a)j.add(id==0?"-":id+":1:0");return j.toString();}
  static String result(iz r){return r==null?"-":r.c+":"+r.a+":"+r.i();}
  static iz inventory(aa c,int[] ids){for(int i=0;i<4;i++)c.a.a(i,ids[i]==0?null:new iz(ids[i],1,0));return c.b.f_(0);}
  static iz table(int[] ids,aa c)throws Exception{mq g=new mq(c,3,3);for(int i=0;i<9;i++)if(ids[i]!=0)g.a(i,new iz(ids[i],1,0));return hk.a().a(g);}
  static void row(String name,String grid,int[] ids,iz result){System.out.printf("%s\t%s\t%s\t%s%n",name,grid,slots(ids),result(result));}
  static void run()throws Exception{
    System.out.println("#SHEARS_RECIPE_NATIVE\t1\t"+JAR_SHA);
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class})System.out.println("#class_sha256\t"+c.getName()+"\t"+cls(c));
    System.out.println("#case\tgrid\tslots_id:count:damage\tresult_id:count:damage");
    aa c=new aa(new ix(null),true);
    int n=0;for(int a=0;a<4;a++)for(int b=a+1;b<4;b++){int[] ids=new int[4];ids[a]=ids[b]=265;row("inventory_pair_"+(n++),"2x2",ids,inventory(c,ids));}
    // Every distinct iron pair in the 3x3 grid records the native accepted diagonal offsets.
    n=0;for(int a=0;a<9;a++)for(int b=a+1;b<9;b++){int[] ids=new int[9];ids[a]=ids[b]=265;row("table_pair_"+(n++),"3x3",ids,table(ids,c));}
    int[] ids=new int[9];ids[1]=ids[3]=ids[4]=265;row("table_three_ingots_near_miss","3x3",ids,table(ids,c));
    ids=new int[9];ids[1]=ids[3]=265;ids[4]=266;row("table_wrong_metal_near_miss","3x3",ids,table(ids,c));
    ids=new int[9];ids[1]=265;row("table_single_ingot","3x3",ids,table(ids,c));
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("CLIENT_JAR");Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("wrong JAR");
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class,uu.class})if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("native class outside jar: "+c.getName());
    PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");hk.a();new aa(new ix(null),true);System.setOut(out);
    ByteArrayOutputStream b=new ByteArrayOutputStream();System.setOut(new PrintStream(b,true,"US-ASCII"));run();System.setOut(out);byte[] first=b.toByteArray();out.write(first);System.err.println("cases="+(new String(first,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-6)+"; output_sha256="+sha(first));
  }
}
