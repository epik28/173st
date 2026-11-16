import java.lang.reflect.Field;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
public final class ArmorClickOracle {
 static class Player extends gs {Player(){super(null);}public void v(){}}
 static String stack(iz s){return s==null?"-":s.c+":"+s.a+":"+s.i();}
 public static void main(String[] a)throws Exception {
  if(a.length!=1)throw new IllegalArgumentException("jar");Path jar=Path.of(a[0]).toRealPath();String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));if(!sha.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new Exception("bad jar");
  var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);
  Field f=sun.misc.Unsafe.class.getDeclaredField("theUnsafe");f.setAccessible(true);var unsafe=(sun.misc.Unsafe)f.get(null);Player player=(Player)unsafe.allocateInstance(Player.class);ix inv=new ix(null);player.c=inv;inv.d=player;aa c=new aa(inv,true);
  int[] ids=new int[22];for(int i=0;i<20;i++)ids[i]=298+i;ids[20]=1;ids[21]=267;
  for(int id:ids)for(int display=0;display<4;display++)for(int button=0;button<2;button++){
   Arrays.fill(inv.b,null);inv.b(new iz(id,1,0));c.a(5+display,button,false,player);
   System.out.println("equip\t"+id+"\t"+display+"\t"+button+"\t"+stack(inv.i())+"\t"+stack(inv.b[3-display]));
  }
  for(int display=0;display<4;display++)for(int button=0;button<2;button++){
   Arrays.fill(inv.b,null);inv.b[3-display]=new iz(298+display,1,2);inv.b((iz)null);c.a(5+display,button,false,player);
   System.out.println("unequip\t"+(298+display)+"\t"+display+"\t"+button+"\t"+stack(inv.i())+"\t"+stack(inv.b[3-display]));
   Arrays.fill(inv.b,null);inv.b[3-display]=new iz(298+display,1,2);inv.b(new iz(302+display,1,3));c.a(5+display,button,false,player);
   System.out.println("replace\t"+(302+display)+"\t"+display+"\t"+button+"\t"+stack(inv.i())+"\t"+stack(inv.b[3-display]));
  }
 }
}
