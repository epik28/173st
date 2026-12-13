import java.util.Random;

public class er extends pg {
  private final Object real;

  public er() {
    real = PopulateOracle.newReal("er", new Class<?>[]{});
    PopulateOracle.featureConstruct("er");
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("er", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
