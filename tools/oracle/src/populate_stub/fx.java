import java.util.Random;

public class fx extends pg {
  private final Object real;

  public fx() {
    real = PopulateOracle.newReal("fx", new Class<?>[]{});
    PopulateOracle.featureConstruct("fx");
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("fx", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
