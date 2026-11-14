import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.*;
/** Native block drop-count, item ID and damage callbacks, without entity spawn. */
public final class BlockDropOracle {
 public static void main(String[] args)throws Exception {
  if(args.length!=1 || !HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(args[0])))).equals(FallHealthOracle.SHA))throw new IllegalArgumentException("expected pinned client JAR");
  java.io.PrintStream out=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("yr");System.setOut(out);
  java.lang.reflect.Method damage=uu.class.getDeclaredMethod("b_",int.class);damage.setAccessible(true);
  System.out.println("block\tmetadata\tseed\tcount\titem\tdamage");
  for(int id=1;id<256;id++)if(uu.m[id]!=null)for(int meta=0;meta<16;meta++)for(long seed:new long[]{0,1,2,3,17,42,100,1000}){
    Random r=new Random(seed);uu block=uu.m[id];int n=block.a(r);int item=block.a(meta,r);int dmg=(Integer)damage.invoke(block,meta);
    System.out.printf(Locale.ROOT,"%d\t%d\t%d\t%d\t%d\t%d%n",id,meta,seed,n,item,dmg);
  }
 }
}
