import java.util.Random;

public class dj extends pg {
  private final Object real;

  public dj(int a) {
    real = PopulateOracle.newReal("dj", new Class<?>[]{int.class}, Integer.valueOf(a));
    PopulateOracle.featureConstruct("dj", Integer.valueOf(a));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("dj", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
