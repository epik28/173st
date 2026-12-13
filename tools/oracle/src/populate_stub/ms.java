import java.util.Random;

public class ms extends pg {
  private final Object real;

  public ms(int a) {
    real = PopulateOracle.newReal("ms", new Class<?>[]{int.class}, Integer.valueOf(a));
    PopulateOracle.featureConstruct("ms", Integer.valueOf(a));
  }

  @Override public boolean a(fd world, Random random, int x, int y, int z) {
    PopulateOracle.featureAttempt("ms", x, y, z);
    boolean success = PopulateOracle.callReal(real, world, random, x, y, z);
    PopulateOracle.featureResult(success);
    return success;
  }
}
