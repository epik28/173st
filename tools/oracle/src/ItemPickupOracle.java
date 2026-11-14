import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.*;
import sun.misc.Unsafe;
/** Native item entity pickup into a synthetic player's main inventory. */
public final class ItemPickupOracle {
 static final class World extends fd {
  World(){super((wt)null,"unused",0L);}
  @Override public void a(sn e,String s,float v,float p){}
 }
 static final class Player extends gs {
  Player(){super(null);}
  @Override public void v(){}
  @Override public void b(sn e,int count){}
  @Override public void a(vr stat,int amount){}
 }
 public static void main(String[] args)throws Exception {
  if(args.length!=1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA))throw new IllegalArgumentException("expected pinned client JAR");
  Field f=Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);Unsafe u=(Unsafe)f.get(null);
  World w=(World)u.allocateInstance(World.class);Player p=(Player)u.allocateInstance(Player.class);p.aI=w;
  java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("yr");Class.forName("ep");System.setOut(out);
  System.out.println("id\tcount\tdelay\tslot0_before\tempty_slot\tslot0_after\tslot1_after\tremaining\tremoved");
  for(int id:new int[]{1,4,17,35})for(int count:new int[]{1,5,20})for(int delay:new int[]{0,1,10})for(int slot:new int[]{0,60,63,64})for(boolean empty:new boolean[]{false,true}) {
    ix inv=new ix(p);p.c=inv;for(int i=0;i<36;i++)inv.a[i]=new iz(3,64,0);if(slot==0)inv.a[0]=null;else inv.a[0]=new iz(id,slot,0);if(empty)inv.a[1]=null;
    hl entity=new hl(w,0.5,10,0.5,new iz(id,count,0));entity.c=delay;
    System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));entity.b(p);System.setOut(out);
    System.out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%b\t%s\t%s\t%d\t%b%n",id,count,delay,slot,empty,inv.a[0]==null?"-":inv.a[0].c+":"+inv.a[0].a,inv.a[1]==null?"-":inv.a[1].c+":"+inv.a[1].a,entity.a.a,entity.be);
  }
 }
}
