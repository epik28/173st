import java.lang.reflect.Field;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
public final class ChestClickOracle {
 static class Player extends gs {Player(){super(null);}public void v(){}}
 static String item(iz x){return x==null?"-":x.c+":"+x.a+":"+x.i();}
 static void emit(String name,js chest,ix inv) {StringBuilder s=new StringBuilder(name).append('\t').append(item(inv.i())).append('\t');for(int i=0;i<27;i++){if(i>0)s.append(',');s.append(item(chest.f_(i)));}s.append('\t');for(int i=0;i<36;i++){if(i>0)s.append(',');s.append(item(inv.a[i]));}System.out.println(s);}
 static void run(String name,int scenario)throws Exception {Field f=sun.misc.Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);var unsafe=(sun.misc.Unsafe)f.get(null);Player player=(Player)unsafe.allocateInstance(Player.class);ix inv=new ix(null);player.c=inv;inv.d=player;js chest=new js();cd c=new cd(inv,chest);
  switch(scenario){
   case 0 -> {chest.a(0,new iz(1,9,0));c.a(0,0,false,player);c.a(54,0,false,player);}
   case 1 -> {chest.a(0,new iz(1,9,0));c.a(0,1,false,player);c.a(54,1,false,player);}
   case 2 -> {chest.a(0,new iz(1,20,0));inv.a[0]=new iz(1,60,0);c.a(0,0,false,player);c.a(54,0,false,player);}
   case 3 -> {chest.a(0,new iz(1,20,0));inv.a[0]=new iz(3,4,0);c.a(0,0,false,player);c.a(54,0,false,player);}
   case 4 -> {chest.a(0,new iz(1,20,0));inv.a[0]=new iz(3,4,0);c.a(0,0,false,player);c.a(54,1,false,player);}
   case 5 -> {chest.a(0,new iz(1,20,0));inv.a[0]=new iz(1,64,0);c.a(0,0,false,player);c.a(54,1,false,player);}
   case 6 -> {chest.a(0,new iz(35,2,1));inv.a[0]=new iz(35,2,2);c.a(0,0,false,player);c.a(54,0,false,player);}
   case 7 -> {inv.a[9]=new iz(267,1,0);c.a(27,1,false,player);c.a(26,1,false,player);}
   default -> throw new AssertionError();
  }emit(name,chest,inv);
 }
 public static void main(String[]a)throws Exception {if(a.length!=1)throw new IllegalArgumentException();String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(a[0]))));if(!sha.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new Exception("bad jar");var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);String[] names={"left_move","right_split","merge","left_swap","right_swap","full_stack","wool_swap","tool_move"};for(int i=0;i<names.length;i++)run(names[i],i);}
}
