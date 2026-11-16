import java.lang.reflect.Field;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
public final class PlayerRightSwapOracle {
 static class Player extends gs {Player(){super(null);} public void v(){}}
 static String stack(iz x){return x==null?"-":x.c+":"+x.a+":"+x.i();}
 public static void main(String[] args)throws Exception{
  if(args.length!=1)throw new IllegalArgumentException("jar");Path jar=Path.of(args[0]).toRealPath();String hash=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));if(!hash.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new Exception("bad jar");
  var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);
  Field f=sun.misc.Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);var unsafe=(sun.misc.Unsafe)f.get(null);Player player=(Player)unsafe.allocateInstance(Player.class);ix inv=new ix(null);player.c=inv;inv.d=player;aa container=new aa(inv,true);
  inv.a[9]=new iz(1,20,0);inv.a[10]=new iz(3,4,0);container.a(9,0,false,player);container.a(10,1,false,player);
  System.out.println("right_swap\t"+stack(inv.i())+"\t"+stack(inv.a[9])+"\t"+stack(inv.a[10]));
 }
}
