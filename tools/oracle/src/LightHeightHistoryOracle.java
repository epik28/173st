import java.io.*;
import java.nio.file.Path;
import java.util.*;

/** Show native height can differ for identical block IDs after two native paths. */
public final class LightHeightHistoryOracle {
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong JAR");
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,wi.class,eb.class,st.class})
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("class outside JAR");
    PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    try {
      LightUpdateOracle.W rebuilt=LightUpdateOracle.world(); lm a=rebuilt.c(0,0);
      a.b[(8<<11)|(8<<7)|127]=1; a.c();
      LightUpdateOracle.W edited=LightUpdateOracle.world(); lm b=edited.c(0,0);
      LightUpdateOracle.obj(edited,fd.class,"r",new Random(0));
      LightUpdateOracle.obj(edited,fd.class,"b",new ArrayList<>());
      LightUpdateOracle.obj(edited,fd.class,"D",new ArrayList<>());
      LightUpdateOracle.integer(edited,fd.class,"q",0);
      if(!edited.a(8,127,8,1,0))throw new IOException("setter failed");
      if(!Arrays.equals(a.b,b.b)||!Arrays.equals(a.e.a,b.e.a))throw new IOException("blocks or metadata differ");
      out.printf("same_blocks\ttrue%nrebuilt_height\t%d%nincremental_height\t%d%n",a.h[(8<<4)|8]&255,b.h[(8<<4)|8]&255);
    } finally {System.setOut(out);}
  }
}
