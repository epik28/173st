import java.util.Random;

public class fl extends pg {
  private final Object real;

  public fl(int a, int b) {
    real = PopulateOracle.newReal("fl", new Class<?>[]{int.class, int.class},
        Integer.valueOf(a), Integer.valueOf(b));
    PopulateOracle.featureConstruct("fl", Integer.valueOf(a), Integer.valueOf(b));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("fl", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
