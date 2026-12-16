import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * REDSTONE-RENDER-002-C01: capture raw Beta 1.7.3 Tessellator geometry for redstone-related
 * blocks in explicit neighbour scenes by calling the real {@code cv.b(uu,int,int,int)}
 * renderer on a synthetic world backed by an {@code xp} proxy.
 *
 * <p>The frozen scene file is authoritative: every row names the rendered block/metadata
 * and the exact neighbour cells (side {@code N,E,S,W,U,D} = {@code id:metadata}); omitted
 * sides are air. No native World/Chunk is loaded and no GL draw/flush happens.
 *
 * <p>This is a separate source file from REDSTONE-RENDER-001's oracle because that file is
 * byte-pinned by the accepted corpus audit ({@code oracle_source_sha256}); editing it would
 * invalidate the accepted fixture. The capture machinery is copied verbatim.
 */
public final class RedstoneRender002Oracle {
  static final String JAR_SHA="af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
  static final String SCHEMA="REDSTONE-RENDER-002-C01";
  static final String SETUP="synthetic xp proxy with native fd semantics; direct cv.b(uu,int,int,int); raw nw.g words; explicit neighbour cells from the frozen scene file; no native World/Chunk; no GL draw/flush";
  static final String[] CLASS_NAMES={"uu","cv","nw","xp","sm","db","xr","oi","wo","jq","h","ut","xq","e","vm","rw","ln","jj","bt"};
  static final Class<?>[] CLASS_TYPES={uu.class,cv.class,nw.class,xp.class,sm.class,db.class,xr.class,oi.class,wo.class,jq.class,h.class,ut.class,xq.class,e.class,vm.class,rw.class,ln.class,jj.class,bt.class};
  record Cell(int id,int meta) {}
  record Row(String name,int id,int meta,Map<Long,Cell> cells) {}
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

  static int canonical(String text,String what) {
    if(text.isEmpty()||(text.length()>1&&text.charAt(0)=='0')||!text.chars().allMatch(Character::isDigit))
      throw new IllegalArgumentException("non-canonical integer for "+what+": "+text);
    return Integer.parseInt(text);
  }

  static int[] sideOffset(String side) {
    switch(side) {
      case "N": return new int[]{0,0,-1};
      case "E": return new int[]{1,0,0};
      case "S": return new int[]{0,0,1};
      case "W": return new int[]{-1,0,0};
      case "U": return new int[]{0,1,0};
      case "D": return new int[]{0,-1,0};
      default: throw new IllegalArgumentException("unknown side: "+side);
    }
  }

  static List<Row> readScenes(Path file) throws IOException {
    List<String> lines=Files.readAllLines(file,StandardCharsets.US_ASCII);
    if(lines.size()<2||!lines.get(0).equals("#"+SCHEMA+" input"))
      throw new IllegalArgumentException("scene file header mismatch");
    if(!lines.get(1).equals("#schema\tname\tblock\tmetadata\tneighbours"))
      throw new IllegalArgumentException("scene file schema line mismatch");
    List<Row> rows=new ArrayList<>();
    Set<String> names=new HashSet<>();
    for(int index=2;index<lines.size();index++) {
      String line=lines.get(index);
      if(line.isEmpty()||line.startsWith("#"))continue;
      String[] fields=line.split("\t",-1);
      if(fields.length!=4)throw new IllegalArgumentException("scene row "+(index+1)+" must have 4 fields");
      String name=fields[0];
      if(name.isEmpty()||!name.chars().allMatch(c->c=='-'||(c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')))
        throw new IllegalArgumentException("invalid scene name: "+name);
      if(!names.add(name))throw new IllegalArgumentException("duplicate scene name: "+name);
      int id=canonical(fields[1],"scene block id");
      int meta=canonical(fields[2],"scene metadata");
      if(id<0||id>255||meta<0||meta>15)throw new IllegalArgumentException("scene block/meta out of range: "+name);
      Map<Long,Cell> cells=new HashMap<>();
      cells.put(key(CX,CY,CZ),new Cell(id,meta));
      if(!fields[3].isEmpty()) {
        Set<String> seen=new HashSet<>();
        for(String part:fields[3].split(",")) {
          String[] pair=part.split("=",-1);
          if(pair.length!=2||!seen.add(pair[0]))throw new IllegalArgumentException("invalid neighbour spec: "+part);
          int[] offset=sideOffset(pair[0]);
          String[] idMeta=pair[1].split(":",-1);
          if(idMeta.length!=2)throw new IllegalArgumentException("neighbour must be id:meta: "+part);
          int nid=canonical(idMeta[0],"neighbour id");
          int nmeta=canonical(idMeta[1],"neighbour metadata");
          if(nid<0||nid>255||nmeta<0||nmeta>15)throw new IllegalArgumentException("neighbour out of range: "+part);
          if(nid==0)cells.remove(key(CX+offset[0],CY+offset[1],CZ+offset[2]));
          else cells.put(key(CX+offset[0],CY+offset[1],CZ+offset[2]),new Cell(nid,nmeta));
        }
      }
      rows.add(new Row(name,id,meta,cells));
    }
    if(rows.isEmpty())throw new IllegalArgumentException("scene file has no rows");
    return rows;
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
  static void emit(PrintStream out,cv renderer,nw tess,Row s)throws Exception {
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
      if(args.length!=2)throw new IllegalArgumentException("usage: RedstoneRender002Oracle CLIENT_JAR SCENE_FILE");
      Path jar=Path.of(args[0]).toRealPath();
      Path scenes=Path.of(args[1]).toRealPath();
      if(!sha(Files.readAllBytes(jar)).equals(JAR_SHA))throw new IOException("wrong client JAR SHA-256");
      byte[] sceneBytes=Files.readAllBytes(scenes);
      List<Row> rows=readScenes(scenes);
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
      StringBuilder header=new StringBuilder("#REDSTONE_RENDER_NATIVE_002\t1\tjar="+JAR_SHA);
      for(int i=0;i<CLASS_NAMES.length;i++)header.append('\t').append(CLASS_NAMES[i]).append('=').append(classSha(CLASS_TYPES[i]));
      report.println(header);
      report.println("#bootstrap\tbytes="+bootstrap.size()+"\tsha256="+sha(bootstrap.toByteArray())+"\tbase64="+Base64.getEncoder().encodeToString(bootstrap.toByteArray()));
      report.println("#input\t"+SCHEMA+"\tsha256="+sha(sceneBytes));
      report.println("#setup\t"+SETUP);
      report.println("#cases\t"+rows.size());
      for(Row row:rows)emit(report,renderer,tess,row);
      report.println("#native_calls\tcv.b(uu,int,int,int)="+rows.size()+"\tgl_draw=0\tgl_flush=0\tworld_native_loads=0");
      for(var call:CALLS.entrySet())report.println("#world_call\t"+call.getKey()+"\t"+call.getValue());
      report.flush();
    } catch(Throwable error) { error.printStackTrace(System.err);System.exit(1); }
  }
}
