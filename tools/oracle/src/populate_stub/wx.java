import java.util.Random;

public class wx extends pg {
  private final Object real;

  public wx() {
    real = PopulateOracle.newReal("wx", new Class<?>[]{});
    PopulateOracle.featureConstruct("wx");
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("wx", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
