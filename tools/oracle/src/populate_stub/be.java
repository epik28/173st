import java.util.Random;

public class be extends pg {
  private final Object real;

  public be(int a) {
    real = PopulateOracle.newReal("be", new Class<?>[]{int.class}, Integer.valueOf(a));
    PopulateOracle.featureConstruct("be", Integer.valueOf(a));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("be", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
