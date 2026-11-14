import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;

/** Capture original world stairs render vertices without a GL draw. */
public final class StairsVisibilityOracle {
  static int meta, face;
  static String hex(int value) { return String.format(Locale.ROOT,"%08x",value); }
  public static void main(String[] args) throws Exception {
    if(args.length!=1)throw new IllegalArgumentException("CLIENT_JAR");
    Path jar=Path.of(args[0]).toRealPath();
    String sha=HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(jar)));
    if(!sha.equals("af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"))throw new IllegalArgumentException("wrong jar");
    for(Class<?> c:List.of(cv.class,uu.class,nw.class,xp.class)) if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IllegalArgumentException("wrong class origin");
    PrintStream output=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));uu[] blocks={uu.m[53],uu.m[67]};System.setOut(output);
    xp world=(xp)Proxy.newProxyInstance(xp.class.getClassLoader(),new Class[]{xp.class},(p,m,a)->{
      Class<?> type=m.getReturnType();if(type==int.class)return m.getName().equals("e")?meta:0;
      if(type==float.class)return 1f;if(type==boolean.class && m.getName().equals("g")){int x=(int)a[0],y=(int)a[1],z=(int)a[2];return switch(face){case 0->y==-1;case 1->y==1;case 2->z==-1;case 3->z==1;case 4->x==-1;default->x==1;};}if(type==boolean.class)return false;return null;});
    cv renderer=new cv(world);nw tess=nw.a;Field dataF=nw.class.getDeclaredField("g"),offsetF=nw.class.getDeclaredField("o");dataF.setAccessible(true);offsetF.setAccessible(true);int[] data=(int[])dataF.get(tess);tess.b();
    System.out.println("# native beta 1.7.3 stairs render; xyz/uv/color/normal/light words; brightness=1");
    for(meta=0;meta<4;meta++)for(face=0;face<6;face++){
      uu block=blocks[0];offsetF.setInt(tess,0);block.a(world,0,0,0);renderer.b(block,0,0,0);int n=offsetF.getInt(tess);
      output.println("case\t"+meta+"\t"+face+"\t"+(n/8));
      for(int i=0;i<n;i+=8){StringJoiner row=new StringJoiner("\t");row.add("vertex");for(int j=0;j<8;j++)row.add(hex(data[i+j]));output.println(row);}
    }
  }
}
