import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.*;

/** Observe native fd.j queue operations without substituting native processing. */
public final class LightQueueTrace {
  static final class Trace extends ArrayList<st> {
    final IdentityHashMap<st,String> prior = new IdentityHashMap<>();
    final MessageDigest digest;
    int added, removed, merged, max, nonLifo;
    Trace() throws Exception { digest = MessageDigest.getInstance("SHA-256"); }
    String describe(st v) {
      return (v.a == eb.a ? "sky" : v.a == eb.b ? "block" : "unknown") + ":" +
        v.b + "," + v.c + "," + v.d + ":" + v.e + "," + v.f + "," + v.g;
    }
    void event(String s) {
      digest.update((s+"\n").getBytes(StandardCharsets.US_ASCII));
      if ("1".equals(System.getenv("LIGHT_QUEUE_TRACE"))) System.err.println(s);
    }
    void observe(st v) {
      String now = describe(v), was = prior.put(v, now);
      if (was != null && !was.equals(now)) { merged++; event("mutate " + was + " -> " + now); }
    }
    @Override public boolean add(st v) {
      observe(v); event("add " + describe(v)); added++;
      boolean result = super.add(v); max = Math.max(max,size()); return result;
    }
    @Override public st get(int i) { st v=super.get(i); observe(v); return v; }
    @Override public st remove(int i) {
      if(i != size()-1) nonLifo++;
      st v=super.remove(i); observe(v); prior.remove(v);
      event("remove " + describe(v)); removed++; return v;
    }
    void report(String phase) {
      System.out.printf("queue\t%s\tadded=%d\tremoved=%d\tmutated=%d\tmax=%d\tnon_lifo=%d\tremaining=%d\tevents_sha256=%s%n",
        phase,added,removed,merged,max,nonLifo,size(),HexFormat.of().formatHex(digest.digest()));
    }
  }
  static void resetEdit(LightUpdateOracle.W w) throws Exception {
    LightUpdateOracle.obj(w,fd.class,"r",new Random(0L));
    LightUpdateOracle.obj(w,fd.class,"b",new ArrayList<>());
    LightUpdateOracle.obj(w,fd.class,"D",new ArrayList<>());
    LightUpdateOracle.integer(w,fd.class,"q",0);
  }
  static void roof(LightUpdateOracle.W w, PrintStream output) throws Exception {
    var c = LightRoofHoleOracle.cases()[0];
    for (var seed : c.seed()) LightRoofHoleOracle.put(w,seed);
    output.println("state\troof-before\t"+LightUpdateOracle.stateDigest(w));
    for (var step : c.steps()) {
      resetEdit(w); Trace trace=new Trace(); LightUpdateOracle.obj(w,fd.class,"C",trace);
      var cell=step.cell();
      if (!w.a(cell.x(),cell.y(),cell.z(),cell.id(),cell.meta())) throw new IOException("setter failed");
      LightUpdateOracle.settle(w,cell.x(),cell.y(),cell.z());
      System.setOut(output); trace.report(step.phase());
      output.println("state\t"+step.phase()+"\t"+LightUpdateOracle.stateDigest(w));
      System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    }
  }
  static void sparse(LightUpdateOracle.W w, PrintStream output) throws Exception {
    w.chunks.keySet().removeIf(k -> k != LightUpdateOracle.key(-1, 0) && k != LightUpdateOracle.key(0, 0));
    for (lm c : w.chunks.values()) c.f=new wi(32768);
    Trace trace=new Trace(); LightUpdateOracle.obj(w,fd.class,"C",trace);
    w.a(eb.a,-3,0,4,-1,127,6);
    int guard=0; while(w.j()) if(++guard>1000) throw new IOException("queue did not settle");
    byte[] sky=new byte[65536]; int i=0;
    for(int x=-16;x<16;x++)for(int y=0;y<128;y++)for(int z=0;z<16;z++)
      sky[i++]=(byte)w.c(x>>4,0).f.a(x&15,y,z);
    System.setOut(output); trace.report("sparse");
    output.println("sky\tsparse\t"+LightUpdateOracle.shaBytes(sky));
  }
  public static void main(String[] args) throws Exception {
    if(args.length!=2) throw new IOException("usage: LightQueueTrace CLIENT_JAR roof|sparse");
    Path jar=Path.of(args[0]).toRealPath();
    if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IOException("wrong client JAR");
    for(Class<?> c:new Class<?>[]{fd.class,lm.class,wi.class,eb.class,st.class})
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
        throw new IOException("native class outside pinned JAR");
    PrintStream output=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    try {
      LightUpdateOracle.W w=LightUpdateOracle.world();
      switch(args[1]) { case "roof" -> roof(w,output); case "sparse" -> sparse(w,output);
        default -> throw new IOException("unknown scenario"); }
    } finally { System.setOut(output); }
  }
}
