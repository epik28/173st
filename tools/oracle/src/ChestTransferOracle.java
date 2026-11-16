import java.lang.reflect.Field;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
public final class ChestTransferOracle {
 static class Player extends gs {Player(){super(null);}public void v(){}}
 static String item(iz x){return x==null?"-":x.c+":"+x.a+":"+x.i();}
 static void emit(String name,js chest,ix inv) {StringBuilder s=new StringBuilder(name).append('\t');for(int i=0;i<27;i++){if(i>0)s.append(',');s.append(item(chest.f_(i)));}s.append('\t');for(int i=0;i<36;i++){if(i>0)s.append(',');s.append(item(inv.a[i]));}System.out.println(s);}
 static void run(String name,int scenario)throws Exception {Field f=sun.misc.Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);var unsafe=(sun.misc.Unsafe)f.get(null);Player player=(Player)unsafe.allocateInstance(Player.class);ix inv=new ix(null);player.c=inv;inv.d=player;js chest=new js();cd container=new cd(inv,chest);
  switch(scenario){
   case 0 -> {chest.a(0,new iz(1,20,0));container.a(0,0,true,player);}
   case 1 -> {inv.a[0]=new iz(1,20,0);container.a(54,0,true,player);}
   case 2 -> {chest.a(0,new iz(1,20,0));inv.a[8]=new iz(1,60,0);container.a(0,0,true,player);}
   case 3 -> {inv.a[0]=new iz(1,20,0);chest.a(0,new iz(1,60,0));container.a(54,0,true,player);}
   case 4 -> {chest.a(0,new iz(1,20,0));for(int i=0;i<36;i++)inv.a[i]=new iz(3,64,0);container.a(0,0,true,player);}
   case 5 -> {chest.a(0,new iz(267,1,0));container.a(0,0,true,player);}
   case 6 -> {chest.a(0,new iz(35,2,1));inv.a[8]=new iz(35,2,2);container.a(0,0,true,player);}
   case 7 -> {inv.a[0]=new iz(17,3,1);chest.a(0,new iz(17,2,2));container.a(54,0,true,player);}
   default -> throw new AssertionError();
  }emit(name,chest,inv);
 }
 public static void main(String[]a)throws Exception {if(a.length!=1)throw new IllegalArgumentException();String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(a[0]))));if(!sha.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new Exception("bad jar");var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);String[] names={"chest_empty","player_empty","chest_merge","player_merge","player_full","tool","wool_variant","log_variant"};for(int i=0;i<names.length;i++)run(names[i],i);}
}
