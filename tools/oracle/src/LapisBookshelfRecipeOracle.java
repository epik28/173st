import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Native lapis-block and bookshelf recipe captures for the pinned Beta 1.7.3 client. */
public final class LapisBookshelfRecipeOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
  static String classSha(Class<?> c)throws Exception{try(var in=c.getResourceAsStream("/"+c.getName()+".class")){return sha(in.readAllBytes());}}
  static int[] blank(){return new int[9];}
  static int[] damage(){return new int[9];}
  static void put(int[] ids,int[] dmg,int x,int y,int w,int id,int meta){ids[y*w+x]=id;dmg[y*w+x]=meta;}
  static iz query(int[] ids,int[] dmg,int w,int h)throws Exception {
    mq grid=new mq(new aa(new ix(null),true),3,3);
    for(int y=0;y<h;y++)for(int x=0;x<w;x++){int i=y*w+x;if(ids[i]!=0)grid.a(y*3+x,new iz(ids[i],1,dmg[i]));}
    return hk.a().a(grid);
  }
  static String slots(int[] ids,int[] d,int w,int h){StringJoiner j=new StringJoiner(",");for(int y=0;y<h;y++)for(int x=0;x<w;x++){int i=y*w+x;j.add(ids[i]==0?"-":ids[i]+":1:"+d[i]);}return j.toString();}
  static void row(String name,String grid,int[] ids,int[] d,int w,int h)throws Exception{iz r=query(ids,d,w,h);System.out.printf("%s\t%s\t%s\t%s%n",name,grid,slots(ids,d,w,h),r==null?"-":r.c+":"+r.a+":"+r.i());}
  static void lapis(String name,int count,int meta)throws Exception{int[] a=blank(),d=damage();for(int i=0;i<count;i++){a[i]=351;d[i]=meta;}row(name,"3x3",a,d,3,3);}
  static void run()throws Exception{
    System.out.println("#LAPIS_BOOKSHELF_RECIPES_NATIVE\t1\t"+JAR_SHA);
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class})System.out.println("#class_sha256\t"+c.getName()+"\t"+classSha(c));
    System.out.println("#case\tgrid\tslots_id:count:damage\tresult_id:count:damage");
    Class.forName("uu");hk.a();
    lapis("lapis_9_damage4",9,4);lapis("lapis_8_damage4",8,4);lapis("lapis_9_damage0",9,0);lapis("lapis_9_damage3",9,3);
    int[] ids=blank(),d=damage();int[] perm={4,0,8,2,6,1,7,3,5};for(int i=0;i<9;i++){ids[perm[i]]=351;d[perm[i]]=4;}row("lapis_9_damage4_shuffled", "3x3",ids,d,3,3);
    for(int pos=0;pos<4;pos++){ids=new int[4];d=new int[4];ids[pos]=351;d[pos]=4;row("lapis_inventory_2x2_slot"+pos,"2x2",ids,d,2,2);}
    ids=blank();d=damage();for(int i=0;i<9;i++){ids[i]=351;d[i]=4;}d[8]=0;row("lapis_mixed_damage", "3x3",ids,d,3,3);
    // Full-size shaped bookshelf pattern: planks on top and bottom, books in the center.
    ids=blank();d=damage();for(int x=0;x<3;x++){put(ids,d,x,0,3,5,0);put(ids,d,x,1,3,340,0);put(ids,d,x,2,3,5,0);}row("bookshelf_canonical", "3x3",ids,d,3,3);
    ids=blank();d=damage();for(int x=0;x<3;x++){put(ids,d,x,0,3,5,0);put(ids,d,x,1,3,340,0);put(ids,d,x,2,3,5,0);}ids[4]=5;row("bookshelf_missing_center_book", "3x3",ids,d,3,3);
    ids=blank();d=damage();for(int x=0;x<3;x++){put(ids,d,x,0,3,5,0);put(ids,d,x,1,3,340,0);put(ids,d,x,2,3,5,0);}ids[4]=339;row("bookshelf_wrong_center_item", "3x3",ids,d,3,3);
    ids=blank();d=damage();for(int x=0;x<3;x++){put(ids,d,x,0,3,5,0);put(ids,d,x,1,3,340,0);put(ids,d,x,2,3,5,0);}for(int i=0;i<9;i++)if(ids[i]==340)ids[i]=5;else if(ids[i]==5)ids[i]=340;row("bookshelf_wrong_orientation", "3x3",ids,d,3,3);
    for(int pos=0;pos<4;pos++){ids=blank();d=damage();int x=pos%2,y=pos/2;put(ids,d,x,y,2,5,0);put(ids,d,x+1,y,2,340,0);put(ids,d,x,y+1,2,5,0);put(ids,d,x+1,y+1,2,340,0);row("bookshelf_inventory_offset"+pos,"2x2",ids,d,2,2);}
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1)throw new IllegalArgumentException("CLIENT_JAR");Path jar=Path.of(args[0]).toRealPath();if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("wrong JAR");
    for(Class<?> c:new Class<?>[]{aa.class,hk.class,mq.class,iz.class,uu.class})if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("native class outside jar: "+c.getName());
    PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");hk.a();new aa(new ix(null),true);System.setOut(out);ByteArrayOutputStream b=new ByteArrayOutputStream();System.setOut(new PrintStream(b,true,"US-ASCII"));run();System.setOut(out);byte[] first=b.toByteArray();out.write(first);System.err.println("cases="+(new String(first,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-7)+"; output_sha256="+sha(first));
  }
}
