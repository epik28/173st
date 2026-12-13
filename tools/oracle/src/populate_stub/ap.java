import java.util.Random;

public class ap extends pg {
  private final Object real;

  public ap(int a, int b) {
    real = PopulateOracle.newReal("ap", new Class<?>[]{int.class, int.class},
        Integer.valueOf(a), Integer.valueOf(b));
    PopulateOracle.featureConstruct("ap", Integer.valueOf(a), Integer.valueOf(b));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("ap", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
