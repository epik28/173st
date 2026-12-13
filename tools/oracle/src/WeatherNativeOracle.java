import java.nio.file.*;
import java.lang.reflect.*;
import java.io.*;
import java.util.*;

/** Native Beta 1.7.3 weather timers, shared RNG order, intensity, and rain-at-block probe. */
public final class WeatherNativeOracle {
  static void setFloat(Object o,String field,float value)throws Exception {
    Field f=fd.class.getDeclaredField(field); f.setAccessible(true); f.setFloat(o,value);
  }
  static String tick(boolean rain,int rainTime,boolean thunder,int thunderTime,long seed,
                     float rainIntensity,float thunderIntensity,int flashTime,boolean noWeather)throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world(); w.r=new Random(seed);
    xa dim=xa.a(noWeather?-1:0); dim.a(w); LightUpdateOracle.obj(w,fd.class,"t",dim);
    nu tag=new nu(); tag.a("raining",rain); tag.a("rainTime",rainTime);
    tag.a("thundering",thunder); tag.a("thunderTime",thunderTime);
    ei data=new ei(tag); LightUpdateOracle.obj(w,fd.class,"x",data);
    setFloat(w,"j",rainIntensity); setFloat(w,"l",thunderIntensity); LightUpdateOracle.integer(w,fd.class,"m",flashTime);
    Method update=fd.class.getDeclaredMethod("m"); update.setAccessible(true); update.invoke(w);
    return rain+"\t"+rainTime+"\t"+thunder+"\t"+thunderTime+"\t"+seed+"\t"+
      Float.floatToRawIntBits(rainIntensity)+"\t"+Float.floatToRawIntBits(thunderIntensity)+"\t"+flashTime+"\t"+
      noWeather+"\t"+data.o()+"\t"+data.p()+"\t"+data.m()+"\t"+data.n()+"\t"+w.m+"\t"+
      Float.floatToRawIntBits(w.i)+"\t"+Float.floatToRawIntBits(w.j)+"\t"+
      Float.floatToRawIntBits(w.k)+"\t"+Float.floatToRawIntBits(w.l)+"\t"+w.r.nextInt();
  }
  static String cell(LightUpdateOracle.W w,int x,int y,int z) {
    return w.a(x,y,z)+":"+LightUpdateOracle.meta(w.c(x>>4,z>>4),x,y,z);
  }
  static void raw(LightUpdateOracle.W w,int x,int y,int z,int id,int meta) {
    lm c=w.c(x>>4,z>>4); c.b[((x&15)<<11)|((z&15)<<7)|y]=(byte)id; c.e.a(x&15,y,z&15,meta);
  }
  static String rainScene(boolean rainFlag,float oldIntensity,float currentIntensity,boolean roof,int queryY,int dimension)throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world();
    xa dim=xa.a(dimension); dim.a(w); LightUpdateOracle.obj(w,fd.class,"t",dim);
    raw(w,8,10,8,60,7); if(roof)raw(w,8,12,8,1,0);
    LightUpdateOracle.settle(w,8,10,8);
    setFloat(w,"j",currentIntensity); setFloat(w,"i",oldIntensity);
    ei data=(ei)fd.class.getDeclaredField("x").get(w); data.b(rainFlag);
    return dimension+"\t"+(rainFlag?1:0)+"\t"+Float.floatToRawIntBits(oldIntensity)+"\t"+Float.floatToRawIntBits(currentIntensity)+"\t"+(roof?1:0)+"\t"+queryY+"\t"+cell(w,8,10,8)+"\t"+w.e(8,8)+"\t"+w.t(8,queryY,8);
  }
  static void multiTick(String id,boolean rain,int rainTime,boolean thunder,int thunderTime,long seed,
                      float rainIntensity,float thunderIntensity,int flashTime,boolean noWeather)throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world(); w.r=new Random(seed);
    xa dim=xa.a(noWeather?-1:0); dim.a(w); LightUpdateOracle.obj(w,fd.class,"t",dim);
    nu tag=new nu(); tag.a("raining",rain); tag.a("rainTime",rainTime);
    tag.a("thundering",thunder); tag.a("thunderTime",thunderTime);
    ei data=new ei(tag); LightUpdateOracle.obj(w,fd.class,"x",data);
    setFloat(w,"j",rainIntensity); setFloat(w,"l",thunderIntensity); LightUpdateOracle.integer(w,fd.class,"m",flashTime);
    Method update=fd.class.getDeclaredMethod("m"); update.setAccessible(true);
    for(int tick=1;tick<=3;tick++){
      update.invoke(w);
      System.out.println(id+"\t"+tick+"\t"+data.o()+"\t"+data.p()+"\t"+data.m()+"\t"+data.n()+"\t"+noWeather+"\t"+seed+"\t"+w.m+"\t"+
        Float.floatToRawIntBits(w.i)+"\t"+Float.floatToRawIntBits(w.j)+"\t"+
        Float.floatToRawIntBits(w.k)+"\t"+Float.floatToRawIntBits(w.l)+"\t"+(tick==3?w.r.nextInt():0));
    }
  }
  public static void main(String[] args)throws Exception {
    boolean multi=args.length==2&&args[1].equals("multi");
    if(!(args.length==1||multi)||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IllegalArgumentException("wrong pinned JAR");
    PrintStream real=System.out; System.setOut(new PrintStream(OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm"); LightUpdateOracle.world(); System.setOut(real);
    if(multi){
      System.out.println("#WEATHER_MULTI\t1\tjar="+LightUpdateOracle.JAR_SHA+"\tfd="+LightUpdateOracle.classSha(fd.class)+"\tei="+LightUpdateOracle.classSha(ei.class)+"\txa="+LightUpdateOracle.classSha(xa.class)+"\trh="+LightUpdateOracle.classSha(rh.class)+"\twd="+LightUpdateOracle.classSha(wd.class)+"\txv="+LightUpdateOracle.classSha(xv.class)+"\tkd="+LightUpdateOracle.classSha(kd.class)+"\tlm="+LightUpdateOracle.classSha(lm.class));
      System.out.println("#case\ttick\tend_raining\tend_rain_time\tend_thundering\tend_thunder_time\tno_weather\tseed\tend_flash_time\tprev_rain_intensity_bits\tcurr_rain_intensity_bits\tprev_thunder_intensity_bits\tcurr_thunder_intensity_bits\tnext_rng_last_tick_only");
      multiTick("mw-rain-cross",false,1,false,1000,42,0f,0f,0,false);
      multiTick("mw-thunder-cross",true,1000,false,1,7,0.5f,0.99f,2,false);
      multiTick("mw-no-cross",true,50,true,60,1,0.2f,0.3f,0,false);
      multiTick("mw-nether-no-weather",false,1,false,1,42,0.2f,0.99f,2,true);
      return;
    }
    System.out.println("#WEATHER_NATIVE\t3\tjar="+LightUpdateOracle.JAR_SHA+"\tfd="+LightUpdateOracle.classSha(fd.class)+"\tei="+LightUpdateOracle.classSha(ei.class)+"\txa="+LightUpdateOracle.classSha(xa.class)+"\trh="+LightUpdateOracle.classSha(rh.class)+"\twd="+LightUpdateOracle.classSha(wd.class)+"\txv="+LightUpdateOracle.classSha(xv.class)+"\tkd="+LightUpdateOracle.classSha(kd.class)+"\tlm="+LightUpdateOracle.classSha(lm.class));
    System.out.println("#tick\tstart_raining\tstart_rain_time\tstart_thundering\tstart_thunder_time\tseed\tstart_rain_intensity_bits\tstart_thunder_intensity_bits\tstart_flash_time\tno_weather\tend_raining\tend_rain_time\tend_thundering\tend_thunder_time\tend_flash_time\tprev_rain_intensity_bits\tcurr_rain_intensity_bits\tprev_thunder_intensity_bits\tcurr_thunder_intensity_bits\tnext_rng");
    float[] intensities={0f,0.2f,0.99f,1f};
    for(boolean rain:new boolean[]{false,true})for(int rainTime:new int[]{0,1,2})
      for(boolean thunder:new boolean[]{false,true})for(int thunderTime:new int[]{0,1,2})
        for(long seed:new long[]{0,1,42})for(float rainIntensity:intensities)for(float thunderIntensity:intensities)for(int flashTime:new int[]{0,1,2})
          System.out.println(tick(rain,rainTime,thunder,thunderTime,seed,rainIntensity,thunderIntensity,flashTime,false));
    System.out.println(tick(false,1,true,1,42,0.2f,0.99f,2,true));
    System.out.println("#rain_at\tdimension\tsaved_raining\tprevious_intensity_bits\tcurrent_intensity_bits\troof\ty\tfarmland\tcolumn_height\tnative_rain_at");
    for(float intensity:new float[]{0f,0.2f,0.21f,0.5f,1f})for(boolean roof:new boolean[]{false,true})for(int y:new int[]{9,10,11})System.out.println(rainScene(true,0f,intensity,roof,y,0));
    System.out.println("#rain_false\t"+rainScene(false,0f,0f,false,11,0));
    System.out.println("#nether_no_rain\t"+rainScene(true,0f,1f,false,11,-1));
  }
}
