import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * Capture raw Beta 1.7.3 Tessellator geometry for redstone-related blocks by calling the real
 * {@code cv.b(uu,int,int,int)} renderer on a synthetic world backed by an {@code xp} proxy.
 * No native World/Chunk is loaded and no GL draw/flush happens.
 */
public final class RedstoneRenderOracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String SUITE="REDSTONE-RENDER-001-C01\tids=55,75,76,69,77,93,94,33,29,34,36,23,54"
      +"\twire=meta0..15x{isolated,north,east,south,west,cross-wire,cross-solid}"
      +"\ttorch=75,76xmeta1..5\tlever=69xmeta1..6\tbutton=77xmeta1..6"
      +"\trepeater=93,94xmeta0..3\tpiston=33,29xmeta0..5,8..13"
      +"\thead=34,36xmeta0..5\tdispenser=23xmeta0..5\tchest=54xmeta0..3";
  static final String SETUP="synthetic xp proxy with native fd semantics; direct cv.b(uu,int,int,int); raw nw.g words; no native World/Chunk; no GL draw/flush";
  static final String[] CLASS_NAMES={"uu","cv","nw","xp","sm","db","xr","oi","wo","jq","h","ut","xq","e","vm","rw","ln","jj","bt"};
  static final Class<?>[] CLASS_TYPES={uu.class,cv.class,nw.class,xp.class,sm.class,db.class,xr.class,oi.class,wo.class,jq.class,h.class,ut.class,xq.class,e.class,vm.class,rw.class,ln.class,jj.class,bt.class};
  record Cell(int id,int meta) {}
  record Sample(String name,int id,int meta,Map<Long,Cell> cells) {}
  static final Map<Long,Cell> CELLS=new HashMap<>();
  static final Map<String,Integer> CALLS=new TreeMap<>();
  static final int CX=0,CY=64,CZ=0;
  static Field materialField,tessDataField,tessOffsetField,tessVertexCountField;

  static long key(int x,int y,int z) { return ((long)x << 42) ^ ((long)y << 21) ^ (z & 0x1fffffL); }
  static Cell cell(int x,int y,int z) { return CELLS.getOrDefault(key(x,y,z), new Cell(0,0)); }
  static String sha(byte[] bytes) throws Exception { return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes)); }
  static String classSha(Class<?> type) throws Exception {
    try (InputStream in=type.getResourceAsStream("/"+type.getName().replace('.','/')+".class")) {
      if(in==null) throw new IOException("missing class bytes: "+type.getName()); return sha(in.readAllBytes());
    }
  }
  static void fromJar(Class<?> type,Path jar)throws Exception {
    Path source=Path.of(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    if(!source.equals(jar))throw new IOException("class not loaded from pinned JAR: "+type.getName());
  }
  static int blockAt(int x,int y,int z) { return cell(x,y,z).id(); }
  static int metadataAt(int x,int y,int z) { return cell(x,y,z).meta(); }
  static void put(int x,int y,int z,int id,int meta) { if(id==0)CELLS.remove(key(x,y,z));else CELLS.put(key(x,y,z),new Cell(id,meta)); }
  static void floor() { for(int x=-1;x<=1;x++)for(int z=-1;z<=1;z++)put(x,CY-1,z,1,0); }
  static Sample sample(String name,int id,int meta,java.util.function.Consumer<Void> setup) {
    CELLS.clear(); floor(); setup.accept(null); return new Sample(name,id,meta,new HashMap<>(CELLS));
  }
  static List<Sample> samples() {
    List<Sample> result=new ArrayList<>();
    for(int meta=0;meta<16;meta++) {
      final int m=meta;
      for(String side:new String[]{"isolated","north","east","south","west","cross-wire","cross-solid"}) {
        result.add(sample("wire-"+m+"-"+side,55,m,v->{
          put(CX,CY,CZ,55,m);
          int neighbour=side.equals("cross-solid")?1:55;
          switch(side) {
            case "north": put(CX,CY,CZ-1,neighbour,0); break;
            case "east": put(CX+1,CY,CZ,neighbour,0); break;
            case "south": put(CX,CY,CZ+1,neighbour,0); break;
            case "west": put(CX-1,CY,CZ,neighbour,0); break;
            case "cross-wire": case "cross-solid":
              put(CX,CY,CZ-1,neighbour,0);put(CX+1,CY,CZ,neighbour,0);
              put(CX,CY,CZ+1,neighbour,0);put(CX-1,CY,CZ,neighbour,0); break;
            default: break;
          }
        }));
      }
    }
    for(int id:new int[]{75,76})for(int meta=1;meta<=5;meta++) {
      final int blockId=id, level=meta;
      result.add(sample("torch-"+blockId+"-"+level,blockId,level,v->put(CX,CY,CZ,blockId,level)));
    }
    for(int meta=1;meta<=6;meta++) {
      final int level=meta;
      result.add(sample("lever-"+level,69,level,v->put(CX,CY,CZ,69,level)));
      result.add(sample("button-"+level,77,level,v->put(CX,CY,CZ,77,level)));
    }
    for(int id:new int[]{93,94})for(int meta=0;meta<=3;meta++) {
      final int blockId=id, level=meta;
      result.add(sample("repeater-"+blockId+"-"+level,blockId,level,v->put(CX,CY,CZ,blockId,level)));
    }
    for(int id:new int[]{33,29})for(int meta:new int[]{0,1,2,3,4,5,8,9,10,11,12,13}) {
      final int blockId=id, level=meta;
      result.add(sample("piston-"+blockId+"-"+level,blockId,level,v->put(CX,CY,CZ,blockId,level)));
    }
    for(int id:new int[]{34,36})for(int meta=0;meta<=5;meta++) {
      final int blockId=id, level=meta;
      result.add(sample("head-"+blockId+"-"+level,blockId,level,v->put(CX,CY,CZ,blockId,level)));
    }
    for(int meta=0;meta<=5;meta++) {
      final int level=meta;
      result.add(sample("dispenser-"+level,23,level,v->put(CX,CY,CZ,23,level)));
    }
    for(int meta=0;meta<=3;meta++) {
      final int level=meta;
      result.add(sample("chest-"+level,54,level,v->put(CX,CY,CZ,54,level)));
    }
    return result;
  }
  static Object world() {
    return Proxy.newProxyInstance(xp.class.getClassLoader(),new Class[]{xp.class},(p,m,a)->{
      String signature=m.getName()+"/"+(a==null?0:a.length); CALLS.merge(signature,1,Integer::sum);
      int x=a!=null&&a.length>0&&a[0] instanceof Integer?(int)a[0]:0;
      int y=a!=null&&a.length>1&&a[1] instanceof Integer?(int)a[1]:0;
      int z=a!=null&&a.length>2&&a[2] instanceof Integer?(int)a[2]:0;
      int id=blockAt(x,y,z);
      switch(m.getName()) {
        case "a": return m.getReturnType()==int.class?(Object)id:(Object)1.0f;
        case "b": return null;
        case "e": return metadataAt(x,y,z);
        case "f": return id==0?ln.a:materialField.get(uu.m[id]);
        case "g": return id!=0&&uu.m[id].c();
        case "h": return id!=0&&uu.m[id].bA.h()&&uu.m[id].d();
        case "c": return 1.0f;
        default: break;
      }
      Class<?> r=m.getReturnType();
      if(r==boolean.class)return false;
      if(r==int.class)return 0;
      if(r==float.class)return 1.0f;
      if(r==double.class)return 1.0d;
      return null;
    });
  }
  static void emit(PrintStream out,cv renderer,nw tess,Sample s)throws Exception {
    CELLS.clear();CELLS.putAll(s.cells());
    tessOffsetField.setInt(tess,0);tessVertexCountField.setInt(tess,0);
    boolean rendered=renderer.b(uu.m[s.id()],CX,CY,CZ);
    int end=tessOffsetField.getInt(tess);int count=end/8;
    out.printf(Locale.ROOT,"case\t%s\t%d\t%d\t%d\t%d%n",s.name(),s.id(),s.meta(),rendered?1:0,count);
    int[] words=(int[])tessDataField.get(tess);
    for(int i=0;i<end;i+=8){out.print("vertex\t"+s.name()+"\t"+(i/8));for(int j=0;j<8;j++)out.printf(Locale.ROOT,"\t%08x",words[i+j]);out.println();}
  }
  public static void main(String[] args) {
    PrintStream report=System.out;
    try {
      if(args.length!=1)throw new IllegalArgumentException("usage: RedstoneRenderOracle CLIENT_JAR");
      Path jar=Path.of(args[0]).toRealPath();
      if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("wrong client JAR SHA-256");
      System.setOut(new PrintStream(OutputStream.nullOutputStream()));
      materialField=uu.class.getDeclaredField("bA");materialField.setAccessible(true);
      for(Class<?> type:CLASS_TYPES)fromJar(type,jar);
      ByteArrayOutputStream bootstrap=new ByteArrayOutputStream();System.setOut(new PrintStream(bootstrap,true,StandardCharsets.UTF_8));
      Object proxy=world();cv renderer=new cv((xp)proxy);nw tess=nw.a;
      uu registry=uu.m[9]; // Force registry bootstrap while its output is captured.
      tessDataField=nw.class.getDeclaredField("g");tessDataField.setAccessible(true);
      tessOffsetField=nw.class.getDeclaredField("o");tessOffsetField.setAccessible(true);
      tessVertexCountField=nw.class.getDeclaredField("h");tessVertexCountField.setAccessible(true);
      tess.b();
      System.setOut(report);
      StringBuilder header=new StringBuilder("#REDSTONE_RENDER_NATIVE\t1\tjar="+JAR_SHA);
      for(int i=0;i<CLASS_NAMES.length;i++)header.append('\t').append(CLASS_NAMES[i]).append('=').append(classSha(CLASS_TYPES[i]));
      report.println(header);
      report.println("#bootstrap\tbytes="+bootstrap.size()+"\tsha256="+sha(bootstrap.toByteArray())+"\tbase64="+Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      report.println("#input\t"+SUITE+"\tsha256="+sha(SUITE.getBytes(StandardCharsets.US_ASCII)));
      report.println("#setup\t"+SETUP);
      List<Sample> samples=samples();report.println("#cases\t"+samples.size());
      for(Sample sample:samples)emit(report,renderer,tess,sample);
      report.println("#native_calls\tcv.b(uu,int,int,int)="+samples.size()+"\tgl_draw=0\tgl_flush=0\tworld_native_loads=0");
      for(var call:CALLS.entrySet())report.println("#world_call\t"+call.getKey()+"\t"+call.getValue());
      report.flush();
    } catch(Throwable error) { error.printStackTrace(System.err);System.exit(1); }
  }
}
