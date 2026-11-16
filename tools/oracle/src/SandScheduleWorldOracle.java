import java.io.*;
import java.nio.file.*;
import java.util.*;

/** Native fd schedule + fd.a(false), not only the isolated gk callback. */
public final class SandScheduleWorldOracle {
 static final class W extends fd {
  Map<String,Integer> blocks;List<String> events;boolean loaded;
  W(){super((wt)null,"",(xa)null,0L);}
  public int a(int x,int y,int z){return blocks.getOrDefault(x+","+y+","+z,0);}
  public boolean a(int x,int y,int z,int xx,int yy,int zz){return loaded;}
  public boolean b(sn entity){events.add("spawn:"+((ju)entity).a+":"+(int)Math.floor(entity.aM)+":"+(int)Math.floor(entity.aN)+":"+(int)Math.floor(entity.aO));return true;}
  public boolean f(int x,int y,int z,int id){events.add("set:"+x+":"+y+":"+z+":"+id);blocks.put(x+","+y+","+z,id);return true;}
 }
 static W world()throws Exception{
  W w=(W)LightUpdateOracle.U.allocateInstance(W.class);w.blocks=new HashMap<>();w.events=new ArrayList<>();w.loaded=true;
  LightUpdateOracle.obj(w,fd.class,"E",new TreeSet<>());LightUpdateOracle.obj(w,fd.class,"F",new HashSet<>());
  ei info=new ei(0L,"sandbox");info.a(0L);LightUpdateOracle.obj(w,fd.class,"x",info);LightUpdateOracle.obj(w,fd.class,"r",new Random(0L));return w;
 }
 public static void main(String[] args)throws Exception{
  Path jar=Path.of(args[0]).toRealPath();if(!LightUpdateOracle.sha(jar).equals(LightUpdateOracle.JAR_SHA))throw new IOException("wrong JAR");
  for(Class<?> c:new Class<?>[]{fd.class,gk.class,ju.class,qy.class,uu.class})if(!Path.of(c.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath().equals(jar))throw new IOException("class outside JAR");
  PrintStream out=System.out;System.setOut(new PrintStream(OutputStream.nullOutputStream()));
  try{Class.forName("uu");gk.a=false;out.println("case\ttime\tevents\tremaining");
   for(String name:List.of("single","dedup","stale","order","different-id","unloaded")){
    W w=world();w.blocks.put("0,64,0",12);w.blocks.put("4,64,0",13);
    ((gk)uu.m[12]).c(w,0,64,0);
    if(name.equals("order")){((gk)uu.m[13]).c(w,4,64,0);}
    if(name.equals("different-id")){((gk)uu.m[13]).c(w,0,64,0);}
    for(int t=0;t<=4;t++){
     ((ei)reflect(w,"x")).a((long)t);
     if(t==1&&name.equals("dedup"))((gk)uu.m[12]).b(w,0,64,0,1);
     if(t==2&&name.equals("stale"))w.blocks.put("0,64,0",0);
     if(t==2&&name.equals("unloaded"))w.loaded=false;
     w.events.clear();boolean remaining=w.a(false);
     out.printf("%s\t%d\t%s\t%b%n",name,t,w.events.isEmpty()?"-":String.join(",",w.events),remaining);
    }
   }
  }finally{System.setOut(out);}
 }
 static Object reflect(Object o,String name)throws Exception{var f=fd.class.getDeclaredField(name);f.setAccessible(true);return f.get(o);}
}
