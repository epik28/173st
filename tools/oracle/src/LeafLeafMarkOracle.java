import java.io.*;
import java.nio.file.*;
import java.util.*;
/** Native bk.b leaf-removal callback with fully synthetic bounded world. */
public final class LeafLeafMarkOracle {
 static final class W extends fd {
  Map<String,Integer> ids,meta;boolean loaded;String bounds;List<String> writes;
  W(){super((wt)null,"",(xa)null,0L);}
  String key(int x,int y,int z){return x+","+y+","+z;}
  public boolean a(int x0,int y0,int z0,int x1,int y1,int z1){bounds=key(x0,y0,z0)+":"+key(x1,y1,z1);return loaded;}
  public int a(int x,int y,int z){return ids.getOrDefault(key(x,y,z),0);}
  public int e(int x,int y,int z){return meta.getOrDefault(key(x,y,z),0);}
  public boolean e(int x,int y,int z,int data){String k=key(x,y,z);meta.put(k,data);writes.add(k+":"+data);return true;}
 }
 public static void main(String[] args)throws Exception{
  if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong jar");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));Class.forName("uu");
  out.println("loaded\tx\ty\tz\tid\tmetadata\tbox\twrites");
  int[][] positions={{0,0,0},{-2,0,0},{-1,0,0},{1,0,0},{2,0,0},{0,-2,0},{0,-1,0},{0,1,0},{0,2,0},{0,0,-2},{0,0,-1},{0,0,1},{0,0,2},{-1,-1,-1},{1,1,1},{2,1,1}};
  for(boolean loaded:new boolean[]{false,true})for(int[] p:positions)for(int id:new int[]{0,1,17,18})for(int md=0;md<16;md++){
   W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.loaded=loaded;w.ids=new HashMap<>();w.meta=new HashMap<>();w.writes=new ArrayList<>();String k=w.key(p[0],64+p[1],p[2]);w.ids.put(k,id);w.meta.put(k,md);
   ((bk)uu.m[18]).b(w,0,64,0);
   out.printf(Locale.ROOT,"%b\t%d\t%d\t%d\t%d\t%d\t%s\t%s%n",loaded,p[0],p[1],p[2],id,md,w.bounds,w.writes.isEmpty()?"-":String.join(";",w.writes));
  }
 }
}
