import java.util.Random;

public class ir extends pg {
  private final Object real;

  public ir() {
    real = PopulateOracle.newReal("ir", new Class<?>[]{});
    PopulateOracle.featureConstruct("ir");
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("ir", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
