import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native lapis-block unpack recipe positions in 2x2 inventory and 3x3 table. */
public final class LapisUnpackOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String cls(Class<?> c)throws Exception{try(var in=c.getResourceAsStream("/"+c.getName()+".class")){return sha(in.readAllBytes());}}
  static String result(iz v){return v==null?"-":v.c+":"+v.a+":"+v.i();}
  static String slots(int[] a){StringJoiner j=new StringJoiner(",");for(int id:a)j.add(id==0?"-":id+":1:0");return j.toString();}
  static int[] single(int n,int slot){int[] a=new int[n];a[slot]=22;return a;}
  static void run()throws Exception{
    System.out.println("#LAPIS_UNPACK_NATIVE\t1\t"+JAR_SHA);
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class})System.out.println("#class_sha256\t"+c.getName()+"\t"+cls(c));
    System.out.println("#case\tgrid\tslots_id:count:damage\tresult_id:count:damage");
    aa inv=new aa(new ix(null),true);
    for(int s=0;s<4;s++){int[] a=single(4,s);for(int i=0;i<4;i++)inv.a.a(i,a[i]==0?null:new iz(a[i],1,0));System.out.printf("unpack_inventory_slot%d\t2x2\t%s\t%s%n",s,slots(a),result(inv.b.f_(0)));}
    for(int s=0;s<9;s++){int[] a=single(9,s);mq g=new mq(inv,3,3);for(int i=0;i<9;i++)if(a[i]!=0)g.a(i,new iz(a[i],1,0));System.out.printf("unpack_table_slot%d\t3x3\t%s\t%s%n",s,slots(a),result(hk.a().a(g)));}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("CLIENT_JAR");Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("wrong JAR");
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class,uu.class})if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("native class outside jar: "+c.getName());
    PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");hk.a();new aa(new ix(null),true);System.setOut(out);
    ByteArrayOutputStream b=new ByteArrayOutputStream();System.setOut(new PrintStream(b,true,"US-ASCII"));run();System.setOut(out);byte[] first=b.toByteArray();out.write(first);System.err.println("cases="+(new String(first,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-6)+"; output_sha256="+sha(first));
  }
}
