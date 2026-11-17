import java.lang.reflect.*;
import java.nio.file.*;

/** Native fd interpolation and precipitation/lightning gates. */
public final class WeatherQueryOracle {
  static void setFloat(Object o,String field,float value)throws Exception {
    Field f=fd.class.getDeclaredField(field); f.setAccessible(true); f.setFloat(o,value);
  }
  static String probe(float prevRain,float rain,float prevThunder,float thunder,float partial)throws Exception {
    LightUpdateOracle.W w=LightUpdateOracle.world();
    setFloat(w,"i",prevRain); setFloat(w,"j",rain);
    setFloat(w,"k",prevThunder); setFloat(w,"l",thunder);
    return Float.floatToRawIntBits(prevRain)+"\t"+Float.floatToRawIntBits(rain)+"\t"+
      Float.floatToRawIntBits(prevThunder)+"\t"+Float.floatToRawIntBits(thunder)+"\t"+
      Float.floatToRawIntBits(partial)+"\t"+
      Float.floatToRawIntBits(w.g(partial))+"\t"+Float.floatToRawIntBits(w.f(partial))+"\t"+
      ((double)w.g(partial)>0.2d)+"\t"+((double)w.f(partial)>0.9d)+"\t"+w.C()+"\t"+w.B();
  }
  public static void main(String[] args)throws Exception {
    if(args.length!=1||!LightUpdateOracle.sha(Path.of(args[0])).equals(LightUpdateOracle.JAR_SHA))throw new IllegalArgumentException("wrong pinned JAR");
    java.io.PrintStream real=System.out; System.setOut(new java.io.PrintStream(java.io.OutputStream.nullOutputStream()));
    Class.forName("uu"); Class.forName("gm"); LightUpdateOracle.world(); System.setOut(real);
    System.out.println("#WEATHER_QUERY_NATIVE\t1\tjar="+LightUpdateOracle.JAR_SHA+"\tfd="+LightUpdateOracle.classSha(fd.class));
    System.out.println("#prev_rain_bits\tcurr_rain_bits\tprev_thunder_bits\tcurr_thunder_bits\tpartial_bits\train_interp_bits\tthunder_product_bits\train_at_partial\tlightning_at_partial\train_C\tlightning_B");
    float[] values={0f,0.2f,0.21f,0.89999998f,0.9f,1f};
    float[] partials={0f,0.5f,1f};
    for(float pr:values)for(float r:values)for(float pt:values)for(float t:values)for(float p:partials)
      System.out.println(probe(pr,r,pt,t,p));
  }
}
