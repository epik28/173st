import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.*;

/** Native fd.a region enqueue/st.a merge and fd.j LIFO ordering, independent of propagation. */
public final class LightQueueModelOracle {
  static String queue(List<st> q) throws Exception {
    StringJoiner rows=new StringJoiner("|");
    for(st s:q) rows.add((s.a==eb.a?"s":"b")+","+s.b+","+s.c+","+s.d+","+s.e+","+s.f+","+s.g);
    return LightUpdateOracle.shaBytes(rows.toString().getBytes(StandardCharsets.US_ASCII));
  }
  static void enqueue(LightUpdateOracle.W w, List<st> q, eb type, int[] a, boolean merge, PrintStream out) throws Exception {
    w.a(type,a[0],a[1],a[2],a[3],a[4],a[5],merge);
    out.printf("add\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%s%n",type==eb.a?"s":"b",a[0],a[1],a[2],a[3],a[4],a[5],merge?1:0,queue(q));
  }
  public static void main(String[] args) throws Exception {
    Path jar=Path.of(args[0]).toRealPath();
    if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IOException("wrong client JAR");
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,wi.class,eb.class,st.class})
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar)) throw new IOException("native class outside JAR");
    PrintStream out=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    try {
      LightUpdateOracle.W w=LightUpdateOracle.world();
      ArrayList<st> q=new ArrayList<>(); LightUpdateOracle.obj(w,fd.class,"C",q);
      Random rng=new Random(547932); int[] last={8,64,8,8,64,8};
      for(int i=0;i<1500;i++) {
        if(!q.isEmpty() && rng.nextInt(3)==0) {
          st s=q.remove(q.size()-1);
          out.printf("pop\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t-\t%s%n",s.a==eb.a?"s":"b",s.b,s.c,s.d,s.e,s.f,s.g,queue(q));
          continue;
        }
        int x,z,y;
        if(rng.nextInt(3)!=0) { x=Math.max(0,Math.min(15,last[0]+rng.nextInt(3)-1)); y=Math.max(1,Math.min(126,last[1]+rng.nextInt(3)-1)); z=Math.max(0,Math.min(15,last[2]+rng.nextInt(3)-1)); }
        else { x=rng.nextInt(16); y=60+rng.nextInt(10); z=rng.nextInt(16); }
        int[] a={x,y,z,Math.min(15,x+rng.nextInt(3)),Math.min(127,y+rng.nextInt(3)),Math.min(15,z+rng.nextInt(3))};
        last=a; enqueue(w,q,rng.nextBoolean()?eb.a:eb.b,a,rng.nextInt(5)!=0,out);
      }
    } finally { System.setOut(out); }
  }
}
