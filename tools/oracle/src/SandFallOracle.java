import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
/** Isolated native sand/gravel tick against a synthetic column, no real world. */
public final class SandFallOracle {
  static final class World extends fd {
    int[] blocks;
    boolean loaded;
    List<String> events;
    World(){super((wt)null,"",(xa)null,0L);}
    public int a(int x,int y,int z){return y<0||y>=128?0:blocks[y];}
    public boolean f(int x,int y,int z,int id){if(y<0||y>=128)return false;blocks[y]=id;events.add("set:"+y+":"+id);return true;}
    public boolean a(int x0,int y0,int z0,int x1,int y1,int z1){return loaded;}
    public boolean b(sn entity){events.add("spawn:"+entity.getClass().getSimpleName());return true;}
    public void c(int x,int y,int z,int id,int delay){events.add("schedule:"+id+":"+delay);}
  }
  static World world() throws Exception {
    World w=(World)LightUpdateOracle.U.allocateInstance(World.class);
    w.blocks=new int[128]; w.events=new ArrayList<>(); return w;
  }
  public static void main(String[] args)throws Exception{
    if(args.length!=1 || !LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IOException("expected pinned client JAR");
    PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gk");
    out.println("kind\tblock\ty\tbelow\tloaded\tforced\tresult");
    for(int id=0;id<256;id++)if(id==0||uu.m[id]!=null){World w=world();w.blocks[63]=id;out.printf(Locale.ROOT,"pass\t%d\t64\t%d\t0\t0\t%s%n",12,id,gk.c_(w,0,63,0));}
    for(int id:new int[]{12,13})for(int y:new int[]{0,1,2,64})for(int below:new int[]{0,1,8,10,51})for(boolean loaded:new boolean[]{false,true})for(boolean forced:new boolean[]{false,true}){
      World w=world();w.loaded=loaded;w.blocks[y]=id;if(y>0)w.blocks[y-1]=below;gk.a=forced;
      ((gk)uu.m[id]).a(w,0,y,0,new Random(0));
      out.printf(Locale.ROOT,"tick\t%d\t%d\t%d\t%b\t%b\t%s%n",id,y,below,loaded,forced,w.events.isEmpty()?"-":String.join(",",w.events));
    }
    for(int id:new int[]{12,13})for(int floor:new int[]{1,60,62}){
      World w=world();w.blocks[64]=id;w.blocks[floor]=1;gk.a=true;
      ((gk)uu.m[id]).a(w,0,64,0,new Random(0));
      out.printf(Locale.ROOT,"floor\t%d\t64\t%d\tfalse\ttrue\t%s%n",id,floor,w.events.isEmpty()?"-":String.join(",",w.events));
    }
    for(int id:new int[]{12,13}){World w=world();((gk)uu.m[id]).c(w,0,64,0);((gk)uu.m[id]).b(w,0,64,0,1);out.printf(Locale.ROOT,"schedule\t%d\t64\t0\t0\t0\t%s%n",id,String.join(",",w.events));}
  }
}
