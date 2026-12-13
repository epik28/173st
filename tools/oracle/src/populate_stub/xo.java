import java.util.Random;

public class xo extends pg {
  private final Object real;

  public xo(int a) {
    real = PopulateOracle.newReal("xo", new Class<?>[]{int.class}, Integer.valueOf(a));
    PopulateOracle.featureConstruct("xo", Integer.valueOf(a));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("xo", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
