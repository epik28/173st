import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/** Replay a pinned interactive edit sequence on a disposable copied saved world.
 *
 *  The edit list is an input file under artifacts; no user save is opened or
 *  written. Native block/light/height state is captured after every edit. Each
 *  edit is a separate one-step case with its own native pre-edit snapshot, as
 *  in the accepted V3 corpus: the Rust probe never needs a synthetic hit on a
 *  saved-world block whose ID/metadata were not part of the contract.
 */
public final class LightSavedWorldReplayOracle {
  static final class Step {
    final int operation, x, y, z, beforeId, afterId, afterMeta;
    Step(int operation,int x,int y,int z,int beforeId,int afterId,int afterMeta) {
      this.operation=operation; this.x=x; this.y=y; this.z=z;
      this.beforeId=beforeId; this.afterId=afterId; this.afterMeta=afterMeta;
    }
  }

  static List<Step> readSteps(Path file) throws Exception {
    List<Step> steps=new ArrayList<>();
    for(String line:Files.readAllLines(file,StandardCharsets.US_ASCII)) {
      if(line.isBlank()||line.startsWith("#")) continue;
      String[] p=line.split("\t",-1);
      if(p.length!=7) throw new IOException("edit row must have seven fields: "+line);
      int operation;
      if(p[0].equals("place")) operation=1; else if(p[0].equals("remove")) operation=0;
      else throw new IOException("unknown edit operation: "+p[0]);
      int[] v=new int[6];
      for(int i=0;i<6;i++) v[i]=Integer.parseInt(p[i+1]);
      if(v[0]<-16||v[0]>31||v[2]<-16||v[2]>31||v[1]<0||v[1]>127)
        throw new IOException("edit outside the nine loaded chunks: "+line);
      if(v[3]<0||v[3]>255||v[4]<0||v[4]>255||v[5]<0||v[5]>15)
        throw new IOException("invalid block id or metadata: "+line);
      steps.add(new Step(operation,v[0],v[1],v[2],v[3],v[4],v[5]));
    }
    if(steps.isEmpty()) throw new IOException("empty edit list");
    return steps;
  }

  static void samples(StringBuilder rows,LightUpdateOracle.W w,String name,String phase,Step s) {
    for(int dx=-2;dx<=2;dx++) for(int dy=-2;dy<=2;dy++) for(int dz=-2;dz<=2;dz++) {
      int x=s.x+dx, y=s.y+dy, z=s.z+dz;
      if(x<-16||x>31||z<-16||z>31||y<0||y>127) continue;
      rows.append("sample\t").append(LightUpdateOracle.row(w,name,phase,x,y,z)).append('\n');
    }
  }

  public static void main(String[] args) throws Exception {
    if(args.length!=3) throw new IOException("usage: CLIENT_JAR COPIED_REGION_DIR EDITS_TSV");
    Path jar=Path.of(args[0]).toRealPath(), input=Path.of(args[1]).toRealPath(), edits=Path.of(args[2]).toRealPath();
    if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA)) throw new IOException("wrong client JAR");
    if(!input.toString().contains("/artifacts/")||!edits.toString().contains("/artifacts/"))
      throw new IOException("input and edits must be disposable artifacts files");
    for(Class<?> c: List.of(fd.class,lm.class,wi.class,uu.class,eb.class,st.class,ij.class,nu.class,qj.class))
      if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))
        throw new IOException("unexpected native class origin: "+c);
    List<Step> steps=readSteps(edits);

    LightUpdateOracle.W w=LightUpdateOracle.world();
    Map<String,qj> regions=new HashMap<>();
    try {
      for(int cx=-1;cx<=1;cx++) for(int cz=-1;cz<=1;cz++) {
        String name="r."+Math.floorDiv(cx,32)+"."+Math.floorDiv(cz,32)+".mcr";
        Path path=input.resolve(name);
        if(Files.isSymbolicLink(path)||!Files.isRegularFile(path,LinkOption.NOFOLLOW_LINKS)||!path.toRealPath().getParent().equals(input))
          throw new IOException("unsafe region copy: "+name);
        qj region=regions.get(name); if(region==null){region=new qj(path.toFile());regions.put(name,region);}
        try(DataInputStream stream=region.a(Math.floorMod(cx,32),Math.floorMod(cz,32))) {
          if(stream==null) throw new IOException("missing chunk "+cx+","+cz);
          ij tag=ij.b(stream); if(!(tag instanceof nu)) throw new IOException("invalid root");
          nu n=((nu)tag).k("Level");
          if(n.e("xPos")!=cx||n.e("zPos")!=cz) throw new IOException("wrong chunk coordinate");
          byte[] blocks=n.j("Blocks"),meta=n.j("Data"),sky=n.j("SkyLight"),light=n.j("BlockLight"),height=n.j("HeightMap");
          if(blocks.length!=32768||meta.length!=16384||sky.length!=16384||light.length!=16384||height.length!=256)
            throw new IOException("bad NBT array length");
          lm c=w.c(cx,cz); c.b=blocks; c.e=new wi(meta); c.f=new wi(sky); c.g=new wi(light); c.h=height;
        }
      }
    } finally { for(qj r:regions.values()) r.b(); }

    PrintStream out=System.out;
    BufferedWriter sink=new BufferedWriter(new OutputStreamWriter(out,StandardCharsets.US_ASCII),1<<20);
    System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    StringBuilder rows=new StringBuilder();
    try {
      for(int i=0;i<steps.size();i++) {
        Step s=steps.get(i);
        if(w.a(s.x,s.y,s.z)!=s.beforeId)
          throw new IOException("precondition mismatch at "+s.x+","+s.y+","+s.z+": native="+w.a(s.x,s.y,s.z)+" expected="+s.beforeId);
        String name=String.format("interactive-replay-edit-%02d",i+1);
        String before=LightUpdateOracle.stateDigest(w);
        rows.append("case\t").append(name).append("\tsteps=1\n");
        rows.append("domain\t").append(name)
          .append("\tchunks_x=-1,0,1\tchunks_z=-1,0,1\ty=0..127\tdefault_block=0\tdefault_meta=0\tdefault_block_light=0")
          .append("\tdefault_sky=0@y0;15@y1..127(native-lm.c-all-air)\tdefault_height=0(native-saved-height)")
          .append("\tmaterial=uu.q[id],uu.s[id]\tinit=disposable-copied-NBT;fd.j-not-drained")
          .append("\tdigest=").append(before).append('\n');
        LightMaterialEditV2Oracle.stateRows(w,name,"before",rows);
        samples(rows,w,name,"before",s);
        String phase="edit-01";
        rows.append("edit\t").append(name).append('\t').append(phase).append('\t')
          .append(s.operation==1?"place":"remove").append('\t').append(s.x).append('\t')
          .append(s.y).append('\t').append(s.z).append('\t').append(s.afterId).append('\t').append(s.afterMeta).append('\n');
        LightMaterialEditV2Oracle.put(w,new LightMaterialEditV2Oracle.Cell(s.x,s.y,s.z,s.afterId,s.afterMeta));
        LightMaterialEditV2Oracle.stateRows(w,name,phase,rows);
        samples(rows,w,name,phase,s);
        sink.write(rows.toString());
        rows.setLength(0);
      }
    } finally { sink.flush(); System.setOut(out); }
  }
}
