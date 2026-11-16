import java.io.*;import java.nio.file.*;import java.security.*;import java.util.*;
/** Native ItemBlock placement sweeps for additional survival-accessible cubes. */
public final class SafeCubePlacementOracle {
 static final String SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
 static final int[] IDS={22,25,43,47};
 static String sha(byte[] b)throws Exception{return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b));}
 static byte[] run(Path jar)throws Exception{
  if(!sha(Files.readAllBytes(jar)).equals(SHA)||!Path.of(uu.class.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IllegalArgumentException("wrong pinned client");
  PrintStream real=System.out;System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));Class.forName("uu");Class.forName("gm");java.io.ByteArrayOutputStream bytes=new java.io.ByteArrayOutputStream();PrintStream out=new PrintStream(bytes,true,"US-ASCII");System.setOut(out);
  out.println("#SAFE_CUBE_PLACE_NATIVE\t1\t"+SHA);out.println("#case\titem_id\titem_damage\tside\taction\ttarget_after\tadjacent_after\tcount_before\tcount_after\tdamage_before\tdamage_after");
  for(int id:IDS)for(int side=0;side<6;side++)out.println(PlacementVariantOracle.capture("block_"+id+"_side_"+side,id,0,side));
  out.flush();System.setOut(real);return bytes.toByteArray();
 }
 public static void main(String[] args)throws Exception{if(args.length!=1)throw new IllegalArgumentException("jar");Path jar=Path.of(args[0]).toRealPath();byte[] a=run(jar),b=run(jar);if(!Arrays.equals(a,b))throw new AssertionError("repeat differs");System.out.write(a);System.err.println("repeat_identical=true; rows="+(new String(a,java.nio.charset.StandardCharsets.US_ASCII).lines().count()-2)+"; sha256="+sha(a));}
}
