import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.*;

/** Native snapshots immediately before and after fd.j for both roof edits. */
public final class LightRoofEditStateOracle {
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IOException("wrong JAR");
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,wi.class,eb.class,st.class})
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar)) throw new IOException("class outside JAR");
    PrintStream out=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    try {
      LightUpdateOracle.W w=LightUpdateOracle.world(); var c=LightRoofHoleOracle.cases()[0];
      for(var seed:c.seed()) LightRoofHoleOracle.put(w,seed);
      for(var step:c.steps()) {
        out.println("phase\t"+step.phase());
        StringBuilder before=new StringBuilder(); LightRoofHoleOracle.stateRows(w,"roof", "before",before); out.print(before);
        LightUpdateOracle.obj(w,fd.class,"r",new Random(0));
        LightUpdateOracle.obj(w,fd.class,"b",new ArrayList<>());
        LightUpdateOracle.obj(w,fd.class,"D",new ArrayList<>());
        LightUpdateOracle.integer(w,fd.class,"q",0);
        var cell=step.cell();
        if(!w.a(cell.x(),cell.y(),cell.z(),cell.id(),cell.meta())) throw new IOException("setter failed");
        w.a(eb.a,cell.x()-1,cell.y()-1,cell.z()-1,cell.x()+1,cell.y()+1,cell.z()+1);
        var field=fd.class.getDeclaredField("C"); field.setAccessible(true);
        @SuppressWarnings("unchecked") List<st> q=(List<st>)field.get(w);
        for(st r:q) out.printf("queue\t%s\t%d\t%d\t%d\t%d\t%d\t%d%n",r.a==eb.a?"s":"b",r.b,r.c,r.d,r.e,r.f,r.g);
        StringBuilder data=new StringBuilder(); LightRoofHoleOracle.stateRows(w,"roof", "queued",data); out.print(data);
        int guard=0;while(w.j())if(++guard>1000)throw new IOException("queue failed to settle");
        data.setLength(0); LightRoofHoleOracle.stateRows(w,"roof","settled",data); out.print(data);
      }
    } finally {System.setOut(out);}
  }
}
