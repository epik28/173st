import java.nio.file.*;
import java.security.MessageDigest;
import java.util.HexFormat;
public final class PlayerArmorSaveOracle {
 public static void main(String[] args)throws Exception {
  if(args.length!=1)throw new IllegalArgumentException("jar");Path jar=Path.of(args[0]).toRealPath();String hash=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));if(!hash.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new Exception("bad jar");
  var out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");System.setOut(out);
  ix inventory=new ix(null);for(int i=0;i<4;i++)inventory.b[i]=new iz(301-i,1,i+1);sp saved=inventory.a(new sp());for(int i=0;i<saved.c();i++){nu tag=(nu)saved.a(i);System.out.println(tag.c("Slot")+"\t"+tag.d("id")+"\t"+tag.c("Count")+"\t"+tag.d("Damage"));}
  ix restored=new ix(null);restored.b(saved);for(int i=0;i<4;i++)if(restored.b[i]==null||restored.b[i].c!=301-i||restored.b[i].i()!=i+1)throw new AssertionError("native restore");
 }
}
